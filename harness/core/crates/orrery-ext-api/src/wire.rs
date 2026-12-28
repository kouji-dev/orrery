//! What the host and a guest say to each other: the method names and the
//! serde shapes on the wire.
//!
//! Four methods host→guest, the rest guest→host, and `$/cancel` in both directions.
//! The guest half is what `@getorrery/ext` and the Rust SDK implement; the host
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

use crate::context::{ContextEdit, ContextSectionDecl, ContextView, EntryId};
use crate::events::EventKind;
use crate::intercept::{InterceptFilter, InterceptMode, InterceptRule};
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
/// A guest's answer to a `provider/stream` with `messages_base` when it does
/// not hold that many messages of the conversation: the host sends the same
/// request again, whole. Never shown to anyone.
pub const NEED_FULL: i64 = -32012;

/// Guest → host: list what is under a directory.
pub const BROKER_LIST: &str = "broker/list";
/// Guest → host: read a bounded slice of a file.
pub const BROKER_READ: &str = "broker/read";
/// Guest → host: write a file.
pub const BROKER_WRITE: &str = "broker/write";
/// Guest → host: run a program.
pub const BROKER_SPAWN: &str = "broker/spawn";
/// Guest → host: what the rules say of an action, without doing it,
/// [`CheckParams`]. Answers a [`CheckReply`].
pub const BROKER_CHECK: &str = "broker/check";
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

// Decisions 0074–0084: what an extension asks the host, and the hooks the
// host asks it to answer. Types only until plan 40's later waves wire them.

/// Guest → host: what session this is (decision 0074). Answers [`SessionInfo`].
pub const SESSION_INFO: &str = "session/info";

/// Guest → host: one completion through the host, which signs, sends, audits
/// and charges it (decision 0075), [`ModelCallParams`]. Answers a
/// [`ModelCallReply`]. A `$/cancel` stops it.
pub const MODEL_COMPLETE: &str = "model/complete";
/// Host → guest, a notification: one event of a streamed `model/complete`,
/// [`ModelEventParams`].
pub const MODEL_EVENT: &str = "model/event";
/// Guest → host: the models this extension may name. Answers a
/// [`ModelListReply`].
pub const MODEL_LIST: &str = "model/list";

/// Guest → host: send input to the session's run, as a client's `run.send`
/// does (decision 0078), [`RunSendParams`]. Answers a
/// [`SendResult`](orrery_proto::SendResult).
pub const RUN_SEND: &str = "run/send";
/// Guest → host: the run's state and how much input waits. Answers a
/// [`RunStatusReply`].
pub const RUN_STATUS: &str = "run/status";
/// Host → guest: one of its drivers, after a completed task
/// ([`DriverAfterTaskParams`] → [`DriverAfterTaskReply`]). No answer in time
/// is no input: the run ends as it would have.
pub const DRIVER_AFTER_TASK: &str = "driver/afterTask";
/// Guest → host: start a timer the host holds, [`TimerSetParams`]. Answers a
/// [`TimerSetReply`].
pub const TIMER_SET: &str = "timer/set";
/// Guest → host: drop a timer, [`TimerCancelParams`]. Answers
/// `{ "cancelled": bool }`.
pub const TIMER_CANCEL: &str = "timer/cancel";
/// Host → guest, a notification: a timer fired, [`TimerFiredParams`]. It
/// starts a parked guest.
pub const TIMER_FIRED: &str = "timer/fired";

/// Guest → host: add 0006's `ext.message`, text the model sees from the next
/// pass, written by the kernel (decision 0079), [`SessionAppendParams`].
/// Answers `{ "entry": <id> }`.
pub const SESSION_APPEND: &str = "session/append";

/// Guest → host: hide tools from this session's visible set (decision 0082),
/// [`ToolsParams`]. Answers a [`ToolsVisibleReply`].
pub const TOOLS_HIDE: &str = "tools/hide";
/// Guest → host: lift its own hides, [`ToolsParams`]. Answers a
/// [`ToolsVisibleReply`]. Nothing shows a tool the visible set excludes.
pub const TOOLS_SHOW: &str = "tools/show";
/// Host → guest: its tool selector, once per turn ([`ToolsSelectParams`] →
/// [`ToolSelection`]).
pub const TOOLS_SELECT: &str = "tools/select";

/// Guest → host: show the host's own toast, labelled with the extension
/// (decision 0083), [`UiNotifyParams`]. Answers `{}`.
pub const UI_NOTIFY: &str = "ui/notify";
/// Guest → host: set one segment of the host's status line, latest only,
/// [`UiStatusParams`]. Answers `{}`.
pub const UI_STATUS: &str = "ui/status";
/// Guest → host, any time after `ext/load`: place a surface in one of the
/// host's placements, [`UiShowParams`] (decision 0088). The same id replaces it
/// in place; a new placement moves it. Unlike [`UI_SURFACE`] it is not tied to
/// a call: it belongs to the session. Answers `{}`.
pub const UI_SHOW: &str = "ui/show";
/// Guest → host, any time after `ext/load`: remove a surface it placed,
/// [`UiHideParams`]. Answers `{}`.
pub const UI_HIDE: &str = "ui/hide";
/// Both ways, one A2UI v1.0 message, [`UiA2uiParams`] (decision 0122 §6):
/// guest → host, `createSurface`, `updateComponents`, `updateDataModel` or
/// `deleteSurface` for the surfaces it owns, answered `{}` or refused naming
/// the JSON path; host → guest, a notification carrying an `action`, a press
/// on one of its surfaces that is not one of the host's own events.
pub const UI_A2UI: &str = "ui/a2ui";

/// Host → guest: one of its interceptors (decision 0081),
/// [`InterceptorRunParams`] → [`InterceptorRunReply`].
pub const INTERCEPTOR_RUN: &str = "interceptor/run";

/// Host → guest: its context builder, once per pass (decision 0080),
/// [`ContextBuildParams`] → [`ContextBuildReply`].
pub const CONTEXT_BUILD: &str = "context/build";
/// Host → guest: its context builder's answer for the top of the prompt, at the
/// start, at a checkpoint and with `every_turn` at each turn boundary (decision
/// 0115 §5), [`ContextTopParams`] → [`ContextTopReply`].
pub const CONTEXT_TOP: &str = "context/top";
/// Host → guest: one of its context sections, under a short deadline,
/// [`ContextSectionParams`] → [`ContextSectionReply`].
pub const CONTEXT_SECTION: &str = "context/section";
/// Host → guest: `memory.save`, [`MemorySaveParams`] → [`MemorySaveReply`].
pub const MEMORY_SAVE: &str = "memory/save";
/// Host → guest: `memory.search`, [`MemorySearchParams`] →
/// [`MemoryEntriesReply`].
pub const MEMORY_SEARCH: &str = "memory/search";
/// Host → guest: `memory.forget`, [`MemoryForgetParams`]. Answers `{}`.
pub const MEMORY_FORGET: &str = "memory/forget";
/// Host → guest: automatic recall at turn start, [`MemorySearchParams`] →
/// [`MemoryEntriesReply`]. Optional: a guest that does not answer recalls
/// nothing.
pub const MEMORY_RECALL: &str = "memory/recall";
/// Host → guest: one compaction, at overflow or for the `context.compact`
/// tool, [`CompactorCompactParams`] → [`CompactorCompactReply`].
pub const COMPACTOR_COMPACT: &str = "compactor/compact";

/// Host → guest: its MCP connector connects a server (decision 0084),
/// [`McpConnectParams`] → [`McpLinkReply`].
pub const MCP_CONNECT: &str = "mcp/connect";
/// Host → guest: the tools a connected server lists, [`McpLinkParams`] →
/// [`McpToolsReply`].
pub const MCP_TOOLS: &str = "mcp/tools";
/// Host → guest: one call to a server's tool, already policy-checked,
/// [`McpCallParams`] → [`CallReply`].
pub const MCP_CALL: &str = "mcp/call";
/// Host → guest: the prompts a server lists, [`McpLinkParams`] →
/// [`McpPromptsReply`].
pub const MCP_PROMPTS: &str = "mcp/prompts";
/// Host → guest: the resources a server lists, [`McpLinkParams`] →
/// [`McpResourcesReply`].
pub const MCP_RESOURCES: &str = "mcp/resources";
/// Host → guest: drop a connection, [`McpLinkParams`]. Answers `{}`.
pub const MCP_DISCONNECT: &str = "mcp/disconnect";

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
    /// What one result may be, as its JSON in bytes, before the model gets
    /// only part of it. Absent from an older host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_bytes: Option<u64>,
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
                result_bytes: c.result_bytes,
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
    /// Bus kinds it subscribes to as soon as a session opens: the host starts
    /// it then, not on first use (decision 0074).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subscribes: Vec<EventKind>,
    /// Interceptor rules the host applies in process, with no call (decision
    /// 0081).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<InterceptRule>,
    /// Its per-pass context sections (decision 0080).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context_sections: Vec<ContextSectionDecl>,
}

/// One hook a guest answers itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookWire {
    /// `policy`, `router`, `interceptor`, `driver`, `context`, `section`,
    /// `memory`, `compactor`, `selector` or `connector`.
    pub kind: String,
    /// Its name, unique within the extension and the kind.
    pub name: String,
    /// An interceptor's point: `tool.before`, `tool.after`, `context.build`,
    /// `memory.recall`, `provider.before`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// An interceptor's mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<InterceptMode>,
    /// Which calls reach an interceptor; absent, every call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<InterceptFilter>,
    /// A context builder that answers `context/top`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub top: bool,
    /// A context builder asked at every turn boundary too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub every_turn: bool,
    /// A context builder with no `context/build`: only the top is asked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub top_only: bool,
}

impl HookWire {
    /// A hook of `kind` named `name`, with no interceptor fields.
    #[must_use]
    pub fn new(kind: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            name: name.into(),
            phase: None,
            mode: None,
            top: false,
            every_turn: false,
            top_only: false,
            filter: None,
        }
    }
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
            CallError::NoSuch { tool, hint } => Self::NoSuch {
                tool: tool.clone(),
                hint: hint.clone(),
            },
            CallError::BadArgument { field, .. } => Self::BadArgument {
                field: field.clone(),
            },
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
    /// Where it runs; absent from an older host (decision 0074).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<CallAt>,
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
    /// Where it runs; absent from an older host (decision 0074).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<CallAt>,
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
    /// What kind of answer it asks for (decision 0083); absent keeps the
    /// behaviour above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<AskKind>,
}

/// What kind of answer `person/ask` asks for. The answer is a string, or JSON
/// for `many` and `form`.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum AskKind {
    /// One choice, or several.
    Choose {
        /// The choices.
        choices: Vec<String>,
        /// Several may be chosen.
        #[serde(default)]
        many: bool,
    },
    /// Yes or no.
    Confirm {
        /// More about what is being confirmed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// A line, or several.
    Text {
        /// What the empty field shows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
        /// Several lines.
        #[serde(default)]
        multiline: bool,
    },
    /// Several fields at once, drawn as the `form` surface.
    Form {
        /// The fields.
        fields: Vec<orrery_proto::Field>,
    },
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
    /// What it can carry out for the context, per model prefix, first match
    /// wins (decision 0115 §6).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context: Vec<(String, orrery_provider::ContextOps)>,
    /// Whether it has a login.
    #[serde(default)]
    pub signs_in: bool,
    /// Its OAuth sign-in, which the host runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth: Option<crate::def::OAuthDecl>,
    /// A login the person runs themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_command: Option<String>,
    /// What the screen before using it warns of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_warning: Option<String>,
    /// That screen's last line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_foot: Option<String>,
    /// The variables its credential is read from, first that answers wins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vars: Vec<AuthVarWire>,
    /// Whether its `provider/stream` takes a request carrying only the
    /// messages after `messages_base` ([`RequestWire::messages_base`]). Absent:
    /// every request is whole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub request_delta: bool,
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
    /// The effort asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Which messages are reminders for this turn only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub one_turn: Vec<usize>,
    /// Tools the model can load by reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deferred_tools: Vec<orrery_proto::ToolDescriptor>,
    /// Old tool results for the provider to clear: `(trigger, keep, at least)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear_results: Option<(u64, u32, u64, Vec<String>)>,
    /// Reasoning bound to an edited prefix may no longer hold.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prefix_edited: bool,
    /// The chain of requests this one belongs to, for a guest that declared
    /// `request_delta`: `<conversation>.<chain>`, opaque on both sides of the
    /// last dot. Every request in a chain is the one before plus messages; a
    /// whole request under a new chain ends the conversation's older ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// With `conversation`: `messages` are what follows the first
    /// `messages_base` messages of the conversation's last request. Absent: a
    /// whole request. A guest that does not hold that many answers
    /// [`NEED_FULL`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub messages_base: Option<usize>,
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
            effort: r.effort.clone(),
            one_turn: r.one_turn.clone(),
            deferred_tools: r.deferred_tools.to_vec(),
            clear_results: r
                .clear_results
                .clone()
                .map(|c| (c.trigger_tokens, c.keep, c.at_least_tokens, c.exclude)),
            prefix_edited: r.prefix_edited,
            conversation: None,
            messages_base: None,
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
        request.effort = r.effort;
        request.one_turn = r.one_turn;
        request.deferred_tools = r.deferred_tools.into();
        request.clear_results =
            r.clear_results
                .map(|(trigger_tokens, keep, at_least_tokens, exclude)| {
                    orrery_provider::ClearResults {
                        trigger_tokens,
                        keep,
                        at_least_tokens,
                        exclude,
                    }
                });
        request.prefix_edited = r.prefix_edited;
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
    /// The grading it is for; absent outside grading, where it reads this
    /// session (decision 0079).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<u64>,
    /// The branch to read: while grading, the case's own transcript, nothing
    /// else; otherwise the caller's own branch.
    pub branch: orrery_proto::BranchId,
    /// After this entry; absent means from the last compaction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<EntryId>,
    /// How many entries at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// What `session/read` answers: the branch as a model would see it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionReadReply {
    /// Oldest first.
    pub messages: Vec<orrery_proto::Message>,
    /// Where the next page starts, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<EntryId>,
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
    /// Where it runs; absent from an older host (decision 0074).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<CallAt>,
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

/// What `broker/check` is given: the aspect (`read`, `write`, `spawn`,
/// `net`) and what it acts on (a path, a command line, a host).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckParams {
    /// `read`, `write`, `spawn` or `net`.
    pub aspect: String,
    /// The path, command line or host.
    pub target: String,
}

/// What `broker/check` answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckReply {
    /// `allow`, `ask` or `deny`.
    pub verdict: String,
    /// Why, for a `deny`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl CheckParams {
    /// The wire form of `action`.
    #[must_use]
    pub fn of(action: &crate::broker::CheckAction) -> Self {
        use crate::broker::CheckAction as A;
        let (aspect, target) = match action {
            A::Read(p) => ("read", p.display().to_string()),
            A::Write(p) => ("write", p.display().to_string()),
            A::Spawn(line) => ("spawn", line.clone()),
            A::Net(host) => ("net", host.clone()),
        };
        Self {
            aspect: aspect.to_owned(),
            target,
        }
    }

    /// The action it names, if the aspect is one of the four.
    #[must_use]
    pub fn action(&self) -> Option<crate::broker::CheckAction> {
        use crate::broker::CheckAction as A;
        Some(match self.aspect.as_str() {
            "read" => A::Read(self.target.clone().into()),
            "write" => A::Write(self.target.clone().into()),
            "spawn" => A::Spawn(self.target.clone()),
            "net" => A::Net(self.target.clone()),
            _ => return None,
        })
    }
}

impl CheckReply {
    /// The wire form of `verdict`.
    #[must_use]
    pub fn of(verdict: &crate::broker::CheckVerdict) -> Self {
        use crate::broker::CheckVerdict as V;
        match verdict {
            V::Allow => Self {
                verdict: "allow".to_owned(),
                reason: None,
            },
            V::Ask => Self {
                verdict: "ask".to_owned(),
                reason: None,
            },
            V::Deny { reason } => Self {
                verdict: "deny".to_owned(),
                reason: Some(reason.clone()),
            },
        }
    }

    /// The verdict it carries; anything unknown is `ask`, the careful one.
    #[must_use]
    pub fn verdict(&self) -> crate::broker::CheckVerdict {
        use crate::broker::CheckVerdict as V;
        match self.verdict.as_str() {
            "allow" => V::Allow,
            "deny" => V::Deny {
                reason: self.reason.clone().unwrap_or_default(),
            },
            _ => V::Ask,
        }
    }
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
    /// The extension's own machinery (`SpawnRequest`'s `own`, decision 0132 §8);
    /// left out when false, so an older host reads the same request.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
    /// Keep both ends of a long output (`SpawnRequest`'s `both_ends`); left out when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both_ends: bool,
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
        Self {
            stream,
            bytes: B64.encode(bytes),
        }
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

/// Where a host → guest call runs (decision 0074): on `tool/call`,
/// `policy/check`, `router/route` and every hook. An older host sends none.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallAt {
    /// The session.
    pub session: orrery_proto::SessionId,
    /// Its branch.
    pub branch: orrery_proto::BranchId,
    /// The turn, while one runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<orrery_proto::TurnId>,
    /// `main`, or a spawned agent's id.
    pub agent: String,
    /// The tool call in flight, on `tool/call`: what a segment the call
    /// causes is parented to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<orrery_proto::CallId>,
}

impl CallAt {
    /// `agent`, on `branch` of `session`, between turns.
    #[must_use]
    pub fn new(
        session: orrery_proto::SessionId,
        branch: orrery_proto::BranchId,
        agent: impl Into<String>,
    ) -> Self {
        Self {
            session,
            branch,
            turn: None,
            agent: agent.into(),
            call: None,
        }
    }

    /// Inside tool call `call`.
    #[must_use]
    pub fn in_call(mut self, call: orrery_proto::CallId) -> Self {
        self.call = Some(call);
        self
    }

    /// During this turn.
    #[must_use]
    pub fn in_turn(mut self, turn: orrery_proto::TurnId) -> Self {
        self.turn = Some(turn);
        self
    }
}

/// What `session/info` answers.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    /// The session.
    pub session: orrery_proto::SessionId,
    /// Its current branch.
    pub branch: orrery_proto::BranchId,
    /// The workspace it runs in.
    pub workspace: String,
    /// The profile it runs under.
    pub profile: String,
    /// Main's model, as `provider:model`.
    pub model: String,
    /// The window that model runs at, in tokens (decision 0070).
    pub window: u64,
    /// What the last pass used of it; absent before the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<u64>,
}

/// Which model a `model/complete` asks for. The host resolves it to one this
/// extension may call.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelRef {
    /// The caller's: the agent whose turn or tool call led here.
    #[default]
    Caller,
    /// The session's main model, whoever called.
    Session,
    /// One of this extension's own settings: `{ "config": "model" }` reads
    /// `[extensions.<id>].model`. Unset falls back.
    Config(String),
    /// Whatever a role is bound to: `{ "role": "summariser" }`.
    Role(orrery_proto::Role),
    /// A `provider:model` that `[requires] model` names.
    Named(String),
}

/// What a `model/complete` does when the model it asked for cannot be called.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fallback {
    /// Use the caller's model, and say so in the reply.
    #[default]
    Caller,
    /// Fail, naming why.
    Fail,
}

/// What `model/complete` is given.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelCallParams {
    /// Which model.
    #[serde(default)]
    pub model: ModelRef,
    /// The system prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// The conversation.
    pub messages: Vec<orrery_proto::Message>,
    /// As an agent definition spells it: `low`, `medium`, `high`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The output ceiling; absent, the host's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
    /// Stream it: the guest's name for the stream, which each `model/event`
    /// carries. Absent: the events come collected in the reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<u64>,
    /// When the model cannot be called.
    #[serde(default)]
    pub fallback: Fallback,
    /// Where the call runs (decision 0074): the call or turn it was made in,
    /// which `ModelRef::Caller` resolves through and a segment is parented to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<CallAt>,
}

impl ModelCallParams {
    /// One completion of `messages` from the caller's model.
    #[must_use]
    pub fn new(messages: Vec<orrery_proto::Message>) -> Self {
        Self {
            model: ModelRef::Caller,
            system: None,
            messages,
            effort: None,
            max_output_tokens: None,
            stream: None,
            fallback: Fallback::Caller,
            at: None,
        }
    }
}

/// What a `model/event` notification carries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelEventParams {
    /// The stream, as `model/complete` named it.
    pub stream: u64,
    /// One event.
    pub event: orrery_provider::ModelEvent,
}

/// What `model/complete` answers.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelCallReply {
    /// Every event, in order; empty when they were streamed.
    #[serde(default)]
    pub events: Vec<orrery_provider::ModelEvent>,
    /// What it cost.
    #[serde(default)]
    pub usage: orrery_proto::Usage,
    /// The model that answered, as `provider:model`.
    pub model: String,
    /// Why it is not the one asked for, when it is not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fell_back: Option<String>,
}

impl ModelCallReply {
    /// `model` answered with `events`, costing `usage`.
    #[must_use]
    pub fn new(
        model: impl Into<String>,
        events: Vec<orrery_provider::ModelEvent>,
        usage: orrery_proto::Usage,
    ) -> Self {
        Self {
            events,
            usage,
            model: model.into(),
            fell_back: None,
        }
    }
}

/// What `model/list` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelListReply {
    /// The models it may name, as `provider:model`.
    pub models: Vec<String>,
}

/// How input or an entry an extension adds is shown. Never as the person's
/// (decisions 0053, 0076).
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shown {
    /// As a message from the extension, named.
    #[default]
    Message,
    /// A one-line lead in its place, as a turn nobody typed: `{ "lead": "…" }`.
    Lead(String),
    /// Not drawn; still in the session log and the audit.
    Hidden,
}

/// What `run/send` is given.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunSendParams {
    /// The input.
    pub input: orrery_proto::UserInput,
    /// Steer, queue or inject.
    #[serde(default)]
    pub target: orrery_proto::SendTarget,
    /// How the thread shows it.
    #[serde(default)]
    pub shown: Shown,
    /// `main` when absent, or one of the agents this extension spawned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

impl RunSendParams {
    /// `input` to main, steering, shown as the extension's.
    #[must_use]
    pub fn new(input: orrery_proto::UserInput) -> Self {
        Self {
            input,
            target: orrery_proto::SendTarget::default(),
            shown: Shown::Message,
            to: None,
        }
    }
}

/// What `run/status` answers.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunStatusReply {
    /// `idle`, `running`, `waiting`, `done` or `failed`: the host's run state
    /// word, until `RunState` moves to `orrery-proto`.
    pub state: String,
    /// How much input waits in the inbox.
    #[serde(default)]
    pub pending: u32,
}

impl RunStatusReply {
    /// A run in `state` with `pending` inputs waiting.
    #[must_use]
    pub fn new(state: impl Into<String>, pending: u32) -> Self {
        Self {
            state: state.into(),
            pending,
        }
    }
}

/// What `driver/afterTask` is given: `DriverHandler::after_task`'s arguments.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverAfterTaskParams {
    /// Which of its drivers.
    pub name: String,
    /// Where it runs.
    pub at: CallAt,
    /// The main agent's last word.
    pub last: String,
    /// How many tasks the run has completed.
    pub tasks: u32,
}

impl DriverAfterTaskParams {
    /// Driver `name`, after `tasks` tasks ending on `last`.
    #[must_use]
    pub fn new(name: impl Into<String>, at: CallAt, last: impl Into<String>, tasks: u32) -> Self {
        Self {
            name: name.into(),
            at,
            last: last.into(),
            tasks,
        }
    }
}

/// What `driver/afterTask` answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DriverAfterTaskReply {
    /// The next input; absent, the run ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<orrery_proto::UserInput>,
}

/// What `timer/set` is given.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerSetParams {
    /// How long from now, in milliseconds.
    pub after_ms: u64,
    /// Given back when it fires.
    pub tag: String,
    /// Hold the current run until it fires or is cancelled, for at most
    /// `limits.holdMs`.
    #[serde(default)]
    pub hold: bool,
}

impl TimerSetParams {
    /// A timer firing `tag` after `after_ms`, holding nothing.
    #[must_use]
    pub fn new(after_ms: u64, tag: impl Into<String>) -> Self {
        Self {
            after_ms,
            tag: tag.into(),
            hold: false,
        }
    }
}

/// What `timer/set` answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerSetReply {
    /// The timer's id.
    pub timer: u64,
}

/// What `timer/cancel` is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerCancelParams {
    /// The timer `timer/set` answered with.
    pub timer: u64,
}

/// What a `timer/fired` notification carries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerFiredParams {
    /// The timer.
    pub timer: u64,
    /// The tag it was set with.
    pub tag: String,
}

/// What `session/append` is given.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAppendParams {
    /// What the model sees from the next pass.
    pub text: String,
    /// How the thread shows it.
    #[serde(default)]
    pub shown: Shown,
}

impl SessionAppendParams {
    /// `text`, shown as the extension's.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            shown: Shown::Message,
        }
    }
}

/// What `tools/hide` and `tools/show` are given.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolsParams {
    /// Tool globs.
    pub tools: Vec<String>,
}

/// What `tools/hide` and `tools/show` answer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolsVisibleReply {
    /// The session's visible set now.
    pub visible: Vec<String>,
}

/// What `tools/select` is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolsSelectParams {
    /// Which of its selectors.
    pub name: String,
    /// Where it runs.
    pub at: CallAt,
    /// The visible set.
    pub visible: Vec<orrery_proto::ToolDescriptor>,
}

/// What `tools/select` answers: how the visible set is offered. Both lists
/// are subsets of it; the kernel drops anything else.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSelection {
    /// Declared to the model.
    #[serde(default)]
    pub declared: Vec<String>,
    /// Not declared; callable once core's tool search found it.
    #[serde(default)]
    pub searchable: Vec<String>,
}

impl ToolSelection {
    /// `declared` up front, `searchable` behind the search.
    #[must_use]
    pub fn new(declared: Vec<String>, searchable: Vec<String>) -> Self {
        Self {
            declared,
            searchable,
        }
    }
}

/// How loud a `ui/notify` is.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotifyLevel {
    /// For information.
    #[default]
    Info,
    /// Worth a look.
    Warn,
    /// Something failed.
    Error,
}

/// What `ui/notify` is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiNotifyParams {
    /// How loud.
    #[serde(default)]
    pub level: NotifyLevel,
    /// What to say.
    pub text: String,
}

/// What `ui/status` is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiStatusParams {
    /// Which of its segments.
    pub key: String,
    /// Its text; absent clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// What `ui/show` is given: exactly one of `surface` (a fixed tree), `a2ui`
/// (a whole A2UI surface, `createSurface`'s body) or `declared` (a surface an
/// extension declared in `[surface.<id>]`, by `<ext>.<id>`, with `data` laid
/// over its data model). [`UiShowParams::check`] says which is wrong.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiShowParams {
    /// Its id: the same id replaces in place.
    pub id: String,
    /// Where it goes.
    pub placement: crate::Placement,
    /// What it shows: a fixed tree (decision 0088).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<orrery_proto::Surface>,
    /// Or a whole A2UI surface (decision 0122 §6); its `surfaceId` is `id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a2ui: Option<orrery_proto::a2ui::CreateSurface>,
    /// Or a declared surface, by `<ext>.<id>` (decision 0124).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared: Option<String>,
    /// With `declared`: values laid over its data model, one JSON object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    /// What a client that cannot draw `surface` draws instead (decision 0086).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<orrery_proto::Surface>,
    /// The label drawn above it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// What `orrery-ext/1` sent in `ui/show` and `orrery-ext/2` refuses
/// (decision 0122 §8), each with its fix.
const REMOVED_SHOW_KEYS: &[(&str, &str)] = &[
    (
        "component",
        "declare the surface in `[surface.<id>] path` and show it with `declared`, or send it whole as `a2ui`",
    ),
    (
        "structure",
        "send the surface as `a2ui` (a createSurface body), or over `ui/a2ui`",
    ),
];

impl UiShowParams {
    /// Exactly one of `surface`, `a2ui` or `declared`; `data` only with
    /// `declared`, and only an object.
    ///
    /// # Errors
    ///
    /// What is wrong, and what to send instead.
    pub fn check(&self) -> Result<(), String> {
        let id = &self.id;
        let given = [
            self.surface.is_some(),
            self.a2ui.is_some(),
            self.declared.is_some(),
        ];
        match given.iter().filter(|g| **g).count() {
            1 => {}
            0 => {
                return Err(format!(
                    "ui.show `{id}`: give one of `surface`, `a2ui` or `declared`"
                ));
            }
            _ => {
                return Err(format!(
                    "ui.show `{id}`: give only one of `surface`, `a2ui` or `declared`, not several"
                ));
            }
        }
        match &self.data {
            Some(_) if self.declared.is_none() => Err(format!(
                "ui.show `{id}`: `data` goes with `declared`; a whole surface carries its own `dataModel`"
            )),
            Some(d) if !d.is_object() => Err(format!(
                "ui.show `{id}`: `data` must be one JSON object, like {{\"failed\": 0}}"
            )),
            _ => Ok(()),
        }
    }

    /// Why a raw `ui/show` payload is refused: a key `orrery-ext/1` took and
    /// `/2` removed, naming its replacement and the docs page.
    #[must_use]
    pub fn removed_key(raw: &serde_json::Value) -> Option<String> {
        REMOVED_SHOW_KEYS.iter().find(|(k, _)| raw.get(*k).is_some()).map(|(k, fix)| {
            format!("ui.show: `{k}` was removed with orrery/1 (decision 0122): {fix}. See https://getorrery.dev/extend/catalog")
        })
    }
}

/// What `ui/a2ui` carries: one A2UI v1.0 message (decision 0122).
pub type UiA2uiParams = orrery_proto::a2ui::Message;

/// What `ui/hide` is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiHideParams {
    /// The id it was shown with.
    pub id: String,
}

/// What `interceptor/run` is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InterceptorRunParams {
    /// Which of its interceptors.
    pub name: String,
    /// The point: [`WirePhase::NAME`](crate::intercept::WirePhase::NAME).
    pub phase: String,
    /// Where it runs.
    pub at: CallAt,
    /// The point's payload.
    pub payload: Value,
}

/// An interceptor's [`Verdict`](orrery_proto::Verdict), as the wire carries
/// it.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum VerdictWire {
    /// Carry on.
    Continue,
    /// Carry on with this payload instead.
    Rewrite {
        /// The point's payload, rewritten.
        payload: Value,
    },
    /// Do not carry on.
    Deny {
        /// Why, in words a person can act on.
        reason: String,
    },
    /// Do not carry on; this is what happened.
    Handled {
        /// What to report.
        result: Outcome,
    },
}

/// What `interceptor/run` answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InterceptorRunReply {
    /// Its verdict.
    pub verdict: VerdictWire,
}

/// What `context/build` is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContextBuildParams {
    /// Which of its builders.
    pub name: String,
    /// Where it runs.
    pub at: CallAt,
    /// The branch since the last compaction.
    pub view: ContextView,
}

/// What `context/build` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextBuildReply {
    /// The edits to this pass.
    #[serde(default)]
    pub edits: Vec<ContextEdit>,
}

/// One block of the top of the prompt, named so a builder can find the one it
/// meant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopSection {
    /// `base`, `instructions`, `skills`, `focus`, or a builder's own.
    pub name: String,
    /// The text.
    pub text: String,
}

/// What `context/top` is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextTopParams {
    /// Which of its builders.
    pub name: String,
    /// Where it runs.
    pub at: CallAt,
    /// Why it is asked: `start`, `checkpoint` or `turn`.
    pub reason: String,
    /// Which agent the top is for.
    pub agent: String,
    /// What Orrery's default would send.
    #[serde(default)]
    pub sections: Vec<TopSection>,
    /// A person's or an extension's prompt at the last compaction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    /// The summary the compaction wrote, at `checkpoint`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

/// What `context/top` answers: the sections to send, or none to keep them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextTopReply {
    /// In the order to send them. Core adds the tool section when a provider
    /// needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sections: Option<Vec<TopSection>>,
}

/// What `context/section` is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSectionParams {
    /// Which of its sections.
    pub name: String,
    /// Where it runs.
    pub at: CallAt,
}

/// What `context/section` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSectionReply {
    /// Its text this pass; absent, nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// What `memory/save` is given: core's `memory.save {text, scope}`, already
/// policy-checked under `mem.write(<scope>)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySaveParams {
    /// Which of its memories.
    pub name: String,
    /// Where it runs.
    pub at: CallAt,
    /// What to keep.
    pub text: String,
    /// Where it is kept.
    pub scope: String,
}

/// What `memory/save` answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySaveReply {
    /// What `memory.forget` names it by.
    pub id: String,
}

/// What `memory/search` and `memory/recall` are given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySearchParams {
    /// Which of its memories.
    pub name: String,
    /// Where it runs.
    pub at: CallAt,
    /// What to find.
    pub query: String,
    /// Where to look; absent, every scope the caller may read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

/// What `memory/search` and `memory/recall` answer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryEntriesReply {
    /// What was found, as the memory extension shapes it.
    #[serde(default)]
    pub entries: Vec<Value>,
}

/// What `memory/forget` is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryForgetParams {
    /// Which of its memories.
    pub name: String,
    /// Where it runs.
    pub at: CallAt,
    /// What `memory/save` answered.
    pub id: String,
}

/// What `compactor/compact` is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompactorCompactParams {
    /// Which of its compactors.
    pub name: String,
    /// Where it runs.
    pub at: CallAt,
    /// The kernel's compaction plan: what to compact, and within what.
    pub plan: Value,
    /// The last entry the summary stands in for, when the model asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upto: Option<EntryId>,
    /// What the summary must keep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    /// Text added to the summariser's prompt for this compaction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
}

/// What `compactor/compact` answers: the kernel's compaction result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompactorCompactReply {
    /// What was compacted, as the kernel's `Compacted`.
    pub compacted: Value,
}

/// What `mcp/connect` is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpConnectParams {
    /// Which of its connectors.
    pub name: String,
    /// The server's `[mcp_servers.<name>]` table, its secrets resolved by the
    /// host only where it signs.
    pub server: Value,
}

/// What `mcp/connect` answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpLinkReply {
    /// The connection, as the connector names it.
    pub link: String,
}

/// What `mcp/tools`, `mcp/prompts`, `mcp/resources` and `mcp/disconnect` are
/// given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpLinkParams {
    /// Which of its connectors.
    pub name: String,
    /// The connection `mcp/connect` answered with.
    pub link: String,
}

/// What `mcp/tools` answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct McpToolsReply {
    /// The server's tools.
    #[serde(default)]
    pub tools: Vec<orrery_proto::ToolDescriptor>,
}

/// What `mcp/call` is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpCallParams {
    /// Which of its connectors.
    pub name: String,
    /// The connection.
    pub link: String,
    /// The server's own name for the tool.
    pub tool: String,
    /// Its input.
    #[serde(default)]
    pub input: Value,
    /// Where it runs.
    pub at: CallAt,
}

/// What `mcp/prompts` answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct McpPromptsReply {
    /// The server's prompts, as MCP lists them.
    #[serde(default)]
    pub prompts: Vec<Value>,
}

/// What `mcp/resources` answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct McpResourcesReply {
    /// The server's resources, as MCP lists them.
    #[serde(default)]
    pub resources: Vec<Value>,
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
            prompt_sections: vec![PromptSectionWire {
                name: "theme".into(),
                text: "It is dark.".into(),
            }],
            views: views.clone(),
            ..OffersWire::default()
        };
        let json = serde_json::to_value(&offers).unwrap();
        assert_eq!(json["prompt_sections"][0]["name"], "theme");
        assert_eq!(
            json["views"][0],
            serde_json::json!({ "event": "assistant.text", "placement": "inline", "render": "floor" })
        );
        assert_eq!(json["views"][2]["when"], "outcome-is-not-ok");
        let back: OffersWire = serde_json::from_value(json).unwrap();
        assert_eq!(back.prompt_sections, offers.prompt_sections);
        assert_eq!(back.views, views);
        assert!(
            back.views.iter().all(|v| v.binding().is_ok()),
            "every floor view binds"
        );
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
        assert!(
            none.get("policies").is_none(),
            "no policies, no field: {none}"
        );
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
            config_cap: SpawnCap {
                max_turns: Some(10),
                max_micro_usd: None,
            },
            check_in_secs: Some(120),
            ..SpawnRequest::default()
        };
        let json =
            serde_json::to_value(super::AgentSpawnParams::new("main", request.clone())).unwrap();
        assert_eq!(json["context"], "summary");
        assert!(json.get("grant").is_none(), "an unset field is left out");
        let back: super::AgentSpawnParams = serde_json::from_value(json).unwrap();
        assert_eq!(back.into_request().unwrap(), ("main".to_owned(), request));
    }

    /// What one result may be crosses when the host says it, and an older
    /// host's budget still parses.
    #[test]
    fn a_budget_says_what_one_result_may_be_or_nothing() {
        let old = r#"{"wall_clock_ms":1,"output_bytes":2,"memory_bytes":null}"#;
        let mut budget: super::CeilingWire = serde_json::from_str(old).unwrap();
        assert_eq!(budget.result_bytes, None);
        assert_eq!(serde_json::to_string(&budget).unwrap(), old);
        budget.result_bytes = Some(3);
        assert_eq!(serde_json::to_value(budget).unwrap()["result_bytes"], 3);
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
            own: false,
            both_ends: false,
        };
        assert!(
            serde_json::to_value(&params).unwrap().get("own").is_none(),
            "an unmarked start leaves the wire as it was"
        );
        let back: super::SpawnParams =
            serde_json::from_value(serde_json::to_value(&params).unwrap()).unwrap();
        assert_eq!(back.args, params.args);
        assert_eq!(back.timeout_ms, Some(2000));
        assert_eq!(back.output_bytes, Some(4096));
        assert!(back.shell_line);
        let old: super::SpawnParams = serde_json::from_str(r#"{"program":"git"}"#).unwrap();
        assert!(!old.shell_line && old.output_bytes.is_none());
        let reply: super::SpawnReply = serde_json::from_str(
            r#"{"stdout":"before","stderr":"","truncated":false,"timed_out":true}"#,
        )
        .unwrap();
        assert!(reply.timed_out);
    }

    /// Decision 0132 §8: `own` is on the wire only when set.
    #[test]
    fn an_unmarked_spawn_serialises_with_no_own_key() {
        let mut params: super::SpawnParams =
            serde_json::from_str(r#"{"program":"claude"}"#).unwrap();
        assert!(!params.own);
        assert!(serde_json::to_value(&params).unwrap().get("own").is_none());
        params.own = true;
        assert_eq!(serde_json::to_value(&params).unwrap()["own"], true);
    }

    #[test]
    fn a_bare_spawn_is_fresh_and_a_bad_context_names_the_good_ones() {
        let p: super::AgentSpawnParams =
            serde_json::from_str(r#"{"parent":"main","task":"t"}"#).unwrap();
        assert_eq!(
            p.into_request().unwrap().1.context,
            crate::offer::SpawnContext::Fresh
        );
        let p: super::AgentSpawnParams =
            serde_json::from_str(r#"{"parent":"main","task":"t","context":"clone"}"#).unwrap();
        assert!(
            p.into_request()
                .unwrap_err()
                .contains("fresh, fork or summary")
        );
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
        assert_eq!(
            json,
            serde_json::json!({ "route": "redirect", "to": "boss" })
        );
        let back: super::RouteWire = serde_json::from_value(json).unwrap();
        assert_eq!(
            RouteAnswer::from(back),
            RouteAnswer::Redirect("boss".into())
        );

        for error in [
            CallError::NoSuch {
                tool: "a.b".into(),
                hint: "`a` has c".into(),
            },
            CallError::BadArgument {
                field: "n".into(),
                message: "not a number".into(),
            },
            CallError::Denied("no".into()),
            CallError::Failed("broke".into()),
        ] {
            let (message, data) = super::ExtCallErrorData::of(&error);
            let data: super::ExtCallErrorData =
                serde_json::from_value(serde_json::to_value(&data).unwrap()).unwrap();
            assert_eq!(data.into_error(message), error);
        }
    }

    fn round_trip<
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    >(
        value: &T,
    ) -> serde_json::Value {
        let json = serde_json::to_value(value).unwrap();
        let back: T = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(&back, value);
        json
    }

    fn at() -> super::CallAt {
        super::CallAt::new(
            orrery_proto::SessionId::new(),
            orrery_proto::BranchId::new(),
            "main",
        )
        .in_turn(orrery_proto::TurnId::new())
    }

    /// Decision 0074: `at` is optional both ways, so an older host and an
    /// older guest still talk.
    #[test]
    fn a_call_says_where_it_runs_and_an_old_one_says_nothing() {
        let old: super::PolicyCheckParams =
            serde_json::from_str(r#"{"name":"p","agent":"main","subject":"agent","tool":"a.b"}"#)
                .unwrap();
        assert!(old.at.is_none());
        let json = round_trip(&at());
        assert_eq!(json["agent"], "main");
        let between = super::CallAt::new(
            orrery_proto::SessionId::new(),
            orrery_proto::BranchId::new(),
            "sub-1",
        );
        assert!(round_trip(&between).get("turn").is_none());
        let info = super::SessionInfo {
            session: orrery_proto::SessionId::new(),
            branch: orrery_proto::BranchId::new(),
            workspace: "w".into(),
            profile: "default".into(),
            model: "fixture:echo".into(),
            window: 200_000,
            used: None,
        };
        round_trip(&info);
    }

    #[test]
    fn offers_and_hooks_carry_the_new_fields_and_old_ones_still_parse() {
        use crate::intercept::{InterceptFilter, InterceptMode, InterceptRule};
        let hook = super::HookWire {
            phase: Some("tool.before".into()),
            mode: Some(InterceptMode::Gate),
            filter: Some(InterceptFilter {
                tools: vec!["builtin.bash".into()],
                agents: vec![],
            }),
            ..super::HookWire::new("interceptor", "guard")
        };
        let json = round_trip(&hook);
        assert_eq!(json["mode"], "gate");
        let old: super::HookWire = serde_json::from_str(r#"{"kind":"policy","name":"p"}"#).unwrap();
        assert_eq!(old, super::HookWire::new("policy", "p"));
        assert!(serde_json::to_value(&old).unwrap().get("phase").is_none());

        let offers = OffersWire {
            subscribes: vec![
                crate::events::EventKind::Turn,
                crate::events::EventKind::Tool,
            ],
            rules: vec![InterceptRule::Refuse {
                tools: vec!["x.*".into()],
                reason: "no".into(),
            }],
            context_sections: vec![crate::context::ContextSectionDecl::from_state(
                "todo", "items",
            )],
            ..OffersWire::default()
        };
        let json = serde_json::to_value(&offers).unwrap();
        assert_eq!(json["subscribes"], serde_json::json!(["turn", "tool"]));
        let back: OffersWire = serde_json::from_value(json).unwrap();
        assert_eq!(back.rules, offers.rules);
        assert_eq!(back.context_sections, offers.context_sections);
        let none = serde_json::to_value(OffersWire::default()).unwrap();
        assert!(
            none.get("subscribes").is_none() && none.get("rules").is_none(),
            "{none}"
        );
    }

    /// Decision 0075: the model reference spells as the decision's table.
    #[test]
    fn a_model_call_round_trips_with_its_reference_and_fallback() {
        use super::{Fallback, ModelRef};
        assert_eq!(
            serde_json::to_value(ModelRef::Caller).unwrap(),
            serde_json::json!("caller")
        );
        assert_eq!(
            serde_json::to_value(ModelRef::Config("model".into())).unwrap(),
            serde_json::json!({ "config": "model" })
        );
        assert_eq!(
            serde_json::to_value(ModelRef::Role(orrery_proto::Role::Summariser)).unwrap(),
            serde_json::json!({ "role": "summariser" })
        );
        let mut params = super::ModelCallParams::new(vec![]);
        params.model = ModelRef::Named("openai:gpt-5".into());
        params.fallback = Fallback::Fail;
        params.stream = Some(7);
        let json = round_trip(&params);
        assert_eq!(json["fallback"], "fail");
        let bare: super::ModelCallParams = serde_json::from_str(r#"{"messages":[]}"#).unwrap();
        assert_eq!(bare, super::ModelCallParams::new(vec![]));
        let mut reply =
            super::ModelCallReply::new("fixture:echo", vec![], orrery_proto::Usage::default());
        reply.fell_back = Some("not granted".into());
        round_trip(&reply);
        round_trip(&super::ModelListReply {
            models: vec!["fixture:echo".into()],
        });
    }

    /// Decision 0078: input, the driver and timers.
    #[test]
    fn run_driver_and_timer_shapes_round_trip() {
        use super::Shown;
        assert_eq!(
            serde_json::to_value(Shown::Lead("checkpoint".into())).unwrap(),
            serde_json::json!({ "lead": "checkpoint" })
        );
        assert_eq!(
            serde_json::to_value(Shown::Hidden).unwrap(),
            serde_json::json!("hidden")
        );
        let mut send = super::RunSendParams::new(orrery_proto::UserInput {
            text: "go on".into(),
            ..Default::default()
        });
        send.target = orrery_proto::SendTarget::Queue;
        send.shown = Shown::Lead("goal".into());
        round_trip(&send);
        let bare: super::RunSendParams =
            serde_json::from_str(r#"{"input":{"text":"hi"}}"#).unwrap();
        assert_eq!(bare.shown, Shown::Message);
        round_trip(&super::RunStatusReply::new("running", 2));
        round_trip(&super::DriverAfterTaskParams::new("goal", at(), "done", 3));
        round_trip(&super::DriverAfterTaskReply::default());
        let mut timer = super::TimerSetParams::new(5000, "poll");
        timer.hold = true;
        round_trip(&timer);
        round_trip(&super::TimerSetReply { timer: 1 });
        round_trip(&super::TimerCancelParams { timer: 1 });
        round_trip(&super::TimerFiredParams {
            timer: 1,
            tag: "poll".into(),
        });
    }

    /// Decision 0079: `grade` became optional; a grader's read is unchanged.
    #[test]
    fn a_session_read_pages_and_a_graders_still_parses() {
        let branch = orrery_proto::BranchId::new();
        let grader: super::SessionReadParams =
            serde_json::from_value(serde_json::json!({ "grade": 4, "branch": branch })).unwrap();
        assert_eq!(grader.grade, Some(4));
        let page = super::SessionReadParams {
            grade: None,
            branch,
            after: Some("e9".into()),
            limit: Some(50),
        };
        assert!(round_trip(&page).get("grade").is_none());
        let reply = super::SessionReadReply {
            messages: vec![],
            next: Some("e59".into()),
        };
        round_trip(&reply);
        let old: super::SessionReadReply = serde_json::from_str(r#"{"messages":[]}"#).unwrap();
        assert!(old.next.is_none());
        round_trip(&super::SessionAppendParams::new("noted"));
    }

    /// Decisions 0082 and 0083.
    #[test]
    fn tools_ask_and_ui_shapes_round_trip() {
        round_trip(&super::ToolsParams {
            tools: vec!["mcp.github.*".into()],
        });
        round_trip(&super::ToolsVisibleReply {
            visible: vec!["builtin.read".into()],
        });
        round_trip(&super::ToolsSelectParams {
            name: "lean".into(),
            at: at(),
            visible: vec![],
        });
        round_trip(&super::ToolSelection::new(
            vec!["builtin.read".into()],
            vec!["mcp.github.issue".into()],
        ));

        let ask = super::PersonAskParams {
            question: "Which?".into(),
            choices: vec![],
            kind: Some(super::AskKind::Choose {
                choices: vec!["a".into(), "b".into()],
                many: true,
            }),
        };
        let json = serde_json::to_value(&ask).unwrap();
        assert_eq!(json["kind"]["t"], "choose");
        let back: super::PersonAskParams = serde_json::from_value(json).unwrap();
        assert_eq!(back.kind, ask.kind);
        let old: super::PersonAskParams = serde_json::from_str(r#"{"question":"q"}"#).unwrap();
        assert!(old.kind.is_none());
        for kind in [
            super::AskKind::Confirm { detail: None },
            super::AskKind::Text {
                placeholder: Some("name".into()),
                multiline: true,
            },
            super::AskKind::Form { fields: vec![] },
        ] {
            round_trip(&kind);
        }
        let notify = round_trip(&super::UiNotifyParams {
            level: super::NotifyLevel::Warn,
            text: "slow".into(),
        });
        assert_eq!(notify["level"], "warn");
        round_trip(&super::UiStatusParams {
            key: "git".into(),
            text: None,
        });
        let show = round_trip(&super::UiShowParams {
            id: "todo".into(),
            placement: crate::Placement::PaneRight,
            surface: Some(orrery_proto::Surface::new(
                orrery_proto::SurfaceKind::Markdown {
                    value: "- [ ] ship".into(),
                    complete: true,
                },
            )),
            a2ui: None,
            declared: None,
            data: None,
            fallback: None,
            title: Some("Todo".into()),
        });
        assert_eq!(show["placement"], "pane.right");
        assert!(show.get("fallback").is_none());
        assert!(
            show.get("a2ui").is_none() && show.get("data").is_none(),
            "old shape unchanged: {show}"
        );
        round_trip(&super::UiHideParams { id: "todo".into() });
    }

    /// Decision 0122: a whole A2UI surface or a declared one; `orrery/1` keys refused.
    #[test]
    fn ui_show_a2ui_and_declared_shapes_round_trip() {
        use serde_json::json;
        let old: super::UiShowParams = serde_json::from_value(json!({
            "id": "t", "placement": "band", "surface": {"kind": {"t": "text", "value": "x"}}
        }))
        .unwrap();
        old.check().unwrap();
        let whole: super::UiShowParams = serde_json::from_value(json!({
            "id": "ci", "placement": "pane.right", "a2ui": {
                "surfaceId": "ci", "catalogId": orrery_proto::a2ui::CATALOG_ID,
                "components": [{"id": "root", "component": "Text", "text": "hi"}]
            }
        }))
        .unwrap();
        whole.check().unwrap();
        round_trip(&whole);
        let declared: super::UiShowParams = serde_json::from_value(json!({
            "id": "b", "placement": "band", "declared": "pr-board.board", "data": {"n": 1}
        }))
        .unwrap();
        declared.check().unwrap();
        let none: super::UiShowParams =
            serde_json::from_value(json!({"id": "n", "placement": "band"})).unwrap();
        assert!(none.check().unwrap_err().contains("give one of"));
        let both = super::UiShowParams {
            declared: Some("x.y".into()),
            ..old.clone()
        };
        assert!(both.check().unwrap_err().contains("only one"));
        let data_on_surface = super::UiShowParams {
            data: Some(json!({})),
            ..old
        };
        assert!(
            data_on_surface
                .check()
                .unwrap_err()
                .contains("goes with `declared`")
        );
        for raw in [
            json!({"id": "x", "placement": "band", "component": "runs"}),
            json!({"id": "x", "placement": "band", "structure": {"type": "text"}}),
        ] {
            let why = super::UiShowParams::removed_key(&raw).expect("refused");
            assert!(
                why.contains("orrery/1") && why.contains("getorrery.dev"),
                "{why}"
            );
        }
        let msg: super::UiA2uiParams = serde_json::from_value(json!({
            "version": "1.0", "updateDataModel": {"surfaceId": "ci", "path": "/failed", "value": 2}
        }))
        .unwrap();
        msg.check().unwrap();
        assert_eq!(round_trip(&msg)["updateDataModel"]["path"], "/failed");
    }

    /// Decisions 0080 and 0081: the host's hooks.
    #[test]
    fn interceptor_context_memory_and_compactor_shapes_round_trip() {
        use super::VerdictWire;
        round_trip(&super::InterceptorRunParams {
            name: "guard".into(),
            phase: "tool.before".into(),
            at: at(),
            payload: serde_json::json!({ "tool": "builtin.bash", "input": {} }),
        });
        for verdict in [
            VerdictWire::Continue,
            VerdictWire::Rewrite {
                payload: serde_json::json!({ "x": 1 }),
            },
            VerdictWire::Deny {
                reason: "no".into(),
            },
            VerdictWire::Handled {
                result: Outcome::Failed {
                    code: "c".into(),
                    message: "m".into(),
                },
            },
        ] {
            round_trip(&super::InterceptorRunReply { verdict });
        }
        let continue_json = serde_json::to_value(VerdictWire::Continue).unwrap();
        assert_eq!(continue_json, serde_json::json!({ "t": "continue" }));

        let view = crate::context::ContextView::new(
            vec![],
            orrery_proto::TokenBudget {
                max: 1000,
                reserve: 0,
            },
        );
        round_trip(&super::ContextTopParams {
            name: "n".into(),
            at: at(),
            reason: "checkpoint".into(),
            agent: "main".into(),
            sections: vec![super::TopSection {
                name: "base".into(),
                text: "b".into(),
            }],
            focus: Some("f".into()),
            summary: None,
        });
        round_trip(&super::ContextTopReply {
            sections: Some(Vec::new()),
        });
        round_trip(&super::ContextBuildParams {
            name: "lean".into(),
            at: at(),
            view,
        });
        round_trip(&super::ContextBuildReply {
            edits: vec![crate::context::ContextEdit::Omit {
                entries: vec!["e1".into()],
            }],
        });
        round_trip(&super::ContextSectionParams {
            name: "todo".into(),
            at: at(),
        });
        round_trip(&super::ContextSectionReply {
            text: Some("- one".into()),
        });
        round_trip(&super::MemorySaveParams {
            name: "m".into(),
            at: at(),
            text: "t".into(),
            scope: "project".into(),
        });
        round_trip(&super::MemorySaveReply { id: "m1".into() });
        round_trip(&super::MemorySearchParams {
            name: "m".into(),
            at: at(),
            query: "q".into(),
            scope: None,
        });
        round_trip(&super::MemoryEntriesReply {
            entries: vec![serde_json::json!({ "id": "m1" })],
        });
        round_trip(&super::MemoryForgetParams {
            name: "m".into(),
            at: at(),
            id: "m1".into(),
        });
        round_trip(&super::CompactorCompactParams {
            name: "c".into(),
            at: at(),
            plan: serde_json::json!({}),
            upto: Some("e5".into()),
            focus: Some("decisions".into()),
            instructions: None,
        });
        round_trip(&super::CompactorCompactReply {
            compacted: serde_json::json!({ "summary": "s" }),
        });
    }

    /// Decision 0084: the connector's hooks.
    #[test]
    fn mcp_connector_shapes_round_trip() {
        round_trip(&super::McpConnectParams {
            name: "c".into(),
            server: serde_json::json!({ "url": "http://x" }),
        });
        round_trip(&super::McpLinkReply { link: "l1".into() });
        round_trip(&super::McpLinkParams {
            name: "c".into(),
            link: "l1".into(),
        });
        round_trip(&super::McpToolsReply::default());
        round_trip(&super::McpCallParams {
            name: "c".into(),
            link: "l1".into(),
            tool: "search".into(),
            input: serde_json::json!({}),
            at: at(),
        });
        round_trip(&super::McpPromptsReply::default());
        round_trip(&super::McpResourcesReply::default());
    }
}
