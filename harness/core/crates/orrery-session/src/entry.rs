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

use orrery_proto::{BranchId, SessionId};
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
            EntryKind::AgentStatus { .. } => "agent.status",
            EntryKind::AgentMessage { .. } => "agent.message",
            EntryKind::InboxSent { .. } => "inbox.sent",
            EntryKind::InboxClaimed { .. } => "inbox.claimed",
            EntryKind::Lock { .. } => "lock",
            EntryKind::Claim { .. } => "claim",
            EntryKind::ExtState { .. } => "ext.state",
            EntryKind::Command { .. } => "command",
            EntryKind::CommandResult { .. } => "command.result",
            EntryKind::SettingChange { .. } => "setting.change",
        }
    }

    /// Whether the model sees it. None of these do: what the model sees is in
    /// the turn tree, and an entry that reaches the model is written there.
    #[must_use]
    pub fn model_visible(&self) -> bool {
        false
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
            EntryKind::Command {
                name: "model".into(),
                args: Some("x".into()),
            },
            EntryKind::CommandResult {
                name: "model".into(),
                status: "ok".into(),
            },
            EntryKind::SettingChange { key: "model".into() },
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
    fn none_reaches_the_model() {
        assert!(every().iter().all(|k| !k.model_visible()));
    }
}
