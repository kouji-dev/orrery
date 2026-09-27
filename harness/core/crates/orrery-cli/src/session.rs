//! The kernel as a server: a `Harness`, a [`Hub`], and the two wrappers that
//! turn a running turn into events.
//!
//! # Why wrappers and not a hook
//!
//! `orrery run` has to emit AG-UI events *while* the turn runs, and the kernel
//! does not publish an event stream — it returns a [`orrery_proto::RunStop`] and writes
//! rows. Rather than reach inside it, this module wraps the two collaborators
//! the turn already talks to:
//!
//! - the **provider**, where the model's text arrives as it is generated
//!   ([`Narrating`]), and
//! - the **session store**, where every settled tool call is appended
//!   ([`Recording`]).
//!
//! Both are ordinary `Arc<dyn …>` values handed to
//! [`ResolvedConfig`](orrery_harness::ResolvedConfig), so nothing in `core/`
//! changed shape to make the CLI work, and an embedder that wants its own
//! stream does exactly this.
//!
//! # The run id is the CLI's, not the kernel's
//!
//! `Kernel::run_turn` mints a `TurnId` it never hands out. The id in
//! `RUN_STARTED` / `RUN_FINISHED` is therefore minted here, at submit, and is
//! stable for the whole turn. Everything downstream — the `SurfaceStore`, both
//! renderers — keys off that one id, so the stream is internally consistent;
//! it is simply not the same number the session database stores.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md`

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use orrery_harness::{Harness, ProviderChoice, ResolvedConfig, StoreChoice};
use orrery_kernel::KernelConfig;
use orrery_proto::{
    BranchId, Event, Outcome, Seq, SessionId, Surface, SurfaceId, SurfaceKind, SurfacePatch,
    TokenBudget, TurnId, Usage,
};
use orrery_provider::{
    Capabilities, ModelEvent, ModelList, ModelRequest, Provider, ProviderAuth, ProviderError,
    TokenCounter,
};
use orrery_session::{
    BranchLease, BranchOutcome, CompactResult, Materialised, NewTurn, SessionError, SessionHandle,
    SessionStore, SessionSummary, StoredEvent, TokenCounter as SessionTokenCounter, TurnKind,
    TurnRow,
};
use orrery_transport::Hub;
use tokio_util::sync::CancellationToken;

/// What a turn emitted, and how it ended.
#[derive(Debug)]
pub struct Completed {
    /// How the run ended (decision 0008).
    pub stop: orrery_proto::RunStop,
    /// Every tool outcome the turn settled, in order.
    pub tools: Vec<Outcome>,
}

/// The dock node the agents panel is.
pub const AGENTS: &str = "agents";

/// Everything a turn publishes, in one place.
///
/// Shared by the provider wrapper, the store wrapper and the command that
/// submitted the turn, because all three are describing one stream.
pub struct Publisher {
    hub: Hub,
    seq: AtomicU64,
    state: std::sync::Mutex<Live>,
    /// Turns the name a model called a tool by into the tool it means.
    resolve: std::sync::OnceLock<Resolver>,
    /// The screen, once the host has declared one (decision 0002). A run with
    /// nobody drawing — `run -p` — never declares it, and every UI call is a
    /// no-op then.
    view: std::sync::Mutex<Option<crate::view::View>>,
}

/// A model's name for a tool, to the tool: the registry's own resolution.
pub type Resolver = Arc<dyn Fn(&str) -> Option<orrery_proto::ToolRef> + Send + Sync>;

#[derive(Default)]
struct Live {
    /// The surface the assistant's prose is streaming into, if any is open.
    surface: Option<SurfaceId>,
    /// Every tool outcome this turn has settled.
    tools: Vec<Outcome>,
    /// What went wrong in this turn, if anything did: it ends as `error`.
    failed: Option<String>,
    /// The turn running now, which reasoning is published under.
    turn: Option<TurnId>,
    /// Whether reasoning is streaming right now (decision 0005).
    thinking: bool,
    /// When the turn began, on the hub's clock: its outcome line says how
    /// long it took (decision 0007).
    started_ms: u64,
    /// What each sub-agent is doing, as its stream says.
    agent_steps: std::collections::HashMap<String, String>,
    /// When each sub-agent first showed in the panel, on the host's clock.
    agent_started: std::collections::HashMap<String, u64>,
    /// The line under the panel's rows while agents close (decision 0014
    /// §6): `closing 3 agents… esc again to force`.
    agents_note: Option<String>,
    /// The agents as last drawn, so a note redraws them.
    agents_seen: Vec<orrery_proto::AgentInfo>,
}

impl std::fmt::Debug for Publisher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Publisher")
            .field("seq", &self.seq.load(Ordering::SeqCst))
            .finish_non_exhaustive()
    }
}

impl Publisher {
    /// A publisher over one session's hub.
    #[must_use]
    pub fn new(hub: Hub) -> Self {
        Self {
            hub,
            seq: AtomicU64::new(0),
            state: std::sync::Mutex::new(Live::default()),
            resolve: std::sync::OnceLock::new(),
            view: std::sync::Mutex::new(None),
        }
    }

    /// The hub every client subscribes to.
    #[must_use]
    pub fn hub(&self) -> &Hub {
        &self.hub
    }

    fn next(&self) -> Seq {
        Seq(self.seq.fetch_add(1, Ordering::SeqCst) + 1)
    }

    fn publish(&self, event: Event) {
        self.hub.publish(&event);
    }

    /// Whether a screen is declared: a person's client draws the document;
    /// a script down a pipe has none, and is asked with surfaces.
    pub fn declared(&self) -> bool {
        self.view.lock().expect("view").is_some()
    }

    /// Declare the screen: the whole document goes out as a snapshot, and
    /// every change after it as ops.
    pub fn declare(&self, view: crate::view::View) {
        let doc = view.doc().clone();
        *self.view.lock().expect("view") = Some(view);
        self.publish(Event::UiSnapshot {
            seq: self.next(),
            doc,
        });
    }

    /// Change the screen, if one is declared; nothing goes out when nothing
    /// changed.
    fn ui(&self, change: impl FnOnce(&mut crate::view::View) -> Vec<orrery_proto::UiOp>) {
        let ops = match self.view.lock().expect("view").as_mut() {
            Some(view) => change(view),
            None => return,
        };
        if !ops.is_empty() {
            self.publish(Event::Ui {
                seq: self.next(),
                ops,
            });
        }
    }

    /// What the agent is doing, in the design's words.
    pub fn ui_status(&self, state: orrery_proto::AgentState, title: &str, detail: Option<&str>) {
        let now = self.hub.clock().now_ms();
        self.ui(|v| v.status(state, title, detail, now));
    }

    /// The model the banner names.
    pub fn ui_model(&self, model: Option<String>) {
        self.ui(|v| v.model(model));
    }

    /// What the input box is for right now.
    pub fn ui_input(&self, mode: orrery_proto::InputMode, placeholder: &str) {
        self.ui(|v| v.input(mode, placeholder));
    }

    /// What the input box is for, what is being typed into it and what to
    /// do (decision 0004): `label` is drawn in the box before the value,
    /// `hint` under it.
    pub fn ui_input_labelled(
        &self,
        mode: orrery_proto::InputMode,
        placeholder: &str,
        label: Option<&str>,
        hint: Option<&str>,
    ) {
        self.ui(|v| v.input_labelled(mode, placeholder, label, hint));
    }

    /// The input box, back to taking a message.
    pub fn ui_input_prompt(&self) {
        self.ui(crate::view::View::input_prompt);
    }

    /// Put a node in the thread.
    pub fn ui_notice(&self, node: &str, value: orrery_proto::Node) {
        self.ui(|v| v.notice(node, value));
    }

    /// Put an element in a region: the overlay, the dock (decision 0007).
    pub fn ui_put(&self, region: &str, node: &str, value: orrery_proto::Node) {
        self.ui(|v| v.put(region, node, value));
    }

    /// Take an element out of a region.
    pub fn ui_take(&self, region: &str, node: &str) {
        self.ui(|v| v.take(region, node));
    }

    /// Take a node out of the thread.
    pub fn ui_drop(&self, node: &str) {
        self.ui(|v| v.drop_notice(node));
    }

    /// The line a turn was started by.
    pub fn ui_echo(&self, turn: TurnId, line: &str) {
        // The first line typed — a prompt or a command — closes the welcome
        // under the banner (element L2·28): its suggestions and tips are for
        // an empty session only.
        self.ui(|v| {
            let mut ops = v.drop_notice(crate::view::WELCOME);
            ops.extend(v.echo(&turn.to_string(), line));
            ops
        });
    }

    /// A key a client watches changed (decision 0016): every client of the
    /// session gets it, and the one that made watch `watch` acts on it.
    pub fn state_changed(&self, watch: u64, ext: &str, key: &str, value: serde_json::Value) {
        self.publish(Event::StateChanged {
            seq: self.next(),
            watch,
            ext: ext.to_owned(),
            key: key.to_owned(),
            value,
        });
    }

    /// The session turns go to changed: the banner names it (decision 0019).
    pub fn ui_session(&self, session: String) {
        self.ui(|v| v.session(session));
    }

    /// Say that input typed while this run works joins it (decision 0008).
    pub fn ui_steerable(&self, turn: TurnId) {
        self.ui(|v| v.steerable(&turn.to_string()));
    }

    /// A turn began.
    pub fn turn_started(&self, turn: TurnId) {
        let mut live = self.state.lock().expect("publisher");
        live.surface = None;
        live.tools.clear();
        live.failed = None;
        live.turn = Some(turn);
        live.thinking = false;
        live.started_ms = self.hub.clock().now_ms();
        drop(live);
        self.publish(Event::TurnStarted {
            seq: self.next(),
            turn,
        });
        self.ui_status(
            orrery_proto::AgentState::Thinking,
            "thinking",
            Some("esc to interrupt"),
        );
    }

    /// A run of the model's reasoning (decision 0005): streamed, and folded
    /// by every client until a person opens it.
    pub fn thinking(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut live = self.state.lock().expect("publisher");
        let Some(turn) = live.turn else { return };
        live.thinking = true;
        drop(live);
        self.publish(Event::Reasoning {
            seq: self.next(),
            turn,
            text: text.to_owned(),
            at_ms: self.hub.clock().now_ms(),
        });
    }

    /// The reasoning in progress, if any, is over: the answer, a tool call or
    /// the end of the turn came next.
    fn thinking_done(&self) {
        let mut live = self.state.lock().expect("publisher");
        if !std::mem::take(&mut live.thinking) {
            return;
        }
        let Some(turn) = live.turn else { return };
        drop(live);
        self.publish(Event::ReasoningEnd {
            seq: self.next(),
            turn,
            at_ms: self.hub.clock().now_ms(),
        });
    }

    /// The turn was stopped rather than finished (decision 0005): every
    /// client marks the partial answer interrupted.
    pub fn cancelled(&self, turn: TurnId, reason: orrery_proto::CancelReason) {
        self.thinking_done();
        self.publish(Event::TurnCancelled {
            seq: self.next(),
            turn,
            reason,
        });
    }

    /// A run of assistant prose, as the provider produced it.
    pub fn text(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.thinking_done();
        let open = self.state.lock().expect("publisher").surface;
        let patch = match open {
            Some(id) => SurfacePatch::Append {
                id,
                text: text.to_owned(),
            },
            None => {
                let id = SurfaceId::new();
                self.state.lock().expect("publisher").surface = Some(id);
                SurfacePatch::Replace {
                    id,
                    value: Surface::new(SurfaceKind::Markdown {
                        value: text.to_owned(),
                        complete: false,
                    }),
                }
            }
        };
        self.publish(Event::Delta {
            seq: self.next(),
            surface: patch_id(&patch),
            patch,
        });
    }

    /// How a model's tool names are resolved, once the registry exists.
    pub fn resolve_with(&self, resolver: Resolver) {
        let _ = self.resolve.set(resolver);
    }

    /// The model asked for a tool.
    ///
    /// Models call tools by the short name they were offered — `read`,
    /// `echo` — so the name is resolved the way the kernel will resolve it.
    /// This used to require `<ext>.<name>` and **return** on anything else,
    /// which was every real call: no `tool.started` went out, so a client
    /// never saw a tool run, only its result arriving from nowhere.
    pub fn tool_started(&self, call: orrery_proto::CallId, name: &str) {
        self.thinking_done();
        let resolved = name
            .parse()
            .ok()
            .or_else(|| self.resolve.get().and_then(|resolve| resolve(name)));
        // An unresolvable name is still a real call the person should see; it
        // settles as `no-such-tool`, and `tool.settled` carries that.
        let r#ref = match resolved {
            Some(r#ref) => r#ref,
            None => match orrery_proto::ExtId::new("unknown") {
                Ok(ext) => orrery_proto::ToolRef {
                    ext,
                    name: name.to_owned(),
                },
                Err(_) => return,
            },
        };
        let title = format!("running  {}", r#ref.name);
        self.publish(Event::ToolStarted {
            seq: self.next(),
            call,
            r#ref,
        });
        self.ui_status(
            orrery_proto::AgentState::Executing,
            &title,
            Some("esc to interrupt"),
        );
    }

    /// A fragment of a tool call's arguments, as the model produced it.
    ///
    /// Published as a patch on the surface **whose id is the call's id**, which
    /// is what `orrery-agui` encodes as `TOOL_CALL_ARGS`. Our frames have no
    /// argument event of their own; the call's surface is where its arguments
    /// belong anyway, so nothing had to be invented to carry them.
    pub fn tool_args(&self, call: orrery_proto::CallId, fragment: &str) {
        if fragment.is_empty() {
            return;
        }
        let id = SurfaceId::from_uuid(*call.as_uuid());
        self.publish(Event::Delta {
            seq: self.next(),
            surface: id,
            patch: SurfacePatch::Append {
                id,
                text: fragment.to_owned(),
            },
        });
    }

    /// A surface something described, as the frame that carries it.
    ///
    /// Live, this arrives through [`SurfacePatches`](orrery_harness::SurfacePatches):
    /// the extension described it, the kernel-side differ turned it into a
    /// patch. `replay` calls this directly, off the stored outcome, so a
    /// replayed session emits the same frames the live one did — the whole
    /// point of "turns are the record; frames are a view of it" is that the
    /// view is reproducible.
    pub fn surface(&self, value: Surface) {
        let id = value.id.unwrap_or_default();
        self.publish(Event::Delta {
            seq: self.next(),
            surface: id,
            patch: SurfacePatch::Replace { id, value },
        });
    }

    /// A tool call settled.
    pub fn tool_settled(&self, call: orrery_proto::CallId, outcome: Outcome) {
        self.state
            .lock()
            .expect("publisher")
            .tools
            .push(outcome.clone());
        self.publish(Event::ToolSettled {
            seq: self.next(),
            call,
            outcome,
        });
        self.ui_status(
            orrery_proto::AgentState::Thinking,
            "thinking",
            Some("esc to interrupt"),
        );
    }

    /// Close the message being written, if any: what the model says next
    /// starts a new one. A new pass does this, and so does input joining the
    /// run — the answer to a steer is not the tail of the answer before it.
    pub fn close_message(&self) {
        let open = self.state.lock().expect("publisher").surface.take();
        if let Some(id) = open {
            self.publish(Event::Delta {
                seq: self.next(),
                surface: id,
                patch: SurfacePatch::Set {
                    id,
                    path: vec!["complete".to_owned()],
                    value: serde_json::Value::Bool(true),
                },
            });
        }
    }

    /// The turn is over. Closes any open message first, so no client is left
    /// holding an unterminated one.
    pub fn turn_settled(&self, turn: TurnId, usage: Usage) -> Vec<Outcome> {
        self.thinking_done();
        let mut live = self.state.lock().expect("publisher");
        let open = live.surface.take();
        let tools = live.tools.clone();
        let failed = live.failed.take();
        let took = self.hub.clock().now_ms().saturating_sub(live.started_ms);
        drop(live);
        let calls = u32::try_from(tools.len()).unwrap_or(u32::MAX);
        self.ui(|v| v.settled(&turn.to_string(), took, calls, usage.total_tokens(), usage.micro_usd));
        if let Some(id) = open {
            let patch = SurfacePatch::Set {
                id,
                path: vec!["complete".to_owned()],
                value: serde_json::Value::Bool(true),
            };
            self.publish(Event::Delta {
                seq: self.next(),
                surface: id,
                patch,
            });
        }
        self.publish(Event::TurnSettled {
            seq: self.next(),
            turn,
            usage,
        });
        match failed {
            Some(why) => self.ui_status(orrery_proto::AgentState::Error, "error", Some(&why)),
            None => self.ui_status(orrery_proto::AgentState::Done, "done", None),
        }
        self.ui_input_prompt();
        tools
    }

    /// What a sub-agent is doing right now, for the agents panel.
    pub fn agent_step(&self, agent: &str, step: &str) {
        self.state
            .lock()
            .expect("publisher")
            .agent_steps
            .insert(agent.to_owned(), step.to_owned());
    }

    /// The agents panel (the design's `agents` element, L2·14) in the dock,
    /// while the run has sub-agents; gone when it has none.
    pub fn ui_agents(&self, agents: &[orrery_proto::AgentInfo]) {
        let now = self.hub.clock().now_ms();
        let (rows, note): (Vec<serde_json::Value>, Option<String>) = {
            let mut live = self.state.lock().expect("publisher");
            live.agents_seen = agents.to_vec();
            let mut rows = Vec::new();
            for a in agents.iter().filter(|a| a.parent.is_some()) {
                let started = *live.agent_started.entry(a.id.clone()).or_insert(now);
                let (state, step) = match &a.status {
                    orrery_proto::AgentStatus::Busy { task } => (
                        "running",
                        live.agent_steps.get(&a.id).cloned().unwrap_or_else(|| task.clone()),
                    ),
                    orrery_proto::AgentStatus::Waiting { on, why } => {
                        ("running", format!("waiting on {} ({why})", on.join(", ")))
                    }
                    orrery_proto::AgentStatus::Idle => ("done", "idle".to_owned()),
                    orrery_proto::AgentStatus::Parked => ("done", "parked".to_owned()),
                    orrery_proto::AgentStatus::Stopped { reason } => match reason.as_str() {
                        "completed" => ("done", "done".to_owned()),
                        "cancelled" => ("stopped", "stopped".to_owned()),
                        other => ("error", other.to_owned()),
                    },
                    _ => ("running", String::new()),
                };
                let secs = now.saturating_sub(started) / 1000;
                // Lineage (decision 0014): who created it, when not the main
                // agent — every agent's creator is visible, whatever the shape.
                let step = match a.parent.as_deref() {
                    Some(creator) if creator != "main" => format!("by {creator} · {step}"),
                    _ => step,
                };
                rows.push(serde_json::json!({
                    "name": a.id,
                    "state": state,
                    "step": step,
                    "tokens": "—",
                    "elapsed": format!("{secs}s"),
                }));
            }
            if rows.is_empty() {
                live.agent_started.clear();
                live.agent_steps.clear();
                live.agents_note = None;
            }
            (rows, live.agents_note.clone())
        };
        if rows.is_empty() {
            self.ui(|v| v.take(crate::view::DOCK, AGENTS));
        } else {
            let mut props = serde_json::json!({ "items": rows });
            if let Some(note) = note {
                props["note"] = serde_json::json!([note, true]);
            }
            let node = orrery_proto::Node::new(orrery_proto::NodeKind::Element {
                el: "agents".to_owned(),
                props,
            });
            self.ui(|v| v.put(crate::view::DOCK, AGENTS, node));
        }
    }

    /// The line under the agents panel while agents close, or none
    /// (decision 0014 §6): the panel redraws with it.
    pub fn ui_agents_note(&self, note: Option<String>) {
        let agents = {
            let mut live = self.state.lock().expect("publisher");
            if live.agents_note == note {
                return;
            }
            live.agents_note = note;
            live.agents_seen.clone()
        };
        self.ui_agents(&agents);
    }

    /// Input that joined the run in flight (decision 0008): drawn inside
    /// the turn where it arrived, as `↳ steer: …` or `⎿ queued: …`.
    pub fn run_input(&self, text: &str, target: orrery_proto::SendTarget) {
        self.close_message();
        let word = match target {
            orrery_proto::SendTarget::Queue => "queued",
            _ => "steer",
        };
        let mut surface = Surface::new(SurfaceKind::Custom {
            kind: "orrery.steer".to_owned(),
            payload: serde_json::json!({ "text": text, "target": target }),
            fallback: Box::new(Surface::new(SurfaceKind::Text {
                value: format!("{word}: {text}"),
                style: Some(orrery_proto::TextStyle::Muted),
            })),
        });
        surface.id = Some(SurfaceId::new());
        surface.status = Some(orrery_proto::Status::Done);
        self.surface(surface);
    }

    /// A line of text on the run, told rather than asked: muted, done.
    pub fn note(&self, text: &str) {
        let mut surface = Surface::new(SurfaceKind::Text {
            value: text.to_owned(),
            style: Some(orrery_proto::TextStyle::Muted),
        });
        surface.id = Some(SurfaceId::new());
        surface.status = Some(orrery_proto::Status::Done);
        self.surface(surface);
    }

    /// Something went wrong, at whatever scope.
    pub fn error(&self, code: &str, message: &str, retryable: bool) {
        self.state.lock().expect("publisher").failed = Some(message.to_owned());
        self.publish(Event::Error {
            seq: self.next(),
            scope: orrery_proto::ErrorScope::Turn,
            detail: orrery_proto::ErrorDetail {
                code: code.to_owned(),
                message: message.to_owned(),
                retryable,
                data: None,
            },
        });
    }
}

/// **A surface the kernel produced, reaching the client.**
///
/// Everything else this publisher mints, it mints itself: assistant prose, a
/// tool call's streaming arguments. This is the one that comes from somewhere
/// else — an extension called `ctx.ui.*`, the kernel-side differ in
/// `orrery-harness` turned it into a patch, and the patch arrives here already
/// diffed. The publisher's only job is to give it a `seq` and put it on the hub.
impl orrery_harness::SurfacePatches for Publisher {
    fn patch(&self, surface: SurfaceId, patch: SurfacePatch) {
        self.publish(Event::Delta {
            seq: self.next(),
            surface,
            patch,
        });
    }
}

fn patch_id(patch: &SurfacePatch) -> SurfaceId {
    match patch {
        SurfacePatch::Replace { id, .. }
        | SurfacePatch::Append { id, .. }
        | SurfacePatch::Set { id, .. }
        | SurfacePatch::Remove { id } => *id,
        _ => SurfaceId::new(),
    }
}

/// A provider that narrates what it streams.
///
/// Wraps another provider and republishes its text as surface patches. It
/// changes nothing about the stream itself: every event is passed through
/// untouched, in order, which is what keeps this a renderer concern and not a
/// second model path.
struct Narrating {
    inner: Arc<dyn Provider>,
    publisher: Arc<Publisher>,
}

impl Provider for Narrating {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn capabilities(&self) -> &Capabilities {
        self.inner.capabilities()
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let publisher = self.publisher.clone();
        // A sub-agent's stream is not the main agent's message: the agents
        // panel shows what it is doing, and its answer reaches the main agent
        // as a report (decision 0008).
        if let Some(agent) = orrery_kernel::current_agent().filter(|a| a != "main") {
            let publisher = publisher.clone();
            return self
                .inner
                .stream(req, cancel)
                .map(move |item| {
                    match &item {
                        // Its calls reach the thread as folded lines, like the
                        // main agent's: one line each, the output only when
                        // opened (decision 0024). Its text does not.
                        Ok(ModelEvent::ToolUseStart { call, name }) => {
                            publisher.agent_step(&agent, &format!("running {name}"));
                            publisher.tool_started(*call, name);
                        }
                        Ok(ModelEvent::ToolUseDelta { call, json_fragment }) => {
                            publisher.tool_args(*call, json_fragment);
                        }
                        _ => {}
                    }
                    item
                })
                .boxed();
        }
        // Each pass is its own message.
        publisher.close_message();
        // A leading `<think>` block is reasoning, not answer (decision 0005);
        // split here so the answer published is the answer the kernel keeps.
        orrery_kernel::split_inline_thinking(self.inner.stream(req, cancel))
            .map(move |item| {
                if let Ok(event) = &item {
                    match event {
                        ModelEvent::TextDelta { text } => publisher.text(text),
                        ModelEvent::ThinkingDelta { text } => publisher.thinking(text),
                        ModelEvent::ToolUseStart { call, name } => {
                            publisher.tool_started(*call, name);
                        }
                        ModelEvent::ToolUseDelta {
                            call,
                            json_fragment,
                        } => publisher.tool_args(*call, json_fragment),
                        _ => {}
                    }
                }
                item
            })
            .boxed()
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        self.inner.counter()
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        self.inner.auth()
    }

    fn models(&self) -> ModelList {
        self.inner.models()
    }
}

/// The provider slot an interactive session can re-point.
///
/// # Why a slot
///
/// The kernel holds one `Arc<dyn Provider>` for its whole life, and an
/// interactive session outlives any one choice of model: `/model` switches,
/// and the conversation carries on with its history. So the kernel is handed
/// this, and this is what changes.
///
/// It may also be **empty**. Bare `orrery` with nothing set up opens the
/// client anyway, so a person can set something up from inside it; a turn
/// submitted before they do is refused the way a signed-out provider's is,
/// with words that say what to type.
///
/// # Why interned
///
/// `Provider::id` and `Provider::capabilities` return borrows, and a borrow
/// cannot outlive the lock around a swappable value. Each distinct id and
/// capability set is leaked once and reused, so the leak is bounded by how
/// many different providers a process ever switches to: a handful.
pub struct Switchable {
    slot: std::sync::RwLock<Option<Arc<dyn Provider>>>,
}

/// What an empty slot reports as its id.
pub const NO_PROVIDER: &str = "none";

/// What an empty slot says when a turn is submitted to it.
pub const NO_MODEL: &str =
    "no model is set up. Type /providers to set one up, or /model to pick a model";

impl Switchable {
    /// A slot holding `provider`, or nothing.
    #[must_use]
    pub fn new(provider: Option<Arc<dyn Provider>>) -> Self {
        Self {
            slot: std::sync::RwLock::new(provider),
        }
    }

    /// Point it somewhere else, from the next turn on.
    pub fn set(&self, provider: Arc<dyn Provider>) {
        *self
            .slot
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(provider);
    }

    /// Whether anything is in it.
    #[must_use]
    pub fn is_set(&self) -> bool {
        self.current().is_some()
    }

    fn current(&self) -> Option<Arc<dyn Provider>> {
        self.slot
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

fn intern_str(value: &str) -> &'static str {
    static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(hit) = seen.iter().find(|s| **s == value) {
        return hit;
    }
    let leaked: &'static str = Box::leak(value.to_owned().into_boxed_str());
    seen.push(leaked);
    leaked
}

fn intern_caps(value: Capabilities) -> &'static Capabilities {
    static SEEN: std::sync::Mutex<Vec<&'static Capabilities>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(hit) = seen.iter().find(|c| ***c == value) {
        return hit;
    }
    let leaked: &'static Capabilities = Box::leak(Box::new(value));
    seen.push(leaked);
    leaked
}

/// What an empty slot claims to be able to do. Nothing is ever sent to it.
const NO_CAPABILITIES: Capabilities = Capabilities {
    tools: true,
    images: false,
    cache: false,
    max_context: 8_192,
    max_output: 4_096,
};

impl Provider for Switchable {
    fn id(&self) -> &str {
        self.current().map_or(NO_PROVIDER, |p| intern_str(p.id()))
    }

    fn capabilities(&self) -> &Capabilities {
        self.current()
            .map_or(&NO_CAPABILITIES, |p| intern_caps(*p.capabilities()))
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        match self.current() {
            Some(p) => p.stream(req, cancel),
            None => futures_util::stream::once(async {
                Err(ProviderError::BadRequest(NO_MODEL.to_owned()))
            })
            .boxed(),
        }
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        match self.current() {
            Some(p) => p.counter(),
            None => Arc::new(orrery_provider::HeuristicCounter::new()),
        }
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        match self.current() {
            Some(p) => p.auth(),
            None => Arc::new(NoModel),
        }
    }

    fn models(&self) -> ModelList {
        match self.current() {
            Some(p) => p.models(),
            None => Box::pin(async { Ok(None) }),
        }
    }
}

/// The login an empty slot reports: not signed out, just nothing to sign in to.
///
/// The kernel asks every provider's auth state before a turn, so this is where
/// "there is no model" becomes a refusal with words in it, through the same
/// path a signed-out provider's does.
struct NoModel;

#[async_trait]
impl ProviderAuth for NoModel {
    fn methods(&self) -> &[orrery_provider::AuthMethod] {
        &[]
    }

    async fn state(&self) -> Result<orrery_provider::AuthState, ProviderError> {
        Ok(orrery_provider::AuthState::NeedsLogin {
            reason: NO_MODEL.to_owned(),
        })
    }

    async fn login(
        &self,
        _ctx: &dyn orrery_provider::AuthCtx,
    ) -> Result<orrery_provider::AuthState, ProviderError> {
        Err(ProviderError::Auth(NO_MODEL.to_owned()))
    }

    async fn refresh(&self) -> Result<orrery_provider::AuthState, ProviderError> {
        self.state().await
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        Ok(())
    }
}

/// What a ceiling means, in words that say what to do.
fn stopped_by(kind: orrery_proto::BudgetKind) -> String {
    match kind {
        orrery_proto::BudgetKind::Tokens => "the conversation no longer fits the model's context window. /new starts a fresh one; a provider that takes `contextLength` in its [providers.<id>] table can be given a bigger window".to_owned(),
        orrery_proto::BudgetKind::Turns => "the turn reached its limit of model passes (budget.maxTurns). Ask again to carry on".to_owned(),
        orrery_proto::BudgetKind::WallClock => "the turn ran past its time limit (budget.wallClockMs)".to_owned(),
        orrery_proto::BudgetKind::Usd => "the turn reached its spending limit (budget.maxUsd)".to_owned(),
        other => format!("the turn reached a limit: {other:?}"),
    }
}

/// Where a session's audit stream lives under the state directory.
///
/// One file per session, named by the session id. That is what makes
/// `orrery ledger --session <id>` a file open rather than a scan-and-filter,
/// and it is the only reason the CLI knows which decisions belong to which run
/// — the events themselves carry no session, on purpose: the audit schema is
/// about *what was decided*, and threading a session id through every variant
/// would be a second identity for something the file name already says.
#[must_use]
pub fn audit_dir(state_dir: &std::path::Path) -> PathBuf {
    state_dir.join("audit")
}

/// The audit sink a run writes through.
///
/// # Why it buffers
///
/// The file is named after the session, and the session does not exist until
/// the store creates it — which happens *inside* `Harness::build`, after the
/// sink has already been handed to it. So the sink starts closed, keeps what it
/// is given, and opens the moment [`Recording::create`] tells it which session
/// this is. Nothing is lost, and nothing had to be re-ordered in the facade to
/// make an operator surface possible.
#[derive(Debug)]
struct SessionAudit {
    dir: PathBuf,
    state: std::sync::Mutex<AuditState>,
}

#[derive(Debug)]
enum AuditState {
    /// Before the session id is known: hold on to the events.
    Waiting(Vec<orrery_audit::AuditEvent>),
    /// After it is: a real file.
    Open(orrery_audit::FileSink),
    /// The file would not open. A session must not die because a disk is full,
    /// so this drops records and says so once, on stderr.
    Closed,
}

impl SessionAudit {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            state: std::sync::Mutex::new(AuditState::Waiting(Vec::new())),
        }
    }

    /// The session exists now. Open its file and flush what was held.
    fn bind(&self, session: SessionId) {
        let mut state = self.state.lock().expect("audit");
        let AuditState::Waiting(held) = std::mem::replace(&mut *state, AuditState::Closed) else {
            return;
        };
        match orrery_audit::FileSink::open(self.dir.join(format!("{session}.jsonl"))) {
            Ok(sink) => {
                use orrery_audit::AuditSink as _;
                for event in held {
                    sink.append(event);
                }
                *state = AuditState::Open(sink);
            }
            Err(e) => eprintln!("orrery: not recording the audit stream: {e}"),
        }
    }
}

impl orrery_audit::AuditSink for SessionAudit {
    fn append(&self, event: orrery_audit::AuditEvent) {
        let mut state = self.state.lock().expect("audit");
        match &mut *state {
            AuditState::Waiting(held) => held.push(event),
            AuditState::Open(sink) => orrery_audit::AuditSink::append(sink, event),
            AuditState::Closed => {}
        }
    }
}

/// A session store that reports every tool call it is asked to record.
///
/// Every other method delegates. `append` is the one that matters: a
/// [`TurnKind::ToolResult`] row is a call that has settled, which is exactly
/// `tool.settled` on the wire.
struct Recording {
    inner: Arc<dyn SessionStore>,
    publisher: Arc<Publisher>,
    audit: Arc<SessionAudit>,
}

#[async_trait]
impl SessionStore for Recording {
    async fn create(&self, workspace: &str, profile: &str) -> Result<SessionId, SessionError> {
        let session = self.inner.create(workspace, profile).await?;
        // The one place the session id is known early enough to name a file
        // after it. See [`SessionAudit`].
        self.audit.bind(session);
        Ok(session)
    }

    async fn open(&self, session: SessionId) -> Result<SessionHandle, SessionError> {
        self.inner.open(session).await
    }

    async fn list_sessions(&self) -> Result<Vec<SessionSummary>, SessionError> {
        self.inner.list_sessions().await
    }

    async fn lease(&self, branch: BranchId) -> Result<BranchLease, SessionError> {
        self.inner.lease(branch).await
    }

    async fn delete(&self, session: SessionId) -> Result<(), SessionError> {
        self.inner.delete(session).await
    }

    /// Delegated like the rest. `orrery replay` reads here, so a wrapper that
    /// did not pass this through would make a recorded session unreplayable.
    async fn turns(&self, branch: BranchId) -> Result<Vec<TurnRow>, SessionError> {
        self.inner.turns(branch).await
    }

    async fn append(&self, lease: &BranchLease, turn: NewTurn) -> Result<TurnId, SessionError> {
        // Every agent's call settles in the thread: a folded line whose
        // output opens on demand (decision 0024).
        if let TurnKind::ToolResult { call, outcome, .. } = &turn.kind {
            self.publisher.tool_settled(*call, outcome.clone());
        }
        self.inner.append(lease, turn).await
    }

    async fn branch(&self, from: TurnId, label: &str) -> Result<BranchId, SessionError> {
        self.inner.branch(from, label).await
    }

    async fn fresh_branch(&self, session: SessionId, label: &str) -> Result<BranchId, SessionError> {
        self.inner.fresh_branch(session, label).await
    }

    async fn close_branch(
        &self,
        lease: BranchLease,
        outcome: BranchOutcome,
    ) -> Result<(), SessionError> {
        self.inner.close_branch(lease, outcome).await
    }

    async fn materialise(
        &self,
        branch: BranchId,
        budget: TokenBudget,
        counter: &dyn SessionTokenCounter,
    ) -> Result<Materialised, SessionError> {
        self.inner.materialise(branch, budget, counter).await
    }

    async fn compact(
        &self,
        lease: &BranchLease,
        upto: Seq,
        summary: NewTurn,
    ) -> Result<CompactResult, SessionError> {
        self.inner.compact(lease, upto, summary).await
    }

    async fn events_since(
        &self,
        session: SessionId,
        since: Option<Seq>,
    ) -> Result<Vec<StoredEvent>, SessionError> {
        self.inner.events_since(session, since).await
    }

    async fn record(
        &self,
        session: SessionId,
        kind: orrery_session::EntryKind,
    ) -> Result<u64, SessionError> {
        self.inner.record(session, kind).await
    }

    async fn entries(
        &self,
        session: SessionId,
        since: Option<u64>,
    ) -> Result<Vec<orrery_session::Entry>, SessionError> {
        self.inner.entries(session, since).await
    }

    async fn claim(&self, session: SessionId, holder: orrery_session::Holder) -> Result<(), SessionError> {
        self.inner.claim(session, holder).await
    }

    async fn release(&self, session: SessionId) -> Result<(), SessionError> {
        self.inner.release(session).await
    }
}

/// How to build the kernel this process serves.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The workspace root. Every relative path a tool names resolves here.
    pub workspace: PathBuf,
    /// Where the session database lives.
    pub state_dir: PathBuf,
    /// Which profile this was built from.
    pub profile: String,
    /// Where the model comes from, as the flag or the `[provider]` table in
    /// force named it. `None` is an error at build time: there is no provider
    /// that needs no configuration at all.
    pub provider: Option<ProviderChoice>,
    /// The workspace's own `orrery.toml`, for its `[[route]]` list. `None` when
    /// there is no such file, which is an empty rule set rather than a refusal.
    pub routing_toml: Option<String>,
    /// The extensions discovery found, beyond the compiled-in set.
    pub extensions: Vec<orrery_harness::ExtensionSource>,
    /// The MCP servers configuration declares.
    ///
    /// The same list `orrery mcp list` prints, read once in `cmd::setup`. A
    /// server an inspection command can hand-shake with and a turn cannot call
    /// is the phase-7 defect in one sentence.
    pub mcp_servers: Vec<orrery_mcp::ServerSpec>,
    /// The skills the discovery pass found, scoped to the agent that will run.
    pub skills: Vec<orrery_skills::SkillRef>,
    /// Core's ceiling on the agent tree, from `[tree]` (decision 0011).
    pub tree: orrery_agents::AgentLimits,
    /// How long agents wait and close, from `[agents]` (decision 0014).
    pub timing: orrery_agents::Timing,
    /// Each extension's `[extensions.<id>]` parameters (decision 0010).
    pub extension_params: std::collections::BTreeMap<String, serde_json::Value>,
    /// Which session to open (`--continue`, `--resume`).
    pub session: orrery_harness::resume::SessionChoice,
    /// What kind of process this is, for the writer lease.
    pub holder: String,
    /// The loop driver, by name (`driver = "<name>"`).
    pub driver: Option<String>,
    /// The router, by name (`router = "<name>"`).
    pub router: Option<String>,
    /// The permission rules the layers on disk resolved to, profile shorthands
    /// included.
    ///
    /// Not optional and not a default: `[permissions]` was inert in every build
    /// before this field existed, because nothing carried the resolved rules
    /// from `cmd::setup` to the engine the kernel dispatches through. It is an
    /// `Arc` because [`Setup`] is cloned and a rule set is not.
    pub policy: std::sync::Arc<orrery_policy::ResolvedRules>,
    /// What the loop runs under, as the layers on disk resolved it.
    ///
    /// Not built here: `cmd::setup` folds the five configuration layers into
    /// this, because a ceiling a person wrote in a file has to reach the kernel
    /// or it is decoration. See `orrery_harness::kernel_config`.
    pub kernel: KernelConfig,
}

/// Which provider and model a session talks to, and the one way to change it.
///
/// A handle rather than a method on [`Session`] because the thing that switches
/// — a `/model` flow — runs on the kernel's runtime while the session is owned
/// by the command that opened it.
#[derive(Clone)]
pub struct Switcher {
    harness: Arc<Harness>,
    slot: Arc<Switchable>,
    state_dir: PathBuf,
}

impl std::fmt::Debug for Switcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Switcher")
            .field("current", &self.current())
            .finish_non_exhaustive()
    }
}

impl Switcher {
    /// Point the session at another provider and model, from the next turn on.
    ///
    /// The conversation carries on: the session, its branch and its history
    /// are the kernel's and none of them changes. Only what the next request
    /// is sent to, and which model it names.
    ///
    /// # Errors
    ///
    /// [`SetupError::Build`] when the provider will not build: an id this
    /// build does not have.
    pub fn switch(&self, choice: &ProviderChoice, model: &str) -> Result<(), SetupError> {
        let provider = orrery_harness::provider_for(choice, &self.state_dir)?;
        self.slot.set(provider);
        self.harness.kernel().set_model(model);
        self.harness.use_prices_of(choice);
        Ok(())
    }

    /// The session turns go to: what `orrery --resume` takes.
    #[must_use]
    pub fn session_id(&self) -> String {
        self.harness.session().to_string()
    }

    /// The provider and model the next turn goes to, or `None` when nothing
    /// is set up yet.
    #[must_use]
    pub fn current(&self) -> Option<(String, String)> {
        if !self.slot.is_set() {
            return None;
        }
        Some((self.slot.id().to_owned(), self.harness.kernel().model()))
    }

    /// Where the session database, and the old credential file, live.
    #[must_use]
    pub fn state_dir(&self) -> &std::path::Path {
        &self.state_dir
    }

    /// Start a fresh conversation in the same session store: the next turn has
    /// no history. The model, tools and rules are unchanged.
    ///
    /// # Errors
    ///
    /// Whatever the store said.
    pub async fn new_conversation(
        &self,
        workspace: &str,
        profile: &str,
    ) -> Result<SessionId, orrery_session::SessionError> {
        self.harness.new_conversation(workspace, profile).await
    }

    /// Replace the skills the model is told about, from the next turn on.
    pub fn set_skills(&self, skills: Vec<String>) {
        self.harness.kernel().set_skills(skills);
    }
}

/// A built kernel with a hub in front of it./// A built kernel with a hub in front of it.
pub struct Session {
    harness: Arc<Harness>,
    publisher: Arc<Publisher>,
    slot: Arc<Switchable>,
    state_dir: PathBuf,
}

/// A session that could not be built.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    /// No provider was named, by either route.
    #[error(
        "no model. Name one with `--provider <id>:<model>`, ask `--provider ?` what this build has, or put a `[provider]` table in a config layer. Nothing is assumed: a default model would be somebody's money spent without being asked"
    )]
    NoProvider,
    /// The harness would not assemble.
    #[error(transparent)]
    Build(#[from] orrery_harness::BuildError),
}

impl Session {
    /// Assemble the kernel, the store and the hub.
    ///
    /// # Errors
    ///
    /// [`SetupError`] when no provider was named or the harness would not
    /// build — a fixture that will not parse, a database that will not open.
    pub fn build(setup: &Setup) -> Result<Self, SetupError> {
        if setup.provider.is_none() {
            return Err(SetupError::NoProvider);
        }
        Self::open(setup)
    }

    /// The same, but with nothing set up it builds anyway, with an empty slot.
    ///
    /// For the interactive client, which is where a person sets a provider
    /// up. A turn submitted before they do is refused with [`NO_MODEL`].
    ///
    /// # Errors
    ///
    /// [`SetupError::Build`] when the harness would not build.
    pub fn open(setup: &Setup) -> Result<Self, SetupError> {
        let publisher = Arc::new(Publisher::new(Hub::new(&setup.profile)));

        // One selector, shared with `Harness::build`'s own. The narrator wraps
        // the slot, so every provider the enum names is narrated the same way
        // and none of them is a special case here - including one switched to
        // half-way through.
        let chosen = setup
            .provider
            .as_ref()
            .map(|choice| orrery_harness::provider_for(choice, &setup.state_dir))
            .transpose()?;
        let slot = Arc::new(Switchable::new(chosen));
        let provider: Arc<dyn Provider> = Arc::new(Narrating {
            inner: slot.clone(),
            publisher: publisher.clone(),
        });

        let audit = Arc::new(SessionAudit::new(audit_dir(&setup.state_dir)));
        let store = orrery_harness::features::open_store(&setup.state_dir)?;
        let store: Arc<dyn SessionStore> = Arc::new(Recording {
            inner: store,
            publisher: publisher.clone(),
            audit: audit.clone(),
        });

        let mut config = ResolvedConfig::fixture(&setup.workspace, Vec::new());
        config.state_dir = setup.state_dir.clone();
        config.profile = setup.profile.clone();
        config.provider = ProviderChoice::Custom(provider);
        config.store = StoreChoice::Custom(store);
        // Every decision this run makes is written down, per session, under the
        // state directory. `orrery ledger` is what reads it back.
        config.audit = audit;
        config.kernel = setup.kernel.clone();
        config.tree = setup.tree;
        config.timing = setup.timing;
        config.extension_params = setup.extension_params.clone();
        config.session = setup.session.clone();
        config.holder = setup.holder.clone();
        config.driver = setup.driver.clone();
        config.router = setup.router.clone();
        config.extensions = setup.extensions.clone();
        // Plan 13 on the run path: the declared servers' tools go into the same
        // registry, behind the same gate, and the discovered `SKILL.md`s into
        // the same system prompt. Both were reachable only from an inspection
        // command before this line existed.
        config.mcp_servers = setup.mcp_servers.clone();
        config.skills = setup.skills.clone();
        // The rules `orrery permissions explain` prints, handed to the engine
        // every tool call is checked against. One rule set, two readers.
        config.policy = Some(setup.policy.clone());
        config.routing_toml = setup.routing_toml.clone();
        // Where a surface an extension described actually goes. Without this
        // the differ runs and its output is thrown away, which is what it did
        // for every round before this one.
        config.surfaces = Some(publisher.clone());

        let harness = Arc::new(Harness::build(config)?);
        // The slot hides which provider is in it; price as the chosen one's
        // sheet says (decision 0019).
        if let Some(choice) = &setup.provider {
            harness.use_prices_of(choice);
        }
        // Tool calls are narrated with the tool they resolve to, by the same
        // registry and scope the kernel dispatches through.
        let registry = harness.registry();
        let scope = harness.scope().clone();
        publisher.resolve_with(Arc::new(move |name| {
            registry.resolve(name, &scope).r#ref().cloned()
        }));
        // The agents panel follows the tree (decision 0008).
        {
            let mut events = harness.agents().subscribe();
            let agents = harness.agents().clone();
            let publisher = publisher.clone();
            harness.handle().spawn(async move {
                // A lagged receiver only missed events it would have redrawn
                // from `list()` anyway; a closed one means the tree is gone.
                while let Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) =
                    events.recv().await
                {
                    publisher.ui_agents(&agents.list());
                }
            });
        }
        Ok(Self {
            harness,
            publisher,
            slot,
            state_dir: setup.state_dir.clone(),
        })
    }

    /// What changes which model this session talks to.
    #[must_use]
    pub fn switcher(&self) -> Switcher {
        Switcher {
            harness: self.harness.clone(),
            slot: self.slot.clone(),
            state_dir: self.state_dir.clone(),
        }
    }

    /// The hub every renderer attaches to.
    #[must_use]
    pub fn hub(&self) -> Hub {
        self.publisher.hub().clone()
    }

    /// The publisher, for a command that wants to narrate something itself.
    #[must_use]
    pub fn publisher(&self) -> Arc<Publisher> {
        self.publisher.clone()
    }

    /// The session the kernel opened.
    #[must_use]
    pub fn id(&self) -> SessionId {
        self.harness.session()
    }

    /// The harness, for a command that needs the store or the policy engine.
    #[must_use]
    pub fn harness(&self) -> Arc<Harness> {
        self.harness.clone()
    }

    /// The runtime the kernel is on.
    #[must_use]
    pub fn handle(&self) -> tokio::runtime::Handle {
        self.harness.handle()
    }

    /// Run one turn to its end, publishing as it goes.
    ///
    /// # Errors
    ///
    /// [`orrery_kernel::KernelError`] when the harness itself broke. A ceiling,
    /// a refusal and a login prompt are [`orrery_proto::RunStop`] values.
    pub async fn submit(
        harness: Arc<Harness>,
        publisher: Arc<Publisher>,
        turn: TurnId,
        prompt: String,
        cancel: CancellationToken,
    ) -> Result<Completed, orrery_kernel::KernelError> {
        publisher.turn_started(turn);
        publisher.ui_steerable(turn);
        // The store is keyed by turn, which is what makes sealing possible; the
        // harness has no other way to know which turn is running.
        harness.surfaces().begin_turn(turn);
        // The host subscribes to the run's bus like any extension: a
        // continued run that left agents interrupted says so in the thread
        // (decision 0014 §7).
        let resumed = {
            let mut runs = harness
                .offers()
                .bus()
                .subscribe(&[orrery_ext_api::events::EventKind::Run]);
            let publisher = publisher.clone();
            tokio::spawn(async move {
                while let Some(r) = runs.next().await {
                    if let orrery_ext_api::events::Received::Event { event } = r
                        && event.what == "resumed"
                        && let Some(note) = event.detail["note"].as_str()
                    {
                        publisher.note(note);
                    }
                }
            })
        };
        let ran = harness
            .run_named(&turn.to_string(), orrery_proto::UserInput::text(prompt), cancel)
            .await;
        resumed.abort();
        match ran
        {
            Ok(stop) => {
                // Sealed **before** `turn.settled` goes out: a client that has
                // closed the turn has nowhere to put a later patch, so the
                // refusal happens once, here, and goes back to the extension.
                harness.surfaces().seal_turn(turn);
                // How the turn went, said inside it — **every** way it can end.
                // A turn stopped by a ceiling or cancelled used to settle with
                // nothing in it, and a client showed a prompt that simply got
                // no answer: the conversation looked hung.
                let elided = harness.kernel().take_elided();
                if elided > 0 {
                    publisher.note(&format!(
                        "{elided} earlier turn(s) were left out: the conversation no longer fits the model's context window. /new starts a fresh one"
                    ));
                }
                use orrery_proto::RunStop;
                match &stop {
                    RunStop::Failed { code, message, .. } => {
                        publisher.error(code, message, false);
                    }
                    RunStop::NeedsLogin { reason } => {
                        publisher.error("provider.needs-login", reason, false);
                    }
                    RunStop::BudgetExhausted { budget, .. } => {
                        publisher.error("turn.budget", &stopped_by(*budget), false);
                    }
                    RunStop::LimitExceeded {
                        key, asked, limit, ..
                    } => {
                        publisher.error(
                            "run.limit-exceeded",
                            &format!(
                                "asked for {asked}, the limit is {limit} — set by {key} in config.toml. Raise it there, or ask for {limit} or fewer"
                            ),
                            false,
                        );
                    }
                    RunStop::Denied { reason, .. } => {
                        publisher.error("run.denied", reason, false);
                    }
                    RunStop::Cancelled { reason, .. } => {
                        publisher.cancelled(turn, *reason);
                        if *reason != orrery_proto::CancelReason::User {
                            publisher.error(
                                "turn.cancelled",
                                &format!("the turn was stopped: {reason:?}"),
                                false,
                            );
                        }
                    }
                    _ => {}
                }
                let tools = publisher.turn_settled(turn, stop.usage());
                Ok(Completed { stop, tools })
            }
            Err(e) => {
                harness.surfaces().seal_turn(turn);
                publisher.error("kernel", &e.to_string(), false);
                publisher.turn_settled(turn, Usage::default());
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod agents_panel {
    use super::*;

    fn declared() -> (Hub, Publisher) {
        let hub = Hub::new("test");
        let publisher = Publisher::new(hub.clone());
        publisher.declare(crate::view::View::new(
            crate::view::Banner {
                name: "Orrery".into(),
                version: "0.1.0".into(),
                workspace: "~/w".into(),
                trusted: true,
                model: None,
                harness: None,
                branch: None,
                session: None,
            },
            Vec::new(),
        ));
        (hub, publisher)
    }

    /// Element L2·28: the first line typed closes the welcome — a command
    /// as much as a prompt.
    #[test]
    fn the_first_line_typed_closes_the_welcome_even_a_command() {
        let (hub, publisher) = declared();
        publisher.ui_notice(
            crate::view::WELCOME,
            orrery_proto::Node::new(orrery_proto::NodeKind::Element {
                el: "firstrun".to_owned(),
                props: serde_json::json!({ "suggestions": ["Find the riskiest code here and review it"] }),
            }),
        );
        assert!(wire(&hub).contains("\"welcome\""), "the welcome is up");
        publisher.ui_echo(TurnId::new(), "/agents create reviewer");
        let doc = publisher.view.lock().unwrap().as_ref().unwrap().doc().clone();
        assert!(!doc.nodes.contains_key(&orrery_proto::NodeId::new("welcome")), "a command closed it");
    }

    fn wire(hub: &Hub) -> String {
        hub.attach(None)
            .unwrap_or_default()
            .iter()
            .map(|f| serde_json::to_string(f).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn agent(id: &str, status: orrery_proto::AgentStatus) -> orrery_proto::AgentInfo {
        orrery_proto::AgentInfo {
            id: id.into(),
            parent: Some("main".into()),
            depth: 1,
            status,
            availability: orrery_proto::Availability::Open,
            locked_by: None,
        }
    }

    /// Decision 0014: the panel names an agent's creator when it is not the
    /// main agent, and says so while agents close.
    #[test]
    fn the_panel_shows_lineage_and_closing() {
        let (hub, publisher) = declared();
        let grandchild = orrery_proto::AgentInfo {
            parent: Some("sub-1".into()),
            depth: 2,
            ..agent("sub-2", orrery_proto::AgentStatus::Busy { task: "read".into() })
        };
        publisher.ui_agents(&[agent("sub-1", orrery_proto::AgentStatus::Busy { task: "plan".into() }), grandchild]);
        let got = wire(&hub);
        assert!(got.contains("by sub-1 · read"), "{got}");
        assert!(!got.contains("by main"), "the main agent is not named: {got}");
        publisher.ui_agents_note(Some("closing 2 agents… esc again to force".into()));
        assert!(wire(&hub).contains("closing 2 agents… esc again to force"));
    }

    /// Decision 0008: the dock holds the agents panel while the run has
    /// sub-agents, a waiting one says whom it waits on, and the panel goes
    /// when none is left. The main agent alone shows no panel.
    #[test]
    fn the_panel_follows_the_tree() {
        let (hub, publisher) = declared();
        let main = orrery_proto::AgentInfo {
            parent: None,
            depth: 0,
            ..agent("main", orrery_proto::AgentStatus::Busy { task: String::new() })
        };
        publisher.ui_agents(std::slice::from_ref(&main));
        assert!(!wire(&hub).contains("\"el\":\"agents\""), "no sub-agents, no panel");

        publisher.ui_agents(&[
            main.clone(),
            agent("sub-1", orrery_proto::AgentStatus::Busy { task: "count the crates".into() }),
            agent(
                "sub-2",
                orrery_proto::AgentStatus::Waiting {
                    on: vec!["sub-1".into()],
                    why: "ask".into(),
                },
            ),
        ]);
        let text = wire(&hub);
        assert!(text.contains("\"el\":\"agents\""), "{text}");
        assert!(text.contains("waiting on sub-1 (ask)"), "{text}");

        publisher.ui_agents(&[main]);
        assert!(wire(&hub).contains("/ui/nodes/agents"), "taken away again");
        assert!(
            wire(&hub).contains("\"op\":\"remove\""),
            "the panel is removed when no sub-agent is left"
        );
    }
}
