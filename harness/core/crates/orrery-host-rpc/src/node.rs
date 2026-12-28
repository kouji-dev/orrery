//! The host for extensions that are a child process: node, python, anything
//! that speaks the protocol.
//!
//! # The threat-model caveat (translation #13)
//!
//! A child process is a *real* boundary for file descriptors and for the host's
//! memory, and **not** a boundary for the operating system's opinion of who the
//! child is. A node extension runs with this process's OS privileges: it can
//! `require('fs')` and read whatever this user can read. The SDK's loader hook
//! strips `fs` and `child_process` from the isolate, which catches honest
//! mistakes and makes the brokered path the path of least resistance — it is
//! not a guarantee and must never be described as one. The wasm path (plan 14)
//! is the one with a real boundary.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use orrery_ext_api::manifest::Channel;
use orrery_ext_api::runtime::{LaunchCtx, RuntimeDef};
use orrery_ext_api::{
    BrokerFacade, CallCtx, DeniesEverything, ExtensionManifest, HostError, RuntimeKind, ToolDef,
};
use orrery_host::{ExtStatus, ExtensionHost, Health, LifeEvent, resident_of};
use orrery_jsonrpc::{Framing, RpcError};
use orrery_proto::{CancelReason, ContributionKind, ExtId, Grant, LoadOutcome, LoadStage, Outcome};
use parking_lot::RwLock;
use serde_json::Value;
use tokio::process::Command;
use tokio::sync::broadcast;

use crate::broker_bridge::BrokerBridge;
use crate::contain::Console;
use crate::protocol;
use crate::spawn::Guest;
use crate::supervisor::{
    CallError, Running, Start, StartFailed, Supervisor, SupervisorConfig, SupervisorState,
    SupervisorStatus,
};

/// How long a guest gets to answer `ext/load` before it is written off.
///
/// A guest that never answers is the failure mode a timeout exists for: there
/// is no reply, no error and no EOF, so nothing else would ever settle. Ten
/// seconds is long enough for a cold `node` start on a laptop with an
/// antivirus in the way, and short enough that a session still starts.
pub const LOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// How long past its wall clock a call's guest has to answer: the tool's own
/// timeout fires first and reports what ran; this only ends a guest that hangs.
pub const CALL_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// What one loaded guest is, from the host's side.
struct Loaded {
    /// The only way to its process (decision 0066 §2). Shared with its
    /// workflow engine and graders, which call through it too.
    sup: Arc<Supervisor>,
    /// What it offered at its first start, kept while it is parked.
    tools: Vec<ToolDef>,
    /// It serves a workflow engine; its runs in flight (plan 39 P8).
    workflow_engine: bool,
    runs: crate::workflow::WorkflowRuns,
    /// The graders it serves, and their gradings in flight (plan 39 P8).
    graders: Vec<protocol::GraderWire>,
    gradings: crate::grader::Gradings,
    /// The providers it serves (plan 39 P7).
    providers: Vec<protocol::ProviderWire>,
    disabled: Vec<String>,
    /// Its `[process] repeatable` tools: retried once after a crash.
    repeatable: Vec<String>,
    /// Its offers carry `subscribes`: started when a session opens, not on
    /// first use (decision 0074 §4).
    subscribes: bool,
}

/// The host for child-process extensions.
///
/// One host, one [`RuntimeDef`]. The host knows how to speak the protocol over
/// a pipe and nothing whatever about interpreters: what program to run is the
/// def's [`Launcher`](orrery_ext_api::runtime::Launcher), which is as reachable
/// for a stranger's runtime as for ours.
pub struct RpcHost {
    def: Arc<RuntimeDef>,
    framing: Framing,
    roots: RwLock<HashMap<ExtId, PathBuf>>,
    /// Shared with every start, so a later `set_broker` reaches a restart.
    broker: Arc<RwLock<Arc<dyn BrokerFacade>>>,
    loaded: RwLock<HashMap<ExtId, Arc<Loaded>>>,
    /// Where guests register state, actions and commands (decision 0010).
    offers: Arc<RwLock<Option<Arc<orrery_ext_api::offer::ExtRegistry>>>>,
    /// How each extension's supervisor behaves.
    supervision: SupervisorConfig,
    /// Where each guest keeps its own files: `<root>/<ext id>/` (decision 0066 §6).
    data_root: Option<PathBuf>,
    /// Where each guest's `ext/load` answer is kept by executable hash
    /// (decision 0066 §8). `None`: nothing is cached and every load starts it.
    offers_cache: Option<PathBuf>,
    /// The `tool/call`s in flight, so a guest's requests during one reach
    /// that call's broker and surface sink.
    calls: crate::broker_bridge::ActiveCalls,
    /// The provider streams in flight on every guest, fed by their
    /// `provider/event`s (plan 39 P7).
    provider_streams: crate::provider::ProviderStreams,
    /// Whether the extension at a root, of an id, is one of ours: it is
    /// granted the `net` and `creds` its manifest declares (decisions 0068
    /// §2, 0069 §5).
    ours: fn(&Path, &str) -> bool,
    /// Where calls run and the limits they run under, shared by every door.
    env: Arc<crate::runtime::HookEnv>,
    /// The timers its guests set, when the harness keeps them here.
    timers: Option<Arc<crate::supervisor::HostTimers>>,
    /// `[extensions.<id>] resident` from config, by id: overrides the manifest
    /// (decision 0089 §1). Read at each load.
    resident: RwLock<BTreeMap<String, bool>>,
    /// Crashes and unloads of every guest, to [`ExtensionHost::life_events`].
    events: broadcast::Sender<LifeEvent>,
}

/// How many life events a slow subscriber may fall behind by.
const EVENTS_BUFFER: usize = 64;

/// How many declared subscribers start at once (decision 0074 §4).
pub const SUBSCRIBER_STARTS: usize = 4;

impl std::fmt::Debug for RpcHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RpcHost")
            .field("runtime", &self.def.id)
            .field("loaded", &self.loaded.read().len())
            .finish_non_exhaustive()
    }
}

impl RpcHost {
    /// A host for one registered runtime.
    ///
    /// This is the whole door. A first-party runtime and a third-party one are
    /// the same call with a different [`RuntimeDef`].
    #[must_use]
    pub fn with(def: Arc<RuntimeDef>) -> Self {
        Self {
            def,
            framing: Framing::ContentLength,
            roots: RwLock::new(HashMap::new()),
            broker: Arc::new(RwLock::new(Arc::new(DeniesEverything))),
            loaded: RwLock::new(HashMap::new()),
            offers: Arc::new(RwLock::new(None)),
            supervision: SupervisorConfig::default(),
            data_root: None,
            offers_cache: None,
            calls: crate::broker_bridge::ActiveCalls::default(),
            provider_streams: crate::provider::ProviderStreams::new(),
            ours: |_, _| false,
            env: Arc::default(),
            timers: None,
            resident: RwLock::new(BTreeMap::new()),
            events: broadcast::channel(EVENTS_BUFFER).0,
        }
    }

    /// The `[extensions.<id>] resident` settings from config (decision 0089
    /// §1). A guest loaded after this call takes them; one already up keeps
    /// the setting it loaded with.
    pub fn set_resident(&self, overrides: BTreeMap<String, bool>) {
        *self.resident.write() = overrides;
    }

    /// Keep its guests' timers in `timers`, which the harness also gives the
    /// registry (`ExtRegistry::set_timers`). One may serve every host.
    #[must_use]
    pub fn with_timers(mut self, timers: Arc<crate::supervisor::HostTimers>) -> Self {
        self.timers = Some(timers);
        self
    }

    /// Where every host → guest call runs, from the calling agent (decision
    /// 0074): `tool/call`, `policy/check`, `router/route` and every hook
    /// whose trait carries no `at` read it.
    pub fn set_at(&self, at: crate::runtime::AtSource) {
        self.env.set_at(at);
    }

    /// The `[limits]` its guests run under (decision 0077): deadlines read
    /// on every call; `inFlight` applied to every loaded guest now and to
    /// each later one.
    pub fn set_limits(&self, limits: crate::runtime::ExtLimits) {
        let cap = limits.in_flight;
        self.env.set_limits(limits);
        for l in self.loaded.read().values() {
            l.sup.set_max_in_flight(cap);
        }
    }

    /// The limits in force: what the harness's remote stage reads for
    /// `limits.phaseMs`.
    #[must_use]
    pub fn limits(&self) -> crate::runtime::ExtLimits {
        self.env.limits()
    }

    /// Start every loaded extension whose offers declare `subscribes`,
    /// [`SUBSCRIBER_STARTS`] at a time (decision 0074 §4). The harness calls
    /// it when a session opens, after the client's first draw. One that
    /// fails is logged and named in the answer; the rest still start.
    pub async fn start_declared_subscribers(&self) -> Vec<(ExtId, String)> {
        use futures_util::StreamExt as _;
        let sups: Vec<(ExtId, Arc<Supervisor>)> = self
            .loaded
            .read()
            .iter()
            .filter(|(_, l)| l.subscribes)
            .map(|(e, l)| (e.clone(), l.sup.clone()))
            .collect();
        futures_util::stream::iter(sups)
            .map(|(ext, sup)| async move { sup.start().await.err().map(|f| (ext, f.message)) })
            .buffer_unordered(SUBSCRIBER_STARTS)
            .filter_map(|failed| async move { failed })
            .inspect(|(ext, why)| {
                tracing::warn!(target: "orrery.host.rpc", ext = %ext, why, "a subscriber did not start with the session");
            })
            .collect()
            .await
    }

    /// Which extensions are ours (`orrery_config::layer::trusted_at`): their
    /// declared `net` and `creds` are granted unless a rule denies them
    /// (decisions 0068 §2, 0069 §5).
    #[must_use]
    pub fn with_ours(mut self, ours: fn(&Path, &str) -> bool) -> Self {
        self.ours = ours;
        self
    }

    /// Give each guest a data folder of its own under `root`, made on load and
    /// named in `ext/load`. Unless [`with_offers_cache`](Self::with_offers_cache)
    /// said otherwise, what guests offer is cached beside it: `root` is
    /// `~/.orrery/data`, the cache `~/.orrery/cache/offers`.
    #[must_use]
    pub fn with_data_root(mut self, root: PathBuf) -> Self {
        if self.offers_cache.is_none() {
            self.offers_cache = root.parent().map(|home| home.join("cache").join("offers"));
        }
        self.data_root = Some(root);
        self
    }

    /// Keep each guest's `ext/load` answer in `dir`, keyed by its executable's
    /// hash, so a later load registers from it without starting the guest
    /// (decision 0066 §8).
    #[must_use]
    pub fn with_offers_cache(mut self, dir: PathBuf) -> Self {
        self.offers_cache = Some(dir);
        self
    }

    /// Tell a loaded guest its configuration changed (`config/changed`). A guest
    /// that is not loaded gets its configuration at its next load instead.
    pub fn notify_config(&self, ext: &ExtId, config: Value) {
        let loaded = self.loaded.read().get(ext).cloned();
        if let Some(loaded) = loaded {
            loaded.sup.notify(
                protocol::CONFIG_CHANGED,
                serde_json::json!({ "config": config }),
            );
        }
    }

    /// Tell `ext` something (`ui/event`, decision 0092 §3), starting it first
    /// if it is parked. `false` when this host has not loaded it.
    pub fn notify_ext(&self, ext: &ExtId, method: &str, params: Value) -> bool {
        let loaded = self.loaded.read().get(ext).cloned();
        loaded.map(|l| l.sup.wake(method, params)).is_some()
    }

    /// Register what each guest offers here, and answer its `state/*` calls
    /// from it.
    pub fn set_offers(&self, offers: Arc<orrery_ext_api::offer::ExtRegistry>) {
        *self.offers.write() = Some(offers);
    }

    /// A host for `node` extensions.
    ///
    /// A thin shim over [`first_party::node`](crate::first_party::node), so
    /// `runtime = "node"` resolves through the same path a stranger's runtime
    /// does. It launches `node <root>/index.mjs` and vendors nothing:
    /// [`first_party::node_sdk`](crate::first_party::node_sdk) is the def that
    /// writes `@getorrery/ext` beside an extension.
    #[must_use]
    pub fn node() -> Self {
        Self::with(Arc::new(crate::first_party::node()))
    }

    /// A host for `python` extensions.
    #[must_use]
    pub fn python() -> Self {
        Self::with(Arc::new(crate::first_party::python()))
    }

    /// A host for any other child process that speaks the protocol.
    #[must_use]
    pub fn process() -> Self {
        Self::with(Arc::new(crate::first_party::process()))
    }

    /// A host for one of the runtimes this crate knows by name.
    ///
    /// **Compatibility only, and on its way out.** It is the last place a
    /// [`RuntimeKind`] is turned into an implementation without a registry
    /// being asked, which is exactly what task D removes; a
    /// [`RuntimeKind::Custom`] gets a host that refuses at
    /// [`LoadStage::Resolve`] with the name it could not resolve. The caller
    /// that still needs it is `orrery-harness`'s `features::host_for`, and it
    /// goes when that resolves through the runtime registry.
    #[must_use]
    pub fn for_runtime(runtime: RuntimeKind) -> Self {
        match runtime {
            RuntimeKind::Node => Self::node(),
            RuntimeKind::Python => Self::python(),
            other => Self::with(Arc::new(RuntimeDef::new(
                other.clone(),
                other.to_string(),
                Arc::new(crate::first_party::NeedsProcessTable),
            ))),
        }
    }

    /// Where an extension's files are. Its `[process]` command is relative to
    /// this, and so is the default entry point.
    /// Where an extension's files are, and where `@getorrery/ext` is put so the
    /// guest can import it.
    ///
    /// Whatever a guest has to be able to import travels in this binary,
    /// because there is nowhere else it could come from: the default build
    /// makes no network request, so `npm install` is not available, and an
    /// installed extension is a copied directory with no `node_modules` of its
    /// own. Without this, `orrery install ./node-hello` produced an extension
    /// whose first turn died with `ERR_MODULE_NOT_FOUND`.
    ///
    /// *Which* files those are is the runtime's business, not the host's:
    /// this calls [`Launcher::vendor`](orrery_ext_api::runtime::Launcher::vendor)
    /// and does not know what it wrote.
    ///
    /// A directory that will not take the files is **not** fatal here: the load
    /// goes on and the guest fails with node's own message, which names the
    /// specifier it could not resolve. Failing the install instead would make a
    /// read-only extension directory unloadable for reasons unrelated to the
    /// extension.
    pub fn install(&self, ext: &ExtId, root: impl Into<PathBuf>) {
        let root = root.into();
        if let Err(e) = self.def.launch.vendor(&root) {
            tracing::warn!(
                target: "orrery.host.rpc",
                ext = %ext,
                root = %root.display(),
                runtime = %self.def.id,
                error = %e,
                "could not vendor the runtime's files beside the extension"
            );
        }
        self.roots.write().insert(ext.clone(), root);
    }

    /// Give guests a broker to call back into. Until this is set they are
    /// denied everything, which is the direction a missing broker must fail in.
    pub fn set_broker(&self, broker: Arc<dyn BrokerFacade>) {
        *self.broker.write() = broker;
    }

    /// What a guest last complained about, for a report a person will read.
    #[must_use]
    pub fn stderr_tail(&self, ext: &ExtId) -> Option<String> {
        self.loaded
            .read()
            .get(ext)
            .and_then(|l| l.sup.stderr_tail())
    }

    /// Supervise each extension this way: idle parking, heartbeat, crash
    /// limits (decision 0066 §2).
    #[must_use]
    pub fn with_supervision(mut self, config: SupervisorConfig) -> Self {
        self.supervision = config;
        self
    }

    /// Every loaded extension's process: state, pid, uptime, restarts.
    #[must_use]
    pub fn status(&self) -> Vec<SupervisorStatus> {
        self.loaded
            .read()
            .values()
            .map(|l| l.sup.status())
            .collect()
    }

    /// Stop an extension's process, forget its crashes, and start it again,
    /// so a broken one is reachable and what it placed is live (`/ext
    /// restart`, decision 0089). `None` when it is not loaded; `Some(Err)`
    /// with why when it did not come back up.
    pub async fn restart(&self, ext: &ExtId) -> Option<Result<(), String>> {
        let loaded = self.loaded.read().get(ext).cloned()?;
        loaded.sup.restart().await;
        Some(loaded.sup.start().await.map(|_| ()).map_err(|f| f.message))
    }

    /// Where an extension's files are.
    fn root(&self, manifest: &ExtensionManifest) -> Result<PathBuf, String> {
        self.roots
            .read()
            .get(&manifest.name)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "`{}` is a `{}` extension and the host does not know where its \
                     files are — call `RpcHost::install` first",
                    manifest.name, manifest.runtime
                )
            })
    }
}

/// The command that starts this extension, made afresh for every start.
fn argv(def: &RuntimeDef, root: &Path, manifest: &ExtensionManifest) -> Result<Command, String> {
    {
        let root = root.to_path_buf();
        let command = match &manifest.process {
            Some(spec) => {
                let program = if spec.command.starts_with("./") || spec.command.starts_with(".\\") {
                    root.join(&spec.command).to_string_lossy().into_owned()
                } else {
                    spec.command.clone()
                };
                let mut command = orrery_ext_api::proc::tokio_command(program);
                orrery_ext_api::proc::guest_env(&mut command, false);
                command.args(&spec.args);
                for (key, value) in &spec.env {
                    command.env(key, value);
                }
                command.current_dir(&root);
                command
            }
            // No `[process]`: the runtime says how it starts. Which runtime
            // that is came from a registry, so there is no arm here to be
            // missing one.
            None => {
                let launch = def
                    .launch
                    .launch(LaunchCtx::new(&manifest.name, &root, manifest))?;
                let mut command = orrery_ext_api::proc::tokio_command(&launch.program);
                orrery_ext_api::proc::guest_env(&mut command, false);
                command.args(&launch.args);
                for (key, value) in &launch.env {
                    command.env(key, value);
                }
                command.current_dir(launch.cwd.as_deref().unwrap_or(root.as_path()));
                command
            }
        };
        Ok(command)
    }
}

impl RpcHost {
    fn forget_timers(&self, ext: &ExtId) {
        if let Some(timers) = &self.timers {
            timers.detach(ext.as_str());
        }
    }

    /// The folder a guest keeps its own files in, created now. `None` when this
    /// host has no data root or the folder cannot be made: the guest is then
    /// told there is none, and says so if it needs one.
    fn data_dir_for(&self, ext: &ExtId) -> Option<String> {
        let dir = self.data_root.as_ref()?.join(ext.as_str());
        match std::fs::create_dir_all(&dir) {
            Ok(()) => Some(dir.to_string_lossy().into_owned()),
            Err(e) => {
                tracing::warn!(
                    target: "orrery.host.rpc",
                    ext = %ext,
                    dir = %dir.display(),
                    error = %e,
                    "could not create the extension's data folder"
                );
                None
            }
        }
    }

    /// How the supervisor starts this extension, every time: spawn, connect,
    /// `ext/load` with its configuration as it is now.
    fn starter(
        &self,
        manifest: Arc<ExtensionManifest>,
        root: PathBuf,
        data_dir: Option<String>,
        runs: crate::workflow::WorkflowRuns,
        gradings: crate::grader::Gradings,
        door: crate::runtime::Door,
    ) -> Start {
        let (def, framing, broker, offers, calls) = (
            self.def.clone(),
            self.framing,
            self.broker.clone(),
            self.offers.clone(),
            self.calls.clone(),
        );
        // A `[process]` table owns its argv and says its channel (absent:
        // stdio); without one the runtime that starts it does.
        let channel = manifest
            .process
            .as_ref()
            .map_or(def.channel, |spec| spec.channel);
        let streams = self.provider_streams.clone();
        let shipped = (self.ours)(&root, manifest.name.as_str());
        Arc::new(move |activity| {
            let streams = streams.clone();
            let (def, manifest, root, data_dir, broker, offers, calls) = (
                def.clone(),
                manifest.clone(),
                root.clone(),
                data_dir.clone(),
                broker.clone(),
                offers.clone(),
                calls.clone(),
            );
            let (runs, gradings, door) = (runs.clone(), gradings.clone(), door.clone());
            Box::pin(async move {
                let ext = manifest.name.clone();
                let command = argv(&def, &root, &manifest).map_err(|message| StartFailed {
                    stage: LoadStage::Resolve,
                    message,
                })?;
                let offers = offers.read().clone();
                // What this run registers after `ext/load`, disposed when it ends.
                let registrations = crate::runtime::Registrations::new();
                let bridge = Arc::new(
                    BrokerBridge::new(ext.clone(), {
                        // Its `ext:<id>` denies hold outside its tool calls too.
                        let host = broker.read().clone();
                        host.for_ext(&ext).unwrap_or(host)
                    })
                    .with_manifest(manifest.clone())
                    .with_offers(offers.clone())
                    .with_calls(calls)
                    .with_workflow_runs(runs)
                    .with_gradings(gradings)
                    .with_provider_streams(streams.clone())
                    .with_shipped(shipped)
                    .with_runtime(door, registrations.clone()),
                );
                let handler = activity.wrap(bridge.clone());
                // Ours start their children with no console, so need none
                // themselves; anyone else's might open a window without one.
                let console = if shipped && manifest.runtime == RuntimeKind::Process {
                    Console::Detached
                } else {
                    Console::Hidden
                };
                let spawned = match channel {
                    Channel::Stdio => Guest::start(command, framing, handler, console),
                    Channel::Pipe => {
                        Guest::start_pipe(command, framing, handler, LOAD_TIMEOUT, console).await
                    }
                };
                let guest = Arc::new(spawned.map_err(|e| StartFailed {
                    stage: LoadStage::Link,
                    message: e.to_string(),
                })?);
                activity.set_stderr(guest.stderr.clone());
                bridge.set_peer(guest.peer.clone());
                // Once nothing more can arrive from it, its model streams end
                // instead of waiting for events that will never come.
                let (drained, ending) = (guest.peer.drained(), ext.clone());
                tokio::spawn(async move {
                    drained.await;
                    streams.end(&ending);
                });

                // The guest tells us what it actually has. The manifest said
                // what it promised; the difference is the ledger's business.
                let params = protocol::LoadParams {
                    config: offers
                        .as_ref()
                        .map_or_else(|| serde_json::json!({}), |o| o.config_of(ext.as_str())),
                    data_dir,
                    declared: offers.as_ref().is_none_or(|o| o.is_declared(ext.as_str())),
                };
                let params = serde_json::to_value(params).expect("LoadParams is plain JSON");
                let cancel = tokio_util::sync::CancellationToken::new();
                let load = guest
                    .peer
                    .call(protocol::LOAD, params, &cancel)
                    .await
                    .map_err(|e| StartFailed {
                        stage: LoadStage::Activate,
                        message: format!("{e}; stderr: {}", guest.stderr_tail()),
                    })?;
                let watching = Arc::downgrade(&bridge);
                let guarding = Arc::downgrade(&registrations);
                Ok(Running {
                    conn: Arc::new(guest.peer.clone()),
                    guest: Some(guest),
                    load,
                    holds: Some(Arc::new(move || {
                        watching.upgrade().is_some_and(|b| b.holds_open())
                            || guarding.upgrade().is_some_and(|r| r.guards())
                    })),
                    ended: Some(Box::new(move || registrations.clear())),
                })
            })
        })
    }
}

#[async_trait]
impl ExtensionHost for RpcHost {
    fn runtime(&self) -> RuntimeKind {
        self.def.id.clone()
    }

    async fn load(&self, manifest: Arc<ExtensionManifest>, grant: Grant) -> LoadOutcome {
        let started = Instant::now();
        let ext = manifest.name.clone();

        let root = match self.root(&manifest) {
            Ok(root) => root,
            Err(message) => {
                return LoadOutcome::Failed {
                    ext,
                    stage: LoadStage::Resolve,
                    message,
                };
            }
        };
        let data_dir = self.data_dir_for(&ext);
        // What `ext/load` is handed, as the starter sends it: the answer depends on it.
        let offers = self.offers.read().clone();
        let config = offers
            .as_ref()
            .map_or_else(|| serde_json::json!({}), |o| o.config_of(ext.as_str()));
        let declared = offers.as_ref().is_none_or(|o| o.is_declared(ext.as_str()));
        // What starts it, hashed: the key its cached `ext/load` answer is under.
        let cache = self
            .offers_cache
            .as_ref()
            .filter(|_| manifest.process.as_ref().is_none_or(|p| p.cache_offers))
            .and_then(|dir| {
                argv(&self.def, &root, &manifest).ok().map(|command| {
                    let hash =
                        crate::offers_cache::fingerprint(&command, &root, dir, &config, declared);
                    (dir.clone(), hash)
                })
            });
        let (runs, gradings) = (
            crate::workflow::WorkflowRuns::new(),
            crate::grader::Gradings::new(),
        );
        let door = crate::runtime::Door::sharing(self.env.clone());
        // A resident guest is never parked (decision 0089 §1).
        let mut supervision = self.supervision.clone();
        if resident_of(ext.as_str(), manifest.resident, &self.resident.read()) {
            supervision.idle_after = None;
        }
        let sup = Arc::new(Supervisor::spawn(
            ext.clone(),
            self.starter(
                manifest.clone(),
                root,
                data_dir,
                runs.clone(),
                gradings.clone(),
                door.clone(),
            ),
            supervision,
        ));
        sup.report_to(self.events.clone());
        door.open(&(sup.clone() as Arc<dyn crate::workflow::GuestCalls>));
        sup.set_max_in_flight(self.env.limits().in_flight);
        if let Some(timers) = &self.timers {
            timers.attach(ext.as_str(), &sup);
        }
        // Known already: register from the cache and leave the start to the
        // first call. Unknown or stale: start it once and keep what it said.
        let cached = cache
            .as_ref()
            .filter(|_| self.supervision.lazy)
            .and_then(|(dir, hash)| crate::offers_cache::read(dir, &ext, hash));
        let fresh = cached.is_none();
        let raw = match cached {
            Some(reply) => reply,
            None => match sup.start().await {
                Ok(reply) => reply,
                Err(StartFailed { stage, message }) => {
                    self.forget_timers(&ext);
                    sup.shutdown().await;
                    return LoadOutcome::Failed {
                        ext,
                        stage,
                        message,
                    };
                }
            },
        };
        let reply: protocol::LoadReply = match serde_json::from_value(raw.clone()) {
            Ok(reply) => {
                if fresh && let Some((dir, hash)) = &cache {
                    crate::offers_cache::write(dir, &ext, hash, &raw);
                }
                reply
            }
            Err(e) => {
                self.forget_timers(&ext);
                sup.shutdown().await;
                return LoadOutcome::Failed {
                    ext,
                    stage: LoadStage::Activate,
                    message: format!(
                        "the guest answered `{LOAD}` with something unusable: {e}",
                        LOAD = protocol::LOAD
                    ),
                };
            }
        };

        let offered = reply.offers;
        // A declared placement is filled by its extension (decision 0088 §5), so
        // it starts with the session like a subscriber, never on first use.
        let subscribes = !offered.subscribes.is_empty() || !manifest.provides.placements.is_empty();
        let (workflow_engine, graders) = (reply.workflow_engine, reply.graders);
        let providers = reply.providers;
        let mut tools: Vec<ToolDef> = reply
            .tools
            .into_iter()
            .map(protocol::ToolWire::into_def)
            .collect();
        let mut problems = reply.problems;
        // A command that cannot work is dropped, and said (decision 0020):
        // the tool itself still loads.
        for tool in &mut tools {
            if let Err(e) = tool.check_command() {
                problems.push(e);
                tool.command = None;
            }
        }
        if let Some(offers) = self.offers.read().clone() {
            let mut offered = offered;
            let may = manifest
                .capabilities()
                .iter()
                .any(|c| c.aspect == orrery_proto::Aspect::Intercept);
            problems.extend(crate::runtime::withhold_intercept(&ext, &mut offered, may));
            problems.extend(register_offers(&offers, &ext, offered, &door));
        }

        for promised in &manifest.provides.tools {
            if !tools.iter().any(|t| &t.name == promised) {
                problems.push(format!(
                    "the manifest promises tool `{promised}`, and the extension does \
                     not contribute it"
                ));
            }
        }

        let (disabled, ungranted) = orrery_host::host::disabled_by_grant(&tools, &grant);
        problems.extend(ungranted);

        let live: Vec<String> = tools
            .iter()
            .filter(|t| !disabled.contains(&t.name))
            .map(|t| t.name.clone())
            .collect();
        let contributions: Vec<orrery_proto::Contribution> = manifest
            .contributions()
            .into_iter()
            .filter(|c| c.kind != ContributionKind::Tool || live.contains(&c.name))
            .collect();

        self.loaded.write().insert(
            ext.clone(),
            Arc::new(Loaded {
                sup,
                tools,
                workflow_engine,
                runs,
                graders,
                gradings,
                providers,
                disabled,
                repeatable: manifest
                    .process
                    .as_ref()
                    .map(|p| p.repeatable.clone())
                    .unwrap_or_default(),
                subscribes,
            }),
        );

        let ms = started.elapsed().as_millis() as u64;
        if problems.is_empty() {
            LoadOutcome::Ok {
                ext,
                contributions,
                ms,
            }
        } else {
            LoadOutcome::Degraded {
                ext,
                contributions,
                ms,
                problems,
            }
        }
    }

    fn tools(&self, ext: &ExtId) -> Vec<ToolDef> {
        self.loaded
            .read()
            .get(ext)
            .map(|l| l.tools.clone())
            .unwrap_or_default()
    }

    fn disabled(&self, ext: &ExtId) -> Vec<String> {
        self.loaded
            .read()
            .get(ext)
            .map(|l| l.disabled.clone())
            .unwrap_or_default()
    }

    async fn call(
        &self,
        ext: &ExtId,
        tool: &str,
        input: Value,
        ctx: CallCtx,
    ) -> Result<Outcome, HostError> {
        let loaded = self.loaded.read().get(ext).cloned();
        let Some(loaded) = loaded else {
            return Err(HostError::NotLoaded { ext: ext.clone() });
        };

        // The call's own ceiling, enforced here: a guest that neither answers
        // nor dies must not hold a turn open forever. It covers a start, too.
        // A `timeout_ms` input lengthens it as it lengthens the tool's own
        // wall clock (decision 0032 §3), and the guest gets a grace to answer
        // once that clock has cut its child: the deadline is a backstop, never
        // the first to fire.
        let asked = input.get("timeout_ms").and_then(Value::as_u64).unwrap_or(0);
        let deadline = std::time::Duration::from_millis(ctx.budget.wall_clock_ms.max(asked).max(1))
            + CALL_GRACE;
        let params = protocol::CallParams {
            call: ctx.call.to_string(),
            tool: tool.to_owned(),
            input,
            budget: protocol::CeilingWire {
                wall_clock_ms: ctx.budget.wall_clock_ms,
                output_bytes: ctx.budget.output_bytes,
                memory_bytes: ctx.budget.memory_bytes,
                result_bytes: ctx.budget.result_bytes,
            },
            caller: ctx.caller.clone(),
            at: ctx
                .agent
                .as_deref()
                .and_then(|agent| self.env.at(agent))
                .map(|at| at.in_call(ctx.call)),
        };
        let params = serde_json::to_value(params).map_err(|e| HostError::Transport {
            ext: ext.clone(),
            message: e.to_string(),
        })?;

        let entered = self.calls.enter(ext, &ctx);
        // A copy only for a call that may be made twice: the input can be large.
        let again = loaded
            .repeatable
            .iter()
            .any(|t| t == tool)
            .then(|| params.clone());
        let answered = tokio::time::timeout(deadline, async {
            let first = loaded.sup.call(protocol::CALL, params, &ctx.cancel).await;
            match (first, again) {
                // Cut short by a crash, and safe to make again: once, on the
                // restarted process (decision 0066 §2).
                (Err(CallError::Rpc(RpcError::Closed)), Some(params)) => {
                    loaded.sup.call(protocol::CALL, params, &ctx.cancel).await
                }
                (other, _) => other,
            }
        })
        .await;
        let Ok(answered) = answered else {
            return Ok(Outcome::Cancelled {
                reason: CancelReason::Timeout,
            });
        };

        match answered {
            Ok(value) => {
                let reply: protocol::CallReply =
                    serde_json::from_value(value).map_err(|e| HostError::Misbehaved {
                        ext: ext.clone(),
                        message: format!("its answer is not an outcome: {e}"),
                    })?;
                let mut outcome = reply.outcome;
                // The result names the surface the call drew while it ran, so
                // a client draws the two as one, as `SurfaceSink::emit` makes
                // an in-process tool's do.
                if let Outcome::Ok {
                    surface: Some(surface),
                    ..
                } = &mut outcome
                    && surface.id.is_none()
                {
                    surface.id = entered.shown();
                }
                Ok(outcome)
            }
            // One call cancelled. The connection, and everything else on it,
            // carries on.
            Err(CallError::Rpc(RpcError::Cancelled)) => Ok(Outcome::Cancelled {
                reason: CancelReason::User,
            }),
            // The child is gone. `Transport` is the shape the table turns into
            // a failed call; the supervisor restarts it on the next one.
            Err(CallError::Rpc(RpcError::Closed)) => Err(HostError::Transport {
                ext: ext.clone(),
                message: format!(
                    "the extension's process exited during the call; stderr: {}",
                    loaded.sup.stderr_tail().unwrap_or_default()
                ),
            }),
            // Not started, timed out starting, or broken: named in the message.
            Err(e) => Err(HostError::Transport {
                ext: ext.clone(),
                message: e.to_string(),
            }),
        }
    }

    async fn unload(&self, ext: &ExtId) -> Result<(), HostError> {
        if let Some(offers) = self.offers.read().clone() {
            offers.unload(ext.as_str());
        }
        let loaded = self.loaded.write().remove(ext);
        if let Some(timers) = &self.timers {
            timers.detach(ext.as_str());
        }
        if let Some(loaded) = loaded {
            let _ = self.events.send(LifeEvent::Unloaded { ext: ext.clone() });
            // Asked nicely, briefly; a guest that will not go is killed with
            // its whole tree.
            loaded.sup.shutdown().await;
        }
        Ok(())
    }

    fn life_events(&self) -> Option<broadcast::Receiver<LifeEvent>> {
        Some(self.events.subscribe())
    }

    fn health(&self, ext: &ExtId) -> Option<Health> {
        let loaded = self.loaded.read().get(ext).cloned()?;
        let status = loaded.sup.status();
        let why = status.last_exit.unwrap_or_default();
        Some(match status.state {
            SupervisorState::Crashed => Health::Crashed { why },
            SupervisorState::Broken => Health::Broken {
                why: format!("{why}; see `orrery ext show {ext}`, or restart it"),
            },
            _ => Health::Healthy,
        })
    }

    fn status(&self) -> Vec<ExtStatus> {
        let mut statuses = RpcHost::status(self);
        let pids: Vec<u32> = statuses.iter().filter_map(|s| s.pid).collect();
        crate::stats::fill(&mut statuses, &crate::stats::sample(&pids));
        let runtime = self.def.id.to_string();
        statuses
            .into_iter()
            .map(|s| ExtStatus {
                pid: s.pid,
                memory_bytes: s.memory_bytes,
                cpu_percent: s.cpu_percent,
                uptime_secs: s.uptime.map(|u| u.as_secs()),
                restarts: Some(s.restarts),
                ..ExtStatus::new(s.ext, runtime.clone(), state_word(s.state))
            })
            .collect()
    }

    /// The engine a guest's `ext/load` said it serves, cached answer or not:
    /// a parked guest starts on its first `check` or `run`.
    fn workflow_engine(
        &self,
        ext: &ExtId,
    ) -> Option<Arc<dyn orrery_ext_api::workflow::WorkflowEngine>> {
        let loaded = self.loaded.read().get(ext).cloned()?;
        loaded.workflow_engine.then(|| {
            Arc::new(crate::workflow::RpcWorkflowEngine::new(
                loaded.sup.clone(),
                loaded.runs.clone(),
            )) as Arc<dyn orrery_ext_api::workflow::WorkflowEngine>
        })
    }

    fn graders(&self, ext: &ExtId) -> Vec<orrery_ext_api::def::GraderDef> {
        self.loaded.read().get(ext).map_or_else(Vec::new, |l| {
            crate::grader::grader_defs(l.sup.clone(), l.gradings.clone(), &l.graders)
        })
    }

    /// Each provider a guest's `ext/load` listed, over its supervisor: a
    /// parked guest starts on its first stream.
    fn providers(&self, ext: &ExtId) -> Vec<orrery_ext_api::def::ProviderDef> {
        self.loaded.read().get(ext).map_or_else(Vec::new, |l| {
            crate::provider::provider_defs(
                ext,
                l.sup.clone(),
                self.provider_streams.clone(),
                &l.providers,
            )
        })
    }
}

/// The word `orrery ext list` shows for a supervisor state.
fn state_word(state: SupervisorState) -> &'static str {
    match state {
        SupervisorState::NotStarted => "stopped",
        SupervisorState::Starting => "starting",
        SupervisorState::Ready => "running",
        SupervisorState::Parked => "parked",
        SupervisorState::Crashed => "crashed",
        SupervisorState::Broken => "broken",
    }
}

/// Register what a guest's `ext/load` reply offers, for as long as it is
/// loaded (parked or not); what does not fit is a problem that degrades the
/// extension rather than failing it. Its hooks call through `door`.
fn register_offers(
    offers: &Arc<orrery_ext_api::offer::ExtRegistry>,
    ext: &ExtId,
    offered: protocol::OffersWire,
    door: &crate::runtime::Door,
) -> Vec<String> {
    crate::runtime::register(offers, ext, door, Vec::new(), offered, |_, _, d| d.keep())
}

#[cfg(test)]
mod tests {
    use orrery_ext_api::offer::ExtRegistry;
    use orrery_ext_api::view::ViewDecl;
    use orrery_proto::ExtId;

    use super::{protocol, register_offers};

    #[test]
    fn prompt_sections_and_views_from_the_wire_are_registered() {
        let offers = ExtRegistry::new();
        let ext = ExtId::new("theme").unwrap();
        let problems = register_offers(
            &offers,
            &ext,
            protocol::OffersWire {
                prompt_sections: vec![protocol::PromptSectionWire {
                    name: "theme".into(),
                    text: "It is dark.".into(),
                }],
                views: vec![ViewDecl::floor("error"), ViewDecl::floor("router.decided")],
                ..protocol::OffersWire::default()
            },
            &crate::runtime::Door::new(),
        );
        assert_eq!(
            offers.prompt_sections(),
            vec![(
                "theme".to_owned(),
                "theme".to_owned(),
                "It is dark.".to_owned()
            )]
        );
        let views = offers.views();
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].1, ViewDecl::floor("error"));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("router.decided"), "{problems:?}");
    }

    /// Decision 0066 open question 3: a policy from the wire is evaluated by
    /// the host, with no call to the guest.
    #[test]
    fn a_command_allowlist_from_the_wire_is_a_host_policy() {
        let offers = ExtRegistry::new();
        let ext = ExtId::new("agents").unwrap();
        let problems = register_offers(
            &offers,
            &ext,
            protocol::OffersWire {
                policies: vec![protocol::PolicyWire {
                    name: "allowlist:code-reviewer:builtin.bash".into(),
                    allowlist: orrery_ext_api::allowlist::CommandAllowlist {
                        agent: "code-reviewer".into(),
                        tool: "builtin.bash".into(),
                        patterns: vec!["ls *".into()],
                        written: "readonly".into(),
                    },
                }],
                ..protocol::OffersWire::default()
            },
            &crate::runtime::Door::new(),
        );
        assert!(problems.is_empty(), "{problems:?}");
        let policies = offers.policies();
        assert_eq!(policies.len(), 1);
        let bash = |cmd: &str| {
            policies[0].1.deny_for(
                "code-reviewer-1",
                "agent",
                "builtin.bash",
                &serde_json::json!({ "command": cmd }),
            )
        };
        assert_eq!(bash("ls -la"), None);
        assert!(bash("rm -rf .").is_some());
    }
}
