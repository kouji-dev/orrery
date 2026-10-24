//! What the host and a guest say to each other: the method names and the
//! serde shapes on the wire.
//!
//! Four methods host→guest, the rest guest→host, and `$/cancel` in both directions.
//! The guest half is what `@orrery/ext` and the Rust SDK implement; the host
//! half is the broker, and it is the *only* thing a guest can reach.
//!
//! Here rather than in `orrery-host-rpc` because a guest written in Rust
//! depends on it, and only published crates can be depended on (plan 39 T2.3).
//! `orrery_host_rpc::protocol` re-exports it, so the host names it as before.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use orrery_proto::{Aspect, Outcome};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::offer::{SpawnCap, SpawnContext, SpawnRequest};
use crate::{ToolBudget, ToolDef};

/// Host → guest: "what do you contribute?"
pub const LOAD: &str = "ext/load";
/// Host → guest: "run this tool".
pub const CALL: &str = "tool/call";
/// Host → guest: "you are going away".
pub const SHUTDOWN: &str = "ext/shutdown";
/// Host → guest, a notification: its `[extensions.<id>]` configuration changed.
pub const CONFIG_CHANGED: &str = "config/changed";
/// Guest → host: write one of its state keys.
pub const STATE_SET: &str = "state/set";
/// Guest → host: read one of its state keys.
pub const STATE_GET: &str = "state/get";
/// Guest → host: watch one key of one extension (decision 0016). Answers
/// `{ "watch": <id>, "value": <now> }`.
pub const STATE_WATCH: &str = "state/watch";
/// Guest → host: stop a watch.
pub const STATE_UNWATCH: &str = "state/unwatch";
/// Host → guest, a notification: a watched key changed.
pub const STATE_CHANGED: &str = "state/changed";
/// Guest → host: subscribe to the run's event bus by kind (decision 0014
/// §5). Answers `{ "subscription": <id> }`.
pub const EVENTS_SUBSCRIBE: &str = "events/subscribe";
/// Guest → host: stop a subscription.
pub const EVENTS_UNSUBSCRIBE: &str = "events/unsubscribe";
/// Host → guest, a notification: an event, or that the subscriber lagged.
pub const EVENTS_EVENT: &str = "events/event";
/// Guest → host: the agents this extension spawned (decision 0032 §2).
/// Answers a list of `{ id, parent, depth, status, availability }`.
pub const AGENTS_CHILDREN: &str = "agents/children";
/// Guest → host: look at one of its agents, `{ id, thread? }`.
pub const AGENTS_INSPECT: &str = "agents/inspect";
/// Guest → host: message one of its agents, `{ id, text }`.
pub const AGENTS_MESSAGE: &str = "agents/message";
/// Guest → host: stop one of its agents, `{ id }`. Answers `{ "stopped": true }`.
pub const AGENTS_STOP: &str = "agents/stop";
/// Guest → host: spawn a child into core's tree, recorded as this
/// extension's (decision 0014 §6), [`AgentSpawnParams`]. Answers
/// [`AgentSpawnReply`]. Core narrows it as it does any spawn (invariant 13).
pub const AGENTS_SPAWN: &str = "agents/spawn";
/// Guest → host: wait for one of its agents to end, `{ id }`. Answers
/// [`AgentJoinReply`]. A `$/cancel` ends the wait, not the agent.
pub const AGENTS_JOIN: &str = "agents/join";
/// Guest → host: the run's agents. Answers a list of `AgentInfo`.
pub const AGENTS_LIST: &str = "agents/list";
/// Guest → host, a notification: a request went past a configured cap and
/// the run stops (decision 0010 §6), [`AgentLimitParams`].
pub const AGENTS_LIMIT: &str = "agents/limit";
/// Guest → host: ask the person and wait (decision 0023),
/// [`PersonAskParams`]. Answers the answer as a string; an error says why
/// none came (a non-interactive run, or the person cancelled). A `$/cancel`
/// withdraws the question.
pub const PERSON_ASK: &str = "person/ask";

/// Host → guest: typecheck a workflow file, [`WorkflowCheckParams`]. Answers a
/// [`WorkflowSummary`](crate::workflow::WorkflowSummary); a file that does not
/// check is an `invalid params` error in the engine's words.
pub const WORKFLOW_CHECK: &str = "workflow/check";
/// Host → guest: run a workflow, [`WorkflowRunParams`]. Answers a
/// [`WorkflowReport`](crate::workflow::WorkflowReport). A `$/cancel` stops it.
pub const WORKFLOW_RUN: &str = "workflow/run";
/// Guest → host: run one step of a `workflow/run` still in flight,
/// [`WorkflowStepParams`], on the host's kernel. Answers a
/// [`StepResult`](crate::workflow::StepResult); a step that did not work is
/// error [`STEP_FAILED`] with `data.code`. A `$/cancel` stops the step.
pub const WORKFLOW_STEP: &str = "workflow/step";
/// The JSON-RPC error code of a step that did not work: the step's own code
/// travels in `data.code`, its message as the error's.
pub const STEP_FAILED: i64 = -32010;

/// Host → guest: score one finished case with one of its graders,
/// [`GraderGradeParams`]. Answers a [`GradeReply`]. A `$/cancel` stops it.
pub const GRADER_GRADE: &str = "grader/grade";
/// Guest → host: the transcript of a `grader/grade` still in flight,
/// [`SessionReadParams`], materialised by the host from its own store. Read
/// only: an extension never writes sessions (decision 0066 §10). Answers a
/// [`SessionReadReply`].
pub const SESSION_READ: &str = "session/read";
/// Guest → host: one completion from the judge the host bound for a
/// `grader/grade` still in flight, [`JudgeCompleteParams`]. The host picks the
/// provider and the model. Answers a [`JudgeCompleteReply`]. A `$/cancel`
/// stops it.
pub const JUDGE_COMPLETE: &str = "judge/complete";
/// Host → guest: one completion from a provider the guest's `ext/load`
/// listed, [`ProviderStreamParams`]. Each event comes up first as a
/// [`PROVIDER_EVENT`] notification, in order; the answer is a
/// [`ProviderStreamReply`]. A `$/cancel` stops it (plan 39 P7).
pub const PROVIDER_STREAM: &str = "provider/stream";
/// Guest → host, a notification: one event of a `provider/stream` in flight,
/// [`ProviderEventParams`].
pub const PROVIDER_EVENT: &str = "provider/event";
/// Host → guest: the models a provider the guest's `ext/load` listed serves,
/// [`ProviderModelsParams`]. Answers a [`ProviderModelsReply`]. A guest that
/// does not know the method cannot list, as a provider whose `models` says
/// `None`.
pub const PROVIDER_MODELS: &str = "provider/models";

/// Guest → host: list what is under a directory.
pub const BROKER_LIST: &str = "broker/list";
/// Guest → host: read a bounded slice of a file.
pub const BROKER_READ: &str = "broker/read";
/// Guest → host: write a file.
pub const BROKER_WRITE: &str = "broker/write";
/// Guest → host: run a program.
pub const BROKER_SPAWN: &str = "broker/spawn";
/// Guest → host: make one HTTP request.
pub const BROKER_FETCH: &str = "broker/fetch";
/// Guest → host: read a named credential.
pub const BROKER_CREDENTIAL: &str = "broker/credential";
/// Guest → host: whether a named credential is held, [`CredentialParams`].
/// Answers a [`HasCredentialReply`]: presence, never the value.
pub const BROKER_HAS_CREDENTIAL: &str = "broker/hasCredential";
/// Guest → host: make one HTTP request and stream the answer,
/// [`FetchStreamParams`], the host signing it with the credential it names.
/// The answer is a [`FetchStreamReply`] (status and headers); the body follows
/// as [`NET_CHUNK`] notifications, in order, then one [`NET_END`]. A guest
/// stops it with `$/cancel` naming [`net_stream_id`] — the request has
/// already been answered, so its own id names nothing any more.
///
/// The guest picks `stream` and listens before it asks: a chunk that reaches
/// it before the answer waits for it, so the answer is always read first.
pub const BROKER_FETCH_STREAM: &str = "broker/fetchStream";
/// Host → guest, a notification: the next bytes of a `broker/fetchStream`,
/// [`NetChunkParams`].
pub const NET_CHUNK: &str = "net/chunk";
/// Host → guest, a notification: a `broker/fetchStream`'s body ended,
/// [`NetEndParams`]; with `error` when it broke off.
pub const NET_END: &str = "net/end";

/// The id a `$/cancel` names to stop stream `stream` of a `broker/fetchStream`.
/// Text, so it can never be one of the guest's own (numeric) request ids.
#[must_use]
pub fn net_stream_id(stream: u64) -> String {
    format!("net/{stream}")
}
/// The field a guest's `broker/*` request made during a `tool/call` names that
/// call in, beside its params: the host answers it with that call's own broker
/// (its consent prompts, its cancel), as an in-process tool's `ctx.broker` is.
pub const CALL_FIELD: &str = "call";
/// The field a guest's `broker/*` request made during a `provider/stream`
/// names that stream in: the host resolves the credentials it signs with from
/// the configured instance the stream serves (its `apiKey`, its grant).
pub const PROVIDER_STREAM_FIELD: &str = "providerStream";

/// Guest → host, during a `tool/call`: one surface it described (`ctx.ui.*`),
/// [`UiSurfaceParams`], drawn by the host's sink for that call as the native
/// path draws it. A request rather than a notification: the guest awaits each
/// before it answers the call, so everything a call drew is on the host before
/// its result.
pub const UI_SURFACE: &str = "ui/surface";

/// Guest → host, any time after `ext/load`: register more, [`RegisterParams`]
/// (decision 0010 §2). What it registers lives as long as this process: the
/// host disposes it when the process is parked, crashes or is unloaded, and
/// never caches it (only the `ext/load` answer is cached, decision 0066 §8).
/// Answers `{}`, or an error naming every registration that did not fit.
pub const EXT_REGISTER: &str = "ext/register";

/// Guest → host: dispose one registration made through [`EXT_REGISTER`],
/// [`UnregisterParams`]. Answers `{ "removed": bool }`.
pub const EXT_UNREGISTER: &str = "ext/unregister";

/// Guest → host: call another extension's tool (or its own) through the
/// host, [`ExtCallParams`] → [`ExtCallReply`]. The host's dispatch checks it
/// as any call by `ext:<id>` (policy first), and the callee's supervisor starts
/// it if it is parked (decision 0010 §4, plan 39 P8). A refusal or failure is
/// a JSON-RPC error whose `data` is [`ExtCallErrorData`].
pub const EXT_CALL: &str = "ext/call";

/// Host → guest: one of its policy hooks, [`PolicyCheckParams`] →
/// [`PolicyCheckReply`]. The host waits a deadline; no answer in time, a
/// crash or a broken extension is a denial naming it (decision 0067).
pub const POLICY_CHECK: &str = "policy/check";

/// Host → guest: one of its router hooks, [`RouterRouteParams`] →
/// [`RouteWire`]. No answer in time is the default route (decision 0067).
pub const ROUTER_ROUTE: &str = "router/route";

/// What `ext/load` carries besides the call itself (plan 39 T1.5, decision 0066
/// §5-§6). An older guest ignores it, and a host that sends `{}` still loads.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoadParams {
    /// Its `[extensions.<id>]` table from the layered configuration, or `{}`.
    #[serde(default = "empty_config")]
    pub config: Value,
    /// The folder it may keep its own bigger files in, if the host made one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_dir: Option<String>,
    /// Whether `[extensions.<id>]` declared it (decision 0010): one that
    /// offers only on request registers nothing when this is false. A host
    /// that never sends it means declared, as before.
    #[serde(default = "declared")]
    pub declared: bool,
}

fn empty_config() -> Value {
    Value::Object(Default::default())
}

fn declared() -> bool {
    true
}

/// One tool, as a guest declares it.
///
/// The Rust side is [`ToolDef`]; this is its wire shape, and the conversion is
/// [`ToolWire::into_def`]. Two types rather than `Serialize` on `ToolDef`,
/// because what a guest may say and what the host holds are not the same thing:
/// a guest cannot, for instance, hand back a compiled schema validator.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolWire {
    /// The name inside the extension.
    pub name: String,
    /// What it does.
    #[serde(default)]
    pub description: String,
    /// JSON Schema for the input.
    #[serde(default = "open_object")]
    pub input_schema: Value,
    /// Whether the effect is all-or-nothing.
    #[serde(default)]
    pub atomic: bool,
    /// The aspects it cannot work without.
    #[serde(default)]
    pub requires: Vec<Aspect>,
    /// A ceiling of its own, in milliseconds and bytes.
    #[serde(default)]
    pub ceiling: Option<CeilingWire>,
    /// What a person types to call it, without the slash (decision 0020).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

fn open_object() -> Value {
    serde_json::json!({ "type": "object" })
}

/// A ceiling, as a guest declares it.
#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct CeilingWire {
    /// How long.
    pub wall_clock_ms: u64,
    /// How much output.
    pub output_bytes: u64,
    /// How much memory, for anything it spawns.
    #[serde(default)]
    pub memory_bytes: Option<u64>,
}

impl ToolWire {
    /// The host-side tool definition.
    #[must_use]
    pub fn into_def(self) -> ToolDef {
        let mut def = ToolDef::new(self.name)
            .described(self.description)
            .with_schema(self.input_schema)
            .atomic(self.atomic)
            .requiring(self.requires);
        if let Some(command) = self.command {
            def = def.with_command(command);
        }
        if let Some(c) = self.ceiling {
            def = def.with_ceiling(ToolBudget {
                wall_clock_ms: c.wall_clock_ms,
                output_bytes: c.output_bytes,
                memory_bytes: c.memory_bytes,
            });
        }
        def
    }
}

/// What a guest offers at runtime besides its tools (decision 0010): the
/// same state, agent definitions, prompt sections and views a native extension
/// registers through `ExtCtx`. A command is a tool's (decision 0020): see
/// [`ToolWire::command`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OffersWire {
    /// Its state keys.
    #[serde(default)]
    pub state: Vec<StateWire>,
    /// Its agent definitions: personas (decision 0013). Each only narrows.
    #[serde(default)]
    pub agents: Vec<orrery_proto::RoleAgentDef>,
    /// Its system-prompt sections: static text, appended under their names.
    #[serde(default)]
    pub prompt_sections: Vec<PromptSectionWire>,
    /// Its views, as data the host renders in-process: no call per event.
    #[serde(default)]
    pub views: Vec<crate::view::ViewDecl>,
    /// Its policies, as data the host evaluates in-process on every tool
    /// call: no round trip (decision 0066 open question 3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub policies: Vec<PolicyWire>,
    /// Its policy and router hooks that are code, not data: the host calls
    /// them as `policy/check` and `router/route` (decision 0067).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<HookWire>,
}

/// One hook a guest answers itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookWire {
    /// `policy` or `router`.
    pub kind: String,
    /// Its name, unique within the extension and the kind.
    pub name: String,
}

/// What `ext/register` is given: the same shapes `ext/load` answers with.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RegisterParams {
    /// Tools.
    #[serde(default)]
    pub tools: Vec<ToolWire>,
    /// Everything else.
    #[serde(default)]
    pub offers: OffersWire,
}

/// What `ext/unregister` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnregisterParams {
    /// `tool`, `state`, `prompt-section`, `policy`, `router`, `agent` or `view`.
    pub kind: String,
    /// Its name (a view's is its event).
    pub name: String,
}

/// What `ext/call` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExtCallParams {
    /// `<ext>.<name>`.
    pub tool: String,
    /// Its input.
    #[serde(default)]
    pub input: Value,
}

/// What `ext/call` answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExtCallReply {
    /// What the tool returned.
    #[serde(default)]
    pub value: Value,
}

/// The `data` of an `ext/call` error: which [`CallError`](crate::offer::CallError) it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ExtCallErrorData {
    /// No such tool.
    NoSuch {
        /// The tool.
        tool: String,
        /// What exists instead.
        hint: String,
    },
    /// A wrong argument.
    BadArgument {
        /// Which field.
        field: String,
    },
    /// The policy refused it.
    Denied,
    /// It ran and failed.
    Failed,
}

/// The JSON-RPC error code an `ext/call` refusal or failure carries.
pub const EXT_CALL_FAILED: i64 = -32011;

impl ExtCallErrorData {
    /// The wire form of `error`: its message and its data.
    #[must_use]
    pub fn of(error: &crate::offer::CallError) -> (String, Self) {
        use crate::offer::CallError;
        let data = match error {
            CallError::NoSuch { tool, hint } => Self::NoSuch { tool: tool.clone(), hint: hint.clone() },
            CallError::BadArgument { field, .. } => Self::BadArgument { field: field.clone() },
            CallError::Denied(_) => Self::Denied,
            CallError::Failed(_) => Self::Failed,
        };
        let message = match error {
            CallError::BadArgument { message, .. } => message.clone(),
            CallError::Denied(m) | CallError::Failed(m) => m.clone(),
            CallError::NoSuch { .. } => error.to_string(),
        };
        (message, data)
    }

    /// The error back, from its message and data.
    #[must_use]
    pub fn into_error(self, message: String) -> crate::offer::CallError {
        use crate::offer::CallError;
        match self {
            Self::NoSuch { tool, hint } => CallError::NoSuch { tool, hint },
            Self::BadArgument { field } => CallError::BadArgument { field, message },
            Self::Denied => CallError::Denied(message),
            Self::Failed => CallError::Failed(message),
        }
    }
}

/// What `policy/check` is given: [`PolicyHandler::deny_for`](crate::offer::PolicyHandler::deny_for)'s arguments.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PolicyCheckParams {
    /// Which of its policies.
    pub name: String,
    /// The agent making the call: `main`, `code-reviewer-2`.
    pub agent: String,
    /// `agent`, `agent:<id>`, `ext:<id>`.
    pub subject: String,
    /// `<ext>.<name>`.
    pub tool: String,
    /// The call's input.
    #[serde(default)]
    pub input: Value,
}

/// What `policy/check` answers.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PolicyCheckReply {
    /// Why it refuses; absent when it allows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deny: Option<String>,
}

/// What `router/route` is given: [`RouterHandler::route`](crate::offer::RouterHandler::route)'s arguments.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RouterRouteParams {
    /// Which of its routers.
    pub name: String,
    /// From whom.
    pub from: String,
    /// To whom.
    pub to: String,
    /// `steer`, `queue`, …
    pub mode: String,
    /// The message.
    pub text: String,
    /// The run.
    #[serde(default)]
    pub agents: Vec<orrery_proto::AgentInfo>,
}

/// What `router/route` answers: a [`RouteAnswer`](crate::offer::RouteAnswer).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "route", rename_all = "lowercase")]
pub enum RouteWire {
    /// Deliver it as asked.
    Deliver,
    /// Deliver it, queued.
    Queue,
    /// Send it to this agent instead.
    Redirect {
        /// The agent.
        to: String,
    },
    /// Refuse it.
    Reject {
        /// Why.
        reason: String,
    },
}

impl From<crate::offer::RouteAnswer> for RouteWire {
    fn from(a: crate::offer::RouteAnswer) -> Self {
        use crate::offer::RouteAnswer;
        match a {
            RouteAnswer::Deliver => Self::Deliver,
            RouteAnswer::Queue => Self::Queue,
            RouteAnswer::Redirect(to) => Self::Redirect { to },
            RouteAnswer::Reject(reason) => Self::Reject { reason },
        }
    }
}

impl From<RouteWire> for crate::offer::RouteAnswer {
    fn from(w: RouteWire) -> Self {
        match w {
            RouteWire::Deliver => Self::Deliver,
            RouteWire::Queue => Self::Queue,
            RouteWire::Redirect { to } => Self::Redirect(to),
            RouteWire::Reject { reason } => Self::Reject(reason),
        }
    }
}

/// One policy a guest registers, by name: a command allowlist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyWire {
    /// Its name, unique within the extension.
    pub name: String,
    /// What it allows.
    #[serde(flatten)]
    pub allowlist: crate::allowlist::CommandAllowlist,
}

/// One system-prompt section a guest registers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptSectionWire {
    /// Its name, unique within the extension.
    pub name: String,
    /// Its text.
    pub text: String,
}

/// One state key a guest registers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StateWire {
    /// The key.
    pub key: String,
    /// Its first value.
    #[serde(default)]
    pub initial: Value,
    /// `private`, `run` or `public`.
    #[serde(default = "private")]
    pub visibility: String,
}

fn private() -> String {
    "private".to_owned()
}

/// What `ui/surface` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UiSurfaceParams {
    /// The `tool/call` that drew it, as [`CallParams::call`] named it.
    pub call: String,
    /// What it drew.
    pub surface: orrery_proto::Surface,
}

/// What `state/set` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StateSetParams {
    /// The key.
    pub key: String,
    /// The value.
    pub value: Value,
}

/// What `state/watch` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StateWatchParams {
    /// The extension whose key it is.
    pub ext: String,
    /// The key.
    pub key: String,
}

/// What `events/subscribe` is given.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EventsSubscribeParams {
    /// The kinds: `run`, `agent`, `message`, `wait`, `lock`, `state`. Empty
    /// means all.
    #[serde(default)]
    pub kinds: Vec<String>,
}

/// What `events/unsubscribe` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EventsUnsubscribeParams {
    /// The subscription `events/subscribe` answered with.
    pub subscription: u64,
}

/// What `agents/inspect`, `agents/message` and `agents/stop` are given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentParams {
    /// The agent.
    pub id: String,
    /// `agents/message`: what to say.
    #[serde(default)]
    pub text: Option<String>,
    /// `agents/inspect`: add its thread.
    #[serde(default)]
    pub thread: bool,
}

/// What `agents/spawn` is given: a [`SpawnRequest`] and the parent it is
/// for, field for field. An unset field is left out and means "not asked".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentSpawnParams {
    /// The agent the child is spawned under.
    pub parent: String,
    /// The task, as the child's first input.
    pub task: String,
    /// A name for its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The tools it may see.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// Its model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Levels it may still grow below itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<u32>,
    /// Children it may have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_children: Option<u32>,
    /// Tokens out of its parent's share.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_tokens: Option<u64>,
    /// Its own system prompt, after the harness's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_prompt: Option<String>,
    /// Capabilities it asks for, narrowed against its parent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant: Option<orrery_proto::GrantSpec>,
    /// How hard it is asked to work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// `fresh`, `fork` or `summary`; `fresh` when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// Its creator waits for it with `agents/join`.
    #[serde(default)]
    pub attached: bool,
    /// The system prompt its brief is written with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief_prompt: Option<String>,
    /// Its turn cap, as the call asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_turns: Option<u32>,
    /// Its cost cap in micro-USD, as the call asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_micro_usd: Option<u64>,
    /// The extension's configured turn cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_max_turns: Option<u32>,
    /// The extension's configured cost cap in micro-USD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_max_micro_usd: Option<u64>,
    /// How often, in seconds, a producer waiting on it is woken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_in_secs: Option<u64>,
}

impl AgentSpawnParams {
    /// `request` for a child of `parent`, in the wire's shape.
    #[must_use]
    pub fn new(parent: &str, request: SpawnRequest) -> Self {
        Self {
            parent: parent.to_owned(),
            task: request.task,
            name: request.name,
            tools: request.tools,
            model: request.model,
            max_depth: request.max_depth,
            max_children: request.max_children,
            budget_tokens: request.budget_tokens,
            system_prompt: request.system_prompt,
            grant: request.grant,
            effort: request.effort,
            context: Some(request.context.as_str().to_owned()),
            attached: request.attached,
            brief_prompt: request.brief_prompt,
            max_turns: request.max_turns,
            max_micro_usd: request.max_micro_usd,
            config_max_turns: request.config_cap.max_turns,
            config_max_micro_usd: request.config_cap.max_micro_usd,
            check_in_secs: request.check_in_secs,
        }
    }

    /// The parent, and the request core is asked.
    ///
    /// # Errors
    ///
    /// A `context` that is not `fresh`, `fork` or `summary`.
    pub fn into_request(self) -> Result<(String, SpawnRequest), String> {
        let context = match self.context.as_deref() {
            Some(c) => SpawnContext::parse(c)?,
            None => SpawnContext::Fresh,
        };
        Ok((
            self.parent,
            SpawnRequest {
                task: self.task,
                name: self.name,
                tools: self.tools,
                model: self.model,
                max_depth: self.max_depth,
                max_children: self.max_children,
                budget_tokens: self.budget_tokens,
                system_prompt: self.system_prompt,
                grant: self.grant,
                effort: self.effort,
                context,
                attached: self.attached,
                brief_prompt: self.brief_prompt,
                max_turns: self.max_turns,
                max_micro_usd: self.max_micro_usd,
                config_cap: SpawnCap {
                    max_turns: self.config_max_turns,
                    max_micro_usd: self.config_max_micro_usd,
                },
                check_in_secs: self.check_in_secs,
            },
        ))
    }
}

/// What `agents/spawn` answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentSpawnReply {
    /// The child's id.
    pub id: String,
}

/// What `agents/join` answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentJoinReply {
    /// What it reported: its `agent_done` summary, or why it stopped.
    pub report: String,
}

/// What `person/ask` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersonAskParams {
    /// The question.
    pub question: String,
    /// A choice among these when there are some, free text otherwise.
    #[serde(default)]
    pub choices: Vec<String>,
}

/// What `agents/limit` carries.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentLimitParams {
    /// The config key that sets the cap.
    pub key: String,
    /// What was asked.
    pub asked: u64,
    /// The cap.
    pub limit: u64,
}

/// What `events/event` carries.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EventsEventParams {
    /// The subscription.
    pub subscription: u64,
    /// An event, or `{ "t": "lagged", "missed": n }`.
    pub received: crate::events::Received,
}

/// What `state/unwatch` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StateUnwatchParams {
    /// The watch `state/watch` answered with.
    pub watch: u64,
}

/// What `state/changed` carries.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StateChangedParams {
    /// The watch.
    pub watch: u64,
    /// The extension.
    pub ext: String,
    /// The key.
    pub key: String,
    /// Its new value.
    pub value: Value,
}

/// What `state/get` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StateGetParams {
    /// The key.
    pub key: String,
}

/// What `ext/load` answers.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LoadReply {
    /// What the guest actually contributes.
    #[serde(default)]
    pub tools: Vec<ToolWire>,
    /// What it offers at runtime. Absent from a guest that predates it.
    #[serde(default)]
    pub offers: OffersWire,
    /// Anything it could not bring up, in words a person can act on. A guest
    /// that reports its own problems here degrades rather than failing.
    #[serde(default)]
    pub problems: Vec<String>,
    /// It serves a workflow engine: `workflow/check` and `workflow/run`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub workflow_engine: bool,
    /// The graders it serves through `grader/grade`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graders: Vec<GraderWire>,
    /// The providers it serves through `provider/stream`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<ProviderWire>,
}

/// One provider a guest serves: a [`ProviderDef`](crate::def::ProviderDef)
/// without its builders, everything its blocking methods answer as data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderWire {
    /// What configuration names.
    pub id: String,
    /// What a person is shown.
    pub label: String,
    /// The grant its credential lives under.
    pub grant: String,
    /// What follows the colon in `--provider <id>:…`.
    pub form: String,
    /// Whether setting it up asks for an endpoint.
    pub endpoint: crate::def::Endpoint,
    /// Where a person gets a key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_help: Option<String>,
    /// Whether it may be set up several times.
    #[serde(default)]
    pub multi: bool,
    /// The settings its table takes.
    #[serde(default)]
    pub settings: Vec<crate::def::SettingSpec>,
    /// What its models cost.
    #[serde(default)]
    pub prices: crate::def::PriceSheet,
    /// How many tokens its models hold.
    #[serde(default)]
    pub windows: crate::def::WindowSheet,
    /// What it can do, when it can say without its settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<orrery_provider::Capabilities>,
    /// Whether it has a login.
    #[serde(default)]
    pub signs_in: bool,
    /// Its OAuth sign-in, which the host runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth: Option<crate::def::OAuthDecl>,
    /// The variables its credential is read from, first that answers wins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vars: Vec<AuthVarWire>,
}

/// One [`AuthVar`](orrery_proto::AuthVar), as the wire carries it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthVarWire {
    /// The variable: `GEMINI_API_KEY`.
    pub name: String,
    /// Which part of the credential it carries; empty is the credential.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Whether the provider cannot work without it.
    #[serde(default)]
    pub required: bool,
    /// Whether the value must never be echoed.
    #[serde(default)]
    pub secret: bool,
}

/// What `provider/stream` is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderStreamParams {
    /// The host's name for this stream: its `provider/event`s carry it.
    pub stream: u64,
    /// Which of the guest's providers.
    pub provider: String,
    /// The table it is built from, unread by the host.
    #[serde(default)]
    pub settings: crate::def::ProviderSettings,
    /// The request.
    pub request: RequestWire,
}

/// A [`ModelRequest`](orrery_provider::ModelRequest) on the wire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RequestWire {
    /// The model id.
    pub model: String,
    /// The system prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// The conversation.
    pub messages: Vec<orrery_proto::Message>,
    /// The tools the model may call.
    #[serde(default)]
    pub tools: Vec<orrery_proto::ToolDescriptor>,
    /// The output ceiling.
    pub max_output_tokens: u64,
    /// Sampling temperature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Stop sequences.
    #[serde(default)]
    pub stop: Vec<String>,
    /// Where the stable prefix ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_breakpoint: Option<usize>,
}

impl From<&orrery_provider::ModelRequest> for RequestWire {
    fn from(r: &orrery_provider::ModelRequest) -> Self {
        Self {
            model: r.model.clone(),
            system: r.system.as_deref().map(str::to_owned),
            messages: r.messages.to_vec(),
            tools: r.tools.to_vec(),
            max_output_tokens: r.max_output_tokens,
            temperature: r.temperature,
            stop: r.stop.clone(),
            cache_breakpoint: r.cache_breakpoint,
        }
    }
}

impl From<RequestWire> for orrery_provider::ModelRequest {
    fn from(r: RequestWire) -> Self {
        let mut request = Self::new(r.model, r.messages.into(), r.max_output_tokens);
        request.system = r.system.map(Into::into);
        request.tools = r.tools.into();
        request.temperature = r.temperature;
        request.stop = r.stop;
        request.cache_breakpoint = r.cache_breakpoint;
        request
    }
}

/// What a `provider/event` notification carries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderEventParams {
    /// The stream, as `provider/stream` named it.
    pub stream: u64,
    /// One event.
    pub event: orrery_provider::ModelEvent,
}

/// What `provider/stream` answers once the stream has ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderStreamReply {
    /// How many `provider/event`s were sent before this answer: the host
    /// waits for that many, since a notification and an answer may be handled
    /// in either order.
    pub events: u64,
    /// The failure it ended on, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<orrery_provider::ProviderError>,
}

/// What `provider/models` is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderModelsParams {
    /// The host's name for this listing: the guest's broker requests carry it
    /// as [`PROVIDER_STREAM_FIELD`], so they sign with its instance's store.
    pub stream: u64,
    /// Which of the guest's providers.
    pub provider: String,
    /// The table it is built from, unread by the host.
    #[serde(default)]
    pub settings: crate::def::ProviderSettings,
}

/// What `provider/models` answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProviderModelsReply {
    /// The models, or `None` when the provider cannot list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<orrery_provider::ModelInfo>>,
    /// Why it could not, when it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<orrery_provider::ProviderError>,
}

/// One grader a guest serves: a [`GraderDef`](crate::def::GraderDef) without
/// its builder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraderWire {
    /// What a suite file names.
    pub id: String,
    /// What a person is shown.
    pub label: String,
}

/// What `grader/grade` is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GraderGradeParams {
    /// The host's name for this grading: its `session/read` and
    /// `judge/complete` name it.
    pub grade: u64,
    /// Which grader.
    pub grader: String,
    /// The finished case.
    pub input: orrery_grader::GradeInput,
    /// The host can answer `session/read`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub transcripts: bool,
    /// The judge's model, when the host bound one: `judge/complete` works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judge: Option<String>,
}

/// What `grader/grade` answers: the grader's own `Result`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GradeReply {
    /// It decided.
    Score(orrery_grader::Score),
    /// It could not.
    Error(orrery_grader::GradeError),
}

/// What `session/read` is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionReadParams {
    /// The grading it is for.
    pub grade: u64,
    /// The branch to read: the case's own transcript, nothing else.
    pub branch: orrery_proto::BranchId,
}

/// What `session/read` answers: the branch as a model would see it, whole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionReadReply {
    /// Oldest first.
    pub messages: Vec<orrery_proto::Message>,
}

/// What `judge/complete` is given: the request, less what the host decides.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JudgeCompleteParams {
    /// The grading it is for.
    pub grade: u64,
    /// The system prompt, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// The conversation.
    pub messages: Vec<orrery_proto::Message>,
    /// The output ceiling.
    pub max_output_tokens: u64,
}

/// What `judge/complete` answers: every event the judge emitted, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JudgeCompleteReply {
    /// Its stream, collected.
    pub events: Vec<orrery_provider::ModelEvent>,
}

/// What `workflow/check` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkflowCheckParams {
    /// The workflow file's text.
    pub text: String,
    /// Where it came from, for the engine's messages.
    pub file: String,
}

/// What `workflow/run` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkflowRunParams {
    /// The host's name for this run: every `workflow/step` it causes names it.
    pub run: u64,
    /// The workflow file's text.
    pub text: String,
    /// Where it came from.
    pub file: String,
    /// A budget overriding the workflow's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<orrery_proto::Budget>,
}

/// What `workflow/step` is given: which run, and the step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkflowStepParams {
    /// The run `workflow/run` named.
    pub run: u64,
    /// The step.
    #[serde(flatten)]
    pub step: StepWire,
}

/// One step, one per [`StepCalls`](crate::workflow::StepCalls) method.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum StepWire {
    /// [`StepCalls::agent`](crate::workflow::StepCalls::agent).
    Agent {
        /// The sub-agent.
        subagent: String,
        /// Its input.
        input: Value,
        /// What it may spend.
        budget: orrery_proto::Budget,
    },
    /// [`StepCalls::tool`](crate::workflow::StepCalls::tool).
    Tool {
        /// The tool.
        #[serde(rename = "ref")]
        r#ref: String,
        /// Its input.
        input: Value,
    },
}

/// What `tool/call` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CallParams {
    /// Which call, so the guest can put it in its own logs.
    pub call: String,
    /// Which tool.
    pub tool: String,
    /// Its input, already validated against the schema by the registry.
    pub input: Value,
    /// The ceiling this call runs under.
    pub budget: CeilingWire,
    /// Who called: `agent:<id>`, `person`, `client`, `ext:<id>` (decision
    /// 0020).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

/// What `tool/call` answers.
///
/// An [`Outcome`], and nothing else: a guest cannot invent a third category
/// between "it worked" and "it was refused", because the client would have
/// nowhere to draw it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CallReply {
    /// How it went.
    pub outcome: Outcome,
}

/// What `broker/read` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadParams {
    /// Which file.
    pub path: String,
    /// Where to start.
    #[serde(default)]
    pub offset: u64,
    /// How much, at most. Not optional: see [`crate::ReadRequest`].
    pub limit: u64,
}

/// What `broker/read` answers.
///
/// Text first. A JSON string cannot carry arbitrary bytes, and base64 in every
/// read would cost a third of the bandwidth on the hot path — reading source
/// files — to buy a case most calls do not have.
///
/// So [`ReadReply::bytes_b64`] is **conditional**, not additional: it is filled
/// in only when the lossy decode actually lost something, which is exactly the
/// case where `text` alone is a lie. A guest that wants the real bytes reads
/// `bytes_b64` when it is there and falls back to `text` when it is not; a
/// guest written before the field existed still parses the reply, because the
/// field is `Option` and skipped when empty.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadReply {
    /// What was read, lossily decoded.
    pub text: String,
    /// Whether the file ended inside this chunk.
    pub eof: bool,
    /// The whole file's size, when known.
    #[serde(default)]
    pub total: Option<u64>,
    /// The chunk's exact bytes, base64, when `text` could not carry them.
    ///
    /// `None` on a read whose bytes were valid UTF-8 — the common case, where
    /// `text` is already lossless.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_b64: Option<String>,
}

impl ReadReply {
    /// Build a reply from a chunk, encoding only when the decode would lose.
    #[must_use]
    pub fn from_bytes(bytes: &[u8], eof: bool, total: Option<u64>) -> Self {
        match std::str::from_utf8(bytes) {
            // Lossless already: no base64, no extra third of the bandwidth.
            Ok(text) => Self {
                text: text.to_owned(),
                eof,
                total,
                bytes_b64: None,
            },
            Err(_) => Self {
                text: String::from_utf8_lossy(bytes).into_owned(),
                eof,
                total,
                bytes_b64: Some(B64.encode(bytes)),
            },
        }
    }

    /// The exact bytes this reply carries: the base64 when there is some, and
    /// the text's own bytes when there is not.
    ///
    /// # Errors
    ///
    /// [`base64::DecodeError`] when `bytes_b64` is not valid base64, which can
    /// only happen if something other than a host wrote the frame.
    pub fn bytes(&self) -> Result<Vec<u8>, base64::DecodeError> {
        match &self.bytes_b64 {
            Some(encoded) => Self::decode_b64(encoded),
            None => Ok(self.text.clone().into_bytes()),
        }
    }

    /// Decode one `bytes_b64` value.
    ///
    /// # Errors
    ///
    /// [`base64::DecodeError`] when the value is not valid base64.
    pub fn decode_b64(encoded: &str) -> Result<Vec<u8>, base64::DecodeError> {
        B64.decode(encoded)
    }
}

/// What `broker/list` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ListParams {
    /// Where to look.
    pub path: String,
    /// Whether to descend.
    #[serde(default)]
    pub recursive: bool,
    /// How many entries at most. Not optional: a walk has a ceiling like
    /// everything else.
    pub limit: u64,
}

/// One thing a listing found.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ListEntryWire {
    /// Where it is.
    pub path: String,
    /// Whether it is a directory.
    pub is_dir: bool,
    /// Its size, when known.
    #[serde(default)]
    pub size: Option<u64>,
}

/// What `broker/list` answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ListReply {
    /// What this call may see. What it may not read is not named.
    pub entries: Vec<ListEntryWire>,
    /// Whether the ceiling cut the walk short.
    pub truncated: bool,
}

/// What `broker/write` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WriteParams {
    /// Which file.
    pub path: String,
    /// The new contents.
    pub text: String,
    /// Whether the write must be all-or-nothing.
    #[serde(default = "yes")]
    pub atomic: bool,
}

fn yes() -> bool {
    true
}

/// What `broker/spawn` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpawnParams {
    /// The program.
    pub program: String,
    /// Its arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Where to run it.
    #[serde(default)]
    pub cwd: Option<String>,
    /// How long to wait: shortens or lengthens the call's wall clock
    /// (decision 0032 §3). `None` takes the call's own.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// How much output to keep, under the call's ceiling. `None` takes it.
    #[serde(default)]
    pub output_bytes: Option<u64>,
    /// `args` are a shell's flag and one line it parses itself
    /// ([`crate::broker::SpawnRequest::shell_line`]).
    #[serde(default)]
    pub shell_line: bool,
}

/// What `broker/spawn` answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpawnReply {
    /// Its exit code.
    #[serde(default)]
    pub status: Option<i32>,
    /// What it printed.
    pub stdout: String,
    /// What it complained about.
    pub stderr: String,
    /// Whether the ceiling cut it short.
    pub truncated: bool,
    /// Whether the wall clock ended it; `stdout`/`stderr` hold what came before.
    #[serde(default)]
    pub timed_out: bool,
}

/// What `broker/credential` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CredentialParams {
    /// Which credential.
    pub name: String,
}

/// What `broker/credential` answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CredentialReply {
    /// The value. It never reaches the transcript.
    pub value: String,
}

/// What `broker/hasCredential` answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HasCredentialReply {
    /// Whether the name is held.
    pub has: bool,
}

/// The request a `broker/fetchStream` makes. The body is base64: it is bytes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FetchRequestWire {
    /// `GET`, `POST`, …
    pub method: String,
    /// Where to.
    pub url: String,
    /// Headers, in order. Never a credential: see [`FetchStreamParams::cred`].
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// The body's exact bytes, base64.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_b64: Option<String>,
}

/// What `broker/fetchStream` is given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FetchStreamParams {
    /// The guest's name for this stream, which its chunks carry.
    pub stream: u64,
    /// The request.
    pub request: FetchRequestWire,
    /// The credential the host signs it with: a name and where it goes,
    /// never a value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cred: Option<crate::broker::CredUse>,
}

/// What `broker/fetchStream` answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FetchStreamReply {
    /// The stream the body follows on.
    pub stream: u64,
    /// The status code.
    pub status: u16,
    /// Headers, in order.
    pub headers: Vec<(String, String)>,
}

/// One `net/chunk`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetChunkParams {
    /// Which stream.
    pub stream: u64,
    /// The chunk's exact bytes, base64.
    pub bytes: String,
}

impl NetChunkParams {
    /// A chunk of `stream`.
    #[must_use]
    pub fn new(stream: u64, bytes: &[u8]) -> Self {
        Self { stream, bytes: B64.encode(bytes) }
    }
}

/// One `net/end`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetEndParams {
    /// Which stream.
    pub stream: u64,
    /// Why it broke off, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Encode bytes the way every base64 field of this protocol carries them.
#[must_use]
pub fn encode_b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::{CallReply, LoadParams, OffersWire, PromptSectionWire, ToolWire};
    use crate::view::{PredicateDecl, ViewDecl, floor_decls};
    use orrery_proto::Outcome;

    #[test]
    fn prompt_sections_and_views_round_trip_as_data() {
        let mut views = floor_decls();
        views[2].when = Some(PredicateDecl::OutcomeIsNotOk);
        let offers = OffersWire {
            prompt_sections: vec![PromptSectionWire { name: "theme".into(), text: "It is dark.".into() }],
            views: views.clone(),
            ..OffersWire::default()
        };
        let json = serde_json::to_value(&offers).unwrap();
        assert_eq!(json["prompt_sections"][0]["name"], "theme");
        assert_eq!(json["views"][0], serde_json::json!({ "event": "assistant.text", "placement": "inline", "render": "floor" }));
        assert_eq!(json["views"][2]["when"], "outcome-is-not-ok");
        let back: OffersWire = serde_json::from_value(json).unwrap();
        assert_eq!(back.prompt_sections, offers.prompt_sections);
        assert_eq!(back.views, views);
        assert!(back.views.iter().all(|v| v.binding().is_ok()), "every floor view binds");
    }

    #[test]
    fn a_command_allowlist_round_trips_as_data() {
        let offers = OffersWire {
            policies: vec![super::PolicyWire {
                name: "allowlist:code-reviewer:builtin.bash".into(),
                allowlist: crate::allowlist::CommandAllowlist {
                    agent: "code-reviewer".into(),
                    tool: "builtin.bash".into(),
                    patterns: vec!["ls *".into()],
                    written: "readonly".into(),
                },
            }],
            ..OffersWire::default()
        };
        let json = serde_json::to_value(&offers).unwrap();
        assert_eq!(json["policies"][0]["agent"], "code-reviewer");
        assert_eq!(json["policies"][0]["patterns"][0], "ls *");
        let back: OffersWire = serde_json::from_value(json).unwrap();
        assert_eq!(back.policies, offers.policies);
        let none = serde_json::to_value(OffersWire::default()).unwrap();
        assert!(none.get("policies").is_none(), "no policies, no field: {none}");
    }

    /// A guest that predates prompt sections and views still loads.
    #[test]
    fn offers_without_sections_or_views_parse() {
        let offers: OffersWire = serde_json::from_str(r#"{"state":[],"agents":[]}"#).unwrap();
        assert!(offers.prompt_sections.is_empty() && offers.views.is_empty());
        let view: ViewDecl = serde_json::from_str(r#"{"event":"error","render":"floor"}"#).unwrap();
        assert_eq!(view, ViewDecl::floor("error"));
    }

    #[test]
    fn load_params_round_trip_with_config_and_data_dir() {
        let params = LoadParams {
            config: serde_json::json!({ "model": "small" }),
            data_dir: Some("/home/u/.orrery/data/git".into()),
            declared: true,
        };
        let json = serde_json::to_value(&params).unwrap();
        assert_eq!(json["config"]["model"], "small");
        let back: LoadParams = serde_json::from_value(json).unwrap();
        assert_eq!(back.config["model"], "small");
        assert_eq!(back.data_dir.as_deref(), Some("/home/u/.orrery/data/git"));
    }

    /// A host that sends `{}`, or a guest that never heard of the fields, still
    /// loads: the config is an empty table and there is no data folder.
    #[test]
    fn an_empty_load_params_means_no_config_and_no_data_folder() {
        let params: LoadParams = serde_json::from_str("{}").unwrap();
        assert_eq!(params.config, serde_json::json!({}));
        assert_eq!(params.data_dir, None);
    }

    #[test]
    fn a_spawn_request_round_trips_over_the_wire() {
        use crate::offer::{SpawnCap, SpawnContext, SpawnRequest};
        let request = SpawnRequest {
            task: "review it".into(),
            name: Some("reviewer".into()),
            tools: Some(vec!["fs.read".into()]),
            model: Some("small".into()),
            max_depth: Some(1),
            context: SpawnContext::Summary,
            attached: true,
            brief_prompt: Some("brief".into()),
            max_turns: Some(8),
            max_micro_usd: Some(500_000),
            config_cap: SpawnCap { max_turns: Some(10), max_micro_usd: None },
            check_in_secs: Some(120),
            ..SpawnRequest::default()
        };
        let json = serde_json::to_value(super::AgentSpawnParams::new("main", request.clone())).unwrap();
        assert_eq!(json["context"], "summary");
        assert!(json.get("grant").is_none(), "an unset field is left out");
        let back: super::AgentSpawnParams = serde_json::from_value(json).unwrap();
        assert_eq!(back.into_request().unwrap(), ("main".to_owned(), request));
    }

    /// `broker/spawn` carries every field of the native request, so a
    /// process guest's spawn is the one an in-process tool would make.
    #[test]
    fn a_broker_spawn_keeps_its_shell_line_and_output_bytes() {
        let params = super::SpawnParams {
            program: "cmd".into(),
            args: vec!["/C".into(), "echo \"hi\"".into()],
            cwd: Some("sub".into()),
            timeout_ms: Some(2000),
            output_bytes: Some(4096),
            shell_line: true,
        };
        let back: super::SpawnParams = serde_json::from_value(serde_json::to_value(&params).unwrap()).unwrap();
        assert_eq!(back.args, params.args);
        assert_eq!(back.timeout_ms, Some(2000));
        assert_eq!(back.output_bytes, Some(4096));
        assert!(back.shell_line);
        let old: super::SpawnParams = serde_json::from_str(r#"{"program":"git"}"#).unwrap();
        assert!(!old.shell_line && old.output_bytes.is_none());
        let reply: super::SpawnReply =
            serde_json::from_str(r#"{"stdout":"before","stderr":"","truncated":false,"timed_out":true}"#).unwrap();
        assert!(reply.timed_out);
    }

    #[test]
    fn a_bare_spawn_is_fresh_and_a_bad_context_names_the_good_ones() {
        let p: super::AgentSpawnParams = serde_json::from_str(r#"{"parent":"main","task":"t"}"#).unwrap();
        assert_eq!(p.into_request().unwrap().1.context, crate::offer::SpawnContext::Fresh);
        let p: super::AgentSpawnParams =
            serde_json::from_str(r#"{"parent":"main","task":"t","context":"clone"}"#).unwrap();
        assert!(p.into_request().unwrap_err().contains("fresh, fork or summary"));
    }

    #[test]
    fn a_guest_declares_a_tool_with_almost_nothing() {
        let wire: ToolWire = serde_json::from_str(r#"{"name":"say"}"#).unwrap();
        let def = wire.into_def();
        assert_eq!(def.name, "say");
        assert!(!def.atomic);
        assert_eq!(def.input_schema["type"], "object");
    }

    #[test]
    fn an_outcome_round_trips_over_the_wire() {
        let reply = CallReply {
            outcome: Outcome::Failed {
                code: "boom".into(),
                message: "it broke".into(),
            },
        };
        let json = serde_json::to_string(&reply).unwrap();
        let back: CallReply = serde_json::from_str(&json).unwrap();
        assert_eq!(back.outcome, reply.outcome);
    }

    /// What a call draws while it runs crosses as `{ call, surface }`, the
    /// surface whole.
    #[test]
    fn a_surface_drawn_during_a_call_round_trips_over_the_wire() {
        let surface = orrery_proto::Surface::new(orrery_proto::SurfaceKind::Markdown {
            value: "# read".into(),
            complete: true,
        });
        let params = super::UiSurfaceParams {
            call: "0192f3a0-0000-7000-8000-000000000001".into(),
            surface: surface.clone(),
        };
        let json = serde_json::to_value(&params).unwrap();
        assert_eq!(json["call"], "0192f3a0-0000-7000-8000-000000000001");
        let back: super::UiSurfaceParams = serde_json::from_value(json).unwrap();
        assert_eq!(back.call, params.call);
        assert_eq!(back.surface, surface);
    }

    /// Plan 39 P8: a route and an `ext/call` error survive the wire whole.
    #[test]
    fn a_route_and_a_call_error_round_trip() {
        use crate::offer::{CallError, RouteAnswer};
        let route = super::RouteWire::from(RouteAnswer::Redirect("boss".into()));
        let json = serde_json::to_value(&route).unwrap();
        assert_eq!(json, serde_json::json!({ "route": "redirect", "to": "boss" }));
        let back: super::RouteWire = serde_json::from_value(json).unwrap();
        assert_eq!(RouteAnswer::from(back), RouteAnswer::Redirect("boss".into()));

        for error in [
            CallError::NoSuch { tool: "a.b".into(), hint: "`a` has c".into() },
            CallError::BadArgument { field: "n".into(), message: "not a number".into() },
            CallError::Denied("no".into()),
            CallError::Failed("broke".into()),
        ] {
            let (message, data) = super::ExtCallErrorData::of(&error);
            let data: super::ExtCallErrorData =
                serde_json::from_value(serde_json::to_value(&data).unwrap()).unwrap();
            assert_eq!(data.into_error(message), error);
        }
    }
}
