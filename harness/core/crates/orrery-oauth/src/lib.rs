//! OAuth 2 authorization code with PKCE, for provider extensions.
//!
//! **This crate is not an extension.** It ships no `orrery.toml`, contributes
//! nothing and is never loaded. A provider that offers a sign-in declares its
//! [`OAuthShape`] — authorize and token URLs, scopes, the loopback redirect —
//! and hands it to [`OAuthAuth`], which is a
//! [`ProviderAuth`](orrery_provider::ProviderAuth).
//!
//! # No borrowed identities (decision 0003, point 7)
//!
//! The client id is **configuration**: `[providers.<name>] oauthClientId`
//! (`oauth_client_id` in the settings a provider is handed). Orrery ships no
//! other product's client id and sends no other client's user-agent. When the
//! id is not set the method is still listed, and signing in fails with a
//! message that names the key to set.
//!
//! # The flow
//!
//! 1. A PKCE `S256` pair and a random `state`.
//! 2. A listener on `127.0.0.1:<redirect_port>`, answering `redirect_path`.
//! 3. The authorize URL goes to the person through
//!    [`AuthCtx::notify`](orrery_provider::AuthCtx::notify); at the same time
//!    [`AuthCtx::ask`](orrery_provider::AuthCtx::ask) offers to take the
//!    address the browser ended on (or `code#state`) by paste, for a browser on
//!    another machine. Whichever answers first wins; a driver that cannot ask
//!    simply waits for the browser, up to the timeout.
//! 4. The code is exchanged at the token URL, as JSON or as a form, per the
//!    shape.
//! 5. The [`TokenRecord`] `{access, refresh, expires_ms}` is stored as one
//!    value under `<grant>.oauth`.
//!
//! [`OAuthAuth::access_token`] refreshes when less than five minutes are left,
//! once, however many passes ask at the same moment.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod callback;
pub mod pkce;
pub mod token;
pub mod url;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::creds::CredStore;
use orrery_ext_api::def::{OAuthDecl, ProviderSettings};
use orrery_proto::{Field, FieldKind, StackDir, Surface, SurfaceKind, TextStyle};
use orrery_provider::{AuthCtx, AuthMethod, AuthState, ProviderAuth, ProviderError};
use serde_json::{Map, Value};

pub use crate::callback::{Callback, Code, parse_pasted};
pub use crate::pkce::Pkce;
pub use crate::token::{Issuer, TokenRecord};

/// Refresh when less than this is left on the access token.
pub const REFRESH_MARGIN_MS: u64 = 5 * 60 * 1_000;
/// How long a sign-in waits for the browser before giving up.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// The settings key holding the client id (`oauthClientId` in `config.toml`).
pub const CLIENT_ID_KEY: &str = "oauth_client_id";
/// The settings key holding a client secret, for vendors whose installed-app
/// clients have one (`oauthClientSecret`; `$VAR` reads the environment).
pub const CLIENT_SECRET_KEY: &str = "oauth_client_secret";
/// The settings key overriding the redirect port, for a client registered
/// with a different one (`oauthRedirectPort`).
pub const REDIRECT_PORT_KEY: &str = "oauth_redirect_port";
/// The suffix of the grant the token record lives under.
pub const GRANT_SUFFIX: &str = ".oauth";

/// How the token endpoint wants its body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenBody {
    /// `application/json`.
    Json,
    /// `application/x-www-form-urlencoded`, which RFC 6749 specifies.
    Form,
}

/// What a provider declares about its OAuth: everything but the client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthShape {
    /// Where the person is sent to approve.
    pub authorize_url: String,
    /// Where a code (or a refresh token) is exchanged.
    pub token_url: String,
    /// What is asked for, joined with spaces on the wire.
    pub scopes: Vec<String>,
    /// The loopback port the redirect URI names. `0` takes any free port.
    pub redirect_port: u16,
    /// The path the redirect URI names, e.g. `/callback`.
    pub redirect_path: String,
    /// How the token endpoint wants its body.
    pub token_body: TokenBody,
    /// Extra query parameters on the authorize URL (`access_type=offline`).
    pub authorize_params: Vec<(String, String)>,
    /// Whether the code exchange also carries `state`, for servers that
    /// require it.
    pub state_in_exchange: bool,
}

impl OAuthShape {
    /// A shape with no extra parameters.
    #[must_use]
    pub fn new(
        authorize_url: impl Into<String>,
        token_url: impl Into<String>,
        scopes: &[&str],
        redirect_port: u16,
        redirect_path: impl Into<String>,
        token_body: TokenBody,
    ) -> Self {
        Self {
            authorize_url: authorize_url.into(),
            token_url: token_url.into(),
            scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
            redirect_port,
            redirect_path: redirect_path.into(),
            token_body,
            authorize_params: Vec::new(),
            state_in_exchange: false,
        }
    }

    /// The shape a provider declared as data ([`OAuthDecl`]).
    #[must_use]
    pub fn from_decl(decl: &OAuthDecl) -> Self {
        Self {
            authorize_url: decl.authorize_url.clone(),
            token_url: decl.token_url.clone(),
            scopes: decl.scopes.clone(),
            redirect_port: decl.redirect_port,
            redirect_path: decl.redirect_path.clone(),
            token_body: if decl.form {
                TokenBody::Form
            } else {
                TokenBody::Json
            },
            authorize_params: decl.authorize_params.clone(),
            state_in_exchange: decl.state_in_exchange,
        }
    }

    /// This shape as data, for a provider in its own process to declare and
    /// the host to run.
    #[must_use]
    pub fn decl(&self) -> OAuthDecl {
        OAuthDecl {
            authorize_url: self.authorize_url.clone(),
            token_url: self.token_url.clone(),
            scopes: self.scopes.clone(),
            redirect_port: self.redirect_port,
            redirect_path: self.redirect_path.clone(),
            form: self.token_body == TokenBody::Form,
            authorize_params: self.authorize_params.clone(),
            state_in_exchange: self.state_in_exchange,
        }
    }

    /// Add a query parameter to the authorize URL.
    #[must_use]
    pub fn with_authorize_param(
        mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.authorize_params.push((key.into(), value.into()));
        self
    }

    /// Send `state` with the code exchange too.
    #[must_use]
    pub fn with_state_in_exchange(mut self) -> Self {
        self.state_in_exchange = true;
        self
    }

    /// The redirect URI for a listener on `port`.
    #[must_use]
    pub fn redirect_uri(&self, port: u16) -> String {
        format!("http://localhost:{port}{}", self.redirect_path)
    }

    /// The URL the person opens.
    #[must_use]
    pub fn authorize_url_for(
        &self,
        client_id: &str,
        pkce: &Pkce,
        state: &str,
        redirect_uri: &str,
    ) -> String {
        let mut pairs: Vec<(&str, String)> = vec![
            ("response_type", "code".to_owned()),
            ("client_id", client_id.to_owned()),
            ("redirect_uri", redirect_uri.to_owned()),
            ("scope", self.scopes.join(" ")),
            ("code_challenge", pkce.challenge.clone()),
            ("code_challenge_method", "S256".to_owned()),
            ("state", state.to_owned()),
        ];
        for (k, v) in &self.authorize_params {
            pairs.push((k.as_str(), v.clone()));
        }
        let sep = if self.authorize_url.contains('?') {
            '&'
        } else {
            '?'
        };
        format!("{}{sep}{}", self.authorize_url, url::form(&pairs))
    }
}

/// The client, as configuration named it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct OAuthClient {
    /// `oauthClientId`.
    pub id: Option<String>,
    /// `oauthClientSecret`, resolved.
    pub secret: Option<String>,
    /// `oauthRedirectPort`, when it overrides the shape's.
    pub redirect_port: Option<u16>,
}

impl std::fmt::Debug for OAuthClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthClient")
            .field("id", &self.id)
            .field("secret", &self.secret.is_some())
            .field("redirect_port", &self.redirect_port)
            .finish()
    }
}

impl OAuthClient {
    /// A client with this id.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            ..Self::default()
        }
    }

    /// Read `oauth_client_id`, `oauth_client_secret` and
    /// `oauth_redirect_port` from a provider's settings.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] for a redirect port that is not a port.
    pub fn from_settings(settings: &ProviderSettings) -> Result<Self, ProviderError> {
        let text = |k: &str| {
            settings
                .get(k)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        let secret = text(CLIENT_SECRET_KEY).and_then(|v| match v.strip_prefix('$') {
            Some(var) => std::env::var(var.trim_matches(|c| c == '{' || c == '}'))
                .ok()
                .filter(|s| !s.trim().is_empty()),
            None => Some(v),
        });
        let redirect_port = match text(REDIRECT_PORT_KEY) {
            None => None,
            Some(p) => Some(p.parse::<u16>().map_err(|_| {
                ProviderError::BadRequest(format!(
                    "`oauthRedirectPort` must be a port number (0-65535), not `{p}`"
                ))
            })?),
        };
        Ok(Self {
            id: text(CLIENT_ID_KEY),
            secret,
            redirect_port,
        })
    }
}

/// Unix milliseconds, replaceable in a test.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

fn system_clock() -> Clock {
    Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    })
}

/// The workspace pins rustls with `ring` and no provider from reqwest, so
/// somebody has to install one. `install_default` failing means another crate
/// already did, which is the outcome wanted.
fn install_crypto_provider() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// An OAuth sign-in for one provider, over its credential store.
pub struct OAuthAuth {
    shape: OAuthShape,
    client: OAuthClient,
    store: Arc<dyn CredStore>,
    provider: String,
    grant: String,
    methods: [AuthMethod; 1],
    http: reqwest::Client,
    clock: Clock,
    timeout: Duration,
    /// One refresh at a time: two passes renewing at once must not spend the
    /// refresh token twice.
    refreshing: tokio::sync::Mutex<()>,
}

impl std::fmt::Debug for OAuthAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthAuth")
            .field("provider", &self.provider)
            .field("grant", &self.grant)
            .field("client", &self.client)
            .finish_non_exhaustive()
    }
}

impl OAuthAuth {
    /// A sign-in for `provider` (its id, which is also its grant), offered as
    /// `method`. The record is stored under `<provider>.oauth`.
    #[must_use]
    pub fn new(
        method: AuthMethod,
        shape: OAuthShape,
        client: OAuthClient,
        store: Arc<dyn CredStore>,
        provider: impl Into<String>,
    ) -> Self {
        install_crypto_provider();
        let provider = provider.into();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            // Our own name. Never another client's.
            .user_agent(concat!("orrery-oauth/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();
        Self {
            grant: format!("{provider}{GRANT_SUFFIX}"),
            provider,
            shape,
            client,
            store,
            methods: [method],
            http,
            clock: system_clock(),
            timeout: DEFAULT_TIMEOUT,
            refreshing: tokio::sync::Mutex::new(()),
        }
    }

    /// Wait this long for the browser.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Use another clock (unix milliseconds).
    #[must_use]
    pub fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    /// The store name the record lives under.
    #[must_use]
    pub fn grant(&self) -> &str {
        &self.grant
    }

    /// The declared shape.
    #[must_use]
    pub fn shape(&self) -> &OAuthShape {
        &self.shape
    }

    fn now(&self) -> u64 {
        (self.clock)()
    }

    /// The configured client id, or the message that says how to set one.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] naming `oauthClientId` in `[providers.<name>]`.
    pub fn client_id(&self) -> Result<&str, ProviderError> {
        self.client
            .id
            .as_deref()
            .ok_or_else(|| ProviderError::Auth(self.no_client()))
    }

    fn no_client(&self) -> String {
        format!(
            "OAuth sign-in needs your own OAuth client: set `oauthClientId` in \
             `[providers.{}]` to the client id you registered with the vendor \
             (Orrery ships none), or choose another way to sign in",
            self.provider
        )
    }

    fn not_signed_in(&self) -> String {
        format!(
            "not signed in to `{p}` with OAuth: run `/providers {p}` (or `orrery providers add {p}`)",
            p = self.provider
        )
    }

    /// The stored record, when there is one.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] for an unreachable store or an unreadable record.
    pub async fn record(&self) -> Result<Option<TokenRecord>, ProviderError> {
        let stored = self
            .store
            .get(&self.grant)
            .await
            .map_err(|e| ProviderError::Auth(e.to_string()))?;
        match stored {
            Some(s) if !s.trim().is_empty() => TokenRecord::from_json(&s, &self.provider).map(Some),
            _ => Ok(None),
        }
    }

    async fn save(&self, record: &TokenRecord) -> Result<(), ProviderError> {
        self.store
            .put(&self.grant, &record.to_json()?)
            .await
            .map_err(|e| ProviderError::Auth(e.to_string()))
    }

    fn fresh(&self, record: &TokenRecord) -> bool {
        !due(record, self.now())
    }

    /// The access token to sign a request with, refreshed first when less
    /// than five minutes are left.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when not signed in, or when renewal failed —
    /// the message says to sign in again.
    pub async fn access_token(&self) -> Result<String, ProviderError> {
        let record = self
            .record()
            .await?
            .ok_or_else(|| ProviderError::Auth(self.not_signed_in()))?;
        if self.fresh(&record) {
            return Ok(record.access);
        }
        Ok(self.renew(&record.access, false).await?.access)
    }

    /// Renew under the lock. `seen` is the access token the caller held: when
    /// the stored one differs, somebody else already renewed and that answer
    /// is used instead of spending the refresh token again.
    async fn renew(&self, seen: &str, force: bool) -> Result<TokenRecord, ProviderError> {
        let _one = self.refreshing.lock().await;
        let current = self
            .record()
            .await?
            .ok_or_else(|| ProviderError::Auth(self.not_signed_in()))?;
        if current.access != seen && self.fresh(&current) {
            return Ok(current);
        }
        if !force && self.fresh(&current) {
            return Ok(current);
        }
        let refresh = current.refresh.clone().ok_or_else(|| {
            ProviderError::Auth(format!(
                "the OAuth token for `{p}` has expired and cannot be renewed: sign in again \
                 with `/providers {p}`",
                p = self.provider
            ))
        })?;
        let client_id = self.client_id()?.to_owned();
        let fields: Vec<(&'static str, String)> =
            refresh_fields(&refresh, &client_id, self.client.secret.as_deref());
        let (http, url, kind) = (
            self.http.clone(),
            self.shape.token_url.clone(),
            self.shape.token_body,
        );
        let (store, grant, now) = (Arc::clone(&self.store), self.grant.clone(), self.now());
        let issuer = current.issuer.clone().or_else(|| self.issuer());
        // Detached: once the issuer has rotated the refresh token, the new
        // one is saved even if Esc drops this call; the old one is spent.
        let renewed = tokio::spawn(async move {
            let body = post_token(&http, &url, kind, &fields)
                .await
                .map_err(RenewFailed::Post)?;
            let mut record = TokenRecord::from_response(&body, now, Some(refresh))
                .map_err(RenewFailed::Other)?;
            record.issuer = issuer;
            let json = record.to_json().map_err(RenewFailed::Other)?;
            store
                .put(&grant, &json)
                .await
                .map_err(|e| RenewFailed::Other(ProviderError::Auth(e.to_string())))?;
            Ok(record)
        })
        .await
        .unwrap_or_else(|e| {
            Err(RenewFailed::Other(ProviderError::Auth(format!(
                "the token renewal stopped: {e}"
            ))))
        });
        match renewed {
            Ok(record) => Ok(record),
            Err(why) => {
                // Another `orrery` may have renewed first and spent the
                // refresh token this one held: its answer is in the store.
                if let Ok(Some(now)) = self.record().await
                    && now.access != current.access
                    && self.fresh(&now)
                {
                    return Ok(now);
                }
                Err(match why {
                    RenewFailed::Post(e) => ProviderError::Auth(format!(
                        "could not renew the OAuth token for `{p}` ({e}): sign in again with \
                         `/providers {p}`",
                        p = self.provider
                    )),
                    RenewFailed::Other(e) => e,
                })
            }
        }
    }

    /// Who a record this sign-in makes was issued by.
    fn issuer(&self) -> Option<Issuer> {
        Some(Issuer {
            token_url: self.shape.token_url.clone(),
            client_id: self.client.id.clone()?,
            client_secret: self.client.secret.clone(),
            form: self.shape.token_body == TokenBody::Form,
        })
    }

    /// Exchange an authorization code for a token record. Does not store it.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when the token endpoint refused.
    pub async fn exchange(
        &self,
        code: &str,
        state: &str,
        verifier: &str,
        redirect_uri: &str,
    ) -> Result<TokenRecord, ProviderError> {
        let mut fields = vec![
            ("grant_type", "authorization_code".to_owned()),
            ("code", code.to_owned()),
            ("redirect_uri", redirect_uri.to_owned()),
            ("client_id", self.client_id()?.to_owned()),
            ("code_verifier", verifier.to_owned()),
        ];
        if self.shape.state_in_exchange {
            fields.push(("state", state.to_owned()));
        }
        if let Some(secret) = &self.client.secret {
            fields.push(("client_secret", secret.clone()));
        }
        let body = self.post_token(&fields).await?;
        let mut record = TokenRecord::from_response(&body, self.now(), None)?;
        record.issuer = self.issuer();
        Ok(record)
    }

    async fn post_token(&self, fields: &[(&str, String)]) -> Result<Value, ProviderError> {
        post_token(
            &self.http,
            &self.shape.token_url,
            self.shape.token_body,
            fields,
        )
        .await
    }
}

/// Why a detached renewal failed: the token endpoint, or anything after it.
enum RenewFailed {
    Post(ProviderError),
    Other(ProviderError),
}

/// POST `fields` to the token endpoint and read its answer.
async fn post_token(
    http: &reqwest::Client,
    url: &str,
    kind: TokenBody,
    fields: &[(&str, String)],
) -> Result<Value, ProviderError> {
    let (content_type, body) = token_body(kind, fields);
    let request = http
        .post(url)
        .header("accept", "application/json")
        .header("content-type", content_type)
        .body(body);
    let response = request.send().await.map_err(|e| {
        ProviderError::Connection(format!("the token endpoint could not be reached: {e}"))
    })?;
    let status = response.status().as_u16();
    let text = response.text().await.map_err(|e| {
        ProviderError::Connection(format!("the token endpoint's answer was cut off: {e}"))
    })?;
    token_answer(status, &text)
}

/// The request that renews a stored record, at the endpoint that issued it.
#[derive(Clone, PartialEq, Eq)]
pub struct Renewal {
    /// The issuer's token endpoint.
    pub url: String,
    /// The body's media type.
    pub content_type: &'static str,
    /// The body. It carries the refresh token: never log it.
    pub body: String,
}

impl std::fmt::Debug for Renewal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Renewal")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// Whether `record` should be renewed before it signs anything at `now_ms`.
#[must_use]
pub fn due(record: &TokenRecord, now_ms: u64) -> bool {
    record.expires_ms <= now_ms.saturating_add(REFRESH_MARGIN_MS)
}

/// The renewal of `record`, for a caller that sends it itself — the host,
/// which renews on an extension's behalf (decision 0066 (b)).
///
/// # Errors
///
/// [`ProviderError::Auth`] for a record with no refresh token or no issuer;
/// `name` is the grant the message tells the person to sign in to again.
pub fn renewal(record: &TokenRecord, name: &str) -> Result<Renewal, ProviderError> {
    let again = |why: &str| {
        ProviderError::Auth(format!(
            "the OAuth token under `{name}` has expired and {why}: sign in again with `/providers`"
        ))
    };
    let refresh = record
        .refresh
        .as_deref()
        .ok_or_else(|| again("has no refresh token"))?;
    let issuer = record
        .issuer
        .as_ref()
        .ok_or_else(|| again("does not say who issued it"))?;
    let fields = refresh_fields(refresh, &issuer.client_id, issuer.client_secret.as_deref());
    let kind = if issuer.form {
        TokenBody::Form
    } else {
        TokenBody::Json
    };
    let (content_type, body) = token_body(kind, &fields);
    Ok(Renewal {
        url: issuer.token_url.clone(),
        content_type,
        body,
    })
}

/// The record a renewal's answer makes, keeping the old refresh token and
/// the issuer when the answer leaves them out.
///
/// # Errors
///
/// [`ProviderError::Auth`] when the endpoint refused or answered no token.
pub fn renewed(
    previous: &TokenRecord,
    status: u16,
    text: &str,
    now_ms: u64,
) -> Result<TokenRecord, ProviderError> {
    let body = token_answer(status, text)?;
    let mut record = TokenRecord::from_response(&body, now_ms, previous.refresh.clone())?;
    record.issuer = previous.issuer.clone();
    Ok(record)
}

/// The fields of a refresh-token grant.
fn refresh_fields(
    refresh: &str,
    client_id: &str,
    secret: Option<&str>,
) -> Vec<(&'static str, String)> {
    let mut fields = vec![
        ("grant_type", "refresh_token".to_owned()),
        ("refresh_token", refresh.to_owned()),
        ("client_id", client_id.to_owned()),
    ];
    if let Some(secret) = secret {
        fields.push(("client_secret", secret.to_owned()));
    }
    fields
}

/// A token request body, as the endpoint wants it: `(content-type, body)`.
fn token_body(kind: TokenBody, fields: &[(&str, String)]) -> (&'static str, String) {
    match kind {
        TokenBody::Json => {
            let object: Map<String, Value> = fields
                .iter()
                .map(|(k, v)| ((*k).to_owned(), Value::String(v.clone())))
                .collect();
            ("application/json", Value::Object(object).to_string())
        }
        TokenBody::Form => ("application/x-www-form-urlencoded", url::form(fields)),
    }
}

/// A token endpoint's answer, or why it refused.
fn token_answer(status: u16, text: &str) -> Result<Value, ProviderError> {
    let body: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let error = body
            .get("error")
            .and_then(|e| {
                e.as_str()
                    .or_else(|| e.get("message").and_then(Value::as_str))
            })
            .unwrap_or("no error named");
        let detail = body
            .get("error_description")
            .and_then(Value::as_str)
            .map(|d| format!(" ({d})"))
            .unwrap_or_default();
        return Err(ProviderError::Auth(format!(
            "the token endpoint refused (HTTP {status}): {error}{detail}"
        )));
    }
    if body.is_null() {
        return Err(ProviderError::Auth(
            "the token endpoint answered something that is not JSON".to_owned(),
        ));
    }
    Ok(body)
}

impl OAuthAuth {
    fn ready(record: &TokenRecord) -> AuthState {
        AuthState::Ready {
            account: None,
            expires_at: Some(record.expires_ms / 1_000),
        }
    }

    /// What the person is shown: the address to open, and what else they can do.
    fn open_surface(&self, url: &str, listening: Option<&str>, note: Option<&str>) -> Surface {
        let text = |value: String, style: TextStyle| {
            Surface::new(SurfaceKind::Text {
                value,
                style: Some(style),
            })
        };
        let mut children = vec![
            text(
                "Open this address in a browser and approve the sign-in:".to_owned(),
                TextStyle::Plain,
            ),
            text(url.to_owned(), TextStyle::Code),
        ];
        if let Some(listening) = listening {
            children.push(text(
                format!(
                    "Waiting for the browser at {listening}. If the browser is on another \
                     machine, paste the address it ends on (or `code#state`) instead."
                ),
                TextStyle::Muted,
            ));
        }
        if let Some(note) = note {
            children.push(text(note.to_owned(), TextStyle::Warning));
        }
        Surface::new(SurfaceKind::Stack {
            dir: StackDir::Column,
            title: Some(format!("Sign in to {}", self.provider)),
            collapsed: false,
            children,
        })
    }

    fn paste_form() -> Surface {
        Surface::new(SurfaceKind::Form {
            fields: vec![Field {
                name: "redirect".to_owned(),
                label: "The address the browser ended on, or code#state".to_owned(),
                // It carries a live authorization code.
                kind: FieldKind::Secret {},
                required: false,
                default: None,
            }],
            submit: "Continue".to_owned(),
        })
    }

    fn timed_out(&self) -> ProviderError {
        ProviderError::Auth(format!(
            "the sign-in timed out after {}s with no answer from the browser: run \
             `/providers {}` again",
            self.timeout.as_secs(),
            self.provider
        ))
    }
}

/// What a paste form answered, when it answered something.
fn pasted(answer: &Value) -> Option<String> {
    answer
        .get("redirect")
        .and_then(Value::as_str)
        .or_else(|| answer.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

#[async_trait]
impl ProviderAuth for OAuthAuth {
    fn methods(&self) -> &[AuthMethod] {
        &self.methods
    }

    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(match self.record().await? {
            None => AuthState::NeedsLogin {
                reason: if self.client.id.is_none() {
                    self.no_client()
                } else {
                    self.not_signed_in()
                },
            },
            // A record with a refresh token is usable: the next request renews it.
            Some(r) if r.expires_ms > self.now() || r.refresh.is_some() => Self::ready(&r),
            Some(_) => AuthState::Expired,
        })
    }

    async fn login(&self, ctx: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        let client_id = self.client_id()?.to_owned();
        let pkce = Pkce::new()?;
        let state = pkce::random_token(24)?;
        let port = self
            .client
            .redirect_port
            .unwrap_or(self.shape.redirect_port);

        let (callback, note) = match Callback::bind(port, &self.shape.redirect_path).await {
            Ok(cb) => (Some(cb), None),
            Err(e) => (
                None,
                Some(format!(
                    "Could not listen on port {port} ({e}): paste the address the browser ends on."
                )),
            ),
        };
        let redirect_uri = self
            .shape
            .redirect_uri(callback.as_ref().map_or(port, Callback::port));
        let url = self
            .shape
            .authorize_url_for(&client_id, &pkce, &state, &redirect_uri);
        ctx.notify(self.open_surface(
            &url,
            callback.as_ref().map(|_| redirect_uri.as_str()),
            note.as_deref(),
        ))
        .await;

        let ask = ctx.ask(Self::paste_form());
        let code = match callback {
            Some(callback) => {
                let waiting = tokio::time::timeout(self.timeout, callback.wait(&state));
                tokio::pin!(waiting);
                tokio::pin!(ask);
                tokio::select! {
                    got = &mut waiting => got.map_err(|_| self.timed_out())??,
                    answer = &mut ask => match answer.ok().as_ref().and_then(pasted) {
                        Some(text) => parse_pasted(&text, &state)?,
                        // Nobody to ask, or nothing pasted: the browser may
                        // still answer.
                        None => waiting.await.map_err(|_| self.timed_out())??,
                    },
                }
            }
            None => {
                let answer = ask.await?;
                let text = pasted(&answer).ok_or_else(|| {
                    ProviderError::Auth("nothing was pasted; nothing was stored".to_owned())
                })?;
                parse_pasted(&text, &state)?
            }
        };

        let record = self
            .exchange(&code.code, &state, &pkce.verifier, &redirect_uri)
            .await?;
        self.save(&record).await?;
        Ok(Self::ready(&record))
    }

    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        let Some(record) = self.record().await? else {
            return self.state().await;
        };
        let record = self.renew(&record.access, true).await?;
        Ok(Self::ready(&record))
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        self.store
            .clear(&self.grant)
            .await
            .map_err(|e| ProviderError::Auth(e.to_string()))
    }
}
