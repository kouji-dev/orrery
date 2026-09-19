//! The one crate that names an `extensions/` crate.
//!
//! Cargo features select the first-party set, and this module is where each
//! `#[cfg]` lives so that the rest of the facade is written once. `cargo xtask
//! deps-check` allow-lists this crate explicitly; everything else in `core/`
//! that named an extension would be a layering violation.

use std::path::Path;
use std::sync::Arc;

use orrery_ext_api::BrokerFacade;
use orrery_host::NativeRegistry;
use orrery_provider::Provider;
use orrery_session::SessionStore;

use crate::build::BuildError;

/// Which first-party extensions this build has.
///
/// Every entry is **selectable**, not merely linked: the tool bundles register
/// through [`register_native`], and both real providers have a
/// [`ProviderChoice`](crate::ProviderChoice) variant that names them. This
/// paragraph used to have to explain that `anthropic` compiled in with nothing
/// able to pick it; that gap is closed.
///
/// `anthropic` and `openai-compat` are both off by default, because each links
/// a TLS stack through its `http` feature and the default build must pull none.
/// "Needs no key" and "links no TLS" are different properties, and only the
/// second decides the default set.
// Each `push` is behind its own `#[cfg]`, so the `vec![]` clippy suggests
// cannot express it.
#[allow(clippy::vec_init_then_push)]
#[must_use]
pub fn compiled_in() -> Vec<&'static str> {
    #[allow(unused_mut)]
    let mut out: Vec<&'static str> = Vec::new();
    #[cfg(feature = "builtin-tools")]
    out.push("builtin");
    #[cfg(feature = "sqlite")]
    out.push("session-sqlite");
    #[cfg(feature = "fixture-provider")]
    out.push("provider-fixture");
    #[cfg(feature = "anthropic")]
    out.push("provider-anthropic");
    #[cfg(feature = "openai-compat")]
    out.push("provider-openai-compat");
    #[cfg(feature = "git-tools")]
    out.push("git");
    #[cfg(feature = "lsp-tools")]
    out.push("lsp");
    #[cfg(feature = "views-default")]
    out.push("views-default");
    #[cfg(feature = "agents-default")]
    out.push("agents-default");
    #[cfg(feature = "memory-file")]
    out.push("memory-file");
    #[cfg(feature = "rpc-extensions")]
    out.push("host-rpc");
    #[cfg(feature = "wasm-extensions")]
    out.push("host-wasm");
    #[cfg(feature = "client-ratatui")]
    out.push("client-ratatui");
    #[cfg(feature = "client-json")]
    out.push("client-json");
    // Phase 4's three ported examples. Off by default; on, they are ordinary
    // native bundles and `orrery ext list` lists them beside the others.
    #[cfg(feature = "example-extensions")]
    {
        out.push("example-workspace-census");
        out.push("example-patch-review");
        out.push("example-release-train");
    }
    out
}

/// Add every compiled-in native extension to a registry.
///
/// A build without `--features builtin-tools` simply has fewer entries, and
/// nothing else in the system knows the difference — which is translation #14:
/// `native` is a runtime, not a back door.
#[allow(unused_variables)]
pub fn register_native(registry: &mut NativeRegistry) {
    #[cfg(feature = "builtin-tools")]
    registry.register(Arc::new(orrery_ext_tools_builtin::BuiltinTools::new()));
    // The floor, section 6.7 and section 4.6. Registered here, through the same
    // door the builtin tools go through, so each one gets a manifest parse, a
    // policy check, a ledger entry and a deny rule that switches it off. A
    // shortcut that installed either one inside the kernel would give the five
    // bindings everybody needs a different path from everybody else's.
    #[cfg(feature = "views-default")]
    registry.register(Arc::new(orrery_ext_views_default::DefaultViews));
    #[cfg(feature = "agents-default")]
    registry.register(Arc::new(orrery_ext_agents_default::DefaultAgents));
    // Reading a repository the way a person does. Both go through the same door
    // as the builtin tools, so each gets a manifest parse, a policy check, a
    // ledger entry and a deny rule that switches it off.
    #[cfg(feature = "git-tools")]
    registry.register(Arc::new(orrery_ext_git::GitTools::new()));
    #[cfg(feature = "lsp-tools")]
    registry.register(Arc::new(orrery_ext_lsp::LspTools::new()));
    // Phase 4: three ported extensions that describe surfaces and draw none of
    // them. They go through the same door as everything else above - manifest
    // parse, policy check, ledger entry, deny rule - because the criterion is
    // about what a *turn* can render, and a turn reaches them only through the
    // extension table. `orrery-ported` proves the same three in a library test;
    // this is what lets the binary prove it.
    #[cfg(feature = "example-extensions")]
    {
        registry.register(Arc::new(workspace_census::WorkspaceCensus));
        registry.register(Arc::new(patch_review::PatchReview));
        registry.register(Arc::new(release_train::ReleaseTrain));
    }
}

/// Add every compiled-in renderer to a catalog.
///
/// The client half of [`register_native`], and deliberately the same shape: a
/// renderer is a contribution, so it is linked here — in the one crate allowed
/// to name a client — and reached everywhere else through
/// [`ClientCatalog`](orrery_client_host::ClientCatalog).
///
/// The binary used to do this itself, with a `match` over an enum of the two it
/// knew, which is why it linked both renderers and why a third could not be
/// added without editing it. Nothing above this function now knows that either
/// of them exists.
///
/// A build with neither feature registers nothing, and that is a legitimate
/// build: it draws with whatever `[ui.<id>]` describes. The caller is expected
/// to say so in a sentence rather than to assume a default is always there.
#[allow(unused_variables)]
pub fn register_clients(catalog: &mut orrery_client_host::ClientCatalog) {
    // Registration order decides a name clash and decides which renderer
    // answers for a role, so the human one goes first: a terminal should get
    // the TUI, not the event stream, when nobody said which.
    #[cfg(feature = "client-ratatui")]
    catalog.register(orrery_client_ratatui::host::def());
    #[cfg(feature = "client-json")]
    catalog.register(orrery_client_json::host::def());
}

/// Build the OpenAI-compatible provider a config asked for.
///
/// `base_url` is the whole configuration: ollama is
/// `http://localhost:11434/v1`, vllm is `http://localhost:8000/v1`, and a
/// gateway is whatever you were given. There is no default, because guessing
/// which local server somebody runs is worse than asking.
///
/// # No credential is the normal case
///
/// A local server wants none, so the store is consulted and an empty answer is
/// [`AuthState::Anonymous`](orrery_provider::AuthState::Anonymous) rather than a
/// login prompt nobody can satisfy. A hosted compatible endpoint that does want
/// a key reads it from the `openai-compat` grant.
///
/// # Errors
///
/// [`BuildError::NoProvider`] when the `openai-compat` feature is off. The
/// variant exists in every build so configuration can name it and the error can
/// say what to do about it.
#[allow(unused_variables)]
pub fn openai_compat_provider(
    model: &str,
    credential: &str,
    base_url: &str,
    state_dir: &Path,
) -> Result<Arc<dyn Provider>, BuildError> {
    #[cfg(feature = "openai-compat")]
    {
        use orrery_ext_api::creds::{CredStore, EnvCredStore, LayeredCredStore, MemoryCredStore};

        // The same arrangement `anthropic_provider` uses, and for the same
        // reason: the broker's store applies a secret and never returns one, so
        // reading falls through to the documented development fallback until
        // plan 14's transport lets the broker sign the request itself.
        let store: Arc<dyn CredStore> = if credential == GEMINI_GRANT {
            // What `orrery auth login gemini` wrote, with the variables the
            // provider itself declared behind it. Without this the login would
            // store a key into the `creds` grant that no turn ever opened -
            // the same defect `anthropic_provider` was fixed for - and
            // `GOOGLE_API_KEY` would go on being unreadable.
            grant_store_for(
                state_dir,
                GEMINI_GRANT,
                orrery_ext_provider_openai_compat::auth::GEMINI_METHODS,
            )
        } else if credential == orrery_ext_provider_openai_compat::GRANT {
            Arc::new(EnvCredStore::derived())
        } else {
            Arc::new(LayeredCredStore::new(
                Arc::new(MemoryCredStore::default()),
                Arc::new(EnvCredStore::derived()),
            ))
        };
        // Gemini is the same wire shape over a hosted endpoint, and differs in
        // the one way that matters here: its key is required, so a missing one
        // is `NeedsLogin` rather than the `Anonymous` a local server reports.
        let provider = if credential == GEMINI_GRANT {
            orrery_ext_provider_openai_compat::OpenAiCompatProvider::gemini(store)
        } else {
            orrery_ext_provider_openai_compat::OpenAiCompatProvider::over_http(base_url, store)
        };
        // The model id is the request's, not the provider's: one endpoint
        // serves whatever is loaded into it, and pinning it here would mean a
        // rebuild to switch models.
        let _ = model;
        Ok(Arc::new(provider))
    }
    #[cfg(not(feature = "openai-compat"))]
    {
        Err(BuildError::NoProvider {
            which: "openai-compat".to_owned(),
        })
    }
}

/// Build the Anthropic provider a config asked for.
///
/// # Errors
///
/// [`BuildError::NoProvider`] when the `anthropic` feature is off. That is the
/// honest answer: the variant exists in every build so that configuration can
/// name it and the error can say what to do, rather than the enum pretending
/// real models do not exist.
#[allow(unused_variables)]
pub fn anthropic_provider(
    model: &str,
    credential: &str,
    base_url: Option<&str>,
    state_dir: &Path,
) -> Result<Arc<dyn Provider>, BuildError> {
    #[cfg(feature = "anthropic")]
    {
        // What `orrery auth login` wrote, with the environment behind it. This
        // is the line that stopped the login being a ceremony with no effect:
        // before it, the provider read `ANTHROPIC_API_KEY` and nothing else, so
        // a stored token was a file nothing opened.
        let store = grant_store(state_dir);
        let mut provider = orrery_ext_provider_anthropic::AnthropicProvider::new(store);
        if let Some(base_url) = base_url {
            provider = provider.with_base_url(base_url);
        }
        let _ = model;
        Ok(Arc::new(provider))
    }
    #[cfg(not(feature = "anthropic"))]
    {
        Err(BuildError::NoProvider {
            which: "anthropic".to_owned(),
        })
    }
}

/// The grant Gemini's key lives under.
///
/// Declared here rather than only in the provider crate because the
/// `--provider` parser and the `[provider]` table have to understand
/// `gemini:` in a build where the `openai-compat` feature is **off** — the
/// answer then is "this build has no such provider", which is a different
/// message from "that is not a provider at all".
///
/// `openai_compat::GEMINI_GRANT` is the same string, and
/// `tests/gemini.rs` holds the two to each other.
pub const GEMINI_GRANT: &str = "gemini";

/// Google's OpenAI-compatible endpoint. See [`GEMINI_GRANT`].
pub const GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta/openai";

/// The variable the pasted-key half reads, as the provider names it.
///
/// A `const` rather than a borrowed temporary: `&[AuthVar::secret(..)]` inline
/// is not const-promotable and fails to live long enough (E0716).
#[cfg(feature = "anthropic")]
const PASTE_VARS: &[orrery_proto::AuthVar] =
    &[orrery_proto::AuthVar::secret("ANTHROPIC_API_KEY")];

/// The login for Gemini: a key, under the `gemini` grant.
///
/// There is no OAuth half to offer, so no choice is put in front of anybody —
/// [`EitherAuth`](orrery_provider::EitherAuth) would ask a question with one
/// answer. It is the provider's own [`OptionalKeyAuth`] in its required form,
/// which is what makes a missing key `NeedsLogin` here and `Anonymous` for a
/// local server.
///
/// [`OptionalKeyAuth`]: orrery_ext_provider_openai_compat::auth::OptionalKeyAuth
///
/// # Errors
///
/// [`BuildError::NoProvider`] when the `openai-compat` feature is off.
#[allow(unused_variables)]
pub fn gemini_auth(
    state_dir: &Path,
) -> Result<Arc<dyn orrery_provider::ProviderAuth>, BuildError> {
    #[cfg(feature = "openai-compat")]
    {
        use orrery_ext_provider_openai_compat::auth::{GEMINI_METHODS, OptionalKeyAuth};
        Ok(Arc::new(OptionalKeyAuth::required(
            GEMINI_GRANT,
            grant_store(state_dir),
            GEMINI_METHODS,
        )))
    }
    #[cfg(not(feature = "openai-compat"))]
    {
        Err(BuildError::NoProvider {
            which: GEMINI_GRANT.to_owned(),
        })
    }
}

/// The store a provider and `orrery auth` share: the `creds` grant on disk,
/// with the documented environment fallback behind it.
///
/// One function, because "where does the token live" answered twice is how a
/// login comes to write somewhere nothing reads — which is exactly what had
/// happened: the flow's `CredStore` was whatever its caller passed, and its
/// only caller was a test.
#[must_use]
pub fn grant_store(state_dir: &Path) -> Arc<dyn orrery_ext_api::creds::CredStore> {
    use orrery_ext_api::creds::{EnvCredStore, LayeredCredStore};
    Arc::new(LayeredCredStore::new(
        Arc::new(crate::creds::FileGrants::in_state_dir(state_dir)),
        // Read-only, and deliberately kept: a contributor with a key in their
        // shell, and a downstream CI that hands secrets in as variables.
        // `LayeredCredStore` writes to the primary only, so a login can never
        // land here.
        Arc::new(EnvCredStore::derived()),
    ))
}

/// The same store, but reading the variables **this provider declared**.
///
/// # Why there are two
///
/// [`grant_store`] falls back to `EnvCredStore::derived()`, which looks up
/// `<GRANT>_API_KEY`. That is right for a provider whose vendor happened to
/// follow the convention and silently wrong for every other one: a key in
/// `GOOGLE_APPLICATION_CREDENTIALS` or `AZURE_OPENAI_KEY` was unreachable, and
/// nothing anywhere could say so.
///
/// `methods` is the provider's own answer to "where does my key come from",
/// and this is the call that makes it load-bearing rather than documentation.
/// Without it the declaration is landed and unread — which is the state
/// `AuthMethod.env` sat in between `3ad4750` and this change.
#[must_use]
pub fn grant_store_for(
    state_dir: &Path,
    grant: &str,
    methods: &[orrery_provider::AuthMethod],
) -> Arc<dyn orrery_ext_api::creds::CredStore> {
    use orrery_ext_api::creds::{EnvCredStore, LayeredCredStore};
    Arc::new(LayeredCredStore::new(
        Arc::new(crate::creds::FileGrants::in_state_dir(state_dir)),
        Arc::new(EnvCredStore::from_methods(grant, methods)),
    ))
}

/// A device-code login for one provider, over a real authorization server.
///
/// `base_url` is the seam: `None` is the first-party origin, and a test points
/// it at a loopback server in its own process. This is what `orrery auth login`
/// calls, and the only reason the flow in
/// `orrery_ext_provider_anthropic::oauth` is reachable from the product at all.
///
/// # Errors
///
/// [`BuildError::NoProvider`] when the `anthropic` feature is off, which is the
/// honest answer: a build with no Anthropic provider has no Anthropic login.
#[allow(unused_variables)]
pub fn anthropic_auth(
    grant: &str,
    state_dir: &Path,
    base_url: Option<&str>,
) -> Result<Arc<dyn orrery_provider::ProviderAuth>, BuildError> {
    #[cfg(feature = "anthropic")]
    {
        use orrery_ext_provider_anthropic::auth::ApiKeyAuth;
        use orrery_ext_provider_anthropic::oauth::{
            AUTH_BASE_URL, DeviceCodeAuth, HttpTransport, OAuthConfig,
        };
        use orrery_provider::{AuthMethod, EitherAuth};

        let store = grant_store(state_dir);
        let config = OAuthConfig {
            grant: grant.to_owned(),
            ..OAuthConfig::anthropic()
        };
        let transport = Arc::new(HttpTransport::new(base_url.unwrap_or(AUTH_BASE_URL)));

        // Both halves, offered. This returned the device-code one alone, whose
        // `client_id` is a placeholder until Anthropic publishes one — so the
        // command the binary tells people to run reached the flow that cannot
        // finish, while the key flow beside it, which works and is tested,
        // could only be used by setting `ANTHROPIC_API_KEY` by hand.
        Ok(Arc::new(
            EitherAuth::new("How do you want to sign in to Anthropic?")
                .or(
                    AuthMethod::api_key("api-key", "Paste an API key", PASTE_VARS),
                    Arc::new(ApiKeyAuth::new(grant, Arc::clone(&store))),
                )
                .or(
                    AuthMethod::oauth("device-code", "Sign in with a device code"),
                    Arc::new(DeviceCodeAuth::new(config, store, transport)),
                ),
        ))
    }
    #[cfg(not(feature = "anthropic"))]
    {
        Err(BuildError::NoProvider {
            which: "anthropic".to_owned(),
        })
    }
}

/// A host for one extension's declared runtime.
///
/// `native` is not here on purpose: a compiled-in bundle is registered at build
/// time by [`register_native`], and something discovered on disk claiming
/// `runtime = "native"` has no code this process could run. It comes back
/// `None`, which the caller reports as a skipped extension rather than loading
/// something else instead.
///
/// The broker is handed over here rather than set later because a host with no
/// broker denies everything, and "it silently did nothing" is the one failure a
/// guest must not be able to have.
#[allow(unused_variables)]
#[must_use]
pub fn host_for(
    runtime: &orrery_ext_api::RuntimeKind,
    ext: &orrery_proto::ExtId,
    root: &Path,
    broker: Arc<dyn BrokerFacade>,
) -> Option<Arc<dyn orrery_host::ExtensionHost>> {
    use orrery_ext_api::RuntimeKind;
    match runtime {
        // A compiled-in bundle has no code on disk this process could run.
        RuntimeKind::Native => None,
        #[cfg(feature = "rpc-extensions")]
        other => {
            // Resolved rather than matched. `Node | Python | Process` was the
            // arm, and a `Custom("deno")` runtime had nowhere to go however
            // completely it described itself - which is the same shape as
            // `ProviderChoice` naming vendors, one layer down.
            let def = runtime_def(other)?;
            let host = orrery_host_rpc::RpcHost::with(def);
            host.install(ext, root);
            host.set_broker(broker);
            Some(Arc::new(host))
        }
        #[cfg(not(feature = "rpc-extensions"))]
        _ => None,
    }
}

/// The runtimes this build can start, by the name a manifest writes.
///
/// First-party runtimes register here under the ids they have always used, so
/// `runtime = "node"` resolves exactly as it did when this was a match arm.
/// A runtime nobody registered answers `None`, and the caller reports a skip
/// naming what *is* registered.
#[cfg(feature = "rpc-extensions")]
#[must_use]
pub fn runtime_def(
    runtime: &orrery_ext_api::RuntimeKind,
) -> Option<Arc<orrery_ext_api::runtime::RuntimeDef>> {
    use orrery_ext_api::RuntimeKind;
    match runtime {
        // The node SDK is vendored by this def. Registering it here is what
        // puts `@orrery/ext` back beside an installed extension: `orrery-host-rpc`
        // may not depend on an `extensions/` crate (deps-check rule 1), and the
        // facade is the one crate that may link both.
        RuntimeKind::Node => Some(Arc::new(orrery_ext_runtime_node::def())),
        RuntimeKind::Python => Some(Arc::new(orrery_host_rpc::first_party::python())),
        RuntimeKind::Process => Some(Arc::new(orrery_host_rpc::first_party::process())),
        _ => None,
    }
}

/// Open the default session store.
///
/// # Errors
///
/// [`BuildError::NoStore`] when no store feature is enabled, and
/// [`SessionError`] when the database will not open.
#[allow(unused_variables)]
pub fn open_store(state_dir: &Path) -> Result<Arc<dyn SessionStore>, BuildError> {
    #[cfg(feature = "sqlite")]
    {
        orrery_ext_session_sqlite::build(state_dir).map_err(BuildError::Store)
    }
    #[cfg(not(feature = "sqlite"))]
    {
        let _ = state_dir;
        Err(BuildError::NoStore)
    }
}

/// Load a fixture provider: one `.jsonl` per pass, the last one repeating.
///
/// # Errors
///
/// [`BuildError::NoProvider`] without the feature, [`BuildError::Provider`]
/// when a fixture will not parse.
#[allow(unused_variables)]
pub fn fixture_provider(paths: &[std::path::PathBuf]) -> Result<Arc<dyn Provider>, BuildError> {
    #[cfg(feature = "fixture-provider")]
    {
        crate::fixture::Sequence::load(paths).map(|p| p as Arc<dyn Provider>)
    }
    #[cfg(not(feature = "fixture-provider"))]
    {
        Err(BuildError::NoProvider {
            which: "fixture".to_owned(),
        })
    }
}

/// The built-in graders, for `orrery eval`.
///
/// Behind the `graders` feature and **in the default set**: an eval runner with
/// no grader can run a case and cannot score it, which is not a runner. The
/// judge is optional because a judge costs money — a build with no provider
/// bound for grading gets the two free graders rather than a failure.
///
/// This is here rather than in `orrery-eval` for the same reason everything
/// else in this module is: `orrery-ext-graders` is an extension, and this is
/// the one core crate allowed to name one.
#[allow(unused_variables)]
#[must_use]
pub fn graders(
    broker: Arc<dyn BrokerFacade>,
    store: Option<Arc<dyn SessionStore>>,
    judge: Option<(Arc<dyn Provider>, String)>,
) -> Vec<Arc<dyn orrery_grader::Grader>> {
    #[cfg(feature = "graders")]
    {
        orrery_ext_graders::graders(broker, store, judge)
    }
    #[cfg(not(feature = "graders"))]
    {
        Vec::new()
    }
}
