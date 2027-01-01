//! `Harness::build`: a config in, a running kernel out.
//!
//! Everything the harness assembles is assembled here, in one order, so that
//! "how is this wired" has one answer:
//!
//! ```text
//! rules ─> PolicyEngine ─┬─> TokenLedger ─> LocalBroker ─> PolicyBroker
//!                        │                                     │
//!                        │                              ExtensionTable
//!                        │                                     │
//!                        └─> EngineGate ─────> Registry <── native extensions
//!                                                 │
//!                          SessionStore ─────> Kernel <── Provider
//! ```
//!
//! Two of those arrows are the ones that matter. `EngineGate` is the registry's
//! policy check, so no tool call can reach a host without one; and
//! `PolicyBroker` holds the same engine, so no *effect* can happen without a
//! token minted by it. Plan 04 and plan 06 both shipped allow-all stubs in those
//! two places; neither stub is in the dispatch path any more.

use std::path::PathBuf;
use std::sync::Arc;

use orrery_audit::Audit;
use orrery_broker::{EngineGate, LocalBroker};
use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::def::{ProviderDef, ProviderSettings};
use orrery_kernel::{Kernel, KernelConfig};
use orrery_policy::{PolicyBuilder, PolicyEngine};
use orrery_proto::{
    AgentScope, Aspect, BranchId, Capability, Consent, Grant, Layer, LoadOutcome, SessionId,
    Subject,
};
use orrery_provider::Provider;
use orrery_session::{SessionError, SessionStore};
use orrery_tools::{Registry, ToolBudget};

use crate::broker::{LedgerRevoker, PolicyBroker};

/// Where the model comes from.
///
/// Profile config picks this: [`crate::config::provider_choice`] reads
/// `[provider]` off the layers in force, and `--provider` reaches the same two
/// variants — one enum, so a flag can never reach fewer providers than a file.
///
/// # Why there is no variant per vendor any more
///
/// There were two, one per vendor, and each carried a model, a credential name
/// and a base URL that core had opinions about. A third party adding a provider
/// had to add a variant, which meant editing this file, which they cannot do.
/// [`Named`](ProviderChoice::Named) is the whole replacement: an id the
/// registry resolves and a table nobody in core reads.
#[non_exhaustive]
#[derive(Clone)]
pub enum ProviderChoice {
    /// Replay committed streams, one per pass. No key, no network.
    ///
    /// **Kept on purpose.** The fixture is a testing facility: it opens no
    /// socket, and it is how every test in this tree runs without a key, so the
    /// suite must not depend on the extension host being up to reach it. It is
    /// also the one form that takes a *sequence* — one stream per pass — which
    /// the single-endpoint shape below cannot express.
    Fixture {
        /// The `.jsonl` files, one per pass, the last repeating.
        passes: Vec<PathBuf>,
    },
    /// Whatever extension registered this id, built from this table.
    ///
    /// The id is what `provider.kind` and `--provider <id>:…` name, and the
    /// settings are the `[provider]` table handed over **unread**: core does
    /// not know what `base_url` means, which port a local server listens on, or
    /// what a missing model should become. A provider with no `base_url`
    /// applies its own default, which is the one place that default belongs.
    Named {
        /// The registered provider id.
        id: String,
        /// Its configuration, opaque to everything between here and it.
        settings: ProviderSettings,
    },
    /// Something the caller built.
    Custom(Arc<dyn Provider>),
}

/// Where the turn tree lives.
///
/// The same change one capability over: the variant that named a database
/// engine is gone, and an id the registry resolves is in its place.
#[non_exhaustive]
#[derive(Clone)]
pub enum StoreChoice {
    /// Whatever extension registered this id.
    Named {
        /// The registered store id. [`StoreChoice::default`] is whatever this
        /// build registered, which is a default nobody had to write down.
        id: String,
        /// Its configuration, opaque to everything between here and it.
        settings: ProviderSettings,
    },
    /// Something the caller built.
    Custom(Arc<dyn SessionStore>),
}

impl Default for StoreChoice {
    /// The store this build registered, with nothing configured.
    ///
    /// Asked of the registry rather than written down, because writing it down
    /// is how core came to name a database engine in the first place.
    fn default() -> Self {
        Self::Named {
            id: crate::features::default_store_id(),
            settings: ProviderSettings::new(),
        }
    }
}

impl std::fmt::Debug for ProviderChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProviderChoice::Fixture { passes } => {
                f.debug_struct("Fixture").field("passes", passes).finish()
            }
            ProviderChoice::Named { id, settings } => f
                .debug_struct("Named")
                .field("id", id)
                .field("settings", settings)
                .finish(),
            ProviderChoice::Custom(p) => f.debug_tuple("Custom").field(&p.id()).finish(),
        }
    }
}

impl std::fmt::Debug for StoreChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreChoice::Named { id, .. } => f.debug_tuple("Named").field(id).finish(),
            StoreChoice::Custom(_) => f.write_str("Custom"),
        }
    }
}

/// An extension discovery found on disk, ready to be loaded.
///
/// Discovery is `orrery-config`'s; loading is the host's. This carries what sits
/// between the two, and nothing else — in particular not a parsed manifest,
/// because the manifest must go through the same parser a first-party bundle
/// goes through, in the same place, so that one broken third-party `orrery.toml`
/// is reported the way a broken first-party one would be.
#[derive(Clone, Debug)]
pub struct ExtensionSource {
    /// Where its `orrery.toml` is.
    pub manifest_path: PathBuf,
    /// The directory its files live in. A `[process]` command is relative to it.
    pub root: PathBuf,
    /// Which layer contributed it.
    pub layer: Layer,
}

/// What the configuration says now about extensions, for a reload: where they
/// are, and each one's `[extensions.<id>]` settings, grants and `resident`. The
/// same readers as a start, so an extension attached later is loaded alike.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    /// Where each is.
    pub sources: Vec<ExtensionSource>,
    /// `[extensions.<id>]`, by id.
    pub params: std::collections::BTreeMap<String, serde_json::Value>,
    /// `granted` and `resident`, by id.
    pub placements: orrery_config::Placements,
}

impl Installed {
    /// What `resolved` declares.
    #[must_use]
    pub fn of(resolved: &orrery_config::ResolvedConfig) -> Self {
        Self {
            sources: extension_sources(resolved),
            params: crate::config::with_agent_files(
                crate::config::extension_params(&resolved.values),
                &resolved.manifest,
                &resolved.root,
            ),
            placements: resolved.placements.clone(),
        }
    }
}

/// What the top says of each tool group: an extension's listing description
/// (decision 0118 §2).
fn tool_group_descriptions(
    sources: &[ExtensionSource],
) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    out.insert(
        orrery_tools::core_tools::UI_EXT.to_owned(),
        "Put something on the person's screen.".to_owned(),
    );
    for source in sources {
        let Ok(manifest) =
            orrery_ext_api::manifest::ExtensionManifest::from_path(&source.manifest_path)
        else {
            continue;
        };
        if let Some(description) = manifest.listing.description {
            out.insert(manifest.name.to_string(), description);
        }
    }
    out
}

/// The parts `config.toml` names (decision 0080): what the run path hands the
/// build, read once from the layers.
#[derive(Clone, Debug, Default)]
pub struct NamedParts {
    /// `context = "<name>"`.
    pub context: Option<String>,
    /// `memory = "<name>"`.
    pub memory: Option<String>,
    /// `compactor = "<name>"`.
    pub compactor: Option<String>,
    /// `[tools] selector = "<name>"`.
    pub tool_selector: Option<String>,
    /// `[mcp] connector = "<name>"`.
    pub mcp_connector: Option<String>,
    /// The `summariser` role.
    pub summariser: Option<crate::context_parts::Summariser>,
    /// `[roles]`, as the model each is bound to.
    pub role_models: std::collections::BTreeMap<String, String>,
    /// `[extensions.<id>] maxUsd`.
    pub max_usd: std::collections::BTreeMap<String, u64>,
    /// `[limits]`.
    pub limits: orrery_config::Limits,
}

impl NamedParts {
    /// Read from the layers in force.
    #[must_use]
    pub fn of(resolved: &orrery_config::ResolvedConfig) -> Self {
        let config = ResolvedConfig::from_layers(
            resolved,
            ProviderChoice::Fixture { passes: Vec::new() },
            StoreChoice::default(),
        );
        Self {
            context: config.context,
            memory: config.memory,
            compactor: config.compactor,
            tool_selector: config.tool_selector,
            mcp_connector: config.mcp_connector,
            summariser: config.summariser,
            role_models: config.role_models,
            max_usd: config.max_usd,
            limits: config.limits,
        }
    }

    /// Put them on a config.
    pub fn apply(&self, config: &mut ResolvedConfig) {
        config.context.clone_from(&self.context);
        config.memory.clone_from(&self.memory);
        config.compactor.clone_from(&self.compactor);
        config.tool_selector.clone_from(&self.tool_selector);
        config.mcp_connector.clone_from(&self.mcp_connector);
        config.summariser.clone_from(&self.summariser);
        config.role_models.clone_from(&self.role_models);
        config.max_usd.clone_from(&self.max_usd);
        config.limits = self.limits.clone();
    }
}

/// Each extension's `[requires] model` list (decision 0075): the models it
/// may name. A manifest that does not read, or asks for every model, names
/// none here.
fn named_models(sources: &[ExtensionSource]) -> std::collections::BTreeMap<String, Vec<String>> {
    sources
        .iter()
        .filter_map(|s| {
            let text = std::fs::read_to_string(&s.manifest_path).ok()?;
            let manifest =
                ExtensionManifest::from_toml_str(&text, s.manifest_path.display().to_string())
                    .ok()?;
            match manifest.requires.get(&orrery_proto::Aspect::Model)? {
                orrery_ext_api::manifest::Requirement::Scoped(models) if !models.is_empty() => {
                    Some((manifest.name.to_string(), models.clone()))
                }
                _ => None,
            }
        })
        .collect()
}

/// Each manifest's `[[provides.placements]]`, by extension id (decision
/// 0088 §5). A manifest that does not read has none here; its load says why.
fn default_placements(
    sources: &[ExtensionSource],
) -> Vec<(String, orrery_ext_api::manifest::PlacementDecl)> {
    sources
        .iter()
        .filter_map(|s| {
            let text = std::fs::read_to_string(&s.manifest_path).ok()?;
            ExtensionManifest::from_toml_str(&text, s.manifest_path.display().to_string()).ok()
        })
        .flat_map(|m| {
            let ext = m.name.to_string();
            m.provides
                .placements
                .into_iter()
                .map(move |d| (ext.clone(), d))
        })
        .collect()
}

/// Every extension discovery found, in the shape a host wants.
///
/// Public because the composition root needs it too: `orrery-cli` builds its
/// `ResolvedConfig` field by field rather than through
/// [`ResolvedConfig::from_layers`], and an installed extension that the binary
/// lists but cannot dispatch is exactly the failure this round exists to end.
#[must_use]
pub fn extension_sources(resolved: &orrery_config::ResolvedConfig) -> Vec<ExtensionSource> {
    resolved
        .manifest
        .extensions
        .iter()
        // A name declared in config (`[extensions.<id>]`) points at the config
        // file that declared it, not at an install: it names a compiled-in or
        // installed extension, which is found by its own entry.
        .filter(|found| {
            // A directory whose manifest is gone is being removed (`orrery
            // remove` takes the manifest first), not an extension.
            if found.source.is_dir() {
                return found.source.join("orrery.toml").is_file();
            }
            found.source.file_name().is_some_and(|n| n == "orrery.toml")
                || found
                    .source
                    .parent()
                    .and_then(std::path::Path::file_name)
                    .is_some_and(|d| d == "extensions")
        })
        .map(|found| {
            let (root, manifest_path) = if found.source.is_dir() {
                (found.source.clone(), found.source.join("orrery.toml"))
            } else {
                (
                    found
                        .source
                        .parent()
                        .map_or_else(|| found.source.clone(), std::path::Path::to_path_buf),
                    found.source.clone(),
                )
            };
            ExtensionSource {
                manifest_path,
                root,
                layer: found.layer,
            }
        })
        .collect()
}

/// Everything a harness needs to exist.
///
/// This is the **kernel-shaped subset** of `orrery_config::ResolvedConfig`:
/// that crate owns parsing, layering, trust and defaults, and this owns what
/// the running system needs once that is done.
/// [`from_layers`](Self::from_layers) is the one bridge between the two, and
/// [`crate::config::kernel_config`] is where each key is read.
#[derive(Clone, Debug)]
pub struct ResolvedConfig {
    /// The workspace root. Every relative path a tool names resolves here.
    pub workspace: PathBuf,
    /// Where the session database and the audit stream live.
    pub state_dir: PathBuf,
    /// Which profile this was built from.
    pub profile: String,
    /// Where the model comes from.
    pub provider: ProviderChoice,
    /// Where the turn tree lives.
    pub store: StoreChoice,
    /// The extensions discovery found, beyond the compiled-in set.
    ///
    /// Empty is the honest default for a caller that built this by hand; a
    /// caller that resolved config gets whatever the layers in force declare.
    pub extensions: Vec<ExtensionSource>,
    /// The MCP servers configuration declares.
    ///
    /// Here rather than only in `orrery mcp list` because phase 7's criterion
    /// is about a **turn**: `orrery-cli` depended on `orrery-mcp` and this
    /// crate depended on neither it nor `orrery-skills`, so the inspection
    /// command performed a real handshake and the run path had never heard of
    /// the server. See [`crate::mcp`].
    pub mcp_servers: Vec<orrery_mcp::ServerSpec>,
    /// The skills discovery found, already scoped to the agent that will run.
    ///
    /// Rendered into the system prompt at assemble time: `KernelConfig::skills`
    /// has existed since plan 05 and nothing filled it. See [`crate::skills`].
    pub skills: Vec<orrery_skills::SkillRef>,
    /// `skills.indexShare`: the index's part of the window.
    pub skills_index_share: f64,
    /// What the layers say about the top (decisions 0116, 0118).
    pub top: crate::top::TopSettings,
    /// `tools.deferAt`.
    pub tools_defer_at: f64,
    /// `[extensions.<id>] deferred = true`.
    pub deferred_groups: Vec<String>,
    /// `[extensions.<id>] deferred = false`, and an MCP server's.
    pub declared_groups: Vec<String>,
    /// The permission rules, already resolved and compiled.
    ///
    /// `None` takes the workspace default ([`DEFAULT_RULES`]): read, write and
    /// spawn inside the workspace, and nothing outside it. That is the right
    /// answer for a caller that built this by hand — a test, an embedder — and
    /// the wrong one for a composition root that read the layers, which is why
    /// this is the *resolved* rule set rather than a TOML fragment. Rules carry
    /// their layer, file and line; a fragment could only be re-parsed as one
    /// layer, and the engine would then disagree with `permissions explain`
    /// about precedence.
    pub policy: Option<Arc<orrery_policy::ResolvedRules>>,
    /// Where the patches the kernel-side differ produces go.
    ///
    /// `None` still runs the differ; its output simply goes nowhere. A
    /// composition root with a client attached passes something that turns each
    /// patch into a frame — which is how a surface the *kernel* produced
    /// reaches a renderer instead of being described and thrown away.
    pub surfaces: Option<Arc<dyn crate::surfaces::SurfacePatches>>,
    /// The routing rules, as the `[[route]]` list of a configuration layer.
    /// `None` is an empty set, which is a router that decides on its own
    /// ladder rather than one that refuses.
    pub routing_toml: Option<String>,
    /// What the loop runs under.
    pub kernel: KernelConfig,
    /// Core's ceiling on the agent tree (`[tree]`, decision 0011).
    pub tree: orrery_agents::AgentLimits,
    /// How long agents wait and close (`[agents]`, decision 0014).
    pub timing: orrery_agents::Timing,
    /// Each extension's `[extensions.<id>]` parameters (decision 0010).
    pub extension_params: std::collections::BTreeMap<String, serde_json::Value>,
    /// Which session to open: new, the latest (`--continue`), or a named one.
    pub session: crate::resume::SessionChoice,
    /// What kind of process holds the session: `interactive`, `serve`, `run`.
    pub holder: String,
    /// Where the holder can be reached (`pipe:<name>`, `http://…`): written
    /// to the session's writer lease so a second process that is refused the
    /// session can say where to attach instead (platform plan 01 gap 7).
    /// `None` for a process nobody attaches to (`run`).
    pub endpoint: Option<String>,
    /// Variables the commands of this session get on top of the environment: as whom they call the node that holds it.
    /// Empty where no node does.
    pub child_env: orrery_broker::ChildEnv,
    /// The loop driver, by name (`driver = "<name>"`, decision 0009 q3).
    /// `None` is the default loop, which adds nothing.
    pub driver: Option<String>,
    /// The router, by name (`router = "<name>"`, decision 0008 section 3).
    /// `None` is the default, which follows availability and locks.
    pub router: Option<String>,
    /// The context builder, by name (`context = "<name>"`, decision 0080).
    /// `None` is the kernel's own assembly.
    pub context: Option<String>,
    /// The memory, by name (`memory = "<name>"`). `None`: no memory tools.
    pub memory: Option<String>,
    /// The compactor, by name (`compactor = "<name>"`). `None`: the
    /// `summariser` role.
    pub compactor: Option<String>,
    /// The tool selector, by name (`[tools] selector`, decision 0082).
    /// `None` declares every visible tool.
    pub tool_selector: Option<String>,
    /// The MCP connector, by name (`[mcp] connector`, decision 0084). `None`
    /// is core's, in process.
    pub mcp_connector: Option<String>,
    /// What the `summariser` role is bound to, when `[roles]` binds it.
    pub summariser: Option<crate::context_parts::Summariser>,
    /// Each bound role's model, by role word.
    pub role_models: std::collections::BTreeMap<String, String>,
    /// `extensions.<id>.maxUsd`, in micro-USD, for each extension that set it.
    pub max_usd: std::collections::BTreeMap<String, u64>,
    /// `[limits]` (decision 0077).
    pub limits: orrery_config::Limits,
    /// `[ui.placements]`, `[ui.<element>] show`, `[views]` (decisions 0087,
    /// 0088).
    pub placements: orrery_config::Placements,
    /// Where to record what happened.
    pub audit: Audit,
    /// What an `ask` rule does: ask the person (`once`, the default), allow
    /// (`always`) or refuse (`never`). `--consent` and the profile's
    /// `consent` set it (plan 37).
    pub consent: orrery_policy::ConsentMode,
}

impl ResolvedConfig {
    /// Build one from the layers `orrery-config` resolved.
    ///
    /// Everything a file did not mention keeps the value `base` gave it, so a
    /// workspace with no `.orrery` at all behaves exactly as it did before this
    /// existed. The provider and the store are the caller's: resolving config
    /// cannot decide what to talk to, because the same layers describe a fixture
    /// replay and a real model.
    #[must_use]
    pub fn from_layers(
        resolved: &orrery_config::ResolvedConfig,
        provider: ProviderChoice,
        store: StoreChoice,
    ) -> Self {
        let workspace = resolved.root.clone();
        let profile = resolved.profile.name.clone();
        // A `[provider]` table in force wins over the caller's default. Without
        // this the enum has a real-model variant nothing can select, which is
        // the same dead end one level up.
        let provider =
            crate::config::provider_choice(&resolved.values, &profile).unwrap_or(provider);
        let kernel = crate::config::kernel_config(
            &resolved.values,
            &profile,
            orrery_kernel::KernelConfig::default(),
        );
        orrery_broker::hide_from_children(referenced_vars(&resolved.values.effective()));
        Self {
            state_dir: workspace.join(".orrery"),
            workspace,
            profile: if profile.is_empty() {
                "default".to_owned()
            } else {
                profile
            },
            provider,
            store,
            skills_index_share: crate::config::skills_index_share(
                &resolved.values,
                &resolved.profile.name,
            ),
            top: crate::config::top_settings(resolved, &resolved.root),
            tools_defer_at: crate::config::tools_defer_at(&resolved.values, &resolved.profile.name),
            deferred_groups: crate::config::deferred_extensions(&resolved.values).0,
            declared_groups: crate::config::deferred_extensions(&resolved.values).1,
            extensions: extension_sources(resolved),
            mcp_servers: Vec::new(),
            skills: Vec::new(),
            policy: None,
            routing_toml: None,
            surfaces: None,
            kernel,
            tree: crate::config::tree_limits(&resolved.values, &resolved.profile.name),
            timing: crate::config::agent_timing(&resolved.values, &resolved.profile.name),
            extension_params: crate::config::with_agent_files(
                crate::config::extension_params(&resolved.values),
                &resolved.manifest,
                &resolved.root,
            ),
            session: crate::resume::SessionChoice::New,
            holder: "run".to_owned(),
            endpoint: None,
            child_env: orrery_broker::ChildEnv::default(),
            driver: resolved.values.str("driver").map(str::to_owned),
            router: resolved.values.str("router").map(str::to_owned),
            context: resolved.values.str("context").map(str::to_owned),
            memory: resolved.values.str("memory").map(str::to_owned),
            compactor: resolved.values.str("compactor").map(str::to_owned),
            tool_selector: resolved.values.str("tools.selector").map(str::to_owned),
            mcp_connector: resolved.values.str("mcp.connector").map(str::to_owned),
            summariser: resolved.profile.roles.get("summariser").map(|agent| {
                let def = resolved.profile.agents.get(agent);
                crate::context_parts::Summariser {
                    agent: agent.clone(),
                    prompt: def.and_then(|d| d.prompt.clone()),
                    model: def.and_then(|d| d.model.clone()),
                    effort: def
                        .and_then(|d| d.params.get("effort"))
                        .and_then(|v| v.as_str())
                        .map(str::to_owned),
                }
            }),
            role_models: resolved
                .profile
                .roles
                .iter()
                .filter_map(|(role, agent)| {
                    let model = resolved.profile.agents.get(agent)?.model.clone()?;
                    Some((role.clone(), model))
                })
                .collect(),
            max_usd: crate::config::extension_params(&resolved.values)
                .keys()
                .filter_map(|id| Some((id.clone(), resolved.extension_max_micro_usd(id).ok()??)))
                .collect(),
            limits: resolved.limits.clone(),
            placements: resolved.placements.clone(),
            audit: orrery_audit::null(),
            consent: resolved.profile.consent,
        }
    }

    /// Where relative paths and `bash` start: where the session started.
    #[must_use]
    pub fn working_folder(&self) -> PathBuf {
        self.top
            .cwd
            .clone()
            .unwrap_or_else(|| self.workspace.clone())
    }

    /// A config rooted at a workspace, with a fixture provider and the default
    /// store.
    #[must_use]
    pub fn fixture(workspace: impl Into<PathBuf>, passes: Vec<PathBuf>) -> Self {
        let workspace = workspace.into();
        Self {
            state_dir: workspace.join(".orrery"),
            workspace,
            profile: "default".to_owned(),
            provider: ProviderChoice::Fixture { passes },
            store: StoreChoice::default(),
            extensions: Vec::new(),
            mcp_servers: Vec::new(),
            skills: Vec::new(),
            skills_index_share: 0.01,
            top: crate::top::TopSettings::default(),
            tools_defer_at: 0.10,
            deferred_groups: Vec::new(),
            declared_groups: Vec::new(),
            policy: None,
            routing_toml: None,
            surfaces: None,
            kernel: KernelConfig::default(),
            tree: orrery_agents::AgentLimits::default(),
            timing: orrery_agents::Timing::default(),
            extension_params: std::collections::BTreeMap::new(),
            session: crate::resume::SessionChoice::New,
            holder: "run".to_owned(),
            endpoint: None,
            child_env: orrery_broker::ChildEnv::default(),
            driver: None,
            router: None,
            context: None,
            memory: None,
            compactor: None,
            tool_selector: None,
            mcp_connector: None,
            summariser: None,
            role_models: std::collections::BTreeMap::new(),
            max_usd: std::collections::BTreeMap::new(),
            placements: orrery_config::Placements::default(),
            limits: orrery_config::Limits::default(),
            audit: orrery_audit::null(),
            consent: orrery_policy::ConsentMode::default(),
        }
    }
}

/// The permissions a workspace has by default.
///
/// Read, write and spawn **inside the workspace**, and every tool that is
/// registered. Deliberately not "everything": a path outside the root does not
/// match `./**`, so the first thing a misbehaving tool tries is the first thing
/// that is refused.
///
/// Re-exported from `orrery-config`, which is where configuration resolution
/// falls back to it. One constant, so the rules a run dispatches through and
/// the rules `permissions explain` prints cannot drift apart.
pub use orrery_config::DEFAULT_PERMISSIONS as DEFAULT_RULES;

/// A harness that could not be built.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    /// The tokio runtime would not start.
    #[error("could not start the runtime: {0}")]
    Runtime(#[source] std::io::Error),
    /// The session store would not open. §4.7: this one cannot degrade.
    #[error(transparent)]
    Store(#[from] SessionError),
    /// No session backend is compiled in.
    #[error("this build registered no session store: check the cargo features")]
    NoStore,
    /// A `[[route]]` list that will not parse. A person wrote it, so it names
    /// the file and the rule.
    #[error(transparent)]
    Routing(#[from] orrery_router::RuleError),
    /// No extension in this build contributes that provider id.
    ///
    /// The message lists what **is** registered rather than what could be: a
    /// hand-kept list of what exists elsewhere is how the `--provider` help came
    /// to lie about `gemini`, and from here a vendor left out by a cargo feature
    /// and a word nobody ever implemented are the same thing.
    #[error("this build has no `{which}` provider. What it has: {known}")]
    NoProvider {
        /// Which one was asked for.
        which: String,
        /// The ids that are registered, comma-separated.
        known: String,
    },
    /// A provider would not load.
    #[error("the provider would not load: {message}")]
    Provider {
        /// What went wrong.
        message: String,
    },
    /// The permission rules would not compile.
    #[error(transparent)]
    Policy(#[from] orrery_policy::PolicyError),
    /// A first-party extension did not load.
    ///
    /// Not every load failure: a *degraded* extension is a reportable state and
    /// the harness still starts. This is for an extension that contributed
    /// nothing at all, which in a first-party bundle means the build is wrong.
    #[error("`{ext}` did not load: {message}")]
    Extension {
        /// Which extension.
        ext: String,
        /// What went wrong.
        message: String,
    },
}

/// What `build` assembled, before it is wrapped in a runtime.
pub(crate) struct Assembled {
    pub kernel: Arc<Kernel>,
    /// The provider the kernel was handed: asked for the window a model runs
    /// in when it knows one at runtime.
    pub provider: Arc<dyn orrery_provider::Provider>,
    /// What the tool registry is built from, for a rebuild (decision 0060 §5).
    pub tools: Tools,
    pub router: orrery_router::Router,
    pub surfaces: crate::surfaces::KernelSurfaces,
    pub store: Arc<dyn SessionStore>,
    pub engine: Arc<PolicyEngine>,
    pub ledger: orrery_ext_api::Ledger,
    /// The session and root branch in use, shared with core's agent facade,
    /// which opens a run on it for an attached agent a person started.
    pub conversation: Arc<parking_lot::RwLock<(SessionId, BranchId)>>,
    pub scope: AgentScope,
    pub agents: Arc<orrery_agents::Agents>,
    /// The session's tasks (decision 0027).
    pub tasks: Arc<orrery_agents::Tasks>,
    pub offers: Arc<orrery_ext_api::offer::ExtRegistry>,
    pub recorder: crate::resume::Recorder,
    pub plan: Option<crate::resume::ResumePlan>,
    pub workflows: Option<Arc<dyn orrery_ext_api::workflow::WorkflowEngine>>,
    /// The skills in force, and which each agent has loaded (decision 0117).
    pub skills: Arc<crate::skills::SkillBook>,
    /// The graders installed extensions serve in their own processes (plan 39 P8).
    pub graders: Vec<orrery_ext_api::def::GraderDef>,
    /// What the facades reach late: the client's run, screen and timers.
    pub ports: Arc<crate::facades::Ports>,
    /// The process hosts, for starting declared subscribers (decision 0074 §4).
    pub hosts: RpcHosts,
    /// The timers process extensions set.
    pub timers: Timers,
}

/// The process extensions' hosts, kept typed so the harness can reach them
/// after load: limits, `at`, declared subscribers.
#[cfg(feature = "rpc-extensions")]
pub(crate) type RpcHosts = Arc<parking_lot::Mutex<Vec<Arc<orrery_host_rpc::RpcHost>>>>;
/// No process runtime in this build: no hosts to reach.
#[cfg(not(feature = "rpc-extensions"))]
pub(crate) type RpcHosts = Arc<parking_lot::Mutex<Vec<()>>>;

/// The timers every process host shares.
#[cfg(feature = "rpc-extensions")]
pub(crate) type Timers = Arc<orrery_host_rpc::supervisor::HostTimers>;
/// No process runtime in this build: no timers.
#[cfg(not(feature = "rpc-extensions"))]
pub(crate) type Timers = ();

/// `HostTimers` as the facades' [`TimerHost`](crate::facades::TimerHost):
/// the facades keep the run's hold themselves, so the host's holds nothing.
#[cfg(feature = "rpc-extensions")]
struct RpcTimers(Timers);

#[cfg(feature = "rpc-extensions")]
#[async_trait::async_trait]
impl crate::facades::TimerHost for RpcTimers {
    async fn set(&self, ext: &str, after_ms: u64, tag: String) -> Result<u64, String> {
        orrery_ext_api::facades::TimerFacade::set(
            &*self.0,
            ext,
            orrery_ext_api::wire::TimerSetParams::new(after_ms, tag),
        )
        .await
    }

    async fn cancel(&self, ext: &str, timer: u64) -> Result<bool, String> {
        orrery_ext_api::facades::TimerFacade::cancel(&*self.0, ext, timer).await
    }
}

/// The process hosts as the facades' door for `ui/event` (decision 0092 §3):
/// the first host that loaded the extension tells it.
#[cfg(feature = "rpc-extensions")]
struct RpcEvents(RpcHosts);

#[cfg(feature = "rpc-extensions")]
impl crate::facades::ExtEvents for RpcEvents {
    fn notify(&self, ext: &str, method: &str, params: serde_json::Value) -> bool {
        let Ok(id) = orrery_proto::ExtId::new(ext) else {
            return false;
        };
        self.0
            .lock()
            .iter()
            .any(|host| host.notify_ext(&id, method, params.clone()))
    }
}

/// `[limits]` as the process hosts take them.
#[cfg(feature = "rpc-extensions")]
fn ext_limits(limits: &orrery_config::Limits) -> orrery_host_rpc::runtime::ExtLimits {
    orrery_host_rpc::runtime::ExtLimits {
        interceptor_ms: limits.interceptor_ms.clone(),
        phase_ms: limits.phase_ms.clone(),
        interceptors_per_phase: usize::try_from(limits.interceptors_per_phase)
            .unwrap_or(usize::MAX),
        in_flight: usize::try_from(limits.in_flight).unwrap_or(usize::MAX),
        hold_ms: limits.hold_ms,
    }
}

/// A part the config names by `key = "<name>"`, or a refusal naming the ones
/// that exist (as `driver` and `router`).
fn chosen<T: ?Sized>(
    found: Result<Arc<T>, Vec<String>>,
    key: &str,
    name: &str,
) -> Result<Arc<T>, BuildError> {
    found.map_err(|known| BuildError::Extension {
        ext: name.to_owned(),
        message: if known.is_empty() {
            format!("`{key} = \"{name}\"`: no extension registered one; install one that does, or remove the key")
        } else {
            format!("`{key} = \"{name}\"`: no such name; these exist: {}", known.join(", "))
        },
    })
}

/// The policy engine a config's rules mint against: the composition root's
/// own compiled set when it handed one over, else the workspace default.
fn engine_for(config: &ResolvedConfig) -> Result<Arc<PolicyEngine>, BuildError> {
    let rules: Arc<orrery_policy::ResolvedRules> = match &config.policy {
        Some(rules) => Arc::clone(rules),
        None => Arc::new(
            PolicyBuilder::new(&config.workspace)
                .layer_toml(
                    DEFAULT_RULES,
                    orrery_config::DEFAULT_PERMISSIONS_SOURCE,
                    Layer::Project,
                    true,
                )?
                .build()?,
        ),
    };
    Ok(Arc::new(
        PolicyEngine::new(rules)
            .with_audit(config.audit.clone())
            .with_consent(config.consent),
    ))
}

/// The providers the installed and shipped extensions serve, read without a
/// session (plan 39 P7, P9): what `orrery models`, `orrery providers` and
/// `--provider` list before one is open. The same host, gate and broker a
/// session loads them through, minus the session. Lazy (decision 0066 §8): an
/// extension answers from the offers cache, and is started once only when the
/// cache misses. Only a manifest that provides a provider is read.
pub(crate) async fn load_providers(
    config: &ResolvedConfig,
) -> Result<Vec<ProviderDef>, BuildError> {
    let engine = engine_for(config)?;
    let scope = AgentScope {
        agent: "main".to_owned(),
        branch: orrery_proto::BranchId::new(),
        tools: vec!["*".to_owned()],
        grant: Grant {
            capabilities: Vec::new(),
            consent: Consent::Always,
        },
    };
    let mut local = LocalBroker::new(engine.ledger().clone()).with_audit(config.audit.clone());
    if let Some(transport) = crate::net::HttpTransport::installed() {
        local = local.with_transport(transport);
    }
    let facade = PolicyBroker::new(
        engine.clone(),
        Arc::new(local),
        config.working_folder(),
        Subject::Agent,
        scope.clone(),
        config.kernel.tool_budget,
    );
    facade.set_secrets(crate::features::grant_store_for(&config.state_dir, "", &[]));
    let table = orrery_host::table::ExtensionTable::with_broker_source(facade.clone());
    let offers = orrery_ext_api::offer::ExtRegistry::new();
    for (ext, params) in &config.extension_params {
        offers.set_config(ext, params.clone());
    }
    let managed = crate::plan::managed_registry();
    let mut out = Vec::new();
    for source in &config.extensions {
        let Some(manifest) = std::fs::read_to_string(&source.manifest_path)
            .ok()
            .and_then(|text| {
                ExtensionManifest::from_toml_str(&text, source.manifest_path.display().to_string())
                    .ok()
            })
            .filter(|m| !m.provides.providers.is_empty())
        else {
            continue;
        };
        if crate::plan::skip_for(&manifest, &source.root, managed.as_ref()).is_some() {
            continue;
        }
        let ext = manifest.name.clone();
        // Listed, never used from here: a session starts its own.
        let Some(host) = crate::features::host_with(
            &manifest.runtime,
            &ext,
            &source.root,
            facade.clone() as Arc<dyn orrery_ext_api::BrokerFacade>,
            Some(offers.clone()),
            true,
        ) else {
            continue;
        };
        let granted = extension_grant(
            &engine,
            &manifest,
            &scope,
            source.layer,
            config.placements.granted.get(ext.as_str()),
        );
        if let LoadOutcome::Ok { .. } | LoadOutcome::Degraded { .. } = table
            .load(host.clone(), Arc::new(manifest), source.layer, granted)
            .await
        {
            out.extend(host.providers(&ext));
        }
    }
    Ok(out)
}

/// Everything, in the order the diagram shows.
pub(crate) async fn assemble(config: &ResolvedConfig) -> Result<Assembled, BuildError> {
    // 1 · The rules, and the engine that mints against them. A composition root
    //     that resolved the configuration layers hands its own compiled set
    //     over — the same one `permissions explain` prints — and a caller that
    //     built this by hand gets the workspace default.
    let engine = engine_for(config)?;

    // 2 · The store, and a session on it. History is the one thing that cannot
    //     be reconstructed, so this is the one failure that is fatal.
    let store: Arc<dyn SessionStore> = match &config.store {
        StoreChoice::Custom(store) => store.clone(),
        StoreChoice::Named { id, settings } => {
            crate::features::named_store(id, settings, &config.state_dir)?
        }
    };
    let workspace_text = config.workspace.display().to_string();
    let (session, resumed) =
        crate::resume::choose(&store, &config.session, &workspace_text, &config.profile).await?;
    let branch = store.open(session).await?.root;
    let conversation = Arc::new(parking_lot::RwLock::new((session, branch)));
    // One writer per session (plan 25 step 4): refused, naming the holder,
    // while another live orrery has it open.
    store
        .claim(
            session,
            orrery_session::Holder {
                pid: std::process::id(),
                kind: config.holder.clone(),
                endpoint: config.endpoint.clone(),
            },
        )
        .await?;
    let recorder =
        crate::resume::Recorder::spawn(store.clone(), session, &tokio::runtime::Handle::current());
    recorder.record(orrery_session::EntryKind::SessionStart {
        workspace: workspace_text.clone(),
        profile: config.profile.clone(),
        resumed,
    });

    // 3 · What the **agent** is allowed to be. This is the main agent's own
    //     ceiling, and it is deliberately not narrowed: the rules decide what
    //     the agent may do, and this grant exists so a *sub*-agent can be given
    //     less.
    //
    //     It is **not** what an extension is loaded under. It used to be, and
    //     that is precisely how section 8 phase 3 came to be unreachable: every
    //     extension was handed `Capability::all` for all four aspects, so
    //     "denied `spawn`" was a state the loader could not be in. What an
    //     extension gets is `gate::grant_for`, below, asked of the same engine.
    let grant = Grant {
        capabilities: vec![
            Capability::all(Aspect::Tool),
            Capability::all(Aspect::Read),
            Capability::all(Aspect::Write),
            Capability::all(Aspect::Spawn),
            // A tool requiring `net` is offered; the rules still decide each host.
            Capability::all(Aspect::Net),
        ],
        consent: Consent::Always,
    };
    let scope = AgentScope {
        agent: "main".to_owned(),
        branch,
        tools: vec!["*".to_owned()],
        grant,
    };

    // 4 · The broker an extension actually reaches, behind the same engine.
    //     The host dials and signs (decision 0066 open question 1, (b)): the
    //     transport is installed here, and a credential a request names is
    //     resolved from the stored grants and the declared variables.
    let mut local = LocalBroker::new(engine.ledger().clone())
        .with_audit(config.audit.clone())
        .with_child_env(config.child_env.clone());
    if let Some(transport) = crate::net::HttpTransport::installed() {
        local = local.with_transport(transport);
    }
    let broker = Arc::new(local);
    let broker_for_mcp = broker.clone();
    let facade = PolicyBroker::new(
        engine.clone(),
        broker,
        config.working_folder(),
        Subject::Agent,
        scope.clone(),
        config.kernel.tool_budget,
    );
    facade.set_secrets(crate::features::grant_store_for(&config.state_dir, "", &[]));

    // 5 · The extension table, the native bundle, and whatever discovery found.
    let table = orrery_host::table::ExtensionTable::with_broker_source(facade.clone());
    // Every `ctx.ui.*` an extension makes now reaches a differ keyed on the
    // call that made it. Before this the table held one session-wide sink that
    // threw everything away, so the surfaces a client saw were the ones the
    // client had minted itself.
    let surfaces = crate::surfaces::KernelSurfaces::new(
        config
            .surfaces
            .clone()
            .unwrap_or_else(|| Arc::new(crate::surfaces::NoPatches)),
    );
    table.set_surface_source(Arc::new(surfaces.clone()));
    // Where extensions register state, actions and commands at runtime
    // (decision 0010), each with the parameters its table declared.
    let offers = orrery_ext_api::offer::ExtRegistry::new();
    for (ext, params) in &config.extension_params {
        offers.set_config(ext, params.clone());
    }
    // 5a · The internal agent tools (decision 0008 §4) sit in front of every
    //      other host, registered first and at the closest layer, so no
    //      extension can shadow them; they are offered only where they apply.
    let agent_tools = orrery_agents::AgentTools::new();
    // The session's tasks (decision 0027): core's registry, its tools in
    // front of the rest like the agent tools, its processes started through
    // the same broker every spawn goes through, its log in the session log.
    let tasks = orrery_agents::Tasks::new();
    tasks.set_launcher(crate::tasks::PolicyLauncher::new(facade.clone()));
    // Whole: the agent is told these paths, and may work in another folder than this process does.
    let kept = std::path::absolute(&config.state_dir).unwrap_or_else(|_| config.state_dir.clone());
    tasks.set_log_dir(kept.join("tasks").join(session.to_string()));
    tasks.set_sink(recorder.task_sink());
    let gate = Arc::new(EngineGate::new(engine.clone()));
    // Enforcement stays core's; an extension's policy can only narrow what
    // the engine allowed (decision 0009 open question 1).
    let narrowing: Arc<dyn orrery_tools::PolicyCheck> = Arc::new(NarrowingGate {
        engine: gate.clone(),
        origins: facade.origins().clone(),
        offers: offers.clone(),
    });
    // The agent tools' names, refused where an extension registers a tool, so
    // a clash fails its load naming the tool rather than vanishing.
    offers.reserve_names(
        orrery_agents::AgentTools::specs()
            .into_iter()
            .map(|s| s.name),
    );
    agent_tools.set_offers(offers.clone());
    let mut tools = Tools {
        table: table.clone(),
        offers: offers.clone(),
        agent_tools: agent_tools.clone(),
        tasks: tasks.clone(),
        narrowing,
        gate,
        audit: config.audit.clone(),
        engine: engine.clone(),
        facade: facade.clone(),
        scope: scope.clone(),
        managed: crate::plan::managed_registry(),
        installed: Vec::new(),
        providers: Vec::new(),
        chosen: served_kind(&config.provider),
        runtimes: Arc::default(),
        mcp: None,
        stopped: false,
        inputs: (
            config
                .extensions
                .iter()
                .map(|s| s.manifest_path.clone())
                .collect(),
            config.mcp_servers.clone(),
        ),
        hides: Arc::new(orrery_tools::Hides::new()),
        core: Arc::new(orrery_tools::CoreTools::new()),
        offer_gate: None,
        screen: crate::facades::Screen::default(),
        resident: config.placements.resident.clone(),
        granted: config.placements.granted.clone(),
        params: config.extension_params.clone(),
        connector: None,
        mcp_net: None,
        state_dir: config.state_dir.clone(),
        conversation: Arc::clone(&conversation),
        limits: config.limits.clone(),
        hosts: RpcHosts::default(),
        #[cfg(feature = "rpc-extensions")]
        timers: orrery_host_rpc::supervisor::HostTimers::new(),
        #[cfg(not(feature = "rpc-extensions"))]
        timers: (),
    };
    // Timers before any extension loads: a `timer/set` in `ext/load` is
    // answered, not refused. The facades take this over once installed.
    #[cfg(feature = "rpc-extensions")]
    {
        tools.timers.set_hold_ms(config.limits.hold_ms);
        offers.set_timers(tools.timers.clone());
    }
    // Servers reached by `url` go through the broker under their declared
    // grant (decision 0084 §3); their OAuth tokens are the host's.
    tools.mcp_net = Some(crate::mcp::net_access(
        engine.clone(),
        broker_for_mcp.clone(),
        scope.clone(),
        config.kernel.tool_budget,
    ));
    // The compiled-in bundles: a test seam only, the shipped binary links none
    // (decision 0066 §1). The workflow engine, by id: an extension's, reached
    // as a third party's would be (decision 0009).
    #[cfg(not(feature = "in-process-extensions"))]
    let workflows: Option<Arc<dyn orrery_ext_api::workflow::WorkflowEngine>> = None;
    #[cfg(feature = "in-process-extensions")]
    let workflows = {
        let mut native = orrery_host::NativeRegistry::new();
        crate::features::register_native(&mut native);
        let workflows = native.workflow_engine(crate::features::WORKFLOWS);
        let host = Arc::new(orrery_host::NativeHost::new(native).with_offers(offers.clone()));
        for manifest in host.manifests() {
            let ext = manifest.name.clone();
            // The policy gate, at load. A compiled-in bundle is an ordinary
            // extension (translation #14), so it is asked the same question a
            // third-party one is: an operator who denies `spawn` denies it to the
            // builtin tools as well, and `builtin.bash` is then never offered.
            let granted = extension_grant(&engine, &manifest, &scope, Layer::Project, None);
            let outcome = table
                .load(host.clone(), manifest, Layer::Project, granted)
                .await;
            record_load(&config.audit, &outcome);
            match &outcome {
                LoadOutcome::Ok { .. } | LoadOutcome::Degraded { .. } => {}
                LoadOutcome::Failed { message, .. } => {
                    return Err(BuildError::Extension {
                        ext: ext.to_string(),
                        message: message.clone(),
                    });
                }
                other => {
                    return Err(BuildError::Extension {
                        ext: ext.to_string(),
                        message: format!("{other:?}"),
                    });
                }
            }
        }
        workflows
    };

    // 5b · The installed set. Same table, same policy gate, same ledger: an
    //      extension a person installed reaches the model through the identical
    //      path a compiled-in one does, and the only difference is which host
    //      runs its code.
    tools.load_installed(&config.extensions).await;
    // The parts configuration names (decision 0080, 0082, 0084): an unknown
    // name fails here, naming the ones that exist.
    let selector: Option<Arc<dyn orrery_tools::ToolSelector>> = match &config.tool_selector {
        Some(name) => Some(Arc::new(crate::core_tools::ExtSelector::new(
            chosen(offers.tool_selector(name), "[tools] selector", name)?,
            Arc::clone(&conversation),
        ))),
        None => None,
    };
    if let Some(name) = &config.mcp_connector {
        tools.connector = Some(Arc::new(crate::mcp::ExtConnector::new(
            chosen(offers.mcp_connector(name), "[mcp] connector", name)?,
            config.mcp_servers.clone(),
            Arc::clone(&conversation),
        )));
    }
    // `ui.show` and `ui.hide` are searchable, never declared (decision 0088
    // §8), so the gate is always there; deferred servers join them.
    let deferred: Vec<String> = config
        .mcp_servers
        .iter()
        .filter(|s| s.deferred)
        .filter_map(|s| orrery_mcp::ext_id(&s.name).ok().map(|e| e.to_string()))
        .chain(config.deferred_groups.iter().cloned())
        .chain([orrery_tools::core_tools::UI_EXT.to_owned()])
        .collect();
    tools.offer_gate = Some(Arc::new(crate::core_tools::OfferGate::new(
        tools.core.clone(),
        deferred,
    )));
    // What `features::providers` lists from here on: the set this session serves.
    let served = tools.served();
    if !served.is_empty() {
        crate::features::serve_providers(served.clone());
    }
    // A linked engine first; otherwise the one the `workflows` extension
    // serves from its process (plan 39 P8). Graders likewise, by every host.
    let workflows = workflows.or_else(|| {
        let ext = orrery_proto::ExtId::new(crate::features::WORKFLOWS).ok()?;
        table.get(&ext)?.host_ref().workflow_engine(&ext)
    });
    let graders = table
        .all()
        .iter()
        .flat_map(|i| i.host_ref().graders(i.ext()))
        .collect();

    // 5c · The registry over all of it, with what each declared MCP server
    //      offers behind the same gate ([`Tools::registry`]).
    let registry = tools.registry(&config.mcp_servers).await;

    // 6 · The router. Declared rules, or none at all: an empty set is not a
    //     router that refuses, it is one that decides on its own ladder, so a
    //     workspace with no `[[route]]` list behaves exactly as it did before
    //     the router was in the binary.
    let router = orrery_router::Router::new(orrery_router::RouterProfile {
        rules: match &config.routing_toml {
            Some(text) => orrery_router::RuleSet::parse_toml(
                text,
                &config.workspace.join("orrery.toml").display().to_string(),
            )?,
            None => orrery_router::RuleSet::empty(),
        },
        ..orrery_router::RouterProfile::default()
    })
    .with_audit(config.audit.clone());

    // 7 · The provider, and the kernel over all of it. The skills discovery
    //     found are rendered into section 4 of the system prompt here, which is
    //     the only place that can do it: `KernelConfig` is taken by value and
    //     the kernel is built once.
    let provider = match process_provider(&config.provider, &served, &config.state_dir) {
        Some(provider) => provider?,
        None => provider_for(&config.provider, &config.state_dir)?,
    };
    let registry = Arc::new(registry);
    let mut kernel_config = config.kernel.clone();
    // What tokens cost: the provider's own sheet, with `[prices]` over it
    // (decision 0019).
    kernel_config.prices = served_def(&config.provider, &served)
        .map_or_else(
            || crate::features::provider_prices(&config.provider),
            crate::features::prices_of,
        )
        .overlaid(&config.kernel.prices);
    // What a tool's whole output is kept in, removed with its session.
    kernel_config.output_dir = Some(kept.join("output"));
    // Core's own tools wait for agents and tasks: asking again is their use.
    kernel_config.waiting = vec![
        orrery_agents::tools::EXT.to_owned(),
        orrery_agents::tasks::EXT.to_owned(),
    ];
    // `{{agent_tools}}` in a system prompt is the internal tools' reference
    // (decision 0008 §4): the harness author decides where it goes.
    kernel_config.system_prompt = kernel_config.system_prompt.replace(
        "{{agent_tools}}",
        &orrery_agents::AgentTools::prompt_section(),
    );
    // Sections extensions contributed (decision 0010): after the harness's
    // own prompt, each under its name.
    for (ext, name, text) in offers.prompt_sections() {
        kernel_config
            .system_prompt
            .push_str(&format!("\n\n## {name} ({ext})\n{text}"));
    }
    let session_model = kernel_config.model.clone();
    let mut kernel = Kernel::new(
        store.clone(),
        provider.clone(),
        registry.clone(),
        kernel_config,
    )
    .with_audit(config.audit.clone())
    .with_revoker(LedgerRevoker::new(engine.ledger().clone()));
    let limits = crate::stage::StageLimits::of(&config.limits);
    let bus = offers.bus().clone();
    // Context sections (decision 0080 §4): after the breakpoint, only when
    // some extension declared one.
    let sections = crate::context_parts::Sections::any(&offers).then(|| {
        Arc::new(crate::context_parts::Sections::new(
            offers.clone(),
            Arc::clone(&conversation),
            limits.single("context.build"),
        ))
    });
    if let Some(sections) = &sections {
        kernel = kernel.with_context_builder(Arc::new(crate::context_parts::SectionsBuilder::new(
            sections.clone(),
        )));
    }
    // The compactor: an extension's by name, else the `summariser` role.
    let compactor: Arc<dyn orrery_kernel::Compactor> = match &config.compactor {
        Some(name) => Arc::new(crate::context_parts::ExtCompactor::new(
            chosen(offers.compactor(name), "compactor", name)?,
            Arc::clone(&conversation),
        )),
        None => Arc::new(crate::context_parts::summariser(
            provider.clone(),
            &session_model,
            config.summariser.as_ref(),
        )),
    };
    kernel = kernel.with_compactor(Arc::new(crate::events::CompactWatch {
        bus: bus.clone(),
        inner: compactor,
    }));
    let compact_tool = Arc::new(crate::core_tools::KernelCompact::default());
    tools.core.bind_compact(Some(compact_tool.clone()));
    tools.core.bind_ui(Some(Arc::new(crate::core_tools::AgentUi(
        tools.screen.clone(),
    ))));
    // Memory: the tools are offered only once one is chosen.
    if let Some(name) = &config.memory {
        let handler = chosen(offers.memory(name), "memory", name)?;
        tools
            .core
            .bind_memory(Some(Arc::new(crate::core_tools::ExtMemoryTools::new(
                handler.clone(),
                Arc::clone(&conversation),
            ))));
        kernel = kernel.with_memory(Arc::new(crate::context_parts::ExtRecall::new(
            name,
            handler,
            Arc::clone(&conversation),
            limits.single("memory.recall"),
        )));
    }
    // The bus's `turn` kind, from the kernel's own chain: watchers only. The
    // mods' turn rules too, filled once the mods load (below).
    let turn_rules = crate::mods::TurnRules::default();
    {
        let mut set = orrery_kernel::InterceptorSet::new().with_audit(config.audit.clone());
        let watched = set
            .register::<orrery_kernel::TurnStart>(crate::events::TurnWatch(bus.clone()))
            .and_then(|()| {
                set.register::<orrery_kernel::TurnEnd>(crate::events::TurnWatch(bus.clone()))
            })
            .and_then(|()| set.register::<orrery_kernel::TurnStart>(turn_rules.clone()))
            .and_then(|()| set.register::<orrery_kernel::TurnEnd>(turn_rules.clone()));
        if let Err(e) = watched {
            tracing::warn!(target: "orrery.harness.build", error = %e, "the turn watchers did not register");
        }
        kernel = kernel.with_interceptors(Arc::new(set));
    }
    // At each turn boundary: the next offer, and the handled sections.
    let windows_for_offer: crate::core_tools::WindowCell = Arc::default();
    let boundary = (tools.offer_gate.is_some() || sections.is_some()).then(|| {
        let every_turn = selector.is_some();
        let offer = tools.offer_gate.clone().map(|gate| {
            let selector: Arc<dyn orrery_tools::ToolSelector> =
                selector.clone().unwrap_or_else(|| {
                    let window = windows_for_offer.clone();
                    let declared = config
                        .mcp_servers
                        .iter()
                        .filter(|s| s.declared)
                        .filter_map(|s| orrery_mcp::ext_id(&s.name).ok().map(|e| e.to_string()))
                        .chain(config.declared_groups.iter().cloned())
                        .collect();
                    Arc::new(crate::core_tools::DefaultOffer {
                        defer_at: config.tools_defer_at,
                        declared,
                        window: Arc::new(move || window.get()),
                    })
                });
            (gate, selector)
        });
        Arc::new(
            crate::core_tools::TurnBoundary::new(
                offer,
                every_turn,
                sections.clone(),
                limits.single("context.build"),
            )
            .with_window(windows_for_offer.clone()),
        )
    });
    if let Some(boundary) = &boundary {
        let mut set = orrery_kernel::LifecycleSet::new().with_audit(config.audit.clone());
        set.register(boundary.clone());
        kernel = kernel.with_lifecycle(Arc::new(set));
    }
    // Orrery's default top, behind the seam an override uses (decision 0115 §1).
    let skill_book = Arc::new(crate::skills::SkillBook::new(
        config.skills.clone(),
        config.skills_index_share,
    ));
    tools.core.bind_skills(Some(skill_book.clone()));
    let default_top = Arc::new(crate::top::DefaultTop::new(
        config.workspace.clone(),
        config.top.clone(),
        skill_book.clone(),
        boundary.clone(),
        tool_group_descriptions(&config.extensions),
    ));
    kernel = kernel.with_top_builder(default_top.clone());
    let kernel = Arc::new(kernel);
    default_top.attach(&kernel);
    compact_tool.attach(&kernel);
    if let Some(boundary) = &boundary {
        boundary.attach(&kernel);
        boundary.prepare(&scope).await;
    }
    // `context = "<name>"`: the builder's edits, under the point's deadline.
    if let Some(name) = &config.context {
        let handler = chosen(offers.context_builder(name), "context", name)?;
        if handler.builds() {
            kernel.set_context_shaper(Some((
                Arc::new(crate::context_parts::RpcShaper::new(
                    handler.clone(),
                    Arc::clone(&conversation),
                )),
                limits.single("context.build"),
            )));
        }
        // A builder with no `top` costs nothing (decision 0115 §5).
        if handler.answers_top() {
            kernel.set_top_override(Some((
                Arc::new(crate::context_parts::ExtTop::new(
                    handler,
                    Arc::clone(&conversation),
                )),
                limits.single("context.top"),
            )));
        }
    }
    // Interceptors from processes (decision 0081). Always there: an extension
    // attached later registers its own (decision 0108), and with none it covers nothing.
    {
        let table = table.clone();
        let layer_of: crate::stage::LayerOf = Arc::new(move |ext: &str| {
            let id = orrery_proto::ExtId::new(ext).ok()?;
            table.get(&id).map(|i| i.layer())
        });
        let budgets = limits.budgets();
        kernel.set_remote_stage(Some((
            Arc::new(crate::stage::ExtStage::new(
                offers.clone(),
                Arc::clone(&conversation),
                limits,
                layer_of,
                config.audit.clone(),
            )),
            budgets,
        )));
    }
    // Every call made through the extension registry — an extension's, a
    // person's command, a client's — goes through the kernel's registry in
    // force, with every check a model's call gets (decision 0020 §2).
    offers.set_dispatch(Arc::new(RegistryDispatch {
        kernel: Arc::downgrade(&kernel),
        scope: scope.clone(),
        budget: config.kernel.tool_budget,
    }));
    // The agent tree runs every agent on this kernel; the internal tools reach
    // it once both exist.
    let agents = orrery_agents::Agents::with_timing(
        kernel.clone(),
        store.clone(),
        config.tree,
        config.timing,
    );
    agent_tools.attach(&agents);
    tasks.attach(&agents);
    // Every tree event goes to the session log, and onto the run's event
    // bus for whoever subscribed (decision 0014 §5).
    {
        let log = recorder.agent_sink();
        let bus = offers.bus().clone();
        let tasks = tasks.clone();
        agents.set_sink(Arc::new(move |event| {
            log(event);
            // An agent is a task (decision 0027): attached or background.
            tasks.on_agent_event(event);
            for e in crate::events::of(event) {
                bus.publish(e);
            }
        }));
    }
    // The host's services extensions call (plan 40 W3.3a).
    let ports = crate::facades::install(
        &offers,
        crate::facades::FacadeDeps {
            kernel: kernel.clone(),
            provider: provider.clone(),
            store: store.clone(),
            agents: agents.clone(),
            conversation: Arc::clone(&conversation),
            recorder: recorder.clone(),
            hides: tools.hides.clone(),
            limits: config.limits.clone(),
            max_usd: config.max_usd.clone(),
            role_models: config.role_models.clone(),
            named_models: named_models(&config.extensions),
            audit: config.audit.clone(),
            window_of: None,
            placements: config.placements.clone(),
            policy: Some(engine.clone()),
        },
    );
    let _ = tools.screen.set(Arc::downgrade(&ports));
    // Before anything awaits, so `timer/*` never finds the facades unwired.
    #[cfg(feature = "rpc-extensions")]
    ports.set_timers(Arc::new(RpcTimers(tools.timers.clone())));
    // What extensions drew while they loaded, before the UI was wired.
    offers.replay_early_ui().await;
    #[cfg(feature = "rpc-extensions")]
    let events: Option<Arc<dyn crate::facades::ExtEvents>> =
        Some(Arc::new(RpcEvents(tools.hosts.clone())));
    #[cfg(not(feature = "rpc-extensions"))]
    let events: Option<Arc<dyn crate::facades::ExtEvents>> = None;
    offers.bus().publish(crate::events::session(
        if resumed { "resumed" } else { "opened" },
        session,
    ));
    offers.set_agents(Arc::new(TreeFacade {
        agents: agents.clone(),
        conversation: Arc::clone(&conversation),
        scope: scope.clone(),
        opened: parking_lot::Mutex::new(None),
        kernel: kernel.clone(),
        recorder: recorder.clone(),
    }));
    // The router the config names, registered by an extension.
    if let Some(name) = &config.router {
        match offers.router(name) {
            Ok(handler) => agents.set_router(Arc::new(RouterAdapter(handler))),
            Err(known) => {
                return Err(BuildError::Extension {
                    ext: name.clone(),
                    message: if known.is_empty() {
                        format!("`router = \"{name}\"`: no extension registered a router")
                    } else {
                        format!(
                            "`router = \"{name}\"`: no such router; these exist: {}",
                            known.join(", ")
                        )
                    },
                });
            }
        }
    }
    // The loop driver the config names, registered by an extension. A name
    // nothing registered is refused here, naming what exists.
    if let Some(name) = &config.driver {
        match offers.driver(name) {
            Ok(handler) => kernel.set_driver(Some(Arc::new(DriverAdapter(handler)))),
            Err(known) => {
                return Err(BuildError::Extension {
                    ext: name.clone(),
                    message: if known.is_empty() {
                        format!("`driver = \"{name}\"`: no extension registered a driver")
                    } else {
                        format!(
                            "`driver = \"{name}\"`: no such driver; these exist: {}",
                            known.join(", ")
                        )
                    },
                });
            }
        }
    }
    {
        let recorder = recorder.clone();
        offers.listen(Arc::new(move |event| {
            if let orrery_ext_api::offer::OfferEvent::State { ext, key, value } = event {
                recorder.record(orrery_session::EntryKind::ExtState {
                    ext: ext.clone(),
                    key: key.clone(),
                    value: value.clone(),
                });
            }
        }));
    }
    // A continued session: what was cut off, what each extension held.
    let plan = if resumed {
        let plan = crate::resume::plan(&store, session, branch).await?;
        for (ext, key, value) in &plan.ext_state {
            offers.restore_state(ext, key, value.clone());
        }
        // What ran is listed again; a process that was running is `lost`.
        tasks.restore(plan.tasks.clone());
        Some(plan)
    } else {
        None
    };
    // Placements (decision 0088 §4-5): a resumed session's as the log left
    // them, then each manifest's defaults, loading until their extension is up.
    if let Some(plan) = &plan {
        ports.restore(plan.placements.clone());
    }
    ports.loading(default_placements(&config.extensions));
    // Mods (decision 0124): every `[surface.<id>]` file, shown, fed and
    // ruled by the host; an action reaches a process through `events`.
    let sources = crate::mods::sources(&config.extensions);
    let events = if sources.is_empty() {
        events
    } else {
        let deps = crate::mods::Deps {
            ports: Arc::downgrade(&ports),
            offers: Arc::downgrade(&offers),
            engine: engine.clone(),
            bus: offers.bus().clone(),
            tasks: tasks.clone(),
            conversation: Arc::clone(&conversation),
            workspace: config.workspace.clone(),
            state_dir: config.state_dir.clone(),
            settings: config
                .extension_params
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            limits: config.limits.clone(),
            rt: tokio::runtime::Handle::current(),
        };
        let mods = crate::mods::Mods::start(deps, sources, events);
        turn_rules.set(&mods);
        ports.set_mods(mods.clone());
        Some(mods as Arc<dyn crate::facades::ExtEvents>)
    };
    if let Some(events) = events {
        ports.set_events(events);
    }

    let hosts = tools.hosts.clone();
    let timers = tools.timers.clone();
    Ok(Assembled {
        ports,
        hosts,
        timers,
        provider,
        workflows,
        graders,
        recorder,
        plan,
        offers,
        agents,
        tasks,
        skills: skill_book,
        kernel,
        tools,
        router,
        surfaces,
        store,
        engine,
        ledger: table.ledger().clone(),
        conversation,
        scope,
    })
}

/// What the tool registry is built from, kept so it can be built again when
/// the extension set changes mid-session (decision 0060 §5): the table and
/// everything that sits in front of it, the gate, and what was installed.
pub(crate) struct Tools {
    table: Arc<orrery_host::table::ExtensionTable>,
    offers: Arc<orrery_ext_api::offer::ExtRegistry>,
    agent_tools: Arc<orrery_agents::AgentTools>,
    tasks: Arc<orrery_agents::Tasks>,
    narrowing: Arc<dyn orrery_tools::PolicyCheck>,
    gate: Arc<EngineGate>,
    audit: Audit,
    engine: Arc<PolicyEngine>,
    pub(crate) facade: Arc<PolicyBroker>,
    scope: AgentScope,
    managed: Option<orrery_registry::ManagedRegistry>,
    /// The installed extensions loaded, by the manifest they came from and
    /// its text when loaded: a manifest that reads otherwise now was updated.
    installed: Vec<(PathBuf, orrery_proto::ExtId, Option<Vec<u8>>)>,
    /// The providers installed extensions serve from their own processes
    /// (plan 39 P7), preferred over a linked one of the same id, by the
    /// extension serving each: a removed one takes its own with it.
    providers: Vec<(orrery_proto::ExtId, ProviderDef)>,
    /// The provider kind the session runs on: any other provider-only
    /// extension is spare (`features::is_spare_provider`).
    chosen: Option<String>,
    /// Each installed extension's runtime, by id, whether it loaded or not:
    /// the ledger does not keep it, and `extensions/status` shows it.
    runtimes: crate::status::Runtimes,
    /// The MCP servers the registry routes to, and the stop for their watch.
    mcp: Option<(
        Arc<orrery_mcp::Servers>,
        tokio_util::sync::CancellationToken,
    )>,
    /// [`Tools::stop_servers`] was called.
    stopped: bool,
    /// What the registry was last built from (manifests asked for, MCP
    /// servers), so asking again with the same set changes nothing.
    inputs: (Vec<PathBuf>, Vec<orrery_mcp::ServerSpec>),
    /// This session's hides (`tools.hide`, decision 0082 §1).
    pub(crate) hides: Arc<orrery_tools::Hides>,
    /// Core's tools: `tools.search`, `memory.*`, `context.compact`.
    pub(crate) core: Arc<orrery_tools::CoreTools>,
    /// The per-turn offer: `ui.*` and deferred servers behind the search, or
    /// a selector's split.
    offer_gate: Option<Arc<crate::core_tools::OfferGate>>,
    /// The session's ports once they exist, for the agent's `ui.*` tools and
    /// each process host's life events (decisions 0088, 0089).
    screen: crate::facades::Screen,
    /// `[extensions.<id>] resident`, handed to every process host before it
    /// loads anything (decision 0089 §1).
    resident: std::collections::BTreeMap<String, bool>,
    /// `[extensions.<id>] granted`: what each was granted at install.
    granted: std::collections::BTreeMap<String, Vec<String>>,
    /// `[extensions.<id>]`: what each is started with.
    params: std::collections::BTreeMap<String, serde_json::Value>,
    /// `[mcp] connector`, in place of core's.
    connector: Option<Arc<dyn orrery_mcp::McpConnector>>,
    /// How servers reached by `url` reach the network.
    mcp_net: Option<orrery_mcp::NetAccess>,
    /// Where the MCP tool cache and the tokens live.
    state_dir: PathBuf,
    /// Where host calls run, for `at`.
    conversation: crate::stage::Conversation,
    /// `[limits]`, for every process host.
    limits: orrery_config::Limits,
    /// Every process host, kept typed.
    pub(crate) hosts: RpcHosts,
    /// The timers they share.
    pub(crate) timers: Timers,
}

/// How many installed extensions start at once (decision 0071, measured with
/// 17 on Windows): four capture a scanned set in 0.4 s where one at a time
/// took 0.8–1.3 s. Not all of them: an antivirus scanning freshly copied
/// executables serves them one by one anyway, and seventeen queued behind it
/// ran past their start timeout.
const STARTS_AT_ONCE: usize = 4;

/// One installed extension, read and granted, ready for its host to start.
struct Prepared {
    host: Arc<dyn orrery_host::ExtensionHost>,
    manifest: Arc<ExtensionManifest>,
    layer: Layer,
    grant: Grant,
    manifest_path: PathBuf,
}

impl Tools {
    /// The providers installed extensions serve from their own processes.
    pub(crate) fn served(&self) -> Vec<ProviderDef> {
        self.providers.iter().map(|(_, def)| def.clone()).collect()
    }

    /// What `extensions/status` reads, kept outside the lock reloads hold.
    pub(crate) fn status_source(&self) -> crate::status::Source {
        crate::status::Source::new(self.table.clone(), self.runtimes.clone())
    }

    /// Load installed extensions into the table.
    ///
    /// Every host starts at once, each on a task of its own (decision 0071):
    /// an extension whose offers are not cached runs once to say what it
    /// offers, and a cold start then costs the slowest one rather than the
    /// sum. The table still takes them one at a time, in `sources` order, so
    /// what wins a singleton and the registry's order never depend on which
    /// process answered first.
    ///
    /// A third-party failure is **not** a build failure. A first-party bundle
    /// that contributes nothing means this build is wrong; somebody else's
    /// extension that will not start means their extension will not start, and
    /// a harness that refused to open over it would be unusable. It lands in
    /// the ledger, which is what `orrery ext list` reads.
    async fn load_installed<'a>(&mut self, sources: impl IntoIterator<Item = &'a ExtensionSource>) {
        let ready: Vec<_> = sources
            .into_iter()
            .filter_map(|source| self.prepare(source))
            .collect();
        let gate = Arc::new(tokio::sync::Semaphore::new(STARTS_AT_ONCE));
        let started: Vec<_> = ready
            .iter()
            .map(|p| {
                let (host, manifest, grant) = (p.host.clone(), p.manifest.clone(), p.grant.clone());
                let gate = gate.clone();
                tokio::spawn(async move {
                    let _turn = gate.acquire_owned().await;
                    host.load(manifest, grant).await
                })
            })
            .collect();
        for (p, started) in ready.into_iter().zip(started) {
            let ext = p.manifest.name.clone();
            let outcome = started.await.unwrap_or_else(|e| LoadOutcome::Failed {
                ext: ext.clone(),
                stage: orrery_proto::LoadStage::Activate,
                message: format!("its load did not finish: {e}"),
            });
            let outcome = self
                .table
                .admit(p.host.clone(), p.manifest, p.layer, p.grant, outcome);
            record_load(&self.audit, &outcome);
            match outcome {
                LoadOutcome::Ok { .. } | LoadOutcome::Degraded { .. } => {
                    self.providers
                        .extend(p.host.providers(&ext).into_iter().map(|d| (ext.clone(), d)));
                    let text = std::fs::read(&p.manifest_path).ok();
                    self.installed.push((p.manifest_path, ext, text));
                }
                other => {
                    tracing::warn!(
                        target: "orrery.harness.build",
                        ext = %ext,
                        outcome = ?other,
                        "an installed extension did not load"
                    );
                }
            }
        }
    }

    /// What loading one installed extension needs, or `None` when it is not
    /// loaded at all (unreadable, skipped, a package of clients alone).
    fn prepare(&self, source: &ExtensionSource) -> Option<Prepared> {
        let Ok(text) = std::fs::read_to_string(&source.manifest_path) else {
            tracing::warn!(
                target: "orrery.harness.build",
                path = %source.manifest_path.display(),
                "an extension was discovered but its manifest could not be read"
            );
            return None;
        };
        let manifest = match ExtensionManifest::from_toml_str(
            &text,
            source.manifest_path.display().to_string(),
        ) {
            Ok(manifest) => Arc::new(manifest),
            Err(e) => {
                tracing::warn!(
                    target: "orrery.harness.build",
                    path = %source.manifest_path.display(),
                    error = %e,
                    "an extension's manifest does not parse"
                );
                return None;
            }
        };
        let ext = manifest.name.clone();
        self.runtimes
            .write()
            .insert(ext.clone(), manifest.runtime.to_string());

        // What the run path decides is what `orrery ext list` reports, because
        // both ask `plan::skip_for`. A skip that is only a log line is a skip
        // the listing cannot see, which is how `ext list` came to print `ok`
        // for extensions this loop had already passed over.
        //
        // Except "no host for this runtime" for a package of clients alone: a
        // `native` client is linked, not hosted, and a `node` one is started by
        // its runtime when selected (plan 36 task 6). Only a managed refusal
        // still skips it.
        if let Some(skip) = crate::plan::skip_for(&manifest, &source.root, self.managed.as_ref())
            .filter(|s| {
                !(manifest.is_client_only()
                    && matches!(s.reason, orrery_proto::SkipReason::Unsupported))
            })
        {
            tracing::warn!(
                target: "orrery.harness.build",
                ext = %ext,
                runtime = %manifest.runtime,
                why = %skip.why,
                "an installed extension is skipped"
            );
            self.table.ledger().record(skip.outcome(&ext));
            // ...and into the stream, not only the in-memory ledger: a refusal
            // to load is a decision, and every decision is logged.
            self.audit.append(orrery_audit::AuditEvent::ExtensionLoad {
                ext: ext.clone(),
                status: "skipped".to_owned(),
                contributions: Vec::new(),
                problems: vec![skip.why.clone()],
            });
            return None;
        }

        // A hidden program (the relay, decision 0104 §4) is installed as an
        // extension but never started as one.
        if manifest.is_program_only() {
            return None;
        }
        // A package of clients alone has no guest to start: its clients run
        // when selected (decision 0037 §4, plan 36 task 2).
        if manifest.is_client_only() {
            tracing::debug!(
                target: "orrery.harness.build",
                ext = %ext,
                "a client-only package: nothing to load until a client is selected"
            );
            return None;
        }
        // `runtime = "none"` (decision 0092 §3): no process and no host; the
        // session shows its placements (`crate::declared`). Loaded, as far as
        // the ledger and `ext list` are concerned.
        if manifest.runtime == orrery_ext_api::RuntimeKind::Declared {
            let outcome = LoadOutcome::Ok {
                ext: ext.clone(),
                contributions: Vec::new(),
                ms: 0,
            };
            record_load(&self.audit, &outcome);
            self.table.ledger().record(outcome);
            return None;
        }
        match self.params.get(ext.as_str()) {
            Some(params) => self.offers.set_config(ext.as_str(), params.clone()),
            None => self.offers.forget_config(ext.as_str()),
        }
        let spare = crate::features::is_spare_provider(&manifest, self.chosen.as_deref());
        let Some(host) = self.host_for(&manifest.runtime, &ext, &source.root, spare) else {
            // Unreachable while `plan::no_host_reason` and `features::host_for`
            // agree, which `plan::tests::the_two_agree` holds them to.
            tracing::warn!(
                target: "orrery.harness.build",
                ext = %ext,
                runtime = %manifest.runtime,
                "this build has no host for that runtime, so the extension is skipped"
            );
            return None;
        };
        let grant = extension_grant(
            &self.engine,
            &manifest,
            &self.scope,
            source.layer,
            self.granted.get(ext.as_str()),
        );
        Some(Prepared {
            host,
            manifest,
            layer: source.layer,
            grant,
            manifest_path: source.manifest_path.clone(),
        })
    }

    /// The MCP connector in force and the servers it reaches, when any are
    /// declared.
    pub(crate) fn mcp_connector(
        &self,
    ) -> Option<(
        Arc<dyn orrery_mcp::McpConnector>,
        Vec<orrery_mcp::ServerSpec>,
    )> {
        let (servers, _) = self.mcp.as_ref()?;
        let connector = self
            .connector
            .clone()
            .unwrap_or_else(|| servers.clone() as Arc<dyn orrery_mcp::McpConnector>);
        Some((connector, servers.discovered().to_vec()))
    }

    /// A host for one installed extension: `features::host_for`, with the
    /// process host kept typed and given the session's timers, `at` and
    /// `[limits]` (decisions 0074, 0077). `spare`: parked soon after its last call.
    fn host_for(
        &self,
        runtime: &orrery_ext_api::RuntimeKind,
        ext: &orrery_proto::ExtId,
        root: &std::path::Path,
        spare: bool,
    ) -> Option<Arc<dyn orrery_host::ExtensionHost>> {
        #[cfg(feature = "rpc-extensions")]
        if !matches!(runtime, orrery_ext_api::RuntimeKind::Native) {
            let def = crate::features::runtime_def(runtime)?;
            let host = orrery_host_rpc::RpcHost::with(def)
                .with_ours(orrery_config::layer::trusted_at)
                .with_timers(self.timers.clone());
            let host = if spare {
                host.with_supervision(crate::features::spare_supervision())
            } else {
                host
            };
            let host = match orrery_config::layer::user_dir() {
                Some(home) => host.with_data_root(home.join("data")),
                None => host,
            };
            host.install(ext, root);
            host.set_broker(self.facade.clone() as Arc<dyn orrery_ext_api::BrokerFacade>);
            host.set_offers(self.offers.clone());
            let conversation = Arc::clone(&self.conversation);
            host.set_at(Arc::new(move |agent: &str| {
                Some(crate::stage::call_at(&conversation, agent, None))
            }));
            host.set_limits(ext_limits(&self.limits));
            host.set_resident(self.resident.clone());
            // Ends with the host, or with the session's ports.
            if let Some(events) = orrery_host::ExtensionHost::life_events(&host) {
                tokio::spawn(crate::facades::follow_life(events, self.screen.clone()));
            }
            let host = Arc::new(host);
            self.hosts.lock().push(host.clone());
            return Some(host);
        }
        crate::features::host_with(
            runtime,
            ext,
            root,
            self.facade.clone() as Arc<dyn orrery_ext_api::BrokerFacade>,
            Some(self.offers.clone()),
            spare,
        )
    }

    /// A registry over everything the table holds and the MCP servers in
    /// `mcp_servers`, behind the one gate. The servers a previous registry
    /// routed to are disconnected and their watch stopped.
    async fn registry(&mut self, mcp_servers: &[orrery_mcp::ServerSpec]) -> Registry {
        if let Some((old, stop)) = self.mcp.take() {
            stop.cancel();
            for spec in old.discovered() {
                old.disconnect(&spec.name);
            }
        }
        // Discovery starts nothing; what it builds is the host an
        // `mcp.<server>` reference is routed to, which has to exist before the
        // registry does because a registry has exactly one host. Everything
        // else about an MCP tool - the namespace, the policy gate, the audit
        // line - is the ordinary path.
        let mcp = (!mcp_servers.is_empty()).then(|| {
            let watch = Arc::new(orrery_mcp::ListChangedWatch::new());
            let mut servers = orrery_mcp::Servers::discover(mcp_servers.to_vec())
                .with_handler(watch.clone())
                // A lazy server lists its tools from here, with no handshake.
                .with_cache(orrery_mcp::ToolCache::new(
                    self.state_dir.join("cache").join("mcp-tools"),
                ))
                .with_auth(Arc::new(crate::mcp::HostMcpAuth::new(
                    crate::features::grant_store_for(&self.state_dir, "", &[]),
                    self.mcp_net.clone(),
                )));
            if let Some(net) = &self.mcp_net {
                servers = servers.with_net(net.clone());
            }
            let servers = Arc::new(servers);
            (servers, watch)
        });
        let (registry, admitted) = self.stack(mcp.as_ref().map(|(s, _)| s.clone())).await;
        if let (Some((servers, watch)), Some(admitted)) =
            (mcp, admitted.filter(|_| self.connector.is_none()))
        {
            let stop = tokio_util::sync::CancellationToken::new();
            crate::mcp::watch_for_growth(
                servers.clone(),
                watch,
                self.audit.clone(),
                admitted,
                stop.clone(),
            );
            self.mcp = Some((servers, stop));
        }
        registry
    }

    /// Stop the MCP servers for good and wait until their processes are gone:
    /// [`Tools::reload`] starts none after this.
    pub(crate) async fn stop_servers(&mut self) {
        self.stopped = true;
        if let Some((servers, stop)) = &self.mcp {
            stop.cancel();
            servers.stop_all().await;
        }
    }

    /// The registry over what is loaded now, the MCP servers already
    /// connected kept as they are: what an extension registering or
    /// disposing a tool after load needs (decision 0010 §2, plan 39 P8).
    pub(crate) async fn refresh(&self) -> Registry {
        let servers = self.mcp.as_ref().map(|(s, _)| s.clone());
        self.stack(servers).await.0
    }

    /// Everything the registry is, over `servers` when there are some, and
    /// the MCP tools it admitted.
    async fn stack(
        &self,
        servers: Option<Arc<orrery_mcp::Servers>>,
    ) -> (Registry, Option<std::collections::BTreeSet<String>>) {
        let tool_host: Arc<dyn orrery_tools::ToolHost> = match (&servers, &self.connector) {
            (Some(_), Some(connector)) => Arc::new(crate::mcp::RoutingHost::new(
                self.table.clone(),
                Arc::new(orrery_mcp::McpHost::over(connector.clone())),
            )),
            (Some(servers), None) => Arc::new(crate::mcp::RoutingHost::new(
                self.table.clone(),
                Arc::new(orrery_mcp::McpHost::new(servers.clone())),
            )),
            (None, _) => self.table.clone(),
        };
        let tool_host: Arc<dyn orrery_tools::ToolHost> =
            orrery_agents::WithAgentTools::new(self.agent_tools.clone(), tool_host);
        let tool_host: Arc<dyn orrery_tools::ToolHost> =
            orrery_agents::WithTaskTools::new(self.tasks.clone(), tool_host);
        // Tools extensions register at runtime (decision 0020) run their
        // handler here, once the registry's dispatch has checked the call.
        let tool_host: Arc<dyn orrery_tools::ToolHost> = Arc::new(OfferedTools {
            offers: self.offers.clone(),
            inner: tool_host,
        });
        // Core's tools answer here, once dispatch has checked the call; a
        // searchable tool no search found this turn is refused first.
        let tool_host = self.core.host(tool_host);
        let tool_host: Arc<dyn orrery_tools::ToolHost> = Arc::new(
            crate::core_tools::SearchGate::new(self.core.clone(), tool_host),
        );
        // The bus's `tool` kind (decision 0074 §3).
        let tool_host: Arc<dyn orrery_tools::ToolHost> = Arc::new(crate::events::ToolWatch {
            bus: self.offers.bus().clone(),
            inner: tool_host,
        });
        let offer: Arc<dyn orrery_tools::OfferFilter> = match &self.offer_gate {
            Some(gate) => gate.clone(),
            None => self.core.clone(),
        };
        // Every call is audited, whoever makes it (decision 0020 §2).
        let mut registry = Registry::with_host(tool_host)
            .with_audit(self.audit.clone())
            .with_policy(self.narrowing.clone())
            .with_offer(self.agent_tools.clone())
            .with_offer(self.hides.clone())
            .with_offer(offer);
        orrery_tools::CoreTools::register(&mut registry);
        let agent_ext = orrery_proto::ExtId::new(orrery_agents::TOOLS_EXT)
            .expect("`agent` is a valid extension id");
        for spec in orrery_agents::AgentTools::specs() {
            registry.register(&agent_ext, Layer::Project, spec);
        }
        // Core's agent tools are fixed: no extension replaces them (decision
        // 0014 §4). Built-ins such as `builtin.bash` stay shadowable by name.
        registry.reserve(&agent_ext);
        // The task tools (decision 0027), and `/tasks` is theirs. Not reserved:
        // their names (`list`, `stop`) are other extensions' too, under their
        // own ids.
        let tasks_ext = orrery_proto::ExtId::new(orrery_agents::TASKS_EXT)
            .expect("`tasks` is a valid extension id");
        for spec in orrery_agents::tasks::specs() {
            registry.register(&tasks_ext, Layer::Project, spec);
        }
        // What the table holds, in load order: the compiled-in bundle, then
        // the installed set.
        for instance in self.table.all() {
            let ext = instance.ext().clone();
            self.table.register_into(&mut registry, &ext);
            register_offered(&mut registry, &self.offers, &ext, instance.layer());
        }
        // What each declared MCP server offers, in the same registry behind
        // the same gate.
        let admitted = match &servers {
            Some(servers) => Some(
                crate::mcp::install(
                    &mut registry,
                    self.connector
                        .as_deref()
                        .unwrap_or(servers.as_ref() as &dyn orrery_mcp::McpConnector),
                    servers.discovered(),
                    &Subject::Agent,
                    self.gate.as_ref(),
                    &self.audit,
                )
                .await,
            ),
            None => None,
        };
        (registry, admitted)
    }

    /// Bring the loaded set to `extensions` (decision 0108): unload what is
    /// gone through the host's disposer and build the registry again over
    /// `mcp_servers`. With `attach` (`/extensions reload`), also load what is
    /// new, restart what was updated and retry what failed; without it, only a
    /// removal takes effect. `None`: nothing changed, or the session ended.
    pub(crate) async fn reload(
        &mut self,
        now: Installed,
        mcp_servers: &[orrery_mcp::ServerSpec],
        attach: bool,
    ) -> (Option<Registry>, Reloaded) {
        if self.stopped {
            return (None, Reloaded::default());
        }
        let extensions = &now.sources;
        let listed = |path: &PathBuf| extensions.iter().any(|s| &s.manifest_path == path);
        let (kept, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut self.installed)
            .into_iter()
            .partition(|(path, _, text)| {
                listed(path) && (!attach || std::fs::read(path).ok() == *text)
            });
        self.installed = kept;
        // A client (the screen in use), a hidden program and a declared-only
        // one are never started by a session: nothing to attach or report.
        let new: Vec<&ExtensionSource> = extensions
            .iter()
            .filter(|s| attach && !self.installed.iter().any(|(p, ..)| p == &s.manifest_path))
            .filter(|s| starts_in_a_session(&s.manifest_path))
            .collect();
        let mut done = Reloaded::default();
        // The same set: nothing to unload, load or reconnect.
        if gone.is_empty() && new.is_empty() && mcp_servers == self.inputs.1.as_slice() {
            return (None, done);
        }
        for (path, ext, _) in gone {
            if listed(&path) {
                done.reloaded.push(ext.to_string());
            } else {
                done.detached.push(ext.to_string());
            }
            self.providers.retain(|(by, _)| by != &ext);
            if let Err(e) = self
                .table
                .unload(&ext, orrery_host::unload::DEFAULT_GRACE)
                .await
            {
                tracing::warn!(target: "orrery.harness.build", %ext, error = %e, "could not unload a removed extension");
            }
        }
        let paths: Vec<PathBuf> = new.iter().map(|s| s.manifest_path.clone()).collect();
        if attach {
            // What starts now starts on what the person granted and wrote now. One that
            // stays keeps the settings its process was handed.
            self.granted = now.placements.granted;
            self.resident = now.placements.resident;
            self.params = now.params;
        }
        self.load_installed(new).await;
        for path in paths {
            match self.installed.iter().find(|(p, ..)| p == &path) {
                Some((_, ext, _)) if done.reloaded.contains(&ext.to_string()) => {}
                Some((_, ext, _)) => done.attached.push(ext.to_string()),
                None => done
                    .failed
                    .push(path.parent().and_then(|d| d.file_name()).map_or_else(
                        || path.display().to_string(),
                        |n| n.to_string_lossy().into_owned(),
                    )),
            }
        }
        self.inputs = (
            self.installed.iter().map(|(p, ..)| p.clone()).collect(),
            mcp_servers.to_vec(),
        );
        (Some(self.registry(mcp_servers).await), done)
    }
}

/// Whether a session starts the extension at `manifest`: not a client alone,
/// a hidden program or a declared-only one (`runtime = "none"`), which load no
/// guest. An unreadable manifest counts as one, so its failure is reported.
fn starts_in_a_session(manifest: &std::path::Path) -> bool {
    let Some(m) = std::fs::read_to_string(manifest).ok().and_then(|text| {
        ExtensionManifest::from_toml_str(&text, manifest.display().to_string()).ok()
    }) else {
        return true;
    };
    !(m.is_client_only()
        || m.is_program_only()
        || m.runtime == orrery_ext_api::RuntimeKind::Declared)
}

/// What a reload changed, by extension id: what `/extensions reload` reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reloaded {
    /// Loaded for the first time in this session.
    pub attached: Vec<String>,
    /// Updated on disk, so stopped and started again.
    pub reloaded: Vec<String>,
    /// Removed, so stopped.
    pub detached: Vec<String>,
    /// Listed but did not start: `orrery ext ps` says why.
    pub failed: Vec<String>,
}

/// What one extension is loaded under: its manifest's ask, put to the policy
/// engine.
///
/// One line, in one place, called from both load loops — the compiled-in bundle
/// and the installed set — because "what may this extension do" answered twice
/// is how a `native` bundle came to be privileged over a `node` one.
fn extension_grant(
    engine: &PolicyEngine,
    manifest: &ExtensionManifest,
    scope: &AgentScope,
    layer: Layer,
    granted: Option<&Vec<String>>,
) -> Grant {
    // What the person granted at install (`[extensions.<id>] granted`, read from
    // their own layers only, audit #7): nothing else is asked for. One of ours
    // (decision 0069 §5) has its declared `net` and `creds` granted, a deny still
    // wins (decision 0068 §2), unless an update asks for more than was granted.
    let (wants, keeps_name) =
        orrery_registry::granted_wants(&manifest.capabilities(), granted.map(Vec::as_slice));
    let grant_for =
        if keeps_name && orrery_config::layer::trusted_as_ours(layer, manifest.name.as_str()) {
            orrery_broker::grant_for_shipped
        } else {
            orrery_broker::grant_for
        };
    grant_for(engine, &manifest.name, &wants, Consent::Always, scope)
}

/// Put a load in the audit's `load` stream, not only in the in-memory ledger.
///
/// `orrery ledger --stream load` reads the stream; the table's ledger dies with
/// the process. Until this was here, a degrade the loader had decided was
/// visible to nothing a person could run — the same defect the skip path had
/// already been fixed for, one branch over.
fn record_load(audit: &orrery_audit::Audit, outcome: &LoadOutcome) {
    let (ext, status, problems) = match outcome {
        LoadOutcome::Ok { ext, .. } => (ext.clone(), "ok", Vec::new()),
        LoadOutcome::Degraded { ext, problems, .. } => (ext.clone(), "degraded", problems.clone()),
        LoadOutcome::Skipped { ext, reason } => {
            (ext.clone(), "skipped", vec![format!("{reason:?}")])
        }
        LoadOutcome::Failed { ext, message, .. } => (ext.clone(), "failed", vec![message.clone()]),
        _ => return,
    };
    audit.append(orrery_audit::AuditEvent::ExtensionLoad {
        ext,
        status: status.to_owned(),
        contributions: outcome
            .contributions()
            .iter()
            .map(|c| c.name.clone())
            .collect(),
        problems,
    });
}

/// Build the provider a [`ProviderChoice`] names.
///
/// `state_dir` is where the grant lives: what a provider's sign-in wrote. It is
/// a parameter rather than a constant because the state directory belongs to
/// `--state-dir`, and a provider reading a *different* store from the one the
/// login wrote to is the shape of defect this whole round is about.
///
/// The one place a choice becomes a `Provider`, so a composition root that
/// assembles its own config — `orrery-cli` does, because it wraps the provider
/// in a narrator before the kernel sees it — selects from exactly the same list
/// [`assemble`] does. Two matches on this enum is how a flag comes to reach
/// fewer providers than a config file.
///
/// # Errors
///
/// [`BuildError::NoProvider`] when nothing registered that id, and
/// [`BuildError::Provider`] when the provider itself declines.
pub fn provider_for(
    choice: &ProviderChoice,
    state_dir: &std::path::Path,
) -> Result<Arc<dyn Provider>, BuildError> {
    Ok(match choice {
        ProviderChoice::Custom(provider) => provider.clone(),
        ProviderChoice::Fixture { passes } => crate::features::fixture_provider(passes)?,
        ProviderChoice::Named { id, settings } => {
            crate::features::named_provider(id, settings, state_dir)?
        }
    })
}

/// The provider id a choice names, for one served from its own process.
fn served_kind(choice: &ProviderChoice) -> Option<String> {
    match choice {
        ProviderChoice::Named { id, settings } => {
            Some(crate::instance::Instance::split(id, settings).kind)
        }
        ProviderChoice::Fixture { passes } if !passes.is_empty() => Some("fixture".to_owned()),
        _ => None,
    }
}

/// The served def a choice names, when an installed extension serves it from
/// its own process (plan 39 P7, P9): what prices and windows are read from.
pub(crate) fn served_def<'a>(
    choice: &ProviderChoice,
    served: &'a [ProviderDef],
) -> Option<&'a ProviderDef> {
    let kind = served_kind(choice)?;
    served.iter().find(|d| d.id == kind)
}

/// The provider a choice names, when an installed extension serves it from its
/// own process (plan 39 P7). `None`: none does, and the linked one is used.
///
/// A `Fixture` choice reaches the shipped `fixture` process: see
/// [`fixture_passes`].
pub(crate) fn process_provider(
    choice: &ProviderChoice,
    served: &[ProviderDef],
    state_dir: &std::path::Path,
) -> Option<Result<Arc<dyn Provider>, BuildError>> {
    let (id, settings) = match choice {
        ProviderChoice::Named { id, settings } => (id.as_str(), settings.clone()),
        ProviderChoice::Fixture { passes } if !passes.is_empty() => {
            let def = served.iter().find(|d| d.id == "fixture")?;
            return Some(fixture_passes(def, passes));
        }
        _ => return None,
    };
    // A setup's name is as good as its kind (decision 0003): `[providers.<name>] kind = …`.
    let instance = crate::instance::Instance::split(id, &settings);
    let def = served.iter().find(|d| d.id == instance.kind)?;
    // The host holds its credentials (its `apiKey`, its grant, its variables)
    // and signs with them; the process's half reads through the broker.
    let ctx = orrery_ext_api::def::ProviderCtx::new(instance.store(def, state_dir));
    let mut settings = instance.settings.clone();
    // A fixture's `path` in the person's own config is theirs to name, wherever
    // it is, as on the command line: the host reads it (see `fixture_passes`).
    if def.id == "fixture"
        && settings.get("recorded").is_none()
        && let Some(path) = settings.get("path").map(std::path::PathBuf::from)
    {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                return Some(Err(BuildError::Provider {
                    message: format!("cannot read fixture `{}`: {e}", path.display()),
                }));
            }
        };
        let recorded =
            serde_json::to_string(&[(path.display().to_string(), text)]).unwrap_or_default();
        settings = settings.with("recorded", recorded);
    }
    let built = match (def.build)(&settings, &ctx) {
        Ok(built) => built,
        Err(e) => {
            return Some(Err(BuildError::Provider {
                message: e.to_string(),
            }));
        }
    };
    if instance.is_default() {
        return Some(Ok(built));
    }
    // A named setup answers to its own name, as a linked one does.
    Some(Ok(Arc::new(crate::instance::Named {
        name: instance.name,
        inner: built,
    })))
}

/// The shipped `fixture` process, one served provider per pass, the last
/// repeating. Each stream the person named is read here, by the host, and
/// handed over as `recorded`: a file named on the command line is the person's
/// to read, wherever it is. The sequence is the host's because the guest
/// rebuilds its provider from the settings on every stream.
fn fixture_passes(def: &ProviderDef, paths: &[PathBuf]) -> Result<Arc<dyn Provider>, BuildError> {
    let ctx =
        orrery_ext_api::def::ProviderCtx::new(Arc::new(orrery_ext_api::MemoryCredStore::default()));
    let mut passes = Vec::with_capacity(paths.len());
    for path in paths {
        let text = std::fs::read_to_string(path).map_err(|e| BuildError::Provider {
            message: format!("cannot read fixture `{}`: {e}", path.display()),
        })?;
        let recorded =
            serde_json::to_string(&[(path.display().to_string(), text)]).unwrap_or_default();
        let settings = ProviderSettings::new()
            .with("path", path.display().to_string())
            .with("recorded", recorded);
        passes.push(
            (def.build)(&settings, &ctx).map_err(|e| BuildError::Provider {
                message: e.to_string(),
            })?,
        );
    }
    Ok(Arc::new(Passes {
        passes,
        next: std::sync::atomic::AtomicUsize::new(0),
    }))
}

/// One provider per pass, the last repeating.
struct Passes {
    passes: Vec<Arc<dyn Provider>>,
    next: std::sync::atomic::AtomicUsize,
}

impl Provider for Passes {
    fn id(&self) -> &str {
        self.passes[0].id()
    }

    fn capabilities(&self) -> &orrery_provider::Capabilities {
        self.passes[0].capabilities()
    }

    fn stream(
        &self,
        req: orrery_provider::ModelRequest,
        cancel: tokio_util::sync::CancellationToken,
    ) -> futures_util::stream::BoxStream<
        'static,
        Result<orrery_provider::ModelEvent, orrery_provider::ProviderError>,
    > {
        let i = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.passes[i.min(self.passes.len() - 1)].stream(req, cancel)
    }

    fn counter(&self) -> Arc<dyn orrery_provider::TokenCounter> {
        self.passes[0].counter()
    }

    fn auth(&self) -> Arc<dyn orrery_provider::ProviderAuth> {
        self.passes[0].auth()
    }

    fn context_window(&self, model: &str) -> Option<u64> {
        self.passes[0].context_window(model)
    }
}

/// The per-call ceiling a profile has not overridden.
#[must_use]
pub fn default_tool_budget() -> ToolBudget {
    ToolBudget::new(orrery_kernel::DEFAULT_TOOL_TIMEOUT_MS, 1 << 20)
}

/// An extension's loop driver, as the kernel's.
struct DriverAdapter(Arc<dyn orrery_ext_api::offer::DriverHandler>);

#[async_trait::async_trait]
impl orrery_kernel::Driver for DriverAdapter {
    async fn after_task(&self, last: &str, tasks: u32) -> Option<orrery_proto::UserInput> {
        self.0
            .after_task(last, tasks)
            .await
            .map(orrery_proto::UserInput::text)
    }
}

/// Core's agent tree, as extensions reach it (decision 0009 section 2).
///
/// Core runs an agent (decision 0021): the extension that spawns it says what
/// it is — its system prompt, tools, grant, model. Core reads no agent file.
struct TreeFacade {
    agents: Arc<orrery_agents::Agents>,
    /// The session in use, to open a run on when none is going.
    conversation: Arc<parking_lot::RwLock<(SessionId, BranchId)>>,
    /// The main agent's scope: what an opened run's main agent holds.
    scope: AgentScope,
    /// The agent a run was opened for, when this facade opened one: the run
    /// ends when that agent's result is taken (decision 0021).
    opened: parking_lot::Mutex<Option<(String, Arc<orrery_kernel::Inbox>)>>,
    /// The tools this harness has (its registry in force), for an extension
    /// that names them to an agent it spawns (decision 0023).
    kernel: Arc<Kernel>,
    /// The session log: a run this facade opens is recorded like any run
    /// (decision 0028 §2), so a quit mid-way is continued.
    recorder: crate::resume::Recorder,
}

impl TreeFacade {
    /// An attached agent asked for by the main thread while no run is going
    /// — a person's `/code-reviewer …` — gets a run of its own, opened on
    /// the conversation in use: the main agent waits in it, as it would in
    /// any run, and the run ends when the result is taken.
    fn open_for_attached(
        &self,
        parent: &str,
        request: &orrery_ext_api::offer::SpawnRequest,
    ) -> Option<Arc<orrery_kernel::Inbox>> {
        if !request.attached || parent != orrery_agents::MAIN || self.agents.in_run() {
            return None;
        }
        let inbox = Arc::new(orrery_kernel::Inbox::new());
        let (session, _) = *self.conversation.read();
        self.agents.begin_run(
            session,
            self.scope.clone(),
            Arc::clone(&inbox),
            tokio_util::sync::CancellationToken::new(),
        );
        let run = format!(
            "{}{}",
            crate::resume::ATTACHED_RUN,
            orrery_proto::TurnId::new()
        );
        self.recorder.run_start(&run, &request.task);
        Some(inbox)
    }

    /// The run this facade opened for `id`, when it did, ends `stop`.
    fn end_opened(&self, id: &str, stop: &str) {
        let mine = {
            let mut opened = self.opened.lock();
            opened.take_if(|(of, _)| of == id)
        };
        if let Some((_, inbox)) = mine {
            self.end_attached(&inbox, stop);
        }
    }

    /// The run whose inbox this is ends `stop`: recorded, then ended. One a
    /// person started since is left alone.
    fn end_attached(&self, inbox: &Arc<orrery_kernel::Inbox>, stop: &str) {
        if let Some(run) = self
            .recorder
            .current_run()
            .filter(|r| r.starts_with(crate::resume::ATTACHED_RUN))
        {
            self.recorder.run_stop(&run, stop);
        }
        self.agents.end_main_run(inbox);
    }
}

/// A join in progress. Dropped before its report came (the call was cut or
/// stopped), the agent is its producer's again: the run opened for it ends
/// first, or the report would land in an inbox nobody reads.
struct Joining<'a> {
    tree: &'a TreeFacade,
    id: &'a str,
    answered: bool,
}

impl Drop for Joining<'_> {
    fn drop(&mut self) {
        if !self.answered {
            // `completed`, as any run whose agents go on: a quit carries them.
            self.tree.end_opened(self.id, "completed");
            self.tree.agents.leave(self.id);
        }
    }
}

#[async_trait::async_trait]
impl orrery_ext_api::offer::AgentsFacade for TreeFacade {
    async fn spawn(
        &self,
        parent: &str,
        mut request: orrery_ext_api::offer::SpawnRequest,
    ) -> Result<String, String> {
        // A context this build does not run is refused by name rather than
        // quietly run as something else (decision 0021).
        if !request.context.built() {
            return Err(format!(
                "context `{}` is not built; use fresh, fork or summary",
                request.context.as_str()
            ));
        }
        // `Summary` (decision 0026): a brief written with the extension's
        // prompt, or core's default when it gave none.
        let brief_prompt =
            (request.context == orrery_ext_api::offer::SpawnContext::Summary).then(|| {
                request
                    .brief_prompt
                    .take()
                    .unwrap_or_else(|| orrery_agents::DEFAULT_BRIEF_PROMPT.to_owned())
            });
        let opened = self.open_for_attached(parent, &request);
        let limits = match (request.max_depth, request.max_children) {
            (None, None) => None,
            (depth, children) => {
                let open = orrery_agents::AgentLimits::default();
                Some(orrery_agents::AgentLimits {
                    max_depth: depth.unwrap_or(open.max_depth),
                    max_children: children.unwrap_or(open.max_children),
                    ..open
                })
            }
        };
        let budget = request.budget_tokens.map(|t| orrery_proto::Budget {
            max_turns: 0,
            max_tokens: t,
            wall_clock_ms: 0,
            max_micro_usd: None,
        });
        // Attached: its report is kept for the caller's wait from the start,
        // whichever way it was asked for (decision 0021).
        let attached = request.attached;
        let spawned = orrery_agents::SPAWN_ATTACHED
            .scope(
                attached,
                self.agents.spawn(
                    parent,
                    orrery_agents::SpawnSpec {
                        task: request.task,
                        tools: request.tools,
                        grant: request.grant,
                        limits,
                        budget,
                        name: request.name,
                        model: request.model,
                        effort: request.effort,
                        system_prompt: request.system_prompt,
                        fresh: request.context != orrery_ext_api::offer::SpawnContext::Fork,
                        brief_prompt,
                        call_cap: orrery_ext_api::offer::SpawnCap {
                            max_turns: request.max_turns,
                            max_micro_usd: request.max_micro_usd,
                        },
                        config_cap: request.config_cap,
                        check_in: request.check_in_secs.map(std::time::Duration::from_secs),
                    },
                ),
            )
            .await
            .map_err(|e| e.to_string());
        if let Some(inbox) = opened {
            match &spawned {
                Ok(id) => *self.opened.lock() = Some((id.clone(), inbox)),
                Err(_) => self.end_attached(&inbox, "failed"),
            }
        }
        spawned
    }

    fn list(&self) -> Vec<orrery_proto::AgentInfo> {
        self.agents.list()
    }

    fn limit_exceeded(&self, key: &str, asked: u64, limit: u64) {
        self.agents.stop_run(orrery_proto::RunStop::LimitExceeded {
            key: key.to_owned(),
            asked,
            limit,
            usage: orrery_proto::Usage::default(),
        });
    }

    async fn spawn_as(
        &self,
        ext: &str,
        parent: &str,
        request: orrery_ext_api::offer::SpawnRequest,
    ) -> Result<String, String> {
        // Recorded as the extension's (decision 0014 §6): it is asked how to
        // close and resume what it spawned. A joined agent's report is kept
        // for the join from the start.
        let attached = request.attached;
        orrery_agents::SPAWN_OWNER
            .scope(
                ext.to_owned(),
                orrery_agents::SPAWN_ATTACHED.scope(attached, self.spawn(parent, request)),
            )
            .await
    }

    async fn join(&self, id: &str) -> Result<String, String> {
        let mut joining = Joining {
            tree: self,
            id,
            answered: false,
        };
        let result = self.agents.join(id).await;
        joining.answered = true;
        // The run opened for this agent ends with its result (decision 0021).
        self.end_opened(
            id,
            if result.is_ok() {
                "completed"
            } else {
                "failed"
            },
        );
        result
    }

    fn owner(&self, id: &str) -> Option<String> {
        self.agents.owner(id)
    }

    fn tools(&self) -> Vec<(String, String)> {
        self.kernel
            .registry()
            .entries()
            .map(|e| (e.r#ref.to_string(), e.spec.description.clone()))
            .collect()
    }

    async fn inspect(&self, id: &str, thread: bool) -> Result<serde_json::Value, String> {
        let look = self.agents.inspect(id, thread).await?;
        serde_json::to_value(look).map_err(|e| e.to_string())
    }

    fn message(&self, from: &str, id: &str, text: &str) -> Result<serde_json::Value, String> {
        self.agents
            .send(from, id, text, orrery_proto::MessageMode::Steer)
            .map(|d| {
                let mut sent = serde_json::json!({ "to": d.to, "mode": d.mode.as_str(), "asAsked": d.as_asked });
                if let Some(why) = d.resumed {
                    sent["resumed"] = why.into();
                }
                sent
            })
            .map_err(|e| e.to_string())
    }

    fn stop(&self, by: &str, id: &str) -> Result<(), String> {
        if self.agents.cancel_by(id, Some(by)) {
            Ok(())
        } else {
            Err(format!("no agent `{id}` in this run"))
        }
    }
}

/// The policy engine's gate, then every extension policy: an extension can
/// refuse what the engine allowed, never allow what it refused.
struct NarrowingGate {
    engine: Arc<EngineGate>,
    /// Told who makes each call, so a broker ask can name a sub-agent.
    origins: Arc<crate::broker::CallOrigins>,
    offers: Arc<orrery_ext_api::offer::ExtRegistry>,
}

#[async_trait::async_trait]
impl orrery_tools::PolicyCheck for NarrowingGate {
    fn check(
        &self,
        r#ref: &orrery_proto::ToolRef,
        input: &serde_json::Value,
        ctx: &orrery_tools::CallCtx,
    ) -> orrery_tools::PolicyDecision {
        let decided = self.engine.check(r#ref, input, ctx);
        self.narrowed(decided, r#ref, input, ctx)
    }

    async fn check_settled(
        &self,
        r#ref: &orrery_proto::ToolRef,
        input: &serde_json::Value,
        ctx: &orrery_tools::CallCtx,
    ) -> orrery_tools::PolicyDecision {
        self.origins.note_origin(
            ctx.call,
            crate::broker::Origin {
                subject: ctx.subject.clone(),
                scope: Some(ctx.scope.clone()),
                ext: Some(r#ref.ext.clone()),
            },
        );
        let decided =
            orrery_tools::PolicyCheck::check_settled(self.engine.as_ref(), r#ref, input, ctx).await;
        if !matches!(decided, orrery_tools::PolicyDecision::Allow) {
            return decided;
        }
        // Awaited: a process extension's policy hook is a call to it, with a
        // deadline, failing closed (decision 0067).
        let (subject, tool) = (ctx.subject.to_string(), r#ref.to_string());
        for (ext, policy) in self.offers.policies() {
            if let Some(reason) = policy
                .deny_async(&ctx.scope.agent, &subject, &tool, input)
                .await
            {
                return Self::refusal(&ext, &reason);
            }
        }
        orrery_tools::PolicyDecision::Allow
    }

    fn categorically_denies(
        &self,
        subject: &orrery_proto::Subject,
        r#ref: &orrery_proto::ToolRef,
    ) -> bool {
        orrery_tools::PolicyCheck::categorically_denies(self.engine.as_ref(), subject, r#ref)
    }
}

impl NarrowingGate {
    /// What an extension's policy says of a call the engine decided.
    fn narrowed(
        &self,
        decided: orrery_tools::PolicyDecision,
        r#ref: &orrery_proto::ToolRef,
        input: &serde_json::Value,
        ctx: &orrery_tools::CallCtx,
    ) -> orrery_tools::PolicyDecision {
        if !matches!(decided, orrery_tools::PolicyDecision::Allow) {
            return decided;
        }
        let subject = ctx.subject.to_string();
        let tool = r#ref.to_string();
        for (ext, policy) in self.offers.policies() {
            if let Some(reason) = policy.deny_for(&ctx.scope.agent, &subject, &tool, input) {
                return Self::refusal(&ext, &reason);
            }
        }
        orrery_tools::PolicyDecision::Allow
    }

    fn refusal(ext: &str, reason: &str) -> orrery_tools::PolicyDecision {
        orrery_tools::PolicyDecision::Deny {
            rule: orrery_proto::RuleId::new(),
            reason: format!("{reason} (policy of the `{ext}` extension)"),
        }
    }
}

/// An extension's router, as the agent tree's.
struct RouterAdapter(Arc<dyn orrery_ext_api::offer::RouterHandler>);

impl orrery_agents::Router for RouterAdapter {
    fn route(
        &self,
        envelope: &orrery_agents::Envelope,
        run: &orrery_agents::RunView,
    ) -> orrery_agents::Route {
        use orrery_ext_api::offer::RouteAnswer;
        match self.0.route(
            &envelope.from,
            &envelope.to,
            envelope.mode.as_str(),
            &envelope.text,
            &run.agents,
        ) {
            RouteAnswer::Deliver => orrery_agents::Route::Deliver,
            RouteAnswer::Queue => orrery_agents::Route::Queue,
            RouteAnswer::Redirect(to) => orrery_agents::Route::Redirect(to),
            RouteAnswer::Reject(reason) => orrery_agents::Route::Reject { reason },
        }
    }
}

/// Put the tools an extension registered at runtime (decision 0020) into the
/// registry, beside its manifest's.
fn register_offered(
    registry: &mut Registry,
    offers: &orrery_ext_api::offer::ExtRegistry,
    ext: &orrery_proto::ExtId,
    layer: Layer,
) {
    for (owner, def) in offers.tools() {
        if owner != ext.as_str() {
            continue;
        }
        let mut spec = orrery_tools::ToolSpec::new(&def.name)
            .described(&def.description)
            .with_schema(def.input_schema.clone())
            .atomic(def.atomic)
            .with_command(def.command.clone());
        if let Some(c) = def.ceiling {
            spec = spec.with_ceiling(orrery_tools::ToolBudget::new(
                c.wall_clock_ms,
                c.output_bytes,
            ));
        }
        registry.register(ext, layer, spec);
    }
}

/// Who a call's subject is, as the extension registry names callers.
fn caller_of(ctx: &orrery_tools::CallCtx) -> orrery_ext_api::offer::Caller {
    use orrery_ext_api::offer::Caller;
    match &ctx.subject {
        Subject::Person => Caller::Person,
        Subject::Client => Caller::Client,
        Subject::Ext(id) => Caller::Extension(id.to_string()),
        Subject::SubAgent(name) => Caller::Agent(name.clone()),
        _ => Caller::Agent(ctx.scope.agent.clone()),
    }
}

/// Runtime tools run their extension's handler; everything else goes on to
/// the host underneath. Reached only through the registry's dispatch, so
/// every call here has passed the checks.
struct OfferedTools {
    offers: Arc<orrery_ext_api::offer::ExtRegistry>,
    inner: Arc<dyn orrery_tools::ToolHost>,
}

#[async_trait::async_trait]
impl orrery_tools::ToolHost for OfferedTools {
    async fn call(
        &self,
        r#ref: &orrery_proto::ToolRef,
        input: serde_json::Value,
        ctx: &orrery_tools::CallCtx,
    ) -> Result<orrery_proto::Outcome, orrery_tools::ToolError> {
        if !self.offers.has_tool(r#ref.ext.as_str(), &r#ref.name) {
            return self.inner.call(r#ref, input, ctx).await;
        }
        Ok(
            match self
                .offers
                .run(&caller_of(ctx), r#ref.ext.as_str(), &r#ref.name, input)
                .await
            {
                Ok(value) => {
                    // A tool may give a client something to draw (decision
                    // 0021's result block) beside what the model reads.
                    let (value, surface) = orrery_ext_api::offer::split_surface(value);
                    orrery_proto::Outcome::Ok {
                        surface,
                        value: Some(value),
                    }
                }
                Err(e) => orrery_proto::Outcome::Failed {
                    code: "tool".to_owned(),
                    message: e.to_string(),
                },
            },
        )
    }
}

/// The extension registry's calls, dispatched through the tool registry as
/// their caller (decision 0020 §2).
struct RegistryDispatch {
    kernel: std::sync::Weak<Kernel>,
    scope: AgentScope,
    budget: ToolBudget,
}

#[async_trait::async_trait]
impl orrery_ext_api::offer::ToolDispatch for RegistryDispatch {
    async fn dispatch(
        &self,
        caller: &orrery_ext_api::offer::Caller,
        tool: &str,
        input: serde_json::Value,
    ) -> Result<serde_json::Value, orrery_ext_api::offer::CallError> {
        use orrery_ext_api::offer::{CallError, Caller};
        let r#ref: orrery_proto::ToolRef = tool.parse().map_err(|_| CallError::NoSuch {
            tool: tool.to_owned(),
            hint: "name a tool as `<extension>.<tool>`".to_owned(),
        })?;
        let subject = match caller {
            Caller::Person => Subject::Person,
            Caller::Client => Subject::Client,
            Caller::Extension(e) | Caller::Own(e) => {
                orrery_proto::ExtId::new(e.clone()).map_or(Subject::Agent, Subject::Ext)
            }
            Caller::Agent(a) if a != orrery_agents::MAIN => Subject::SubAgent(a.clone()),
            _ => Subject::Agent,
        };
        let ctx = orrery_tools::CallCtx::new(
            orrery_proto::CallId::new(),
            subject,
            self.scope.clone(),
            self.budget,
        );
        let Some(kernel) = self.kernel.upgrade() else {
            return Err(CallError::NoSuch {
                tool: tool.to_owned(),
                hint: "the session has ended".to_owned(),
            });
        };
        let registry = kernel.registry();
        match registry.dispatch(&r#ref, input, ctx).await {
            // A value and a surface travel back together, so a person's
            // command draws what the model's call would (decision 0021).
            Ok(orrery_proto::Outcome::Ok {
                value: Some(value),
                surface: Some(surface),
            }) => Ok(orrery_ext_api::offer::with_surface(value, &surface)),
            Ok(orrery_proto::Outcome::Ok { value, surface }) => Ok(value.unwrap_or_else(|| {
                surface.map_or(serde_json::Value::Null, |s| {
                    serde_json::to_value(s).unwrap_or_default()
                })
            })),
            Ok(orrery_proto::Outcome::Denied { reason, .. }) => Err(CallError::Denied(reason)),
            Ok(orrery_proto::Outcome::Failed { message, code }) if code == "invalid-input" => {
                Err(CallError::BadArgument {
                    field: "input".to_owned(),
                    message,
                })
            }
            Ok(orrery_proto::Outcome::Failed { message, .. }) => Err(CallError::Failed(message)),
            Ok(other) => Err(CallError::Failed(format!("{other:?}"))),
            Err(orrery_tools::ToolError::NoSuchTool { name }) => Err(CallError::NoSuch {
                tool: name,
                hint: "no such tool is registered".to_owned(),
            }),
            Err(e) => Err(CallError::Failed(e.to_string())),
        }
    }
}

/// How `orrery mcp login` reaches a server's authorization endpoints: the
/// broker a session would use, the network asked of the same rules.
///
/// # Errors
///
/// When the permission rules do not compile.
pub fn mcp_net_for(config: &ResolvedConfig) -> Result<orrery_mcp::NetAccess, BuildError> {
    let engine = engine_for(config)?;
    let mut local = LocalBroker::new(engine.ledger().clone()).with_audit(config.audit.clone());
    if let Some(transport) = crate::net::HttpTransport::installed() {
        local = local.with_transport(transport);
    }
    let scope = AgentScope {
        agent: "main".to_owned(),
        branch: BranchId::new(),
        tools: vec!["*".to_owned()],
        grant: Grant {
            capabilities: Vec::new(),
            consent: Consent::Always,
        },
    };
    Ok(crate::mcp::net_access(
        engine,
        Arc::new(local),
        scope,
        config.kernel.tool_budget,
    ))
}

#[cfg(test)]
mod reload_tests {
    use std::path::Path;

    /// `/extensions reload` neither starts nor reports the terminal client: it
    /// is the screen in use. A tools extension it does; an unreadable manifest
    /// too, so its failure is said.
    #[test]
    fn a_client_is_never_started_by_a_reload() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        assert!(!super::starts_in_a_session(
            &repo.join("clients/ratatui/orrery.toml")
        ));
        assert!(super::starts_in_a_session(
            &repo.join("extensions/crates/orrery-ext-git/orrery.toml")
        ));
        assert!(super::starts_in_a_session(Path::new("no/such/orrery.toml")));
    }
}

#[cfg(test)]
mod named_models_tests {
    use super::{ExtensionSource, named_models};

    /// `[requires] model` names the models an extension may call by name; a
    /// manifest that asks for none, or does not read, names none.
    #[test]
    fn each_manifest_names_its_own_models() {
        let dir = tempfile::tempdir().unwrap();
        let write = |id: &str, requires: &str| {
            let root = dir.path().join(id);
            std::fs::create_dir_all(&root).unwrap();
            let path = root.join("orrery.toml");
            std::fs::write(
                &path,
                format!(
                    "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n[extension]\nid = \"{id}\"\nversion = \"0.1.0\"\n\n\
                     [provides]\ntools = [\"t\"]\n\n[requires]\n{requires}\n"
                ),
            )
            .unwrap();
            ExtensionSource {
                manifest_path: path,
                root,
                layer: orrery_proto::Layer::User,
            }
        };
        let sources = [
            write(
                "judge",
                "model = [\"anthropic:claude-haiku\", \"openai:gpt-mini\"]",
            ),
            write("plain", "model = true"),
            write("broken", "model = 7"),
        ];
        let named = named_models(&sources);
        assert_eq!(
            named.get("judge").map(Vec::as_slice),
            Some(
                [
                    "anthropic:claude-haiku".to_owned(),
                    "openai:gpt-mini".to_owned()
                ]
                .as_slice()
            )
        );
        assert_eq!(named.len(), 1, "{named:?}");
    }
}

/// Every `VAR` a config value names as `"$VAR"`: the variables keys are read
/// from, which a spawned command must not inherit.
fn referenced_vars(value: &toml::Value) -> Vec<String> {
    match value {
        toml::Value::String(s) => orrery_config::profile::reference(s)
            .filter(|v| !v.is_empty())
            .map(|v| vec![v.to_owned()])
            .unwrap_or_default(),
        toml::Value::Array(items) => items.iter().flat_map(referenced_vars).collect(),
        toml::Value::Table(t) => t.values().flat_map(referenced_vars).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod referenced_vars_tests {
    #[test]
    fn every_dollar_reference_is_found_and_nothing_else() {
        let v: toml::Value = toml::from_str(
            "[providers.x]\napiKey = \"$X_KEY\"\nheaders = { Authorization = \"${AUTH}\" }\nmodel = \"m\"\n[a]\nlist = [\"$IN_LIST\", \"plain\"]\n",
        )
        .unwrap();
        let mut got = super::referenced_vars(&v);
        got.sort();
        assert_eq!(got, ["AUTH", "IN_LIST", "X_KEY"]);
    }
}

#[cfg(test)]
mod grant_record_tests {
    use super::*;

    /// Audit #7: the install's answers decide at load. One of ours gets its declared
    /// `net` with no record (as before) or with a record that holds it; not when an
    /// update asks for a host nobody granted; and a capability left out of the record is not granted.
    #[test]
    fn the_install_record_decides_what_a_load_grants() {
        let ws = tempfile::tempdir().unwrap();
        let rules = PolicyBuilder::new(ws.path())
            .layer_toml(
                DEFAULT_RULES,
                ws.path().join("orrery.toml"),
                Layer::Project,
                true,
            )
            .unwrap()
            .build()
            .unwrap();
        let engine = PolicyEngine::new(Arc::new(rules));
        let scope = AgentScope {
            agent: "main".to_owned(),
            branch: orrery_proto::BranchId::new(),
            tools: vec!["*".to_owned()],
            grant: Grant {
                capabilities: Vec::new(),
                consent: Consent::Always,
            },
        };
        let manifest = ExtensionManifest::from_toml_str(
            "api = \"orrery-ext/1\"\nruntime = \"native\"\n\n[extension]\nid = \"anthropic\"\nversion = \"1.0.0\"\n\n\
             [provides]\ntools = [\"t\"]\n\n[requires]\nnet = [\"api.anthropic.com\"]\ncreds = [\"anthropic\"]\n",
            "orrery.toml",
        )
        .unwrap();
        let net = |granted: Option<Vec<String>>| {
            extension_grant(&engine, &manifest, &scope, Layer::User, granted.as_ref())
                .capabilities
                .iter()
                .any(|c| c.aspect == orrery_proto::Aspect::Net)
        };
        let creds = |granted: Option<Vec<String>>| {
            extension_grant(&engine, &manifest, &scope, Layer::User, granted.as_ref())
                .capabilities
                .iter()
                .any(|c| c.aspect == orrery_proto::Aspect::Creds)
        };
        let list = |l: &[&str]| Some(l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert!(net(None), "no record: as declared");
        assert!(net(list(&["net(api.anthropic.com)", "creds(anthropic)"])));
        assert!(
            !net(list(&["net(api.other.com)", "creds(anthropic)"])),
            "an update asking for a new host"
        );
        assert!(
            !creds(list(&["net(api.anthropic.com)"])),
            "not granted at install"
        );
    }
}
