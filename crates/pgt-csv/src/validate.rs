//! Seçenek ve istek doğrulayıcı (Plan 33a Karar 9; spec §3.4 tablosu birebir).
//!
//! COPY parametre almaz: seçenekler `quote_literal` ile ifadeye yazılır. Bu yüzden buradaki izin kuralları ve
//! eşlemedeki birebir kolon adı kuralı (Karar 10) **tek savunmadır** (Global Constraints).
//!
//! Kurallar iki sınıftır (B11):
//! - `PG_MIRRORED`: PG'nin de reddettiği kurallar: ayırıcı = tırnak; ayırıcı CR/LF; çok karakterli (ya da boş)
//!   ayırıcı, tırnak, kaçış; NULL dizgesinin ayırıcıyı ya da tırnağı içermesi. Docker testi (`tests/validate_pg.rs`)
//!   her birinin PG'de de reddedildiğini ve gözlenen SQLSTATE'i sabitler.
//! - `CLIENT_ONLY`: istemcinin PG'den sıkı olduğu kurallar (yazdırılabilir aralık, boşluk tırnağı, 64 bayt, `\.`
//!   NULL dizgesi, `\` ve `.` ayırıcısı, TAB dışı denetim karakteri). PG'de denenmez; kabul edilen her kombinasyonun
//!   PG'de geçtiği ayrıca sınanır.
//!
//! `\` ve `.` ayırıcısı (final inceleme I1): PG CSV kipinde ikisini de kabul eder, ama iki alanlı bir kayıt (`""` +
//! `\` + `.` ya da `\` + `.` + `""`) tam `\.` satırı olarak gönderilir ve PG 10–17 orada veriyi bitirir (kalan
//! satırlar sessizce atılır, COMMIT başarılı olur). Başka ayırıcıda K ≥ 2 iken her satır en az bir ayırıcı baytı
//! içerdiği için satır `\.` olamaz; K = 1 durumunu izdüşümün `\.` koruması kapatır.
//!
//! İletiler sabittir: kullanıcı değeri (karakter, ad, yol) iletiye girmez. Bu dosya günlük yazmaz (Karar 19).

use std::collections::HashSet;
use std::path::Path;

use pgt_ddl::FieldError;
use pgt_ddl::data::model::DataSource;

use crate::error::CsvError;
use crate::model::{CsvEncoding, CsvExportRequest, CsvFormat, CsvImportRequest};

pub(crate) const DELIMITER_MSG: &str = "Ayırıcı tek bir ASCII karakter olmalı (satır sonu olamaz).";
/// `\` ve `.` ayırıcı olamaz (istemci kuralı; iki alanlı kayıt PG'nin veri sonu satırı `\.` olur).
pub(crate) const DELIMITER_END_MARKER_MSG: &str = "Ayırıcı ters bölü (\\) ya da nokta (.) olamaz.";
pub(crate) const QUOTE_MSG: &str = "Tırnak tek bir yazdırılabilir ASCII karakter olmalı.";
pub(crate) const QUOTE_IS_DELIMITER_MSG: &str = "Ayırıcı ile tırnak aynı olamaz.";
pub(crate) const ESCAPE_MSG: &str = "Kaçış karakteri tek bir yazdırılabilir ASCII karakter olmalı.";
pub(crate) const NULL_CHARS_MSG: &str = "NULL dizgesi en çok 64 yazdırılabilir ASCII karakter olabilir.";
pub(crate) const NULL_CONTAINS_MSG: &str = "NULL dizgesi ayırıcıyı ya da tırnak karakterini içeremez.";
pub(crate) const NULL_END_MARKER_MSG: &str = "NULL dizgesi \\. olamaz.";
pub(crate) const LOCK_TIMEOUT_MSG: &str = "Kilit bekleme süresi en çok 600000 ms olabilir.";
/// Göreli yol iletisi (`csv_inspect`, içe ve dışa aktarma).
pub(crate) const PATH_NOT_ABSOLUTE_MSG: &str = "Dosya yolu mutlak olmalı.";
pub(crate) const BOM_ENCODING_MSG: &str = "BOM yalnız UTF8 ile yazılabilir.";
pub(crate) const NO_COLUMNS_MSG: &str = "En az bir kolon seçilmeli.";
pub(crate) const COLUMN_NOT_FOUND_MSG: &str = "Kolon bulunamadı.";
pub(crate) const COLUMN_REPEATED_MSG: &str = "Kolon yineleniyor.";
pub(crate) const MAPPING_EMPTY_MSG: &str = "En az bir kolon eşlenmeli.";
pub(crate) const MAPPING_LENGTH_MSG: &str = "Eşleme kolon sayısı dosyayla uyuşmuyor; önizlemeyi yenileyin.";
pub(crate) const MAPPING_GENERATED_MSG: &str = "Üretilmiş kolona yazılamaz.";
pub(crate) const MAPPING_NO_PRIVILEGE_MSG: &str = "Bu kolona yazma yetkiniz yok.";
pub(crate) const MAPPING_DUPLICATE_MSG: &str = "Bu kolon başka bir CSV kolonuna da eşlendi.";

/// İçe aktarma kilit bekleme süresinin üst sınırı (ms; spec §3.7, `SessionProfile::Transfer` ile aynı).
pub(crate) const MAX_LOCK_TIMEOUT_MS: u32 = 600_000;
/// NULL dizgesinin en çok bayt sayısı.
pub(crate) const NULL_MAX_BYTES: usize = 64;

fn err(path: impl Into<String>, message: &'static str) -> FieldError {
    FieldError { path: path.into(), message: message.into() }
}

/// Dizge tam bir bayt mı ve bayt `ok`'tan geçiyor mu. ASCII dışı karakter çok baytlıdır, bu yüzden reddedilir.
fn single(s: &str, ok: impl Fn(u8) -> bool) -> Option<u8> {
    match s.as_bytes() {
        [b] if ok(*b) => Some(*b),
        _ => None,
    }
}

fn delimiter_ok(b: u8) -> bool {
    b == b'\t' || (0x20..=0x7E).contains(&b)
}

fn printable_no_space(b: u8) -> bool {
    (0x21..=0x7E).contains(&b)
}

/// Biçim seçenekleri (spec §3.4). Her alan için en çok bir hata; yollar `format.delimiter`, `format.quote`,
/// `format.escape`, `format.nullString`. Kodlama serde enum'udur (bilinmeyen değer seri çözümde reddedilir).
pub fn validate_format(f: &CsvFormat) -> Vec<FieldError> {
    let mut out = Vec::new();
    let d = single(&f.delimiter, delimiter_ok);
    match d {
        None => out.push(err("format.delimiter", DELIMITER_MSG)),
        Some(b'\\' | b'.') => out.push(err("format.delimiter", DELIMITER_END_MARKER_MSG)),
        Some(_) => {}
    }
    let q = single(&f.quote, printable_no_space);
    match q {
        None => out.push(err("format.quote", QUOTE_MSG)),
        Some(q) if Some(q) == d => out.push(err("format.quote", QUOTE_IS_DELIMITER_MSG)),
        Some(_) => {}
    }
    // Kaçış tırnakla aynı olabilir (varsayılan `"`).
    if single(&f.escape, printable_no_space).is_none() {
        out.push(err("format.escape", ESCAPE_MSG));
    }
    let null = f.null_string.as_bytes();
    if null.len() > NULL_MAX_BYTES || !null.iter().all(|b| (0x20..=0x7E).contains(b)) {
        out.push(err("format.nullString", NULL_CHARS_MSG));
    } else if d.is_some_and(|d| null.contains(&d)) || q.is_some_and(|q| null.contains(&q)) {
        out.push(err("format.nullString", NULL_CONTAINS_MSG));
    } else if null == b"\\." {
        // `\.` ≤ PG 17'de STDIN veri sonudur; NULL dizgesi olarak tırnaklanamaz (Karar 5 koruması değeri bozar).
        out.push(err("format.nullString", NULL_END_MARKER_MSG));
    }
    out
}

/// İlk alan hatası → `InvalidRequest` (`detail` = yol). İleti doğrulayıcının sabit metnidir.
pub(crate) fn first_error(errors: Vec<FieldError>) -> Result<(), CsvError> {
    match errors.into_iter().next() {
        None => Ok(()),
        Some(e) => Err(CsvError::InvalidRequest { path: e.path, message: e.message }),
    }
}

fn path_error(path: &str) -> Option<FieldError> {
    (!Path::new(path).is_absolute()).then(|| err("path", PATH_NOT_ABSOLUTE_MSG))
}

/// İçe aktarma isteği: biçim, `lockTimeoutMs`, `path` ve eşleme (Karar 10). `k` dosyanın alan sayısıdır
/// (`probe_field_count`); `None` ise eşleme uzunluğu denetlenmez (B13).
pub(crate) fn validate_import(req: &CsvImportRequest, src: &DataSource, k: Option<u32>) -> Vec<FieldError> {
    let mut out = validate_format(&req.format);
    if req.lock_timeout_ms > MAX_LOCK_TIMEOUT_MS {
        out.push(err("lockTimeoutMs", LOCK_TIMEOUT_MSG));
    }
    out.extend(path_error(&req.path));
    out.extend(validate_mapping(&req.mapping, src, k));
    out
}

/// Dışa aktarma isteği: biçim, BOM + kodlama, `columns` (birebir `load_source` adları) ve `path`.
/// `columns = None` tüm kolonlardır; üretilmiş kolonlar da dışa aktarılabilir (SELECT listesi açıktır).
pub(crate) fn validate_export(req: &CsvExportRequest, src: &DataSource) -> Vec<FieldError> {
    let mut out = validate_format(&req.format);
    if req.bom && req.format.encoding != CsvEncoding::Utf8 {
        out.push(err("format.encoding", BOM_ENCODING_MSG));
    }
    if let Some(cols) = &req.columns {
        if cols.is_empty() {
            out.push(err("columns", NO_COLUMNS_MSG));
        }
        let mut seen = HashSet::new();
        for (i, name) in cols.iter().enumerate() {
            if !src.columns.iter().any(|c| c.name == *name) {
                out.push(err(format!("columns[{i}]"), COLUMN_NOT_FOUND_MSG));
            } else if !seen.insert(name.as_str()) {
                // Yineleme ikinci ve sonraki konumlarda bildirilir.
                out.push(err(format!("columns[{i}]"), COLUMN_REPEATED_MSG));
            }
        }
    }
    out.extend(path_error(&req.path));
    out
}

/// Eşleme (spec §3.5). Ad karşılaştırması **birebirdir** (büyük/küçük harf dahil); yalnız `load_source` kolonları
/// kabul edilir. Uzunluk ≠ `k` ise yalnız `mapping` hatası döner (konumlar anlamsızdır). Konum başına öncelik:
/// bulunamadı → üretilmiş → yetki yok → yineleme (yinelemede ilgili her konum işaretlenir).
pub(crate) fn validate_mapping(mapping: &[Option<String>], src: &DataSource, k: Option<u32>) -> Vec<FieldError> {
    if k.is_some_and(|k| usize::try_from(k).ok() != Some(mapping.len())) {
        return vec![err("mapping", MAPPING_LENGTH_MSG)];
    }
    if mapping.iter().all(Option::is_none) {
        return vec![err("mapping", MAPPING_EMPTY_MSG)];
    }
    let uses = |name: &str| mapping.iter().filter(|m| m.as_deref() == Some(name)).count();
    let mut out = Vec::new();
    for (i, name) in mapping.iter().enumerate() {
        let Some(name) = name else { continue };
        let message = match src.columns.iter().find(|c| c.name == *name) {
            None => COLUMN_NOT_FOUND_MSG,
            Some(c) if c.generated => MAPPING_GENERATED_MSG,
            Some(c) if !c.insertable => MAPPING_NO_PRIVILEGE_MSG,
            Some(_) if uses(name) > 1 => MAPPING_DUPLICATE_MSG,
            Some(_) => continue,
        };
        out.push(err(format!("mapping[{i}]"), message));
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use pgt_ddl::data::model::{DataColumn, Identity, RelKind};
    use pgt_ddl::{ObjectKind, ObjectRef};

    use crate::model::FileStamp;

    /// Bütün sabit iletiler (ileti sabitliği testi).
    const ALL_MSGS: &[&str] = &[
        DELIMITER_MSG,
        DELIMITER_END_MARKER_MSG,
        QUOTE_MSG,
        QUOTE_IS_DELIMITER_MSG,
        ESCAPE_MSG,
        NULL_CHARS_MSG,
        NULL_CONTAINS_MSG,
        NULL_END_MARKER_MSG,
        LOCK_TIMEOUT_MSG,
        PATH_NOT_ABSOLUTE_MSG,
        BOM_ENCODING_MSG,
        NO_COLUMNS_MSG,
        COLUMN_NOT_FOUND_MSG,
        COLUMN_REPEATED_MSG,
        MAPPING_EMPTY_MSG,
        MAPPING_LENGTH_MSG,
        MAPPING_GENERATED_MSG,
        MAPPING_NO_PRIVILEGE_MSG,
        MAPPING_DUPLICATE_MSG,
    ];

    pub(crate) fn col(attnum: i16, name: &str, insertable: bool, generated: bool) -> DataColumn {
        DataColumn {
            attnum,
            name: name.into(),
            type_oid: 25,
            type_display: "text".into(),
            not_null: false,
            has_default: false,
            identity: Identity::None,
            generated,
            insertable,
            updatable: insertable,
        }
    }

    pub(crate) fn source(columns: Vec<DataColumn>) -> DataSource {
        DataSource {
            object: ObjectRef { kind: ObjectKind::Table, oid: 1 },
            schema: "public".into(),
            name: "t".into(),
            relkind: RelKind::Table,
            columns,
            key: None,
            can_select: true,
            can_insert: true,
            can_update: true,
            can_delete: true,
            locked: false,
            editable: false,
            read_only_reason: None,
            fingerprint: "0".repeat(16),
        }
    }

    /// `id`, `ad`, üretilmiş `g`, yetkisiz `gizli`.
    fn src4() -> DataSource {
        source(vec![col(1, "id", true, false), col(2, "ad", true, false), col(3, "g", false, true), col(4, "gizli", false, false)])
    }

    fn fmt(delimiter: &str, quote: &str, escape: &str, null: &str) -> CsvFormat {
        CsvFormat {
            delimiter: delimiter.into(),
            quote: quote.into(),
            escape: escape.into(),
            null_string: null.into(),
            ..CsvFormat::default()
        }
    }

    fn pairs(errors: &[FieldError]) -> Vec<(&str, &str)> {
        errors.iter().map(|e| (e.path.as_str(), e.message.as_str())).collect()
    }

    fn abs_path() -> String {
        std::env::temp_dir().join("a.csv").to_string_lossy().into_owned()
    }

    fn import_req(mapping: Vec<Option<&str>>) -> CsvImportRequest {
        CsvImportRequest {
            path: abs_path(),
            file_stamp: FileStamp::default(),
            object: ObjectRef { kind: ObjectKind::Table, oid: 1 },
            fingerprint: "0".repeat(16),
            format: CsvFormat::default(),
            mapping: mapping.into_iter().map(|m| m.map(str::to_string)).collect(),
            truncate: false,
            lock_timeout_ms: 5000,
        }
    }

    fn export_req(columns: Option<Vec<&str>>) -> CsvExportRequest {
        CsvExportRequest {
            path: abs_path(),
            object: ObjectRef { kind: ObjectKind::Table, oid: 1 },
            fingerprint: "0".repeat(16),
            columns: columns.map(|c| c.into_iter().map(str::to_string).collect()),
            format: CsvFormat::default(),
            bom: false,
        }
    }

    #[test]
    fn default_format_is_valid() {
        assert!(validate_format(&CsvFormat::default()).is_empty());
    }

    #[test]
    fn delimiter_rules() {
        for ok in [",", ";", "\t", "|", "'", " ", ":", "#"] {
            assert!(validate_format(&fmt(ok, "\"", "\"", "")).is_empty(), "{ok:?}");
        }
        for bad in ["", ",,", "\r", "\n", "\0", "ş", "\u{7F}", "\u{1}"] {
            assert_eq!(pairs(&validate_format(&fmt(bad, "\"", "\"", ""))), [("format.delimiter", DELIMITER_MSG)], "{bad:?}");
        }
        // `\` ve `.`: istemci kuralı (PG kabul eder; iki alanlı kayıt `\.` satırı olur).
        for bad in ["\\", "."] {
            assert_eq!(
                pairs(&validate_format(&fmt(bad, "\"", "\"", ""))),
                [("format.delimiter", DELIMITER_END_MARKER_MSG)],
                "{bad:?}"
            );
            // Tırnak ve kaçış olarak serbesttir.
            assert!(validate_format(&fmt(",", bad, "\"", "")).is_empty(), "{bad:?}");
            assert!(validate_format(&fmt(",", "\"", bad, "")).is_empty(), "{bad:?}");
        }
    }

    /// `\` ve `.` ayırıcısı içe ve dışa aktarma isteğinde de `format.delimiter` ilk hatasıdır.
    #[test]
    fn end_marker_delimiters_rejected_for_import_and_export() {
        let src = src4();
        for bad in ["\\", "."] {
            let mut imp = import_req(vec![Some("id"), Some("ad")]);
            imp.format = fmt(bad, "\"", "\"", "");
            assert_eq!(pairs(&validate_import(&imp, &src, Some(2))), [("format.delimiter", DELIMITER_END_MARKER_MSG)]);
            let mut exp = export_req(None);
            exp.format = fmt(bad, "\"", "\"", "");
            assert_eq!(pairs(&validate_export(&exp, &src)), [("format.delimiter", DELIMITER_END_MARKER_MSG)]);
            match first_error(validate_format(&exp.format)) {
                Err(CsvError::InvalidRequest { path, message }) => {
                    assert_eq!((path.as_str(), message.as_str()), ("format.delimiter", DELIMITER_END_MARKER_MSG))
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn quote_rules() {
        for ok in ["\"", "'", "\\", "~", "!"] {
            assert!(validate_format(&fmt(",", ok, "\"", "")).is_empty(), "{ok:?}");
        }
        for bad in ["", " ", "\t", "\"\"", "ş", "\u{7F}", "\n"] {
            assert_eq!(pairs(&validate_format(&fmt(",", bad, "\"", ""))), [("format.quote", QUOTE_MSG)], "{bad:?}");
        }
        assert_eq!(pairs(&validate_format(&fmt(";", ";", "\"", ""))), [("format.quote", QUOTE_IS_DELIMITER_MSG)]);
        assert_eq!(pairs(&validate_format(&fmt("'", "'", "\"", ""))), [("format.quote", QUOTE_IS_DELIMITER_MSG)]);
    }

    #[test]
    fn escape_rules() {
        // Kaçış tırnakla aynı olabilir; farklı da olabilir.
        for ok in ["\"", "\\", "'", "~"] {
            assert!(validate_format(&fmt(",", "\"", ok, "")).is_empty(), "{ok:?}");
        }
        // Kaçış ayırıcıyla aynı olabilir (PG reddetmez; kaçış yalnız tırnak içinde anlamlıdır).
        assert!(validate_format(&fmt(";", "\"", ";", "")).is_empty());
        for bad in ["", " ", "\t", "\\\\", "ş", "\u{7F}"] {
            assert_eq!(pairs(&validate_format(&fmt(",", "\"", bad, ""))), [("format.escape", ESCAPE_MSG)], "{bad:?}");
        }
    }

    #[test]
    fn null_string_rules() {
        let n64 = "x".repeat(64);
        for ok in ["", "\\N", "NULL", " ", n64.as_str(), "\\", "."] {
            assert!(validate_format(&fmt(",", "\"", "\"", ok)).is_empty(), "{ok:?}");
        }
        let n65 = "x".repeat(65);
        for bad in [n65.as_str(), "\t", "a\nb", "\r", "ş", "\u{7F}"] {
            assert_eq!(pairs(&validate_format(&fmt(",", "\"", "\"", bad))), [("format.nullString", NULL_CHARS_MSG)], "{bad:?}");
        }
        for bad in [",", "a,b", "\"", "x\"y"] {
            assert_eq!(
                pairs(&validate_format(&fmt(",", "\"", "\"", bad))),
                [("format.nullString", NULL_CONTAINS_MSG)],
                "{bad:?}"
            );
        }
        // TAB ayırıcı: NULL dizgesindeki TAB yazdırılabilir aralık kuralına takılır.
        assert_eq!(pairs(&validate_format(&fmt("\t", "\"", "\"", "a\tb"))), [("format.nullString", NULL_CHARS_MSG)]);
        assert_eq!(pairs(&validate_format(&fmt(",", "\"", "\"", "\\."))), [("format.nullString", NULL_END_MARKER_MSG)]);
        // Kaçış karakteri NULL dizgesinde olabilir.
        assert!(validate_format(&fmt(",", "\"", "\\", "\\N")).is_empty());
    }

    #[test]
    fn several_fields_report_each_once() {
        let e = validate_format(&fmt("", "", "", &"x".repeat(70)));
        assert_eq!(
            pairs(&e),
            [
                ("format.delimiter", DELIMITER_MSG),
                ("format.quote", QUOTE_MSG),
                ("format.escape", ESCAPE_MSG),
                ("format.nullString", NULL_CHARS_MSG)
            ]
        );
        assert!(first_error(Vec::new()).is_ok());
        match first_error(e) {
            Err(CsvError::InvalidRequest { path, message }) => assert_eq!((path.as_str(), message.as_str()), ("format.delimiter", DELIMITER_MSG)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn import_request_rules() {
        let src = src4();
        let ok = import_req(vec![Some("id"), Some("ad")]);
        assert!(validate_import(&ok, &src, Some(2)).is_empty());
        let max = CsvImportRequest { lock_timeout_ms: 600_000, ..ok.clone() };
        assert!(validate_import(&max, &src, Some(2)).is_empty());
        let zero = CsvImportRequest { lock_timeout_ms: 0, ..ok.clone() };
        assert!(validate_import(&zero, &src, Some(2)).is_empty());
        let r = CsvImportRequest { lock_timeout_ms: 600_001, ..ok.clone() };
        assert_eq!(pairs(&validate_import(&r, &src, Some(2))), [("lockTimeoutMs", LOCK_TIMEOUT_MSG)]);
        let r = CsvImportRequest { path: "goreli.csv".into(), ..ok.clone() };
        assert_eq!(pairs(&validate_import(&r, &src, Some(2))), [("path", PATH_NOT_ABSOLUTE_MSG)]);
        let r = CsvImportRequest { format: fmt(";", ";", "\"", ""), ..ok.clone() };
        assert_eq!(pairs(&validate_import(&r, &src, Some(2))), [("format.quote", QUOTE_IS_DELIMITER_MSG)]);
        assert_eq!(pairs(&validate_import(&ok, &src, Some(3))), [("mapping", MAPPING_LENGTH_MSG)]);
    }

    #[test]
    fn export_request_rules() {
        let src = src4();
        assert!(validate_export(&export_req(None), &src).is_empty());
        // Üretilmiş ve yazma yetkisiz kolonlar dışa aktarılabilir.
        assert!(validate_export(&export_req(Some(vec!["g", "gizli", "id"])), &src).is_empty());
        let bom = CsvExportRequest { bom: true, ..export_req(None) };
        assert!(validate_export(&bom, &src).is_empty());
        let mut r = CsvExportRequest { bom: true, ..export_req(None) };
        r.format.encoding = CsvEncoding::Win1254;
        assert_eq!(pairs(&validate_export(&r, &src)), [("format.encoding", BOM_ENCODING_MSG)]);
        assert_eq!(pairs(&validate_export(&export_req(Some(vec![])), &src)), [("columns", NO_COLUMNS_MSG)]);
        assert_eq!(
            pairs(&validate_export(&export_req(Some(vec!["id", "yok", "ID", "id"])), &src)),
            [("columns[1]", COLUMN_NOT_FOUND_MSG), ("columns[2]", COLUMN_NOT_FOUND_MSG), ("columns[3]", COLUMN_REPEATED_MSG)]
        );
        let r = CsvExportRequest { path: "a.csv".into(), ..export_req(None) };
        assert_eq!(pairs(&validate_export(&r, &src)), [("path", PATH_NOT_ABSOLUTE_MSG)]);
    }

    fn mapping(m: &[Option<&str>]) -> Vec<Option<String>> {
        m.iter().map(|x| x.map(str::to_string)).collect()
    }

    #[test]
    fn mapping_rules() {
        let src = src4();
        assert!(validate_mapping(&mapping(&[Some("id"), None, Some("ad")]), &src, Some(3)).is_empty());
        // Uzunluk: K ile uyuşmazsa yalnız `mapping`; K bilinmiyorsa denetlenmez.
        assert_eq!(pairs(&validate_mapping(&mapping(&[Some("id")]), &src, Some(2))), [("mapping", MAPPING_LENGTH_MSG)]);
        assert!(validate_mapping(&mapping(&[Some("id")]), &src, None).is_empty());
        assert_eq!(pairs(&validate_mapping(&mapping(&[None, None]), &src, Some(2))), [("mapping", MAPPING_EMPTY_MSG)]);
        assert_eq!(pairs(&validate_mapping(&[], &src, None)), [("mapping", MAPPING_EMPTY_MSG)]);
        assert_eq!(
            pairs(&validate_mapping(&mapping(&[Some("id"), Some("yok"), Some("g"), Some("gizli")]), &src, Some(4))),
            [("mapping[1]", COLUMN_NOT_FOUND_MSG), ("mapping[2]", MAPPING_GENERATED_MSG), ("mapping[3]", MAPPING_NO_PRIVILEGE_MSG)]
        );
        assert_eq!(
            pairs(&validate_mapping(&mapping(&[Some("ad"), Some("id"), None, Some("ad")]), &src, Some(4))),
            [("mapping[0]", MAPPING_DUPLICATE_MSG), ("mapping[3]", MAPPING_DUPLICATE_MSG)]
        );
        // Birebir: büyük/küçük harf ve boşluk farkı bulunamadı sayılır.
        assert_eq!(
            pairs(&validate_mapping(&mapping(&[Some("ID"), Some(" ad")]), &src, Some(2))),
            [("mapping[0]", COLUMN_NOT_FOUND_MSG), ("mapping[1]", COLUMN_NOT_FOUND_MSG)]
        );
        // Yinelenen üretilmiş kolon: üretilmiş iletisi önceliklidir.
        assert_eq!(
            pairs(&validate_mapping(&mapping(&[Some("g"), Some("g")]), &src, Some(2))),
            [("mapping[0]", MAPPING_GENERATED_MSG), ("mapping[1]", MAPPING_GENERATED_MSG)]
        );
    }

    /// Ertelenen bulgu (Task 1 incelemesi): doğrulayıcı iletileri yalnız sabit metindir; kullanıcı değeri (karakter,
    /// ad, yol) iletiye girmez.
    #[test]
    fn messages_are_fixed_text() {
        const VALUE: &str = "pgt_csv_deger_k4";
        const COLUMN: &str = "pgt_csv_kolon_z2";
        const PATH: &str = "pgt_csv_yol_m7";
        let src = src4();
        let mut all = Vec::new();
        all.extend(validate_format(&fmt("§", "@", "#", &format!("{VALUE}@"))));
        all.extend(validate_format(&fmt("@", "@", "€", &format!("{VALUE}{}", "x".repeat(64)))));
        all.extend(validate_format(&fmt("_", "\"", "\"", VALUE)));
        let mut imp = import_req(vec![Some(COLUMN), Some(COLUMN), Some("g"), Some("gizli")]);
        imp.path = format!("{PATH}/a.csv");
        imp.lock_timeout_ms = u32::MAX;
        all.extend(validate_import(&imp, &src, Some(4)));
        all.extend(validate_import(&imp, &src, Some(9)));
        let mut exp = export_req(Some(vec![COLUMN, "id", "id"]));
        exp.path = format!("{PATH}.csv");
        exp.bom = true;
        exp.format.encoding = CsvEncoding::Latin5;
        all.extend(validate_export(&exp, &src));
        assert!(all.len() >= 12, "{}", all.len());
        for e in &all {
            assert!(ALL_MSGS.contains(&e.message.as_str()), "{}", e.message);
            for mark in [VALUE, COLUMN, PATH, "§", "€", "@", "_"] {
                assert!(!e.message.contains(mark) && !e.path.contains(mark), "{} {}", e.path, e.message);
            }
        }
    }
}
