//! A run: the task an input starts, and the ways it can end (decision 0008).
//!
//! A run starts on an input and lasts until a [`RunStop`]. Input that arrives
//! while it is busy **joins** it, aimed at a [`SendTarget`]; input that
//! arrives after it has stopped starts a new one.

use serde::{Deserialize, Serialize};

use crate::budget::{BudgetKind, Usage};
use crate::frame::CancelReason;

/// Where input sent to a busy run lands.
///
/// `steer`, `queue` and `inject` are one `send` with three targets, not three
/// paths (the DeepSeek harness's `followup` / `steer` / `inject`).
#[non_exhaustive]
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum SendTarget {
    /// Folded into the agent's next step. What a person typing while the
    /// agent works means, and the default.
    #[default]
    Steer,
    /// Runs after the current task, as its own task in the same run.
    Queue,
    /// Added to the context of the next step without waking an idle agent.
    Inject,
}

impl SendTarget {
    /// The wire word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            SendTarget::Steer => "steer",
            SendTarget::Queue => "queue",
            SendTarget::Inject => "inject",
        }
    }
}

/// Who sent input to a run.
#[non_exhaustive]
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum InputSource {
    /// The person, from any client.
    #[default]
    Person,
    /// Another agent in the run.
    Agent {
        /// Which agent.
        id: String,
    },
    /// An extension (a hook, a driver, a router).
    Extension {
        /// Which extension.
        id: String,
    },
}

/// Who produced a stored message (decision 0076): [`InputSource`]'s spelling,
/// plus `main`.
#[non_exhaustive]
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Origin {
    /// A person, from any client.
    Person,
    /// The main loop: the root agent. The default.
    #[default]
    Main,
    /// A sub-agent.
    Agent {
        /// Which agent.
        id: String,
    },
    /// An extension.
    Extension {
        /// Which extension (`[extension] id` in its `orrery.toml`).
        id: String,
        /// How it produced the message.
        via: Via,
    },
}

/// How an extension produced a message (decision 0076).
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Via {
    /// Input it sent to a run (decision 0078).
    Input,
    /// A model it called (decision 0075).
    Model,
    /// An agent it ran (decision 0075).
    Agent,
}

/// What happened to input sent to a run.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SendResult {
    /// No run was going: it started one.
    Started,
    /// It joined the busy run at the target asked for.
    Delivered,
    /// It joined, but as a queued task rather than what was asked (the target
    /// was focused, or the run was winding down).
    Queued,
    /// It was refused.
    Rejected,
}

/// How a run ended. Every way is a value, never an error (invariant 11).
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum RunStop {
    /// Every agent idle, every inbox empty, no hold taken.
    Completed {
        /// What it cost.
        usage: Usage,
        /// The main agent's last word.
        text: String,
    },
    /// The person, a parent or a shutdown stopped it.
    Cancelled {
        /// Why.
        reason: CancelReason,
        /// What it cost.
        usage: Usage,
    },
    /// The process it ran in was left — Ctrl+D, `/quit`, the terminal
    /// closing, `serve` stopping — while it worked (decision 0028). Unlike
    /// [`RunStop::Cancelled`] nobody chose to stop the work: a continued
    /// session carries it on.
    Closed {
        /// What it cost.
        usage: Usage,
    },
    /// A budget ran out.
    BudgetExhausted {
        /// Which one.
        budget: BudgetKind,
        /// What it cost.
        usage: Usage,
        /// When the context did not fit the window: what fills it. Absent for
        /// a ceiling someone set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// Something asked for more than a configured cap allows (decision 0010).
    LimitExceeded {
        /// The config key that sets the cap, e.g.
        /// `extensions.subagents.max_children`.
        key: String,
        /// What was asked for.
        asked: u64,
        /// The cap.
        limit: u64,
        /// What it cost.
        usage: Usage,
    },
    /// A denial the policy marked as stopping the run.
    Denied {
        /// The rule that denied.
        rule: String,
        /// Why, in words a person can act on.
        reason: String,
        /// What it cost.
        usage: Usage,
    },
    /// The provider needs a credential it has not got. Returned before
    /// anything is written.
    NeedsLogin {
        /// What to tell the person.
        reason: String,
    },
    /// Anything else that blocks the run.
    Failed {
        /// A stable, machine-readable code.
        code: String,
        /// What went wrong.
        message: String,
        /// What it cost.
        usage: Usage,
    },
}

impl RunStop {
    /// What the run cost, whatever it came to.
    #[must_use]
    pub fn usage(&self) -> Usage {
        match self {
            RunStop::Completed { usage, .. }
            | RunStop::Cancelled { usage, .. }
            | RunStop::Closed { usage }
            | RunStop::BudgetExhausted { usage, .. }
            | RunStop::LimitExceeded { usage, .. }
            | RunStop::Denied { usage, .. }
            | RunStop::Failed { usage, .. } => *usage,
            RunStop::NeedsLogin { .. } => Usage::default(),
        }
    }

    /// The wire word for the kind of stop.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            RunStop::Completed { .. } => "completed",
            RunStop::Cancelled { .. } => "cancelled",
            RunStop::Closed { .. } => "closed",
            RunStop::BudgetExhausted { .. } => "budget-exhausted",
            RunStop::LimitExceeded { .. } => "limit-exceeded",
            RunStop::Denied { .. } => "denied",
            RunStop::NeedsLogin { .. } => "needs-login",
            RunStop::Failed { .. } => "failed",
        }
    }
}

/// An agent's own call on what a message to it does (decision 0008 §2).
#[non_exhaustive]
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Availability {
    /// A steer lands in its next step.
    #[default]
    Open,
    /// A steer becomes a queued message; the sender is told.
    Focused,
    /// Only its parent or the person reach it.
    Closed,
}

/// How a message is delivered (decision 0008 §3).
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MessageMode {
    /// Into the target's next step, subject to availability and locks.
    Steer,
    /// After the target's current task.
    Queue,
    /// Into the target's context, without waking it.
    Inject,
}

impl MessageMode {
    /// Where it lands in the target's inbox.
    #[must_use]
    pub const fn target(self) -> SendTarget {
        match self {
            MessageMode::Steer => SendTarget::Steer,
            MessageMode::Queue => SendTarget::Queue,
            MessageMode::Inject => SendTarget::Inject,
        }
    }

    /// The wire word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            MessageMode::Steer => "steer",
            MessageMode::Queue => "queue",
            MessageMode::Inject => "inject",
        }
    }
}

/// What an agent is doing.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum AgentStatus {
    /// Waiting for work; costs nothing.
    Idle,
    /// Working on a task.
    Busy {
        /// What it was asked to do, in a line.
        task: String,
    },
    /// Suspended until others answer or go idle: no model call meanwhile.
    Waiting {
        /// Whom it waits on.
        on: Vec<String>,
        /// Why: `ask`, `wait`, `lock`.
        why: String,
    },
    /// Idle past its timeout: its resources are released; a message wakes it.
    Parked,
    /// Its task ended for good.
    Stopped {
        /// `done`, `failed`, `cancelled`, or a run stop's kind.
        reason: String,
    },
}

impl AgentStatus {
    /// The one word a list or a status line shows.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            AgentStatus::Idle => "idle",
            AgentStatus::Busy { .. } => "busy",
            AgentStatus::Waiting { .. } => "waiting",
            AgentStatus::Parked => "parked",
            AgentStatus::Stopped { .. } => "stopped",
        }
    }
}

/// One agent of a run, as anyone may see it (`list_agents`, the agents view).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AgentInfo {
    /// Its id: `main`, `sub-1`, …
    pub id: String,
    /// Its creator — the agent that spawned it (lineage, decision 0014) —
    /// absent for the main agent. Read as `creator` too; the field keeps its
    /// name for compatibility.
    #[serde(default, alias = "creator", skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// How deep in the tree: 0 for the main agent.
    pub depth: u32,
    /// What it is doing.
    pub status: AgentStatus,
    /// What a message to it does.
    pub availability: Availability,
    /// Who holds its lock, if anyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_by: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decision 0014: `parent` is the agent's creator, and reads as
    /// `creator` on the wire too.
    #[test]
    fn an_agent_s_creator_reads_as_parent() {
        let a: AgentInfo = serde_json::from_value(serde_json::json!({
            "id": "sub-2", "creator": "sub-1", "depth": 2,
            "status": { "state": "idle" }, "availability": "open"
        }))
        .unwrap();
        assert_eq!(a.parent.as_deref(), Some("sub-1"));
    }

    #[test]
    fn targets_have_their_wire_words() {
        for t in [SendTarget::Steer, SendTarget::Queue, SendTarget::Inject] {
            assert_eq!(
                serde_json::to_value(t).unwrap(),
                serde_json::Value::String(t.as_str().to_owned())
            );
        }
        assert_eq!(SendTarget::default(), SendTarget::Steer);
    }

    #[test]
    fn a_stop_names_its_kind_on_the_wire() {
        let stop = RunStop::LimitExceeded {
            key: "extensions.subagents.max_children".into(),
            asked: 5,
            limit: 3,
            usage: Usage::default(),
        };
        let v = serde_json::to_value(&stop).unwrap();
        assert_eq!(v["kind"], stop.kind());
        let back: RunStop = serde_json::from_value(v).unwrap();
        assert_eq!(back, stop);
    }
}
