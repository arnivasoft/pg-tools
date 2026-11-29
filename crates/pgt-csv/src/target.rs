//! Hedef tablo ve ek bayraklar (`csv_target`; Plan 33a Karar 11; spec §3.5).
//!
//! Kaynak `pgt_ddl::data::load_source` ile, ek bayraklar `sql/csv_target_extra.sql` ile **aynı** `mgr.run`
//! kapanışında, yani havuzdaki tek katalog bağlantısında okunur (DataManager `source` kalıbı). `locked` ve
//! `production` registry'den gelir. Yalnız `r`/`p` ve sistem şeması dışı tablolar kabul edilir; bu iki kural dışa
//! aktarmada da geçerlidir (B5). Bu dosya günlük yazmaz (Karar 19); komut satırını yönetici (`lib.rs`) yazar.

use std::sync::PoisonError;

use pgt_core::connection::Target;
use pgt_ddl::data::model::{DataSource, ReadOnlyReason, RelKind};
use pgt_ddl::data::source::load_source;
use pgt_ddl::{ObjectKind, ObjectRef};
use uuid::Uuid;

use crate::CsvManager;
use crate::error::CsvError;

/// `r`/`p` dışı kaynak (görünüm, MV, yabancı tablo ya da tablo olmayan nesne).
pub const CSV_ONLY_TABLE_MSG: &str = "CSV yalnız tabloya içe aktarılabilir.";
/// Sistem şemasındaki tablo (`pg_catalog`, `information_schema`, `pg_toast*`).
pub const SYSTEM_TABLE_MSG: &str = "Sistem şemasındaki tablolar CSV ile aktarılamaz.";

const EXTRA_SQL: &str = include_str!("sql/csv_target_extra.sql");

/// `CsvTarget`'a girmeyen iç bayraklar da dahil ek bilgiler. `has_triggers`/`has_rules` yalnız plan notları içindir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TargetExtra {
    pub rls_active: bool,
    pub can_truncate: bool,
    pub has_triggers: bool,
    pub has_rules: bool,
}

/// Registry'deki koruma bayrakları.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ServerGuard {
    pub locked: bool,
    pub production: bool,
}

/// `load_source`'a verilecek başvuru. Bölüm ve yabancı tablo `Table` olarak yüklenir (`relkind` sonra denetlenir);
/// tablo türü olmayan nesne `None`.
fn lookup_ref(object: ObjectRef) -> Option<ObjectRef> {
    match object.kind {
        ObjectKind::Table | ObjectKind::Partition | ObjectKind::ForeignTable => {
            Some(ObjectRef { kind: ObjectKind::Table, oid: object.oid })
        }
        ObjectKind::View | ObjectKind::MaterializedView => Some(object),
        _ => None,
    }
}

fn reject(message: &'static str) -> CsvError {
    CsvError::InvalidRequest { path: "object".into(), message: message.into() }
}

/// `load_source` hatası. `Invalid` yalnız görüntülenemeyen nesnede gelir: `Table` türüyle gönderilen ama relkind'i
/// r/p/v/m/f olmayan oid (sequence, indeks, bileşik tip…). Spec §3.5 gereği `invalid_request` (`object`) +
/// `CSV_ONLY_TABLE_MSG` olur; diğer hatalar (ör. `not_found`) olduğu gibi geçer.
fn source_error(e: pgt_core::Error) -> CsvError {
    match e {
        pgt_core::Error::Invalid(_) => reject(CSV_ONLY_TABLE_MSG),
        other => CsvError::Core(other),
    }
}

/// Saf: CSV hedefi olabilir mi (Karar 11). Önce tür, sonra sistem şeması.
pub(crate) fn check_target(src: &DataSource) -> Result<(), CsvError> {
    if !matches!(src.relkind, RelKind::Table | RelKind::Partitioned) {
        return Err(reject(CSV_ONLY_TABLE_MSG));
    }
    if src.read_only_reason == Some(ReadOnlyReason::SystemObject) {
        return Err(reject(SYSTEM_TABLE_MSG));
    }
    Ok(())
}

impl CsvManager {
    /// Kayıtsız sunucu → `unknown_server`.
    pub(crate) fn guard(&self, server: Uuid) -> Result<ServerGuard, CsvError> {
        let registry = self.registry.read().unwrap_or_else(PoisonError::into_inner);
        let config = registry.get(server).ok_or(pgt_core::Error::UnknownServer(server))?;
        Ok(ServerGuard { locked: config.read_only_lock, production: config.is_production() })
    }

    /// Kaynak + ek bayraklar tek havuz bağlantısında; `locked` registry'den. Tablo olmayan ve sistem şemasındaki
    /// kaynak `invalid_request` (`object`), var olmayan oid `not_found` olur.
    pub(crate) async fn load_target(
        &self,
        server: Uuid,
        db_oid: u32,
        object: ObjectRef,
    ) -> Result<(DataSource, TargetExtra), CsvError> {
        let guard = self.guard(server)?;
        let lookup = lookup_ref(object).ok_or_else(|| reject(CSV_ONLY_TABLE_MSG))?;
        let loaded = self
            .mgr
            .run(server, Target::Database(db_oid), move |c| async move {
                let src = match load_source(&c.client, lookup, c.version_num() / 10_000).await {
                    Ok(src) => src,
                    Err(e) => return Ok(Err(e)),
                };
                let row = c.client.query_opt(EXTRA_SQL, &[&lookup.oid]).await?;
                Ok(Ok((src, row)))
            })
            .await?
            .map_err(source_error)?;
        let (mut src, row) = loaded;
        // Kaynak iki sorgu arasında silindiyse ek satır yoktur.
        let row = row.ok_or_else(|| pgt_core::Error::NotFound("veri kaynağı".to_string()))?;
        src.object = object;
        src.locked = guard.locked;
        check_target(&src)?;
        let extra = TargetExtra {
            rls_active: row.get("rls_active"),
            can_truncate: row.get("can_truncate"),
            has_triggers: row.get("has_triggers"),
            has_rules: row.get("has_rules"),
        };
        Ok((src, extra))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::tests::source;
    use pgt_core::ErrorPayload;

    #[test]
    fn lookup_ref_normalizes_kinds() {
        let r = |kind| ObjectRef { kind, oid: 7 };
        for kind in [ObjectKind::Table, ObjectKind::Partition, ObjectKind::ForeignTable] {
            assert_eq!(lookup_ref(r(kind)), Some(r(ObjectKind::Table)));
        }
        for kind in [ObjectKind::View, ObjectKind::MaterializedView] {
            assert_eq!(lookup_ref(r(kind)), Some(r(kind)));
        }
        for kind in [ObjectKind::Schema, ObjectKind::Sequence, ObjectKind::Index, ObjectKind::Function] {
            assert_eq!(lookup_ref(r(kind)), None);
        }
    }

    #[test]
    fn non_viewable_source_is_csv_only_table() {
        let p = ErrorPayload::from(source_error(pgt_core::Error::Invalid(pgt_ddl::data::source::NOT_VIEWABLE.into())));
        assert_eq!((p.code.as_str(), p.detail.as_deref(), p.message.as_str()), ("invalid_request", Some("object"), CSV_ONLY_TABLE_MSG));
        let p = ErrorPayload::from(source_error(pgt_core::Error::NotFound("veri kaynağı".into())));
        assert_eq!(p.code, "not_found");
    }

    #[test]
    fn check_target_rules() {
        let mut src = source(vec![]);
        for kind in [RelKind::Table, RelKind::Partitioned] {
            src.relkind = kind;
            assert!(check_target(&src).is_ok());
        }
        for kind in [RelKind::View, RelKind::MatView, RelKind::Foreign] {
            src.relkind = kind;
            src.read_only_reason = Some(ReadOnlyReason::UnsupportedKind);
            let p = ErrorPayload::from(check_target(&src).unwrap_err());
            assert_eq!((p.code.as_str(), p.detail.as_deref(), p.message.as_str()), ("invalid_request", Some("object"), CSV_ONLY_TABLE_MSG));
        }
        src.relkind = RelKind::Table;
        src.read_only_reason = Some(ReadOnlyReason::SystemObject);
        let p = ErrorPayload::from(check_target(&src).unwrap_err());
        assert_eq!((p.detail.as_deref(), p.message.as_str()), (Some("object"), SYSTEM_TABLE_MSG));
        // Anahtarsız ya da yetkisiz tablo CSV hedefi olabilir (PG yine denetler).
        for reason in [ReadOnlyReason::NoKey, ReadOnlyReason::NoPrivilege] {
            src.read_only_reason = Some(reason);
            assert!(check_target(&src).is_ok());
        }
    }
}
