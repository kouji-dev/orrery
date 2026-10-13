//! Graceful drain: what a shutdown signal, or `POST /admin/drain`, starts.
//!
//! ```text
//! signal ─▶ draining: /readyz 503, new connections still taken   (CLOUD_DRAIN_GRACE_SECS)
//!        ─▶ listener closed: new connections refused, in-flight requests finish
//!        ─▶ exit 0 when the last one is done, exit 1 at CLOUD_DRAIN_TIMEOUT_SECS
//! ```
//!
//! The signals are SIGTERM (what `docker stop` sends) and Ctrl-C on Unix;
//! Ctrl-C, Ctrl-Break, console close and system shutdown on Windows. The
//! HTTP route is for drills and orchestrators that cannot send a signal:
//! loopback that no proxy forwarded, plus `Authorization: Bearer
//! <CLOUD_METRICS_TOKEN>` (docs/operations.md §6 "Graceful stop").

use tokio::sync::watch;

pub struct Drain {
    tx: watch::Sender<bool>,
}

impl Default for Drain {
    fn default() -> Self {
        Self {
            tx: watch::channel(false).0,
        }
    }
}

impl Drain {
    /// Start draining. True the first time, false when it already was.
    pub fn begin(&self) -> bool {
        !self.tx.send_replace(true)
    }

    pub fn is_draining(&self) -> bool {
        *self.tx.borrow()
    }

    /// Resolves once draining has begun (by a signal or by the route).
    pub async fn requested(&self) {
        let mut rx = self.tx.subscribe();
        let _ = rx.wait_for(|d| *d).await;
    }
}
