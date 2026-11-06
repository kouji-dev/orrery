//! Hooks an extension answers itself (plan 40 W2.1): interceptors (decision
//! 0081), a context builder and per-pass sections (0080), memory and
//! compactors (0080), a tool selector (0082) and an MCP connector (0084).
//!
//! Each is registered through [`ExtCtx`] with a [`Disposer`], like a policy or
//! a router, and found by name in the [`ExtRegistry`]. A process extension's
//! host registers an RPC-backed handler under the same traits, so the harness
//! never tells the two apart.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use async_trait::async_trait;
use orrery_proto::{Outcome, ToolDescriptor};
use serde_json::Value;

use crate::context::{ContextEdit, ContextSectionDecl, ContextView, EntryId};
use crate::intercept::{
    InterceptFilter, InterceptMode, InterceptRule, PHASES, ToolBefore, WirePhase,
};
use crate::offer::{Disposer, Ext, ExtCtx, ExtRegistry, RegisterError};
use crate::wire::{CallAt, ToolSelection, VerdictWire};

/// One interceptor at one point. The payload is the point's
/// [`WirePhase::Payload`] as JSON; a rewrite answers the same shape.
#[async_trait]
pub trait InterceptorHandler: Send + Sync {
    /// Decide on `payload`, at `at`.
    async fn run(&self, at: &CallAt, payload: Value) -> VerdictWire;
}

/// A context builder, selected with `context = "<name>"`: edits to the
/// history part of each pass.
#[async_trait]
pub trait ContextBuilderHandler: Send + Sync {
    /// The edits to this pass of `view`.
    async fn build(&self, at: &CallAt, view: ContextView) -> Vec<ContextEdit> {
        let _ = (at, view);
        Vec::new()
    }

    /// Whether it edits passes: `false` sends it no view, at no cost.
    fn builds(&self) -> bool {
        true
    }

    /// Whether it answers the top (decision 0115 §5): `false` is never asked.
    fn answers_top(&self) -> bool {
        false
    }

    /// Whether to ask at every turn boundary, not only at the start and at a
    /// checkpoint.
    fn every_turn(&self) -> bool {
        false
    }

    /// The top's sections in the order to send them, or `None` to keep them.
    async fn top(
        &self,
        at: &CallAt,
        ask: crate::wire::ContextTopParams,
    ) -> Option<Vec<crate::wire::TopSection>> {
        let _ = (at, ask);
        None
    }
}

/// A per-pass context section answered by code, not read from state.
#[async_trait]
pub trait ContextSectionHandler: Send + Sync {
    /// Its text this pass; `None`, nothing.
    async fn render(&self, at: &CallAt) -> Option<String>;
}

/// A memory, selected with `memory = "<name>"`: what core's `memory.*` tools
/// and automatic recall reach.
#[async_trait]
pub trait MemoryHandler: Send + Sync {
    /// Keep `text` in `scope`; the id `forget` names it by.
    async fn save(&self, at: &CallAt, text: &str, scope: &str) -> Result<String, String>;
    /// What matches `query`, in `scope` or every scope the caller may read.
    async fn search(
        &self,
        at: &CallAt,
        query: &str,
        scope: Option<&str>,
    ) -> Result<Vec<Value>, String>;
    /// Drop what `save` answered `id` for.
    async fn forget(&self, at: &CallAt, id: &str) -> Result<(), String>;
    /// Automatic recall at turn start. By default, nothing.
    async fn recall(&self, _at: &CallAt, _query: &str) -> Result<Vec<Value>, String> {
        Ok(Vec::new())
    }
}

/// A compactor, selected with `compactor = "<name>"`.
#[async_trait]
pub trait CompactorHandler: Send + Sync {
    /// Compact as the kernel's `plan` says; answers the kernel's `Compacted`.
    /// `upto`, `focus` and `instructions` are what the model asked for, when
    /// it did.
    async fn compact(
        &self,
        at: &CallAt,
        plan: Value,
        upto: Option<EntryId>,
        focus: Option<String>,
        instructions: Option<String>,
    ) -> Result<Value, String>;
}

/// A tool selector, selected with `[tools] selector = "<name>"`: how the
/// visible set is offered, once per turn.
#[async_trait]
pub trait ToolSelectorHandler: Send + Sync {
    /// Split `visible` into declared and searchable.
    async fn select(&self, at: &CallAt, visible: &[ToolDescriptor]) -> ToolSelection;
}

/// An MCP connector: how servers are reached, in place of core's.
#[async_trait]
pub trait McpConnectorHandler: Send + Sync {
    /// Connect the server its `[mcp_servers.<name>]` table describes; the
    /// link names the connection.
    async fn connect(&self, server: &Value) -> Result<String, String>;
    /// The tools it lists.
    async fn tools(&self, link: &str) -> Result<Vec<ToolDescriptor>, String>;
    /// One call, already policy-checked.
    async fn call(&self, link: &str, tool: &str, input: Value, at: &CallAt) -> Outcome;
    /// The prompts it lists. By default, none.
    async fn prompts(&self, _link: &str) -> Result<Vec<Value>, String> {
        Ok(Vec::new())
    }
    /// The resources it lists. By default, none.
    async fn resources(&self, _link: &str) -> Result<Vec<Value>, String> {
        Ok(Vec::new())
    }
    /// Drop the connection.
    async fn disconnect(&self, _link: &str) {}
}

/// One registered interceptor, as [`ExtRegistry::interceptors_at`] lists it.
#[derive(Clone)]
pub struct Interceptor {
    /// The extension.
    pub ext: String,
    /// Its name, unique within the extension.
    pub name: String,
    /// The point.
    pub phase: &'static str,
    /// Chain or gate.
    pub mode: InterceptMode,
    /// Which calls reach it.
    pub filter: InterceptFilter,
    /// What answers.
    pub handler: Arc<dyn InterceptorHandler>,
    seq: u64,
}

impl std::fmt::Debug for Interceptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Interceptor")
            .field("ext", &self.ext)
            .field("name", &self.name)
            .field("phase", &self.phase)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

type Section = (ContextSectionDecl, Option<Arc<dyn ContextSectionHandler>>);

/// One context section, as [`ExtRegistry::sections`] lists it: `(ext, decl,
/// handler)`.
pub type SectionEntry = (
    String,
    ContextSectionDecl,
    Option<Arc<dyn ContextSectionHandler>>,
);

/// What one extension registered of these hooks.
#[derive(Default)]
pub(crate) struct Hooks {
    interceptors: BTreeMap<String, Interceptor>,
    rules: BTreeMap<u64, InterceptRule>,
    builders: BTreeMap<String, Arc<dyn ContextBuilderHandler>>,
    sections: BTreeMap<String, Section>,
    memories: BTreeMap<String, Arc<dyn MemoryHandler>>,
    compactors: BTreeMap<String, Arc<dyn CompactorHandler>>,
    selectors: BTreeMap<String, Arc<dyn ToolSelectorHandler>>,
    connectors: BTreeMap<String, Arc<dyn McpConnectorHandler>>,
}

/// Register `handler` under `name` in the map `pick` chooses, refusing a name
/// taken there.
fn named<T: ?Sized + Send + Sync + 'static>(
    ctx: &ExtCtx,
    name: &str,
    kind: &str,
    handler: Arc<T>,
    pick: fn(&mut Hooks) -> &mut BTreeMap<String, Arc<T>>,
) -> Result<Disposer, RegisterError> {
    let key = name.to_owned();
    ctx.insert(
        name,
        kind,
        move |e: &mut Ext| {
            let map = pick(&mut e.hooks);
            if map.contains_key(&key) {
                return false;
            }
            map.insert(key, handler);
            true
        },
        move |e, n| {
            pick(&mut e.hooks).remove(n);
        },
    )
}

impl ExtCtx {
    /// An interceptor at one of the five points (decision 0081). A gate only
    /// allows or denies, so it is refused at a point that cannot deny.
    ///
    /// # Errors
    ///
    /// An unknown point, naming the five; a gate where nothing may deny; a
    /// name taken by another of its interceptors.
    pub fn interceptor(
        &self,
        name: &str,
        phase: &str,
        mode: InterceptMode,
        filter: InterceptFilter,
        handler: Arc<dyn InterceptorHandler>,
    ) -> Result<Disposer, RegisterError> {
        let Some(&phase) = PHASES.iter().find(|p| **p == phase) else {
            return Err(RegisterError::BadTool(format!(
                "interceptor `{name}`: no point `{phase}`; the points are {}",
                PHASES.join(", ")
            )));
        };
        if mode == InterceptMode::Gate && phase != ToolBefore::NAME {
            return Err(RegisterError::BadTool(format!(
                "interceptor `{name}`: a gate only denies, and only `{}` may deny; register it as `rewrite`",
                ToolBefore::NAME
            )));
        }
        let entry = Interceptor {
            ext: self.ext.clone(),
            name: name.to_owned(),
            phase,
            mode,
            filter,
            handler,
            seq: self.registry.hook_seq.fetch_add(1, Ordering::Relaxed),
        };
        let key = name.to_owned();
        self.insert(
            name,
            "interceptor",
            move |e| {
                if e.hooks.interceptors.contains_key(&key) {
                    return false;
                }
                e.hooks.interceptors.insert(key, entry);
                true
            },
            |e, n| {
                e.hooks.interceptors.remove(n);
            },
        )
    }

    /// A rule the host applies in process, with no call (decision 0081 §3).
    ///
    /// # Errors
    ///
    /// None today; the `Result` is the shape every registration has.
    pub fn intercept_rule(&self, rule: InterceptRule) -> Result<Disposer, RegisterError> {
        let id = self.registry.hook_seq.fetch_add(1, Ordering::Relaxed);
        self.insert(
            &format!("rule-{id}"),
            "intercept-rule",
            move |e| e.hooks.rules.insert(id, rule).is_none(),
            move |e, _| {
                e.hooks.rules.remove(&id);
            },
        )
    }

    /// A context builder, selected with `context = "<name>"` (decision 0080).
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn context_builder(
        &self,
        name: &str,
        handler: Arc<dyn ContextBuilderHandler>,
    ) -> Result<Disposer, RegisterError> {
        named(self, name, "context-builder", handler, |h| &mut h.builders)
    }

    /// A per-pass context section: read from one of its state keys when the
    /// declaration names one, otherwise answered by `handler`.
    ///
    /// # Errors
    ///
    /// When the name is taken, or the section has neither a state key nor a
    /// handler.
    pub fn context_section(
        &self,
        decl: ContextSectionDecl,
        handler: Option<Arc<dyn ContextSectionHandler>>,
    ) -> Result<Disposer, RegisterError> {
        if decl.from_state.is_none() && handler.is_none() {
            return Err(RegisterError::BadTool(format!(
                "context section `{}` has no state key and no handler: give it one of them",
                decl.name
            )));
        }
        let name = decl.name.clone();
        let key = name.clone();
        self.insert(
            &name,
            "context-section",
            move |e| {
                if e.hooks.sections.contains_key(&key) {
                    return false;
                }
                e.hooks.sections.insert(key, (decl, handler));
                true
            },
            |e, n| {
                e.hooks.sections.remove(n);
            },
        )
    }

    /// A memory, selected with `memory = "<name>"`.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn memory(
        &self,
        name: &str,
        handler: Arc<dyn MemoryHandler>,
    ) -> Result<Disposer, RegisterError> {
        named(self, name, "memory", handler, |h| &mut h.memories)
    }

    /// A compactor, selected with `compactor = "<name>"`.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn compactor(
        &self,
        name: &str,
        handler: Arc<dyn CompactorHandler>,
    ) -> Result<Disposer, RegisterError> {
        named(self, name, "compactor", handler, |h| &mut h.compactors)
    }

    /// A tool selector, selected with `[tools] selector = "<name>"`.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn tool_selector(
        &self,
        name: &str,
        handler: Arc<dyn ToolSelectorHandler>,
    ) -> Result<Disposer, RegisterError> {
        named(self, name, "tool-selector", handler, |h| &mut h.selectors)
    }

    /// An MCP connector (decision 0084).
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn mcp_connector(
        &self,
        name: &str,
        handler: Arc<dyn McpConnectorHandler>,
    ) -> Result<Disposer, RegisterError> {
        named(self, name, "mcp-connector", handler, |h| &mut h.connectors)
    }
}

impl ExtRegistry {
    /// Find `name` — `<name>` when one extension has it, or `<ext>.<name>` —
    /// in the map `pick` chooses; otherwise every name there is.
    fn lookup<T: ?Sized>(
        &self,
        name: &str,
        pick: fn(&Hooks) -> &BTreeMap<String, Arc<T>>,
    ) -> Result<Arc<T>, Vec<String>> {
        let exts = self.exts.read();
        let (ext, short) = name
            .split_once('.')
            .map_or((None, name), |(e, n)| (Some(e), n));
        let found: Vec<Arc<T>> = exts
            .iter()
            .filter(|(e, _)| ext.is_none_or(|x| x == e.as_str()))
            .filter_map(|(_, x)| pick(&x.hooks).get(short).cloned())
            .collect();
        match found.as_slice() {
            [one] => Ok(one.clone()),
            _ => Err(exts
                .iter()
                .flat_map(|(e, x)| pick(&x.hooks).keys().map(move |n| format!("{e}.{n}")))
                .collect()),
        }
    }

    /// Every interceptor at `phase`, in registration order across
    /// extensions. The host orders by layer on top of this.
    #[must_use]
    pub fn interceptors_at(&self, phase: &str) -> Vec<Interceptor> {
        let mut all: Vec<Interceptor> = self
            .exts
            .read()
            .values()
            .flat_map(|x| {
                x.hooks
                    .interceptors
                    .values()
                    .filter(|i| i.phase == phase)
                    .cloned()
            })
            .collect();
        all.sort_by_key(|i| i.seq);
        all
    }

    /// Every in-process rule, with its extension, in registration order.
    #[must_use]
    pub fn intercept_rules(&self) -> Vec<(String, InterceptRule)> {
        let mut all: Vec<(u64, String, InterceptRule)> = self
            .exts
            .read()
            .iter()
            .flat_map(|(e, x)| {
                x.hooks
                    .rules
                    .iter()
                    .map(move |(id, r)| (*id, e.clone(), r.clone()))
            })
            .collect();
        all.sort_by_key(|r| r.0);
        all.into_iter().map(|(_, e, r)| (e, r)).collect()
    }

    /// A context builder by name.
    ///
    /// # Errors
    ///
    /// Every builder that exists, when none has that name.
    pub fn context_builder(
        &self,
        name: &str,
    ) -> Result<Arc<dyn ContextBuilderHandler>, Vec<String>> {
        self.lookup(name, |h| &h.builders)
    }

    /// Every context section, in extension then name order: `(ext, decl,
    /// handler)`; the handler is absent for one read from state.
    #[must_use]
    pub fn sections(&self) -> Vec<SectionEntry> {
        self.exts
            .read()
            .iter()
            .flat_map(|(e, x)| {
                x.hooks
                    .sections
                    .values()
                    .map(move |(d, h)| (e.clone(), d.clone(), h.clone()))
            })
            .collect()
    }

    /// A memory by name.
    ///
    /// # Errors
    ///
    /// Every memory that exists, when none has that name.
    pub fn memory(&self, name: &str) -> Result<Arc<dyn MemoryHandler>, Vec<String>> {
        self.lookup(name, |h| &h.memories)
    }

    /// A compactor by name.
    ///
    /// # Errors
    ///
    /// Every compactor that exists, when none has that name.
    pub fn compactor(&self, name: &str) -> Result<Arc<dyn CompactorHandler>, Vec<String>> {
        self.lookup(name, |h| &h.compactors)
    }

    /// A tool selector by name.
    ///
    /// # Errors
    ///
    /// Every selector that exists, when none has that name.
    pub fn tool_selector(&self, name: &str) -> Result<Arc<dyn ToolSelectorHandler>, Vec<String>> {
        self.lookup(name, |h| &h.selectors)
    }

    /// An MCP connector by name.
    ///
    /// # Errors
    ///
    /// Every connector that exists, when none has that name.
    pub fn mcp_connector(&self, name: &str) -> Result<Arc<dyn McpConnectorHandler>, Vec<String>> {
        self.lookup(name, |h| &h.connectors)
    }
}
