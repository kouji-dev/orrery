//! Core's own tools: `tools.search` (decisions 0082 §3, 0118), `skill.load`
//! (decision 0117), `memory.save`,
//! `memory.search`, `memory.forget` and `context.compact` (decision 0080),
//! `ui.show` and `ui.hide` (decision 0088: searchable, never declared; the
//! harness puts [`UI_EXT`] behind the search).
//!
//! Core owns their names and inputs, so a prompt or a skill does not change
//! when the implementation does (invariant 4). The memory tools are answered
//! by whatever implements [`MemoryTools`] — the memory extension chosen with
//! `memory = "<name>"` — and `context.compact` by the compactor, through
//! [`CompactTool`]. A tool with nothing bound is not offered.
//!
//! Wiring, like the agent tools:
//!
//! 1. [`CoreTools::register`] into the registry;
//! 2. [`Registry::with_offer`](crate::Registry::with_offer) with the
//!    `Arc<CoreTools>`, so unbound tools are not offered;
//! 3. [`CoreTools::host`] around the host, so their calls land here after
//!    the registry's dispatch checked them;
//! 4. each turn, [`CoreTools::begin_turn`] with that turn's
//!    [`Offer`], and [`CoreTools::check`] before dispatching a call.

use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use indexmap::IndexMap;
use orrery_proto::{
    AgentScope, Aspect, Capability, ExtId, Layer, Outcome, Placement, Surface, ToolDescriptor,
    ToolRef,
};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::dispatch::{CallCtx, ToolHost};
use crate::error::ToolError;
use crate::offer::Offer;
use crate::registry::{OfferFilter, Registry, ToolSpec};

/// How many results one `tools.search` returns when it does not say.
const SEARCH_LIMIT: usize = 5;
/// How many one may ask for.
const SEARCH_MOST: usize = 20;

/// The extension id core's tool search is registered under.
pub const TOOLS_EXT: &str = "tools";
/// The extension id the memory tools are registered under.
pub const MEMORY_EXT: &str = "memory";
/// The extension id `context.compact` is registered under.
pub const CONTEXT_EXT: &str = "context";

/// The extension id `ui.show` and `ui.hide` are registered under.
pub const UI_EXT: &str = "ui";

/// The extension id `skill.load` is registered under.
pub const SKILL_EXT: &str = "skill";

/// `tools.search`.
#[must_use]
pub fn search_ref() -> ToolRef {
    tool_ref(TOOLS_EXT, "search")
}

fn tool_ref(ext: &str, name: &str) -> ToolRef {
    ToolRef {
        ext: ExtId::new(ext).expect("core's extension ids are valid"),
        name: name.to_owned(),
    }
}

/// One memory, as `memory.search` returns it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryHit {
    /// What `memory.forget` takes.
    pub id: String,
    /// What was kept.
    pub text: String,
    /// Where it is kept.
    pub scope: String,
}

/// The memory tools, answered by the chosen memory extension.
///
/// Each call has already passed the policy for its aspect —
/// [`CoreTools::capability`] names it — before it reaches here.
#[async_trait]
pub trait MemoryTools: Send + Sync {
    /// `memory.save {text, scope}`: keep `text`, answer its id.
    async fn save(&self, ctx: &CallCtx, text: String, scope: String) -> Result<String, String>;
    /// `memory.search {query, scope?}`: what was kept that matches.
    async fn search(
        &self,
        ctx: &CallCtx,
        query: String,
        scope: Option<String>,
    ) -> Result<Vec<MemoryHit>, String>;
    /// `memory.forget {id}`: drop one memory.
    async fn forget(&self, ctx: &CallCtx, id: String) -> Result<(), String>;
}

/// What `context.compact` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactRequest {
    /// The last entry the summary stands in for; absent, everything so far.
    #[serde(default)]
    pub upto: Option<String>,
    /// What the summary must keep.
    #[serde(default)]
    pub focus: Option<String>,
    /// Added to the summariser's prompt for this one compaction.
    #[serde(default)]
    pub instructions: Option<String>,
}

/// What `skill.load` answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedSkill {
    /// Its name.
    pub name: String,
    /// Its body, or `None` when it is already loaded.
    pub body: Option<String>,
    /// Its folder: `references/` and `scripts/` are under it.
    pub folder: String,
}

/// `skill.load`, answered by the skills in force (decision 0117 §4).
pub trait SkillTools: Send + Sync {
    /// Whether `agent` has a skill to load: otherwise the tool is not offered.
    fn any(&self, agent: &str) -> bool;
    /// Load `name` for `agent`.
    ///
    /// # Errors
    ///
    /// The refusal, worded for the model.
    fn load(&self, agent: &str, name: &str) -> Result<LoadedSkill, String>;
}

/// `context.compact`, answered by the compactor the kernel uses at overflow.
#[async_trait]
pub trait CompactTool: Send + Sync {
    /// Compact the caller's branch; answer what the model is told it became.
    async fn compact(&self, ctx: &CallCtx, request: CompactRequest) -> Result<String, String>;
}

/// What `ui.show` is given (decision 0088 §1).
#[derive(Clone, Debug, PartialEq, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShowRequest {
    /// Its id: the same id replaces in place, a new placement moves it.
    pub id: String,
    /// Where it goes: `inline`, `footer`, `band`, `pane.left`, `pane.right` or `hidden`.
    pub placement: Placement,
    /// What it shows: a fixed tree. Exactly one of `surface`, `component`
    /// or `structure`.
    #[serde(default)]
    pub surface: Option<Surface>,
    /// Or a component an extension declared, by `<ext>.<name>`, filled with `data`.
    #[serde(default)]
    pub component: Option<String>,
    /// Or an inline structure over the catalog (decision 0092), filled with `data`.
    #[serde(default)]
    #[schemars(with = "Option<serde_json::Map<String, Value>>")]
    pub structure: Option<Value>,
    /// The data a `component` or `structure` binds: one JSON object.
    #[serde(default)]
    #[schemars(with = "Option<serde_json::Map<String, Value>>")]
    pub data: Option<Value>,
    /// What a client that cannot draw `surface` draws instead: core kinds only.
    #[serde(default)]
    pub fallback: Option<Surface>,
    /// The label drawn above it.
    #[serde(default)]
    pub title: Option<String>,
}

/// `ui.show` and `ui.hide`, answered by the host's one placement path.
pub trait UiTools: Send + Sync {
    /// Place `request` for the agent.
    ///
    /// # Errors
    ///
    /// The refusal, worded for the model with the fix.
    fn show(&self, ctx: &CallCtx, request: ShowRequest) -> Result<(), String>;
    /// Remove what the agent placed under `id`.
    ///
    /// # Errors
    ///
    /// The refusal, worded for the model with the fix.
    fn hide(&self, ctx: &CallCtx, id: String) -> Result<(), String>;
}

/// What one agent's offer put behind the search, and what it found. Found
/// stays until a checkpoint (decision 0118 §4).
#[derive(Debug, Default)]
struct Turn {
    searchable: Vec<(ToolRef, ToolDescriptor)>,
    found: HashSet<ToolRef>,
    /// Found and used before the last checkpoint: declared from then on.
    kept: HashSet<ToolRef>,
}

/// Core's tools for one session: their bindings and the search's turn state.
#[derive(Default)]
pub struct CoreTools {
    memory: RwLock<Option<Arc<dyn MemoryTools>>>,
    compact: RwLock<Option<Arc<dyn CompactTool>>>,
    ui: RwLock<Option<Arc<dyn UiTools>>>,
    skills: RwLock<Option<Arc<dyn SkillTools>>>,
    /// Per agent: a sub-agent's turn is not its parent's.
    turns: Mutex<IndexMap<String, Turn>>,
}

impl std::fmt::Debug for CoreTools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoreTools")
            .field("memory", &self.memory.read().is_some())
            .field("compact", &self.compact.read().is_some())
            .field("ui", &self.ui.read().is_some())
            .finish_non_exhaustive()
    }
}

impl CoreTools {
    /// Nothing bound: only `tools.search` can be offered.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The tools, by extension id.
    #[must_use]
    pub fn specs() -> Vec<(ExtId, ToolSpec)> {
        let scope = json!({
            "type": "string",
            "enum": ["turn", "branch", "workflow", "session", "project", "workspace", "global"],
            "description": "Where the memory is kept, narrowest first."
        });
        let ext = |id: &str| ExtId::new(id).expect("core's extension ids are valid");
        vec![
            (
                ext(TOOLS_EXT),
                ToolSpec::new("search")
                    .described("Find tools that are available but not loaded. Answers each one's name, description and input schema; what it finds stays callable from your next step on.")
                    .with_schema(json!({
                        "type": "object",
                        "properties": {
                            "query": { "type": "string", "minLength": 1, "description": "Words describing what the tool should do." },
                            "limit": { "type": "integer", "minimum": 1, "maximum": SEARCH_MOST, "description": "How many to answer; 5 by default." }
                        },
                        "required": ["query"],
                        "additionalProperties": false
                    }))
                    .atomic(true),
            ),
            (
                ext(SKILL_EXT),
                ToolSpec::new("load")
                    .described("Load a skill listed in your instructions. Answers its text and its folder, and it stays loaded.")
                    .with_schema(json!({
                        "type": "object",
                        "properties": { "name": { "type": "string", "minLength": 1, "description": "The skill's name, as the list gives it." } },
                        "required": ["name"],
                        "additionalProperties": false
                    }))
                    .atomic(true),
            ),
            (
                ext(MEMORY_EXT),
                ToolSpec::new("save")
                    .described("Keep something for later: a fact, a decision, a preference.")
                    .with_schema(json!({
                        "type": "object",
                        "properties": { "text": { "type": "string", "minLength": 1 }, "scope": scope },
                        "required": ["text", "scope"],
                        "additionalProperties": false
                    }))
                    .atomic(true),
            ),
            (
                ext(MEMORY_EXT),
                ToolSpec::new("search")
                    .described("Find what was kept with memory.save.")
                    .with_schema(json!({
                        "type": "object",
                        "properties": { "query": { "type": "string", "minLength": 1 }, "scope": scope },
                        "required": ["query"],
                        "additionalProperties": false
                    }))
                    .atomic(true),
            ),
            (
                ext(MEMORY_EXT),
                ToolSpec::new("forget")
                    .described("Drop one memory, by the id memory.search gave.")
                    .with_schema(json!({
                        "type": "object",
                        "properties": { "id": { "type": "string", "minLength": 1 } },
                        "required": ["id"],
                        "additionalProperties": false
                    }))
                    .atomic(true),
            ),
            (
                ext(CONTEXT_EXT),
                ToolSpec::new("compact")
                    .described("Replace the conversation so far with a summary, before it overflows. Nothing before the summary reaches you again.")
                    .with_schema(json!({
                        "type": "object",
                        "properties": {
                            "upto": { "type": "string", "description": "The last entry the summary stands in for; default everything so far." },
                            "focus": { "type": "string", "description": "What the summary must keep." },
                            "instructions": { "type": "string", "description": "Added to the summariser's prompt for this compaction." }
                        },
                        "additionalProperties": false
                    })),
            ),
            (
                ext(UI_EXT),
                ToolSpec::new("show")
                    .described(show_description())
                    .with_schema(show_schema())
                    .atomic(true),
            ),
            (
                ext(UI_EXT),
                ToolSpec::new("hide")
                    .described("Take away a surface you placed with ui.show, by its id.")
                    .with_schema(json!({
                        "type": "object",
                        "properties": { "id": { "type": "string", "minLength": 1 } },
                        "required": ["id"],
                        "additionalProperties": false
                    }))
                    .atomic(true),
            ),
        ]
    }

    /// Register every core tool, at the closest layer so no extension's
    /// same-named tool shadows it. Not reserved: their short names
    /// (`search`, `save`) are other extensions' too, under their own ids.
    pub fn register(registry: &mut Registry) {
        for (ext, spec) in Self::specs() {
            registry.register(&ext, Layer::Project, spec);
        }
    }

    /// Bind the memory extension's tools, or unbind with `None`.
    pub fn bind_memory(&self, memory: Option<Arc<dyn MemoryTools>>) {
        *self.memory.write() = memory;
    }

    /// Bind the compactor, or unbind with `None`.
    pub fn bind_compact(&self, compact: Option<Arc<dyn CompactTool>>) {
        *self.compact.write() = compact;
    }

    /// Bind `skill.load`, or unbind with `None`.
    pub fn bind_skills(&self, skills: Option<Arc<dyn SkillTools>>) {
        *self.skills.write() = skills;
    }

    /// Bind `ui.show` and `ui.hide`, or unbind with `None`.
    pub fn bind_ui(&self, ui: Option<Arc<dyn UiTools>>) {
        *self.ui.write() = ui;
    }

    /// `host` with core's tools answered here first.
    #[must_use]
    pub fn host(self: &Arc<Self>, inner: Arc<dyn ToolHost>) -> Arc<dyn ToolHost> {
        Arc::new(WithCoreTools {
            core: self.clone(),
            inner,
        })
    }

    /// The capability a core tool call needs: `mem.write(<scope>)` for
    /// `memory.save`, `mem.read(<scope>)` for `memory.search` (the whole
    /// aspect when no scope is named). `None` for a tool with no aspect of
    /// its own beyond `tool`.
    ///
    /// shortcut: `memory.forget` asks for unscoped `mem.write`, the strictest
    /// form, since the id's scope is the memory extension's to know; pass
    /// the resolved scope once the harness looks it up.
    #[must_use]
    pub fn capability(r#ref: &ToolRef, input: &Value) -> Option<Capability> {
        if r#ref.ext.as_str() != MEMORY_EXT {
            return None;
        }
        let scope = input.get("scope").and_then(Value::as_str);
        let aspect = match r#ref.name.as_str() {
            "save" | "forget" => Aspect::MemWrite,
            "search" => Aspect::MemRead,
            _ => return None,
        };
        Some(match scope {
            Some(s) if r#ref.name != "forget" => Capability::scoped(aspect, [s]),
            _ => Capability::all(aspect),
        })
    }

    /// Take `agent`'s offer: what it puts behind the search. What was found
    /// and is still searchable stays found.
    pub fn begin_turn(&self, agent: &str, offer: &Offer) {
        let mut turns = self.turns.lock();
        let (found, kept) = turns
            .shift_remove(agent)
            .map_or_else(Default::default, |t| (t.found, t.kept));
        let searchable: Vec<(ToolRef, ToolDescriptor)> = offer
            .searchable
            .iter()
            .map(|o| (o.r#ref.clone(), o.descriptor.clone()))
            .collect();
        let found = found
            .into_iter()
            .filter(|f| searchable.iter().any(|(r, _)| r == f))
            .collect();
        turns.insert(
            agent.to_owned(),
            Turn {
                searchable,
                found,
                kept,
            },
        );
    }

    /// A checkpoint: what `agent` found and used stays declared from now on,
    /// and the rest needs a new search (decision 0118 §4).
    pub fn checkpoint(&self, agent: &str, used: &HashSet<String>) {
        let mut turns = self.turns.lock();
        let Some(turn) = turns.get_mut(agent) else {
            return;
        };
        let mut kept: HashSet<ToolRef> = turn.found.drain().collect();
        kept.extend(turn.kept.drain());
        kept.retain(|f| used.contains(&f.to_string()));
        turn.kept = kept;
    }

    /// What stays declared after the last checkpoint.
    #[must_use]
    pub fn kept(&self, agent: &str) -> HashSet<ToolRef> {
        self.turns
            .lock()
            .get(agent)
            .map(|t| t.kept.clone())
            .unwrap_or_default()
    }

    /// Whether `agent` found `tool`.
    #[must_use]
    pub fn is_found(&self, agent: &str, tool: &ToolRef) -> bool {
        self.turns
            .lock()
            .get(agent)
            .is_some_and(|t| t.found.contains(tool) || t.kept.contains(tool))
    }

    /// What `agent` can find by search, found or not.
    #[must_use]
    pub fn searchable(&self, agent: &str) -> Vec<ToolDescriptor> {
        self.turns
            .lock()
            .get(agent)
            .map(|t| t.searchable.iter().map(|(_, d)| d.clone()).collect())
            .unwrap_or_default()
    }

    /// What `agent` can find by search, by tool.
    #[must_use]
    pub fn searchable_refs(&self, agent: &str) -> Vec<ToolRef> {
        self.turns
            .lock()
            .get(agent)
            .map(|t| t.searchable.iter().map(|(r, _)| r.clone()).collect())
            .unwrap_or_default()
    }

    /// Mark what a resumed branch already found, by the names in its searches'
    /// answers.
    pub fn seed_found(&self, agent: &str, names: &[String]) {
        let mut turns = self.turns.lock();
        let turn = turns.entry(agent.to_owned()).or_default();
        for name in names {
            let by_name = turn
                .searchable
                .iter()
                .find(|(_, d)| d.name == *name)
                .map(|(r, _)| r.clone());
            if let Some(tool) = by_name.or_else(|| name.parse::<ToolRef>().ok()) {
                turn.found.insert(tool);
            }
        }
    }

    /// What a resumed branch kept across its last checkpoint.
    pub fn seed_kept(&self, agent: &str, names: &[String]) {
        let mut turns = self.turns.lock();
        let turn = turns.entry(agent.to_owned()).or_default();
        turn.kept
            .extend(names.iter().filter_map(|n| n.parse::<ToolRef>().ok()));
    }

    /// Whether `agent` may call `tool` now.
    ///
    /// # Errors
    ///
    /// The tool is searchable and no `tools.search` found it. The message is
    /// the model's: what to do instead.
    pub fn check(&self, agent: &str, tool: &ToolRef) -> Result<(), String> {
        let turns = self.turns.lock();
        let Some(turn) = turns.get(agent) else {
            return Ok(());
        };
        if turn.found.contains(tool)
            || turn.kept.contains(tool)
            || !turn.searchable.iter().any(|(r, _)| r == tool)
        {
            return Ok(());
        }
        Err(format!(
            "`{tool}` is not loaded. Call `tools.search` with what you need; \
             once it lists `{tool}`, call it from your next step on."
        ))
    }

    /// Search `agent`'s searchable set, and record what was found.
    ///
    /// Each query word scores 2 in a name and 1 in a description or an argument
    /// name, case ignored; the best `limit` come back, ties in offer order.
    #[must_use]
    pub fn search(&self, agent: &str, query: &str, limit: usize) -> Vec<ToolDescriptor> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let mut turns = self.turns.lock();
        let Some(turn) = turns.get_mut(agent) else {
            return Vec::new();
        };
        let mut scored: Vec<(usize, &(ToolRef, ToolDescriptor))> = turn
            .searchable
            .iter()
            .map(|item| {
                let name = format!("{} {}", item.0, item.1.name).to_lowercase();
                let desc = item.1.description.to_lowercase();
                let args = item
                    .1
                    .input_schema
                    .get("properties")
                    .and_then(Value::as_object)
                    .map(|p| {
                        p.keys()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .to_lowercase()
                    })
                    .unwrap_or_default();
                let score = words
                    .iter()
                    .map(|w| {
                        2 * usize::from(name.contains(w))
                            + usize::from(desc.contains(w))
                            + usize::from(args.contains(w))
                    })
                    .sum();
                (score, item)
            })
            .filter(|(score, _)| *score > 0)
            .collect();
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        scored.truncate(limit.clamp(1, SEARCH_MOST));
        let hits: Vec<(ToolRef, ToolDescriptor)> = scored
            .into_iter()
            .map(|(_, (r, d))| (r.clone(), d.clone()))
            .collect();
        turn.found.extend(hits.iter().map(|(r, _)| r.clone()));
        hits.into_iter().map(|(_, d)| d).collect()
    }

    async fn call(&self, r#ref: &ToolRef, input: Value, ctx: &CallCtx) -> Option<Outcome> {
        let str_of = |k: &str| input.get(k).and_then(Value::as_str).map(str::to_owned);
        let outcome = match (r#ref.ext.as_str(), r#ref.name.as_str()) {
            (TOOLS_EXT, "search") => {
                let limit = input
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map_or(SEARCH_LIMIT, |n| n as usize);
                let query = str_of("query").unwrap_or_default();
                let hits = self.search(&ctx.scope.agent, &query, limit);
                let tools: Vec<Value> = hits
                    .into_iter()
                    .map(|d| {
                        json!({
                            "name": d.name,
                            "description": d.description,
                            "input_schema": d.input_schema,
                        })
                    })
                    .collect();
                if tools.is_empty() {
                    ok(json!({
                        "tools": [],
                        "note": format!("Nothing matched `{query}`. Try other words, or carry on without it."),
                    }))
                } else {
                    ok(json!({ "tools": tools }))
                }
            }
            (SKILL_EXT, "load") => {
                let skills = self.skills.read().clone();
                let Some(skills) = skills else {
                    return Some(failed("unbound", "no skills are in force"));
                };
                match skills.load(&ctx.scope.agent, &str_of("name").unwrap_or_default()) {
                    Ok(loaded) => match loaded.body {
                        Some(body) => ok(json!({
                            "skill": loaded.name,
                            "folder": loaded.folder,
                            "text": body,
                        })),
                        None => ok(json!({
                            "skill": loaded.name,
                            "folder": loaded.folder,
                            "note": "Already loaded: it is earlier in this conversation.",
                        })),
                    },
                    Err(why) => failed("skill", why),
                }
            }
            (MEMORY_EXT, name) => {
                let memory = self.memory.read().clone();
                let Some(memory) = memory else {
                    return Some(failed(
                        "unbound",
                        "no memory extension is chosen (`memory = \"<name>\"`)",
                    ));
                };
                let result = match name {
                    "save" => memory
                        .save(
                            ctx,
                            str_of("text").unwrap_or_default(),
                            str_of("scope").unwrap_or_default(),
                        )
                        .await
                        .map(|id| json!({ "id": id })),
                    "search" => memory
                        .search(ctx, str_of("query").unwrap_or_default(), str_of("scope"))
                        .await
                        .map(|hits| json!({ "memories": hits })),
                    "forget" => memory
                        .forget(ctx, str_of("id").unwrap_or_default())
                        .await
                        .map(|()| json!({})),
                    _ => return None,
                };
                result.map_or_else(|e| failed("memory", e), ok)
            }
            (CONTEXT_EXT, "compact") => {
                let compact = self.compact.read().clone();
                let Some(compact) = compact else {
                    return Some(failed("unbound", "no compactor is configured"));
                };
                let request: CompactRequest = serde_json::from_value(input).unwrap_or_default();
                compact
                    .compact(ctx, request)
                    .await
                    .map_or_else(|e| failed("compact", e), |s| ok(Value::String(s)))
            }
            (UI_EXT, name) => {
                let ui = self.ui.read().clone();
                let Some(ui) = ui else {
                    return Some(failed(
                        "unbound",
                        "this host draws nothing: `ui.show` needs a client",
                    ));
                };
                match name {
                    "show" => match serde_json::from_value::<ShowRequest>(input) {
                        Ok(request) => {
                            let said = format!("shown `{}` on {}", request.id, request.placement);
                            ui.show(ctx, request)
                                .map_or_else(|e| failed("ui", e), |()| ok(Value::String(said)))
                        }
                        Err(e) => failed(
                            "ui",
                            format!(
                                "ui.show: {e}. Send {{id, placement, title?}} and one of: `surface` ({{\"kind\": {{\"t\": \"text\", \"value\": \"...\"}}}}, fallback?), `component` + `data`, or `structure` + `data`"
                            ),
                        ),
                    },
                    "hide" => {
                        let id = str_of("id").unwrap_or_default();
                        let said = format!("hidden `{id}`");
                        ui.hide(ctx, id)
                            .map_or_else(|e| failed("ui", e), |()| ok(Value::String(said)))
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(outcome)
    }
}

impl OfferFilter for CoreTools {
    fn offered(&self, _scope: &AgentScope, r#ref: &ToolRef) -> bool {
        match r#ref.ext.as_str() {
            // Declared by `Registry::offer`, and only when something is searchable.
            TOOLS_EXT => r#ref.name != "search",
            SKILL_EXT => self
                .skills
                .read()
                .as_ref()
                .is_some_and(|s| s.any(&_scope.agent)),
            MEMORY_EXT => self.memory.read().is_some(),
            CONTEXT_EXT if r#ref.name == "compact" => self.compact.read().is_some(),
            UI_EXT => self.ui.read().is_some(),
            _ => true,
        }
    }
}

struct WithCoreTools {
    core: Arc<CoreTools>,
    inner: Arc<dyn ToolHost>,
}

#[async_trait]
impl ToolHost for WithCoreTools {
    async fn call(
        &self,
        r#ref: &ToolRef,
        input: Value,
        ctx: &CallCtx,
    ) -> Result<Outcome, ToolError> {
        let core = matches!(
            r#ref.ext.as_str(),
            TOOLS_EXT | MEMORY_EXT | CONTEXT_EXT | UI_EXT | SKILL_EXT
        );
        if core {
            if let Some(outcome) = self.core.call(r#ref, input.clone(), ctx).await {
                return Ok(outcome);
            }
        }
        self.inner.call(r#ref, input, ctx).await
    }
}

/// `ui.show`'s description: what `tools.search` answers, the only place the
/// model reads it (it is never declared), so the catalog's ids and props are
/// here rather than in every prompt.
fn show_description() -> String {
    format!(
        "Put something on the person's screen: in the thread, a pane, the band above the input, or the status line.          The same id replaces it. Keep it small: it stays in your history.
         Send {{id, placement, title?}} and one of: `surface`; `component` (a declared `<ext>.<name>`) + `data`;          or `structure` + `data`: a tree of catalog nodes {{\"type\": \"<id>\", key?, weight?, visible?, ...props}}          whose values may bind the data: {{\"$data\": \"/ptr\"}}, \"${{/ptr}} text\",          a list from data {{\"$data\": \"/items\", \"each\": <node>}}.
         Catalog (prop? = optional): {}",
        catalog_summary()
    )
}

/// `id(prop, prop?)` per catalog id, read from the catalog's own schema so it
/// never drifts from what the host checks.
fn catalog_summary() -> String {
    let schema = serde_json::to_value(schemars::schema_for!(orrery_proto::catalog::Component))
        .unwrap_or_default();
    let variants = schema
        .get("oneOf")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    orrery_proto::CATALOG_IDS
        .iter()
        .map(|id| {
            let variant = variants
                .iter()
                .find(|v| v.pointer("/properties/type/enum/0").and_then(Value::as_str) == Some(id));
            let Some(props) = variant
                .and_then(|v| v.get("properties"))
                .and_then(Value::as_object)
            else {
                return (*id).to_owned();
            };
            let required: Vec<&str> = variant
                .and_then(|v| v.get("required"))
                .and_then(Value::as_array)
                .map(|r| r.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let names: Vec<String> = props
                .keys()
                .filter(|k| *k != "type")
                .map(|k| {
                    if required.contains(&k.as_str()) {
                        k.clone()
                    } else {
                        format!("{k}?")
                    }
                })
                .collect();
            format!("{id}({})", names.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// `ui.show`'s input schema, the surface's from its type (schemars), so
/// dispatch checks every element's props before the host sees it.
fn show_schema() -> Value {
    let mut schema =
        serde_json::to_value(schemars::schema_for!(ShowRequest)).expect("a schema serialises");
    if let Some(map) = schema.as_object_mut() {
        map.remove("$schema");
        map.remove("title");
    }
    schema
}

fn ok(value: Value) -> Outcome {
    Outcome::Ok {
        surface: None,
        value: Some(value),
    }
}

fn failed(code: &str, message: impl Into<String>) -> Outcome {
    Outcome::Failed {
        code: code.to_owned(),
        message: message.into(),
    }
}
