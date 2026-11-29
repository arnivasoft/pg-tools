//! İçe aktarma yürütücüsü (Plan 33a Karar 15; Task 6; spec §3.7).
//!
//! Sıra: kapılar (`gate.rs`) → iş kaydı → dosya + özel bağlantı (`SessionProfile::Transfer`; buraya dek hatalar komut
//! hatasıdır, B12) → `started` → `BEGIN` → [`phase(truncate)` + `TRUNCATE`] → `phase(copy)` + `copy_in` akışı
//! (`pump`) → `finish` → `Running → Committing` → `phase(commit)` + `COMMIT` → `finished`. Hata ya da iptalde sink
//! düşürülür (`CopyFail`), `ROLLBACK` `ROLLBACK_TIMEOUT` ile denenir ve bağlantı her durumda kapanır. `COMMIT` yalnız
//! iptal bayrağı temiz ve `finish` başarılıyken gönderilir.
//!
//! Gizlilik (Karar 19): günlüğe yalnız iş türü, sonuç, SQLSTATE, bayt/kayıt sayısı ve süre yazılır; SQL, yol, ad, PG
//! iletisi ve dosya içeriği yazılmaz. `PumpError`'ın `Debug`'ı yalnız SQLSTATE yazar; `Fail` ve `Ending` `Debug` taşımaz.

use std::future::Future;
use std::io::Cursor;
use std::path::Path;
use std::pin::{Pin, pin};
use std::task::{Context, Poll};
use std::time::Duration;

use futures_util::SinkExt;
use pgt_core::connection::{DedicatedConn, SessionProfile, Target};
use pgt_ddl::data::model::DataSource;
use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};
use tokio::time::Instant;
use tokio_postgres::{Client, CopyInSink};
use uuid::Uuid;

use crate::error::CsvError;
use crate::errors::{HINT_22P04, Op, db_error, hint_for, parse_copy_context, pg_line_record, rescan_record};
use crate::gate::import_gate;
use crate::inspect::{file_stamp, probe_field_count};
use crate::jobs::JobCtl;
use crate::model::{
    CsvDbError, CsvEncoding, CsvEvent, CsvFailedRecord, CsvImportRequest, CsvOutcome, CsvPhase, CsvSummary,
};
use crate::split::{Dialect, FLUSH_AT, IN_SLICE, OUT_MAX, Projector, READ_BUF, ShapeFailure, Splitter, strip_bom};
use crate::sql::{copy_from_sql, import_columns, truncate_sql};
use crate::validate::{first_error, validate_format, validate_import};
use crate::{CsvManager, EventSink};

/// `COMMIT` SQLSTATE'siz hatayla bitti: veri kaydedilmiş olabilir (veri düzenleyici emsali).
pub const UNKNOWN_OUTCOME_MSG: &str = "Sonuç bilinmiyor; tabloyu denetleyin.";
/// İptal `COMMIT` gönderildikten sonra geldi.
pub const NOTE_LATE_CANCEL: &str = "İptal geç kaldı; veri kaydedildi.";
/// Gönderilen kayıt ile PG'nin eklediği satır sayısı farklı (`{N}` gönderilen, `{M}` eklenen).
pub const NOTE_ROWS_MISMATCH: &str = "Gönderilen {N} kayıttan {M}'i eklendi; tetikleyiciler satır atlamış olabilir.";
/// Akış ortasında dosya okuma hatası (ileti ve yol aktarılmaz).
pub const READ_FAILED_MSG: &str = "Dosya okunurken hata oluştu.";

/// İlerleme olayları arasındaki en kısa süre (en çok 4 olay/sn).
pub(crate) const PROGRESS_EVERY: Duration = Duration::from_millis(250);
/// Hata ya da iptal sonrası `ROLLBACK` için en uzun bekleme; aşılırsa bağlantı düşürülür (sunucu geri alır).
pub(crate) const ROLLBACK_TIMEOUT: Duration = Duration::from_secs(2);

/// İzdüşüm çıkışının gittiği yer: gerçek yürütmede `copy_in` sink'i, testte sayan sahte sink.
pub(crate) trait ChunkSink {
    async fn send(&mut self, chunk: Vec<u8>) -> Result<(), tokio_postgres::Error>;
}

/// `CopyInSink`'e ince sarmalayıcı: `SinkExt::send` geri basınçla bekler.
struct CopySink<'a>(Pin<&'a mut CopyInSink<Cursor<Vec<u8>>>>);

impl ChunkSink for CopySink<'_> {
    async fn send(&mut self, chunk: Vec<u8>) -> Result<(), tokio_postgres::Error> {
        self.0.send(Cursor::new(chunk)).await
    }
}

/// `pump` sayaçları: tüketilen girdi baytı, gönderilen kayıt ve gözlenen en büyük `out` (bellek sözleşmesi, B7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PumpStats {
    pub bytes_in: u64,
    pub records: u64,
    pub max_out: usize,
}

/// `pump` hatası. `Debug` yalnız SQLSTATE yazar (PG iletisi değer içerebilir).
pub(crate) enum PumpError {
    Cancelled,
    Shape(ShapeFailure),
    Read,
    Db(tokio_postgres::Error),
}

impl std::fmt::Debug for PumpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PumpError::Cancelled => f.write_str("Cancelled"),
            PumpError::Shape(s) => f.debug_tuple("Shape").field(s).finish(),
            PumpError::Read => f.write_str("Read"),
            PumpError::Db(e) => f.debug_tuple("Db").field(&e.code().map(|c| c.code())).finish(),
        }
    }
}

/// Akış döngüsü (Karar 5, 15): `READ_BUF` okuma → `IN_SLICE` dilimleri → her dilimden sonra `out ≥ FLUSH_AT` ise
/// `take_out()` gönderilir. Veri **yalnız** `take_out()` ile gönderilir; bölücü `csv_shape` bulursa kalan `out`
/// gönderilmez. Her `await` iptal bayrağıyla yarışır. İlerleme ilk okumada ve sonra en çok `PROGRESS_EVERY`'de bir
/// `(tüketilen bayt, yazılan kayıt)` ile bildirilir. Başlık ve boş satır kuralları `Projector`'dadır; BOM çağıranın
/// işidir (`skip_bom`).
pub(crate) async fn pump<R: AsyncRead + Unpin, S: ChunkSink>(
    mut reader: R,
    proj: &mut Projector,
    sink: &mut S,
    ctl: &JobCtl,
    progress: &mut impl FnMut(u64, u64),
) -> Result<PumpStats, PumpError> {
    let mut split = Splitter::new(proj.dialect());
    let mut buf = vec![0u8; READ_BUF];
    let mut stats = PumpStats { bytes_in: 0, records: 0, max_out: 0 };
    let mut last: Option<Instant> = None;
    loop {
        if ctl.is_cancelled() {
            return Err(PumpError::Cancelled);
        }
        let n = tokio::select! {
            biased;
            () = ctl.cancelled() => return Err(PumpError::Cancelled),
            r = reader.read(&mut buf) => r.map_err(|_| PumpError::Read)?,
        };
        if n == 0 {
            break;
        }
        stats.bytes_in += n as u64;
        for slice in buf[..n].chunks(IN_SLICE) {
            split.feed(slice, proj);
            stats.max_out = stats.max_out.max(proj.out_len());
            debug_assert!(proj.out_len() <= OUT_MAX);
            if let Some(e) = proj.error() {
                return Err(PumpError::Shape(e));
            }
            if proj.out_len() >= FLUSH_AT {
                send(sink, proj.take_out(), ctl).await?;
            }
        }
        let now = Instant::now();
        if last.is_none_or(|t| now.duration_since(t) >= PROGRESS_EVERY) {
            last = Some(now);
            progress(stats.bytes_in, proj.records());
        }
    }
    proj.finish(&mut split);
    if let Some(e) = proj.error() {
        return Err(PumpError::Shape(e));
    }
    let rest = proj.take_out();
    if !rest.is_empty() {
        send(sink, rest, ctl).await?;
    }
    stats.records = proj.records();
    Ok(stats)
}

async fn send<S: ChunkSink>(sink: &mut S, chunk: Vec<u8>, ctl: &JobCtl) -> Result<(), PumpError> {
    tokio::select! {
        biased;
        () = ctl.cancelled() => Err(PumpError::Cancelled),
        r = sink.send(chunk) => r.map_err(PumpError::Db),
    }
}

/// Dosya başındaki UTF-8 BOM'u (yalnız `Utf8`) atlayan okuyucu ve atlanan bayt sayısı. İlk en çok 3 bayt okunur ve
/// geri kalanın önüne eklenir; ek tampon yoktur.
pub(crate) async fn skip_bom<R: AsyncRead + Unpin>(
    mut r: R,
    enc: CsvEncoding,
) -> std::io::Result<(tokio::io::Chain<Cursor<Vec<u8>>, R>, usize)> {
    let mut head = [0u8; 3];
    let mut n = 0;
    while n < head.len() {
        let k = r.read(&mut head[n..]).await?;
        if k == 0 {
            break;
        }
        n += k;
    }
    let (_, skip) = strip_bom(&head[..n], enc);
    Ok((Cursor::new(head[skip..n].to_vec()).chain(r), skip))
}

/// Okunan baytları sayan okuyucu (hata durumunda da `CsvSummary.bytes` için).
struct Counting<R> {
    inner: R,
    n: u64,
}

impl<R: AsyncRead + Unpin> AsyncRead for Counting<R> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let res = Pin::new(&mut self.inner).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = res {
            self.n += (buf.filled().len() - before) as u64;
        }
        res
    }
}

/// `COMMIT` öncesi yürütme hatası. `Db` evreyi taşır (0A000 ipucu evreye göre seçilir). `Debug` yoktur (PG iletisi).
enum Fail {
    Cancelled,
    Shape(ShapeFailure),
    Read,
    Db(tokio_postgres::Error, Option<CsvPhase>),
}

impl From<PumpError> for Fail {
    fn from(e: PumpError) -> Self {
        match e {
            PumpError::Cancelled => Fail::Cancelled,
            PumpError::Shape(s) => Fail::Shape(s),
            PumpError::Read => Fail::Read,
            PumpError::Db(e) => Fail::Db(e, Some(CsvPhase::Copy)),
        }
    }
}

/// İşin vardığı sonuç (özetin sayı dışı kısmı).
pub(crate) struct Ending {
    pub outcome: CsvOutcome,
    pub error: Option<CsvDbError>,
    pub hint: Option<&'static str>,
    pub failed_record: Option<CsvFailedRecord>,
    /// PG'nin eklediği satır (`finish`); yalnız `Success`'te özete girer.
    pub rows: Option<u64>,
}

impl Ending {
    pub(crate) fn cancelled() -> Self {
        Ending { outcome: CsvOutcome::Cancelled, error: None, hint: None, failed_record: None, rows: None }
    }

    pub(crate) fn failed(error: CsvDbError, hint: Option<&'static str>, failed_record: Option<CsvFailedRecord>) -> Self {
        Ending { outcome: CsvOutcome::Failed, error: Some(error), hint, failed_record, rows: None }
    }
}

/// `COMMIT` sonucunun eşlemesi (saf): başarı; SQLSTATE'li hata (ertelenmiş kısıt; sunucu geri aldı) → `Failed` +
/// ipucu (`Commit` evresi); SQLSTATE'siz hata (bağlantı koptu) → `Unknown` + `UNKNOWN_OUTCOME_MSG`.
pub(crate) fn commit_outcome(r: Result<(), tokio_postgres::Error>, rows: u64) -> Ending {
    match r {
        Ok(()) => Ending { outcome: CsvOutcome::Success, error: None, hint: None, failed_record: None, rows: Some(rows) },
        Err(e) => match e.code() {
            Some(code) => Ending::failed(db_error(&e), hint_for(Op::Import, Some(CsvPhase::Commit), code.code()), None),
            None => Ending {
                outcome: CsvOutcome::Unknown,
                error: Some(CsvDbError {
                    sqlstate: None,
                    message: UNKNOWN_OUTCOME_MSG.to_string(),
                    detail: None,
                    hint: None,
                }),
                hint: None,
                failed_record: None,
                rows: None,
            },
        },
    }
}

/// Özet (saf). `rows` ve notlar yalnız `Success`'te: önce `NOTE_ROWS_MISMATCH` (`rows ≠ records`), sonra
/// `NOTE_LATE_CANCEL`. `truncated = truncate && Success` (TRUNCATE uygulandı ve kalıcı).
pub(crate) fn finish_summary(
    end: Ending,
    records: u64,
    bytes: u64,
    truncate: bool,
    late_cancel: bool,
    elapsed_ms: u64,
) -> CsvSummary {
    let success = end.outcome == CsvOutcome::Success;
    let rows = if success { end.rows } else { None };
    let mut notes = Vec::new();
    if success {
        if let Some(m) = rows
            && m != records
        {
            notes.push(NOTE_ROWS_MISMATCH.replace("{N}", &records.to_string()).replace("{M}", &m.to_string()));
        }
        if late_cancel {
            notes.push(NOTE_LATE_CANCEL.to_string());
        }
    }
    CsvSummary {
        outcome: end.outcome,
        records,
        rows,
        bytes,
        elapsed_ms,
        truncated: truncate && success,
        error: end.error,
        failed_record: end.failed_record,
        hint: end.hint.map(str::to_string),
        notes,
        output_path: None,
    }
}

pub(crate) fn ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// Kayıttan önce iptal edilmiş iş (ön iptal, `jobs.rs`): dosya, bağlantı ve `.tmp` açılmadan `started` +
/// `finished(cancelled)` gönderilir. Sayılar sıfırdır.
pub(crate) fn pre_cancelled(events: &mut impl EventSink) -> CsvSummary {
    let _ = events.send(CsvEvent::Started);
    let summary = finish_summary(Ending::cancelled(), 0, 0, false, false, 0);
    let _ = events.send(CsvEvent::Finished(summary.clone()));
    summary
}

/// Olay gönderir; alıcı gittiyse iş iptal edilir (yedekleme emsali).
pub(crate) fn emit(events: &mut impl EventSink, ctl: &JobCtl, e: CsvEvent) {
    if !events.send(e) {
        ctl.cancel();
    }
}

/// Sunucu çağrısını iptal bayrağıyla yarıştırır; hata evresiyle döner.
async fn cancellable<T>(
    ctl: &JobCtl,
    phase: Option<CsvPhase>,
    fut: impl Future<Output = Result<T, tokio_postgres::Error>>,
) -> Result<T, Fail> {
    tokio::select! {
        biased;
        () = ctl.cancelled() => Err(Fail::Cancelled),
        r = fut => r.map_err(|e| Fail::Db(e, phase)),
    }
}

/// `ROLLBACK` dener, sonucu yok sayar. Açılışta reddedilen COPY'den sonra tokio-postgres bağlantıyı kapatır; o zaman
/// hemen `Closed` döner ve özgün hata korunur. En çok `ROLLBACK_TIMEOUT` beklenir; bağlantı sonra düşürülür.
async fn rollback(client: &Client) {
    let _ = tokio::time::timeout(ROLLBACK_TIMEOUT, client.batch_execute("ROLLBACK")).await;
}

/// Çalıştırma bağlamı (istek, kaynak, eşlenen adlar).
struct Job<'a> {
    req: &'a CsvImportRequest,
    src: &'a DataSource,
    names: Vec<&'a str>,
    ctl: &'a JobCtl,
}

impl CsvManager {
    /// `csv_import_start` (spec §3.7, Karar 14–15). Kapı hataları ve ilk olaydan önceki dosya/bağlantı hataları komut
    /// hatasıdır; sonrası her zaman `CsvSummary` + son olay `finished`'tır. PG hataları `CsvSummary.error` olarak
    /// döner. Günlüğe yalnız sonuç, SQLSTATE, sayılar ve süre yazılır.
    #[allow(clippy::too_many_arguments)]
    pub async fn import_start(
        &self,
        server: Uuid,
        db_oid: u32,
        req: CsvImportRequest,
        job_id: Uuid,
        confirmed: bool,
        confirmed_production: bool,
        events: &mut impl EventSink,
    ) -> Result<CsvSummary, CsvError> {
        let started = std::time::Instant::now();
        let res = self.import_start_inner(server, db_oid, &req, job_id, confirmed, confirmed_production, events).await;
        let elapsed_ms = ms(started.elapsed());
        match &res {
            Ok(s) => tracing::info!(
                kind = "csv_import",
                outcome = s.outcome.as_str(),
                sqlstate = s.error.as_ref().and_then(|e| e.sqlstate.as_deref()).unwrap_or("-"),
                bytes = s.bytes,
                records = s.records,
                elapsed_ms
            ),
            Err(e) => tracing::debug!(kind = "csv_import", outcome = "error", code = %e.code(), elapsed_ms),
        }
        res
    }

    /// Kapı sırası (Karar 14): kayıtsız sunucu → kilit (yalnız registry; dosya, katalog ve bağlantı açılmaz) → biçim →
    /// kaynak + alan sayısı yoklaması → `import_gate` (istek, `fingerprint`, `fileStamp`, onaylar) → iş kaydı (ön
    /// iptalde `cancelled` özeti) → dosya → özel bağlantı → yürütme.
    #[allow(clippy::too_many_arguments)]
    async fn import_start_inner(
        &self,
        server: Uuid,
        db_oid: u32,
        req: &CsvImportRequest,
        job_id: Uuid,
        confirmed: bool,
        confirmed_production: bool,
        events: &mut impl EventSink,
    ) -> Result<CsvSummary, CsvError> {
        let guard = self.guard(server)?;
        if guard.locked {
            return Err(CsvError::Locked);
        }
        first_error(validate_format(&req.format))?;
        let (src, _) = self.load_target(server, db_oid, req.object).await?;
        let path = Path::new(&req.path);
        let k = if path.is_absolute() { probe_field_count(path, &req.format).await? } else { None };
        let errors = validate_import(req, &src, k);
        let fingerprint_ok = src.fingerprint == req.fingerprint;
        // Göreli yol `validate_import`'ta alan hatasıdır ve kapıda damgadan önce gelir.
        let stamp_ok = if errors.is_empty() { file_stamp(path).await? == req.file_stamp } else { true };
        import_gate(false, &errors, fingerprint_ok, stamp_ok, req.truncate, guard.production, confirmed, confirmed_production)?;

        let (ctl, _job) = self.jobs.register(job_id)?;
        if ctl.is_cancelled() {
            // Ön iptal: dosya açılmaz, bağlantı kurulmaz; TRUNCATE ve COPY gönderilmez.
            return Ok(pre_cancelled(events));
        }
        let file = tokio::fs::File::open(path).await.map_err(|e| CsvError::invalid_source(&e))?;
        let profile = SessionProfile::Transfer { read_only: false, lock_timeout_ms: req.lock_timeout_ms };
        let conn = self.mgr.open_dedicated(server, Target::Database(db_oid), profile).await?;
        ctl.set_cancel_handle(conn.cancel.clone());
        let (_, names) = import_columns(&req.mapping);
        let job = Job { req, src: &src, names, ctl: &ctl };
        Ok(job.run(conn, file, events).await)
    }
}

impl Job<'_> {
    /// `started` → yükleme → `COMMIT` ya da geri alma → (hatada) kayıt taraması → `finished`.
    async fn run(&self, conn: DedicatedConn, file: tokio::fs::File, events: &mut impl EventSink) -> CsvSummary {
        let started = std::time::Instant::now();
        emit(events, self.ctl, CsvEvent::Started);
        let (selected, _) = import_columns(&self.req.mapping);
        let mut proj = Projector::new(Dialect::from_format(&self.req.format), self.req.format.header, selected);
        let mut bytes = 0u64;
        let loaded = self.load(&conn.client, file, &mut proj, events, &mut bytes).await;
        let cancelled = self.ctl.is_cancelled();
        let end = match loaded {
            Ok(rows) => {
                let end = self.commit(&conn.client, rows, events).await;
                drop(conn);
                end
            }
            Err(fail) => {
                rollback(&conn.client).await;
                // Bağlantı taramadan önce kapanır: sunucuda açık transaction ya da oturum kalmaz.
                drop(conn);
                if cancelled { Ending::cancelled() } else { self.failure(fail).await }
            }
        };
        let summary =
            finish_summary(end, proj.records(), bytes, self.req.truncate, self.ctl.late_cancel(), ms(started.elapsed()));
        // Son olay; alıcı gittiyse yapılacak bir şey kalmamıştır.
        let _ = events.send(CsvEvent::Finished(summary.clone()));
        summary
    }

    /// `BEGIN` → [`TRUNCATE`] → `copy_in` + `pump` → `finish`; PG'nin eklediği satır sayısını döner. Sink bu işlevin
    /// içinde yaşar: hata ya da iptalde düşer ve `CopyFail` gönderir.
    async fn load(
        &self,
        client: &Client,
        file: tokio::fs::File,
        proj: &mut Projector,
        events: &mut impl EventSink,
        bytes: &mut u64,
    ) -> Result<u64, Fail> {
        let ctl = self.ctl;
        if ctl.is_cancelled() {
            return Err(Fail::Cancelled);
        }
        let (reader, skip) = skip_bom(file, self.req.format.encoding).await.map_err(|_| Fail::Read)?;
        let mut reader = Counting { inner: reader, n: skip as u64 };
        *bytes = reader.n;
        cancellable(ctl, None, client.batch_execute("BEGIN")).await?;
        if self.req.truncate {
            emit(events, ctl, CsvEvent::Phase { phase: CsvPhase::Truncate });
            cancellable(ctl, Some(CsvPhase::Truncate), client.batch_execute(&truncate_sql(self.src))).await?;
        }
        emit(events, ctl, CsvEvent::Phase { phase: CsvPhase::Copy });
        let sql = copy_from_sql(self.src, &self.names, &self.req.format);
        let sink = cancellable(ctl, Some(CsvPhase::Copy), client.copy_in::<_, Cursor<Vec<u8>>>(&sql)).await?;
        let mut sink = pin!(sink);
        let total = self.req.file_stamp.size;
        let skip = skip as u64;
        let pumped = {
            let mut out = CopySink(sink.as_mut());
            let mut progress = |b: u64, records: u64| {
                emit(events, ctl, CsvEvent::Progress { bytes: b + skip, total_bytes: Some(total), records });
            };
            pump(&mut reader, proj, &mut out, ctl, &mut progress).await
        };
        *bytes = reader.n;
        pumped?;
        cancellable(ctl, Some(CsvPhase::Copy), sink.as_mut().finish()).await
    }

    /// `Running → Committing` (başarısızsa iptal: geri alınır) → `phase(commit)` + `COMMIT`. `COMMIT`'e iptal
    /// gönderilmez; sonra gelen iptal yalnız `late_cancel` kurar.
    async fn commit(&self, client: &Client, rows: u64, events: &mut impl EventSink) -> Ending {
        if !self.ctl.begin_commit() {
            rollback(client).await;
            return Ending::cancelled();
        }
        emit(events, self.ctl, CsvEvent::Phase { phase: CsvPhase::Commit });
        commit_outcome(client.batch_execute("COMMIT").await, rows)
    }

    /// PG'nin `line N`'i gönderilen akışın PG satırıdır, kayıt değil (§13): önce kayıt numarası bulunur
    /// (`pg_line_record`), sonra kayıt aynı kurallarla toplanır (`rescan_record`). İki tarama da hedefte durur.
    async fn locate(&self, n: u64) -> Option<CsvFailedRecord> {
        let path = Path::new(&self.req.path);
        let (selected, _) = import_columns(&self.req.mapping);
        let record = pg_line_record(path, &self.req.format, &selected, n, self.ctl).await?;
        rescan_record(path, &self.req.format, self.k(), record, self.ctl).await
    }

    /// İzdüşümün K'si (eşleme uzunluğu); yeniden tarama aynı numaralandırmayı kullanır.
    fn k(&self) -> Option<u32> {
        Some(u32::try_from(self.req.mapping.len()).unwrap_or(u32::MAX))
    }

    /// Bayraksız hata → `Failed`. `csv_shape` ve COPY bağlamlı PG hatasında hatalı kayıt dosya yeniden taranarak
    /// bulunur (Karar 16). Bayraksız 57014 (başka oturumun iptali) ipucusuz `Failed`'dır (B8).
    async fn failure(&self, fail: Fail) -> Ending {
        let path = Path::new(&self.req.path);
        match fail {
            Fail::Cancelled => Ending::cancelled(),
            Fail::Read => Ending::failed(
                CsvDbError { sqlstate: None, message: READ_FAILED_MSG.to_string(), detail: None, hint: None },
                None,
                None,
            ),
            Fail::Shape(s) => {
                let record = rescan_record(path, &self.req.format, self.k(), s.record, self.ctl).await.unwrap_or_else(|| {
                    CsvFailedRecord { record: s.record, line: s.line, raw: String::new(), raw_truncated: false, column: None }
                });
                let error = CsvDbError { sqlstate: None, message: s.message(), detail: None, hint: None };
                Ending::failed(error, Some(HINT_22P04), Some(record))
            }
            Fail::Db(e, phase) => {
                let error = db_error(&e);
                let hint = e.code().and_then(|c| hint_for(Op::Import, phase, c.code()));
                let columns: Vec<String> = self.names.iter().map(|s| s.to_string()).collect();
                let context = match phase {
                    Some(CsvPhase::Copy) => e
                        .as_db_error()
                        .and_then(|d| d.where_())
                        .and_then(|w| parse_copy_context(w, &self.src.name, &columns)),
                    _ => None,
                };
                let failed_record = match context {
                    Some((n, column)) => self.locate(n).await.map(|r| CsvFailedRecord { column, ..r }),
                    None => None,
                };
                Ending::failed(error, hint, failed_record)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, RwLock};

    use pgt_core::connection::ConnectionManager;
    use pgt_core::registry::Registry;

    use super::*;
    use crate::split::ShapeKind;

    const STD: Dialect = Dialect { d: b',', q: b'"', e: b'"' };

    /// Sayan sahte sink: isteğe bağlı olarak baytları tutar ve `fail_at`'inci gönderimde hata verir.
    #[derive(Default)]
    struct FakeSink {
        keep: bool,
        data: Vec<u8>,
        chunks: usize,
        max_chunk: usize,
        fail_at: Option<usize>,
    }

    impl ChunkSink for FakeSink {
        async fn send(&mut self, chunk: Vec<u8>) -> Result<(), tokio_postgres::Error> {
            if self.fail_at == Some(self.chunks) {
                return Err(tokio_postgres::Error::__private_api_timeout());
            }
            self.chunks += 1;
            self.max_chunk = self.max_chunk.max(chunk.len());
            if self.keep {
                self.data.extend_from_slice(&chunk);
            }
            Ok(())
        }
    }

    fn projector(header: bool, selected: &[bool]) -> Projector {
        Projector::new(STD, header, selected.to_vec())
    }

    /// Tek parça beslemenin izdüşümü (beklenen çıktı).
    fn expected(input: &[u8], header: bool, selected: &[bool]) -> Vec<u8> {
        let mut s = Splitter::new(STD);
        let mut p = projector(header, selected);
        s.feed(input, &mut p);
        p.finish(&mut s);
        assert_eq!(p.error(), None);
        p.take_out()
    }

    /// Başlık, çok satırlı tırnaklı alanlar, boş satırlar, `\.` ve karışık satır sonları; ~1,6 MB.
    fn sample() -> Vec<u8> {
        let mut v = b"id,ad,not\r\n".to_vec();
        for i in 0..120_000u32 {
            match i % 5 {
                0 => v.extend_from_slice(format!("{i},\"çok\nsatır\",x\r\n").as_bytes()),
                1 => v.extend_from_slice(format!("{i},a\"\"b,\"\\.\"\n").as_bytes()),
                2 => v.extend_from_slice(b"\n"),
                3 => v.extend_from_slice(format!("{i},ab\"c,d\"e,z\r").as_bytes()),
                _ => v.extend_from_slice(format!("{i},,\"\"\n").as_bytes()),
            }
        }
        v
    }

    async fn run_pump<R: AsyncRead + Unpin>(
        reader: R,
        p: &mut Projector,
        sink: &mut FakeSink,
        ctl: &JobCtl,
    ) -> (Result<PumpStats, PumpError>, Vec<(u64, u64)>) {
        let mut calls = Vec::new();
        let res = pump(reader, p, sink, ctl, &mut |b, r| calls.push((b, r))).await;
        (res, calls)
    }

    #[tokio::test]
    async fn pump_sends_exact_projection_in_bounded_chunks() {
        let input = sample();
        let sel = [true, false, true];
        let mut p = projector(true, &sel);
        let mut sink = FakeSink { keep: true, ..FakeSink::default() };
        let (res, calls) = run_pump(&input[..], &mut p, &mut sink, &JobCtl::default()).await;
        let stats = res.unwrap();
        assert_eq!(sink.data, expected(&input, true, &sel));
        assert!(sink.chunks > 2, "{}", sink.chunks);
        assert!(sink.max_chunk <= OUT_MAX && stats.max_out <= OUT_MAX);
        assert_eq!(stats.bytes_in, input.len() as u64);
        assert_eq!(stats.records, 96_000);
        assert_eq!(p.records(), stats.records);
        // İlk okumada ilerleme gelir (hızlı akışta tek olay).
        assert_eq!(calls.first().map(|c| c.0), Some(READ_BUF as u64));
    }

    /// `IN_SLICE` boyunda, kayıt sınırında biten blokları `left` bayt boyunca tekrarlayan üretici (bellek ayırmaz).
    struct Repeat {
        block: Vec<u8>,
        pos: usize,
        left: u64,
    }

    impl AsyncRead for Repeat {
        fn poll_read(mut self: Pin<&mut Self>, _: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
            while buf.remaining() > 0 && self.left > 0 {
                let pos = self.pos;
                let n = buf.remaining().min(self.block.len() - pos).min(usize::try_from(self.left).unwrap_or(usize::MAX));
                buf.put_slice(&self.block[pos..pos + n]);
                self.pos = (pos + n) % self.block.len();
                self.left -= n as u64;
            }
            Poll::Ready(Ok(()))
        }
    }

    fn block() -> Vec<u8> {
        let recs: [&[u8]; 4] = [b"abc,\"d\ne\",ghi\n", b"\\.,\"x\"\"y\",z\r\n", b"\n", b"p,q,r\r"];
        let mut block = Vec::with_capacity(IN_SLICE);
        let mut i = 0;
        while block.len() + 32 <= IN_SLICE {
            block.extend_from_slice(recs[i % recs.len()]);
            i += 1;
        }
        let pad = IN_SLICE - block.len() - 5;
        block.extend(std::iter::repeat_n(b'x', pad));
        block.extend_from_slice(b",y,z\n");
        block
    }

    /// Bellek sözleşmesi (B7): 8 MiB ve 128 MiB'lık akışlarda en büyük `out` aynıdır ve `OUT_MAX`'ı aşmaz.
    #[tokio::test]
    async fn pump_memory_bound_independent_of_size() {
        let mut maxes = Vec::new();
        for mib in [8u64, 128] {
            let reader = Repeat { block: block(), pos: 0, left: mib * 1024 * 1024 };
            let mut p = projector(false, &[true, false, true]);
            let mut sink = FakeSink::default();
            let (res, _) = run_pump(reader, &mut p, &mut sink, &JobCtl::default()).await;
            let stats = res.unwrap();
            assert_eq!(stats.bytes_in, mib * 1024 * 1024);
            assert!(sink.max_chunk <= OUT_MAX && stats.max_out <= OUT_MAX, "{stats:?}");
            assert!(stats.max_out >= FLUSH_AT);
            maxes.push(stats.max_out);
        }
        assert_eq!(maxes[0], maxes[1], "en büyük out dosya boyutundan bağımsız olmalı");
    }

    /// Her okumada 100 ms bekleyen okuyucu (duraklatılmış saatte kendiliğinden ilerler).
    struct Slow<R> {
        inner: R,
        sleep: Option<Pin<Box<tokio::time::Sleep>>>,
    }

    impl<R: AsyncRead + Unpin> AsyncRead for Slow<R> {
        fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
            let sleep = self.sleep.get_or_insert_with(|| Box::pin(tokio::time::sleep(Duration::from_millis(100))));
            if sleep.as_mut().poll(cx).is_pending() {
                return Poll::Pending;
            }
            self.sleep = None;
            Pin::new(&mut self.inner).poll_read(cx, buf)
        }
    }

    #[tokio::test(start_paused = true)]
    async fn pump_progress_is_monotonic_and_throttled() {
        let input = sample();
        let reader = Slow { inner: &input[..], sleep: None };
        let mut p = projector(true, &[true, true, true]);
        let mut sink = FakeSink::default();
        let mut calls: Vec<(u64, u64, Instant)> = Vec::new();
        let res = pump(reader, &mut p, &mut sink, &JobCtl::default(), &mut |b, r| calls.push((b, r, Instant::now()))).await;
        res.unwrap();
        assert!(calls.len() >= 2, "{}", calls.len());
        for w in calls.windows(2) {
            assert!(w[1].0 > w[0].0, "bayt artmalı");
            assert!(w[1].1 >= w[0].1, "kayıt azalmamalı");
            assert!(w[1].2.duration_since(w[0].2) >= PROGRESS_EVERY);
        }
        assert!(calls.last().unwrap().0 <= input.len() as u64);
    }

    #[tokio::test]
    async fn pump_cancel_shape_and_sink_errors() {
        let input = sample();
        // Başlamadan iptal.
        let ctl = JobCtl::default();
        ctl.cancel();
        let mut sink = FakeSink::default();
        let (res, _) = run_pump(&input[..], &mut projector(true, &[true, true, true]), &mut sink, &ctl).await;
        assert!(matches!(res, Err(PumpError::Cancelled)), "{res:?}");
        assert_eq!(sink.chunks, 0);
        // Akış ortasında iptal (ilk ilerlemede).
        let ctl = JobCtl::default();
        let mut sink = FakeSink::default();
        let mut p = projector(true, &[true, true, true]);
        let res = pump(&input[..], &mut p, &mut sink, &ctl, &mut |_, _| ctl.cancel()).await;
        assert!(matches!(res, Err(PumpError::Cancelled)), "{res:?}");
        // Kapanmamış tırnak: hiçbir şey gönderilmez (kalan `out` dahil).
        let mut sink = FakeSink::default();
        let (res, _) =
            run_pump(&b"a,b\n1,2\n3,\"acik"[..], &mut projector(true, &[true, true]), &mut sink, &JobCtl::default()).await;
        match res {
            Err(PumpError::Shape(s)) => assert_eq!((s.record, s.line, s.kind), (2, 3, ShapeKind::Unterminated)),
            other => panic!("{other:?}"),
        }
        assert_eq!(sink.chunks, 0);
        // Alan sayısı uyuşmazlığı: önceki kayıtlar `out`'ta kalsa da gönderilmez.
        let mut sink = FakeSink::default();
        let (res, _) =
            run_pump(&b"a,b\n1,2\n3,4,5\n6,7\n"[..], &mut projector(true, &[true, true]), &mut sink, &JobCtl::default())
                .await;
        match res {
            Err(PumpError::Shape(s)) => {
                assert_eq!((s.record, s.line, s.kind), (2, 3, ShapeKind::Fields { expected: 2, found: 3 }))
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(sink.chunks, 0);
        // Sink hatası → `Db`.
        let mut sink = FakeSink { fail_at: Some(1), ..FakeSink::default() };
        let (res, _) = run_pump(&input[..], &mut projector(true, &[true, true, true]), &mut sink, &JobCtl::default()).await;
        assert!(matches!(res, Err(PumpError::Db(_))), "{res:?}");
        assert_eq!(sink.chunks, 1);
    }

    #[tokio::test]
    async fn skip_bom_only_for_utf8() {
        let data = b"\xEF\xBB\xBFa,b\n";
        let (mut r, skip) = skip_bom(&data[..], CsvEncoding::Utf8).await.unwrap();
        let mut out = Vec::new();
        r.read_to_end(&mut out).await.unwrap();
        assert_eq!((skip, out.as_slice()), (3, &b"a,b\n"[..]));
        let (mut r, skip) = skip_bom(&data[..], CsvEncoding::Win1254).await.unwrap();
        let mut out = Vec::new();
        r.read_to_end(&mut out).await.unwrap();
        assert_eq!((skip, out.as_slice()), (0, &data[..]));
        for short in [&b""[..], b"a", b"\xEF\xBB"] {
            let (mut r, skip) = skip_bom(short, CsvEncoding::Utf8).await.unwrap();
            let mut out = Vec::new();
            r.read_to_end(&mut out).await.unwrap();
            assert_eq!((skip, out.as_slice()), (0, short));
        }
    }

    #[test]
    fn commit_outcome_maps_unknown_and_success() {
        let end = commit_outcome(Err(tokio_postgres::Error::__private_api_timeout()), 5);
        assert_eq!(end.outcome, CsvOutcome::Unknown);
        let error = end.error.as_ref().unwrap();
        assert_eq!((error.sqlstate.as_deref(), error.message.as_str()), (None, UNKNOWN_OUTCOME_MSG));
        let s = finish_summary(end, 5, 10, true, false, 1);
        assert_eq!((s.outcome, s.rows, s.truncated, s.notes.len()), (CsvOutcome::Unknown, None, false, 0));
        let end = commit_outcome(Ok(()), 5);
        assert_eq!((end.outcome, end.rows), (CsvOutcome::Success, Some(5)));
    }

    #[test]
    fn finish_summary_notes_and_flags() {
        let ok = |rows| Ending { outcome: CsvOutcome::Success, error: None, hint: None, failed_record: None, rows: Some(rows) };
        let s = finish_summary(ok(3), 3, 100, true, false, 7);
        assert_eq!((s.outcome, s.records, s.rows, s.bytes, s.elapsed_ms), (CsvOutcome::Success, 3, Some(3), 100, 7));
        assert!(s.truncated && s.notes.is_empty() && s.output_path.is_none());
        // Geç iptal: yine `success`, not düşer.
        let s = finish_summary(ok(3), 3, 100, false, true, 7);
        assert_eq!((s.outcome, s.notes.as_slice(), s.truncated), (CsvOutcome::Success, &[NOTE_LATE_CANCEL.to_string()][..], false));
        // Satır sayısı farkı, ardından geç iptal.
        let s = finish_summary(ok(2), 3, 100, false, true, 7);
        let mismatch = NOTE_ROWS_MISMATCH.replace("{N}", "3").replace("{M}", "2");
        assert_eq!(s.notes, [mismatch, NOTE_LATE_CANCEL.to_string()]);
        // Başarısızlıkta satır, not ve `truncated` yok.
        let s = finish_summary(Ending::cancelled(), 3, 100, true, true, 7);
        assert_eq!((s.outcome, s.rows, s.truncated, s.notes.len(), s.error), (CsvOutcome::Cancelled, None, false, 0, None));
        assert_eq!(NOTE_ROWS_MISMATCH.matches("{N}").count() + NOTE_ROWS_MISMATCH.matches("{M}").count(), 2);
    }

    #[test]
    fn pump_error_debug_has_no_message() {
        let out = format!("{:?}", PumpError::Db(tokio_postgres::Error::__private_api_timeout()));
        assert_eq!(out, "Db(None)");
    }

    struct NullSink;

    impl EventSink for NullSink {
        fn send(&mut self, _: CsvEvent) -> bool {
            true
        }
    }

    /// Tauri komutu geleceği `Send` olmalı (derleme denetimi).
    #[test]
    fn import_start_future_is_send() {
        fn assert_send<T: Send>(_: T) {}
        let m = CsvManager::new(Arc::new(ConnectionManager::new()), Arc::new(RwLock::new(Registry::unavailable("servers.json"))));
        let req = CsvImportRequest {
            path: String::new(),
            file_stamp: crate::model::FileStamp::default(),
            object: pgt_ddl::ObjectRef { kind: pgt_ddl::ObjectKind::Table, oid: 1 },
            fingerprint: String::new(),
            format: crate::model::CsvFormat::default(),
            mapping: vec![None],
            truncate: false,
            lock_timeout_ms: 5000,
        };
        let mut sink = NullSink;
        assert_send(m.import_start(Uuid::nil(), 1, req, Uuid::nil(), true, false, &mut sink));
    }

    /// Yalnız kayıtsız sunucu kapısını sınar; kilit ve G/Ç öncesi kapıların Docker kanıtı `tests/import.rs`
    /// `import_gates`'tedir.
    #[tokio::test]
    async fn import_start_rejects_unknown_server() {
        let m = CsvManager::new(Arc::new(ConnectionManager::new()), Arc::new(RwLock::new(Registry::unavailable("servers.json"))));
        let req = CsvImportRequest {
            path: "goreli.csv".into(),
            file_stamp: crate::model::FileStamp::default(),
            object: pgt_ddl::ObjectRef { kind: pgt_ddl::ObjectKind::Table, oid: 1 },
            fingerprint: String::new(),
            format: crate::model::CsvFormat::default(),
            mapping: vec![None],
            truncate: false,
            lock_timeout_ms: 5000,
        };
        let e = m.import_start(Uuid::new_v4(), 1, req, Uuid::new_v4(), true, false, &mut NullSink).await.unwrap_err();
        assert_eq!(e.code(), "unknown_server");
    }
}
