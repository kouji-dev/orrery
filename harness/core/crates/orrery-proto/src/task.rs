//! Tasks (decision 0027): what the session has running beside the main
//! thread, and what it ran. An agent task is an agent of the tree; a process
//! task is a command core started and watches (a dev server, a watcher).

use serde::{Deserialize, Serialize};

/// What a task is.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TaskKind {
    /// An agent of the tree.
    Agent,
    /// A process core started.
    Process,
}

impl TaskKind {
    /// The word on the wire and in the log.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            TaskKind::Agent => "agent",
            TaskKind::Process => "process",
        }
    }
}

/// Where a task stands.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TaskState {
    /// Working.
    Running,
    /// An agent finished its task.
    Done,
    /// Stopped by whoever may: the person, the main thread, Esc.
    Stopped,
    /// Ended by the session going away.
    Killed,
    /// An agent failed, or a process exited with a failure code.
    Failed,
    /// A process ended by itself, successfully.
    Exited,
    /// A process that was running when the session last closed: its pid is
    /// gone, and it is not restarted (decision 0027).
    Lost,
}

impl TaskState {
    /// The word on the wire and in the log.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            TaskState::Running => "running",
            TaskState::Done => "done",
            TaskState::Stopped => "stopped",
            TaskState::Killed => "killed",
            TaskState::Failed => "failed",
            TaskState::Exited => "exited",
            TaskState::Lost => "lost",
        }
    }

    /// The state a word names.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "running" => TaskState::Running,
            "done" => TaskState::Done,
            "stopped" => TaskState::Stopped,
            "killed" => TaskState::Killed,
            "failed" => TaskState::Failed,
            "exited" => TaskState::Exited,
            "lost" => TaskState::Lost,
            _ => return None,
        })
    }

    /// Whether it is still working.
    #[must_use]
    pub fn is_live(self) -> bool {
        self == TaskState::Running
    }
}

/// One task, as the registry holds it and the wire carries it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TaskInfo {
    /// Its id in the session: `t1`, `t2`, …
    pub id: String,
    /// What it is.
    pub kind: TaskKind,
    /// What a person reads: the agent's id, or the command.
    pub label: String,
    /// Where it stands.
    pub state: TaskState,
    /// When it started, in unix milliseconds.
    pub started_ms: i64,
    /// Whether the main thread waits on it (an attached task) rather than
    /// working beside it (a background task).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub attached: bool,
    /// The agent it is, for an agent task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The port it serves on, when it was started with one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// Where its output goes, for a process task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    /// Its process id, for a process task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// How a process ended, when it did by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_words_both_ways() {
        for s in [
            TaskState::Running,
            TaskState::Done,
            TaskState::Stopped,
            TaskState::Killed,
            TaskState::Failed,
            TaskState::Exited,
            TaskState::Lost,
        ] {
            assert_eq!(TaskState::from_word(s.word()), Some(s));
            assert_eq!(serde_json::to_value(s).unwrap(), s.word());
        }
        assert_eq!(serde_json::to_value(TaskKind::Process).unwrap(), "process");
    }
}
