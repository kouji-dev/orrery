//! An agent's `session/update`s as Orrery's model events (decision 0126 §4).

use std::collections::HashMap;

use agent_client_protocol::v1::schema::{
    ContentBlock, PlanEntryStatus, SessionUpdate, StopReason as AcpStop, ToolCallContent,
    ToolCallStatus, ToolKind,
};
use orrery_proto::{CallId, Usage};
use orrery_provider::{ModelEvent, StopReason};

/// What one turn has seen so far.
#[derive(Default, Debug)]
pub struct Turn {
    /// Each of the agent's tool calls, by its id, and whether it ended.
    calls: HashMap<String, (CallId, bool)>,
    /// What it said: the next request is matched on it.
    pub text: String,
    /// The session's cost as last reported, in micro-USD: `usage_update` is a
    /// total for the whole session, which outlives the turn (the process is
    /// parked and reused), so it starts from the previous turn's.
    pub cost: u64,
}

fn text_of(block: &ContentBlock) -> String {
    match block {
        ContentBlock::Text(t) => t.text.clone(),
        _ => String::new(),
    }
}

/// ACP's tool kind as the word it is on the wire: `read`, `edit`…
fn kind_word(kind: &ToolKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "other".to_owned())
}

impl Turn {
    /// A turn on a session that has cost `cost` so far.
    pub fn after(cost: u64) -> Self {
        Self {
            cost,
            ..Self::default()
        }
    }

    /// The events one update makes.
    pub fn update(&mut self, update: &SessionUpdate) -> Vec<ModelEvent> {
        match update {
            SessionUpdate::AgentMessageChunk(chunk) => {
                let text = text_of(&chunk.content);
                self.text.push_str(&text);
                vec![ModelEvent::TextDelta { text }]
            }
            SessionUpdate::AgentThoughtChunk(chunk) => {
                vec![ModelEvent::ThinkingDelta {
                    text: text_of(&chunk.content),
                }]
            }
            SessionUpdate::ToolCall(call) => self.tool(
                &call.tool_call_id.to_string(),
                Some(&call.title),
                Some(&call.kind),
                Some(&call.status),
                &call.content,
            ),
            SessionUpdate::ToolCallUpdate(u) => self.tool(
                &u.tool_call_id.to_string(),
                u.fields.title.as_ref(),
                u.fields.kind.as_ref(),
                u.fields.status.as_ref(),
                u.fields.content.as_deref().unwrap_or_default(),
            ),
            SessionUpdate::UsageUpdate(u) => self.usage(u.cost.as_ref().map(|c| c.amount)),
            SessionUpdate::Plan(plan) => vec![ModelEvent::AgentPlan {
                items: plan
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| orrery_proto::TaskItem {
                        id: i.to_string(),
                        label: e.content.clone(),
                        status: match e.status {
                            PlanEntryStatus::Completed => orrery_proto::Status::Done,
                            PlanEntryStatus::InProgress => orrery_proto::Status::Running,
                            _ => orrery_proto::Status::Pending,
                        },
                    })
                    .collect(),
            }],
            SessionUpdate::AvailableCommandsUpdate(u) => vec![ModelEvent::AgentCommands {
                commands: crate::options::commands_of(&u.available_commands),
            }],
            // Its options are read between turns (`options.rs`).
            _ => Vec::new(),
        }
    }

    fn tool(
        &mut self,
        id: &str,
        title: Option<&String>,
        kind: Option<&ToolKind>,
        status: Option<&ToolCallStatus>,
        content: &[ToolCallContent],
    ) -> Vec<ModelEvent> {
        let mut out = Vec::new();
        if !self.calls.contains_key(id) {
            // A row needs a title; an update for a call never announced
            // starts one with what it has.
            let title = title
                .filter(|t| !t.is_empty())
                .map_or_else(|| "a step".to_owned(), Clone::clone);
            let call = CallId::new();
            self.calls.insert(id.to_owned(), (call, false));
            out.push(ModelEvent::AgentCall {
                call,
                title,
                kind: kind.map_or_else(|| "other".to_owned(), kind_word),
            });
        }
        let ended_as = match status {
            Some(ToolCallStatus::Completed) => Some(true),
            Some(ToolCallStatus::Failed) => Some(false),
            _ => None,
        };
        if let (Some(ok), Some((call, ended))) = (ended_as, self.calls.get_mut(id))
            && !*ended
        {
            *ended = true;
            out.push(ModelEvent::AgentCallDone {
                call: *call,
                ok,
                output: content_text(content),
            });
        }
        out
    }

    fn usage(&mut self, amount: Option<f64>) -> Vec<ModelEvent> {
        let Some(amount) = amount else {
            return Vec::new();
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let total = (amount * 1_000_000.0).round().max(0.0) as u64;
        let spent = total.saturating_sub(self.cost);
        self.cost = total;
        if spent == 0 {
            return Vec::new();
        }
        vec![ModelEvent::Usage {
            usage: Usage {
                micro_usd: Some(spent),
                ..Usage::default()
            },
        }]
    }

    /// Calls still open at the end: closed as cut short, so no row spins.
    pub fn close(&mut self) -> Vec<ModelEvent> {
        self.calls
            .values_mut()
            .filter(|(_, ended)| !*ended)
            .map(|(call, ended)| {
                *ended = true;
                ModelEvent::AgentCallDone {
                    call: *call,
                    ok: false,
                    output: "the turn ended before this step did".to_owned(),
                }
            })
            .collect()
    }
}

/// A tool call's content as text: its text, a diff as the file it changed.
#[must_use]
pub fn content_text(content: &[ToolCallContent]) -> String {
    content
        .iter()
        .filter_map(|c| match c {
            ToolCallContent::Content(c) => Some(text_of(&c.content)),
            ToolCallContent::Diff(d) => Some(format!("edited {}", d.path.display())),
            ToolCallContent::Terminal(_) => Some("ran in a terminal".to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// ACP's stop reason as Orrery's.
#[must_use]
pub fn stop_of(reason: &AcpStop) -> StopReason {
    match reason {
        AcpStop::MaxTokens => StopReason::MaxTokens,
        AcpStop::Refusal => StopReason::Refusal,
        _ => StopReason::EndTurn,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn up(value: serde_json::Value) -> SessionUpdate {
        serde_json::from_value(value).expect("a session update")
    }

    #[test]
    fn text_and_a_tool_row_from_updates() {
        let mut t = Turn::default();
        let said = t.update(&up(json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "hi" }
        })));
        assert_eq!(said, vec![ModelEvent::TextDelta { text: "hi".into() }]);
        let started = t.update(&up(json!({
            "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Read a.rs",
            "kind": "read", "status": "pending"
        })));
        assert!(
            matches!(&started[..], [ModelEvent::AgentCall { title, kind, .. }] if title == "Read a.rs" && kind == "read")
        );
        let done = t.update(&up(json!({
            "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed",
            "content": [{ "type": "content", "content": { "type": "text", "text": "ok" } }]
        })));
        assert!(
            matches!(&done[..], [ModelEvent::AgentCallDone { ok: true, output, .. }] if output == "ok")
        );
        assert!(t.close().is_empty());
        assert_eq!(t.text, "hi");
    }

    #[test]
    fn cost_is_a_running_total() {
        let mut t = Turn::default();
        let cost = |a: f64| {
            up(
                json!({ "sessionUpdate": "usage_update", "used": 1, "size": 2, "cost": { "amount": a, "currency": "USD" } }),
            )
        };
        assert!(
            matches!(&t.update(&cost(0.01))[..], [ModelEvent::Usage { usage }] if usage.micro_usd == Some(10_000))
        );
        assert!(
            matches!(&t.update(&cost(0.015))[..], [ModelEvent::Usage { usage }] if usage.micro_usd == Some(5_000))
        );
        assert!(t.update(&cost(0.015)).is_empty());
        // The next turn on the same session charges only what it adds.
        let mut next = Turn::after(t.cost);
        assert!(
            matches!(&next.update(&cost(0.02))[..], [ModelEvent::Usage { usage }] if usage.micro_usd == Some(5_000))
        );
    }

    #[test]
    fn a_plan_is_a_task_list() {
        let mut t = Turn::default();
        let out = t.update(&up(json!({ "sessionUpdate": "plan", "entries": [
            { "content": "read", "priority": "high", "status": "completed" },
            { "content": "edit", "priority": "high", "status": "in_progress" },
        ] })));
        let [ModelEvent::AgentPlan { items }] = &out[..] else {
            panic!("{out:?}")
        };
        assert_eq!(items[0].status, orrery_proto::Status::Done);
        assert_eq!(items[1].label, "edit");
    }

    #[test]
    fn an_open_call_is_closed_at_the_end() {
        let mut t = Turn::default();
        t.update(&up(
            json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "title": "x" }),
        ));
        assert!(matches!(
            &t.close()[..],
            [ModelEvent::AgentCallDone { ok: false, .. }]
        ));
    }
}
