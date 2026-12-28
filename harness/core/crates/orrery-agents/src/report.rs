//! What a producer receives about its children (decision 0030).
//!
//! Every wait ends in an [`AgentOutcome`] per child, carried by the call that
//! waited — a report, a failure, a budget stop with what it found so far, a
//! cancellation, or, for a child still working at a check-in, a digest of
//! where it is. The same digest answers `agent_inspect`.
//!
//! What a child found so far and what it did are read from its own branch:
//! its last message, and one line over its tool calls.

use std::sync::Arc;
use std::time::{Duration, Instant};

use orrery_kernel::Inbox;
use orrery_proto::{
    BranchId, Budget, BudgetKind, CancelReason, ContentBlock, Outcome, RunStop, Usage,
};
use orrery_session::{SessionStore, TurnKind, TurnRow};
use serde::Serialize;

/// How often a waiting producer is woken with a digest when neither the
/// spawn nor `[extensions.subagents] checkInSecs` says (decision 0030 §3).
pub const DEFAULT_CHECK_IN: Duration = Duration::from_secs(300);

/// How long a found-so-far or a report may be before it is cut.
const MESSAGE_CAP: usize = 1200;

/// How many of an agent's last tool outputs stand in for a message it never
/// wrote (decision 0032 §5), and how long each may be.
const OUTPUTS_KEPT: usize = 3;
const OUTPUT_CAP: usize = 400;

/// What happened to a child, or where it is.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutcomeKind {
    /// It finished and reported (`agent_done`, or its last word).
    Report,
    /// It gave up (`agent_fail`) or its run failed.
    Failed,
    /// A budget or a cap stopped it.
    BudgetStop,
    /// Someone stopped it.
    Cancelled,
    /// It waits on another agent, a lock or a question.
    Blocked,
    /// Still working, past the stall threshold.
    Stalled,
    /// Still working.
    Running,
}

impl OutcomeKind {
    /// Its wire word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            OutcomeKind::Report => "report",
            OutcomeKind::Failed => "failed",
            OutcomeKind::BudgetStop => "budget-stop",
            OutcomeKind::Cancelled => "cancelled",
            OutcomeKind::Blocked => "blocked",
            OutcomeKind::Stalled => "stalled",
            OutcomeKind::Running => "running",
        }
    }

    /// Whether the child's run is over.
    #[must_use]
    pub fn ended(self) -> bool {
        matches!(
            self,
            OutcomeKind::Report
                | OutcomeKind::Failed
                | OutcomeKind::BudgetStop
                | OutcomeKind::Cancelled
        )
    }
}

/// One child's outcome, as its producer receives it (decision 0030 §1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AgentOutcome {
    /// Whose.
    pub agent: String,
    /// What happened.
    pub outcome: OutcomeKind,
    /// Its report: the `agent_done` summary, or its last word.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<String>,
    /// Why: the failure, the budget, who stopped it, what it waits on, what
    /// it is doing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Its last message, when it did not report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found_so_far: Option<String>,
    /// One line over what it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<String>,
    /// For how long it has been blocked, stalled or running, in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since_secs: Option<u64>,
    /// Background processes it started that still run (decision 0032 §5):
    /// they keep running (decision 0027 §4); the producer reads or stops them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub processes: Vec<LeftRunning>,
    /// How it started, when that matters to its producer: `no brief: <why>`
    /// (decision 0034 §2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// What the producer can still do with it, when it did not finish.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A background process an agent started that outlived its run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LeftRunning {
    /// Its task id: `t3`.
    pub id: String,
    /// What it runs.
    pub command: String,
    /// Where its output goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
}

impl LeftRunning {
    /// `t3 `du -sh *` · log C:\…\t3.log`.
    #[must_use]
    pub fn words(&self) -> String {
        let mut line = format!("{} `{}`", self.id, cut(&self.command, 80));
        if let Some(log) = &self.log {
            line.push_str(&format!(" · log {log}"));
        }
        line
    }
}

impl AgentOutcome {
    /// The outcome in words, after the `[id finished · kind]` header: what a
    /// queued report and a person read.
    #[must_use]
    pub fn body(&self) -> String {
        let mut lines = Vec::new();
        let head = match self.outcome {
            OutcomeKind::Report => self
                .report
                .clone()
                .unwrap_or_else(|| "(it said nothing)".to_owned()),
            OutcomeKind::Failed => format!(
                "failed: {}",
                self.why.as_deref().unwrap_or("no reason given")
            ),
            OutcomeKind::BudgetStop => {
                format!(
                    "stopped on its budget: {}",
                    self.why.as_deref().unwrap_or("a budget ran out")
                )
            }
            OutcomeKind::Cancelled => format!(
                "cancelled by {}",
                self.why.as_deref().unwrap_or("a stop request")
            ),
            OutcomeKind::Blocked => {
                format!("blocked: {}", self.why.as_deref().unwrap_or("waiting"))
            }
            OutcomeKind::Stalled => {
                format!("stalled: {}", self.why.as_deref().unwrap_or("no progress"))
            }
            OutcomeKind::Running => {
                format!("running: {}", self.why.as_deref().unwrap_or("working"))
            }
        };
        lines.push(head);
        if let Some(note) = &self.note {
            lines.push(note.clone());
        }
        if let Some(found) = &self.found_so_far {
            lines.push(format!("found so far: {found}"));
        }
        if let Some(steps) = &self.steps {
            lines.push(format!("steps: {steps}"));
        }
        if !self.processes.is_empty() {
            let each: Vec<String> = self.processes.iter().map(LeftRunning::words).collect();
            lines.push(format!(
                "still running (read the log with builtin.read, stop it with tasks.stop): {}",
                each.join("; ")
            ));
        }
        if let Some(next) = &self.next {
            lines.push(next.clone());
        }
        lines.join("\n")
    }
}

/// Why a wait returned (decision 0030 §3).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Woke {
    /// What it waited for happened.
    Done,
    /// The check-in came round: some are still working.
    CheckIn,
    /// Its timeout ran out.
    TimedOut,
}

/// What `wait_for` returns: one outcome per child it waited for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WaitReport {
    /// Why it returned.
    pub woke: Woke,
    /// One per child, in the order asked.
    pub agents: Vec<AgentOutcome>,
}

impl WaitReport {
    /// The tool's answer: the outcomes, and what the producer can do next.
    #[must_use]
    pub fn to_value(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(self).unwrap_or(serde_json::Value::Null);
        let next = match self.woke {
            Woke::Done if self.agents.iter().all(|a| a.outcome.ended()) => {
                "Every outcome is here. Use what they found; do not spawn them again for the same task."
            }
            Woke::Done => "Some are still working: wait_for again, or agent_inspect one.",
            Woke::CheckIn | Woke::TimedOut => {
                "Some are still working. Keep waiting (wait_for), message one (send_message), look at one (agent_inspect), or stop one (tasks.stop)."
            }
        };
        v["next"] = serde_json::Value::String(next.to_owned());
        v
    }
}

/// What an agent's node keeps for its producer (decision 0030).
#[derive(Debug, Default)]
pub(crate) struct Watch {
    /// When its current run started.
    pub started: Option<Instant>,
    /// When it began waiting, while it waits.
    pub waiting_since: Option<Instant>,
    /// Who asked it to stop, when someone did.
    pub stopped_by: Option<String>,
    /// It called `agent_fail`.
    pub failed: bool,
    /// Its producer was told that this run goes on after its wait ended.
    pub told: bool,
    /// How often a producer waiting on it is woken.
    pub check_in: Option<Duration>,
    /// How its last run ended.
    pub ended: Option<AgentOutcome>,
    /// Its report, queued in `.0`'s inbox as `.2`: withdrawn when a wait
    /// hands it over.
    pub queued: Option<(String, Arc<Inbox>, u64)>,
    /// While its brief is written (decision 0034 §1): the messages that
    /// reached it meanwhile, for its first run. `None` once it started.
    pub briefing: Option<Vec<(String, orrery_proto::InputSource)>>,
    /// Said with every outcome: `no brief: <why>` when it started from its
    /// plain task instead (decision 0034 §2).
    pub note: Option<String>,
    /// Its token or money cap ran out: it is not woken again, so a message
    /// cannot buy it a fresh budget.
    pub spent_out: bool,
}

/// One tool call, as a digest shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Step {
    /// The tool.
    pub tool: String,
    /// Its main argument, short.
    pub arg: String,
    /// `ok`, `failed: …`, `denied`, `cancelled`, or `running`.
    pub result: String,
}

/// What an agent's own branch says about it.
#[derive(Clone, Debug, Default)]
pub struct Look {
    /// Model passes.
    pub turns: u32,
    /// What they cost.
    pub usage: Usage,
    /// Its last message with text in it.
    pub last_message: Option<String>,
    /// Tool calls by name: (name, calls, failed), in first-use order.
    pub tools: Vec<(String, u32, u32)>,
    /// Its tool calls, oldest first.
    pub steps: Vec<Step>,
    /// A tool call with no result yet.
    pub current: Option<Step>,
    /// Its last few tool outputs, trimmed, oldest first: what it found when
    /// it wrote no message (decision 0032 §5).
    pub outputs: Vec<String>,
}

impl Look {
    /// Read an agent's branch. A store that cannot answer gives an empty look.
    pub async fn of(store: &dyn SessionStore, branch: BranchId) -> Self {
        store
            .turns(branch)
            .await
            .map(|rows| Self::from_rows(&rows))
            .unwrap_or_default()
    }

    /// Build it from the rows of one branch.
    #[must_use]
    pub fn from_rows(rows: &[TurnRow]) -> Self {
        let mut look = Self::default();
        let mut open: Vec<(orrery_proto::CallId, Step)> = Vec::new();
        for row in rows {
            match &row.kind {
                TurnKind::Assistant { content, usage, .. } => {
                    look.turns += 1;
                    look.usage += *usage;
                    let text: Vec<&str> = content
                        .iter()
                        .filter_map(|b| match b {
                            ContentBlock::Text { text } if !text.trim().is_empty() => {
                                Some(text.trim())
                            }
                            _ => None,
                        })
                        .collect();
                    if !text.is_empty() {
                        look.last_message = Some(cut(&text.join("\n"), MESSAGE_CAP));
                    }
                    for b in content {
                        if let ContentBlock::ToolUse { call, name, input } = b {
                            open.push((
                                *call,
                                Step {
                                    tool: name.clone(),
                                    arg: main_arg(input),
                                    result: "running".to_owned(),
                                },
                            ));
                        }
                    }
                }
                TurnKind::ToolResult { call, outcome, .. } => {
                    let Some(i) = open.iter().position(|(c, _)| c == call) else {
                        continue;
                    };
                    let (_, mut step) = open.remove(i);
                    if let Some(said) = output_text(outcome) {
                        look.outputs.push(format!(
                            "{}: {}",
                            step_head(&step),
                            trim_middle(&said, OUTPUT_CAP)
                        ));
                        if look.outputs.len() > OUTPUTS_KEPT {
                            look.outputs.remove(0);
                        }
                    }
                    step.result = result_word(outcome);
                    let failed = step.result.starts_with("failed") || step.result == "denied";
                    match look.tools.iter_mut().find(|(n, _, _)| *n == step.tool) {
                        Some(t) => {
                            t.1 += 1;
                            t.2 += u32::from(failed);
                        }
                        None => look.tools.push((step.tool.clone(), 1, u32::from(failed))),
                    }
                    look.steps.push(step);
                }
                _ => {}
            }
        }
        look.current = open.pop().map(|(_, s)| s);
        look
    }

    /// One line over what it did: `16 turns · bash ×9 (3 failed), glob ×2 ·
    /// last: bash `dir /AD` → ok`.
    #[must_use]
    pub fn steps_line(&self) -> String {
        let mut parts = vec![format!(
            "{} turn{}",
            self.turns,
            if self.turns == 1 { "" } else { "s" }
        )];
        if self.tools.is_empty() {
            parts.push("no tool calls".to_owned());
        } else {
            let tools: Vec<String> = self
                .tools
                .iter()
                .map(|(n, c, f)| {
                    if *f > 0 {
                        format!("{n} ×{c} ({f} failed)")
                    } else {
                        format!("{n} ×{c}")
                    }
                })
                .collect();
            parts.push(tools.join(", "));
        }
        if let Some(cost) = self.cost() {
            parts.push(cost);
        }
        if let Some(last) = self.current.as_ref().or(self.steps.last()) {
            parts.push(format!("last: {}", step_words(last)));
        }
        parts.join(" · ")
    }

    /// What it found: its last message, or — when it wrote none — its last
    /// tool outputs (decision 0032 §5).
    #[must_use]
    pub fn found(&self) -> Option<String> {
        if let Some(message) = &self.last_message {
            return Some(message.clone());
        }
        if self.outputs.is_empty() {
            return None;
        }
        Some(cut(
            &format!(
                "it wrote no message; its last tool output:\n{}",
                self.outputs.join("\n")
            ),
            MESSAGE_CAP,
        ))
    }

    /// What it cost: dollars when the provider priced it, else tokens.
    #[must_use]
    pub fn cost(&self) -> Option<String> {
        match self.usage.micro_usd {
            Some(m) => Some(format!("${:.4}", m as f64 / 1_000_000.0)),
            None if self.usage.total_tokens() > 0 => {
                Some(format!("{} tokens", self.usage.total_tokens()))
            }
            None => None,
        }
    }
}

/// A step in words: `bash `dir /AD` → ok`.
#[must_use]
pub fn step_words(step: &Step) -> String {
    if step.arg.is_empty() {
        format!("{} → {}", step.tool, step.result)
    } else {
        format!("{} `{}` → {}", step.tool, step.arg, step.result)
    }
}

/// `bash `dir /s``: a step without its result.
fn step_head(step: &Step) -> String {
    if step.arg.is_empty() {
        step.tool.clone()
    } else {
        format!("{} `{}`", step.tool, step.arg)
    }
}

/// What a tool said back, when it said anything in words.
fn output_text(outcome: &Outcome) -> Option<String> {
    let text = match outcome {
        Outcome::Ok { value: Some(v), .. } => {
            v.as_str().map_or_else(|| v.to_string(), str::to_owned)
        }
        Outcome::Failed { message, .. } => message.clone(),
        _ => return None,
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// At most `max` characters, keeping the head and the tail: a listing's
/// total is at its end, a command's first answer at its start.
fn trim_middle(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_owned();
    }
    let half = max.saturating_sub(3) / 2;
    let head: String = text.chars().take(half).collect();
    let tail: String = text.chars().skip(count - half).collect();
    format!("{} … {}", head.trim_end(), tail.trim_start())
}

/// The one argument that says what a call was for.
fn main_arg(input: &serde_json::Value) -> String {
    const KEYS: &[&str] = &[
        "command", "path", "pattern", "query", "url", "task", "tasks", "agents", "id", "to",
    ];
    let Some(obj) = input.as_object() else {
        return String::new();
    };
    let value = KEYS
        .iter()
        .find_map(|k| obj.get(*k))
        .or_else(|| obj.values().next());
    let text = match value {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
            .collect::<Vec<_>>()
            .join(", "),
        Some(other) => other.to_string(),
        None => String::new(),
    };
    cut(&text.replace(['\r', '\n'], " "), 80)
}

fn result_word(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Ok { .. } => "ok".to_owned(),
        Outcome::Failed { code, message } => {
            let first = message
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or(code);
            format!("failed: {}", cut(first.trim(), 80))
        }
        Outcome::Denied { .. } => "denied".to_owned(),
        Outcome::Truncated { .. } => "truncated".to_owned(),
        Outcome::Cancelled { .. } => "cancelled".to_owned(),
        _ => "ended".to_owned(),
    }
}

/// `text`, at most `max` characters, marked when cut.
#[must_use]
pub fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        format!(
            "{}…",
            text.chars().take(max.saturating_sub(1)).collect::<String>()
        )
    }
}

/// Which budget, in words: `16 turns`.
#[must_use]
pub fn budget_words(kind: BudgetKind, budget: &Budget) -> String {
    match kind {
        BudgetKind::Turns => format!("{} turns", budget.max_turns),
        BudgetKind::Tokens => format!("{} tokens", budget.max_tokens),
        BudgetKind::WallClock => format!("{} s of wall clock", budget.wall_clock_ms / 1000),
        BudgetKind::Usd => match budget.max_micro_usd {
            Some(m) => format!("${:.2}", m as f64 / 1_000_000.0),
            None => "its cost cap".to_owned(),
        },
        _ => "a budget".to_owned(),
    }
}

/// `16 turns` → `16 turns (sub-agent default)`: which level set the cap that
/// ran out (decision 0029). Turns and money name their own level; any other
/// budget is left as it was.
#[must_use]
pub fn with_level(why: String, kind: BudgetKind, cap: &crate::budget::Cap) -> String {
    let level = match kind {
        BudgetKind::Turns => Some(cap.turns_from),
        BudgetKind::Usd => cap.usd_from,
        _ => None,
    };
    match level {
        Some(l) => format!("{why} ({})", l.as_str()),
        None => why,
    }
}

/// How an agent's run ended, as its producer receives it.
pub(crate) fn ended(
    id: &str,
    stop: &RunStop,
    result: Option<String>,
    watch: &Watch,
    budget: &Budget,
    look: &Look,
) -> AgentOutcome {
    let found = look.found();
    let steps = Some(look.steps_line());
    let mut out = AgentOutcome {
        agent: id.to_owned(),
        outcome: OutcomeKind::Report,
        report: None,
        why: None,
        found_so_far: None,
        steps: None,
        since_secs: None,
        processes: Vec::new(),
        note: None,
        next: None,
    };
    // `agent_fail` wins over how the run ended; `agent_done` over a later stop.
    if watch.failed {
        out.outcome = OutcomeKind::Failed;
        out.why = result.map(|r| r.strip_prefix("failed: ").map_or(r.clone(), str::to_owned));
        out.found_so_far = found;
        out.steps = steps;
        return out;
    }
    if let Some(r) = result {
        out.report = Some(cut(&r, MESSAGE_CAP * 4));
        out.steps = steps;
        return out;
    }
    match stop {
        RunStop::Completed { text, .. } => {
            out.report = Some(if text.trim().is_empty() {
                found.unwrap_or_else(|| "(it said nothing)".to_owned())
            } else {
                cut(text.trim(), MESSAGE_CAP * 4)
            });
            out.steps = steps;
            return out;
        }
        RunStop::BudgetExhausted { budget: kind, .. } => {
            out.outcome = OutcomeKind::BudgetStop;
            out.why = Some(budget_words(*kind, budget));
        }
        RunStop::LimitExceeded {
            key, asked, limit, ..
        } => {
            out.outcome = OutcomeKind::BudgetStop;
            out.why = Some(format!("asked for {asked}, the limit is {limit} ({key})"));
        }
        RunStop::Cancelled { reason, .. } => {
            out.outcome = OutcomeKind::Cancelled;
            out.why = Some(
                watch
                    .stopped_by
                    .clone()
                    .unwrap_or_else(|| cancel_words(*reason).to_owned()),
            );
        }
        RunStop::Closed { .. } => {
            out.outcome = OutcomeKind::Cancelled;
            out.why = Some("the session closing".to_owned());
        }
        RunStop::Denied { reason, .. } => {
            out.outcome = OutcomeKind::Failed;
            out.why = Some(format!("denied: {reason}"));
        }
        RunStop::NeedsLogin { reason } => {
            out.outcome = OutcomeKind::Failed;
            out.why = Some(reason.clone());
        }
        RunStop::Failed { message, .. } => {
            out.outcome = OutcomeKind::Failed;
            out.why = Some(message.clone());
        }
        other => {
            out.outcome = OutcomeKind::Failed;
            out.why = Some(other.kind().to_owned());
        }
    }
    out.found_so_far = Some(found.unwrap_or_else(|| "nothing yet: it wrote no message".to_owned()));
    out.steps = steps;
    out
}

fn cancel_words(reason: CancelReason) -> &'static str {
    match reason {
        CancelReason::User => "a stop request",
        CancelReason::Budget => "a budget",
        CancelReason::Timeout => "a timeout",
        CancelReason::Shutdown => "the session closing",
        CancelReason::Parent => "its creator stopping",
        _ => "a stop",
    }
}

/// Where a child that is still working is: for a check-in and for
/// `agent_inspect`.
pub(crate) fn digest(
    id: &str,
    status: &orrery_proto::AgentStatus,
    watch: &Watch,
    stall_after: Duration,
    look: &Look,
) -> AgentOutcome {
    use orrery_proto::AgentStatus;
    let secs = |t: Option<Instant>| t.map(|t| t.elapsed().as_secs());
    let (outcome, why, since) = match status {
        AgentStatus::Waiting { on, why } => (
            OutcomeKind::Blocked,
            format!("waiting on {} ({why})", on.join(", ")),
            secs(watch.waiting_since.or(watch.started)),
        ),
        _ => {
            let doing = match &look.current {
                Some(step) => format!("calling {}", step_words(step)),
                None => "thinking".to_owned(),
            };
            let busy_for = watch.started.map(|t| t.elapsed());
            let kind = if busy_for.is_some_and(|d| d >= stall_after) {
                OutcomeKind::Stalled
            } else {
                OutcomeKind::Running
            };
            (kind, doing, busy_for.map(|d| d.as_secs()))
        }
    };
    AgentOutcome {
        agent: id.to_owned(),
        outcome,
        report: None,
        why: Some(why),
        found_so_far: look.found(),
        steps: Some(look.steps_line()),
        since_secs: since,
        processes: Vec::new(),
        note: watch.note.clone(),
        next: None,
    }
}

/// What `agent_inspect` answers (decision 0030 §2).
#[derive(Clone, Debug, Serialize)]
pub struct Inspection {
    /// Whose.
    pub agent: String,
    /// Its creator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Its status word: busy, waiting, idle, parked, stopped.
    pub state: String,
    /// Where it is, or how it ended.
    pub outcome: AgentOutcome,
    /// The tool call in flight.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    /// Its last few tool calls, oldest first.
    pub last_steps: Vec<String>,
    /// Model passes so far.
    pub turns: u32,
    /// What it cost so far.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<String>,
    /// Its thread, when asked for with `detail: "thread"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
}

/// An agent's own thread, one line per block: what `detail: "thread"` adds.
#[must_use]
pub fn thread_of(rows: &[TurnRow]) -> String {
    let mut out = Vec::new();
    for row in rows {
        match &row.kind {
            TurnKind::User { input, .. } => out.push(format!("user: {}", cut(&input.text, 2000))),
            TurnKind::Assistant { content, .. } => {
                for b in content {
                    match b {
                        ContentBlock::Text { text } if !text.trim().is_empty() => {
                            out.push(format!("assistant: {}", cut(text.trim(), 2000)));
                        }
                        ContentBlock::ToolUse { name, input, .. } => {
                            out.push(format!("tool: {name} `{}`", main_arg(input)));
                        }
                        _ => {}
                    }
                }
            }
            TurnKind::ToolResult { outcome, .. } => {
                let shown = match outcome {
                    Outcome::Ok { value: Some(v), .. } => {
                        let s = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                        format!("ok: {}", cut(&s.replace(['\r', '\n'], " "), 200))
                    }
                    other => result_word(other),
                };
                out.push(format!("result: {shown}"));
            }
            _ => {}
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steps_line_counts_calls_and_failures_and_names_the_last() {
        let look = Look {
            turns: 16,
            tools: vec![("bash".into(), 9, 3), ("glob".into(), 2, 0)],
            steps: vec![Step {
                tool: "bash".into(),
                arg: "dir /AD".into(),
                result: "ok".into(),
            }],
            ..Look::default()
        };
        assert_eq!(
            look.steps_line(),
            "16 turns · bash ×9 (3 failed), glob ×2 · last: bash `dir /AD` → ok"
        );
    }

    #[test]
    fn a_budget_stop_says_which_budget_and_what_it_found() {
        let look = Look {
            turns: 16,
            last_message: Some("AppData is the largest so far".into()),
            ..Look::default()
        };
        let budget = Budget {
            max_turns: 16,
            ..Budget::default()
        };
        let stop = RunStop::BudgetExhausted {
            budget: BudgetKind::Turns,
            usage: Usage::default(),
            detail: None,
        };
        let o = ended(
            "dir-finder-1",
            &stop,
            None,
            &Watch::default(),
            &budget,
            &look,
        );
        assert_eq!(o.outcome, OutcomeKind::BudgetStop);
        assert_eq!(o.why.as_deref(), Some("16 turns"));
        assert_eq!(
            o.found_so_far.as_deref(),
            Some("AppData is the largest so far")
        );
        assert!(
            o.body()
                .starts_with("stopped on its budget: 16 turns\nfound so far: AppData"),
            "{}",
            o.body()
        );
    }

    /// Decision 0029: the stop says which level set the cap.
    #[test]
    fn a_budget_stop_names_the_level_that_set_the_cap() {
        let cap = crate::budget::resolve(
            orrery_ext_api::offer::SpawnCap::default(),
            orrery_ext_api::offer::SpawnCap::default(),
            orrery_ext_api::offer::SpawnCap::default(),
        );
        assert_eq!(
            with_level("16 turns".into(), BudgetKind::Turns, &cap),
            "16 turns (sub-agent default)"
        );
        assert_eq!(
            with_level("10 s of wall clock".into(), BudgetKind::WallClock, &cap),
            "10 s of wall clock"
        );
    }

    fn row(kind: TurnKind) -> TurnRow {
        TurnRow {
            id: orrery_proto::TurnId::new(),
            branch: BranchId::new(),
            seq: orrery_proto::Seq(0),
            kind,
            created_at: 0,
        }
    }

    /// One tool call and its result, as a branch records them.
    fn called(name: &str, command: &str, outcome: Outcome) -> [TurnRow; 2] {
        let call = orrery_proto::CallId::new();
        [
            row(TurnKind::Assistant {
                by: orrery_proto::Origin::Main,
                content: vec![ContentBlock::ToolUse {
                    call,
                    name: name.into(),
                    input: serde_json::json!({ "command": command }),
                }],
                usage: Usage::default(),
            }),
            row(TurnKind::ToolResult {
                call,
                r#ref: orrery_proto::ToolRef {
                    ext: orrery_proto::ExtId::new("builtin").unwrap(),
                    name: "bash".into(),
                },
                outcome,
            }),
        ]
    }

    fn said(text: &str) -> Outcome {
        Outcome::Ok {
            surface: None,
            value: Some(serde_json::Value::String(text.into())),
        }
    }

    /// Session `01a0e919` (decision 0032 §5): an agent that wrote no text
    /// but whose tool output held the answer reports that output as found
    /// so far, trimmed — not "nothing yet".
    #[test]
    fn no_message_reports_the_last_tool_outputs_trimmed() {
        let long = format!("{} Total: 3 dirs, AppData 41 GB", "x".repeat(2_000));
        let rows: Vec<TurnRow> = [
            called("builtin.bash", "echo one", said("one")),
            called("builtin.bash", "echo two", said("two")),
            called(
                "builtin.bash",
                "dir /s",
                Outcome::Failed {
                    code: "exit-1".into(),
                    message: "Access denied".into(),
                },
            ),
            called("builtin.bash", "du -sh *", said(&long)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let look = Look::from_rows(&rows);
        assert_eq!(look.last_message, None);
        assert_eq!(
            look.outputs.len(),
            OUTPUTS_KEPT,
            "only the last few: {:?}",
            look.outputs
        );
        assert!(
            look.outputs[0].starts_with("builtin.bash `echo two`: two"),
            "{:?}",
            look.outputs
        );

        let budget = Budget {
            max_turns: 10,
            ..Budget::default()
        };
        let stop = RunStop::BudgetExhausted {
            budget: BudgetKind::Turns,
            usage: Usage::default(),
            detail: None,
        };
        let o = ended("sub-1", &stop, None, &Watch::default(), &budget, &look);
        let found = o.found_so_far.clone().expect("found so far");
        assert!(!found.contains("nothing yet"), "{found}");
        assert!(
            found.contains("Access denied") && found.contains("AppData 41 GB"),
            "the head and the tail: {found}"
        );
        assert!(
            found.chars().count() <= MESSAGE_CAP,
            "trimmed: {}",
            found.chars().count()
        );
        assert!(
            !found.contains(&"x".repeat(OUTPUT_CAP)),
            "the middle is cut"
        );

        // A run that completed without a word reports the same.
        let done = RunStop::Completed {
            text: String::new(),
            usage: Usage::default(),
        };
        let o = ended("sub-1", &done, None, &Watch::default(), &budget, &look);
        assert!(
            o.report
                .as_deref()
                .is_some_and(|r| r.contains("AppData 41 GB")),
            "{:?}",
            o.report
        );

        // A message still wins over tool output, and no output at all is
        // still "nothing yet".
        let spoke = Look {
            last_message: Some("AppData".into()),
            ..look.clone()
        };
        assert_eq!(spoke.found().as_deref(), Some("AppData"));
        let silent = ended(
            "sub-1",
            &stop,
            None,
            &Watch::default(),
            &budget,
            &Look::default(),
        );
        assert!(
            silent
                .found_so_far
                .is_some_and(|f| f.starts_with("nothing yet"))
        );
    }

    /// Decision 0032 §5: the report lists what the agent left running, with
    /// its id and log, so the producer can read or stop it.
    #[test]
    fn a_report_lists_the_processes_left_running() {
        let stop = RunStop::BudgetExhausted {
            budget: BudgetKind::Turns,
            usage: Usage::default(),
            detail: None,
        };
        let mut o = ended(
            "sub-1",
            &stop,
            None,
            &Watch::default(),
            &Budget::default(),
            &Look::default(),
        );
        assert!(!o.body().contains("still running"), "none, no line");
        assert!(
            serde_json::to_value(&o).unwrap().get("processes").is_none(),
            "none, no field"
        );
        o.processes = vec![LeftRunning {
            id: "t3".into(),
            command: "dir /s / > sizes.txt".into(),
            log: Some("/tmp/logs/t3.log".into()),
        }];
        let body = o.body();
        assert!(body.contains("still running"), "{body}");
        assert!(
            body.contains("t3 `dir /s / > sizes.txt` · log /tmp/logs/t3.log"),
            "{body}"
        );
        assert!(
            body.contains("tasks.stop") && body.contains("builtin.read"),
            "what to do: {body}"
        );
        let v = serde_json::to_value(&o).unwrap();
        assert_eq!(v["processes"][0]["id"], "t3");
        assert_eq!(v["processes"][0]["log"], "/tmp/logs/t3.log");
    }
}
