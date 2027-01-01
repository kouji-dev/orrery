//! A view's stored values (`stored(key)` / `setStored(key, value)`): kept across restarts, one JSON file per
//! extension under the Orrery home (`<home>/state/views/<id>.json`). Runtime state, never config: nothing a person
//! sets by hand. Capped at [`CAP`] per extension; a view only ever reaches its own extension's file (the host names
//! the extension, never the view).
//!
//! A file that is there and cannot be read is an error, never an empty one, and nothing is written over it. One that
//! reads and is damaged is set aside as `<id>.json.damaged` (the newest one kept) and the extension starts over; the
//! caller tells the person. A save changes its keys in the file as it is then, under its lock: two app processes keep
//! each other's keys. Two saves of one key: the last wins.
//!
//! Limits: past [`WAITING`] calls that wait, an extension's next one is refused. A save syncs the disk (up to 50 ms), so reads and writes run on [`later`]'s worker, never on a window's
//! thread. A value lost with a damaged file is only in the file set aside.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, mpsc};
use std::time::Duration;

use orrery_config::atomic;
use parking_lot::Mutex;
use serde_json::{Map, Value};

/// The most one extension keeps, as the file's JSON bytes.
pub const CAP: usize = 64 * 1024;

/// The most calls of one extension that wait for the worker.
const WAITING: usize = 64;

/// The longest the app waits, as it ends, for what is not written yet.
const LAST: Duration = Duration::from_secs(2);

type Job = Box<dyn FnOnce() + Send>;

/// Runs `job` on the one worker of what the app keeps for its views (the stored values, the threads): in the order
/// asked, for the app's life. A job that panics ends alone; whoever waits for it hears that nothing answered.
pub(crate) fn later(job: impl FnOnce() + Send + 'static) {
    static JOBS: LazyLock<mpsc::Sender<Job>> = LazyLock::new(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("orrery-kept".to_owned())
            .spawn(move || {
                for job in rx {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            })
            .expect("the worker of the stored values starts");
        tx
    });
    let _ = JOBS.send(Box::new(job));
}

/// Before the app ends: waits until every job given to [`later`] so far has run, [`LAST`] at most.
pub fn finish() {
    let (tx, rx) = mpsc::channel::<()>();
    later(move || drop(tx));
    if rx.recv_timeout(LAST) == Err(mpsc::RecvTimeoutError::Timeout) {
        crate::log::warn(
            "host",
            "the app ended before everything asked of it was written",
        );
    }
}

/// How many calls of each extension wait for the worker.
static TURNS: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Mutex::default);

/// One waiting call of an extension; given back when its job is over.
pub(crate) struct Turn(String);

/// A place in the queue for a call of `ext`, moved into its job.
///
/// # Errors
///
/// [`WAITING`] of its calls wait already: a refusal with the fix.
pub(crate) fn turn(ext: &str) -> Result<Turn, String> {
    turn_of(ext, WAITING)
}

/// As [`turn`], for a caller `ext` with at most `most` waiting.
pub(crate) fn turn_of(ext: &str, most: usize) -> Result<Turn, String> {
    let mut turns = TURNS.lock();
    let n = turns.entry(ext.to_owned()).or_default();
    if *n >= most {
        return Err(refused(
            format!("{most} calls of `{ext}` wait for the disk already"),
            "Wait for an answer before the next call, and save once for several changes",
        ));
    }
    *n += 1;
    Ok(Turn(ext.to_owned()))
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut turns = TURNS.lock();
        if let Some(n) = turns.get_mut(&self.0) {
            *n -= 1;
            if *n == 0 {
                turns.remove(&self.0);
            }
        }
    }
}

/// Waits until every job given to [`later`] before this has run.
#[cfg(test)]
pub(crate) fn settle() {
    let (tx, rx) = mpsc::channel::<()>();
    later(move || drop(tx));
    let _ = rx.recv();
}

/// What an extension stored, and where its damaged file went when this read set it aside.
#[derive(Debug, Default)]
pub struct Stored {
    pub values: Map<String, Value>,
    pub aside: Option<PathBuf>,
}

/// The file of extension `ext` under `home`; refused for an id that is not an extension id (lowercase words joined
/// by `-`), so no id names a path outside the folder.
pub fn file(home: &Path, ext: &str) -> Result<PathBuf, String> {
    if !is_ext(ext) {
        return Err(refused(
            format!("`{ext}` is not an extension id"),
            "Name the extension with lowercase words joined by `-`",
        ));
    }
    Ok(home.join("state").join("views").join(format!("{ext}.json")))
}

/// Whether `ext` is written as an extension's id is.
pub(crate) fn is_ext(ext: &str) -> bool {
    !ext.is_empty()
        && ext
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// What `ext` stored; nothing while it has no file.
///
/// # Errors
///
/// The file is there and cannot be read, or is damaged and cannot be set aside: a refusal with its path and the fix.
pub fn read(home: &Path, ext: &str) -> Result<Stored, String> {
    let f = file(home, ext)?;
    match parse(&f)? {
        Some(values) => Ok(Stored {
            values,
            aside: None,
        }),
        // Read again under the lock: another process may have set it aside, or saved, since.
        None => atomic::locked(&f, || held(&f)).map_err(|e| unread(&f, &e))?,
    }
}

/// Changes what `ext` stored with `f`, on what the file holds now; answers all of it.
///
/// # Errors
///
/// As [`read`]; past [`CAP`]; or it cannot be written. Nothing changed then.
pub fn change(
    home: &Path,
    ext: &str,
    f: impl FnOnce(&mut Map<String, Value>),
) -> Result<Stored, String> {
    let path = file(home, ext)?;
    let unwritten = |e: std::io::Error| {
        refused(
            format!("could not write {}: {e}", path.display()),
            "Check that the Orrery home is writable, then try again",
        )
    };
    atomic::locked(&path, || {
        let mut stored = held(&path)?;
        f(&mut stored.values);
        let bytes = serde_json::to_vec(&stored.values).map_err(|e| e.to_string())?;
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
        atomic::write_private(&path, &bytes).map_err(unwritten)?;
        Ok(stored)
    })
    .map_err(unwritten)?
}

/// Puts `value` under `key`; null takes it out.
pub(crate) fn put(values: &mut Map<String, Value>, key: &str, value: Value) {
    if value.is_null() {
        values.remove(key);
    } else {
        values.insert(key.to_owned(), value);
    }
}

/// The file's values, its lock held: one that is damaged is renamed first.
fn held(f: &Path) -> Result<Stored, String> {
    if let Some(values) = parse(f)? {
        return Ok(Stored {
            values,
            aside: None,
        });
    }
    let aside = f.with_extension("json.damaged");
    std::fs::rename(f, &aside).map_err(|e| {
        refused(
            format!("{} is damaged and could not be set aside: {e}", f.display()),
            "Move the file away yourself, then try again",
        )
    })?;
    Ok(Stored {
        values: Map::new(),
        aside: Some(aside),
    })
}

/// The values of the file at `f`, empty when there is none; `None` for one that is no JSON object.
fn parse(f: &Path) -> Result<Option<Map<String, Value>>, String> {
    match std::fs::read(f) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Some(Map::new())),
        Err(e) => Err(unread(f, &e)),
    }
}

fn unread(f: &Path, e: &std::io::Error) -> String {
    refused(
        format!("{} cannot be read: {e}", f.display()),
        "Close what holds the file, or check that you may read it, then try again. Nothing was written over it",
    )
}

pub(crate) fn refused(why: impl Into<String>, fix: impl Into<String>) -> String {
    serde_json::json!({ "refused": { "why": why.into(), "fix": fix.into() } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set(home: &Path, ext: &str, key: &str, value: Value) -> Result<Stored, String> {
        change(home, ext, |v| put(v, key, value))
    }

    fn load(home: &Path, ext: &str) -> Map<String, Value> {
        read(home, ext).unwrap().values
    }

    #[test]
    fn values_are_kept_across_a_load_capped_and_never_outside_the_folder() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        assert!(load(home, "review").is_empty(), "nothing stored yet");
        assert!(!home.join("state").exists(), "a read makes no folder");
        set(home, "review", "queue", json!([{ "line": 3 }])).unwrap();
        assert_eq!(load(home, "review")["queue"], json!([{ "line": 3 }]));
        assert!(
            load(home, "other").is_empty(),
            "another extension reads its own file"
        );
        let err = set(home, "review", "big", json!("x".repeat(CAP))).unwrap_err();
        assert!(err.contains("Store less"), "{err}");
        assert!(
            !load(home, "review").contains_key("big"),
            "refused: nothing changed"
        );
        set(home, "review", "queue", Value::Null).unwrap();
        assert!(load(home, "review").is_empty(), "null removes");
        for bad in ["../x", "a/b", "A", "", "a.b"] {
            assert!(file(home, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_end_waits_for_what_was_asked_and_not_for_ever() {
        let home = tempfile::tempdir().unwrap();
        let at = home.path().to_owned();
        later(move || {
            std::thread::sleep(Duration::from_millis(100));
            set(&at, "review", "queue", json!(1)).unwrap();
        });
        finish();
        assert_eq!(load(home.path(), "review")["queue"], 1);
        // One that does not end.
        let (go, wait) = mpsc::channel::<()>();
        later(move || {
            let _ = wait.recv();
        });
        let start = std::time::Instant::now();
        finish();
        assert!(start.elapsed() >= LAST);
        go.send(()).unwrap();
    }

    #[test]
    fn an_extension_has_so_many_calls_waiting_and_the_others_their_own() {
        let mut held: Vec<Turn> = (0..WAITING).map(|_| turn("busy").unwrap()).collect();
        let why = turn("busy").err().unwrap();
        assert!(why.contains("Wait for an answer"), "{why}");
        turn("calm").unwrap();
        held.pop();
        turn("busy").unwrap();
        drop(held);
        assert!(!TURNS.lock().contains_key("busy"), "nothing is remembered");
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_said_once() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        set(home, "review", "queue", json!(1)).unwrap();
        let f = file(home, "review").unwrap();
        let aside = f.with_extension("json.damaged");
        // Cut off halfway; then JSON that is no object: neither holds values.
        for damaged in ["{\"queue\": [1, 2", "[1, 2]"] {
            std::fs::write(&f, damaged).unwrap();
            let first = read(home, "review").unwrap();
            assert!(first.values.is_empty());
            assert_eq!(first.aside.as_ref(), Some(&aside));
            assert_eq!(std::fs::read_to_string(&aside).unwrap(), damaged);
            assert_eq!(read(home, "review").unwrap().aside, None, "said once");
        }
        // A save on a damaged file sets it aside too.
        std::fs::write(&f, "{").unwrap();
        assert!(set(home, "review", "a", json!(1)).unwrap().aside.is_some());
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), "{");
        assert_eq!(load(home, "review")["a"], 1);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error_and_is_never_written_over() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        // A folder in the file's place: there, and not readable as a file, on every system.
        let f = file(home, "review").unwrap();
        std::fs::create_dir_all(f.join("kept")).unwrap();
        let why = read(home, "review").unwrap_err();
        assert!(why.contains("review.json") && why.contains("fix"), "{why}");
        assert!(set(home, "review", "a", json!(1)).is_err());
        assert!(f.join("kept").is_dir(), "nothing was moved or written");
    }

    #[test]
    fn two_processes_keep_each_others_keys() {
        let home = tempfile::tempdir().unwrap();
        std::thread::scope(|s| {
            for key in ["a", "b"] {
                let home = home.path();
                s.spawn(move || {
                    for n in 0..20 {
                        set(home, "review", key, json!(n)).unwrap();
                    }
                });
            }
        });
        let v = load(home.path(), "review");
        assert_eq!((&v["a"], &v["b"]), (&json!(19), &json!(19)));
    }
}
