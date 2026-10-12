//! Server configuration, from the environment only.

use std::net::SocketAddr;
use std::time::Duration;

use base64::Engine;

#[derive(Clone, Debug)]
pub struct Config {
    /// `sqlite://path/to/cloud.db`, a plain path, or `:memory:`.
    pub database_url: String,
    /// Public URL of this server, no trailing slash. Links and redirects use it.
    pub base_url: String,
    /// 32-byte key that wraps every account's data key.
    pub master_key: [u8; 32],
    pub github_client_id: Option<String>,
    pub github_client_secret: Option<String>,
    pub hetzner_token: Option<String>,
    /// Optional Hetzner firewall id attached to every instance (decision 0008: no inbound).
    pub hetzner_firewall_id: Option<String>,
    /// Bearer the relay presents to the presence hook. Unset disables the hook.
    pub relay_token: Option<String>,
    pub relay_url: String,
    /// Universal image pre-pulled on every instance (decision 0006).
    pub image: String,
    /// Script cloud-init runs to install `orrery`.
    pub install_url: String,
    pub smtp_url: Option<String>,
    pub bind: SocketAddr,
    pub provision_poll: Duration,
    pub provision_max_polls: u32,
    pub dev: bool,
}

/// A fixed key used only when `CLOUD_DEV=1` and no master key is set.
const DEV_MASTER_KEY: [u8; 32] = *b"orrery-cloud-dev-master-key-0000";

fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let dev = var("CLOUD_DEV").is_some_and(|v| v == "1" || v == "true");
        let master_key = match var("CLOUD_MASTER_KEY") {
            Some(k) => parse_master_key(&k)?,
            None if dev => {
                tracing::warn!(
                    "CLOUD_MASTER_KEY is unset; using the fixed dev key (CLOUD_DEV=1). Never do this in production."
                );
                DEV_MASTER_KEY
            }
            None => {
                return Err("CLOUD_MASTER_KEY is required: 32 random bytes, base64 (e.g. `openssl rand -base64 32`). \
                            Set CLOUD_DEV=1 to run with a fixed dev key."
                    .into());
            }
        };
        let base_url = var("CLOUD_BASE_URL").unwrap_or_else(|| "http://localhost:8787".into());
        let base_url = base_url.trim_end_matches('/').to_string();
        let bind = var("CLOUD_BIND").unwrap_or_else(|| "127.0.0.1:8787".into());
        let bind = bind
            .parse()
            .map_err(|e| format!("CLOUD_BIND `{bind}`: {e}"))?;
        Ok(Self {
            database_url: var("CLOUD_DATABASE_URL")
                .unwrap_or_else(|| "sqlite://orrery-cloud.db".into()),
            relay_url: var("CLOUD_RELAY_URL").unwrap_or_else(|| base_url.clone()),
            install_url: var("CLOUD_INSTALL_URL")
                .unwrap_or_else(|| format!("{base_url}/install.sh")),
            base_url,
            master_key,
            github_client_id: var("GITHUB_CLIENT_ID"),
            github_client_secret: var("GITHUB_CLIENT_SECRET"),
            hetzner_token: var("HETZNER_TOKEN"),
            hetzner_firewall_id: var("HETZNER_FIREWALL_ID"),
            relay_token: var("RELAY_TOKEN"),
            image: var("CLOUD_IMAGE")
                .unwrap_or_else(|| "ghcr.io/kouji-dev/orrery-universal:latest".into()),
            smtp_url: var("SMTP_URL"),
            bind,
            provision_poll: Duration::from_secs(5),
            provision_max_polls: 120,
            dev,
        })
    }

    /// In-memory database, fixed keys, fast provisioning polls.
    pub fn for_tests() -> Self {
        Self {
            database_url: ":memory:".into(),
            base_url: "http://cloud.test".into(),
            master_key: [7u8; 32],
            github_client_id: Some("test-client".into()),
            github_client_secret: Some("test-secret".into()),
            hetzner_token: None,
            hetzner_firewall_id: None,
            relay_token: Some("relay-secret".into()),
            relay_url: "wss://relay.test".into(),
            image: "ghcr.io/kouji-dev/orrery-universal:latest".into(),
            install_url: "http://cloud.test/install.sh".into(),
            smtp_url: None,
            bind: "127.0.0.1:0".parse().expect("static addr"),
            provision_poll: Duration::from_millis(5),
            provision_max_polls: 20,
            dev: true,
        }
    }

    pub fn secure_cookies(&self) -> bool {
        self.base_url.starts_with("https://")
    }
}

fn parse_master_key(k: &str) -> Result<[u8; 32], String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(k)
        .map_err(|e| format!("CLOUD_MASTER_KEY is not valid base64: {e}"))?;
    bytes
        .try_into()
        .map_err(|b: Vec<u8>| format!("CLOUD_MASTER_KEY must decode to 32 bytes, got {}", b.len()))
}
