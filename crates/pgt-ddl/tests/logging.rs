//! Günlük gizliliği: SQL metni, ad, değer ve parola `tracing` çıktısına girmez. Süreç genelinde (global) abone kurar;
//! bu yüzden `manager.rs` ile aynı test ikilisinde değil, kendi ikilisindedir (başka testlerin abonesiyle çakışmaz).

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use common::{RT_PREFIX, cleanup, cleanup_cluster, cleanup_in, cleanup_replication, cluster_name, guarded, servers, setup, setup_in};
use pgt_core::config::ServerConfig;
use pgt_core::registry::Registry;
use pgt_core::testing::TestServer;
use pgt_core::Result;
use pgt_ddl::*;
use uuid::Uuid;

fn create(def: ObjectDef) -> PlanRequest {
    PlanRequest::Create { def, concurrently: false }
}

fn opts(hash: &str) -> ApplyOptions {
    ApplyOptions { apply_id: Uuid::new_v4(), lock_timeout_ms: 5000, expected_hash: hash.into(), confirmed: false, confirmed_production: false, password: None }
}

fn manager(config: &ServerConfig, mgr: Arc<pgt_core::connection::ConnectionManager>) -> (DdlManager, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut registry = Registry::load(dir.path().join("servers.json")).unwrap().registry;
    registry.upsert(config.clone()).unwrap();
    (DdlManager::new(mgr, Arc::new(RwLock::new(registry))), dir)
}

async fn apply(dm: &DdlManager, server: Uuid, db: u32, req: &PlanRequest) -> Result<ApplyOutcome> {
    let hash = dm.preview(server, db, req).await.unwrap().hash;
    dm.apply(server, db, req, opts(&hash)).await
}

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

/// Süreç genelinde (global) abone: iş parçacığı yerel abone, paralel testlerin callsite önbelleğiyle yarışıp
/// olayları kaçırabiliyor. İkilideki testler aynı tamponu paylaşır (abone bir kez kurulur); diğer testlerin olayları
/// da tampona düşer, denetimler yalnızca her testin kendi işaretlerine bakar.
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

#[tokio::test]
async fn password_free_logging() {
    let buf = capture();
    for ts in servers() {
        let t = ts.clone();
        let clean = async move {
            cleanup(&t, "m_log").await;
            cleanup_cluster(&t, "mlog").await;
        };
        guarded(logging_body(ts.clone()), clean).await;
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        assert!(out.contains("DDL uygulandı") && out.contains("DDL uygulanamadı"), "günlük yakalanmadı: {out}");
        assert!(out.contains("42P06"), "sonuç kodu günlükte olmalı: {out}");
        let role = cluster_name(&ts, ObjectKind::Role, "mlog").await;
        assert!(out.contains("42710"), "rol tekrar kodu günlükte olmalı: {out}");
        for secret in [
            "m_log_gizli_ad",
            "gizli yorum",
            "CREATE",
            "SCHEMA",
            "COMMENT",
            "already exists",
            ROLE_PASSWORD,
            OTHER_PASSWORD,
            MASKED_PASSWORD,
            "SCRAM-SHA-256$",
            role.as_str(),
        ] {
            assert!(!out.contains(secret), "günlükte {secret:?} var: {out}");
        }
        if let Some(p) = ts.password.as_deref().filter(|p| !p.is_empty()) {
            assert!(!out.contains(p), "günlükte parola var");
        }
    }
}

/// Rol parolaları: günlükte, plan/sonuç JSON'unda ve `Debug` çıktısında hiç görünmemeli.
const ROLE_PASSWORD: &str = "gizli-parola-Q7";
const OTHER_PASSWORD: &str = "baska-parola-Z3";

fn secret(s: &str) -> Secret {
    serde_json::from_value(serde_json::json!(s)).unwrap()
}

async fn logging_body(ts: TestServer) {
    let env = setup(&ts, "m_log").await;
    let (dm, _dir) = manager(&ts.config, env.mgr.clone());
    let def = ObjectDef::Schema(SchemaDef { name: "m_log_gizli_ad".into(), owner: None, comment: Some("gizli yorum".into()) });
    assert!(matches!(apply(&dm, env.server, env.db_oid, &create(def.clone())).await, Ok(ApplyOutcome::Applied { .. })));
    // Aynı ad: 42P06 → Failed (hata iletisi adı içerir ama günlüğe yalnızca kod gider).
    let r = apply(&dm, env.server, env.db_oid, &create(def)).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("{r:?}") };
    assert_eq!(sqlstate.as_deref(), Some("42P06"));

    // Rol + parola: uygulanır; aynı adla ikinci uygulama 42710 ile düşer. Plan özeti parola değerinden bağımsızdır
    // (iki farklı parola aynı `expected_hash` ile kabul edilir).
    let name = cluster_name(&ts, ObjectKind::Role, "mlog").await;
    let def = RoleDef {
        name,
        login: true,
        superuser: false,
        createdb: false,
        createrole: false,
        inherit: true,
        replication: false,
        bypassrls: false,
        connection_limit: -1,
        valid_until: None,
        password: PasswordChange::Set,
        member_of: vec![],
        settings: vec![],
        comment: None,
        unsupported: vec![],
    };
    let req = create(ObjectDef::Role(def));
    let view = dm.preview(env.server, None, &req).await.unwrap();
    let view_json = serde_json::to_string(&view).unwrap();
    let mut o = opts(&view.hash);
    o.password = Some(secret(ROLE_PASSWORD));
    let dbg = format!("{o:?}");
    let first = dm.apply(env.server, env.db_oid, &req, o).await.unwrap();
    assert!(matches!(first, ApplyOutcome::Applied { .. }), "{first:?}");
    let mut o = opts(&view.hash);
    o.password = Some(secret(OTHER_PASSWORD));
    let second = dm.apply(env.server, None, &req, o).await.unwrap();
    let ApplyOutcome::Failed { sqlstate, position, .. } = &second else { panic!("{second:?}") };
    assert_eq!((sqlstate.as_deref(), *position), (Some("42710"), None));
    for text in [view_json, dbg, serde_json::to_string(&first).unwrap(), serde_json::to_string(&second).unwrap(), format!("{second:?}")] {
        for p in [ROLE_PASSWORD, OTHER_PASSWORD, "SCRAM-SHA-256$"] {
            assert!(!text.contains(p), "{p:?} sızdı: {text}");
        }
    }

    // G-11: GERÇEK (somutlaşmış) parola ifadesi sunucuda başarısız olur — CREATEROLE'lü süper kullanıcı olmayan rol bir
    // süper kullanıcının parolasını değiştirmeye çalışır → 42501, gizlenmiş ifadede; konum yok, yükte/Debug'da/günlükte
    // ne doğrulayıcı ne düz metin.
    role_password_statement_failure_is_masked_end_to_end(&ts, &env).await;
}

async fn role_password_statement_failure_is_masked_end_to_end(ts: &TestServer, env: &common::Env) {
    let base = cluster_name(ts, ObjectKind::Role, "mlog").await;
    let (creator, sup) = (format!("{base}_c"), format!("{base}_s"));
    let pw = format!("Pw{}", Uuid::new_v4().simple());
    env.admin
        .batch_execute(&format!(
            "CREATE ROLE {creator} LOGIN CREATEROLE PASSWORD {}; CREATE ROLE {sup} SUPERUSER",
            quote_literal(&pw)
        ))
        .await
        .unwrap();
    let mut config = ts.config.clone();
    config.id = Uuid::new_v4();
    config.username = creator.clone();
    let mgr = Arc::new(pgt_core::connection::ConnectionManager::new());
    if mgr.connect(config.clone(), Some(pw)).await.is_err() {
        panic!("CREATEROLE rolüyle bağlanılamadı");
    }
    let (dm, _dir) = manager(&config, mgr.clone());
    let oid: u32 = env.admin.query_one("SELECT oid FROM pg_roles WHERE rolname = $1::text", &[&sup]).await.unwrap().get(0);
    let object = ObjectRef { kind: ObjectKind::Role, oid };
    let ObjectDef::Role(loaded) = dm.load(config.id, None, object).await.unwrap() else { panic!() };
    let mut new = loaded.clone();
    new.password = PasswordChange::Set;
    let req = PlanRequest::Alter { object, old: ObjectDef::Role(loaded), new: ObjectDef::Role(new) };
    let view = dm.preview(config.id, None, &req).await.unwrap();
    assert!(view.statements.len() == 1 && view.statements[0].redacted, "{view:?}");
    let mut o = opts(&view.hash);
    o.password = Some(secret(MASKED_PASSWORD));
    let out = dm.apply(config.id, None, &req, o).await.unwrap();
    let ApplyOutcome::Failed { failed_index, sqlstate, position, error, .. } = &out else { panic!("{out:?}") };
    assert_eq!((*failed_index, sqlstate.as_deref(), *position), (0, Some("42501"), None));
    for text in [error.message.clone(), format!("{:?}", error.detail), format!("{:?}", error.hint), format!("{out:?}"), serde_json::to_string(&out).unwrap()] {
        for p in [MASKED_PASSWORD, "SCRAM-SHA-256$"] {
            assert!(!text.contains(p), "{p:?} sızdı: {text}");
        }
    }
    mgr.disconnect(config.id);
}

/// G-11 senaryosunun parolası (günlükte de aranır).
const MASKED_PASSWORD: &str = "maskeli-parola-K4";

// ================================================================================================================
// Plan 18: Function / Procedure / Trigger / Type / Domain — günlükte gövde, ad, değer, ifade ve SQL yok
// ================================================================================================================

/// Ayırt edici izleyici dizgeler: ad, gövde, yorum, varsayılan, etiket, kısıt ifadesi.
const R_SECRETS: [&str; 9] = [
    "zr_gizli_fn",
    "zr_gizli_govde",
    "zr_gizli_yorum",
    "zr_gizli_varsayilan",
    "zr_gizli_tr",
    "zr_gizli_tablo",
    "zr_gizli_tip",
    "zr_gizli_etiket",
    "zr_gizli_deger",
];

#[tokio::test]
async fn routine_type_logging_is_body_name_value_free() {
    let buf = capture();
    for ts in servers() {
        guarded(routine_logging_body(ts.clone()), cleanup(&ts, "m_logr")).await;
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        for marker in ["DDL uygulandı", "DDL uygulanamadı", "42723", "42710", "Function", "Trigger", "Type", "Domain"] {
            assert!(out.contains(marker), "günlükte {marker:?} yok: {out}");
        }
        if common::version_num(&ts).await >= 110000 {
            assert!(out.contains("Procedure"), "günlükte Procedure yok: {out}");
        }
        for secret in R_SECRETS.iter().copied().chain(["zr_gizli", "FUNCTION", "PROCEDURE", "TRIGGER", "DOMAIN", "$pgt", "plpgsql", "already exists", "BEGIN"]) {
            assert!(!out.contains(secret), "günlükte {secret:?} var: {out}");
        }
        if let Some(p) = ts.password.as_deref().filter(|p| !p.is_empty()) {
            assert!(!out.contains(p), "günlükte parola var");
        }
    }
}

async fn routine_logging_body(ts: TestServer) {
    let env = setup(&ts, "m_logr").await;
    let (dm, _dir) = manager(&ts.config, env.mgr.clone());
    let (server, db) = (env.server, env.db_oid);
    let f = FunctionDef {
        schema: "public".into(),
        name: "zr_gizli_fn".into(),
        owner: None,
        comment: Some("zr_gizli_yorum".into()),
        language: "plpgsql".into(),
        args: vec![FunctionArg {
            mode: ArgMode::In,
            name: Some("a".into()),
            type_name: "text".into(),
            default: Some("'zr_gizli_varsayilan'".into()),
        }],
        returns: Some(FunctionReturn::Trigger),
        body: "BEGIN\n  PERFORM 'zr_gizli_govde';\n  RETURN NEW;\nEND;".into(),
        volatility: Volatility::Volatile,
        strict: false,
        security_definer: false,
        leakproof: false,
        parallel: Parallel::Unsafe,
        cost: None,
        rows: None,
        settings: vec![],
        recreate: false,
        editable: true,
        unsupported: vec![],
    };
    // Trigger fonksiyonu argüman alamaz: argümansız sürüm trigger için; argümanlı (void) sürüm aşırı yükleme.
    let tf = FunctionDef { args: vec![], ..f.clone() };
    let void = FunctionDef { returns: Some(FunctionReturn::Void), body: "BEGIN\n  PERFORM 'zr_gizli_govde';\nEND;".into(), ..f };
    for d in [&tf, &void] {
        let r = apply(&dm, server, db, &create(ObjectDef::Function(d.clone()))).await;
        assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
    }
    // Aynı imza: 42723 (ileti adı içerir; günlüğe yalnızca kod).
    let r = apply(&dm, server, db, &create(ObjectDef::Function(void.clone()))).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("{r:?}") };
    assert_eq!(sqlstate.as_deref(), Some("42723"));
    // Procedure (PG 11+): oluşturma + aynı imzayla tekrar (42723).
    if env.version >= 110000 {
        let p = FunctionDef { name: "zr_gizli_proc".into(), returns: None, ..void.clone() };
        let r = apply(&dm, server, db, &create(ObjectDef::Procedure(p.clone()))).await;
        assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
        let r = apply(&dm, server, db, &create(ObjectDef::Procedure(p))).await;
        let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("{r:?}") };
        assert_eq!(sqlstate.as_deref(), Some("42723"));
    }

    env.sql("CREATE TABLE public.zr_gizli_tablo (id int)").await;
    let trigger = TriggerDef {
        schema: "public".into(),
        table: "zr_gizli_tablo".into(),
        name: "zr_gizli_tr".into(),
        timing: TriggerTiming::After,
        events: TriggerEvents { insert: true, update: false, update_columns: vec![], delete: false, truncate: false },
        level: TriggerLevel::Row,
        when: Some("NEW.id <> 0".into()),
        function_schema: "public".into(),
        function_name: "zr_gizli_fn".into(),
        args: vec![],
        old_table: None,
        new_table: None,
        constraint: false,
        deferrable: false,
        initially_deferred: false,
        enabled: TriggerEnabled::Origin,
        comment: Some("zr_gizli_yorum".into()),
        editable: true,
        unsupported: vec![],
    };
    let r = apply(&dm, server, db, &create(ObjectDef::Trigger(trigger))).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
    let ty = TypeDef {
        schema: "public".into(),
        name: "zr_gizli_tip".into(),
        owner: None,
        comment: Some("zr_gizli_yorum".into()),
        body: TypeBody::Enum { values: vec![EnumValue { label: "zr_gizli_etiket".into(), original: None }] },
        editable: true,
        unsupported: vec![],
    };
    let r = apply(&dm, server, db, &create(ObjectDef::Type(ty.clone()))).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
    // Aynı ad: 42710.
    let r = apply(&dm, server, db, &create(ObjectDef::Type(ty))).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("{r:?}") };
    assert_eq!(sqlstate.as_deref(), Some("42710"));
    let domain = DomainDef {
        schema: "public".into(),
        name: "zr_gizli_dom".into(),
        owner: None,
        comment: Some("zr_gizli_yorum".into()),
        base_type: "text".into(),
        collation: None,
        default: Some("'zr_gizli_varsayilan'".into()),
        not_null: false,
        constraints: vec![DomainCheck {
            name: Some("zr_gizli_kisit".into()),
            expression: "VALUE <> 'zr_gizli_deger'".into(),
            not_valid: false,
            validated: true,
            original: None,
            validate: false,
        }],
        editable: true,
        unsupported: vec![],
    };
    let r = apply(&dm, server, db, &create(ObjectDef::Domain(domain))).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
    // Salt okunur kapısı reddi de günlüğe değer yazmaz (bağlantı açılmaz).
    let oid: u32 = env.admin.query_one("SELECT 'zr_gizli_tip'::regtype::oid", &[]).await.unwrap().get(0);
    let object = ObjectRef { kind: ObjectKind::Type, oid };
    let ObjectDef::Type(mut loaded) = dm.load(server, db, object).await.unwrap() else { panic!() };
    loaded.editable = false;
    loaded.unsupported = vec!["EXTENSION zr_gizli_eklenti (eklentiye ait)".into()];
    let req = PlanRequest::Drop { object, def: ObjectDef::Type(loaded), cascade: false, force: false, concurrently: false, keep_slot: false };
    let r = dm.apply(server, db, &req, opts("x")).await;
    assert!(matches!(&r, Err(pgt_core::Error::Invalid(m)) if !m.contains("zr_gizli")), "{r:?}");
}

// ================================================================================================================
// Veri düzenleyici: günlükte hücre değeri, anahtar, sürüm, kolon/tablo adı, SQL parçası ve PG iletisi yok
// ================================================================================================================

/// Benzersiz izleyici dizgeler: değerlerde, anahtarlarda, tablo/kolon adlarında.
const SECRET_VALUE: &str = "zz_secret_value_zz";
const SECRET_KEY: &str = "zz_secret_key_zz";
const SECRET_TABLE: &str = "zz_secret_table_zz";
const SECRET_COL: &str = "zz_secret_col_zz";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn data_editor_logging_is_value_free() {
    let buf = capture();
    for ts in servers() {
        guarded(data_logging_body(ts.clone()), cleanup_in(&ts, "pgt_data", "log")).await;
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        for marker in ["data_apply", "data_preview", "data_load", "data_select", "conflict", "23505", "applied", "plan_changed", "invalid_def"] {
            assert!(out.contains(marker), "günlükte {marker:?} yok: {out}");
        }
        for secret in [
            SECRET_VALUE,
            SECRET_KEY,
            SECRET_TABLE,
            SECRET_COL,
            "zz_secret",
            "INSERT",
            "UPDATE",
            "DELETE",
            "RETURNING",
            "xmin",
            "txid_current",
            "duplicate key",
            "already exists",
            "Key (",
        ] {
            assert!(!out.contains(secret), "günlükte {secret:?} var: {out}");
        }
        if let Some(p) = ts.password.as_deref().filter(|p| !p.is_empty()) {
            assert!(!out.contains(p), "günlükte parola var");
        }
    }
}

async fn data_logging_body(ts: TestServer) {
    use pgt_ddl::data::DataManager;
    use pgt_ddl::data::model::{CellEdit, CellValue, DataApplyOptions, DataChangeSet, DataOutcome, RowChange, SelectRequest};

    let env = setup_in(&ts, "pgt_data", "log").await;
    let dir = tempfile::tempdir().unwrap();
    let mut registry = Registry::load(dir.path().join("servers.json")).unwrap().registry;
    registry.upsert(ts.config.clone()).unwrap();
    let dm = DataManager::new(env.mgr.clone(), Arc::new(RwLock::new(registry)));
    env.admin
        .batch_execute(&format!(
            "CREATE TABLE {SECRET_TABLE} (k text PRIMARY KEY, {SECRET_COL} text UNIQUE);
             INSERT INTO {SECRET_TABLE} VALUES ('{SECRET_KEY}_1', '{SECRET_VALUE}_1'), ('{SECRET_KEY}_2', '{SECRET_VALUE}_2');"
        ))
        .await
        .unwrap();
    let oid: u32 = env.admin.query_one(&format!("SELECT '{SECRET_TABLE}'::regclass::oid"), &[]).await.unwrap().get(0);
    let object = ObjectRef { kind: ObjectKind::Table, oid };
    let src = dm.load(env.server, env.db_oid, object).await.unwrap();
    let req = SelectRequest { order: vec![], filter: Some(format!("{SECRET_COL} <> '{SECRET_VALUE}_x'")) };
    let sel = dm.select(env.server, env.db_oid, object, &src.fingerprint, &req).await.unwrap().unwrap();
    let rows = env.admin.query(&sel.sql, &[]).await.unwrap();
    let version = |k: &str| -> String {
        rows.iter().find(|r| r.get::<_, String>(0) == k).map(|r| r.get::<_, String>(sel.version_index as usize)).unwrap()
    };
    let (v1, v2) = (version(&format!("{SECRET_KEY}_1")), version(&format!("{SECRET_KEY}_2")));
    let cell = |c: &str, v: String| CellEdit { column: c.into(), value: CellValue::Text { value: v } };
    let set = |changes: Vec<RowChange>| DataChangeSet { object, fingerprint: src.fingerprint.clone(), changes };
    let (server, db) = (env.server, env.db_oid);
    let dm = &dm;
    let apply = |s: DataChangeSet| async move {
        let hash = dm.preview(server, db, &s).await.unwrap().hash;
        let o = DataApplyOptions { apply_id: Uuid::new_v4(), lock_timeout_ms: 5000, expected_hash: hash, confirmed: true };
        dm.apply(server, db, &s, &o).await.unwrap()
    };

    // Insert + Update + Delete uygulanır.
    let ok = apply(set(vec![
        RowChange::Insert { values: vec![cell("k", format!("{SECRET_KEY}_3")), cell(SECRET_COL, format!("{SECRET_VALUE}_3"))] },
        RowChange::Update {
            key: vec![format!("{SECRET_KEY}_1")],
            version: v1.clone(),
            set: vec![cell(SECRET_COL, format!("{SECRET_VALUE}_1b"))],
        },
        RowChange::Delete { key: vec![format!("{SECRET_KEY}_2")], version: v2 },
    ]))
    .await;
    assert!(matches!(ok, DataOutcome::Applied { .. }), "{ok:?}");
    // Bayat sürüm → çakışma.
    let c = apply(set(vec![RowChange::Update {
        key: vec![format!("{SECRET_KEY}_1")],
        version: v1,
        set: vec![cell(SECRET_COL, format!("{SECRET_VALUE}_z"))],
    }]))
    .await;
    assert!(matches!(c, DataOutcome::Failed { conflict: true, .. }), "{c:?}");
    // UNIQUE ihlali: PG iletisi/ayrıntısı değeri içerir — yalnızca sonuçta, günlükte ve `Debug`'ta değil.
    let f = apply(set(vec![RowChange::Insert {
        values: vec![cell("k", format!("{SECRET_KEY}_4")), cell(SECRET_COL, format!("{SECRET_VALUE}_3"))],
    }]))
    .await;
    let DataOutcome::Failed { sqlstate, error, conflict: false, .. } = &f else { panic!("{f:?}") };
    assert_eq!(sqlstate.as_deref(), Some("23505"));
    assert!(format!("{}{:?}", error.message, error.detail).contains(SECRET_VALUE), "PG ayrıntısı kullanıcıya döner: {error:?}");
    assert!(!format!("{f:?}").contains(SECRET_VALUE));
    // Doğrulama hatası (bilinmeyen kolon adı) ve parmak izi farkı.
    let bad = set(vec![RowChange::Insert { values: vec![cell(&format!("{SECRET_COL}_nope"), SECRET_VALUE.into())] }]);
    let view = dm.preview(server, db, &bad).await.unwrap();
    assert_eq!(view.errors.len(), 1);
    let o = DataApplyOptions { apply_id: Uuid::new_v4(), lock_timeout_ms: 5000, expected_hash: view.hash, confirmed: true };
    assert!(dm.apply(server, db, &bad, &o).await.is_err());
    let stale = DataChangeSet { fingerprint: "0000000000000000".into(), ..bad };
    assert!(dm.apply(server, db, &stale, &o).await.is_err());
}

// ================================================================================================================
// Plan 20: yetkiler — günlükte rol adı, şema/tablo adı, yetki listesi ve SQL yok (yalnız op/tür/sonuç kodu)
// ================================================================================================================

/// Ayırt edici izleyici dizgeler: alıcı rol adları, şema ve tablo adı.
const ACL_TAG: &str = "macllog";
const ACL_SCHEMA: &str = "zacl_gizli_sema";
const ACL_TABLE: &str = "zacl_gizli_tablo";

#[tokio::test]
async fn privilege_logging_is_name_and_privilege_free() {
    let buf = capture();
    for ts in servers() {
        guarded(acl_logging_body(ts.clone()), common::cleanup_acl(&ts, common::RT_PREFIX, ACL_TAG)).await;
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        for marker in ["privileges", "default_privileges", "42704", "DDL uygulandı", "DDL uygulanamadı"] {
            assert!(out.contains(marker), "günlükte {marker:?} yok: {out}");
        }
        let (granted, missing) = (common::acl_role(ACL_TAG, "zgizli"), common::acl_role(ACL_TAG, "zyok"));
        for secret in [
            granted.as_str(),
            missing.as_str(),
            "pgt_acl_rt_macllog",
            ACL_SCHEMA,
            ACL_TABLE,
            "zacl_gizli",
            "GRANT",
            "REVOKE",
            "DEFAULT PRIVILEGES",
            "ON TABLES",
            "WITH GRANT OPTION",
            "does not exist",
        ] {
            assert!(!out.contains(secret), "günlükte {secret:?} var: {out}");
        }
        if let Some(p) = ts.password.as_deref().filter(|p| !p.is_empty()) {
            assert!(!out.contains(p), "günlükte parola var");
        }
    }
}

async fn acl_logging_body(ts: TestServer) {
    common::cleanup_acl(&ts, common::RT_PREFIX, ACL_TAG).await;
    let env = setup_in(&ts, common::RT_PREFIX, ACL_TAG).await;
    let (dm, _dir) = manager(&ts.config, env.mgr.clone());
    let (server, db) = (env.server, env.db_oid);
    let granted = common::acl_role(ACL_TAG, "zgizli");
    env.sql(&format!("CREATE ROLE {granted}; CREATE SCHEMA {ACL_SCHEMA}; CREATE TABLE {ACL_SCHEMA}.{ACL_TABLE} (id int)")).await;
    let oid = env.class_oid(ACL_SCHEMA, ACL_TABLE).await;
    let object = ObjectRef { kind: ObjectKind::Table, oid };
    let grant = |who: &str| AclGrant {
        grantee: Some(who.to_string()),
        privileges: vec![PrivilegeGrant { privilege: Privilege::Select, grant_option: true }],
    };
    // GRANT … WITH GRANT OPTION uygulanır.
    let old = dm.load_acl(server, db, object).await.unwrap();
    let mut new = old.clone();
    new.grants.push(grant(&granted));
    let req = PlanRequest::Privileges { object, old, new, cascade: false };
    assert!(matches!(apply(&dm, server, db, &req).await, Ok(ApplyOutcome::Applied { .. })));
    // Olmayan alıcı: 42704 (PG iletisi adı içerir; günlüğe yalnız kod).
    let old = dm.load_acl(server, db, object).await.unwrap();
    let mut new = old.clone();
    new.grants.push(grant(&common::acl_role(ACL_TAG, "zyok")));
    let req = PlanRequest::Privileges { object, old, new, cascade: false };
    let r = apply(&dm, server, db, &req).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("{r:?}") };
    assert_eq!(sqlstate.as_deref(), Some("42704"));
    // Varsayılan yetkiler.
    let scope = DefaultAclScope { role: None, schema_oid: None };
    let old = dm.load_default_acl(server, db, scope.clone()).await.unwrap();
    let mut new = old.clone();
    new.sections.iter_mut().find(|s| s.object_type == DefaultAclObjectType::Tables).unwrap().grants.push(grant(&granted));
    let req = PlanRequest::DefaultPrivileges { scope, old, new };
    assert!(matches!(apply(&dm, server, db, &req).await, Ok(ApplyOutcome::Applied { .. })));
}

// ---- bakım işlemleri (Plan 24) ----

/// Ayırt edici izleyici dizgeler: şema ve tablo adı (VERBOSE iletileri ve hata iletileri bunları içerir).
const MT_SCHEMA: &str = "zmt_gizli_sema";
const MT_TABLE: &str = "zmt_gizli_tablo";

#[tokio::test]
async fn maintenance_logging_is_sql_name_and_message_free() {
    let buf = capture();
    for ts in servers() {
        guarded(maintenance_logging_body(ts.clone()), cleanup(&ts, "m_mtlog")).await;
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        for marker in ["maintenance", "55P03", "DDL uygulandı", "DDL uygulanamadı", "maintenance_progress", "load_maintenance_target"] {
            assert!(out.contains(marker), "günlükte {marker:?} yok: {out}");
        }
        for secret in [MT_SCHEMA, MT_TABLE, "zmt_gizli", "VACUUM", "vacuuming", "pages", "removable", "lock timeout"] {
            assert!(!out.contains(secret), "günlükte {secret:?} var: {out}");
        }
        if let Some(p) = ts.password.as_deref().filter(|p| !p.is_empty()) {
            assert!(!out.contains(p), "günlükte parola var");
        }
    }
}

async fn maintenance_logging_body(ts: TestServer) {
    let env = setup(&ts, "m_mtlog").await;
    let (dm, _dir) = manager(&ts.config, env.mgr.clone());
    let (server, db) = (env.server, env.db_oid);
    env.sql(&format!("CREATE SCHEMA {MT_SCHEMA}; CREATE TABLE {MT_SCHEMA}.{MT_TABLE} (id int); INSERT INTO {MT_SCHEMA}.{MT_TABLE} VALUES (1)")).await;
    let object = ObjectRef { kind: ObjectKind::Table, oid: env.class_oid(MT_SCHEMA, MT_TABLE).await };
    let target = dm.load_maintenance_target(server, db, object).await.unwrap();
    let vacuum = |full: bool| VacuumOptions {
        full,
        freeze: false,
        analyze: false,
        verbose: true,
        disable_page_skipping: false,
        skip_locked: false,
        index_cleanup: None,
        parallel: None,
    };
    // VERBOSE: iletiler sonuçta (ad içerir), günlükte yok.
    let req = PlanRequest::Maintenance { object, target: target.clone(), op: MaintenanceOp::Vacuum(vacuum(false)) };
    let r = apply(&dm, server, db, &req).await;
    let Ok(ApplyOutcome::Applied { messages, .. }) = r else { panic!("{r:?}") };
    assert!(messages.iter().any(|m| m.message.contains(MT_TABLE)), "{messages:?}");
    // Kilit zaman aşımı (başka oturum ACCESS EXCLUSIVE tutarken): günlüğe yalnız kod.
    let name: String = env.admin.query_one("SELECT current_database()::text", &[]).await.unwrap().get(0);
    let locker = pgt_core::testing::admin_client(&ts, &name).await;
    locker.batch_execute(&format!("BEGIN; LOCK TABLE {MT_SCHEMA}.{MT_TABLE} IN ACCESS EXCLUSIVE MODE")).await.unwrap();
    let full = PlanRequest::Maintenance { object, target, op: MaintenanceOp::Vacuum(vacuum(true)) };
    let hash = dm.preview(server, db, &full).await.unwrap().hash;
    let o = ApplyOptions { lock_timeout_ms: 1500, confirmed: true, ..opts(&hash) };
    let id = o.apply_id;
    let dm = Arc::new(dm);
    let dm2 = dm.clone();
    let task = tokio::spawn(async move { dm2.apply(server, db, &full, o).await });
    // Kilit beklerken ilerleme sorgusu (kayıtlı kimlik: katalog sorgusu çalışır, günlükte yalnız işlem adı).
    // Sınırlı: lock_timeout 1,5 sn; 30 sn'de bitmezse iptal edilip test düşer (asılı kalmaz).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !task.is_finished() {
        if std::time::Instant::now() >= deadline {
            dm.cancel(id).await.unwrap();
            panic!("bakım uygulaması 30 sn içinde bitmedi");
        }
        dm.maintenance_progress(server, db, id).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let r = task.await.unwrap();
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("{r:?}") };
    assert_eq!(sqlstate.as_deref(), Some("55P03"));
    locker.batch_execute("COMMIT").await.unwrap();
}

// ================================================================================================================
// Plan 34: Policy / Tablespace — günlükte ifade (USING), ad, yorum ve konum yok
// ================================================================================================================

/// Ayırt edici sırlar: USING ifadesinde, politika/tablespace adında, yorumda ve konum yolunda.
const POL_SECRETS: [&str; 4] = ["zp_gizli_ifade", "zp_gizli_politika", "zp_gizli_tablo", "zp_gizli_yorum"];
const TS_SECRET_LOCATION: &str = "zp_gizli_konum";

#[tokio::test]
async fn policy_tablespace_logging_is_expression_name_and_location_free() {
    let buf = capture();
    for ts in servers() {
        let t = ts.clone();
        let clean = async move {
            cleanup(&t, "m_logp").await;
            common::drop_test_tablespaces(&t, "logts").await;
        };
        guarded(policy_logging_body(ts.clone()), clean).await;
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        for marker in ["DDL uygulandı", "DDL uygulanamadı", "Policy", "42710"] {
            assert!(out.contains(marker), "günlükte {marker:?} yok: {out}");
        }
        let root = common::ts_root();
        if root.is_some() {
            assert!(out.contains("Tablespace") && out.contains("58P01"), "tablespace olayları günlükte olmalı: {out}");
        }
        let ts_name = common::ts_name("logts");
        let mut secrets: Vec<&str> = POL_SECRETS.to_vec();
        secrets.extend([TS_SECRET_LOCATION, "POLICY", "TABLESPACE", "USING", "already exists", "does not exist", ts_name.as_str()]);
        if let Some(r) = root.as_deref() {
            secrets.push(r);
        }
        for secret in secrets {
            assert!(!out.contains(secret), "günlükte {secret:?} var: {out}");
        }
        if let Some(p) = ts.password.as_deref().filter(|p| !p.is_empty()) {
            assert!(!out.contains(p), "günlükte parola var");
        }
    }
}

async fn policy_logging_body(ts: TestServer) {
    let env = setup(&ts, "m_logp").await;
    let (dm, _dir) = manager(&ts.config, env.mgr.clone());
    let (server, db) = (env.server, env.db_oid);
    env.sql("CREATE TABLE public.zp_gizli_tablo (id int)").await;
    let def = PolicyDef {
        schema: "public".into(),
        table: "zp_gizli_tablo".into(),
        name: "zp_gizli_politika".into(),
        command: PolicyCommand::All,
        permissive: true,
        roles: vec![],
        using: Some("(id::text <> 'zp_gizli_ifade')".into()),
        with_check: None,
        comment: Some("zp_gizli_yorum".into()),
        editable: true,
        unsupported: vec![],
        table_rls: None,
    };
    let r = apply(&dm, server, db, &create(ObjectDef::Policy(def.clone()))).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
    // Aynı ad: 42710 → Failed (PG iletisi adı içerir ama günlüğe yalnızca kod gider).
    let r = apply(&dm, server, db, &create(ObjectDef::Policy(def))).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("{r:?}") };
    assert_eq!(sqlstate.as_deref(), Some("42710"));

    // Tablespace: var olmayan konum (58P01; PG iletisi konumu içerir) ve mutlu yol (ts8); ifade/ad/konum günlükte yok.
    let Some(root) = common::ts_root() else { return };
    let name = common::ts_name("logts");
    let tsdef = |loc: String| TablespaceDef {
        name: name.clone(),
        owner: None,
        location: loc,
        options: TablespaceOptions::default(),
        comment: Some("zp_gizli_yorum".into()),
        editable: true,
        unsupported: vec![],
    };
    let bad = create(ObjectDef::Tablespace(tsdef(format!("{root}/{TS_SECRET_LOCATION}"))));
    let r = apply(&dm, server, db, &bad).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("{r:?}") };
    assert_eq!(sqlstate.as_deref(), Some("58P01"));
    let good = create(ObjectDef::Tablespace(tsdef(format!("{root}/ts8"))));
    let r = apply(&dm, server, db, &good).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
}

// ================================================================================================================
// Plan 36: Partition — günlükte sınır değeri, ad ve SQL yok
// ================================================================================================================

#[tokio::test]
async fn partition_logging_is_bound_name_free() {
    let buf = capture();
    for ts in servers() {
        guarded(partition_logging_body(ts.clone()), cleanup(&ts, "m_logq")).await;
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        for marker in ["DDL uygulandı", "DDL uygulanamadı", "Partition", "23514"] {
            assert!(out.contains(marker), "günlükte {marker:?} yok: {out}");
        }
        for secret in ["zp_gizli", "ATTACH", "DETACH", "PARTITION", "FOR VALUES", "violates"] {
            assert!(!out.contains(secret), "günlükte {secret:?} var: {out}");
        }
        if let Some(p) = ts.password.as_deref().filter(|p| !p.is_empty()) {
            assert!(!out.contains(p), "günlükte parola var");
        }
    }
}

async fn partition_logging_body(ts: TestServer) {
    let env = setup(&ts, "m_logq").await;
    let (dm, _dir) = manager(&ts.config, env.mgr.clone());
    let (server, db) = (env.server, env.db_oid);
    env.sql("CREATE TABLE zp_gizli_ust (id text) PARTITION BY LIST (id); CREATE TABLE zp_gizli_tablo (id text)").await;
    let def = |mode, name: &str, value: &str| PartitionDef {
        parent_schema: "public".into(),
        parent_table: "zp_gizli_ust".into(),
        strategy: PartitionStrategy::List,
        key_count: 1,
        mode,
        schema: "public".into(),
        name: name.into(),
        bound: PartitionBound::List { values: vec![format!("'{value}'")] },
        partition_by: None,
        tablespace: None,
        owner: None,
        comment: Some("zp_gizli_yorum".into()),
        detach_pending: false,
        editable: true,
        unsupported: vec![],
    };
    let confirmed = |hash: &str| ApplyOptions { confirmed: true, ..opts(hash) };
    let run = |req: PlanRequest| {
        let dm = &dm;
        async move {
            let hash = dm.preview(server, db, &req).await.unwrap().hash;
            dm.apply(server, db, &req, confirmed(&hash)).await
        }
    };
    // create (Safe) → bağlama (Destructive) → ihlal eden satırla başarısız bağlama → ayırma.
    let r = run(create(ObjectDef::Partition(def(PartitionMode::Create, "zp_gizli_c1", "zp_gizli_deger")))).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
    let r = run(create(ObjectDef::Partition(def(PartitionMode::Attach, "zp_gizli_tablo", "zp_gizli_deger2")))).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
    env.sql("CREATE TABLE zp_gizli_ihlal (id text); INSERT INTO zp_gizli_ihlal VALUES ('zp_gizli_satir')").await;
    let r = run(create(ObjectDef::Partition(def(PartitionMode::Attach, "zp_gizli_ihlal", "zp_gizli_baska")))).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("{r:?}") };
    assert_eq!(sqlstate.as_deref(), Some("23514"));
    let child = env.class_oid("public", "zp_gizli_tablo").await;
    let object = ObjectRef { kind: ObjectKind::Partition, oid: child };
    let loaded = dm.load(server, db, object).await.unwrap();
    let r = run(PlanRequest::Drop { object, def: loaded, cascade: false, force: false, concurrently: false, keep_slot: false }).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "{r:?}");
}

// ================================================================================================================
// Plan 39a: FDW ailesi — günlükte gizli değer, ad ve seçenek değeri yok
// ================================================================================================================

const FDW_MARKER: &str = "pgt_gizli_parola_7f3";
const FDW_NAME: &str = "pgt_iz_ad_q9";
const FDW_VALUE: &str = "pgt_iz_deger_k4";

#[tokio::test]
async fn fdw_logging_is_secret_name_and_option_free() {
    let buf = capture();
    for ts in servers() {
        guarded(fdw_logging_body(ts.clone()), cleanup(&ts, "m_logf")).await;
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        // Yalnız tür/işlem/sayı/kod (metin yazdırılmaz: sızıntı varsa iletiyle yayılmasın).
        for marker in ["DDL uygulandı", "DDL uygulanamadı", "ForeignDataWrapper", "ForeignServer", "UserMapping", "ForeignTable", "HV00D", "42710"] {
            assert!(out.contains(marker), "günlükte {marker:?} yok");
        }
        for secret in [FDW_MARKER, FDW_NAME, FDW_VALUE] {
            assert!(!out.contains(secret), "günlükte {secret:?} var");
        }
        if let Some(p) = ts.password.as_deref().filter(|p| !p.is_empty()) {
            assert!(!out.contains(p), "günlükte parola var");
        }
    }
}

async fn fdw_logging_body(ts: TestServer) {
    let env = setup(&ts, "m_logf").await;
    let (dm, _dir) = manager(&ts.config, env.mgr.clone());
    let (server, db) = (env.server, env.db_oid);
    env.sql("CREATE EXTENSION postgres_fdw").await;
    let opt = |name: &str| GenericOption { name: name.into(), value: FDW_VALUE.into(), original: None };
    let run = |req: PlanRequest, password: Option<&'static str>| {
        let dm = &dm;
        async move {
            let hash = dm.preview(server, db, &req).await.unwrap().hash;
            let o = ApplyOptions { confirmed: true, password: password.map(secret), ..opts(&hash) };
            dm.apply(server, db, &req, o).await
        }
    };
    let fdw = format!("{FDW_NAME}_fdw");
    let srv = |name: &str, fdw: &str| ForeignServerDef {
        name: name.into(),
        fdw: fdw.into(),
        server_type: None,
        version: None,
        owner: None,
        options: vec![opt("host")],
        password: PasswordChange::Set,
        password_set: false,
        comment: Some(FDW_VALUE.into()),
        editable: true,
        unsupported: vec![],
    };
    let w = ForeignDataWrapperDef {
        name: fdw.clone(),
        owner: None,
        handler: None,
        validator: None,
        options: vec![opt("o")],
        comment: Some(FDW_VALUE.into()),
        editable: true,
        unsupported: vec![],
    };
    let r = run(create(ObjectDef::ForeignDataWrapper(w)), None).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "fdw uygulanmalıydı");
    let s = srv(&format!("{FDW_NAME}_srv"), &fdw);
    let r = run(create(ObjectDef::ForeignServer(s.clone())), Some(FDW_MARKER)).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "server uygulanmalıydı");
    let m = UserMappingDef {
        server: s.name.clone(),
        role: None,
        options: vec![opt("user")],
        password: PasswordChange::Set,
        password_set: false,
        editable: true,
        unsupported: vec![],
    };
    let r = run(create(ObjectDef::UserMapping(m)), Some(FDW_MARKER)).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "mapping uygulanmalıydı");
    let t = ForeignTableDef {
        schema: "public".into(),
        name: format!("{FDW_NAME}_ft"),
        owner: None,
        server: s.name.clone(),
        columns: vec![ForeignColumnDef {
            attnum: None,
            name: format!("{FDW_NAME}_kolon"),
            type_name: "text".into(),
            not_null: false,
            default: Some(format!("'{FDW_VALUE}'::text")),
            collation: None,
            options: vec![opt("c")],
            original: None,
        }],
        options: vec![opt("t")],
        comment: Some(FDW_VALUE.into()),
        editable: true,
        unsupported: vec![],
    };
    let r = run(create(ObjectDef::ForeignTable(t)), None).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "foreign table uygulanmalıydı");
    // Yinelenen server (42710; PG iletisi adı içerir) ve postgres_fdw'de geçersiz `password` (HV00D; gizli ifade).
    let r = run(create(ObjectDef::ForeignServer(s)), Some(FDW_MARKER)).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("42710 bekleniyordu") };
    assert_eq!(sqlstate.as_deref(), Some("42710"));
    let r = run(create(ObjectDef::ForeignServer(srv(&format!("{FDW_NAME}_pg"), "postgres_fdw"))), Some(FDW_MARKER)).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("HV00D bekleniyordu") };
    assert_eq!(sqlstate.as_deref(), Some("HV00D"));
}

// ================================================================================================================
// Plan 39b: Publication / Subscription — gizli bağlantı dizgesi, ad, süzgeç ve maske günlüğe girmez
// ================================================================================================================

/// Bu ikilideki tek abonelik testi: `pub_sub_roundtrip.rs`'in `SUB_LOCK`'u süreç genelidir ve test ikilileri sırayla
/// koşar; burada da kilit (gövde + temizlik boyunca) aynı kuralı belgeler.
static SUB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn pub_sub_logging_is_secret_name_free() {
    let buf = capture();
    let _lock = SUB_LOCK.lock().await;
    for ts in servers() {
        guarded(pub_sub_logging_body(ts.clone()), cleanup_replication(&ts, RT_PREFIX, &["m_logps"])).await;
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        // Yalnız tür/işlem/sayı/kod (metin yazdırılmaz: sızıntı varsa iletiyle yayılmasın).
        for marker in ["DDL uygulandı", "DDL uygulanamadı", "Publication", "Subscription", "42710"] {
            assert!(out.contains(marker), "günlükte {marker:?} yok");
        }
        // Gizli işaret, ad/slot adı, süzgeç/yorum değeri ve maskeli bağlantı parçası.
        for secret in [FDW_MARKER, FDW_NAME, FDW_VALUE, "host=127.0.0.1 port="] {
            assert!(!out.contains(secret), "günlükte {secret:?} var");
        }
        if let Some(p) = ts.password.as_deref().filter(|p| !p.is_empty()) {
            assert!(!out.contains(p), "günlükte parola var");
        }
    }
}

async fn pub_sub_logging_body(ts: TestServer) {
    cleanup_replication(&ts, RT_PREFIX, &["m_logps"]).await;
    let env = setup(&ts, "m_logps").await;
    let (dm, _dir) = manager(&ts.config, env.mgr.clone());
    let (server, db, v) = (env.server, env.db_oid, env.version);
    let run = |req: PlanRequest, password: Option<String>| {
        let dm = &dm;
        async move {
            let hash = dm.preview(server, db, &req).await.unwrap().hash;
            let o = ApplyOptions { confirmed: true, password: password.as_deref().map(secret), ..opts(&hash) };
            dm.apply(server, db, &req, o).await
        }
    };
    let table = format!("{FDW_NAME}_t");
    env.sql(&format!("CREATE TABLE {table} (id int PRIMARY KEY, v text)")).await;
    let p = PublicationDef {
        name: format!("{FDW_NAME}_pub"),
        owner: None,
        all_tables: false,
        tables: vec![PublicationTable {
            schema: "public".into(),
            name: table,
            columns: None,
            // PG 15+: süzgeç değeri SQL metnindedir (günlüğe girmemeli).
            row_filter: (v >= 150000).then(|| format!("v <> '{FDW_VALUE}'")),
        }],
        schemas: vec![],
        publish: PublishOps { insert: true, update: true, delete: true, truncate: v >= 110000 },
        via_partition_root: false,
        publish_generated_columns: None,
        comment: Some(FDW_VALUE.into()),
        editable: true,
        unsupported: vec![],
    };
    let r = run(create(ObjectDef::Publication(p.clone())), None).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "yayın uygulanmalıydı");
    // Yinelenen yayın (42710; PG iletisi adı içerir).
    let r = run(create(ObjectDef::Publication(p.clone())), None).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("42710 bekleniyordu") };
    assert_eq!(sqlstate.as_deref(), Some("42710"));

    // Abonelik: bağlanmadan, slot adlı (ad işaretli), devre dışı; bağlantı dizgesi gizli değer.
    let conn = format!("host=127.0.0.1 port=1 dbname={FDW_NAME} user={FDW_NAME} password={FDW_MARKER}");
    let sub = SubscriptionDef {
        name: format!("{FDW_NAME}_sub"),
        owner: None,
        connection: PasswordChange::Set,
        connection_masked: None,
        password_set: None,
        publications: vec![p.name.clone()],
        enabled: false,
        slot_name: Some(format!("{FDW_NAME}_slot")),
        no_slot: false,
        create_slot: false,
        copy_data: false,
        connect: false,
        synchronous_commit: SubSyncCommit::Off,
        binary: false,
        streaming: if v >= 180000 { SubStreaming::Parallel } else { SubStreaming::Off },
        two_phase: false,
        disable_on_error: false,
        origin: SubOrigin::Any,
        password_required: true,
        run_as_owner: false,
        failover: false,
        comment: Some(FDW_VALUE.into()),
        editable: true,
        unsupported: vec![],
        refresh_publication: None,
    };
    let r = run(create(ObjectDef::Subscription(sub.clone())), Some(conn.clone())).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "abonelik uygulanmalıydı");
    // Yinelenen abonelik (42710; gizli plan).
    let r = run(create(ObjectDef::Subscription(sub.clone())), Some(conn.clone())).await;
    let Ok(ApplyOutcome::Failed { sqlstate, .. }) = r else { panic!("42710 bekleniyordu") };
    assert_eq!(sqlstate.as_deref(), Some("42710"));
    // Yükle (maske tanımda) → CONNECTION değiştir → keepSlot ile sil.
    let sql = "SELECT s.oid FROM pg_subscription s WHERE s.subname = $1::text \
               AND s.subdbid = (SELECT d.oid FROM pg_database d WHERE d.datname = current_database())";
    let oid: u32 = env.admin.query_one(sql, &[&sub.name]).await.unwrap().get(0);
    let object = ObjectRef { kind: ObjectKind::Subscription, oid };
    let l = dm.load(server, db, object).await.unwrap();
    let ObjectDef::Subscription(x) = &l else { panic!("abonelik bekleniyordu") };
    assert!(x.connection_masked.as_deref().is_some_and(|m| m.contains("host=127.0.0.1 port=")), "maske tanımda olmalı");
    let new = ObjectDef::Subscription(SubscriptionDef { connection: PasswordChange::Set, ..x.clone() });
    let r = run(PlanRequest::Alter { object, old: l.clone(), new }, Some(conn.clone())).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "CONNECTION uygulanmalıydı");
    let l = dm.load(server, db, object).await.unwrap();
    let drop = PlanRequest::Drop { object, def: l, cascade: false, force: false, concurrently: false, keep_slot: true };
    let r = run(drop, None).await;
    assert!(matches!(r, Ok(ApplyOutcome::Applied { .. })), "silme uygulanmalıydı");
}
