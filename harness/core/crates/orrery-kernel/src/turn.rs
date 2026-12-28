//! One loop, ten phases, two exits.
//!
//! ```text
//! auth ──> turn.start ──> [ context.build ──> provider.before ──> stream
//!                           ──> provider.after ──> tools? ] ──> turn.end
//! ```
//!
//! # The two exits, and the second one is the kernel's
//!
//! A turn ends because the model stopped asking for tools, or because a ceiling
//! was reached. Both are [`TurnOutcome`] values. Neither is an error, because an
//! error would have to be rendered by whoever caught it and then two layers
//! would describe the same stop in two different ways.
//!
//! # The pass is appended before the next one begins
//!
//! Step 7 of §4.6, and the reason a killed harness resumes instead of
//! restarting: the assistant turn and every tool result are in the tree before
//! the loop goes round again.

use std::sync::Arc;

use futures_util::StreamExt as _;
use orrery_audit::{Audit, AuditEvent, CallOutcome};
use orrery_proto::{
    AgentScope, BranchId, Budget, BudgetKind, CallId, CancelReason, ContentBlock, ExtId, Message,
    MessageRole, Outcome, Seq, SessionId, Subject, TokenBudget, ToolRef, TurnId, Usage, UserInput,
    Verdict,
};
use orrery_provider::{
    ClearResults, CompletedToolCall, ContextOps, ModelEvent, ModelRequest, Provider, ProviderError,
    StopReason, ToolCallAccumulator,
};
use orrery_session::{BranchLease, EntryKind, NewTurn, SessionStore, TurnKind};
use orrery_tools::{CallCtx, Registry, Resolution, ToolBudget};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

use crate::budget::{PriceTable, TurnBudget};
use crate::context::{
    CompactPlan, Compacted, Compactor, ContextDraft, MemoryRecall, NoCompactor, NoMemory, Section,
    input_message, tools_section,
};
use crate::error::KernelError;
use crate::intercept::{ChainOutcome, InterceptCtx, InterceptorSet, MatchCtx, audit_stop};
use crate::lifecycle::{LifecycleCtx, LifecyclePoint, LifecycleSet};
use crate::phase::{
    ContextBuild, ContextCompact, ProviderAfter, ProviderBefore, ToolAfter, ToolBefore,
    ToolResolve, TurnEnd, TurnStart,
};
use crate::repeat::{Repeat, Repeats};
use crate::retry::RetryPolicy;
use crate::shape::{
    ContextBuilder, ContextEdit, ContextParts, ContextPass, ContextShaper, ContextView, EntryRef,
    KernelContext, apply_edits,
};
use crate::stage::{
    RemoteStage, RequestOptions, StageAt, StageBudgets, StagePoint, ToolSettled, apply_options,
    bounded,
};
use crate::top::{
    BranchContext, CompactBy, ContextEvent, ContextReport, ContextSink, KernelTop, Note, Rebuild,
    TopAsk, TopBuilder, TopReason,
};

tokio::task_local! {
    /// The model one run asks for instead of the session's: a sub-agent
    /// spawned with `model = "…"`. Scoped to that run's task.
    pub(crate) static MODEL_OVERRIDE: String;
    /// The effort one run asks for instead of the session's: a sub-agent
    /// spawned with `effort = "..."`. Scoped to that run's task.
    pub(crate) static EFFORT_OVERRIDE: String;
    /// The agent whose run this task is (decision 0008): what a narrator
    /// reads to keep a sub-agent's stream out of the main agent's message.
    pub(crate) static CURRENT_AGENT: String;
    /// A spawned agent's own system prompt (decision 0021): after the
    /// harness's own, for that agent's run only.
    pub(crate) static AGENT_SYSTEM_PROMPT: String;
    /// The branch a spawned agent's run is on: what a call made from its
    /// task names in `at` instead of the root's.
    pub(crate) static CURRENT_BRANCH: orrery_proto::BranchId;
    /// What a tool call spent on model calls of its own — a brief written
    /// for an agent it spawns (decision 0026) — charged to the turn that made
    /// the call once it returns.
    static CALL_CHARGES: Arc<Mutex<Usage>>;
    /// A compaction a tool call asked for (`context.compact`), done by the
    /// kernel once the call has settled.
    static COMPACT_REQUEST: Arc<Mutex<Option<CompactRequest>>>;
}

/// What `context.compact {upto?, focus?, instructions?}` asks for (decision
/// 0080 §5).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompactRequest {
    /// The last entry the summary stands in for. `None`, or one inside this
    /// turn: everything before this turn.
    pub upto: Option<TurnId>,
    /// What the summary must keep.
    pub focus: Option<String>,
    /// Text added to the summariser's prompt for this compaction. From a
    /// person or an extension it also goes in the top, until the next
    /// checkpoint (decision 0120 §3).
    pub instructions: Option<String>,
    /// How many recent turns stay word for word.
    pub keep: Option<u32>,
    /// Who asked.
    pub by: CompactBy,
}

/// How a compaction someone asked for came out (decision 0120 §8).
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompactAnswer {
    /// It was written.
    Done {
        /// How many turns the summary stands in for.
        turns: u64,
        /// The conversation's tokens before.
        before: u64,
        /// And after.
        after: u64,
    },
    /// There is nothing older than what must stay.
    Nothing,
    /// No compactor is configured.
    Unavailable,
    /// It failed, and the history is as it was.
    Failed {
        /// Why.
        why: String,
    },
}

/// Ask for a compaction from inside a tool call: the kernel compacts the
/// branch once the call has settled, with the same compactor as at
/// overflow. `false` when no tool call is running on this task: nothing was
/// asked.
pub fn request_compaction(request: CompactRequest) -> bool {
    COMPACT_REQUEST
        .try_with(|r| *r.lock() = Some(request))
        .is_ok()
}

/// A verdict as the sync chain reads it: the rewritten payload, or the
/// outcome that settles the phase.
pub(crate) fn verdict_outcome<T>(verdict: Verdict<T>) -> (Option<T>, Option<Outcome>) {
    match verdict {
        Verdict::Rewrite(next) => (Some(next), None),
        Verdict::Deny { reason } => (None, Some(denied(reason))),
        Verdict::Handled { result } => (None, Some(result)),
        _ => (None, None),
    }
}

/// The context a pass was built to, and what a shaper changed in it.
struct Built {
    draft: ContextDraft,
    /// The edits applied to it, for the `context.edit` entry.
    applied: Vec<ContextEdit>,
    /// The entry each of `draft.messages()` came from, when one did.
    ids: Vec<Option<TurnId>>,
    /// The remote stage at `provider.before`, as the draft was built for it.
    options: Option<(Arc<dyn RemoteStage>, StageBudgets)>,
}

/// Charge `usage` to the turn whose tool call is running on this task: a
/// model call a tool made on its caller's behalf. `false` when no tool call
/// is (a person's command outside a run): nothing is charged.
pub fn charge_call(usage: &Usage) -> bool {
    CALL_CHARGES.try_with(|c| *c.lock() += *usage).is_ok()
}

/// Run `f` asking for `effort` on every model request it sends, instead of
/// the session's: a sub-agent spawned with one (decision 0075). `None` keeps
/// the session's.
pub async fn with_effort<F: std::future::Future>(effort: Option<String>, f: F) -> F::Output {
    match effort {
        Some(effort) => EFFORT_OVERRIDE.scope(effort, f).await,
        None => f.await,
    }
}

/// The system prompt this task's agent was spawned with, when it has one.
fn agent_system_prompt() -> Option<String> {
    AGENT_SYSTEM_PROMPT.try_with(Clone::clone).ok()
}

/// The agent whose run the calling task belongs to, when it is one started
/// with [`Kernel::run_as`]: `sub-1`, `reviewer-3`.
#[must_use]
pub fn current_agent() -> Option<String> {
    CURRENT_AGENT.try_with(Clone::clone).ok()
}

/// The branch the calling task's agent runs on, when it is one started with
/// [`Kernel::run_as`].
#[must_use]
pub fn current_branch() -> Option<orrery_proto::BranchId> {
    CURRENT_BRANCH.try_with(|b| *b).ok()
}

/// How close to its expiry a credential is renewed before a turn starts on it.
///
/// Five minutes: longer than any one pass streams, short enough that a token
/// is not renewed a dozen times an hour.
pub const REFRESH_SKEW_SECS: u64 = 5 * 60;

/// Now, in unix seconds — the unit [`orrery_provider::AuthState`] speaks.
fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Which pass of which turn.
///
/// Open question 3, decided: **`(TurnId, u32)`, not an opaque id.** The audit
/// wants to group by pass and a plain index sorts naturally, prints readably
/// (`…-4f2a#2`) and needs no generator. An opaque id would buy uniqueness
/// across turns, which the `TurnId` half already provides.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PassId {
    /// The turn this pass belongs to.
    pub turn: TurnId,
    /// Which pass, one-based.
    pub index: u32,
}

impl std::fmt::Display for PassId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}#{}", self.turn, self.index)
    }
}

/// What a session resolved to, for an interceptor at `session.start`.
///
/// This is the shape the kernel needs, not the whole of `orrery-config`'s
/// `ResolvedConfig`. It is here rather than borrowed from `orrery-ext-api`
/// because the kernel does not depend on the extension API and should not have
/// to.
///
/// **Deferred, and why:** nothing constructs one yet. The `session.start`
/// lifecycle point is declared in [`phase`](crate::phase) and typed against
/// this, but the kernel fires phases per *turn*, and a session-scoped fire site
/// needs a session-scoped object to hang off — which is `Harness`, in
/// `orrery-harness`, not `Kernel`. Wiring it is a facade change, not a config
/// one: the values it wants (profile, workspace, extension ids, model) are all
/// resolved and reachable today.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ResolvedManifest {
    /// The profile the session was created from.
    pub profile: String,
    /// The workspace root.
    pub workspace: String,
    /// Which extensions are loaded, by id.
    pub extensions: Vec<String>,
    /// Which model the profile binds.
    pub model: String,
}

/// What a turn was asked to do.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnInput {
    /// Which session.
    pub session: SessionId,
    /// What was submitted.
    pub input: UserInput,
    /// Who is acting, and what they may see.
    pub scope: AgentScope,
    /// Whose permissions apply.
    pub subject: Subject,
    /// Who sent the input, as its stored row says (decision 0076 §1).
    pub by: orrery_proto::Origin,
}

impl TurnInput {
    /// A turn submitted by the main agent, on a person's input.
    #[must_use]
    pub fn new(session: SessionId, input: UserInput, scope: AgentScope) -> Self {
        Self {
            session,
            input,
            scope,
            subject: Subject::Agent,
            by: orrery_proto::Origin::Person,
        }
    }

    /// The same turn, on input someone other than the person sent: an
    /// extension's `run.send` that started a run (decision 0078).
    #[must_use]
    pub fn by(mut self, by: orrery_proto::Origin) -> Self {
        self.by = by;
        self
    }

    /// A turn submitted by a named sub-agent.
    #[must_use]
    pub fn as_sub_agent(mut self) -> Self {
        self.subject = Subject::SubAgent(self.scope.agent.clone());
        self
    }
}

/// What a turn came to, for an interceptor at `turn.end`.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnSummary {
    /// Which turn.
    pub turn: TurnId,
    /// How many passes it took.
    pub passes: u32,
    /// What it cost.
    pub usage: Usage,
    /// The assistant's last word.
    pub text: String,
    /// How many tools it called.
    pub tool_calls: u32,
}

/// What one pass produced.
#[derive(Clone, Debug, PartialEq)]
pub struct PassResult {
    /// Which pass.
    pub pass: PassId,
    /// Everything the model said, accumulated.
    pub text: String,
    /// Everything it thought, when the provider exposed it.
    pub thinking: String,
    /// What it wants run.
    pub calls: Vec<CompletedToolCall>,
    /// What the pass cost.
    pub usage: Usage,
    /// Why the stream ended.
    pub stop: Option<StopReason>,
    /// How many attempts it took, retries included.
    pub attempts: u32,
    /// What the provider cleared itself: results, tokens.
    pub cleared: Option<(u64, u64)>,
    /// Calls in `calls` whose arguments did not parse, and why. Each gets a
    /// failed result instead of running, so the model sends it again.
    pub broken: Vec<(CallId, String)>,
}

impl PassResult {
    /// The assistant turn this pass appends.
    #[must_use]
    pub fn content(&self) -> Vec<ContentBlock> {
        let mut content = Vec::new();
        if !self.thinking.is_empty() {
            content.push(ContentBlock::Thinking {
                text: self.thinking.clone(),
            });
        }
        if !self.text.is_empty() {
            content.push(ContentBlock::Text {
                text: self.text.clone(),
            });
        }
        for call in &self.calls {
            content.push(ContentBlock::ToolUse {
                call: call.call,
                name: call.name.clone(),
                input: call.input.clone(),
            });
        }
        content
    }
}

/// A name the model emitted, before it is a tool.
///
/// The kernel's, not [`orrery_policy::PendingCall`]: this is what
/// `tool.resolve` may rewrite — the *name* — and the policy engine's is what a
/// rule matches. Keeping them apart is what lets the kernel not depend on the
/// policy crate at all.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingCall {
    /// The call.
    pub call: CallId,
    /// The name as the model wrote it.
    pub name: String,
    /// The arguments as the model wrote them.
    pub input: serde_json::Value,
}

/// A resolved call, before the policy check.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolInput {
    /// The call.
    pub call: CallId,
    /// Which tool it resolved to.
    pub r#ref: ToolRef,
    /// The arguments, which an interceptor may still rewrite.
    pub input: serde_json::Value,
}

/// How a turn came out.
///
/// Four of the five are ordinary endings. None of them is an `Err`.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum TurnOutcome {
    /// The model stopped asking for tools.
    Completed {
        /// Which turn.
        turn: TurnId,
        /// What it cost.
        usage: Usage,
        /// The assistant's last word.
        text: String,
    },
    /// A ceiling was reached.
    StoppedByBudget {
        /// Which turn.
        turn: TurnId,
        /// Which ceiling.
        kind: BudgetKind,
        /// What it cost before it stopped.
        usage: Usage,
        /// When the context did not fit: what fills the window.
        detail: Option<String>,
    },
    /// Somebody, or something, stopped it.
    Cancelled {
        /// Which turn.
        turn: TurnId,
        /// Why.
        reason: CancelReason,
        /// What it cost before it stopped.
        usage: Usage,
    },
    /// The provider needs a credential it has not got.
    ///
    /// Returned **before any context is built and before anything is
    /// appended**: a login prompt belongs at the start of a turn, not stalled
    /// halfway through one.
    NeedsLogin {
        /// What to tell the person.
        reason: String,
    },
    /// The provider could not be made to answer.
    ///
    /// Retry exhaustion lands here, and so does a terminal provider error. A
    /// value rather than an `Err` for the same reason as everything else: the
    /// partial turn is already in the tree and the client renders one shape.
    Failed {
        /// Which turn.
        turn: TurnId,
        /// A stable, machine-readable code.
        code: String,
        /// What went wrong, in words.
        message: String,
        /// What it cost before it failed.
        usage: Usage,
    },
}

impl TurnOutcome {
    /// What the turn cost, whatever it came to.
    #[must_use]
    pub fn usage(&self) -> Usage {
        match self {
            TurnOutcome::Completed { usage, .. }
            | TurnOutcome::StoppedByBudget { usage, .. }
            | TurnOutcome::Cancelled { usage, .. }
            | TurnOutcome::Failed { usage, .. } => *usage,
            TurnOutcome::NeedsLogin { .. } => Usage::default(),
        }
    }
}

/// One cancellation tree per turn: a token per pass, a token per call, and one
/// place that remembers *why*.
///
/// The reason matters because a client renders "you stopped it" and "it ran out
/// of money" differently, and by the time the loop unwinds, a bare
/// [`CancellationToken`] can no longer tell them apart.
#[derive(Clone, Debug)]
pub struct TurnCancel {
    token: CancellationToken,
    reason: Arc<Mutex<Option<CancelReason>>>,
}

impl TurnCancel {
    /// A tree rooted at the token the caller holds.
    #[must_use]
    pub fn new(token: CancellationToken) -> Self {
        Self {
            token,
            reason: Arc::new(Mutex::new(None)),
        }
    }

    /// A child token that dies with its parent and shares its reason.
    #[must_use]
    pub fn child(&self) -> Self {
        Self {
            token: self.token.child_token(),
            reason: Arc::clone(&self.reason),
        }
    }

    /// Stop, and say why.
    pub fn cancel(&self, reason: CancelReason) {
        self.reason.lock().get_or_insert(reason);
        self.token.cancel();
    }

    /// The token itself, for whatever wants to `select!` on it.
    #[must_use]
    pub fn token(&self) -> &CancellationToken {
        &self.token
    }

    /// Whether this has been stopped.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    /// Why it stopped.
    ///
    /// [`CancelReason::User`] when nothing said otherwise, because the only way
    /// to cancel a turn without going through [`TurnCancel::cancel`] is for
    /// whoever holds the root token to fire it.
    #[must_use]
    pub fn reason(&self) -> CancelReason {
        self.reason.lock().unwrap_or(CancelReason::User)
    }
}

/// Somewhere to say "this call is over, take back what it was given".
///
/// A typed hole so the kernel does not depend on `orrery-policy`: the harness
/// wires it to the [`TokenLedger`](orrery_policy::TokenLedger) the broker
/// redeems against, and a cancelled tool's next broker call then fails
/// `Revoked` rather than succeeding on a grant nobody wants any more.
pub trait CallRevoker: Send + Sync {
    /// Revoke everything minted for this call.
    fn revoke(&self, call: CallId);
}

/// The revoker of a kernel that has not been given one.
#[derive(Copy, Clone, Debug, Default)]
pub struct NoRevoker;

impl CallRevoker for NoRevoker {
    fn revoke(&self, _call: CallId) {}
}

/// Everything the loop needs that is not a subsystem.
#[derive(Clone, Debug)]
pub struct KernelConfig {
    /// The model id, in the provider's own vocabulary.
    pub model: String,
    /// Section 1 of the system prompt.
    pub system_prompt: String,
    /// Section 2: the role binding, when there is one.
    pub agent_prompt: Option<String>,
    /// Section 4: the active skills, already rendered.
    pub skills: Vec<String>,
    /// What a turn may spend.
    pub budget: Budget,
    /// What one tool call may spend.
    pub tool_budget: ToolBudget,
    /// The output ceiling for one pass.
    pub max_output_tokens: u64,
    /// Sampling temperature, when the caller wants one.
    pub temperature: Option<f32>,
    /// Stop sequences.
    pub stop: Vec<String>,
    /// How hard the model is asked to think, from an agent definition's
    /// `effort`; carried on every request this kernel's runs send.
    pub effort: Option<String>,
    /// How hard to try when the provider says "later".
    pub retry: RetryPolicy,
    /// How many times to compact before giving up.
    ///
    /// Open question 2, decided: **2**. One is not enough — the first attempt
    /// summarises the oldest half and a turn whose *recent* history is what
    /// overflows still will not fit. Three has never helped in practice: if two
    /// summaries have not made room, what does not fit is the newest turn plus
    /// the prompt, and a third pass over the same material costs another model
    /// call to discover that again. Stopping with `Tokens` is the honest
    /// answer, and it is a value the client can act on.
    pub compaction_attempts: u32,
    /// What to keep free under the context window for the model's own output.
    /// `None`: the model's output limit, so a request can ask for all of it.
    pub context_reserve_tokens: Option<u64>,
    /// What a model's tokens cost. Empty until plan 10.
    pub prices: PriceTable,
    /// `[windows."<model>"] tokens`, as `(model or prefix*, tokens)`
    /// (decision 0070). The kernel does not read it: the harness folds it
    /// into the [`WindowOf`] it gives [`Kernel::set_windows`].
    pub windows: Vec<(String, u64)>,
    /// `compaction.at`: compact when the prompt passes this share of the
    /// window (decision 0120 §2).
    pub compaction_at: f64,
    /// `tools.clearAt`: clear old results when the prompt passes this share of
    /// the window. `1` turns it off (decision 0119 §2).
    pub clear_at: f64,
    /// `tools.outputShare`: one result's cap, as a share of the window.
    pub output_share: f64,
    /// `tools.outputMaxTokens`: one result's cap, in tokens.
    pub output_max_tokens: u64,
    /// Where a call's whole output is kept, one folder per session.
    pub output_dir: Option<std::path::PathBuf>,
    /// `tools.repeatLimit`: end the run after this many rounds in a row of the
    /// same calls with the same results. `0` is off, and the default here;
    /// configuration's is 5 (decision 0201 §4).
    pub repeat_limit: u32,
    /// The extensions whose tools wait for something: a round that calls one
    /// is never counted as a repeat.
    pub waiting: Vec<String>,
}

/// The latest results that stay when old ones are cleared (decision 0119 §2).
pub const CLEAR_KEEP: usize = 5;
/// A clear frees at least this share of the window, or does not happen, so the
/// cache rewrite is worth it (decision 0119 §2).
pub const CLEAR_AT_LEAST: f64 = 0.10;

/// A model's context window, in tokens, when something names it (decision
/// 0070). `None` falls back to the provider's
/// [`max_context`](orrery_provider::Capabilities::max_context).
pub type WindowOf = Arc<dyn Fn(&str) -> Option<u64> + Send + Sync>;

/// How long one tool call may run when nothing says otherwise: 300 s
/// (decision 0032 §3; was 30 s).
pub const DEFAULT_TOOL_TIMEOUT_MS: u64 = 300_000;

impl Default for KernelConfig {
    fn default() -> Self {
        Self {
            model: "fixture".to_owned(),
            system_prompt: "You are Orrery, a coding harness.".to_owned(),
            agent_prompt: None,
            skills: Vec::new(),
            // The main agent has no cap unless one is set (decision 0029
            // §1): the person (Esc), the provider's limits or a configured
            // `[budget]` / `--max-turns` / `--budget` bound it. A sub-agent's
            // cap is resolved on the spawn path (`orrery_agents::budget`).
            budget: Budget::default(),
            // One tool call waits 5 minutes (decision 0032 §3); the model may
            // pass `timeout_ms` to shorten or lengthen it, `[budget]
            // toolTimeoutMs` sets it, and Esc stops any call at once.
            tool_budget: ToolBudget::new(DEFAULT_TOOL_TIMEOUT_MS, 1 << 20),
            max_output_tokens: 4_096,
            temperature: None,
            stop: Vec::new(),
            effort: None,
            retry: RetryPolicy::default(),
            compaction_attempts: 2,
            context_reserve_tokens: None,
            prices: PriceTable::empty(),
            windows: Vec::new(),
            compaction_at: 0.95,
            clear_at: 0.70,
            output_share: 0.10,
            output_max_tokens: 20_000,
            output_dir: None,
            repeat_limit: 0,
            waiting: Vec::new(),
        }
    }
}

/// The loop, and everything it runs against.
///
/// **Not generic** over [`Provider`] or [`SessionStore`]: both are `Arc<dyn>`.
/// A kernel generic over its provider would be a different type per provider,
/// and every crate holding one would become generic too — for no benefit, since
/// the call is a network round trip either way.
pub struct Kernel {
    /// A compaction an extension asked for, run before the next pass.
    queued_compact: Mutex<Option<CompactRequest>>,
    store: Arc<dyn SessionStore>,
    provider: Arc<dyn Provider>,
    /// The tools a call resolves against. Swapped whole by
    /// [`Kernel::set_registry`] when the extension set changes (harness
    /// decision 0060 §5); each call reads it once.
    registry: parking_lot::RwLock<Arc<Registry>>,
    interceptors: Arc<InterceptorSet>,
    lifecycle: Arc<LifecycleSet>,
    compactor: Arc<dyn Compactor>,
    /// Assembles each pass (decision 0080 §1).
    context_builder: Arc<dyn ContextBuilder>,
    /// Whether `context_builder` is [`KernelContext`], which passes the history through untouched.
    own_builder: bool,
    /// Shapes history by edits, under a deadline; none by default.
    shaper: parking_lot::RwLock<Option<(Arc<dyn ContextShaper>, std::time::Duration)>>,
    /// Interceptors from processes (decision 0081); none by default.
    stage: parking_lot::RwLock<Option<(Arc<dyn RemoteStage>, StageBudgets)>>,
    /// The last entry the shaper was shown, per branch.
    shown: Mutex<std::collections::HashMap<BranchId, TurnId>>,
    /// Who decides the next task when one ends (decision 0009 q3).
    driver: parking_lot::RwLock<Option<Arc<dyn crate::run::Driver>>>,
    memory: Arc<dyn MemoryRecall>,
    revoker: Arc<dyn CallRevoker>,
    audit: Audit,
    config: KernelConfig,
    /// The model a turn asks for. Starts as `config.model`; see
    /// [`Kernel::set_model`].
    model: parking_lot::RwLock<String>,
    /// What tokens cost: the provider in use's price sheet with
    /// configuration over it (decision 0019). Starts as `config.prices`; see
    /// [`Kernel::set_prices`].
    prices: parking_lot::RwLock<PriceTable>,
    /// Each model's window; see [`Kernel::set_windows`].
    windows: parking_lot::RwLock<Option<WindowOf>>,
    /// Each model's output ceiling; see [`Kernel::set_output_limits`].
    outputs: parking_lot::RwLock<Option<WindowOf>>,
    /// The rendered skills section. Starts as `config.skills`; see
    /// [`Kernel::set_skills`].
    skills: parking_lot::RwLock<Vec<String>>,
    /// How many earlier turns the last context left out to fit the window.
    /// See [`Kernel::take_elided`].
    elided: std::sync::atomic::AtomicUsize,
    /// Orrery's default top ([`crate::top`]).
    top_default: Arc<dyn TopBuilder>,
    /// A person's override, under a deadline: `context = "<name>"`.
    top_override: parking_lot::RwLock<Option<(Arc<dyn TopBuilder>, std::time::Duration)>>,
    /// The top, what is loaded and what was cleared, per branch.
    contexts: Mutex<std::collections::HashMap<BranchId, BranchContext>>,
    /// Who hears what happened to the context.
    context_sink: parking_lot::RwLock<Option<ContextSink>>,
}

impl std::fmt::Debug for Kernel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kernel")
            .field("provider", &self.provider.id())
            .field("model", &*self.model.read())
            .field("tools", &self.registry.read().len())
            .field("interceptors", &self.interceptors)
            .finish_non_exhaustive()
    }
}

impl Kernel {
    /// A kernel over a store, a provider and a tool registry.
    #[must_use]
    pub fn new(
        store: Arc<dyn SessionStore>,
        provider: Arc<dyn Provider>,
        registry: Arc<Registry>,
        config: KernelConfig,
    ) -> Self {
        Self {
            store,
            provider,
            registry: parking_lot::RwLock::new(registry),
            interceptors: Arc::new(InterceptorSet::new()),
            lifecycle: Arc::new(LifecycleSet::new()),
            compactor: Arc::new(NoCompactor),
            context_builder: Arc::new(KernelContext),
            own_builder: true,
            shaper: parking_lot::RwLock::new(None),
            stage: parking_lot::RwLock::new(None),
            shown: Mutex::new(std::collections::HashMap::new()),
            driver: parking_lot::RwLock::new(None),
            memory: Arc::new(NoMemory),
            revoker: Arc::new(NoRevoker),
            audit: orrery_audit::null(),
            model: parking_lot::RwLock::new(config.model.clone()),
            prices: parking_lot::RwLock::new(config.prices.clone()),
            windows: parking_lot::RwLock::new(None),
            outputs: parking_lot::RwLock::new(None),
            skills: parking_lot::RwLock::new(config.skills.clone()),
            elided: std::sync::atomic::AtomicUsize::new(0),
            top_default: Arc::new(KernelTop),
            top_override: parking_lot::RwLock::new(None),
            contexts: Mutex::new(std::collections::HashMap::new()),
            queued_compact: Mutex::new(None),
            context_sink: parking_lot::RwLock::new(None),
            config,
        }
    }

    /// Use this interceptor set.
    #[must_use]
    pub fn with_interceptors(mut self, set: Arc<InterceptorSet>) -> Self {
        self.interceptors = set;
        self
    }

    /// Use these lifecycle handlers.
    #[must_use]
    pub fn with_lifecycle(mut self, set: Arc<LifecycleSet>) -> Self {
        self.lifecycle = set;
        self
    }

    /// Use this loop driver from the next task on; `None` goes back to the
    /// default, which adds nothing.
    pub fn set_driver(&self, driver: Option<Arc<dyn crate::run::Driver>>) {
        *self.driver.write() = driver;
    }

    /// The loop driver in force, if any.
    #[must_use]
    pub fn driver(&self) -> Option<Arc<dyn crate::run::Driver>> {
        self.driver.read().clone()
    }

    /// Compact with this, when the context does not fit.
    #[must_use]
    pub fn with_compactor(mut self, compactor: Arc<dyn Compactor>) -> Self {
        self.compactor = compactor;
        self
    }

    /// Whether a compactor is configured: what offers `context.compact`.
    #[must_use]
    pub fn can_compact(&self) -> bool {
        self.compactor.can_compact()
    }

    /// Assemble each pass with this instead of [`KernelContext`].
    #[must_use]
    pub fn with_context_builder(mut self, builder: Arc<dyn ContextBuilder>) -> Self {
        self.context_builder = builder;
        self.own_builder = false;
        self
    }

    /// Answer the top with this: Orrery's default, behind the seam an override
    /// uses.
    #[must_use]
    pub fn with_top_builder(mut self, builder: Arc<dyn TopBuilder>) -> Self {
        self.top_default = builder;
        self
    }

    /// Ask this after the default, with `deadline` to answer; `None` for none
    /// (`context = "<name>"`, decision 0115 §5).
    pub fn set_top_override(&self, builder: Option<(Arc<dyn TopBuilder>, std::time::Duration)>) {
        *self.top_override.write() = builder;
    }

    /// Tell this what happens to the context: a compaction, a clear, a cap.
    pub fn set_context_sink(&self, sink: Option<ContextSink>) {
        *self.context_sink.write() = sink;
    }

    fn say(&self, event: ContextEvent) {
        if let Some(sink) = self.context_sink.read().as_ref() {
            sink(event);
        }
    }

    /// Shape each pass's history with this, which has `deadline` to answer
    /// (no answer is no edits), from the next pass on; `None` for none.
    pub fn set_context_shaper(
        &self,
        shaper: Option<(Arc<dyn ContextShaper>, std::time::Duration)>,
    ) {
        *self.shaper.write() = shaper;
    }

    /// Await this stage after the sync chain at the five remote points, each
    /// bounded by its budget, from the next pass on; `None` for none.
    pub fn set_remote_stage(&self, stage: Option<(Arc<dyn RemoteStage>, StageBudgets)>) {
        *self.stage.write() = stage;
    }

    fn stage(&self) -> Option<(Arc<dyn RemoteStage>, StageBudgets)> {
        self.stage.read().clone()
    }

    /// Recall from this at `context.build`.
    #[must_use]
    pub fn with_memory(mut self, memory: Arc<dyn MemoryRecall>) -> Self {
        self.memory = memory;
        self
    }

    /// Take back a cancelled call's capabilities through this.
    #[must_use]
    pub fn with_revoker(mut self, revoker: Arc<dyn CallRevoker>) -> Self {
        self.revoker = revoker;
        self
    }

    /// Record what happens in this stream.
    #[must_use]
    pub fn with_audit(mut self, audit: Audit) -> Self {
        self.audit = audit;
        self
    }

    /// The store, for a caller that wants to read the tree back.
    #[must_use]
    pub fn store(&self) -> &Arc<dyn SessionStore> {
        &self.store
    }

    /// The tool registry in force.
    #[must_use]
    pub fn registry(&self) -> Arc<Registry> {
        self.registry.read().clone()
    }

    /// Replace the tool registry, from the next call on: a call already
    /// resolved finishes on the registry it resolved in.
    pub fn set_registry(&self, registry: Arc<Registry>) {
        *self.registry.write() = registry;
    }

    /// The configuration this kernel was built with.
    ///
    /// Its `model` is the one it was built with; [`model`](Self::model) is the
    /// one the next turn asks for.
    #[must_use]
    pub fn config(&self) -> &KernelConfig {
        &self.config
    }

    /// What the provider can be shown beyond text: what
    /// [`crate::attach::resolve_input`] checks a person's files against.
    #[must_use]
    pub fn reads(&self) -> crate::attach::Reads {
        crate::attach::Reads {
            images: self.provider.capabilities().images,
        }
    }

    /// The model the next turn asks for: a sub-agent's own, when its run was
    /// started with one (decision 0010 §6), else the session's.
    #[must_use]
    pub fn model(&self) -> String {
        MODEL_OVERRIDE
            .try_with(Clone::clone)
            .unwrap_or_else(|_| self.model.read().clone())
    }

    /// How many earlier turns the last turn's context left out to fit the
    /// model's window, and reset. Zero when everything fit.
    ///
    /// Only ever non-zero when there is no compactor: the conversation carries
    /// on with its newest turns rather than stopping, and whoever drew the turn
    /// is told how much the model could not see.
    pub fn take_elided(&self) -> usize {
        self.elided.swap(0, std::sync::atomic::Ordering::SeqCst)
    }

    /// The room kept for the answer, in a window this size: the configured
    /// reserve, else the model's output limit, but never more than a quarter
    /// of the window. A 4,096-token local model with a 4,096-token reserve had
    /// no room for even a greeting.
    fn reserve_for(&self, max_context: u64) -> u64 {
        self.config
            .context_reserve_tokens
            .unwrap_or_else(|| self.output_limit(&self.model()))
            .min(max_context / 4)
    }

    /// The skills section the next turn's system prompt carries.
    #[must_use]
    pub fn skills(&self) -> Vec<String> {
        self.skills.read().clone()
    }

    /// Replace the skills section from the next turn on: a skill added in an
    /// interactive session is one the model sees on its next message.
    pub fn set_skills(&self, skills: Vec<String>) {
        *self.skills.write() = skills;
        self.refresh_top();
    }

    /// Ask for the top again at each branch's next turn boundary: a person
    /// changed what it holds, and a cache rewrite is what that costs.
    pub fn refresh_top(&self) {
        for context in self.contexts.lock().values_mut() {
            context.stale = true;
        }
    }

    /// Ask for another model from the next turn on.
    ///
    /// What `/model` in an interactive session does. The turn in flight keeps
    /// the model it started with — the request is already built — and pricing,
    /// the request and the audit record all read this, so the three cannot
    /// disagree about which model a turn ran on.
    pub fn set_model(&self, model: impl Into<String>) {
        *self.model.write() = model.into();
    }

    /// Price turns with this table from the next pass on: what a switch to
    /// another provider does (decision 0019).
    pub fn set_prices(&self, prices: PriceTable) {
        *self.prices.write() = prices;
    }

    /// The table turns are priced with.
    #[must_use]
    pub fn prices(&self) -> PriceTable {
        self.prices.read().clone()
    }

    /// Budget each pass against what this says the model in use holds
    /// (decision 0070), from the next pass on. Unset, or `None` for a model,
    /// is the provider's `max_context`.
    pub fn set_windows(&self, windows: WindowOf) {
        *self.windows.write() = Some(windows);
    }

    /// Ask each pass for at most what this says the model in use may write,
    /// from the next pass on. Unset, or `None` for a model, is
    /// `config.max_output_tokens`.
    pub fn set_output_limits(&self, outputs: WindowOf) {
        *self.outputs.write() = Some(outputs);
    }

    /// The output ceiling for `model` before the window and provider caps:
    /// what [`set_output_limits`](Self::set_output_limits) says, else
    /// `config.max_output_tokens`.
    #[must_use]
    pub fn output_limit(&self, model: &str) -> u64 {
        self.outputs
            .read()
            .as_ref()
            .and_then(|of| of(model))
            .unwrap_or(self.config.max_output_tokens)
    }

    /// The window the model in use runs in, in tokens.
    #[must_use]
    pub fn window_tokens(&self) -> u64 {
        self.window()
    }

    /// The window the model in use runs in, in tokens: what
    /// [`set_windows`](Self::set_windows) says, else the provider's
    /// `max_context`. Follows a `/model` switch.
    fn window(&self) -> u64 {
        let model = self.model();
        self.windows
            .read()
            .as_ref()
            .and_then(|of| of(&model))
            .filter(|w| *w > 0)
            .unwrap_or_else(|| self.provider.capabilities().max_context)
    }

    /// Run one turn to its end.
    ///
    /// # Errors
    ///
    /// [`KernelError`] only when the harness itself broke — the store would not
    /// answer, the registry could not carry a call. A refusal, a ceiling, a
    /// cancellation and a login prompt are all [`TurnOutcome`] values.
    pub async fn run_turn(
        &self,
        lease: BranchLease,
        input: TurnInput,
        cancel: CancellationToken,
    ) -> Result<TurnOutcome, KernelError> {
        let cancel = TurnCancel::new(cancel);
        let mut budget = TurnBudget::new(self.config.budget).priced(self.model(), self.prices());
        self.run_turn_on(&lease, input, &cancel, &mut budget, None)
            .await
    }

    /// One turn of a run, on a lease and a budget the run owns.
    ///
    /// With an inbox, input sent while the turn works is claimed at every pass
    /// boundary, and a turn that would end with input still waiting for the
    /// next step goes round again instead (decision 0008, "data decides").
    pub(crate) async fn run_turn_on(
        &self,
        lease: &BranchLease,
        input: TurnInput,
        cancel: &TurnCancel,
        budget: &mut TurnBudget,
        inbox: Option<&crate::run::Inbox>,
    ) -> Result<TurnOutcome, KernelError> {
        let turn = TurnId::new();
        let branch = lease.branch();

        // Task 9. The `provider.before` gate's auth check, hoisted to the top of
        // the turn: the answer cannot change between here and there, and asking
        // for a login *after* appending a turn and building a context means a
        // client has to unwind both.
        //
        // A refresh is a network round trip, so it races the stop: Esc during
        // it ends the turn at once, before anything was written.
        let login = tokio::select! {
            biased;
            login = self.needs_login() => login,
            () = cancel.token().cancelled() => {
                return Ok(TurnOutcome::Cancelled {
                    turn,
                    reason: cancel.reason(),
                    usage: Usage::default(),
                });
            }
        };
        if let Some(reason) = login {
            return Ok(TurnOutcome::NeedsLogin { reason });
        }

        // 1 · turn.start.
        let pass = PassId { turn, index: 0 };
        let (input, chain) = self.interceptors.run::<TurnStart>(
            &InterceptCtx {
                session: input.session,
                turn,
                pass,
                agent: &input.scope.clone(),
                budget_spent: &Usage::default(),
            },
            &MatchCtx::for_agent(input.scope.agent.clone()),
            input,
        );
        if let ChainOutcome::Denied { reason } = chain {
            return Ok(TurnOutcome::Failed {
                turn,
                code: "turn-denied".to_owned(),
                message: reason,
                usage: Usage::default(),
            });
        }

        // Where this turn begins. Compaction may summarise everything strictly
        // before it and nothing after, so a turn can never summarise away the
        // question it is answering.
        let floor = lease.next_seq();
        // The top changes here or not at all: at a turn boundary, with no
        // round in flight (decision 0115 §2.6).
        self.settle_top(lease, &input, turn).await?;
        // Memory first, and inside the floor so compaction cannot summarise it
        // away mid-turn: recalled content opens the volatile suffix (§4.3), and
        // the row is what makes that reproducible on a replay.
        self.recall_into_tree(lease, &input, pass, cancel).await?;
        self.store
            .append(
                lease,
                NewTurn::new(TurnKind::User {
                    by: input.by.clone(),
                    input: input.input.clone(),
                }),
            )
            .await?;
        let input_seq = Seq(lease.next_seq().0.saturating_sub(1));
        // What the default adds to the log as a turn starts: today's date.
        let notes = self
            .top_default
            .turn_notes(&input.scope.agent, &self.loaded_of(branch));
        self.append_notes(lease, notes).await?;

        let mut state = TurnState {
            turn,
            passes: 0,
            text: String::new(),
            tool_calls: 0,
            tail: None,
            input_seq,
            overflowed: false,
            kept: None,
            pending: None,
            clear_none: None,
            repeats: Repeats::default(),
        };

        let outcome = self
            .loop_until_done(lease, &input, budget, &mut state, floor, cancel, inbox)
            .await?;

        // turn.end: a verdict on the summary, then the handlers that may not
        // change it.
        let summary = TurnSummary {
            turn,
            passes: state.passes,
            usage: *budget.spent(),
            text: state.text.clone(),
            tool_calls: state.tool_calls,
        };
        let (_summary, _chain) = self.interceptors.run::<TurnEnd>(
            &InterceptCtx {
                session: input.session,
                turn,
                pass: PassId {
                    turn,
                    index: state.passes,
                },
                agent: &input.scope,
                budget_spent: budget.spent(),
            },
            &MatchCtx::for_agent(input.scope.agent.clone()),
            summary,
        );
        self.lifecycle
            .fire(
                LifecyclePoint::TurnEnd,
                &LifecycleCtx {
                    session: input.session,
                    branch,
                    turn: Some(turn),
                    agent: input.scope.clone(),
                    usage: *budget.spent(),
                },
            )
            .await;

        Ok(outcome)
    }

    /// Whether the provider is in a state that a turn cannot start from.
    ///
    /// # A credential that ran out is renewed before it is refused
    ///
    /// `Expired` used to refuse the turn outright, so a person holding a
    /// perfectly good refresh token was sent to sign in again every hour. The
    /// trait already says what `Expired` is for: the kernel's answer to it is
    /// [`refresh`](orrery_provider::ProviderAuth::refresh), which every
    /// implementation must make idempotent under concurrent passes. Only a
    /// refresh that does not come back signed in refuses the turn.
    ///
    /// A token with less than [`REFRESH_SKEW_SECS`] left is renewed too, so a
    /// long pass does not start on a credential that dies half-way through its
    /// stream. That refresh failing is not a refusal while the token is still
    /// good — it is tried again next turn.
    async fn needs_login(&self) -> Option<String> {
        let auth = self.provider.auth();
        match auth.state().await {
            Ok(orrery_provider::AuthState::NeedsLogin { reason }) => Some(reason),
            Ok(orrery_provider::AuthState::Expired) => match auth.refresh().await {
                Ok(
                    orrery_provider::AuthState::Ready { .. }
                    | orrery_provider::AuthState::Anonymous,
                ) => None,
                Ok(orrery_provider::AuthState::NeedsLogin { reason }) => Some(reason),
                Ok(_) => Some(format!(
                    "the credential for `{}` has expired",
                    self.provider.id()
                )),
                Err(e) => Some(format!(
                    "the credential for `{}` has expired and could not be renewed: {e}",
                    self.provider.id()
                )),
            },
            Ok(orrery_provider::AuthState::Ready {
                expires_at: Some(at),
                ..
            }) if at <= now_unix().saturating_add(REFRESH_SKEW_SECS) => {
                match auth.refresh().await {
                    Ok(orrery_provider::AuthState::NeedsLogin { reason }) if at <= now_unix() => {
                        Some(reason)
                    }
                    Ok(_) => None,
                    Err(e) => {
                        tracing::warn!(
                            target: "orrery.kernel.auth",
                            provider = self.provider.id(),
                            error = %e,
                            "could not renew a credential that is about to expire"
                        );
                        None
                    }
                }
            }
            Ok(_) => None,
            // The broker could not be reached. That is not "signed out", and
            // reporting it as one would send a person to a login flow that will
            // not help; let the pass fail with what actually happened.
            Err(e) => {
                tracing::warn!(
                    target: "orrery.kernel.auth",
                    provider = self.provider.id(),
                    error = %e,
                    "could not read the provider's auth state"
                );
                None
            }
        }
    }

    /// Steps 2 to 8, until something stops them.
    #[allow(clippy::too_many_arguments)]
    async fn loop_until_done(
        &self,
        lease: &BranchLease,
        input: &TurnInput,
        budget: &mut TurnBudget,
        state: &mut TurnState,
        floor: Seq,
        cancel: &TurnCancel,
        inbox: Option<&crate::run::Inbox>,
    ) -> Result<TurnOutcome, KernelError> {
        loop {
            if cancel.is_cancelled() {
                return Ok(TurnOutcome::Cancelled {
                    turn: state.turn,
                    reason: cancel.reason(),
                    usage: *budget.spent(),
                });
            }
            if let Some(kind) = budget.check() {
                return Ok(self.stopped(state.turn, kind, budget));
            }

            // Input sent while the turn worked lands here, at the pass
            // boundary: in the tree before the context is built, so the next
            // request sees it.
            if let Some(inbox) = inbox {
                for pending in inbox.take_next_step() {
                    state.repeats = Repeats::default();
                    self.store
                        .append(
                            lease,
                            NewTurn::new(TurnKind::User {
                                by: crate::run::origin_of(&pending.source),
                                input: pending.input,
                            }),
                        )
                        .await?;
                }
            }

            budget.begin_pass();
            state.passes = state.passes.saturating_add(1);
            let pass = PassId {
                turn: state.turn,
                index: state.passes,
            };
            let pass_cancel = cancel.child();
            // An extension's `context.compact` arrives from outside the call
            // the model is in, so it waits for the pass boundary.
            let queued = self.queued_compact.lock().take();
            if let Some(asked) = queued {
                let answer = self
                    .compact_on_request(lease, input, pass, budget, floor, asked, &pass_cancel)
                    .await?;
                tracing::debug!(target: "orrery.kernel.context", ?answer, "an extension's compaction");
            }

            // 2 · context.build, with compaction if it does not fit.
            let Built {
                draft,
                applied,
                ids,
                options,
            } = match self
                .build_context(lease, input, pass, budget, floor, &pass_cancel, state)
                .await?
            {
                Ok(built) => built,
                Err(unfit) => return Ok(self.unfit(state.turn, unfit, budget)),
            };
            // What a shaper changed is in the session before it is sent, so a
            // replay shows what the model saw (invariant 7).
            if !applied.is_empty() {
                self.record_edits(input.session, pass, &applied).await;
            }

            // 3 · provider.before.
            let pending = state.pending.take();
            let (request, rewritten) = self.request_from(draft, lease.branch(), &input.scope);
            let (mut request, chain) = self.interceptors.run::<ProviderBefore>(
                &self.ctx(input, pass, budget),
                &MatchCtx::for_agent(input.scope.agent.clone()),
                request,
            );
            let mut chain = chain;
            // The remote stage may change the request's options and nothing else.
            if !chain.is_final() {
                if let Some((stage, budgets)) = options {
                    let at = self.stage_at(input, pass, None);
                    let point = StagePoint::ProviderBefore;
                    match bounded(
                        &*stage,
                        point,
                        budgets.at(point),
                        pass_cancel.token(),
                        stage.provider_before(&at, RequestOptions::of(&request)),
                    )
                    .await
                    {
                        Verdict::Rewrite(options) => apply_options(&mut request, options, &ids),
                        Verdict::Deny { reason } => {
                            chain = ChainOutcome::Denied { reason };
                            audit_stop(
                                &self.audit,
                                point.name(),
                                &MatchCtx::for_agent(input.scope.agent.clone()),
                                &chain,
                            );
                        }
                        _ => {}
                    }
                }
            }
            if let ChainOutcome::Denied { reason } = chain {
                return Ok(TurnOutcome::Failed {
                    turn: state.turn,
                    code: "request-denied".to_owned(),
                    message: reason,
                    usage: *budget.spent(),
                });
            }

            // 4 · the stream, with retry: a kept conversation goes as a chain
            // the provider may take in parts, and comes back out of the request after.
            let pending = pending.filter(|_| request.one_turn.is_empty());
            let sent = pending.as_ref().map(|_| Arc::clone(&request.messages));
            let streamed = match &pending {
                Some(p) => {
                    let chain = orrery_session::Continuation {
                        key: p.chain.clone(),
                        base: p.base,
                    };
                    orrery_session::CONTINUATION
                        .scope(chain, self.stream_pass(request, pass, budget, &pass_cancel))
                        .await
                }
                None => self.stream_pass(request, pass, budget, &pass_cancel).await,
            };
            if let Some((p, sent)) = pending.zip(sent) {
                state.kept = orrery_provider::reclaim_messages(sent).map(|mut messages| {
                    // Put back what `request_from` rewrote for this provider.
                    for i in rewritten {
                        messages[i].role = MessageRole::System;
                    }
                    Kept {
                        messages,
                        tokens: p.tokens,
                        whole: p.whole,
                        last_seq: p.last_seq,
                        tail: p.tail,
                        chain: p.chain,
                        model: p.model,
                    }
                });
            }
            let result = match streamed {
                Ok(result) => result,
                Err(PassFailure::Cancelled { partial }) => {
                    // Billed: stopping the stream does not refund what it used.
                    self.charge(budget, &partial.usage);
                    // The partial text is still worth keeping: it is what the
                    // person saw on their screen.
                    self.append_partial(lease, &partial).await?;
                    return Ok(TurnOutcome::Cancelled {
                        turn: state.turn,
                        reason: cancel.reason(),
                        usage: *budget.spent(),
                    });
                }
                Err(PassFailure::Budget { kind, partial }) => {
                    self.append_partial(lease, &partial).await?;
                    self.charge(budget, &partial.usage);
                    return Ok(self.stopped(state.turn, kind, budget));
                }
                // The counter guessed short. The model's own count recalibrates
                // the window, and the next build compacts to fit, once a turn.
                Err(PassFailure::Provider {
                    error: ProviderError::ContextTooLong { tokens, .. },
                    usage,
                    ..
                }) if !state.overflowed => {
                    self.charge(budget, &usage);
                    state.overflowed = true;
                    self.overflowed(lease.branch(), tokens);
                    continue;
                }
                Err(PassFailure::Provider {
                    error,
                    attempts,
                    usage,
                }) => {
                    self.charge(budget, &usage);
                    self.audit.append(AuditEvent::Content {
                        action: "provider.failed".to_owned(),
                        content: orrery_audit::ContentRef::new(
                            pass.to_string(),
                            error.code().to_owned(),
                            &format!("{error} after {attempts} attempt(s)"),
                        ),
                    });
                    return Ok(TurnOutcome::Failed {
                        turn: state.turn,
                        code: error.code().to_owned(),
                        message: self
                            .config
                            .retry
                            .gave_up(self.provider.id(), attempts, &error),
                        usage: *budget.spent(),
                    });
                }
            };
            self.calibrate(
                lease.branch(),
                &result.usage,
                result.cleared.map(|(_, tokens)| tokens),
            );
            // Priced with the model this pass ran on: a sub-agent's own, when
            // it has one.
            let model = self.model();
            let micro_usd = result
                .usage
                .micro_usd
                .or_else(|| self.prices.read().micro_usd(&model, &result.usage));
            budget.charge(&orrery_proto::Usage {
                micro_usd,
                ..result.usage
            });
            self.audit.append(AuditEvent::ModelRequest {
                model,
                input_tokens: result.usage.input_tokens,
                output_tokens: result.usage.output_tokens,
                micro_usd,
            });

            // 5 · provider.after.
            let (result, chain) = self.interceptors.run::<ProviderAfter>(
                &self.ctx(input, pass, budget),
                &MatchCtx::for_agent(input.scope.agent.clone()),
                result,
            );
            if let ChainOutcome::Denied { reason } = chain {
                return Ok(TurnOutcome::Failed {
                    turn: state.turn,
                    code: "response-denied".to_owned(),
                    message: reason,
                    usage: *budget.spent(),
                });
            }

            if !result.text.is_empty() {
                state.text = result.text.clone();
            }
            if let Some((results, tokens)) = result.cleared {
                self.provider_cleared(input.session, lease.branch(), pass, results, tokens)
                    .await;
            }

            // 7 · append the pass before the next one begins.
            let content = result.content();
            if !content.is_empty() {
                self.store
                    .append(
                        lease,
                        NewTurn::new(TurnKind::Assistant {
                            by: orrery_proto::Origin::Main,
                            content,
                            usage: result.usage,
                        }),
                    )
                    .await?;
            }

            // 6 · text only ends the turn; tool calls go round again. So does
            // input that arrived for the next step while this one streamed:
            // the turn is not over while someone is still talking to it.
            if result.calls.is_empty() && inbox.is_some_and(crate::run::Inbox::has_next_step) {
                continue;
            }
            if result.calls.is_empty() {
                if let Some((code, message)) = cut_short(result.stop) {
                    return Ok(TurnOutcome::Failed {
                        turn: state.turn,
                        code: code.to_owned(),
                        message: message.to_owned(),
                        usage: *budget.spent(),
                    });
                }
                return Ok(TurnOutcome::Completed {
                    turn: state.turn,
                    usage: *budget.spent(),
                    text: state.text.clone(),
                });
            }

            for (at, call) in result.calls.iter().enumerate() {
                state.tool_calls = state.tool_calls.saturating_add(1);
                if let Some((_, why)) = result.broken.iter().find(|(c, _)| *c == call.call) {
                    self.append_result(
                        lease,
                        call.call,
                        unresolved(&call.name),
                        Outcome::Failed {
                            code: "bad-arguments".to_owned(),
                            message: format!(
                                "this call's arguments were not valid JSON ({why}), so it did not run; send the whole call again"
                            ),
                        },
                    )
                    .await?;
                    continue;
                }
                if let Some(stop) = self
                    .run_one_call(
                        lease,
                        input,
                        pass,
                        budget,
                        call,
                        cancel,
                        &pass_cancel,
                        floor,
                    )
                    .await?
                {
                    // Every call the model asked for gets a result, or the
                    // provider refuses each later request in this session.
                    let reason = match &stop {
                        TurnOutcome::Cancelled { reason, .. } => *reason,
                        _ => CancelReason::Budget,
                    };
                    for left in &result.calls[at + 1..] {
                        self.append_result(
                            lease,
                            left.call,
                            unresolved(&left.name),
                            Outcome::Cancelled { reason },
                        )
                        .await?;
                    }
                    return Ok(stop);
                }
            }
            // A folder's instructions, once every result of this round is in:
            // nothing may sit between a call and its result.
            let loaded = self.loaded_of(lease.branch());
            let failed = self
                .contexts
                .lock()
                .get_mut(&lease.branch())
                .map(|c| std::mem::take(&mut c.round_failed))
                .unwrap_or_default();
            let mut notes: Vec<Note> = result
                .calls
                .iter()
                .filter(|call| !failed.contains(&call.call))
                .flat_map(|call| {
                    self.top_default.tool_notes(
                        &input.scope.agent,
                        &self.tool_named(&call.name, &input.scope),
                        &call.input,
                        &loaded,
                    )
                })
                .collect();
            let mut stuck = None;
            if self.config.repeat_limit > 0 {
                let results = self
                    .contexts
                    .lock()
                    .get_mut(&lease.branch())
                    .map(|c| std::mem::take(&mut c.round_results))
                    .unwrap_or_default();
                match state
                    .repeats
                    .round(&result.calls, &results, self.config.repeat_limit)
                {
                    Repeat::No => {}
                    // The label is this pass's own: a label is added once.
                    Repeat::Say(text) => notes.push(Note {
                        label: format!("repeated call {pass}"),
                        text,
                    }),
                    Repeat::Stop(message) => stuck = Some(message),
                }
            }
            self.append_notes(lease, notes).await?;
            // Someone has just said something: that is what comes next.
            let spoken = inbox.is_some_and(crate::run::Inbox::has_next_step);
            if let Some(message) = stuck.filter(|_| !spoken) {
                return Ok(TurnOutcome::Failed {
                    turn: state.turn,
                    code: "repeated-call".to_owned(),
                    message,
                    usage: *budget.spent(),
                });
            }
        }
    }

    /// One tool call, start to appended.
    ///
    /// Returns `Some` when the call ended the turn — a ceiling, or a
    /// cancellation — and `None` when the loop should carry on.
    #[allow(clippy::too_many_arguments)]
    async fn run_one_call(
        &self,
        lease: &BranchLease,
        input: &TurnInput,
        pass: PassId,
        budget: &mut TurnBudget,
        call: &CompletedToolCall,
        cancel: &TurnCancel,
        pass_cancel: &TurnCancel,
        floor: Seq,
    ) -> Result<Option<TurnOutcome>, KernelError> {
        let ctx = self.ctx(input, pass, budget);
        let matching = MatchCtx::for_tool(input.scope.agent.clone(), call.name.clone());

        // tool.resolve.
        let pending = PendingCall {
            call: call.call,
            name: call.name.clone(),
            input: call.input.clone(),
        };
        let (pending, chain) = self
            .interceptors
            .run::<ToolResolve>(&ctx, &matching, pending);
        if let Some(outcome) = final_outcome(chain) {
            self.append_result(lease, call.call, unresolved(&pending.name), outcome)
                .await?;
            return Ok(None);
        }

        // The registry resolves the name. `Unknown` is a value the model can act
        // on — it wrote the name — so it settles rather than raising.
        // One registry for the whole call, resolve to dispatch.
        let registry = self.registry();
        let resolved = match registry.resolve(&pending.name, &input.scope) {
            Resolution::Ok { r#ref } => r#ref,
            Resolution::Ambiguous { chose, .. } => chose,
            Resolution::Unknown { name, did_you_mean } => {
                let message = if did_you_mean.is_empty() {
                    format!(
                        "there is no tool called `{name}` in this agent's tool set; use one you were given, or `tools.search` to find what is there"
                    )
                } else {
                    format!(
                        "there is no tool called `{name}`; did you mean {}?",
                        did_you_mean.join(", ")
                    )
                };
                // A name that reached no tool is still a **decision this
                // harness made**, and section 8 phase 3 says every decision is
                // logged. It was not: a run whose only event was a refused call
                // left the audit stream holding two `model.request` lines and
                // `orrery ledger` answering "nothing matched", so the one thing
                // that had happened was the one thing nothing recorded. The
                // turn's exit code is deliberately left alone — the model wrote
                // the name, the failure goes back to it as a value, and the next
                // pass recovers.
                self.audit.append(AuditEvent::tool_call(
                    call.call,
                    name.clone(),
                    &pending.input,
                    CallOutcome::Failed,
                ));
                self.append_result(
                    lease,
                    call.call,
                    unresolved(&name),
                    Outcome::Failed {
                        code: "no-such-tool".to_owned(),
                        message,
                    },
                )
                .await?;
                return Ok(None);
            }
            // `Resolution` is `#[non_exhaustive]`. A variant this crate has not
            // been taught about is not a licence to dispatch on a guess: the
            // call settles, and the model is told the name did not resolve.
            other => {
                // Same argument as the unknown name above: nothing was
                // dispatched, and that is a decision rather than a non-event.
                self.audit.append(AuditEvent::tool_call(
                    call.call,
                    pending.name.clone(),
                    &pending.input,
                    CallOutcome::Failed,
                ));
                self.append_result(
                    lease,
                    call.call,
                    unresolved(&pending.name),
                    Outcome::Failed {
                        code: "unresolvable".to_owned(),
                        message: format!(
                            "`{}` resolved to something this kernel does not understand ({other:?})",
                            pending.name
                        ),
                    },
                )
                .await?;
                return Ok(None);
            }
        };

        // tool.before. A `Deny` here narrows: the chain runs before the policy
        // check and nothing re-checks after it, so an interceptor can refuse
        // what policy allowed and can never allow what policy refused.
        let tool_input = ToolInput {
            call: call.call,
            r#ref: resolved.clone(),
            input: pending.input,
        };
        let (mut tool_input, chain) = self
            .interceptors
            .run::<ToolBefore>(&ctx, &matching, tool_input);
        let mut stop = final_outcome(chain);
        // Then the remote stage, still before the policy check: a rewritten
        // input is checked like any other.
        if stop.is_none() {
            if let Some((stage, budgets)) = self.stage_at_point(StagePoint::ToolBefore) {
                let point = StagePoint::ToolBefore;
                let at = self.stage_at(input, pass, Some(call.name.clone()));
                let verdict = bounded(
                    &*stage,
                    point,
                    budgets.at(point),
                    pass_cancel.token(),
                    stage.tool_before(&at, tool_input.clone()),
                )
                .await;
                let (next, outcome) = self.settle_verdict(point, &matching, verdict);
                if let Some(next) = next {
                    tool_input = next;
                }
                stop = outcome;
            }
        }
        if let Some(outcome) = stop {
            let outcome = self
                .after(
                    &ctx,
                    &matching,
                    input,
                    pass,
                    &tool_input,
                    outcome,
                    pass_cancel,
                )
                .await;
            self.append_result(lease, call.call, resolved, outcome)
                .await?;
            return Ok(None);
        }

        // A ceiling before the dispatch, not after it.
        if let Some(kind) = budget.check() {
            self.append_result(
                lease,
                call.call,
                resolved,
                Outcome::Cancelled {
                    reason: CancelReason::Budget,
                },
            )
            .await?;
            return Ok(Some(self.stopped(pass.turn, kind, budget)));
        }

        let call_cancel = pass_cancel.child();
        // Once for the call: the tool sizes its result to what the cut allows,
        // and the window can change while it runs.
        let cap = self.output_cap();
        // The call's own token rides along, so the tool is told when it is
        // stopped (decision 0005) rather than only dropped.
        let call_ctx = CallCtx::new(
            call.call,
            input.subject.clone(),
            input.scope.clone(),
            self.config.tool_budget.with_result(cap.saturating_mul(4)),
        )
        .with_cancel(call_cancel.token().clone());
        let charges = Arc::new(Mutex::new(Usage::default()));
        let compact = Arc::new(Mutex::new(None));
        let outcome = tokio::select! {
            biased;
            () = call_cancel.token().cancelled() => {
                // Take back what the call was given. An in-flight tool's next
                // broker call then fails `Revoked` instead of succeeding on a
                // grant nobody wants any more.
                self.revoker.revoke(call.call);
                Outcome::Cancelled { reason: cancel.reason() }
            }
            dispatched = COMPACT_REQUEST.scope(
                Arc::clone(&compact),
                CALL_CHARGES.scope(
                    Arc::clone(&charges),
                    registry.dispatch(&tool_input.r#ref, tool_input.input.clone(), call_ctx),
                ),
            ) => {
                dispatched?
            }
        };

        self.audit.append(AuditEvent::tool_call(
            call.call,
            tool_input.r#ref.to_string(),
            &tool_input.input,
            if outcome.is_ok() {
                CallOutcome::Ok
            } else {
                CallOutcome::Failed
            },
        ));

        let cancelled = matches!(outcome, Outcome::Cancelled { .. });
        let outcome = self
            .after(
                &ctx,
                &matching,
                input,
                pass,
                &tool_input,
                outcome,
                pass_cancel,
            )
            .await;
        // What the call spent on the model for its caller (a brief).
        let spent = *charges.lock();
        if spent != Usage::default() {
            budget.charge(&spent);
        }
        // Capped where it enters the log (decision 0119 §1).
        let outcome = self.capped(input.session, call.call, outcome, cap).await;
        self.append_result(lease, call.call, tool_input.r#ref, outcome)
            .await?;

        // `context.compact`: done now that the call which asked has settled.
        let asked = compact.lock().take();
        if let Some(asked) = asked {
            if !cancel.is_cancelled() {
                let answer = self
                    .compact_on_request(lease, input, pass, budget, floor, asked, pass_cancel)
                    .await?;
                tracing::debug!(target: "orrery.kernel.context", ?answer, "context.compact");
            }
        }

        if cancelled && cancel.is_cancelled() {
            return Ok(Some(TurnOutcome::Cancelled {
                turn: pass.turn,
                reason: cancel.reason(),
                usage: *budget.spent(),
            }));
        }
        Ok(None)
    }

    /// `tool.after`, folded into one outcome: the sync chain, then the
    /// remote stage on what it left.
    #[allow(clippy::too_many_arguments)]
    async fn after(
        &self,
        ctx: &InterceptCtx<'_>,
        m: &MatchCtx,
        input: &TurnInput,
        pass: PassId,
        tool: &ToolInput,
        outcome: Outcome,
        cancel: &TurnCancel,
    ) -> Outcome {
        let (outcome, chain) = self.interceptors.run::<ToolAfter>(ctx, m, outcome);
        let outcome = match chain {
            ChainOutcome::Denied { reason } => return denied(reason),
            ChainOutcome::Handled { result } => return result,
            _ => outcome,
        };
        let Some((stage, budgets)) = self.stage_at_point(StagePoint::ToolAfter) else {
            return outcome;
        };
        let point = StagePoint::ToolAfter;
        let at = self.stage_at(input, pass, m.tool.clone());
        let settled = ToolSettled {
            tool: tool.r#ref.clone(),
            input: tool.input.clone(),
            outcome: outcome.clone(),
        };
        let verdict = bounded(
            &*stage,
            point,
            budgets.at(point),
            cancel.token(),
            stage.tool_after(&at, settled),
        )
        .await;
        match self.settle_verdict(point, m, verdict) {
            (_, Some(stopped)) => stopped,
            (Some(next), None) => next,
            (None, None) => outcome,
        }
    }

    /// A remote verdict as the sync chain reads it, audited the same way.
    fn settle_verdict<T>(
        &self,
        point: StagePoint,
        m: &MatchCtx,
        verdict: Verdict<T>,
    ) -> (Option<T>, Option<Outcome>) {
        match &verdict {
            Verdict::Deny { reason } => audit_stop(
                &self.audit,
                point.name(),
                m,
                &ChainOutcome::Denied {
                    reason: reason.clone(),
                },
            ),
            Verdict::Handled { result } => audit_stop(
                &self.audit,
                point.name(),
                m,
                &ChainOutcome::Handled {
                    result: result.clone(),
                },
            ),
            _ => {}
        }
        verdict_outcome(verdict)
    }

    /// Assemble the context, compacting while it does not fit.
    ///
    /// `Ok(Err(detail))` is "it still does not fit and we have stopped trying",
    /// which the caller turns into a [`TurnOutcome::StoppedByBudget`] that says
    /// what fills the window.
    #[allow(clippy::too_many_arguments)]
    async fn build_context(
        &self,
        lease: &BranchLease,
        input: &TurnInput,
        pass: PassId,
        budget: &mut TurnBudget,
        floor: Seq,
        cancel: &TurnCancel,
        state: &mut TurnState,
    ) -> Result<Result<Built, String>, KernelError> {
        let capabilities = *self.provider.capabilities();
        let ops = self.provider.context_ops(&self.model());
        let branch = lease.branch();
        let max = self.window();
        let window = TokenBudget {
            max,
            reserve: self.reserve_for(max),
        };
        let counter = self.provider.counter();
        let adapter = CounterAdapter(counter.clone());
        let top = self
            .contexts
            .lock()
            .get(&branch)
            .and_then(|c| c.top.clone())
            .unwrap_or_default();

        // **Memory is not read here.** It is read once, at turn start, and
        // written to the branch as a `TurnKind::Recalled` row before the
        // question it answers — so what the model saw is content in the tree
        // rather than a query to re-run, and every later pass of this turn (and
        // every replay) gets it from `materialise` like everything else.
        // Reading it here as well would send it twice. `recalled` stays as a
        // field because a `context.build` interceptor may still fill it.
        let recalled: Vec<Message> = Vec::new();
        let mut unfit = String::new();
        // Asked once a pass: an extension may join in the middle of one, and
        // what is kept, given ids and sent has to agree.
        let options = self.stage_at_point(StagePoint::ProviderBefore);
        let edited = self.stage_at_point(StagePoint::ContextBuild).is_some();

        for attempt in 0..=self.config.compaction_attempts {
            let visible = self.registry().visible(&input.scope);
            let (tools, listed) = if capabilities.tools {
                (visible, Vec::new())
            } else {
                (Vec::new(), visible)
            };
            // The store fits the history into what the top and the tool
            // definitions leave free, rather than into the whole window: they
            // share one context, and giving the store the whole window would
            // let them overflow it between them. What was cleared no longer
            // counts, though the store still holds it.
            let freed = self.freed(branch);
            let top_tokens = counter.count_text(&top_text(&top))
                + counter.count_text(&tools_section(&listed))
                + schema_tokens(&tools, counter.as_ref());
            let for_history = TokenBudget {
                max: window.max,
                reserve: window
                    .reserve
                    .saturating_add(top_tokens)
                    .saturating_sub(freed),
            };
            // Orrery's clearing is the policy with no builder named, and the
            // provider's own where it has one (decision 0119 §3, §4).
            let shaper_named = self.shaper.read().is_some();
            let has_cleared = self.cleared_count(branch) > 0;
            // What the last full check left, still true: nothing cleared since, same window.
            let cleared_now = self.cleared_count(branch);
            let verdict = state
                .clear_none
                .take()
                .filter(|v| v.cleared == cleared_now && v.max == max);
            let clears = |estimate: u64| {
                !shaper_named
                    && !ops.server_clearing
                    && (has_cleared
                        || (self.config.clear_at < 1.0
                            && estimate as f64 > self.config.clear_at * max as f64))
            };
            // The last pass's conversation, appended to while nothing can edit
            // it and the rows since are a pure append; else read whole, once.
            let keeping = counter.is_additive()
                && self.own_builder
                && !shaper_named
                && !edited
                && options.is_none()
                && self.interceptors.len_at::<ContextBuild>() == 0
                && self.interceptors.len_at::<ProviderBefore>() == 0;
            let mut new_results = 0;
            let extended = match state.kept.take().filter(|_| keeping) {
                // Only the rows after those it stands for, read without the store keeping them.
                Some(kept) => {
                    let new = self.store.turns_after(branch, kept.last_seq).await?;
                    new_results = new
                        .iter()
                        .filter(|r| matches!(r.kind, TurnKind::ToolResult { .. }))
                        .count();
                    extend_kept(kept, &new, counter.as_ref())
                }
                None => None,
            };
            // The verdict as this pass's view would leave it: its new results counted.
            let verdict = verdict.map(|mut v| {
                v.results += new_results;
                v
            });
            // The newest message is never a candidate's neighbour in the count:
            // `clear_old_results` sees the history without it.
            let newest_result = extended
                .as_ref()
                .and_then(|(kept, _)| kept.messages.last())
                .is_some_and(is_result);
            let nothing_to_clear = verdict.as_ref().is_some_and(|v| !v.due(newest_result));
            // Kept while `materialise` would not elide and clearing would edit
            // nothing new: the count `clear_old_results` checks, made on the
            // results as they were sent.
            let extended = extended.filter(|(kept, _)| {
                kept.whole <= for_history.available()
                    && (!clears(kept.whole + top_tokens)
                        || self.config.clear_at >= 1.0
                        || nothing_to_clear
                        || {
                            let probe = self.context_builder.build(ContextParts {
                                top: top.clone(),
                                tools: tools.clone(),
                                listed: listed.clone(),
                                recalled: Vec::new(),
                                history: Vec::new(),
                                input: Message::text(MessageRole::User, ""),
                            });
                            let sent =
                                self.tokens_of(&probe, counter.as_ref(), branch, Some(kept.tokens));
                            sent as f64 <= self.config.clear_at * max as f64
                        })
            });
            let from_kept = extended.as_ref().map(|(kept, _)| kept.tokens);
            // Followed only while the view is the kept one; a full read checks again.
            if from_kept.is_some() {
                state.clear_none = verdict;
            }
            let mut materialised = match extended {
                Some((kept, base)) => {
                    // What a provider holds was rendered for that model's context ops.
                    let model = self.model();
                    let same = kept.model == model;
                    state.pending = Some(Pending {
                        tokens: kept.tokens,
                        whole: kept.whole,
                        last_seq: kept.last_seq,
                        tail: kept.tail,
                        chain: if same { kept.chain } else { new_chain(branch) },
                        model,
                        base: same.then_some(base),
                    });
                    orrery_session::Materialised {
                        messages: kept.messages,
                        tokens_estimated: kept.whole,
                        elided: Vec::new(),
                        watermark: None,
                    }
                }
                None => {
                    let rows_now = if keeping {
                        Some(self.store.turns_shared(branch).await?)
                    } else {
                        None
                    };
                    let whole = self
                        .store
                        .materialise(branch, for_history, &adapter)
                        .await?;
                    state.pending = rows_now
                        .filter(|_| whole.elided.is_empty() && !whole.messages.is_empty())
                        .map(|rows| Pending {
                            tokens: whole.tokens_estimated,
                            whole: whole.tokens_estimated,
                            last_seq: rows.last().map(|r| r.seq),
                            tail: orrery_session::Appended::of(&whole.messages),
                            chain: new_chain(branch),
                            model: self.model(),
                            base: None,
                        });
                    whole
                }
            };
            // **Elision is the compaction trigger.** `materialise` fits a
            // branch by dropping turns out of the middle of the view, which
            // costs the model the middle of its own conversation. Compacting
            // instead keeps what was said, in fewer tokens, and writes it down
            // — so a view that had to elide is not a view to send, it is a
            // signal that the history needs shrinking for good.
            let elided = !materialised.elided.is_empty();
            let clearing = clears(materialised.tokens_estimated + top_tokens);
            // The entry each message came from, read only when something needs
            // it: by default nothing does.
            let shaping = shaper_named || edited;
            // A kept conversation has its earlier clears in it already, and no new one is due.
            let clears_now = clearing && from_kept.is_none();
            let mut rows = if shaping || clears_now {
                self.store.turns_shared(branch).await?
            } else {
                Arc::default()
            };
            // The entry beside each message, only for what reads it: none by default.
            let need_ids = shaping || clears_now || options.is_some();
            let mut ids: Vec<Option<(TurnId, &'static str)>> = if shaping || clears_now {
                row_of_each(&rows, &materialised)
                    .into_iter()
                    .map(|r| r.map(|r| (r.id, r.kind.tag())))
                    .collect()
            } else if need_ids {
                vec![None; materialised.messages.len()]
            } else {
                Vec::new()
            };
            // The store counted history and input already: reused while nothing below edits them.
            let stored = from_kept.or_else(|| {
                (counter.is_additive()
                    && self.own_builder
                    && !shaping
                    && !clearing
                    && self.interceptors.len_at::<ContextBuild>() == 0
                    && !materialised.messages.is_empty())
                .then_some(materialised.tokens_estimated)
            });
            let mut history = std::mem::take(&mut materialised.messages);
            let newest = history.pop().unwrap_or_else(|| input_message(&input.input));
            // The newest input is never editable.
            ids.truncate(history.len());

            // The parts in, the draft out: the system sections, their order
            // and the cache breakpoint are the builder's (`KernelContext`).
            let mut draft = self.context_builder.build(ContextParts {
                top: top.clone(),
                tools,
                listed,
                recalled: recalled.clone(),
                history,
                input: newest,
            });
            // The tail is read once a turn and stays where it was put, so what
            // later reasoning was bound to does not move (decision 0115 §3).
            match &state.tail {
                Some(tail) => draft.tail = tail.clone(),
                None => state.tail = Some(draft.tail.clone()),
            }
            if !draft.tail.is_empty() {
                if rows.is_empty() {
                    rows = self.store.turns_shared(branch).await?;
                }
                let after = rows
                    .iter()
                    .filter(|r| {
                        r.seq > state.input_seq && !matches!(r.kind, TurnKind::Summary { .. })
                    })
                    .count();
                draft.tail_at = Some((draft.history.len() + 1).saturating_sub(after));
            }
            let system = &draft.system;
            let tools = &draft.tools;

            // What the model is actually being told, by section. This is the
            // only place that knows, and until it said so there was no way at
            // all to ask the running binary whether a discovered `SKILL.md`
            // reached a turn — which is how `KernelConfig::skills` went several
            // rounds with nothing filling it and nobody noticing.
            tracing::debug!(
                target: "orrery.kernel.context",
                sections = %system
                    .iter()
                    .map(|s| format!("{}({})", s.name, s.text.chars().count()))
                    .collect::<Vec<_>>()
                    .join(" "),
                tools = tools.len(),
                // The names, not only the count: a count of zero says the
                // model was offered nothing but not which set was emptied, and
                // an offered set nobody can read is how a policy bug that
                // silently emptied it survived a whole round.
                offered = %tools
                    .iter()
                    .map(|t| t.name.clone())
                    .collect::<Vec<_>>()
                    .join(","),
                // Extension context sections, after the log, and recalled
                // memory: otherwise nothing shows a section reached a pass.
                recalled = %draft
                    .recalled
                    .iter()
                    .chain(&draft.tail)
                    .map(crate::shape::preview)
                    .collect::<Vec<_>>()
                    .join(" | "),
                "the system prompt this pass carries"
            );

            // context.build interceptors may rewrite and may not deny; the
            // registration check in `InterceptorSet::register` is what makes
            // that true rather than hoped for.
            let (mut draft, _chain) = self.interceptors.run::<ContextBuild>(
                &self.ctx(input, pass, budget),
                &MatchCtx::for_agent(input.scope.agent.clone()),
                draft,
            );

            // Then the shaper and the remote stage, as edits to the history
            // only: after the breakpoint, never the newest input.
            let mut applied = Vec::new();
            let mut history_ids: Vec<Option<TurnId>> =
                ids.iter().map(|e| e.map(|(id, _)| id)).collect();
            let mut last_shown = None;
            if shaping && draft.history.len() == ids.len() {
                let entries: Vec<EntryRef> = ids
                    .iter()
                    .zip(&draft.history)
                    .filter_map(|(e, m)| {
                        e.map(|(id, kind)| EntryRef {
                            id,
                            kind: kind.to_owned(),
                            tokens: counter.count_messages(std::slice::from_ref(m)),
                            preview: crate::shape::preview(m),
                        })
                    })
                    .collect();
                last_shown = entries.last().map(|e| e.id);
                if !entries.is_empty() {
                    let view = ContextView {
                        entries,
                        since: self.shown.lock().get(&branch).copied(),
                        budget: window,
                    };
                    let edits = self.shape(input, pass, view, cancel).await;
                    applied = apply_edits(&mut draft, &mut history_ids, edits);
                }
            }
            let mut counted = None;
            if clears_now && draft.history.len() == history_ids.len() {
                let (fresh, tokens, left) = self
                    .clear_old_results(
                        input.session,
                        branch,
                        &mut draft,
                        &history_ids,
                        &rows,
                        floor,
                        counter.as_ref(),
                        max,
                    )
                    .await;
                applied.extend(fresh);
                counted = tokens;
                // It counted the history; the newest message, when a result, is one more.
                let newest = usize::from(is_result(&draft.input));
                state.clear_none = left.map(|(results, candidates)| ClearNone {
                    cleared: self.cleared_count(branch),
                    max,
                    results: results + newest,
                    candidates,
                });
            }

            // With nothing to compact with, a view that had to leave the oldest
            // turns out is sent — and the count is kept for whoever draws the
            // turn to say so. Stopping instead would end the conversation.
            let can_compact = self.compactor.can_compact();
            let tokens = match counted {
                Some(tokens) => tokens,
                None => self.tokens_of(&draft, counter.as_ref(), branch, stored),
            };
            let fits = tokens <= window.available();
            let whole = !elided || !can_compact;
            // Past `compaction.at`, compact before the window is full: a
            // compaction that failed this turn is not tried again in it.
            let tried = self
                .contexts
                .lock()
                .get(&branch)
                .is_some_and(|c| c.compact_failed == Some(pass.turn));
            let over = can_compact
                && attempt == 0
                && !tried
                && tokens as f64 > self.config.compaction_at * max as f64;
            if !(whole && fits && !over) {
                if can_compact
                    && attempt < self.config.compaction_attempts
                    && self
                        .compact_once(
                            lease,
                            input,
                            pass,
                            budget,
                            window,
                            floor,
                            attempt + 1,
                            !(whole && fits),
                            cancel,
                        )
                        .await?
                {
                    continue;
                }
                if !(whole && fits) {
                    unfit = what_fills(&draft, counter.as_ref(), window, tokens, &self.model());
                    break;
                }
            }
            self.elided.store(
                if can_compact {
                    0
                } else {
                    materialised.elided.len()
                },
                std::sync::atomic::Ordering::SeqCst,
            );
            if let Some(last) = last_shown {
                self.shown.lock().insert(branch, last);
            }
            // A tail that is not marked for one turn is gone from the next, which
            // edits what later reasoning was bound to.
            let tail_moves =
                !draft.tail.is_empty() && (!ops.system_messages || !ops.one_turn_reminders);
            if !applied.is_empty() || tail_moves {
                self.contexts.lock().entry(branch).or_default().edited = true;
            }
            // Kept only when what is sent is what the store renders, earlier
            // clears aside: those are in it, so it is counted as sent.
            // A clear made this pass is in `contexts` and in what is sent, as a
            // later full read would render it: one whole request, then parts.
            if shaping || !draft.tail.is_empty() || !draft.recalled.is_empty() {
                state.pending = None;
            } else if clears_now && let Some(p) = state.pending.as_mut() {
                p.tokens = draft.message_refs().fold(0u64, |n, m| {
                    n.saturating_add(counter.count_messages(std::slice::from_ref(m)))
                });
            }
            let ids = if need_ids {
                ids_beside(&draft, history_ids)
            } else {
                Vec::new()
            };
            return Ok(Ok(Built {
                draft,
                applied,
                ids,
                options,
            }));
        }
        // Out of attempts, or nothing to compact with. Stopping is the honest
        // answer: the alternative is to send a conversation with its middle
        // silently missing and let the model answer about half of it.
        Ok(Err(unfit))
    }

    /// Drop what the kernel keeps per branch (the top, what was loaded and
    /// cleared, the shaper's last entry): call when a branch's agent has ended.
    pub fn forget_branch(&self, branch: BranchId) {
        self.contexts.lock().remove(&branch);
        self.shown.lock().remove(&branch);
    }

    /// How many results are cleared on `branch`.
    fn cleared_count(&self, branch: BranchId) -> usize {
        self.contexts
            .lock()
            .get(&branch)
            .map_or(0, |c| c.cleared.len())
    }

    /// What was cleared on `branch` and no longer counts against the window.
    fn freed(&self, branch: BranchId) -> u64 {
        self.contexts
            .lock()
            .get(&branch)
            .map_or(0, |c| c.cleared_tokens + c.server_cleared_tokens)
    }

    /// What a draft takes of the window. The tool schemas travel beside the
    /// prompt and fill the same window. `stored`: the history and the input
    /// as the store counted them, by this additive counter, unedited since.
    fn tokens_of(
        &self,
        draft: &ContextDraft,
        counter: &dyn orrery_provider::TokenCounter,
        branch: BranchId,
        stored: Option<u64>,
    ) -> u64 {
        let one =
            |n: u64, m: &Message| n.saturating_add(counter.count_messages(std::slice::from_ref(m)));
        let log = match stored {
            Some(stored) => draft.recalled.iter().chain(&draft.tail).fold(stored, one),
            None if counter.is_additive() => draft.message_refs().fold(0u64, one),
            None => counter.count_messages(&draft.messages()),
        };
        let estimate = log
            .saturating_add(counter.count_text(&draft.system_text()))
            .saturating_add(schema_tokens(&draft.tools, counter));
        let mut contexts = self.contexts.lock();
        let context = contexts.entry(branch).or_default();
        context.last_estimate = estimate;
        // A counter's guess can be far from the model's own count: the last
        // response said how far, and a window must not overflow on that gap.
        // What the server cleared is in the model's count, not the counter's.
        ((estimate as f64 * context.token_ratio.max(1.0)) as u64)
            .saturating_sub(context.server_cleared_tokens)
    }

    /// The provider refused a request of `tokens`: the counter's last guess
    /// was that far short, so the window is measured with that ratio now.
    fn overflowed(&self, branch: BranchId, tokens: u64) {
        let mut contexts = self.contexts.lock();
        let context = contexts.entry(branch).or_default();
        if context.last_estimate > 0 && tokens > 0 {
            let ratio = tokens as f64 / context.last_estimate as f64;
            // A little over, so the compacted request lands under the limit.
            context.token_ratio = (ratio * 1.1).max(context.token_ratio).clamp(1.0, 8.0);
        } else {
            context.token_ratio = (context.token_ratio * 1.5).clamp(1.0, 8.0);
        }
    }

    /// The model counted the prompt, after what the server cleared from it:
    /// remember how far the counter was off.
    fn calibrate(&self, branch: BranchId, usage: &orrery_proto::Usage, cleared: Option<u64>) {
        let mut contexts = self.contexts.lock();
        let context = contexts.entry(branch).or_default();
        if context.last_estimate > 0 && usage.input_tokens > 0 {
            let whole = usage.input_tokens + cleared.unwrap_or(context.server_cleared_tokens);
            context.token_ratio = (whole as f64 / context.last_estimate as f64).clamp(1.0, 8.0);
        }
    }

    /// One compaction attempt, as the window fills. `false` means it cannot be
    /// done at all.
    #[allow(clippy::too_many_arguments)]
    async fn compact_once(
        &self,
        lease: &BranchLease,
        input: &TurnInput,
        pass: PassId,
        budget: &mut TurnBudget,
        window: TokenBudget,
        floor: Seq,
        attempt: u32,
        must: bool,
        cancel: &TurnCancel,
    ) -> Result<bool, KernelError> {
        // Everything written before this turn began. **Not** the branch's last
        // sequence number: that would summarise away the question the model has
        // not answered yet, and this turn's own tool results with it.
        let upto = Seq(floor.0.saturating_sub(1));
        if upto.0 == 0 {
            // Nothing older than this turn. What does not fit is the input
            // itself, and no amount of summarising the past will help.
            return Ok(false);
        }
        let rows = self.store.turns(lease.branch()).await?;
        // Early, there has to be something new to summarise. When the next call
        // cannot fit, a summary too long to fit is itself worth another go.
        if !must && !has_turns(&rows, upto) {
            return Ok(false);
        }
        let messages = self.whole_view(lease.branch(), &rows, upto).await?;
        let plan = CompactPlan {
            branch: lease.branch(),
            upto,
            messages,
            target: window,
            attempt,
            focus: None,
            instructions: None,
        };
        let answer = self
            .compact_with(lease, input, pass, budget, plan, CompactBy::Harness, cancel)
            .await?;
        Ok(matches!(answer, CompactAnswer::Done { .. }))
    }

    /// The whole view up to `upto`, nothing dropped to fit, so nothing it covers
    /// is left unsummarised (decision 0120 §5).
    async fn whole_view(
        &self,
        branch: BranchId,
        rows: &[orrery_session::TurnRow],
        upto: Seq,
    ) -> Result<Vec<Message>, KernelError> {
        let seen = self
            .store
            .materialise(
                branch,
                TokenBudget {
                    max: u64::MAX,
                    reserve: 0,
                },
                &CounterAdapter(self.provider.counter()),
            )
            .await?;
        let rows_of = row_of_each(rows, &seen);
        Ok(seen
            .messages
            .iter()
            .zip(&rows_of)
            .take_while(|(_, r)| r.is_none_or(|r| r.seq <= upto))
            .map(|(m, _)| m.clone())
            .collect())
    }

    /// `context.compact`, `/compact` (decisions 0080 §5, 0120 §2): the same
    /// compactor as at overflow, up to what was asked but never into this turn.
    #[allow(clippy::too_many_arguments)]
    async fn compact_on_request(
        &self,
        lease: &BranchLease,
        input: &TurnInput,
        pass: PassId,
        budget: &mut TurnBudget,
        floor: Seq,
        asked: CompactRequest,
        cancel: &TurnCancel,
    ) -> Result<CompactAnswer, KernelError> {
        if !self.compactor.can_compact() {
            return Ok(CompactAnswer::Unavailable);
        }
        let mut limit = Seq(floor.0.saturating_sub(1));
        let rows = self.store.turns(lease.branch()).await?;
        // A bare number keeps that many recent turns word for word.
        if let Some(keep) = asked.keep.filter(|k| *k > 0) {
            let mark = rows
                .iter()
                .filter_map(|r| match &r.kind {
                    TurnKind::Summary { covers, .. } => Some(covers.1),
                    _ => None,
                })
                .max();
            let starts: Vec<Seq> = rows
                .iter()
                .filter(|r| {
                    matches!(r.kind, TurnKind::User { .. })
                        && r.seq <= limit
                        && mark.is_none_or(|m| r.seq > m)
                })
                .map(|r| r.seq)
                .collect();
            let Some(start) = starts.iter().rev().nth(keep as usize - 1) else {
                return Ok(CompactAnswer::Nothing);
            };
            limit = Seq(start.0.saturating_sub(1));
        }
        let upto = asked
            .upto
            .and_then(|id| rows.iter().find(|r| r.id == id))
            .map_or(limit, |r| r.seq.min(limit));
        // Never between a call and its result: a result left after the
        // summary answers a call nobody can see, and the provider refuses.
        let upto = past_results(&rows, upto);
        if upto.0 == 0 {
            return Ok(CompactAnswer::Nothing);
        }
        if !has_turns(&rows, upto) {
            return Ok(CompactAnswer::Nothing);
        }
        let messages = self.whole_view(lease.branch(), &rows, upto).await?;
        let max = self.window();
        let window = TokenBudget {
            max,
            reserve: self.reserve_for(max),
        };
        let plan = CompactPlan {
            branch: lease.branch(),
            upto,
            messages,
            target: window,
            attempt: 1,
            focus: asked.focus,
            instructions: asked.instructions,
        };
        self.compact_with(lease, input, pass, budget, plan, asked.by, cancel)
            .await
    }

    /// Run `context.compact`'s chain and the compactor over a plan, write the
    /// summary and what follows it, and leave the top for the next boundary.
    #[allow(clippy::too_many_arguments)]
    async fn compact_with(
        &self,
        lease: &BranchLease,
        input: &TurnInput,
        pass: PassId,
        budget: &mut TurnBudget,
        plan: CompactPlan,
        by: CompactBy,
        cancel: &TurnCancel,
    ) -> Result<CompactAnswer, KernelError> {
        let attempt = plan.attempt;
        let branch = lease.branch();
        let (plan, chain) = self.interceptors.run::<ContextCompact>(
            &self.ctx(input, pass, budget),
            &MatchCtx::for_agent(input.scope.agent.clone()),
            plan,
        );
        if chain.is_final() {
            return Ok(CompactAnswer::Nothing);
        }
        let turns = plan
            .messages
            .iter()
            .filter(|m| {
                m.role == MessageRole::User
                    && !m
                        .content
                        .iter()
                        .any(|b| matches!(b, ContentBlock::ToolResult { .. }))
            })
            .count() as u64;
        self.say(ContextEvent::Compacting { by, turns });

        match self.compactor.compact(&plan, cancel.token()).await {
            Ok(Compacted {
                summary,
                usage,
                top,
            }) => {
                // Charged to the turn that triggered it, like any other model
                // call (translation #8).
                budget.charge(&usage);
                let before = self.view_tokens(branch).await?;
                // The lists of files and the skills used follow the summary,
                // as part of it: a message never goes in `system`, since it can
                // hold text from tool results (decision 0120 §6).
                let rows = self.store.turns(lease.branch()).await?;
                let mark = rows
                    .iter()
                    .filter_map(|r| match &r.kind {
                        TurnKind::Summary { covers, .. } => Some(covers.1),
                        _ => None,
                    })
                    .max();
                let used: Vec<(String, serde_json::Value)> = rows
                    .iter()
                    .filter(|r| mark.is_none_or(|m| r.seq > m))
                    .filter_map(|r| match &r.kind {
                        TurnKind::Assistant { content, .. } => Some(content),
                        _ => None,
                    })
                    .flatten()
                    .filter_map(|b| match b {
                        ContentBlock::ToolUse {
                            name, input: args, ..
                        } => Some((self.tool_named(name, &input.scope), args.clone())),
                        _ => None,
                    })
                    .collect();
                let text = match self.top_default.after_checkpoint(&input.scope.agent, &used) {
                    Some(after) => format!("{summary}\n\n{after}"),
                    None => summary.clone(),
                };
                self.store
                    .compact(
                        lease,
                        plan.upto,
                        NewTurn::new(TurnKind::Summary {
                            covers: (Seq(1), plan.upto),
                            text,
                            usage,
                        }),
                    )
                    .await?;
                let after = self.view_tokens(branch).await?;
                let said = summary.clone();
                // A prompt reaches the top only from a person or an extension:
                // a tool result must not be able to write itself into `system`
                // by asking the model to compact.
                let focus = match by {
                    CompactBy::Person | CompactBy::Extension => plan.instructions.clone(),
                    CompactBy::Model | CompactBy::Harness => None,
                };
                if let Err(e) = self
                    .store
                    .record(
                        input.session,
                        EntryKind::ContextCheckpoint {
                            branch,
                            focus: focus.clone(),
                            top: top.as_ref().and_then(|t| serde_json::to_value(t).ok()),
                        },
                    )
                    .await
                {
                    tracing::warn!(target: "orrery.kernel.context", error = %e, "a checkpoint could not be recorded");
                }
                {
                    let mut contexts = self.contexts.lock();
                    let context = contexts.entry(branch).or_default();
                    context.rebuild = Some(Rebuild {
                        focus,
                        summary: Some(summary),
                        top,
                    });
                    context.loaded.clear();
                    context.cleared.clear();
                    context.cleared_tokens = 0;
                    context.server_cleared_tokens = 0;
                    context.server_cleared_results = 0;
                    context.edited = true;
                    context.compactions += 1;
                }
                self.say(ContextEvent::Compacted {
                    by,
                    prompt: plan.instructions.clone(),
                    turns,
                    before,
                    after,
                    summary: said,
                });
                Ok(CompactAnswer::Done {
                    turns,
                    before,
                    after,
                })
            }
            Err(e) => {
                tracing::info!(
                    target: "orrery.kernel.context",
                    attempt,
                    error = %e,
                    "compaction did not happen; the history is as it was"
                );
                let why = e.to_string();
                self.contexts
                    .lock()
                    .entry(branch)
                    .or_default()
                    .compact_failed = Some(pass.turn);
                self.say(ContextEvent::CompactFailed {
                    by,
                    why: why.clone(),
                });
                Ok(CompactAnswer::Failed { why })
            }
        }
    }

    /// A name the model wrote as `ext.name`: an offered name may be the short one.
    fn tool_named(&self, name: &str, scope: &AgentScope) -> String {
        match self.registry().resolve(name, scope) {
            Resolution::Ok { r#ref } => r#ref.to_string(),
            Resolution::Ambiguous { chose, .. } => chose.to_string(),
            _ => name.to_owned(),
        }
    }

    /// The conversation's tokens on `branch`, nothing dropped.
    async fn view_tokens(&self, branch: BranchId) -> Result<u64, KernelError> {
        Ok(self
            .store
            .materialise(
                branch,
                TokenBudget {
                    max: u64::MAX,
                    reserve: 0,
                },
                &CounterAdapter(self.provider.counter()),
            )
            .await?
            .tokens_estimated)
    }

    /// A draft, as the provider takes it, with each context operation carried
    /// out the way this provider can (decision 0115 §6).
    fn request_from(
        &self,
        mut draft: ContextDraft,
        branch: BranchId,
        scope: &AgentScope,
    ) -> (ModelRequest, Vec<usize>) {
        let system = draft.system_text();
        let model = self.model();
        let ops = self.provider.context_ops(&model);
        let tail = draft.tail_indices();
        let breakpoint = draft.message_breakpoint();
        let draft_tools = std::mem::take(&mut draft.tools);
        // Moved, not cloned: the draft is not read again after this pass's request.
        let mut messages = draft.into_messages();
        // A reminder for one turn: marked where the provider can, else text.
        let one_turn: Vec<usize> = if ops.system_messages && ops.one_turn_reminders {
            tail.clone().collect()
        } else {
            Vec::new()
        };
        for i in &one_turn {
            messages[*i].role = MessageRole::System;
        }
        // An instruction in the log: marked text where a provider has no
        // `system` message. Which ones is returned, to keep the log as it was.
        let mut rewritten = Vec::new();
        if !ops.system_messages {
            for (i, message) in messages.iter_mut().enumerate() {
                if message.role == MessageRole::System {
                    message.role = MessageRole::User;
                    rewritten.push(i);
                }
            }
        }
        let (tools, deferred) = self.split_found(&draft_tools, scope, ops);
        let max = self.window();
        let output_limit = self.output_limit(&model);
        let edited = self.contexts.lock().get(&branch).is_some_and(|c| c.edited);
        let request = ModelRequest {
            model,
            system: (!system.is_empty()).then(|| Arc::from(system.as_str())),
            messages: Arc::from(messages),
            tools: Arc::from(tools),
            // Never more than the room the window keeps for it, nor than the
            // model says it can write.
            max_output_tokens: {
                let caps = self.provider.capabilities();
                output_limit
                    .min(self.reserve_for(max).max(256))
                    .min(caps.max_output)
            },
            temperature: self.config.temperature,
            stop: self.config.stop.clone(),
            cache_breakpoint: self.provider.capabilities().cache.then_some(breakpoint),
            effort: EFFORT_OVERRIDE
                .try_with(Clone::clone)
                .ok()
                .or_else(|| self.config.effort.clone()),
            one_turn,
            deferred_tools: Arc::from(deferred),
            clear_results: (ops.server_clearing && self.config.clear_at < 1.0).then(|| {
                ClearResults {
                    trigger_tokens: (self.config.clear_at * max as f64) as u64,
                    keep: CLEAR_KEEP as u32,
                    at_least_tokens: (CLEAR_AT_LEAST * max as f64) as u64,
                    // What it clears cannot be kept in a file first, so what
                    // cannot be fetched again stays (decision 0119 §2).
                    exclude: draft_tools
                        .iter()
                        .filter(|t| {
                            self.tool_named(&t.name, scope)
                                .parse::<ToolRef>()
                                .is_ok_and(|r| crate::output::keep_before_clearing(&r))
                        })
                        .map(|t| t.name.clone())
                        .collect(),
                }
            }),
            prefix_edited: edited,
        };
        (request, rewritten)
    }

    /// `tools` for a provider that loads a found tool by reference: what is
    /// searchable moves to the deferred list, so `tools` never changes. For
    /// every other provider a found tool simply is in `tools`, at one cache
    /// miss (decision 0118 §5).
    fn split_found(
        &self,
        tools: &[orrery_proto::ToolDescriptor],
        scope: &AgentScope,
        ops: ContextOps,
    ) -> (
        Vec<orrery_proto::ToolDescriptor>,
        Vec<orrery_proto::ToolDescriptor>,
    ) {
        if !ops.tool_references {
            return (tools.to_vec(), Vec::new());
        }
        let deferred = self.registry().searchable(scope);
        let kept = tools
            .iter()
            .filter(|t| !deferred.iter().any(|d| d.name == t.name))
            .cloned()
            .collect();
        (kept, deferred)
    }

    /// Write a brief (decision 0026): one model call over `branch`'s
    /// conversation — its producer's — with `prompt` as the whole system
    /// prompt and no tools, asked for a new agent whose task is `task`. The
    /// answer is the brief the agent starts from.
    ///
    /// Nothing is written to the branch. The call is priced with the model
    /// this task asks for, audited, and charged through [`charge_call`] to
    /// the tool call it runs inside, when it runs inside one. Its stream is
    /// `for_agent`'s (see [`current_agent`]), so a client never narrates the
    /// brief as the producer's own message.
    ///
    /// An empty answer or a failed call is audited as
    /// [`AuditEvent::Brief`] (decision 0034 §2): `attempt` says which try
    /// it was, with the provider's stop reason and how much of its output
    /// was thinking.
    ///
    /// # Errors
    ///
    /// Why no brief came back, in words, and what the call spent (nothing
    /// when it never answered): the store, the provider, a stop, or an empty
    /// answer.
    pub async fn write_brief(
        &self,
        branch: orrery_proto::BranchId,
        prompt: &str,
        task: &str,
        for_agent: &str,
        attempt: u32,
        cancel: CancellationToken,
    ) -> Result<(String, Usage), (String, Usage)> {
        let capabilities = *self.provider.capabilities();
        let max = self.window();
        let counter = self.provider.counter();
        let reserve = self
            .reserve_for(max)
            .saturating_add(counter.count_text(prompt))
            .saturating_add(counter.count_text(task));
        let seen = self
            .store
            .materialise(
                branch,
                TokenBudget { max, reserve },
                &CounterAdapter(counter.clone()),
            )
            .await
            .map_err(|e| {
                (
                    format!("the producer's conversation could not be read: {e}"),
                    Usage::default(),
                )
            })?;
        let mut messages = closed_calls_only(seen.messages);
        // A brief has no prefix to keep: an instruction in the log is plain text.
        for message in &mut messages {
            if message.role == MessageRole::System {
                message.role = MessageRole::User;
            }
        }
        messages.push(Message::text(
            MessageRole::User,
            format!("Write the brief for a new agent. Its task:\n\n{task}"),
        ));
        let model = self.model();
        let request = ModelRequest {
            model: model.clone(),
            system: Some(Arc::from(prompt)),
            messages: Arc::from(messages),
            tools: Arc::from(Vec::new()),
            max_output_tokens: self
                .output_limit(&model)
                .min(self.reserve_for(max).max(256))
                .min(capabilities.max_output),
            temperature: self.config.temperature,
            stop: self.config.stop.clone(),
            cache_breakpoint: None,
            effort: None,
            one_turn: Vec::new(),
            deferred_tools: Arc::from(Vec::new()),
            clear_results: None,
            prefix_edited: false,
        };
        let pass = PassId {
            turn: TurnId::new(),
            index: 1,
        };
        let budget = TurnBudget::new(self.config.budget).priced(model.clone(), self.prices());
        let result = match CURRENT_AGENT
            .scope(
                for_agent.to_owned(),
                self.stream_pass(request, pass, &budget, &TurnCancel::new(cancel)),
            )
            .await
        {
            Ok(result) => result,
            Err(PassFailure::Cancelled { partial }) => {
                return Err((
                    "stopped before the brief was written".to_owned(),
                    partial.usage,
                ));
            }
            Err(PassFailure::Budget { kind, partial }) => {
                return Err((
                    format!("a ceiling ({kind:?}) stopped the brief before it was written"),
                    partial.usage,
                ));
            }
            Err(PassFailure::Provider {
                error,
                attempts,
                usage,
            }) => {
                let why = format!("{error} (after {attempts} attempt(s))");
                self.audit.append(AuditEvent::Brief {
                    agent: for_agent.to_owned(),
                    attempt,
                    result: "failed".to_owned(),
                    why: why.clone(),
                    stop: None,
                    output_tokens: 0,
                    thinking_tokens: 0,
                    thinking_chars: 0,
                });
                return Err((why, usage));
            }
        };
        let micro_usd = result
            .usage
            .micro_usd
            .or_else(|| self.prices.read().micro_usd(&model, &result.usage));
        let usage = Usage {
            micro_usd,
            ..result.usage
        };
        self.audit.append(AuditEvent::ModelRequest {
            model,
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            micro_usd,
        });
        charge_call(&usage);
        let brief = result.text.trim().to_owned();
        if brief.is_empty() {
            // What the provider said, so why it wrote nothing can be read
            // afterwards (decision 0034 §2): billed output that was not
            // visible text was thinking.
            let stop = result
                .stop
                .and_then(|s| serde_json::to_value(s).ok())
                .and_then(|v| v.as_str().map(str::to_owned));
            let why = match &stop {
                Some(stop) => format!("the model wrote an empty brief (stop: {stop})"),
                None => "the model wrote an empty brief".to_owned(),
            };
            let visible = if result.text.is_empty() {
                0
            } else {
                counter.count_text(&result.text)
            };
            self.audit.append(AuditEvent::Brief {
                agent: for_agent.to_owned(),
                attempt,
                result: "empty".to_owned(),
                why: why.clone(),
                stop,
                output_tokens: usage.output_tokens,
                thinking_tokens: usage.output_tokens.saturating_sub(visible),
                thinking_chars: result.thinking.chars().count() as u64,
            });
            return Err((why, usage));
        }
        Ok((brief, usage))
    }

    /// One pass's stream, retried while the provider says it is worth it.
    async fn stream_pass(
        &self,
        request: ModelRequest,
        pass: PassId,
        budget: &TurnBudget,
        cancel: &TurnCancel,
    ) -> Result<PassResult, PassFailure> {
        let mut attempts = 0u32;
        // What the attempts that failed cost: a stream can report usage and
        // then break, and that is charged as much as the one that worked.
        let mut spent = Usage::default();
        loop {
            attempts += 1;
            if cancel.is_cancelled() {
                let mut partial = empty_pass(pass, attempts);
                partial.usage = spent;
                return Err(PassFailure::Cancelled {
                    partial: Box::new(partial),
                });
            }
            match self
                .one_attempt(request.clone(), pass, attempts, budget, cancel)
                .await
            {
                Ok(mut result) => {
                    result.attempts = attempts;
                    result.usage += spent;
                    return Ok(result);
                }
                Err(PassFailure::Cancelled { mut partial }) => {
                    partial.usage += spent;
                    return Err(PassFailure::Cancelled { partial });
                }
                Err(PassFailure::Budget { kind, mut partial }) => {
                    partial.usage += spent;
                    return Err(PassFailure::Budget { kind, partial });
                }
                Err(PassFailure::Provider { error, usage, .. }) => {
                    spent += usage;
                    let retryable = error.is_retryable() && self.config.retry.may_retry(attempts);
                    self.audit.append(AuditEvent::Content {
                        action: "provider.attempt".to_owned(),
                        content: orrery_audit::ContentRef::new(
                            pass.to_string(),
                            error.code().to_owned(),
                            &format!(
                                "attempt {attempts} failed: {error}{}",
                                if retryable { "; retrying" } else { "" }
                            ),
                        ),
                    });
                    if !retryable {
                        return Err(PassFailure::Provider {
                            error,
                            attempts,
                            usage: spent,
                        });
                    }
                    // The wait is charged to the turn's wall clock: it is
                    // measured from one `Instant` and sleeping does not stop it.
                    let wait = self.config.retry.backoff(attempts, &error);
                    // A wait past the longest one worth sitting out (a quota
                    // that resets in an hour) stops now and says when.
                    if self.config.retry.too_long(wait) {
                        return Err(PassFailure::Provider {
                            error,
                            attempts,
                            usage: spent,
                        });
                    }
                    if let Some(left) = budget.remaining_ms() {
                        if wait.as_millis() as u64 >= left {
                            return Err(PassFailure::Provider {
                                error,
                                attempts,
                                usage: spent,
                            });
                        }
                    }
                    tokio::select! {
                        () = tokio::time::sleep(wait) => {}
                        () = cancel.token().cancelled() => {
                            let mut partial = empty_pass(pass, attempts);
                            partial.usage = spent;
                            return Err(PassFailure::Cancelled {
                                partial: Box::new(partial),
                            });
                        }
                    }
                }
            }
        }
    }

    /// One attempt: open the stream, accumulate, stop when it does.
    async fn one_attempt(
        &self,
        request: ModelRequest,
        pass: PassId,
        attempt: u32,
        budget: &TurnBudget,
        cancel: &TurnCancel,
    ) -> Result<PassResult, PassFailure> {
        // A `<think>` block at the start of the text is reasoning, whoever
        // produced it (decision 0005).
        let mut stream = crate::think::split_inline_thinking(
            self.provider.stream(request, cancel.token().clone()),
        );
        let mut accumulator = ToolCallAccumulator::new();
        let mut result = PassResult {
            pass,
            text: String::new(),
            thinking: String::new(),
            calls: Vec::new(),
            usage: Usage::default(),
            stop: None,
            attempts: attempt,
            cleared: None,
            broken: Vec::new(),
        };
        // The wall clock bounds the pass, not only the gap between passes.
        let deadline = budget
            .remaining_ms()
            .map(|left| tokio::time::Instant::now() + std::time::Duration::from_millis(left));
        let clock = async move {
            match deadline {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(clock);
        // A spend reported over the ceiling stops the pass at the next thing
        // it streams, or after a short grace; a model whose last report
        // crosses it (usage, then done) still finishes.
        let mut over: Option<(BudgetKind, tokio::time::Instant)> = None;

        loop {
            let next = tokio::select! {
                biased;
                () = cancel.token().cancelled() => {
                    // Dropping the stream aborts the request, which is what
                    // makes cancellation stop costing money rather than stop
                    // being rendered. What was said before that is kept.
                    drop(stream);
                    return Err(PassFailure::Cancelled {
                        partial: Box::new(result),
                    });
                }
                () = &mut clock => {
                    // The provider is told to stop (an agent hears
                    // `session/cancel`), then the stream goes.
                    cancel.token().cancel();
                    drop(stream);
                    return Err(PassFailure::Budget {
                        kind: BudgetKind::WallClock,
                        partial: Box::new(result),
                    });
                }
                () = async {
                    match over {
                        Some((_, until)) => tokio::time::sleep_until(until).await,
                        None => std::future::pending().await,
                    }
                } => {
                    cancel.token().cancel();
                    drop(stream);
                    return Err(PassFailure::Budget {
                        kind: over.map_or(BudgetKind::Usd, |(kind, _)| kind),
                        partial: Box::new(result),
                    });
                }
                item = stream.next() => item,
            };
            let Some(item) = next else {
                // A stream that closes without saying why it stopped was cut:
                // half an answer is not a finished one, so it is retried.
                return Err(PassFailure::Provider {
                    error: orrery_provider::ProviderError::Connection(
                        "the stream ended before the model said it had finished".to_owned(),
                    ),
                    attempts: attempt,
                    usage: result.usage,
                });
            };
            let event = match item {
                Ok(event) => event,
                Err(error) => {
                    return Err(PassFailure::Provider {
                        error,
                        attempts: attempt,
                        usage: result.usage,
                    });
                }
            };
            if let Some(completed) = accumulator.feed(&event) {
                match completed {
                    Ok(call) => result.calls.push(call),
                    // Kept as a call, answered with a failure: dropped, a
                    // `write` cut by the output limit never happens and the
                    // turn reads as done.
                    Err(orrery_provider::AccumulateError::MalformedJson {
                        call,
                        name,
                        message,
                        ..
                    }) => {
                        result.broken.push((call, message));
                        result.calls.push(CompletedToolCall {
                            call,
                            name,
                            input: serde_json::json!({}),
                        });
                    }
                    Err(e) => {
                        // A model that emitted invalid JSON is a model that can
                        // be told so on the next pass; it is not a broken
                        // harness.
                        tracing::warn!(
                            target: "orrery.kernel.turn",
                            %pass,
                            error = %e,
                            "a tool call's arguments did not parse"
                        );
                    }
                }
            }
            if let Some((kind, _)) = over
                && !matches!(event, ModelEvent::Done { .. } | ModelEvent::Usage { .. })
            {
                cancel.token().cancel();
                drop(stream);
                return Err(PassFailure::Budget {
                    kind,
                    partial: Box::new(result),
                });
            }
            match event {
                ModelEvent::TextDelta { text } => result.text.push_str(&text),
                ModelEvent::ThinkingDelta { text } => result.thinking.push_str(&text),
                ModelEvent::Usage { usage } => {
                    result.usage += usage;
                    over = over.or_else(|| {
                        self.over_budget(budget, &result.usage)
                            .map(|kind| (kind, tokio::time::Instant::now() + OVER_BUDGET_GRACE))
                    });
                }
                ModelEvent::Cleared { tool_uses, tokens } => {
                    result.cleared = Some((tool_uses, tokens));
                }
                ModelEvent::Done { stop } => {
                    result.stop = Some(stop);
                    break;
                }
                _ => {}
            }
        }
        Ok(result)
    }

    /// Ask memory once, and write what it said into the branch.
    ///
    /// One row per contributing provider, as **resolved content** (§4.3) rather
    /// than as a pointer at a store that will move on. Nothing is written when
    /// memory had nothing to say, so a session with no memory configured has a
    /// transcript indistinguishable from one that never asked.
    async fn recall_into_tree(
        &self,
        lease: &BranchLease,
        input: &TurnInput,
        pass: PassId,
        cancel: &TurnCancel,
    ) -> Result<(), KernelError> {
        let max = self.window();
        let window = TokenBudget {
            max,
            reserve: self.reserve_for(max),
        };
        // Recall may search an index or reach a service, so it races the
        // stop. A stopped recall writes nothing; the loop that follows sees
        // the token and settles the turn `Cancelled`, not failed.
        let rows = tokio::select! {
            biased;
            rows = self.memory.recall_rows(&input.input, window) => rows,
            () = cancel.token().cancelled() => return Ok(()),
        };
        let stage = self.stage_at_point(StagePoint::MemoryRecall);
        for (provider, mut entries) in rows {
            if entries.is_empty() {
                continue;
            }
            // The remote stage may filter or redact before the row is
            // written; a denial writes no row.
            if let Some((stage, budgets)) = &stage {
                let point = StagePoint::MemoryRecall;
                let at = self.stage_at(input, pass, None);
                let verdict = bounded(
                    &**stage,
                    point,
                    budgets.at(point),
                    cancel.token(),
                    stage.memory_recall(&at, &provider, entries.clone()),
                )
                .await;
                let m = MatchCtx::for_agent(input.scope.agent.clone());
                match self.settle_verdict(point, &m, verdict) {
                    (_, Some(_)) => continue,
                    (Some(next), None) => entries = next,
                    (None, None) => {}
                }
                if entries.is_empty() {
                    continue;
                }
            }
            self.store
                .append(
                    lease,
                    NewTurn::new(TurnKind::Recalled { provider, entries }),
                )
                .await?;
        }
        Ok(())
    }

    /// Charge what a pass that did not finish spent, priced as one that did.
    fn charge(&self, budget: &mut TurnBudget, usage: &Usage) {
        if *usage == Usage::default() {
            return;
        }
        let micro_usd = usage
            .micro_usd
            .or_else(|| self.prices.read().micro_usd(&self.model(), usage));
        budget.charge(&Usage {
            micro_usd,
            ..*usage
        });
    }

    /// Keep whatever the model managed to say before it was stopped.
    async fn append_partial(
        &self,
        lease: &BranchLease,
        partial: &PassResult,
    ) -> Result<(), KernelError> {
        // Calls stay out: a call saved without its result makes every later
        // request one the provider refuses.
        let content: Vec<ContentBlock> = partial
            .content()
            .into_iter()
            .filter(|block| !matches!(block, ContentBlock::ToolUse { .. }))
            .collect();
        if content.is_empty() {
            return Ok(());
        }
        self.store
            .append(
                lease,
                NewTurn::new(TurnKind::Assistant {
                    by: orrery_proto::Origin::Main,
                    content,
                    usage: partial.usage,
                }),
            )
            .await?;
        Ok(())
    }

    /// Append one settled call.
    async fn append_result(
        &self,
        lease: &BranchLease,
        call: CallId,
        r#ref: ToolRef,
        outcome: Outcome,
    ) -> Result<(), KernelError> {
        if !outcome.is_ok() {
            // The round's notes skip failed calls; kept here so it need not reload the branch.
            self.contexts
                .lock()
                .entry(lease.branch())
                .or_default()
                .round_failed
                .insert(call);
        }
        if self.config.repeat_limit > 0 {
            let waits = self.config.waiting.iter().any(|e| e == r#ref.ext.as_str());
            let read = crate::repeat::Result::of(call, &outcome, waits);
            self.contexts
                .lock()
                .entry(lease.branch())
                .or_default()
                .round_results
                .insert(call, read);
        }
        self.store
            .append(
                lease,
                NewTurn::new(TurnKind::ToolResult {
                    call,
                    r#ref,
                    outcome,
                }),
            )
            .await?;
        Ok(())
    }

    /// The remote stage, when one covers `point`.
    fn stage_at_point(&self, point: StagePoint) -> Option<(Arc<dyn RemoteStage>, StageBudgets)> {
        self.stage().filter(|(stage, _)| stage.covers(point))
    }

    fn stage_at(&self, input: &TurnInput, pass: PassId, tool: Option<String>) -> StageAt {
        StageAt {
            session: input.session,
            turn: pass.turn,
            pass: pass.index,
            agent: input.scope.agent.clone(),
            tool,
        }
    }

    /// The edits this pass's history gets: the shaper's, under its deadline
    /// (no answer is none), then the remote `context.build` stage's rewrite
    /// of them.
    async fn shape(
        &self,
        input: &TurnInput,
        pass: PassId,
        view: ContextView,
        cancel: &TurnCancel,
    ) -> Vec<ContextEdit> {
        let at = self.stage_at(input, pass, None);
        let mut edits = Vec::new();
        let shaper = self.shaper.read().clone();
        if let Some((shaper, deadline)) = shaper {
            tokio::select! {
                biased;
                () = cancel.token().cancelled() => return Vec::new(),
                answer = tokio::time::timeout(deadline, shaper.shape(&at, &view)) => match answer {
                    Ok(answer) => edits = answer,
                    Err(_) => tracing::warn!(
                        target: "orrery.kernel.context",
                        %pass,
                        deadline_ms = deadline.as_millis() as u64,
                        "the context shaper did not answer in time; the pass is sent unedited"
                    ),
                },
            }
        }
        if let Some((stage, budgets)) = self.stage_at_point(StagePoint::ContextBuild) {
            let point = StagePoint::ContextBuild;
            let payload = ContextPass {
                view,
                edits: edits.clone(),
            };
            // Rewrite only, as the sync chain: a denial means nothing here.
            if let Verdict::Rewrite(next) = bounded(
                &*stage,
                point,
                budgets.at(point),
                cancel.token(),
                stage.context_build(&at, payload),
            )
            .await
            {
                edits = next;
            }
        }
        edits
    }

    /// Write a pass's applied edits as a `context.edit` entry. A store
    /// without the entry log still runs; the log line says what was lost.
    async fn record_edits(&self, session: SessionId, pass: PassId, applied: &[ContextEdit]) {
        let edits = serde_json::to_value(applied).unwrap_or_default();
        if let Err(e) = self
            .store
            .record(
                session,
                EntryKind::ContextEdit {
                    turn: pass.turn,
                    pass: pass.index,
                    edits,
                },
            )
            .await
        {
            tracing::warn!(
                target: "orrery.kernel.context",
                %pass,
                error = %e,
                "a pass's context edits could not be recorded"
            );
        }
    }

    fn ctx<'a>(
        &self,
        input: &'a TurnInput,
        pass: PassId,
        budget: &'a TurnBudget,
    ) -> InterceptCtx<'a> {
        InterceptCtx {
            session: input.session,
            turn: pass.turn,
            pass,
            agent: &input.scope,
            budget_spent: budget.spent(),
        }
    }

    /// Whether the turn's spend so far and this pass's reach a ceiling:
    /// tokens, or money once the pass is priced; the turn's own, or one it
    /// shares with the agents above it.
    fn over_budget(&self, budget: &TurnBudget, pass: &Usage) -> Option<BudgetKind> {
        let (limit, spent) = (budget.limit(), budget.spent());
        if limit.max_tokens > 0 && spent.total_tokens() + pass.total_tokens() >= limit.max_tokens {
            return Some(BudgetKind::Tokens);
        }
        let priced = pass
            .micro_usd
            .or_else(|| self.prices.read().micro_usd(&self.model(), pass));
        match (limit.max_micro_usd, priced) {
            (Some(cap), Some(priced))
                if cap > 0 && spent.micro_usd.unwrap_or(0) + priced >= cap =>
            {
                Some(BudgetKind::Usd)
            }
            _ => budget.shared_reached(&Usage {
                micro_usd: priced,
                ..*pass
            }),
        }
    }

    fn stopped(&self, turn: TurnId, kind: BudgetKind, budget: &TurnBudget) -> TurnOutcome {
        tracing::info!(
            target: "orrery.kernel.budget",
            %turn,
            ?kind,
            turns = budget.turns(),
            "a ceiling stopped the turn"
        );
        TurnOutcome::StoppedByBudget {
            turn,
            kind,
            usage: *budget.spent(),
            detail: None,
        }
    }

    /// The context did not fit: a stop that says what fills the window.
    fn unfit(&self, turn: TurnId, detail: String, budget: &TurnBudget) -> TurnOutcome {
        tracing::info!(target: "orrery.kernel.context", %turn, %detail, "the context does not fit");
        TurnOutcome::StoppedByBudget {
            turn,
            kind: BudgetKind::Tokens,
            usage: *budget.spent(),
            detail: Some(detail),
        }
    }

    /// What was appended on this branch since the last checkpoint.
    fn loaded_of(&self, branch: BranchId) -> std::collections::HashSet<String> {
        self.contexts
            .lock()
            .get(&branch)
            .map(|c| c.loaded.clone())
            .unwrap_or_default()
    }

    /// Add notes to the log, each label once per checkpoint.
    async fn append_notes(&self, lease: &BranchLease, notes: Vec<Note>) -> Result<(), KernelError> {
        for note in notes {
            let fresh = self
                .contexts
                .lock()
                .entry(lease.branch())
                .or_default()
                .loaded
                .insert(note.label.clone());
            if fresh {
                self.store
                    .append(
                        lease,
                        NewTurn::new(TurnKind::Instruction {
                            label: note.label,
                            text: note.text,
                        }),
                    )
                    .await?;
            }
        }
        Ok(())
    }

    /// Read back what a resumed branch already holds: what was appended since
    /// its last checkpoint, and which results were cleared.
    async fn seed_context(
        &self,
        session: SessionId,
        agent: &str,
        branch: BranchId,
    ) -> Result<(), KernelError> {
        let rows = self.store.turns(branch).await?;
        let mark = rows
            .iter()
            .filter_map(|r| match &r.kind {
                TurnKind::Summary { covers, .. } => Some(covers.1),
                _ => None,
            })
            .max();
        let compactions = rows
            .iter()
            .filter(|r| matches!(r.kind, TurnKind::Summary { .. }))
            .count() as u64;
        let loaded = rows
            .iter()
            .filter(|r| mark.is_none_or(|m| r.seq > m))
            .filter_map(|r| match &r.kind {
                TurnKind::Instruction { label, .. } => Some(label.clone()),
                _ => None,
            })
            .collect();
        if !rows.is_empty() {
            self.top_default.seeded(agent, &rows, mark);
        }
        // A store without the entry log still runs: nothing was cleared, and
        // no checkpoint is left over from another process.
        let mut cleared = std::collections::BTreeMap::new();
        let mut checkpoint = None;
        for entry in self.store.entries(session, None).await.unwrap_or_default() {
            match entry.kind {
                EntryKind::ContextEdit { edits, .. } => {
                    let edits: Vec<ContextEdit> = serde_json::from_value(edits).unwrap_or_default();
                    for edit in edits {
                        if let ContextEdit::Clear { entry, text } = edit {
                            cleared.insert(entry, text);
                        }
                    }
                }
                EntryKind::ContextCheckpoint {
                    branch: on,
                    focus,
                    top,
                } if on == branch => {
                    cleared.clear();
                    checkpoint = Some((focus, top));
                }
                _ => {}
            }
        }
        let mut contexts = self.contexts.lock();
        let context = contexts.entry(branch).or_default();
        context.loaded = loaded;
        context.cleared = cleared;
        context.compactions = compactions;
        // The last checkpoint still holds: its prompt stays in the top until
        // the next one, and a compactor's own top is what is sent.
        if let Some((focus, top)) = checkpoint {
            context.focus.clone_from(&focus);
            context.rebuild = Some(Rebuild {
                focus,
                summary: None,
                top: top.and_then(|t| serde_json::from_value(t).ok()),
            });
        }
        Ok(())
    }

    /// Answer the top if this turn boundary calls for it, and record a change.
    async fn settle_top(
        &self,
        lease: &BranchLease,
        input: &TurnInput,
        turn: TurnId,
    ) -> Result<(), KernelError> {
        let branch = lease.branch();
        // A branch this process has not seen: read back what it already holds.
        let first = self
            .contexts
            .lock()
            .get(&branch)
            .is_none_or(|c| c.top.is_none());
        if first {
            self.seed_context(input.session, &input.scope.agent, branch)
                .await?;
        }
        let (stale, rebuild, last, focus) = {
            let mut contexts = self.contexts.lock();
            let context = contexts.entry(branch).or_default();
            let stale = std::mem::take(&mut context.stale);
            (
                stale,
                context.rebuild.take(),
                context.top.clone(),
                context.focus.clone(),
            )
        };
        let every_turn = self
            .top_override
            .read()
            .as_ref()
            .is_some_and(|(b, _)| b.every_turn());
        let reason = if rebuild.is_some() {
            TopReason::Checkpoint
        } else if first {
            TopReason::Start
        } else if stale || every_turn {
            TopReason::Turn
        } else {
            return Ok(());
        };
        let focus = match &rebuild {
            Some(rebuild) => rebuild.focus.clone(),
            None => focus,
        };
        let answer = self
            .answer_top(reason, input, rebuild, last.clone(), focus.clone())
            .await;
        let changed = last.as_ref() != Some(&answer);
        {
            let mut contexts = self.contexts.lock();
            let context = contexts.entry(branch).or_default();
            context.focus = focus;
            context.top_reason = Some(reason);
            context.top = Some(answer.clone());
            // Reasoning bound to the old top no longer holds.
            context.edited |= changed && last.is_some();
            context.top_changes += u64::from(changed);
        }
        if changed {
            self.say(ContextEvent::TopChanged {
                reason,
                sections: answer.iter().map(|s| s.name.clone()).collect(),
            });
            if let Err(e) = self
                .store
                .record(
                    input.session,
                    EntryKind::ContextTop {
                        turn,
                        reason: reason.name().to_owned(),
                        sections: serde_json::to_value(&answer).unwrap_or_default(),
                    },
                )
                .await
            {
                tracing::warn!(target: "orrery.kernel.context", error = %e, "a change of the top could not be recorded");
            }
        }
        Ok(())
    }

    /// The top for this ask, in the order of decision 0120 §4: a compactor's
    /// answer, then a builder's, then Orrery's default.
    async fn answer_top(
        &self,
        reason: TopReason,
        input: &TurnInput,
        rebuild: Option<Rebuild>,
        last: Option<Vec<Section>>,
        focus: Option<String>,
    ) -> Vec<Section> {
        let (summary, compactor_top) = match rebuild {
            Some(rebuild) => (rebuild.summary, rebuild.top),
            None => (None, None),
        };
        let mut sections = vec![Section::new("base", self.config.system_prompt.clone())];
        if let Some(agent) = &self.config.agent_prompt {
            sections.push(Section::new("agent", agent.clone()));
        }
        if let Some(text) = agent_system_prompt() {
            sections.push(Section::new("spawned", text));
        }
        let skills = self.skills();
        if !skills.is_empty() {
            sections.push(Section::new("skills", skills.join("\n\n")));
        }
        let mut ask = TopAsk {
            reason,
            agent: input.scope.agent.clone(),
            scope: input.scope.clone(),
            sections,
            focus: focus.clone(),
            summary,
        };
        let mut answer = self
            .top_default
            .top(&ask)
            .await
            .unwrap_or_else(|| ask.sections.clone());
        if let Some(focus) = focus.filter(|f| !f.trim().is_empty()) {
            answer.push(Section::new("focus", focus));
        }
        if let Some(top) = compactor_top {
            return top;
        }
        let builder = self.top_override.read().clone();
        let Some((builder, deadline)) = builder else {
            return answer;
        };
        ask.sections = answer.clone();
        match tokio::time::timeout(deadline, builder.top(&ask)).await {
            Ok(Some(top)) => top,
            Ok(None) => answer,
            Err(_) => {
                self.say(ContextEvent::TopNoAnswer {
                    key: "limits.interceptorMs.\"context.top\"".to_owned(),
                });
                tracing::warn!(
                    target: "orrery.kernel.context",
                    deadline_ms = deadline.as_millis() as u64,
                    "the context builder did not answer the top in time"
                );
                last.unwrap_or(answer)
            }
        }
    }

    /// One tool result, as it enters the log: the model gets part of it when it
    /// is over the cap, and the whole of it stays in a file (decision 0119 §1).
    async fn capped(
        &self,
        session: SessionId,
        call: CallId,
        outcome: Outcome,
        cap: u64,
    ) -> Outcome {
        let tokens = outcome.model_len().div_ceil(4);
        // A failure is capped too: an `isError` result of 64 MB would be
        // re-sent on every pass for the rest of the session.
        if let Outcome::Failed { code, message } = &outcome
            && tokens > cap
        {
            let keep = usize::try_from(cap.saturating_mul(4)).unwrap_or(usize::MAX);
            let cut = &message[..crate::output::fitting(message.chars(), keep)];
            return Outcome::Failed {
                code: code.clone(),
                message: format!("{cut}… [cut: the failure ran to about {tokens} tokens]"),
            };
        }
        if tokens <= cap
            || !matches!(outcome, Outcome::Ok { .. } | Outcome::Truncated { .. })
            || crate::output::holds_image(&outcome)
        {
            return outcome;
        }
        let text = crate::output::whole_text(&outcome);
        let path = match &self.config.output_dir {
            Some(dir) => {
                crate::output::keep(
                    &crate::output::output_path(dir, &session.to_string(), call),
                    &text,
                )
                .await
            }
            None => None,
        };
        self.say(ContextEvent::Capped {
            call,
            tokens,
            cap,
            path: path.clone(),
        });
        let cut = crate::output::cut(&text, tokens, cap, path.as_deref());
        crate::output::capped(outcome, cut, tokens, cap, path)
    }

    /// One result's cap in tokens: the smaller of the two keys.
    fn output_cap(&self) -> u64 {
        let share = (self.window() as f64 * self.config.output_share) as u64;
        share.min(self.config.output_max_tokens).max(1)
    }

    /// Put the cleared results back in place, and clear more when the prompt
    /// has passed `tools.clearAt` (decision 0119 §2). Answers what is new, and
    /// the draft's [`Kernel::tokens_of`] when it counted it and cleared nothing
    /// after, so the caller does not count it again; and, when it looked,
    /// how many results the view holds and what it may still clear (see
    /// [`ClearNone`]).
    #[allow(clippy::too_many_arguments)]
    async fn clear_old_results(
        &self,
        session: SessionId,
        branch: BranchId,
        draft: &mut ContextDraft,
        ids: &[Option<TurnId>],
        rows: &[orrery_session::TurnRow],
        floor: Seq,
        counter: &dyn orrery_provider::TokenCounter,
        max: u64,
    ) -> (
        Vec<ContextEdit>,
        Option<u64>,
        Option<(usize, Vec<(usize, u64)>)>,
    ) {
        let cleared = self
            .contexts
            .lock()
            .get(&branch)
            .map(|c| c.cleared.clone())
            .unwrap_or_default();
        // One index of the view, not one search of it per cleared result.
        let mut at: std::collections::HashMap<TurnId, usize> = std::collections::HashMap::new();
        for (i, id) in ids
            .iter()
            .enumerate()
            .filter_map(|(i, id)| id.map(|id| (i, id)))
        {
            at.entry(id).or_insert(i);
        }
        for (entry, text) in &cleared {
            if let Some(i) = at.get(entry) {
                crate::shape::clear_at(draft, *i, text);
            }
        }
        if self.config.clear_at >= 1.0 {
            return (Vec::new(), None, None);
        }
        let tokens = self.tokens_of(draft, counter, branch, None);
        if (tokens as f64) <= self.config.clear_at * max as f64 {
            return (Vec::new(), Some(tokens), None);
        }
        // In the view, oldest first; the latest few stay, and this turn's.
        let by_id: std::collections::HashMap<TurnId, &orrery_session::TurnRow> =
            rows.iter().rev().map(|r| (r.id, r)).collect();
        let results: Vec<&orrery_session::TurnRow> = ids
            .iter()
            .flatten()
            .filter_map(|id| by_id.get(id).copied())
            .filter(|r| matches!(r.kind, TurnKind::ToolResult { .. }))
            .collect();
        let older = results.len().saturating_sub(CLEAR_KEEP);
        let at_least = (max as f64 * CLEAR_AT_LEAST) as u64;
        // What may ever be cleared in this turn, in view order: this turn's
        // results never are, so later passes only bring these into reach.
        let mut candidates: Vec<(usize, u64)> = results
            .iter()
            .enumerate()
            .filter(|(_, r)| r.seq < floor && !cleared.contains_key(&r.id))
            .filter_map(|(at, r)| match &r.kind {
                TurnKind::ToolResult { outcome, r#ref, .. }
                    if r#ref.ext.as_str() != orrery_tools::core_tools::SKILL_EXT =>
                {
                    Some((at, outcome.model_len().div_ceil(4)))
                }
                _ => None,
            })
            .collect();
        let mut chosen = Vec::new();
        let mut freed = 0;
        for row in &results[..older] {
            if freed >= at_least {
                break;
            }
            if row.seq >= floor || cleared.contains_key(&row.id) {
                continue;
            }
            let TurnKind::ToolResult { outcome, r#ref, .. } = &row.kind else {
                continue;
            };
            // Instructions are never cleared (decision 0119), and a second load
            // only answers "already loaded".
            if r#ref.ext.as_str() == orrery_tools::core_tools::SKILL_EXT {
                continue;
            }
            freed += outcome.model_len().div_ceil(4);
            chosen.push(*row);
        }
        if freed < at_least {
            return (Vec::new(), Some(tokens), Some((results.len(), candidates)));
        }
        let chosen_len = chosen.len();
        let mut fresh = Vec::new();
        let mut calls = Vec::new();
        // Each call's input, the first one written, looked up once per row.
        let mut inputs: std::collections::HashMap<CallId, &serde_json::Value> =
            std::collections::HashMap::new();
        for r in rows {
            if let TurnKind::Assistant { content, .. } = &r.kind {
                for b in content {
                    if let ContentBlock::ToolUse { call, input, .. } = b {
                        inputs.entry(*call).or_insert(input);
                    }
                }
            }
        }
        for row in chosen {
            let TurnKind::ToolResult {
                call,
                r#ref,
                outcome,
            } = &row.kind
            else {
                continue;
            };
            calls.push(*call);
            let text = crate::output::whole_text(outcome);
            let tool_input = inputs.get(call).copied();
            let kept = match &self.config.output_dir {
                Some(dir) if crate::output::keep_before_clearing(r#ref) => {
                    crate::output::keep(
                        &crate::output::output_path(dir, &session.to_string(), *call),
                        &text,
                    )
                    .await
                }
                _ => None,
            };
            let line = crate::output::cleared_line(r#ref, tool_input, &text, kept.as_deref());
            if let Some(i) = at.get(&row.id) {
                crate::shape::clear_at(draft, *i, &line);
            }
            fresh.push(ContextEdit::Clear {
                entry: row.id,
                text: line,
            });
        }
        {
            let mut contexts = self.contexts.lock();
            let context = contexts.entry(branch).or_default();
            for edit in &fresh {
                if let ContextEdit::Clear { entry, text } = edit {
                    context.cleared.insert(*entry, text.clone());
                }
            }
            context.cleared_tokens = context.cleared_tokens.saturating_add(freed);
        }
        self.say(ContextEvent::Cleared {
            results: fresh.len() as u64,
            tokens: freed,
            calls,
        });
        let unchanged = fresh.is_empty().then_some(tokens);
        // The chosen are the first candidates, in order: what is left follows them.
        let left = candidates.split_off(chosen_len.min(candidates.len()));
        (fresh, unchanged, Some((results.len(), left)))
    }

    /// The provider cleared old results itself: record it, and stop counting
    /// them against the window.
    async fn provider_cleared(
        &self,
        session: SessionId,
        branch: BranchId,
        pass: PassId,
        results: u64,
        tokens: u64,
    ) {
        {
            let mut contexts = self.contexts.lock();
            let context = contexts.entry(branch).or_default();
            // The server clears anew on each request: this is where it stands
            // now, and only growth is news.
            context.server_cleared_tokens = tokens;
            let shown = context.server_cleared_results;
            context.server_cleared_results = results;
            if results <= shown {
                return;
            }
        }
        // It clears oldest first, among what it was allowed to.
        let rows = self.store.turns_shared(branch).await.unwrap_or_default();
        let calls = rows
            .iter()
            .filter_map(|r| match &r.kind {
                TurnKind::ToolResult { call, r#ref, .. }
                    if !crate::output::keep_before_clearing(r#ref) =>
                {
                    Some(*call)
                }
                _ => None,
            })
            .take(results as usize)
            .collect();
        self.say(ContextEvent::Cleared {
            results,
            tokens,
            calls,
        });
        if let Err(e) = self
            .store
            .record(
                session,
                EntryKind::ContextEdit {
                    turn: pass.turn,
                    pass: pass.index,
                    edits: serde_json::json!([{ "op": "cleared-by-provider", "results": results, "tokens": tokens }]),
                },
            )
            .await
        {
            tracing::warn!(target: "orrery.kernel.context", error = %e, "a provider's clear could not be recorded");
        }
    }

    /// What fills the window on `branch`, by part (decision 0115 §7). Read from
    /// the session and the last top: nothing is asked of a model or a builder.
    ///
    /// # Errors
    ///
    /// When the store would not answer.
    pub async fn context_report(
        &self,
        session: SessionId,
        branch: BranchId,
        scope: &AgentScope,
    ) -> Result<ContextReport, KernelError> {
        // A branch this process has not run: what it holds is in its entries.
        let unseen = self
            .contexts
            .lock()
            .get(&branch)
            .is_none_or(|c| c.top.is_none());
        let mut recorded: Option<(Option<TopReason>, Vec<Section>)> = None;
        let mut recorded_changes = 0;
        if unseen {
            self.seed_context(session, &scope.agent, branch).await?;
            for entry in self.store.entries(session, None).await.unwrap_or_default() {
                if let EntryKind::ContextTop {
                    reason, sections, ..
                } = entry.kind
                {
                    recorded_changes += 1;
                    let reason = serde_json::from_value(reason.into()).ok();
                    recorded = serde_json::from_value(sections)
                        .ok()
                        .map(|sections| (reason, sections));
                }
            }
        }
        let counter = self.provider.counter();
        let max = self.window();
        let seen = self
            .store
            .materialise(
                branch,
                TokenBudget {
                    max: u64::MAX,
                    reserve: 0,
                },
                &CounterAdapter(counter.clone()),
            )
            .await?;
        let mut report = ContextReport {
            window: max,
            reserve: self.reserve_for(max),
            compaction_at: self.config.compaction_at,
            clear_at: self.config.clear_at,
            ..ContextReport::default()
        };
        let rows = self.store.turns_shared(branch).await?;
        for (message, row) in seen.messages.iter().zip(row_of_each(&rows, &seen)) {
            let tokens = counter.count_messages(std::slice::from_ref(message));
            match row.map(|r| &r.kind) {
                Some(TurnKind::Instruction { .. }) => report.loaded_tokens += tokens,
                Some(TurnKind::ToolResult { r#ref, .. }) => {
                    if matches!(
                        r#ref.ext.as_str(),
                        orrery_tools::core_tools::SKILL_EXT | orrery_tools::core_tools::TOOLS_EXT
                    ) {
                        report.loaded_tokens += tokens;
                    } else {
                        report.tool_results += tokens;
                    }
                }
                _ => report.conversation += tokens,
            }
        }
        // What was loaded since the last checkpoint, by name.
        let mark = seen.watermark;
        for row in rows.iter().filter(|r| mark.is_none_or(|m| r.seq > m)) {
            if let TurnKind::ToolResult {
                r#ref,
                outcome: Outcome::Ok {
                    value: Some(value), ..
                },
                ..
            } = &row.kind
                && r#ref.ext.as_str() == orrery_tools::core_tools::SKILL_EXT
                && let Some(skill) = value.get("skill").and_then(serde_json::Value::as_str)
            {
                report.loaded.push(format!("skill {skill}"));
            }
            if let TurnKind::ToolResult {
                r#ref,
                outcome: Outcome::Ok {
                    value: Some(value), ..
                },
                ..
            } = &row.kind
                && r#ref.ext.as_str() == orrery_tools::core_tools::TOOLS_EXT
            {
                for tool in value
                    .get("tools")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|t| t.get("name").and_then(serde_json::Value::as_str))
                {
                    report.loaded.push(format!("tool {tool}"));
                }
            }
        }
        let visible = self.registry().visible(scope);
        report.tools_declared = visible.len() as u64;
        report.tools = if visible.is_empty() {
            0
        } else {
            counter.count_text(&serde_json::to_string(&visible).unwrap_or_default())
        };
        let contexts = self.contexts.lock();
        if let Some(context) = contexts.get(&branch) {
            for section in context.top.iter().flatten() {
                *report.top.entry(section.name.clone()).or_default() +=
                    counter.count_text(&section.text);
            }
            report.cleared = context.cleared.len() as u64;
            let freed = context.cleared_tokens + context.server_cleared_tokens;
            report.cleared_tokens = freed;
            report.tool_results = report.tool_results.saturating_sub(freed);
            report.loaded.extend(
                context
                    .loaded
                    .iter()
                    .filter(|l| !l.starts_with("date:"))
                    // A person's `/skill:` reads as the model's load does.
                    .map(|l| {
                        l.strip_prefix("skill:")
                            .map_or_else(|| l.clone(), |s| format!("skill {s}"))
                    }),
            );
            report.loaded.sort();
            report.loaded.dedup();
            report.top_reason = context.top_reason;
            report.top_changes = context.top_changes;
            report.instructions = context
                .top
                .iter()
                .flatten()
                .find(|s| s.name == "instructions")
                .map(|s| s.text.clone());
            report.focus = context.focus.clone();
            report.compactions = context.compactions;
        }
        if let Some((reason, sections)) = &recorded {
            for section in sections {
                *report.top.entry(section.name.clone()).or_default() +=
                    counter.count_text(&section.text);
            }
            report.top_reason = *reason;
            report.top_changes = recorded_changes;
            report.instructions = sections
                .iter()
                .find(|s| s.name == "instructions")
                .map(|s| s.text.clone());
        }
        Ok(report)
    }

    /// An extension asked to compact: done before the next pass, in this turn or
    /// the next one (decision 0120 §3).
    pub fn queue_compaction(&self, asked: CompactRequest) {
        *self.queued_compact.lock() = Some(asked);
    }

    /// Compact now, for a person or an extension (decision 0120 §2). The branch
    /// is the caller's: it holds the lease.
    ///
    /// # Errors
    ///
    /// When the store would not answer.
    pub async fn compact_now(
        &self,
        lease: &BranchLease,
        session: SessionId,
        scope: AgentScope,
        asked: CompactRequest,
        cancel: CancellationToken,
    ) -> Result<CompactAnswer, KernelError> {
        if !self.compactor.can_compact() {
            return Ok(CompactAnswer::Unavailable);
        }
        let input = TurnInput::new(session, UserInput::text(""), scope);
        let pass = PassId {
            turn: TurnId::new(),
            index: 0,
        };
        let mut budget = TurnBudget::new(self.config.budget).priced(self.model(), self.prices());
        let floor = lease.next_seq();
        self.compact_on_request(
            lease,
            &input,
            pass,
            &mut budget,
            floor,
            asked,
            &TurnCancel::new(cancel),
        )
        .await
    }
}

/// What the loop is carrying between passes.
struct TurnState {
    turn: TurnId,
    passes: u32,
    text: String,
    tool_calls: u32,
    /// This turn's context sections, as the first pass read them: they stay in
    /// the prefix for the rest of the turn.
    tail: Option<Vec<Message>>,
    /// Where this turn's input is.
    input_seq: Seq,
    /// The provider already said once this turn that the request was too
    /// long, and the window was recalibrated for it.
    overflowed: bool,
    /// The conversation the last pass sent, kept for the next to append to.
    kept: Option<Kept>,
    /// What this pass's build decided about keeping it, until it is sent.
    pending: Option<Pending>,
    /// What the last full clearing check left to clear, followed pass by pass.
    clear_none: Option<ClearNone>,
    /// How often the last round's calls came back the same.
    repeats: Repeats,
}

/// What `clear_old_results` could still clear, as it left it: enough to tell,
/// on a pass that only appends, whether it would clear now. Valid while
/// nothing else is cleared and the window is the same.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ClearNone {
    /// How many results were cleared when it looked.
    cleared: usize,
    /// The window it looked in.
    max: u64,
    /// How many results the conversation holds, its newest message included.
    results: usize,
    /// The results it may clear (earlier turns', not cleared, not a skill),
    /// as their place among the view's results and what clearing frees.
    /// This turn's results never are, so later passes add none.
    candidates: Vec<(usize, u64)>,
}

impl ClearNone {
    /// Whether `clear_old_results` would clear now: the candidates past the
    /// latest `CLEAR_KEEP` results free at least `at_least`. It counts the
    /// history without the newest message, so a result there is not counted.
    fn due(&self, newest_is_result: bool) -> bool {
        let history = self.results - usize::from(newest_is_result && self.results > 0);
        let older = history.saturating_sub(CLEAR_KEEP);
        let at_least = (self.max as f64 * CLEAR_AT_LEAST) as u64;
        let mut freed = 0u64;
        for (at, tokens) in &self.candidates {
            if *at >= older {
                break;
            }
            freed += tokens;
            if freed >= at_least {
                return true;
            }
        }
        false
    }
}

/// A pass's conversation, kept for the next pass: the messages `materialise`
/// gave (or would have given) and where in the branch they end.
struct Kept {
    messages: Vec<Message>,
    /// What they count as sent (cleared results as cleared), by the
    /// provider's additive counter.
    tokens: u64,
    /// What the store counts them, nothing cleared: what `materialise` fits.
    whole: u64,
    /// The last of the branch's own rows they stand for.
    last_seq: Option<Seq>,
    tail: orrery_session::Appended,
    /// The chain of requests they belong to ([`orrery_session::Continuation`]),
    /// and the model it was sent to: another model starts another chain.
    chain: String,
    model: String,
}

/// A [`Kept`] still to be filled with the messages the pass sends.
struct Pending {
    tokens: u64,
    whole: u64,
    last_seq: Option<Seq>,
    tail: orrery_session::Appended,
    chain: String,
    model: String,
    /// How many messages the chain's last request had; `None` on its first.
    base: Option<usize>,
}

/// Whether a message is one tool result, as a result row renders.
fn is_result(message: &Message) -> bool {
    matches!(
        message.content.as_slice(),
        [ContentBlock::ToolResult { .. }]
    )
}

/// A chain no other has used: the branch, then a number this process never repeats.
fn new_chain(branch: BranchId) -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{branch}.{n}")
}

/// `kept`, with `new` (the branch's rows written after it) appended, when they
/// are a pure append: the first follows the last it holds (a branch's seq is
/// contiguous, its rows never change), and each goes at the end. Also how
/// many messages it had.
fn extend_kept(
    mut kept: Kept,
    new: &[orrery_session::TurnRow],
    counter: &dyn orrery_provider::TokenCounter,
) -> Option<(Kept, usize)> {
    let next = Seq(kept.last_seq.map_or(1, |s| s.0 + 1));
    if new.first().is_some_and(|r| r.seq != next) {
        return None;
    }
    let base = kept.messages.len();
    let added = kept.tail.render(new)?;
    for m in &added {
        let n = counter.count_messages(std::slice::from_ref(m));
        kept.tokens = kept.tokens.saturating_add(n);
        kept.whole = kept.whole.saturating_add(n);
    }
    kept.messages.extend(added);
    kept.last_seq = new.last().map(|r| r.seq).or(kept.last_seq);
    Some((kept, base))
}

/// Why a pass did not produce a result.
enum PassFailure {
    /// Stopped. Carries whatever the model managed to say first, because that
    /// is what the person was already looking at when they stopped it.
    Cancelled { partial: Box<PassResult> },
    /// A ceiling was reached while the pass streamed (invariant 6): the wall
    /// clock, or the spend it reported. One pass can be a whole turn (an ACP
    /// agent, decision 0126 §8), so the check cannot wait for the next pass.
    Budget {
        kind: BudgetKind,
        partial: Box<PassResult>,
    },
    Provider {
        error: ProviderError,
        attempts: u32,
        /// What every attempt cost before it failed: billed all the same.
        usage: Usage,
    },
}

/// How long a pass that reported a spend over the ceiling has to end on its
/// own before it is stopped.
const OVER_BUDGET_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// A pass that produced nothing at all, for a cancellation that arrived before
/// the stream opened.
fn empty_pass(pass: PassId, attempts: u32) -> PassResult {
    PassResult {
        pass,
        text: String::new(),
        thinking: String::new(),
        calls: Vec::new(),
        usage: Usage::default(),
        stop: None,
        attempts,
        cleared: None,
        broken: Vec::new(),
    }
}

/// A turn that ended without finishing its answer: the model hit its output
/// limit, or declined. Said, never passed off as done.
fn cut_short(stop: Option<StopReason>) -> Option<(&'static str, &'static str)> {
    match stop {
        Some(StopReason::MaxTokens) => Some((
            "max-tokens",
            "the answer was cut off at the model's output limit; ask it to continue, or for a shorter answer",
        )),
        Some(StopReason::Refusal) => Some((
            "refusal",
            "the model declined to answer; rephrase the request, or try another model",
        )),
        _ => None,
    }
}

/// A chain outcome that stops a phase, as the outcome it settles as.
fn final_outcome(chain: ChainOutcome) -> Option<Outcome> {
    match chain {
        ChainOutcome::Continue => None,
        ChainOutcome::Denied { reason } => Some(denied(reason)),
        ChainOutcome::Handled { result } => Some(result),
    }
}

/// The rule id a refusal carries when no numbered rule is responsible for it.
fn denied(reason: String) -> Outcome {
    Outcome::Denied {
        rule: "00000000-0000-0000-0000-000000000000"
            .parse()
            .expect("the nil uuid is a uuid"),
        reason,
    }
}

/// A reference for a name that never resolved.
///
/// [`TurnKind::ToolResult`] names a [`ToolRef`], and a name the registry does
/// not know has none. Rather than drop the row — which would leave the model's
/// `tool_use` block unanswered and the transcript unbalanced — it is filed
/// under the reserved extension `unresolved`.
fn unresolved(name: &str) -> ToolRef {
    name.parse().unwrap_or_else(|_| ToolRef {
        ext: ExtId::new("unresolved").expect("`unresolved` is a valid ext id"),
        name: name.to_owned(),
    })
}

/// The top, as one string.
fn top_text(top: &[Section]) -> String {
    top.iter()
        .map(|s| s.text.as_str())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// What these tools' definitions take of the window.
fn schema_tokens(
    tools: &[orrery_proto::ToolDescriptor],
    counter: &dyn orrery_provider::TokenCounter,
) -> u64 {
    if tools.is_empty() {
        0
    } else {
        counter.count_text(&serde_json::to_string(tools).unwrap_or_default())
    }
}

/// Whether anything up to `upto` is not already in a summary.
/// `upto`, moved forward past every tool result whose call is at or before it.
fn past_results(rows: &[orrery_session::TurnRow], upto: Seq) -> Seq {
    let calls: std::collections::HashSet<CallId> = rows
        .iter()
        .filter(|r| r.seq <= upto)
        .filter_map(|r| match &r.kind {
            TurnKind::Assistant { content, .. } => Some(content.iter().filter_map(|b| match b {
                ContentBlock::ToolUse { call, .. } => Some(*call),
                _ => None,
            })),
            _ => None,
        })
        .flatten()
        .collect();
    rows.iter()
        .filter(|r| r.seq > upto)
        .filter(|r| matches!(&r.kind, TurnKind::ToolResult { call, .. } if calls.contains(call)))
        .map(|r| r.seq)
        .max()
        .map_or(upto, |last| last.max(upto))
}

fn has_turns(rows: &[orrery_session::TurnRow], upto: Seq) -> bool {
    let mark = rows
        .iter()
        .filter_map(|r| match &r.kind {
            TurnKind::Summary { covers, .. } => Some(covers.1),
            _ => None,
        })
        .max();
    rows.iter().any(|r| {
        r.seq <= upto
            && mark.is_none_or(|m| r.seq > m)
            && !matches!(r.kind, TurnKind::Summary { .. })
    })
}

/// The entry beside each of a draft's messages, for what a remote stage names.
fn ids_beside(draft: &ContextDraft, mut history: Vec<Option<TurnId>>) -> Vec<Option<TurnId>> {
    history.resize(draft.history.len(), None);
    let mut out = vec![None; draft.recalled.len()];
    match draft.tail_at.filter(|at| *at <= draft.history.len()) {
        Some(at) => {
            out.extend_from_slice(&history[..at]);
            out.extend(std::iter::repeat_n(None, draft.tail.len()));
            out.extend_from_slice(&history[at..]);
            out.push(None);
        }
        None => {
            out.extend(history);
            out.push(None);
            out.extend(std::iter::repeat_n(None, draft.tail.len()));
        }
    }
    out
}

/// What fills the window, in words: the stop message's first half (decision
/// 0119, "The stop message").
fn what_fills(
    draft: &ContextDraft,
    counter: &dyn orrery_provider::TokenCounter,
    window: TokenBudget,
    tokens: u64,
    model: &str,
) -> String {
    let top = counter.count_text(&draft.system_text());
    let tools = schema_tokens(&draft.tools, counter);
    let messages = draft.messages();
    let log = counter.count_messages(&messages);
    let biggest = messages
        .iter()
        .map(|m| counter.count_messages(std::slice::from_ref(m)))
        .max()
        .unwrap_or(0);
    format!(
        "`{model}` holds {} tokens, {} of them kept for the answer, and this needs {tokens}: \
         instructions and skills {top}, tool definitions {tools}, the conversation {log} \
         (its largest message {biggest})",
        window.max, window.reserve
    )
}

/// The store counts messages; the provider counts tokens. One adapter, because
/// the store must not know which provider is bound.
/// A conversation without the tool calls still open in it: the producer's
/// own spawn is one, and a provider refuses a call with no result.
fn closed_calls_only(messages: Vec<Message>) -> Vec<Message> {
    let closed: std::collections::HashSet<CallId> = messages
        .iter()
        .flat_map(|m| m.content.iter())
        .filter_map(|b| match b {
            ContentBlock::ToolResult { call, .. } => Some(*call),
            _ => None,
        })
        .collect();
    messages
        .into_iter()
        .filter_map(|mut m| {
            m.content.retain(|b| match b {
                ContentBlock::ToolUse { call, .. } => closed.contains(call),
                _ => true,
            });
            (!m.content.is_empty()).then_some(m)
        })
        .collect()
}

/// The row each materialised message came from, when it is one of this
/// branch's own rows after the compaction it sits on. Rendering is one row,
/// one message, oldest first, so the branch's own rows are the tail of the
/// view; anything before them (the summary, an ancestor's rows) is `None`.
fn row_of_each<'r>(
    rows: &'r [orrery_session::TurnRow],
    seen: &orrery_session::Materialised,
) -> Vec<Option<&'r orrery_session::TurnRow>> {
    // In the order `materialise` put them, a late tool result beside its call.
    let elided: std::collections::HashSet<TurnId> = seen.elided.iter().copied().collect();
    let tail: Vec<&orrery_session::TurnRow> = orrery_session::in_pairs(
        rows.iter()
            .filter(|r| {
                seen.watermark.is_none_or(|w| r.seq > w)
                    && !matches!(r.kind, TurnKind::Summary { .. })
                    && !elided.contains(&r.id)
            })
            .collect(),
    );
    let n = tail.len().min(seen.messages.len());
    let mut out = vec![None; seen.messages.len() - n];
    out.extend(tail[tail.len() - n..].iter().map(|r| Some(*r)));
    out
}

struct CounterAdapter(Arc<dyn orrery_provider::TokenCounter>);

impl orrery_session::TokenCounter for CounterAdapter {
    fn count(&self, messages: &[Message]) -> u64 {
        self.0.count_messages(messages)
    }
    fn additive(&self) -> bool {
        self.0.is_additive()
    }
    fn cache_key(&self) -> Option<u64> {
        self.0.cache_key()
    }
}

/// A plain text message, for whoever is assembling one by hand.
#[must_use]
pub fn assistant_text(text: impl Into<String>) -> Message {
    Message::text(MessageRole::Assistant, text)
}

#[cfg(test)]
mod tool_budget_tests {
    use super::*;

    /// Decision 0032 §3: one tool call waits 5 minutes by default, not 30 s.
    #[test]
    fn a_tool_call_waits_five_minutes_by_default() {
        assert_eq!(DEFAULT_TOOL_TIMEOUT_MS, 300_000);
        assert_eq!(KernelConfig::default().tool_budget.wall_clock_ms, 300_000);
    }
}

#[cfg(test)]
mod compact_upto_tests {
    use super::*;

    fn row(seq: u64, kind: TurnKind) -> orrery_session::TurnRow {
        orrery_session::TurnRow {
            id: TurnId::new(),
            branch: BranchId::new(),
            seq: Seq(seq),
            kind,
            created_at: 0,
        }
    }

    /// `upto` naming a row with a call moves past that call's results.
    #[test]
    fn a_compaction_never_splits_a_call_from_its_result() {
        let (a, b) = (CallId::new(), CallId::new());
        let result = |call| TurnKind::ToolResult {
            call,
            r#ref: unresolved("read"),
            outcome: Outcome::Ok {
                surface: None,
                value: None,
            },
        };
        let rows = vec![
            row(
                1,
                TurnKind::Assistant {
                    by: orrery_proto::Origin::Main,
                    content: vec![
                        ContentBlock::ToolUse {
                            call: a,
                            name: "read".into(),
                            input: serde_json::json!({}),
                        },
                        ContentBlock::ToolUse {
                            call: b,
                            name: "read".into(),
                            input: serde_json::json!({}),
                        },
                    ],
                    usage: Usage::default(),
                },
            ),
            row(2, result(a)),
            row(3, result(b)),
            row(
                4,
                TurnKind::Assistant {
                    by: orrery_proto::Origin::Main,
                    content: vec![ContentBlock::Text {
                        text: "done".into(),
                    }],
                    usage: Usage::default(),
                },
            ),
        ];
        assert_eq!(past_results(&rows, Seq(1)), Seq(3));
        assert_eq!(past_results(&rows, Seq(2)), Seq(3));
        assert_eq!(past_results(&rows, Seq(4)), Seq(4));
    }
}

#[cfg(test)]
mod kept_tests {
    use super::*;

    fn rows() -> Vec<orrery_session::TurnRow> {
        let branch = BranchId::new();
        let call = CallId::new();
        let kinds = vec![
            TurnKind::User {
                by: orrery_proto::Origin::Person,
                input: UserInput::text("find it"),
            },
            TurnKind::Assistant {
                by: orrery_proto::Origin::Main,
                content: vec![ContentBlock::ToolUse {
                    call,
                    name: "read".into(),
                    input: serde_json::json!({ "path": "a" }),
                }],
                usage: Usage::default(),
            },
            TurnKind::ToolResult {
                call,
                r#ref: unresolved("read"),
                outcome: Outcome::ok(),
            },
        ];
        kinds
            .into_iter()
            .enumerate()
            .map(|(i, kind)| orrery_session::TurnRow {
                id: TurnId::new(),
                branch,
                seq: Seq(i as u64 + 1),
                kind,
                created_at: 0,
            })
            .collect()
    }

    fn kept_of(rows: &[orrery_session::TurnRow]) -> Kept {
        let all = TokenBudget {
            max: u64::MAX,
            reserve: 0,
        };
        let counter = CounterAdapter(Arc::new(orrery_provider::HeuristicCounter::new()));
        let seen = orrery_session::materialise(rows, None, all, &counter);
        Kept {
            tail: orrery_session::Appended::of(&seen.messages),
            messages: seen.messages,
            tokens: seen.tokens_estimated,
            whole: seen.tokens_estimated,
            last_seq: rows.last().map(|r| r.seq),
            chain: "c".into(),
            model: "m".into(),
        }
    }

    /// Rows that follow the last one held are appended, and the result is
    /// the conversation `materialise` builds at once, counted alike; rows that
    /// do not follow it (a gap, a row written elsewhere) are refused.
    #[test]
    fn a_kept_conversation_takes_only_the_rows_that_follow_it() {
        let counter = orrery_provider::HeuristicCounter::new();
        let rows = rows();
        let whole = kept_of(&rows);
        let (extended, base) =
            extend_kept(kept_of(&rows[..1]), &rows[1..], &counter).expect("appended");
        assert_eq!(base, 1);
        assert_eq!(extended.messages, whole.messages);
        assert_eq!(
            (extended.tokens, extended.whole),
            (whole.tokens, whole.whole)
        );
        assert_eq!(extended.last_seq, Some(Seq(3)));
        assert!(
            extend_kept(kept_of(&rows[..1]), &rows[2..], &counter).is_none(),
            "a gap is not an append"
        );
    }
}
