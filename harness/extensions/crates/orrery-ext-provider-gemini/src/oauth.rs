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

/// The auth header for the next request: `x-goog-api-key`, or
/// `Authorization: Bearer` from the OAuth record (renewed when under five
/// minutes are left).
///
/// # Errors
///
/// [`ProviderError::Auth`] when nothing can sign it, naming where to fix it.
pub async fn header(
    key: &OptionalKeyAuth,
    oauth: &OAuthAuth,
    pin_oauth: bool,
) -> Result<(String, String), ProviderError> {
    let bearer = |t: String| ("authorization".to_owned(), format!("Bearer {t}"));
    if pin_oauth {
        return oauth.access_token().await.map(bearer);
    }
    if let Some(k) = key.resolve().await? {
        return Ok(("x-goog-api-key".to_owned(), k));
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
