//! İçe aktarma Docker testleri (`PGT_TEST_URLS` yoksa atlanır). Task 4: `csv_target` vakaları; yürütücü vakaları
//! Task 6'da eklenir.
//!
//! Her test kendi veritabanını (`pgt_csv_<ana sürüm>_<etiket>`) ve rollerini (`pgt_csv_role_<etiket>…`) kurar;
//! temizlik `guarded` ile (önce veritabanı, sonra roller) başarısız doğrulamadan sonra da çalışır. Parola ve adres
//! hiçbir iletiye yazılmaz.

mod common;

use std::sync::{Arc, RwLock};

use common::{client, create_db, db_message, guarded, major, servers};
use pgt_core::ErrorPayload;
use pgt_core::config::ServerConfig;
use pgt_core::connection::ConnectionManager;
use pgt_core::registry::Registry;
use pgt_core::testing::{TestServer, admin_client, drop_database};
use pgt_csv::{CSV_ONLY_TABLE_MSG, CsvManager, CsvTarget, SYSTEM_TABLE_MSG, target_columns};
use pgt_ddl::data::model::RelKind;
use pgt_ddl::{ObjectKind, ObjectRef, quote_ident, quote_literal};
use tempfile::TempDir;
use tokio_postgres::Client;
use uuid::Uuid;

/// Bağlı bir `ConnectionManager` üzerinde, verilen etiket ve kilitle tek sunuculu registry'li yönetici.
struct Fx {
    csv: CsvManager,
    server: Uuid,
    db: u32,
    _dir: TempDir,
}

fn manager(mgr: Arc<ConnectionManager>, config: &ServerConfig, db: u32, locked: bool, label: Option<&str>) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let mut registry = Registry::load(dir.path().join("servers.json")).unwrap().registry;
    let mut config = config.clone();
    config.read_only_lock = locked;
    config.label = label.map(str::to_string);
    registry.upsert(config.clone()).unwrap();
    Fx { csv: CsvManager::new(mgr, Arc::new(RwLock::new(registry))), server: config.id, db, _dir: dir }
}

impl Fx {
    async fn target(&self, kind: ObjectKind, oid: u32) -> Result<CsvTarget, pgt_csv::CsvError> {
        self.csv.target(self.server, self.db, ObjectRef { kind, oid }).await
    }

    async fn ok(&self, kind: ObjectKind, oid: u32) -> CsvTarget {
        self.target(kind, oid).await.unwrap_or_else(|e| panic!("csv_target başarısız: {e:?}"))
    }

    /// Hata: (kod, `detail`, ileti).
    async fn err(&self, kind: ObjectKind, oid: u32) -> (String, Option<String>, String) {
        match self.target(kind, oid).await {
            Ok(t) => panic!("hata bekleniyordu: {t:?}"),
            Err(e) => {
                let p = ErrorPayload::from(&e);
                (p.code, p.detail, p.message)
            }
        }
    }
}

async fn sql(c: &Client, sql: &str) {
    if let Err(e) = c.batch_execute(sql).await {
        panic!("ifade başarısız: {sql}\n  hata: {}", db_message(&e));
    }
}

async fn oid_of(c: &Client, name: &str) -> u32 {
    c.query_one("SELECT $1::text::regclass::oid", &[&name]).await.unwrap_or_else(|e| panic!("{name}: {}", db_message(&e))).get(0)
}

async fn db_oid(ts: &TestServer, db: &str) -> u32 {
    let admin = admin_client(ts, &ts.config.maintenance_db).await;
    admin.query_one("SELECT oid FROM pg_database WHERE datname = $1::text", &[&db]).await.unwrap().get(0)
}

fn role(tag: &str, suffix: &str) -> String {
    format!("pgt_csv_role_{tag}{suffix}")
}

/// Önce veritabanı (rollerin yetkileri ve nesneleri onunla gider), sonra roller.
async fn cleanup_with_roles(ts: &TestServer, tag: &str, roles: &[String]) {
    let admin = admin_client(ts, &ts.config.maintenance_db).await;
    drop_database(&admin, &format!("pgt_csv_{}_{tag}", major(ts).await)).await;
    for r in roles {
        admin.batch_execute(&format!("DROP ROLE IF EXISTS {}", quote_ident(r))).await.unwrap();
    }
}

/// Giriş yapabilen test rolüyle ayrı bağlantı yöneticisi (DataManager testi kalıbı).
async fn login_as(ts: &TestServer, admin: &Client, name: &str, db: u32) -> (Fx, Arc<ConnectionManager>) {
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

#[tokio::test(flavor = "multi_thread")]
async fn csv_target_kinds_flags_and_roles() {
    const TAG: &str = "tgt";
    let roles = vec![role(TAG, ""), role(TAG, "_own")];
    for ts in servers() {
        cleanup_with_roles(&ts, TAG, &roles).await;
        let maint = admin_client(&ts, &ts.config.maintenance_db).await;
        for r in &roles {
            sql(&maint, &format!("CREATE ROLE {}", quote_ident(r))).await;
        }
        let db = create_db(&ts, TAG).await;
        let (ts2, roles2) = (ts.clone(), roles.clone());
        let body = async move {
            let ts = ts2;
            let ver = major(&ts).await;
            let c = client(&ts, &db).await;
            let (other, owner) = (quote_ident(&roles2[0]), quote_ident(&roles2[1]));
            sql(
                &c,
                &format!(
                    "CREATE TABLE t_plain (id int PRIMARY KEY, v text);
                     CREATE TABLE t_part (id int, v text) PARTITION BY RANGE (id);
                     CREATE TABLE t_part_1 PARTITION OF t_part FOR VALUES FROM (0) TO (100);
                     CREATE VIEW v_t AS SELECT * FROM t_plain;
                     CREATE MATERIALIZED VIEW mv_t AS SELECT * FROM t_plain;
                     CREATE FOREIGN DATA WRAPPER pgt_csv_fdw;
                     CREATE SERVER pgt_csv_srv FOREIGN DATA WRAPPER pgt_csv_fdw;
                     CREATE FOREIGN TABLE ft (a int) SERVER pgt_csv_srv;
                     CREATE TABLE t_rls (id int, v text);
                     ALTER TABLE t_rls ENABLE ROW LEVEL SECURITY;
                     ALTER TABLE t_rls OWNER TO {owner};
                     GRANT USAGE ON SCHEMA public TO {other}, {owner};
                     GRANT SELECT, INSERT ON t_plain, t_rls TO {other};"
                ),
            )
            .await;
            let db_oid = db_oid(&ts, &db).await;
            let mgr = Arc::new(ConnectionManager::new());
            mgr.connect(ts.config.clone(), ts.password.clone()).await.expect("yönetici bağlanamadı");

            // Yalın tablo: etiketsiz `production = false`, etiketli `true`; süper kullanıcı TRUNCATE edebilir.
            let plain = oid_of(&c, "t_plain").await;
            let f = manager(mgr.clone(), &ts.config, db_oid, false, None);
            let t = f.ok(ObjectKind::Table, plain).await;
            assert_eq!((t.production, t.rls_active, t.can_truncate, t.source.locked), (false, false, true, false));
            assert_eq!((t.source.relkind, t.source.name.as_str()), (RelKind::Table, "t_plain"));
            assert_eq!(t.source.object, ObjectRef { kind: ObjectKind::Table, oid: plain });
            let prod = manager(mgr.clone(), &ts.config, db_oid, true, Some("production"));
            let t = prod.ok(ObjectKind::Table, plain).await;
            assert!(t.production && t.source.locked && t.can_truncate);

            // Bölümlü tablo (`p`) ve bölüm (`r`; Explorer `Partition` türüyle de gönderir).
            let part = oid_of(&c, "t_part").await;
            assert_eq!(f.ok(ObjectKind::Table, part).await.source.relkind, RelKind::Partitioned);
            let part1 = oid_of(&c, "t_part_1").await;
            for kind in [ObjectKind::Table, ObjectKind::Partition] {
                let t = f.ok(kind, part1).await;
                assert_eq!((t.source.relkind, t.source.object.kind), (RelKind::Table, kind));
            }

            // Görünüm, MV, yabancı tablo → `invalid_request` (`object`).
            let only_table = ("invalid_request".to_string(), Some("object".to_string()), CSV_ONLY_TABLE_MSG.to_string());
            for (kind, name) in
                [(ObjectKind::View, "v_t"), (ObjectKind::MaterializedView, "mv_t"), (ObjectKind::ForeignTable, "ft")]
            {
                assert_eq!(f.err(kind, oid_of(&c, name).await).await, only_table, "{name}");
            }
            // Yabancı tablo `Table` türüyle gelse de `relkind` reddeder; tablo olmayan tür yüklenmeden reddedilir.
            assert_eq!(f.err(ObjectKind::Table, oid_of(&c, "ft").await).await, only_table);
            assert_eq!(f.err(ObjectKind::Sequence, plain).await, only_table);

            // Sistem şeması.
            let pg_class = oid_of(&c, "pg_catalog.pg_class").await;
            let system = ("invalid_request".to_string(), Some("object".to_string()), SYSTEM_TABLE_MSG.to_string());
            assert_eq!(f.err(ObjectKind::Table, pg_class).await, system);

            // Var olmayan oid.
            assert_eq!(f.err(ObjectKind::Table, 3_999_999_999).await.0, "not_found");

            // Üretilmiş kolon (PG 12+): `insertable = false`, hedef kolonlarda yok.
            if ver >= 12 {
                sql(&c, "CREATE TABLE t_gen (id int, g int GENERATED ALWAYS AS (id * 2) STORED, v text)").await;
                let t = f.ok(ObjectKind::Table, oid_of(&c, "t_gen").await).await;
                let g = t.source.columns.iter().find(|c| c.name == "g").unwrap();
                assert!(g.generated && !g.insertable);
                let names: Vec<&str> = target_columns(&t.source).iter().map(|c| c.name.as_str()).collect();
                assert_eq!(names, ["id", "v"]);
            }

            // RLS: süper kullanıcı atlar.
            let rls = oid_of(&c, "t_rls").await;
            assert!(!f.ok(ObjectKind::Table, rls).await.rls_active);
            // Sahip olmayan rol: RLS etkin; TRUNCATE yetkisi yok.
            let (of, omgr) = login_as(&ts, &c, &roles2[0], db_oid).await;
            assert!(of.ok(ObjectKind::Table, rls).await.rls_active);
            let t = of.ok(ObjectKind::Table, plain).await;
            assert!(!t.can_truncate && !t.rls_active);
            // Sahip: FORCE yoksa atlar, FORCE ile tabidir.
            let (wf, wmgr) = login_as(&ts, &c, &roles2[1], db_oid).await;
            let t = wf.ok(ObjectKind::Table, rls).await;
            assert!(!t.rls_active && t.can_truncate);
            sql(&c, "ALTER TABLE t_rls FORCE ROW LEVEL SECURITY").await;
            assert!(wf.ok(ObjectKind::Table, rls).await.rls_active);
            assert!(!f.ok(ObjectKind::Table, rls).await.rls_active);

            omgr.disconnect(of.server);
            wmgr.disconnect(wf.server);
            mgr.disconnect(ts.config.id);
        };
        guarded(body, cleanup_with_roles(&ts, TAG, &roles)).await;
    }
}
