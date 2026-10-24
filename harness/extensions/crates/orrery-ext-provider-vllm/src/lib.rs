//! vLLM, as an extension that asks for one port and no credential.
//!
//! # Why this is its own crate
//!
//! It used to be one of four ids inside `orrery-ext-provider-openai-compat`,
//! and **a manifest is granted whole**. That one declared
//! `net = ["http://localhost/**", "https://**"]` and
//! `creds = ["openai-compat", "gemini"]`, because *some* of its four needed
//! each — so somebody running a model on their own laptop granted blanket
//! outbound HTTPS and a Gemini credential they never use, which is exactly what
//! `[requires]` exists to stop.
//!
//! The bytes are still shared: [`orrery_openai_wire`] holds the request
//! builder, the SSE parser, the event mapper and the transport, and is not an
//! extension. What is *not* shared, and never should have been, is the grant.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B6.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{Endpoint, ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_provider::Provider;

/// The manifest this extension ships, parsed by the same parser a third
/// party's is.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The one provider id this extension contributes.
///
/// One, and the manifest declares exactly it. `ContributionKind::Provider` is
/// in `orrery_host::host::CHECKED`, so a second id added here and not there is
/// a degraded load rather than a surprise at the first turn.
pub const ID: &str = "vllm";

/// vLLM's default `--port`, as it ships — and the only address
/// `[requires] net` grants.
pub const BASE_URL: &str = "http://localhost:8000/v1";

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Vllm;

#[async_trait]
impl NativeExtension for Vllm {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-vllm/orrery.toml"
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
/// **No login, and no `creds` grant.** A server you started yourself wants no
/// key, so a missing one is [`AuthState::Anonymous`] rather than a sign-in
/// prompt nobody can satisfy — and the manifest asks for no credential at all,
/// because asking "just in case" is how a local-model user came to hold a
/// Gemini key. The two statements have to agree, and they are now one crate
/// apart from each other instead of one union of four.
///
/// [`AuthState::Anonymous`]: orrery_provider::AuthState::Anonymous
#[must_use]
pub fn def() -> ProviderDef {
    ProviderDef::new(
        ID,
        "vLLM, on its own machine",
        Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
            // The default is the port this server ships on, which is the port
            // the manifest grants. A profile may name another; policy is where
            // that is widened, knowingly.
            let base_url = settings.base_url().unwrap_or(BASE_URL);
            Ok(
                Arc::new(
                    orrery_openai_wire::connect(base_url, ctx)?
                        .with_id(ID)
                        // Its own grant, never `openai-compat`'s: a gateway's
                        // key is not this server's to send.
                        .with_auth(Arc::new(orrery_openai_wire::auth::OptionalKeyAuth::new(
                            ID,
                            ctx.creds(),
                        ))),
                ) as Arc<dyn Provider>,
            )
        }),
    )
    // Asked only under "advanced": vLLM listens where it always does.
    .with_endpoint(Endpoint::Default(BASE_URL.to_owned()))
    // It runs on the person's machine: every model is free (decision 0019).
    .with_prices(orrery_ext_api::def::PriceSheet::free())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_endpoint_is_offered_with_its_default() {
        assert_eq!(def().endpoint, Endpoint::Default(BASE_URL.to_owned()));
    }
}
