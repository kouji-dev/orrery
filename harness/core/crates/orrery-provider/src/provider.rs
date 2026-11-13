//! The trait itself.

use std::sync::Arc;

use futures_core::stream::BoxStream;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::auth::ProviderAuth;
use crate::counter::TokenCounter;
use crate::error::ProviderError;
use crate::event::ModelEvent;
use crate::request::ModelRequest;

/// What a provider can do.
///
/// Not decoration. A provider without `tools` is never sent tool descriptors;
/// a `max_context` below the assembled context triggers compaction instead of a
/// rejected request. The context assembler reads this before it builds
/// anything.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    /// Accepts tool descriptors and emits tool calls.
    pub tools: bool,
    /// Accepts image content blocks.
    pub images: bool,
    /// Has a prompt cache that
    /// [`ModelRequest::cache_breakpoint`](crate::ModelRequest::cache_breakpoint)
    /// can key on.
    pub cache: bool,
    /// The context window, in tokens, of a model nothing more specific
    /// names: configuration, the live listing and the extension's sheet come
    /// first (decision 0070).
    pub max_context: u64,
    /// The largest output it will produce, in tokens.
    pub max_output: u64,
}

/// What a provider can carry out for the context, beyond a plain request
/// (decision 0115 §6). Everything off is a provider with neither feature: the
/// kernel then edits and re-sends, at one cache miss each time.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContextOps {
    /// A `system` message may be appended to `messages`, so an instruction
    /// added in a session leaves the prefix alone.
    pub system_messages: bool,
    /// A reminder can be marked to last one turn and stay in the prefix
    /// (`ModelRequest::one_turn`).
    pub one_turn_reminders: bool,
    /// A found tool is loaded by reference from `ModelRequest::deferred_tools`
    /// rather than added to `tools`.
    pub tool_references: bool,
    /// Old tool results can be cleared by the provider
    /// (`ModelRequest::clear_results`).
    pub server_clearing: bool,
}

/// One model a provider can be asked for.
///
/// What a picker shows. `id` is exactly what goes in
/// [`ModelRequest::model`](crate::ModelRequest::model); `label` is the
/// provider's own words for it, when it has any.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// What a request names.
    pub id: String,
    /// A human name, when the server gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The tokens it holds, when the listing says (Anthropic's
    /// `max_input_tokens`): the live window of decision 0070.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    /// The most tokens one answer may hold, when the listing says
    /// (Anthropic's `max_tokens`, Gemini's `outputTokenLimit`), beside its
    /// window. `None`: unknown, and `maxOutputTokens` or its default applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output: Option<u64>,
}

impl ModelInfo {
    /// A model known only by its id.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: None,
            context_window: None,
            max_output: None,
        }
    }
}

/// What [`Provider::models`] returns: a future, boxed, so the trait stays
/// object-safe without `async_trait`.
pub type ModelList = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<Option<Vec<ModelInfo>>, ProviderError>> + Send>,
>;

/// Model I/O, and nothing else.
///
/// Object-safe without `async_trait`: `stream` is a plain fn returning a
/// `'static` boxed stream, which is what lets the kernel hold
/// `Arc<dyn Provider>` in a registry.
///
/// **Implementations never sleep and never retry.** They classify; the kernel
/// spends. Otherwise budgets stop meaning anything.
pub trait Provider: Send + Sync + 'static {
    /// The id this provider is selected by, e.g. `anthropic`.
    fn id(&self) -> &str;

    /// What it can do.
    fn capabilities(&self) -> &Capabilities;

    /// Start a completion.
    ///
    /// Dropping the returned stream — or cancelling `cancel` — must abort the
    /// underlying request. That is what makes cancellation stop costing money
    /// rather than stop showing it.
    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>>;

    /// How to count tokens for this provider's models.
    fn counter(&self) -> Arc<dyn TokenCounter>;

    /// How to sign in.
    fn auth(&self) -> Arc<dyn ProviderAuth>;

    /// The models this endpoint serves, when it can say.
    ///
    /// `Ok(None)` — the default — means "this provider cannot list", and a
    /// picker asks for an id instead. It is not the same as `Ok(Some(vec![]))`,
    /// which is a server that answered and serves nothing.
    ///
    /// **One request, no retry**, like everything here. A picker lists several
    /// providers at once and puts its own timeout around each; a server that is
    /// not running is a [`ProviderError::Connection`], shown beside its name.
    fn models(&self) -> ModelList {
        Box::pin(async { Ok(None) })
    }

    /// The window `model` runs in, in tokens, when this provider knows it
    /// for certain at runtime — a local server it sizes per request, a
    /// recording that declares its own.
    ///
    /// `None` — the default — means "ask the catalog": the window its
    /// extension declares for the model. [`Capabilities::max_context`] is
    /// only the fallback for a model nothing names (decision 0070).
    fn context_window(&self, model: &str) -> Option<u64> {
        let _ = model;
        None
    }

    /// What this provider can carry out for the context on `model`. The
    /// default is nothing: the kernel falls back to editing the request.
    fn context_ops(&self, model: &str) -> ContextOps {
        let _ = model;
        ContextOps::default()
    }
}
