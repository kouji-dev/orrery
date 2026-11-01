//! The remote stage: interceptors from a process (decision 0081).
//!
//! The in-process chain stays sync (translation #1). An interceptor in another
//! process is async, so it is awaited as one **stage** after the sync chain at
//! the same point, under a deadline:
//!
//! | Point | Before | Honoured |
//! |---|---|---|
//! | `tool.before` | the policy check | deny, rewrite, handled |
//! | `tool.after` | the append | rewrite, deny, handled — as the sync chain |
//! | `context.build` | the request | rewrite: the edits |
//! | `memory.recall` | the `Recalled` row | rewrite: filter, redact; deny drops the row |
//! | `provider.before` | the request | rewrite: [`RequestOptions`] only |
//!
//! How the extensions behind it compose, and what each one's deadline is, is
//! the implementer's (the harness). The kernel bounds the whole stage at each
//! point by a [`StageBudgets`] duration, so the loop is never held forever: an
//! answer that does not come in time is the stage's own fail mode —
//! [`RemoteStage::fail_closed`] — a denial or a pass.

use std::time::Duration;

use async_trait::async_trait;
use orrery_proto::{ContentBlock, Outcome, SessionId, ToolRef, TurnId, Verdict};
use orrery_provider::ModelRequest;
use orrery_session::RecalledEntry;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::shape::{ContextEdit, ContextPass};
use crate::turn::ToolInput;

/// The five points a process may intercept.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum StagePoint {
    /// `tool.before`.
    ToolBefore,
    /// `tool.after`.
    ToolAfter,
    /// `context.build`.
    ContextBuild,
    /// `memory.recall`.
    MemoryRecall,
    /// `provider.before`.
    ProviderBefore,
}

impl StagePoint {
    /// The phase name, as the sync chain and the audit spell it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            StagePoint::ToolBefore => "tool.before",
            StagePoint::ToolAfter => "tool.after",
            StagePoint::ContextBuild => "context.build",
            StagePoint::MemoryRecall => "memory.recall",
            StagePoint::ProviderBefore => "provider.before",
        }
    }
}

/// Where a stage is being asked from: what a filter matches on.
#[derive(Clone, Debug, PartialEq)]
pub struct StageAt {
    /// Which session.
    pub session: SessionId,
    /// Which turn.
    pub turn: TurnId,
    /// Which pass of it, one-based (zero before the first).
    pub pass: u32,
    /// The agent whose turn it is.
    pub agent: String,
    /// The tool, at a `tool.*` point.
    pub tool: Option<String>,
}

/// How long the whole stage may take at each point.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct StageBudgets {
    /// `tool.before`.
    pub tool_before: Duration,
    /// `tool.after`.
    pub tool_after: Duration,
    /// `context.build`, and the [`ContextShaper`](crate::ContextShaper).
    pub context_build: Duration,
    /// `memory.recall`.
    pub memory_recall: Duration,
    /// `provider.before`.
    pub provider_before: Duration,
}

impl StageBudgets {
    /// The same budget at every point.
    #[must_use]
    pub fn all(d: Duration) -> Self {
        Self {
            tool_before: d,
            tool_after: d,
            context_build: d,
            memory_recall: d,
            provider_before: d,
        }
    }

    /// The budget at a point.
    #[must_use]
    pub fn at(&self, point: StagePoint) -> Duration {
        match point {
            StagePoint::ToolBefore => self.tool_before,
            StagePoint::ToolAfter => self.tool_after,
            StagePoint::ContextBuild => self.context_build,
            StagePoint::MemoryRecall => self.memory_recall,
            StagePoint::ProviderBefore => self.provider_before,
        }
    }
}

impl Default for StageBudgets {
    /// Ten seconds a point, until configuration says otherwise.
    fn default() -> Self {
        Self::all(Duration::from_secs(10))
    }
}

/// A settled call, for `tool.after`.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolSettled {
    /// Which tool.
    pub tool: ToolRef,
    /// What it was called with.
    pub input: serde_json::Value,
    /// How it went.
    pub outcome: Outcome,
}

/// What `provider.before` may change: the request's options, never its
/// messages, system prompt or tools.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RequestOptions {
    /// The output ceiling. Lowered freely; raised no higher than the kernel's.
    pub max_output_tokens: u64,
    /// Where the provider may cache: an index into the messages, within the
    /// stable prefix only. `None` asks for no cache point.
    pub cache_breakpoint: Option<usize>,
    /// Entries whose images to leave out of this request.
    #[serde(default)]
    pub omit_attachments: Vec<TurnId>,
    /// How hard the model is asked to think; `None` asks for the provider's
    /// default.
    #[serde(default)]
    pub effort: Option<String>,
}

impl RequestOptions {
    /// The options a request carries now.
    #[must_use]
    pub fn of(request: &ModelRequest) -> Self {
        Self {
            max_output_tokens: request.max_output_tokens,
            cache_breakpoint: request.cache_breakpoint,
            omit_attachments: Vec::new(),
            effort: request.effort.clone(),
        }
    }
}

/// Apply options to a request: only the option fields change. The output
/// ceiling may not rise above what the kernel set, and the cache point may
/// not move past where it was (the stable prefix ends there). `ids` runs
/// beside `request.messages`: the entry each came from, when one did.
pub fn apply_options(request: &mut ModelRequest, options: RequestOptions, ids: &[Option<TurnId>]) {
    request.max_output_tokens = options
        .max_output_tokens
        .clamp(1, request.max_output_tokens.max(1));
    request.cache_breakpoint = match (options.cache_breakpoint, request.cache_breakpoint) {
        (Some(asked), Some(stable)) => Some(asked.min(stable)),
        _ => None,
    };
    request.effort = options.effort;
    if options.omit_attachments.is_empty() {
        return;
    }
    let mut messages = request.messages.to_vec();
    for id in options.omit_attachments {
        let at = ids.iter().position(|x| x.as_ref() == Some(&id));
        if let Some(m) = at.and_then(|i| messages.get_mut(i)) {
            m.content
                .retain(|b| !matches!(b, ContentBlock::Image { .. }));
            if m.content.is_empty() {
                m.content.push(ContentBlock::Text {
                    text: "[attachment left out]".to_owned(),
                });
            }
        }
    }
    request.messages = std::sync::Arc::from(messages);
}

/// Interceptors from processes, as one async stage per point.
///
/// Every method defaults to `Continue`, so an implementation answers only the
/// points it covers; [`covers`](Self::covers) lets the kernel skip building a
/// payload nobody will read.
#[async_trait]
pub trait RemoteStage: Send + Sync {
    /// Whether anything is registered at this point.
    fn covers(&self, point: StagePoint) -> bool {
        let _ = point;
        true
    }

    /// Whether an answer that did not come within the budget is a denial
    /// (closed) or a pass (open).
    fn fail_closed(&self, point: StagePoint) -> bool;

    /// `tool.before`: deny, rewrite or answer the call.
    async fn tool_before(&self, at: &StageAt, input: ToolInput) -> Verdict<ToolInput> {
        let _ = (at, input);
        Verdict::Continue
    }

    /// `tool.after`: rewrite the outcome.
    async fn tool_after(&self, at: &StageAt, settled: ToolSettled) -> Verdict<Outcome> {
        let _ = (at, settled);
        Verdict::Continue
    }

    /// `context.build`: add to the edits.
    async fn context_build(&self, at: &StageAt, pass: ContextPass) -> Verdict<Vec<ContextEdit>> {
        let _ = (at, pass);
        Verdict::Continue
    }

    /// `memory.recall`: filter or redact what one provider recalled.
    async fn memory_recall(
        &self,
        at: &StageAt,
        provider: &str,
        entries: Vec<RecalledEntry>,
    ) -> Verdict<Vec<RecalledEntry>> {
        let _ = (at, provider, entries);
        Verdict::Continue
    }

    /// `provider.before`: change the request's options.
    async fn provider_before(
        &self,
        at: &StageAt,
        options: RequestOptions,
    ) -> Verdict<RequestOptions> {
        let _ = (at, options);
        Verdict::Continue
    }
}

/// Await one stage call under its budget and the turn's stop.
///
/// Stopped: `Continue`, and the loop sees the token next. Out of time: a
/// denial naming the point when the stage fails closed there, else `Continue`.
pub(crate) async fn bounded<T>(
    stage: &dyn RemoteStage,
    point: StagePoint,
    budget: Duration,
    cancel: &CancellationToken,
    call: impl std::future::Future<Output = Verdict<T>>,
) -> Verdict<T> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Verdict::Continue,
        answer = tokio::time::timeout(budget, call) => match answer {
            Ok(verdict) => verdict,
            Err(_) => {
                tracing::warn!(
                    target: "orrery.kernel.intercept",
                    point = point.name(),
                    budget_ms = budget.as_millis() as u64,
                    "a remote interceptor stage did not answer in time"
                );
                if stage.fail_closed(point) {
                    Verdict::Deny {
                        reason: format!(
                            "the interceptors at `{}` did not answer within {} ms",
                            point.name(),
                            budget.as_millis()
                        ),
                    }
                } else {
                    Verdict::Continue
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_proto::{CallId, Message, MessageRole};

    struct Denier;

    #[async_trait]
    impl RemoteStage for Denier {
        fn fail_closed(&self, _point: StagePoint) -> bool {
            true
        }
        async fn tool_before(&self, _at: &StageAt, _input: ToolInput) -> Verdict<ToolInput> {
            Verdict::Deny {
                reason: "no bash here".into(),
            }
        }
    }

    struct Silent;

    #[async_trait]
    impl RemoteStage for Silent {
        fn fail_closed(&self, point: StagePoint) -> bool {
            point == StagePoint::ToolBefore
        }
        async fn tool_before(&self, _at: &StageAt, _input: ToolInput) -> Verdict<ToolInput> {
            std::future::pending().await
        }
    }

    fn at() -> StageAt {
        StageAt {
            session: SessionId::new(),
            turn: TurnId::new(),
            pass: 1,
            agent: "main".into(),
            tool: Some("builtin.bash".into()),
        }
    }

    fn input() -> ToolInput {
        ToolInput {
            call: CallId::new(),
            r#ref: "builtin.bash".parse().expect("a tool ref"),
            input: serde_json::json!({"command": "ls"}),
        }
    }

    /// A remote deny at `tool.before` settles as `Outcome::Denied`.
    #[tokio::test]
    async fn remote_deny_at_tool_before_is_a_denied_outcome() {
        let stage = Denier;
        let cancel = CancellationToken::new();
        let verdict = bounded(
            &stage,
            StagePoint::ToolBefore,
            Duration::from_secs(1),
            &cancel,
            stage.tool_before(&at(), input()),
        )
        .await;
        let outcome = crate::turn::verdict_outcome(verdict).1;
        assert!(
            matches!(outcome, Some(Outcome::Denied { reason, .. }) if reason == "no bash here")
        );
    }

    /// No answer in time is the stage's fail mode: closed denies, never hangs.
    #[tokio::test]
    async fn an_elapsed_stage_fails_the_way_it_says() {
        let stage = Silent;
        let cancel = CancellationToken::new();
        let verdict = bounded(
            &stage,
            StagePoint::ToolBefore,
            Duration::from_millis(20),
            &cancel,
            stage.tool_before(&at(), input()),
        )
        .await;
        assert!(matches!(verdict, Verdict::Deny { .. }));
        let open: Verdict<()> = bounded(
            &stage,
            StagePoint::ToolAfter,
            Duration::from_millis(20),
            &cancel,
            std::future::pending(),
        )
        .await;
        assert!(matches!(open, Verdict::Continue));
    }

    /// `provider.before` changes options only, and only within the kernel's.
    #[test]
    fn provider_before_changes_options_only() {
        let image = ContentBlock::Image {
            media_type: "image/png".into(),
            data: "AAAA".into(),
        };
        let mut request = ModelRequest::new(
            "m",
            std::sync::Arc::from(vec![
                Message {
                    role: MessageRole::User,
                    content: vec![ContentBlock::Text { text: "see".into() }, image],
                },
                Message::text(MessageRole::User, "now"),
            ]),
            4_096,
        );
        request.system = Some(std::sync::Arc::from("sys"));
        request.cache_breakpoint = Some(1);
        let before = request.clone();
        let seen = TurnId::new();
        let ids = [Some(seen), None];
        apply_options(
            &mut request,
            RequestOptions {
                max_output_tokens: 1_000_000,
                cache_breakpoint: Some(5),
                omit_attachments: vec![seen, TurnId::new()],
                effort: Some("high".into()),
            },
            &ids,
        );
        assert_eq!(
            request.max_output_tokens, 4_096,
            "never raised past the kernel's ceiling"
        );
        assert_eq!(
            request.cache_breakpoint,
            Some(1),
            "never past the stable prefix"
        );
        assert_eq!(request.system, before.system);
        assert_eq!(request.tools, before.tools);
        assert_eq!(request.model, before.model);
        assert_eq!(
            request.messages[0].content,
            vec![ContentBlock::Text { text: "see".into() }]
        );
        assert_eq!(request.messages[1], before.messages[1]);
        assert_eq!(
            request.effort.as_deref(),
            Some("high"),
            "effort is an option"
        );
        apply_options(
            &mut request,
            RequestOptions {
                max_output_tokens: 512,
                cache_breakpoint: None,
                omit_attachments: vec![],
                effort: None,
            },
            &ids,
        );
        assert_eq!(request.max_output_tokens, 512);
        assert_eq!(request.cache_breakpoint, None);
    }
}
