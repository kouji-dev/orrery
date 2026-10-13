//! Cloud providers that create the VPS behind an instance (decision 0005), the
//! size catalog, and the cloud-init that turns a fresh VPS into a node.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- sizes

#[derive(Clone, Debug, Serialize)]
pub struct Size {
    pub id: &'static str,
    pub label: &'static str,
    pub vcpu: u32,
    pub memory_gb: u32,
    pub disk_gb: u32,
    pub fits: &'static str,
    /// Sessions running at once: `[node] max_sessions` (decision 0009 §2).
    pub max_sessions: u32,
    /// Memory kept for the host: `[node] reserve_memory`.
    pub reserve_memory: &'static str,
    /// Each session's memory, derived on the node from the two above.
    pub session_memory: &'static str,
    /// Hetzner's monthly price for the server type.
    pub provider_cents: i64,
    /// Our monthly service fee.
    pub fee_cents: i64,
    pub total_cents: i64,
    pub currency: &'static str,
}

#[allow(clippy::too_many_arguments)] // a table row, read positionally in SIZES below
const fn size(
    id: &'static str,
    label: &'static str,
    vcpu: u32,
    memory_gb: u32,
    disk_gb: u32,
    fits: &'static str,
    (max_sessions, reserve_memory, session_memory): (u32, &'static str, &'static str),
    provider_cents: i64,
    fee_cents: i64,
) -> Size {
    Size {
        id,
        label,
        vcpu,
        memory_gb,
        disk_gb,
        fits,
        max_sessions,
        reserve_memory,
        session_memory,
        provider_cents,
        fee_cents,
        total_cents: provider_cents + fee_cents,
        currency: "EUR",
    }
}

/// Figures from the Cloud design (CloudApp-00 `sizes()`): Hetzner's price in EUR
/// plus our fee in EUR. The design's "$9/mo" is a rounded display figure; the
/// server bills the exact EUR sum. Prices are an open question of decision 0005.
/// Sessions, reserve and per-session memory are platform decision 0009 §2;
/// cloud-init writes the first two into the node's `config.toml`.
pub const SIZES: &[Size] = &[
    size(
        "cx22",
        "Small",
        2,
        4,
        40,
        "up to 2 agents at once · 1.25 GiB memory each",
        (2, "1g", "1.25 GiB"),
        435,
        400,
    ),
    size(
        "cx32",
        "Medium",
        4,
        8,
        80,
        "up to 3 agents at once · 2 GiB memory each",
        (3, "1.5g", "2 GiB"),
        809,
        600,
    ),
    size(
        "cx42",
        "Large",
        8,
        16,
        160,
        "up to 5 agents at once · 2.5 GiB memory each",
        (5, "2g", "2.5 GiB"),
        1619,
        900,
    ),
];

pub const REGIONS: &[&str] = &["fsn1", "nbg1", "hel1"];

pub fn find_size(id: &str) -> Option<&'static Size> {
    SIZES.iter().find(|s| s.id == id)
}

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
    /// The size id (`cx22`): picks the `[node]` limits written into the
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
{limits}{ssh_files}runcmd:
  - export HOME=/root
  - ufw default deny incoming
  - ufw default allow outgoing
{ssh_allow}  - ufw --force enable
  - systemctl enable --now docker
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
    )
}
