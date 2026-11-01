//! The three ways to sign an Anthropic request, over one named grant.
//!
//! | method | stored under | env | header |
//! |---|---|---|---|
//! | API key | `anthropic` | `ANTHROPIC_API_KEY` | `x-api-key` |
//! | auth token | `anthropic.token` | `ANTHROPIC_AUTH_TOKEN` | `Authorization: Bearer` |
//! | OAuth | `anthropic.oauth` (`{access, refresh, expires_ms}`) | none | `Authorization: Bearer` + the `oauth-2025-04-20` beta |
//!
//! The provider never reads a key off disk or out of config. It asks a
//! [`CredStore`] for a grant by name; what is behind the name is the host's
//! business (decision 0003: the configured `apiKey`, then stored grants, then
//! the declared variables).
//!
//! Which one signs: the `auth` setting when configuration pinned one
//! (`api-key`, `token`, `oauth`), otherwise the first that is present in the
//! order above.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::ProviderSettings;
use orrery_ext_api::{BrokerError, CredUse};
use orrery_oauth::OAuthAuth;
use orrery_proto::{Field, FieldKind, Surface, SurfaceKind};
use orrery_provider::{
    AuthCtx, AuthMethod, AuthState, AuthVar, EitherAuth, ProviderAuth, ProviderError,
};

pub use orrery_ext_api::creds::{
    BrokerCredStore, CredStore, EnvCredStore, LayeredCredStore, MemoryCredStore,
};

/// The part of the grant an auth token (sent as Bearer) is stored under.
pub const TOKEN_PART: &str = "token";

/// The API key variable.
pub const KEY_VARS: &[AuthVar] = &[AuthVar::secret("ANTHROPIC_API_KEY")];
/// The auth-token variable, stored under `<grant>.token`.
pub const TOKEN_VARS: &[AuthVar] = &[AuthVar {
    name: "ANTHROPIC_AUTH_TOKEN",
    key: TOKEN_PART,
    required: false,
    secret: true,
}];
/// Every variable this provider reads, for the def.
pub const VARS: &[AuthVar] = &[
    AuthVar::secret("ANTHROPIC_API_KEY"),
    AuthVar {
        name: "ANTHROPIC_AUTH_TOKEN",
        key: TOKEN_PART,
        required: false,
        secret: true,
    },
];

/// The API-key method.
pub const API_KEY: AuthMethod = AuthMethod::api_key("api-key", "Paste an API key", KEY_VARS);
/// The auth-token method.
pub const AUTH_TOKEN: AuthMethod = AuthMethod::new(
    "token",
    "Paste an auth token (sent as Bearer)",
    "bearer",
    TOKEN_VARS,
);

/// A broker refusal, in the vocabulary a provider reports.
#[must_use]
pub fn store_error(e: BrokerError) -> ProviderError {
    ProviderError::Auth(e.to_string())
}

/// What a client is told when nothing can sign a request.
#[must_use]
pub fn missing_reason(grant: &str) -> String {
    format!(
        "no credential for `{grant}`: run `/providers {grant}` (or `orrery providers add {grant}`), \
         or set ANTHROPIC_API_KEY"
    )
}

/// A key or token pasted by hand, stored under the grant or one of its parts.
#[derive(Clone)]
pub struct ApiKeyAuth {
    grant: String,
    part: Option<&'static str>,
    store: Arc<dyn CredStore>,
}

impl std::fmt::Debug for ApiKeyAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the store's contents.
        f.debug_struct("ApiKeyAuth")
            .field("grant", &self.grant)
            .field("part", &self.part)
            .finish_non_exhaustive()
    }
}

const KEY_METHODS: &[AuthMethod] = &[API_KEY];
const TOKEN_METHODS: &[AuthMethod] = &[AUTH_TOKEN];

impl ApiKeyAuth {
    /// An API key under the grant itself (`x-api-key`).
    #[must_use]
    pub fn new(grant: impl Into<String>, store: Arc<dyn CredStore>) -> Self {
        Self {
            grant: grant.into(),
            part: None,
            store,
        }
    }

    /// An auth token under `<grant>.token` (`Authorization: Bearer`).
    #[must_use]
    pub fn token(grant: impl Into<String>, store: Arc<dyn CredStore>) -> Self {
        Self {
            grant: grant.into(),
            part: Some(TOKEN_PART),
            store,
        }
    }

    fn name(&self) -> String {
        match self.part {
            Some(part) => format!("{}.{part}", self.grant),
            None => self.grant.clone(),
        }
    }

    /// The value, when there is one.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when it is not set.
    pub async fn key(&self) -> Result<String, ProviderError> {
        self.get()
            .await?
            .ok_or_else(|| ProviderError::Auth(missing_reason(&self.grant)))
    }

    /// The value, or `None`.
    ///
    /// # Errors
    ///
    /// Only for an unreachable store.
    pub async fn get(&self) -> Result<Option<String>, ProviderError> {
        Ok(self
            .store
            .get(&self.name())
            .await
            .map_err(store_error)?
            .filter(|v| !v.trim().is_empty()))
    }

    fn form(&self) -> Surface {
        let label = match self.part {
            Some(_) => format!("Anthropic auth token for `{}`", self.grant),
            None => format!("Anthropic API key for `{}`", self.grant),
        };
        Surface::new(SurfaceKind::Form {
            fields: vec![Field {
                name: "api_key".to_owned(),
                label,
                // Secret, so no client echoes it into a transcript.
                kind: FieldKind::Secret {},
                required: true,
                default: None,
            }],
            submit: "Save".to_owned(),
        })
    }
}

#[async_trait]
impl ProviderAuth for ApiKeyAuth {
    fn methods(&self) -> &[AuthMethod] {
        match self.part {
            Some(_) => TOKEN_METHODS,
            None => KEY_METHODS,
        }
    }

    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(match self.get().await? {
            // A key names no account and never expires; saying so beats a
            // paid round trip to answer a UI question.
            Some(_) => AuthState::Ready {
                account: None,
                expires_at: None,
            },
            None => AuthState::NeedsLogin {
                reason: missing_reason(&self.grant),
            },
        })
    }

    async fn login(&self, ctx: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        let answer = ctx.ask(self.form()).await?;
        let key = answer
            .get("api_key")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .trim();
        if key.is_empty() {
            return Err(ProviderError::Auth(
                "nothing was provided; nothing was stored".to_owned(),
            ));
        }
        self.store
            .put(&self.name(), key)
            .await
            .map_err(store_error)?;
        self.state().await
    }

    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        // Nothing to renew; idempotent by construction.
        self.state().await
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        self.store.clear(&self.name()).await.map_err(store_error)
    }
}

/// Which method configuration pinned with `auth = "…"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pinned {
    /// `x-api-key`.
    ApiKey,
    /// `ANTHROPIC_AUTH_TOKEN` as Bearer.
    Token,
    /// The OAuth record.
    OAuth,
}

impl Pinned {
    /// Read the `auth` setting.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] for a value that is not a method, naming
    /// the ones that are.
    pub fn from_settings(settings: &ProviderSettings) -> Result<Option<Self>, ProviderError> {
        match settings.get("auth").map(str::trim) {
            None | Some("") => Ok(None),
            Some("api-key" | "apiKey" | "key") => Ok(Some(Self::ApiKey)),
            Some("token" | "bearer") => Ok(Some(Self::Token)),
            Some("oauth") => Ok(Some(Self::OAuth)),
            Some(other) => Err(ProviderError::BadRequest(format!(
                "`auth = \"{other}\"` is not a way to sign in to Anthropic: use \"api-key\", \
                 \"token\" or \"oauth\" in [providers.anthropic]"
            ))),
        }
    }
}

/// What signs one request.
#[derive(Clone, PartialEq, Eq)]
pub enum Credential {
    /// `x-api-key`.
    ApiKey(String),
    /// `Authorization: Bearer`, from an auth token.
    Bearer(String),
    /// `Authorization: Bearer` plus the OAuth beta.
    OAuth(String),
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::ApiKey(_) => "ApiKey(••••)",
            Self::Bearer(_) => "Bearer(••••)",
            Self::OAuth(_) => "OAuth(••••)",
        })
    }
}

impl Credential {
    /// Whether this is the OAuth token, which needs the OAuth beta.
    #[must_use]
    pub fn is_oauth(&self) -> bool {
        matches!(self, Self::OAuth(_))
    }

    /// The auth header, as `(name, value)`.
    #[must_use]
    pub fn header(&self) -> (&'static str, String) {
        match self {
            Self::ApiKey(k) => ("x-api-key", k.clone()),
            Self::Bearer(t) | Self::OAuth(t) => ("authorization", format!("Bearer {t}")),
        }
    }
}

/// Picks the credential for each request.
pub struct Signer {
    grant: String,
    key: ApiKeyAuth,
    token: ApiKeyAuth,
    oauth: Arc<OAuthAuth>,
    pinned: Option<Pinned>,
}

impl std::fmt::Debug for Signer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Signer")
            .field("grant", &self.grant)
            .field("pinned", &self.pinned)
            .finish_non_exhaustive()
    }
}

impl Signer {
    /// A signer over the three halves.
    #[must_use]
    pub fn new(
        grant: impl Into<String>,
        store: Arc<dyn CredStore>,
        oauth: Arc<OAuthAuth>,
        pinned: Option<Pinned>,
    ) -> Self {
        let grant = grant.into();
        Self {
            key: ApiKeyAuth::new(grant.clone(), Arc::clone(&store)),
            token: ApiKeyAuth::token(grant.clone(), store),
            grant,
            oauth,
            pinned,
        }
    }

    /// The credential for the next request, renewing an OAuth token that has
    /// less than five minutes left.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when nothing can sign it, naming where to fix it.
    pub async fn credential(&self) -> Result<Credential, ProviderError> {
        match self.pinned {
            Some(Pinned::ApiKey) => return self.key.key().await.map(Credential::ApiKey),
            Some(Pinned::Token) => {
                return self.token.get().await?.map(Credential::Bearer).ok_or_else(|| {
                    ProviderError::Auth(format!(
                        "no auth token for `{g}`: set ANTHROPIC_AUTH_TOKEN, or run `/providers {g}`",
                        g = self.grant
                    ))
                });
            }
            Some(Pinned::OAuth) => return self.oauth.access_token().await.map(Credential::OAuth),
            None => {}
        }
        if let Some(key) = self.key.get().await? {
            return Ok(Credential::ApiKey(key));
        }
        if let Some(token) = self.token.get().await? {
            return Ok(Credential::Bearer(token));
        }
        if self.oauth.record().await?.is_some() {
            return self.oauth.access_token().await.map(Credential::OAuth);
        }
        Err(ProviderError::Auth(missing_reason(&self.grant)))
    }

    /// Which credential signs the next request, by name and place only: what
    /// a provider in its own process asks the host to put in (decision 0066
    /// (b)). The same order as [`Signer::credential`], read with `has`, never
    /// a value; a host that cannot say gets the API key, which it also
    /// resolves from `ANTHROPIC_API_KEY`, and names what is missing.
    pub async fn cred_use(&self) -> CredUse {
        let key = CredUse::header(self.grant.clone(), "x-api-key", None);
        let token = CredUse::header(
            format!("{}.{TOKEN_PART}", self.grant),
            "authorization",
            Some("Bearer"),
        );
        let oauth = CredUse::oauth(format!("{}{}", self.grant, orrery_oauth::GRANT_SUFFIX));
        match self.pinned {
            Some(Pinned::ApiKey) => return key,
            Some(Pinned::Token) => return token,
            Some(Pinned::OAuth) => return oauth,
            None => {}
        }
        for cred in [&key, &token, &oauth] {
            if self.key.store.has(cred.name()).await.unwrap_or(false) {
                return cred.clone();
            }
        }
        key
    }
}

/// The three ways in, offered as one [`ProviderAuth`].
#[must_use]
pub fn sign_in(grant: &str, store: &Arc<dyn CredStore>, oauth: Arc<OAuthAuth>) -> EitherAuth {
    EitherAuth::new("How do you want to sign in to Anthropic?")
        .or(API_KEY, Arc::new(ApiKeyAuth::new(grant, Arc::clone(store))))
        .or(
            AUTH_TOKEN,
            Arc::new(ApiKeyAuth::token(grant, Arc::clone(store))),
        )
        .or(crate::oauth::METHOD, oauth)
}
