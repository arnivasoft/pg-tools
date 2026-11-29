//! CSV içe/dışa aktarma modeli (arayüzle JSON; camelCase, olaylar `event` etiketli; Plan 33a Karar 3).
//!
//! Gizlilik (Karar 19): yol, hücre, başlık, eşleme, ham kayıt, PG iletisi, SQL ve kolon adı `Debug` çıktısına
//! girmez. Bu yüzden içerik taşıyan türlerin `Debug`'ı elle yazılır ve yalnız sayı/bayrak yazar.

use std::fmt;

use pgt_ddl::data::model::DataSource;
use pgt_ddl::{FieldError, ObjectRef, Risk};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// İçe aktarma kilit bekleme süresinin varsayılanı (ms; spec §3.10).
pub const DEFAULT_LOCK_TIMEOUT_MS: u32 = 5000;

fn default_lock_timeout() -> u32 {
    DEFAULT_LOCK_TIMEOUT_MS
}

/// Dosya kodlaması; dizeler PG `ENCODING` adlarıdır (`"UTF8"`, `"LATIN1"`, … `"WIN1254"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE")]
#[ts(export)]
pub enum CsvEncoding {
    #[default]
    Utf8,
    Latin1,
    Latin5,
    Latin9,
    Win1250,
    Win1251,
    Win1252,
    Win1254,
}

impl CsvEncoding {
    /// Tüm değerler (tablo testleri ve arayüz listesi sırası).
    pub const ALL: [CsvEncoding; 8] = [
        CsvEncoding::Utf8,
        CsvEncoding::Latin1,
        CsvEncoding::Latin5,
        CsvEncoding::Latin9,
        CsvEncoding::Win1250,
        CsvEncoding::Win1251,
        CsvEncoding::Win1252,
        CsvEncoding::Win1254,
    ];

    /// PG `ENCODING` seçeneğine yazılan ad (serde dizesiyle aynı).
    pub fn pg_name(self) -> &'static str {
        match self {
            CsvEncoding::Utf8 => "UTF8",
            CsvEncoding::Latin1 => "LATIN1",
            CsvEncoding::Latin5 => "LATIN5",
            CsvEncoding::Latin9 => "LATIN9",
            CsvEncoding::Win1250 => "WIN1250",
            CsvEncoding::Win1251 => "WIN1251",
            CsvEncoding::Win1252 => "WIN1252",
            CsvEncoding::Win1254 => "WIN1254",
        }
    }
}

/// CSV biçim seçenekleri. Tek karakterlik alanlar dize olarak gelir; doğrulayıcı (`validate.rs`) denetler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvFormat {
    pub delimiter: String,
    pub quote: String,
    pub escape: String,
    pub header: bool,
    pub null_string: String,
    pub encoding: CsvEncoding,
}

impl Default for CsvFormat {
    fn default() -> Self {
        CsvFormat {
            delimiter: ",".into(),
            quote: "\"".into(),
            escape: "\"".into(),
            header: true,
            null_string: String::new(),
            encoding: CsvEncoding::Utf8,
        }
    }
}

/// Dosyanın önizleme anındaki damgası; başlatmada farklıysa `file_changed`. `modified_ms` UNIX ms'dir
/// (okunamazsa `0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileStamp {
    pub size: u64,
    pub modified_ms: i64,
}

/// Önizlemenin kodlama ve ayırıcı önerisi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvSuggestion {
    pub encoding: CsvEncoding,
    pub delimiter: String,
}

/// Önizleme hücresi: çözülmüş ve gösterim için kırpılmış (200 karakter) metin.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvPreviewCell {
    pub text: String,
    pub null: bool,
    pub quoted: bool,
    pub truncated: bool,
}

impl fmt::Debug for CsvPreviewCell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvPreviewCell")
            .field("null", &self.null)
            .field("quoted", &self.quoted)
            .field("truncated", &self.truncated)
            .finish_non_exhaustive()
    }
}

/// Önizleme satırı. `record` gönderilecek veri kaydının 1 tabanlı sırasıdır (Karar 6), `line` başladığı fiziksel satır.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvPreviewRow {
    pub record: u32,
    pub line: u32,
    pub cells: Vec<CsvPreviewCell>,
}

impl fmt::Debug for CsvPreviewRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvPreviewRow")
            .field("record", &self.record)
            .field("line", &self.line)
            .field("cells", &self.cells.len())
            .finish()
    }
}

/// Alan sayısı uyuşmazlığı (ilk 5'i).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvShapeError {
    pub record: u32,
    pub line: u32,
    pub expected: u32,
    pub found: u32,
}

/// `csv_inspect` sonucu (spec §3.3).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvPreview {
    pub file_size: u64,
    pub file_stamp: FileStamp,
    pub suggested: CsvSuggestion,
    pub bom: bool,
    pub field_count: u32,
    pub header: Option<Vec<String>>,
    pub rows: Vec<CsvPreviewRow>,
    pub shape_errors: Vec<CsvShapeError>,
    pub invalid_bytes: bool,
    pub truncated: bool,
    pub empty_lines_skipped: u32,
}

impl fmt::Debug for CsvPreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvPreview")
            .field("file_size", &self.file_size)
            .field("file_stamp", &self.file_stamp)
            .field("encoding", &self.suggested.encoding)
            .field("bom", &self.bom)
            .field("field_count", &self.field_count)
            .field("header", &self.header.as_ref().map(Vec::len))
            .field("rows", &self.rows.len())
            .field("shape_errors", &self.shape_errors)
            .field("invalid_bytes", &self.invalid_bytes)
            .field("truncated", &self.truncated)
            .field("empty_lines_skipped", &self.empty_lines_skipped)
            .finish()
    }
}

/// `csv_target` sonucu: tablo kaynağı ve içe aktarma kapılarının bayrakları.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvTarget {
    pub source: DataSource,
    pub production: bool,
    pub rls_active: bool,
    pub can_truncate: bool,
}

impl fmt::Debug for CsvTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvTarget")
            .field("columns", &self.source.columns.len())
            .field("locked", &self.source.locked)
            .field("production", &self.production)
            .field("rls_active", &self.rls_active)
            .field("can_truncate", &self.can_truncate)
            .finish_non_exhaustive()
    }
}

/// İçe aktarma isteği. `mapping[i]`: i'nci CSV kolonunun hedef tablo kolonu (`None` = atla).
/// `lock_timeout_ms` eksikse 5000'dir; 0 = sınırsız.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvImportRequest {
    pub path: String,
    pub file_stamp: FileStamp,
    pub object: ObjectRef,
    pub fingerprint: String,
    pub format: CsvFormat,
    pub mapping: Vec<Option<String>>,
    pub truncate: bool,
    // `#[ts(optional)]` yalnız `Option` alanlarda derlenir; `= nullable` tipi değiştirmeden `?` ekler.
    #[serde(default = "default_lock_timeout")]
    #[ts(optional = nullable)]
    pub lock_timeout_ms: u32,
}

impl fmt::Debug for CsvImportRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvImportRequest")
            .field("file_stamp", &self.file_stamp)
            .field("object", &self.object)
            .field("encoding", &self.format.encoding)
            .field("header", &self.format.header)
            .field("mapping", &format_args!("{} alan", self.mapping.len()))
            .field("truncate", &self.truncate)
            .field("lock_timeout_ms", &self.lock_timeout_ms)
            .finish_non_exhaustive()
    }
}

/// Dışa aktarma isteği. `columns = None`: tüm kolonlar (attnum sırası).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvExportRequest {
    pub path: String,
    pub object: ObjectRef,
    pub fingerprint: String,
    pub columns: Option<Vec<String>>,
    pub format: CsvFormat,
    pub bom: bool,
}

impl fmt::Debug for CsvExportRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvExportRequest")
            .field("object", &self.object)
            .field("columns", &self.columns.as_ref().map(Vec::len))
            .field("encoding", &self.format.encoding)
            .field("header", &self.format.header)
            .field("bom", &self.bom)
            .finish_non_exhaustive()
    }
}

/// `csv_import_plan` sonucu. Alan hatası varsa `statements` boş, `risk = Safe`, `notes` boştur.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvPlan {
    pub statements: Vec<String>,
    pub risk: Risk,
    pub notes: Vec<String>,
    pub errors: Vec<FieldError>,
}

impl fmt::Debug for CsvPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvPlan")
            .field("statements", &self.statements.len())
            .field("risk", &self.risk)
            .field("notes", &self.notes.len())
            .field("errors", &self.errors.len())
            .finish()
    }
}

/// Yürütme evresi (`phase` olayı).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CsvPhase {
    Truncate,
    Copy,
    Commit,
}

/// İş sonucu. `Unknown`: `COMMIT` SQLSTATE'siz hatayla bitti (veri yazılmış olabilir).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CsvOutcome {
    Success,
    Failed,
    Cancelled,
    Unknown,
}

impl CsvOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            CsvOutcome::Success => "success",
            CsvOutcome::Failed => "failed",
            CsvOutcome::Cancelled => "cancelled",
            CsvOutcome::Unknown => "unknown",
        }
    }
}

/// Sunucu (ya da istemci tarafı `csv_shape`/okuma) hatası. Yalnız kullanıcıya gider; günlüğe girmez.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvDbError {
    pub sqlstate: Option<String>,
    pub message: String,
    pub detail: Option<String>,
    pub hint: Option<String>,
}

impl fmt::Debug for CsvDbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvDbError").field("sqlstate", &self.sqlstate).finish_non_exhaustive()
    }
}

/// Hatalı kayıt (spec §3.8). `raw` en çok 4 KiB'lık ham kaydın çözülmüş metnidir; kesildiyse `raw_truncated`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvFailedRecord {
    pub record: u64,
    pub line: u64,
    pub raw: String,
    pub raw_truncated: bool,
    pub column: Option<String>,
}

impl fmt::Debug for CsvFailedRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvFailedRecord")
            .field("record", &self.record)
            .field("line", &self.line)
            .field("raw_truncated", &self.raw_truncated)
            .field("column", &self.column.is_some())
            .finish_non_exhaustive()
    }
}

/// İşin özeti; son `finished` olayıyla aynı alanlardır ve başlatma komutunun dönüş değeridir.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CsvSummary {
    pub outcome: CsvOutcome,
    pub records: u64,
    pub rows: Option<u64>,
    pub bytes: u64,
    pub elapsed_ms: u64,
    pub truncated: bool,
    pub error: Option<CsvDbError>,
    pub failed_record: Option<CsvFailedRecord>,
    pub hint: Option<String>,
    pub notes: Vec<String>,
    pub output_path: Option<String>,
}

impl fmt::Debug for CsvSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsvSummary")
            .field("outcome", &self.outcome)
            .field("records", &self.records)
            .field("rows", &self.rows)
            .field("bytes", &self.bytes)
            .field("elapsed_ms", &self.elapsed_ms)
            .field("truncated", &self.truncated)
            .field("error", &self.error)
            .field("failed_record", &self.failed_record)
            .field("hint", &self.hint.is_some())
            .field("notes", &self.notes.len())
            .field("output_path", &self.output_path.is_some())
            .finish()
    }
}

/// Olay sırası: `started` → `phase`/`progress`* → `finished` (her zaman son olaydır; `CsvSummary` ile aynı alanlar).
// Kanala giden kısa ömürlü yük (saklanmaz); `Box` JSON'u değiştirmeden yalnız kullanımı zorlaştırır (PlanRequest emsali).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "event", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum CsvEvent {
    Started,
    Phase { phase: CsvPhase },
    /// `bytes`: içe aktarmada tüketilen girdi, dışa aktarmada yazılan çıktı; `total_bytes` dışa aktarmada `None`.
    Progress { bytes: u64, total_bytes: Option<u64>, records: u64 },
    Finished(CsvSummary),
}

#[cfg(test)]
mod tests {
    use super::*;
    use pgt_ddl::ObjectKind;
    use serde_json::json;

    const VALUE: &str = "pgt_csv_deger_k4";
    const PATH: &str = "C:/veri/pgt_csv_yol_m7/a.csv";

    fn summary() -> CsvSummary {
        CsvSummary {
            outcome: CsvOutcome::Failed,
            records: 41,
            rows: Some(40),
            bytes: 9000,
            elapsed_ms: 12,
            truncated: false,
            error: Some(CsvDbError {
                sqlstate: Some("22P02".into()),
                message: VALUE.into(),
                detail: Some(VALUE.into()),
                hint: Some(VALUE.into()),
            }),
            failed_record: Some(CsvFailedRecord {
                record: 42,
                line: 43,
                raw: VALUE.into(),
                raw_truncated: true,
                column: Some(VALUE.into()),
            }),
            hint: Some(VALUE.into()),
            notes: vec![VALUE.into()],
            output_path: Some(PATH.into()),
        }
    }

    fn object() -> ObjectRef {
        ObjectRef { kind: ObjectKind::Table, oid: 16384 }
    }

    #[test]
    fn format_default_json() {
        assert_eq!(
            serde_json::to_value(CsvFormat::default()).unwrap(),
            json!({"delimiter": ",", "quote": "\"", "escape": "\"", "header": true, "nullString": "", "encoding": "UTF8"})
        );
    }

    #[test]
    fn encoding_strings() {
        let want = ["UTF8", "LATIN1", "LATIN5", "LATIN9", "WIN1250", "WIN1251", "WIN1252", "WIN1254"];
        for (enc, s) in CsvEncoding::ALL.into_iter().zip(want) {
            assert_eq!(serde_json::to_value(enc).unwrap(), json!(s));
            assert_eq!(enc.pg_name(), s);
            assert_eq!(serde_json::from_value::<CsvEncoding>(json!(s)).unwrap(), enc);
        }
        assert!(serde_json::from_value::<CsvEncoding>(json!("SJIS")).is_err());
    }

    #[test]
    fn import_request_lock_timeout_defaults_to_5000() {
        let mut v = serde_json::to_value(CsvImportRequest {
            path: PATH.into(),
            file_stamp: FileStamp { size: 10, modified_ms: 1 },
            object: object(),
            fingerprint: "0123456789abcdef".into(),
            format: CsvFormat::default(),
            mapping: vec![Some("a".into()), None],
            truncate: false,
            lock_timeout_ms: 0,
        })
        .unwrap();
        assert_eq!(v["lockTimeoutMs"], json!(0));
        assert_eq!(v["fileStamp"], json!({"size": 10, "modifiedMs": 1}));
        v.as_object_mut().unwrap().remove("lockTimeoutMs");
        let req: CsvImportRequest = serde_json::from_value(v).unwrap();
        assert_eq!(req.lock_timeout_ms, 5000);
    }

    #[test]
    fn events_serialize_as_tagged_camel_case() {
        let v = serde_json::to_value(CsvEvent::Finished(summary())).unwrap();
        assert_eq!(v["event"], json!("finished"));
        assert_eq!(v["outcome"], json!("failed"));
        assert_eq!(v["records"], json!(41));
        assert_eq!(v["failedRecord"]["rawTruncated"], json!(true));
        assert_eq!(v["elapsedMs"], json!(12));
        assert!(v.get("Finished").is_none() && v.get("0").is_none());
        // Üst düzeyde `event` + `CsvSummary` alanları; başka sarmalayıcı yok.
        let summary_keys = serde_json::to_value(summary()).unwrap().as_object().unwrap().len();
        assert_eq!(v.as_object().unwrap().len(), summary_keys + 1);
        let back: CsvEvent = serde_json::from_value(v).unwrap();
        assert_eq!(back, CsvEvent::Finished(summary()));

        assert_eq!(
            serde_json::to_value(CsvEvent::Progress { bytes: 5, total_bytes: None, records: 2 }).unwrap(),
            json!({"event": "progress", "bytes": 5, "totalBytes": null, "records": 2})
        );
        assert_eq!(serde_json::to_value(CsvEvent::Started).unwrap(), json!({"event": "started"}));
        assert_eq!(
            serde_json::to_value(CsvEvent::Phase { phase: CsvPhase::Truncate }).unwrap(),
            json!({"event": "phase", "phase": "truncate"})
        );
    }

    #[test]
    fn phase_and_outcome_are_snake_case() {
        let phases = [(CsvPhase::Truncate, "truncate"), (CsvPhase::Copy, "copy"), (CsvPhase::Commit, "commit")];
        for (p, s) in phases {
            assert_eq!(serde_json::to_value(p).unwrap(), json!(s));
        }
        let outcomes = [
            (CsvOutcome::Success, "success"),
            (CsvOutcome::Failed, "failed"),
            (CsvOutcome::Cancelled, "cancelled"),
            (CsvOutcome::Unknown, "unknown"),
        ];
        for (o, s) in outcomes {
            assert_eq!(serde_json::to_value(o).unwrap(), json!(s));
            assert_eq!(o.as_str(), s);
        }
    }

    /// `Debug` çıktısında değer, yol, başlık, ileti ve kolon adı yoktur; sayılar vardır.
    #[test]
    fn debug_hides_values_and_paths() {
        let cell = CsvPreviewCell { text: VALUE.into(), null: false, quoted: true, truncated: false };
        let row = CsvPreviewRow { record: 7, line: 9, cells: vec![cell.clone(), cell.clone()] };
        let preview = CsvPreview {
            file_size: 123_456,
            file_stamp: FileStamp { size: 123_456, modified_ms: 77 },
            suggested: CsvSuggestion { encoding: CsvEncoding::Win1254, delimiter: ";".into() },
            bom: false,
            field_count: 2,
            header: Some(vec![VALUE.into(), VALUE.into()]),
            rows: vec![row.clone()],
            shape_errors: vec![CsvShapeError { record: 3, line: 4, expected: 2, found: 3 }],
            invalid_bytes: false,
            truncated: true,
            empty_lines_skipped: 5,
        };
        let import = CsvImportRequest {
            path: PATH.into(),
            file_stamp: FileStamp { size: 1, modified_ms: 2 },
            object: object(),
            fingerprint: VALUE.into(),
            format: CsvFormat { null_string: VALUE.into(), ..CsvFormat::default() },
            mapping: vec![Some(VALUE.into()), None, Some(VALUE.into())],
            truncate: true,
            lock_timeout_ms: 5000,
        };
        let export = CsvExportRequest {
            path: PATH.into(),
            object: object(),
            fingerprint: VALUE.into(),
            columns: Some(vec![VALUE.into()]),
            format: CsvFormat { null_string: VALUE.into(), ..CsvFormat::default() },
            bom: true,
        };
        let plan = CsvPlan {
            statements: vec![VALUE.into()],
            risk: Risk::Destructive,
            notes: vec![VALUE.into()],
            errors: vec![FieldError { path: "mapping[0]".into(), message: VALUE.into() }],
        };
        let outputs = [
            format!("{cell:?}"),
            format!("{row:?}"),
            format!("{preview:?}"),
            format!("{import:?}"),
            format!("{export:?}"),
            format!("{plan:?}"),
            format!("{:?}", summary()),
            format!("{:?}", CsvEvent::Finished(summary())),
        ];
        for out in &outputs {
            assert!(!out.contains("pgt_csv_deger_k4"), "{out}");
            assert!(!out.contains("pgt_csv_yol_m7"), "{out}");
        }
        assert!(outputs[1].contains('7') && outputs[1].contains('9'));
        assert!(outputs[2].contains("123456"));
        assert!(outputs[3].contains("3 alan") && outputs[3].contains("5000"));
        assert!(outputs[6].contains("41") && outputs[6].contains("42") && outputs[6].contains("22P02"));
    }
}
