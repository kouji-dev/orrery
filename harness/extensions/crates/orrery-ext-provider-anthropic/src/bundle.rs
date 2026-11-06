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
use orrery_ext_api::def::{
    BuildAuth, BuildProvider, Endpoint, ProviderCtx, ProviderDef, ProviderSettings, SettingSpec,
};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::AuthVar;
use orrery_provider::Provider;

/// The variables this provider reads: `ANTHROPIC_API_KEY` under the grant,
/// `ANTHROPIC_AUTH_TOKEN` under `<grant>.token`.
pub const VARS: &[AuthVar] = crate::auth::VARS;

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
/// The id is also the grant, which is also what `/providers <id>` takes —
/// one name, decided here.
#[must_use]
pub fn def() -> ProviderDef {
    ProviderDef::new(crate::GRANT, "Anthropic (Messages API)", build())
        .with_vars(VARS)
        .with_endpoint(Endpoint::Fixed(crate::BASE_URL.to_owned()))
        .with_key_help("https://console.anthropic.com/settings/keys")
        .with_prices(crate::prices::sheet())
        .with_windows(crate::windows::sheet())
        .with_context(crate::request::context_sheet())
        .with_capabilities(crate::CAPABILITIES)
        .with_setting(
            SettingSpec::reasoning(
                "Extended thinking with a token budget: low 1024, medium 8192, high 32768. \
                 Default off. `thinking` is the older name.",
            ),
        )
        .with_setting(
            SettingSpec::new(
                "effort",
                "Effort",
                "Adaptive thinking at this effort, for models that support it. Overrides `reasoning`. Default unset. Older name of `options.output_config.effort`.",
            )
            .one_of(crate::request::EFFORTS),
        )
        .with_setting(
            SettingSpec::new(
                "cacheTtl",
                "Cache lifetime",
                "How long a prompt-cache entry lives. Default 5m. Older name of `options.cache_control.ttl`.",
            )
            .one_of(&["5m", "1h"]),
        )
        .with_setting(
            SettingSpec::new(
                "options.output_config.effort",
                "Effort",
                "Adaptive thinking at this effort, sent as Anthropic names it. Default unset.",
            )
            .one_of(crate::request::EFFORTS),
        )
        .with_setting(
            SettingSpec::new(
                "options.thinking.display",
                "Thinking display",
                "Whether thinking comes back summarized or omitted. Default: the API's.",
            )
            .one_of(crate::request::DISPLAYS),
        )
        .with_setting(
            SettingSpec::new(
                "options.cache_control.ttl",
                "Cache lifetime",
                "How long a prompt-cache entry lives. Default 5m.",
            )
            .one_of(&["5m", "1h"]),
        )
        .with_setting(
            SettingSpec::new(
                "options.service_tier",
                "Service tier",
                "auto, or standard_only to never use priority capacity. Default: the API's.",
            )
            .one_of(crate::request::SERVICE_TIERS),
        )
        .with_setting(
            SettingSpec::new(
                "options.speed",
                "Speed",
                "fast turns on fast mode, which adds its beta. Default unset.",
            )
            .one_of(&["fast"]),
        )
        .with_setting(SettingSpec::new(
            "options.inference_geo",
            "Inference geography",
            "Where inference runs, sent as the API takes it. Default unset.",
        ))
        .with_setting(
            SettingSpec::new(
                "compat.cache_control",
                "Cache marks",
                "false when the endpoint refuses cache_control. Default true.",
            )
            .one_of(&["true", "false"]),
        )
        .with_setting(
            SettingSpec::new(
                "compat.\"cache_control.ttl\"",
                "Cache lifetime support",
                "false when the endpoint refuses a 1h lifetime. Default true.",
            )
            .one_of(&["true", "false"]),
        )
        .with_setting(
            SettingSpec::new(
                "compat.\"thinking.type\"",
                "Thinking type",
                "The thinking form the endpoint takes: adaptive, enabled (a budget) or disabled. Default: as asked.",
            )
            .one_of(&["adaptive", "enabled", "disabled"]),
        )
        .with_setting(
            SettingSpec::new(
                "compat.\"output_config.effort\"",
                "Effort support",
                "false when the endpoint refuses output_config. Default true.",
            )
            .one_of(&["true", "false"]),
        )
        .with_setting(SettingSpec::new(
            "compat.anthropic-beta",
            "Betas",
            "The betas the endpoint accepts, comma-separated; empty for none. Default: all.",
        ))
        .with_setting(SettingSpec::new(
            "oauthClientId",
            "OAuth client id",
            "The client id of your own OAuth app, for signing in with OAuth. Orrery ships none.",
        ))
        .with_auth(auth())
        // In its own process the host runs this sign-in and keeps the tokens.
        .with_oauth(crate::oauth::shape().decl())
}

/// Make the provider from the settings configuration gave.
///
/// A setting outside its values fails here, with the key and the values it
/// takes, rather than on the first turn.
fn build() -> BuildProvider {
    // A process extension builds a provider per stream: what must outlive one
    // stream, the signed reasoning of a tool loop, lives here.
    let memory = Arc::new(crate::reasoning::ReasoningMemory::new());
    Arc::new(move |settings: &ProviderSettings, ctx: &ProviderCtx| {
        let provider = crate::AnthropicProvider::from_settings(ctx.creds(), settings)?
            .with_broker(ctx.broker())
            .with_memory(Arc::clone(&memory));
        Ok(Arc::new(provider) as Arc<dyn Provider>)
    })
}

/// The three ways in, offered: an API key, an auth token, and OAuth with the
/// person's own client.
///
/// Without `oauthClientId` the OAuth method is still listed; choosing it says
/// what to set.
fn auth() -> BuildAuth {
    Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
        let store = ctx.creds();
        // A redirect port that is not a port is reported when the provider is
        // built; here it falls back to the declared one so the other two ways
        // in stay reachable.
        let client = orrery_oauth::OAuthClient::from_settings(settings).unwrap_or_default();
        let oauth = orrery_oauth::OAuthAuth::new(
            crate::oauth::METHOD,
            crate::oauth::shape(),
            client,
            Arc::clone(&store),
            crate::GRANT,
        );
        Arc::new(crate::auth::sign_in(crate::GRANT, &store, Arc::new(oauth)))
            as Arc<dyn orrery_provider::ProviderAuth>
    })
}
