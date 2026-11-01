//! What the agent tree does, on the run's event bus (decision 0014 §5): each
//! [`AgentEvent`] becomes the [`BusEvent`]s extensions subscribe to by kind.

use orrery_agents::AgentEvent;
use orrery_ext_api::events::{BusEvent, EventKind};
use orrery_proto::AgentStatus;
use serde_json::json;

/// The bus events one tree event is.
pub(crate) fn of(event: &AgentEvent) -> Vec<BusEvent> {
    match event {
        AgentEvent::Spawned {
            info, task, owner, ..
        } => vec![
            BusEvent::new(EventKind::Agent, "spawned")
                .agent(&info.id)
                .detail(json!({
                    "creator": info.parent,
                    "depth": info.depth,
                    "task": task,
                    "owner": owner,
                })),
        ],
        AgentEvent::Changed { info } => {
            let mut out = vec![
                BusEvent::new(EventKind::Agent, "changed")
                    .agent(&info.id)
                    .detail(json!({ "status": info.status, "availability": info.availability })),
            ];
            if let AgentStatus::Waiting { on, why } = &info.status {
                out.push(
                    BusEvent::new(EventKind::Wait, "waiting")
                        .agent(&info.id)
                        .detail(json!({ "on": on, "why": why })),
                );
            }
            out
        }
        AgentEvent::Message {
            from,
            to,
            mode,
            result,
            text,
        } => vec![
            BusEvent::new(EventKind::Message, "sent")
                .agent(from)
                .detail(json!({ "to": to, "mode": mode.as_str(), "result": result, "text": text })),
        ],
        AgentEvent::Inbox { agent, event } => vec![
            BusEvent::new(EventKind::Message, "inbox")
                .agent(agent)
                .detail(json!({ "event": format!("{event:?}") })),
        ],
        AgentEvent::RunEnded => vec![BusEvent::new(EventKind::Run, "ended")],
        AgentEvent::Reported {
            from,
            to,
            headline,
            woke,
        } => vec![
            BusEvent::new(EventKind::Agent, "reported")
                .agent(from)
                .detail(json!({ "to": to, "headline": headline, "woke": woke })),
        ],
        AgentEvent::NoProgress { waits } => {
            vec![BusEvent::new(EventKind::Run, "no-progress").detail(json!({ "waits": waits }))]
        }
        AgentEvent::Claim { resource, by } => vec![
            BusEvent::new(
                EventKind::Lock,
                if by.is_some() { "claimed" } else { "released" },
            )
            .detail(json!({ "resource": resource, "by": by })),
        ],
        AgentEvent::Lock { target, holder } => vec![
            BusEvent::new(
                EventKind::Lock,
                if holder.is_some() {
                    "locked"
                } else {
                    "unlocked"
                },
            )
            .agent(target)
            .detail(json!({ "holder": holder })),
        ],
        _ => Vec::new(),
    }
}

/// `session` opened, resumed or closed (decision 0074 §3).
pub(crate) fn session(what: &str, session: orrery_proto::SessionId) -> BusEvent {
    BusEvent::new(EventKind::Session, what).detail(json!({ "session": session.to_string() }))
}

/// `turn` started and settled, published from the kernel's own sync chain:
/// it observes, never denies, and publishing never waits for a subscriber.
pub(crate) struct TurnWatch(pub(crate) orrery_ext_api::events::EventBus);

impl orrery_kernel::Interceptor<orrery_kernel::TurnStart> for TurnWatch {
    fn can_deny(&self) -> bool {
        false
    }

    fn run(
        &self,
        ctx: &orrery_kernel::InterceptCtx<'_>,
        _payload: &orrery_kernel::TurnInput,
    ) -> orrery_proto::Verdict<orrery_kernel::TurnInput> {
        self.0.publish(
            BusEvent::new(EventKind::Turn, "started")
                .agent(&ctx.agent.agent)
                .detail(
                    json!({ "session": ctx.session.to_string(), "turn": ctx.turn.to_string() }),
                ),
        );
        orrery_proto::Verdict::Continue
    }
}

impl orrery_kernel::Interceptor<orrery_kernel::TurnEnd> for TurnWatch {
    fn can_deny(&self) -> bool {
        false
    }

    fn run(
        &self,
        ctx: &orrery_kernel::InterceptCtx<'_>,
        summary: &orrery_kernel::TurnSummary,
    ) -> orrery_proto::Verdict<orrery_kernel::TurnSummary> {
        self.0.publish(
            BusEvent::new(EventKind::Turn, "settled")
                .agent(&ctx.agent.agent)
                .detail(json!({
                    "session": ctx.session.to_string(),
                    "turn": summary.turn.to_string(),
                    "passes": summary.passes,
                    "toolCalls": summary.tool_calls,
                    "usage": summary.usage,
                })),
        );
        orrery_proto::Verdict::Continue
    }
}

/// `tool` started and settled, around every dispatched call: the tool, the
/// outcome's kind and the duration — never the output.
pub(crate) struct ToolWatch {
    pub(crate) bus: orrery_ext_api::events::EventBus,
    pub(crate) inner: std::sync::Arc<dyn orrery_tools::ToolHost>,
}

#[async_trait::async_trait]
impl orrery_tools::ToolHost for ToolWatch {
    async fn call(
        &self,
        r#ref: &orrery_proto::ToolRef,
        input: serde_json::Value,
        ctx: &orrery_tools::CallCtx,
    ) -> Result<orrery_proto::Outcome, orrery_tools::ToolError> {
        let (tool, call) = (r#ref.to_string(), ctx.call.to_string());
        self.bus.publish(
            BusEvent::new(EventKind::Tool, "started")
                .agent(&ctx.scope.agent)
                .detail(json!({ "tool": tool, "call": call })),
        );
        let started = std::time::Instant::now();
        let outcome = self.inner.call(r#ref, input, ctx).await;
        let kind = match &outcome {
            Ok(o) => serde_json::to_value(o)
                .ok()
                .and_then(|v| {
                    v.get("kind")
                        .or_else(|| v.get("t"))
                        .and_then(|k| k.as_str())
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| {
                    format!("{o:?}")
                        .split([' ', '{', '('])
                        .next()
                        .unwrap_or("")
                        .to_lowercase()
                }),
            Err(_) => "error".to_owned(),
        };
        self.bus.publish(
            BusEvent::new(EventKind::Tool, "settled")
                .agent(&ctx.scope.agent)
                .detail(json!({
                    "tool": tool,
                    "call": call,
                    "outcome": kind,
                    "ms": started.elapsed().as_millis() as u64,
                })),
        );
        outcome
    }
}

/// `context` compacted: what it covered and what it cost, around whichever
/// compactor is in force.
pub(crate) struct CompactWatch {
    pub(crate) bus: orrery_ext_api::events::EventBus,
    pub(crate) inner: std::sync::Arc<dyn orrery_kernel::Compactor>,
}

#[async_trait::async_trait]
impl orrery_kernel::Compactor for CompactWatch {
    async fn compact(
        &self,
        plan: &orrery_kernel::CompactPlan,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<orrery_kernel::Compacted, orrery_kernel::CompactError> {
        let done = self.inner.compact(plan, cancel).await;
        if let Ok(c) = &done {
            self.bus.publish(
                BusEvent::new(EventKind::Context, "compacted").detail(json!({
                    "branch": plan.branch.to_string(),
                    "messages": plan.messages.len(),
                    "attempt": plan.attempt,
                    "usage": c.usage,
                })),
            );
        }
        done
    }

    fn can_compact(&self) -> bool {
        self.inner.can_compact()
    }
}
