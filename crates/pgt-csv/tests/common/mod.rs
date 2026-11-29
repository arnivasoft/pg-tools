#![allow(dead_code)]
//! pgt-csv Docker testlerinin ortak yardımcıları (`PGT_TEST_URLS` yoksa test atlanır).
//!
//! Test nesneleri ayrı veritabanlarındadır: `pgt_csv_<ana sürüm>_<etiket>` (`ENCODING 'UTF8' TEMPLATE template0`).
//! Temizlik `guarded` ile gövde başarısız olsa da çalışır. Adresler ve parolalar hiçbir iletiye yazılmaz.

use std::future::Future;

use pgt_core::testing::{TestServer, admin_client, drop_database, test_servers};
use tokio_postgres::Client;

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

/// `tokio_postgres::Error` yalnız "db error" yazar; sunucu iletisini ve SQLSTATE'i çıkarır.
pub fn db_message(e: &tokio_postgres::Error) -> String {
    e.as_db_error().map(|d| format!("{} ({})", d.message(), d.code().code())).unwrap_or_else(|| e.to_string())
}

/// `server_version_num` (ör. 160004).
pub async fn version_num(ts: &TestServer) -> u32 {
    let admin = admin_client(ts, &ts.config.maintenance_db).await;
    let v: i32 = admin.query_one("SELECT current_setting('server_version_num')::int4", &[]).await.unwrap().get(0);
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
        .unwrap_or_else(|e| panic!("{name} kurulamadı: {}", db_message(&e)));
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
