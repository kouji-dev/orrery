//! The top of the prompt: who answers it, and when (decisions 0115, 0120).
//!
//! Three layers, as for every part of what the model is sent:
//!
//! - **Core** keeps the rules here: the top changes at a turn boundary at most,
//!   every change is recorded, and a builder writes text and adds no tool.
//! - **Orrery's default** is a [`TopBuilder`] the harness gives
//!   [`Kernel::with_top_builder`](crate::Kernel::with_top_builder): the base
//!   prompt, instruction files, the skill index, the tool groups.
//! - **A person's override** is a [`TopBuilder`] too, named by
//!   `context = "<name>"`, asked after the default with what it would send.
//!
//! Nothing here is asked per pass, so a builder with no `top` costs nothing.

use std::collections::{BTreeMap, HashSet};

use async_trait::async_trait;
use orrery_proto::{CallId, TurnId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::context::Section;

/// Why the top is being asked for.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TopReason {
    /// An agent's first turn on its branch.
    Start,
    /// The first turn after a compaction.
    Checkpoint,
    /// Any other turn: asked only by a builder that wants every turn, or after
    /// a person changed what the top holds.
    Turn,
}

impl TopReason {
    /// The word on the wire and in the session.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            TopReason::Start => "start",
            TopReason::Checkpoint => "checkpoint",
            TopReason::Turn => "turn",
        }
    }
}

/// What a [`TopBuilder`] is asked.
#[derive(Clone, Debug, PartialEq)]
pub struct TopAsk {
    /// Why it is asked.
    pub reason: TopReason,
    /// Which agent the top is for.
    pub agent: String,
    /// What that agent may see.
    pub scope: orrery_proto::AgentScope,
    /// What would be sent if it answers nothing.
    pub sections: Vec<Section>,
    /// A person's or an extension's prompt at the last compaction.
    pub focus: Option<String>,
    /// The summary the compaction wrote, at [`TopReason::Checkpoint`].
    pub summary: Option<String>,
}

/// Text for the log rather than the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// What it is. A label already in the log since the last checkpoint is not
    /// added again.
    pub label: String,
    /// What the model reads.
    pub text: String,
}

/// Answers the top. Orrery's default and a person's override are both this.
#[async_trait]
pub trait TopBuilder: Send + Sync {
    /// Whether to ask at every turn boundary, not only at `start` and
    /// `checkpoint`. Each ask costs a round trip, and a changed answer a
    /// rewrite of the cache.
    fn every_turn(&self) -> bool {
        false
    }

    /// The sections to send, in order, or `None` to keep what `ask` holds.
    async fn top(&self, ask: &TopAsk) -> Option<Vec<Section>>;

    /// Notes for the log as `agent`'s turn starts: today's date.
    fn turn_notes(&self, _agent: &str, _loaded: &HashSet<String>) -> Vec<Note> {
        Vec::new()
    }

    /// Notes for the log after `agent` called `tool`: a folder's file.
    fn tool_notes(
        &self,
        _agent: &str,
        _tool: &str,
        _input: &Value,
        _loaded: &HashSet<String>,
    ) -> Vec<Note> {
        Vec::new()
    }

    /// What a resumed branch already holds: its rows since the last checkpoint.
    fn seeded(
        &self,
        _agent: &str,
        _rows: &[orrery_session::TurnRow],
        _mark: Option<orrery_proto::Seq>,
    ) {
    }

    /// What follows the summary, as text: the files read and changed, the skills
    /// used. `used` is each tool call the summary covers, as `ext.name` and its
    /// input, oldest first. Called once per compaction, which also ends what was
    /// found and loaded since the last one.
    fn after_checkpoint(&self, _agent: &str, _used: &[(String, Value)]) -> Option<String> {
        None
    }
}

/// A kernel given no default: the sections the kernel holds, as they are.
#[derive(Copy, Clone, Debug, Default)]
pub struct KernelTop;

#[async_trait]
impl TopBuilder for KernelTop {
    async fn top(&self, _ask: &TopAsk) -> Option<Vec<Section>> {
        None
    }
}

/// Who asked for a compaction (decision 0120 §2). It decides whether a prompt
/// may reach the top: a tool result must not be able to write itself into
/// `system` by asking the model to compact.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompactBy {
    /// `context.compact`.
    #[default]
    Model,
    /// `/compact`, `orrery session compact`.
    Person,
    /// An extension's call.
    Extension,
    /// The harness, at `compaction.at` or when the next call would not fit.
    Harness,
}

impl CompactBy {
    /// The word a client shows.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            CompactBy::Model => "model",
            CompactBy::Person => "person",
            CompactBy::Extension => "extension",
            CompactBy::Harness => "harness",
        }
    }
}

/// What happened to the context that a person should be able to see. The
/// harness forwards these to whoever draws the session.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum ContextEvent {
    /// A compaction is running.
    Compacting {
        /// Who asked.
        by: CompactBy,
        /// How many turns it covers.
        turns: u64,
    },
    /// A compaction was written: a checkpoint.
    Compacted {
        /// Who asked.
        by: CompactBy,
        /// The prompt it was given, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt: Option<String>,
        /// How many turns it covers.
        turns: u64,
        /// The prompt's tokens before and after.
        before: u64,
        /// The prompt's tokens after.
        after: u64,
        /// The summary the model now sees.
        summary: String,
    },
    /// A compaction did not happen; the history is as it was.
    CompactFailed {
        /// Who asked.
        by: CompactBy,
        /// Why, with what to do.
        why: String,
    },
    /// The top changed.
    TopChanged {
        /// Why it was asked.
        reason: TopReason,
        /// Its sections, in order.
        sections: Vec<String>,
    },
    /// A builder did not answer the top in time. The last top stays, or the
    /// default at the start.
    TopNoAnswer {
        /// The key that sets its deadline.
        key: String,
    },
    /// Old tool results were cleared to make room.
    Cleared {
        /// How many.
        results: u64,
        /// How many tokens that freed.
        tokens: u64,
        /// Which calls, when the kernel cleared them itself.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        calls: Vec<CallId>,
    },
    /// One result was too long and the model got part of it.
    Capped {
        /// Which call.
        call: CallId,
        /// How long the whole output was, in tokens.
        tokens: u64,
        /// The cap.
        cap: u64,
        /// Where the whole output is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
}

/// Where the kernel says what happened to the context.
pub type ContextSink = std::sync::Arc<dyn Fn(ContextEvent) + Send + Sync>;

/// What fills the window, by part (`/context`, decision 0115 §7).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContextReport {
    /// The window, in tokens.
    pub window: u64,
    /// The room kept for the answer.
    pub reserve: u64,
    /// The top's sections: `base`, `instructions`, `skills`, …
    pub top: BTreeMap<String, u64>,
    /// What the declared tools' definitions cost.
    pub tools: u64,
    /// How many tools are declared.
    pub tools_declared: u64,
    /// The conversation, without tool results.
    pub conversation: u64,
    /// Tool results still in the log.
    pub tool_results: u64,
    /// What was loaded into the log: a folder's instructions, skills, schemas.
    pub loaded_tokens: u64,
    /// How many results were cleared.
    pub cleared: u64,
    /// How many tokens that freed.
    pub cleared_tokens: u64,
    /// What is loaded since the last checkpoint, by name.
    pub loaded: Vec<String>,
    /// What the top last changed for: `start`, `checkpoint` or `turn`.
    pub top_reason: Option<TopReason>,
    /// How many times the top changed, in this process.
    pub top_changes: u64,
    /// The `instructions` section as sent, for saying which files are in it.
    pub instructions: Option<String>,
    /// A person's prompt in the top, until the next checkpoint.
    pub focus: Option<String>,
    /// Compactions on this branch.
    pub compactions: u64,
    /// `compaction.at`, as a share of the window.
    pub compaction_at: f64,
    /// `tools.clearAt`, as a share of the window.
    pub clear_at: f64,
}

impl ContextReport {
    /// Everything that counts against the window.
    #[must_use]
    pub fn used(&self) -> u64 {
        self.top.values().sum::<u64>()
            + self.tools
            + self.conversation
            + self.tool_results
            + self.loaded_tokens
    }
}

/// What the kernel holds about one branch between turns.
#[derive(Debug, Default)]
pub(crate) struct BranchContext {
    /// The top in force. `None` until the first turn.
    pub(crate) top: Option<Vec<Section>>,
    /// Why it was last asked.
    pub(crate) top_reason: Option<TopReason>,
    /// How many times it changed.
    pub(crate) top_changes: u64,
    /// A person's or an extension's prompt, until the next checkpoint.
    pub(crate) focus: Option<String>,
    /// A compaction was written; the top is rebuilt at the next boundary.
    pub(crate) rebuild: Option<Rebuild>,
    /// A person changed what the top holds: ask again at the next boundary.
    pub(crate) stale: bool,
    /// The labels of what was appended since the last checkpoint.
    pub(crate) loaded: HashSet<String>,
    /// Old results cleared, by entry: what stands in for each.
    pub(crate) cleared: BTreeMap<TurnId, String>,
    /// Tokens the clearing freed so far.
    pub(crate) cleared_tokens: u64,
    /// What the provider said it cleared itself.
    pub(crate) server_cleared_tokens: u64,
    /// How many results the provider last said it cleared.
    pub(crate) server_cleared_results: u64,
    /// How far the counter was off at the last response: the model's count over ours.
    pub(crate) token_ratio: f64,
    /// What the counter made of the prompt last sent.
    pub(crate) last_estimate: u64,
    /// Something before the newest message was edited on this branch.
    pub(crate) edited: bool,
    /// Compactions written.
    pub(crate) compactions: u64,
    /// The turn a compaction failed in: not tried again in it.
    pub(crate) compact_failed: Option<TurnId>,
    /// Calls whose result was not a success, since the round began.
    pub(crate) round_failed: HashSet<CallId>,
    /// What each call's result reads as, since the round began; empty while
    /// `tools.repeatLimit` is off.
    pub(crate) round_results: std::collections::HashMap<CallId, crate::repeat::Result>,
}

/// What a checkpoint leaves for the next turn boundary.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rebuild {
    /// A prompt that may reach the top.
    pub(crate) focus: Option<String>,
    /// The summary.
    pub(crate) summary: Option<String>,
    /// A compactor's own answer: first answer wins (decision 0120 §4).
    pub(crate) top: Option<Vec<Section>>,
}
