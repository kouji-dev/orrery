//! The sessions a node starts on request (platform plan 07, harness decision
//! 0046): on a repository (`sessions.new { repo }`), in a container when the
//! node says so (`[node] sessions = "container"`), with the workspace's live
//! changes on the wire (`orrery.session.changes`).
//!
//! # A session on a repository
//!
//! `repo` is a git URL or a path on the machine. A URL is cloned once under
//! `<workspaces>/repos/` and fetched on the next session; a path is used where
//! it is. Either way the session gets a worktree of its own,
//! `<workspaces>/worktrees/<session>`, on the branch `agent/<session>`, from
//! `branch` (or the repository's default) — as the ADE does. Ending the
//! session (`sessions.end`) removes the worktree and its branch unless
//! `[node] keep_workspace = true`.
//!
//! # A session in a container
//!
//! [`Containers`] starts one Docker container per session from the universal
//! image (`orrery-runner`), runs the repository's setup, then `orrery serve`
//! **inside** it from the node's own binary mounted read-only at
//! `/opt/orrery`, and bridges that serve's frames into a hub on the node: a
//! client attached to the node sees one session as usual, consent and
//! late-join included. A setup that fails seeds the first turn with a brief
//! to fix the environment and propose `.orrery/environment.toml`. Idle for
//! `[node] idle_minutes`, the container hibernates; the next message resumes
//! it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orrery_config::node::NodeSettings;
use orrery_proto::{ReqId, Request, SessionId, UserInput};
use orrery_runner::{Container, Runner, RunnerConfig};
use orrery_transport::listener::ControlHandler;
use orrery_transport::node::{NewSession, NodeSession, RepoInfo};
use orrery_transport::{Hub, TransportError};
use serde::{Deserialize, Serialize};

/// The port `orrery serve` listens on inside a session container.
pub const SERVE_PORT: u16 = 7700;

/// Where the node's binary is mounted in a session container.
pub const BINARY_DIR: &str = "/opt/orrery";

/// Where the node's user configuration is mounted (read-only) in a session
/// container; it is copied to `~/.orrery/config.toml` before `serve` starts.
pub const CONFIG_DIR: &str = "/opt/orrery-config";

/// Where a fixture stream the node was started with is mounted.
pub const FIXTURE_DIR: &str = "/opt/orrery-fixture";

/// The `CUSTOM` event a container session's setup is reported under.
pub const SETUP_EVENT: &str = "orrery.session.setup";

/// How long the node waits for the `serve` in a container to answer.
const SERVE_WAIT: Duration = Duration::from_secs(60);

// ------------------------------------------------------------- workspaces

/// The directory a session works in, and how it was made.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Prepared {
    /// The session's workspace.
    pub workspace: PathBuf,
    /// The repository it is a worktree of, when it is one.
    pub source: Option<PathBuf>,
    /// What `sessions.new` is answered with.
    pub repo: Option<RepoInfo>,
    /// Whether the node made the directory (and may remove it).
    pub made: bool,
}

fn git(cwd: Option<&Path>, args: &[&str]) -> Result<String, String> {
    let mut cmd = std::process::Command::new("git");
    if let Some(dir) = cwd {
        cmd.arg("-C").arg(dir);
    }
    let out = cmd
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| format!("could not run git ({e}); install git on this machine"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(format!(
            "`git {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// A git URL rather than a path.
#[must_use]
pub fn is_url(repo: &str) -> bool {
    repo.contains("://") || (repo.starts_with("git@") && repo.contains(':'))
}

/// `https://github.com/o/r.git` → `r-<hash>`: one clone per URL.
#[must_use]
pub fn clone_dir_name(url: &str) -> String {
    let name = url
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("repo")
        .trim_end_matches(".git");
    let name: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in url.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{}-{:08x}", if name.is_empty() { "repo" } else { &name }, hash as u32)
}

/// The id `sessions.new` asked for, checked: it must be a session id, and
/// a fresh one.
///
/// # Errors
///
/// It is not a session id.
pub fn chosen_id(spec: &NewSession) -> Result<Option<String>, String> {
    spec.session
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse::<SessionId>()
                .map(|id| id.to_string())
                .map_err(|_| format!("`{s}` is not a session id (a UUID)"))
        })
        .transpose()
}

/// The branch a session works on.
#[must_use]
pub fn branch_for(session: &str) -> String {
    format!("agent/{session}")
}

/// Make the session's workspace (module docs): `tag` names the worktree and
/// its branch; `fallback` is the workspace when no repository is named, or
/// `None` to make an empty one of its own (a container node's sessions do not
/// share the node's directory).
///
/// # Errors
///
/// What git said, and what to do.
pub fn prepare(
    spec: &NewSession,
    root: &Path,
    tag: &str,
    fallback: Option<&Path>,
) -> Result<Prepared, String> {
    prepare_as(spec, root, tag, fallback, false)
}

/// [`prepare`], choosing a worktree or a clone of its own. A container
/// session gets a **clone** (`git clone --local`, objects hard-linked): a
/// worktree's `.git` names the host's path to its repository, which does not
/// exist inside the container, and git there would not work.
///
/// # Errors
///
/// As [`prepare`].
pub fn prepare_as(
    spec: &NewSession,
    root: &Path,
    tag: &str,
    fallback: Option<&Path>,
    clone: bool,
) -> Result<Prepared, String> {
    let Some(repo) = spec.repo.as_deref().map(str::trim).filter(|r| !r.is_empty()) else {
        if let Some(dir) = fallback {
            return Ok(Prepared {
                workspace: dir.to_path_buf(),
                ..Prepared::default()
            });
        }
        let dir = root.join("scratch").join(tag);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        git(Some(&dir), &["init", "-q"])?;
        return Ok(Prepared {
            workspace: dir,
            made: true,
            ..Prepared::default()
        });
    };
    let (source, base) = if is_url(repo) {
        let dir = root.join("repos").join(clone_dir_name(repo));
        if dir.join(".git").exists() {
            git(Some(&dir), &["fetch", "--prune", "-q", "origin"])?;
        } else {
            std::fs::create_dir_all(root.join("repos"))
                .map_err(|e| format!("{}: {e}", root.display()))?;
            git(None, &["clone", "-q", repo, &dir.display().to_string()]).map_err(|e| {
                format!("{e}\n  is the URL right, and can this machine reach it? A private repository needs the machine's git credentials")
            })?;
        }
        let base = match spec.branch.as_deref() {
            Some(b) => format!("origin/{b}"),
            None => "origin/HEAD".to_owned(),
        };
        (dir, base)
    } else {
        let dir = PathBuf::from(repo);
        if !dir.is_dir() {
            return Err(format!(
                "`{repo}` is neither a git URL nor a directory on this machine"
            ));
        }
        git(Some(&dir), &["rev-parse", "--git-dir"])
            .map_err(|_| format!("`{repo}` is not a git repository: `git init` it, or name a URL"))?;
        (dir, spec.branch.clone().unwrap_or_else(|| "HEAD".to_owned()))
    };
    if clone {
        return clone_for(repo, &source, spec.branch.as_deref(), root, tag);
    }
    let workspace = root.join("worktrees").join(tag);
    std::fs::create_dir_all(root.join("worktrees")).map_err(|e| format!("{}: {e}", root.display()))?;
    let branch = branch_for(tag);
    git(
        Some(&source),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            &branch,
            &workspace.display().to_string(),
            &base,
        ],
    )
    .map_err(|e| format!("{e}\n  does the branch `{base}` exist?"))?;
    Ok(Prepared {
        repo: Some(RepoInfo {
            repo: repo.to_owned(),
            branch,
            workspace: workspace.display().to_string(),
        }),
        workspace,
        source: Some(source),
        made: true,
    })
}

/// A clone of its own for a container session, on `agent/<tag>` from
/// `branch` (or the default). Its `origin` is the URL the person named, so a
/// push goes where they expect; for a path, the path.
fn clone_for(
    repo: &str,
    source: &Path,
    branch: Option<&str>,
    root: &Path,
    tag: &str,
) -> Result<Prepared, String> {
    let workspace = root.join("clones").join(tag);
    std::fs::create_dir_all(root.join("clones")).map_err(|e| format!("{}: {e}", root.display()))?;
    let ws = workspace.display().to_string();
    git(None, &["clone", "-q", "--local", &source.display().to_string(), &ws])?;
    if is_url(repo) {
        // The mirror's own remote branches, so any upstream branch can be
        // the base; then the URL, so a push goes upstream.
        git(
            Some(&workspace),
            &[
                "fetch",
                "-q",
                &source.display().to_string(),
                "+refs/remotes/origin/*:refs/remotes/origin/*",
            ],
        )?;
        git(Some(&workspace), &["remote", "set-url", "origin", repo])?;
    }
    let base = branch.map_or_else(|| "origin/HEAD".to_owned(), |b| format!("origin/{b}"));
    let name = branch_for(tag);
    if let Err(e) = git(Some(&workspace), &["checkout", "-q", "-b", &name, &base]) {
        let _ = std::fs::remove_dir_all(&workspace);
        return Err(format!("{e}\n  does the branch `{base}` exist?"));
    }
    Ok(Prepared {
        repo: Some(RepoInfo {
            repo: repo.to_owned(),
            branch: name,
            workspace: ws,
        }),
        workspace,
        source: None,
        made: true,
    })
}

impl Prepared {
    /// The session's id is known now: its branch is `agent/<id>`.
    pub fn rename(&mut self, tag: &str, id: &str) {
        let (Some(repo), Some(_)) = (self.repo.as_mut(), self.source.as_ref()) else {
            return;
        };
        if tag == id {
            return;
        }
        let to = branch_for(id);
        if git(Some(&self.workspace), &["branch", "-m", &branch_for(tag), &to]).is_ok() {
            repo.branch = to;
        }
    }

    /// Remove what the node made for the session: the worktree and its
    /// branch, or the scratch directory.
    pub fn remove(&self) {
        if !self.made {
            return;
        }
        match (&self.source, &self.repo) {
            (Some(source), Some(repo)) => {
                let _ = git(
                    Some(source),
                    &["worktree", "remove", "--force", &self.workspace.display().to_string()],
                );
                let _ = git(Some(source), &["branch", "-D", &repo.branch]);
            }
            _ => {
                let _ = std::fs::remove_dir_all(&self.workspace);
            }
        }
    }
}

// --------------------------------------------------------------- changes

/// Watch `workspace` and publish its change set on `hub` as
/// `orrery.session.changes` (decision 0046 §2). `None` when it is not a git
/// repository (counts are against the index) or cannot be watched.
#[must_use]
pub fn watch_changes(workspace: &Path, hub: &Hub) -> Option<orrery_runner::Watch> {
    if !workspace.join(".git").exists() {
        return None;
    }
    let hub = hub.clone();
    match orrery_runner::watch::watch(workspace, orrery_runner::watch::DEBOUNCE, move |batch| {
        hub.publish_agui(vec![orrery_agui::changes_event(&batch.to_changes())]);
    }) {
        Ok(watch) => Some(watch),
        Err(e) => {
            tracing::warn!(error = %e, workspace = %workspace.display(), "live changes are off for this session");
            None
        }
    }
}

// ------------------------------------------------------------ containers

/// What a node remembers about a container session, so a restart finds it
/// again (`~/.orrery/node/sessions.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Remembered {
    /// Its id, on the node and in the container's labels.
    pub id: String,
    /// The id the `serve` inside gave it.
    pub inner: Option<String>,
    /// Its workspace.
    pub prepared: Prepared,
}

/// Every container session a node holds, and how to start one.
pub struct Containers {
    settings: NodeSettings,
    runner: Runner,
    rt: Arc<tokio::runtime::Runtime>,
    registry: PathBuf,
    workspaces: PathBuf,
    /// The node's own `--provider` flags, rewritten for inside the container.
    serve_args: Vec<String>,
    held: Mutex<Vec<Arc<Boxed>>>,
}

/// Why a container node cannot run: said once, at start.
///
/// # Errors
///
/// Docker is not reachable, or there is no Linux `orrery` to mount.
#[allow(clippy::too_many_lines)]
pub fn containers(
    settings: &NodeSettings,
    node_dir: &Path,
    providers: &[String],
    labels: std::collections::BTreeMap<String, String>,
) -> Result<Arc<Containers>, String> {
    let binary = match &settings.orrery_binary {
        Some(path) => path.clone(),
        None if cfg!(target_os = "linux") => std::env::current_exe()
            .map_err(|e| format!("where is this binary? {e}"))?,
        None => {
            return Err(
                "a container node mounts a Linux `orrery` into each session, and this machine is not Linux: set `node.orrery_binary` to one".to_owned(),
            );
        }
    };
    if !binary.is_file() {
        return Err(format!(
            "`node.orrery_binary` = {} is not a file",
            binary.display()
        ));
    }
    let bin_dir = node_dir.join("bin");
    std::fs::create_dir_all(&bin_dir).map_err(|e| format!("{}: {e}", bin_dir.display()))?;
    // A directory holding only the binary, named `orrery`: what is mounted.
    let mounted = bin_dir.join("orrery");
    if binary != mounted {
        std::fs::copy(&binary, &mounted)
            .map_err(|e| format!("could not stage {}: {e}", binary.display()))?;
    }
    let mut mounts = vec![orrery_runner::ExtraMount {
        source: bin_dir,
        target: BINARY_DIR.to_owned(),
        read_only: true,
    }];
    if let Some(user) = orrery_config::layer::user_dir() {
        let cfg = user.join(orrery_config::CONFIG_FILE);
        if cfg.is_file() {
            // A directory of its own, so the agent sees the configuration
            // and nothing else of `~/.orrery` (no node key, no tokens).
            let dir = node_dir.join("session-config");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::copy(&cfg, dir.join(orrery_config::CONFIG_FILE));
            mounts.push(orrery_runner::ExtraMount {
                source: dir,
                target: CONFIG_DIR.to_owned(),
                read_only: true,
            });
        }
    }
    let mut serve_args = Vec::new();
    for p in providers {
        if let Some(path) = p.strip_prefix("fixture:").map(PathBuf::from)
            && let (Some(dir), Some(name)) = (path.parent(), path.file_name())
        {
            // One directory of streams: every fixture the node was given
            // must sit in the same one.
            if !mounts.iter().any(|m| m.target == FIXTURE_DIR) {
                mounts.push(orrery_runner::ExtraMount {
                    source: dir.to_path_buf(),
                    target: FIXTURE_DIR.to_owned(),
                    read_only: true,
                });
            }
            serve_args.push("--provider".to_owned());
            serve_args.push(format!("fixture:{FIXTURE_DIR}/{}", name.to_string_lossy()));
        } else {
            serve_args.push("--provider".to_owned());
            serve_args.push(p.clone());
        }
    }
    let mut cfg = RunnerConfig {
        cache_root: node_dir.join("caches"),
        mounts,
        publish: vec![SERVE_PORT],
        labels,
        ..RunnerConfig::default()
    };
    if let Some(image) = &settings.image {
        cfg.image.clone_from(image);
    }
    let runner = Runner::connect(cfg).map_err(|e| {
        format!("{e}\n  a container node needs Docker: is it installed and running?")
    })?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("orrery-containers")
        .enable_all()
        .build()
        .map_err(|e| format!("could not start a runtime: {e}"))?;
    rt.block_on(runner.ping())
        .map_err(|e| format!("Docker does not answer ({e}); start it, or set `node.sessions = \"host\"`"))?;
    let workspaces = settings
        .workspaces
        .clone()
        .unwrap_or_else(|| node_dir.join("workspaces"));
    Ok(Arc::new(Containers {
        settings: settings.clone(),
        runner,
        rt: Arc::new(rt),
        registry: node_dir.join("sessions.json"),
        workspaces,
        serve_args,
        held: Mutex::new(Vec::new()),
    }))
}

/// What a container session is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    SettingUp,
    Ready,
    Hibernated,
    Failed(String),
    Ended,
}

/// One container session.
struct Boxed {
    id: String,
    hub: Hub,
    host: Arc<Containers>,
    prepared: Prepared,
    phase: Mutex<Phase>,
    container: Mutex<Option<Container>>,
    link: Mutex<Option<orrery_transport::listener::ws::WsRequests>>,
    inner: Mutex<Option<String>>,
    pending: Mutex<Vec<Request>>,
    first_prompt: Mutex<Option<String>>,
    waking: AtomicBool,
    watch: Mutex<Option<orrery_runner::Watch>>,
}

impl Containers {
    /// Start a session (`sessions.new`): returns at once with the session
    /// on the table; the container comes up behind it, and what is sent
    /// before it is up waits.
    ///
    /// # Errors
    ///
    /// The workspace could not be made.
    pub fn create(self: &Arc<Self>, spec: &NewSession) -> Result<NodeSession, String> {
        let id = chosen_id(spec)?.unwrap_or_else(|| SessionId::new().to_string());
        let prepared = prepare_as(spec, &self.workspaces, &id, None, true)?;
        // The container's user is uid 1000 (the universal image's `orrery`);
        // a node running as root hands it the workspace.
        #[cfg(unix)]
        if crate::cmd::node::is_root() {
            let _ = std::process::Command::new("chown")
                .args(["-R", "1000:1000"])
                .arg(&prepared.workspace)
                .status();
        }
        let boxed = self.boxed(id, prepared, None, Phase::SettingUp, None);
        *boxed.first_prompt.lock().expect("prompt") = spec.prompt.clone();
        self.remember();
        let up = Arc::clone(&boxed);
        self.rt.spawn(async move { up.bring_up(true).await });
        Ok(boxed.node_session())
    }

    /// The sessions a node held before it restarted, hibernated: each comes
    /// back on its next message.
    #[must_use]
    pub fn restore(self: &Arc<Self>) -> Vec<NodeSession> {
        let saved: Vec<Remembered> = std::fs::read_to_string(&self.registry)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let mut out = Vec::new();
        for r in saved {
            let runner = self.runner.clone();
            let id = r.id.clone();
            let found = on(&self.rt, async move { runner.find(&id).await });
            let Some(Ok(Some(container))) = found else {
                tracing::info!(session = %r.id, "its container is gone; forgetting it");
                continue;
            };
            let runner = self.runner.clone();
            let c = container.clone();
            let _ = on(&self.rt, async move { runner.hibernate(&c).await });
            let boxed = self.boxed(r.id, r.prepared, r.inner, Phase::Hibernated, Some(container));
            out.push(boxed.node_session());
        }
        self.remember();
        out
    }

    fn boxed(
        self: &Arc<Self>,
        id: String,
        prepared: Prepared,
        inner: Option<String>,
        phase: Phase,
        container: Option<Container>,
    ) -> Arc<Boxed> {
        let hub = Hub::new(&id);
        let watch = watch_changes(&prepared.workspace, &hub);
        let boxed = Arc::new(Boxed {
            id,
            hub,
            host: Arc::clone(self),
            prepared,
            phase: Mutex::new(phase),
            container: Mutex::new(container),
            link: Mutex::new(None),
            inner: Mutex::new(inner),
            pending: Mutex::new(Vec::new()),
            first_prompt: Mutex::new(None),
            waking: AtomicBool::new(false),
            watch: Mutex::new(watch),
        });
        self.held.lock().expect("held").push(Arc::clone(&boxed));
        let idle = Arc::clone(&boxed);
        self.rt.spawn(async move { idle.idle_loop().await });
        boxed
    }

    fn remember(&self) {
        let rows: Vec<Remembered> = self
            .held
            .lock()
            .expect("held")
            .iter()
            .filter(|b| *b.phase.lock().expect("phase") != Phase::Ended)
            .map(|b| Remembered {
                id: b.id.clone(),
                inner: b.inner.lock().expect("inner").clone(),
                prepared: b.prepared.clone(),
            })
            .collect();
        if let Ok(text) = serde_json::to_string_pretty(&rows) {
            let _ = std::fs::write(&self.registry, text);
        }
    }

    /// Leaving: every container stops (its writable layer and workspace
    /// stay); the next node finds them hibernated.
    pub fn leave(&self) {
        let held: Vec<Arc<Boxed>> = self.held.lock().expect("held").clone();
        for b in held {
            b.hibernate_now();
        }
        self.remember();
    }
}

impl Boxed {
    fn node_session(self: &Arc<Self>) -> NodeSession {
        let mut node = NodeSession::new(
            self.id.clone(),
            self.hub.clone(),
            Arc::new(Control(Arc::clone(self))) as Arc<dyn ControlHandler>,
        );
        node.label = Some(self.prepared.workspace.display().to_string());
        node.repo.clone_from(&self.prepared.repo);
        let ending = Arc::clone(self);
        node.on_end = Some(Arc::new(move || ending.end()));
        node
    }

    fn set(&self, phase: Phase) {
        *self.phase.lock().expect("phase") = phase;
    }

    fn phase(&self) -> Phase {
        self.phase.lock().expect("phase").clone()
    }

    fn report(&self, value: serde_json::Value) {
        self.hub.publish_agui(vec![orrery_agui::AguiEvent::Custom {
            name: SETUP_EVENT.to_owned(),
            value,
        }]);
    }

    /// Start (or resume) the container, set it up, start `serve` inside and
    /// bridge it. Runs on the containers' runtime.
    async fn bring_up(self: Arc<Self>, fresh: bool) {
        let runner = self.host.runner.clone();
        let mut heal: Option<String> = None;
        if fresh {
            self.report(serde_json::json!({ "phase": "resolving" }));
            let resolved = match orrery_runner::manifest::resolve(&self.prepared.workspace) {
                Ok(r) => r,
                Err(e) => return self.fail(format!("{e}")),
            };
            let manifest = resolved.manifest;
            let limits = orrery_runner::Limits::default()
                .with(&manifest.resources, &orrery_runner::Limits::default());
            self.report(serde_json::json!({ "phase": "starting", "image": runner.config().image }));
            let container = match runner
                .start(&self.id, &self.prepared.workspace, &manifest, &limits)
                .await
            {
                Ok(c) => c,
                Err(e) => return self.fail(format!("the session's container did not start: {e}")),
            };
            self.report(serde_json::json!({
                "phase": "started",
                "image": container.image,
                "from_cache": container.from_cache,
            }));
            let hub = self.hub.clone();
            let mut tail: Vec<String> = Vec::new();
            let report = {
                let tail = &mut tail;
                runner
                    .setup(&container, &manifest, &mut |line| {
                        tail.push(line.text.clone());
                        if tail.len() > 60 {
                            tail.remove(0);
                        }
                        hub.publish_agui(vec![orrery_agui::AguiEvent::Custom {
                            name: SETUP_EVENT.to_owned(),
                            value: serde_json::json!({ "phase": "install", "line": line.text }),
                        }]);
                    })
                    .await
            };
            *self.container.lock().expect("container") = Some(container);
            match report {
                Ok(r) => {
                    self.report(serde_json::json!({ "phase": "setup", "report": r }));
                    if !r.ok {
                        heal = Some(self_heal_brief(&r, &tail, &manifest));
                    }
                }
                Err(e) => {
                    heal = Some(self_heal_brief_text(&format!("{e}"), &tail, &manifest));
                }
            }
        } else {
            let Some(c) = self.container.lock().expect("container").clone() else {
                return self.fail("the session's container is gone".to_owned());
            };
            if let Err(e) = runner.resume(&c).await {
                return self.fail(format!("the session's container did not resume: {e}"));
            }
            self.report(serde_json::json!({ "phase": "resumed" }));
        }
        if let Err(e) = self.serve_and_bridge().await {
            return self.fail(e);
        }
        self.set(Phase::Ready);
        self.waking.store(false, Ordering::SeqCst);
        self.host.remember();
        self.report(serde_json::json!({ "phase": "ready" }));
        // The brief first, then the person's own first words, then whatever
        // arrived while the container came up.
        if let Some(brief) = heal {
            self.report(serde_json::json!({ "phase": "self-heal", "brief": brief }));
            self.forward_quiet(self.submit(brief)).await;
        }
        let first = self.first_prompt.lock().expect("prompt").take();
        if let Some(prompt) = first {
            self.forward_quiet(self.submit(prompt)).await;
        }
        let queued: Vec<Request> = std::mem::take(&mut *self.pending.lock().expect("pending"));
        for r in queued {
            self.forward_quiet(r).await;
        }
    }

    fn submit(&self, text: String) -> Request {
        Request::TurnSubmit {
            id: ReqId::new(),
            session: self.id.parse().unwrap_or_else(|_| SessionId::new()),
            input: UserInput::text(text),
        }
    }

    /// Send a request the node itself queued, from the containers' runtime.
    async fn forward_quiet(&self, request: Request) {
        let link = self.link.lock().expect("link").clone();
        let sent = match link {
            Some(link) => link.request(&request).await.map(|_| ()),
            None => Err(TransportError::Closed),
        };
        if let Err(e) = sent {
            tracing::warn!(session = %self.id, error = %e, "a queued request did not reach the session");
        }
    }

    fn fail(&self, why: String) {
        tracing::warn!(session = %self.id, %why, "container session failed");
        self.report(serde_json::json!({ "phase": "failed", "error": why }));
        self.set(Phase::Failed(why));
        self.waking.store(false, Ordering::SeqCst);
    }

    async fn serve_and_bridge(self: &Arc<Self>) -> Result<(), String> {
        let runner = self.host.runner.clone();
        let Some(c) = self.container.lock().expect("container").clone() else {
            return Err("the session's container is gone".to_owned());
        };
        let inner = self.inner.lock().expect("inner").clone();
        let mut line = format!(
            "mkdir -p \"$HOME/.orrery\"; cp {CONFIG_DIR}/config.toml \"$HOME/.orrery/config.toml\" 2>/dev/null; git config --global --add safe.directory '*' 2>/dev/null; ORRERY_NO_WATCH=1 exec {BINARY_DIR}/orrery"
        );
        for a in &self.host.serve_args {
            line.push(' ');
            line.push_str(&shell_quote(a));
        }
        if let Some(inner) = &inner {
            line.push_str(&format!(" --resume {}", shell_quote(inner)));
        }
        line.push_str(&format!(
            " serve --listen 0.0.0.0:{SERVE_PORT} >> /tmp/orrery-serve.log 2>&1"
        ));
        runner
            .spawn(&c, &["sh".to_owned(), "-lc".to_owned(), line], &[])
            .await
            .map_err(|e| format!("`orrery serve` did not start in the container: {e}"))?;
        let deadline = tokio::time::Instant::now() + SERVE_WAIT;
        let mut last_error = "its port was not published".to_owned();
        let client = loop {
            let port = runner.host_port(&c, SERVE_PORT).await.ok().flatten();
            if let Some(port) = port {
                let hello = orrery_transport::frame::Hello {
                    session: inner.clone(),
                    client: Some("orrery-node".to_owned()),
                    // The node draws for every client it fans out to: it is
                    // on the inner consent board, and its clients answer.
                    draws: Some(everything_drawn()),
                    ..orrery_transport::frame::Hello::default()
                };
                let url = format!("ws://127.0.0.1:{port}{}", orrery_transport::listener::ws::PATH);
                match orrery_transport::listener::ws::connect(&url, hello, None).await {
                    Ok(client) => break client,
                    Err(e) => last_error = e.to_string(),
                }
            }
            if tokio::time::Instant::now() >= deadline {
                let mut log = String::new();
                let _ = runner
                    .exec(&c, "tail -n 20 /tmp/orrery-serve.log", None, &mut |l| {
                        log.push_str(&l.text);
                        log.push('\n');
                    })
                    .await;
                return Err(format!(
                    "`orrery serve` in the container did not answer within {}s ({last_error}); it said:\n{log}",
                    SERVE_WAIT.as_secs()
                ));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        let inner_id = client.ack().session.clone();
        if let Some(id) = &inner_id {
            *self.inner.lock().expect("inner") = Some(id.clone());
        }
        let (mut frames, requests) = client.into_split();
        *self.link.lock().expect("link") = Some(requests);
        let me = Arc::clone(self);
        let rename = inner_id.unwrap_or_default();
        tokio::spawn(async move {
            while let Some(frame) = frames.next_frame().await {
                let event = retag(frame.event, &rename, &me.id);
                me.hub.publish_agui(vec![event]);
            }
            // The serve went away. On purpose (hibernate, end) the phase says
            // so already; otherwise the container stopped under the session.
            let mut phase = me.phase.lock().expect("phase");
            if *phase == Phase::Ready {
                *phase = Phase::Hibernated;
                drop(phase);
                me.link.lock().expect("link").take();
                tracing::warn!(session = %me.id, "the session's serve stopped; it restarts on the next message");
            }
        });
        Ok(())
    }

    /// Hand a request to the `serve` inside, and wait for its reply.
    fn forward(&self, request: Request) -> Result<serde_json::Value, TransportError> {
        let link = self.link.lock().expect("link").clone();
        let Some(link) = link else {
            return Err(TransportError::Refused(
                "the session is not connected to its container yet".to_owned(),
            ));
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.host.rt.spawn(async move {
            let _ = tx.send(link.request(&request).await);
        });
        rx.recv_timeout(Duration::from_secs(40))
            .map_err(|_| TransportError::Refused("the session's container did not answer".to_owned()))?
    }

    fn wake(self: &Arc<Self>) {
        if self.waking.swap(true, Ordering::SeqCst) {
            return;
        }
        self.set(Phase::SettingUp);
        let up = Arc::clone(self);
        self.host.rt.spawn(async move { up.bring_up(false).await });
    }

    fn hibernate_now(&self) {
        let phase = self.phase();
        if matches!(phase, Phase::Ended | Phase::Hibernated) {
            return;
        }
        self.set(Phase::Hibernated);
        self.link.lock().expect("link").take();
        if let Some(c) = self.container.lock().expect("container").clone() {
            let runner = self.host.runner.clone();
            let _ = on(&self.host.rt, async move { runner.hibernate(&c).await });
        }
    }

    async fn idle_loop(self: Arc<Self>) {
        // `ORRERY_NODE_IDLE_SECS`: a test's knob, so hibernation is seen in
        // seconds rather than the minutes `node.idle_minutes` counts.
        let idle = std::env::var("ORRERY_NODE_IDLE_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .map_or_else(
                || Duration::from_secs(self.host.settings.idle_minutes.saturating_mul(60)),
                Duration::from_secs,
            );
        let tick = (idle / 4).clamp(Duration::from_millis(200), Duration::from_secs(30));
        loop {
            tokio::time::sleep(tick).await;
            match self.phase() {
                Phase::Ended => return,
                Phase::Ready => {}
                _ => continue,
            }
            let busy = matches!(
                self.hub.state(),
                orrery_transport::RunState::Running | orrery_transport::RunState::Waiting
            );
            let quiet = self
                .hub
                .idle_ms()
                .is_none_or(|ms| u128::from(ms) >= idle.as_millis());
            if !busy && quiet && self.hub.client_count() == 0 {
                tracing::info!(session = %self.id, "idle: hibernating its container");
                self.set(Phase::Hibernated);
                self.link.lock().expect("link").take();
                let held = self.container.lock().expect("container").clone();
                if let Some(c) = held
                    && let Err(e) = self.host.runner.hibernate(&c).await
                {
                    tracing::warn!(error = %e, "hibernate failed");
                }
                self.report(serde_json::json!({ "phase": "hibernated" }));
            }
        }
    }

    fn end(&self) {
        self.set(Phase::Ended);
        self.link.lock().expect("link").take();
        self.watch.lock().expect("watch").take();
        if let Some(c) = self.container.lock().expect("container").take() {
            let runner = self.host.runner.clone();
            if let Some(Err(e)) = on(&self.host.rt, async move { runner.destroy(&c).await }) {
                tracing::warn!(error = %e, "the session's container was not removed");
            }
        }
        if !self.host.settings.keep_workspace {
            self.prepared.remove();
        }
        self.host
            .held
            .lock()
            .expect("held")
            .retain(|b| b.id != self.id);
        self.host.remember();
    }
}

/// Run `fut` on the containers' runtime and wait for it from any thread,
/// async or not (a nested `block_on` would panic on a runtime thread).
/// `None` when it took longer than a minute.
fn on<T: Send + 'static>(
    rt: &tokio::runtime::Runtime,
    fut: impl std::future::Future<Output = T> + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    rt.spawn(async move {
        let _ = tx.send(fut.await);
    });
    rx.recv_timeout(Duration::from_secs(60)).ok()
}

/// The control surface of a container session.
struct Control(Arc<Boxed>);

impl ControlHandler for Control {
    fn control(&self, request: Request) -> Result<serde_json::Value, TransportError> {
        let me = &self.0;
        let waits = matches!(
            request,
            Request::TurnSubmit { .. } | Request::RunSend { .. }
        );
        match me.phase() {
            Phase::Ready => me.forward(request),
            Phase::SettingUp if waits => {
                me.pending.lock().expect("pending").push(request);
                Ok(serde_json::json!({ "queued": true, "why": "the session's container is being set up" }))
            }
            Phase::Hibernated if waits => {
                me.pending.lock().expect("pending").push(request);
                me.wake();
                Ok(serde_json::json!({ "queued": true, "why": "the session's container is resuming" }))
            }
            Phase::SettingUp => Err(TransportError::Refused(
                "the session's container is being set up; send it a message, and it runs once the container is ready".to_owned(),
            )),
            Phase::Hibernated => {
                me.wake();
                Err(TransportError::Refused(
                    "the session was hibernated; it is resuming now, try again in a moment".to_owned(),
                ))
            }
            Phase::Failed(why) => Err(TransportError::Refused(format!(
                "the session's container failed: {why}"
            ))),
            Phase::Ended => Err(TransportError::Refused("the session has ended".to_owned())),
        }
    }
}

/// Every element there is: the node draws for whichever client it fans out
/// to, so it declares them all (decision 0042: the inner `serve` refuses a
/// client missing a required one).
fn everything_drawn() -> Vec<String> {
    let mut all: Vec<String> = orrery_ext_api::elements::CORE
        .iter()
        .chain(orrery_proto::ELEMENTS)
        .chain(orrery_ext_api::elements::REQUIRED_TO_RUN)
        .map(|e| (*e).to_owned())
        .collect();
    all.sort();
    all.dedup();
    all
}

/// The inner session's id in a frame, made the node's: `RUN_STARTED` and
/// `RUN_FINISHED` carry a `threadId` a client may send back.
fn retag(event: orrery_agui::AguiEvent, from: &str, to: &str) -> orrery_agui::AguiEvent {
    if from.is_empty() || from == to {
        return event;
    }
    let Ok(mut value) = serde_json::to_value(&event) else {
        return event;
    };
    if let Some(obj) = value.as_object_mut()
        && obj.get("threadId").and_then(serde_json::Value::as_str) == Some(from)
    {
        obj.insert("threadId".to_owned(), to.into());
        return serde_json::from_value(value).unwrap_or(event);
    }
    event
}

fn shell_quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./:=@".contains(c))
    {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// The first turn of a session whose setup failed (decision 0046 §1, in the
/// manner of decision 0034's briefs).
#[must_use]
pub fn self_heal_brief(
    report: &orrery_runner::SetupReport,
    tail: &[String],
    manifest: &orrery_runner::EnvironmentManifest,
) -> String {
    let failed = report
        .steps
        .iter()
        .find(|s| s.exit_code != 0)
        .map_or_else(
            || "the setup".to_owned(),
            |s| format!("`{}` in `{}` (exit {})", s.cmd, s.dir, s.exit_code),
        );
    self_heal_brief_text(&failed, tail, manifest)
}

/// [`self_heal_brief`] from words.
#[must_use]
pub fn self_heal_brief_text(
    failed: &str,
    tail: &[String],
    manifest: &orrery_runner::EnvironmentManifest,
) -> String {
    let output = tail.join("\n");
    let proposed = orrery_runner::manifest::propose(manifest);
    format!(
        "Before anything else: this repository's environment did not set up. {failed} failed. Its last output:\n\n```\n{output}\n```\n\n\
         1. Install what is missing so the project builds and its tests run (use the shell; you are in the session's container, at /work).\n\
         2. Then write `.orrery/environment.toml` so the next session sets up with no help. Start from what was detected, below; keep only what you verified, and add the installs you needed:\n\n```toml\n{proposed}```\n\n\
         3. Say in one line what was wrong and what the file now does. The person sees the file as an edit and decides whether to commit it."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_url_gets_one_clone_directory() {
        assert!(is_url("https://github.com/o/r.git"));
        assert!(is_url("git@github.com:o/r.git"));
        assert!(!is_url("C:\\work\\r"));
        let a = clone_dir_name("https://github.com/o/r.git");
        assert!(a.starts_with("r-"), "{a}");
        assert_eq!(a, clone_dir_name("https://github.com/o/r.git"));
        assert_ne!(a, clone_dir_name("https://gitlab.com/o/r.git"));
    }

    #[test]
    fn retag_names_the_nodes_session() {
        let ev = orrery_agui::AguiEvent::RunStarted {
            thread_id: "inner".into(),
            run_id: "r".into(),
        };
        let out = serde_json::to_value(retag(ev, "inner", "outer")).unwrap();
        assert_eq!(out["threadId"], "outer");
    }

    #[test]
    fn the_brief_quotes_the_failure_and_the_proposal() {
        let brief = self_heal_brief_text(
            "`npm ci` in `.` (exit 1)",
            &["npm ERR! missing lockfile".to_owned()],
            &orrery_runner::EnvironmentManifest::default(),
        );
        assert!(brief.contains("npm ERR! missing lockfile"));
        assert!(brief.contains(".orrery/environment.toml"));
        assert!(brief.contains("`npm ci`"));
    }
}
