//! Çalışan CSV işlerinin kaydı ve iş başına iptal durumu (Plan 33a Karar 15; pgt-backup `registry` emsali).
//!
//! Durum makinesi `Running → Cancelled` ya da `Running → Committing` geçişlerinden yalnız birini kabul eder: COMMIT
//! ile iptal arasındaki yarış böyle kapanır. `Committing`'den sonra gelen iptal COMMIT'e istek göndermez, yalnız
//! `late_cancel` bayrağını kurar ("İptal geç kaldı; veri kaydedildi.").

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use pgt_core::connection::CancelHandle;
use tokio::sync::Notify;
use uuid::Uuid;

use crate::error::CsvError;

const RUNNING: u8 = 0;
const CANCELLED: u8 = 1;
const COMMITTING: u8 = 2;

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

// Yürütücüler (Task 6–7) gelene dek bazı yöntemler yalnız testlerde kullanılır.
#[allow(dead_code)]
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

type Jobs = Mutex<HashMap<Uuid, Arc<JobCtl>>>;

fn lock(jobs: &Jobs) -> MutexGuard<'_, HashMap<Uuid, Arc<JobCtl>>> {
    jobs.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Çalışan işler (kimlik → durum).
#[derive(Default)]
pub(crate) struct JobTable {
    jobs: Arc<Jobs>,
}

impl JobTable {
    /// İşi kaydeder; yinelenen kimlik `DuplicateJob`. `JobGuard` düşünce kayıt silinir.
    #[allow(dead_code)] // Task 6–7 yürütücüleri kullanır.
    pub fn register(&self, job_id: Uuid) -> Result<(Arc<JobCtl>, JobGuard), CsvError> {
        let mut jobs = lock(&self.jobs);
        if jobs.contains_key(&job_id) {
            return Err(CsvError::DuplicateJob);
        }
        let ctl = Arc::new(JobCtl::default());
        jobs.insert(job_id, Arc::clone(&ctl));
        Ok((ctl, JobGuard { jobs: Arc::clone(&self.jobs), job_id }))
    }

    /// İşi iptal eder; iş bulunduysa `true` (bilinmeyen kimlik yok sayılır).
    pub fn cancel(&self, job_id: Uuid) -> bool {
        let ctl = lock(&self.jobs).get(&job_id).cloned();
        match ctl {
            Some(c) => {
                c.cancel();
                true
            }
            None => false,
        }
    }

    /// Tüm işleri iptal eder; kayıtlı iş sayısını döner. Kayıtlar işler bitince (guard düşünce) silinir.
    pub fn cancel_all(&self) -> usize {
        let ctls: Vec<Arc<JobCtl>> = lock(&self.jobs).values().cloned().collect();
        for c in &ctls {
            c.cancel();
        }
        ctls.len()
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        lock(&self.jobs).len()
    }
}

/// Düşünce işi kayıttan siler.
pub(crate) struct JobGuard {
    jobs: Arc<Jobs>,
    job_id: Uuid,
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        lock(&self.jobs).remove(&self.job_id);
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
