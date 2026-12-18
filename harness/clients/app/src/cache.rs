//! Values made once and kept while what they were made from holds (audit 2026-12-17 A10, P5, P7): the installed
//! extensions ([`crate::host::Core::installed`]), a view folder's compiled modules ([`crate::bundles::view`]), the
//! person's `config.toml` ([`crate::host::settings`]).
//!
//! Each value is kept under a key with a stamp (a file's time and size, a folder's files, or nothing when the owner
//! forgets it by hand); a stamp that differs makes it again. A value is made with no lock held, so a slow one never
//! blocks another key's reader; two callers at once may both make it, and the last is kept.
//!
//! Limits: a change that leaves the stamp the same (a file rewritten within the clock's resolution with its size
//! unchanged) is not seen until the next one. Over `cap` keys every entry goes at once.

use parking_lot::Mutex;
use std::{collections::HashMap, hash::Hash, sync::Arc};

/// Values by key, each with the stamp it was made at.
pub struct Cache<K, S, T> {
    slots: Mutex<HashMap<K, (S, Arc<T>)>>,
    cap: usize,
}

impl<K: Eq + Hash + Clone, S: PartialEq, T> Cache<K, S, T> {
    /// At most `cap` keys (at least one).
    pub fn new(cap: usize) -> Self {
        Self {
            slots: Mutex::default(),
            cap: cap.max(1),
        }
    }

    /// The value kept for `key` at `stamp`; else `make()`, kept and answered.
    pub fn get(&self, key: &K, stamp: S, make: impl FnOnce() -> T) -> Arc<T> {
        if let Some((at, v)) = self.slots.lock().get(key)
            && *at == stamp
        {
            return Arc::clone(v);
        }
        self.put(key.clone(), stamp, make())
    }

    /// `value` kept for `key` at `stamp`, in place of what was.
    pub fn put(&self, key: K, stamp: S, value: T) -> Arc<T> {
        let value = Arc::new(value);
        let mut slots = self.slots.lock();
        // shortcut: over the cap every entry goes (no LRU); the caps are far above the keys a session makes.
        if slots.len() >= self.cap && !slots.contains_key(&key) {
            slots.clear();
        }
        slots.insert(key, (stamp, Arc::clone(&value)));
        value
    }

    /// The value for `key` is made again at its next [`Self::get`].
    pub fn forget(&self, key: &K) {
        self.slots.lock().remove(key);
    }
}

/// A file's stamp: its modification time and size, `None` when it cannot be read (missing).
pub fn file_stamp(path: &std::path::Path) -> Option<(std::time::SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

#[cfg(test)]
mod tests {
    use super::Cache;
    use std::cell::Cell;

    #[test]
    fn a_value_is_made_once_per_stamp_and_again_when_it_moves_or_is_forgotten() {
        let cache: Cache<&str, u32, String> = Cache::new(8);
        let made = Cell::new(0);
        let make = |s: &str| {
            made.set(made.get() + 1);
            s.to_owned()
        };
        assert_eq!(*cache.get(&"a", 1, || make("one")), "one");
        assert_eq!(
            *cache.get(&"a", 1, || make("again")),
            "one",
            "the same stamp: kept"
        );
        assert_eq!(made.get(), 1);
        assert_eq!(
            *cache.get(&"a", 2, || make("two")),
            "two",
            "a new stamp: made again"
        );
        cache.forget(&"a");
        assert_eq!(
            *cache.get(&"a", 2, || make("three")),
            "three",
            "forgotten: made again"
        );
        assert_eq!(made.get(), 3);
    }

    #[test]
    fn over_the_cap_the_old_keys_go() {
        let cache: Cache<u32, (), u32> = Cache::new(2);
        cache.put(1, (), 1);
        cache.put(2, (), 2);
        cache.put(3, (), 3);
        assert_eq!(cache.slots.lock().len(), 1, "bounded");
        assert_eq!(*cache.get(&3, (), || 0), 3);
    }
}
