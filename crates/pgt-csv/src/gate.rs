//! İçe aktarma kapıları (saf; Plan 33a Karar 14; Task 5).
//!
//! Sıra (spec §3.7, kullanıcı kararı): `locked` → `invalid_request` (ilk alan hatası, `detail` = yol) →
//! `plan_changed` → `file_changed` → `confirmation_required` (TRUNCATE'siz de) → `production_confirmation_required`
//! (yalnız TRUNCATE + üretim). Ad yazdırma ön yüz bileşenidir; arka uç yalnız bayrağı denetler (yedekleme emsali).
//! Onaylar burada yeniden denetlenir; ön yüze güvenilmez. Bu dosya günlük yazmaz (Karar 19).

use pgt_ddl::FieldError;

use crate::error::CsvError;

/// İlk geçilemeyen kapının hatası; hepsi geçerse `Ok`.
#[allow(clippy::too_many_arguments)]
pub fn import_gate(
    locked: bool,
    errors: &[FieldError],
    fingerprint_ok: bool,
    stamp_ok: bool,
    truncate: bool,
    production: bool,
    confirmed: bool,
    confirmed_production: bool,
) -> Result<(), CsvError> {
    if locked {
        return Err(CsvError::Locked);
    }
    if let Some(e) = errors.first() {
        return Err(CsvError::InvalidRequest { path: e.path.clone(), message: e.message.clone() });
    }
    if !fingerprint_ok {
        return Err(CsvError::PlanChanged);
    }
    if !stamp_ok {
        return Err(CsvError::FileChanged);
    }
    if !confirmed {
        return Err(CsvError::ConfirmationRequired);
    }
    if truncate && production && !confirmed_production {
        return Err(CsvError::ProductionConfirmationRequired);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pgt_core::ErrorPayload;

    fn code(r: Result<(), CsvError>) -> String {
        match r {
            Ok(()) => "ok".into(),
            Err(e) => e.code(),
        }
    }

    fn fe(path: &str) -> FieldError {
        FieldError { path: path.into(), message: "Kolon bulunamadı.".into() }
    }

    /// Backup `gate_order_is_locked_plan_confirm_production` kalıbı: her kapı yalnız öncekiler geçince görünür.
    #[test]
    fn gate_order_is_locked_request_plan_file_confirm_production() {
        let errs = [fe("mapping[1]"), fe("format.quote")];
        // Kilit her şeyi ezer.
        assert_eq!(code(import_gate(true, &errs, false, false, true, true, false, false)), "locked");
        assert_eq!(code(import_gate(true, &[], true, true, false, false, true, true)), "locked");
        // Alan hatası: ilk hatanın yolu `detail`'de.
        let e = import_gate(false, &errs, false, false, true, true, false, false).unwrap_err();
        let p = ErrorPayload::from(&e);
        assert_eq!((p.code.as_str(), p.detail.as_deref(), p.message.as_str()), ("invalid_request", Some("mapping[1]"), "Kolon bulunamadı."));
        // `plan_changed`, ardından `file_changed`.
        assert_eq!(code(import_gate(false, &[], false, false, true, true, false, false)), "plan_changed");
        assert_eq!(code(import_gate(false, &[], true, false, true, true, false, false)), "file_changed");
        // Onay TRUNCATE'siz de istenir.
        assert_eq!(code(import_gate(false, &[], true, true, false, false, false, false)), "confirmation_required");
        assert_eq!(code(import_gate(false, &[], true, true, true, true, false, true)), "confirmation_required");
        // Üretim + TRUNCATE ad onayı ister.
        assert_eq!(code(import_gate(false, &[], true, true, true, true, true, false)), "production_confirmation_required");
        assert_eq!(code(import_gate(false, &[], true, true, true, true, true, true)), "ok");
        // Üretim dışında TRUNCATE ad onayı istemez; TRUNCATE'siz üretim de istemez.
        assert_eq!(code(import_gate(false, &[], true, true, true, false, true, false)), "ok");
        assert_eq!(code(import_gate(false, &[], true, true, false, true, true, false)), "ok");
        assert_eq!(code(import_gate(false, &[], true, true, false, false, true, false)), "ok");
    }
}
