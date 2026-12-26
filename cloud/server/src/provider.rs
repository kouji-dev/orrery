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

/// A server or firewall the provider holds for an instance: what carries the
/// `orrery-instance` label (plan 13: the reconcile loop finds orphans by it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Labelled {
    pub firewall: bool,
    pub id: String,
    /// The `orrery-instance` label: the instance's id.
    pub instance: String,
    pub ipv4: Option<String>,
}

/// The label naming the instance a resource belongs to.
pub const INSTANCE_LABEL: &str = "orrery-instance";
/// The label naming the Cloud that made it (its host), so one provider
/// project shared by two Clouds is never reconciled across them.
pub const CLOUD_LABEL: &str = "orrery-cloud";

/// A label value as Hetzner takes one: up to 63 of `a-z A-Z 0-9 - _ .`,
/// starting and ending alphanumeric (`cloud.example.com:8787` → `cloud.example.com-8787`).
pub fn label_value(v: &str) -> String {
    let v: String = v
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .take(63)
        .collect();
    v.trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_string()
}

/// This Cloud's [`CLOUD_LABEL`] value: the host of `CLOUD_BASE_URL`.
pub fn cloud_label(base_url: &str) -> String {
    let host = base_url
        .split_once("://")
        .map_or(base_url, |(_, r)| r)
        .split('/')
        .next()
        .unwrap_or_default();
    label_value(host)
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
    /// Every server and firewall labelled [`INSTANCE_LABEL`] and
    /// `CLOUD_LABEL=cloud` (what a resumed provision adopts, and what the
    /// reconcile loop deletes when no instance owns it).
    async fn list_labelled(&self, cloud: &str) -> Result<Vec<Labelled>, String> {
        let _ = cloud;
        Err(format!("{}: listing servers is not supported", self.name()))
    }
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

    async fn list_labelled(&self, cloud: &str) -> Result<Vec<Labelled>, String> {
        let selector = format!("{INSTANCE_LABEL},{CLOUD_LABEL}={cloud}");
        let mut out = Vec::new();
        for (path, firewall) in [("servers", false), ("firewalls", true)] {
            let mut page = 1;
            loop {
                let resp = self
                    .http
                    .get(format!(
                        "{}/{path}?label_selector={}&per_page=50&page={page}",
                        self.base,
                        selector.replace(',', "%2C").replace('=', "%3D")
                    ))
                    .bearer_auth(&self.token)
                    .send()
                    .await
                    .map_err(|e| format!("hetzner: {e}"))?;
                let v = Self::check(resp).await?;
                for r in v[path].as_array().into_iter().flatten() {
                    let (Some(id), Some(instance)) =
                        (r["id"].as_i64(), r["labels"][INSTANCE_LABEL].as_str())
                    else {
                        continue;
                    };
                    out.push(Labelled {
                        firewall,
                        id: id.to_string(),
                        instance: instance.to_string(),
                        ipv4: r["public_net"]["ipv4"]["ip"].as_str().map(str::to_string),
                    });
                }
                match v["meta"]["pagination"]["next_page"].as_i64() {
                    Some(n) if n > page => page = n,
                    _ => break,
                }
            }
        }
        Ok(out)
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
    async fn list_labelled(&self, cloud: &str) -> Result<Vec<Labelled>, String> {
        let ours = |l: &BTreeMap<String, String>| {
            l.get(CLOUD_LABEL).map(String::as_str) == Some(cloud) && l.contains_key(INSTANCE_LABEL)
        };
        let live = self.servers.lock().unwrap_or_else(|p| p.into_inner());
        // Server ids are 1000 + the order of creation (`create_server`).
        let mut out: Vec<Labelled> = self
            .created
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .enumerate()
            .map(|(i, r)| ((1000 + i).to_string(), r))
            .filter(|(id, r)| live.contains_key(id) && ours(&r.labels))
            .map(|(id, r)| Labelled {
                firewall: false,
                id,
                instance: r.labels[INSTANCE_LABEL].clone(),
                ipv4: Some("203.0.113.10".into()),
            })
            .collect();
        let gone = self
            .firewalls_deleted
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        out.extend(
            self.firewalls
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
                .filter(|(id, f)| !gone.contains(id) && ours(&f.labels))
                .map(|(id, f)| Labelled {
                    firewall: true,
                    id: id.clone(),
                    instance: f.labels[INSTANCE_LABEL].clone(),
                    ipv4: None,
                }),
        );
        Ok(out)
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
    // A session runs what a repository says: it reaches registries, git hosts
    // and the model, nothing else (`docs/limits.md` §5). A person's own
    // computer keeps `open`.
    lines.push("[session]".to_string());
    lines.push("network = \"trusted\"".to_string());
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
/// - What stays on one bridge passes: a session and its egress gate. Where
///   `br_netfilter` is on it crosses `FORWARD` too, and would look like
///   another session's bridge.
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
ipt -A ORRERY-FWD -m physdev --physdev-is-bridged -j RETURN 2>/dev/null || true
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

/// Where an instance's machines live: one node home per machine (decision 0026).
pub const HOMES: &str = "/var/lib/orrery/homes";

/// `/etc/orrery/extensions.sh`: a machine's tools and model providers. The
/// release's archive holds `orrery` alone (each extension is its own download),
/// and nobody is there to install them. Run before each start of a node: the
/// first installs them, a later one does nothing until `orrery` is another
/// version, then brings the ones still there to it. A pass that is cut short
/// (`TimeoutStartSec`, no network) goes on where it stopped, a minute later:
/// GitHub answers an address 60 times an hour, one per install. `--yes`: they are Orrery's
/// own, and what they ask for is what a session needs to run at all.
pub const EXTENSIONS_SH: &str = r#"#!/bin/sh
# Orrery: a machine's tools and model providers, at its orrery's version.
# Written by cloud-init; run by orrery-node@.service before the node.
set -u
orrery=${ORRERY_BIN:-/usr/local/bin/orrery}
stamp=$HOME/.orrery/extensions.version
part=$stamp.part # "<version> <id>" for each one done in an unfinished pass
want=$("$orrery" --version) || exit 1
# An unfinished pass for another version (an upgrade taken back) is not this one.
[ "$(cat "$stamp" 2>/dev/null)" = "$want" ] && [ ! -f "$part" ] && exit 0
cd "$HOME" || exit 1
kept=
for id in builtin anthropic openai openai-compat gemini; do
  have=$HOME/.orrery/extensions/$id
  # Removed by the person since the first start: stays removed.
  [ -f "$stamp" ] && [ ! -d "$have" ] && continue
  grep -qxF "$want $id" "$part" 2>/dev/null && continue
  "$orrery" install "$id" --yes && printf '%s\n' "$want $id" >>"$part" && continue
  if [ ! -d "$have" ]; then
    echo "orrery: could not install $id; the service tries again in a minute" >&2
    sleep "${ORRERY_RETRY_WAIT:-60}"
    exit 1
  fi
  # The version before it still runs: never keep a machine down for this.
  echo "orrery: $id stays at its version; the next start tries again" >&2
  kept=1
done
[ -n "$kept" ] || { printf '%s\n' "$want" >"$stamp" && rm -f "$part"; }
"#;

/// `orrery-node@<name>`: the node of the machine whose home is
/// `/var/lib/orrery/homes/<name>` (`HOME` there, so its `.orrery` is the home's).
/// A home with a `join.env` (Add a machine's `add_home`) joins first; the
/// join removes the file. Its extensions come next ([`EXTENSIONS_SH`]), which
/// the first time is a download: hence the long start, tried without end.
pub const NODE_UNIT: &str = "[Unit]
Description=Orrery node %i: one machine on this instance
After=network-online.target docker.service
Wants=network-online.target
StartLimitIntervalSec=0

[Service]
Type=simple
Environment=HOME=/var/lib/orrery/homes/%i
ExecStartPre=/bin/mkdir -p /var/lib/orrery/homes/%i
ExecStartPre=/bin/sh -c 'if [ -f /var/lib/orrery/homes/%i/join.env ]; then ORRERY_NO_AUTOSTART=1 /usr/local/bin/orrery node join --env-file /var/lib/orrery/homes/%i/join.env; fi'
ExecStartPre=/etc/orrery/extensions.sh
ExecStart=/usr/local/bin/orrery node run
TimeoutStartSec=600
Restart=on-failure
RestartSec=3

[Install]
WantedBy=multi-user.target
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
/// `[node]` limits and the `[budget]` guard (platform decision 0009).
///
/// An instance is a host that runs one or more machines (decision 0026): each
/// is a node home under [`HOMES`] run by the templated unit
/// [`NODE_UNIT`] (`orrery-node@<name>`). Booking makes `default`; Add a
/// machine makes another (the node's `add_home` command). The install script
/// only installs `orrery`; `runcmd` then joins `default` with
/// `orrery node join --env-file` (`ORRERY_NO_AUTOSTART=1`: the unit is the
/// autostart), shreds the file and enables `orrery-node@default`. The token
/// lives in a root-only file, never on a command line. Decision 0025 §4: no
/// node key is ever in the image or here, and `/etc/machine-id` is made anew
/// first, so a cloned image is a new host.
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
  - path: /var/lib/orrery/homes/default/.orrery/config.toml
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
{fw_unit}  - path: /etc/orrery/extensions.sh
    owner: root:root
    permissions: '0755'
    content: |
{ext_sh}  - path: /etc/systemd/system/orrery-node@.service
    owner: root:root
    permissions: '0644'
    content: |
{node_unit}{ssh_files}runcmd:
  - rm -f /etc/machine-id /var/lib/dbus/machine-id
  - systemd-machine-id-setup
  - ln -sf /etc/machine-id /var/lib/dbus/machine-id
  - export HOME={homes}/default
  - ufw default deny incoming
  - ufw default allow outgoing
{ssh_allow}  - ufw --force enable
  - systemctl enable --now docker
  - systemctl daemon-reload
  - systemctl enable --now orrery-docker-user.service
  - docker pull {image}
  - curl -fsSL {install} | sh
  - ORRERY_NO_AUTOSTART=1 orrery node join --env-file /etc/orrery/join.env
  - shred -u /etc/orrery/join.env || rm -f /etc/orrery/join.env
  - systemctl enable --now orrery-node@default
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
        ext_sh = indented(EXTENSIONS_SH),
        node_unit = indented(NODE_UNIT),
        homes = HOMES,
    )
}

#[cfg(test)]
mod label_tests {
    use super::*;

    #[test]
    fn the_cloud_label_is_the_base_urls_host_as_hetzner_takes_it() {
        assert_eq!(
            cloud_label("https://cloud.example.com/"),
            "cloud.example.com"
        );
        assert_eq!(cloud_label("http://localhost:8787"), "localhost-8787");
        assert_eq!(label_value("-a b-"), "a-b");
        assert_eq!(label_value(&"x".repeat(80)).len(), 63);
    }
}
