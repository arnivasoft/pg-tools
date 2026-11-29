//! İçe aktarma planı (`csv_import_plan`; Plan 33a Karar 13; Task 5).
//!
//! `build_plan` saftır: istek doğrulaması (`validate_import`), ifadeler, risk ve sabit sıralı notlar. Plan kilitli
//! sunucuda da üretilir (katalog bağlantısı); kilit yalnız başlatmayı reddeder. Not metinleri sabittir; kolon adı
//! yalnız ön yüze gider. Bu dosya günlük yazmaz (Karar 19); komut satırını yönetici (`lib.rs`) yazar.

use std::path::Path;

use pgt_ddl::Risk;
use pgt_ddl::data::model::{DataSource, Identity};
use uuid::Uuid;

use crate::CsvManager;
use crate::error::CsvError;
use crate::inspect::probe_field_count;
use crate::model::{CsvImportRequest, CsvPlan};
use crate::sql::{copy_from_sql, import_columns, truncate_sql};
use crate::target::TargetExtra;
use crate::validate::{validate_format, validate_import};

/// Kolon adı yer tutucusu (`{ad}`).
const NAME: &str = "{ad}";
/// NOT NULL + varsayılansız + kimliksiz + eşlenmemiş kolon (kolon başına bir not; uyarıdır, engellemez).
pub const NOTE_NOT_NULL_UNMAPPED: &str = "NOT NULL ve varsayılansız kolon eşlenmedi: {ad}";
/// `GENERATED ALWAYS` kimlik kolonu eşlendi (kolon başına bir not).
pub const NOTE_IDENTITY_ALWAYS: &str =
    "GENERATED ALWAYS kimlik kolonuna ({ad}) değer yazılıyor; sequence ilerlemez, sonraki INSERT'ler çakışabilir.";
/// Tabloda tetikleyici ya da kural var.
pub const NOTE_TRIGGERS: &str = "Tetikleyiciler çalışır, kurallar (RULE) çalışmaz.";
/// RLS etkin ve rol atlamıyor (yükleme 0A000 ile reddedilecek).
pub const NOTE_RLS: &str = "Tabloda satır düzeyi güvenlik (RLS) etkin; COPY ile yükleme sunucuca reddedilecek.";
/// `truncate && !can_truncate`.
pub const NOTE_NO_TRUNCATE_PRIV: &str = "TRUNCATE yetkiniz yok; boşaltma başarısız olur.";
/// `truncate`.
pub const NOTE_TRUNCATE_LOCK: &str =
    "TRUNCATE tabloyu yükleme bitene dek ACCESS EXCLUSIVE kilitler; okuyucular da bekler.";
/// Her zaman.
pub const NOTE_SINGLE_TX: &str = "Yükleme tek transaction'dır; büyük dosyada WAL büyür.";

/// Saf plan. Alan hatası varsa `statements = []`, `risk = Safe`, `notes = []`. Notların sırası sabittir (Karar 13):
/// NOT NULL eşlenmemiş (attnum sırası) → ALWAYS kimlik (attnum sırası) → tetikleyici → RLS → TRUNCATE yetkisi →
/// TRUNCATE kilidi → tek transaction.
pub(crate) fn build_plan(req: &CsvImportRequest, src: &DataSource, extra: &TargetExtra, k: Option<u32>) -> CsvPlan {
    let errors = validate_import(req, src, k);
    if !errors.is_empty() {
        return CsvPlan { statements: Vec::new(), risk: Risk::Safe, notes: Vec::new(), errors };
    }
    let (_, names) = import_columns(&req.mapping);
    let mut statements = Vec::with_capacity(2);
    if req.truncate {
        statements.push(truncate_sql(src));
    }
    statements.push(copy_from_sql(src, &names, &req.format));

    let mut cols: Vec<_> = src.columns.iter().collect();
    cols.sort_by_key(|c| c.attnum);
    let mapped = |name: &str| names.contains(&name);
    // `!generated` Karar 13 metninde yoktur ama gereklidir (§13.7): üretilmiş kolon eşlenemez (`MAPPING_GENERATED_MSG`)
    // ve değerini her zaman ifadesinden alır; NOT NULL üretilmiş kolon için "eşlenmedi" notu yanlış uyarı olurdu.
    let mut notes: Vec<String> = cols
        .iter()
        .filter(|c| {
            c.not_null && !c.has_default && c.identity == Identity::None && !c.generated && !mapped(&c.name)
        })
        .map(|c| NOTE_NOT_NULL_UNMAPPED.replace(NAME, &c.name))
        .collect();
    notes.extend(
        cols.iter()
            .filter(|c| c.identity == Identity::Always && mapped(&c.name))
            .map(|c| NOTE_IDENTITY_ALWAYS.replace(NAME, &c.name)),
    );
    let flags = [
        (extra.has_triggers || extra.has_rules, NOTE_TRIGGERS),
        (extra.rls_active, NOTE_RLS),
        (req.truncate && !extra.can_truncate, NOTE_NO_TRUNCATE_PRIV),
        (req.truncate, NOTE_TRUNCATE_LOCK),
        (true, NOTE_SINGLE_TX),
    ];
    notes.extend(flags.into_iter().filter(|(on, _)| *on).map(|(_, n)| n.to_string()));

    let risk = if req.truncate { Risk::Destructive } else { Risk::Safe };
    CsvPlan { statements, risk, notes, errors }
}

fn errors_only(errors: Vec<pgt_ddl::FieldError>) -> CsvPlan {
    CsvPlan { statements: Vec::new(), risk: Risk::Safe, notes: Vec::new(), errors }
}

impl CsvManager {
    /// Plan sırası (Karar 13): kayıtsız sunucu → `validate_format` (hata → yalnız `errors`) → kaynak + `fingerprint`
    /// (fark → `plan_changed`) → `probe_field_count` (yalnız mutlak yolda; göreli yol `validate_import`'ta alan
    /// hatasıdır) → `build_plan`. Alan hataları komut hatası değildir.
    pub(crate) async fn import_plan_inner(
        &self,
        server: Uuid,
        db_oid: u32,
        req: &CsvImportRequest,
    ) -> Result<CsvPlan, CsvError> {
        self.guard(server)?;
        let format_errors = validate_format(&req.format);
        if !format_errors.is_empty() {
            return Ok(errors_only(format_errors));
        }
        let (src, extra) = self.load_target(server, db_oid, req.object).await?;
        if src.fingerprint != req.fingerprint {
            return Err(CsvError::PlanChanged);
        }
        let path = Path::new(&req.path);
        let k = if path.is_absolute() { probe_field_count(path, &req.format).await? } else { None };
        Ok(build_plan(req, &src, &extra, k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pgt_ddl::data::model::DataColumn;
    use pgt_ddl::{ObjectKind, ObjectRef};

    use crate::model::{CsvFormat, FileStamp};
    use crate::validate::tests::{col, source};

    fn nn(attnum: i16, name: &str, has_default: bool, identity: Identity) -> DataColumn {
        DataColumn { not_null: true, has_default, identity, ..col(attnum, name, true, false) }
    }

    /// `id` (NOT NULL), `ad`, `zorunlu` (NOT NULL, varsayılansız), `kimlik` (ALWAYS), `bd` (BY DEFAULT),
    /// `vars` (NOT NULL + varsayılan), `g` (üretilmiş NOT NULL).
    fn src() -> DataSource {
        let mut g = col(7, "g", false, true);
        g.not_null = true;
        source(vec![
            nn(1, "id", false, Identity::None),
            col(2, "ad", true, false),
            nn(3, "zorunlu", false, Identity::None),
            nn(4, "kimlik", false, Identity::Always),
            nn(5, "bd", false, Identity::ByDefault),
            nn(6, "vars", true, Identity::None),
            g,
        ])
    }

    fn extra() -> TargetExtra {
        TargetExtra { rls_active: false, can_truncate: true, has_triggers: false, has_rules: false }
    }

    fn req(mapping: &[Option<&str>], truncate: bool) -> CsvImportRequest {
        CsvImportRequest {
            path: if cfg!(windows) { "C:/veri/a.csv".into() } else { "/veri/a.csv".into() },
            file_stamp: FileStamp { size: 1, modified_ms: 1 },
            object: ObjectRef { kind: ObjectKind::Table, oid: 1 },
            fingerprint: "0".repeat(16),
            format: CsvFormat { encoding: crate::model::CsvEncoding::Win1254, ..CsvFormat::default() },
            mapping: mapping.iter().map(|m| m.map(str::to_string)).collect(),
            truncate,
            lock_timeout_ms: 5000,
        }
    }

    fn note(template: &str, name: &str) -> String {
        template.replace(NAME, name)
    }

    #[test]
    fn plan_without_truncate() {
        let p = build_plan(&req(&[Some("id"), Some("zorunlu")], false), &src(), &extra(), Some(2));
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert_eq!(p.statements.len(), 1);
        assert!(p.statements[0].starts_with("COPY public.t (id, zorunlu) FROM STDIN"), "{}", p.statements[0]);
        assert_eq!(p.risk, Risk::Safe);
        assert_eq!(p.notes, [NOTE_SINGLE_TX]);
    }

    #[test]
    fn plan_with_truncate() {
        let p = build_plan(&req(&[Some("id"), Some("zorunlu")], true), &src(), &extra(), Some(2));
        assert_eq!(p.statements.len(), 2);
        assert_eq!(p.statements[0], "TRUNCATE TABLE ONLY public.t");
        assert!(p.statements[1].starts_with("COPY public.t"));
        assert_eq!(p.risk, Risk::Destructive);
        assert_eq!(p.notes, [NOTE_TRUNCATE_LOCK, NOTE_SINGLE_TX]);
    }

    #[test]
    fn not_null_and_identity_notes() {
        // `zorunlu` eşlenmedi → not; `bd` (BY DEFAULT), `vars` (varsayılan), `kimlik` (kimlik) ve `g` (üretilmiş) için
        // NOT NULL notu yok. `kimlik` eşlenince ALWAYS notu.
        let p = build_plan(&req(&[Some("id"), Some("kimlik")], false), &src(), &extra(), Some(2));
        assert_eq!(p.notes, [note(NOTE_NOT_NULL_UNMAPPED, "zorunlu"), note(NOTE_IDENTITY_ALWAYS, "kimlik"), NOTE_SINGLE_TX.into()]);
        let p = build_plan(&req(&[Some("ad"), None], false), &src(), &extra(), Some(2));
        assert_eq!(
            p.notes,
            [note(NOTE_NOT_NULL_UNMAPPED, "id"), note(NOTE_NOT_NULL_UNMAPPED, "zorunlu"), NOTE_SINGLE_TX.into()]
        );
    }

    /// Bütün notlar birden: sıra sabittir.
    #[test]
    fn note_order_is_fixed() {
        let all = TargetExtra { rls_active: true, can_truncate: false, has_triggers: true, has_rules: false };
        let p = build_plan(&req(&[Some("kimlik"), Some("ad")], true), &src(), &all, Some(2));
        assert_eq!(
            p.notes,
            [
                note(NOTE_NOT_NULL_UNMAPPED, "id"),
                note(NOTE_NOT_NULL_UNMAPPED, "zorunlu"),
                note(NOTE_IDENTITY_ALWAYS, "kimlik"),
                NOTE_TRIGGERS.into(),
                NOTE_RLS.into(),
                NOTE_NO_TRUNCATE_PRIV.into(),
                NOTE_TRUNCATE_LOCK.into(),
                NOTE_SINGLE_TX.into(),
            ]
        );
        // Yalnız kural da tetikleyici notunu getirir; yetki notu yalnız TRUNCATE ile.
        let rules = TargetExtra { has_rules: true, can_truncate: false, ..extra() };
        let p = build_plan(&req(&[Some("id"), Some("zorunlu")], false), &src(), &rules, Some(2));
        assert_eq!(p.notes, [NOTE_TRIGGERS, NOTE_SINGLE_TX]);
        let rls = TargetExtra { rls_active: true, ..extra() };
        let p = build_plan(&req(&[Some("id"), Some("zorunlu")], false), &src(), &rls, Some(2));
        assert_eq!(p.notes, [NOTE_RLS, NOTE_SINGLE_TX]);
    }

    #[test]
    fn field_errors_empty_the_plan() {
        let p = build_plan(&req(&[Some("yok"), Some("id")], true), &src(), &extra(), Some(2));
        assert!(p.statements.is_empty() && p.notes.is_empty());
        assert_eq!(p.risk, Risk::Safe);
        assert_eq!(p.errors[0].path, "mapping[0]");
        // Uzunluk uyuşmazlığı ve üretilmiş kolon.
        let p = build_plan(&req(&[Some("id")], false), &src(), &extra(), Some(2));
        assert_eq!(p.errors[0].path, "mapping");
        let p = build_plan(&req(&[Some("g"), Some("id")], false), &src(), &extra(), Some(2));
        assert!(p.statements.is_empty() && !p.errors.is_empty());
        // `k = None`: uzunluk denetlenmez.
        let p = build_plan(&req(&[Some("id")], false), &src(), &extra(), None);
        assert!(p.errors.is_empty() && p.statements.len() == 1);
    }

    #[test]
    fn partitioned_truncate_has_no_only() {
        let mut s = src();
        s.relkind = pgt_ddl::data::model::RelKind::Partitioned;
        let p = build_plan(&req(&[Some("id"), Some("zorunlu")], true), &s, &extra(), Some(2));
        assert_eq!(p.statements[0], "TRUNCATE TABLE public.t");
    }

    #[test]
    fn note_constants_have_single_placeholder() {
        assert_eq!(NOTE_NOT_NULL_UNMAPPED.matches(NAME).count(), 1);
        assert_eq!(NOTE_IDENTITY_ALWAYS.matches(NAME).count(), 1);
        for n in [NOTE_TRIGGERS, NOTE_RLS, NOTE_NO_TRUNCATE_PRIV, NOTE_TRUNCATE_LOCK, NOTE_SINGLE_TX] {
            assert!(!n.contains(NAME));
        }
    }
}
