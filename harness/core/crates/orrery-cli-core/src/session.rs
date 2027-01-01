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
    /// The turn's last tool outcome, when it settled one: what its exit code
    /// reads ([`crate::exit::Exit::from_run`]).
    pub tools: Vec<Outcome>,
}

/// The dock node `/tasks` opens (decision 0027): the `tasks` element.
pub const TASKS: &str = "tasks";

/// What `view.switch` asks for (decision 0031 §5): `{ agent }` for an
/// agent's thread, `{ task }` for a process's log, `{ agent: "main" }` for
/// main's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ViewTarget {
    /// Main's thread.
    #[default]
    Main,
    /// An agent's thread, by agent id.
    Agent(String),
    /// A process's log, by task id.
    Task(String),
}

impl ViewTarget {
    /// From the intent's value: `{ "agent": "sub-1" }`, `{ "task": "t3" }`,
    /// or a bare string (an agent). `None` when it names nothing.
    #[must_use]
    pub fn of(value: &serde_json::Value) -> Option<Self> {
        let s = |k: &str| {
            value
                .get(k)
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
        };
        match (
            value
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| s("agent")),
            s("task"),
        ) {
            (Some(orrery_agents::MAIN), _) => Some(Self::Main),
            (Some(a), _) => Some(Self::Agent(a.to_owned())),
            (None, Some(t)) => Some(Self::Task(t.to_owned())),
            (None, None) => None,
        }
    }

    /// The name the switcher shows it by: `main`, the agent, the task.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Main => orrery_agents::MAIN,
            Self::Agent(a) => a,
            Self::Task(t) => t,
        }
    }
}

/// Everything a turn publishes, in one place.
///
/// Shared by the provider wrapper, the store wrapper and the command that
/// submitted the turn, because all three are describing one stream.
pub struct Publisher {
    hub: Hub,
    seq: AtomicU64,
    /// The notice near `compaction.at` went out, and the context has not fallen since.
    warned_near: std::sync::atomic::AtomicBool,
    state: std::sync::Mutex<Live>,
    /// Turns the name a model called a tool by into the tool it means.
    resolve: std::sync::OnceLock<Resolver>,
    /// The screen, once the host has declared one (decision 0002). A run with
    /// nobody drawing — `run -p` — never declares it, and every UI call is a
    /// no-op then.
    view: std::sync::Mutex<Option<crate::view::View>>,
    /// Wakes the loop that draws an agent's view (decision 0031 §4): a
    /// switch, a row its branch gained, a message typed into it.
    view_wake: tokio::sync::Notify,
    /// Flushes of the view asked for ([`Publisher::flush_view`]), counted.
    view_flush_asked: AtomicU64,
    /// The last flush the view loop has drawn for.
    view_flushed: tokio::sync::watch::Sender<u64>,
    /// Which attached clients may answer consent (decision 0041 §2).
    answerers: Arc<orrery_client_host::Answerers>,
    /// Notices raised so far, which numbers each one's id.
    notices: AtomicU64,
    /// What is placed (decision 0088), in arrival order: drawn into every
    /// view this publisher declares, the first or a later one.
    placed: std::sync::Mutex<Vec<(orrery_proto::Placed, Surface)>>,
    /// What `/ui` moved this session, by id: wins over its owner's placement,
    /// as the config key it also wrote does from the next session on.
    moved: std::sync::Mutex<std::collections::HashMap<String, orrery_proto::Placement>>,
    /// `[ui.<element>] show = false`.
    chrome_hidden: std::sync::Mutex<Vec<String>>,
    /// Extensions' status segments, latest per `(ext, key)`: one set before
    /// the screen is declared is drawn when it is.
    segments: std::sync::Mutex<Vec<(String, String, String)>>,
    /// The view bindings' projector (`architecture.md` §6.7), once set.
    views: std::sync::OnceLock<orrery_harness::facades::Projector>,
    /// A skill a person loaded with the line that starts the next run: drawn inside
    /// that run, after its line, so no client files it outside a run.
    pending_load: std::sync::Mutex<Option<orrery_tools::LoadedSkill>>,
    /// The structures components named, by name (`/ui/components`, decision
    /// 0092 §4): drawn into every view this publisher declares.
    structures: std::sync::Mutex<std::collections::BTreeMap<String, serde_json::Value>>,
    /// The state root as the `data` frames left it, `{"data": {owner: {id:
    /// data}}}`; no `data` key while no component has any.
    data: std::sync::Mutex<serde_json::Value>,
    /// The commands the input offers, as the flows last listed them.
    commands: std::sync::Mutex<Vec<orrery_proto::CommandSpec>>,
    /// An ACP agent's own commands (decision 0126 §4): offered beside them,
    /// and sent to the agent as typed.
    agent_commands: std::sync::Mutex<Vec<orrery_proto::CommandSpec>>,
}

/// Puts an `ask` in front of whoever is attached, and waits (plan 37,
/// decision 0041).
///
/// A run that nobody can answer for is refused at once, naming why; otherwise
/// the question goes out as a `consent.request` and this waits on the hub's
/// ledger, which resolves it by the first answer or by the deadline.
#[derive(Debug)]
pub struct HubPrompter {
    publisher: Arc<Publisher>,
    /// What kind of process this is: `interactive`, `serve` or `run`.
    holder: String,
}

impl HubPrompter {
    /// A prompter over one session's publisher.
    #[must_use]
    pub fn new(publisher: Arc<Publisher>, holder: impl Into<String>) -> Self {
        Self {
            publisher,
            holder: holder.into(),
        }
    }

    /// Why every attached client is unable to answer (decision 0041 §3).
    fn unable(&self) -> Option<String> {
        self.publisher
            .answerers()
            .verdict()
            .map(|why| format!("denied: {why}"))
    }

    /// Why nobody can answer, or `None` when somebody can.
    fn nobody(&self) -> Option<String> {
        match self.holder.as_str() {
            // Somebody is drawing: unless every client attached is unable
            // (no consent screen, no grant), the person is asked.
            "interactive" => self.unable(),
            // Somebody subscribed: a client that declared its draws is on the
            // board (able or not); one that declared nothing is not, and
            // cannot answer (decision 0041 §2).
            // `orrery acp`: the editor is attached over the session's pipe.
            "serve" | "node" | "acp" if self.publisher.hub().client_count() > 0 => {
                let board = self.publisher.answerers();
                if board.verdict().is_none() && board.attached() > 0 {
                    None
                } else {
                    Some(self.unable().unwrap_or_else(|| {
                        "denied: no attached client can answer consent (the attached client declared no draws at attach: `GET /events?client=<name>&draws=<ids>`, with consent among them)"
                            .to_owned()
                    }))
                }
            }
            // A node with nobody attached holds the prompt: the session is
            // `waiting`, the control plane pushes "needs you" to the person's
            // devices, and whoever attaches next answers it (the replay
            // carries the open prompt). The policy's deadline still decides.
            "node" => None,
            "serve" | "acp" => Some(
                "denied: no attached client can answer consent (nothing is attached to this kernel; `orrery attach`, or start with --consent always)"
                    .to_owned(),
            ),
            _ => Some(
                "denied: no attached client can answer consent (`run` has no consent screen; pass --consent always to allow, or run `orrery` to be asked)"
                    .to_owned(),
            ),
        }
    }
}

#[async_trait::async_trait]
impl orrery_policy::Prompter for HubPrompter {
    async fn ask(
        &self,
        prompt: &orrery_proto::ConsentPrompt,
        deadline_ms: u64,
    ) -> orrery_policy::Asked {
        if let Some(why) = self.nobody() {
            return orrery_policy::Asked::Nobody(why);
        }
        let hub = self.publisher.hub().clone();
        let id = prompt.id.to_string();
        self.publisher.consent_request(prompt.clone(), deadline_ms);
        // A run stopped while this waits drops this future: the guard then
        // settles the prompt as denied by `cancelled`, live, on every client.
        let mut open = CancelOnDrop {
            hub: hub.clone(),
            id: id.clone(),
            armed: true,
        };
        let gave_up = hub
            .clock()
            .now_ms()
            .saturating_add(deadline_ms.saturating_mul(2));
        loop {
            let now = hub.clock().now_ms();
            if let Some(entry) = hub.consent_state(&id)
                && let Some((kind, by)) = entry.resolution(now)
            {
                // Every client drops its bar now, not when it next attaches.
                open.armed = false;
                hub.consent_resolved(&id);
                return if by == "fallback" {
                    orrery_policy::Asked::TimedOut
                } else {
                    orrery_policy::Asked::Answered(kind)
                };
            }
            // The ledger always knows a prompt the hub sent; if it does not,
            // the frame never went out, and the deadline still holds.
            if now >= gave_up {
                open.armed = false;
                hub.consent_resolved(&id);
                return orrery_policy::Asked::TimedOut;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }
}

/// Settles an open prompt as cancelled when the wait on it is dropped — the
/// run that asked was stopped (decision 0005 §3: Esc on a consent bar denies
/// and stops).
struct CancelOnDrop {
    hub: Hub,
    id: String,
    armed: bool,
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if self.armed {
            self.hub.consent_cancelled(&self.id);
        }
    }
}

/// A model's name for a tool, to the tool: the registry's own resolution.
pub type Resolver = Arc<dyn Fn(&str) -> Option<orrery_proto::ToolRef> + Send + Sync>;

#[derive(Default)]
struct Live {
    /// The surface the assistant's prose is streaming into, if any is open.
    surface: Option<SurfaceId>,
    /// How many tool calls this turn has settled.
    tool_calls: u32,
    /// The last of them: all a turn's exit reads, so no outcome before it is kept.
    last_tool: Option<Outcome>,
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
    /// When each attached agent's block was first drawn, on the host's
    /// clock.
    agent_started: std::collections::HashMap<String, u64>,
    /// The line saying agents close (decision 0014 §6): `closing 3 agents…
    /// esc again to force`, in the status while it lasts.
    agents_note: Option<String>,
    /// Attached agents drawn as a block in the thread (decision 0025), and
    /// the state and step each was last drawn with.
    agent_blocks: std::collections::HashMap<String, (String, String)>,
    /// `/tasks` is open (decision 0027).
    tasks_open: bool,
    /// The list's props as last drawn, so an unchanged tick sends nothing.
    tasks_drawn: Option<serde_json::Value>,
    /// The view on screen (decision 0031 §4): main's thread, an agent's, a
    /// process's log. Main's on every start, a resumed session's too.
    view: ViewTarget,
    /// What the person typed into the agent's view this visit, drawn pending
    /// until its thread shows it.
    view_sent: Vec<String>,
    /// What the view says of itself this visit: a message that could not
    /// be delivered.
    view_notes: Vec<String>,
    /// The agents of the session, in order: the switcher offers those that
    /// run, and the one whose view is open (decision 0033 §1).
    view_agents: Vec<String>,
    /// How each agent (by id) and process (by task id) is doing, for the
    /// switcher's colours (decision 0033 §2).
    view_states: std::collections::HashMap<String, orrery_proto::ViewState>,
    /// Each agent's branch, once known: its view reads it after the run that
    /// held the agent is over.
    branches: std::collections::HashMap<String, BranchId>,
}

impl std::fmt::Debug for Publisher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Publisher")
            .field("seq", &self.seq.load(Ordering::SeqCst))
            .finish_non_exhaustive()
    }
}

impl Publisher {
    /// What is placed now, in arrival order (`/ui`).
    pub(crate) fn placements(&self) -> Vec<orrery_proto::Placed> {
        self.placed
            .lock()
            .expect("placed")
            .iter()
            .map(|(p, _)| p.clone())
            .collect()
    }

    /// `/ui move` and `/ui hide`: every surface under `id` goes to `to` now,
    /// and whatever its owner shows under `id` later goes there too.
    pub(crate) fn move_placement(&self, id: &str, to: orrery_proto::Placement) {
        self.moved.lock().expect("moved").insert(id.to_owned(), to);
        let again: Vec<(orrery_proto::Placed, Surface)> = self
            .placed
            .lock()
            .expect("placed")
            .iter()
            .filter(|(p, _)| p.id == id)
            .cloned()
            .collect();
        for (placed, surface) in again {
            orrery_harness::facades::UiPort::place(self, placed, surface);
        }
    }

    /// A publisher over one session's hub.
    #[must_use]
    pub fn new(hub: Hub) -> Self {
        Self {
            hub,
            seq: AtomicU64::new(0),
            warned_near: std::sync::atomic::AtomicBool::new(false),
            state: std::sync::Mutex::new(Live::default()),
            resolve: std::sync::OnceLock::new(),
            view: std::sync::Mutex::new(None),
            view_wake: tokio::sync::Notify::new(),
            view_flush_asked: AtomicU64::new(0),
            view_flushed: tokio::sync::watch::channel(0).0,
            answerers: orrery_client_host::Answerers::new(),
            notices: AtomicU64::new(0),
            placed: std::sync::Mutex::default(),
            moved: std::sync::Mutex::default(),
            chrome_hidden: std::sync::Mutex::default(),
            segments: std::sync::Mutex::default(),
            views: std::sync::OnceLock::new(),
            pending_load: std::sync::Mutex::new(None),
            structures: std::sync::Mutex::default(),
            data: std::sync::Mutex::new(serde_json::json!({})),
            commands: std::sync::Mutex::default(),
            agent_commands: std::sync::Mutex::default(),
        }
    }

    /// Who, of the attached clients, may answer consent (decision 0041 §2).
    #[must_use]
    pub fn answerers(&self) -> &Arc<orrery_client_host::Answerers> {
        &self.answerers
    }

    /// The hub every client subscribes to.
    #[must_use]
    pub fn hub(&self) -> &Hub {
        &self.hub
    }

    /// Draw `loaded` inside the next run this publisher starts ([`Self::take_pending_load`]).
    pub(crate) fn load_with_next_run(&self, loaded: orrery_tools::LoadedSkill) {
        *self.pending_load.lock().expect("pending load") = Some(loaded);
    }

    pub(crate) fn take_pending_load(&self) -> Option<orrery_tools::LoadedSkill> {
        self.pending_load.lock().expect("pending load").take()
    }

    fn next(&self) -> Seq {
        Seq(self.seq.fetch_add(1, Ordering::SeqCst) + 1)
    }

    fn publish(&self, event: Event) {
        self.hub.publish(&event);
        // A bound loop event placed outside the thread (§6.7); nothing for
        // the frames a binding cannot name, so a delta costs one check.
        if let Some(project) = self.views.get()
            && !matches!(
                event,
                Event::Delta { .. }
                    | Event::Ui { .. }
                    | Event::Data { .. }
                    | Event::Placed { .. }
                    | Event::Unplaced { .. }
            )
        {
            for (placed, surface) in project(&event) {
                orrery_harness::facades::UiPort::place(self, placed, surface);
            }
        }
    }

    /// Put a consent question on the wire (plan 37). The hub stamps its
    /// deadline into the ledger as the frame goes out.
    pub fn consent_request(&self, prompt: orrery_proto::ConsentPrompt, deadline_ms: u64) {
        self.publish(Event::ConsentRequest {
            seq: self.next(),
            prompt,
            deadline_ms,
        });
    }

    /// Whether a screen is declared: a person's client draws the document;
    /// a script down a pipe has none, and is asked with surfaces.
    pub fn declared(&self) -> bool {
        self.view.lock().expect("view").is_some()
    }

    /// Declare the screen: the whole document goes out as a snapshot, and
    /// every change after it as ops.
    pub fn declare(&self, mut view: crate::view::View) {
        view.hide_chrome(&self.chrome_hidden.lock().expect("chrome"));
        for (name, structure) in self.structures.lock().expect("structures").iter() {
            view.structure(name, structure);
        }
        for (placed, surface) in self.placed.lock().expect("placed").iter() {
            view.place(placed.clone(), surface.clone());
        }
        for (ext, key, text) in self.segments.lock().expect("segments").iter() {
            view.ext_status(ext, key, Some(text));
        }
        let doc = view.doc().clone();
        *self.view.lock().expect("view") = Some(view);
        let data = match self.data.lock().expect("data").get("data") {
            Some(serde_json::Value::Object(map)) => {
                map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
            }
            _ => std::collections::BTreeMap::new(),
        };
        self.publish(Event::UiSnapshot {
            seq: self.next(),
            doc,
            data,
        });
    }

    /// Take away the data of what `owner` placed under each of `ids`
    /// (decision 0092 §4): one `data` frame, nothing when none had any.
    fn drop_data(&self, owner: &str, ids: &[String]) {
        let ops: Vec<orrery_proto::UiOp> = {
            let mut state = self.data.lock().expect("data");
            ids.iter()
                .flat_map(|id| data_remove(&mut state, &data_pointer(owner, id)))
                .collect()
        };
        if !ops.is_empty() {
            self.publish(Event::Data {
                seq: self.next(),
                ops,
            });
        }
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

    /// How full the context is: the footer's meter. `used` is the last
    /// pass's prompt (`None` keeps what it said), `limit` the model's window
    /// (`None` when unknown: no meter, never a guessed one).
    pub fn ui_context(&self, used: Option<u64>, limit: Option<u64>) {
        self.ui(|v| v.context(used, limit));
    }

    /// One notice as the window fills, five points before `compaction.at`
    /// (decision 0120 §8, `H2-Context-17-ctxmeter`); again only after it fell.
    pub fn warn_near_compaction(&self, used: Option<u64>, limit: Option<u64>, at: f64) {
        let (Some(used), Some(limit)) = (used, limit.filter(|l| *l > 0)) else {
            return;
        };
        let share = used as f64 / limit as f64;
        let near = share >= (at - 0.05).max(0.0);
        if near
            && !self
                .warned_near
                .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            self.note(&format!(
                "context is at {:.0}%: it compacts at {:.0}%. /compact does it now, /context shows what fills it",
                share * 100.0,
                at * 100.0
            ));
        } else if !near {
            self.warned_near
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }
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

    /// The commands the input offers, when they change (an extension came
    /// or went mid-session).
    pub fn ui_commands(&self, commands: Vec<orrery_proto::CommandSpec>) {
        *self.commands.lock().expect("commands") = commands;
        self.publish_commands();
    }

    /// The commands the agent in use offers now (decision 0126 §4). One of
    /// Orrery's own of the same name wins.
    pub fn agent_commands(&self, commands: &[orrery_provider::AgentCommand]) {
        *self.agent_commands.lock().expect("agent commands") = commands
            .iter()
            .map(|c| orrery_proto::CommandSpec {
                name: format!("/{}", c.name),
                args: c.hint.clone().unwrap_or_default(),
                summary: c.description.clone(),
            })
            .collect();
        self.publish_commands();
    }

    /// Whether `/name` is the agent's and not Orrery's: sent to it as typed.
    #[must_use]
    pub fn is_agent_command(&self, name: &str) -> bool {
        let slash = format!("/{}", name.trim_start_matches('/'));
        !self
            .commands
            .lock()
            .expect("commands")
            .iter()
            .any(|c| c.name == slash)
            && self
                .agent_commands
                .lock()
                .expect("agent commands")
                .iter()
                .any(|c| c.name == slash)
    }

    fn publish_commands(&self) {
        let mut all = self.commands.lock().expect("commands").clone();
        for c in self.agent_commands.lock().expect("agent commands").iter() {
            if !all.iter().any(|have| have.name == c.name) {
                all.push(c.clone());
            }
        }
        self.ui(|view| view.commands(all));
    }

    /// The input box, back to taking a message — for the view on screen
    /// (decision 0031 §4): in an agent's, typing goes to that agent, and the
    /// label says so; a process's log is read-only.
    pub fn ui_input_prompt(&self) {
        let view = self.current_view();
        self.ui(|v| match &view {
            ViewTarget::Main => v.input_prompt(),
            ViewTarget::Agent(a) => v.input_labelled(
                orrery_proto::InputMode::Prompt,
                "Type to steer it",
                Some(&format!("to {a}")),
                Some(&format!("enter sends to {a} · ↓ views")),
            ),
            ViewTarget::Task(t) => v.input_labelled(
                orrery_proto::InputMode::Disabled,
                &format!("{t}'s log is read-only · ↓ to switch views"),
                Some("log"),
                None,
            ),
        });
    }

    /// The keys bound to commands (decision 0083 §4), on the input.
    pub fn ui_keys(&self, keys: Vec<orrery_proto::ui::KeyBinding>) {
        self.ui(|v| v.keys(keys));
    }

    /// Whether the answer being typed may span lines.
    pub fn ui_multiline(&self, on: bool) {
        self.ui(|v| v.multiline(on));
    }

    /// A person dismissed a notice; `false` when there was none by that id.
    pub fn dismiss_notice(&self, id: &str) -> bool {
        let mut gone = false;
        self.ui(|v| {
            let (found, ops) = v.dismiss(id);
            gone = found;
            ops
        });
        gone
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

    /// The person's message, on the session's stream for every client
    /// (decision 0053): the one that opened `turn`, or (`steer`) one that
    /// joined it. A client that sent it draws it once, matching by `run_id`.
    pub fn user_message(&self, turn: TurnId, input: &orrery_proto::UserInput, steer: bool) {
        let attachments: Vec<serde_json::Value> = input
            .parts
            .iter()
            .map(|p| {
                let kind = serde_json::to_value(p)
                    .ok()
                    .and_then(|v| v["type"].as_str().map(str::to_owned))
                    .unwrap_or_else(|| "file".to_owned());
                match p.filename() {
                    Some(name) => serde_json::json!({ "type": kind, "filename": name }),
                    None => serde_json::json!({ "type": kind }),
                }
            })
            .collect();
        self.user_message_with(turn, &input.text, &attachments, steer);
    }

    /// [`Self::user_message`] from parts already described: what a replay of
    /// the stored turns sends.
    pub fn user_message_with(
        &self,
        turn: TurnId,
        text: &str,
        attachments: &[serde_json::Value],
        steer: bool,
    ) {
        let id = if steer {
            format!("{turn}:user:{}", TurnId::new())
        } else {
            format!("{turn}:user")
        };
        self.hub.publish_agui(vec![orrery_agui::user_message_event(
            &id,
            &turn.to_string(),
            text,
            attachments,
            steer,
        )]);
    }

    /// The line a turn was started by.
    pub fn ui_echo(&self, turn: TurnId, line: &str) {
        // The first line typed — a prompt or a command — closes the welcome
        // under the banner (element L2·28): its suggestions and tips are for
        // an empty session only.
        self.ui(|v| {
            let mut ops = v.drop_notice(crate::view::WELCOME);
            ops.extend(v.drop_notice(crate::view::SETTINGS));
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
        live.tool_calls = 0;
        live.last_tool = None;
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

    /// An agent of kind `agent` ran one of its own tools (decision 0126 §4):
    /// a tool row under the agent's name, marked `external`. Never run here.
    pub fn agent_call(&self, call: orrery_proto::CallId, agent: &str, title: &str) {
        let Ok(ext) =
            orrery_proto::ExtId::new(agent).or_else(|_| orrery_proto::ExtId::new("agent"))
        else {
            return;
        };
        self.thinking_done();
        self.publish(Event::ToolStarted {
            seq: self.next(),
            call,
            r#ref: orrery_proto::ToolRef {
                ext,
                name: title.to_owned(),
            },
        });
        self.external(call, agent);
        self.ui_status(
            orrery_proto::AgentState::Executing,
            &format!("{agent}  {title}"),
            Some("esc to interrupt"),
        );
    }

    /// The model asked for a tool.
    ///
    /// That step ended. The mark goes on again: a settled row's note is
    /// worked out from its result.
    pub fn agent_call_done(&self, call: orrery_proto::CallId, agent: &str, outcome: Outcome) {
        self.tool_settled(call, outcome);
        self.external(call, agent);
    }

    /// A word, not a colour: the row is the agent's, outside Orrery's policy
    /// and budgets (decision 0126 §8).
    fn external(&self, call: orrery_proto::CallId, agent: &str) {
        self.tool_note(
            call,
            "external",
            &format!("external · {agent}'s own tool, outside Orrery's policy"),
            "external",
        );
    }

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
        {
            let mut live = self.state.lock().expect("publisher");
            live.tool_calls = live.tool_calls.saturating_add(1);
            live.last_tool = Some(outcome.clone());
        }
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

    /// Change what a tool call's line says, where it is drawn: no new block in
    /// the thread, and the call keeps its output (board H2-Agent-13). A `Set`
    /// on the call's surface: `replace /surfaces/<call>/note` on the wire.
    pub fn tool_note(&self, call: orrery_proto::CallId, kind: &str, text: &str, short: &str) {
        let id = SurfaceId::from_uuid(*call.as_uuid());
        self.publish(Event::Delta {
            seq: self.next(),
            surface: id,
            patch: SurfacePatch::Set {
                id,
                path: vec!["note".to_owned()],
                value: serde_json::json!({ "kind": kind, "text": text, "short": short }),
            },
        });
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
        let tools: Vec<Outcome> = live.last_tool.clone().into_iter().collect();
        let calls = live.tool_calls;
        let failed = live.failed.take();
        let took = self.hub.clock().now_ms().saturating_sub(live.started_ms);
        drop(live);
        self.ui(|v| {
            v.settled(
                &turn.to_string(),
                took,
                calls,
                usage.total_tokens(),
                usage.micro_usd,
            )
        });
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

    /// While agents close (decision 0014 §6), the status says so and what a
    /// second Esc does; `None` once they have. The agents panel it used to
    /// be drawn under is gone (decision 0027 §5).
    pub fn ui_agents_note(&self, note: Option<String>) {
        {
            let mut live = self.state.lock().expect("publisher");
            if live.agents_note == note {
                return;
            }
            live.agents_note.clone_from(&note);
        }
        if let Some(note) = note {
            self.ui_status(orrery_proto::AgentState::Loading, "closing", Some(&note));
        }
    }

    /// A task started or changed (decision 0027): `task.changed` on the
    /// wire, for every client and script.
    pub fn task_changed(&self, task: &orrery_proto::TaskInfo) {
        self.publish(Event::TaskChanged {
            seq: self.next(),
            task: task.clone(),
        });
    }

    /// The tasks, drawn: the indicator's counts by kind (decision 0031 §1:
    /// every running agent, attached ones included, and every running
    /// process; each hidden at none) and, while `/tasks` is open, the list.
    pub fn ui_tasks(&self, tasks: &[orrery_proto::TaskInfo]) {
        let count = |kind: orrery_proto::TaskKind| {
            let n = tasks
                .iter()
                .filter(|t| t.kind == kind && t.state.is_live())
                .count();
            (n > 0).then(|| u32::try_from(n).unwrap_or(u32::MAX))
        };
        let (agents, processes) = (
            count(orrery_proto::TaskKind::Agent),
            count(orrery_proto::TaskKind::Process),
        );
        // Every agent of the session and how it is doing: the switcher
        // offers the running ones and the open view (decision 0033 §1).
        let mut named: Vec<String> = Vec::new();
        let mut states = std::collections::HashMap::new();
        for t in tasks {
            let name = t.agent.as_ref().unwrap_or(&t.id);
            if t.agent.is_some() && !named.contains(name) {
                named.push(name.clone());
            }
            states.insert(name.clone(), orrery_proto::ViewState::from(t.state));
        }
        {
            let mut live = self.state.lock().expect("publisher");
            live.view_agents = named;
            live.view_states = states;
        }
        self.ui(|v| {
            v.footer_with(|f| {
                f.agents = agents;
                f.tasks = processes;
            })
        });
        self.ui_views();
        if self.tasks_open() {
            self.draw_tasks(tasks);
        }
    }

    /// Whether `/tasks` is open.
    pub fn tasks_open(&self) -> bool {
        self.state.lock().expect("publisher").tasks_open
    }

    /// Open `/tasks` in the dock (decision 0027), or draw it again.
    pub fn ui_tasks_open(&self, tasks: &[orrery_proto::TaskInfo]) {
        {
            let mut live = self.state.lock().expect("publisher");
            live.tasks_open = true;
            live.tasks_drawn = None;
        }
        self.draw_tasks(tasks);
    }

    /// Close `/tasks`.
    pub fn ui_tasks_close(&self) {
        {
            let mut live = self.state.lock().expect("publisher");
            live.tasks_open = false;
            live.tasks_drawn = None;
        }
        self.ui(|v| v.take(crate::view::DOCK, TASKS));
    }

    /// `view.switch` (decision 0031 §4, §5): from the list's row or the
    /// footer's switcher. The list closes and the whole thread area becomes
    /// that view — an agent's thread from its start, then live; a process's
    /// log, followed — drawn by the view loop ([`Session::open`]). `main`
    /// takes it away and main's thread is back as it was. The input's label
    /// says who typing goes to; the switcher marks where the person is.
    pub fn view_switch(&self, target: &ViewTarget) {
        self.ui_tasks_close();
        {
            let mut live = self.state.lock().expect("publisher");
            live.view = target.clone();
            live.view_sent.clear();
            live.view_notes.clear();
        }
        if *target == ViewTarget::Main {
            self.ui(|v| v.take(crate::view::OVERLAY, crate::agent_view::NODE));
        }
        self.ui_input_prompt();
        self.ui_views();
        self.view_wake.notify_one();
    }

    /// The view on screen.
    pub fn current_view(&self) -> ViewTarget {
        self.state.lock().expect("publisher").view.clone()
    }

    /// The footer's switcher (decisions 0031 §4, 0033 §1): `main`, every
    /// agent that runs, in the session's order, and the view on screen — a
    /// finished agent stays only while its view is open, and a process only
    /// while its log is. Shown while there is more than main's; the view on
    /// screen named; each entry's state for its colour (0033 §2).
    fn ui_views(&self) {
        let (views, view, states) = {
            let live = self.state.lock().expect("publisher");
            let on = live.view.name().to_owned();
            let running = |a: &str| {
                live.view_states
                    .get(a)
                    .is_none_or(|s| *s == orrery_proto::ViewState::Running)
            };
            let mut views = vec![orrery_agents::MAIN.to_owned()];
            views.extend(
                live.view_agents
                    .iter()
                    .filter(|a| **a == on || running(a))
                    .cloned(),
            );
            if !views.contains(&on) {
                views.push(on.clone());
            }
            let view = (live.view != ViewTarget::Main).then_some(on);
            if views.len() < 2 {
                (Vec::new(), view, std::collections::BTreeMap::new())
            } else {
                let states = views
                    .iter()
                    .skip(1)
                    .filter_map(|v| live.view_states.get(v).map(|s| (v.clone(), *s)))
                    .collect();
                (views, view, states)
            }
        };
        self.ui(|v| {
            v.footer_with(|f| {
                f.views = views;
                f.view = view;
                f.view_states = states;
            })
        });
    }

    /// Wake the view loop: something the view on screen shows may have
    /// changed.
    pub fn view_changed(&self) {
        self.view_wake.notify_one();
    }

    /// Until something wakes the view loop.
    pub async fn view_woken(&self) {
        self.view_wake.notified().await;
    }

    /// Draw the view on screen — an agent's header, the switcher — from the
    /// state as it is now, and return once it is out. A run settles only
    /// after this, so a client that stops at the run's end (`attach`) has
    /// seen how the agent it watched ended. Nothing to do on main's view;
    /// never waits more than a second.
    pub async fn flush_view(&self) {
        if self.current_view() == ViewTarget::Main {
            return;
        }
        let mut drawn = self.view_flushed.subscribe();
        let asked = self.view_flush_asked.fetch_add(1, Ordering::SeqCst) + 1;
        self.view_wake.notify_one();
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            drawn.wait_for(|done| *done >= asked),
        )
        .await;
    }

    /// For the view loop: the flush asked for as a round begins.
    pub fn view_flush_asked(&self) -> u64 {
        self.view_flush_asked.load(Ordering::SeqCst)
    }

    /// For the view loop: a round that began at `asked` is drawn.
    pub fn view_flush_drawn(&self, asked: u64) {
        self.view_flushed.send_if_modified(|done| {
            let newer = asked > *done;
            if newer {
                *done = asked;
            }
            newer
        });
    }

    /// What the person typed into an agent's view reached its inbox: drawn
    /// pending until the agent's thread shows it.
    pub fn view_sent(&self, text: &str) {
        self.state
            .lock()
            .expect("publisher")
            .view_sent
            .push(text.to_owned());
        self.view_wake.notify_one();
    }

    /// Something the view says of itself: a message it could not deliver.
    pub fn view_note(&self, text: &str) {
        self.state
            .lock()
            .expect("publisher")
            .view_notes
            .push(text.to_owned());
        self.view_wake.notify_one();
    }

    /// What the view on screen has pending: typed messages and notes.
    pub fn view_extras(&self) -> (Vec<String>, Vec<String>) {
        let live = self.state.lock().expect("publisher");
        (live.view_sent.clone(), live.view_notes.clone())
    }

    /// An agent's branch, once seen, for its view after its run is over.
    pub fn remember_branch(&self, agent: &str, branch: BranchId) {
        self.state
            .lock()
            .expect("publisher")
            .branches
            .insert(agent.to_owned(), branch);
    }

    /// The branch an agent ran on, when it was ever seen.
    pub fn branch_of(&self, agent: &str) -> Option<BranchId> {
        self.state
            .lock()
            .expect("publisher")
            .branches
            .get(agent)
            .copied()
    }

    /// Draw the view `for_view` with these props: the `agentview` element in
    /// the overlay, covering the thread. Nothing when the person has moved
    /// on meanwhile, or when nothing changed.
    pub fn draw_view(&self, for_view: &ViewTarget, props: serde_json::Value) {
        {
            // `View::put` already sends nothing for the node on screen: no second copy kept here.
            let live = self.state.lock().expect("publisher");
            if live.view != *for_view || *for_view == ViewTarget::Main {
                return;
            }
        }
        let node = orrery_proto::Node::new(orrery_proto::NodeKind::Element {
            el: crate::agent_view::EL.to_owned(),
            props,
        });
        self.ui(|v| v.put(crate::view::OVERLAY, crate::agent_view::NODE, node));
    }

    /// Draw `/extensions` (plan 39 T3.5) in the overlay: `props` as
    /// [`crate::ext_view::props_with`] formats them. Nothing when nothing changed.
    pub fn ui_extensions(&self, props: &serde_json::Value) {
        let node = orrery_proto::Node::new(orrery_proto::NodeKind::Element {
            el: crate::ext_view::NODE.to_owned(),
            props: props.clone(),
        });
        self.ui(|v| v.put(crate::view::OVERLAY, crate::ext_view::NODE, node));
    }

    /// Take `/extensions` out of the overlay.
    pub fn ui_extensions_close(&self) {
        self.ui(|v| v.take(crate::view::OVERLAY, crate::ext_view::NODE));
    }

    fn draw_tasks(&self, tasks: &[orrery_proto::TaskInfo]) {
        let props = tasks_view(tasks, unix_ms());
        {
            let mut live = self.state.lock().expect("publisher");
            if live.tasks_drawn.as_ref() == Some(&props) {
                return;
            }
            live.tasks_drawn = Some(props.clone());
        }
        let node = orrery_proto::Node::new(orrery_proto::NodeKind::Element {
            el: TASKS.to_owned(),
            props,
        });
        self.ui(|v| v.put(crate::view::DOCK, TASKS, node));
    }

    /// A spawn asked for an agent the main thread waits on (decisions 0025,
    /// 0026): its block is drawn now, before its brief is written, so the
    /// thread is not blank while the brief call runs.
    pub fn agent_starting(&self, id: &str, parent: &str, attached: bool) {
        if !attached || parent != orrery_agents::MAIN {
            return;
        }
        let now = self.hub.clock().now_ms();
        {
            let mut live = self.state.lock().expect("publisher");
            live.agent_started.insert(id.to_owned(), now);
            live.agent_blocks
                .insert(id.to_owned(), ("running".to_owned(), BRIEFING.to_owned()));
        }
        self.agent_block(id, "running", 0, BRIEFING);
    }

    /// A spawn whose block was drawn did not start: the block says why.
    pub fn agent_not_started(&self, id: &str, why: &str) {
        let started = {
            let mut live = self.state.lock().expect("publisher");
            if live.agent_blocks.remove(id).is_none() {
                return;
            }
            live.agent_started.remove(id)
        };
        let ms = started.map_or(0, |s| self.hub.clock().now_ms().saturating_sub(s));
        self.agent_block(id, "failed", ms, why);
    }

    /// One attached agent's block, under the agent's id.
    fn agent_block(&self, id: &str, state: &str, ms: u64, step: &str) {
        // The agent's name, without the tree's `-<n>`: `code-reviewer-1`
        // is drawn `code-reviewer`, as its result will be.
        let name = id
            .rsplit_once('-')
            .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .map_or(id, |(name, _)| name);
        let mut block = orrery_ext_api::offer::agent_result_surface(name, state, ms, step);
        block.id = Some(orrery_ext_api::offer::surface_id(id));
        self.surface(block);
    }

    /// Attached agents of the main thread as one block each in the thread
    /// (decisions 0025, 0027): `orrery.agent-result` under the agent's id,
    /// `running` with its step while it works, `stopped` when it was
    /// cancelled. Its end is the tool's result under the same id, which
    /// replaces the block in place.
    pub fn agent_blocks(
        &self,
        agents: &[orrery_proto::AgentInfo],
        attached: &dyn Fn(&str) -> bool,
    ) {
        let now = self.hub.clock().now_ms();
        let mut draw = Vec::new();
        {
            let mut live = self.state.lock().expect("publisher");
            for a in agents {
                if a.parent.as_deref() == Some("main")
                    && attached(&a.id)
                    && !live.agent_blocks.contains_key(&a.id)
                {
                    live.agent_blocks
                        .insert(a.id.clone(), (String::new(), String::new()));
                }
                if !live.agent_blocks.contains_key(&a.id) {
                    continue;
                }
                let started = *live.agent_started.entry(a.id.clone()).or_insert(now);
                let (state, step) = match &a.status {
                    orrery_proto::AgentStatus::Busy { task } => (
                        "running",
                        live.agent_steps
                            .get(&a.id)
                            .cloned()
                            .unwrap_or_else(|| task.clone()),
                    ),
                    orrery_proto::AgentStatus::Waiting { on, why } => {
                        ("running", format!("waiting on {} ({why})", on.join(", ")))
                    }
                    orrery_proto::AgentStatus::Stopped { reason } if reason == "cancelled" => {
                        ("stopped", String::new())
                    }
                    // Done or failed: the tool's result says how, in place.
                    _ => continue,
                };
                let last = (state.to_owned(), step.clone());
                if live.agent_blocks.get(&a.id) == Some(&last) {
                    continue;
                }
                live.agent_blocks.insert(a.id.clone(), last);
                draw.push((a.id.clone(), state, step, now.saturating_sub(started)));
            }
        }
        for (id, state, step, ms) in draw {
            self.agent_block(&id, state, ms, &step);
        }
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
            fallback: Some(Box::new(Surface::new(SurfaceKind::Text {
                value: format!("{word}: {text}"),
                style: Some(orrery_proto::TextStyle::Muted),
            }))),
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

/// The props of the view on screen (decision 0031 §4), or `None` on main's.
/// An agent's header reads its task (state, age) or, failing that, the run;
/// its thread is its branch's rows. A process's is its task and its log's
/// tail.
/// How long an agent's thread, once read, is drawn from again on a tick that
/// nothing woke: the tick is for its header's age, and reading the whole
/// branch twice a second for that was most of an open view's cost.
const THREAD_KEPT: std::time::Duration = std::time::Duration::from_secs(2);

/// The thread last read for a view: whose, when, and its rows.
type KeptThread = Option<(String, std::time::Instant, Arc<Vec<TurnRow>>)>;

async fn view_props(
    harness: &Harness,
    publisher: &Publisher,
    target: &ViewTarget,
    fresh: bool,
    kept: &mut KeptThread,
) -> Option<serde_json::Value> {
    let now = unix_ms();
    match target {
        ViewTarget::Main => None,
        ViewTarget::Agent(id) => {
            let branch =
                orrery_agents::branch_of(harness.agents(), id).or_else(|| publisher.branch_of(id));
            let rows: &[TurnRow] = match branch {
                Some(b) => {
                    publisher.remember_branch(id, b);
                    let usable = kept.as_ref().is_some_and(|(of, at, _)| {
                        !fresh && of == id && at.elapsed() < THREAD_KEPT
                    });
                    if !usable {
                        let rows = harness.store().turns_shared(b).await.unwrap_or_default();
                        *kept = Some((id.clone(), std::time::Instant::now(), rows));
                    }
                    kept.as_ref().map_or(&[], |(_, _, rows)| rows.as_slice())
                }
                None => &[],
            };
            // Its state read after its thread: an agent that ended while the
            // thread was read is drawn ended, not with the state from before.
            let task = harness
                .tasks()
                .list()
                .into_iter()
                .find(|t| t.agent.as_deref() == Some(id));
            let (state, age) = match (&task, harness.agents().get(id)) {
                (Some(t), _) => (
                    t.state.word().to_owned(),
                    orrery_agents::tasks::age(t.started_ms, now),
                ),
                (None, Some(a)) => (a.status.word().to_owned(), String::new()),
                (None, None) => ("unknown".to_owned(), String::new()),
            };
            let (sent, notes) = publisher.view_extras();
            Some(crate::agent_view::agent_props(
                id, &state, &age, rows, &sent, &notes,
            ))
        }
        ViewTarget::Task(id) => {
            let task = harness.tasks().get(id)?;
            let log = task
                .log
                .as_deref()
                .map(|p| crate::agent_view::tail(std::path::Path::new(p)))
                .unwrap_or_default();
            Some(crate::agent_view::process_props(&task, now, &log))
        }
    }
}

/// What an attached agent's block says while its brief is written.
const BRIEFING: &str = "writing its brief";

/// The prompt tokens the newest turn's last model pass sent: how full the
/// context was the last time the model saw it. A turn's own usage sums every
/// pass, which counts the conversation once per tool call. `None` when the
/// newest turn made no pass that was kept (it failed, or was refused, first).
fn last_prompt_tokens(rows: &[TurnRow]) -> Option<u64> {
    for row in rows.iter().rev() {
        match &row.kind {
            TurnKind::Assistant { usage, .. } if usage.input_tokens > 0 => {
                return Some(usage.input_tokens);
            }
            TurnKind::User { .. } => return None,
            _ => {}
        }
    }
    None
}

fn unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// `/tasks` as the host declares it (decision 0027; plan 32 part D's
/// contract): every task the indicator counts — attached agents included
/// since decision 0031 — oldest first, each a `TaskRow`; an agent's row
/// names its agent, which Enter sends back as `view.switch`. The cursor is
/// the client's.
fn tasks_view(tasks: &[orrery_proto::TaskInfo], now_ms: i64) -> serde_json::Value {
    let items: Vec<serde_json::Value> = tasks
        .iter()
        .map(|t| {
            let mut row = serde_json::json!({
                "id": t.id,
                "kind": t.kind.word(),
                "label": t.label,
                "state": t.state.word(),
                "age": orrery_agents::tasks::age(t.started_ms, now_ms),
                "port": t.port,
            });
            if let Some(agent) = &t.agent {
                row["agent"] = serde_json::json!(agent);
            }
            if t.attached {
                row["attached"] = serde_json::json!(true);
            }
            row
        })
        .collect();
    serde_json::json!({ "items": items, "cursor": null })
}

/// **A surface the kernel produced, reaching the client.**
///
/// Everything else this publisher mints, it mints itself: assistant prose, a
/// tool call's streaming arguments. This is the one that comes from somewhere
/// else — an extension called `ctx.ui.*`, the kernel-side differ in
/// `orrery-harness` turned it into a patch, and the patch arrives here already
/// diffed. The publisher's only job is to give it a `seq` and put it on the hub.
/// What an extension asks of the screen (decision 0083 §2–3, 0078 §2,
/// 0076): drawn into the declared document, or — with none, `run -p` — said
/// on stderr and on the frame stream.
impl orrery_harness::facades::UiPort for Publisher {
    fn notify(&self, ext: &str, level: orrery_ext_api::wire::NotifyLevel, text: &str) {
        use orrery_ext_api::wire::NotifyLevel;
        use orrery_proto::ui::NoticeLevel;
        let level = match level {
            NotifyLevel::Warn => NoticeLevel::Warn,
            NotifyLevel::Error => NoticeLevel::Error,
            _ => NoticeLevel::Info,
        };
        if self.declared() {
            let id = format!("n-{}", self.notices.fetch_add(1, Ordering::SeqCst) + 1);
            let notice = orrery_proto::ui::Notice {
                id,
                level,
                text: text.to_owned(),
                source: ext.to_owned(),
            };
            self.ui(|v| v.notify(notice));
            return;
        }
        let word = match level {
            NoticeLevel::Warn => "warning: ",
            NoticeLevel::Error => "error: ",
            _ => "",
        };
        eprintln!("{ext}: {word}{text}");
        self.publish(Event::Notice {
            seq: self.next(),
            ext: ext.to_owned(),
            level,
            text: text.to_owned(),
        });
    }

    fn status(&self, ext: &str, key: &str, text: Option<&str>) {
        {
            let mut kept = self.segments.lock().expect("segments");
            match (kept.iter().position(|(e, k, _)| e == ext && k == key), text) {
                (Some(at), Some(text)) => text.clone_into(&mut kept[at].2),
                (None, Some(text)) => kept.push((ext.to_owned(), key.to_owned(), text.to_owned())),
                (Some(at), None) => {
                    kept.remove(at);
                }
                (None, None) => {}
            }
        }
        self.ui(|v| v.ext_status(ext, key, text));
    }

    fn shown(&self, ext: &str, text: &str, shown: &orrery_ext_api::wire::Shown) {
        use orrery_ext_api::wire::Shown;
        match shown {
            Shown::Lead(lead) => self.note(lead),
            Shown::Hidden => {}
            // Drawn as the extension's, named: never as the person's.
            _ => self.note(&format!("{ext} · {text}")),
        }
    }

    fn place(&self, mut placed: orrery_proto::Placed, surface: Surface) {
        if let Some(to) = self.moved.lock().expect("moved").get(&placed.id) {
            placed.placement = *to;
        }
        {
            let mut list = self.placed.lock().expect("placed");
            let at = list
                .iter()
                .position(|(p, _)| p.owner == placed.owner && p.id == placed.id);
            match at {
                Some(at) if list[at].0.placement == placed.placement => {
                    list[at] = (placed.clone(), surface.clone());
                }
                Some(at) => {
                    list.remove(at);
                    list.push((placed.clone(), surface.clone()));
                }
                None => list.push((placed.clone(), surface.clone())),
            }
        }
        self.ui(|v| v.place(placed.clone(), surface.clone()));
        self.publish(Event::Placed {
            seq: self.next(),
            placed,
            surface,
        });
    }

    fn unplace(&self, owner: &str, id: &str) {
        {
            let mut list = self.placed.lock().expect("placed");
            let before = list.len();
            list.retain(|(p, _)| !(p.owner == owner && p.id == id));
            if list.len() == before {
                return;
            }
        }
        self.ui(|v| v.unplace(owner, id));
        self.drop_data(owner, &[id.to_owned()]);
        self.publish(Event::Unplaced {
            seq: self.next(),
            id: id.to_owned(),
            owner: owner.to_owned(),
        });
    }

    fn ext_state(&self, ext: &str, state: orrery_proto::PlacedState) {
        let owner = format!("ext:{ext}");
        let changed: Vec<(orrery_proto::Placed, Surface)> = {
            let mut list = self.placed.lock().expect("placed");
            list.iter_mut()
                .filter(|(p, _)| p.owner == owner && p.state != state)
                .map(|(p, s)| {
                    p.state = state;
                    (p.clone(), s.clone())
                })
                .collect()
        };
        self.ui(|v| v.set_state_for_ext(ext, state));
        // A machine client hears it as the same placement, its state changed.
        for (placed, surface) in changed {
            self.publish(Event::Placed {
                seq: self.next(),
                placed,
                surface,
            });
        }
    }

    fn ext_removed(&self, ext: &str) {
        let owner = format!("ext:{ext}");
        let gone: Vec<String> = {
            let mut list = self.placed.lock().expect("placed");
            let gone = list
                .iter()
                .filter(|(p, _)| p.owner == owner)
                .map(|(p, _)| p.id.clone())
                .collect();
            list.retain(|(p, _)| p.owner != owner);
            gone
        };
        self.segments
            .lock()
            .expect("segments")
            .retain(|(e, _, _)| e != ext);
        self.ui(|v| v.remove_ext(ext).1);
        self.drop_data(&owner, &gone);
        for id in gone {
            self.publish(Event::Unplaced {
                seq: self.next(),
                id,
                owner: owner.clone(),
            });
        }
    }

    fn structure(&self, name: &str, structure: &serde_json::Value) {
        self.structures
            .lock()
            .expect("structures")
            .insert(name.to_owned(), structure.clone());
        self.ui(|v| v.structure(name, structure));
    }

    /// The data first, so the node's binder finds it; then the placement,
    /// whose `ui.placed` keeps the text form for `run -p`, `--json` and
    /// `session/read`. The `data` frame goes out with or without a screen.
    fn component(
        &self,
        placed: orrery_proto::Placed,
        surface: Surface,
        ops: Vec<orrery_proto::UiOp>,
    ) {
        let ops = data_apply(&mut self.data.lock().expect("data"), ops);
        if !ops.is_empty() {
            self.publish(Event::Data {
                seq: self.next(),
                ops,
            });
        }
        orrery_harness::facades::UiPort::place(self, placed, surface);
    }

    fn stage(&self, by: &str, text: &str) {
        self.ui(|v| v.stage(by, text));
    }

    fn chrome(&self, hidden: &[String]) {
        hidden.clone_into(&mut self.chrome_hidden.lock().expect("chrome"));
        self.ui(|v| v.hide_chrome(hidden));
    }

    fn views(&self, project: orrery_harness::facades::Projector) {
        let _ = self.views.set(project);
    }

    fn event(&self, event: Event) {
        // The segment's frames take this session's order, not the facade's.
        let Ok(mut value) = serde_json::to_value(&event) else {
            return;
        };
        value["seq"] = serde_json::json!(self.next());
        if let Ok(event) = serde_json::from_value(value) {
            self.publish(event);
        }
    }
}

/// Where `(owner, id)`'s data lives in the state root (decision 0092 §4).
fn data_pointer(owner: &str, id: &str) -> String {
    use orrery_proto::ui::escape;
    format!(
        "{}/{}/{}",
        orrery_proto::DATA_ROOT,
        escape(owner),
        escape(id)
    )
}

/// Apply the host's data ops to the publisher's copy of the state root, and
/// return them as a client holding only what it was sent can apply them: an
/// `add` whose parents are missing (the first under an owner, or the first of
/// all) brings them with it, so a stock AG-UI client never meets a missing
/// parent. An op that does not apply is logged and dropped.
fn data_apply(
    state: &mut serde_json::Value,
    ops: Vec<orrery_proto::UiOp>,
) -> Vec<orrery_proto::UiOp> {
    use orrery_proto::UiOp;
    let mut out = Vec::with_capacity(ops.len());
    for op in ops {
        let op = match op {
            UiOp::Add {
                mut path,
                mut value,
            } => {
                while let Some(at) = path.rfind('/')
                    && at > 0
                    && state.pointer(&path[..at]).is_none()
                {
                    let last = path[at + 1..].replace("~1", "/").replace("~0", "~");
                    value = serde_json::json!({ last: value });
                    path.truncate(at);
                }
                UiOp::Add { path, value }
            }
            other => other,
        };
        let wire = match &op {
            UiOp::Add { path, value } => orrery_agui::PatchOp::Add {
                path: path.clone(),
                value: value.clone(),
            },
            UiOp::Replace { path, value } => orrery_agui::PatchOp::Replace {
                path: path.clone(),
                value: value.clone(),
            },
            UiOp::Remove { path } => orrery_agui::PatchOp::Remove { path: path.clone() },
            _ => continue,
        };
        match orrery_agui::apply_patch(state, &wire, op.path()) {
            Ok(()) => out.push(op),
            Err(why) => tracing::warn!(path = op.path(), %why, "a component data op did not apply"),
        }
    }
    out
}

/// Remove `path` from the state root with every parent it leaves empty (an
/// owner's last instance, then `/data` itself), so what a snapshot omits and
/// what a client holds agree. One op, or none.
fn data_remove(state: &mut serde_json::Value, path: &str) -> Vec<orrery_proto::UiOp> {
    if state.pointer(path).is_none() {
        return Vec::new();
    }
    let mut target = path.to_owned();
    while let Some(at) = target.rfind('/')
        && at > 0
        && state
            .pointer(&target[..at])
            .and_then(serde_json::Value::as_object)
            .is_some_and(|m| m.len() == 1)
    {
        target.truncate(at);
    }
    data_apply(state, vec![orrery_proto::UiOp::Remove { path: target }])
}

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
    /// The run's bus, once the harness is built: an ACP agent's own calls go
    /// out on it as a tool's do, so mods' `tool.after` rules see them.
    bus: Arc<std::sync::OnceLock<orrery_ext_api::events::EventBus>>,
}

/// An agent's own call, on the bus as the kernel's tool wrapper puts a tool's
/// (`orrery-harness` `events.rs`), marked `external`.
fn agent_call_event(
    what: &str,
    who: &str,
    agent: &str,
    call: orrery_proto::CallId,
    (kind, title): (&str, &str),
    ok: Option<bool>,
) -> orrery_ext_api::events::BusEvent {
    // ACP's kind names the tool (`claude.execute`), so a rule can match it.
    let kind = if kind.is_empty() { "other" } else { kind };
    let mut detail = serde_json::json!({
        "tool": format!("{agent}.{kind}"),
        "title": title,
        "call": call.to_string(),
        "external": true,
    });
    if let Some(ok) = ok {
        detail["outcome"] = serde_json::json!(if ok { "ok" } else { "failed" });
    }
    orrery_ext_api::events::BusEvent::new(orrery_ext_api::events::EventKind::Tool, what)
        .agent(who)
        .detail(detail)
}

impl Provider for Narrating {
    fn context_ops(&self, model: &str) -> orrery_provider::ContextOps {
        self.inner.context_ops(model)
    }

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
        let agent = self.inner.id().to_owned();
        // Whose run this pass is (a sub-agent's, or main's), for the bus.
        let who = orrery_kernel::current_agent().unwrap_or_else(|| orrery_agents::MAIN.to_owned());
        let bus = self.bus.clone();
        // Each open call's ACP kind and title, until it settles.
        let mut open: std::collections::HashMap<orrery_proto::CallId, (String, String)> =
            std::collections::HashMap::new();
        // An ACP agent's own calls go on the bus, a sub-agent's too, so mods'
        // `tool.after` rules see them wherever the agent runs.
        let tool = agent.clone();
        let mut to_bus = move |item: &Result<ModelEvent, ProviderError>| match item {
            Ok(ModelEvent::AgentCall { call, title, kind }) => {
                open.insert(*call, (kind.clone(), title.clone()));
                if let Some(bus) = bus.get() {
                    bus.publish(agent_call_event(
                        "started",
                        &who,
                        &tool,
                        *call,
                        (kind, title),
                        None,
                    ));
                }
            }
            Ok(ModelEvent::AgentCallDone { call, ok, .. }) => {
                let (kind, title) = open.remove(call).unwrap_or_default();
                if let Some(bus) = bus.get() {
                    bus.publish(agent_call_event(
                        "settled",
                        &who,
                        &tool,
                        *call,
                        (kind.as_str(), title.as_str()),
                        Some(*ok),
                    ));
                }
            }
            _ => {}
        };
        // A sub-agent's stream is not the main agent's message: its block
        // says what it is doing, and its answer reaches the main agent as a
        // report (decision 0008). Its calls and its text live in its own view
        // (decision 0031 §4, answering 0024's first question): main's thread
        // keeps only the block.
        if let Some(sub) = orrery_kernel::current_agent().filter(|a| a != "main") {
            let publisher = publisher.clone();
            return self
                .inner
                .stream(req, cancel)
                .map(move |item| {
                    to_bus(&item);
                    if let Ok(ModelEvent::ToolUseStart { name, .. }) = &item {
                        publisher.agent_step(&sub, &format!("running {name}"));
                    }
                    item
                })
                .boxed();
        }
        // Each pass is its own message.
        publisher.close_message();
        // An agent's plan is one task list per pass, replaced as it moves.
        let plan = SurfaceId::new();
        // A leading `<think>` block is reasoning, not answer (decision 0005);
        // split here so the answer published is the answer the kernel keeps.
        orrery_kernel::split_inline_thinking(self.inner.stream(req, cancel))
            .map(move |item| {
                to_bus(&item);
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
                        ModelEvent::AgentCall { call, title, .. } => {
                            publisher.agent_call(*call, &agent, title);
                        }
                        ModelEvent::AgentCommands { commands } => {
                            publisher.agent_commands(commands);
                        }
                        ModelEvent::AgentPlan { items } => {
                            let mut list = Surface::new(SurfaceKind::Task {
                                items: items.clone(),
                            });
                            list.id = Some(plan);
                            publisher.surface(list);
                        }
                        ModelEvent::AgentCallDone { call, ok, output } => {
                            publisher.agent_call_done(
                                *call,
                                &agent,
                                if *ok {
                                    Outcome::Ok {
                                        surface: None,
                                        value: Some(serde_json::Value::String(output.clone())),
                                    }
                                } else {
                                    Outcome::Failed {
                                        code: "agent".to_owned(),
                                        message: output.clone(),
                                    }
                                },
                            );
                        }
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

    fn context_window(&self, model: &str) -> Option<u64> {
        self.inner.context_window(model)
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
    fn context_ops(&self, model: &str) -> orrery_provider::ContextOps {
        self.current()
            .map_or_else(Default::default, |p| p.context_ops(model))
    }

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

    fn context_window(&self, model: &str) -> Option<u64> {
        self.current().and_then(|p| p.context_window(model))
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

/// A cleared call's line, wide and narrow.
pub(crate) const CLEARED_LONG: &str =
    "cleared from the model's view · read again if needed · ctrl+o";
/// See [`CLEARED_LONG`].
pub(crate) const CLEARED_SHORT: &str = "cleared · read again if needed";

/// What `/skill:<name> [args]` says as the person's message: what they typed.
/// The skill's text goes in the log as a load's does.
pub(crate) fn skill_message(loaded: &orrery_tools::LoadedSkill, typed: &str) -> String {
    if typed.trim().is_empty() {
        format!("Use the skill `{}`.", loaded.name)
    } else {
        typed.trim().to_owned()
    }
}

/// A person's load in the thread: one folded tool line with its size, as the
/// model's is (decision 0117 §7).
pub(crate) fn publish_skill_load(publisher: &Publisher, loaded: &orrery_tools::LoadedSkill) {
    let call = orrery_proto::CallId::new();
    publisher.tool_started(call, "skill.load");
    publisher.tool_args(
        call,
        &serde_json::json!({ "name": loaded.name }).to_string(),
    );
    publisher.tool_settled(
        call,
        Outcome::Ok {
            value: Some(serde_json::json!({
                "skill": loaded.name,
                "folder": loaded.folder,
                "text": loaded.body.as_deref().unwrap_or("already loaded"),
            })),
            surface: None,
        },
    );
}

/// The context did not fit: what fills the window, and a fix that works.
pub(crate) fn unfit_message(detail: &str) -> String {
    format!(
        "This does not fit the model's window, even after compacting: {detail}. /context shows what fills it, or /model picks a larger window."
    )
}

/// `14k`, `2.1k`, `900`.
fn k(tokens: u64) -> String {
    if tokens >= 10_000 {
        format!("{}k", tokens / 1_000)
    } else if tokens >= 1_000 {
        format!("{:.1}k", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}

/// A finished marker's props (decision 0120 §8): which compactor ran, who asked
/// and the prompt, labelled for where it went. The board names a compactor in
/// the rule, so who asked then takes a row.
fn marker_props(
    compactor: Option<&str>,
    by: orrery_kernel::CompactBy,
    prompt: Option<String>,
    stats: String,
    summary: String,
) -> serde_json::Value {
    use orrery_kernel::CompactBy;
    let asked = match by {
        CompactBy::Person => "by you",
        CompactBy::Model => "by the agent",
        CompactBy::Extension => "by an extension",
        CompactBy::Harness => "by Orrery",
    };
    let mut lines = Vec::new();
    if compactor.is_some() {
        lines.push(serde_json::json!({ "label": "asked", "text": asked }));
    }
    if let Some(prompt) = prompt.filter(|p| !p.trim().is_empty()) {
        // A person's or an extension's goes in the top; the model's reaches the
        // summary only.
        let label = match by {
            CompactBy::Person | CompactBy::Extension => "focus",
            CompactBy::Model | CompactBy::Harness => "prompt",
        };
        lines.push(serde_json::json!({ "label": label, "text": prompt }));
    }
    serde_json::json!({
        "state": "done",
        "who": compactor.unwrap_or(asked),
        "stats": stats,
        "summary": summary,
        "lines": lines,
    })
}

/// What happened to the context, as a marker or a line in the thread. `last` is
/// the marker the next rebuilt top belongs to.
fn context_notice(
    publisher: &Publisher,
    compactor: Option<&str>,
    builder: Option<&str>,
    last: &std::sync::Mutex<Option<(String, serde_json::Value)>>,
    event: orrery_kernel::ContextEvent,
) {
    use orrery_kernel::{ContextEvent, TopReason};
    const RUNNING: &str = "compact-running";
    let element = |props: serde_json::Value| {
        orrery_proto::Node::new(orrery_proto::NodeKind::Element {
            el: "compact".to_owned(),
            props,
        })
    };
    match event {
        ContextEvent::Compacting { turns, .. } => publisher.ui_notice(
            RUNNING,
            element(serde_json::json!({
                "state": "running",
                "busy": format!("compacting {turns} turns…"),
            })),
        ),
        ContextEvent::Compacted {
            by,
            prompt,
            turns,
            before,
            after,
            summary,
        } => {
            publisher.ui_drop(RUNNING);
            let node = format!("compact-{}", TurnId::new());
            let props = marker_props(
                compactor,
                by,
                prompt,
                format!("{turns} turns · {} → {} tok", k(before), k(after)),
                summary,
            );
            publisher.ui_notice(&node, element(props.clone()));
            *last.lock().unwrap_or_else(|e| e.into_inner()) = Some((node, props));
        }
        // The top is rebuilt at the turn boundary after the marker, so the same
        // marker gains its row, in place.
        ContextEvent::TopChanged {
            reason: TopReason::Checkpoint,
            sections,
        } => {
            let marker = last.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some((node, mut props)) = marker {
                if let Some(lines) = props["lines"].as_array_mut() {
                    lines.push(serde_json::json!({
                        "label": "top rebuilt",
                        "text": sections.join(" · "),
                    }));
                }
                publisher.ui_notice(&node, element(props));
            }
        }
        ContextEvent::CompactFailed { by, why } => {
            publisher.ui_drop(RUNNING);
            let fix = match compactor {
                Some(_) => {
                    "Unset compactor in config.toml to use Orrery's, or /new to start fresh."
                }
                None => "Try again, or /new to start fresh.",
            };
            let failed = compactor.map(|name| format!("{name} failed"));
            let _ = by;
            publisher.ui_notice(
                &format!("compact-{}", TurnId::new()),
                element(serde_json::json!({
                    "state": "failed",
                    "who": failed,
                    "note": format!("History is unchanged. {why}. {fix}"),
                })),
            );
        }
        ContextEvent::Cleared {
            results,
            tokens,
            calls,
        } => {
            for call in calls {
                publisher.tool_note(call, "cleared", CLEARED_LONG, CLEARED_SHORT);
            }
            let plural = if results == 1 { "result" } else { "results" };
            publisher.note(&format!(
                "cleared {results} old {plural} · {} freed · /context",
                k(tokens)
            ));
        }
        ContextEvent::TopNoAnswer { key } => {
            let who = builder.map_or_else(
                || "the context builder".to_owned(),
                |name| format!("the context builder `{name}`"),
            );
            publisher.note(&format!(
                "{who} did not answer in time, so the last top stays: raise {key} in config.toml"
            ));
        }
        _ => {}
    }
}

/// What a ceiling means, in words that say what to do.
fn stopped_by(kind: orrery_proto::BudgetKind) -> String {
    match kind {
        orrery_proto::BudgetKind::Tokens => "stopped by the tokens limit. Raise it with `[budget] maxTokens` in ~/.orrery/config.toml".to_owned(),
        // Decision 0029: say which limit, and the flag and the key that set
        // it, as `run -p`'s stop does.
        orrery_proto::BudgetKind::Turns => "stopped by the turns limit. Ask again to carry on; raise it for a session with `orrery --max-turns <n>`, or once with `[budget] maxTurns` in ~/.orrery/config.toml".to_owned(),
        orrery_proto::BudgetKind::WallClock => "stopped by the time limit. Raise it with `[budget] wallClockMs` in ~/.orrery/config.toml".to_owned(),
        orrery_proto::BudgetKind::Usd => "stopped by the cost limit. Raise it for a session with `orrery --budget <usd>`, or once with `[budget] maxUsd` in ~/.orrery/config.toml".to_owned(),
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

    /// Forwarded, or every pass pays the default's copy.
    async fn turns_shared(&self, branch: BranchId) -> Result<Arc<Vec<TurnRow>>, SessionError> {
        self.inner.turns_shared(branch).await
    }

    /// Forwarded, or the default reads every row to return the last few.
    async fn turns_after(
        &self,
        branch: BranchId,
        after: Option<orrery_proto::Seq>,
    ) -> Result<Vec<TurnRow>, SessionError> {
        self.inner.turns_after(branch, after).await
    }

    async fn append(&self, lease: &BranchLease, turn: NewTurn) -> Result<TurnId, SessionError> {
        // Main's calls settle in main's thread: a folded line whose output
        // opens on demand (decision 0024). A sub-agent's settle in its own
        // view, which reads its branch (decision 0031 §4).
        let sub_agent = orrery_kernel::current_agent().filter(|a| a != orrery_agents::MAIN);
        if sub_agent.is_none()
            && let TurnKind::ToolResult { call, outcome, .. } = &turn.kind
        {
            self.publisher.tool_settled(*call, outcome.clone());
        }
        let appended = self.inner.append(lease, turn).await;
        if sub_agent.is_some() {
            self.publisher.view_changed();
        }
        appended
    }

    async fn branch(&self, from: TurnId, label: &str) -> Result<BranchId, SessionError> {
        self.inner.branch(from, label).await
    }

    async fn fresh_branch(
        &self,
        session: SessionId,
        label: &str,
    ) -> Result<BranchId, SessionError> {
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

    async fn claim(
        &self,
        session: SessionId,
        holder: orrery_session::Holder,
    ) -> Result<(), SessionError> {
        self.inner.claim(session, holder).await
    }

    async fn release(&self, session: SessionId) -> Result<(), SessionError> {
        self.inner.release(session).await
    }
}

/// How to build the kernel this process serves.
#[derive(Clone, Debug)]
pub struct Setup {
    /// What an `ask` rule does (`--consent`, the profile's `consent`, plan 37).
    pub consent: orrery_policy::ConsentMode,
    /// The project root.
    pub workspace: PathBuf,
    /// What the layers say about the top of the prompt, and where the session
    /// started: every relative path a tool names resolves there (decision 0116
    /// §1).
    pub top: orrery_harness::top::TopSettings,
    /// `skills.indexShare`.
    pub skills_index_share: f64,
    /// `tools.deferAt`.
    pub tools_defer_at: f64,
    /// `[extensions.<id>] deferred = true`.
    pub deferred_groups: Vec<String>,
    /// `[extensions.<id>] deferred = false`.
    pub declared_groups: Vec<String>,
    /// The parts `config.toml` names: `context`, `compactor`, `memory`, …
    pub named: orrery_harness::NamedParts,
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
    /// `[ui.placements]`, `[ui.<element>] show`, `[views]`, `[extensions.<id>]
    /// resident` (decisions 0087 to 0089).
    pub placements: orrery_config::Placements,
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
    /// Where this process can be reached, for the writer lease
    /// (`pipe:<name>`), when that is known before the session is built.
    pub endpoint: Option<String>,
    /// Variables the commands of this session get on top of the environment ([`ResolvedConfig::child_env`]).
    pub child_env: orrery_broker::ChildEnv,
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
    /// The harness it switches: what a flow reads MCP resources through.
    #[must_use]
    pub fn harness(&self) -> &Arc<Harness> {
        &self.harness
    }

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
        let provider = match self.harness.served_provider(choice) {
            Some(served) => served?,
            None => orrery_harness::provider_for(choice, &self.state_dir)?,
        };
        self.slot.set(provider);
        self.harness.kernel().set_model(model);
        self.harness.use_prices_of(choice);
        self.harness.use_windows_of(choice);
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
    pub fn set_skills(&self, skills: Vec<orrery_skills::SkillRef>) {
        self.harness.set_skills(skills);
    }

    /// Each skill and how it stands for the main agent (decision 0117 §7).
    #[must_use]
    pub fn skill_states(
        &self,
    ) -> (
        Vec<(orrery_skills::SkillRef, orrery_harness::skills::SkillState)>,
        u64,
    ) {
        let window = self.harness.kernel().window_tokens();
        (self.harness.skills().states("main", window), window)
    }

    /// Whether a run is in flight.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.harness.busy()
    }

    /// What fills the window now, by part.
    ///
    /// # Errors
    ///
    /// When the store would not answer.
    pub async fn context_report(
        &self,
    ) -> Result<orrery_kernel::ContextReport, orrery_kernel::KernelError> {
        self.harness.context_report().await
    }

    /// Compact now, for a person.
    ///
    /// # Errors
    ///
    /// When the store would not answer.
    pub async fn compact(
        &self,
        keep: Option<u32>,
        prompt: Option<String>,
        cancel: CancellationToken,
    ) -> Result<orrery_kernel::CompactAnswer, orrery_kernel::KernelError> {
        self.harness
            .compact(keep, prompt, orrery_kernel::CompactBy::Person, cancel)
            .await
    }

    /// Apply the extensions and MCP servers the layers declare now, from the
    /// next call on (decision 0108): a removal always, a new or updated
    /// extension with `attach`. `None`: nothing changed.
    pub async fn reload_tools(
        &self,
        installed: orrery_harness::Installed,
        mcp_servers: Vec<orrery_mcp::ServerSpec>,
        attach: bool,
    ) -> Option<orrery_harness::Reloaded> {
        self.harness
            .reload_tools(installed, mcp_servers, attach)
            .await
    }

    /// Every tool that carries a command, in the registry in force.
    #[must_use]
    pub fn tool_commands(&self) -> Vec<orrery_harness::ToolCommand> {
        self.harness.tool_commands()
    }

    /// Whether the MCP server `name` has tools in the registry in force.
    #[must_use]
    pub fn mcp_live(&self, name: &str) -> bool {
        let ext = format!("mcp.{name}");
        self.harness
            .registry()
            .entries()
            .any(|e| e.r#ref.ext.as_str() == ext)
    }
}

/// A built kernel with a hub in front of it./// A built kernel with a hub in front of it.
pub struct Session {
    harness: Arc<Harness>,
    publisher: Arc<Publisher>,
    slot: Arc<Switchable>,
    state_dir: PathBuf,
    /// The profile it was built from.
    profile: String,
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

    /// [`Session::build`] for a process no client can join later (`orrery run -p`):
    /// nothing would ever read a replay ring, so it keeps none (decision 0131).
    ///
    /// # Errors
    ///
    /// As [`Session::build`].
    pub fn build_unreplayed(setup: &Setup) -> Result<Self, SetupError> {
        if setup.provider.is_none() {
            return Err(SetupError::NoProvider);
        }
        Self::open_on(setup, Hub::without_replay(&setup.profile))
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
        Self::open_on(setup, Hub::new(&setup.profile))
    }

    /// [`Session::open`], publishing into a hub that already exists: a node
    /// that held a session hibernated across its restart had clients on that
    /// hub before the kernel came back.
    ///
    /// # Errors
    ///
    /// As [`Session::open`].
    pub fn open_on(setup: &Setup, hub: Hub) -> Result<Self, SetupError> {
        Self::open_with(setup, Arc::new(Publisher::new(hub)))
    }

    /// [`Session::open_on`], through a publisher that already exists: a
    /// person's client draws while the session is built behind it (decision
    /// 0071), and holds the publisher's answerers from its attach.
    ///
    /// # Errors
    ///
    /// As [`Session::open`].
    pub fn open_with(setup: &Setup, publisher: Arc<Publisher>) -> Result<Self, SetupError> {
        // One selector, shared with `Harness::build`'s own. The narrator wraps
        // the slot, so every provider the enum names is narrated the same way
        // and none of them is a special case here - including one switched to
        // half-way through.
        // The shipped build links no provider (plan 39 P9): one an extension
        // serves from its own process goes in the slot once the harness has
        // loaded it, below, and a linked one's error waits until then.
        let (chosen, unlinked) = match setup
            .provider
            .as_ref()
            .map(|choice| orrery_harness::provider_for(choice, &setup.state_dir))
        {
            Some(Ok(p)) => (Some(p), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, None),
        };
        let slot = Arc::new(Switchable::new(chosen));
        let agent_bus = Arc::new(std::sync::OnceLock::new());
        let provider: Arc<dyn Provider> = Arc::new(Narrating {
            inner: slot.clone(),
            publisher: publisher.clone(),
            bus: agent_bus.clone(),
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
        config.endpoint = setup.endpoint.clone();
        config.child_env = setup.child_env.clone();
        config.consent = setup.consent;
        config.driver = setup.driver.clone();
        config.router = setup.router.clone();
        config.extensions = setup.extensions.clone();
        config.placements = setup.placements.clone();
        // Plan 13 on the run path: the declared servers' tools go into the same
        // registry, behind the same gate, and the discovered `SKILL.md`s into
        // the same system prompt. Both were reachable only from an inspection
        // command before this line existed.
        config.mcp_servers = setup.mcp_servers.clone();
        config.skills = setup.skills.clone();
        config.skills_index_share = setup.skills_index_share;
        config.top = setup.top.clone();
        config.tools_defer_at = setup.tools_defer_at;
        config.deferred_groups = setup.deferred_groups.clone();
        config.declared_groups = setup.declared_groups.clone();
        setup.named.apply(&mut config);
        // The rules `orrery permissions explain` prints, handed to the engine
        // every tool call is checked against. One rule set, two readers.
        config.policy = Some(setup.policy.clone());
        config.routing_toml = setup.routing_toml.clone();
        // Where a surface an extension described actually goes. Without this
        // the differ runs and its output is thrown away, which is what it did
        // for every round before this one.
        config.surfaces = Some(publisher.clone());

        let compactor_name = setup.named.compactor.clone();
        let builder_name = setup.named.context.clone();
        let harness = Arc::new(Harness::build(config)?);
        let _ = agent_bus.set(harness.offers().bus().clone());
        // What happens to the context, in the thread for whoever draws it.
        {
            let publisher = publisher.clone();
            let last = std::sync::Mutex::new(None);
            harness
                .kernel()
                .set_context_sink(Some(Arc::new(move |event| {
                    context_notice(
                        &publisher,
                        compactor_name.as_deref(),
                        builder_name.as_deref(),
                        &last,
                        event,
                    );
                })));
        }
        if let Some(choice) = &setup.provider {
            match harness.served_provider(choice) {
                Some(served) => slot.set(served?),
                None => {
                    if let Some(e) = unlinked {
                        // Asked again now the harness serves its providers, so
                        // the refusal lists what is installed.
                        let e = orrery_harness::provider_for(choice, &setup.state_dir)
                            .err()
                            .unwrap_or(e);
                        return Err(e.into());
                    }
                }
            }
        }
        // An `ask` rule is put to the person through the hub (plan 37).
        harness
            .engine()
            .set_prompter(Some(Arc::new(HubPrompter::new(
                publisher.clone(),
                setup.holder.clone(),
            ))));
        // The slot hides which provider is in it; price as the chosen one's
        // sheet says (decision 0019).
        if let Some(choice) = &setup.provider {
            harness.use_prices_of(choice);
            harness.use_windows_of(choice);
        }
        // Tool calls are narrated with the tool they resolve to, by the same
        // registry and scope the kernel dispatches through.
        // The registry in force, read at each call: a reload swaps it.
        let live = Arc::downgrade(&harness);
        let scope = harness.scope().clone();
        publisher.resolve_with(Arc::new(move |name| {
            live.upgrade()?
                .registry()
                .resolve(name, &scope)
                .r#ref()
                .cloned()
        }));
        // An attached agent is a block in the thread (decision 0025), drawn
        // from the moment its spawn is asked for.
        {
            let mut events = harness.agents().subscribe();
            let agents = harness.agents().clone();
            let publisher = publisher.clone();
            harness.handle().spawn(async move {
                loop {
                    match events.recv().await {
                        Ok(orrery_agents::AgentEvent::Starting {
                            id,
                            parent,
                            attached,
                        }) => {
                            publisher.agent_starting(&id, &parent, attached);
                        }
                        Ok(orrery_agents::AgentEvent::NotStarted { id, why }) => {
                            publisher.agent_not_started(&id, &why);
                        }
                        // A report joining main's turn in flight (decision
                        // 0032 §1) says so in it; one that woke main opens
                        // its own turn instead (`submit_led`).
                        Ok(orrery_agents::AgentEvent::Reported {
                            to,
                            headline,
                            woke: false,
                            ..
                        }) if to == orrery_agents::MAIN => {
                            publisher.note(&headline);
                        }
                        // A lagged receiver only missed events it redraws
                        // from `list()` anyway.
                        Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                        // The tree is gone.
                        Err(_) => return,
                    }
                    let list = agents.list();
                    // Each agent's branch, kept for its view (decision 0031
                    // §4): the run that holds it ends before a person may
                    // look.
                    for a in list.iter().filter(|a| a.id != orrery_agents::MAIN) {
                        if publisher.branch_of(&a.id).is_none()
                            && let Some(b) = orrery_agents::branch_of(&agents, &a.id)
                        {
                            publisher.remember_branch(&a.id, b);
                        }
                    }
                    publisher.agent_blocks(&list, &|id| agents.is_attached(id));
                    publisher.view_changed();
                }
            });
        }
        // The view on screen (decision 0031 §4): an agent's thread from its
        // start, then live — redrawn when its branch gains a row, when the
        // person types into it, and each half second for its header's age;
        // a process's log, followed the same way. Nothing goes out when
        // nothing changed.
        {
            // Weak: the loop must not keep the harness alive past its session.
            let (weak, publisher) = (Arc::downgrade(&harness), publisher.clone());
            harness.handle().spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_millis(500));
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                let mut kept = None;
                loop {
                    // Woken: something changed, so the thread is read again.
                    let woken = tokio::select! {
                        () = publisher.view_woken() => true,
                        _ = tick.tick() => false,
                    };
                    let Some(harness) = weak.upgrade() else {
                        return;
                    };
                    // A flush (a run settling) draws the switcher too, from
                    // the tasks as they are now, not as the tasks loop last
                    // drew them.
                    let asked = publisher.view_flush_asked();
                    let flushing = asked > *publisher.view_flushed.borrow();
                    if flushing {
                        publisher.ui_tasks(&harness.tasks().list());
                    }
                    let target = publisher.current_view();
                    let fresh = woken || flushing;
                    if let Some(props) =
                        view_props(&harness, &publisher, &target, fresh, &mut kept).await
                    {
                        publisher.draw_view(&target, props);
                    }
                    publisher.view_flush_drawn(asked);
                }
            });
        }
        // Tasks (decision 0027): every change on the wire, the status line's
        // count, and `/tasks` while it is open — whose ages tick each second.
        {
            let tasks = harness.tasks().clone();
            let mut events = tasks.subscribe();
            let publisher = publisher.clone();
            publisher.ui_tasks(&tasks.list());
            harness.handle().spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                loop {
                    tokio::select! {
                        event = events.recv() => match event {
                            Ok(event) => {
                                publisher.task_changed(event.task());
                                publisher.ui_tasks(&tasks.list());
                                // An agent's view header reads its task's
                                // state: redrawn now, not on the next tick,
                                // which may come after its run has ended.
                                publisher.view_changed();
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                publisher.ui_tasks(&tasks.list());
                            }
                            Err(_) => return,
                        },
                        _ = tick.tick() => {
                            if publisher.tasks_open() {
                                publisher.ui_tasks(&tasks.list());
                            }
                        }
                    }
                }
            });
        }
        Ok(Self {
            harness,
            publisher,
            slot,
            state_dir: setup.state_dir.clone(),
            profile: setup.profile.clone(),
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

    /// The profile it was built from.
    #[must_use]
    pub fn profile(&self) -> &str {
        &self.profile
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
        input: orrery_proto::UserInput,
        cancel: CancellationToken,
    ) -> Result<Completed, orrery_kernel::KernelError> {
        Self::submit_led(harness, publisher, turn, input, cancel, None).await
    }

    /// [`Session::submit`], for a turn nobody typed: a sub-agent's report
    /// that woke main (decision 0032 §1). `lead` opens the turn in place of
    /// the typed line — `sub-1 finished · completed` — then main answers.
    ///
    /// # Errors
    ///
    /// As [`Session::submit`].
    pub async fn submit_led(
        harness: Arc<Harness>,
        publisher: Arc<Publisher>,
        turn: TurnId,
        input: orrery_proto::UserInput,
        cancel: CancellationToken,
        lead: Option<String>,
    ) -> Result<Completed, orrery_kernel::KernelError> {
        Self::submit_led_by(
            harness,
            publisher,
            turn,
            input,
            cancel,
            lead,
            orrery_proto::Origin::Person,
        )
        .await
    }

    /// [`Session::submit_led`] on input someone other than the person sent:
    /// the stored row carries `by` (decision 0076 §1).
    ///
    /// # Errors
    ///
    /// As [`Session::submit`].
    pub async fn submit_led_by(
        harness: Arc<Harness>,
        publisher: Arc<Publisher>,
        turn: TurnId,
        input: orrery_proto::UserInput,
        cancel: CancellationToken,
        lead: Option<String>,
        by: orrery_proto::Origin,
    ) -> Result<Completed, orrery_kernel::KernelError> {
        publisher.turn_started(turn);
        publisher.ui_steerable(turn);
        // An empty lead is a turn nobody typed that draws no line (an
        // extension's `hidden` input, decision 0078 §2).
        if let Some(lead) = lead.as_deref().filter(|l| !l.is_empty()) {
            publisher.note(lead);
        }
        if let Some(loaded) = publisher.take_pending_load() {
            publish_skill_load(&publisher, &loaded);
        }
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
            .run_named_by(&turn.to_string(), input, by, cancel)
            .await;
        resumed.abort();
        match ran {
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
                    RunStop::BudgetExhausted {
                        detail: Some(detail),
                        ..
                    } => {
                        publisher.error("context.unfit", &unfit_message(detail), false);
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
                    // Left, not stopped (decision 0028): drawn as cut off by
                    // the harness going away; `--continue` carries it on.
                    RunStop::Closed { .. } => {
                        publisher.cancelled(turn, orrery_proto::CancelReason::Shutdown);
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
                publisher.flush_view().await;
                // The footer's context meter: the prompt the turn's last pass
                // sent, against the model's window. Only for a client that
                // draws chrome; `run -p` declares none and reads nothing.
                if publisher.declared() {
                    let used = match harness.store().turns_shared(harness.branch()).await {
                        Ok(rows) => last_prompt_tokens(&rows),
                        Err(_) => None,
                    };
                    publisher.ui_context(used, harness.context_window());
                    publisher.warn_near_compaction(
                        used,
                        harness.context_window(),
                        harness.kernel().config().compaction_at,
                    );
                }
                // Component data still waiting for its tick (dataUpdatesPerSec)
                // goes out inside the turn: `run -p` stops reading at its end.
                harness.ports().flush_components();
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
mod agent_calls_on_the_bus {
    use super::agent_call_event;
    use orrery_ext_api::events::EventKind;

    /// An ACP agent's own step reaches the bus as a tool's does, so a mod's
    /// `tool.after` rule fires on it: named by ACP's kind, marked external.
    #[test]
    fn an_agent_step_settles_as_a_tool_named_by_its_kind() {
        let call = orrery_proto::CallId::new();
        let done = agent_call_event(
            "settled",
            "main",
            "claude",
            call,
            ("execute", "Run make"),
            Some(true),
        );
        assert_eq!(done.kind, EventKind::Tool);
        assert_eq!(done.what, "settled");
        assert_eq!(done.detail["tool"], "claude.execute");
        assert_eq!(done.detail["outcome"], "ok");
        assert_eq!(done.detail["external"], true);
        assert_eq!(done.detail["title"], "Run make");
        let failed = agent_call_event("settled", "main", "claude", call, ("", "x"), Some(false));
        assert_eq!(failed.detail["tool"], "claude.other", "no kind is `other`");
        assert_eq!(failed.detail["outcome"], "failed");
        let started =
            agent_call_event("started", "sub-1", "claude", call, ("read", "Read a"), None);
        assert!(started.detail.get("outcome").is_none());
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
        publisher.ui_notice(
            crate::view::SETTINGS,
            orrery_proto::Node::new(orrery_proto::NodeKind::Overlay {}),
        );
        assert!(wire(&hub).contains("\"welcome\""), "the welcome is up");
        publisher.ui_echo(TurnId::new(), "/agents create reviewer");
        let doc = publisher
            .view
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .doc()
            .clone();
        assert!(
            !doc.nodes
                .contains_key(&orrery_proto::NodeId::new("welcome")),
            "a command closed it"
        );
        assert!(
            !doc.nodes
                .contains_key(&orrery_proto::NodeId::new(crate::view::SETTINGS)),
            "and what the settings said"
        );
    }

    fn wire(hub: &Hub) -> String {
        hub.attach(None)
            .unwrap_or_default()
            .iter()
            .map(|f| serde_json::to_string(f).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn task(
        id: &str,
        kind: orrery_proto::TaskKind,
        state: orrery_proto::TaskState,
        attached: bool,
    ) -> orrery_proto::TaskInfo {
        orrery_proto::TaskInfo {
            id: id.into(),
            kind,
            label: format!("{id} label"),
            state,
            started_ms: unix_ms() - 12_000,
            attached,
            agent: None,
            port: (kind == orrery_proto::TaskKind::Process).then_some(5173),
            log: None,
            pid: None,
            exit: None,
        }
    }

    /// Decisions 0027 and 0031: the indicator counts what runs by kind —
    /// every running agent, attached ones included, and every running
    /// process — each hidden at none; `/tasks` is the `tasks` element in the
    /// dock, listing every task with its agent, and goes when closed. No
    /// agents panel.
    #[test]
    fn the_indicator_counts_by_kind_and_tasks_opens_the_list() {
        use orrery_proto::{TaskKind, TaskState};
        let (hub, publisher) = declared();
        let mut tasks = vec![
            task("t1", TaskKind::Agent, TaskState::Running, true),
            task("t2", TaskKind::Agent, TaskState::Running, false),
            task("t3", TaskKind::Process, TaskState::Running, false),
            task("t4", TaskKind::Process, TaskState::Lost, false),
            task("t5", TaskKind::Agent, TaskState::Done, false),
        ];
        tasks[1].agent = Some("sub-1".into());
        publisher.ui_tasks(&tasks);
        let doc = || {
            publisher
                .view
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .doc()
                .clone()
        };
        let footer =
            |d: &orrery_proto::UiDoc| match &d.nodes[&orrery_proto::NodeId::new("footer")].kind {
                orrery_proto::NodeKind::Footer { tasks, agents, .. } => (*agents, *tasks),
                _ => panic!("the footer"),
            };
        assert_eq!(
            footer(&doc()),
            (Some(2), Some(1)),
            "2 agents, the attached one counted; 1 process, the lost one not"
        );
        assert!(
            !doc().nodes.contains_key(&orrery_proto::NodeId::new(TASKS)),
            "closed until asked"
        );

        publisher.ui_tasks_open(&tasks);
        let d = doc();
        let orrery_proto::NodeKind::Element { el, props } =
            &d.nodes[&orrery_proto::NodeId::new(TASKS)].kind
        else {
            panic!("an element")
        };
        assert_eq!(el, "tasks");
        let ids: Vec<&str> = props["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            ["t1", "t2", "t3", "t4", "t5"],
            "every task, attached included: {props}"
        );
        assert_eq!(props["items"][0]["attached"], true);
        assert_eq!(
            props["items"][1]["agent"], "sub-1",
            "an agent's row names its agent for view.switch"
        );
        assert_eq!(props["items"][2]["kind"], "process");
        assert_eq!(props["items"][2]["state"], "running");
        assert_eq!(props["items"][2]["port"], 5173);
        assert_eq!(props["items"][2]["age"], "12s");
        assert_eq!(props["items"][3]["state"], "lost");
        assert!(props["cursor"].is_null());

        publisher.ui_tasks(&tasks[3..]);
        assert_eq!(footer(&doc()), (None, None), "hidden at none");
        publisher.ui_tasks(&tasks[2..3]);
        assert_eq!(footer(&doc()), (None, Some(1)), "processes alone");
        publisher.ui_tasks_close();
        assert!(!doc().nodes.contains_key(&orrery_proto::NodeId::new(TASKS)));
        assert!(!wire(&hub).contains(r#""el":"agents""#), "no agents panel");
    }

    /// Decision 0031 §3, §5: `view.switch` names an agent, a task, or main.
    #[test]
    fn view_switch_reads_an_agent_a_task_or_main() {
        use serde_json::json;
        assert_eq!(
            ViewTarget::of(&json!({ "agent": "sub-1", "task": "t1" })),
            Some(ViewTarget::Agent("sub-1".into()))
        );
        assert_eq!(
            ViewTarget::of(&json!({ "task": "t3" })),
            Some(ViewTarget::Task("t3".into()))
        );
        assert_eq!(
            ViewTarget::of(&json!("sub-2")),
            Some(ViewTarget::Agent("sub-2".into()))
        );
        assert_eq!(
            ViewTarget::of(&json!({ "agent": "main" })),
            Some(ViewTarget::Main)
        );
        assert_eq!(ViewTarget::of(&json!({})), None);
        assert_eq!(ViewTarget::of(&json!({ "agent": "" })), None);
    }

    /// Decision 0031 §4: `view.switch` closes the list and the view covers
    /// the thread — the `agentview` element in the overlay, drawn when the
    /// view loop has its props; the input's label names the agent typing
    /// goes to; the switcher lists main and every agent, the one on screen
    /// named. A process's log is read-only. `main` takes the view away and
    /// the input is a plain prompt again. A redraw with nothing new sends
    /// nothing, and props for a view the person left are dropped.
    #[test]
    fn view_switch_covers_the_thread_labels_the_input_and_names_the_view() {
        use orrery_proto::{NodeId, NodeKind, TaskKind, TaskState};
        let (hub, publisher) = declared();
        let mut tasks = vec![
            task("t1", TaskKind::Agent, TaskState::Running, false),
            task("t2", TaskKind::Agent, TaskState::Done, true),
            task("t3", TaskKind::Process, TaskState::Running, false),
        ];
        tasks[0].agent = Some("dir-finder-1".into());
        tasks[1].agent = Some("code-reviewer-1".into());
        publisher.ui_tasks(&tasks);
        let doc = || {
            publisher
                .view
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .doc()
                .clone()
        };
        let footer = |d: &orrery_proto::UiDoc| match &d.nodes[&NodeId::new("footer")].kind {
            NodeKind::Footer { views, view, .. } => (views.clone(), view.clone()),
            _ => panic!("the footer"),
        };
        assert_eq!(
            footer(&doc()),
            (vec!["main".to_owned(), "dir-finder-1".into()], None),
            "main and the agent that runs, not the finished one (decision 0033 §1); main's on screen"
        );
        publisher.ui_tasks_open(&tasks);
        let target = ViewTarget::Agent("dir-finder-1".into());
        publisher.view_switch(&target);
        let d = doc();
        assert!(
            !d.nodes.contains_key(&NodeId::new(TASKS)),
            "the list closed"
        );
        assert_eq!(
            footer(&d).1.as_deref(),
            Some("dir-finder-1"),
            "the switcher names the view"
        );
        let NodeKind::Input {
            label,
            placeholder,
            mode,
            ..
        } = &d.nodes[&NodeId::new("input")].kind
        else {
            panic!("input")
        };
        assert_eq!(
            label.as_deref(),
            Some("to dir-finder-1"),
            "the label names who typing goes to"
        );
        assert!(placeholder.contains("steer") && *mode == orrery_proto::InputMode::Prompt);
        publisher.ui_input_prompt();
        let NodeKind::Input { label, .. } = &doc().nodes[&NodeId::new("input")].kind else {
            panic!("input")
        };
        assert_eq!(
            label.as_deref(),
            Some("to dir-finder-1"),
            "a turn settling keeps the view's label"
        );

        let props = serde_json::json!({ "kind": "agent", "id": "dir-finder-1", "name": "dir-finder-1", "state": "running", "age": "3m", "turns": 8, "items": [] });
        publisher.draw_view(&target, props.clone());
        let d = doc();
        let NodeKind::Element { el, props: drawn } =
            &d.nodes[&NodeId::new(crate::agent_view::NODE)].kind
        else {
            panic!("the view")
        };
        assert_eq!((el.as_str(), drawn), ("agentview", &props));
        assert_eq!(
            d.nodes[&NodeId::new("overlay")].children,
            [NodeId::new(crate::agent_view::NODE)],
            "it covers the thread"
        );
        let frames = wire(&hub).lines().count();
        publisher.draw_view(&target, props.clone());
        assert_eq!(
            wire(&hub).lines().count(),
            frames,
            "nothing new, nothing sent"
        );
        publisher.draw_view(&ViewTarget::Agent("code-reviewer-1".into()), props.clone());
        assert_eq!(
            wire(&hub).lines().count(),
            frames,
            "props for a view not on screen are dropped"
        );

        publisher.view_switch(&ViewTarget::Task("t3".into()));
        let d = doc();
        let NodeKind::Input { mode, label, .. } = &d.nodes[&NodeId::new("input")].kind else {
            panic!("input")
        };
        assert_eq!(
            (*mode, label.as_deref()),
            (orrery_proto::InputMode::Disabled, Some("log")),
            "a log is read-only"
        );
        assert_eq!(
            footer(&d).0.last().map(String::as_str),
            Some("t3"),
            "an open log joins the switcher"
        );

        publisher.view_switch(&ViewTarget::Main);
        let d = doc();
        assert!(
            !d.nodes.contains_key(&NodeId::new(crate::agent_view::NODE)),
            "main's thread is back"
        );
        assert_eq!(
            footer(&d),
            (vec!["main".to_owned(), "dir-finder-1".into()], None),
            "the log left with its view"
        );
        assert!(matches!(
            &d.nodes[&NodeId::new("input")].kind,
            NodeKind::Input { label: None, .. }
        ));
        publisher.ui_tasks(&tasks[2..]);
        assert_eq!(
            footer(&doc()).0,
            Vec::<String>::new(),
            "only main's: no switcher"
        );
    }

    /// Decision 0033 §1–§2: the switcher holds main, the agents that run and
    /// the view on screen, each with its state. An agent that finishes while
    /// its view is open stays, in its place, `done`; one that ends while
    /// nobody looks goes at once; leaving a finished agent's view takes it
    /// out. Budget stops and kills are `failed`, a person's stop `stopped`.
    #[test]
    fn the_switcher_holds_what_runs_and_the_open_view_with_their_states() {
        use orrery_proto::{NodeId, NodeKind, TaskKind, TaskState, ViewState};
        let (_hub, publisher) = declared();
        let doc = || {
            publisher
                .view
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .doc()
                .clone()
        };
        let footer = || match &doc().nodes[&NodeId::new("footer")].kind {
            NodeKind::Footer {
                views,
                view,
                view_states,
                ..
            } => (views.clone(), view.clone(), view_states.clone()),
            _ => panic!("the footer"),
        };
        let agent = |id: &str, name: &str, state| {
            let mut t = task(id, TaskKind::Agent, state, false);
            t.agent = Some(name.into());
            t
        };
        let states = |pairs: &[(&str, ViewState)]| {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), *v))
                .collect::<std::collections::BTreeMap<_, _>>()
        };

        let mut tasks = vec![
            agent("t1", "sub-1", TaskState::Running),
            agent("t2", "sub-2", TaskState::Running),
        ];
        publisher.ui_tasks(&tasks);
        publisher.view_switch(&ViewTarget::Agent("sub-1".into()));
        assert_eq!(
            footer(),
            (
                vec!["main".to_owned(), "sub-1".into(), "sub-2".into()],
                Some("sub-1".into()),
                states(&[("sub-1", ViewState::Running), ("sub-2", ViewState::Running)])
            )
        );

        tasks[0].state = TaskState::Done;
        publisher.ui_tasks(&tasks);
        let (views, _, st) = footer();
        assert_eq!(
            views,
            ["main", "sub-1", "sub-2"],
            "finished while open: it stays, in its place"
        );
        assert_eq!(st["sub-1"], ViewState::Done);

        tasks[1].state = TaskState::Failed;
        publisher.ui_tasks(&tasks);
        assert_eq!(
            footer().0,
            ["main", "sub-1"],
            "ended while nobody looked: gone at once"
        );

        tasks.push(agent("t3", "sub-3", TaskState::Running));
        publisher.ui_tasks(&tasks);
        publisher.view_switch(&ViewTarget::Agent("sub-3".into()));
        assert_eq!(
            footer().0,
            ["main", "sub-3"],
            "leaving a finished agent's view takes it out"
        );

        tasks[2].state = TaskState::Stopped;
        publisher.ui_tasks(&tasks);
        assert_eq!(
            footer().2,
            states(&[("sub-3", ViewState::Stopped)]),
            "stopped by a person"
        );
        tasks[2].state = TaskState::Killed;
        publisher.ui_tasks(&tasks);
        assert_eq!(
            footer().2,
            states(&[("sub-3", ViewState::Failed)]),
            "a kill is a failure"
        );

        publisher.view_switch(&ViewTarget::Agent("sub-2".into()));
        assert_eq!(
            footer().0,
            ["main", "sub-2"],
            "a finished agent is reached again from the list"
        );
        assert_eq!(footer().2, states(&[("sub-2", ViewState::Failed)]));

        publisher.view_switch(&ViewTarget::Main);
        assert_eq!(
            footer(),
            (Vec::new(), None, states(&[])),
            "nothing runs, main's on screen: no switcher"
        );
        let wire = serde_json::to_value(&doc().nodes[&NodeId::new("footer")]).unwrap();
        assert!(
            wire.get("view_states").is_none(),
            "absent when empty: {wire}"
        );
    }

    /// Decision 0025 with 0026: an attached agent's block is drawn when its
    /// spawn is asked for, before the brief; one that never starts says why
    /// under the same id. A background agent has no block.
    #[test]
    fn an_attached_agents_block_is_drawn_before_its_brief() {
        let (hub, publisher) = declared();
        publisher.agent_starting("code-reviewer-1", "main", true);
        publisher.agent_starting("sub-1", "main", false);
        publisher.agent_not_started("code-reviewer-1", "the brief failed");
        let got = wire(&hub);
        let id = orrery_ext_api::offer::surface_id("code-reviewer-1").to_string();
        assert_eq!(
            got.matches(&format!("/surfaces/{id}")).count(),
            2,
            "drawn, then replaced: {got}"
        );
        assert!(
            got.contains("writing its brief") && got.contains("the brief failed"),
            "{got}"
        );
        assert!(
            !got.contains(&orrery_ext_api::offer::surface_id("sub-1").to_string()),
            "a background agent has no block"
        );
    }

    /// Decision 0029, interactive: a budget stop names the limit, the flag
    /// and the config key, as `run -p`'s does.
    #[test]
    fn a_budget_stop_names_the_flag_and_the_key() {
        let turns = stopped_by(orrery_proto::BudgetKind::Turns);
        assert!(
            turns.contains("turns limit")
                && turns.contains("--max-turns")
                && turns.contains("[budget] maxTurns"),
            "{turns}"
        );
        let usd = stopped_by(orrery_proto::BudgetKind::Usd);
        assert!(
            usd.contains("cost limit")
                && usd.contains("--budget")
                && usd.contains("[budget] maxUsd"),
            "{usd}"
        );
    }

    /// Decision 0014 §6: while agents close, the status says so.
    #[test]
    fn closing_agents_are_said_in_the_status() {
        let (hub, publisher) = declared();
        publisher.ui_agents_note(Some("closing 2 agents… esc again to force".into()));
        assert!(wire(&hub).contains("closing 2 agents… esc again to force"));
    }

    fn prompt() -> orrery_proto::ConsentPrompt {
        orrery_proto::ConsentPrompt {
            id: orrery_proto::PromptId::new(),
            subject: orrery_proto::Subject::Agent,
            capabilities: Vec::new(),
            reason: "`write(./docs/**)` asks before `write(docs/a.md)`".into(),
            rule: None,
            surface: None,
        }
    }

    /// Plan 37: an unanswered prompt resolves to a timeout at its deadline,
    /// and the settlement goes out live so every client drops the bar.
    #[tokio::test]
    async fn an_unanswered_prompt_times_out_and_is_announced() {
        use orrery_policy::{Asked, Prompter};
        let publisher = Arc::new(Publisher::new(Hub::new("t")));
        let mut client = publisher.hub().subscribe(std::time::Duration::ZERO);
        let prompter = HubPrompter::new(publisher.clone(), "interactive");
        let asked = prompter.ask(&prompt(), 60).await;
        assert_eq!(asked, Asked::TimedOut);
        let mut seen = String::new();
        while !client.is_idle() {
            for f in client.next_batch().await.unwrap() {
                seen.push_str(&serde_json::to_string(&f).unwrap());
            }
        }
        assert!(
            seen.contains("orrery.consent.request") && seen.contains("orrery.consent.resolved"),
            "{seen}"
        );
    }

    /// The first answer on the hub settles it.
    #[tokio::test]
    async fn an_answer_on_the_hub_settles_the_prompt() {
        use orrery_policy::{Asked, Prompter};
        let publisher = Arc::new(Publisher::new(Hub::new("t")));
        let prompter = HubPrompter::new(publisher.clone(), "interactive");
        let hub = publisher.hub().clone();
        let p = prompt();
        let id = p.id;
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            hub.answer(id, orrery_proto::ConsentAnswerKind::AllowAlways);
        });
        assert_eq!(
            prompter.ask(&p, 10_000).await,
            Asked::Answered(orrery_proto::ConsentAnswerKind::AllowAlways)
        );
    }

    /// Decision 0041 §2-3, plan 36 task 9: a client attached that cannot answer
    /// (no consent screen, or no grant) is denied at once, naming why; one
    /// that can is asked; the client leaving takes it off the board.
    #[tokio::test]
    async fn an_attached_client_without_a_consent_screen_denies_at_once() {
        use orrery_policy::{Asked, Prompter};
        let publisher = Arc::new(Publisher::new(Hub::new("t")));
        let prompter = HubPrompter::new(publisher.clone(), "interactive");
        let guard = publisher
            .answerers()
            .register(Err("client \"acme\" has no consent screen".to_owned()));
        let Asked::Nobody(why) = prompter.ask(&prompt(), 60_000).await else {
            panic!("an unable client leaves nobody to answer")
        };
        assert!(
            why.contains("no attached client can answer consent")
                && why.contains("client \"acme\" has no consent screen"),
            "{why}"
        );
        drop(guard);
        assert_eq!(
            prompter.ask(&prompt(), 40).await,
            Asked::TimedOut,
            "with nobody registered the interactive holder asks as before"
        );
    }

    /// A node with nobody attached waits for someone (found running the web
    /// app against the stack: the tool failed at once): the prompt is open,
    /// the session reads `waiting`, and the deadline ends it.
    #[tokio::test]
    async fn a_node_with_nobody_attached_holds_the_prompt_until_its_deadline() {
        use orrery_policy::{Asked, Prompter};
        let publisher = Arc::new(Publisher::new(Hub::new("t")));
        let prompter = HubPrompter::new(publisher.clone(), "node");
        let hub = publisher.hub().clone();
        let asking = tokio::spawn(async move { prompter.ask(&prompt(), 300).await });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert!(
            hub.needs_you(),
            "the prompt is open while nobody is attached"
        );
        assert_eq!(asking.await.unwrap(), Asked::TimedOut);
    }

    /// Found in the real-app run: a run cancelled while its consent prompt
    /// was open left the bar up on every client until the deadline. The
    /// kernel drops the wait (a `select!` on the call's token); dropping it
    /// settles the prompt as denied by `cancelled`, announced live.
    #[tokio::test]
    async fn a_cancel_while_asking_settles_the_prompt_as_cancelled() {
        use orrery_policy::Prompter;
        let publisher = Arc::new(Publisher::new(Hub::new("t")));
        let mut client = publisher.hub().subscribe(std::time::Duration::ZERO);
        let prompter = HubPrompter::new(publisher.clone(), "interactive");
        let hub = publisher.hub().clone();
        let p = prompt();
        let id = p.id.to_string();
        let cancel = tokio_util::sync::CancellationToken::new();
        let stop = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            stop.cancel();
        });
        tokio::select! {
            biased;
            () = cancel.cancelled() => {}
            _ = prompter.ask(&p, 60_000) => panic!("the prompt waits for an answer"),
        }
        let entry = hub.consent_state(&id).expect("the prompt is on the ledger");
        assert_eq!(
            entry.answer,
            Some((orrery_proto::ConsentAnswerKind::Deny, "cancelled"))
        );
        assert!(!hub.needs_you(), "nothing is open once the run stopped");
        let mut seen = String::new();
        while !client.is_idle() {
            for f in client.next_batch().await.unwrap() {
                seen.push_str(&serde_json::to_string(&f).unwrap());
            }
        }
        assert!(
            seen.contains("orrery.consent.resolved") && seen.contains("\"by\":\"cancelled\""),
            "{seen}"
        );
        assert!(hub.consent_cancelled(&id).is_none(), "settled once");
    }

    /// Decision 0041 §3: a `run` and an empty `serve` have nobody to answer.
    #[tokio::test]
    async fn nobody_able_to_answer_is_denied_at_once_naming_why() {
        use orrery_policy::{Asked, Prompter};
        for holder in ["run", "serve"] {
            let publisher = Arc::new(Publisher::new(Hub::new("t")));
            let prompter = HubPrompter::new(publisher, holder);
            let Asked::Nobody(why) = prompter.ask(&prompt(), 60_000).await else {
                panic!("{holder} has nobody")
            };
            assert!(
                why.contains("no attached client can answer consent"),
                "{why}"
            );
        }
    }
}

#[cfg(test)]
mod compact_marker {
    use orrery_kernel::{CompactBy, ContextEvent, TopReason};
    use serde_json::json;

    use super::*;

    fn props(compactor: Option<&str>, by: CompactBy, prompt: Option<&str>) -> serde_json::Value {
        marker_props(
            compactor,
            by,
            prompt.map(str::to_owned),
            "1 turns".into(),
            "s".into(),
        )
    }

    /// Decision 0120 §8: a named compactor does not hide who asked.
    #[test]
    fn a_named_compactor_keeps_who_asked_and_the_prompt() {
        let p = props(Some("mine"), CompactBy::Person, Some("keep it"));
        assert_eq!(p["who"], "mine");
        assert_eq!(
            p["lines"],
            json!([
                { "label": "asked", "text": "by you" },
                { "label": "focus", "text": "keep it" },
            ])
        );
    }

    /// The label says where the prompt went: only a person's or an extension's
    /// reaches the top.
    #[test]
    fn the_prompt_is_shown_for_whoever_gave_it() {
        let model = props(None, CompactBy::Model, Some("x"));
        assert_eq!(model["who"], "by the agent");
        assert_eq!(model["lines"], json!([{ "label": "prompt", "text": "x" }]));
        let ext = props(None, CompactBy::Extension, Some("x"));
        assert_eq!(ext["lines"], json!([{ "label": "focus", "text": "x" }]));
        let blank = props(None, CompactBy::Person, Some("  "));
        assert_eq!(blank["lines"], json!([]));
    }

    /// The rebuilt top lands on the marker it belongs to, once.
    #[test]
    fn the_rebuilt_top_joins_the_marker_once() {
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
        let last = std::sync::Mutex::new(None);
        let top = || ContextEvent::TopChanged {
            reason: TopReason::Checkpoint,
            sections: vec!["base".into(), "focus".into()],
        };
        let rows = || {
            hub.attach(None)
                .unwrap_or_default()
                .iter()
                .map(|f| serde_json::to_string(f).unwrap_or_default())
                .collect::<String>()
                .matches("top rebuilt")
                .count()
        };
        // A resumed session's rebuild has no marker to join.
        context_notice(&publisher, None, None, &last, top());
        assert_eq!(rows(), 0);
        context_notice(
            &publisher,
            None,
            None,
            &last,
            ContextEvent::Compacted {
                by: CompactBy::Person,
                prompt: None,
                turns: 1,
                before: 10,
                after: 1,
                summary: "s".into(),
            },
        );
        context_notice(&publisher, None, None, &last, top());
        assert_eq!(rows(), 1);
        context_notice(&publisher, None, None, &last, top());
        assert_eq!(rows(), 1, "the next rebuild is not this marker's");
    }
}

#[cfg(test)]
mod context_meter {
    use super::*;

    fn row(kind: TurnKind) -> TurnRow {
        TurnRow {
            id: TurnId::new(),
            branch: BranchId::new(),
            seq: orrery_proto::Seq(0),
            kind,
            created_at: 0,
        }
    }

    fn pass(input_tokens: u64) -> TurnRow {
        row(TurnKind::Assistant {
            by: orrery_proto::Origin::Main,
            content: Vec::new(),
            usage: Usage {
                input_tokens,
                output_tokens: 7,
                ..Usage::default()
            },
        })
    }

    fn prompt() -> TurnRow {
        row(TurnKind::User {
            by: orrery_proto::Origin::Person,
            input: orrery_proto::UserInput::text("hi"),
        })
    }

    #[test]
    fn the_meter_reads_the_newest_turns_last_pass_not_the_turns_sum() {
        // Three passes of one turn: the context the model saw last is the
        // last pass's prompt, not 1_000 + 1_400 + 1_900.
        let rows = [
            prompt(),
            pass(600),
            prompt(),
            pass(1_000),
            pass(1_400),
            pass(1_900),
        ];
        assert_eq!(last_prompt_tokens(&rows), Some(1_900));
        // A newest turn that made no pass says nothing: the last reading stays.
        assert_eq!(last_prompt_tokens(&[prompt(), pass(600), prompt()]), None);
        assert_eq!(last_prompt_tokens(&[]), None);
    }
}

/// Plan 40 W3.3: what an extension asks of the screen (decision 0083 §2–3).
#[cfg(test)]
mod ext_ui {
    use orrery_ext_api::wire::{NotifyLevel, Shown};
    use orrery_harness::facades::UiPort;

    use super::*;
    use orrery_proto::NodeId;

    fn wire(hub: &Hub) -> String {
        hub.attach(None)
            .unwrap_or_default()
            .iter()
            .map(|f| serde_json::to_string(f).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n")
    }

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

    fn doc(publisher: &Publisher) -> orrery_proto::UiDoc {
        publisher
            .view
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .doc()
            .clone()
    }

    fn toasts(publisher: &Publisher) -> Vec<orrery_proto::ui::Notice> {
        match doc(publisher)
            .nodes
            .get(&NodeId::new(orrery_proto::ui::NOTICES))
            .map(|n| &n.kind)
        {
            Some(orrery_proto::NodeKind::Element { el, props }) => {
                assert_eq!(el, "toast");
                serde_json::from_value::<orrery_proto::ui::Notices>(props.clone())
                    .unwrap()
                    .toasts
            }
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_notice_is_the_hosts_toast_latest_first_and_dismissable() {
        let (_hub, publisher) = declared();
        publisher.notify("git", NotifyLevel::Info, "fetched");
        publisher.notify("git", NotifyLevel::Warn, "3 behind");
        let shown = toasts(&publisher);
        assert_eq!(shown.len(), 2);
        assert_eq!(
            (shown[0].text.as_str(), shown[0].source.as_str()),
            ("3 behind", "git")
        );
        assert_eq!(shown[0].level, orrery_proto::ui::NoticeLevel::Warn);
        assert!(
            doc(&publisher).nodes[&NodeId::new("root")]
                .children
                .contains(&NodeId::new("notices"))
        );
        let first = shown[1].id.clone();
        assert!(publisher.dismiss_notice(&first));
        assert!(!publisher.dismiss_notice(&first), "gone already");
        assert!(publisher.dismiss_notice(&shown[0].id.clone()));
        assert!(
            !doc(&publisher).nodes.contains_key(&NodeId::new("notices")),
            "the last one dismissed takes the node out"
        );
    }

    #[test]
    fn a_status_segment_set_before_the_screen_is_drawn_when_it_is_declared() {
        // An extension's first `ext/load` runs before the client declares its screen.
        let early = Publisher::new(Hub::new("test"));
        early.status("ci", "run", Some("passing"));
        let (_hub, declared) = declared();
        let view = declared.view.lock().unwrap().take().unwrap();
        early.declare(view);
        let segments = doc(&early).nodes.values().find_map(|n| match &n.kind {
            orrery_proto::NodeKind::Footer { ext_status, .. } => Some(ext_status.clone()),
            _ => None,
        });
        assert_eq!(segments.expect("a footer")[0].text, "passing");
    }

    #[test]
    fn a_status_segment_keeps_its_latest_text_and_goes_when_cleared() {
        let (_hub, publisher) = declared();
        let segments = |p: &Publisher| match &doc(p).nodes[&NodeId::new("footer")].kind {
            orrery_proto::NodeKind::Footer { ext_status, .. } => ext_status.clone(),
            _ => panic!("the footer"),
        };
        publisher.status("git", "branch", Some("main"));
        publisher.status("git", "branch", Some("dev"));
        publisher.status("ci", "run", Some("passing"));
        let now = segments(&publisher);
        assert_eq!(now.len(), 2);
        assert_eq!((now[0].ext.as_str(), now[0].text.as_str()), ("git", "dev"));
        publisher.status("git", "branch", None);
        assert_eq!(segments(&publisher).len(), 1);
    }

    #[test]
    fn with_no_screen_a_notice_is_a_frame_for_the_json_stream() {
        let hub = Hub::new("test");
        let publisher = Publisher::new(hub.clone());
        publisher.notify("git", NotifyLevel::Error, "push refused");
        let frames = wire(&hub);
        assert!(
            frames.contains("orrery.notice") && frames.contains("push refused"),
            "{frames}"
        );
        assert!(
            !frames.contains("orrery.state.changed"),
            "its own event, not a watch: {frames}"
        );
        assert!(frames.contains("\"error\""), "{frames}");
    }

    #[test]
    fn input_an_extension_sends_is_drawn_as_its_own_or_not_at_all() {
        let (hub, publisher) = declared();
        publisher.shown("git", "rebase onto main", &Shown::Message);
        publisher.shown("git", "secret", &Shown::Hidden);
        let frames = wire(&hub);
        assert!(frames.contains("git · rebase onto main"), "{frames}");
        assert!(!frames.contains("secret"), "hidden is not drawn");
    }

    /// A component as the host sends it (decision 0092 §4): a custom
    /// `orrery.component` surface whose fallback is the text form.
    fn component(failed: u64) -> (orrery_proto::Placed, Surface) {
        let placed: orrery_proto::Placed = serde_json::from_value(
            serde_json::json!({ "id": "runs", "placement": "pane.right", "owner": "ext:ci" }),
        )
        .unwrap();
        let surface = Surface::new(orrery_proto::SurfaceKind::Custom {
            kind: orrery_proto::ui::COMPONENT_KIND.to_owned(),
            payload: serde_json::json!({ "component": "ci.runs", "data": "/data/ext:ci/runs", "value": { "failed": failed } }),
            fallback: Some(Box::new(Surface::new(orrery_proto::SurfaceKind::Text {
                value: format!("{failed} failed"),
                style: None,
            }))),
        });
        (placed, surface)
    }

    fn add(path: &str, value: serde_json::Value) -> orrery_proto::UiOp {
        orrery_proto::UiOp::Add {
            path: path.to_owned(),
            value,
        }
    }

    /// Plan 42 W2.5: a shown component is its structure under
    /// `/ui/components`, a `component` node naming it and its data, and its
    /// data at `/data/<owner>/<id>`; a client joining late gets all three;
    /// hiding it takes the data too.
    #[test]
    fn a_shown_component_is_a_node_its_structure_and_its_data() {
        let (hub, publisher) = declared();
        let structure = serde_json::json!({ "type": "text", "value": "${/failed} failed" });
        publisher.structure("ci.runs", &structure);
        let (placed, surface) = component(2);
        publisher.component(
            placed.clone(),
            surface,
            vec![add("/data/ext:ci/runs", serde_json::json!({ "failed": 2 }))],
        );

        let drawn = doc(&publisher);
        assert_eq!(drawn.components["ci.runs"], structure);
        let node = &drawn.nodes[&NodeId::new(orrery_proto::placed_node("ext:ci", "runs"))];
        assert!(
            matches!(&node.kind, orrery_proto::NodeKind::Component { component, data }
                if component == "ci.runs" && data == "/data/ext:ci/runs"),
            "{node:?}"
        );
        let frames = wire(&hub);
        // The first `add` brings its parents: a stock client has no `/data` yet.
        assert!(
            frames.contains(r#""path":"/data","value":{"ext:ci":{"runs":{"failed":2}}}"#),
            "{frames}"
        );
        assert!(
            frames.contains("orrery.placed") && frames.contains("2 failed"),
            "the text form rides too: {frames}"
        );

        // A change patches the data; the node stays as it was.
        let (placed, surface) = component(5);
        let before = drawn.nodes.clone();
        publisher.component(
            placed,
            surface,
            vec![orrery_proto::UiOp::Replace {
                path: "/data/ext:ci/runs/failed".into(),
                value: serde_json::json!(5),
            }],
        );
        assert_eq!(doc(&publisher).nodes, before, "a data change is no ui op");
        let late = hub.join(None).snapshot.expect("a declared screen");
        let orrery_agui::AguiEvent::StateSnapshot { snapshot } = &late.event else {
            panic!("{late:?}")
        };
        assert_eq!(
            snapshot["data"]["ext:ci"]["runs"]["failed"], 5,
            "{snapshot}"
        );
        assert_eq!(snapshot["ui"]["components"]["ci.runs"], structure);

        // Declared again (a resume): the structure and the data come along.
        let (_, again) = declared();
        let view = again.view.lock().unwrap().take().unwrap();
        publisher.declare(view);
        assert_eq!(doc(&publisher).components["ci.runs"], structure);

        publisher.unplace("ext:ci", "runs");
        let gone = hub.join(None).snapshot.expect("a declared screen");
        let orrery_agui::AguiEvent::StateSnapshot { snapshot } = &gone.event else {
            panic!("{gone:?}")
        };
        assert!(
            snapshot.get("data").is_none(),
            "the last instance takes `/data` with it: {snapshot}"
        );
    }

    /// `run -p`, `--json`: with no screen the data still goes out, and the
    /// placement carries the text form.
    #[test]
    fn with_no_screen_a_component_is_data_and_its_text_form() {
        let hub = Hub::new("test");
        let publisher = Publisher::new(hub.clone());
        let (placed, surface) = component(3);
        publisher.component(
            placed,
            surface,
            vec![add("/data/ext:ci/runs", serde_json::json!({ "failed": 3 }))],
        );
        let frames = wire(&hub);
        assert!(
            frames.contains("STATE_DELTA") && frames.contains(r#""path":"/data""#),
            "{frames}"
        );
        assert!(frames.contains("3 failed"), "{frames}");
    }

    #[test]
    fn data_ops_bring_missing_parents_and_removal_takes_empty_ones() {
        let mut state = serde_json::json!({});
        let ops = data_apply(
            &mut state,
            vec![add("/data/ext:a/x", serde_json::json!({ "n": 1 }))],
        );
        assert_eq!(
            ops,
            [add(
                "/data",
                serde_json::json!({ "ext:a": { "x": { "n": 1 } } })
            )]
        );
        let ops = data_apply(
            &mut state,
            vec![add("/data/ext:b/y", serde_json::json!({}))],
        );
        assert_eq!(ops, [add("/data/ext:b", serde_json::json!({ "y": {} }))]);
        let ops = data_apply(
            &mut state,
            vec![add("/data/ext:b/z", serde_json::json!({}))],
        );
        assert_eq!(
            ops,
            [add("/data/ext:b/z", serde_json::json!({}))],
            "the parent is there"
        );
        assert_eq!(
            data_remove(&mut state, "/data/ext:b/y"),
            [orrery_proto::UiOp::Remove {
                path: "/data/ext:b/y".into()
            }]
        );
        assert_eq!(
            data_remove(&mut state, "/data/ext:b/z"),
            [orrery_proto::UiOp::Remove {
                path: "/data/ext:b".into()
            }]
        );
        assert_eq!(
            data_remove(&mut state, "/data/ext:a/x"),
            [orrery_proto::UiOp::Remove {
                path: "/data".into()
            }]
        );
        assert_eq!(state, serde_json::json!({}));
        assert!(
            data_remove(&mut state, "/data/ext:a/x").is_empty(),
            "nothing there, no op"
        );
    }
}
