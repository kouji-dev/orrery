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

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use orrery_ext_api::runtime::{LaunchCtx, RuntimeDef};
use orrery_ext_api::{
    BrokerFacade, CallCtx, DeniesEverything, ExtensionManifest, HostError, RuntimeKind, ToolDef,
};
use orrery_host::ExtensionHost;
use orrery_jsonrpc::{Framing, RpcError};
use orrery_proto::{CancelReason, ContributionKind, ExtId, Grant, LoadOutcome, LoadStage, Outcome};
use parking_lot::RwLock;
use serde_json::Value;
use tokio::process::Command;

use crate::broker_bridge::BrokerBridge;
use crate::protocol;
use crate::spawn::Guest;

/// How long a guest gets to answer `ext/load` before it is written off.
///
/// A guest that never answers is the failure mode a timeout exists for: there
/// is no reply, no error and no EOF, so nothing else would ever settle. Ten
/// seconds is long enough for a cold `node` start on a laptop with an
/// antivirus in the way, and short enough that a session still starts.
pub const LOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// What one loaded guest is, from the host's side.
struct Loaded {
    guest: Arc<Guest>,
    tools: Vec<ToolDef>,
    disabled: Vec<String>,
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
    broker: RwLock<Arc<dyn BrokerFacade>>,
    loaded: RwLock<HashMap<ExtId, Arc<Loaded>>>,
    /// Where guests register state, actions and commands (decision 0010).
    offers: RwLock<Option<Arc<orrery_ext_api::offer::ExtRegistry>>>,
}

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
            broker: RwLock::new(Arc::new(DeniesEverything)),
            loaded: RwLock::new(HashMap::new()),
            offers: RwLock::new(None),
        }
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
    /// does. It launches `node <root>/index.mjs` and vendors nothing: the SDK
    /// lives in `orrery-ext-runtime-node`, whose def a build registers when it
    /// wants `@orrery/ext` written beside an extension.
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
    /// Where an extension's files are, and where `@orrery/ext` is put so the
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
        self.loaded.read().get(ext).map(|l| l.guest.stderr_tail())
    }

    /// The command that starts this extension.
    fn argv(&self, manifest: &ExtensionManifest) -> Result<Command, String> {
        let root = self
            .roots
            .read()
            .get(&manifest.name)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "`{}` is a `{}` extension and the host does not know where its \
                     files are — call `RpcHost::install` first",
                    manifest.name, manifest.runtime
                )
            })?;

        let command = match &manifest.process {
            Some(spec) => {
                let program = if spec.command.starts_with("./") || spec.command.starts_with(".\\") {
                    root.join(&spec.command).to_string_lossy().into_owned()
                } else {
                    spec.command.clone()
                };
                let mut command = Command::new(program);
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
                let launch = self
                    .def
                    .launch
                    .launch(LaunchCtx::new(&manifest.name, &root, manifest))?;
                let mut command = Command::new(&launch.program);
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

#[async_trait]
impl ExtensionHost for RpcHost {
    fn runtime(&self) -> RuntimeKind {
        self.def.id.clone()
    }

    async fn load(&self, manifest: Arc<ExtensionManifest>, grant: Grant) -> LoadOutcome {
        let started = Instant::now();
        let ext = manifest.name.clone();

        let command = match self.argv(&manifest) {
            Ok(command) => command,
            Err(message) => {
                return LoadOutcome::Failed {
                    ext,
                    stage: LoadStage::Resolve,
                    message,
                };
            }
        };

        let bridge = Arc::new(
            BrokerBridge::new(ext.clone(), self.broker.read().clone())
                .with_offers(self.offers.read().clone()),
        );
        let handler: Arc<dyn orrery_jsonrpc::Handler> = bridge.clone();
        let guest = match Guest::start(command, self.framing, handler) {
            Ok(guest) => Arc::new(guest),
            Err(e) => {
                return LoadOutcome::Failed {
                    ext,
                    stage: LoadStage::Link,
                    message: e.to_string(),
                };
            }
        };

        bridge.set_peer(guest.peer.clone());
        drop(bridge);
        // The guest tells us what it actually has. The manifest said what it
        // promised; the difference is the ledger's business.
        let cancel = tokio_util::sync::CancellationToken::new();
        let reply = match tokio::time::timeout(
            LOAD_TIMEOUT,
            guest
                .peer
                .call(protocol::LOAD, serde_json::json!({}), &cancel),
        )
        .await
        {
            Ok(reply) => reply,
            Err(_) => {
                return LoadOutcome::Failed {
                    ext,
                    stage: LoadStage::Activate,
                    message: format!(
                        "the guest did not answer `{load}` within {secs}s; stderr: {tail}",
                        load = protocol::LOAD,
                        secs = LOAD_TIMEOUT.as_secs(),
                        tail = guest.stderr_tail()
                    ),
                };
            }
        };
        let reply: protocol::LoadReply = match reply {
            Ok(value) => match serde_json::from_value(value) {
                Ok(reply) => reply,
                Err(e) => {
                    return LoadOutcome::Failed {
                        ext,
                        stage: LoadStage::Activate,
                        message: format!(
                            "the guest answered `{LOAD}` with something unusable: {e}",
                            LOAD = protocol::LOAD
                        ),
                    };
                }
            },
            Err(e) => {
                return LoadOutcome::Failed {
                    ext,
                    stage: LoadStage::Activate,
                    message: format!("{e}; stderr: {}", guest.stderr_tail()),
                };
            }
        };

        let offered = reply.offers;
        let tools: Vec<ToolDef> = reply
            .tools
            .into_iter()
            .map(protocol::ToolWire::into_def)
            .collect();
        let mut problems = reply.problems;
        if let Some(offers) = self.offers.read().clone() {
            problems.extend(register_offers(&offers, &ext, &guest, offered));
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
                guest,
                tools,
                disabled,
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

        let params = protocol::CallParams {
            call: ctx.call.to_string(),
            tool: tool.to_owned(),
            input,
            budget: protocol::CeilingWire {
                wall_clock_ms: ctx.budget.wall_clock_ms,
                output_bytes: ctx.budget.output_bytes,
                memory_bytes: ctx.budget.memory_bytes,
            },
        };
        let params = serde_json::to_value(params).map_err(|e| HostError::Transport {
            ext: ext.clone(),
            message: e.to_string(),
        })?;

        // The call's own ceiling, enforced here: a guest that neither answers
        // nor dies must not hold a turn open forever.
        let deadline = std::time::Duration::from_millis(ctx.budget.wall_clock_ms.max(1));
        let answered =
            match tokio::time::timeout(deadline, loaded.peer_call(protocol::CALL, params, &ctx))
                .await
            {
                Ok(answered) => answered,
                Err(_) => {
                    return Ok(Outcome::Cancelled {
                        reason: CancelReason::Timeout,
                    });
                }
            };

        match answered {
            Ok(value) => {
                let reply: protocol::CallReply =
                    serde_json::from_value(value).map_err(|e| HostError::Misbehaved {
                        ext: ext.clone(),
                        message: format!("its answer is not an outcome: {e}"),
                    })?;
                Ok(reply.outcome)
            }
            // One call cancelled. The connection, and everything else on it,
            // carries on.
            Err(RpcError::Cancelled) => Ok(Outcome::Cancelled {
                reason: CancelReason::User,
            }),
            // The child is gone. `Transport` is the shape the table turns into
            // "the extension degrades and the session lives".
            Err(RpcError::Closed) => Err(HostError::Transport {
                ext: ext.clone(),
                message: format!(
                    "the extension's process exited during the call; stderr: {}",
                    loaded.guest.stderr_tail()
                ),
            }),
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
        let Some(loaded) = loaded else {
            return Ok(());
        };

        // Ask nicely, briefly. A guest that will not go is killed with its whole
        // tree when the containment drops with the `Arc`.
        if loaded.guest.is_alive() {
            let cancel = tokio_util::sync::CancellationToken::new();
            let asked = tokio::time::timeout(
                std::time::Duration::from_millis(500),
                loaded
                    .guest
                    .peer
                    .call(protocol::SHUTDOWN, serde_json::json!({}), &cancel),
            )
            .await;
            if asked.is_err() {
                tracing::debug!(
                    target: "orrery.host.rpc",
                    %ext,
                    "the guest did not answer ext/shutdown; killing its tree"
                );
            }
        }
        Ok(())
    }
}

impl Loaded {
    /// Make one call, with this call's cancel token.
    async fn peer_call(
        &self,
        method: &str,
        params: Value,
        ctx: &CallCtx,
    ) -> Result<Value, RpcError> {
        self.guest.peer.call(method, params, &ctx.cancel).await
    }
}

/// An action a guest registered: calling it is an `action/call` to the guest.
struct GuestAction {
    guest: std::sync::Weak<Guest>,
    name: String,
}

#[async_trait]
impl orrery_ext_api::offer::ActionHandler for GuestAction {
    async fn call(
        &self,
        args: serde_json::Value,
        ctx: &orrery_ext_api::offer::ActionCtx,
    ) -> Result<serde_json::Value, orrery_ext_api::offer::ActionError> {
        use orrery_ext_api::offer::{ActionError, Caller};
        let Some(guest) = self.guest.upgrade() else {
            return Err(ActionError::Failed("the extension is no longer running".into()));
        };
        let caller = match &ctx.caller {
            Caller::Agent(a) => format!("agent:{a}"),
            Caller::Person => "person".to_owned(),
            Caller::Client => "client".to_owned(),
            Caller::Extension(e) | Caller::Own(e) => format!("ext:{e}"),
        };
        let params = serde_json::to_value(protocol::ActionCallParams {
            action: self.name.clone(),
            args,
            caller,
        })
        .map_err(|e| ActionError::Failed(e.to_string()))?;
        let cancel = tokio_util::sync::CancellationToken::new();
        guest
            .peer
            .call(protocol::ACTION_CALL, params, &cancel)
            .await
            .map_err(|e| ActionError::Failed(e.to_string()))
    }
}

/// Register what a guest's `ext/load` reply offers; what does not fit is a
/// problem that degrades the extension rather than failing it.
fn register_offers(
    offers: &Arc<orrery_ext_api::offer::ExtRegistry>,
    ext: &ExtId,
    guest: &Arc<Guest>,
    offered: protocol::OffersWire,
) -> Vec<String> {
    use orrery_ext_api::offer::{ActionDef, ExtCtx, Visibility};
    let mut problems = Vec::new();
    if offered.state.is_empty() && offered.actions.is_empty() && offered.commands.is_empty() && offered.agents.is_empty() {
        return problems;
    }
    let ctx = ExtCtx::new(offers.clone(), ext.as_str(), offers.config_of(ext.as_str()));
    for s in offered.state {
        let visibility = match s.visibility.as_str() {
            "public" => Visibility::Public,
            "run" => Visibility::Run,
            "private" => Visibility::Private,
            other => {
                problems.push(format!(
                    "state `{}`: visibility `{other}` is not private, run or public",
                    s.key
                ));
                continue;
            }
        };
        match ctx.state_shared(&s.key, s.initial, visibility) {
            Ok(d) => d.keep(),
            Err(e) => problems.push(e.to_string()),
        }
    }
    for a in offered.actions {
        let handler = Arc::new(GuestAction {
            guest: Arc::downgrade(guest),
            name: a.name.clone(),
        });
        let def = ActionDef::new(a.description, handler).with_schema(a.schema);
        let registered = if a.exposed {
            ctx.expose(&a.name, def)
        } else {
            ctx.private(&a.name, def)
        };
        match registered {
            Ok(d) => d.keep(),
            Err(e) => problems.push(e.to_string()),
        }
    }
    for c in offered.commands {
        match ctx.command(&c.name, &c.description, &c.action) {
            Ok(d) => d.keep(),
            Err(e) => problems.push(e.to_string()),
        }
    }
    for a in offered.agents {
        match ctx.agent(a) {
            Ok(d) => d.keep(),
            Err(e) => problems.push(e.to_string()),
        }
    }
    problems
}
