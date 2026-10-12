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
        provider_cents,
        fee_cents,
        total_cents: provider_cents + fee_cents,
        currency: "EUR",
    }
}

/// Figures from the Cloud design (CloudApp-00 `sizes()`): Hetzner's price in EUR
/// plus our fee in EUR. The design's "$9/mo" is a rounded display figure; the
/// server bills the exact EUR sum. Prices are an open question of decision 0005.
pub const SIZES: &[Size] = &[
    size(
        "cx22",
        "Small",
        2,
        4,
        40,
        "up to 2 agents at once",
        435,
        400,
    ),
    size(
        "cx32",
        "Medium",
        4,
        8,
        80,
        "up to 5 agents at once",
        809,
        600,
    ),
    size(
        "cx42",
        "Large",
        8,
        16,
        160,
        "up to 10 agents at once",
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
    pub firewall_id: Option<String>,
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
    async fn destroy(&self, id: &str) -> Result<(), String>;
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
        Self {
            token,
            base: "https://api.hetzner.cloud/v1".into(),
            http,
        }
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
        if let Some(fw) = &req.firewall_id {
            body["firewalls"] =
                serde_json::json!([{ "firewall": fw.parse::<i64>().unwrap_or_default() }]);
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
        let resp = self
            .http
            .post(format!("{}/servers/{id}/actions/shutdown", self.base))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| format!("hetzner: {e}"))?;
        Self::check(resp).await.map(|_| ())
    }

    async fn power_on(&self, id: &str) -> Result<(), String> {
        let resp = self
            .http
            .post(format!("{}/servers/{id}/actions/poweron", self.base))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| format!("hetzner: {e}"))?;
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
}

/// cloud-init user data: lock inbound traffic (decision 0008), install Docker
/// and `orrery`, pre-pull the universal image (decision 0006), then join with
/// the one-time token. The token lives in a root-only file, never on a command line.
pub fn cloud_init(p: &CloudInitParams) -> String {
    format!(
        r#"#cloud-config
# Orrery Cloud instance {id}
package_update: true
packages:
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
runcmd:
  - ufw default deny incoming
  - ufw default allow outgoing
  - ufw --force enable
  - systemctl enable --now docker
  - curl -fsSL {install} | sh
  - docker pull {image}
  - orrery node join --env-file /etc/orrery/join.env
  - shred -u /etc/orrery/join.env
"#,
        id = p.instance_id,
        cloud = p.cloud_url,
        relay = p.relay_url,
        token = p.join_token,
        install = p.install_url,
        image = p.image,
    )
}
