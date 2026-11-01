//! `timer/set` and `timer/cancel` (decision 0078 §5). The supervisor keeps
//! the timers ([`TimerHost`]); a `hold` is the host's, on the run in flight,
//! for at most `limits.holdMs`.

use std::time::Duration;

use orrery_ext_api::facades::TimerFacade;
use orrery_ext_api::wire::TimerSetParams;

use super::HostFacades;

/// How long a hold outlives its timer's firing, so the input the extension
/// sends on `timer/fired` still joins the run.
const FIRE_GRACE_MS: u64 = 1_000;

/// The supervisor's timers: it fires `timer/fired` with the tag, starting a
/// parked extension.
#[async_trait::async_trait]
pub trait TimerHost: Send + Sync {
    /// Fire `tag` for `ext` after `after_ms`; the timer's id.
    async fn set(&self, ext: &str, after_ms: u64, tag: String) -> Result<u64, String>;
    /// Drop one of `ext`'s; whether it was still pending.
    async fn cancel(&self, ext: &str, timer: u64) -> Result<bool, String>;
}

#[async_trait::async_trait]
impl TimerFacade for HostFacades {
    async fn set(&self, ext: &str, params: TimerSetParams) -> Result<u64, String> {
        let host = self
            .ports
            .timers
            .read()
            .clone()
            .ok_or("this host keeps no timers: `Ports::set_timers` was not called")?;
        let timer = host.set(ext, params.after_ms, params.tag.clone()).await?;
        if params.hold
            && let Some(inbox) = self.ports.inbox()
        {
            let key = (ext.to_owned(), timer);
            let hold = inbox.hold(format!("ext:{ext} timer `{}`", params.tag));
            self.holds.lock().insert(key.clone(), hold);
            let ms = params
                .after_ms
                .saturating_add(FIRE_GRACE_MS)
                .min(self.deps.limits.hold_ms);
            let holds = std::sync::Arc::clone(&self.holds);
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                holds.lock().remove(&key);
            });
        }
        Ok(timer)
    }

    async fn cancel(&self, ext: &str, timer: u64) -> Result<bool, String> {
        self.holds.lock().remove(&(ext.to_owned(), timer));
        let host = self.ports.timers.read().clone();
        match host {
            Some(host) => host.cancel(ext, timer).await,
            None => Ok(false),
        }
    }
}
