//! Machines over SSH (decision 0146 §5, plan 53 F1): `[machines.<name>] ssh`
//! in `config-ade.toml`, each reached with the person's own SSH setup as
//! `ssh <address> orrery node --stdio`, one connection per machine, speaking
//! the node's wire as the local node does ([`Node::lines`]).
//!
//! A remote terminal's frames reach the shell as `<machine>/<terminal>`, so
//! two machines' `t-01` never meet; requests go back with the node's own id
//! (`orrery.machineRequest`). A lost connection retries with backoff; the
//! terminals keep running there, and attaching again draws their screen (decision 0166).
//!
//! A machine joined to the relay is reached the same way through
//! `<harness> node --stdio --machine <id>` (decision 0161): one route per
//! machine; an SSH entry the relay also lists is kept, unused.

use parking_lot::Mutex;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    process::Stdio,
    sync::{Arc, LazyLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::Engine as _;
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::{
    host::Core,
    node::{Listener, Node},
};

/// The local machine's id: a tab's `machine`, the Machines list, the views' desk; the one place it is written in
/// Rust. The shell shows it through `machineLabel` (`ui/machine.ts`, which holds the same value).
pub const LOCAL: &str = "this computer";

/// Seconds between attempts after a connection is lost; then it is offline
/// until the person presses Reconnect.
const BACKOFF: [u64; 8] = [1, 2, 5, 10, 30, 30, 30, 30];

/// How `ssh` is run: the program, then words before ours. The default is the
/// person's `ssh`; a test puts a fake in its place.
#[derive(Clone, Debug)]
pub struct Ssh {
    pub program: String,
    pub pre: Vec<String>,
}

impl Default for Ssh {
    fn default() -> Self {
        Self {
            program: "ssh".into(),
            pre: Vec::new(),
        }
    }
}

impl Ssh {
    /// `ssh -o BatchMode=yes -o ConnectTimeout=10 -- <address> <remote…>`:
    /// keys and agent only, never a password prompt nobody would see.
    fn command(&self, address: &str, remote: &[&str]) -> tokio::process::Command {
        let mut c = orrery_ext_api::proc::tokio_command(&self.program);
        c.args(&self.pre)
            .args([
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=10",
                "--",
                address,
            ])
            .args(remote)
            .stdin(Stdio::null())
            .kill_on_drop(true);
        c
    }

    async fn output(&self, address: &str, remote: &[&str]) -> Result<std::process::Output, String> {
        self.command(address, remote)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .map_err(|e| {
                format!(
                    "`{}` could not be started ({e}): install the OpenSSH client, then try again",
                    self.program
                )
            })
    }
}

/// What `ssh <address> orrery --version` found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    /// Orrery answered.
    Ready { version: String },
    /// SSH works; Orrery is not installed there.
    Missing { os: String, install: String },
    /// SSH (or Orrery there) failed: its own words, and the check to make.
    Failed { error: String, fix: String },
    /// Orrery there is joined to a relay: refused over SSH (decision 0161 rule 2).
    Joined { error: String, fix: String },
}

impl Check {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Ready { version } => json!({ "state": "ready", "version": version }),
            Self::Missing { os, install } => {
                json!({ "state": "missing", "os": os, "install": install })
            }
            Self::Failed { error, fix } => json!({ "state": "failed", "error": error, "fix": fix }),
            Self::Joined { error, fix } => json!({ "state": "joined", "error": error, "fix": fix }),
        }
    }
}

/// The last lines a failed command wrote, or its exit code.
fn said(out: &std::process::Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = err
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        format!("it exited with code {}", out.status.code().unwrap_or(-1))
    } else {
        lines[lines.len().saturating_sub(3)..].join("\n")
    }
}

/// Connects, then asks for Orrery's version; when it is missing, which OS is
/// there and the command that installs it.
pub async fn check(ssh: &Ssh, address: &str) -> Check {
    let shell_check = format!("Check that `ssh {address}` works in a shell.");
    let out = match ssh.output(address, &["orrery", "--version"]).await {
        Ok(out) => out,
        Err(error) => {
            return Check::Failed {
                error,
                fix: shell_check,
            };
        }
    };
    if out.status.success() {
        // The first line is `orrery <version>`; a fresh install prints setup hints after it.
        let text = String::from_utf8_lossy(&out.stdout);
        let version = text
            .lines()
            .find(|l| l.trim_start().starts_with("orrery "))
            .unwrap_or_else(|| text.trim())
            .trim()
            .to_owned();
        return joined(ssh, address)
            .await
            .unwrap_or(Check::Ready { version });
    }
    let error = said(&out);
    // 255 is ssh's own failure: the connection, the key, the host key.
    if out.status.code() == Some(255) {
        return Check::Failed {
            error,
            fix: shell_check,
        };
    }
    let lower = error.to_ascii_lowercase();
    let missing = out.status.code() == Some(127)
        || ["not found", "not recognized", "no such file"]
            .iter()
            .any(|w| lower.contains(w));
    if !missing {
        return Check::Failed {
            error,
            fix: format!("Run `ssh {address} orrery --version` in a shell to see why."),
        };
    }
    // shortcut: no `uname` is taken for Windows; ask the person if a third OS appears.
    let os = match ssh.output(address, &["uname", "-sm"]).await {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_owned(),
        _ => "Windows".to_owned(),
    };
    Check::Missing {
        install: install_command(&os).to_owned(),
        os,
    }
}

/// `Joined` when `orrery node status --json` there names a relay; an older
/// Orrery that cannot say counts as not joined.
async fn joined(ssh: &Ssh, address: &str) -> Option<Check> {
    let out = ssh
        .output(address, &["orrery", "node", "status", "--json"])
        .await
        .ok()?;
    let status: Value = serde_json::from_slice(&out.stdout).ok()?;
    let relay = status["joined"]["relay"].as_str()?;
    let machine = status["joined"]["machine"].as_str().unwrap_or(address);
    Some(Check::Joined {
        error: format!(
            "{address} is joined to the relay {relay} as {machine}: sign in to it here (`orrery login {relay}`) and it is listed by itself."
        ),
        fix: format!("To reach it over SSH instead, run `orrery node leave` on {machine}."),
    })
}

/// The install line for `os` as `uname -sm` names it (docs-site install page).
pub fn install_command(os: &str) -> &'static str {
    if os.starts_with("Linux") || os.starts_with("Darwin") || os.contains("BSD") {
        "curl -fsSL https://getorrery.dev/install.sh | sh"
    } else {
        "powershell -NoProfile -Command \"irm https://getorrery.dev/install.ps1 | iex\""
    }
}

/// Runs `os`'s install line over SSH: only after the person said yes.
///
/// # Errors
///
/// What the install printed when it failed.
pub async fn install(ssh: &Ssh, address: &str, os: &str) -> Result<(), String> {
    let out = ssh.output(address, &[install_command(os)]).await?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "the install on {address} failed: {}. Run `ssh {address}` and install Orrery there by hand.",
            said(&out)
        ))
    }
}

/// `orrery node up` there (a running node is left alone), then one
/// `orrery node --stdio` connection, the hello first.
///
/// # Errors
///
/// SSH's own words, or the node's, with the check to make.
pub async fn connect(ssh: &Ssh, address: &str, listen: Listener) -> Result<Node, String> {
    let up = ssh.output(address, &["orrery", "node", "up"]).await?;
    if !up.status.success() {
        return Err(format!(
            "{}. Check that `ssh {address} orrery node up` works in a shell.",
            said(&up)
        ));
    }
    stdio(ssh.command(address, &["orrery", "node", "--stdio"]), listen).await
}

/// One connection through the relay: `<harness> node --stdio --machine <id>`,
/// with the harness's own sign-in and errors (decision 0161 rule 5).
///
/// # Errors
///
/// The harness's own words.
pub async fn relay_connect(id: &str, listen: Listener) -> Result<Node, String> {
    let mut c = tokio::process::Command::new(crate::node::harness_bin());
    c.args(["node", "--stdio", "--machine", id])
        .kill_on_drop(true);
    stdio(c, listen).await
}

/// Runs `command`, then speaks the node's wire over its stdio, the hello first.
async fn stdio(mut command: tokio::process::Command, listen: Listener) -> Result<Node, String> {
    let program = command
        .as_std()
        .get_program()
        .to_string_lossy()
        .into_owned();
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("`{program}` could not be started: {e}"))?;
    let (Some(out), Some(input), Some(mut err)) =
        (child.stdout.take(), child.stdin.take(), child.stderr.take())
    else {
        return Err(format!("`{program}`'s pipes could not be opened"));
    };
    let hello =
        tokio::time::timeout(Duration::from_secs(30), Node::lines(out, input, listen)).await;
    match hello {
        Ok(Ok(node)) => {
            // Held until the connection ends; our own child, by its handle.
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
            Ok(node)
        }
        other => {
            let _ = child.kill().await;
            let mut text = String::new();
            let _ = tokio::io::AsyncReadExt::read_to_string(&mut err, &mut text).await;
            let why = match other {
                Ok(Err(why)) => why,
                _ => "the node there did not answer within 30 s".to_owned(),
            };
            let text = text.trim();
            Err(if text.is_empty() {
                why
            } else {
                text.to_owned()
            })
        }
    }
}

/// A name and an address the app will hand to `ssh`: checked here, at the
/// boundary, so an address can never be read as an option.
///
/// # Errors
///
/// What is wrong, and what to write instead.
pub fn validate(name: &str, address: &str) -> Result<(), String> {
    let name_ok = !name.is_empty()
        && name.len() <= 32
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !name_ok || name.eq_ignore_ascii_case("local") || name == LOCAL {
        return Err(
            "Name it with letters, digits, `-`, `_` or `.` (32 at most), like devbox.".into(),
        );
    }
    if address.is_empty()
        || address.starts_with('-')
        || address.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(
            "Write the address as ssh takes it: user@host, or a Host from your ssh config.".into(),
        );
    }
    Ok(())
}

/// How a machine is reached: one route each (decision 0161 rule 1).
#[derive(Clone)]
enum Route {
    Ssh(Ssh, String),
    /// The relay's id for it, and the relay's host.
    Relay {
        id: String,
        host: String,
    },
}

impl Route {
    async fn connect(&self, listen: Listener) -> Result<Node, String> {
        match self {
            Self::Ssh(ssh, address) => connect(ssh, address, listen).await,
            Self::Relay { id, .. } => relay_connect(id, listen).await,
        }
    }
}

struct Machine {
    route: Route,
    /// A keeper connects it; an offline relayed machine is only listed.
    dialled: bool,
    /// `connecting`, `connected`, `lost` (retrying) or `offline`.
    state: &'static str,
    since: Option<u64>,
    retry_in: Option<u64>,
    error: Option<String>,
    node: Option<Node>,
    wake: Arc<Notify>,
}

static MACHINES: LazyLock<Mutex<HashMap<String, Machine>>> = LazyLock::new(Mutex::default);
/// SSH entries the relay also lists, by name: kept, not dialled (rule 3).
static UNUSED: LazyLock<Mutex<BTreeMap<String, String>>> = LazyLock::new(Mutex::default);
/// One reading of the relay's list at a time: two would enter a machine twice.
static REFRESH: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(tokio::sync::Mutex::default);

fn is_relayed(name: &str) -> bool {
    MACHINES
        .lock()
        .get(name)
        .is_some_and(|m| matches!(m.route, Route::Relay { .. }))
}

/// The connected node of `name`, for a request routed there.
pub fn node(name: &str) -> Option<Node> {
    MACHINES.lock().get(name).and_then(|m| m.node.clone())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0))
}

fn describe(name: &str, m: &Machine) -> Value {
    let (how, detail, ssh) = match &m.route {
        Route::Ssh(_, address) => ("ssh", address, Some(address)),
        Route::Relay { host, .. } => ("relay", host, None),
    };
    // What tells it from another one that takes its name on that relay.
    let id = match &m.route {
        Route::Relay { id, .. } => Some(id),
        Route::Ssh(..) => None,
    };
    json!({
        "name": name, "ssh": ssh, "how": how, "detail": detail, "id": id, "unused": false,
        "local": false, "state": m.state,
        "since": m.since, "retryIn": m.retry_in, "error": m.error,
    })
}

/// This computer, then every machine, as the Machines screen lists them.
pub fn list(core: &Core) -> Value {
    let local = if core.node.lock().is_some() {
        "connected"
    } else {
        "offline"
    };
    let machines = MACHINES.lock();
    let mut names: Vec<&String> = machines.keys().collect();
    names.sort();
    let mut out = vec![json!({
        "name": LOCAL, "ssh": null, "how": "local", "detail": null, "unused": false,
        "local": true, "state": local,
    })];
    out.extend(names.into_iter().map(|n| describe(n, &machines[n])));
    // Last, so a lookup by name finds the relayed twin first.
    out.extend(UNUSED.lock().iter().map(|(name, address)| {
        json!({
            "name": name, "ssh": address, "how": "ssh", "detail": address, "unused": true,
            "local": false, "state": "offline",
        })
    }));
    Value::Array(out)
}

/// Changes `name`'s entry and tells the shell; false once the entry is gone
/// (removed, or removed and added again: `wake` tells the keepers apart).
fn update(core: &Core, name: &str, wake: &Arc<Notify>, change: impl FnOnce(&mut Machine)) -> bool {
    let mut machines = MACHINES.lock();
    let Some(m) = machines
        .get_mut(name)
        .filter(|m| Arc::ptr_eq(&m.wake, wake))
    else {
        return false;
    };
    change(m);
    let _ = core.shell.send("machine.state", describe(name, m));
    true
}

/// A remote node's frames, as the shell hears them: terminals named
/// `<machine>/<terminal>`; its end wakes the connection's keeper.
fn listener(core: &Core, name: &str, lost: Arc<Notify>) -> Listener {
    let base = core.listener();
    let prefix = format!("{name}/");
    Arc::new(move |mut frame: Value| {
        if frame["t"] == "node.lost" {
            lost.notify_one();
            return;
        }
        if let Some(t) = frame["terminal"].as_str().map(|t| format!("{prefix}{t}")) {
            frame["terminal"] = json!(t);
        }
        base(frame);
    })
}

/// Keeps `name` connected: connects, waits for the loss, retries with
/// backoff; a machine that never answered waits for Reconnect.
async fn keep(core: Core, route: Route, name: String, wake: Arc<Notify>) {
    let mut failures = 0usize;
    let mut was_connected = false;
    loop {
        if !update(&core, &name, &wake, |m| {
            m.state = "connecting";
            m.retry_in = None;
        }) {
            return;
        }
        let lost = Arc::new(Notify::new());
        match route
            .connect(listener(&core, &name, Arc::clone(&lost)))
            .await
        {
            Ok(node) => {
                failures = 0;
                was_connected = true;
                // Before the shell hears of it and attaches again; never for an entry that took this one's place.
                if !update(&core, &name, &wake, |_| {}) {
                    return;
                }
                core.forget_streams(&name);
                if !update(&core, &name, &wake, |m| {
                    m.node = Some(node);
                    m.state = "connected";
                    m.error = None;
                    m.since = None;
                }) {
                    return;
                }
                lost.notified().await;
                if !update(&core, &name, &wake, |m| {
                    m.node = None;
                    m.state = "lost";
                    m.since = Some(now_ms());
                }) {
                    return;
                }
            }
            Err(why) => {
                failures += 1;
                update(&core, &name, &wake, |m| {
                    m.error = Some(why);
                    m.state = if was_connected { "lost" } else { "offline" };
                    m.since.get_or_insert_with(now_ms);
                });
            }
        }
        match BACKOFF.get(failures).filter(|_| was_connected) {
            Some(&secs) => {
                update(&core, &name, &wake, |m| m.retry_in = Some(secs));
                tokio::select! {
                    () = tokio::time::sleep(Duration::from_secs(secs)) => {}
                    () = wake.notified() => {}
                }
            }
            None => {
                update(&core, &name, &wake, |m| {
                    m.state = "offline";
                    m.retry_in = None;
                });
                wake.notified().await;
                failures = 0;
            }
        }
    }
}

fn start(core: &Core, ssh: &Ssh, name: &str, address: &str) {
    enter(
        core,
        name,
        Route::Ssh(ssh.clone(), address.to_owned()),
        true,
    );
}

/// Puts `name` in the list, in place of an entry of that name, and keeps it
/// connected when `dial`.
fn enter(core: &Core, name: &str, route: Route, dial: bool) {
    let wake = Arc::new(Notify::new());
    let entry = Machine {
        route: route.clone(),
        dialled: dial,
        state: if dial { "connecting" } else { "offline" },
        since: None,
        retry_in: None,
        error: None,
        node: None,
        wake: Arc::clone(&wake),
    };
    let _ = core.shell.send("machine.state", describe(name, &entry));
    let old = MACHINES.lock().insert(name.to_owned(), entry);
    if let Some(old) = old {
        // Its keeper finds the entry replaced and stops; dropping the node ends its connection.
        old.wake.notify_one();
    }
    if dial {
        core.rt
            .spawn(keep(core.clone(), route, name.to_owned(), wake));
    }
}

/// What `<harness> machines --json` lists: the relay's host and its machines
/// but this one (rule 4). `None` when it fails (not signed in, or a harness
/// without the relay): then there are no relayed machines, and no error.
pub async fn relay_machines() -> Option<(String, Vec<Value>)> {
    let run = tokio::process::Command::new(crate::node::harness_bin())
        .args(["machines", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(20), run)
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let host = v["relay"].as_str().unwrap_or("the relay").to_owned();
    let machines = v["machines"]
        .as_array()?
        .iter()
        .filter(|m| m["this"] != true && m["name"].as_str().is_some_and(|n| !n.is_empty()))
        .cloned()
        .collect();
    Some((host, machines))
}

/// Reads the relay's list and brings the machines in line with it: new ones
/// entered (dialled when online), gone ones dropped, SSH twins set aside
/// (rule 3) and dialled again once the relay no longer lists them. Then
/// `configured`, the SSH entries read at start: each dialled, or set aside.
pub async fn refresh(core: &Core, ssh: &Ssh, configured: Vec<(String, String)>) {
    let _one = REFRESH.lock().await;
    let (host, listed) = relay_machines().await.unwrap_or_default();
    let names: HashSet<&str> = listed.iter().filter_map(|m| m["name"].as_str()).collect();
    let gone: Vec<String> = MACHINES
        .lock()
        .iter()
        .filter(|(n, m)| matches!(m.route, Route::Relay { .. }) && !names.contains(n.as_str()))
        .map(|(n, _)| n.clone())
        .collect();
    for name in gone {
        if let Some(m) = MACHINES.lock().remove(&name) {
            m.wake.notify_one();
        }
        if let Some(address) = UNUSED.lock().remove(&name) {
            start(core, ssh, &name, &address);
        }
    }
    for m in &listed {
        let (Some(name), Some(id)) = (m["name"].as_str(), m["id"].as_str()) else {
            continue;
        };
        let online = m["presence"] == "online";
        let (twin, skip) = match MACHINES.lock().get(name) {
            Some(Machine {
                route: Route::Ssh(_, address),
                ..
            }) => (Some(address.clone()), false),
            // A keeper already holds it, or it is listed and still offline.
            Some(m) => (None, m.dialled || !online),
            None => (None, false),
        };
        if skip {
            continue;
        }
        if let Some(address) = twin {
            UNUSED.lock().insert(name.to_owned(), address);
        }
        let route = Route::Relay {
            id: id.to_owned(),
            host: host.clone(),
        };
        enter(core, name, route, online);
    }
    for (name, address) in configured {
        if is_relayed(&name) {
            UNUSED.lock().insert(name, address);
        } else {
            start(core, ssh, &name, &address);
        }
    }
}

/// The files that may hold `[machines.<name>]`: the person's, then the
/// workspace's.
fn files(core: &Core) -> Vec<std::path::PathBuf> {
    orrery_config::ade::user_path()
        .into_iter()
        .chain(orrery_config::ade::workspace_layer(&core.workspace))
        .collect()
}

/// The shell's machine calls, and a connection to every configured machine.
pub fn serve(core: &Core) {
    serve_with(core, Ssh::default());
}

/// As [`serve`], with `ssh` run as given.
pub fn serve_with(core: &Core, ssh: Ssh) {
    let configured: Vec<(String, String)> = orrery_config::ade::in_force(Some(&core.workspace))
        .config
        .machines
        .into_iter()
        .map(|(n, m)| (n, m.ssh))
        .collect();
    let (c, s) = (core.clone(), ssh.clone());
    // The relay first: an SSH entry it also lists is never dialled (rule 3).
    core.rt
        .spawn(async move { refresh(&c, &s, configured).await });
    let ch = &core.shell;
    let (c, s) = (core.clone(), ssh.clone());
    // The shell asks at start and while the Machines screen is open: the relay's list is read, not pushed.
    ch.handle("orrery.machines", move |call| {
        let (core, ssh) = (c.clone(), s.clone());
        c.rt.spawn(async move {
            refresh(&core, &ssh, Vec::new()).await;
            call.resolve(list(&core));
        });
    });

    let (c, s) = (core.clone(), ssh.clone());
    ch.handle("orrery.machineCheck", move |call| {
        let name = call.data()["name"].as_str().unwrap_or_default().to_owned();
        let address = call.data()["ssh"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned();
        if let Err(why) = validate(&name, &address) {
            return call.reject(why);
        }
        if MACHINES.lock().contains_key(&name) {
            return call.reject(format!(
                "There is a machine named {name} already: pick another name, or remove it first."
            ));
        }
        let ssh = s.clone();
        c.rt.spawn(async move { call.resolve(check(&ssh, &address).await.to_json()) });
    });

    let (c, s) = (core.clone(), ssh.clone());
    ch.handle("orrery.machineInstall", move |call| {
        let address = call.data()["ssh"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned();
        let os = call.data()["os"].as_str().unwrap_or_default().to_owned();
        if let Err(why) = validate("x", &address) {
            return call.reject(why);
        }
        let ssh = s.clone();
        c.rt.spawn(
            async move { call.reply(install(&ssh, &address, &os).await.map(|()| Value::Null)) },
        );
    });

    let (c, s) = (core.clone(), ssh.clone());
    ch.handle("orrery.machineAdd", move |call| {
        let name = call.data()["name"].as_str().unwrap_or_default().to_owned();
        let address = call.data()["ssh"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned();
        if let Err(why) = validate(&name, &address) {
            return call.reject(why);
        }
        let Some(path) = orrery_config::ade::user_path() else {
            return call.reject("No home directory: set ORRERY_HOME, or HOME / USERPROFILE.");
        };
        if let Err(why) = crate::config_watch::writable(&path).and_then(|_| {
            orrery_config::ade::set(&path, &["machines", &name, "ssh"], address.as_str())
                .map_err(|e| e.to_string())
        }) {
            return call.reject(why);
        }
        start(&c, &s, &name, &address);
        call.resolve(json!({ "file": path.display().to_string() }));
    });

    let c = core.clone();
    ch.handle("orrery.machineRemove", move |call| {
        let name = call.data()["name"].as_str().unwrap_or_default().to_owned();
        let unused = call.data()["unused"] == true;
        if !unused && is_relayed(&name) {
            return call.reject(format!(
                "{name} is the relay's: run `orrery node leave` on {name} to take it off the list."
            ));
        }
        // Else it would go from the list and be back at the next start.
        if let Some(Err(why)) =
            orrery_config::ade::user_path().map(|f| crate::config_watch::writable(&f))
        {
            return call.reject(why);
        }
        let c = c.clone();
        let rt = c.rt.clone();
        rt.spawn(async move {
            // Its running agents first: removing would strand them (decision 0146 §5).
            if let Some(node) = node(&name).filter(|_| !unused) {
                let listed = node.request(json!({ "t": "terminal.list" })).await;
                let running: Vec<String> = listed
                    .ok()
                    .and_then(|v| v["terminals"].as_array().cloned())
                    .unwrap_or_default()
                    .iter()
                    .filter(|t| t["state"] != "exited")
                    .map(|t| t["name"].as_str().unwrap_or("an agent").to_owned())
                    .collect();
                if !running.is_empty() {
                    return call.reject(format!(
                        "{name} has running agents: {}. Close their tabs (ctrl+space w) first, then remove it.",
                        running.join(", ")
                    ));
                }
            }
            for path in files(&c) {
                let holds = orrery_config::ade::AdeConfig::read(&path)
                    .is_ok_and(|f| f.machines.contains_key(&name));
                if holds
                    && let Err(e) = orrery_config::ade::set(&path, &["machines", &name], toml_edit::Item::None)
                {
                    return call.reject(e.to_string());
                }
            }
            if unused {
                UNUSED.lock().remove(&name);
            } else if let Some(m) = MACHINES.lock().remove(&name) {
                // Dropping the node ends its ssh; the keeper finds the entry gone.
                m.wake.notify_one();
            }
            call.resolve(Value::Null);
        });
    });

    ch.handle("orrery.machineConnect", |call| {
        let name = call.data()["name"].as_str().unwrap_or_default().to_owned();
        match MACHINES.lock().get(&name) {
            Some(m) => {
                m.wake.notify_one();
                call.resolve(Value::Null);
            }
            None => call.reject(format!(
                "No machine named {name}: add it on the Machines screen."
            )),
        }
    });

    let c = core.clone();
    ch.handle("orrery.machineRequest", move |call| {
        let machine = call.data()["machine"].as_str().unwrap_or_default().to_owned();
        let request = call.data()["request"].clone();
        if let Some(why) = crate::host::withheld(&request) {
            return call.reject(why.to_string());
        }
        // That machine's node would be told a folder of this one.
        if request["t"] == "terminal.open" && request.get("account").is_some() {
            return call.reject(
                json!({ "code": "account-machine", "refused": { "why": "Accounts are for this computer", "fix": "Pick the usual account in Edit session" } })
                    .to_string(),
            );
        }
        let Some(node) = node(&machine) else {
            return call.reject(
                json!({ "error": format!("{machine} is not connected: Reconnect it on the Machines screen (ctrl+space m)") })
                    .to_string(),
            );
        };
        // Attached and detached as this computer's terminals are (`Core::attach`), under the shell's id for it.
        let key = format!("{machine}/{}", request["terminal"].as_str().unwrap_or_default());
        match request["t"].as_str() {
            Some("terminal.attach") => return c.attach(&key, Some(node), request, Box::new(move |r| call.reply(r))),
            Some("terminal.detach") => return c.detach(&key, Some(node), Box::new(move |r| call.reply(r))),
            _ => {}
        }
        let told = (request["t"] == "sessions.folders").then(|| std::sync::Arc::clone(&c.shared));
        c.rt.spawn(async move {
            let answer = node.request(request).await;
            let answer = match told {
                Some(shared) => crate::host::folders_told(&shared, answer),
                None => answer,
            };
            match answer {
                Ok(value) => call.resolve(value),
                Err(reply) => call.reject(reply.to_string()),
            }
        });
    });

    ch.handle("orrery.machineInput", move |call| {
        let d = call.data();
        let Some(node) = node(d["machine"].as_str().unwrap_or_default()) else {
            return;
        };
        let request = json!({
            "t": "terminal.input",
            "terminal": d["terminal"],
            "data": base64::engine::general_purpose::STANDARD.encode(d["text"].as_str().unwrap_or_default()),
        });
        // In the order typed: the connection carries the keys in order (`Node::post`).
        node.post(&request);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for `ssh` that prints `err` and exits with `code`, whatever
    /// it is asked.
    fn fake(err: &str, code: i32) -> Ssh {
        if cfg!(windows) {
            Ssh {
                program: "cmd".into(),
                pre: vec![
                    "/c".into(),
                    format!("echo {err} 1>&2 & exit /b {code} & rem"),
                ],
            }
        } else {
            Ssh {
                program: "sh".into(),
                pre: vec![
                    "-c".into(),
                    format!("echo '{err}' >&2; exit {code}"),
                    "ssh".into(),
                ],
            }
        }
    }

    #[tokio::test]
    async fn a_failed_ssh_shows_its_own_error_and_the_check_to_make() {
        let ssh = fake(
            "ssh: connect to host devbox.example port 22: timed out",
            255,
        );
        let got = check(&ssh, "me@devbox.example").await;
        assert_eq!(
            got,
            Check::Failed {
                error: "ssh: connect to host devbox.example port 22: timed out".into(),
                fix: "Check that `ssh me@devbox.example` works in a shell.".into(),
            }
        );
    }

    #[tokio::test]
    async fn a_machine_without_orrery_gets_its_install_line() {
        let ssh = fake("orrery: command not found", 127);
        match check(&ssh, "me@devbox").await {
            Check::Missing { install, .. } => {
                assert!(install.contains("getorrery.dev/install"), "{install}")
            }
            other => panic!("{other:?}"),
        }
        assert!(install_command("Linux x86_64").starts_with("curl -fsSL"));
        assert!(install_command("Windows").contains("install.ps1"));
    }

    #[tokio::test]
    async fn a_lost_connection_fails_with_ssh_s_words() {
        let ssh = fake("ssh: Could not resolve hostname nowhere.invalid", 255);
        let err = connect(&ssh, "me@nowhere.invalid", Arc::new(|_| {}))
            .await
            .err()
            .unwrap();
        assert!(err.contains("Could not resolve hostname"), "{err}");
        assert!(
            err.contains("Check that `ssh me@nowhere.invalid orrery node up`"),
            "{err}"
        );
    }

    #[test]
    fn an_address_is_never_an_option() {
        assert!(validate("devbox", "me@devbox.example").is_ok());
        assert!(validate("devbox", "-oProxyCommand=calc").is_err());
        assert!(validate("devbox", "me@a b").is_err());
        assert!(validate("", "me@a").is_err());
        assert!(validate(LOCAL, "me@a").is_err());
        assert!(validate("a/b", "me@a").is_err());
    }

    /// Audit A16: the id is persisted (tabs, `[[sessions]] machine` written by hand, the desk views read) and sent
    /// on the wire; a change to it migrates them. `ui/machine.test.ts` holds the shell's `LOCAL` to this one.
    #[test]
    fn the_local_id_is_pinned() {
        assert_eq!(LOCAL, "this computer");
    }
}
