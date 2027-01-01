//! `orrery node` - this machine's long-running kernel, holding many sessions.
//!
//! `serve` ran one session in the foreground. A node is the same kernel as a
//! daemon (platform decision 0001 section 1, harness decision 0044): one per
//! machine, many sessions, a key pair of its own, and tokens for clients that
//! are not on this machine.
//!
//! ```text
//! orrery node up [--install]   start it in the background (and at login)
//! orrery node down [--uninstall]
//! orrery node status [--json]  whether it runs, where, and its sessions
//! orrery node token --name <n> a token for a client on another machine
//! orrery node join <relay>     enrol with Orrery Cloud; dial the relay when running
//! orrery node leave            forget that enrolment; stop the node and its start at login
//! orrery node --stdio [--machine <m>]  one connection on stdin/stdout, to this node or one relayed
//! orrery node run              the node in the foreground: what `up` starts
//! ```
//!
//! # Restarting itself
//!
//! The control plane's `restart` command (`POST /machines/:id/restart`) stops
//! the node as `down` would and starts it again: under systemd (a system or
//! user unit) it exits with [`RESTART_EXIT`] and the unit's
//! `Restart=on-failure` brings it back; anywhere else it starts a detached
//! copy of itself with the same arguments, which waits for this process to
//! go before it opens the node's pipe.
//!
//! # Where it keeps things
//!
//! `~/.orrery/node/`: `node.key` and `node.pub` (its Ed25519 key pair),
//! `node.json` (pid, endpoints, fingerprint: what `status` and `attach` read),
//! `node.pid`, and `node.log` (what a detached node said).
//!
//! # Starting at login
//!
//! `up --install` registers it with the system: on Windows a scheduled task
//! for this user's logon, named after the home (two homes, two tasks), that
//! runs `node up` with that `HOME`; a systemd user unit on Linux; a launchd
//! agent on macOS. Without `--install`, `up` starts a detached process and
//! nothing else: it lasts until logout or `down`. `down` leaves the
//! registration (the node comes back at the next login) and says so;
//! `down --uninstall` removes it. `status` names it.
//!
//! # Output to a pipe
//!
//! `up` returns as soon as the node listens, also when a script captures its
//! output (`$(orrery node up)`, `.output()`). The node writes to `node.log`,
//! not to its caller's streams; on Windows, where a process passes every
//! inheritable handle it holds to its children, an `up` whose output is not a
//! terminal first starts a copy of itself through the shell (which passes no
//! handle), and that copy starts the node.
//!
//! Implementation plan: `docs/plans/01-node.md` (platform).

use std::collections::BTreeSet;
use std::io::Write as _;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use orrery_harness::Harness;
use orrery_platform::linux::Linux;
use orrery_platform::{Os, Paths, Processes, Service, Target};
use orrery_transport::auth::NodeKey;
use orrery_transport::listener::ControlHandler;
use orrery_transport::listener::{http, pipe};
use orrery_transport::node::{ColdReplay, HistoryFuture, NodeSession, SessionFactory, Sessions};
use serde::Serialize;

use crate::cmd::node_sessions::{HostLedger, HostRecord, Prepared, now_secs, phase_event};
use orrery_cli_core::args::{Cli, NodeCommand};
pub use orrery_cli_core::cmd::cluster::{
    NodeFile, is_node, node_dir, node_file, read_node_file, running,
};
use orrery_cli_core::cmd::interactive::SETTLE;
use orrery_cli_core::control::KernelControl;
use orrery_cli_core::exit::{Exit, fail, fail_with};
use orrery_cli_core::session::{Session, Setup};
use orrery_cli_core::style::Report;

/// How long `up` waits for the node it started to say where it listens.
const START_WAIT: Duration = Duration::from_secs(30);

/// How long `down` waits for the node to stop by itself.
const STOP_WAIT: Duration = Duration::from_secs(10);

/// The scheduled task's, unit's and agent's name.
pub const SERVICE: &str = "orrery-node";

/// The exit code of a node restarting under systemd (`EX_TEMPFAIL`): not 0,
/// so the unit's `Restart=on-failure` starts it again.
pub const RESTART_EXIT: i32 = 75;

/// Set when the control plane asked this node to restart.
static RESTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `ORRERY_NODE_AFTER=<pid>`: a restarted node waits for its predecessor.
const AFTER_ENV: &str = "ORRERY_NODE_AFTER";

/// `ORRERY_NODE_HOP=1`: this `up` was started by another one, through the
/// shell, so it holds none of its caller's handles (Windows; see [`hop`]).
const HOP_ENV: &str = "ORRERY_NODE_HOP";

/// Restart this node (the control plane's `restart` command): stop it as
/// `node.stop` does, then start it again ([`restart_self`]). False when the
/// node cannot be stopped this way.
pub fn request_restart(sessions: &Sessions) -> bool {
    RESTART.store(true, std::sync::atomic::Ordering::SeqCst);
    sessions.stop()
}

/// After a stop the control plane asked to be a restart: come back.
fn restart_self(dir: &Path) -> ! {
    // A systemd unit restarts what exits non-zero (`Restart=on-failure`).
    if std::env::var_os("INVOCATION_ID").is_some() {
        Report::success("restarting: systemd starts the node again").eprint();
        std::process::exit(RESTART_EXIT);
    }
    let started = std::env::current_exe().and_then(|exe| {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let cwd = std::env::current_dir().unwrap_or_else(|_| dir.to_path_buf());
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_file(dir))?;
        spawn_detached_env(
            &exe,
            &args,
            &cwd,
            &log,
            &[(AFTER_ENV, &std::process::id().to_string())],
        )
    });
    match started {
        Ok(child) => {
            Report::success(format!(
                "restarting: the node starts again as pid {}",
                child.id()
            ))
            .eprint();
            Exit::Ok.exit()
        }
        Err(e) => fail(
            Exit::Kernel,
            format!("the node stopped to restart but could not start again: {e}"),
        ),
    }
}

/// A restarted node: wait (up to 15 s) for the one it replaces to exit, so
/// its pipe and its `node.json` are free.
fn wait_for_predecessor() {
    let Some(pid) = std::env::var(AFTER_ENV)
        .ok()
        .and_then(|p| p.parse::<u32>().ok())
    else {
        return;
    };
    let deadline = Instant::now() + Duration::from_secs(15);
    while alive(pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `orrery node …`.
pub fn dispatch(cli: &Cli, command: &NodeCommand) -> ! {
    match command {
        NodeCommand::Up { install, listen: _ } => {
            up_with(cli, *install, std::env::args().skip(1).collect())
        }
        NodeCommand::Down { uninstall } => down(*uninstall),
        NodeCommand::Status => status(cli),
        NodeCommand::List => list(cli),
        NodeCommand::Default { id } => default(id.as_deref()),
        NodeCommand::Token { name } => token(name),
        NodeCommand::Run { listen } => run(cli, listen.as_deref()),
        NodeCommand::Notify {
            terminal,
            state,
            ask,
            text,
            stdin,
        } => notify(terminal.as_deref(), *state, *ask, text.as_deref(), *stdin),
        NodeCommand::Asking { terminal, tools } => asking(terminal.as_deref(), tools),
        #[cfg(not(feature = "cloud"))]
        NodeCommand::Join { .. } => orrery_cli_core::cmd::no_cloud("orrery node join"),
        #[cfg(not(feature = "cloud"))]
        NodeCommand::Leave => orrery_cli_core::cmd::no_cloud("orrery node leave"),
        #[cfg(feature = "cloud")]
        NodeCommand::Leave => crate::cmd::cloud::leave(),
        #[cfg(feature = "cloud")]
        NodeCommand::Join {
            relay,
            cloud,
            name,
            env_file,
            force,
            no_autostart,
        } => crate::cmd::cloud::join(
            cli,
            &crate::cmd::cloud::JoinArgs {
                relay: relay.as_deref(),
                cloud: cloud.as_deref(),
                name: name.as_deref(),
                env_file: env_file.as_deref(),
                force: *force,
                autostart: !*no_autostart
                    && std::env::var_os("ORRERY_NO_AUTOSTART")
                        .is_none_or(|v| v.is_empty() || v == "0"),
            },
        ),
    }
}

/// The node's pipe name: one per node directory, so two homes on one machine
/// (a test's, a person's) never answer for each other.
#[must_use]
pub fn pipe_name(dir: &Path) -> String {
    // FNV-1a: stable across builds and platforms, which `DefaultHasher` is not.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in dir.display().to_string().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("orrery-node-{hash:016x}")
}

fn pid_file(dir: &Path) -> PathBuf {
    dir.join("node.pid")
}

fn log_file(dir: &Path) -> PathBuf {
    dir.join("node.log")
}

/// Whether a process with this id exists.
fn alive(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut system = System::new();
    let pid = Pid::from_u32(pid);
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    system.process(pid).is_some()
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The node's key, if it has one already. `serve` checks tokens only then,
/// and never makes a key of its own.
#[must_use]
pub fn existing_key() -> Option<NodeKey> {
    let dir = orrery_config::layer::user_dir()?.join("node");
    if !NodeKey::key_file(&dir).is_file() {
        return None;
    }
    NodeKey::load_or_create(&dir).ok()
}

/// What every session a node hosts is built from, and the sessions it keeps.
pub(crate) struct Hosting {
    setup: Setup,
    config: orrery_cli_core::flows::ConfigSource,
    /// The workspace's `.orrery` layer is in force (trusted, and a project): only then are its
    /// `.orrery/extensions` read for views (audit S1).
    workspace_layer: bool,
    refused: Vec<orrery_ext_api::ClientGrant>,
    known: BTreeSet<String>,
    workspace: String,
    /// Every session built, until it ends or moves away ([`Hosting::evict`]):
    /// a session owns a runtime, and dropping one on a runtime thread is a
    /// panic. By the id it was opened under: `/new` changes the session's own.
    kept: Mutex<Vec<(String, Session, Arc<KernelControl>)>>,
    /// `[node]`: where sessions run, how long they idle.
    pub(crate) node: orrery_config::node::NodeSettings,
    /// `[session]`: the limits every container session starts with.
    pub(crate) session: orrery_config::session::SessionSettings,
    /// What is wrong with `[node]`, said when the node starts.
    node_error: Option<String>,
    /// The container sessions, on a node with `sessions = "container"`.
    containers: std::sync::OnceLock<Arc<crate::cmd::node_sessions::Containers>>,
    /// Each host session's live-changes watch, by session id.
    watches: Mutex<Vec<(String, orrery_runner::Watch)>>,
    /// `--profile`, so a new session's rules are read the way the node's were.
    profile: Option<String>,
    /// `--provider` named the provider: a flag beats a file, so the layers
    /// read again for a new session never replace it.
    provider_flagged: bool,
    /// `--max-turns` and `--budget`, put back over the layers read again.
    flag_budget: (Option<u32>, Option<u64>),
    /// `--consent`, put back over a folder's own.
    flag_consent: Option<orrery_policy::ConsentMode>,
    /// `orrery node run` only: the host sessions written down so a restart,
    /// an upgrade or a crash brings them back hibernated (`serve` keeps none).
    ledger: OnceLock<Arc<HostLedger>>,
    /// The node's table, so a hibernated session that wakes takes its place.
    table: OnceLock<Weak<Sessions>>,
    /// `orrery node run` only: as whom a session's own commands call this node (`serve` is none a command reaches).
    speaks: OnceLock<Speaks>,
}

/// What a node gives the commands of its sessions, so that `orrery command` in them speaks for their session, as in
/// a terminal of the node.
struct Speaks {
    /// The node's id.
    node: String,
    /// The same the node checks a caller against.
    proofs: Arc<orrery_transport::actions::Proofs>,
}

impl Speaks {
    /// The variables of the commands of session `id`.
    fn env(&self, id: &str) -> std::collections::BTreeMap<String, String> {
        use crate::terminal::{NODE_ID_ENV, PROOF_ENV, SESSION_ENV};
        let path = crate::terminal::path_to_orrery(None).and_then(|p| p.into_string().ok());
        [
            (SESSION_ENV, id.to_owned()),
            (NODE_ID_ENV, self.node.clone()),
            (PROOF_ENV, self.proofs.of(id)),
        ]
        .into_iter()
        .chain(path.map(|p| ("PATH", p)))
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
    }
}

impl Hosting {
    /// Read what the flags and the layers say, once.
    pub(crate) fn from_cli(cli: &Cli, endpoint: Option<String>) -> Self {
        let mut setup = orrery_cli_core::cmd::setup(cli);
        setup.endpoint = endpoint;
        Self::from_setup(cli, setup)
    }

    /// The same, from a setup already read.
    pub(crate) fn from_setup(cli: &Cli, setup: Setup) -> Self {
        let resolved = orrery_cli_core::cmd::layers::resolve_quietly(cli, cli.profile.as_deref());
        let effective = resolved.values.effective();
        let (node, node_error) = match effective.as_table().map_or_else(
            || Ok(Default::default()),
            orrery_config::node::NodeSettings::from_config,
        ) {
            Ok(node) => (node, None),
            Err(why) => (Default::default(), Some(why)),
        };
        let (session, node_error) = match effective.as_table().map_or_else(
            || Ok(Default::default()),
            orrery_config::session::SessionSettings::from_config,
        ) {
            Ok(session) => (session, node_error),
            Err(why) => (Default::default(), node_error.or(Some(why))),
        };
        Self {
            node,
            session,
            node_error,
            containers: std::sync::OnceLock::new(),
            watches: Mutex::new(Vec::new()),
            workspace: setup.workspace.display().to_string(),
            setup,
            config: orrery_cli_core::cmd::interactive::config_source(cli),
            workspace_layer: resolved.loads_workspace_layer(),
            refused: orrery_cli_core::ui::managed_refused_grants(&resolved),
            known: orrery_cli_core::ui::known_elements(&resolved),
            kept: Mutex::new(Vec::new()),
            profile: cli.profile.clone(),
            provider_flagged: !cli.provider.is_empty(),
            flag_budget: (cli.max_turns, cli.budget),
            flag_consent: cli.consent.map(Into::into),
            ledger: OnceLock::new(),
            table: OnceLock::new(),
            speaks: OnceLock::new(),
        }
    }

    /// The node's setup for the session clients call `id`: its commands speak for it. `None`, for one whose asker chose
    /// no id: nobody could name it beforehand, so nobody shows it as a session of theirs.
    fn setup_of(&self, id: Option<&str>) -> Setup {
        let mut setup = self.setup.clone();
        if let Some((speaks, id)) = self.speaks.get().zip(id) {
            setup.child_env = speaks.env(id).into();
        }
        setup
    }

    /// What the layers on disk say **now**, for a session starting in
    /// `workspace`: the cloud's configuration (`/node/config`, merged into the
    /// user layer) changes while the node runs, and "new sessions use it"
    /// (decision 0045 §7, decision 0052) is only true if each one reads it.
    /// The permission rules, and — unless `--provider` named one — the
    /// provider, its model and the kernel's limits. A node keeps running on a
    /// bad file, and opens no session on what it read before it.
    ///
    /// `profile` is the one the session names (`sessions.new { agent }`,
    /// decision 0061 §4), which wins over the node's `--profile`; its MCP
    /// servers (with its `env`) are the session's.
    ///
    /// # Errors
    ///
    /// When the layers, that named profile or the rules do not resolve: the
    /// session must not start on others than the person wrote.
    pub(crate) fn refresh(
        &self,
        setup: &mut Setup,
        workspace: &Path,
        profile: Option<&str>,
    ) -> Result<(), String> {
        let named = self.named(profile).is_some();
        self.refresh_in(setup, workspace, workspace, profile, Some(named))
    }

    /// The profile somebody asked for: the session's, else `--profile`.
    fn named(&self, profile: Option<&str>) -> Option<String> {
        profile
            .filter(|p| !p.trim().is_empty())
            .or(self.profile.as_deref())
            .map(str::to_owned)
    }

    /// [`Hosting::refresh`] for a session started in `cwd`; `named` as
    /// [`rules_for`] takes it.
    fn refresh_in(
        &self,
        setup: &mut Setup,
        workspace: &Path,
        cwd: &Path,
        profile: Option<&str>,
        named: Option<bool>,
    ) -> Result<(), String> {
        // Whatever else happens, relative paths start in this session's folder.
        setup.top.cwd = Some(cwd.to_path_buf());
        let profile = profile.filter(|p| !p.trim().is_empty());
        let mut ctx = orrery_config::StartupCtx::new(
            orrery_config::ConfigPaths::for_workspace(workspace).with_cwd(cwd),
        );
        if let Some(p) = profile.or(self.profile.as_deref()) {
            ctx = ctx.with_profile(p.to_owned());
        }
        let resolved = orrery_config::resolve(&ctx).map_err(|e| e.to_string())?;
        // The extensions installed now, with their settings and what each was
        // granted: one installed since this process started (an editor's
        // Extensions menu, `orrery install`) is there.
        let installed = orrery_harness::Installed::of(&resolved);
        setup.extensions = installed.sources;
        setup.extension_params = installed.params;
        setup.placements = installed.placements;
        // What this session's project gives the model: its instructions and skills.
        setup.top = orrery_harness::config::top_settings(&resolved, cwd);
        setup.skills = orrery_cli_core::cmd::skills::discover_in(&resolved)
            .skills
            .all()
            .to_vec();
        if profile.is_some() {
            setup.profile.clone_from(&resolved.profile.name);
            setup.mcp_servers = orrery_cli_core::cmd::mcp::declared_in(&resolved);
        }
        setup.policy = Arc::new(rules_for(&resolved, named).map_err(|e| e.to_string())?);
        if self.provider_flagged {
            return Ok(());
        }
        let (provider, kernel) =
            orrery_cli_core::cmd::layered_provider(&resolved, self.flag_budget);
        setup.provider = provider;
        setup.kernel = kernel;
        Ok(())
    }

    /// The settings of a session in `prepared`. One in a folder runs on that
    /// folder's own layers, as bare `orrery` would there, and is refused when
    /// they do not resolve.
    /// `cwd` is where it started, `named` as [`rules_for`] takes it.
    ///
    /// # Errors
    ///
    /// What does not resolve, with its file and line.
    fn settings_for(
        &self,
        setup: &mut Setup,
        prepared: &Prepared,
        cwd: Option<&Path>,
        profile: Option<&str>,
        named: Option<bool>,
    ) -> Result<(), String> {
        let cwd = cwd.unwrap_or(&prepared.workspace);
        if prepared.cwd.is_none() {
            return self.refresh_in(setup, &prepared.workspace, cwd, profile, named);
        }
        let config = self.config_in(&prepared.workspace, Some(cwd), profile);
        let resolved = config.resolve().map_err(|e| e.to_string())?;
        setup.policy = Arc::new(rules_for(&resolved, named).map_err(|e| e.to_string())?);
        setup.top = orrery_harness::config::top_settings(&resolved, cwd);
        orrery_cli_core::cmd::apply_layers(setup, &resolved);
        if let Some(flag) = self.flag_consent {
            let named = Some(setup.profile.as_str()).filter(|n| !n.is_empty());
            setup.consent = orrery_config::profile::clamp_consent(&resolved.values, named, flag);
        }
        let (provider, mut kernel) =
            orrery_cli_core::cmd::layered_provider(&resolved, self.flag_budget);
        if self.provider_flagged {
            kernel.model.clone_from(&setup.kernel.model);
        } else {
            setup.provider = provider;
        }
        setup.kernel = kernel;
        Ok(())
    }

    /// Why a session did not open; for one in a folder, also where its
    /// provider was named, since that is what usually does not.
    fn not_opened(
        &self,
        prepared: &Prepared,
        profile: &str,
        why: &orrery_cli_core::session::SetupError,
    ) -> String {
        let named = prepared
            .cwd
            .as_deref()
            .filter(|_| !self.provider_flagged)
            .and_then(|cwd| {
                self.config_in(&prepared.workspace, Some(cwd), Some(profile))
                    .resolve()
                    .ok()
            })
            .and_then(|resolved| {
                ["provider.kind", "providers.default"]
                    .iter()
                    .find_map(|key| resolved.explain(key).winner().map(|c| c.origin.clone()))
            });
        named.map_or_else(
            || why.to_string(),
            |at| format!("{why} (its provider is named at {at})"),
        )
    }

    /// Where a session in `workspace` reads and saves its settings, started
    /// in `cwd`; `profile` wins over the node's `--profile`.
    fn config_in(
        &self,
        workspace: &Path,
        cwd: Option<&Path>,
        profile: Option<&str>,
    ) -> orrery_cli_core::flows::ConfigSource {
        let mut config = self.config.clone();
        config.workspace = workspace.to_path_buf();
        config.cwd = cwd.map(Path::to_path_buf);
        if let Some(profile) = profile.filter(|p| !p.trim().is_empty()) {
            config.profile = Some(profile.to_owned());
        }
        config
    }

    /// `extensions/status` (decision 0066 §9): every extension of every
    /// session this node holds in its own process, and the kernel's process.
    /// A container's sessions are not in it: their kernels are other processes.
    pub(crate) fn extensions_status(&self) -> serde_json::Value {
        let rows: Vec<_> = self
            .kept
            .lock()
            .expect("kept sessions")
            .iter()
            .map(|(_, session, _)| session.harness().extension_rows())
            .collect();
        serde_json::to_value(orrery_harness::status::aggregate(rows)).unwrap_or_default()
    }

    /// The setup a session is built from.
    pub(crate) fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Where a node's repositories and worktrees go.
    pub(crate) fn workspaces_root(&self) -> PathBuf {
        self.node
            .workspaces
            .clone()
            .unwrap_or_else(|| node_dir().join("workspaces"))
    }

    /// Stop a session's live-changes watch.
    pub(crate) fn unwatch(&self, id: &str) {
        let _gone: Vec<_> = {
            let mut watches = self.watches.lock().expect("watches");
            let (gone, stay) = std::mem::take(&mut *watches)
                .into_iter()
                .partition(|(w, _)| w == id);
            *watches = stay;
            gone
        };
        // Dropped here, after the lock: a watch waits for its thread, and every
        // other session of the node would wait with it.
    }

    /// What ending a session does (`sessions.end`), blocking until it is done:
    /// what runs is stopped and waited for, its processes go, its kernel is
    /// let go, then what the node made for it is removed.
    fn ends(self: &Arc<Self>, kernel: &str, prepared: Prepared) -> Arc<dyn Fn() + Send + Sync> {
        let (hosting, kernel, keep) = (
            Arc::downgrade(self),
            kernel.to_owned(),
            self.node.keep_workspace,
        );
        Arc::new(move || {
            if let Some(h) = hosting.upgrade() {
                h.stop(&kernel);
            }
            if !keep {
                prepared.remove();
            }
        })
    }

    /// Stop the kernel `kernel` and all it runs, and let go of it. Its
    /// processes are stopped here and not with the kernel, which a client
    /// still attached keeps alive: one of them may hold the session's folder.
    fn stop(&self, kernel: &str) {
        let found = self
            .kept
            .lock()
            .expect("kept sessions")
            .iter()
            .find(|(id, ..)| id == kernel)
            .map(|(_, session, control)| (session.harness(), Arc::clone(control)));
        if let Some((harness, control)) = found {
            control.end();
            harness.handle().block_on(async {
                let settled = async {
                    control.settle(SETTLE).await;
                    // A `!` command runs in a flow, which is no turn.
                    while control.flows().is_some_and(|f| f.busy()) {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                };
                if tokio::time::timeout(SETTLE, settled).await.is_err() {
                    tracing::warn!(%kernel, "the ended session is slow to settle");
                }
                if tokio::time::timeout(SETTLE, harness.stop_processes())
                    .await
                    .is_err()
                {
                    tracing::warn!(%kernel, "a process of the ended session is slow to stop");
                }
            });
        }
        self.unwatch(kernel);
        self.evict(kernel);
    }

    /// Let go of the kernel `kernel` (a session that ended, or moved away,
    /// decision 0014): out of [`Hosting::kept`], and its runtime dropped on a
    /// thread of its own once nothing else holds it, never on a runtime's
    /// thread.
    fn evict(&self, kernel: &str) {
        let gone: Vec<(String, Session, Arc<KernelControl>)> = {
            let mut kept = self.kept.lock().expect("kept sessions");
            let (gone, stay) = std::mem::take(&mut *kept)
                .into_iter()
                .partition(|(id, ..)| id == kernel);
            *kept = stay;
            gone
        };
        if gone.is_empty() {
            return;
        }
        let kernel = kernel.to_owned();
        let _ = std::thread::Builder::new()
            .name("orrery-node-evict".to_owned())
            .spawn(move || {
                const OFTEN_FOR: Duration = Duration::from_secs(600);
                for (_, session, control) in gone {
                    // The clients still attached let go of it first.
                    drop_alone(control, OFTEN_FOR);
                    let harness = session.harness();
                    drop(session);
                    drop_alone(harness, OFTEN_FOR);
                    tracing::info!(%kernel, "let go of the session's kernel");
                }
            });
    }

    /// Put a built session on the node: its control surface, its declared
    /// screen, its consent gate and its history.
    pub(crate) fn host(self: &Arc<Self>, session: Session) -> NodeSession {
        let workspace = self.setup.workspace.clone();
        let kernel = session.id().to_string();
        let mut node = self.host_in_as(session, &workspace, self.config.cwd.as_deref(), None, true);
        // Turns, tokens, errors and the log the control plane shows (plan 07).
        crate::cmd::node_sessions::activity().track(&node.id, &node.hub, "started");
        let prepared = Prepared {
            workspace,
            profile: self.profile.clone(),
            ..Prepared::default()
        };
        node.on_end = Some(self.ends(&kernel, prepared.clone()));
        self.keep(&mut node, &kernel, &self.setup, prepared, (false, None));
        node
    }

    /// Write a host session down (`orrery node run` only) and keep its row
    /// current: a run marks it `ran`, every run moves its last activity, and
    /// ending it forgets it. `(ran, last_activity)` carry a resumed one's.
    /// `kernel` and `setup` are the session's own: a resumed one's state
    /// directory is its row's, never this node's (which follows its cwd), so
    /// it resumes after any number of restarts. The store is kept absolute.
    fn keep(
        &self,
        node: &mut NodeSession,
        kernel: &str,
        setup: &Setup,
        prepared: Prepared,
        (ran, last_activity): (bool, Option<i64>),
    ) {
        let Some(ledger) = self.ledger.get() else {
            return;
        };
        ledger.put(HostRecord {
            id: node.id.clone(),
            kernel: kernel.to_owned(),
            prepared,
            agent: setup.profile.clone(),
            cwd: setup
                .top
                .cwd
                .as_ref()
                .map(|cwd| std::path::absolute(cwd).unwrap_or_else(|_| cwd.clone())),
            model: model_of(setup.provider.as_ref()),
            store: std::path::absolute(&setup.state_dir)
                .unwrap_or_else(|_| setup.state_dir.clone()),
            started_ms: node.started_ms,
            last_activity,
            ran,
            hibernated_at: None,
        });
        let (rows, id) = (Arc::downgrade(ledger), node.id.clone());
        node.hub.tap(Arc::new(move |event| {
            use orrery_agui::AguiEvent;
            let started = matches!(event, AguiEvent::RunStarted { .. });
            let ended = matches!(
                event,
                AguiEvent::RunFinished { .. } | AguiEvent::RunError { .. }
            );
            if !(started || ended) {
                return;
            }
            if let Some(rows) = rows.upgrade() {
                rows.update(&id, |r| {
                    r.ran |= started;
                    r.last_activity = Some(now_secs());
                });
            }
        }));
        let (rows, id, before) = (Arc::downgrade(ledger), node.id.clone(), node.on_end.take());
        node.on_end = Some(Arc::new(move || {
            if let Some(rows) = rows.upgrade() {
                rows.forget(&id);
            }
            if let Some(before) = &before {
                before();
            }
        }));
    }

    /// A host session the last node held, on the table again without its
    /// kernel: listed `hibernated`; its first attach or message resumes it.
    fn sleeping(self: &Arc<Self>, record: HostRecord) -> NodeSession {
        let hub = orrery_transport::Hub::new(&record.agent);
        crate::cmd::node_sessions::activity().track(
            &record.id,
            &hub,
            "restored after a node restart; hibernated until the next attach or message",
        );
        let asleep = Arc::new(Sleeping {
            hosting: Arc::downgrade(self),
            record: record.clone(),
            hub: hub.clone(),
            woken: Mutex::new(None),
            awake: std::sync::atomic::AtomicBool::new(false),
        });
        let mut node = NodeSession::new(
            record.id.clone(),
            hub,
            Arc::new(SleepingControl(Arc::clone(&asleep))) as Arc<dyn ControlHandler>,
        );
        node.gate = Some(Arc::new(SleepingGate(Arc::clone(&asleep))));
        node.label = Some(record.prepared.workspace.display().to_string());
        node.workspace = Some(record.prepared.workspace.clone());
        node.repo.clone_from(&record.prepared.repo);
        node.started_ms = record.started_ms;
        let me = Arc::downgrade(&asleep);
        node.status = Some(Arc::new(move || {
            me.upgrade()
                .filter(|s| !s.awake.load(std::sync::atomic::Ordering::SeqCst))
                .map(|_| "hibernated")
        }));
        let (hosting, keep) = (Arc::downgrade(self), self.node.keep_workspace);
        node.on_end = Some(Arc::new(move || {
            if let Some(h) = hosting.upgrade()
                && let Some(ledger) = h.ledger.get()
            {
                ledger.forget(&record.id);
            }
            if !keep {
                record.prepared.remove();
            }
        }));
        node
    }

    /// Resume a hibernated host session from its store into the hub its
    /// clients already hold: its turns first, so a joiner sees the history
    /// (decision 0006), then `resumed`, then whatever runs next.
    fn resume(
        self: &Arc<Self>,
        record: &HostRecord,
        hub: &orrery_transport::Hub,
    ) -> Result<NodeSession, String> {
        // An id that is not the kernel's was chosen by who asked for the session.
        let chosen = (record.id != record.kernel).then_some(record.id.as_str());
        let mut setup = self.setup_of(chosen);
        setup.session = orrery_harness::resume::SessionChoice::Resume(record.kernel.clone());
        setup.workspace.clone_from(&record.prepared.workspace);
        setup.state_dir.clone_from(&record.store);
        setup.profile.clone_from(&record.agent);
        // Whether its profile was named when it started; an older node's row
        // (no `cwd`) with none does not say.
        let named = match (&record.prepared.profile, &record.cwd) {
            (Some(_), _) => Some(true),
            (None, Some(_)) => Some(false),
            (None, None) => None,
        };
        let cwd = record.cwd.as_deref().or(record.prepared.cwd.as_deref());
        if let Err(why) = self.settings_for(
            &mut setup,
            &record.prepared,
            cwd,
            Some(&record.agent),
            named,
        ) {
            let refused = |why: String| {
                format!(
                    "session `{}` is not resumed, its settings do not resolve: {why}. Fix that, then attach again",
                    record.id
                )
            };
            // Only a profile removed since is gone on without: one that is there and wrong
            // is what the session is held to.
            let ctx = orrery_config::StartupCtx::new(
                orrery_config::ConfigPaths::for_workspace(&record.prepared.workspace)
                    .with_cwd(cwd.unwrap_or(&record.prepared.workspace)),
            )
            .with_profile(record.agent.clone());
            let removed = matches!(
                orrery_config::resolve(&ctx),
                Err(orrery_config::ConfigError::NoSuchProfile { .. })
            );
            if record.prepared.cwd.is_some() || !removed {
                return Err(refused(why));
            }
            tracing::warn!(session = %record.id, %why, "its profile does not resolve; resumed on the node's setup");
            // Its workspace still says its rules, and allows nothing by a name that is gone.
            self.settings_for(
                &mut setup,
                &record.prepared,
                cwd,
                None,
                named.filter(|named| !named),
            )
            .map_err(refused)?;
        }
        let session = Session::open_on(&setup, hub.clone()).map_err(|e| {
            format!(
                "session `{}` could not be resumed from its store ({}): {}",
                record.id,
                record.store.display(),
                self.not_opened(&record.prepared, &setup.profile, &e)
            )
        })?;
        let harness = session.harness();
        match harness
            .handle()
            .block_on(harness.store().turns(harness.branch()))
        {
            Ok(rows) => {
                let entries = harness
                    .handle()
                    .block_on(harness.store().entries(harness.session(), None))
                    .unwrap_or_default();
                let cleared = orrery_kernel::cleared_calls(&entries, &rows);
                let frames =
                    orrery_cli_core::cmd::replay::encode_rows(&record.agent, &rows, &cleared)
                        .unwrap_or_default();
                hub.publish_agui(frames.into_iter().map(|f| f.event).collect());
            }
            Err(e) => {
                tracing::warn!(session = %record.id, error = %e, "resumed without its history");
            }
        }
        hub.publish_agui(vec![phase_event("resumed")]);
        // The kernel the watch is filed under; the row keeps the record's own.
        let kernel = session.id().to_string();
        let mut node = self.host_in_as(
            session,
            &record.prepared.workspace,
            cwd,
            record.prepared.repo.as_ref(),
            false,
        );
        // Resumed: the setup block a client opened at `resumed` ends here,
        // as a container session's does at `ready`.
        hub.publish_agui(vec![phase_event("ready")]);
        node.id.clone_from(&record.id);
        node.repo.clone_from(&record.prepared.repo);
        node.started_ms = record.started_ms;
        node.on_end = Some(self.ends(&kernel, record.prepared.clone()));
        if named.is_none() {
            // Its row still does not say, so the next resume is as strict.
            setup.top.cwd = None;
        }
        self.keep(
            &mut node,
            &record.kernel,
            &setup,
            record.prepared.clone(),
            (record.ran, record.last_activity),
        );
        crate::cmd::node_sessions::activity().log(
            &record.id,
            "info",
            "node",
            "resumed from its session store",
        );
        Ok(node)
    }

    /// [`Hosting::host`], for a session working in `workspace`: its live
    /// changes are watched there (decision 0046 §2), unless the node that
    /// started this process watches them itself (`ORRERY_NO_WATCH`: the
    /// `serve` inside a session container). On a repository (`repo`), its
    /// banner names the repository and the session's branch, not the node's
    /// own workspace.
    pub(crate) fn host_in(
        &self,
        session: Session,
        workspace: &Path,
        repo: Option<&orrery_transport::node::RepoInfo>,
    ) -> NodeSession {
        self.host_in_as(session, workspace, None, repo, true)
    }

    /// [`Hosting::host_in`], started in `cwd` when that is not `workspace`
    /// itself; `welcome` false for a session that resumes a
    /// conversation: the first-run welcome (`firstrun`) is for an empty one.
    fn host_in_as(
        &self,
        session: Session,
        workspace: &Path,
        cwd: Option<&Path>,
        repo: Option<&orrery_transport::node::RepoInfo>,
        welcome: bool,
    ) -> NodeSession {
        if std::env::var_os("ORRERY_NO_WATCH").is_none()
            && let Some(watch) = crate::cmd::node_sessions::watch_changes(workspace, &session.hub())
        {
            self.watches
                .lock()
                .expect("watches")
                .push((session.id().to_string(), watch));
        }
        // Its flows resolve the profile it runs, so an extension set picked
        // up mid-session keeps that profile's MCP servers (decision 0060 §5).
        // Named, since the workspace may have another default; except where
        // only the name is wrong, as in a worktree that does not have the
        // profile the node's own workspace defines.
        let mut config = self.config_in(workspace, cwd, Some(session.profile()));
        if config.resolve().is_err() {
            let unnamed = orrery_cli_core::flows::ConfigSource {
                profile: None,
                ..config.clone()
            };
            if unnamed.resolve().is_ok() {
                config = unnamed;
            }
        }
        // The answer for its own workspace: the node's says nothing about another.
        let trusted = config.resolve().is_ok_and(|r| r.trust.is_trusted());
        let control = KernelControl::with_flows(&session, config);
        // Flows and a declared screen, so a client that attaches gets the
        // same commands and the same screen a local one does (decision 0002).
        // No onboarding: nobody is attached yet to be asked anything.
        if let Some(flows) = control.flows() {
            if let Some(repo) = repo {
                flows.set_place(orrery_cli_core::flows::Place {
                    shown: repo.repo.clone(),
                    branch: Some(repo.branch.clone()),
                    dir: workspace.to_path_buf(),
                });
            }
            flows.declare_screen(env!("CARGO_PKG_VERSION"), trusted, welcome);
        }
        // Open for clients: extensions that watch the run start now (decision 0074 §4).
        control.start_subscribers();
        let gate = orrery_cli_core::ui::HttpGate {
            answerers: Arc::clone(session.publisher().answerers()),
            refused: self.refused.clone(),
            known: self.known.clone(),
        };
        let mut node = NodeSession::new(
            session.id().to_string(),
            session.hub(),
            Arc::clone(&control) as Arc<dyn ControlHandler>,
        );
        node.gate = Some(Arc::new(gate));
        node.cold = Some(Arc::new(StoreHistory {
            harness: session.harness(),
            profile: self.setup.profile.clone(),
        }));
        node.label = Some(workspace.display().to_string());
        node.workspace = Some(workspace.to_path_buf());
        self.kept
            .lock()
            .expect("kept sessions")
            .push((session.id().to_string(), session, control));
        node
    }

    /// Leaving (decision 0028): what runs in every session ends `closed`,
    /// and `--continue` carries it on.
    pub(crate) async fn leave(&self) {
        let controls: Vec<Arc<KernelControl>> = self
            .kept
            .lock()
            .expect("kept sessions")
            .iter()
            .map(|(.., c)| Arc::clone(c))
            .collect();
        for control in &controls {
            control.close_all();
        }
        for control in &controls {
            control.settle(SETTLE).await;
        }
        // Every host session comes back hibernated on the next `node up`.
        if let Some(ledger) = self.ledger.get() {
            ledger.hibernate_all(now_secs());
        }
    }
}

/// A host session held hibernated after a node restart (see
/// [`Hosting::sleeping`]): its hub, and its kernel once something woke it.
struct Sleeping {
    hosting: Weak<Hosting>,
    record: HostRecord,
    hub: orrery_transport::Hub,
    /// The resumed session, once awake. Held while waking: a second caller
    /// waits for the first rather than resuming the store twice.
    woken: Mutex<Option<NodeSession>>,
    /// Whether it woke, for a listing: read under the table's lock, so it
    /// never waits on `woken` (held while the kernel is built, and the wake
    /// then takes the table's lock to put the session in).
    awake: std::sync::atomic::AtomicBool,
}

impl Sleeping {
    /// The session, resumed now if it was not. The kernel is built on a
    /// thread of its own (it starts a runtime and blocks on it, which a
    /// runtime's own threads may not do), and takes this one's place on the
    /// table.
    fn wake(&self) -> Result<NodeSession, String> {
        let mut woken = self.woken.lock().expect("woken");
        if let Some(node) = &*woken {
            return Ok(node.clone());
        }
        let hosting = self
            .hosting
            .upgrade()
            .ok_or_else(|| "the node is stopping".to_owned())?;
        let table = hosting.table.get().and_then(Weak::upgrade);
        // Ended while hibernated (`sessions.end`, the sweep), or moved away: a
        // client that still held it does not bring it back.
        if table.as_ref().is_some_and(|t| {
            t.get(&self.record.id)
                .is_none_or(|held| !held.hub.same(&self.hub))
        }) {
            return Err("the session has ended".to_owned());
        }
        let (record, hub, h) = (self.record.clone(), self.hub.clone(), Arc::clone(&hosting));
        let node = std::thread::Builder::new()
            .name("orrery-node-resume".to_owned())
            .spawn(move || {
                let node = h.resume(&record, &hub)?;
                match table {
                    Some(table) => take_place(&table, node),
                    None => Ok(node),
                }
            })
            .map_err(|e| format!("could not resume the session: {e}"))?
            .join()
            .map_err(|_| "resuming the session panicked".to_owned())??;
        tracing::info!(session = %node.id, "resumed after a node restart");
        *woken = Some(node.clone());
        self.awake.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(node)
    }
}

/// Put a resumed session in the place of the one it was, unless that one
/// ended while it was built: then it ends too, its ledger row with it. Blocks
/// as `on_end` does.
fn take_place(table: &Sessions, node: NodeSession) -> Result<NodeSession, String> {
    if table.replace(node.clone()) {
        return Ok(node);
    }
    if let Some(on_end) = &node.on_end {
        on_end();
    }
    Err("the session has ended".to_owned())
}

/// Wait until nothing else holds `held` and drop it on this thread, however
/// long that takes; looking less often once `often_for` has passed.
fn drop_alone<T>(mut held: Arc<T>, often_for: Duration) {
    let since = Instant::now();
    while let Err(back) = Arc::try_unwrap(held) {
        held = back;
        std::thread::sleep(if since.elapsed() < often_for {
            Duration::from_millis(200)
        } else {
            Duration::from_secs(2)
        });
    }
}

/// The rules of a session: with its profile's permission shorthands when that
/// profile was `named` as it started, as `--profile` does, and without when
/// it is only the default. `None`, not known: the shorthands that deny and
/// none that allow, which is no looser than either.
fn rules_for(
    resolved: &orrery_config::ResolvedConfig,
    named: Option<bool>,
) -> Result<orrery_policy::ResolvedRules, orrery_config::ConfigError> {
    match named {
        Some(true) => resolved.rules_in_force(),
        Some(false) => resolved.policy(),
        None => {
            let mut profile = resolved.profile.clone();
            profile.permissions.retain(|s| !s.allowed);
            orrery_config::profile::rules(&profile, &resolved.root, &resolved.layers)
        }
    }
}

/// A hibernated host session's control: the first request resumes it.
struct SleepingControl(Arc<Sleeping>);

impl ControlHandler for SleepingControl {
    fn control(
        &self,
        request: orrery_proto::Request,
    ) -> Result<serde_json::Value, orrery_transport::TransportError> {
        let node = self
            .0
            .wake()
            .map_err(orrery_transport::TransportError::Refused)?;
        node.control.control(request)
    }

    fn control_from(
        &self,
        sender: &orrery_proto::Sender,
        request: orrery_proto::Request,
    ) -> Result<serde_json::Value, orrery_transport::TransportError> {
        let node = self
            .0
            .wake()
            .map_err(orrery_transport::TransportError::Refused)?;
        node.control.control_from(sender, request)
    }

    fn detached(&self, sender: &orrery_proto::Sender) {
        // Never woken for a client leaving.
        let woken = self.0.woken.lock().expect("woken").clone();
        if let Some(node) = woken {
            node.control.detached(sender);
        }
    }
}

/// A hibernated host session's gate: the first attach resumes it, then the
/// resumed session's own gate decides.
struct SleepingGate(Arc<Sleeping>);

impl std::fmt::Debug for SleepingGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SleepingGate")
            .field(&self.0.record.id)
            .finish()
    }
}

impl http::AttachGate for SleepingGate {
    fn attach(&self, declared: &http::Declared) -> Result<http::AttachGuard, String> {
        let node = self.0.wake()?;
        match &node.gate {
            Some(gate) => gate.attach(declared),
            None => Err("the resumed session has no gate to attach through".to_owned()),
        }
    }

    fn grants(&self, declared: &http::Declared) -> Vec<String> {
        // Asked after `attach`, which woke it.
        match self.0.wake().ok().and_then(|n| n.gate) {
            Some(gate) => gate.grants(declared),
            None => orrery_transport::listener::declared_grants(declared),
        }
    }
}

/// What a host node does with a session that moves (platform decision
/// 0014): one that arrives is held hibernated, like one a restart brought
/// back; one that left goes off the table and the ledger, its worktree kept.
#[cfg(feature = "cloud")]
struct MovedSessions(Weak<Hosting>);

#[cfg(feature = "cloud")]
impl crate::cmd::handoff::Host for MovedSessions {
    fn root(&self) -> PathBuf {
        self.0
            .upgrade()
            .map_or_else(|| node_dir().join("workspaces"), |h| h.workspaces_root())
    }

    fn adopt(&self, record: HostRecord, line: String) {
        let Some(h) = self.0.upgrade() else { return };
        let (Some(ledger), Some(table)) = (h.ledger.get(), h.table.get().and_then(Weak::upgrade))
        else {
            return;
        };
        ledger.put(record.clone());
        let node = h.sleeping(record);
        node.hub.publish_agui(
            line.lines()
                .map(|text| orrery_agui::AguiEvent::Custom {
                    name: crate::cmd::node_sessions::SETUP_EVENT.to_owned(),
                    value: serde_json::json!({ "phase": "diagnosis", "cause": "handoff", "level": "warn", "text": text }),
                })
                .collect(),
        );
        table.insert(node);
    }

    fn release(&self, id: &str, moved: serde_json::Value) {
        let Some(h) = self.0.upgrade() else { return };
        if let Some(ledger) = h.ledger.get() {
            if let Some(row) = ledger.rows().into_iter().find(|r| r.id == id) {
                h.stop(&row.kernel);
            }
            ledger.forget(id);
        }
        if let Some(table) = h.table.get().and_then(Weak::upgrade) {
            let was = table.get(id);
            table.insert(moved_stub(id, was.as_ref(), &moved));
        }
    }

    fn retain_days(&self) -> u64 {
        self.0
            .upgrade()
            .map_or(orrery_config::node::DEFAULT_RETAIN_DAYS, |h| {
                h.node.retain_days
            })
    }
}

/// What stays on the table of a node a session left (decision 0014 §8):
/// no kernel, a hub whose replay is the move, so a client attaching late
/// follows it too, and a control that refuses everything with `moved`.
/// Listed `moved` (the heartbeat leaves it out); ending it removes the
/// worktree kept for the move back. Gone with the process.
#[cfg(feature = "cloud")]
pub(crate) fn moved_stub(
    id: &str,
    was: Option<&NodeSession>,
    moved: &serde_json::Value,
) -> NodeSession {
    let name = moved["machine_name"]
        .as_str()
        .unwrap_or("another machine")
        .to_owned();
    let hub = orrery_transport::Hub::new(id);
    let line = crate::cmd::handoff::banner(
        &name,
        moved["by"].as_str().unwrap_or("orrery"),
        moved["at"].as_i64().unwrap_or_default(),
    );
    hub.publish_agui(vec![
        orrery_agui::AguiEvent::Custom {
            name: crate::cmd::node_sessions::SETUP_EVENT.to_owned(),
            value: serde_json::json!({ "phase": "diagnosis", "cause": "handoff", "level": "warn", "text": line }),
        },
        orrery_agui::AguiEvent::Custom {
            name: crate::cmd::handoff::MOVED_EVENT.to_owned(),
            value: moved.clone(),
        },
    ]);
    let why = format!("this session moved to {name}: attach there (`orrery attach {name}/{id}`)");
    let control = move |_: orrery_proto::Request| -> Result<serde_json::Value, orrery_transport::TransportError> {
        Err(orrery_transport::TransportError::denied(crate::cmd::handoff::MOVED, why.clone()))
    };
    let mut stub = NodeSession::new(id, hub, Arc::new(control) as Arc<dyn ControlHandler>);
    if let Some(was) = was {
        stub.label.clone_from(&was.label);
        stub.repo.clone_from(&was.repo);
        stub.started_ms = was.started_ms;
    }
    stub.status = Some(Arc::new(|| Some(MOVED_STATE)));
    let session = id.to_owned();
    stub.on_end = Some(Arc::new(move || {
        if let Some(node) = crate::cmd::handoff::node() {
            node.forget_left(&session);
        }
    }));
    stub
}

/// What `sessions.list` says of a session that moved away.
pub(crate) const MOVED_STATE: &str = "moved";

/// The model a node's sessions talk to, as the node named it, for a ledger
/// row: `fixture`, `<provider>:<model>`, or the provider alone.
fn model_of(provider: Option<&orrery_harness::ProviderChoice>) -> Option<String> {
    match provider? {
        orrery_harness::ProviderChoice::Fixture { .. } => Some("fixture".to_owned()),
        orrery_harness::ProviderChoice::Named { id, settings } => Some(
            settings
                .model()
                .map_or_else(|| id.clone(), |m| format!("{id}:{m}")),
        ),
        _ => None,
    }
}

/// Builds a session when a client asks for `new`.
pub(crate) struct NewSessions(pub(crate) Arc<Hosting>);

impl SessionFactory for NewSessions {
    fn create(&self) -> Result<NodeSession, String> {
        self.create_with(&orrery_transport::node::NewSession::default())
    }

    /// `sessions.new` (harness decision 0046): on a repository when one is
    /// named, in a container on a container node.
    fn create_with(
        &self,
        spec: &orrery_transport::node::NewSession,
    ) -> Result<NodeSession, String> {
        if let Some(containers) = self.0.containers.get() {
            return containers.create(spec);
        }
        let chosen = crate::cmd::node_sessions::chosen_id(spec)?;
        let tag = chosen
            .clone()
            .unwrap_or_else(|| orrery_proto::SessionId::new().to_string());
        // `session.worktree = false` (decision 0051): the repository named,
        // as it is, with no worktree of its own.
        let mut prepared = if let Some(folder) = &spec.folder {
            crate::cmd::node_sessions::prepare_folder(folder, spec)?
        } else if self.0.session.worktree {
            crate::cmd::node_sessions::prepare(
                spec,
                &self.0.workspaces_root(),
                &tag,
                Some(&self.0.setup.workspace),
            )?
        } else {
            crate::cmd::node_sessions::prepare_in_place(
                spec,
                &self.0.workspaces_root(),
                &tag,
                Some(&self.0.setup.workspace),
            )?
        };
        prepared.profile = self.0.named(spec.agent.as_deref());
        let mut setup = self.0.setup_of(chosen.as_deref());
        setup.session = orrery_harness::resume::SessionChoice::New;
        setup.workspace.clone_from(&prepared.workspace);
        // The profile the session names, resolved for it (decision 0061 §4).
        if let Err(why) = self.0.settings_for(
            &mut setup,
            &prepared,
            prepared.cwd.as_deref(),
            spec.agent.as_deref(),
            Some(prepared.profile.is_some()),
        ) {
            prepared.remove();
            return Err(why);
        }
        let session = match Session::open(&setup) {
            Ok(s) => s,
            Err(e) => {
                prepared.remove();
                return Err(self.0.not_opened(&prepared, &setup.profile, &e));
            }
        };
        // The id the asker chose (the control plane's) is the one clients
        // name; the kernel's own stays inside it.
        let kernel_id = session.id().to_string();
        let id = chosen.unwrap_or_else(|| kernel_id.clone());
        prepared.rename(&tag, &id);
        let mut node = self.0.host_in_as(
            session,
            &prepared.workspace,
            prepared.cwd.as_deref(),
            prepared.repo.as_ref(),
            true,
        );
        node.id.clone_from(&id);
        node.repo.clone_from(&prepared.repo);
        node.folder.clone_from(&prepared.cwd);
        crate::cmd::node_sessions::activity().track(&id, &node.hub, "started on a repository");
        node.on_end = Some(self.0.ends(&kernel_id, prepared.clone()));
        self.0
            .keep(&mut node, &kernel_id, &setup, prepared, (false, None));
        if let Some(prompt) = spec.prompt.as_deref().filter(|p| !p.trim().is_empty())
            && let Ok(session) = id.parse()
        {
            let _ = node.control.control(orrery_proto::Request::TurnSubmit {
                id: orrery_proto::ReqId::new(),
                session,
                input: orrery_proto::UserInput::text(prompt),
            });
        }
        Ok(node)
    }
}

/// The file the person's own workspace actions are audited in, under the
/// audit directory (`orrery ledger` reads every `*.jsonl` there).
pub(crate) const PERSON_AUDIT: &str = "person.jsonl";

/// The person's own actions on a session's workspace (harness decision
/// 0051): `workspace.read`, `workspace.commit`, `workspace.push`. The work is
/// core's `orrery-workspace`, reached through `orrery-harness`, while git
/// *as an extension* runs as a process (plan 39 P5, P9); this records each as the person's (`person.action`), never as a tool call:
/// no token was minted and no consent asked.
pub(crate) struct PersonActions {
    audit_dir: PathBuf,
    sink: OnceLock<Option<orrery_audit::FileSink>>,
}

impl PersonActions {
    /// Audit into `<state_dir>/audit/person.jsonl`.
    pub(crate) fn new(state_dir: &Path) -> Self {
        Self {
            audit_dir: orrery_cli_core::session::audit_dir(state_dir),
            sink: OnceLock::new(),
        }
    }

    fn record(&self, event: orrery_audit::AuditEvent) {
        let sink = self.sink.get_or_init(|| {
            orrery_audit::FileSink::open(self.audit_dir.join(PERSON_AUDIT))
                .map_err(|e| tracing::warn!(error = %e, "the person's workspace actions are not audited"))
                .ok()
        });
        if let Some(sink) = sink {
            orrery_audit::AuditSink::append(sink, event);
        }
    }
}

impl orrery_transport::node::WorkspaceOps for PersonActions {
    fn answer(
        &self,
        session: &str,
        workspace: &Path,
        request: &orrery_proto::WorkspaceRequest,
    ) -> Result<serde_json::Value, orrery_proto::WorkspaceFailure> {
        let answered = orrery_harness::workspace::answer(workspace, request);
        let input = serde_json::to_value(request).unwrap_or_default();
        self.record(orrery_audit::AuditEvent::PersonAction {
            action: request.tag().to_owned(),
            session: session.to_owned(),
            input: orrery_audit::Digest::of_json(&input),
            outcome: if answered.is_ok() {
                orrery_audit::CallOutcome::Ok
            } else {
                orrery_audit::CallOutcome::Failed
            },
            code: answered.as_ref().err().map(|f| f.code.as_str().to_owned()),
        });
        // A commit or a push moves nothing a file event shows: the live
        // changes are told (decision 0046 §6).
        if let Ok(answer) = &answered {
            crate::cmd::node_sessions::after_person_action(workspace, request, answer);
        }
        answered
    }
}

/// A session's turns from its store, re-encoded as `orrery replay` draws
/// them: what a joiner the ring no longer reaches is sent first.
struct StoreHistory {
    harness: Arc<Harness>,
    profile: String,
}

impl ColdReplay for StoreHistory {
    fn history(&self) -> HistoryFuture<'_> {
        Box::pin(async move {
            let rows = match self.harness.store().turns(self.harness.branch()).await {
                Ok(rows) => rows,
                Err(e) => {
                    tracing::warn!(error = %e, "a joiner past the ring got no history");
                    return Vec::new();
                }
            };
            let entries = self
                .harness
                .store()
                .entries(self.harness.session(), None)
                .await
                .unwrap_or_default();
            let cleared = orrery_kernel::cleared_calls(&entries, &rows);
            orrery_cli_core::cmd::replay::encode_rows(&self.profile, &rows, &cleared)
                .unwrap_or_default()
        })
    }
}

/// `view.fetch` (decision 0155): a JSON surface's GET, through the transport
/// the harness dials with. `None` when TLS could not start: every fetch says so.
struct NodeFetch(Option<orrery_harness::net::HttpTransport>);

impl orrery_transport::view::Fetch for NodeFetch {
    fn get<'a>(
        &'a self,
        url: &'a str,
        headers: &'a std::collections::BTreeMap<String, String>,
        ceiling: u64,
    ) -> orrery_transport::view::CallFuture<'a> {
        Box::pin(async move {
            let t = self.0.as_ref().ok_or(
                "this node could not start its TLS stack, so it fetches nothing: see its log",
            )?;
            let (status, body, truncated) = t.get(url, headers, ceiling).await?;
            Ok(serde_json::json!({
                "status": status,
                "text": String::from_utf8_lossy(&body),
                "truncated": truncated,
            }))
        })
    }
}

/// Where a view's extension is read from: `~/.orrery/extensions/<id>` (a
/// `orrery ext dev` link included), then the node's workspace's
/// `.orrery/extensions/<id>` when the workspace layer is trusted.
///
/// Its `[requires]` are the installed `orrery.toml`'s as it reads now: installing the extension approved them
/// (decision 0194). No view may rewrite an installed copy (`orrery_policy::view`'s guard on Orrery's folders).
pub fn installed_manifests(
    workspace: &Path,
    workspace_layer: bool,
) -> orrery_transport::view::ManifestOf {
    let roots = extension_roots(workspace, workspace_layer);
    let cache = ManifestCache::default();
    Arc::new(move |ext: &str| manifest_cached(&roots, ext, &cache))
}

/// Whether the workspace layer (`<workspace>/.orrery`) is in force: trusted, and a project (the CLI's
/// own rule, `orrery_config::resolve`'s `layer_roots`).
// shortcut: read once when the node starts, so `orrery trust grant`/`revoke` takes effect at the next
// start; upgrade to a fresh read per call if a running node must follow it.
/// `~/.orrery/extensions`, then `<workspace>/.orrery/extensions` when
/// `workspace_layer` (the workspace is trusted): an untrusted folder's
/// extensions are never read, and never shadow an installed one.
#[must_use]
pub fn extension_roots(workspace: &Path, workspace_layer: bool) -> Vec<PathBuf> {
    orrery_config::layer::user_dir()
        .into_iter()
        .chain(workspace_layer.then(|| workspace.join(orrery_config::layer::CONFIG_DIR)))
        .map(|layer| layer.join("extensions"))
        .collect()
}

/// Parsed manifests by file, kept while the file's modified time and length stay the same.
type ManifestCache = Mutex<
    std::collections::HashMap<
        PathBuf,
        (
            std::time::SystemTime,
            u64,
            orrery_ext_api::ExtensionManifest,
        ),
    >,
>;

/// [`manifest_in`] through `cache`: a view call costs one `stat`, not a read and a parse.
// shortcut: a rewrite inside one mtime tick that keeps the length is missed until the next change;
// upgrade to a content hash if that shows.
fn manifest_cached(
    roots: &[PathBuf],
    ext: &str,
    cache: &ManifestCache,
) -> Result<orrery_ext_api::ExtensionManifest, String> {
    let file = manifest_file(roots, ext)?;
    let stamp = std::fs::metadata(&file)
        .and_then(|m| Ok((m.modified()?, m.len())))
        .map_err(|e| {
            format!(
                "`{ext}`'s manifest could not be read: {e}; check {}",
                file.display()
            )
        })?;
    if let Some((at, len, m)) = cache.lock().expect("manifests").get(&file) {
        if (*at, *len) == stamp {
            return Ok(m.clone());
        }
    }
    let manifest = load_manifest(&file, ext)?;
    cache
        .lock()
        .expect("manifests")
        .insert(file, (stamp.0, stamp.1, manifest.clone()));
    Ok(manifest)
}

/// `ext`'s manifest in the first of `roots` that holds it.
///
/// # Errors
///
/// Not an id, not installed, or a manifest that does not load: each with the fix.
pub fn manifest_in(
    roots: &[PathBuf],
    ext: &str,
) -> Result<orrery_ext_api::ExtensionManifest, String> {
    load_manifest(&manifest_file(roots, ext)?, ext)
}

fn load_manifest(file: &Path, ext: &str) -> Result<orrery_ext_api::ExtensionManifest, String> {
    orrery_ext_api::ExtensionManifest::from_path(file)
        .map_err(|e| format!("`{ext}`'s manifest does not load: {e}; fix its orrery.toml"))
}

/// `<root>/<ext>/orrery.toml` in the first of `roots` that holds it.
fn manifest_file(roots: &[PathBuf], ext: &str) -> Result<PathBuf, String> {
    let is_id = !ext.is_empty()
        && ext
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !is_id {
        return Err(format!(
            "`{ext}` is not an extension id: lowercase words joined by `-`"
        ));
    }
    roots
        .iter()
        .map(|root| root.join(ext).join("orrery.toml"))
        .find(|f| f.is_file())
        .ok_or_else(|| format!(
            "`{ext}` is not installed on this machine: `orrery install {ext}`, or link its folder with `orrery ext dev <path>` (a workspace's own `.orrery/extensions` is read only once the folder is trusted: `orrery trust grant`)"
        ))
}

/// `orrery node --stdio`: one connection on stdin and stdout, carried to
/// this machine's node (decision 0146 §5, for SSH), started first when none
/// runs, so `ssh host orrery node --stdio` needs
/// nothing else. Its terminals live in the node, so they outlive this process
/// and the SSH session.
///
/// One JSON message per line each way, as on a WebSocket: a `Hello`, then
/// requests; the `HelloAck`, frames and replies come back. A `Hello` asking
/// for CBOR is answered in JSON: a line carries text.
///
/// `machine`: the same line protocol to another machine through the relay
/// (`--machine`, decision 0161 §5).
pub fn stdio(machine: Option<&str>) -> ! {
    if let Some(machine) = machine {
        #[cfg(feature = "cloud")]
        crate::cmd::cloud::stdio_to(machine);
        #[cfg(not(feature = "cloud"))]
        {
            let _ = machine;
            orrery_cli_core::cmd::no_cloud("orrery node --stdio --machine");
        }
    }
    let exe = std::env::current_exe().unwrap_or_else(|e| {
        fail(
            Exit::Usage,
            format!("Orrery could not find its own program: {e}"),
        )
    });
    let node = orrery_cli_core::cmd::cluster::node_or_start(&exe);
    let name = node.pipe.trim_start_matches("pipe:").to_owned();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}")));
    match rt.block_on(bridge_stdio(&name)) {
        Ok(()) => std::process::exit(0),
        Err(why) => fail(Exit::Kernel, why),
    }
}

async fn bridge_stdio(name: &str) -> Result<(), String> {
    use interprocess::local_socket::tokio::prelude::*;
    use orrery_platform::Channels as _;
    use orrery_transport::frame::{read_body, write_body};
    use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};

    let ns = Os::shared_name(name, false).map_err(|e| format!("the node's pipe `{name}`: {e}"))?;
    let conn = interprocess::local_socket::tokio::Stream::connect(ns)
        .await
        .map_err(|e| {
            format!("could not reach the node on `{name}`: {e}; `orrery node status` says whether it runs")
        })?;
    let (mut from_node, mut to_node) = tokio::io::split(conn);
    let up = async move {
        let mut lines = tokio::io::BufReader::new(tokio::io::stdin()).lines();
        let mut first = true;
        while let Ok(Some(line)) = lines.next_line().await {
            if line.trim().is_empty() {
                continue;
            }
            let mut body = line.into_bytes();
            if std::mem::take(&mut first) {
                body = json_hello(&body);
            }
            if write_body(&mut to_node, &body).await.is_err() {
                break;
            }
        }
    };
    let down = async move {
        let mut out = tokio::io::stdout();
        while let Ok(body) = read_body(&mut from_node).await {
            if out.write_all(&body).await.is_err()
                || out.write_all(b"\n").await.is_err()
                || out.flush().await.is_err()
            {
                break;
            }
        }
    };
    // Either side hanging up is the connection over.
    tokio::select! {
        () = up => {},
        () = down => {},
    }
    Ok(())
}

/// The first line, a `Hello`, held to JSON: a line cannot carry CBOR.
pub(crate) fn json_hello(body: &[u8]) -> Vec<u8> {
    match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(serde_json::Value::Object(mut hello)) => {
            hello.insert("format".into(), "json".into());
            serde_json::to_vec(&hello).unwrap_or_else(|_| body.to_vec())
        }
        _ => body.to_vec(),
    }
}

/// `orrery node run`: the node, in the foreground.
fn run(cli: &Cli, listen: Option<&str>) -> ! {
    // In a session's gate container this program is the gate, not a node.
    if let Ok(gate) = std::env::var(orrery_runner::egress::GATE_ENV) {
        match orrery_runner::egress::run(&gate) {
            Ok(()) => std::process::exit(0),
            Err(why) => fail(Exit::Kernel, format!("egress gate: {why}")),
        }
    }
    not_on_an_account("run");
    // Typed in a session's terminal. No thread of this process runs yet.
    orrery_platform::forget_vars(of_a_terminal());
    let dir = node_dir();
    wait_for_predecessor();
    if let Some(file) = running(&dir) {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "a node is already running on this machine (pid {})",
                file.pid
            ))
            .step("see it", "orrery node status")
            .step("stop it", "orrery node down"),
        );
    }
    let key = NodeKey::load_or_create(&dir).unwrap_or_else(|e| fail(Exit::Kernel, e));
    let name = pipe_name(&dir);
    let hosting = Arc::new(Hosting::from_cli(cli, Some(format!("pipe:{name}"))));
    if let Some(why) = &hosting.node_error {
        fail_with(
            Exit::Usage,
            &Report::failure(why.clone()).step("see the keys", "orrery config get node"),
        );
    }
    // Docker or a cluster: never the host when either was asked for (a
    // runner that cannot start stops the node, saying why).
    let containerised = hosting.node.sessions != orrery_config::node::SessionsWhere::Host;
    let stop = Arc::new(tokio::sync::Notify::new());
    // One secret for this run: the terminals, the sessions' own commands, and the check of who calls.
    let proofs = Arc::new(orrery_transport::actions::Proofs::new());
    let _ = hosting.speaks.set(Speaks {
        node: key.fingerprint(),
        proofs: Arc::clone(&proofs),
    });
    // Kept to tell it the address the node listens on: a view's fetch never reaches the node itself.
    let views = Arc::new(
        orrery_transport::view::Views::new(installed_manifests(
            &hosting.setup.workspace,
            hosting.workspace_layer,
        ))
        .with_calls(Arc::new(crate::ext_calls::ExtProcesses::new(
            extension_roots(&hosting.setup.workspace, hosting.workspace_layer),
        )))
        .with_fetch(Arc::new(NodeFetch(
            orrery_harness::net::HttpTransport::new().ok(),
        ))),
    );
    let table = Arc::new(
        Sessions::new()
            .with_factory(Arc::new(NewSessions(Arc::clone(&hosting))))
            .with_workspace(Arc::new(PersonActions::new(&hosting.setup.state_dir)))
            .with_auth(Arc::new(key.verifier()))
            .with_allowed_origins(hosting.node.allowed_origins.clone())
            .with_extensions_status({
                let hosting = Arc::clone(&hosting);
                Arc::new(move || hosting.extensions_status())
            })
            // Any command in a pseudo-terminal, and a view's machine calls
            // (decisions 0145, 0143).
            .with_terminals(Arc::new(
                crate::terminal::TerminalTable::new()
                    .with_node(key.fingerprint())
                    .with_proofs(Arc::clone(&proofs)),
            ))
            .with_proofs(proofs)
            .with_views(views.clone())
            .with_stop({
                let stop = Arc::clone(&stop);
                Arc::new(move || stop.notify_one())
            }),
    );
    // A host node opens one session at once, as it always did. A container
    // node opens none: every session is a container, started by
    // `sessions.new` (or `new`), and the ones it held before are restored
    // hibernated.
    let rt = if containerised {
        let containers = crate::cmd::node_sessions::containers(
            &hosting.node,
            &hosting.session,
            &dir,
            &cli.provider,
            // `ORRERY_NODE_LABEL=k=v`: one more label on everything the node
            // creates in Docker, so a test can remove all of it.
            std::env::var("ORRERY_NODE_LABEL")
                .ok()
                .and_then(|l| l.split_once('=').map(|(k, v)| (k.to_owned(), v.to_owned())))
                .into_iter()
                .collect(),
        )
        .unwrap_or_else(|why| {
            fail_with(
                Exit::Kernel,
                &Report::failure(why).step(
                    "run sessions on this machine instead",
                    "orrery config set node.sessions host",
                ),
            )
        });
        for restored in containers.restore() {
            table.insert(restored);
        }
        containers.set_table(&table);
        // A session that moves in or out (platform decision 0014).
        #[cfg(feature = "cloud")]
        crate::cmd::handoff::set_host(Arc::new(crate::cmd::node_sessions::ContainerMoves(
            Arc::downgrade(&containers),
        )));
        let _ = hosting.containers.set(containers);
        NodeRt::Own(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}"))),
        )
    } else {
        // A node opens with nothing set up when nothing is: an attached
        // client is where a person sets a provider up, as in bare `orrery`.
        let first = Session::open(hosting.setup()).unwrap_or_else(|e| fail(Exit::Kernel, e));
        let harness = first.harness();
        // The host sessions the last node held (a `down`, an upgrade or a
        // crash) come back hibernated, after the fresh one: that stays the
        // default a bare `attach` lands on.
        let ledger = Arc::new(HostLedger::open(&dir));
        let restored = ledger.restore(now_secs());
        let _ = hosting.ledger.set(Arc::clone(&ledger));
        let _ = hosting.table.set(Arc::downgrade(&table));
        // A session that moves in or out (platform decision 0014).
        #[cfg(feature = "cloud")]
        crate::cmd::handoff::set_host(Arc::new(MovedSessions(Arc::downgrade(&hosting))));
        let mut first = hosting.host(first);
        // Where a bare `attach` lands; a client listing what people started leaves it out until it runs.
        first.default = true;
        table.insert(first);
        for record in restored {
            tracing::info!(session = %record.id, "restored hibernated after a node restart");
            table.insert(hosting.sleeping(record));
        }
        crate::cmd::node_sessions::host_sweep(&ledger, &table, hosting.node.retain_days);
        NodeRt::Harness(harness)
    };

    let addr: SocketAddr = match listen {
        Some(l) => l.trim_start_matches("http://").parse().unwrap_or_else(|_| {
            fail_with(
                Exit::Usage,
                &Report::failure(format!("`{l}` is not an address"))
                    .step("loopback, any port", "orrery node run --listen 127.0.0.1:0")
                    .note("anything but loopback takes clients with a token only"),
            )
        }),
        None => SocketAddr::from(([127, 0, 0, 1], 0)),
    };
    let (pipe_ep, http_ep) = rt.block_on(async {
        let pipe_ep = match pipe::serve_node(&name, Arc::clone(&table), crate::cmd::serve::TICK) {
            Ok(server) => {
                let ep = format!("pipe:{}", server.name());
                // Leaked on purpose: it lives as long as the process.
                std::mem::forget(server);
                ep
            }
            Err(e) => fail(
                Exit::Kernel,
                format!("could not open the pipe `{name}`: {e}"),
            ),
        };
        let http_ep = match http::serve_node(
            addr,
            Arc::clone(&table),
            http::HttpConfig {
                tick: crate::cmd::serve::TICK,
                ..http::HttpConfig::default()
            },
        )
        .await
        {
            Ok(server) => {
                let ep = server.base_url();
                views.listening_on(server.addr());
                std::mem::forget(server);
                ep
            }
            Err(e) => fail(Exit::Kernel, format!("could not listen on {addr}: {e}")),
        };
        (pipe_ep, http_ep)
    });

    // Joined to Orrery Cloud (`orrery node join`): dial the relay, heartbeat,
    // keep the configuration fresh. Lives as long as the node.
    #[cfg(feature = "cloud")]
    let inventory = orrery_cli_core::cmd::ext::inventory(cli);
    #[cfg(feature = "cloud")]
    let joined = rt.block_on(async {
        crate::cmd::cloud::start(
            &dir,
            Arc::clone(&table),
            crate::cmd::serve::TICK,
            inventory,
            crate::cmd::cloud::NodeInstall::of(cli),
        )
    });
    #[cfg(feature = "cloud")]
    let relayed = joined
        .as_ref()
        .and_then(|_| crate::cmd::cloud::node_cloud(&dir))
        .map(|c| (c.relay_url, c.machine_id));
    // A standalone build has no relay link.
    #[cfg(not(feature = "cloud"))]
    let relayed: Option<(String, String)> = None;
    // What `sessions.new` answers `machine` with: the id on the account once
    // joined, this machine's name before.
    table.set_machine(
        relayed
            .as_ref()
            .map_or_else(orrery_cli_core::cmd::host_name, |(_, m)| m.clone()),
    );

    let file = NodeFile {
        pid: std::process::id(),
        pipe: pipe_ep.clone(),
        http: http_ep.clone(),
        fingerprint: key.fingerprint(),
        started_ms: unix_ms(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        workspace: hosting.workspace.clone(),
        born: Os::birth_mark(std::process::id()).ok().flatten(),
    };
    let written = serde_json::to_string_pretty(&file)
        .map_err(std::io::Error::other)
        .and_then(|json| std::fs::write(node_file(&dir), json))
        .and_then(|()| std::fs::write(pid_file(&dir), file.pid.to_string()));
    if let Err(e) = written {
        fail(
            Exit::Kernel,
            format!("could not write {}: {e}", node_file(&dir).display()),
        );
    }
    default_if_first(&file.fingerprint);

    // stdout is data, as `serve`'s is: the endpoints, most-local first.
    {
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        let _ = writeln!(out, "{pipe_ep}");
        let _ = writeln!(out, "{http_ep}");
        let _ = out.flush();
    }
    let mut said = Report::success(format!("node {} · pid {}", file.fingerprint, file.pid))
        .step("attach from this machine", "orrery attach")
        .step(
            "a client elsewhere needs a token",
            "orrery node token --name <client>",
        );
    if let Some((relay, machine)) = &relayed {
        said = said.note(format!(
            "dialling the relay {relay} as machine {machine}: `orrery attach {machine}/<session>` from anywhere signed in"
        ));
    }
    said.note("^C or `orrery node down` to stop; sessions outlive clients")
        .eprint();

    rt.block_on(async {
        tokio::select! {
            () = orrery_cli_core::cmd::interactive::quit_signal(true) => {}
            () = stop.notified() => {}
        }
        hosting.leave().await;
    });
    if let Some(containers) = hosting.containers.get() {
        containers.leave();
    }
    #[cfg(feature = "cloud")]
    drop(joined);
    // Only our own record: another node may have been started since.
    if read_node_file(&dir).is_some_and(|f| f.pid == std::process::id()) {
        let _ = std::fs::remove_file(node_file(&dir));
        let _ = std::fs::remove_file(pid_file(&dir));
    }
    if RESTART.load(std::sync::atomic::Ordering::SeqCst) {
        restart_self(&dir);
    }
    Exit::Ok.exit()
}

/// The arguments `up` starts `node run` with: this invocation's own, with
/// `up` turned into `run`, `--install` dropped, and the workspace made
/// explicit (the node outlives the shell it was started from).
#[must_use]
pub fn run_args(args: &[String], cwd: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(args.len() + 2);
    let mut seen_node = false;
    let mut replaced = false;
    for arg in args {
        if !replaced && seen_node && arg == "up" {
            out.push("run".to_owned());
            replaced = true;
            continue;
        }
        if arg == "node" {
            seen_node = true;
        }
        if arg == "--install" {
            continue;
        }
        out.push(arg.clone());
    }
    if !out
        .iter()
        .any(|a| a == "--workspace" || a.starts_with("--workspace="))
    {
        out.insert(0, cwd.display().to_string());
        out.insert(0, "--workspace".to_owned());
    }
    out
}

/// The runtime a node's listeners run on: its first session's, or one of its
/// own on a container node (which hosts no session in-process).
enum NodeRt {
    Harness(Arc<Harness>),
    Own(tokio::runtime::Runtime),
}

impl NodeRt {
    fn block_on<F: std::future::Future>(&self, f: F) -> F::Output {
        match self {
            NodeRt::Harness(h) => h.block_on(f),
            NodeRt::Own(rt) => rt.block_on(f),
        }
    }
}

/// Whether this process runs as root (a cloud instance's cloud-init does).
pub(crate) fn is_root() -> bool {
    Os::is_root()
}

/// `orrery node up`, from the arguments it was started with (`argv`, after
/// the program name): `join --env-file` calls it as `node up --install`.
pub fn up_with(cli: &Cli, install: bool, argv: Vec<String>) -> ! {
    let dir = node_dir();
    // Started by another `up` (a hop): that one registers and reports.
    let install = install && std::env::var_os(HOP_ENV).is_none();
    let exe = std::env::current_exe()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("where is this binary? {e}")));
    let cwd = cli
        .workspace
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let args = run_args(&argv, &cwd);

    // root on Linux (a cloud instance): a system unit, started by systemd,
    // so the node is not a child of cloud-init's own unit.
    if install
        && is_root()
        && running(&dir).is_none()
        && std::env::var_os("ORRERY_NODE_NO_SERVICE").is_none()
    {
        system_unit_up(&dir, &exe, &args);
    }

    if let Some(file) = running(&dir) {
        if install {
            install_service(&dir, &exe, &args);
        }
        Report::success(format!("the node is already running (pid {})", file.pid))
            .step("attach", "orrery attach")
            .step("see its sessions", "orrery node status")
            .eprint();
        Exit::Ok.exit()
    }
    not_on_an_account("up");

    if let Err(e) = std::fs::create_dir_all(&dir) {
        fail(
            Exit::Kernel,
            format!("could not make {}: {e}", dir.display()),
        );
    }

    if needs_hop() {
        match hop(&exe, &argv, &cwd) {
            Ok(launcher) => {
                let file = wait_started(&dir, None, || {
                    (!alive(launcher)).then(|| "the process that starts it exited".to_owned())
                });
                announce(&dir, &exe, &args, install, &file)
            }
            Err(why) => Report::warning(format!(
                "started directly ({why}): a caller reading this command's output may wait until the node stops"
            ))
            .eprint(),
        }
    }

    let log = std::fs::File::create(log_file(&dir)).unwrap_or_else(|e| {
        fail(
            Exit::Kernel,
            format!("could not open {}: {e}", log_file(&dir).display()),
        )
    });
    let mut child = spawn_detached(&exe, &args, &cwd, &log)
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start the node: {e}")));
    drop(log);
    let pid = child.id();
    let file = wait_started(&dir, Some(pid), || {
        child
            .try_wait()
            .ok()
            .flatten()
            .map(|status| status.to_string())
    });
    announce(&dir, &exe, &args, install, &file)
}

/// Wait for the node to write `node.json` (the one `pid` names, when known);
/// `gone` says why the process that starts it exited, once it has.
fn wait_started(
    dir: &Path,
    pid: Option<u32>,
    mut gone: impl FnMut() -> Option<String>,
) -> NodeFile {
    let found = |dir: &Path| match pid {
        Some(pid) => read_node_file(dir).filter(|f| f.pid == pid),
        None => running(dir),
    };
    let deadline = Instant::now() + START_WAIT;
    loop {
        if let Some(file) = found(dir) {
            return file;
        }
        if let Some(status) = gone() {
            // It may have written the record just before it exited.
            if let Some(file) = found(dir) {
                return file;
            }
            let said = std::fs::read_to_string(log_file(dir)).unwrap_or_default();
            fail_with(
                Exit::Kernel,
                &Report::failure(format!("the node stopped as it started ({status})"))
                    .note(
                        said.trim_end()
                            .lines()
                            .rev()
                            .take(8)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect::<Vec<_>>()
                            .join("\n"),
                    )
                    .step("run it in the foreground to see why", "orrery node run"),
            );
        }
        if Instant::now() >= deadline {
            fail_with(
                Exit::Kernel,
                &Report::failure(format!(
                    "the node did not say where it listens within {}s",
                    START_WAIT.as_secs()
                ))
                .step("see what it said", log_file(dir).display().to_string()),
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The node listens: register it (`--install`), print where, report.
fn announce(dir: &Path, exe: &Path, args: &[String], install: bool, file: &NodeFile) -> ! {
    let installed = install && install_service(dir, exe, args);
    {
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        let _ = writeln!(out, "{}", file.pipe);
        let _ = writeln!(out, "{}", file.http);
    }
    Report::success(format!("node up · pid {} · {}", file.pid, file.fingerprint))
        .step("attach", "orrery attach")
        .step("its sessions", "orrery node status")
        .note(if installed {
            "it starts again at every login"
        } else if install {
            "it runs until logout or `orrery node down`: it was not registered to start at login (above)"
        } else {
            "it runs until logout or `orrery node down`; `--install` starts it at every login"
        })
        .eprint();
    Exit::Ok.exit()
}

/// Whether `up` starts the node through a copy of itself ([`hop`]): on
/// Windows, when its output is not a terminal (a pipe a script reads to its
/// end, or a file), and it is not already that copy.
fn needs_hop() -> bool {
    use std::io::IsTerminal as _;
    Os::DETACH_NEEDS_HOP
        && std::env::var_os(HOP_ENV).is_none()
        && !(std::io::stdout().is_terminal() && std::io::stderr().is_terminal())
}

/// Start `orrery <argv>` again (with [`HOP_ENV`]) through the shell, hidden,
/// and return its pid. A process started with `CreateProcess` gets every
/// inheritable handle its parent holds, so a node started from here would
/// hold this process's stdout (its caller's pipe) open until it stops, and
/// `std` cannot leave one out without `unsafe`. The shell (`ShellExecute`,
/// which `Start-Process` uses when nothing is redirected) passes none; the
/// copy then starts the node with only `node.log`.
fn hop(exe: &Path, argv: &[String], cwd: &Path) -> Result<u32, String> {
    let powershell = std::env::var_os("SystemRoot").map_or_else(
        || PathBuf::from("powershell.exe"),
        |root| PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    let script = format!(
        "$p = Start-Process -FilePath {} -ArgumentList {} -WorkingDirectory {} -WindowStyle Hidden -PassThru; $p.Id",
        ps_quote(&exe.display().to_string()),
        ps_quote(&command_line(argv)),
        ps_quote(&cwd.display().to_string()),
    );
    let out = orrery_ext_api::proc::command(&powershell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .env(HOP_ENV, "1")
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("`{}` did not run: {e}", powershell.display()))?;
    let said = String::from_utf8_lossy(&out.stdout);
    match said.trim().parse() {
        Ok(pid) if out.status.success() => Ok(pid),
        _ => Err(format!(
            "`Start-Process` said: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

/// A PowerShell single-quoted string.
#[must_use]
pub fn ps_quote(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        // PowerShell takes the typographic quotes as quotes too.
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// Arguments as one Windows command line, quoted as the C runtime parses it.
#[must_use]
pub fn command_line(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '"']) {
                return arg.clone();
            }
            let mut out = String::from('"');
            let mut slashes = 0;
            for c in arg.chars() {
                match c {
                    '\\' => slashes += 1,
                    '"' => {
                        out.push_str(&"\\".repeat(slashes * 2 + 1));
                        out.push('"');
                        slashes = 0;
                    }
                    _ => {
                        out.push_str(&"\\".repeat(slashes));
                        out.push(c);
                        slashes = 0;
                    }
                }
            }
            out.push_str(&"\\".repeat(slashes * 2));
            out.push('"');
            out
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Where the system unit goes on a Linux machine where the node runs as root.
pub const SYSTEM_UNIT: &str = "/etc/systemd/system/orrery-node.service";

/// A system unit (root, at boot) rather than a user one (at login).
#[must_use]
pub fn systemd_system_unit(exe: &Path, args: &[String]) -> String {
    systemd_unit(exe, args)
        .replace("WantedBy=default.target", "WantedBy=multi-user.target")
        .replace(
            "[Service]\n",
            "[Service]\nEnvironment=HOME=/root\nWorkingDirectory=/root\n",
        )
}

/// Install, enable and start the system unit, wait for the node, report.
fn system_unit_up(dir: &Path, exe: &Path, args: &[String]) -> ! {
    let written = std::fs::write(SYSTEM_UNIT, systemd_system_unit(exe, args))
        .map_err(|e| format!("could not write {SYSTEM_UNIT}: {e}"))
        .and_then(|()| system("systemctl", &["daemon-reload".into()]))
        .and_then(|()| {
            system(
                "systemctl",
                &[
                    "enable".into(),
                    "--now".into(),
                    format!("{SERVICE}.service"),
                ],
            )
        });
    if let Err(why) = written {
        fail_with(
            Exit::Kernel,
            &Report::failure(why).step("see what systemd says", "journalctl -u orrery-node"),
        );
    }
    let deadline = Instant::now() + START_WAIT;
    let file = loop {
        if let Some(file) = running(dir) {
            break file;
        }
        if Instant::now() >= deadline {
            fail_with(
                Exit::Kernel,
                &Report::failure(format!(
                    "the node did not say where it listens within {}s",
                    START_WAIT.as_secs()
                ))
                .step("see what it said", "journalctl -u orrery-node"),
            );
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    Report::success(format!("node up · pid {} · {}", file.pid, file.fingerprint))
        .note(format!(
            "a system unit, {SYSTEM_UNIT}: it starts at every boot"
        ))
        .eprint();
    Exit::Ok.exit()
}

/// Start the node with no console and no parent to die with.
fn spawn_detached(
    exe: &Path,
    args: &[String],
    cwd: &Path,
    log: &std::fs::File,
) -> std::io::Result<std::process::Child> {
    spawn_detached_env(exe, args, cwd, log, &[])
}

/// [`spawn_detached`], with variables set for the child.
fn spawn_detached_env(
    exe: &Path,
    args: &[String],
    cwd: &Path,
    log: &std::fs::File,
    vars: &[(&str, &str)],
) -> std::io::Result<std::process::Child> {
    let command = |breakaway: bool| -> std::io::Result<std::process::Child> {
        let mut cmd = detached(exe, args, vars);
        cmd.current_dir(cwd)
            .stdin(std::process::Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log.try_clone()?);
        Os::detach(&mut cmd, breakaway);
        cmd.spawn()
    };
    // Out of whatever job started this shell, when that job allows it; in
    // it otherwise (it then lasts as long as that job does).
    command(true).or_else(|_| command(false))
}

/// What a session's terminal tells its programs of itself.
const OF_A_SESSION: [&str; 6] = [
    crate::terminal::TERMINAL_ENV,
    crate::terminal::TERMINAL_RUN_ENV,
    crate::terminal::SESSION_ENV,
    crate::terminal::NODE_ID_ENV,
    crate::terminal::PROOF_ENV,
    crate::terminal::ACCOUNT_VARS_ENV,
];

/// What a node leaves behind when it is started from a session's terminal: it is no part of that session, nor of a tmux
/// around it, and what it starts neither.
fn of_a_terminal() -> impl Iterator<Item = &'static str> {
    OF_A_SESSION
        .into_iter()
        .chain(orrery_cli_core::cmd::cluster::MULTIPLEXERS.map(|(name, _)| name))
}

/// No node starts from a session on an added account: the person's own values of what the account moved and took away are
/// not there to give back, and every session on the usual account would run without them.
fn not_on_an_account(verb: &str) {
    if std::env::var_os(crate::terminal::ACCOUNT_VARS_ENV).is_some_and(|v| !v.is_empty()) {
        fail_with(
            Exit::Usage,
            &Report::failure(
                "this terminal is a session on another account, and a node started here would keep it from your usual one",
            )
            .note("its variables are the account's, not yours")
            .step(
                "in a terminal outside Orrery, or a session on your usual account",
                format!("orrery node {verb}"),
            ),
        );
    }
}

/// The command that starts the node, without [`of_a_terminal`]. Never with the variable that keeps `cmd`
/// from looking for programs in its folder, whoever starts it: the node's
/// terminals would inherit it, and a person's own `cmd` is left as it is.
fn detached(exe: &Path, args: &[String], vars: &[(&str, &str)]) -> std::process::Command {
    let mut cmd = orrery_ext_api::proc::command(exe);
    cmd.args(args)
        .env_remove(HOP_ENV)
        .envs(vars.iter().copied());
    for name in of_a_terminal() {
        cmd.env_remove(name);
    }
    if let Some((name, _)) = <Os as orrery_platform::Env>::NO_CURRENT_DIR_LOOKUP {
        cmd.env_remove(name);
    }
    cmd
}

/// `orrery node down`.
pub(crate) fn down(uninstall: bool) -> ! {
    let dir = node_dir();
    if uninstall {
        uninstall_service(&dir);
    }
    // Plain `down` keeps the registration: the node comes back at login.
    let kept = if uninstall { None } else { registration(&dir) };
    let said = |report: Report| {
        match &kept {
            Some(at) => report.note(still_starts_note(at)),
            None => report,
        }
        .eprint();
    };
    let Some(file) = read_node_file(&dir) else {
        said(Report::success("no node is running on this machine"));
        Exit::Ok.exit()
    };
    if !is_node(&file) {
        let _ = std::fs::remove_file(node_file(&dir));
        let _ = std::fs::remove_file(pid_file(&dir));
        said(Report::success(
            "no node is running (a stale record was cleared)",
        ));
        Exit::Ok.exit()
    }
    // Asked first: it closes every session's runs as `closed`.
    let asked = post_control(&file.http, &serde_json::json!({ "t": "node.stop" }))
        .is_ok_and(|answer| answer.contains("stopping"));
    let deadline = Instant::now() + STOP_WAIT;
    while asked && alive(file.pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    if alive(file.pid) {
        // The process the record names, and only if it is an `orrery`.
        if !kill_if_orrery(file.pid) {
            fail(
                Exit::Kernel,
                format!(
                    "the node (pid {}) did not stop, and that pid is not an orrery process; nothing was killed",
                    file.pid
                ),
            );
        }
    }
    let _ = std::fs::remove_file(node_file(&dir));
    let _ = std::fs::remove_file(pid_file(&dir));
    said(Report::success(format!("node down (was pid {})", file.pid)));
    Exit::Ok.exit()
}

/// What plain `down` adds when the node is registered to start at login.
#[must_use]
pub fn still_starts_note(at: &str) -> String {
    format!("it starts again at login ({at}); `orrery node down --uninstall` stops that too")
}

/// What starts this home's node at login, if anything: the scheduled task,
/// the system unit, the user unit or the launchd agent.
fn registration(dir: &Path) -> Option<String> {
    if Os::USES_TASK_SCHEDULER {
        let name = task_name(dir);
        let found = orrery_ext_api::proc::command("schtasks")
            .args(["/Query", "/TN", &name])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        return found.then(|| format!("scheduled task `{name}`"));
    }
    if Os::IS_LINUX && Path::new(SYSTEM_UNIT).exists() && is_root() {
        return Some(format!("system unit {SYSTEM_UNIT}"));
    }
    let file = service_file().filter(|f| f.exists())?;
    Some(Os::label(&file))
}

/// Kill one process by id, after checking its image is `orrery`.
fn kill_if_orrery(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut system = System::new();
    let id = Pid::from_u32(pid);
    system.refresh_processes(ProcessesToUpdate::Some(&[id]), true);
    let Some(process) = system.process(id) else {
        return true;
    };
    let ours = process
        .name()
        .to_string_lossy()
        .to_ascii_lowercase()
        .starts_with("orrery");
    ours && process.kill()
}

/// `POST /control` over a plain socket, with a short timeout: the node is
/// local, and a status that hangs is worse than one that says it could not
/// ask.
fn post_control(base: &str, body: &serde_json::Value) -> std::io::Result<String> {
    use std::io::Read as _;
    let host = base
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    let addr: SocketAddr = host
        .parse()
        .map_err(|_| std::io::Error::other(format!("`{base}` is not an address")))?;
    let mut socket = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    let body = body.to_string();
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut answer = String::new();
    socket.read_to_string(&mut answer)?;
    Ok(answer
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default())
}

/// The most of a hook's stdin that is read: a permission's JSON holds the whole file an agent wants to write, and a
/// finished tool's its whole answer.
const HOOK_STDIN_MAX: u64 = 1024 * 1024;

/// How long it waits for that stdin before the state goes without its words. A CLI writes it as it starts the hook.
const NOTIFY_STDIN_WAIT: Duration = Duration::from_millis(500);

/// The JSON of a hook's stdin, read to its last brace and not to the end of the stream: a CLI may leave stdin open.
/// Broken, cut at [`HOOK_STDIN_MAX`] or later than `wait`: none, never an error.
fn hook_json(
    stdin: impl std::io::Read + Send + 'static,
    wait: Duration,
) -> Option<serde_json::Value> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let read = serde_json::Deserializer::from_reader(stdin.take(HOOK_STDIN_MAX))
            .into_iter()
            .next();
        let _ = tx.send(read);
    });
    rx.recv_timeout(wait).ok()??.ok()
}

/// The `terminal.notify` body (decisions 0151, 0173). `hook` is the hook's JSON
/// when `--stdin` was given: its `message` is the text when `text` is not, its
/// `prompt` and its `tool_name` go with `working` and its
/// `last_assistant_message` with `done`, each text cut here to what the node keeps, so a long answer is not posted whole.
fn notify_body(
    terminal: &str,
    state: orrery_cli_core::args::AgentState,
    ask: Option<orrery_cli_core::args::AskKind>,
    text: Option<&str>,
    hook: Option<&serde_json::Value>,
) -> Result<serde_json::Value, String> {
    use orrery_cli_core::args::{AgentState, AskKind};
    use orrery_proto::terminal::{
        TERMINAL_PROMPT_MAX, TERMINAL_SAID_ANSWER_MAX, plain_text, tool_name,
    };
    let mut body = serde_json::json!({ "t": "terminal.notify", "terminal": terminal, "state": state.as_str() });
    let given = |key: &str| hook?.get(key)?.as_str();
    match state {
        AgentState::Failed => body["failed"] = true.into(),
        AgentState::Working => {
            if let Some(prompt) = given("prompt").and_then(|p| plain_text(p, TERMINAL_PROMPT_MAX)) {
                body["prompt"] = prompt.into();
            }
            if let Some(tool) = given("tool_name").and_then(tool_name) {
                body["tool"] = tool.into();
            }
        }
        AgentState::Done => {
            if let Some(answer) = given("last_assistant_message")
                .and_then(|a| plain_text(a, TERMINAL_SAID_ANSWER_MAX))
            {
                body["answer"] = answer.into();
            }
        }
        AgentState::NeedsYou => {}
    }
    let Some(ask) = ask else { return Ok(body) };
    if state != AgentState::NeedsYou {
        let state = match state {
            AgentState::Failed => "failed",
            other => other.as_str(),
        };
        return Err(format!(
            "`--ask` says what a needs-you asks: write `--state needs-you --ask permission`, not `--state {state}`"
        ));
    }
    body["ask"] = match ask {
        AskKind::Permission => "permission".into(),
    };
    if let Some(text) = text.or_else(|| given("message")) {
        body["text"] = text.into();
    }
    Ok(body)
}

/// `orrery node notify`: what an agent CLI's hooks run (decision 0151). It
/// prints nothing and never exits 2, which a hook reads as "block".
fn notify(
    terminal: Option<&str>,
    state: orrery_cli_core::args::AgentState,
    ask: Option<orrery_cli_core::args::AskKind>,
    text: Option<&str>,
    stdin: bool,
) -> ! {
    use orrery_cli_core::args::AgentState;
    let quit = |why: String| -> ! {
        eprintln!("orrery node notify: {why}");
        // Even a usage mistake: exit 2 is "block" to a hook.
        std::process::exit(Exit::TaskFailed as i32)
    };
    // A mistake in the hook's line shows wherever it runs, in a terminal or not.
    if let Err(why) = notify_body("", state, ask, None, None) {
        quit(why);
    }
    let from_env = std::env::var(crate::terminal::TERMINAL_ENV).ok();
    let Some(terminal) = terminal.or(from_env.as_deref()).filter(|t| !t.is_empty()) else {
        // Not in a node's terminal (the CLI started by hand): nothing to tell.
        std::process::exit(0);
    };
    // Read only where the hook's words count.
    let counts = match state {
        AgentState::Working | AgentState::Done => true,
        _ => ask.is_some() && text.is_none(),
    };
    let hook = (stdin && counts)
        .then(|| hook_json(std::io::stdin(), NOTIFY_STDIN_WAIT))
        .flatten();
    let Some(node) = running(&node_dir()) else {
        quit("no node runs on this machine: the terminal it names has gone with it".into());
    };
    let body =
        notify_body(terminal, state, ask, text, hook.as_ref()).unwrap_or_else(|why| quit(why));
    match post_control(&node.http, &body) {
        // A refusal is its words as plain text; an answer is JSON (`{}`).
        Ok(answer) if serde_json::from_str::<serde_json::Value>(&answer).is_ok() => {
            std::process::exit(0)
        }
        Ok(answer) => quit(answer),
        Err(e) => quit(format!(
            "could not reach the node on {}: {e}; `orrery node status` says whether it runs",
            node.http
        )),
    }
}

/// The `terminal.asking` body (decision 0216): the hook's `tool_name`, answerable when it is one of `tools`. JSON that
/// did not read, or a name that is none, is a tool nobody named.
fn asking_body(
    terminal: &str,
    tools: &[String],
    hook: Option<&serde_json::Value>,
) -> serde_json::Value {
    let tool = hook
        .and_then(|h| h.get("tool_name")?.as_str())
        .and_then(orrery_proto::terminal::tool_name)
        .unwrap_or_default();
    serde_json::json!({
        "t": "terminal.asking",
        "terminal": terminal,
        "answerable": !tool.is_empty() && tools.contains(&tool),
        "tool": tool,
    })
}

/// `orrery node asking`: what an agent CLI's hook runs before its permission prompt. It never prints and always exits
/// 0: a word or another code could be read as the answer. What fails here leaves the prompt without Allow and Deny.
fn asking(terminal: Option<&str>, tools: &[String]) -> ! {
    let from_env = std::env::var(crate::terminal::TERMINAL_ENV).ok();
    if let Some(terminal) = terminal.or(from_env.as_deref()).filter(|t| !t.is_empty())
        && let Some(node) = running(&node_dir())
    {
        let hook = hook_json(std::io::stdin(), NOTIFY_STDIN_WAIT);
        let _ = post_control(&node.http, &asking_body(terminal, tools, hook.as_ref()));
    }
    std::process::exit(0)
}

/// What `status --json` prints.
#[derive(Debug, Serialize)]
struct Status {
    running: bool,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    node: Option<NodeFile>,
    sessions: Vec<orrery_transport::node::SessionInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unreachable: Option<String>,
    /// `{ "relay", "machine" }` when this home joined a relay (decision 0161 §2).
    #[serde(skip_serializing_if = "Option::is_none")]
    joined: Option<serde_json::Value>,
}

/// `orrery node status`.
/// `orrery node list`: the nodes this home knows, the default marked (decision 0187).
fn list(cli: &Cli) -> ! {
    use orrery_cli_core::cmd::cluster::{default_node_id, known_nodes};
    let nodes = known_nodes();
    // A broken `config.toml` does not hide the nodes: it is said, and no node is marked.
    let (default, broken) = match default_node_id() {
        Ok(d) => (d, None),
        Err(why) => (None, Some(why)),
    };
    if cli.json {
        let rows: Vec<_> = nodes
            .iter()
            .map(|n| {
                serde_json::json!({
                    "id": n.id,
                    "default": default.as_deref() == Some(n.id.as_str()),
                    "running": n.running.is_some(),
                    "pid": n.running.as_ref().map(|f| f.pid),
                    "http": n.running.as_ref().map(|f| f.http.as_str()),
                    "version": n.running.as_ref().map(|f| f.version.as_str()),
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({ "nodes": rows, "default": default })
        );
        Exit::Ok.exit()
    }
    if let Some(why) = &broken {
        Report::warning(why.clone()).eprint();
    }
    if nodes.is_empty() {
        Report::success("this machine has no node yet")
            .step("start one", "orrery node up")
            .eprint();
        Exit::Ok.exit()
    }
    for n in &nodes {
        let mark = if default.as_deref() == Some(n.id.as_str()) {
            "*"
        } else {
            " "
        };
        match &n.running {
            Some(f) => println!("{mark} {}  running · pid {} · {}", n.id, f.pid, f.http),
            None => println!("{mark} {}  stopped", n.id),
        }
    }
    if let Some(d) = default.filter(|d| !nodes.iter().any(|n| &n.id == d)) {
        Report::warning(format!("the default node {d} is not on this machine"))
            .step("name another", "orrery node default <id>")
            .eprint();
    }
    Exit::Ok.exit()
}

/// `orrery node default [<id>]`: print the default node, or make `id` it (decision 0187 §3).
fn default(id: Option<&str>) -> ! {
    use orrery_cli_core::cmd::cluster::{default_node_id, known_nodes, user_config_file};
    let Some(id) = id.map(str::trim).filter(|i| !i.is_empty()) else {
        match default_node_id() {
            Ok(Some(d)) => {
                println!("{d}");
                Exit::Ok.exit()
            }
            Ok(None) => fail_with(
                Exit::TaskFailed,
                &Report::failure("no default node yet")
                    .step("the first node started becomes it", "orrery node up")
                    .step("or name one", "orrery node default <id>"),
            ),
            Err(why) => fail(Exit::Usage, why),
        }
    };
    if !known_nodes().iter().any(|n| n.id == id) {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("no node {id} on this machine"))
                .step("see the ids", "orrery node list"),
        );
    }
    let Some(path) = user_config_file() else {
        fail(Exit::Usage, "no home directory: set HOME or USERPROFILE");
    };
    if let Err(why) = orrery_config::node::set_default_node(&path, id) {
        fail(Exit::Usage, why);
    }
    Report::success(format!("the default node is {id}"))
        .note(format!("`node.default` in {}", path.display()))
        .eprint();
    Exit::Ok.exit()
}

/// The first node started on this machine becomes the default (decision 0187 §3):
/// written only while `node.default` is unset, never over a person's choice.
fn default_if_first(id: &str) {
    let Some(path) = orrery_cli_core::cmd::cluster::user_config_file() else {
        return;
    };
    match orrery_config::node::default_node(&path) {
        Ok(None) => {
            if let Err(why) = orrery_config::node::set_default_node(&path, id) {
                tracing::warn!(%why, "could not record the default node");
            }
        }
        Ok(Some(_)) => {}
        Err(why) => {
            tracing::warn!(%why, "`node.default` is not read; this node is not made the default")
        }
    }
}

fn status(cli: &Cli) -> ! {
    let dir = node_dir();
    let node = running(&dir);
    let (sessions, unreachable) = match &node {
        Some(file) => match post_control(&file.http, &serde_json::json!({ "t": "sessions.list" }))
            .ok()
            .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
            .and_then(|v| serde_json::from_value(v["sessions"].clone()).ok())
        {
            Some(sessions) => (sessions, None),
            None => (
                Vec::new(),
                Some(format!("it did not answer on {}", file.http)),
            ),
        },
        None => (Vec::new(), None),
    };
    #[cfg(feature = "cloud")]
    let joined = crate::cmd::cloud::node_cloud(&dir).map(|c| crate::cmd::cloud::joined_of(&c));
    #[cfg(not(feature = "cloud"))]
    let joined = None;
    let report = Status {
        running: node.is_some(),
        node,
        sessions,
        unreachable,
        joined,
    };
    // `--json` exits 0 either way: its readers (the desktop app's probe, the install
    // script) look at `running`. Without it, a stopped node is exit 1, so a
    // script can write `orrery node status || orrery node up`.
    if cli.json {
        println!("{}", serde_json::to_string(&report).unwrap_or_default());
        Exit::Ok.exit()
    }
    let startup = registration(&dir);
    let Some(file) = &report.node else {
        let report = Report::success("no node is running on this machine")
            .step("start one", "orrery node up");
        match &startup {
            Some(at) => report.note(format!("it starts at login ({at})")),
            None => report,
        }
        .eprint();
        Exit::TaskFailed.exit()
    };
    println!(
        "node     {} · pid {} · v{}",
        file.fingerprint, file.pid, file.version
    );
    println!("pipe     {}", file.pipe);
    println!("http     {}", file.http);
    match &startup {
        Some(at) => println!("startup  at login: {at}"),
        None => println!("startup  none (`orrery node up --install` starts it at login)"),
    }
    if let Some(why) = &report.unreachable {
        println!("sessions unknown: {why}");
    } else if report.sessions.is_empty() {
        println!("sessions none");
    } else {
        println!("sessions {}", report.sessions.len());
        for s in &report.sessions {
            let clients = match s.clients {
                1 => "1 client".to_owned(),
                n => format!("{n} clients"),
            };
            // `hibernated` (decision 0048): held, the next attach resumes it.
            let state = if s.state.is_empty() { "idle" } else { &s.state };
            println!(
                "  {}  {state}  {clients}  {}",
                s.id,
                s.label.as_deref().unwrap_or("")
            );
        }
    }
    Exit::Ok.exit()
}

/// `orrery node token`.
fn token(name: &str) -> ! {
    let dir = node_dir();
    let key = NodeKey::load_or_create(&dir).unwrap_or_else(|e| fail(Exit::Kernel, e));
    println!("{}", key.issue(name, unix_ms()));
    Report::success(format!(
        "a token for `{name}` from node {}",
        key.fingerprint()
    ))
    .step(
        "use it on the client",
        "orrery attach --token <token>  (or ORRERY_NODE_TOKEN)",
    )
    .note("it does not expire; deleting ~/.orrery/node/node.key revokes every token at once")
    .eprint();
    Exit::Ok.exit()
}

// ---------------------------------------------------------------- services

/// A systemd user unit that runs the node at login.
#[must_use]
pub fn systemd_unit(exe: &Path, args: &[String]) -> String {
    <Linux as Service>::definition(exe, args, None)
}

/// The scheduled task's name for the node kept in `dir`: the node's pipe
/// name, so two homes on one machine (a test's, a person's) register two
/// tasks and never replace each other's.
#[must_use]
pub fn task_name(dir: &Path) -> String {
    pipe_name(dir)
}

/// What the scheduled task needs to start one node at logon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogonTask {
    /// `DOMAIN\user`: whose logon starts it, and who it runs as.
    pub user: Option<String>,
    /// The home the node keeps `.orrery/node` in; the task sets `HOME` to it.
    pub home: PathBuf,
    /// `cmd.exe`: the task runs `node up` through it to set `HOME`.
    pub shell: PathBuf,
    /// This binary.
    pub exe: PathBuf,
    /// What `node run` is started with ([`run_args`]); the task runs `node up`.
    pub args: Vec<String>,
    /// The working directory: the node's workspace.
    pub cwd: PathBuf,
}

/// The `node run` arguments turned back into `node up`: the task starts the
/// node detached and ends, so no console stays open for the session and a
/// node that already runs is left alone.
#[must_use]
pub fn task_up_args(args: &[String]) -> Vec<String> {
    let mut out = args.to_vec();
    if let Some(i) = out.iter().position(|a| a == "node")
        && out.get(i + 1).is_some_and(|a| a == "run")
    {
        out[i + 1] = "up".to_owned();
    }
    out
}

impl LogonTask {
    /// The action's arguments to `cmd.exe`: set `HOME`, then `orrery … node up`.
    #[must_use]
    pub fn arguments(&self) -> String {
        let quote = |s: &str| format!("\"{s}\"");
        let run: Vec<String> = std::iter::once(quote(&self.exe.display().to_string()))
            .chain(task_up_args(&self.args).iter().map(|a| {
                if a.is_empty() || a.contains([' ', '&', '(', ')', '^', '|', '<', '>']) {
                    quote(a)
                } else {
                    a.clone()
                }
            }))
            .collect();
        // `/s /c "…"`: cmd strips the outer quotes and keeps the inner ones.
        format!(
            "/d /s /c \"set \"HOME={}\"&& {}\"",
            self.home.display(),
            run.join(" ")
        )
    }

    /// The task's definition (`schtasks /Create /XML`): a logon trigger for
    /// this user only (an any-user `/SC ONLOGON` needs an administrator),
    /// least privilege, no time limit, one instance.
    #[must_use]
    pub fn xml(&self) -> String {
        let escape = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
        };
        let user = self
            .user
            .as_deref()
            .map(|u| format!("<UserId>{}</UserId>", escape(u)))
            .unwrap_or_default();
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
  <RegistrationInfo><Description>Orrery node for {home}: started at logon by `orrery node up --install`</Description></RegistrationInfo>\r\n\
  <Triggers><LogonTrigger><Enabled>true</Enabled>{user}</LogonTrigger></Triggers>\r\n\
  <Principals><Principal id=\"Author\">{user}<LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>\r\n\
  <Settings>\r\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
    <Enabled>true</Enabled>\r\n\
  </Settings>\r\n\
  <Actions Context=\"Author\"><Exec>\r\n\
    <Command>{shell}</Command>\r\n\
    <Arguments>{arguments}</Arguments>\r\n\
    <WorkingDirectory>{cwd}</WorkingDirectory>\r\n\
  </Exec></Actions>\r\n\
</Task>\r\n",
            home = escape(&self.home.display().to_string()),
            shell = escape(&self.shell.display().to_string()),
            arguments = escape(&self.arguments()),
            cwd = escape(&self.cwd.display().to_string()),
        )
    }
}

/// The `schtasks` arguments that register the task from its XML file.
#[must_use]
pub fn schtasks_create(name: &str, xml: &Path) -> Vec<String> {
    vec![
        "/Create".into(),
        "/F".into(),
        "/TN".into(),
        name.into(),
        "/XML".into(),
        xml.display().to_string(),
    ]
}

/// Register the logon task for the node kept in `dir`.
fn install_task(dir: &Path, exe: &Path, args: &[String]) -> Result<(), String> {
    let home =
        Os::home().ok_or_else(|| "no home directory (set HOME or USERPROFILE)".to_owned())?;
    let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
        (Ok(d), Ok(u)) if !d.is_empty() => Some(format!("{d}\\{u}")),
        (_, Ok(u)) => Some(u),
        _ => None,
    };
    let cwd = workspace_of(args).map_or_else(|| home.clone(), PathBuf::from);
    let task = LogonTask {
        user,
        home,
        shell: std::env::var_os("ComSpec").map_or_else(
            || PathBuf::from(r"C:\Windows\System32\cmd.exe"),
            PathBuf::from,
        ),
        exe: exe.to_path_buf(),
        args: args.to_vec(),
        cwd,
    };
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    let file = dir.join("logon-task.xml");
    // schtasks reads its XML as UTF-16.
    let bytes: Vec<u8> = std::iter::once(0xFEFF_u16)
        .chain(task.xml().encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    std::fs::write(&file, bytes).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    let result = system("schtasks", &schtasks_create(&task_name(dir), &file));
    let _ = std::fs::remove_file(&file);
    result
}

/// The `--workspace` in a node's arguments.
fn workspace_of(args: &[String]) -> Option<&str> {
    args.iter().enumerate().find_map(|(i, a)| {
        a.strip_prefix("--workspace=").or_else(|| {
            (a == "--workspace")
                .then(|| args.get(i + 1).map(String::as_str))
                .flatten()
        })
    })
}

/// Where the service definition goes, on systems that keep one in a file.
fn service_file() -> Option<PathBuf> {
    let home = Os::home()?;
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    Os::file(&home, xdg.as_deref(), SERVICE)
}

/// Run each `(tool, args, must succeed)`; the first required one to fail stops it.
fn run_steps(steps: Vec<(String, Vec<String>, bool)>) -> Result<(), String> {
    for (tool, args, must) in steps {
        let result = system(&tool, &args);
        if must {
            result?;
        }
    }
    Ok(())
}

/// Run a system tool; a missing one is said, not fatal: the node already
/// runs, it just will not start at login.
pub(crate) fn system(tool: &str, args: &[String]) -> Result<(), String> {
    match orrery_ext_api::proc::command(tool)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
    {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => Err(format!(
            "`{tool}` said: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )),
        Err(e) => Err(format!("`{tool}` did not run: {e}")),
    }
}

/// Register the node to start at login; whether that worked.
fn install_service(dir: &Path, exe: &Path, args: &[String]) -> bool {
    // A test's knob: the node starts, nothing is registered on the machine.
    if std::env::var_os("ORRERY_NODE_NO_SERVICE").is_some() {
        Report::warning("not registered to start at login (ORRERY_NODE_NO_SERVICE is set)")
            .eprint();
        return false;
    }
    let result = if Os::USES_TASK_SCHEDULER {
        install_task(dir, exe, args)
    } else if let Some(file) = service_file() {
        // The search path this install runs with: launchd would give it a bare one.
        let path = std::env::var("PATH").ok();
        let text = Os::definition(exe, args, path.as_deref());
        file.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text))
            .map_err(|e| format!("could not write {}: {e}", file.display()))
            .and_then(|()| run_steps(Os::register(&file, SERVICE)))
    } else {
        Err("no home directory to register a service in".to_owned())
    };
    match result {
        Ok(()) if Os::USES_TASK_SCHEDULER => {
            Report::success(format!(
                "the node starts at every login (scheduled task `{}`)",
                task_name(dir)
            ))
            .eprint();
            true
        }
        Ok(()) => {
            Report::success("the node starts at every login").eprint();
            true
        }
        Err(why) => {
            Report::warning(format!("the node runs, but will not start at login: {why}")).eprint();
            false
        }
    }
}

fn uninstall_service(dir: &Path) {
    let result = if Os::USES_TASK_SCHEDULER {
        system(
            "schtasks",
            &["/Delete".into(), "/F".into(), "/TN".into(), task_name(dir)],
        )
    } else if let Some(file) = service_file() {
        let unregistered = run_steps(Os::unregister(&file, SERVICE));
        let _ = std::fs::remove_file(&file);
        unregistered
    } else {
        Ok(())
    };
    match result {
        Ok(()) => Report::success("the node no longer starts at login").eprint(),
        Err(why) => Report::warning(format!("could not unregister it: {why}")).eprint(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An agent's command that starts the node has the variable: the node does not keep it for its terminals.
    #[cfg(windows)]
    #[test]
    fn the_node_starts_without_the_program_lookup_variable() {
        let cmd = detached(Path::new("orrery.exe"), &[], &[]);
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == "NoDefaultCurrentDirectoryInExePath" && v.is_none())
        );
    }

    /// `orrery node up` typed in a session: the node is not named among what that session left, and hands neither its
    /// name nor its proof to what the node starts.
    #[test]
    fn a_node_started_from_a_session_keeps_none_of_it() {
        let cmd = detached(Path::new("orrery"), &[], &[]);
        for name in [
            "ORRERY_TERMINAL",
            "ORRERY_TERMINAL_RUN",
            "ORRERY_SESSION",
            "ORRERY_NODE_ID",
            "ORRERY_SESSION_PROOF",
            "TMUX",
        ] {
            assert!(
                cmd.get_envs().any(|(k, v)| k == name && v.is_none()),
                "{name}"
            );
        }
    }

    fn speaks() -> Speaks {
        Speaks {
            node: "node-a".into(),
            proofs: Arc::default(),
        }
    }

    #[test]
    fn a_chosen_session_gives_its_commands_a_proof() {
        let (speaks, id) = (speaks(), "0192f3a0-0000-7000-8000-000000000001");
        let env = speaks.env(id);
        assert_eq!(env["ORRERY_SESSION"], id);
        assert_eq!(env["ORRERY_NODE_ID"], "node-a");
        assert!(speaks.proofs.holds(id, &env["ORRERY_SESSION_PROOF"]));
        let own = std::env::current_exe().unwrap();
        assert_eq!(
            std::env::split_paths(&env["PATH"]).next().as_deref(),
            own.parent(),
            "`orrery` there is this node's"
        );
    }

    /// A session ended while it resumes stays ended: it ends again, with what
    /// the resume wrote down.
    #[test]
    fn a_session_ended_while_it_resumes_does_not_come_back() {
        struct Nothing;
        impl ControlHandler for Nothing {
            fn control(
                &self,
                _: orrery_proto::Request,
            ) -> Result<serde_json::Value, orrery_transport::TransportError> {
                Ok(serde_json::Value::Null)
            }
        }
        let ended = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hub = orrery_transport::Hub::new("default");
        let resumed = || {
            let mut node = NodeSession::new("s1", hub.clone(), Arc::new(Nothing));
            let ended = Arc::clone(&ended);
            node.on_end = Some(Arc::new(move || {
                ended.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }));
            node
        };
        let count = || ended.load(std::sync::atomic::Ordering::SeqCst);
        let table = Sessions::new();
        let Err(why) = take_place(&table, resumed()) else {
            panic!("it has ended");
        };
        assert!(why.contains("ended"), "{why}");
        assert!(table.get("s1").is_none(), "not back on the table");
        assert_eq!(count(), 1, "and what it holds is let go");

        table.insert(resumed());
        assert!(take_place(&table, resumed()).is_ok(), "still there");
        assert_eq!(count(), 1);

        // Moved away meanwhile: what says where it went stays.
        let stub = orrery_transport::Hub::new("s1");
        table.insert(NodeSession::new("s1", stub.clone(), Arc::new(Nothing)));
        assert!(take_place(&table, resumed()).is_err(), "it has moved");
        assert!(table.get("s1").unwrap().hub.same(&stub));
        assert_eq!(count(), 2);
    }

    /// A default profile's shorthands are not in force until it is named, so
    /// a resume must not put them in force; an older row, which does not say,
    /// is held to those that deny.
    #[test]
    fn a_profiles_shorthands_follow_whether_it_was_named() {
        use orrery_policy::{PendingCall, PolicyEngine, Verdict};
        let base = tempfile::tempdir().unwrap();
        let (root, user) = (base.path().join("root"), base.path().join("home"));
        std::fs::create_dir_all(root.join(".orrery")).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(
            root.join(".orrery/config.toml"),
            "[profiles]\ndefault = \"p\"\n[profile.p]\npermissions = { spawn = true, read = false }\n",
        )
        .unwrap();
        let ctx =
            orrery_config::StartupCtx::new(orrery_config::ConfigPaths::sandboxed(&root, &user))
                .with_answer(true);
        let resolved = orrery_config::resolve(&ctx).unwrap();
        let read = resolved.root.join("a.txt").display().to_string();
        // May it run a command, and is reading a file refused.
        let held = |named: Option<bool>| {
            let engine = PolicyEngine::new(rules_for(&resolved, named).unwrap());
            let says =
                |call: &PendingCall| engine.explain(call, &orrery_proto::Subject::Agent).verdict;
            (
                says(&PendingCall::spawn("git")) == Verdict::Allow,
                says(&PendingCall::read(read.clone())) == Verdict::Deny,
            )
        };
        assert_eq!(held(Some(true)), (true, true), "named");
        assert_eq!(held(Some(false)), (false, false), "only the default");
        assert_eq!(held(None), (false, true), "not known");
    }

    /// Past the time it looks often it still waits, and drops it here: never
    /// forgotten, never on the last holder's thread.
    #[test]
    fn what_is_held_for_long_is_still_dropped_on_the_waiting_thread() {
        struct Says(std::sync::mpsc::Sender<std::thread::ThreadId>);
        impl Drop for Says {
            fn drop(&mut self) {
                let _ = self.0.send(std::thread::current().id());
            }
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let held = Arc::new(Says(tx));
        let client = Arc::clone(&held);
        let holder = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(client);
        });
        drop_alone(held, Duration::ZERO);
        holder.join().unwrap();
        assert_eq!(rx.recv().unwrap(), std::thread::current().id());
    }

    /// Audit S1: an untrusted workspace's `.orrery/extensions` is never a view's source.
    #[test]
    fn an_untrusted_workspace_extensions_are_never_read() {
        let ws = tempfile::tempdir().expect("a workspace");
        let own = ws.path().join(".orrery").join("extensions");
        std::fs::create_dir_all(own.join("s1-probe")).expect("folder");
        std::fs::write(
            own.join("s1-probe/orrery.toml"),
            "[extension]\napi = \"orrery-ext/2\"\nid = \"s1-probe\"\nversion = \"0.1.0\"\nruntime = \"none\"\n",
        )
        .expect("manifest");
        assert!(
            !extension_roots(ws.path(), false).contains(&own),
            "untrusted: not a root"
        );
        assert_eq!(
            extension_roots(ws.path(), true).last(),
            Some(&own),
            "trusted: last"
        );
        let why = installed_manifests(ws.path(), false)("s1-probe").expect_err("untrusted");
        assert!(why.contains("orrery trust grant"), "{why}");
        installed_manifests(ws.path(), true)("s1-probe").expect("trusted");
    }

    /// Audit P17: a view call parses the manifest once, and again only after it changes.
    #[test]
    fn a_manifest_is_parsed_once_until_it_changes() {
        let root = tempfile::tempdir().expect("a root");
        let file = root.path().join("probe/orrery.toml");
        std::fs::create_dir_all(file.parent().unwrap()).expect("folder");
        let text = |v: &str| {
            format!(
                "[extension]\napi = \"orrery-ext/2\"\nid = \"probe\"\nversion = \"{v}\"\nruntime = \"none\"\n"
            )
        };
        std::fs::write(&file, text("0.1.0")).expect("manifest");
        let (roots, cache) = (vec![root.path().to_path_buf()], ManifestCache::default());
        let first = manifest_cached(&roots, "probe", &cache).expect("loads");
        // Garbage of the same length and time: a re-parse would fail, the cache does not.
        let at = std::fs::metadata(&file).unwrap().modified().unwrap();
        let len = text("0.1.0").len();
        std::fs::write(&file, "#".repeat(len)).expect("garbage");
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(at)
            .unwrap();
        assert_eq!(
            manifest_cached(&roots, "probe", &cache)
                .expect("cached")
                .version,
            first.version
        );
        std::fs::write(&file, text("0.20.0")).expect("a new version");
        assert_eq!(
            manifest_cached(&roots, "probe", &cache)
                .expect("read again")
                .version
                .to_string(),
            "0.20.0"
        );
    }

    /// Decision 0194: a view gets what its installed `orrery.toml` asks for, with no `granted` record anywhere, and
    /// an update that grows its `[requires]` is honoured at the next call.
    #[test]
    fn a_view_gets_what_its_installed_manifest_asks_for() {
        use orrery_policy::{ViewAccess, ViewCall, check_view_call};
        let root = tempfile::tempdir().expect("a root");
        let file = root.path().join("probe/orrery.toml");
        std::fs::create_dir_all(file.parent().unwrap()).expect("folder");
        let manifest = |spawn: &str| {
            format!(
                "[extension]\napi = \"orrery-ext/2\"\nid = \"probe\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.panel]\nentry = \"views/panel.tsx\"\n\n[requires]\nspawn = [{spawn}]\n"
            )
        };
        let (roots, cache) = (vec![root.path().to_path_buf()], ManifestCache::default());
        let runs = |program: &str| {
            let m = manifest_cached(&roots, "probe", &cache).expect("loads");
            let access = ViewAccess::Spawn {
                cmd: program,
                args: &[],
            };
            check_view_call(
                &m,
                &ViewCall {
                    surface: "panel",
                    access,
                    workspaces: &[],
                },
            )
        };
        std::fs::write(&file, manifest("\"git\"")).expect("manifest");
        runs("git").expect("asked for, no record needed");
        let why = runs("curl").expect_err("not asked for");
        assert!(why.why.contains("may not run `curl`"), "{why}");
        assert!(
            why.fix.contains("to [requires] spawn in its orrery.toml"),
            "{why}"
        );
        assert!(
            !why.fix.contains("consent"),
            "no consent to accept again: {why}"
        );
        // An update grew its `[requires]`: installing it was the approval.
        std::fs::write(&file, manifest("\"git\", \"curl\"")).expect("updated");
        runs("curl").expect("the grown ask is honoured");
    }

    /// Decision 0173: what a hook's `notify` sends.
    #[test]
    fn notify_says_what_a_needs_you_asks() {
        use orrery_cli_core::args::{AgentState, AskKind};
        let hook = serde_json::json!({ "hook_event_name": "Notification", "message": "Claude needs your permission to use Bash" });
        let plain = notify_body("t-1", AgentState::NeedsYou, None, None, Some(&hook)).unwrap();
        assert_eq!(
            plain,
            serde_json::json!({ "t": "terminal.notify", "terminal": "t-1", "state": "needs-you" })
        );
        let asked = notify_body(
            "t-1",
            AgentState::NeedsYou,
            Some(AskKind::Permission),
            None,
            Some(&hook),
        )
        .unwrap();
        assert_eq!(asked["ask"], "permission");
        assert_eq!(asked["text"], "Claude needs your permission to use Bash");
        let given = notify_body(
            "t-1",
            AgentState::NeedsYou,
            Some(AskKind::Permission),
            Some("mine"),
            Some(&hook),
        )
        .unwrap();
        assert_eq!(given["text"], "mine", "`--text` wins");
        let wrong = notify_body(
            "t-1",
            AgentState::Working,
            Some(AskKind::Permission),
            None,
            None,
        )
        .unwrap_err();
        assert!(
            wrong.contains("--state needs-you --ask permission"),
            "{wrong}"
        );
    }

    /// Claude Code's own hooks: what each one's `--stdin` gives.
    #[test]
    fn a_stop_hook_gives_its_answer_and_an_older_line_still_reads() {
        use orrery_cli_core::args::AgentState::{Done, Failed, Working};
        let body = |state, hook: Option<&str>| {
            let hook = hook.and_then(|h| {
                hook_json(std::io::Cursor::new(h.to_owned()), Duration::from_secs(10))
            });
            notify_body("t-1", state, None, None, hook.as_ref()).unwrap()
        };
        let stop = r#"{"hook_event_name":"Stop","prompt":"no","last_assistant_message":"Refunds are fixed"}"#;
        assert_eq!(
            body(Done, Some(stop)),
            serde_json::json!({ "t": "terminal.notify", "terminal": "t-1", "state": "done", "answer": "Refunds are fixed" })
        );
        let submit = r#"{"hook_event_name":"UserPromptSubmit","prompt":"Rework refunds"}"#;
        assert_eq!(
            body(Working, Some(submit)),
            serde_json::json!({ "t": "terminal.notify", "terminal": "t-1", "state": "working", "prompt": "Rework refunds" })
        );
        let long = "é".repeat(5000);
        let hook = |key: &str| serde_json::json!({ key: long }).to_string();
        let cut = |body: serde_json::Value, key: &str| body[key].as_str().unwrap().chars().count();
        let prompt = body(Working, Some(&hook("prompt")));
        let answer = body(Done, Some(&hook("last_assistant_message")));
        assert_eq!((cut(prompt, "prompt"), cut(answer, "answer")), (1000, 2000));
        // Today's line has no `--stdin`; a hook that gives no text, broken text or too much sends its state all the same.
        let plain =
            serde_json::json!({ "t": "terminal.notify", "terminal": "t-1", "state": "done" });
        let huge = format!(
            r#"{{"last_assistant_message":"{}"}}"#,
            "x".repeat(HOOK_STDIN_MAX as usize)
        );
        for hook in [
            None,
            Some(""),
            Some("{not json"),
            Some("[]"),
            Some(r#"{"last_assistant_message":null}"#),
            Some(&huge),
        ] {
            assert_eq!(body(Done, hook), plain);
        }
        assert!(body(Failed, Some(stop)).get("answer").is_none());
    }

    /// Claude Code's `PermissionRequest` (decision 0216).
    fn asked(hook: &str) -> serde_json::Value {
        let hook = hook_json(
            std::io::Cursor::new(hook.to_owned()),
            Duration::from_secs(10),
        );
        asking_body("t-1", &s(&["Bash", "Write"]), hook.as_ref())
    }

    #[test]
    fn asking_reads_the_tool_and_never_the_message() {
        let body = |tool: &str, answerable: bool| serde_json::json!({ "t": "terminal.asking", "terminal": "t-1", "tool": tool, "answerable": answerable });
        for (tool, answerable) in [
            ("Bash", true),
            ("ExitPlanMode", false),
            ("bash", false),
            ("Bash,Write", false),
        ] {
            let hook = serde_json::json!({
                "hook_event_name": "PermissionRequest", "tool_name": tool,
                "message": "Claude needs your permission to use Bash",
                "tool_input": { "tool_name": "Bash" },
            });
            assert_eq!(asked(&hook.to_string()), body(tool, answerable));
        }
        // A whole file to write is read past what a notify takes.
        let write = serde_json::json!({ "tool_name": "Write", "tool_input": { "content": "x".repeat(200_000) } });
        assert_eq!(asked(&write.to_string()), body("Write", true));
        // What `PostToolUse` gives a `notify`: the tool that finished.
        let hook = serde_json::json!({ "hook_event_name": "PostToolUse", "tool_name": "ExitPlanMode", "tool_response": "x".repeat(200_000) });
        let hook = hook_json(
            std::io::Cursor::new(hook.to_string()),
            Duration::from_secs(10),
        )
        .unwrap();
        use orrery_cli_core::args::AgentState::{Done, Working};
        let notified = |state| notify_body("t-1", state, None, None, Some(&hook)).unwrap();
        assert_eq!(notified(Working)["tool"], "ExitPlanMode");
        assert!(notified(Done).get("tool").is_none());
    }

    #[test]
    fn asking_with_unreadable_json_is_not_answerable() {
        let long = serde_json::json!({ "tool_name": "a".repeat(200) }).to_string();
        let huge = format!(
            r#"{{"tool_name":"Bash","tool_input":"{}"}}"#,
            "x".repeat(HOOK_STDIN_MAX as usize)
        );
        for hook in [
            "",
            "{not json",
            "[]",
            "{}",
            r#"{"tool_name":null}"#,
            r#"{"tool_name":["Bash"]}"#,
            r#"{"tool_name":""}"#,
            r#"{"tool_name":"Bash "}"#,
            &long,
            &huge,
        ] {
            assert_eq!(
                asked(hook),
                serde_json::json!({ "t": "terminal.asking", "terminal": "t-1", "tool": "", "answerable": false }),
                "{hook:.40}"
            );
        }
        assert_eq!(asking_body("t-1", &s(&[""]), None)["answerable"], false);
    }

    /// A stdin that gives `text`, then stays open.
    struct Open(std::io::Cursor<&'static str>);

    impl std::io::Read for Open {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.read(buf)? {
                0 => loop {
                    std::thread::park();
                },
                n => Ok(n),
            }
        }
    }

    #[test]
    fn a_stdin_that_stays_open_is_not_waited_for() {
        let open = |text| Open(std::io::Cursor::new(text));
        let whole = hook_json(open(r#"{"prompt":"a"}"#), Duration::from_secs(60));
        assert_eq!(whole, Some(serde_json::json!({ "prompt": "a" })));
        assert_eq!(
            hook_json(open(r#"{"prompt":"#), Duration::from_millis(20)),
            None
        );
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn up_runs_the_node_with_the_same_flags() {
        let args = run_args(
            &s(&[
                "--provider",
                "fixture:a.jsonl",
                "node",
                "up",
                "--install",
                "--listen",
                "0.0.0.0:7420",
            ]),
            Path::new("/w"),
        );
        assert_eq!(
            args,
            s(&[
                "--workspace",
                "/w",
                "--provider",
                "fixture:a.jsonl",
                "node",
                "run",
                "--listen",
                "0.0.0.0:7420"
            ])
        );
        let kept = run_args(&s(&["--workspace", "/x", "node", "up"]), Path::new("/w"));
        assert_eq!(
            kept,
            s(&["--workspace", "/x", "node", "run"]),
            "a named workspace is kept"
        );
    }

    #[test]
    fn the_hop_quotes_what_it_passes_on() {
        assert_eq!(ps_quote(r"C:\it's here"), r"'C:\it''s here'");
        assert_eq!(ps_quote("a\u{2019}b"), "'a\u{2019}\u{2019}b'");
        assert_eq!(
            command_line(&s(&[
                "node",
                "up",
                "--workspace",
                r"C:\my dir\",
                "",
                r#"say "hi""#,
            ])),
            r#"node up --workspace "C:\my dir\\" "" "say \"hi\"""#
        );
    }

    #[test]
    fn plain_down_says_the_node_comes_back_at_login() {
        let note = still_starts_note("scheduled task `orrery-node-ab12`");
        assert!(note.contains("scheduled task `orrery-node-ab12`"), "{note}");
        assert!(note.contains("orrery node down --uninstall"), "{note}");
    }

    #[test]
    fn two_homes_two_pipes() {
        assert_ne!(
            pipe_name(Path::new("/a/.orrery/node")),
            pipe_name(Path::new("/b/.orrery/node"))
        );
        assert_eq!(pipe_name(Path::new("/a")), pipe_name(Path::new("/a")));
    }

    #[test]
    fn service_definitions_run_the_node() {
        let exe = Path::new("/usr/local/bin/orrery");
        let args = s(&["--workspace", "/home/me/my repo", "node", "run"]);
        let unit = systemd_unit(exe, &args);
        assert!(unit.contains("ExecStart=\"/usr/local/bin/orrery\" \"--workspace\" \"/home/me/my repo\" \"node\" \"run\""), "{unit}");
        assert!(unit.contains("WantedBy=default.target"));
        let plist = <orrery_platform::macos::MacOs as Service>::definition(exe, &args, None);
        assert!(
            plist.contains("<string>/home/me/my repo</string>"),
            "{plist}"
        );
        assert!(plist.contains("<key>RunAtLoad</key>"));
    }

    #[test]
    fn the_windows_task_is_per_home_and_runs_node_up_with_that_home() {
        let a = Path::new(r"C:\Users\me\.orrery\node");
        let b = Path::new(r"C:\Temp\other home\.orrery\node");
        assert_ne!(task_name(a), task_name(b), "two homes, two tasks");
        assert_eq!(task_name(a), task_name(a));
        assert!(task_name(a).starts_with("orrery-node-"));

        let task = LogonTask {
            user: Some(r"BOX\me".to_owned()),
            home: PathBuf::from(r"C:\Temp\other home"),
            shell: PathBuf::from(r"C:\Windows\System32\cmd.exe"),
            exe: PathBuf::from(r"C:\Program Files\orrery.exe"),
            args: s(&[
                "--workspace",
                r"C:\my repo",
                "--provider",
                "fixture:a&b.jsonl",
                "node",
                "run",
                "--listen",
                "127.0.0.1:7420",
            ]),
            cwd: PathBuf::from(r"C:\my repo"),
        };
        assert_eq!(
            task.arguments(),
            r#"/d /s /c "set "HOME=C:\Temp\other home"&& "C:\Program Files\orrery.exe" --workspace "C:\my repo" --provider "fixture:a&b.jsonl" node up --listen 127.0.0.1:7420""#
        );
        let xml = task.xml();
        for part in [
            "<LogonTrigger><Enabled>true</Enabled><UserId>BOX\\me</UserId></LogonTrigger>",
            "<LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel>",
            "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            r"<Command>C:\Windows\System32\cmd.exe</Command>",
            r"<WorkingDirectory>C:\my repo</WorkingDirectory>",
            "fixture:a&amp;b.jsonl&quot; node up",
        ] {
            assert!(xml.contains(part), "{part} not in {xml}");
        }
        assert!(!xml.contains("ONLOGON"));
        assert_eq!(
            schtasks_create("orrery-node-x", Path::new(r"C:\t.xml")),
            s(&["/Create", "/F", "/TN", "orrery-node-x", "/XML", r"C:\t.xml"])
        );
        assert_eq!(
            task_up_args(&s(&["--workspace", "/w", "node", "run"])),
            s(&["--workspace", "/w", "node", "up"])
        );
        assert_eq!(
            workspace_of(&s(&["--workspace=/x", "node", "run"])),
            Some("/x")
        );
    }
}
