#![allow(dead_code)]
//! pgt-csv Docker testlerinin ortak yardımcıları (`PGT_TEST_URLS` yoksa test atlanır).
//!
//! Test nesneleri ayrı veritabanlarındadır: `pgt_csv_<ana sürüm>_<etiket>` (`ENCODING 'UTF8' TEMPLATE template0`).
//! Temizlik `guarded` ile gövde başarısız olsa da çalışır. Adresler ve parolalar hiçbir iletiye yazılmaz.

use std::future::Future;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use pgt_core::ErrorPayload;
use pgt_core::config::ServerConfig;
use pgt_core::connection::ConnectionManager;
use pgt_core::registry::Registry;
use pgt_core::testing::{TestServer, admin_client, drop_database, test_servers};
use pgt_csv::{CsvError, CsvEvent, CsvFormat, CsvImportRequest, CsvManager, CsvSummary, CsvTarget, EventSink, FileStamp};
use pgt_ddl::data::model::DataSource;
use pgt_ddl::{ObjectKind, ObjectRef, quote_ident, quote_literal};
use tempfile::TempDir;
use tokio_postgres::Client;
use uuid::Uuid;

pub fn servers() -> Vec<TestServer> {
    let servers = test_servers();
    if servers.is_empty() {
        eprintln!("PGT_TEST_URLS tanımlı değil, test atlanıyor");
    }
    servers
}

/// Gövdeyi ayrı görevde çalıştırır; bir doğrulama başarısız olsa bile `cleanup` çalışır, sonra panik yeniden fırlatılır.
/// Temizlik de paniklerse gövdenin paniği önceliklidir; temizlik paniği yalnız yazdırılır.
pub async fn guarded(body: impl Future<Output = ()> + Send + 'static, cleanup: impl Future<Output = ()>) {
    let result = tokio::spawn(body).await;
    let cleaned = CatchUnwind(Box::pin(cleanup)).await;
    match (result, cleaned) {
        (Err(e), cleaned) => {
            if cleaned.is_err() {
                eprintln!("temizlik de başarısız oldu (gövde hatası öncelikli)");
            }
            std::panic::resume_unwind(e.into_panic());
        }
        (Ok(()), Err(c)) => std::panic::resume_unwind(c),
        (Ok(()), Ok(())) => {}
    }
}

/// Ödünç alan (spawn edilemeyen) geleceğin paniğini yakalar (ek bağımlılık olmadan `FutureExt::catch_unwind`).
struct CatchUnwind<F>(std::pin::Pin<Box<F>>);

impl<F: Future> Future for CatchUnwind<F> {
    type Output = std::thread::Result<F::Output>;

    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Self::Output> {
        let inner = &mut self.0;
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| inner.as_mut().poll(cx))) {
            Ok(std::task::Poll::Pending) => std::task::Poll::Pending,
            Ok(std::task::Poll::Ready(v)) => std::task::Poll::Ready(Ok(v)),
            Err(e) => std::task::Poll::Ready(Err(e)),
        }
    }
}

/// Panik iletisi için yalnız SQLSTATE (Task 9): PG iletisi, DETAIL ve CONTEXT değer, ad ve SQL parçası taşıyabilir;
/// `tokio_postgres::Error`'ın `Debug`/`Display`'i de onları yazar. SQLSTATE'siz hata "yok" olur.
pub fn db_message(e: &tokio_postgres::Error) -> String {
    format!("SQLSTATE {}", e.code().map_or("yok", |c| c.code()))
}

/// `Result<T, tokio_postgres::Error>`'ı yalnız SQLSTATE yazan panikle açar (`unwrap()` PG iletisini yazardı).
pub trait PgOk<T> {
    fn pg(self, what: &str) -> T;
}

impl<T> PgOk<T> for Result<T, tokio_postgres::Error> {
    fn pg(self, what: &str) -> T {
        self.unwrap_or_else(|e| panic!("{what}: {}", db_message(&e)))
    }
}

/// `server_version_num` (ör. 160004).
pub async fn version_num(ts: &TestServer) -> u32 {
    let admin = admin_client(ts, &ts.config.maintenance_db).await;
    let v: i32 = admin.query_one("SELECT current_setting('server_version_num')::int4", &[]).await.pg("sürüm").get(0);
    v as u32
}

/// Ana sürüm (ör. 16).
pub async fn major(ts: &TestServer) -> u32 {
    version_num(ts).await / 10_000
}

/// Test veritabanı adı: `pgt_csv_<ana sürüm>_<etiket>` (testler paralel koşar; her test kendi veritabanını alır).
pub async fn db_name(ts: &TestServer, tag: &str) -> String {
    format!("pgt_csv_{}_{tag}", major(ts).await)
}

/// Test veritabanını (varsa eskisini silip) UTF8 olarak kurar ve adını döner.
pub async fn create_db(ts: &TestServer, tag: &str) -> String {
    let name = db_name(ts, tag).await;
    let admin = admin_client(ts, &ts.config.maintenance_db).await;
    drop_database(&admin, &name).await;
    admin
        .batch_execute(&format!("CREATE DATABASE {name} ENCODING 'UTF8' TEMPLATE template0"))
        .await
        .unwrap_or_else(|e| panic!("test veritabanı kurulamadı: {}", db_message(&e)));
    name
}

/// Test veritabanını siler (test rolü kullanan testler rolleri ayrıca siler).
pub async fn cleanup(ts: &TestServer, tag: &str) {
    let admin = admin_client(ts, &ts.config.maintenance_db).await;
    drop_database(&admin, &db_name(ts, tag).await).await;
}

/// Test veritabanına yazılabilir bağlantı.
pub async fn client(ts: &TestServer, db: &str) -> Client {
    admin_client(ts, db).await
}

/// Test dosyası yazar (`TempDir` içinde) ve mutlak yolunu döner.
pub fn write_csv(dir: &std::path::Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

// ---- yönetici, olay alıcısı ve oturum yardımcıları (içe ve dışa aktarma testleri) ----

/// Bağlı bir `ConnectionManager` üzerinde, verilen etiket ve kilitle tek sunuculu registry'li yönetici.
pub struct Fx {
    pub csv: CsvManager,
    pub server: Uuid,
    pub db: u32,
    _dir: TempDir,
}

pub fn manager(mgr: Arc<ConnectionManager>, config: &ServerConfig, db: u32, locked: bool, label: Option<&str>) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let mut registry = Registry::load(dir.path().join("servers.json")).unwrap().registry;
    let mut config = config.clone();
    config.read_only_lock = locked;
    config.label = label.map(str::to_string);
    registry.upsert(config.clone()).unwrap();
    Fx { csv: CsvManager::new(mgr, Arc::new(RwLock::new(registry))), server: config.id, db, _dir: dir }
}

impl Fx {
    pub async fn target(&self, kind: ObjectKind, oid: u32) -> Result<CsvTarget, pgt_csv::CsvError> {
        self.csv.target(self.server, self.db, ObjectRef { kind, oid }).await
    }

    pub async fn ok(&self, kind: ObjectKind, oid: u32) -> CsvTarget {
        self.target(kind, oid).await.unwrap_or_else(|e| panic!("csv_target başarısız: {e:?}"))
    }

    /// Hata: (kod, `detail`, ileti).
    pub async fn err(&self, kind: ObjectKind, oid: u32) -> (String, Option<String>, String) {
        match self.target(kind, oid).await {
            Ok(t) => panic!("hata bekleniyordu: {t:?}"),
            Err(e) => {
                let p = ErrorPayload::from(&e);
                (p.code, p.detail, p.message)
            }
        }
    }
}

/// Kurulum ifadesi. Panik iletisi ifadeyi ve PG iletisini içermez (ALTER ROLE ifadesi test parolasını taşır); yalnız
/// SQLSTATE yazılır.
pub async fn sql(c: &Client, sql: &str) {
    if let Err(e) = c.batch_execute(sql).await {
        panic!("test kurulum ifadesi başarısız (SQLSTATE {})", e.code().map_or("yok", |s| s.code()));
    }
}

pub async fn oid_of(c: &Client, name: &str) -> u32 {
    c.query_one("SELECT $1::text::regclass::oid", &[&name]).await.pg("regclass").get(0)
}

pub async fn db_oid(ts: &TestServer, db: &str) -> u32 {
    let admin = admin_client(ts, &ts.config.maintenance_db).await;
    admin.query_one("SELECT oid FROM pg_database WHERE datname = $1::text", &[&db]).await.pg("pg_database").get(0)
}

pub fn role(tag: &str, suffix: &str) -> String {
    format!("pgt_csv_role_{tag}{suffix}")
}

/// Önce veritabanı (rollerin yetkileri ve nesneleri onunla gider), sonra roller.
pub async fn cleanup_with_roles(ts: &TestServer, tag: &str, roles: &[String]) {
    let admin = admin_client(ts, &ts.config.maintenance_db).await;
    drop_database(&admin, &format!("pgt_csv_{}_{tag}", major(ts).await)).await;
    for r in roles {
        admin.batch_execute(&format!("DROP ROLE IF EXISTS {}", quote_ident(r))).await.pg("DROP ROLE");
    }
}

/// Giriş yapabilen test rolüyle ayrı bağlantı yöneticisi (DataManager testi kalıbı).
pub async fn login_as(ts: &TestServer, admin: &Client, name: &str, db: u32) -> (Fx, Arc<ConnectionManager>) {
    let pw = format!("Pw{}", Uuid::new_v4().simple());
    sql(admin, &format!("ALTER ROLE {} LOGIN PASSWORD {}", quote_ident(name), quote_literal(&pw))).await;
    let mut config = ts.config.clone();
    config.id = Uuid::new_v4();
    config.username = name.to_string();
    let mgr = Arc::new(ConnectionManager::new());
    if mgr.connect(config.clone(), Some(pw)).await.is_err() {
        panic!("test rolüyle bağlanılamadı");
    }
    (manager(mgr.clone(), &config, db, false, None), mgr)
}

pub const APP: &str = "pg-tools csv";

/// Olayları toplar; isteğe bağlı olarak `bytes > min` olan ilk `progress`'te işi iptal eder ya da `drop_at`'inci
/// `progress`'te `false` döner (pencere kapandı). `on_first_progress` ilk `progress`'te (iptalden önce) bir kez çağrılır;
/// iş o sırada sürmektedir (ör. `pg_stat_activity` sorgusu, `block_in_place` ile).
#[derive(Default)]
pub struct RecSink<'a> {
    pub events: Vec<CsvEvent>,
    pub cancel: Option<(&'a CsvManager, Uuid, u64)>,
    pub cancelled_at: Option<Instant>,
    pub drop_at: Option<usize>,
    pub progress: usize,
    pub on_first_progress: Option<Box<dyn FnOnce() + Send + 'a>>,
}

impl EventSink for RecSink<'_> {
    fn send(&mut self, e: CsvEvent) -> bool {
        let mut keep = true;
        if let CsvEvent::Progress { bytes, .. } = &e {
            self.progress += 1;
            if let Some(hook) = self.on_first_progress.take() {
                hook();
            }
            if let Some((m, id, min)) = self.cancel
                && self.cancelled_at.is_none()
                && *bytes > min
            {
                assert!(m.cancel(id), "iş kayıtlı olmalı");
                self.cancelled_at = Some(Instant::now());
            }
            keep = self.drop_at != Some(self.progress);
        }
        self.events.push(e);
        keep
    }
}

impl RecSink<'_> {
    /// Olay türleri sırasıyla (`progress` tekrarları tek `P` olarak).
    pub fn shape(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in &self.events {
            let s = match e {
                CsvEvent::Started => "started".to_string(),
                CsvEvent::Phase { phase } => format!("{phase:?}"),
                CsvEvent::Progress { .. } => "P".to_string(),
                CsvEvent::Finished(_) => "finished".to_string(),
            };
            if s != "P" || out.last().map(String::as_str) != Some("P") {
                out.push(s);
            }
        }
        out
    }

    pub fn finished(&self) -> Option<&CsvSummary> {
        match self.events.last() {
            Some(CsvEvent::Finished(s)) => Some(s),
            _ => None,
        }
    }
}

pub async fn connected(ts: &TestServer) -> Arc<ConnectionManager> {
    let mgr = Arc::new(ConnectionManager::new());
    mgr.connect(ts.config.clone(), ts.password.clone()).await.expect("yönetici bağlanamadı");
    mgr
}

impl Fx {
    pub async fn source(&self, c: &Client, table: &str) -> DataSource {
        self.ok(ObjectKind::Table, oid_of(c, table).await).await.source
    }
}

pub async fn count(c: &Client, from: &str) -> i64 {
    c.query_one(&format!("SELECT count(*) FROM {from}"), &[]).await.pg("count").get(0)
}

pub async fn ids(c: &Client, from: &str) -> Vec<i32> {
    c.query(&format!("SELECT id FROM {from} ORDER BY id"), &[])
        .await
        .pg("ids")
        .iter()
        .map(|r| r.get(0))
        .collect()
}

/// Test veritabanındaki `pg-tools csv` oturumları (`waiting`: kilit bekleyenler).
pub async fn csv_sessions(admin: &Client, db: &str, waiting: bool) -> i64 {
    admin
        .query_one(
            "SELECT count(*) FROM pg_stat_activity WHERE application_name = $1::text AND datname = $2::text
               AND (NOT $3::bool OR wait_event_type = 'Lock')",
            &[&APP, &db, &waiting],
        )
        .await
        .pg("pg_stat_activity")
        .get(0)
}

/// 5 s içinde test veritabanında `pg-tools csv` oturumu kalmamalı.
pub async fn assert_no_sessions(admin: &Client, db: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let n = csv_sessions(admin, db, false).await;
        if n == 0 {
            return;
        }
        assert!(Instant::now() < deadline, "{n} pg-tools csv oturumu kaldı");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Her sunucuda: test veritabanı kurulur, gövde ayrı görevde çalışır, temizlik her durumda yapılır.
pub async fn each_server<F, Fut>(tag: &'static str, body: F)
where
    F: Fn(TestServer, String) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    for ts in servers() {
        let db = create_db(&ts, tag).await;
        guarded(body(ts.clone(), db), cleanup(&ts, tag)).await;
    }
}

/// İçe aktarma isteği ve başlatma yardımcıları (ortak `Fx` üzerinde).
impl Fx {
    pub async fn stamp(&self, path: &Path, format: &CsvFormat) -> FileStamp {
        self.csv.inspect(path.to_str().unwrap(), format).await.expect("önizleme başarısız").file_stamp
    }

    /// Hedef kaynağı ve dosya damgasıyla istek.
    pub async fn request(
        &self,
        c: &Client,
        table: &str,
        path: &Path,
        format: CsvFormat,
        mapping: &[Option<&str>],
        truncate: bool,
    ) -> CsvImportRequest {
        let src = self.source(c, table).await;
        CsvImportRequest {
            path: path.to_str().unwrap().to_string(),
            file_stamp: self.stamp(path, &format).await,
            object: src.object,
            fingerprint: src.fingerprint,
            format,
            mapping: mapping.iter().map(|m| m.map(str::to_string)).collect(),
            truncate,
            lock_timeout_ms: 5000,
        }
    }

    pub async fn start_as(
        &self,
        req: CsvImportRequest,
        job: Uuid,
        confirmed: bool,
        confirmed_production: bool,
        sink: &mut RecSink<'_>,
    ) -> Result<CsvSummary, CsvError> {
        self.csv.import_start(self.server, self.db, req, job, confirmed, confirmed_production, sink).await
    }

    /// Onaylı başlatma; özet son olayla aynı olmalı.
    pub async fn run(&self, req: CsvImportRequest) -> (CsvSummary, Vec<String>) {
        let mut sink = RecSink::default();
        let s = self.start_as(req, Uuid::new_v4(), true, false, &mut sink).await.unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(sink.finished(), Some(&s), "finished son olay ve özetle aynı olmalı");
        (s, sink.shape())
    }

    pub async fn code(&self, req: CsvImportRequest, confirmed: bool, confirmed_production: bool) -> ErrorPayload {
        let mut sink = RecSink::default();
        match self.start_as(req, Uuid::new_v4(), confirmed, confirmed_production, &mut sink).await {
            Ok(s) => panic!("komut hatası bekleniyordu: {s:?}"),
            Err(e) => {
                assert!(sink.events.is_empty(), "komut hatasında olay gönderilmez");
                ErrorPayload::from(&e)
            }
        }
    }
}
