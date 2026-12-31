//! A view's machine calls, answered by the node (harness decision 0143):
//! `view.exec`, `view.read`, `view.write`, `view.list`, `view.watch` and
//! `view.unwatch`, `view.mkdir`, `view.rename`, `view.remove` and `view.trash` (checked as
//! a write, and kept inside the agent's folder `cwd`: never it, never `.git`,
//! never through a link out of it), `view.call` (decision 0151), which reaches the
//! extension's own process through [`ExtCalls`], and `view.fetch` (decision
//! 0155), a JSON surface's `http` feed, sent out through [`Fetch`].
//!
//! Every call names its extension and surface. The node reads that
//! extension's installed manifest ([`ManifestOf`]), checks the call with
//! [`orrery_policy::check_view_call`] and runs it only when allowed; a
//! refusal is a reply with `refused: { why, fix }` and nothing runs.
//!
//! # Limits
//!
//! - `exec` returns when the program ends; it is not a terminal. stdout and
//!   stderr together are kept up to 4 MiB, the rest read and dropped
//!   (`truncated: true`). Its standard input is empty.
//! - `read` answers UTF-8 text up to 4 MiB; anything else is refused.
//! - `image` answers a png, jpeg, gif, webp or svg up to 5 MiB, in base64: its
//!   name and its first bytes must agree; anything else is refused. An svg is
//!   sent as it is: the app draws it (no script runs).
//! - `mkdir`, `rename` and `remove` check their paths, then act: a link made
//!   in between is not caught. A folder deleted half-way (a file held open)
//!   stays half-deleted, with the error.
//! - `trash` moves to the system's Recycle Bin or Trash; where there is none
//!   (a network drive, a system without one) it fails and deletes nothing.
//! - Every path is checked twice: as written, then where it really is (links
//!   and `..` resolved). A link inside a grant that points out of it is
//!   refused; a link to nothing is refused. The check and the open are two
//!   steps: a link swapped in between is not caught.
//! - A watch says *that* something under its path changed, not what. It
//!   sends at most one `view.changed` every 200 ms, `paths` naming every path
//!   changed in that window (`path`: the one path, or the watched path when
//!   there are several). Past 1000 paths, or when the connection fell 256
//!   frames behind, it names the watched path: the view reads it all again.
//!   A watch ends with its connection.
//! - Changes inside `node_modules`, `target` and `.git/objects` under a
//!   watched folder are never reported (the folder itself appearing or going
//!   is). Folders are still watched recursively: a large tree costs the
//!   node's file-watch handles.
//! - One extension holds at most 32 watches on one connection.
//! - A `call` waits for its method's answer, up to the call's ceiling.
//! - `fetch` is a GET of JSON-ish text up to 4 MiB, `https` to a public host
//!   or `http` to `localhost`, never to the node's own port. A host is resolved and refused when any
//!   address is private; the request then dials by name, so DNS rebinding in
//!   between is not caught. A URL or header still holding `${…}` is refused:
//!   the node places no credential yet.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use orrery_ext_api::ExtensionManifest;
use orrery_policy::{ViewAccess, ViewCall, check_view_call};
use orrery_proto::view::{Refused, VIEW_CAP_BYTES, VIEW_IMAGE_CAP_BYTES, ViewRequest};
use serde_json::{Value, json};

use crate::node::Push;

/// The most watches one extension holds on one connection.
pub const WATCHES_CAP: usize = 32;

/// A watch sends at most one `view.changed` a window this long, naming every path changed in it.
pub const WATCH_BATCH: std::time::Duration = std::time::Duration::from_millis(200);

/// The most paths one `view.changed` names; past it, the frame names the watched path only (read it all again).
const WATCH_PATHS_CAP: usize = 1000;

/// Folders whose insides a watch never reports: a build's or a package manager's output and git's object store.
/// The folder itself appearing or going is still reported.
const WATCH_IGNORED: [&str; 2] = ["node_modules", "target"];

/// The installed manifest of an extension, by id, or why there is none (in
/// words that say how to install or link it).
pub type ManifestOf = Arc<dyn Fn(&str) -> Result<ExtensionManifest, String> + Send + Sync>;

/// What a `view.call`'s answer is on its way as.
pub type CallFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + Send + 'a>>;

/// What reaches an extension's own process for `view.call` (decision 0151):
/// the composition root's, starting the process when it is not running.
pub trait ExtCalls: Send + Sync {
    /// Call `method` with `params` on `manifest`'s process, for `surface`.
    /// Policy has allowed it already. `workspaces` are what `"workspace"` in
    /// its `[requires]` means while the method runs.
    fn call<'a>(
        &'a self,
        manifest: &'a ExtensionManifest,
        surface: &'a str,
        method: &'a str,
        params: Value,
        workspaces: &'a [PathBuf],
    ) -> CallFuture<'a>;
}

/// What a `view.fetch` GET goes out through: the node's network transport.
pub trait Fetch: Send + Sync {
    /// GET `url` with `headers`, keeping at most `ceiling` bytes of the body.
    /// Answers `{ status, text, truncated }`. Policy has allowed it already.
    fn get<'a>(
        &'a self,
        url: &'a str,
        headers: &'a std::collections::BTreeMap<String, String>,
        ceiling: u64,
    ) -> CallFuture<'a>;
}

/// Why a view call did not run.
#[derive(Debug)]
pub enum ViewFailure {
    /// It could not: a malformed call, a missing file, a program that would
    /// not start.
    Error(String),
    /// The path it names is not there: its reply carries the code [`crate::reply::MISSING`].
    Missing(String),
    /// Policy refused it.
    Refused(Refused),
}

impl ViewFailure {
    /// `why` for an `io` error: [`Self::Missing`] when the file system said not found, else [`Self::Error`].
    fn io(e: &std::io::Error, why: String) -> Self {
        if e.kind() == std::io::ErrorKind::NotFound {
            Self::Missing(why)
        } else {
            Self::Error(why)
        }
    }
}

impl From<String> for ViewFailure {
    fn from(why: String) -> Self {
        Self::Error(why)
    }
}

impl From<Refused> for ViewFailure {
    fn from(refused: Refused) -> Self {
        Self::Refused(refused)
    }
}

/// The paths one watch event tells the view changed. An error (the system dropped events) or an earlier lost
/// frame (`lost`) adds `root`, the watched path itself: everything under it may have changed. A read is not a
/// change: a view reading what it watches would loop.
fn changed_paths(
    event: notify::Result<notify::Event>,
    root: &str,
    lost: &std::sync::atomic::AtomicBool,
) -> Vec<String> {
    let mut out = match event {
        Ok(e) if matches!(e.kind, notify::EventKind::Access(_)) => return Vec::new(),
        Ok(e) => {
            let rescan = e.need_rescan();
            let mut paths: Vec<String> = e
                .paths
                .iter()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .collect();
            if rescan {
                paths.push(root.to_owned());
            }
            paths
        }
        Err(_) => vec![root.to_owned()],
    };
    if lost.swap(false, Ordering::Relaxed) && !out.iter().any(|p| p == root) {
        out.push(root.to_owned());
    }
    out
}

/// Whether `path` (slashed, as [`changed_paths`] gives it) is inside a folder no watch reports: under
/// `node_modules`, `target` or `.git/objects` below `root`. The watched path itself is never ignored.
fn ignored(root: &str, path: &str) -> bool {
    let Some(rel) = path
        .strip_prefix(root.trim_end_matches('/'))
        .and_then(|r| r.strip_prefix('/'))
    else {
        return false;
    };
    // The last part is the entry itself: `node_modules` made or deleted is still a change.
    let mut folders: Vec<&str> = rel.split('/').collect();
    folders.pop();
    let named = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    folders
        .iter()
        .any(|f| WATCH_IGNORED.iter().any(|i| named(f, i)))
        || folders
            .windows(2)
            .any(|w| named(w[0], ".git") && named(w[1], "objects"))
}

/// One batch's `view.changed`: `paths` every path changed in the window; `path`, which views from before
/// `paths` read, the one path, or the watched path `root` when there are several (read it all again).
fn changed_frame(watch: &str, root: &str, paths: BTreeSet<String>) -> Value {
    let paths: Vec<String> = paths.into_iter().collect();
    let path = if paths.len() == 1 {
        paths[0].clone()
    } else {
        root.to_owned()
    };
    json!({ "t": "view.changed", "watch": watch, "path": path, "paths": paths })
}

/// One open watch.
struct Watch {
    /// The extension that holds it.
    ext: String,
    /// Its connection's push: which connection holds it.
    push: Push,
    _watcher: notify::RecommendedWatcher,
}

/// The node's view calls and the watches they hold.
pub struct Views {
    manifest_of: ManifestOf,
    calls: Option<Arc<dyn ExtCalls>>,
    fetch: Option<Arc<dyn Fetch>>,
    /// Watch id → the watch.
    watches: Mutex<HashMap<String, Watch>>,
    next: AtomicU64,
    /// The port the node's own HTTP listener is on: a `view.fetch` never reaches it.
    own_port: Mutex<Option<u16>>,
}

impl std::fmt::Debug for Views {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Views").finish_non_exhaustive()
    }
}

impl Views {
    /// View calls checked against the manifests `manifest_of` finds.
    #[must_use]
    pub fn new(manifest_of: ManifestOf) -> Self {
        Self {
            manifest_of,
            calls: None,
            fetch: None,
            watches: Mutex::new(HashMap::new()),
            next: AtomicU64::new(0),
            own_port: Mutex::new(None),
        }
    }

    /// The node's HTTP listener is on `addr`: a `view.fetch` to `localhost` on its port is refused, so a view
    /// cannot read the node's own `/events` or `/control` with the node's standing. Call it once the listener
    /// is bound (a `:0` listen knows its port only then).
    pub fn listening_on(&self, addr: std::net::SocketAddr) {
        *self.own_port.lock().expect("own port") = Some(addr.port());
    }

    /// Answer `view.call` through `calls`. Without it, every call is refused
    /// with why.
    #[must_use]
    pub fn with_calls(mut self, calls: Arc<dyn ExtCalls>) -> Self {
        self.calls = Some(calls);
        self
    }

    /// Answer `view.fetch` through `fetch`. Without it, every fetch is
    /// refused with why.
    #[must_use]
    pub fn with_fetch(mut self, fetch: Arc<dyn Fetch>) -> Self {
        self.fetch = Some(fetch);
        self
    }

    /// How many watches are open.
    #[must_use]
    pub fn watching(&self) -> usize {
        self.watches.lock().expect("watches").len()
    }

    /// Answer one `view.*` call. `workspaces` are the folders `"workspace"`
    /// in `[requires]` means; `push` is the connection's, for `view.watch`.
    ///
    /// # Errors
    ///
    /// [`ViewFailure`]: what went wrong, or policy's refusal.
    pub async fn answer(
        self: &Arc<Self>,
        raw: &Value,
        workspaces: &[PathBuf],
        push: Option<&Push>,
    ) -> Result<Value, ViewFailure> {
        let t = raw.get("t").and_then(Value::as_str).unwrap_or_default();
        // The app shell's Go to (no extension, so no `[requires]`): only a folder an agent works in.
        if t == VIEW_FILES {
            let folder = raw
                .get("folder")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let folder = Path::new(folder);
            if !workspaces.iter().any(|w| same_folder(w, folder)) {
                return Err(Refused::new(
                    format!(
                        "`{}` is not a folder an agent works in on this machine",
                        folder.display()
                    ),
                    "start an agent in that folder, then go to its files",
                )
                .into());
            }
            return Ok(files(folder).await?);
        }
        let request: ViewRequest = serde_json::from_value(raw.clone()).map_err(|e| {
            format!("{t}: {e}; every view call names its `ext` and `surface`, which the app's host fills in")
        })?;
        let (ext, surface) = request.origin();
        let manifest = (self.manifest_of)(ext)?;
        let check = |access: ViewAccess<'_>| {
            check_view_call(
                &manifest,
                &ViewCall {
                    surface,
                    access,
                    workspaces,
                },
            )
        };
        // The workspaces as written and as they are on disk: a real path is checked against both.
        let takes_no_path = matches!(
            request,
            ViewRequest::Exec { .. }
                | ViewRequest::Call { .. }
                | ViewRequest::Fetch { .. }
                | ViewRequest::Unwatch { .. }
        );
        let mut real_workspaces = workspaces.to_vec();
        if !takes_no_path {
            real_workspaces.extend(workspaces.iter().filter_map(|w| on_disk(w, true).ok()));
        }
        // A path's real place (every link and `..` resolved) is what the grant must cover, after the path as
        // written: a link inside a workspace that points out of it is refused.
        let check_real = |real: &Path, write: bool| {
            let access = if write {
                ViewAccess::Write(real)
            } else {
                ViewAccess::Read(real)
            };
            check_view_call(
                &manifest,
                &ViewCall {
                    surface,
                    access,
                    workspaces: &real_workspaces,
                },
            )
        };
        // shortcut: checked, then opened by path; a link swapped in between is not caught, upgrade to
        // openat-style handles if a view ever races its own folder.
        let reach = |path: &Path, write: bool| -> Result<PathBuf, ViewFailure> {
            check(if write {
                ViewAccess::Write(path)
            } else {
                ViewAccess::Read(path)
            })?;
            let real = on_disk(path, true).map_err(|e| {
                ViewFailure::io(&e, format!("could not reach `{}`: {e}; check it exists and so does every folder above it", path.display()))
            })?;
            check_real(&real, write)?;
            Ok(real)
        };
        match &request {
            ViewRequest::Exec { cmd, args, cwd, .. } => {
                check(ViewAccess::Spawn { cmd, args })?;
                orrery_policy::view::check_exec_cwd(
                    &manifest,
                    cwd.as_deref().map(Path::new),
                    workspaces,
                )?;
                exec(cmd, args, cwd.as_deref().map(Path::new)).await
            }
            ViewRequest::Read {
                path, from, cwd, ..
            } => {
                let path = reach(&resolve(path, cwd.as_deref())?, false)?;
                match from {
                    Some(from) => read_part(&path, *from).await,
                    None => read(&path).await,
                }
            }
            ViewRequest::Image { path, cwd, .. } => {
                let path = reach(&resolve(path, cwd.as_deref())?, false)?;
                image(&path).await
            }
            ViewRequest::Write {
                path, text, cwd, ..
            } => {
                let path = reach(&resolve(path, cwd.as_deref())?, true)?;
                if let Some(why) = not_utf8(&path).await {
                    return Err(why.into());
                }
                tokio::fs::write(&path, text).await.map_err(|e| {
                    format!(
                        "could not write `{}`: {e}; check its folder exists",
                        path.display()
                    )
                })?;
                Ok(json!({}))
            }
            ViewRequest::Mkdir { path, cwd, .. } => {
                let path = resolve(path, Some(cwd))?;
                check(ViewAccess::Write(&path))?;
                let path = in_folder(Path::new(cwd), &path)?;
                check_real(&path, true)?;
                tokio::fs::create_dir(&path).await.map_err(|e| {
                    format!(
                        "could not make `{}`: {e}; check its folder exists and the name is free",
                        path.display()
                    )
                })?;
                Ok(json!({}))
            }
            ViewRequest::Rename { from, to, cwd, .. } => {
                let (from, to) = (resolve(from, Some(cwd))?, resolve(to, Some(cwd))?);
                check(ViewAccess::Write(&from))?;
                check(ViewAccess::Write(&to))?;
                let (from, to) = (
                    in_folder(Path::new(cwd), &from)?,
                    in_folder(Path::new(cwd), &to)?,
                );
                check_real(&from, true)?;
                check_real(&to, true)?;
                // A rename over an existing file replaces it on Unix: never.
                if std::fs::symlink_metadata(&to).is_ok() && !same_entry(&from, &to) {
                    return Err(
                        format!("`{}` is already there: pick another name", to.display()).into(),
                    );
                }
                tokio::fs::rename(&from, &to).await.map_err(|e| {
                    format!(
                        "could not rename `{}`: {e}; check it exists and nothing holds it open",
                        from.display()
                    )
                })?;
                Ok(json!({}))
            }
            ViewRequest::Remove { path, cwd, .. } | ViewRequest::Trash { path, cwd, .. } => {
                let path = resolve(path, Some(cwd))?;
                check(ViewAccess::Write(&path))?;
                let path = in_folder(Path::new(cwd), &path)?;
                check_real(&path, true)?;
                if matches!(request, ViewRequest::Trash { .. }) {
                    to_trash(path).await?;
                } else {
                    remove(&path).await?;
                }
                Ok(json!({}))
            }
            ViewRequest::List { path, cwd, .. } => {
                let path = reach(&resolve(path, cwd.as_deref())?, false)?;
                list(&path).await
            }
            ViewRequest::Watch { path, cwd, .. } => {
                let path = resolve(path, cwd.as_deref())?;
                // Checked at its real place, watched as written: the changes it names keep the view's spelling.
                reach(&path, false)?;
                let push = push.ok_or_else(|| {
                    "view.watch streams `view.changed` frames: send it over the node's pipe or WebSocket, not `POST /control`".to_owned()
                })?;
                self.watch(ext, &path, push.clone())
            }
            ViewRequest::Call { method, params, .. } => {
                check(ViewAccess::Call { method })?;
                let calls = self.calls.as_ref().ok_or_else(|| {
                    "this listener runs no extension processes, so `view.call` has nothing to reach: connect to the node (`orrery node up`)".to_owned()
                })?;
                Ok(calls
                    .call(&manifest, surface, method, params.clone(), workspaces)
                    .await?)
            }
            ViewRequest::Fetch { url, headers, .. } => {
                let own = *self.own_port.lock().expect("own port");
                if orrery_proto::mods::is_local_url(url) && own.is_some() && url_port(url) == own {
                    return Err(Refused::new(
                        format!("`{url}` is this node's own listener: a view may not reach the node through it"),
                        "fetch from another local service, or ask the node through a `view.*` call",
                    )
                    .into());
                }
                check(ViewAccess::Net { url })?;
                if let Some(why) = orrery_proto::mods::url_problem(url) {
                    return Err(format!("`{url}` is refused: {why}").into());
                }
                if url.contains("${") || headers.values().any(|v| v.contains("${")) {
                    return Err("a feed that sends a credential (`${/creds/…}`) runs in an Orrery tab only: the node does not place credentials yet".to_owned().into());
                }
                if !orrery_proto::mods::is_local_url(url) {
                    let host = orrery_proto::mods::url_host(url).unwrap_or_default();
                    let addrs = tokio::net::lookup_host((host, 443)).await.map_err(|e| {
                        format!("`{host}` does not resolve ({e}): check the URL, or the network")
                    })?;
                    orrery_proto::mods::resolved_public(host, addrs.map(|a| a.ip()))?;
                }
                let fetch = self.fetch.as_ref().ok_or_else(|| {
                    "this listener has no network transport, so `view.fetch` cannot run: connect to the node (`orrery node up`)".to_owned()
                })?;
                Ok(fetch.get(url, headers, VIEW_CAP_BYTES as u64).await?)
            }
            ViewRequest::Unwatch { watch, .. } => {
                let mut watches = self.watches.lock().expect("watches");
                match watches.get(watch) {
                    Some(w) if w.ext == ext => {
                        watches.remove(watch);
                        Ok(json!({}))
                    }
                    _ => Err(format!(
                        "`{ext}` holds no watch `{watch}`; `view.watch` answers the id to stop"
                    )
                    .into()),
                }
            }
            _ => Err(format!("`{t}` is not a view call this node knows; update Orrery").into()),
        }
    }

    fn watch(self: &Arc<Self>, ext: &str, path: &Path, push: Push) -> Result<Value, ViewFailure> {
        use notify::Watcher as _;
        let held = self
            .watches
            .lock()
            .expect("watches")
            .values()
            .filter(|w| w.ext == ext && w.push.same_channel(&push))
            .count();
        if held >= WATCHES_CAP {
            return Err(format!(
                "`{ext}` holds {held} watches on this connection, the most one extension may: `view.unwatch` one it no longer needs (one watch on a folder covers everything under it)"
            )
            .into());
        }
        let id = format!("w-{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let root = path.to_string_lossy().replace('\\', "/");
        // Changes were lost (the system's queue overflowed in a build, or the connection was full): the next
        // frame that goes out also names the watched path itself, so the view reads it all again.
        let lost = Arc::new(AtomicBool::new(false));
        // What changed since the last frame, and the wake for the task that sends it (below).
        let pending = Arc::new(Mutex::new(BTreeSet::<String>::new()));
        let wake = Arc::new(tokio::sync::Notify::new());
        let (seen, rung, gone_lost, watched) = (
            Arc::clone(&pending),
            Arc::clone(&wake),
            Arc::clone(&lost),
            root.clone(),
        );
        // shortcut: a recursive watch still holds the system's handles under ignored folders (`node_modules`,
        // `target`); only their events are dropped. Upgrade to a per-folder watch if handles run out on Linux.
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                let paths = changed_paths(event, &watched, &gone_lost);
                let mut set = seen.lock().expect("pending");
                let before = set.len();
                set.extend(paths.into_iter().filter(|p| !ignored(&watched, p)));
                if set.len() > WATCH_PATHS_CAP {
                    set.clear();
                    set.insert(watched.clone());
                }
                if set.len() != before {
                    rung.notify_one();
                }
            })
            .map_err(|e| format!("could not watch `{}`: {e}", path.display()))?;
        let why = |e: &dyn std::fmt::Display| {
            format!(
                "could not watch `{}`: {e}; check it exists on the node's machine",
                path.display()
            )
        };
        // Asked first: notify on Windows says a missing path in words only, never by kind.
        let meta = std::fs::metadata(path).map_err(|e| ViewFailure::io(&e, why(&e)))?;
        let mode = if meta.is_dir() {
            notify::RecursiveMode::Recursive
        } else {
            notify::RecursiveMode::NonRecursive
        };
        watcher.watch(path, mode).map_err(|e| match &e.kind {
            notify::ErrorKind::PathNotFound => ViewFailure::Missing(why(&e)),
            notify::ErrorKind::Io(io) => ViewFailure::io(io, why(&e)),
            _ => ViewFailure::Error(why(&e)),
        })?;
        self.watches.lock().expect("watches").insert(
            id.clone(),
            Watch {
                ext: ext.to_owned(),
                push: push.clone(),
                _watcher: watcher,
            },
        );
        // One frame a window, every path changed in it; the watch ends with its connection.
        let views = Arc::clone(self);
        let named = id.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = push.closed() => break,
                    () = wake.notified() => {}
                }
                tokio::time::sleep(WATCH_BATCH).await;
                let paths = std::mem::take(&mut *pending.lock().expect("pending"));
                // shortcut: a batch lost while nothing else changes waits for the next change (or the view's own
                // refresh); upgrade to a retry timer if that shows.
                if !paths.is_empty() && push.try_send(changed_frame(&named, &root, paths)).is_err()
                {
                    lost.store(true, Ordering::Relaxed);
                }
            }
            views.watches.lock().expect("watches").remove(&named);
        });
        Ok(json!({ "watch": id }))
    }
}

/// `path`, made absolute against `cwd` when it is relative.
fn resolve(path: &str, cwd: Option<&str>) -> Result<PathBuf, String> {
    let p = Path::new(path);
    if p.is_absolute() {
        return Ok(p.to_path_buf());
    }
    match cwd {
        Some(cwd) => Ok(Path::new(cwd).join(p)),
        None => Err(format!(
            "`{path}` is relative and the call names no `cwd`: name an absolute path, or pass `cwd`"
        )),
    }
}

/// `path` as it is changed: inside `folder` (the agent's), never `folder` itself nor anything in a `.git`.
/// Its parent is resolved on disk, so a link in the way that points out of `folder` is refused; its last
/// part is kept as written, so a link there is the link, never what it points to.
fn in_folder(folder: &Path, path: &Path) -> Result<PathBuf, Refused> {
    let fix = format!("change only what is inside {}", folder.display());
    let refuse = |why: String| Refused::new(why, fix.clone());
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(refuse(format!("`{}` names `..`", path.display())));
    }
    let root = on_disk(folder, true).map_err(|e| {
        Refused::new(
            format!(
                "the agent's folder `{}` cannot be read: {e}",
                folder.display()
            ),
            "check the folder exists on the agent's machine",
        )
    })?;
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(refuse(format!(
            "`{}` is the agent's folder or above it",
            path.display()
        )));
    };
    // The folder it goes in must be there: `on_disk` alone would accept a missing last part.
    let parent = std::fs::canonicalize(parent).map(plain).map_err(|e| {
        Refused::new(
            format!("`{}` cannot be reached: {e}", parent.display()),
            "check the folder it goes in exists, then try again",
        )
    })?;
    let Ok(rel) = parent.strip_prefix(&root) else {
        let why = if on_disk(path, true).is_ok_and(|p| p == root) {
            "is the agent's folder itself"
        } else {
            "is outside the agent's folder"
        };
        return Err(refuse(format!("`{}` {why}", path.display())));
    };
    let git = |s: &std::ffi::OsStr| s.to_string_lossy().eq_ignore_ascii_case(".git");
    if rel.components().any(|c| git(c.as_os_str())) || git(name) {
        return Err(Refused::new(
            format!("`{}` is git's own data", path.display()),
            "change the repository with git, in the agent's terminal",
        ));
    }
    Ok(parent.join(name))
}

/// Where `path` really is: every link and `..` on its way resolved, and the path itself too when `follow` and it
/// exists (a read or a write goes through a link there); otherwise its folder resolved and its name kept. Written
/// without Windows' `\\?\`, so it compares with paths as people write them. Every path a view names goes
/// through here before policy sees it: a check on the text alone would follow a link out of the grant.
///
/// # Errors
///
/// The path's folder is not there, or the path is a link to nothing (writing through it would make the file
/// wherever it points).
fn on_disk(path: &Path, follow: bool) -> std::io::Result<PathBuf> {
    if follow {
        match std::fs::canonicalize(path) {
            Ok(real) => return Ok(plain(real)),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            Err(_) if std::fs::symlink_metadata(path).is_ok() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "it is a link to something that is not there; remove the link or make what it points to",
                ));
            }
            Err(_) => {}
        }
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
            Ok(plain(std::fs::canonicalize(parent)?).join(name))
        }
        _ => std::fs::canonicalize(path).map(plain),
    }
}

/// `path` without Windows' verbatim prefix (`\\?\C:\…` → `C:\…`, `\\?\UNC\h\s` → `\\h\s`); as it is elsewhere.
fn plain(path: PathBuf) -> PathBuf {
    if cfg!(windows)
        && let Some(s) = path.to_str()
    {
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\")
            && rest.as_bytes().get(1) == Some(&b':')
        {
            return PathBuf::from(rest);
        }
    }
    path
}

/// The port `url` dials: the one it names, else its scheme's (`http` 80, `https` 443).
fn url_port(url: &str) -> Option<u16> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let port = match host.strip_prefix('[') {
        Some(v6) => v6.split_once(']')?.1.strip_prefix(':'),
        None => host.split_once(':').map(|(_, p)| p),
    };
    match port {
        Some(p) => p.parse().ok(),
        None if scheme.eq_ignore_ascii_case("https") => Some(443),
        None if scheme.eq_ignore_ascii_case("http") => Some(80),
        None => None,
    }
}

/// The app shell's `view.files { folder }`: the files under an agent's folder, as `files` answers.
pub const VIEW_FILES: &str = "view.files";

/// The most paths `files` answers.
pub const FILES_CAP: usize = 20_000;

/// Whether `a` and `b` are one folder (either slash; any case on Windows; a trailing slash ignored).
#[must_use]
pub fn same_folder(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/').to_owned();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    !norm(b).is_empty() && norm(a) == norm(b)
}

/// The files under `folder`, `{ paths, capped }`: `rg --files` (it skips what `.gitignore` names), else
/// `git ls-files`; paths relative to `folder` with `/`, at most [`FILES_CAP`], each tool given 10 s.
///
/// # Errors
///
/// A folder that is not there, neither tool found, or a tool that failed or took too long: each with what to do.
pub async fn files(folder: &Path) -> Result<Value, String> {
    if !folder.is_dir() {
        return Err(format!(
            "`{}` is not a folder on this machine: check the agent's folder still exists",
            folder.display()
        ));
    }
    let run = |cmd: &'static str, args: &'static [&'static str]| async move {
        let mut c = orrery_ext_api::proc::tokio_command(cmd);
        c.args(args)
            .current_dir(folder)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        let mut child = c.spawn()?;
        let budget = AtomicUsize::new(VIEW_CAP_BYTES);
        let read = async {
            let (out, cut) = capped(child.stdout.take(), &budget).await;
            (out, cut, child.wait().await)
        };
        match tokio::time::timeout(std::time::Duration::from_secs(10), read).await {
            Ok((out, cut, status)) => Ok((out, cut, status?.code())),
            Err(_) => Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("`{cmd}` took more than 10 s"),
            )),
        }
    };
    let found = match run("rg", &["--files", "--no-messages"]).await {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            run(
                "git",
                &[
                    "--no-optional-locks",
                    "ls-files",
                    "--cached",
                    "--others",
                    "--exclude-standard",
                ],
            )
            .await
        }
        other => other,
    };
    match found {
        // rg answers 1 for a folder with no file, and 2 when some could not be read: what it found stands.
        Ok((out, cut, Some(0..=2))) => Ok(files_answer(&String::from_utf8_lossy(&out), cut)),
        Ok((_, _, code)) => Err(format!(
            "listing `{}` failed (exit {code:?}): is it a git repository? install ripgrep (rg) to list any folder",
            folder.display()
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err("neither ripgrep (rg) nor git is installed on this machine: install ripgrep, then try again".to_owned())
        }
        Err(e) => Err(format!("could not list `{}`: {e}; try again, or narrow the folder", folder.display())),
    }
}

/// One path per line, as rg or git writes them, into `{ paths, capped }`: `/` separators, no `./`, sorted,
/// at most [`FILES_CAP`]. `cut`: the output itself was cut.
fn files_answer(stdout: &str, cut: bool) -> Value {
    let mut paths: Vec<String> = stdout
        .lines()
        .map(|l| l.trim_end_matches('\r').replace('\\', "/"))
        .map(|l| l.strip_prefix("./").map(str::to_owned).unwrap_or(l))
        .filter(|l| !l.is_empty())
        .collect();
    // A cut output's last line may be half a path.
    if cut {
        paths.pop();
    }
    paths.sort();
    let capped = cut || paths.len() > FILES_CAP;
    paths.truncate(FILES_CAP);
    json!({ "paths": paths, "capped": capped })
}

/// `from` and `to` are one entry spelt in another case (a case-only rename, on Windows).
fn same_entry(from: &Path, to: &Path) -> bool {
    cfg!(windows) && from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase()
}

/// A file or a link removed alone; a folder with all it holds, never through a link in it.
async fn remove(path: &Path) -> Result<(), String> {
    let shown = path.display();
    let meta = tokio::fs::symlink_metadata(path)
        .await
        .map_err(|e| format!("could not delete `{shown}`: {e}; check it is still there"))?;
    let t = meta.file_type();
    let done = if t.is_symlink() {
        // A link to a folder is a folder entry on Windows; either way only the link goes.
        match tokio::fs::remove_file(path).await {
            Err(_) => tokio::fs::remove_dir(path).await,
            ok => ok,
        }
    } else if t.is_dir() {
        // std's remove_dir_all removes links it meets, never what they point to.
        tokio::fs::remove_dir_all(path).await
    } else {
        tokio::fs::remove_file(path).await
    };
    done.map_err(|e| {
        format!("could not delete `{shown}`: {e}; close what holds it open, then try again")
    })
}

/// `path` moved to the system's Recycle Bin or Trash (a link alone, never what it points to). A system or a drive
/// with no trash, or a file too large for it, fails: nothing is deleted, and the view may ask to delete for good.
async fn to_trash(path: PathBuf) -> Result<(), String> {
    let shown = path.display().to_string();
    tokio::task::spawn_blocking(move || trash::delete(&path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("could not move `{shown}` to the trash: {e}; delete it permanently instead, or close what holds it open"))
}

async fn exec(cmd: &str, args: &[String], cwd: Option<&Path>) -> Result<Value, ViewFailure> {
    // Opens no console (a detached node has none), and takes no program from `cwd`.
    let mut command = orrery_ext_api::proc::tokio_command(cmd);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    if let Some(cwd) = cwd {
        if !cwd.is_dir() {
            return Err(format!(
                "`{}` is not a folder on the node's machine: pass an existing `cwd`",
                cwd.display()
            )
            .into());
        }
        command.current_dir(cwd);
    }
    let mut child = command.spawn().map_err(|e| {
        format!("could not run `{cmd}`: {e}; check it is installed and on the PATH of the node's machine")
    })?;
    let budget = AtomicUsize::new(VIEW_CAP_BYTES);
    let ((stdout, cut_out), (stderr, cut_err)) = tokio::join!(
        capped(child.stdout.take(), &budget),
        capped(child.stderr.take(), &budget)
    );
    let status = child
        .wait()
        .await
        .map_err(|e| format!("`{cmd}` could not be waited for: {e}"))?;
    Ok(json!({
        "code": status.code(),
        "stdout": String::from_utf8_lossy(&stdout),
        "stderr": String::from_utf8_lossy(&stderr),
        "truncated": cut_out || cut_err,
    }))
}

/// Everything `stream` says, kept while `budget` lasts and read to its end
/// either way (a program blocked on a full pipe never ends). True when cut.
async fn capped<R: tokio::io::AsyncRead + Unpin>(
    stream: Option<R>,
    budget: &AtomicUsize,
) -> (Vec<u8>, bool) {
    use tokio::io::AsyncReadExt as _;
    let Some(mut stream) = stream else {
        return (Vec::new(), false);
    };
    let (mut kept, mut cut, mut buf) = (Vec::new(), false, vec![0u8; 16 * 1024]);
    loop {
        let n = match stream.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let left = budget
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                Some(left.saturating_sub(n))
            })
            .unwrap_or(0);
        let take = left.min(n);
        kept.extend_from_slice(&buf[..take]);
        cut |= take < n;
    }
    (kept, cut)
}

async fn read(path: &Path) -> Result<Value, ViewFailure> {
    let shown = path.display();
    let meta = tokio::fs::metadata(path).await.map_err(|e| {
        ViewFailure::io(
            &e,
            format!("could not read `{shown}`: {e}; check it exists"),
        )
    })?;
    a_file(&meta, path)?;
    if meta.len() > VIEW_CAP_BYTES as u64 {
        return Err(format!(
            "`{shown}` is {} bytes, more than a view reads (4 MiB): open it in a terminal",
            meta.len()
        )
        .into());
    }
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|e| format!("could not read `{shown}`: {e}"))?;
    // Another encoding is still shown (bad bytes as U+FFFD), marked `lossy` so the view keeps it read-only.
    Ok(match String::from_utf8(bytes) {
        Ok(text) => json!({ "text": text }),
        Err(e) => json!({ "text": String::from_utf8_lossy(e.as_bytes()), "lossy": true }),
    })
}

/// Asked before the file is opened: a pipe or a device may never answer, or never end.
fn a_file(meta: &std::fs::Metadata, path: &Path) -> Result<(), ViewFailure> {
    if meta.is_file() {
        return Ok(());
    }
    let shown = path.display();
    Err(
        format!("`{shown}` is a folder, a pipe or a device, not a file: open it in a terminal")
            .into(),
    )
}

/// `view.read` with `from`: the part that starts there, found by seeking. It ends after its last line end, or at a
/// whole character when it holds none, so the parts read one after the other join to the file.
async fn read_part(path: &Path, from: u64) -> Result<Value, ViewFailure> {
    use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
    let shown = path.display();
    let failed = |e: std::io::Error| {
        ViewFailure::io(
            &e,
            format!("could not read `{shown}`: {e}; check it exists"),
        )
    };
    a_file(&tokio::fs::metadata(path).await.map_err(failed)?, path)?;
    let mut file = tokio::fs::File::open(path).await.map_err(failed)?;
    let meta = file.metadata().await.map_err(failed)?;
    let from = from.min(meta.len());
    // With the three bytes before it, which say whether it is in the middle of a character.
    let back = from.min(3);
    file.seek(std::io::SeekFrom::Start(from - back))
        .await
        .map_err(failed)?;
    let mut before = Vec::new();
    (&mut file)
        .take(back)
        .read_to_end(&mut before)
        .await
        .map_err(failed)?;
    let mut bytes = Vec::new();
    file.take(VIEW_CAP_BYTES as u64)
        .read_to_end(&mut bytes)
        .await
        .map_err(failed)?;
    bytes.truncate(fits(&bytes));
    if from + (bytes.len() as u64) < meta.len() {
        let line = bytes.iter().rposition(|b| *b == b'\n').map(|i| i + 1);
        bytes.truncate(line.unwrap_or_else(|| whole(&bytes)));
    }
    let to = from + bytes.len() as u64;
    // Asked for in the middle of a character: it starts at the next one.
    let cut = begun(&before, &bytes);
    bytes.drain(..cut);
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let (text, lossy) = match String::from_utf8(bytes) {
        Ok(text) => (text, false),
        Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), true),
    };
    let mut part = json!({ "text": text, "from": from + cut as u64, "to": to, "size": meta.len().max(to), "modified": modified });
    if lossy {
        part["lossy"] = json!(true);
    }
    Ok(part)
}

/// How many of `bytes` an answer has room for, written as JSON in a frame of 16 MiB: a control character takes six
/// bytes there, a byte that is not UTF-8 three.
fn fits(bytes: &[u8]) -> usize {
    let mut room = 3 * VIEW_CAP_BYTES;
    for (i, b) in bytes.iter().enumerate() {
        let takes = match b {
            b'\n' | b'\r' | b'\t' | b'"' | b'\\' => 2,
            0..=0x1F => 6,
            0x80.. => 3,
            _ => 1,
        };
        if takes > room {
            return i;
        }
        room -= takes;
    }
    bytes.len()
}

/// How many of the first `bytes` end a character begun in `before`, the bytes ahead of them. One that ends none is not
/// UTF-8 and stays.
fn begun(before: &[u8], bytes: &[u8]) -> usize {
    let Some(start) = before.iter().rposition(|b| b & 0xC0 != 0x80) else {
        return 0;
    };
    let mut one = before[start..].to_vec();
    for (i, b) in bytes.iter().take(3).enumerate() {
        one.push(*b);
        if std::str::from_utf8(&one).is_ok_and(|s| s.chars().count() == 1) {
            return i + 1;
        }
    }
    0
}

/// The length of `bytes` without a character cut at their end.
fn whole(bytes: &[u8]) -> usize {
    let tail = bytes.len().saturating_sub(3);
    match bytes[tail..].iter().rposition(|b| b & 0xC0 != 0x80) {
        Some(i)
            if std::str::from_utf8(&bytes[tail + i..]).is_err_and(|e| e.error_len().is_none()) =>
        {
            tail + i
        }
        _ => bytes.len(),
    }
}

/// `view.image`: `{ mime, base64 }` of an image whose name and first bytes agree, up to 5 MiB.
async fn image(path: &Path) -> Result<Value, ViewFailure> {
    let shown = path.display();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let named = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => {
            return Err(format!(
                "`{shown}` is not an image the preview shows: png, jpg, jpeg, gif, webp or svg"
            )
            .into());
        }
    };
    let meta = tokio::fs::metadata(path).await.map_err(|e| {
        ViewFailure::io(
            &e,
            format!("could not read `{shown}`: {e}; check it exists"),
        )
    })?;
    if meta.len() > VIEW_IMAGE_CAP_BYTES as u64 {
        return Err(format!(
            "`{shown}` is {} bytes, more than the preview shows (5 MiB): open it outside Orrery",
            meta.len()
        )
        .into());
    }
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|e| format!("could not read `{shown}`: {e}"))?;
    if image_type(&bytes) != Some(named) {
        return Err(format!(
            "`{shown}` is named .{ext} but does not hold a {ext} image: check the file"
        )
        .into());
    }
    use base64::Engine as _;
    Ok(json!({ "mime": named, "base64": base64::engine::general_purpose::STANDARD.encode(&bytes) }))
}

/// The image type `bytes` start as, if one `view.image` answers.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    // An svg is text: an XML declaration, a comment or a doctype may come before its `<svg`.
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
    let head = head.trim_start_matches('\u{FEFF}').trim_start();
    (head.starts_with('<') && head.contains("<svg")).then_some("image/svg+xml")
}

/// Why a write over `path` is refused: the file there is not UTF-8, and text from a view would re-encode it.
async fn not_utf8(path: &Path) -> Option<String> {
    let bytes = tokio::fs::read(path).await.ok()?;
    std::str::from_utf8(&bytes).is_err().then(|| {
        format!("Not UTF-8: `{}` is shown read-only so saving does not damage it; edit it in a program that keeps its encoding", path.display())
    })
}

async fn list(path: &Path) -> Result<Value, ViewFailure> {
    let shown = path.display();
    let mut dir = tokio::fs::read_dir(path).await.map_err(|e| {
        ViewFailure::io(
            &e,
            format!("could not list `{shown}`: {e}; check it is a folder"),
        )
    })?;
    let mut entries = Vec::new();
    while let Some(entry) = dir
        .next_entry()
        .await
        .map_err(|e| format!("could not list `{shown}`: {e}"))?
    {
        // A link (a junction, a symlinked folder) is what it points to; a broken one stays a file.
        let is_dir = match entry.file_type().await {
            Ok(t) if t.is_symlink() => tokio::fs::metadata(entry.path())
                .await
                .is_ok_and(|m| m.is_dir()),
            Ok(t) => t.is_dir(),
            Err(_) => false,
        };
        entries.push((entry.file_name().to_string_lossy().into_owned(), is_dir));
    }
    entries.sort();
    let entries: Vec<Value> = entries
        .into_iter()
        .map(|(name, dir)| json!({ "name": name, "dir": dir }))
        .collect();
    Ok(json!({ "entries": entries }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link_dir(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(target, link).is_ok();
        // Windows needs developer mode or an elevated user for a link: skip without one.
        #[cfg(windows)]
        return std::os::windows::fs::symlink_dir(target, link).is_ok();
    }

    #[test]
    fn lost_changes_name_the_watched_folder_once() {
        use std::sync::atomic::AtomicBool;
        let lost = AtomicBool::new(false);
        let event = |kind| Ok(notify::Event::new(kind).add_path(PathBuf::from("/r/a.txt")));
        let any = notify::EventKind::Any;
        assert_eq!(changed_paths(event(any), "/r", &lost), ["/r/a.txt"]);
        // A read is not a change.
        assert!(
            changed_paths(
                event(notify::EventKind::Access(notify::event::AccessKind::Any)),
                "/r",
                &lost
            )
            .is_empty()
        );
        // The system dropped events: everything under the folder may have changed.
        assert_eq!(
            changed_paths(Err(notify::Error::generic("overflow")), "/r", &lost),
            ["/r"]
        );
        assert_eq!(
            changed_paths(
                Ok(notify::Event::new(any).set_flag(notify::event::Flag::Rescan)),
                "/r",
                &lost
            ),
            ["/r"]
        );
        // A frame the connection refused: the next change brings the folder with it, once.
        lost.store(true, Ordering::Relaxed);
        assert_eq!(changed_paths(event(any), "/r", &lost), ["/r/a.txt", "/r"]);
        assert_eq!(changed_paths(event(any), "/r", &lost), ["/r/a.txt"]);
    }

    #[test]
    fn a_change_stays_inside_the_agents_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("work");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join(".git/objects")).unwrap();
        std::fs::create_dir_all(tmp.path().join("other")).unwrap();

        let ok = in_folder(&root, &root.join("src/new")).unwrap();
        assert!(ok.ends_with("new"));
        assert!(in_folder(&root, &root.join("a.txt")).is_ok());

        let why = |p: &Path| in_folder(&root, p).unwrap_err().why;
        assert!(why(&root).contains("the agent's folder itself"));
        assert!(why(&tmp.path().join("other/x")).contains("outside"));
        assert!(why(&root.join("src/../../other/x")).contains("`..`"));
        assert!(why(&root.join(".git")).contains("git's own data"));
        assert!(why(&root.join(".git/objects/x")).contains("git's own data"));
        assert!(why(&root.join(".GIT/HEAD")).contains("git's own data") || !cfg!(windows));
        assert!(why(&root.join("missing/x")).contains("cannot be reached"));
    }

    #[test]
    fn a_link_out_of_the_folder_is_refused_and_a_link_itself_is_the_link() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("work");
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), "x").unwrap();
        if !link_dir(&outside, &root.join("out")) {
            return;
        }
        assert!(
            in_folder(&root, &root.join("out/keep.txt"))
                .unwrap_err()
                .why
                .contains("outside")
        );
        // The link's own entry is inside: deleting it removes the link, never the folder it points to.
        let link = in_folder(&root, &root.join("out")).unwrap();
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(remove(&link))
            .unwrap();
        assert!(outside.join("keep.txt").exists());
    }

    #[test]
    fn files_are_relative_with_slashes_sorted_and_capped() {
        let v = files_answer("src\\b.rs\r\n./a.ts\n\nsrc/a.rs\n", false);
        assert_eq!(
            v,
            json!({ "paths": ["a.ts", "src/a.rs", "src/b.rs"], "capped": false })
        );
        let many: String = (0..FILES_CAP + 5).map(|i| format!("f{i:06}\n")).collect();
        let v = files_answer(&many, false);
        assert_eq!(v["paths"].as_array().unwrap().len(), FILES_CAP);
        assert_eq!(v["capped"], true);
        // A cut output drops its last, maybe half, line.
        assert_eq!(
            files_answer("a\nb\nhal", true),
            json!({ "paths": ["a", "b"], "capped": true })
        );
    }

    #[test]
    fn files_list_only_an_agents_folder() {
        assert!(same_folder(Path::new("C:\\w\\shop\\"), Path::new("C:/w/shop")) || !cfg!(windows));
        assert!(same_folder(Path::new("/w/shop/"), Path::new("/w/shop")));
        assert!(!same_folder(Path::new("/w/shop"), Path::new("/w")));
        assert!(!same_folder(Path::new("/w/shop"), Path::new("/w/shop/src")));
        assert!(!same_folder(Path::new(""), Path::new("")));
        let views = Arc::new(Views::new(Arc::new(|_: &str| Err("none".to_owned()))));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let r = rt.block_on(views.answer(
            &json!({ "t": VIEW_FILES, "folder": "/elsewhere" }),
            &[PathBuf::from("/w/shop")],
            None,
        ));
        assert!(matches!(r, Err(ViewFailure::Refused(_))));
    }

    #[test]
    fn a_case_only_rename_is_the_same_entry_on_windows() {
        assert_eq!(
            same_entry(Path::new("C:/w/a.ts"), Path::new("C:/w/A.ts")),
            cfg!(windows)
        );
        assert!(!same_entry(Path::new("C:/w/a.ts"), Path::new("C:/w/b.ts")));
    }

    #[test]
    fn the_new_calls_read_from_the_wire() {
        let r: ViewRequest = serde_json::from_value(json!({
            "t": "view.rename", "ext": "files", "surface": "tree", "from": "a", "to": "b", "cwd": "C:/w"
        }))
        .unwrap();
        assert_eq!(r.origin(), ("files", "tree"));
        let missing = serde_json::from_value::<ViewRequest>(
            json!({ "t": "view.mkdir", "ext": "files", "surface": "tree", "path": "a" }),
        );
        assert!(missing.is_err(), "the agent's folder is required");
    }

    /// Audit B18: `view.trash` is checked as `view.remove` is, before anything moves. Every case here is refused,
    /// so no test puts a file in this machine's real trash.
    #[test]
    fn a_trash_is_checked_as_a_delete_is() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("work");
        std::fs::create_dir_all(ws.join(".git")).unwrap();
        std::fs::write(ws.join("a.txt"), "a").unwrap();
        std::fs::write(tmp.path().join("outside.txt"), "o").unwrap();
        let rt = runtime();
        let ask = |views: &Arc<Views>, path: &Path| {
            let r = json!({ "t": "view.trash", "ext": "files", "surface": "file", "path": path.to_string_lossy(), "cwd": ws.to_string_lossy() });
            rt.block_on(views.answer(&r, std::slice::from_ref(&ws), None))
        };
        let writes = views_requiring("read = [\"workspace\"]\nwrite = [\"workspace\"]");
        let reads = views_requiring("read = [\"workspace\"]");
        assert!(ask(&reads, &ws.join("a.txt")).is_err(), "no write grant");
        assert!(ask(&writes, &ws).is_err(), "the agent's folder itself");
        assert!(ask(&writes, &ws.join(".git")).is_err(), "never .git");
        assert!(
            ask(&writes, &tmp.path().join("outside.txt")).is_err(),
            "outside the agent's folder"
        );
        assert!(
            ask(&writes, &ws.join("..").join("outside.txt")).is_err(),
            "a `..` out of it"
        );
        assert!(
            ws.join("a.txt").exists()
                && ws.join(".git").exists()
                && tmp.path().join("outside.txt").exists()
        );
        let r: ViewRequest = serde_json::from_value(json!({ "t": "view.trash", "ext": "files", "surface": "tree", "path": "a", "cwd": "C:/w" })).unwrap();
        assert_eq!(r.origin(), ("files", "tree"));
    }

    /// `view.image` for an extension with `[requires] read = ["workspace"]`, `ws` the node's workspaces.
    fn image_answer(path: &Path, ws: &Path) -> Result<Value, ViewFailure> {
        let manifest = ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"files\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[requires]\nread = [\"workspace\"]\n\n[surface.file]\nentry = \"views/file.tsx\"\n",
            "orrery.toml",
        )
        .unwrap();
        let views = Arc::new(Views::new(Arc::new(move |_: &str| Ok(manifest.clone()))));
        let request = json!({ "t": "view.image", "ext": "files", "surface": "file", "path": path.to_string_lossy() });
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(views.answer(&request, &[ws.to_path_buf()], None))
    }

    fn error(r: Result<Value, ViewFailure>) -> String {
        match r {
            Err(ViewFailure::Error(e)) => e,
            other => panic!("not an error: {other:?}"),
        }
    }

    #[test]
    fn an_image_is_known_by_its_first_bytes() {
        assert_eq!(image_type(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(image_type(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(image_type(b"GIF89a.."), Some("image/gif"));
        assert_eq!(image_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(
            image_type("\u{FEFF}<?xml version=\"1.0\"?>\n<svg xmlns=\"x\"/>".as_bytes()),
            Some("image/svg+xml")
        );
        assert_eq!(image_type(b"# not an image"), None);
        assert_eq!(image_type(b"<html><body/></html>"), None);
        assert_eq!(image_type(b""), None);
    }

    #[test]
    fn view_image_answers_base64_for_a_true_image_only() {
        let tmp = tempfile::tempdir().unwrap();
        let png = tmp.path().join("a.PNG");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\nxy").unwrap();
        let v = image_answer(&png, tmp.path()).unwrap();
        assert_eq!(
            v,
            json!({ "mime": "image/png", "base64": "iVBORw0KGgp4eQ==" })
        );
        // Named png, holding a gif: refused, as is a text file named as an image.
        let fake = tmp.path().join("b.png");
        std::fs::write(&fake, b"GIF89a..").unwrap();
        assert!(error(image_answer(&fake, tmp.path())).contains("does not hold a png image"));
        let text = tmp.path().join("c.jpg");
        std::fs::write(&text, "just text").unwrap();
        assert!(error(image_answer(&text, tmp.path())).contains("does not hold a jpg image"));
        // A text file by its name: refused before it is read.
        let md = tmp.path().join("readme.md");
        std::fs::write(&md, "# hi").unwrap();
        assert!(error(image_answer(&md, tmp.path())).contains("png, jpg, jpeg, gif, webp or svg"));
        assert!(
            matches!(image_answer(&tmp.path().join("gone.png"), tmp.path()), Err(ViewFailure::Missing(why)) if why.contains("check it exists"))
        );
    }

    #[test]
    fn view_image_refuses_over_the_cap_with_the_size() {
        let tmp = tempfile::tempdir().unwrap();
        let big = tmp.path().join("big.png");
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.resize(VIEW_IMAGE_CAP_BYTES + 1, 0);
        std::fs::write(&big, &bytes).unwrap();
        let why = error(image_answer(&big, tmp.path()));
        assert!(
            why.contains(&format!("{} bytes", VIEW_IMAGE_CAP_BYTES + 1)) && why.contains("5 MiB"),
            "{why}"
        );
    }

    /// Views over `files`, a surface `file`, with `requires` as its `[requires]` table body.
    fn views_requiring(requires: &str) -> Arc<Views> {
        let manifest = ExtensionManifest::from_toml_str(
            &format!("[extension]\napi = \"orrery-ext/2\"\nid = \"files\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[requires]\n{requires}\n\n[surface.file]\nentry = \"views/file.tsx\"\n"),
            "orrery.toml",
        )
        .unwrap();
        Arc::new(Views::new(Arc::new(move |_: &str| Ok(manifest.clone()))))
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    }

    /// S9: a path inside the workspace as written, outside it on disk (`..`, or a link), is refused for every
    /// call that takes a path.
    #[test]
    fn a_path_that_leaves_the_workspace_on_disk_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("work");
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(ws.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "s").unwrap();
        std::fs::write(ws.join("mine.txt"), "m").unwrap();
        let views = views_requiring("read = [\"workspace\"]\nwrite = [\"workspace\"]");
        let rt = runtime();
        let ask = |t: &str, path: &Path| {
            let (push, _rx) = tokio::sync::mpsc::channel(8);
            let r = json!({ "t": t, "ext": "files", "surface": "file", "path": path.to_string_lossy(), "text": "x" });
            rt.block_on(views.answer(&r, std::slice::from_ref(&ws), Some(&push)))
        };
        let refused = |r: Result<Value, ViewFailure>| matches!(r, Err(ViewFailure::Refused(_)));
        // Inside, as written and on disk: answered.
        assert_eq!(ask("view.read", &ws.join("mine.txt")).unwrap()["text"], "m");
        // `..` that climbs out: the text starts with the workspace, the file does not live there.
        let climbed = ws.join("sub").join("..").join("..").join("outside");
        assert!(refused(ask("view.read", &climbed.join("secret.txt"))));
        assert!(refused(ask("view.list", &climbed)));
        assert!(refused(ask("view.watch", &climbed)));
        assert!(refused(ask("view.write", &climbed.join("new.txt"))));
        assert!(!outside.join("new.txt").exists());
        // A link inside the workspace to a folder outside it.
        if link_dir(&outside, &ws.join("out")) {
            assert!(refused(ask(
                "view.read",
                &ws.join("out").join("secret.txt")
            )));
            assert!(refused(ask("view.list", &ws.join("out"))));
            assert!(refused(ask("view.watch", &ws.join("out"))));
            assert!(refused(ask("view.write", &ws.join("out").join("new.txt"))));
            assert!(!outside.join("new.txt").exists());
        }
    }

    /// The parts of `path`, each from the last one's `to`.
    fn parts(views: &Arc<Views>, ws: &Path, path: &Path) -> Vec<Value> {
        let rt = runtime();
        let (mut all, mut from) = (Vec::new(), 0);
        loop {
            let r = json!({ "t": "view.read", "ext": "files", "surface": "file", "path": path.to_string_lossy(), "from": from });
            let part = rt
                .block_on(views.answer(&r, &[ws.to_path_buf()], None))
                .unwrap();
            assert_eq!(part["from"], from);
            let to = part["to"].as_u64().unwrap();
            assert!(to > from && to - from <= VIEW_CAP_BYTES as u64, "{to}");
            let done = part["to"] == part["size"];
            all.push(part);
            if done {
                return all;
            }
            from = to;
        }
    }

    #[test]
    fn a_large_file_is_read_in_parts_that_join_to_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path();
        let views = views_requiring("read = [\"workspace\"]");
        let file = ws.join("big.json");
        let lines = |end: &str| format!("  \"key\": \"a value of the file\",{end}").repeat(200_000);
        // One line of 9 MB; characters of three bytes, one of them cut by each 4 MiB.
        let one = "x".repeat(9_000_000);
        let wide = format!("x{}", "\u{20AC}".repeat(3_000_000));
        for text in [lines("\n"), lines("\r\n"), one, wide] {
            std::fs::write(&file, &text).unwrap();
            let all = parts(&views, ws, &file);
            assert!(all.len() > 1, "{}", all.len());
            let joined: String = all.iter().map(|p| p["text"].as_str().unwrap()).collect();
            assert!(joined == text, "{} is not {}", joined.len(), text.len());
            for p in &all {
                assert_eq!(p["size"], text.len());
                assert!(p.get("lossy").is_none() && p["modified"].as_u64().unwrap() > 0);
            }
            if text.contains('\n') {
                assert!(
                    all.iter()
                        .all(|p| p["text"].as_str().unwrap().ends_with('\n')),
                    "a part ends after a line"
                );
            }
        }
    }

    /// What is asked past the end (a file cut meanwhile), inside a character, of a file that is not text, and of one
    /// that would not fit a frame.
    #[test]
    fn a_part_past_the_end_is_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path();
        let views = views_requiring("read = [\"workspace\"]");
        let rt = runtime();
        let file = ws.join("a.txt");
        let ask = |from: u64| {
            let r = json!({ "t": "view.read", "ext": "files", "surface": "file", "path": file.to_string_lossy(), "from": from });
            rt.block_on(views.answer(&r, &[ws.to_path_buf()], None))
                .unwrap()
        };
        std::fs::write(&file, "a\u{20AC}b").unwrap();
        for from in [5, 6, u64::MAX] {
            let p = ask(from);
            assert_eq!(
                (&p["text"], &p["to"], &p["size"]),
                (&json!(""), &json!(5), &json!(5))
            );
        }
        let p = ask(2);
        assert_eq!((&p["text"], &p["from"]), (&json!("b"), &json!(4)));
        assert!(p.get("lossy").is_none());
        std::fs::write(&file, b"caf\xE9\n").unwrap();
        assert_eq!(ask(0)["lossy"], true);
        // Not UTF-8, and alike the middle of a character: none was begun before it, so it is not dropped.
        std::fs::write(&file, b"\x92a\xE2\x82\xAC\x92b").unwrap();
        for (from, text) in [(0, "\u{FFFD}a\u{20AC}\u{FFFD}b"), (5, "\u{FFFD}b")] {
            let p = ask(from);
            assert_eq!(
                (&p["text"], &p["from"], &p["lossy"]),
                (&json!(text), &json!(from), &json!(true))
            );
        }
        // A character's middle is cut, in a file that is not UTF-8 further on too.
        assert_eq!(
            (&ask(3)["text"], &ask(3)["from"]),
            (&json!("\u{FFFD}b"), &json!(5))
        );
        std::fs::write(&file, vec![0; 2 * VIEW_CAP_BYTES]).unwrap();
        let p = ask(0);
        assert!(
            serde_json::to_vec(&p).unwrap().len() < 13 * 1024 * 1024,
            "fits a frame"
        );
        assert!(p["to"].as_u64().unwrap() > 0);
    }

    #[test]
    fn a_folder_is_not_read() {
        let tmp = tempfile::tempdir().unwrap();
        let views = views_requiring("read = [\"workspace\"]");
        let whole = json!({ "t": "view.read", "ext": "files", "surface": "file", "path": tmp.path().to_string_lossy() });
        let mut part = whole.clone();
        part["from"] = json!(0);
        for r in [whole, part] {
            let answer = runtime().block_on(views.answer(&r, &[tmp.path().to_path_buf()], None));
            assert!(
                matches!(&answer, Err(ViewFailure::Error(why)) if why.contains("not a file")),
                "{answer:?}"
            );
        }
    }

    #[test]
    fn a_part_of_a_file_outside_is_refused() {
        let (ws, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let secret = elsewhere.path().join("secret.txt");
        std::fs::write(&secret, "s").unwrap();
        let views = views_requiring("read = [\"workspace\"]");
        let r = json!({ "t": "view.read", "ext": "files", "surface": "file", "path": secret.to_string_lossy(), "from": 0 });
        let answer = runtime().block_on(views.answer(&r, &[ws.path().to_path_buf()], None));
        assert!(matches!(answer, Err(ViewFailure::Refused(_))));
    }

    /// S13: `view.fetch` never reaches the node's own listener; another local port still goes out.
    #[test]
    fn a_fetch_to_the_nodes_own_port_is_refused() {
        struct Answered;
        impl Fetch for Answered {
            fn get<'a>(
                &'a self,
                _: &'a str,
                _: &'a std::collections::BTreeMap<String, String>,
                _: u64,
            ) -> CallFuture<'a> {
                Box::pin(async { Ok(json!({ "status": 200, "text": "{}", "truncated": false })) })
            }
        }
        assert_eq!(url_port("http://localhost:7420/events"), Some(7420));
        assert_eq!(url_port("http://[::1]:9/x"), Some(9));
        assert_eq!(url_port("http://user@localhost/x"), Some(80));
        assert_eq!(url_port("https://example.com"), Some(443));
        let manifest = ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"board\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.board]\npath = \"./board.json\"\n\n[requires]\nnet = [\"localhost\"]\n",
            "board/orrery.toml",
        )
        .unwrap();
        let views = Arc::new(
            Views::new(Arc::new(move |_: &str| Ok(manifest.clone())))
                .with_fetch(Arc::new(Answered)),
        );
        views.listening_on("127.0.0.1:7420".parse().unwrap());
        let rt = runtime();
        let fetch = |url: &str| {
            rt.block_on(views.answer(
                &json!({ "t": "view.fetch", "ext": "board", "surface": "board", "url": url }),
                &[],
                None,
            ))
        };
        for own in [
            "http://localhost:7420/events",
            "http://127.0.0.1:7420/control",
            "http://[::1]:7420/",
        ] {
            match fetch(own) {
                Err(ViewFailure::Refused(r)) => assert!(r.why.contains("own listener"), "{r:?}"),
                other => panic!("{own}: {other:?}"),
            }
        }
        assert_eq!(fetch("http://localhost:7421/runs").unwrap()["status"], 200);
    }

    /// S20: one extension holds at most [`WATCHES_CAP`] watches on one connection; another connection has its own.
    #[test]
    fn watches_are_capped_per_extension_per_connection() {
        let tmp = tempfile::tempdir().unwrap();
        let views = views_requiring("read = [\"workspace\"]");
        let rt = runtime();
        let ws = [tmp.path().to_path_buf()];
        let watch = json!({ "t": "view.watch", "ext": "files", "surface": "file", "path": tmp.path().to_string_lossy() });
        let (one, _rx1) = tokio::sync::mpsc::channel(8);
        for _ in 0..WATCHES_CAP {
            rt.block_on(views.answer(&watch, &ws, Some(&one))).unwrap();
        }
        let why = error(rt.block_on(views.answer(&watch, &ws, Some(&one))));
        assert!(
            why.contains("view.unwatch") && why.contains(&WATCHES_CAP.to_string()),
            "{why}"
        );
        let (two, _rx2) = tokio::sync::mpsc::channel(8);
        assert!(rt.block_on(views.answer(&watch, &ws, Some(&two))).is_ok());
    }

    /// A path that is not there is [`ViewFailure::Missing`] (its reply's code `missing`) for read, list, watch and
    /// image, its folder missing too; any other failure stays [`ViewFailure::Error`].
    #[test]
    fn a_missing_path_is_missing_and_other_failures_are_not() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().to_path_buf();
        let views = views_requiring("read = [\"workspace\"]");
        let rt = runtime();
        let ask = |t: &str, path: &Path| {
            let (push, _rx) = tokio::sync::mpsc::channel(8);
            let r = json!({ "t": t, "ext": "files", "surface": "file", "path": path.to_string_lossy() });
            rt.block_on(views.answer(&r, std::slice::from_ref(&ws), Some(&push)))
        };
        let missing = |r: Result<Value, ViewFailure>| matches!(r, Err(ViewFailure::Missing(_)));
        for gone in [
            ws.join("backlog.json"),
            ws.join(".orrery").join("backlog.json"),
        ] {
            assert!(missing(ask("view.read", &gone)), "read {}", gone.display());
            assert!(
                missing(ask("view.watch", &gone)),
                "watch {}",
                gone.display()
            );
            assert!(missing(ask("view.list", &gone)), "list {}", gone.display());
        }
        assert!(missing(ask("view.image", &ws.join("gone.png"))));
        // Not a missing path: reading a folder, listing a file.
        std::fs::write(ws.join("a.txt"), "a").unwrap();
        assert!(matches!(ask("view.read", &ws), Err(ViewFailure::Error(_))));
        assert!(matches!(
            ask("view.list", &ws.join("a.txt")),
            Err(ViewFailure::Error(_))
        ));
        // A permission error is the node's to report, never an empty state.
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(matches!(
            ViewFailure::io(&denied, "x".into()),
            ViewFailure::Error(_)
        ));
        let gone = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert!(matches!(
            ViewFailure::io(&gone, "x".into()),
            ViewFailure::Missing(_)
        ));
    }

    /// P3: changes under `node_modules`, `target` and `.git/objects` are dropped; many changes in a window go out
    /// as one frame naming them all.
    #[test]
    fn a_watch_ignores_build_output_and_batches_its_changes() {
        assert!(ignored("/r", "/r/node_modules/a/b.js"));
        assert!(ignored("/r", "/r/app/target/debug/x"));
        assert!(ignored("/r", "/r/.git/objects/ab/cdef"));
        assert!(
            !ignored("/r", "/r/node_modules"),
            "the folder itself appearing is a change"
        );
        assert!(!ignored("/r", "/r/.git/HEAD"));
        assert!(!ignored("/r", "/r/src/a.rs"));
        assert!(
            !ignored("/r/node_modules/pkg", "/r/node_modules/pkg/a.js"),
            "a watch inside one is reported"
        );
        assert!(!ignored("/r", "/r"));
        let one = changed_frame("w-1", "/r", BTreeSet::from(["/r/a".to_owned()]));
        assert_eq!(
            one,
            json!({ "t": "view.changed", "watch": "w-1", "path": "/r/a", "paths": ["/r/a"] })
        );
        let many = changed_frame(
            "w-1",
            "/r",
            BTreeSet::from(["/r/a".to_owned(), "/r/b".to_owned()]),
        );
        assert_eq!(
            many["path"], "/r",
            "a view reading `path` only reads it all again"
        );

        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("node_modules")).unwrap();
        let views = views_requiring("read = [\"workspace\"]");
        let rt = runtime();
        let (push, mut rx) = tokio::sync::mpsc::channel(256);
        let watch = json!({ "t": "view.watch", "ext": "files", "surface": "file", "path": tmp.path().to_string_lossy() });
        rt.block_on(views.answer(&watch, &[tmp.path().to_path_buf()], Some(&push)))
            .unwrap();
        for i in 0..30 {
            std::fs::write(tmp.path().join(format!("f{i}.txt")), "x").unwrap();
            std::fs::write(
                tmp.path().join("node_modules").join(format!("m{i}.js")),
                "x",
            )
            .unwrap();
        }
        let frames: Vec<Value> = rt.block_on(async {
            let mut frames = Vec::new();
            let until = tokio::time::Instant::now() + std::time::Duration::from_millis(1500);
            while let Ok(Some(f)) = tokio::time::timeout_at(until, rx.recv()).await {
                frames.push(f);
            }
            frames
        });
        assert!(
            !frames.is_empty() && frames.len() <= 9,
            "at most one frame a window: {}",
            frames.len()
        );
        let named: Vec<&str> = frames
            .iter()
            .flat_map(|f| f["paths"].as_array().unwrap())
            .filter_map(Value::as_str)
            .collect();
        assert!(named.iter().any(|p| p.ends_with("f29.txt")), "{named:?}");
        assert!(
            !named.iter().any(|p| p.ends_with(".js")),
            "node_modules' insides are dropped: {named:?}"
        );
    }

    #[test]
    fn view_image_outside_the_grant_is_refused() {
        let (ws, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let png = elsewhere.path().join("a.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\n").unwrap();
        assert!(matches!(
            image_answer(&png, ws.path()),
            Err(ViewFailure::Refused(_))
        ));
    }
}
