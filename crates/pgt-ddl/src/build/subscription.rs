//! Subscription üreticisi (veritabanı kapsamlı; Plan 39b Karar 2–3, 10–15, 17): CREATE (gizli ifadenin kendisi),
//! ALTER (rename, gizli CONNECTION, DISABLE/ENABLE, SET PUBLICATION, SET (…), REFRESH PUBLICATION, yorum, sahip),
//! DROP (slotlu / slotsuz / "Slotu bırakarak sil").
//!
//! - **Gizli bağlantı dizgesi:** değer modele hiç girmez; yalnız niyet (`connection: PasswordChange`). Create ifadesinin
//!   kendisi tek gizli ifadedir (`CREATE SUBSCRIPTION <q> CONNECTION '********' PUBLICATION …`); alter'da `set` →
//!   `ALTER SUBSCRIPTION <yeni ad> CONNECTION '********'` (RENAME'den sonra). Önizleme spec §4.2 gereği **tırnaklı**
//!   yer tutucu gösterir (`SecretSql::embed_literal`). Metinler `create_sql`/`connection_sql` ile kurulur ve
//!   `build::secret_forms` aynı işlevleri çağırır (birebir eşleşme). `connection_masked`/`password_set` okunmaz.
//! - **Sürüm kapıları (Karar 11):** `WITH`/`SET` yalnız sürüm varsayılanından farklı (create) ya da değişen (alter)
//!   parametreleri yazar; desteklemeyen sürümde alanın yolunda `version_err`. PG 18 `streaming` varsayılanı `parallel`.
//! - **Transaction dışı (Karar 14 + düzeltme turu 1):** `connect && create_slot` CREATE, `REFRESH PUBLICATION`, slotlu
//!   DROP ve PG 17 `SET (failover = …)`. PG 17 `AlterSubscription` failover değişiminde `PreventInTransactionBlock`
//!   çağırır, slotsuz ve etkin aboneliği reddeder ve slotu ifade başındaki adla değiştirir: bu yüzden failover ayrı
//!   ifadedir, slot `SET`'inden sonra ve ENABLE'dan önce gelir.
//! - **Alter sırası (Karar 13):** RENAME → CONNECTION → DISABLE → SET PUBLICATION → SET (…) → ENABLE → REFRESH →
//!   COMMENT → OWNER TO. Slot/failover değişimi devre dışı abonelik ister.
//! - **Denetçi kararı (Plan 39b Task 5):** var olan slottan ayrılan `SET (slot_name = …)` (başka ada ya da `NONE`)
//!   **Destructive**'tir (+ `SLOT_CHANGE_NOTE`): eski slot yayıncıda kalır ve WAL biriktirir. Slotsuz abonelikte slot
//!   atamak (`NONE → 'x'`) Safe'tir (bırakılan slot yoktur).
//! - **Salt okunur** (`editable = false`): değişiklikli alter ve drop `object` hatası.

use super::fdw::{comment_stmt, norm_comment};
use super::routine::READ_ONLY_MSG;
use super::table::version_err;
use super::{
    BuildCtx, MAX_IDENT_BYTES, SECRET_NOTE, SECRET_PLAINTEXT_WARNING, check_ident, check_old_ident, check_text, err, stmt,
    stmt_nt,
};
use crate::model::{FieldError, PasswordChange, SubOrigin, SubStreaming, SubSyncCommit, SubscriptionDef};
use crate::plan::{Plan, Risk, Statement};
use crate::quote::{quote_ident, quote_literal};
use crate::secret::SecretSql;

/// `connect && create_slot` create planının uyarısı (Karar 12, 14).
pub(crate) const SAME_CLUSTER_SLOT_WARNING: &str =
    "Yayıncı aynı PostgreSQL kümesindeyse slot oluşturma askıda kalır; slotu yayıncıda önceden oluşturup 'Slot oluştur'u kapatın.";
/// Yayın kümesi değişip REFRESH istenmediğinde (etkin abonelik) plan uyarısı (Karar 13).
pub(crate) const SUBSCRIPTION_REFRESH_WARNING: &str =
    "Yeni yayınların tabloları REFRESH PUBLICATION ile eşitlenene dek çoğaltılmaz.";
/// "Slotu bırakarak sil": DROP ifadesinin notu ve plan uyarısı (Karar 17).
pub(crate) const KEEP_SLOT_NOTE: &str = "Uzak slot silinmez; yayıncıda pg_drop_replication_slot ile elle silin. \
                                         Tamamlanmamış tablo eşitleme slotları (pg_<oid>_sync_…) da yayıncıda kalabilir.";
/// Var olan slottan ayrılan `SET (slot_name = …)` (denetçi kararı; Destructive).
pub(crate) const SLOT_CHANGE_NOTE: &str =
    "Eski replikasyon slotu yayıncıda kalır ve WAL biriktirir; gerekmiyorsa pg_drop_replication_slot ile elle silin.";
pub const DISABLE_NOTE: &str = "Çoğaltma durur.";
pub const SET_PUBLICATION_NOTE: &str = "Yayın listesi değişir; çıkarılan yayınların tabloları artık çoğaltılmaz.";
pub const REFRESH_NOTE: &str =
    "Yeni tablolar eşitlenir (copy_data açıksa veri kopyalanır); yayından çıkan tabloların çoğaltması durur.";
pub const DROP_SLOT_NOTE: &str =
    "Yayıncıdaki replikasyon slotu da silinir; yayıncıya bağlanılamazsa silme başarısız olur.";
pub const DROP_NO_SLOT_NOTE: &str = "Abonelik silinir; slot yoktur.";
pub const CONNECTION_REQUIRED_MSG: &str = "Yeni abonelik için bağlantı dizgesi gerekir.";
pub const CONNECTION_CLEAR_MSG: &str = "Bağlantı dizgesi kaldırılamaz.";
pub const NO_PUBLICATIONS_MSG: &str = "En az bir yayın gerekir.";
pub const DUPLICATE_PUBLICATION_MSG: &str = "Yayın listede yineleniyor.";
pub const NO_CONNECT_MSG: &str = "Bağlanmadan oluşturmada bu seçenek kapalı olmalı.";
pub const NO_SLOT_NAME_MSG: &str = "Slot yok seçiliyken slot adı verilemez.";
pub const NO_SLOT_STATE_MSG: &str = "Slotsuz abonelik devre dışı ve slot oluşturmadan kurulmalı.";
pub const SLOT_NAME_MSG: &str = "Slot adı yalnız küçük harf, rakam ve _ içerebilir (en çok 63 bayt).";
pub const SLOT_NAME_REQUIRED_MSG: &str =
    "Slot adı yalnız oluşturmada boş bırakılabilir; slotsuz abonelik için 'Slot yok'u seçin.";
pub const REFRESH_CREATE_MSG: &str = "Yalnız düzenlemede kullanılır.";
pub const REFRESH_DISABLED_MSG: &str = "REFRESH PUBLICATION etkin abonelik ister.";
pub const TWO_PHASE_MSG: &str = "two_phase yalnız oluşturmada ayarlanır.";
pub const FAILOVER_NO_SLOT_MSG: &str = "Slotsuz abonelikte failover ayarlanamaz.";
pub const REFRESH_TWO_PHASE_MSG: &str =
    "two_phase açıkken copy_data ile yenileme yapılamaz; veri kopyalamayı kapatın.";
pub const DISABLE_FIRST_MSG: &str = "Bu değişiklik için aboneliği devre dışı bırakın.";

const PG14: u32 = 140000;
const PG15: u32 = 150000;
const PG16: u32 = 160000;
const PG17: u32 = 170000;
const PG18: u32 = 180000;

/// `WITH`/`SET` parametreleri (Karar 11 tablo sırası; slot ve create-only bağlantı seçenekleri ayrı).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Param {
    SyncCommit,
    Binary,
    Streaming,
    TwoPhase,
    DisableOnError,
    Origin,
    PasswordRequired,
    RunAsOwner,
    Failover,
}

const PARAMS: [Param; 9] = [
    Param::SyncCommit,
    Param::Binary,
    Param::Streaming,
    Param::TwoPhase,
    Param::DisableOnError,
    Param::Origin,
    Param::PasswordRequired,
    Param::RunAsOwner,
    Param::Failover,
];

/// Sürümün `streaming` varsayılanı: PG 18 `parallel`, altı `off`.
fn streaming_default(version_num: u32) -> SubStreaming {
    if version_num >= PG18 { SubStreaming::Parallel } else { SubStreaming::Off }
}

fn sync_sql(s: SubSyncCommit) -> &'static str {
    match s {
        SubSyncCommit::Off => "off",
        SubSyncCommit::Local => "local",
        SubSyncCommit::RemoteWrite => "remote_write",
        SubSyncCommit::RemoteApply => "remote_apply",
        SubSyncCommit::On => "on",
    }
}

impl Param {
    /// Arayüz yolu (alan hatası).
    fn path(self) -> &'static str {
        match self {
            Param::SyncCommit => "synchronousCommit",
            Param::Binary => "binary",
            Param::Streaming => "streaming",
            Param::TwoPhase => "twoPhase",
            Param::DisableOnError => "disableOnError",
            Param::Origin => "origin",
            Param::PasswordRequired => "passwordRequired",
            Param::RunAsOwner => "runAsOwner",
            Param::Failover => "failover",
        }
    }

    /// Açık değerli öğe (`WITH`/`SET` içinde).
    fn sql(self, d: &SubscriptionDef) -> String {
        match self {
            Param::SyncCommit => format!("synchronous_commit = {}", quote_literal(sync_sql(d.synchronous_commit))),
            Param::Binary => format!("binary = {}", d.binary),
            Param::Streaming => {
                let v = match d.streaming {
                    SubStreaming::Off => "false",
                    SubStreaming::On => "true",
                    SubStreaming::Parallel => "parallel",
                };
                format!("streaming = {v}")
            }
            Param::TwoPhase => format!("two_phase = {}", d.two_phase),
            Param::DisableOnError => format!("disable_on_error = {}", d.disable_on_error),
            Param::Origin => {
                let v = match d.origin {
                    SubOrigin::Any => "any",
                    SubOrigin::LocalOnly => "none",
                };
                format!("origin = {}", quote_literal(v))
            }
            Param::PasswordRequired => format!("password_required = {}", d.password_required),
            Param::RunAsOwner => format!("run_as_owner = {}", d.run_as_owner),
            Param::Failover => format!("failover = {}", d.failover),
        }
    }

    /// İki tanımda aynı değer mi.
    fn same(self, a: &SubscriptionDef, b: &SubscriptionDef) -> bool {
        match self {
            Param::SyncCommit => a.synchronous_commit == b.synchronous_commit,
            Param::Binary => a.binary == b.binary,
            Param::Streaming => a.streaming == b.streaming,
            Param::TwoPhase => a.two_phase == b.two_phase,
            Param::DisableOnError => a.disable_on_error == b.disable_on_error,
            Param::Origin => a.origin == b.origin,
            Param::PasswordRequired => a.password_required == b.password_required,
            Param::RunAsOwner => a.run_as_owner == b.run_as_owner,
            Param::Failover => a.failover == b.failover,
        }
    }

    /// Sürüm varsayılanı mı (create bunları yazmaz).
    fn is_default(self, d: &SubscriptionDef, version_num: u32) -> bool {
        match self {
            Param::SyncCommit => d.synchronous_commit == SubSyncCommit::Off,
            Param::Binary => !d.binary,
            Param::Streaming => d.streaming == streaming_default(version_num),
            Param::TwoPhase => !d.two_phase,
            Param::DisableOnError => !d.disable_on_error,
            Param::Origin => d.origin == SubOrigin::Any,
            Param::PasswordRequired => d.password_required,
            Param::RunAsOwner => !d.run_as_owner,
            Param::Failover => !d.failover,
        }
    }

    /// Yazılan değerin en düşük sürümü ve iletideki özellik adı (`None` = PG 10'dan beri).
    fn min_version(self, d: &SubscriptionDef) -> Option<(u32, &'static str)> {
        match self {
            Param::SyncCommit => None,
            Param::Binary => Some((PG14, "binary")),
            Param::Streaming if d.streaming == SubStreaming::Parallel => Some((PG16, "streaming = parallel")),
            Param::Streaming => Some((PG14, "streaming")),
            Param::TwoPhase => Some((PG15, "two_phase")),
            Param::DisableOnError => Some((PG15, "disable_on_error")),
            Param::Origin => Some((PG16, "origin")),
            Param::PasswordRequired => Some((PG16, "password_required")),
            Param::RunAsOwner => Some((PG16, "run_as_owner")),
            Param::Failover => Some((PG17, "failover")),
        }
    }
}

/// Yazılan parametrelerin sürüm kapıları (alan hatası).
fn check_versions(version_num: u32, d: &SubscriptionDef, written: &[Param], e: &mut Vec<FieldError>) {
    for &p in written {
        if let Some((min, what)) = p.min_version(d)
            && version_num < min
        {
            e.push(version_err(p.path(), what, min / 10000));
        }
    }
}

/// PG replikasyon slot adı kuralı: boş değil, yalnız `[a-z0-9_]`, en çok 63 bayt.
fn slot_name_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_IDENT_BYTES && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Slot durumu: `NONE` (`no_slot`) ya da ad (`None` = create'te abonelik adı).
fn slot_state(d: &SubscriptionDef) -> (bool, Option<&str>) {
    if d.no_slot { (true, None) } else { (false, d.slot_name.as_deref()) }
}

fn slot_sql(d: &SubscriptionDef) -> Option<String> {
    if d.no_slot {
        Some("slot_name = NONE".to_string())
    } else {
        d.slot_name.as_deref().map(|s| format!("slot_name = {}", quote_literal(s)))
    }
}

/// Yayın kümesi (sıra bağımsız).
fn publication_set(d: &SubscriptionDef) -> Vec<&str> {
    let mut v: Vec<&str> = d.publications.iter().map(String::as_str).collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn publication_list(d: &SubscriptionDef) -> String {
    d.publications.iter().map(|p| quote_ident(p)).collect::<Vec<_>>().join(", ")
}

/// Create `WITH (…)` öğeleri (Karar 11 tablosu): yalnız sürüm varsayılanından farklı değerler; `enabled`,
/// `create_slot`, `copy_data` yalnız `connect = true` iken (aksi PG zaten kapatır).
fn with_items(d: &SubscriptionDef, version_num: u32) -> Vec<String> {
    let mut w = vec![];
    if d.connect {
        for (on, item) in [(d.enabled, "enabled = false"), (d.create_slot, "create_slot = false"), (d.copy_data, "copy_data = false")] {
            if !on {
                w.push(item.to_string());
            }
        }
    } else {
        w.push("connect = false".to_string());
    }
    w.extend(slot_sql(d));
    w.extend(PARAMS.iter().filter(|p| !p.is_default(d, version_num)).map(|p| p.sql(d)));
    w
}

/// Alter `SET (…)` öğeleri: yalnız değişenler (slot önce, sonra tablo sırası); `two_phase` alter'da yazılmaz,
/// `failover` ayrı ve transaction dışı ifadedir (PG 17 `PreventInTransactionBlock`).
fn set_items(old: &SubscriptionDef, new: &SubscriptionDef) -> Vec<String> {
    let mut w = vec![];
    if slot_state(old) != slot_state(new) {
        w.extend(slot_sql(new));
    }
    let separate = [Param::TwoPhase, Param::Failover];
    w.extend(PARAMS.iter().filter(|p| !separate.contains(p) && !p.same(old, new)).map(|p| p.sql(new)));
    w
}

/// Gizli create metni: `create` ve `secret_forms` AYNI işlevi çağırır (birebir eşleşme). `WITH` listesi sürüme
/// bağlıdır (PG 18 `streaming` varsayılanı), bu yüzden `ctx` planı üreten bağlamla aynı olmalıdır.
pub(crate) fn create_sql(d: &SubscriptionDef, ctx: &BuildCtx, v: SecretSql<'_>) -> String {
    let head = format!("CREATE SUBSCRIPTION {} CONNECTION ", quote_ident(&d.name));
    let mut tail = format!(" PUBLICATION {}", publication_list(d));
    let with = with_items(d, ctx.version_num);
    if !with.is_empty() {
        tail.push_str(&format!(" WITH ({})", with.join(", ")));
    }
    v.embed_literal(&head, &tail)
}

/// Gizli bağlantı değişimi: `ALTER SUBSCRIPTION <q> CONNECTION '…'` (`name` isteğin yeni tanımındaki ad).
pub(crate) fn connection_sql(name: &str, v: SecretSql<'_>) -> String {
    v.embed_literal(&format!("ALTER SUBSCRIPTION {} CONNECTION ", quote_ident(name)), "")
}

/// Gizli ifade: Safe, not `SECRET_NOTE`, `redacted`.
fn secret_stmt(sql: String, transactional: bool) -> Statement {
    Statement { sql, risk: Risk::Safe, transactional, note: Some(SECRET_NOTE.into()), redacted: true }
}

/// Yayın listesi (yazıldığında): boş değil, adlar katı, yinelenen yok.
fn check_publications(d: &SubscriptionDef, e: &mut Vec<FieldError>) {
    if d.publications.is_empty() {
        e.push(err("publications", NO_PUBLICATIONS_MSG));
    }
    for (i, p) in d.publications.iter().enumerate() {
        let path = format!("publications[{i}]");
        let before = e.len();
        check_ident(&path, p, e);
        if e.len() == before && d.publications[..i].contains(p) {
            e.push(err(&path, DUPLICATE_PUBLICATION_MSG));
        }
    }
}

/// Oluşturma doğrulaması (Karar 12; tüm alanlar katı).
pub fn validate(ctx: &BuildCtx, d: &SubscriptionDef) -> Vec<FieldError> {
    let v = ctx.version_num;
    let mut e = vec![];
    check_ident("name", &d.name, &mut e);
    if let Some(o) = &d.owner {
        check_ident("owner", o, &mut e);
    }
    if let Some(c) = &d.comment {
        check_text("comment", c, &mut e);
    }
    match d.connection {
        PasswordChange::Set => {}
        PasswordChange::Keep => e.push(err("connection", CONNECTION_REQUIRED_MSG)),
        PasswordChange::Clear => e.push(err("connection", CONNECTION_CLEAR_MSG)),
    }
    check_publications(d, &mut e);
    if d.connect {
        // PG kuralı: slotsuz abonelik devre dışı ve slot oluşturmadan kurulur (`connect = false` zaten kapatır).
        if d.no_slot {
            if d.enabled {
                e.push(err("enabled", NO_SLOT_STATE_MSG));
            }
            if d.create_slot {
                e.push(err("createSlot", NO_SLOT_STATE_MSG));
            }
        }
    } else {
        for (on, path) in [(d.enabled, "enabled"), (d.create_slot, "createSlot"), (d.copy_data, "copyData")] {
            if on {
                e.push(err(path, NO_CONNECT_MSG));
            }
        }
    }
    match (&d.slot_name, d.no_slot) {
        (Some(_), true) => e.push(err("slotName", NO_SLOT_NAME_MSG)),
        (Some(s), false) if !slot_name_ok(s) => e.push(err("slotName", SLOT_NAME_MSG)),
        _ => {}
    }
    let written: Vec<Param> = PARAMS.iter().copied().filter(|p| !p.is_default(d, v)).collect();
    check_versions(v, d, &written, &mut e);
    if d.refresh_publication.is_some() {
        e.push(err("refreshPublication", REFRESH_CREATE_MSG));
    }
    e
}

/// Sıra: gizli CREATE SUBSCRIPTION (`connect && create_slot` → transaction dışı + `SAME_CLUSTER_SLOT_WARNING`),
/// COMMENT (doluysa), OWNER TO (en sonda). Plan uyarısı `SECRET_PLAINTEXT_WARNING`.
pub fn create(ctx: &BuildCtx, d: &SubscriptionDef) -> Result<Plan, Vec<FieldError>> {
    let errs = validate(ctx, d);
    if !errs.is_empty() {
        return Err(errs);
    }
    let q = quote_ident(&d.name);
    let creates_slot = d.connect && d.create_slot;
    let mut statements = vec![secret_stmt(create_sql(d, ctx, SecretSql::Redacted), !creates_slot)];
    if let Some(c) = norm_comment(&d.comment) {
        statements.push(comment_stmt("SUBSCRIPTION", &q, Some(c)));
    }
    if let Some(o) = &d.owner {
        statements.push(stmt(format!("ALTER SUBSCRIPTION {q} OWNER TO {}", quote_ident(o)), Risk::Safe, None));
    }
    let mut warnings = vec![SECRET_PLAINTEXT_WARNING.to_string()];
    if creates_slot {
        warnings.push(SAME_CLUSTER_SLOT_WARNING.into());
    }
    Ok(Plan { statements, warnings })
}

/// Alter (Karar 13): eski taraf yalnız ad (gevşek); yeni taraf yalnız yazılan alanlar (katı). `create_slot`,
/// `copy_data`, `connect`, `connection_masked`, `password_set` yok sayılır. Salt okunur eski tanımda her değişiklik
/// `object` hatasıdır (değişiklik yoksa boş plan).
pub fn alter(ctx: &BuildCtx, old: &SubscriptionDef, new: &SubscriptionDef) -> Result<Plan, Vec<FieldError>> {
    let v = ctx.version_num;
    let name_changed = old.name != new.name;
    let connection_changed = new.connection != PasswordChange::Keep;
    let disable = old.enabled && !new.enabled;
    let enable = !old.enabled && new.enabled;
    let pubs_changed = publication_set(old) != publication_set(new);
    // Yinelenen yayın küme farkında görünmez; yine de yeni tanımın bir değişikliğidir (aşağıda reddedilir).
    let pubs_differ = pubs_changed || old.publications.len() != new.publications.len();
    let slot_changed = slot_state(old) != slot_state(new);
    let params: Vec<Param> = PARAMS.iter().copied().filter(|p| !p.same(old, new)).collect();
    let comment_changed = norm_comment(&old.comment) != norm_comment(&new.comment);
    let owner_changed = new.owner.is_some() && new.owner != old.owner;
    let refresh = new.refresh_publication;
    let changed = name_changed
        || connection_changed
        || disable
        || enable
        || pubs_differ
        || slot_changed
        || !params.is_empty()
        || comment_changed
        || owner_changed
        || refresh.is_some();
    // Salt okunur kapısı eski taraf denetiminden önce: salt okunur nesne `old.*` değil `object` hatası alır.
    if !old.editable && changed {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    let mut e = vec![];
    check_old_ident("old.name", &old.name, &mut e);
    if !e.is_empty() {
        return Err(e);
    }

    if name_changed {
        check_ident("name", &new.name, &mut e);
    }
    if new.connection == PasswordChange::Clear {
        e.push(err("connection", CONNECTION_CLEAR_MSG));
    }
    if pubs_differ {
        check_publications(new, &mut e);
    }
    // Slot durumu: slotsuz abonelik devre dışı ve adsız; slotlu abonelikte ad zorunlu (create dışında).
    if new.no_slot {
        if new.slot_name.is_some() {
            e.push(err("slotName", NO_SLOT_NAME_MSG));
        }
        if new.enabled {
            e.push(err("enabled", NO_SLOT_STATE_MSG));
        }
    } else {
        match &new.slot_name {
            None => e.push(err("slotName", SLOT_NAME_REQUIRED_MSG)),
            Some(s) if slot_changed && !slot_name_ok(s) => e.push(err("slotName", SLOT_NAME_MSG)),
            Some(_) => {}
        }
    }
    // `SET (slot_name / failover)` anında abonelik devre dışı olmalı: DISABLE önce, ENABLE sonra gelir.
    let stays_enabled = old.enabled && new.enabled;
    if slot_changed && stays_enabled {
        let path = if old.no_slot != new.no_slot { "noSlot" } else { "slotName" };
        e.push(err(path, DISABLE_FIRST_MSG));
    }
    // PG 17: failover slot ister ve ifade anında abonelik devre dışı olmalı (DISABLE önce, ENABLE sonra gelir).
    if params.contains(&Param::Failover) {
        if new.no_slot {
            e.push(err("failover", FAILOVER_NO_SLOT_MSG));
        } else if stays_enabled {
            e.push(err("failover", DISABLE_FIRST_MSG));
        }
    }
    if params.contains(&Param::TwoPhase) {
        e.push(err("twoPhase", TWO_PHASE_MSG));
    }
    let written: Vec<Param> = params.iter().copied().filter(|&p| p != Param::TwoPhase).collect();
    check_versions(v, new, &written, &mut e);
    if refresh.is_some() && !new.enabled {
        e.push(err("refreshPublication", REFRESH_DISABLED_MSG));
    } else if refresh.is_some_and(|r| r.copy_data) && new.two_phase && v >= PG15 {
        // PG 15+: two_phase açık abonelikte `REFRESH PUBLICATION` yalnız `copy_data = false` ile çalışır.
        e.push(err("refreshPublication", REFRESH_TWO_PHASE_MSG));
    }
    if comment_changed && let Some(c) = &new.comment {
        check_text("comment", c, &mut e);
    }
    if owner_changed && let Some(o) = &new.owner {
        check_ident("owner", o, &mut e);
    }
    if !e.is_empty() {
        return Err(e);
    }

    let q = quote_ident(&new.name);
    let alter = |rest: &str| format!("ALTER SUBSCRIPTION {q} {rest}");
    let mut statements = vec![];
    if name_changed {
        statements.push(stmt(format!("ALTER SUBSCRIPTION {} RENAME TO {q}", quote_ident(&old.name)), Risk::Safe, None));
    }
    // Karar 13: CONNECTION, `SET (password_required = false)`'tan ÖNCE çalışır (sıra bilinçli; değiştirilmez). PG 16+
    // parolasız yeni bağlantı dizgesini `password_required = true` iken reddeder: süper kullanıcı olmayan sahip için
    // ikisi birlikte istenirse önce ayrı bir alter ile `password_required` kapatılmalıdır.
    if connection_changed {
        statements.push(secret_stmt(connection_sql(&new.name, SecretSql::Redacted), true));
    }
    if disable {
        statements.push(stmt(alter("DISABLE"), Risk::Destructive, Some(DISABLE_NOTE)));
    }
    if pubs_changed {
        // Task 6 Docker bulgusu: yayımlanan PG 10 `SKIP REFRESH` sözdizimini tanımaz (42601; beta sözdizimi);
        // `WITH (refresh = false)` PG 10–18'de kabul edilir ve transaction içinde çalışır.
        let sql = alter(&format!("SET PUBLICATION {} WITH (refresh = false)", publication_list(new)));
        statements.push(stmt(sql, Risk::Destructive, Some(SET_PUBLICATION_NOTE)));
    }
    let set = set_items(old, new);
    if !set.is_empty() {
        // Denetçi kararı: var olan slottan ayrılmak Destructive (eski slot yayıncıda kalır).
        let orphans_slot = slot_changed && !old.no_slot;
        let (risk, note) = if orphans_slot { (Risk::Destructive, Some(SLOT_CHANGE_NOTE)) } else { (Risk::Safe, None) };
        statements.push(stmt(alter(&format!("SET ({})", set.join(", "))), risk, note));
    }
    // PG 17 failover: ayrı, transaction dışı; slot SET'inden sonra (yeni slot adıyla), ENABLE'dan önce. Risk Safe
    // (Karar 15: SET (…)).
    if params.contains(&Param::Failover) {
        statements.push(stmt_nt(alter(&format!("SET ({})", Param::Failover.sql(new))), Risk::Safe, None));
    }
    if enable {
        statements.push(stmt(alter("ENABLE"), Risk::Safe, None));
    }
    // REFRESH, COMMENT/OWNER'dan önce: sahiplik başka role geçince eski sahibin REFRESH'i yetki hatası verirdi.
    if let Some(r) = refresh {
        let with = if r.copy_data { "" } else { " WITH (copy_data = false)" };
        statements.push(stmt_nt(alter(&format!("REFRESH PUBLICATION{with}")), Risk::Destructive, Some(REFRESH_NOTE)));
    }
    if comment_changed {
        statements.push(comment_stmt("SUBSCRIPTION", &q, norm_comment(&new.comment)));
    }
    if owner_changed && let Some(o) = &new.owner {
        statements.push(stmt(alter(&format!("OWNER TO {}", quote_ident(o))), Risk::Safe, None));
    }
    let mut warnings = vec![];
    if connection_changed {
        warnings.push(SECRET_PLAINTEXT_WARNING.to_string());
    }
    if pubs_changed && refresh.is_none() && new.enabled {
        warnings.push(SUBSCRIPTION_REFRESH_WARNING.to_string());
    }
    Ok(Plan { statements, warnings })
}

/// Silme (Karar 17; CASCADE ve kimlik dağıtıcıda): slotlu → transaction dışı `DROP SUBSCRIPTION` (uzak slotu da
/// siler); slotsuz → transaction içi; `keep_slot` (slotluda) → aynı transaction'da [DISABLE (etkinse)], `SET
/// (slot_name = NONE)`, DROP + `KEEP_SLOT_NOTE` uyarısı. `keep_slot` + `no_slot` → sıradan slotsuz DROP. Salt okunur
/// silinemez.
pub fn drop(d: &SubscriptionDef, keep_slot: bool) -> Result<Plan, Vec<FieldError>> {
    if !d.editable {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    let q = quote_ident(&d.name);
    let drop_sql = format!("DROP SUBSCRIPTION {q}");
    if d.no_slot {
        return Ok(Plan { statements: vec![stmt(drop_sql, Risk::Destructive, Some(DROP_NO_SLOT_NOTE))], warnings: vec![] });
    }
    if !keep_slot {
        return Ok(Plan { statements: vec![stmt_nt(drop_sql, Risk::Destructive, Some(DROP_SLOT_NOTE))], warnings: vec![] });
    }
    let mut statements = vec![];
    if d.enabled {
        statements.push(stmt(format!("ALTER SUBSCRIPTION {q} DISABLE"), Risk::Destructive, Some(DISABLE_NOTE)));
    }
    statements.push(stmt(format!("ALTER SUBSCRIPTION {q} SET (slot_name = NONE)"), Risk::Safe, None));
    statements.push(stmt(drop_sql, Risk::Destructive, Some(KEEP_SLOT_NOTE)));
    Ok(Plan { statements, warnings: vec![KEEP_SLOT_NOTE.into()] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::{
        DropOptions, SUBSCRIPTION_CASCADE_MSG, alter as balter, assert_single_statements, create as bcreate, drop_with, render,
        secret_forms,
    };
    use crate::model::{ObjectDef, RefreshPublication};
    use crate::secret::Secret;

    const MARKER: &str = "pgt_gizli_parola_7f3";

    fn ctx(v: u32) -> BuildCtx {
        BuildCtx { version_num: v, ..Default::default() }
    }
    fn s(x: &str) -> Option<String> {
        Some(x.into())
    }
    /// Create varsayılanları (PG 17 ve altı; `streaming = Off`).
    fn b() -> SubscriptionDef {
        SubscriptionDef {
            name: "s".into(),
            owner: None,
            connection: PasswordChange::Set,
            connection_masked: None,
            password_set: None,
            publications: vec!["p".into()],
            enabled: true,
            slot_name: None,
            no_slot: false,
            create_slot: true,
            copy_data: true,
            connect: true,
            synchronous_commit: SubSyncCommit::Off,
            binary: false,
            streaming: SubStreaming::Off,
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
    /// Yüklenmiş biçim: `keep`, maske (işaret dizgesi maskede bile üreticiye ulaşmamalı), gerçek slot adı.
    fn loaded() -> SubscriptionDef {
        SubscriptionDef {
            owner: s("o"),
            connection: PasswordChange::Keep,
            connection_masked: Some(format!("host=h user={MARKER} password=********")),
            password_set: Some(true),
            publications: vec!["p1".into(), "p2".into()],
            slot_name: s("s"),
            comment: s("c"),
            ..b()
        }
    }
    /// Yüklenmiş, devre dışı abonelik.
    fn disabled() -> SubscriptionDef {
        SubscriptionDef { enabled: false, ..loaded() }
    }
    /// Yüklenmiş, slotsuz (devre dışı) abonelik.
    fn slotless() -> SubscriptionDef {
        SubscriptionDef { no_slot: true, slot_name: None, ..disabled() }
    }
    fn o(d: &SubscriptionDef) -> ObjectDef {
        ObjectDef::Subscription(d.clone())
    }
    fn sqls(p: &Plan) -> Vec<&str> {
        p.statements.iter().map(|x| x.sql.as_str()).collect()
    }
    fn risks(p: &Plan) -> Vec<Risk> {
        p.statements.iter().map(|x| x.risk).collect()
    }
    /// Her plan: tek ifadeler, işaret dizgesi hiçbir dökümde yok, en çok bir gizli ifade ve o ifade `secret_forms(yeni,
    /// ctx, Redacted)` biçimlerinden biriyle birebir aynı (Safe + `SECRET_NOTE`); uyarı ancak gizli ifade varken;
    /// transaction dışı yalnız Karar 14'teki dört ifade (üç + PG 17 failover).
    fn check_plan(p: &Plan, new: &SubscriptionDef, v: u32) {
        assert_single_statements(p);
        let dump = format!("{p:?} {p:#?} {}", render(p));
        assert!(!dump.contains(MARKER), "{dump}");
        let forms = secret_forms(&o(new), &ctx(v), SecretSql::Redacted);
        let redacted: Vec<_> = p.statements.iter().filter(|x| x.redacted).collect();
        assert!(redacted.len() <= 1);
        for r in &redacted {
            assert!(forms.contains(&r.sql), "{}", r.sql);
            assert_eq!((r.risk, r.note.as_deref()), (Risk::Safe, Some(SECRET_NOTE)));
        }
        assert_eq!(p.warnings.contains(&SECRET_PLAINTEXT_WARNING.to_string()), !redacted.is_empty());
        for x in p.statements.iter().filter(|x| !x.transactional) {
            let ok = x.sql.starts_with("CREATE SUBSCRIPTION ")
                || x.sql.starts_with("DROP SUBSCRIPTION ")
                || x.sql.contains(" REFRESH PUBLICATION")
                || x.sql.ends_with(" SET (failover = true)")
                || x.sql.ends_with(" SET (failover = false)");
            assert!(ok, "{}", x.sql);
        }
    }
    fn create_ok(v: u32, d: &SubscriptionDef) -> Plan {
        let p = bcreate(&o(d), &ctx(v)).unwrap();
        check_plan(&p, d, v);
        p
    }
    fn create_err(v: u32, d: &SubscriptionDef) -> Vec<(String, String)> {
        bcreate(&o(d), &ctx(v)).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn create_paths(v: u32, d: &SubscriptionDef) -> Vec<String> {
        create_err(v, d).into_iter().map(|(p, _)| p).collect()
    }
    fn alter_ok(v: u32, old: &SubscriptionDef, new: &SubscriptionDef) -> Plan {
        let p = balter(&o(old), &o(new), &ctx(v)).unwrap();
        check_plan(&p, new, v);
        p
    }
    fn alter_err(v: u32, old: &SubscriptionDef, new: &SubscriptionDef) -> Vec<(String, String)> {
        balter(&o(old), &o(new), &ctx(v)).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn alter_paths(v: u32, old: &SubscriptionDef, new: &SubscriptionDef) -> Vec<String> {
        alter_err(v, old, new).into_iter().map(|(p, _)| p).collect()
    }
    fn e1(path: &str, msg: &str) -> Vec<(String, String)> {
        vec![(path.to_string(), msg.to_string())]
    }
    fn drop_ok(d: &SubscriptionDef, keep_slot: bool) -> Plan {
        let p = drop_with(&o(d), DropOptions { keep_slot, ..Default::default() }, &ctx(170000)).unwrap();
        check_plan(&p, d, 170000);
        p
    }

    #[test]
    fn helpers() {
        assert!(slot_name_ok("pgt_slot_1"));
        assert!(slot_name_ok(&"a".repeat(63)));
        for bad in ["", "Büyük", "a-b", "A", "a b", "a;b", "a'b"] {
            assert!(!slot_name_ok(bad), "{bad:?}");
        }
        assert!(!slot_name_ok(&"a".repeat(64)));
        assert_eq!(streaming_default(170000), SubStreaming::Off);
        assert_eq!(streaming_default(180000), SubStreaming::Parallel);
        assert!(with_items(&b(), 170000).is_empty());
        assert_eq!(with_items(&b(), 180000), ["streaming = false"]);
        let x = SubscriptionDef { synchronous_commit: SubSyncCommit::RemoteApply, binary: true, ..loaded() };
        assert_eq!(set_items(&loaded(), &x), ["synchronous_commit = 'remote_apply'", "binary = true"]);
        // `two_phase` alter'da yazılmaz (alan hatası); create-only bağlantı seçenekleri yok sayılır.
        let y = SubscriptionDef { two_phase: true, create_slot: false, copy_data: false, connect: false, ..loaded() };
        assert!(set_items(&loaded(), &y).is_empty());
    }

    fn create_cases() -> Vec<(&'static str, u32, SubscriptionDef)> {
        let all17 = SubscriptionDef {
            binary: true,
            streaming: SubStreaming::On,
            two_phase: true,
            disable_on_error: true,
            origin: SubOrigin::LocalOnly,
            password_required: false,
            run_as_owner: true,
            failover: true,
            ..b()
        };
        let no_connect = SubscriptionDef {
            connect: false,
            enabled: false,
            create_slot: false,
            copy_data: false,
            no_slot: true,
            publications: vec!["p1".into(), "p2".into()],
            ..b()
        };
        let pre_slot = SubscriptionDef {
            create_slot: false,
            copy_data: false,
            slot_name: s("pgt_slot"),
            synchronous_commit: SubSyncCommit::Local,
            ..b()
        };
        let hostile = SubscriptionDef {
            name: "s\"; DROP SUBSCRIPTION x; --".into(),
            owner: s("o;\""),
            publications: vec!["p'1".into(), "p;\"x".into()],
            comment: s("'); DROP TABLE t; --"),
            ..b()
        };
        vec![
            ("connect = false + slot yok", 170000, no_connect),
            ("önceden açılmış slot", 180000, pre_slot),
            ("varsayılanlar (slot oluşturur)", 170000, b()),
            ("slot yok + connect", 170000, SubscriptionDef { no_slot: true, enabled: false, create_slot: false, ..b() }),
            ("PG 17 tüm seçenekler", 170000, all17),
            ("PG 18 parallel varsayılan", 180000, SubscriptionDef { streaming: SubStreaming::Parallel, ..b() }),
            ("PG 18 off", 180000, b()),
            ("PG 16 off", 160000, b()),
            ("PG 16 parallel", 160000, SubscriptionDef { streaming: SubStreaming::Parallel, ..b() }),
            ("PG 10 varsayılanlar", 100000, b()),
            ("yorum + sahip", 170000, SubscriptionDef { comment: s("it's"), owner: s("Bob Sahip"), create_slot: false, ..b() }),
            ("boş yorum", 170000, SubscriptionDef { comment: s(""), create_slot: false, ..b() }),
            ("hostile adlar", 170000, hostile),
        ]
    }

    #[test]
    fn create_variants() {
        let cases = create_cases();
        let mut out = String::new();
        for (label, v, d) in &cases {
            out.push_str(&format!("# {label} (PG {v})\n"));
            out.push_str(&render(&create_ok(*v, d)));
            out.push('\n');
        }
        assert!(!out.contains(MARKER));
        insta::assert_snapshot!(out);

        let run = |i: usize| create_ok(cases[i].1, &cases[i].2);
        let p = run(0);
        assert_eq!(sqls(&p), ["CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p1, p2 WITH (connect = false, slot_name = NONE)"]);
        assert!(p.statements[0].transactional && p.statements[0].redacted);
        assert_eq!(p.statements[0].note.as_deref(), Some(SECRET_NOTE));
        assert_eq!(p.warnings, [SECRET_PLAINTEXT_WARNING]);
        let p = run(1);
        let want = "CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p WITH (create_slot = false, copy_data = false, \
                    slot_name = 'pgt_slot', synchronous_commit = 'local', streaming = false)";
        assert_eq!(sqls(&p), [want]);
        assert!(p.statements[0].transactional);
        let p = run(2);
        assert_eq!(sqls(&p), ["CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p"]);
        assert!(!p.statements[0].transactional);
        assert_eq!(p.warnings, [SECRET_PLAINTEXT_WARNING, SAME_CLUSTER_SLOT_WARNING]);
        let p = run(3);
        let want = "CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p WITH (enabled = false, create_slot = false, slot_name = NONE)";
        assert_eq!(sqls(&p), [want]);
        assert!(p.statements[0].transactional);
        let want = "CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p WITH (binary = true, streaming = true, two_phase = true, \
                    disable_on_error = true, origin = 'none', password_required = false, run_as_owner = true, failover = true)";
        assert_eq!(sqls(&run(4)), [want]);
        assert_eq!(sqls(&run(5)), ["CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p"]);
        assert_eq!(sqls(&run(6)), ["CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p WITH (streaming = false)"]);
        assert_eq!(sqls(&run(7)), ["CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p"]);
        assert!(sqls(&run(8))[0].ends_with(" WITH (streaming = parallel)"));
        assert_eq!(sqls(&run(9)), ["CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p"]);
        assert_eq!(
            sqls(&run(10)),
            [
                "CREATE SUBSCRIPTION s CONNECTION '********' PUBLICATION p WITH (create_slot = false)",
                "COMMENT ON SUBSCRIPTION s IS 'it''s'",
                "ALTER SUBSCRIPTION s OWNER TO \"Bob Sahip\"",
            ]
        );
        assert_eq!(run(11).statements.len(), 1);
        let p = run(12);
        assert_eq!(
            p.statements[0].sql,
            "CREATE SUBSCRIPTION \"s\"\"; DROP SUBSCRIPTION x; --\" CONNECTION '********' PUBLICATION \"p'1\", \"p;\"\"x\""
        );
        for (_, v, d) in &cases {
            let p = create_ok(*v, d);
            assert!(p.statements.iter().all(|x| x.risk == Risk::Safe));
            assert_eq!(p.statements.iter().filter(|x| x.redacted).count(), 1);
        }
    }

    #[test]
    fn create_validation() {
        let v = 170000;
        assert_eq!(create_err(v, &SubscriptionDef { connection: PasswordChange::Keep, ..b() }), e1("connection", CONNECTION_REQUIRED_MSG));
        assert_eq!(create_err(v, &SubscriptionDef { connection: PasswordChange::Clear, ..b() }), e1("connection", CONNECTION_CLEAR_MSG));
        assert_eq!(create_err(v, &SubscriptionDef { publications: vec![], ..b() }), e1("publications", NO_PUBLICATIONS_MSG));
        let dup = SubscriptionDef { publications: vec!["a".into(), "b".into(), "a".into()], ..b() };
        assert_eq!(create_err(v, &dup), e1("publications[2]", DUPLICATE_PUBLICATION_MSG));
        let bad = SubscriptionDef { publications: vec!["a".into(), "a\nb".into()], ..b() };
        assert_eq!(create_paths(v, &bad), ["publications[1]"]);
        // connect = false: enabled/create_slot/copy_data kapalı olmalı.
        let nc = SubscriptionDef { connect: false, enabled: false, create_slot: false, copy_data: false, ..b() };
        create_ok(v, &nc);
        assert_eq!(create_err(v, &SubscriptionDef { enabled: true, ..nc.clone() }), e1("enabled", NO_CONNECT_MSG));
        assert_eq!(create_paths(v, &SubscriptionDef { connect: false, ..b() }), ["enabled", "createSlot", "copyData"]);
        // Slot yok: ad verilemez, devre dışı ve slot oluşturmadan.
        let ns = SubscriptionDef { no_slot: true, enabled: false, create_slot: false, ..b() };
        create_ok(v, &ns);
        assert_eq!(create_err(v, &SubscriptionDef { slot_name: s("x"), ..ns.clone() }), e1("slotName", NO_SLOT_NAME_MSG));
        let mut both = e1("enabled", NO_SLOT_STATE_MSG);
        both.extend(e1("createSlot", NO_SLOT_STATE_MSG));
        assert_eq!(create_err(v, &SubscriptionDef { no_slot: true, ..b() }), both);
        // Slot adı kuralı.
        let long = "a".repeat(64);
        for bad in ["Büyük", "a-b", long.as_str(), "", "a'b"] {
            assert_eq!(create_err(v, &SubscriptionDef { slot_name: s(bad), ..b() }), e1("slotName", SLOT_NAME_MSG), "{bad:?}");
        }
        create_ok(v, &SubscriptionDef { slot_name: s(&"a".repeat(63)), ..b() });
        // REFRESH yalnız düzenlemede.
        let r = SubscriptionDef { refresh_publication: Some(RefreshPublication { copy_data: true }), ..b() };
        assert_eq!(create_err(v, &r), e1("refreshPublication", REFRESH_CREATE_MSG));
        // Ad/sahip/yorum.
        assert_eq!(create_paths(v, &SubscriptionDef { name: "a\nb".into(), ..b() }), ["name"]);
        assert_eq!(create_paths(v, &SubscriptionDef { owner: s(""), ..b() }), ["owner"]);
        assert_eq!(create_paths(v, &SubscriptionDef { comment: s("a\0b"), ..b() }), ["comment"]);
    }

    /// Karar 11 tablosu: her alan desteklemediği son sürümde kendi yolunda hata, ilk desteklediği sürümde geçer.
    #[test]
    fn version_gates() {
        let cases: Vec<(SubscriptionDef, u32, &str)> = vec![
            (SubscriptionDef { binary: true, ..b() }, 130000, "binary"),
            (SubscriptionDef { streaming: SubStreaming::On, ..b() }, 130000, "streaming"),
            (SubscriptionDef { streaming: SubStreaming::Parallel, ..b() }, 150000, "streaming"),
            (SubscriptionDef { two_phase: true, ..b() }, 140000, "twoPhase"),
            (SubscriptionDef { disable_on_error: true, ..b() }, 140000, "disableOnError"),
            (SubscriptionDef { origin: SubOrigin::LocalOnly, ..b() }, 150000, "origin"),
            (SubscriptionDef { password_required: false, ..b() }, 150000, "passwordRequired"),
            (SubscriptionDef { run_as_owner: true, ..b() }, 150000, "runAsOwner"),
            (SubscriptionDef { failover: true, ..b() }, 160000, "failover"),
        ];
        for (d, below, path) in &cases {
            assert_eq!(create_paths(*below, d), [*path], "{path} PG {below}");
            create_ok(below + 10000, d);
        }
        assert_eq!(create_err(150000, &cases[2].0)[0].1, "streaming = parallel PG 16+ gerektirir.");
        assert_eq!(create_err(130000, &cases[0].0)[0].1, "binary PG 14+ gerektirir.");
        // Varsayılan değerler her sürümde geçer; synchronous_commit PG 10'dan beri.
        for v in [100000, 130000, 160000, 180000] {
            create_ok(v, &SubscriptionDef { synchronous_commit: SubSyncCommit::RemoteWrite, ..b() });
        }
    }

    #[test]
    fn secret_forms_match_plans_exactly() {
        for v in [100000, 170000, 180000] {
            let d = SubscriptionDef { name: "Yeni \"Ad\"".into(), slot_name: s("x"), ..b() };
            let red = secret_forms(&o(&d), &ctx(v), SecretSql::Redacted);
            assert_eq!(red.len(), 2);
            assert_eq!(red[0], create_sql(&d, &ctx(v), SecretSql::Redacted));
            assert_eq!(red[1], "ALTER SUBSCRIPTION \"Yeni \"\"Ad\"\"\" CONNECTION '********'");
            assert_eq!(red[1], connection_sql(&d.name, SecretSql::Redacted));
            // Create planındaki gizli ifade 0. biçimle birebir.
            let p = create_ok(v, &d);
            assert_eq!(p.statements[0].sql, red[0]);
            // Alter planındaki CONNECTION ifadesi (yeni adla, RENAME'den sonra) 1. biçimle birebir.
            let old = SubscriptionDef { name: "eski".into(), connection: PasswordChange::Keep, ..d.clone() };
            let p = alter_ok(v, &old, &d);
            assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION eski RENAME TO \"Yeni \"\"Ad\"\"\"", red[1].as_str()]);
            assert!(p.statements[1].redacted && p.statements[1].transactional);
            assert_eq!(p.warnings, [SECRET_PLAINTEXT_WARNING]);
            // `Value` biçimlerinde değer quote_literal'lı (ters bölü → E'…'); sıra aynı.
            let raw = format!("host=h password='{MARKER}\\'x'");
            let secret = Secret::new(&raw);
            let val = secret_forms(&o(&d), &ctx(v), SecretSql::Value(&secret));
            let lit = quote_literal(&raw);
            assert!(lit.starts_with("E'"));
            assert_eq!(val[0], red[0].replace("'********'", &lit));
            assert_eq!(val[1], red[1].replace("'********'", &lit));
            assert!(!format!("{p:?}").contains(MARKER));
        }
        // Farklı ctx farklı create metni verir (PG 17 ↔ PG 18, streaming = Off): yanlış sürümün biçimi eşleşmez.
        let d = b();
        let f17 = secret_forms(&o(&d), &ctx(170000), SecretSql::Redacted);
        let f18 = secret_forms(&o(&d), &ctx(180000), SecretSql::Redacted);
        assert_ne!(f17[0], f18[0]);
        assert_eq!(f17[1], f18[1]);
        assert!(!f17.contains(&create_ok(180000, &d).statements[0].sql));
    }

    fn alter_cases() -> Vec<(&'static str, u32, SubscriptionDef, SubscriptionDef)> {
        let l = loaded();
        let d = disabled();
        let pubs13 = || vec!["p1".to_string(), "p3".to_string()];
        let options = SubscriptionDef {
            synchronous_commit: SubSyncCommit::RemoteApply,
            binary: true,
            streaming: SubStreaming::Parallel,
            disable_on_error: true,
            origin: SubOrigin::LocalOnly,
            password_required: false,
            run_as_owner: true,
            ..l.clone()
        };
        let full = SubscriptionDef {
            name: "s2".into(),
            connection: PasswordChange::Set,
            publications: vec!["p3".into()],
            synchronous_commit: SubSyncCommit::Local,
            refresh_publication: Some(RefreshPublication { copy_data: false }),
            comment: None,
            owner: s("Yeni Sahip"),
            ..l.clone()
        };
        let enable_all = SubscriptionDef {
            enabled: true,
            slot_name: s("yeni"),
            failover: true,
            refresh_publication: Some(RefreshPublication { copy_data: true }),
            ..d.clone()
        };
        let refresh = SubscriptionDef { refresh_publication: Some(RefreshPublication { copy_data: true }), ..l.clone() };
        vec![
            ("yalnız ad", 170000, l.clone(), SubscriptionDef { name: "s2".into(), ..l.clone() }),
            ("ad + bağlantı", 170000, l.clone(), SubscriptionDef { name: "Yeni Ad".into(), connection: PasswordChange::Set, ..l.clone() }),
            ("devre dışı bırak", 170000, l.clone(), SubscriptionDef { enabled: false, ..l.clone() }),
            ("yayın kümesi, refresh = false (PG 10)", 100000, l.clone(), SubscriptionDef { publications: pubs13(), ..l.clone() }),
            ("yayın kümesi, refresh = false", 110000, l.clone(), SubscriptionDef { publications: pubs13(), ..l.clone() }),
            ("SET seçenekleri", 170000, l.clone(), options),
            ("devre dışı bırak + slot değişimi", 170000, l.clone(), SubscriptionDef { enabled: false, slot_name: s("yeni_slot"), ..l.clone() }),
            ("devre dışı abonelikte slotu kaldır", 170000, d.clone(), SubscriptionDef { no_slot: true, slot_name: None, ..d.clone() }),
            ("slotsuzdan slota", 170000, slotless(), SubscriptionDef { no_slot: false, slot_name: s("x"), ..slotless() }),
            ("failover (devre dışı)", 170000, d.clone(), SubscriptionDef { failover: true, ..d.clone() }),
            ("etkinleştir", 170000, d.clone(), SubscriptionDef { enabled: true, ..d.clone() }),
            ("REFRESH", 170000, l.clone(), refresh),
            ("tam sıra", 170000, l.clone(), full),
            ("devre dışı: slot + etkinleştir + REFRESH", 170000, d.clone(), enable_all),
        ]
    }

    #[test]
    fn alter_steps() {
        let cases = alter_cases();
        let mut out = String::new();
        for (label, v, old, new) in &cases {
            out.push_str(&format!("# {label} (PG {v})\n"));
            out.push_str(&render(&alter_ok(*v, old, new)));
            out.push('\n');
        }
        assert!(!out.contains(MARKER));
        insta::assert_snapshot!(out);

        let run = |i: usize| alter_ok(cases[i].1, &cases[i].2, &cases[i].3);
        assert_eq!(sqls(&run(0)), ["ALTER SUBSCRIPTION s RENAME TO s2"]);
        assert!(run(0).warnings.is_empty());
        let p = run(1);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s RENAME TO \"Yeni Ad\"", "ALTER SUBSCRIPTION \"Yeni Ad\" CONNECTION '********'"]);
        assert_eq!(p.warnings, [SECRET_PLAINTEXT_WARNING]);
        let p = run(2);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s DISABLE"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(DISABLE_NOTE)));
        let p = run(3);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s SET PUBLICATION p1, p3 WITH (refresh = false)"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(SET_PUBLICATION_NOTE)));
        assert!(p.statements[0].transactional);
        assert_eq!(p.warnings, [SUBSCRIPTION_REFRESH_WARNING]);
        let p = run(4);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s SET PUBLICATION p1, p3 WITH (refresh = false)"]);
        assert_eq!(p.warnings, [SUBSCRIPTION_REFRESH_WARNING]);
        let p = run(5);
        let want = "ALTER SUBSCRIPTION s SET (synchronous_commit = 'remote_apply', binary = true, streaming = parallel, \
                    disable_on_error = true, origin = 'none', password_required = false, run_as_owner = true)";
        assert_eq!(sqls(&p), [want]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Safe, None));
        let p = run(6);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s DISABLE", "ALTER SUBSCRIPTION s SET (slot_name = 'yeni_slot')"]);
        assert_eq!(risks(&p), [Risk::Destructive, Risk::Destructive]);
        assert_eq!(p.statements[1].note.as_deref(), Some(SLOT_CHANGE_NOTE));
        let p = run(7);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s SET (slot_name = NONE)"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(SLOT_CHANGE_NOTE)));
        let p = run(8);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s SET (slot_name = 'x')"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Safe, None));
        let p = run(9);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s SET (failover = true)"]);
        assert!(!p.statements[0].transactional);
        assert_eq!(p.statements[0].risk, Risk::Safe);
        let p = run(10);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s ENABLE"]);
        assert_eq!(p.statements[0].risk, Risk::Safe);
        let p = run(11);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s REFRESH PUBLICATION"]);
        assert!(!p.statements[0].transactional);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(REFRESH_NOTE)));
        assert!(p.warnings.is_empty());
        // Tam sıra: RENAME, CONNECTION, SET PUBLICATION, SET, REFRESH (COMMENT/OWNER'dan önce), COMMENT, OWNER.
        let p = run(12);
        assert_eq!(
            sqls(&p),
            [
                "ALTER SUBSCRIPTION s RENAME TO s2",
                "ALTER SUBSCRIPTION s2 CONNECTION '********'",
                "ALTER SUBSCRIPTION s2 SET PUBLICATION p3 WITH (refresh = false)",
                "ALTER SUBSCRIPTION s2 SET (synchronous_commit = 'local')",
                "ALTER SUBSCRIPTION s2 REFRESH PUBLICATION WITH (copy_data = false)",
                "COMMENT ON SUBSCRIPTION s2 IS NULL",
                "ALTER SUBSCRIPTION s2 OWNER TO \"Yeni Sahip\"",
            ]
        );
        let tx: Vec<bool> = p.statements.iter().map(|x| x.transactional).collect();
        assert_eq!(tx, [true, true, true, true, false, true, true]);
        // REFRESH istendiğinde yeniden eşitleme uyarısı yok; gizli ifade uyarısı var.
        assert_eq!(p.warnings, [SECRET_PLAINTEXT_WARNING]);
        assert_eq!(
            sqls(&run(13)),
            [
                "ALTER SUBSCRIPTION s SET (slot_name = 'yeni')",
                "ALTER SUBSCRIPTION s SET (failover = true)",
                "ALTER SUBSCRIPTION s ENABLE",
                "ALTER SUBSCRIPTION s REFRESH PUBLICATION",
            ]
        );
    }

    /// Düzeltme turu 1: PG 17 failover ayrı, transaction dışı ifade; slot SET'inden sonra, ENABLE'dan önce; slotsuz ve
    /// ifade anında etkin abonelikte alan hatası.
    #[test]
    fn failover_is_separate_and_non_transactional() {
        let v = 170000;
        let l = loaded();
        let d = disabled();
        // DISABLE + failover aynı alter'da: DISABLE (tx), failover (non-tx).
        let p = alter_ok(v, &l, &SubscriptionDef { enabled: false, failover: true, ..l.clone() });
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s DISABLE", "ALTER SUBSCRIPTION s SET (failover = true)"]);
        let tx: Vec<bool> = p.statements.iter().map(|x| x.transactional).collect();
        assert_eq!(tx, [true, false]);
        // Slot değişimi + failover: failover slot SET'inden sonra, ayrı ifade; diğer SET parametreleri slotla birlikte.
        let p = alter_ok(v, &d, &SubscriptionDef { slot_name: s("yeni"), failover: true, binary: true, ..d.clone() });
        assert_eq!(
            sqls(&p),
            ["ALTER SUBSCRIPTION s SET (slot_name = 'yeni', binary = true)", "ALTER SUBSCRIPTION s SET (failover = true)"]
        );
        assert_eq!(risks(&p), [Risk::Destructive, Risk::Safe]);
        assert!(p.statements[0].transactional && !p.statements[1].transactional);
        // Failover kapatma da ayrı.
        let on = SubscriptionDef { failover: true, ..d.clone() };
        assert_eq!(sqls(&alter_ok(v, &on, &d)), ["ALTER SUBSCRIPTION s SET (failover = false)"]);
        // Slotsuz abonelik: failover alan hatası (slotsuza geçişte de).
        assert_eq!(alter_err(v, &slotless(), &SubscriptionDef { failover: true, ..slotless() }), e1("failover", FAILOVER_NO_SLOT_MSG));
        let to_none = SubscriptionDef { no_slot: true, slot_name: None, failover: true, ..d.clone() };
        assert_eq!(alter_err(v, &d, &to_none), e1("failover", FAILOVER_NO_SLOT_MSG));
        // İfade anında etkin: hata; devre dışıdan etkinleştirme aynı alter'da serbest (failover ENABLE'dan önce).
        assert_eq!(alter_err(v, &l, &SubscriptionDef { failover: true, ..l.clone() }), e1("failover", DISABLE_FIRST_MSG));
        let p = alter_ok(v, &d, &SubscriptionDef { enabled: true, failover: true, ..d.clone() });
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s SET (failover = true)", "ALTER SUBSCRIPTION s ENABLE"]);
        // Sürüm kapısı değişmedi.
        assert_eq!(alter_paths(160000, &d, &SubscriptionDef { failover: true, ..d.clone() }), ["failover"]);
    }

    /// Düzeltme turu 1: PG 15+ two_phase açıkken `REFRESH PUBLICATION` yalnız `copy_data = false` ile.
    #[test]
    fn refresh_with_two_phase() {
        let tp = SubscriptionDef { two_phase: true, ..loaded() };
        let copy = SubscriptionDef { refresh_publication: Some(RefreshPublication { copy_data: true }), ..tp.clone() };
        assert_eq!(alter_err(150000, &tp, &copy), e1("refreshPublication", REFRESH_TWO_PHASE_MSG));
        assert_eq!(alter_err(170000, &tp, &copy), e1("refreshPublication", REFRESH_TWO_PHASE_MSG));
        let no_copy = SubscriptionDef { refresh_publication: Some(RefreshPublication { copy_data: false }), ..tp.clone() };
        assert_eq!(sqls(&alter_ok(170000, &tp, &no_copy)), ["ALTER SUBSCRIPTION s REFRESH PUBLICATION WITH (copy_data = false)"]);
        // two_phase kapalıyken copy_data serbest.
        let l = loaded();
        alter_ok(170000, &l, &SubscriptionDef { refresh_publication: Some(RefreshPublication { copy_data: true }), ..l.clone() });
    }

    #[test]
    fn keep_slot_note_mentions_sync_slots() {
        assert!(KEEP_SLOT_NOTE.contains("pg_drop_replication_slot") && KEEP_SLOT_NOTE.contains("pg_<oid>_sync_"));
    }

    /// Denetçi kararı (Plan 39b Task 5): var olan slottan ayrılan `SET (slot_name = …)` Destructive + not; slotsuz
    /// abonelikte slot atamak Safe; aynı SET'teki diğer parametreler riski düşürmez.
    #[test]
    fn slot_change_is_destructive() {
        let d = disabled();
        for new in [
            SubscriptionDef { slot_name: s("baska"), ..d.clone() },
            SubscriptionDef { no_slot: true, slot_name: None, ..d.clone() },
            SubscriptionDef { slot_name: s("baska"), binary: true, ..d.clone() },
        ] {
            let p = alter_ok(170000, &d, &new);
            assert_eq!(p.statements.len(), 1);
            assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(SLOT_CHANGE_NOTE)));
            assert_eq!(p.risk(), Risk::Destructive);
        }
        let p = alter_ok(170000, &slotless(), &SubscriptionDef { no_slot: false, slot_name: s("x"), ..slotless() });
        assert_eq!(p.risk(), Risk::Safe);
        // Slot değişmeden yalnız diğer parametreler: Safe.
        assert_eq!(alter_ok(170000, &d, &SubscriptionDef { binary: true, ..d.clone() }).risk(), Risk::Safe);
    }

    #[test]
    fn alter_fixed_point_and_ignored_fields() {
        let pg18 = SubscriptionDef { streaming: SubStreaming::Parallel, ..loaded() };
        for (v, d) in [(170000, loaded()), (170000, disabled()), (170000, slotless()), (100000, loaded()), (180000, pg18)] {
            assert!(alter_ok(v, &d, &d).statements.is_empty(), "{d:?}");
        }
        let l = loaded();
        // Yayın sırası farkı değişiklik değildir.
        let reordered = SubscriptionDef { publications: vec!["p2".into(), "p1".into()], ..l.clone() };
        assert!(alter_ok(170000, &l, &reordered).statements.is_empty());
        // create_slot/copy_data/connect alter'da yok sayılır.
        let co = SubscriptionDef { create_slot: false, copy_data: false, connect: false, ..l.clone() };
        assert!(alter_ok(170000, &l, &co).statements.is_empty());
        // connection_masked/password_set üreticide yok sayılır (nesne denetimi yöneticide).
        let masked = SubscriptionDef { connection_masked: None, password_set: Some(false), ..l.clone() };
        assert!(alter_ok(170000, &l, &masked).statements.is_empty());
        // Salt okunur: değişiklik yoksa boş plan.
        let ro = SubscriptionDef { editable: false, unsupported: vec!["x".into()], ..l.clone() };
        assert!(alter_ok(170000, &ro, &ro).statements.is_empty());
    }

    #[test]
    fn alter_validation() {
        let v = 170000;
        let l = loaded();
        let d = disabled();
        assert_eq!(alter_err(v, &l, &SubscriptionDef { connection: PasswordChange::Clear, ..l.clone() }), e1("connection", CONNECTION_CLEAR_MSG));
        assert_eq!(alter_err(v, &l, &SubscriptionDef { two_phase: true, ..l.clone() }), e1("twoPhase", TWO_PHASE_MSG));
        // Etkin abonelikte slot/failover değişimi.
        assert_eq!(alter_err(v, &l, &SubscriptionDef { slot_name: s("x"), ..l.clone() }), e1("slotName", DISABLE_FIRST_MSG));
        assert_eq!(alter_err(v, &l, &SubscriptionDef { failover: true, ..l.clone() }), e1("failover", DISABLE_FIRST_MSG));
        assert_eq!(alter_paths(v, &l, &SubscriptionDef { no_slot: true, slot_name: None, ..l.clone() }), ["enabled", "noSlot"]);
        // Etkin abonelikten slotsuza: aynı alter'da DISABLE → SET (slot_name = NONE).
        let p = alter_ok(v, &l, &SubscriptionDef { no_slot: true, slot_name: None, enabled: false, ..l.clone() });
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s DISABLE", "ALTER SUBSCRIPTION s SET (slot_name = NONE)"]);
        // Slotsuz abonelik etkinleştirilemez; slot adı verilemez.
        assert_eq!(alter_err(v, &slotless(), &SubscriptionDef { enabled: true, ..slotless() }), e1("enabled", NO_SLOT_STATE_MSG));
        assert_eq!(alter_paths(v, &d, &SubscriptionDef { no_slot: true, ..d.clone() }), ["slotName"]);
        // Alter'da boş slot adı (slotsuz değil) ve geçersiz slot adı.
        assert_eq!(alter_err(v, &d, &SubscriptionDef { slot_name: None, ..d.clone() }), e1("slotName", SLOT_NAME_REQUIRED_MSG));
        assert_eq!(alter_err(v, &d, &SubscriptionDef { slot_name: s("Büyük"), ..d.clone() }), e1("slotName", SLOT_NAME_MSG));
        // REFRESH devre dışı abonelikte.
        let r = Some(RefreshPublication { copy_data: true });
        assert_eq!(alter_err(v, &d, &SubscriptionDef { refresh_publication: r, ..d.clone() }), e1("refreshPublication", REFRESH_DISABLED_MSG));
        assert_eq!(alter_paths(v, &l, &SubscriptionDef { enabled: false, refresh_publication: r, ..l.clone() }), ["refreshPublication"]);
        // Yayın listesi yazıldığında katı.
        assert_eq!(alter_paths(v, &l, &SubscriptionDef { publications: vec![], ..l.clone() }), ["publications"]);
        let dup = SubscriptionDef { publications: vec!["p1".into(), "p2".into(), "p1".into()], ..l.clone() };
        assert_eq!(alter_paths(v, &l, &dup), ["publications[2]"]);
        assert_eq!(alter_paths(v, &l, &SubscriptionDef { publications: vec!["a\nb".into()], ..l.clone() }), ["publications[0]"]);
        // Sürüm kapıları alter'da (yalnız değişen parametreler).
        assert_eq!(alter_paths(130000, &l, &SubscriptionDef { binary: true, ..l.clone() }), ["binary"]);
        assert_eq!(alter_paths(150000, &l, &SubscriptionDef { streaming: SubStreaming::Parallel, ..l.clone() }), ["streaming"]);
        assert_eq!(alter_paths(160000, &d, &SubscriptionDef { failover: true, ..d.clone() }), ["failover"]);
        let pg18 = SubscriptionDef { streaming: SubStreaming::Parallel, ..l.clone() };
        assert_eq!(sqls(&alter_ok(180000, &pg18, &l)), ["ALTER SUBSCRIPTION s SET (streaming = false)"]);
        // Ad/sahip/yorum ve eski taraf.
        assert_eq!(alter_paths(v, &l, &SubscriptionDef { name: "a\nb".into(), ..l.clone() }), ["name"]);
        assert_eq!(alter_paths(v, &l, &SubscriptionDef { owner: s(""), ..l.clone() }), ["owner"]);
        assert_eq!(alter_paths(v, &l, &SubscriptionDef { comment: s("a\0b"), ..l.clone() }), ["comment"]);
        let bad_old = SubscriptionDef { name: "".into(), ..l.clone() };
        assert_eq!(alter_paths(v, &bad_old, &SubscriptionDef { comment: s("x"), ..bad_old.clone() }), ["old.name"]);
        // Eski ad gevşek: denetim karakteri içeren yüklü ad yeniden adlandırılabilir.
        let odd = SubscriptionDef { name: "a\nb".into(), ..l.clone() };
        assert_eq!(sqls(&alter_ok(v, &odd, &l)), ["ALTER SUBSCRIPTION \"a\nb\" RENAME TO s"]);
        // Salt okunur eski: her değişiklik (REFRESH niyeti, bağlantı dahil) `object`; eski taraf denetiminden önce.
        let ro = SubscriptionDef { name: "".into(), editable: false, unsupported: vec!["x".into()], ..l.clone() };
        assert_eq!(alter_err(v, &ro, &SubscriptionDef { comment: s("d"), ..ro.clone() }), e1("object", READ_ONLY_MSG));
        assert_eq!(alter_paths(v, &ro, &SubscriptionDef { refresh_publication: r, ..ro.clone() }), ["object"]);
        assert_eq!(alter_paths(v, &ro, &SubscriptionDef { connection: PasswordChange::Set, ..ro.clone() }), ["object"]);
    }

    #[test]
    fn drop_variants() {
        let l = loaded();
        let cases: Vec<(&str, SubscriptionDef, bool)> = vec![
            ("slotlu", l.clone(), false),
            ("slotsuz", slotless(), false),
            ("keepSlot + etkin", l.clone(), true),
            ("keepSlot + devre dışı", disabled(), true),
            ("keepSlot + slotsuz", slotless(), true),
            ("hostile ad", SubscriptionDef { name: "s\"; DROP DATABASE x; --".into(), ..l.clone() }, true),
        ];
        let mut out = String::new();
        for (label, d, keep) in &cases {
            out.push_str(&format!("# {label}\n"));
            out.push_str(&render(&drop_ok(d, *keep)));
            out.push('\n');
        }
        assert!(!out.contains(MARKER));
        insta::assert_snapshot!(out);

        let p = drop_ok(&l, false);
        assert_eq!(sqls(&p), ["DROP SUBSCRIPTION s"]);
        assert!(!p.statements[0].transactional);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(DROP_SLOT_NOTE)));
        let p = drop_ok(&slotless(), false);
        assert_eq!(sqls(&p), ["DROP SUBSCRIPTION s"]);
        assert!(p.statements[0].transactional);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(DROP_NO_SLOT_NOTE)));
        // keepSlot + etkin: DISABLE, SET (slot_name = NONE), DROP — üçü transaction içinde.
        let p = drop_ok(&l, true);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s DISABLE", "ALTER SUBSCRIPTION s SET (slot_name = NONE)", "DROP SUBSCRIPTION s"]);
        assert_eq!(risks(&p), [Risk::Destructive, Risk::Safe, Risk::Destructive]);
        assert!(p.statements.iter().all(|x| x.transactional && !x.redacted));
        assert_eq!(p.statements[0].note.as_deref(), Some(DISABLE_NOTE));
        assert_eq!(p.statements[1].note, None);
        assert_eq!(p.statements[2].note.as_deref(), Some(KEEP_SLOT_NOTE));
        assert_eq!(p.warnings, [KEEP_SLOT_NOTE]);
        // keepSlot + devre dışı: iki ifade.
        let p = drop_ok(&disabled(), true);
        assert_eq!(sqls(&p), ["ALTER SUBSCRIPTION s SET (slot_name = NONE)", "DROP SUBSCRIPTION s"]);
        assert_eq!(p.warnings, [KEEP_SLOT_NOTE]);
        // keepSlot + slotsuz: sıradan slotsuz DROP (fazla ifade yok, hata yok).
        assert_eq!(drop_ok(&slotless(), true), drop_ok(&slotless(), false));
        // CASCADE alan hatası; salt okunur; geçersiz UTF-8 tek gerekçeyse silinebilir.
        let c = ctx(170000);
        let e = drop_with(&o(&l), DropOptions { cascade: true, ..Default::default() }, &c).unwrap_err();
        assert_eq!((e[0].path.as_str(), e[0].message.as_str()), ("cascade", SUBSCRIPTION_CASCADE_MSG));
        let ro = SubscriptionDef { editable: false, unsupported: vec!["x".into()], ..l.clone() };
        assert_eq!(drop_with(&o(&ro), DropOptions::default(), &c).unwrap_err()[0].path, "object");
        let bad = SubscriptionDef { editable: false, unsupported: vec![crate::load::INVALID_UTF8_REASON.into()], ..l.clone() };
        let keep = DropOptions { keep_slot: true, ..Default::default() };
        assert_eq!(drop_with(&o(&bad), keep, &c).unwrap().statements.len(), 3);
        assert_eq!(drop_with(&o(&SubscriptionDef { name: "".into(), ..l.clone() }), keep, &c).unwrap_err()[0].path, "name");
    }

    /// Gizlilik: hiçbir planın `Debug`/render çıktısında işaret dizgesi yok (tanımlardaki maske dahil üretici okumaz);
    /// gizli ifade metni yalnız tırnaklı yer tutucu taşır.
    #[test]
    fn plans_never_carry_the_secret() {
        let marked = SubscriptionDef { connection_masked: Some(format!("password={MARKER}")), password_set: Some(true), ..b() };
        let old = SubscriptionDef { connection: PasswordChange::Keep, slot_name: s("s"), ..marked.clone() };
        let plans = [
            create_ok(170000, &marked),
            alter_ok(170000, &old, &SubscriptionDef { name: "y".into(), ..old.clone() }),
            alter_ok(170000, &old, &SubscriptionDef { connection: PasswordChange::Set, ..old.clone() }),
            drop_ok(&old, true),
        ];
        for p in &plans {
            let dump = format!("{p:?} {p:#?} {}", render(p));
            assert!(!dump.contains(MARKER), "{dump}");
            for x in p.statements.iter().filter(|x| x.redacted) {
                assert!(x.sql.contains("CONNECTION '********'"), "{}", x.sql);
            }
        }
    }
}
