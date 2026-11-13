//! The session's append-only entry log (decision 0006; decision 0011 §3).
//!
//! The turn tree holds what the model saw — prompts, answers, tool results,
//! per branch. The entry log holds **everything else that happened**, in one
//! session-wide order: runs starting and stopping, the agent tree (spawns,
//! status, messages, what each inbox held and when it was claimed), locks and
//! claims, extension state, commands. Together they are enough to rebuild a
//! run after a close or a crash and continue it (`orrery --continue`).
//!
//! Entries are never rewritten. `seq` is session-wide, one-based and
//! contiguous: the cursor a reader resumes from.

use orrery_proto::{BranchId, CallId, SessionId, TurnId, Usage, Via};
use serde::{Deserialize, Serialize};

/// One entry, as stored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Which session.
    pub session: SessionId,
    /// Where it sits: session-wide, one-based, contiguous.
    pub seq: u64,
    /// When, in unix milliseconds.
    pub at: i64,
    /// What happened.
    pub kind: EntryKind,
}

/// What happened. Wire names are dotted, one by one.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum EntryKind {
    /// The session was created or resumed by a process.
    #[serde(rename = "session.start")]
    SessionStart {
        /// The workspace root.
        workspace: String,
        /// The profile.
        profile: String,
        /// Whether it was opened to continue rather than created.
        #[serde(default)]
        resumed: bool,
    },
    /// A run began (decision 0008).
    #[serde(rename = "run.start")]
    RunStart {
        /// The run's id, as clients know it.
        run: String,
        /// The first input.
        input: String,
    },
    /// A run ended.
    #[serde(rename = "run.stop")]
    RunStop {
        /// Which run.
        run: String,
        /// `completed`, `cancelled`, `limit-exceeded`, …
        stop: String,
        /// What to tell a person, if anything.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// An agent joined the tree.
    #[serde(rename = "agent.spawned")]
    AgentSpawned {
        /// Its id.
        id: String,
        /// Its parent.
        parent: String,
        /// The branch its conversation lives on.
        branch: BranchId,
        /// Its task.
        task: String,
        /// The tools it may see.
        tools: Vec<String>,
        /// Its depth.
        depth: u32,
        /// What it may do: already narrowed against its parent.
        #[serde(default)]
        grant: orrery_proto::Grant,
        /// Its budget share.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        budget: Option<orrery_proto::Budget>,
        /// Its limits: depth left, children, concurrent, agents.
        #[serde(default)]
        limits: [u32; 4],
        /// The extension that spawned it, when one did (decision 0014 §6).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
        /// The model it asked, when not the session's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        /// Its own system prompt (decision 0021), so a restore gets it back.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        system_prompt: Option<String>,
        /// The brief it started from (decision 0026), so a restore gets it
        /// back. Since decision 0034 an agent is recorded before its brief is
        /// written: the brief is then in its `agent.briefed`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        brief: Option<String>,
    },
    /// A spawned agent's brief was written, or was not and it starts from
    /// its task (decision 0034 §2): what a restore gives it back.
    #[serde(rename = "agent.briefed")]
    AgentBriefed {
        /// Which agent.
        id: String,
        /// The brief it starts from; absent when it starts from its task.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        brief: Option<String>,
        /// Its budget share, the brief's cap and cost in it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        budget: Option<orrery_proto::Budget>,
        /// `no brief: <why>`, when it has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// An agent's status or availability changed.
    #[serde(rename = "agent.status")]
    AgentStatus {
        /// Which agent.
        id: String,
        /// `idle`, `busy`, `waiting`, `parked`, `stopped`.
        status: String,
        /// `open`, `focused`, `closed`.
        availability: String,
        /// The run stop's kind, when it stopped.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// A message went through core.
    #[serde(rename = "agent.message")]
    AgentMessage {
        /// From whom.
        from: String,
        /// To whom, after routing.
        to: String,
        /// `steer`, `queue`, `inject`.
        mode: String,
        /// `delivered`, `queued`, `redirected`, `rejected`.
        result: String,
        /// What it said.
        text: String,
    },
    /// Input entered an agent's inbox.
    #[serde(rename = "inbox.sent")]
    InboxSent {
        /// Whose inbox.
        agent: String,
        /// Its id within the session.
        id: u64,
        /// `steer`, `queue`, `inject`.
        target: String,
        /// What it says.
        text: String,
        /// Who sent it: `person`, `agent:<id>`, `ext:<id>`.
        source: String,
    },
    /// Input left an agent's inbox: into a step (claimed), or dropped when the
    /// run stopped.
    #[serde(rename = "inbox.claimed")]
    InboxClaimed {
        /// Whose inbox.
        agent: String,
        /// Which items.
        ids: Vec<u64>,
    },
    /// A lock was taken or released.
    #[serde(rename = "lock")]
    Lock {
        /// Whose lock.
        target: String,
        /// Who holds it now, `None` when free.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        holder: Option<String>,
    },
    /// A resource was claimed or released.
    #[serde(rename = "claim")]
    Claim {
        /// Which resource.
        resource: String,
        /// By whom, `None` when released.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// An extension wrote a state key. Never shown to the model.
    #[serde(rename = "ext.state")]
    ExtState {
        /// The extension.
        ext: String,
        /// The key.
        key: String,
        /// The value.
        value: serde_json::Value,
    },
    /// An extension added text for the model (decision 0079), written by the
    /// kernel under `session.write`. The model reads it from the turn tree's
    /// [`TurnKind::ExtMessage`](crate::turn::TurnKind::ExtMessage), written
    /// with it; this entry is the record, with how a client shows it.
    #[serde(rename = "ext.message")]
    ExtMessage {
        /// The extension.
        ext: String,
        /// What the model sees.
        text: String,
        /// How a client draws it (decision 0078's `shown`).
        #[serde(default)]
        shown: serde_json::Value,
    },
    /// An extension sent input to the run (decision 0078's `run.send`): the
    /// record of how a client shows it, never as the person's. The input
    /// itself is the run's, in the turn tree.
    #[serde(rename = "ext.send")]
    ExtSend {
        /// The extension.
        ext: String,
        /// The input's text.
        text: String,
        /// How a client draws it.
        #[serde(default)]
        shown: serde_json::Value,
    },
    /// An extension called a model or ran an agent (decisions 0075, 0076):
    /// its own segment, parented to what caused it. Never shown to the model.
    #[serde(rename = "ext.call")]
    ExtCall {
        /// The extension.
        ext: String,
        /// `model` or `agent`.
        via: Via,
        /// What it sent.
        prompt: serde_json::Value,
        /// What came back.
        answer: serde_json::Value,
        /// What it cost.
        #[serde(default)]
        usage: Usage,
        /// The tool call that caused it, when one did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<CallId>,
        /// The turn that caused it, when no tool call did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn: Option<TurnId>,
    },
    /// A context builder's edits to one pass (decision 0080), applied after
    /// the cache breakpoint: what the model was sent, for replay. Never shown
    /// to the model itself.
    #[serde(rename = "context.edit")]
    ContextEdit {
        /// The turn the pass belongs to.
        turn: TurnId,
        /// Which pass of that turn, one-based.
        pass: u32,
        /// The edits, by entry id.
        edits: serde_json::Value,
    },
    /// The top of the prompt changed (decision 0115 §2): what the model was
    /// sent from this turn on, for replay and `/context`.
    #[serde(rename = "context.top")]
    ContextTop {
        /// The turn it changed for.
        turn: TurnId,
        /// Why it was asked: `start`, `checkpoint` or `turn`.
        reason: String,
        /// Its sections, in order: `[{name, text}]`.
        sections: serde_json::Value,
    },
    /// A compaction was written (decision 0120): what the next top is built
    /// from, in this process or the next one.
    #[serde(rename = "context.checkpoint")]
    ContextCheckpoint {
        /// The branch it was written on: a sub-agent's top is its own.
        branch: BranchId,
        /// A person's or an extension's prompt, in the top until the next one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        focus: Option<String>,
        /// A compactor's own answer for the top: `[{name, text}]`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        top: Option<serde_json::Value>,
    },
    /// A command was typed or sent.
    #[serde(rename = "command")]
    Command {
        /// Its name, without the slash.
        name: String,
        /// What followed it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        args: Option<String>,
    },
    /// A command finished.
    #[serde(rename = "command.result")]
    CommandResult {
        /// Its name.
        name: String,
        /// `ok`, `error`, `cancelled`.
        status: String,
    },
    /// A setting changed. Holds the key only: never a value, which may be a
    /// secret.
    #[serde(rename = "setting.change")]
    SettingChange {
        /// The key path.
        key: String,
    },
    /// A task began (decision 0027): an agent, or a process core started.
    #[serde(rename = "task.started")]
    TaskStarted {
        /// Its id in the session.
        id: String,
        /// `agent`, `process`.
        kind: String,
        /// What a person reads: the agent's id, or the command.
        label: String,
        /// Whether the main thread waits on it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        attached: bool,
        /// The agent, for an agent task.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
        /// The port it serves on.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
        /// Where its output goes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        log: Option<String>,
        /// Its process id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pid: Option<u32>,
        /// When, in unix milliseconds.
        started_ms: i64,
    },
    /// A task's state changed.
    #[serde(rename = "task.status")]
    TaskStatus {
        /// Which task.
        id: String,
        /// `running`, `done`, `stopped`, `killed`, `failed`, `exited`, `lost`.
        state: String,
        /// How a process ended, when it did by itself.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<i32>,
    },
    /// The session moved to this machine (platform decision 0014 §6): the
    /// audited record of a handoff, written by the machine that took it.
    #[serde(rename = "handoff")]
    Handoff {
        /// The machine it left (its id on the account).
        from: String,
        /// The machine it moved to.
        to: String,
        /// The client that asked (`orrery`, `ade`, `web`, …).
        by: String,
        /// The lease epoch it holds here.
        epoch: i64,
        /// How the workspace came: `bundle`, `ref`, or `none` (an offline
        /// source kept its workspace).
        via: String,
    },
    /// A surface was placed or replaced at runtime by an extension or the
    /// agent (decision 0088 §4): session content, shown again on resume.
    #[serde(rename = "ui.placed")]
    UiPlaced {
        /// Where it is, who placed it, its fallback.
        placed: orrery_proto::Placed,
        /// What it shows.
        surface: orrery_proto::Surface,
    },
    /// A placed surface its owner hid.
    #[serde(rename = "ui.unplaced")]
    UiUnplaced {
        /// The id its owner gave it.
        id: String,
        /// Who placed it.
        owner: String,
    },
}

impl EntryKind {
    /// The dotted wire name.
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            EntryKind::SessionStart { .. } => "session.start",
            EntryKind::RunStart { .. } => "run.start",
            EntryKind::RunStop { .. } => "run.stop",
            EntryKind::AgentSpawned { .. } => "agent.spawned",
            EntryKind::AgentBriefed { .. } => "agent.briefed",
            EntryKind::AgentStatus { .. } => "agent.status",
            EntryKind::AgentMessage { .. } => "agent.message",
            EntryKind::InboxSent { .. } => "inbox.sent",
            EntryKind::InboxClaimed { .. } => "inbox.claimed",
            EntryKind::Lock { .. } => "lock",
            EntryKind::Claim { .. } => "claim",
            EntryKind::ExtState { .. } => "ext.state",
            EntryKind::ExtMessage { .. } => "ext.message",
            EntryKind::ExtSend { .. } => "ext.send",
            EntryKind::ExtCall { .. } => "ext.call",
            EntryKind::ContextEdit { .. } => "context.edit",
            EntryKind::ContextTop { .. } => "context.top",
            EntryKind::ContextCheckpoint { .. } => "context.checkpoint",
            EntryKind::Command { .. } => "command",
            EntryKind::CommandResult { .. } => "command.result",
            EntryKind::SettingChange { .. } => "setting.change",
            EntryKind::TaskStarted { .. } => "task.started",
            EntryKind::TaskStatus { .. } => "task.status",
            EntryKind::Handoff { .. } => "handoff",
            EntryKind::UiPlaced { .. } => "ui.placed",
            EntryKind::UiUnplaced { .. } => "ui.unplaced",
        }
    }

    /// Whether the model sees it. Only `ext.message` does, and through the
    /// turn tree: what the model sees is in the turn tree, so an entry that
    /// reaches the model is written there too.
    #[must_use]
    pub fn model_visible(&self) -> bool {
        matches!(self, EntryKind::ExtMessage { .. })
    }
}

/// Who holds the right to write a session (plan 25 step 4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    /// Its process id.
    pub pid: u32,
    /// `interactive`, `serve`, `run`.
    pub kind: String,
    /// Where it can be reached, for `serve`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every() -> Vec<EntryKind> {
        vec![
            EntryKind::SessionStart {
                workspace: "/w".into(),
                profile: "default".into(),
                resumed: true,
            },
            EntryKind::RunStart {
                run: "r".into(),
                input: "hi".into(),
            },
            EntryKind::RunStop {
                run: "r".into(),
                stop: "completed".into(),
                detail: None,
            },
            EntryKind::AgentSpawned {
                id: "sub-1".into(),
                parent: "main".into(),
                branch: BranchId::new(),
                task: "t".into(),
                tools: vec!["*".into()],
                depth: 1,
                grant: orrery_proto::Grant::nothing(),
                budget: None,
                limits: [1, 2, 3, 4],
                owner: Some("subagents".into()),
                model: Some("small".into()),
                system_prompt: Some("You review.".into()),
                brief: Some("Review src/lib.rs only.".into()),
            },
            EntryKind::AgentBriefed {
                id: "sub-1".into(),
                brief: Some("Review src/lib.rs only.".into()),
                budget: None,
                note: None,
            },
            EntryKind::AgentBriefed {
                id: "sub-2".into(),
                brief: None,
                budget: None,
                note: Some("no brief: the model wrote an empty brief".into()),
            },
            EntryKind::AgentStatus {
                id: "sub-1".into(),
                status: "idle".into(),
                availability: "open".into(),
                reason: None,
            },
            EntryKind::AgentMessage {
                from: "a".into(),
                to: "b".into(),
                mode: "queue".into(),
                result: "delivered".into(),
                text: "x".into(),
            },
            EntryKind::InboxSent {
                agent: "main".into(),
                id: 1,
                target: "steer".into(),
                text: "x".into(),
                source: "person".into(),
            },
            EntryKind::InboxClaimed {
                agent: "main".into(),
                ids: vec![1],
            },
            EntryKind::Lock {
                target: "b".into(),
                holder: Some("a".into()),
            },
            EntryKind::Claim {
                resource: "file:x".into(),
                by: None,
            },
            EntryKind::ExtState {
                ext: "theme".into(),
                key: "current".into(),
                value: serde_json::json!("dark"),
            },
            EntryKind::ExtMessage {
                ext: "git".into(),
                text: "branch is main".into(),
                shown: serde_json::json!({"as": "note"}),
            },
            EntryKind::ExtSend {
                ext: "git".into(),
                text: "go on".into(),
                shown: serde_json::json!({"as": "lead", "label": "goal"}),
            },
            EntryKind::ExtCall {
                ext: "git".into(),
                via: Via::Model,
                prompt: serde_json::json!("summarise"),
                answer: serde_json::json!("done"),
                usage: Usage::default(),
                call: Some(CallId::new()),
                turn: None,
            },
            EntryKind::ContextEdit {
                turn: TurnId::new(),
                pass: 1,
                edits: serde_json::json!([{"drop": "e1"}]),
            },
            EntryKind::ContextTop {
                turn: TurnId::new(),
                reason: "start".into(),
                sections: serde_json::json!([{"name": "base", "text": "b"}]),
            },
            EntryKind::ContextCheckpoint {
                branch: BranchId::new(),
                focus: Some("keep the retry".into()),
                top: None,
            },
            EntryKind::Command {
                name: "model".into(),
                args: Some("x".into()),
            },
            EntryKind::CommandResult {
                name: "model".into(),
                status: "ok".into(),
            },
            EntryKind::SettingChange {
                key: "model".into(),
            },
            EntryKind::TaskStarted {
                id: "t1".into(),
                kind: "process".into(),
                label: "pnpm dev".into(),
                attached: false,
                agent: None,
                port: Some(5173),
                log: Some("t1.log".into()),
                pid: Some(42),
                started_ms: 1,
            },
            EntryKind::TaskStatus {
                id: "t1".into(),
                state: "lost".into(),
                exit: None,
            },
            EntryKind::UiPlaced {
                placed: orrery_proto::Placed {
                    id: "ci".into(),
                    placement: orrery_proto::Placement::PaneRight,
                    owner: "ext:ci-watch".into(),
                    title: Some("CI".into()),
                    state: orrery_proto::PlacedState::Live,
                    fallback: None,
                    matches: None,
                },
                surface: orrery_proto::Surface::new(orrery_proto::SurfaceKind::Text {
                    value: "3 green".into(),
                    style: None,
                }),
            },
            EntryKind::UiUnplaced {
                id: "ci".into(),
                owner: "ext:ci-watch".into(),
            },
        ]
    }

    #[test]
    fn every_kind_round_trips_under_its_dotted_name() {
        for kind in every() {
            let v = serde_json::to_value(&kind).unwrap();
            assert_eq!(v["t"], kind.tag(), "{kind:?}");
            let back: EntryKind = serde_json::from_value(v).unwrap();
            assert_eq!(back, kind);
        }
    }

    #[test]
    fn only_ext_message_reaches_the_model() {
        for k in every() {
            assert_eq!(k.model_visible(), k.tag() == "ext.message", "{k:?}");
        }
    }
}
