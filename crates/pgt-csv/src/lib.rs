//! CSV içe/dışa aktarma arka ucu (spec 2026-11-28, Plan 33a): PG CSV kurallarını izleyen akışlı bölücü, önizleme,
//! seçenek doğrulayıcı, kolon eşleme, COPY/TRUNCATE üretici, tek transaction'lı içe aktarma ve `COPY … TO STDOUT`
//! dışa aktarma yürütücüleri, iş kaydı ve iptal.
//!
//! Gizlilik (Karar 19): `tracing`'e yalnız iş türü, sonuç, SQLSTATE, sayılar ve süre yazılır; yol, dosya adı,
//! tablo/kolon adı, hücre, başlık, ham kayıt, PG iletisi ve SQL yazılmaz. Günlüğü yalnız bu dosya (yönetici),
//! `import.rs` ve `export.rs` yazar.

use std::sync::{Arc, RwLock};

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

use jobs::JobTable;

/// Olay alıcısı. `send` `false` dönerse istemci gitmiştir: iş iptal edilir (yedekleme emsali).
pub trait EventSink: Send {
    fn send(&mut self, e: CsvEvent) -> bool;
}

/// CSV komutlarının yöneticisi (`AppState.csv`).
pub struct CsvManager {
    // Bağlantı ve kayıt, komut gövdeleri (Task 3–7) gelene dek okunmaz.
    #[allow(dead_code)]
    mgr: Arc<ConnectionManager>,
    #[allow(dead_code)]
    registry: Arc<RwLock<Registry>>,
    jobs: JobTable,
}

impl CsvManager {
    pub fn new(mgr: Arc<ConnectionManager>, registry: Arc<RwLock<Registry>>) -> Self {
        CsvManager { mgr, registry, jobs: JobTable::default() }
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
}
