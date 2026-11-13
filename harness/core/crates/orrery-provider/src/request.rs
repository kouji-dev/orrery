//! What the kernel hands a provider.

use std::sync::Arc;

use orrery_proto::{Message, ToolDescriptor};

/// Old tool results for the provider to clear itself (decision 0119 §3), when
/// it says it can ([`ContextOps::server_clearing`](crate::ContextOps)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearResults {
    /// Clear once the prompt passes this many tokens.
    pub trigger_tokens: u64,
    /// How many of the latest results stay.
    pub keep: u32,
    /// Clear at least this many tokens, or not at all.
    pub at_least_tokens: u64,
    /// Tools whose results are never cleared, by the name the model knows.
    pub exclude: Vec<String>,
}

/// One model call.
///
/// Owns `Arc<[Message]>` rather than borrowing so that the stream it produces
/// is `'static` and can outlive the caller's frame — which is what lets
/// [`Provider::stream`](crate::Provider::stream) be a plain non-async fn.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelRequest {
    /// The model id, in the provider's own vocabulary.
    pub model: String,
    /// The system prompt, when there is one.
    pub system: Option<Arc<str>>,
    /// The conversation.
    pub messages: Arc<[Message]>,
    /// The tools the model may call. **Empty** when
    /// [`Capabilities::tools`](crate::Capabilities::tools) is false — a
    /// provider never has to decide whether to drop them.
    pub tools: Arc<[ToolDescriptor]>,
    /// The output ceiling.
    pub max_output_tokens: u64,
    /// Sampling temperature, when the caller wants one.
    pub temperature: Option<f32>,
    /// Stop sequences.
    pub stop: Vec<String>,
    /// Where the stable prefix ends: an index into `messages`, computed by the
    /// context assembler rather than guessed per provider. Providers with
    /// [`Capabilities::cache`](crate::Capabilities::cache) key on it; providers
    /// without it ignore it, and that degradation is a no-op, never an error.
    pub cache_breakpoint: Option<usize>,
    /// How hard the model is asked to think (`low`, `medium`, `high`, …), from
    /// an agent definition's `effort`. A provider that maps it (a thinking
    /// budget, a reasoning effort) does; one that does not ignores it.
    pub effort: Option<String>,
    /// Indices into `messages` of reminders that last this turn only, for a
    /// provider with [`ContextOps::one_turn_reminders`](crate::ContextOps).
    pub one_turn: Vec<usize>,
    /// Tools the model can load by reference, for a provider with
    /// [`ContextOps::tool_references`](crate::ContextOps). Declared beside
    /// `tools`, costing nothing until one is found.
    pub deferred_tools: Arc<[ToolDescriptor]>,
    /// Old tool results for the provider to clear, for a provider with
    /// [`ContextOps::server_clearing`](crate::ContextOps).
    pub clear_results: Option<ClearResults>,
    /// Something before the newest message was edited on this branch, so
    /// reasoning bound to the old prefix may no longer hold: ask the provider
    /// to drop what does not, rather than refuse the request.
    pub prefix_edited: bool,
}

impl ModelRequest {
    /// A request with no tools, no system prompt and no cache breakpoint.
    #[must_use]
    pub fn new(model: impl Into<String>, messages: Arc<[Message]>, max_output_tokens: u64) -> Self {
        Self {
            model: model.into(),
            system: None,
            messages,
            tools: Arc::from([] as [ToolDescriptor; 0]),
            max_output_tokens,
            temperature: None,
            stop: Vec::new(),
            cache_breakpoint: None,
            effort: None,
            one_turn: Vec::new(),
            deferred_tools: Arc::from([] as [ToolDescriptor; 0]),
            clear_results: None,
            prefix_edited: false,
        }
    }
}

/// A request's messages moved back out of it once nothing else holds them: a
/// conversation kept from one request to the next is then appended to, not
/// copied. `None` while another holder (a provider still streaming, a test)
/// keeps a clone.
#[must_use]
pub fn reclaim_messages(mut shared: Arc<[Message]>) -> Option<Vec<Message>> {
    let only = Arc::get_mut(&mut shared)?;
    Some(
        only.iter_mut()
            .map(|m| Message {
                role: m.role,
                content: std::mem::take(&mut m.content),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use orrery_proto::MessageRole;

    use super::*;

    /// The messages come back whole and uncopied, and only from the last holder.
    #[test]
    fn messages_are_reclaimed_uncopied_from_the_last_holder() {
        let messages = vec![
            Message::text(MessageRole::User, "one"),
            Message::text(MessageRole::System, "two"),
        ];
        let shared: Arc<[Message]> = Arc::from(messages.clone());
        let text = |m: &Message| match &m.content[0] {
            orrery_proto::ContentBlock::Text { text } => text.as_ptr(),
            other => panic!("{other:?}"),
        };
        let before: Vec<*const u8> = shared.iter().map(text).collect();
        let other = Arc::clone(&shared);
        assert!(
            reclaim_messages(shared).is_none(),
            "another still holds them"
        );
        let back = reclaim_messages(other).expect("the last holder");
        assert_eq!(back, messages);
        assert_eq!(back.iter().map(text).collect::<Vec<_>>(), before);
    }
}
