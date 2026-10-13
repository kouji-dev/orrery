//! Live file changes from a session's workspace (platform decision 0008 §4).
//!
//! The runner bind-mounts the workspace from the host, so the host watches
//! the same directory the container writes to: no agent inside the container.
//! Events are debounced per path (250 ms by default), then each path is
//! compared with the git index: added (untracked), modified, deleted, or
//! clean again. Line counts come from gitoxide's blob diff, the same engine
//! the ADE uses. Ignored files (`.gitignore`), `.git/` and the harness's own
//! state ([`harness_owned`]) never produce events: the change set is what the
//! person would see in `git status` for the agent's work, not the bookkeeping
//! of the `serve` running in the same directory.
//!
//! What a client receives is one AG-UI `CUSTOM` event per flush, named
//! [`EVENT`], whose value is a [`Batch`]: the files that changed in this
//! flush, and the whole change set so a client that joins late is current
//! after one event.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gix::bstr::{BStr, ByteSlice};
use gix::diff::blob::{Algorithm, Diff, InternedInput};
use notify::{RecursiveMode, Watcher as _};
use serde::{Deserialize, Serialize};

/// The AG-UI `CUSTOM` event name.
pub const EVENT: &str = "orrery.session.changes";

/// The default quiet period before a path is reported.
pub const DEBOUNCE: Duration = Duration::from_millis(250);

/// The user-written files under `.orrery/`: configuration (harness decision
/// 0003) and the environment file the agent may propose (platform decision
/// 0006 §4). Everything else under `.orrery/` is the harness's own state.
pub const ORRERY_USER_FILES: &[&str] = &[".orrery/config.toml", ".orrery/environment.toml"];

/// Whether `rel` (workspace-relative, `/`-separated) is never a change: the
/// git directory, the harness's state in `.orrery/` (session store, audit,
/// task logs, credentials, lease and extension installs) other than
/// [`ORRERY_USER_FILES`], and the broker's atomic-write temporaries
/// (`<name>.orrery-<nanos>.tmp`). The one list every watcher uses, host and
/// container alike.
#[must_use]
pub fn harness_owned(rel: &str) -> bool {
    let under = |dir: &str| rel == dir || rel.starts_with(&format!("{dir}/"));
    if under(".git") {
        return true;
    }
    if under(".orrery") && !ORRERY_USER_FILES.contains(&rel) {
        return true;
    }
    let leaf = rel.rsplit('/').next().unwrap_or(rel);
    leaf.ends_with(".tmp")
        && leaf.rfind(".orrery-").is_some_and(|at| {
            let stamp = &leaf[at + ".orrery-".len()..leaf.len() - ".tmp".len()];
            !stamp.is_empty() && stamp.bytes().all(|b| b.is_ascii_digit())
        })
}

/// How a file differs from the index.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    /// Not in the index.
    Added,
    /// In the index, content differs.
    Modified,
    /// In the index, gone from the disk.
    Deleted,
    /// Matches the index again: drop it from the view.
    Clean,
}

/// One file's change, relative to the git index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChanged {
    /// Path relative to the workspace root, `/`-separated (as seen at `/work`).
    pub path: String,
    /// How it differs.
    pub kind: ChangeKind,
    /// Lines added.
    pub add: u32,
    /// Lines removed.
    pub del: u32,
    /// Binary content: no line counts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub binary: bool,
}

/// Every file that currently differs from the index, with totals.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSet {
    /// One entry per changed file, by path.
    pub files: BTreeMap<String, FileChanged>,
}

impl ChangeSet {
    /// Fold one change in: a clean file leaves the set.
    pub fn apply(&mut self, change: &FileChanged) {
        if change.kind == ChangeKind::Clean {
            self.files.remove(&change.path);
        } else {
            self.files.insert(change.path.clone(), change.clone());
        }
    }
    /// Lines added across the set.
    #[must_use]
    pub fn add(&self) -> u64 {
        self.files.values().map(|f| u64::from(f.add)).sum()
    }
    /// Lines removed across the set.
    #[must_use]
    pub fn del(&self) -> u64 {
        self.files.values().map(|f| u64::from(f.del)).sum()
    }
}

/// What one flush reports: the event's `value`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    /// The files that changed in this flush.
    pub changed: Vec<FileChanged>,
    /// The whole set after it.
    pub files: Vec<FileChanged>,
    /// Totals of the whole set.
    pub totals: Totals,
}

/// Totals of a change set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    /// Files.
    pub files: u64,
    /// Lines added.
    pub add: u64,
    /// Lines removed.
    pub del: u64,
}

impl Batch {
    /// The batch as the AG-UI frame body: `{"type":"CUSTOM","name":…,"value":…}`.
    ///
    /// # Panics
    ///
    /// Never: the batch is plain data.
    #[must_use]
    pub fn to_custom_event(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "CUSTOM",
            "name": EVENT,
            "value": serde_json::to_value(self.to_changes()).expect("a batch serialises"),
        })
    }

    /// The batch as the typed event body (`orrery_proto::SessionChanges`).
    #[must_use]
    pub fn to_changes(&self) -> orrery_proto::SessionChanges {
        let conv = |f: &FileChanged| orrery_proto::FileChange {
            path: f.path.clone(),
            kind: match f.kind {
                ChangeKind::Added => orrery_proto::ChangeKind::Added,
                ChangeKind::Modified => orrery_proto::ChangeKind::Modified,
                ChangeKind::Deleted => orrery_proto::ChangeKind::Deleted,
                ChangeKind::Clean => orrery_proto::ChangeKind::Clean,
            },
            add: f.add,
            del: f.del,
            binary: f.binary,
        };
        orrery_proto::SessionChanges {
            pushed: None,
            changed: self.changed.iter().map(conv).collect(),
            files: self.files.iter().map(conv).collect(),
            totals: orrery_proto::ChangeTotals {
                files: self.totals.files,
                add: self.totals.add,
                del: self.totals.del,
            },
        }
    }

    fn new(changed: Vec<FileChanged>, set: &ChangeSet) -> Self {
        Self {
            changed,
            files: set.files.values().cloned().collect(),
            totals: Totals {
                files: set.files.len() as u64,
                add: set.add(),
                del: set.del(),
            },
        }
    }
}

/// Why watching could not start.
#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    /// The OS watcher refused.
    #[error("cannot watch {path}: {source}")]
    Notify {
        /// The directory.
        path: PathBuf,
        /// The cause.
        source: notify::Error,
    },
}

/// A running watch. Dropping it stops the watch.
pub struct Watch {
    watcher: Option<notify::RecommendedWatcher>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    set: Arc<Mutex<ChangeSet>>,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

impl Watch {
    /// The current change set.
    ///
    /// # Panics
    ///
    /// When the watch thread panicked while holding the set.
    #[must_use]
    pub fn changeset(&self) -> ChangeSet {
        self.set.lock().expect("change set lock").clone()
    }

    /// Stop watching and wait for the last flush.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.watcher.take();
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Watch `root` and call `sink` with a [`Batch`] after each quiet period.
///
/// # Errors
///
/// When the OS watcher cannot be set up on `root`.
pub fn watch(
    root: &Path,
    debounce: Duration,
    mut sink: impl FnMut(Batch) + Send + 'static,
) -> Result<Watch, WatchError> {
    let root = root.to_path_buf();
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(tx).map_err(|source| WatchError::Notify {
        path: root.clone(),
        source,
    })?;
    watcher
        .watch(&root, RecursiveMode::Recursive)
        .map_err(|source| WatchError::Notify {
            path: root.clone(),
            source,
        })?;
    let stop = Arc::new(AtomicBool::new(false));
    let set = Arc::new(Mutex::new(ChangeSet::default()));
    let thread = {
        let stop = stop.clone();
        let set = set.clone();
        std::thread::spawn(move || {
            let mut pending: HashMap<PathBuf, Instant> = HashMap::new();
            let tick = (debounce / 5).max(Duration::from_millis(10));
            loop {
                match rx.recv_timeout(tick) {
                    Ok(Ok(event)) => {
                        let now = Instant::now();
                        for p in event.paths {
                            pending.insert(p, now);
                        }
                    }
                    Ok(Err(_)) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        if pending.is_empty() {
                            break;
                        }
                    }
                }
                let stopping = stop.load(Ordering::SeqCst);
                let now = Instant::now();
                let ready: Vec<PathBuf> = pending
                    .iter()
                    .filter(|(_, t)| stopping || now.duration_since(**t) >= debounce)
                    .map(|(p, _)| p.clone())
                    .collect();
                if !ready.is_empty() {
                    for p in &ready {
                        pending.remove(p);
                    }
                    let mut guard = set.lock().expect("change set lock");
                    let changed = flush(&root, &ready, &guard);
                    if !changed.is_empty() {
                        for c in &changed {
                            guard.apply(c);
                        }
                        let batch = Batch::new(changed, &guard);
                        drop(guard);
                        sink(batch);
                    }
                }
                if stopping && pending.is_empty() {
                    break;
                }
            }
        })
    };
    Ok(Watch {
        watcher: Some(watcher),
        stop,
        thread: Some(thread),
        set,
    })
}

/// The workspace-relative, `/`-separated form of an absolute event path.
fn relative(root: &Path, p: &Path) -> Option<String> {
    let rel = p.strip_prefix(root).ok().or_else(|| {
        let canon = root.canonicalize().ok()?;
        p.strip_prefix(canon).ok()
    })?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

struct Repo {
    repo: gix::Repository,
    index: gix::worktree::Index,
    ignore: gix::worktree::Stack,
}

impl Repo {
    fn open(root: &Path) -> Option<Self> {
        let repo = gix::open(root).ok()?;
        let index = repo.index_or_empty().ok()?;
        let ignore = repo
            .excludes(
                &index,
                None,
                gix::worktree::stack::state::ignore::Source::WorktreeThenIdMappingIfNotSkipped,
            )
            .ok()?
            .detach();
        Some(Self {
            repo,
            index,
            ignore,
        })
    }

    fn blob(&self, rel: &str) -> Option<Vec<u8>> {
        let entry = self.index.entry_by_path(BStr::new(rel))?;
        let obj = self.repo.find_object(entry.id).ok()?;
        Some(obj.data.clone())
    }

    fn ignored(&mut self, rel: &str) -> bool {
        self.ignore
            .at_path(
                Path::new(rel),
                Some(gix::index::entry::Mode::FILE),
                &self.repo.objects,
            )
            .map(|p| p.is_excluded())
            .unwrap_or(false)
    }

    /// Index paths under `dir/`.
    fn under(&self, dir: &str) -> Vec<String> {
        let prefix = format!("{dir}/");
        self.index
            .entries()
            .iter()
            .map(|e| e.path(&self.index).to_str_lossy().into_owned())
            .filter(|p| p.starts_with(&prefix))
            .collect()
    }
}

fn flush(root: &Path, paths: &[PathBuf], current: &ChangeSet) -> Vec<FileChanged> {
    let mut repo = Repo::open(root);
    let mut rels: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for p in paths {
        let Some(rel) = relative(root, p) else {
            continue;
        };
        if harness_owned(&rel) {
            continue;
        }
        let abs = root.join(&rel);
        if abs.is_dir() {
            continue;
        }
        if !abs.exists() {
            // A removed directory: every tracked or reported file under it.
            let mut under: Vec<String> = repo.as_ref().map(|r| r.under(&rel)).unwrap_or_default();
            let prefix = format!("{rel}/");
            under.extend(
                current
                    .files
                    .keys()
                    .filter(|k| k.starts_with(&prefix))
                    .cloned(),
            );
            for u in under {
                if !harness_owned(&u) && seen.insert(u.clone()) {
                    rels.push(u);
                }
            }
        }
        if seen.insert(rel.clone()) {
            rels.push(rel);
        }
    }
    rels.sort();
    let mut out = Vec::new();
    for rel in rels {
        if let Some(r) = repo.as_mut() {
            if r.ignored(&rel) && r.blob(&rel).is_none() {
                continue;
            }
        }
        if let Some(change) = diff_against(repo.as_ref(), root, &rel) {
            // Only report what moves the view: a path already clean and still
            // clean (an editor's temp file, created and removed) is silent.
            let known = current.files.get(&rel);
            if change.kind == ChangeKind::Clean && known.is_none() {
                continue;
            }
            if known == Some(&change) {
                continue;
            }
            out.push(change);
        }
    }
    out
}

/// How the file at `rel` differs from the index of the repository at `root`.
/// `None` when the path is neither on disk nor in the index.
#[must_use]
pub fn diff_file(root: &Path, rel: &str) -> Option<FileChanged> {
    diff_against(Repo::open(root).as_ref(), root, rel)
}

fn diff_against(repo: Option<&Repo>, root: &Path, rel: &str) -> Option<FileChanged> {
    let indexed = repo.and_then(|r| r.blob(rel));
    let disk = std::fs::read(root.join(rel)).ok();
    let (kind, old, new): (ChangeKind, &[u8], &[u8]) = match (&indexed, &disk) {
        (None, None) => {
            return Some(FileChanged {
                path: rel.to_owned(),
                kind: ChangeKind::Clean,
                add: 0,
                del: 0,
                binary: false,
            });
        }
        (None, Some(d)) => (ChangeKind::Added, b"", d),
        (Some(i), None) => (ChangeKind::Deleted, i, b""),
        (Some(i), Some(d)) if i == d => (ChangeKind::Clean, i, d),
        (Some(i), Some(d)) => (ChangeKind::Modified, i, d),
    };
    let binary = old.contains(&0) || new.contains(&0);
    let (add, del) = if binary || kind == ChangeKind::Clean {
        (0, 0)
    } else {
        counts(old, new)
    };
    Some(FileChanged {
        path: rel.to_owned(),
        kind,
        add,
        del,
        binary,
    })
}

fn counts(old: &[u8], new: &[u8]) -> (u32, u32) {
    let input = InternedInput::new(old, new);
    let diff = Diff::compute(Algorithm::Myers, &input);
    (diff.count_additions(), diff.count_removals())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harness_state_is_never_a_change() {
        for owned in [
            ".git",
            ".git/index",
            ".orrery",
            ".orrery/sessions.db",
            ".orrery/sessions.db-wal",
            ".orrery/audit/2026-10-13.jsonl",
            ".orrery/tasks/s1/t.log",
            ".orrery/credentials",
            "src/lib.rs.orrery-1760000000123456789.tmp",
        ] {
            assert!(harness_owned(owned), "{owned}");
        }
        for user in [
            ".orrery/config.toml",
            ".orrery/environment.toml",
            "src/lib.rs",
            ".gitignore",
            ".orrery-notes.md",
            "a.orrery-x.tmp",
            "notes.tmp",
        ] {
            assert!(!harness_owned(user), "{user}");
        }
    }

    #[test]
    fn counts_lines() {
        assert_eq!(counts(b"a\nb\nc\n", b"a\nB\nc\nd\n"), (2, 1));
        assert_eq!(counts(b"", b"x\ny\n"), (2, 0));
    }
}
