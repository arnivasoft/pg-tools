//! Dışa aktarma yürütücüsü (Plan 33a Karar 17; Task 7; spec §3.9).
//!
//! Sıra: kapılar (kayıtsız sunucu → biçim → kaynak → istek doğrulaması → `fingerprint`; kilit kapısı ve onay yoktur)
//! → iş kaydı (ön iptalde dosya açılmadan `cancelled`) → `check_target` + `.tmp` oluşturma → salt okunur özel
//! bağlantı (`SessionProfile::Transfer { read_only: true }`; buraya dek hatalar komut hatasıdır, B12) → `started` →
//! `phase(copy)` → [BOM] → `copy_out` akışının her parçası `BufWriter`'a yazılır ve aynı parça bölücünün sayım
//! kipinden (`Counter`) geçer → `Running → Committing` → (`spawn_blocking`) `flush` → `sync_all` → `rename(.tmp,
//! hedef)` (paylaşım ihlalinde yeniden denenir) → `finished`. Hata ya da iptalde akış ve bağlantı düşürülür, `.tmp`
//! silinir ve hedefe dokunulmaz (`TmpFile::drop`).
//!
//! Kayıt sayımı: tokio-postgres `CopyOutStream` `CommandComplete` satır sayısını vermez. PG her `CopyData`'yı tek satır
//! olarak gönderse de (protokol belgesi) bu bir aktarım ayrıntısıdır; sayım spec §3.9 gereği çıktının kendisinden,
//! içe aktarmayla aynı bölücü ve `RecordRules` ile yapılır. Böylece çok satırlı alanlar sayımı bozmaz ve `rows` geri
//! içe aktarmadaki kayıt sayısıyla aynıdır.
//!
//! Gizlilik (Karar 19): günlüğe yalnız iş türü, sonuç, SQLSTATE, bayt/kayıt sayısı ve süre yazılır; SQL, yol, ad, PG
//! iletisi ve dosya içeriği yazılmaz. `check_target`'ın yol içeren iletisi atılır (`EXPORT_TARGET_MSG`, B3). `TmpFile`
//! ve `Fail` `Debug` taşımaz.

use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::pin::pin;

use futures_util::StreamExt;
use pgt_core::connection::{DedicatedConn, SessionProfile, Target};
use tokio::time::Instant;
use tokio_postgres::Client;
use uuid::Uuid;

use crate::error::CsvError;
use crate::errors::{Op, db_error, hint_for};
use crate::import::{Ending, PROGRESS_EVERY, emit, finish_summary, ms, pre_cancelled};
use crate::jobs::JobCtl;
use crate::model::{CsvDbError, CsvEvent, CsvExportRequest, CsvOutcome, CsvPhase, CsvSummary};
use crate::split::{Counter, Dialect, Splitter};
use crate::sql::copy_to_sql;
use crate::validate::{first_error, validate_export, validate_format};
use crate::{CsvManager, EventSink};

/// Hedef dizin yok, hedef klasör ya da `.tmp` oluşturulamadı (komut hatası `config`; ileti yolsuzdur).
pub const EXPORT_TARGET_MSG: &str = "Dosya yazılamadı; başka bir uygulamada açık olabilir.";
/// Akış sırasında yazma ya da `rename` hatası (`failed`; `sqlstate` yok).
pub const EXPORT_WRITE_MSG: &str = "Dosya yazılırken hata oluştu; hedef dosyaya dokunulmadı.";
/// `rename` yeniden denemelerden sonra da Windows paylaşım/kilit ihlaliyle (32/33) bitti (`failed`; `sqlstate` yok;
/// `EXPORT_WRITE_MSG` ile aynı yol).
pub const EXPORT_TARGET_BUSY_MSG: &str = "Hedef dosya başka bir uygulamada açık; kapatıp yeniden deneyin.";
/// Paylaşım/kilit ihlalinde `rename` yeniden deneme sayısı ve aralığı.
const RENAME_RETRIES: u32 = 5;
const RENAME_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(100);
/// Dışa aktarma oturumunun `lock_timeout`'u (ms; istekte alan yoktur, B9).
pub(crate) const EXPORT_LOCK_TIMEOUT_MS: u32 = 5000;

/// UTF-8 BOM (Query Tool dışa aktarmasıyla aynı).
const BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
/// Yazma tamponu (içe aktarmanın çıkış parçasıyla aynı boy; bellek dosya boyutundan bağımsızdır).
const WRITE_BUF: usize = 256 * 1024;

/// Atomik çıktı dosyası: önce `<hedef>.<pid>-<n>.tmp` (`create_new`) yazılır, `commit` onu hedefin üzerine adlandırır
/// (var olan hedef değiştirilir; kaydet diyaloğu onay verdi). `commit` edilmeden düşerse `.tmp` silinir ve hedef
/// değişmez. `Debug` yoktur (yol).
pub(crate) struct TmpFile {
    out: Option<BufWriter<std::fs::File>>,
    tmp: PathBuf,
    target: PathBuf,
}

impl TmpFile {
    /// `check_target` + `.tmp` oluşturma. Her iki hata da `config` + `EXPORT_TARGET_MSG`'dir; G/Ç iletisi ve yol atılır.
    pub(crate) fn create(target: &Path) -> Result<TmpFile, CsvError> {
        pgt_query::export::check_target(target).map_err(|_| CsvError::Config(EXPORT_TARGET_MSG))?;
        let tmp = pgt_query::export::tmp_path(target);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|_| CsvError::Config(EXPORT_TARGET_MSG))?;
        Ok(TmpFile { out: Some(BufWriter::with_capacity(WRITE_BUF, file)), tmp, target: target.to_path_buf() })
    }

    pub(crate) fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        match self.out.as_mut() {
            Some(out) => out.write_all(data),
            None => Err(std::io::Error::other("yazıcı kapalı")),
        }
    }

    /// Son `flush`, `sync_all` ve `rename` engelleyici iş parçacığında (`spawn_blocking`) yapılır: büyük dosyada
    /// `FlushFileBuffers` ya da yeniden deneme beklemesi çalışma zamanı iş parçacığını tutmaz. Hata olursa `TmpFile`
    /// düşer ve `.tmp` silinir; hedef değişmez.
    pub(crate) async fn commit(self) -> Result<(), CommitError> {
        tokio::task::spawn_blocking(move || self.commit_blocking()).await.unwrap_or(Err(CommitError::Other))
    }

    /// `flush` → `sync_all` → tutamaç kapanır (Windows'ta açık tutamaç adlandırmayı engeller) → `rename` (paylaşım
    /// ihlalinde yeniden denenir).
    fn commit_blocking(mut self) -> Result<(), CommitError> {
        let out = self.out.take().ok_or(CommitError::Other)?;
        let file = match out.into_inner() {
            Ok(file) => file,
            Err(e) => {
                // Yazılamayan tampon atılır (silinecek `.tmp`'ye yeniden yazılmaz).
                drop(e.into_inner().into_parts());
                return Err(CommitError::Other);
            }
        };
        file.sync_all().map_err(|_| CommitError::Other)?;
        drop(file);
        rename_with_retry(&self.tmp, &self.target, RENAME_RETRY_DELAY, |from, to| std::fs::rename(from, to))?;
        // Drop'ta silinmesin.
        self.tmp = PathBuf::new();
        Ok(())
    }
}

impl Drop for TmpFile {
    fn drop(&mut self) {
        // Hata/iptal yolu: tampon atılır, yalnız tutamaç kapanır (silinecek dosyaya gereksiz `flush` yok).
        if let Some(out) = self.out.take() {
            drop(out.into_parts());
        }
        if !self.tmp.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.tmp);
        }
    }
}

/// `TmpFile::commit` hatası. `Busy`: yeniden denemelerden sonra da paylaşım/kilit ihlali (32/33).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitError {
    Busy,
    Other,
}

fn is_sharing_violation(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(32 | 33))
}

/// `rename`; Windows paylaşım/kilit ihlalinde (AV, dizinleyici ya da hedefi açık tutan uygulama) `RENAME_RETRIES`
/// kez `delay` arayla yeniden dener. Diğer hatalar hemen döner.
fn rename_with_retry(
    from: &Path,
    to: &Path,
    delay: std::time::Duration,
    mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), CommitError> {
    let mut retries = 0;
    loop {
        match rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if is_sharing_violation(&e) && retries < RENAME_RETRIES => {
                retries += 1;
                std::thread::sleep(delay);
            }
            Err(e) if is_sharing_violation(&e) => return Err(CommitError::Busy),
            Err(_) => return Err(CommitError::Other),
        }
    }
}

/// Akış hatası. `Debug` yoktur (PG iletisi).
enum Fail {
    Cancelled,
    Write,
    Db(tokio_postgres::Error),
}

/// Çalıştırma bağlamı.
struct Job<'a> {
    req: &'a CsvExportRequest,
    sql: String,
    /// Çıktının alan sayısı (seçilen kolon sayısı); sayım bununla yapılır.
    k: u32,
    ctl: &'a JobCtl,
}

/// Akış sayaçları: yazılan bayt (BOM dahil) ve sayılan veri kaydı.
struct Totals {
    bytes: u64,
    records: u64,
}

impl CsvManager {
    /// `csv_export_start` (spec §3.9, Karar 17). Kapı, hedef ve bağlantı hataları komut hatasıdır; sonrası her zaman
    /// `CsvSummary` + son olay `finished`'tır. PG hataları `CsvSummary.error` olarak döner. Günlüğe yalnız sonuç,
    /// SQLSTATE, sayılar ve süre yazılır.
    pub async fn export_start(
        &self,
        server: Uuid,
        db_oid: u32,
        req: CsvExportRequest,
        job_id: Uuid,
        events: &mut impl EventSink,
    ) -> Result<CsvSummary, CsvError> {
        let started = std::time::Instant::now();
        let res = self.export_start_inner(server, db_oid, &req, job_id, events).await;
        let elapsed_ms = ms(started.elapsed());
        match &res {
            Ok(s) => tracing::info!(
                kind = "csv_export",
                outcome = s.outcome.as_str(),
                sqlstate = s.error.as_ref().and_then(|e| e.sqlstate.as_deref()).unwrap_or("-"),
                bytes = s.bytes,
                records = s.records,
                elapsed_ms
            ),
            Err(e) => tracing::debug!(kind = "csv_export", outcome = "error", code = %e.code(), elapsed_ms),
        }
        res
    }

    /// Kapı sırası (Karar 17): kayıtsız sunucu → biçim → kaynak (tablo/sistem şeması kuralı, B5) → istek doğrulaması
    /// (BOM + kodlama, kolonlar, yol) → `fingerprint` → iş kaydı (ön iptal → `cancelled`) → hedef + `.tmp` → özel
    /// bağlantı → yürütme. Kilit kapısı yoktur: oturum salt okunurdur.
    async fn export_start_inner(
        &self,
        server: Uuid,
        db_oid: u32,
        req: &CsvExportRequest,
        job_id: Uuid,
        events: &mut impl EventSink,
    ) -> Result<CsvSummary, CsvError> {
        self.guard(server)?;
        first_error(validate_format(&req.format))?;
        let (src, _) = self.load_target(server, db_oid, req.object).await?;
        first_error(validate_export(req, &src))?;
        if src.fingerprint != req.fingerprint {
            return Err(CsvError::PlanChanged);
        }
        // `None`: attnum sırasıyla tüm kolonlar (üretilmiş kolonlar dahil; SELECT listesi açıktır).
        let cols: Vec<&str> = match &req.columns {
            Some(cols) => cols.iter().map(String::as_str).collect(),
            None => src.columns.iter().map(|c| c.name.as_str()).collect(),
        };
        let sql = copy_to_sql(&src, &cols, &req.format);
        let k = u32::try_from(cols.len()).unwrap_or(u32::MAX);

        // İş kaydı `.tmp`'den önce: ön iptalde ve yinelenen `jobId`'de dosya oluşturulmaz.
        let (ctl, _job) = self.jobs.register(job_id)?;
        if ctl.is_cancelled() {
            return Ok(pre_cancelled(events));
        }
        let file = TmpFile::create(Path::new(&req.path))?;
        let profile = SessionProfile::Transfer { read_only: true, lock_timeout_ms: EXPORT_LOCK_TIMEOUT_MS };
        let conn = self.mgr.open_dedicated(server, Target::Database(db_oid), profile).await?;
        ctl.set_cancel_handle(conn.cancel.clone());
        let job = Job { req, sql, k, ctl: &ctl };
        Ok(job.run(conn, file, events).await)
    }
}

impl Job<'_> {
    /// `started` → `phase(copy)` → akış → (başarıda) `rename` → `finished`. Bağlantı ve `.tmp` `finished`'tan önce
    /// kapanır/silinir.
    async fn run(&self, conn: DedicatedConn, mut file: TmpFile, events: &mut impl EventSink) -> CsvSummary {
        let started = std::time::Instant::now();
        emit(events, self.ctl, CsvEvent::Started);
        emit(events, self.ctl, CsvEvent::Phase { phase: CsvPhase::Copy });
        let mut totals = Totals { bytes: 0, records: 0 };
        let streamed = self.stream(&conn.client, &mut file, events, &mut totals).await;
        // Akış düşürüldü; bağlantı kapanır (sunucuda oturum kalmaz).
        drop(conn);
        let end = match streamed {
            Ok(()) => {
                // `Running → Committing`; başarısızsa iptal önce geldi.
                if self.ctl.begin_commit() {
                    match file.commit().await {
                        Ok(()) => Ending {
                            outcome: CsvOutcome::Success,
                            error: None,
                            hint: None,
                            failed_record: None,
                            rows: Some(totals.records),
                        },
                        Err(CommitError::Busy) => write_failed_with(EXPORT_TARGET_BUSY_MSG),
                        Err(CommitError::Other) => write_failed(),
                    }
                } else {
                    drop(file);
                    Ending::cancelled()
                }
            }
            Err(fail) => {
                drop(file);
                if self.ctl.is_cancelled() { Ending::cancelled() } else { failure(fail) }
            }
        };
        let mut summary =
            finish_summary(end, totals.records, totals.bytes, false, self.ctl.late_cancel(), ms(started.elapsed()));
        if summary.outcome == CsvOutcome::Success {
            summary.output_path = Some(self.req.path.clone());
        }
        // Son olay; alıcı gittiyse yapılacak bir şey kalmamıştır.
        let _ = events.send(CsvEvent::Finished(summary.clone()));
        summary
    }

    /// [BOM] → `copy_out` → parçalar dosyaya ve sayıma. Her `await` iptal bayrağıyla yarışır. İlerleme ilk parçada
    /// ve sonra en çok `PROGRESS_EVERY`'de bir `(yazılan bayt, sayılan kayıt)` ile bildirilir.
    async fn stream(
        &self,
        client: &Client,
        file: &mut TmpFile,
        events: &mut impl EventSink,
        totals: &mut Totals,
    ) -> Result<(), Fail> {
        let ctl = self.ctl;
        let format = &self.req.format;
        if ctl.is_cancelled() {
            return Err(Fail::Cancelled);
        }
        if self.req.bom {
            file.write(BOM).map_err(|_| Fail::Write)?;
            totals.bytes += BOM.len() as u64;
        }
        let stream = tokio::select! {
            biased;
            () = ctl.cancelled() => return Err(Fail::Cancelled),
            r = client.copy_out(self.sql.as_str()) => r.map_err(Fail::Db)?,
        };
        let mut stream = pin!(stream);
        let mut split = Splitter::new(Dialect::from_format(format));
        let mut counter = Counter::new(Dialect::from_format(format), format.header, Some(self.k), None);
        let mut last: Option<Instant> = None;
        loop {
            let item = tokio::select! {
                biased;
                () = ctl.cancelled() => return Err(Fail::Cancelled),
                item = stream.next() => item,
            };
            let Some(chunk) = item else { break };
            let chunk = chunk.map_err(Fail::Db)?;
            file.write(&chunk).map_err(|_| Fail::Write)?;
            totals.bytes += chunk.len() as u64;
            split.feed(&chunk, &mut counter);
            totals.records = counter.sent();
            let now = Instant::now();
            if last.is_none_or(|t| now.duration_since(t) >= PROGRESS_EVERY) {
                last = Some(now);
                emit(events, ctl, CsvEvent::Progress { bytes: totals.bytes, total_bytes: None, records: totals.records });
            }
        }
        // COPY her kaydı `\n` ile bitirir; kapanmamış kayıt kalmaz. Kalırsa yalnız sayım eksik olur (dosya PG'nin
        // çıktısıdır); geliştirmede yakalanır.
        let finished = counter.finish(&mut split);
        debug_assert!(finished.is_ok(), "COPY çıktısı kapanmamış tırnakla bitti");
        totals.records = counter.sent();
        Ok(())
    }
}

fn write_failed_with(message: &'static str) -> Ending {
    Ending::failed(CsvDbError { sqlstate: None, message: message.to_string(), detail: None, hint: None }, None, None)
}

fn write_failed() -> Ending {
    write_failed_with(EXPORT_WRITE_MSG)
}

/// Bayraksız hata → `Failed`. İpucu yalnız 42501 ve 22P05 içindir; bayraksız 57014 ipucusuzdur (B8).
fn failure(fail: Fail) -> Ending {
    match fail {
        Fail::Cancelled => Ending::cancelled(),
        Fail::Write => write_failed(),
        Fail::Db(e) => {
            let hint = e.code().and_then(|c| hint_for(Op::Export, Some(CsvPhase::Copy), c.code()));
            Ending::failed(db_error(&e), hint, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, RwLock};

    use pgt_core::ErrorPayload;
    use pgt_core::connection::ConnectionManager;
    use pgt_core::registry::Registry;
    use pgt_ddl::{ObjectKind, ObjectRef};

    use super::*;
    use crate::model::{CsvEncoding, CsvFormat};
    use crate::validate::tests::{col, source};

    const MARK: &str = "pgt_csv_yol_e7";

    fn tmp_files(dir: &Path) -> usize {
        std::fs::read_dir(dir).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp")).count()
    }

    #[test]
    fn tmp_file_drop_removes_tmp_and_keeps_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.csv");
        std::fs::write(&target, b"eski").unwrap();
        let mut f = TmpFile::create(&target).unwrap();
        f.write(b"yeni").unwrap();
        assert_eq!(tmp_files(dir.path()), 1);
        drop(f);
        assert_eq!(tmp_files(dir.path()), 0);
        assert_eq!(std::fs::read(&target).unwrap(), b"eski");
        // Hedef yokken düşen dosya hedef bırakmaz.
        let missing = dir.path().join("b.csv");
        drop(TmpFile::create(&missing).unwrap());
        assert!(!missing.exists());
        assert_eq!(tmp_files(dir.path()), 0);
    }

    #[tokio::test]
    async fn tmp_file_commit_replaces_existing_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.csv");
        let mut f = TmpFile::create(&target).unwrap();
        f.write(BOM).unwrap();
        f.write(b"id\n1\n").unwrap();
        f.commit().await.unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"\xEF\xBB\xBFid\n1\n");
        assert_eq!(tmp_files(dir.path()), 0);
        // Var olan hedefin üzerine yazılır (kaydet diyaloğu onay verdi).
        let mut f = TmpFile::create(&target).unwrap();
        f.write(b"ikinci\n").unwrap();
        f.commit().await.unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"ikinci\n");
        assert_eq!(tmp_files(dir.path()), 0);
    }

    /// `rename` başarısız: `.tmp` silinir, hedef (burada sonradan konan dolu klasör) değişmez.
    #[tokio::test]
    async fn tmp_file_failed_rename_removes_tmp_and_keeps_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.csv");
        let mut f = TmpFile::create(&target).unwrap();
        f.write(b"yeni\n").unwrap();
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("icerik.txt"), b"eski").unwrap();
        assert_eq!(f.commit().await, Err(CommitError::Other));
        assert_eq!(tmp_files(dir.path()), 0);
        assert!(target.is_dir());
        assert_eq!(std::fs::read(target.join("icerik.txt")).unwrap(), b"eski");
    }

    /// Windows paylaşım ihlali (32): `.tmp`'yi silme paylaşımı olmadan açık tutan süreç (AV/dizinleyici emsali).
    /// Kısa tutulursa yeniden deneme başarılı olur; sürekli tutulursa `Busy` döner ve hedef değişmez. Hedefi
    /// paylaşımsız açık tutan uygulama ise bu makinede 5 (erişim reddi) verir: o durum `Other`'dır.
    #[cfg(windows)]
    #[tokio::test]
    async fn tmp_file_rename_sharing_violation_is_retried() {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE (FILE_SHARE_DELETE yok).
        let hold = |p: &Path| OpenOptions::new().read(true).share_mode(1 | 2).open(p).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.csv");
        std::fs::write(&target, b"eski").unwrap();

        // Kısa süreli tutma: ilk denemeler 32 alır, sonra `rename` geçer.
        let mut f = TmpFile::create(&target).unwrap();
        f.write(b"yeni\n").unwrap();
        let held = hold(&f.tmp);
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(250));
            drop(held);
        });
        f.commit().await.unwrap();
        release.join().unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"yeni\n");
        assert_eq!(tmp_files(dir.path()), 0);

        // Sürekli tutma: `Busy`; hedef değişmez. Tutan süreç silmeyi de engellediği için `.tmp` ancak bırakılınca
        // silinebilir (burada test siler).
        let mut f = TmpFile::create(&target).unwrap();
        f.write(b"ucuncu\n").unwrap();
        let tmp = f.tmp.clone();
        let held = hold(&tmp);
        assert_eq!(f.commit().await, Err(CommitError::Busy));
        assert_eq!(std::fs::read(&target).unwrap(), b"yeni\n");
        drop(held);
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(tmp_files(dir.path()), 0);

        // Hedefi paylaşımsız açık tutan uygulama: 5 → `Other` (`EXPORT_WRITE_MSG`); `.tmp` silinir.
        let held = OpenOptions::new().read(true).share_mode(0).open(&target).unwrap();
        let mut f = TmpFile::create(&target).unwrap();
        f.write(b"dorduncu\n").unwrap();
        assert_eq!(f.commit().await, Err(CommitError::Other));
        drop(held);
        assert_eq!(std::fs::read(&target).unwrap(), b"yeni\n");
        assert_eq!(tmp_files(dir.path()), 0);
    }

    #[test]
    fn rename_retries_only_sharing_violations() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let zero = std::time::Duration::ZERO;
        let os = std::io::Error::from_raw_os_error;
        // İki ihlalden sonra başarı.
        let mut calls = 0;
        let r = rename_with_retry(a, b, zero, |_, _| {
            calls += 1;
            if calls <= 2 { Err(os(32)) } else { Ok(()) }
        });
        assert_eq!((r, calls), (Ok(()), 3));
        // Hep ihlal (32 ya da 33): ilk deneme + `RENAME_RETRIES` → `Busy`.
        for code in [32, 33] {
            let mut calls = 0;
            let r = rename_with_retry(a, b, zero, |_, _| {
                calls += 1;
                Err(os(code))
            });
            assert_eq!((r, calls), (Err(CommitError::Busy), RENAME_RETRIES + 1), "{code}");
        }
        // Başka hata yeniden denenmez.
        let mut calls = 0;
        let r = rename_with_retry(a, b, zero, |_, _| {
            calls += 1;
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
        });
        assert_eq!((r, calls), (Err(CommitError::Other), 1));
    }

    #[test]
    fn busy_and_write_messages_are_failed_without_sqlstate() {
        for (end, msg) in [(write_failed_with(EXPORT_TARGET_BUSY_MSG), EXPORT_TARGET_BUSY_MSG), (write_failed(), EXPORT_WRITE_MSG)] {
            let error = end.error.unwrap();
            assert_eq!((end.outcome, error.sqlstate, error.message.as_str()), (CsvOutcome::Failed, None, msg));
        }
        assert!(!EXPORT_TARGET_BUSY_MSG.contains(':') && !EXPORT_TARGET_BUSY_MSG.contains('{'));
    }

    #[test]
    fn tmp_file_target_errors_are_config_without_path() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [dir.path().join(MARK).join("a.csv"), dir.path().to_path_buf()];
        for (i, target) in cases.iter().enumerate() {
            let e = match TmpFile::create(target) {
                Ok(_) => panic!("hata bekleniyordu: durum {i}"),
                Err(e) => e,
            };
            let p = ErrorPayload::from(&e);
            assert_eq!((p.code.as_str(), p.message.as_str(), p.detail.as_ref()), ("config", EXPORT_TARGET_MSG, None), "{i}");
            assert!(!p.message.contains(MARK) && !format!("{e:?}").contains(MARK), "{i}");
        }
        assert_eq!(tmp_files(dir.path()), 0);
    }

    #[test]
    fn bom_only_with_utf8() {
        let src = source(vec![col(1, "id", true, false)]);
        let mut req = CsvExportRequest {
            path: std::env::temp_dir().join("a.csv").to_str().unwrap().to_string(),
            object: ObjectRef { kind: ObjectKind::Table, oid: 1 },
            fingerprint: String::new(),
            columns: None,
            format: CsvFormat { encoding: CsvEncoding::Win1254, ..CsvFormat::default() },
            bom: true,
        };
        let errors = validate_export(&req, &src);
        assert_eq!(errors.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), ["format.encoding"]);
        req.format.encoding = CsvEncoding::Utf8;
        assert!(validate_export(&req, &src).is_empty());
        req.bom = false;
        req.format.encoding = CsvEncoding::Win1254;
        assert!(validate_export(&req, &src).is_empty());
    }

    #[test]
    fn failure_hints_and_write_error() {
        let end = failure(Fail::Write);
        let error = end.error.unwrap();
        assert_eq!((end.outcome, error.sqlstate, error.message.as_str()), (CsvOutcome::Failed, None, EXPORT_WRITE_MSG));
        let end = failure(Fail::Db(tokio_postgres::Error::__private_api_timeout()));
        assert_eq!((end.outcome, end.hint), (CsvOutcome::Failed, None));
        assert_eq!(failure(Fail::Cancelled).outcome, CsvOutcome::Cancelled);
    }

    struct NullSink;

    impl EventSink for NullSink {
        fn send(&mut self, _: CsvEvent) -> bool {
            true
        }
    }

    fn request(path: &str) -> CsvExportRequest {
        CsvExportRequest {
            path: path.into(),
            object: ObjectRef { kind: ObjectKind::Table, oid: 1 },
            fingerprint: String::new(),
            columns: None,
            format: CsvFormat::default(),
            bom: true,
        }
    }

    /// Tauri komutu geleceği `Send` olmalı (derleme denetimi).
    #[test]
    fn export_start_future_is_send() {
        fn assert_send<T: Send>(_: T) {}
        let m = CsvManager::new(Arc::new(ConnectionManager::new()), Arc::new(RwLock::new(Registry::unavailable("servers.json"))));
        let mut sink = NullSink;
        assert_send(m.export_start(Uuid::nil(), 1, request(""), Uuid::nil(), &mut sink));
    }

    /// Yalnız kayıtsız sunucu kapısını sınar; diğer kapılar `tests/export.rs` Docker testlerindedir.
    #[tokio::test]
    async fn export_start_rejects_unknown_server() {
        let m = CsvManager::new(Arc::new(ConnectionManager::new()), Arc::new(RwLock::new(Registry::unavailable("servers.json"))));
        let e = m.export_start(Uuid::new_v4(), 1, request("goreli.csv"), Uuid::new_v4(), &mut NullSink).await.unwrap_err();
        assert_eq!(e.code(), "unknown_server");
    }
}
