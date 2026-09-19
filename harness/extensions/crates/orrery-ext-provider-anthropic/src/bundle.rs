//! What this crate **contributes**, rather than what the facade knew about it.
//!
//! # What this replaces
//!
//! `orrery-harness::features` held `anthropic_provider` and `anthropic_auth`:
//! two functions in a core crate that knew this provider's grant name, its
//! credential store arrangement, which two login methods to offer and in which
//! order, and the environment variable one of them pastes into. Every one of
//! those is this crate's business, and none of them is available to somebody
//! writing a provider outside this repository.
//!
//! Now the harness registers [`Anthropic`] through the same door the builtin
//! tools go through, and asks the registry for `anthropic` by the id
//! configuration named. A stranger's crate does exactly this and no less.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B3.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{BuildAuth, BuildProvider, ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::AuthVar;
use orrery_provider::Provider;

/// The variables this provider reads a key from.
///
/// A `const` rather than a borrowed temporary: `&[AuthVar::secret(..)]` inline
/// is not const-promotable and fails to live long enough (E0716). It lived in
/// `orrery-harness` for exactly that reason and for no other, which is how a
/// vendor's variable name came to be spelled in a core crate.
pub const VARS: &[AuthVar] = &[AuthVar::secret("ANTHROPIC_API_KEY")];

/// The settings key an authorization server is pinned with.
///
/// `orrery auth login --auth-url` is what a test points at a loopback server,
/// and the flag has to reach the flow without core knowing what it means. It
/// is read here and nowhere else.
pub const AUTH_URL: &str = "auth_url";

/// This crate, as the loader sees it.
///
/// It contributes no tools. What it contributes is a provider, which is the
/// contribution kind `[provides]` has accepted since plan 06 and nothing could
/// hand over until plan 19.
#[derive(Clone, Copy, Debug, Default)]
pub struct Anthropic;

#[async_trait]
impl NativeExtension for Anthropic {
    fn manifest(&self) -> &str {
        crate::MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-anthropic/orrery.toml"
    }

    /// None. A provider is never offered to the model as a tool.
    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn providers(&self) -> Vec<ProviderDef> {
        vec![def()]
    }

    async fn call(
        &self,
        tool: &str,
        _input: serde_json::Value,
        _ctx: &CallCtx,
    ) -> Result<orrery_proto::Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: orrery_proto::ExtId::new(crate::GRANT).expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

/// The one provider this crate registers.
///
/// The id is also the grant, which is also what `orrery auth login <id>` takes
/// — one name, decided here.
#[must_use]
pub fn def() -> ProviderDef {
    ProviderDef::new(crate::GRANT, "Anthropic (Messages API)", build())
        .with_vars(VARS)
        .with_auth(auth())
}

/// Make the provider from the settings configuration gave.
///
/// `base_url` is the only key read, and `None` means this crate's own origin —
/// which is the one place that default belongs, because it is the only place
/// it cannot drift from the code that dials it.
fn build() -> BuildProvider {
    Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
        let mut provider = crate::AnthropicProvider::new(ctx.creds());
        if let Some(base_url) = settings.base_url() {
            provider = provider.with_base_url(base_url);
        }
        Ok(Arc::new(provider) as Arc<dyn Provider>)
    })
}

/// Both ways in, offered.
///
/// The device-code half's `client_id` is a placeholder until Anthropic
/// publishes one, so returning it alone — which the facade's version did at
/// first — pointed people at the flow that cannot finish while the key flow
/// beside it was reachable only by exporting a variable by hand.
fn auth() -> BuildAuth {
    Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
        use crate::auth::ApiKeyAuth;
        use crate::oauth::{AUTH_BASE_URL, DeviceCodeAuth, HttpTransport, OAuthConfig};
        use orrery_provider::{AuthMethod, EitherAuth};

        let store = ctx.creds();
        let transport = Arc::new(HttpTransport::new(
            settings.get(AUTH_URL).unwrap_or(AUTH_BASE_URL),
        ));
        Arc::new(
            EitherAuth::new("How do you want to sign in to Anthropic?")
                .or(
                    AuthMethod::api_key("api-key", "Paste an API key", VARS),
                    Arc::new(ApiKeyAuth::new(crate::GRANT, Arc::clone(&store))),
                )
                .or(
                    AuthMethod::oauth("device-code", "Sign in with a device code"),
                    Arc::new(DeviceCodeAuth::new(
                        OAuthConfig::anthropic(),
                        store,
                        transport,
                    )),
                ),
        ) as Arc<dyn orrery_provider::ProviderAuth>
    })
}
