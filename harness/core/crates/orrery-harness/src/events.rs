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
