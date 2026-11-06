//! Core's tools bound to what implements them, and the per-turn offer
//! (decisions 0080, 0082).
//!
//! - `memory.*` reach the extension `memory = "<name>"` chose
//!   ([`ExtMemoryTools`]); with none chosen they are not offered.
//! - `context.compact` asks the kernel to compact once the call settles
//!   ([`KernelCompact`]), with the compactor overflow uses.
//! - Orrery's default offer ([`DefaultOffer`]), or `[tools] selector = "<name>"`
//!   ([`ExtSelector`]), with `deferred` groups, split the visible set into
//!   declared and searchable ([`OfferGate`]); a searchable tool is callable
//!   once `tools.search` found it, until the next checkpoint ([`SearchGate`]).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::hooks::{MemoryHandler, ToolSelectorHandler};
use orrery_kernel::{Kernel, LifecycleCtx, LifecycleError, LifecycleHandler, LifecyclePoint};
use orrery_proto::{AgentScope, Outcome, Subject, ToolDescriptor, ToolRef};
use orrery_tools::core_tools::search_ref;
use orrery_tools::{
    CallCtx, CompactRequest, CompactTool, CoreTools, DeclareAll, MemoryHit, MemoryTools,
    OfferFilter, Offered, Registry, Selection, ToolError, ToolHost, ToolSelector,
};
use parking_lot::RwLock;
use serde_json::Value;

use crate::context_parts::Sections;
use crate::stage::{Conversation, call_at};

/// The memory tools over the chosen memory extension.
pub struct ExtMemoryTools {
    handler: Arc<dyn MemoryHandler>,
    conversation: Conversation,
}

impl ExtMemoryTools {
    /// Over `handler`.
    #[must_use]
    pub fn new(handler: Arc<dyn MemoryHandler>, conversation: Conversation) -> Self {
        Self {
            handler,
            conversation,
        }
    }
}

/// One memory as `memory.search` lists it; a value missing its `id` or
/// `text` is dropped.
fn hit_of(value: &Value) -> Option<MemoryHit> {
    let s = |k: &str| value.get(k).and_then(Value::as_str).map(str::to_owned);
    Some(MemoryHit {
        id: s("id")?,
        text: s("text")?,
        scope: s("scope").unwrap_or_default(),
    })
}

#[async_trait]
impl MemoryTools for ExtMemoryTools {
    async fn save(&self, ctx: &CallCtx, text: String, scope: String) -> Result<String, String> {
        self.handler
            .save(
                &call_at(&self.conversation, &ctx.scope.agent, None),
                &text,
                &scope,
            )
            .await
    }

    async fn search(
        &self,
        ctx: &CallCtx,
        query: String,
        scope: Option<String>,
    ) -> Result<Vec<MemoryHit>, String> {
        let at = call_at(&self.conversation, &ctx.scope.agent, None);
        let found = self.handler.search(&at, &query, scope.as_deref()).await?;
        Ok(found.iter().filter_map(hit_of).collect())
    }

    async fn forget(&self, ctx: &CallCtx, id: String) -> Result<(), String> {
        self.handler
            .forget(&call_at(&self.conversation, &ctx.scope.agent, None), &id)
            .await
    }
}

/// `context.compact`, bound to the kernel's `request_compaction`.
#[derive(Clone, Debug, Default)]
pub struct KernelCompact {
    kernel: Arc<OnceLock<Weak<Kernel>>>,
}

impl KernelCompact {
    /// The kernel an extension's request waits on.
    pub fn attach(&self, kernel: &Arc<Kernel>) {
        let _ = self.kernel.set(Arc::downgrade(kernel));
    }
}

#[async_trait]
impl CompactTool for KernelCompact {
    async fn compact(&self, ctx: &CallCtx, request: CompactRequest) -> Result<String, String> {
        let by = compact_by(&ctx.subject);
        let asked = orrery_kernel::CompactRequest {
            upto: request.upto.as_deref().and_then(|u| u.parse().ok()),
            focus: request.focus,
            instructions: request.instructions,
            keep: None,
            // Who asked decides whether the prompt reaches the top (decision 0120 §3).
            by,
        };
        // An extension's call comes over its own connection, outside any tool
        // call of the turn: it waits for the next pass.
        if by == orrery_kernel::CompactBy::Extension
            && let Some(kernel) = self.kernel.get().and_then(Weak::upgrade)
        {
            kernel.queue_compaction(asked);
            return Ok("The conversation is summarised before the next model call.".to_owned());
        }
        let asked = orrery_kernel::request_compaction(asked);
        if asked {
            Ok("The conversation is summarised once this call settles; nothing before the summary reaches you again.".to_owned())
        } else {
            Err(
                "`context.compact` compacts the turn it is called in, and no turn is running"
                    .to_owned(),
            )
        }
    }
}

/// Who `context.compact` is asked by: an extension's own call, or the model's.
fn compact_by(subject: &Subject) -> orrery_kernel::CompactBy {
    match subject {
        Subject::Ext(_) => orrery_kernel::CompactBy::Extension,
        _ => orrery_kernel::CompactBy::Model,
    }
}

#[cfg(test)]
mod compact_by_tests {
    use super::*;

    #[test]
    fn an_extension_asks_as_an_extension_and_the_model_as_the_model() {
        let ext = orrery_proto::ExtId::new("mine").unwrap();
        assert_eq!(
            compact_by(&Subject::Ext(ext)),
            orrery_kernel::CompactBy::Extension
        );
        assert_eq!(compact_by(&Subject::Agent), orrery_kernel::CompactBy::Model);
        assert_eq!(
            compact_by(&Subject::SubAgent("a".into())),
            orrery_kernel::CompactBy::Model
        );
    }
}

/// `ui.show` and `ui.hide` for the agent (owner `agent`), through the one
/// checked placement path, [`Ports::show`](crate::facades::Ports::show): a
/// surface, a declared `component` or an inline `structure` with its `data`
/// (decision 0092 §8), refused with the path and the fix as an extension's is.
pub struct AgentUi(pub crate::facades::Screen);

impl AgentUi {
    fn ports(&self) -> Result<Arc<crate::facades::Ports>, String> {
        self.0.get().and_then(Weak::upgrade).ok_or_else(|| {
            "this session has no screen yet: call `ui.show` again once it is open".to_owned()
        })
    }
}

impl orrery_tools::UiTools for AgentUi {
    fn show(&self, _ctx: &CallCtx, r: orrery_tools::ShowRequest) -> Result<(), String> {
        self.ports()?.show(
            "agent",
            orrery_ext_api::wire::UiShowParams {
                id: r.id,
                placement: r.placement,
                surface: r.surface,
                component: r.component,
                structure: r.structure,
                data: r.data,
                fallback: r.fallback,
                title: r.title,
            },
        )
    }

    fn hide(&self, _ctx: &CallCtx, id: String) -> Result<(), String> {
        self.ports()?.hide("agent", &id);
        Ok(())
    }
}

/// `[tools] selector = "<name>"`: an extension's selector.
pub struct ExtSelector {
    handler: Arc<dyn ToolSelectorHandler>,
    conversation: Conversation,
}

impl ExtSelector {
    /// Over `handler`.
    #[must_use]
    pub fn new(handler: Arc<dyn ToolSelectorHandler>, conversation: Conversation) -> Self {
        Self {
            handler,
            conversation,
        }
    }
}

#[async_trait]
impl ToolSelector for ExtSelector {
    async fn select(&self, scope: &AgentScope, visible: &[ToolDescriptor]) -> Selection {
        let chosen = self
            .handler
            .select(&call_at(&self.conversation, &scope.agent, None), visible)
            .await;
        Selection {
            declared: chosen.declared,
            searchable: chosen.searchable,
        }
    }
}

/// The window the default offer reads: the kernel's, once there is one.
#[derive(Debug, Default)]
pub struct WindowValue(std::sync::atomic::AtomicU64);

/// See [`WindowValue`].
pub type WindowCell = Arc<WindowValue>;

impl WindowValue {
    /// The window, in tokens.
    #[must_use]
    pub fn get(&self) -> u64 {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Set it.
    pub fn set(&self, tokens: u64) {
        self.0.store(tokens, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Orrery's default offer (decision 0118 §1): core's tools always declared,
/// and any other group declared until its definitions pass `tools.deferAt` of
/// the window. Behind the same trait as a named selector.
pub struct DefaultOffer {
    /// `tools.deferAt`.
    pub defer_at: f64,
    /// Groups set `deferred = false`: declared whatever they cost.
    pub declared: HashSet<String>,
    /// The window in force, in tokens.
    pub window: Arc<dyn Fn() -> u64 + Send + Sync>,
}

/// The groups that are always declared.
const ALWAYS_DECLARED: &[&str] = &[
    "builtin",
    orrery_tools::core_tools::TOOLS_EXT,
    orrery_tools::core_tools::CONTEXT_EXT,
    orrery_tools::core_tools::SKILL_EXT,
    orrery_agents::TOOLS_EXT,
];

#[async_trait]
impl ToolSelector for DefaultOffer {
    /// With no tool to group by, everything is declared.
    async fn select(&self, scope: &AgentScope, visible: &[ToolDescriptor]) -> Selection {
        DeclareAll.select(scope, visible).await
    }

    async fn select_offered(&self, _scope: &AgentScope, visible: &[Offered]) -> Selection {
        let limit = (self.window)() as f64 * self.defer_at;
        let mut sizes: HashMap<&str, u64> = HashMap::new();
        for tool in visible {
            let chars = serde_json::to_string(&tool.descriptor).map_or(0, |s| s.len()) as u64;
            *sizes.entry(tool.r#ref.ext.as_str()).or_default() += chars.div_ceil(4);
        }
        let mut selection = Selection::default();
        for tool in visible {
            let group = tool.r#ref.ext.as_str();
            let over = limit > 0.0 && sizes.get(group).copied().unwrap_or(0) as f64 > limit;
            if over && !ALWAYS_DECLARED.contains(&group) && !self.declared.contains(group) {
                selection.searchable.push(tool.descriptor.name.clone());
            } else {
                selection.declared.push(tool.descriptor.name.clone());
            }
        }
        selection
    }
}

tokio::task_local! {
    /// Set while the offer itself is computed: the visible set unnarrowed by
    /// last turn's choice.
    static RAW: ();
}

/// Core's offer filter, narrowed to what this turn's offer declared.
///
/// Before an agent's first offer is computed, every visible tool but a
/// deferred server's is declared, and `tools.search` is not.
pub struct OfferGate {
    core: Arc<CoreTools>,
    /// Extension ids whose tools are searchable, never declared.
    deferred: HashSet<String>,
    declared: RwLock<HashMap<String, HashSet<ToolRef>>>,
}

impl std::fmt::Debug for OfferGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OfferGate")
            .field("deferred", &self.deferred)
            .finish_non_exhaustive()
    }
}

impl OfferGate {
    /// Over `core`, with these extensions' tools deferred.
    #[must_use]
    pub fn new(core: Arc<CoreTools>, deferred: impl IntoIterator<Item = String>) -> Self {
        Self {
            core,
            deferred: deferred.into_iter().collect(),
            declared: RwLock::default(),
        }
    }

    fn is_deferred(&self, r#ref: &ToolRef) -> bool {
        self.deferred.contains(r#ref.ext.as_str())
    }

    /// Whether `scope`'s agent has had an offer.
    #[must_use]
    pub fn has_offer(&self, agent: &str) -> bool {
        self.declared.read().contains_key(agent)
    }

    /// Compute `scope`'s offer for its next turn, with `selector`.
    pub async fn begin_turn(
        &self,
        registry: &Registry,
        scope: &AgentScope,
        selector: &dyn ToolSelector,
    ) {
        let mut offer = RAW.scope((), registry.offer(scope, selector)).await;
        let (keep, moved): (Vec<Offered>, Vec<Offered>) = offer
            .declared
            .drain(..)
            .partition(|o| !self.is_deferred(&o.r#ref));
        offer.declared = keep;
        offer.searchable.extend(moved);
        // Found and used before a checkpoint: declared from then on.
        let kept = self.core.kept(&scope.agent);
        if !kept.is_empty() {
            let (declared, searchable): (Vec<Offered>, Vec<Offered>) = offer
                .searchable
                .drain(..)
                .partition(|o| kept.contains(&o.r#ref));
            offer.declared.extend(declared);
            offer.searchable = searchable;
        }
        let search = search_ref();
        if !offer.searchable.is_empty() && !offer.declared.iter().any(|o| o.r#ref == search) {
            if let Some(e) = registry.entry(&search) {
                offer.declared.push(Offered {
                    descriptor: ToolDescriptor {
                        name: search.to_string(),
                        description: e.spec.description.clone(),
                        input_schema: e.spec.input_schema.clone(),
                        atomic: e.spec.atomic,
                    },
                    r#ref: search,
                });
            }
        }
        self.core.begin_turn(&scope.agent, &offer);
        let declared = offer.declared.iter().map(|o| o.r#ref.clone()).collect();
        self.declared.write().insert(scope.agent.clone(), declared);
    }
}

impl OfferFilter for OfferGate {
    fn offered(&self, scope: &AgentScope, r#ref: &ToolRef) -> bool {
        let raw = RAW.try_with(|()| ()).is_ok();
        if *r#ref == search_ref() {
            return !raw
                && self
                    .declared
                    .read()
                    .get(&scope.agent)
                    .is_some_and(|d| d.contains(r#ref));
        }
        if !self.core.offered(scope, r#ref) {
            return false;
        }
        if raw {
            return true;
        }
        // What a search found is callable until the next checkpoint.
        if self.core.is_found(&scope.agent, r#ref) {
            return true;
        }
        match self.declared.read().get(&scope.agent) {
            Some(declared) => declared.contains(r#ref),
            None => !self.is_deferred(r#ref),
        }
    }

    fn searchable(&self, scope: &AgentScope) -> Vec<ToolDescriptor> {
        self.core.searchable(&scope.agent)
    }
}

/// Refuses a model's call to a searchable tool no `tools.search` found. A person's
/// command, a client or an extension names its tool outright, and policy still checks it.
pub struct SearchGate {
    core: Arc<CoreTools>,
    inner: Arc<dyn ToolHost>,
}

impl SearchGate {
    /// `inner`, behind the check.
    #[must_use]
    pub fn new(core: Arc<CoreTools>, inner: Arc<dyn ToolHost>) -> Self {
        Self { core, inner }
    }
}

#[async_trait]
impl ToolHost for SearchGate {
    async fn call(
        &self,
        r#ref: &ToolRef,
        input: Value,
        ctx: &CallCtx,
    ) -> Result<Outcome, ToolError> {
        let model = matches!(ctx.subject, Subject::Agent | Subject::SubAgent(_));
        if let Some(reason) = model
            .then(|| self.core.check(&ctx.scope.agent, r#ref).err())
            .flatten()
        {
            return Ok(Outcome::Denied {
                rule: orrery_proto::RuleId::new(),
                reason,
            });
        }
        self.inner.call(r#ref, input, ctx).await
    }
}

/// What changes at a turn boundary: the next offer, and the sections a
/// handler renders.
pub struct TurnBoundary {
    kernel: OnceLock<Weak<Kernel>>,
    offer: Option<(Arc<OfferGate>, Arc<dyn ToolSelector>)>,
    /// A named selector is asked once per turn (decision 0082 §4); Orrery's
    /// default only at the start and at a checkpoint, so it leaves the cache
    /// alone between (decision 0118 §1).
    every_turn: bool,
    sections: Option<Arc<Sections>>,
    deadline: Duration,
    /// What the default offer measures against, kept to the model in force.
    window: Option<WindowCell>,
}

impl TurnBoundary {
    /// With the offer to recompute and the sections to render, either one
    /// optional; a selector has `deadline` to answer.
    #[must_use]
    pub fn new(
        offer: Option<(Arc<OfferGate>, Arc<dyn ToolSelector>)>,
        every_turn: bool,
        sections: Option<Arc<Sections>>,
        deadline: Duration,
    ) -> Self {
        Self {
            kernel: OnceLock::new(),
            offer,
            every_turn,
            sections,
            deadline,
            window: None,
        }
    }

    /// Keep `window` to the kernel's at each offer: at build the kernel may have
    /// no provider yet, and a `/model` changes it.
    #[must_use]
    pub fn with_window(mut self, window: WindowCell) -> Self {
        self.window = Some(window);
        self
    }

    /// The kernel whose registry the offer is computed over.
    pub fn attach(&self, kernel: &Arc<Kernel>) {
        let _ = self.kernel.set(Arc::downgrade(kernel));
    }

    /// Compute `scope`'s offer now: the start, a checkpoint.
    pub async fn settle_offer(&self, scope: &AgentScope) {
        if let (Some((gate, selector)), Some(kernel)) =
            (&self.offer, self.kernel.get().and_then(Weak::upgrade))
        {
            if let Some(window) = &self.window {
                window.set(kernel.window_tokens());
            }
            let registry = kernel.registry();
            let bounded = Bounded {
                inner: selector.clone(),
                deadline: self.deadline,
            };
            gate.begin_turn(&registry, scope, &bounded).await;
        }
    }

    /// What `agent` can find by search, by tool.
    #[must_use]
    pub fn searchable(&self, agent: &str) -> Vec<ToolRef> {
        self.offer
            .as_ref()
            .map(|(gate, _)| gate.core.searchable_refs(agent))
            .unwrap_or_default()
    }

    /// What a resumed branch already found.
    pub fn seed_found(&self, agent: &str, names: &[String]) {
        if let Some((gate, _)) = &self.offer {
            gate.core.seed_found(agent, names);
        }
    }

    /// What a resumed branch kept across its last checkpoint.
    pub fn seed_kept(&self, agent: &str, names: &[String]) {
        if let Some((gate, _)) = &self.offer {
            gate.core.seed_kept(agent, names);
        }
    }

    /// A checkpoint: what `agent` found and used stays declared.
    pub fn checkpoint(&self, agent: &str, used: &HashSet<String>) {
        if let Some((gate, _)) = &self.offer {
            gate.core.checkpoint(agent, used);
        }
    }

    /// Prepare `scope`'s next turn.
    pub async fn prepare(&self, scope: &AgentScope) {
        let first = self
            .offer
            .as_ref()
            .is_some_and(|(gate, _)| !gate.has_offer(&scope.agent));
        if self.every_turn || first {
            self.settle_offer(scope).await;
        }
        if let Some(sections) = &self.sections {
            sections.refresh(&scope.agent).await;
        }
    }
}

#[async_trait]
impl LifecycleHandler for TurnBoundary {
    fn at(&self) -> LifecyclePoint {
        LifecyclePoint::TurnEnd
    }

    fn name(&self) -> &str {
        "core.turn-boundary"
    }

    async fn run(&self, ctx: &LifecycleCtx) -> Result<(), LifecycleError> {
        self.prepare(&ctx.agent).await;
        Ok(())
    }
}

/// A selector that must answer within a deadline; otherwise every visible
/// tool is declared.
struct Bounded {
    inner: Arc<dyn ToolSelector>,
    deadline: Duration,
}

#[async_trait]
impl ToolSelector for Bounded {
    async fn select(&self, scope: &AgentScope, visible: &[ToolDescriptor]) -> Selection {
        match tokio::time::timeout(self.deadline, self.inner.select(scope, visible)).await {
            Ok(selection) => selection,
            Err(_) => {
                tracing::warn!(target: "orrery.harness.tools", "the tool selector did not answer in time; every visible tool is declared");
                DeclareAll.select(scope, visible).await
            }
        }
    }

    async fn select_offered(&self, scope: &AgentScope, visible: &[Offered]) -> Selection {
        match tokio::time::timeout(self.deadline, self.inner.select_offered(scope, visible)).await {
            Ok(selection) => selection,
            Err(_) => {
                tracing::warn!(target: "orrery.harness.tools", "the tool selector did not answer in time; every visible tool is declared");
                Selection {
                    declared: visible.iter().map(|o| o.descriptor.name.clone()).collect(),
                    searchable: Vec::new(),
                }
            }
        }
    }
}
