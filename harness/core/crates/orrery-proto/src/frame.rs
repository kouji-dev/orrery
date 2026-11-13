//! The wire frames: what a client sends, what the kernel sends back, and the
//! one type that says how anything turned out.

use serde::{Deserialize, Serialize};

use crate::budget::Usage;
use crate::grant::Capability;
use crate::ids::{
    BranchId, CallId, ExtId, PromptId, ReqId, RuleId, Seq, SessionId, SurfaceId, TurnId,
};
use crate::message::ContentBlock;
use crate::scope::Subject;
use crate::surface::{Surface, SurfacePatch};
use crate::ui::{UiDoc, UiOp};

/// Why something stopped early.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CancelReason {
    /// Somebody asked.
    User,
    /// A budget ran out.
    Budget,
    /// A deadline passed.
    Timeout,
    /// The harness is going away.
    Shutdown,
    /// A parent was cancelled, so this was too.
    Parent,
}

/// How something turned out.
///
/// The type that makes "a denial is a value" real at every layer: the tool
/// registry returns it, the transcript stores it, the wire carries it, the
/// renderer draws it. Nothing anywhere raises a denial as an error, because an
/// error would have to be rendered by whoever caught it, and then two layers
/// would be describing the same refusal in two different ways.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum Outcome {
    /// It worked.
    Ok {
        /// What to show, when there is something to show.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        surface: Option<Surface>,
        /// What to feed back to the model, when that differs from what is
        /// shown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<serde_json::Value>,
    },
    /// Policy said no. The rule is named so the refusal can be explained and
    /// argued with, rather than being an opaque "not allowed".
    Denied {
        /// Which rule.
        rule: RuleId,
        /// Why, in words a person can act on.
        reason: String,
    },
    /// It worked, but produced more than it was allowed to emit.
    Truncated {
        /// What there is of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        surface: Option<Surface>,
        /// How much was produced.
        bytes_emitted: u64,
        /// How much was allowed.
        limit: u64,
    },
    /// It was stopped.
    Cancelled {
        /// Why.
        reason: CancelReason,
    },
    /// The extension that owns it is no longer loaded.
    Unloaded {
        /// Which extension.
        ext: ExtId,
    },
    /// It ran and went wrong.
    Failed {
        /// A stable, machine-readable code.
        code: String,
        /// What went wrong, in words.
        message: String,
    },
}

impl Outcome {
    /// A bare success with nothing to show.
    #[must_use]
    pub fn ok() -> Self {
        Outcome::Ok {
            surface: None,
            value: None,
        }
    }

    /// A success that shows a surface.
    #[must_use]
    pub fn surface(surface: Surface) -> Self {
        Outcome::Ok {
            surface: Some(surface),
            value: None,
        }
    }

    /// Whether this outcome is a success, truncated or not.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        matches!(self, Outcome::Ok { .. } | Outcome::Truncated { .. })
    }

    /// How long this outcome is as the model is sent it, in bytes of JSON.
    ///
    /// A success carries a `surface` for the screen and a `value` for the model,
    /// and every provider sends one of them: the `value` when there is one.
    /// Counting the whole outcome counted a file twice, which made a 30 KB read
    /// look like 60 KB and stopped a turn at half of a 20k window.
    #[must_use]
    pub fn model_len(&self) -> u64 {
        // Counts the bytes `to_string` would produce without allocating them.
        struct Count(u64);
        impl std::io::Write for Count {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0 += buf.len() as u64;
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        fn json<T: Serialize>(v: &T) -> u64 {
            let mut n = Count(0);
            serde_json::to_writer(&mut n, v).map_or(0, |()| n.0)
        }
        match self {
            Outcome::Ok {
                value: Some(value), ..
            } => json(value),
            Outcome::Ok {
                value: None,
                surface: Some(surface),
            } => json(surface),
            other => json(other),
        }
    }
}

/// A tool's fully-qualified name: the extension that owns it, and the name
/// inside that extension.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ToolRef {
    /// The owning extension.
    pub ext: ExtId,
    /// The name inside it.
    pub name: String,
}

/// A string that is not a [`ToolRef`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{value}` is not a tool reference: expected `<ext>.<name>`")]
pub struct ToolRefError {
    /// The offending string.
    pub value: String,
}

impl std::fmt::Display for ToolRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.ext, self.name)
    }
}

impl std::str::FromStr for ToolRef {
    type Err = ToolRefError;

    /// Splits on the **last** dot, not the first.
    ///
    /// That is what makes `mcp.jira.create_issue` parse as the extension
    /// `mcp.jira` and the tool `create_issue`: an MCP server's namespace
    /// already contains a dot, so a first-dot split would put every MCP tool
    /// under an extension called `mcp`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || ToolRefError {
            value: s.to_owned(),
        };
        let (ext, name) = s.rsplit_once('.').ok_or_else(bad)?;
        if name.is_empty() {
            return Err(bad());
        }
        Ok(ToolRef {
            ext: ExtId::new(ext).map_err(|_| bad())?,
            name: name.to_owned(),
        })
    }
}

impl Serialize for ToolRef {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ToolRef {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        let raw = String::deserialize(d)?;
        raw.parse().map_err(D::Error::custom)
    }
}

impl schemars::JsonSchema for ToolRef {
    fn schema_name() -> String {
        "ToolRef".to_owned()
    }

    fn json_schema(_: &mut schemars::r#gen::SchemaGenerator) -> schemars::schema::Schema {
        schemars::schema::SchemaObject {
            instance_type: Some(schemars::schema::InstanceType::String.into()),
            string: Some(Box::new(schemars::schema::StringValidation {
                pattern: Some("^(mcp\\.)?[a-z0-9-]+\\.[A-Za-z0-9_-]+$".to_owned()),
                ..Default::default()
            })),
            ..Default::default()
        }
        .into()
    }
}

/// What a person submitted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UserInput {
    /// What they typed.
    pub text: String,
    /// Anything else they attached, resolved: what the model is shown (text
    /// inline, image blocks). Filled by the kernel from [`Self::parts`];
    /// what a stored turn records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<ContentBlock>,
    /// Files as a client sends them: AG-UI 1.0 content parts (decision
    /// 0050). The kernel resolves them into [`Self::attachments`] before the
    /// turn runs, refusing what it cannot show the model.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<crate::message::ContentPart>,
    /// Which branch of the turn tree to submit on. Absent means the current
    /// one; present means "re-run from here", which is how an edited turn forks
    /// rather than overwrites.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<BranchId>,
}

impl UserInput {
    /// Plain text on the current branch.
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

/// What is being asked for, and why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ConsentPrompt {
    /// The handle an answer is matched to.
    pub id: PromptId,
    /// Who is asking.
    pub subject: Subject,
    /// What they want.
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// Why, in words a person can act on.
    pub reason: String,
    /// The rule that requires the ask, when one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<RuleId>,
    /// Something to show alongside the question — the diff that is about to be
    /// written, the command that is about to run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<Surface>,
}

/// The answer to a [`ConsentPrompt`].
///
/// Four answers, not two: "yes" and "yes, and stop asking" are different
/// decisions, and so are "no" and "no, ever".
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ConsentAnswerKind {
    /// Allowed, this once.
    AllowOnce,
    /// Allowed, and remembered.
    AllowAlways,
    /// Refused, this once.
    Deny,
    /// Refused, and remembered.
    DenyAlways,
}

/// What a [`Request::Query`] is asking about.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum QueryOf {
    /// Every session.
    Sessions {},
    /// One session's state.
    Session {
        /// Which one.
        session: SessionId,
    },
    /// The tools visible in a session.
    Tools {
        /// Which session.
        session: SessionId,
    },
    /// What is loaded, and how it went — see [`crate::load::LoadOutcome`].
    Extensions {},
    /// The profiles a session can be created from.
    Profiles {},
}

/// How far an error reaches.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorScope {
    /// The connection. Nothing else will arrive.
    Transport,
    /// The session. Other sessions are fine.
    Session,
    /// This turn. The session survives.
    Turn,
    /// This call. The turn survives.
    Tool,
    /// One extension. Everything else survives.
    Ext,
}

/// What went wrong.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ErrorDetail {
    /// A stable, machine-readable code: `provider.unavailable`, `ext.crashed`.
    pub code: String,
    /// What went wrong, in words.
    pub message: String,
    /// Whether the same thing, tried again, might work.
    pub retryable: bool,
    /// Anything structured a client could use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

/// Client to kernel.
///
/// Every variant carries an `id`, because every response has to name what it is
/// answering. It is repeated per variant rather than lifted to a struct field
/// because serde cannot express a struct-level field alongside an internally
/// tagged enum — a test asserts that no variant lost it.
///
/// The tags are **dotted** and spelled out one by one. No `rename_all` rule
/// produces a dot, so an added variant without an explicit `rename` would show
/// up as `turn-submit` instead of `turn.submit`; the tag test catches exactly
/// that.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "t")]
pub enum Request {
    /// Start a session.
    #[serde(rename = "session.create")]
    SessionCreate {
        /// The request id.
        id: ReqId,
        /// Which profile to build it from.
        profile: String,
        /// The workspace root.
        workspace: String,
    },
    /// Attach to an existing session, optionally replaying from a sequence
    /// number the client already has.
    #[serde(rename = "session.attach")]
    SessionAttach {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// Replay from just after this. Absent means from the start.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<Seq>,
    },
    /// Submit a turn.
    #[serde(rename = "turn.submit")]
    TurnSubmit {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// What was submitted.
        input: UserInput,
    },
    /// Send input to the session's run (decision 0008): it joins a busy run
    /// at `target`, or starts a run when none is going. `turn.submit` is the
    /// same request with the default target.
    #[serde(rename = "run.send")]
    RunSend {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// What was sent.
        input: UserInput,
        /// Where it lands in a busy run. Absent means `steer`.
        #[serde(default)]
        target: crate::run::SendTarget,
    },
    /// Watch one state key of one extension (decision 0016): the answer is
    /// `{ "watch": <id>, "value": <now> }`, then every later value arrives as
    /// a `state.changed` event carrying that id. Refused, naming the key, when
    /// it does not exist or is private.
    #[serde(rename = "state.watch")]
    StateWatch {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// The extension.
        ext: String,
        /// The key.
        key: String,
    },
    /// Stop a watch `state.watch` answered with.
    #[serde(rename = "state.unwatch")]
    StateUnwatch {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// The watch.
        watch: u64,
    },
    /// Cancel a turn in flight.
    #[serde(rename = "turn.cancel")]
    TurnCancel {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// Which turn.
        turn: TurnId,
    },
    /// Answer a surface: a form submitted, a choice picked.
    #[serde(rename = "intent")]
    Intent {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// Which surface.
        surface: SurfaceId,
        /// What the surface produced.
        value: serde_json::Value,
    },
    /// Act on a node of the UI document (decision 0002): a list item chosen,
    /// a button pressed. Addressed to the node and the action it declared.
    #[serde(rename = "ui.intent")]
    UiIntent {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// Which node.
        node: crate::ui::NodeId,
        /// Which of its actions.
        action: crate::ui::ActionId,
        /// What it carries: the chosen item's value, or null.
        #[serde(default)]
        value: serde_json::Value,
    },
    /// Answer a consent prompt.
    #[serde(rename = "consent.answer")]
    ConsentAnswer {
        /// The request id.
        id: ReqId,
        /// Which prompt.
        prompt: PromptId,
        /// The answer.
        answer: ConsentAnswerKind,
    },
    /// Run a command.
    #[serde(rename = "command")]
    Command {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// The command's name.
        name: String,
        /// Its arguments.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        args: Option<serde_json::Value>,
    },
    /// Move the session to another machine of the account (platform
    /// decision 0014 §8). Needs the `handoff` client grant. The move runs as
    /// the session's `/handoff` flow, so every client sees its progress; the
    /// old node then closes its clients with an `orrery.moved` event
    /// (`{ machine, epoch, by, at }`) and they re-attach to the session id.
    #[serde(rename = "session.handoff")]
    SessionHandoff {
        /// The request id.
        id: ReqId,
        /// Which session.
        session: SessionId,
        /// The machine to move to: its id or its name on the account.
        to: String,
        /// The untracked files: `include` or `skip`. Absent: `[handoff]
        /// untracked` decides (`ask` asks the requester).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        untracked: Option<String>,
        /// A turn is running: `wait` for it, or `cancel` it. Absent: refused
        /// with `turn_running`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn: Option<String>,
    },
    /// Ask about state.
    #[serde(rename = "query")]
    Query {
        /// The request id.
        id: ReqId,
        /// What is being asked about.
        of: QueryOf,
    },
}

impl Request {
    /// The id this request must be answered under.
    #[must_use]
    pub fn id(&self) -> ReqId {
        match self {
            Request::SessionCreate { id, .. }
            | Request::SessionAttach { id, .. }
            | Request::TurnSubmit { id, .. }
            | Request::RunSend { id, .. }
            | Request::StateWatch { id, .. }
            | Request::StateUnwatch { id, .. }
            | Request::TurnCancel { id, .. }
            | Request::Intent { id, .. }
            | Request::UiIntent { id, .. }
            | Request::ConsentAnswer { id, .. }
            | Request::Command { id, .. }
            | Request::SessionHandoff { id, .. }
            | Request::Query { id, .. } => *id,
        }
    }
}

/// Kernel to client.
///
/// Every variant carries a `seq`: a client detects a gap by arithmetic and
/// re-attaches with `since`, which is only possible if the ordering is on the
/// frame rather than implied by the transport.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "t")]
pub enum Event {
    /// A turn began.
    #[serde(rename = "turn.started")]
    TurnStarted {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Which turn.
        turn: TurnId,
    },
    /// A surface changed.
    #[serde(rename = "delta")]
    Delta {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Which surface.
        surface: SurfaceId,
        /// How it changed.
        patch: SurfacePatch,
    },
    /// A tool call began.
    #[serde(rename = "tool.started")]
    ToolStarted {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Which call.
        call: CallId,
        /// Which tool.
        r#ref: ToolRef,
    },
    /// A tool call ended, one way or another.
    #[serde(rename = "tool.settled")]
    ToolSettled {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Which call.
        call: CallId,
        /// How it went.
        outcome: Outcome,
    },
    /// Something needs permission.
    #[serde(rename = "consent.request")]
    ConsentRequest {
        /// Where this sits in the session's order.
        seq: Seq,
        /// The question.
        prompt: ConsentPrompt,
        /// How long there is to answer before the default applies.
        deadline_ms: u64,
    },
    /// A turn ended.
    #[serde(rename = "turn.settled")]
    TurnSettled {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Which turn.
        turn: TurnId,
        /// What it cost.
        usage: Usage,
    },
    /// Something went wrong.
    #[serde(rename = "error")]
    Error {
        /// Where this sits in the session's order.
        seq: Seq,
        /// How far it reaches.
        scope: ErrorScope,
        /// What went wrong.
        detail: ErrorDetail,
    },
    /// A run of the model's reasoning (decision 0005). Every client folds it
    /// under one line until a person opens it.
    #[serde(rename = "reasoning")]
    Reasoning {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Which turn is thinking.
        turn: TurnId,
        /// The text.
        text: String,
        /// When it was produced, on the host's clock.
        at_ms: u64,
    },
    /// The reasoning in progress is complete: the answer, a tool call or the
    /// end of the turn came next.
    #[serde(rename = "reasoning.end")]
    ReasoningEnd {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Which turn.
        turn: TurnId,
        /// When it ended, on the host's clock.
        at_ms: u64,
    },
    /// A turn was stopped rather than finished (decision 0005). The partial
    /// answer stays; a client marks it interrupted.
    #[serde(rename = "turn.cancelled")]
    TurnCancelled {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Which turn.
        turn: TurnId,
        /// Why.
        reason: CancelReason,
    },
    /// The whole UI document (decision 0002). Sent when a client attaches,
    /// and whenever a patch could not be trusted to land on what it has.
    #[serde(rename = "ui.snapshot")]
    UiSnapshot {
        /// Where this sits in the session's order.
        seq: Seq,
        /// The document.
        doc: UiDoc,
        /// Each component instance's data (decision 0092 §4), by owner then
        /// id: AG-UI's `/data`, a sibling of `/ui`. Absent when empty, so a
        /// stream from before components parses.
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        data: std::collections::BTreeMap<String, serde_json::Value>,
    },
    /// A change to the UI document, as ops under `/ui`, applied in order.
    #[serde(rename = "ui")]
    Ui {
        /// Where this sits in the session's order.
        seq: Seq,
        /// The ops.
        ops: Vec<UiOp>,
    },
    /// Components' data changed (decision 0092 §4): RFC 6902 ops whose paths
    /// start at the state root and stay under `/data` (`/data/<owner>/<id>`),
    /// applied in order. Unlike [`Event::Ui`] they are not relative to `/ui`.
    /// Sent with or without a declared screen, so `--json` reads it too.
    #[serde(rename = "data")]
    Data {
        /// Where this sits in the session's order.
        seq: Seq,
        /// The ops.
        ops: Vec<UiOp>,
    },
    /// A key a client watches changed (decision 0016). The client that made
    /// the watch recognises its id; any other ignores it.
    #[serde(rename = "state.changed")]
    StateChanged {
        /// Where this sits in the session's order.
        seq: Seq,
        /// The watch, as `state.watch` answered.
        watch: u64,
        /// The extension.
        ext: String,
        /// The key.
        key: String,
        /// Its new value.
        value: serde_json::Value,
    },
    /// An extension's `ui.notify` with no screen to draw it on (decision 0083
    /// §2): `orrery run`, `--json`, a headless `serve`. A client that draws
    /// the host's toast gets it as the `notices` node instead.
    #[serde(rename = "notice")]
    Notice {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Who asked: the extension's id (`[extension] id` in its `orrery.toml`).
        ext: String,
        /// How loud.
        level: crate::ui::NoticeLevel,
        /// What it says.
        text: String,
    },
    /// A surface placed outside the thread, or placed again (decisions 0087,
    /// 0088): in a pane, the band, the footer or hidden. Session content: it
    /// is in the session's log, so a resume shows it again. A `stopped`
    /// state is the same event with `placed.state` set.
    #[serde(rename = "ui.placed")]
    Placed {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Where it is, who placed it, its fallback.
        placed: crate::placement::Placed,
        /// What it shows.
        surface: crate::surface::Surface,
    },
    /// A placed surface removed: its owner hid it, the person closed it, or
    /// its extension was unloaded.
    #[serde(rename = "ui.unplaced")]
    Unplaced {
        /// Where this sits in the session's order.
        seq: Seq,
        /// The id its owner gave it.
        id: String,
        /// Who placed it: `ext:<id>`, `agent` or `config`.
        owner: String,
    },
    /// A task started or changed (decision 0027): the whole row, every time.
    #[serde(rename = "task.changed")]
    TaskChanged {
        /// Where this sits in the session's order.
        seq: Seq,
        /// The task, now.
        task: crate::task::TaskInfo,
    },
    /// An extension called a model or ran an agent (decision 0076): its own
    /// segment, parented to the call or turn that caused it. What it streams
    /// arrives between this and [`Event::ExtSegmentSettled`] with the same `id`.
    #[serde(rename = "ext.segment.started")]
    ExtSegmentStarted {
        /// Where this sits in the session's order.
        seq: Seq,
        /// The segment's handle: AG-UI's `subagentRunId`.
        id: String,
        /// Which extension (`[extension] id` in its `orrery.toml`).
        ext: ExtId,
        /// A model it called or an agent it ran.
        via: crate::run::Via,
        /// The tool call that caused it, when one did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_call: Option<CallId>,
        /// The turn that caused it, when no call did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_turn: Option<TurnId>,
        /// What it was asked, shortened for display.
        #[serde(default)]
        prompt: String,
    },
    /// An extension's segment ended, one way or another.
    #[serde(rename = "ext.segment.settled")]
    ExtSegmentSettled {
        /// Where this sits in the session's order.
        seq: Seq,
        /// Which segment.
        id: String,
        /// How it went.
        outcome: Outcome,
        /// What it cost.
        #[serde(default)]
        usage: Usage,
    },
}

impl Event {
    /// Where this event sits in the session's order.
    #[must_use]
    pub fn seq(&self) -> Seq {
        match self {
            Event::TurnStarted { seq, .. }
            | Event::Delta { seq, .. }
            | Event::ToolStarted { seq, .. }
            | Event::ToolSettled { seq, .. }
            | Event::ConsentRequest { seq, .. }
            | Event::TurnSettled { seq, .. }
            | Event::Error { seq, .. }
            | Event::Reasoning { seq, .. }
            | Event::ReasoningEnd { seq, .. }
            | Event::TurnCancelled { seq, .. }
            | Event::UiSnapshot { seq, .. }
            | Event::Ui { seq, .. }
            | Event::Data { seq, .. }
            | Event::StateChanged { seq, .. }
            | Event::Notice { seq, .. }
            | Event::Placed { seq, .. }
            | Event::Unplaced { seq, .. }
            | Event::TaskChanged { seq, .. }
            | Event::ExtSegmentStarted { seq, .. }
            | Event::ExtSegmentSettled { seq, .. } => *seq,
        }
    }
}
