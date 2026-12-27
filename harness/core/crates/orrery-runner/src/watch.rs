//! Live file changes from a session's workspace (platform decision 0008 §4).
//!
//! The runner bind-mounts the workspace from the host, so the host watches
//! the same directory the container writes to: no agent inside the container.
//! Events are debounced per path (250 ms by default), then each path is
//! compared with the git index: added (untracked), modified, deleted, or
//! clean again. Line counts come from gitoxide's blob diff, the same engine
//! the desktop app uses. Ignored files (`.gitignore`), `.git/` and the harness's own
//! state ([`harness_owned`]) never produce events: the change set is what the
//! person would see in `git status` for the agent's work, not the bookkeeping
//! of the `serve` running in the same directory.
//!
//! What a client receives is one AG-UI `CUSTOM` event per flush, named
//! [`EVENT`], whose value is a [`Batch`]: the files that changed in this
//! flush, and the whole change set so a client that joins late is current
//! after one event.
//!
//! The set starts from the workspace as it is ([`scan`]): a session resumed
//! on a worktree that already holds work reports it at once, not at the
//! first file that moves. [`Watch::rescan`] reads it whole again, for what no
//! file event shows (a commit moves only `.git`, and a worktree's `.git` is
//! a file pointing elsewhere).
//!
//! # What the watcher reads (security review M6)
//!
//! The watcher runs as the node's user (root on an instance) over a
//! directory the session writes, so it reads nothing the session could aim
//! elsewhere and nothing without bound:
//!
//! - A symlink is never followed: it is reported as a change with
//!   `symlink: true`, compared with the index by its target text alone
//!   (`readlink`), no line counts.
//! - Anything not a regular file (a FIFO, a socket, a device) is skipped. A
//!   file is opened with `O_NOFOLLOW | O_NONBLOCK` on Unix and checked to be
//!   the regular file `lstat` saw, so a swap between the two is not read.
//! - A file over [`MAX_READ`] bytes is not read: it is reported by size
//!   (`size`, `binary: true`, no line counts), and so is an indexed blob over
//!   it. Binary detection is only ever run on what was read.
//! - At most [`MAX_TRACKED`] paths are held per session, and at most
//!   [`MAX_PENDING`] wait for their quiet period; past either, new paths are
//!   dropped (said once in the log) until the set shrinks.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gix::bstr::{BStr, ByteSlice};
use gix::diff::blob::{Algorithm, Diff, InternedInput};
use notify::{RecursiveMode, Watcher as _};
use orrery_platform::{Files, Os};
use serde::{Deserialize, Serialize};

/// The AG-UI `CUSTOM` event name.
pub const EVENT: &str = "orrery.session.changes";

/// The default quiet period before a path is reported.
pub const DEBOUNCE: Duration = Duration::from_millis(250);

/// The most the watcher reads of one file (or one indexed blob) to diff it.
/// Larger files are reported by size only.
pub const MAX_READ: u64 = 1024 * 1024;

/// The most paths one session's change set holds.
pub const MAX_TRACKED: usize = 10_000;

/// The most paths waiting for their quiet period at once.
pub const MAX_PENDING: usize = 50_000;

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
    /// A symbolic link, compared by its target and never followed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub symlink: bool,
    /// Its size in bytes, when it was over [`MAX_READ`] and not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

/// Every file that currently differs from the index, with totals.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSet {
    /// One entry per changed file, by path.
    pub files: BTreeMap<String, FileChanged>,
}

impl ChangeSet {
    /// Fold one change in: a clean file leaves the set. False when the set
    /// is full ([`MAX_TRACKED`]) and the path is new to it: it is dropped.
    pub fn apply(&mut self, change: &FileChanged) -> bool {
        if change.kind == ChangeKind::Clean {
            self.files.remove(&change.path);
        } else if self.files.len() >= MAX_TRACKED && !self.files.contains_key(&change.path) {
            return false;
        } else {
            self.files.insert(change.path.clone(), change.clone());
        }
        true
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
            // A symlink or a file too big to read has no line counts; the
            // wire says so the way it says it for binary content.
            binary: f.binary || f.symlink || f.size.is_some(),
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
    rescan: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    set: Arc<Mutex<ChangeSet>>,
}

/// Asks a running [`Watch`] to read its workspace whole again; a no-op once
/// the watch is gone.
#[derive(Clone, Debug)]
pub struct Rescan(std::sync::Weak<AtomicBool>);

impl Rescan {
    /// Whether the watch still runs.
    #[must_use]
    pub fn alive(&self) -> bool {
        self.0.strong_count() > 0
    }

    /// Read the workspace whole again at the watch's next tick, and publish
    /// the set when it moved. False when the watch is gone.
    #[must_use]
    pub fn request(&self) -> bool {
        self.0.upgrade().is_some_and(|flag| {
            flag.store(true, Ordering::SeqCst);
            true
        })
    }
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

    /// Read the workspace whole again ([`scan`]) at the next tick and
    /// publish the set when it moved: for what no file event shows, such as
    /// a commit.
    pub fn rescan(&self) {
        self.rescan.store(true, Ordering::SeqCst);
    }

    /// A handle that asks for a [`Watch::rescan`] without holding the watch.
    #[must_use]
    pub fn rescanner(&self) -> Rescan {
        Rescan(Arc::downgrade(&self.rescan))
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
/// The set is seeded from the workspace as it is ([`scan`]) before the first
/// event is read; when it holds anything, `sink` gets it at once.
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
    // The seed is the first rescan.
    let rescan = Arc::new(AtomicBool::new(true));
    let set = Arc::new(Mutex::new(ChangeSet::default()));
    let thread = {
        let stop = stop.clone();
        let rescan = rescan.clone();
        let set = set.clone();
        std::thread::spawn(move || {
            let mut pending: HashMap<PathBuf, Instant> = HashMap::new();
            let tick = (debounce / 5).max(Duration::from_millis(10));
            let mut said_full = false;
            loop {
                if rescan.swap(false, Ordering::SeqCst) {
                    let found = scan_unless(&root, &stop);
                    // Cut short: what is missing from it is not a change.
                    if stop.load(Ordering::SeqCst) {
                        continue;
                    }
                    let mut guard = set.lock().expect("change set lock");
                    let changed = reseed(&mut guard, found);
                    if !changed.is_empty() {
                        let batch = Batch::new(changed, &guard);
                        drop(guard);
                        sink(batch);
                    }
                }
                match rx.recv_timeout(tick) {
                    Ok(Ok(event)) => {
                        let now = Instant::now();
                        for p in event.paths {
                            if pending.len() < MAX_PENDING || pending.contains_key(&p) {
                                pending.insert(p, now);
                            } else if !said_full {
                                said_full = true;
                                eprintln!(
                                    "orrery: {} paths changed at once in {}; the rest are not tracked",
                                    MAX_PENDING,
                                    root.display()
                                );
                            }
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
                        let mut kept = Vec::with_capacity(changed.len());
                        for c in changed {
                            if guard.apply(&c) {
                                kept.push(c);
                            } else if !said_full {
                                said_full = true;
                                eprintln!(
                                    "orrery: {} changed files tracked in {}; the rest are not",
                                    MAX_TRACKED,
                                    root.display()
                                );
                            }
                        }
                        if kept.is_empty() {
                            continue;
                        }
                        let batch = Batch::new(kept, &guard);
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
        rescan,
        thread: Some(thread),
        set,
    })
}

/// Every file in `root` that differs from the index now, as the watcher
/// counts it: modified, deleted and untracked (not ignored) files, never
/// [`harness_owned`] ones, at most [`MAX_TRACKED`]. Empty when `root` is not
/// a git repository.
#[must_use]
pub fn scan(root: &Path) -> Vec<FileChanged> {
    scan_unless(root, &AtomicBool::new(false))
}

/// [`scan`], given up as soon as `stop` is set: what it had found by then.
fn scan_unless(root: &Path, stop: &AtomicBool) -> Vec<FileChanged> {
    use gix::status::index_worktree::Item;
    let Some(repo) = Repo::open(root) else {
        return Vec::new();
    };
    let Ok(platform) = repo.repo.status(gix::progress::Discard) else {
        return Vec::new();
    };
    let Ok(iter) = platform
        .untracked_files(gix::status::UntrackedFiles::Files)
        .index_worktree_rewrites(None)
        .into_index_worktree_iter(Vec::<gix::bstr::BString>::new())
    else {
        return Vec::new();
    };
    let mut rels: Vec<String> = Vec::new();
    for item in iter.flatten() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let rel = match &item {
            Item::Modification { rela_path, .. } => rela_path.to_str_lossy().into_owned(),
            Item::DirectoryContents { entry, .. } => {
                let file = entry
                    .disk_kind
                    .is_some_and(|k| !matches!(k, gix::dir::entry::Kind::Directory));
                if !(file && matches!(entry.status, gix::dir::entry::Status::Untracked)) {
                    continue;
                }
                entry.rela_path.to_str_lossy().into_owned()
            }
            Item::Rewrite { .. } => continue,
        };
        let rel = rel.replace('\\', "/");
        if !harness_owned(&rel) {
            rels.push(rel);
        }
    }
    rels.sort();
    rels.dedup();
    let mut out = Vec::new();
    for rel in rels {
        if out.len() >= MAX_TRACKED || stop.load(Ordering::SeqCst) {
            break;
        }
        // The content decides, as for an event: a stale stat is not a change.
        if let Some(change) = diff_against(Some(&repo), root, &rel)
            && change.kind != ChangeKind::Clean
        {
            out.push(change);
        }
    }
    out
}

/// Replace `set` with `found`; what moved: each new or different entry, and
/// a `clean` one for each that left.
fn reseed(set: &mut ChangeSet, found: Vec<FileChanged>) -> Vec<FileChanged> {
    let mut next = ChangeSet::default();
    for f in found {
        next.apply(&f);
    }
    let mut changed: Vec<FileChanged> = set
        .files
        .keys()
        .filter(|k| !next.files.contains_key(*k))
        .map(|k| FileChanged {
            path: k.clone(),
            kind: ChangeKind::Clean,
            add: 0,
            del: 0,
            binary: false,
            symlink: false,
            size: None,
        })
        .collect();
    changed.extend(
        next.files
            .values()
            .filter(|f| set.files.get(&f.path) != Some(*f))
            .cloned(),
    );
    changed.sort_by(|a, b| a.path.cmp(&b.path));
    *set = next;
    changed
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
    /// `core.autocrlf` is `true` or `input`: git stores the file with LF, so the disk's CRLF is
    /// turned into LF before comparing, as `git diff` does.
    crlf: bool,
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
        let crlf = repo
            .config_snapshot()
            .string("core.autocrlf")
            .is_some_and(|v| {
                matches!(
                    v.to_str_lossy().to_ascii_lowercase().as_str(),
                    "true" | "input"
                )
            });
        Some(Self {
            repo,
            index,
            ignore,
            crlf,
        })
    }

    /// The indexed content, unless it is over [`MAX_READ`] (then its size).
    fn blob(&self, rel: &str) -> Option<Indexed> {
        let entry = self.index.entry_by_path(BStr::new(rel))?;
        let symlink = entry.mode == gix::index::entry::Mode::SYMLINK;
        let header = self.repo.find_header(entry.id).ok()?;
        if header.size() > MAX_READ {
            return Some(Indexed::Big(header.size()));
        }
        let obj = self.repo.find_object(entry.id).ok()?;
        Some(if symlink {
            Indexed::Link(obj.data.clone())
        } else {
            Indexed::Bytes(obj.data.clone())
        })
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
        // `lstat`, never `stat`: a link to a directory is a link.
        let meta = std::fs::symlink_metadata(&abs).ok();
        if meta.as_ref().is_some_and(std::fs::Metadata::is_dir) {
            continue;
        }
        if meta.is_none() {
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
        if let Some(r) = repo.as_mut()
            && r.ignored(&rel)
            && r.index.entry_by_path(BStr::new(&rel)).is_none()
        {
            continue;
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

/// What the index holds for a path.
enum Indexed {
    /// A file's content.
    Bytes(Vec<u8>),
    /// A symlink's target.
    Link(Vec<u8>),
    /// A blob over [`MAX_READ`], by size.
    Big(u64),
}

/// What the disk holds for a path, read without following a link and
/// without bound ([`MAX_READ`]).
enum OnDisk {
    /// Nothing, or nothing a change can be (a FIFO, a socket, a device).
    Missing,
    /// Not a regular file: skipped altogether.
    Special,
    /// A regular file's content.
    Bytes(Vec<u8>),
    /// A symlink's target text.
    Link(Vec<u8>),
    /// A regular file over [`MAX_READ`], by size.
    Big(u64),
}

fn read_disk(path: &Path) -> OnDisk {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return OnDisk::Missing;
    };
    let kind = meta.file_type();
    if kind.is_symlink() {
        return std::fs::read_link(path).map_or(OnDisk::Missing, |t| {
            OnDisk::Link(t.to_string_lossy().replace('\\', "/").into_bytes())
        });
    }
    if !kind.is_file() {
        return OnDisk::Special;
    }
    if meta.len() > MAX_READ {
        return OnDisk::Big(meta.len());
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    // Swapped for a link or a FIFO since the `lstat`: refuse, never block.
    Os::no_follow(&mut options);
    let Ok(file) = options.open(path) else {
        return OnDisk::Missing;
    };
    let Ok(opened) = file.metadata() else {
        return OnDisk::Missing;
    };
    if !opened.is_file() || !Os::same_file(&meta, &opened) {
        return OnDisk::Special;
    }
    if opened.len() > MAX_READ {
        return OnDisk::Big(opened.len());
    }
    let mut bytes = Vec::new();
    // Bounded even if it grows while read.
    match std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_READ + 1), &mut bytes) {
        Ok(_) if bytes.len() as u64 > MAX_READ => OnDisk::Big(bytes.len() as u64),
        Ok(_) => OnDisk::Bytes(bytes),
        Err(_) => OnDisk::Missing,
    }
}

fn diff_against(repo: Option<&Repo>, root: &Path, rel: &str) -> Option<FileChanged> {
    let indexed = repo.and_then(|r| r.blob(rel));
    let disk = match read_disk(&root.join(rel)) {
        // Line endings as git compares them: a CRLF-only difference is no change.
        OnDisk::Bytes(b) if repo.is_some_and(|r| r.crlf) && b.contains(&b'\r') => {
            OnDisk::Bytes(b.replace(b"\r\n", b"\n"))
        }
        d => d,
    };
    let change = |kind, add, del, binary, symlink, size| FileChanged {
        path: rel.to_owned(),
        kind,
        add,
        del,
        binary,
        symlink,
        size,
    };
    let kind_of = |indexed: bool, same: bool| match (indexed, same) {
        (false, _) => ChangeKind::Added,
        (true, true) => ChangeKind::Clean,
        (true, false) => ChangeKind::Modified,
    };
    let (old, new, kind): (&[u8], &[u8], ChangeKind) = match (&indexed, &disk) {
        (_, OnDisk::Special) => return None,
        (None, OnDisk::Missing) => {
            return Some(change(ChangeKind::Clean, 0, 0, false, false, None));
        }
        // A link: compared by its target, never read through.
        (i, OnDisk::Link(target)) => {
            let same = matches!(i, Some(Indexed::Link(t)) if t == target);
            return Some(change(kind_of(i.is_some(), same), 0, 0, false, true, None));
        }
        (Some(Indexed::Link(_)), OnDisk::Missing) => {
            return Some(change(ChangeKind::Deleted, 0, 0, false, true, None));
        }
        // Too big to read on either side: by size alone.
        (i, OnDisk::Big(size)) => {
            let same = matches!(i, Some(Indexed::Big(s)) if s == size);
            return Some(change(
                kind_of(i.is_some(), same),
                0,
                0,
                true,
                false,
                Some(*size),
            ));
        }
        (Some(Indexed::Big(size)), OnDisk::Missing) => {
            return Some(change(ChangeKind::Deleted, 0, 0, true, false, Some(*size)));
        }
        (Some(Indexed::Big(size)), OnDisk::Bytes(_)) => {
            return Some(change(ChangeKind::Modified, 0, 0, true, false, Some(*size)));
        }
        (None, OnDisk::Bytes(d)) => (b"", d, ChangeKind::Added),
        (Some(Indexed::Bytes(i)), OnDisk::Missing) => (i, b"", ChangeKind::Deleted),
        (Some(Indexed::Link(i)), OnDisk::Bytes(d)) => (i, d, ChangeKind::Modified),
        (Some(Indexed::Bytes(i)), OnDisk::Bytes(d)) => (i, d, kind_of(true, i == d)),
    };
    let binary = old.contains(&0) || new.contains(&0);
    let (add, del) = if binary || kind == ChangeKind::Clean {
        (0, 0)
    } else {
        counts(old, new)
    };
    Some(change(kind, add, del, binary, false, None))
}

fn counts(old: &[u8], new: &[u8]) -> (u32, u32) {
    let input = InternedInput::new(old, new);
    let diff = Diff::compute(Algorithm::Myers, &input);
    (diff.count_additions(), diff.count_removals())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dropping a watch waits for its thread, which may be reading a large
    /// workspace.
    #[test]
    fn a_scan_gives_up_when_the_watch_stops() {
        let dir = tempfile::tempdir().unwrap();
        gix::init(dir.path()).unwrap();
        std::fs::write(dir.path().join("new.txt"), "new").unwrap();
        assert_eq!(scan(dir.path()).len(), 1);
        assert!(scan_unless(dir.path(), &AtomicBool::new(true)).is_empty());
    }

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
