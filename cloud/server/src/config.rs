//! Server configuration, from the environment only.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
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
    /// Where the browser authorizes and the server exchanges the code
    /// (`GITHUB_OAUTH_BASE`, default `https://github.com`), no trailing slash.
    pub github_oauth_base: String,
    /// GitHub's REST API (`GITHUB_API_BASE`, default `https://api.github.com`).
    /// Both point at a stand-in GitHub in the real-stack e2e.
    pub github_api_base: String,
    pub hetzner_token: Option<String>,
    /// Hetzner's API root (`HETZNER_API_BASE`, default `https://api.hetzner.cloud/v1`).
    pub hetzner_api_base: String,
    /// `CLOUD_PROVIDER=fake-hetzner` (with `CLOUD_DEV=1`): instances on the
    /// in-process fake Hetzner ([`crate::fake_hetzner`]), for rehearsals.
    pub fake_hetzner: bool,
    /// Optional Hetzner firewall id attached to every instance (decision 0008: no inbound).
    pub hetzner_firewall_id: Option<String>,
    /// Bearer the relay presents to the presence hook. Unset disables the hook.
    pub relay_token: Option<String>,
    pub relay_url: String,
    /// Where a client opens a session's WebSocket, absolute, without
    /// `/<machine>/<session>`: `CLOUD_RELAY_ATTACH_URL`, else the relay's own
    /// `/client` when `CLOUD_RELAY_URL` names it, else this server's origin's
    /// `/relay/attach` (Caddy forwards it to the relay).
    pub attach_base_url: String,
    /// Universal image pre-pulled on every instance (decision 0006).
    pub image: String,
    /// Script cloud-init runs to install `orrery`, join and start the node
    /// (the landing site's `install.sh`, `ORRERY_JOIN_ENV`).
    pub install_url: String,
    pub smtp_url: Option<String>,
    /// `From:` of every mail, e.g. `Orrery <login@orrery.dev>`.
    pub smtp_from: Option<String>,
    /// VAPID private key: base64url of the raw 32-byte P-256 scalar.
    pub vapid_private_key: Option<String>,
    /// VAPID `sub`: a `mailto:` or `https:` contact for push services.
    pub vapid_subject: String,
    pub stripe_secret_key: Option<String>,
    pub stripe_webhook_secret: Option<String>,
    /// Size id → Stripe price id (`STRIPE_PRICES=cx23=price_1,cx33=price_2`).
    pub stripe_prices: BTreeMap<String, String>,
    /// Product for sizes without a price id (inline `price_data`).
    pub stripe_product: Option<String>,
    pub stripe_api_base: String,
    /// Origins allowed to call the API with credentials from another origin.
    pub cors_origins: Vec<String>,
    /// The built web app (`cloud/web/dist/cloud-web/browser`), served at `/`.
    pub web_dist: Option<PathBuf>,
    /// Attempts per minute per client address on sign-in, pairing and joins.
    pub rate_limit_per_minute: u32,
    /// Behind one reverse proxy: the client address is the last `X-Forwarded-For` hop.
    pub trust_proxy: bool,
    /// The relay's HTTP base for `/hint` (from `CLOUD_RELAY_URL`, ws → http).
    pub relay_http_url: Option<String>,
    /// Bearer for `GET /metrics` (`CLOUD_METRICS_TOKEN`). Unset: loopback only.
    pub metrics_token: Option<String>,
    /// A PEM CA this server trusts when it calls the relay (`CLOUD_TLS_CA`), on
    /// top of the platform's roots: a relay serving a dev or private CA's
    /// certificate. The same role as the CLI's `[cloud] tls_ca`.
    pub tls_ca: Option<PathBuf>,
    /// Body and rate limits (`CLOUD_MAX_BODY`, `CLOUD_*_RATE_LIMIT*`, …; `web::WebLimits`).
    pub web_limits: crate::web::WebLimits,
    pub bind: SocketAddr,
    pub provision_poll: Duration,
    pub provision_max_polls: u32,
    /// After a shutdown signal, how long `/readyz` answers 503 while new
    /// connections are still taken, so a load balancer stops sending them
    /// (`CLOUD_DRAIN_GRACE_SECS`, default 2).
    pub drain_grace: Duration,
    /// Then how long in-flight requests may take before the process gives up
    /// on them and exits 1 (`CLOUD_DRAIN_TIMEOUT_SECS`, default 25).
    pub drain_timeout: Duration,
    /// Days an unpaid instance runs after the mail that says so (`CLOUD_PAST_DUE_OFF_DAYS`, 7).
    pub past_due_off_days: u32,
    /// Days after that before it is destroyed (`CLOUD_PAST_DUE_DESTROY_DAYS`, 30).
    pub past_due_destroy_days: u32,
    /// `CLOUD_PAST_DUE_DESTROY=1`: destroy at all. Off: an unpaid instance stays off, its disk kept.
    pub past_due_destroy: bool,
    /// Days an audit row is kept (`CLOUD_AUDIT_DAYS`, 365; 0 keeps them).
    pub audit_days: u32,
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
        let attach_base_url = var("CLOUD_RELAY_ATTACH_URL")
            .map(|u| u.trim_end_matches('/').to_string())
            .unwrap_or_else(|| match var("CLOUD_RELAY_URL") {
                Some(r) => format!("{}/client", ws_url(&r)),
                None => format!("{}/relay/attach", ws_url(&base_url)),
            });
        let relay_url = var("CLOUD_RELAY_URL").unwrap_or_else(|| base_url.clone());
        let rate_limit_per_minute = match var("CLOUD_RATE_LIMIT") {
            Some(v) => v
                .parse()
                .map_err(|e| format!("CLOUD_RATE_LIMIT `{v}` is not a number: {e}"))?,
            None => 20,
        };
        let secs = |name: &str, default: u64| -> Result<Duration, String> {
            match var(name) {
                Some(v) => v
                    .parse()
                    .map(Duration::from_secs)
                    .map_err(|e| format!("{name} `{v}` is not a whole number of seconds: {e}")),
                None => Ok(Duration::from_secs(default)),
            }
        };
        let days = |name: &str, default: u32| -> Result<u32, String> {
            match var(name) {
                Some(v) => v
                    .parse()
                    .map_err(|e| format!("{name} `{v}` is not a whole number of days: {e}")),
                None => Ok(default),
            }
        };
        let drain_grace = secs("CLOUD_DRAIN_GRACE_SECS", 2)?;
        let drain_timeout = secs("CLOUD_DRAIN_TIMEOUT_SECS", 25)?;
        Ok(Self {
            database_url: var("CLOUD_DATABASE_URL")
                .unwrap_or_else(|| "sqlite://orrery-cloud.db".into()),
            relay_http_url: var("CLOUD_RELAY_HTTP_URL").or_else(|| relay_http(&relay_url)),
            relay_url,
            install_url: var("CLOUD_INSTALL_URL").unwrap_or_else(|| DEFAULT_INSTALL_URL.into()),
            attach_base_url,
            base_url,
            master_key,
            github_client_id: var("GITHUB_CLIENT_ID"),
            github_client_secret: var("GITHUB_CLIENT_SECRET"),
            github_oauth_base: var("GITHUB_OAUTH_BASE")
                .map(|v| v.trim_end_matches('/').to_string())
                .unwrap_or_else(|| "https://github.com".into()),
            github_api_base: var("GITHUB_API_BASE")
                .map(|v| v.trim_end_matches('/').to_string())
                .unwrap_or_else(|| "https://api.github.com".into()),
            hetzner_token: var("HETZNER_TOKEN"),
            hetzner_api_base: var("HETZNER_API_BASE")
                .map(|v| v.trim_end_matches('/').to_string())
                .unwrap_or_else(|| "https://api.hetzner.cloud/v1".into()),
            fake_hetzner: match var("CLOUD_PROVIDER").as_deref() {
                None | Some("hetzner") => false,
                Some("fake-hetzner") if dev => true,
                Some("fake-hetzner") => {
                    return Err(
                        "CLOUD_PROVIDER=fake-hetzner is for rehearsals only: set CLOUD_DEV=1 too"
                            .into(),
                    );
                }
                Some(other) => {
                    return Err(format!(
                        "CLOUD_PROVIDER=`{other}` is unknown: use hetzner (the default) or fake-hetzner"
                    ));
                }
            },
            hetzner_firewall_id: var("HETZNER_FIREWALL_ID"),
            relay_token: var("RELAY_TOKEN"),
            image: var("CLOUD_IMAGE")
                .unwrap_or_else(|| "ghcr.io/kouji-dev/orrery-universal:latest".into()),
            smtp_url: var("SMTP_URL"),
            smtp_from: var("SMTP_FROM"),
            vapid_private_key: var("VAPID_PRIVATE_KEY"),
            vapid_subject: var("VAPID_SUBJECT").unwrap_or_else(|| "mailto:admin@localhost".into()),
            stripe_secret_key: var("STRIPE_SECRET_KEY"),
            stripe_webhook_secret: var("STRIPE_WEBHOOK_SECRET"),
            stripe_prices: parse_prices(var("STRIPE_PRICES").as_deref().unwrap_or(""))?,
            stripe_product: var("STRIPE_PRODUCT"),
            stripe_api_base: var("STRIPE_API_BASE")
                .unwrap_or_else(|| "https://api.stripe.com".into()),
            cors_origins: var("CLOUD_CORS_ORIGINS")
                .map(|v| {
                    v.split(',')
                        .map(|o| o.trim().trim_end_matches('/').to_string())
                        .filter(|o| !o.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            web_dist: var("CLOUD_WEB_DIST").map(PathBuf::from),
            rate_limit_per_minute,
            trust_proxy: var("CLOUD_TRUST_PROXY").is_some_and(|v| v == "1" || v == "true"),
            metrics_token: var("CLOUD_METRICS_TOKEN"),
            tls_ca: var("CLOUD_TLS_CA").map(PathBuf::from),
            web_limits: crate::web::WebLimits::from_env()?,
            bind,
            provision_poll: Duration::from_secs(5),
            provision_max_polls: 120,
            drain_grace,
            drain_timeout,
            past_due_off_days: days("CLOUD_PAST_DUE_OFF_DAYS", 7)?,
            past_due_destroy_days: days("CLOUD_PAST_DUE_DESTROY_DAYS", 30)?,
            past_due_destroy: var("CLOUD_PAST_DUE_DESTROY")
                .is_some_and(|v| v == "1" || v == "true"),
            audit_days: days("CLOUD_AUDIT_DAYS", 365)?,
            dev,
        })
    }

    /// In-memory database, fixed keys, fast provisioning polls. With
    /// `CLOUD_TEST_DATABASE_URL=postgres://…` each test gets a fresh schema
    /// of that Postgres instead (the same suites on the cluster's store).
    pub fn for_tests() -> Self {
        let database_url = match std::env::var("CLOUD_TEST_DATABASE_URL") {
            Ok(url) if url.starts_with("postgres") => {
                let sep = if url.contains('?') { '&' } else { '?' };
                format!("{url}{sep}schema=t_{}", uuid::Uuid::new_v4().simple())
            }
            _ => ":memory:".into(),
        };
        Self {
            database_url,
            base_url: "http://cloud.test".into(),
            master_key: [7u8; 32],
            github_client_id: Some("test-client".into()),
            github_client_secret: Some("test-secret".into()),
            github_oauth_base: "https://github.test".into(),
            github_api_base: "https://api.github.test".into(),
            hetzner_token: None,
            hetzner_api_base: "https://api.hetzner.test/v1".into(),
            fake_hetzner: false,
            hetzner_firewall_id: None,
            relay_token: Some("relay-secret".into()),
            relay_url: "wss://relay.test".into(),
            attach_base_url: "wss://relay.test/client".into(),
            image: "ghcr.io/kouji-dev/orrery-universal:latest".into(),
            install_url: "http://cloud.test/install.sh".into(),
            smtp_url: None,
            smtp_from: None,
            vapid_private_key: None,
            vapid_subject: "mailto:ops@cloud.test".into(),
            stripe_secret_key: None,
            stripe_webhook_secret: Some("whsec_test".into()),
            stripe_prices: BTreeMap::new(),
            stripe_product: None,
            stripe_api_base: "http://stripe.test".into(),
            cors_origins: vec!["https://app.test".into()],
            web_dist: None,
            rate_limit_per_minute: 20,
            trust_proxy: false,
            relay_http_url: Some("https://relay.test".into()),
            metrics_token: None,
            tls_ca: None,
            web_limits: crate::web::WebLimits::default(),
            bind: "127.0.0.1:0".parse().expect("static addr"),
            provision_poll: Duration::from_millis(5),
            provision_max_polls: 20,
            drain_grace: Duration::ZERO,
            drain_timeout: Duration::from_secs(5),
            past_due_off_days: 7,
            past_due_destroy_days: 30,
            past_due_destroy: false,
            audit_days: 365,
            dev: true,
        }
    }

    pub fn secure_cookies(&self) -> bool {
        self.base_url.starts_with("https://")
    }
}

/// `wss://relay.example` → `https://relay.example` (the relay's `/hint` is plain HTTP).
/// The install script on the landing site (`landing/install.sh`).
pub const DEFAULT_INSTALL_URL: &str = "https://getorrery.dev/install.sh";

/// `https://x` → `wss://x`, `http://x` → `ws://x`; `ws(s)://` unchanged.
fn ws_url(url: &str) -> String {
    let url = url.trim_end_matches('/');
    if let Some(rest) = url.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = url.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        url.to_string()
    }
}

fn relay_http(url: &str) -> Option<String> {
    let url = url.trim_end_matches('/');
    if let Some(rest) = url.strip_prefix("wss://") {
        Some(format!("https://{rest}"))
    } else if let Some(rest) = url.strip_prefix("ws://") {
        Some(format!("http://{rest}"))
    } else if url.starts_with("https://") || url.starts_with("http://") {
        Some(url.to_string())
    } else {
        None
    }
}

/// `cx23=price_1,cx33=price_2` → map.
fn parse_prices(v: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for pair in v.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (size, price) = pair
            .split_once('=')
            .ok_or_else(|| format!("STRIPE_PRICES: `{pair}` is not `size=price_id`"))?;
        out.insert(size.trim().to_string(), price.trim().to_string());
    }
    Ok(out)
}

pub fn parse_master_key(k: &str) -> Result<[u8; 32], String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(k)
        .map_err(|e| format!("CLOUD_MASTER_KEY is not valid base64: {e}"))?;
    bytes
        .try_into()
        .map_err(|b: Vec<u8>| format!("CLOUD_MASTER_KEY must decode to 32 bytes, got {}", b.len()))
}
