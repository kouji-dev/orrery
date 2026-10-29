//! Anthropic's OAuth, declared: the shape, never a client.
//!
//! Authorization code with PKCE over [`orrery_oauth`]. The client id is the
//! person's own, from `[providers.anthropic] oauthClientId` (decision 0003,
//! point 7): Orrery ships no client id, sends no other client's user-agent and
//! adds nothing to the system prompt. Without it the method is still listed
//! and signing in says what to set.
//!
//! A request signed this way sends `Authorization: Bearer <access>` and the
//! `oauth-2025-04-20` beta, and no `x-api-key`.

use std::sync::Arc;

use orrery_ext_api::creds::CredStore;
use orrery_ext_api::def::ProviderSettings;
use orrery_oauth::{OAuthAuth, OAuthClient, OAuthShape, TokenBody};
use orrery_provider::{AuthMethod, ProviderError};

/// Where the person approves.
pub const AUTHORIZE_URL: &str = "https://claude.ai/oauth/authorize";
/// Where the code and refresh tokens are exchanged.
pub const TOKEN_URL: &str = "https://console.anthropic.com/v1/oauth/token";
/// What is asked for.
pub const SCOPES: &[&str] = &["user:inference", "user:profile"];
/// The loopback port the redirect URI names by default (`oauthRedirectPort`
/// overrides it to match the client's registration).
pub const REDIRECT_PORT: u16 = 54_545;
/// The loopback path the redirect URI names.
pub const REDIRECT_PATH: &str = "/callback";
/// The beta an OAuth-signed request carries.
pub const OAUTH_BETA: &str = "oauth-2025-04-20";

/// The method as it is listed.
pub const METHOD: AuthMethod = AuthMethod::oauth("oauth", "Sign in with your own OAuth client");

/// The declared shape. The token endpoint takes JSON, and wants `state` with
/// the code.
#[must_use]
pub fn shape() -> OAuthShape {
    OAuthShape::new(
        AUTHORIZE_URL,
        TOKEN_URL,
        SCOPES,
        REDIRECT_PORT,
        REDIRECT_PATH,
        TokenBody::Json,
    )
    .with_state_in_exchange()
}

/// The OAuth half over `store`, its client read from `settings`.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] for an `oauthRedirectPort` that is not a port.
pub fn auth(
    grant: &str,
    store: Arc<dyn CredStore>,
    settings: &ProviderSettings,
) -> Result<OAuthAuth, ProviderError> {
    auth_with_shape(grant, store, settings, shape())
}

/// The same, over another shape: what a test points at loopback.
///
/// # Errors
///
/// As [`auth`].
pub fn auth_with_shape(
    grant: &str,
    store: Arc<dyn CredStore>,
    settings: &ProviderSettings,
    shape: OAuthShape,
) -> Result<OAuthAuth, ProviderError> {
    Ok(OAuthAuth::new(
        METHOD,
        shape,
        OAuthClient::from_settings(settings)?,
        store,
        grant,
    ))
}
