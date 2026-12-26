//! A fake Hetzner Cloud API for rehearsals: the routes [`crate::provider::Hetzner`]
//! calls, answered in Hetzner's shapes (`{"server": …}`, `{"action": …}`,
//! `{"error": {"code", "message"}}`), so the real client and the real
//! provisioner run unchanged against it.
//!
//! On `POST /servers` it can **boot the user data for real**, which is what a
//! Hetzner VM does with it: cloud-init reads it as a NoCloud seed at boot.
//! Two backends (`FAKE_HETZNER_BOOT`):
//!
//! - `docker:<image>`: a container of an Ubuntu 24.04 systemd + cloud-init
//!   image (`docs/stack-walkthrough.md` "Instance join on Ubuntu"); its disk is
//!   two Docker volumes.
//! - `wsl:<distro>`: a systemd-nspawn machine of Ubuntu's 24.04 cloud image
//!   inside a **throwaway** WSL distro, in its own network namespace (every
//!   WSL2 distro shares one, so cloud-init's ufw and Docker rules must not run
//!   in the distro itself); [`WSL_SCRIPT`] does the work
//!   (`docs/stack-walkthrough.md` "Instance rehearsal on WSL").
//!
//! Power actions stop and start the server; a delete removes it and its disk.
//! Without a backend a server is `running` at once (in-process tests).
//!
//! Dev only: `orrery-cloud` serves it when `CLOUD_PROVIDER=fake-hetzner` and
//! `CLOUD_DEV=1` (`main.rs`), and points its Hetzner client at it.
//!
//! | Variable | Meaning |
//! |---|---|
//! | `FAKE_HETZNER_BIND` | where it listens (default `127.0.0.1:0`, the address is logged) |
//! | `FAKE_HETZNER_BOOT` | `docker:<image>` or `wsl:<distro>` (unset: no boot) |
//! | `FAKE_HETZNER_BOOT_IMAGE` | the same as `FAKE_HETZNER_BOOT=docker:<image>` (older name) |
//! | `FAKE_HETZNER_DIR` | seeds and the call log live here (default: a temp dir) |
//! | `FAKE_HETZNER_HOST_ALIAS` | `127.0.0.1`/`localhost` in the user data become this host (the server's view of the public network, e.g. `host.docker.internal`) |
//! | `FAKE_HETZNER_DOCKER_CONFIG` | a `daemon.json` placed at `/etc/docker/daemon.json` in each server (an insecure local registry) |
//! | `FAKE_HETZNER_LABEL` | a `key=value` label on each server container (teardown; `docker` only) |
//! | `FAKE_HETZNER_CREATE_DELAY_MS` | hold each `POST /servers` this long (a create in flight) |
//! | `FAKE_HETZNER_DETACH_MS` | a deleted server's firewalls stay attached this long (Hetzner's `resource_in_use`) |
//!
//! `GET /_fake/calls` lists every request (method, path, status); `GET
//! /_fake/servers` the servers and firewalls. The real client never calls them.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use serde_json::{Value, json};

/// Hetzner refuses user data over 32 KiB.
pub const USER_DATA_MAX: usize = 32 * 1024;

/// The `wsl:` backend, run as root inside the distro (installed at [`WSL_SCRIPT_PATH`]).
pub const WSL_SCRIPT: &str = include_str!("fake_hetzner_wsl.sh");
/// Where [`WSL_SCRIPT`] is installed inside the distro.
pub const WSL_SCRIPT_PATH: &str = "/usr/local/lib/orrery-fakehz/fakehz.sh";

/// How a created server boots its user data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Boot {
    /// A container of this image (systemd + cloud-init) on the Docker the `docker` CLI reaches.
    Docker(String),
    /// A systemd-nspawn machine inside this throwaway WSL distro ([`WSL_SCRIPT`]).
    Wsl(String),
}

impl Boot {
    /// `FAKE_HETZNER_BOOT` (`docker:<image>` | `wsl:<distro>`), else
    /// `FAKE_HETZNER_BOOT_IMAGE` (a Docker image); neither: no boot.
    pub fn parse(boot: Option<&str>, image: Option<&str>) -> Result<Option<Boot>, String> {
        match boot.map(str::trim).filter(|b| !b.is_empty()) {
            Some(b) => match b.split_once(':') {
                Some(("docker", i)) if !i.is_empty() => Ok(Some(Boot::Docker(i.into()))),
                Some(("wsl", d)) if !d.is_empty() => Ok(Some(Boot::Wsl(d.into()))),
                _ => Err(format!(
                    "FAKE_HETZNER_BOOT={b}: write docker:<image> or wsl:<distro> (e.g. wsl:orrery-rehearsal)"
                )),
            },
            None => Ok(image
                .map(str::trim)
                .filter(|i| !i.is_empty())
                .map(|i| Boot::Docker(i.into()))),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct FakeConfig {
    /// The bearer every call must carry.
    pub token: String,
    pub boot: Option<Boot>,
    pub dir: PathBuf,
    pub host_alias: Option<String>,
    pub docker_config: Option<PathBuf>,
    pub label: Option<String>,
    pub create_delay: Duration,
    pub detach_after: Duration,
}

impl FakeConfig {
    /// From `FAKE_HETZNER_*` (see the module docs); a malformed `FAKE_HETZNER_BOOT` is refused.
    pub fn from_env(token: String) -> Result<Self, String> {
        let var = |n: &str| std::env::var(n).ok().filter(|v| !v.trim().is_empty());
        let ms = |n: &str, d: u64| {
            var(n)
                .and_then(|v| v.parse().ok())
                .map(Duration::from_millis)
                .unwrap_or(Duration::from_millis(d))
        };
        Ok(Self {
            token,
            boot: Boot::parse(
                var("FAKE_HETZNER_BOOT").as_deref(),
                var("FAKE_HETZNER_BOOT_IMAGE").as_deref(),
            )?,
            dir: var("FAKE_HETZNER_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("orrery-fake-hetzner")),
            host_alias: var("FAKE_HETZNER_HOST_ALIAS"),
            docker_config: var("FAKE_HETZNER_DOCKER_CONFIG").map(PathBuf::from),
            label: var("FAKE_HETZNER_LABEL"),
            create_delay: ms("FAKE_HETZNER_CREATE_DELAY_MS", 0),
            detach_after: ms("FAKE_HETZNER_DETACH_MS", 2000),
        })
    }
}

#[derive(Clone, Debug)]
struct Server {
    id: i64,
    name: String,
    status: String,
    server_type: String,
    location: String,
    image: String,
    labels: Value,
    firewalls: Vec<i64>,
    ipv4: String,
    created: String,
    container: Option<String>,
}

#[derive(Clone, Debug)]
struct Firewall {
    id: i64,
    name: String,
    labels: Value,
    rules: Value,
    /// Servers it is applied to (a deleted server lets go after `detach_after`).
    applied_to: Vec<i64>,
}

#[derive(Default)]
struct World {
    next: i64,
    servers: BTreeMap<i64, Server>,
    firewalls: BTreeMap<i64, Firewall>,
    calls: Vec<Value>,
}

#[derive(Clone)]
pub struct FakeHetzner {
    cfg: Arc<FakeConfig>,
    world: Arc<Mutex<World>>,
}

type Answer = (StatusCode, Json<Value>);

fn err(status: StatusCode, code: &str, message: impl Into<String>) -> Answer {
    (
        status,
        Json(json!({ "error": { "code": code, "message": message.into(), "details": {} } })),
    )
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

impl FakeHetzner {
    pub fn new(cfg: FakeConfig) -> Self {
        Self {
            cfg: Arc::new(cfg),
            world: Arc::new(Mutex::new(World {
                next: 4_200_000,
                ..World::default()
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, World> {
        self.world.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn next_id(&self) -> i64 {
        let mut w = self.lock();
        w.next += 1;
        w.next
    }

    fn action(&self, command: &str, server: i64) -> Value {
        json!({
            "id": self.next_id(), "command": command, "status": "running", "progress": 0,
            "started": now_iso(), "finished": null, "error": null,
            "resources": [{ "id": server, "type": "server" }],
        })
    }

    /// The API: Hetzner's routes, then the fake's own two under `/_fake`.
    pub fn router(self) -> Router {
        let api = Router::new()
            .route("/servers", post(create_server).get(list_servers))
            .route("/servers/:id", get(get_server).delete(delete_server))
            .route("/servers/:id/actions/:action", post(server_action))
            .route("/firewalls", post(create_firewall).get(list_firewalls))
            .route("/firewalls/:id", delete(delete_firewall))
            .route("/firewalls/:id/actions/set_rules", post(set_rules))
            .route_layer(middleware::from_fn_with_state(self.clone(), auth));
        Router::new()
            .merge(api)
            .route("/_fake/calls", get(calls))
            .route("/_fake/servers", get(servers))
            .layer(middleware::from_fn_with_state(self.clone(), record))
            .with_state(self)
    }

    /// Serve on `bind`; returns the base URL the client should use.
    pub async fn serve(self, bind: &str) -> Result<String, String> {
        let listener = tokio::net::TcpListener::bind(bind)
            .await
            .map_err(|e| format!("fake hetzner: bind {bind}: {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let app = self.router();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok(format!("http://{addr}"))
    }

    fn server_json(&self, s: &Server) -> Value {
        json!({
            "id": s.id, "name": s.name, "status": s.status, "created": s.created,
            "public_net": {
                "ipv4": { "id": s.id, "ip": s.ipv4, "blocked": false, "dns_ptr": format!("static.{}.clients.your-server.de", s.ipv4) },
                "ipv6": null,
                "firewalls": s.firewalls.iter().map(|f| json!({ "id": f, "status": "applied" })).collect::<Vec<_>>(),
            },
            "server_type": { "name": s.server_type },
            // At the top since 2025-12; the object it used to be in went in 2026-07.
            "location": { "name": s.location },
            "image": { "name": s.image, "type": "system" },
            "labels": s.labels,
            "private_net": [],
            "fake": { "container": s.container, "boot": match &self.cfg.boot {
                Some(Boot::Docker(i)) => format!("docker:{i}"),
                Some(Boot::Wsl(d)) => format!("wsl:{d}"),
                None => String::new(),
            } },
        })
    }

    fn rewrite(&self, user_data: &str) -> String {
        match &self.cfg.host_alias {
            Some(h) => user_data
                .replace("//127.0.0.1:", &format!("//{h}:"))
                .replace("//localhost:", &format!("//{h}:")),
            None => user_data.to_string(),
        }
    }

    /// Boot server `id`: the NoCloud seed under `<dir>/server-<id>/seed`, then
    /// the backend. Returns the container's (or machine's) name.
    async fn boot(&self, id: i64, user_data: &str) -> Result<String, String> {
        let seed = self.cfg.dir.join(format!("server-{id}")).join("seed");
        std::fs::create_dir_all(&seed).map_err(|e| format!("{}: {e}", seed.display()))?;
        std::fs::write(seed.join("user-data"), self.rewrite(user_data))
            .map_err(|e| e.to_string())?;
        std::fs::write(
            seed.join("meta-data"),
            format!("instance-id: i-{id}\nlocal-hostname: fake-{id}\n"),
        )
        .map_err(|e| e.to_string())?;
        match self.cfg.boot.clone() {
            Some(Boot::Docker(image)) => self.boot_docker(id, &image, &seed).await,
            Some(Boot::Wsl(distro)) => {
                if let Some(d) = &self.cfg.docker_config {
                    std::fs::copy(d, seed.join("daemon.json"))
                        .map_err(|e| format!("{}: {e}", d.display()))?;
                }
                let seed = seed.display().to_string();
                let out = wsl(&distro, &["create", &id.to_string(), &seed]).await?;
                Ok(out.lines().last().unwrap_or_default().trim().to_string())
            }
            None => Err("no boot backend".into()),
        }
    }

    /// The server container: systemd as PID 1, cloud-init reading the seed.
    async fn boot_docker(
        &self,
        id: i64,
        image: &str,
        seed: &std::path::Path,
    ) -> Result<String, String> {
        let name = format!("orrery-fakehz-{id}");
        let mut args: Vec<String> = [
            "run",
            "-d",
            "--privileged",
            "--cgroupns=host",
            "--tmpfs",
            "/run",
            "--tmpfs",
            "/run/lock",
            "-v",
            "/sys/fs/cgroup:/sys/fs/cgroup:rw",
            // The server's disk: Docker's storage on a volume (overlay2 on
            // ext4), kept across power off/on, removed with the server.
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        args.extend([
            "-v".into(),
            format!("{name}-docker:/var/lib/docker"),
            "-v".into(),
            format!("{name}-containerd:/var/lib/containerd"),
            "-v".into(),
            format!("{}:/var/lib/cloud/seed/nocloud:ro", seed.display()),
            "--hostname".into(),
            format!("fake-{id}"),
            "--label".into(),
            format!("orrery.fake-hetzner.server={id}"),
            "--name".into(),
            name.clone(),
        ]);
        if let Some(l) = &self.cfg.label {
            args.extend(["--label".into(), l.clone()]);
        }
        if let Some(d) = &self.cfg.docker_config {
            args.extend([
                "-v".into(),
                format!("{}:/etc/docker/daemon.json:ro", d.display()),
            ]);
        }
        args.push(image.to_string());
        docker(&args).await.map(|_| name)
    }
}

/// `wsl -d <distro> -u root --exec bash <WSL_SCRIPT_PATH> <args>` (no shell
/// between: a Windows path keeps its backslashes), the script
/// (re)installed first; carriage returns are dropped (a Windows checkout may
/// have them).
async fn wsl(distro: &str, args: &[&str]) -> Result<String, String> {
    use tokio::io::AsyncWriteExt;
    let dir = WSL_SCRIPT_PATH.rsplit_once('/').map_or("/", |(d, _)| d);
    let mut install = tokio::process::Command::new("wsl.exe")
        .args(["-d", distro, "-u", "root", "--exec", "sh", "-c"])
        .arg(format!("mkdir -p {dir} && tr -d '\\r' > {WSL_SCRIPT_PATH}"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("wsl.exe: {e}"))?;
    if let Some(mut stdin) = install.stdin.take() {
        stdin
            .write_all(WSL_SCRIPT.as_bytes())
            .await
            .map_err(|e| format!("wsl.exe: {e}"))?;
    }
    let out = install
        .wait_with_output()
        .await
        .map_err(|e| format!("wsl.exe: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "wsl -d {distro}: installing the boot script: {}",
            text(&out.stderr)
        ));
    }
    let out = tokio::process::Command::new("wsl.exe")
        .args([
            "-d",
            distro,
            "-u",
            "root",
            "--exec",
            "bash",
            WSL_SCRIPT_PATH,
        ])
        .args(args)
        .output()
        .await
        .map_err(|e| format!("wsl.exe: {e}"))?;
    if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        Err(format!(
            "wsl -d {distro} {}: {} {}",
            args.first().copied().unwrap_or(""),
            text(&out.stderr),
            text(&out.stdout)
        ))
    }
}

/// A process's output, trimmed; wsl.exe's own messages are UTF-16.
fn text(b: &[u8]) -> String {
    let zeros = b.iter().skip(1).step_by(2).filter(|x| **x == 0).count();
    let s = if b.len() >= 2 && b.len() % 2 == 0 && zeros * 2 >= b.len() / 2 {
        let units: Vec<u16> = b
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(b).into_owned()
    };
    s.trim().to_string()
}

async fn docker(args: &[String]) -> Result<String, String> {
    let out = tokio::process::Command::new("docker")
        .args(args)
        .env("MSYS_NO_PATHCONV", "1")
        .output()
        .await
        .map_err(|e| format!("docker: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!(
            "docker {}: {}",
            args.first().map(String::as_str).unwrap_or(""),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

async fn auth(
    State(f): State<FakeHetzner>,
    headers: HeaderMap,
    req: Request,
    next: Next,
) -> Response {
    let want = format!("Bearer {}", f.cfg.token);
    if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some(want.as_str()) {
        return err(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "unable to authenticate",
        )
        .into_response();
    }
    next.run(req).await
}

async fn record(State(f): State<FakeHetzner>, req: Request, next: Next) -> Response {
    let (method, path) = (req.method().to_string(), req.uri().path().to_string());
    let resp = next.run(req).await;
    if !path.starts_with("/_fake") {
        f.lock().calls.push(json!({
            "method": method, "path": path, "status": resp.status().as_u16(), "at": now_iso(),
        }));
    }
    resp
}

async fn calls(State(f): State<FakeHetzner>) -> Json<Value> {
    Json(json!({ "calls": f.lock().calls }))
}

async fn servers(State(f): State<FakeHetzner>) -> Json<Value> {
    let w = f.lock();
    let servers: Vec<Value> = w.servers.values().map(|s| f.server_json(s)).collect();
    let firewalls: Vec<Value> = w
        .firewalls
        .values()
        .map(|fw| json!({ "id": fw.id, "name": fw.name, "rules": fw.rules, "applied_to": fw.applied_to }))
        .collect();
    Json(json!({ "servers": servers, "firewalls": firewalls }))
}

/// Hetzner's `label_selector`: `key` (has it) and `key=value` terms, comma-separated.
fn selected(labels: &Value, selector: Option<&String>) -> bool {
    selector.is_none_or(|sel| {
        sel.split(',')
            .filter(|t| !t.is_empty())
            .all(|t| match t.split_once('=') {
                Some((k, v)) => labels[k].as_str() == Some(v),
                None => !labels[t].is_null(),
            })
    })
}

/// One page holds everything here; the client still reads `next_page`.
fn page(key: &str, items: Vec<Value>) -> Answer {
    (
        StatusCode::OK,
        Json(json!({ key: items, "meta": { "pagination": { "page": 1, "next_page": null } } })),
    )
}

async fn list_servers(
    State(f): State<FakeHetzner>,
    Query(q): Query<BTreeMap<String, String>>,
) -> Answer {
    let w = f.lock();
    let items = w
        .servers
        .values()
        .filter(|s| selected(&s.labels, q.get("label_selector")))
        .map(|s| f.server_json(s))
        .collect();
    page("servers", items)
}

async fn list_firewalls(
    State(f): State<FakeHetzner>,
    Query(q): Query<BTreeMap<String, String>>,
) -> Answer {
    let w = f.lock();
    let items = w
        .firewalls
        .values()
        .filter(|fw| selected(&fw.labels, q.get("label_selector")))
        .map(|fw| json!({ "id": fw.id, "name": fw.name, "labels": fw.labels, "rules": fw.rules }))
        .collect();
    page("firewalls", items)
}

async fn create_server(State(f): State<FakeHetzner>, Json(b): Json<Value>) -> Answer {
    let s = |k: &str| b[k].as_str().map(str::to_string);
    let (Some(name), Some(server_type), Some(image)) = (s("name"), s("server_type"), s("image"))
    else {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_input",
            "name, server_type and image are required",
        );
    };
    let user_data = s("user_data").unwrap_or_default();
    if user_data.len() > USER_DATA_MAX {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_input",
            "user_data must be at most 32 KiB",
        );
    }
    let firewalls: Vec<i64> = b["firewalls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["firewall"].as_i64())
        .collect();
    {
        let w = f.lock();
        if w.servers.values().any(|x| x.name == name) {
            return err(
                StatusCode::CONFLICT,
                "uniqueness_error",
                format!("server name {name} is already used"),
            );
        }
        if let Some(missing) = firewalls.iter().find(|id| !w.firewalls.contains_key(id)) {
            return err(
                StatusCode::NOT_FOUND,
                "not_found",
                format!("firewall with ID {missing} not found"),
            );
        }
    }
    if !f.cfg.create_delay.is_zero() {
        tokio::time::sleep(f.cfg.create_delay).await;
    }
    let id = f.next_id();
    let server = Server {
        id,
        name,
        status: if f.cfg.boot.is_some() {
            "initializing"
        } else {
            "running"
        }
        .into(),
        server_type,
        location: s("location").unwrap_or_else(|| "fsn1".into()),
        image,
        labels: b["labels"].clone(),
        firewalls: firewalls.clone(),
        ipv4: format!("198.51.100.{}", id % 250 + 1),
        created: now_iso(),
        container: None,
    };
    {
        let mut w = f.lock();
        for fw in &firewalls {
            if let Some(x) = w.firewalls.get_mut(fw) {
                x.applied_to.push(id);
            }
        }
        w.servers.insert(id, server.clone());
    }
    if f.cfg.boot.is_some() {
        let f2 = f.clone();
        tokio::spawn(async move {
            let booted = f2.boot(id, &user_data).await;
            let mut w = f2.lock();
            if let Some(s) = w.servers.get_mut(&id) {
                match booted {
                    Ok(c) => {
                        tracing::info!(server = id, container = %c, "fake hetzner: server booted");
                        s.container = Some(c);
                        s.status = "running".into();
                    }
                    Err(e) => {
                        tracing::error!(server = id, error = %e, "fake hetzner: boot failed");
                        s.status = "off".into();
                    }
                }
            }
        });
    }
    let action = f.action("create_server", id);
    (
        StatusCode::CREATED,
        Json(
            json!({ "server": f.server_json(&server), "action": action, "next_actions": [], "root_password": null }),
        ),
    )
}

fn parse_id(id: &str) -> Result<i64, Answer> {
    id.parse().map_err(|_| {
        err(
            StatusCode::BAD_REQUEST,
            "invalid_input",
            format!("invalid id {id}"),
        )
    })
}

async fn get_server(State(f): State<FakeHetzner>, Path(id): Path<String>) -> Answer {
    let id = match parse_id(&id) {
        Ok(i) => i,
        Err(e) => return e,
    };
    match f.lock().servers.get(&id) {
        Some(s) => (StatusCode::OK, Json(json!({ "server": f.server_json(s) }))),
        None => err(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("server with ID {id} not found"),
        ),
    }
}

async fn server_action(
    State(f): State<FakeHetzner>,
    Path((id, action)): Path<(String, String)>,
) -> Answer {
    let id = match parse_id(&id) {
        Ok(i) => i,
        Err(e) => return e,
    };
    let (status, docker_cmd) = match action.as_str() {
        "shutdown" | "poweroff" => ("off", "stop"),
        "poweron" => ("running", "start"),
        "reboot" | "reset" => ("running", "restart"),
        other => {
            return err(
                StatusCode::NOT_FOUND,
                "not_found",
                format!("unknown action {other}"),
            );
        }
    };
    let container = match f.lock().servers.get(&id) {
        Some(s) => s.container.clone(),
        None => {
            return err(
                StatusCode::NOT_FOUND,
                "not_found",
                format!("server with ID {id} not found"),
            );
        }
    };
    match (container, f.cfg.boot.clone()) {
        // Hetzner answers with a running action and the server gets there
        // later: a machine's clean shutdown takes seconds, a boot more.
        (Some(_), Some(Boot::Wsl(distro))) => {
            let step = match docker_cmd {
                "stop" => "off",
                "start" => "on",
                _ => "reboot",
            };
            if let Some(s) = f.lock().servers.get_mut(&id) {
                s.status = if step == "off" {
                    "stopping"
                } else {
                    "starting"
                }
                .into();
            }
            let f2 = f.clone();
            tokio::spawn(async move {
                let done = wsl(&distro, &["power", &id.to_string(), step]).await;
                if let Err(e) = &done {
                    tracing::error!(server = id, error = %e, "fake hetzner: power {step} failed");
                }
                if let Some(s) = f2.lock().servers.get_mut(&id) {
                    s.status = match (&done, step) {
                        (Ok(_), "off") => "off",
                        (Ok(_), _) => "running",
                        (Err(_), _) => "unknown",
                    }
                    .into();
                }
            });
        }
        (Some(c), _) => {
            if let Err(e) = docker(&[docker_cmd.to_string(), c]).await {
                return err(StatusCode::INTERNAL_SERVER_ERROR, "server_error", e);
            }
            if let Some(s) = f.lock().servers.get_mut(&id) {
                s.status = status.into();
            }
        }
        (None, _) => {
            if let Some(s) = f.lock().servers.get_mut(&id) {
                s.status = status.into();
            }
        }
    }
    (
        StatusCode::CREATED,
        Json(json!({ "action": f.action(&action, id) })),
    )
}

async fn delete_server(State(f): State<FakeHetzner>, Path(id): Path<String>) -> Answer {
    let id = match parse_id(&id) {
        Ok(i) => i,
        Err(e) => return e,
    };
    let Some(s) = f.lock().servers.remove(&id) else {
        return err(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("server with ID {id} not found"),
        );
    };
    if let (Some(_), Some(Boot::Wsl(distro))) = (&s.container, f.cfg.boot.clone()) {
        // The machine and its disk go after the answer, as Hetzner's do.
        tokio::spawn(async move {
            if let Err(e) = wsl(&distro, &["delete", &id.to_string()]).await {
                tracing::error!(server = id, error = %e, "fake hetzner: delete failed");
            }
        });
    } else if let Some(c) = &s.container {
        let _ = docker(&["rm".into(), "-f".into(), "-v".into(), c.clone()]).await;
        let _ = docker(&[
            "volume".into(),
            "rm".into(),
            format!("{c}-docker"),
            format!("{c}-containerd"),
        ])
        .await;
    }
    // Hetzner detaches the firewalls once the server is gone, not at once.
    let f2 = f.clone();
    tokio::spawn(async move {
        tokio::time::sleep(f2.cfg.detach_after).await;
        for fw in f2.lock().firewalls.values_mut() {
            fw.applied_to.retain(|x| *x != id);
        }
    });
    (
        StatusCode::OK,
        Json(json!({ "action": f.action("delete_server", id) })),
    )
}

async fn create_firewall(State(f): State<FakeHetzner>, Json(b): Json<Value>) -> Answer {
    let Some(name) = b["name"].as_str().map(str::to_string) else {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_input",
            "name is required",
        );
    };
    if f.lock().firewalls.values().any(|x| x.name == name) {
        return err(
            StatusCode::CONFLICT,
            "uniqueness_error",
            format!("firewall name {name} is already used"),
        );
    }
    let rules = if b["rules"].is_array() {
        b["rules"].clone()
    } else {
        json!([])
    };
    if let Err(e) = check_rules(&rules) {
        return e;
    }
    let id = f.next_id();
    let fw = Firewall {
        id,
        name,
        labels: b["labels"].clone(),
        rules,
        applied_to: vec![],
    };
    let out = json!({ "id": fw.id, "name": fw.name, "labels": fw.labels, "rules": fw.rules, "applied_to": [] });
    f.lock().firewalls.insert(id, fw);
    (
        StatusCode::CREATED,
        Json(json!({ "firewall": out, "actions": [] })),
    )
}

/// Hetzner's rule shape: `direction`, `protocol`, a `port` for tcp/udp, `source_ips` inbound.
fn check_rules(rules: &Value) -> Result<(), Answer> {
    for r in rules.as_array().into_iter().flatten() {
        let ok = matches!(r["direction"].as_str(), Some("in" | "out"))
            && matches!(
                r["protocol"].as_str(),
                Some("tcp" | "udp" | "icmp" | "esp" | "gre")
            )
            && (!matches!(r["protocol"].as_str(), Some("tcp" | "udp")) || r["port"].is_string())
            && (r["direction"] != "in" || r["source_ips"].is_array());
        if !ok {
            return Err(err(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_input",
                format!("invalid firewall rule {r}"),
            ));
        }
    }
    Ok(())
}

async fn set_rules(
    State(f): State<FakeHetzner>,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> Answer {
    let id = match parse_id(&id) {
        Ok(i) => i,
        Err(e) => return e,
    };
    if let Err(e) = check_rules(&b["rules"]) {
        return e;
    }
    match f.lock().firewalls.get_mut(&id) {
        Some(fw) => fw.rules = b["rules"].clone(),
        None => {
            return err(
                StatusCode::NOT_FOUND,
                "not_found",
                format!("firewall with ID {id} not found"),
            );
        }
    }
    (StatusCode::CREATED, Json(json!({ "actions": [] })))
}

async fn delete_firewall(State(f): State<FakeHetzner>, Path(id): Path<String>) -> Response {
    let id = match parse_id(&id) {
        Ok(i) => i,
        Err(e) => return e.into_response(),
    };
    let mut w = f.lock();
    match w.firewalls.get(&id) {
        None => err(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("firewall with ID {id} not found"),
        )
        .into_response(),
        Some(fw) if !fw.applied_to.is_empty() => err(
            StatusCode::CONFLICT,
            "resource_in_use",
            format!("firewall with ID {id} is still in use"),
        )
        .into_response(),
        Some(_) => {
            w.firewalls.remove(&id);
            StatusCode::NO_CONTENT.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_backend_from_the_environment() {
        assert_eq!(Boot::parse(None, None), Ok(None));
        assert_eq!(Boot::parse(Some(" "), Some("")), Ok(None));
        assert_eq!(
            Boot::parse(None, Some("orrery-ubu-cloudinit:24.04")),
            Ok(Some(Boot::Docker("orrery-ubu-cloudinit:24.04".into())))
        );
        assert_eq!(
            Boot::parse(Some("wsl:orrery-rehearsal"), Some("ignored:1")),
            Ok(Some(Boot::Wsl("orrery-rehearsal".into())))
        );
        assert_eq!(
            Boot::parse(Some("docker:img:1"), None),
            Ok(Some(Boot::Docker("img:1".into())))
        );
        for bad in ["wsl:", "docker:", "orrery-rehearsal", "vm:x"] {
            let e = Boot::parse(Some(bad), None).expect_err(bad);
            assert!(e.contains("wsl:<distro>") && e.contains(bad), "{e}");
        }
    }

    /// Hetzner's server as its API answers it since July 2026: where it is, is
    /// `location`, and the object that held it before is gone.
    #[test]
    fn a_server_says_its_location_as_hetzner_does_now() {
        let said = FakeHetzner::new(FakeConfig::default()).server_json(&Server {
            id: 1,
            name: "a".into(),
            status: "running".into(),
            server_type: "cx23".into(),
            location: "fsn1".into(),
            image: "ubuntu-24.04".into(),
            labels: json!({}),
            firewalls: vec![],
            ipv4: "192.0.2.1".into(),
            created: now_iso(),
            container: None,
        });
        assert_eq!(said["location"]["name"], "fsn1");
        assert!(said.get("datacenter").is_none(), "{said}");
    }

    #[test]
    fn wsl_output_is_read_as_utf16_or_utf8() {
        let utf16: Vec<u8> = "There is no distribution with the supplied name.\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(
            text(&utf16),
            "There is no distribution with the supplied name."
        );
        assert_eq!(text(b"fake-4200001\n"), "fake-4200001");
    }

    /// The `wsl:` backend's script: every command the fake calls exists, and
    /// a server never boots in the distro's own (shared) network namespace.
    #[test]
    fn the_wsl_script_has_what_the_fake_calls_and_isolates_servers() {
        for cmd in [
            "create)",
            "power)",
            "delete)",
            "delete-all)",
            "exec)",
            "state)",
        ] {
            assert!(WSL_SCRIPT.contains(cmd), "{cmd}");
        }
        assert!(WSL_SCRIPT.contains("VirtualEthernet=yes"));
        assert!(WSL_SCRIPT.contains("PrivateUsers=no"));
        assert!(!WSL_SCRIPT.contains("cloud-init init"));
    }

    /// A server whose distro cannot be reached is `off`, with the reason logged, not hung.
    #[tokio::test]
    async fn a_wsl_boot_that_fails_leaves_the_server_off() {
        let dir = std::env::temp_dir().join(format!("fakehz-test-{}", std::process::id()));
        let f = FakeHetzner::new(FakeConfig {
            token: "t".into(),
            boot: Some(Boot::Wsl("orrery-no-such-distro-7f3a".into())),
            dir: dir.clone(),
            ..FakeConfig::default()
        });
        let e = f
            .boot(4_200_001, "#cloud-config\n")
            .await
            .expect_err("no distro");
        assert!(e.contains("wsl"), "{e}");
        assert!(dir.join("server-4200001/seed/user-data").is_file());
        assert!(
            std::fs::read_to_string(dir.join("server-4200001/seed/meta-data"))
                .unwrap()
                .contains("instance-id: i-4200001")
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
