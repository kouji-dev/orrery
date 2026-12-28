//! Configuration from Orrery Cloud, written into the user layer (platform
//! decision 0007, harness decisions 0003 and 0045).
//!
//! A node fetches `GET /node/config`: a `config.toml` (the account's user
//! layer, then this machine's layer, secrets decrypted). It is merged into
//! the node's own user layer, `~/.orrery/config.toml`, key by key, so the
//! file alone reproduces what the cloud configured (decision 0003: no hidden
//! state).
//!
//! # The rule (platform decision 0012)
//!
//! - The node records each key the cloud delivered with the hash of the
//!   value delivered (`cloud-keys.json`).
//! - A **local change** is a user-layer key whose value is not what the
//!   cloud delivered: *added* here (the cloud does not hold it), *changed*
//!   here, or *removed* here. At join nothing was delivered yet, so every
//!   key the cloud does not hold the same is one: the join's import and a
//!   later hand edit are the same thing.
//! - A local change is never overwritten by a fetch. It stays until the
//!   person answers in Cloud: "Sync to Cloud" (the node uploads it; the
//!   cloud then delivers it back) or "Use Cloud's" ([`Delivery::use_cloud`]:
//!   the node drops its value and takes the cloud's).
//! - A delivered key untouched here takes the cloud's new value; one the
//!   cloud no longer sends is removed.
//! - Every other line of the file is left as it was, comments included.
//! - The file is written owner-only (`0600`) where the system has modes; on
//!   Windows the user profile's ACL is the mode. It is the only place the
//!   delivered secrets land.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table, Value};

use orrery_platform::{Files, Os};

use crate::ConfigError;
use crate::journal::{leaves, to_json, value_hash};

/// What one merge did, by dotted key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    /// Keys the cloud set (new or changed).
    pub written: Vec<String>,
    /// Keys the cloud set before and no longer sends: taken out.
    pub removed: Vec<String>,
    /// Keys the cloud sends that this machine holds another value for: left
    /// alone (harness decision 0054's `overrides`).
    pub kept_local: Vec<String>,
    /// Every local change: a user-layer key whose value is not what the
    /// cloud delivered (platform decision 0012). Values masked for secrets.
    #[serde(default)]
    pub local: Vec<LocalChange>,
    /// Keys answered "Use Cloud's": this machine's value dropped, the
    /// cloud's taken.
    #[serde(default)]
    pub taken: Vec<String>,
    /// Limits the cloud sends that cannot be read, each with why: not
    /// written, and what was here stays.
    #[serde(default)]
    pub refused: Vec<String>,
}

/// How a local key differs from what the cloud delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Here, and the cloud does not hold it.
    Added,
    /// Here with another value than the cloud's.
    Changed,
    /// Delivered, then taken out here.
    Removed,
}

/// One local change, as the heartbeat reports it (platform plan 11, Wire).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalChange {
    /// The dotted key.
    pub key: String,
    /// How it differs.
    pub kind: Kind,
    /// The value here: itself for a plain key, `••••` and its last four
    /// characters for a secret, `None` when removed.
    pub shown: Option<String>,
    /// Whether the key is a secret (named like one, or delivered sealed).
    pub secret: bool,
    /// `"flow"` when a setup flow wrote it (the write journal), else `"hand"`.
    pub origin: String,
}

/// What the cloud sent on one fetch.
#[derive(Clone, Copy, Debug, Default)]
pub struct Delivery<'a> {
    /// Its `config.toml`.
    pub config: &'a str,
    /// The dotted keys it holds sealed, when it said (`None`: an older cloud
    /// that did not; the last list is kept).
    pub secrets: Option<&'a [String]>,
    /// The dotted keys answered "Use Cloud's".
    pub use_cloud: &'a [String],
}

/// One delivered key and the hash of the value delivered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivered {
    /// The key as its path segments (a segment may hold a dot).
    pub path: Vec<String>,
    /// [`crate::journal::value_hash`] of the value the cloud wrote.
    pub hash: String,
}

/// The record of what the cloud delivered (`cloud-keys.json`).
///
/// Version 1 held only `keys`; version 2 adds each key's value hash and the
/// sealed keys, and still writes `keys` so an older node reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// The record's shape: 1 (names only) when absent.
    #[serde(default)]
    pub version: u32,
    /// Each key as its path segments (a segment may hold a dot).
    #[serde(default)]
    pub keys: BTreeSet<Vec<String>>,
    /// Each delivered key with its value hash (version 2).
    #[serde(default)]
    pub delivered: Vec<Delivered>,
    /// The keys the cloud holds sealed.
    #[serde(default)]
    pub secrets: BTreeSet<Vec<String>>,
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

    /// Each delivered key's hash. A version-1 record (names only) is read
    /// as if each key's value in `doc` was the one delivered, which is what
    /// version 1 assumed; a recorded key absent from `doc` is forgotten
    /// (version 1 wrote it again).
    fn hashes(&self, doc: &Table) -> BTreeMap<Vec<String>, String> {
        if self.version >= 2 {
            return self
                .delivered
                .iter()
                .map(|d| (d.path.clone(), d.hash.clone()))
                .collect();
        }
        self.keys
            .iter()
            .filter_map(|p| {
                let v = get(doc, p)?.as_value()?;
                Some((p.clone(), value_hash(v)))
            })
            .collect()
    }
}

/// A key whose name says it is a secret.
#[must_use]
pub fn named_secret(path: &[String]) -> bool {
    path.last().is_some_and(|k| {
        let k = k.to_ascii_lowercase();
        ["apikey", "api_key", "token", "secret", "password"]
            .iter()
            .any(|s| k.contains(s))
    })
}

/// A secret as it may be shown: `••••` and its last four characters, or
/// `••••` alone when it is too short to keep any.
#[must_use]
pub fn mask(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() < 12 {
        return "••••".to_owned();
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("••••{tail}")
}

fn shown(value: &Value, secret: bool) -> String {
    let plain = match value {
        Value::String(s) => s.value().clone(),
        other => to_json(other).to_string(),
    };
    if secret { mask(&plain) } else { plain }
}

fn dotted(path: &[String]) -> String {
    path.join(".")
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

fn parse(file: &Path, text: &str) -> Result<DocumentMut, ConfigError> {
    text.parse()
        .map_err(|e: toml_edit::TomlError| ConfigError::Syntax {
            file: file.to_path_buf(),
            line: e.span().map_or(0, |s| crate::layer::line_at(text, s.start)),
            message: e.message().to_owned(),
        })
}

fn read_user(user_file: &Path) -> Result<String, ConfigError> {
    match std::fs::read_to_string(user_file) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(source) => Err(ConfigError::Io {
            file: user_file.to_path_buf(),
            source,
        }),
    }
}

/// Merge `fetched` (the cloud's `config.toml`) into the user layer at
/// `user_file`, keeping the record of delivered keys at `record` (module
/// docs). The same as [`apply_delivery`] with no answers and no word on
/// secrets.
///
/// # Errors
///
/// As [`apply_delivery`].
pub fn apply(user_file: &Path, record: &Path, fetched: &str) -> Result<Applied, ConfigError> {
    apply_delivery(
        user_file,
        record,
        &Delivery {
            config: fetched,
            ..Delivery::default()
        },
    )
}

/// Merge one delivery into the user layer at `user_file` (module docs),
/// keeping the record at `record`.
///
/// A local change (a key added, changed or removed here against what was
/// delivered) is never overwritten: it stays until answered. "Use Cloud's"
/// (`delivery.use_cloud`) drops this machine's value and takes the cloud's,
/// or drops the key when the cloud does not hold it.
///
/// # Errors
///
/// [`ConfigError::Syntax`] when either document is not TOML (the user's file
/// is then left untouched), [`ConfigError::Io`] when a file cannot be
/// written.
#[allow(clippy::too_many_lines)]
pub fn apply_delivery(
    user_file: &Path,
    record: &Path,
    delivery: &Delivery<'_>,
) -> Result<Applied, ConfigError> {
    let cloud = parse(Path::new("<Orrery Cloud /node/config>"), delivery.config)?;
    let text = read_user(user_file)?;
    let mut doc = parse(user_file, &text)?;
    let before = Record::read(record);
    let delivered = before.hashes(doc.as_table());
    let secrets: BTreeSet<Vec<String>> = match delivery.secrets {
        Some(keys) => keys
            .iter()
            .map(|k| k.split('.').map(str::to_owned).collect())
            .collect(),
        None => before.secrets.clone(),
    };
    let take: BTreeSet<&str> = delivery.use_cloud.iter().map(String::as_str).collect();
    let journal = crate::journal::read(user_file);

    let mut sent = Vec::new();
    leaves(cloud.as_table(), &mut Vec::new(), &mut sent);
    let mut here = Vec::new();
    leaves(doc.as_table(), &mut Vec::new(), &mut here);
    let here: BTreeMap<Vec<String>, Value> = here.into_iter().collect();

    let mut applied = Applied::default();
    let mut now: BTreeMap<Vec<String>, String> = BTreeMap::new();
    let mut local: Vec<(Vec<String>, Kind)> = Vec::new();
    // Written, it would stop every start here, and with it the fetch that brings
    // the correction. The rest is written: it can hold a new `deny`.
    let judged = |path: &Vec<String>| {
        let (_, value) = sent
            .iter()
            .find(|(p, _)| p == path)
            .ok_or_else(|| format!("`{}` is missing", dotted(path)))?;
        crate::validate::amount(path, &crate::merge::convert(value))
    };
    for (path, value) in &sent {
        let whole = || crate::validate::price_beside(path).try_for_each(|p| judged(&p));
        if let Err(why) =
            crate::validate::amount(path, &crate::merge::convert(value)).and_then(|()| whole())
        {
            applied.refused.push(why);
            if let Some(d) = delivered.get(path) {
                now.insert(path.clone(), d.clone());
            }
            continue;
        }
        let cloud_hash = value_hash(value);
        let mine = here.get(path).map(value_hash);
        let was = delivered.get(path);
        if take.contains(dotted(path).as_str()) {
            if mine.as_deref() != Some(cloud_hash.as_str()) {
                set(doc.as_table_mut(), path, value.clone());
                applied.written.push(dotted(path));
            }
            applied.taken.push(dotted(path));
            now.insert(path.clone(), cloud_hash);
            continue;
        }
        match (was, mine) {
            // The same here as there: delivered.
            (_, Some(m)) if m == cloud_hash => {
                now.insert(path.clone(), cloud_hash);
            }
            // Untouched here since it was delivered: the cloud's new value lands.
            (Some(d), Some(m)) if *d == m => {
                set(doc.as_table_mut(), path, value.clone());
                applied.written.push(dotted(path));
                now.insert(path.clone(), cloud_hash);
            }
            // Changed here: kept until answered.
            (Some(d), Some(_)) => {
                applied.kept_local.push(dotted(path));
                local.push((path.clone(), Kind::Changed));
                now.insert(path.clone(), d.clone());
            }
            // Delivered, then taken out here: stays out until answered.
            (Some(d), None) => {
                local.push((path.clone(), Kind::Removed));
                now.insert(path.clone(), d.clone());
            }
            // Typed here over a key the cloud holds: kept until answered.
            (None, Some(_)) => {
                applied.kept_local.push(dotted(path));
                local.push((path.clone(), Kind::Changed));
            }
            (None, None) => {
                set(doc.as_table_mut(), path, value.clone());
                applied.written.push(dotted(path));
                now.insert(path.clone(), cloud_hash);
            }
        }
    }
    let sent_paths: BTreeSet<&Vec<String>> = sent.iter().map(|(p, _)| p).collect();
    for (path, value) in &here {
        if sent_paths.contains(path) {
            continue;
        }
        let untouched = delivered.get(path) == Some(&value_hash(value));
        if untouched || take.contains(dotted(path).as_str()) {
            // The cloud wrote it and no longer sends it, or the person said
            // "Use Cloud's" for a key the cloud does not hold: out.
            if remove(doc.as_table_mut(), path) {
                if untouched {
                    applied.removed.push(dotted(path));
                } else {
                    applied.taken.push(dotted(path));
                }
            }
        } else {
            local.push((path.clone(), Kind::Added));
        }
    }

    for (path, kind) in &local {
        let value = here.get(path);
        let secret = named_secret(path) || secrets.contains(path);
        let hash = value.map(value_hash);
        let origin = journal.origin(path, hash.as_deref()).unwrap_or("hand");
        applied.local.push(LocalChange {
            key: dotted(path),
            kind: *kind,
            shown: value.map(|v| shown(v, secret)),
            secret,
            origin: origin.to_owned(),
        });
    }
    applied.local.sort_by(|a, b| a.key.cmp(&b.key));
    applied.kept_local.sort();
    // A journal entry matters only while its key is a local change.
    let pending: BTreeSet<&Vec<String>> = local.iter().map(|(p, _)| p).collect();
    crate::journal::retain(user_file, |e| pending.contains(&e.path));

    let rendered = doc.to_string();
    if rendered != text || !user_file.exists() {
        if let Some(dir) = user_file.parent() {
            std::fs::create_dir_all(dir).map_err(|source| ConfigError::Io {
                file: dir.to_path_buf(),
                source,
            })?;
        }
        write_private(user_file, &rendered)?;
    }
    write_record(record, now, secrets)?;
    Ok(applied)
}

fn write_record(
    record: &Path,
    now: BTreeMap<Vec<String>, String>,
    secrets: BTreeSet<Vec<String>>,
) -> Result<(), ConfigError> {
    let record_text = serde_json::to_string_pretty(&Record {
        version: 2,
        keys: now.keys().cloned().collect(),
        delivered: now
            .into_iter()
            .map(|(path, hash)| Delivered { path, hash })
            .collect(),
        secrets,
    })
    .unwrap_or_default();
    std::fs::write(record, record_text).map_err(|source| ConfigError::Io {
        file: record.to_path_buf(),
        source,
    })
}

/// One local change on its way to Cloud (platform decision 0022), as
/// `POST /node/config/push` takes it: `value` is `null` for a key removed
/// here. Kept in the push queue until Cloud says it applied it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Push {
    /// The dotted key.
    pub key: String,
    /// Its value here, as JSON; `null` when removed.
    pub value: serde_json::Value,
    /// `"hand"`, `"flow"` or `"join"`.
    pub origin: String,
    /// When this machine first saw it, Unix seconds.
    pub seen_at: i64,
}

/// Every local change against what the cloud last delivered, read from the
/// files alone (no fetch, so it works offline): a key added or changed
/// here, with its value, or removed here (`null`). Secrets are flagged and
/// masked in [`LocalChange::shown`]; the value itself is the real one.
///
/// # Errors
///
/// As reading the user layer.
pub fn pending(
    user_file: &Path,
    record: &Path,
) -> Result<Vec<(LocalChange, serde_json::Value)>, ConfigError> {
    let text = read_user(user_file)?;
    let doc = parse(user_file, &text)?;
    let before = Record::read(record);
    let delivered = before.hashes(doc.as_table());
    let journal = crate::journal::read(user_file);
    let mut here = Vec::new();
    leaves(doc.as_table(), &mut Vec::new(), &mut here);
    let here: BTreeMap<Vec<String>, Value> = here.into_iter().collect();
    let mut out = Vec::new();
    let mut change = |path: &Vec<String>, kind: Kind, value: Option<&Value>| {
        let secret = named_secret(path) || before.secrets.contains(path);
        let hash = value.map(value_hash);
        out.push((
            LocalChange {
                key: dotted(path),
                kind,
                shown: value.map(|v| shown(v, secret)),
                secret,
                origin: journal
                    .origin(path, hash.as_deref())
                    .unwrap_or("hand")
                    .to_owned(),
            },
            value.map_or(serde_json::Value::Null, to_json),
        ));
    };
    for (path, value) in &here {
        match delivered.get(path) {
            Some(d) if *d == value_hash(value) => {}
            Some(_) => change(path, Kind::Changed, Some(value)),
            None => change(path, Kind::Added, Some(value)),
        }
    }
    for path in delivered.keys() {
        if !here.contains_key(path) {
            change(path, Kind::Removed, None);
        }
    }
    out.sort_by(|a, b| a.0.key.cmp(&b.0.key));
    Ok(out)
}

/// The push queue at `queue_file` brought up to `current` (what is
/// [`pending`] now, as [`Push`]es), written back and returned. An entry
/// whose key and value are unchanged keeps the `seen_at` and `origin` it was
/// first queued with; a key no longer pending (put back by hand) leaves the
/// queue. Offline, the queue is what is sent on reconnect.
#[must_use]
pub fn queue(queue_file: &Path, current: Vec<Push>) -> Vec<Push> {
    let old: Vec<Push> = std::fs::read_to_string(queue_file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let now: Vec<Push> = current
        .into_iter()
        .map(|p| {
            old.iter()
                .find(|o| o.key == p.key && o.value == p.value)
                .cloned()
                .unwrap_or(p)
        })
        .collect();
    if now != old {
        let text = serde_json::to_string_pretty(&now).unwrap_or_default();
        // Unwritten, the next look queues it again: the files are the source.
        let _ = write_private(queue_file, &text);
    }
    now
}

/// Cloud applied `keys`: each now counts as delivered with its value here
/// (or as gone, when removed here), so it is no longer pending and a later
/// change in Cloud lands on it. They leave the queue at `queue_file`.
///
/// # Errors
///
/// As reading the user layer or writing the record.
pub fn pushed(
    user_file: &Path,
    record: &Path,
    queue_file: &Path,
    keys: &[String],
) -> Result<(), ConfigError> {
    let text = read_user(user_file)?;
    let doc = parse(user_file, &text)?;
    let before = Record::read(record);
    let mut now = before.hashes(doc.as_table());
    let mut here = Vec::new();
    leaves(doc.as_table(), &mut Vec::new(), &mut here);
    for key in keys {
        now.retain(|p, _| dotted(p) != *key);
        if let Some((path, value)) = here.iter().find(|(p, _)| dotted(p) == *key) {
            now.insert(path.clone(), value_hash(value));
        }
    }
    write_record(record, now, before.secrets)?;
    let left: Vec<Push> = std::fs::read_to_string(queue_file)
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<Push>>(&t).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !keys.contains(&p.key))
        .collect();
    write_private(
        queue_file,
        &serde_json::to_string_pretty(&left).unwrap_or_default(),
    )
}

/// The values of `keys` (dotted) in the user layer at `user_file`, as JSON
/// for `POST /node/config/upload`: `null` for a key not there (taken out).
///
/// # Errors
///
/// As reading the file.
pub fn values(
    user_file: &Path,
    keys: &[String],
) -> Result<serde_json::Map<String, serde_json::Value>, ConfigError> {
    let text = read_user(user_file)?;
    let doc = parse(user_file, &text)?;
    let mut all = Vec::new();
    leaves(doc.as_table(), &mut Vec::new(), &mut all);
    Ok(keys
        .iter()
        .map(|k| {
            let v = all
                .iter()
                .find(|(p, _)| dotted(p) == *k)
                .map_or(serde_json::Value::Null, |(_, v)| to_json(v));
            (k.clone(), v)
        })
        .collect())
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
    Os::restrict(&tmp).map_err(io)?;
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
        assert!(
            first
                .written
                .contains(&"providers.anthropic.apiKey".to_owned())
        );
        let cfg = crate::UserConfig::open(&user).unwrap();
        assert_eq!(
            cfg.setting("anthropic", "apiKey").as_deref(),
            Some("sk-cloud")
        );
        assert_eq!(
            cfg.setting("anthropic", "model").as_deref(),
            Some("typed-here")
        );
        let text = std::fs::read_to_string(&user).unwrap();
        assert!(
            text.contains("# mine") && text.contains("theme = \"dark\""),
            "{text}"
        );

        // The key leaves the cloud: it leaves the file. The hand key stays.
        let second = apply(&user, &record, "[providers]\ndefault = \"anthropic\"\n").unwrap();
        assert_eq!(second.removed, vec!["providers.anthropic.apiKey"]);
        let cfg = crate::UserConfig::open(&user).unwrap();
        assert_eq!(cfg.setting("anthropic", "apiKey"), None);
        assert_eq!(
            cfg.setting("anthropic", "model").as_deref(),
            Some("typed-here")
        );
    }

    #[test]
    fn a_broken_user_file_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        std::fs::write(&user, "[[[nope").unwrap();
        assert!(apply(&user, &dir.path().join("r.json"), CLOUD).is_err());
        assert_eq!(std::fs::read_to_string(&user).unwrap(), "[[[nope");
    }
    fn kinds(a: &Applied) -> Vec<(String, Kind)> {
        a.local.iter().map(|c| (c.key.clone(), c.kind)).collect()
    }

    #[test]
    fn a_limit_the_cloud_holds_wrong_is_left_out_and_the_rest_lands() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        let record = dir.path().join("cloud-keys.json");
        let sent = |limit: &str, more: &str| {
            format!("{CLOUD}\n[profile.p.budget]\nmaxUsd = {limit}\n{more}")
        };
        apply(&user, &record, &sent("2", "")).unwrap();
        let more = "[profile.p.prices.m]\ninputPerMillion = 1\noutputPerMillion = \"x\"\n\
                    [profile.p.permissions]\nwrite = false\n";
        let applied = apply(&user, &record, &sent("\"3\"", more)).unwrap();
        assert_eq!(applied.refused.len(), 3, "{applied:?}");
        assert!(
            applied.refused[0].contains("profile.p.budget.maxUsd"),
            "{applied:?}"
        );
        let text = std::fs::read_to_string(&user).unwrap();
        assert!(
            text.contains("maxUsd = 2"),
            "the last good one stays: {text}"
        );
        assert!(text.contains("write = false"), "{text}");
        assert!(!text.contains("PerMillion"), "no half price: {text}");
        let applied = apply(&user, &record, &sent("3", "")).unwrap();
        assert!(applied.refused.is_empty(), "{applied:?}");
        let text = std::fs::read_to_string(&user).unwrap();
        assert!(text.contains("maxUsd = 3"), "{text}");
    }

    #[test]
    fn delivered_values_are_hashed_and_a_local_change_waits_for_an_answer() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        let record = dir.path().join("cloud-keys.json");
        apply(&user, &record, CLOUD).unwrap();
        let r = Record::read(&record);
        assert_eq!(r.version, 2);
        assert_eq!(r.delivered.len(), 3, "{r:?}");
        assert_eq!(r.keys.len(), 3, "names kept for an older node");

        // Changed, removed and added here by hand.
        let text = std::fs::read_to_string(&user).unwrap();
        let text = text
            .replace("default = \"anthropic\"", "default = \"ollama\"")
            .replace("model = \"claude-x\"\n", "")
            + "\n[ui]\ntheme = \"dark\"\n";
        std::fs::write(&user, text).unwrap();

        // The cloud's next delivery changes a key the person changed too:
        // the person's value stays until answered.
        let next = CLOUD.replace("default = \"anthropic\"", "default = \"gemini\"");
        let a = apply(&user, &record, &next).unwrap();
        assert_eq!(
            kinds(&a),
            vec![
                ("providers.anthropic.model".into(), Kind::Removed),
                ("providers.default".into(), Kind::Changed),
                ("ui.theme".into(), Kind::Added),
            ]
        );
        assert_eq!(a.kept_local, vec!["providers.default"]);
        assert!(a.written.is_empty(), "{a:?}");
        let cfg = crate::UserConfig::open(&user).unwrap();
        assert_eq!(
            cfg.get_key("providers.default").as_deref(),
            Some("\"ollama\"")
        );
        assert_eq!(cfg.setting("anthropic", "model"), None, "not put back");
        let plain = a
            .local
            .iter()
            .find(|c| c.key == "providers.default")
            .unwrap();
        assert_eq!(plain.shown.as_deref(), Some("ollama"));
        assert_eq!((plain.secret, plain.origin.as_str()), (false, "hand"));
        let removed = a.local.iter().find(|c| c.kind == Kind::Removed).unwrap();
        assert_eq!(removed.shown, None);

        // Again: still the same changes, still not overwritten.
        let again = apply(&user, &record, &next).unwrap();
        assert_eq!(kinds(&again), kinds(&a));

        // "Use Cloud's" for each: the cloud's values, the added key gone.
        let take = vec![
            "providers.default".to_owned(),
            "providers.anthropic.model".to_owned(),
            "ui.theme".to_owned(),
        ];
        let taken = apply_delivery(
            &user,
            &record,
            &Delivery {
                config: &next,
                secrets: None,
                use_cloud: &take,
            },
        )
        .unwrap();
        assert!(taken.local.is_empty(), "{taken:?}");
        assert_eq!(taken.taken.len(), 3, "{taken:?}");
        let cfg = crate::UserConfig::open(&user).unwrap();
        assert_eq!(
            cfg.get_key("providers.default").as_deref(),
            Some("\"gemini\"")
        );
        assert_eq!(
            cfg.setting("anthropic", "model").as_deref(),
            Some("claude-x")
        );
        assert_eq!(cfg.get_key("ui.theme"), None);
    }

    #[test]
    fn an_untouched_delivered_key_takes_the_clouds_new_value() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        let record = dir.path().join("cloud-keys.json");
        apply(&user, &record, CLOUD).unwrap();
        let a = apply(&user, &record, &CLOUD.replace("claude-x", "claude-y")).unwrap();
        assert_eq!(a.written, vec!["providers.anthropic.model"]);
        assert!(a.local.is_empty());
    }

    #[test]
    fn at_join_every_key_the_cloud_does_not_hold_the_same_is_a_local_change() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        std::fs::write(
            &user,
            "[providers]\ndefault = \"anthropic\"\n\n[providers.anthropic]\napiKey = \"sk-mine-0123456789\"\n\n[providers.openai]\ntoken = \"abc\"\n",
        )
        .unwrap();
        let a = apply(&user, &dir.path().join("r.json"), CLOUD).unwrap();
        assert_eq!(
            kinds(&a),
            vec![
                ("providers.anthropic.apiKey".into(), Kind::Changed),
                ("providers.openai.token".into(), Kind::Added),
            ],
            "the same default is not one; the model the cloud has lands"
        );
        let key = &a.local[0];
        assert!(key.secret);
        assert_eq!(key.shown.as_deref(), Some("••••6789"), "never the secret");
        assert_eq!(
            a.local[1].shown.as_deref(),
            Some("••••"),
            "too short to show any"
        );
        let cfg = crate::UserConfig::open(&user).unwrap();
        assert_eq!(
            cfg.setting("anthropic", "model").as_deref(),
            Some("claude-x")
        );
        assert_eq!(
            cfg.setting("anthropic", "apiKey").as_deref(),
            Some("sk-mine-0123456789")
        );
    }

    #[test]
    fn a_key_the_cloud_holds_sealed_is_a_secret_whatever_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        std::fs::write(&user, "[mcp]\nheader = \"Bearer something-long\"\n").unwrap();
        let sealed = vec!["mcp.header".to_owned()];
        let a = apply_delivery(
            &user,
            &dir.path().join("r.json"),
            &Delivery {
                config: "[mcp]\nheader = \"Bearer other-value\"\n",
                secrets: Some(&sealed),
                use_cloud: &[],
            },
        )
        .unwrap();
        assert!(a.local[0].secret);
        assert_eq!(a.local[0].shown.as_deref(), Some("••••long"));
    }

    #[test]
    fn a_version_one_record_is_read_as_delivered_as_the_file_stands() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        let record = dir.path().join("cloud-keys.json");
        std::fs::write(&user, "[providers]\ndefault = \"anthropic\"\n").unwrap();
        std::fs::write(
            &record,
            r#"{"keys":[["providers","default"],["providers","gone"]]}"#,
        )
        .unwrap();
        // The cloud changed it since: under version 1 the cloud owned it,
        // so its value lands, as before.
        let a = apply(&user, &record, "[providers]\ndefault = \"gemini\"\n").unwrap();
        assert_eq!(a.written, vec!["providers.default"]);
        assert!(a.local.is_empty(), "{a:?}");
        let r = Record::read(&record);
        assert_eq!(r.version, 2);
        assert_eq!(r.delivered.len(), 1);
    }

    #[test]
    fn a_flows_write_is_reported_as_the_flows() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        let record = dir.path().join("cloud-keys.json");
        apply(&user, &record, CLOUD).unwrap();
        crate::journal::enable(&user).unwrap();
        let mut cfg = crate::UserConfig::open(&user).unwrap().tagged("flow");
        cfg.set_key("providers.default", "ollama").unwrap();
        cfg.save().unwrap();
        let a = apply(&user, &record, CLOUD).unwrap();
        assert_eq!(a.local[0].origin, "flow");
        // Then edited by hand: the person's.
        let text = std::fs::read_to_string(&user)
            .unwrap()
            .replace("ollama", "lmstudio");
        std::fs::write(&user, text).unwrap();
        let a = apply(&user, &record, CLOUD).unwrap();
        assert_eq!(a.local[0].origin, "hand");
    }

    /// Platform decision 0022: a hand change is pending offline, queued with
    /// the time it was first seen, and once Cloud applied it, it is
    /// delivered: no longer pending, and Cloud's next value lands on it.
    #[test]
    fn a_local_change_is_queued_until_pushed_then_counts_as_delivered() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        let record = dir.path().join("cloud-keys.json");
        let q = dir.path().join("config-push.json");
        apply(&user, &record, CLOUD).unwrap();
        assert!(pending(&user, &record).unwrap().is_empty());

        let text = std::fs::read_to_string(&user)
            .unwrap()
            .replace("default = \"anthropic\"", "default = \"ollama\"")
            .replace("model = \"claude-x\"\n", "");
        std::fs::write(&user, text).unwrap();
        let now = pending(&user, &record).unwrap();
        let keys: Vec<(&str, Kind, &serde_json::Value)> = now
            .iter()
            .map(|(c, v)| (c.key.as_str(), c.kind, v))
            .collect();
        assert_eq!(
            keys,
            vec![
                (
                    "providers.anthropic.model",
                    Kind::Removed,
                    &serde_json::Value::Null
                ),
                (
                    "providers.default",
                    Kind::Changed,
                    &serde_json::json!("ollama")
                ),
            ]
        );
        let as_push = |seen_at| {
            now.iter()
                .map(|(c, v)| Push {
                    key: c.key.clone(),
                    value: v.clone(),
                    origin: c.origin.clone(),
                    seen_at,
                })
                .collect::<Vec<_>>()
        };
        let first = queue(&q, as_push(10));
        assert_eq!(first.len(), 2);
        // Seen again later, unchanged: the first time is kept.
        let again = queue(&q, as_push(99));
        assert!(again.iter().all(|p| p.seen_at == 10), "{again:?}");
        // Changed again before it was sent: the new value, the new time.
        let mut edited = as_push(50);
        edited[1].value = serde_json::json!("lmstudio");
        let third = queue(&q, edited);
        assert_eq!((third[1].seen_at, third[0].seen_at), (50, 10));

        // Cloud applied the default only: it is delivered, the removal waits.
        pushed(&user, &record, &q, &["providers.default".to_owned()]).unwrap();
        let left = pending(&user, &record).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].0.key, "providers.anthropic.model");
        let queued: Vec<Push> =
            serde_json::from_str(&std::fs::read_to_string(&q).unwrap()).unwrap();
        assert_eq!(queued.len(), 1);
        pushed(
            &user,
            &record,
            &q,
            &["providers.anthropic.model".to_owned()],
        )
        .unwrap();
        assert!(pending(&user, &record).unwrap().is_empty());

        // Cloud's later change to the pushed key lands: last write wins.
        let cloud_now =
            "[providers]\ndefault = \"gemini\"\n\n[providers.anthropic]\napiKey = \"sk-cloud\"\n";
        let a = apply(&user, &record, cloud_now).unwrap();
        assert_eq!(a.written, vec!["providers.default"]);
        assert!(a.local.is_empty(), "{a:?}");
    }

    #[test]
    fn a_change_put_back_by_hand_leaves_the_queue() {
        let dir = tempfile::tempdir().unwrap();
        let q = dir.path().join("q.json");
        let p = |key: &str| Push {
            key: key.into(),
            value: serde_json::json!(1),
            origin: "hand".into(),
            seen_at: 1,
        };
        assert_eq!(queue(&q, vec![p("a.b"), p("a.c")]).len(), 2);
        assert_eq!(queue(&q, vec![p("a.c")]), vec![p("a.c")]);
    }

    #[test]
    fn upload_values_are_json_and_a_removed_key_is_null() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        std::fs::write(&user, "[providers]\ndefault = 'ollama'\nlimit = 3\n").unwrap();
        let v = values(
            &user,
            &[
                "providers.default".into(),
                "providers.limit".into(),
                "x.y".into(),
            ],
        )
        .unwrap();
        assert_eq!(
            serde_json::Value::Object(v),
            serde_json::json!({"providers.default": "ollama", "providers.limit": 3, "x.y": null})
        );
    }
}
