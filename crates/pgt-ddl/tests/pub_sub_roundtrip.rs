//! Publication / Subscription üreticisi → gerçek sunucu → yükleyici gidiş-dönüş testleri (Plan 39b Task 6; Docker,
//! `PGT_TEST_URLS` yoksa atlanır).
//!
//! Her test kendi geçici veritabanlarını (`pgt_ddl_ps_<ana sürüm>_<etiket>`; yayıncı ve abone ayrı) ve rollerini kurar;
//! başarısız doğrulamadan sonra bile temizlenir (abonelikte `cleanup_replication`: abonelikler → slotlar →
//! veritabanları → roller). Slot adları `pgt_ddl_ps_<ana sürüm>_<ad>` (küme geneli).
//!
//! **Serileştirme:** abonelik içeren testler süreç genelinde `SUB_LOCK` ile sırayla koşar (`pg_stat_subscription`,
//! slotlar ve çoğaltma işçileri küme geneldir); kilit `guarded` gövdesi ve temizliği boyunca tutulur.
//! Publication testi kilitsizdir.
//!
//! **Sabit nokta (iki tür):** create → yükle → beklenen tanıma eşit (tablolar/yayınlar küme olarak); `alter(yüklü,
//! yüklü)` boş plan; `alter(eski, yeni)` → yükle → yeni. Abonelikli her adım `DdlManager::apply` ile (gizli bağlantı
//! dizgesi yalnız orada somutlaşır, transaction dışı ifadeler yalnız orada ayrı koşar); Publication adımları
//! üreticinin planını uygulayıcı gibi tek transaction'da (`Env::exec_tx`).
//!
//! **Gizlilik:** ayırt edici işaret `pgt_gizli_parola_7f3` ve matris kapsayıcısının gerçek parolası yüklenen tanımda,
//! önizlemede, `Debug`/JSON çıktısında, hata yükünde ve yakalanan `tracing` çıktısında bulunmaz.
//!
//! **Task 7 (yönetici entegrasyonu):** varsayılanlar, `find_created` (iki tür, doğru oid), gizli bağlantı dizgesinin
//! uçtan uca yolu (önizleme → kapı → somutlaştırma → uygulama; sunucu iletileri ve hata yükü sabit), kapılar (kilit,
//! onay, üretim etiketi, bayat tanım, değişen bağlantı maskesi, salt okunur) ve ipuçları (gözlenen SQLSTATE'ler).

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use common::{Env, cleanup_in, cleanup_replication, db_message, db_name_in, guarded, loopback_conninfo, servers, setup_in, wal_logical};
use pgt_core::Error;
use pgt_core::config::ServerConfig;
use pgt_core::connection::{ConnectionManager, SessionProfile, Target};
use pgt_core::registry::Registry;
use pgt_core::testing::{TestServer, admin_client};
use pgt_ddl::build;
use pgt_ddl::error_codes::{PASSWORD_NOT_USED, SECRET_CONNECTION_MISSING, SECRET_FAILURE_MESSAGE, SECRET_MESSAGE_HIDDEN};
use pgt_ddl::load::{SUBSCRIPTION_LOAD_IN_MSG, SUBSCRIPTION_PRIVILEGE_MSG};
use pgt_ddl::manager::{
    FIND_SUBSCRIPTION_SQL, PUBLICATION_PARTITIONED_HINT, PUBLICATION_SUPERUSER_HINT, READ_ONLY_PREFIX, SUBSCRIPTION_DROP_CONNECT_HINT,
    SUBSCRIPTION_SUPERUSER_HINT,
};
use pgt_ddl::*;
use tokio_postgres::Client;
use uuid::Uuid;

const PFX: &str = "pgt_ddl_ps";
const MARKER: &str = "pgt_gizli_parola_7f3";

static SUB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Kilitsiz test (Publication): temizlik `cleanup_in`.
macro_rules! docker_test {
    ($name:ident, $body:ident, $tag:literal) => {
        #[tokio::test]
        async fn $name() {
            let buf = capture();
            for ts in servers() {
                guarded($body(ts.clone()), cleanup_in(&ts, PFX, $tag)).await;
                assert_no_secret_logged(&buf, &ts);
            }
        }
    };
}

/// Abonelikli test: kilit `for ts in servers()` döngüsünün DIŞINDA alınır (tüm sunucular boyunca tutulur).
macro_rules! docker_test_sub {
    ($name:ident, $body:ident, [$($tag:literal),+]) => {
        #[tokio::test]
        async fn $name() {
            let buf = capture();
            let _lock = SUB_LOCK.lock().await;
            for ts in servers() {
                guarded($body(ts.clone()), cleanup_replication(&ts, PFX, &[$($tag),+])).await;
                assert_no_secret_logged(&buf, &ts);
            }
        }
    };
}

// ---- günlük yakalama ----

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Süreç genelinde abone (bir kez); ikilideki tüm testler aynı tamponu paylaşır.
fn capture() -> Buf {
    static BUF: OnceLock<Buf> = OnceLock::new();
    BUF.get_or_init(|| {
        let buf = Buf::default();
        let w = buf.clone();
        let subscriber = tracing_subscriber::fmt().with_writer(move || w.clone()).with_max_level(tracing::Level::TRACE).finish();
        tracing::subscriber::set_global_default(subscriber).expect("bu test ikilisinde başka global abone yok");
        buf
    })
    .clone()
}

/// Yakalanan günlükte işaret ve sunucu parolası yok (ileti metni yazdırılmaz).
fn assert_no_secret_logged(buf: &Buf, ts: &TestServer) {
    let out = String::from_utf8_lossy(&buf.0.lock().unwrap()).into_owned();
    assert!(!out.contains(MARKER), "günlükte gizli işaret var");
    if let Some(p) = ts.password.as_deref() {
        assert!(!out.contains(p), "günlükte sunucu parolası var");
    }
}

/// Metinde işaret ve (varsa) sunucu parolası yok; `what` yalnız bağlam etiketidir (metin yazdırılmaz).
fn assert_clean(text: &str, ts: &TestServer, what: &str) {
    assert!(!text.contains(MARKER), "{what}: gizli işaret sızdı");
    if let Some(p) = ts.password.as_deref() {
        assert!(!text.contains(p), "{what}: sunucu parolası sızdı");
    }
}

/// Tanımın `Debug` ve JSON biçimleri temiz.
fn assert_def_clean(d: &ObjectDef, ts: &TestServer, what: &str) {
    assert_clean(&format!("{d:?}"), ts, what);
    assert_clean(&serde_json::to_string(d).unwrap(), ts, what);
}

// ---- yardımcılar ----

fn s(x: &str) -> Option<String> {
    Some(x.to_string())
}

fn sqls(p: &Plan) -> Vec<&str> {
    p.statements.iter().map(|s| s.sql.as_str()).collect()
}

fn paths(e: &[FieldError]) -> Vec<&str> {
    e.iter().map(|e| e.path.as_str()).collect()
}

/// Sunucu iletisindeki SQLSTATE (`db_message` biçimi: "ileti (KOD)").
fn sqlstate(msg: &str) -> &str {
    msg.split_once('\n').map_or(msg, |(first, _)| first).rsplit_once('(').map_or("", |(_, c)| c.trim_end_matches(')'))
}

/// Karşılaştırma biçimi: Publication tabloları `(şema, ad)`, kolonları ve şemaları sıralı; Subscription yayınları
/// sıralı (yükleyici sırası ile beklenen sıra farklı olabilir; üretici küme olarak karşılaştırır).
fn norm(d: &ObjectDef) -> ObjectDef {
    match d.clone() {
        ObjectDef::Publication(mut x) => {
            x.tables.sort_by(|a, b| (&a.schema, &a.name).cmp(&(&b.schema, &b.name)));
            for t in &mut x.tables {
                if let Some(c) = &mut t.columns {
                    c.sort();
                }
            }
            x.schemas.sort();
            ObjectDef::Publication(x)
        }
        ObjectDef::Subscription(mut x) => {
            x.publications.sort();
            ObjectDef::Subscription(x)
        }
        other => other,
    }
}

async fn try_load(env: &Env, kind: ObjectKind, oid: u32) -> pgt_core::Result<ObjectDef> {
    load(&env.mgr, env.server, env.db_oid, ObjectRef { kind, oid }).await
}

async fn load_ok(env: &Env, kind: ObjectKind, oid: u32) -> ObjectDef {
    try_load(env, kind, oid).await.unwrap_or_else(|e| panic!("{kind:?} {oid} yüklenemedi: {e:?}"))
}

fn assert_noop(env: &Env, d: &ObjectDef) {
    let p = build::alter(d, d, &env.ctx(false)).unwrap_or_else(|e| panic!("noop reddedildi: {e:?}\n{d:?}"));
    assert!(p.statements.is_empty() && p.warnings.is_empty(), "boş plan bekleniyordu: {:?}\n{d:?}", sqls(&p));
}

fn balter(env: &Env, old: &ObjectDef, new: &ObjectDef) -> Plan {
    let p = build::alter(old, new, &env.ctx(false)).unwrap_or_else(|e| panic!("alter reddedildi: {e:?}\n  old: {old:?}\n  new: {new:?}"));
    for s in &p.statements {
        assert!(!s.sql.trim_end().ends_with(';'), "{}", s.sql);
    }
    p
}

/// Publication: `alter(old, new)` → tek transaction → yükle → `norm(yüklü) == norm(beklenen)` ve sabit nokta.
async fn step(env: &Env, oid: u32, old: &ObjectDef, new: &ObjectDef, expected: &ObjectDef, label: &str) -> ObjectDef {
    let p = balter(env, old, new);
    assert!(!p.statements.is_empty(), "{label}: boş plan");
    if let Err(e) = env.try_exec_tx(&p).await {
        panic!("{label}: {e}");
    }
    let l = load_ok(env, ObjectKind::Publication, oid).await;
    assert_eq!(norm(&l), norm(expected), "{label}");
    assert_noop(env, &l);
    l
}

async fn pub_oid(env: &Env, name: &str) -> u32 {
    env.admin.query_one("SELECT oid FROM pg_publication WHERE pubname = $1::text", &[&name]).await.unwrap().get(0)
}

async fn sub_oid(env: &Env, name: &str) -> u32 {
    let sql = "SELECT s.oid FROM pg_subscription s WHERE s.subname = $1::text \
               AND s.subdbid = (SELECT d.oid FROM pg_database d WHERE d.datname = current_database())";
    env.admin.query_one(sql, &[&name]).await.unwrap().get(0)
}

/// Slot adı: `pgt_ddl_ps_<ana sürüm>_<ad>` (küme geneli; temizlik bu önekle siler).
fn slot(env: &Env, name: &str) -> String {
    format!("{PFX}_{}_{name}", env.version / 10_000)
}

async fn slot_exists(admin: &Client, name: &str) -> bool {
    !admin.query("SELECT 1 FROM pg_replication_slots WHERE slot_name = $1::text", &[&name]).await.unwrap().is_empty()
}

/// Slot `active = false` olana dek (≤ 10 s) bekler.
async fn wait_slot_inactive(admin: &Client, name: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let rows = admin.query("SELECT active FROM pg_replication_slots WHERE slot_name = $1::text", &[&name]).await.unwrap();
        if rows.first().is_none_or(|r| !r.get::<_, bool>(0)) {
            return;
        }
        assert!(Instant::now() < deadline, "{name} slotu 10 s içinde serbest kalmadı");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

// ---- DdlManager ----

struct Fx {
    dm: DdlManager,
    _dir: tempfile::TempDir,
}

fn fx(env: &Env, ts: &TestServer) -> Fx {
    fx_with(env.mgr.clone(), ts.config.clone(), false, None)
}

/// Kayıttaki koruma bayraklarıyla (salt okunur kilit, üretim etiketi) yönetici; `mgr`/`config` başka rolle bağlı
/// yönetici için de kullanılır.
fn fx_with(mgr: Arc<ConnectionManager>, mut config: ServerConfig, locked: bool, label: Option<&str>) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let mut registry = Registry::load(dir.path().join("servers.json")).unwrap().registry;
    config.read_only_lock = locked;
    config.label = label.map(str::to_string);
    registry.upsert(config).unwrap();
    Fx { dm: DdlManager::new(mgr, Arc::new(RwLock::new(registry))), _dir: dir }
}

impl Fx {
    /// Önizler (önizleme temiz olmalı) ve onaylı uygular; `secret` gizli değer. Sonuç Debug/JSON temiz.
    async fn apply(&self, env: &Env, ts: &TestServer, req: &PlanRequest, secret: Option<&str>) -> ApplyOutcome {
        let view = self.dm.preview(env.server, env.db_oid, req).await.unwrap();
        assert!(view.errors.is_empty(), "önizleme hatası: {:?}", view.errors);
        assert_clean(&format!("{view:?}"), ts, "önizleme Debug");
        assert_clean(&serde_json::to_string(&view).unwrap(), ts, "önizleme JSON");
        let opts = ApplyOptions {
            apply_id: Uuid::new_v4(),
            lock_timeout_ms: 5000,
            expected_hash: view.hash.clone(),
            confirmed: true,
            confirmed_production: false,
            password: secret.map(to_secret),
        };
        assert_clean(&format!("{opts:?}"), ts, "ApplyOptions Debug");
        let out = self.dm.apply(env.server, env.db_oid, req, opts).await.unwrap_or_else(|e| panic!("uygulama reddedildi: {e:?}"));
        assert_clean(&format!("{out:?}"), ts, "sonuç Debug");
        assert_clean(&serde_json::to_string(&out).unwrap(), ts, "sonuç JSON");
        out
    }

    async fn applied(&self, env: &Env, ts: &TestServer, req: &PlanRequest, secret: Option<&str>, label: &str) -> Option<ObjectRef> {
        match self.apply(env, ts, req, secret).await {
            ApplyOutcome::Applied { created, .. } => created,
            out => panic!("{label}: uygulanmalıydı: {out:?}"),
        }
    }

    /// Önizleme hash'iyle, onaysız ve değersiz uygulama denemesi; `edit` seçenekleri değiştirir. Kapı reddi `Err` döner.
    async fn try_apply(&self, server: Uuid, db: u32, req: &PlanRequest, edit: impl FnOnce(&mut ApplyOptions)) -> pgt_core::Result<ApplyOutcome> {
        let view = self.dm.preview(server, db, req).await.unwrap();
        let mut opts = ApplyOptions {
            apply_id: Uuid::new_v4(),
            lock_timeout_ms: 5000,
            expected_hash: view.hash.clone(),
            confirmed: false,
            confirmed_production: false,
            password: None,
        };
        edit(&mut opts);
        self.dm.apply(server, db, req, opts).await
    }

    /// Başarısız uygulama: (sqlstate, failed_index, committed).
    async fn failed(&self, env: &Env, ts: &TestServer, req: &PlanRequest, secret: Option<&str>, label: &str) -> (Option<String>, u32, u32) {
        match self.apply(env, ts, req, secret).await {
            ApplyOutcome::Failed { sqlstate, failed_index, committed, .. } => (sqlstate, failed_index, committed),
            out => panic!("{label}: başarısız olmalıydı: {out:?}"),
        }
    }
}

/// `Secret` yalnızca IPC'den (JSON dizge) gelir; testte de aynı yol (değer hiçbir yere yazdırılmaz).
fn to_secret(s: &str) -> Secret {
    serde_json::from_value(serde_json::json!(s)).unwrap()
}

fn create_req(def: ObjectDef) -> PlanRequest {
    PlanRequest::Create { def, concurrently: false }
}

fn alter_req(kind: ObjectKind, oid: u32, old: &ObjectDef, new: ObjectDef) -> PlanRequest {
    PlanRequest::Alter { object: ObjectRef { kind, oid }, old: old.clone(), new }
}

fn drop_req(kind: ObjectKind, oid: u32, def: &ObjectDef, keep_slot: bool) -> PlanRequest {
    PlanRequest::Drop { object: ObjectRef { kind, oid }, def: def.clone(), cascade: false, force: false, concurrently: false, keep_slot }
}

// ================================================================================================================
// Publication
// ================================================================================================================

fn publication(v: u32, name: &str) -> PublicationDef {
    PublicationDef {
        name: name.into(),
        owner: None,
        all_tables: false,
        tables: vec![],
        schemas: vec![],
        publish: PublishOps { insert: true, update: true, delete: true, truncate: v >= 110000 },
        via_partition_root: false,
        publish_generated_columns: None,
        comment: None,
        editable: true,
        unsupported: vec![],
    }
}

fn ptable(name: &str) -> PublicationTable {
    PublicationTable { schema: "public".into(), name: name.into(), columns: None, row_filter: None }
}

fn pb(l: &ObjectDef) -> PublicationDef {
    match l {
        ObjectDef::Publication(x) => x.clone(),
        other => panic!("publication bekleniyordu: {other:?}"),
    }
}

/// Yükleyici biçimi: sahip `Some(me)`; PG 18+'da `publish_generated_columns` her zaman `Some`.
fn loaded_pub(env: &Env, d: &PublicationDef) -> ObjectDef {
    let mut x = d.clone();
    x.owner = x.owner.or_else(|| Some(env.me.clone()));
    if env.version >= 180000 {
        x.publish_generated_columns = Some(x.publish_generated_columns.unwrap_or(PublishGeneratedColumns::Excluded));
    }
    ObjectDef::Publication(x)
}

/// Create → yükle → beklenen (yükleyici biçimi) ve sabit nokta; yüklü tanım ve oid döner.
async fn create_pub(env: &Env, d: &PublicationDef, label: &str) -> (u32, ObjectDef) {
    let p = build::create(&ObjectDef::Publication(d.clone()), &env.ctx(false)).unwrap_or_else(|e| panic!("{label}: {e:?}"));
    if let Err(e) = env.try_exec_tx(&p).await {
        panic!("{label}: {e}");
    }
    let oid = pub_oid(env, &d.name).await;
    let l = load_ok(env, ObjectKind::Publication, oid).await;
    assert_eq!(norm(&l), norm(&loaded_pub(env, d)), "{label}");
    assert_noop(env, &l);
    (oid, l)
}

async fn publication_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "pub").await;
    let v = env.version;
    let k = ObjectKind::Publication;
    env.sql("CREATE TABLE t (id int PRIMARY KEY, v text, w text); CREATE TABLE u (id int, x text)").await;
    if v >= 130000 {
        env.sql("CREATE TABLE pt (id int PRIMARY KEY) PARTITION BY RANGE (id); CREATE TABLE pt1 PARTITION OF pt FOR VALUES FROM (0) TO (100)").await;
    }
    let dedicated = env.mgr.open_dedicated(env.server, Target::Database(env.db_oid), SessionProfile::Catalog).await.unwrap();

    // İki tablo (ters sırayla verilir; yükleyici ada göre sıralar) → load → eşit; load_in aynı.
    let d = PublicationDef { tables: vec![ptable("u"), ptable("t")], ..publication(v, "pgt_p") };
    let (oid, l) = create_pub(&env, &d, "iki tablo").await;
    let names: Vec<String> = pb(&l).tables.into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["t", "u"], "yükleyici ad sırası");
    let inner = load_in(&dedicated.client, v, ObjectRef { kind: k, oid }).await.unwrap();
    assert_eq!(inner, l, "load_in");

    // Tablo çıkar / ekle, rename, yorum, sahip.
    let new = ObjectDef::Publication(PublicationDef { tables: vec![ptable("t")], ..pb(&l) });
    let l = step(&env, oid, &l, &new, &new, "tablo çıkar").await;
    let new = ObjectDef::Publication(PublicationDef { tables: vec![ptable("t"), ptable("u")], ..pb(&l) });
    let l = step(&env, oid, &l, &new, &new, "tablo ekle").await;
    let new = ObjectDef::Publication(PublicationDef { name: "pgt_p2".into(), comment: s("yayın yorumu"), owner: s(&env.role), ..pb(&l) });
    let l = step(&env, oid, &l, &new, &new, "rename + yorum + sahip").await;

    // `SET (publish)`: işlem kapatma Destructive planı uygulanır; PG 11+ truncate.
    let mut ops = pb(&l).publish;
    ops.delete = false;
    if v >= 110000 {
        ops.truncate = false;
    }
    let new = ObjectDef::Publication(PublicationDef { publish: ops, comment: None, ..pb(&l) });
    let p = balter(&env, &l, &new);
    assert!(p.statements.iter().any(|s| s.sql.contains(" SET (publish = ") && s.risk == Risk::Destructive), "{:?}", sqls(&p));
    let l = step(&env, oid, &l, &new, &new, "publish kapat").await;
    let mut ops = pb(&l).publish;
    ops.delete = true;
    if v >= 110000 {
        ops.truncate = true;
    }
    let new = ObjectDef::Publication(PublicationDef { publish: ops, ..pb(&l) });
    step(&env, oid, &l, &new, &new, "publish aç").await;

    // Boş yayın; drop → yok.
    let (eoid, el) = create_pub(&env, &publication(v, "pgt_empty"), "boş yayın").await;
    env.exec_tx(&build::drop(&el, false, &env.ctx(false)).unwrap()).await;
    let e = try_load(&env, k, eoid).await.unwrap_err();
    assert!(matches!(&e, Error::NotFound(m) if m == "publication"), "{e:?}");
    let e = load_in(&dedicated.client, v, ObjectRef { kind: k, oid: eoid }).await.unwrap_err();
    assert!(matches!(&e, Error::NotFound(m) if m == "publication"), "{e:?}");
    // FOR ALL TABLES (süper kullanıcı): tablo listesi boş yüklenir.
    create_pub(&env, &PublicationDef { all_tables: true, ..publication(v, "pgt_all") }, "FOR ALL TABLES").await;

    // ONLY: kalıtım üst + çocuk; yayın yalnız üstü içerir → load yalnız üst.
    env.sql("CREATE TABLE par (id int PRIMARY KEY); CREATE TABLE chi () INHERITS (par)").await;
    let (_, l) = create_pub(&env, &PublicationDef { tables: vec![ptable("par")], ..publication(v, "pgt_only") }, "ONLY üst").await;
    assert_eq!(pb(&l).tables.len(), 1);
    // Dışarıdan ONLY'siz kurulan yayın: iki satır (çocuk kendi satırıyla) → sabit nokta.
    env.sql("CREATE PUBLICATION pgt_ext FOR TABLE par").await;
    let l = load_ok(&env, k, pub_oid(&env, "pgt_ext").await).await;
    let names: Vec<String> = pb(&l).tables.into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["chi", "par"]);
    assert_noop(&env, &l);

    // PG 13+: bölümlenmiş tablo + via root.
    if v >= 130000 {
        let d = PublicationDef { tables: vec![ptable("pt")], via_partition_root: true, ..publication(v, "pgt_root") };
        let (oid, l) = create_pub(&env, &d, "via root").await;
        let new = ObjectDef::Publication(PublicationDef { via_partition_root: false, ..pb(&l) });
        step(&env, oid, &l, &new, &new, "via root kapat").await;
    } else {
        eprintln!("via root adımı PG 13+ gerektirir, atlanıyor");
    }

    // PG 15+: kolon listesi + WHERE; TABLES IN SCHEMA (ayrı yayında); süzgeç değişimi; kolon sırası.
    if v >= 150000 {
        let t = PublicationTable { columns: Some(vec!["id".into(), "v".into()]), row_filter: s("id > 10"), ..ptable("t") };
        let d = PublicationDef { tables: vec![t], ..publication(v, "pgt_cols") };
        let p = build::create(&ObjectDef::Publication(d.clone()), &env.ctx(false)).unwrap();
        env.exec_tx(&p).await;
        let oid = pub_oid(&env, "pgt_cols").await;
        let l = load_ok(&env, k, oid).await;
        let lt = &pb(&l).tables[0];
        assert_eq!(lt.row_filter.as_deref(), Some("(id > 10)"), "pg_get_expr biçimi");
        assert_eq!(lt.columns.as_deref(), Some(&["id".to_string(), "v".to_string()][..]));
        assert_noop(&env, &l);
        // Süzgeç değişimi (DROP + ADD) → load → yeni.
        let mut x = pb(&l);
        x.tables[0].row_filter = s("id > 20");
        let new = ObjectDef::Publication(x.clone());
        let p = balter(&env, &l, &new);
        assert_eq!(p.statements.len(), 2, "{:?}", sqls(&p));
        x.tables[0].row_filter = s("(id > 20)");
        let l = step(&env, oid, &l, &new, &ObjectDef::Publication(x), "süzgeç değişimi").await;
        // Kolon listesi değişimi.
        let mut x = pb(&l);
        x.tables[0].columns = Some(vec!["id".into(), "w".into()]);
        let new = ObjectDef::Publication(x);
        step(&env, oid, &l, &new, &new, "kolon listesi değişimi").await;
        // Farklı sırayla verilen kolon listesi → load → küme eşit ve sabit nokta.
        let t = PublicationTable { columns: Some(vec!["w".into(), "id".into()]), ..ptable("t") };
        let (_, l) = create_pub(&env, &PublicationDef { tables: vec![t], ..publication(v, "pgt_cols2") }, "kolon sırası").await;
        assert_eq!(pb(&l).tables[0].columns.as_deref(), Some(&["id".to_string(), "w".to_string()][..]), "attnum sırası");
        // TABLES IN SCHEMA (ayrı yayın); şema ekle/çıkar.
        env.sql("CREATE SCHEMA s1; CREATE SCHEMA s2").await;
        let (oid, l) = create_pub(&env, &PublicationDef { schemas: vec!["s2".into(), "s1".into()], ..publication(v, "pgt_sch") }, "şemalar").await;
        assert_eq!(pb(&l).schemas, ["s1", "s2"], "şema ad sırası");
        let new = ObjectDef::Publication(PublicationDef { schemas: vec!["s1".into()], tables: vec![ptable("u")], ..pb(&l) });
        step(&env, oid, &l, &new, &new, "şema çıkar + tablo ekle").await;
    } else {
        eprintln!("kolon listesi/WHERE/TABLES IN SCHEMA adımları PG 15+ gerektirir, atlanıyor");
    }

    // PG 18: publish_generated_columns = stored → none (tırnaksız yazım sunucuda kabul edilir).
    if v >= 180000 {
        env.sql("CREATE TABLE g (id int PRIMARY KEY, x int GENERATED ALWAYS AS (id * 2) STORED)").await;
        let d = PublicationDef {
            tables: vec![ptable("g")],
            publish_generated_columns: Some(PublishGeneratedColumns::Stored),
            ..publication(v, "pgt_gen")
        };
        let p = build::create(&ObjectDef::Publication(d.clone()), &env.ctx(false)).unwrap();
        assert!(p.statements[0].sql.contains("publish_generated_columns = stored"), "{:?}", sqls(&p));
        let (oid, l) = create_pub(&env, &d, "gencols stored").await;
        let new = ObjectDef::Publication(PublicationDef { publish_generated_columns: Some(PublishGeneratedColumns::Excluded), ..pb(&l) });
        let p = balter(&env, &l, &new);
        assert_eq!(sqls(&p), ["ALTER PUBLICATION pgt_gen SET (publish_generated_columns = none)"]);
        step(&env, oid, &l, &new, &new, "gencols none").await;
    } else {
        eprintln!("publish_generated_columns adımı PG 18 gerektirir, atlanıyor");
    }
}

docker_test!(publication_create_load_alter_roundtrip, publication_body, "pub");

// ================================================================================================================
// Subscription
// ================================================================================================================

/// Create varsayılanları (sürüm bağlamlı: PG 18 `streaming = parallel`).
fn subscription(v: u32, name: &str, pubs: &[&str]) -> SubscriptionDef {
    SubscriptionDef {
        name: name.into(),
        owner: None,
        connection: PasswordChange::Set,
        connection_masked: None,
        password_set: None,
        publications: pubs.iter().map(|p| p.to_string()).collect(),
        enabled: true,
        slot_name: None,
        no_slot: false,
        create_slot: true,
        copy_data: true,
        connect: true,
        synchronous_commit: SubSyncCommit::Off,
        binary: false,
        streaming: if v >= 180000 { SubStreaming::Parallel } else { SubStreaming::Off },
        two_phase: false,
        disable_on_error: false,
        origin: SubOrigin::Any,
        password_required: true,
        run_as_owner: false,
        failover: false,
        comment: None,
        editable: true,
        unsupported: vec![],
        refresh_publication: None,
    }
}

/// Bağlanmadan, slotsuz, devre dışı create biçimi (Docker'da yayıncıya hiç bağlanmaz).
fn offline(v: u32, name: &str, pubs: &[&str]) -> SubscriptionDef {
    SubscriptionDef { enabled: false, no_slot: true, create_slot: false, copy_data: false, connect: false, ..subscription(v, name, pubs) }
}

fn sb(l: &ObjectDef) -> SubscriptionDef {
    match l {
        ObjectDef::Subscription(x) => x.clone(),
        other => panic!("subscription bekleniyordu: {other:?}"),
    }
}

/// Yükleyici biçimi: `keep`, maske durumu (bağlantı dizgesinden; değer yazdırılmaz), create-only alanlar `true`,
/// sahip `Some(me)`, slot adı yoksa ve slotluysa abonelik adı.
fn loaded_sub(env: &Env, d: &SubscriptionDef, conninfo: &str) -> SubscriptionDef {
    let (masked, password_set) = pgt_catalog::mask::conninfo_mask_state(conninfo);
    let mut x = d.clone();
    x.connection = PasswordChange::Keep;
    x.connection_masked = Some(masked);
    x.password_set = password_set;
    x.create_slot = true;
    x.copy_data = true;
    x.connect = true;
    x.owner = x.owner.or_else(|| Some(env.me.clone()));
    if !x.no_slot && x.slot_name.is_none() {
        x.slot_name = Some(x.name.clone());
    }
    x
}

/// Abone (`sub_tag`) ve yayıncı (`pub_tag`) ortamları; önce önceki çalıştırmanın artıkları temizlenir.
async fn pair(ts: &TestServer, sub_tag: &str, pub_tag: &str) -> (Env, Env) {
    cleanup_replication(ts, PFX, &[sub_tag, pub_tag]).await;
    (setup_in(ts, PFX, sub_tag).await, setup_in(ts, PFX, pub_tag).await)
}

/// Create (DdlManager, gizli bağlantı) → `Applied` → yükle → beklenen ve sabit nokta; (oid, yüklü) döner.
async fn create_sub(f: &Fx, env: &Env, ts: &TestServer, d: &SubscriptionDef, conninfo: &str, label: &str) -> (u32, ObjectDef) {
    let created = f.applied(env, ts, &create_req(ObjectDef::Subscription(d.clone())), Some(conninfo), label).await;
    let oid = sub_oid(env, &d.name).await;
    // `find_created` (Task 7): bağlı veritabanındaki abonelik, doğru oid (testler süper kullanıcıyla: okuma izni var).
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::Subscription, oid }), "{label}");
    let l = load_ok(env, ObjectKind::Subscription, oid).await;
    assert_def_clean(&l, ts, label);
    assert_eq!(norm(&l), norm(&ObjectDef::Subscription(loaded_sub(env, d, conninfo))), "{label}");
    assert_noop(env, &l);
    (oid, l)
}

/// Abonelik adımı (DdlManager): `alter(old, new)` → `Applied` → yükle → `norm(yüklü) == norm(beklenen)` ve sabit nokta.
#[allow(clippy::too_many_arguments)]
async fn sstep(f: &Fx, env: &Env, ts: &TestServer, oid: u32, old: &ObjectDef, new: &SubscriptionDef, expected: &SubscriptionDef, secret: Option<&str>, label: &str) -> ObjectDef {
    let new = ObjectDef::Subscription(new.clone());
    let p = balter(env, old, &new);
    assert!(!p.statements.is_empty(), "{label}: boş plan");
    f.applied(env, ts, &alter_req(ObjectKind::Subscription, oid, old, new), secret, label).await;
    let l = load_ok(env, ObjectKind::Subscription, oid).await;
    assert_def_clean(&l, ts, label);
    assert_eq!(norm(&l), norm(&ObjectDef::Subscription(expected.clone())), "{label}");
    assert_noop(env, &l);
    l
}

/// Düz alan değişimi: beklenen = yeni (bağlantı `keep`).
async fn sstep_plain(f: &Fx, env: &Env, ts: &TestServer, oid: u32, old: &ObjectDef, new: SubscriptionDef, label: &str) -> ObjectDef {
    sstep(f, env, ts, oid, old, &new, &new, None, label).await
}

async fn sub_tx_body(ts: TestServer) {
    let (env, pubenv) = pair(&ts, "subt", "subp").await;
    let f = fx(&env, &ts);
    let v = env.version;
    pubenv.sql("CREATE TABLE t (id int PRIMARY KEY, v text); CREATE PUBLICATION pa FOR TABLE t; CREATE PUBLICATION pb FOR TABLE t").await;
    let pubdb = db_name_in(&ts, PFX, "subp").await;
    let (host, port, dbname, user) = loopback_conninfo(&ts, &pubdb).await;
    let conn = format!("host={host} port={port} dbname={dbname} user={user} password={MARKER}");
    let conn_nopw = format!("host={host} port={port} dbname={dbname} user={user}");

    let d = offline(v, "pgt_s", &["pa"]);
    let (oid, l) = create_sub(&f, &env, &ts, &d, &conn, "create (transaction içi)").await;
    let x = sb(&l);
    let masked = x.connection_masked.clone().unwrap();
    assert!(masked.contains("password=********") && !masked.contains(MARKER), "maske biçimi");
    assert_eq!((x.password_set, x.connection), (Some(true), PasswordChange::Keep));
    assert!(x.create_slot && x.copy_data && x.connect && x.no_slot && x.slot_name.is_none() && !x.enabled);

    let l = sstep_plain(&f, &env, &ts, oid, &l, SubscriptionDef { name: "pgt_s2".into(), ..sb(&l) }, "rename").await;
    let new = SubscriptionDef { publications: vec!["pb".into(), "pa".into()], ..sb(&l) };
    let p = balter(&env, &l, &ObjectDef::Subscription(new.clone()));
    // PG 10 dahil `WITH (refresh = false)` (yayımlanan PG 10 `SKIP REFRESH` tanımaz).
    assert!(p.statements.iter().any(|s| s.sql.contains("SET PUBLICATION") && s.sql.ends_with("WITH (refresh = false)")), "{:?}", sqls(&p));
    let l = sstep_plain(&f, &env, &ts, oid, &l, new, "yayın kümesi").await;
    let l = sstep_plain(&f, &env, &ts, oid, &l, SubscriptionDef { synchronous_commit: SubSyncCommit::Local, ..sb(&l) }, "synchronous_commit").await;
    let mut l = l;
    if v >= 140000 {
        l = sstep_plain(&f, &env, &ts, oid, &l, SubscriptionDef { binary: true, streaming: SubStreaming::On, ..sb(&l) }, "binary + streaming on").await;
    }
    if v >= 150000 {
        l = sstep_plain(&f, &env, &ts, oid, &l, SubscriptionDef { disable_on_error: true, ..sb(&l) }, "disable_on_error").await;
    }
    if v >= 160000 {
        let new = SubscriptionDef {
            streaming: SubStreaming::Parallel,
            origin: SubOrigin::LocalOnly,
            password_required: false,
            run_as_owner: true,
            ..sb(&l)
        };
        l = sstep_plain(&f, &env, &ts, oid, &l, new, "parallel + origin + password_required + run_as_owner").await;
    }
    // Yorum; sahip süper kullanıcı test rolü (PG 10–15 abonelik sahibinin süper kullanıcı olmasını ister).
    let su = format!("{}_su", env.role);
    env.sql(&format!("CREATE ROLE {su} SUPERUSER")).await;
    let l = sstep_plain(&f, &env, &ts, oid, &l, SubscriptionDef { comment: s("abonelik yorumu"), owner: s(&su), ..sb(&l) }, "yorum + sahip").await;
    // slot_name NONE → ad (devre dışı; slot yaratılmaz).
    let x_slot = slot(&env, "x");
    let new = SubscriptionDef { no_slot: false, slot_name: Some(x_slot.clone()), ..sb(&l) };
    let l = sstep_plain(&f, &env, &ts, oid, &l, new, "slot_name NONE → ad").await;
    assert!(!slot_exists(&env.admin, &x_slot).await, "slot yaratılmamalı");

    // connection = set (parolasız) → password_set = Some(false); tekrar parolalı → Some(true).
    let new = SubscriptionDef { connection: PasswordChange::Set, ..sb(&l) };
    let exp = SubscriptionDef { connection: PasswordChange::Keep, ..loaded_sub(&env, &sb(&l), &conn_nopw) };
    let l = sstep(&f, &env, &ts, oid, &l, &new, &exp, Some(&conn_nopw), "bağlantı parolasız").await;
    assert_eq!(sb(&l).password_set, Some(false));
    let new = SubscriptionDef { connection: PasswordChange::Set, ..sb(&l) };
    let exp = loaded_sub(&env, &sb(&l), &conn);
    let l = sstep(&f, &env, &ts, oid, &l, &new, &exp, Some(&conn), "bağlantı parolalı").await;
    assert_eq!(sb(&l).password_set, Some(true));

    // PG 17+: failover slotsuz/etkin abonelikte üreticide alan hatası (sunucu davranışı slot varyantında doğrulanır).
    if v >= 170000 {
        let e = build::alter(&l, &ObjectDef::Subscription(SubscriptionDef { failover: true, ..sb(&l) }), &env.ctx(false));
        assert!(e.is_ok(), "devre dışı, slotlu: üretici kabul eder: {e:?}");
    }

    // PG 16+ password_required: süper kullanıcı olmayan sahip + parolasız bağlantı dizgesi.
    if v >= 160000 {
        password_required_probe(&f, &env, &ts, &conn, &conn_nopw).await;
    } else {
        eprintln!("password_required adımı PG 16+ gerektirir, atlanıyor");
    }
}

/// Doğrulama maddesi 2 (PG 16+): sahibi süper kullanıcı olmayan abonelikte `password_required = true` iken parolasız
/// yeni bağlantı dizgesi reddedilir; CONNECTION `SET (password_required = false)`'tan ÖNCE yazıldığından ikisi tek
/// planda da reddedilir; önce `password_required = false`, sonra parolasız dizge çalışır.
async fn password_required_probe(f: &Fx, env: &Env, ts: &TestServer, conn: &str, conn_nopw: &str) {
    let v = env.version;
    let db = db_name_in(ts, PFX, "subt").await;
    env.sql(&format!("GRANT CREATE ON DATABASE {db} TO {r}; GRANT pg_create_subscription TO {r}", r = env.role)).await;
    let (oid, l) = create_sub(f, env, ts, &offline(v, "pgt_np", &["pa"]), conn, "np create").await;
    let l = sstep_plain(f, env, ts, oid, &l, SubscriptionDef { owner: s(&env.role), ..sb(&l) }, "np sahip (süper kullanıcı değil)").await;
    let req = alter_req(ObjectKind::Subscription, oid, &l, ObjectDef::Subscription(SubscriptionDef { connection: PasswordChange::Set, ..sb(&l) }));
    let (code, idx, committed) = f.failed(env, ts, &req, Some(conn_nopw), "parolasız dizge").await;
    eprintln!("PG {}: password_required + parolasız dizge → {code:?}", v / 10_000);
    assert_eq!((code.as_deref(), idx, committed), (Some("2F003"), 0, 0));
    let both = SubscriptionDef { connection: PasswordChange::Set, password_required: false, ..sb(&l) };
    let p = balter(env, &l, &ObjectDef::Subscription(both.clone()));
    assert!(p.statements[0].sql.contains(" CONNECTION ") && p.statements[1].sql.contains("password_required = false"), "{:?}", sqls(&p));
    let req = alter_req(ObjectKind::Subscription, oid, &l, ObjectDef::Subscription(both));
    let (code, idx, _) = f.failed(env, ts, &req, Some(conn_nopw), "tek plan").await;
    assert_eq!((code.as_deref(), idx), (Some("2F003"), 0));
    let l = sstep_plain(f, env, ts, oid, &l, SubscriptionDef { password_required: false, ..sb(&l) }, "password_required kapat").await;
    let new = SubscriptionDef { connection: PasswordChange::Set, ..sb(&l) };
    let exp = SubscriptionDef { connection: PasswordChange::Keep, ..loaded_sub(env, &sb(&l), conn_nopw) };
    let l = sstep(f, env, ts, oid, &l, &new, &exp, Some(conn_nopw), "parolasız dizge (password_required = false)").await;
    assert_eq!(sb(&l).password_set, Some(false));
}

docker_test_sub!(subscription_in_transaction_roundtrip, sub_tx_body, ["subt", "subp"]);

/// Satır abonede ≤ 30 s içinde görünür mü.
async fn wait_row(env: &Env, id: i32) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let n: i64 = env.admin.query_one("SELECT count(*) FROM t WHERE id = $1", &[&id]).await.unwrap().get(0);
        if n > 0 {
            return;
        }
        assert!(Instant::now() < deadline, "satır {id} 30 s içinde çoğaltılmadı");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn slot_body(ts: TestServer) {
    if !wal_logical(&ts).await {
        return;
    }
    let Some(real) = ts.password.clone() else {
        eprintln!("sunucu parolası yok, slot varyantı atlanıyor");
        return;
    };
    let (env, pubenv) = pair(&ts, "subs", "subq").await;
    let f = fx(&env, &ts);
    let v = env.version;
    let maint = admin_client(&ts, &ts.config.maintenance_db).await;
    let (s1, s2) = (slot(&env, "s1"), slot(&env, "s2"));
    pubenv.sql("CREATE TABLE t (id int PRIMARY KEY, v text); CREATE PUBLICATION pgt_p FOR TABLE t").await;
    pubenv.admin.execute("SELECT pg_create_logical_replication_slot($1::text, 'pgoutput')", &[&s1]).await.unwrap();
    env.sql("CREATE TABLE t (id int PRIMARY KEY, v text)").await;
    let pubdb = db_name_in(&ts, PFX, "subq").await;
    let (host, port, dbname, user) = loopback_conninfo(&ts, &pubdb).await;
    let conn = format!("host={host} port={port} dbname={dbname} user={user} password={real}");

    // connect = true, create_slot = false (transaction içi), copy_data = false, etkin, slot s1.
    let d = SubscriptionDef { create_slot: false, copy_data: false, slot_name: Some(s1.clone()), ..subscription(v, "pgt_live", &["pgt_p"]) };
    let p = build::create(&ObjectDef::Subscription(d.clone()), &env.ctx(false)).unwrap();
    assert!(p.statements[0].transactional, "create_slot = false: transaction içi");
    let (oid, l) = create_sub(&f, &env, &ts, &d, &conn, "slotlu create").await;
    // Somutlaştırılan bağlantı doğru yere gider: yayıncıdaki satır abonede görünür.
    pubenv.sql("INSERT INTO t VALUES (1, 'a')").await;
    wait_row(&env, 1).await;

    // REFRESH (copy_data = false) → tek transaction dışı ifade.
    let new = SubscriptionDef { refresh_publication: Some(RefreshPublication { copy_data: false }), ..sb(&l) };
    let p = balter(&env, &l, &ObjectDef::Subscription(new.clone()));
    assert_eq!(p.statements.len(), 1, "{:?}", sqls(&p));
    assert!(!p.statements[0].transactional && p.statements[0].sql.contains("REFRESH PUBLICATION WITH (copy_data = false)"));
    let l = sstep(&f, &env, &ts, oid, &l, &new, &sb(&l), None, "REFRESH").await;

    // PG 17+ failover (doğrulama maddesi 1): sunucu kuralları ham SQL ile, sonra üreticinin planı.
    let l = if v >= 170000 { failover_probe(&f, &env, &ts, &maint, oid, l, &s1).await } else { l };

    // Normal drop: önce devre dışı (slot serbest kalsın), sonra tek transaction dışı DROP → uzak slot silinir.
    let l = sstep_plain(&f, &env, &ts, oid, &l, SubscriptionDef { enabled: false, ..sb(&l) }, "devre dışı").await;
    wait_slot_inactive(&maint, &s1).await;
    let p = build::drop(&l, false, &env.ctx(false)).unwrap();
    assert_eq!(p.statements.len(), 1);
    assert!(!p.statements[0].transactional, "slotlu DROP transaction dışı");
    f.applied(&env, &ts, &drop_req(ObjectKind::Subscription, oid, &l, false), None, "slotlu drop").await;
    assert!(!slot_exists(&maint, &s1).await, "uzak slot silinmeliydi");
    let e = try_load(&env, ObjectKind::Subscription, oid).await.unwrap_err();
    assert!(matches!(&e, Error::NotFound(m) if m == "subscription"), "{e:?}");

    // keepSlot (doğrulama maddesi 3): etkin abonelik + s2 → üç ifade transaction içinde.
    pubenv.admin.execute("SELECT pg_create_logical_replication_slot($1::text, 'pgoutput')", &[&s2]).await.unwrap();
    let d = SubscriptionDef { create_slot: false, copy_data: false, slot_name: Some(s2.clone()), ..subscription(v, "pgt_keep", &["pgt_p"]) };
    let (oid, l) = create_sub(&f, &env, &ts, &d, &conn, "keepSlot create").await;
    pubenv.sql("INSERT INTO t VALUES (2, 'b')").await;
    wait_row(&env, 2).await;
    let p = build::drop_with(&l, build::DropOptions { keep_slot: true, ..Default::default() }, &env.ctx(false)).unwrap();
    assert_eq!(p.statements.len(), 3, "{:?}", sqls(&p));
    assert!(p.statements.iter().all(|s| s.transactional), "keepSlot üçlüsü transaction içi");
    f.applied(&env, &ts, &drop_req(ObjectKind::Subscription, oid, &l, true), None, "keepSlot drop").await;
    assert!(try_load(&env, ObjectKind::Subscription, oid).await.is_err(), "abonelik silinmeliydi");
    assert!(slot_exists(&maint, &s2).await, "uzak slot kalmalıydı");
    wait_slot_inactive(&maint, &s2).await;
    maint.execute("SELECT pg_drop_replication_slot($1::text)", &[&s2]).await.unwrap();
}

/// PG 17+ failover: (a) etkin abonelikte `SET (failover)` reddedilir; (b) devre dışı abonelikte transaction bloğu
/// içinde reddedilir (25001); (c) slotsuz abonelikte reddedilir; sonra üreticinin planı: DISABLE → failover (ayrı,
/// transaction dışı) → ENABLE; yayıncıdaki slotun `failover` bayrağı açılır.
async fn failover_probe(f: &Fx, env: &Env, ts: &TestServer, maint: &Client, oid: u32, l: ObjectDef, slot_name: &str) -> ObjectDef {
    let major = env.version / 10_000;
    let q = quote_ident(&sb(&l).name);
    let e = env.try_sql(&format!("ALTER SUBSCRIPTION {q} SET (failover = true)")).await.unwrap_err();
    eprintln!("PG {major}: failover etkin abonelik → {}", sqlstate(&e));
    assert!(e.contains("enabled subscription"), "etkin abonelik: {e}");
    // Üretici aynı durumu alan hatasıyla önler.
    let err = build::alter(&l, &ObjectDef::Subscription(SubscriptionDef { failover: true, ..sb(&l) }), &env.ctx(false)).unwrap_err();
    assert_eq!(paths(&err), ["failover"]);

    let l = sstep_plain(f, env, ts, oid, &l, SubscriptionDef { enabled: false, ..sb(&l) }, "failover öncesi devre dışı").await;
    let e = env.try_sql(&format!("BEGIN; ALTER SUBSCRIPTION {q} SET (failover = true); COMMIT")).await.unwrap_err();
    env.sql("ROLLBACK").await;
    eprintln!("PG {major}: failover transaction içi → {}", sqlstate(&e));
    assert_eq!(sqlstate(&e), "25001", "{e}");

    env.sql("CREATE SUBSCRIPTION pgt_noslot CONNECTION 'host=127.0.0.1 port=1 dbname=x user=u' PUBLICATION p WITH (connect = false, slot_name = NONE)").await;
    let e = env.try_sql("ALTER SUBSCRIPTION pgt_noslot SET (failover = true)").await.unwrap_err();
    eprintln!("PG {major}: failover slotsuz → {}", sqlstate(&e));
    assert!(e.contains("slot name"), "slotsuz: {e}");
    env.sql("DROP SUBSCRIPTION pgt_noslot").await;

    // Üreticinin planı (devre dışı → failover ayrı, transaction dışı).
    let new = SubscriptionDef { failover: true, ..sb(&l) };
    let p = balter(env, &l, &ObjectDef::Subscription(new.clone()));
    assert_eq!(p.statements.len(), 1, "{:?}", sqls(&p));
    assert!(!p.statements[0].transactional);
    let l = sstep_plain(f, env, ts, oid, &l, new, "failover").await;
    let on: bool = maint.query_one("SELECT failover FROM pg_replication_slots WHERE slot_name = $1::text", &[&slot_name]).await.unwrap().get(0);
    assert!(on, "yayıncı slotunda failover açılmalıydı");
    sstep_plain(f, env, ts, oid, &l, SubscriptionDef { enabled: true, ..sb(&l) }, "failover sonrası etkin").await
}

docker_test_sub!(subscription_slot_refresh_drop_keep_slot, slot_body, ["subs", "subq"]);

// ================================================================================================================
// Okuma izni (kısıtlı rol) ve load_in
// ================================================================================================================

async fn readable(c: &Client, col: &str) -> bool {
    c.query_one("SELECT has_column_privilege('pg_catalog.pg_subscription'::regclass, $1::text, 'SELECT')", &[&col]).await.unwrap().get(0)
}

async fn column_exists(c: &Client, col: &str) -> bool {
    let sql = "SELECT 1 FROM pg_attribute WHERE attrelid = 'pg_catalog.pg_subscription'::regclass AND attname = $1::text AND NOT attisdropped";
    !c.query(sql, &[&col]).await.unwrap().is_empty()
}

async fn permission_body(ts: TestServer) {
    cleanup_replication(&ts, PFX, &["perm", "perm2"]).await;
    let env = setup_in(&ts, PFX, "perm").await;
    let f = fx(&env, &ts);
    let v = env.version;
    let conn = format!("host=127.0.0.1 port=1 dbname=x user=u password={MARKER}");
    let (oid, l) = create_sub(&f, &env, &ts, &offline(v, "pgt_perm", &["p"]), &conn, "perm create").await;
    assert_eq!(sb(&l).password_set, Some(true));

    // load_in (süper kullanıcı istemcisi) → Invalid.
    let dedicated = env.mgr.open_dedicated(env.server, Target::Database(env.db_oid), SessionProfile::Catalog).await.unwrap();
    let e = load_in(&dedicated.client, v, ObjectRef { kind: ObjectKind::Subscription, oid }).await.unwrap_err();
    assert!(matches!(&e, Error::Invalid(m) if m == SUBSCRIPTION_LOAD_IN_MSG), "{e:?}");

    // Giriş yapabilen süper kullanıcı olmayan rol, ayrı ConnectionManager.
    let pw = format!("Pw{}", Uuid::new_v4().simple());
    env.sql(&format!("ALTER ROLE {} LOGIN PASSWORD {}", env.role, quote_literal(&pw))).await;
    let mut config = ts.config.clone();
    config.id = Uuid::new_v4();
    config.username = env.role.clone();
    let mgr = Arc::new(ConnectionManager::new());
    mgr.connect(config.clone(), Some(pw)).await.expect("test rolüyle bağlanılamadı");
    let db = db_name_in(&ts, PFX, "perm").await;
    let limited = admin_client(&ts, &db).await;
    limited.batch_execute(&format!("SET ROLE {}", env.role)).await.unwrap();
    let limited = &limited;

    let required = ["subname", "subowner", "subenabled", "subpublications", "subslotname", "subsynccommit"];
    let options = [
        ("subbinary", 140000),
        ("substream", 140000),
        ("subtwophasestate", 150000),
        ("subdisableonerr", 150000),
        ("suborigin", 160000),
        ("subpasswordrequired", 160000),
        ("subrunasowner", 160000),
        ("subfailover", 170000),
    ];
    let mut required_ok = true;
    for c in required {
        required_ok &= readable(limited, c).await;
    }
    let mut options_ok = true;
    for (c, min) in options {
        if v >= min {
            assert!(column_exists(limited, c).await, "{c} PG {} sütunu olmalı", v / 10_000);
            options_ok &= readable(limited, c).await;
        }
    }
    let oid_readable = readable(limited, "oid").await;
    eprintln!(
        "PG {}: kısıtlı rol oid okunur = {oid_readable}, zorunlu sütunlar = {required_ok}, seçenekler = {options_ok}, subconninfo = {}",
        v / 10_000,
        readable(limited, "subconninfo").await
    );
    assert!(!readable(limited, "subconninfo").await, "subconninfo kısıtlı role kapalı olmalı");

    // Varsayılan yetkilerle sürüm beklentisi (Task 6 gözlemi; `has_column_privilege`'den bağımsız sabit): PG 10–13'te
    // `subsynccommit` herkese açık değildir → `Invalid`; PG 14+'ta modellenen tüm sütunlar (subconninfo hariç) açıktır
    // → düzenlenebilir.
    let object = ObjectRef { kind: ObjectKind::Subscription, oid };
    let r = load(&mgr, config.id, env.db_oid, object).await;
    if v < 140000 {
        assert!(!required_ok, "PG {}: subsynccommit kısıtlı role kapalı olmalı", v / 10_000);
        let e = r.unwrap_err();
        assert!(matches!(&e, Error::Invalid(m) if m == SUBSCRIPTION_PRIVILEGE_MSG), "{e:?}");
    } else {
        assert!(required_ok && options_ok, "PG {}: modellenen sütunlar okunabilir olmalı", v / 10_000);
        let r = r.unwrap_or_else(|e| panic!("kısıtlı yükleme: {e:?}"));
        assert_limited_load(&env, &ts, &l, &r);
    }
    // `find_created` okuma iznine uyar: PG 10–13'te kısıtlı rol `oid`'i okuyamaz (42501 → en iyi çaba `None`).
    let found = limited.query_opt(FIND_SUBSCRIPTION_SQL, &[&"pgt_perm"]).await;
    eprintln!("PG {}: kısıtlı rolle FIND_SUBSCRIPTION_SQL → {}", v / 10_000, if found.is_ok() { "okunur" } else { "42501" });
    assert_eq!(found.is_ok(), oid_readable, "oid okunabilirliği ile arama uyumlu");

    // `SUB_BY_STATS` yedeği (Karar 16): `oid` okunamaz, zorunlu sütunlar okunur. Sütun yetkileri yalnız bu test
    // veritabanının `pg_class` satırında değişir (paylaşılan katalogun ACL'si veritabanına özgüdür; veritabanı silinince
    // gider). PG 10–13: rol `subsynccommit`'i okuyamaz → verilir; PG 12+ `oid` sıradan sütundur, açıksa geri alınır.
    if v < 140000 {
        env.sql(&format!("GRANT SELECT (subsynccommit) ON pg_catalog.pg_subscription TO {}", env.role)).await;
    }
    if oid_readable {
        env.sql("REVOKE SELECT (oid) ON pg_catalog.pg_subscription FROM PUBLIC").await;
    }
    assert!(!readable(limited, "oid").await, "oid okunamamalı");
    for c in required {
        assert!(readable(limited, c).await, "{c} okunabilmeli");
    }
    let e = limited.query("SELECT s.oid FROM pg_catalog.pg_subscription s", &[]).await.unwrap_err();
    assert_eq!(e.code().map(|c| c.code()), Some("42501"), "oid süzgeci 42501 vermeli (yedek yol)");
    let r = load(&mgr, config.id, env.db_oid, object).await.unwrap_or_else(|e| panic!("yedek yükleme: {e:?}"));
    assert_limited_load(&env, &ts, &l, &r);
    // Ad başka veritabanında da varsa yedek eşleşmez → NotFound (yanlış nesne yüklenmez).
    let other = setup_in(&ts, PFX, "perm2").await;
    other.sql("CREATE SUBSCRIPTION pgt_perm CONNECTION 'host=127.0.0.1 port=1 dbname=x user=u' PUBLICATION p WITH (connect = false, slot_name = NONE)").await;
    let e = load(&mgr, config.id, env.db_oid, object).await.unwrap_err();
    assert!(matches!(&e, Error::NotFound(m) if m == "subscription"), "{e:?}");
    // Süper kullanıcı oid süzgeciyle yine doğru aboneliği yükler.
    assert_eq!(load_ok(&env, ObjectKind::Subscription, oid).await, l);

    // Son inceleme M3: `subconninfo`'daki geçersiz UTF-8 aboneliği salt okunur yapmaz (maske kayıplı dizgeden). UTF8
    // veritabanı metin girişini doğrular; geçersiz bayt dizisi yalnız PG 14+'ın kestiği multirange adından
    // (`name → text` doğrulamasız) kurulabilir.
    if v >= 140000 {
        let range = pgt_core::testing::invalid_utf8_range_name();
        env.sql(&format!(
            "CREATE TYPE public.\"{range}\" AS RANGE (SUBTYPE = int4);
             UPDATE pg_catalog.pg_subscription SET subconninfo = subconninfo || ' application_name=' || (
               SELECT t.typname::text FROM pg_catalog.pg_range r JOIN pg_catalog.pg_type t ON t.oid = r.rngmultitypid
               JOIN pg_catalog.pg_type rt ON rt.oid = r.rngtypid WHERE rt.typname = '{range}')
             WHERE oid = {oid}"
        ))
        .await;
        let x = sb(&load_ok(&env, ObjectKind::Subscription, oid).await);
        assert!(x.editable && x.unsupported.is_empty(), "geçersiz UTF-8 conninfo salt okunur yapmamalı: {:?}", x.unsupported);
        let masked = x.connection_masked.as_deref().unwrap_or_default();
        assert!(masked.contains('\u{FFFD}'), "conninfo geçersiz bayt taşımalı (test kurgusu)");
        assert!(!masked.contains(MARKER) && x.password_set == Some(true));
        assert_eq!(SubscriptionDef { connection_masked: None, ..x }, SubscriptionDef { connection_masked: None, ..sb(&l) });
    } else {
        eprintln!("PG {}: geçersiz UTF-8 conninfo adımı PG 14+ gerektirir, atlanıyor", v / 10_000);
    }
}

/// Kısıtlı rolün yüklemesi: subconninfo okunamaz (maske/parola durumu `None`), tanım düzenlenebilir ve bağlantı dışı
/// alanlar süper kullanıcı yüklemesine eşit; sabit nokta.
fn assert_limited_load(env: &Env, ts: &TestServer, su: &ObjectDef, r: &ObjectDef) {
    assert_def_clean(r, ts, "kısıtlı yükleme");
    let x = sb(r);
    assert_eq!((x.connection_masked.as_deref(), x.password_set), (None, None), "subconninfo okunamıyor");
    assert!(x.editable && x.unsupported.is_empty(), "{x:?}");
    assert_eq!(SubscriptionDef { connection_masked: None, password_set: None, ..sb(su) }, x);
    assert_noop(env, r);
}

docker_test_sub!(subscription_read_permissions, permission_body, ["perm", "perm2"]);

// ================================================================================================================
// SQLSTATE sabitleme (Task 7 ipuçları)
// ================================================================================================================

async fn sqlstate_body(ts: TestServer) {
    cleanup_replication(&ts, PFX, &["st"]).await;
    let env = setup_in(&ts, PFX, "st").await;
    let f = fx(&env, &ts);
    let v = env.version;
    let major = v / 10_000;
    let db = db_name_in(&ts, PFX, "st").await;
    env.sql(&format!("CREATE TABLE t (id int PRIMARY KEY); GRANT CREATE ON DATABASE {db} TO {r}; GRANT SELECT ON t TO {r}; ALTER TABLE t OWNER TO {r}", r = env.role)).await;
    let limited = admin_client(&ts, &db).await;
    limited.batch_execute(&format!("SET ROLE {}", env.role)).await.unwrap();
    let code = |e: tokio_postgres::Error| (e.code().map(|c| c.code().to_string()).unwrap_or_default(), db_message(&e));

    // Süper kullanıcı olmayan rol: CREATE SUBSCRIPTION → 42501.
    let e = limited
        .batch_execute(&format!("CREATE SUBSCRIPTION pgt_x CONNECTION 'host=127.0.0.1 port=1 password={MARKER}' PUBLICATION p WITH (connect = false, slot_name = NONE)"))
        .await
        .unwrap_err();
    let (c, m) = code(e);
    assert_clean(&m, &ts, "CREATE SUBSCRIPTION hatası");
    assert_eq!(c, "42501", "{m}");
    // FOR ALL TABLES ve PG 15+ TABLES IN SCHEMA → 42501.
    let (c, m) = code(limited.batch_execute("CREATE PUBLICATION pgt_xa FOR ALL TABLES").await.unwrap_err());
    assert_eq!(c, "42501", "{m}");
    if v >= 150000 {
        let (c, m) = code(limited.batch_execute("CREATE PUBLICATION pgt_xs FOR TABLES IN SCHEMA public").await.unwrap_err());
        assert_eq!(c, "42501", "{m}");
    }
    // Sahibi olduğu tabloyla yayın oluşturabilir (yetki ölçütü doğru).
    limited.batch_execute("CREATE PUBLICATION pgt_xt FOR TABLE t").await.unwrap();

    // Devre dışı abonelikte REFRESH: PG 10–13 42601 (sözdizimi hatası kodu), PG 14+ 55000 (gözlenen).
    let conn = format!("host=127.0.0.1 port=1 dbname=x user=u password={MARKER}");
    let (oid, l) = create_sub(&f, &env, &ts, &offline(v, "pgt_dis", &["p"]), &conn, "devre dışı create").await;
    let e = env.try_sql("ALTER SUBSCRIPTION pgt_dis REFRESH PUBLICATION").await.unwrap_err();
    eprintln!("PG {major}: devre dışı REFRESH → {}", sqlstate(&e));
    assert_clean(&e, &ts, "REFRESH hatası");
    assert_eq!(sqlstate(&e), if v < 140000 { "42601" } else { "55000" }, "{e}");
    f.applied(&env, &ts, &drop_req(ObjectKind::Subscription, oid, &l, false), None, "slotsuz drop").await;

    // Slot adlı, bağlanamayan abonelik: DROP bağlantı hatası; keepSlot silme başarılı.
    let ghost = slot(&env, "ghost");
    let d = SubscriptionDef { no_slot: false, slot_name: Some(ghost), ..offline(v, "pgt_ghost", &["p"]) };
    let (oid, l) = create_sub(&f, &env, &ts, &d, &conn, "ghost create").await;
    // İleti çok satırlı olabilir (libpq iletisi gömülü): kod doğrudan hatadan okunur.
    let e = env.admin.batch_execute("DROP SUBSCRIPTION pgt_ghost").await.unwrap_err();
    let (c, m) = code(e);
    eprintln!("PG {major}: bağlanamayan DROP → {c}");
    assert_clean(&m, &ts, "DROP hatası");
    // Gözlenen: PG 10–13 kodsuz (XX000), PG 14+ 08006.
    let expected = if v < 140000 { "XX000" } else { "08006" };
    assert_eq!(c, expected, "{m}");
    // Yönetici yolu (Task 7): kod hatadan okunur; gizli plan değil → PG iletisi korunur; Türkçe ipucu PG'ninkinin yerine.
    let out = f.apply(&env, &ts, &drop_req(ObjectKind::Subscription, oid, &l, false), None).await;
    let ApplyOutcome::Failed { sqlstate: code, error, committed, .. } = &out else { panic!("Failed bekleniyordu: {out:?}") };
    assert_eq!((code.as_deref(), *committed), (Some(expected), 0));
    assert!(error.message != SECRET_FAILURE_MESSAGE && !error.message.is_empty(), "PG iletisi korunmalı");
    assert_eq!(error.hint.as_deref(), Some(SUBSCRIPTION_DROP_CONNECT_HINT));
    f.applied(&env, &ts, &drop_req(ObjectKind::Subscription, oid, &l, true), None, "ghost keepSlot").await;
    assert!(try_load(&env, ObjectKind::Subscription, oid).await.is_err());

    // PG 10–12: bölümlenmiş tabloyu yayına ekleme reddedilir (gözlenen 0A000).
    if v < 130000 {
        env.sql("CREATE TABLE pt (id int) PARTITION BY RANGE (id); CREATE PUBLICATION pgt_pp").await;
        let e = env.try_sql("ALTER PUBLICATION pgt_pp ADD TABLE ONLY public.pt").await.unwrap_err();
        eprintln!("PG {major}: bölümlenmiş ADD TABLE ONLY → {}", sqlstate(&e));
        assert_eq!(sqlstate(&e), "0A000", "{e}");
        // Yönetici yolu: PG'nin İngilizce ipucunun yerine Türkçe ipucu (`override_hint_for`).
        let pp = pub_oid(&env, "pgt_pp").await;
        let l = load_ok(&env, ObjectKind::Publication, pp).await;
        let new = ObjectDef::Publication(PublicationDef { tables: vec![ptable("pt")], ..pb(&l) });
        let out = f.apply(&env, &ts, &alter_req(ObjectKind::Publication, pp, &l, new), None).await;
        let ApplyOutcome::Failed { sqlstate: code, error, .. } = &out else { panic!("Failed bekleniyordu: {out:?}") };
        assert_eq!(code.as_deref(), Some("0A000"));
        assert_eq!(error.hint.as_deref(), Some(PUBLICATION_PARTITIONED_HINT));
    }
}

docker_test_sub!(pub_sub_sqlstates_are_pinned, sqlstate_body, ["st"]);

// ================================================================================================================
// Yönetici entegrasyonu (Task 7): varsayılanlar, find_created, gizli bağlantı uçtan uca, ipuçları
// ================================================================================================================

/// Kapı reddinin (kod, ileti) çifti.
fn code_of(r: &pgt_core::Result<ApplyOutcome>) -> (String, String) {
    match r {
        Err(e) => {
            let p = ddl_payload(e);
            (p.code, p.message)
        }
        Ok(o) => panic!("kapı reddi bekleniyordu: {o:?}"),
    }
}

/// Test rolüne giriş izni ve rastgele parola verip (değer yazdırılmaz) ayrı `ConnectionManager` ile bağlanan yönetici;
/// rol süper kullanıcı değildir. Dönen kimlik bu yöneticinin sunucu kimliğidir.
async fn limited_fx(env: &Env, ts: &TestServer) -> (Fx, Uuid) {
    let pw = format!("Pw{}", Uuid::new_v4().simple());
    env.sql(&format!("ALTER ROLE {} LOGIN PASSWORD {}", env.role, quote_literal(&pw))).await;
    let mut config = ts.config.clone();
    config.id = Uuid::new_v4();
    config.username = env.role.clone();
    let mgr = Arc::new(ConnectionManager::new());
    mgr.connect(config.clone(), Some(pw)).await.expect("test rolüyle bağlanılamadı");
    let id = config.id;
    (fx_with(mgr, config, false, None), id)
}

async fn exists(env: &Env, catalog: &str, column: &str, name: &str) -> bool {
    let sql = format!("SELECT 1 FROM pg_catalog.{catalog} WHERE {column}::text = $1::text");
    !env.admin.query(&sql, &[&name]).await.unwrap().is_empty()
}

async fn manager_body(ts: TestServer) {
    cleanup_replication(&ts, PFX, &["mg"]).await;
    let env = setup_in(&ts, PFX, "mg").await;
    let f = fx(&env, &ts);
    let v = env.version;
    let (server, db) = (env.server, env.db_oid);

    // Varsayılanlar (sürüm bağlamlı: PG 11+ truncate, PG 18 gencols ve `streaming = parallel`); bağlam yasak.
    let d = f.dm.defaults(server, db, ObjectKind::Publication, CreateContext::default(), None).await.unwrap();
    let gencols = (v >= 180000).then_some(PublishGeneratedColumns::Excluded);
    assert_eq!(d, ObjectDef::Publication(PublicationDef { publish_generated_columns: gencols, ..publication(v, "") }));
    assert_eq!(pb(&d).publish.truncate, v >= 110000);
    let d = f.dm.defaults(server, db, ObjectKind::Subscription, CreateContext::default(), None).await.unwrap();
    assert_eq!(d, ObjectDef::Subscription(subscription(v, "", &[])));
    assert_eq!(sb(&d).streaming == SubStreaming::Parallel, v >= 180000);
    assert_eq!(sb(&d).connection, PasswordChange::Set);
    let public = env.schema_oid("public").await;
    for kind in [ObjectKind::Publication, ObjectKind::Subscription] {
        let c = CreateContext { schema_oid: Some(public), table_oid: None, parent_oid: None };
        let e = f.dm.defaults(server, db, kind, c, None).await.unwrap_err();
        assert!(matches!(&e, Error::Invalid(_)), "{e:?}");
        assert_eq!(ddl_payload(&e).code, "invalid", "kodsuz");
    }

    // Publication create → `created` doğru oid; yeniden adlandırma → aynı oid; kimlik değişmeyen alter → `None`.
    env.sql("CREATE TABLE t (id int PRIMARY KEY)").await;
    let req = create_req(ObjectDef::Publication(PublicationDef { tables: vec![ptable("t")], ..publication(v, "pgt_mg_p") }));
    let created = f.applied(&env, &ts, &req, None, "publication create").await;
    let p_oid = pub_oid(&env, "pgt_mg_p").await;
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::Publication, oid: p_oid }));
    let l = load_ok(&env, ObjectKind::Publication, p_oid).await;
    let new = ObjectDef::Publication(PublicationDef { name: "pgt_mg_p2".into(), ..pb(&l) });
    let created = f.applied(&env, &ts, &alter_req(ObjectKind::Publication, p_oid, &l, new), None, "publication rename").await;
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::Publication, oid: p_oid }));
    let l = load_ok(&env, ObjectKind::Publication, p_oid).await;
    let new = ObjectDef::Publication(PublicationDef { comment: s("yorum"), ..pb(&l) });
    assert_eq!(f.applied(&env, &ts, &alter_req(ObjectKind::Publication, p_oid, &l, new), None, "publication yorum").await, None);
    // Gizli ifadesiz planda değer → PASSWORD_NOT_USED.
    let plain = create_req(ObjectDef::Publication(publication(v, "pgt_mg_x")));
    let r = f.try_apply(server, db, &plain, |o| o.password = Some(to_secret(MARKER))).await;
    assert!(matches!(&r, Err(Error::Invalid(m)) if m == PASSWORD_NOT_USED), "{r:?}");

    // Subscription create uçtan uca: bağlantı dizgesinin tamamı `ApplyOptions.password` ile gelir, yalnız çalıştırma
    // listesinde somutlaşır → Applied, `created` doğru oid, yüklenen maske verilen dizgenin maskesi. PG'nin
    // `connect = false` WARNING'i (gizli plan) sabit metne iner.
    let conn = format!("host=127.0.0.1 port=1 dbname=x user=u password={MARKER}");
    let out = f.apply(&env, &ts, &create_req(ObjectDef::Subscription(offline(v, "pgt_mg_s", &["p"]))), Some(&conn)).await;
    let ApplyOutcome::Applied { created, messages, .. } = &out else { panic!("uygulanmalıydı: {out:?}") };
    let s_oid = sub_oid(&env, "pgt_mg_s").await;
    assert_eq!(*created, Some(ObjectRef { kind: ObjectKind::Subscription, oid: s_oid }));
    assert!(messages.iter().any(|m| m.code.as_deref() == Some("01000")), "connect = false WARNING'i toplanmalı");
    for m in messages {
        assert_eq!((m.message.as_str(), m.detail.as_deref(), m.hint.as_deref()), (SECRET_MESSAGE_HIDDEN, None, None));
    }
    let l = load_ok(&env, ObjectKind::Subscription, s_oid).await;
    assert_def_clean(&l, &ts, "yüklenen abonelik");
    assert_eq!(sb(&l).connection_masked, Some(pgt_catalog::mask::conninfo_mask_state(&conn).0));
    // Değer verilmezse: `role_password_missing` kodu, SECRET_CONNECTION_MISSING iletisi.
    let again = create_req(ObjectDef::Subscription(offline(v, "pgt_mg_x", &["p"])));
    let (code, message) = code_of(&f.try_apply(server, db, &again, |_| {}).await);
    assert_eq!((code.as_str(), message.as_str()), ("role_password_missing", SECRET_CONNECTION_MISSING));
    // Bağlantısı değişmeyen alter planında değer → PASSWORD_NOT_USED.
    let comment = alter_req(ObjectKind::Subscription, s_oid, &l, ObjectDef::Subscription(SubscriptionDef { comment: s("c"), ..sb(&l) }));
    let r = f.try_apply(server, db, &comment, |o| (o.confirmed, o.password) = (true, Some(to_secret(&conn)))).await;
    assert!(matches!(&r, Err(Error::Invalid(m)) if m == PASSWORD_NOT_USED), "{r:?}");
    assert!(!exists(&env, "pg_subscription", "subname", "pgt_mg_x").await && !exists(&env, "pg_publication", "pubname", "pgt_mg_x").await);
    assert_eq!(load_ok(&env, ObjectKind::Subscription, s_oid).await, l, "reddedilen planlar hiçbir şey yazmamalı");
    // Yeniden adlandırma → aynı oid.
    let new = ObjectDef::Subscription(SubscriptionDef { name: "pgt_mg_s2".into(), ..sb(&l) });
    let created = f.applied(&env, &ts, &alter_req(ObjectKind::Subscription, s_oid, &l, new), None, "subscription rename").await;
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::Subscription, oid: s_oid }));

    // Event trigger ifade metnini (`current_query()`, bağlantı dizgesi dahil) NOTICE olarak yankılar: gizli planda
    // (create ve CONNECTION alter) iletiler sabit metne iner; gizli olmayan planda olduğu gibi kalır.
    env.sql(
        "CREATE FUNCTION public.pgt_echo() RETURNS event_trigger LANGUAGE plpgsql AS \
         $$BEGIN RAISE NOTICE 'q: %', current_query(); END$$; \
         CREATE EVENT TRIGGER pgt_echo ON ddl_command_end EXECUTE PROCEDURE public.pgt_echo()",
    )
    .await;
    let out = f.apply(&env, &ts, &create_req(ObjectDef::Subscription(offline(v, "pgt_mg_e", &["p"]))), Some(&conn)).await;
    let ApplyOutcome::Applied { messages, .. } = &out else { panic!("uygulanmalıydı: {out:?}") };
    assert!(messages.iter().any(|m| m.code.as_deref() == Some("00000")), "event trigger iletisi toplanmalıydı");
    assert!(messages.iter().all(|m| m.message == SECRET_MESSAGE_HIDDEN && m.detail.is_none() && m.hint.is_none()));
    let l = load_ok(&env, ObjectKind::Subscription, s_oid).await;
    let req = alter_req(ObjectKind::Subscription, s_oid, &l, ObjectDef::Subscription(SubscriptionDef { connection: PasswordChange::Set, ..sb(&l) }));
    let out = f.apply(&env, &ts, &req, Some(&conn)).await;
    let ApplyOutcome::Applied { messages, .. } = &out else { panic!("uygulanmalıydı: {out:?}") };
    assert!(!messages.is_empty() && messages.iter().all(|m| m.message == SECRET_MESSAGE_HIDDEN), "CONNECTION iletileri sabit");
    let l = load_ok(&env, ObjectKind::Subscription, s_oid).await;
    let req = alter_req(ObjectKind::Subscription, s_oid, &l, ObjectDef::Subscription(SubscriptionDef { comment: s("yorum"), ..sb(&l) }));
    let out = f.apply(&env, &ts, &req, None).await;
    let ApplyOutcome::Applied { messages, .. } = &out else { panic!("uygulanmalıydı: {out:?}") };
    assert!(messages.iter().any(|m| m.message.starts_with("q: ")), "gizli olmayan planda ileti korunur");
    env.sql("DROP EVENT TRIGGER pgt_echo").await;

    // Süper kullanıcı olmayan rol (veritabanında CREATE yetkili): CREATE SUBSCRIPTION 42501 → ileti sabit, konum yok,
    // kural ipucu; sonuçta işaret yok. FOR ALL TABLES yayını 42501 → yayın ipucu (gizli plan değil: PG iletisi korunur).
    let dbname = db_name_in(&ts, PFX, "mg").await;
    env.sql(&format!("GRANT CREATE ON DATABASE {dbname} TO {}", env.role)).await;
    let (lim, lid) = limited_fx(&env, &ts).await;
    let req = create_req(ObjectDef::Subscription(offline(v, "pgt_mg_np", &["p"])));
    let out = lim
        .try_apply(lid, db, &req, |o| o.password = Some(to_secret(&conn)))
        .await
        .unwrap_or_else(|e| panic!("kapı reddi: {e:?}"));
    for text in [format!("{out:?}"), serde_json::to_string(&out).unwrap()] {
        assert_clean(&text, &ts, "kısıtlı create sonucu");
        assert!(!text.contains("host=127.0.0.1"), "bağlantı parçası sızdı");
    }
    let ApplyOutcome::Failed { sqlstate, position, committed, error, created, .. } = &out else { panic!("başarısız olmalıydı: {out:?}") };
    assert_eq!((sqlstate.as_deref(), *position, *committed, created), (Some("42501"), None, 0, &None));
    assert_eq!(
        (error.message.as_str(), error.detail.as_deref(), error.hint.as_deref()),
        (SECRET_FAILURE_MESSAGE, None, Some(SUBSCRIPTION_SUPERUSER_HINT))
    );
    assert!(!exists(&env, "pg_subscription", "subname", "pgt_mg_np").await);
    let req = create_req(ObjectDef::Publication(PublicationDef { all_tables: true, ..publication(v, "pgt_mg_all") }));
    let out = lim.try_apply(lid, db, &req, |_| {}).await.unwrap_or_else(|e| panic!("kapı reddi: {e:?}"));
    let ApplyOutcome::Failed { sqlstate, error, .. } = &out else { panic!("başarısız olmalıydı: {out:?}") };
    assert_eq!(sqlstate.as_deref(), Some("42501"));
    assert!(error.message != SECRET_FAILURE_MESSAGE, "gizli plan değil: PG iletisi korunur");
    assert_eq!(error.hint.as_deref(), Some(PUBLICATION_SUPERUSER_HINT));
}

docker_test_sub!(manager_defaults_created_and_secret_end_to_end, manager_body, ["mg"]);

// ================================================================================================================
// Kapılar (Task 7): kilit, onay, üretim etiketi, bayat tanım, değişen bağlantı maskesi, salt okunur
// ================================================================================================================

fn with_comment(d: &ObjectDef, c: &str) -> ObjectDef {
    match d.clone() {
        ObjectDef::Publication(x) => ObjectDef::Publication(PublicationDef { comment: s(c), ..x }),
        ObjectDef::Subscription(x) => ObjectDef::Subscription(SubscriptionDef { comment: s(c), ..x }),
        other => panic!("beklenmeyen tür: {other:?}"),
    }
}

fn gate_opts() -> ApplyOptions {
    ApplyOptions {
        apply_id: Uuid::new_v4(),
        lock_timeout_ms: 5000,
        expected_hash: String::new(),
        confirmed: true,
        confirmed_production: true,
        password: None,
    }
}

async fn gates_body(ts: TestServer) {
    cleanup_replication(&ts, PFX, &["gt"]).await;
    let env = setup_in(&ts, PFX, "gt").await;
    let f = fx(&env, &ts);
    let v = env.version;
    let (server, db) = (env.server, env.db_oid);
    let conn = format!("host=127.0.0.1 port=1 dbname=x user=u password={MARKER}");
    env.sql("CREATE TABLE t (id int PRIMARY KEY); CREATE TABLE u (id int PRIMARY KEY)").await;
    env.sql("CREATE PUBLICATION pgt_gp FOR TABLE t").await;
    env.sql("CREATE PUBLICATION pgt_gd").await;
    // Etkin abonelik (DISABLE planı için): bağlanmadan, slot adıyla kurulur ve etkinleştirilir (işçi bağlanamaz; katalogda
    // `subenabled = true`). Slot yayıncıda yoktur; ad temizlik önekindedir.
    let gslot = slot(&env, "gt");
    let create = format!("CREATE SUBSCRIPTION pgt_gs CONNECTION {} PUBLICATION p WITH (connect = false, slot_name = '{gslot}')", quote_literal(&conn));
    env.sql(&create).await;
    env.sql("ALTER SUBSCRIPTION pgt_gs ENABLE").await;
    let (p_oid, d_oid, s_oid) = (pub_oid(&env, "pgt_gp").await, pub_oid(&env, "pgt_gd").await, sub_oid(&env, "pgt_gs").await);
    let pl = load_ok(&env, ObjectKind::Publication, p_oid).await;
    let pd = load_ok(&env, ObjectKind::Publication, d_oid).await;
    let sl = load_ok(&env, ObjectKind::Subscription, s_oid).await;
    assert!(sb(&sl).enabled);

    // Kilitli sunucu: iki tür `locked` (değer ve onaylar verilse bile).
    let locked = fx_with(env.mgr.clone(), ts.config.clone(), true, None);
    let creates = [
        (ObjectDef::Publication(publication(v, "pgt_g_lk")), None),
        (ObjectDef::Subscription(offline(v, "pgt_g_lk", &["p"])), Some(conn.as_str())),
    ];
    for (def, secret) in creates {
        let kind = def.kind();
        let r = locked
            .try_apply(server, db, &create_req(def), |o| {
                (o.confirmed, o.confirmed_production) = (true, true);
                o.password = secret.map(to_secret);
            })
            .await;
        assert_eq!(code_of(&r).0, "locked", "{kind:?}");
    }
    assert!(!exists(&env, "pg_publication", "pubname", "pgt_g_lk").await && !exists(&env, "pg_subscription", "subname", "pgt_g_lk").await);

    // Destructive: DROP PUBLICATION, DISABLE, `SET (publish)` ile işlem kapatma → `confirmation_required` (nesne kalır).
    let mut ops = pb(&pl).publish;
    ops.delete = false;
    let destructive = [
        drop_req(ObjectKind::Publication, p_oid, &pl, false),
        alter_req(ObjectKind::Subscription, s_oid, &sl, ObjectDef::Subscription(SubscriptionDef { enabled: false, ..sb(&sl) })),
        alter_req(ObjectKind::Publication, p_oid, &pl, ObjectDef::Publication(PublicationDef { publish: ops, ..pb(&pl) })),
    ];
    for req in &destructive {
        let view = f.dm.preview(server, db, req).await.unwrap();
        assert_eq!(view.risk, Risk::Destructive, "{:?}", view.statements);
        assert_eq!(code_of(&f.try_apply(server, db, req, |_| {}).await).0, "confirmation_required");
    }
    assert_eq!(load_ok(&env, ObjectKind::Publication, p_oid).await, pl, "yayın değişmemeli");
    assert_eq!(load_ok(&env, ObjectKind::Subscription, s_oid).await, sl, "abonelik değişmemeli");

    // Üretim etiketli sunucu: DataLoss yok → Destructive yalnız genel onayla geçer (`production_confirmation_required`
    // istenmez).
    let prod = fx_with(env.mgr.clone(), ts.config.clone(), false, Some("Üretim"));
    let req = drop_req(ObjectKind::Publication, d_oid, &pd, false);
    assert_eq!(code_of(&prod.try_apply(server, db, &req, |_| {}).await).0, "confirmation_required");
    let out = prod.try_apply(server, db, &req, |o| o.confirmed = true).await.unwrap_or_else(|e| panic!("onaylı silme: {e:?}"));
    assert!(matches!(out, ApplyOutcome::Applied { .. }), "{out:?}");
    assert!(try_load(&env, ObjectKind::Publication, d_oid).await.is_err(), "yayın silinmeliydi");

    // Bayat `old`: başka oturumda tablo eklendi / synchronous_commit değişti → `plan_changed`.
    env.sql("ALTER PUBLICATION pgt_gp ADD TABLE u").await;
    env.sql("ALTER SUBSCRIPTION pgt_gs SET (synchronous_commit = 'local')").await;
    let stale = [
        alter_req(ObjectKind::Publication, p_oid, &pl, with_comment(&pl, "c")),
        alter_req(ObjectKind::Subscription, s_oid, &sl, with_comment(&sl, "c")),
    ];
    for req in &stale {
        assert_eq!(code_of(&f.try_apply(server, db, req, |o| o.confirmed = true).await).0, "plan_changed", "{req:?}");
    }
    // Bağlantı maskesi değişti (başka oturumda CONNECTION) → `plan_changed`; değerli CONNECTION planı da somutlaşmadan
    // reddedilir.
    let sl = load_ok(&env, ObjectKind::Subscription, s_oid).await;
    let other = format!("host=127.0.0.1 port=2 dbname=x user=u password={MARKER}");
    env.sql(&format!("ALTER SUBSCRIPTION pgt_gs CONNECTION {}", quote_literal(&other))).await;
    let now = load_ok(&env, ObjectKind::Subscription, s_oid).await;
    assert_ne!(sb(&now).connection_masked, sb(&sl).connection_masked, "maske değişmeli");
    let comment = alter_req(ObjectKind::Subscription, s_oid, &sl, with_comment(&sl, "c"));
    assert_eq!(code_of(&f.try_apply(server, db, &comment, |o| o.confirmed = true).await).0, "plan_changed");
    let set = alter_req(ObjectKind::Subscription, s_oid, &sl, ObjectDef::Subscription(SubscriptionDef { connection: PasswordChange::Set, ..sb(&sl) }));
    let r = f.try_apply(server, db, &set, |o| (o.confirmed, o.password) = (true, Some(to_secret(&conn)))).await;
    assert_eq!(code_of(&r).0, "plan_changed");
    assert_eq!(load_ok(&env, ObjectKind::Subscription, s_oid).await, now, "bağlantı değişmemeli");

    // Salt okunur (eklentiye ait yayın taklidi; okunamayan abonelik seçenekleri taklidi): istemci tanımı
    // `editable = false` → bağlantı ve nesne denetimi olmadan kodsuz `invalid`, sabit gerekçe.
    let pl = load_ok(&env, ObjectKind::Publication, p_oid).await;
    let ro_pub = ObjectDef::Publication(PublicationDef { editable: false, unsupported: vec!["EXTENSION zz_ext (eklentiye ait)".into()], ..pb(&pl) });
    let ro_sub = ObjectDef::Subscription(SubscriptionDef { editable: false, unsupported: vec!["abonelik seçenekleri okunamadı (yetki)".into()], ..sb(&now) });
    let cases = [
        (ObjectKind::Publication, p_oid, ro_pub, "eklentiye ait"),
        (ObjectKind::Subscription, s_oid, ro_sub, "abonelik seçenekleri okunamadı (yetki)"),
    ];
    for (kind, oid, def, reason) in cases {
        for req in [alter_req(kind, oid, &def, with_comment(&def, "x")), drop_req(kind, oid, &def, kind == ObjectKind::Subscription)] {
            let r = f.dm.apply(server, db, &req, gate_opts()).await;
            let want = format!("{READ_ONLY_PREFIX}{reason}");
            assert!(matches!(&r, Err(Error::Invalid(m)) if *m == want), "{kind:?}: {r:?}");
            assert_eq!(code_of(&r).0, "invalid", "kodsuz");
        }
    }
    assert!(try_load(&env, ObjectKind::Publication, p_oid).await.is_ok() && try_load(&env, ObjectKind::Subscription, s_oid).await.is_ok());
}

docker_test_sub!(pub_sub_gates, gates_body, ["gt"]);

#[test]
fn offline_definition_is_valid_for_every_version() {
    for v in [100000, 110000, 140000, 150000, 160000, 170000, 180000] {
        let ctx = BuildCtx { version_num: v, concurrently: false };
        let e = build::create(&ObjectDef::Subscription(offline(v, "s", &["p"])), &ctx);
        assert!(e.is_ok(), "PG {v}: {e:?}");
        let p = e.unwrap();
        assert!(p.statements.iter().all(|s| s.transactional), "bağlanmadan create transaction içi");
    }
}
