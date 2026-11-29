//! Önizleme (`csv_inspect`), alan sayısı yoklaması ve `FileStamp` okuma (Plan 33a Karar 7; Task 3).
//!
//! Önizleme yüklemeyle aynı bölücüyü ve aynı `RecordRules`'u kullanır; bu yüzden satırların `record` numarası
//! PG'nin `line N`'iyle ve hatalı kayıt taramasıyla aynıdır (Karar 6). Komut sunucu açmaz ve kilitten bağımsızdır.
//! Dosya içeriği hiçbir yere (günlük, disk) yazılmaz; bu dosya günlük yazmaz (Karar 19).

use std::fs::Metadata;
use std::path::Path;
use std::time::UNIX_EPOCH;

use tokio::io::AsyncReadExt;

use crate::decode::{decode, suggest_delimiter, suggest_encoding, utf8_incomplete_tail};
use crate::error::CsvError;
use crate::model::{
    CsvEncoding, CsvFormat, CsvPreview, CsvPreviewCell, CsvPreviewRow, CsvShapeError, CsvSuggestion, FileStamp,
};
use crate::split::{Dialect, IN_SLICE, RecordEnd, RecordRules, RecordVerdict, Splitter, Visitor, strip_bom, unquote};
use crate::validate::{PATH_NOT_ABSOLUTE_MSG, first_error, validate_format};

/// Önizlemede okunan en çok bayt (dosyanın başı).
pub(crate) const PREVIEW_BYTES: usize = 1024 * 1024;
/// Önizlemede gösterilen en çok veri kaydı (komut parametresi değildir).
pub(crate) const PREVIEW_ROWS: usize = 50;
/// Hücre başına tutulan en çok ham bayt.
pub(crate) const CELL_RAW_MAX: usize = 4096;
/// Hücre gösterim kırpması (karakter).
pub(crate) const CELL_CHARS: usize = 200;
/// Tutulan en çok alan sayısı uyuşmazlığı.
pub(crate) const SHAPE_ERRORS_MAX: usize = 5;

/// Dosyanın üst verisi; klasör ya da okunamayan yol `InvalidSource` olur (ileti ve yol aktarılmaz).
async fn file_meta(path: &Path) -> Result<Metadata, CsvError> {
    let meta = tokio::fs::metadata(path).await.map_err(|e| CsvError::invalid_source(&e))?;
    if !meta.is_file() {
        return Err(CsvError::InvalidSource { hint: None });
    }
    Ok(meta)
}

fn stamp_of(meta: &Metadata) -> FileStamp {
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0);
    FileStamp { size: meta.len(), modified_ms }
}

/// Dosya damgası (`metadata`): boyut ve değişiklik zamanı (UNIX ms, okunamazsa 0).
pub(crate) async fn file_stamp(path: &Path) -> Result<FileStamp, CsvError> {
    Ok(stamp_of(&file_meta(path).await?))
}

/// Dosyanın ilk en çok `max` baytı. Açma ve okuma hataları `InvalidSource`'tur.
pub(crate) async fn read_head(path: &Path, max: usize) -> Result<Vec<u8>, CsvError> {
    let file = tokio::fs::File::open(path).await.map_err(|e| CsvError::invalid_source(&e))?;
    let mut head = Vec::with_capacity(max.min(PREVIEW_BYTES));
    file.take(max as u64).read_to_end(&mut head).await.map_err(|e| CsvError::invalid_source(&e))?;
    Ok(head)
}

/// İlk kaydın alan sayısını bulan ziyaretçi (K kuralı `RecordRules`'tadır).
struct FirstRecord {
    rules: RecordRules,
}

impl Visitor for FirstRecord {
    fn bytes(&mut self, _: u32, _: &[u8]) {}
    fn field_end(&mut self, _: u32, _: bool) {}
    fn record_end(&mut self, r: &RecordEnd) {
        if self.rules.k().is_none() {
            self.rules.judge(r);
        }
    }
}

/// Alan sayısı K (Karar 13, B13): en çok `PREVIEW_BYTES` okunur, BOM atlanır; başlık varsa başlığın, yoksa ilk
/// kaydın alan sayısı. İlk kayıt okunan baytlarda bitmezse (ya da kapanmamış tırnakla biterse, dosya boşsa) `None`;
/// uzunluk denetimi o zaman akışa kalır.
pub(crate) async fn probe_field_count(path: &Path, f: &CsvFormat) -> Result<Option<u32>, CsvError> {
    let head = read_head(path, PREVIEW_BYTES).await?;
    let eof = head.len() < PREVIEW_BYTES;
    let (_, skip) = strip_bom(&head, f.encoding);
    let mut sp = Splitter::new(Dialect::from_format(f));
    let mut v = FirstRecord { rules: RecordRules::new(f.header, None) };
    for chunk in head[skip..].chunks(IN_SLICE) {
        sp.feed(chunk, &mut v);
        if v.rules.k().is_some() {
            return Ok(v.rules.k());
        }
    }
    if eof {
        let _ = sp.finish(&mut v);
    }
    Ok(v.rules.k())
}

/// Ham hücre: en çok `CELL_RAW_MAX` bayt.
#[derive(Default)]
struct RawCell {
    raw: Vec<u8>,
    capped: bool,
    quoted: bool,
}

/// Önizleme ziyaretçisi: ilk `PREVIEW_ROWS` veri kaydının hücrelerini, başlığı, ilk `SHAPE_ERRORS_MAX`
/// uyuşmazlığı toplar. Satırlar yalnız alan sayısı K'ye uyan veri kayıtlarıdır; uyuşmayanlar `shape_errors`'a girer.
struct PreviewCollector {
    d: Dialect,
    enc: CsvEncoding,
    null: Vec<u8>,
    rules: RecordRules,
    cur: Vec<RawCell>,
    header: Option<Vec<String>>,
    rows: Vec<CsvPreviewRow>,
    shape_errors: Vec<CsvShapeError>,
    invalid: bool,
    /// 50 kayıttan sonra da veri kaydı görüldü.
    more: bool,
}

fn u32_sat(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl PreviewCollector {
    fn new(d: Dialect, f: &CsvFormat) -> Self {
        PreviewCollector {
            d,
            enc: f.encoding,
            null: f.null_string.as_bytes().to_vec(),
            rules: RecordRules::new(f.header, None),
            cur: Vec::new(),
            header: None,
            rows: Vec::new(),
            shape_errors: Vec::new(),
            invalid: false,
            more: false,
        }
    }

    /// Bu kayıtta hücresi tutulan alan mı? Başlık ve ilk kayıt (K henüz yok) tümüyle, sonrakiler ilk K alanıyla.
    /// 50 satır dolduktan sonra hücre tutulmaz.
    fn keeps(&self, field: u32) -> bool {
        if self.rules.header_pending() {
            return true;
        }
        if self.rows.len() >= PREVIEW_ROWS {
            return false;
        }
        self.rules.k().is_none_or(|k| field < k)
    }

    fn cell(&mut self, field: u32) -> &mut RawCell {
        let i = field as usize;
        while self.cur.len() <= i {
            self.cur.push(RawCell::default());
        }
        &mut self.cur[i]
    }

    fn text(&mut self, raw: &[u8], capped: bool) -> String {
        let mut value = unquote(raw, &self.d);
        if capped && self.enc == CsvEncoding::Utf8 {
            // Kırpma çok baytlı diziyi bölmüşse sahte `invalid` çıkmasın.
            value.truncate(value.len() - utf8_incomplete_tail(&value));
        }
        let (s, invalid) = decode(&value, self.enc);
        self.invalid |= invalid;
        s
    }
}

impl Visitor for PreviewCollector {
    fn bytes(&mut self, field: u32, data: &[u8]) {
        if !self.keeps(field) {
            return;
        }
        let cell = self.cell(field);
        // Başlık hücresi de en çok `CELL_RAW_MAX` ham bayt tutar (bellek); boşlukları kırpılmaz (ASCII kırpma ön yüz
        // eşlemesinin 2. kademesidir, §13.3). PG kolon adı 63 baytı aşmadığı için kesilen ad zaten eşleşmez.
        let room = CELL_RAW_MAX - cell.raw.len();
        if data.len() > room {
            cell.capped = true;
        }
        cell.raw.extend_from_slice(&data[..data.len().min(room)]);
    }

    fn field_end(&mut self, field: u32, quoted: bool) {
        if self.keeps(field) {
            self.cell(field).quoted = quoted;
        }
    }

    fn record_end(&mut self, r: &RecordEnd) {
        let cells = std::mem::take(&mut self.cur);
        match self.rules.judge(r) {
            RecordVerdict::Header => {
                let names = cells.into_iter().map(|c| self.text(&c.raw, c.capped)).collect();
                self.header = Some(names);
            }
            RecordVerdict::Skip => {}
            RecordVerdict::Data { record } => {
                if self.rows.len() >= PREVIEW_ROWS {
                    self.more = true;
                    return;
                }
                let mut out = Vec::with_capacity(cells.len());
                for c in cells {
                    let null = !c.quoted && !c.capped && c.raw == self.null;
                    let full = self.text(&c.raw, c.capped);
                    let mut chars = full.char_indices();
                    let cut = chars.nth(CELL_CHARS).map(|(i, _)| i);
                    let text = match cut {
                        Some(i) => full[..i].to_string(),
                        None => full,
                    };
                    out.push(CsvPreviewCell { text, null, quoted: c.quoted, truncated: c.capped || cut.is_some() });
                }
                self.rows.push(CsvPreviewRow { record: u32_sat(record), line: u32_sat(r.start_line), cells: out });
            }
            RecordVerdict::Shape { record, expected, found } => {
                if self.rows.len() >= PREVIEW_ROWS {
                    self.more = true;
                }
                if self.shape_errors.len() < SHAPE_ERRORS_MAX {
                    self.shape_errors.push(CsvShapeError {
                        record: u32_sat(record),
                        line: u32_sat(r.start_line),
                        expected,
                        found,
                    });
                }
            }
        }
    }
}

/// `csv_inspect` gövdesi (Karar 7). Sıra: biçim (`validate_format`, ilk hata) → mutlak yol → `metadata` → ilk 1 MiB
/// → BOM + bölücü + çözücü.
pub(crate) async fn inspect(path: &str, format: &CsvFormat) -> Result<CsvPreview, CsvError> {
    first_error(validate_format(format))?;
    let dialect = Dialect::from_format(format);
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(CsvError::InvalidRequest { path: "path".into(), message: PATH_NOT_ABSOLUTE_MSG.into() });
    }
    let meta = file_meta(path).await?;
    let head = read_head(path, PREVIEW_BYTES).await?;
    // Dosya sonu okundu mu: okunan baytlar sınırın altında ya da dosya en çok sınır kadar.
    let eof = head.len() < PREVIEW_BYTES || meta.len() <= PREVIEW_BYTES as u64;

    let (bom, skip) = strip_bom(&head, format.encoding);
    let mut sp = Splitter::new(dialect);
    let mut c = PreviewCollector::new(dialect, format);
    sp.feed(&head[skip..], &mut c);
    // Sınırda yarım kalan kayıt bildirilmez (bölücü kaydı yalnız satır sonunda bitirir). Dosya sonunda satır sonsuz
    // son kayıt `finish` ile biter; kapanmamış tırnakla biten kayıt gösterilmez.
    let unterminated = eof && sp.finish(&mut c).is_err();
    let truncated = !eof || unterminated || c.more;

    Ok(CsvPreview {
        file_size: meta.len(),
        file_stamp: stamp_of(&meta),
        suggested: CsvSuggestion {
            encoding: suggest_encoding(&head, bom, eof),
            delimiter: suggest_delimiter(&head, dialect.q).to_string(),
        },
        bom,
        field_count: c.rules.k().unwrap_or(0),
        header: if format.header { c.header } else { None },
        empty_lines_skipped: c.rules.empty_skipped(),
        rows: c.rows,
        shape_errors: c.shape_errors,
        invalid_bytes: c.invalid,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pgt_core::ErrorPayload;

    fn fmt(delimiter: &str, header: bool) -> CsvFormat {
        CsvFormat { delimiter: delimiter.into(), header, ..CsvFormat::default() }
    }

    fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> String {
        let p = dir.path().join(name);
        std::fs::write(&p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    }

    fn texts(p: &CsvPreview) -> Vec<Vec<String>> {
        p.rows.iter().map(|r| r.cells.iter().map(|c| c.text.clone()).collect()).collect()
    }

    #[tokio::test]
    async fn query_tool_export_format() {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("id;ad;şehir\r\n1;Ali;İzmir\r\n2;\"Ay;şe\";Muğla\r\n".as_bytes());
        let path = write(&dir, "qt.csv", &bytes);
        let p = inspect(&path, &fmt(";", true)).await.unwrap();
        assert!(p.bom);
        assert_eq!(p.suggested, CsvSuggestion { encoding: CsvEncoding::Utf8, delimiter: ";".into() });
        assert_eq!(p.header, Some(vec!["id".to_string(), "ad".into(), "şehir".into()]));
        assert_eq!(p.field_count, 3);
        assert_eq!(texts(&p), vec![vec!["1", "Ali", "İzmir"], vec!["2", "Ay;şe", "Muğla"]]);
        assert_eq!((p.rows[0].record, p.rows[0].line, p.rows[1].record, p.rows[1].line), (1, 2, 2, 3));
        assert!(p.rows[1].cells[1].quoted && !p.rows[1].cells[0].quoted);
        assert!(!p.invalid_bytes && !p.truncated && p.shape_errors.is_empty());
        assert_eq!(p.file_size, bytes.len() as u64);
    }

    #[tokio::test]
    async fn null_versus_empty_string() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(&dir, "n.csv", b"a,b,c\n,\"\",x\n");
        let p = inspect(&path, &fmt(",", true)).await.unwrap();
        let cells = &p.rows[0].cells;
        assert!(cells[0].null && !cells[0].quoted && cells[0].text.is_empty());
        assert!(!cells[1].null && cells[1].quoted && cells[1].text.is_empty());
        assert!(!cells[2].null);

        let path = write(&dir, "n2.csv", b"\\N,\"\\N\",\n");
        let f = CsvFormat { null_string: "\\N".into(), ..fmt(",", false) };
        let p = inspect(&path, &f).await.unwrap();
        let cells = &p.rows[0].cells;
        assert!(cells[0].null && cells[0].text == "\\N");
        assert!(!cells[1].null && cells[1].quoted && cells[1].text == "\\N");
        // NULL dizgesi `\N` iken tırnaksız boş alan NULL değildir.
        assert!(!cells[2].null && cells[2].text.is_empty());
        assert!(p.header.is_none());
    }

    #[tokio::test]
    async fn sixty_records_show_fifty() {
        let dir = tempfile::tempdir().unwrap();
        let body: String = (1..=60).map(|i| format!("{i},v{i}\n")).collect();
        let path = write(&dir, "60.csv", body.as_bytes());
        let p = inspect(&path, &fmt(",", false)).await.unwrap();
        assert_eq!(p.rows.len(), PREVIEW_ROWS);
        assert_eq!(p.rows[49].record, 50);
        assert!(p.truncated);

        let body: String = (1..=50).map(|i| format!("{i},v{i}\n")).collect();
        let path = write(&dir, "50.csv", body.as_bytes());
        let p = inspect(&path, &fmt(",", false)).await.unwrap();
        assert_eq!(p.rows.len(), 50);
        assert!(!p.truncated);
    }

    #[tokio::test]
    async fn partial_record_at_one_mib_is_hidden() {
        let dir = tempfile::tempdir().unwrap();
        // Her kayıt 30 001 bayt: 1 MiB içinde 34 tam kayıt, 35'inci sınırda yarım kalır.
        let rec = format!("{}\n", "x".repeat(30_000));
        let body = rec.repeat(40);
        let path = write(&dir, "big.csv", body.as_bytes());
        let p = inspect(&path, &fmt(",", false)).await.unwrap();
        let complete = PREVIEW_BYTES / rec.len();
        assert_eq!(p.rows.len(), complete);
        assert_eq!(p.rows.last().unwrap().record as usize, complete);
        assert!(p.truncated);
        assert_eq!(p.file_size, body.len() as u64);
        let cell = &p.rows[0].cells[0];
        assert!(cell.truncated && cell.text.chars().count() == CELL_CHARS);
    }

    #[tokio::test]
    async fn shape_errors_first_five() {
        let dir = tempfile::tempdir().unwrap();
        let mut body = String::from("a,b\n1,2\n");
        for i in 0..7 {
            body.push_str(&format!("{i}\n"));
        }
        body.push_str("3,4\n");
        let path = write(&dir, "s.csv", body.as_bytes());
        let p = inspect(&path, &fmt(",", true)).await.unwrap();
        assert_eq!(p.shape_errors.len(), SHAPE_ERRORS_MAX);
        assert_eq!(p.shape_errors[0], CsvShapeError { record: 2, line: 3, expected: 2, found: 1 });
        assert_eq!(p.shape_errors[4].record, 6);
        // Uyuşmayan kayıtlar satır olarak gösterilmez ama numaralanır: son satır 9'uncu kayıttır.
        assert_eq!(p.rows.iter().map(|r| r.record).collect::<Vec<_>>(), vec![1, 9]);
    }

    #[tokio::test]
    async fn empty_lines_are_counted() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(&dir, "e.csv", b"a,b\n\n1,2\n\r\n\n3,4\n");
        let p = inspect(&path, &fmt(",", true)).await.unwrap();
        assert_eq!(p.empty_lines_skipped, 3);
        assert_eq!(texts(&p), vec![vec!["1", "2"], vec!["3", "4"]]);
        assert_eq!((p.rows[1].record, p.rows[1].line), (2, 6));
    }

    #[tokio::test]
    async fn long_cell_is_cut_at_200_chars() {
        let dir = tempfile::tempdir().unwrap();
        let long = "ş".repeat(300);
        let path = write(&dir, "l.csv", format!("{long},kısa\n").as_bytes());
        let p = inspect(&path, &fmt(",", false)).await.unwrap();
        let c = &p.rows[0].cells;
        assert_eq!(c[0].text, "ş".repeat(CELL_CHARS));
        assert!(c[0].truncated && !c[1].truncated && !p.invalid_bytes);
        // 4 KiB'ı aşan ham hücre çok baytlı dizinin ortasında kesilse de (`a` + `ş`…: 4096'ncı bayt `ş`'nin ilk
        // baytı) geçersiz bayt sayılmaz.
        let huge = "ş".repeat(3000);
        let path = write(&dir, "h.csv", format!("a{huge}\n").as_bytes());
        let p = inspect(&path, &fmt(",", false)).await.unwrap();
        assert!(p.rows[0].cells[0].truncated && !p.invalid_bytes);
    }

    /// Başlık hücresi 4 KiB ham baytta kesilir (yarım UTF-8 dizisi atılır); baştaki/sondaki boşluk kırpılmaz.
    #[tokio::test]
    async fn header_cell_is_capped_not_trimmed() {
        let dir = tempfile::tempdir().unwrap();
        let long = format!("a{}", "ş".repeat(3000));
        let path = write(&dir, "hc.csv", format!("{long}, id \n1,2\n").as_bytes());
        let p = inspect(&path, &fmt(",", true)).await.unwrap();
        let header = p.header.unwrap();
        assert_eq!(header[0].len(), CELL_RAW_MAX - 1);
        assert!(header[0].starts_with("aş") && !header[0].contains('\u{FFFD}') && !p.invalid_bytes);
        assert_eq!(header[1], " id ");
        assert_eq!(p.field_count, 2);
    }

    /// Dosya sonunda yarım kalan UTF-8 dizisi geçersizdir: öneri `WIN1254`.
    #[tokio::test]
    async fn truncated_utf8_at_eof_suggests_win1254() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(&dir, "t.csv", b"ad,il\nx,\xC4");
        assert_eq!(inspect(&path, &fmt(",", true)).await.unwrap().suggested.encoding, CsvEncoding::Win1254);
        let path = write(&dir, "u.csv", "ad,il\nx,ğ".as_bytes());
        assert_eq!(inspect(&path, &fmt(",", true)).await.unwrap().suggested.encoding, CsvEncoding::Utf8);
    }

    #[tokio::test]
    async fn bom_with_single_byte_encoding_stays_in_header() {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("Şehir;b\n1;2\n".as_bytes());
        let path = write(&dir, "b.csv", &bytes);
        let f = CsvFormat { encoding: CsvEncoding::Win1254, ..fmt(";", true) };
        let p = inspect(&path, &f).await.unwrap();
        assert!(p.bom);
        let first = &p.header.as_ref().unwrap()[0];
        // BOM baytları başlığa girer (CP1254: ï » ¿); UTF-8 `Ş`'nin 0x9E baytı CP1254'te tanımsızdır.
        assert!(first.starts_with("ï»¿"), "{first:?}");
        assert!(first.contains('\u{FFFD}') && p.invalid_bytes);
        assert_eq!(p.suggested.encoding, CsvEncoding::Utf8);
    }

    #[tokio::test]
    async fn source_errors_have_no_path() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("pgt_csv_yol_m7.csv").to_string_lossy().into_owned();
        let folder = dir.path().to_string_lossy().into_owned();
        for path in [&missing, &folder] {
            let e = inspect(path, &CsvFormat::default()).await.unwrap_err();
            let p = ErrorPayload::from(&e);
            assert_eq!(p.code, "invalid_source");
            assert!(!p.message.contains("pgt_csv_yol_m7") && p.detail.is_none());
        }
        let e = inspect("pgt_csv_yol_m7.csv", &CsvFormat::default()).await.unwrap_err();
        let p = ErrorPayload::from(&e);
        assert_eq!((p.code.as_str(), p.detail.as_deref()), ("invalid_request", Some("path")));
        assert!(!p.message.contains("pgt_csv_yol_m7"));
        // Biçim denetimi yoldan önce gelir.
        let e = inspect("göreli", &fmt(";;", true)).await.unwrap_err();
        assert_eq!(ErrorPayload::from(&e).detail.as_deref(), Some("format.delimiter"));
        // Ayırıcı ile tırnak aynı olamaz (geçici `check_dialect` bunu denetlemiyordu).
        let same = CsvFormat { quote: ";".into(), ..fmt(";", true) };
        let p = ErrorPayload::from(&inspect("göreli", &same).await.unwrap_err());
        assert_eq!((p.detail.as_deref(), p.message.as_str()), (Some("format.quote"), "Ayırıcı ile tırnak aynı olamaz."));
        assert!(matches!(file_stamp(Path::new(&missing)).await, Err(CsvError::InvalidSource { .. })));
        assert!(matches!(read_head(Path::new(&folder), 10).await, Err(CsvError::InvalidSource { .. })));
    }

    #[tokio::test]
    async fn file_stamp_matches_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(&dir, "f.csv", b"a,b\n");
        let meta = std::fs::metadata(&path).unwrap();
        let ms = meta.modified().unwrap().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
        let stamp = file_stamp(Path::new(&path)).await.unwrap();
        assert_eq!(stamp, FileStamp { size: 4, modified_ms: ms });
        let p = inspect(&path, &CsvFormat::default()).await.unwrap();
        assert_eq!(p.file_stamp, stamp);
    }

    #[tokio::test]
    async fn probe_field_count_rules() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(&dir, "h.csv", b"a,b,c\n1,2\n");
        assert_eq!(probe_field_count(Path::new(&path), &fmt(",", true)).await.unwrap(), Some(3));
        let path = write(&dir, "n.csv", b"1;2\n1;2;3\n");
        assert_eq!(probe_field_count(Path::new(&path), &fmt(";", false)).await.unwrap(), Some(2));
        // BOM atlanır; satır sonsuz tek kayıt dosya sonunda biter.
        let path = write(&dir, "b.csv", b"\xEF\xBB\xBF\"x,y\",z");
        assert_eq!(probe_field_count(Path::new(&path), &fmt(",", true)).await.unwrap(), Some(2));
        // 1 MiB'ta bitmeyen ilk kayıt.
        let mut big = vec![b'"'];
        big.extend(std::iter::repeat_n(b'x', PREVIEW_BYTES + 10));
        big.extend_from_slice(b"\",a\n");
        let path = write(&dir, "big.csv", &big);
        assert_eq!(probe_field_count(Path::new(&path), &fmt(",", true)).await.unwrap(), None);
        let path = write(&dir, "empty.csv", b"");
        assert_eq!(probe_field_count(Path::new(&path), &fmt(",", true)).await.unwrap(), None);
        let missing = dir.path().join("yok.csv");
        assert!(matches!(probe_field_count(&missing, &fmt(",", true)).await, Err(CsvError::InvalidSource { .. })));
    }
}
