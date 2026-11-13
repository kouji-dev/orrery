//! `context.build`: the assembly order is fixed, and the reason is cost.
//!
//! ```text
//! the top, answered at a turn boundary at most (crate::top):
//!   base, instructions, agent, spawned, skill index, focus
//!   tool list, only for a provider with no native tools
//!   ────────────────── cache_breakpoint
//! the log, which only grows until a checkpoint:
//!   recalled memory
//!   history
//!   this input
//! the tail, for this turn only:
//!   context sections, kept right after the turn's input
//! ```
//!
//! Stable prefix first. A memory provider injecting near the top would
//! invalidate the provider's prompt cache on **every pass**, which is the kind
//! of regression nobody notices until the bill arrives. The breakpoint handed to
//! the provider is computed here and nowhere else.
//!
//! Nothing reaches the model without passing through here: the visible tool set,
//! the active skills and anything recalled are settled at this phase rather than
//! at the provider.

use async_trait::async_trait;
use orrery_proto::{
    BranchId, Message, MessageRole, Seq, TokenBudget, ToolDescriptor, Usage, UserInput,
};
use orrery_session::RecalledEntry;
use tokio_util::sync::CancellationToken;

/// One block of the system prompt, named so that a rewrite can find the one it
/// meant.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Section {
    /// `base`, `agent`, `tools`, `skills`, or whatever an interceptor added.
    pub name: String,
    /// The text.
    pub text: String,
}

impl Section {
    /// A named block.
    #[must_use]
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
        }
    }
}

/// Everything that is about to be sent, before it is a request.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextDraft {
    /// The stable prefix, in assembly order.
    pub system: Vec<Section>,
    /// How many leading `system` sections are the cached prefix. Everything
    /// above this index is stable from pass to pass.
    pub cache_breakpoint: usize,
    /// The volatile suffix begins here.
    pub recalled: Vec<Message>,
    /// The conversation so far.
    pub history: Vec<Message>,
    /// What was submitted this turn.
    pub input: Message,
    /// The tools the model may call, as the registry offered them.
    pub tools: Vec<ToolDescriptor>,
    /// Context sections: for this turn only, never part of the cached log.
    pub tail: Vec<Message>,
    /// How many of `history` come before the tail. `None`: the input is this
    /// turn's first message, and the tail follows it.
    pub tail_at: Option<usize>,
}

impl ContextDraft {
    /// The system prompt as one string.
    #[must_use]
    pub fn system_text(&self) -> String {
        self.system
            .iter()
            .map(|s| s.text.as_str())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// The conversation, oldest first: recalled, then history, then the input,
    /// with the tail right after this turn's first input.
    #[must_use]
    pub fn messages(&self) -> Vec<Message> {
        self.message_refs().cloned().collect()
    }

    /// [`messages`](Self::messages) by reference, in the same order: what a
    /// count needs, without cloning the conversation.
    pub fn message_refs(&self) -> impl Iterator<Item = &Message> {
        let at = self.tail_at.filter(|at| *at <= self.history.len());
        let (before, after) = self.history.split_at(at.unwrap_or(self.history.len()));
        let none: &[Message] = &[];
        let (early, late) = if at.is_some() {
            (self.tail.as_slice(), none)
        } else {
            (none, self.tail.as_slice())
        };
        self.recalled
            .iter()
            .chain(before)
            .chain(early)
            .chain(after)
            .chain(std::iter::once(&self.input))
            .chain(late)
    }

    /// [`messages`](Self::messages), moved out rather than cloned: what a
    /// request is built from once the draft is done with.
    #[must_use]
    pub fn into_messages(self) -> Vec<Message> {
        let at = self.tail_at.filter(|at| *at <= self.history.len());
        let mut history = self.history;
        // The history's own buffer when nothing goes before it: no move of every message.
        let mut out = if self.recalled.is_empty() {
            Vec::new()
        } else {
            self.recalled
        };
        let after = match at {
            Some(at) => history.split_off(at),
            None => Vec::new(),
        };
        if out.is_empty() {
            out = history;
        } else {
            out.append(&mut history);
        }
        match at {
            Some(_) => {
                out.extend(self.tail);
                out.extend(after);
                out.push(self.input);
            }
            None => {
                out.push(self.input);
                out.extend(self.tail);
            }
        }
        out
    }

    /// Where the tail sits in [`messages`](Self::messages).
    #[must_use]
    pub fn tail_indices(&self) -> std::ops::Range<usize> {
        let start = self.recalled.len()
            + match self.tail_at.filter(|at| *at <= self.history.len()) {
                Some(at) => at,
                None => self.history.len() + 1,
            };
        start..start + self.tail.len()
    }

    /// Where the provider's prompt cache should key, as an index into
    /// [`messages`](Self::messages).
    ///
    /// Everything before this pass's own input has been sent before and will be
    /// sent again unchanged; the input has not. A provider without a cache
    /// ignores it, and that degradation is a no-op rather than an error.
    #[must_use]
    pub fn message_breakpoint(&self) -> usize {
        let before = self.recalled.len() + self.history.len();
        match self.tail_at.filter(|at| *at <= self.history.len()) {
            Some(_) => before + self.tail.len(),
            None => before,
        }
    }

    /// Which section holds the tool descriptors, if any does.
    #[must_use]
    pub fn section_index(&self, name: &str) -> Option<usize> {
        self.system.iter().position(|s| s.name == name)
    }
}

/// What a compaction is being asked to do.
#[derive(Clone, Debug, PartialEq)]
pub struct CompactPlan {
    /// The branch whose history is too long.
    pub branch: BranchId,
    /// The last sequence number the summary will stand in for.
    pub upto: Seq,
    /// What is being summarised.
    pub messages: Vec<Message>,
    /// What it has to fit into afterwards.
    pub target: TokenBudget,
    /// Which attempt this is, one-based.
    pub attempt: u32,
    /// What the summary must keep (`context.compact {focus}`).
    pub focus: Option<String>,
    /// Text added to the summariser's prompt for this one compaction
    /// (`context.compact {instructions}`).
    pub instructions: Option<String>,
}

/// What a compaction produced.
#[derive(Clone, Debug, PartialEq)]
pub struct Compacted {
    /// The summary that stands in for what it covered.
    pub summary: String,
    /// What producing it cost. Charged to the turn, like anything else.
    pub usage: Usage,
    /// A compactor's own answer for the top: first answer wins at the rebuild
    /// (decision 0120 §4).
    pub top: Option<Vec<Section>>,
}

/// A compaction that could not be done.
#[non_exhaustive]
#[derive(Debug, Clone, thiserror::Error)]
pub enum CompactError {
    /// Nothing is configured to compact with.
    #[error("no compactor is configured")]
    Unavailable,
    /// The compactor tried and failed.
    #[error("compaction failed: {message}")]
    Failed {
        /// What went wrong.
        message: String,
    },
    /// It was cancelled, like anything else charged to the turn.
    #[error("compaction was cancelled")]
    Cancelled,
}

/// `context.compact` — **the one phase allowed I/O** (translation #8).
///
/// Named as an exception rather than left implicit: it is async, it takes the
/// turn's cancellation token, and what it costs is charged to the turn that
/// triggered it. Everything else in the phase pipeline is sync and cannot reach
/// anything.
#[async_trait]
pub trait Compactor: Send + Sync {
    /// Shrink what a plan names.
    ///
    /// # Errors
    ///
    /// [`CompactError`] when it cannot. The kernel's answer is to stop with
    /// [`BudgetKind::Tokens`](orrery_proto::BudgetKind), not to fail the turn.
    async fn compact(
        &self,
        plan: &CompactPlan,
        cancel: &CancellationToken,
    ) -> Result<Compacted, CompactError>;

    /// Whether this compactor can shrink anything at all.
    ///
    /// A harness with none cannot keep a long conversation whole, and stopping
    /// every turn once it overflows ends the conversation for good. So when
    /// this is `false` the kernel sends the newest turns that fit and reports
    /// how many it left out — visibly, never silently.
    fn can_compact(&self) -> bool {
        true
    }
}

/// The compactor of a harness that has not been given one.
///
/// Refuses, so a context that does not fit stops the turn with a budget reason
/// rather than being silently truncated into a model that will then answer
/// about half a conversation.
#[derive(Copy, Clone, Debug, Default)]
pub struct NoCompactor;

#[async_trait]
impl Compactor for NoCompactor {
    async fn compact(
        &self,
        _plan: &CompactPlan,
        _cancel: &CancellationToken,
    ) -> Result<Compacted, CompactError> {
        Err(CompactError::Unavailable)
    }

    fn can_compact(&self) -> bool {
        false
    }
}

/// Where recalled memory comes from.
///
/// A typed hole for plan 12. The kernel calls it at `context.build` and records
/// what came back as a [`TurnKind::Recalled`](orrery_session::TurnKind) row, so
/// the tree shows what the model actually saw rather than a query to re-run.
#[async_trait]
pub trait MemoryRecall: Send + Sync {
    /// What this provider calls itself, for the `Recalled` row.
    fn name(&self) -> &str;

    /// What is worth remembering about this input, within a ceiling.
    async fn recall(&self, input: &UserInput, budget: TokenBudget) -> Vec<RecalledEntry>;

    /// The same answer, split by the store that gave it.
    ///
    /// The kernel writes one [`TurnKind::Recalled`](orrery_session::TurnKind)
    /// row per pair, so a replay says **which** store said what — which is why
    /// this and not `recall` is what the turn calls. The default is the single
    /// store [`name`](MemoryRecall::name) describes; an implementation over
    /// several providers overrides it and keeps them apart.
    async fn recall_rows(
        &self,
        input: &UserInput,
        budget: TokenBudget,
    ) -> Vec<(String, Vec<RecalledEntry>)> {
        let entries = self.recall(input, budget).await;
        if entries.is_empty() {
            Vec::new()
        } else {
            vec![(self.name().to_owned(), entries)]
        }
    }
}

/// The memory of a harness that has not been given one.
#[derive(Copy, Clone, Debug, Default)]
pub struct NoMemory;

#[async_trait]
impl MemoryRecall for NoMemory {
    fn name(&self) -> &str {
        "none"
    }

    async fn recall(&self, _input: &UserInput, _budget: TokenBudget) -> Vec<RecalledEntry> {
        Vec::new()
    }
}

/// Render recalled entries as the one message the volatile suffix starts with.
///
/// One message rather than one each, so that eliding memory is one decision.
#[must_use]
pub fn recalled_message(provider: &str, entries: &[RecalledEntry]) -> Option<Message> {
    if entries.is_empty() {
        return None;
    }
    Some(Message::text(
        MessageRole::User,
        entries
            .iter()
            .map(|e| format!("[{provider}:{}] {}", e.key, e.text))
            .collect::<Vec<_>>()
            .join("\n"),
    ))
}

/// The user's input as a message.
#[must_use]
pub fn input_message(input: &UserInput) -> Message {
    let mut content = vec![orrery_proto::ContentBlock::Text {
        text: input.text.clone(),
    }];
    content.extend(input.attachments.iter().cloned());
    Message {
        role: MessageRole::User,
        content,
    }
}

/// The tool descriptors, as the stable section of the system prompt.
///
/// Rendered here rather than at the provider so that two providers are shown the
/// same list in the same order, and so that `context::tool_order_is_stable` can
/// compare bytes.
#[must_use]
pub fn tools_section(tools: &[ToolDescriptor]) -> String {
    if tools.is_empty() {
        return String::new();
    }
    // An index, not the schemas. The descriptors, schemas and all, go to the
    // provider natively with every request; repeating them here sent every
    // tool twice, which on a small local model was most of the window before
    // anybody had typed a word.
    let mut out = String::from("# Tools\n");
    for tool in tools {
        let summary = tool.description.lines().next().unwrap_or_default();
        let atomic = if tool.atomic { " (all-or-nothing)" } else { "" };
        out.push_str(&format!("- {}: {summary}{atomic}\n", tool.name));
    }
    out
}

/// The default compactor (decision 0080 §7): one call to the summariser's
/// model per compaction.
///
/// The prompt it is built with is the `summariser` role's agent prompt, and it
/// **replaces** the harness's base prompt: the summariser is not the agent.
/// A plan's `instructions` are added to it for that one compaction, and its
/// `focus` is said in the request. What the call cost comes back in
/// [`Compacted::usage`], which the kernel writes on the `Summary` row.
pub struct SummaryCompactor {
    provider: std::sync::Arc<dyn orrery_provider::Provider>,
    model: String,
    prompt: String,
    max_output_tokens: u64,
    effort: Option<String>,
}

impl std::fmt::Debug for SummaryCompactor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SummaryCompactor")
            .field("provider", &self.provider.id())
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

/// What the summariser is told when no role gives it a prompt.
pub const SUMMARISER_PROMPT: &str = "Summarise the conversation for a model that will continue it. Keep decisions, file paths, open tasks and anything the person asked for.";

impl SummaryCompactor {
    /// Summarise with `model` on `provider`, told `prompt` and nothing else.
    #[must_use]
    pub fn new(
        provider: std::sync::Arc<dyn orrery_provider::Provider>,
        model: impl Into<String>,
        prompt: impl Into<String>,
    ) -> Self {
        Self {
            provider,
            model: model.into(),
            prompt: prompt.into(),
            max_output_tokens: 2_048,
            effort: None,
        }
    }

    /// Write summaries of at most this many tokens.
    #[must_use]
    pub fn with_max_output_tokens(mut self, tokens: u64) -> Self {
        self.max_output_tokens = tokens;
        self
    }

    /// Ask the model for this effort (`[agents.summariser] effort`).
    #[must_use]
    pub fn with_effort(mut self, effort: Option<String>) -> Self {
        self.effort = effort;
        self
    }

    /// The request one compaction sends.
    #[must_use]
    pub fn request(&self, plan: &CompactPlan) -> orrery_provider::ModelRequest {
        let mut request = summary_request(&self.model, &self.prompt, self.max_output_tokens, plan);
        request.effort = self.effort.clone();
        request
    }
}

/// The summariser's request: its own prompt as the whole system prompt, the
/// plan's instructions after it, no tools.
pub(crate) fn summary_request(
    model: &str,
    prompt: &str,
    max_output_tokens: u64,
    plan: &CompactPlan,
) -> orrery_provider::ModelRequest {
    let mut system = prompt.to_owned();
    if let Some(extra) = plan
        .instructions
        .as_deref()
        .filter(|t| !t.trim().is_empty())
    {
        system.push_str(
            "

",
        );
        system.push_str(extra);
    }
    let mut ask = String::from("Summarise the conversation above. The summary replaces it.");
    if let Some(focus) = plan.focus.as_deref().filter(|t| !t.trim().is_empty()) {
        ask.push_str(&format!(
            "

Keep, above all: {focus}"
        ));
    }
    let mut messages = cut_for_summary(&plan.messages);
    match messages.last_mut() {
        Some(last) if last.role == MessageRole::User => {
            last.content
                .push(orrery_proto::ContentBlock::Text { text: ask });
        }
        _ => messages.push(Message::text(MessageRole::User, ask)),
    }
    let mut request = orrery_provider::ModelRequest::new(
        model,
        std::sync::Arc::from(messages),
        max_output_tokens,
    );
    request.system = Some(std::sync::Arc::from(system.as_str()));
    request
}

/// How much of one tool result the default summariser reads (decision 0120
/// §5), so a request that overflowed can still be summarised.
const SUMMARY_RESULT_CHARS: usize = 2_000;

/// What the summariser is sent: long results cut, and every message one a
/// provider takes in any position.
///
/// Tool calls and results are written out as text. The summary request
/// declares no tools, and a provider refuses tool blocks without them
/// (Anthropic does). Messages of one role in a row are merged, so the turns
/// still alternate once the results are text.
fn cut_for_summary(messages: &[Message]) -> Vec<Message> {
    use orrery_proto::ContentBlock;
    let mut out: Vec<Message> = Vec::new();
    for m in messages {
        let role = if m.role == MessageRole::System {
            MessageRole::User
        } else {
            m.role
        };
        let content: Vec<ContentBlock> = m
            .content
            .iter()
            .map(|block| match block {
                ContentBlock::ToolUse { name, input, .. } => ContentBlock::Text {
                    text: format!("[called {name} with {input}]"),
                },
                ContentBlock::ToolResult { outcome, .. } => {
                    let text = crate::output::model_text(outcome);
                    let cut: String = text.chars().take(SUMMARY_RESULT_CHARS).collect();
                    let more = if text.chars().count() > SUMMARY_RESULT_CHARS {
                        "… [cut]"
                    } else {
                        ""
                    };
                    ContentBlock::Text {
                        text: format!("[result: {cut}{more}]"),
                    }
                }
                other => other.clone(),
            })
            .collect();
        match out.last_mut() {
            Some(last) if last.role == role => last.content.extend(content),
            _ => out.push(Message { role, content }),
        }
    }
    out
}

#[async_trait]
impl Compactor for SummaryCompactor {
    async fn compact(
        &self,
        plan: &CompactPlan,
        cancel: &CancellationToken,
    ) -> Result<Compacted, CompactError> {
        use futures_util::StreamExt as _;
        // A `<think>` block is reasoning, not summary (decision 0005).
        let mut stream = crate::think::split_inline_thinking(
            self.provider.stream(self.request(plan), cancel.clone()),
        );
        let mut summary = String::new();
        let mut usage = Usage::default();
        loop {
            let next = tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(CompactError::Cancelled),
                item = stream.next() => item,
            };
            match next {
                None => break,
                Some(Err(e)) => {
                    return Err(CompactError::Failed {
                        message: e.to_string(),
                    });
                }
                Some(Ok(orrery_provider::ModelEvent::TextDelta { text })) => {
                    summary.push_str(&text)
                }
                Some(Ok(orrery_provider::ModelEvent::Usage { usage: u })) => usage += u,
                Some(Ok(orrery_provider::ModelEvent::Done { .. })) => break,
                Some(Ok(_)) => {}
            }
        }
        if summary.trim().is_empty() {
            return Err(CompactError::Failed {
                message: format!("`{}` wrote an empty summary", self.model),
            });
        }
        Ok(Compacted {
            summary,
            usage,
            top: None,
        })
    }
}

#[cfg(test)]
mod summary_tests {
    use super::*;

    fn plan(instructions: Option<&str>, focus: Option<&str>) -> CompactPlan {
        CompactPlan {
            branch: BranchId::new(),
            upto: Seq(4),
            messages: vec![Message::text(MessageRole::User, "earlier")],
            target: TokenBudget::default(),
            attempt: 1,
            focus: focus.map(str::to_owned),
            instructions: instructions.map(str::to_owned),
        }
    }

    /// The summary request declares no tools, so it carries no tool blocks:
    /// calls and results are text, and the roles still alternate.
    #[test]
    fn the_summariser_sees_tool_blocks_as_text() {
        use orrery_proto::{CallId, ContentBlock, Outcome};
        let call = CallId::new();
        let mut p = plan(None, None);
        p.messages = vec![
            Message::text(MessageRole::User, "read it"),
            Message {
                role: MessageRole::Assistant,
                content: vec![ContentBlock::ToolUse {
                    call,
                    name: "builtin.read".into(),
                    input: serde_json::json!({ "path": "a" }),
                }],
            },
            Message {
                role: MessageRole::User,
                content: vec![ContentBlock::ToolResult {
                    call,
                    outcome: Outcome::Ok {
                        surface: None,
                        value: Some(serde_json::Value::String("x".repeat(5_000))),
                    },
                }],
            },
        ];
        let r = summary_request("small", "S", 512, &p);
        let roles: Vec<_> = r.messages.iter().map(|m| m.role).collect();
        assert_eq!(
            roles,
            [MessageRole::User, MessageRole::Assistant, MessageRole::User]
        );
        for m in r.messages.iter() {
            for b in &m.content {
                assert!(matches!(b, ContentBlock::Text { .. }), "{b:?}");
            }
        }
        let shown = format!("{:?}", r.messages[2].content[0]);
        assert!(
            shown.contains("[result: ") && shown.contains("[cut]"),
            "{shown}"
        );
    }

    /// The summariser's prompt replaces the base prompt; instructions follow it.
    #[test]
    fn summariser_prompt_replaces_the_base_prompt() {
        let r = summary_request(
            "small",
            "You summarise.",
            512,
            &plan(Some("Drop the logs."), Some("the open bug")),
        );
        assert_eq!(
            r.system.as_deref(),
            Some(
                "You summarise.

Drop the logs."
            )
        );
        assert_eq!(r.model, "small");
        assert!(r.tools.is_empty());
        assert_eq!(r.messages.len(), 1, "the ask joins the last user message");
        let ask = &r.messages[0];
        assert!(
            matches!(&ask.content[1], orrery_proto::ContentBlock::Text { text } if text.contains("the open bug"))
        );

        let bare = summary_request("small", "You summarise.", 512, &plan(None, None));
        assert_eq!(bare.system.as_deref(), Some("You summarise."));
    }
}

#[cfg(test)]
mod draft_tests {
    use super::*;

    fn text_ptr(m: &Message) -> *const u8 {
        match &m.content[0] {
            orrery_proto::ContentBlock::Text { text } => text.as_ptr(),
            other => panic!("{other:?}"),
        }
    }

    fn draft(tail_at: Option<usize>) -> ContextDraft {
        let m = |t: &str| Message::text(MessageRole::User, t);
        ContextDraft {
            system: Vec::new(),
            cache_breakpoint: 0,
            recalled: vec![m("recalled")],
            history: vec![m("h1"), m("h2"), m("h3")],
            input: m("input"),
            tools: Vec::new(),
            tail: vec![m("tail")],
            tail_at,
        }
    }

    /// A pass's request takes the draft's messages in `messages()`'s order,
    /// moved: the history's text is the same allocation, not a copy.
    #[test]
    fn building_the_request_clones_no_message() {
        for tail_at in [None, Some(0), Some(2), Some(3), Some(9)] {
            let draft = draft(tail_at);
            let expected = draft.messages();
            let before: Vec<*const u8> = draft.message_refs().map(text_ptr).collect();
            let moved = draft.into_messages();
            assert_eq!(moved, expected, "tail_at {tail_at:?}");
            let after: Vec<*const u8> = moved.iter().map(text_ptr).collect();
            assert_eq!(after, before, "tail_at {tail_at:?}: a message was copied");
        }
    }
}
