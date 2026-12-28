//! The phase pipeline, the sync interceptor chain, context building and run_turn.
//!
//! One loop: build context, call the provider, receive tool calls, dispatch
//! them, append results, repeat until stop.
//!
//! # The four things this crate makes true
//!
//! - **Interceptors cannot do I/O** (translation #1). [`Interceptor::run`] is a
//!   sync `fn` and [`InterceptCtx`] holds no handle, so there is nothing to call
//!   and nothing to await.
//! - **A verdict is typed to its phase** (translation #2). [`Phase`] has an
//!   associated `Payload`, so an interceptor at [`ToolBefore`] cannot return a
//!   model request. The `compile_fail` doctest on [`phase`] is the proof.
//! - **`context.compact` is the one exception** (translation #8). It is async,
//!   it is cancellable, and what it costs is charged to the turn that triggered
//!   it.
//! - **Stopping is a value.** A ceiling, a cancellation and a login prompt are
//!   [`TurnOutcome`] variants, never [`KernelError`] ones.
//!
//! Implementation plan: `harness/docs/plans/05-kernel-loop.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod attach;
pub mod budget;
pub mod context;
pub mod error;
pub mod intercept;
pub mod lifecycle;
mod output;
pub use output::cleared_calls;
pub mod phase;
mod repeat;
pub mod retry;
pub mod run;
pub mod shape;
pub mod stage;
pub mod think;
pub mod top;
pub mod turn;

pub use budget::{Ledger, Price, PriceTable, TurnBudget, with_ledgers};
pub use context::{
    CompactError, CompactPlan, Compacted, Compactor, ContextDraft, MemoryRecall, NoCompactor,
    NoMemory, SUMMARISER_PROMPT, Section, SummaryCompactor,
};
pub use error::KernelError;
pub use intercept::{
    ChainOutcome, InterceptCtx, Interceptor, InterceptorSet, MatchCtx, RegisterError,
};
pub use lifecycle::{LifecycleCtx, LifecycleError, LifecycleHandler, LifecyclePoint, LifecycleSet};
pub use phase::{
    ALL_PHASES, ContextBuild, ContextCompact, Phase, PhaseScope, ProviderAfter, ProviderBefore,
    SessionStart, ToolAfter, ToolBefore, ToolResolve, TurnEnd, TurnStart,
};
pub use retry::RetryPolicy;
pub use run::{Driver, Hold, Inbox, InboxEvent, InboxObserver, Pending};
pub use shape::{
    ContextBuilder, ContextEdit, ContextParts, ContextPass, ContextShaper, ContextView, EntryRef,
    KernelContext, apply_edits,
};
pub use stage::{
    RemoteStage, RequestOptions, StageAt, StageBudgets, StagePoint, ToolSettled, apply_options,
};
pub use think::{InlineThinking, split_inline_thinking};
pub use top::{
    CompactBy, ContextEvent, ContextReport, ContextSink, KernelTop, Note, TopAsk, TopBuilder,
    TopReason,
};
pub use turn::{
    CallRevoker, CompactAnswer, CompactRequest, DEFAULT_TOOL_TIMEOUT_MS, Kernel, KernelConfig,
    NoRevoker, PassId, PassResult, PendingCall, ResolvedManifest, ToolInput, TurnCancel, TurnInput,
    TurnOutcome, TurnSummary, WindowOf, charge_call, current_agent, current_branch,
    request_compaction, with_effort,
};
