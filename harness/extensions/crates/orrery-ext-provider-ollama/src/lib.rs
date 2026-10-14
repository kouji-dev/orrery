//! Ollama, as an extension that asks for one port and no credential.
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
use orrery_ext_api::def::{Endpoint, ProviderCtx, ProviderDef, ProviderSettings, SettingSpec};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_provider::{Provider, ProviderError};

pub mod native;

/// The manifest this extension ships, parsed by the same parser a third
/// party's is.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The one provider id this extension contributes.
///
/// One, and the manifest declares exactly it. `ContributionKind::Provider` is
/// in `orrery_host::host::CHECKED`, so a second id added here and not there is
/// a degraded load rather than a surprise at the first turn.
pub const ID: &str = "ollama";

/// Ollama's well-known port, as it ships — and the only address
/// `[requires] net` grants.
///
/// The server's root, because this crate speaks Ollama's own `/api/chat`. A
/// `…/v1` written by an older setup is still read as the root it is under.
pub const BASE_URL: &str = "http://localhost:11434";

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ollama;

#[async_trait]
impl NativeExtension for Ollama {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-ollama/orrery.toml"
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

/// The window a model is run in when nobody said otherwise.
///
/// Ollama's own default is 4,096, and a coding agent's system prompt and tool
/// schemas take most of that before anybody types — so this asks for more, per
/// request, through `options.num_ctx` (which only Ollama's own API honours; see
/// [`native`]). 16,384 keeps a 4B model comfortably on a laptop GPU. Every
/// model Ollama serves today is trained for at least this; set `contextLength`
/// lower for one that is not.
pub const DEFAULT_CONTEXT: u64 = 16_384;

/// The window to run models in: the provider's own `contextLength` setting,
/// else the `OLLAMA_CONTEXT_LENGTH` the server reads too, else
/// [`DEFAULT_CONTEXT`].
fn context_length(settings: &ProviderSettings) -> u64 {
    settings
        .get("context_length")
        .map(str::to_owned)
        .or_else(|| std::env::var("OLLAMA_CONTEXT_LENGTH").ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|n| *n >= 512)
        .unwrap_or(DEFAULT_CONTEXT)
}

/// Whether a thinking model thinks: `reasoning` (decision 0049) — `off` is
/// `false`, any level `true`, since Ollama's `think` is a switch for most
/// models — else `think`, its older name (`on` or `off`); unset leaves it to
/// the server.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] for anything else, naming the choices.
fn think(settings: &ProviderSettings) -> Result<Option<bool>, ProviderError> {
    use orrery_ext_api::def::Reasoning;
    match settings.reasoning()? {
        Some(Reasoning::Off) => return Ok(Some(false)),
        Some(_) => return Ok(Some(true)),
        None => {}
    }
    let Some(raw) = settings
        .get("think")
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        return Ok(None);
    };
    match raw.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" => Ok(Some(true)),
        "off" | "false" | "no" => Ok(Some(false)),
        _ => Err(ProviderError::BadRequest(format!(
            "`think = \"{raw}\"` is not a setting Ollama knows: use `on` or `off`, or leave it \
             unset to let the model decide"
        ))),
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
        "Ollama, on its own machine",
        Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
            // The default is the port this server ships on, which is the port
            // the manifest grants. A profile may name another; policy is where
            // that is widened, knowingly.
            let base_url = settings.base_url().unwrap_or(BASE_URL);
            let think = think(settings)?;
            let window = context_length(settings);
            let capabilities = orrery_provider::Capabilities {
                max_context: window,
                max_output: (window / 4).clamp(512, 4_096),
                ..orrery_openai_wire::default_capabilities()
            };
            // Ollama's own API, not its OpenAI-compatible one: only this one
            // honours the window asked for. See `native`.
            Ok(Arc::new(
                native::OllamaProvider::new(
                    base_url,
                    Arc::new(orrery_openai_wire::transport::ReqwestTransport::new()),
                    ctx.creds(),
                    capabilities,
                )
                .with_think(think),
            ) as Arc<dyn Provider>)
        }),
    )
    // Asked only under "advanced": Ollama listens where it always does.
    .with_endpoint(Endpoint::Default(BASE_URL.to_owned()))
    // It runs on the person's machine: every model is free (decision 0019).
    .with_prices(orrery_ext_api::def::PriceSheet::free())
    .with_setting(SettingSpec::new(
        "contextLength",
        "Context length",
        "The window models are run in, in tokens (options.num_ctx). Default 16384, \
         or OLLAMA_CONTEXT_LENGTH when set.",
    ))
    .with_setting(SettingSpec::reasoning(
        "Whether a thinking model thinks before it answers (`think`): off, or on at any \
         level. Unset leaves it to the model. `think = on|off` is the older name.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn think_is_on_off_or_unset_and_nothing_else() {
        assert_eq!(think(&ProviderSettings::new()).unwrap(), None);
        assert_eq!(
            think(&ProviderSettings::new().with("think", "on")).unwrap(),
            Some(true)
        );
        assert_eq!(
            think(&ProviderSettings::new().with("think", "OFF")).unwrap(),
            Some(false)
        );
        let err = think(&ProviderSettings::new().with("think", "maybe"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("`on` or `off`"), "{err}");
    }

    #[test]
    fn reasoning_switches_think_and_wins_over_its_older_name() {
        let of = |k: &str, v: &str| think(&ProviderSettings::new().with(k, v)).unwrap();
        assert_eq!(of("reasoning", "off"), Some(false));
        assert_eq!(of("reasoning", "low"), Some(true));
        assert_eq!(of("reasoning", "high"), Some(true));
        assert_eq!(
            think(
                &ProviderSettings::new()
                    .with("think", "on")
                    .with("reasoning", "off")
            )
            .unwrap(),
            Some(false)
        );
    }

    #[test]
    fn the_setup_offers_the_endpoint_and_both_settings_under_advanced() {
        let def = def();
        assert_eq!(def.endpoint, Endpoint::Default(BASE_URL.to_owned()));
        let keys: Vec<&str> = def.settings.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["contextLength", "reasoning"]);
        assert!(def.auth.is_none(), "a local server needs no login");
    }

    #[test]
    fn the_window_is_the_servers_not_the_models() {
        assert_eq!(context_length(&ProviderSettings::new()), DEFAULT_CONTEXT);
        assert_eq!(
            context_length(&ProviderSettings::new().with("context_length", "32768")),
            32_768
        );
        assert_eq!(
            context_length(&ProviderSettings::new().with("context_length", "nonsense")),
            DEFAULT_CONTEXT
        );
    }
}
