//! What an extension offers, known before it runs (decision 0066 §8).
//!
//! A guest's `ext/load` answer is kept at `<dir>/<ext id>-<hash>.json`, the
//! hash being blake3 over the command that starts it, the configuration it is
//! loaded with, and every file under its package. A load that finds its entry registers from it and leaves
//! the process unstarted; a changed executable has another hash, so it is
//! captured again. The directory is the user's (`~/.orrery/cache/offers`),
//! never the package's, so a read-only or linked package caches the same way.

use std::path::{Path, PathBuf};

use orrery_proto::ExtId;
use serde_json::Value;
use tokio::process::Command;

use crate::protocol;

/// The hash a cache entry is keyed by: the program and its arguments, the
/// `config` and `declared` flag the guest is loaded with, every regular file
/// under `root` by path (sorted; `node_modules`, `.git` and the `cache`
/// directory left out), and each file the command names outside `root`.
#[must_use]
pub fn fingerprint(
    command: &Command,
    root: &Path,
    cache: &Path,
    config: &Value,
    declared: bool,
) -> String {
    let command = command.as_std();
    let cwd = command.get_current_dir().map(Path::to_path_buf);
    let mut hasher = blake3::Hasher::new();
    let words = std::iter::once(command.get_program()).chain(command.get_args());
    for word in words {
        hasher.update(word.as_encoded_bytes());
        hasher.update(&[0]);
        // Inside `root` the tree below already hashes it, so it is read once.
        if let Some(file) =
            file_named(cwd.as_deref(), Path::new(word)).filter(|f| !f.starts_with(root))
        {
            hash_file(&mut hasher, &file);
        }
        hasher.update(&[0]);
    }
    let load = serde_json::json!({ "config": config, "declared": declared });
    hasher.update(canonical(&load).as_bytes());
    hasher.update(&[0]);
    for file in files_under(root, cache) {
        hasher.update(
            file.strip_prefix(root)
                .unwrap_or(&file)
                .as_os_str()
                .as_encoded_bytes(),
        );
        hasher.update(&[0]);
        hash_file(&mut hasher, &file);
        hasher.update(&[0]);
    }
    hasher.finalize().to_hex().to_string()
}

/// `value` as JSON with object keys sorted, so the same config hashes the same
/// whatever order its layers were merged in.
fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let items: Vec<String> = keys
                .into_iter()
                .map(|k| format!("{}:{}", Value::String(k.clone()), canonical(&map[k])))
                .collect();
            format!("{{{}}}", items.join(","))
        }
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", items.join(","))
        }
        other => other.to_string(),
    }
}

/// Stream a file into `hasher`. One that cannot be read adds nothing, as a
/// missing file always has: the cache is best effort.
fn hash_file(hasher: &mut blake3::Hasher, file: &Path) {
    if let Ok(f) = std::fs::File::open(file) {
        let _ = hasher.update_reader(f);
    }
}

/// The regular files under `root`, sorted. Symlinks are not followed.
fn files_under(root: &Path, cache: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                let skipped = matches!(entry.file_name().to_str(), Some("node_modules" | ".git"));
                if !skipped && path != cache {
                    dirs.push(path);
                }
            } else if kind.is_file() {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The file `word` names, when it names one: as given, under `cwd`, or with
/// the platform's executable suffix.
fn file_named(cwd: Option<&Path>, word: &Path) -> Option<PathBuf> {
    let mut candidates = vec![word.to_path_buf()];
    if let Some(cwd) = cwd.filter(|_| word.is_relative()) {
        candidates.push(cwd.join(word));
    }
    let suffix = std::env::consts::EXE_SUFFIX;
    if !suffix.is_empty() {
        let with: Vec<PathBuf> = candidates
            .iter()
            .map(|p| PathBuf::from(format!("{}{suffix}", p.display())))
            .collect();
        candidates.extend(with);
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn entry(dir: &Path, ext: &ExtId, hash: &str) -> PathBuf {
    dir.join(format!("{ext}-{hash}.json"))
}

/// The kept `ext/load` answer for this extension at this hash, when there is
/// one and it still reads as an answer.
#[must_use]
pub fn read(dir: &Path, ext: &ExtId, hash: &str) -> Option<Value> {
    let text = std::fs::read_to_string(entry(dir, ext, hash)).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    serde_json::from_value::<protocol::LoadReply>(value.clone()).ok()?;
    Some(value)
}

/// Keep an `ext/load` answer, and drop this extension's entries for other
/// hashes. Best effort: a cache that cannot be written only costs a start.
pub fn write(dir: &Path, ext: &ExtId, hash: &str, reply: &Value) {
    let path = entry(dir, ext, hash);
    let written = std::fs::create_dir_all(dir).and_then(|()| {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, reply.to_string())?;
        std::fs::rename(&tmp, &path)
    });
    if let Err(e) = written {
        tracing::warn!(
            target: "orrery.host.rpc",
            ext = %ext,
            path = %path.display(),
            error = %e,
            "could not cache what the extension offers"
        );
        return;
    }
    let prefix = format!("{ext}-");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for old in entries.flatten() {
        let name = old.file_name();
        let Some(rest) = name
            .to_str()
            .and_then(|n| n.strip_prefix(&prefix))
            .and_then(|n| n.strip_suffix(".json"))
        else {
            continue;
        };
        // `<id>-<64 hex>` exactly, so `foo` never removes `foo-bar`'s entries.
        if rest != hash && rest.len() == 64 && rest.bytes().all(|b| b.is_ascii_hexdigit()) {
            let _ = std::fs::remove_file(old.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn key(config: &Value, declared: bool) -> String {
        let dir = tempfile::tempdir().unwrap();
        let command = Command::new("node");
        fingerprint(
            &command,
            dir.path(),
            &dir.path().join("cache"),
            config,
            declared,
        )
    }

    #[test]
    fn a_changed_config_or_declaration_is_another_key() {
        assert_ne!(
            key(&json!({ "maxTurns": 10 }), true),
            key(&json!({ "maxTurns": 11 }), true)
        );
        assert_ne!(key(&json!({}), true), key(&json!({}), false));
    }

    #[test]
    fn the_order_of_config_keys_does_not_change_the_key() {
        let a: Value =
            serde_json::from_str(r#"{"a":1,"b":{"x":1,"y":[2,{"p":1,"q":2}]}}"#).unwrap();
        let b: Value =
            serde_json::from_str(r#"{"b":{"y":[2,{"q":2,"p":1}],"x":1},"a":1}"#).unwrap();
        assert_eq!(key(&a, true), key(&b, true));
    }
}
