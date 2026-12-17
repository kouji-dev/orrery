//! A view's machine calls, answered by the node (harness decision 0143):
//! `view.exec`, `view.read`, `view.write`, `view.list`, `view.watch` and
//! `view.unwatch`, `view.mkdir`, `view.rename` and `view.remove` (checked as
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
//! - A watch says *that* something under its path changed, not what. A
//!   connection that falls 256 frames behind loses changes until it reads;
//!   the view reads again on the next one. A watch ends with its connection.
//! - A `call` waits for its method's answer, up to the call's ceiling.
//! - Folders are watched recursively: a large tree (`node_modules`) costs
//!   the node's file-watch handles.
//! - `fetch` is a GET of JSON-ish text up to 4 MiB, `https` to a public host
//!   or `http` to `localhost`. A host is resolved and refused when any
//!   address is private; the request then dials by name, so DNS rebinding in
//!   between is not caught. A URL or header still holding `${…}` is refused:
//!   the node places no credential yet.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use orrery_ext_api::ExtensionManifest;
use orrery_policy::{ViewAccess, ViewCall, check_view_call};
use orrery_proto::view::{Refused, VIEW_CAP_BYTES, VIEW_IMAGE_CAP_BYTES, ViewFrame, ViewRequest};
use serde_json::{Value, json};

use crate::node::Push;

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
    /// Policy refused it.
    Refused(Refused),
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
fn changed_paths(event: notify::Result<notify::Event>, root: &str, lost: &std::sync::atomic::AtomicBool) -> Vec<String> {
    let mut out = match event {
        Ok(e) if matches!(e.kind, notify::EventKind::Access(_)) => return Vec::new(),
        Ok(e) => {
            let rescan = e.need_rescan();
            let mut paths: Vec<String> = e.paths.iter().map(|p| p.to_string_lossy().replace('\\', "/")).collect();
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

/// The node's view calls and the watches they hold.
pub struct Views {
    manifest_of: ManifestOf,
    calls: Option<Arc<dyn ExtCalls>>,
    fetch: Option<Arc<dyn Fetch>>,
    /// Watch id → (the extension that holds it, the watcher).
    watches: Mutex<HashMap<String, (String, notify::RecommendedWatcher)>>,
    next: AtomicU64,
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
        }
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
            let folder = raw.get("folder").and_then(Value::as_str).unwrap_or_default();
            let folder = Path::new(folder);
            if !workspaces.iter().any(|w| same_folder(w, folder)) {
                return Err(Refused::new(
                    format!("`{}` is not a folder an agent works in on this machine", folder.display()),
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
        match &request {
            ViewRequest::Exec { cmd, args, cwd, .. } => {
                check(ViewAccess::Spawn { cmd, args })?;
                exec(cmd, args, cwd.as_deref().map(Path::new)).await
            }
            ViewRequest::Read { path, cwd, .. } => {
                let path = resolve(path, cwd.as_deref())?;
                check(ViewAccess::Read(&path))?;
                read(&path).await
            }
            ViewRequest::Image { path, cwd, .. } => {
                let path = resolve(path, cwd.as_deref())?;
                check(ViewAccess::Read(&path))?;
                image(&path).await
            }
            ViewRequest::Write {
                path, text, cwd, ..
            } => {
                let path = resolve(path, cwd.as_deref())?;
                check(ViewAccess::Write(&path))?;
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
                tokio::fs::create_dir(&path).await.map_err(|e| {
                    format!("could not make `{}`: {e}; check its folder exists and the name is free", path.display())
                })?;
                Ok(json!({}))
            }
            ViewRequest::Rename { from, to, cwd, .. } => {
                let (from, to) = (resolve(from, Some(cwd))?, resolve(to, Some(cwd))?);
                check(ViewAccess::Write(&from))?;
                check(ViewAccess::Write(&to))?;
                let (from, to) = (in_folder(Path::new(cwd), &from)?, in_folder(Path::new(cwd), &to)?);
                // A rename over an existing file replaces it on Unix: never.
                if std::fs::symlink_metadata(&to).is_ok() && !same_entry(&from, &to) {
                    return Err(format!("`{}` is already there: pick another name", to.display()).into());
                }
                tokio::fs::rename(&from, &to).await.map_err(|e| {
                    format!("could not rename `{}`: {e}; check it exists and nothing holds it open", from.display())
                })?;
                Ok(json!({}))
            }
            ViewRequest::Remove { path, cwd, .. } => {
                let path = resolve(path, Some(cwd))?;
                check(ViewAccess::Write(&path))?;
                let path = in_folder(Path::new(cwd), &path)?;
                remove(&path).await?;
                Ok(json!({}))
            }
            ViewRequest::List { path, cwd, .. } => {
                let path = resolve(path, cwd.as_deref())?;
                check(ViewAccess::Read(&path))?;
                list(&path).await
            }
            ViewRequest::Watch { path, cwd, .. } => {
                let path = resolve(path, cwd.as_deref())?;
                check(ViewAccess::Read(&path))?;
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
                    Some((owner, _)) if owner == ext => {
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
        let id = format!("w-{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let (named, tx) = (id.clone(), push.clone());
        let root = path.to_string_lossy().replace('\\', "/");
        // Changes were lost (the system's queue overflowed in a build, or the connection was full): the next
        // frame that goes out is followed by one naming the watched path itself, so the view reads it all again.
        let lost = std::sync::atomic::AtomicBool::new(false);
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                for path in changed_paths(event, &root, &lost) {
                    let frame = ViewFrame::Changed { watch: named.clone(), path };
                    // shortcut: a change lost while nothing else changes waits for the next one (or the view's
                    // own refresh); upgrade to a timer if that shows.
                    if serde_json::to_value(&frame).is_ok_and(|value| tx.try_send(value).is_err()) {
                        lost.store(true, Ordering::Relaxed);
                    }
                }
            })
            .map_err(|e| format!("could not watch `{}`: {e}", path.display()))?;
        let mode = if path.is_dir() {
            notify::RecursiveMode::Recursive
        } else {
            notify::RecursiveMode::NonRecursive
        };
        watcher.watch(path, mode).map_err(|e| {
            format!(
                "could not watch `{}`: {e}; check it exists on the node's machine",
                path.display()
            )
        })?;
        self.watches
            .lock()
            .expect("watches")
            .insert(id.clone(), (ext.to_owned(), watcher));
        // The watch ends with its connection.
        let views = Arc::clone(self);
        let gone = id.clone();
        tokio::spawn(async move {
            push.closed().await;
            views.watches.lock().expect("watches").remove(&gone);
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
    if path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(refuse(format!("`{}` names `..`", path.display())));
    }
    let root = std::fs::canonicalize(folder).map_err(|e| {
        Refused::new(
            format!("the agent's folder `{}` cannot be read: {e}", folder.display()),
            "check the folder exists on the agent's machine",
        )
    })?;
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(refuse(format!("`{}` is the agent's folder or above it", path.display())));
    };
    let parent = std::fs::canonicalize(parent).map_err(|e| {
        Refused::new(
            format!("`{}` cannot be reached: {e}", parent.display()),
            "check the folder it goes in exists, then try again",
        )
    })?;
    let Ok(rel) = parent.strip_prefix(&root) else {
        let why = if std::fs::canonicalize(path).is_ok_and(|p| p == root) { "is the agent's folder itself" } else { "is outside the agent's folder" };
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
        return Err(format!("`{}` is not a folder on this machine: check the agent's folder still exists", folder.display()));
    }
    let run = |cmd: &'static str, args: &'static [&'static str]| async move {
        let mut c = tokio::process::Command::new(cmd);
        c.args(args)
            .current_dir(folder)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        c.creation_flags(0x0800_0000);
        let mut child = c.spawn()?;
        let budget = AtomicUsize::new(VIEW_CAP_BYTES);
        let read = async {
            let (out, cut) = capped(child.stdout.take(), &budget).await;
            (out, cut, child.wait().await)
        };
        match tokio::time::timeout(std::time::Duration::from_secs(10), read).await {
            Ok((out, cut, status)) => Ok((out, cut, status?.code())),
            Err(_) => Err(std::io::Error::new(std::io::ErrorKind::TimedOut, format!("`{cmd}` took more than 10 s"))),
        }
    };
    let found = match run("rg", &["--files", "--no-messages"]).await {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            run("git", &["--no-optional-locks", "ls-files", "--cached", "--others", "--exclude-standard"]).await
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
    done.map_err(|e| format!("could not delete `{shown}`: {e}; close what holds it open, then try again"))
}

async fn exec(cmd: &str, args: &[String], cwd: Option<&Path>) -> Result<Value, ViewFailure> {
    let mut command = tokio::process::Command::new(cmd);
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
    // A detached node has no console; the program must not open one.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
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
    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|e| format!("could not read `{shown}`: {e}; check it exists"))?;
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

/// `view.image`: `{ mime, base64 }` of an image whose name and first bytes agree, up to 5 MiB.
async fn image(path: &Path) -> Result<Value, ViewFailure> {
    let shown = path.display();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    let named = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => {
            return Err(format!("`{shown}` is not an image the preview shows: png, jpg, jpeg, gif, webp or svg").into());
        }
    };
    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|e| format!("could not read `{shown}`: {e}; check it exists"))?;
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
        return Err(format!("`{shown}` is named .{ext} but does not hold a {ext} image: check the file").into());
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
    let mut dir = tokio::fs::read_dir(path)
        .await
        .map_err(|e| format!("could not list `{shown}`: {e}; check it is a folder"))?;
    let mut entries = Vec::new();
    while let Some(entry) = dir
        .next_entry()
        .await
        .map_err(|e| format!("could not list `{shown}`: {e}"))?
    {
        // A link (a junction, a symlinked folder) is what it points to; a broken one stays a file.
        let is_dir = match entry.file_type().await {
            Ok(t) if t.is_symlink() => tokio::fs::metadata(entry.path()).await.is_ok_and(|m| m.is_dir()),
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
        assert!(changed_paths(event(notify::EventKind::Access(notify::event::AccessKind::Any)), "/r", &lost).is_empty());
        // The system dropped events: everything under the folder may have changed.
        assert_eq!(changed_paths(Err(notify::Error::generic("overflow")), "/r", &lost), ["/r"]);
        assert_eq!(changed_paths(Ok(notify::Event::new(any).set_flag(notify::event::Flag::Rescan)), "/r", &lost), ["/r"]);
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
        assert!(in_folder(&root, &root.join("out/keep.txt")).unwrap_err().why.contains("outside"));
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
        assert_eq!(v, json!({ "paths": ["a.ts", "src/a.rs", "src/b.rs"], "capped": false }));
        let many: String = (0..FILES_CAP + 5).map(|i| format!("f{i:06}\n")).collect();
        let v = files_answer(&many, false);
        assert_eq!(v["paths"].as_array().unwrap().len(), FILES_CAP);
        assert_eq!(v["capped"], true);
        // A cut output drops its last, maybe half, line.
        assert_eq!(files_answer("a\nb\nhal", true), json!({ "paths": ["a", "b"], "capped": true }));
    }

    #[test]
    fn files_list_only_an_agents_folder() {
        assert!(same_folder(Path::new("C:\\w\\shop\\"), Path::new("C:/w/shop")) || !cfg!(windows));
        assert!(same_folder(Path::new("/w/shop/"), Path::new("/w/shop")));
        assert!(!same_folder(Path::new("/w/shop"), Path::new("/w")));
        assert!(!same_folder(Path::new("/w/shop"), Path::new("/w/shop/src")));
        assert!(!same_folder(Path::new(""), Path::new("")));
        let views = Arc::new(Views::new(Arc::new(|_: &str| Err("none".to_owned()))));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let r = rt.block_on(views.answer(&json!({ "t": VIEW_FILES, "folder": "/elsewhere" }), &[PathBuf::from("/w/shop")], None));
        assert!(matches!(r, Err(ViewFailure::Refused(_))));
    }

    #[test]
    fn a_case_only_rename_is_the_same_entry_on_windows() {
        assert_eq!(same_entry(Path::new("C:/w/a.ts"), Path::new("C:/w/A.ts")), cfg!(windows));
        assert!(!same_entry(Path::new("C:/w/a.ts"), Path::new("C:/w/b.ts")));
    }

    #[test]
    fn the_new_calls_read_from_the_wire() {
        let r: ViewRequest = serde_json::from_value(json!({
            "t": "view.rename", "ext": "files", "surface": "tree", "from": "a", "to": "b", "cwd": "C:/w"
        }))
        .unwrap();
        assert_eq!(r.origin(), ("files", "tree"));
        let missing = serde_json::from_value::<ViewRequest>(json!({ "t": "view.mkdir", "ext": "files", "surface": "tree", "path": "a" }));
        assert!(missing.is_err(), "the agent's folder is required");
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
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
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
        assert_eq!(image_type("\u{FEFF}<?xml version=\"1.0\"?>\n<svg xmlns=\"x\"/>".as_bytes()), Some("image/svg+xml"));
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
        assert_eq!(v, json!({ "mime": "image/png", "base64": "iVBORw0KGgp4eQ==" }));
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
        assert!(error(image_answer(&tmp.path().join("gone.png"), tmp.path())).contains("check it exists"));
    }

    #[test]
    fn view_image_refuses_over_the_cap_with_the_size() {
        let tmp = tempfile::tempdir().unwrap();
        let big = tmp.path().join("big.png");
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.resize(VIEW_IMAGE_CAP_BYTES + 1, 0);
        std::fs::write(&big, &bytes).unwrap();
        let why = error(image_answer(&big, tmp.path()));
        assert!(why.contains(&format!("{} bytes", VIEW_IMAGE_CAP_BYTES + 1)) && why.contains("5 MiB"), "{why}");
    }

    #[test]
    fn view_image_outside_the_grant_is_refused() {
        let (ws, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let png = elsewhere.path().join("a.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\n").unwrap();
        assert!(matches!(image_answer(&png, ws.path()), Err(ViewFailure::Refused(_))));
    }
}
