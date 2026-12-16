//! `view.call` on the node (decision 0151): a view's call to a method its
//! extension's own process serves, carried over the host's JSON-RPC as a
//! `tool/call` (decision 0066) by the same host the harness starts tools with.
//!
//! The process is started on its first call (or registered from the offers
//! cache and started then), parked when idle as any extension is, and kept
//! while its `resident` says so (decision 0089).
//!
//! # Limits
//!
//! - The node's process for an extension is its own: a session that loaded
//!   the same extension runs another.
//! - While a call runs, the process may read files through the host as its
//!   `[requires] read` allows (`"workspace"` being the node's workspaces);
//!   every other broker request (write, spawn, the network) is denied. It runs
//!   programs itself, under its own `[requires]` consent.
//! - A changed manifest (a new version, a relinked folder) is picked up on the
//!   next call. A linked extension (`orrery ext dev`, decision 0147 §3) also
//!   starts again on the next call after its program or files change; an
//!   installed one's rebuilt binary is picked up only when its process next
//!   starts (after it parks or crashes).
//! - The linked check costs, per call, two file stats (the program and the
//!   manifest), or a walk of the folder when the manifest names no file in it.
//!   A call in flight finishes on the old process.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use orrery_ext_api::{
    BrokerError, BrokerFacade, BrokerResult, CallCtx, ExtensionManifest, ReadChunk, ReadRequest,
};
use orrery_host::ExtensionHost;
use orrery_proto::{Grant, LoadOutcome, Outcome};
use orrery_transport::view::{CallFuture, ExtCalls};
use serde_json::Value;

/// A linked extension's folder, and the [`stamp`] its process started from.
type Watch = (PathBuf, Option<SystemTime>);

/// A loaded extension: the manifest it was loaded with, its host, and for a
/// linked one what to watch.
type Loaded = (ExtensionManifest, Arc<dyn ExtensionHost>, Option<Watch>);

/// The extension processes the node keeps for its views' calls.
pub struct ExtProcesses {
    /// Where installed extensions are, nearest first.
    roots: Vec<PathBuf>,
    /// By id: the manifest it was loaded with, its host, and its watch.
    hosts: Mutex<HashMap<String, Loaded>>,
}

impl ExtProcesses {
    /// Calls to the extensions installed under `roots` (`~/.orrery/extensions`, …).
    #[must_use]
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self {
            roots,
            hosts: Mutex::new(HashMap::new()),
        }
    }

    /// The host `manifest`'s process runs under, loaded on first use, and
    /// again when a linked extension's [`stamp`] moved since it started.
    async fn host(&self, manifest: &ExtensionManifest) -> Result<Arc<dyn ExtensionHost>, String> {
        let ext = manifest.name.as_str();
        let cached = self
            .hosts
            .lock()
            .expect("hosts")
            .get(ext)
            .filter(|(loaded, ..)| loaded == manifest)
            .map(|(_, host, watch)| (Arc::clone(host), watch.clone()));
        match cached {
            Some((host, None)) => return Ok(host),
            Some((host, Some((root, was)))) if stamp(&root, program(manifest)) == was => {
                return Ok(host);
            }
            _ => {}
        }
        let root = self
            .roots
            .iter()
            .map(|r| r.join(ext))
            .find(|d| d.join("orrery.toml").is_file())
            .ok_or_else(|| {
                format!("`{ext}` is not installed on this machine: `orrery install {ext}`")
            })?;
        // Stamped before the start, so a rebuild during it restarts once more.
        let watch = watch(&root, program(manifest));
        let host = orrery_harness::features::host_for(
            &manifest.runtime,
            &manifest.name,
            &root,
            Arc::new(orrery_ext_api::DeniesEverything),
            None,
        )
        .ok_or_else(|| {
            format!(
                "this build cannot start a `{}` extension, so `{ext}` cannot be called: update Orrery",
                manifest.runtime
            )
        })?;
        // A degraded load still serves its calls: what is missing is a grant.
        if let LoadOutcome::Failed { stage, message, .. } = host
            .load(Arc::new(manifest.clone()), Grant::default())
            .await
        {
            return Err(format!(
                "`{ext}`'s process did not start ({stage:?}): {message}; `orrery ext show {ext}` says more"
            ));
        }
        // Two first calls at once both load: the first one kept wins, and
        // the other host (or the one an older manifest loaded) is let go.
        let (kept, spare) = {
            let mut hosts = self.hosts.lock().expect("hosts");
            match hosts.get(ext) {
                Some((loaded, other, w)) if loaded == manifest && *w == watch => {
                    (Arc::clone(other), Some(host))
                }
                _ => {
                    let old =
                        hosts.insert(ext.to_owned(), (manifest.clone(), Arc::clone(&host), watch));
                    // A rebuilt one is only dropped: a call in flight holds it to its end.
                    (
                        host,
                        old.and_then(|(m, h, _)| (m != *manifest).then_some(h)),
                    )
                }
            }
        };
        if let Some(spare) = spare {
            let _ = spare.unload(&manifest.name).await;
        }
        Ok(kept)
    }
}

/// The program `manifest`'s process runs, as its manifest names it.
fn program(manifest: &ExtensionManifest) -> Option<&str> {
    manifest.process.as_ref().map(|p| p.command.as_str())
}

/// What to watch for an extension at `root`: only a link (what `orrery ext
/// dev` places) is watched; an installed copy costs nothing more.
fn watch(root: &Path, program: Option<&str>) -> Option<Watch> {
    std::fs::read_link(root)
        .is_ok()
        .then(|| (root.to_path_buf(), stamp(root, program)))
}

/// What a linked extension's process runs from: its `program` and manifest
/// when the program is a file in `root`, else the newest file under `root`
/// (`target/`, `node_modules/` and `.git/` skipped).
fn stamp(root: &Path, program: Option<&str>) -> Option<SystemTime> {
    let modified = |p: PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    match program.map(|p| root.join(p)).filter(|p| p.is_file()) {
        Some(file) => modified(file).max(modified(root.join("orrery.toml"))),
        None => newest(root),
    }
}

/// The newest modification time of the files under `dir`.
fn newest(dir: &Path) -> Option<SystemTime> {
    let mut best = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            if matches!(
                e.file_name().to_str(),
                Some("target" | "node_modules" | ".git")
            ) {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                stack.push(e.path());
            } else if let Ok(m) = meta.modified() {
                best = best.max(Some(m));
            }
        }
    }
    best
}

impl ExtCalls for ExtProcesses {
    fn call<'a>(
        &'a self,
        manifest: &'a ExtensionManifest,
        surface: &'a str,
        method: &'a str,
        params: Value,
        workspaces: &'a [PathBuf],
    ) -> CallFuture<'a> {
        Box::pin(async move {
            let host = self.host(manifest).await?;
            let ext = &manifest.name;
            let mut ctx =
                CallCtx::inert(ext.clone(), method).with_caller(format!("view:{surface}"));
            // What the process asks the host for during this call.
            ctx.broker = Arc::new(ViewBroker {
                manifest: manifest.clone(),
                workspaces: workspaces.to_vec(),
            });
            match host.call(ext, method, params, ctx).await {
                Ok(Outcome::Ok { value, .. }) => Ok(value.unwrap_or(Value::Null)),
                Ok(Outcome::Failed { message, .. }) => Err(message),
                Ok(Outcome::Denied { reason, .. }) => Err(reason),
                Ok(Outcome::Cancelled { .. }) => Err(format!(
                    "`{ext}` did not answer `{method}` in time: it was stopped"
                )),
                Ok(other) => Err(format!("`{ext}` answered `{method}` with {other:?}")),
                Err(e) => Err(format!("{e}; `orrery ext show {ext}` says more")),
            }
        })
    }
}

/// The host's side of a view call's broker requests: reads as the
/// extension's `[requires] read` allows, nothing else.
struct ViewBroker {
    manifest: ExtensionManifest,
    workspaces: Vec<PathBuf>,
}

#[async_trait::async_trait]
impl BrokerFacade for ViewBroker {
    async fn read(&self, req: ReadRequest) -> BrokerResult<ReadChunk> {
        let access = orrery_policy::ViewAccess::Read(&req.path);
        orrery_policy::check_access(&self.manifest, access, &self.workspaces)
            .map_err(|r| BrokerError::denied(format!("{}; {}", r.why, r.fix)))?;
        let io = |e: std::io::Error| BrokerError::Io {
            message: format!("could not read `{}`: {e}", req.path.display()),
        };
        use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
        let mut file = tokio::fs::File::open(&req.path).await.map_err(io)?;
        let total = file.metadata().await.map_err(io)?.len();
        file.seek(std::io::SeekFrom::Start(req.offset))
            .await
            .map_err(io)?;
        let mut bytes = Vec::new();
        file.take(req.limit)
            .read_to_end(&mut bytes)
            .await
            .map_err(io)?;
        Ok(ReadChunk {
            eof: req.offset.saturating_add(bytes.len() as u64) >= total,
            bytes,
            total: Some(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn touch(file: &Path, at: SystemTime) {
        std::fs::OpenOptions::new()
            .write(true)
            .open(file)
            .and_then(|f| f.set_modified(at))
            .expect("set mtime");
    }

    /// An extension folder: a manifest, a program, a note and a `target/`, all at `t0` but `target/`.
    fn folder() -> (tempfile::TempDir, SystemTime) {
        let dir = tempfile::tempdir().expect("tempdir");
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        for f in ["orrery.toml", "bin.exe", "notes.txt"] {
            std::fs::write(dir.path().join(f), "x").expect("write");
            touch(&dir.path().join(f), t0);
        }
        std::fs::create_dir_all(dir.path().join("target")).expect("target");
        std::fs::write(dir.path().join("target").join("out"), "x").expect("write");
        (dir, t0)
    }

    #[test]
    fn linked_restarts_when_its_program_changes_and_not_otherwise() {
        let (dir, t0) = folder();
        let was = stamp(dir.path(), Some("bin.exe"));
        assert_eq!(was, Some(t0));
        assert_eq!(stamp(dir.path(), Some("bin.exe")), was, "nothing changed");
        touch(&dir.path().join("notes.txt"), t0 + Duration::from_secs(5));
        assert_eq!(stamp(dir.path(), Some("bin.exe")), was, "not what it runs");
        touch(&dir.path().join("bin.exe"), t0 + Duration::from_secs(9));
        assert_ne!(stamp(dir.path(), Some("bin.exe")), was, "rebuilt");
        touch(
            &dir.path().join("orrery.toml"),
            t0 + Duration::from_secs(20),
        );
        assert_eq!(
            stamp(dir.path(), Some("bin.exe")),
            Some(t0 + Duration::from_secs(20)),
            "the manifest counts"
        );
    }

    #[test]
    fn linked_without_a_program_file_follows_its_folder_but_not_target() {
        let (dir, t0) = folder();
        let was = stamp(dir.path(), Some("node"));
        assert_eq!(was, Some(t0), "target/ is skipped");
        touch(&dir.path().join("notes.txt"), t0 + Duration::from_secs(5));
        assert_ne!(stamp(dir.path(), None), was);
    }

    #[test]
    fn installed_is_not_watched_linked_is() {
        let (dir, _) = folder();
        assert_eq!(
            watch(dir.path(), Some("bin.exe")),
            None,
            "a copy is not checked"
        );
        let link = dir.path().with_extension("link");
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(dir.path(), &link);
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(dir.path(), &link);
        // shortcut: a Windows symlink needs Developer Mode; without it only the copy side is checked.
        if made.is_ok() {
            let watched = watch(&link, Some("bin.exe"));
            let _ = std::fs::remove_dir(&link).or_else(|_| std::fs::remove_file(&link));
            assert!(watched.is_some(), "a link is watched");
        }
    }
}
