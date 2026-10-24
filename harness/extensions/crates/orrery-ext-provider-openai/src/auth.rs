//! A key OpenAI cannot work without.
//!
//! The mechanics — ask whether the grant holds a key, name it for the
//! transport to sign with, store what a person typed — are `orrery-openai-wire`'s
//! [`OptionalKeyAuth`], built [`required`](OptionalKeyAuth::required). This
//! wrapper changes one thing: what a person is told when there is no key. The
//! wire's message names a command that decision 0003 removed; this one names
//! the page that replaced it.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_openai_wire::auth::{CredStore, OptionalKeyAuth};
use orrery_provider::{AuthCtx, AuthMethod, AuthState, AuthVar, ProviderAuth, ProviderError};

/// OpenAI's key, in OpenAI's name for it.
pub const OPENAI_VARS: &[AuthVar] = &[AuthVar::secret("OPENAI_API_KEY")];

/// The one way in, carrying [`OPENAI_VARS`].
pub const METHODS: &[AuthMethod] = &[AuthMethod::api_key(
    "api-key",
    "OpenAI API key",
    OPENAI_VARS,
)];

/// The login for one OpenAI setup.
pub struct KeyAuth {
    grant: String,
    inner: OptionalKeyAuth,
}

impl std::fmt::Debug for KeyAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the key, and never whether one is cached.
        f.debug_struct("KeyAuth")
            .field("grant", &self.grant)
            .finish_non_exhaustive()
    }
}

impl KeyAuth {
    /// A required key under this grant.
    #[must_use]
    pub fn new(grant: impl Into<String>, store: Arc<dyn CredStore>) -> Self {
        let grant = grant.into();
        Self {
            inner: OptionalKeyAuth::required(grant.clone(), store, METHODS),
            grant,
        }
    }

    /// The grant as `authorization: Bearer` when it holds a key, for the
    /// transport to sign with. The value never reaches this provider.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when the store refused.
    pub async fn bearer(&self) -> Result<Option<orrery_ext_api::CredUse>, ProviderError> {
        self.inner.bearer().await
    }

    fn reword(&self, state: AuthState) -> AuthState {
        match state {
            AuthState::NeedsLogin { .. } => AuthState::NeedsLogin {
                reason: format!(
                    "no OpenAI API key for `{}`: run `/providers openai` (or `orrery providers \
                     add openai`), or set OPENAI_API_KEY",
                    self.grant
                ),
            },
            other => other,
        }
    }
}

#[async_trait]
impl ProviderAuth for KeyAuth {
    fn methods(&self) -> &[AuthMethod] {
        METHODS
    }

    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(self.reword(self.inner.state().await?))
    }

    async fn login(&self, ctx: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        Ok(self.reword(self.inner.login(ctx).await?))
    }

    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        Ok(self.reword(self.inner.refresh().await?))
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        self.inner.logout().await
    }
}
