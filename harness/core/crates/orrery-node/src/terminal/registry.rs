//! The terminals the node holds: their ids, names and lifetime.
//!
//! Knows nothing of protocol frames or of what a terminal is inside: it holds
//! `T`s by id, oldest first, and checks names.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
// Name rules are shared with clients, so their limits live in the protocol crate.
use orrery_proto::terminal::{PLAIN_PREFIX, TERMINAL_NAME_MAX};

/// Terminals by id, oldest first.
pub struct Registry<T> {
    table: Mutex<IndexMap<String, Arc<T>>>,
    next: AtomicU64,
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Self {
            table: Mutex::new(IndexMap::new()),
            next: AtomicU64::new(0),
        }
    }
}

impl<T> Registry<T> {
    /// The next id: `t-01`, `t-02`, …
    pub fn next_id(&self) -> String {
        format!("t-{:02}", self.next.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Hold `term` as `id`.
    pub fn insert(&self, id: String, term: Arc<T>) {
        self.table.lock().expect("terminals").insert(id, term);
    }

    /// The terminal `id`, or what to do.
    ///
    /// # Errors
    ///
    /// No such terminal.
    pub fn get(&self, id: &str) -> Result<Arc<T>, String> {
        self.table
            .lock()
            .expect("terminals")
            .get(id)
            .cloned()
            .ok_or_else(|| format!("this node has no terminal `{id}`; `terminal.list` names them"))
    }

    /// Forget `id`.
    pub fn remove(&self, id: &str) {
        self.table.lock().expect("terminals").shift_remove(id);
    }

    /// Every terminal, oldest first.
    pub fn all(&self) -> Vec<Arc<T>> {
        self.table
            .lock()
            .expect("terminals")
            .values()
            .cloned()
            .collect()
    }

    /// How many.
    pub fn len(&self) -> usize {
        self.table.lock().expect("terminals").len()
    }
}

/// `wanted` as a terminal's new name, trimmed, or what is wrong with it. A
/// plain terminal's name keeps [`PLAIN_PREFIX`] and an agent's never gains it.
///
/// # Errors
///
/// What is wrong with the name and what to type instead.
pub fn renamed(old: &str, wanted: &str) -> Result<String, String> {
    let wanted = wanted.trim();
    let plain = old.starts_with(PLAIN_PREFIX);
    if plain != wanted.starts_with(PLAIN_PREFIX) {
        return Err(if plain {
            format!("a plain terminal's name starts `{PLAIN_PREFIX}`: send `{PLAIN_PREFIX}<name>`")
        } else {
            format!(
                "an agent's name cannot start `{PLAIN_PREFIX}` (that marks a plain terminal): pick another name"
            )
        });
    }
    let shown = wanted.strip_prefix(PLAIN_PREFIX).map_or(wanted, str::trim);
    if shown.is_empty() {
        return Err("terminal.rename: the name is empty; type one".to_owned());
    }
    if shown.chars().count() > TERMINAL_NAME_MAX {
        return Err(format!(
            "terminal.rename: the name is longer than {TERMINAL_NAME_MAX} characters; shorten it"
        ));
    }
    if shown.chars().any(char::is_control) {
        return Err(
            "terminal.rename: the name holds a control character (a line break, a tab); type it on one line"
                .to_owned(),
        );
    }
    Ok(if plain {
        format!("{PLAIN_PREFIX}{shown}")
    } else {
        shown.to_owned()
    })
}

/// Now, Unix milliseconds.
#[must_use]
pub fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_rise_and_a_missing_one_says_what_to_do() {
        let reg = Registry::<u8>::default();
        let (a, b) = (reg.next_id(), reg.next_id());
        assert_eq!((a.as_str(), b.as_str()), ("t-01", "t-02"));
        reg.insert(b.clone(), Arc::new(2));
        reg.insert(a.clone(), Arc::new(1));
        assert_eq!(
            reg.all().iter().map(|t| **t).collect::<Vec<_>>(),
            [2, 1],
            "in insertion order"
        );
        reg.remove(&b);
        assert_eq!(reg.len(), 1);
        assert!(reg.get(&b).unwrap_err().contains("terminal.list"));
    }

    #[test]
    fn names_keep_their_kind() {
        assert_eq!(renamed("claude", "  review  ").unwrap(), "review");
        assert!(renamed("claude", "terminal:x").is_err());
        assert_eq!(
            renamed("terminal:pwsh", "terminal: b ").unwrap(),
            "terminal:b"
        );
        assert!(renamed("terminal:pwsh", "agent").is_err());
        assert!(renamed("a", "two\nlines").unwrap_err().contains("one line"));
    }
}
