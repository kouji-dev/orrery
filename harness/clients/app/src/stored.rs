//! A view's stored values (`stored(key)` / `setStored(key, value)`): kept across restarts, one JSON file per
//! extension under the Orrery home (`<home>/state/views/<id>.json`). Runtime state, never config: nothing a person
//! sets by hand. Capped at [`CAP`] per extension; a view only ever reaches its own extension's file (the host names
//! the extension, never the view).

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The most one extension keeps, as the file's JSON bytes.
pub const CAP: usize = 64 * 1024;

/// The file of extension `ext` under `home`; refused for an id that is not an extension id (lowercase words joined
/// by `-`), so no id names a path outside the folder.
pub fn file(home: &Path, ext: &str) -> Result<PathBuf, String> {
    let ok = !ext.is_empty()
        && ext
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !ok {
        return Err(refused(
            format!("`{ext}` is not an extension id"),
            "Name the extension with lowercase words joined by `-`",
        ));
    }
    Ok(home.join("state").join("views").join(format!("{ext}.json")))
}

/// What `ext` stored, or nothing: a missing or unreadable file reads as empty (the view starts over).
pub fn load(home: &Path, ext: &str) -> Map<String, Value> {
    file(home, ext)
        .ok()
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Sets `key` (null removes it) in `values`, and writes the file: refused, nothing changed, past [`CAP`].
pub fn set(
    home: &Path,
    ext: &str,
    values: &mut Map<String, Value>,
    key: &str,
    value: Value,
) -> Result<(), String> {
    let f = file(home, ext)?;
    let mut next = values.clone();
    if value.is_null() {
        next.remove(key);
    } else {
        next.insert(key.to_owned(), value);
    }
    let bytes = serde_json::to_vec(&next).map_err(|e| e.to_string())?;
    if bytes.len() > CAP {
        return Err(refused(
            format!(
                "`{ext}` would store {} KB, over the {} KB an extension keeps",
                bytes.len().div_ceil(1024),
                CAP / 1024
            ),
            "Store less: drop old entries, or set a key to null to remove it",
        ));
    }
    let dir = f.parent().unwrap_or(home);
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        // Written beside, then moved over: a crash halfway leaves the last good file.
        let tmp = f.with_extension("json.tmp");
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, &f)
    };
    write().map_err(|e| {
        refused(
            format!("could not write {}: {e}", f.display()),
            "Check that the Orrery home is writable, then try again",
        )
    })?;
    *values = next;
    Ok(())
}

fn refused(why: impl Into<String>, fix: impl Into<String>) -> String {
    serde_json::json!({ "refused": { "why": why.into(), "fix": fix.into() } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn values_are_kept_across_a_load_capped_and_never_outside_the_folder() {
        let home = tempfile::tempdir().unwrap();
        let mut v = load(home.path(), "review");
        assert!(v.is_empty(), "nothing stored yet");
        set(
            home.path(),
            "review",
            &mut v,
            "queue",
            json!([{ "line": 3 }]),
        )
        .unwrap();
        assert_eq!(
            load(home.path(), "review")["queue"],
            json!([{ "line": 3 }]),
            "kept on disk"
        );
        assert!(
            load(home.path(), "other").is_empty(),
            "another extension reads its own file"
        );
        let err = set(home.path(), "review", &mut v, "big", json!("x".repeat(CAP))).unwrap_err();
        assert!(err.contains("Store less"), "{err}");
        assert!(
            !v.contains_key("big") && !load(home.path(), "review").contains_key("big"),
            "refused: nothing changed"
        );
        set(home.path(), "review", &mut v, "queue", Value::Null).unwrap();
        assert!(load(home.path(), "review").is_empty(), "null removes");
        for bad in ["../x", "a/b", "A", "", "a.b"] {
            assert!(file(home.path(), bad).is_err(), "{bad}");
        }
    }
}
