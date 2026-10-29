//! The chat panel's way to the harness (platform plan 05).
//!
//! The ADE's chat (`@orrery/chat` in the webview) draws a session of the
//! harness's `orrery node`. This module is the webview's side door to the
//! **local** node:
//!
//! - [`harness_node_ensure`]: read `~/.orrery/node/node.json`; when no node
//!   answers, run `orrery node up` and read it again. Hands the webview the
//!   node's HTTP endpoint (loopback: no token, platform plan 01).
//! - [`harness_control`]: `POST /control` on it.
//! - [`harness_events`] / [`harness_events_close`]: `GET /events` as SSE, each
//!   `data:` line handed to the webview through a [`Channel`].
//! - [`harness_session_new`]: start a session (`?session=new`) and name it.
//! - [`providers::harness_providers`] / [`providers::harness_provider_set`]: this machine's
//!   providers, read and set through the harness CLI ([`providers`]).
//!
//! Why a side door: the node's HTTP listener sends no CORS headers, so the
//! webview's origin (`http://tauri.localhost`) cannot `fetch` it. The calls
//! here are the SDK's `HttpSseTransport`, moved to this side of the IPC; the
//! frames are untouched. They only ever reach **loopback**: the webview cannot
//! use this as a proxy to anywhere else. A relayed session goes from the
//! webview straight to the relay over WebSocket (no CORS on a WebSocket).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;

use crate::agents::adapters::resolve;

pub mod install;
pub mod providers;

/// What `orrery node run` writes about itself (`orrery-cli/src/cmd/node.rs` `NodeFile`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct NodeFile {
    pub pid: u32,
    #[serde(default)]
    pub pipe: String,
    pub http: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub started_ms: u64,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub workspace: String,
}

/// What the webview gets: where the local node listens.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NodeEndpoint {
    /// `http://127.0.0.1:<port>`.
    pub http: String,
    /// A bearer token. `None` on loopback, which the node takes without one.
    pub token: Option<String>,
    pub fingerprint: String,
    pub pid: u32,
    pub version: String,
    pub workspace: String,
    /// Whether this call started it.
    pub started: bool,
}

/// One message on an events channel.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum StreamMsg {
    /// One SSE `data:` payload: an AG-UI frame as JSON text.
    Frame { data: String },
    /// The stream ended: `error` is `None` for a clean close.
    End { error: Option<String> },
}

/// What [`harness_events`] answers: the stream's id, and the node's
/// connection id for it (`x-orrery-conn`, harness decision 0058), which
/// [`harness_control`] sends back so a `POST /control` counts as this
/// subscription. `None` from a node too old to say.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct EventsOpened {
    pub id: u32,
    pub conn: Option<u64>,
}

/// The connection a `GET /events` reply names (`x-orrery-conn`), when it is a number.
fn conn_of(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    headers.get("x-orrery-conn")?.to_str().ok()?.trim().parse().ok()
}

/// The home the harness resolves `~/.orrery` from: `ORRERY_HARNESS_HOME`
/// (the dev ADE's isolated home) when set, else `HOME`, then `USERPROFILE`.
fn harness_home() -> Option<PathBuf> {
    let var = |k| std::env::var_os(k).filter(|v| !v.is_empty());
    var("ORRERY_HARNESS_HOME")
        .or_else(|| var("HOME"))
        .or_else(|| var("USERPROFILE"))
        .map(PathBuf::from)
}

/// `~/.orrery/node`, as the harness spells it.
fn node_dir() -> Option<PathBuf> {
    harness_home().map(|h| h.join(".orrery").join("node"))
}

/// `node.json`, if there is one and it parses.
pub fn read_node_file(dir: &Path) -> Option<NodeFile> {
    let text = std::fs::read_to_string(dir.join("node.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// Only loopback HTTP: this module is never a proxy to anywhere else.
pub fn loopback_base(base: &str) -> Result<String, String> {
    let url = tauri::Url::parse(base).map_err(|e| format!("`{base}` is not a URL: {e}"))?;
    if url.scheme() != "http" {
        return Err(format!("`{base}`: the local node is reached over http://127.0.0.1 only"));
    }
    let host = url.host_str().unwrap_or_default();
    let ok = host.eq_ignore_ascii_case("localhost")
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    if !ok {
        return Err(format!(
            "`{base}` is not this machine: a node elsewhere is reached through the relay"
        ));
    }
    Ok(base.trim_end_matches('/').to_owned())
}

fn client() -> Result<reqwest::Client, String> {
    // reqwest is built `rustls-no-provider` (the updater's stack): a client
    // cannot be built until a process-wide provider is installed, even for
    // plain http. Installing ring a second time is a harmless `Err`.
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .user_agent(concat!("orrery-ade/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .map_err(|e| format!("http client: {e}"))
}

fn with_token(req: reqwest::RequestBuilder, token: Option<&str>) -> reqwest::RequestBuilder {
    match token {
        Some(t) if !t.is_empty() => req.bearer_auth(t),
        _ => req,
    }
}

async fn control(
    base: &str,
    token: Option<&str>,
    body: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    control_as(base, token, None, body).await
}

/// `POST /control` as the subscription `conn` names (harness decision 0058):
/// without it the node takes the request from an anonymous sender, which may
/// not answer consent or another connection's question.
async fn control_as(
    base: &str,
    token: Option<&str>,
    conn: Option<u64>,
    body: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let base = loopback_base(base)?;
    let mut req = with_token(client()?.post(format!("{base}/control")), token);
    if let Some(c) = conn {
        req = req.header("x-orrery-conn", c.to_string());
    }
    let resp = req
        .timeout(Duration::from_secs(30))
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| format!("POST /control: {e}"))?;
    let status = resp.status();
    let code = resp
        .headers()
        .get("x-orrery-code")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let text = resp.text().await.map_err(|e| format!("POST /control: {e}"))?;
    if !status.is_success() {
        return Err(control_error(status.as_u16(), code.as_deref(), &text));
    }
    if text.trim().is_empty() {
        return Ok(serde_json::Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| format!("POST /control: not JSON ({e})"))
}

/// A refused `POST /control`: `POST /control: <status> <code>: <text>` when the
/// node named a stable code (`x-orrery-code`, decision 0051), so the webview
/// reads the code exactly; `POST /control: <status> <text>` otherwise.
fn control_error(status: u16, code: Option<&str>, text: &str) -> String {
    match code.filter(|c| !c.is_empty()) {
        Some(c) => format!("POST /control: {status} {c}: {}", text.trim()),
        None => format!("POST /control: {status} {}", text.trim()),
    }
}

/// The session ids `sessions.list` names, with when each started.
async fn session_ids(base: &str, token: Option<&str>) -> Result<Vec<(String, u64)>, String> {
    let v = control(base, token, &serde_json::json!({ "t": "sessions.list" })).await?;
    Ok(v["sessions"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    Some((
                        r["id"].as_str()?.to_owned(),
                        r["started_ms"].as_u64().unwrap_or(0),
                    ))
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Whether the node in `file` answers.
async fn answers(file: &NodeFile) -> bool {
    session_ids(&file.http, None).await.is_ok()
}

/// A path the installed ADE lives under: never run as the harness CLI (its
/// binary is the desktop app — `orrery-ade.exe` from 0.25.0, `Orrery.exe`
/// before; running it would open a second window).
fn is_installed_app(p: &Path) -> bool {
    let s = p.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
    s.contains("\\programs\\orrery\\") || std::env::current_exe().is_ok_and(|me| me == p)
}

/// The harness `orrery` binary: `ORRERY_HARNESS_BIN`, else the first `orrery`
/// on PATH that answers `node status --json` (the ADE's own hook CLI and the
/// desktop app are both named `orrery` too, and answer neither).
fn harness_bin() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("ORRERY_HARNESS_BIN").map(PathBuf::from) {
        if p.is_file() {
            return Ok(p);
        }
        return Err(format!(
            "ORRERY_HARNESS_BIN names {}, which is not a file",
            p.display()
        ));
    }
    if let Some(p) = install::bin_setting() {
        if p.is_file() {
            return Ok(p);
        }
        return Err(format!("harness.bin names {}, which is not a file", p.display()));
    }
    // `~/.orrery/bin` where the harness resolves `~` (the dev home included).
    let extra: Vec<PathBuf> = install::bin_dir().into_iter().collect();
    for cand in resolve::candidates("orrery", &extra) {
        if is_installed_app(&cand) {
            continue;
        }
        let out = crate::core::proc::cmd(&cand)
            .args(["node", "status", "--json"])
            .output();
        if let Ok(out) = out {
            let ok = out.status.success()
                && serde_json::from_slice::<serde_json::Value>(&out.stdout)
                    .is_ok_and(|v| v.get("running").is_some());
            if ok {
                return Ok(cand);
            }
        }
    }
    Err("no harness `orrery` found: install the Orrery Harness CLI, or set ORRERY_HARNESS_BIN to its path".into())
}

/// The person's own global git config, for a node whose `HOME` the dev ADE
/// moved (`ORRERY_HARNESS_HOME`): `GIT_CONFIG_GLOBAL` when they set one, else
/// `~/.gitconfig` in their real home when it exists.
fn real_git_config() -> Option<PathBuf> {
    if let Some(set) = std::env::var_os("GIT_CONFIG_GLOBAL").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(set));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())?;
    let cfg = PathBuf::from(home).join(".gitconfig");
    cfg.is_file().then_some(cfg)
}

/// Point a harness command at the ADE's node home: the dev ADE's isolated
/// `ORRERY_HARNESS_HOME`, else the person's own (inherited).
fn on_node_home(cmd: &mut std::process::Command) {
    if let Some(home) = std::env::var_os("ORRERY_HARNESS_HOME").filter(|v| !v.is_empty()) {
        cmd.env("HOME", &home).env("USERPROFILE", &home);
        // The isolated home holds the harness's state, not the person: git still
        // commits as them (their ~/.gitconfig), unless they named one already.
        if let Some(cfg) = real_git_config() {
            cmd.env("GIT_CONFIG_GLOBAL", cfg);
        }
    }
}

/// `orrery <args>` on the node home, to completion; its last lines when it fails.
/// Only for commands that start nothing (never `node up`: see [`node_up`]).
fn run_on_node_home(args: &[&str], envs: &[(&str, &str)]) -> Result<(), String> {
    let bin = harness_bin()?;
    let mut cmd = crate::core::proc::cmd(&bin);
    on_node_home(&mut cmd);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("could not run {}: {e}", bin.display()))?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let tail: Vec<&str> = said.trim_end().lines().rev().take(6).collect();
    Err(format!(
        "`orrery {}` failed ({}): {}",
        args.join(" "),
        out.status,
        tail.into_iter().rev().collect::<Vec<_>>().join(" / ")
    ))
}

/// The node home's enrolment (`~/.orrery/node/cloud.json`): the cloud it joined, if any.
pub(crate) fn node_joined_cloud() -> Option<String> {
    let text = std::fs::read_to_string(node_dir()?.join("cloud.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v["cloud_url"].as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

/// Join the node home to Orrery Cloud with a one-time token (platform decision 0023 §1):
/// write the env file in the node's dir, run `orrery node join --env-file`, remove the file
/// whatever happened. No autostart: the ADE starts its node itself.
pub(crate) fn node_join(env: &str) -> Result<(), String> {
    let dir = node_dir().ok_or("no home directory: the node keeps its enrolment under ~/.orrery/node")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join("join.env");
    std::fs::write(&file, env).map_err(|e| format!("{}: {e}", file.display()))?;
    let path = file.display().to_string();
    let out = run_on_node_home(&["node", "join", "--env-file", &path], &[("ORRERY_NO_AUTOSTART", "1")]);
    let _ = std::fs::remove_file(&file);
    out
}

/// Restart the node home's node so it dials the relay: `orrery node down` (which stops the
/// pid its own record names, and only an `orrery`), then `node up`. Never a kill by name.
pub(crate) fn node_restart() -> Result<(), String> {
    run_on_node_home(&["node", "down"], &[])?;
    node_up(None)
}

/// Extra arguments for `node up`, from `ORRERY_HARNESS_ARGS` (space separated):
/// a fixture provider in a test, say.
fn extra_args() -> Vec<String> {
    std::env::var("ORRERY_HARNESS_ARGS")
        .map(|s| s.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// `orrery [--workspace <ws>] [extra…] node up`. Blocks until `up` returns,
/// which is once the node has written where it listens (or failed saying why).
///
/// Never `output()`: the node `up` starts inherits `up`'s stdout and stderr,
/// so reading them to EOF would wait for the node to exit. `up` writes its
/// stderr to a file instead, read back only when it fails.
fn node_up(workspace: Option<&str>) -> Result<(), String> {
    let bin = harness_bin()?;
    let log_path = std::env::temp_dir().join(format!("orrery-ade-node-up-{}.log", std::process::id()));
    let log = std::fs::File::create(&log_path)
        .map_err(|e| format!("could not write {}: {e}", log_path.display()))?;
    let mut cmd = crate::core::proc::cmd(&bin);
    if let Some(ws) = workspace.filter(|w| !w.is_empty()) {
        cmd.args(["--workspace", ws]);
    } else if let Some(home) = harness_home() {
        // No repository named (Agent mode waking the node): it runs in the person's
        // home, never in whatever folder the ADE itself was started from.
        cmd.current_dir(home);
    }
    on_node_home(&mut cmd);
    cmd.args(extra_args())
        .args(["node", "up"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(log);
    let status = cmd
        .status()
        .map_err(|e| format!("could not run {}: {e}", bin.display()))?;
    let said = std::fs::read_to_string(&log_path).unwrap_or_default();
    let _ = std::fs::remove_file(&log_path);
    if status.success() {
        return Ok(());
    }
    let tail: Vec<&str> = said.trim_end().lines().rev().take(6).collect();
    Err(format!(
        "`orrery node up` failed ({status}): {}",
        tail.into_iter().rev().collect::<Vec<_>>().join(" / ")
    ))
}

fn endpoint(file: NodeFile, started: bool) -> NodeEndpoint {
    NodeEndpoint {
        http: file.http,
        token: None,
        fingerprint: file.fingerprint,
        pid: file.pid,
        version: file.version,
        workspace: file.workspace,
        started,
    }
}

/// The local node's endpoint, starting it when none answers.
#[tauri::command]
pub async fn harness_node_ensure(workspace: Option<String>) -> Result<NodeEndpoint, String> {
    let dir = node_dir().ok_or("no home directory: the node keeps its file under ~/.orrery/node")?;
    if let Some(file) = read_node_file(&dir) {
        if answers(&file).await {
            return Ok(endpoint(file, false));
        }
    }
    tauri::async_runtime::spawn_blocking(move || node_up(workspace.as_deref()))
        .await
        .map_err(|e| e.to_string())??;
    let file = read_node_file(&dir)
        .ok_or("`orrery node up` returned, but wrote no ~/.orrery/node/node.json")?;
    if !answers(&file).await {
        return Err(format!(
            "the node says it listens on {}, but it does not answer",
            file.http
        ));
    }
    Ok(endpoint(file, true))
}

/// The local node's endpoint if one answers; never starts one.
#[tauri::command]
pub async fn harness_node_status() -> Result<Option<NodeEndpoint>, String> {
    let Some(dir) = node_dir() else {
        return Ok(None);
    };
    match read_node_file(&dir) {
        Some(file) if answers(&file).await => Ok(Some(endpoint(file, false))),
        _ => Ok(None),
    }
}

/// `POST /control` on the local node; `conn` is the events stream's
/// connection ([`EventsOpened`]) when the request belongs to it.
#[tauri::command]
pub async fn harness_control(
    base: String,
    token: Option<String>,
    conn: Option<u64>,
    body: serde_json::Value,
) -> Result<serde_json::Value, String> {
    control_as(&base, token.as_deref(), conn, &body).await
}

type Streams = Mutex<HashMap<u32, tauri::async_runtime::JoinHandle<()>>>;

fn streams() -> &'static Streams {
    static S: OnceLock<Streams> = OnceLock::new();
    S.get_or_init(Default::default)
}

static NEXT_STREAM: AtomicU32 = AtomicU32::new(1);

/// Split an SSE buffer into its complete blocks' `data:` payloads, keeping the rest.
pub fn drain_sse(buffer: &mut String) -> Vec<String> {
    if buffer.contains('\r') {
        *buffer = buffer.replace("\r\n", "\n");
    }
    let mut out = Vec::new();
    while let Some(at) = buffer.find("\n\n") {
        let block: String = buffer.drain(..at + 2).collect();
        for line in block.lines() {
            if let Some(data) = line
                .strip_prefix("data: ")
                .or_else(|| line.strip_prefix("data:"))
            {
                out.push(data.to_owned());
            }
        }
    }
    out
}

/// `GET /events?<query>` on the local node. Resolves once the node has
/// accepted (a refusal comes back as the error, in the node's words) with the
/// stream's id and connection ([`EventsOpened`]); frames then arrive on
/// `on_frame`, and an `end` message closes it.
#[tauri::command]
pub async fn harness_events(
    base: String,
    token: Option<String>,
    query: String,
    on_frame: Channel<StreamMsg>,
) -> Result<EventsOpened, String> {
    let base = loopback_base(&base)?;
    let query = query.trim_start_matches('?');
    let url = if query.is_empty() {
        format!("{base}/events")
    } else {
        format!("{base}/events?{query}")
    };
    let resp = with_token(client()?.get(&url), token.as_deref())
        .header("accept", "text/event-stream")
        .send()
        .await
        .map_err(|e| format!("GET /events: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let why = resp.text().await.unwrap_or_default();
        return Err(format!("GET /events: {status} {}", why.trim())
            .trim()
            .to_owned());
    }
    let conn = conn_of(resp.headers());
    let id = NEXT_STREAM.fetch_add(1, Ordering::Relaxed);
    let task = tauri::async_runtime::spawn(async move {
        let mut resp = resp;
        let mut buffer = String::new();
        let mut pending: Vec<u8> = Vec::new();
        let error = loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    pending.extend_from_slice(&chunk);
                    // Keep a partial UTF-8 sequence for the next chunk.
                    let valid = match std::str::from_utf8(&pending) {
                        Ok(s) => s.len(),
                        Err(e) => e.valid_up_to(),
                    };
                    buffer.push_str(std::str::from_utf8(&pending[..valid]).unwrap_or_default());
                    pending.drain(..valid);
                    for data in drain_sse(&mut buffer) {
                        if on_frame.send(StreamMsg::Frame { data }).is_err() {
                            return; // the webview went away
                        }
                    }
                }
                Ok(None) => break None,
                Err(e) => break Some(format!("GET /events: {e}")),
            }
        };
        let _ = on_frame.send(StreamMsg::End { error });
        if let Ok(mut map) = streams().lock() {
            map.remove(&id);
        }
    });
    if let Ok(mut map) = streams().lock() {
        map.insert(id, task);
    }
    Ok(EventsOpened { id, conn })
}

/// Close a stream [`harness_events`] opened. Closing an unknown id is a no-op.
#[tauri::command]
pub fn harness_events_close(id: u32) {
    let task = streams().lock().ok().and_then(|mut m| m.remove(&id));
    if let Some(task) = task {
        task.abort();
    }
}

/// A session [`harness_session_new`] started.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSession {
    pub id: String,
    #[serde(default)]
    pub machine: Option<String>,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    /// Whether the node took the first prompt itself (`sessions.new` with a
    /// `prompt`); the list-diff fallback cannot, so the chat sends it.
    #[serde(default)]
    pub prompted: bool,
}

/// The `sessions.new` answer (`{id, machine, repo, branch}`), or `None` when
/// the node does not know the request (an older node: fall back).
pub fn parse_new_session(answer: &serde_json::Value) -> Option<NewSession> {
    let id = answer["id"].as_str().filter(|s| !s.is_empty())?;
    let s = |k: &str| answer[k].as_str().filter(|v| !v.is_empty()).map(str::to_owned);
    Some(NewSession {
        id: id.to_owned(),
        machine: s("machine"),
        repo: s("repo"),
        branch: s("branch"),
        prompted: false,
    })
}

/// The `sessions.new` request: what the node needs to open the session in
/// its repository (platform plan 05: "a new session takes its repository on
/// the wire").
pub fn new_session_request(
    repo: Option<&str>,
    branch: Option<&str>,
    agent: Option<&str>,
    prompt: Option<&str>,
) -> serde_json::Value {
    let mut req = serde_json::json!({ "t": "sessions.new", "id": uuid::Uuid::new_v4().to_string() });
    for (k, v) in [("repo", repo), ("branch", branch), ("agent", agent), ("prompt", prompt)] {
        if let Some(v) = v.map(str::trim).filter(|v| !v.is_empty()) {
            req[k] = serde_json::Value::String(v.to_owned());
        }
    }
    req
}

/// Start a session on the local node and say its id.
///
/// First `sessions.new {repo, branch, agent, prompt}` on `/control`, which
/// answers `{id, machine, repo, branch}`. A node without it refuses (or
/// answers no id); then the old way: the node starts one for
/// `GET /events?session=new` without naming it, so the id is the one
/// `sessions.list` gained (the newest, if two people started one at once),
/// and the stream is closed again (a session outlives its clients).
#[tauri::command]
pub async fn harness_session_new(
    base: String,
    token: Option<String>,
    repo: Option<String>,
    branch: Option<String>,
    agent: Option<String>,
    prompt: Option<String>,
) -> Result<NewSession, String> {
    let base = loopback_base(&base)?;
    let req = new_session_request(repo.as_deref(), branch.as_deref(), agent.as_deref(), prompt.as_deref());
    match control(&base, token.as_deref(), &req).await {
        Ok(answer) => {
            if let Some(made) = parse_new_session(&answer) {
                let prompted = prompt.as_deref().is_some_and(|p| !p.trim().is_empty());
                return Ok(NewSession { prompted, ..made });
            }
        }
        // A node that knows `sessions.new` and refused it (a repository git
        // cannot make a worktree of, say) says why; the fallback would start
        // a bare session in the node's own workspace instead, silently.
        Err(why) if !node_lacks_sessions_new(&why) => {
            return Err(format!("the node did not start the session: {}", why.trim_start_matches("POST /control: ")));
        }
        Err(_) => {}
    }
    let before: Vec<String> = session_ids(&base, token.as_deref())
        .await?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let resp = with_token(
        client()?.get(format!("{base}/events?session=new")),
        token.as_deref(),
    )
    .send()
    .await
    .map_err(|e| format!("GET /events?session=new: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let why = resp.text().await.unwrap_or_default();
        return Err(format!(
            "the node did not start a session: {status} {}",
            why.trim()
        ));
    }
    let after = session_ids(&base, token.as_deref()).await;
    drop(resp);
    let id = newest_added(&before, &after?)
        .ok_or("the node started a session but `sessions.list` does not name it")?;
    // The old way cannot take the repository: the node opens in its own.
    Ok(NewSession { id, machine: None, repo: None, branch: None, prompted: false })
}

/// Whether a `POST /control` failure means the node is too old to know
/// `sessions.new` (it names the request an unknown variant, or has no
/// `/control` at all): only then is the list-diff fallback the right answer.
pub fn node_lacks_sessions_new(why: &str) -> bool {
    why.contains("unknown variant `sessions.new`")
        || why.starts_with("POST /control: 404")
        || why.starts_with("POST /control: 405")
}

/// A path inside a workspace, as the session's live changes name it: relative,
/// never climbing out (`..`), never absolute.
pub fn workspace_rel(path: &str) -> Result<String, String> {
    let p = path.trim().replace('\\', "/");
    let bad = p.is_empty()
        || p.starts_with('/')
        || p.contains(':')
        || p.split('/').any(|c| c == "..");
    if bad {
        return Err(format!("`{path}` is not a path inside the session's workspace"));
    }
    Ok(p)
}

/// Refuse a workspace path any part of which is a symlink (or a junction):
/// the diff reads only what is really inside the workspace (security review
/// I6). A part that does not exist (a deleted file) ends the walk.
pub fn no_symlink_in(ws: &Path, rel: &str) -> Result<(), String> {
    let mut at = ws.to_path_buf();
    for part in rel.split('/').filter(|c| !c.is_empty() && *c != ".") {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!("`{rel}` goes through a symlink; open it from where it points instead"));
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(())
}

/// The working-tree diff of one file of a local session's workspace against
/// its HEAD (old and new text, as `agent_diff` answers): what the changes
/// review draws for a file the conversation holds no edit of.
#[tauri::command]
pub async fn harness_file_diff(
    workspace: String,
    path: String,
) -> Result<crate::git::service::FileDiff, String> {
    let rel = workspace_rel(&path)?;
    let ws = PathBuf::from(&workspace);
    if !ws.is_dir() {
        return Err(format!("`{workspace}` is not a directory on this machine"));
    }
    no_symlink_in(&ws, &rel)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut d = crate::git::service::GitService::new().file_diff(&ws, &rel, None);
        // The old side is the index, as the node's live changes (the +/- counts) and Cloud's read
        // compare: HEAD would show a staged-new file as all added, a committed one as unchanged.
        if let Some(old) = crate::git::gix_backend::index_text(&ws, &rel) {
            d.old = old;
        }
        d
    })
    .await
    .map_err(|e| format!("join: {e}"))
}

/// The id in `after` that `before` lacks; the newest when several.
pub fn newest_added(before: &[String], after: &[(String, u64)]) -> Option<String> {
    after
        .iter()
        .filter(|(id, _)| !before.contains(id))
        .max_by_key(|(_, started)| *started)
        .map(|(id, _)| id.clone())
}

#[cfg(test)]
mod tests {
    #[test]
    fn control_error_carries_the_nodes_code() {
        assert_eq!(
            super::control_error(422, Some("no_remote"), " the repository has none \n"),
            "POST /control: 422 no_remote: the repository has none"
        );
        assert_eq!(super::control_error(500, None, "boom"), "POST /control: 500 boom");
        assert_eq!(super::control_error(400, Some(""), "x"), "POST /control: 400 x");
    }

    use super::*;

    #[test]
    fn the_events_reply_names_the_connection() {
        let mut h = reqwest::header::HeaderMap::new();
        assert_eq!(conn_of(&h), None, "a node too old to say");
        h.insert("x-orrery-conn", "7".parse().unwrap());
        assert_eq!(conn_of(&h), Some(7));
        h.insert("x-orrery-conn", "seven".parse().unwrap());
        assert_eq!(conn_of(&h), None);
    }

    #[test]
    fn loopback_only() {
        assert_eq!(
            loopback_base("http://127.0.0.1:7420/").unwrap(),
            "http://127.0.0.1:7420"
        );
        assert!(loopback_base("http://localhost:1").is_ok());
        assert!(loopback_base("http://[::1]:1").is_ok());
        let far = loopback_base("http://10.0.0.2:7420").unwrap_err();
        assert!(far.contains("relay"), "{far}");
        assert!(loopback_base("https://127.0.0.1:1").is_err());
        assert!(loopback_base("file:///etc/passwd").is_err());
    }

    #[test]
    fn sse_blocks_split_and_keep_the_rest() {
        let mut b = String::from("data: {\"seq\":1}\r\n\r\n: ping\n\ndata: {\"seq\":2}\n\ndata: {\"se");
        assert_eq!(
            drain_sse(&mut b),
            vec!["{\"seq\":1}".to_owned(), "{\"seq\":2}".to_owned()]
        );
        assert_eq!(b, "data: {\"se");
        b.push_str("q\":3}\n\n");
        assert_eq!(drain_sse(&mut b), vec!["{\"seq\":3}".to_owned()]);
        assert!(b.is_empty());
    }

    #[test]
    fn the_new_session_is_the_one_added() {
        let before = vec!["a".to_owned()];
        let after = vec![
            ("a".to_owned(), 1),
            ("b".to_owned(), 5),
            ("c".to_owned(), 9),
        ];
        assert_eq!(newest_added(&before, &after).as_deref(), Some("c"));
        assert_eq!(newest_added(&before, &[("a".to_owned(), 1)]), None);
    }

    #[test]
    fn sessions_new_is_asked_with_its_repository_and_read_back() {
        let req = new_session_request(Some("/w/repo"), Some(" "), None, Some("fix it"));
        assert_eq!(req["t"], "sessions.new");
        assert_eq!(req["repo"], "/w/repo");
        assert_eq!(req["prompt"], "fix it");
        assert!(req.get("branch").is_none() && req.get("agent").is_none(), "{req}");
        assert!(req["id"].as_str().is_some_and(|s| !s.is_empty()));

        let made = parse_new_session(&serde_json::json!({"id":"s1","machine":"m","repo":"/w/repo","branch":"main"})).unwrap();
        assert_eq!(made, NewSession { id: "s1".into(), machine: Some("m".into()), repo: Some("/w/repo".into()), branch: Some("main".into()), prompted: false });
        // an older node answers nothing useful: fall back to the list diff
        assert_eq!(parse_new_session(&serde_json::Value::Null), None);
        assert_eq!(parse_new_session(&serde_json::json!({"ok":true})), None);
    }

    #[test]
    fn a_file_diff_stays_inside_the_workspace() {
        assert_eq!(workspace_rel("docs/notes.md").unwrap(), "docs/notes.md");
        assert_eq!(workspace_rel("src\\a.rs").unwrap(), "src/a.rs");
        for bad in ["", "../x", "a/../../x", "/etc/passwd", "C:/Windows/x"] {
            assert!(workspace_rel(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_file_diff_refuses_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::write(ws.join("src/a.rs"), "x").unwrap();
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret"), "s").unwrap();
        assert!(no_symlink_in(&ws, "src/a.rs").is_ok());
        assert!(no_symlink_in(&ws, "src/deleted.rs").is_ok(), "a deleted file still diffs");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&outside, ws.join("link")).is_ok();
        // Windows: a directory symlink needs developer mode; skip when refused.
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(&outside, ws.join("link")).is_ok();
        if made {
            let e = no_symlink_in(&ws, "link/secret").unwrap_err();
            assert!(e.contains("symlink"), "{e}");
        }
    }

    #[test]
    fn only_a_node_that_does_not_know_sessions_new_falls_back() {
        assert!(node_lacks_sessions_new("POST /control: 422 unknown variant `sessions.new`, expected one of `session.create`"));
        assert!(node_lacks_sessions_new("POST /control: 404 "));
        // a refusal from a node that knows the request is the person's to read
        assert!(!node_lacks_sessions_new("POST /control: 422 `git worktree add -q -b agent/x /w HEAD` failed: fatal: '$GIT_DIR' too big"));
        assert!(!node_lacks_sessions_new("POST /control: 422 `/nope` is neither a git URL nor a directory on this machine"));
        assert!(!node_lacks_sessions_new("POST /control: error sending request"));
    }

    #[test]
    fn node_file_reads_what_the_node_writes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("node.json"),
            r#"{"pid":7,"pipe":"pipe:x","http":"http://127.0.0.1:9","fingerprint":"ab","started_ms":1,"version":"0.1.0","workspace":"/w"}"#,
        )
        .unwrap();
        let f = read_node_file(dir.path()).unwrap();
        assert_eq!((f.pid, f.http.as_str()), (7, "http://127.0.0.1:9"));
        assert!(read_node_file(&dir.path().join("nope")).is_none());
    }

    #[test]
    fn harness_home_override_moves_the_node_dir() {
        let prev = std::env::var_os("ORRERY_HARNESS_HOME");
        std::env::set_var("ORRERY_HARNESS_HOME", r"C:\dev\home");
        assert_eq!(
            node_dir().unwrap(),
            PathBuf::from(r"C:\dev\home").join(".orrery").join("node")
        );
        std::env::remove_var("ORRERY_HARNESS_HOME");
        if let Some(h) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            assert_eq!(node_dir().unwrap(), PathBuf::from(h).join(".orrery").join("node"));
        }
        if let Some(p) = prev {
            std::env::set_var("ORRERY_HARNESS_HOME", p);
        }
    }

    #[test]
    fn a_moved_home_keeps_the_persons_git_identity() {
        let prev = std::env::var_os("GIT_CONFIG_GLOBAL");
        std::env::set_var("GIT_CONFIG_GLOBAL", r"C:\me\.gitconfig");
        assert_eq!(real_git_config(), Some(PathBuf::from(r"C:\me\.gitconfig")));
        std::env::remove_var("GIT_CONFIG_GLOBAL");
        if let Some(c) = real_git_config() {
            assert!(c.ends_with(".gitconfig") && c.is_file());
        }
        if let Some(p) = prev {
            std::env::set_var("GIT_CONFIG_GLOBAL", p);
        }
    }

    #[test]
    fn the_installed_app_is_never_the_harness() {
        assert!(is_installed_app(Path::new(
            r"C:\Users\x\AppData\Local\Programs\Orrery\orrery.exe"
        )));
        assert!(is_installed_app(Path::new(
            r"C:\Users\x\AppData\Local\Programs\Orrery\orrery-ade.exe"
        )));
        assert!(!is_installed_app(Path::new(r"C:\Users\x\.cargo\bin\orrery.exe")));
    }

    /// The real thing: `orrery node up` from `ORRERY_HARNESS_BIN`, in a
    /// sandboxed home, on the fixture provider (no paid API). A turn
    /// submitted through `harness_control` comes back on `GET /events`.
    /// `cargo test -p orrery-ade --lib harness -- --ignored`, with
    /// `ORRERY_HARNESS_BIN` naming a harness build.
    #[test]
    #[ignore = "needs a harness `orrery` build in ORRERY_HARNESS_BIN"]
    fn a_real_node_starts_and_runs_a_fixture_turn() {
        let Some(_) = std::env::var_os("ORRERY_HARNESS_BIN") else {
            return;
        };
        let home = tempfile::tempdir().unwrap();
        let ws = tempfile::tempdir().unwrap();
        let stream = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../harness/clients/conformance/streams/text-turn.jsonl");
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
        std::env::set_var("ProgramData", home.path().join("ProgramData"));
        std::env::set_var(
            "ORRERY_HARNESS_ARGS",
            format!(
                "--state-dir {} --provider fixture:{}",
                ws.path().join(".orrery").display(),
                stream.display()
            ),
        );
        tauri::async_runtime::block_on(async {
            let ws_path = ws.path().display().to_string();
            let node = harness_node_ensure(Some(ws_path.clone())).await.unwrap();
            assert!(node.started, "{node:?}");
            assert!(loopback_base(&node.http).is_ok(), "{}", node.http);
            let again = harness_node_ensure(Some(ws_path)).await.unwrap();
            assert!(!again.started, "a running node is reused");

            let id = harness_session_new(node.http.clone(), None, Some(ws.path().display().to_string()), None, None, None).await.unwrap().id;
            let submitted = control(
                &node.http,
                None,
                &serde_json::json!({ "t": "turn.submit", "id": "00000000-0000-4000-8000-000000000001", "session": id, "input": { "text": "hello" } }),
            )
            .await
            .unwrap();
            assert!(submitted.get("turn").is_some(), "{submitted}");

            let mut resp = client()
                .unwrap()
                .get(format!("{}/events?session={id}&since=0", node.http))
                // The whole read is bounded: a stalled stream fails the test, never hangs it.
                .timeout(Duration::from_secs(20))
                .send()
                .await
                .unwrap();
            assert!(resp.status().is_success());
            let mut buffer = String::new();
            let mut types = Vec::new();
            while !types.iter().any(|t: &String| t == "RUN_FINISHED") {
                let Ok(Some(chunk)) = resp.chunk().await else {
                    break;
                };
                buffer.push_str(&String::from_utf8_lossy(&chunk));
                for data in drain_sse(&mut buffer) {
                    let v: serde_json::Value = serde_json::from_str(&data).unwrap();
                    types.push(v["type"].as_str().unwrap_or_default().to_owned());
                }
            }
            let _ = control(&node.http, None, &serde_json::json!({ "t": "node.stop" })).await;
            assert!(types.iter().any(|t| t == "TEXT_MESSAGE_CONTENT"), "{types:?}");
            assert!(types.iter().any(|t| t == "RUN_FINISHED"), "{types:?}");
        });
    }
}
