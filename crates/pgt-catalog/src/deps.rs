//! Bağımlılıklar / Bağımlı nesneler: türler, katalog OID'leri, düğüm → hedef eşlemesi ve tür/gizleme kuralları.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

use pgt_core::connection::Target;
use pgt_core::pgtext::{lossy, lossy_opt};
use serde::Serialize;
use ts_rs::TS;
use uuid::Uuid;

use crate::Catalog;
use crate::db::{p, query, query_text};
use crate::node::{NodeId, Seg};
use crate::search::{self, RawHit, SearchHit};
use crate::version::{PgVersion, VersionedSql};
use crate::{Error, Result};

/// Doğrudan görünümde tek adım; CASCADE görünümünde en çok bu kadar derinlik.
pub const MAX_DEPTH: u16 = 32;
/// Bir sonuçtaki en çok tam satır sayısı.
pub const MAX_ROWS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DepType {
    Normal,
    Auto,
    Internal,
    InternalAuto,
    Extension,
    AutoExtension,
    PartitionPri,
    PartitionSec,
    Owner,
    Acl,
    Policy,
    InitAcl,
    Tablespace,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DepRow {
    pub type_label: String,
    pub identity: String,
    pub schema: Option<String>,
    pub deptype: DepType,
    pub code: String,
    pub depth: u16,
    pub hidden: bool,
    pub hit: Option<SearchHit>,
    pub other_db: Option<String>,
    pub count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DepResult {
    pub rows: Vec<DepRow>,
    pub truncated: bool,
}

/// Katalog OID'leri (PostgreSQL başlıklarında sabit; 10–18'de aynı).
pub(crate) mod cls {
    pub const CLASS: u32 = 1259;
    pub const PROC: u32 = 1255;
    pub const TYPE: u32 = 1247;
    pub const NAMESPACE: u32 = 2615;
    pub const CONSTRAINT: u32 = 2606;
    pub const TRIGGER: u32 = 2620;
    pub const POLICY: u32 = 3256;
    pub const EXTENSION: u32 = 3079;
    pub const FDW: u32 = 2328;
    pub const FOREIGN_SERVER: u32 = 1417;
    pub const USER_MAPPING: u32 = 1418;
    pub const PUBLICATION: u32 = 6104;
    pub const SUBSCRIPTION: u32 = 6100;
    pub const DATABASE: u32 = 1262;
    pub const AUTHID: u32 = 1260;
    pub const TABLESPACE: u32 = 1213;
    pub const REWRITE: u32 = 2618;
    pub const ATTRDEF: u32 = 2604;
    /// (oid, regclass adı) — entegrasyon testi her sürümde `'<ad>'::regclass::oid` ile doğrular.
    pub const ALL: [(u32, &str); 18] = [
        (CLASS, "pg_class"),
        (PROC, "pg_proc"),
        (TYPE, "pg_type"),
        (NAMESPACE, "pg_namespace"),
        (CONSTRAINT, "pg_constraint"),
        (TRIGGER, "pg_trigger"),
        (POLICY, "pg_policy"),
        (EXTENSION, "pg_extension"),
        (FDW, "pg_foreign_data_wrapper"),
        (FOREIGN_SERVER, "pg_foreign_server"),
        (USER_MAPPING, "pg_user_mapping"),
        (PUBLICATION, "pg_publication"),
        (SUBSCRIPTION, "pg_subscription"),
        (DATABASE, "pg_database"),
        (AUTHID, "pg_authid"),
        (TABLESPACE, "pg_tablespace"),
        (REWRITE, "pg_rewrite"),
        (ATTRDEF, "pg_attrdef"),
    ];
}

/// Katalog nesnesi anahtarı: (sınıf OID'i, nesne OID'i, alt nesne = kolon no).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Key {
    pub class: u32,
    pub oid: u32,
    pub sub: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DepTarget {
    /// Belirli bir veritabanındaki nesne.
    Local { db: u32, key: Key },
    /// Küme geneli nesne (veritabanı, rol, tablespace); bakım veritabanından sorgulanır.
    Shared { key: Key },
}

fn no_target() -> Error {
    Error::Invalid("bağımlılık gösterilemeyen düğüm".into())
}

/// Ağaç düğümünün katalog hedefi. Kök, grup, sunucu ve koleksiyon düğümleri `Invalid` verir.
pub(crate) fn target_of(id: &NodeId) -> Result<(Uuid, DepTarget)> {
    let NodeId::Node { server, path } = id else {
        return Err(no_target());
    };
    let last = *path.last().ok_or_else(no_target)?;
    let key = |class: u32, oid: u32| Key { class, oid, sub: 0 };
    let local = match last {
        Seg::Coll(_) => return Err(no_target()),
        // Paylaşılan nesneler yoldaki veritabanından bağımsızdır.
        Seg::Db(o) => return Ok((*server, DepTarget::Shared { key: key(cls::DATABASE, o) })),
        Seg::Role(o) => return Ok((*server, DepTarget::Shared { key: key(cls::AUTHID, o) })),
        Seg::Tablespace(o) => return Ok((*server, DepTarget::Shared { key: key(cls::TABLESPACE, o) })),
        Seg::Column(n) => {
            let rel = path[..path.len() - 1].iter().rev().find_map(|s| match s {
                Seg::Table(o) | Seg::View(o) | Seg::MatView(o) | Seg::ForeignTable(o) => Some(*o),
                _ => None,
            });
            Key { class: cls::CLASS, oid: rel.ok_or_else(no_target)?, sub: i32::from(n) }
        }
        Seg::Schema(o) => key(cls::NAMESPACE, o),
        Seg::Table(o) | Seg::View(o) | Seg::MatView(o) | Seg::Sequence(o) | Seg::Index(o) | Seg::ForeignTable(o) => {
            key(cls::CLASS, o)
        }
        Seg::Function(o) | Seg::Procedure(o) | Seg::TriggerFunction(o) => key(cls::PROC, o),
        Seg::Type(o) | Seg::Domain(o) => key(cls::TYPE, o),
        Seg::Constraint(o) => key(cls::CONSTRAINT, o),
        Seg::Trigger(o) => key(cls::TRIGGER, o),
        Seg::Policy(o) => key(cls::POLICY, o),
        Seg::Extension(o) => key(cls::EXTENSION, o),
        Seg::ForeignDataWrapper(o) => key(cls::FDW, o),
        Seg::ForeignServer(o) => key(cls::FOREIGN_SERVER, o),
        Seg::UserMapping(o) => key(cls::USER_MAPPING, o),
        Seg::Publication(o) => key(cls::PUBLICATION, o),
        Seg::Subscription(o) => key(cls::SUBSCRIPTION, o),
    };
    let db = path.iter().find_map(|s| if let Seg::Db(o) = s { Some(*o) } else { None }).ok_or_else(no_target)?;
    Ok((*server, DepTarget::Local { db, key: local }))
}

/// Bağımlılığın geldiği katalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Src {
    Depend,
    Shdepend,
}

/// Kaynak + ham deptype kodu → tür (spec §2.2). Bilinmeyen kod çökmez, `Other` olur.
pub(crate) fn dep_type(src: Src, code: &str) -> DepType {
    match (src, code) {
        (Src::Depend, "n") => DepType::Normal,
        (Src::Depend, "a") => DepType::Auto,
        (Src::Depend, "i") => DepType::Internal,
        (Src::Depend, "I") => DepType::InternalAuto,
        (Src::Depend, "e") => DepType::Extension,
        (Src::Depend, "x") => DepType::AutoExtension,
        (Src::Depend, "P") => DepType::PartitionPri,
        (Src::Depend, "S") => DepType::PartitionSec,
        (Src::Shdepend, "o") => DepType::Owner,
        (Src::Shdepend, "a") => DepType::Acl,
        (Src::Shdepend, "r") => DepType::Policy,
        (Src::Shdepend, "i") => DepType::InitAcl,
        (Src::Shdepend, "t") => DepType::Tablespace,
        _ => DepType::Other,
    }
}

/// İç bağımlılıklar varsayılan olarak gizlenir; `keep` (kısıta bağlı indeks gibi) olanlar kalır (spec §2.6).
pub(crate) fn is_hidden(src: Src, code: &str, keep: bool) -> bool {
    src == Src::Depend && matches!(code, "i" | "I") && !keep
}

/// Bir BFS adımında dönen bağımlı nesne satırı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepRow {
    pub key: Key,
    pub code: String,
    pub keep: bool,
    /// Yaprak: listelenir ama genişletilmez (kolon default'u düşer, kolonun kendisi düşmez).
    pub leaf: bool,
}

/// Gezinmede bulunan nesne; `depth` başlangıçtan uzaklıktır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub key: Key,
    pub src: Src,
    pub code: String,
    pub keep: bool,
    pub depth: u16,
}

pub(crate) struct Walk {
    pub found: Vec<Found>,
    /// Satır sınırı aşıldı, gezinme erken bitti.
    pub rows_cut: bool,
    /// Derinlik sınırına gelindiğinde işlenmemiş sınır kaldı.
    pub frontier_left: bool,
    /// `step` çağrı sayısı.
    pub steps: u16,
}

/// Düzey düzey (BFS) gezinir; her düzey için `step` bir kez çağrılır. Bellek içi grafla sınanabilsin diye saftır.
/// Yaprak satır `found`'a girer ama sınıra girmez; aynı nesne sonra yaprak olmayan bir satırla gelirse genişletilir
/// (yeni satır eklenmez).
pub(crate) async fn walk<F, Fut>(start: Key, max_depth: u16, max_rows: usize, mut step: F) -> Result<Walk>
where
    F: FnMut(Vec<Key>) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<StepRow>>>,
{
    // Değer: nesne genişletildi mi (yaprak olarak bulunanlar `false`).
    let mut seen: HashMap<Key, bool> = HashMap::from([(start, true)]);
    let mut frontier = vec![start];
    let mut found: Vec<Found> = Vec::new();
    let mut depth: u16 = 0;
    let mut steps: u16 = 0;
    while !frontier.is_empty() && depth < max_depth {
        depth += 1;
        steps += 1;
        let mut rows = step(std::mem::take(&mut frontier)).await?;
        // Belirlenimci olsun diye sorgu sırasına güvenilmez.
        rows.sort_by(|a, b| a.key.cmp(&b.key).then_with(|| a.code.cmp(&b.code)));
        let mut next = Vec::new();
        for r in rows {
            match seen.get(&r.key) {
                Some(true) => continue,
                Some(false) => {
                    if !r.leaf {
                        seen.insert(r.key, true);
                        next.push(r.key);
                    }
                    continue;
                }
                None => {}
            }
            if found.len() == max_rows {
                // Erken dönüşte `frontier_left` bilerek `true`: işlenmemiş nesne kaldı.
                return Ok(Walk { found, rows_cut: true, frontier_left: true, steps });
            }
            seen.insert(r.key, !r.leaf);
            if !r.leaf {
                next.push(r.key);
            }
            found.push(Found { key: r.key, src: Src::Depend, code: r.code, keep: r.keep, depth });
        }
        frontier = next;
    }
    Ok(Walk { found, rows_cut: false, frontier_left: !frontier.is_empty(), steps })
}

/// Tekilleştirme (sıra korunur, ilk satır kalır): `pg_depend` satırları anahtara, `pg_shdepend` satırları
/// (anahtar, kod) çiftine göre. Böylece aynı rol hem sahip hem yetki olarak iki satır görünebilir.
pub(crate) fn dedup(rows: impl IntoIterator<Item = Found>) -> Vec<Found> {
    let mut by_key = HashSet::new();
    let mut by_code = HashSet::new();
    rows.into_iter()
        .filter(|f| match f.src {
            Src::Depend => by_key.insert(f.key),
            Src::Shdepend => by_code.insert((f.key, f.code.clone())),
        })
        .collect()
}

/// Başka veritabanlarındaki bağımlılıklar için veritabanı başına tek özet satırı (spec §2.4).
/// `None` (bu arada silinmiş veritabanı) atılır.
pub(crate) fn summarize(datnames: Vec<Option<String>>) -> Vec<DepRow> {
    let mut counts: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for name in datnames.into_iter().flatten() {
        *counts.entry(name).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .map(|(name, n)| DepRow {
            type_label: "database".into(),
            identity: name.clone(),
            schema: None,
            deptype: DepType::Other,
            code: String::new(),
            depth: 1,
            hidden: false,
            hit: None,
            other_db: Some(name),
            count: Some(n),
        })
        .collect()
}

/// (derinlik, tür, kimlik); başka veritabanı özetleri en sonda, veritabanı adına göre.
pub(crate) fn sort_rows(rows: &mut [DepRow]) {
    rows.sort_by(|a, b| {
        a.other_db.is_some().cmp(&b.other_db.is_some()).then_with(|| match (&a.other_db, &b.other_db) {
            (Some(x), Some(y)) => x.cmp(y),
            _ => (a.depth, &a.type_label, &a.identity).cmp(&(b.depth, &b.type_label, &b.identity)),
        })
    });
}

/// Entegrasyon testi için katalog OID tablosu (`'<ad>'::regclass::oid` ile doğrulanır).
pub fn catalog_oids() -> &'static [(u32, &'static str)] {
    &cls::ALL
}

// ---- SQL ----

static DEPENDENCIES: VersionedSql = VersionedSql(&[(10, include_str!("sql/deps_dependencies.sql"))]);
/// PG 12+ varyantı üretilmiş kolonun default'unu yaprak saymaz (`attgenerated`; PG 10–11'de üretilmiş kolon yok).
static DEPENDENTS_STEP: VersionedSql = VersionedSql(&[
    (10, include_str!("sql/deps_dependents_step.pg10.sql")),
    (12, include_str!("sql/deps_dependents_step.sql")),
]);
static SHARED_DEPENDENTS: VersionedSql = VersionedSql(&[(10, include_str!("sql/deps_shared_dependents.sql"))]);
const RESOLVE_PG10: &str = include_str!("sql/deps_resolve.pg10.sql");
const RESOLVE_PG11: &str = include_str!("sql/deps_resolve.sql");

/// `DEPENDENCIES` sorgusunun `LIMIT`'i eksi bir: bu kadar satırdan fazlası kırpılmış demektir.
const DEPENDENCIES_LIMIT: usize = 5000;
/// Adım ve paylaşılan nesne sorgularının `LIMIT`'i eksi bir.
const STEP_LIMIT: usize = 20_000;

/// `{SYS}`/`{EXT}` yalnız kod sabitleriyle (arama süzgeçleri) bir kez değiştirilir.
fn fill(sql: &str) -> Arc<String> {
    Arc::new(sql.replace("{SYS}", search::SYS).replace("{EXT}", search::EXT))
}
static RESOLVE_10: LazyLock<Arc<String>> = LazyLock::new(|| fill(RESOLVE_PG10));
static RESOLVE_11: LazyLock<Arc<String>> = LazyLock::new(|| fill(RESOLVE_PG11));

/// Sürüme uygun çözüm sorgusu (PG 11'de `prokind` geldi).
pub(crate) fn resolve_sql(major: u32) -> Arc<String> {
    if major >= 11 { RESOLVE_11.clone() } else { RESOLVE_10.clone() }
}

/// Hedefin varlık denetimi; `None` denetimi atlar (subscription: yetki; rewrite/attrdef hedef olamaz).
/// `$1` nesne oid'i; kolonda `$2` int2 kolon numarası.
pub(crate) fn exists_sql(key: Key) -> Option<&'static str> {
    Some(match key.class {
        cls::CLASS if key.sub > 0 => "SELECT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = $1 AND attnum = $2 AND NOT attisdropped)",
        cls::CLASS => "SELECT EXISTS (SELECT 1 FROM pg_class WHERE oid = $1)",
        cls::PROC => "SELECT EXISTS (SELECT 1 FROM pg_proc WHERE oid = $1)",
        cls::TYPE => "SELECT EXISTS (SELECT 1 FROM pg_type WHERE oid = $1)",
        cls::NAMESPACE => "SELECT EXISTS (SELECT 1 FROM pg_namespace WHERE oid = $1)",
        cls::CONSTRAINT => "SELECT EXISTS (SELECT 1 FROM pg_constraint WHERE oid = $1)",
        cls::TRIGGER => "SELECT EXISTS (SELECT 1 FROM pg_trigger WHERE oid = $1)",
        cls::POLICY => "SELECT EXISTS (SELECT 1 FROM pg_policy WHERE oid = $1)",
        cls::EXTENSION => "SELECT EXISTS (SELECT 1 FROM pg_extension WHERE oid = $1)",
        cls::FDW => "SELECT EXISTS (SELECT 1 FROM pg_foreign_data_wrapper WHERE oid = $1)",
        cls::FOREIGN_SERVER => "SELECT EXISTS (SELECT 1 FROM pg_foreign_server WHERE oid = $1)",
        // `pg_user_mapping` süper kullanıcıya açıktır; görünüm herkese açık.
        cls::USER_MAPPING => "SELECT EXISTS (SELECT 1 FROM pg_user_mappings WHERE umid = $1)",
        cls::PUBLICATION => "SELECT EXISTS (SELECT 1 FROM pg_publication WHERE oid = $1)",
        cls::DATABASE => "SELECT EXISTS (SELECT 1 FROM pg_database WHERE oid = $1)",
        // `pg_authid` süper kullanıcıya açıktır; `pg_roles` aynı oid'leri herkese gösterir.
        cls::AUTHID => "SELECT EXISTS (SELECT 1 FROM pg_roles WHERE oid = $1)",
        cls::TABLESPACE => "SELECT EXISTS (SELECT 1 FROM pg_tablespace WHERE oid = $1)",
        _ => return None,
    })
}

fn not_found() -> Error {
    Error::NotFound("nesne".into())
}

/// Bir satırdan katalog anahtarı (`classid`, `objid`, `objsubid`).
fn key_of(r: &tokio_postgres::Row) -> Key {
    Key { class: r.get::<_, u32>("classid"), oid: r.get::<_, u32>("objid"), sub: r.get::<_, i32>("objsubid") }
}

/// Anahtarlardan sorgu dizileri `(oid[], oid[], int4[])`.
fn arrays(keys: impl Iterator<Item = Key>) -> (Vec<u32>, Vec<u32>, Vec<i32>) {
    let mut out = (Vec::new(), Vec::new(), Vec::new());
    for k in keys {
        out.0.push(k.class);
        out.1.push(k.oid);
        out.2.push(k.sub);
    }
    out
}

fn conn_of(target: DepTarget) -> (Target, Key) {
    match target {
        DepTarget::Local { db, key } => (Target::Database(db), key),
        DepTarget::Shared { key } => (Target::Maintenance, key),
    }
}

impl Catalog {
    /// Bağlantı ön denetimi; ana sürümü döndürür.
    fn deps_preflight(&self, server: Uuid) -> Result<u32> {
        if !self.mgr.is_connected(server) {
            return Err(Error::NotConnected);
        }
        Ok(PgVersion(self.mgr.info(server).ok_or(Error::NotConnected)?.version_num).major())
    }

    /// Hedef bu arada silinmişse `NotFound`.
    async fn deps_exists(&self, server: Uuid, conn: Target, key: Key) -> Result<()> {
        let Some(sql) = exists_sql(key) else { return Ok(()) };
        let params = if key.class == cls::CLASS && key.sub > 0 {
            p![key.oid, i16::try_from(key.sub).map_err(|_| not_found())?]
        } else {
            p![key.oid]
        };
        let rows = query_text(&self.mgr, server, conn, Arc::new(String::from(sql)), params).await?;
        if rows.first().is_some_and(|r| r.get::<_, bool>(0)) { Ok(()) } else { Err(not_found()) }
    }

    /// Bulunan nesneleri tek sorguyla çözer; kimliği boş (silinmiş) olanlar atlanır.
    async fn deps_resolve(&self, server: Uuid, conn: Target, major: u32, found: &[Found]) -> Result<Vec<DepRow>> {
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let (classes, oids, subs) = arrays(found.iter().map(|f| f.key));
        let rows = query_text(&self.mgr, server, conn, resolve_sql(major), p![classes, oids, subs]).await?;
        let mut db_oid = 0u32;
        // Satırlar `hit`'siz kurulur; ağaç alanları (`raws`) zincirler yüklendikten sonra eklenir.
        let mut out: Vec<DepRow> = Vec::with_capacity(rows.len());
        let mut raws: Vec<Option<RawHit>> = Vec::with_capacity(rows.len());
        for r in &rows {
            let Some(f) = usize::try_from(r.get::<_, i64>("ord")).ok().and_then(|o| o.checked_sub(1)).and_then(|i| found.get(i)) else {
                continue;
            };
            db_oid = r.get::<_, u32>("db_oid");
            let raw = lossy_opt(r, "kind").and_then(|k| search::kind_from(&k)).map(|kind| RawHit {
                kind,
                oid: r.get::<_, u32>("oid"),
                attnum: r.get::<_, i16>("attnum"),
                name: lossy(r, "name"),
                schema_oid: r.get::<_, u32>("schema_oid"),
                schema_name: lossy_opt(r, "schema_name"),
                rel_oid: r.get::<_, u32>("rel_oid"),
                rel_kind: lossy(r, "rel_kind"),
                owner: lossy_opt(r, "owner"),
                system: r.get::<_, bool>("is_system"),
            });
            out.push(DepRow {
                type_label: lossy(r, "type_label"),
                identity: lossy(r, "identity"),
                schema: lossy_opt(r, "obj_schema"),
                deptype: dep_type(f.src, &f.code),
                code: f.code.clone(),
                depth: f.depth,
                hidden: is_hidden(f.src, &f.code, f.keep),
                hit: None,
                other_db: None,
                count: None,
            });
            raws.push(raw);
        }
        let present: Vec<RawHit> = raws.iter().flatten().cloned().collect();
        let rels = search::chain_rels(&present);
        let chains = if rels.is_empty() { HashMap::new() } else { search::load_chains(self, server, db_oid, rels).await? };
        for (row, raw) in out.iter_mut().zip(&raws) {
            row.hit = raw.as_ref().map(|r| search::to_hit(server, db_oid, r, &chains));
        }
        Ok(out)
    }

    /// Hedefin dayandığı nesneler (doğrudan; `pg_depend` + `pg_shdepend`).
    pub async fn dependencies(&self, id: &NodeId) -> Result<DepResult> {
        let (server, target) = target_of(id)?;
        let major = self.deps_preflight(server)?;
        let started = std::time::Instant::now();
        let (conn, key) = conn_of(target);
        self.deps_exists(server, conn, key).await?;
        let rows = query(&self.mgr, server, conn, &DEPENDENCIES, p![key.class, key.oid, key.sub]).await?;
        let mut truncated = rows.len() > DEPENDENCIES_LIMIT;
        // Sorgu zaten tekilleştirir ve belirlenimci sıralıdır (`'d'` önce); `dedup` savunma amaçlıdır.
        let mut found = dedup(rows.iter().take(DEPENDENCIES_LIMIT).map(|r| {
            let src = if lossy(r, "src") == "s" { Src::Shdepend } else { Src::Depend };
            Found { key: key_of(r), src, code: lossy(r, "code"), keep: r.get::<_, bool>("keep"), depth: 1 }
        }));
        truncated |= found.len() > MAX_ROWS;
        found.truncate(MAX_ROWS);
        let mut out = self.deps_resolve(server, conn, major, &found).await?;
        sort_rows(&mut out);
        tracing::debug!(rows = out.len(), truncated, steps = 1u16, ms = started.elapsed().as_millis() as u64, "bağımlılıklar");
        Ok(DepResult { rows: out, truncated })
    }

    /// Hedefe dayanan nesneler; `cascade` ile düzey düzey (BFS) `DROP … CASCADE` tahmini.
    pub async fn dependents(&self, id: &NodeId, cascade: bool) -> Result<DepResult> {
        let (server, target) = target_of(id)?;
        if cascade && matches!(target, DepTarget::Shared { .. }) {
            return Err(Error::Invalid("paylaşılan nesnede CASCADE yok".into()));
        }
        let major = self.deps_preflight(server)?;
        let started = std::time::Instant::now();
        let (conn, key) = conn_of(target);
        if matches!(target, DepTarget::Shared { .. }) && key.class == cls::DATABASE {
            // Ön yüz bu çağrıyı yapmaz; savunma amaçlı boş sonuç.
            return Ok(DepResult { rows: Vec::new(), truncated: false });
        }
        self.deps_exists(server, conn, key).await?;
        let (mut out, truncated, steps) = match target {
            DepTarget::Local { .. } => {
                let step_cut = AtomicBool::new(false);
                let max_depth = if cascade { MAX_DEPTH } else { 1 };
                let w = walk(key, max_depth, MAX_ROWS, |keys: Vec<Key>| {
                    let (classes, oids, subs) = arrays(keys.into_iter());
                    let step_cut = &step_cut;
                    async move {
                        let mut rows = query(&self.mgr, server, conn, &DEPENDENTS_STEP, p![classes, oids, subs]).await?;
                        if rows.len() > STEP_LIMIT {
                            rows.truncate(STEP_LIMIT);
                            step_cut.store(true, Ordering::Relaxed);
                        }
                        Ok(rows
                            .iter()
                            .map(|r| StepRow {
                                key: key_of(r),
                                code: lossy(r, "code"),
                                keep: r.get::<_, bool>("keep"),
                                leaf: r.get::<_, bool>("leaf"),
                            })
                            .collect())
                    }
                })
                .await?;
                let truncated = w.rows_cut || step_cut.load(Ordering::Relaxed) || (cascade && w.frontier_left);
                (self.deps_resolve(server, conn, major, &w.found).await?, truncated, w.steps)
            }
            DepTarget::Shared { .. } => {
                let rows = query(&self.mgr, server, conn, &SHARED_DEPENDENTS, p![key.class, key.oid]).await?;
                let mut truncated = rows.len() > STEP_LIMIT;
                let mut local = Vec::new();
                let mut others = Vec::new();
                for r in rows.iter().take(STEP_LIMIT) {
                    if r.get::<_, bool>("local") {
                        local.push(Found { key: key_of(r), src: Src::Shdepend, code: lossy(r, "code"), keep: false, depth: 1 });
                    } else {
                        others.push(lossy_opt(r, "datname"));
                    }
                }
                // Bölümlü tablo tablespace'te hem `pg_shdepend` hem `reltablespace` ile gelebilir: (anahtar, kod) başına bir satır.
                let mut found = dedup(local);
                truncated |= found.len() > MAX_ROWS;
                found.truncate(MAX_ROWS);
                let mut out = self.deps_resolve(server, conn, major, &found).await?;
                out.extend(summarize(others));
                (out, truncated, 1)
            }
        };
        sort_rows(&mut out);
        tracing::debug!(rows = out.len(), truncated, steps, ms = started.elapsed().as_millis() as u64, "bağımlı nesneler");
        Ok(DepResult { rows: out, truncated })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::NodeId;

    const U: &str = "3f2a6d1e-8a4b-4c2e-9f00-0123456789ab";

    fn t(path: &str) -> Result<DepTarget> {
        let id = NodeId::parse(&format!("srv:{U}{path}")).unwrap();
        target_of(&id).map(|(srv, tg)| {
            assert_eq!(srv.to_string(), U);
            tg
        })
    }
    fn k(class: u32, oid: u32, sub: i32) -> Key {
        Key { class, oid, sub }
    }

    #[test]
    fn target_of_local_objects() {
        let l = |db, key| DepTarget::Local { db, key };
        assert_eq!(t("/db:1/sch:2200/tbl:40").unwrap(), l(1, k(cls::CLASS, 40, 0)));
        assert_eq!(t("/db:1/sch:2200/tbl:40/col:3").unwrap(), l(1, k(cls::CLASS, 40, 3)));
        assert_eq!(t("/db:1/sch:2200/view:40/col:1").unwrap(), l(1, k(cls::CLASS, 40, 1)));
        assert_eq!(t("/db:1/sch:2200/mv:40/col:2").unwrap(), l(1, k(cls::CLASS, 40, 2)));
        assert_eq!(t("/db:1/sch:2200/ftbl:40/col:2").unwrap(), l(1, k(cls::CLASS, 40, 2)));
        assert_eq!(t("/db:1/sch:2200/tbl:30/tbl:50/col:2").unwrap(), l(1, k(cls::CLASS, 50, 2)));
        assert_eq!(t("/db:1/sch:2200/tbl:40/col:-1").unwrap(), l(1, k(cls::CLASS, 40, -1)));
        assert_eq!(t("/db:1/fdw:7/fsrv:9").unwrap(), l(1, k(cls::FOREIGN_SERVER, 9, 0)));
        let cases = [
            ("/db:1/sch:2200", cls::NAMESPACE, 2200),
            ("/db:1/sch:2200/tbl:40", cls::CLASS, 40),
            ("/db:1/sch:2200/view:41", cls::CLASS, 41),
            ("/db:1/sch:2200/mv:42", cls::CLASS, 42),
            ("/db:1/sch:2200/seq:43", cls::CLASS, 43),
            ("/db:1/sch:2200/tbl:40/idx:44", cls::CLASS, 44),
            ("/db:1/sch:2200/ftbl:45", cls::CLASS, 45),
            ("/db:1/sch:2200/fn:46", cls::PROC, 46),
            ("/db:1/sch:2200/proc:47", cls::PROC, 47),
            ("/db:1/sch:2200/tfn:48", cls::PROC, 48),
            ("/db:1/sch:2200/typ:49", cls::TYPE, 49),
            ("/db:1/sch:2200/dom:50", cls::TYPE, 50),
            ("/db:1/sch:2200/tbl:40/con:51", cls::CONSTRAINT, 51),
            ("/db:1/sch:2200/tbl:40/trg:52", cls::TRIGGER, 52),
            ("/db:1/sch:2200/tbl:40/pol:53", cls::POLICY, 53),
            ("/db:1/ext:54", cls::EXTENSION, 54),
            ("/db:1/fdw:55", cls::FDW, 55),
            ("/db:1/fdw:55/fsrv:56/um:57", cls::USER_MAPPING, 57),
            ("/db:1/pub:58", cls::PUBLICATION, 58),
            ("/db:1/sub:59", cls::SUBSCRIPTION, 59),
        ];
        for (p, class, oid) in cases {
            assert_eq!(t(p).unwrap(), l(1, k(class, oid, 0)), "{p}");
        }
    }

    #[test]
    fn target_of_shared_objects() {
        let s = |class, oid| DepTarget::Shared { key: k(class, oid, 0) };
        assert_eq!(t("/db:5").unwrap(), s(cls::DATABASE, 5));
        assert_eq!(t("/role:10").unwrap(), s(cls::AUTHID, 10));
        assert_eq!(t("/ts:11").unwrap(), s(cls::TABLESPACE, 11));
    }

    #[test]
    fn target_of_invalid() {
        for p in ["", "/dbs", "/db:1/schemas", "/db:1/sch:2200/tbl:40/columns"] {
            assert!(matches!(t(p), Err(Error::Invalid(_))), "{p}");
        }
        // veritabanı yoksa yerel hedef çözülemez
        assert!(matches!(t("/sch:2200"), Err(Error::Invalid(_))));
        // üst tablosu olmayan kolon
        assert!(matches!(t("/db:1/col:3"), Err(Error::Invalid(_))));
        for id in ["grp:x", ""] {
            assert!(matches!(target_of(&NodeId::parse(id).unwrap()), Err(Error::Invalid(_))), "{id}");
        }
    }

    #[test]
    fn dep_type_table() {
        use DepType::*;
        use Src::*;
        let rows = [
            (Depend, "n", Normal),
            (Depend, "a", Auto),
            (Depend, "i", Internal),
            (Depend, "I", InternalAuto),
            (Depend, "e", Extension),
            (Depend, "x", AutoExtension),
            (Depend, "P", PartitionPri),
            (Depend, "S", PartitionSec),
            (Shdepend, "o", Owner),
            (Shdepend, "a", Acl),
            (Shdepend, "r", Policy),
            (Shdepend, "i", InitAcl),
            (Shdepend, "t", Tablespace),
            (Depend, "o", Other),
            (Shdepend, "n", Other),
            (Depend, "zz", Other),
            (Shdepend, "", Other),
        ];
        for (src, code, want) in rows {
            assert_eq!(dep_type(src, code), want, "{src:?} {code}");
        }
    }

    #[test]
    fn hidden_rule() {
        assert!(is_hidden(Src::Depend, "i", false));
        assert!(is_hidden(Src::Depend, "I", false));
        assert!(!is_hidden(Src::Depend, "i", true));
        assert!(!is_hidden(Src::Shdepend, "i", false));
        assert!(!is_hidden(Src::Depend, "a", false));
    }

    #[test]
    fn dep_row_serializes_camel_case() {
        let row = DepRow {
            type_label: "table".into(),
            identity: "public.t".into(),
            schema: Some("public".into()),
            deptype: DepType::PartitionPri,
            code: "P".into(),
            depth: 1,
            hidden: false,
            hit: None,
            other_db: Some("db2".into()),
            count: Some(3),
        };
        let v = serde_json::to_value(&row).unwrap();
        assert_eq!(v["typeLabel"], "table");
        assert_eq!(v["otherDb"], "db2");
        assert_eq!(v["deptype"], "partitionPri");
        assert_eq!(v["count"], 3);
        let r = serde_json::to_value(DepResult { rows: vec![], truncated: true }).unwrap();
        assert_eq!(r["truncated"], true);
    }

    // ---- walk / summarize / sort_rows ----

    use std::cell::Cell;
    use std::collections::HashMap;

    type Graph = HashMap<Key, Vec<(Key, &'static str)>>;

    fn kk(n: u32) -> Key {
        k(cls::CLASS, n, 0)
    }
    fn graph(edges: &[(u32, u32)]) -> Graph {
        let mut g = Graph::new();
        for (from, to) in edges {
            g.entry(kk(*from)).or_default().push((kk(*to), "n"));
        }
        g
    }
    async fn run(g: &Graph, start: u32, max_depth: u16, max_rows: usize, rev: bool) -> (Walk, usize) {
        let calls = Cell::new(0usize);
        let w = walk(kk(start), max_depth, max_rows, |keys: Vec<Key>| {
            calls.set(calls.get() + 1);
            let mut rows: Vec<StepRow> = keys
                .iter()
                .flat_map(|key| g.get(key).cloned().unwrap_or_default())
                // Test grafında `"leaf"` kodu yaprak kenarı demektir.
                .map(|(key, c)| StepRow { key, code: c.into(), keep: false, leaf: c == "leaf" })
                .collect();
            if rev {
                rows.reverse();
            }
            async move { Ok(rows) }
        })
        .await
        .unwrap();
        (w, calls.get())
    }
    fn depths(w: &Walk) -> Vec<(u32, u16)> {
        w.found.iter().map(|f| (f.key.oid, f.depth)).collect()
    }

    #[tokio::test]
    async fn walk_chain_direct_and_cascade() {
        let g = graph(&[(1, 2), (2, 3)]);
        let (w, _) = run(&g, 1, 1, 100, false).await;
        assert_eq!(depths(&w), vec![(2, 1)]);
        assert!(w.frontier_left && !w.rows_cut);
        let (w, calls) = run(&g, 1, MAX_DEPTH, 100, false).await;
        assert_eq!(depths(&w), vec![(2, 1), (3, 2)]);
        assert!(!w.frontier_left && !w.rows_cut);
        assert_eq!((w.steps, calls), (3, 3));
        assert!(w.found.iter().all(|f| f.src == Src::Depend));
    }

    #[tokio::test]
    async fn walk_diamond_visits_once() {
        let g = graph(&[(1, 2), (1, 3), (2, 4), (3, 4)]);
        let (w, _) = run(&g, 1, MAX_DEPTH, 100, false).await;
        assert_eq!(w.found.iter().filter(|f| f.key.oid == 4).count(), 1);
        assert_eq!(w.found.iter().find(|f| f.key.oid == 4).unwrap().depth, 2);
    }

    #[tokio::test]
    async fn walk_cycle_terminates() {
        let g = graph(&[(1, 2), (2, 1)]);
        let (w, _) = run(&g, 1, MAX_DEPTH, 100, false).await;
        assert_eq!(depths(&w), vec![(2, 1)]);
        assert!(!w.frontier_left);
    }

    #[tokio::test]
    async fn walk_depth_limit() {
        let edges: Vec<(u32, u32)> = (1..40).map(|i| (i, i + 1)).collect();
        let g = graph(&edges);
        let (w, _) = run(&g, 1, 32, 1000, false).await;
        assert_eq!(w.found.len(), 32);
        assert!(w.frontier_left && !w.rows_cut);
    }

    #[tokio::test]
    async fn walk_row_limit() {
        let g = graph(&[(1, 2), (1, 3), (1, 4), (1, 5), (1, 6)]);
        let (w, _) = run(&g, 1, 1, 3, false).await;
        assert_eq!(w.found.len(), 3);
        assert!(w.rows_cut);
        assert_eq!(w.steps, 1);
    }

    #[tokio::test]
    async fn walk_orders_by_key() {
        let g = graph(&[(1, 5), (1, 3), (1, 4)]);
        for rev in [false, true] {
            let (w, _) = run(&g, 1, 1, 100, rev).await;
            assert_eq!(depths(&w), vec![(3, 1), (4, 1), (5, 1)]);
        }
    }

    #[tokio::test]
    async fn walk_leaf_is_listed_but_not_expanded() {
        // 1 → 2 yaprak (kolon default'u), 2 → 3: 3 gelmemeli.
        let mut g = graph(&[(2, 3)]);
        g.entry(kk(1)).or_default().push((kk(2), "leaf"));
        let (w, calls) = run(&g, 1, MAX_DEPTH, 100, false).await;
        assert_eq!(depths(&w), vec![(2, 1)]);
        assert!(!w.frontier_left && !w.rows_cut);
        assert_eq!((w.steps, calls), (1, 1), "yaprak sınıra girmemeli");
    }

    #[tokio::test]
    async fn walk_leaf_upgraded_by_later_real_edge() {
        // 1 → 2 yaprak, 1 → 4 → 2 gerçek: 2 bir kez listelenir (derinlik 1) ama genişletilir, 3 derinlik 3'te gelir.
        let mut g = graph(&[(1, 4), (4, 2), (2, 3)]);
        g.entry(kk(1)).or_default().push((kk(2), "leaf"));
        let (w, _) = run(&g, 1, MAX_DEPTH, 100, false).await;
        assert_eq!(depths(&w), vec![(2, 1), (4, 1), (3, 3)]);
        // Aynı düzeyde hem yaprak hem gerçek satır: tek satır, genişletilir.
        let mut g = graph(&[(1, 2), (2, 3)]);
        g.entry(kk(1)).or_default().push((kk(2), "leaf"));
        for rev in [false, true] {
            let (w, _) = run(&g, 1, MAX_DEPTH, 100, rev).await;
            assert_eq!(depths(&w), vec![(2, 1), (3, 2)], "rev={rev}");
        }
    }

    #[test]
    fn dedup_rules() {
        let f = |src, oid, code: &str| Found { key: kk(oid), src, code: code.into(), keep: false, depth: 1 };
        let rows = vec![
            f(Src::Depend, 1, "n"),
            f(Src::Depend, 1, "a"),
            f(Src::Shdepend, 2, "o"),
            f(Src::Shdepend, 2, "a"),
            f(Src::Shdepend, 2, "o"),
            f(Src::Depend, 3, "n"),
        ];
        let got: Vec<(u32, String)> = dedup(rows).into_iter().map(|x| (x.key.oid, x.code)).collect();
        let want: Vec<(u32, String)> = [(1, "n"), (2, "o"), (2, "a"), (3, "n")].iter().map(|(o, c)| (*o, (*c).to_string())).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn step_sql_per_version() {
        let pg10 = DEPENDENTS_STEP.pick(PgVersion(100_000));
        let pg11 = DEPENDENTS_STEP.pick(PgVersion(110_000));
        let pg12 = DEPENDENTS_STEP.pick(PgVersion(120_000));
        assert_eq!(pg10, pg11);
        assert!(!pg10.contains("attgenerated") && pg12.contains("attgenerated"));
        assert_eq!(DEPENDENTS_STEP.pick(PgVersion(180_000)), pg12);
        for sql in [pg10, pg12, DEPENDENCIES.0[0].1] {
            assert!(sql.contains("GROUP BY") && sql.contains("bool_or("), "tekilleştirme sorguda");
        }
        for sql in [pg10, pg12] {
            assert!(sql.contains("bool_and(s.leaf) AS leaf") && sql.contains("LIMIT 20001"));
        }
    }

    #[tokio::test]
    async fn walk_propagates_step_error() {
        let r = walk(kk(1), 5, 10, |_| async { Err::<Vec<StepRow>, _>(Error::Invalid("x".into())) }).await;
        assert!(matches!(r, Err(Error::Invalid(_))));
    }

    #[test]
    fn summarize_groups_by_database() {
        let rows = summarize(vec![Some("b".into()), Some("a".into()), Some("b".into()), None]);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].identity.as_str(), rows[0].count), ("a", Some(1)));
        assert_eq!((rows[1].identity.as_str(), rows[1].count), ("b", Some(2)));
        let r = &rows[1];
        assert_eq!(r.type_label, "database");
        assert_eq!(r.other_db.as_deref(), Some("b"));
        assert_eq!((r.schema.clone(), r.deptype, r.code.as_str(), r.depth, r.hidden), (None, DepType::Other, "", 1, false));
        assert!(r.hit.is_none());
    }

    fn row(depth: u16, label: &str, identity: &str) -> DepRow {
        DepRow {
            type_label: label.into(),
            identity: identity.into(),
            schema: None,
            deptype: DepType::Normal,
            code: "n".into(),
            depth,
            hidden: false,
            hit: None,
            other_db: None,
            count: None,
        }
    }

    #[test]
    fn sort_rows_order() {
        let mut rows = summarize(vec![Some("zdb".into()), Some("adb".into())]);
        rows.extend([row(2, "a", "x"), row(1, "view", "b"), row(1, "table", "z"), row(1, "table", "a")]);
        sort_rows(&mut rows);
        let ids: Vec<&str> = rows.iter().map(|r| r.identity.as_str()).collect();
        assert_eq!(ids, ["a", "z", "b", "x", "adb", "zdb"]);
    }

    // ---- SQL metinleri / varlık denetimi / akış ön denetimleri ----

    #[test]
    fn resolve_sql_per_version() {
        let pg10 = resolve_sql(10);
        assert!(pg10.contains("proisagg") && !pg10.contains("prokind"), "PG10 fonksiyon süzgeci");
        let pg16 = resolve_sql(16);
        assert!(pg16.contains("prokind") && !pg16.contains("proisagg"), "PG11+ fonksiyon süzgeci");
        assert!(resolve_sql(11).contains("prokind"));
        for sql in [&pg10, &pg16] {
            assert!(!sql.contains("{SYS}") && !sql.contains("{EXT}"), "yer tutucular değiştirilmiş olmalı");
            assert!(sql.contains("n.nspname IN ('pg_catalog', 'information_schema')"));
            for n in 1..=3 {
                assert!(sql.contains(&format!("${n}")), "${n}");
            }
            for n in 4..=9 {
                assert!(!sql.contains(&format!("${n}")), "${n} olmamalı");
            }
        }
    }

    #[test]
    fn pin_rows_filtered_everywhere() {
        for sql in [DEPENDENCIES.0[0].1, DEPENDENTS_STEP.0[0].1, DEPENDENTS_STEP.0[1].1, SHARED_DEPENDENTS.0[0].1] {
            assert!(sql.contains("deptype <> 'p'"));
        }
        // bağımlılıklar hem pg_depend hem pg_shdepend'de süzer
        assert_eq!(DEPENDENCIES.0[0].1.matches("deptype <> 'p'").count(), 2);
    }

    #[test]
    fn exists_sql_table() {
        assert_eq!(exists_sql(k(cls::SUBSCRIPTION, 1, 0)), None);
        assert_eq!(exists_sql(k(cls::REWRITE, 1, 0)), None);
        assert_eq!(exists_sql(k(cls::ATTRDEF, 1, 0)), None);
        let col = exists_sql(k(cls::CLASS, 1, 3)).unwrap();
        assert!(col.contains("pg_attribute") && col.contains("attnum = $2") && col.contains("NOT attisdropped"));
        assert!(exists_sql(k(cls::CLASS, 1, 0)).unwrap().contains("FROM pg_class WHERE oid = $1"));
        assert!(exists_sql(k(cls::USER_MAPPING, 1, 0)).unwrap().contains("pg_user_mappings WHERE umid = $1"));
        assert!(exists_sql(k(cls::AUTHID, 1, 0)).unwrap().contains("pg_roles WHERE oid = $1"));
        for (class, name) in cls::ALL {
            let sql = exists_sql(k(class, 1, 0));
            match class {
                cls::SUBSCRIPTION | cls::REWRITE | cls::ATTRDEF => assert_eq!(sql, None, "{name}"),
                cls::USER_MAPPING | cls::AUTHID => assert!(sql.is_some(), "{name}"),
                _ => assert!(sql.unwrap().contains(&format!("FROM {name} WHERE oid = $1")), "{name}"),
            }
        }
        for (class, _) in cls::ALL {
            if let Some(sql) = exists_sql(k(class, 1, 0)) {
                assert!(!sql.contains("$2"), "kolon dışı denetim tek parametreli");
            }
        }
    }

    #[test]
    fn catalog_oids_lists_all() {
        assert_eq!(catalog_oids().len(), 18);
        assert!(catalog_oids().contains(&(1259, "pg_class")));
    }

    fn offline() -> crate::Catalog {
        use pgt_core::connection::ConnectionManager;
        use pgt_core::registry::Registry;
        use std::sync::{Arc, RwLock};
        crate::Catalog::new(Arc::new(ConnectionManager::new()), Arc::new(RwLock::new(Registry::unavailable("servers.json"))))
    }
    fn node(path: &str) -> NodeId {
        NodeId::parse(&format!("srv:{U}{path}")).unwrap()
    }

    #[tokio::test]
    async fn shared_cascade_rejected_before_connection() {
        let cat = offline();
        for p in ["/role:10", "/ts:11", "/db:5"] {
            assert!(matches!(cat.dependents(&node(p), true).await, Err(Error::Invalid(_))), "{p}");
            assert!(matches!(cat.dependents(&node(p), false).await, Err(Error::NotConnected)), "{p}");
            assert!(matches!(cat.dependencies(&node(p)).await, Err(Error::NotConnected)), "{p}");
        }
    }

    #[test]
    fn futures_are_send() {
        // Tauri komutları `Send` gelecek ister (adım bayrağı bu yüzden `Cell` değil `AtomicBool`).
        fn send<T: Send>(_: &T) {}
        let cat = offline();
        let id = node("/db:1/sch:2200/tbl:40");
        send(&cat.dependents(&id, true));
        send(&cat.dependencies(&id));
    }

    #[tokio::test]
    async fn local_target_needs_connection() {
        let cat = offline();
        let id = node("/db:1/sch:2200/tbl:40");
        for cascade in [false, true] {
            assert!(matches!(cat.dependents(&id, cascade).await, Err(Error::NotConnected)));
        }
        assert!(matches!(cat.dependencies(&id).await, Err(Error::NotConnected)));
        assert!(matches!(cat.dependencies(&node("/db:1/schemas")).await, Err(Error::Invalid(_))));
    }
}
