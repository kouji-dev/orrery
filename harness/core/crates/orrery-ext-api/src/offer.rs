//! What an extension offers, registered at runtime (decision 0010).
//!
//! `config.toml` declares an extension and its parameters, nothing more:
//!
//! ```toml
//! [extensions.theme]
//! default = "graphite"
//! ```
//!
//! The extension then registers everything it offers through [`ExtCtx`] —
//! state, tools (each may carry a command, decision 0020), policies, prompt
//! sections — and **every registration returns a [`Disposer`]**. Unloading an
//! extension disposes all of them; hot reload is unload then load.
//!
//! ```
//! # use std::sync::Arc;
//! # use orrery_ext_api::offer::*;
//! # use orrery_ext_api::ToolDef;
//! # use serde_json::{json, Value};
//! struct Toggle;
//! #[async_trait::async_trait]
//! impl ToolHandler for Toggle {
//!     async fn call(&self, _input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
//!         let now = ctx.state_get("current").unwrap_or(json!("light"));
//!         let next = if now == json!("light") { "dark" } else { "light" };
//!         ctx.state_set("current", json!(next))?;
//!         Ok(json!(next))
//!     }
//! }
//! let registry = ExtRegistry::new();
//! let ctx = ExtCtx::new(registry.clone(), "theme", json!({ "default": "light" }));
//! let _state = ctx.state_shared("current", json!("light"), Visibility::Public).unwrap();
//! let _tool = ctx
//!     .tool(ToolDef::new("toggle").described("Switch between light and dark").with_command("theme toggle"), Arc::new(Toggle))
//!     .unwrap();
//! assert_eq!(registry.commands()[0].name, "theme toggle");
//! ```

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Weak};

use async_trait::async_trait;
use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};

/// Who is asking: an agent, the person, a client, or another extension.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Caller {
    /// An agent of the run, by id.
    Agent(String),
    /// The person, through a command or a key.
    Person,
    /// A client, over the wire.
    Client,
    /// Another extension.
    Extension(String),
    /// The extension itself.
    Own(String),
}

impl Caller {
    fn is_own(&self, ext: &str) -> bool {
        matches!(self, Caller::Own(e) if e == ext)
    }
}

/// Who may read a state key besides its extension.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Visibility {
    /// The extension only.
    Private,
    /// Other extensions and agents in the same run.
    Run,
    /// Anyone.
    Public,
}

/// Why a call to an extension's tool failed (decision 0020).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    /// No such tool.
    #[error("no tool `{tool}`: {hint}")]
    NoSuch {
        /// The tool, `<ext>.<name>`.
        tool: String,
        /// What exists instead.
        hint: String,
    },
    /// A wrong argument, naming the field.
    #[error("bad argument `{field}`: {message}")]
    BadArgument {
        /// Which field.
        field: String,
        /// What was wrong.
        message: String,
    },
    /// The policy refused the call.
    #[error("denied: {0}")]
    Denied(String),
    /// The tool ran and failed.
    #[error("{0}")]
    Failed(String),
}

/// Why something could not be registered, or state not read or written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegisterError {
    /// The name is taken by this extension already.
    #[error("`{0}` is already registered by this extension")]
    Taken(String),
    /// A state write of the wrong type, naming the key.
    #[error("state `{key}` holds {expected}, not {got}")]
    WrongType {
        /// The key.
        key: String,
        /// What it holds.
        expected: String,
        /// What was written.
        got: String,
    },
    /// A tool that cannot be registered as declared: its command is
    /// malformed, taken, or cannot take typed text.
    #[error("{0}")]
    BadTool(String),
    /// A read of a key the caller may not see, or that does not exist.
    #[error("no state `{0}` visible here")]
    NoState(String),
    /// A parameter in `[extensions.<id>]` did not fit.
    #[error("[extensions.{ext}] {key}: {message}")]
    BadConfig {
        /// The extension.
        ext: String,
        /// The key.
        key: String,
        /// What was wrong.
        message: String,
    },
}

/// What a tool's handler runs with: who called, and its extension's own
/// state (decision 0020).
pub struct ToolCtx {
    registry: Arc<ExtRegistry>,
    ext: String,
    /// Who called.
    pub caller: Caller,
}

impl ToolCtx {
    /// Read one of the extension's own state keys.
    #[must_use]
    pub fn state_get(&self, key: &str) -> Option<Value> {
        self.registry
            .state_read(&Caller::Own(self.ext.clone()), &self.ext, key)
            .ok()
    }

    /// Write one of the extension's own state keys.
    ///
    /// # Errors
    ///
    /// A write of the wrong type, naming the key.
    pub fn state_set(&self, key: &str, value: Value) -> Result<(), CallError> {
        self.registry
            .state_write(&self.ext, key, value)
            .map_err(|e| CallError::Failed(e.to_string()))
    }

    /// Call a tool, `<ext>.<name>`, as this extension: through the same
    /// checks as any call.
    ///
    /// # Errors
    ///
    /// As [`ExtRegistry::call`].
    pub async fn call(&self, tool: &str, input: Value) -> Result<Value, CallError> {
        self.registry
            .call_tool(&Caller::Extension(self.ext.clone()), tool, input)
            .await
    }

    /// Ask the person a question and wait for the answer (decision 0023): a
    /// choice when `choices` is not empty, free text otherwise. The session
    /// puts it up as any question it asks, in the dock.
    ///
    /// # Errors
    ///
    /// [`CallError::Failed`] when nobody can answer — a non-interactive run —
    /// or the person cancelled. Never a silent default.
    pub async fn ask_person(
        &self,
        question: &str,
        choices: &[String],
    ) -> Result<String, CallError> {
        self.registry
            .ask_person(question, choices)
            .await
            .map_err(CallError::Failed)
    }
}

/// Puts a question to the person and waits for the answer (decision 0023).
/// Implemented by the host that has a person: an interactive session or a
/// client down a pipe. A run with none sets no asker, and a question is
/// refused by name.
#[async_trait]
pub trait PersonAsker: Send + Sync {
    /// Ask `question`; a choice among `choices` when there are some, free
    /// text otherwise. `Err` is why nothing came back, in words.
    async fn ask(&self, question: &str, choices: &[String]) -> Result<String, String>;

    /// Ask with a kind (decision 0083), the params whole. The answer is a
    /// string, or a JSON string for `many` (an array of choices) and `form`
    /// (an object by field). The default draws what [`ask`](Self::ask)
    /// can: `many` answers a list of one, and a `form` is refused by name.
    async fn ask_kind(&self, params: &crate::wire::PersonAskParams) -> Result<String, String> {
        use crate::wire::AskKind;
        let question = params.question.clone();
        match &params.kind {
            None => self.ask(&question, &params.choices).await,
            Some(AskKind::Choose {
                choices,
                many: false,
            }) => self.ask(&question, choices).await,
            Some(AskKind::Choose {
                choices,
                many: true,
            }) => {
                let one = self.ask(&question, choices).await?;
                Ok(serde_json::json!([one]).to_string())
            }
            Some(AskKind::Confirm { detail }) => {
                let question = detail.as_ref().map_or(question.clone(), |d| {
                    format!(
                        "{question}
{d}"
                    )
                });
                self.ask(&question, &["yes".to_owned(), "no".to_owned()])
                    .await
            }
            Some(AskKind::Text { .. }) => self.ask(&question, &[]).await,
            Some(AskKind::Form { .. }) => Err(
                "this host's asker cannot draw a `form`: ask its fields one at a time".to_owned(),
            ),
        }
    }
}

/// The key a tool's result carries a surface under: what a client draws for
/// it, beside the value the model reads (decision 0021's result block).
pub const SURFACE_KEY: &str = "$surface";

/// A tool result drawn as `surface`, whose `value` is what the model reads.
/// Drawn once, where the call is; see [`with_surface_id`] for a block that
/// updates in place.
#[must_use]
pub fn with_surface(value: Value, surface: &orrery_proto::Surface) -> Value {
    json!({ SURFACE_KEY: surface, "value": value })
}

/// A tool result drawn as `surface` under a stable `id` (decision 0025):
/// the first publish of an id draws it, a later one **replaces it in place**
/// in the thread. An attached agent's block uses the agent's id, so the
/// block the host drew while it ran becomes its result.
#[must_use]
pub fn with_surface_id(value: Value, id: &str, surface: &orrery_proto::Surface) -> Value {
    let mut surface = surface.clone();
    surface.id = Some(surface_id(id));
    with_surface(value, &surface)
}

/// The wire id a stable surface id becomes: the same string always gives
/// the same [`SurfaceId`](orrery_proto::SurfaceId), so whoever publishes
/// under it — the extension, or the host drawing the block before the tool
/// returns — addresses one block. A name-based uuid (version 8), from two
/// FNV-1a passes over the string.
#[must_use]
pub fn surface_id(id: &str) -> orrery_proto::SurfaceId {
    let fnv = |seed: u64| {
        id.bytes().fold(seed, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    };
    let hi = fnv(0xcbf2_9ce4_8422_2325);
    let lo = fnv(0x8422_2325_cbf2_9ce4 ^ 0x5375_7266_6163_6531);
    // Version 8 (custom) and the RFC 4122 variant, so it parses as a uuid.
    let hi = (hi & 0xffff_ffff_ffff_0fff) | 0x0000_0000_0000_8000;
    let lo = (lo & 0x3fff_ffff_ffff_ffff) | 0x8000_0000_0000_0000;
    let text = format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        hi >> 32,
        (hi >> 16) & 0xffff,
        hi & 0xffff,
        lo >> 48,
        lo & 0xffff_ffff_ffff
    );
    text.parse().unwrap_or_default()
}

/// A tool's result, split into what the model reads and what a client
/// draws, when the tool gave one ([`with_surface`]).
#[must_use]
pub fn split_surface(result: Value) -> (Value, Option<orrery_proto::Surface>) {
    let Value::Object(mut map) = result else {
        return (result, None);
    };
    let Some(raw) = map.remove(SURFACE_KEY) else {
        return (Value::Object(map), None);
    };
    match serde_json::from_value::<orrery_proto::Surface>(raw) {
        Ok(surface) => (map.remove("value").unwrap_or(Value::Null), Some(surface)),
        Err(_) => (Value::Object(map), None),
    }
}

/// The custom surface an attached agent's result is drawn as (decision
/// 0021): `{ name, state, ms, text }`, folded to `▸ code-reviewer · done ·
/// 12s` over its first line. Every client draws it; one that cannot gets the
/// text as the fallback.
pub const AGENT_RESULT_KIND: &str = "orrery.agent-result";

/// An attached agent's result block: `state` is `done`, `failed` or
/// `cancelled`; `ms` how long it took.
#[must_use]
pub fn agent_result_surface(name: &str, state: &str, ms: u64, text: &str) -> orrery_proto::Surface {
    use orrery_proto::{Surface, SurfaceKind};
    Surface::new(SurfaceKind::Custom {
        kind: AGENT_RESULT_KIND.to_owned(),
        payload: json!({ "name": name, "state": state, "ms": ms, "text": text }),
        fallback: Some(Box::new(Surface::new(SurfaceKind::Markdown {
            value: text.to_owned(),
            complete: true,
        }))),
    })
}

/// Runs one of an extension's tools (decision 0020).
#[async_trait]
pub trait ToolHandler: Send + Sync {
    /// Do it. `input` has passed the tool's schema and every check.
    async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError>;
}

/// Dispatches a tool call through the harness's registry, with every check
/// a model's call gets (decision 0020 §2). The harness sets it; without one
/// (a test with a bare registry) a call runs the handler after the schema's
/// required fields are checked.
#[async_trait]
pub trait ToolDispatch: Send + Sync {
    /// Call `tool` (`<ext>.<name>`) as `caller`.
    async fn dispatch(&self, caller: &Caller, tool: &str, input: Value)
    -> Result<Value, CallError>;
}

/// What a sub-agent extension asks core for (decision 0009 section 2).
///
/// Every field only narrows the parent's; core refuses a request that would
/// widen, and its own ceilings apply whatever an extension asks (invariant 13).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpawnRequest {
    /// The task, as the child's first input.
    pub task: String,
    /// A name for its id: `reviewer` makes `reviewer-3`.
    pub name: Option<String>,
    /// The tools it may see, a subset of its parent's.
    pub tools: Option<Vec<String>>,
    /// The model it asks instead of the session's.
    pub model: Option<String>,
    /// Levels it may still grow below itself.
    pub max_depth: Option<u32>,
    /// Children it may have.
    pub max_children: Option<u32>,
    /// Tokens out of its parent's share.
    pub budget_tokens: Option<u64>,
    /// Its own system prompt (decision 0021): after the harness's, never in
    /// place of it. An agent file's body, say.
    pub system_prompt: Option<String>,
    /// Capabilities it asks for, narrowed against its parent's grant.
    pub grant: Option<orrery_proto::GrantSpec>,
    /// How hard it is asked to work, when the request names it.
    pub effort: Option<String>,
    /// What it starts from (decision 0021). `Fresh` is the default; `Fork`
    /// sees its creator's conversation; `Summary` starts fresh from a brief
    /// its creator's model writes (decision 0026).
    pub context: SpawnContext,
    /// Its creator waits for it, through [`AgentsFacade::join`]: its report
    /// goes to that wait, never to the creator's inbox — even if it finishes
    /// before the wait begins (decisions 0014 §3, 0021).
    pub attached: bool,
    /// The system prompt its brief is written with, for
    /// [`SpawnContext::Summary`] (decision 0026): the extension that creates
    /// the agent knows what it needs. `None` uses core's default — the task,
    /// what it owns, what not to touch, how to report. Ignored by the other
    /// contexts.
    pub brief_prompt: Option<String>,
    /// Its turn cap, as the spawn call asked (decision 0029 §2, level 1).
    /// `None` leaves it to the brief, the extension's config, then core's
    /// default of 16.
    pub max_turns: Option<u32>,
    /// Its cost cap in micro-USD, as the spawn call asked (decision 0029 §2,
    /// level 1). A tool argument `max_usd` in dollars is converted with
    /// [`usd_to_micro`].
    pub max_micro_usd: Option<u64>,
    /// The creating extension's configured cap (`[extensions.<id>] maxTurns`,
    /// `maxUsd`; decision 0029 §2, level 3): used where neither the call nor
    /// the brief states one.
    pub config_cap: SpawnCap,
    /// How often, in seconds, a producer waiting on it is woken with a
    /// digest of where it is (decision 0030 §3). `None`: core's default of
    /// 300.
    pub check_in_secs: Option<u64>,
}

/// A sub-agent's cap as one level states it (decision 0029 §2). `None`
/// leaves the field to the next level down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpawnCap {
    /// Turns (model passes).
    pub max_turns: Option<u32>,
    /// Money, in micro-USD.
    pub max_micro_usd: Option<u64>,
}

/// Dollars, as a person or a model writes them (`3.5`), in micro-USD. A
/// negative or non-finite amount is no amount.
#[must_use]
pub fn usd_to_micro(usd: f64) -> Option<u64> {
    (usd.is_finite() && usd >= 0.0).then(|| (usd * 1_000_000.0).round() as u64)
}

/// What a spawned agent starts from (decision 0021).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpawnContext {
    /// Its system prompt and its task: nothing else from its creator.
    #[default]
    Fresh,
    /// A branch of its creator's conversation: it sees what was said.
    Fork,
    /// Fresh, seeded with a brief (decision 0026): one model call on its
    /// creator's conversation, with [`SpawnRequest::brief_prompt`] as the
    /// instruction, writes what it starts from — its task, what it owns, what
    /// not to touch, how to report. Charged to its creator.
    Summary,
}

impl SpawnContext {
    /// Its name, as a request or an agent file spells it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            SpawnContext::Fresh => "fresh",
            SpawnContext::Fork => "fork",
            SpawnContext::Summary => "summary",
        }
    }

    /// From its name.
    ///
    /// # Errors
    ///
    /// A name that is none of them, listing the ones there are.
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "fresh" => Ok(SpawnContext::Fresh),
            "fork" => Ok(SpawnContext::Fork),
            "summary" => Ok(SpawnContext::Summary),
            other => Err(format!("context `{other}`: use fresh, fork or summary")),
        }
    }

    /// Whether this build runs it: all three do since decision 0026. Kept
    /// for a host that runs fewer.
    #[must_use]
    pub fn built(self) -> bool {
        matches!(
            self,
            SpawnContext::Fresh | SpawnContext::Fork | SpawnContext::Summary
        )
    }
}

/// Core's agent tree, as an extension reaches it. Implemented by the host.
#[async_trait]
pub trait AgentsFacade: Send + Sync {
    /// Spawn a child of `parent` in the run. `Err` is why, in words the model
    /// can act on.
    async fn spawn(&self, parent: &str, request: SpawnRequest) -> Result<String, String>;

    /// The run's agents.
    fn list(&self) -> Vec<orrery_proto::AgentInfo>;

    /// Stop the whole run because a request exceeded a configured cap
    /// (decision 0010 section 6): `key` names the config key that sets it.
    fn limit_exceeded(&self, key: &str, asked: u64, limit: u64);

    /// Spawn, recorded as `ext`'s (decision 0014 §6). The default forgets who
    /// asked.
    async fn spawn_as(
        &self,
        ext: &str,
        parent: &str,
        request: SpawnRequest,
    ) -> Result<String, String> {
        let _ = ext;
        self.spawn(parent, request).await
    }

    /// Wait until `id`'s run ends, and take what it reported: its
    /// `agent_done` summary, or why it stopped. A joined agent's report
    /// comes back here instead of being queued to its creator — the caller
    /// asked for it. Suspended meanwhile; costs nothing.
    async fn join(&self, id: &str) -> Result<String, String> {
        Err(format!("this host cannot join `{id}`"))
    }

    /// The extension that spawned `id`, when one did.
    fn owner(&self, id: &str) -> Option<String> {
        let _ = id;
        None
    }

    /// Every tool this harness has, `(name, description)`: what an agent a
    /// spawn narrows could be given (decision 0023's agent-creator names
    /// only real ones). The default knows none.
    fn tools(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// Look at an agent (decision 0030 §2): its state, what it is doing,
    /// its last steps, turns and cost, its report; with `thread`, its
    /// thread. The default cannot.
    async fn inspect(&self, id: &str, thread: bool) -> Result<Value, String> {
        let _ = thread;
        Err(format!("this host cannot inspect `{id}`"))
    }

    /// Send `text` to `id` from `from` (`ext:<id>`), through core's router,
    /// availability and log (decision 0014 §2): it steers a working agent
    /// and wakes an idle one. Answers where and how it landed.
    fn message(&self, from: &str, id: &str, text: &str) -> Result<Value, String> {
        let _ = (from, text);
        Err(format!("this host cannot message `{id}`"))
    }

    /// Stop `id` and everything under it, saying `by` stopped it: its
    /// producer gets that outcome with what it found so far (decision 0030).
    fn stop(&self, by: &str, id: &str) -> Result<(), String> {
        let _ = by;
        Err(format!("this host cannot stop `{id}`"))
    }
}

/// The tree as one extension reaches it: its spawns are recorded as its.
struct Owned {
    tree: Arc<dyn AgentsFacade>,
    ext: String,
}

#[async_trait]
impl AgentsFacade for Owned {
    async fn spawn(&self, parent: &str, request: SpawnRequest) -> Result<String, String> {
        self.tree.spawn_as(&self.ext, parent, request).await
    }

    fn list(&self) -> Vec<orrery_proto::AgentInfo> {
        self.tree.list()
    }

    fn limit_exceeded(&self, key: &str, asked: u64, limit: u64) {
        self.tree.limit_exceeded(key, asked, limit);
    }

    async fn spawn_as(
        &self,
        ext: &str,
        parent: &str,
        request: SpawnRequest,
    ) -> Result<String, String> {
        self.tree.spawn_as(ext, parent, request).await
    }

    async fn join(&self, id: &str) -> Result<String, String> {
        self.tree.join(id).await
    }

    fn owner(&self, id: &str) -> Option<String> {
        self.tree.owner(id)
    }

    fn tools(&self) -> Vec<(String, String)> {
        self.tree.tools()
    }

    async fn inspect(&self, id: &str, thread: bool) -> Result<Value, String> {
        self.tree.inspect(id, thread).await
    }

    fn message(&self, from: &str, id: &str, text: &str) -> Result<Value, String> {
        self.tree.message(from, id, text)
    }

    fn stop(&self, by: &str, id: &str) -> Result<(), String> {
        self.tree.stop(by, id)
    }
}

/// A permission check an extension contributes (decision 0009 open question
/// 1, as answered: the *decision* is an extension's, the *enforcement* stays
/// core's). It can only **narrow**: it runs after the policy engine allowed a
/// call, and may refuse it; it can never allow what the engine refused.
pub trait PolicyHandler: Send + Sync {
    /// `Some(reason)` refuses this call: `subject` is `agent`, `agent:<id>` or
    /// `ext:<id>`; `tool` is `<ext>.<name>`.
    fn deny(&self, subject: &str, tool: &str, input: &Value) -> Option<String>;

    /// As [`PolicyHandler::deny`], knowing which agent calls: `main`, or a
    /// spawned one's id such as `code-reviewer-2` (decision 0013). A persona's
    /// tool allowlist is a policy on the agents spawned as it. By default the
    /// agent does not matter.
    fn deny_for(&self, agent: &str, subject: &str, tool: &str, input: &Value) -> Option<String> {
        let _ = agent;
        self.deny(subject, tool, input)
    }

    /// As [`PolicyHandler::deny_for`], for a policy that has to ask
    /// somewhere else: a process extension's hook (decision 0067). What the
    /// host's gate awaits; by default the synchronous answer.
    fn deny_async<'a>(
        &'a self,
        agent: &'a str,
        subject: &'a str,
        tool: &'a str,
        input: &'a Value,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(std::future::ready(
            self.deny_for(agent, subject, tool, input),
        ))
    }
}

/// A router's answer (decision 0008 section 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteAnswer {
    /// Deliver it as asked.
    Deliver,
    /// Deliver it, queued.
    Queue,
    /// Send it to this agent instead.
    Redirect(String),
    /// Refuse it, saying why.
    Reject(String),
}

/// The delegation algorithm an extension contributes, selected with
/// `router = "<name>"`.
pub trait RouterHandler: Send + Sync {
    /// Where a message from `from` to `to` goes. `agents` is the run.
    fn route(
        &self,
        from: &str,
        to: &str,
        mode: &str,
        text: &str,
        agents: &[orrery_proto::AgentInfo],
    ) -> RouteAnswer;
}

/// A handle on core's agent tree that resolves at call time.
#[derive(Clone)]
pub struct AgentsHandle {
    registry: Arc<ExtRegistry>,
    /// The extension holding it: what it spawns is recorded as its (decision
    /// 0014 §6), so core knows whom to ask when the run closes.
    ext: Option<String>,
}

impl std::fmt::Debug for AgentsHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentsHandle").finish_non_exhaustive()
    }
}

impl AgentsHandle {
    /// The tree, when the host has given it.
    #[must_use]
    pub fn get(&self) -> Option<Arc<dyn AgentsFacade>> {
        let tree = self.registry.agents()?;
        Some(match &self.ext {
            Some(ext) => Arc::new(Owned {
                tree,
                ext: ext.clone(),
            }),
            None => tree,
        })
    }

    /// A persona any extension registered, by name (decision 0013).
    ///
    /// # Errors
    ///
    /// The names that do exist, when this one does not.
    pub fn definition(&self, name: &str) -> Result<orrery_proto::RoleAgentDef, Vec<String>> {
        self.registry.agent_definition(name)
    }

    /// The agents this extension spawned, in spawn order — the context API's
    /// `agents.children` (decisions 0016, 0032 §2). Empty when no tree is
    /// going.
    #[must_use]
    pub fn children(&self) -> Vec<orrery_proto::AgentInfo> {
        let (Some(ext), Some(tree)) = (&self.ext, self.registry.agents()) else {
            return Vec::new();
        };
        tree.list()
            .into_iter()
            .filter(|a| tree.owner(&a.id).as_deref() == Some(ext.as_str()))
            .collect()
    }

    /// Look at one of its agents — `agents.inspect`: state, current call,
    /// last steps, turns, cost, its outcome; `thread` adds its thread.
    ///
    /// # Errors
    ///
    /// The agent is not one this extension spawned, or no tree is going;
    /// in words naming the agents it has.
    pub async fn inspect(&self, id: &str, thread: bool) -> Result<Value, String> {
        let tree = self.mine(id)?;
        tree.inspect(id, thread).await
    }

    /// Send one of its agents a message — `agents.message`: through core's
    /// router, availability and log, as `ext:<this extension>`. It steers
    /// a working agent and wakes an idle one.
    ///
    /// # Errors
    ///
    /// As [`AgentsHandle::inspect`], or the router or the agent refused it.
    pub fn message(&self, id: &str, text: &str) -> Result<Value, String> {
        let tree = self.mine(id)?;
        tree.message(&self.caller(), id, text)
    }

    /// Stop one of its agents and everything under it — `agents.stop`.
    /// Its producer gets the outcome, naming this extension.
    ///
    /// # Errors
    ///
    /// As [`AgentsHandle::inspect`].
    pub fn stop(&self, id: &str) -> Result<(), String> {
        let tree = self.mine(id)?;
        tree.stop(&self.caller(), id)
    }

    /// Wait for one of its agents to end and take its report —
    /// `agents/join` for a process extension.
    ///
    /// # Errors
    ///
    /// As [`AgentsHandle::inspect`], or why it stopped without a report.
    pub async fn join(&self, id: &str) -> Result<String, String> {
        let tree = self.mine(id)?;
        tree.join(id).await
    }

    fn caller(&self) -> String {
        format!("ext:{}", self.ext.as_deref().unwrap_or("?"))
    }

    /// Core's check (decision 0032 §2): an extension reaches only the agents
    /// it spawned.
    fn mine(&self, id: &str) -> Result<Arc<dyn AgentsFacade>, String> {
        let Some(ext) = &self.ext else {
            return Err("only an extension reaches its agents".to_owned());
        };
        let Some(tree) = self.registry.agents() else {
            return Err("no agents are running: nothing has been spawned".to_owned());
        };
        if tree.owner(id).as_deref() == Some(ext.as_str()) {
            return Ok(tree);
        }
        let mine: Vec<String> = self.children().into_iter().map(|a| a.id).collect();
        Err(if mine.is_empty() {
            format!("`{id}` is not an agent `{ext}` spawned; it has spawned none")
        } else {
            format!(
                "`{id}` is not an agent `{ext}` spawned; its agents are: {}",
                mine.join(", ")
            )
        })
    }
}

/// A loop driver an extension contributes (decision 0009 q3): when a task
/// ends, what comes next. Selected with `driver = "<name>"` in config.
#[async_trait]
pub trait DriverHandler: Send + Sync {
    /// A task just ended with `last` as the agent's last word; the run has
    /// finished `tasks` tasks. The next input, or `None` to let the run end.
    async fn after_task(&self, last: &str, tasks: u32) -> Option<String>;

    /// The same, knowing where it runs: what a process extension's
    /// `driver/afterTask` needs. An in-process driver need not override it.
    async fn after_task_at(
        &self,
        _at: &crate::wire::CallAt,
        last: &str,
        tasks: u32,
    ) -> Option<String> {
        self.after_task(last, tasks).await
    }
}

/// A tool's command, as listed: what a person types, and the tool it calls.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CommandInfo {
    /// The command, without the slash: `theme`, `theme toggle`.
    pub name: String,
    /// The tool's description.
    pub description: String,
    /// The extension.
    pub ext: String,
    /// The tool it calls, unqualified.
    pub tool: String,
}

/// Something that happened in the registry, for the session log and clients.
#[derive(Clone, Debug, PartialEq)]
pub enum OfferEvent {
    /// A state key was written (0006's `ext.state`).
    State {
        /// The extension.
        ext: String,
        /// The key.
        key: String,
        /// The value.
        value: Value,
    },
    /// Something was registered or disposed.
    Registered {
        /// The extension.
        ext: String,
        /// `tool`, `state`.
        kind: String,
        /// Its name.
        name: String,
        /// Whether it is now there.
        present: bool,
    },
}

/// Removes one registration when called, or when dropped.
#[must_use = "a registration lives until its disposer is dropped or disposed"]
pub struct Disposer {
    undo: Option<Box<dyn FnOnce() + Send>>,
}

impl std::fmt::Debug for Disposer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Disposer").finish_non_exhaustive()
    }
}

impl Disposer {
    fn new(undo: impl FnOnce() + Send + 'static) -> Self {
        Self {
            undo: Some(Box::new(undo)),
        }
    }

    /// Undo it now.
    pub fn dispose(mut self) {
        if let Some(undo) = self.undo.take() {
            undo();
        }
    }

    /// Keep it for the extension's lifetime: it is undone by
    /// [`ExtRegistry::unload`], not by dropping this.
    pub fn keep(mut self) {
        self.undo = None;
    }
}

impl Drop for Disposer {
    fn drop(&mut self) {
        if let Some(undo) = self.undo.take() {
            undo();
        }
    }
}

/// Told of every [`OfferEvent`].
pub type OfferListener = Arc<dyn Fn(&OfferEvent) + Send + Sync>;

/// Told of one state key's new value, each time its extension writes it
/// (decision 0015). It runs on the writer's thread: keep it short, and never
/// write back into the key it watches.
pub type StateWatcher = Arc<dyn Fn(&Value) + Send + Sync>;

struct Watch {
    id: u64,
    /// The extension that watches, so unloading it removes the watch.
    by: String,
    watcher: StateWatcher,
}

/// What one extension registered, as `orrery ext show` prints it: its
/// tools, its state keys (with their visibility), and the commands its tools
/// carry.
pub type Shown = (Vec<String>, Vec<(String, Visibility)>, Vec<CommandInfo>);

struct StateEntry {
    value: Value,
    visibility: Visibility,
}

struct ToolEntry {
    def: crate::tool::ToolDef,
    handler: Arc<dyn ToolHandler>,
}

#[derive(Default)]
pub(crate) struct Ext {
    state: BTreeMap<String, StateEntry>,
    tools: BTreeMap<String, ToolEntry>,
    drivers: BTreeMap<String, Arc<dyn DriverHandler>>,
    policies: BTreeMap<String, Arc<dyn PolicyHandler>>,
    /// Policies as data (decision 0066 open question 3): reported over the
    /// wire, evaluated by whoever holds the registry.
    allowlists: BTreeMap<String, crate::allowlist::CommandAllowlist>,
    routers: BTreeMap<String, Arc<dyn RouterHandler>>,
    sections: BTreeMap<String, String>,
    agents: Vec<orrery_proto::RoleAgentDef>,
    /// By event: one view per event per extension.
    views: BTreeMap<String, crate::view::ViewDecl>,
    /// Interceptors, context, memory, compactors, selectors, connectors
    /// (plan 40).
    pub(crate) hooks: crate::hooks::Hooks,
    /// Bus kinds it wants from the moment a session opens.
    subscribes: Vec<crate::events::EventKind>,
}

/// Everything every extension registered, in one place.
pub struct ExtRegistry {
    me: Weak<ExtRegistry>,
    /// Names only core may give a tool: its agent tools (decision 0014 §4).
    reserved: RwLock<std::collections::BTreeSet<String>>,
    pub(crate) exts: RwLock<BTreeMap<String, Ext>>,
    dispatch: RwLock<Option<Arc<dyn ToolDispatch>>>,
    events: Mutex<Vec<OfferEvent>>,
    listeners: Mutex<Vec<OfferListener>>,
    config: RwLock<HashMap<String, Value>>,
    agents: RwLock<Option<Arc<dyn AgentsFacade>>>,
    /// Who watches which `(extension, key)`.
    watches: Mutex<BTreeMap<(String, String), Vec<Watch>>>,
    next_watch: std::sync::atomic::AtomicU64,
    /// The run's event bus (decision 0014 §5).
    bus: crate::events::EventBus,
    /// How each extension that runs agents closes and resumes (decision 0014
    /// §6), by extension.
    lifecycles: RwLock<BTreeMap<String, Arc<dyn crate::lifecycle::AgentLifecycle>>>,
    /// Who puts a tool's question to the person, when there is a person.
    asker: RwLock<Option<Arc<dyn PersonAsker>>>,
    /// The host services the harness fills (plan 40).
    pub(crate) facades: crate::facades::Facades,
    /// Registration order across extensions, for interceptors.
    pub(crate) hook_seq: std::sync::atomic::AtomicU64,
}

impl std::fmt::Debug for ExtRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtRegistry")
            .field("extensions", &self.exts.read().len())
            .finish_non_exhaustive()
    }
}

impl ExtRegistry {
    /// An empty registry, allowing every call.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            reserved: RwLock::new(std::collections::BTreeSet::new()),
            exts: RwLock::new(BTreeMap::new()),
            dispatch: RwLock::new(None),
            events: Mutex::new(Vec::new()),
            listeners: Mutex::new(Vec::new()),
            config: RwLock::new(HashMap::new()),
            agents: RwLock::new(None),
            watches: Mutex::new(BTreeMap::new()),
            next_watch: std::sync::atomic::AtomicU64::new(0),
            bus: crate::events::EventBus::new(),
            lifecycles: RwLock::new(BTreeMap::new()),
            asker: RwLock::new(None),
            facades: crate::facades::Facades::default(),
            hook_seq: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Let tools ask the person (the host does, when it has one).
    pub fn set_asker(&self, asker: Arc<dyn PersonAsker>) {
        *self.asker.write() = Some(asker);
    }

    /// Put a question to the person through the asker, as
    /// [`ToolCtx::ask_person`] does; a process extension's `person/ask`
    /// arrives here. `Err` is why nothing came back, in words.
    pub async fn ask_person(&self, question: &str, choices: &[String]) -> Result<String, String> {
        let asker = self.asker.read().clone();
        let Some(asker) = asker else {
            return Err(
                "nobody can answer a question here: this is a non-interactive run".to_owned(),
            );
        };
        asker.ask(question, choices).await
    }

    /// [`ask_person`](Self::ask_person) with a kind, the params whole, as
    /// [`PersonAsker::ask_kind`] answers it.
    pub async fn ask_person_kind(
        &self,
        params: &crate::wire::PersonAskParams,
    ) -> Result<String, String> {
        let asker = self.asker.read().clone();
        let Some(asker) = asker else {
            return Err(
                "nobody can answer a question here: this is a non-interactive run".to_owned(),
            );
        };
        asker.ask_kind(params).await
    }

    /// The run's event bus: core publishes on it, anyone subscribes.
    #[must_use]
    pub fn bus(&self) -> &crate::events::EventBus {
        &self.bus
    }

    /// How an extension closes and resumes its agents, if it said.
    #[must_use]
    pub fn lifecycle_of(&self, ext: &str) -> Option<Arc<dyn crate::lifecycle::AgentLifecycle>> {
        self.lifecycles.read().get(ext).cloned()
    }

    /// Reserve names for core: an extension registering a tool of one of
    /// these names is refused at registration, naming it, rather than having
    /// its tool quietly left out later (decision 0014 §4).
    pub fn reserve_names(&self, names: impl IntoIterator<Item = impl Into<String>>) {
        self.reserved
            .write()
            .extend(names.into_iter().map(Into::into));
    }

    /// Give extensions core's agent tree (the host does, once it exists).
    pub fn set_agents(&self, agents: Arc<dyn AgentsFacade>) {
        *self.agents.write() = Some(agents);
    }

    /// Core's agent tree, once the host has given it.
    #[must_use]
    pub fn agents(&self) -> Option<Arc<dyn AgentsFacade>> {
        self.agents.read().clone()
    }

    fn arc(&self) -> Arc<Self> {
        self.me
            .upgrade()
            .expect("the registry is alive while it is used")
    }

    /// Send every tool call made through this registry — by an extension, a
    /// person's command, a client — through the harness's dispatch, with
    /// every check a model's call gets (decision 0020 §2).
    pub fn set_dispatch(&self, dispatch: Arc<dyn ToolDispatch>) {
        *self.dispatch.write() = Some(dispatch);
    }

    /// Be told of every state write and registration (the host persists them
    /// and redraws).
    pub fn listen(&self, listener: OfferListener) {
        self.listeners.lock().push(listener);
    }

    /// Everything that happened, in order.
    #[must_use]
    pub fn events(&self) -> Vec<OfferEvent> {
        self.events.lock().clone()
    }

    fn emit(&self, event: OfferEvent) {
        self.events.lock().push(event.clone());
        let listeners = self.listeners.lock().clone();
        for l in listeners {
            l(&event);
        }
    }

    /// The parameters an extension was declared with (`[extensions.<id>]`).
    pub fn set_config(&self, ext: &str, params: Value) {
        self.config.write().insert(ext.to_owned(), params);
    }

    /// Forget what an extension was declared with: its table is gone.
    pub fn forget_config(&self, ext: &str) {
        self.config.write().remove(ext);
    }

    /// Whether `[extensions.<id>]` declared this extension.
    #[must_use]
    pub fn is_declared(&self, ext: &str) -> bool {
        self.config.read().contains_key(ext)
    }

    /// The parameters an extension was declared with, or `{}`.
    #[must_use]
    pub fn config_of(&self, ext: &str) -> Value {
        self.config
            .read()
            .get(ext)
            .cloned()
            .unwrap_or_else(|| json!({}))
    }

    /// Everything an extension registered goes, as if every disposer ran.
    pub fn unload(&self, ext: &str) {
        self.lifecycles.write().remove(ext);
        for list in self.watches.lock().values_mut() {
            list.retain(|w| w.by != ext);
        }
        let gone = self.exts.write().remove(ext);
        if let Some(gone) = gone {
            for name in gone.tools.keys() {
                self.emit(OfferEvent::Registered {
                    ext: ext.to_owned(),
                    kind: "tool".into(),
                    name: name.clone(),
                    present: false,
                });
            }
        }
    }

    /// The bus kinds `ext` declared with [`ExtCtx::subscribes`].
    #[must_use]
    pub fn subscribes(&self, ext: &str) -> Vec<crate::events::EventKind> {
        self.exts
            .read()
            .get(ext)
            .map(|e| e.subscribes.clone())
            .unwrap_or_default()
    }

    /// Which extensions registered anything.
    #[must_use]
    pub fn extensions(&self) -> Vec<String> {
        self.exts.read().keys().cloned().collect()
    }

    /// What one extension registered: `(tools, state keys, commands)`, the
    /// view `orrery ext show` prints.
    #[must_use]
    pub fn show(&self, ext: &str) -> Option<Shown> {
        let exts = self.exts.read();
        let e = exts.get(ext)?;
        Some((
            e.tools.keys().cloned().collect(),
            e.state
                .iter()
                .map(|(k, s)| (k.clone(), s.visibility))
                .collect(),
            e.tools
                .values()
                .filter_map(|t| command_info(ext, &t.def))
                .collect(),
        ))
    }

    /// Every tool extensions registered at runtime, with its extension: the
    /// harness puts each in its tool registry (decision 0020).
    #[must_use]
    pub fn tools(&self) -> Vec<(String, crate::tool::ToolDef)> {
        self.exts
            .read()
            .iter()
            .flat_map(|(e, x)| x.tools.values().map(move |t| (e.clone(), t.def.clone())))
            .collect()
    }

    /// Whether `ext` registered a tool called `name` at runtime.
    #[must_use]
    pub fn has_tool(&self, ext: &str, name: &str) -> bool {
        self.exts
            .read()
            .get(ext)
            .is_some_and(|e| e.tools.contains_key(name))
    }

    /// Run a runtime tool's handler, as `caller`. The **harness's host**
    /// calls this once its dispatch has checked the call; anything else goes
    /// through [`ExtRegistry::call_tool`].
    ///
    /// # Errors
    ///
    /// No such tool, or the handler's own failure.
    pub async fn run(
        &self,
        caller: &Caller,
        ext: &str,
        name: &str,
        input: Value,
    ) -> Result<Value, CallError> {
        let handler = self
            .exts
            .read()
            .get(ext)
            .and_then(|e| e.tools.get(name))
            .map(|t| t.handler.clone());
        let Some(handler) = handler else {
            return Err(CallError::NoSuch {
                tool: format!("{ext}.{name}"),
                hint: self.hint(ext),
            });
        };
        let ctx = ToolCtx {
            registry: self.arc(),
            ext: ext.to_owned(),
            caller: caller.clone(),
        };
        handler.call(input, &ctx).await
    }

    fn hint(&self, ext: &str) -> String {
        let exts = self.exts.read();
        match exts.get(ext) {
            Some(e) if !e.tools.is_empty() => {
                format!(
                    "`{ext}` has {}",
                    e.tools.keys().cloned().collect::<Vec<_>>().join(", ")
                )
            }
            Some(_) => format!("`{ext}` has no tools"),
            None => format!("no extension `{ext}` registered anything"),
        }
    }

    /// A loop driver by name: `<name>` when only one extension has it, or
    /// `<ext>.<name>`.
    ///
    /// # Errors
    ///
    /// Every driver that exists, when none has that name.
    pub fn driver(&self, name: &str) -> Result<Arc<dyn DriverHandler>, Vec<String>> {
        let exts = self.exts.read();
        let (ext, short) = name
            .split_once('.')
            .map_or((None, name), |(e, n)| (Some(e), n));
        let found: Vec<Arc<dyn DriverHandler>> = exts
            .iter()
            .filter(|(e, _)| ext.is_none_or(|x| x == e.as_str()))
            .filter_map(|(_, x)| x.drivers.get(short).cloned())
            .collect();
        match found.as_slice() {
            [one] => Ok(one.clone()),
            _ => Err(exts
                .iter()
                .flat_map(|(e, x)| x.drivers.keys().map(move |d| format!("{e}.{d}")))
                .collect()),
        }
    }

    /// Every policy every extension registered, with its extension.
    #[must_use]
    pub fn policies(&self) -> Vec<(String, Arc<dyn PolicyHandler>)> {
        self.exts
            .read()
            .iter()
            .flat_map(|(e, x)| {
                let data = x
                    .allowlists
                    .values()
                    .map(|a| Arc::new(a.clone()) as Arc<dyn PolicyHandler>);
                x.policies
                    .values()
                    .cloned()
                    .chain(data)
                    .map(move |p| (e.clone(), p))
            })
            .collect()
    }

    /// One of an extension's policy handlers (not an allowlist), by name:
    /// what a process extension's `policy/check` runs.
    #[must_use]
    pub fn policy_named(&self, ext: &str, name: &str) -> Option<Arc<dyn PolicyHandler>> {
        self.exts
            .read()
            .get(ext)
            .and_then(|x| x.policies.get(name).cloned())
    }

    /// The hooks one extension registered as code: `("policy", name)` for
    /// each policy handler, `("router", name)` for each router. What a
    /// process extension reports for the host to call (decision 0067).
    #[must_use]
    pub fn hooks(&self, ext: &str) -> Vec<(&'static str, String)> {
        self.exts.read().get(ext).map_or_else(Vec::new, |x| {
            x.policies
                .keys()
                .map(|n| ("policy", n.clone()))
                .chain(x.routers.keys().map(|n| ("router", n.clone())))
                .collect()
        })
    }

    /// The command allowlists one extension registered, by name: what a
    /// process extension reports in its `ext/load` reply.
    #[must_use]
    pub fn command_allowlists(
        &self,
        ext: &str,
    ) -> Vec<(String, crate::allowlist::CommandAllowlist)> {
        self.exts
            .read()
            .get(ext)
            .map(|x| {
                x.allowlists
                    .iter()
                    .map(|(n, a)| (n.clone(), a.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A router by name: `<name>` or `<ext>.<name>`.
    ///
    /// # Errors
    ///
    /// Every router that exists, when none has that name.
    pub fn router(&self, name: &str) -> Result<Arc<dyn RouterHandler>, Vec<String>> {
        let exts = self.exts.read();
        let (ext, short) = name
            .split_once('.')
            .map_or((None, name), |(e, n)| (Some(e), n));
        let found: Vec<Arc<dyn RouterHandler>> = exts
            .iter()
            .filter(|(e, _)| ext.is_none_or(|x| x == e.as_str()))
            .filter_map(|(_, x)| x.routers.get(short).cloned())
            .collect();
        match found.as_slice() {
            [one] => Ok(one.clone()),
            _ => Err(exts
                .iter()
                .flat_map(|(e, x)| x.routers.keys().map(move |r| format!("{e}.{r}")))
                .collect()),
        }
    }

    /// Every system-prompt section extensions contributed, in extension then
    /// name order: `(ext, name, text)`.
    #[must_use]
    pub fn prompt_sections(&self) -> Vec<(String, String, String)> {
        self.exts
            .read()
            .iter()
            .flat_map(|(e, x)| {
                x.sections
                    .iter()
                    .map(move |(n, t)| (e.clone(), n.clone(), t.clone()))
            })
            .collect()
    }

    /// Every view extensions contributed, in extension then event order:
    /// `(ext, view)`.
    #[must_use]
    pub fn views(&self) -> Vec<(String, crate::view::ViewDecl)> {
        self.exts
            .read()
            .iter()
            .flat_map(|(e, x)| x.views.values().map(move |v| (e.clone(), v.clone())))
            .collect()
    }

    /// Every agent definition extensions contributed.
    #[must_use]
    pub fn agent_definitions(&self) -> Vec<orrery_proto::RoleAgentDef> {
        self.exts
            .read()
            .values()
            .flat_map(|x| x.agents.iter().cloned())
            .collect()
    }

    /// One agent definition, by name: the first extension's that has it.
    ///
    /// # Errors
    ///
    /// Every name that exists, sorted, when this one does not.
    pub fn agent_definition(&self, name: &str) -> Result<orrery_proto::RoleAgentDef, Vec<String>> {
        let all = self.agent_definitions();
        match all.iter().find(|d| d.name == name) {
            Some(d) => Ok(d.clone()),
            None => {
                let mut names: Vec<String> = all.into_iter().map(|d| d.name).collect();
                names.sort();
                names.dedup();
                Err(names)
            }
        }
    }

    /// Every command the extensions' runtime tools carry.
    #[must_use]
    pub fn commands(&self) -> Vec<CommandInfo> {
        self.exts
            .read()
            .iter()
            .flat_map(|(e, x)| {
                x.tools
                    .values()
                    .filter_map(move |t| command_info(e, &t.def))
            })
            .collect()
    }

    /// Call a tool, `<ext>.<name>`, as `caller`: through the harness's
    /// dispatch, with every check (decision 0020 §2).
    ///
    /// # Errors
    ///
    /// [`CallError`]: no such tool (with what exists), a refusal, a bad
    /// input naming the field, or the tool's own failure.
    pub async fn call_tool(
        &self,
        caller: &Caller,
        tool: &str,
        input: Value,
    ) -> Result<Value, CallError> {
        let Some((ext, name)) = tool.split_once('.') else {
            return Err(CallError::NoSuch {
                tool: tool.to_owned(),
                hint: "name a tool as `<extension>.<tool>`".to_owned(),
            });
        };
        self.call(caller, ext, name, input).await
    }

    /// [`ExtRegistry::call_tool`], with the extension and the tool apart.
    ///
    /// # Errors
    ///
    /// As [`ExtRegistry::call_tool`].
    pub async fn call(
        &self,
        caller: &Caller,
        ext: &str,
        name: &str,
        input: Value,
    ) -> Result<Value, CallError> {
        // Taken out of the lock first: a guard held across the await would
        // make this future `!Send`.
        let dispatch = self.dispatch.read().clone();
        if let Some(dispatch) = dispatch {
            return dispatch
                .dispatch(caller, &format!("{ext}.{name}"), input)
                .await;
        }
        // A bare registry (tests): the schema's required fields and types,
        // then the handler.
        let schema = self
            .exts
            .read()
            .get(ext)
            .and_then(|e| e.tools.get(name))
            .map(|t| t.def.input_schema.clone());
        let Some(schema) = schema else {
            return Err(CallError::NoSuch {
                tool: format!("{ext}.{name}"),
                hint: self.hint(ext),
            });
        };
        check_args(&schema, &input)?;
        self.run(caller, ext, name, input).await
    }

    /// Read a state key, as `caller`.
    ///
    /// # Errors
    ///
    /// [`RegisterError::NoState`] when it does not exist or is private to
    /// another extension.
    pub fn state_read(
        &self,
        caller: &Caller,
        ext: &str,
        key: &str,
    ) -> Result<Value, RegisterError> {
        let exts = self.exts.read();
        let entry = exts
            .get(ext)
            .and_then(|e| e.state.get(key))
            .ok_or_else(|| RegisterError::NoState(format!("{ext}.{key}")))?;
        if entry.visibility == Visibility::Private && !caller.is_own(ext) {
            return Err(RegisterError::NoState(format!("{ext}.{key}")));
        }
        Ok(entry.value.clone())
    }

    fn state_write(&self, ext: &str, key: &str, value: Value) -> Result<(), RegisterError> {
        {
            let mut exts = self.exts.write();
            let entry = exts
                .get_mut(ext)
                .and_then(|e| e.state.get_mut(key))
                .ok_or_else(|| RegisterError::NoState(format!("{ext}.{key}")))?;
            if kind_of(&entry.value) != kind_of(&value) && !entry.value.is_null() {
                return Err(RegisterError::WrongType {
                    key: format!("{ext}.{key}"),
                    expected: kind_of(&entry.value).to_owned(),
                    got: kind_of(&value).to_owned(),
                });
            }
            entry.value = value.clone();
        }
        self.emit(OfferEvent::State {
            ext: ext.to_owned(),
            key: key.to_owned(),
            value: value.clone(),
        });
        if self.is_public(ext, key) {
            self.bus.publish(
                crate::events::BusEvent::new(crate::events::EventKind::State, "written")
                    .detail(json!({ "ext": ext, "key": key, "value": value })),
            );
        }
        let watchers: Vec<StateWatcher> = self
            .watches
            .lock()
            .get(&(ext.to_owned(), key.to_owned()))
            .map(|list| list.iter().map(|w| w.watcher.clone()).collect())
            .unwrap_or_default();
        for watcher in watchers {
            watcher(&value);
        }
        Ok(())
    }

    /// Watch one state key of one extension: `watcher` is told its value
    /// now, then every new value it is written (decision 0015). One watch is
    /// one `(extension, key)`; a caller watching several keys watches each.
    ///
    /// # Errors
    ///
    /// [`RegisterError::NoState`] when the key does not exist or `caller` may
    /// not read it — a private key is its own extension's only.
    pub fn watch(
        &self,
        caller: &Caller,
        ext: &str,
        key: &str,
        watcher: StateWatcher,
    ) -> Result<Disposer, RegisterError> {
        let now = self.state_read(caller, ext, key)?;
        let by = match caller {
            Caller::Extension(e) | Caller::Own(e) => e.clone(),
            Caller::Agent(a) => format!("agent:{a}"),
            Caller::Person => "person".to_owned(),
            Caller::Client => "client".to_owned(),
        };
        let id = self
            .next_watch
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let at = (ext.to_owned(), key.to_owned());
        self.watches
            .lock()
            .entry(at.clone())
            .or_default()
            .push(Watch {
                id,
                by,
                watcher: watcher.clone(),
            });
        watcher(&now);
        let reg = self.arc();
        Ok(Disposer::new(move || {
            if let Some(list) = reg.watches.lock().get_mut(&at) {
                list.retain(|w| w.id != id);
            }
        }))
    }

    /// Every state key anyone may read, with its value: what the host mirrors
    /// to clients (decision 0015).
    #[must_use]
    pub fn public_state(&self) -> Vec<(String, String, Value)> {
        self.exts
            .read()
            .iter()
            .flat_map(|(ext, e)| {
                e.state
                    .iter()
                    .filter(|(_, s)| s.visibility == Visibility::Public)
                    .map(|(key, s)| (ext.clone(), key.clone(), s.value.clone()))
            })
            .collect()
    }

    /// Whether anyone may read this key, so a client may be shown it.
    #[must_use]
    pub fn is_public(&self, ext: &str, key: &str) -> bool {
        self.exts
            .read()
            .get(ext)
            .and_then(|e| e.state.get(key))
            .is_some_and(|s| s.visibility == Visibility::Public)
    }

    /// Put a state value back as it was saved (resume), without the type
    /// check a live write gets, and without an event.
    pub fn restore_state(&self, ext: &str, key: &str, value: Value) {
        if let Some(entry) = self
            .exts
            .write()
            .get_mut(ext)
            .and_then(|e| e.state.get_mut(key))
        {
            entry.value = value;
        }
    }
}

fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

/// The required fields are there, and the typed ones have their type.
/// A tool's command, as listed, when it has one.
fn command_info(ext: &str, def: &crate::tool::ToolDef) -> Option<CommandInfo> {
    def.command.as_ref().map(|c| CommandInfo {
        name: c.clone(),
        description: def.description.clone(),
        ext: ext.to_owned(),
        tool: def.name.clone(),
    })
}

fn check_args(schema: &Value, args: &Value) -> Result<(), CallError> {
    let props = schema.get("properties").and_then(Value::as_object);
    for field in schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if args.get(field).is_none_or(Value::is_null) {
            return Err(CallError::BadArgument {
                field: field.to_owned(),
                message: "is required".into(),
            });
        }
    }
    if let (Some(props), Some(args)) = (props, args.as_object()) {
        for (field, value) in args {
            let Some(ty) = props
                .get(field)
                .and_then(|p| p.get("type"))
                .and_then(Value::as_str)
            else {
                continue;
            };
            let ok = match ty {
                "string" => value.is_string(),
                "integer" => value.is_i64() || value.is_u64(),
                "number" => value.is_number(),
                "boolean" => value.is_boolean(),
                "array" => value.is_array(),
                "object" => value.is_object(),
                _ => true,
            };
            if !ok {
                return Err(CallError::BadArgument {
                    field: field.clone(),
                    message: format!("expected {ty}, got {}", kind_of(value)),
                });
            }
            if let Some(allowed) = props
                .get(field)
                .and_then(|p| p.get("enum"))
                .and_then(Value::as_array)
                && !allowed.contains(value)
            {
                return Err(CallError::BadArgument {
                    field: field.clone(),
                    message: format!("must be one of {}", Value::Array(allowed.clone())),
                });
            }
        }
    }
    Ok(())
}

/// What an extension registers through, while it activates and after.
pub struct ExtCtx {
    pub(crate) registry: Arc<ExtRegistry>,
    pub(crate) ext: String,
    params: Value,
    declared: bool,
}

impl Clone for ExtCtx {
    /// Another handle on the same extension: keep one to register later,
    /// after `register` returned (decision 0010 §2).
    fn clone(&self) -> Self {
        Self {
            registry: self.registry.clone(),
            ext: self.ext.clone(),
            params: self.params.clone(),
            declared: self.declared,
        }
    }
}

impl std::fmt::Debug for ExtCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtCtx")
            .field("ext", &self.ext)
            .finish_non_exhaustive()
    }
}

impl ExtCtx {
    /// A context for one extension, with the parameters it was declared with.
    #[must_use]
    pub fn new(registry: Arc<ExtRegistry>, ext: impl Into<String>, params: Value) -> Self {
        let ext = ext.into();
        registry.set_config(&ext, params.clone());
        registry.exts.write().entry(ext.clone()).or_default();
        Self {
            registry,
            ext,
            params,
            declared: true,
        }
    }

    /// A context for an extension that has already registered, to read and
    /// write its own state: what an out-of-process guest's `state/set` and
    /// `state/get` go through.
    #[must_use]
    pub fn attach(registry: Arc<ExtRegistry>, ext: impl Into<String>) -> Self {
        let ext = ext.into();
        let params = registry.config_of(&ext);
        Self {
            registry,
            ext,
            params,
            declared: true,
        }
    }

    /// A context for an extension compiled in but not declared in
    /// `config.toml`: it may register nothing, and an extension that offers
    /// only on request checks [`ExtCtx::declared`].
    #[must_use]
    pub fn undeclared(registry: Arc<ExtRegistry>, ext: impl Into<String>) -> Self {
        Self {
            registry,
            ext: ext.into(),
            params: json!({}),
            declared: false,
        }
    }

    /// Whether `[extensions.<id>]` declared it. An extension that offers
    /// things only when asked for returns early when this is false.
    #[must_use]
    pub fn declared(&self) -> bool {
        self.declared
    }

    /// The extension's id.
    #[must_use]
    pub fn ext(&self) -> &str {
        &self.ext
    }

    /// Its parameters, typed. A key that does not fit fails here, naming the
    /// extension and the key.
    ///
    /// # Errors
    ///
    /// [`RegisterError::BadConfig`].
    pub fn config<T: serde::de::DeserializeOwned>(&self) -> Result<T, RegisterError> {
        serde_json::from_value(self.params.clone()).map_err(|e| {
            let text = e.to_string();
            // serde names the field in backticks; lift it out for the key.
            let key = text
                .split('`')
                .nth(1)
                .map_or_else(|| "?".to_owned(), str::to_owned);
            RegisterError::BadConfig {
                ext: self.ext.clone(),
                key,
                message: text,
            }
        })
    }

    /// The raw parameters.
    #[must_use]
    pub fn params(&self) -> &Value {
        &self.params
    }

    fn state(
        &self,
        key: &str,
        initial: Value,
        visibility: Visibility,
    ) -> Result<Disposer, RegisterError> {
        {
            let mut exts = self.registry.exts.write();
            let e = exts.entry(self.ext.clone()).or_default();
            if e.state.contains_key(key) {
                return Err(RegisterError::Taken(key.to_owned()));
            }
            e.state.insert(
                key.to_owned(),
                StateEntry {
                    value: initial,
                    visibility,
                },
            );
        }
        self.registry.emit(OfferEvent::Registered {
            ext: self.ext.clone(),
            kind: "state".into(),
            name: key.to_owned(),
            present: true,
        });
        let (reg, ext, key) = (self.registry.clone(), self.ext.clone(), key.to_owned());
        Ok(Disposer::new(move || {
            if let Some(e) = reg.exts.write().get_mut(&ext) {
                e.state.remove(&key);
            }
        }))
    }

    /// A state key others may read, per `visibility`. The extension is its
    /// only writer.
    ///
    /// # Errors
    ///
    /// When the key is taken.
    pub fn state_shared(
        &self,
        key: &str,
        initial: Value,
        visibility: Visibility,
    ) -> Result<Disposer, RegisterError> {
        self.state(key, initial, visibility)
    }

    /// A state key only the extension sees.
    ///
    /// # Errors
    ///
    /// When the key is taken.
    pub fn state_private(&self, key: &str, initial: Value) -> Result<Disposer, RegisterError> {
        self.state(key, initial, Visibility::Private)
    }

    /// Write one of its state keys.
    ///
    /// # Errors
    ///
    /// A write of the wrong type, naming the key.
    pub fn state_set(&self, key: &str, value: Value) -> Result<(), RegisterError> {
        self.registry.state_write(&self.ext, key, value)
    }

    /// Watch another extension's state key (or its own): `watcher` is told
    /// the value now and every change after. Undone by the disposer, or when
    /// this extension unloads.
    ///
    /// ```ignore
    /// ctx.watch("theme", "current", Arc::new(|v| println!("theme is {v}")))?.keep();
    /// ```
    ///
    /// # Errors
    ///
    /// When the key does not exist or is another extension's private key.
    pub fn watch(
        &self,
        ext: &str,
        key: &str,
        watcher: StateWatcher,
    ) -> Result<Disposer, RegisterError> {
        let caller = if ext == self.ext {
            Caller::Own(self.ext.clone())
        } else {
            Caller::Extension(self.ext.clone())
        };
        self.registry.watch(&caller, ext, key, watcher)
    }

    /// Read one of its state keys.
    #[must_use]
    pub fn state_get(&self, key: &str) -> Option<Value> {
        self.registry
            .state_read(&Caller::Own(self.ext.clone()), &self.ext, key)
            .ok()
    }

    /// A tool: its definition, and the handler that runs it (decision 0020).
    /// The harness offers it to the model and puts every call through the
    /// same checks; its `command`, when it has one, is what a person types.
    ///
    /// # Errors
    ///
    /// The name is taken in this extension, its command is taken by another
    /// tool, or the command cannot take typed text — each naming the tool.
    pub fn tool(
        &self,
        def: crate::tool::ToolDef,
        handler: Arc<dyn ToolHandler>,
    ) -> Result<Disposer, RegisterError> {
        def.check_command().map_err(RegisterError::BadTool)?;
        let name = def.name.clone();
        if self.registry.reserved.read().contains(&name) {
            return Err(RegisterError::BadTool(format!(
                "`{name}` is one of core's agent tools; `{}` cannot register a tool by that name: pick another, e.g. `{name}-{}`",
                self.ext, self.ext
            )));
        }
        {
            let mut exts = self.registry.exts.write();
            if let Some(command) = &def.command {
                let clash = exts.iter().find_map(|(e, x)| {
                    x.tools
                        .values()
                        .find(|t| t.def.command.as_deref() == Some(command.as_str()))
                        .map(|t| format!("{e}.{}", t.def.name))
                });
                if let Some(other) = clash {
                    return Err(RegisterError::BadTool(format!(
                        "tool `{}.{name}` asks for `/{command}`, which `{other}` already has",
                        self.ext
                    )));
                }
            }
            let e = exts.entry(self.ext.clone()).or_default();
            if e.tools.contains_key(&name) {
                return Err(RegisterError::Taken(name));
            }
            e.tools.insert(name.clone(), ToolEntry { def, handler });
        }
        self.registry.emit(OfferEvent::Registered {
            ext: self.ext.clone(),
            kind: "tool".into(),
            name: name.clone(),
            present: true,
        });
        let (reg, ext) = (self.registry.clone(), self.ext.clone());
        Ok(Disposer::new(move || {
            if let Some(e) = reg.exts.write().get_mut(&ext) {
                e.tools.remove(&name);
            }
            reg.emit(OfferEvent::Registered {
                ext,
                kind: "tool".into(),
                name,
                present: false,
            });
        }))
    }

    /// Call a tool, `<ext>.<name>`, as this extension: through the same
    /// checks as any call (decision 0020 §2).
    ///
    /// # Errors
    ///
    /// As [`ExtRegistry::call_tool`].
    pub async fn call(&self, tool: &str, input: Value) -> Result<Value, CallError> {
        self.registry
            .call_tool(&Caller::Extension(self.ext.clone()), tool, input)
            .await
    }

    /// Core's agent tree, reached when a call needs it: the host gives it to
    /// the registry after extensions have loaded, so an extension keeps this
    /// handle and asks it at call time.
    #[must_use]
    pub fn agents_handle(&self) -> AgentsHandle {
        AgentsHandle {
            registry: self.registry.clone(),
            ext: Some(self.ext.clone()),
        }
    }

    /// The agents this extension spawned (decisions 0016, 0032 §2):
    /// `children()`, `inspect(id)`, `message(id, text)`, `stop(id)`, each
    /// through core's checks — an extension reaches only its own.
    ///
    /// ```ignore
    /// for a in ctx.agents().children() {
    ///     let look = ctx.agents().inspect(&a.id, false).await?;
    /// }
    /// ```
    #[must_use]
    pub fn agents(&self) -> AgentsHandle {
        self.agents_handle()
    }

    /// The run's event bus (decision 0014 §5): subscribe by kind.
    ///
    /// ```ignore
    /// let mut sub = ctx.events().subscribe(&[EventKind::Agent]);
    /// while let Some(Received::Event { event }) = sub.next().await { … }
    /// ```
    #[must_use]
    pub fn events(&self) -> &crate::events::EventBus {
        &self.registry.bus
    }

    /// Declare the bus kinds this extension subscribes to as soon as a
    /// session opens. A process extension's host then starts it at session
    /// open rather than on its first call (its offers carry `subscribes`);
    /// in process it changes nothing. Adds to what it declared before.
    pub fn subscribes(&self, kinds: &[crate::events::EventKind]) {
        let mut exts = self.registry.exts.write();
        let own = &mut exts.entry(self.ext.clone()).or_default().subscribes;
        for kind in kinds {
            if !own.contains(kind) {
                own.push(*kind);
            }
        }
    }

    /// How this extension closes and resumes the agents it spawns (decision
    /// 0014 §6). Without one, its agents are cancelled when the run stops and
    /// none is respawned on resume.
    ///
    /// # Errors
    ///
    /// When it registered one already.
    pub fn lifecycle(
        &self,
        handler: Arc<dyn crate::lifecycle::AgentLifecycle>,
    ) -> Result<Disposer, RegisterError> {
        {
            let mut all = self.registry.lifecycles.write();
            if all.contains_key(&self.ext) {
                return Err(RegisterError::Taken("lifecycle".to_owned()));
            }
            all.insert(self.ext.clone(), handler);
        }
        let (reg, ext) = (self.registry.clone(), self.ext.clone());
        Ok(Disposer::new(move || {
            reg.lifecycles.write().remove(&ext);
        }))
    }

    /// A permission check that can only narrow (decision 0009).
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn policy(
        &self,
        name: &str,
        handler: Arc<dyn PolicyHandler>,
    ) -> Result<Disposer, RegisterError> {
        let key = name.to_owned();
        self.insert(
            name,
            "policy",
            move |e| {
                if e.policies.contains_key(&key) || e.allowlists.contains_key(&key) {
                    return false;
                }
                e.policies.insert(key, handler);
                true
            },
            |e, n| {
                e.policies.remove(n);
            },
        )
    }

    /// A command allowlist: a policy as data, which a process extension
    /// reports and the host evaluates in-process (decision 0066 open
    /// question 3). It shares names with [`ExtCtx::policy`].
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn command_allowlist(
        &self,
        name: &str,
        allowlist: crate::allowlist::CommandAllowlist,
    ) -> Result<Disposer, RegisterError> {
        let key = name.to_owned();
        self.insert(
            name,
            "policy",
            move |e| {
                if e.policies.contains_key(&key) || e.allowlists.contains_key(&key) {
                    return false;
                }
                e.allowlists.insert(key, allowlist);
                true
            },
            |e, n| {
                e.allowlists.remove(n);
            },
        )
    }

    /// A router: the delegation algorithm, selected with `router = "<name>"`.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn router(
        &self,
        name: &str,
        handler: Arc<dyn RouterHandler>,
    ) -> Result<Disposer, RegisterError> {
        let key = name.to_owned();
        self.insert(
            name,
            "router",
            move |e| {
                if e.routers.contains_key(&key) {
                    return false;
                }
                e.routers.insert(key, handler);
                true
            },
            |e, n| {
                e.routers.remove(n);
            },
        )
    }

    /// A section of the system prompt: appended, under its name, to every
    /// agent's prompt.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn prompt_section(
        &self,
        name: &str,
        text: impl Into<String>,
    ) -> Result<Disposer, RegisterError> {
        let (key, text) = (name.to_owned(), text.into());
        self.insert(
            name,
            "prompt-section",
            move |e| {
                if e.sections.contains_key(&key) {
                    return false;
                }
                e.sections.insert(key, text);
                true
            },
            |e, n| {
                e.sections.remove(n);
            },
        )
    }

    /// A view: one event bound to a renderer the host draws in-process.
    ///
    /// # Errors
    ///
    /// When the event is bound by this extension already, or nothing draws
    /// the renderer the view names.
    pub fn view(&self, decl: crate::view::ViewDecl) -> Result<Disposer, RegisterError> {
        decl.binding().map_err(RegisterError::BadTool)?;
        let name = decl.event.to_string();
        let key = name.clone();
        self.insert(
            &name,
            "view",
            move |e| {
                if e.views.contains_key(&key) {
                    return false;
                }
                e.views.insert(key, decl);
                true
            },
            |e, n| {
                e.views.remove(n);
            },
        )
    }

    /// An agent definition: what a named agent declares (its tools and
    /// grant), bound into any step that runs it (invariant 8).
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn agent(&self, def: orrery_proto::RoleAgentDef) -> Result<Disposer, RegisterError> {
        let name = def.name.clone();
        self.insert(
            &name,
            "agent",
            move |e| {
                if e.agents.iter().any(|a| a.name == def.name) {
                    return false;
                }
                e.agents.push(def);
                true
            },
            |e, n| {
                e.agents.retain(|a| a.name != n);
            },
        )
    }

    /// Register something in this extension's entry, emit it, and hand back
    /// the disposer that removes it.
    pub(crate) fn insert(
        &self,
        name: &str,
        kind: &str,
        add: impl FnOnce(&mut Ext) -> bool,
        remove: impl FnOnce(&mut Ext, &str) + Send + 'static,
    ) -> Result<Disposer, RegisterError> {
        {
            let mut exts = self.registry.exts.write();
            let e = exts.entry(self.ext.clone()).or_default();
            if !add(e) {
                return Err(RegisterError::Taken(name.to_owned()));
            }
        }
        self.registry.emit(OfferEvent::Registered {
            ext: self.ext.clone(),
            kind: kind.to_owned(),
            name: name.to_owned(),
            present: true,
        });
        let (reg, ext, name, kind) = (
            self.registry.clone(),
            self.ext.clone(),
            name.to_owned(),
            kind.to_owned(),
        );
        Ok(Disposer::new(move || {
            if let Some(e) = reg.exts.write().get_mut(&ext) {
                remove(e, &name);
            }
            // A process extension's host hears of it as `ext/unregister`.
            reg.emit(OfferEvent::Registered {
                ext,
                kind,
                name,
                present: false,
            });
        }))
    }

    /// A loop driver (decision 0009 q3), selected with `driver = "<name>"`.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn driver(
        &self,
        name: &str,
        handler: Arc<dyn DriverHandler>,
    ) -> Result<Disposer, RegisterError> {
        {
            let mut exts = self.registry.exts.write();
            let e = exts.entry(self.ext.clone()).or_default();
            if e.drivers.contains_key(name) {
                return Err(RegisterError::Taken(name.to_owned()));
            }
            e.drivers.insert(name.to_owned(), handler);
        }
        self.registry.emit(OfferEvent::Registered {
            ext: self.ext.clone(),
            kind: "driver".into(),
            name: name.to_owned(),
            present: true,
        });
        let (reg, ext, name) = (self.registry.clone(), self.ext.clone(), name.to_owned());
        Ok(Disposer::new(move || {
            if let Some(e) = reg.exts.write().get_mut(&ext) {
                e.drivers.remove(&name);
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    #[async_trait]
    impl ToolHandler for Echo {
        async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
            Ok(json!({ "input": input, "by": format!("{:?}", ctx.caller) }))
        }
    }

    fn block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(f)
    }

    fn go() -> crate::tool::ToolDef {
        crate::tool::ToolDef::new("go").described("go")
    }

    /// Decision 0025: a surface id is a string; the same string is the same
    /// block on the wire, whoever publishes it. The old form has no id.
    #[test]
    fn a_surface_id_is_stable_and_the_old_form_has_none() {
        let block = agent_result_surface("code-reviewer", "done", 12, "ok");
        let (value, surface) =
            split_surface(with_surface_id(json!("seen"), "code-reviewer-1", &block));
        assert_eq!(value, json!("seen"));
        let id = surface.and_then(|s| s.id).expect("an id");
        assert_eq!(
            id,
            surface_id("code-reviewer-1"),
            "the same string, the same id"
        );
        assert_ne!(id, surface_id("code-reviewer-2"));
        assert_eq!(id.as_uuid().get_version_num(), 8);
        let (_, plain) = split_surface(with_surface(json!("seen"), &block));
        assert_eq!(
            plain.and_then(|s| s.id),
            None,
            "no id: drawn once, as before"
        );
    }

    #[test]
    fn a_disposer_undoes_its_registration() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "x", json!({}));
        let d = ctx.tool(go(), Arc::new(Echo)).unwrap();
        assert_eq!(reg.tools().len(), 1);
        assert!(reg.has_tool("x", "go"));
        d.dispose();
        assert!(reg.tools().is_empty());
    }

    #[test]
    fn unload_removes_everything_it_kept() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "x", json!({}));
        ctx.tool(go().with_command("x"), Arc::new(Echo))
            .unwrap()
            .keep();
        ctx.state_shared("s", json!(1), Visibility::Public)
            .unwrap()
            .keep();
        assert_eq!(reg.commands()[0].tool, "go");
        reg.unload("x");
        assert!(reg.tools().is_empty());
        assert!(reg.commands().is_empty());
        assert!(reg.state_read(&Caller::Person, "x", "s").is_err());
    }

    /// Decision 0020: a tool carries its command; a command is well-formed,
    /// takes typed text, and belongs to one tool.
    #[test]
    fn a_command_is_the_tools_and_one_tool_has_it() {
        let reg = ExtRegistry::new();
        let theme = ExtCtx::new(reg.clone(), "theme", json!({}));
        theme
            .tool(go().with_command("theme"), Arc::new(Echo))
            .unwrap()
            .keep();
        let other = ExtCtx::new(reg.clone(), "other", json!({}));
        let e = other
            .tool(
                crate::tool::ToolDef::new("t").with_command("theme"),
                Arc::new(Echo),
            )
            .unwrap_err();
        assert!(e.to_string().contains("`theme.go` already has"), "{e}");
        let e = other
            .tool(
                crate::tool::ToolDef::new("t").with_command("Bad"),
                Arc::new(Echo),
            )
            .unwrap_err();
        assert!(e.to_string().contains("tool `t`"), "{e}");
        let (tools, _, commands) = reg.show("theme").unwrap();
        assert_eq!(tools, vec!["go".to_owned()]);
        assert_eq!(commands[0].name, "theme");
    }

    #[test]
    fn private_state_is_the_extensions_own() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "x", json!({}));
        ctx.state_private("secret", json!("s")).unwrap().keep();
        assert!(
            reg.state_read(&Caller::Extension("y".into()), "x", "secret")
                .is_err()
        );
        assert_eq!(ctx.state_get("secret"), Some(json!("s")));
    }

    #[test]
    fn a_wrong_input_names_the_field_and_a_missing_tool_names_what_exists() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "theme", json!({}));
        let schema = json!({ "type": "object", "properties": { "to": { "type": "string", "enum": ["light", "dark"] } }, "required": ["to"] });
        ctx.tool(
            crate::tool::ToolDef::new("set").with_schema(schema),
            Arc::new(Echo),
        )
        .unwrap()
        .keep();
        let e = block(reg.call(&Caller::Person, "theme", "set", json!({}))).unwrap_err();
        assert_eq!(
            e,
            CallError::BadArgument {
                field: "to".into(),
                message: "is required".into()
            }
        );
        let e = block(reg.call(&Caller::Person, "theme", "set", json!({ "to": 3 }))).unwrap_err();
        assert!(
            matches!(e, CallError::BadArgument { ref field, .. } if field == "to"),
            "{e}"
        );
        let e =
            block(reg.call(&Caller::Person, "theme", "set", json!({ "to": "pink" }))).unwrap_err();
        assert!(e.to_string().contains("light"), "{e}");
        let e = block(reg.call_tool(&Caller::Person, "theme.toggle", json!({}))).unwrap_err();
        assert!(e.to_string().contains("`theme` has set"), "{e}");
    }

    #[test]
    fn a_state_write_of_the_wrong_type_names_the_key() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "theme", json!({}));
        ctx.state_shared("current", json!("light"), Visibility::Public)
            .unwrap()
            .keep();
        let e = ctx.state_set("current", json!(3)).unwrap_err();
        assert!(e.to_string().contains("theme.current"), "{e}");
        ctx.state_set("current", json!("dark")).unwrap();
        assert_eq!(
            reg.state_read(&Caller::Agent("main".into()), "theme", "current")
                .unwrap(),
            json!("dark")
        );
        assert!(matches!(
            reg.events().last(),
            Some(OfferEvent::State { .. })
        ));
    }

    struct Refuse;
    #[async_trait]
    impl ToolDispatch for Refuse {
        async fn dispatch(
            &self,
            caller: &Caller,
            tool: &str,
            _input: Value,
        ) -> Result<Value, CallError> {
            Err(CallError::Denied(format!("{caller:?} may not call {tool}")))
        }
    }

    /// Decision 0020 §2: with the harness's dispatch set, every call goes
    /// through it — none reaches a handler around the checks.
    #[test]
    fn every_call_goes_through_the_dispatch() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "x", json!({}));
        ctx.tool(go(), Arc::new(Echo)).unwrap().keep();
        assert!(
            block(reg.call(&Caller::Person, "x", "go", json!({}))).is_ok(),
            "a bare registry runs it"
        );
        reg.set_dispatch(Arc::new(Refuse));
        let e = block(ctx.call("x.go", json!({}))).unwrap_err();
        assert!(
            e.to_string().contains("Extension(\"x\") may not call x.go"),
            "{e}"
        );
        let e = block(reg.call_tool(&Caller::Person, "x.go", json!({}))).unwrap_err();
        assert!(matches!(e, CallError::Denied(_)), "{e}");
        let ran = block(reg.run(&Caller::Person, "x", "go", json!({}))).unwrap();
        assert_eq!(ran["by"], json!("Person"), "the host runs it once checked");
    }

    /// A registration's disposer says it went, so a guest's host hears
    /// `ext/unregister`; `subscribes` is kept per extension.
    #[test]
    fn disposing_a_registration_emits_its_removal_and_subscribes_is_kept() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "x", json!({}));
        ctx.agent(orrery_proto::RoleAgentDef::named("reviewer"))
            .unwrap()
            .dispose();
        assert!(matches!(
            reg.events().last(),
            Some(OfferEvent::Registered { kind, name, present: false, .. }) if kind == "agent" && name == "reviewer"
        ));
        ctx.subscribes(&[crate::events::EventKind::Turn]);
        ctx.subscribes(&[
            crate::events::EventKind::Turn,
            crate::events::EventKind::Tool,
        ]);
        assert_eq!(
            reg.subscribes("x"),
            vec![
                crate::events::EventKind::Turn,
                crate::events::EventKind::Tool
            ]
        );
        assert!(reg.subscribes("y").is_empty());
    }

    /// The default asker draws a kind with what `ask` takes.
    #[test]
    fn the_default_ask_kind_reduces_to_ask() {
        struct First;
        #[async_trait]
        impl PersonAsker for First {
            async fn ask(&self, _: &str, choices: &[String]) -> Result<String, String> {
                Ok(choices.first().cloned().unwrap_or_default())
            }
        }
        let ask = |kind| crate::wire::PersonAskParams {
            question: "q".into(),
            choices: Vec::new(),
            kind: Some(kind),
        };
        let many = crate::wire::AskKind::Choose {
            choices: vec!["a".into(), "b".into()],
            many: true,
        };
        assert_eq!(block(First.ask_kind(&ask(many))).unwrap(), r#"["a"]"#);
        assert_eq!(
            block(First.ask_kind(&ask(crate::wire::AskKind::Confirm { detail: None }))).unwrap(),
            "yes"
        );
        assert!(
            block(First.ask_kind(&ask(crate::wire::AskKind::Form { fields: Vec::new() }))).is_err()
        );
    }

    struct Once;
    #[async_trait]
    impl DriverHandler for Once {
        async fn after_task(&self, _last: &str, tasks: u32) -> Option<String> {
            (tasks == 1).then(|| "verify".to_owned())
        }
    }

    #[test]
    fn a_driver_is_found_by_its_name_or_its_full_name() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "flow", json!({}));
        ctx.driver("verify", Arc::new(Once)).unwrap().keep();
        assert!(reg.driver("verify").is_ok());
        assert!(reg.driver("flow.verify").is_ok());
        assert_eq!(
            reg.driver("nope").err().unwrap(),
            vec!["flow.verify".to_owned()]
        );
        let d = reg.driver("verify").ok().unwrap();
        assert_eq!(block(d.after_task("done", 1)), Some("verify".to_owned()));
    }

    struct NoShell;
    impl PolicyHandler for NoShell {
        fn deny(&self, _subject: &str, tool: &str, _input: &Value) -> Option<String> {
            tool.starts_with("builtin.bash")
                .then(|| "no shell here".to_owned())
        }
    }

    struct ToParent;
    impl RouterHandler for ToParent {
        fn route(
            &self,
            _from: &str,
            _to: &str,
            _mode: &str,
            _text: &str,
            _agents: &[orrery_proto::AgentInfo],
        ) -> RouteAnswer {
            RouteAnswer::Redirect("main".into())
        }
    }

    #[test]
    fn policies_routers_sections_and_agents_register_and_dispose() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "house", json!({}));
        let p = ctx.policy("no-shell", Arc::new(NoShell)).unwrap();
        ctx.router("to-parent", Arc::new(ToParent)).unwrap().keep();
        ctx.prompt_section("style", "Answer in one line.")
            .unwrap()
            .keep();
        ctx.agent(orrery_proto::RoleAgentDef::named("reviewer").seeing(["builtin.read"]))
            .unwrap()
            .keep();
        assert_eq!(reg.policies().len(), 1);
        assert_eq!(
            reg.policies()[0]
                .1
                .deny("agent", "builtin.bash", &json!({}))
                .as_deref(),
            Some("no shell here")
        );
        assert!(reg.router("to-parent").is_ok());
        assert!(reg.router("house.to-parent").is_ok());
        assert_eq!(
            reg.router("nope").err().unwrap(),
            vec!["house.to-parent".to_owned()]
        );
        assert_eq!(reg.prompt_sections()[0].2, "Answer in one line.");
        ctx.view(crate::view::ViewDecl::floor("error"))
            .unwrap()
            .keep();
        assert!(
            ctx.view(crate::view::ViewDecl::floor("error")).is_err(),
            "taken"
        );
        assert!(
            ctx.view(crate::view::ViewDecl::floor("router.decided"))
                .is_err(),
            "no floor renderer"
        );
        assert_eq!(reg.views()[0].1.event.as_str(), "error");
        assert_eq!(reg.agent_definitions()[0].name, "reviewer");
        assert!(
            ctx.agent(orrery_proto::RoleAgentDef::named("reviewer"))
                .is_err(),
            "taken"
        );
        p.dispose();
        assert!(reg.policies().is_empty());
        reg.unload("house");
        assert!(reg.prompt_sections().is_empty());
        assert!(reg.views().is_empty());
    }

    #[test]
    fn a_bad_parameter_names_the_extension_and_the_key() {
        #[derive(serde::Deserialize, Debug)]
        #[serde(deny_unknown_fields)]
        #[allow(dead_code)]
        struct Cfg {
            max_children: u32,
        }
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg, "subagents", json!({ "max_children": "three" }));
        let e = ctx.config::<Cfg>().unwrap_err();
        assert!(e.to_string().starts_with("[extensions.subagents]"), "{e}");
    }

    #[test]
    fn a_watch_is_told_the_value_now_and_every_change_until_disposed() {
        let reg = ExtRegistry::new();
        let theme = ExtCtx::new(reg.clone(), "theme", json!({}));
        theme
            .state_shared("current", json!("light"), Visibility::Public)
            .unwrap()
            .keep();
        theme.state_private("history", json!([])).unwrap().keep();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let other = ExtCtx::new(reg.clone(), "status-line", json!({}));
        let s = seen.clone();
        let watch = other
            .watch(
                "theme",
                "current",
                Arc::new(move |v| s.lock().push(v.clone())),
            )
            .unwrap();
        theme.state_set("current", json!("dark")).unwrap();
        assert_eq!(*seen.lock(), vec![json!("light"), json!("dark")]);
        watch.dispose();
        theme.state_set("current", json!("light")).unwrap();
        assert_eq!(seen.lock().len(), 2, "disposed, it hears nothing more");
        assert!(
            other.watch("theme", "history", Arc::new(|_| {})).is_err(),
            "private"
        );
        assert!(
            other.watch("theme", "nope", Arc::new(|_| {})).is_err(),
            "no such key"
        );
    }

    #[test]
    fn unloading_the_watcher_removes_its_watches() {
        let reg = ExtRegistry::new();
        let theme = ExtCtx::new(reg.clone(), "theme", json!({}));
        theme
            .state_shared("current", json!("light"), Visibility::Public)
            .unwrap()
            .keep();
        let seen = Arc::new(Mutex::new(0));
        let s = seen.clone();
        ExtCtx::new(reg.clone(), "status-line", json!({}))
            .watch("theme", "current", Arc::new(move |_| *s.lock() += 1))
            .unwrap()
            .keep();
        reg.unload("status-line");
        theme.state_set("current", json!("dark")).unwrap();
        assert_eq!(*seen.lock(), 1, "only the value at the time of watching");
        assert_eq!(
            reg.public_state(),
            vec![("theme".to_owned(), "current".to_owned(), json!("dark"))]
        );
        assert!(reg.is_public("theme", "current"));
    }

    #[test]
    fn a_core_agent_tools_name_is_refused_at_registration_naming_it() {
        let reg = ExtRegistry::new();
        reg.reserve_names(["ask", "agent_done"]);
        let ctx = ExtCtx::new(reg.clone(), "agents", json!({}));
        struct Noop;
        #[async_trait]
        impl ToolHandler for Noop {
            async fn call(&self, _input: Value, _ctx: &ToolCtx) -> Result<Value, CallError> {
                Ok(Value::Null)
            }
        }
        let err = ctx
            .tool(crate::tool::ToolDef::new("ask"), Arc::new(Noop))
            .map(Disposer::keep)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("`ask` is one of core's agent tools") && err.contains("`agents`"),
            "{err}"
        );
        ctx.tool(crate::tool::ToolDef::new("ask-person"), Arc::new(Noop))
            .unwrap()
            .keep();
    }
}
