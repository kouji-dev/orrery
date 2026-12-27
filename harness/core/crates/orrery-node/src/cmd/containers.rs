//! A session in a container: one Docker container or pod per session, its
//! bridge, its extension cache and its moves. Split out of
//! [`super::node_sessions`], whose module doc tells the whole story.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use orrery_config::node::{NodeSettings, SessionsWhere};
use orrery_config::session::SessionSettings;
use orrery_proto::{ReqId, Request, SessionId, UserInput};
use orrery_runner::{Container, ExtraMount, Runner, RunnerConfig, SessionRunner};
use orrery_transport::listener::ControlHandler;
#[cfg(feature = "cloud")]
use orrery_transport::node::RepoInfo;
use orrery_transport::node::{NewSession, NodeSession, Sessions};
use orrery_transport::{Hub, TransportError};
use serde::{Deserialize, Serialize};

use super::node_limits::{self, Action, Diagnosis};

use super::node_sessions::*;

// ------------------------------------------------------------ containers

/// The container sessions a node remembers, in its directory.
pub const CONTAINER_SESSIONS: &str = "sessions.json";

/// Each container session's state directory, `<node dir>/container-state/<id>`,
/// mounted at [`orrery_runner::runner::SESSION_STATE`]: its `serve`'s session
/// store, which the node replicates as it does a host session's (platform
/// decision 0013).
pub const CONTAINER_STATE: &str = "container-state";

/// In a pod session's `container-state/<id>`: the store was copied off its
/// volume as the session ended, so it is the latest, and replication pushes
/// what the pod never did (`cloud_sync::via_of`).
pub const POD_ENDED: &str = "pod-ended";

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
    /// When it hibernated (Unix seconds), for `node.retain_days`.
    #[serde(default)]
    pub hibernated_at: Option<i64>,
    /// It has no container: the next message starts a fresh one on its
    /// workspace and resumes its `serve` (a session that moved here, or one
    /// whose snapshot let its volume go).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
}

/// Every container session a node holds, and how to start one: through
/// Docker (`node.sessions = "container"`) or a cluster (`"k8s"`), the same
/// [`SessionRunner`] either way.
pub struct Containers {
    settings: NodeSettings,
    runner: Arc<dyn SessionRunner>,
    rt: Arc<tokio::runtime::Runtime>,
    registry: PathBuf,
    /// `<node dir>/container-state`: each session's `serve` state.
    state_dir: PathBuf,
    /// The node's directory.
    node_dir: PathBuf,
    /// The workspace lives in the session (a pod's volume), not on the node:
    /// the `serve` inside watches it and its changes come over the bridge
    /// (decision 0046 §6), and a move copies it out first.
    remote_workspace: bool,
    /// The extension cache's hash for this node's extensions, once filled;
    /// moved by an install or a removal ([`Containers::extensions_loop`]).
    ext_hash: Mutex<Option<String>>,
    /// Where installs land (`~/.orrery/extensions`), and the extension cache:
    /// `node.k8s.extension_cache_dir` on a cluster, `<node dir>/extension-cache`
    /// for Docker (decision 0064).
    ext_cache: Option<(PathBuf, PathBuf)>,
    /// `~/.orrery/node/setup/<session>.jsonl`: every `orrery.session.setup`
    /// event, so a client joining after setup (past the ring, or after the
    /// node restarted) still sees how its environment was made.
    setup_dir: PathBuf,
    workspaces: PathBuf,
    /// The node's own `--provider` flags, rewritten for inside the container.
    serve_args: Vec<String>,
    held: Mutex<Vec<Arc<Boxed>>>,
    /// `[session]`: the defaults every container session starts with.
    session: SessionSettings,
    /// The machine's memory as Docker sees it, when it said.
    machine_ram: Option<u64>,
    /// [`orrery_runner::Limits::from_config`] of `[node]`, `[session]` and the machine.
    base: orrery_runner::Limits,
    /// The node's session table, so the sweep can end a session.
    table: OnceLock<Weak<Sessions>>,
    /// The instance's free disk, in percent, at its last reading.
    disk_free: Mutex<Option<u8>>,
    /// The instance-disk step last acted on ([`node_limits::instance_disk`]).
    disk_level: AtomicU8,
}

/// Why a container node cannot run: said once, at start.
///
/// `node.sessions = "container"` runs sessions through Docker,
/// `"k8s"` through the cluster the node runs in (platform decision 0015).
/// Neither ever falls back to running sessions on the host.
///
/// # Errors
///
/// Docker (or the cluster) is not reachable, there is no Linux `orrery` to
/// mount, or this build has no cluster runner: each names the fix.
pub fn containers(
    settings: &NodeSettings,
    session: &SessionSettings,
    node_dir: &Path,
    providers: &[String],
    labels: std::collections::BTreeMap<String, String>,
) -> Result<Arc<Containers>, String> {
    // No configuration is mounted: each session's is rendered when its
    // `serve` starts ([`render_session_config`], security review H2), so the
    // cloud's keys reach it as they change and no other provider's do.
    // What an older node left on disk (the whole decrypted file) goes.
    let _ = std::fs::remove_dir_all(node_dir.join("session-config"));
    if settings.sessions == SessionsWhere::K8s
        && orrery_runner::egress::allowed(&session.network).is_some()
    {
        tracing::warn!(
            "session.network = \"{}\" is not enforced on a cluster: its sessions reach every public host; filter them with your cluster's own egress policy",
            session.network.as_key()
        );
    }
    let (serve_args, fixtures) = serve_args_for(providers);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("orrery-containers")
        .enable_all()
        .build()
        .map_err(|e| format!("could not start a runtime: {e}"))?;
    let (runner, remote_workspace): (Arc<dyn SessionRunner>, bool) = match settings.sessions {
        SessionsWhere::K8s => (
            cluster_runner(settings, session, node_dir, fixtures, labels, &rt)?,
            true,
        ),
        _ => (
            Arc::new(docker_runner(settings, node_dir, fixtures, labels)?),
            false,
        ),
    };
    rt.block_on(runner.ping()).map_err(|e| match settings.sessions {
        SessionsWhere::K8s => format!(
            "the cluster does not answer ({e}); run the node in it with the chart's ServiceAccount (deploy/helm/orrery) or a kubeconfig `kubectl version` answers with, or set `node.sessions = \"container\"`"
        ),
        _ => format!("Docker does not answer ({e}); start it, or set `node.sessions = \"host\"`"),
    })?;
    let ext_cache = match settings.sessions {
        SessionsWhere::K8s => settings.k8s.extension_cache_dir.clone(),
        _ => Some(node_dir.join(EXTENSION_CACHE)),
    };
    let ext_cache = orrery_config::layer::user_dir()
        .map(|u| u.join("extensions"))
        .zip(ext_cache);
    let ext_hash = match &ext_cache {
        Some((installed, dir)) => fill_extension_cache(installed, dir)?,
        None => None,
    };
    let containers = Containers::over(
        runner,
        rt,
        settings,
        session,
        node_dir,
        serve_args,
        remote_workspace,
        (ext_cache, ext_hash),
    )?;
    if remote_workspace {
        *pods().lock().expect("pods") = Arc::downgrade(&containers);
    }
    Ok(containers)
}

/// A Docker node's extension cache, `<node dir>/extension-cache`, mounted
/// read-only at [`EXTENSION_CACHE_DIR`] in each container (decision 0064).
pub const EXTENSION_CACHE: &str = "extension-cache";

/// The pod sessions of this process's node, for the replication.
fn pods() -> &'static Mutex<Weak<Containers>> {
    static PODS: OnceLock<Mutex<Weak<Containers>>> = OnceLock::new();
    PODS.get_or_init(Mutex::default)
}

/// Whether this process's node runs its sessions as pods.
#[must_use]
pub fn runs_pods() -> bool {
    pods().lock().expect("pods").strong_count() > 0
}

/// Where a pod session's store is now (decision 0064).
pub enum PodStore {
    /// Its `serve` is up: the outbox is driven over the bridge.
    Live(orrery_transport::listener::ws::WsRequests),
    /// Its volume holds the store and no `serve` runs: wait for the next.
    Wait,
    /// Its volume went (a snapshot): the node's copy is the store.
    Copy,
}

/// How the pod session `id` this node holds is replicated; `None`: not one.
#[must_use]
pub fn pod_store(id: &str) -> Option<PodStore> {
    let host = pods().lock().expect("pods").upgrade()?;
    let b = host
        .held
        .lock()
        .expect("held")
        .iter()
        .find(|b| b.id == id)
        .cloned()?;
    let phase = b.phase();
    let link = b.link.lock().expect("link").clone();
    Some(match (phase, link) {
        (Phase::Ready, Some(link)) if b.inner.lock().expect("inner").is_some() => {
            PodStore::Live(link)
        }
        (Phase::Hibernated, _) if b.container.lock().expect("container").is_none() => {
            PodStore::Copy
        }
        _ => PodStore::Wait,
    })
}

/// The pod sessions whose `serve` is up, as `(id, the id inside)`.
#[must_use]
pub fn live_pods() -> Vec<(String, String)> {
    let Some(host) = pods().lock().expect("pods").upgrade() else {
        return Vec::new();
    };
    let held = host.held.lock().expect("held").clone();
    held.iter()
        .filter(|b| b.phase() == Phase::Ready && b.link.lock().expect("link").is_some())
        .filter_map(|b| Some((b.id.clone(), b.inner.lock().expect("inner").clone()?)))
        .collect()
}

/// The node's `--provider` flags as a session's `serve` takes them, and the
/// fixture directories they name: each mounted (Docker) or copied (a pod)
/// once, as `<FIXTURE_DIR>/<n>`. A node given fixtures from two directories
/// (found running the stack) must not lose the second.
fn serve_args_for(providers: &[String]) -> (Vec<String>, Vec<ExtraMount>) {
    let mut serve_args = Vec::new();
    let mut fixtures: Vec<ExtraMount> = Vec::new();
    for p in providers {
        if let Some(path) = p.strip_prefix("fixture:").map(PathBuf::from)
            && let (Some(dir), Some(name)) = (path.parent(), path.file_name())
        {
            let n = match fixtures.iter().position(|m| m.source == dir) {
                Some(n) => n,
                None => {
                    fixtures.push(ExtraMount {
                        source: dir.to_path_buf(),
                        target: fixture_mount(fixtures.len()),
                        read_only: true,
                    });
                    fixtures.len() - 1
                }
            };
            serve_args.push("--provider".to_owned());
            serve_args.push(format!(
                "fixture:{}/{}",
                fixture_mount(n),
                name.to_string_lossy()
            ));
        } else {
            serve_args.push("--provider".to_owned());
            serve_args.push(p.clone());
        }
    }
    (serve_args, fixtures)
}

/// Docker's runner: the node's Linux binary and the fixtures mounted into
/// each container.
fn docker_runner(
    settings: &NodeSettings,
    node_dir: &Path,
    fixtures: Vec<ExtraMount>,
    labels: std::collections::BTreeMap<String, String>,
) -> Result<Runner, String> {
    let binary = match &settings.orrery_binary {
        Some(path) => path.clone(),
        None if <orrery_platform::Os as orrery_platform::Target>::IS_LINUX => {
            std::env::current_exe().map_err(|e| format!("where is this binary? {e}"))?
        }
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
        // Renamed into place: a container still running the old copy keeps it
        // (written over, a running program refuses with "text file busy").
        let new = bin_dir.join("orrery.new");
        std::fs::copy(&binary, &new)
            .and_then(|_| std::fs::rename(&new, &mounted))
            .map_err(|e| format!("could not stage {}: {e}", binary.display()))?;
    }
    let installed = orrery_config::layer::user_dir().map(|u| u.join("extensions"));
    let shipped = shipped_extensions(&binary, installed.as_deref())?;
    let point = bin_dir.join("extensions");
    std::fs::create_dir_all(&point).map_err(|e| format!("{}: {e}", point.display()))?;
    let ext_cache = node_dir.join(EXTENSION_CACHE);
    std::fs::create_dir_all(&ext_cache).map_err(|e| format!("{}: {e}", ext_cache.display()))?;
    let mut mounts = vec![
        ExtraMount {
            source: bin_dir,
            target: BINARY_DIR.to_owned(),
            read_only: true,
        },
        // The node's extensions by hash, linked in by the `serve` line.
        ExtraMount {
            source: ext_cache,
            target: EXTENSION_CACHE_DIR.to_owned(),
            read_only: true,
        },
    ];
    if let Some(source) = shipped {
        mounts.push(ExtraMount {
            source,
            target: format!("{BINARY_DIR}/extensions"),
            read_only: true,
        });
    }
    mounts.extend(fixtures);
    let mut cfg = RunnerConfig {
        cache_root: node_dir.join("caches"),
        session_state: Some(node_dir.join(CONTAINER_STATE)),
        mounts,
        publish: vec![SERVE_PORT],
        labels,
        // A session's egress gate is this program too (`node::run`).
        gate: ["/opt/orrery/orrery", "node", "run"]
            .map(str::to_owned)
            .to_vec(),
        ..RunnerConfig::default()
    };
    if let Some(image) = &settings.image {
        cfg.image.clone_from(image);
    }
    Runner::connect(cfg)
        .map_err(|e| format!("{e}\n  a container node needs Docker: is it installed and running?"))
}

/// The extensions folder beside a container node's binary, mounted at
/// `/opt/orrery/extensions` and named to `serve` by `ORRERY_SHIPPED_DIR`
/// (decision 0069): a build's (`dev-extensions --shipped --no-install`). A
/// released binary has none beside it (they are installed on their own, plan
/// 44): `None`, and sessions get the node's own, `installed`, through the
/// extension cache.
///
/// # Errors
///
/// Neither holds an extension: a session would have no tool and no model.
fn shipped_extensions(binary: &Path, installed: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let shipped = binary.parent().unwrap_or(Path::new(".")).join("extensions");
    if shipped.is_dir() {
        return Ok(Some(shipped));
    }
    if installed.is_some_and(|dir| tree_hash(dir).is_some()) {
        if !<orrery_platform::Os as orrery_platform::Target>::IS_LINUX {
            tracing::warn!(
                "no `extensions/` folder beside {}: container sessions get this machine's installed extensions, which run only if they are Linux builds; build them there with `cargo xtask dev-extensions --shipped --no-install --profile release --target <linux triple>`",
                binary.display()
            );
        }
        return Ok(None);
    }
    Err(
        "no extension is installed on this node, so a container session would have no tools and no model: run `orrery install builtin --yes` and `orrery install anthropic --yes` (or your provider) as the node's user, then start the node again".to_owned(),
    )
}

/// The cluster's runner (`node.sessions = "k8s"`): `orrery` comes from
/// `node.k8s.orrery_image`, the fixtures are copied into each pod, and each
/// session's state is copied to `container-state/<id>` when it hibernates.
#[cfg(feature = "k8s")]
fn cluster_runner(
    settings: &NodeSettings,
    session: &SessionSettings,
    node_dir: &Path,
    fixtures: Vec<ExtraMount>,
    labels: std::collections::BTreeMap<String, String>,
    rt: &tokio::runtime::Runtime,
) -> Result<Arc<dyn SessionRunner>, String> {
    use orrery_runner::k8s::{K8sConfig, K8sRunner};
    // A cluster has no one machine's memory: limits from the keys alone.
    let base = orrery_runner::Limits::from_config(settings, session, None)?;
    let mut cfg = K8sConfig::from_settings(&settings.k8s, base);
    if let Some(image) = &settings.image {
        cfg.image.clone_from(image);
    }
    cfg.copies = fixtures;
    cfg.session_state = Some(node_dir.join(CONTAINER_STATE));
    cfg.labels = labels;
    let runner = rt.block_on(K8sRunner::connect(cfg)).map_err(|e| {
        format!("{e}\n  a `node.sessions = \"k8s\"` node runs in the cluster (deploy/helm/orrery), or where `kubectl` reaches it")
    })?;
    Ok(Arc::new(runner))
}

/// This build has no cluster runner: said, never a host fallback.
#[cfg(not(feature = "k8s"))]
fn cluster_runner(
    _settings: &NodeSettings,
    _session: &SessionSettings,
    _node_dir: &Path,
    _fixtures: Vec<ExtraMount>,
    _labels: std::collections::BTreeMap<String, String>,
    _rt: &tokio::runtime::Runtime,
) -> Result<Arc<dyn SessionRunner>, String> {
    Err(NO_CLUSTER_RUNNER.to_owned())
}

/// What a build without the `k8s` feature says to `node.sessions = "k8s"`.
#[cfg(not(feature = "k8s"))]
pub const NO_CLUSTER_RUNNER: &str = "`node.sessions = \"k8s\"` runs sessions as pods, and this `orrery` was built without the cluster runner: install the release build (it has it), or build with `cargo build -p orrery-cli --features k8s`; or set `node.sessions = \"container\"` (Docker) or `\"host\"`";

/// Fill the extension cache (platform decision 0015 §3) with this node's
/// extensions, `<dir>/<hash>/extensions`, the hash of what is installed:
/// every session pod mounts the volume read-only and links its profile's
/// copy, so a claim installs nothing. `None`: the node has no extensions.
///
/// # Errors
///
/// The directory cannot be written, naming the key.
fn fill_extension_cache(installed: &Path, dir: &Path) -> Result<Option<String>, String> {
    let Some(hash) = tree_hash(installed) else {
        return Ok(None);
    };
    let at = dir.join(&hash);
    if at.join("extensions").is_dir() {
        return Ok(Some(hash));
    }
    let tmp = dir.join(format!(".{hash}.tmp"));
    let _ = std::fs::remove_dir_all(&tmp);
    copy_tree(installed, &tmp.join("extensions"))
        .and_then(|()| std::fs::rename(&tmp, &at))
        .map_err(|e| {
            format!(
                "the extension cache {}: could not fill it ({e}); on a cluster, mount the extension cache volume at `node.k8s.extension_cache_dir` read-write, or unset the key",
                dir.display()
            )
        })?;
    Ok(Some(hash))
}

/// What the extension loop compares: the user configuration's text and each
/// installed file's path, size and time. Cheap: nothing is read but the file.
fn extensions_stamp(installed: &Path) -> String {
    let config = installed.with_file_name(orrery_config::CONFIG_FILE);
    let mut stamp = std::fs::read_to_string(config).unwrap_or_default();
    let mut stack = vec![installed.to_path_buf()];
    let mut files = Vec::new();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                stack.push(e.path());
            } else {
                files.push(format!(
                    "{}|{}|{:?}",
                    e.path().display(),
                    meta.len(),
                    meta.modified().ok()
                ));
            }
        }
    }
    files.sort();
    stamp.push_str(&files.join("\n"));
    stamp
}

/// How often the extension loop looks when no watch event woke it: the
/// fallback for a watch that could not start or missed a change.
const EXT_POLL: Duration = Duration::from_secs(30);

/// How long the extension loop waits after a watch event before it looks, so
/// one install's many writes cost one walk.
const EXT_SETTLE: Duration = Duration::from_millis(500);

/// A watch on the installed extensions (recursive) and the user
/// configuration beside them: each change wakes the receiver. The watcher is
/// `None` when it could not start (a missing folder, no inotify slots); the
/// receiver then never wakes and the loop polls every [`EXT_POLL`].
fn extensions_watch(
    installed: &Path,
) -> (
    Option<notify::RecommendedWatcher>,
    tokio::sync::mpsc::Receiver<()>,
) {
    use notify::Watcher as _;
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if !matches!(&event, Ok(e) if matches!(e.kind, notify::EventKind::Access(_))) {
            let _ = tx.try_send(());
        }
    })
    .and_then(|mut w| {
        w.watch(installed, notify::RecursiveMode::Recursive)?;
        // The configuration is a single file: a lost watch on it (an editor's
        // rename) is caught by the poll.
        let _ = w.watch(
            &installed.with_file_name(orrery_config::CONFIG_FILE),
            notify::RecursiveMode::NonRecursive,
        );
        Ok(w)
    });
    match watcher {
        Ok(w) => (Some(w), rx),
        Err(e) => {
            tracing::debug!(error = %e, dir = %installed.display(), "no extension watch; polling");
            (None, rx)
        }
    }
}

/// A hash of every file under `dir` (path, size, contents). `None`: empty
/// or missing.
fn tree_hash(dir: &Path) -> Option<String> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                files.push(p);
            }
        }
    }
    if files.is_empty() {
        return None;
    }
    files.sort();
    let mut h = blake3::Hasher::new();
    for f in files {
        let rel = f
            .strip_prefix(dir)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace('\\', "/");
        h.update(rel.as_bytes());
        h.update(&std::fs::read(&f).unwrap_or_default());
    }
    Some(h.finalize().to_hex()[..16].to_owned())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}

impl Containers {
    /// The node's container sessions over `runner`.
    ///
    /// # Errors
    ///
    /// Limits the keys cannot make.
    #[allow(clippy::too_many_arguments)]
    fn over(
        runner: Arc<dyn SessionRunner>,
        rt: tokio::runtime::Runtime,
        settings: &NodeSettings,
        session: &SessionSettings,
        node_dir: &Path,
        serve_args: Vec<String>,
        remote_workspace: bool,
        (ext_cache, ext_hash): (Option<(PathBuf, PathBuf)>, Option<String>),
    ) -> Result<Arc<Self>, String> {
        let workspaces = settings
            .workspaces
            .clone()
            .unwrap_or_else(|| node_dir.join("workspaces"));
        // Decision 0009: every session's limits from `[node]`, `[session]` and
        // the machine's memory. Keys that cannot work stop the node here.
        let machine_ram = rt.block_on(runner.machine_memory()).ok().flatten();
        let base = orrery_runner::Limits::from_config(settings, session, machine_ram)?;
        tracing::info!(
            memory = base.memory_bytes,
            cpus = base.nano_cpus,
            pids = base.pids,
            max_sessions = settings.max_sessions_on(machine_ram),
            "session limits"
        );
        let containers = Arc::new(Self {
            session: session.clone(),
            machine_ram,
            base,
            table: OnceLock::new(),
            disk_free: Mutex::new(None),
            disk_level: AtomicU8::new(0),
            settings: settings.clone(),
            runner,
            rt: Arc::new(rt),
            registry: node_dir.join(CONTAINER_SESSIONS),
            state_dir: node_dir.join(CONTAINER_STATE),
            node_dir: node_dir.to_path_buf(),
            remote_workspace,
            ext_hash: Mutex::new(ext_hash),
            ext_cache,
            setup_dir: node_dir.join("setup"),
            workspaces,
            serve_args,
            held: Mutex::new(Vec::new()),
        });
        // A `logs` command reads the session's `serve` stderr first.
        let weak = Arc::downgrade(&containers);
        activity().set_refresh(Arc::new(move |id: &str| {
            let host = weak.upgrade()?;
            let boxed = host
                .held
                .lock()
                .expect("held")
                .iter()
                .find(|b| b.id == id)
                .cloned()?;
            Some(host.rt.spawn(async move {
                boxed.sample(false).await;
            }))
        }));
        Ok(containers)
    }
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
    /// Prompts that arrived while the container came up, with who sent each.
    pending: Mutex<Vec<(Request, Option<orrery_proto::Sender>)>>,
    /// What the bridge presents to the container's `serve`
    /// ([`orrery_transport::node::BRIDGE_ENV`]).
    bridge: String,
    first_prompt: Mutex<Option<String>>,
    waking: AtomicBool,
    watch: Mutex<Option<orrery_runner::Watch>>,
    setup_log: PathBuf,
    /// The limits its container runs with, once it started.
    limits: Mutex<Option<orrery_runner::Limits>>,
    /// When it hibernated (Unix seconds).
    hibernated_at: Mutex<Option<i64>>,
    /// The diagnosis counters and timers (decision 0009 §5).
    diag: Mutex<node_limits::Watch>,
    /// The run in flight, by its id (`RUN_STARTED`'s `runId`).
    run: Mutex<Option<String>>,
    /// The bridge is replaying the `serve`'s history: not new, not counted.
    replaying: AtomicBool,
    /// The retention line was said (removal soon, or unpushed work).
    swept: AtomicBool,
    /// When the disk share was last measured.
    disk_at: Mutex<Option<Instant>>,
    /// The hosts its egress gate refused, already said in its log.
    refused: Mutex<std::collections::HashSet<String>>,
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
        if spec.folder.is_some() {
            return Err(
                "`folder` is refused on this node: it runs in containers, which do not see the machine's folders; name a `repo`, or set `node.sessions = \"host\"` there"
                    .to_owned(),
            );
        }
        let id = chosen_id(spec)?.unwrap_or_else(|| SessionId::new().to_string());
        // Decision 0009 §2: a new session beyond `node.max_sessions` (or on a
        // full disk) is refused, naming the key and the count.
        if let Err(why) = node_limits::admit(
            self.running(None),
            self.settings.max_sessions_on(self.machine_ram),
            *self.disk_free.lock().expect("disk"),
        ) {
            tracing::info!(session = %id, %why, "a new session was refused");
            node_limits::starting().fail(&id, &why);
            return Err(why);
        }
        node_limits::starting().begin(
            &id,
            if spec.repo.as_deref().is_some_and(is_url) {
                "cloning its repository"
            } else {
                "preparing its workspace"
            },
        );
        let mut prepared = match prepare_as(spec, &self.workspaces, &id, None, true) {
            Ok(p) => p,
            Err(why) => {
                node_limits::starting().fail(&id, &why);
                return Err(why);
            }
        };
        // The container's user is uid 1000 (the universal image's `orrery`);
        // a node running as root hands it the workspace.
        if crate::cmd::node::is_root() {
            let _ = orrery_ext_api::proc::command("chown")
                .args(["-R", "1000:1000"])
                .arg(&prepared.workspace)
                .status();
        }
        prepared.profile = spec.agent.clone().filter(|a| !a.trim().is_empty());
        let boxed = self.boxed(id, prepared, None, Phase::SettingUp, None);
        *boxed.first_prompt.lock().expect("prompt") = spec.prompt.clone();
        self.remember();
        let up = Arc::clone(&boxed);
        self.rt.spawn(async move { up.bring_up(true).await });
        node_limits::starting().done(&boxed.id);
        Ok(boxed.node_session())
    }

    /// The node's session table, so the retention sweep can end sessions.
    /// Starts the retention sweep: only now, after the restored sessions
    /// are in the table (found on the stack: a sweep during the restore ended
    /// a session the table then took in).
    pub fn set_table(self: &Arc<Self>, table: &Arc<Sessions>) {
        if self.table.set(Arc::downgrade(table)).is_ok() {
            let sweeping = Arc::clone(self);
            self.rt.spawn(async move { sweeping.sweep_loop().await });
            let watching = Arc::clone(self);
            self.rt
                .spawn(async move { watching.extensions_loop().await });
        }
    }

    /// An install or a removal on this machine (or a changed user
    /// configuration) reaches the running sessions (decision 0064): the
    /// cache is filled under the new hash and each `serve` that is up is
    /// told over its bridge ([`Containers::extensions_changed`]). One that
    /// is not up gets it when it next starts.
    async fn extensions_loop(self: Arc<Self>) {
        let Some((installed, _)) = self.ext_cache.clone() else {
            return;
        };
        let every = secs_env("ORRERY_NODE_EXT_SECS").unwrap_or(EXT_POLL);
        let (_watch, mut woke) = extensions_watch(&installed);
        let stamp = || {
            let at = installed.clone();
            tokio::task::spawn_blocking(move || extensions_stamp(&at))
        };
        let mut seen = stamp().await.ok();
        loop {
            tokio::select! {
                () = tokio::time::sleep(every) => {}
                Some(()) = woke.recv() => {
                    // An install writes many files: let it settle, then look once.
                    tokio::time::sleep(EXT_SETTLE).await;
                    while woke.try_recv().is_ok() {}
                }
            }
            let now = stamp().await.ok();
            if now != seen {
                seen = now;
                self.extensions_changed().await;
            }
        }
    }

    /// Fill the cache with what is installed now and send each running
    /// session its hash and its configuration rendered again
    /// (`bridge.extensions`): its `serve` relinks them, and its next tools
    /// poll reloads them (`Harness::reload_tools`).
    pub async fn extensions_changed(self: &Arc<Self>) {
        let at = self.ext_cache.clone();
        let hash = match tokio::task::spawn_blocking(move || {
            at.map(|(installed, dir)| fill_extension_cache(&installed, &dir))
        })
        .await
        {
            Ok(Some(Ok(hash))) => hash,
            Ok(None) => None,
            Ok(Some(Err(why))) => {
                tracing::warn!(%why, "the extension cache was not filled; running sessions keep theirs");
                return;
            }
            Err(e) => {
                tracing::warn!(error = %e, "the extension cache was not filled");
                return;
            }
        };
        self.ext_hash.lock().expect("ext hash").clone_from(&hash);
        let held = self.held.lock().expect("held").clone();
        for b in held {
            let link = b.link.lock().expect("link").clone();
            let (Phase::Ready, Some(link)) = (b.phase(), link) else {
                continue;
            };
            // shortcut: a key the new file names that the `serve` was not
            // started with resolves at its next start, not now.
            let config = session_config_now(&self.serve_args, b.prepared.profile.as_deref()).toml;
            let ask = serde_json::json!({
                "t": "bridge.extensions",
                "id": format!("ext-{}", ReqId::new()),
                "hash": hash,
                "config": config,
            });
            match link.raw(ask).await {
                Ok(_) => activity().log(
                    &b.id,
                    "info",
                    "node",
                    "the node's extensions changed: reloading them",
                ),
                Err(e) => {
                    tracing::warn!(session = %b.id, error = %e, "the session was not told its extensions changed")
                }
            }
        }
    }

    /// How many sessions are setting up or running now, `but` one.
    fn running(&self, but: Option<&str>) -> usize {
        self.held
            .lock()
            .expect("held")
            .iter()
            .filter(|b| but != Some(b.id.as_str()))
            .filter(|b| matches!(b.phase(), Phase::SettingUp | Phase::Ready))
            .count()
    }

    /// The memory the running sessions' limits add up to, `but` one.
    fn running_memory(&self, but: &str) -> u64 {
        self.held
            .lock()
            .expect("held")
            .iter()
            .filter(|b| b.id != but && matches!(b.phase(), Phase::SettingUp | Phase::Ready))
            .filter_map(|b| {
                b.limits
                    .lock()
                    .expect("limits")
                    .as_ref()
                    .map(|l| l.memory_bytes)
            })
            .map(|m| u64::try_from(m).unwrap_or(0))
            .sum()
    }

    /// Every `ORRERY_NODE_SWEEP_SECS` (an hour): hibernated sessions past
    /// `node.retain_days` with nothing unpushed are removed; ones holding
    /// work are flagged; ones two days short are announced.
    async fn sweep_loop(self: Arc<Self>) {
        let every = secs_env("ORRERY_NODE_SWEEP_SECS").unwrap_or(Duration::from_secs(3600));
        loop {
            if let Err(e) = self.runner.reconcile().await {
                tracing::warn!(error = %e, "the warm pool was not refilled");
            }
            tokio::time::sleep(every).await;
            // Snapshots first: the retention sweep reads a pod session's
            // unpushed work off the node's copy, which a snapshot brings.
            self.snapshot_due().await;
            let me = Arc::clone(&self);
            // `sweep_now` waits on Docker and git: never on a runtime worker
            // (two of them; a blocked pair stalled the node's start).
            let _ = tokio::task::spawn_blocking(move || me.sweep_now(false)).await;
        }
    }

    /// Hibernated sessions past `node.k8s.hibernate_hours`: each one's
    /// workspace comes off its volume onto the node ([`Boxed::snapshot_now`]),
    /// and the volume goes. The next message starts a fresh pod from it.
    async fn snapshot_due(self: &Arc<Self>) {
        let now = u64::try_from(unix_secs()).unwrap_or_default();
        let due = match self.runner.due_for_snapshot(now).await {
            Ok(due) => due,
            Err(e) => {
                tracing::warn!(error = %e, "could not list sessions due for a snapshot");
                return;
            }
        };
        for id in due {
            let held = self
                .held
                .lock()
                .expect("held")
                .iter()
                .find(|b| b.id == id)
                .cloned();
            match held {
                Some(b) if b.phase() == Phase::Hibernated => {
                    if let Err(why) = b.snapshot_now().await {
                        tracing::warn!(session = %id, %why, "not snapshotted; its volume stays");
                    }
                }
                _ => {}
            }
        }
    }

    /// `container-state/<id>` of sessions this node no longer holds, once
    /// Cloud holds their log (the replication's own list no longer names them).
    fn sweep_state(&self) {
        let held: Vec<String> = self
            .held
            .lock()
            .expect("held")
            .iter()
            .map(|b| b.id.clone())
            .collect();
        let syncing =
            std::fs::read_to_string(self.node_dir.join("cloud-sync.json")).unwrap_or_default();
        let Ok(dirs) = std::fs::read_dir(&self.state_dir) else {
            return;
        };
        for d in dirs.flatten() {
            let id = d.file_name().to_string_lossy().into_owned();
            if held.contains(&id) || syncing.contains(&format!("\"{id}\"")) {
                continue;
            }
            tracing::info!(session = %id, "its state is no longer needed");
            let _ = std::fs::remove_dir_all(d.path());
        }
    }

    /// One pass of the retention sweep. `disk_full`: the instance's disk is
    /// below 10 %, so every hibernated session with nothing unpushed goes,
    /// oldest first, whatever its age.
    pub fn sweep_now(&self, disk_full: bool) {
        self.sweep_state();
        let retain = self.settings.retain_days;
        let limit = secs_env("ORRERY_NODE_RETAIN_SECS").map_or_else(
            || {
                i64::try_from(retain)
                    .unwrap_or(i64::MAX / node_limits::DAY)
                    .saturating_mul(node_limits::DAY)
            },
            |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        );
        let now = unix_secs();
        let mut hibernated: Vec<(i64, Arc<Boxed>)> = self
            .held
            .lock()
            .expect("held")
            .iter()
            .filter(|b| b.phase() == Phase::Hibernated)
            // A pod's work is on its volume, which the node cannot read for
            // unpushed commits: it is swept once a snapshot brought it here.
            .filter(|b| {
                !(self.remote_workspace && b.container.lock().expect("container").is_some())
            })
            .filter_map(|b| {
                b.hibernated_at
                    .lock()
                    .expect("at")
                    .map(|at| (at, Arc::clone(b)))
            })
            .collect();
        hibernated.sort_by_key(|(at, _)| *at);
        for (at, b) in hibernated {
            let age = now - at;
            // The rule in days, scaled to the knob a test sets.
            let scaled = if limit == 0 {
                0
            } else {
                age.saturating_mul(node_limits::DAY)
                    .saturating_mul(i64::try_from(retain).unwrap_or(1))
                    / limit
            };
            let unpushed = node_limits::unpushed(&b.prepared.workspace);
            let rule = if disk_full {
                match &unpushed {
                    None => node_limits::Sweep::Remove,
                    Some(_) => node_limits::Sweep::Keep,
                }
            } else {
                node_limits::sweep(scaled, retain, unpushed.as_deref())
            };
            match rule {
                node_limits::Sweep::Keep => {}
                node_limits::Sweep::Warn => {
                    if !b.swept.swap(true, Ordering::SeqCst) {
                        b.act(&node_limits::removal_soon(retain));
                    }
                }
                node_limits::Sweep::Flag(what) => {
                    if !b.swept.swap(true, Ordering::SeqCst) {
                        b.act(&node_limits::flagged(&what, age / node_limits::DAY, retain));
                    }
                }
                node_limits::Sweep::Remove => {
                    let why = if disk_full {
                        "removed: the instance's disk is full and it held nothing unpushed"
                            .to_owned()
                    } else {
                        format!(
                            "removed: hibernated {} days with nothing unpushed (`node.retain_days = {retain}`)",
                            age / node_limits::DAY
                        )
                    };
                    tracing::info!(session = %b.id, %why, "retention");
                    activity().log(&b.id, "info", "node", &why);
                    let ended = self
                        .table
                        .get()
                        .and_then(Weak::upgrade)
                        .is_some_and(|t| t.end(&b.id).is_ok());
                    if !ended {
                        b.end();
                    }
                }
            }
        }
    }

    /// The instance's free disk, read off a session's container.
    fn instance_disk(self: &Arc<Self>, free: u8) {
        *self.disk_free.lock().expect("disk") = Some(free);
        let before = self.disk_level.load(Ordering::SeqCst);
        let (level, said) = node_limits::instance_disk(free, before);
        self.disk_level.store(level, Ordering::SeqCst);
        let Some(d) = said else { return };
        let held: Vec<Arc<Boxed>> = self.held.lock().expect("held").clone();
        for b in held.iter().filter(|b| b.phase() == Phase::Ready) {
            b.act(&d);
        }
        if level >= 1 {
            let runner = self.runner.clone();
            self.rt.spawn(async move {
                if let Ok(gone) = runner.prune().await
                    && !gone.is_empty()
                {
                    tracing::info!(images = ?gone, "instance disk low: unused cache images removed");
                }
            });
        }
        if level >= 2 {
            let me = Arc::clone(self);
            self.rt.spawn_blocking(move || me.sweep_now(true));
        }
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
            let container = match found {
                Some(Ok(Some(container))) => {
                    let runner = self.runner.clone();
                    let c = container.clone();
                    let _ = on(&self.rt, async move { runner.hibernate(&c).await });
                    Some(container)
                }
                _ if r.fresh => None,
                _ => {
                    tracing::info!(session = %r.id, "its container is gone; forgetting it");
                    continue;
                }
            };
            let boxed = self.boxed(r.id, r.prepared, r.inner, Phase::Hibernated, container);
            *boxed.hibernated_at.lock().expect("at") =
                Some(r.hibernated_at.unwrap_or_else(unix_secs));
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
        let setup_log = self.setup_dir.join(format!("{id}.jsonl"));
        // A session the node restored: what its setup said, in the ring again.
        let kept = read_setup(&setup_log);
        if !kept.is_empty() {
            hub.publish_agui(kept.into_iter().map(setup_event).collect());
        }
        // On a cluster the workspace is the pod's: its `serve` watches it.
        let watch = if self.remote_workspace {
            None
        } else {
            watch_changes(&prepared.workspace, &hub)
        };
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
            bridge: orrery_transport::node::bridge_secret(),
            first_prompt: Mutex::new(None),
            waking: AtomicBool::new(false),
            watch: Mutex::new(watch),
            setup_log,
            limits: Mutex::new(None),
            hibernated_at: Mutex::new(None),
            diag: Mutex::new(node_limits::Watch::new()),
            run: Mutex::new(None),
            replaying: AtomicBool::new(false),
            swept: AtomicBool::new(false),
            disk_at: Mutex::new(None),
            refused: Mutex::default(),
        });
        boxed.hub.tap(diagnosis_tap(Arc::downgrade(&boxed)));
        self.held.lock().expect("held").push(Arc::clone(&boxed));
        let note = if boxed.container.lock().expect("container").is_some() {
            "restored after a node restart; hibernated until the next message"
        } else {
            "started in a container"
        };
        activity().track(&boxed.id, &boxed.hub, note);
        let idle = Arc::clone(&boxed);
        self.rt.spawn(async move { idle.idle_loop().await });
        let stats = Arc::clone(&boxed);
        self.rt.spawn(async move { stats.stats_loop().await });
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
                hibernated_at: *b.hibernated_at.lock().expect("at"),
                fresh: b.container.lock().expect("container").is_none(),
            })
            .collect();
        // Whole or not at all: a torn list reads as empty, and every
        // container on it would be forgotten.
        if let Ok(text) = serde_json::to_string_pretty(&rows) {
            let _ = orrery_config::atomic::write(&self.registry, text);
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

/// A pod session's workspace actions, through its bridge to its `serve`
/// (decision 0011), the session named as the `serve` knows it.
fn pod_workspace(me: Weak<Boxed>) -> orrery_transport::node::WorkspaceVia {
    use orrery_proto::{WorkspaceErrorCode as Code, WorkspaceFailure as Failure};
    Arc::new(move |mut raw: serde_json::Value| {
        let me = me.upgrade();
        Box::pin(async move {
            let Some(me) = me else {
                return Err(Failure::new(Code::NoSession, "the session has ended"));
            };
            let link = me.link.lock().expect("link").clone();
            let inner = me.inner.lock().expect("inner").clone();
            let (Phase::Ready, Some(link), Some(inner)) = (me.phase(), link, inner) else {
                return Err(Failure::new(
                    Code::Unavailable,
                    "the session's pod is not running (asleep or starting); send it a message, then try again",
                ));
            };
            raw["session"] = serde_json::Value::String(inner);
            // Its own number on the bridge, never the client's (the node's requests share it).
            raw["id"] = serde_json::Value::String(ReqId::new().to_string());
            link.raw(raw).await.map_err(|e| match e {
                TransportError::Denied { code, message } => Failure::new(
                    serde_json::from_value(serde_json::Value::String(code)).unwrap_or(Code::Io),
                    message,
                ),
                other => Failure::new(
                    Code::Io,
                    format!("the session's pod did not answer: {other}"),
                ),
            })
        })
    })
}

impl Boxed {
    fn node_session(self: &Arc<Self>) -> NodeSession {
        let mut node = NodeSession::new(
            self.id.clone(),
            self.hub.clone(),
            Arc::new(Control(Arc::clone(self), Mutex::new(None))) as Arc<dyn ControlHandler>,
        );
        node.label = Some(self.prepared.workspace.display().to_string());
        // A pod's workspace is its volume: the node's copy is not it, so the
        // person's own workspace actions go to the pod's `serve`, which acts
        // on `/work` (decision 0011), never on a stale copy here.
        node.workspace = (!self.host.remote_workspace).then(|| self.prepared.workspace.clone());
        // Reads of a Docker session's folder are answered here; its commits
        // and pushes go to its container, where the agent's hooks can only
        // reach the container (the node routes them by kind).
        node.workspace_via = Some(pod_workspace(Arc::downgrade(self)));
        node.repo.clone_from(&self.prepared.repo);
        node.cold = Some(Arc::new(SetupHistory(self.setup_log.clone())));
        let ending = Arc::clone(self);
        node.on_end = Some(Arc::new(move || ending.end()));
        // `hibernated` in `sessions.list` and the heartbeat, not the last
        // run's state: the cloud shows it held, not lost.
        let me = Arc::downgrade(self);
        node.status = Some(Arc::new(move || {
            me.upgrade()
                .filter(|b| b.phase() == Phase::Hibernated)
                .map(|_| "hibernated")
        }));
        node
    }

    fn set(&self, phase: Phase) {
        *self.phase.lock().expect("phase") = phase;
    }

    fn phase(&self) -> Phase {
        self.phase.lock().expect("phase").clone()
    }

    fn report(&self, value: serde_json::Value) {
        keep_setup(&self.setup_log, &value);
        self.hub.publish_agui(vec![setup_event(value)]);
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
            // Decision 0009: the node's limits, with the repo's `[resources]`
            // capped at what this machine has beside its reserve.
            let mut limits = self.host.base.for_repo(
                &manifest.resources,
                &self.host.settings,
                self.host.machine_ram,
            );
            // A filtered session still reaches the model it is set up with.
            limits.network = orrery_runner::egress::with_hosts(&limits.network, provider_hosts());
            *self.limits.lock().expect("limits") = Some(limits.clone());
            if !self.wait_for_room().await {
                return;
            }
            self.report(serde_json::json!({ "phase": "starting", "image": runner.image() }));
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
            let log = self.setup_log.clone();
            let mut tail: Vec<String> = Vec::new();
            let report = {
                let tail = &mut tail;
                runner
                    .setup(&container, &manifest, &mut |line| {
                        tail.push(line.text.clone());
                        if tail.len() > 60 {
                            tail.remove(0);
                        }
                        let value = serde_json::json!({ "phase": "install", "line": line.text });
                        keep_setup(&log, &value);
                        hub.publish_agui(vec![setup_event(value)]);
                    })
                    .await
            };
            *self.container.lock().expect("container") = Some(container);
            match report {
                Ok(r) => {
                    self.report(serde_json::json!({ "phase": "setup", "report": r }));
                    if !r.ok {
                        heal = Some(self_heal_brief(&r, &tail, &manifest));
                        let failed = r.steps.iter().find(|s| s.exit_code != 0).map_or_else(
                            || "the setup".to_owned(),
                            |s| format!("`{}` exit {}", s.cmd, s.exit_code),
                        );
                        self.diag.lock().expect("diag").healing(&failed);
                    }
                }
                Err(e) => {
                    heal = Some(self_heal_brief_text(&format!("{e}"), &tail, &manifest));
                    self.diag.lock().expect("diag").healing(&e.to_string());
                }
            }
        } else {
            let Some(c) = self.container.lock().expect("container").clone() else {
                return self.fail("the session's container is gone".to_owned());
            };
            if !self.wait_for_room().await {
                return;
            }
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
        *self.hibernated_at.lock().expect("at") = None;
        self.swept.store(false, Ordering::SeqCst);
        // The cgroup counters' baseline is read now, before any turn runs:
        // taken at the stats loop's next tick (found live), an OOM in a
        // turn that started at once was the baseline, and never said.
        self.diag.lock().expect("diag").reset_counters();
        self.baseline_counters().await;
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
        let queued = std::mem::take(&mut *self.pending.lock().expect("pending"));
        for (r, from) in queued {
            self.forward_queued(r, from.as_ref()).await;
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
        self.forward_queued(request, None).await;
    }

    /// Send a queued request, as `from` when a client sent it.
    async fn forward_queued(&self, request: Request, from: Option<&orrery_proto::Sender>) {
        let link = self.link.lock().expect("link").clone();
        let sent = match (link, from) {
            (Some(link), Some(from)) => link.request_from(&request, from).await.map(|_| ()),
            (Some(link), None) => link.request(&request).await.map(|_| ()),
            (None, _) => Err(TransportError::Closed),
        };
        if let Err(e) = sent {
            tracing::warn!(session = %self.id, error = %e, "a queued request did not reach the session");
        }
    }

    fn fail(&self, why: String) {
        tracing::warn!(session = %self.id, %why, "container session failed");
        self.report(serde_json::json!({ "phase": "failed", "error": why }));
        // Its state reads `failed` (the listing, the heartbeat, the web
        // app), not the last run's `done` (found live).
        self.hub.mark_failed();
        self.set(Phase::Failed(why));
        self.waking.store(false, Ordering::SeqCst);
    }

    async fn serve_and_bridge(self: &Arc<Self>) -> Result<(), String> {
        let runner = self.host.runner.clone();
        let Some(c) = self.container.lock().expect("container").clone() else {
            return Err("the session's container is gone".to_owned());
        };
        let inner = self.inner.lock().expect("inner").clone();
        let line = serve_line(
            &self.host.serve_args,
            inner.as_deref(),
            self.host.remote_workspace,
        );
        // Rendered now, not at node start: what the cloud set since reaches
        // the session, and a resumed one gets it too.
        let mut env =
            session_config_now(&self.host.serve_args, self.prepared.profile.as_deref()).env();
        env.push(format!(
            "{}={}",
            orrery_transport::node::BRIDGE_ENV,
            self.bridge
        ));
        if let Some(hash) = self.host.ext_hash.lock().expect("ext hash").as_ref() {
            env.push(format!("{EXTENSION_HASH_ENV}={hash}"));
        }
        runner
            .spawn(&c, &["sh".to_owned(), "-lc".to_owned(), line], &env)
            .await
            .map_err(|e| format!("`orrery serve` did not start in the container: {e}"))?;
        let deadline = tokio::time::Instant::now() + SERVE_WAIT;
        let mut last_error = "its port was not published".to_owned();
        let client = loop {
            let at = runner.endpoint(&c, SERVE_PORT).await.ok().flatten();
            if let Some(at) = at {
                let hello = orrery_transport::frame::Hello {
                    session: inner.clone(),
                    client: Some("orrery-node".to_owned()),
                    // The node draws for every client it fans out to: it is
                    // on the inner consent board, and its clients answer.
                    draws: Some(everything_drawn()),
                    // Its requests' `from` is taken: it is the node's bridge.
                    bridge: Some(self.bridge.clone()),
                    ..orrery_transport::frame::Hello::default()
                };
                let url = format!("ws://{at}{}", orrery_transport::listener::ws::PATH);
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
        // What the `serve` replays first is history: published again for the
        // node's clients, but not counted again by the diagnosis.
        let replay_upto = client.ack().last_seq.unwrap_or(0);
        let (mut frames, requests) = client.into_split();
        *self.link.lock().expect("link") = Some(requests);
        let me = Arc::clone(self);
        let rename = inner_id.unwrap_or_default();
        tokio::spawn(async move {
            while let Some(frame) = frames.next_frame().await {
                let replayed = frame.seq != 0 && frame.seq <= replay_upto;
                me.replaying.store(replayed, Ordering::SeqCst);
                let event = retag(frame.event, &rename, &me.id);
                me.hub.publish_agui(vec![event]);
                me.replaying.store(false, Ordering::SeqCst);
            }
            // The serve went away. On purpose (hibernate, end) the phase says
            // so already; otherwise it stopped under the session.
            let unplanned = {
                let mut phase = me.phase.lock().expect("phase");
                let was = *phase == Phase::Ready;
                if was {
                    *phase = Phase::Hibernated;
                }
                was
            };
            if unplanned {
                me.link.lock().expect("link").take();
                tracing::warn!(session = %me.id, "the session's serve stopped");
                let oom = me.oom_since_last().await;
                let limit = me.memory_limit();
                let d = me
                    .diag
                    .lock()
                    .expect("diag")
                    .serve_exited(Instant::now(), oom, limit);
                me.act(&d);
            }
        });
        Ok(())
    }

    /// The memory limit its container runs with.
    fn memory_limit(&self) -> u64 {
        self.limits
            .lock()
            .expect("limits")
            .as_ref()
            .map_or(0, |l| u64::try_from(l.memory_bytes).unwrap_or(0))
    }

    /// Whether the cgroup counted an OOM kill since the last reading.
    async fn oom_since_last(&self) -> bool {
        let Some(events) = self.cgroup().await else {
            return false;
        };
        let limit = self.memory_limit();
        let pids = self
            .limits
            .lock()
            .expect("limits")
            .as_ref()
            .map_or(0, |l| l.pids);
        self.diag
            .lock()
            .expect("diag")
            .cgroup(events.oom_kill, events.pids_max, limit, pids)
            .iter()
            .any(|d| d.cause == "oom")
    }

    /// Read the cgroup counters as the baseline (after
    /// [`node_limits::Watch::reset_counters`] the first reading is one).
    async fn baseline_counters(&self) {
        if let Some(ev) = self.cgroup().await {
            let (memory, pids) = self
                .limits
                .lock()
                .expect("limits")
                .as_ref()
                .map_or((0, 0), |l| {
                    (u64::try_from(l.memory_bytes).unwrap_or(0), l.pids)
                });
            let said =
                self.diag
                    .lock()
                    .expect("diag")
                    .cgroup(ev.oom_kill, ev.pids_max, memory, pids);
            debug_assert!(said.is_empty(), "a baseline says nothing");
        }
    }

    /// [`Self::cgroup`], unless the container has no PID to spare.
    async fn cgroup_unless(&self, full: bool) -> Option<orrery_runner::limits::CgroupEvents> {
        if full { None } else { self.cgroup().await }
    }

    /// The container's cgroup counters, read inside it.
    async fn cgroup(&self) -> Option<orrery_runner::limits::CgroupEvents> {
        let c = self.container.lock().expect("container").clone()?;
        let mut text = String::new();
        self.host
            .runner
            .exec(&c, orrery_runner::limits::CGROUP_EVENTS, None, &mut |l| {
                text.push_str(&l.text);
                text.push('\n');
            })
            .await
            .ok()?;
        Some(orrery_runner::limits::parse_cgroup_events(&text))
    }

    /// Wait until this session's memory fits beside the running ones
    /// (decision 0009 §2: nothing is killed to make room). False when the
    /// session ended while it waited.
    async fn wait_for_room(self: &Arc<Self>) -> bool {
        let Some(ram) = self.host.machine_ram else {
            return true;
        };
        let room = ram.saturating_sub(self.host.settings.reserve_memory_on(Some(ram)));
        let asked = self.memory_limit();
        let mut said = false;
        loop {
            let used = self.host.running_memory(&self.id);
            if node_limits::fits(used, asked, room) {
                return true;
            }
            if !said {
                said = true;
                let d = node_limits::waiting_for_room(
                    self.host.running(Some(&self.id)),
                    asked,
                    room.saturating_sub(used),
                );
                self.act(&d);
            }
            if self.phase() == Phase::Ended {
                return false;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// The run in flight, if any (its guard dropped before this returns).
    fn current_run(&self) -> Option<String> {
        self.run.lock().expect("run").clone()
    }

    /// Say a diagnosis in the session and do what it calls for.
    fn act(self: &Arc<Self>, d: &Diagnosis) {
        tracing::info!(session = %self.id, cause = d.cause, text = %d.text, "diagnosis");
        self.report(d.body());
        if d.notify {
            activity().notify(
                &self.id,
                if d.action == Action::Fail {
                    "failed"
                } else {
                    "needs"
                },
            );
        }
        match d.action {
            Action::None => {}
            Action::CancelRun => {
                let run = self.current_run();
                let (Some(run), Ok(session)) = (run, self.id.parse::<SessionId>()) else {
                    tracing::warn!(session = %self.id, "no run to cancel");
                    return;
                };
                let Ok(turn) = run.parse() else {
                    tracing::warn!(session = %self.id, %run, "the run's id is not a turn id: not cancelled");
                    return;
                };
                tracing::info!(session = %self.id, %run, "cancelling the run");
                let me = Arc::clone(self);
                self.host.rt.spawn(async move {
                    me.forward_quiet(Request::TurnCancel {
                        id: ReqId::new(),
                        session,
                        turn,
                    })
                    .await;
                });
            }
            Action::Hibernate => {
                let me = Arc::clone(self);
                self.host.rt.spawn_blocking(move || {
                    me.hibernate_now();
                    *me.hibernated_at.lock().expect("at") = Some(unix_secs());
                    me.host.remember();
                    me.report(serde_json::json!({ "phase": "hibernated" }));
                });
            }
            Action::Restart => {
                self.waking.store(false, Ordering::SeqCst);
                let _ = self.wake(false);
            }
            Action::Fail => {
                // Kept stopped, for a look: never removed by a diagnosis.
                // Stopped whatever the phase: after an unplanned exit it
                // already reads `hibernated` (found live: a crash loop left
                // the container running).
                let (me, why) = (Arc::clone(self), d.text.clone());
                self.host.rt.spawn_blocking(move || {
                    me.stop_container();
                    me.fail(why);
                });
            }
        }
    }

    /// Hand a request to the `serve` inside, and wait for its reply.
    /// Forward a request to the container's `serve`, on behalf of `from`
    /// when it came from one of the node's clients (decision 0058 §3).
    fn forward(
        &self,
        request: Request,
        from: Option<orrery_proto::Sender>,
    ) -> Result<serde_json::Value, TransportError> {
        let link = self.link.lock().expect("link").clone();
        let Some(link) = link else {
            return Err(TransportError::Refused(
                "the session is not connected to its container yet".to_owned(),
            ));
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.host.rt.spawn(async move {
            let _ = tx.send(match &from {
                Some(from) => link.request_from(&request, from).await,
                None => link.request(&request).await,
            });
        });
        off_worker(|| rx.recv_timeout(Duration::from_secs(40))).map_err(|_| {
            TransportError::Refused("the session's container did not answer".to_owned())
        })?
    }

    /// Resume a hibernated session. `admit`: count it against
    /// `node.max_sessions` (a restart of a running one is not a new one).
    ///
    /// # Errors
    ///
    /// The admission's refusal.
    fn wake(self: &Arc<Self>, admit: bool) -> Result<(), String> {
        if admit {
            node_limits::admit(
                self.host.running(Some(&self.id)),
                self.host.settings.max_sessions_on(self.host.machine_ram),
                *self.host.disk_free.lock().expect("disk"),
            )?;
        }
        if self.waking.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        self.set(Phase::SettingUp);
        // No container yet (a session that moved here, or one whose
        // snapshot let its volume go): a fresh one, resuming its `serve`.
        let fresh = self.container.lock().expect("container").is_none();
        let up = Arc::clone(self);
        self.host.rt.spawn(async move { up.bring_up(fresh).await });
        Ok(())
    }

    fn hibernate_now(&self) {
        let phase = self.phase();
        if matches!(phase, Phase::Ended | Phase::Hibernated) {
            return;
        }
        self.set(Phase::Hibernated);
        self.stop_container();
    }

    /// Stop the container, keeping it (its layer, for a look or a resume).
    fn stop_container(&self) {
        self.link.lock().expect("link").take();
        let held = self.container.lock().expect("container").clone();
        if let Some(c) = held {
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
                *self.hibernated_at.lock().expect("at") = Some(unix_secs());
                self.host.remember();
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

    /// Every `ORRERY_NODE_STATS_SECS` (10 s): the container's CPU and
    /// memory, and what its `serve` wrote to stderr since the last look.
    async fn stats_loop(self: Arc<Self>) {
        let every = std::env::var("ORRERY_NODE_STATS_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .map_or(Duration::from_secs(10), Duration::from_secs);
        loop {
            tokio::time::sleep(every).await;
            match self.phase() {
                Phase::Ended => return,
                Phase::Ready => {
                    let full = self.sample(true).await;
                    self.diagnose(full).await;
                }
                _ => activity().set_usage(&self.id, None),
            }
        }
    }

    /// One look by the diagnosis loop (decision 0009 §5, `docs/limits.md`
    /// §4): the cgroup's OOM and PID counters, a stalled run, and every
    /// `ORRERY_NODE_DISK_SECS` (5 min) the disk share and the instance's
    /// free disk. `full`: the container has no PID to spare, so nothing is
    /// exec'd into it (each failed exec would hold one more).
    async fn diagnose(self: &Arc<Self>, full: bool) {
        let (memory, pids, disk) = match self.limits.lock().expect("limits").as_ref() {
            Some(l) => (
                u64::try_from(l.memory_bytes).unwrap_or(0),
                l.pids,
                l.disk_bytes,
            ),
            None => (0, 0, None),
        };
        if let Some(ev) = self.cgroup_unless(full).await {
            let said =
                self.diag
                    .lock()
                    .expect("diag")
                    .cgroup(ev.oom_kill, ev.pids_max, memory, pids);
            for d in said {
                self.act(&d);
            }
        }
        let stall = secs_env("ORRERY_NODE_STALL_SECS")
            .map_or(self.host.session.stall_minutes, |d| {
                d.as_secs().div_ceil(60).max(1)
            });
        let quiet_for = secs_env("ORRERY_NODE_STALL_SECS")
            .unwrap_or(Duration::from_secs(stall.saturating_mul(60)));
        // The run is read into a value first: a guard taken in the `if let`
        // lives through the block, and `act` (cancelling the run) locks
        // `run` again — found live, the stall line was said, the stats loop
        // deadlocked on itself and the run was never cancelled.
        let run = self.current_run();
        if self.hub.state() == orrery_transport::RunState::Running
            && let Some(idle) = self.hub.idle_ms()
            && Duration::from_millis(idle) >= quiet_for
            && let Some(run) = run
        {
            let said = self.diag.lock().expect("diag").stall(
                &run,
                Duration::from_secs(stall.saturating_mul(60)),
                stall,
            );
            if let Some(d) = said {
                self.act(&d);
            }
        }
        if full {
            return;
        }
        let every = secs_env("ORRERY_NODE_DISK_SECS").unwrap_or(node_limits::DISK_EVERY);
        let due = self
            .disk_at
            .lock()
            .expect("disk")
            .is_none_or(|t| t.elapsed() >= every);
        if !due {
            return;
        }
        *self.disk_at.lock().expect("disk") = Some(Instant::now());
        let Some(c) = self.container.lock().expect("container").clone() else {
            return;
        };
        let runner = self.host.runner.clone();
        let layer = runner.layer_size(&c).await.ok().flatten().unwrap_or(0);
        let mut lines: Vec<String> = Vec::new();
        let _ = runner
            .exec(&c, DISK_READ, None, &mut |l| lines.push(l.text))
            .await;
        let (work, biggest, df) = parse_disk_read(&lines);
        if let Some(free) = node_limits_free(&df) {
            self.host.instance_disk(free);
        }
        if let Some(share) = disk.and_then(|d| u64::try_from(d).ok()) {
            let said =
                self.diag
                    .lock()
                    .expect("diag")
                    .disk(layer.saturating_add(work), share, &biggest);
            if let Some(d) = said {
                self.act(&d);
            }
        }
    }

    /// Read the `serve`'s new stderr lines into the log, and with `stats`
    /// the container's CPU, memory and processes. Nothing while it is not
    /// running. True when the container is at its process limit: then
    /// nothing is exec'd into it, and the line says so.
    async fn sample(self: &Arc<Self>, stats: bool) -> bool {
        if self.phase() != Phase::Ready {
            return false;
        }
        let Some(c) = self.container.lock().expect("container").clone() else {
            return false;
        };
        let runner = self.host.runner.clone();
        if stats {
            match runner.stats(&c).await {
                Ok(u) => {
                    activity().set_usage(&self.id, Some(u));
                    if let (Some(n), Some(max)) = (u.pids, u.pids_limit) {
                        let said = self.diag.lock().expect("diag").pids_reading(n, max);
                        if let Some(d) = said {
                            self.act(&d);
                        }
                    }
                    if u.pids_full(PIDS_MARGIN) {
                        tracing::debug!(session = %self.id, pids = ?u.pids, "at the process limit: no exec");
                        return true;
                    }
                }
                Err(e) => tracing::debug!(session = %self.id, error = %e, "container stats"),
            }
        }
        for host in runner.refused(&c).await.unwrap_or_default() {
            if self.refused.lock().expect("refused").insert(host.clone()) {
                tracing::warn!(session = %self.id, %host, "refused by session.network");
                activity().log(
                    &self.id,
                    "warn",
                    "node",
                    &format!(
                        "network: {host} was refused; to allow it, add it to session.network in the machine's config.toml and start a new session (a private address needs \"open\")"
                    ),
                );
            }
        }
        let offset = activity().serve_offset(&self.id);
        let mut header: Option<(u64, u64)> = None;
        let mut lines: Vec<String> = Vec::new();
        let read = runner
            .exec(&c, &serve_log_read(offset), None, &mut |l| {
                if header.is_none() && l.text.starts_with("@@ ") {
                    let mut it = l.text[3..]
                        .split_whitespace()
                        .map(|n| n.parse::<u64>().ok());
                    if let (Some(Some(from)), Some(Some(size))) = (it.next(), it.next()) {
                        header = Some((from, size));
                    }
                } else {
                    lines.push(l.text);
                }
            })
            .await;
        if let Err(e) = read {
            tracing::debug!(session = %self.id, error = %e, "reading the serve's stderr");
            return false;
        }
        let Some((from, size)) = header else {
            return false;
        };
        activity().set_serve_offset(&self.id, size.min(from + SERVE_LOG_CHUNK));
        for line in lines {
            let text = plain(&line);
            if !text.is_empty() {
                activity().log(&self.id, level_of(&text), "serve", &text);
            }
        }
        false
    }

    fn end(&self) {
        activity().log(&self.id, "info", "node", "stopped");
        self.finish(self.host.settings.keep_workspace);
    }

    /// Take a hibernated session's workspace off its volume onto the node
    /// and let the volume go (platform decision 0015 §4): a git workspace
    /// as a handoff bundle of `base..snapshot` (decision 0014 §3) placed in
    /// the node's own clone, anything else as the files. Its state goes to
    /// `container-state/<id>`, which the node replicates. The next message
    /// is a fresh pod from them, resuming its `serve`.
    ///
    /// # Errors
    ///
    /// The copy or git failed: the volume is kept.
    async fn snapshot_now(self: &Arc<Self>) -> Result<(), String> {
        let Some(c) = self.container.lock().expect("container").clone() else {
            return Ok(());
        };
        let tmp = self.host.node_dir.join("snapshots").join(&self.id);
        let _ = std::fs::remove_dir_all(&tmp);
        let copied = self
            .host
            .runner
            .snapshot(&c, &tmp)
            .await
            .map_err(|e| e.to_string())?;
        let mut placed = None;
        if copied {
            let me = Arc::clone(self);
            let at = tmp.clone();
            placed = tokio::task::spawn_blocking(move || me.take_snapshot(&at))
                .await
                .map_err(|e| e.to_string())??;
        }
        // Kept in Cloud too (plan 13), so any machine of the account resumes
        // it; the node's own clone has it whatever Cloud said.
        #[cfg(feature = "cloud")]
        if let (Some(meta), Some(node)) = (placed, crate::cmd::handoff::node()) {
            let file = tmp.join("snapshot.bundle");
            match node.keep_snapshot(&self.id, &file, &meta).await {
                Ok(()) => activity().log(&self.id, "info", "node", "its snapshot is kept in Cloud"),
                Err(why) => {
                    tracing::warn!(session = %self.id, %why, "the snapshot stays on this node only");
                }
            }
        }
        #[cfg(not(feature = "cloud"))]
        let _ = placed;
        self.host
            .runner
            .destroy(&c)
            .await
            .map_err(|e| e.to_string())?;
        self.container.lock().expect("container").take();
        let _ = std::fs::remove_dir_all(&tmp);
        self.host.remember();
        activity().log(
            &self.id,
            "info",
            "node",
            "snapshotted: its volume went, the next message starts a fresh pod",
        );
        Ok(())
    }

    /// [`Self::snapshot_now`]'s copy at `tmp` (`work`, `state`) onto the node.
    /// A git workspace's bundle stays at `tmp/snapshot.bundle`: its meta.
    fn take_snapshot(&self, tmp: &Path) -> Result<Option<serde_json::Value>, String> {
        let state = self.host.state_dir.join(&self.id);
        if tmp.join("state").is_dir() {
            let _ = std::fs::remove_dir_all(&state);
            std::fs::create_dir_all(&self.host.state_dir).map_err(|e| e.to_string())?;
            std::fs::rename(tmp.join("state"), &state).map_err(|e| e.to_string())?;
        }
        let (work, ws) = (tmp.join("work"), &self.prepared.workspace);
        #[cfg(feature = "cloud")]
        if work.join(".git").exists() && ws.join(".git").exists() {
            let snap = place_bundle(&work, ws, &self.id, &tmp.join("snapshot.bundle"))?;
            let agent = self.prepared.profile.as_deref();
            let agent = agent.unwrap_or(orrery_config::profile::DEFAULT_PROFILE);
            return Ok(Some(crate::cmd::handoff::meta(
                ws,
                &snap,
                &self.prepared,
                agent,
                None,
            )));
        }
        let _ = std::fs::remove_dir_all(ws);
        std::fs::rename(&work, ws).map_err(|e| e.to_string())?;
        Ok(None)
    }

    /// Before a pod's volume goes: its store onto the node as
    /// `container-state/<id>`, marked [`POD_ENDED`], so the rows a killed or
    /// evicted pod never pushed still reach Cloud (decision 0013 §4).
    fn save_pod_state(&self, c: &Container) {
        let into = self.host.node_dir.join("snapshots").join(&self.id);
        let _ = std::fs::remove_dir_all(&into);
        let (runner, pod, at) = (self.host.runner.clone(), c.clone(), into.clone());
        let saved = on(
            &self.host.rt,
            async move { runner.save_state(&pod, &at).await },
        );
        let why = match saved {
            Some(Ok(true)) => {
                let state = self.host.state_dir.join(&self.id);
                let _ = std::fs::remove_dir_all(&state);
                match std::fs::create_dir_all(&self.host.state_dir)
                    .and_then(|()| std::fs::rename(&into, &state))
                    .and_then(|()| std::fs::write(state.join(POD_ENDED), ""))
                {
                    Ok(()) => return,
                    Err(e) => e.to_string(),
                }
            }
            Some(Ok(false)) => return,
            Some(Err(e)) => e.to_string(),
            None => "the copy took over a minute".to_owned(),
        };
        tracing::warn!(session = %self.id, %why, "its pod's store was not copied off its volume: rows it never pushed will not reach Cloud");
    }

    /// Off the node: its container (pod, volume) removed, its workspace
    /// unless `keep`, its setup log, and its state once Cloud holds its log.
    fn finish(&self, keep: bool) {
        self.set(Phase::Ended);
        self.link.lock().expect("link").take();
        self.watch.lock().expect("watch").take();
        if let Some(c) = self.container.lock().expect("container").take() {
            if self.host.remote_workspace {
                self.save_pod_state(&c);
            }
            let runner = self.host.runner.clone();
            if let Some(Err(e)) = on(&self.host.rt, async move { runner.destroy(&c).await }) {
                tracing::warn!(error = %e, "the session's container was not removed");
            }
        }
        if !keep {
            self.prepared.remove();
        }
        let state = self.host.state_dir.join(&self.id);
        let inner = self.inner.lock().expect("inner").clone();
        if state_replicated(&state, &self.id, inner.as_deref()) {
            let _ = std::fs::remove_dir_all(&state);
        } else {
            tracing::info!(session = %self.id, "its state stays until Cloud holds its log");
        }
        let _ = std::fs::remove_file(&self.setup_log);
        self.host
            .held
            .lock()
            .expect("held")
            .retain(|b| b.id != self.id);
        self.host.remember();
    }
}

/// Bundle the snapshot of `work` (decision 0014 §3, `cmd/handoff.rs`) and
/// place it in `ws`: on `work`'s branch, at the commit the WIP sits on, the
/// WIP uncommitted as it was. What `ws` held besides goes.
#[cfg(feature = "cloud")]
fn place_bundle(
    work: &Path,
    ws: &Path,
    id: &str,
    file: &Path,
) -> Result<crate::cmd::handoff::Snapshot, String> {
    use crate::cmd::handoff;
    let snap = handoff::snapshot(work, id, handoff::Untracked::Include)?;
    handoff::bundle(work, id, &snap, file)?;
    let branch = git(Some(work), &["symbolic-ref", "--short", "-q", "HEAD"])
        .map(|b| b.trim().to_owned())
        .ok()
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| branch_for(id));
    let r = format!("refs/orrery/handoff/{id}");
    git(
        Some(ws),
        &[
            "fetch",
            "-q",
            &file.display().to_string(),
            &format!("+{r}:{r}"),
        ],
    )?;
    let placed = git(
        Some(ws),
        &["checkout", "-q", "-f", "-B", &branch, &snap.commit, "--"],
    )
    .and_then(|_| git(Some(ws), &["clean", "-fdq"]))
    .and_then(|_| match &snap.parent {
        Some(p) => git(Some(ws), &["reset", "-q", p]),
        None => Ok(String::new()),
    });
    let _ = git(Some(ws), &["update-ref", "-d", &r]);
    placed.map(|_| snap)
}

/// Whether a container session's state may go: Cloud holds its whole log,
/// or it never replicated (a node not joined).
fn state_replicated(state: &Path, id: &str, inner: Option<&str>) -> bool {
    #[cfg(feature = "cloud")]
    {
        let db = state.join("sessions.db");
        if let (true, Some(kernel)) = (db.exists(), inner) {
            let Ok(mut o) = orrery_harness::session_store::outbox::Outbox::open(&db) else {
                return false;
            };
            return match o.state(kernel) {
                Ok(None) => true,
                Ok(Some(_)) => {
                    o.enqueue(kernel, id).is_ok()
                        && o.state(kernel)
                            .ok()
                            .flatten()
                            .is_some_and(|s| s.gone || s.acked >= s.assigned)
                }
                Err(_) => false,
            };
        }
    }
    let _ = (state, id, inner);
    true
}

/// The shell line that starts `orrery serve` in a session's container. Its
/// state (session store, audit) never lives in the workspace at `/work`:
/// found running the stack, `.orrery/sessions.db` and the audit log showed up
/// as the session's own changes. It lives in the session's own mount at
/// `/orrery-state`, which the node reads to replicate the store (platform
/// decision 0013) — or, in a container made before that mount (or one the
/// session user cannot write), in its home, where the writable layer keeps
/// it across hibernation. Either way `--resume` finds it.
///
/// `watch`: the `serve` watches `/work` itself and its changes come over
/// the bridge (a pod's workspace, which the node cannot see); otherwise
/// the node watches the workspace from the host (`ORRERY_NO_WATCH`). The
/// extensions of the cache volume, by [`EXTENSION_HASH_ENV`], are linked
/// in as the session's own; ours, mounted (Docker) or copied (a pod) at
/// `/opt/orrery/extensions`, are named by `ORRERY_SHIPPED_DIR` (decision 0069).
fn serve_line(serve_args: &[String], inner: Option<&str>, watch: bool) -> String {
    let mut line = format!(
        "umask 077; S={state}; [ -w \"$S\" ] || S=\"$HOME/.orrery/state\"; mkdir -p \"$S\" \"$HOME/.orrery\"; printf '%s' \"${SESSION_CONFIG_ENV}\" > \"$HOME/.orrery/config.toml\"; unset {SESSION_CONFIG_ENV}; umask 022; X=\"{ext}/${EXTENSION_HASH_ENV}/extensions\"; [ -n \"${EXTENSION_HASH_ENV}\" ] && [ -d \"$X\" ] && ln -sfn \"$X\" \"$HOME/.orrery/extensions\"; git config --global --add safe.directory '*' 2>/dev/null; [ -d {BINARY_DIR}/extensions ] && export ORRERY_SHIPPED_DIR={BINARY_DIR}/extensions; {nowatch}exec {BINARY_DIR}/orrery --state-dir \"$S\"",
        state = orrery_runner::runner::SESSION_STATE,
        ext = EXTENSION_CACHE_DIR,
        nowatch = if watch { "" } else { "ORRERY_NO_WATCH=1 " },
    );
    for a in serve_args {
        line.push(' ');
        line.push_str(&shell_quote(a));
    }
    if let Some(inner) = inner {
        line.push_str(&format!(" --resume {}", shell_quote(inner)));
    }
    line.push_str(&format!(
        " serve --listen 0.0.0.0:{SERVE_PORT} >> /tmp/orrery-serve.log 2>&1"
    ));
    line
}

/// Where the `n`th directory of fixture streams is mounted in a container.
fn fixture_mount(n: usize) -> String {
    format!("{FIXTURE_DIR}/{n}")
}

/// One `orrery.session.setup` event.
pub(super) fn setup_event(value: serde_json::Value) -> orrery_agui::AguiEvent {
    orrery_agui::AguiEvent::Custom {
        name: SETUP_EVENT.to_owned(),
        value,
    }
}

/// Append one setup event to the session's log. Best effort: a log that
/// cannot be written costs a late joiner the history, not the session.
fn keep_setup(path: &Path, value: &serde_json::Value) {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{value}");
    }
}

/// The setup events kept for a session, oldest first.
fn read_setup(path: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// A container session's history past the ring: its setup, as frames (the
/// turns themselves live in the `serve` inside, which replays them to the
/// node's bridge).
struct SetupHistory(PathBuf);

impl orrery_transport::node::ColdReplay for SetupHistory {
    fn history(&self) -> orrery_transport::node::HistoryFuture<'_> {
        let frames = read_setup(&self.0)
            .into_iter()
            .map(|v| orrery_agui::Frame {
                seq: 0,
                merged_from: None,
                event: setup_event(v),
            })
            .collect();
        Box::pin(async move { frames })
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
    off_worker(|| rx.recv_timeout(Duration::from_secs(60))).ok()
}

/// Wait in `f` without holding an async worker: called from a listener's
/// task, a wait on a frozen container would otherwise take a worker for its
/// whole timeout, and two of them stall a two-core node.
fn off_worker<T>(f: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(f)
        }
        _ => f(),
    }
}

// ------------------------------------------------------- moves (handoff)

/// What a move does with a container session, Docker's or a pod (platform
/// decision 0014; plan 12 step 3): the node's half of [`crate::cmd::handoff`].
#[cfg(feature = "cloud")]
pub struct ContainerMoves(pub Weak<Containers>);

#[cfg(feature = "cloud")]
impl crate::cmd::handoff::Host for ContainerMoves {
    fn root(&self) -> PathBuf {
        self.0
            .upgrade()
            .map_or_else(PathBuf::new, |c| c.workspaces.clone())
    }

    fn record(&self, id: &str) -> Option<HostRecord> {
        let host = self.0.upgrade()?;
        let b = host
            .held
            .lock()
            .expect("held")
            .iter()
            .find(|b| b.id == id)
            .cloned()?;
        b.record_for_move()
            .map_err(|why| tracing::warn!(session = %id, %why, "not moved"))
            .ok()
    }

    fn adopt(&self, record: HostRecord, line: String) {
        let Some(host) = self.0.upgrade() else { return };
        let id = record.id.clone();
        if let Err(why) = host.adopt(record, &line) {
            tracing::warn!(session = %id, %why, "a moved session could not be held here");
        }
    }

    fn release(&self, id: &str, moved: serde_json::Value) {
        let Some(host) = self.0.upgrade() else { return };
        if let Some(table) = host.table.get().and_then(Weak::upgrade) {
            let was = table.get(id);
            table.insert(crate::cmd::node::moved_stub(id, was.as_ref(), &moved));
        }
        let held = host
            .held
            .lock()
            .expect("held")
            .iter()
            .find(|b| b.id == id)
            .cloned();
        if let Some(b) = held {
            // Its work travelled; nobody edits a container's clone by hand.
            b.finish(false);
        }
        let _ = std::fs::remove_dir_all(host.node_dir.join("handoff-out").join(id));
    }
}

#[cfg(feature = "cloud")]
impl Containers {
    /// Hold a session that moved here: its store where its `serve` reads
    /// it, a clone of its own, no container until its next message.
    fn adopt(self: &Arc<Self>, record: HostRecord, line: &str) -> Result<(), String> {
        let id = record.id.clone();
        let state = self.state_dir.join(&id);
        let _ = std::fs::remove_dir_all(&state);
        std::fs::create_dir_all(&self.state_dir).map_err(|e| e.to_string())?;
        if std::fs::rename(&record.store, &state).is_err() {
            copy_tree(&record.store, &state).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_dir_all(&record.store);
        }
        let mut prepared = own_clone(&record.prepared, &self.workspaces, &id)?;
        prepared.profile =
            Some(record.agent.clone()).filter(|a| a != orrery_config::profile::DEFAULT_PROFILE);
        // The container's user is uid 1000 (the universal image's `orrery`).
        if crate::cmd::node::is_root() {
            for dir in [&prepared.workspace, &state] {
                let _ = orrery_ext_api::proc::command("chown")
                    .args(["-R", "1000:1000"])
                    .arg(dir)
                    .status();
            }
        }
        let boxed = self.boxed(id, prepared, Some(record.kernel), Phase::Hibernated, None);
        *boxed.hibernated_at.lock().expect("at") = Some(unix_secs());
        boxed.report(serde_json::json!({ "phase": "diagnosis", "cause": "handoff", "level": "warn", "text": line }));
        self.remember();
        if let Some(table) = self.table.get().and_then(Weak::upgrade) {
            table.insert(boxed.node_session());
        }
        Ok(())
    }
}

/// A moved-in session's worktree as a clone of its own (decision 0046 §2: a
/// worktree's `.git` names a host path no container has), on its branch,
/// its work in progress uncommitted as it was; the worktree goes.
#[cfg(feature = "cloud")]
fn own_clone(p: &Prepared, root: &Path, id: &str) -> Result<Prepared, String> {
    let Some(source) = &p.source else {
        return Ok(p.clone());
    };
    let ws = &p.workspace;
    let to = root.join("clones").join(id);
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(root.join("clones")).map_err(|e| e.to_string())?;
    let branch = git(Some(ws), &["symbolic-ref", "--short", "HEAD"])?
        .trim()
        .to_owned();
    let head = git(Some(ws), &["rev-parse", "HEAD"])?.trim().to_owned();
    git(
        None,
        &[
            "clone",
            "-q",
            "--local",
            "--no-checkout",
            "--",
            &source.display().to_string(),
            &to.display().to_string(),
        ],
    )?;
    git(Some(&to), &["branch", "-f", "--", &branch, &head])?;
    git(
        Some(&to),
        &["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")],
    )?;
    // The files the worktree has, ignored ones aside (they did not move).
    let files = git(Some(ws), &["ls-files", "-co", "--exclude-standard", "-z"])?;
    for f in files.split('\0').filter(|f| !f.is_empty()) {
        let (from, at) = (ws.join(f), to.join(f));
        if from.is_file() {
            if let Some(dir) = at.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::copy(&from, &at).map_err(|e| format!("{f}: {e}"))?;
        }
    }
    git(Some(&to), &["reset", "-q"])?;
    if let Some(r) = p.repo.as_ref().filter(|r| is_url(&r.repo)) {
        git(Some(&to), &["remote", "set-url", "--", "origin", &r.repo])?;
    }
    let _ = git(
        Some(source),
        &[
            "worktree",
            "remove",
            "--force",
            "--",
            &ws.display().to_string(),
        ],
    );
    Ok(Prepared {
        repo: p.repo.clone().map(|r| RepoInfo {
            workspace: to.display().to_string(),
            ..r
        }),
        workspace: to,
        source: None,
        made: true,
        profile: p.profile.clone(),
        cwd: None,
    })
}

#[cfg(feature = "cloud")]
impl Boxed {
    /// The session as a move takes it, at its turn boundary (the caller
    /// waited for one): stopped, so its store and workspace are still; a
    /// pod's workspace copied onto the node first.
    fn record_for_move(self: &Arc<Self>) -> Result<HostRecord, String> {
        self.hibernate_now();
        *self.hibernated_at.lock().expect("at") = Some(unix_secs());
        self.host.remember();
        let kernel = self.inner.lock().expect("inner").clone().ok_or_else(|| {
            "the session's `serve` never started: there is nothing to move yet".to_owned()
        })?;
        let held = self.container.lock().expect("container").clone();
        let workspace = match held {
            Some(c) if self.host.remote_workspace => {
                let out = self.host.node_dir.join("handoff-out").join(&self.id);
                let _ = std::fs::remove_dir_all(&out);
                let runner = self.host.runner.clone();
                let at = out.clone();
                let copied = on(&self.host.rt, async move {
                    let copied = runner.snapshot(&c, &at).await;
                    // The copy brought the pod up: it goes again, its state
                    // (the store a move flushes) copied out as it does.
                    let _ = runner.hibernate(&c).await;
                    copied
                })
                .ok_or("the session's pod did not answer within a minute")?
                .map_err(|e| e.to_string())?;
                if !copied {
                    return Err("the runner kept no copy of the workspace".to_owned());
                }
                out.join("work")
            }
            _ => self.prepared.workspace.clone(),
        };
        Ok(HostRecord {
            id: self.id.clone(),
            kernel,
            prepared: Prepared {
                workspace,
                ..self.prepared.clone()
            },
            agent: self
                .prepared
                .profile
                .clone()
                .unwrap_or_else(|| orrery_config::profile::DEFAULT_PROFILE.to_owned()),
            cwd: None,
            model: None,
            store: self.host.state_dir.join(&self.id),
            started_ms: 0,
            last_activity: None,
            ran: true,
            hibernated_at: Some(unix_secs()),
        })
    }

    /// `/handoff [<machine>] [include | skip]` sent to a container session:
    /// the `serve` inside is not the joined node, so the node asks Cloud
    /// for the move itself, and says each step in the session until the move
    /// is ready (from there the source's own lines say how it ends). With no
    /// machine named, it says the machines to name.
    fn handoff(
        self: &Arc<Self>,
        arg: &str,
        from: Option<&orrery_proto::Sender>,
    ) -> Result<serde_json::Value, TransportError> {
        use crate::cmd::handoff::{self as h, Untracked};
        if let Some(s) = from
            && s.conn != orrery_proto::ConnId::LOCAL
            && !s.grants.iter().any(|g| g == "handoff")
        {
            return Err(TransportError::denied(
                orrery_cli_core::control::HANDOFF_NOT_GRANTED,
                format!(
                    "{} does not hold the `handoff` grant: moving a session needs it (`[grants] client`, not refused by a managed layer)",
                    s.client.as_deref().unwrap_or("this client")
                ),
            ));
        }
        let node = h::node().ok_or_else(|| {
            TransportError::Refused(
                "not on a joined node: `/handoff` moves a session to another machine on your Orrery Cloud account; join this machine first (`orrery node join <relay>`)".to_owned(),
            )
        })?;
        let (mut to, mut untracked) = (None, None);
        for word in arg.split_whitespace() {
            match Untracked::parse(word) {
                Some(u) if u != Untracked::Ask => untracked = Some(u),
                _ => to = Some(word.to_owned()),
            }
        }
        let by = from
            .and_then(|s| s.client.clone())
            .unwrap_or_else(|| "orrery".to_owned());
        let me = Arc::clone(self);
        self.host.rt.spawn(async move {
            let say = |text: &str, level: &str| {
                me.report(serde_json::json!({ "phase": "diagnosis", "cause": "handoff", "level": level, "text": text }));
            };
            let Some(to) = to else {
                match node.machines().await {
                    Ok(ms) if !ms.is_empty() => {
                        let names: Vec<String> = ms.iter().map(|m| format!("{} · {}", m.name, m.presence)).collect();
                        say(&format!("Move it to which machine? `/handoff <name>`: {}", names.join(", ")), "warn");
                    }
                    Ok(_) => say("There is no other machine on this account to move to: join one (`orrery node join <relay>` on it).", "error"),
                    Err(e) => say(&format!("not moved: {e}"), "error"),
                }
                return;
            };
            let mut job = match node.ask(&me.id, &to, untracked, &by).await {
                Ok(j) => j,
                Err(e) => return say(&format!("not moved: {e}"), "error"),
            };
            let hid = job["id"].as_str().unwrap_or_default().to_owned();
            let mut said = String::new();
            loop {
                if let Some(step) = job["step"].as_str()
                    && step != said
                {
                    said = step.to_owned();
                    say(step, "warn");
                }
                match job["state"].as_str() {
                    Some("asked") | None => {}
                    Some("failed") => {
                        let files: Vec<&str> = job["detail"]["files"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(serde_json::Value::as_str)
                            .collect();
                        let mut why = job["error"].as_str().unwrap_or("the move failed").to_owned();
                        if !files.is_empty() && !files.iter().any(|f| why.contains(f)) {
                            why.push_str(&format!(": {}", files.join(", ")));
                        }
                        return say(&format!("not moved: {why}"), "error");
                    }
                    // Ready, claimed, done: the source's own lines say the rest.
                    Some(_) => return,
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
                if let Ok(fresh) = node.job(&hid).await {
                    job = fresh;
                }
            }
        });
        Ok(serde_json::json!({ "started": true }))
    }
}

/// The argument of a `/handoff` sent to a container session, however it
/// came: the command, `session.handoff`, or the slash typed as a message.
#[cfg(feature = "cloud")]
fn handoff_arg(request: &Request) -> Option<String> {
    match request {
        Request::Command { name, args, .. } if name.trim_start_matches('/') == "handoff" => Some(
            args.as_ref()
                .and_then(|a| a.get("arg"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        ),
        Request::SessionHandoff { to, untracked, .. } => Some(match untracked {
            Some(u) => format!("{to} {u}"),
            None => to.clone(),
        }),
        Request::TurnSubmit { input, .. } | Request::RunSend { input, .. } => {
            let rest = input.text.trim().strip_prefix("/handoff")?;
            (rest.is_empty() || rest.starts_with(char::is_whitespace))
                .then(|| rest.trim().to_owned())
        }
        _ => None,
    }
}

/// The control surface of a container session, and who last sent it a
/// command: the connection whose detaching cancels the flow it opened.
struct Control(Arc<Boxed>, Mutex<Option<orrery_proto::Sender>>);

/// Whether `request` may open a flow: a `command`, or a slash typed as a
/// message.
fn opens_flow(request: &Request) -> bool {
    match request {
        Request::Command { .. } => true,
        Request::TurnSubmit { input, .. } | Request::RunSend { input, .. } => {
            input.text.trim_start().starts_with('/')
        }
        _ => false,
    }
}

impl ControlHandler for Control {
    fn control(&self, request: Request) -> Result<serde_json::Value, TransportError> {
        self.bridge(None, request)
    }

    fn control_from(
        &self,
        sender: &orrery_proto::Sender,
        request: Request,
    ) -> Result<serde_json::Value, TransportError> {
        if opens_flow(&request) {
            *self.1.lock().expect("requester") = Some(sender.clone());
        }
        self.bridge(Some(sender.clone()), request)
    }

    /// The `serve` sees only the node's connection, so the node says when
    /// the client that opened a flow leaves: a cancel from it, which stops
    /// the flow if one is up and nothing else (no turn has a fresh id).
    fn detached(&self, sender: &orrery_proto::Sender) {
        let mine = {
            let mut last = self.1.lock().expect("requester");
            let mine = last.as_ref().is_some_and(|s| s.conn == sender.conn);
            if mine {
                last.take();
            }
            mine
        };
        if mine && self.0.phase() == Phase::Ready {
            let cancel = Request::TurnCancel {
                id: ReqId::new(),
                session: self.0.id.parse().unwrap_or_else(|_| SessionId::new()),
                turn: orrery_proto::TurnId::new(),
            };
            // Not waited for: this runs as the connection closes.
            if let Some(link) = self.0.link.lock().expect("link").clone() {
                let from = sender.clone();
                self.0.host.rt.spawn(async move {
                    let _ = link.request_from(&cancel, &from).await;
                });
            }
        }
    }
}

impl Control {
    fn bridge(
        &self,
        from: Option<orrery_proto::Sender>,
        request: Request,
    ) -> Result<serde_json::Value, TransportError> {
        let me = &self.0;
        // The move is the node's: the `serve` inside is not joined.
        #[cfg(feature = "cloud")]
        if let Some(arg) = handoff_arg(&request) {
            return me.handoff(&arg, from.as_ref());
        }
        // Moving: a prompt would wake it under the move.
        #[cfg(feature = "cloud")]
        if matches!(
            request,
            Request::TurnSubmit { .. } | Request::RunSend { .. } | Request::Command { .. }
        ) && let Some(why) = crate::cmd::handoff::moving(&me.hub)
        {
            return Err(TransportError::denied(crate::cmd::handoff::MOVING, why));
        }
        let waits = matches!(
            request,
            Request::TurnSubmit { .. } | Request::RunSend { .. }
        );
        if waits {
            me.diag.lock().expect("diag").person_back();
            activity().hold_needs(&me.id, false);
        }
        match me.phase() {
            Phase::Ready => me.forward(request, from),
            // A queued prompt keeps its sender: a slash in it opens a flow
            // only its sender answers (decision 0058 §5).
            Phase::SettingUp if waits => {
                me.pending.lock().expect("pending").push((request, from));
                Ok(serde_json::json!({ "queued": true, "why": "the session's container is being set up" }))
            }
            Phase::Hibernated if waits => {
                me.wake(true).map_err(TransportError::Refused)?;
                me.pending.lock().expect("pending").push((request, from));
                Ok(serde_json::json!({ "queued": true, "why": "the session's container is resuming" }))
            }
            Phase::SettingUp => Err(TransportError::Refused(
                "the session's container is being set up; send it a message, and it runs once the container is ready".to_owned(),
            )),
            Phase::Hibernated => {
                me.wake(true).map_err(TransportError::Refused)?;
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

/// What the diagnosis sees in a container session's own frames: a run's
/// start and end, its errors, and consent prompts that expired unanswered.
fn diagnosis_tap(me: Weak<Boxed>) -> orrery_transport::Tap {
    Arc::new(move |event: &orrery_agui::AguiEvent| {
        use orrery_agui::AguiEvent;
        let Some(me) = me.upgrade() else { return };
        if me.replaying.load(Ordering::SeqCst) {
            return;
        }
        let said = match event {
            AguiEvent::RunStarted { run_id, .. } => {
                *me.run.lock().expect("run") = Some(run_id.clone());
                None
            }
            AguiEvent::RunFinished { .. } => {
                me.run.lock().expect("run").take();
                me.diag.lock().expect("diag").run_finished();
                None
            }
            AguiEvent::RunError { message, code, .. } => {
                me.run.lock().expect("run").take();
                me.diag
                    .lock()
                    .expect("diag")
                    .run_error(message, code.as_deref())
            }
            AguiEvent::Custom { name, value }
                if name == orrery_agui::CONSENT_RESOLVED
                    && value["by"].as_str() == Some("fallback") =>
            {
                activity().hold_needs(&me.id, true);
                me.diag.lock().expect("diag").consent_expired()
            }
            _ => None,
        };
        if let Some(d) = said {
            // Not on the publisher's thread: an action may publish or wait.
            let host = Arc::clone(&me.host);
            host.rt.spawn(async move { me.act(&d) });
        }
    })
}

/// The shell line the disk check runs in a session container: the
/// workspace's size in bytes, its three biggest entries, and the free space
/// of the filesystem it is on (the instance's disk).
const DISK_READ: &str = "echo @du; du -sb /work 2>/dev/null | cut -f1; echo @big; du -sh /work/* /work/.[!.]* 2>/dev/null | sort -rh | head -3; echo @df; df -Pk /work 2>/dev/null";

/// [`DISK_READ`]'s output: workspace bytes, the biggest entries in words,
/// and `df`'s lines.
fn parse_disk_read(lines: &[String]) -> (u64, String, String) {
    let (mut section, mut work, mut big, mut df) = ("", 0u64, Vec::new(), String::new());
    for line in lines {
        match line.trim() {
            "@du" => section = "du",
            "@big" => section = "big",
            "@df" => section = "df",
            text => match section {
                "du" => work = text.parse().unwrap_or(work),
                "big" if !text.is_empty() => {
                    big.push(text.split_once(char::is_whitespace).map_or_else(
                        || text.to_owned(),
                        |(size, path)| {
                            format!("{} {size}", path.trim().trim_start_matches("/work/"))
                        },
                    ))
                }
                "df" => {
                    df.push_str(text);
                    df.push('\n');
                }
                _ => {}
            },
        }
    }
    let biggest = if big.is_empty() {
        "unknown".to_owned()
    } else {
        big.join(", ")
    };
    (work, biggest, df)
}

fn node_limits_free(df: &str) -> Option<u8> {
    orrery_runner::limits::free_percent(df)
}

/// A test's knob, in seconds.
pub(super) fn secs_env(name: &str) -> Option<Duration> {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .map(Duration::from_secs)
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
    let failed = report.steps.iter().find(|s| s.exit_code != 0).map_or_else(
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
mod gap_tests {
    use super::*;

    /// A released `orrery` has no `extensions/` beside it: the node's
    /// installed ones are enough, and with neither the error says what to run.
    #[test]
    fn a_released_binary_runs_on_the_installed_extensions() {
        let bin = tempfile::tempdir().unwrap();
        let binary = bin.path().join("orrery");
        std::fs::write(&binary, "").unwrap();
        let installed = tempfile::tempdir().unwrap();
        let why = shipped_extensions(&binary, Some(installed.path())).unwrap_err();
        assert!(why.contains("orrery install builtin --yes"), "{why}");
        assert!(shipped_extensions(&binary, None).is_err());

        let one = installed.path().join("builtin");
        std::fs::create_dir_all(&one).unwrap();
        std::fs::write(one.join("orrery.toml"), "").unwrap();
        assert_eq!(
            shipped_extensions(&binary, Some(installed.path())).unwrap(),
            None
        );
        // A build's own folder still wins.
        let shipped = bin.path().join("extensions");
        std::fs::create_dir_all(&shipped).unwrap();
        assert_eq!(
            shipped_extensions(&binary, Some(installed.path())).unwrap(),
            Some(shipped)
        );
    }

    #[test]
    fn setup_events_are_kept_and_replayed_past_the_ring() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("setup").join("s1.jsonl");
        keep_setup(&log, &serde_json::json!({ "phase": "resolving" }));
        keep_setup(
            &log,
            &serde_json::json!({ "phase": "install", "line": "npm ci" }),
        );
        keep_setup(&log, &serde_json::json!({ "phase": "ready" }));
        let frames = futures_util::FutureExt::now_or_never(
            orrery_transport::node::ColdReplay::history(&SetupHistory(log.clone())),
        )
        .expect("ready at once");
        let phases: Vec<String> = frames
            .iter()
            .filter_map(|f| match &f.event {
                orrery_agui::AguiEvent::Custom { name, value } if name == SETUP_EVENT => {
                    value["phase"].as_str().map(str::to_owned)
                }
                _ => None,
            })
            .collect();
        assert_eq!(phases, ["resolving", "install", "ready"]);
    }

    #[test]
    fn the_serve_inside_keeps_its_state_out_of_the_workspace() {
        let line = serve_line(
            &[
                "--provider".into(),
                "fixture:/opt/orrery-fixture/0/t.jsonl".into(),
            ],
            Some("abc"),
            false,
        );
        // Its own mount, which the node replicates; its home when it has none.
        assert!(
            line.contains("S=/orrery-state; [ -w \"$S\" ] || S=\"$HOME/.orrery/state\""),
            "{line}"
        );
        assert!(line.contains("--state-dir \"$S\""), "{line}");
        assert!(!line.contains("/work/.orrery"), "{line}");
        assert!(line.contains("--resume"), "{line}");
        assert!(
            line.contains("ORRERY_NO_WATCH=1 exec"),
            "the node watches: {line}"
        );
        let in_pod = serve_line(&[], None, true);
        assert!(
            !in_pod.contains("ORRERY_NO_WATCH"),
            "a pod's serve watches its own /work: {in_pod}"
        );
        assert!(
            in_pod.contains("/opt/orrery-ext/$ORRERY_EXTENSION_HASH/extensions"),
            "{in_pod}"
        );
    }

    #[test]
    fn the_serve_line_writes_the_rendered_config_owner_only_and_forgets_it() {
        let line = serve_line(&[], None, false);
        assert!(line.starts_with("umask 077;"), "{line}");
        assert!(
            line.contains(&format!(
                "printf '%s' \"${SESSION_CONFIG_ENV}\" > \"$HOME/.orrery/config.toml\""
            )),
            "{line}"
        );
        assert!(
            line.contains(&format!("unset {SESSION_CONFIG_ENV}")),
            "{line}"
        );
        assert!(
            !line.contains("/opt/orrery-config"),
            "nothing is mounted: {line}"
        );
    }

    #[test]
    fn fixture_directories_each_get_their_own_mount() {
        assert_eq!(fixture_mount(0), format!("{FIXTURE_DIR}/0"));
        assert_ne!(fixture_mount(0), fixture_mount(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

/// The node's container sessions over a mocked [`SessionRunner`]: what
/// Docker and the cluster runner are asked, without either.
#[cfg(test)]
mod runner_tests {
    use super::*;
    use orrery_runner::runner::{ContainerUsage, OutputLine, RunnerError, SetupReport, State};

    type R<T> = std::result::Result<T, RunnerError>;

    /// Records each call; `spawn` fails, so a session stops right after it
    /// would have started its `serve` (what it was started with is kept).
    #[derive(Default)]
    struct Mock {
        calls: Mutex<Vec<String>>,
        spawned: Mutex<Vec<String>>,
        /// `snapshot` copies this directory as the pod's `/work`.
        pod_work: Mutex<Option<PathBuf>>,
        /// Set: `spawn` starts an in-process `serve` instead of failing.
        inner: Mutex<Option<super::inner_serve::Inner>>,
        /// Where that `serve` listens.
        served_at: Mutex<Option<std::net::SocketAddr>>,
    }

    impl Mock {
        fn said(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
        fn wait_for(&self, what: &str) {
            for _ in 0..400 {
                if self.said().iter().any(|c| c.starts_with(what)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            panic!("never `{what}`: {:?}", self.said());
        }
    }

    fn container(id: &str) -> Container {
        Container {
            session_id: id.to_owned(),
            id: format!("pod-{id}"),
            name: format!("pod-{id}"),
            image: "mock".into(),
            base_image: "mock".into(),
            network: String::new(),
            sidecars: std::collections::BTreeMap::new(),
            from_cache: false,
            cache_image: String::new(),
            disk_quota: true,
        }
    }

    #[async_trait::async_trait]
    impl SessionRunner for Mock {
        fn image(&self) -> String {
            "mock".into()
        }
        async fn ping(&self) -> R<()> {
            Ok(())
        }
        async fn start(
            &self,
            id: &str,
            ws: &Path,
            _: &orrery_runner::EnvironmentManifest,
            _: &orrery_runner::Limits,
        ) -> R<Container> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("start {id} {}", ws.display()));
            Ok(container(id))
        }
        async fn setup(
            &self,
            _: &Container,
            _: &orrery_runner::EnvironmentManifest,
            _: &mut (dyn FnMut(OutputLine) + Send),
        ) -> R<SetupReport> {
            Ok(SetupReport {
                from_cache: false,
                steps: Vec::new(),
                ok: true,
                committed: None,
            })
        }
        async fn exec(
            &self,
            _: &Container,
            _: &str,
            _: Option<&str>,
            _: &mut (dyn FnMut(OutputLine) + Send),
        ) -> R<i64> {
            Ok(0)
        }
        async fn spawn(&self, c: &Container, argv: &[String], env: &[String]) -> R<()> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("spawn {}", c.session_id));
            *self.spawned.lock().unwrap() = argv.iter().chain(env).cloned().collect();
            let inner = self.inner.lock().unwrap().clone();
            let Some(inner) = inner else {
                return Err(RunnerError::Limits("mock: no serve".into()));
            };
            let secret = env
                .iter()
                .find_map(|e| e.strip_prefix("ORRERY_BRIDGE_SECRET="))
                .expect("the bridge secret")
                .to_owned();
            *self.served_at.lock().unwrap() = Some(inner.serve(&secret).await);
            Ok(())
        }
        async fn endpoint(&self, _: &Container, _: u16) -> R<Option<std::net::SocketAddr>> {
            Ok(*self.served_at.lock().unwrap())
        }
        async fn hibernate(&self, c: &Container) -> R<()> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("hibernate {}", c.session_id));
            Ok(())
        }
        async fn resume(&self, c: &Container) -> R<()> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("resume {}", c.session_id));
            Ok(())
        }
        async fn destroy(&self, c: &Container) -> R<()> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("destroy {}", c.session_id));
            Ok(())
        }
        async fn stats(&self, _: &Container) -> R<ContainerUsage> {
            Ok(ContainerUsage::default())
        }
        async fn state(&self, _: &Container) -> R<State> {
            Ok(State::Stopped)
        }
        async fn find(&self, _: &str) -> R<Option<Container>> {
            Ok(None)
        }
        async fn snapshot(&self, c: &Container, into: &Path) -> R<bool> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("snapshot {}", c.session_id));
            let Some(from) = self.pod_work.lock().unwrap().clone() else {
                return Ok(false);
            };
            copy_tree(&from, &into.join("work")).unwrap();
            std::fs::create_dir_all(into.join("state")).unwrap();
            std::fs::write(into.join("state/sessions.db"), "pod state").unwrap();
            Ok(true)
        }
        async fn save_state(&self, c: &Container, into: &Path) -> R<bool> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("save_state {}", c.session_id));
            std::fs::create_dir_all(into).unwrap();
            std::fs::write(into.join("sessions.db"), "pod state at its end").unwrap();
            Ok(true)
        }
    }

    fn run_git(dir: &Path, args: &[&str]) -> String {
        git(Some(dir), args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
    }

    /// A repository with one commit.
    fn repo(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        run_git(dir, &["init", "-q", "-b", "main"]);
        run_git(dir, &["config", "user.email", "t@t"]);
        run_git(dir, &["config", "user.name", "t"]);
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
        run_git(dir, &["add", "-A"]);
        run_git(dir, &["commit", "-q", "-m", "one"]);
    }

    fn node(dir: &Path, mock: &Arc<Mock>, remote: bool) -> Arc<Containers> {
        let settings = NodeSettings {
            workspaces: Some(dir.join("ws")),
            ..NodeSettings::default()
        };
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        Containers::over(
            Arc::clone(mock) as Arc<dyn SessionRunner>,
            rt,
            &settings,
            &SessionSettings::default(),
            dir,
            vec![
                "--provider".into(),
                "fixture:/opt/orrery-fixture/0/t.jsonl".into(),
            ],
            remote,
            (
                Some((dir.join("installed"), dir.join("ext-cache"))),
                Some("h1".into()),
            ),
        )
        .unwrap()
    }

    fn start(node: &Arc<Containers>, dir: &Path, id: &str) -> NodeSession {
        repo(&dir.join("src"));
        node.create(&NewSession {
            session: Some(id.into()),
            repo: Some(dir.join("src").display().to_string()),
            ..NewSession::default()
        })
        .unwrap()
    }

    fn held(n: &Arc<Containers>, id: &str) -> Arc<Boxed> {
        n.held
            .lock()
            .unwrap()
            .iter()
            .find(|b| b.id == id)
            .cloned()
            .unwrap()
    }

    fn until(what: &str, mut f: impl FnMut() -> bool) {
        for _ in 0..400 {
            if f() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("never: {what}");
    }

    /// A folder of the machine is not in a container: refused with what to
    /// name instead, before anything is made.
    #[test]
    fn a_container_node_refuses_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let mock = Arc::new(Mock::default());
        let n = node(dir.path(), &mock, false);
        let why = n
            .create(&NewSession {
                folder: Some(dir.path().display().to_string()),
                ..NewSession::default()
            })
            .unwrap_err();
        assert!(
            why.contains("`folder`") && why.contains("containers") && why.contains("`repo`"),
            "{why}"
        );
        assert!(n.held.lock().unwrap().is_empty());
        assert!(mock.said().is_empty(), "{:?}", mock.said());
        assert!(!dir.path().join("ws").join("scratch").exists());
    }

    /// The claimed-pod path (plan 13's open item): the pod's `serve` watches
    /// its own workspace, a turn has finished, then a file moves; the change
    /// set reaches the node's clients through the bridge. (On kind nothing
    /// showed because `attach --json`, nothing submitted, ends at the first
    /// run it is shown, replayed too: it left before the file moved.)
    #[test]
    fn a_pod_sessions_changes_reach_the_nodes_clients_through_the_bridge() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("pod-work");
        repo(&work);
        let hub = Hub::new("inner-1");
        // What the pod's `serve` does at start (`Hosting::host_in`, no `ORRERY_NO_WATCH`).
        let _watch = watch_changes(&work, &hub).expect("a git workspace is watched");
        hub.publish_agui(vec![
            orrery_agui::AguiEvent::RunStarted {
                thread_id: "inner-1".into(),
                run_id: "r1".into(),
            },
            orrery_agui::AguiEvent::RunFinished {
                thread_id: "inner-1".into(),
                run_id: "r1".into(),
                result: None,
                outcome: None,
                usage: None,
            },
        ]);
        let mock = Arc::new(Mock::default());
        *mock.inner.lock().unwrap() = Some(super::inner_serve::Inner {
            hub,
            ops: None,
            work: None,
        });
        let n = node(dir.path(), &mock, true);
        let id = "00000000-0000-4000-8000-000000000011";
        let s = start(&n, dir.path(), id);
        let b = held(&n, id);
        until("ready", || b.phase() == Phase::Ready);
        assert_eq!(b.inner.lock().unwrap().as_deref(), Some("inner-1"));
        std::fs::write(work.join("new.txt"), "made in the pod\n").unwrap();
        until("the change set on the node's hub", || {
            s.hub
                .join(Some(0))
                .replay
                .unwrap_or_default()
                .iter()
                .any(|f| {
                    matches!(&f.event, orrery_agui::AguiEvent::Custom { name, value }
                    if name == orrery_agui::SESSION_CHANGES
                        && value.to_string().contains("new.txt"))
                })
        });
        let frames = s.hub.join(Some(0)).replay.unwrap();
        assert!(
            frames.iter().any(|f| matches!(&f.event,
                orrery_agui::AguiEvent::RunFinished { thread_id, .. } if thread_id == id)),
            "the inner run is the node's session's"
        );
    }

    /// G85 (decision 0011): a pod session's Open file, Commit and Push run
    /// on its `/work` through its `serve`, never on the node's stale copy;
    /// asleep, it says what to do.
    #[test]
    fn a_pod_sessions_workspace_actions_run_in_its_pod() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("pod-work");
        repo(&work);
        std::fs::write(work.join("a.txt"), "changed in the pod\n").unwrap();
        let mock = Arc::new(Mock::default());
        *mock.inner.lock().unwrap() = Some(super::inner_serve::Inner {
            hub: Hub::new("inner-1"),
            ops: None,
            work: Some(work.clone()),
        });
        let n = node(dir.path(), &mock, true);
        let id = "00000000-0000-4000-8000-000000000013";
        let s = start(&n, dir.path(), id);
        let b = held(&n, id);
        until("ready", || b.phase() == Phase::Ready);
        let table = Sessions::new();
        table.insert(s);
        let read =
            n.rt.block_on(table.workspace_request(&serde_json::json!({
                "t": "workspace.read", "session": id, "path": "a.txt"
            })))
            .expect("read in the pod");
        assert_eq!(
            read["text"].as_str().unwrap().replace('\r', ""),
            "changed in the pod\n",
            "the pod's file, not the node's copy: {read}"
        );
        let committed =
            n.rt.block_on(table.workspace_request(&serde_json::json!({
                "t": "workspace.commit", "session": id, "message": "from the pod"
            })))
            .expect("commit in the pod");
        assert!(committed["sha"].is_string(), "{committed}");
        assert_eq!(
            run_git(&work, &["log", "-1", "--format=%s"]),
            "from the pod"
        );
        let missing =
            n.rt.block_on(table.workspace_request(&serde_json::json!({
                "t": "workspace.read", "session": id, "path": "nope.txt"
            })))
            .unwrap_err();
        assert_eq!(
            missing.code,
            orrery_proto::WorkspaceErrorCode::NotFound,
            "its code: {}",
            missing.message
        );

        b.hibernate_now();
        let asleep =
            n.rt.block_on(table.workspace_request(&serde_json::json!({
                "t": "workspace.read", "session": id, "path": "a.txt"
            })))
            .unwrap_err();
        assert_eq!(asleep.code, orrery_proto::WorkspaceErrorCode::Unavailable);
        assert!(
            asleep.message.contains("send it a message"),
            "{}",
            asleep.message
        );
    }

    /// An install on the node reaches a running pod session (decision 0064):
    /// the cache is filled under the new hash, and the `serve` relinks it and
    /// writes its configuration rendered again.
    #[test]
    fn an_install_on_the_node_reaches_a_running_container_sessions_serve() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("inner-home");
        let mock = Arc::new(Mock::default());
        *mock.inner.lock().unwrap() = Some(super::inner_serve::Inner {
            hub: Hub::new("inner-1"),
            ops: Some(Arc::new(crate::cmd::serve::InnerBridge {
                db: dir.path().join("inner.db"),
                home: home.clone(),
                cache: dir.path().join("ext-cache"),
            })),
            work: None,
        });
        let n = node(dir.path(), &mock, true);
        let id = "00000000-0000-4000-8000-000000000012";
        let _s = start(&n, dir.path(), id);
        let b = held(&n, id);
        until("ready", || b.phase() == Phase::Ready);
        *pods().lock().unwrap() = Arc::downgrade(&n);
        assert!(runs_pods());
        assert_eq!(live_pods(), vec![(id.to_owned(), "inner-1".to_owned())]);
        assert!(matches!(pod_store(id), Some(PodStore::Live(_))));

        let ext = dir.path().join("installed/hello");
        std::fs::create_dir_all(&ext).unwrap();
        std::fs::write(ext.join("orrery.toml"), "[extension]\nid = \"hello\"\n").unwrap();
        n.rt.block_on(n.extensions_changed());
        let hash = n.ext_hash.lock().unwrap().clone().expect("a hash");
        assert_ne!(hash, "h1", "the cache moved");
        let cached = dir.path().join("ext-cache").join(&hash).join("extensions");
        assert!(cached.join("hello/orrery.toml").is_file());
        assert!(
            home.join("config.toml").is_file(),
            "its configuration rendered again"
        );
        #[cfg(unix)]
        assert_eq!(std::fs::read_link(home.join("extensions")).unwrap(), cached);
        #[cfg(not(unix))]
        assert_eq!(
            std::fs::read_to_string(home.join("extensions")).unwrap(),
            cached.display().to_string()
        );

        // Removed: the link goes.
        std::fs::remove_dir_all(dir.path().join("installed")).unwrap();
        n.rt.block_on(n.extensions_changed());
        assert!(n.ext_hash.lock().unwrap().is_none());
        assert!(std::fs::symlink_metadata(home.join("extensions")).is_err());

        b.hibernate_now();
        assert!(
            matches!(pod_store(id), Some(PodStore::Wait)),
            "its volume holds the store"
        );
        *pods().lock().unwrap() = Weak::new();
    }

    #[test]
    fn a_container_session_runs_through_the_runner_and_its_end_takes_its_state() {
        let dir = tempfile::tempdir().unwrap();
        let mock = Arc::new(Mock::default());
        let n = node(dir.path(), &mock, false);
        let s = start(&n, dir.path(), "00000000-0000-4000-8000-000000000001");
        mock.wait_for("spawn 00000000-0000-4000-8000-000000000001");
        let said = mock.said();
        assert!(
            said[0].starts_with("start 00000000-0000-4000-8000-000000000001 "),
            "{said:?}"
        );
        let line = mock.spawned.lock().unwrap().join(" ");
        assert!(
            line.contains("ORRERY_NO_WATCH=1"),
            "Docker: the node watches the bind mount: {line}"
        );
        assert!(line.contains("ORRERY_EXTENSION_HASH=h1"), "{line}");
        // Its state directory goes with it (never replicated: not joined).
        let state = dir
            .path()
            .join(CONTAINER_STATE)
            .join("00000000-0000-4000-8000-000000000001");
        std::fs::create_dir_all(&state).unwrap();
        (s.on_end.clone().unwrap())();
        assert!(
            !state.exists(),
            "container-state/00000000-0000-4000-8000-000000000001 is removed"
        );
        // The sweep takes what a crash left behind, and keeps what still syncs.
        let (left, syncing) = (
            dir.path().join(CONTAINER_STATE).join("old"),
            dir.path().join(CONTAINER_STATE).join("busy"),
        );
        std::fs::create_dir_all(&left).unwrap();
        std::fs::create_dir_all(&syncing).unwrap();
        std::fs::write(
            dir.path().join("cloud-sync.json"),
            r#"[{"remote":"busy","kernel":"k","db":"x"}]"#,
        )
        .unwrap();
        n.sweep_now(false);
        assert!(!left.exists() && syncing.exists());
    }

    #[test]
    fn a_pod_session_watches_inside_and_its_snapshot_lets_the_volume_go() {
        let dir = tempfile::tempdir().unwrap();
        let mock = Arc::new(Mock::default());
        let n = node(dir.path(), &mock, true);
        let _s = start(&n, dir.path(), "00000000-0000-4000-8000-000000000002");
        mock.wait_for("spawn 00000000-0000-4000-8000-000000000002");
        let line = mock.spawned.lock().unwrap().join(" ");
        assert!(
            !line.contains("ORRERY_NO_WATCH"),
            "the pod's serve watches /work: {line}"
        );
        let b = n
            .held
            .lock()
            .unwrap()
            .iter()
            .find(|b| b.id == "00000000-0000-4000-8000-000000000002")
            .cloned()
            .unwrap();
        assert!(
            b.watch.lock().unwrap().is_none(),
            "nothing watched on the node"
        );
        b.hibernate_now();

        // The pod's /work holds work in progress the node's clone lacks.
        let pod = dir.path().join("pod-work");
        copy_tree(&b.prepared.workspace, &pod).unwrap();
        std::fs::write(pod.join("a.txt"), "a, changed in the pod\n").unwrap();
        std::fs::write(pod.join("new.txt"), "untracked\n").unwrap();
        *mock.pod_work.lock().unwrap() = Some(pod);
        n.rt.block_on(b.snapshot_now()).unwrap();
        assert!(
            mock.said()
                .contains(&"destroy 00000000-0000-4000-8000-000000000002".to_owned()),
            "{:?}",
            mock.said()
        );
        assert!(b.container.lock().unwrap().is_none(), "no volume, no pod");
        let ws = &b.prepared.workspace;
        assert_eq!(
            std::fs::read_to_string(ws.join("a.txt"))
                .unwrap()
                .replace('\r', ""),
            "a, changed in the pod\n"
        );
        assert_eq!(
            std::fs::read_to_string(ws.join("new.txt"))
                .unwrap()
                .replace('\r', ""),
            "untracked\n"
        );
        let status = run_git(ws, &["status", "--porcelain"]);
        assert!(
            status.contains("M a.txt") && status.contains("?? new.txt"),
            "the WIP uncommitted as it was: {status}"
        );
        let state = dir
            .path()
            .join(CONTAINER_STATE)
            .join("00000000-0000-4000-8000-000000000002/sessions.db");
        assert_eq!(std::fs::read_to_string(state).unwrap(), "pod state");
        let kept: Vec<Remembered> = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join(CONTAINER_SESSIONS)).unwrap(),
        )
        .unwrap();
        assert!(
            kept.iter()
                .any(|r| r.id == "00000000-0000-4000-8000-000000000002" && r.fresh),
            "remembered as needing a fresh pod"
        );

        // The next message: a fresh pod on that workspace, its serve resumed.
        mock.calls.lock().unwrap().clear();
        *b.inner.lock().unwrap() = Some("k2".into());
        b.wake(true).unwrap();
        mock.wait_for("spawn 00000000-0000-4000-8000-000000000002");
        assert!(
            mock.said()[0].starts_with("start 00000000-0000-4000-8000-000000000002 "),
            "{:?}",
            mock.said()
        );
        assert!(
            mock.spawned
                .lock()
                .unwrap()
                .join(" ")
                .contains("--resume k2")
        );
    }

    /// G86: a pod killed before it pushed its last rows, then ended: its
    /// store comes off the volume before the volume goes, marked as the
    /// latest, and stays until Cloud holds it.
    #[cfg(feature = "cloud")]
    #[test]
    fn an_ended_pod_sessions_store_is_saved_before_its_volume_goes() {
        let id = "00000000-0000-4000-8000-000000000009";
        let dir = tempfile::tempdir().unwrap();
        let mock = Arc::new(Mock::default());
        let n = node(dir.path(), &mock, true);
        let _s = start(&n, dir.path(), id);
        mock.wait_for(&format!("spawn {id}"));
        let b = n
            .held
            .lock()
            .unwrap()
            .iter()
            .find(|b| b.id == id)
            .cloned()
            .unwrap();
        *b.inner.lock().unwrap() = Some("k9".into());
        b.end();
        let said = mock.said();
        let saved = said.iter().position(|c| c == &format!("save_state {id}"));
        let gone = said.iter().position(|c| c == &format!("destroy {id}"));
        assert!(
            saved.is_some() && saved < gone,
            "saved, then destroyed: {said:?}"
        );
        let state = dir.path().join(CONTAINER_STATE).join(id);
        assert_eq!(
            std::fs::read_to_string(state.join("sessions.db")).unwrap(),
            "pod state at its end"
        );
        assert!(state.join(POD_ENDED).exists(), "marked as the latest copy");
    }

    #[cfg(feature = "cloud")]
    #[test]
    fn a_pod_session_moves_from_its_volume_and_lands_as_a_clone_of_its_own() {
        use crate::cmd::handoff::Host as _;
        let dir = tempfile::tempdir().unwrap();
        let mock = Arc::new(Mock::default());
        let n = node(dir.path(), &mock, true);
        let table = Arc::new(Sessions::new());
        n.set_table(&table);
        let s = start(&n, dir.path(), "00000000-0000-4000-8000-000000000003");
        table.insert(s);
        mock.wait_for("spawn 00000000-0000-4000-8000-000000000003");
        let moves = ContainerMoves(Arc::downgrade(&n));
        // Its serve never ran: nothing to move, said.
        assert!(
            moves
                .record("00000000-0000-4000-8000-000000000003")
                .is_none()
        );
        let b = n
            .held
            .lock()
            .unwrap()
            .iter()
            .find(|b| b.id == "00000000-0000-4000-8000-000000000003")
            .cloned()
            .unwrap();
        *b.inner.lock().unwrap() = Some("k3".into());
        *b.container.lock().unwrap() = Some(container("00000000-0000-4000-8000-000000000003"));
        let pod = dir.path().join("pod-work");
        copy_tree(&b.prepared.workspace, &pod).unwrap();
        std::fs::write(pod.join("b.txt"), "from the pod\n").unwrap();
        *mock.pod_work.lock().unwrap() = Some(pod);
        let record = moves
            .record("00000000-0000-4000-8000-000000000003")
            .expect("a record");
        assert_eq!(record.kernel, "k3");
        assert_eq!(
            record.store,
            dir.path()
                .join(CONTAINER_STATE)
                .join("00000000-0000-4000-8000-000000000003")
        );
        assert_eq!(
            record.prepared.workspace,
            dir.path()
                .join("handoff-out/00000000-0000-4000-8000-000000000003/work"),
            "copied off the volume"
        );
        assert!(record.prepared.workspace.join("b.txt").is_file());
        let said = mock.said();
        assert!(
            said.iter()
                .any(|c| c == "snapshot 00000000-0000-4000-8000-000000000003")
                && said
                    .last()
                    .is_some_and(|c| c == "hibernate 00000000-0000-4000-8000-000000000003"),
            "{said:?}"
        );
        assert_eq!(b.phase(), Phase::Hibernated);

        // Landing here: a worktree (what `handoff::place` makes) becomes a clone.
        let src = dir.path().join("there");
        repo(&src);
        let wt = dir.path().join("ws/worktrees/m1");
        run_git(
            &src,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "agent/m1",
                "--",
                &wt.display().to_string(),
            ],
        );
        std::fs::write(wt.join("a.txt"), "wip\n").unwrap();
        std::fs::write(wt.join("u.txt"), "untracked\n").unwrap();
        let store = dir.path().join("handoff-sessions/m1-2");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(store.join("sessions.db"), "imported").unwrap();
        moves.adopt(
            HostRecord {
                id: "m1".into(),
                kernel: "km".into(),
                prepared: Prepared {
                    workspace: wt.clone(),
                    source: Some(src.clone()),
                    made: true,
                    ..Prepared::default()
                },
                agent: "default".into(),
                store: store.clone(),
                ..HostRecord::default()
            },
            "Moved here from pc by orrery at 10:00 UTC".into(),
        );
        assert!(table.get("m1").is_some(), "on the table");
        let m = n
            .held
            .lock()
            .unwrap()
            .iter()
            .find(|b| b.id == "m1")
            .cloned()
            .unwrap();
        let ws = m.prepared.workspace.clone();
        assert_eq!(ws, dir.path().join("ws/clones/m1"));
        assert!(ws.join(".git").is_dir(), "a clone, not a worktree");
        assert_eq!(
            run_git(&ws, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
            "agent/m1"
        );
        let status = run_git(&ws, &["status", "--porcelain"]);
        assert!(
            status.contains("M a.txt") && status.contains("?? u.txt"),
            "{status}"
        );
        assert!(!wt.exists(), "the worktree went");
        assert_eq!(
            std::fs::read_to_string(dir.path().join(CONTAINER_STATE).join("m1/sessions.db"))
                .unwrap(),
            "imported"
        );
        assert!(m.container.lock().unwrap().is_none());
        mock.calls.lock().unwrap().clear();
        m.wake(true).unwrap();
        mock.wait_for("spawn m1");
        assert!(
            mock.said()[0].starts_with("start m1 "),
            "a fresh container: {:?}",
            mock.said()
        );
        assert!(
            mock.spawned
                .lock()
                .unwrap()
                .join(" ")
                .contains("--resume km")
        );

        // Released after a move: a stub on the table, nothing of it here.
        moves.release(
            "m1",
            serde_json::json!({ "machine_name": "vps", "by": "orrery", "at": 0 }),
        );
        assert!(
            table
                .get("m1")
                .is_some_and(|s| s.status.as_ref().is_some_and(|f| f().is_some())),
            "the moved stub"
        );
        assert!(!ws.exists(), "its clone goes: the work travelled");
        assert!(
            dir.path().join(CONTAINER_STATE).join("m1").exists(),
            "a store the node cannot read is kept, never lost"
        );
    }

    #[cfg(feature = "cloud")]
    #[test]
    fn handoff_is_the_nodes_whatever_way_it_is_asked() {
        let sid = SessionId::new();
        let text = |t: &str| Request::TurnSubmit {
            id: ReqId::new(),
            session: sid,
            input: UserInput::text(t),
        };
        assert_eq!(
            handoff_arg(&text("/handoff vps skip")).as_deref(),
            Some("vps skip")
        );
        assert_eq!(handoff_arg(&text("/handoff")).as_deref(), Some(""));
        assert_eq!(handoff_arg(&text("/handoffs")), None);
        assert_eq!(handoff_arg(&text("hello")), None);
        let cmd = Request::Command {
            id: ReqId::new(),
            session: sid,
            name: "handoff".into(),
            args: Some(serde_json::json!({ "arg": "pc" })),
        };
        assert_eq!(handoff_arg(&cmd).as_deref(), Some("pc"));
        let req = Request::SessionHandoff {
            id: ReqId::new(),
            session: sid,
            to: "vps".into(),
            untracked: Some("include".into()),
            turn: None,
        };
        assert_eq!(handoff_arg(&req).as_deref(), Some("vps include"));
    }

    #[cfg(not(feature = "k8s"))]
    #[test]
    fn a_cluster_node_without_the_cluster_runner_stops_naming_the_build() {
        let dir = tempfile::tempdir().unwrap();
        let settings = NodeSettings {
            sessions: SessionsWhere::K8s,
            ..NodeSettings::default()
        };
        let Err(why) = containers(
            &settings,
            &SessionSettings::default(),
            dir.path(),
            &[],
            std::collections::BTreeMap::new(),
        ) else {
            panic!("a k8s node without the runner must not start");
        };
        assert!(
            why.contains("--features k8s") && why.contains("node.sessions"),
            "{why}"
        );
    }

    /// An install wakes the extension loop at once (audit P16): no 3 s walk
    /// of the tree, and the 30 s poll is only the fallback.
    #[tokio::test]
    async fn an_install_wakes_the_extension_watch() {
        let home = tempfile::tempdir().unwrap();
        let installed = home.path().join("extensions");
        std::fs::create_dir_all(&installed).unwrap();
        let (watch, mut woke) = extensions_watch(&installed);
        assert!(watch.is_some(), "the watch starts on an existing folder");
        let before = extensions_stamp(&installed);
        std::fs::create_dir_all(installed.join("git")).unwrap();
        std::fs::write(installed.join("git").join("orrery.toml"), "id = 'git'").unwrap();
        let got = tokio::time::timeout(Duration::from_secs(10), woke.recv()).await;
        assert_eq!(got, Ok(Some(())), "the watch saw the install");
        assert_ne!(extensions_stamp(&installed), before);
        assert!(EXT_POLL >= Duration::from_secs(30));
    }

    /// A folder that is not there: no watch, and the loop falls back to polling.
    #[tokio::test]
    async fn a_missing_folder_falls_back_to_the_poll() {
        let home = tempfile::tempdir().unwrap();
        let (watch, mut woke) = extensions_watch(&home.path().join("absent"));
        assert!(watch.is_none());
        assert_eq!(woke.recv().await, None, "nothing ever wakes it");
    }
}

/// An in-process stand-in for a container's `serve` (tests): one session on
/// a hub, the bridge secret it was started with, its bridge ops, over `/ws`.
#[cfg(test)]
pub(crate) mod inner_serve {
    use super::*;

    struct Quiet;
    impl ControlHandler for Quiet {
        fn control(&self, _: Request) -> Result<serde_json::Value, TransportError> {
            Ok(serde_json::Value::Null)
        }
    }

    /// What it serves.
    #[derive(Clone)]
    pub struct Inner {
        /// Its one session's hub (`inner-1`).
        pub hub: Hub,
        /// What answers `bridge.*`.
        pub ops: Option<Arc<dyn orrery_transport::node::BridgeOps>>,
        /// Its session's workspace (a pod's `/work`): `workspace.*` act on it.
        pub work: Option<PathBuf>,
    }

    impl Inner {
        /// Listen on loopback; the address.
        pub async fn serve(&self, secret: &str) -> std::net::SocketAddr {
            let mut table = Sessions::new().with_bridge(Some(secret.to_owned()));
            if let Some(ops) = &self.ops {
                table = table.with_bridge_ops(Arc::clone(ops));
            }
            let mut session = NodeSession::new("inner-1", self.hub.clone(), Arc::new(Quiet));
            if let Some(work) = &self.work {
                // Its audit beside, not in, the workspace (a commit takes every change).
                let state = work.with_extension("state");
                table =
                    table.with_workspace(Arc::new(crate::cmd::node::PersonActions::new(&state)));
                session.workspace = Some(work.clone());
            }
            table.insert(session);
            let server = orrery_transport::listener::ws::serve_node(
                "127.0.0.1:0".parse().unwrap(),
                Arc::new(table),
                Duration::from_millis(10),
            )
            .await
            .unwrap();
            let at = server.addr();
            // Lives as long as the test process, like a pod's `serve`.
            std::mem::forget(server);
            at
        }
    }

    /// A connection to it presenting `secret` (the node's bridge when it is
    /// the one it was started with).
    pub async fn connect(
        at: std::net::SocketAddr,
        secret: &str,
    ) -> orrery_transport::listener::ws::WsRequests {
        let hello = orrery_transport::frame::Hello {
            client: Some("orrery-node".to_owned()),
            bridge: Some(secret.to_owned()),
            ..orrery_transport::frame::Hello::default()
        };
        let url = format!("ws://{at}{}", orrery_transport::listener::ws::PATH);
        let client = orrery_transport::listener::ws::connect(&url, hello, None)
            .await
            .unwrap();
        let (frames, requests) = client.into_split();
        // Frames are read (and dropped), so the connection's writer never stalls.
        tokio::spawn(async move {
            let mut frames = frames;
            while frames.next_frame().await.is_some() {}
        });
        requests
    }
}

#[cfg(test)]
mod off_worker_tests {
    /// A wait on a frozen container leaves the node's one worker free.
    #[test]
    fn a_long_wait_does_not_hold_the_worker() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let waiting = tokio::spawn(async {
                super::off_worker(|| std::thread::sleep(std::time::Duration::from_millis(500)));
            });
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            let started = std::time::Instant::now();
            tokio::spawn(async {}).await.unwrap();
            assert!(started.elapsed() < std::time::Duration::from_millis(300));
            waiting.await.unwrap();
        });
    }
}
