//! Kernel frames in, AG-UI events out. One direction, on purpose.

use std::collections::HashSet;

use orrery_proto::{Event, Outcome, Surface, SurfaceId, SurfaceKind, SurfacePatch, UiOp};

use crate::event::{AguiEvent, PatchOp};
use crate::map;

/// The encoder, and the little state the mapping needs.
///
/// One per **session**, never one per connection: it sits at the differ's
/// output, upstream of every listener, which is the same place `seq` is
/// assigned. Two clients therefore see the same events under the same numbers,
/// and a re-encode of the session store from the start reproduces them exactly.
///
/// The state is a few sets of ids and what the open run has said.
///
/// **Open messages** exist because AG-UI splits what our protocol unifies: a
/// markdown surface being streamed is `TextMessageStart` / `Content` / `End`
/// to an AG-UI client and one patched surface to us, and only the encoder knows
/// which of the two a given `Append` belongs to.
///
/// **Open calls** exist because our frames have no "tool arguments" event and
/// AG-UI does. A call streams into the surface that shows it, whose id **is**
/// the call's id, so a `delta` on that id while the call is open is that call's
/// arguments — `TOOL_CALL_ARGS` — and the same delta after it settles is an
/// ordinary `StateDelta` on an ordinary surface. Without this a client sees
/// `TOOL_CALL_START` then `TOOL_CALL_END` and never learns what the tool was
/// asked to do.
///
/// **Streams** exist because RFC 6902 cannot add text to a string (decision
/// 0072). Text streamed onto any other surface goes out as `add …/kind/chunks`
/// (the first chunk, as an array) then `add …/kind/chunks/-`: the surface's
/// text is `kind.value` followed by its chunks.
///
/// **A run ends once** in AG-UI: `RUN_FINISHED` or `RUN_ERROR`. An error
/// during a run is held and closes the run when the turn settles, carrying its
/// usage, so `Error` inside a run is the one frame that maps to nothing at
/// once.
#[derive(Clone, Debug)]
pub struct Encoder {
    thread_id: String,
    open_messages: HashSet<SurfaceId>,
    open_calls: HashSet<SurfaceId>,
    /// Surfaces whose streamed text has a `chunks` array on the wire.
    streams: HashSet<SurfaceId>,
    /// Whether a run is open: between `TurnStarted` and `TurnSettled`.
    in_run: bool,
    /// The error that will end the open run, as `(message, code)`.
    failed: Option<(String, Option<String>)>,
    /// Whether the open run was cancelled.
    cancelled: bool,
    /// The reasoning message open right now, if the model is thinking.
    open_reasoning: Option<String>,
    /// How many reasoning messages this encoder has opened: their ids.
    reasoning_count: u64,
    /// Extension segments open now, innermost last (decision 0076).
    segments: Vec<String>,
}

impl Encoder {
    /// A fresh encoder for one session.
    #[must_use]
    pub fn new(thread_id: impl Into<String>) -> Self {
        Self {
            thread_id: thread_id.into(),
            open_messages: HashSet::new(),
            open_calls: HashSet::new(),
            streams: HashSet::new(),
            in_run: false,
            failed: None,
            cancelled: false,
            open_reasoning: None,
            reasoning_count: 0,
            segments: Vec::new(),
        }
    }

    /// The session this encoder speaks for.
    #[must_use]
    pub fn thread_id(&self) -> &str {
        &self.thread_id
    }

    /// Map one kernel frame to the AG-UI events it produces.
    ///
    /// Never empty but for one case: an `Error` inside a run is held until the
    /// turn settles, and ends the run there as `RUN_ERROR`. Every other
    /// [`Event`] produces at least one event, so nothing crosses the differ
    /// and then vanishes on the wire.
    pub fn encode(&mut self, frame: &Event) -> Vec<AguiEvent> {
        match frame {
            Event::TurnStarted { turn, .. } => {
                self.in_run = true;
                self.failed = None;
                self.cancelled = false;
                vec![AguiEvent::RunStarted {
                    thread_id: self.thread_id.clone(),
                    run_id: turn.to_string(),
                }]
            }
            Event::TurnSettled { turn, usage, .. } => {
                // Any message still open at the end of a turn is closed, so a
                // client never holds an unterminated message across turns.
                let mut out = self.close_reasoning(None);
                let mut messages: Vec<AguiEvent> = self
                    .open_messages
                    .drain()
                    .map(|id| AguiEvent::TextMessageEnd {
                        message_id: id.to_string(),
                    })
                    .collect();
                messages.sort_by_key(AguiEvent::type_name);
                out.extend(messages);
                self.in_run = false;
                let result = serde_json::to_value(usage).ok();
                let usage = Some(vec![token_usage(usage)]);
                out.push(match self.failed.take() {
                    Some((message, code)) => AguiEvent::RunError {
                        message,
                        code,
                        result,
                        usage,
                    },
                    None => AguiEvent::RunFinished {
                        thread_id: self.thread_id.clone(),
                        run_id: turn.to_string(),
                        result,
                        outcome: std::mem::take(&mut self.cancelled)
                            .then(|| serde_json::json!({ "type": "cancelled" })),
                        usage,
                    },
                });
                out
            }
            Event::Delta { patch, .. } => self.encode_patch(patch),
            Event::ToolStarted { call, r#ref, .. } => {
                self.open_calls.insert(call_surface(*call));
                vec![AguiEvent::ToolCallStart {
                    tool_call_id: call.to_string(),
                    tool_call_name: r#ref.to_string(),
                    parent_message_id: None,
                    subagent_run_id: self.segment(),
                }]
            }
            Event::ToolSettled { call, outcome, .. } => {
                self.open_calls.remove(&call_surface(*call));
                vec![
                    AguiEvent::ToolCallEnd {
                        tool_call_id: call.to_string(),
                    },
                    AguiEvent::ToolCallResult {
                        message_id: format!("{call}:result"),
                        tool_call_id: call.to_string(),
                        content: outcome_text(outcome),
                        outcome: serde_json::to_value(outcome).ok(),
                    },
                ]
            }
            Event::ConsentRequest {
                prompt,
                deadline_ms,
                ..
            } => vec![AguiEvent::Custom {
                name: map::CONSENT_REQUEST.to_owned(),
                value: serde_json::json!({
                    "prompt": prompt,
                    "deadline_ms": deadline_ms,
                }),
            }],
            Event::Error { scope, detail, .. } => {
                let code = Some(format!(
                    "{}:{}",
                    serde_json::to_value(scope)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_else(|| "turn".into()),
                    detail.code
                ));
                if self.in_run {
                    // The first error is the one the run ended on.
                    self.failed
                        .get_or_insert_with(|| (detail.message.clone(), code));
                    Vec::new()
                } else {
                    vec![AguiEvent::RunError {
                        message: detail.message.clone(),
                        code,
                        result: None,
                        usage: None,
                    }]
                }
            }
            Event::Reasoning {
                turn, text, at_ms, ..
            } => {
                let mut out = Vec::new();
                let id = match &self.open_reasoning {
                    Some(id) => id.clone(),
                    None => {
                        self.reasoning_count += 1;
                        let id = format!("{turn}:reasoning:{}", self.reasoning_count);
                        self.open_reasoning = Some(id.clone());
                        out.push(AguiEvent::ReasoningStart {
                            message_id: id.clone(),
                            timestamp: Some(*at_ms),
                        });
                        out.push(AguiEvent::ReasoningMessageStart {
                            message_id: id.clone(),
                            role: "assistant".to_owned(),
                        });
                        id
                    }
                };
                out.push(AguiEvent::ReasoningMessageContent {
                    message_id: id,
                    delta: text.clone(),
                });
                out
            }
            Event::ReasoningEnd { turn, at_ms, .. } => {
                let out = self.close_reasoning(Some(*at_ms));
                if out.is_empty() {
                    // Nothing was open: still say so, so the frame is not lost.
                    vec![AguiEvent::ReasoningEnd {
                        message_id: format!("{turn}:reasoning"),
                        timestamp: Some(*at_ms),
                    }]
                } else {
                    out
                }
            }
            Event::TurnCancelled { turn, reason, .. } => {
                self.cancelled = true;
                vec![AguiEvent::Custom {
                    name: map::TURN_CANCELLED.to_owned(),
                    value: serde_json::json!({
                        "run_id": turn.to_string(),
                        "reason": reason,
                    }),
                }]
            }
            // `/data` only when some instance has data: the host's first
            // `add` then brings `/data` whole (decision 0092 §4).
            Event::UiSnapshot { doc, data, .. } => {
                let mut snapshot = serde_json::json!({ map::UI_KEY: doc });
                if !data.is_empty() {
                    snapshot[map::DATA_KEY] = serde_json::json!(data);
                }
                vec![AguiEvent::StateSnapshot { snapshot }]
            }
            Event::Ui { ops, .. } => vec![AguiEvent::StateDelta {
                delta: ops
                    .iter()
                    .filter_map(|op| ui_op(op, map::UI_ROOT))
                    .collect(),
            }],
            // Already from the state root: under `/data`, a sibling of `/ui`.
            Event::Data { ops, .. } => vec![AguiEvent::StateDelta {
                delta: ops.iter().filter_map(|op| ui_op(op, "")).collect(),
            }],
            Event::StateChanged {
                watch,
                ext,
                key,
                value,
                ..
            } => vec![AguiEvent::Custom {
                name: map::STATE_CHANGED.to_owned(),
                value: serde_json::json!({ "watch": watch, "ext": ext, "key": key, "value": value }),
            }],
            Event::Notice {
                ext, level, text, ..
            } => vec![AguiEvent::Custom {
                name: map::NOTICE.to_owned(),
                value: serde_json::json!({ "ext": ext, "level": level, "text": text }),
            }],
            Event::Placed {
                placed, surface, ..
            } => {
                // A custom node with no fallback of its own reads as the
                // placement's fallback, when the sender gave one (decision 0086).
                let text = match (&surface.kind, &placed.fallback) {
                    (orrery_proto::SurfaceKind::Custom { fallback: None, .. }, Some(f)) => {
                        orrery_proto::surface::text_form(f)
                    }
                    _ => orrery_proto::surface::text_form(surface),
                };
                let mut value = serde_json::to_value(placed).unwrap_or(serde_json::Value::Null);
                if let Some(map) = value.as_object_mut() {
                    map.insert(
                        "surface".into(),
                        serde_json::to_value(surface).unwrap_or_default(),
                    );
                    map.insert("text".into(), text.into());
                    // A component (decision 0092, plan 42 W2.5): its structure's
                    // name and its data pointer, beside the text form.
                    if let orrery_proto::SurfaceKind::Custom { kind, payload, .. } = &surface.kind
                        && kind == orrery_proto::ui::COMPONENT_KIND
                    {
                        for key in ["component", "data"] {
                            if let Some(v) = payload.get(key) {
                                map.insert(key.into(), v.clone());
                            }
                        }
                    }
                }
                vec![AguiEvent::Custom {
                    name: map::PLACED.to_owned(),
                    value,
                }]
            }
            Event::Unplaced { id, owner, .. } => vec![AguiEvent::Custom {
                name: map::UNPLACED.to_owned(),
                value: serde_json::json!({ "id": id, "owner": owner }),
            }],
            Event::TaskChanged { task, .. } => vec![AguiEvent::Custom {
                name: map::TASK.to_owned(),
                value: serde_json::to_value(task).unwrap_or(serde_json::Value::Null),
            }],
            Event::ExtSegmentStarted {
                id,
                ext,
                via,
                parent_call,
                prompt,
                ..
            } => {
                self.segments.push(id.clone());
                let via = serde_json::to_value(via)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default();
                vec![AguiEvent::SubagentStarted {
                    subagent_run_id: id.clone(),
                    name: format!("{ext}.{via}"),
                    description: (!prompt.is_empty()).then(|| prompt.clone()),
                    parent_tool_call_id: parent_call.map(|c| c.to_string()),
                    parent_message_id: None,
                }]
            }
            Event::ExtSegmentSettled {
                id, outcome, usage, ..
            } => {
                self.segments.retain(|s| s != id);
                let result = serde_json::to_value(usage).ok();
                vec![match outcome {
                    o if o.is_ok() => AguiEvent::SubagentFinished {
                        subagent_run_id: id.clone(),
                        result,
                        outcome: Some(serde_json::json!({ "type": "success" })),
                    },
                    Outcome::Failed { code, message } => AguiEvent::SubagentError {
                        subagent_run_id: id.clone(),
                        message: message.clone(),
                        code: Some(code.clone()),
                        result,
                    },
                    other => AguiEvent::SubagentError {
                        subagent_run_id: id.clone(),
                        message: outcome_text(other),
                        code: None,
                        result,
                    },
                }]
            }
            // `Event` is `#[non_exhaustive]`: an unmapped variant becomes a
            // `Custom` rather than nothing, so it is visible instead of lost.
            other => vec![AguiEvent::Custom {
                name: "orrery.unmapped".to_owned(),
                value: serde_json::to_value(other).unwrap_or(serde_json::Value::Null),
            }],
        }
    }

    /// Close any message this encoder still holds open.
    ///
    /// Called when a connection's session ends without a `turn.settled`. A
    /// run that already failed ends there, so its error is not lost.
    pub fn close_open_messages(&mut self) -> Vec<AguiEvent> {
        let mut out = self.close_reasoning(None);
        let mut ids: Vec<SurfaceId> = self.open_messages.drain().collect();
        ids.sort();
        out.extend(ids.into_iter().map(|id| AguiEvent::TextMessageEnd {
            message_id: id.to_string(),
        }));
        if let Some((message, code)) = self.failed.take() {
            self.in_run = false;
            out.push(AguiEvent::RunError {
                message,
                code,
                result: None,
                usage: None,
            });
        }
        out
    }

    /// The segment a message or call opened now belongs to.
    ///
    /// shortcut: the innermost open segment, since kernel frames carry no
    /// origin yet; a main-loop message streamed while a segment is open is
    /// misattributed. Upgrade when `Delta`/`ToolStarted` carry the segment.
    fn segment(&self) -> Option<String> {
        self.segments.last().cloned()
    }

    /// Close the reasoning in progress, if any: its message, then itself.
    fn close_reasoning(&mut self, at_ms: Option<u64>) -> Vec<AguiEvent> {
        match self.open_reasoning.take() {
            Some(id) => vec![
                AguiEvent::ReasoningMessageEnd {
                    message_id: id.clone(),
                },
                AguiEvent::ReasoningEnd {
                    message_id: id,
                    timestamp: at_ms,
                },
            ],
            None => Vec::new(),
        }
    }

    fn encode_patch(&mut self, patch: &SurfacePatch) -> Vec<AguiEvent> {
        match patch {
            SurfacePatch::Replace { id, value } => {
                // A call whose arguments arrive in one piece rather than as
                // fragments: a non-streaming provider, or a replay that has the
                // parsed input already.
                if self.open_calls.contains(id)
                    && let Some(text) = code_body(value)
                {
                    return vec![AguiEvent::ToolCallArgs {
                        tool_call_id: id.to_string(),
                        delta: text.to_owned(),
                    }];
                }
                // Markdown that *starts* while a call is open is the tool's
                // output, not the model speaking: it stays a surface. Prose the
                // model was already streaming is an open message and carries
                // on as one.
                if is_message(value)
                    && self.open_calls.is_empty()
                    && !self.open_messages.contains(id)
                {
                    self.open_messages.insert(*id);
                    let mut out = vec![AguiEvent::TextMessageStart {
                        message_id: id.to_string(),
                        role: "assistant".to_owned(),
                        subagent_run_id: self.segment(),
                    }];
                    if let Some(text) = message_body(value)
                        && !text.is_empty()
                    {
                        out.push(AguiEvent::TextMessageContent {
                            message_id: id.to_string(),
                            delta: text.to_owned(),
                        });
                    }
                    if message_complete(value) {
                        self.open_messages.remove(id);
                        out.push(AguiEvent::TextMessageEnd {
                            message_id: id.to_string(),
                        });
                    }
                    out
                } else {
                    self.streams.remove(id);
                    // `add` on an object member creates or swaps: the one op
                    // RFC 6902 allows whatever a client already holds.
                    vec![state_delta(PatchOp::Add {
                        path: map::surface_pointer(*id),
                        value: serde_json::to_value(value).unwrap_or(serde_json::Value::Null),
                    })]
                }
            }
            SurfacePatch::Append { id, text } if self.open_calls.contains(id) => {
                vec![AguiEvent::ToolCallArgs {
                    tool_call_id: id.to_string(),
                    delta: text.clone(),
                }]
            }
            SurfacePatch::Append { id, text } => {
                if self.open_messages.contains(id) {
                    vec![AguiEvent::TextMessageContent {
                        message_id: id.to_string(),
                        delta: text.clone(),
                    }]
                } else if self.streams.insert(*id) {
                    vec![state_delta(PatchOp::Add {
                        path: map::field_pointer(*id, &chunks()),
                        value: serde_json::json!([text]),
                    })]
                } else {
                    let mut path = chunks();
                    path.push("-".to_owned());
                    vec![state_delta(PatchOp::Add {
                        path: map::field_pointer(*id, &path),
                        value: serde_json::Value::String(text.clone()),
                    })]
                }
            }
            SurfacePatch::Set { id, path, value } => {
                let closes_message = self.open_messages.contains(id)
                    && path.last().is_some_and(|last| last == "complete")
                    && value == &serde_json::Value::Bool(true);
                if closes_message {
                    self.open_messages.remove(id);
                    vec![AguiEvent::TextMessageEnd {
                        message_id: id.to_string(),
                    }]
                } else {
                    let mut out = Vec::new();
                    // A new text, or a new kind, starts without the chunks
                    // streamed onto the old one.
                    let resets = matches!(path.as_slice(), [k] if k == "kind")
                        || matches!(path.as_slice(), [k, v] if k == "kind" && v == "value");
                    if resets && self.streams.remove(id) && path.len() == 2 {
                        out.push(PatchOp::Remove {
                            path: map::field_pointer(*id, &chunks()),
                        });
                    }
                    out.push(PatchOp::Replace {
                        path: map::field_pointer(*id, path),
                        value: value.clone(),
                    });
                    vec![AguiEvent::StateDelta { delta: out }]
                }
            }
            SurfacePatch::Remove { id } => {
                self.streams.remove(id);
                let mut out = Vec::new();
                if self.open_messages.remove(id) {
                    out.push(AguiEvent::TextMessageEnd {
                        message_id: id.to_string(),
                    });
                }
                out.push(state_delta(PatchOp::Remove {
                    path: map::surface_pointer(*id),
                }));
                out
            }
            // `SurfacePatch` is `#[non_exhaustive]`.
            other => vec![AguiEvent::Custom {
                name: "orrery.unmapped".to_owned(),
                value: serde_json::to_value(other).unwrap_or(serde_json::Value::Null),
            }],
        }
    }
}

/// One UI op as RFC 6902, its path put under `root` (`/ui`, or `""` for
/// ops already from the state root).
fn ui_op(op: &UiOp, root: &str) -> Option<PatchOp> {
    let at = |path: &str| format!("{root}{path}");
    Some(match op {
        UiOp::Add { path, value } => PatchOp::Add {
            path: at(path),
            value: value.clone(),
        },
        UiOp::Replace { path, value } => PatchOp::Replace {
            path: at(path),
            value: value.clone(),
        },
        UiOp::Remove { path } => PatchOp::Remove { path: at(path) },
        // `UiOp` is `#[non_exhaustive]`.
        _ => return None,
    })
}

/// Where a surface's streamed text goes on the wire, under the surface.
fn chunks() -> Vec<String> {
    vec!["kind".to_owned(), "chunks".to_owned()]
}

/// A turn's usage as AG-UI's `TokenUsage`.
fn token_usage(usage: &orrery_proto::Usage) -> serde_json::Value {
    serde_json::json!({
        "inputTokens": usage.input_tokens,
        "outputTokens": usage.output_tokens,
        "totalTokens": usage.input_tokens.saturating_add(usage.output_tokens),
    })
}

fn state_delta(op: PatchOp) -> AguiEvent {
    AguiEvent::StateDelta { delta: vec![op] }
}

/// A call id, as the id of the surface that shows the call.
///
/// The two are the same uuid on purpose: it is what lets a `delta` name a call
/// without a second frame variant. See the note on [`Encoder`].
fn call_surface(call: orrery_proto::CallId) -> SurfaceId {
    SurfaceId::from_uuid(*call.as_uuid())
}

/// The text of a surface that carries a call's arguments verbatim.
fn code_body(s: &Surface) -> Option<&str> {
    match &s.kind {
        SurfaceKind::Text { value, .. } => Some(value),
        SurfaceKind::Markdown { value, .. } => Some(value),
        _ => None,
    }
}

/// Whether a surface is the kind AG-UI calls a text message.
fn is_message(s: &Surface) -> bool {
    matches!(s.kind, SurfaceKind::Markdown { .. })
}

fn message_body(s: &Surface) -> Option<&str> {
    match &s.kind {
        SurfaceKind::Markdown { value, .. } => Some(value),
        _ => None,
    }
}

fn message_complete(s: &Surface) -> bool {
    matches!(s.kind, SurfaceKind::Markdown { complete: true, .. })
}

/// What a tool result reads as when a client has nowhere to put a surface.
fn outcome_text(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Ok { value: Some(v), .. } => v.to_string(),
        Outcome::Ok { .. } => "ok".to_owned(),
        Outcome::Denied { rule, reason } => format!("denied by {rule}: {reason}"),
        Outcome::Truncated {
            bytes_emitted,
            limit,
            ..
        } => format!("truncated: {bytes_emitted} bytes emitted, limit {limit}"),
        Outcome::Cancelled { reason } => format!("cancelled: {reason:?}"),
        Outcome::Unloaded { ext } => format!("extension {ext} is no longer loaded"),
        Outcome::Failed { code, message } => format!("{code}: {message}"),
        other => format!("{other:?}"),
    }
}
