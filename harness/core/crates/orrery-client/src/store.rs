//! `SurfaceStore`: the projection every renderer draws from.
//!
//! This is where text deltas become a markdown surface and tool calls become a
//! tool stack, so **no renderer reimplements that**. A ratatui widget, an Ink
//! component and a `<div>` all consume the same [`TurnView`]; the only thing
//! they disagree about is pixels.
//!
//! The store is a projection, never an authority. It is rebuilt from the event
//! stream and it is never written to by the client: an edit a person makes
//! travels the other way, as an `intent` the kernel validates.

use orrery_agui::{AguiEvent, Frame, PatchOp};
use orrery_proto::{Outcome, StackDir, Status, Surface, SurfaceKind, TextStyle, UiDoc};
use serde::{Deserialize, Serialize};

/// The turn surfaces land in when replay picks up mid-turn.
///
/// A client that re-attached with `since` never saw the `RUN_STARTED` that
/// opened the turn it is now in the middle of. Those surfaces are still real,
/// so they go here rather than on the floor.
pub const DETACHED_TURN: &str = "(detached)";

/// What separates two blocks of one turn's reasoning.
const BLOCK_GAP: &str = "\n\n";

/// A hole in the sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    /// The `seq` that should have come next.
    pub expected: u64,
    /// The `seq` that did.
    pub got: u64,
}

/// One surface, as a client holds it.
///
/// The id is an opaque string rather than a [`SurfaceId`](orrery_proto::SurfaceId)
/// because on the AG-UI wire it is a message id or a tool-call id, which a
/// stock client assigns and which is not required to be a uuid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceView {
    /// The handle a patch addresses it by.
    pub id: String,
    /// How far along it is.
    pub status: Option<Status>,
    /// What it is.
    pub kind: SurfaceKind,
    /// Who a flow's question belongs to (decision 0058 §5). Absent: anyone
    /// answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requester: Option<orrery_proto::Requester>,
    /// What a tool call's line says about the context (plan 49): drawn under
    /// its head row, folded or not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<ToolNote>,
    /// A tool call that failed: its outcome's code (`exit-2` for a command
    /// that exited 2), what an `after.tool` surface's `/site/exit` reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// A line under a tool call's head (board H2-Agent-13): the words carry the
/// state, in every client and with no colour.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolNote {
    /// `cut`, `loaded`, `found` or `cleared`.
    pub kind: String,
    /// The words at 64 columns and over.
    pub text: String,
    /// The words below 64 columns.
    pub short: String,
}

/// A consent prompt, and how it stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptView {
    /// The handle an answer is matched to.
    pub id: String,
    /// Why, in words a person can act on.
    pub reason: String,
    /// How long there is to answer.
    pub deadline_ms: u64,
    /// `None` while it is still a question.
    pub resolved: Option<Resolution>,
}

/// How a prompt was settled.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Resolution {
    /// What was decided.
    pub answer: orrery_proto::ConsentAnswerKind,
    /// `user` or `fallback`.
    pub by: String,
}

/// What went wrong in a turn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnError {
    /// In words.
    pub message: String,
    /// A stable code, when there is one.
    pub code: Option<String>,
}

/// A turn's reasoning (decision 0005): drawn folded, as one line, until a
/// person opens it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReasoningView {
    /// Everything it thought, in order. Separate blocks — before and after a
    /// tool call — are joined by a blank line.
    pub text: String,
    /// When it began, on the host's clock. Shifted forward past any gap
    /// between blocks, so `ended_ms - started_ms` is the time spent thinking
    /// and not the time a tool took.
    #[serde(default)]
    pub started_ms: Option<u64>,
    /// When it last ended, on the host's clock.
    #[serde(default)]
    pub ended_ms: Option<u64>,
    /// `false` while it streams.
    pub complete: bool,
}

impl ReasoningView {
    /// How long it thought for, when the host said.
    #[must_use]
    pub fn thought_ms(&self) -> Option<u64> {
        Some(self.ended_ms?.saturating_sub(self.started_ms?))
    }
}

/// One turn: everything the kernel did about one input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnView {
    /// The run id.
    pub id: String,
    /// Whether it is over.
    pub settled: bool,
    /// Whether it was stopped rather than finished.
    pub cancelled: bool,
    /// What went wrong, if anything.
    pub error: Option<TurnError>,
    /// In insertion order, not sorted: a table that arrived before a diff is
    /// drawn before it.
    pub surfaces: Vec<SurfaceView>,
    /// What it stopped to ask.
    pub prompts: Vec<PromptView>,
    /// What the model thought before answering, when it said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<ReasoningView>,
}

impl TurnView {
    fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            settled: false,
            cancelled: false,
            error: None,
            surfaces: Vec::new(),
            prompts: Vec::new(),
            reasoning: None,
        }
    }

    fn surface_mut(&mut self, id: &str) -> Option<&mut SurfaceView> {
        self.surfaces.iter_mut().find(|s| s.id == id)
    }

    /// One surface by id.
    #[must_use]
    pub fn surface(&self, id: &str) -> Option<&SurfaceView> {
        self.surfaces.iter().find(|s| s.id == id)
    }
}

/// The whole store, in the shape the conformance fixtures assert.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoreState {
    /// The last `seq` applied.
    pub last_seq: Option<u64>,
    /// The turn the live region shows.
    pub live: Option<String>,
    /// Every hole detected so far.
    pub gaps: Vec<Gap>,
    /// In arrival order.
    pub turns: Vec<TurnView>,
    /// The UI document the host declared (decision 0002), once it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<UiDoc>,
    /// The animation definitions the host sent, by id (decision 0043).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub anims: std::collections::BTreeMap<String, orrery_proto::AnimDef>,
    /// The latest live-changes set for the session (platform plan 07): `files`
    /// replaced wholesale, `clean` entries dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<orrery_proto::SessionChanges>,
}

/// What changed, so a renderer can redraw a part rather than everything.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum StoreChange {
    /// A turn opened.
    TurnStarted {
        /// Which.
        turn: String,
    },
    /// A turn closed.
    TurnSettled {
        /// Which.
        turn: String,
    },
    /// A surface was created or changed.
    SurfaceChanged {
        /// Which turn it is in.
        turn: String,
        /// Which surface.
        surface: String,
    },
    /// The turn's reasoning started, grew or ended.
    ReasoningChanged {
        /// Which turn.
        turn: String,
    },
    /// A surface went away.
    SurfaceRemoved {
        /// Which turn it was in.
        turn: String,
        /// Which surface.
        surface: String,
    },
    /// Something is being asked.
    PromptRaised {
        /// Which prompt.
        prompt: String,
    },
    /// It was answered, one way or another.
    PromptResolved {
        /// Which prompt.
        prompt: String,
    },
    /// The UI document changed: a node, the root, or a turn's metadata.
    UiChanged {
        /// What changed, relative to `/ui`: `/nodes/banner/model`.
        path: String,
    },
    /// An animation definition arrived (or was replaced): draw by its id.
    AnimChanged {
        /// Its id: `orrery`.
        id: String,
    },
    /// The session's live changes arrived: redraw the change list.
    ChangesUpdated,
    /// An extension said something with no screen to draw it on (decision
    /// 0083 §2): `orrery.notice`. Not kept in the state; a client shows it once.
    Notice {
        /// Who asked: the extension's id.
        ext: String,
        /// `info`, `warn` or `error`.
        level: String,
        /// What it says.
        text: String,
    },
    /// A frame was lost.
    ///
    /// A renderer's cue to re-attach with `since = <the last seq it saw>`. The
    /// event that revealed the gap is still applied: a hole is a reason to ask
    /// for the missing frames, not to throw the turn away.
    GapDetected {
        /// The `seq` that should have come next.
        expected: u64,
        /// The `seq` that did.
        got: u64,
    },
    /// An event this client has no handler for. Ignored, not rejected.
    Ignored {
        /// Its `type`, or its `Custom` name.
        what: String,
    },
}

/// The projection itself.
#[derive(Clone, Debug, Default)]
pub struct SurfaceStore {
    state: StoreState,
}

impl SurfaceStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The whole state, as the conformance fixtures spell it.
    #[must_use]
    pub fn state(&self) -> &StoreState {
        &self.state
    }

    /// One turn by run id.
    #[must_use]
    pub fn turn(&self, id: &str) -> Option<&TurnView> {
        self.state.turns.iter().find(|t| t.id == id)
    }

    /// Every settled turn, oldest first. What scrollback shows.
    pub fn settled(&self) -> impl Iterator<Item = &TurnView> {
        self.state.turns.iter().filter(|t| t.settled)
    }

    /// The turn in flight. What the live region shows.
    #[must_use]
    pub fn live(&self) -> Option<&TurnView> {
        self.state
            .live
            .as_ref()
            .and_then(|id| self.state.turns.iter().find(|t| &t.id == id))
    }

    /// Every gap detected so far.
    #[must_use]
    pub fn gaps(&self) -> &[Gap] {
        &self.state.gaps
    }

    /// Apply one frame.
    ///
    /// Never rejects: an event type or a `Custom` name this client has never
    /// heard of is reported as [`StoreChange::Ignored`] and still consumes its
    /// sequence number, because a client that refused unknown events would
    /// break the moment the kernel learned a new one.
    pub fn apply(&mut self, frame: &Frame) -> Vec<StoreChange> {
        // A frame outside the session's order (the animation definition, at
        // attach) takes no sequence number and can open no gap.
        let mut changes = if frame.seq == orrery_agui::OUT_OF_ORDER {
            Vec::new()
        } else {
            self.note(frame.first_seq(), frame.seq)
        };
        changes.extend(self.apply_event(&frame.event));
        changes
    }

    /// Account for a frame this client could not even parse.
    ///
    /// An event `type` from a newer kernel still occupies a sequence number, so
    /// skipping it silently would turn every forward-compatible addition into a
    /// phantom gap.
    pub fn apply_unknown(&mut self, seq: u64, what: &str) -> Vec<StoreChange> {
        let mut changes = self.note(seq, seq);
        changes.push(StoreChange::Ignored {
            what: what.to_owned(),
        });
        changes
    }

    fn note(&mut self, first: u64, seq: u64) -> Vec<StoreChange> {
        let mut changes = Vec::new();
        if let Some(prev) = self.state.last_seq
            && first != prev + 1
        {
            let gap = Gap {
                expected: prev + 1,
                got: first,
            };
            self.state.gaps.push(gap);
            changes.push(StoreChange::GapDetected {
                expected: gap.expected,
                got: gap.got,
            });
        }
        self.state.last_seq = Some(seq);
        changes
    }

    fn apply_event(&mut self, event: &AguiEvent) -> Vec<StoreChange> {
        match event {
            AguiEvent::RunStarted { run_id, .. } => {
                self.state.turns.push(TurnView::new(run_id));
                self.state.live = Some(run_id.clone());
                vec![StoreChange::TurnStarted {
                    turn: run_id.clone(),
                }]
            }
            AguiEvent::RunFinished { .. } => self.settle(None),
            AguiEvent::RunError { message, code, .. } => self.settle(Some(TurnError {
                message: message.clone(),
                code: code.clone(),
            })),
            AguiEvent::TextMessageStart { message_id, .. } => self.upsert(message_id, |s| {
                s.status = Some(Status::Running);
                s.kind = SurfaceKind::Markdown {
                    value: String::new(),
                    complete: false,
                };
            }),
            AguiEvent::TextMessageContent { message_id, delta } => self.upsert(message_id, |s| {
                if let SurfaceKind::Markdown { value, .. } = &mut s.kind {
                    value.push_str(delta);
                } else {
                    s.kind = SurfaceKind::Markdown {
                        value: delta.clone(),
                        complete: false,
                    };
                    s.status = Some(Status::Running);
                }
            }),
            AguiEvent::TextMessageEnd { message_id } => self.upsert(message_id, |s| {
                if let SurfaceKind::Markdown { complete, .. } = &mut s.kind {
                    *complete = true;
                }
                s.status = Some(Status::Done);
            }),
            AguiEvent::ToolCallStart {
                tool_call_id,
                tool_call_name,
                ..
            } => self.upsert(tool_call_id, |s| {
                s.status = Some(Status::Running);
                s.kind = SurfaceKind::Stack {
                    dir: StackDir::Column,
                    title: Some(tool_call_name.clone()),
                    collapsed: false,
                    children: vec![Surface::new(SurfaceKind::Text {
                        value: String::new(),
                        style: Some(TextStyle::Code),
                    })],
                };
            }),
            AguiEvent::ToolCallArgs {
                tool_call_id,
                delta,
            } => self.upsert(tool_call_id, |s| {
                if let SurfaceKind::Stack { children, .. } = &mut s.kind
                    && let Some(SurfaceKind::Text { value, .. }) =
                        children.first_mut().map(|c| &mut c.kind)
                {
                    value.push_str(delta);
                }
            }),
            // The arguments are complete; the call is not. Nothing to draw yet.
            AguiEvent::ToolCallEnd { tool_call_id } => vec![StoreChange::Ignored {
                what: format!("TOOL_CALL_END:{tool_call_id}"),
            }],
            AguiEvent::ToolCallResult {
                tool_call_id,
                content,
                outcome,
                ..
            } => {
                let parsed: Option<Outcome> =
                    outcome.clone().and_then(|v| serde_json::from_value(v).ok());
                let status = parsed.as_ref().map_or(Status::Done, outcome_status);
                let value = match &parsed {
                    Some(Outcome::Ok { value, .. }) => value.clone(),
                    _ => None,
                };
                let own = parsed.as_ref().and_then(outcome_surface);
                let code = match &parsed {
                    Some(Outcome::Failed { code, .. }) => Some(code.clone()),
                    _ => None,
                };
                let has_surface = own.is_some();
                let result = own.unwrap_or_else(|| {
                    Surface::new(SurfaceKind::Text {
                        value: content.clone(),
                        style: None,
                    })
                });
                // A tool that showed its output while it ran and returned the
                // same surface as its result is drawn once, inside its call:
                // the live copy is folded in rather than left beside it.
                if let Some(id) = result.id {
                    let at = self.holding(&id.to_string());
                    let id = id.to_string();
                    self.state.turns[at].surfaces.retain(|s| s.id != id);
                }
                self.upsert(tool_call_id, move |s| {
                    s.status = Some(status);
                    s.code = code;
                    if let SurfaceKind::Stack {
                        title, children, ..
                    } = &mut s.kind
                    {
                        let name = title.as_deref().unwrap_or_default();
                        s.note = value.as_ref().and_then(|v| tool_note(name, v));
                        children.push(
                            value
                                .as_ref()
                                .filter(|_| !has_surface)
                                .and_then(|v| body_text(name, v))
                                .map_or_else(
                                    || result.clone(),
                                    |text| {
                                        Surface::new(SurfaceKind::Text {
                                            value: text.to_owned(),
                                            style: None,
                                        })
                                    },
                                ),
                        );
                    }
                })
            }
            AguiEvent::StateSnapshot { snapshot } => {
                let mut changes = self.ui_snapshot(snapshot);
                if snapshot.get("surfaces").is_some() || changes.is_empty() {
                    changes.extend(self.snapshot(snapshot));
                }
                changes
            }
            AguiEvent::StateDelta { delta } => delta
                .iter()
                .flat_map(|op| {
                    if ui_relative(op.path()).is_some() {
                        self.ui_patch(op)
                    } else {
                        self.patch(op)
                    }
                })
                .collect(),
            AguiEvent::ReasoningStart { timestamp, .. } => self.reasoning(|r| {
                // A second block after a gap: move the start forward by the gap,
                // so the elapsed time counts thinking, not the tool between.
                if let (Some(at), Some(started), Some(ended)) =
                    (*timestamp, r.started_ms, r.ended_ms)
                {
                    r.started_ms = Some(at.saturating_sub(ended.saturating_sub(started)));
                } else if r.started_ms.is_none() {
                    r.started_ms = *timestamp;
                }
                if !r.text.is_empty() && !r.text.ends_with(BLOCK_GAP) {
                    r.text.push_str(BLOCK_GAP);
                }
                r.complete = false;
            }),
            AguiEvent::ReasoningMessageStart { .. } | AguiEvent::ReasoningMessageEnd { .. } => {
                vec![StoreChange::Ignored {
                    what: event.type_name().to_owned(),
                }]
            }
            AguiEvent::ReasoningMessageContent { delta, .. } => {
                self.reasoning(|r| r.text.push_str(delta))
            }
            AguiEvent::ReasoningEnd { timestamp, .. } => self.reasoning(|r| {
                r.ended_ms = timestamp.or(r.ended_ms).or(r.started_ms);
                r.complete = true;
            }),
            AguiEvent::Custom { name, value } => self.custom(name, value),
            other => vec![StoreChange::Ignored {
                what: other.type_name().to_owned(),
            }],
        }
    }

    /// The turn new surfaces land in.
    fn target(&mut self) -> usize {
        if let Some(live) = &self.state.live
            && let Some(at) = self.state.turns.iter().position(|t| &t.id == live)
        {
            return at;
        }
        if let Some(at) = self.state.turns.iter().rposition(|t| !t.settled) {
            return at;
        }
        self.state.turns.push(TurnView::new(DETACHED_TURN));
        self.state.turns.len() - 1
    }

    /// The turn holding surface `id`: the one new surfaces land in when it
    /// is there, else the newest that has it, else the one it would land in.
    /// A surface id names one block in the thread (decision 0025): a later
    /// publish of it changes that block where it was drawn, whichever turn.
    fn holding(&mut self, id: &str) -> usize {
        let at = self.target();
        if self.state.turns[at].surface(id).is_some() {
            return at;
        }
        self.state
            .turns
            .iter()
            .rposition(|t| t.surface(id).is_some())
            .unwrap_or(at)
    }

    fn upsert(&mut self, id: &str, edit: impl FnOnce(&mut SurfaceView)) -> Vec<StoreChange> {
        let at = self.target();
        let turn = &mut self.state.turns[at];
        if turn.surface_mut(id).is_none() {
            turn.surfaces.push(SurfaceView {
                id: id.to_owned(),
                status: None,
                kind: SurfaceKind::Text {
                    value: String::new(),
                    style: None,
                },
                requester: None,
                note: None,
                code: None,
            });
        }
        let surface = turn.surface_mut(id).expect("just inserted");
        edit(surface);
        vec![StoreChange::SurfaceChanged {
            turn: turn.id.clone(),
            surface: id.to_owned(),
        }]
    }

    /// Change the live turn's reasoning, opening it if this is the first.
    fn reasoning(&mut self, edit: impl FnOnce(&mut ReasoningView)) -> Vec<StoreChange> {
        let at = self.target();
        let turn = &mut self.state.turns[at];
        edit(turn.reasoning.get_or_insert_with(ReasoningView::default));
        vec![StoreChange::ReasoningChanged {
            turn: turn.id.clone(),
        }]
    }

    fn settle(&mut self, error: Option<TurnError>) -> Vec<StoreChange> {
        let at = self.target();
        let turn = &mut self.state.turns[at];
        turn.settled = true;
        turn.error = error;
        // Reasoning a turn never closed is closed by its end.
        if let Some(r) = turn.reasoning.as_mut()
            && !r.complete
        {
            r.complete = true;
            r.ended_ms = r.ended_ms.or(r.started_ms);
        }
        // Close anything still open. A turn that stopped closes its message as
        // cancelled, never as done: a half-answer must not read as an answer.
        let closing = if turn.cancelled {
            Status::Cancelled
        } else {
            Status::Done
        };
        for surface in &mut turn.surfaces {
            if surface.status == Some(Status::Running) {
                if let SurfaceKind::Markdown { complete, .. } = &mut surface.kind {
                    *complete = true;
                }
                surface.status = Some(closing);
            }
        }
        let id = turn.id.clone();
        self.state.live = None;
        vec![StoreChange::TurnSettled { turn: id }]
    }

    /// The UI document, as the host last declared it.
    #[must_use]
    pub fn ui(&self) -> Option<&UiDoc> {
        self.state.ui.as_ref()
    }

    /// A snapshot's `ui`, which replaces the document whole. Session-wide:
    /// it touches no turn.
    fn ui_snapshot(&mut self, snapshot: &serde_json::Value) -> Vec<StoreChange> {
        let Some(value) = snapshot.get(orrery_agui::UI_KEY) else {
            return Vec::new();
        };
        match serde_json::from_value::<UiDoc>(value.clone()) {
            Ok(doc) => {
                self.state.ui = Some(doc);
                vec![StoreChange::UiChanged {
                    path: String::new(),
                }]
            }
            Err(e) => vec![StoreChange::Ignored {
                what: format!("unreadable ui snapshot: {e}"),
            }],
        }
    }

    /// One op under `/ui`. Session-wide, applied whether or not a run is live.
    ///
    /// Through JSON, with the RFC 6902 rules — `add` inserts (and `/-`
    /// appends to an array), `remove` takes the key or the element away — so
    /// the document a client holds is exactly the host's after the same ops.
    fn ui_patch(&mut self, op: &PatchOp) -> Vec<StoreChange> {
        let Some(rel) = ui_relative(op.path()) else {
            return Vec::new();
        };
        let rel = rel.to_owned();
        let Some(doc) = self.state.ui.as_mut() else {
            return vec![StoreChange::Ignored {
                what: format!("ui patch before any ui snapshot: {}", op.path()),
            }];
        };
        if let Some(done) = patch_node(doc, op, &rel) {
            return match done {
                Ok(()) => vec![StoreChange::UiChanged { path: rel }],
                Err(why) => vec![StoreChange::Ignored {
                    what: format!("ui patch {}: {why}", op.path()),
                }],
            };
        }
        let Ok(mut json) = serde_json::to_value(&*doc) else {
            return vec![StoreChange::Ignored {
                what: "unserialisable ui document".into(),
            }];
        };
        if let Err(why) = orrery_agui::apply_patch(&mut json, op, &rel) {
            return vec![StoreChange::Ignored {
                what: format!("ui patch {}: {why}", op.path()),
            }];
        }
        match serde_json::from_value::<UiDoc>(json) {
            Ok(updated) => {
                self.state.ui = Some(updated);
                vec![StoreChange::UiChanged { path: rel }]
            }
            Err(e) => vec![StoreChange::Ignored {
                what: format!("ui patch {} left the document ill-formed: {e}", op.path()),
            }],
        }
    }

    fn snapshot(&mut self, snapshot: &serde_json::Value) -> Vec<StoreChange> {
        let at = self.target();
        let mut changes = Vec::new();
        let Some(surfaces) = snapshot.get("surfaces").and_then(|v| v.as_object()) else {
            return vec![StoreChange::Ignored {
                what: "STATE_SNAPSHOT".into(),
            }];
        };
        self.state.turns[at].surfaces.clear();
        for (id, value) in surfaces {
            if let Some(view) = surface_from_json(id, value) {
                self.state.turns[at].surfaces.push(view);
                changes.push(StoreChange::SurfaceChanged {
                    turn: self.state.turns[at].id.clone(),
                    surface: id.clone(),
                });
            }
        }
        changes
    }

    fn patch(&mut self, op: &PatchOp) -> Vec<StoreChange> {
        let Some((id, rest)) = split_pointer(op.path()) else {
            return vec![StoreChange::Ignored {
                what: format!("patch outside /surfaces: {}", op.path()),
            }];
        };
        let at = self.holding(&id);
        let turn_id = self.state.turns[at].id.clone();

        if rest.is_empty() {
            return match op {
                // A `replace` at the surface root creates as well as swaps: the
                // kernel sends one op whether or not this client has seen the
                // surface before, because it does not track what each client
                // knows.
                PatchOp::Replace { value, .. } | PatchOp::Add { value, .. } => {
                    let Some(view) = surface_from_json(&id, value) else {
                        return vec![StoreChange::Ignored {
                            what: format!("unreadable surface at {}", op.path()),
                        }];
                    };
                    let turn = &mut self.state.turns[at];
                    match turn.surfaces.iter_mut().find(|s| s.id == id) {
                        Some(existing) => *existing = view,
                        None => turn.surfaces.push(view),
                    }
                    vec![StoreChange::SurfaceChanged {
                        turn: turn_id,
                        surface: id,
                    }]
                }
                PatchOp::Remove { .. } => {
                    self.state.turns[at].surfaces.retain(|s| s.id != id);
                    vec![StoreChange::SurfaceRemoved {
                        turn: turn_id,
                        surface: id,
                    }]
                }
            };
        }

        // Streamed text (decision 0072): `kind/chunks` on the wire is more of
        // `kind.value` here. Removing the chunks is the kernel making room for
        // a new value, which the `replace` that follows sets.
        let chunk = match (op, rest.as_str()) {
            (PatchOp::Add { value, .. }, "/kind/chunks") => Some(
                value
                    .as_array()
                    .map(|items| items.iter().filter_map(|v| v.as_str()).collect::<String>())
                    .unwrap_or_default(),
            ),
            (PatchOp::Add { value, .. }, "/kind/chunks/-") => {
                Some(value.as_str().unwrap_or_default().to_owned())
            }
            (PatchOp::Remove { .. }, "/kind/chunks") => return Vec::new(),
            _ => None,
        };

        // A write inside a surface. Round-tripping through JSON keeps one
        // implementation of the pointer rules rather than a match arm per field.
        let Some(surface) = self.state.turns[at].surface_mut(&id) else {
            return vec![StoreChange::Ignored {
                what: format!("patch to an unknown surface {id}"),
            }];
        };
        // A tool call's line, changed where it is drawn (`Publisher::tool_note`):
        // a field that may not exist yet, so not the pointer write below.
        if rest == "/note" {
            surface.note = match op {
                PatchOp::Replace { value, .. } | PatchOp::Add { value, .. } => {
                    serde_json::from_value(value.clone()).ok()
                }
                PatchOp::Remove { .. } => None,
            };
            return vec![StoreChange::SurfaceChanged {
                turn: turn_id,
                surface: id,
            }];
        }
        let Ok(mut json) = serde_json::to_value(&*surface) else {
            return vec![StoreChange::Ignored {
                what: format!("unserialisable surface {id}"),
            }];
        };
        let applied = match (op, chunk) {
            (_, Some(text)) => json.pointer_mut("/kind/value").map(|slot| {
                if let serde_json::Value::String(s) = slot {
                    s.push_str(&text);
                } else {
                    *slot = serde_json::Value::String(text);
                }
            }),
            (PatchOp::Replace { value, .. } | PatchOp::Add { value, .. }, None) => {
                json.pointer_mut(&rest).map(|slot| *slot = value.clone())
            }
            (PatchOp::Remove { .. }, None) => json.pointer_mut(&rest).map(|slot| {
                *slot = serde_json::Value::Null;
            }),
        };
        if applied.is_none() {
            return vec![StoreChange::Ignored {
                what: format!("no such field {}", op.path()),
            }];
        }
        match serde_json::from_value::<SurfaceView>(json) {
            Ok(updated) => {
                *surface = updated;
                vec![StoreChange::SurfaceChanged {
                    turn: turn_id,
                    surface: id,
                }]
            }
            Err(_) => vec![StoreChange::Ignored {
                what: format!("patch left surface {id} ill-formed"),
            }],
        }
    }

    fn custom(&mut self, name: &str, value: &serde_json::Value) -> Vec<StoreChange> {
        match name {
            orrery_agui::CONSENT_REQUEST => {
                let Some(prompt) = prompt_from_json(value) else {
                    return vec![StoreChange::Ignored {
                        what: name.to_owned(),
                    }];
                };
                let id = prompt.id.clone();
                let at = self.target();
                self.state.turns[at].prompts.push(prompt);
                vec![StoreChange::PromptRaised { prompt: id }]
            }
            orrery_agui::CONSENT_RESOLVED => {
                let id = value
                    .get("prompt_id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let resolution = Resolution {
                    answer: serde_json::from_value(
                        value
                            .get("answer")
                            .cloned()
                            .unwrap_or(serde_json::Value::Null),
                    )
                    .unwrap_or(orrery_proto::ConsentAnswerKind::Deny),
                    by: value
                        .get("by")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("fallback")
                        .to_owned(),
                };
                let existing = self
                    .state
                    .turns
                    .iter_mut()
                    .flat_map(|t| t.prompts.iter_mut())
                    .find(|p| p.id == id);
                match existing {
                    Some(prompt) => prompt.resolved = Some(resolution),
                    None => {
                        // Replayed as already-resolved: the client never saw the
                        // question, only the answer.
                        let mut prompt = prompt_from_json(value).unwrap_or_else(|| PromptView {
                            id: id.clone(),
                            reason: String::new(),
                            deadline_ms: 0,
                            resolved: None,
                        });
                        prompt.resolved = Some(resolution);
                        let at = self.target();
                        self.state.turns[at].prompts.push(prompt);
                    }
                }
                vec![StoreChange::PromptResolved { prompt: id }]
            }
            orrery_agui::ANIM => {
                match serde_json::from_value::<orrery_proto::AnimDef>(value.clone()) {
                    Ok(def) => match def.validate() {
                        Ok(()) => {
                            let id = def.id.clone();
                            self.state.anims.insert(id.clone(), def);
                            vec![StoreChange::AnimChanged { id }]
                        }
                        Err(why) => vec![StoreChange::Ignored {
                            what: format!("{name}: {why}"),
                        }],
                    },
                    Err(e) => vec![StoreChange::Ignored {
                        what: format!("{name}: {e}"),
                    }],
                }
            }
            orrery_agui::SESSION_CHANGES => {
                match serde_json::from_value::<orrery_proto::SessionChanges>(value.clone()) {
                    Ok(mut set) => {
                        set.files
                            .retain(|f| f.kind != orrery_proto::ChangeKind::Clean);
                        self.state.changes = Some(set);
                        vec![StoreChange::ChangesUpdated]
                    }
                    Err(e) => vec![StoreChange::Ignored {
                        what: format!("{name}: {e}"),
                    }],
                }
            }
            orrery_agui::NOTICE => {
                let field = |k: &str| {
                    value
                        .get(k)
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                vec![StoreChange::Notice {
                    ext: field("ext"),
                    level: field("level"),
                    text: field("text"),
                }]
            }
            orrery_agui::TURN_CANCELLED => {
                let at = self.target();
                self.state.turns[at].cancelled = true;
                vec![StoreChange::TurnSettled {
                    turn: self.state.turns[at].id.clone(),
                }]
            }
            other => vec![StoreChange::Ignored {
                what: other.to_owned(),
            }],
        }
    }
}

/// Split `/surfaces/<id>/rest` into the id and the pointer below it.
fn split_pointer(path: &str) -> Option<(String, String)> {
    let rest = path.strip_prefix("/surfaces/")?;
    let (id, below) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, ""),
    };
    if id.is_empty() {
        return None;
    }
    Some((unescape(id), below.to_owned()))
}

/// RFC 6901 §4, in reverse.
fn unescape(token: &str) -> String {
    token.replace("~1", "/").replace("~0", "~")
}

fn surface_from_json(id: &str, value: &serde_json::Value) -> Option<SurfaceView> {
    let mut value = value.clone();
    if let Some(obj) = value.as_object_mut() {
        obj.insert("id".into(), serde_json::Value::String(id.to_owned()));
        obj.entry("status").or_insert(serde_json::Value::Null);
    }
    serde_json::from_value(value).ok()
}

fn prompt_from_json(value: &serde_json::Value) -> Option<PromptView> {
    let prompt = value.get("prompt")?;
    Some(PromptView {
        id: prompt.get("id")?.as_str()?.to_owned(),
        reason: prompt
            .get("reason")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        deadline_ms: value
            .get("deadline_ms")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        resolved: None,
    })
}

fn outcome_status(outcome: &Outcome) -> Status {
    match outcome {
        Outcome::Ok { .. } | Outcome::Truncated { .. } => Status::Done,
        Outcome::Cancelled { .. } => Status::Cancelled,
        _ => Status::Failed,
    }
}

fn outcome_surface(outcome: &Outcome) -> Option<Surface> {
    match outcome {
        Outcome::Ok { surface, .. } | Outcome::Truncated { surface, .. } => surface.clone(),
        _ => None,
    }
}

/// What a settled call's value says past its output, as the line under it.
/// `sdk-ts`'s store holds the same words.
fn tool_note(name: &str, value: &serde_json::Value) -> Option<ToolNote> {
    let note = |kind: &str, text: String, short: &str| {
        Some(ToolNote {
            kind: kind.to_owned(),
            text,
            short: short.to_owned(),
        })
    };
    if let Some(capped) = value.get("capped") {
        return match capped.get("path").and_then(serde_json::Value::as_str) {
            Some(path) => note(
                "cut",
                format!("cut for the model · {path} · ctrl+o"),
                "cut · in a file",
            ),
            None => note("cut", "cut for the model · ctrl+o".to_owned(), "cut"),
        };
    }
    match name {
        "skill.load" => {
            if value.get("note").is_some() {
                return note("loaded", "already loaded".to_owned(), "already loaded");
            }
            let size = tokens(value.get("text")?.as_str()?);
            note(
                "loaded",
                format!("loaded · {size} tok · ctrl+o"),
                &format!("loaded · {size} tok"),
            )
        }
        "tools.search" => {
            let names: Vec<&str> = value
                .get("tools")?
                .as_array()?
                .iter()
                .filter_map(|t| t.get("name")?.as_str())
                .collect();
            if names.is_empty() {
                return note("found", "nothing found".to_owned(), "nothing found");
            }
            let n = names.len();
            let count = format!("{n} tool{} loaded", if n == 1 { "" } else { "s" });
            note("found", format!("{count} · {}", names.join(" · ")), &count)
        }
        _ => None,
    }
}

/// What an opened call shows when its value holds the person's text under
/// JSON: a skill's body, or what a capped tool with no surface of its own said.
fn body_text<'a>(name: &str, value: &'a serde_json::Value) -> Option<&'a str> {
    if name == "skill.load" || value.get("capped").is_some() {
        return value.get("text")?.as_str();
    }
    None
}

/// `2.2k`, `340`: about four characters a token, in whole tenths so both
/// stores round alike.
fn tokens(text: &str) -> String {
    let n = text.chars().count() / 4;
    if n < 1000 {
        return n.to_string();
    }
    let tenths = (n + 50) / 100;
    format!("{}.{}k", tenths / 10, tenths % 10)
}

/// The part of a pointer under `/ui`, or `None` for any other root.
/// An op under `/nodes/<id>`, applied to that node alone: the whole document through JSON per
/// op made a busy `/ui` cost its size on every patch. `None` for a path outside the nodes.
fn patch_node(doc: &mut UiDoc, op: &PatchOp, rel: &str) -> Option<Result<(), String>> {
    let rest = rel.strip_prefix("/nodes/")?;
    let (raw, inner) = rest.find('/').map_or((rest, ""), |i| rest.split_at(i));
    let id = orrery_proto::NodeId::new(raw.replace("~1", "/").replace("~0", "~"));
    let ill = |e: serde_json::Error| format!("left the document ill-formed: {e}");
    if inner.is_empty() {
        return Some(match op {
            PatchOp::Add { value, .. } | PatchOp::Replace { value, .. } => {
                serde_json::from_value(value.clone())
                    .map(|node| {
                        doc.nodes.insert(id, node);
                    })
                    .map_err(ill)
            }
            PatchOp::Remove { .. } => doc
                .nodes
                .remove(&id)
                .map(drop)
                .ok_or_else(|| format!("no key `{}`", id.as_str())),
        });
    }
    let Some(node) = doc.nodes.get_mut(&id) else {
        return Some(Err(format!("no node `{}`", id.as_str())));
    };
    let patched = serde_json::to_value(&*node)
        .map_err(|e| e.to_string())
        .and_then(|mut json| {
            orrery_agui::apply_patch(&mut json, op, inner)?;
            serde_json::from_value(json).map_err(ill)
        });
    Some(patched.map(|n| *node = n))
}

fn ui_relative(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(orrery_agui::UI_ROOT)?;
    (rest.is_empty() || rest.starts_with('/')).then_some(rest)
}

#[cfg(test)]
mod node_patches {
    use super::*;
    use serde_json::json;

    /// The old route: the whole document through JSON.
    fn whole(doc: &UiDoc, op: &PatchOp, rel: &str) -> Option<UiDoc> {
        let mut json = serde_json::to_value(doc).ok()?;
        orrery_agui::apply_patch(&mut json, op, rel).ok()?;
        serde_json::from_value(json).ok()
    }

    /// Patched one node at a time, the document ends as the whole-document route left it,
    /// and what that route refused is refused too.
    #[test]
    fn a_node_patch_matches_the_whole_document_route() {
        let start: UiDoc = serde_json::from_value(json!({
            "root": "t",
            "nodes": { "t": { "type": "thread", "children": ["a"] }, "a": { "type": "thread" } }
        }))
        .expect("a document");
        let ops = [
            PatchOp::Add {
                path: "/nodes/b".into(),
                value: json!({ "type": "thread" }),
            },
            PatchOp::Add {
                path: "/nodes/t/children/-".into(),
                value: json!("b"),
            },
            PatchOp::Replace {
                path: "/nodes/a/children".into(),
                value: json!(["b"]),
            },
            PatchOp::Remove {
                path: "/nodes/t/children/0".into(),
            },
            PatchOp::Remove {
                path: "/nodes/a".into(),
            },
            PatchOp::Remove {
                path: "/nodes/gone".into(),
            },
            PatchOp::Add {
                path: "/nodes/gone/children/-".into(),
                value: json!("b"),
            },
            PatchOp::Replace {
                path: "/nodes/b/type".into(),
                value: json!("not-a-kind"),
            },
            PatchOp::Add {
                path: "/nodes/c".into(),
                value: json!({ "type": "not-a-kind" }),
            },
        ];
        let mut doc = start;
        for op in &ops {
            let expected = whole(&doc, op, op.path());
            let done = patch_node(&mut doc, op, op.path()).expect("a node path");
            match expected {
                Some(e) => assert_eq!((done, &doc), (Ok(()), &e), "{op:?}"),
                None => assert!(done.is_err(), "{op:?} should be refused"),
            }
        }
        assert!(patch_node(&mut doc, &ops[0], "/turns/x").is_none());
    }
}

#[cfg(test)]
mod tool_notes {
    use super::*;

    #[test]
    fn a_skills_size_reads_in_tenths_of_a_thousand() {
        assert_eq!(tokens(&"x".repeat(1_360)), "340");
        assert_eq!(tokens(&"x".repeat(8_800)), "2.2k");
        assert_eq!(tokens(&"x".repeat(8_999)), "2.2k");
    }

    #[test]
    fn a_cut_with_no_file_says_so() {
        let note = tool_note(
            "builtin.read",
            &serde_json::json!({ "text": "t", "capped": { "tokens": 9, "cap": 2, "path": null } }),
        )
        .expect("a note");
        assert_eq!(note.short, "cut");
    }

    #[test]
    fn any_other_value_has_no_note() {
        assert_eq!(
            tool_note("builtin.read", &serde_json::json!({ "text": "t" })),
            None
        );
    }
}
