//! Hata eşleme: COPY bağlamı, hatalı kaydın yeniden taranması ve ipuçları (Plan 33a Karar 16; Task 5–6).
//!
//! İpucu her zaman SQLSTATE'ten ve ifade evresinden seçilir; PG ileti metni ayrıştırılmaz. `CONTEXT` ayrıştırıcısı
//! dil bağımsızdır: yalnız `COPY <relname>, ` önekini, ilk ondalık sayıyı ve bilinen kolon adlarını arar; değer
//! kısmı (`: "…"`) okunmaz ve saklanmaz. Bulunan sayı PG satırıdır, kayıt değil; `pg_line_record` onu gönderilen kayda
//! çevirir (spec §13.7). PG iletisi yalnız `CsvSummary.error` içinde kullanıcıya gider; bu dosya günlük yazmaz
//! (Karar 19).

use std::path::Path;

use tokio::io::AsyncReadExt;

use crate::decode::{decode, utf8_incomplete_tail};
use crate::import::skip_bom;
use crate::jobs::JobCtl;
use crate::model::{CsvDbError, CsvEncoding, CsvFailedRecord, CsvFormat, CsvPhase};
use crate::split::{Counter, Dialect, IN_SLICE, READ_BUF, RecordEnd, RecordRules, RecordVerdict, Splitter, Visitor};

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
/// 42501 (içe aktarma): tablo INSERT/TRUNCATE yetkisi ya da eşlenmeyen `serial` (`nextval` varsayılanlı) kolonun
/// sequence `USAGE`'ı. Identity kolonu sequence'ı yetki denetimsiz kullanır (PG `NextValueExpr`); bu yüzden metinde yok.
pub const HINT_42501: &str =
    "Yetkiniz yok: tabloya INSERT ya da TRUNCATE, ya da eşlenmeyen serial kolonun sequence'ına USAGE gerekir.";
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Import,
    Export,
}

/// SQLSTATE → ipucu (spec §3.8). 0A000 evreyle ayrılır (`Truncate` → FK, `Copy` → RLS; başka evrede yok).
/// 57014 (iptal) ve bilinmeyen kodlar `None`. Dışa aktarma yalnız 42501 ve 22P05 için ipucu verir.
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
/// `COPY {relname}, ` önekiyle başlayan **ilk** satır alınır (`relname` PG'nin yazdığı nitelenmemiş addır; virgüllü ad
/// da doğru ayrılır, başka tablonun satırı eşleşmez). Önek bir satır başında aranır ama satır sonlarını kapsayabilir:
/// tablo ya da kolon adı satır sonu içerse de (PG adı olduğu gibi yazar) bağlam bulunur. Önekten sonraki ilk ondalık
/// sayı N'dir (aynı satırda olmalı). Kalan metin `, <tek sözcük> <kolon>` ise ve kolondan sonra `:`, satır sonu ya da
/// metin sonu geliyorsa kolon bilinen listeden alınır (uzun ad önce; `"x: y"` gibi adlar için). Sözcükler
/// ("line"/"satır", "column"/"sütun") okunmaz. Dilimler yalnız `find` sonuçlarıyladır: girdi ne olursa olsun panik yok.
pub(crate) fn parse_copy_context(where_: &str, relname: &str, columns: &[String]) -> Option<(u64, Option<String>)> {
    let prefix = format!("COPY {relname}, ");
    let starts = std::iter::once(0).chain(where_.match_indices('\n').map(|(i, _)| i + 1));
    let rest = starts
        .filter_map(|i| where_.get(i..))
        .find_map(|l| l.trim_start_matches(|c: char| c.is_whitespace() && c != '\n').strip_prefix(prefix.as_str()))?;
    let line_end = rest.find('\n').unwrap_or(rest.len());
    let start = rest[..line_end].find(|c: char| c.is_ascii_digit())?;
    let digits = &rest[start..];
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    let n: u64 = digits[..end].parse().ok()?;
    let column = column_after(&digits[end..], columns);
    Some((n, column))
}

/// `, <sözcük> <kolon>(:|\n|$)` → kolon (bilinen adlardan, uzun ad önce).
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
                .is_some_and(|after| after.is_empty() || after.starts_with(':') || after.starts_with(['\n', '\r']))
        })
        .cloned()
}

/// Sunucu hatası → `CsvDbError` (`sqlstate`, `message`, `detail`, `hint`). `where_` (değer içerir) ve `position`
/// aktarılmaz; bağlam yalnız `parse_copy_context`'e girer. Sunucuya ulaşmayan hata SQLSTATE'sizdir ve iletisi hata
/// zinciridir.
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

/// Dosyayı yüklemeyle aynı biçimde (BOM, aynı bölücü) ziyaretçiye verir; `done` doğru olunca okuma durur, dosya
/// sonunda `at_eof` çağrılır. İptal bayrağı her dilimde denetlenir; iptal ya da G/Ç hatası `None`.
async fn scan<V: Visitor>(
    path: &Path,
    f: &CsvFormat,
    ctl: &JobCtl,
    v: &mut V,
    done: impl Fn(&V) -> bool,
    at_eof: impl FnOnce(&mut V, &mut Splitter),
) -> Option<()> {
    let file = tokio::fs::File::open(path).await.ok()?;
    let (mut reader, _) = skip_bom(file, f.encoding).await.ok()?;
    let mut split = Splitter::new(Dialect::from_format(f));
    let mut buf = vec![0u8; READ_BUF];
    loop {
        if ctl.is_cancelled() {
            return None;
        }
        let read = reader.read(&mut buf).await.ok()?;
        if read == 0 {
            at_eof(v, &mut split);
            return Some(());
        }
        for slice in buf[..read].chunks(IN_SLICE) {
            if ctl.is_cancelled() {
                return None;
            }
            split.feed(slice, v);
            if done(v) {
                return Some(());
            }
        }
    }
}

/// Hatalı kaydın yeniden taranması (spec §3.8, Karar 16): dosya yüklemeyle aynı bölücü ve aynı `RecordRules`
/// (BOM, başlık, boş satır) ile okunur ve `n`'inci gönderilen kayıt bulunur (`n = 0` başlıktır). `line` kaydın
/// başladığı fiziksel satırdır; `raw` en çok `RAW_MAX` ham baytın seçili kodlamayla çözümüdür (kesilen UTF-8 dizisi
/// atılır; görünür kılma ön yüzün işidir, B4). Kayıt bulununca okuma durur. İptal bayrağı her dilimde denetlenir
/// (`None`); olay gönderilmez. Dosya açılamaz ya da kayıt yoksa `None`; `column` çağıranındır. `k_hint` izdüşümün
/// K'sidir (eşleme uzunluğu): numaralandırma izdüşümünkiyle aynı kalır (ilk kayıt boş satırsa ya da başlık K'ye
/// uymuyorsa da).
pub(crate) async fn rescan_record(
    path: &Path,
    f: &CsvFormat,
    k_hint: Option<u32>,
    n: u64,
    ctl: &JobCtl,
) -> Option<CsvFailedRecord> {
    let mut counter = Counter::new(Dialect::from_format(f), f.header, k_hint, Some(n));
    scan(path, f, ctl, &mut counter, |c| c.found().is_some(), |c, s| {
        // Satır sonsuz son kayıt ya da kapanmamış tırnakla biten hedef.
        let _ = c.finish(s);
    })
    .await?;
    let found = counter.take_found()?;
    let mut raw = found.raw.as_slice();
    if found.truncated && f.encoding == CsvEncoding::Utf8 {
        raw = &raw[..raw.len() - utf8_incomplete_tail(raw)];
    }
    let (raw, _) = decode(raw, f.encoding);
    Some(CsvFailedRecord { record: found.record, line: found.line, raw, raw_truncated: found.truncated, column: None })
}

/// PG'nin `COPY …, line N` sayacının **gönderilen akış** üzerindeki taklidi (spec §9.1 riski gerçekleşti; §13).
///
/// PG (`CopyReadLineText`, CSV) her kayıt için sayacı bir artırır ve ek olarak tırnak içindeki satır sonu baytlarını
/// sayar: satır sonu türü henüz bilinmezken (ilk gönderilen kayıt) `\r`, sonra (`\n`; istemci her kaydı `\n` ile
/// bitirir) `\n`. Sayılan baytlar yalnız gönderilen (seçili) alanlardadır; başlık ve atlanan boş satırlar
/// gönderilmez. Hata kaydın tamamı okunduktan sonra verildiği için `N` kaydın son satırıdır: `N`, birikimli sayının
/// ilk kez `N`'e ulaştığı kayıttır.
struct PgLines<'a> {
    d: Dialect,
    selected: &'a [bool],
    rules: RecordRules,
    target: u64,
    /// Biten gönderilen kayıtların birikimli PG satır sayısı.
    lines: u64,
    /// PG satır sonu türünü öğrendi (`\n`): ilk gönderilen kayıt bitti.
    eol_known: bool,
    /// Bu kaydın seçili alanlarındaki tırnak içi satır sonu sayısı.
    extra: u64,
    q: QuoteState,
    found: Option<u64>,
}

/// Alan içi tırnak durumu (bölücünün tırnaklı durumlarının aynısı; alan başında `Out`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum QuoteState {
    Out,
    In,
    /// `e ≠ q` iken tırnak içinde `e` görüldü.
    InEsc,
    /// `e = q` iken tırnak içinde `q` görüldü (kapanış ya da `""`).
    InQuote,
}

impl<'a> PgLines<'a> {
    fn new(d: Dialect, header: bool, selected: &'a [bool], target: u64) -> Self {
        PgLines {
            d,
            selected,
            // K izdüşümünkiyle aynı (seçim uzunluğu = eşleme uzunluğu).
            rules: RecordRules::new(header, Some(u32::try_from(selected.len()).unwrap_or(u32::MAX))),
            target,
            lines: 0,
            eol_known: false,
            extra: 0,
            q: QuoteState::Out,
            found: None,
        }
    }

    fn step(&mut self, b: u8) {
        let Dialect { q, e, .. } = self.d;
        let eol = if self.eol_known { b'\n' } else { b'\r' };
        loop {
            match self.q {
                QuoteState::Out => {
                    if b == q {
                        self.q = QuoteState::In;
                    }
                    return;
                }
                QuoteState::In => {
                    if e != q && b == e {
                        self.q = QuoteState::InEsc;
                    } else if b == q {
                        self.q = if e == q { QuoteState::InQuote } else { QuoteState::Out };
                    } else if b == eol {
                        self.extra += 1;
                    }
                    return;
                }
                QuoteState::InEsc => {
                    self.q = QuoteState::In;
                    if b == q || b == e {
                        return;
                    }
                }
                QuoteState::InQuote => {
                    if b == q {
                        self.q = QuoteState::In;
                        return;
                    }
                    self.q = QuoteState::Out;
                }
            }
        }
    }
}

impl Visitor for PgLines<'_> {
    fn bytes(&mut self, field: u32, data: &[u8]) {
        if self.found.is_none() && self.selected.get(field as usize).copied().unwrap_or(false) {
            for &b in data {
                self.step(b);
            }
        }
    }

    fn field_end(&mut self, _: u32, _: bool) {
        self.q = QuoteState::Out;
    }

    fn record_end(&mut self, r: &RecordEnd) {
        let extra = std::mem::take(&mut self.extra);
        if self.found.is_some() {
            return;
        }
        match self.rules.judge(r) {
            RecordVerdict::Header | RecordVerdict::Skip => {}
            RecordVerdict::Data { record } | RecordVerdict::Shape { record, .. } => {
                self.lines += 1 + extra;
                self.eol_known = true;
                if self.lines >= self.target {
                    self.found = Some(record);
                }
            }
        }
    }
}

/// PG'nin bildirdiği `line N`'e karşılık gelen gönderilen kayıt numarası (`selected` = izdüşüm seçimi). Dosya
/// sonuna dek bulunamazsa, iptalde ya da G/Ç hatasında `None`.
pub(crate) async fn pg_line_record(
    path: &Path,
    f: &CsvFormat,
    selected: &[bool],
    n: u64,
    ctl: &JobCtl,
) -> Option<u64> {
    let mut v = PgLines::new(Dialect::from_format(f), f.header, selected, n);
    scan(path, f, ctl, &mut v, |v| v.found.is_some(), |v, s| {
        let _ = s.finish(v);
    })
    .await?;
    v.found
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

    /// Satır sonu içeren tablo ve kolon adları (PG adı olduğu gibi yazar); `\r\n`; hiçbir girdide panik yok.
    #[test]
    fn context_names_with_newlines_never_panic() {
        let c = cols(&["v", "x\ny"]);
        assert_eq!(parse_copy_context("COPY a\nb, line 3, column v: \"1\"", "a\nb", &c), Some((3, Some("v".into()))));
        assert_eq!(parse_copy_context("f() line 1\nCOPY a\nb, line 4", "a\nb", &c), Some((4, None)));
        assert_eq!(parse_copy_context("COPY t, line 5, column x\ny: \"q\"", "t", &c), Some((5, Some("x\ny".into()))));
        assert_eq!(parse_copy_context("COPY t, line 6, column v\nPL/pgSQL function f()", "t", &c), Some((6, Some("v".into()))));
        assert_eq!(parse_copy_context("COPY t, line 7, column v\r\nx", "t", &c), Some((7, Some("v".into()))));
        // Sayı önek satırında olmalı; başka tablonun satırı eşleşmez.
        assert_eq!(parse_copy_context("COPY t, \nline 8", "t", &c), None);
        assert_eq!(parse_copy_context("COPY a, line 2", "a\nb", &c), None);
        for s in ["", "\n", "COPY", "COPY t,", "COPY t, ", "COPY t, line", "\nCOPY t, ş9", "COPY t, line 9, ", "COPY t, line 9, column"] {
            let _ = parse_copy_context(s, "t", &c);
            let _ = parse_copy_context(s, "", &c);
            let _ = parse_copy_context(s, "t\n", &[]);
        }
        assert_eq!(parse_copy_context("COPY t, line 99999999999999999999999", "t", &c), None);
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

    /// Sunucuya ulaşmayan hata: SQLSTATE yok, ileti zinciri. DbError'lu yol (gerçek sqlstate, ileti,
    /// DETAIL ve HINT; `where_`/`position` aktarılmaz) `tests/import.rs` Docker testlerindedir.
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

    /// BOM + başlık + her 100. kayıttan önce iki boş satır + her 7. kayıtta çok satırlı tırnaklı alan; `bad` kaydında
    /// `id` = `x`. İkinci değer: her kaydın başladığı fiziksel satır (dizin = kayıt − 1).
    ///
    /// İkizi `tests/import.rs`'tedir (Docker testi; bütünleşik test bu modüle erişemez). İkisi aynı baytları üretmeli.
    fn hard_file(total: u64, bad: u64) -> (Vec<u8>, Vec<u64>) {
        let mut v = b"\xEF\xBB\xBFid,v\r\n".to_vec();
        let mut line = 2u64;
        let mut lines = Vec::new();
        for i in 1..=total {
            if i % 100 == 0 {
                v.extend_from_slice(b"\n\r\n");
                line += 2;
            }
            lines.push(line);
            let id = if i == bad { "x".to_string() } else { i.to_string() };
            if i % 7 == 0 {
                v.extend(format!("{id},\"çok\nsatırlı\r\nalan {i}\"\n").bytes());
                line += 3;
            } else {
                v.extend(format!("{id},düz {i}\r\n").bytes());
                line += 1;
            }
        }
        (v, lines)
    }

    fn write(dir: &tempfile::TempDir, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.path().join("a.csv");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[tokio::test]
    async fn rescan_finds_record_after_bom_header_blank_and_multiline() {
        let dir = tempfile::tempdir().unwrap();
        let (bytes, lines) = hard_file(1300, 1234);
        let path = write(&dir, &bytes);
        let (f, ctl) = (CsvFormat::default(), JobCtl::default());
        let r = rescan_record(&path, &f, None,1234, &ctl).await.unwrap();
        assert_eq!((r.record, r.line, r.raw.as_str(), r.raw_truncated), (1234, lines[1233], "x,düz 1234", false));
        assert_eq!(r.column, None);
        // Fiziksel satır, çok satırlı alanlar ve boş satırlar yüzünden kayıt numarasından büyüktür.
        assert!(r.line > 1234 + 1);
        let r = rescan_record(&path, &f, None,1232, &ctl).await.unwrap();
        assert_eq!((r.line, r.raw.as_str()), (lines[1231], "1232,\"çok\nsatırlı\r\nalan 1232\""));
        assert_eq!(rescan_record(&path, &f, None,1300, &ctl).await.unwrap().line, lines[1299]);
        assert_eq!(rescan_record(&path, &f, None,0, &ctl).await.unwrap().raw, "id,v");
        assert!(rescan_record(&path, &f, None,1301, &ctl).await.is_none());
        assert!(rescan_record(&dir.path().join("yok.csv"), &f, None,1, &ctl).await.is_none());
        // İptal → `None`.
        ctl.cancel();
        assert!(rescan_record(&path, &f, None,1234, &ctl).await.is_none());
    }

    /// `k_hint` (eşleme uzunluğu) ile yeniden tarama izdüşümün numaralandırmasını izler: K = 2 iken baştaki boş satır
    /// atlanır; ipucusuz K = 1 olur ve numaralar kayar. Başlık K'ye uymazsa 0. kayıt başlıktır.
    #[tokio::test]
    async fn rescan_k_hint_matches_projection() {
        let dir = tempfile::tempdir().unwrap();
        let ctl = JobCtl::default();
        let no_header = CsvFormat { header: false, ..CsvFormat::default() };
        let path = write(&dir, b"\n1,2\n3,x\n");
        let r = rescan_record(&path, &no_header, Some(2), 2, &ctl).await.unwrap();
        assert_eq!((r.record, r.line, r.raw.as_str()), (2, 3, "3,x"));
        assert_eq!(rescan_record(&path, &no_header, None, 2, &ctl).await.unwrap().raw, "1,2");
        // PG satır eşlemesi de aynı K'yi kullanır.
        assert_eq!(pg_line_record(&path, &no_header, &[true, true], 2, &ctl).await, Some(2));
        let path = write(&dir, b"a,b\n1,2,3\n");
        let r = rescan_record(&path, &CsvFormat::default(), Some(3), 0, &ctl).await.unwrap();
        assert_eq!((r.record, r.raw.as_str()), (0, "a,b"));
    }

    #[tokio::test]
    async fn rescan_truncates_long_record_and_decodes() {
        let dir = tempfile::tempdir().unwrap();
        let ctl = JobCtl::default();
        let no_header = CsvFormat { header: false, ..CsvFormat::default() };
        // 5000 baytlık kayıt 4096'da kesilir; yarım kalan UTF-8 dizisi atılır.
        let mut bytes = b"a\nb".to_vec();
        bytes.extend("ş".repeat(2500).bytes());
        bytes.extend_from_slice(b"\nc\n");
        let path = write(&dir, &bytes);
        let r = rescan_record(&path, &no_header, None,2, &ctl).await.unwrap();
        assert!(r.raw_truncated);
        assert_eq!((r.record, r.line), (2, 2));
        assert_eq!(r.raw.len(), 4095);
        assert!(r.raw.starts_with("bş") && !r.raw.contains('\u{FFFD}'));
        assert_eq!(rescan_record(&path, &no_header, None,3, &ctl).await.unwrap().raw, "c");
        // WIN1254: Türkçe harfler; BOM bu kodlamada atlanmaz.
        let path = write(&dir, b"1,\xD0\xDD\xDE\xF0\xFD\xFE\n2,x");
        let win = CsvFormat { encoding: CsvEncoding::Win1254, ..no_header.clone() };
        let r = rescan_record(&path, &win, None,1, &ctl).await.unwrap();
        assert_eq!((r.raw.as_str(), r.raw_truncated), ("1,ĞİŞğış", false));
        assert_eq!(rescan_record(&path, &win, None,2, &ctl).await.unwrap().raw, "2,x");
        // Kapanmamış tırnakla biten hedef kayıt da bulunur.
        let path = write(&dir, b"a,b\n1,\"acik\nsatir");
        let r = rescan_record(&path, &CsvFormat::default(), None,1, &ctl).await.unwrap();
        assert_eq!((r.line, r.raw.as_str()), (2, "1,\"acik\nsatir"));
    }

    /// PG satır sayacı: kayıt başına 1 + seçili alanlarda tırnak içi satır sonu (ilk kayıtta `\r`, sonra `\n`).
    #[tokio::test]
    async fn pg_line_maps_to_sent_record() {
        let dir = tempfile::tempdir().unwrap();
        let (f, ctl) = (CsvFormat::default(), JobCtl::default());
        let (bytes, _) = hard_file(1300, 1234);
        let path = write(&dir, &bytes);
        let both = [true, true];
        // Her 7. kayıt 2 tırnak içi `\n` taşır: kayıt k'nin sonu k + 2·⌊k/7⌋.
        let at = |n| pg_line_record(&path, &f, &both, n, &ctl);
        assert_eq!(at(1586).await, Some(1234));
        assert_eq!(at(1585).await, Some(1233));
        for n in 1582..=1584 {
            assert_eq!(at(n).await, Some(1232), "{n}");
        }
        assert_eq!(at(1).await, Some(1));
        assert_eq!(at(9).await, Some(7));
        assert_eq!(at(10).await, Some(8));
        assert_eq!(at(1300 + 2 * 185).await, Some(1300));
        assert_eq!(at(1300 + 2 * 185 + 1).await, None);
        // Seçilmeyen alanın satır sonları gönderilmez, sayılmaz.
        assert_eq!(pg_line_record(&path, &f, &[true, false], 1234, &ctl).await, Some(1234));

        // İlk kayıtta satır sonu türü bilinmez: tırnak içi `\r` sayılır, `\n` sayılmaz. Sonra yalnız `\n` sayılır;
        // tek başına `\r` sayılmaz.
        let path = write(&dir, b"id,v,w\n1,\"a\r\rb\nc\",s\n2,\"b\rc\",\"u\nv\"\nx,c,z\n");
        let sel = [true, true, false];
        let at = |n| pg_line_record(&path, &f, &sel, n, &ctl);
        assert_eq!((at(3).await, at(4).await, at(5).await, at(6).await), (Some(1), Some(2), Some(3), None));
        ctl.cancel();
        assert_eq!(at(5).await, None);
    }
}
