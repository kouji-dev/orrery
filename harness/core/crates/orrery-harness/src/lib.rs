//! The facade: builds a Kernel from resolved config, owns the tokio runtime, links the first-party set behind features.
//!
//! # What this crate is for
//!
//! One `build` call turns a config into a running kernel: the policy engine, the
//! broker, the extension table, the tool registry, the session store and the
//! provider, wired in one order that is written down once. Everything else in
//! the system takes its pieces as `Arc<dyn …>` and does not know how they were
//! chosen.
//!
//! # The bridge for sync embedders
//!
//! [`Harness::block_on`] exists for the desktop app: a Tauri command is sync, the kernel
//! is async, and the alternative to a bridge here is a runtime handle passed
//! around by hand in every embedder. [`Harness::handle`] is the async half, for
//! an embedder that has its own runtime.
//!
//! # The only core crate that names an `extensions/` crate
//!
//! Cargo features select the first-party set — `builtin-tools`, `sqlite`,
//! `fixture-provider`, `anthropic` — and every `#[cfg]` for them lives in
//! [`features`]. `cargo xtask deps-check` allow-lists this crate by name;
//! anything else under `core/` that reached into `extensions/` would be a
//! layering violation.
//!
//! Implementation plan: `harness/docs/plans/05-kernel-loop.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod broker;
pub mod build;
#[cfg(feature = "rpc-extensions")]
pub mod client;
pub mod config;
pub mod context_parts;
pub mod core_tools;
pub mod creds;
mod events;
pub mod facades;
pub mod features;
#[cfg(feature = "fixture-provider")]
pub mod fixture;
pub mod instance;
pub mod mcp;
pub mod memory;
pub mod models;
mod mods;
pub mod net;
pub mod plan;
pub mod resume;
pub mod segments;
pub mod skills;
pub mod stage;
pub mod status;
pub mod steps;
pub mod surfaces;
pub mod tasks;
pub mod top;
pub mod until;
pub mod workspace;

use std::sync::Arc;

use orrery_ext_api::Ledger;
use orrery_kernel::{Inbox, Kernel, TurnInput, TurnOutcome};
use orrery_policy::PolicyEngine;
use orrery_proto::{AgentScope, BranchId, InputSource, RunStop, SendTarget, SessionId, UserInput};
use orrery_session::SessionStore;
use tokio_util::sync::CancellationToken;

pub use broker::{CallOrigins, LedgerRevoker, Origin, PolicyBroker};
pub use build::{
    BuildError, DEFAULT_RULES, ExtensionSource, Installed, NamedParts, ProviderChoice, Reloaded,
    ResolvedConfig, StoreChoice, default_tool_budget, extension_sources, provider_for,
};
pub use config::{
    agent_timing, configured_providers, extension_params, kernel_config, price_table, saved_models,
    tree_limits, with_agent_files,
};
pub use creds::{FileGrants, UserGrants};
/// The local session store and its Cloud outbox, for the node's replication
/// (platform decision 0013): `orrery-cli` reaches them through this facade
/// (`cargo xtask deps-check` rule 1), by a name that is not the vendor's.
pub use features::session_store;
pub use memory::KernelMemory;
/// The load-time action check, for `orrery ui preview` (plan 42).
pub use mods::{check as check_mod, load as load_mod};
/// The catalog drawer the TUI draws with, for `orrery ui preview` (plan 42):
/// `orrery-cli` reaches a client crate only through this facade
/// (`cargo xtask deps-check` rule 1).
pub use orrery_cells;
pub use plan::{Skip, skip_for};
pub use steps::KernelSteps;
pub use surfaces::{KernelSurfaces, NoPatches, SurfacePatches};

/// A provider's catalog of windows: its served def's, else the linked one's.
fn windows_of(
    choice: &ProviderChoice,
    served: &[orrery_ext_api::def::ProviderDef],
) -> orrery_ext_api::def::WindowSheet {
    build::served_def(choice, served).map_or_else(
        || features::provider_windows(choice),
        |def| def.windows.clone(),
    )
}

/// A model's window, first found wins (decision 0070): `[windows."<model>"]`
/// in configuration, the window the provider says it runs the model at
/// (Ollama's `contextLength`), what the provider's latest listing reported,
/// what its extension's sheet declares. A model with a small and a large
/// version is counted at the one requests get: a provider's run window comes
/// before a listing's maximum. `None` when nothing names the model: the
/// caller falls back to `max_context`. The one resolver the kernel's budget
/// and the footer's meter share.
fn window_of(
    model: &str,
    config: &orrery_ext_api::def::WindowSheet,
    reported: Option<u64>,
    declared: &orrery_ext_api::def::WindowSheet,
) -> Option<u64> {
    [
        config.window(model),
        reported,
        models::listed_window(model),
        declared.window(model),
    ]
    .into_iter()
    .flatten()
    .find(|w| *w > 0)
}

/// Each model's output ceiling (audit item 74): `configured` capped by the
/// model's listed limit. `configured` is the kernel's already-folded value, so
/// exactly the default means no layer set it and the listing wins.
fn output_of(configured: u64) -> orrery_kernel::WindowOf {
    let configured = (configured != config::DEFAULT_MAX_OUTPUT_TOKENS).then_some(configured);
    Arc::new(move |model: &str| {
        Some(config::output_limit(
            configured,
            models::listed_output(model),
        ))
    })
}

/// A tool's command, as a person types it (decision 0020).
#[derive(Clone, Debug, PartialEq)]
pub struct ToolCommand {
    /// What is typed, without the slash: `theme`, `theme toggle`.
    pub command: String,
    /// The tool it calls, `<ext>.<name>`.
    pub tool: String,
    /// The tool's description.
    pub description: String,
    /// The tool's input schema: where typed text goes.
    pub schema: serde_json::Value,
}

/// A built harness: a runtime, a kernel, and the session it opened.
pub struct Harness {
    runtime: tokio::runtime::Runtime,
    kernel: Arc<Kernel>,
    /// What the tool registry is built from, for [`Harness::reload_tools`].
    tools: Arc<tokio::sync::Mutex<build::Tools>>,
    /// What `extensions/status` reads (decision 0066 §9).
    extensions: status::Source,
    router: orrery_router::Router,
    surfaces: surfaces::KernelSurfaces,
    store: Arc<dyn SessionStore>,
    engine: Arc<PolicyEngine>,
    /// Starts what the person typed ([`Harness::check_command`]).
    broker: Arc<PolicyBroker>,
    ledger: Ledger,
    /// The conversation turns go to: a session and its root branch. Behind a
    /// lock because [`Harness::new_conversation`] starts another.
    /// Shared with core's agent facade (decision 0021).
    conversation: Arc<parking_lot::RwLock<(SessionId, BranchId)>>,
    scope: AgentScope,
    /// The inbox of the run in flight, if one is (decision 0008). Input sent
    /// while it is here joins that run instead of starting another.
    active: Arc<parking_lot::Mutex<Option<Arc<Inbox>>>>,
    /// What the host facades reach late (plan 40 W3.3a): the client's run,
    /// screen and timers.
    ports: Arc<facades::Ports>,
    /// The process hosts, for starting declared subscribers.
    hosts: build::RpcHosts,
    /// The agent tree of the run in flight (decision 0008).
    agents: Arc<orrery_agents::Agents>,
    /// The skills in force (decision 0117).
    skills: Arc<skills::SkillBook>,
    /// The session's tasks (decision 0027).
    tasks: Arc<orrery_agents::Tasks>,
    /// What extensions registered at runtime (decision 0010).
    offers: Arc<orrery_ext_api::offer::ExtRegistry>,
    /// Writes the session's entry log (decisions 0006, 0011).
    recorder: resume::Recorder,
    /// What a continued session needs restored when its next run starts.
    resume: parking_lot::Mutex<Option<resume::ResumePlan>>,
    /// Whether this session was opened to continue.
    resumed: bool,
    /// The workflow engine an extension contributed, by id (decision 0009).
    workflows: Option<Arc<dyn orrery_ext_api::workflow::WorkflowEngine>>,
    /// The graders installed extensions serve from their processes (plan 39 P8).
    graders: Vec<orrery_ext_api::def::GraderDef>,
    /// The providers installed extensions serve from their processes (plan 39
    /// P7, P9): the shipped build links none. Read again when the extension
    /// set changes, so an installed provider is choosable without a restart.
    served: Arc<parking_lot::RwLock<Vec<orrery_ext_api::def::ProviderDef>>>,
    /// Where a served provider's stored credentials are read.
    state_dir: std::path::PathBuf,
    /// `[prices]` from configuration, laid over whichever provider is in use
    /// (decision 0019).
    config_prices: orrery_kernel::PriceTable,
    /// `[windows]` from configuration, over every other source of a model's
    /// window (decision 0070).
    config_windows: Arc<orrery_ext_api::def::WindowSheet>,
    /// The provider the kernel talks to, asked first for a model's window.
    provider: Arc<dyn orrery_provider::Provider>,
    /// How many tokens the provider in use's extension says its models hold:
    /// shared with the kernel's [`window_of`] resolver.
    windows: Arc<parking_lot::RwLock<orrery_ext_api::def::WindowSheet>>,
    /// Who holds the session's writer lease, and where it can be reached
    /// (platform plan 01 gap 7). Kept so a fresh conversation, or an
    /// endpoint learned after the build, is claimed the same way.
    holder: parking_lot::Mutex<orrery_session::Holder>,
}

impl std::fmt::Debug for Harness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Harness")
            .field("session", &self.session())
            .field("kernel", &self.kernel)
            .finish_non_exhaustive()
    }
}

impl Harness {
    /// What the host facades reach late: a client sets its run
    /// ([`facades::Ports::set_run`]) and its screen
    /// ([`facades::Ports::set_ui`]), and says when the person typed
    /// ([`facades::Ports::person_input`]).
    #[must_use]
    pub fn ports(&self) -> &Arc<facades::Ports> {
        &self.ports
    }

    /// Start every process extension that declared `subscribes` (decision
    /// 0074 §4): the client calls it once a session is open and its first
    /// frame is drawn. A failure is logged and the rest still start.
    pub async fn start_subscribers(&self) {
        #[cfg(feature = "rpc-extensions")]
        {
            let hosts = self.hosts.lock().clone();
            for host in hosts {
                for (ext, why) in host.start_declared_subscribers().await {
                    tracing::warn!(target: "orrery.harness.build", %ext, why, "a subscriber did not start");
                }
            }
        }
    }

    /// The session is over: every process its extensions and MCP servers run
    /// in is stopped, whoever still holds this harness. For good: an
    /// extension stopped here does not start again.
    pub async fn stop_processes(&self) {
        #[cfg(feature = "rpc-extensions")]
        {
            use orrery_host::ExtensionHost as _;
            let hosts = self.hosts.lock().clone();
            // Together: each is asked nicely first, and they do not wait for one another.
            futures_util::future::join_all(hosts.iter().flat_map(|host| {
                let loaded = orrery_host_rpc::RpcHost::status(host);
                loaded
                    .into_iter()
                    .map(move |s| async move { host.unload(&s.ext).await })
            }))
            .await;
        }
        self.tools.lock().await.stop_servers().await;
    }

    /// Restart a process extension (`/ext restart`, decision 0089): stopped,
    /// its crashes forgotten, started again. `None` when no process host has
    /// it loaded; `Some(Err)` with why when it did not come back up.
    pub async fn restart_extension(&self, ext: &str) -> Option<Result<(), String>> {
        #[cfg(feature = "rpc-extensions")]
        {
            let ext = orrery_proto::ExtId::new(ext).ok()?;
            let hosts = self.hosts.lock().clone();
            for host in hosts {
                if let Some(done) = host.restart(&ext).await {
                    return Some(done);
                }
            }
        }
        #[cfg(not(feature = "rpc-extensions"))]
        let _ = ext;
        None
    }

    /// The prompts every MCP server offers, as commands (decision 0084 §4).
    /// Connects to each server to ask; one that does not answer adds none.
    pub async fn mcp_prompts(&self) -> Vec<orrery_mcp::PromptCommand> {
        let Some((connector, specs)) = self.tools.lock().await.mcp_connector() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for spec in specs {
            if let Ok(prompts) = connector.prompts(&spec.name).await {
                out.extend(orrery_mcp::prompt_commands(&spec.name, &prompts).unwrap_or_default());
            }
        }
        out
    }

    /// One MCP prompt, filled in: what `prompts/get` answered.
    ///
    /// # Errors
    ///
    /// No server is declared, or the server refused.
    pub async fn mcp_prompt(
        &self,
        server: &str,
        name: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let (connector, _) = self
            .tools
            .lock()
            .await
            .mcp_connector()
            .ok_or("no MCP server is declared")?;
        connector
            .prompt(server, name, arguments)
            .await
            .map_err(|e| e.to_string())
    }

    /// The resources every MCP server offers.
    pub async fn mcp_resources(&self) -> Vec<orrery_mcp::Readable> {
        let Some((connector, specs)) = self.tools.lock().await.mcp_connector() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for spec in specs {
            if let Ok(listed) = connector.resources(&spec.name).await {
                out.extend(orrery_mcp::readables(&spec.name, &listed).unwrap_or_default());
            }
        }
        out
    }

    /// Read one MCP resource: what `resources/read` answered.
    ///
    /// # Errors
    ///
    /// No server is declared, or the server refused.
    pub async fn mcp_read(&self, server: &str, uri: &str) -> Result<serde_json::Value, String> {
        let (connector, _) = self
            .tools
            .lock()
            .await
            .mcp_connector()
            .ok_or("no MCP server is declared")?;
        connector.read(server, uri).await.map_err(|e| e.to_string())
    }

    /// Assemble everything, and open a session.
    ///
    /// # Errors
    ///
    /// [`BuildError`] when the runtime will not start, the store will not open,
    /// the rules will not compile, a provider will not load, or a first-party
    /// extension contributed nothing at all.
    pub fn build(config: ResolvedConfig) -> Result<Self, BuildError> {
        // Pinned: the default is one worker per core; the work here is I/O, and
        // what blocks goes through `spawn_blocking` or `block_in_place`.
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .map_err(BuildError::Runtime)?;
        let assembled = runtime.block_on(build::assemble(&config))?;
        let config_prices = config.kernel.prices.clone();
        let config_windows = Arc::new(config.kernel.windows.iter().fold(
            orrery_ext_api::def::WindowSheet::from("configuration", ""),
            |sheet, (model, tokens)| sheet.with(model.clone(), *tokens),
        ));
        let served = assembled.tools.served();
        let harness = Self {
            config_prices,
            config_windows,
            provider: assembled.provider,
            windows: Arc::new(parking_lot::RwLock::new(windows_of(
                &config.provider,
                &served,
            ))),
            served: Arc::new(parking_lot::RwLock::new(served)),
            state_dir: config.state_dir.clone(),
            holder: parking_lot::Mutex::new(orrery_session::Holder {
                pid: std::process::id(),
                kind: config.holder.clone(),
                endpoint: config.endpoint.clone(),
            }),
            runtime,
            kernel: assembled.kernel,
            extensions: assembled.tools.status_source(),
            broker: Arc::clone(&assembled.tools.facade),
            tools: Arc::new(tokio::sync::Mutex::new(assembled.tools)),
            router: assembled.router,
            surfaces: assembled.surfaces,
            store: assembled.store,
            engine: assembled.engine,
            ledger: assembled.ledger,
            conversation: assembled.conversation,
            scope: assembled.scope,
            active: Arc::new(parking_lot::Mutex::new(None)),
            ports: assembled.ports,
            hosts: assembled.hosts,
            agents: assembled.agents,
            tasks: assembled.tasks,
            offers: assembled.offers,
            recorder: {
                // A quit before this process runs anything still closes the
                // tree the last run left (decision 0032).
                assembled
                    .recorder
                    .resume_last(assembled.plan.as_ref().and_then(|p| p.last_run.clone()));
                assembled.recorder
            },
            resumed: assembled.plan.is_some(),
            resume: parking_lot::Mutex::new(assembled.plan),
            workflows: assembled.workflows,
            graders: assembled.graders,
            skills: assembled.skills,
        };
        harness.refresh_on_registration();
        harness.budget_by_window();
        harness.open_own_output();
        // A timer that holds keeps the run in flight alive (decision 0078).
        #[cfg(feature = "rpc-extensions")]
        {
            let active = Arc::clone(&harness.active);
            assembled
                .timers
                .set_holds(Arc::new(move |ext: &str, timer: u64| {
                    let inbox = active.lock().clone()?;
                    Some(Box::new(inbox.hold(format!("ext:{ext} timer {timer}"))) as Box<dyn Send>)
                }));
        }
        #[cfg(not(feature = "rpc-extensions"))]
        let () = assembled.timers;
        Ok(harness)
    }

    /// The skills in force, and which each agent has loaded (decision 0117).
    #[must_use]
    pub fn skills(&self) -> &Arc<skills::SkillBook> {
        &self.skills
    }

    /// Replace the skills in force, from the next turn on: a person added one.
    pub fn set_skills(&self, skills: Vec<orrery_skills::SkillRef>) {
        self.skills.replace(skills);
        self.kernel.refresh_top();
    }

    /// What fills the window now, by part (decision 0115 §7).
    ///
    /// # Errors
    ///
    /// When the store would not answer.
    pub async fn context_report(
        &self,
    ) -> Result<orrery_kernel::ContextReport, orrery_kernel::KernelError> {
        let branch = self.conversation.read().1;
        self.kernel
            .context_report(self.session(), branch, &self.scope)
            .await
    }

    /// Compact the conversation now, for a person (decision 0120 §2). The caller
    /// waits for a turn in flight first: a compaction takes the branch's lease.
    ///
    /// # Errors
    ///
    /// When the store would not answer. A compaction that could not be done is
    /// a [`CompactAnswer`](orrery_kernel::CompactAnswer).
    pub async fn compact(
        &self,
        keep: Option<u32>,
        prompt: Option<String>,
        by: orrery_kernel::CompactBy,
        cancel: CancellationToken,
    ) -> Result<orrery_kernel::CompactAnswer, orrery_kernel::KernelError> {
        let (session, branch) = *self.conversation.read();
        let lease = self.store.lease(branch).await?;
        self.kernel
            .compact_now(
                &lease,
                session,
                self.scope.clone(),
                orrery_kernel::CompactRequest {
                    keep,
                    instructions: prompt,
                    by,
                    ..Default::default()
                },
                cancel,
            )
            .await
    }

    /// The kernel budgets each pass against [`window_of`] for the model in
    /// use (decision 0070), and the provider is listed once in the
    /// background so its live windows are known before the first turn.
    /// Best-effort: no key, no network or an error leaves them unknown.
    fn budget_by_window(&self) {
        let (config, declared) = (self.config_windows.clone(), self.windows.clone());
        let provider = self.provider.clone();
        self.kernel.set_windows(Arc::new(move |model: &str| {
            window_of(
                model,
                &config,
                provider.context_window(model),
                &declared.read(),
            )
        }));
        self.kernel
            .set_output_limits(output_of(self.kernel.config().max_output_tokens));
        let provider = self.provider.clone();
        self.runtime.spawn(async move {
            if let Ok(Ok(Some(listed))) =
                tokio::time::timeout(models::DEFAULT_TIMEOUT, provider.models()).await
            {
                models::remember(&listed);
            }
        });
    }

    /// From now on, a tool an extension registers or disposes after it loaded
    /// (decision 0010 §2; a process extension's `ext/register`, plan 39 P8)
    /// reaches the next call: the registry is built again, MCP connections
    /// kept. Several at once make one rebuild.
    fn refresh_on_registration(&self) {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (tools, kernel) = (Arc::downgrade(&self.tools), Arc::downgrade(&self.kernel));
        let (handle, pending) = (
            self.runtime.handle().clone(),
            Arc::new(AtomicBool::new(false)),
        );
        self.offers.listen(Arc::new(move |event| {
            let orrery_ext_api::offer::OfferEvent::Registered { kind, .. } = event else {
                return;
            };
            if kind != "tool" || pending.swap(true, Ordering::SeqCst) {
                return;
            }
            let (tools, kernel, pending) = (tools.clone(), kernel.clone(), pending.clone());
            handle.spawn(async move {
                let (Some(tools), Some(kernel)) = (tools.upgrade(), kernel.upgrade()) else {
                    return;
                };
                let tools = tools.lock().await;
                // Cleared under the lock: a change after this point rebuilds again.
                pending.store(false, Ordering::SeqCst);
                kernel.set_registry(Arc::new(tools.refresh().await));
            });
        }));
    }

    /// Price turns as this provider's sheet says, with configuration over
    /// it: what switching provider does (decision 0019).
    pub fn use_prices_of(&self, choice: &ProviderChoice) {
        let prices = match build::served_def(choice, &self.served.read()) {
            Some(def) => features::prices_of(def),
            None => features::provider_prices(choice),
        };
        self.kernel.set_prices(prices.overlaid(&self.config_prices));
    }

    /// The provider a choice names when an extension this harness loaded
    /// serves it from its own process (plan 39 P7, P9). `None`: none does, and
    /// the caller falls back to [`provider_for`].
    #[must_use]
    pub fn served_provider(
        &self,
        choice: &ProviderChoice,
    ) -> Option<Result<Arc<dyn orrery_provider::Provider>, BuildError>> {
        build::process_provider(choice, &self.served.read(), &self.state_dir)
    }

    /// Measure context against this provider's catalog: what switching
    /// provider does to the footer's meter.
    pub fn use_windows_of(&self, choice: &ProviderChoice) {
        *self.windows.write() = windows_of(choice, &self.served.read());
    }

    /// How many tokens the model in use holds: the window the kernel budgets
    /// against (decision 0070), [`window_of`] else the provider's
    /// [`max_context`](orrery_provider::Capabilities::max_context). `None`
    /// only when that is zero.
    #[must_use]
    pub fn context_window(&self) -> Option<u64> {
        let model = self.kernel.model();
        window_of(
            &model,
            &self.config_windows,
            self.provider.context_window(&model),
            &self.windows.read(),
        )
        .or(Some(self.provider.capabilities().max_context))
        .filter(|w| *w > 0)
    }

    /// Whether the model in use is priced, and if not, the key that would
    /// price it (decision 0019).
    ///
    /// # Errors
    ///
    /// The sentence to show when nothing prices the model.
    pub fn priced(&self) -> Result<(), String> {
        let model = self.kernel.model();
        if self.kernel.prices().price(&model).is_some() {
            Ok(())
        } else {
            Err(format!(
                "no price for `{model}`: set [prices.\"{model}\"] inputPerMillion / outputPerMillion (micro-USD)"
            ))
        }
    }

    /// The runtime, for an embedder that has none.
    #[must_use]
    pub fn handle(&self) -> tokio::runtime::Handle {
        self.runtime.handle().clone()
    }

    /// The bridge for sync embedders — the desktop app's Tauri commands.
    pub fn block_on<F: std::future::Future>(&self, f: F) -> F::Output {
        self.runtime.block_on(f)
    }

    /// The kernel.
    #[must_use]
    pub fn kernel(&self) -> Arc<Kernel> {
        self.kernel.clone()
    }

    /// The turn tree.
    #[must_use]
    pub fn store(&self) -> &Arc<dyn SessionStore> {
        &self.store
    }

    /// Every extension this session knows, as `extensions/status` shows it
    /// (decision 0066 §9). [`status::aggregate`] adds the kernel's row.
    #[must_use]
    pub fn extension_rows(&self) -> Vec<orrery_host::ExtStatus> {
        self.extensions.rows()
    }

    /// The tools a turn can reach, for a caller that dispatches one itself —
    /// a workflow's `tool` step does, and it makes no model call to do it.
    #[must_use]
    pub fn registry(&self) -> Arc<orrery_tools::Registry> {
        self.kernel.registry()
    }

    /// Apply a changed extension set without a restart (decision 0108): an
    /// extension no longer in `installed` is unloaded through the host's
    /// disposer and the tool registry is built again over `mcp_servers`; with
    /// `attach` (`/extensions reload`) a new one is loaded and an updated one
    /// restarted too. The next call resolves against it; a call already
    /// resolved finishes where it was. `None`: nothing changed.
    pub async fn reload_tools(
        &self,
        installed: Installed,
        mcp_servers: Vec<orrery_mcp::ServerSpec>,
        attach: bool,
    ) -> Option<Reloaded> {
        let (tools, kernel, served) =
            (self.tools.clone(), self.kernel.clone(), self.served.clone());
        // On the harness's own runtime: the servers' and extensions' tasks
        // live as long as the session, whoever asked.
        let rebuilt = self.runtime.spawn(async move {
            let mut tools = tools.lock().await;
            let (registry, done) = tools.reload(installed, &mcp_servers, attach).await;
            let registry = registry?;
            // What an extension serves besides tools: its providers, for
            // `/providers`, `/model` and a switch.
            let now = tools.served();
            features::serve_providers(now.clone());
            *served.write() = now;
            kernel.set_registry(Arc::new(registry));
            Some(done)
        });
        rebuilt.await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the tool registry could not be rebuilt; the old one stays");
            None
        })
    }

    /// Every tool that carries a command (decision 0020), from every source
    /// — a manifest's tools and those registered at runtime.
    #[must_use]
    pub fn tool_commands(&self) -> Vec<ToolCommand> {
        self.registry()
            .entries()
            .filter(|e| e.state == orrery_tools::ExtState::Live)
            .filter_map(|e| {
                e.spec.command.as_ref().map(|command| ToolCommand {
                    command: command.clone(),
                    tool: e.r#ref.to_string(),
                    description: e.spec.description.clone(),
                    schema: e.spec.input_schema.clone(),
                })
            })
            .collect()
    }

    /// The kernel's surface store, for the composition root that has to tell
    /// it when a turn starts and when it seals.
    #[must_use]
    pub fn surfaces(&self) -> &surfaces::KernelSurfaces {
        &self.surfaces
    }

    /// The router the declared `[[route]]` rules built.
    #[must_use]
    pub fn router(&self) -> &orrery_router::Router {
        &self.router
    }

    /// Everything a workflow's steps reach the system through.
    ///
    /// Separate from [`run_workflow`](Self::run_workflow) so a caller that
    /// wants to observe the steps can hand them to an engine of its own.
    #[must_use]
    pub fn steps(&self, cancel: CancellationToken) -> steps::KernelSteps {
        steps::KernelSteps::new(
            self.kernel.clone(),
            self.store.clone(),
            self.registry(),
            self.session(),
            self.branch(),
            self.scope.clone(),
            self.router.clone(),
        )
        .cancelled_by(cancel)
        // What extensions declared about their agents is bound into every
        // step that runs one (invariant 8).
        .with_definitions(self.offers.agent_definitions())
    }

    /// Every grader this session can install: the ones this build links
    /// ([`features::graders`]) and the ones installed extensions serve from
    /// their own processes (plan 39 P8), each built over the same context.
    ///
    /// shortcut: the process graders are the set the session opened with; an
    /// extension installed mid-session is not among them until the next one.
    #[must_use]
    pub fn graders(
        &self,
        broker: Arc<dyn orrery_ext_api::BrokerFacade>,
        store: Option<Arc<dyn SessionStore>>,
        judge: Option<(Arc<dyn orrery_provider::Provider>, String)>,
    ) -> Vec<Arc<dyn orrery_grader::Grader>> {
        let ctx = orrery_ext_api::def::GraderCtx::new(broker.clone())
            .with_store(store.clone())
            .with_judge(judge.clone());
        let mut out = features::graders(broker, store, judge);
        out.extend(self.graders.iter().filter_map(|def| (def.build)(&ctx)));
        out
    }

    /// Run a workflow file to its end, on the engine an extension contributes
    /// (decision 0009; id `workflows`), over this harness's steps.
    ///
    /// A loop that never satisfies its predicate stops at `max_iterations`,
    /// or at the budget, on counters the engine and the kernel own — not on a
    /// prompt's good behaviour — and the cap is in the answer.
    ///
    /// # Errors
    ///
    /// What is wrong with the file, or that no workflow engine is registered.
    pub async fn run_workflow(
        &self,
        text: &str,
        file: &str,
        budget: Option<orrery_proto::Budget>,
        cancel: CancellationToken,
    ) -> Result<orrery_ext_api::workflow::WorkflowReport, String> {
        let engine = self.workflows.clone().ok_or_else(|| {
            "no workflow engine is registered: this build has no `workflows` extension".to_owned()
        })?;
        let steps: Arc<dyn orrery_ext_api::workflow::StepCalls> =
            Arc::new(self.steps(cancel.clone()));
        engine.run(text, file, budget, steps, cancel).await
    }

    /// The policy engine, for `permissions explain` and for a reload.
    #[must_use]
    pub fn engine(&self) -> &Arc<PolicyEngine> {
        &self.engine
    }

    /// Whether the rules let the person's own command `line` run, as
    /// [`Harness::check_command`] would.
    ///
    /// # Errors
    ///
    /// The rule that refuses it.
    pub fn allows_command(&self, line: &str) -> Result<(), orrery_ext_api::BrokerError> {
        self.broker
            .allows_typed(&orrery_ext_api::SpawnRequest::shell(line))
    }

    /// Run a command line the person typed, in the working folder, and say how
    /// it went (decision 0201). `None` when `leave` ended it.
    ///
    /// # Errors
    ///
    /// A rule refused it, or it could not be started.
    pub async fn check_command(
        &self,
        line: &str,
        leave: &CancellationToken,
    ) -> Result<Option<until::Checked>, orrery_ext_api::BrokerError> {
        let limit = until::limit(self.broker.wall_clock());
        until::check(&self.broker, line, limit, leave).await
    }

    /// What loaded, what degraded, what failed, what was skipped.
    #[must_use]
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    /// The session this harness opened.
    #[must_use]
    pub fn session(&self) -> SessionId {
        self.conversation.read().0
    }

    /// Its root branch.
    #[must_use]
    pub fn branch(&self) -> BranchId {
        self.conversation.read().1
    }

    /// Let the agent read what this session's own calls and tasks printed (decision 0206). Tasks
    /// log where the first session of this process put them, whatever conversation is open.
    fn open_own_output(&self) {
        let session = std::path::PathBuf::from(self.session().to_string());
        let tasks = self.tasks.log_dir();
        let first = tasks.as_deref().and_then(std::path::Path::file_name);
        let folders = [
            ("output", Some(session.as_os_str())),
            ("tasks", Some(session.as_os_str())),
            ("tasks", first),
        ];
        self.engine
            .set_own_output(folders.into_iter().filter_map(|(kind, of)| {
                Some((self.state_dir.clone(), std::path::Path::new(kind).join(of?)))
            }));
    }

    /// Start a fresh conversation: a new session in the same store, with the
    /// same kernel, tools and rules. The next turn has no history; the old
    /// session is kept, and `orrery replay` still draws it.
    ///
    /// # Errors
    ///
    /// [`SessionError`](orrery_session::SessionError) when the store will not
    /// create or open one.
    pub async fn new_conversation(
        &self,
        workspace: &str,
        profile: &str,
    ) -> Result<SessionId, orrery_session::SessionError> {
        let session = self.store.create(workspace, profile).await?;
        let branch = self.store.open(session).await?.root;
        let old = self.conversation.read().0;
        let holder = self.holder.lock().clone();
        self.store.claim(session, holder).await?;
        let _ = self.store.release(old).await;
        self.recorder.switch(session);
        *self.conversation.write() = (session, branch);
        self.open_own_output();
        Ok(session)
    }

    /// Carry on an earlier session (`/resume`): the next turn has its history.
    /// Its calls left open are closed first, as a resumed start does. The
    /// current one is kept, and resuming it again does nothing.
    ///
    /// # Errors
    ///
    /// [`SessionError`](orrery_session::SessionError) when the store will not
    /// open, repair or claim it: another live process holding it, most of all.
    pub async fn resume_conversation(
        &self,
        session: SessionId,
    ) -> Result<(), orrery_session::SessionError> {
        let old = self.conversation.read().0;
        if session == old {
            return Ok(());
        }
        let branch = self.store.open(session).await?.root;
        crate::resume::repair(&self.store, branch).await?;
        let holder = self.holder.lock().clone();
        self.store.claim(session, holder).await?;
        let _ = self.store.release(old).await;
        self.recorder.switch(session);
        *self.conversation.write() = (session, branch);
        self.open_own_output();
        Ok(())
    }

    /// Write where this process can be reached into the session's writer
    /// lease (platform plan 01 gap 7): a second process refused the session
    /// is told where to attach instead of only that it is held.
    ///
    /// # Errors
    ///
    /// [`SessionError`](orrery_session::SessionError) when the store will not
    /// take the claim.
    pub async fn advertise(
        &self,
        endpoint: Option<String>,
    ) -> Result<(), orrery_session::SessionError> {
        let holder = {
            let mut holder = self.holder.lock();
            holder.endpoint = endpoint;
            holder.clone()
        };
        let session = self.conversation.read().0;
        self.store.claim(session, holder).await
    }

    /// The writer lease this process holds: its pid, its kind and where it
    /// can be reached.
    #[must_use]
    pub fn holder(&self) -> orrery_session::Holder {
        self.holder.lock().clone()
    }

    /// The main agent's scope.
    #[must_use]
    pub fn scope(&self) -> &AgentScope {
        &self.scope
    }

    /// Submit one turn on the root branch and wait for it.
    ///
    /// The shortest path from a string to a finished turn, which is what
    /// `orrery run -p "…"` (plan 17) is.
    ///
    /// # Errors
    ///
    /// [`orrery_kernel::KernelError`] when the harness itself broke. A ceiling,
    /// a refusal, a cancellation and a login prompt are all
    /// [`TurnOutcome`] values.
    pub async fn submit(
        &self,
        text: impl Into<String>,
        cancel: CancellationToken,
    ) -> Result<TurnOutcome, orrery_kernel::KernelError> {
        let (session, branch) = *self.conversation.read();
        let lease = self.store.lease(branch).await?;
        self.kernel
            .run_turn(
                lease,
                TurnInput::new(session, UserInput::text(text), self.scope.clone()),
                cancel,
            )
            .await
    }

    /// Send input to the run in flight (decision 0008).
    ///
    /// `true` when it joined that run at `target`; `false` when no run is
    /// going (or the one going has just stopped taking input), and the caller
    /// starts one with [`Harness::run`].
    pub fn send(&self, input: UserInput, source: InputSource, target: SendTarget) -> bool {
        // Files the model cannot be shown do not join the run: the caller
        // starts one of its own, which says why (decision 0050 §5).
        let Ok(input) = self.resolve_input(input) else {
            return false;
        };
        self.active
            .lock()
            .as_ref()
            .is_some_and(|inbox| inbox.send(input, source, target))
    }

    /// `input` with the files a person attached resolved into what the
    /// model is shown (decision 0050): text inline, images where the provider
    /// reads them.
    ///
    /// # Errors
    ///
    /// [`orrery_kernel::attach::AttachError`] naming the file that cannot go,
    /// and what to do instead.
    pub fn resolve_input(
        &self,
        input: UserInput,
    ) -> Result<UserInput, orrery_kernel::attach::AttachError> {
        orrery_kernel::attach::resolve_input(input, self.kernel.reads())
    }

    /// The agent tree: spawn, messaging, locks, the internal tools' backend.
    #[must_use]
    pub fn agents(&self) -> &Arc<orrery_agents::Agents> {
        &self.agents
    }

    /// The session's tasks (decision 0027): agents attached and in the
    /// background, and the processes core started.
    #[must_use]
    pub fn tasks(&self) -> &Arc<orrery_agents::Tasks> {
        &self.tasks
    }

    /// The session is exiting: every process task is killed and marked so
    /// (decision 0027 §4), and this waits, at most `within`, for them to go.
    pub async fn end_tasks(&self, within: std::time::Duration) {
        if self.tasks.kill_all() > 0 {
            self.tasks.settle(within).await;
        }
    }

    /// Whether this session was opened to continue an earlier one.
    #[must_use]
    pub fn resumed(&self) -> bool {
        self.resumed
    }

    /// The first input of the run that was cut off when this session last
    /// closed, if one was: a caller continues it (decision 0011 section 4).
    #[must_use]
    pub fn interrupted(&self) -> Option<String> {
        self.resume
            .lock()
            .as_ref()
            .and_then(|p| p.interrupted.clone())
    }

    /// How many tool calls were closed as interrupted when this session was
    /// opened.
    #[must_use]
    pub fn repaired(&self) -> usize {
        self.resume.lock().as_ref().map_or(0, |p| p.repaired)
    }

    /// Where the session's entry log is written from.
    #[must_use]
    pub fn recorder(&self) -> &resume::Recorder {
        &self.recorder
    }

    /// What extensions registered at runtime: state, actions, commands.
    #[must_use]
    pub fn offers(&self) -> &Arc<orrery_ext_api::offer::ExtRegistry> {
        &self.offers
    }

    /// Whether a run is in flight.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.active.lock().as_ref().is_some_and(|i| i.is_open())
    }

    /// The inbox of the run in flight, for whoever needs to take a hold on it.
    #[must_use]
    pub fn inbox(&self) -> Option<Arc<Inbox>> {
        self.active.lock().clone()
    }

    /// Start a run on the root branch and wait for it to end.
    ///
    /// Everything [`Harness::send`] delivers while it works joins it. The run
    /// ends on a [`RunStop`], whichever way it went.
    ///
    /// # Errors
    ///
    /// [`orrery_kernel::KernelError`] when the harness itself broke.
    pub async fn run(
        &self,
        input: UserInput,
        cancel: CancellationToken,
    ) -> Result<RunStop, orrery_kernel::KernelError> {
        self.run_named(&orrery_proto::TurnId::new().to_string(), input, cancel)
            .await
    }

    /// Close the run's agents (decision 0014 §6), before the run itself is
    /// cancelled: each extension that has agents working is asked first.
    ///
    /// - An extension with no lifecycle, or that answers [`Close::Cancel`],
    ///   has its agents cancelled at once; so do agents no extension owns.
    /// - One that answers [`Close::Wait`] gets up to `[agents] closeGrace`.
    /// - When the grace runs out, or `force` is cancelled (the person
    ///   insisted), each extension still working is told `on_force_close`
    ///   and its agents are cancelled, down the lineage, whatever it does.
    ///
    /// Returns the extensions that were forced.
    ///
    /// [`Close::Cancel`]: orrery_ext_api::lifecycle::Close::Cancel
    /// [`Close::Wait`]: orrery_ext_api::lifecycle::Close::Wait
    pub async fn close_agents(&self, reason: &str, force: CancellationToken) -> Vec<String> {
        use orrery_ext_api::lifecycle::Close;
        let (owners, unowned) = self.agents.working_owners();
        for id in unowned {
            self.agents.cancel(&id);
        }
        let grace = self.agents.timing().close_grace;
        let mut waiting = Vec::new();
        for owner in owners {
            let answer = match self.offers.lifecycle_of(&owner) {
                None => Close::Cancel,
                Some(l) => tokio::select! {
                    a = l.on_close(reason) => a,
                    () = tokio::time::sleep(grace) => Close::Wait,
                    () = force.cancelled() => Close::Wait,
                },
            };
            match answer {
                Close::Cancel => {
                    for id in self.agents.working_owned_by(&owner) {
                        self.agents.cancel(&id);
                    }
                }
                Close::Wait => waiting.push(owner),
            }
        }
        if waiting.is_empty() {
            return Vec::new();
        }
        let mut changes = self.agents.changes();
        let all_done = |waiting: &[String]| {
            waiting
                .iter()
                .all(|o| self.agents.working_owned_by(o).is_empty())
        };
        let _ = tokio::time::timeout(grace, async {
            loop {
                if all_done(&waiting) {
                    return;
                }
                tokio::select! {
                    () = force.cancelled() => return,
                    r = changes.changed() => if r.is_err() { return },
                }
            }
        })
        .await;
        let mut forced = Vec::new();
        for owner in waiting {
            let left = self.agents.working_owned_by(&owner);
            if left.is_empty() {
                continue;
            }
            if let Some(l) = self.offers.lifecycle_of(&owner) {
                l.on_force_close();
            }
            for id in left {
                self.agents.cancel(&id);
            }
            forced.push(owner);
        }
        forced
    }

    /// Resume as an interface (decision 0014 §7): the agents an interrupted
    /// run left, each extension asked which of its own to bring back. The
    /// rest are restored as a record — stopped, `interrupted` — and the note
    /// for their creators names them, so the model re-delegates what it
    /// still needs.
    async fn resume_agents(
        &self,
        session: SessionId,
        agents: Vec<orrery_agents::RestoredAgent>,
    ) -> (
        Vec<orrery_agents::RestoredAgent>,
        Option<(String, Vec<String>)>,
    ) {
        let working =
            |a: &orrery_agents::RestoredAgent| matches!(a.status.as_str(), "busy" | "waiting");
        let mut by_owner: std::collections::BTreeMap<
            String,
            Vec<orrery_ext_api::lifecycle::InterruptedAgent>,
        > = std::collections::BTreeMap::new();
        for a in agents.iter().filter(|a| working(a)) {
            if let Some(owner) = &a.owner {
                by_owner.entry(owner.clone()).or_default().push(
                    orrery_ext_api::lifecycle::InterruptedAgent {
                        id: a.id.clone(),
                        creator: a.parent.clone(),
                        status: a.status.clone(),
                    },
                );
            }
        }
        let mut back = std::collections::HashSet::new();
        for (owner, mine) in by_owner {
            let Some(lifecycle) = self.offers.lifecycle_of(&owner) else {
                continue;
            };
            let asked = lifecycle
                .on_resume(&orrery_ext_api::lifecycle::Resumed {
                    session: session.to_string(),
                    agents: mine.clone(),
                })
                .await;
            // An extension brings back only its own.
            back.extend(
                asked
                    .into_iter()
                    .filter(|id| mine.iter().any(|a| &a.id == id)),
            );
        }
        let mut left = Vec::new();
        let mut ids = Vec::new();
        let agents = agents
            .into_iter()
            .map(|mut a| {
                if working(&a) && !back.contains(&a.id) {
                    left.push(format!("{} (created by {})", a.id, a.parent));
                    ids.push(a.id.clone());
                    a.status = "stopped".to_owned();
                    a.reason = Some("interrupted".to_owned());
                    a.pending.clear();
                    // Recorded: a later resume must not read it as working.
                    self.recorder
                        .record(orrery_session::EntryKind::AgentStatus {
                            id: a.id.clone(),
                            status: a.status.clone(),
                            availability: "open".to_owned(),
                            reason: a.reason.clone(),
                        });
                }
                a
            })
            .collect();
        let note = (!left.is_empty()).then(|| {
            format!(
                "[resumed] These agents were interrupted when the session closed, and were not restarted: {}. \
                 Their work may be partly done — check, and delegate again what you still need.",
                left.join(", ")
            )
        });
        (agents, note.map(|n| (n, ids)))
    }

    /// The process is being left (decision 0028): the run in flight — a
    /// person's, or the one an attached task opened — ends `closed`, which a
    /// continued session carries on, agents and all. Its `run.stop` is
    /// written first, then the run is stopped. Esc and `turn.cancel` are
    /// not this: they stay `cancelled`, and resume leaves them stopped.
    ///
    /// With main idle and agents of its last run still working, that run's
    /// tree ends `closed` instead ([`resume::Recorder::close_tree`]).
    ///
    /// Returns whether a run or a tree was going. The caller waits for it to
    /// settle and then [`resume::Recorder::flush`]es before exiting.
    pub fn close(&self) -> bool {
        // Component data still waiting for its tick goes to the log first.
        self.ports.flush_components();
        self.offers
            .bus()
            .publish(events::session("closed", self.session()));
        let mut closed = self.recorder.close_run().is_some();
        // Main idle, its agents working (decision 0032): the tree is cut
        // off, and a continued session carries them on.
        if !closed && self.agents_working() > 0 {
            closed = self.recorder.close_tree().is_some();
        }
        // Leaving ends the session: its processes go with it (decision 0027
        // §4), recorded `killed`.
        self.tasks.kill_all();
        let stop = RunStop::Closed {
            usage: orrery_proto::Usage::default(),
        };
        if let Some(inbox) = self.active.lock().as_ref() {
            inbox.set_stop(stop.clone());
        }
        self.agents.stop_run(stop);
        closed
    }

    /// A continued session whose main had finished while its agents worked
    /// on (decision 0032): those agents are put back and continue now, main
    /// idle — each report starts main's next run through the host's waker,
    /// as it would have. Those not asked back (decision 0014 §7) are named
    /// to main through `wake`, the host's waker, so main is told at once;
    /// when it cannot take it, main's next run hears it. `false` when there
    /// is nothing of the kind to continue; a cut-off main run is continued
    /// by running it ([`Harness::interrupted`]).
    pub async fn continue_agents(&self, wake: impl Fn(&orrery_agents::Wake) -> bool) -> bool {
        let plan = {
            let mut slot = self.resume.lock();
            if !slot
                .as_ref()
                .is_some_and(|p| p.outlived && !p.agents.is_empty())
            {
                return false;
            }
            slot.take()
        };
        let Some(plan) = plan else { return false };
        let (session, _) = *self.conversation.read();
        // The tree is rebuilt around an idle main: a run's worth of state
        // with no run in it.
        let inbox = Arc::new(Inbox::new());
        self.agents.begin_run(
            session,
            self.scope.clone(),
            Arc::clone(&inbox),
            CancellationToken::new(),
        );
        let (agents, note) = self.resume_agents(session, plan.agents).await;
        self.agents.restore(agents, resume::CONTINUE_NOTE);
        self.agents.end_main_run(&inbox);
        if let Some((note, ids)) = note {
            self.offers.bus().publish(
                orrery_ext_api::events::BusEvent::new(
                    orrery_ext_api::events::EventKind::Run,
                    "resumed",
                )
                .agent(orrery_agents::MAIN)
                .detail(serde_json::json!({ "note": note })),
            );
            let told = wake(&orrery_agents::Wake {
                from: orrery_agents::MAIN.to_owned(),
                headline: format!("{} interrupted · not restarted", ids.join(", ")),
                text: note.clone(),
            });
            if !told {
                // Main hears it with its next run.
                *self.resume.lock() = Some(resume::ResumePlan {
                    resumed: true,
                    main_pending: vec![note],
                    ..resume::ResumePlan::default()
                });
            }
        }
        true
    }

    /// Esc on an attached task (decisions 0027 §2, 0028): the agent the
    /// main thread waits on is cancelled, with every agent under it, and its
    /// run ends `cancelled`, so a continued session does not carry it on.
    /// The agents stay in the session, `stopped`. False when no such task
    /// is going.
    pub fn cancel_attached(&self) -> bool {
        match self.recorder.current_run() {
            Some(run) if run.starts_with(resume::ATTACHED_RUN) => {
                self.recorder.run_stop(&run, "cancelled");
                self.agents.stop_run(RunStop::Cancelled {
                    reason: orrery_proto::CancelReason::User,
                    usage: orrery_proto::Usage::default(),
                });
                true
            }
            _ => false,
        }
    }

    /// How many agents besides the main one are working or waiting now.
    #[must_use]
    pub fn agents_working(&self) -> usize {
        let (owners, unowned) = self.agents.working_owners();
        unowned.len()
            + owners
                .iter()
                .map(|o| self.agents.working_owned_by(o).len())
                .sum::<usize>()
    }

    /// [`Harness::run`], under the id clients know the run by, so the session
    /// log and the wire name it the same.
    ///
    /// # Errors
    ///
    /// As [`Harness::run`].
    pub async fn run_named(
        &self,
        run: &str,
        input: UserInput,
        cancel: CancellationToken,
    ) -> Result<RunStop, orrery_kernel::KernelError> {
        self.run_named_by(run, input, orrery_proto::Origin::Person, cancel)
            .await
    }

    /// [`Harness::run_named`] on input someone other than the person sent:
    /// its stored row carries `by` (decision 0076 §1), so a run an extension
    /// started is never recorded as the person's.
    ///
    /// # Errors
    ///
    /// As [`Harness::run`].
    pub async fn run_named_by(
        &self,
        run: &str,
        input: UserInput,
        by: orrery_proto::Origin,
        cancel: CancellationToken,
    ) -> Result<RunStop, orrery_kernel::KernelError> {
        // The person's files, put into the turn's context — or the run says
        // why not, before anything else happens (decision 0050).
        let input = match self.resolve_input(input) {
            Ok(input) => input,
            Err(e) => {
                return Ok(RunStop::Failed {
                    code: e.code().to_owned(),
                    message: e.to_string(),
                    usage: orrery_proto::Usage::default(),
                });
            }
        };
        let (session, branch) = *self.conversation.read();
        let inbox = Arc::new(Inbox::new());
        inbox.observe(self.recorder.inbox_observer(orrery_agents::MAIN));
        self.recorder.run_start(run, &input.text);
        *self.active.lock() = Some(Arc::clone(&inbox));
        let lease = match self.lease_when_free(branch, &cancel).await {
            Ok(Some(lease)) => lease,
            Ok(None) => {
                inbox.close();
                self.recorder.run_stop(run, "cancelled");
                return Ok(RunStop::Cancelled {
                    reason: orrery_proto::CancelReason::User,
                    usage: orrery_proto::Usage::default(),
                });
            }
            Err(e) => {
                inbox.close();
                return Err(e.into());
            }
        };
        self.agents.begin_run(
            session,
            self.scope.clone(),
            Arc::clone(&inbox),
            cancel.clone(),
        );
        self.offers.bus().publish(
            orrery_ext_api::events::BusEvent::new(
                orrery_ext_api::events::EventKind::Run,
                "started",
            )
            .agent(orrery_agents::MAIN)
            .detail(serde_json::json!({ "run": run, "input": input.text })),
        );
        // The first run of a continued session puts back what was cut off:
        // the lineage as it was, and — decision 0014 §7 — only the agents
        // their extensions ask back. The creator of the rest is told.
        let plan = self.resume.lock().take();
        if let Some(plan) = plan {
            let (agents, note) = self.resume_agents(session, plan.agents).await;
            self.agents.restore(agents, resume::CONTINUE_NOTE);
            if let Some((note, _)) = note {
                // On the bus too, so a host can show the person (decision
                // 0014 §7); the model gets it as input.
                self.offers.bus().publish(
                    orrery_ext_api::events::BusEvent::new(
                        orrery_ext_api::events::EventKind::Run,
                        "resumed",
                    )
                    .agent(orrery_agents::MAIN)
                    .detail(serde_json::json!({ "note": note })),
                );
                inbox.send(
                    UserInput::text(note),
                    InputSource::Person,
                    SendTarget::Queue,
                );
            }
            for pending in plan.main_pending {
                inbox.send(
                    UserInput::text(pending),
                    InputSource::Person,
                    SendTarget::Queue,
                );
            }
        }
        let ledgers = self.agents.main_ledgers();
        let stop = orrery_kernel::with_ledgers(
            ledgers,
            self.kernel.run(
                lease,
                TurnInput::new(session, input, self.scope.clone()).by(by),
                Arc::clone(&inbox),
                cancel,
            ),
        )
        .await;
        // Main's children carry on (decision 0032): the tree ends once they
        // have, or a child's outcome starts main's next run.
        self.agents.end_main_run(&inbox);
        if let Ok(stop) = &stop {
            // A run closed by a quit has its `closed` written already.
            self.recorder.run_stop(run, stop.kind());
        }
        let mut active = self.active.lock();
        if active.as_ref().is_some_and(|a| Arc::ptr_eq(a, &inbox)) {
            *active = None;
        }
        stop
    }

    /// The root branch's lease, waiting briefly while the run before this one
    /// lets go of it. `None` when cancelled first.
    async fn lease_when_free(
        &self,
        branch: BranchId,
        cancel: &CancellationToken,
    ) -> Result<Option<orrery_session::BranchLease>, orrery_session::SessionError> {
        // A run that has just closed its inbox still holds the lease for the
        // few instructions it takes to return. Two seconds is far longer.
        for _ in 0..200 {
            match self.store.lease(branch).await {
                Ok(lease) => return Ok(Some(lease)),
                Err(orrery_session::SessionError::BranchBusy { .. }) => {
                    tokio::select! {
                        () = cancel.cancelled() => return Ok(None),
                        () = tokio::time::sleep(std::time::Duration::from_millis(10)) => {}
                    }
                }
                Err(e) => return Err(e),
            }
        }
        self.store.lease(branch).await.map(Some)
    }
}

#[cfg(test)]
mod window_tests {
    use super::window_of;
    use orrery_ext_api::def::WindowSheet;
    use orrery_provider::ModelInfo;

    fn sheet(rows: &[(&str, u64)]) -> WindowSheet {
        rows.iter()
            .fold(WindowSheet::default(), |s, &(m, t)| s.with(m, t))
    }

    /// Decision 0070: configuration, then the window the provider runs the
    /// model at, then the live listing, then the declared sheet; `None` leaves
    /// the caller to `max_context`.
    #[test]
    fn config_then_reported_then_live_then_declared() {
        // A model id no other test lists: the live store is process-wide.
        let m = "window-order-test-model-1";
        let declared = sheet(&[(m, 1_000_000)]);
        let none = WindowSheet::default();
        assert_eq!(
            window_of(m, &none, None, &declared),
            Some(1_000_000),
            "declared"
        );

        let mut live = ModelInfo::new(m);
        live.context_window = Some(500_000);
        super::models::remember(&[live]);
        assert_eq!(window_of(m, &none, None, &declared), Some(500_000), "live");
        // A model listed at 128K but run at 16K (Ollama's `contextLength`):
        // requests get the run window, not the listing's maximum.
        assert_eq!(
            window_of(m, &none, Some(16_384), &declared),
            Some(16_384),
            "run window before the listing"
        );

        let config = sheet(&[("window-order-test-*", 200_000)]);
        assert_eq!(
            window_of(m, &config, Some(16_384), &declared),
            Some(200_000),
            "config prefix*"
        );
        let exact = sheet(&[("window-order-test-*", 200_000), (m, 300_000)]);
        assert_eq!(
            window_of(m, &exact, None, &declared),
            Some(300_000),
            "exact before prefix"
        );

        assert_eq!(
            window_of("unnamed-model", &none, None, &none),
            None,
            "max_context's turn"
        );
    }

    /// The footer for Claude Haiku 5.5: its own 1M window with no
    /// configuration, not the provider's 200K, and the configured one when
    /// set.
    #[test]
    fn claude_haiku_5_5_is_1m_unless_configured() {
        let declared = sheet(&[
            ("claude-haiku-5-5", 1_000_000),
            ("claude-haiku-5-5-20*", 1_000_000),
        ]);
        let m = "claude-haiku-5-5";
        assert_eq!(
            window_of(m, &WindowSheet::default(), None, &declared),
            Some(1_000_000)
        );
        let config = sheet(&[(m, 200_000)]);
        assert_eq!(window_of(m, &config, None, &declared), Some(200_000));
    }

    /// Audit item 74: a listed limit wins over the default, a configured value
    /// caps it, and nothing at all is 16,384.
    #[test]
    fn output_limit_is_the_listing_capped_by_config() {
        use super::config::DEFAULT_MAX_OUTPUT_TOKENS;
        let m = "output-limit-test-model-1";
        let mut listed = ModelInfo::new(m);
        listed.max_output = Some(8_192);
        super::models::remember(&[listed]);
        let unset = super::output_of(DEFAULT_MAX_OUTPUT_TOKENS);
        assert_eq!(unset(m), Some(8_192), "the listing, no config");
        assert_eq!(super::output_of(4_000)(m), Some(4_000), "config caps it");
        assert_eq!(
            unset("output-limit-test-unlisted"),
            Some(DEFAULT_MAX_OUTPUT_TOKENS),
            "nothing says"
        );
    }
}
