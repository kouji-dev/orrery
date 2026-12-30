//! The host asks the desktop shell something and waits for the answer: the message `name` with `{ id, …body }`, the
//! shell's answer handed back by `id` ([`ShellAsk::answered`]). The shell says it listens ([`ShellAsk::ready`]) once
//! its module is loaded; before that, nothing is sent. Used by `orrery.feedback`'s question and the session actions.
//!
//! Limits: at most `limit` asks wait at once, a reserved slot included; each waits `wait` (or the time
//! [`ShellAsk::send_for`] is given), then is forgotten, so a late answer is dropped; the sending thread blocks
//! meanwhile.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use parking_lot::Mutex;
use serde_json::{Value, json};

/// How long the shell, or the person at it, has to answer.
pub const ASK_WAIT: Duration = Duration::from_secs(20);

/// Why no answer came.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Unasked {
    /// No shell listens: nothing was sent.
    Deaf,
    /// `limit` asks wait already: nothing was sent.
    Full,
    /// Sent, and no answer within `wait`.
    Silent,
}

/// A place among the asks that wait, taken by [`ShellAsk::reserve`] and ended by [`ShellAsk::send`] or
/// [`ShellAsk::release`].
pub struct Slot {
    id: u64,
    rx: mpsc::Receiver<Value>,
}

pub struct ShellAsk {
    shell: orrery_app::log::Shell,
    name: &'static str,
    wait: Duration,
    limit: usize,
    ready: AtomicBool,
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, mpsc::SyncSender<Value>>>,
    #[cfg(test)]
    hurried: Option<Duration>,
}

impl ShellAsk {
    pub fn new(
        shell: orrery_app::log::Shell,
        name: &'static str,
        wait: Duration,
        limit: usize,
    ) -> Self {
        Self {
            shell,
            name,
            wait,
            limit,
            ready: AtomicBool::new(false),
            next: AtomicU64::new(0),
            waiting: Mutex::default(),
            #[cfg(test)]
            hurried: None,
        }
    }

    /// Stops waiting after `real`, while [`Self::wait`] still says the whole time.
    #[cfg(test)]
    pub fn hurried(mut self, real: Duration) -> Self {
        self.hurried = Some(real);
        self
    }

    /// The shell can answer now.
    pub fn ready(&self) {
        self.ready.store(true, Ordering::Release);
    }

    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    pub fn wait(&self) -> Duration {
        self.wait
    }

    /// The answer to the ask `id`. False when it no longer waits (answered, or its time passed).
    pub fn answered(&self, id: u64, answer: Value) -> bool {
        let tx = self.waiting.lock().remove(&id);
        tx.is_some_and(|tx| tx.send(answer).is_ok())
    }

    /// Takes a place among the waiting asks, before anything is spent on the ask.
    ///
    /// # Errors
    ///
    /// [`Unasked::Deaf`] or [`Unasked::Full`].
    pub fn reserve(&self) -> Result<Slot, Unasked> {
        if !self.is_ready() {
            return Err(Unasked::Deaf);
        }
        let mut w = self.waiting.lock();
        if w.len() >= self.limit {
            return Err(Unasked::Full);
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = mpsc::sync_channel(1);
        w.insert(id, tx);
        Ok(Slot { id, rx })
    }

    /// Gives back a place nothing was sent for.
    pub fn release(&self, slot: Slot) {
        self.waiting.lock().remove(&slot.id);
    }

    /// Sends `body` (an object) with the slot's `id` and waits for its answer.
    ///
    /// # Errors
    ///
    /// [`Unasked::Deaf`] or [`Unasked::Silent`].
    pub fn send(&self, slot: Slot, body: Value) -> Result<Value, Unasked> {
        self.send_for(slot, body, self.wait)
    }

    /// [`Self::send`], waiting `wait` in place of [`Self::wait`]: for an ask that holds a question to the person and
    /// the work after it.
    ///
    /// # Errors
    ///
    /// [`Unasked::Deaf`] or [`Unasked::Silent`].
    pub fn send_for(&self, slot: Slot, mut body: Value, wait: Duration) -> Result<Value, Unasked> {
        let Slot { id, rx } = slot;
        body["id"] = json!(id);
        if self.shell.send(self.name, body).is_err() {
            self.waiting.lock().remove(&id);
            return Err(Unasked::Deaf);
        }
        #[cfg(test)]
        let wait = self.hurried.unwrap_or(wait);
        rx.recv_timeout(wait).or_else(|_| {
            self.waiting.lock().remove(&id);
            // An answer that came between the time passing and the removal still counts.
            rx.try_recv().map_err(|_| Unasked::Silent)
        })
    }

    /// [`Self::reserve`], then [`Self::send`].
    ///
    /// # Errors
    ///
    /// [`Unasked`].
    pub fn ask(&self, body: Value) -> Result<Value, Unasked> {
        self.send(self.reserve()?, body)
    }
}
