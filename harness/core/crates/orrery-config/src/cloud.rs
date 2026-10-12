//! Configuration from Orrery Cloud, written into the user layer (platform
//! decision 0007, harness decisions 0003 and 0045).
//!
//! A node fetches `GET /node/config`: a `config.toml` (the account's user
//! layer, then this machine's layer, secrets decrypted). It is merged into
//! the node's own user layer, `~/.orrery/config.toml`, key by key, so the
//! file alone reproduces what the cloud configured (decision 0003: no hidden
//! state).
//!
//! # The rule
//!
//! - A key the cloud sends is written, unless the person typed that key here
//!   by hand: a key on the machine itself still works and is never
//!   overwritten (decision 0007 section 4). Which keys the cloud wrote is
//!   recorded beside the node (`cloud-keys.json`), so "typed here" means
//!   "present, and not written by the cloud".
//! - A key the cloud wrote before and no longer sends is removed.
//! - Every other line of the file is left as it was, comments included.
//! - The file is written owner-only (`0600`) where the system has modes; on
//!   Windows the user profile's ACL is the mode. It is the only place the
//!   delivered secrets land.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table, Value};

use crate::ConfigError;

/// What one merge did, by dotted key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    /// Keys the cloud set (new or changed).
    pub written: Vec<String>,
    /// Keys the cloud set before and no longer sends: taken out.
    pub removed: Vec<String>,
    /// Keys the cloud sends that were typed here by hand: left alone.
    pub kept_local: Vec<String>,
}

/// The record of which keys the cloud wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Each key as its path segments (a segment may hold a dot).
    pub keys: BTreeSet<Vec<String>>,
}

impl Record {
    /// Read the record, or an empty one.
    #[must_use]
    pub fn read(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
}

fn dotted(path: &[String]) -> String {
    path.join(".")
}

/// Every leaf of a document: a value that is not a table.
fn leaves(table: &Table, prefix: &mut Vec<String>, out: &mut Vec<(Vec<String>, Value)>) {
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

fn get<'a>(table: &'a Table, path: &[String]) -> Option<&'a Item> {
    let (last, parents) = path.split_last()?;
    let mut cursor = table;
    for seg in parents {
        cursor = cursor.get(seg)?.as_table()?;
    }
    cursor.get(last)
}

fn set(table: &mut Table, path: &[String], value: Value) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut cursor = table;
    for seg in parents {
        let entry = cursor.entry(seg).or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        });
        if !entry.is_table() {
            // A value where the cloud has a table: the cloud's shape wins
            // only for keys it owns, and this one was checked by the caller.
            let mut t = Table::new();
            t.set_implicit(true);
            *entry = Item::Table(t);
        }
        cursor = entry.as_table_mut().expect("a table");
    }
    cursor.insert(last, Item::Value(value.decorated(" ", "")));
}

fn remove(table: &mut Table, path: &[String]) -> bool {
    let Some((last, parents)) = path.split_last() else {
        return false;
    };
    let Some((first, rest)) = parents.split_first() else {
        return table.remove(last).is_some();
    };
    let Some(child) = table.get_mut(first).and_then(Item::as_table_mut) else {
        return false;
    };
    let mut sub = rest.to_vec();
    sub.push(last.clone());
    let removed = remove(child, &sub);
    if removed && child.is_empty() {
        table.remove(first);
    }
    removed
}

fn same(a: &Item, b: &Value) -> bool {
    a.as_value()
        .is_some_and(|a| a.to_string().trim() == b.to_string().trim())
}

/// Merge `fetched` (the cloud's `config.toml`) into the user layer at
/// `user_file`, keeping the record of cloud-written keys at `record` (module
/// docs).
///
/// # Errors
///
/// [`ConfigError::Syntax`] when either document is not TOML (the user's file
/// is then left untouched), [`ConfigError::Io`] when a file cannot be
/// written.
pub fn apply(user_file: &Path, record: &Path, fetched: &str) -> Result<Applied, ConfigError> {
    let syntax = |file: &Path, e: &toml_edit::TomlError, text: &str| ConfigError::Syntax {
        file: file.to_path_buf(),
        line: e
            .span()
            .map_or(0, |s| crate::layer::line_at(text, s.start)),
        message: e.message().to_owned(),
    };
    let cloud: DocumentMut = fetched
        .parse()
        .map_err(|e| syntax(Path::new("<Orrery Cloud /node/config>"), &e, fetched))?;
    let text = match std::fs::read_to_string(user_file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(ConfigError::Io {
                file: user_file.to_path_buf(),
                source,
            });
        }
    };
    let mut doc: DocumentMut = text.parse().map_err(|e| syntax(user_file, &e, &text))?;
    let before = Record::read(record);

    let mut sent = Vec::new();
    leaves(cloud.as_table(), &mut Vec::new(), &mut sent);
    let mut applied = Applied::default();
    let mut owned = BTreeSet::new();
    for (path, value) in &sent {
        let here = get(doc.as_table(), path);
        let ours = before.keys.contains(path);
        match here {
            Some(item) if !ours => {
                if !same(item, value) {
                    applied.kept_local.push(dotted(path));
                }
                continue;
            }
            Some(item) if same(item, value) => {}
            _ => {
                set(doc.as_table_mut(), path, value.clone());
                applied.written.push(dotted(path));
            }
        }
        owned.insert(path.clone());
    }
    let sent_paths: BTreeSet<&Vec<String>> = sent.iter().map(|(p, _)| p).collect();
    for path in &before.keys {
        if !sent_paths.contains(path) && remove(doc.as_table_mut(), path) {
            applied.removed.push(dotted(path));
        }
    }

    if let Some(dir) = user_file.parent() {
        std::fs::create_dir_all(dir).map_err(|source| ConfigError::Io {
            file: dir.to_path_buf(),
            source,
        })?;
    }
    write_private(user_file, &doc.to_string())?;
    let record_text = serde_json::to_string_pretty(&Record { keys: owned }).unwrap_or_default();
    std::fs::write(record, record_text).map_err(|source| ConfigError::Io {
        file: record.to_path_buf(),
        source,
    })?;
    Ok(applied)
}

/// Write a file the owner alone may read, replacing it whole.
///
/// # Errors
///
/// [`ConfigError::Io`].
pub fn write_private(path: &Path, text: &str) -> Result<(), ConfigError> {
    let io = |source| ConfigError::Io {
        file: path.to_path_buf(),
        source,
    };
    let tmp = std::path::PathBuf::from(format!("{}.tmp", path.display()));
    std::fs::write(&tmp, text).map_err(io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)).map_err(io)?;
    }
    std::fs::rename(&tmp, path).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOUD: &str = "[providers]\ndefault = \"anthropic\"\n\n[providers.anthropic]\napiKey = \"sk-cloud\"\nmodel = \"claude-x\"\n";

    #[test]
    fn cloud_keys_land_hand_keys_stay_dropped_keys_go() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        let record = dir.path().join("cloud-keys.json");
        std::fs::write(
            &user,
            "# mine\n[providers.anthropic]\nmodel = \"typed-here\"\n\n[ui]\ntheme = \"dark\"\n",
        )
        .unwrap();

        let first = apply(&user, &record, CLOUD).unwrap();
        assert_eq!(first.kept_local, vec!["providers.anthropic.model"]);
        assert!(first.written.contains(&"providers.anthropic.apiKey".to_owned()));
        let cfg = crate::UserConfig::open(&user).unwrap();
        assert_eq!(cfg.setting("anthropic", "apiKey").as_deref(), Some("sk-cloud"));
        assert_eq!(cfg.setting("anthropic", "model").as_deref(), Some("typed-here"));
        let text = std::fs::read_to_string(&user).unwrap();
        assert!(text.contains("# mine") && text.contains("theme = \"dark\""), "{text}");

        // The key leaves the cloud: it leaves the file. The hand key stays.
        let second = apply(&user, &record, "[providers]\ndefault = \"anthropic\"\n").unwrap();
        assert_eq!(second.removed, vec!["providers.anthropic.apiKey"]);
        let cfg = crate::UserConfig::open(&user).unwrap();
        assert_eq!(cfg.setting("anthropic", "apiKey"), None);
        assert_eq!(cfg.setting("anthropic", "model").as_deref(), Some("typed-here"));
    }

    #[test]
    fn a_broken_user_file_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        std::fs::write(&user, "[[[nope").unwrap();
        assert!(apply(&user, &dir.path().join("r.json"), CLOUD).is_err());
        assert_eq!(std::fs::read_to_string(&user).unwrap(), "[[[nope");
    }
}
