//! Hata eşleme: COPY bağlamı, hatalı kaydın yeniden taranması ve ipuçları (Plan 33a Karar 16; Task 5–6).
//!
//! İpucu her zaman SQLSTATE'ten ve ifade evresinden seçilir; PG ileti metni ayrıştırılmaz. `CONTEXT` ayrıştırıcısı
//! dil bağımsızdır: yalnız `COPY <relname>, ` önekini, ilk ondalık sayıyı ve bilinen kolon adlarını arar; değer
//! kısmı (`: "…"`) okunmaz ve saklanmaz. PG iletisi yalnız `CsvSummary.error` içinde kullanıcıya gider; bu dosya
//! günlük yazmaz (Karar 19).

use crate::model::{CsvDbError, CsvPhase};

pub const HINT_22P02: &str = "Değer kolon tipine uymuyor. Kolon eşlemesini, ayırıcıyı ve NULL dizgesini denetleyin.";
pub const HINT_22P04: &str =
    "Dosya biçimi seçilen ayarlarla uyuşmuyor: ayırıcı, tırnak ve kaçış karakterini denetleyin.";
/// 22021 ve 22P05 (içe aktarma).
pub const HINT_ENCODING: &str = "Kodlama yanlış seçilmiş olabilir; önizlemede Türkçe karakterleri denetleyin.";
pub const HINT_22001: &str = "Değer kolonun uzunluk sınırını aşıyor.";
pub const HINT_22003: &str = "Sayı kolon tipinin aralığı dışında.";
/// 22007 ve 22008.
pub const HINT_DATETIME: &str =
    "Tarih biçimi sunucunun DateStyle ayarıyla uyuşmuyor; ISO (YYYY-AA-GG) biçimi her zaman çalışır.";
pub const HINT_23502: &str = "NOT NULL kolon boş: kolon eşlenmemiş ya da değer NULL dizgesine eşit.";
pub const HINT_23505: &str = "Tabloda aynı anahtarlı satır var; gerekirse \"Önce tabloyu boşalt\"ı seçin.";
pub const HINT_23503: &str = "Başvurulan satır yok.";
pub const HINT_23514: &str = "Satır bir CHECK kısıtını ihlal ediyor.";
pub const HINT_42501: &str = "Tabloya INSERT (ya da TRUNCATE) yetkiniz yok.";
/// 0A000, COPY evresi.
pub const HINT_RLS: &str = "Satır düzeyi güvenlik (RLS) etkin tabloya COPY ile yükleme yapılamaz.";
/// 0A000, TRUNCATE evresi.
pub const HINT_TRUNCATE_FK: &str =
    "Bu tabloya başka tablolardan yabancı anahtar var; TRUNCATE yapılamaz (CASCADE desteklenmez).";
pub const HINT_55P03: &str =
    "Tablo başka bir oturumca kilitli; daha sonra deneyin ya da kilit bekleme süresini artırın.";
pub const HINT_25006: &str = "Sunucu ya da veritabanı salt okunur.";
/// Dışa aktarma 42501.
pub const HINT_EXPORT_SELECT: &str = "Tabloyu okuma (SELECT) yetkiniz yok.";
/// Dışa aktarma 22P05.
pub const HINT_EXPORT_ENCODING: &str = "Bir değer seçilen kodlamada temsil edilemiyor; UTF8 seçin.";

/// İşlem türü (ipucu tablosu seçimi).
// `Export`'un tüketicisi dışa aktarma yürütücüsüdür (Task 7).
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Import,
    Export,
}

/// SQLSTATE → ipucu (spec §3.8). 0A000 evreyle ayrılır (`Truncate` → FK, `Copy` → RLS; başka evrede yok).
/// 57014 (iptal) ve bilinmeyen kodlar `None`. Dışa aktarma yalnız 42501 ve 22P05 için ipucu verir.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn hint_for(op: Op, phase: Option<CsvPhase>, sqlstate: &str) -> Option<&'static str> {
    match op {
        Op::Export => match sqlstate {
            "42501" => Some(HINT_EXPORT_SELECT),
            "22P05" => Some(HINT_EXPORT_ENCODING),
            _ => None,
        },
        Op::Import => match sqlstate {
            "22P02" => Some(HINT_22P02),
            "22P04" => Some(HINT_22P04),
            "22021" | "22P05" => Some(HINT_ENCODING),
            "22001" => Some(HINT_22001),
            "22003" => Some(HINT_22003),
            "22007" | "22008" => Some(HINT_DATETIME),
            "23502" => Some(HINT_23502),
            "23505" => Some(HINT_23505),
            "23503" => Some(HINT_23503),
            "23514" => Some(HINT_23514),
            "42501" => Some(HINT_42501),
            "0A000" => match phase {
                Some(CsvPhase::Truncate) => Some(HINT_TRUNCATE_FK),
                Some(CsvPhase::Copy) => Some(HINT_RLS),
                _ => None,
            },
            "55P03" => Some(HINT_55P03),
            "25006" => Some(HINT_25006),
            _ => None,
        },
    }
}

/// `DbError::where_()`'dan gönderilen kayıt numarası ve (varsa) kolon adı (spec §3.8).
///
/// Satırlar arasında `COPY {relname}, ` önekiyle başlayan **ilk** satır alınır (`relname` PG'nin yazdığı nitelenmemiş
/// addır; virgüllü ad da doğru ayrılır, başka tablonun satırı eşleşmez). Önekten sonraki ilk ondalık sayı N'dir. Kalan
/// metin `, <tek sözcük> <kolon>` ise ve kolondan sonra `:` ya da satır sonu geliyorsa kolon bilinen listeden alınır
/// (uzun ad önce; `"x: y"` gibi adlar için). Sözcükler ("line"/"satır", "column"/"sütun") okunmaz.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn parse_copy_context(where_: &str, relname: &str, columns: &[String]) -> Option<(u64, Option<String>)> {
    let prefix = format!("COPY {relname}, ");
    let line = where_.lines().find_map(|l| l.trim_start().strip_prefix(prefix.as_str()))?;
    let start = line.find(|c: char| c.is_ascii_digit())?;
    let digits = &line[start..];
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    let n: u64 = digits[..end].parse().ok()?;
    let column = column_after(&digits[end..], columns);
    Some((n, column))
}

/// `, <sözcük> <kolon>(:|$)` → kolon (bilinen adlardan, uzun ad önce).
fn column_after(rest: &str, columns: &[String]) -> Option<String> {
    let rest = rest.strip_prefix(", ")?;
    let (word, name_part) = rest.split_once(' ')?;
    if word.is_empty() {
        return None;
    }
    let mut cands: Vec<&String> = columns.iter().collect();
    cands.sort_by_key(|c| std::cmp::Reverse(c.len()));
    cands
        .into_iter()
        .find(|c| {
            name_part
                .strip_prefix(c.as_str())
                .is_some_and(|after| after.is_empty() || after.starts_with(':'))
        })
        .cloned()
}

/// Sunucu hatası → `CsvDbError` (`sqlstate`, `message`, `detail`, `hint`). `where_` (değer içerir) ve `position`
/// aktarılmaz; bağlam yalnız `parse_copy_context`'e girer. Sunucuya ulaşmayan hata SQLSTATE'sizdir ve iletisi hata
/// zinciridir.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn db_error(e: &tokio_postgres::Error) -> CsvDbError {
    match e.as_db_error() {
        Some(db) => CsvDbError {
            sqlstate: Some(db.code().code().to_string()),
            message: db.message().to_string(),
            detail: db.detail().map(str::to_string),
            hint: db.hint().map(str::to_string),
        },
        None => CsvDbError { sqlstate: None, message: chain_message(e), detail: None, hint: None },
    }
}

/// pgt-core `chain_message` ile aynı: kaynak zincirinin yinelenmeyen iletileri `: ` ile.
fn chain_message(e: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![e.to_string()];
    let mut cur = e.source();
    while let Some(err) = cur {
        let text = err.to_string();
        if !parts.iter().any(|p| p.contains(&text)) {
            parts.push(text);
        }
        cur = err.source();
    }
    parts.join(": ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cols(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn context_english_and_localized() {
        let c = cols(&["id", "v"]);
        assert_eq!(parse_copy_context("COPY t, line 1234, column v: \"x\"", "t", &c), Some((1234, Some("v".into()))));
        assert_eq!(parse_copy_context("COPY t, satır 7, sütun v: \"x\"", "t", &c), Some((7, Some("v".into()))));
        assert_eq!(parse_copy_context("COPY t, line 5", "t", &c), Some((5, None)));
        // Değer kısmı kolon sayılmaz; null girdi biçimi ve `: ` sonrası.
        assert_eq!(parse_copy_context("COPY t, line 8: \"v,1\"", "t", &c), Some((8, None)));
        assert_eq!(parse_copy_context("COPY t, line 2, column id: null input", "t", &c), Some((2, Some("id".into()))));
        assert_eq!(parse_copy_context("COPY t, line 3, column v", "t", &c), Some((3, Some("v".into()))));
        // Bilinmeyen kolon → yalnız satır.
        assert_eq!(parse_copy_context("COPY t, line 4, column w: \"x\"", "t", &c), Some((4, None)));
    }

    #[test]
    fn context_comma_table_and_tricky_columns() {
        assert_eq!(parse_copy_context("COPY a, b, line 3", "a, b", &cols(&["x"])), Some((3, None)));
        assert_eq!(
            parse_copy_context("COPY a, b, line 3, column x: \"1\"", "a, b", &cols(&["x"])),
            Some((3, Some("x".into())))
        );
        let c = cols(&["x", "x: y", "boş ad"]);
        assert_eq!(parse_copy_context("COPY t, line 6, column x: y: \"v\"", "t", &c), Some((6, Some("x: y".into()))));
        assert_eq!(parse_copy_context("COPY t, line 6, column x: \"v\"", "t", &c), Some((6, Some("x".into()))));
        assert_eq!(parse_copy_context("COPY t, line 6, column boş ad: \"v\"", "t", &c), Some((6, Some("boş ad".into()))));
    }

    #[test]
    fn context_multiline_other_table_and_missing() {
        let c = cols(&["v"]);
        let plpgsql = "PL/pgSQL function f() line 3 at RAISE\nCOPY t, line 9";
        assert_eq!(parse_copy_context(plpgsql, "t", &c), Some((9, None)));
        let other = "COPY u, line 2\nCOPY t, line 11, column v: \"x\"";
        assert_eq!(parse_copy_context(other, "t", &c), Some((11, Some("v".into()))));
        assert_eq!(parse_copy_context("COPY u, line 2", "t", &c), None);
        assert_eq!(parse_copy_context("", "t", &c), None);
        assert_eq!(parse_copy_context("SQL statement \"TRUNCATE\"", "t", &c), None);
        // `COPY tt` öneki `COPY t, ` ile eşleşmez.
        assert_eq!(parse_copy_context("COPY tt, line 2", "t", &c), None);
    }

    #[test]
    fn hints_match_spec_table() {
        use CsvPhase::*;
        let rows: &[(&str, &str)] = &[
            ("22P02", HINT_22P02),
            ("22P04", HINT_22P04),
            ("22021", HINT_ENCODING),
            ("22P05", HINT_ENCODING),
            ("22001", HINT_22001),
            ("22003", HINT_22003),
            ("22007", HINT_DATETIME),
            ("22008", HINT_DATETIME),
            ("23502", HINT_23502),
            ("23505", HINT_23505),
            ("23503", HINT_23503),
            ("23514", HINT_23514),
            ("42501", HINT_42501),
            ("55P03", HINT_55P03),
            ("25006", HINT_25006),
        ];
        for (code, hint) in rows {
            for phase in [None, Some(Truncate), Some(Copy), Some(Commit)] {
                assert_eq!(hint_for(Op::Import, phase, code), Some(*hint), "{code}");
            }
        }
        assert_eq!(hint_for(Op::Import, Some(Truncate), "0A000"), Some(HINT_TRUNCATE_FK));
        assert_eq!(hint_for(Op::Import, Some(Copy), "0A000"), Some(HINT_RLS));
        assert_eq!(hint_for(Op::Import, None, "0A000"), None);
        assert_eq!(hint_for(Op::Import, Some(Commit), "0A000"), None);
        for op in [Op::Import, Op::Export] {
            assert_eq!(hint_for(op, Some(Copy), "57014"), None);
            assert_eq!(hint_for(op, Some(Copy), "XX000"), None);
            assert_eq!(hint_for(op, None, ""), None);
        }
        assert_eq!(hint_for(Op::Export, Some(Copy), "42501"), Some(HINT_EXPORT_SELECT));
        assert_eq!(hint_for(Op::Export, Some(Copy), "22P05"), Some(HINT_EXPORT_ENCODING));
        assert_eq!(hint_for(Op::Export, Some(Copy), "22P02"), None);
        // Metin ipuçlarında PG kodu ya da yer tutucu yok.
        for (_, hint) in rows {
            assert!(!hint.contains('{') && !hint.is_empty());
        }
    }

    /// Sunucuya ulaşmayan hata: SQLSTATE yok, ileti zinciri. DbError'lu yol (`where_`/`position` aktarılmaz) Docker
    /// testindedir (Task 6/9); `CsvDbError`'da o alanlar zaten yoktur.
    #[test]
    fn db_error_without_server_and_debug_hides_message() {
        let e = tokio_postgres::Error::__private_api_timeout();
        let d = db_error(&e);
        assert_eq!(d.sqlstate, None);
        assert!(!d.message.is_empty());
        assert_eq!((d.detail.as_deref(), d.hint.as_deref()), (None, None));
        let d = CsvDbError {
            sqlstate: Some("22P02".into()),
            message: "pgt_csv_deger_k4".into(),
            detail: Some("pgt_csv_deger_k4".into()),
            hint: Some("pgt_csv_deger_k4".into()),
        };
        let out = format!("{d:?}");
        assert!(!out.contains("pgt_csv_deger_k4") && out.contains("22P02"), "{out}");
    }
}
