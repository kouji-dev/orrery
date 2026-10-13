//! Cloud providers that create the VPS behind an instance (decision 0005), the
//! size catalog, and the cloud-init that turns a fresh VPS into a node.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- sizes

/// The size catalogue is data ([`crate::sizes`], `CLOUD_SIZES`).
pub use crate::sizes::{Size, catalogue as sizes, find_size};

pub const REGIONS: &[&str] = &["fsn1", "nbg1", "hel1"];

// ---------------------------------------------------------------- trait

#[derive(Clone, Debug)]
pub struct CreateServer {
    pub name: String,
    pub server_type: String,
    pub location: String,
    pub image: String,
    pub user_data: String,
    pub labels: BTreeMap<String, String>,
    /// Provider firewall ids applied at creation (decision 0008: no inbound).
    pub firewall_ids: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CreateFirewall {
    pub name: String,
    /// Owner SSH (port 22) from anywhere; otherwise no inbound rule at all.
    pub allow_ssh: bool,
    pub labels: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct ServerInfo {
    pub id: String,
    pub ipv4: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerStatus {
    Starting,
    Running,
    Off,
    Other(String),
}

#[async_trait]
pub trait CloudProvider: Send + Sync {
    fn name(&self) -> &'static str;
    async fn create_server(&self, req: CreateServer) -> Result<ServerInfo, String>;
    async fn server_status(&self, id: &str) -> Result<ServerStatus, String>;
    async fn power_off(&self, id: &str) -> Result<(), String>;
    async fn power_on(&self, id: &str) -> Result<(), String>;
    async fn reboot(&self, id: &str) -> Result<(), String>;
    async fn destroy(&self, id: &str) -> Result<(), String>;
    /// A firewall with no inbound rules (or only SSH): returns its id.
    async fn create_firewall(&self, req: CreateFirewall) -> Result<String, String>;
    /// Already gone counts as deleted.
    async fn delete_firewall(&self, id: &str) -> Result<(), String>;
    /// Open (owner SSH) or shut port 22 on an existing firewall.
    async fn set_firewall_ssh(&self, id: &str, allow_ssh: bool) -> Result<(), String>;
}

/// Hetzner firewall rules: none (all inbound refused), or owner SSH only.
pub fn firewall_rules(allow_ssh: bool) -> serde_json::Value {
    if allow_ssh {
        serde_json::json!([{
            "direction": "in",
            "protocol": "tcp",
            "port": "22",
            "source_ips": ["0.0.0.0/0", "::/0"],
            "description": "owner SSH (Orrery Cloud)",
        }])
    } else {
        serde_json::json!([])
    }
}

/// One server an account closure tried to delete, and what the provider said.
#[derive(Clone, Debug)]
pub struct Teardown {
    pub server_id: String,
    pub result: Result<(), String>,
}

/// Account closure: delete every server of the account, one by one, best
/// effort (a failure is logged and returned, the others still go), then the
/// instances' own firewalls in the background, retried while Hetzner still
/// has them attached to a server being deleted.
pub async fn destroy_all_for_account(
    prov: std::sync::Arc<dyn CloudProvider>,
    account_id: &str,
    servers: &[String],
    firewalls: Vec<String>,
    retry: std::time::Duration,
) -> Vec<Teardown> {
    let mut out = Vec::with_capacity(servers.len());
    for sid in servers {
        let result = prov.destroy(sid).await;
        if let Err(e) = &result {
            tracing::error!(account = %account_id, server = %sid, error = %e,
                "account closure: the provider could not delete the server; delete it by hand");
        }
        out.push(Teardown {
            server_id: sid.clone(),
            result,
        });
    }
    if !firewalls.is_empty() {
        let account = account_id.to_string();
        tokio::spawn(async move {
            for fw in firewalls {
                for attempt in 1..=6u32 {
                    match prov.delete_firewall(&fw).await {
                        Ok(()) => break,
                        Err(e) if attempt == 6 => {
                            tracing::error!(account = %account, firewall = %fw, error = %e,
                            "account closure: could not delete the firewall; delete it by hand")
                        }
                        Err(_) => tokio::time::sleep(retry * attempt).await,
                    }
                }
            }
        });
    }
    out
}

// ---------------------------------------------------------------- Hetzner

/// Hetzner Cloud API v1 (<https://docs.hetzner.cloud>).
pub struct Hetzner {
    token: String,
    base: String,
    http: reqwest::Client,
}

impl Hetzner {
    pub fn new(token: String, http: reqwest::Client) -> Self {
        Self::with_base(token, "https://api.hetzner.cloud/v1".into(), http)
    }

    /// Against another base URL (a mock server in tests).
    pub fn with_base(token: String, base: String, http: reqwest::Client) -> Self {
        Self {
            token,
            base: base.trim_end_matches('/').to_string(),
            http,
        }
    }

    async fn action(&self, id: &str, action: &str) -> Result<(), String> {
        let resp = self
            .http
            .post(format!("{}/servers/{id}/actions/{action}", self.base))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| format!("hetzner: {e}"))?;
        Self::check(resp).await.map(|_| ())
    }

    async fn check(resp: reqwest::Response) -> Result<serde_json::Value, String> {
        let status = resp.status();
        let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
        if status.is_success() {
            Ok(body)
        } else {
            let msg = body["error"]["message"].as_str().unwrap_or("no message");
            Err(format!("hetzner {status}: {msg}"))
        }
    }
}

#[async_trait]
impl CloudProvider for Hetzner {
    fn name(&self) -> &'static str {
        "hetzner"
    }

    async fn create_server(&self, req: CreateServer) -> Result<ServerInfo, String> {
        let mut body = serde_json::json!({
            "name": req.name,
            "server_type": req.server_type,
            "location": req.location,
            "image": req.image,
            "user_data": req.user_data,
            "labels": req.labels,
            "start_after_create": true,
        });
        if !req.firewall_ids.is_empty() {
            let fws: Vec<serde_json::Value> = req
                .firewall_ids
                .iter()
                .filter_map(|f| f.parse::<i64>().ok())
                .map(|f| serde_json::json!({ "firewall": f }))
                .collect();
            body["firewalls"] = serde_json::Value::Array(fws);
        }
        let resp = self
            .http
            .post(format!("{}/servers", self.base))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("hetzner: {e}"))?;
        let v = Self::check(resp).await?;
        let id = v["server"]["id"]
            .as_i64()
            .ok_or("hetzner: response had no server id")?;
        let ipv4 = v["server"]["public_net"]["ipv4"]["ip"]
            .as_str()
            .map(str::to_string);
        Ok(ServerInfo {
            id: id.to_string(),
            ipv4,
        })
    }

    async fn server_status(&self, id: &str) -> Result<ServerStatus, String> {
        let resp = self
            .http
            .get(format!("{}/servers/{id}", self.base))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| format!("hetzner: {e}"))?;
        let v = Self::check(resp).await?;
        Ok(match v["server"]["status"].as_str().unwrap_or("unknown") {
            "running" => ServerStatus::Running,
            "initializing" | "starting" => ServerStatus::Starting,
            "off" => ServerStatus::Off,
            other => ServerStatus::Other(other.to_string()),
        })
    }

    async fn power_off(&self, id: &str) -> Result<(), String> {
        self.action(id, "shutdown").await
    }

    async fn power_on(&self, id: &str) -> Result<(), String> {
        self.action(id, "poweron").await
    }

    async fn reboot(&self, id: &str) -> Result<(), String> {
        self.action(id, "reboot").await
    }

    async fn set_firewall_ssh(&self, id: &str, allow_ssh: bool) -> Result<(), String> {
        let resp = self
            .http
            .post(format!("{}/firewalls/{id}/actions/set_rules", self.base))
            .bearer_auth(&self.token)
            .json(&serde_json::json!({ "rules": firewall_rules(allow_ssh) }))
            .send()
            .await
            .map_err(|e| format!("hetzner: {e}"))?;
        Self::check(resp).await.map(|_| ())
    }

    async fn create_firewall(&self, req: CreateFirewall) -> Result<String, String> {
        let rules = firewall_rules(req.allow_ssh);
        let resp = self
            .http
            .post(format!("{}/firewalls", self.base))
            .bearer_auth(&self.token)
            .json(&serde_json::json!({ "name": req.name, "labels": req.labels, "rules": rules }))
            .send()
            .await
            .map_err(|e| format!("hetzner: {e}"))?;
        let v = Self::check(resp).await?;
        v["firewall"]["id"]
            .as_i64()
            .map(|i| i.to_string())
            .ok_or_else(|| "hetzner: response had no firewall id".into())
    }

    async fn delete_firewall(&self, id: &str) -> Result<(), String> {
        let resp = self
            .http
            .delete(format!("{}/firewalls/{id}", self.base))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| format!("hetzner: {e}"))?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(());
        }
        Self::check(resp).await.map(|_| ())
    }

    async fn destroy(&self, id: &str) -> Result<(), String> {
        let resp = self
            .http
            .delete(format!("{}/servers/{id}", self.base))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| format!("hetzner: {e}"))?;
        // Already gone counts as destroyed.
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(());
        }
        Self::check(resp).await.map(|_| ())
    }
}

// ---------------------------------------------------------------- mock

/// Records every request; servers are `Running` at once unless told otherwise.
#[derive(Default)]
pub struct MockProvider {
    pub created: Mutex<Vec<CreateServer>>,
    pub servers: Mutex<HashMap<String, ServerStatus>>,
    pub destroyed: Mutex<Vec<String>>,
    pub firewalls: Mutex<Vec<(String, CreateFirewall)>>,
    pub firewalls_deleted: Mutex<Vec<String>>,
    pub rebooted: Mutex<Vec<String>>,
    pub fail_create: AtomicBool,
    /// Servers stay `Starting` forever (to test the provisioning timeout).
    pub never_running: AtomicBool,
    next: AtomicU64,
}

#[async_trait]
impl CloudProvider for MockProvider {
    fn name(&self) -> &'static str {
        "mock"
    }
    async fn create_server(&self, req: CreateServer) -> Result<ServerInfo, String> {
        if self.fail_create.load(Ordering::SeqCst) {
            return Err("mock: server type unavailable in this location".into());
        }
        let id = (1000 + self.next.fetch_add(1, Ordering::SeqCst)).to_string();
        let status = if self.never_running.load(Ordering::SeqCst) {
            ServerStatus::Starting
        } else {
            ServerStatus::Running
        };
        self.servers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.clone(), status);
        self.created
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(req);
        Ok(ServerInfo {
            id,
            ipv4: Some("203.0.113.10".into()),
        })
    }
    async fn server_status(&self, id: &str) -> Result<ServerStatus, String> {
        self.servers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(id)
            .cloned()
            .ok_or_else(|| "no such server".into())
    }
    async fn power_off(&self, id: &str) -> Result<(), String> {
        self.set(id, ServerStatus::Off)
    }
    async fn power_on(&self, id: &str) -> Result<(), String> {
        self.set(id, ServerStatus::Running)
    }
    async fn reboot(&self, id: &str) -> Result<(), String> {
        self.set(id, ServerStatus::Running)?;
        self.rebooted
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(id.to_string());
        Ok(())
    }
    async fn create_firewall(&self, req: CreateFirewall) -> Result<String, String> {
        let mut fws = self.firewalls.lock().unwrap_or_else(|p| p.into_inner());
        let id = (5000 + fws.len()).to_string();
        fws.push((id.clone(), req));
        Ok(id)
    }
    async fn set_firewall_ssh(&self, id: &str, allow_ssh: bool) -> Result<(), String> {
        let mut fws = self.firewalls.lock().unwrap_or_else(|p| p.into_inner());
        match fws.iter_mut().find(|(i, _)| i == id) {
            Some((_, f)) => {
                f.allow_ssh = allow_ssh;
                Ok(())
            }
            None => Err("no such firewall".into()),
        }
    }
    async fn delete_firewall(&self, id: &str) -> Result<(), String> {
        self.firewalls_deleted
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(id.to_string());
        Ok(())
    }
    async fn destroy(&self, id: &str) -> Result<(), String> {
        self.servers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
        self.destroyed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(id.to_string());
        Ok(())
    }
}

impl MockProvider {
    fn set(&self, id: &str, s: ServerStatus) -> Result<(), String> {
        match self
            .servers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_mut(id)
        {
            Some(v) => {
                *v = s;
                Ok(())
            }
            None => Err("no such server".into()),
        }
    }
}

// ---------------------------------------------------------------- cloud-init

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct CloudInitParams {
    pub instance_id: String,
    pub cloud_url: String,
    pub relay_url: String,
    pub join_token: String,
    pub install_url: String,
    pub image: String,
    /// The owner's SSH public keys (validated lines). Empty: no SSH at all.
    #[serde(default)]
    pub ssh_keys: Vec<String>,
    /// The size name (`cx23`): picks the `[node]` limits written into the
    /// node's `config.toml`. Unknown or empty: the node derives them from
    /// the machine's memory, which gives the same row.
    #[serde(default)]
    pub size: String,
}

/// What a run may spend on an instance (decision 0009 §3–§4), written as
/// harness `[budget]` keys: one run's wall clock, one tool call, dollars.
pub const BUDGET_WALL_CLOCK_MS: u64 = 3_600_000;
pub const BUDGET_TOOL_TIMEOUT_MS: u64 = 600_000;
pub const BUDGET_MAX_USD: u64 = 10;
/// `[node] idle_minutes` / `retain_days` on an instance (decision 0009 §3).
pub const NODE_IDLE_MINUTES: u64 = 15;
pub const NODE_RETAIN_DAYS: u64 = 14;

/// The `config.toml` lines cloud-init writes after `sessions`/`image`,
/// indented for the `content: |` block. Every one is a key: writing it by
/// hand does the same (harness decision 0003).
fn limits_toml(size: Option<&Size>) -> String {
    let mut lines = Vec::new();
    if let Some(z) = size {
        lines.push(format!("max_sessions = {}", z.max_sessions));
        lines.push(format!("reserve_memory = \"{}\"", z.reserve_memory));
    }
    lines.push(format!("idle_minutes = {NODE_IDLE_MINUTES}"));
    lines.push(format!("retain_days = {NODE_RETAIN_DAYS}"));
    lines.push("[budget]".to_string());
    lines.push(format!("wallClockMs = {BUDGET_WALL_CLOCK_MS}"));
    lines.push(format!("toolTimeoutMs = {BUDGET_TOOL_TIMEOUT_MS}"));
    lines.push(format!("maxUsd = {BUDGET_MAX_USD}"));
    lines.iter().map(|l| format!("      {l}\n")).collect()
}

/// `/etc/orrery/docker-user.sh`: session bridges reach the internet, never
/// the instance (decision 0008 §2, `docs/security.md` §2.5). A session
/// bridge's interface is `orr-<11 hex>` (`orrery-runner` `bridge_name`),
/// which `iptables -i orr+` matches. Idempotent: it
/// rebuilds its own two chains and moves their jumps to the top each run.
/// - `ORRERY-FWD` (from `DOCKER-USER`, forwarded traffic): link-local
///   `169.254.0.0/16` (the metadata service, which serves this user data)
///   and another session's bridge are dropped.
/// - `ORRERY-IN` (from `INPUT`, traffic to the host itself): every address
///   of the host — public, private, the Docker gateways — is local, so it
///   lands here and is dropped. Replies to what the host opened (the node's
///   published-port connection to `serve`) pass.
/// - The same two chains in `ip6tables` (security review I5), so turning on
///   Docker IPv6 opens nothing: link-local `fe80::/10` and other session
///   bridges dropped, jumped from `DOCKER-USER` and from `FORWARD` (Docker
///   hooks no IPv6 `DOCKER-USER` when its own ip6tables is off).
///
/// No LOG rule: nothing about a session is written to the kernel log.
pub const DOCKER_USER_SH: &str = r#"#!/bin/sh
# Orrery: session bridges (orr-*) reach the internet, not the instance.
# Written by cloud-init; run by orrery-docker-user.service after Docker.
set -eu
B='orr+'
ipt() { iptables -w "$@"; }
top() { # top CHAIN TARGET: the jump from CHAIN for $B, once, first
  while ipt -D "$1" -i "$B" -j "$2" 2>/dev/null; do :; done
  ipt -I "$1" 1 -i "$B" -j "$2"
}
ipt -N ORRERY-FWD 2>/dev/null || ipt -F ORRERY-FWD
ipt -A ORRERY-FWD -m conntrack --ctstate ESTABLISHED,RELATED -j RETURN
ipt -A ORRERY-FWD -d 169.254.0.0/16 -j DROP
ipt -A ORRERY-FWD -o "$B" -j DROP
ipt -N DOCKER-USER 2>/dev/null || true
top DOCKER-USER ORRERY-FWD
ipt -N ORRERY-IN 2>/dev/null || ipt -F ORRERY-IN
ipt -A ORRERY-IN -m conntrack --ctstate ESTABLISHED,RELATED -j RETURN
ipt -A ORRERY-IN -j DROP
top INPUT ORRERY-IN
if command -v ip6tables >/dev/null 2>&1; then
  ip6() { ip6tables -w "$@"; }
  top6() { # as top, for IPv6
    while ip6 -D "$1" -i "$B" -j "$2" 2>/dev/null; do :; done
    ip6 -I "$1" 1 -i "$B" -j "$2"
  }
  ip6 -N ORRERY-FWD 2>/dev/null || ip6 -F ORRERY-FWD
  ip6 -A ORRERY-FWD -m conntrack --ctstate ESTABLISHED,RELATED -j RETURN
  ip6 -A ORRERY-FWD -d fe80::/10 -j DROP
  ip6 -A ORRERY-FWD -o "$B" -j DROP
  ip6 -N DOCKER-USER 2>/dev/null || true
  top6 DOCKER-USER ORRERY-FWD
  top6 FORWARD ORRERY-FWD
  ip6 -N ORRERY-IN 2>/dev/null || ip6 -F ORRERY-IN
  ip6 -A ORRERY-IN -m conntrack --ctstate ESTABLISHED,RELATED -j RETURN
  ip6 -A ORRERY-IN -j DROP
  top6 INPUT ORRERY-IN
fi
"#;

/// The unit that runs [`DOCKER_USER_SH`]: after Docker (which makes
/// `DOCKER-USER`) and ufw (which writes `INPUT`), again whenever Docker
/// restarts (`PartOf`, `WantedBy=docker.service`).
pub const DOCKER_USER_UNIT: &str = "[Unit]
Description=Orrery: session bridges cannot reach the instance or its metadata
After=docker.service ufw.service
PartOf=docker.service

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/etc/orrery/docker-user.sh

[Install]
WantedBy=docker.service multi-user.target
";

fn indented(body: &str) -> String {
    body.lines()
        .map(|l| {
            if l.is_empty() {
                "\n".to_string()
            } else {
                format!("      {l}\n")
            }
        })
        .collect()
}

/// cloud-init user data: lock inbound traffic (decision 0008), install Docker
/// and `orrery`, pre-pull the universal image (decision 0006), then join with
/// the one-time token. The node's `config.toml` says sessions run in
/// containers from that image (harness decision 0046 §1), with the size's
/// `[node]` limits and the `[budget]` guard (platform decision 0009). The install
/// script does the rest (`ORRERY_JOIN_ENV`): installs `orrery`, runs
/// `orrery node join --env-file`, shreds the file and makes sure the node
/// runs as a system unit. `runcmd` is one script and has no `HOME` of its
/// own, so it exports `HOME=/root` first: the node lives under `/root/.orrery`. The token lives in a root-only file, never on a command line.
/// With owner SSH keys, port 22 opens (keys only, no passwords); without, it stays shut.
/// Session bridges are walled off from the instance by [`DOCKER_USER_SH`],
/// enabled right after Docker, before the image pull and the join.
pub fn cloud_init(p: &CloudInitParams) -> String {
    let (ssh_keys, ssh_files, ssh_allow) = if p.ssh_keys.is_empty() {
        (String::new(), String::new(), String::new())
    } else {
        let keys: String = p
            .ssh_keys
            .iter()
            .map(|k| format!("  - '{}'\n", k.replace('\'', "")))
            .collect();
        (
            format!("ssh_authorized_keys:\n{keys}"),
            "  - path: /etc/ssh/sshd_config.d/10-orrery.conf\n    owner: root:root\n    permissions: '0644'\n    content: |\n      PasswordAuthentication no\n      KbdInteractiveAuthentication no\n      PermitRootLogin prohibit-password\n".to_string(),
            "  - ufw allow 22/tcp\n".to_string(),
        )
    };
    format!(
        r#"#cloud-config
# Orrery Cloud instance {id}
package_update: true
{ssh_keys}packages:
  - ca-certificates
  - curl
  - docker.io
  - ufw
write_files:
  - path: /etc/orrery/join.env
    owner: root:root
    permissions: '0600'
    content: |
      ORRERY_CLOUD_URL={cloud}
      ORRERY_RELAY_URL={relay}
      ORRERY_INSTANCE_ID={id}
      ORRERY_JOIN_TOKEN={token}
  - path: /root/.orrery/config.toml
    owner: root:root
    permissions: '0600'
    content: |
      [node]
      sessions = "container"
      image = "{image}"
{limits}  - path: /etc/orrery/docker-user.sh
    owner: root:root
    permissions: '0755'
    content: |
{fw_sh}  - path: /etc/systemd/system/orrery-docker-user.service
    owner: root:root
    permissions: '0644'
    content: |
{fw_unit}{ssh_files}runcmd:
  - export HOME=/root
  - ufw default deny incoming
  - ufw default allow outgoing
{ssh_allow}  - ufw --force enable
  - systemctl enable --now docker
  - systemctl daemon-reload
  - systemctl enable --now orrery-docker-user.service
  - docker pull {image}
  - curl -fsSL {install} | ORRERY_JOIN_ENV=/etc/orrery/join.env sh
"#,
        id = p.instance_id,
        cloud = p.cloud_url,
        relay = p.relay_url,
        token = p.join_token,
        install = p.install_url,
        image = p.image,
        limits = limits_toml(find_size(&p.size)),
        fw_sh = indented(DOCKER_USER_SH),
        fw_unit = indented(DOCKER_USER_UNIT),
    )
}
