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
//! orrery node run              the node in the foreground: what `up` starts
//! ```
//!
//! # Where it keeps things
//!
//! `~/.orrery/node/`: `node.key` and `node.pub` (its Ed25519 key pair),
//! `node.json` (pid, endpoints, fingerprint: what `status` and `attach` read),
//! `node.pid`, and `node.log` (what a detached node said).
//!
//! # Starting at login
//!
//! `up --install` registers it with the system: a per-user scheduled task on
//! Windows (`schtasks /SC ONLOGON`), a systemd user unit on Linux, a launchd
//! agent on macOS. Without `--install`, `up` starts a detached process and
//! nothing else: it lasts until logout or `down`.
//!
//! Implementation plan: `docs/plans/01-node.md` (platform).

use std::collections::BTreeSet;
use std::io::Write as _;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orrery_harness::Harness;
use orrery_transport::auth::NodeKey;
use orrery_transport::listener::ControlHandler;
use orrery_transport::listener::{http, pipe};
use orrery_transport::node::{ColdReplay, HistoryFuture, NodeSession, SessionFactory, Sessions};
use serde::{Deserialize, Serialize};

use crate::args::{Cli, NodeCommand};
use crate::control::KernelControl;
use crate::exit::{Exit, fail, fail_with};
use crate::session::{Session, Setup};
use crate::style::Report;

/// How long `up` waits for the node it started to say where it listens.
const START_WAIT: Duration = Duration::from_secs(30);

/// How long `down` waits for the node to stop by itself.
const STOP_WAIT: Duration = Duration::from_secs(10);

/// The scheduled task's, unit's and agent's name.
pub const SERVICE: &str = "orrery-node";

/// `orrery node …`.
pub fn dispatch(cli: &Cli, command: &NodeCommand) -> ! {
    match command {
        NodeCommand::Up { install, listen } => up(cli, *install, listen.as_deref()),
        NodeCommand::Down { uninstall } => down(*uninstall),
        NodeCommand::Status => status(cli),
        NodeCommand::Token { name } => token(name),
        NodeCommand::Run { listen } => run(cli, listen.as_deref()),
        NodeCommand::Join {
            relay,
            cloud,
            name,
            env_file,
        } => crate::cmd::cloud::join(
            cli,
            relay.as_deref(),
            cloud.as_deref(),
            name.as_deref(),
            env_file.as_deref(),
        ),
    }
}

/// `~/.orrery/node`.
#[must_use]
pub fn node_dir() -> PathBuf {
    orrery_config::layer::user_dir()
        .map(|d| d.join("node"))
        .unwrap_or_else(|| {
            fail(
                Exit::Usage,
                "no home directory: a node keeps its key under ~/.orrery/node (set HOME or USERPROFILE)",
            )
        })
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

/// What a running node writes about itself, for `status`, `attach` and `down`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeFile {
    /// Its process id.
    pub pid: u32,
    /// `pipe:<name>`.
    pub pipe: String,
    /// `http://<addr>`.
    pub http: String,
    /// Its key's fingerprint: what its tokens name.
    pub fingerprint: String,
    /// When it started, Unix milliseconds.
    pub started_ms: u64,
    /// The `orrery` version it runs.
    pub version: String,
    /// The workspace its first session opened in.
    pub workspace: String,
}

fn node_file(dir: &Path) -> PathBuf {
    dir.join("node.json")
}

fn pid_file(dir: &Path) -> PathBuf {
    dir.join("node.pid")
}

fn log_file(dir: &Path) -> PathBuf {
    dir.join("node.log")
}

/// What `node.json` says, whether or not that process still runs.
#[must_use]
pub fn read_node_file(dir: &Path) -> Option<NodeFile> {
    let text = std::fs::read_to_string(node_file(dir)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The node running on this machine, if one is.
#[must_use]
pub fn running(dir: &Path) -> Option<NodeFile> {
    read_node_file(dir).filter(|f| alive(f.pid))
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
    config: crate::flows::ConfigSource,
    trusted: bool,
    refused: Vec<orrery_ext_api::ClientGrant>,
    known: BTreeSet<String>,
    workspace: String,
    /// Every session built, kept for the life of the process: a session
    /// owns a runtime, and dropping one on a runtime thread is a panic.
    kept: Mutex<Vec<(Session, Arc<KernelControl>)>>,
}

impl Hosting {
    /// Read what the flags and the layers say, once.
    pub(crate) fn from_cli(cli: &Cli, endpoint: Option<String>) -> Self {
        let mut setup = crate::cmd::setup(cli);
        setup.endpoint = endpoint;
        Self::from_setup(cli, setup)
    }

    /// The same, from a setup already read.
    pub(crate) fn from_setup(cli: &Cli, setup: Setup) -> Self {
        let resolved = crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref());
        Self {
            workspace: setup.workspace.display().to_string(),
            setup,
            config: crate::cmd::interactive::config_source(cli),
            trusted: resolved.trust.is_trusted(),
            refused: crate::ui::managed_refused_grants(&resolved),
            known: crate::ui::known_elements(&resolved),
            kept: Mutex::new(Vec::new()),
        }
    }

    /// The setup a session is built from.
    pub(crate) fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Put a built session on the node: its control surface, its declared
    /// screen, its consent gate and its history.
    pub(crate) fn host(&self, session: Session) -> NodeSession {
        let control = KernelControl::with_flows(&session, self.config.clone());
        // Flows and a declared screen, so a client that attaches gets the
        // same commands and the same screen a local one does (decision 0002).
        // No onboarding: nobody is attached yet to be asked anything.
        if let Some(flows) = control.flows() {
            flows.declare(env!("CARGO_PKG_VERSION"), self.trusted);
        }
        let gate = crate::ui::HttpGate {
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
        node.label = Some(self.workspace.clone());
        self.kept
            .lock()
            .expect("kept sessions")
            .push((session, control));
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
            .map(|(_, c)| Arc::clone(c))
            .collect();
        for control in &controls {
            control.close_all();
        }
        for control in &controls {
            control.settle(crate::cmd::interactive::SETTLE).await;
        }
    }
}

/// Builds a session when a client asks for `new`.
pub(crate) struct NewSessions(pub(crate) Arc<Hosting>);

impl SessionFactory for NewSessions {
    fn create(&self) -> Result<NodeSession, String> {
        let mut setup = self.0.setup.clone();
        setup.session = orrery_harness::resume::SessionChoice::New;
        let session = Session::open(&setup).map_err(|e| e.to_string())?;
        Ok(self.0.host(session))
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
            crate::cmd::replay::encode_rows(&self.profile, &rows).unwrap_or_default()
        })
    }
}

/// `orrery node run`: the node, in the foreground.
fn run(cli: &Cli, listen: Option<&str>) -> ! {
    let dir = node_dir();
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
    // A node opens with nothing set up when nothing is: an attached client is
    // where a person sets a provider up, as in bare `orrery`.
    let first = Session::open(hosting.setup()).unwrap_or_else(|e| fail(Exit::Kernel, e));
    let harness = first.harness();
    let first = hosting.host(first);

    let stop = Arc::new(tokio::sync::Notify::new());
    let table = Arc::new(
        Sessions::new()
            .with_factory(Arc::new(NewSessions(Arc::clone(&hosting))))
            .with_auth(Arc::new(key.verifier()))
            .with_stop({
                let stop = Arc::clone(&stop);
                Arc::new(move || stop.notify_one())
            }),
    );
    table.insert(first);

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
    let (pipe_ep, http_ep) = harness.block_on(async {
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
                std::mem::forget(server);
                ep
            }
            Err(e) => fail(Exit::Kernel, format!("could not listen on {addr}: {e}")),
        };
        (pipe_ep, http_ep)
    });

    // Joined to Orrery Cloud (`orrery node join`): dial the relay, heartbeat,
    // keep the configuration fresh. Lives as long as the node.
    let joined = harness.block_on(async {
        crate::cmd::cloud::start(&dir, Arc::clone(&table), crate::cmd::serve::TICK)
    });
    let relayed = joined
        .as_ref()
        .and_then(|_| crate::cmd::cloud::node_cloud(&dir))
        .map(|c| (c.relay_url, c.machine_id));

    let file = NodeFile {
        pid: std::process::id(),
        pipe: pipe_ep.clone(),
        http: http_ep.clone(),
        fingerprint: key.fingerprint(),
        started_ms: unix_ms(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        workspace: hosting.workspace.clone(),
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

    harness.block_on(async {
        tokio::select! {
            () = crate::cmd::interactive::quit_signal(true) => {}
            () = stop.notified() => {}
        }
        hosting.leave().await;
    });
    drop(joined);
    // Only our own record: another node may have been started since.
    if read_node_file(&dir).is_some_and(|f| f.pid == std::process::id()) {
        let _ = std::fs::remove_file(node_file(&dir));
        let _ = std::fs::remove_file(pid_file(&dir));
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

/// `orrery node up`.
fn up(cli: &Cli, install: bool, _listen: Option<&str>) -> ! {
    let dir = node_dir();
    let exe = std::env::current_exe()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("where is this binary? {e}")));
    let cwd = cli
        .workspace
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let args = run_args(&argv, &cwd);

    if let Some(file) = running(&dir) {
        if install {
            install_service(&exe, &args);
        }
        Report::success(format!("the node is already running (pid {})", file.pid))
            .step("attach", "orrery attach")
            .step("see its sessions", "orrery node status")
            .eprint();
        Exit::Ok.exit()
    }

    if let Err(e) = std::fs::create_dir_all(&dir) {
        fail(
            Exit::Kernel,
            format!("could not make {}: {e}", dir.display()),
        );
    }
    let log = std::fs::File::create(log_file(&dir)).unwrap_or_else(|e| {
        fail(
            Exit::Kernel,
            format!("could not open {}: {e}", log_file(&dir).display()),
        )
    });
    let mut child = spawn_detached(&exe, &args, &cwd, &log)
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start the node: {e}")));
    let pid = child.id();

    let deadline = Instant::now() + START_WAIT;
    let file = loop {
        if let Some(file) = read_node_file(&dir).filter(|f| f.pid == pid) {
            break file;
        }
        if let Ok(Some(status)) = child.try_wait() {
            let said = std::fs::read_to_string(log_file(&dir)).unwrap_or_default();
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
                    "the node (pid {pid}) did not say where it listens within {}s",
                    START_WAIT.as_secs()
                ))
                .step("see what it said", log_file(&dir).display().to_string()),
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if install {
        install_service(&exe, &args);
    }
    {
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        let _ = writeln!(out, "{}", file.pipe);
        let _ = writeln!(out, "{}", file.http);
    }
    Report::success(format!("node up · pid {} · {}", file.pid, file.fingerprint))
        .step("attach", "orrery attach")
        .step("its sessions", "orrery node status")
        .note(if install {
            "it starts again at every login"
        } else {
            "it runs until logout or `orrery node down`; `--install` starts it at every login"
        })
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
    let command = |breakaway: bool| -> std::io::Result<std::process::Child> {
        let mut cmd = std::process::Command::new(exe);
        cmd.args(args)
            .current_dir(cwd)
            .stdin(std::process::Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log.try_clone()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
            let mut flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
            if breakaway {
                flags |= CREATE_BREAKAWAY_FROM_JOB;
            }
            cmd.creation_flags(flags);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            // Its own process group: a terminal's hangup is not its.
            cmd.process_group(0);
            let _ = breakaway;
        }
        cmd.spawn()
    };
    // Out of whatever job started this shell, when that job allows it; in
    // it otherwise (it then lasts as long as that job does).
    command(true).or_else(|_| command(false))
}

/// `orrery node down`.
fn down(uninstall: bool) -> ! {
    let dir = node_dir();
    if uninstall {
        uninstall_service();
    }
    let Some(file) = read_node_file(&dir) else {
        Report::success("no node is running on this machine").eprint();
        Exit::Ok.exit()
    };
    if !alive(file.pid) {
        let _ = std::fs::remove_file(node_file(&dir));
        let _ = std::fs::remove_file(pid_file(&dir));
        Report::success("no node is running (a stale record was cleared)").eprint();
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
    Report::success(format!("node down (was pid {})", file.pid)).eprint();
    Exit::Ok.exit()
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

/// What `status --json` prints.
#[derive(Debug, Serialize)]
struct Status {
    running: bool,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    node: Option<NodeFile>,
    sessions: Vec<orrery_transport::node::SessionInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unreachable: Option<String>,
}

/// `orrery node status`.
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
    let report = Status {
        running: node.is_some(),
        node,
        sessions,
        unreachable,
    };
    if cli.json {
        println!("{}", serde_json::to_string(&report).unwrap_or_default());
        Exit::Ok.exit()
    }
    let Some(file) = &report.node else {
        Report::success("no node is running on this machine")
            .step("start one", "orrery node up")
            .eprint();
        Exit::Ok.exit()
    };
    println!(
        "node     {} · pid {} · v{}",
        file.fingerprint, file.pid, file.version
    );
    println!("pipe     {}", file.pipe);
    println!("http     {}", file.http);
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
            println!(
                "  {}  {clients}  {}",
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
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let exec: Vec<String> = std::iter::once(exe.display().to_string())
        .chain(args.iter().cloned())
        .map(|a| quote(&a))
        .collect();
    format!(
        "[Unit]\nDescription=Orrery node: this machine's sessions\nAfter=network-online.target\n\n[Service]\nType=simple\nExecStart={}\nRestart=on-failure\nRestartSec=3\n\n[Install]\nWantedBy=default.target\n",
        exec.join(" ")
    )
}

/// A launchd agent that runs the node at login.
#[must_use]
pub fn launchd_plist(exe: &Path, args: &[String]) -> String {
    let escape = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let program: String = std::iter::once(exe.display().to_string())
        .chain(args.iter().cloned())
        .map(|a| format!("    <string>{}</string>\n", escape(&a)))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>dev.orrery.node</string>\n  <key>ProgramArguments</key>\n  <array>\n{program}  </array>\n  <key>RunAtLoad</key>\n  <true/>\n  <key>KeepAlive</key>\n  <dict>\n    <key>SuccessfulExit</key>\n    <false/>\n  </dict>\n</dict>\n</plist>\n"
    )
}

/// The `schtasks` arguments that register the node to start at logon.
#[must_use]
pub fn schtasks_create(exe: &Path, args: &[String]) -> Vec<String> {
    let quote = |s: &str| {
        if s.contains(' ') || s.is_empty() {
            format!("\"{s}\"")
        } else {
            s.to_owned()
        }
    };
    let run: Vec<String> = std::iter::once(exe.display().to_string())
        .chain(args.iter().cloned())
        .map(|a| quote(&a))
        .collect();
    vec![
        "/Create".into(),
        "/F".into(),
        "/SC".into(),
        "ONLOGON".into(),
        "/RL".into(),
        "LIMITED".into(),
        "/TN".into(),
        SERVICE.into(),
        "/TR".into(),
        run.join(" "),
    ]
}

/// Where the service definition goes, on systems that keep one in a file.
fn service_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    if cfg!(target_os = "macos") {
        Some(home.join("Library/LaunchAgents/dev.orrery.node.plist"))
    } else if cfg!(unix) {
        let config =
            std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
        Some(config.join(format!("systemd/user/{SERVICE}.service")))
    } else {
        None
    }
}

/// Run a system tool; a missing one is said, not fatal: the node already
/// runs, it just will not start at login.
fn system(tool: &str, args: &[String]) -> Result<(), String> {
    match std::process::Command::new(tool)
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

fn install_service(exe: &Path, args: &[String]) {
    let result = if cfg!(windows) {
        system("schtasks", &schtasks_create(exe, args))
    } else if let Some(file) = service_file() {
        let text = if cfg!(target_os = "macos") {
            launchd_plist(exe, args)
        } else {
            systemd_unit(exe, args)
        };
        file.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text))
            .map_err(|e| format!("could not write {}: {e}", file.display()))
            .and_then(|()| {
                if cfg!(target_os = "macos") {
                    system(
                        "launchctl",
                        &["load".into(), "-w".into(), file.display().to_string()],
                    )
                } else {
                    system("systemctl", &["--user".into(), "daemon-reload".into()]).and_then(|()| {
                        system(
                            "systemctl",
                            &[
                                "--user".into(),
                                "enable".into(),
                                format!("{SERVICE}.service"),
                            ],
                        )
                    })
                }
            })
    } else {
        Err("no home directory to register a service in".to_owned())
    };
    match result {
        Ok(()) => Report::success("the node starts at every login").eprint(),
        Err(why) => {
            Report::warning(format!("the node runs, but will not start at login: {why}")).eprint()
        }
    }
}

fn uninstall_service() {
    let result = if cfg!(windows) {
        system(
            "schtasks",
            &["/Delete".into(), "/F".into(), "/TN".into(), SERVICE.into()],
        )
    } else if let Some(file) = service_file() {
        let unregistered = if cfg!(target_os = "macos") {
            system(
                "launchctl",
                &["unload".into(), "-w".into(), file.display().to_string()],
            )
        } else {
            system(
                "systemctl",
                &[
                    "--user".into(),
                    "disable".into(),
                    format!("{SERVICE}.service"),
                ],
            )
        };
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
        let plist = launchd_plist(exe, &args);
        assert!(
            plist.contains("<string>/home/me/my repo</string>"),
            "{plist}"
        );
        assert!(plist.contains("<key>RunAtLoad</key>"));
        let task = schtasks_create(Path::new(r"C:\Program Files\orrery.exe"), &args);
        assert_eq!(&task[..4], &s(&["/Create", "/F", "/SC", "ONLOGON"])[..]);
        assert!(
            task.last()
                .unwrap()
                .starts_with("\"C:\\Program Files\\orrery.exe\""),
            "{task:?}"
        );
    }
}
