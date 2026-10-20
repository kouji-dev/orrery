//! Everything outside the server, behind a trait: GitHub OAuth, mail, Web Push,
//! billing and the relay's `/hint`. Each has a real implementation for running
//! (SMTP in [`crate::mail`], Web Push in [`crate::webpush`], Stripe in
//! [`crate::stripe`]), and a mock that records calls for tests. No mock makes
//! a network call.

use std::sync::Mutex;

use async_trait::async_trait;
use serde::Deserialize;

// ---------------------------------------------------------------- GitHub

#[derive(Clone, Debug)]
pub struct GitHubUser {
    pub id: i64,
    pub login: String,
    /// The primary email, only when GitHub says it is verified.
    pub verified_email: Option<String>,
    pub name: Option<String>,
}

#[async_trait]
pub trait GitHubOAuth: Send + Sync {
    fn authorize_url(&self, state: &str, redirect_uri: &str) -> String;
    async fn exchange(&self, code: &str, redirect_uri: &str) -> Result<GitHubUser, String>;
}

pub struct GitHubWeb {
    client_id: String,
    client_secret: String,
    /// `https://github.com` (authorize, access_token), no trailing slash.
    oauth_base: String,
    /// `https://api.github.com` (`/user`, `/user/emails`), no trailing slash.
    api_base: String,
    http: reqwest::Client,
}

impl GitHubWeb {
    pub fn new(client_id: String, client_secret: String, http: reqwest::Client) -> Self {
        Self::with_bases(
            client_id,
            client_secret,
            "https://github.com".into(),
            "https://api.github.com".into(),
            http,
        )
    }

    /// Another GitHub: Enterprise, or the stand-in of the real-stack e2e
    /// (`GITHUB_OAUTH_BASE`, `GITHUB_API_BASE`).
    pub fn with_bases(
        client_id: String,
        client_secret: String,
        oauth_base: String,
        api_base: String,
        http: reqwest::Client,
    ) -> Self {
        Self {
            client_id,
            client_secret,
            oauth_base: oauth_base.trim_end_matches('/').to_string(),
            api_base: api_base.trim_end_matches('/').to_string(),
            http,
        }
    }
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[async_trait]
impl GitHubOAuth for GitHubWeb {
    fn authorize_url(&self, state: &str, redirect_uri: &str) -> String {
        format!(
            "{}/login/oauth/authorize?client_id={}&redirect_uri={}&scope={}&state={}",
            self.oauth_base,
            url_encode(&self.client_id),
            url_encode(redirect_uri),
            url_encode("read:user user:email"),
            url_encode(state)
        )
    }

    async fn exchange(&self, code: &str, redirect_uri: &str) -> Result<GitHubUser, String> {
        #[derive(Deserialize)]
        struct TokenResp {
            access_token: Option<String>,
            error_description: Option<String>,
        }
        #[derive(Deserialize)]
        struct User {
            id: i64,
            login: String,
            name: Option<String>,
        }
        #[derive(Deserialize)]
        struct Email {
            email: String,
            primary: bool,
            verified: bool,
        }
        let token: TokenResp = self
            .http
            .post(format!("{}/login/oauth/access_token", self.oauth_base))
            .header("accept", "application/json")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(format!(
                "client_id={}&client_secret={}&code={}&redirect_uri={}",
                url_encode(&self.client_id),
                url_encode(&self.client_secret),
                url_encode(code),
                url_encode(redirect_uri)
            ))
            .send()
            .await
            .map_err(|e| format!("github token exchange: {e}"))?
            .json()
            .await
            .map_err(|e| format!("github token exchange: {e}"))?;
        let access = token.access_token.ok_or_else(|| {
            token
                .error_description
                .unwrap_or_else(|| "github returned no access token".into())
        })?;
        let get = |path: &'static str| {
            self.http
                .get(format!("{}{path}", self.api_base))
                .bearer_auth(&access)
                .header("user-agent", "orrery-cloud")
                .header("accept", "application/vnd.github+json")
                .send()
        };
        let user: User = get("/user")
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("github user: {e}"))?
            .json()
            .await
            .map_err(|e| format!("github user: {e}"))?;
        let emails: Vec<Email> = match get("/user/emails").await {
            Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
            _ => Vec::new(),
        };
        let verified_email = emails
            .into_iter()
            .find(|e| e.primary && e.verified)
            .map(|e| e.email.to_lowercase());
        Ok(GitHubUser {
            id: user.id,
            login: user.login,
            verified_email,
            name: user.name,
        })
    }
}

/// Accepts any code listed in `users`; `code` → user.
#[derive(Default)]
pub struct MockGitHub {
    pub users: Mutex<Vec<(String, GitHubUser)>>,
}

impl MockGitHub {
    pub fn add(&self, code: &str, user: GitHubUser) {
        self.users
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((code.to_string(), user));
    }
}

#[async_trait]
impl GitHubOAuth for MockGitHub {
    fn authorize_url(&self, state: &str, redirect_uri: &str) -> String {
        format!(
            "https://github.test/authorize?state={}&redirect_uri={}",
            url_encode(state),
            url_encode(redirect_uri)
        )
    }
    async fn exchange(&self, code: &str, _redirect_uri: &str) -> Result<GitHubUser, String> {
        self.users
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .find(|(c, _)| c == code)
            .map(|(_, u)| u.clone())
            .ok_or_else(|| "bad_verification_code".to_string())
    }
}

// ---------------------------------------------------------------- Mail

#[async_trait]
pub trait Mailer: Send + Sync {
    async fn send(&self, to: &str, subject: &str, body: &str) -> Result<(), String>;
}

/// Dev sender: writes the mail to the log. The magic link is in it, so this is
/// only for local runs.
pub struct LogMailer;

#[async_trait]
impl Mailer for LogMailer {
    async fn send(&self, to: &str, subject: &str, body: &str) -> Result<(), String> {
        // Dev only (CLOUD_DEV=1): the body holds a sign-in link.
        tracing::info!(%to, %subject, %body, "mail (dev log sender; set SMTP_URL for real mail)");
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryMailer {
    pub sent: Mutex<Vec<(String, String, String)>>,
}

#[async_trait]
impl Mailer for MemoryMailer {
    async fn send(&self, to: &str, subject: &str, body: &str) -> Result<(), String> {
        self.sent.lock().unwrap_or_else(|p| p.into_inner()).push((
            to.into(),
            subject.into(),
            body.into(),
        ));
        Ok(())
    }
}

// ---------------------------------------------------------------- Push

#[derive(Clone, Debug)]
pub struct PushTarget {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug)]
pub enum PushError {
    /// The push service says the subscription no longer exists (404/410): drop it.
    Gone,
    Failed(String),
}

impl std::fmt::Display for PushError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PushError::Gone => f.write_str("subscription gone"),
            PushError::Failed(e) => f.write_str(e),
        }
    }
}

#[async_trait]
pub trait PushSender: Send + Sync {
    /// The VAPID public key browsers subscribe with; `None` when push is off.
    fn public_key(&self) -> Option<String> {
        None
    }
    /// `payload` carries no session content: ids and a kind only.
    async fn send(&self, target: &PushTarget, payload: &str) -> Result<(), PushError>;
}

/// No VAPID key: pushes go to the log (ids and a kind only, never content).
pub struct LogPush;

#[async_trait]
impl PushSender for LogPush {
    async fn send(&self, _target: &PushTarget, payload: &str) -> Result<(), PushError> {
        tracing::info!(%payload, "push (log sender; set VAPID_PRIVATE_KEY for Web Push)");
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryPush {
    pub sent: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl PushSender for MemoryPush {
    fn public_key(&self) -> Option<String> {
        Some("BTestVapidPublicKey".into())
    }
    async fn send(&self, target: &PushTarget, payload: &str) -> Result<(), PushError> {
        if target.endpoint.contains("/gone/") {
            return Err(PushError::Gone);
        }
        self.sent
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((target.endpoint.clone(), payload.into()));
        Ok(())
    }
}

// ---------------------------------------------------------------- Billing

/// One instance's monthly charge (decision 0005: provider price + our fee).
#[derive(Clone, Debug)]
pub struct BillingLine {
    pub instance_id: String,
    /// Size id (`cx22`): Stripe maps it to a price.
    pub size: String,
    pub description: String,
    pub amount_cents: i64,
    pub currency: String,
    /// Unix seconds of the next 1st of the month: invoices fall on it.
    pub anchor: i64,
}

/// Stripe-shaped billing: a customer per account, one subscription per
/// instance, cancelled when the instance is destroyed.
#[async_trait]
pub trait BillingProvider: Send + Sync {
    fn name(&self) -> &'static str;
    /// A card must be on file before an instance is created.
    fn needs_card(&self) -> bool {
        false
    }
    async fn ensure_customer(
        &self,
        account_id: &str,
        email: Option<&str>,
    ) -> Result<String, String>;
    /// Start billing a line; returns the external id (a subscription).
    async fn add_item(&self, customer: &str, line: &BillingLine) -> Result<String, String>;
    async fn end_item(&self, item_id: &str) -> Result<(), String>;
    /// A hosted page where the person adds a card; it returns to `return_url`.
    async fn card_setup_url(&self, customer: &str, return_url: &str) -> Result<String, String>;
    /// Make a newly attached card the customer's default for invoices.
    async fn set_default_card(&self, _customer: &str, _payment_method: &str) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Default)]
pub struct MockBilling {
    pub items: Mutex<Vec<MockItem>>,
}

#[derive(Clone, Debug)]
pub struct MockItem {
    pub id: String,
    pub customer: String,
    pub size: String,
    pub amount_cents: i64,
    pub ended: bool,
}

#[async_trait]
impl BillingProvider for MockBilling {
    fn name(&self) -> &'static str {
        "mock"
    }
    async fn ensure_customer(
        &self,
        account_id: &str,
        _email: Option<&str>,
    ) -> Result<String, String> {
        Ok(format!("cus_mock_{account_id}"))
    }
    async fn add_item(&self, customer: &str, line: &BillingLine) -> Result<String, String> {
        let mut items = self.items.lock().unwrap_or_else(|p| p.into_inner());
        let id = format!("si_mock_{}", items.len() + 1);
        items.push(MockItem {
            id: id.clone(),
            customer: customer.into(),
            size: line.size.clone(),
            amount_cents: line.amount_cents,
            ended: false,
        });
        Ok(id)
    }
    async fn card_setup_url(&self, customer: &str, return_url: &str) -> Result<String, String> {
        Ok(format!(
            "https://billing.test/setup?customer={}&return={}",
            url_encode(customer),
            url_encode(return_url)
        ))
    }
    async fn end_item(&self, item_id: &str) -> Result<(), String> {
        let mut items = self.items.lock().unwrap_or_else(|p| p.into_inner());
        match items.iter_mut().find(|i| i.id == item_id) {
            Some(i) => {
                i.ended = true;
                Ok(())
            }
            None => Err(format!("no such item {item_id}")),
        }
    }
}

// ---------------------------------------------------------------- Relay hint

/// Wakes a node through the relay (`POST <relay>/hint {machine_id, what}`,
/// `RELAY_TOKEN`) so it fetches now instead of at its next heartbeat. A hint
/// carries a word, never data: the node fetches with its own token.
#[async_trait]
pub trait RelayHint: Send + Sync {
    async fn hint(&self, machine_id: &str, what: &str) -> Result<(), String>;

    /// Tell the relay to close every open socket that matches now
    /// (`POST <relay>/revoke`, `RELAY_TOKEN`; security review M1). Call it
    /// through [`revoke_on_relay`], which never fails the request.
    async fn revoke(&self, target: &RevokeTarget) -> Result<(), String>;

    /// The database `/relay/presence` writes, so a hint goes to the relay
    /// replica holding the machine (plan 13). Called once, when the state is
    /// built; nothing to do for a relay of one or a mock.
    fn use_presence(&self, _db: &crate::db::Db) {}
}

/// What `POST <relay>/revoke` closes: the sockets opened with one token, every
/// socket of one machine (its node and the clients attached to it), or every
/// socket of one account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevokeTarget {
    /// SHA-256 hex of the token, as `tokens.hash` stores it.
    TokenHash(String),
    MachineId(String),
    AccountId(String),
}

impl RevokeTarget {
    /// The `/revoke` body.
    pub fn body(&self) -> serde_json::Value {
        match self {
            Self::TokenHash(h) => serde_json::json!({ "token_hash": h }),
            Self::MachineId(m) => serde_json::json!({ "machine_id": m }),
            Self::AccountId(a) => serde_json::json!({ "account_id": a }),
        }
    }
}

/// How long a revoke may hold the request it follows; the relay's own
/// re-check (`RELAY_REVERIFY_SECS`) catches what a slow or missed call leaves.
const REVOKE_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Best effort: ask the relay to close the sockets each target names. A
/// failure (no relay, unreachable, refused, slow) is logged and swallowed:
/// the database change already happened, and the relay re-checks every open
/// socket's token on its own within `RELAY_REVERIFY_SECS`.
pub async fn revoke_on_relay(relay: &dyn RelayHint, targets: &[RevokeTarget]) {
    for t in targets {
        match tokio::time::timeout(REVOKE_WAIT, relay.revoke(t)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::warn!(target = ?t, error = %e,
                "relay revoke failed; the relay's periodic re-check closes the socket instead"),
            Err(_) => tracing::warn!(target = ?t,
                "relay revoke timed out; the relay's periodic re-check closes the socket instead"),
        }
    }
}

/// The HTTP client this server calls the relay with: the platform's roots,
/// plus the PEM CA `CLOUD_TLS_CA` names when the relay's certificate is a
/// dev or private CA's (symmetric with the CLI's `[cloud] tls_ca`).
///
/// # Errors
///
/// The file does not read, or holds no PEM certificate; the message names
/// `CLOUD_TLS_CA` and the fix.
pub fn relay_http_client(tls_ca: Option<&std::path::Path>) -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut builder = reqwest::Client::builder()
        .user_agent("orrery-cloud")
        .timeout(std::time::Duration::from_secs(30));
    if let Some(path) = tls_ca {
        let pem = std::fs::read(path).map_err(|e| {
            format!(
                "CLOUD_TLS_CA = {}: {e}
  fix: name a PEM CA file this server can read, or unset CLOUD_TLS_CA",
                path.display()
            )
        })?;
        let certs = reqwest::Certificate::from_pem_bundle(&pem)
            .ok()
            .filter(|c| !c.is_empty())
            .ok_or_else(|| {
                format!(
                    "CLOUD_TLS_CA = {}: no `-----BEGIN CERTIFICATE-----` in it
  fix: name the CA's PEM file (`orrery-relay gen-dev-cert` writes `ca.pem`)",
                    path.display()
                )
            })?;
        builder = builder.tls_certs_merge(certs);
    }
    builder
        .build()
        .map_err(|e| format!("relay http client: {e}"))
}

/// The relay over HTTP. `base` is its Service (any replica); with presence
/// ([`RelayHint::use_presence`]) a hint goes to the replica holding the
/// machine first, and a revoke reaches every replica holding a machine.
pub struct HttpRelayHint {
    base: String,
    token: String,
    http: reqwest::Client,
    presence: std::sync::OnceLock<crate::db::Db>,
}

impl HttpRelayHint {
    pub fn new(base: String, token: String, http: reqwest::Client) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
            token,
            http,
            presence: std::sync::OnceLock::new(),
        }
    }

    async fn post(&self, base: &str, path: &str, body: &serde_json::Value) -> Result<(), String> {
        let resp = self
            .http
            .post(format!("{}{path}", base.trim_end_matches('/')))
            .bearer_auth(&self.token)
            .json(body)
            .send()
            .await
            .map_err(|e| format!("relay {path}: {e}"))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(format!("relay {path}: HTTP {}", resp.status()))
        }
    }

    /// Where to send something for `machine` (the replica holding it, then
    /// the Service), or for everyone (`None`: each replica holding a machine,
    /// then the Service).
    async fn targets(&self, machine: Option<&str>) -> Vec<String> {
        let mut urls = match self.presence.get() {
            Some(db) => {
                let machine = machine.map(str::to_owned);
                db.call(move |c| {
                    let mut st = c.prepare(
                        "SELECT DISTINCT relay_url FROM machines
                         WHERE relay_online = 1 AND relay_url IS NOT NULL AND (?1 IS NULL OR id = ?1)",
                    )?;
                    let urls = st
                        .query_map([&machine], |r| r.get::<_, String>(0))?
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(urls)
                })
                .await
                .unwrap_or_default()
            }
            None => Vec::new(),
        };
        urls.push(self.base.clone());
        urls.dedup();
        urls
    }
}

#[async_trait]
impl RelayHint for HttpRelayHint {
    async fn hint(&self, machine_id: &str, what: &str) -> Result<(), String> {
        let body = serde_json::json!({ "machine_id": machine_id, "what": what });
        let mut last = Err("relay hint: nowhere to send it".to_owned());
        for url in self.targets(Some(machine_id)).await {
            last = self.post(&url, "/hint", &body).await;
            if last.is_ok() {
                break;
            }
        }
        last
    }

    /// A machine: the replica holding it (its clients on other replicas are
    /// carried through it), else everyone. A token or an account: everyone,
    /// since its clients may sit on any replica; ok when one took it.
    async fn revoke(&self, target: &RevokeTarget) -> Result<(), String> {
        let body = target.body();
        if let RevokeTarget::MachineId(m) = target
            && let Some(holder) = self.targets(Some(m)).await.into_iter().next()
            && holder != self.base
            && self.post(&holder, "/revoke", &body).await.is_ok()
        {
            return Ok(());
        }
        let mut result = Err("relay /revoke: nowhere to send it".to_owned());
        for url in self.targets(None).await {
            let sent = self.post(&url, "/revoke", &body).await;
            if result.is_err() {
                result = sent;
            }
        }
        result
    }

    fn use_presence(&self, db: &crate::db::Db) {
        let _ = self.presence.set(db.clone());
    }
}

/// No relay configured: nodes find their work at the next heartbeat.
pub struct NoHint;

#[async_trait]
impl RelayHint for NoHint {
    async fn hint(&self, _machine_id: &str, _what: &str) -> Result<(), String> {
        Err("no relay configured".into())
    }

    /// No relay, no open sockets to close.
    async fn revoke(&self, _target: &RevokeTarget) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryHint {
    pub sent: Mutex<Vec<(String, String)>>,
    /// Every `/revoke` asked for, in order.
    pub revoked: Mutex<Vec<RevokeTarget>>,
}

#[async_trait]
impl RelayHint for MemoryHint {
    async fn hint(&self, machine_id: &str, what: &str) -> Result<(), String> {
        self.sent
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((machine_id.into(), what.into()));
        Ok(())
    }

    async fn revoke(&self, target: &RevokeTarget) -> Result<(), String> {
        self.revoked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(target.clone());
        Ok(())
    }
}
