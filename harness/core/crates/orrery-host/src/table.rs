//! The instance table: what is loaded, at which generation, in what state.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use indexmap::IndexMap;
use orrery_ext_api::{
    BrokerFacade, BrokerSource, CallCtx, DeniesEverything, ExtensionManifest, Generation,
    HostError, InstanceState, Ledger, SharedBroker, SharedSurfaces, SingletonSlot, SurfaceSink,
    SurfaceSource, ToolDef,
};
use orrery_proto::{
    Contribution, ExtId, Grant, Layer, LoadOutcome, LoadStage, Outcome, RuleId, ToolRef,
};
use orrery_tools::{Registry, ToolError, ToolHost, ToolSpec};
use parking_lot::RwLock;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::host::{ExtensionHost, Health, budget_of, ceiling_of};
use crate::state::{CallGuard, InFlight, StateCell, call_token};

/// One loaded extension.
///
/// Translation #10's runtime half: the manifest says what was declared, the
/// instance is what is running, and the generation is what keeps a reference to
/// one from reaching the other.
pub struct ExtensionInstance {
    /// What it declared.
    pub manifest: Arc<ExtensionManifest>,
    /// Which load this is. Monotonic across the whole table.
    generation: Generation,
    /// Which layer contributed it.
    layer: Layer,
    /// What it was actually granted.
    grant: Grant,
    state: StateCell,
    host: Arc<dyn ExtensionHost>,
    cancel: CancellationToken,
    inflight: Arc<InFlight>,
    tools: Vec<ToolDef>,
    disabled: Vec<String>,
    contributions: RwLock<Vec<Contribution>>,
}

impl std::fmt::Debug for ExtensionInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionInstance")
            .field("ext", &self.manifest.name.as_str())
            .field("generation", &self.generation)
            .field("state", &self.state.get())
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

impl ExtensionInstance {
    /// Which extension this is.
    #[must_use]
    pub fn ext(&self) -> &ExtId {
        &self.manifest.name
    }

    /// Which load this is.
    #[must_use]
    pub fn generation(&self) -> Generation {
        self.generation
    }

    /// Which layer contributed it.
    #[must_use]
    pub fn layer(&self) -> Layer {
        self.layer
    }

    /// What it was granted.
    #[must_use]
    pub fn grant(&self) -> &Grant {
        &self.grant
    }

    /// Where it is in its life.
    #[must_use]
    pub fn state(&self) -> InstanceState {
        self.state.get()
    }

    /// What it contributes, as the ledger reports it.
    #[must_use]
    pub fn contributions(&self) -> Vec<Contribution> {
        self.contributions.read().clone()
    }

    /// The tools it actually offers, disabled ones included.
    #[must_use]
    pub fn tools(&self) -> &[ToolDef] {
        &self.tools
    }

    /// The tools that cannot work, and are therefore not offered to the model.
    #[must_use]
    pub fn disabled(&self) -> &[String] {
        &self.disabled
    }

    /// Whether a named tool is one of the disabled ones.
    #[must_use]
    pub fn is_disabled(&self, tool: &str) -> bool {
        self.disabled.iter().any(|d| d == tool)
    }

    /// How many calls it is carrying.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.inflight.count()
    }

    /// The token that stops every call this instance is carrying.
    #[must_use]
    pub fn cancel_token(&self) -> &CancellationToken {
        &self.cancel
    }

    /// What its supervisor says about its process; `None` when its host has
    /// none (decision 0066 §2).
    #[must_use]
    pub fn health(&self) -> Option<Health> {
        self.host.health(self.ext())
    }

    /// Whether its tools work right now: it loaded without problems and,
    /// when supervised, has not crashed. Parked counts as healthy.
    #[must_use]
    pub fn is_healthy(&self) -> bool {
        self.state() == InstanceState::Live && self.health().is_none_or(|h| h.is_healthy())
    }

    /// The runtime this instance is served by.
    #[must_use]
    pub fn host_ref(&self) -> &Arc<dyn ExtensionHost> {
        &self.host
    }

    /// Move to a new state, if the machine allows it.
    pub fn set_state(&self, next: InstanceState) -> bool {
        self.state.set(next)
    }

    /// Finish. Allowed from anywhere: a child that vanished is dead wherever it
    /// was.
    pub fn mark_dead(&self) {
        self.state.set(InstanceState::Dead);
    }

    fn enter(&self) -> CallGuard {
        self.inflight.enter()
    }
}

/// Everything loaded, and the decisions taken while loading it.
///
/// Held as an `Arc` because it is the registry's [`ToolHost`]: `Registry::with_host`
/// takes an `Arc<dyn ToolHost>`, and the table is the thing that knows whether
/// the extension behind a reference is still there.
pub struct ExtensionTable {
    instances: RwLock<IndexMap<ExtId, Arc<ExtensionInstance>>>,
    singletons: RwLock<BTreeMap<SingletonSlot, (ExtId, Layer)>>,
    ledger: Ledger,
    next_generation: AtomicU64,
    brokers: Arc<dyn BrokerSource>,
    surfaces: RwLock<Arc<dyn SurfaceSource>>,
}

impl std::fmt::Debug for ExtensionTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionTable")
            .field("loaded", &self.instances.read().len())
            .finish_non_exhaustive()
    }
}

impl ExtensionTable {
    /// An empty table whose broker refuses everything.
    ///
    /// Refusing is the right default for a missing dependency: plan 07's broker
    /// is substituted in later, and until then an extension that reaches for a
    /// file is told no rather than quietly succeeding.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Self::with_broker(Arc::new(DeniesEverything))
    }

    /// An empty table over one facade, handed to every call unchanged.
    ///
    /// Right for a broker with no per-call state — a mock, or
    /// [`DeniesEverything`]. A broker that mints capabilities wants
    /// [`with_broker_source`](Self::with_broker_source) instead, so that what
    /// it mints can be taken back when the call is cancelled.
    #[must_use]
    pub fn with_broker(broker: Arc<dyn BrokerFacade>) -> Arc<Self> {
        Self::with_broker_source(SharedBroker::new(broker))
    }

    /// An empty table that asks for a facade **per call**.
    ///
    /// This is the production wiring. `PolicyBroker::for_call` ties the tokens
    /// a tool's broker calls mint to the dispatch's own `CallId` and to the
    /// token that stops it, which is what makes `TokenLedger::revoke_call`
    /// reach a call that is still running.
    #[must_use]
    pub fn with_broker_source(brokers: Arc<dyn BrokerSource>) -> Arc<Self> {
        Arc::new(Self {
            instances: RwLock::new(IndexMap::new()),
            singletons: RwLock::new(BTreeMap::new()),
            ledger: Ledger::new(),
            next_generation: AtomicU64::new(1),
            brokers,
            surfaces: RwLock::new(SharedSurfaces::discarding()),
        })
    }

    /// Send every surface an extension describes to one sink, whatever call
    /// produced it.
    ///
    /// Right for a test that records everything; wrong for a differ, which
    /// needs to know which call it is diffing — see
    /// [`set_surface_source`](Self::set_surface_source).
    pub fn set_surface_sink(&self, ui: SurfaceSink) {
        self.set_surface_source(SharedSurfaces::new(ui));
    }

    /// Ask this for a sink **per call**.
    ///
    /// The production wiring. `orrery-harness` answers with a sink that keys
    /// each call's surface off its own [`CallId`](orrery_proto::CallId) and
    /// diffs it against what that call last emitted, which is the one thing a
    /// session-wide sink cannot do.
    pub fn set_surface_source(&self, surfaces: Arc<dyn SurfaceSource>) {
        *self.surfaces.write() = surfaces;
    }

    /// What loaded, what degraded, what failed, what was skipped.
    #[must_use]
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    /// The instance for an extension, whatever state it is in.
    #[must_use]
    pub fn get(&self, ext: &ExtId) -> Option<Arc<ExtensionInstance>> {
        self.instances.read().get(ext).cloned()
    }

    /// The instance for an extension *at a generation*.
    ///
    /// `None` when it was unloaded, or reloaded since. A reference held across
    /// either cannot reach the new instance, which is the whole job of the
    /// generation id.
    #[must_use]
    pub fn resolve(&self, ext: &ExtId, generation: Generation) -> Option<Arc<ExtensionInstance>> {
        self.get(ext).filter(|i| i.generation == generation)
    }

    /// Everything loaded, in load order.
    #[must_use]
    pub fn all(&self) -> Vec<Arc<ExtensionInstance>> {
        self.instances.read().values().cloned().collect()
    }

    /// Every extension this table knows, as `extensions/status` shows it
    /// (decision 0066 §9): what each host says of what it loaded, then a row
    /// for each one the ledger has that is not loaded now (`skipped`,
    /// `failed`, or `stopped` once unloaded). Those rows' runtime is empty:
    /// the ledger does not keep it.
    #[must_use]
    pub fn status(&self) -> Vec<crate::host::ExtStatus> {
        use crate::host::ExtStatus;
        let instances = self.all();
        let mut hosts: Vec<&Arc<dyn ExtensionHost>> = Vec::new();
        for instance in &instances {
            if !hosts.iter().any(|h| Arc::ptr_eq(h, &instance.host)) {
                hosts.push(&instance.host);
            }
        }
        let reported: Vec<ExtStatus> = hosts.iter().flat_map(|h| h.status()).collect();
        let mut rows = Vec::new();
        for instance in &instances {
            match reported.iter().find(|r| &r.id == instance.ext()) {
                Some(row) => rows.push(row.clone()),
                // A host with no process to report: loaded, and nothing more known.
                None => rows.push(ExtStatus::new(
                    instance.ext().clone(),
                    instance.host.runtime().to_string(),
                    "loaded",
                )),
            }
        }
        for outcome in self.ledger.all() {
            let ext = outcome.ext();
            if rows.iter().any(|r| &r.id == ext) {
                continue;
            }
            let Some(last) = self.ledger.of(ext) else {
                continue;
            };
            let state = match last {
                LoadOutcome::Skipped { .. } => "skipped",
                LoadOutcome::Failed { .. } => "failed",
                _ => "stopped",
            };
            rows.push(ExtStatus::new(ext.clone(), "", state));
        }
        rows
    }

    /// Who holds a singleton slot.
    #[must_use]
    pub fn singleton_holder(&self, slot: SingletonSlot) -> Option<ExtId> {
        self.singletons.read().get(&slot).map(|(e, _)| e.clone())
    }

    /// Load one extension through one host, at one layer, under one grant.
    ///
    /// Everything that can go wrong is in the answer: this never returns an
    /// `Err` and never panics, because a session with a broken extension in it
    /// is a session that still has to start.
    pub async fn load(
        self: &Arc<Self>,
        host: Arc<dyn ExtensionHost>,
        manifest: Arc<ExtensionManifest>,
        layer: Layer,
        grant: Grant,
    ) -> LoadOutcome {
        let outcome = host.load(manifest.clone(), grant.clone()).await;
        self.admit(host, manifest, layer, grant, outcome)
    }

    /// Put what `host.load` answered into the table: [`load`](Self::load)'s
    /// second half. Separate so several hosts can start at once while the
    /// table still takes them one at a time, in an order the caller fixes:
    /// which closer layer wins a singleton, and the registry's order, never
    /// depend on which process answered first.
    pub fn admit(
        self: &Arc<Self>,
        host: Arc<dyn ExtensionHost>,
        manifest: Arc<ExtensionManifest>,
        layer: Layer,
        grant: Grant,
        outcome: LoadOutcome,
    ) -> LoadOutcome {
        let ext = manifest.name.clone();
        let (mut contributions, mut problems, ms) = match &outcome {
            LoadOutcome::Ok {
                contributions, ms, ..
            } => (contributions.clone(), Vec::new(), *ms),
            LoadOutcome::Degraded {
                contributions,
                problems,
                ms,
                ..
            } => (contributions.clone(), problems.clone(), *ms),
            // It did not come up. Nothing to put in the table; the ledger keeps
            // the reason.
            failed_or_skipped => {
                self.ledger.record(failed_or_skipped.clone());
                return outcome;
            }
        };

        // Cross-extension rules the host cannot see: a singleton slot has one
        // holder, and the closer layer takes it.
        self.settle_singletons(&manifest, layer, &mut contributions, &mut problems);

        let disabled = host.disabled(&ext);
        let tools = host.tools(&ext);
        let state = if problems.is_empty() {
            InstanceState::Live
        } else {
            InstanceState::Degraded
        };

        let instance = Arc::new(ExtensionInstance {
            manifest,
            generation: Generation(self.next_generation.fetch_add(1, Ordering::SeqCst)),
            layer,
            grant,
            state: StateCell::new(state),
            host,
            cancel: CancellationToken::new(),
            inflight: Arc::new(InFlight::default()),
            tools,
            disabled,
            contributions: RwLock::new(contributions.clone()),
        });
        self.instances.write().insert(ext.clone(), instance);

        let settled = if problems.is_empty() {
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
        };
        self.ledger.record(settled.clone());
        settled
    }

    /// Give every slot this manifest claims to whichever layer is closer, and
    /// say so in the ledger either way.
    fn settle_singletons(
        &self,
        manifest: &ExtensionManifest,
        layer: Layer,
        contributions: &mut Vec<Contribution>,
        problems: &mut Vec<String>,
    ) {
        for slot in manifest.provides.singletons() {
            let name = manifest
                .provides
                .singleton_name(slot)
                .unwrap_or_default()
                .to_owned();
            let held = self.singletons.read().get(&slot).cloned();
            match held {
                Some((holder, _)) if holder == manifest.name => {}
                Some((holder, holder_layer)) if layer > holder_layer => {
                    // The newcomer is closer: it takes the slot, and the
                    // previous holder is demoted *and told why*.
                    self.singletons
                        .write()
                        .insert(slot, (manifest.name.clone(), layer));
                    self.demote(&holder, slot, &manifest.name, layer);
                }
                Some((holder, holder_layer)) => {
                    problems.push(format!(
                        "singleton `{slot}` went to `{holder}` ({holder_layer:?} is closer \
                         than {layer:?}); this extension's `{name}` is not used"
                    ));
                    strip(contributions, slot, &name);
                }
                None => {
                    self.singletons
                        .write()
                        .insert(slot, (manifest.name.clone(), layer));
                }
            }
        }
    }

    /// Record that a loaded extension has lost a singleton slot.
    fn demote(&self, loser: &ExtId, slot: SingletonSlot, winner: &ExtId, winner_layer: Layer) {
        let problem = format!(
            "singleton `{slot}` went to `{winner}` ({winner_layer:?} is closer); \
             this extension's is not used"
        );

        let Some(instance) = self.get(loser) else {
            return;
        };
        let name = instance
            .manifest
            .provides
            .singleton_name(slot)
            .unwrap_or_default()
            .to_owned();

        let mut contributions = instance.contributions();
        strip(&mut contributions, slot, &name);
        *instance.contributions.write() = contributions.clone();
        instance.state.set(InstanceState::Degraded);

        let mut problems = match self.ledger.of(loser) {
            Some(LoadOutcome::Degraded { problems, .. }) => problems,
            _ => Vec::new(),
        };
        problems.push(problem);
        self.ledger.record(LoadOutcome::Degraded {
            ext: loser.clone(),
            contributions,
            ms: 0,
            problems,
        });
    }

    /// Register an extension's live tools with the tool registry.
    ///
    /// Disabled tools are **not** registered: a tool that cannot work should
    /// not be in the list the model is shown, and hiding it here rather than
    /// refusing it later is what makes `visible` a real subset.
    pub fn register_into(&self, registry: &mut Registry, ext: &ExtId) {
        let Some(instance) = self.get(ext) else {
            return;
        };
        // Broken calls fail at once; offering its tools would only spend turns.
        if matches!(instance.health(), Some(Health::Broken { .. })) {
            return;
        }
        for tool in instance.tools() {
            if instance.is_disabled(&tool.name) {
                continue;
            }
            let mut spec = ToolSpec::new(&tool.name)
                .described(&tool.description)
                .with_schema(tool.input_schema.clone())
                .atomic(tool.atomic)
                .with_command(tool.command.clone());
            if let Some(ceiling) = tool.ceiling {
                spec = spec.with_ceiling(budget_of(ceiling));
            }
            registry.register(ext, instance.layer(), spec);
        }
    }

    /// Run one tool call against whatever is loaded.
    ///
    /// This is [`ToolHost::call`] by another name, offered directly so a test —
    /// or the unload machinery — can reach it without a registry.
    ///
    /// # Errors
    ///
    /// [`ToolError`] when the harness itself could not carry the call. A stale
    /// reference is **not** one: that is `Ok(Outcome::Unloaded)`.
    pub async fn call_tool(
        &self,
        r#ref: &ToolRef,
        input: Value,
        ctx: &orrery_tools::CallCtx,
    ) -> Result<Outcome, ToolError> {
        let Some(instance) = self.get(&r#ref.ext) else {
            return Ok(Outcome::Unloaded {
                ext: r#ref.ext.clone(),
            });
        };
        if !instance.state().accepts_calls() {
            return Ok(Outcome::Unloaded {
                ext: r#ref.ext.clone(),
            });
        }
        if instance.is_disabled(&r#ref.name) {
            return Ok(Outcome::Denied {
                rule: nil_rule(),
                reason: format!(
                    "`{ref}` is disabled: {why}",
                    r#ref = r#ref,
                    why = why_disabled(&instance, &r#ref.name)
                ),
            });
        }

        let _guard = instance.enter();
        // One facade per call, not one per session: the broker behind it mints
        // capability tokens against this call's id, so cancelling this call
        // takes them back.
        //
        // The call's token stops with **either** the instance (unload) or the
        // call the kernel dispatched (`turn.cancel`, decision 0005). The
        // instance side is a real child, so it trips synchronously; the turn
        // side is linked twice: a caller that keeps polling is raced below,
        // and the kernel, which drops this future the moment the turn stops,
        // fires it through the drop guard. Either way an rpc guest gets
        // `$/cancel` and a builtin's `ctx.is_cancelled()` trips.
        let cancel = call_token(instance.cancel_token());
        let link = cancel.clone().drop_guard();
        let broker = self.brokers.for_call(ctx.call, cancel.clone());
        let call_ctx = CallCtx::new(
            ctx.call,
            r#ref.ext.clone(),
            r#ref.name.clone(),
            ceiling_of(ctx.budget()),
            cancel.clone(),
            broker,
        )
        .with_ui(self.surfaces.read().for_call(ctx.call))
        .with_agent(ctx.scope.agent.clone())
        .with_caller(match &ctx.subject {
            orrery_proto::Subject::Agent => format!("agent:{}", ctx.scope.agent),
            other => other.to_string(),
        });

        let turn = ctx.cancel().clone();
        let called = instance.host.call(&r#ref.ext, &r#ref.name, input, call_ctx);
        tokio::pin!(called);
        // The stop is looked at first, so a tool woken in the same instant
        // sees its token fired before it takes another step.
        let result = tokio::select! {
            biased;
            () = turn.cancelled() => {
                cancel.cancel();
                called.await
            }
            result = &mut called => result,
        };
        // Settled: nothing is left to stop, so leaving does not fire it.
        drop(link.disarm());

        match result {
            Ok(outcome) => Ok(outcome),
            // The runtime is gone: the child exited, the module trapped, the
            // socket closed. The extension **degrades** and the call settles
            // `Failed`; the session lives. This is the rule for every runtime,
            // which is why it is here and not in one of them.
            Err(HostError::Transport { ext, message }) => {
                // A supervised extension reports a crash through its health and
                // recovers on the next call; only an unsupervised one degrades
                // for good.
                if instance.health().is_none() {
                    instance.set_state(InstanceState::Degraded);
                }
                tracing::warn!(
                    target: "orrery.host",
                    %ext,
                    tool = %r#ref,
                    message,
                    "the extension's runtime failed mid-call"
                );
                Ok(Outcome::Failed {
                    code: "extension-unreachable".to_owned(),
                    message,
                })
            }
            Err(e) => Err(ToolError::Host {
                name: r#ref.to_string(),
                message: e.to_string(),
            }),
        }
    }

    /// Drop an instance out of the table, freeing whatever it held.
    pub(crate) fn forget(&self, ext: &ExtId) -> Option<Arc<ExtensionInstance>> {
        let instance = self.instances.write().shift_remove(ext);
        self.singletons
            .write()
            .retain(|_, (holder, _)| holder != ext);
        instance
    }
}

/// The rule id a refusal carries when no configured rule is responsible.
fn nil_rule() -> RuleId {
    "00000000-0000-0000-0000-000000000000"
        .parse()
        .expect("the nil uuid is a uuid")
}

/// Why a tool is off, in the words the ledger already used.
fn why_disabled(instance: &ExtensionInstance, tool: &str) -> String {
    let needs: Vec<String> = instance
        .tools()
        .iter()
        .find(|t| t.name == tool)
        .map(|t| {
            t.requires
                .iter()
                .map(|a| format!("`{}`", orrery_ext_api::broker::aspect_name(*a)))
                .collect()
        })
        .unwrap_or_default();
    if needs.is_empty() {
        "the extension does not contribute it".to_owned()
    } else {
        format!("it needs {}, which was not granted", needs.join(" and "))
    }
}

/// Remove one singleton contribution from a list.
fn strip(contributions: &mut Vec<Contribution>, slot: SingletonSlot, name: &str) {
    let Some(kind) = slot.kind() else { return };
    contributions.retain(|c| !(c.kind == kind && c.name == name));
}

#[async_trait]
impl ToolHost for ExtensionTable {
    async fn call(
        &self,
        r#ref: &ToolRef,
        input: Value,
        ctx: &orrery_tools::CallCtx,
    ) -> Result<Outcome, ToolError> {
        self.call_tool(r#ref, input, ctx).await
    }
}

/// A load that never got as far as the code.
#[must_use]
pub fn failed(ext: &ExtId, stage: LoadStage, message: impl Into<String>) -> LoadOutcome {
    LoadOutcome::Failed {
        ext: ext.clone(),
        stage,
        message: message.into(),
    }
}

/// An unload of something that is not there.
#[must_use]
pub fn not_loaded(ext: &ExtId) -> HostError {
    HostError::NotLoaded { ext: ext.clone() }
}
