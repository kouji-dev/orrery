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
//! - **Cancelling an agent cancels its subtree**; a parent's run stays open
//!   while a child works (a hold), and the child's result reaches it as a
//!   queued message.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod graph;
pub mod limits;
pub mod router;
pub mod tools;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use orrery_kernel::{Hold, Inbox, Kernel, TurnInput};
use orrery_proto::{
    AgentInfo, AgentScope, AgentStatus, Availability, BranchId, Budget, GrantSpec, InputSource,
    MessageMode, RunStop, SendTarget, SessionId, Subject, UserInput,
};
use orrery_session::SessionStore;
use parking_lot::{Mutex, RwLock};
use tokio::sync::{Semaphore, oneshot, watch};
use tokio_util::sync::CancellationToken;

pub use graph::WaitGraph;
pub use limits::{AgentLimits, Timing};
pub use router::{DefaultRouter, Envelope, Route, Router, RunView, SiblingsViaParent};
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

fn cancel_of_main(run: &Mutex<Option<RunState>>) -> Option<CancellationToken> {
    run.lock().as_ref().map(|r| r.main_cancel.clone())
}

/// Told of every [`AgentEvent`], in order, as it happens.
pub type AgentSink = Arc<dyn Fn(&AgentEvent) + Send + Sync>;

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
    /// Its own system prompt (decision 0021): after the harness's, never in
    /// place of it.
    pub system_prompt: Option<String>,
    /// It starts empty (decision 0021's `fresh`): its branch has none of its
    /// parent's turns. Otherwise it forks where its parent is now.
    pub fresh: bool,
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
    /// An agent joined the tree.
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
}

struct Node {
    parent: Option<String>,
    depth: u32,
    scope: AgentScope,
    limits: AgentLimits,
    budget: Budget,
    /// Tokens promised to children, out of `budget.max_tokens`.
    reserved: u64,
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
    /// Its own system prompt, when it was spawned with one (decision 0021).
    system_prompt: Option<String>,
}

struct Lock {
    holder: String,
    waiters: VecDeque<(String, oneshot::Sender<()>)>,
}

struct RunState {
    session: SessionId,
    main_cancel: CancellationToken,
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
    /// Agents someone is joining: their report goes to the joiner, not their
    /// creator's inbox.
    attached: std::collections::HashSet<String>,
    /// Reports of joined agents whose runs ended, by agent.
    reports: HashMap<String, String>,
}

/// The agent tree of the session's run in flight.
pub struct Agents {
    kernel: Arc<Kernel>,
    store: Arc<dyn SessionStore>,
    ceiling: AgentLimits,
    timing: Timing,
    router: RwLock<Arc<dyn Router>>,
    run: Mutex<Option<RunState>>,
    changed: watch::Sender<u64>,
    log: Mutex<Vec<AgentEvent>>,
    events: tokio::sync::broadcast::Sender<AgentEvent>,
    /// Told of every event, in order, synchronously: what the session log is
    /// written from.
    sink: RwLock<Option<AgentSink>>,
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
    pub fn new(kernel: Arc<Kernel>, store: Arc<dyn SessionStore>, ceiling: AgentLimits) -> Arc<Self> {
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
            log: Mutex::new(Vec::new()),
            events,
            sink: RwLock::new(None),
            me: me.clone(),
        })
    }

    /// Be told of every event, in order, as it happens.
    pub fn set_sink(&self, sink: AgentSink) {
        *self.sink.write() = Some(sink);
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

    /// Everything that happened in the tree since the process began.
    #[must_use]
    pub fn log(&self) -> Vec<AgentEvent> {
        self.log.lock().clone()
    }

    /// The main agent's run began: it is the root of a new tree.
    pub fn begin_run(
        &self,
        session: SessionId,
        scope: AgentScope,
        inbox: Arc<Inbox>,
        cancel: CancellationToken,
    ) {
        let mut nodes = BTreeMap::new();
        nodes.insert(
            MAIN.to_owned(),
            Node {
                parent: None,
                depth: 0,
                scope,
                limits: self.ceiling,
                budget: self.kernel.config().budget,
                reserved: 0,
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
                system_prompt: None,
            },
        );
        *self.run.lock() = Some(RunState {
            session,
            main_cancel: cancel,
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
            attached: std::collections::HashSet::new(),
            reports: HashMap::new(),
        });
        self.bump(MAIN);
        self.watch_progress(cancel_of_main(&self.run));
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
                    me.record(AgentEvent::NoProgress { waits: waits.clone() });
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
                AgentStatus::Waiting { on, why } => waits.push(format!("{id} waits on {} ({why})", on.join(", "))),
                _ => {}
            }
        }
        (!waits.is_empty()).then_some(waits)
    }

    /// The extension that spawned an agent, when one did.
    #[must_use]
    pub fn owner(&self, id: &str) -> Option<String> {
        self.run.lock().as_ref().and_then(|r| r.owners.get(id).cloned())
    }

    /// The agents an extension spawned that are still working or waiting.
    #[must_use]
    pub fn working_owned_by(&self, ext: &str) -> Vec<String> {
        let run = self.run.lock();
        let Some(run) = run.as_ref() else { return Vec::new() };
        run.owners
            .iter()
            .filter(|(id, o)| {
                o.as_str() == ext
                    && run.nodes.get(*id).is_some_and(|n| {
                        matches!(n.status, AgentStatus::Busy { .. } | AgentStatus::Waiting { .. })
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
        let Some(run) = run.as_ref() else { return (Vec::new(), Vec::new()) };
        let mut owners = std::collections::BTreeSet::new();
        let mut unowned = Vec::new();
        for (id, n) in &run.nodes {
            if id == MAIN || !matches!(n.status, AgentStatus::Busy { .. } | AgentStatus::Waiting { .. }) {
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
    /// of its creator's inbox. Suspended meanwhile.
    ///
    /// # Errors
    ///
    /// When there is no such agent, or the run ends first.
    pub async fn join(&self, id: &str) -> Result<String, String> {
        {
            let mut run = self.run.lock();
            let run = run.as_mut().ok_or_else(|| "no run is going".to_owned())?;
            if !run.nodes.contains_key(id) {
                return Err(format!("no agent `{id}` in this run"));
            }
            run.attached.insert(id.to_owned());
        }
        let mut rx = self.changed.subscribe();
        loop {
            {
                let mut run = self.run.lock();
                let Some(run) = run.as_mut() else {
                    return Err(format!("the run ended before `{id}` did"));
                };
                if let Some(report) = run.reports.remove(id) {
                    run.attached.remove(id);
                    return Ok(report);
                }
            }
            if rx.changed().await.is_err() {
                return Err(format!("the run ended before `{id}` did"));
            }
        }
    }

    /// Whether a run is going: agents can be spawned into it.
    #[must_use]
    pub fn in_run(&self) -> bool {
        self.run.lock().is_some()
    }

    /// The main agent's run ended: every agent in the tree is cancelled.
    pub fn end_run(&self) {
        let run = self.run.lock().take();
        if let Some(run) = run {
            for node in run.nodes.values() {
                node.cancel.cancel();
            }
        }
        self.changed.send_modify(|g| *g += 1);
        self.record(AgentEvent::RunEnded);
    }

    /// Stop the whole run with this reason: a cap exceeded, a denial marked
    /// fatal. The run reports it instead of a plain cancellation.
    pub fn stop_run(&self, stop: RunStop) {
        let run = self.run.lock();
        if let Some(run) = run.as_ref() {
            if let Some(inbox) = run.nodes.get(MAIN).and_then(|n| n.inbox.clone()) {
                inbox.set_stop(stop);
            }
            run.main_cancel.cancel();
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
                parent.reserved = parent.reserved.saturating_add(a.budget.max_tokens);
                let cancel = parent.cancel.child_token();
                let status = match a.status.as_str() {
                    "stopped" => AgentStatus::Stopped {
                        reason: a.reason.clone().unwrap_or_else(|| "stopped".to_owned()),
                    },
                    "parked" => AgentStatus::Parked,
                    _ => AgentStatus::Idle,
                };
                let working = matches!(a.status.as_str(), "busy" | "waiting");
                if working || (!a.pending.is_empty() && !matches!(status, AgentStatus::Stopped { .. })) {
                    let mut text = String::new();
                    if working {
                        text.push_str(note);
                    }
                    for p in &a.pending {
                        if !text.is_empty() {
                            text.push_str("

");
                        }
                        text.push_str(p);
                    }
                    wake.push((a.id.clone(), text));
                }
                if let Some(n) = a
                    .id
                    .rsplit('-')
                    .next()
                    .and_then(|n| n.parse::<u32>().ok())
                {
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
                        reserved: 0,
                        status,
                        availability: a.availability,
                        inbox: None,
                        cancel,
                        children: Vec::new(),
                        result: None,
                        generation: 0,
                        model: a.model,
                        system_prompt: a.system_prompt,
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
        }
    }

    /// Spawn a child of `parent` in the same run, narrowed against it.
    ///
    /// # Errors
    ///
    /// [`SpawnError`] when a limit would be exceeded, the request would widen
    /// what the parent holds, or the store would not fork a branch.
    pub async fn spawn(self: &Arc<Self>, parent: &str, spec: SpawnSpec) -> Result<String, SpawnError> {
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
        // Everything checkable is checked before anything is created.
        let (id, parent_branch, scope, limits, budget, session) = {
            let mut run = self.run.lock();
            let run = run
                .as_mut()
                .ok_or_else(|| SpawnError::NoSuchAgent(parent.to_owned()))?;
            let total = run.nodes.len() as u64;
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
            if p.children.len() as u64 >= u64::from(p.limits.max_children) {
                return Err(SpawnError::LimitExceeded {
                    key: AgentLimits::CHILDREN_KEY.to_owned(),
                    asked: p.children.len() as u64 + 1,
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
                    if let Some(wider) = asked.iter().find(|t| !orrery_proto::covers(&p.scope.tools, t)) {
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
            let base = spec.name.clone().unwrap_or_else(|| "sub".to_owned());
            let id = format!("{base}-{}", run.next);
            run.next += 1;
            let scope = AgentScope {
                agent: id.clone(),
                branch: p.scope.branch,
                tools,
                grant,
            };
            (id, p.scope.branch, scope, limits, budget, run.session)
        };

        // The child's own branch: empty for a fresh start, else forked where
        // its parent is now — a parent with nothing said yet has nothing to
        // fork, and its child starts empty too.
        let from = self
            .store
            .turns(parent_branch)
            .await
            .map_err(|e| SpawnError::Store(e.to_string()))?
            .last()
            .map(|t| t.id);
        let branch = match from {
            Some(from) if !spec.fresh => self.store.branch(from, &id).await,
            _ => self.store.fresh_branch(session, &id).await,
        }
        .map_err(|e| SpawnError::Store(e.to_string()))?;

        let info = {
            let mut guard = self.run.lock();
            let run = guard
                .as_mut()
                .ok_or_else(|| SpawnError::NoSuchAgent(parent.to_owned()))?;
            let Some(p) = run.nodes.get_mut(parent) else {
                return Err(SpawnError::NoSuchAgent(parent.to_owned()));
            };
            p.children.push(id.clone());
            p.reserved = p.reserved.saturating_add(budget.max_tokens);
            let depth = p.depth + 1;
            let cancel = p.cancel.child_token();
            run.nodes.insert(
                id.clone(),
                Node {
                    parent: Some(parent.to_owned()),
                    depth,
                    scope: AgentScope {
                        branch,
                        ..scope.clone()
                    },
                    limits,
                    budget,
                    reserved: 0,
                    status: AgentStatus::Idle,
                    availability: Availability::Open,
                    inbox: None,
                    cancel,
                    children: Vec::new(),
                    result: None,
                    generation: 0,
                    model: spec.model.clone(),
                    system_prompt: spec.system_prompt.clone(),
                },
            );
            run.order.push(id.clone());
            if let Some(owner) = &owner {
                run.owners.insert(id.clone(), owner.clone());
            }
            if SPAWN_ATTACHED.try_with(|j| *j).unwrap_or(false) {
                run.attached.insert(id.clone());
            }
            info_of(run, &id).expect("just inserted")
        };
        self.record(AgentEvent::Spawned {
            info,
            task: spec.task.clone(),
            branch,
            tools: scope.tools.clone(),
            grant: scope.grant.clone(),
            budget,
            limits,
            owner,
            model: spec.model.clone(),
            system_prompt: spec.system_prompt.clone(),
        });
        self.start(&id, UserInput::text(spec.task));
        Ok(id)
    }

    /// Start a run for an agent that has none: its first task, or a message
    /// that wakes it from idle or parked.
    fn start(self: &Arc<Self>, id: &str, input: UserInput) {
        let prepared = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            let slots = Arc::clone(&run.slots);
            let session = run.session;
            let parent_inbox = run
                .nodes
                .get(id)
                .and_then(|n| n.parent.clone())
                .and_then(|p| run.nodes.get(&p))
                .and_then(|p| p.inbox.clone());
            let Some(node) = run.nodes.get_mut(id) else { return };
            let inbox = Arc::new(Inbox::new());
            inbox.observe(self.inbox_observer(id));
            node.inbox = Some(Arc::clone(&inbox));
            node.generation += 1;
            node.status = AgentStatus::Busy {
                task: first_line(&input.text),
            };
            // The parent's run stays open while this one works.
            let hold = parent_inbox.map(|i| i.hold(format!("{id} is working")));
            (
                slots,
                session,
                inbox,
                node.scope.clone(),
                node.cancel.clone(),
                node.budget,
                node.generation,
                hold,
                (node.model.clone(), node.system_prompt.clone()),
            )
        };
        let (slots, session, inbox, scope, cancel, budget, generation, hold, (model, system_prompt)) = prepared;
        self.bump(id);
        let me = Arc::clone(self);
        let id = id.to_owned();
        tokio::spawn(async move {
            me.run_agent(
                id, input, slots, session, inbox, scope, cancel, budget, generation, hold, model, system_prompt,
            )
            .await;
        });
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
        system_prompt: Option<String>,
    ) {
        // A slot, or the run's end: whichever first. Waiting costs nothing.
        let permit = tokio::select! {
            p = slots.acquire_owned() => p.ok(),
            () = cancel.cancelled() => None,
        };
        let stall = self.stall_watch(&id, generation);
        let stop = match permit {
            None => RunStop::Cancelled {
                reason: orrery_proto::CancelReason::Parent,
                usage: orrery_proto::Usage::default(),
            },
            Some(_permit) => {
                let branch = scope.branch;
                match self.store.lease(branch).await {
                    Ok(lease) => {
                        let first = TurnInput {
                            session,
                            input,
                            subject: Subject::SubAgent(id.clone()),
                            scope,
                        };
                        self.kernel
                            .run_as_agent(
                                lease,
                                first,
                                Arc::clone(&inbox),
                                cancel.clone(),
                                Some(budget),
                                model,
                                system_prompt,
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
        self.finished(&id, generation, &stop);
        drop(hold);
    }

    /// An agent's run ended: say so to its parent, release what it held, and
    /// start the clock that parks it.
    fn finished(self: &Arc<Self>, id: &str, generation: u64, stop: &RunStop) {
        let (report, parent_inbox, released) = {
            let mut guard = self.run.lock();
            let Some(run) = guard.as_mut() else { return };
            let Some(node) = run.nodes.get_mut(id) else { return };
            if node.generation != generation {
                return;
            }
            node.inbox = None;
            let result = node.result.take();
            node.status = match stop {
                RunStop::Completed { .. } => AgentStatus::Idle,
                other => AgentStatus::Stopped {
                    reason: other.kind().to_owned(),
                },
            };
            let summary = match (stop, result) {
                (_, Some(r)) => r,
                (RunStop::Completed { text, .. }, None) => text.clone(),
                (other, None) => describe(other),
            };
            let report = format!("[{id} finished · {}] {summary}", stop.kind());
            let parent_inbox = node
                .parent
                .clone()
                .and_then(|p| run.nodes.get(&p))
                .and_then(|p| p.inbox.clone());
            // Locks and claims die with the run that took them.
            let held: Vec<String> = run
                .locks
                .iter()
                .filter(|(_, l)| l.holder == id)
                .map(|(t, _)| t.clone())
                .collect();
            run.claims.retain(|_, holder| holder != id);
            // Someone joined it: the report is theirs, not the creator's.
            let parent_inbox = if run.attached.contains(id) {
                run.reports.insert(id.to_owned(), report.clone());
                None
            } else {
                parent_inbox
            };
            (report, parent_inbox, held)
        };
        for target in released {
            self.unlock(&target, id);
        }
        if let Some(inbox) = parent_inbox {
            inbox.send(
                UserInput::text(report),
                InputSource::Agent { id: id.to_owned() },
                SendTarget::Queue,
            );
        }
        self.bump(id);
        self.park_later(id, generation);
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
            let view = RunView { agents: self.list() };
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
                    self.record(AgentEvent::Message {
                        from: from.to_owned(),
                        to: target,
                        mode,
                        result: "rejected".to_owned(),
                        text: text.to_owned(),
                    });
                    return Err(MessageError::Rejected(reason));
                }
            }
        }
        let asked = mode;
        let (inbox, is_main) = {
            let guard = self.run.lock();
            let run = guard.as_ref().ok_or(MessageError::NoRun)?;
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
                    self.record(AgentEvent::Message {
                        from: from.to_owned(),
                        to: target.clone(),
                        mode,
                        result: "rejected".to_owned(),
                        text: text.to_owned(),
                    });
                    return Err(MessageError::Rejected(format!(
                        "`{target}` is closed: only its parent or the person reach it"
                    )));
                }
                Availability::Focused if mode == MessageMode::Steer && !privileged => {
                    mode = MessageMode::Queue;
                }
                _ => {}
            }
            (node.inbox.clone(), target == MAIN)
        };
        let body = if from == "person" {
            text.to_owned()
        } else {
            format!("[message from {from} · {}] {text}", mode.as_str())
        };
        let source = source_of(from);
        let delivered = inbox
            .as_ref()
            .is_some_and(|i| i.send(UserInput::text(body.clone()), source.clone(), mode.target()));
        if !delivered {
            if is_main {
                return Err(MessageError::NoRun);
            }
            // Idle or parked: the message wakes it, as its next task.
            self.start(&target, UserInput::text(body));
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
        })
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

    /// Wait, suspended, until `targets` are idle (all of them, or any one).
    ///
    /// # Errors
    ///
    /// [`WaitError`] on a deadlock, a timeout, a missing agent or the run's
    /// end.
    pub async fn wait_for(
        self: &Arc<Self>,
        waiter: &str,
        targets: &[String],
        all: bool,
        timeout: Option<Duration>,
    ) -> Result<(), WaitError> {
        let timeout = timeout.unwrap_or(self.timing.wait);
        for t in targets {
            if self.get(t).is_none() {
                return Err(WaitError::NoSuchAgent(t.clone()));
            }
        }
        let _waiting = self.begin_wait(waiter, targets, "wait")?;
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
            let idle = |t: &String| {
                run.nodes.get(t).is_none_or(|n| {
                    matches!(
                        n.status,
                        AgentStatus::Idle | AgentStatus::Parked | AgentStatus::Stopped { .. }
                    )
                })
            };
            Ok(if all {
                targets.iter().all(idle)
            } else {
                targets.iter().any(idle)
            })
        };
        let waited = tokio::time::timeout(timeout, async {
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
        waited.unwrap_or(Err(WaitError::TimedOut(timeout)))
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
                    run.as_mut().and_then(|r| r.locks.get_mut(target)).is_some_and(|l| {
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
            let Some(lock) = run.locks.get_mut(target) else { return };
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

    /// Cancel an agent and its whole subtree.
    pub fn cancel(&self, id: &str) -> bool {
        let token = self
            .run
            .lock()
            .as_ref()
            .and_then(|r| r.nodes.get(id))
            .map(|n| n.cancel.clone());
        token.is_some_and(|t| {
            t.cancel();
            true
        })
    }

    /// Put `waiter` on the graph, waiting on `targets`, and mark it waiting.
    fn begin_wait(&self, waiter: &str, targets: &[String], why: &str) -> Result<Waiting<'_>, WaitError> {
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
        self.log.lock().push(event.clone());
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

/// A child's budget: asked for, taken out of its parent's remaining share.
fn child_budget(parent: &Node, asked: Option<Budget>) -> Result<Budget, SpawnError> {
    let p = parent.budget;
    let remaining = if p.max_tokens == 0 {
        0
    } else {
        p.max_tokens.saturating_sub(parent.reserved)
    };
    let mut b = asked.unwrap_or(p);
    // Each ceiling narrows: a limited parent cannot have an unlimited child.
    let narrow = |mine: u64, theirs: u64| -> u64 {
        match (mine, theirs) {
            (0, t) => t,
            (m, 0) => m,
            (m, t) => m.min(t),
        }
    };
    b.max_turns = u32::try_from(narrow(u64::from(b.max_turns), u64::from(p.max_turns)))
        .unwrap_or(u32::MAX);
    b.wall_clock_ms = narrow(b.wall_clock_ms, p.wall_clock_ms);
    if p.max_tokens > 0 {
        if remaining == 0 {
            return Err(SpawnError::LimitExceeded {
                key: "budget.maxTokens".to_owned(),
                asked: b.max_tokens.max(1),
                limit: 0,
            });
        }
        let want = if b.max_tokens == 0 { remaining } else { b.max_tokens };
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

fn source_of(from: &str) -> InputSource {
    if from == "person" {
        InputSource::Person
    } else if let Some(ext) = from.strip_prefix("ext:") {
        InputSource::Extension { id: ext.to_owned() }
    } else {
        InputSource::Agent { id: from.to_owned() }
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

fn describe(stop: &RunStop) -> String {
    match stop {
        RunStop::Cancelled { reason, .. } => format!("cancelled ({reason:?})"),
        RunStop::BudgetExhausted { budget, .. } => format!("out of budget ({budget:?})"),
        RunStop::LimitExceeded { key, asked, limit, .. } => {
            format!("asked for {asked}, the limit is {limit} ({key})")
        }
        RunStop::Denied { reason, .. } => format!("denied: {reason}"),
        RunStop::Failed { message, .. } => message.clone(),
        RunStop::NeedsLogin { reason } => reason.clone(),
        other => other.kind().to_owned(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_sees_only_what_its_parent_covers() {
        let parent = vec!["builtin.*".to_owned(), "git.status".to_owned()];
        assert!(orrery_proto::covers(&parent, "builtin.read"));
        assert!(orrery_proto::covers(&parent, "git.status"));
        assert!(!orrery_proto::covers(&parent, "git.push"));
        assert!(!orrery_proto::covers(&parent, "*"), "a pattern wider than the parent's");
        assert!(orrery_proto::covers(&["*".to_owned()], "anything.at_all"));
    }

    #[test]
    fn a_child_budget_comes_out_of_the_parents_share() {
        let node = |max_tokens, reserved| Node {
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
            reserved,
            status: AgentStatus::Idle,
            availability: Availability::Open,
            inbox: None,
            cancel: CancellationToken::new(),
            children: vec![],
            result: None,
            generation: 0,
            model: None,
            system_prompt: None,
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
            child_budget(&node(1000, 800), Some(asked(0))).unwrap().max_tokens,
            200,
            "an unlimited ask under a limited parent gets what is left"
        );
    }
}
