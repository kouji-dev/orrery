//! The write journal: which user-layer keys a write tagged with an origin
//! changed, and to what (harness decision 0055).
//!
//! A write through [`crate::UserConfig`] may carry a tag
//! ([`crate::UserConfig::tagged`]): the setup flows tag theirs `"flow"`. On
//! save, each key the write added, changed or removed is noted in
//! `config-writes.json` beside the file, with the tag and the value's hash.
//! A key whose value in the file still has that hash was last written by that
//! origin; a later hand edit changes the hash, so it reads as untagged again.
//!
//! The journal is kept **only when its file already exists**: whoever needs
//! to tell a flow's write from a hand edit creates it ([`enable`]). Nothing
//! creates it on its own, so a machine where nobody asked keeps exactly the
//! files it had. The core knows no reader: a consumer reads [`read`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{Item, Table, Value};

/// The journal's file name, beside the `config.toml` it describes.
pub const FILE: &str = "config-writes.json";

/// The tag the setup flows (`/providers`, `orrery providers add`, …) write
/// under.
pub const FLOW: &str = "flow";

/// One key's last tagged write.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The key as its path segments (a segment may hold a dot).
    pub path: Vec<String>,
    /// The write's tag (`"flow"`).
    pub by: String,
    /// The hash of the value it wrote ([`value_hash`]); `None` when it
    /// removed the key.
    pub hash: Option<String>,
}

/// Every key's last tagged write.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    /// By key.
    #[serde(default)]
    pub entries: Vec<Entry>,
}

impl Journal {
    /// The tag of the write that left `path` at `hash` (`None` for absent),
    /// if a tagged write did.
    #[must_use]
    pub fn origin(&self, path: &[String], hash: Option<&str>) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.path == path)
            .filter(|e| e.hash.as_deref() == hash)
            .map(|e| e.by.as_str())
    }
}

/// The journal's path for the `config.toml` at `config_file`.
#[must_use]
pub fn file_for(config_file: &Path) -> PathBuf {
    config_file
        .parent()
        .map_or_else(|| PathBuf::from(FILE), |d| d.join(FILE))
}

/// Start keeping the journal for `config_file` (idempotent).
///
/// # Errors
///
/// When the file cannot be created.
pub fn enable(config_file: &Path) -> std::io::Result<()> {
    let path = file_for(config_file);
    if path.exists() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, "{\"entries\":[]}")
}

/// The journal for `config_file`: empty when it is not kept or unreadable.
#[must_use]
pub fn read(config_file: &Path) -> Journal {
    std::fs::read_to_string(file_for(config_file))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Keep only the entries `keep` says yes to (a no-op when not kept).
pub fn retain(config_file: &Path, keep: impl Fn(&Entry) -> bool) {
    let path = file_for(config_file);
    if !path.exists() {
        return;
    }
    // The same lock `note` takes: a note in between would be lost.
    let held = crate::atomic::locked(&path, || {
        let Some(mut journal) = load_for_write(&path) else {
            return;
        };
        let before = journal.entries.len();
        journal.entries.retain(|e| keep(e));
        if journal.entries.len() != before {
            write(&path, &journal);
        }
    });
    if let Err(e) = held {
        warn_unwritten(&path, &e);
    }
}

/// The journal a write starts from. `None`: it could not be read, so it must
/// not be written over. One that does not parse is moved aside first, so a
/// write never destroys it.
fn load_for_write(path: &Path) -> Option<Journal> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Journal::default()),
        Err(e) => {
            warn_unwritten(path, &e);
            return None;
        }
    };
    match serde_json::from_str(&text) {
        Ok(journal) => Some(journal),
        Err(why) => {
            let kept = set_aside_name(path);
            match std::fs::rename(path, &kept) {
                Ok(()) => {
                    eprintln!(
                        "warning: {} could not be read ({why}); it is kept as {} and a new one is started. Fix it and put it back, or delete it.",
                        path.display(),
                        kept.display()
                    );
                    Some(Journal::default())
                }
                Err(e) => {
                    warn_unwritten(path, &e);
                    None
                }
            }
        }
    }
}

/// `config-writes.unreadable-<unix seconds>.json` beside the journal.
fn set_aside_name(path: &Path) -> PathBuf {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    path.with_file_name(format!("config-writes.unreadable-{secs}.json"))
}

fn warn_unwritten(path: &Path, e: &std::io::Error) {
    eprintln!(
        "warning: the config journal {} was not updated ({e}); check that its folder is writable.",
        path.display()
    );
}

fn write(path: &Path, journal: &Journal) {
    match serde_json::to_string_pretty(journal) {
        Ok(text) => {
            if let Err(e) = crate::atomic::write(path, text) {
                warn_unwritten(path, &e);
            }
        }
        Err(e) => warn_unwritten(path, &std::io::Error::other(e)),
    }
}

/// Note what a write tagged `by` changed between `before` and `after`, when
/// the journal is kept for `config_file`.
pub(crate) fn note(config_file: &Path, by: &str, before: &Table, after: &Table) {
    let path = file_for(config_file);
    if !path.exists() {
        return;
    }
    // Read, changed and written under one lock: two writers at once would
    // each drop the other's entry.
    if let Err(e) = crate::atomic::locked(&path, || note_locked(config_file, by, before, after)) {
        warn_unwritten(&path, &e);
    }
}

fn note_locked(config_file: &Path, by: &str, before: &Table, after: &Table) {
    let path = file_for(config_file);
    let (mut was, mut now) = (Vec::new(), Vec::new());
    leaves(before, &mut Vec::new(), &mut was);
    leaves(after, &mut Vec::new(), &mut now);
    let was: BTreeMap<Vec<String>, String> =
        was.into_iter().map(|(p, v)| (p, value_hash(&v))).collect();
    let now: BTreeMap<Vec<String>, String> =
        now.into_iter().map(|(p, v)| (p, value_hash(&v))).collect();
    let Some(mut journal) = load_for_write(&path) else {
        return;
    };
    let mut touched = |p: &Vec<String>, hash: Option<String>| {
        journal.entries.retain(|e| &e.path != p);
        journal.entries.push(Entry {
            path: p.clone(),
            by: by.to_owned(),
            hash,
        });
    };
    for (p, h) in &now {
        if was.get(p) != Some(h) {
            touched(p, Some(h.clone()));
        }
    }
    for p in was.keys() {
        if !now.contains_key(p) {
            touched(p, None);
        }
    }
    write(&path, &journal);
}

/// Every leaf of a document: a value that is not a table.
pub(crate) fn leaves(table: &Table, prefix: &mut Vec<String>, out: &mut Vec<(Vec<String>, Value)>) {
    for (key, item) in table {
        prefix.push(key.to_owned());
        match item {
            Item::Table(t) => leaves(t, prefix, out),
            Item::Value(Value::InlineTable(t)) => {
                let t = t.clone().into_table();
                leaves(&t, prefix, out);
            }
            Item::Value(v) => out.push((prefix.clone(), v.clone())),
            Item::ArrayOfTables(_) | Item::None => {}
        }
        prefix.pop();
    }
}

/// A TOML value as JSON: what it means, not how it is spelled (quotes,
/// spacing and comments do not matter). A date-time is its text.
#[must_use]
pub fn to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::String(s) => serde_json::Value::String(s.value().clone()),
        Value::Integer(i) => serde_json::Value::from(*i.value()),
        Value::Float(f) => serde_json::Number::from_f64(*f.value()).map_or_else(
            || serde_json::Value::String(f.value().to_string()),
            serde_json::Value::Number,
        ),
        Value::Boolean(b) => serde_json::Value::Bool(*b.value()),
        Value::Datetime(d) => serde_json::Value::String(d.value().to_string()),
        Value::Array(a) => serde_json::Value::Array(a.iter().map(to_json).collect()),
        Value::InlineTable(t) => {
            serde_json::Value::Object(t.iter().map(|(k, v)| (k.to_owned(), to_json(v))).collect())
        }
    }
}

/// A value's hash: FNV-1a 64 over its JSON meaning ([`to_json`]), hex. It
/// tells one value from another on this machine; it is never sent.
#[must_use]
pub fn value_hash(value: &Value) -> String {
    let text = to_json(value).to_string();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_does_not_change_the_hash_meaning_does() {
        let a: Value = "\"x\"".parse().unwrap();
        let b: Value = "'x'".parse().unwrap();
        let c: Value = "\"y\"".parse().unwrap();
        assert_eq!(value_hash(&a), value_hash(&b));
        assert_ne!(value_hash(&a), value_hash(&c));
        let t: Value = "{ a = 1, b = [true, 2.5] }".parse().unwrap();
        assert_eq!(to_json(&t), serde_json::json!({"a": 1, "b": [true, 2.5]}));
    }

    #[test]
    fn a_tagged_write_is_noted_only_when_the_journal_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.toml");
        std::fs::write(&file, "[ui]\ntheme = \"dark\"\n").unwrap();
        let mut cfg = crate::UserConfig::open(&file).unwrap().tagged("flow");
        cfg.set_key("providers.default", "\"ollama\"").unwrap();
        cfg.save().unwrap();
        assert!(!file_for(&file).exists(), "nobody asked: no journal");

        enable(&file).unwrap();
        let mut cfg = crate::UserConfig::open(&file).unwrap().tagged("flow");
        cfg.set_key("providers.default", "\"gemini\"").unwrap();
        cfg.unset_key("ui.theme").unwrap();
        cfg.save().unwrap();
        let j = read(&file);
        let gemini: Value = "\"gemini\"".parse().unwrap();
        let path = vec!["providers".to_owned(), "default".to_owned()];
        assert_eq!(j.origin(&path, Some(&value_hash(&gemini))), Some("flow"));
        let theme = vec!["ui".to_owned(), "theme".to_owned()];
        assert_eq!(j.origin(&theme, None), Some("flow"), "a removal is noted");
        let other: Value = "\"by-hand\"".parse().unwrap();
        assert_eq!(j.origin(&path, Some(&value_hash(&other))), None);

        // An untagged write notes nothing.
        let mut cfg = crate::UserConfig::open(&file).unwrap();
        cfg.set_key("ui.theme", "\"light\"").unwrap();
        cfg.save().unwrap();
        assert_eq!(read(&file).entries.len(), 2);
    }

    #[test]
    fn a_journal_that_does_not_parse_is_kept_aside_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.toml");
        std::fs::write(&file, "").unwrap();
        std::fs::write(file_for(&file), "{ not json").unwrap();
        let mut cfg = crate::UserConfig::open(&file).unwrap().tagged("flow");
        cfg.set_key("ui.theme", "\"dark\"").unwrap();
        cfg.save().unwrap();
        let aside: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("config-writes.unreadable-")
            })
            .collect();
        assert_eq!(aside.len(), 1, "the unreadable journal is kept");
        assert_eq!(
            std::fs::read_to_string(aside[0].path()).unwrap(),
            "{ not json"
        );
        assert_eq!(read(&file).entries.len(), 1, "a new journal is started");

        retain(&file, |_| false);
        assert!(read(&file).entries.is_empty());
    }
}
