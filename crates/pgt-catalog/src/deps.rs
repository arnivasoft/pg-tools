//! Bağımlılıklar / Bağımlı nesneler: türler, katalog OID'leri, düğüm → hedef eşlemesi ve tür/gizleme kuralları.

use serde::Serialize;
use ts_rs::TS;
use uuid::Uuid;

use crate::node::{NodeId, Seg};
use crate::search::SearchHit;
use crate::{Error, Result};

/// Doğrudan görünümde tek adım; CASCADE görünümünde en çok bu kadar derinlik.
#[allow(dead_code)] // Task 3
pub const MAX_DEPTH: u16 = 32;
/// Bir sonuçtaki en çok tam satır sayısı.
#[allow(dead_code)] // Task 3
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
#[allow(dead_code)] // Task 3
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
#[allow(dead_code)] // Task 3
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
#[allow(dead_code)] // Task 3
pub(crate) enum Src {
    Depend,
    Shdepend,
}

/// Kaynak + ham deptype kodu → tür (spec §2.2). Bilinmeyen kod çökmez, `Other` olur.
#[allow(dead_code)] // Task 3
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
#[allow(dead_code)] // Task 3
pub(crate) fn is_hidden(src: Src, code: &str, keep: bool) -> bool {
    src == Src::Depend && matches!(code, "i" | "I") && !keep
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
}
