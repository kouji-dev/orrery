//! Continuing a session (decision 0011 §3–4; plan 25 steps 5 and 8, as plan
//! 27 needs them).
//!
//! Three pieces:
//!
//! - **Which session.** [`SessionChoice`]: a new one, the workspace's latest
//!   (`--continue`), or one named by id or prefix (`--resume`).
//! - **The record.** A [`Recorder`] writes what the turn tree does not hold —
//!   runs, the agent tree, inboxes, claims, extension state — to the session's
//!   entry log, in order, from synchronous callbacks.
//! - **The plan.** [`plan`] reads the log and the branches back: which run was
//!   cut off, which agents were working, what was still waiting in each inbox,
//!   what each extension's state was. A tool call cut off mid-flight is closed
//!   with a result that says so — **never re-run**, because it may already
//!   have had its effect.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use orrery_proto::{Availability, BranchId, ContentBlock, ExtId, Outcome, SessionId, ToolRef};
use orrery_session::{EntryKind, NewTurn, SessionError, SessionStore, TurnKind};
use tokio::sync::mpsc;

/// Which session a harness opens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SessionChoice {
    /// A new one.
    #[default]
    New,
    /// The latest one for this workspace, or a new one if there is none.
    Continue,
    /// One named by its id, or an unambiguous prefix of it.
    Resume(String),
}

/// What an interrupted session needs to carry on.
#[derive(Clone, Debug, Default)]
pub struct ResumePlan {
    /// The session was opened to continue, not created.
    pub resumed: bool,
    /// The first input of a run that never recorded its end: it was cut off.
    pub interrupted: Option<String>,
    /// The agents of that run, parents first.
    pub agents: Vec<orrery_agents::RestoredAgent>,
    /// What was still waiting in the main agent's inbox.
    pub main_pending: Vec<String>,
    /// Each extension's last state: `(ext, key, value)`.
    pub ext_state: Vec<(String, String, serde_json::Value)>,
    /// Tool calls closed as interrupted, by branch.
    pub repaired: usize,
    /// The session's tasks as last recorded (decision 0027), oldest first.
    pub tasks: Vec<orrery_proto::TaskInfo>,
}

/// The `run.stop` word a quit writes (decision 0028): cut off, not stopped.
pub const CLOSED: &str = "closed";

/// How the id of a run an attached task opened starts (decision 0028 §2).
pub const ATTACHED_RUN: &str = "attached-";

/// The line an interrupted agent continues with.
pub const CONTINUE_NOTE: &str = "[resumed] The session closed while you were working. Continue where you left off; a tool call that was cut off was not re-run, and its result is unknown.";

/// Pick the session, opening an existing one or creating a new one.
///
/// # Errors
///
/// [`SessionError`] when the store fails, or `Resume` names nothing — or more
/// than one session — in this workspace.
pub async fn choose(
    store: &Arc<dyn SessionStore>,
    choice: &SessionChoice,
    workspace: &str,
    profile: &str,
) -> Result<(SessionId, bool), SessionError> {
    let existing = |all: Vec<orrery_session::SessionSummary>| -> Vec<orrery_session::SessionSummary> {
        all.into_iter().filter(|s| s.workspace == workspace).collect()
    };
    match choice {
        SessionChoice::New => Ok((store.create(workspace, profile).await?, false)),
        SessionChoice::Continue => {
            // Newest first, from the store. A session where nothing ran is
            // not one to continue (decision 0028 §3): a bare `orrery` makes
            // one at once, and `--continue` after it would land on nothing.
            // A run counts even before its first turn is written — quitting
            // right after `/code-reviewer …` leaves only `run.start`.
            // `--resume <id>` still opens any session by name.
            for s in existing(store.list_sessions().await?) {
                if s.turns > 0 || ran_in(store, s.session).await? {
                    return Ok((s.session, true));
                }
            }
            Ok((store.create(workspace, profile).await?, false))
        }
        SessionChoice::Resume(prefix) => {
            let all = store.list_sessions().await?;
            let matching: Vec<_> = all
                .into_iter()
                .filter(|s| s.session.to_string().starts_with(prefix.as_str()))
                .collect();
            match matching.as_slice() {
                [one] => Ok((one.session, true)),
                [] => Err(SessionError::NoMatch {
                    detail: format!(
                        "no session starts with `{prefix}`: `orrery session list` shows them"
                    ),
                }),
                many => Err(SessionError::NoMatch {
                    detail: format!(
                        "`{prefix}` matches {} sessions: give more of the id",
                        many.len()
                    ),
                }),
            }
        }
    }
}

/// What goes down the recorder's channel. Nearly every message is an entry,
/// so the flush's smaller size is not worth a box per entry.
#[allow(clippy::large_enum_variant)]
enum Write {
    Entry(SessionId, EntryKind),
    /// Answered once everything sent before it is written.
    Flush(tokio::sync::oneshot::Sender<()>),
}

/// Whether a run ever started in `session`, from its entry log. A store
/// without the log has only turns to go by.
async fn ran_in(store: &Arc<dyn SessionStore>, session: SessionId) -> Result<bool, SessionError> {
    match store.entries(session, None).await {
        Ok(entries) => Ok(entries.iter().any(|e| matches!(e.kind, EntryKind::RunStart { .. }))),
        Err(SessionError::Unsupported { .. }) => Ok(false),
        Err(e) => Err(e),
    }
}

/// Writes entries to the session log, in order, from anywhere.
#[derive(Clone)]
pub struct Recorder {
    tx: mpsc::UnboundedSender<Write>,
    session: Arc<parking_lot::RwLock<SessionId>>,
    /// The run in flight, whose `run.stop` is not written yet: a person's
    /// run and an attached task's alike (decision 0028 §2).
    run: Arc<parking_lot::Mutex<Option<String>>>,
}

impl std::fmt::Debug for Recorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recorder").finish_non_exhaustive()
    }
}

impl Recorder {
    /// A recorder writing to `store` on `handle`, for `session`.
    #[must_use]
    pub fn spawn(store: Arc<dyn SessionStore>, session: SessionId, handle: &tokio::runtime::Handle) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<Write>();
        handle.spawn(async move {
            let mut warned = false;
            while let Some(write) = rx.recv().await {
                let (session, kind) = match write {
                    Write::Entry(session, kind) => (session, kind),
                    Write::Flush(done) => {
                        let _ = done.send(());
                        continue;
                    }
                };
                if let Err(e) = store.record(session, kind).await
                    && !warned
                {
                    // Once: a store without the log keeps running, and resume
                    // says what it could not rebuild.
                    tracing::warn!(target: "orrery.harness.resume", error = %e, "the session log is not being written");
                    warned = true;
                }
            }
        });
        Self {
            tx,
            session: Arc::new(parking_lot::RwLock::new(session)),
            run: Arc::new(parking_lot::Mutex::new(None)),
        }
    }

    /// Write one entry to the current session.
    pub fn record(&self, kind: EntryKind) {
        let session = *self.session.read();
        let _ = self.tx.send(Write::Entry(session, kind));
    }

    /// A run began: `run.start`, and it is the run in flight.
    pub fn run_start(&self, run: &str, input: &str) {
        *self.run.lock() = Some(run.to_owned());
        self.record(EntryKind::RunStart {
            run: run.to_owned(),
            input: input.to_owned(),
        });
    }

    /// A run ended `stop`: its `run.stop` — unless one is written already,
    /// which is how a run closed by a quit keeps `closed` as its end.
    pub fn run_stop(&self, run: &str, stop: &str) {
        {
            let mut current = self.run.lock();
            if current.as_deref() != Some(run) {
                return;
            }
            *current = None;
        }
        self.record(EntryKind::RunStop {
            run: run.to_owned(),
            stop: stop.to_owned(),
            detail: None,
        });
    }

    /// The run in flight, if any.
    #[must_use]
    pub fn current_run(&self) -> Option<String> {
        self.run.lock().clone()
    }

    /// The process is being left (decision 0028): the run in flight ends
    /// `closed`, written **now**, before anything is stopped — so what the
    /// stopping itself records (agents stopped, their reports) comes after
    /// it, and [`plan`] reads the run as it was when the person left.
    /// Returns the run, or `None` when nothing was running.
    pub fn close_run(&self) -> Option<String> {
        let run = self.run.lock().take()?;
        self.record(EntryKind::RunStop {
            run: run.clone(),
            stop: CLOSED.to_owned(),
            detail: None,
        });
        Some(run)
    }

    /// Wait until everything recorded so far is written: the process is
    /// about to exit, and an entry still in the channel would be lost.
    pub async fn flush(&self) {
        let (done, written) = tokio::sync::oneshot::channel();
        if self.tx.send(Write::Flush(done)).is_ok() {
            let _ = written.await;
        }
    }

    /// Entries go to this session from now on (`/new`).
    pub fn switch(&self, session: SessionId) {
        *self.session.write() = session;
    }

    /// The agent tree's events, as entries.
    #[must_use]
    pub fn agent_sink(&self) -> Arc<dyn Fn(&orrery_agents::AgentEvent) + Send + Sync> {
        let me = self.clone();
        Arc::new(move |event| {
            if let Some(kind) = entry_of_agent_event(event) {
                me.record(kind);
            }
        })
    }

    /// The task registry's events, as entries (decision 0027).
    #[must_use]
    pub fn task_sink(&self) -> orrery_agents::TaskSink {
        let me = self.clone();
        Arc::new(move |event| me.record(entry_of_task(event)))
    }

    /// One inbox's events, as entries.
    #[must_use]
    pub fn inbox_observer(&self, agent: &str) -> orrery_kernel::InboxObserver {
        let me = self.clone();
        let agent = agent.to_owned();
        Arc::new(move |event| me.record(entry_of_inbox(&agent, event)))
    }
}

fn entry_of_task(event: &orrery_agents::TaskEvent) -> EntryKind {
    match event {
        orrery_agents::TaskEvent::Started(t) => EntryKind::TaskStarted {
            id: t.id.clone(),
            kind: t.kind.word().to_owned(),
            label: t.label.clone(),
            attached: t.attached,
            agent: t.agent.clone(),
            port: t.port,
            log: t.log.clone(),
            pid: t.pid,
            started_ms: t.started_ms,
        },
        other => {
            let t = other.task();
            EntryKind::TaskStatus {
                id: t.id.clone(),
                state: t.state.word().to_owned(),
                exit: t.exit,
            }
        }
    }
}

/// The session's tasks as the log last left them (decision 0027): every
/// `task.started`, with its latest `task.status`.
fn tasks_of(entries: &[orrery_session::Entry]) -> Vec<orrery_proto::TaskInfo> {
    let mut tasks: Vec<orrery_proto::TaskInfo> = Vec::new();
    for e in entries {
        match &e.kind {
            EntryKind::TaskStarted {
                id,
                kind,
                label,
                attached,
                agent,
                port,
                log,
                pid,
                started_ms,
            } => tasks.push(orrery_proto::TaskInfo {
                id: id.clone(),
                kind: if kind == "agent" {
                    orrery_proto::TaskKind::Agent
                } else {
                    orrery_proto::TaskKind::Process
                },
                label: label.clone(),
                state: orrery_proto::TaskState::Running,
                started_ms: *started_ms,
                attached: *attached,
                agent: agent.clone(),
                port: *port,
                log: log.clone(),
                pid: *pid,
                exit: None,
            }),
            EntryKind::TaskStatus { id, state, exit } => {
                if let Some(t) = tasks.iter_mut().rev().find(|t| &t.id == id)
                    && let Some(state) = orrery_proto::TaskState::from_word(state)
                {
                    t.state = state;
                    if exit.is_some() {
                        t.exit = *exit;
                    }
                }
            }
            _ => {}
        }
    }
    tasks
}

fn entry_of_inbox(agent: &str, event: &orrery_kernel::InboxEvent) -> EntryKind {
    match event {
        orrery_kernel::InboxEvent::Sent(p) => EntryKind::InboxSent {
            agent: agent.to_owned(),
            id: p.id,
            target: p.target.as_str().to_owned(),
            text: p.input.text.clone(),
            source: match &p.source {
                orrery_proto::InputSource::Agent { id } => format!("agent:{id}"),
                orrery_proto::InputSource::Extension { id } => format!("ext:{id}"),
                _ => "person".to_owned(),
            },
        },
        orrery_kernel::InboxEvent::Claimed(ids) => EntryKind::InboxClaimed {
            agent: agent.to_owned(),
            ids: ids.clone(),
        },
    }
}

fn availability_word(a: Availability) -> &'static str {
    match a {
        Availability::Focused => "focused",
        Availability::Closed => "closed",
        _ => "open",
    }
}

fn entry_of_agent_event(event: &orrery_agents::AgentEvent) -> Option<EntryKind> {
    use orrery_agents::AgentEvent;
    Some(match event {
        AgentEvent::Spawned {
            info,
            task,
            branch,
            tools,
            grant,
            budget,
            limits,
            owner,
            model,
            system_prompt,
            brief,
        } => EntryKind::AgentSpawned {
            id: info.id.clone(),
            parent: info.parent.clone().unwrap_or_default(),
            branch: *branch,
            task: task.clone(),
            tools: tools.clone(),
            depth: info.depth,
            grant: grant.clone(),
            budget: Some(*budget),
            limits: [
                limits.max_depth,
                limits.max_children,
                limits.max_concurrent,
                limits.max_agents,
            ],
            owner: owner.clone(),
            model: model.clone(),
            system_prompt: system_prompt.clone(),
            brief: brief.clone(),
        },
        AgentEvent::Briefed { id, brief, budget, note, .. } => EntryKind::AgentBriefed {
            id: id.clone(),
            brief: brief.clone(),
            budget: Some(*budget),
            note: note.clone(),
        },
        AgentEvent::Changed { info } => EntryKind::AgentStatus {
            id: info.id.clone(),
            status: info.status.word().to_owned(),
            availability: availability_word(info.availability).to_owned(),
            reason: match &info.status {
                orrery_proto::AgentStatus::Stopped { reason } => Some(reason.clone()),
                _ => None,
            },
        },
        AgentEvent::Message {
            from,
            to,
            mode,
            result,
            text,
        } => EntryKind::AgentMessage {
            from: from.clone(),
            to: to.clone(),
            mode: mode.as_str().to_owned(),
            result: result.clone(),
            text: text.clone(),
        },
        AgentEvent::Claim { resource, by } => EntryKind::Claim {
            resource: resource.clone(),
            by: by.clone(),
        },
        AgentEvent::Inbox { agent, event } => {
            // The main agent's inbox is recorded by the harness directly.
            if agent == orrery_agents::MAIN {
                return None;
            }
            entry_of_inbox(agent, event)
        }
        _ => return None,
    })
}

/// Read what the log and the branches say, and close cut-off tool calls.
///
/// # Errors
///
/// [`SessionError`] when the store fails. A store without the entry log is
/// not an error: the plan then only repairs the main branch.
pub async fn plan(
    store: &Arc<dyn SessionStore>,
    session: SessionId,
    main_branch: BranchId,
) -> Result<ResumePlan, SessionError> {
    let mut out = ResumePlan {
        resumed: true,
        ..ResumePlan::default()
    };
    let entries = match store.entries(session, None).await {
        Ok(e) => e,
        Err(SessionError::Unsupported { .. }) => Vec::new(),
        Err(e) => return Err(e),
    };

    // The last run: cut off when it never recorded a stop, or when its stop
    // is `closed` — the process was left while it worked (decision 0028).
    // A closed run is read up to its stop: what the close itself recorded
    // after it (agents stopped, their reports) is not the run as it was.
    let last_start = entries
        .iter()
        .rposition(|e| matches!(e.kind, EntryKind::RunStart { .. }));
    let cut = last_start.and_then(|i| {
        let stop = entries[i..]
            .iter()
            .position(|e| matches!(e.kind, EntryKind::RunStop { .. }))
            .map(|n| i + n);
        match stop {
            None => Some((i, entries.len())),
            Some(end) => match &entries[end].kind {
                EntryKind::RunStop { stop, .. } if stop == CLOSED => Some((i, end)),
                _ => None,
            },
        }
    });

    // Extension state: the last write of every key, whole session.
    let mut state: BTreeMap<(String, String), serde_json::Value> = BTreeMap::new();
    for e in &entries {
        if let EntryKind::ExtState { ext, key, value } = &e.kind {
            state.insert((ext.clone(), key.clone()), value.clone());
        }
    }
    out.ext_state = state.into_iter().map(|((e, k), v)| (e, k, v)).collect();
    out.tasks = tasks_of(&entries);

    let mut branches = vec![main_branch];
    if let Some((start, end)) = cut {
        if let EntryKind::RunStart { input, .. } = &entries[start].kind {
            out.interrupted = Some(input.clone());
        }
        let run = &entries[start..end];
        // What each inbox held and let go of.
        let mut sent: HashMap<String, Vec<(u64, String)>> = HashMap::new();
        let mut claimed: HashMap<String, Vec<u64>> = HashMap::new();
        let mut status: HashMap<String, (String, String, Option<String>)> = HashMap::new();
        for e in run {
            match &e.kind {
                EntryKind::InboxSent { agent, id, text, .. } => {
                    sent.entry(agent.clone()).or_default().push((*id, text.clone()));
                }
                EntryKind::InboxClaimed { agent, ids } => {
                    claimed.entry(agent.clone()).or_default().extend(ids);
                }
                EntryKind::AgentStatus {
                    id,
                    status: s,
                    availability,
                    reason,
                } => {
                    status.insert(id.clone(), (s.clone(), availability.clone(), reason.clone()));
                }
                _ => {}
            }
        }
        let pending = |agent: &str| -> Vec<String> {
            let gone = claimed.get(agent).cloned().unwrap_or_default();
            sent.get(agent)
                .map(|items| {
                    items
                        .iter()
                        .filter(|(id, _)| !gone.contains(id))
                        .map(|(_, t)| t.clone())
                        .collect()
                })
                .unwrap_or_default()
        };
        out.main_pending = pending(orrery_agents::MAIN);
        // Briefs written after their agent was recorded (decision 0034 §1).
        let mut briefed: HashMap<String, (Option<String>, Option<orrery_proto::Budget>)> = HashMap::new();
        for e in run {
            if let EntryKind::AgentBriefed { id, brief, budget, .. } = &e.kind {
                briefed.insert(id.clone(), (brief.clone(), *budget));
            }
        }
        for e in run {
            if let EntryKind::AgentSpawned {
                id,
                parent,
                branch,
                task,
                tools,
                depth,
                grant,
                budget,
                limits,
                owner,
                model,
                system_prompt,
                brief,
                ..
            } = &e.kind
            {
                let (s, availability, reason) = status
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| ("busy".to_owned(), "open".to_owned(), None));
                branches.push(*branch);
                let (brief, budget) = match briefed.get(id) {
                    Some((b, budget)) => (b.clone(), budget.or(*budget)),
                    None => (brief.clone(), *budget),
                };
                // Left before its first run began — while its brief was
                // written: nothing on its branch says what to do, so its
                // task goes first.
                let mut pending = pending(id);
                if store.turns(*branch).await?.is_empty() {
                    pending.insert(0, task.clone());
                }
                out.agents.push(orrery_agents::RestoredAgent {
                    id: id.clone(),
                    parent: parent.clone(),
                    depth: *depth,
                    branch: *branch,
                    tools: tools.clone(),
                    grant: grant.clone(),
                    budget: budget.unwrap_or_default(),
                    limits: orrery_agents::AgentLimits {
                        max_depth: limits[0],
                        max_children: limits[1],
                        max_concurrent: limits[2],
                        max_agents: limits[3],
                    },
                    status: s,
                    reason,
                    availability: match availability.as_str() {
                        "focused" => Availability::Focused,
                        "closed" => Availability::Closed,
                        _ => Availability::Open,
                    },
                    pending,
                    owner: owner.clone(),
                    model: model.clone(),
                    system_prompt: system_prompt.clone(),
                    brief,
                });
            }
        }
    }
    for branch in branches {
        out.repaired += repair(store, branch).await?;
    }
    Ok(out)
}

/// Close every tool call on `branch` that has no result: the session ended
/// while it ran. Returns how many.
///
/// # Errors
///
/// [`SessionError`] when the store fails.
pub async fn repair(store: &Arc<dyn SessionStore>, branch: BranchId) -> Result<usize, SessionError> {
    let rows = store.turns(branch).await?;
    let mut open: Vec<(orrery_proto::CallId, String)> = Vec::new();
    for row in &rows {
        match &row.kind {
            TurnKind::Assistant { content, .. } => {
                for block in content {
                    if let ContentBlock::ToolUse { call, name, .. } = block {
                        open.push((*call, name.clone()));
                    }
                }
            }
            TurnKind::ToolResult { call, .. } => open.retain(|(c, _)| c != call),
            _ => {}
        }
    }
    if open.is_empty() {
        return Ok(0);
    }
    let lease = store.lease(branch).await?;
    for (call, name) in &open {
        let r#ref = name
            .parse::<ToolRef>()
            .unwrap_or_else(|_| ToolRef {
                ext: ExtId::new("unknown").expect("a literal ext id"),
                name: name.clone(),
            });
        store
            .append(
                &lease,
                NewTurn::new(TurnKind::ToolResult {
                    call: *call,
                    r#ref,
                    outcome: Outcome::Failed {
                        code: "interrupted".to_owned(),
                        message: "the session closed while this call ran: its result is unknown, and it was not re-run".to_owned(),
                    },
                }),
            )
            .await?;
    }
    Ok(open.len())
}
