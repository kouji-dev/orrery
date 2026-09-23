//! Any OpenAI-compatible endpoint you configure — and the only one of the four
//! that still cannot name its host.
//!
//! # Why this is one extension of four, not four ids in one
//!
//! `openai-compat`, `ollama`, `vllm` and `gemini` are the same bytes on the
//! wire and differ in exactly three facts: where the server is, which grant
//! holds the key, and whether a missing key is a locked door or a local model
//! that never wanted one. They were one extension, which made them one grant —
//! `net = ["http://localhost/**", "https://**"]` and
//! `creds = ["openai-compat", "gemini"]`, the union of what all four needed. A
//! person running only ollama on localhost was granting blanket outbound HTTPS
//! and a Gemini credential, which defeats the thing `[requires]` is for.
//!
//! Four manifests now, one per endpoint. The bytes stay shared in
//! [`orrery_openai_wire`], which contributes nothing and is not an extension.
//!
//! This crate is the leftover: the generic id for a gateway or a local server
//! nobody wrote a crate for. It is the one whose endpoint is genuinely unknown
//! until somebody types it, so it is the one whose `net` policy still has to
//! narrow — and it is now the *only* one, instead of being the grant ollama
//! rode in on.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B6.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{BuildAuth, Endpoint, ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_openai_wire::auth::OptionalKeyAuth;
use orrery_provider::{Provider, ProviderAuth, ProviderError};

/// The manifest this extension ships, parsed by the same parser a third
/// party's is.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The one provider id this extension contributes.
///
/// One, and the manifest declares exactly it. `ContributionKind::Provider` is
/// in `orrery_host::host::CHECKED`, so a second id added here and not there is
/// a degraded load rather than a surprise at the first turn — which is how
/// `gemini` came to be registered by code and declared by nothing.
pub const ID: &str = "openai-compat";

/// The grant a configured gateway's bearer token lives under.
pub const GRANT: &str = orrery_openai_wire::GRANT;

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct OpenAiCompat;

#[async_trait]
impl NativeExtension for OpenAiCompat {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-openai-compat/orrery.toml"
    }

    /// None. A provider is never offered to the model as a tool.
    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    /// Exactly one, matching the one word in `[provides] providers`.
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
            ext: orrery_proto::ExtId::new(ID).expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

/// The one [`ProviderDef`] this crate contributes.
///
/// **No default endpoint, on purpose.** Guessing which local server somebody
/// runs is worse than asking, so a bare `openai-compat` with no `base_url` is a
/// configuration mistake and says so. It also means this extension's wide `net`
/// grant covers nothing at all until a person names a URL.
///
/// A missing credential is [`AuthState::Anonymous`] rather than a login prompt
/// nobody can satisfy — the honest answer for a gateway that wants no key, and
/// the difference `OptionalKeyAuth`'s `required` flag exists for.
///
/// [`AuthState::Anonymous`]: orrery_provider::AuthState::Anonymous
#[must_use]
pub fn def() -> ProviderDef {
    ProviderDef::new(
        ID,
        "Any OpenAI-compatible endpoint",
        Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
            let Some(base_url) = settings.base_url() else {
                return Err(ProviderError::BadRequest(
                    "`openai-compat` needs the server root: \
                     `--provider openai-compat:<model>@http://host:port/v1`, or \
                     `baseUrl` in the `[provider]` table"
                        .to_owned(),
                ));
            };
            Ok(Arc::new(orrery_openai_wire::connect(base_url, ctx.creds())?) as Arc<dyn Provider>)
        }),
    )
    // Always asked: there is no endpoint to guess.
    .with_endpoint(Endpoint::Required)
    // A local server and a hosted gateway are two setups of the same kind.
    .multi()
    .with_auth(auth())
}

/// An optional key: a gateway may want a bearer token, a local server wants
/// none. A missing one is `Anonymous`, never `NeedsLogin`.
fn auth() -> BuildAuth {
    Arc::new(|_settings: &ProviderSettings, ctx: &ProviderCtx| {
        Arc::new(OptionalKeyAuth::new(GRANT, ctx.creds())) as Arc<dyn ProviderAuth>
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use orrery_ext_api::MemoryCredStore;
    use orrery_provider::AuthState;

    use super::*;

    #[test]
    fn the_endpoint_is_always_asked_and_it_may_be_set_up_many_times() {
        let def = def();
        assert_eq!(def.endpoint, Endpoint::Required);
        assert!(def.multi);
        assert!(def.key_help.is_none());
    }

    #[tokio::test]
    async fn a_missing_key_is_anonymous_not_a_login_prompt() {
        let def = def();
        let build = def.auth.expect("an optional key");
        let ctx = ProviderCtx::new(Arc::new(MemoryCredStore::default()));
        let auth = build(&ProviderSettings::new(), &ctx);
        assert!(matches!(auth.state().await.unwrap(), AuthState::Anonymous));
    }
}
