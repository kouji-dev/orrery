//! Who can answer a consent prompt (decision 0041 §2-3).
//!
//! A client answers only if it draws the `consent` element **and** holds the
//! `consent` grant. Each attached client registers what it can do; the prompter
//! asks the board whether anybody attached is able, and denies at once, naming
//! why, when somebody is attached and nobody is.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;

/// The attached clients and whether each may answer consent.
#[derive(Debug, Default)]
pub struct Answerers {
    entries: Mutex<Vec<(u64, Result<(), String>)>>,
    next: AtomicU64,
}

/// Keeps one client on the board; dropping it takes the client off.
#[derive(Debug)]
#[must_use = "the client leaves the board when this is dropped"]
pub struct AnswererGuard {
    board: Arc<Answerers>,
    id: u64,
}

impl Drop for AnswererGuard {
    fn drop(&mut self) {
        self.board.entries.lock().retain(|(id, _)| *id != self.id);
    }
}

impl Answerers {
    /// An empty board.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Put a client on the board with what it can do: `Ok` when it may
    /// answer, else the sentence saying why not
    /// (`orrery_ext_api::elements::consent_verdict`).
    pub fn register(self: &Arc<Self>, ability: Result<(), String>) -> AnswererGuard {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.entries.lock().push((id, ability));
        AnswererGuard {
            board: Arc::clone(self),
            id,
        }
    }

    /// How many clients are on the board.
    #[must_use]
    pub fn attached(&self) -> usize {
        self.entries.lock().len()
    }

    /// `Some(why)` when clients are attached and none can answer; `None` when
    /// one can, or when nobody is attached (that is the caller's own case).
    #[must_use]
    pub fn verdict(&self) -> Option<String> {
        let entries = self.entries.lock();
        if entries.is_empty() || entries.iter().any(|(_, a)| a.is_ok()) {
            return None;
        }
        let whys: Vec<&str> = entries
            .iter()
            .filter_map(|(_, a)| a.as_ref().err().map(String::as_str))
            .collect();
        Some(format!(
            "no attached client can answer consent ({})",
            whys.join("; ")
        ))
    }
}
