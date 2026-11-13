//! The one crate that names an `extensions/` crate.
//!
//! Cargo features select the first-party set, and this module is where each
//! `#[cfg]` lives so that the rest of the facade is written once. `cargo xtask
//! deps-check` allow-lists this crate explicitly; everything else in `core/`
//! that named an extension would be a layering violation.

use std::path::Path;
use std::sync::Arc;

use orrery_ext_api::BrokerFacade;
use orrery_ext_api::def::{ProviderCtx, ProviderDef, ProviderSettings, StoreCtx, StoreDef};
#[cfg(feature = "in-process-extensions")]
use orrery_host::NativeRegistry;
use orrery_provider::Provider;
use orrery_session::SessionStore;

use crate::build::BuildError;

/// Which first-party extensions this build has.
///
/// Every entry is **selectable**, not merely linked: everything here registers
/// through [`register_native`], and a provider is picked by the id its own
/// crate declared. This paragraph used to have to explain that a provider could
/// compile in with nothing able to pick it; that gap is closed.
///
/// `anthropic`, `openai` and `openai-compat` are all off by default: each links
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
    #[cfg(feature = "openai")]
    out.push("provider-openai");
    // One cargo feature, four extensions: each asks the broker for its own
    // endpoint, which is why they are four manifests and not four ids in one.
    #[cfg(feature = "openai-compat")]
    {
        out.push("provider-openai-compat");
        out.push("provider-ollama");
        out.push("provider-vllm");
        out.push("provider-gemini");
    }
    #[cfg(feature = "git-tools")]
    out.push("git");
    #[cfg(feature = "lsp-tools")]
    out.push("lsp");
    #[cfg(feature = "views-default")]
    out.push("views-default");
    #[cfg(feature = "agents-default")]
    out.push("agents-default");
    #[cfg(feature = "rpc-extensions")]
    out.push("host-rpc");
    #[cfg(feature = "wasm-extensions")]
    out.push("host-wasm");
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

/// The id a workflow engine is registered under.
pub const WORKFLOWS: &str = "workflows";

/// The workflow engine compiled into this build, found by id: what `orrery
/// workflow check` uses without starting a session. Test seam only.
#[cfg(feature = "in-process-extensions")]
#[must_use]
pub fn workflow_engine() -> Option<Arc<dyn orrery_ext_api::workflow::WorkflowEngine>> {
    let mut native = orrery_host::NativeRegistry::new();
    register_native(&mut native);
    native.workflow_engine(WORKFLOWS)
}

/// The workflow engine `orrery workflow check` uses, which opens no session:
/// the linked one, else the one the `workflows` extension among `sources`
/// serves from its process (plan 39 P8), loaded with an empty grant — a
/// check reads one file and reaches nothing. Await it on a multi-thread
/// runtime: the process engine's `check` blocks in place on it.
pub async fn workflow_engine_in(
    sources: &[crate::ExtensionSource],
) -> Option<Arc<dyn orrery_ext_api::workflow::WorkflowEngine>> {
    #[cfg(feature = "in-process-extensions")]
    if let Some(engine) = workflow_engine() {
        return Some(engine);
    }
    let source = sources.iter().find_map(|s| {
        let text = std::fs::read_to_string(&s.manifest_path).ok()?;
        let manifest = orrery_ext_api::ExtensionManifest::from_toml_str(
            &text,
            s.manifest_path.display().to_string(),
        )
        .ok()?;
        (manifest.name.as_str() == WORKFLOWS).then_some((s, manifest))
    });
    let (source, manifest) = source?;
    // Refused for a run is refused for a check: the same gate.
    if crate::plan::skip_for(
        &manifest,
        &source.root,
        crate::plan::managed_registry().as_ref(),
    )
    .is_some()
    {
        return None;
    }
    let ext = manifest.name.clone();
    let host = host_for(
        &manifest.runtime,
        &ext,
        &source.root,
        Arc::new(orrery_ext_api::DeniesEverything),
        None,
    )?;
    match host
        .load(Arc::new(manifest), orrery_proto::Grant::default())
        .await
    {
        orrery_proto::LoadOutcome::Ok { .. } | orrery_proto::LoadOutcome::Degraded { .. } => {
            host.workflow_engine(&ext)
        }
        _ => None,
    }
}

/// Add every compiled-in native extension to a registry.
///
/// Test seam — the shipped binary links none, decision 0066 §1: compiled only
/// under `in-process-extensions`, which `orrery-harness`'s own tests turn on.
#[cfg(feature = "in-process-extensions")]
#[allow(unused_variables)]
pub fn register_native(registry: &mut NativeRegistry) {
    // Plan 39 P5 (decision 0066): builtin, views-default, agents-default, git,
    // lsp, theme and subagents are off by default. `orrery` loads them as
    // processes from the shipped `extensions/` folder; these arms are for
    // this crate's own tests, until P9 deletes them. git is still linked as a
    // library for `workspace.rs` (decision 0051), never registered from here.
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
    // The worked example of decision 0010. Compiled in, and offers nothing
    // until `[extensions.theme]` declares it.
    #[cfg(feature = "theme")]
    registry.register(Arc::new(orrery_ext_theme::Theme));
    // Workflows (decision 0009): the orchestrator is an extension, and its
    // engine is found by id.
    #[cfg(feature = "workflows")]
    registry.register(Arc::new(orrery_orchestrator::Workflows));
    // Sub-agents (decision 0009): an ordinary extension over core's tree.
    #[cfg(feature = "subagents")]
    registry.register(Arc::new(orrery_ext_subagents::Subagents::new()));
    // Personas (decision 0013): Markdown files, adapted to the agent API.
    // Offers nothing until `[extensions.agents]` declares it (decision 0021).
    #[cfg(feature = "agents")]
    registry.register(Arc::new(orrery_ext_agents::Agents));
    // The providers, the session store, the graders and the node runtime. Each
    // one used to be reached by a function in this module that named its crate
    // and knew what it was — a base URL, a grant, a login, a database engine,
    // three graders by name. They go through the same door the tool bundles go
    // through now, and everything above resolves them by the id configuration
    // wrote. That is the whole of plan 19 task B, in six lines.
    #[cfg(feature = "fixture-provider")]
    registry.register(Arc::new(orrery_ext_provider_fixture::bundle::Fixtures));
    #[cfg(feature = "anthropic")]
    registry.register(Arc::new(orrery_ext_provider_anthropic::bundle::Anthropic));
    // OpenAI on its own Responses API (decision 0003), under its own flag: it
    // shares `orrery-openai-wire`'s transport with the four below and no grant.
    #[cfg(feature = "openai")]
    registry.register(Arc::new(orrery_ext_provider_openai::OpenAi));
    // Four registrations behind one flag. They share `orrery-openai-wire` —
    // the same request builder, SSE parser and transport — and share no grant:
    // `ollama` asks for `http://localhost:11434/**` and no credential, while
    // the `https://**` the four used to hold between them is now
    // `openai-compat`'s alone.
    #[cfg(feature = "openai-compat")]
    {
        registry.register(Arc::new(orrery_ext_provider_openai_compat::OpenAiCompat));
        registry.register(Arc::new(orrery_ext_provider_ollama::Ollama));
        registry.register(Arc::new(orrery_ext_provider_vllm::Vllm));
        registry.register(Arc::new(orrery_ext_provider_gemini::Gemini));
    }
    #[cfg(feature = "sqlite")]
    registry.register(Arc::new(orrery_ext_session_sqlite::SqliteSessions));
    #[cfg(feature = "graders")]
    registry.register(Arc::new(orrery_ext_graders::bundle::Graders));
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

/// Add the kernel's own clients to a catalog.
///
/// That is json, and only json (decision 0040 §3): it is the machine output,
/// not a client extension, so `--json` and `run -p` work with nothing
/// installed. Every other client — ratatui included — is a package's
/// `[[provides.clients]]` (decision 0037 §3, plan 36 task 6): this function
/// registers none of them by hand, and the catalog is fed the rest from the
/// installed manifests.
pub fn register_clients(catalog: &mut orrery_client_host::ClientCatalog) {
    catalog.register(orrery_client_json::host::def());
}

/// Every compiled-in extension, parsed once.
///
/// # Why this is a static and not a fresh registry per call
///
/// Because everything now resolves through it — the provider a turn dials, the
/// session store, the graders an eval installs, the runtime a discovered
/// extension needs — and each of those used to be a `match` that cost nothing.
/// A registry parses every first-party manifest, and `orrery providers status` is a
/// command a person runs in a prompt: doing that work three times per
/// invocation would be a visible regression for no gain, since the set cannot
/// change while the process runs.
///
/// Test seam — the shipped binary links none, decision 0066 §1.
#[cfg(feature = "in-process-extensions")]
#[must_use]
pub fn registry() -> &'static NativeRegistry {
    static REGISTRY: std::sync::OnceLock<NativeRegistry> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut registry = NativeRegistry::new();
        register_native(&mut registry);
        registry
    })
}

/// Every provider this build registered, sorted by id.
///
/// This is what `--provider`, the `[provider]` table and `orrery providers` all list
/// when they are given a name nothing answers to — one list, derived from the
/// build, so the help cannot drift from what the binary can do. It drifted
/// twice before this existed: the `--provider` table and the `[provider]` match
/// were two copies, and the help text never learned `gemini`.
///
/// In the shipped build (decision 0066 §1) the providers are processes: the
/// ones the installed and shipped extensions serve, as the last session built
/// in this process or [`load_served`] read them. A linked one (the test seam)
/// wins over a served one with the same id.
#[must_use]
pub fn providers() -> Vec<ProviderDef> {
    #[cfg(feature = "in-process-extensions")]
    let mut out = registry().providers();
    #[cfg(not(feature = "in-process-extensions"))]
    let mut out: Vec<ProviderDef> = Vec::new();
    for def in SERVED.read().iter() {
        if !out.iter().any(|d| d.id == def.id) {
            out.push(def.clone());
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// The providers installed and shipped extensions serve from their own
/// processes (plan 39 P7, P9), for [`providers`].
static SERVED: parking_lot::RwLock<Vec<ProviderDef>> = parking_lot::RwLock::new(Vec::new());

/// What [`providers`] lists from here on, beside the linked ones.
pub(crate) fn serve_providers(defs: Vec<ProviderDef>) {
    *SERVED.write() = defs;
}

/// Read the providers the installed and shipped extensions serve, once per
/// process, for a command that lists or builds one before (or without) a
/// session: `orrery models`, `orrery providers`, `--provider`. Lazy: from the
/// offers cache, each started once only when it misses (decision 0066 §8).
///
/// Callable from inside a runtime: the load runs on its own thread, on a
/// runtime kept for the life of the process, which is where the supervisors
/// of the providers it read live.
pub fn load_served(config: &crate::ResolvedConfig) {
    static LOADED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    static RUNTIME: std::sync::OnceLock<Option<tokio::runtime::Runtime>> =
        std::sync::OnceLock::new();
    LOADED.get_or_init(|| {
        if !SERVED.read().is_empty() {
            return;
        }
        let Some(runtime) = RUNTIME
            .get_or_init(|| {
                // Two workers: it only supervises provider processes.
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .ok()
            })
            .as_ref()
        else {
            return;
        };
        let defs = std::thread::scope(|s| {
            s.spawn(|| runtime.block_on(crate::build::load_providers(config)))
                .join()
        });
        match defs {
            Ok(Ok(defs)) => serve_providers(defs),
            Ok(Err(e)) => tracing::warn!(
                target: "orrery.harness.features",
                error = %e,
                "the installed providers could not be read"
            ),
            Err(_) => {}
        }
    });
}

/// The provider ids the installed and shipped extensions declare, read from
/// their manifests alone: nothing is started (`--version`).
#[must_use]
pub fn declared_providers(sources: &[crate::ExtensionSource]) -> Vec<String> {
    let mut ids: Vec<String> = sources
        .iter()
        .filter_map(|s| {
            let text = std::fs::read_to_string(&s.manifest_path).ok()?;
            orrery_ext_api::ExtensionManifest::from_toml_str(
                &text,
                s.manifest_path.display().to_string(),
            )
            .ok()
        })
        .flat_map(|m| m.provides.providers)
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// One provider, by the id configuration names.
#[must_use]
pub fn provider(id: &str) -> Option<ProviderDef> {
    providers().into_iter().find(|p| p.id == id)
}

/// What the chosen provider's models cost, from the sheet its extension
/// declared (decision 0019), as the kernel's table. Empty for a provider that
/// declared none, or one the caller built.
#[must_use]
pub fn provider_prices(choice: &crate::ProviderChoice) -> orrery_kernel::PriceTable {
    let kind = match choice {
        crate::ProviderChoice::Named { id, settings } => {
            crate::instance::Instance::split(id, settings).kind
        }
        crate::ProviderChoice::Fixture { .. } => "fixture".to_owned(),
        crate::ProviderChoice::Custom(_) => return orrery_kernel::PriceTable::empty(),
    };
    provider(&kind).map_or_else(orrery_kernel::PriceTable::empty, |def| prices_of(&def))
}

/// What one provider's models cost, from the sheet it declared.
#[must_use]
pub(crate) fn prices_of(def: &ProviderDef) -> orrery_kernel::PriceTable {
    def.prices
        .models
        .iter()
        .fold(orrery_kernel::PriceTable::empty(), |t, p| {
            t.with_price(orrery_kernel::Price {
                pattern: p.model.clone(),
                input: p.input,
                output: p.output,
                cached: p.cached,
                long: p
                    .long
                    .as_ref()
                    .map(|l| (l.over, l.input, l.output, l.cached)),
            })
        })
}

/// How many tokens the chosen provider's models hold, from the catalog its
/// extension declared. Empty for a provider that declared none, or one the
/// caller built.
#[must_use]
pub fn provider_windows(choice: &crate::ProviderChoice) -> orrery_ext_api::def::WindowSheet {
    let kind = match choice {
        crate::ProviderChoice::Named { id, settings } => {
            crate::instance::Instance::split(id, settings).kind
        }
        crate::ProviderChoice::Fixture { .. } => "fixture".to_owned(),
        crate::ProviderChoice::Custom(_) => return orrery_ext_api::def::WindowSheet::default(),
    };
    provider(&kind).map(|def| def.windows).unwrap_or_default()
}

/// What is registered, as a comma-separated list for a message.
#[must_use]
pub fn provider_ids() -> String {
    providers()
        .into_iter()
        .map(|p| p.id)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Build a provider the registry knows, from settings nobody in core read.
///
/// # Errors
///
/// [`BuildError::NoProvider`] when no extension in this build contributes that
/// id — which is the same answer for a vendor left out by a cargo feature and
/// for a word nobody has ever implemented, because from here they are the same
/// thing. [`BuildError::Provider`] when the provider itself declines.
pub fn named_provider(
    id: &str,
    settings: &ProviderSettings,
    state_dir: &Path,
) -> Result<Arc<dyn Provider>, BuildError> {
    let instance = crate::instance::Instance::split(id, settings);
    let def = provider(&instance.kind).ok_or_else(|| BuildError::NoProvider {
        which: instance.kind.clone(),
        known: provider_ids(),
    })?;
    let ctx = ProviderCtx::new(instance.store(&def, state_dir));
    let built = (def.build)(&instance.settings, &ctx).map_err(|e| BuildError::Provider {
        message: e.to_string(),
    })?;
    if instance.is_default() {
        return Ok(built);
    }
    // A named setup answers to its own name, which is what `/model` and
    // `[providers].default` select it by.
    Ok(Arc::new(crate::instance::Named {
        name: instance.name,
        inner: built,
    }))
}

/// One provider's login, over the store `/providers` and the provider share.
///
/// # Errors
///
/// [`BuildError::NoProvider`] when nothing contributes that id, or when what
/// does has no login at all — a local model wants no credential, and offering a
/// sign-in for it would be a ceremony with nothing behind it.
pub fn named_auth(
    id: &str,
    settings: &ProviderSettings,
    state_dir: &Path,
) -> Result<Arc<dyn orrery_provider::ProviderAuth>, BuildError> {
    let missing = || BuildError::NoProvider {
        which: id.to_owned(),
        known: signs_in().join(", "),
    };
    let instance = crate::instance::Instance::split(id, settings);
    let def = provider(&instance.kind).ok_or_else(missing)?;
    let build = def.auth.clone().ok_or_else(missing)?;
    let ctx = ProviderCtx::new(instance.store(&def, state_dir));
    Ok(build(&instance.settings, &ctx))
}

/// Every registered provider that has a login, by id.
///
/// A hand-kept array of two names lived in `orrery-cli` before this. It is the
/// same question asked of the build instead: a provider whose `auth` is `Some`
/// can be signed in to, and one whose `auth` is `None` needs no credential —
/// which is not the same as a login that always fails.
#[must_use]
pub fn signs_in() -> Vec<String> {
    providers()
        .into_iter()
        .filter(|p| p.auth.is_some())
        .map(|p| p.id)
        .collect()
}

/// The store a provider and `/providers` share: the grant on disk, with the
/// documented environment fallback behind it.
///
/// One function, because "where does the token live" answered twice is how a
/// login comes to write somewhere nothing reads — which is exactly what had
/// happened: the flow's `CredStore` was whatever its caller passed, and its
/// only caller was a test.
#[must_use]
pub fn grant_store(state_dir: &Path) -> Arc<dyn orrery_ext_api::creds::CredStore> {
    grant_store_for(state_dir, "", &[])
}

/// The same store, reading the variables **this provider declared**.
///
/// # Why the declaration matters
///
/// The fallback alone is `EnvCredStore::derived()`, which looks up
/// `<GRANT>_API_KEY`. That is right for a provider whose vendor happened to
/// follow the convention and silently wrong for every other one: a key in
/// `GOOGLE_API_KEY` or `AZURE_OPENAI_KEY` was unreachable, and nothing anywhere
/// could say so. `vars` is the provider's own answer to "where does my key come
/// from", and this is the call that makes it load-bearing rather than
/// documentation.
#[must_use]
pub fn grant_store_for(
    state_dir: &Path,
    grant: &str,
    vars: &[orrery_proto::AuthVar],
) -> Arc<dyn orrery_ext_api::creds::CredStore> {
    use orrery_ext_api::creds::EnvCredStore;
    let mut env = EnvCredStore::derived();
    if !grant.is_empty() && !vars.is_empty() {
        env = env.with(grant, vars.iter().copied());
    }
    Arc::new(crate::creds::ShellBehindSignIn {
        stored: Arc::new(crate::creds::UserGrants::for_state_dir(state_dir)),
        // Read-only, and deliberately kept: a contributor with a key in their
        // shell, and a downstream CI that hands secrets in as variables. A
        // login only ever lands in `stored`.
        shell: Arc::new(env),
    })
}

/// A host for one extension's declared runtime.
///
/// `native` is not here on purpose: nothing in the shipped build is compiled in
/// (decision 0066 §1), and something discovered on disk claiming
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
    offers: Option<Arc<orrery_ext_api::offer::ExtRegistry>>,
) -> Option<Arc<dyn orrery_host::ExtensionHost>> {
    host_with(runtime, ext, root, broker, offers, false)
}

/// How long a spare provider's process lives after its last call: one that
/// was started only to say what it offers stops soon after, not in 10 minutes.
#[cfg(feature = "rpc-extensions")]
pub(crate) const SPARE_IDLE: std::time::Duration = std::time::Duration::from_secs(30);

/// A provider-only extension that does not serve `chosen`: the session lists
/// it, and only a switch to it uses it (memory audit item 87).
pub(crate) fn is_spare_provider(
    manifest: &orrery_ext_api::ExtensionManifest,
    chosen: Option<&str>,
) -> bool {
    let only_providers = orrery_ext_api::manifest::Provides {
        providers: manifest.provides.providers.clone(),
        ..Default::default()
    } == manifest.provides;
    only_providers
        && !manifest.provides.providers.is_empty()
        && !manifest
            .provides
            .providers
            .iter()
            .any(|p| Some(p.as_str()) == chosen)
}

/// The supervision of a spare provider's process: lazy, parked after [`SPARE_IDLE`].
#[cfg(feature = "rpc-extensions")]
pub(crate) fn spare_supervision() -> orrery_host_rpc::SupervisorConfig {
    orrery_host_rpc::SupervisorConfig {
        idle_after: Some(SPARE_IDLE),
        ..Default::default()
    }
}

/// [`host_for`]; `spare` parks the process [`SPARE_IDLE`] after its last call.
#[allow(unused_variables)]
pub(crate) fn host_with(
    runtime: &orrery_ext_api::RuntimeKind,
    ext: &orrery_proto::ExtId,
    root: &Path,
    broker: Arc<dyn BrokerFacade>,
    offers: Option<Arc<orrery_ext_api::offer::ExtRegistry>>,
    spare: bool,
) -> Option<Arc<dyn orrery_host::ExtensionHost>> {
    use orrery_ext_api::RuntimeKind;
    match runtime {
        // A compiled-in bundle has no code on disk this process could run.
        RuntimeKind::Native => None,
        #[cfg(feature = "rpc-extensions")]
        other => {
            let def = runtime_def(other)?;
            // `~/.orrery/data/<id>/`: where an extension keeps its own files
            // (decision 0066 §6). No home directory means no data folder.
            let host =
                orrery_host_rpc::RpcHost::with(def).with_ours(orrery_config::layer::trusted_at);
            let host = if spare {
                host.with_supervision(spare_supervision())
            } else {
                host
            };
            let host = match orrery_config::layer::user_dir() {
                Some(home) => host.with_data_root(home.join("data")),
                None => host,
            };
            host.install(ext, root);
            host.set_broker(broker);
            if let Some(offers) = offers {
                host.set_offers(offers);
            }
            Some(Arc::new(host))
        }
        #[cfg(not(feature = "rpc-extensions"))]
        _ => None,
    }
}

/// The runtimes this build can start, by the name a manifest writes.
///
/// Core's launchers (decision 0066 §3): `node` (which vendors the SDK beside an
/// installed extension), `python` and `process`. A runtime nobody registered
/// answers `None`, and the caller reports a skip naming what *is* registered.
#[cfg(feature = "rpc-extensions")]
#[must_use]
pub fn runtime_def(
    runtime: &orrery_ext_api::RuntimeKind,
) -> Option<Arc<orrery_ext_api::runtime::RuntimeDef>> {
    orrery_host_rpc::first_party::defs()
        .into_iter()
        .find(|def| &def.id == runtime)
        .map(Arc::new)
}

/// Open the session store an id names.
///
/// # Errors
///
/// [`BuildError::NoStore`] when nothing in this build contributes that id, and
/// [`BuildError::Store`] when the database will not open.
pub fn named_store(
    id: &str,
    settings: &ProviderSettings,
    state_dir: &Path,
) -> Result<Arc<dyn SessionStore>, BuildError> {
    let def = stores()
        .into_iter()
        .find(|s| s.id == id)
        .ok_or(BuildError::NoStore)?;
    (def.build)(&StoreCtx::new(state_dir), settings).map_err(BuildError::Store)
}

/// Open the default session store.
///
/// The default is not a name core holds: it is the store this build registered.
/// A build with exactly one has a default nobody had to write down, and a build
/// with none has no session store, which is what `NoStore` says.
///
/// # Errors
///
/// [`BuildError::NoStore`] when no store is registered, and
/// [`BuildError::Store`] when the database will not open.
pub fn open_store(state_dir: &Path) -> Result<Arc<dyn SessionStore>, BuildError> {
    named_store(&default_store_id(), &ProviderSettings::new(), state_dir)
}

/// The id of the store a caller that named none gets.
///
/// The first registered store, by id. Empty when this build has none, which
/// [`named_store`] turns into `NoStore`.
#[must_use]
pub fn default_store_id() -> String {
    stores()
        .into_iter()
        .next()
        .map(|def| def.id)
        .unwrap_or_default()
}

/// The session stores this build links: the session store alone (decision
/// 0066 §10), opened before any extension host and never through one.
fn stores() -> Vec<StoreDef> {
    #[allow(unused_mut)]
    let mut out = Vec::new();
    #[cfg(feature = "sqlite")]
    out.extend(orrery_ext_api::NativeExtension::stores(
        &orrery_ext_session_sqlite::SqliteSessions,
    ));
    out
}

/// Load a fixture provider: one `.jsonl` per pass, the last one repeating.
///
/// Kept beside the registry rather than behind it, deliberately. The fixture
/// replays a committed stream and opens no socket, and it is how every test in
/// this tree runs without a key — so the suite must not depend on the extension
/// host being up to reach it. The registered `fixture` provider answers a
/// single stream through the seam; this answers a *sequence*, which is what a
/// multi-pass turn needs.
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
            known: provider_ids(),
        })
    }
}

/// Every grader this build registered, ready to install.
///
/// Found by `wires_not_encodes`: this used to call the grader crate's own
/// installer directly, which is the facade knowing what a grader *is*. It asks
/// the registry now, so a grader extension somebody installs is reached by the
/// identical path — and a build with no grader extension gets an empty list
/// rather than a runner that silently cannot score.
///
/// The judge is optional because a judge costs money: a build with no provider
/// bound for grading gets the graders that need none, because the ones that do
/// decline.
#[must_use]
pub fn graders(
    broker: Arc<dyn BrokerFacade>,
    store: Option<Arc<dyn SessionStore>>,
    judge: Option<(Arc<dyn Provider>, String)>,
) -> Vec<Arc<dyn orrery_grader::Grader>> {
    #[cfg(feature = "in-process-extensions")]
    {
        let ctx = orrery_ext_api::def::GraderCtx::new(broker)
            .with_store(store)
            .with_judge(judge);
        registry()
            .graders()
            .into_iter()
            .filter_map(|def| (def.build)(&ctx))
            .collect()
    }
    #[cfg(not(feature = "in-process-extensions"))]
    {
        let _ = (broker, store, judge);
        Vec::new()
    }
}

/// The manifests of what this build links: the session store alone (decision
/// 0066 §10), and under the test seam every registered bundle.
#[must_use]
pub fn linked_manifests() -> Vec<orrery_ext_api::ExtensionManifest> {
    #[cfg(feature = "in-process-extensions")]
    return registry()
        .manifests()
        .into_iter()
        .map(|m| (*m).clone())
        .collect();
    #[cfg(not(feature = "in-process-extensions"))]
    {
        #[allow(unused_mut)]
        let mut out = Vec::new();
        #[cfg(feature = "sqlite")]
        out.extend(
            orrery_ext_api::ExtensionManifest::from_toml_str(
                orrery_ext_session_sqlite::MANIFEST,
                "harness/extensions/crates/orrery-ext-session-sqlite/orrery.toml",
            )
            .ok(),
        );
        out
    }
}

/// The local session store the default build links, and its Cloud outbox
/// (platform decision 0013), under a neutral name for `orrery-cli`.
pub mod session_store {
    #[cfg(feature = "sqlite")]
    pub use orrery_ext_session_sqlite::SqliteSessionStore as LocalStore;
    #[cfg(feature = "sqlite")]
    pub use orrery_ext_session_sqlite::outbox;
}

#[cfg(test)]
mod tests {
    use super::is_spare_provider;

    fn manifest(provides: &str) -> orrery_ext_api::ExtensionManifest {
        let text = format!(
            "api = \"orrery-ext/1\"\nruntime = \"process\"\n\n[extension]\nid = \"p\"\nversion = \"0.0.0\"\n\n[provides]\n{provides}\n\n[process]\ncommand = \"./p\"\nchannel = \"pipe\"\n"
        );
        orrery_ext_api::ExtensionManifest::from_toml_str(&text, "orrery.toml").expect("a manifest")
    }

    #[test]
    fn only_a_provider_the_session_does_not_run_on_is_spare() {
        let compat = manifest("providers = [\"openai-compat\"]");
        assert!(is_spare_provider(&compat, Some("fixture")));
        assert!(is_spare_provider(&compat, None));
        assert!(!is_spare_provider(&compat, Some("openai-compat")));
        let with_tools = manifest("providers = [\"x\"]\ntools = [\"t\"]");
        assert!(
            !is_spare_provider(&with_tools, Some("fixture")),
            "tools keep the default"
        );
    }
}
