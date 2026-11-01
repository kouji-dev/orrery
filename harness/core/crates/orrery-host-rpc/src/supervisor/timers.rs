//! Timers the host holds for a process extension (decision 0078 §5).
//!
//! `timer/set` answers an id; when it fires the guest is sent `timer/fired
//! {timer, tag}`, started first if it is parked. Each timer lives in its
//! extension's [`Supervisor`]: dropping the supervisor drops its timers. A
//! timer set with `hold` holds the current run through [`RunHolds`], which
//! the harness provides, until it fires or is cancelled, for at most
//! `limits.holdMs`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::facades::TimerFacade;
use orrery_ext_api::wire::{TIMER_FIRED, TimerFiredParams, TimerSetParams};
use parking_lot::RwLock;

use super::Supervisor;

/// How the harness holds a run for a timer (decision 0008): the run stays
/// alive while the returned guard lives. `None`: there is no run to hold, and
/// the timer is set without one.
pub trait RunHolds: Send + Sync {
    /// Hold `ext`'s current run for timer `timer`.
    fn hold(&self, ext: &str, timer: u64) -> Option<Box<dyn Send>>;
}

impl<F> RunHolds for F
where
    F: Fn(&str, u64) -> Option<Box<dyn Send>> + Send + Sync,
{
    fn hold(&self, ext: &str, timer: u64) -> Option<Box<dyn Send>> {
        self(ext, timer)
    }
}

impl Supervisor {
    /// Fire `tag` as timer `id` after `after`; `hold` is released when it
    /// fires, is cancelled, or `hold_for` passes, whichever is first.
    pub fn set_timer(
        self: &Arc<Self>,
        id: u64,
        after: Duration,
        tag: String,
        hold: Option<Box<dyn Send>>,
        hold_for: Duration,
    ) {
        let me = Arc::downgrade(self);
        let ext = self.ext.clone();
        // Held while it is spawned, so one that fires at once finds itself listed.
        let mut timers = self.timers.lock();
        let task = tokio::spawn(async move {
            let mut hold = hold;
            let fire = tokio::time::sleep(after);
            let release = tokio::time::sleep(hold_for);
            tokio::pin!(fire, release);
            loop {
                tokio::select! {
                    () = &mut fire => break,
                    () = &mut release, if hold.is_some() => {
                        hold = None;
                        tracing::info!(
                            target: "orrery.host.supervisor",
                            ext = %ext,
                            timer = id,
                            "a timer's hold reached `limits.holdMs`; the run is released, the timer still fires"
                        );
                    }
                }
            }
            if let Some(sup) = me.upgrade() {
                sup.timers.lock().remove(&id);
                sup.wake(
                    TIMER_FIRED,
                    serde_json::json!(TimerFiredParams { timer: id, tag }),
                );
            }
            // Released once the guest has been told, so it can send input first.
            drop(hold);
        });
        timers.insert(id, task.abort_handle());
    }

    /// Drop timer `id`, and its hold; whether it was pending.
    pub fn cancel_timer(&self, id: u64) -> bool {
        self.timers.lock().remove(&id).map(|t| t.abort()).is_some()
    }

    /// How many of its timers are pending.
    #[must_use]
    pub fn timers_pending(&self) -> usize {
        self.timers.lock().len()
    }
}

/// The host's timers, for every process extension it runs: the registry's
/// [`TimerFacade`] (set it with `ExtRegistry::set_timers`), which `timer/set`
/// and `timer/cancel` reach. Share one across hosts with
/// `RpcHost::with_timers`.
pub struct HostTimers {
    sups: RwLock<HashMap<String, Weak<Supervisor>>>,
    next: AtomicU64,
    holds: RwLock<Option<Arc<dyn RunHolds>>>,
    hold_ms: AtomicU64,
}

impl std::fmt::Debug for HostTimers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostTimers")
            .field("exts", &self.sups.read().len())
            .finish_non_exhaustive()
    }
}

impl Default for HostTimers {
    fn default() -> Self {
        Self {
            sups: RwLock::new(HashMap::new()),
            next: AtomicU64::new(1),
            holds: RwLock::new(None),
            hold_ms: AtomicU64::new(crate::runtime::ExtLimits::default().hold_ms),
        }
    }
}

impl HostTimers {
    /// None set; holds nothing until [`set_holds`](Self::set_holds).
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::default()
    }

    /// How a `hold` timer holds the run.
    pub fn set_holds(&self, holds: Arc<dyn RunHolds>) {
        *self.holds.write() = Some(holds);
    }

    /// `limits.holdMs`.
    pub fn set_hold_ms(&self, ms: u64) {
        self.hold_ms.store(ms, Ordering::SeqCst);
    }

    /// `ext`'s timers live in `sup` from now on.
    pub fn attach(&self, ext: &str, sup: &Arc<Supervisor>) {
        self.sups
            .write()
            .insert(ext.to_owned(), Arc::downgrade(sup));
    }

    /// `ext` is gone: its timers with it.
    pub fn detach(&self, ext: &str) {
        let gone = self.sups.write().remove(ext).and_then(|w| w.upgrade());
        if let Some(sup) = gone {
            for (_, t) in sup.timers.lock().drain() {
                t.abort();
            }
        }
    }

    fn sup(&self, ext: &str) -> Result<Arc<Supervisor>, String> {
        self.sups
            .read()
            .get(ext)
            .and_then(Weak::upgrade)
            .ok_or_else(|| {
                format!("`{ext}` is not a process extension this host runs, so it has no timers")
            })
    }
}

#[async_trait]
impl TimerFacade for HostTimers {
    async fn set(&self, ext: &str, params: TimerSetParams) -> Result<u64, String> {
        let sup = self.sup(ext)?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let holds = self.holds.read().clone();
        let hold = if params.hold {
            match holds.and_then(|h| h.hold(ext, id)) {
                Some(guard) => Some(guard),
                None => {
                    tracing::debug!(target: "orrery.host.supervisor", ext, timer = id, "no run to hold; the timer is set without a hold");
                    None
                }
            }
        } else {
            None
        };
        let hold_for = Duration::from_millis(self.hold_ms.load(Ordering::SeqCst));
        sup.set_timer(
            id,
            Duration::from_millis(params.after_ms),
            params.tag,
            hold,
            hold_for,
        );
        Ok(id)
    }

    async fn cancel(&self, ext: &str, timer: u64) -> Result<bool, String> {
        Ok(self.sup(ext)?.cancel_timer(timer))
    }
}
