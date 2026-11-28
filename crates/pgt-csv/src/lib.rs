//! CSV içe/dışa aktarma arka ucu (spec 2026-11-28, Plan 33a): PG CSV kurallarını izleyen akışlı bölücü, önizleme,
//! seçenek doğrulayıcı, kolon eşleme, COPY/TRUNCATE üretici, tek transaction'lı içe aktarma ve `COPY … TO STDOUT`
//! dışa aktarma yürütücüleri, iş kaydı ve iptal.
//!
//! Gizlilik (Karar 19): `tracing`'e yalnız iş türü, sonuç, SQLSTATE, sayılar ve süre yazılır; yol, dosya adı,
//! tablo/kolon adı, hücre, başlık, ham kayıt, PG iletisi ve SQL yazılmaz. Günlüğü yalnız bu dosya (yönetici),
//! `import.rs` ve `export.rs` yazar.

use std::sync::{Arc, RwLock};
use std::time::Instant;

use pgt_core::connection::ConnectionManager;
use pgt_core::registry::Registry;
use uuid::Uuid;

pub mod error;
pub mod model;

mod decode;
mod errors;
mod export;
mod gate;
mod import;
mod inspect;
mod jobs;
mod mapping;
mod plan;
mod split;
mod sql;
mod target;
mod validate;

pub use error::CsvError;
pub use model::{
    CsvDbError, CsvEncoding, CsvEvent, CsvExportRequest, CsvFailedRecord, CsvFormat, CsvImportRequest, CsvOutcome,
    CsvPhase, CsvPlan, CsvPreview, CsvPreviewCell, CsvPreviewRow, CsvShapeError, CsvSuggestion, CsvSummary, CsvTarget,
    DEFAULT_LOCK_TIMEOUT_MS, FileStamp,
};

pub use mapping::{AutoMap, auto_map_by_name, map_by_order, target_columns};
pub use target::{CSV_ONLY_TABLE_MSG, SYSTEM_TABLE_MSG};
pub use validate::validate_format;

use jobs::JobTable;
use pgt_ddl::ObjectRef;

/// Olay alıcısı. `send` `false` dönerse istemci gitmiştir: iş iptal edilir (yedekleme emsali).
pub trait EventSink: Send {
    fn send(&mut self, e: CsvEvent) -> bool;
}

/// CSV komutlarının yöneticisi (`AppState.csv`).
pub struct CsvManager {
    mgr: Arc<ConnectionManager>,
    registry: Arc<RwLock<Registry>>,
    jobs: JobTable,
}

impl CsvManager {
    pub fn new(mgr: Arc<ConnectionManager>, registry: Arc<RwLock<Registry>>) -> Self {
        CsvManager { mgr, registry, jobs: JobTable::default() }
    }

    /// `csv_inspect`: dosyanın ilk 1 MiB'ından önizleme (Karar 7). Sunucu açmaz, kilitten bağımsızdır. Günlüğe yalnız
    /// sayılar ve hata kodu yazılır (yol, başlık ve hücre yazılmaz).
    pub async fn inspect(&self, path: &str, format: &CsvFormat) -> Result<CsvPreview, CsvError> {
        let started = Instant::now();
        let res = inspect::inspect(path, format).await;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        match &res {
            Ok(p) => tracing::debug!(
                kind = "csv_inspect",
                outcome = "ok",
                bytes = p.file_size,
                records = p.rows.len(),
                elapsed_ms
            ),
            Err(e) => tracing::debug!(kind = "csv_inspect", outcome = "error", code = %e.code(), elapsed_ms),
        }
        res
    }

    /// `csv_target`: hedef tablo kaynağı, `production` (registry etiketi), `rlsActive` ve `canTruncate` (Karar 11).
    /// Kaynak ve ek bayraklar tek havuz bağlantısında okunur. Günlüğe yalnız sonuç, kod ve süre yazılır (tablo ve
    /// kolon adı yazılmaz).
    pub async fn target(&self, server: Uuid, db_oid: u32, object: ObjectRef) -> Result<CsvTarget, CsvError> {
        let started = Instant::now();
        let res: Result<CsvTarget, CsvError> = async {
            let guard = self.guard(server)?;
            let (source, extra) = self.load_target(server, db_oid, object).await?;
            Ok(CsvTarget {
                source,
                production: guard.production,
                rls_active: extra.rls_active,
                can_truncate: extra.can_truncate,
            })
        }
        .await;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        match &res {
            Ok(_) => tracing::debug!(kind = "csv_target", outcome = "ok", elapsed_ms),
            Err(e) => tracing::debug!(kind = "csv_target", outcome = "error", code = %e.code(), elapsed_ms),
        }
        res
    }

    /// İşi iptal eder; iş bulunduysa `true`. Bilinmeyen kimlik yok sayılır (`csv_cancel`).
    pub fn cancel(&self, job_id: Uuid) -> bool {
        self.jobs.cancel(job_id)
    }

    /// Tüm işleri iptal eder (sayfa yenileme ve uygulama çıkışı); iptal edilen iş sayısını döner.
    pub fn cancel_all(&self) -> usize {
        self.jobs.cancel_all()
    }
}

/// Docker tablo testi için (`tests/decode_tables.rs`): 0x80–0xFF'nin çözümü, `None` = tanımsız. `Latin1` özdeşliktir;
/// `Utf8` tek baytlı olmadığından boştur.
#[doc(hidden)]
pub fn decode_table_for_test(enc: CsvEncoding) -> Vec<Option<char>> {
    match (enc, decode::table(enc)) {
        (CsvEncoding::Latin1, _) => (0x80u8..=0xFF).map(|b| Some(char::from(b))).collect(),
        (_, Some(t)) => t.to_vec(),
        (_, None) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manager_cancel_unknown_and_all() {
        let m = CsvManager::new(Arc::new(ConnectionManager::new()), Arc::new(RwLock::new(Registry::unavailable("servers.json"))));
        assert!(!m.cancel(Uuid::new_v4()));
        assert_eq!(m.cancel_all(), 0);
        let id = Uuid::new_v4();
        let (ctl, _guard) = m.jobs.register(id).unwrap();
        assert!(m.cancel(id));
        assert!(ctl.is_cancelled());
        assert_eq!(m.cancel_all(), 1);
    }

    #[test]
    fn decode_table_for_test_shapes() {
        assert!(decode_table_for_test(CsvEncoding::Utf8).is_empty());
        let l1 = decode_table_for_test(CsvEncoding::Latin1);
        assert_eq!((l1.len(), l1[0], l1[127]), (128, Some('\u{80}'), Some('ÿ')));
        assert_eq!(decode_table_for_test(CsvEncoding::Win1252)[1], None);
    }

    #[tokio::test]
    async fn manager_inspect_maps_errors() {
        let m = CsvManager::new(Arc::new(ConnectionManager::new()), Arc::new(RwLock::new(Registry::unavailable("servers.json"))));
        let e = m.inspect("goreli.csv", &CsvFormat::default()).await.unwrap_err();
        assert_eq!(e.code(), "invalid_request");
    }

    #[tokio::test]
    async fn manager_target_unknown_server() {
        let m = CsvManager::new(Arc::new(ConnectionManager::new()), Arc::new(RwLock::new(Registry::unavailable("servers.json"))));
        let object = ObjectRef { kind: pgt_ddl::ObjectKind::Table, oid: 1 };
        let e = m.target(Uuid::new_v4(), 1, object).await.unwrap_err();
        assert_eq!(e.code(), "unknown_server");
    }
}
