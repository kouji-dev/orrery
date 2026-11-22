//! A view's machine calls, answered by the node (harness decision 0143):
//! `view.exec`, `view.read`, `view.write`, `view.list`, `view.watch` and
//! `view.unwatch`, `view.call` (decision 0151), which reaches the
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
use orrery_proto::view::{Refused, VIEW_CAP_BYTES, ViewFrame, ViewRequest};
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
            ViewRequest::Write {
                path, text, cwd, ..
            } => {
                let path = resolve(path, cwd.as_deref())?;
                check(ViewAccess::Write(&path))?;
                tokio::fs::write(&path, text).await.map_err(|e| {
                    format!(
                        "could not write `{}`: {e}; check its folder exists",
                        path.display()
                    )
                })?;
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
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                let Ok(event) = event else { return };
                // A read is not a change: a view reading what it watches would loop.
                if matches!(event.kind, notify::EventKind::Access(_)) {
                    return;
                }
                for path in event.paths {
                    let frame = ViewFrame::Changed {
                        watch: named.clone(),
                        path: path.to_string_lossy().replace('\\', "/"),
                    };
                    // shortcut: a full connection drops the change; the view reads again on the next one.
                    if let Ok(value) = serde_json::to_value(&frame) {
                        let _ = tx.try_send(value);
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
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("`{shown}` is not UTF-8 text: a view reads text files only"))?;
    Ok(json!({ "text": text }))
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
        let is_dir = entry.file_type().await.is_ok_and(|t| t.is_dir());
        entries.push((entry.file_name().to_string_lossy().into_owned(), is_dir));
    }
    entries.sort();
    let entries: Vec<Value> = entries
        .into_iter()
        .map(|(name, dir)| json!({ "name": name, "dir": dir }))
        .collect();
    Ok(json!({ "entries": entries }))
}
