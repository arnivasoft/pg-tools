//! CSV komut hataları ve arayüze giden kodları (spec §3.10, Plan 33a Karar 18).
//!
//! İletiler sabittir: yol, tablo/kolon adı ve değer içermez. PG hataları komut hatası değildir; `CsvSummary.error`
//! olarak döner (yedekleme emsali).

use std::fmt;

use pgt_core::ErrorPayload;

/// Sunucu salt okunur kilitli; içe aktarma dosya ve bağlantı açılmadan reddedildi.
pub const LOCKED_MSG: &str = "Sunucu salt okunur kilitli; CSV içe aktarılamaz.";
/// Tablo tanımı (`fingerprint`) önizlemeden sonra değişti.
pub const PLAN_CHANGED_MSG: &str = "Tablo önizlemeden sonra değişti; lütfen yeniden önizleyin.";
/// Dosya (`FileStamp`) önizlemeden sonra değişti.
pub const FILE_CHANGED_MSG: &str = "Dosya önizlemeden sonra değişti; lütfen önizlemeyi yenileyin.";
/// İçe aktarma her zaman onay ister (TRUNCATE'siz de).
pub const CONFIRMATION_REQUIRED_MSG: &str = "CSV içe aktarma onay gerektiriyor.";
/// Üretim sunucusunda TRUNCATE, sunucu adı yazılarak ayrıca onaylanmalı.
pub const PRODUCTION_CONFIRMATION_REQUIRED_MSG: &str =
    "Üretim sunucusunda tabloyu boşaltmak için sunucu adını yazarak onaylayın.";
/// Kaynak dosya açılamadı ya da okunamadı (yok, klasör, erişim yok, kilitli).
pub const INVALID_SOURCE_MSG: &str = "Dosya okunamadı.";
/// Windows paylaşım/kilit ihlalinin (`ERROR_SHARING_VIOLATION` 32, `ERROR_LOCK_VIOLATION` 33) ipucu.
pub const FILE_IN_USE_HINT: &str = "Dosya başka bir uygulamada açık olabilir.";
/// Aynı `jobId` ile süren bir iş var (kod `invalid`).
pub const DUPLICATE_JOB_MSG: &str = "Bu iş kimliği zaten kullanılıyor.";

/// CSV komut hatası.
pub enum CsvError {
    /// pgt-core hatası (`not_connected`, `unknown_server`, `not_found`, …); mevcut dönüşüme gider.
    Core(pgt_core::Error),
    Locked,
    /// İlk alan hatası; `path` arayüzdeki alan yoludur (`detail`'e gider), `message` doğrulayıcının sabit metni.
    InvalidRequest { path: String, message: String },
    PlanChanged,
    FileChanged,
    ConfirmationRequired,
    ProductionConfirmationRequired,
    InvalidSource { hint: Option<&'static str> },
    DuplicateJob,
    /// Sabit iletili yapılandırma hatası (ör. dışa aktarma hedefi yazılamadı); ileti yolsuzdur.
    Config(&'static str),
}

impl CsvError {
    /// Dosya G/Ç hatasından `InvalidSource`: Windows paylaşım ihlali ipucu taşır. İleti ve yol aktarılmaz.
    pub fn invalid_source(e: &std::io::Error) -> CsvError {
        let hint = matches!(e.raw_os_error(), Some(32 | 33)).then_some(FILE_IN_USE_HINT);
        CsvError::InvalidSource { hint }
    }

    /// Arayüz kodu (`ErrorPayload.code`).
    pub fn code(&self) -> String {
        ErrorPayload::from(self).code
    }
}

impl fmt::Debug for CsvError {
    /// Yalnız hâl adı (ve alan yolu); `Core` iç hatanın kodunu yazar, iletisini değil.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CsvError::Core(e) => f.debug_tuple("Core").field(&ErrorPayload::from(e).code).finish(),
            CsvError::InvalidRequest { path, .. } => {
                f.debug_struct("InvalidRequest").field("path", path).finish_non_exhaustive()
            }
            CsvError::InvalidSource { hint } => f.debug_struct("InvalidSource").field("hint", &hint.is_some()).finish(),
            other => f.write_str(&ErrorPayload::from(other).code),
        }
    }
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&ErrorPayload::from(self).message)
    }
}

impl std::error::Error for CsvError {}

impl From<pgt_core::Error> for CsvError {
    fn from(e: pgt_core::Error) -> Self {
        CsvError::Core(e)
    }
}

fn payload(code: &str, message: &str, detail: Option<String>, hint: Option<&str>) -> ErrorPayload {
    ErrorPayload { code: code.into(), message: message.into(), detail, hint: hint.map(str::to_string) }
}

impl From<&CsvError> for ErrorPayload {
    fn from(e: &CsvError) -> Self {
        match e {
            CsvError::Core(inner) => ErrorPayload::from(inner),
            CsvError::Locked => payload("locked", LOCKED_MSG, None, None),
            CsvError::InvalidRequest { path, message } => payload("invalid_request", message, Some(path.clone()), None),
            CsvError::PlanChanged => payload("plan_changed", PLAN_CHANGED_MSG, None, None),
            CsvError::FileChanged => payload("file_changed", FILE_CHANGED_MSG, None, None),
            CsvError::ConfirmationRequired => payload("confirmation_required", CONFIRMATION_REQUIRED_MSG, None, None),
            CsvError::ProductionConfirmationRequired => {
                payload("production_confirmation_required", PRODUCTION_CONFIRMATION_REQUIRED_MSG, None, None)
            }
            CsvError::InvalidSource { hint } => payload("invalid_source", INVALID_SOURCE_MSG, None, *hint),
            CsvError::DuplicateJob => payload("invalid", DUPLICATE_JOB_MSG, None, None),
            CsvError::Config(message) => payload("config", message, None, None),
        }
    }
}

impl From<CsvError> for ErrorPayload {
    fn from(e: CsvError) -> Self {
        ErrorPayload::from(&e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    const PATH_MARK: &str = "pgt_csv_yol_m7";

    /// Her varyantın kodu spec §3.10 listesindedir (`config` dışa aktarma hedefi için; Karar 17).
    #[test]
    fn codes_match_spec_list() {
        let cases: Vec<(CsvError, &str)> = vec![
            (CsvError::Core(pgt_core::Error::NotConnected), "not_connected"),
            (CsvError::Core(pgt_core::Error::UnknownServer(Uuid::nil())), "unknown_server"),
            (CsvError::Core(pgt_core::Error::NotFound("tablo".into())), "not_found"),
            (CsvError::Locked, "locked"),
            (CsvError::InvalidRequest { path: "format.delimiter".into(), message: "x".into() }, "invalid_request"),
            (CsvError::PlanChanged, "plan_changed"),
            (CsvError::FileChanged, "file_changed"),
            (CsvError::ConfirmationRequired, "confirmation_required"),
            (CsvError::ProductionConfirmationRequired, "production_confirmation_required"),
            (CsvError::InvalidSource { hint: None }, "invalid_source"),
            (CsvError::DuplicateJob, "invalid"),
            (CsvError::Config("Dosya yazılamadı."), "config"),
        ];
        for (e, code) in &cases {
            let p = ErrorPayload::from(e);
            assert_eq!(p.code, *code, "{e:?}");
            assert_eq!(e.code(), *code);
            assert!(!p.message.is_empty());
            assert!(!p.message.contains(PATH_MARK) && !p.message.contains(":\\") && !p.message.contains(":/"));
            assert_eq!(e.to_string(), p.message);
        }
        let from_core: CsvError = pgt_core::Error::NotConnected.into();
        assert!(matches!(from_core, CsvError::Core(pgt_core::Error::NotConnected)));
        assert_eq!(ErrorPayload::from(CsvError::Locked).code, "locked");
    }

    #[test]
    fn invalid_request_carries_path_in_detail() {
        let e = CsvError::InvalidRequest { path: "mapping[2]".into(), message: "Kolon bulunamadı.".into() };
        let p = ErrorPayload::from(&e);
        assert_eq!(p.detail.as_deref(), Some("mapping[2]"));
        assert_eq!(p.message, "Kolon bulunamadı.");
        assert_eq!(p.hint, None);
    }

    #[test]
    fn invalid_source_hint_for_sharing_violation() {
        let p = ErrorPayload::from(CsvError::InvalidSource { hint: Some(FILE_IN_USE_HINT) });
        assert_eq!(p.hint.as_deref(), Some(FILE_IN_USE_HINT));
        for raw in [32, 33] {
            let e = CsvError::invalid_source(&std::io::Error::from_raw_os_error(raw));
            assert!(matches!(e, CsvError::InvalidSource { hint: Some(FILE_IN_USE_HINT) }), "{raw}");
        }
        let missing = std::io::Error::new(std::io::ErrorKind::NotFound, format!("C:/{PATH_MARK}/a.csv"));
        let e = CsvError::invalid_source(&missing);
        assert!(matches!(e, CsvError::InvalidSource { hint: None }));
        let p = ErrorPayload::from(&e);
        assert!(p.hint.is_none() && p.detail.is_none() && !p.message.contains(PATH_MARK));
    }

    #[test]
    fn debug_has_no_messages() {
        let e = CsvError::InvalidRequest { path: "path".into(), message: "pgt_csv_deger_k4".into() };
        let out = format!("{e:?}");
        assert!(!out.contains("pgt_csv_deger_k4"), "{out}");
        let core = CsvError::Core(pgt_core::Error::Config(format!("Hedef dizin yok: C:/{PATH_MARK}")));
        let out = format!("{core:?}");
        assert!(!out.contains(PATH_MARK) && out.contains("config"), "{out}");
        assert_eq!(format!("{:?}", CsvError::Locked), "locked");
    }
}
