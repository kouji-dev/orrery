//! Everything outside the server, behind a trait: GitHub OAuth, mail, Web Push
//! and billing. Each has a real or log implementation for running, and a mock
//! that records calls for tests. No mock makes a network call.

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
    http: reqwest::Client,
}

impl GitHubWeb {
    pub fn new(client_id: String, client_secret: String, http: reqwest::Client) -> Self {
        Self {
            client_id,
            client_secret,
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
            "https://github.com/login/oauth/authorize?client_id={}&redirect_uri={}&scope={}&state={}",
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
            .post("https://github.com/login/oauth/access_token")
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
        let get = |url: &'static str| {
            self.http
                .get(url)
                .bearer_auth(&access)
                .header("user-agent", "orrery-cloud")
                .header("accept", "application/vnd.github+json")
                .send()
        };
        let user: User = get("https://api.github.com/user")
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("github user: {e}"))?
            .json()
            .await
            .map_err(|e| format!("github user: {e}"))?;
        let emails: Vec<Email> = match get("https://api.github.com/user/emails").await {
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
        tracing::info!(%to, %subject, %body, "mail (log sender; set SMTP_URL for real mail once SMTP lands)");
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

#[async_trait]
pub trait PushSender: Send + Sync {
    /// `payload` carries no session content: ids and a kind only.
    async fn send(&self, target: &PushTarget, payload: &str) -> Result<(), String>;
}

pub struct LogPush;

#[async_trait]
impl PushSender for LogPush {
    async fn send(&self, target: &PushTarget, payload: &str) -> Result<(), String> {
        tracing::info!(endpoint = %target.endpoint, %payload, "push (log sender; Web Push/VAPID not wired yet)");
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryPush {
    pub sent: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl PushSender for MemoryPush {
    async fn send(&self, target: &PushTarget, payload: &str) -> Result<(), String> {
        self.sent
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((target.endpoint.clone(), payload.into()));
        Ok(())
    }
}

// ---------------------------------------------------------------- Billing

/// Stripe-shaped billing: a customer per account, one subscription item per
/// instance (decision 0005: provider price + our fee, monthly).
#[async_trait]
pub trait BillingProvider: Send + Sync {
    fn name(&self) -> &'static str;
    async fn ensure_customer(
        &self,
        account_id: &str,
        email: Option<&str>,
    ) -> Result<String, String>;
    async fn add_item(
        &self,
        customer: &str,
        description: &str,
        amount_cents: i64,
        currency: &str,
    ) -> Result<String, String>;
    async fn end_item(&self, item_id: &str) -> Result<(), String>;
}

#[derive(Default)]
pub struct MockBilling {
    pub items: Mutex<Vec<MockItem>>,
}

#[derive(Clone, Debug)]
pub struct MockItem {
    pub id: String,
    pub customer: String,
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
    async fn add_item(
        &self,
        customer: &str,
        _d: &str,
        amount_cents: i64,
        _c: &str,
    ) -> Result<String, String> {
        let mut items = self.items.lock().unwrap_or_else(|p| p.into_inner());
        let id = format!("si_mock_{}", items.len() + 1);
        items.push(MockItem {
            id: id.clone(),
            customer: customer.into(),
            amount_cents,
            ended: false,
        });
        Ok(id)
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
