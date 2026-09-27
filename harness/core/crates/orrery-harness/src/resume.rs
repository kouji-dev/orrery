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
}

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
            // Newest first, from the store.
            match existing(store.list_sessions().await?).into_iter().next() {
                Some(s) => Ok((s.session, true)),
                None => Ok((store.create(workspace, profile).await?, false)),
            }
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

/// Writes entries to the session log, in order, from anywhere.
#[derive(Clone)]
pub struct Recorder {
    tx: mpsc::UnboundedSender<(SessionId, EntryKind)>,
    session: Arc<parking_lot::RwLock<SessionId>>,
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
        let (tx, mut rx) = mpsc::unbounded_channel::<(SessionId, EntryKind)>();
        handle.spawn(async move {
            let mut warned = false;
            while let Some((session, kind)) = rx.recv().await {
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
        }
    }

    /// Write one entry to the current session.
    pub fn record(&self, kind: EntryKind) {
        let session = *self.session.read();
        let _ = self.tx.send((session, kind));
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

    /// One inbox's events, as entries.
    #[must_use]
    pub fn inbox_observer(&self, agent: &str) -> orrery_kernel::InboxObserver {
        let me = self.clone();
        let agent = agent.to_owned();
        Arc::new(move |event| me.record(entry_of_inbox(&agent, event)))
    }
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

    // The last run: cut off when it never recorded a stop.
    let last_start = entries
        .iter()
        .rposition(|e| matches!(e.kind, EntryKind::RunStart { .. }));
    let cut = last_start.filter(|&i| {
        !entries[i..]
            .iter()
            .any(|e| matches!(e.kind, EntryKind::RunStop { .. }))
    });

    // Extension state: the last write of every key, whole session.
    let mut state: BTreeMap<(String, String), serde_json::Value> = BTreeMap::new();
    for e in &entries {
        if let EntryKind::ExtState { ext, key, value } = &e.kind {
            state.insert((ext.clone(), key.clone()), value.clone());
        }
    }
    out.ext_state = state.into_iter().map(|((e, k), v)| (e, k, v)).collect();

    let mut branches = vec![main_branch];
    if let Some(start) = cut {
        if let EntryKind::RunStart { input, .. } = &entries[start].kind {
            out.interrupted = Some(input.clone());
        }
        let run = &entries[start..];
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
        for e in run {
            if let EntryKind::AgentSpawned {
                id,
                parent,
                branch,
                tools,
                depth,
                grant,
                budget,
                limits,
                owner,
                model,
                system_prompt,
                ..
            } = &e.kind
            {
                let (s, availability, reason) = status
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| ("busy".to_owned(), "open".to_owned(), None));
                branches.push(*branch);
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
                    pending: pending(id),
                    owner: owner.clone(),
                    model: model.clone(),
                    system_prompt: system_prompt.clone(),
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
