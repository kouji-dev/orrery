//! Google OAuth for the Gemini API, declared: the shape, never a client.
//!
//! Authorization code with PKCE over [`orrery_oauth`], with the person's own
//! OAuth client from `[providers.gemini] oauthClientId` (and
//! `oauthClientSecret`, which Google's desktop clients carry). Orrery ships no
//! client id (decision 0003, point 7). A request signed this way sends
//! `Authorization: Bearer <access>` instead of `x-goog-api-key`.
//!
//! Which one signs: `auth = "oauth"` pins OAuth; otherwise a key when there is
//! one, then the OAuth token.

use std::sync::Arc;

use orrery_ext_api::CredUse;
use orrery_ext_api::def::ProviderSettings;
use orrery_oauth::{OAuthAuth, OAuthClient, OAuthShape, TokenBody};
use orrery_openai_wire::auth::{CredStore, OptionalKeyAuth};
use orrery_provider::{AuthMethod, EitherAuth, ProviderError};

/// Where the person approves.
pub const AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
/// Where the code and refresh tokens are exchanged.
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// What is asked for.
pub const SCOPES: &[&str] = &[
    "https://www.googleapis.com/auth/generative-language",
    "https://www.googleapis.com/auth/cloud-platform",
];
/// The loopback port the redirect URI names by default. Google's desktop
/// clients accept any loopback port; `oauthRedirectPort` overrides it.
pub const REDIRECT_PORT: u16 = 54_546;
/// The loopback path the redirect URI names.
pub const REDIRECT_PATH: &str = "/callback";

/// The method as it is listed.
pub const METHOD: AuthMethod =
    AuthMethod::oauth("oauth", "Sign in with Google (your own OAuth client)");

/// The declared shape: a form body, and `access_type=offline` +
/// `prompt=consent` so Google issues a refresh token.
#[must_use]
pub fn shape() -> OAuthShape {
    OAuthShape::new(
        AUTHORIZE_URL,
        TOKEN_URL,
        SCOPES,
        REDIRECT_PORT,
        REDIRECT_PATH,
        TokenBody::Form,
    )
    .with_authorize_param("access_type", "offline")
    .with_authorize_param("prompt", "consent")
}

/// What a request signed with the OAuth record asks the host for, in its own
/// process: the host renews the record at the endpoint that issued it and
/// puts in `Authorization: Bearer`; neither token reaches the provider
/// (decision 0066 (b)). The def declares [`shape`] (`with_oauth`) so the host
/// runs the sign-in too.
#[must_use]
pub fn cred_use() -> CredUse {
    CredUse::oauth(format!("{}{}", crate::GRANT, orrery_oauth::GRANT_SUFFIX))
}

/// The OAuth half over `store`, its client read from `settings`.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] for an `oauthRedirectPort` that is not a port.
pub fn auth(
    store: Arc<dyn CredStore>,
    settings: &ProviderSettings,
) -> Result<OAuthAuth, ProviderError> {
    auth_with_shape(store, settings, shape())
}

/// The same over another shape: what a test points at loopback.
///
/// # Errors
///
/// As [`auth`].
pub fn auth_with_shape(
    store: Arc<dyn CredStore>,
    settings: &ProviderSettings,
    shape: OAuthShape,
) -> Result<OAuthAuth, ProviderError> {
    Ok(OAuthAuth::new(
        METHOD,
        shape,
        OAuthClient::from_settings(settings)?,
        store,
        crate::GRANT,
    ))
}

/// Both ways in, offered as one.
#[must_use]
pub fn sign_in(key: Arc<OptionalKeyAuth>, oauth: Arc<OAuthAuth>) -> EitherAuth {
    EitherAuth::new("How do you want to sign in to Gemini?")
        .or(crate::GEMINI_METHODS[0], key)
        .or(METHOD, oauth)
}

/// Whether configuration pinned OAuth with `auth = "oauth"`.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] for a value that is not a method.
pub fn pinned(settings: &ProviderSettings) -> Result<bool, ProviderError> {
    match settings.get("auth").map(str::trim) {
        None | Some("" | "api-key" | "apiKey" | "key") => Ok(false),
        Some("oauth") => Ok(true),
        Some(other) => Err(ProviderError::BadRequest(format!(
            "`auth = \"{other}\"` is not a way to sign in to Gemini: use \"api-key\" or \
             \"oauth\" in [providers.gemini]"
        ))),
    }
}

/// How the next request is signed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signed {
    /// A credential named for the transport to sign with: the API key in
    /// `x-goog-api-key`, or (through the host's broker) the OAuth record. The
    /// value never reaches this provider (decision 0066).
    Cred(CredUse),
    /// `Authorization: Bearer` from the OAuth record.
    Header(String, String),
}

impl Signed {
    /// Sign `req` this way.
    pub fn apply(self, req: &mut orrery_openai_wire::transport::HttpRequest) {
        match self {
            Self::Cred(cred) => req.cred = Some(cred),
            Self::Header(name, value) => req.headers.push((name, value)),
        }
    }
}

/// How to sign the next request: the API key by name (`x-goog-api-key`), or
/// the OAuth record — by name through the host's broker (`brokered`: the host
/// renews it and signs), else `Authorization: Bearer` from the record read
/// here (renewed when under five minutes are left).
///
/// # Errors
///
/// [`ProviderError::Auth`] when nothing can sign it, naming where to fix it.
pub async fn header(
    key: &OptionalKeyAuth,
    oauth: &OAuthAuth,
    pin_oauth: bool,
    brokered: bool,
) -> Result<Signed, ProviderError> {
    let bearer = |t: String| Signed::Header("authorization".to_owned(), format!("Bearer {t}"));
    if pin_oauth {
        if brokered {
            return Ok(Signed::Cred(cred_use()));
        }
        return oauth.access_token().await.map(bearer);
    }
    if let Some(cred) = key.cred("x-goog-api-key", None).await? {
        return Ok(Signed::Cred(cred));
    }
    if brokered {
        // The host says, by name, when no record is stored either.
        return Ok(Signed::Cred(cred_use()));
    }
    if oauth.record().await?.is_some() {
        return oauth.access_token().await.map(bearer);
    }
    Err(ProviderError::Auth(format!(
        "no Gemini API key: run `/providers {id}` (or `orrery providers add {id}`), \
         or set GEMINI_API_KEY",
        id = crate::ID
    )))
}
