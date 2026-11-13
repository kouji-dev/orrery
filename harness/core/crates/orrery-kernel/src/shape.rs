//! The context builder, and the edits a shaper makes to its history (decision 0080).
//!
//! [`KernelContext`] is the assembly, given a name: the top as it was last
//! answered, the cache breakpoint after it, then recalled memory, history and
//! the newest input. A [`ContextShaper`] — the extension chosen
//! with `context = "<name>"` — never builds a draft. It is shown the branch as
//! entries and answers with [`ContextEdit`]s by entry id, which the kernel
//! applies to the history only: after the breakpoint, never to a system
//! section, the tool descriptors or the newest input. What was applied is
//! recorded as a `context.edit` entry, so a replay shows what the model saw.

use async_trait::async_trait;
use orrery_proto::{Message, MessageRole, TokenBudget, ToolDescriptor, TurnId};
use serde::{Deserialize, Serialize};

use crate::context::{ContextDraft, Section, tools_section};
use crate::stage::StageAt;

/// What the kernel hands a builder each pass.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextParts {
    /// The top, as it was last answered ([`crate::top`]).
    pub top: Vec<Section>,
    /// The tools in the request's `tools` field.
    pub tools: Vec<ToolDescriptor>,
    /// The tools listed as text, for a provider with no native tools
    /// (decision 0118 §6). Empty for every other.
    pub listed: Vec<ToolDescriptor>,
    /// Recalled memory, when an interceptor put some here.
    pub recalled: Vec<Message>,
    /// The conversation so far, without the newest input.
    pub history: Vec<Message>,
    /// The newest input.
    pub input: Message,
}

/// Assembles one pass's draft from its parts.
///
/// Sync and in process: the order is the kernel's, so the cache breakpoint is
/// computed in one place. A remote extension shapes history through a
/// [`ContextShaper`] instead.
pub trait ContextBuilder: Send + Sync {
    /// The draft for these parts.
    fn build(&self, parts: ContextParts) -> ContextDraft;
}

/// The kernel's own assembly: the top, then the breakpoint, then recalled,
/// history and the input.
#[derive(Copy, Clone, Debug, Default)]
pub struct KernelContext;

impl ContextBuilder for KernelContext {
    fn build(&self, parts: ContextParts) -> ContextDraft {
        let mut system = parts.top;
        if !parts.listed.is_empty() {
            system.push(Section::new("tools", tools_section(&parts.listed)));
        }
        // Everything above this is stable from pass to pass.
        let cache_breakpoint = system.len();
        ContextDraft {
            system,
            cache_breakpoint,
            recalled: parts.recalled,
            history: parts.history,
            input: parts.input,
            tools: parts.tools,
            tail: Vec::new(),
            tail_at: None,
        }
    }
}

/// One entry of the branch, as a shaper sees it: previews, not bodies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntryRef {
    /// The turn row's id.
    pub id: TurnId,
    /// Its kind's tag: `user`, `assistant`, `tool-result`, …
    pub kind: String,
    /// What it costs in this pass.
    pub tokens: u64,
    /// The start of its text.
    pub preview: String,
}

/// The branch from its last compaction on, newest last, without the newest
/// input (which no edit may touch).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContextView {
    /// The editable entries.
    pub entries: Vec<EntryRef>,
    /// The last entry the shaper was shown, on an earlier pass.
    pub since: Option<TurnId>,
    /// What the whole context may take this pass.
    pub budget: TokenBudget,
}

/// One change to what a pass sends, by entry id.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum ContextEdit {
    /// Leave these entries out.
    Omit {
        /// Which.
        entries: Vec<TurnId>,
    },
    /// Send this text in place of these entries.
    Replace {
        /// Which.
        entries: Vec<TurnId>,
        /// What stands in for them.
        text: String,
    },
    /// Add a message after this entry.
    Insert {
        /// Where.
        after: TurnId,
        /// What.
        text: String,
    },
    /// Send this line in place of a tool result, and keep its call (decision
    /// 0119 §2). The original stays in the session.
    #[serde(rename = "clear")]
    Clear {
        /// The result's entry.
        entry: TurnId,
        /// What stands in for it.
        text: String,
    },
}

/// What a `context.build` remote interceptor is handed: the view and the
/// edits made so far.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContextPass {
    /// The branch.
    pub view: ContextView,
    /// The shaper's edits, and every earlier interceptor's.
    pub edits: Vec<ContextEdit>,
}

/// Shapes the history part of each pass (`context = "<name>"`). Absent by
/// default: then no view is built and nothing is sent anywhere.
#[async_trait]
pub trait ContextShaper: Send + Sync {
    /// The edits for this pass. An empty answer changes nothing.
    async fn shape(&self, at: &StageAt, view: &ContextView) -> Vec<ContextEdit>;
}

/// The first characters of a message's text, for a view.
pub(crate) fn preview(message: &Message) -> String {
    const MAX: usize = 200;
    let text = message
        .content
        .iter()
        .filter_map(|b| match b {
            orrery_proto::ContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    text.chars().take(MAX).collect()
}

/// `rows` grown so a tool call never loses its result, or a result its call:
/// every message sharing a call id with one already in the set joins it.
/// Sorted, without repeats.
fn with_pairs(history: &[Message], mut rows: Vec<usize>) -> Vec<usize> {
    use orrery_proto::ContentBlock;
    let calls = |m: &Message| {
        m.content
            .iter()
            .filter_map(|b| match b {
                ContentBlock::ToolUse { call, .. } | ContentBlock::ToolResult { call, .. } => {
                    Some(*call)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    loop {
        let open: Vec<_> = rows.iter().flat_map(|&i| calls(&history[i])).collect();
        let more: Vec<usize> = (0..history.len())
            .filter(|i| !rows.contains(i) && calls(&history[*i]).iter().any(|c| open.contains(c)))
            .collect();
        if more.is_empty() {
            break;
        }
        rows.extend(more);
    }
    rows.sort_unstable();
    rows.dedup();
    rows
}

/// Apply edits to a draft's history and say which were applied.
///
/// `ids` runs beside `draft.history`: the entry each message came from, `None`
/// for one no edit may name. Only `history` changes, so the system sections,
/// the breakpoint, the tools and the newest input are untouched whatever the
/// edits say. An edit naming no entry in `ids` is dropped, and an edit that
/// names some is applied, and recorded, with only those. An omit or replace
/// that names one half of a tool call takes the other half with it, so the
/// model is never sent a call without its result or a result without its call.
pub fn apply_edits(
    draft: &mut ContextDraft,
    ids: &mut Vec<Option<TurnId>>,
    edits: Vec<ContextEdit>,
) -> Vec<ContextEdit> {
    if ids.len() != draft.history.len() {
        // Something rewrote the history after the ids were taken: no id can be
        // trusted to name the message beside it.
        return Vec::new();
    }
    let mut applied = Vec::new();
    for edit in edits {
        let at =
            |id: &TurnId, ids: &[Option<TurnId>]| ids.iter().position(|x| x.as_ref() == Some(id));
        match edit {
            ContextEdit::Omit { entries } => {
                let rows = with_pairs(
                    &draft.history,
                    entries.iter().filter_map(|e| at(e, ids)).collect(),
                );
                if rows.is_empty() {
                    continue;
                }
                let found: Vec<TurnId> = rows.iter().filter_map(|&i| ids[i]).collect();
                for &i in rows.iter().rev() {
                    ids.remove(i);
                    draft.history.remove(i);
                }
                applied.push(ContextEdit::Omit { entries: found });
            }
            ContextEdit::Replace { entries, text } => {
                let rows = with_pairs(
                    &draft.history,
                    entries.iter().filter_map(|e| at(e, ids)).collect(),
                );
                let Some(&first) = rows.first() else {
                    continue;
                };
                let found: Vec<TurnId> = rows.iter().filter_map(|&i| ids[i]).collect();
                for &i in rows.iter().skip(1).rev() {
                    ids.remove(i);
                    draft.history.remove(i);
                }
                draft.history[first] = Message::text(MessageRole::User, text.clone());
                ids[first] = None;
                applied.push(ContextEdit::Replace {
                    entries: found,
                    text,
                });
            }
            ContextEdit::Insert { after, text } => {
                let Some(i) = at(&after, ids) else { continue };
                draft
                    .history
                    .insert(i + 1, Message::text(MessageRole::User, text.clone()));
                ids.insert(i + 1, None);
                applied.push(ContextEdit::Insert { after, text });
            }
            ContextEdit::Clear { entry, text } => {
                if clear_result(draft, ids, &entry, &text) {
                    applied.push(ContextEdit::Clear { entry, text });
                }
            }
        }
    }
    applied
}

/// Put `text` in place of the tool result at `entry`, keeping its call id, so
/// the model is never sent a call without a result. `false` when the entry is
/// not a tool result in this draft.
pub(crate) fn clear_result(
    draft: &mut ContextDraft,
    ids: &[Option<TurnId>],
    entry: &TurnId,
    text: &str,
) -> bool {
    let Some(i) = ids.iter().position(|x| x.as_ref() == Some(entry)) else {
        return false;
    };
    clear_at(draft, i, text)
}

/// [`clear_result`] at a known position in the history.
pub(crate) fn clear_at(draft: &mut ContextDraft, i: usize, text: &str) -> bool {
    let Some(message) = draft.history.get_mut(i) else {
        return false;
    };
    let mut found = false;
    for block in &mut message.content {
        if let orrery_proto::ContentBlock::ToolResult { outcome, .. } = block {
            *outcome = orrery_proto::Outcome::Ok {
                surface: None,
                value: Some(serde_json::Value::String(text.to_owned())),
            };
            found = true;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts() -> ContextParts {
        ContextParts {
            top: vec![
                Section::new("base", "base"),
                Section::new("agent", "agent"),
                Section::new("skills", "s1\n\ns2"),
            ],
            tools: Vec::new(),
            listed: Vec::new(),
            recalled: Vec::new(),
            history: vec![
                Message::text(MessageRole::User, "one"),
                Message::text(MessageRole::Assistant, "two"),
                Message::text(MessageRole::User, "three"),
            ],
            input: Message::text(MessageRole::User, "now"),
        }
    }

    /// The default builder is the top as answered, with no tool list.
    #[test]
    fn default_builder_output_is_the_top_and_the_log() {
        let p = parts();
        let draft = KernelContext.build(p.clone());
        let expected = ContextDraft {
            system: vec![
                Section::new("base", "base"),
                Section::new("agent", "agent"),
                Section::new("skills", "s1\n\ns2"),
            ],
            cache_breakpoint: 3,
            recalled: Vec::new(),
            history: p.history,
            input: p.input,
            tools: Vec::new(),
            tail: Vec::new(),
            tail_at: None,
        };
        assert_eq!(draft, expected);
    }

    /// A provider with no native tools gets the list as text, and only that one.
    #[test]
    fn the_tool_list_is_text_only_when_the_provider_has_no_tools() {
        let tool = ToolDescriptor {
            name: "builtin.read".into(),
            description: "Read a file".into(),
            input_schema: serde_json::json!({}),
            atomic: false,
        };
        let native = KernelContext.build(ContextParts {
            tools: vec![tool.clone()],
            ..parts()
        });
        assert!(native.section_index("tools").is_none());
        let none = KernelContext.build(ContextParts {
            listed: vec![tool],
            ..parts()
        });
        assert!(none.system_text().contains("- builtin.read: Read a file"));
        assert!(none.tools.is_empty());
    }

    /// The tail follows the turn's first input, and only the log is cached.
    #[test]
    fn the_tail_sits_after_the_input_and_outside_the_cached_log() {
        let reminder = Message::text(MessageRole::User, "reminder");
        let mut draft = KernelContext.build(parts());
        draft.tail = vec![reminder.clone()];
        let first = draft.messages();
        assert_eq!(first.last(), Some(&reminder));
        assert_eq!(draft.message_breakpoint(), 3, "the input, not the tail");
        assert_eq!(draft.tail_indices(), 4..5);

        // A later pass of the same turn: it stays where it was.
        draft.tail_at = Some(1);
        let later = draft.messages();
        assert_eq!(later[1], reminder);
        assert_eq!(later.len(), 5);
        assert_eq!(draft.message_breakpoint(), 4, "the newest message");
        assert_eq!(draft.tail_indices(), 1..2);
    }

    /// A clear keeps the call and its result together.
    #[test]
    fn a_clear_replaces_the_result_and_keeps_the_call() {
        use orrery_proto::{CallId, ContentBlock, Outcome};
        let call = CallId::new();
        let result = Message {
            role: MessageRole::User,
            content: vec![ContentBlock::ToolResult {
                call,
                outcome: Outcome::ok(),
            }],
        };
        let mut draft = KernelContext.build(ContextParts {
            history: vec![result],
            ..parts()
        });
        let entry = TurnId::new();
        let mut ids = vec![Some(entry)];
        let applied = apply_edits(
            &mut draft,
            &mut ids,
            vec![ContextEdit::Clear {
                entry,
                text: "[cleared]".into(),
            }],
        );
        assert_eq!(applied.len(), 1);
        let ContentBlock::ToolResult {
            outcome,
            call: kept,
        } = &draft.history[0].content[0]
        else {
            panic!("still a result");
        };
        assert_eq!(*kept, call);
        assert_eq!(outcome.model_len(), "\"[cleared]\"".len() as u64);
    }

    /// Edits touch history only; an id that is not editable (the newest input's)
    /// is dropped.
    #[test]
    fn edits_apply_after_the_breakpoint_only() {
        let mut draft = KernelContext.build(parts());
        let before = draft.clone();
        let [a, b, c, newest] = [TurnId::new(), TurnId::new(), TurnId::new(), TurnId::new()];
        let mut ids = vec![Some(a), Some(b), Some(c)];
        let applied = apply_edits(
            &mut draft,
            &mut ids,
            vec![
                ContextEdit::Omit {
                    entries: vec![a, newest],
                },
                ContextEdit::Replace {
                    entries: vec![newest],
                    text: "nope".into(),
                },
                ContextEdit::Insert {
                    after: c,
                    text: "note".into(),
                },
                ContextEdit::Replace {
                    entries: vec![b],
                    text: "short".into(),
                },
            ],
        );
        assert_eq!(draft.system, before.system);
        assert_eq!(draft.cache_breakpoint, before.cache_breakpoint);
        assert_eq!(draft.input, before.input);
        assert_eq!(draft.tools, before.tools);
        assert_eq!(
            draft.history,
            vec![
                Message::text(MessageRole::User, "short"),
                Message::text(MessageRole::User, "three"),
                Message::text(MessageRole::User, "note"),
            ]
        );
        assert_eq!(
            applied,
            vec![
                ContextEdit::Omit { entries: vec![a] },
                ContextEdit::Insert {
                    after: c,
                    text: "note".into()
                },
                ContextEdit::Replace {
                    entries: vec![b],
                    text: "short".into()
                },
            ]
        );
    }

    /// Omitting the call takes its result with it, and the other way round.
    #[test]
    fn omit_drops_a_tool_call_and_its_result_together() {
        use orrery_proto::{CallId, ContentBlock, Outcome};
        let call = CallId::new();
        let use_msg = Message {
            role: MessageRole::Assistant,
            content: vec![ContentBlock::ToolUse {
                call,
                name: "x.y".into(),
                input: serde_json::json!({}),
            }],
        };
        let result_msg = Message {
            role: MessageRole::User,
            content: vec![ContentBlock::ToolResult {
                call,
                outcome: Outcome::ok(),
            }],
        };
        let keep = Message::text(MessageRole::User, "keep");
        for omitted in [0, 1] {
            let mut draft = KernelContext.build(ContextParts {
                history: vec![use_msg.clone(), result_msg.clone(), keep.clone()],
                ..parts()
            });
            let [a, b, c] = [TurnId::new(), TurnId::new(), TurnId::new()];
            let mut ids = vec![Some(a), Some(b), Some(c)];
            let named = [a, b][omitted];
            let applied = apply_edits(
                &mut draft,
                &mut ids,
                vec![ContextEdit::Omit {
                    entries: vec![named],
                }],
            );
            assert_eq!(draft.history, vec![keep.clone()]);
            assert_eq!(ids, vec![Some(c)]);
            assert_eq!(
                applied,
                vec![ContextEdit::Omit {
                    entries: vec![a, b]
                }]
            );
        }
    }
}
