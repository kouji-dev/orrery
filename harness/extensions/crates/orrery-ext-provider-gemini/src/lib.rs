//! Google Gemini, over its OpenAI-compatible endpoint: one host, one key.
//!
//! # Why this is its own crate
//!
//! It used to be one of four ids inside `orrery-ext-provider-openai-compat`,
//! and **a manifest is granted whole**. `creds = ["gemini"]` was asked for by
//! that one manifest on behalf of all four, so somebody running ollama on
//! localhost held a Gemini credential they never use; and `net` had to cover
//! `https://**` for this endpoint, which is the same grant as "every server on
//! the internet".
//!
//! Split, this extension asks for the one host Google actually publishes and
//! the one credential it actually reads, and the other three ask for neither.
//!
//! # What it does not reach
//!
//! Gemini's native-only surface — safety settings, the thinking budget,
//! grounding — has no OpenAI equivalent and is unreachable here. A provider
//! that needs them is the crate this is deliberately not.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B6.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{BuildAuth, ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_openai_wire::auth::OptionalKeyAuth;
use orrery_provider::{AuthMethod, AuthVar, Provider, ProviderAuth};

/// The manifest this extension ships, parsed by the same parser a third
/// party's is.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The one provider id this extension contributes.
///
/// One, and the manifest declares exactly it. `ContributionKind::Provider` is
/// in `orrery_host::host::CHECKED`, so a second id added here and not there is
/// a degraded load rather than a surprise at the first turn.
pub const ID: &str = "gemini";

/// The grant Gemini's key lives under, and the one word in
/// `[requires] creds`.
///
/// The grant name no longer decides which variable is read: [`GEMINI_VARS`]
/// declares `GEMINI_API_KEY` and `GOOGLE_API_KEY`, and the store walks them.
/// It is still spelled this way because it is what a person types after
/// `orrery auth login`.
pub const GRANT: &str = "gemini";

/// Google's OpenAI-compatible endpoint — the one host `[requires] net` grants.
pub const BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta/openai";

/// Gemini's key, in Google's own names for it.
///
/// `GOOGLE_API_KEY` is listed second and is genuinely read: the store walks
/// this list in order rather than deriving one name from the grant, so the
/// variable Google's own tooling exports is not a dead letter. It is second
/// because `GEMINI_API_KEY` is the specific one, and somebody with both set
/// meant the specific one.
pub const GEMINI_VARS: &[AuthVar] = &[
    AuthVar::secret("GEMINI_API_KEY"),
    AuthVar::secret("GOOGLE_API_KEY").optional(),
];

/// Gemini's one way in, carrying [`GEMINI_VARS`].
///
/// There is no OAuth half to offer, so no choice is put in front of anybody —
/// an either/or would ask a question with one answer.
pub const GEMINI_METHODS: &[AuthMethod] =
    &[AuthMethod::api_key("api-key", "Gemini API key", GEMINI_VARS)];

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gemini;

#[async_trait]
impl NativeExtension for Gemini {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-gemini/orrery.toml"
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
/// Its own grant, so a logout from a local gateway cannot take Gemini's with
/// it; its own variables, so a key in `GOOGLE_API_KEY` is reachable; and its
/// key is **required**, so a missing one is
/// [`AuthState::NeedsLogin`](orrery_provider::AuthState::NeedsLogin) rather
/// than the `Anonymous` a local server reports. The kernel refuses a turn that
/// starts at `NeedsLogin`, which is the point: a turn without a key can only
/// end in a 401 the person cannot act on.
#[must_use]
pub fn def() -> ProviderDef {
    ProviderDef::new(
        ID,
        "Google Gemini (OpenAI-compatible endpoint)",
        Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
            let base_url = settings.base_url().unwrap_or(BASE_URL);
            Ok(Arc::new(
                orrery_openai_wire::connect(base_url, ctx.creds())?
                    .with_id(ID)
                    .with_auth(Arc::new(required(ctx))),
            ) as Arc<dyn Provider>)
        }),
    )
    .with_vars(GEMINI_VARS)
    .with_auth(auth())
}

/// Gemini's login: a key, under the [`GRANT`].
fn auth() -> BuildAuth {
    Arc::new(|_settings: &ProviderSettings, ctx: &ProviderCtx| {
        Arc::new(required(ctx)) as Arc<dyn ProviderAuth>
    })
}

fn required(ctx: &ProviderCtx) -> OptionalKeyAuth {
    OptionalKeyAuth::required(GRANT, ctx.creds(), GEMINI_METHODS)
}
