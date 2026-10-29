//! The vendored AG-UI event enum, and the frame that carries our `seq`.
//!
//! Vendored rather than depended on: there is no first-party Rust SDK (the
//! community `ag-ui-core` predates AG-UI 1.0), and we
//! only ever *produce* AG-UI, so a client crate would be dead weight. The
//! variant names are pinned in [`crate::drift`] and diffed against upstream's
//! published schema by `cargo xtask agui-drift`.

use serde::{Deserialize, Serialize};

/// One RFC 6902 operation. Nothing else: a stock AG-UI client applies a
/// `STATE_DELTA` with a strict JSON Patch implementation and drops the whole
/// delta on an op it does not know (decision 0072). Streamed text is an `add`
/// onto a `chunks` array; see [`crate::Encoder`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum PatchOp {
    /// Stock RFC 6902 `replace`.
    Replace {
        /// A JSON Pointer.
        path: String,
        /// What it becomes.
        value: serde_json::Value,
    },
    /// Stock RFC 6902 `add`.
    Add {
        /// A JSON Pointer.
        path: String,
        /// What to add.
        value: serde_json::Value,
    },
    /// Stock RFC 6902 `remove`.
    Remove {
        /// A JSON Pointer.
        path: String,
    },
}

impl PatchOp {
    /// The pointer this op addresses.
    #[must_use]
    pub fn path(&self) -> &str {
        match self {
            PatchOp::Replace { path, .. }
            | PatchOp::Add { path, .. }
            | PatchOp::Remove { path } => path,
        }
    }
}

/// An AG-UI event.
///
/// Internally tagged on `type` with `SCREAMING_SNAKE_CASE` names and camelCase
/// fields, which is what upstream puts on the wire.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AguiEvent {
    /// A run began. Ours: one turn.
    #[serde(rename = "RUN_STARTED", rename_all = "camelCase")]
    RunStarted {
        /// The session.
        thread_id: String,
        /// The turn.
        run_id: String,
    },
    /// A run ended well.
    #[serde(rename = "RUN_FINISHED", rename_all = "camelCase")]
    RunFinished {
        /// The session.
        thread_id: String,
        /// The turn.
        run_id: String,
        /// Ours: the turn's [`Usage`](orrery_proto::Usage).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<serde_json::Value>,
        /// Why it ended, when not plainly: `{ "type": "cancelled" }`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<serde_json::Value>,
        /// AG-UI's own token counts (`TokenUsage[]`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage: Option<Vec<serde_json::Value>>,
    },
    /// A run ended badly.
    #[serde(rename = "RUN_ERROR", rename_all = "camelCase")]
    RunError {
        /// What went wrong, in words.
        message: String,
        /// A stable, machine-readable code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        /// Ours: the turn's [`Usage`](orrery_proto::Usage), when a turn
        /// failed. On the wire it rides in `metadata.orrery`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<serde_json::Value>,
        /// AG-UI's own token counts (`TokenUsage[]`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage: Option<Vec<serde_json::Value>>,
    },
    /// A step began (§4.6's mode changes).
    #[serde(rename = "STEP_STARTED", rename_all = "camelCase")]
    StepStarted {
        /// Which step.
        step_name: String,
    },
    /// A step ended.
    #[serde(rename = "STEP_FINISHED", rename_all = "camelCase")]
    StepFinished {
        /// Which step.
        step_name: String,
    },
    /// An assistant message opened.
    #[serde(rename = "TEXT_MESSAGE_START", rename_all = "camelCase")]
    TextMessageStart {
        /// The message's id. Ours: the markdown surface's id.
        message_id: String,
        /// Always `assistant` for us.
        role: String,
        /// The extension segment it belongs to (decision 0076), when it is
        /// one: AG-UI's attribution. Later events of the message or call go
        /// with it by id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subagent_run_id: Option<String>,
    },
    /// A chunk of that message.
    #[serde(rename = "TEXT_MESSAGE_CONTENT", rename_all = "camelCase")]
    TextMessageContent {
        /// Which message.
        message_id: String,
        /// The chunk.
        delta: String,
    },
    /// That message is complete.
    #[serde(rename = "TEXT_MESSAGE_END", rename_all = "camelCase")]
    TextMessageEnd {
        /// Which message.
        message_id: String,
    },
    /// A tool call opened.
    #[serde(rename = "TOOL_CALL_START", rename_all = "camelCase")]
    ToolCallStart {
        /// Which call.
        tool_call_id: String,
        /// The fully-qualified tool name.
        tool_call_name: String,
        /// The message the call hangs off, when there is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_message_id: Option<String>,
        /// The extension segment it belongs to (decision 0076), when it is
        /// one: AG-UI's attribution. Later events of the message or call go
        /// with it by id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subagent_run_id: Option<String>,
    },
    /// A fragment of that call's arguments.
    #[serde(rename = "TOOL_CALL_ARGS", rename_all = "camelCase")]
    ToolCallArgs {
        /// Which call.
        tool_call_id: String,
        /// The fragment, as it came off the model.
        delta: String,
    },
    /// The arguments are complete.
    #[serde(rename = "TOOL_CALL_END", rename_all = "camelCase")]
    ToolCallEnd {
        /// Which call.
        tool_call_id: String,
    },
    /// How the call turned out.
    #[serde(rename = "TOOL_CALL_RESULT", rename_all = "camelCase")]
    ToolCallResult {
        /// The result message's id.
        message_id: String,
        /// Which call.
        tool_call_id: String,
        /// The result, as text. Ours also carries `surface`.
        content: String,
        /// Ours: the [`Outcome`](orrery_proto::Outcome), verbatim. On the wire
        /// it rides in `metadata.orrery`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<serde_json::Value>,
    },
    /// The model began reasoning (decision 0005).
    #[serde(rename = "REASONING_START", rename_all = "camelCase")]
    ReasoningStart {
        /// The reasoning's id.
        message_id: String,
        /// When, in ms on the host's clock: what "Thought for Ns" counts from.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timestamp: Option<u64>,
    },
    /// A reasoning message opened.
    #[serde(rename = "REASONING_MESSAGE_START", rename_all = "camelCase")]
    ReasoningMessageStart {
        /// Which message.
        message_id: String,
        /// Always `assistant` for us.
        role: String,
    },
    /// A chunk of that reasoning.
    #[serde(rename = "REASONING_MESSAGE_CONTENT", rename_all = "camelCase")]
    ReasoningMessageContent {
        /// Which message.
        message_id: String,
        /// The chunk.
        delta: String,
    },
    /// That reasoning message is complete.
    #[serde(rename = "REASONING_MESSAGE_END", rename_all = "camelCase")]
    ReasoningMessageEnd {
        /// Which message.
        message_id: String,
    },
    /// The model stopped reasoning.
    #[serde(rename = "REASONING_END", rename_all = "camelCase")]
    ReasoningEnd {
        /// The reasoning's id.
        message_id: String,
        /// When, in ms on the host's clock.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timestamp: Option<u64>,
    },
    /// The whole shared state.
    #[serde(rename = "STATE_SNAPSHOT", rename_all = "camelCase")]
    StateSnapshot {
        /// The state.
        snapshot: serde_json::Value,
    },
    /// A change to the shared state, as JSON Patch.
    #[serde(rename = "STATE_DELTA", rename_all = "camelCase")]
    StateDelta {
        /// The ops, in order.
        delta: Vec<PatchOp>,
    },
    /// An extension's segment began (decision 0076): a model it called or an
    /// agent it ran.
    #[serde(rename = "SUBAGENT_STARTED", rename_all = "camelCase")]
    SubagentStarted {
        /// The segment's handle.
        subagent_run_id: String,
        /// `<ext>.model` or `<ext>.agent`.
        name: String,
        /// What it was asked, shortened.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        /// The tool call that caused it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_tool_call_id: Option<String>,
        /// The message that caused it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_message_id: Option<String>,
    },
    /// The segment ended well.
    #[serde(rename = "SUBAGENT_FINISHED", rename_all = "camelCase")]
    SubagentFinished {
        /// Which segment.
        subagent_run_id: String,
        /// Ours: the segment's [`Usage`](orrery_proto::Usage).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<serde_json::Value>,
        /// `{ "type": "success" }`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<serde_json::Value>,
    },
    /// The segment failed; the run goes on.
    #[serde(rename = "SUBAGENT_ERROR", rename_all = "camelCase")]
    SubagentError {
        /// Which segment.
        subagent_run_id: String,
        /// What went wrong, in words.
        message: String,
        /// A stable, machine-readable code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        /// Ours: the segment's [`Usage`](orrery_proto::Usage). On the wire it
        /// rides in `metadata.orrery`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<serde_json::Value>,
    },
    /// Anything AG-UI has no vocabulary for: consent, above all.
    #[serde(rename = "CUSTOM", rename_all = "camelCase")]
    Custom {
        /// A namespaced name: `orrery.consent.request`.
        name: String,
        /// Whatever that name means.
        value: serde_json::Value,
    },
}

impl AguiEvent {
    /// The `type` tag this event serialises under.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            AguiEvent::RunStarted { .. } => "RUN_STARTED",
            AguiEvent::RunFinished { .. } => "RUN_FINISHED",
            AguiEvent::RunError { .. } => "RUN_ERROR",
            AguiEvent::StepStarted { .. } => "STEP_STARTED",
            AguiEvent::StepFinished { .. } => "STEP_FINISHED",
            AguiEvent::TextMessageStart { .. } => "TEXT_MESSAGE_START",
            AguiEvent::TextMessageContent { .. } => "TEXT_MESSAGE_CONTENT",
            AguiEvent::TextMessageEnd { .. } => "TEXT_MESSAGE_END",
            AguiEvent::ToolCallStart { .. } => "TOOL_CALL_START",
            AguiEvent::ToolCallArgs { .. } => "TOOL_CALL_ARGS",
            AguiEvent::ToolCallEnd { .. } => "TOOL_CALL_END",
            AguiEvent::ToolCallResult { .. } => "TOOL_CALL_RESULT",
            AguiEvent::ReasoningStart { .. } => "REASONING_START",
            AguiEvent::ReasoningMessageStart { .. } => "REASONING_MESSAGE_START",
            AguiEvent::ReasoningMessageContent { .. } => "REASONING_MESSAGE_CONTENT",
            AguiEvent::ReasoningMessageEnd { .. } => "REASONING_MESSAGE_END",
            AguiEvent::ReasoningEnd { .. } => "REASONING_END",
            AguiEvent::StateSnapshot { .. } => "STATE_SNAPSHOT",
            AguiEvent::StateDelta { .. } => "STATE_DELTA",
            AguiEvent::SubagentStarted { .. } => "SUBAGENT_STARTED",
            AguiEvent::SubagentFinished { .. } => "SUBAGENT_FINISHED",
            AguiEvent::SubagentError { .. } => "SUBAGENT_ERROR",
            AguiEvent::Custom { .. } => "CUSTOM",
        }
    }
}

/// An AG-UI event with our `seq` on it.
///
/// `seq` is assigned once, per session, at the differ's output — never per
/// connection — so it belongs on the frame rather than being implied by the
/// order a particular socket happened to deliver things in. On the wire it
/// rides in AG-UI 1.0's open `metadata` field, under `orrery` (decision 0072):
/// `{ "type": …, …, "metadata": { "orrery": { "seq": 7 } } }`. A stock client
/// keeps it without a warning; ours uses it to detect a gap by arithmetic.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Where this sits in the session's order.
    pub seq: u64,
    /// The **first** `seq` this frame stands for, when a coalescer merged
    /// several into it.
    ///
    /// Without it a coalesced client could not tell a merge from a dropped
    /// frame: both look like a jump in `seq`. Absent means this frame is
    /// exactly one event.
    pub merged_from: Option<u64>,
    /// The event.
    pub event: AguiEvent,
}

/// The event fields that are ours, not AG-UI's: they move into
/// `metadata.orrery` on the wire and back out on the way in.
fn extras(kind: &str) -> &'static [&'static str] {
    match kind {
        "TOOL_CALL_RESULT" => &["outcome"],
        "RUN_ERROR" | "SUBAGENT_ERROR" => &["result"],
        _ => &[],
    }
}

impl Serialize for Frame {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        let mut value = serde_json::to_value(&self.event).map_err(S::Error::custom)?;
        let object = value
            .as_object_mut()
            .ok_or_else(|| S::Error::custom("an event is an object"))?;
        let mut orrery = serde_json::Map::new();
        orrery.insert("seq".into(), self.seq.into());
        if let Some(first) = self.merged_from {
            orrery.insert("merged_from".into(), first.into());
        }
        for key in extras(self.event.type_name()) {
            if let Some(v) = object.remove(*key) {
                orrery.insert((*key).to_owned(), v);
            }
        }
        object.insert("metadata".into(), serde_json::json!({ "orrery": orrery }));
        value.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Frame {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut value = serde_json::Value::deserialize(d)?;
        let object = value
            .as_object_mut()
            .ok_or_else(|| D::Error::custom("a frame is an object"))?;
        let mut orrery = match object.remove("metadata") {
            Some(serde_json::Value::Object(mut m)) => match m.remove("orrery") {
                Some(serde_json::Value::Object(o)) => o,
                _ => serde_json::Map::new(),
            },
            _ => serde_json::Map::new(),
        };
        // A stream recorded before decision 0072 has them beside the event.
        for key in ["seq", "merged_from"] {
            if let Some(v) = object.remove(key) {
                orrery.entry(key).or_insert(v);
            }
        }
        let seq = orrery
            .remove("seq")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| D::Error::missing_field("seq"))?;
        let merged_from = orrery.remove("merged_from").and_then(|v| v.as_u64());
        let kind = object
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        for key in extras(&kind) {
            if let Some(v) = orrery.remove(*key) {
                object.insert((*key).to_owned(), v);
            }
        }
        let event = AguiEvent::deserialize(value).map_err(D::Error::custom)?;
        Ok(Self {
            seq,
            merged_from,
            event,
        })
    }
}

impl Frame {
    /// Stamp an event with a sequence number.
    #[must_use]
    pub fn new(seq: u64, event: AguiEvent) -> Self {
        Self {
            seq,
            merged_from: None,
            event,
        }
    }

    /// The first sequence number this frame accounts for.
    ///
    /// What a client checks contiguity against: the one after the last frame it
    /// saw must equal this, merged or not.
    #[must_use]
    pub fn first_seq(&self) -> u64 {
        self.merged_from.unwrap_or(self.seq)
    }
}
