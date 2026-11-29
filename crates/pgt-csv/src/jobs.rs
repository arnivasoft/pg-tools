//! Çalışan CSV işlerinin kaydı ve iş başına iptal durumu (Plan 33a Karar 15; pgt-backup `registry` emsali).
//!
//! Durum makinesi `Running → Cancelled` ya da `Running → Committing` geçişlerinden yalnız birini kabul eder: COMMIT
//! ile iptal arasındaki yarış böyle kapanır. `Committing`'den sonra gelen iptal COMMIT'e istek göndermez, yalnız
//! `late_cancel` bayrağını kurar ("İptal geç kaldı; veri kaydedildi.").
//!
//! **Ön iptal:** kayıtlı olmayan kimliğe gelen iptal (ön yüz `csv_cancel`'ı başlatma komutu `register`'a varmadan
//! gönderdiyse) bir "ön iptal" kaydı bırakır. `register` onu tüketir ve iş baştan `Cancelled` başlar; yürütücü dosya,
//! bağlantı, TRUNCATE ya da COPY'den önce `cancelled` döner. Kayıtlar en çok `PRE_CANCEL_MAX` tanedir (en eski
//! atılır) ve `PRE_CANCEL_TTL` sonra geçersizdir; `cancel_all` hepsini siler. Kayıt ve ön iptal tek kilit altındadır:
//! iptal ile kayıt arasındaki yarışta iptal kaybolmaz.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use pgt_core::connection::CancelHandle;
use tokio::sync::Notify;
use uuid::Uuid;

use crate::error::CsvError;

const RUNNING: u8 = 0;
const CANCELLED: u8 = 1;
const COMMITTING: u8 = 2;

/// Saklanan en çok ön iptal kaydı; dolunca en eskisi atılır.
pub(crate) const PRE_CANCEL_MAX: usize = 64;
/// Ön iptal kaydının ömrü.
pub(crate) const PRE_CANCEL_TTL: Duration = Duration::from_secs(60);

/// Bir işin iptal durumu. Yürütücü (`import.rs`/`export.rs`) ve `JobTable` paylaşır.
#[derive(Default)]
pub(crate) struct JobCtl {
    /// `RUNNING` / `CANCELLED` / `COMMITTING`.
    state: AtomicU8,
    late_cancel: AtomicBool,
    /// Özel bağlantının iptal tutamacı; bağlantı açılınca kurulur.
    cancel: Mutex<Option<CancelHandle>>,
    notify: Notify,
    /// Test kancası: iptal gönderim girişimi sayısı (tutamaç yoksa istek gitmez ama girişim sayılır).
    #[cfg(test)]
    cancel_sends: std::sync::atomic::AtomicUsize,
}

impl JobCtl {
    fn handle(&self) -> MutexGuard<'_, Option<CancelHandle>> {
        self.cancel.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sunucuya iptal isteğini arka planda gönderir (beklemez; çalışma zamanı yoksa yalnız bayrak kalır).
    fn send_cancel(&self, handle: Option<CancelHandle>) {
        #[cfg(test)]
        self.cancel_sends.fetch_add(1, Ordering::SeqCst);
        if let (Some(h), Ok(rt)) = (handle, tokio::runtime::Handle::try_current()) {
            rt.spawn(async move {
                // Başarısızlık önemsiz: iş zaten iptal yoluna girer ve bağlantı düşürülür.
                let _ = h.cancel().await;
            });
        }
    }

    /// İptal ister. `Running` ise `Cancelled` olur, varsa sunucuya iptal gönderilir ve bekleyenler uyanır;
    /// `Committing` ise yalnız `late_cancel` kurulur (COMMIT'e iptal gönderilmez).
    pub fn cancel(&self) {
        match self.state.compare_exchange(RUNNING, CANCELLED, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => {
                // Tutamaç kilit altında alınır: `set_cancel_handle` ile birlikte tam bir gönderim garanti edilir.
                let handle = self.handle().take();
                self.send_cancel(handle);
                self.notify.notify_waiters();
            }
            Err(COMMITTING) => self.late_cancel.store(true, Ordering::SeqCst),
            Err(_) => {}
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.load(Ordering::SeqCst) == CANCELLED
    }

    /// COMMIT'ten hemen önce: `Running → Committing`. `false` ise iş iptal edilmiştir (iptal yoluna gidilir).
    pub fn begin_commit(&self) -> bool {
        self.state.compare_exchange(RUNNING, COMMITTING, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }

    /// İptal COMMIT başladıktan sonra mı geldi?
    pub fn late_cancel(&self) -> bool {
        self.late_cancel.load(Ordering::SeqCst)
    }

    /// Bağlantının iptal tutamacını kurar. İş zaten iptal edildiyse istek hemen gönderilir (saklanmaz).
    pub fn set_cancel_handle(&self, h: CancelHandle) {
        let mut slot = self.handle();
        if self.is_cancelled() {
            drop(slot);
            self.send_cancel(Some(h));
        } else {
            *slot = Some(h);
        }
    }

    /// İptal edilene kadar bekler (iptal edilmişse hemen döner; `Committing`'de hiç dönmez).
    pub async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            let mut notified = std::pin::pin!(notified);
            // `enable` durum denetiminden önce: arada gelen `notify_waiters` kaçmaz.
            notified.as_mut().enable();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }

    #[cfg(test)]
    fn cancel_sends(&self) -> usize {
        self.cancel_sends.load(Ordering::SeqCst)
    }
}

/// Kayıtlı işler ve ön iptaller (tek kilit).
#[derive(Default)]
struct Jobs {
    running: HashMap<Uuid, Arc<JobCtl>>,
    /// Kayıttan önce iptal edilen kimlikler, eskiden yeniye (iptal anıyla).
    pre: VecDeque<(Uuid, Instant)>,
}

impl Jobs {
    /// Ömrü dolan ön iptalleri siler.
    fn prune(&mut self, now: Instant) {
        self.pre.retain(|(_, at)| now.saturating_duration_since(*at) < PRE_CANCEL_TTL);
    }
}

type Shared = Mutex<Jobs>;

fn lock(jobs: &Shared) -> MutexGuard<'_, Jobs> {
    jobs.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Çalışan işler (kimlik → durum) ve ön iptaller.
#[derive(Default)]
pub(crate) struct JobTable {
    jobs: Arc<Shared>,
}

impl JobTable {
    /// İşi kaydeder; yinelenen kimlik `DuplicateJob`. `JobGuard` düşünce kayıt silinir. Kimliğin geçerli ön iptali
    /// varsa tüketilir ve iş `Cancelled` başlar.
    pub fn register(&self, job_id: Uuid) -> Result<(Arc<JobCtl>, JobGuard), CsvError> {
        self.register_at(job_id, Instant::now())
    }

    fn register_at(&self, job_id: Uuid, now: Instant) -> Result<(Arc<JobCtl>, JobGuard), CsvError> {
        let mut jobs = lock(&self.jobs);
        if jobs.running.contains_key(&job_id) {
            return Err(CsvError::DuplicateJob);
        }
        jobs.prune(now);
        let ctl = Arc::new(JobCtl::default());
        if let Some(i) = jobs.pre.iter().position(|(id, _)| *id == job_id) {
            jobs.pre.remove(i);
            // Henüz tutamaç ve bekleyen yoktur: yalnız durum kurulur.
            ctl.state.store(CANCELLED, Ordering::SeqCst);
        }
        jobs.running.insert(job_id, Arc::clone(&ctl));
        Ok((ctl, JobGuard { jobs: Arc::clone(&self.jobs), job_id }))
    }

    /// İşi iptal eder; çalışan iş bulunduysa `true`. Bilinmeyen kimlik için ön iptal kaydı bırakılır (dönüş `false`).
    pub fn cancel(&self, job_id: Uuid) -> bool {
        self.cancel_at(job_id, Instant::now())
    }

    fn cancel_at(&self, job_id: Uuid, now: Instant) -> bool {
        let ctl = {
            let mut jobs = lock(&self.jobs);
            match jobs.running.get(&job_id).cloned() {
                Some(c) => Some(c),
                None => {
                    jobs.prune(now);
                    if !jobs.pre.iter().any(|(id, _)| *id == job_id) {
                        if jobs.pre.len() >= PRE_CANCEL_MAX {
                            jobs.pre.pop_front();
                        }
                        jobs.pre.push_back((job_id, now));
                    }
                    None
                }
            }
        };
        match ctl {
            Some(c) => {
                c.cancel();
                true
            }
            None => false,
        }
    }

    /// Tüm işleri iptal eder ve ön iptalleri siler; kayıtlı iş sayısını döner. Kayıtlar işler bitince (guard
    /// düşünce) silinir.
    pub fn cancel_all(&self) -> usize {
        let ctls: Vec<Arc<JobCtl>> = {
            let mut jobs = lock(&self.jobs);
            jobs.pre.clear();
            jobs.running.values().cloned().collect()
        };
        for c in &ctls {
            c.cancel();
        }
        ctls.len()
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        lock(&self.jobs).running.len()
    }

    #[cfg(test)]
    fn pre_len(&self) -> usize {
        lock(&self.jobs).pre.len()
    }
}

/// Düşünce işi kayıttan siler.
pub(crate) struct JobGuard {
    jobs: Arc<Shared>,
    job_id: Uuid,
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        lock(&self.jobs).running.remove(&self.job_id);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn cancel_then_commit_is_refused() {
        let ctl = JobCtl::default();
        assert!(!ctl.is_cancelled());
        ctl.cancel();
        assert!(ctl.is_cancelled());
        assert!(!ctl.begin_commit());
        assert!(!ctl.late_cancel());
        assert_eq!(ctl.cancel_sends(), 1);
        // İkinci iptal etkisizdir: yeni gönderim yok.
        ctl.cancel();
        assert!(ctl.is_cancelled() && !ctl.late_cancel());
        assert_eq!(ctl.cancel_sends(), 1);
    }

    #[test]
    fn cancel_after_commit_is_late_and_sends_nothing() {
        let ctl = JobCtl::default();
        assert!(ctl.begin_commit());
        ctl.cancel();
        assert!(ctl.late_cancel());
        assert!(!ctl.is_cancelled());
        assert_eq!(ctl.cancel_sends(), 0, "COMMIT'e iptal gönderilmez");
        assert!(!ctl.begin_commit());
    }

    #[test]
    fn duplicate_register_and_guard_drop() {
        let table = JobTable::default();
        let id = Uuid::new_v4();
        let (_ctl, guard) = table.register(id).unwrap();
        assert!(matches!(table.register(id), Err(CsvError::DuplicateJob)));
        assert_eq!(table.len(), 1);
        drop(guard);
        assert_eq!(table.len(), 0);
        assert!(!table.cancel(id));
        assert!(table.register(id).is_ok());
    }

    #[test]
    fn cancel_and_cancel_all_counts() {
        let table = JobTable::default();
        let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let (ca, _ga) = table.register(a).unwrap();
        let (cb, _gb) = table.register(b).unwrap();
        let (cc, gc) = table.register(c).unwrap();
        assert!(table.cancel(a));
        assert!(ca.is_cancelled() && !cb.is_cancelled());
        assert!(!table.cancel(Uuid::new_v4()));
        drop(gc);
        assert_eq!(table.cancel_all(), 2);
        assert!(cb.is_cancelled());
        // Kaydı silinmiş iş etkilenmez.
        assert!(!cc.is_cancelled());
        assert_eq!(JobTable::default().cancel_all(), 0);
    }

    #[test]
    fn pre_cancel_then_register_starts_cancelled() {
        let table = JobTable::default();
        let id = Uuid::new_v4();
        // Dönüş anlamı değişmez: çalışan iş yok.
        assert!(!table.cancel(id));
        // Aynı kimliğe ikinci iptal kayıt eklemez.
        assert!(!table.cancel(id));
        assert_eq!(table.pre_len(), 1);
        let (ctl, guard) = table.register(id).unwrap();
        assert!(ctl.is_cancelled());
        assert!(!ctl.begin_commit());
        assert_eq!(ctl.cancel_sends(), 0);
        assert_eq!(table.pre_len(), 0);
        // Kayıt tüketildi: aynı kimliğin sonraki işi temiz başlar.
        drop(guard);
        let (ctl, _guard) = table.register(id).unwrap();
        assert!(!ctl.is_cancelled());
        // Başka kimliğin ön iptali bu işi etkilemez.
        let other = Uuid::new_v4();
        assert!(!table.cancel(other));
        let (ctl, _g) = table.register(Uuid::new_v4()).unwrap();
        assert!(!ctl.is_cancelled());
    }

    #[test]
    fn pre_cancel_is_bounded_oldest_first() {
        let table = JobTable::default();
        let ids: Vec<Uuid> = (0..=PRE_CANCEL_MAX).map(|_| Uuid::new_v4()).collect();
        for id in &ids {
            assert!(!table.cancel(*id));
        }
        assert_eq!(table.pre_len(), PRE_CANCEL_MAX);
        // En eski atıldı; ikinci ve son hâlâ geçerli.
        let (first, _g1) = table.register(ids[0]).unwrap();
        assert!(!first.is_cancelled());
        let (second, _g2) = table.register(ids[1]).unwrap();
        assert!(second.is_cancelled());
        let (last, _g3) = table.register(ids[PRE_CANCEL_MAX]).unwrap();
        assert!(last.is_cancelled());
        assert_eq!(table.pre_len(), PRE_CANCEL_MAX - 2);
    }

    #[test]
    fn pre_cancel_expires_after_ttl() {
        let table = JobTable::default();
        let t0 = Instant::now();
        let (fresh, stale) = (Uuid::new_v4(), Uuid::new_v4());
        assert!(!table.cancel_at(fresh, t0));
        assert!(!table.cancel_at(stale, t0));
        let (ctl, _g) = table.register_at(fresh, t0 + PRE_CANCEL_TTL - Duration::from_millis(1)).unwrap();
        assert!(ctl.is_cancelled());
        let (ctl, _g) = table.register_at(stale, t0 + PRE_CANCEL_TTL).unwrap();
        assert!(!ctl.is_cancelled());
        assert_eq!(table.pre_len(), 0);
    }

    #[test]
    fn cancel_all_clears_pre_cancels() {
        let table = JobTable::default();
        let id = Uuid::new_v4();
        assert!(!table.cancel(id));
        assert_eq!(table.cancel_all(), 0);
        assert_eq!(table.pre_len(), 0);
        let (ctl, _g) = table.register(id).unwrap();
        assert!(!ctl.is_cancelled());
    }

    #[tokio::test]
    async fn cancelled_returns_after_cancel() {
        let table = JobTable::default();
        let id = Uuid::new_v4();
        let (ctl, _guard) = table.register(id).unwrap();
        let waiter = tokio::spawn({
            let ctl = Arc::clone(&ctl);
            async move { ctl.cancelled().await }
        });
        tokio::task::yield_now().await;
        assert!(!waiter.is_finished());
        assert!(table.cancel(id));
        tokio::time::timeout(Duration::from_secs(5), waiter).await.unwrap().unwrap();
        // İptal kalıcıdır: sonradan bekleyen de hemen döner.
        tokio::time::timeout(Duration::from_secs(1), ctl.cancelled()).await.unwrap();
    }

    #[tokio::test]
    async fn cancelled_does_not_return_while_committing() {
        let ctl = JobCtl::default();
        assert!(ctl.begin_commit());
        ctl.cancel();
        assert!(tokio::time::timeout(Duration::from_millis(50), ctl.cancelled()).await.is_err());
    }
}
