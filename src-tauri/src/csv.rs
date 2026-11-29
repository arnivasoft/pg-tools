//! CSV içe/dışa aktarma Tauri komutları (`csv_*`; spec 2026-11-28 §3.10, Plan 33a Task 8).
//!
//! - Mantık `pgt-csv`'dedir (`CsvManager`): kapı sırası, doğrulama, yürütme, iş kaydı ve günlük. Bu katman yalnız
//!   sarar: gelecekler `Box::pin` ile kutulanır (bkz. ddl.rs: ana iş parçacığı yığını), hatalar
//!   `ErrorPayload::from(CsvError)` ile eşlenir.
//! - **Hata kodları** (spec §3.10): `not_connected`, `unknown_server`, `not_found`, `locked`, `invalid_request`
//!   (`detail` = alan yolu), `plan_changed`, `file_changed`, `confirmation_required`,
//!   `production_confirmation_required`, `invalid_source`, `invalid` (yinelenen `jobId`); dışa aktarma hedefi için
//!   `config`. PG hataları komut hatası değildir: `CsvSummary { outcome: failed, error }` döner.
//! - **Günlük:** bu katman `tracing` yazmaz; argümanlar (yol, ad, değer) hiçbir yere yazılmaz.

use pgt_core::ErrorPayload;
use pgt_csv::{CsvEvent, CsvExportRequest, CsvFormat, CsvImportRequest, CsvPlan, CsvPreview, CsvSummary, CsvTarget};
use pgt_ddl::ObjectRef;
use tauri::State;
use tauri::ipc::Channel;
use uuid::Uuid;

use crate::state::AppState;

type CmdResult<T> = Result<T, ErrorPayload>;

/// `Channel<CsvEvent>` alıcısı: gönderim hatası (pencere gitti) işi iptal ettirir (yedekleme emsali).
struct ChannelSink(Channel<CsvEvent>);

impl pgt_csv::EventSink for ChannelSink {
    fn send(&mut self, e: CsvEvent) -> bool {
        self.0.send(e).is_ok()
    }
}

/// Dosyanın ilk 1 MiB'ından önizleme. Sunucu gerekmez.
#[tauri::command]
pub async fn csv_inspect(state: State<'_, AppState>, path: String, format: CsvFormat) -> CmdResult<CsvPreview> {
    Box::pin(state.csv.inspect(&path, &format)).await.map_err(ErrorPayload::from)
}

/// Hedef tablo kaynağı ve ek bayraklar (`production`, `rlsActive`, `canTruncate`).
#[tauri::command]
pub async fn csv_target(
    state: State<'_, AppState>,
    server_id: Uuid,
    database_oid: u32,
    object: ObjectRef,
) -> CmdResult<CsvTarget> {
    Box::pin(state.csv.target(server_id, database_oid, object)).await.map_err(ErrorPayload::from)
}

/// İçe aktarma planı; alan hataları komut hatası değildir (`CsvPlan.errors`).
#[tauri::command]
pub async fn csv_import_plan(
    state: State<'_, AppState>,
    server_id: Uuid,
    database_oid: u32,
    request: CsvImportRequest,
) -> CmdResult<CsvPlan> {
    Box::pin(state.csv.import_plan(server_id, database_oid, &request)).await.map_err(ErrorPayload::from)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn csv_import_start(
    state: State<'_, AppState>,
    server_id: Uuid,
    database_oid: u32,
    request: CsvImportRequest,
    job_id: Uuid,
    confirmed: bool,
    confirmed_production: bool,
    on_event: Channel<CsvEvent>,
) -> CmdResult<CsvSummary> {
    let mut sink = ChannelSink(on_event);
    Box::pin(state.csv.import_start(server_id, database_oid, request, job_id, confirmed, confirmed_production, &mut sink))
        .await
        .map_err(ErrorPayload::from)
}

#[tauri::command]
pub async fn csv_export_start(
    state: State<'_, AppState>,
    server_id: Uuid,
    database_oid: u32,
    request: CsvExportRequest,
    job_id: Uuid,
    on_event: Channel<CsvEvent>,
) -> CmdResult<CsvSummary> {
    let mut sink = ChannelSink(on_event);
    Box::pin(state.csv.export_start(server_id, database_oid, request, job_id, &mut sink)).await.map_err(ErrorPayload::from)
}

/// İşi iptal eder; bilinmeyen kimlik yok sayılır.
#[tauri::command]
pub async fn csv_cancel(state: State<'_, AppState>, job_id: Uuid) -> CmdResult<()> {
    state.csv.cancel(job_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use pgt_csv::CsvError;

    use super::*;

    /// Varyant sırası ve spec kodu (`Core` pgt-core'un kodlarıdır; vakada ayrıca yazılır). `match` kapsayıcıdır:
    /// yeni bir `CsvError` varyantı bu işlevi derlenmez kılar, böylece tablo ve vakalar güncellenmeden geçemez.
    fn variant(e: &CsvError) -> (usize, Option<&'static str>) {
        match e {
            CsvError::Core(_) => (0, None),
            CsvError::Locked => (1, Some("locked")),
            CsvError::InvalidRequest { .. } => (2, Some("invalid_request")),
            CsvError::PlanChanged => (3, Some("plan_changed")),
            CsvError::FileChanged => (4, Some("file_changed")),
            CsvError::ConfirmationRequired => (5, Some("confirmation_required")),
            CsvError::ProductionConfirmationRequired => (6, Some("production_confirmation_required")),
            CsvError::InvalidSource { .. } => (7, Some("invalid_source")),
            CsvError::DuplicateJob => (8, Some("invalid")),
            CsvError::Config(_) => (9, Some("config")),
        }
    }
    const VARIANTS: usize = 10;

    /// Komut katmanının gördüğü kodlar spec §3.10 listesindedir (`config` dışa aktarma hedefi için). Her varyant en az
    /// bir vakada yer alır.
    #[test]
    fn error_codes_match_spec_table() {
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
            (CsvError::Config(pgt_csv::EXPORT_TARGET_MSG), "config"),
        ];
        let mut seen = [false; VARIANTS];
        for (e, code) in &cases {
            let p = ErrorPayload::from(e);
            assert_eq!(p.code, *code, "{e:?}");
            assert!(!p.message.is_empty());
            let (i, spec) = variant(e);
            if let Some(spec) = spec {
                assert_eq!(spec, *code, "{e:?}");
            }
            seen[i] = true;
        }
        assert!(seen.iter().all(|s| *s), "her CsvError varyantı bir vakada olmalı");
        let p = ErrorPayload::from(CsvError::InvalidRequest { path: "mapping[1]".into(), message: "x".into() });
        assert_eq!(p.detail.as_deref(), Some("mapping[1]"));
    }

    /// `ChannelSink` `EventSink`'i gerçekler (davranış Tauri'siz sınanamaz; `pgt-csv` testleri yeterlidir).
    #[test]
    fn channel_sink_is_an_event_sink() {
        fn assert_sink<T: pgt_csv::EventSink>() {}
        assert_sink::<ChannelSink>();
    }
}
