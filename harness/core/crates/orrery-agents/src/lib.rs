//! The agent tree of a run (decisions 0008, 0009, 0011; invariant 13).
//!
//! ```text
//!  RUN  (the main agent's kernel run)
//!  ├─ main      Busy · open        inbox = the run's inbox
//!  │   ├─ sub-1 Busy · focused     its own branch, inbox, budget share
//!  │   └─ sub-2 Waiting on sub-1   suspended: no model call
//!  └─ locks · claims · the wait-for graph · the message log
//! ```
//!
//! # What this crate makes true, whoever orchestrates
//!
//! - **A child never holds more than its parent.** Tools, grant, limits and
//!   budget are each narrowed at [`Agents::spawn`]; a request that would widen
//!   one is refused, naming it.
//! - **Nothing waits for ever, and nothing polls.** `ask`, `wait_for` and
//!   locks suspend the waiting agent's run inside one tool call; every wait has
//!   a timeout; a cycle of waits fails every wait in it.
//! - **Every message passes a router, availability and locks**, and is logged.
//! - **Cancelling an agent cancels its subtree.** A sub-agent's run stays
//!   open while its children work (a hold); main's does not (decision 0032):
//!   its turn ends, the children carry on, and a child's outcome joins main's
//!   run in flight or starts its next one through the host's [`MainWaker`].

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod budget;
pub mod graph;
pub mod limits;
pub mod report;
pub mod router;
pub mod tasks;
pub mod tools;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use orrery_kernel::{Hold, Inbox, Kernel, Ledger, TurnInput};
use orrery_proto::{
    AgentInfo, AgentScope, AgentStatus, Availability, BranchId, Budget, GrantSpec, InputSource,
    MessageMode, RunStop, SendTarget, SessionId, Subject, UserInput,
};
use orrery_session::{SessionStore, TurnKind};
use parking_lot::{Mutex, RwLock};
use tokio::sync::{Semaphore, oneshot, watch};
use tokio_util::sync::CancellationToken;

pub use graph::WaitGraph;
pub use limits::{AgentLimits, Timing};
pub use report::{AgentOutcome, DEFAULT_CHECK_IN, Inspection, OutcomeKind, WaitReport, Woke};
pub use router::{DefaultRouter, Envelope, Route, Router, RunView, SiblingsViaParent};
pub use tasks::{
    EXT as TASKS_EXT, LaunchRequest, Launched, Launcher, Process, TaskEvent, TaskSink, Tasks,
    WithTaskTools,
};
pub use tools::{AgentTools, EXT as TOOLS_EXT, WithAgentTools};

/// The main agent's id.
pub const MAIN: &str = "main";

tokio::task_local! {
    /// The extension a spawn is made for (decision 0014 §6): set by the host
    /// around an extension's call, read by [`Agents::spawn`].
    pub static SPAWN_OWNER: String;
    /// Whether the agent is attached (decisions 0014 §3, 0021): its creator
    /// waits for it, so its report is kept for that wait, never queued.
    pub static SPAWN_ATTACHED: bool;
}

/// Core's brief prompt (decision 0026): what a `Summary` spawn writes its
/// brief with when the extension that asked gave none. The bare minimum —
/// the task, what it owns, what not to touch, how to report — and nothing
/// about other agents: the producer reconciles their results.
pub const DEFAULT_BRIEF_PROMPT: &str = "You are writing the brief a new agent starts from. \
It sees nothing of this conversation: only its own instructions, your brief and its task. \
Write only what it needs, in a few short lines:
- The task: what to do, and what done looks like.
- What it owns: the files or areas it works in.
- What not to touch.
- How to report: what to say when it is done.
- When to stop: when the task counts as done, and when to give up and say what it found.
Leave out everything else, including what any other agent is doing. \
Write the brief itself, addressed to the agent, with no preamble. \
It gets 16 turns unless a limit was asked for. Only when the task or the spawn call asked for \
a turn or cost limit, end with one line `budget: max_turns=<n>` (or `max_usd=<dollars>`, or both) \
stating that limit; never pick a limit on your own.";

/// What an agent is doing while its brief is written (decision 0034 §1).
pub const BRIEFING: &str = "writing its brief";

/// How many times a brief is asked for before the agent starts from its
/// plain task (decision 0034 §2): once, and once more.
pub const BRIEF_TRIES: u32 = 2;

/// Told of every [`AgentEvent`], in order, as it happens.
pub type AgentSink = Arc<dyn Fn(&AgentEvent) + Send + Sync>;

/// A child's outcome, or a message, for a main agent that is idle (decision
/// 0032 §1): the host starts a new main run with `text` as its input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wake {
    /// Who it comes from: `sub-1`.
    pub from: String,
    /// One line for the person: `sub-1 finished · completed`.
    pub headline: String,
    /// What main reads.
    pub text: String,
}

/// Starts a main run for a [`Wake`], or joins one in flight. `false`: it
/// could not now, and the text waits for main's next run instead.
pub type MainWaker = Arc<dyn Fn(&Wake) -> bool + Send + Sync>;

/// Why a spawn was refused.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpawnError {
    /// No run is going, or the parent is not in it.
    #[error("no agent `{0}` in this run")]
    NoSuchAgent(String),
    /// Above a limit. `key` is the config key that sets it.
    #[error("asked for {asked}, the limit is {limit} (set by {key})")]
    LimitExceeded {
        /// The key.
        key: String,
        /// What was asked.
        asked: u64,
        /// The limit.
        limit: u64,
    },
    /// The request asked for something its parent does not have.
    #[error("a child cannot have more than its parent: {0}")]
    Widens(String),
    /// The session store would not fork a branch.
    #[error("the session store refused: {0}")]
    Store(String),
    /// The brief could not be written. No longer returned: since decision
    /// 0034 a brief never stops a spawn, and the agent starts from its task.
    #[error("no brief was written, so nothing was spawned: {0}")]
    Brief(String),
}

/// Why a message was not delivered.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MessageError {
    /// Nobody by that id in the run.
    #[error("no agent `{0}` in this run")]
    NoSuchAgent(String),
    /// A router or a closed agent refused it.
    #[error("refused: {0}")]
    Rejected(String),
    /// No run is going.
    #[error("no run is going")]
    NoRun,
}

/// Why a wait ended without what it waited for.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WaitError {
    /// Waiting would close a cycle; every wait in it fails.
    #[error("deadlock: {}", .0.join(" → "))]
    Deadlock(Vec<String>),
    /// Nothing came in time.
    #[error("timed out after {0:?}")]
    TimedOut(Duration),
    /// Nobody by that id.
    #[error("no agent `{0}` in this run")]
    NoSuchAgent(String),
    /// The run stopped meanwhile.
    #[error("the run stopped")]
    Stopped,
    /// The question was refused; why.
    #[error("{0}")]
    Refused(String),
}

/// What happened to a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    /// Whom it reached, after routing.
    pub to: String,
    /// How it landed, after availability.
    pub mode: MessageMode,
    /// Whether it landed as asked (`false`: queued instead of steered).
    pub as_asked: bool,
    /// Why the agent had stopped, when this message started it again.
    pub resumed: Option<String>,
}

/// The end of a joined agent's run, until its join takes it.
struct Kept {
    report: String,
    headline: String,
    /// Nobody asked for this stop by name: whoever joined it is stopping too,
    /// and its producer is not told.
    quiet: bool,
}

/// An agent of an interrupted run, as the session log recorded it.
#[derive(Clone, Debug)]
pub struct RestoredAgent {
    /// Its id.
    pub id: String,
    /// Its parent.
    pub parent: String,
    /// Its depth.
    pub depth: u32,
    /// Its branch.
    pub branch: BranchId,
    /// Its tools.
    pub tools: Vec<String>,
    /// Its grant, as narrowed when it was spawned.
    pub grant: orrery_proto::Grant,
    /// Its budget share.
    pub budget: Budget,
    /// Its limits.
    pub limits: AgentLimits,
    /// Its last status word: `busy`, `waiting`, `idle`, `parked`, `stopped`.
    pub status: String,
    /// Why it stopped, when it did.
    pub reason: Option<String>,
    /// Its availability.
    pub availability: Availability,
    /// What was still in its inbox, oldest first.
    pub pending: Vec<String>,
    /// The extension that spawned it, when one did (decision 0014 §6).
    pub owner: Option<String>,
    /// The model it asked, when not the session's.
    pub model: Option<String>,
    /// Its own system prompt (decision 0021).
    pub system_prompt: Option<String>,
    /// The brief it started from (decision 0026), when it was given one.
    pub brief: Option<String>,
}

/// What a spawn asks for. Every field only narrows the parent's.
#[derive(Clone, Debug, Default)]
pub struct SpawnSpec {
    /// The task, as the child's first input.
    pub task: String,
    /// The tools it may see: a subset of its parent's. `None` inherits.
    pub tools: Option<Vec<String>>,
    /// The capabilities it asks for, narrowed against its parent's grant.
    pub grant: Option<GrantSpec>,
    /// Its limits, narrowed against its parent's.
    pub limits: Option<AgentLimits>,
    /// Its budget, taken from its parent's share.
    pub budget: Option<Budget>,
    /// A name to prefix its id with, e.g. `reviewer` → `reviewer-3`.
    pub name: Option<String>,
    /// The model it asks instead of the session's (decision 0010 section 6).
    pub model: Option<String>,
    /// The effort it asks for on every model request, instead of the
    /// session's (decision 0075): `low`, `medium`, `high`.
    pub effort: Option<String>,
    /// Its own system prompt (decision 0021): after the harness's, never in
    /// place of it.
    pub system_prompt: Option<String>,
    /// It starts empty (decision 0021's `fresh`): its branch has none of its
    /// parent's turns. Otherwise it forks where its parent is now.
    pub fresh: bool,
    /// Write it a brief with this prompt (decision 0026): one model call on
    /// its parent's conversation, whose answer is its first input, before its
    /// task, on a branch of its own that starts empty (as `fresh`). A parent
    /// that has said nothing yet has nothing to brief: the child starts with
    /// its task alone.
    pub brief_prompt: Option<String>,
    /// Its cap as the spawn call asked (decision 0029 §2, level 1).
    pub call_cap: orrery_ext_api::offer::SpawnCap,
    /// Its creating extension's configured cap (decision 0029 §2, level 3).
    pub config_cap: orrery_ext_api::offer::SpawnCap,
    /// How often a producer waiting on it is woken with a digest (decision
    /// 0030 §3). `None`: [`DEFAULT_CHECK_IN`].
    pub check_in: Option<Duration>,
}

/// Something that happened in the tree, for the log, the host and the session
/// (decision 0011 §3).
///
/// `Spawned` is the large one: one per agent, against many small `Changed`
/// and `Inbox` events — boxing it would buy nothing a person would notice.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum AgentEvent {
    /// A spawn passed every check and the agent is in the tree: it has its
    /// id, and — when it gets one — its brief is being written in the
    /// background (decisions 0026, 0034), its status `writing its brief`.
    /// [`AgentEvent::Spawned`] follows once it starts. A host draws its
    /// block from here, so the brief call is not a blank (decision 0025).
    Starting {
        /// The id it will have.
        id: String,
        /// Its creator.
        parent: String,
        /// Whether its creator waits for it.
        attached: bool,
    },
    /// A spawn that got as far as [`AgentEvent::Starting`] did not create
    /// the agent. Not sent since decision 0034: a brief that fails falls
    /// back to the plain task, and the branch is made before `Starting`.
    NotStarted {
        /// The id it would have had.
        id: String,
        /// Why, in words.
        why: String,
    },
    /// An agent joined the tree. One whose brief is still being written
    /// (status `writing its brief`) is recorded here at once, with no brief:
    /// [`AgentEvent::Briefed`] follows when it starts.
    Spawned {
        /// Who, where.
        info: AgentInfo,
        /// Its task.
        task: String,
        /// The branch its conversation lives on.
        branch: BranchId,
        /// The tools it may see.
        tools: Vec<String>,
        /// What it may do.
        grant: orrery_proto::Grant,
        /// Its budget share.
        budget: Budget,
        /// Its limits.
        limits: AgentLimits,
        /// The extension that spawned it, when one did (decision 0014 §6).
        owner: Option<String>,
        /// The model it asks, when not the session's.
        model: Option<String>,
        /// Its own system prompt (decision 0021), so a restore gets it back.
        system_prompt: Option<String>,
        /// The brief it started from (decision 0026), so a restore gets it
        /// back.
        brief: Option<String>,
    },
    /// A spawned agent's brief was written — or, empty or failed twice, was
    /// not, and it starts from its plain task (decision 0034 §2) — and its
    /// first run starts. Follows its [`AgentEvent::Spawned`], which is
    /// recorded as soon as it is in the tree.
    Briefed {
        /// Who.
        id: String,
        /// Its task.
        task: String,
        /// The brief it starts from; `None` when it starts from its task.
        brief: Option<String>,
        /// Its budget share, with the brief's own cap and cost in it.
        budget: Budget,
        /// `no brief: <why>` when it has none.
        note: Option<String>,
    },
    /// Something happened to an agent's inbox (decision 0011 §3).
    Inbox {
        /// Whose.
        agent: String,
        /// What.
        event: orrery_kernel::InboxEvent,
    },
    /// An agent's status or availability changed.
    Changed {
        /// Who, now.
        info: AgentInfo,
    },
    /// A message went through core.
    Message {
        /// From whom.
        from: String,
        /// To whom, after routing.
        to: String,
        /// How it landed.
        mode: MessageMode,
        /// `delivered`, `queued`, `redirected`, `rejected`.
        result: String,
        /// What it said.
        text: String,
    },
    /// The run the tree belonged to ended: every agent is gone.
    RunEnded,
    /// An agent's lock was taken, or given back (decision 0014 §5).
    Lock {
        /// Whose lock.
        target: String,
        /// Who holds it now, or `None` when it is free.
        holder: Option<String>,
    },
    /// The run was stopped because nothing in it could make progress
    /// (decision 0014 §2, the watchdog).
    NoProgress {
        /// Who waited on what, in words.
        waits: Vec<String>,
    },
    /// A resource was claimed or released.
    Claim {
        /// Which.
        resource: String,
        /// By whom, or `None` when released.
        by: Option<String>,
    },
    /// A child's outcome reached its producer (decision 0032 §1).
    Reported {
        /// The child.
        from: String,
        /// Its producer.
        to: String,
        /// One line for the person: `sub-1 finished · completed`.
        headline: String,
        /// `true`: the producer was idle and the report starts its next run;
        /// `false`: it joins the run in flight.
        woke: bool,
    },
}

struct Node {
    parent: Option<String>,
    depth: u32,
    scope: AgentScope,
    limits: AgentLimits,
    budget: Budget,
    /// Its own ledger, when capped, after every capped ancestor's: what each
    /// pass it makes is charged to (decisions 0011 §1, 0029 §2).
    ledgers: Vec<Arc<Ledger>>,
    status: AgentStatus,
    availability: Availability,
    /// The inbox of its run in flight, if one is.
    inbox: Option<Arc<Inbox>>,
    cancel: CancellationToken,
    children: Vec<String>,
    /// What it reported with `agent_done` / `agent_fail`.
    result: Option<String>,
    /// Bumped every time it starts a run, so a stale timer does nothing.
    generation: u64,
    /// The model it asks, when not the session's.
    model: Option<String>,
    /// The effort it asks for, when not the session's (decision 0075).
    // shortcut: not in `AgentEvent::Spawned`, so a restored agent asks the
    // session's effort; record it there if resumed agents need theirs.
    effort: Option<String>,
    /// Its own system prompt, when it was spawned with one (decision 0021).
    system_prompt: Option<String>,
    /// The brief it started from, when it was written one (decision 0026).
    brief: Option<String>,
    /// What its producer is told about it (decision 0030).
    watch: report::Watch,
}

struct Lock {
    holder: String,
    waiters: VecDeque<(String, oneshot::Sender<()>)>,
}

struct RunState {
    session: SessionId,
    main_cancel: CancellationToken,
    /// The tree's own token (decision 0032): it outlives main's runs, and
    /// is cancelled when the tree ends. The watchdog runs until then.
    tree: CancellationToken,
    /// What reached main while it was idle and no waker took it: the next
    /// main run's queued input, oldest first.
    main_pending: Vec<(String, InputSource)>,
    /// The headlines of reports among them, by who sent each: told as
    /// joining main's run when that run begins, so a report queued while
    /// main's woken run is starting is drawn like any other.
    main_heads: Vec<(String, String)>,
    /// A waker took a report and a main run is on its way.
    waking: bool,
    /// The tree was stopped (`stop_run`): nothing wakes main any more, and
    /// it ends once its agents have.
    stopping: bool,
    nodes: BTreeMap<String, Node>,
    order: Vec<String>,
    next: u32,
    claims: HashMap<String, String>,
    locks: HashMap<String, Lock>,
    graph: WaitGraph,
    /// Waits failed by a deadlock, by waiter: the cycle.
    failed: HashMap<String, Vec<String>>,
    asks: HashMap<u64, (String, oneshot::Sender<String>)>,
    next_ask: u64,
    slots: Arc<Semaphore>,
    /// Which extension spawned each agent (decision 0014 §6).
    owners: HashMap<String, String>,
    /// Agents someone is joining, or will, and how many joins wait: their
    /// report goes to the joiner, not their creator's inbox.
    attached: HashMap<String, u32>,
    /// Reports of joined agents whose runs ended, by agent.
    reports: HashMap<String, Kept>,
    /// Each sub-agent's resolved cap and where it came from (decision 0029).
    caps: HashMap<String, budget::Cap>,
    /// Micro-USD promised to children, by parent, out of its cost cap.
    /// Spawns past their checks and not yet in the tree, by id: their
    /// parent. They count against every limit (decision 0034 §1).
    spawning: HashMap<String, String>,
}

/// How many events [`Agents::log`] keeps: a day-long session must not keep every one.
pub const LOG_CAP: usize = 1024;

/// The agent tree of the session's run in flight.
pub struct Agents {
    kernel: Arc<Kernel>,
    store: Arc<dyn SessionStore>,
    ceiling: AgentLimits,
    timing: Timing,
    router: RwLock<Arc<dyn Router>>,
    run: Mutex<Option<RunState>>,
    changed: watch::Sender<u64>,
    /// The newest [`LOG_CAP`] events, `Spawned` kept longest.
    log: Mutex<VecDeque<AgentEvent>>,
    events: tokio::sync::broadcast::Sender<AgentEvent>,
    /// Told of every event, in order, synchronously: what the session log is
    /// written from.
    sink: RwLock<Option<AgentSink>>,
    /// The session's tasks, once attached: a report names the processes an
    /// agent left running (decision 0032 §5).
    tasks: std::sync::OnceLock<std::sync::Weak<Tasks>>,
    /// Starts a main run for a report that reached an idle main (decision
    /// 0032 §1): the host's.
    waker: RwLock<Option<MainWaker>>,
    /// The ledgers every main run charges, once [`Agents::share_budget`] was
    /// called; `None`: each run its own.
    shared: Mutex<Option<Vec<Arc<Ledger>>>>,
    me: std::sync::Weak<Agents>,
}

impl std::fmt::Debug for Agents {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Agents")
            .field("ceiling", &self.ceiling)
            .finish_non_exhaustive()
    }
}

/// Keeps a waiter's graph edges and status honest however its wait ends.
struct Waiting<'a> {
    agents: &'a Agents,
    waiter: String,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let mut run = self.agents.run.lock();
        if let Some(run) = run.as_mut() {
            run.graph.done(&self.waiter);
            run.failed.remove(&self.waiter);
            if let Some(node) = run.nodes.get_mut(&self.waiter)
                && matches!(node.status, AgentStatus::Waiting { .. })
            {
                node.status = AgentStatus::Busy {
                    task: String::new(),
                };
                node.watch.waiting_since = None;
            }
        }
        drop(run);
        self.agents.bump(&self.waiter);
    }
}

/// An agent's lock, released when dropped.
#[derive(Debug)]
pub struct LockGuard {
    agents: Arc<Agents>,
    target: String,
    holder: String,
}

impl LockGuard {
    /// Whose lock it is.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        self.agents.unlock(&self.target, &self.holder);
    }
}

impl Agents {
    /// A tree over the kernel that runs every agent, under core's ceiling.
    #[must_use]
    pub fn new(
        kernel: Arc<Kernel>,
        store: Arc<dyn SessionStore>,
        ceiling: AgentLimits,
    ) -> Arc<Self> {
        Self::with_timing(kernel, store, ceiling, Timing::default())
    }

    /// The same, with the guards' timings given.
    #[must_use]
    pub fn with_timing(
        kernel: Arc<Kernel>,
        store: Arc<dyn SessionStore>,
        ceiling: AgentLimits,
        timing: Timing,
    ) -> Arc<Self> {
        let (changed, _) = watch::channel(0);
        let (events, _) = tokio::sync::broadcast::channel(1024);
        Arc::new_cyclic(|me| Self {
            kernel,
            store,
            ceiling,
            timing,
            router: RwLock::new(Arc::new(DefaultRouter)),
            run: Mutex::new(None),
            changed,
            log: Mutex::new(VecDeque::new()),
            events,
            sink: RwLock::new(None),
            tasks: std::sync::OnceLock::new(),
            waker: RwLock::new(None),
            shared: Mutex::new(None),
            me: me.clone(),
        })
    }

    /// Be told of every event, in order, as it happens.
    pub fn set_sink(&self, sink: AgentSink) {
        *self.sink.write() = Some(sink);
    }

    /// Who starts a main run when a child's outcome, or a message, reaches
    /// main while it is idle (decision 0032 §1). Without one, it waits for
    /// main's next run, as queued input.
    pub fn set_main_waker(&self, waker: MainWaker) {
        *self.waker.write() = Some(waker);
    }

    /// Whether main's last run ended with the tree still going: agents at
    /// work, or a report on its way to main. What `run -p` stays open for.
    #[must_use]
    pub fn has_background(&self) -> bool {
        let run = self.run.lock();
        let Some(run) = run.as_ref() else {
            return false;
        };
        let main_idle = run.nodes.get(MAIN).is_none_or(|m| m.inbox.is_none());
        main_idle
            && (run.waking
                || !run.main_pending.is_empty()
                || run
                    .nodes
                    .iter()
                    .any(|(id, n)| id != MAIN && is_working(&n.status)))
    }

    /// An observer for an agent's inbox that turns its events into
    /// [`AgentEvent::Inbox`].
    #[must_use]
    pub fn inbox_observer(&self, agent: &str) -> orrery_kernel::InboxObserver {
        let me = self.me.clone();
        let agent = agent.to_owned();
        Arc::new(move |event| {
            if let Some(agents) = me.upgrade() {
                agents.record(AgentEvent::Inbox {
                    agent: agent.clone(),
                    event: event.clone(),
                });
            }
        })
    }

    /// Use this router: the delegation algorithm an extension contributed.
    pub fn set_router(&self, router: Arc<dyn Router>) {
        *self.router.write() = router;
    }

    /// Ticks whenever any agent's status changes: what a closer waits on.
    #[must_use]
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// How long agents wait and close.
    #[must_use]
    pub fn timing(&self) -> Timing {
        self.timing
    }

    /// Everything that happened in the tree, from now on.
    #[must_use]
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<AgentEvent> {
        self.events.subscribe()
    }

    /// The newest [`LOG_CAP`] events of the tree, oldest first, except
    /// [`AgentEvent::Changed`]: subscribe for those. A `Spawned` is dropped
    /// only when every older event left is one.
    #[must_use]
    pub fn log(&self) -> Vec<AgentEvent> {
        self.log.lock().iter().cloned().collect()
    }

    /// From now on every run of main charges one budget, money and tokens, and
    /// so does every agent under it: they are tries at one job (decision 0201).
    pub fn share_budget(&self) {
        *self.shared.lock() = Some(chain(&[], &self.kernel.config().budget));
    }

    /// The ledgers a run of main starts with.
    fn main_chain(&self, budget: &Budget) -> Vec<Arc<Ledger>> {
        let shared = self.shared.lock().clone();
        shared.unwrap_or_else(|| chain(&[], budget))
    }

    /// The main agent's run began: it is the root of a new tree — or, when
    /// agents of the session's tree outlived main's last run (decision 0032
    /// §1), main joins that tree again, and what reached it while it was
    /// idle is queued in this run.
    pub fn begin_run(
        &self,
        session: SessionId,
        scope: AgentScope,
        inbox: Arc<Inbox>,
        cancel: CancellationToken,
    ) {
        let rejoined = {
            let mut guard = self.run.lock();
            match guard.as_mut() {
                Some(run) if run.session == session && !run.stopping => {
                    run.main_cancel = cancel.clone();
                    // A run a report woke goes on charging the ledger its
                    // tree shares; anyone else's starts main's budget again
                    // (it is per run).
                    let woken = std::mem::take(&mut run.waking);
                    let pending = std::mem::take(&mut run.main_pending);
                    let heads = std::mem::take(&mut run.main_heads);
                    if let Some(main) = run.nodes.get_mut(MAIN) {
                        if !woken {
                            main.ledgers = self.main_chain(&main.budget);
                        }
                        main.scope = scope.clone();
                        main.inbox = Some(Arc::clone(&inbox));
                        main.cancel = cancel.clone();
                        main.status = AgentStatus::Busy {
                            task: String::new(),
                        };
                        main.generation += 1;
                    }
                    Some((pending, heads))
                }
                _ => None,
            }
        };
        if let Some((pending, heads)) = rejoined {
            for (text, source) in pending {
                inbox.send(UserInput::text(text), source, SendTarget::Queue);
            }
            // They join this run: said so in it, as a report joining a run
            // in flight is (decision 0032 §1).
            for (from, headline) in heads {
                self.record(AgentEvent::Reported {
                    from,
                    to: MAIN.to_owned(),
                    headline,
                    woke: false,
                });
            }
            self.bump(MAIN);
            return;
        }
        // Another session's tree, or one that was stopped: it ends first.
        self.end_tree();
        let mut nodes = BTreeMap::new();
        nodes.insert(
            MAIN.to_owned(),
            Node {
                parent: None,
                depth: 0,
                scope,
                limits: self.ceiling,
                budget: self.kernel.config().budget,
                ledgers: self.main_chain(&self.kernel.config().budget),
                status: AgentStatus::Busy {
                    task: String::new(),
                },
                availability: Availability::Open,
                inbox: Some(inbox),
                cancel: cancel.clone(),
                children: Vec::new(),
                result: None,
                generation: 1,
                model: None,
                effort: None,
                system_prompt: None,
                brief: None,
                watch: report::Watch::default(),
            },
        );
        let tree = CancellationToken::new();
        *self.run.lock() = Some(RunState {
            session,
            main_cancel: cancel,
            tree: tree.clone(),
            main_pending: Vec::new(),
            main_heads: Vec::new(),
            waking: false,
            stopping: false,
            nodes,
            order: vec![MAIN.to_owned()],
            next: 1,
            claims: HashMap::new(),
            locks: HashMap::new(),
            graph: WaitGraph::default(),
            failed: HashMap::new(),
            asks: HashMap::new(),
            next_ask: 1,
            slots: Arc::new(Semaphore::new(self.ceiling.max_concurrent as usize)),
            owners: HashMap::new(),
            attached: HashMap::new(),
            reports: HashMap::new(),
            caps: HashMap::new(),
            spawning: HashMap::new(),
        });
        self.bump(MAIN);
        self.watch_progress(Some(tree));
    }

    /// The watchdog (decision 0014 §2): every `timing.progress`, if no agent
    /// works and some wait — so nothing is left that could wake them — twice
    /// in a row, the run is stopped with the waits named. Every wait also has
    /// its own timeout; this catches what outlives them all.
    fn watch_progress(&self, main: Option<CancellationToken>) {
        let (Some(me), Some(main)) = (self.me.upgrade(), main) else {
            return;
        };
        let every = self.timing.progress;
        tokio::spawn(async move {
            let mut stuck = 0u32;
            loop {
                tokio::select! {
                    () = main.cancelled() => return,
                    () = tokio::time::sleep(every) => {}
                }
                match me.stuck_waits() {
                    Some(_) => stuck += 1,
                    None => stuck = 0,
                }
                if stuck >= 2 {
                    let waits = me.stuck_waits().unwrap_or_default();
                    me.record(AgentEvent::NoProgress {
                        waits: waits.clone(),
                    });
                    me.stop_run(RunStop::Failed {
                        code: "no-progress".to_owned(),
                        message: format!(
                            "nothing in the run can make progress: {} — nothing left to wake them",
                            waits.join("; ")
                        ),
                        usage: orrery_proto::Usage::default(),
                    });
                    return;
                }
            }
        });
    }

    /// The waits of a run where no agent works and at least one waits.
    fn stuck_waits(&self) -> Option<Vec<String>> {
        let run = self.run.lock();
        let run = run.as_ref()?;
        let mut waits = Vec::new();
        for (id, n) in &run.nodes {
            match &n.status {
                AgentStatus::Busy { .. } => return None,
                AgentStatus::Waiting { on, why } => {
                    waits.push(format!("{id} waits on {} ({why})", on.join(", ")))
                }
                _ => {}
            }
        }
        (!waits.is_empty()).then_some(waits)
    }

    /// The extension that spawned an agent, when one did.
    #[must_use]
    pub fn owner(&self, id: &str) -> Option<String> {
        self.run
            .lock()
            .as_ref()
            .and_then(|r| r.owners.get(id).cloned())
    }

    /// The agents an extension spawned that are still working or waiting.
    #[must_use]
    pub fn working_owned_by(&self, ext: &str) -> Vec<String> {
        let run = self.run.lock();
        let Some(run) = run.as_ref() else {
            return Vec::new();
        };
        run.owners
            .iter()
            .filter(|(id, o)| {
                o.as_str() == ext
                    && run.nodes.get(*id).is_some_and(|n| {
                        matches!(
                            n.status,
                            AgentStatus::Busy { .. } | AgentStatus::Waiting { .. }
                        )
                    })
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Every extension that has agents working or waiting, and the agents
    /// no extension owns that are working (spawned by core directly).
    #[must_use]
    pub fn working_owners(&self) -> (Vec<String>, Vec<String>) {
        let run = self.run.lock();
        let Some(run) = run.as_ref() else {
            return (Vec::new(), Vec::new());
        };
        let mut owners = std::collections::BTreeSet::new();
        let mut unowned = Vec::new();
        for (id, n) in &run.nodes {
            if id == MAIN
                || !matches!(
                    n.status,
                    AgentStatus::Busy { .. } | AgentStatus::Waiting { .. }
                )
            {
                continue;
            }
            match run.owners.get(id) {
                Some(o) => {
                    owners.insert(o.clone());
                }
                None => unowned.push(id.clone()),
            }
        }
        (owners.into_iter().collect(), unowned)
    }

    /// Wait until `id`'s run ends and take its report (decision 0014 §3): its
    /// `agent_done` summary, or why it stopped. The report comes here instead
    /// of its creator's inbox. Suspended meanwhile. An agent that is done
    /// answers what it said last. A caller that gives up calls
    /// [`Agents::leave`], or the report stays here unread.
    ///
    /// # Errors
    ///
    /// When there is no such agent, or the run ends first.
    pub async fn join(&self, id: &str) -> Result<String, String> {
        // One wait on `id` is over: the others still count.
        fn done(run: &mut RunState, id: &str) {
            if let Some(joins) = run.attached.get_mut(id) {
                *joins = joins.saturating_sub(1);
                if *joins == 0 {
                    run.attached.remove(id);
                }
            }
        }
        {
            let mut run = self.run.lock();
            let run = run.as_mut().ok_or_else(|| "no run is going".to_owned())?;
            if !run.nodes.contains_key(id) {
                return Err(format!("no agent `{id}` in this run"));
            }
            *run.attached.entry(id.to_owned()).or_insert(0) += 1;
        }
        let mut rx = self.changed.subscribe();
        loop {
            let answered = {
                let mut run = self.run.lock();
                let Some(run) = run.as_mut() else {
                    return Err(format!("the run ended before `{id}` did"));
                };
                if let Some(kept) = run.reports.remove(id) {
                    done(run, id);
                    return Ok(kept.report);
                }
                // Read already, by another join or by its producer.
                if let Some(node) = run.nodes.get_mut(id)
                    && is_done(&node.status)
                    && let Some(ended) = &node.watch.ended
                {
                    let how = match &node.status {
                        AgentStatus::Stopped { reason } => reason.as_str(),
                        _ => "completed",
                    };
                    let report = format!("[{id} finished · {how}] {}", ended.body());
                    let queued = node.watch.queued.take();
                    done(run, id);
                    Some((report, queued))
                } else {
                    None
                }
            };
            if let Some((report, queued)) = answered {
                // Its producer has it from this wait, not a second time.
                if let Some((_, inbox, queued)) = queued {
                    inbox.withdraw(queued);
                }
                return Ok(report);
            }
            if rx.changed().await.is_err() {
                return Err(format!("the run ended before `{id}` did"));
            }
        }
    }

    /// A join of `id` ended without its report: the call that waited was cut
    /// or stopped. With no other join, the agent is its producer's again
    /// (decision 0032 §1): a report already here goes there, and a busy
    /// producer is told of one that still works, once per run of it. Nobody is
    /// told of an agent that was stopped with its join. The caller's other
    /// agents that nothing waits for yet go the same way: it joins one after
    /// the other, and will not reach them.
    pub fn leave(self: &Arc<Self>, id: &str) {
        let (told, unread) = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            let Some(joins) = run.attached.get_mut(id) else {
                return;
            };
            *joins = joins.saturating_sub(1);
            if *joins > 0 {
                return;
            }
            let of = |a: &str| {
                let parent = run.nodes.get(a).and_then(|n| n.parent.as_ref());
                (run.owners.get(a), parent)
            };
            let (unread, working): (Vec<String>, Vec<String>) = run
                .attached
                .iter()
                .filter(|(a, joins)| **joins == 0 && of(a) == of(id))
                .map(|(a, _)| a.clone())
                .partition(|a| run.reports.contains_key(a));
            let mut told = Vec::new();
            for a in working {
                run.attached.remove(&a);
                let inbox = run
                    .nodes
                    .get(&a)
                    .filter(|n| is_working(&n.status) && !n.cancel.is_cancelled() && !n.watch.told)
                    .and_then(|n| run.nodes.get(n.parent.as_ref()?)?.inbox.clone());
                if let (Some(inbox), Some(node)) = (inbox, run.nodes.get_mut(&a)) {
                    node.watch.told = true;
                    told.push((a, inbox));
                }
            }
            (told, unread)
        };
        for (a, inbox) in told {
            inbox.send(
                UserInput::text(format!(
                    "[{a} goes on in the background] The call that waited for it ended. Its report arrives when it is done: do not start it again."
                )),
                InputSource::Agent { id: a },
                SendTarget::Steer,
            );
        }
        for a in &unread {
            self.hand_over(a);
        }
        self.bump(id);
        self.close_if_settled();
    }

    /// Give the report nobody joined for any more to `id`'s producer: into
    /// its run, or to wake it. `id` stays attached until then, so the tree
    /// cannot end in between. Nobody is told of one that Esc stopped since.
    fn hand_over(self: &Arc<Self>, id: &str) {
        let source = InputSource::Agent { id: id.to_owned() };
        let (kept, parent, inbox) = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            let over = run.stopping
                || run
                    .nodes
                    .get(id)
                    .is_none_or(|n| n.cancel.is_cancelled() && n.watch.stopped_by.is_none());
            let Some(kept) = run.reports.remove(id).filter(|k| !k.quiet && !over) else {
                run.attached.remove(id);
                return;
            };
            let Some(parent) = run.nodes.get(id).and_then(|n| n.parent.clone()) else {
                run.attached.remove(id);
                return;
            };
            let inbox = run.nodes.get(&parent).and_then(|p| p.inbox.clone());
            (kept, parent, inbox)
        };
        let queued = inbox.and_then(|inbox| {
            inbox
                .send_tracked(
                    UserInput::text(kept.report.clone()),
                    source.clone(),
                    SendTarget::Steer,
                )
                .map(|pid| (parent.clone(), inbox, pid))
        });
        let joined = queued.is_some();
        let woke_sub = !joined
            && parent != MAIN
            && self.start_if_idle(&parent, UserInput::text(kept.report.clone()));
        let waker = self.waker.read().clone();
        let to_main = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            run.attached.remove(id);
            if let Some(node) = run.nodes.get_mut(id) {
                node.watch.queued = queued;
            }
            (!joined && parent == MAIN).then(|| {
                let to_main = route_to_main(run, waker.is_some(), &kept.report, &source);
                if to_main == ToMain::Queued {
                    run.main_heads.push((id.to_owned(), kept.headline.clone()));
                }
                to_main
            })
        };
        let woke = woke_sub || to_main == Some(ToMain::Wake);
        if joined || woke {
            self.record(AgentEvent::Reported {
                from: id.to_owned(),
                to: parent,
                headline: kept.headline.clone(),
                woke,
            });
        }
        if to_main == Some(ToMain::Wake) {
            let wake = Wake {
                from: id.to_owned(),
                headline: kept.headline,
                text: kept.report,
            };
            self.call_waker(waker, wake, source);
        }
    }

    /// Whether a tree is going — main's run, or agents that outlived it
    /// (decision 0032): agents can be spawned into it.
    #[must_use]
    pub fn in_run(&self) -> bool {
        self.run.lock().is_some()
    }

    /// The main agent's run ended. Its children carry on (decision 0032 §1):
    /// main is idle, and a child's outcome starts its next run. The tree ends
    /// — every agent in it cancelled — once nothing in it works and nothing
    /// is on its way to main.
    pub fn end_run(&self) {
        self.unbind_main(None);
    }

    /// [`Agents::end_run`] for the run whose inbox this is: when main has
    /// joined another run meanwhile — a report started it as this one
    /// closed — that run is left alone.
    pub fn end_main_run(&self, inbox: &Arc<Inbox>) {
        self.unbind_main(Some(inbox));
    }

    fn unbind_main(&self, only: Option<&Arc<Inbox>>) {
        {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            let Some(main) = run.nodes.get_mut(MAIN) else {
                return;
            };
            if let (Some(only), Some(bound)) = (only, &main.inbox)
                && !Arc::ptr_eq(only, bound)
            {
                return;
            }
            main.inbox = None;
            main.status = AgentStatus::Idle;
        }
        if !self.close_if_settled() {
            self.bump(MAIN);
        }
    }

    /// End the tree if main is idle, no agent works or is joined, and no
    /// report is on its way to main. `true` when it ended.
    fn close_if_settled(&self) -> bool {
        let settled = self.run.lock().as_ref().is_some_and(|run| {
            run.nodes.get(MAIN).is_none_or(|m| m.inbox.is_none())
                && !run.waking
                && run.attached.is_empty()
                && (run.main_pending.is_empty() || run.stopping)
                && !run
                    .nodes
                    .iter()
                    .any(|(id, n)| id != MAIN && is_working(&n.status))
        });
        if settled {
            self.end_tree();
        }
        settled
    }

    /// The tree is over: every agent in it cancelled.
    fn end_tree(&self) {
        let Some(run) = self.run.lock().take() else {
            return;
        };
        run.tree.cancel();
        for (id, node) in &run.nodes {
            node.cancel.cancel();
            // Main's branch goes on in its next run; a sub-agent's is over.
            if id != MAIN {
                self.kernel.forget_branch(node.scope.branch);
            }
        }
        self.changed.send_modify(|g| *g += 1);
        self.record(AgentEvent::RunEnded);
    }

    /// Stop the whole run with this reason: a cap exceeded, a denial marked
    /// fatal, the session closing. The run reports it instead of a plain
    /// cancellation; every agent of the tree is cancelled with it, and none
    /// wakes main any more.
    pub fn stop_run(&self, stop: RunStop) {
        let (idle, stopped) = {
            let mut run = self.run.lock();
            let Some(run) = run.as_mut() else { return };
            run.stopping = true;
            let stopped: Vec<String> = run
                .order
                .iter()
                .filter(|id| {
                    *id != MAIN && run.nodes.get(*id).is_some_and(|n| is_working(&n.status))
                })
                .cloned()
                .collect();
            let main_inbox = run.nodes.get(MAIN).and_then(|n| n.inbox.clone());
            if let Some(inbox) = &main_inbox {
                inbox.set_stop(stop.clone());
            }
            run.main_cancel.cancel();
            run.tree.cancel();
            // Children spawned in an earlier main run hang from that run's
            // token, which nobody cancels now: each is cancelled here.
            for node in run.nodes.values() {
                node.cancel.cancel();
            }
            (main_inbox.is_none(), stopped)
        };
        if idle {
            // Main is idle (decision 0032 §1): no run of its own hears the
            // stop, and its agents end quietly. It is told why, as any
            // outcome reaches its producer (decision 0030 §1).
            if let Some(wake) = stopped_wake(&stop, &stopped) {
                let waker = self.waker.read().clone();
                if let Some(waker) = waker {
                    waker(&wake);
                }
            }
            self.close_if_settled();
        }
    }

    /// Put back the agents of an interrupted run (decision 0011 §4), after
    /// [`Agents::begin_run`]: parents before children, as recorded.
    ///
    /// An agent that was working continues — `note` first, then whatever was
    /// still in its inbox. One that was idle or parked stays so, unless input
    /// was waiting for it. A stopped one stays stopped.
    pub fn restore(self: &Arc<Self>, agents: Vec<RestoredAgent>, note: &str) {
        let mut wake = Vec::new();
        {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            for a in agents {
                let Some(parent) = run.nodes.get_mut(&a.parent) else {
                    continue;
                };
                if let Some(owner) = &a.owner {
                    run.owners.insert(a.id.clone(), owner.clone());
                }
                parent.children.push(a.id.clone());
                let ledgers = chain(&parent.ledgers, &a.budget);
                let cancel = parent.cancel.child_token();
                let status = match a.status.as_str() {
                    "stopped" => AgentStatus::Stopped {
                        reason: a.reason.clone().unwrap_or_else(|| "stopped".to_owned()),
                    },
                    "parked" => AgentStatus::Parked,
                    _ => AgentStatus::Idle,
                };
                let working = matches!(a.status.as_str(), "busy" | "waiting");
                if working
                    || (!a.pending.is_empty() && !matches!(status, AgentStatus::Stopped { .. }))
                {
                    let mut text = String::new();
                    if working {
                        text.push_str(note);
                    }
                    for p in &a.pending {
                        if !text.is_empty() {
                            text.push_str(
                                "

",
                            );
                        }
                        text.push_str(p);
                    }
                    wake.push((a.id.clone(), text));
                }
                if let Some(n) = a.id.rsplit('-').next().and_then(|n| n.parse::<u32>().ok()) {
                    run.next = run.next.max(n + 1);
                }
                run.nodes.insert(
                    a.id.clone(),
                    Node {
                        parent: Some(a.parent.clone()),
                        depth: a.depth,
                        scope: AgentScope {
                            agent: a.id.clone(),
                            branch: a.branch,
                            tools: a.tools,
                            grant: a.grant,
                        },
                        limits: a.limits,
                        budget: a.budget,
                        ledgers,
                        status,
                        availability: a.availability,
                        inbox: None,
                        cancel,
                        children: Vec::new(),
                        result: None,
                        generation: 0,
                        model: a.model,
                        effort: None,
                        system_prompt: a.system_prompt,
                        brief: a.brief,
                        watch: report::Watch::default(),
                    },
                );
                run.order.push(a.id);
            }
        }
        for (id, text) in wake {
            self.start(&id, UserInput::text(text));
        }
        self.changed.send_modify(|g| *g += 1);
    }

    /// Every agent of the run, main first.
    #[must_use]
    pub fn list(&self) -> Vec<AgentInfo> {
        let run = self.run.lock();
        run.as_ref().map(info_all).unwrap_or_default()
    }

    /// One agent.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<AgentInfo> {
        let run = self.run.lock();
        run.as_ref().and_then(|r| info_of(r, id))
    }

    /// How many agents the run has.
    #[must_use]
    pub fn count(&self) -> usize {
        self.run.lock().as_ref().map_or(0, |r| r.nodes.len())
    }

    /// Whether the agent is doing anything (for display: it reserves nothing).
    #[must_use]
    pub fn is_busy(&self, id: &str) -> bool {
        self.get(id).is_some_and(|a| {
            matches!(
                a.status,
                AgentStatus::Busy { .. } | AgentStatus::Waiting { .. }
            )
        })
    }

    /// Whether someone waits on the agent (an attached spawn, decision
    /// 0021): the host draws it as one block in the thread (decision 0025).
    #[must_use]
    pub fn is_attached(&self, id: &str) -> bool {
        self.run
            .lock()
            .as_ref()
            .is_some_and(|run| run.attached.contains_key(id))
    }

    /// Change an agent's own availability.
    pub fn set_availability(&self, id: &str, availability: Availability) -> bool {
        let changed = {
            let mut run = self.run.lock();
            match run.as_mut().and_then(|r| r.nodes.get_mut(id)) {
                Some(node) => {
                    node.availability = availability;
                    true
                }
                None => false,
            }
        };
        if changed {
            self.bump(id);
        }
        changed
    }

    /// Record what an agent reported as its result (`agent_done`,
    /// `agent_fail`): it is what its parent is told when its run ends.
    pub fn report_result(&self, id: &str, text: impl Into<String>) {
        if let Some(node) = self.run.lock().as_mut().and_then(|r| r.nodes.get_mut(id)) {
            node.result = Some(text.into());
            node.watch.failed = false;
        }
    }

    /// Record that an agent gave up (`agent_fail`), saying why: its producer
    /// receives a failure with what it found so far (decision 0030 §1).
    pub fn report_failure(&self, id: &str, reason: &str) {
        if let Some(node) = self.run.lock().as_mut().and_then(|r| r.nodes.get_mut(id)) {
            node.result = Some(format!("failed: {reason}"));
            node.watch.failed = true;
        }
    }

    /// Spawn a child of `parent` in the same run, narrowed against it.
    ///
    /// # Errors
    ///
    /// [`SpawnError`] when a limit would be exceeded, the request would widen
    /// what the parent holds, or the store would not fork a branch.
    pub async fn spawn(
        self: &Arc<Self>,
        parent: &str,
        spec: SpawnSpec,
    ) -> Result<String, SpawnError> {
        let owner = SPAWN_OWNER.try_with(Clone::clone).ok();
        self.spawn_owned(parent, spec, owner).await
    }

    /// [`Agents::spawn`], recorded as spawned by the extension `owner`
    /// (decision 0014 §6): it is asked how to close and resume it.
    ///
    /// # Errors
    ///
    /// As [`Agents::spawn`].
    pub async fn spawn_owned(
        self: &Arc<Self>,
        parent: &str,
        spec: SpawnSpec,
        owner: Option<String>,
    ) -> Result<String, SpawnError> {
        // Everything checkable is checked before anything is created. An id
        // is taken only by an agent that starts (decision 0034 §1); until it
        // is in the tree, it counts against every limit as `spawning`.
        let (id, parent_branch, scope, limits, budget, session) = {
            let mut run = self.run.lock();
            let run = run
                .as_mut()
                .ok_or_else(|| SpawnError::NoSuchAgent(parent.to_owned()))?;
            let total = (run.nodes.len() + run.spawning.len()) as u64;
            let spawning = run.spawning.values().filter(|p| *p == parent).count() as u64;
            let p = run
                .nodes
                .get(parent)
                .ok_or_else(|| SpawnError::NoSuchAgent(parent.to_owned()))?;
            if p.limits.max_depth == 0 {
                return Err(SpawnError::LimitExceeded {
                    key: AgentLimits::DEPTH_KEY.to_owned(),
                    asked: u64::from(p.depth) + 1,
                    limit: u64::from(p.depth),
                });
            }
            let children = p.children.len() as u64 + spawning;
            if children >= u64::from(p.limits.max_children) {
                return Err(SpawnError::LimitExceeded {
                    key: AgentLimits::CHILDREN_KEY.to_owned(),
                    asked: children + 1,
                    limit: u64::from(p.limits.max_children),
                });
            }
            if total >= u64::from(self.ceiling.max_agents) {
                return Err(SpawnError::LimitExceeded {
                    key: AgentLimits::AGENTS_KEY.to_owned(),
                    asked: total + 1,
                    limit: u64::from(self.ceiling.max_agents),
                });
            }
            let tools = match &spec.tools {
                None => p.scope.tools.clone(),
                Some(asked) => {
                    if let Some(wider) = asked
                        .iter()
                        .find(|t| !orrery_proto::covers(&p.scope.tools, t))
                    {
                        return Err(SpawnError::Widens(format!(
                            "tool `{wider}` is not visible to `{parent}`"
                        )));
                    }
                    asked.clone()
                }
            };
            let grant = spec
                .grant
                .as_ref()
                .map_or_else(|| p.scope.grant.clone(), |g| g.apply_to(&p.scope.grant));
            let limits = spec
                .limits
                .map_or(p.limits.for_child(), |l| p.limits.for_child().narrowed(l));
            let budget = child_budget(p, spec.budget)?;
            // A capped parent with no money left to share spawns nothing
            // (decisions 0011 §1, 0029 §2): refused before the brief is paid for.
            budget::narrow(
                budget::resolve(
                    spec.call_cap,
                    orrery_ext_api::offer::SpawnCap::default(),
                    spec.config_cap,
                ),
                p.budget.max_turns,
                usd_left(run, parent),
            )
            .map_err(|(asked, limit)| SpawnError::LimitExceeded {
                key: "budget.maxUsd".to_owned(),
                asked,
                limit,
            })?;
            let base = spec.name.clone().unwrap_or_else(|| "sub".to_owned());
            let id = format!("{base}-{}", run.next);
            let scope = AgentScope {
                agent: id.clone(),
                branch: p.scope.branch,
                tools,
                grant,
            };
            let parent_branch = p.scope.branch;
            run.next += 1;
            run.spawning.insert(id.clone(), parent.to_owned());
            (id, parent_branch, scope, limits, budget, run.session)
        };

        // The child's own branch: empty for a fresh start, else forked where
        // its parent is now — a parent with nothing said yet has nothing to
        // fork, and its child starts empty too.
        let made: Result<(bool, BranchId), SpawnError> = async {
            let said = self
                .store
                .turns_shared(parent_branch)
                .await
                .map_err(|e| SpawnError::Store(e.to_string()))?;
            // A brief (decision 0026) is written from the parent's
            // conversation: a parent that has said nothing has nothing to
            // brief, and its child starts with its task alone.
            let briefed = spec.brief_prompt.is_some() && !said.is_empty();
            let fork = !spec.fresh && spec.brief_prompt.is_none();
            let from = if fork { settled(&said) } else { None };
            // Held longer, the parent's next row would copy them all.
            drop(said);
            let branch = match from {
                Some(from) => self.store.branch(from, &id).await,
                None => self.store.fresh_branch(session, &id).await,
            }
            .map_err(|e| SpawnError::Store(e.to_string()))?;
            Ok((briefed, branch))
        }
        .await;
        let placed = made.and_then(|(briefed, branch)| {
            self.place(
                parent,
                &id,
                branch,
                &scope,
                limits,
                budget,
                &spec,
                owner.as_ref(),
                briefed,
            )
            .map(|cancel| (briefed, branch, cancel))
        });
        let (briefed, branch, cancel) = match placed {
            Ok(p) => p,
            Err(e) => {
                if let Some(run) = self.run.lock().as_mut() {
                    run.spawning.remove(&id);
                }
                return Err(e);
            }
        };
        // In the tree: a host draws it from here (decision 0025), and while
        // its brief is written it says so (decision 0034 §1).
        self.record(AgentEvent::Starting {
            id: id.clone(),
            parent: parent.to_owned(),
            attached: SPAWN_ATTACHED.try_with(|j| *j).unwrap_or(false),
        });
        // Recorded at once, so a session left while its brief is written
        // still has it (decision 0028).
        self.record_spawned(&id, &spec, owner.clone(), branch);
        self.changed.send_modify(|g| *g += 1);
        if briefed {
            // Written in the background, every agent's at once (decision
            // 0034 §1): the spawn returns now.
            let me = Arc::clone(self);
            let id = id.clone();
            tokio::spawn(async move {
                me.brief_then_start(id, parent_branch, spec, cancel).await;
            });
        } else {
            self.begin(&id, &spec, None);
        }
        Ok(id)
    }

    /// Put a spawned agent in the tree, under `parent`: its cap resolved
    /// from every level known yet (decision 0029 §2), and — when its brief is
    /// still to be written — busy `writing its brief`. Its cancel token.
    #[allow(clippy::too_many_arguments)]
    fn place(
        &self,
        parent: &str,
        id: &str,
        branch: BranchId,
        scope: &AgentScope,
        limits: AgentLimits,
        budget: Budget,
        spec: &SpawnSpec,
        owner: Option<&String>,
        briefed: bool,
    ) -> Result<CancellationToken, SpawnError> {
        let mut guard = self.run.lock();
        let run = guard
            .as_mut()
            .ok_or_else(|| SpawnError::NoSuchAgent(parent.to_owned()))?;
        run.spawning.remove(id);
        if !run.nodes.contains_key(parent) {
            return Err(SpawnError::NoSuchAgent(parent.to_owned()));
        }
        let budget = reserve_cap(
            run,
            parent,
            id,
            spec,
            orrery_ext_api::offer::SpawnCap::default(),
            budget,
        );
        let Some(p) = run.nodes.get_mut(parent) else {
            return Err(SpawnError::NoSuchAgent(parent.to_owned()));
        };
        p.children.push(id.to_owned());
        let ledgers = chain(&p.ledgers, &budget);
        let depth = p.depth + 1;
        // Cancelling the run it was spawned in cancels it (invariant
        // 13); that run ending does not (decision 0032 §1).
        let cancel = p.cancel.child_token();
        run.nodes.insert(
            id.to_owned(),
            Node {
                parent: Some(parent.to_owned()),
                depth,
                scope: AgentScope {
                    branch,
                    ..scope.clone()
                },
                limits,
                budget,
                ledgers,
                status: if briefed {
                    AgentStatus::Busy {
                        task: BRIEFING.to_owned(),
                    }
                } else {
                    AgentStatus::Idle
                },
                availability: Availability::Open,
                inbox: None,
                cancel: cancel.clone(),
                children: Vec::new(),
                result: None,
                generation: 0,
                model: spec.model.clone(),
                effort: spec.effort.clone(),
                system_prompt: spec.system_prompt.clone(),
                brief: None,
                watch: report::Watch {
                    check_in: spec.check_in,
                    briefing: briefed.then(Vec::new),
                    ..report::Watch::default()
                },
            },
        );
        run.order.push(id.to_owned());
        if let Some(owner) = owner {
            run.owners.insert(id.to_owned(), owner.clone());
        }
        if SPAWN_ATTACHED.try_with(|j| *j).unwrap_or(false) {
            run.attached.insert(id.to_owned(), 0);
        }
        Ok(cancel)
    }

    /// Write an agent's brief, then start it (decision 0034): an empty or
    /// failed brief is tried once more, then the agent starts from its plain
    /// task, its report saying `no brief: <why>`. A brief never stops a
    /// spawn; a stop while it is written ends the agent as any stop does.
    async fn brief_then_start(
        self: Arc<Self>,
        id: String,
        producer_branch: BranchId,
        spec: SpawnSpec,
        cancel: CancellationToken,
    ) {
        let prompt = spec.brief_prompt.clone().unwrap_or_default();
        let mut written = None;
        let mut why = None;
        let mut spent = orrery_proto::Usage::default();
        for attempt in 1..=BRIEF_TRIES {
            if cancel.is_cancelled() {
                break;
            }
            match self
                .kernel
                .write_brief(
                    producer_branch,
                    &prompt,
                    &spec.task,
                    &id,
                    attempt,
                    cancel.clone(),
                )
                .await
            {
                Ok((text, usage)) => {
                    spent += usage;
                    written = Some(text);
                    break;
                }
                Err((w, usage)) => {
                    spent += usage;
                    why = Some(w);
                }
            }
        }
        // Its closing `budget:` line, if the writer added one, is a cap
        // (decision 0029 §2), not something the child reads.
        let (brief, brief_cap) = match &written {
            Some(w) => {
                let (brief, cap) = budget::split_brief(w);
                (Some(brief), cap)
            }
            None => (None, orrery_ext_api::offer::SpawnCap::default()),
        };
        // A stop while it was briefed is not a failed brief.
        let note = match (&written, cancel.is_cancelled()) {
            (None, false) => why.map(|w| format!("no brief: {w}")),
            _ => None,
        };
        let budget = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            let Some(parent) = run.nodes.get(&id).and_then(|n| n.parent.clone()) else {
                return;
            };
            // Every level known now: the brief's may set the cap.
            if brief_cap != orrery_ext_api::offer::SpawnCap::default() {
                let before = run
                    .nodes
                    .get(&id)
                    .map_or_else(Budget::default, |n| n.budget);
                let budget = reserve_cap(run, &parent, &id, &spec, brief_cap, before);
                let ledgers = run
                    .nodes
                    .get(&parent)
                    .map(|p| chain(&p.ledgers, &budget))
                    .unwrap_or_default();
                if let Some(n) = run.nodes.get_mut(&id) {
                    n.budget = budget;
                    n.ledgers = ledgers;
                }
            }
            let Some(node) = run.nodes.get_mut(&id) else {
                return;
            };
            for l in &node.ledgers {
                l.charge(&spent);
            }
            // What the brief cost comes out of the agent's own share, which
            // is its producer's (decision 0026): the call that spawned it
            // has returned long before.
            node.budget = charged(node.budget, &spent);
            node.brief.clone_from(&brief);
            node.watch.note.clone_from(&note);
            node.budget
        };
        self.record(AgentEvent::Briefed {
            id: id.clone(),
            task: spec.task.clone(),
            brief: brief.clone(),
            budget,
            note,
        });
        self.begin(&id, &spec, brief);
    }

    /// Record a placed agent as spawned (decision 0011 §3).
    fn record_spawned(&self, id: &str, spec: &SpawnSpec, owner: Option<String>, branch: BranchId) {
        let found = {
            let guard = self.run.lock();
            guard.as_ref().and_then(|run| {
                let info = info_of(run, id)?;
                let node = run.nodes.get(id)?;
                Some((info, node.budget, node.scope.clone(), node.limits))
            })
        };
        let Some((info, budget, scope, limits)) = found else {
            return;
        };
        self.record(AgentEvent::Spawned {
            info,
            task: spec.task.clone(),
            branch,
            tools: scope.tools,
            grant: scope.grant,
            budget,
            limits,
            owner,
            model: spec.model.clone(),
            system_prompt: spec.system_prompt.clone(),
            brief: None,
        });
    }

    /// Start a placed agent's first run: its brief, then its task — or its
    /// task alone. What reached it while its brief was written follows,
    /// queued.
    fn begin(self: &Arc<Self>, id: &str, spec: &SpawnSpec, brief: Option<String>) {
        let pending = {
            let mut guard = self.run.lock();
            let Some(node) = guard.as_mut().and_then(|r| r.nodes.get_mut(id)) else {
                return;
            };
            node.watch.briefing.take().unwrap_or_default()
        };
        let first = match brief {
            Some(brief) => format!("{brief}\n\n## Your task\n\n{}", spec.task),
            None => spec.task.clone(),
        };
        self.start(id, UserInput::text(first));
        if pending.is_empty() {
            return;
        }
        let inbox = self
            .run
            .lock()
            .as_ref()
            .and_then(|r| r.nodes.get(id))
            .and_then(|n| n.inbox.clone());
        if let Some(inbox) = inbox {
            for (text, source) in pending {
                inbox.send(UserInput::text(text), source, SendTarget::Queue);
            }
        }
    }

    /// Keep a message for an agent whose brief is being written, for its
    /// first run. `false` when it is not being briefed any more.
    fn hold_for_brief(&self, id: &str, body: &str, source: &InputSource) -> bool {
        let mut guard = self.run.lock();
        match guard
            .as_mut()
            .and_then(|r| r.nodes.get_mut(id))
            .and_then(|n| n.watch.briefing.as_mut())
        {
            Some(held) => {
                held.push((body.to_owned(), source.clone()));
                true
            }
            None => false,
        }
    }

    /// Start a run for an agent that has none: its first task, or a message
    /// that wakes it from idle or parked.
    fn start(self: &Arc<Self>, id: &str, input: UserInput) {
        self.start_when(id, input, |_| true);
    }

    /// [`Agents::start`], only if the agent is idle or parked — checked with
    /// the start itself — and the tree is not stopping (decision 0032 §1).
    fn start_if_idle(self: &Arc<Self>, id: &str, input: UserInput) -> bool {
        self.start_when(id, input, |run| {
            !run.stopping
                && run
                    .nodes
                    .get(id)
                    .is_some_and(|n| matches!(n.status, AgentStatus::Idle | AgentStatus::Parked))
        })
    }

    /// `may` is asked under the lock the start itself takes.
    fn start_when(
        self: &Arc<Self>,
        id: &str,
        input: UserInput,
        may: impl FnOnce(&RunState) -> bool,
    ) -> bool {
        let prepared = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else {
                return false;
            };
            if !may(run) {
                return false;
            }
            // Spent out: woken, it would start over on a whole new budget.
            if run.nodes.get(id).is_some_and(|n| n.watch.spent_out) {
                return false;
            }
            let slots = Arc::clone(&run.slots);
            let session = run.session;
            let parent_inbox = run
                .nodes
                .get(id)
                .and_then(|n| n.parent.clone())
                .and_then(|p| run.nodes.get(&p))
                .and_then(|p| p.inbox.clone());
            let Some(node) = run.nodes.get_mut(id) else {
                return false;
            };
            let inbox = Arc::new(Inbox::new());
            inbox.observe(self.inbox_observer(id));
            node.inbox = Some(Arc::clone(&inbox));
            node.generation += 1;
            node.status = AgentStatus::Busy {
                task: first_line(&input.text),
            };
            node.watch.started = Some(std::time::Instant::now());
            node.watch.stopped_by = None;
            node.watch.told = false;
            // A sub-agent's run stays open while its children work: it
            // reports once, for everything under it. Main's does not
            // (decision 0032 §1): its turn ends, and a report starts the next.
            let hold = parent_inbox
                .filter(|_| node.parent.as_deref() != Some(MAIN))
                .map(|i| i.hold(format!("{id} is working")));
            (
                slots,
                session,
                inbox,
                node.scope.clone(),
                node.cancel.clone(),
                node.budget,
                node.generation,
                hold,
                (
                    node.model.clone(),
                    node.effort.clone(),
                    node.system_prompt.clone(),
                ),
            )
        };
        let (
            slots,
            session,
            inbox,
            scope,
            cancel,
            budget,
            generation,
            hold,
            (model, effort, system_prompt),
        ) = prepared;
        self.bump(id);
        let me = Arc::clone(self);
        let id = id.to_owned();
        tokio::spawn(async move {
            me.run_agent(
                id,
                input,
                slots,
                session,
                inbox,
                scope,
                cancel,
                budget,
                generation,
                hold,
                model,
                effort,
                system_prompt,
            )
            .await;
        });
        true
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_agent(
        self: Arc<Self>,
        id: String,
        input: UserInput,
        slots: Arc<Semaphore>,
        session: SessionId,
        inbox: Arc<Inbox>,
        scope: AgentScope,
        cancel: CancellationToken,
        budget: Budget,
        generation: u64,
        hold: Option<Hold>,
        model: Option<String>,
        effort: Option<String>,
        system_prompt: Option<String>,
    ) {
        let branch = scope.branch;
        let ledgers = self
            .run
            .lock()
            .as_ref()
            .and_then(|r| r.nodes.get(&id))
            .map(|n| n.ledgers.clone())
            .unwrap_or_default();
        // A slot, or the run's end: whichever first. Waiting costs nothing.
        // A stop that came first wins: a run stopped while its brief was
        // written never starts (decision 0034 §2).
        let permit = tokio::select! {
            biased;
            () = cancel.cancelled() => None,
            p = slots.acquire_owned() => p.ok(),
        };
        let stall = self.stall_watch(&id, generation);
        let stop = match permit {
            None => RunStop::Cancelled {
                reason: orrery_proto::CancelReason::Parent,
                usage: orrery_proto::Usage::default(),
            },
            Some(_permit) => {
                match self.store.lease(branch).await {
                    Ok(lease) => {
                        let first = TurnInput {
                            session,
                            input,
                            subject: Subject::SubAgent(id.clone()),
                            scope,
                            by: orrery_proto::Origin::Person,
                        };
                        // Its effort rides every model request it sends,
                        // never its task's text (decision 0075).
                        orrery_kernel::with_ledgers(
                            ledgers,
                            orrery_kernel::with_effort(
                                effort,
                                self.kernel.run_as_agent(
                                    lease,
                                    first,
                                    Arc::clone(&inbox),
                                    cancel.clone(),
                                    Some(budget),
                                    model,
                                    // Core's exit section, always last (decision
                                    // 0029 §3): an extension cannot remove it.
                                    Some(budget::with_exit_section(system_prompt.as_deref())),
                                ),
                            ),
                        )
                        .await
                        .unwrap_or_else(|e| RunStop::Failed {
                            code: "kernel".to_owned(),
                            message: e.to_string(),
                            usage: orrery_proto::Usage::default(),
                        })
                    }
                    Err(e) => RunStop::Failed {
                        code: "session".to_owned(),
                        message: e.to_string(),
                        usage: orrery_proto::Usage::default(),
                    },
                }
            }
        };
        stall.abort();
        // What it found and did, from its own branch (decision 0030 §1).
        let look = report::Look::of(&*self.store, branch).await;
        self.finished(&id, generation, &stop, &look);
        drop(hold);
    }

    /// An agent's run ended: say so to its parent, release what it held, and
    /// start the clock that parks it.
    ///
    /// The outcome (decision 0030 §1) carries what it found so far and what
    /// it did when it did not report. It is queued for its creator, and kept
    /// on the node so a `wait_for` hands it over and withdraws it from the
    /// queue. The status changes only once the report is queued, so a waiter
    /// woken by it always finds it there.
    fn finished(self: &Arc<Self>, id: &str, generation: u64, stop: &RunStop, look: &report::Look) {
        // What it started that runs on (decision 0032 §5), read before the
        // run lock: the task registry has its own.
        let left = self
            .tasks
            .get()
            .and_then(std::sync::Weak::upgrade)
            .map(|t| t.left_running(id))
            .unwrap_or_default();
        let (outcome, report, parent, parent_inbox, attached, released, quiet) = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            let Some(node) = run.nodes.get_mut(id) else {
                return;
            };
            if node.generation != generation {
                return;
            }
            node.inbox = None;
            let result = node.result.take();
            let mut outcome = report::ended(id, stop, result, &node.watch, &node.budget, look);
            // What the run spent comes off what the agent has, so a run that
            // wakes it later goes on from there, not from a whole budget.
            node.budget = charged(node.budget, &stop.usage());
            if matches!(
                stop,
                RunStop::BudgetExhausted {
                    budget: orrery_proto::BudgetKind::Tokens | orrery_proto::BudgetKind::Usd,
                    ..
                }
            ) {
                node.watch.spent_out = true;
            }
            outcome.processes = left;
            outcome.note.clone_from(&node.watch.note);
            // Decision 0029: a budget stop names the level that set the cap.
            if let (RunStop::BudgetExhausted { budget: kind, .. }, Some(cap)) =
                (stop, run.caps.get(id))
            {
                outcome.why = outcome
                    .why
                    .take()
                    .map(|why| report::with_level(why, *kind, cap));
            }
            node.watch.failed = false;
            // Cancelled with nobody named — its creator's run was, or the
            // tree is closing: the producer is not woken for it (decision
            // 0032 §1). A named stop (the task list, an extension) is told.
            let quiet = matches!(stop, RunStop::Cancelled { .. } | RunStop::Closed { .. })
                && node.watch.stopped_by.is_none();
            if !node.watch.spent_out
                && !matches!(outcome.outcome, OutcomeKind::Report)
                && matches!(
                    stop,
                    RunStop::BudgetExhausted { .. } | RunStop::Failed { .. }
                )
            {
                outcome.next = Some(format!("a message to {id} continues it where it stopped"));
            }
            let report = format!("[{id} finished · {}] {}", stop.kind(), outcome.body());
            let parent = node.parent.clone();
            let parent_inbox = parent
                .as_ref()
                .and_then(|p| run.nodes.get(p))
                .and_then(|p| p.inbox.clone());
            // Locks and claims die with the run that took them.
            let held: Vec<String> = run
                .locks
                .iter()
                .filter(|(_, l)| l.holder == id)
                .map(|(t, _)| t.clone())
                .collect();
            run.claims.retain(|_, holder| holder != id);
            let attached = run.attached.contains_key(id);
            (outcome, report, parent, parent_inbox, attached, held, quiet)
        };
        for target in released {
            self.unlock(&target, id);
        }
        // Someone joined it: the report is theirs, not the creator's. A busy
        // creator gets it in the run in flight, at its next step (decision
        // 0032 §1); an idle one, after the status below, as its next run.
        let queued = match (attached, &parent, parent_inbox) {
            (false, Some(parent), Some(inbox)) => inbox
                .send_tracked(
                    UserInput::text(report.clone()),
                    InputSource::Agent { id: id.to_owned() },
                    SendTarget::Steer,
                )
                .map(|pid| (parent.clone(), inbox, pid)),
            _ => None,
        };
        let joined = queued.is_some();
        // An idle producer is woken with it (decision 0032 §1), routed while
        // this agent still counts as working, so the tree cannot end in
        // between and lose it: a sub-agent is started here; main's route is
        // taken under the lock that marks this one done.
        let idle_producer = parent.clone().filter(|_| !attached && !joined && !quiet);
        let woke_sub = idle_producer
            .as_deref()
            .filter(|p| *p != MAIN)
            .is_some_and(|p| self.start_if_idle(p, UserInput::text(report.clone())));
        let waker = self.waker.read().clone();
        let source = InputSource::Agent { id: id.to_owned() };
        let mut left = false;
        let to_main = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            if attached {
                run.reports.insert(
                    id.to_owned(),
                    Kept {
                        report: report.clone(),
                        headline: format!("{id} finished · {}", stop.kind()),
                        quiet,
                    },
                );
                // Its join ended since: attached again until it is handed over.
                left = !run.attached.contains_key(id);
                run.attached.entry(id.to_owned()).or_insert(0);
            }
            let to_main = idle_producer.as_deref().filter(|p| *p == MAIN).map(|_| {
                let to_main = route_to_main(run, waker.is_some(), &report, &source);
                // Queued for main's next run — one on its way, or one to
                // come: told when that run begins (`begin_run`), with the
                // report, under the same lock, so a run beginning now
                // takes both or neither.
                if to_main == ToMain::Queued {
                    run.main_heads
                        .push((id.to_owned(), format!("{id} finished · {}", stop.kind())));
                }
                to_main
            });
            let Some(node) = run.nodes.get_mut(id) else {
                return;
            };
            if node.generation != generation {
                return;
            }
            node.status = match stop {
                RunStop::Completed { .. } => AgentStatus::Idle,
                other => AgentStatus::Stopped {
                    reason: other.kind().to_owned(),
                },
            };
            node.watch.ended = Some(outcome);
            node.watch.queued = queued;
            node.watch.started = None;
            to_main
        };
        if left {
            self.hand_over(id);
        }
        self.bump(id);
        if let (false, Some(parent)) = (attached, parent) {
            let headline = format!("{id} finished · {}", stop.kind());
            let woke = woke_sub || to_main == Some(ToMain::Wake);
            if joined || woke {
                self.record(AgentEvent::Reported {
                    from: id.to_owned(),
                    to: parent,
                    headline: headline.clone(),
                    woke,
                });
            }
            if to_main == Some(ToMain::Wake) {
                let wake = Wake {
                    from: id.to_owned(),
                    headline,
                    text: report,
                };
                self.call_waker(waker, wake, source);
            }
        }
        self.close_if_settled();
        self.park_later(id, generation);
    }

    /// Input for an idle main (an agent's message): the host's waker starts
    /// main's next run with it, or — no waker, or one on its way already —
    /// it is queued for that run. `false` when the tree is stopping and
    /// nothing will run.
    fn to_main(&self, wake: Wake, source: InputSource) -> bool {
        let waker = self.waker.read().clone();
        let route = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else {
                return false;
            };
            route_to_main(run, waker.is_some(), &wake.text, &source)
        };
        match route {
            ToMain::Wake => {
                self.call_waker(waker, wake, source);
                true
            }
            ToMain::Queued => true,
            ToMain::Nobody => false,
        }
    }

    /// Hand `wake` to the host's waker; one it could not take waits for
    /// main's next run. The tree stays while `waking` is set, so it is there.
    fn call_waker(&self, waker: Option<MainWaker>, wake: Wake, source: InputSource) {
        if !waker.is_some_and(|w| w(&wake)) {
            let mut guard = self.run.lock();
            if let Some(run) = guard.as_mut() {
                run.waking = false;
                run.main_pending.push((wake.text, source));
                run.main_heads.push((wake.from, wake.headline));
            }
        }
    }

    fn park_later(self: &Arc<Self>, id: &str, generation: u64) {
        let me = Arc::clone(self);
        let id = id.to_owned();
        let after = self.timing.park_after;
        tokio::spawn(async move {
            tokio::time::sleep(after).await;
            let parked = {
                let mut run = me.run.lock();
                match run.as_mut().and_then(|r| r.nodes.get_mut(&id)) {
                    Some(n) if n.generation == generation && n.status == AgentStatus::Idle => {
                        n.status = AgentStatus::Parked;
                        true
                    }
                    _ => false,
                }
            };
            if parked {
                me.bump(&id);
            }
        });
    }

    fn stall_watch(self: &Arc<Self>, id: &str, generation: u64) -> tokio::task::JoinHandle<()> {
        let me = Arc::clone(self);
        let id = id.to_owned();
        let after = self.timing.stall_after;
        tokio::spawn(async move {
            tokio::time::sleep(after).await;
            let parent_inbox = {
                let run = me.run.lock();
                run.as_ref().and_then(|r| {
                    let n = r.nodes.get(&id)?;
                    if n.generation != generation || !matches!(n.status, AgentStatus::Busy { .. }) {
                        return None;
                    }
                    r.nodes.get(n.parent.as_ref()?)?.inbox.clone()
                })
            };
            if let Some(inbox) = parent_inbox {
                inbox.send(
                    UserInput::text(format!(
                        "[{id} stalled] busy for {} min without finishing. Ask it, wait, or cancel it.",
                        after.as_secs() / 60
                    )),
                    InputSource::Agent { id: id.clone() },
                    SendTarget::Queue,
                );
            }
        })
    }

    /// Send a message through core: the router, then availability and locks,
    /// then the target's inbox. `from` is an agent id, `person` or `ext:<id>`.
    ///
    /// # Errors
    ///
    /// [`MessageError`] when the target does not exist, or a router or a
    /// closed agent refused it.
    pub fn send(
        self: &Arc<Self>,
        from: &str,
        to: &str,
        text: &str,
        mode: MessageMode,
    ) -> Result<Delivery, MessageError> {
        let router = Arc::clone(&*self.router.read());
        let mut target = to.to_owned();
        let mut mode = mode;
        let mut redirected = false;
        // A router may redirect; three hops is plenty, and ends a loop of them.
        for _ in 0..3 {
            let view = RunView {
                agents: self.list(),
            };
            if view.get(&target).is_none() {
                if self.run.lock().is_none() {
                    return Err(MessageError::NoRun);
                }
                return Err(MessageError::NoSuchAgent(target));
            }
            let envelope = Envelope {
                from: from.to_owned(),
                to: target.clone(),
                mode,
                text: text.to_owned(),
            };
            match router.route(&envelope, &view) {
                Route::Deliver => break,
                Route::Queue => {
                    mode = MessageMode::Queue;
                    break;
                }
                Route::Redirect(next) => {
                    redirected = true;
                    target = next;
                }
                Route::Reject { reason } => {
                    return Err(self.rejected(from, target, mode, text, reason));
                }
            }
        }
        let asked = mode;
        let mut resumed = None;
        let inbox = {
            let mut guard = self.run.lock();
            let run = guard.as_mut().ok_or(MessageError::NoRun)?;
            if target != MAIN
                // Where a router sent it is not where the person wrote.
                && let Err(why) = may_continue(run, &target, from == "person" && target == to)
            {
                drop(guard);
                return Err(self.rejected(from, target, mode, text, why));
            }
            let node = run
                .nodes
                .get(&target)
                .ok_or_else(|| MessageError::NoSuchAgent(target.clone()))?;
            let privileged = from == "person"
                || node.parent.as_deref() == Some(from)
                || run.locks.get(&target).is_some_and(|l| l.holder == from);
            match node.availability {
                Availability::Closed if !privileged => {
                    drop(guard);
                    let why =
                        format!("`{target}` is closed: only its parent or the person reach it");
                    return Err(self.rejected(from, target, mode, text, why));
                }
                Availability::Focused if mode == MessageMode::Steer && !privileged => {
                    mode = MessageMode::Queue;
                }
                _ => {}
            }
            if node.watch.spent_out && node.inbox.is_none() {
                drop(guard);
                let why = format!(
                    "`{target}` spent its budget and stopped: start a new agent for this, with the budget it needs"
                );
                return Err(self.rejected(from, target, mode, text, why));
            }
            if let AgentStatus::Stopped { reason } = &node.status {
                resumed = Some(reason.clone());
            }
            // Its brief is being written (decision 0034 §1): nothing runs
            // to steer, so the message waits for its first run.
            let briefing = node.watch.briefing.is_some();
            if briefing {
                mode = MessageMode::Queue;
            }
            (node.inbox.clone(), target == MAIN, briefing)
        };
        let (inbox, is_main, briefing) = inbox;
        let body = if from == "person" {
            text.to_owned()
        } else {
            format!("[message from {from} · {}] {text}", mode.as_str())
        };
        let source = source_of(from);
        let held = briefing && self.hold_for_brief(&target, &body, &source);
        // It started in between: its run's inbox takes it.
        let inbox = if briefing && !held {
            self.run
                .lock()
                .as_ref()
                .and_then(|r| r.nodes.get(&target))
                .and_then(|n| n.inbox.clone())
        } else {
            inbox
        };
        let delivered = held
            || inbox.as_ref().is_some_and(|i| {
                i.send(UserInput::text(body.clone()), source.clone(), mode.target())
            });
        if !delivered {
            if is_main {
                // Main is idle: an agent's message starts its next run, as a
                // report does (decision 0032 §1).
                let wake = Wake {
                    from: from.to_owned(),
                    headline: format!("message from {from}"),
                    text: body,
                };
                if from == "person" || !self.to_main(wake, source.clone()) {
                    return Err(MessageError::NoRun);
                }
            } else if !self.start_when(&target, UserInput::text(body.clone()), |run| {
                run.nodes
                    .get(&target)
                    .is_some_and(|n| n.inbox.is_none() && is_done(&n.status))
            }) {
                // Another message started it first: this one joins that run.
                resumed = None;
                let inbox = self
                    .run
                    .lock()
                    .as_ref()
                    .and_then(|r| r.nodes.get(&target))
                    .and_then(|n| n.inbox.clone());
                if !inbox
                    .is_some_and(|i| i.send(UserInput::text(body), source.clone(), mode.target()))
                {
                    let why = format!("`{target}` is finishing: send it again in a moment");
                    return Err(self.rejected(from, target, mode, text, why));
                }
            }
        } else {
            resumed = None;
        }
        let result = if redirected {
            "redirected"
        } else if mode == asked {
            "delivered"
        } else {
            "queued"
        };
        self.record(AgentEvent::Message {
            from: from.to_owned(),
            to: target.clone(),
            mode,
            result: result.to_owned(),
            text: text.to_owned(),
        });
        Ok(Delivery {
            to: target,
            mode,
            as_asked: mode == asked,
            resumed,
        })
    }

    /// Log a message that did not go, and say why.
    fn rejected(
        &self,
        from: &str,
        to: String,
        mode: MessageMode,
        text: &str,
        why: String,
    ) -> MessageError {
        self.record(AgentEvent::Message {
            from: from.to_owned(),
            to,
            mode,
            result: "rejected".to_owned(),
            text: text.to_owned(),
        });
        MessageError::Rejected(why)
    }

    /// Ask another agent a question and wait, suspended, for its reply.
    ///
    /// # Errors
    ///
    /// [`WaitError`] on a deadlock, a timeout, a missing agent or the run's
    /// end; a refused message is a deadlock-free [`WaitError::Stopped`].
    pub async fn ask(
        self: &Arc<Self>,
        from: &str,
        to: &str,
        question: &str,
        timeout: Option<Duration>,
    ) -> Result<String, WaitError> {
        let timeout = timeout.unwrap_or(self.timing.wait);
        let (id, rx) = {
            let mut run = self.run.lock();
            let run = run.as_mut().ok_or(WaitError::Stopped)?;
            if !run.nodes.contains_key(to) {
                return Err(WaitError::NoSuchAgent(to.to_owned()));
            }
            let id = run.next_ask;
            run.next_ask += 1;
            let (tx, rx) = oneshot::channel();
            run.asks.insert(id, (from.to_owned(), tx));
            (id, rx)
        };
        let _waiting = self.begin_wait(from, &[to.to_owned()], "ask")?;
        let text = format!("question #{id}: {question} (answer with the reply tool, id {id})");
        if let Err(e) = self.send(from, to, &text, MessageMode::Queue) {
            if let Some(run) = self.run.lock().as_mut() {
                run.asks.remove(&id);
            }
            return Err(match e {
                MessageError::NoSuchAgent(a) => WaitError::NoSuchAgent(a),
                MessageError::Rejected(why) => WaitError::Refused(why),
                _ => WaitError::Stopped,
            });
        }
        let answer = tokio::time::timeout(timeout, self.until(from, rx)).await;
        if let Some(run) = self.run.lock().as_mut() {
            run.asks.remove(&id);
        }
        match answer {
            Ok(result) => result,
            Err(_) => Err(WaitError::TimedOut(timeout)),
        }
    }

    /// Answer a question asked with [`Agents::ask`].
    ///
    /// # Errors
    ///
    /// When no question has that id.
    pub fn reply(&self, from: &str, id: u64, answer: &str) -> Result<String, MessageError> {
        let asked = self
            .run
            .lock()
            .as_mut()
            .and_then(|r| r.asks.remove(&id))
            .ok_or_else(|| MessageError::Rejected(format!("no open question #{id}")))?;
        let (asker, tx) = asked;
        let _ = tx.send(format!("[{from} answers #{id}] {answer}"));
        Ok(asker)
    }

    /// Wait, suspended, until `targets` are done (all of them, or any one),
    /// and receive one outcome per target (decision 0030 §1): its report, its
    /// failure, its budget stop or cancellation with what it found so far —
    /// or, for one still working, where it is.
    ///
    /// A report handed over here is withdrawn from the waiter's queue, so it
    /// is not delivered twice. Every `check_in` (default: the shortest a
    /// target was spawned with, else [`DEFAULT_CHECK_IN`]) the wait returns
    /// with a digest of those still working, woken [`Woke::CheckIn`]; at
    /// `timeout` it returns the same, woken [`Woke::TimedOut`].
    ///
    /// # Errors
    ///
    /// [`WaitError`] on a deadlock, a missing agent or the run's end.
    pub async fn wait_for(
        self: &Arc<Self>,
        waiter: &str,
        targets: &[String],
        all: bool,
        timeout: Option<Duration>,
        check_in: Option<Duration>,
    ) -> Result<WaitReport, WaitError> {
        let timeout = timeout.unwrap_or(self.timing.wait);
        for t in targets {
            if self.get(t).is_none() {
                return Err(WaitError::NoSuchAgent(t.clone()));
            }
        }
        let check_in = check_in.unwrap_or_else(|| {
            let run = self.run.lock();
            run.as_ref()
                .and_then(|r| {
                    targets
                        .iter()
                        .filter_map(|t| r.nodes.get(t)?.watch.check_in)
                        .min()
                })
                .unwrap_or(DEFAULT_CHECK_IN)
        });
        let waiting = self.begin_wait(waiter, targets, "wait")?;
        let stopped = self.cancel_of(waiter);
        let mut rx = self.changed.subscribe();
        let check = || {
            let run = self.run.lock();
            let Some(run) = run.as_ref() else {
                return Err(WaitError::Stopped);
            };
            if let Some(cycle) = run.failed.get(waiter) {
                return Err(WaitError::Deadlock(cycle.clone()));
            }
            let idle = |t: &String| run.nodes.get(t).is_none_or(|n| is_done(&n.status));
            Ok(if all {
                targets.iter().all(idle)
            } else {
                targets.iter().any(idle)
            })
        };
        let (limit, on_limit) = if check_in < timeout {
            (check_in, Woke::CheckIn)
        } else {
            (timeout, Woke::TimedOut)
        };
        let waited = tokio::time::timeout(limit, async {
            loop {
                if check()? {
                    return Ok(());
                }
                tokio::select! {
                    () = stopped.cancelled() => return Err(WaitError::Stopped),
                    r = rx.changed() => if r.is_err() { return Err(WaitError::Stopped) },
                }
            }
        })
        .await;
        let woke = match waited {
            Ok(Ok(())) => Woke::Done,
            Ok(Err(e)) => return Err(e),
            Err(_) => on_limit,
        };
        drop(waiting);
        Ok(WaitReport {
            woke,
            agents: self.outcomes(waiter, targets).await,
        })
    }

    /// One outcome per target, as `waiter` receives it: an ended one is
    /// taken back from the waiter's queue, a working one is a digest.
    async fn outcomes(&self, waiter: &str, targets: &[String]) -> Vec<AgentOutcome> {
        enum Seen {
            Ended(AgentOutcome, Option<(Arc<Inbox>, u64)>),
            Working(AgentStatus, BranchId),
            Gone,
        }
        let mut out = Vec::with_capacity(targets.len());
        for t in targets {
            let seen = {
                let mut run = self.run.lock();
                match run.as_mut().and_then(|r| r.nodes.get_mut(t)) {
                    Some(n) if is_done(&n.status) => {
                        let queued = match n.watch.queued.take() {
                            Some((to, inbox, id)) if to == waiter => Some((inbox, id)),
                            other => {
                                n.watch.queued = other;
                                None
                            }
                        };
                        let ended = n.watch.ended.clone().unwrap_or_else(|| AgentOutcome {
                            agent: t.clone(),
                            outcome: OutcomeKind::Report,
                            report: Some(format!("{}, with nothing to report", n.status.word())),
                            why: None,
                            found_so_far: None,
                            steps: None,
                            since_secs: None,
                            processes: Vec::new(),
                            note: n.watch.note.clone(),
                            next: None,
                        });
                        Seen::Ended(ended, queued)
                    }
                    Some(n) => Seen::Working(n.status.clone(), n.scope.branch),
                    None => Seen::Gone,
                }
            };
            match seen {
                Seen::Ended(outcome, queued) => {
                    if let Some((inbox, id)) = queued {
                        inbox.withdraw(id);
                    }
                    out.push(outcome);
                }
                Seen::Working(status, branch) => {
                    let look = report::Look::of(&*self.store, branch).await;
                    let run = self.run.lock();
                    let empty = report::Watch::default();
                    let watch = run
                        .as_ref()
                        .and_then(|r| r.nodes.get(t))
                        .map_or(&empty, |n| &n.watch);
                    out.push(report::digest(
                        t,
                        &status,
                        watch,
                        self.timing.stall_after,
                        &look,
                    ));
                }
                Seen::Gone => out.push(AgentOutcome {
                    agent: t.clone(),
                    outcome: OutcomeKind::Failed,
                    report: None,
                    why: Some("it is gone: the run it belonged to ended".to_owned()),
                    found_so_far: None,
                    steps: None,
                    since_secs: None,
                    processes: Vec::new(),
                    note: None,
                    next: None,
                }),
            }
        }
        out
    }

    /// Look at an agent (decision 0030 §2): its state, what it is doing, its
    /// last steps, its turns and cost, its report; with `thread`, its own
    /// thread too. Reads only.
    ///
    /// # Errors
    ///
    /// When there is no such agent, in words.
    pub async fn inspect(&self, id: &str, thread: bool) -> Result<Inspection, String> {
        let (status, parent, branch) = {
            let run = self.run.lock();
            let run = run.as_ref().ok_or_else(|| "no run is going".to_owned())?;
            let n = run.nodes.get(id).ok_or_else(|| {
                let known: Vec<&str> = run.order.iter().map(String::as_str).collect();
                format!(
                    "no agent `{id}` in this run; there are: {}",
                    known.join(", ")
                )
            })?;
            (n.status.clone(), n.parent.clone(), n.scope.branch)
        };
        let rows = self.store.turns(branch).await.unwrap_or_default();
        let look = report::Look::from_rows(&rows);
        let outcome = {
            let run = self.run.lock();
            let empty = report::Watch::default();
            let watch = run
                .as_ref()
                .and_then(|r| r.nodes.get(id))
                .map_or(&empty, |n| &n.watch);
            match (&watch.ended, is_done(&status)) {
                (Some(ended), true) => ended.clone(),
                _ => report::digest(id, &status, watch, self.timing.stall_after, &look),
            }
        };
        let skip = look.steps.len().saturating_sub(5);
        Ok(Inspection {
            agent: id.to_owned(),
            parent,
            state: status.word().to_owned(),
            outcome,
            current: look.current.as_ref().map(report::step_words),
            last_steps: look
                .steps
                .iter()
                .skip(skip)
                .map(report::step_words)
                .collect(),
            turns: look.turns,
            cost: look.cost(),
            thread: thread.then(|| report::thread_of(&rows)),
        })
    }

    /// Take `target`'s lock for `holder`, waiting (suspended, FIFO) while
    /// another holds it. The holder may then steer it even when it is focused.
    ///
    /// # Errors
    ///
    /// [`WaitError`] on a deadlock, a timeout, a missing agent or the run's
    /// end.
    pub async fn lock(
        self: &Arc<Self>,
        holder: &str,
        target: &str,
        timeout: Option<Duration>,
    ) -> Result<LockGuard, WaitError> {
        let timeout = timeout.unwrap_or(self.timing.wait);
        let (rx, current) = {
            let mut guard = self.run.lock();
            let run = guard.as_mut().ok_or(WaitError::Stopped)?;
            if !run.nodes.contains_key(target) {
                return Err(WaitError::NoSuchAgent(target.to_owned()));
            }
            match run.locks.get_mut(target) {
                None => {
                    run.locks.insert(
                        target.to_owned(),
                        Lock {
                            holder: holder.to_owned(),
                            waiters: VecDeque::new(),
                        },
                    );
                    drop(guard);
                    return Ok(self.granted(holder, target));
                }
                Some(lock) => {
                    let (tx, rx) = oneshot::channel();
                    lock.waiters.push_back((holder.to_owned(), tx));
                    (rx, lock.holder.clone())
                }
            }
        };
        let waiting = self.begin_wait(holder, &[current], "lock");
        let result = match waiting {
            Err(e) => Err(e),
            Ok(_waiting) => match tokio::time::timeout(timeout, self.until(holder, rx)).await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(WaitError::TimedOut(timeout)),
            },
        };
        match result {
            Ok(()) => Ok(self.granted(holder, target)),
            Err(e) => {
                // Out of the queue; if the lock was handed over meanwhile,
                // hand it on.
                let handed = {
                    let mut run = self.run.lock();
                    run.as_mut()
                        .and_then(|r| r.locks.get_mut(target))
                        .is_some_and(|l| {
                            l.waiters.retain(|(w, _)| w != holder);
                            l.holder == holder
                        })
                };
                if handed {
                    self.unlock(target, holder);
                }
                Err(e)
            }
        }
    }

    /// Take `target`'s lock only if it is free.
    #[must_use]
    pub fn try_lock(self: &Arc<Self>, holder: &str, target: &str) -> Option<LockGuard> {
        {
            let mut run = self.run.lock();
            let run = run.as_mut()?;
            if !run.nodes.contains_key(target) || run.locks.contains_key(target) {
                return None;
            }
            run.locks.insert(
                target.to_owned(),
                Lock {
                    holder: holder.to_owned(),
                    waiters: VecDeque::new(),
                },
            );
        }
        Some(self.granted(holder, target))
    }

    fn granted(self: &Arc<Self>, holder: &str, target: &str) -> LockGuard {
        self.record(AgentEvent::Lock {
            target: target.to_owned(),
            holder: Some(holder.to_owned()),
        });
        self.bump(target);
        LockGuard {
            agents: Arc::clone(self),
            target: target.to_owned(),
            holder: holder.to_owned(),
        }
    }

    fn unlock(&self, target: &str, holder: &str) {
        {
            let mut run = self.run.lock();
            let Some(run) = run.as_mut() else { return };
            let Some(lock) = run.locks.get_mut(target) else {
                return;
            };
            if lock.holder != holder {
                return;
            }
            // First in, first out; a waiter who gave up is skipped.
            loop {
                match lock.waiters.pop_front() {
                    Some((next, tx)) => {
                        if tx.send(()).is_ok() {
                            lock.holder = next;
                            break;
                        }
                    }
                    None => {
                        run.locks.remove(target);
                        break;
                    }
                }
            }
        }
        let holder = self
            .run
            .lock()
            .as_ref()
            .and_then(|r| r.locks.get(target).map(|l| l.holder.clone()));
        self.record(AgentEvent::Lock {
            target: target.to_owned(),
            holder,
        });
        self.bump(target);
    }

    /// Claim a resource (a file, an area) for an agent. A second claim is
    /// refused before the second edit, naming who holds it.
    ///
    /// # Errors
    ///
    /// The holder's id when someone else has it.
    pub fn claim(&self, agent: &str, resource: &str) -> Result<(), String> {
        {
            let mut run = self.run.lock();
            let run = run.as_mut().ok_or_else(|| "no run is going".to_owned())?;
            match run.claims.get(resource) {
                Some(holder) if holder != agent => return Err(holder.clone()),
                Some(_) => return Ok(()),
                None => {
                    run.claims.insert(resource.to_owned(), agent.to_owned());
                }
            }
        }
        self.record(AgentEvent::Claim {
            resource: resource.to_owned(),
            by: Some(agent.to_owned()),
        });
        Ok(())
    }

    /// Release a claim. `false` when the agent did not hold it.
    pub fn release(&self, agent: &str, resource: &str) -> bool {
        let released = self
            .run
            .lock()
            .as_mut()
            .is_some_and(|r| match r.claims.get(resource) {
                Some(holder) if holder == agent => {
                    r.claims.remove(resource);
                    true
                }
                _ => false,
            });
        if released {
            self.record(AgentEvent::Claim {
                resource: resource.to_owned(),
                by: None,
            });
        }
        released
    }

    /// Who holds a resource.
    #[must_use]
    pub fn claimed_by(&self, resource: &str) -> Option<String> {
        self.run
            .lock()
            .as_ref()
            .and_then(|r| r.claims.get(resource).cloned())
    }

    /// The ledgers main's run charges, shared with every agent under it
    /// ([`Agents::begin_run`] starts a new one unless a report woke main).
    #[must_use]
    pub fn main_ledgers(&self) -> Vec<Arc<Ledger>> {
        self.run
            .lock()
            .as_ref()
            .and_then(|r| r.nodes.get(MAIN))
            .map(|m| m.ledgers.clone())
            .unwrap_or_default()
    }

    /// Cancel an agent and its whole subtree.
    pub fn cancel(&self, id: &str) -> bool {
        self.cancel_by(id, None)
    }

    /// [`Agents::cancel`], saying who stopped it: its producer is told
    /// (decision 0030 §1), with what it found so far.
    pub fn cancel_by(&self, id: &str, by: Option<&str>) -> bool {
        let token = self
            .run
            .lock()
            .as_mut()
            .and_then(|r| r.nodes.get_mut(id))
            .map(|n| {
                if let Some(by) = by {
                    n.watch.stopped_by = Some(by.to_owned());
                }
                n.cancel.clone()
            });
        token.is_some_and(|t| {
            t.cancel();
            true
        })
    }

    /// Put `waiter` on the graph, waiting on `targets`, and mark it waiting.
    fn begin_wait(
        &self,
        waiter: &str,
        targets: &[String],
        why: &str,
    ) -> Result<Waiting<'_>, WaitError> {
        {
            let mut guard = self.run.lock();
            let run = guard.as_mut().ok_or(WaitError::Stopped)?;
            if let Err(cycle) = run.graph.wait(waiter, targets) {
                // Every wait on the cycle fails, not only the one closing it.
                for member in &cycle {
                    if member != waiter {
                        run.failed.insert(member.clone(), cycle.clone());
                    }
                }
                drop(guard);
                self.changed.send_modify(|g| *g += 1);
                return Err(WaitError::Deadlock(cycle));
            }
            if let Some(node) = run.nodes.get_mut(waiter) {
                node.status = AgentStatus::Waiting {
                    on: targets.to_vec(),
                    why: why.to_owned(),
                };
                node.watch.waiting_since = Some(std::time::Instant::now());
            }
        }
        self.bump(waiter);
        Ok(Waiting {
            agents: self,
            waiter: waiter.to_owned(),
        })
    }

    /// Await `rx`, unless a deadlock fails this waiter first.
    async fn until<T>(&self, waiter: &str, rx: oneshot::Receiver<T>) -> Result<T, WaitError> {
        let mut changes = self.changed.subscribe();
        // The waiter's run stopping ends the wait: a stopped run leaves no
        // wait behind (decision 0014 §2).
        let stopped = self.cancel_of(waiter);
        tokio::pin!(rx);
        loop {
            if let Some(cycle) = self
                .run
                .lock()
                .as_ref()
                .and_then(|r| r.failed.get(waiter).cloned())
            {
                return Err(WaitError::Deadlock(cycle));
            }
            tokio::select! {
                got = &mut rx => return got.map_err(|_| WaitError::Stopped),
                () = stopped.cancelled() => return Err(WaitError::Stopped),
                changed = changes.changed() => {
                    if changed.is_err() {
                        return Err(WaitError::Stopped);
                    }
                }
            }
        }
    }

    /// An agent's cancel token, or one already cancelled when it is gone.
    fn cancel_of(&self, id: &str) -> CancellationToken {
        self.run
            .lock()
            .as_ref()
            .and_then(|r| r.nodes.get(id))
            .map_or_else(
                || {
                    let t = CancellationToken::new();
                    t.cancel();
                    t
                },
                |n| n.cancel.clone(),
            )
    }

    fn bump(&self, id: &str) {
        let info = self.get(id);
        self.changed.send_modify(|g| *g += 1);
        if let Some(info) = info {
            self.record(AgentEvent::Changed { info });
        }
    }

    fn record(&self, event: AgentEvent) {
        // A change is a snapshot of state `get` already answers; kept, it grows with the session.
        if !matches!(event, AgentEvent::Changed { .. }) {
            let mut log = self.log.lock();
            log.push_back(event.clone());
            if log.len() > LOG_CAP {
                // A sub-agent's model is read from its `Spawned`: other events go first.
                let at = log
                    .iter()
                    .position(|e| !matches!(e, AgentEvent::Spawned { .. }))
                    .unwrap_or(0);
                log.remove(at);
            }
        }
        let sink = self.sink.read().clone();
        if let Some(sink) = sink {
            sink(&event);
        }
        let _ = self.events.send(event);
    }
}

fn info_of(run: &RunState, id: &str) -> Option<AgentInfo> {
    let n = run.nodes.get(id)?;
    Some(AgentInfo {
        id: id.to_owned(),
        parent: n.parent.clone(),
        depth: n.depth,
        status: n.status.clone(),
        availability: n.availability,
        locked_by: run.locks.get(id).map(|l| l.holder.clone()),
    })
}

fn info_all(run: &RunState) -> Vec<AgentInfo> {
    run.order.iter().filter_map(|id| info_of(run, id)).collect()
}

/// `up`, then a ledger of `budget`'s own when it is capped.
fn chain(up: &[Arc<Ledger>], budget: &Budget) -> Vec<Arc<Ledger>> {
    up.iter().cloned().chain(Ledger::of(budget)).collect()
}

/// What `parent` and every capped agent above it have left, in micro-USD:
/// the least of them; `None` when none caps money (decision 0029).
fn usd_left(run: &RunState, parent: &str) -> Option<u64> {
    run.nodes
        .get(parent)?
        .ledgers
        .iter()
        .filter_map(|l| l.micro_usd_left())
        .min()
}

/// Resolve `id`'s cap from every level (decision 0029 §2), narrowed to
/// what its parent has left, and promise its money out of the parent's: the
/// budget it runs with.
fn reserve_cap(
    run: &mut RunState,
    parent: &str,
    id: &str,
    spec: &SpawnSpec,
    brief: orrery_ext_api::offer::SpawnCap,
    budget: Budget,
) -> Budget {
    let Some(parent_budget) = run.nodes.get(parent).map(|p| p.budget) else {
        return budget;
    };
    let resolved = budget::resolve(spec.call_cap, brief, spec.config_cap);
    let cap = budget::narrow(resolved, parent_budget.max_turns, usd_left(run, parent))
        // Spent by a sibling meanwhile: the least a metered cap can be.
        .unwrap_or(budget::Cap {
            max_micro_usd: Some(1),
            usd_from: Some(budget::Level::Parent),
            ..resolved
        });
    run.caps.insert(id.to_owned(), cap);
    Budget {
        max_turns: cap.max_turns,
        max_micro_usd: cap.max_micro_usd,
        ..budget
    }
}

/// `budget` less what its brief spent (decision 0026): a capped agent keeps
/// at least a token and a micro-dollar, so it still starts and stops on its
/// cap.
fn charged(budget: Budget, spent: &orrery_proto::Usage) -> Budget {
    Budget {
        max_tokens: match budget.max_tokens {
            0 => 0,
            t => t.saturating_sub(spent.total_tokens()).max(1),
        },
        max_micro_usd: budget.max_micro_usd.map(|c| {
            if c == 0 {
                0
            } else {
                c.saturating_sub(spent.micro_usd.unwrap_or(0)).max(1)
            }
        }),
        ..budget
    }
}

/// A sub-agent's cap and where each part came from (decision 0029): `16
/// turns (sub-agent default)`. `None` for the main agent, or one not in the
/// run.
#[must_use]
pub fn cap_of(agents: &Agents, id: &str) -> Option<budget::Cap> {
    agents
        .run
        .lock()
        .as_ref()
        .and_then(|r| r.caps.get(id).copied())
}

/// A child's budget: asked for, never more than what its parent and every
/// capped agent above it have left. What it spends comes off theirs too.
fn child_budget(parent: &Node, asked: Option<Budget>) -> Result<Budget, SpawnError> {
    let p = parent.budget;
    let left = parent.ledgers.iter().filter_map(|l| l.tokens_left()).min();
    let remaining = left.unwrap_or(0);
    let mut b = asked.unwrap_or(p);
    // Each ceiling narrows: a limited parent cannot have an unlimited child.
    let narrow = |mine: u64, theirs: u64| -> u64 {
        match (mine, theirs) {
            (0, t) => t,
            (m, 0) => m,
            (m, t) => m.min(t),
        }
    };
    b.max_turns =
        u32::try_from(narrow(u64::from(b.max_turns), u64::from(p.max_turns))).unwrap_or(u32::MAX);
    b.wall_clock_ms = narrow(b.wall_clock_ms, p.wall_clock_ms);
    if left.is_some() {
        if remaining == 0 {
            return Err(SpawnError::LimitExceeded {
                key: "budget.maxTokens".to_owned(),
                asked: b.max_tokens.max(1),
                limit: 0,
            });
        }
        let want = if b.max_tokens == 0 {
            remaining
        } else {
            b.max_tokens
        };
        if want > remaining {
            return Err(SpawnError::LimitExceeded {
                key: "budget.maxTokens".to_owned(),
                asked: want,
                limit: remaining,
            });
        }
        b.max_tokens = want;
    }
    Ok(b)
}

/// The last row with every tool call before it answered. A copy that ended on
/// an open call, as the one that spawns is, would be refused by a provider.
fn settled(rows: &[orrery_session::TurnRow]) -> Option<orrery_proto::TurnId> {
    let mut open = std::collections::HashSet::new();
    let mut last = None;
    for row in rows {
        match &row.kind {
            TurnKind::Assistant { content, .. } => {
                open.extend(content.iter().filter_map(|b| match b {
                    orrery_proto::ContentBlock::ToolUse { call, .. } => Some(*call),
                    _ => None,
                }));
            }
            TurnKind::ToolResult { call, .. } => {
                open.remove(call);
            }
            _ => {}
        }
        if open.is_empty() {
            last = Some(row.id);
        }
    }
    last
}

/// Whether a message may reach `id`, given that someone may have stopped it.
/// Only the person continues a stopped agent: it gets a cancel token its
/// producer's stop still reaches. One stopped while it did nothing keeps its
/// status, so the token says it.
fn may_continue(run: &mut RunState, id: &str, person: bool) -> Result<(), String> {
    let Some(node) = run.nodes.get(id) else {
        return Ok(());
    };
    let cancelled =
        matches!(&node.status, AgentStatus::Stopped { reason } if reason == "cancelled");
    if !cancelled && !node.cancel.is_cancelled() {
        return Ok(());
    }
    if !is_done(&node.status) {
        return Err(format!("`{id}` is stopping: send it again in a moment"));
    }
    if !person {
        let ended = node.watch.ended.as_ref().filter(|_| cancelled);
        let by = ended.and_then(|o| o.why.as_deref());
        return Err(format!(
            "`{id}` was stopped by {}: only the person can continue it. Start a new agent for more work",
            by.unwrap_or("a stop request")
        ));
    }
    let parent = node.parent.clone().unwrap_or_else(|| MAIN.to_owned());
    let above = match run.nodes.get(&parent) {
        // Main is idle: its last run's token says nothing of the next.
        Some(p) if parent == MAIN && p.inbox.is_none() => &run.tree,
        Some(p) => &p.cancel,
        None => &run.tree,
    };
    if above.is_cancelled() {
        return Err(format!(
            "`{parent}`, which started `{id}`, was stopped too: write to `{parent}` first"
        ));
    }
    let cancel = above.child_token();
    if let Some(node) = run.nodes.get_mut(id) {
        node.cancel = cancel;
    }
    Ok(())
}

/// Whether an agent's run is over, for now or for good.
fn is_done(status: &AgentStatus) -> bool {
    matches!(
        status,
        AgentStatus::Idle | AgentStatus::Parked | AgentStatus::Stopped { .. }
    )
}

/// Where input for an idle main goes (decision 0032 §1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToMain {
    /// To the host's waker: main's next run starts with it.
    Wake,
    /// Queued for main's next run: no waker, or a run is on its way.
    Queued,
    /// Nowhere: the tree is stopping.
    Nobody,
}

/// Under the run lock: take the route for input to an idle main. `Wake`
/// marks a run on its way, so the tree stays until it begins.
fn route_to_main(run: &mut RunState, has_waker: bool, text: &str, source: &InputSource) -> ToMain {
    if run.stopping {
        return ToMain::Nobody;
    }
    if has_waker && !run.waking {
        run.waking = true;
        ToMain::Wake
    } else {
        run.main_pending.push((text.to_owned(), source.clone()));
        ToMain::Queued
    }
}

/// What an idle main is told when the tree its agents worked in was stopped
/// by something other than a person: a cap, a denial, a failure. `None` for
/// a stop someone chose, or when no agent was at work.
fn stopped_wake(stop: &RunStop, stopped: &[String]) -> Option<Wake> {
    let why = match stop {
        RunStop::LimitExceeded {
            key, asked, limit, ..
        } => format!("asked for {asked}, the limit is {limit} ({key})"),
        RunStop::Denied { reason, rule, .. } => format!("denied by `{rule}`: {reason}"),
        RunStop::BudgetExhausted { budget, .. } => format!("the {budget:?} budget ran out"),
        RunStop::Failed { message, .. } => message.clone(),
        _ => return None,
    };
    if stopped.is_empty() {
        return None;
    }
    let headline = format!("agents stopped · {}", stop.kind());
    Some(Wake {
        from: stopped[0].clone(),
        text: format!(
            "[{headline}] {why}. Stopped with it: {}.",
            stopped.join(", ")
        ),
        headline,
    })
}

/// Whether an agent is at work: running, or waiting inside a call.
fn is_working(status: &AgentStatus) -> bool {
    matches!(
        status,
        AgentStatus::Busy { .. } | AgentStatus::Waiting { .. }
    )
}

fn source_of(from: &str) -> InputSource {
    if from == "person" {
        InputSource::Person
    } else if let Some(ext) = from.strip_prefix("ext:") {
        InputSource::Extension { id: ext.to_owned() }
    } else {
        InputSource::Agent {
            id: from.to_owned(),
        }
    }
}

fn first_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    if line.chars().count() > 60 {
        format!("{}…", line.chars().take(59).collect::<String>())
    } else {
        line.to_owned()
    }
}

/// The branch an agent runs on, for a caller that needs its transcript.
#[must_use]
pub fn branch_of(agents: &Agents, id: &str) -> Option<BranchId> {
    agents
        .run
        .lock()
        .as_ref()
        .and_then(|r| r.nodes.get(id))
        .map(|n| n.scope.branch)
}

/// The brief an agent of the run started from (decision 0026), when it was
/// written one.
#[must_use]
pub fn brief_of(agents: &Agents, id: &str) -> Option<String> {
    agents
        .run
        .lock()
        .as_ref()
        .and_then(|r| r.nodes.get(id))
        .and_then(|n| n.brief.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_sees_only_what_its_parent_covers() {
        let parent = vec!["builtin.*".to_owned(), "git.status".to_owned()];
        assert!(orrery_proto::covers(&parent, "builtin.read"));
        assert!(orrery_proto::covers(&parent, "git.status"));
        assert!(!orrery_proto::covers(&parent, "git.push"));
        assert!(
            !orrery_proto::covers(&parent, "*"),
            "a pattern wider than the parent's"
        );
        assert!(orrery_proto::covers(&["*".to_owned()], "anything.at_all"));
    }

    #[test]
    fn a_child_budget_comes_out_of_the_parents_share() {
        let node = |max_tokens, spent: u64| Node {
            parent: None,
            depth: 0,
            scope: AgentScope {
                agent: MAIN.into(),
                branch: BranchId::new(),
                tools: vec![],
                grant: orrery_proto::Grant::nothing(),
            },
            limits: AgentLimits::default(),
            budget: Budget {
                max_turns: 16,
                max_tokens,
                wall_clock_ms: 0,
                max_micro_usd: None,
            },
            ledgers: {
                let l = chain(
                    &[],
                    &Budget {
                        max_tokens,
                        ..Budget::default()
                    },
                );
                for l in &l {
                    l.charge(&orrery_proto::Usage {
                        input_tokens: spent,
                        ..orrery_proto::Usage::default()
                    });
                }
                l
            },
            status: AgentStatus::Idle,
            availability: Availability::Open,
            inbox: None,
            cancel: CancellationToken::new(),
            children: vec![],
            result: None,
            generation: 0,
            model: None,
            effort: None,
            system_prompt: None,
            brief: None,
            watch: report::Watch::default(),
        };
        let asked = |t| Budget {
            max_turns: 100,
            max_tokens: t,
            wall_clock_ms: 0,
            max_micro_usd: None,
        };
        let b = child_budget(&node(1000, 400), Some(asked(500))).unwrap();
        assert_eq!(b.max_tokens, 500);
        assert_eq!(b.max_turns, 16, "turns narrow to the parent's");
        assert!(matches!(
            child_budget(&node(1000, 800), Some(asked(500))),
            Err(SpawnError::LimitExceeded { limit: 200, .. })
        ));
        assert_eq!(
            child_budget(&node(1000, 800), Some(asked(0)))
                .unwrap()
                .max_tokens,
            200,
            "an unlimited ask under a limited parent gets what is left"
        );
    }
}
