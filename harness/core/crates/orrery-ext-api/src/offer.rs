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
//! state, actions, commands — and **every registration returns a
//! [`Disposer`]**. Unloading an extension disposes all of them; hot reload is
//! unload then load.
//!
//! ```
//! # use std::sync::Arc;
//! # use orrery_ext_api::offer::*;
//! # use serde_json::{json, Value};
//! struct Toggle;
//! #[async_trait::async_trait]
//! impl ActionHandler for Toggle {
//!     async fn call(&self, _args: Value, ctx: &ActionCtx) -> Result<Value, ActionError> {
//!         let now = ctx.state_get("current").unwrap_or(json!("light"));
//!         let next = if now == json!("light") { "dark" } else { "light" };
//!         ctx.state_set("current", json!(next))?;
//!         Ok(json!(next))
//!     }
//! }
//! let registry = ExtRegistry::new();
//! let ctx = ExtCtx::new(registry.clone(), "theme", json!({ "default": "light" }));
//! let _state = ctx.state_shared("current", json!("light"), Visibility::Public).unwrap();
//! let _action = ctx.expose("toggle", ActionDef::new("Switch between light and dark", Arc::new(Toggle))).unwrap();
//! assert_eq!(registry.list_actions(&Caller::Agent("main".into())).len(), 1);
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

/// Why an action could not be called.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ActionError {
    /// No such extension or action — or one this caller may not see.
    #[error("no action `{ext}.{action}`: {hint}")]
    NoSuch {
        /// The extension.
        ext: String,
        /// The action.
        action: String,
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
    /// The action ran and failed.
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

/// What an action runs with: who called, and the extension's own state.
pub struct ActionCtx {
    registry: Arc<ExtRegistry>,
    ext: String,
    /// Who called.
    pub caller: Caller,
}

impl ActionCtx {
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
    pub fn state_set(&self, key: &str, value: Value) -> Result<(), ActionError> {
        self.registry
            .state_write(&self.ext, key, value)
            .map_err(|e| ActionError::Failed(e.to_string()))
    }

    /// Call another extension's exposed action, as this extension.
    ///
    /// # Errors
    ///
    /// As [`ExtRegistry::call`].
    pub async fn call(&self, ext: &str, action: &str, args: Value) -> Result<Value, ActionError> {
        self.registry
            .call(&Caller::Extension(self.ext.clone()), ext, action, args)
            .await
    }
}

/// Runs one action.
#[async_trait]
pub trait ActionHandler: Send + Sync {
    /// Do it. `args` has passed the declared schema's required fields.
    async fn call(&self, args: Value, ctx: &ActionCtx) -> Result<Value, ActionError>;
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
    /// A persona to spawn as, by name (decision 0013). Core fills whatever
    /// this request leaves unset from its definition — tools, grant, model,
    /// instructions — and refuses a name nothing registered.
    pub agent: Option<String>,
    /// Instructions: a section after the harness's system prompt.
    pub prompt: Option<String>,
    /// Capabilities it asks for, narrowed against its parent's grant.
    pub grant: Option<orrery_proto::GrantSpec>,
    /// The caller will [`AgentsFacade::join`] it: its report goes to the
    /// joiner, never to its creator's inbox — even if it finishes before the
    /// join begins (decision 0014 §3).
    pub joined: bool,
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
    async fn spawn_as(&self, ext: &str, parent: &str, request: SpawnRequest) -> Result<String, String> {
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

    async fn spawn_as(&self, ext: &str, parent: &str, request: SpawnRequest) -> Result<String, String> {
        self.tree.spawn_as(ext, parent, request).await
    }

    async fn join(&self, id: &str) -> Result<String, String> {
        self.tree.join(id).await
    }

    fn owner(&self, id: &str) -> Option<String> {
        self.tree.owner(id)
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
            Some(ext) => Arc::new(Owned { tree, ext: ext.clone() }),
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
}

/// A loop driver an extension contributes (decision 0009 q3): when a task
/// ends, what comes next. Selected with `driver = "<name>"` in config.
#[async_trait]
pub trait DriverHandler: Send + Sync {
    /// A task just ended with `last` as the agent's last word; the run has
    /// finished `tasks` tasks. The next input, or `None` to let the run end.
    async fn after_task(&self, last: &str, tasks: u32) -> Option<String>;
}

/// One operation an extension offers.
#[derive(Clone)]
pub struct ActionDef {
    /// What it does, for a model and a person.
    pub description: String,
    /// JSON Schema for its arguments.
    pub schema: Value,
    /// Who runs it.
    pub handler: Arc<dyn ActionHandler>,
    /// Shown as its own tool to agents, besides `call_action` (decision 0010
    /// open question 4: off by default).
    pub as_tool: bool,
}

impl ActionDef {
    /// An action with no arguments.
    #[must_use]
    pub fn new(description: impl Into<String>, handler: Arc<dyn ActionHandler>) -> Self {
        Self {
            description: description.into(),
            schema: json!({ "type": "object", "properties": {} }),
            handler,
            as_tool: false,
        }
    }

    /// With this argument schema.
    #[must_use]
    pub fn with_schema(mut self, schema: Value) -> Self {
        self.schema = schema;
        self
    }
}

/// An action, as anyone may see it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ActionInfo {
    /// The extension.
    pub ext: String,
    /// The action.
    pub name: String,
    /// What it does.
    pub description: String,
    /// Its arguments.
    pub schema: Value,
}

/// A slash command an extension registered: typing it calls an action.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CommandInfo {
    /// The command, without the slash.
    pub name: String,
    /// The one-line help.
    pub description: String,
    /// The extension.
    pub ext: String,
    /// The action it calls.
    pub action: String,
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
        /// `action`, `state`, `command`.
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

/// What one extension registered, as `orrery ext show` prints it: its actions
/// (and whether each is exposed), its state keys (with their visibility), its
/// commands.
pub type Shown = (Vec<(String, bool)>, Vec<(String, Visibility)>, Vec<CommandInfo>);

/// The policy on action calls: `Err(reason)` refuses. Set by the host from
/// its policy engine; every call passes it (invariant 2).
pub type ActionPolicy = Arc<dyn Fn(&Caller, &str, &str) -> Result<(), String> + Send + Sync>;

struct StateEntry {
    value: Value,
    visibility: Visibility,
}

struct ActionEntry {
    def: ActionDef,
    exposed: bool,
}

#[derive(Default)]
struct Ext {
    state: BTreeMap<String, StateEntry>,
    actions: BTreeMap<String, ActionEntry>,
    commands: BTreeMap<String, CommandInfo>,
    drivers: BTreeMap<String, Arc<dyn DriverHandler>>,
    policies: BTreeMap<String, Arc<dyn PolicyHandler>>,
    routers: BTreeMap<String, Arc<dyn RouterHandler>>,
    sections: BTreeMap<String, String>,
    agents: Vec<orrery_proto::RoleAgentDef>,
}

/// Everything every extension registered, in one place.
pub struct ExtRegistry {
    me: Weak<ExtRegistry>,
    exts: RwLock<BTreeMap<String, Ext>>,
    policy: RwLock<Option<ActionPolicy>>,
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
            exts: RwLock::new(BTreeMap::new()),
            policy: RwLock::new(None),
            events: Mutex::new(Vec::new()),
            listeners: Mutex::new(Vec::new()),
            config: RwLock::new(HashMap::new()),
            agents: RwLock::new(None),
            watches: Mutex::new(BTreeMap::new()),
            next_watch: std::sync::atomic::AtomicU64::new(0),
            bus: crate::events::EventBus::new(),
            lifecycles: RwLock::new(BTreeMap::new()),
        })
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
        self.me.upgrade().expect("the registry is alive while it is used")
    }

    /// Put every action call through this policy.
    pub fn set_policy(&self, policy: ActionPolicy) {
        *self.policy.write() = Some(policy);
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
            for name in gone.actions.keys() {
                self.emit(OfferEvent::Registered {
                    ext: ext.to_owned(),
                    kind: "action".into(),
                    name: name.clone(),
                    present: false,
                });
            }
            for name in gone.commands.keys() {
                self.emit(OfferEvent::Registered {
                    ext: ext.to_owned(),
                    kind: "command".into(),
                    name: name.clone(),
                    present: false,
                });
            }
        }
    }

    /// Which extensions registered anything.
    #[must_use]
    pub fn extensions(&self) -> Vec<String> {
        self.exts.read().keys().cloned().collect()
    }

    /// What one extension registered: `(actions, state keys, commands)`, the
    /// view `orrery ext show` prints.
    #[must_use]
    pub fn show(&self, ext: &str) -> Option<Shown> {
        let exts = self.exts.read();
        let e = exts.get(ext)?;
        Some((
            e.actions.iter().map(|(n, a)| (n.clone(), a.exposed)).collect(),
            e.state.iter().map(|(k, s)| (k.clone(), s.visibility)).collect(),
            e.commands.values().cloned().collect(),
        ))
    }

    /// Every exposed action this caller may call.
    #[must_use]
    pub fn list_actions(&self, caller: &Caller) -> Vec<ActionInfo> {
        let policy = self.policy.read().clone();
        let exts = self.exts.read();
        let mut out = Vec::new();
        for (ext, e) in exts.iter() {
            for (name, a) in &e.actions {
                if !a.exposed && !caller.is_own(ext) {
                    continue;
                }
                if policy.as_ref().is_some_and(|p| p(caller, ext, name).is_err()) {
                    continue;
                }
                out.push(ActionInfo {
                    ext: ext.clone(),
                    name: name.clone(),
                    description: a.def.description.clone(),
                    schema: a.def.schema.clone(),
                });
            }
        }
        out
    }

    /// A loop driver by name: `<name>` when only one extension has it, or
    /// `<ext>.<name>`.
    ///
    /// # Errors
    ///
    /// Every driver that exists, when none has that name.
    pub fn driver(&self, name: &str) -> Result<Arc<dyn DriverHandler>, Vec<String>> {
        let exts = self.exts.read();
        let (ext, short) = name.split_once('.').map_or((None, name), |(e, n)| (Some(e), n));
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
            .flat_map(|(e, x)| x.policies.values().map(move |p| (e.clone(), p.clone())))
            .collect()
    }

    /// A router by name: `<name>` or `<ext>.<name>`.
    ///
    /// # Errors
    ///
    /// Every router that exists, when none has that name.
    pub fn router(&self, name: &str) -> Result<Arc<dyn RouterHandler>, Vec<String>> {
        let exts = self.exts.read();
        let (ext, short) = name.split_once('.').map_or((None, name), |(e, n)| (Some(e), n));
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

    /// Every command extensions registered.
    #[must_use]
    pub fn commands(&self) -> Vec<CommandInfo> {
        self.exts
            .read()
            .values()
            .flat_map(|e| e.commands.values().cloned())
            .collect()
    }

    /// Call an action, as `caller`: the policy, the required arguments, then
    /// the handler.
    ///
    /// # Errors
    ///
    /// [`ActionError`]: no such action (with what exists), a missing or
    /// mistyped argument naming the field, a policy refusal, or the handler's
    /// own failure.
    pub async fn call(&self, caller: &Caller, ext: &str, action: &str, args: Value) -> Result<Value, ActionError> {
        let def = {
            let exts = self.exts.read();
            let found = exts
                .get(ext)
                .and_then(|e| e.actions.get(action))
                .filter(|a| a.exposed || caller.is_own(ext));
            match found {
                Some(a) => a.def.clone(),
                None => {
                    let known: Vec<String> = exts
                        .get(ext)
                        .map(|e| {
                            e.actions
                                .iter()
                                .filter(|(_, a)| a.exposed)
                                .map(|(n, _)| n.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    let hint = if exts.contains_key(ext) {
                        if known.is_empty() {
                            format!("`{ext}` exposes no actions")
                        } else {
                            format!("`{ext}` exposes {}", known.join(", "))
                        }
                    } else {
                        format!("no extension `{ext}` registered anything; see list_actions")
                    };
                    return Err(ActionError::NoSuch {
                        ext: ext.to_owned(),
                        action: action.to_owned(),
                        hint,
                    });
                }
            }
        };
        if let Some(policy) = self.policy.read().clone() {
            policy(caller, ext, action).map_err(ActionError::Denied)?;
        }
        check_args(&def.schema, &args)?;
        let ctx = ActionCtx {
            registry: self.arc(),
            ext: ext.to_owned(),
            caller: caller.clone(),
        };
        def.handler.call(args, &ctx).await
    }

    /// Read a state key, as `caller`.
    ///
    /// # Errors
    ///
    /// [`RegisterError::NoState`] when it does not exist or is private to
    /// another extension.
    pub fn state_read(&self, caller: &Caller, ext: &str, key: &str) -> Result<Value, RegisterError> {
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
    pub fn watch(&self, caller: &Caller, ext: &str, key: &str, watcher: StateWatcher) -> Result<Disposer, RegisterError> {
        let now = self.state_read(caller, ext, key)?;
        let by = match caller {
            Caller::Extension(e) | Caller::Own(e) => e.clone(),
            Caller::Agent(a) => format!("agent:{a}"),
            Caller::Person => "person".to_owned(),
            Caller::Client => "client".to_owned(),
        };
        let id = self.next_watch.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let at = (ext.to_owned(), key.to_owned());
        self.watches.lock().entry(at.clone()).or_default().push(Watch {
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
        if let Some(entry) = self.exts.write().get_mut(ext).and_then(|e| e.state.get_mut(key)) {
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
fn check_args(schema: &Value, args: &Value) -> Result<(), ActionError> {
    let props = schema.get("properties").and_then(Value::as_object);
    for field in schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if args.get(field).is_none_or(Value::is_null) {
            return Err(ActionError::BadArgument {
                field: field.to_owned(),
                message: "is required".into(),
            });
        }
    }
    if let (Some(props), Some(args)) = (props, args.as_object()) {
        for (field, value) in args {
            let Some(ty) = props.get(field).and_then(|p| p.get("type")).and_then(Value::as_str) else {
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
                return Err(ActionError::BadArgument {
                    field: field.clone(),
                    message: format!("expected {ty}, got {}", kind_of(value)),
                });
            }
            if let Some(allowed) = props.get(field).and_then(|p| p.get("enum")).and_then(Value::as_array)
                && !allowed.contains(value)
            {
                return Err(ActionError::BadArgument {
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
    registry: Arc<ExtRegistry>,
    ext: String,
    params: Value,
    declared: bool,
}

impl std::fmt::Debug for ExtCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtCtx").field("ext", &self.ext).finish_non_exhaustive()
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

    fn state(&self, key: &str, initial: Value, visibility: Visibility) -> Result<Disposer, RegisterError> {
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
    pub fn state_shared(&self, key: &str, initial: Value, visibility: Visibility) -> Result<Disposer, RegisterError> {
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
    pub fn watch(&self, ext: &str, key: &str, watcher: StateWatcher) -> Result<Disposer, RegisterError> {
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

    fn action(&self, name: &str, def: ActionDef, exposed: bool) -> Result<Disposer, RegisterError> {
        {
            let mut exts = self.registry.exts.write();
            let e = exts.entry(self.ext.clone()).or_default();
            if e.actions.contains_key(name) {
                return Err(RegisterError::Taken(name.to_owned()));
            }
            e.actions.insert(name.to_owned(), ActionEntry { def, exposed });
        }
        self.registry.emit(OfferEvent::Registered {
            ext: self.ext.clone(),
            kind: "action".into(),
            name: name.to_owned(),
            present: true,
        });
        let (reg, ext, name) = (self.registry.clone(), self.ext.clone(), name.to_owned());
        Ok(Disposer::new(move || {
            if let Some(e) = reg.exts.write().get_mut(&ext) {
                e.actions.remove(&name);
            }
            reg.emit(OfferEvent::Registered {
                ext,
                kind: "action".into(),
                name,
                present: false,
            });
        }))
    }

    /// An action agents, the person, clients and other extensions may call.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn expose(&self, name: &str, def: ActionDef) -> Result<Disposer, RegisterError> {
        self.action(name, def, true)
    }

    /// An action only the extension itself calls.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn private(&self, name: &str, def: ActionDef) -> Result<Disposer, RegisterError> {
        self.action(name, def, false)
    }

    /// A slash command that calls one of its actions with the typed arguments
    /// (`/theme toggle` → action `toggle`, or `args` as `{ "arg": "…" }`).
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn command(&self, name: &str, description: &str, action: &str) -> Result<Disposer, RegisterError> {
        {
            let mut exts = self.registry.exts.write();
            let e = exts.entry(self.ext.clone()).or_default();
            if e.commands.contains_key(name) {
                return Err(RegisterError::Taken(name.to_owned()));
            }
            e.commands.insert(
                name.to_owned(),
                CommandInfo {
                    name: name.to_owned(),
                    description: description.to_owned(),
                    ext: self.ext.clone(),
                    action: action.to_owned(),
                },
            );
        }
        self.registry.emit(OfferEvent::Registered {
            ext: self.ext.clone(),
            kind: "command".into(),
            name: name.to_owned(),
            present: true,
        });
        let (reg, ext, name) = (self.registry.clone(), self.ext.clone(), name.to_owned());
        Ok(Disposer::new(move || {
            if let Some(e) = reg.exts.write().get_mut(&ext) {
                e.commands.remove(&name);
            }
        }))
    }

    /// Call another extension's exposed action, as this extension.
    ///
    /// # Errors
    ///
    /// As [`ExtRegistry::call`].
    pub async fn call(&self, ext: &str, action: &str, args: Value) -> Result<Value, ActionError> {
        self.registry
            .call(&Caller::Extension(self.ext.clone()), ext, action, args)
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

    /// How this extension closes and resumes the agents it spawns (decision
    /// 0014 §6). Without one, its agents are cancelled when the run stops and
    /// none is respawned on resume.
    ///
    /// # Errors
    ///
    /// When it registered one already.
    pub fn lifecycle(&self, handler: Arc<dyn crate::lifecycle::AgentLifecycle>) -> Result<Disposer, RegisterError> {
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
    pub fn policy(&self, name: &str, handler: Arc<dyn PolicyHandler>) -> Result<Disposer, RegisterError> {
        let key = name.to_owned();
        self.insert(
            name,
            "policy",
            move |e| {
                if e.policies.contains_key(&key) {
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

    /// A router: the delegation algorithm, selected with `router = "<name>"`.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn router(&self, name: &str, handler: Arc<dyn RouterHandler>) -> Result<Disposer, RegisterError> {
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
    pub fn prompt_section(&self, name: &str, text: impl Into<String>) -> Result<Disposer, RegisterError> {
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
    fn insert(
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
        let (reg, ext, name) = (self.registry.clone(), self.ext.clone(), name.to_owned());
        Ok(Disposer::new(move || {
            if let Some(e) = reg.exts.write().get_mut(&ext) {
                remove(e, &name);
            }
        }))
    }

    /// A loop driver (decision 0009 q3), selected with `driver = "<name>"`.
    ///
    /// # Errors
    ///
    /// When the name is taken.
    pub fn driver(&self, name: &str, handler: Arc<dyn DriverHandler>) -> Result<Disposer, RegisterError> {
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
    impl ActionHandler for Echo {
        async fn call(&self, args: Value, ctx: &ActionCtx) -> Result<Value, ActionError> {
            Ok(json!({ "args": args, "by": format!("{:?}", ctx.caller) }))
        }
    }

    fn block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(f)
    }

    #[test]
    fn a_disposer_undoes_its_registration() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "x", json!({}));
        let d = ctx.expose("go", ActionDef::new("go", Arc::new(Echo))).unwrap();
        assert_eq!(reg.list_actions(&Caller::Person).len(), 1);
        d.dispose();
        assert!(reg.list_actions(&Caller::Person).is_empty());
    }

    #[test]
    fn unload_removes_everything_it_kept() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "x", json!({}));
        ctx.expose("go", ActionDef::new("go", Arc::new(Echo))).unwrap().keep();
        ctx.command("x", "run go", "go").unwrap().keep();
        ctx.state_shared("s", json!(1), Visibility::Public).unwrap().keep();
        reg.unload("x");
        assert!(reg.list_actions(&Caller::Person).is_empty());
        assert!(reg.commands().is_empty());
        assert!(reg.state_read(&Caller::Person, "x", "s").is_err());
    }

    #[test]
    fn a_private_action_and_private_state_are_the_extensions_own() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "x", json!({}));
        ctx.private("inner", ActionDef::new("inner", Arc::new(Echo))).unwrap().keep();
        ctx.state_private("secret", json!("s")).unwrap().keep();
        assert!(reg.list_actions(&Caller::Agent("main".into())).is_empty());
        let err = block(reg.call(&Caller::Person, "x", "inner", json!({}))).unwrap_err();
        assert!(matches!(err, ActionError::NoSuch { .. }), "{err}");
        assert!(block(reg.call(&Caller::Own("x".into()), "x", "inner", json!({}))).is_ok());
        assert!(reg.state_read(&Caller::Extension("y".into()), "x", "secret").is_err());
        assert_eq!(ctx.state_get("secret"), Some(json!("s")));
    }

    #[test]
    fn a_wrong_argument_names_the_field_and_a_missing_action_names_what_exists() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "theme", json!({}));
        let schema = json!({ "type": "object", "properties": { "to": { "type": "string", "enum": ["light", "dark"] } }, "required": ["to"] });
        ctx.expose("set", ActionDef::new("set", Arc::new(Echo)).with_schema(schema)).unwrap().keep();
        let e = block(reg.call(&Caller::Person, "theme", "set", json!({}))).unwrap_err();
        assert_eq!(e, ActionError::BadArgument { field: "to".into(), message: "is required".into() });
        let e = block(reg.call(&Caller::Person, "theme", "set", json!({ "to": 3 }))).unwrap_err();
        assert!(matches!(e, ActionError::BadArgument { ref field, .. } if field == "to"), "{e}");
        let e = block(reg.call(&Caller::Person, "theme", "set", json!({ "to": "pink" }))).unwrap_err();
        assert!(e.to_string().contains("light"), "{e}");
        let e = block(reg.call(&Caller::Person, "theme", "toggle", json!({}))).unwrap_err();
        assert!(e.to_string().contains("exposes set"), "{e}");
    }

    #[test]
    fn a_state_write_of_the_wrong_type_names_the_key() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "theme", json!({}));
        ctx.state_shared("current", json!("light"), Visibility::Public).unwrap().keep();
        let e = ctx.state_set("current", json!(3)).unwrap_err();
        assert!(e.to_string().contains("theme.current"), "{e}");
        ctx.state_set("current", json!("dark")).unwrap();
        assert_eq!(reg.state_read(&Caller::Agent("main".into()), "theme", "current").unwrap(), json!("dark"));
        assert!(matches!(reg.events().last(), Some(OfferEvent::State { .. })));
    }

    #[test]
    fn the_policy_decides_every_call() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "x", json!({}));
        ctx.expose("go", ActionDef::new("go", Arc::new(Echo))).unwrap().keep();
        reg.set_policy(Arc::new(|caller, _ext, _action| match caller {
            Caller::Agent(a) if a == "sub-1" => Err("sub-agents may not".into()),
            _ => Ok(()),
        }));
        assert!(block(reg.call(&Caller::Agent("main".into()), "x", "go", json!({}))).is_ok());
        let e = block(reg.call(&Caller::Agent("sub-1".into()), "x", "go", json!({}))).unwrap_err();
        assert_eq!(e, ActionError::Denied("sub-agents may not".into()));
        assert!(reg.list_actions(&Caller::Agent("sub-1".into())).is_empty(), "not offered either");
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
        assert_eq!(reg.driver("nope").err().unwrap(), vec!["flow.verify".to_owned()]);
        let d = reg.driver("verify").ok().unwrap();
        assert_eq!(block(d.after_task("done", 1)), Some("verify".to_owned()));
    }

    struct NoShell;
    impl PolicyHandler for NoShell {
        fn deny(&self, _subject: &str, tool: &str, _input: &Value) -> Option<String> {
            tool.starts_with("builtin.bash").then(|| "no shell here".to_owned())
        }
    }

    struct ToParent;
    impl RouterHandler for ToParent {
        fn route(&self, _from: &str, _to: &str, _mode: &str, _text: &str, _agents: &[orrery_proto::AgentInfo]) -> RouteAnswer {
            RouteAnswer::Redirect("main".into())
        }
    }

    #[test]
    fn policies_routers_sections_and_agents_register_and_dispose() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), "house", json!({}));
        let p = ctx.policy("no-shell", Arc::new(NoShell)).unwrap();
        ctx.router("to-parent", Arc::new(ToParent)).unwrap().keep();
        ctx.prompt_section("style", "Answer in one line.").unwrap().keep();
        ctx.agent(orrery_proto::RoleAgentDef::named("reviewer").seeing(["builtin.read"]))
            .unwrap()
            .keep();
        assert_eq!(reg.policies().len(), 1);
        assert_eq!(
            reg.policies()[0].1.deny("agent", "builtin.bash", &json!({})).as_deref(),
            Some("no shell here")
        );
        assert!(reg.router("to-parent").is_ok());
        assert!(reg.router("house.to-parent").is_ok());
        assert_eq!(reg.router("nope").err().unwrap(), vec!["house.to-parent".to_owned()]);
        assert_eq!(reg.prompt_sections()[0].2, "Answer in one line.");
        assert_eq!(reg.agent_definitions()[0].name, "reviewer");
        assert!(ctx.agent(orrery_proto::RoleAgentDef::named("reviewer")).is_err(), "taken");
        p.dispose();
        assert!(reg.policies().is_empty());
        reg.unload("house");
        assert!(reg.prompt_sections().is_empty());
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
        theme.state_shared("current", json!("light"), Visibility::Public).unwrap().keep();
        theme.state_private("history", json!([])).unwrap().keep();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let other = ExtCtx::new(reg.clone(), "status-line", json!({}));
        let s = seen.clone();
        let watch = other
            .watch("theme", "current", Arc::new(move |v| s.lock().push(v.clone())))
            .unwrap();
        theme.state_set("current", json!("dark")).unwrap();
        assert_eq!(*seen.lock(), vec![json!("light"), json!("dark")]);
        watch.dispose();
        theme.state_set("current", json!("light")).unwrap();
        assert_eq!(seen.lock().len(), 2, "disposed, it hears nothing more");
        assert!(other.watch("theme", "history", Arc::new(|_| {})).is_err(), "private");
        assert!(other.watch("theme", "nope", Arc::new(|_| {})).is_err(), "no such key");
    }

    #[test]
    fn unloading_the_watcher_removes_its_watches() {
        let reg = ExtRegistry::new();
        let theme = ExtCtx::new(reg.clone(), "theme", json!({}));
        theme.state_shared("current", json!("light"), Visibility::Public).unwrap().keep();
        let seen = Arc::new(Mutex::new(0));
        let s = seen.clone();
        ExtCtx::new(reg.clone(), "status-line", json!({}))
            .watch("theme", "current", Arc::new(move |_| *s.lock() += 1))
            .unwrap()
            .keep();
        reg.unload("status-line");
        theme.state_set("current", json!("dark")).unwrap();
        assert_eq!(*seen.lock(), 1, "only the value at the time of watching");
        assert_eq!(reg.public_state(), vec![("theme".to_owned(), "current".to_owned(), json!("dark"))]);
        assert!(reg.is_public("theme", "current"));
    }

}
