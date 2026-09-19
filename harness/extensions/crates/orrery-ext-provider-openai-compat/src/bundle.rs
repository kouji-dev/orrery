//! Four provider ids, one implementation, no core involvement.
//!
//! # Why this file is the proof of the whole seam
//!
//! `openai-compat`, `ollama`, `vllm` and `gemini` are the same bytes on the
//! wire and differ in exactly three facts: where the server is, which grant
//! holds the key, and whether a missing key is a locked door or a local model
//! that never wanted one. Core used to hold all three — a `match` over the four
//! names in `orrery-harness::config`, a second one in `orrery-cli::cmd`, two
//! hardcoded `localhost` ports and a `GEMINI_BASE_URL` constant — and the two
//! copies had already drifted: the `--provider` help never learned `gemini`.
//!
//! Worse, `gemini` was a provider id this crate *registered* and its manifest
//! **never declared**. Nothing checked, because nothing could: `providers` was
//! declarable and unreadable. It is declared here now, and the load path holds
//! this crate to all four.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B6.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{BuildAuth, BuildProvider, ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_provider::{Provider, ProviderError};

/// Ollama's well-known port, as it ships.
pub const OLLAMA_BASE_URL: &str = "http://localhost:11434/v1";

/// vLLM's well-known port, as it ships.
pub const VLLM_BASE_URL: &str = "http://localhost:8000/v1";

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct OpenAiCompat;

#[async_trait]
impl NativeExtension for OpenAiCompat {
    fn manifest(&self) -> &str {
        crate::MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-openai-compat/orrery.toml"
    }

    /// None. A provider is never offered to the model as a tool.
    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn providers(&self) -> Vec<ProviderDef> {
        defs()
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

/// Every id this crate answers to, in the order a listing shows them.
///
/// The manifest declares these four and only these four. Adding a fifth means
/// a row here and a word there, and nothing anywhere else.
#[must_use]
pub fn defs() -> Vec<ProviderDef> {
    vec![
        // No default endpoint on purpose: guessing which local server somebody
        // runs is worse than asking, so a bare `openai-compat` with no
        // `base_url` is a configuration mistake and says so.
        local(crate::GRANT, "Any OpenAI-compatible endpoint", None),
        local(
            "ollama",
            "Ollama, on its own machine",
            Some(OLLAMA_BASE_URL),
        ),
        local("vllm", "vLLM, on its own machine", Some(VLLM_BASE_URL)),
        gemini(),
    ]
}

/// A server that may want no key at all.
///
/// A missing credential is [`AuthState::Anonymous`] rather than a login prompt
/// nobody can satisfy — which is the honest answer for a model on the same
/// machine, and the difference this whole `required` flag exists for.
///
/// All three share the `openai-compat` grant. That is deliberate: they are one
/// endpoint kind under three names a person may type, and a key pasted for one
/// local gateway serving another is the same key.
///
/// [`AuthState::Anonymous`]: orrery_provider::AuthState::Anonymous
fn local(id: &str, label: &str, default_base_url: Option<&'static str>) -> ProviderDef {
    ProviderDef::new(id, label, over(default_base_url)).with_grant(crate::GRANT)
}

/// Google's Gemini, over its OpenAI-compatible endpoint.
///
/// Its own grant, so a logout from one endpoint cannot take another's with it;
/// its own variables, so a key in `GOOGLE_API_KEY` is reachable; and its key is
/// **required**, so a missing one is `NeedsLogin` rather than the `Anonymous` a
/// local server reports.
fn gemini() -> ProviderDef {
    ProviderDef::new(
        crate::GEMINI_GRANT,
        "Google Gemini (OpenAI-compatible endpoint)",
        Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
            let base_url = settings.base_url().unwrap_or(crate::GEMINI_BASE_URL);
            Ok(Arc::new(
                built(base_url, ctx.creds())?
                    .with_id(crate::GEMINI_GRANT)
                    .with_auth(Arc::new(crate::auth::OptionalKeyAuth::required(
                        crate::GEMINI_GRANT,
                        ctx.creds(),
                        crate::auth::GEMINI_METHODS,
                    ))),
            ) as Arc<dyn Provider>)
        }),
    )
    .with_vars(crate::auth::GEMINI_VARS)
    .with_auth(gemini_auth())
}

/// Gemini's login: a key, under the `gemini` grant.
///
/// There is no OAuth half to offer, so no choice is put in front of anybody —
/// `EitherAuth` would ask a question with one answer.
fn gemini_auth() -> BuildAuth {
    Arc::new(|_settings: &ProviderSettings, ctx: &ProviderCtx| {
        Arc::new(crate::auth::OptionalKeyAuth::required(
            crate::GEMINI_GRANT,
            ctx.creds(),
            crate::auth::GEMINI_METHODS,
        )) as Arc<dyn orrery_provider::ProviderAuth>
    })
}

/// Build over whatever `base_url` the settings or this crate's default names.
fn over(default_base_url: Option<&'static str>) -> BuildProvider {
    Arc::new(move |settings: &ProviderSettings, ctx: &ProviderCtx| {
        let Some(base_url) = settings.base_url().or(default_base_url) else {
            return Err(ProviderError::BadRequest(
                "`openai-compat` needs the server root: \
                 `--provider openai-compat:<model>@http://host:port/v1`, or \
                 `baseUrl` in the `[provider]` table"
                    .to_owned(),
            ));
        };
        Ok(Arc::new(built(base_url, ctx.creds())?) as Arc<dyn Provider>)
    })
}

/// The transport half, and the one honest answer when it was compiled out.
#[cfg(feature = "http")]
fn built(
    base_url: &str,
    store: Arc<dyn crate::auth::CredStore>,
) -> Result<crate::OpenAiCompatProvider, ProviderError> {
    Ok(crate::OpenAiCompatProvider::over_http(base_url, store))
}

#[cfg(not(feature = "http"))]
fn built(
    _base_url: &str,
    _store: Arc<dyn crate::auth::CredStore>,
) -> Result<crate::OpenAiCompatProvider, ProviderError> {
    Err(ProviderError::BadRequest(
        "this build of `orrery-ext-provider-openai-compat` has no transport: \
         it was compiled without the `http` feature"
            .to_owned(),
    ))
}
