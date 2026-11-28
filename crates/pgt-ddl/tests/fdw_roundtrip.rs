//! FDW / Foreign Server / User Mapping / Foreign Table üreticisi → gerçek sunucu → yükleyici gidiş-dönüş testleri
//! (Plan 39a Task 6; Docker, `PGT_TEST_URLS` yoksa atlanır). Task 7: yönetici entegrasyonu (varsayılanlar,
//! `find_created`, gizli değer uçtan uca, sunucu iletileri), kapılar ve gizli anahtar sınamasının SQL ↔ Rust uyumu.
//!
//! Her test kendi geçici veritabanını (`pgt_ddl_fd_<ana sürüm>_<etiket>`) ve rolünü kurar; başarısız doğrulamadan
//! sonra bile temizlenir. FDW, server ve user mapping veritabanı kapsamlıdır (veritabanıyla birlikte silinir).
//! Gizli değerli adımlar (`password = set`) `DdlManager::apply` ile koşar (somutlaştırma yalnız orada); diğerleri
//! üreticinin planını uygulayıcı gibi tek transaction'da (`Env::exec_tx`).
//!
//! **Sabit nokta (her tür):** create → yükle → beklenen tanıma eşit (seçenekler ada göre sıralanarak); `alter(yüklü,
//! yüklü)` boş plan; `alter(eski, yeni)` → yükle → yeni.
//!
//! **Gizlilik:** ayırt edici işaret `pgt_gizli_parola_7f3` ve matris kapsayıcısının gerçek parolası yüklenen tanımda,
//! önizlemede, `Debug` çıktısında, hata yükünde ve yakalanan `tracing` çıktısında bulunmaz. Bu ikili süreç genelinde
//! (global) `tracing` abonesi kurar (`logging.rs` kalıbı); doğrulama iletileri yakalanan metni yazdırmaz.

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use common::{Env, cleanup_in, db_message, guarded, loopback_conninfo, servers, setup_in};
use pgt_core::Error;
use pgt_core::registry::Registry;
use pgt_core::testing::{TestServer, admin_client};
use pgt_ddl::build;
use pgt_ddl::*;
use uuid::Uuid;

const PFX: &str = "pgt_ddl_fd";
const MARKER: &str = "pgt_gizli_parola_7f3";
const NV: &str = "pgt_fdw_nv";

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

fn opt(name: &str, value: &str) -> GenericOption {
    GenericOption { name: name.into(), value: value.into(), original: None }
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

/// Seçenekler yükleyici biçiminde: `original = Some(ad)`, ada göre sıralı (küme karşılaştırması).
fn norm_opts(v: &[GenericOption]) -> Vec<GenericOption> {
    let mut v: Vec<GenericOption> = v.iter().map(|o| GenericOption { original: Some(o.name.clone()), ..o.clone() }).collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// Karşılaştırma biçimi: seçenek listeleri (kolonlarınki dahil) `norm_opts`, kolon `original = Some(ad)`, kolon
/// `attnum = None` (salt okunur yükleme alanı; beklenen tanımlarda yoktur, ayrıca sınanır).
fn norm(d: &ObjectDef) -> ObjectDef {
    match d.clone() {
        ObjectDef::ForeignDataWrapper(mut x) => {
            x.options = norm_opts(&x.options);
            ObjectDef::ForeignDataWrapper(x)
        }
        ObjectDef::ForeignServer(mut x) => {
            x.options = norm_opts(&x.options);
            ObjectDef::ForeignServer(x)
        }
        ObjectDef::UserMapping(mut x) => {
            x.options = norm_opts(&x.options);
            ObjectDef::UserMapping(x)
        }
        ObjectDef::ForeignTable(mut x) => {
            x.options = norm_opts(&x.options);
            for c in &mut x.columns {
                c.options = norm_opts(&c.options);
                c.original = Some(c.name.clone());
                c.attnum = None;
            }
            ObjectDef::ForeignTable(x)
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

/// Salt okunur tanım: değişiklik ve drop `object` hatası; `alter(l, l)` boş plan.
fn assert_read_only(env: &Env, l: &ObjectDef, changed: &ObjectDef) {
    let e = build::alter(l, changed, &env.ctx(false)).unwrap_err();
    assert_eq!(paths(&e), ["object"], "{l:?}");
    assert_noop(env, l);
    let e = build::drop(l, false, &env.ctx(false)).unwrap_err();
    assert_eq!(paths(&e), ["object"], "{l:?}");
}

/// `alter(old, new)` → tek transaction → yükle → `norm(yüklü) == norm(beklenen)` ve sabit nokta. Yüklüyü döndürür.
async fn step(env: &Env, kind: ObjectKind, oid: u32, old: &ObjectDef, new: &ObjectDef, expected: &ObjectDef, label: &str) -> ObjectDef {
    let p = balter(env, old, new);
    assert!(!p.statements.is_empty(), "{label}: boş plan");
    if let Err(e) = env.try_exec_tx(&p).await {
        panic!("{label}: {e}");
    }
    let l = load_ok(env, kind, oid).await;
    assert_eq!(norm(&l), norm(expected), "{label}");
    assert_noop(env, &l);
    l
}

async fn fdw_oid(env: &Env, name: &str) -> u32 {
    env.admin.query_one("SELECT oid FROM pg_foreign_data_wrapper WHERE fdwname = $1::text", &[&name]).await.unwrap().get(0)
}

async fn server_oid(env: &Env, name: &str) -> u32 {
    env.admin.query_one("SELECT oid FROM pg_foreign_server WHERE srvname = $1::text", &[&name]).await.unwrap().get(0)
}

/// `role = None` → PUBLIC eşlemesi.
async fn um_oid(env: &Env, server: &str, role: Option<&str>) -> u32 {
    let sql = "SELECT u.umid FROM pg_user_mappings u JOIN pg_foreign_server s ON s.oid = u.srvid \
               WHERE s.srvname = $1::text AND u.umuser = COALESCE((SELECT r.oid FROM pg_roles r WHERE r.rolname = $2::text), 0::oid)";
    env.admin.query_one(sql, &[&server, &role]).await.unwrap().get(0)
}

/// Sunucu kataloğunda server'ın `password` seçeneği tam olarak `value` mı (değer parametre; hiçbir yere yazdırılmaz).
async fn server_password_is(env: &Env, oid: u32, value: &str) -> bool {
    let sql = "SELECT COALESCE(srvoptions @> ARRAY['password=' || $2::text], false) FROM pg_foreign_server WHERE oid = $1";
    env.admin.query_one(sql, &[&oid, &value]).await.unwrap().get(0)
}

/// Server'da `password` seçeneği var mı.
async fn server_has_password(env: &Env, oid: u32) -> bool {
    let sql = "SELECT EXISTS (SELECT 1 FROM pg_foreign_server s, pg_options_to_table(s.srvoptions) o                WHERE s.oid = $1 AND o.option_name = 'password')";
    env.admin.query_one(sql, &[&oid]).await.unwrap().get(0)
}

// ---- DdlManager ----

struct Fx {
    dm: DdlManager,
    _dir: tempfile::TempDir,
}

fn fx(env: &Env, ts: &TestServer) -> Fx {
    fx_with(env, ts, false, None)
}

/// Kayıttaki koruma bayraklarıyla (salt okunur kilit, üretim etiketi) yönetici.
fn fx_with(env: &Env, ts: &TestServer, locked: bool, label: Option<&str>) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let mut registry = Registry::load(dir.path().join("servers.json")).unwrap().registry;
    let mut config = ts.config.clone();
    config.read_only_lock = locked;
    config.label = label.map(str::to_string);
    registry.upsert(config).unwrap();
    Fx { dm: DdlManager::new(env.mgr.clone(), Arc::new(RwLock::new(registry))), _dir: dir }
}

impl Fx {
    /// Önizler (önizleme temiz olmalı) ve onaylı uygular; `secret` gizli değer.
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
        out
    }

    async fn applied(&self, env: &Env, ts: &TestServer, req: &PlanRequest, secret: Option<&str>, label: &str) {
        let out = self.apply(env, ts, req, secret).await;
        assert!(matches!(out, ApplyOutcome::Applied { .. }), "{label}: uygulanmalıydı: {out:?}");
    }

    /// Önizleme hash'iyle, onaysız uygulama denemesi; `edit` seçenekleri değiştirir. Kapı reddi `Err` olarak döner.
    async fn try_apply(&self, env: &Env, req: &PlanRequest, edit: impl FnOnce(&mut ApplyOptions)) -> pgt_core::Result<ApplyOutcome> {
        let view = self.dm.preview(env.server, env.db_oid, req).await.unwrap();
        let mut opts = ApplyOptions {
            apply_id: Uuid::new_v4(),
            lock_timeout_ms: 5000,
            expected_hash: view.hash.clone(),
            confirmed: false,
            confirmed_production: false,
            password: None,
        };
        edit(&mut opts);
        self.dm.apply(env.server, env.db_oid, req, opts).await
    }

    /// Uygulanır ve `created` döner (`Applied` değilse panik).
    async fn created(&self, env: &Env, ts: &TestServer, req: &PlanRequest, secret: Option<&str>, label: &str) -> Option<ObjectRef> {
        match self.apply(env, ts, req, secret).await {
            ApplyOutcome::Applied { created, messages, .. } => {
                assert_clean(&format!("{messages:?}"), ts, label);
                created
            }
            out => panic!("{label}: uygulanmalıydı: {out:?}"),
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

// ================================================================================================================
// FDW
// ================================================================================================================

fn fdw(name: &str) -> ForeignDataWrapperDef {
    ForeignDataWrapperDef {
        name: name.into(),
        owner: None,
        handler: None,
        validator: None,
        options: vec![],
        comment: None,
        editable: true,
        unsupported: vec![],
    }
}

fn pref(schema: &str, name: &str) -> Option<ProcRef> {
    Some(ProcRef { schema: schema.into(), name: name.into() })
}

async fn fdw_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "fdw").await;
    env.sql("CREATE EXTENSION postgres_fdw").await;

    // Eklentiye ait FDW: salt okunur; handler/validator eklentinin şemasında.
    let pg = load_ok(&env, ObjectKind::ForeignDataWrapper, fdw_oid(&env, "postgres_fdw").await).await;
    let ObjectDef::ForeignDataWrapper(w) = &pg else { panic!("fdw bekleniyordu") };
    assert!(!w.editable);
    assert_eq!(w.unsupported, ["EXTENSION postgres_fdw (eklentiye ait)"]);
    assert_eq!(w.handler, pref("public", "postgres_fdw_handler"));
    assert_eq!(w.validator, pref("public", "postgres_fdw_validator"));
    assert_eq!(w.owner.as_deref(), Some(env.me.as_str()));
    let changed = ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef { comment: s("x"), ..w.clone() });
    assert_read_only(&env, &pg, &changed);

    // Kendi FDW'miz (handler/validator yok; her seçeneği kabul eder): create → load → eşit.
    let d = ForeignDataWrapperDef { options: vec![opt("a", "1"), opt("b", "2")], comment: s("fdw yorum"), ..fdw(NV) };
    env.exec_tx(&build::create(&ObjectDef::ForeignDataWrapper(d.clone()), &env.ctx(false)).unwrap()).await;
    let oid = fdw_oid(&env, NV).await;
    let l = load_ok(&env, ObjectKind::ForeignDataWrapper, oid).await;
    let expected = ForeignDataWrapperDef { owner: Some(env.me.clone()), ..d.clone() };
    assert_eq!(norm(&l), norm(&ObjectDef::ForeignDataWrapper(expected.clone())));
    assert_noop(&env, &l);
    // Katalog sırası korunur (WITH ORDINALITY).
    let ObjectDef::ForeignDataWrapper(lw) = &l else { panic!() };
    let names: Vec<&str> = lw.options.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert!(lw.options.iter().all(|o| o.original.as_deref() == Some(o.name.as_str())));

    let fd = |l: &ObjectDef| match l {
        ObjectDef::ForeignDataWrapper(x) => x.clone(),
        other => panic!("fdw bekleniyordu: {other:?}"),
    };
    let k = ObjectKind::ForeignDataWrapper;
    // Seçenek ADD/SET/DROP.
    let cur = fd(&l);
    let new = ForeignDataWrapperDef { options: vec![cur.options[0].clone(), opt("c", "3")], ..cur.clone() };
    let new = ForeignDataWrapperDef { options: new.options.into_iter().map(|o| if o.name == "a" { GenericOption { value: "10".into(), ..o } } else { o }).collect(), ..new };
    let n = ObjectDef::ForeignDataWrapper(new);
    let l = step(&env, k, oid, &l, &n, &n, "seçenek ADD/SET/DROP").await;
    // Yeniden adlandırma + yorum.
    let new = ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef { name: "pgt_fdw_nv2".into(), comment: s("yeni yorum"), ..fd(&l) });
    let l = step(&env, k, oid, &l, &new, &new, "rename + yorum").await;
    // HANDLER/VALIDATOR ekle (postgres_fdw fonksiyonları).
    let new = ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef {
        handler: pref("public", "postgres_fdw_handler"),
        validator: pref("public", "postgres_fdw_validator"),
        ..fd(&l)
    });
    let l = step(&env, k, oid, &l, &new, &new, "HANDLER + VALIDATOR").await;
    // NO HANDLER (doğrulayıcı kalır); yorum kaldır.
    let new = ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef { handler: None, comment: None, ..fd(&l) });
    let l = step(&env, k, oid, &l, &new, &new, "NO HANDLER").await;
    // NO VALIDATOR.
    let new = ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef { validator: None, ..fd(&l) });
    let l = step(&env, k, oid, &l, &new, &new, "NO VALIDATOR").await;
    // Yerleşik doğrulayıcı (pg_catalog).
    let new = ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef { validator: pref("pg_catalog", "postgresql_fdw_validator"), options: vec![], ..fd(&l) });
    let l = step(&env, k, oid, &l, &new, &new, "pg_catalog doğrulayıcı").await;

    // Drop → yok.
    env.exec_tx(&build::drop(&l, false, &env.ctx(false)).unwrap()).await;
    let e = try_load(&env, k, oid).await.unwrap_err();
    assert!(matches!(&e, Error::NotFound(m) if m == "foreign data wrapper"), "{e:?}");
}

docker_test!(fdw_create_load_alter_roundtrip, fdw_body, "fdw");

// ================================================================================================================
// Foreign server (gizli parola)
// ================================================================================================================

fn server(name: &str, fdw: &str) -> ForeignServerDef {
    ForeignServerDef {
        name: name.into(),
        fdw: fdw.into(),
        server_type: None,
        version: None,
        owner: None,
        options: vec![],
        password: PasswordChange::Keep,
        password_set: false,
        comment: None,
        editable: true,
        unsupported: vec![],
    }
}

fn srv(l: &ObjectDef) -> ForeignServerDef {
    match l {
        ObjectDef::ForeignServer(x) => x.clone(),
        other => panic!("server bekleniyordu: {other:?}"),
    }
}

async fn server_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "srv").await;
    let f = fx(&env, &ts);
    env.sql(&format!("CREATE FOREIGN DATA WRAPPER {NV}")).await;
    let k = ObjectKind::ForeignServer;

    // Create: TYPE/VERSION/seçenekler/yorum + gizli parola (DdlManager ile somutlaşır).
    let d = ForeignServerDef {
        server_type: s("pg"),
        version: s("1.0"),
        options: vec![opt("host", "h"), opt("port", "1")],
        password: PasswordChange::Set,
        comment: s("srv yorum"),
        ..server("pgt_srv", NV)
    };
    f.applied(&env, &ts, &create_req(ObjectDef::ForeignServer(d.clone())), Some(MARKER), "create").await;
    let oid = server_oid(&env, "pgt_srv").await;
    assert!(server_password_is(&env, oid, MARKER).await, "parola sunucuya yazılmalıydı");
    let l = load_ok(&env, k, oid).await;
    assert_def_clean(&l, &ts, "yüklenen server");
    let expected = ForeignServerDef { owner: Some(env.me.clone()), password: PasswordChange::Keep, password_set: true, ..d.clone() };
    assert_eq!(norm(&l), norm(&ObjectDef::ForeignServer(expected)));
    assert!(srv(&l).options.iter().all(|o| o.name != "password"));
    assert_noop(&env, &l);

    // SET (yeni değer) → password_set doğru, değer değişti.
    let new = ForeignServerDef { password: PasswordChange::Set, ..srv(&l) };
    let second = format!("{MARKER}_yeni");
    f.applied(&env, &ts, &alter_req(k, oid, &l, ObjectDef::ForeignServer(new)), Some(&second), "SET password").await;
    assert!(server_password_is(&env, oid, &second).await, "yeni parola yazılmalıydı");
    let l = load_ok(&env, k, oid).await;
    assert_def_clean(&l, &ts, "SET sonrası");
    assert!(srv(&l).password_set);
    assert_noop(&env, &l);

    // clear → password_set = false.
    let new = ForeignServerDef { password: PasswordChange::Clear, ..srv(&l) };
    f.applied(&env, &ts, &alter_req(k, oid, &l, ObjectDef::ForeignServer(new)), None, "clear").await;
    assert!(!server_has_password(&env, oid).await, "parola silinmeliydi");
    let l = load_ok(&env, k, oid).await;
    let expected = ForeignServerDef { password_set: false, ..srv(&l) };
    assert!(!srv(&l).password_set);
    assert_noop(&env, &l);

    // VERSION kaldır (VERSION NULL) / ekle; rename; seçenek farkı.
    let new = ObjectDef::ForeignServer(ForeignServerDef { version: None, ..expected.clone() });
    assert!(sqls(&balter(&env, &l, &new)).contains(&"ALTER SERVER pgt_srv VERSION NULL"));
    let l = step(&env, k, oid, &l, &new, &new, "VERSION NULL").await;
    let new = ObjectDef::ForeignServer(ForeignServerDef { version: s("2.0"), options: vec![opt("host", "h2"), opt("db", "x")], ..srv(&l) });
    let l = step(&env, k, oid, &l, &new, &new, "VERSION + seçenekler").await;
    let new = ObjectDef::ForeignServer(ForeignServerDef { name: "pgt_srv2".into(), comment: None, ..srv(&l) });
    let l = step(&env, k, oid, &l, &new, &new, "rename").await;
    assert_eq!(srv(&l).server_type.as_deref(), Some("pg"));

    // Gizli parola rename ile aynı planda: gizli ifade yeni adla.
    let new = ForeignServerDef { name: "pgt_srv3".into(), password: PasswordChange::Set, ..srv(&l) };
    f.applied(&env, &ts, &alter_req(k, oid, &l, ObjectDef::ForeignServer(new)), Some(MARKER), "rename + SET").await;
    let l = load_ok(&env, k, oid).await;
    assert_eq!((srv(&l).name.as_str(), srv(&l).password_set), ("pgt_srv3", true));
    assert_def_clean(&l, &ts, "rename + SET sonrası");

    // `sslpassword` (password dışı gizli anahtar) → salt okunur, değer hiçbir alanda yok.
    env.sql(&format!("ALTER SERVER pgt_srv3 OPTIONS (ADD sslpassword '{MARKER}')")).await;
    let l = load_ok(&env, k, oid).await;
    assert_def_clean(&l, &ts, "sslpassword");
    let x = srv(&l);
    assert_eq!(x.unsupported, ["gizli seçenek sslpassword"]);
    assert!(!x.editable && x.password_set);
    assert!(x.options.iter().all(|o| o.name != "sslpassword"));
    assert_read_only(&env, &l, &ObjectDef::ForeignServer(ForeignServerDef { comment: s("x"), ..x.clone() }));
}

docker_test!(server_password_roundtrip, server_body, "srv");

// ================================================================================================================
// Loopback: somutlaşan parola gerçekten kullanılır
// ================================================================================================================

fn mapping(server: &str, role: Option<&str>) -> UserMappingDef {
    UserMappingDef {
        server: server.into(),
        role: role.map(str::to_string),
        options: vec![],
        password: PasswordChange::Keep,
        password_set: false,
        editable: true,
        unsupported: vec![],
    }
}

fn um(l: &ObjectDef) -> UserMappingDef {
    match l {
        ObjectDef::UserMapping(x) => x.clone(),
        other => panic!("user mapping bekleniyordu: {other:?}"),
    }
}

fn col(name: &str, ty: &str) -> ForeignColumnDef {
    ForeignColumnDef { attnum: None, name: name.into(), type_name: ty.into(), not_null: false, default: None, collation: None, options: vec![], original: None }
}

fn ftable(schema: &str, name: &str, server: &str) -> ForeignTableDef {
    ForeignTableDef {
        schema: schema.into(),
        name: name.into(),
        owner: None,
        server: server.into(),
        columns: vec![],
        options: vec![],
        comment: None,
        editable: true,
        unsupported: vec![],
    }
}

/// Yeni bağlantıda (postgres_fdw bağlantı önbelleği paylaşılmasın) `SELECT count(*)`; `role` → önce `SET ROLE`.
async fn remote_count(ts: &TestServer, db: &str, role: Option<&str>) -> Result<i64, String> {
    let c = admin_client(ts, db).await;
    if let Some(r) = role {
        c.batch_execute(&format!("SET ROLE {}", quote_ident(r))).await.unwrap();
    }
    c.query_one("SELECT count(*) FROM public.ft_lb", &[]).await.map(|r| r.get(0)).map_err(|e| db_message(&e))
}

async fn loopback_body(ts: TestServer) {
    let Some(real) = ts.password.clone() else {
        eprintln!("sunucu parolası yok, loopback testi atlanıyor");
        return;
    };
    let env = setup_in(&ts, PFX, "lb").await;
    let f = fx(&env, &ts);
    let db = common::db_name_in(&ts, PFX, "lb").await;
    env.sql("CREATE EXTENSION postgres_fdw; CREATE TABLE public.lt (id int); INSERT INTO public.lt VALUES (1), (2), (3)").await;
    let (host, port, dbname, user) = loopback_conninfo(&ts, &db).await;

    let d = ForeignServerDef { options: vec![opt("host", &host), opt("port", &port), opt("dbname", &dbname)], ..server("pgt_lb", "postgres_fdw") };
    f.applied(&env, &ts, &create_req(ObjectDef::ForeignServer(d)), None, "loopback server").await;
    let srv_l = load_ok(&env, ObjectKind::ForeignServer, server_oid(&env, "pgt_lb").await).await;
    assert!(srv(&srv_l).editable, "eklentiye ait FDW altındaki server düzenlenebilir olmalı: {srv_l:?}");
    assert_noop(&env, &srv_l);

    // PUBLIC ve test rolü için eşleme: `user` + gerçek parola (yalnız `Secret`'e aktarılır).
    for role in [None, Some(env.role.as_str())] {
        let m = UserMappingDef { options: vec![opt("user", &user)], password: PasswordChange::Set, ..mapping("pgt_lb", role) };
        f.applied(&env, &ts, &create_req(ObjectDef::UserMapping(m)), Some(&real), "mapping").await;
    }
    let ft = ForeignTableDef {
        columns: vec![col("id", "integer")],
        options: vec![opt("schema_name", "public"), opt("table_name", "lt")],
        ..ftable("public", "ft_lb", "pgt_lb")
    };
    env.exec_tx(&build::create(&ObjectDef::ForeignTable(ft), &env.ctx(false)).unwrap()).await;
    env.sql(&format!("GRANT SELECT ON public.ft_lb TO {}", env.role)).await;

    // Süper kullanıcı (PUBLIC eşlemesi) ve test rolü (kendi eşlemesi) uzak sorguda parolayla bağlanır.
    assert_eq!(remote_count(&ts, &db, None).await, Ok(3), "PUBLIC eşlemesi");
    assert_eq!(remote_count(&ts, &db, Some(&env.role)).await, Ok(3), "rol eşlemesi");

    for role in [None, Some(env.role.as_str())] {
        let oid = um_oid(&env, "pgt_lb", role).await;
        let l = load_ok(&env, ObjectKind::UserMapping, oid).await;
        assert_def_clean(&l, &ts, "yüklenen mapping");
        let expected = UserMappingDef { options: vec![opt("user", &user)], password_set: true, ..mapping("pgt_lb", role) };
        assert_eq!(norm(&l), norm(&ObjectDef::UserMapping(expected)));
        assert_noop(&env, &l);
    }

    // Ters kanıt: yanlış parola → uzak bağlantı reddedilir; doğru parolayla yeniden çalışır.
    let oid = um_oid(&env, "pgt_lb", None).await;
    let l = load_ok(&env, ObjectKind::UserMapping, oid).await;
    let new = ObjectDef::UserMapping(UserMappingDef { password: PasswordChange::Set, ..um(&l) });
    f.applied(&env, &ts, &alter_req(ObjectKind::UserMapping, oid, &l, new.clone()), Some("pgt-yanlis-parola"), "yanlış parola").await;
    let e = remote_count(&ts, &db, None).await.unwrap_err();
    assert_clean(&e, &ts, "uzak bağlantı hatası");
    let l = load_ok(&env, ObjectKind::UserMapping, oid).await;
    f.applied(&env, &ts, &alter_req(ObjectKind::UserMapping, oid, &l, new), Some(&real), "doğru parola").await;
    assert_eq!(remote_count(&ts, &db, None).await, Ok(3), "parola geri yüklendi");
}

docker_test!(loopback_password_is_materialized, loopback_body, "lb");

// ================================================================================================================
// Foreign table
// ================================================================================================================

fn ftd(l: &ObjectDef) -> ForeignTableDef {
    match l {
        ObjectDef::ForeignTable(x) => x.clone(),
        other => panic!("foreign table bekleniyordu: {other:?}"),
    }
}

fn with_col(d: &ForeignTableDef, name: &str, f: impl FnOnce(&mut ForeignColumnDef)) -> ForeignTableDef {
    let mut d = d.clone();
    f(d.columns.iter_mut().find(|c| c.name == name).unwrap_or_else(|| panic!("kolon {name} yok")));
    d
}

async fn foreign_table_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "ft").await;
    env.sql(&format!("CREATE FOREIGN DATA WRAPPER {NV}; CREATE SERVER pgt_s FOREIGN DATA WRAPPER {NV}; CREATE SCHEMA s2")).await;
    let k = ObjectKind::ForeignTable;

    // Create: iki kolon (kolon seçeneği, collation, varsayılan, NOT NULL) + tablo seçenekleri + yorum.
    let d = ForeignTableDef {
        columns: vec![
            ForeignColumnDef { not_null: true, default: s("1"), options: vec![opt("c", "1")], ..col("id", "integer") },
            ForeignColumnDef { collation: s("C"), ..col("t", "text") },
        ],
        options: vec![opt("b", "2"), opt("a", "1")],
        comment: s("ft yorum"),
        ..ftable("public", "ft", "pgt_s")
    };
    env.exec_tx(&build::create(&ObjectDef::ForeignTable(d.clone()), &env.ctx(false)).unwrap()).await;
    let oid = env.class_oid("public", "ft").await;
    let l = load_ok(&env, k, oid).await;
    let expected = ForeignTableDef { owner: Some(env.me.clone()), ..d.clone() };
    assert_eq!(norm(&l), norm(&ObjectDef::ForeignTable(expected)));
    // `attnum` yüklemede dolar (Plan 40 odak eşlemesi).
    assert_eq!(ftd(&l).columns.iter().map(|c| c.attnum).collect::<Vec<_>>(), [Some(1), Some(2)]);
    assert_noop(&env, &l);
    // Katalog sırası (b, a) korunur.
    let names: Vec<String> = ftd(&l).options.iter().map(|o| o.name.clone()).collect();
    assert_eq!(names, ["b", "a"]);

    let ft = |d: ForeignTableDef| ObjectDef::ForeignTable(d);
    // Kolon yeniden adlandırma.
    let new = ft(with_col(&ftd(&l), "t", |c| c.name = "t2".into()));
    let l = step(&env, k, oid, &l, &new, &new, "RENAME COLUMN").await;
    // Tip değişimi (varsayılanlı kolon; Task 5: DROP/SET DEFAULT sarmalı).
    let new = ft(with_col(&ftd(&l), "id", |c| c.type_name = "bigint".into()));
    let p = balter(&env, &l, &new);
    assert!(sqls(&p).iter().any(|s| s.contains("DROP DEFAULT")) && sqls(&p).iter().any(|s| s.contains("SET DEFAULT")), "{:?}", sqls(&p));
    let l = step(&env, k, oid, &l, &new, &new, "TYPE bigint").await;
    // NOT NULL değişimi.
    let new = with_col(&ftd(&l), "id", |c| c.not_null = false);
    let new = ft(with_col(&new, "t2", |c| c.not_null = true));
    let l = step(&env, k, oid, &l, &new, &new, "NOT NULL").await;
    // DEFAULT.
    let new = ft(with_col(&ftd(&l), "t2", |c| c.default = s("'x'::text")));
    let l = step(&env, k, oid, &l, &new, &new, "SET DEFAULT").await;
    // Kolon OPTIONS (SET + ADD).
    let new = ft(with_col(&ftd(&l), "id", |c| c.options = vec![opt("c", "9"), opt("d", "4")]));
    let l = step(&env, k, oid, &l, &new, &new, "kolon OPTIONS").await;
    // ADD COLUMN.
    let mut nd = ftd(&l);
    nd.columns.push(ForeignColumnDef { options: vec![opt("e", "5")], ..col("n", "numeric(10,2)") });
    let new = ft(nd);
    let l = step(&env, k, oid, &l, &new, &new, "ADD COLUMN").await;
    // DROP COLUMN.
    let mut nd = ftd(&l);
    nd.columns.retain(|c| c.name != "t2");
    let new = ft(nd);
    let l = step(&env, k, oid, &l, &new, &new, "DROP COLUMN").await;
    // Varsayılanı olan kolonun tipi kendiliğinden dönüştürülemeyen tipe değişir (integer → text): gerçek PG'de
    // DROP DEFAULT / TYPE / SET DEFAULT sırası gerekir (aksi 42804).
    let new = ft(with_col(&ftd(&l), "id", |c| {
        c.type_name = "text".into();
        c.default = s("'1'::text");
    }));
    let l = step(&env, k, oid, &l, &new, &new, "TYPE text + varsayılan").await;
    // Rename + SET SCHEMA + tablo seçenekleri + yorum kaldır.
    let new = ft(ForeignTableDef {
        schema: "s2".into(),
        name: "ft2".into(),
        options: vec![opt("a", "5"), opt("z", "9")],
        comment: None,
        ..ftd(&l)
    });
    let l = step(&env, k, oid, &l, &new, &new, "rename + SET SCHEMA + OPTIONS").await;
    // Drop.
    env.exec_tx(&build::drop(&l, false, &env.ctx(false)).unwrap()).await;
    let e = try_load(&env, k, oid).await.unwrap_err();
    assert!(matches!(&e, Error::NotFound(m) if m == "foreign table"), "{e:?}");

    // Salt okunur: CHECK kısıtı.
    env.sql("CREATE FOREIGN TABLE public.ft_c (id int) SERVER pgt_s; ALTER FOREIGN TABLE public.ft_c ADD CONSTRAINT c CHECK (id > 0)").await;
    let l = load_ok(&env, k, env.class_oid("public", "ft_c").await).await;
    assert_eq!((ftd(&l).editable, ftd(&l).unsupported), (false, vec!["CHECK c".to_string()]));
    assert_read_only(&env, &l, &ft(ForeignTableDef { comment: s("x"), ..ftd(&l) }));
    // Kalıtım.
    env.sql("CREATE TABLE public.lpar (a int); CREATE FOREIGN TABLE public.ft_i (b int) INHERITS (public.lpar) SERVER pgt_s").await;
    let l = load_ok(&env, k, env.class_oid("public", "ft_i").await).await;
    assert_eq!((ftd(&l).editable, ftd(&l).unsupported), (false, vec!["INHERITS (kalıtım)".to_string()]));
    assert_read_only(&env, &l, &ft(ForeignTableDef { comment: s("x"), ..ftd(&l) }));
    // Kalıtım üst tablosu olan foreign table (inceleme M2): kolon değişikliği çocuğa yayılır → aynı gerekçeyle salt okunur.
    env.sql("CREATE FOREIGN TABLE public.ft_par (a int) SERVER pgt_s; CREATE TABLE public.ft_child (b int) INHERITS (public.ft_par)").await;
    let l = load_ok(&env, k, env.class_oid("public", "ft_par").await).await;
    assert_eq!((ftd(&l).editable, ftd(&l).unsupported), (false, vec!["INHERITS (kalıtım)".to_string()]));
    assert_read_only(&env, &l, &ft(ForeignTableDef { comment: s("x"), ..ftd(&l) }));
    // Bölüm (PG 11+).
    if env.version >= 110000 {
        env.sql("CREATE TABLE public.lp (a int) PARTITION BY LIST (a); CREATE FOREIGN TABLE public.ft_p PARTITION OF public.lp FOR VALUES IN (1) SERVER pgt_s").await;
        let l = load_ok(&env, k, env.class_oid("public", "ft_p").await).await;
        assert_eq!((ftd(&l).editable, ftd(&l).unsupported), (false, vec!["PARTITION OF (bölüm)".to_string()]));
        assert_read_only(&env, &l, &ft(ForeignTableDef { comment: s("x"), ..ftd(&l) }));
    } else {
        eprintln!("bölüm adımı PG 11+ gerektirir, atlanıyor");
    }
    // Üretilmiş kolon (PG 12+).
    if env.version >= 120000 {
        env.sql("CREATE FOREIGN TABLE public.ft_g (a int, b int GENERATED ALWAYS AS (a * 2) STORED) SERVER pgt_s").await;
        let l = load_ok(&env, k, env.class_oid("public", "ft_g").await).await;
        assert_eq!((ftd(&l).editable, ftd(&l).unsupported), (false, vec!["üretilmiş kolon b".to_string()]));
        assert_eq!(ftd(&l).columns[1].default, None);
        assert_read_only(&env, &l, &ft(ForeignTableDef { comment: s("x"), ..ftd(&l) }));
    } else {
        eprintln!("üretilmiş kolon adımı PG 12+ gerektirir, atlanıyor");
    }
    // Gizli anahtarlı kolon seçeneği → salt okunur, değer yok.
    env.sql(&format!("CREATE FOREIGN TABLE public.ft_x (a int OPTIONS (password '{MARKER}')) SERVER pgt_s")).await;
    let l = load_ok(&env, k, env.class_oid("public", "ft_x").await).await;
    assert_def_clean(&l, &ts, "gizli kolon seçeneği");
    assert_eq!((ftd(&l).editable, ftd(&l).unsupported), (false, vec!["gizli seçenek password".to_string()]));
    // Sistem şemasındaki nesne yok; olmayan oid → NotFound.
    let e = try_load(&env, k, 1).await.unwrap_err();
    assert!(matches!(&e, Error::NotFound(m) if m == "foreign table"), "{e:?}");
}

docker_test!(foreign_table_roundtrip, foreign_table_body, "ft");

// ================================================================================================================
// User mapping: okuma izni ve gizli anahtarlar
// ================================================================================================================

async fn mapping_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "um").await;
    let db = common::db_name_in(&ts, PFX, "um").await;
    let me = quote_ident(&env.me);
    env.sql(&format!(
        "CREATE FOREIGN DATA WRAPPER {NV}; CREATE SERVER pgt_s FOREIGN DATA WRAPPER {NV};
         CREATE USER MAPPING FOR {me} SERVER pgt_s OPTIONS (user 'u', password '{MARKER}');
         CREATE USER MAPPING FOR PUBLIC SERVER pgt_s"
    ))
    .await;
    let k = ObjectKind::UserMapping;
    let mine = um_oid(&env, "pgt_s", Some(&env.me)).await;

    // Süper kullanıcı: okunur, parola yalnız `password_set`.
    let l = load_ok(&env, k, mine).await;
    assert_def_clean(&l, &ts, "süper kullanıcı yüklemesi");
    let expected = UserMappingDef { options: vec![opt("user", "u")], password_set: true, ..mapping("pgt_s", Some(&env.me)) };
    assert_eq!(norm(&l), norm(&ObjectDef::UserMapping(expected)));
    assert_noop(&env, &l);

    // Süper kullanıcı olmayan rol (server üzerinde USAGE yok), ayrı bağlantı: başka role ait eşleme okunamaz.
    let limited = admin_client(&ts, &db).await;
    limited.batch_execute(&format!("SET ROLE {}", env.role)).await.unwrap();
    let r = load_in(&limited, env.version, ObjectRef { kind: k, oid: mine }).await.unwrap();
    assert_def_clean(&r, &ts, "yetkisiz yükleme");
    let x = um(&r);
    assert_eq!(x.unsupported, ["seçenekler okunamadı (yetki)"]);
    assert_eq!((x.options.len(), x.password_set, x.editable, x.role.as_deref()), (0, false, false, Some(env.me.as_str())));
    assert_read_only(&env, &r, &ObjectDef::UserMapping(UserMappingDef { options: vec![opt("user", "v")], ..x.clone() }));

    // Seçeneksiz ama okunabilir PUBLIC eşlemesi düzenlenebilir.
    let pub_oid = um_oid(&env, "pgt_s", None).await;
    let l = load_ok(&env, k, pub_oid).await;
    assert_eq!(norm(&l), norm(&ObjectDef::UserMapping(mapping("pgt_s", None))));
    assert_noop(&env, &l);
    // Seçenek ADD → load → eşit; DROP.
    let new = ObjectDef::UserMapping(UserMappingDef { options: vec![opt("user", "pub")], ..um(&l) });
    let l = step(&env, k, pub_oid, &l, &new, &new, "PUBLIC OPTIONS ADD").await;
    let new = ObjectDef::UserMapping(UserMappingDef { options: vec![], ..um(&l) });
    let l = step(&env, k, pub_oid, &l, &new, &new, "PUBLIC OPTIONS DROP").await;
    env.exec_tx(&build::drop(&l, false, &env.ctx(false)).unwrap()).await;
    let e = try_load(&env, k, pub_oid).await.unwrap_err();
    assert!(matches!(&e, Error::NotFound(m) if m == "user mapping"), "{e:?}");

    // `sslpassword` → salt okunur, değer yok.
    env.sql(&format!("CREATE USER MAPPING FOR {} SERVER pgt_s OPTIONS (sslpassword '{MARKER}')", env.role)).await;
    let l = load_ok(&env, k, um_oid(&env, "pgt_s", Some(&env.role)).await).await;
    assert_def_clean(&l, &ts, "sslpassword mapping");
    assert_eq!((um(&l).unsupported, um(&l).editable, um(&l).password_set), (vec!["gizli seçenek sslpassword".to_string()], false, false));
}

docker_test!(user_mapping_permissions_and_secrets, mapping_body, "um");

// ================================================================================================================
// SQLSTATE sabitleme (Task 7 ipuçları) ve gizli ifade hatası
// ================================================================================================================

async fn sqlstate_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "st").await;
    let f = fx(&env, &ts);
    let db = common::db_name_in(&ts, PFX, "st").await;
    env.sql(&format!("CREATE EXTENSION postgres_fdw; CREATE FOREIGN DATA WRAPPER {NV}")).await;

    // postgres_fdw server'ında `password` seçeneği geçersiz: HV00D (gizli ifade; hata yükü sabit, konum yok).
    let d = ForeignServerDef { password: PasswordChange::Set, ..server("pgt_pg", "postgres_fdw") };
    let out = f.apply(&env, &ts, &create_req(ObjectDef::ForeignServer(d)), Some(MARKER)).await;
    let ApplyOutcome::Failed { failed_index, committed, sqlstate: code, position, error, .. } = &out else { panic!("Failed bekleniyordu: {out:?}") };
    assert_eq!((code.as_deref(), *failed_index, *committed, *position), (Some("HV00D"), 1, 0, None), "{out:?}");
    assert_clean(&format!("{error:?}"), &ts, "hata yükü");
    assert!(error.detail.is_none(), "{error:?}");
    // Task 7: ileti sabit, PG ipucu silinip kural ipucu eklenir; sonuç JSON'unda (iletiler dahil) işaret yok.
    assert_eq!((error.message.as_str(), error.hint.as_deref()), (error_codes::SECRET_FAILURE_MESSAGE, Some(manager::FDW_OPTION_HINT)));
    assert_clean(&serde_json::to_string(&out).unwrap(), &ts, "sonuç JSON");
    let ApplyOutcome::Failed { messages, .. } = &out else { unreachable!() };
    assert_clean(&format!("{messages:?}"), &ts, "sunucu iletileri");
    let e = env.try_sql("CREATE SERVER pgt_pg2 FOREIGN DATA WRAPPER postgres_fdw OPTIONS (password 'p')").await.unwrap_err();
    assert_eq!(sqlstate(&e), "HV00D", "{e}");

    // Bağlı server varken FDW drop / bağlı mapping varken server drop: 2BP01.
    env.sql(&format!("CREATE SERVER pgt_s FOREIGN DATA WRAPPER {NV}; CREATE USER MAPPING FOR PUBLIC SERVER pgt_s")).await;
    let w = load_ok(&env, ObjectKind::ForeignDataWrapper, fdw_oid(&env, NV).await).await;
    let e = env.try_exec_tx(&build::drop(&w, false, &env.ctx(false)).unwrap()).await.unwrap_err();
    assert_eq!(sqlstate(&e), "2BP01", "{e}");
    let sv = load_ok(&env, ObjectKind::ForeignServer, server_oid(&env, "pgt_s").await).await;
    let e = env.try_exec_tx(&build::drop(&sv, false, &env.ctx(false)).unwrap()).await.unwrap_err();
    assert_eq!(sqlstate(&e), "2BP01", "{e}");
    // Yinelenen server: 42710.
    let e = env.try_exec_tx(&build::create(&ObjectDef::ForeignServer(server("pgt_s", NV)), &env.ctx(false)).unwrap()).await.unwrap_err();
    assert_eq!(sqlstate(&e), "42710", "{e}");

    // Süper kullanıcı olmayan rol: CREATE FOREIGN DATA WRAPPER ve USAGE'sız CREATE SERVER → 42501.
    let limited = admin_client(&ts, &db).await;
    limited.batch_execute(&format!("SET ROLE {}", env.role)).await.unwrap();
    let e = limited.batch_execute("CREATE FOREIGN DATA WRAPPER pgt_fdw_x").await.unwrap_err();
    assert_eq!(e.code().map(|c| c.code()), Some("42501"), "{}", db_message(&e));
    let e = limited.batch_execute(&format!("CREATE SERVER pgt_s_x FOREIGN DATA WRAPPER {NV}")).await.unwrap_err();
    assert_eq!(e.code().map(|c| c.code()), Some("42501"), "{}", db_message(&e));
    // Kendi rolü için mapping, server'da USAGE yok: 42501.
    let e = limited.batch_execute(&format!("CREATE USER MAPPING FOR {} SERVER pgt_s", env.role)).await.unwrap_err();
    assert_eq!(e.code().map(|c| c.code()), Some("42501"), "{}", db_message(&e));
}

docker_test!(fdw_sqlstates_are_pinned, sqlstate_body, "st");

// ================================================================================================================
// Açılır listeler ve load_in eşdeğerliği
// ================================================================================================================

async fn lookup_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "lk").await;
    env.sql(&format!("CREATE EXTENSION postgres_fdw; CREATE FOREIGN DATA WRAPPER {NV}; CREATE SERVER pgt_s FOREIGN DATA WRAPPER {NV}")).await;
    let item = |v: &str, d: &str| LookupItem { value: v.into(), detail: s(d) };
    let get = |req| lookup(&env.mgr, env.server, env.db_oid, req);
    let h = get(LookupRequest::FdwHandlers).await.unwrap();
    assert!(h.contains(&item("postgres_fdw_handler", "public")), "{h:?}");
    let v = get(LookupRequest::FdwValidators).await.unwrap();
    assert!(v.contains(&item("postgres_fdw_validator", "public")), "{v:?}");
    assert!(v.contains(&item("postgresql_fdw_validator", "pg_catalog")), "{v:?}");
    let sv = get(LookupRequest::ForeignServers).await.unwrap();
    assert_eq!(sv, [item("pgt_s", NV)]);
    // Veritabanı kapsamlı: veritabanısız istek reddedilir.
    let e = lookup(&env.mgr, env.server, None::<u32>, LookupRequest::ForeignServers).await.unwrap_err();
    assert!(matches!(e, Error::Invalid(_)), "{e:?}");

    // Olmayan nesneler.
    for (kind, what) in [
        (ObjectKind::ForeignDataWrapper, "foreign data wrapper"),
        (ObjectKind::ForeignServer, "foreign server"),
        (ObjectKind::UserMapping, "user mapping"),
    ] {
        let e = try_load(&env, kind, 1).await.unwrap_err();
        assert!(matches!(&e, Error::NotFound(m) if m == what), "{kind:?}: {e:?}");
    }
}

docker_test!(fdw_lookups, lookup_body, "lk");

// ================================================================================================================
// Yönetici entegrasyonu (Task 7): varsayılanlar, find_created, gizli değer uçtan uca
// ================================================================================================================

fn code_of(r: &pgt_core::Result<ApplyOutcome>) -> (String, String) {
    match r {
        Err(e) => {
            let p = ddl_payload(e);
            (p.code, p.message)
        }
        Ok(o) => panic!("kapı reddi bekleniyordu: {o:?}"),
    }
}

async fn manager_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "mg").await;
    let f = fx(&env, &ts);
    let ctx = |schema_oid, parent_oid| CreateContext { schema_oid, table_oid: None, parent_oid };

    // FDW: varsayılan → create → `created` doğru oid.
    let d = f.dm.defaults(env.server, env.db_oid, ObjectKind::ForeignDataWrapper, CreateContext::default(), None).await.unwrap();
    assert_eq!(d, ObjectDef::ForeignDataWrapper(fdw("")));
    let created = f.created(&env, &ts, &create_req(ObjectDef::ForeignDataWrapper(fdw(NV))), None, "fdw create").await;
    let w_oid = fdw_oid(&env, NV).await;
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::ForeignDataWrapper, oid: w_oid }));

    // Server varsayılanı: `fdw` adı bağlamdan; olmayan FDW → not_found.
    let d = f.dm.defaults(env.server, env.db_oid, ObjectKind::ForeignServer, ctx(None, Some(w_oid)), None).await.unwrap();
    assert_eq!(d, ObjectDef::ForeignServer(server("", NV)));
    let e = f.dm.defaults(env.server, env.db_oid, ObjectKind::ForeignServer, ctx(None, Some(1)), None).await.unwrap_err();
    assert!(matches!(&e, Error::NotFound(_)), "{e:?}");
    assert_eq!(ddl_payload(&e).code, "not_found");

    // Server create + gizli parola: Applied, `created` doğru oid, değer sunucuda.
    let d = ForeignServerDef { password: PasswordChange::Set, options: vec![opt("host", "h")], ..server("pgt_mg", NV) };
    let req = create_req(ObjectDef::ForeignServer(d.clone()));
    let created = f.created(&env, &ts, &req, Some(MARKER), "server create").await;
    let s_oid = server_oid(&env, "pgt_mg").await;
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::ForeignServer, oid: s_oid }));
    assert!(server_password_is(&env, s_oid, MARKER).await);
    // Değer verilmezse: `role_password_missing` kodu, SECRET_MISSING iletisi (hiçbir şey yazılmaz).
    let again = create_req(ObjectDef::ForeignServer(ForeignServerDef { name: "pgt_mg_x".into(), ..d.clone() }));
    let (code, message) = code_of(&f.try_apply(&env, &again, |_| {}).await);
    assert_eq!((code.as_str(), message.as_str()), ("role_password_missing", error_codes::SECRET_MISSING));
    // Gizli ifadesiz planda değer: PASSWORD_NOT_USED.
    let plain = create_req(ObjectDef::ForeignServer(server("pgt_mg_y", NV)));
    let r = f.try_apply(&env, &plain, |o| o.password = Some(to_secret(MARKER))).await;
    assert!(matches!(&r, Err(Error::Invalid(m)) if m == error_codes::PASSWORD_NOT_USED), "{r:?}");
    let r = env.admin.query("SELECT 1 FROM pg_foreign_server WHERE srvname IN ('pgt_mg_x', 'pgt_mg_y')", &[]).await.unwrap();
    assert!(r.is_empty(), "reddedilen planlar hiçbir şey yazmamalı");

    // Server yeniden adlandırma: kimlik değişti → `created` aynı oid (yeni adla).
    let l = load_ok(&env, ObjectKind::ForeignServer, s_oid).await;
    let req = alter_req(ObjectKind::ForeignServer, s_oid, &l, ObjectDef::ForeignServer(ForeignServerDef { name: "pgt_mg2".into(), ..srv(&l) }));
    let created = f.created(&env, &ts, &req, None, "server rename").await;
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::ForeignServer, oid: s_oid }));

    // User mapping varsayılanı: `server` adı bağlamdan; olmayan server → not_found.
    let d = f.dm.defaults(env.server, env.db_oid, ObjectKind::UserMapping, ctx(None, Some(s_oid)), None).await.unwrap();
    assert_eq!(d, ObjectDef::UserMapping(mapping("pgt_mg2", None)));
    let e = f.dm.defaults(env.server, env.db_oid, ObjectKind::UserMapping, ctx(None, Some(1)), None).await.unwrap_err();
    assert_eq!(ddl_payload(&e).code, "not_found", "{e:?}");
    // PUBLIC ve adlı rol (gizli parolayla): `created` = `umid`.
    for role in [None, Some(env.role.as_str())] {
        let m = UserMappingDef { options: vec![opt("user", "u")], password: PasswordChange::Set, ..mapping("pgt_mg2", role) };
        let created = f.created(&env, &ts, &create_req(ObjectDef::UserMapping(m)), Some(MARKER), "mapping create").await;
        let oid = um_oid(&env, "pgt_mg2", role).await;
        assert_eq!(created, Some(ObjectRef { kind: ObjectKind::UserMapping, oid }), "{role:?}");
        let l = load_ok(&env, ObjectKind::UserMapping, oid).await;
        assert_def_clean(&l, &ts, "yüklenen mapping");
        assert!(um(&l).password_set);
    }

    // Foreign table varsayılanı (şema bağlamı) → create → `created`; rename + SET SCHEMA → aynı oid.
    let public = env.schema_oid("public").await;
    let d = f.dm.defaults(env.server, env.db_oid, ObjectKind::ForeignTable, ctx(Some(public), None), None).await.unwrap();
    assert_eq!(d, ObjectDef::ForeignTable(ftable("public", "", "")));
    let t = ForeignTableDef { columns: vec![col("id", "integer")], ..ftable("public", "pgt_mg_ft", "pgt_mg2") };
    let created = f.created(&env, &ts, &create_req(ObjectDef::ForeignTable(t)), None, "ft create").await;
    let t_oid = env.class_oid("public", "pgt_mg_ft").await;
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::ForeignTable, oid: t_oid }));
    env.sql("CREATE SCHEMA mg2").await;
    let l = load_ok(&env, ObjectKind::ForeignTable, t_oid).await;
    let new = ObjectDef::ForeignTable(ForeignTableDef { schema: "mg2".into(), name: "pgt_mg_ft2".into(), ..ftd(&l) });
    let created = f.created(&env, &ts, &alter_req(ObjectKind::ForeignTable, t_oid, &l, new), None, "ft rename").await;
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::ForeignTable, oid: t_oid }));

    // FDW yeniden adlandırma → `created` aynı oid.
    let l = load_ok(&env, ObjectKind::ForeignDataWrapper, w_oid).await;
    let new = ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef { name: "pgt_fdw_nv_mg".into(), ..fdw_of(&l) });
    let created = f.created(&env, &ts, &alter_req(ObjectKind::ForeignDataWrapper, w_oid, &l, new), None, "fdw rename").await;
    assert_eq!(created, Some(ObjectRef { kind: ObjectKind::ForeignDataWrapper, oid: w_oid }));

    // Sunucu iletileri: event trigger ifade metnini (`current_query()`, gizli değer dahil) NOTICE olarak yankılar.
    // Gizli değer planında iletiler sabit metne iner; gizli olmayan planda olduğu gibi kalır.
    env.sql(
        "CREATE FUNCTION public.pgt_echo() RETURNS event_trigger LANGUAGE plpgsql AS \
         $$BEGIN RAISE NOTICE 'q: %', current_query(); END$$; \
         CREATE EVENT TRIGGER pgt_echo ON ddl_command_end EXECUTE PROCEDURE public.pgt_echo()",
    )
    .await;
    let l = load_ok(&env, ObjectKind::ForeignServer, s_oid).await;
    let req = alter_req(ObjectKind::ForeignServer, s_oid, &l, ObjectDef::ForeignServer(ForeignServerDef { password: PasswordChange::Set, ..srv(&l) }));
    let out = f.apply(&env, &ts, &req, Some(MARKER)).await;
    let ApplyOutcome::Applied { messages, .. } = &out else { panic!("uygulanmalıydı: {out:?}") };
    assert!(!messages.is_empty(), "event trigger iletisi toplanmalıydı");
    for m in messages {
        assert_eq!((m.message.as_str(), m.detail.as_deref(), m.hint.as_deref()), (error_codes::SECRET_MESSAGE_HIDDEN, None, None));
    }
    assert_clean(&serde_json::to_string(&out).unwrap(), &ts, "sonuç JSON (iletiler)");
    let l = load_ok(&env, ObjectKind::ForeignServer, s_oid).await;
    let req = alter_req(ObjectKind::ForeignServer, s_oid, &l, ObjectDef::ForeignServer(ForeignServerDef { comment: s("yorum"), ..srv(&l) }));
    let out = f.apply(&env, &ts, &req, None).await;
    let ApplyOutcome::Applied { messages, .. } = &out else { panic!("uygulanmalıydı: {out:?}") };
    assert!(messages.iter().any(|m| m.message.starts_with("q: ")), "gizli olmayan planda ileti korunur");
    env.sql("DROP EVENT TRIGGER pgt_echo").await;
}

docker_test!(manager_defaults_created_and_secret_end_to_end, manager_body, "mg");

fn fdw_of(l: &ObjectDef) -> ForeignDataWrapperDef {
    match l {
        ObjectDef::ForeignDataWrapper(x) => x.clone(),
        other => panic!("fdw bekleniyordu: {other:?}"),
    }
}

// ================================================================================================================
// Kapılar (Task 7): kilit, onay, üretim onayı, bayat tanım, salt okunur
// ================================================================================================================

async fn gates_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "gt").await;
    let f = fx(&env, &ts);
    env.sql(&format!(
        "CREATE EXTENSION postgres_fdw; CREATE FOREIGN DATA WRAPPER {NV};
         CREATE SERVER pgt_s FOREIGN DATA WRAPPER {NV}; CREATE SERVER pgt_s2 FOREIGN DATA WRAPPER {NV};
         CREATE USER MAPPING FOR PUBLIC SERVER pgt_s;
         CREATE FOREIGN TABLE public.ft (a int) SERVER pgt_s; CREATE VIEW public.ft_v AS SELECT a FROM public.ft"
    ))
    .await;
    let w_oid = fdw_oid(&env, NV).await;
    let s_oid = server_oid(&env, "pgt_s").await;
    let m_oid = um_oid(&env, "pgt_s", None).await;
    let t_oid = env.class_oid("public", "ft").await;
    let w = load_ok(&env, ObjectKind::ForeignDataWrapper, w_oid).await;
    let sv = load_ok(&env, ObjectKind::ForeignServer, s_oid).await;
    let m = load_ok(&env, ObjectKind::UserMapping, m_oid).await;
    let t = load_ok(&env, ObjectKind::ForeignTable, t_oid).await;
    let drop = |kind, oid, def: &ObjectDef, cascade| PlanRequest::Drop {
        object: ObjectRef { kind, oid },
        def: def.clone(),
        cascade,
        force: false,
        concurrently: false,
        keep_slot: false,
    };

    // Kilitli sunucu: dört tür `locked` (önizleme serbest).
    let locked = fx_with(&env, &ts, true, None);
    for def in [
        ObjectDef::ForeignDataWrapper(fdw("pgt_fdw_lk")),
        ObjectDef::ForeignServer(server("pgt_s_lk", NV)),
        ObjectDef::UserMapping(mapping("pgt_s2", None)),
        ObjectDef::ForeignTable(ftable("public", "ft_lk", "pgt_s")),
    ] {
        let kind = def.kind();
        let r = locked.try_apply(&env, &create_req(def), |o| (o.confirmed, o.confirmed_production) = (true, true)).await;
        assert_eq!(code_of(&r).0, "locked", "{kind:?}");
    }
    let r = env.admin.query("SELECT 1 FROM pg_foreign_server WHERE srvname = 'pgt_s_lk'", &[]).await.unwrap();
    assert!(r.is_empty());

    // Destructive: handler değişimi ve CASCADE'siz drop → `confirmation_required` (nesne kalır).
    let handler = alter_req(
        ObjectKind::ForeignDataWrapper,
        w_oid,
        &w,
        ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef { handler: pref("public", "postgres_fdw_handler"), ..fdw_of(&w) }),
    );
    let um_drop = drop(ObjectKind::UserMapping, m_oid, &m, false);
    for req in [&handler, &drop(ObjectKind::ForeignServer, s_oid, &sv, false), &um_drop, &drop(ObjectKind::ForeignTable, t_oid, &t, false)] {
        let view = f.dm.preview(env.server, env.db_oid, req).await.unwrap();
        assert_eq!(view.risk, Risk::Destructive, "{:?}", view.statements);
        assert_eq!(code_of(&f.try_apply(&env, req, |_| {}).await).0, "confirmation_required");
    }
    assert!(load_ok(&env, ObjectKind::ForeignDataWrapper, w_oid).await == w, "handler değişmemeli");

    // DataLoss (FDW/Server/Foreign Table CASCADE) üretimde: genel onay yetmez → `production_confirmation_required`.
    let prod = fx_with(&env, &ts, false, Some("Üretim"));
    let cascades = [
        drop(ObjectKind::ForeignDataWrapper, w_oid, &w, true),
        drop(ObjectKind::ForeignServer, s_oid, &sv, true),
        drop(ObjectKind::ForeignTable, t_oid, &t, true),
    ];
    for req in &cascades {
        assert_eq!(prod.dm.preview(env.server, env.db_oid, req).await.unwrap().risk, Risk::DataLoss);
        assert_eq!(code_of(&prod.try_apply(&env, req, |_| {}).await).0, "confirmation_required");
        assert_eq!(code_of(&prod.try_apply(&env, req, |o| o.confirmed = true).await).0, "production_confirmation_required");
    }
    assert!(try_load(&env, ObjectKind::ForeignTable, t_oid).await.is_ok(), "hiçbir şey silinmemeli");

    // Bayat `old`: başka oturumda seçenek değişti → `plan_changed` (dört tür).
    env.sql(&format!(
        "ALTER FOREIGN DATA WRAPPER {NV} OPTIONS (ADD x '1'); ALTER SERVER pgt_s OPTIONS (ADD x '1');
         ALTER USER MAPPING FOR PUBLIC SERVER pgt_s OPTIONS (ADD x '1'); ALTER FOREIGN TABLE public.ft OPTIONS (ADD x '1')"
    ))
    .await;
    let stale = [
        alter_req(ObjectKind::ForeignDataWrapper, w_oid, &w, ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef { comment: s("c"), ..fdw_of(&w) })),
        alter_req(ObjectKind::ForeignServer, s_oid, &sv, ObjectDef::ForeignServer(ForeignServerDef { comment: s("c"), ..srv(&sv) })),
        alter_req(ObjectKind::UserMapping, m_oid, &m, ObjectDef::UserMapping(UserMappingDef { options: vec![opt("user", "u")], ..um(&m) })),
        alter_req(ObjectKind::ForeignTable, t_oid, &t, ObjectDef::ForeignTable(ForeignTableDef { comment: s("c"), ..ftd(&t) })),
    ];
    for req in &stale {
        assert_eq!(code_of(&f.try_apply(&env, req, |o| o.confirmed = true).await).0, "plan_changed", "{req:?}");
    }

    // Eklentiye ait FDW (postgres_fdw): alter/drop salt okunur reddi (kodsuz `invalid`, sabit gerekçe).
    let pg_oid = fdw_oid(&env, "postgres_fdw").await;
    let pg = load_ok(&env, ObjectKind::ForeignDataWrapper, pg_oid).await;
    let reqs = [
        alter_req(ObjectKind::ForeignDataWrapper, pg_oid, &pg, ObjectDef::ForeignDataWrapper(ForeignDataWrapperDef { comment: s("x"), ..fdw_of(&pg) })),
        drop(ObjectKind::ForeignDataWrapper, pg_oid, &pg, true),
    ];
    for req in &reqs {
        let r = f.try_apply(&env, req, |o| (o.confirmed, o.confirmed_production) = (true, true)).await;
        assert_eq!(code_of(&r).0, "invalid");
        let want = format!("{}eklentiye ait", pgt_ddl::manager::READ_ONLY_PREFIX);
        assert!(matches!(&r, Err(Error::Invalid(m)) if *m == want), "{r:?}");
    }
    assert!(try_load(&env, ObjectKind::ForeignDataWrapper, pg_oid).await.is_ok());
}

docker_test!(fdw_family_gates, gates_body, "gt");

// ================================================================================================================
// Gizli anahtar sınaması SQL ↔ Rust (inceleme M1): sondaki boşluk/sekme/NBSP ve fazladan maskelenen ad
// ================================================================================================================

async fn secret_key_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "sk").await;
    // Doğrulayıcısız FDW her seçenek adını kabul eder; tırnaklı ad sondaki boşluğu korur.
    for (i, (name, reason)) in [
        ("password ", "gizli seçenek password "),
        ("PassWord\t", "gizli seçenek PassWord\t"),
        ("sslpassword\u{a0}", "gizli seçenek sslpassword\u{a0}"),
        // Rust kuralında gizli değil ama SQL üst kümesi NULL'lar: yükleyici yine gizli sayar (değer sızmaz).
        ("password!", "gizli seçenek password!"),
    ]
    .into_iter()
    .enumerate()
    {
        let w = format!("pgt_fdw_sk{i}");
        let q = quote_ident(name);
        env.sql(&format!(
            "CREATE FOREIGN DATA WRAPPER {w} OPTIONS ({q} '{MARKER}', keep 'k');
             CREATE SERVER pgt_sk{i} FOREIGN DATA WRAPPER {w} OPTIONS ({q} '{MARKER}');
             CREATE USER MAPPING FOR PUBLIC SERVER pgt_sk{i} OPTIONS ({q} '{MARKER}');
             CREATE FOREIGN TABLE public.ft_sk{i} (a int OPTIONS ({q} '{MARKER}')) SERVER pgt_sk{i} OPTIONS ({q} '{MARKER}')"
        ))
        .await;
        let defs = [
            load_ok(&env, ObjectKind::ForeignDataWrapper, fdw_oid(&env, &w).await).await,
            load_ok(&env, ObjectKind::ForeignServer, server_oid(&env, &format!("pgt_sk{i}")).await).await,
            load_ok(&env, ObjectKind::UserMapping, um_oid(&env, &format!("pgt_sk{i}"), None).await).await,
            load_ok(&env, ObjectKind::ForeignTable, env.class_oid("public", &format!("ft_sk{i}")).await).await,
        ];
        for l in &defs {
            assert_def_clean(l, &ts, "gizli anahtar sınaması");
            let (editable, unsupported) = match l {
                ObjectDef::ForeignDataWrapper(x) => (x.editable, x.unsupported.clone()),
                ObjectDef::ForeignServer(x) => (x.editable, x.unsupported.clone()),
                ObjectDef::UserMapping(x) => (x.editable, x.unsupported.clone()),
                ObjectDef::ForeignTable(x) => (x.editable, x.unsupported.clone()),
                other => panic!("beklenmeyen tür: {other:?}"),
            };
            assert!(!editable, "{i}: salt okunur olmalı");
            assert_eq!(unsupported, [reason], "{i}");
        }
        // Gizli olmayan seçenek değeriyle kalır.
        assert_eq!(fdw_of(&defs[0]).options, [GenericOption { name: "keep".into(), value: "k".into(), original: s("keep") }]);
    }
}

docker_test!(secret_key_test_matches_rust_rule, secret_key_body, "sk");

/// Yükleyici SQL'leri (sabitler `load.rs`'de özel; aynı dosyalar). Kolon SQL'i PG 12'den önce ayrı sürümdür.
const LOAD_FDW_SQL: &str = include_str!("../src/sql/load_fdw.sql");
const LOAD_SERVER_SQL: &str = include_str!("../src/sql/load_foreign_server.sql");
const LOAD_USER_MAPPING_SQL: &str = include_str!("../src/sql/load_user_mapping.sql");
const LOAD_FOREIGN_TABLE_SQL: &str = include_str!("../src/sql/load_foreign_table.sql");
const LOAD_FOREIGN_COLUMNS_SQL: &str = include_str!("../src/sql/load_foreign_table_columns.sql");
const LOAD_FOREIGN_COLUMNS_PG10_SQL: &str = include_str!("../src/sql/load_foreign_table_columns.pg10.sql");

/// Yükleyici SQL'ini doğrudan çalıştırır; `option_names` / `option_values` dizilerini (ilk satır) döndürür. Değerler
/// yalnız NULL sınaması için okunur, hiçbir yere yazılmaz.
async fn loader_options(env: &Env, sql: &str, oid: u32) -> Vec<(String, Option<String>)> {
    let row = env.admin.query_one(sql, &[&oid]).await.unwrap();
    let names: Vec<String> = row.get("option_names");
    let values: Vec<Option<String>> = row.get("option_values");
    assert_eq!(names.len(), values.len());
    names.into_iter().zip(values).collect()
}

/// İnceleme M1'i ayırt eder: SQL'in kendisi sondaki boşluk/sekme/NBSP'li ve `password!` adlarının değerini NULL'a
/// çevirmeli (ham değer istemciye hiç gelmemeli). Rust tarafı (`is_secret_key`, trim) değeri sonradan atsa da eski
/// SQL yükleyici düzeyindeki `secret_key_body` sınamasını geçerdi; bu sınama geçmez.
async fn secret_key_sql_body(ts: TestServer) {
    let env = setup_in(&ts, PFX, "sq").await;
    let cols_sql = if env.version >= 120000 { LOAD_FOREIGN_COLUMNS_SQL } else { LOAD_FOREIGN_COLUMNS_PG10_SQL };
    for (i, name) in ["password ", "PassWord\t", "sslpassword\u{a0}", "password!"].into_iter().enumerate() {
        let w = format!("pgt_fdw_sq{i}");
        let q = quote_ident(name);
        env.sql(&format!(
            "CREATE FOREIGN DATA WRAPPER {w} OPTIONS ({q} '{MARKER}', keep 'k');
             CREATE SERVER pgt_sq{i} FOREIGN DATA WRAPPER {w} OPTIONS ({q} '{MARKER}');
             CREATE USER MAPPING FOR PUBLIC SERVER pgt_sq{i} OPTIONS ({q} '{MARKER}');
             CREATE FOREIGN TABLE public.ft_sq{i} (a int OPTIONS ({q} '{MARKER}')) SERVER pgt_sq{i} OPTIONS ({q} '{MARKER}')"
        ))
        .await;
        let t_oid = env.class_oid("public", &format!("ft_sq{i}")).await;
        let cases = [
            ("fdw", LOAD_FDW_SQL, fdw_oid(&env, &w).await),
            ("server", LOAD_SERVER_SQL, server_oid(&env, &format!("pgt_sq{i}")).await),
            ("user mapping", LOAD_USER_MAPPING_SQL, um_oid(&env, &format!("pgt_sq{i}"), None).await),
            ("foreign table", LOAD_FOREIGN_TABLE_SQL, t_oid),
            ("foreign kolon", cols_sql, t_oid),
        ];
        for (label, sql, oid) in cases {
            let opts = loader_options(&env, sql, oid).await;
            let secret: Vec<_> = opts.iter().filter(|(n, _)| n == name).collect();
            assert_eq!(secret.len(), 1, "{i} {label}: gizli ad yüklenmeli");
            assert!(secret[0].1.is_none(), "{i} {label}: gizli değer SQL'de NULL olmalı");
            assert!(opts.iter().all(|(_, v)| v.as_deref() != Some(MARKER)), "{i} {label}");
            if label == "fdw" {
                assert!(opts.contains(&("keep".to_string(), Some("k".to_string()))), "{i}: gizli olmayan değer kalmalı");
            }
        }
    }
}

docker_test!(secret_key_sql_nulls_value, secret_key_sql_body, "sq");
