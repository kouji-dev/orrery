//! The context parts an extension may replace or add to (decision 0080), as
//! the kernel takes them:
//!
//! - [`RpcShaper`]: `context = "<name>"`, a builder's edits to each pass;
//! - [`Sections`] and [`SectionsBuilder`]: context sections in the tail, after
//!   the log, read from state with no call or rendered by a handler under a
//!   short deadline, once a turn;
//! - [`summariser`] and [`ExtCompactor`]: the default compactor (the
//!   `summariser` role) and `compactor = "<name>"`;
//! - [`ExtRecall`]: recall at turn start from `memory = "<name>"`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::context::ContextSectionDecl;
use orrery_ext_api::hooks::{
    CompactorHandler, ContextBuilderHandler, ContextSectionHandler, MemoryHandler,
};
use orrery_ext_api::offer::{Caller, ExtRegistry};
use orrery_kernel::{
    CompactError, CompactPlan, Compacted, Compactor, ContextBuilder, ContextDraft, ContextEdit,
    ContextParts, ContextShaper, ContextView, KernelContext, MemoryRecall, SUMMARISER_PROMPT,
    StageAt, SummaryCompactor,
};
use orrery_proto::{Message, MessageRole, TokenBudget, UserInput};
use orrery_session::RecalledEntry;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::stage::{Conversation, call_at, kernel_edits, wire_view};

/// `context = "<name>"`: an extension's builder, as the kernel's shaper. The
/// kernel bounds each answer by the deadline it was given with it.
pub struct RpcShaper {
    handler: Arc<dyn ContextBuilderHandler>,
    conversation: Conversation,
}

impl RpcShaper {
    /// A shaper over `handler`.
    #[must_use]
    pub fn new(handler: Arc<dyn ContextBuilderHandler>, conversation: Conversation) -> Self {
        Self {
            handler,
            conversation,
        }
    }
}

#[async_trait]
impl ContextShaper for RpcShaper {
    async fn shape(&self, at: &StageAt, view: &ContextView) -> Vec<ContextEdit> {
        let call = call_at(&self.conversation, &at.agent, Some(at.turn));
        kernel_edits(self.handler.build(&call, wire_view(view)).await)
    }
}

/// `context = "<name>"` answering the top: a builder's `top`, behind the seam
/// Orrery's default uses (decision 0115 §5).
pub struct ExtTop {
    handler: Arc<dyn ContextBuilderHandler>,
    conversation: Conversation,
}

impl ExtTop {
    /// Over `handler`.
    #[must_use]
    pub fn new(handler: Arc<dyn ContextBuilderHandler>, conversation: Conversation) -> Self {
        Self {
            handler,
            conversation,
        }
    }
}

#[async_trait]
impl orrery_kernel::TopBuilder for ExtTop {
    fn every_turn(&self) -> bool {
        self.handler.every_turn()
    }

    async fn top(&self, ask: &orrery_kernel::TopAsk) -> Option<Vec<orrery_kernel::Section>> {
        let at = call_at(&self.conversation, &ask.agent, None);
        let sections = ask
            .sections
            .iter()
            .map(|s| orrery_ext_api::wire::TopSection {
                name: s.name.clone(),
                text: s.text.clone(),
            })
            .collect();
        let params = orrery_ext_api::wire::ContextTopParams {
            name: String::new(),
            at: at.clone(),
            reason: ask.reason.name().to_owned(),
            agent: ask.agent.clone(),
            sections,
            focus: ask.focus.clone(),
            summary: ask.summary.clone(),
        };
        let answer = self.handler.top(&at, params).await?;
        Some(
            answer
                .into_iter()
                .map(|s| orrery_kernel::Section::new(s.name, s.text))
                .collect(),
        )
    }
}

/// Every context section extensions declared, and what the handled ones last
/// rendered.
pub struct Sections {
    offers: Arc<ExtRegistry>,
    conversation: Conversation,
    deadline: Duration,
    rendered: parking_lot::Mutex<BTreeMap<(String, String), String>>,
}

impl std::fmt::Debug for Sections {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sections")
            .field("deadline", &self.deadline)
            .finish_non_exhaustive()
    }
}

/// One section's text read as the value a state key holds.
fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(s) if s.trim().is_empty() => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

impl Sections {
    /// Sections over `offers`; a handler has `deadline` to answer.
    #[must_use]
    pub fn new(offers: Arc<ExtRegistry>, conversation: Conversation, deadline: Duration) -> Self {
        Self {
            offers,
            conversation,
            deadline,
            rendered: parking_lot::Mutex::default(),
        }
    }

    /// Whether any extension declared one.
    #[must_use]
    pub fn any(offers: &ExtRegistry) -> bool {
        !offers.sections().is_empty()
    }

    /// Ask every handled section again, each under the deadline; one that
    /// does not answer in time keeps nothing.
    pub async fn refresh(&self, agent: &str) {
        let at = call_at(&self.conversation, agent, None);
        let handled: Vec<(String, ContextSectionDecl, Arc<dyn ContextSectionHandler>)> = self
            .offers
            .sections()
            .into_iter()
            .filter_map(|(ext, decl, handler)| handler.map(|h| (ext, decl, h)))
            .filter(|(_, decl, _)| decl.from_state.is_none())
            .collect();
        let answers = futures_util::future::join_all(
            handled
                .iter()
                .map(|(_, _, h)| tokio::time::timeout(self.deadline, h.render(&at))),
        )
        .await;
        let mut rendered = BTreeMap::new();
        for ((ext, decl, _), answer) in handled.into_iter().zip(answers) {
            match answer {
                Ok(Some(text)) if !text.trim().is_empty() => {
                    rendered.insert((ext, decl.name), text);
                }
                Ok(_) => {}
                Err(_) => tracing::warn!(
                    target: "orrery.harness.context",
                    %ext,
                    section = %decl.name,
                    deadline_ms = self.deadline.as_millis() as u64,
                    "a context section did not answer in time; it is left out"
                ),
            }
        }
        *self.rendered.lock() = rendered;
    }

    /// This pass's sections, in extension then name order: state read now,
    /// handlers as last rendered.
    #[must_use]
    pub fn texts(&self) -> Vec<(String, String, String)> {
        let rendered = self.rendered.lock().clone();
        self.offers
            .sections()
            .into_iter()
            .filter_map(|(ext, decl, _)| {
                let text = match &decl.from_state {
                    Some(key) => self
                        .offers
                        .state_read(&Caller::Own(ext.clone()), &ext, key)
                        .ok()
                        .as_ref()
                        .and_then(text_of),
                    None => rendered.get(&(ext.clone(), decl.name.clone())).cloned(),
                }?;
                Some((ext, decl.name, text))
            })
            .collect()
    }

    /// The one message they open the volatile suffix with, when any has text.
    #[must_use]
    pub fn message(&self) -> Option<Message> {
        let texts = self.texts();
        (!texts.is_empty()).then(|| {
            Message::text(
                MessageRole::User,
                texts
                    .iter()
                    .map(|(ext, name, text)| format!("## {name} ({ext})\n{text}"))
                    .collect::<Vec<_>>()
                    .join("\n\n"),
            )
        })
    }
}

/// The kernel's own assembly, with the sections in the tail: a section that
/// changes misses the cache for nothing but itself (decision 0115 §3).
pub struct SectionsBuilder {
    sections: Arc<Sections>,
}

impl SectionsBuilder {
    /// [`KernelContext`] plus `sections`.
    #[must_use]
    pub fn new(sections: Arc<Sections>) -> Self {
        Self { sections }
    }
}

impl ContextBuilder for SectionsBuilder {
    fn build(&self, parts: ContextParts) -> ContextDraft {
        let mut draft = KernelContext.build(parts);
        if let Some(message) = self.sections.message() {
            draft.tail.push(message);
        }
        draft
    }
}

/// What the `summariser` role is bound to: its agent's prompt and model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summariser {
    /// The agent `[roles] summariser` names.
    pub agent: String,
    /// Its prompt, which replaces the harness's base prompt.
    pub prompt: Option<String>,
    /// Its model; `None`, the session's.
    pub model: Option<String>,
    /// Its `effort`, carried on the summary request.
    pub effort: Option<String>,
}

/// The default compactor (decision 0080 §7): the `summariser` role's prompt
/// and model when one is bound, else the kernel's own prompt on the session's
/// model.
///
/// shortcut: the session model is the one at build, not one `/model`
/// switches to later.
#[must_use]
pub fn summariser(
    provider: Arc<dyn orrery_provider::Provider>,
    session_model: &str,
    bound: Option<&Summariser>,
) -> SummaryCompactor {
    let model = bound
        .and_then(|b| b.model.clone())
        .unwrap_or_else(|| session_model.to_owned());
    let prompt = bound
        .and_then(|b| b.prompt.clone())
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| SUMMARISER_PROMPT.to_owned());
    SummaryCompactor::new(provider, model, prompt).with_effort(bound.and_then(|b| b.effort.clone()))
}

/// `compactor = "<name>"`: an extension's compactor, as the kernel's.
pub struct ExtCompactor {
    handler: Arc<dyn CompactorHandler>,
    conversation: Conversation,
}

impl ExtCompactor {
    /// A compactor over `handler`.
    #[must_use]
    pub fn new(handler: Arc<dyn CompactorHandler>, conversation: Conversation) -> Self {
        Self {
            handler,
            conversation,
        }
    }
}

/// A plan as the wire carries it.
pub(crate) fn plan_json(plan: &CompactPlan) -> Value {
    json!({
        "branch": plan.branch.to_string(),
        "upto": serde_json::to_value(plan.upto).unwrap_or(Value::Null),
        "messages": serde_json::to_value(&plan.messages).unwrap_or_default(),
        "target": serde_json::to_value(plan.target).unwrap_or_default(),
        "attempt": plan.attempt,
    })
}

/// What a compactor answered, read: `{summary, usage?}`.
pub(crate) fn compacted_of(reply: &Value) -> Result<Compacted, CompactError> {
    let summary = reply
        .get("summary")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| CompactError::Failed {
            message: "the compactor answered no `summary`".to_owned(),
        })?;
    Ok(Compacted {
        summary: summary.to_owned(),
        usage: reply
            .get("usage")
            .cloned()
            .and_then(|u| serde_json::from_value(u).ok())
            .unwrap_or_default(),
        // A compactor may answer the top too (decision 0120 §4).
        top: reply
            .get("top")
            .cloned()
            .and_then(|t| serde_json::from_value(t).ok()),
    })
}

#[async_trait]
impl Compactor for ExtCompactor {
    async fn compact(
        &self,
        plan: &CompactPlan,
        cancel: &CancellationToken,
    ) -> Result<Compacted, CompactError> {
        let at = call_at(
            &self.conversation,
            &orrery_kernel::current_agent().unwrap_or_else(|| "main".to_owned()),
            None,
        );
        let call = self.handler.compact(
            &at,
            plan_json(plan),
            None,
            plan.focus.clone(),
            plan.instructions.clone(),
        );
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(CompactError::Cancelled),
            reply = call => compacted_of(&reply.map_err(|message| CompactError::Failed { message })?),
        }
    }
}

/// Recall at turn start from the chosen memory (decision 0080 §8), under
/// `limits.interceptorMs.memory.recall`. An empty answer adds nothing.
pub struct ExtRecall {
    name: String,
    handler: Arc<dyn MemoryHandler>,
    conversation: Conversation,
    deadline: Duration,
}

impl ExtRecall {
    /// Recall from `handler`, called `name` on its `Recalled` rows.
    #[must_use]
    pub fn new(
        name: &str,
        handler: Arc<dyn MemoryHandler>,
        conversation: Conversation,
        deadline: Duration,
    ) -> Self {
        Self {
            name: name.to_owned(),
            handler,
            conversation,
            deadline,
        }
    }
}

/// One recalled value as a row entry: `{key|id, text, score?}`.
pub(crate) fn recalled_of(value: &Value) -> Option<RecalledEntry> {
    let text = value.get("text").and_then(Value::as_str)?.to_owned();
    let key = value
        .get("key")
        .or_else(|| value.get("id"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Some(RecalledEntry {
        key,
        text,
        score: value.get("score").and_then(Value::as_f64),
    })
}

#[async_trait]
impl MemoryRecall for ExtRecall {
    fn name(&self) -> &str {
        &self.name
    }

    async fn recall(&self, input: &UserInput, _budget: TokenBudget) -> Vec<RecalledEntry> {
        let at = call_at(
            &self.conversation,
            &orrery_kernel::current_agent().unwrap_or_else(|| "main".to_owned()),
            None,
        );
        match tokio::time::timeout(self.deadline, self.handler.recall(&at, &input.text)).await {
            Ok(Ok(values)) => values.iter().filter_map(recalled_of).collect(),
            Ok(Err(e)) => {
                tracing::warn!(target: "orrery.harness.memory", memory = %self.name, error = %e, "recall failed; nothing recalled");
                Vec::new()
            }
            Err(_) => {
                tracing::warn!(target: "orrery.harness.memory", memory = %self.name, "recall did not answer within `limits.interceptorMs.memory.recall`");
                Vec::new()
            }
        }
    }
}
