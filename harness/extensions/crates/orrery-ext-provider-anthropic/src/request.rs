//! Building the `POST /v1/messages` body by hand.
//!
//! No vendored SDK. The body is a dozen keys and a content-block match; a
//! dependency would buy us a second opinion about serde versions and a
//! translation layer to debug when the API adds a field.
//!
//! The provider's own settings shape it too ([`Options`]): `reasoning`
//! (a budget; `thinking` is its older name), `effort` (adaptive thinking),
//! `cacheTtl`.

use orrery_ext_api::def::{ProviderSettings, Reasoning};
use orrery_proto::{ContentBlock, Message, MessageRole, Outcome};
use orrery_provider::{Capabilities, ModelRequest, ProviderError};
use serde_json::{Map, Value, json};

use crate::reasoning::{ReasoningMemory, anchor_of};

/// The beta that lets thinking continue between tool calls.
pub const INTERLEAVED_THINKING_BETA: &str = "interleaved-thinking-2025-05-14";
/// The beta that streams tool input without buffering.
pub const FINE_GRAINED_TOOL_STREAMING_BETA: &str = "fine-grained-tool-streaming-2025-05-14";
/// The smallest thinking budget the API accepts.
pub const MIN_THINKING_BUDGET: u64 = 1_024;

/// How the model thinks, per the provider's settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Thinking {
    /// No thinking block is requested.
    #[default]
    Off,
    /// `thinking{type:"enabled", budget_tokens}`.
    Budget(u64),
    /// `thinking{type:"adaptive"}` plus `output_config{effort}`.
    Adaptive(&'static str),
}

impl Thinking {
    /// Whether any thinking is requested.
    #[must_use]
    pub fn is_on(self) -> bool {
        self != Self::Off
    }
}

/// How long a cache entry lives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheTtl {
    /// The API's default, five minutes: no `ttl` key.
    #[default]
    FiveMinutes,
    /// `ttl: "1h"`.
    OneHour,
}

/// What the provider's settings say about the request body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// `thinking` / `effort`.
    pub thinking: Thinking,
    /// `cacheTtl`.
    pub cache_ttl: CacheTtl,
}

/// The `thinking` levels and their budgets.
pub const THINKING_LEVELS: &[(&str, u64)] = &[("low", 1_024), ("medium", 8_192), ("high", 32_768)];
/// The `effort` levels.
pub const EFFORTS: &[&str] = &["low", "medium", "high", "max"];

impl Options {
    /// Read `reasoning` (or its older name `thinking`), `effort` and
    /// `cache_ttl` (`cacheTtl`). `effort` wins over both: it is the adaptive
    /// form, for models that take it.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] for a value outside the accepted set,
    /// naming the key and the values it takes.
    pub fn from_settings(settings: &ProviderSettings) -> Result<Self, ProviderError> {
        let value = |k: &str| settings.get(k).map(str::trim).filter(|v| !v.is_empty());
        // `reasoning` (decision 0049) wins over `thinking`, its older name.
        let level = match settings.reasoning()? {
            Some(Reasoning::Off) => Some("off"),
            Some(Reasoning::Low) => Some("low"),
            Some(Reasoning::Medium) => Some("medium"),
            Some(Reasoning::High) => Some("high"),
            Some(_) => None,
            None => value("thinking"),
        };
        let mut thinking = match level {
            None | Some("off") => Thinking::Off,
            Some(level) => THINKING_LEVELS
                .iter()
                .find(|(name, _)| *name == level)
                .map(|(_, budget)| Thinking::Budget(*budget))
                .ok_or_else(|| {
                    ProviderError::BadRequest(format!(
                        "`thinking = \"{level}\"` is not a level: use off, low, medium or high \
                         in [providers.anthropic]"
                    ))
                })?,
        };
        if let Some(effort) = value("effort") {
            let effort = EFFORTS.iter().find(|e| **e == effort).ok_or_else(|| {
                ProviderError::BadRequest(format!(
                    "`effort = \"{effort}\"` is not an effort: use low, medium, high or max in \
                     [providers.anthropic]"
                ))
            })?;
            thinking = Thinking::Adaptive(effort);
        }
        let cache_ttl = match value("cache_ttl") {
            None | Some("5m") => CacheTtl::FiveMinutes,
            Some("1h") => CacheTtl::OneHour,
            Some(other) => {
                return Err(ProviderError::BadRequest(format!(
                    "`cacheTtl = \"{other}\"` is not a lifetime: use \"5m\" or \"1h\" in \
                     [providers.anthropic]"
                )));
            }
        };
        Ok(Self {
            thinking,
            cache_ttl,
        })
    }
}

impl Options {
    /// These options with a request's `effort` applied: the adaptive form at
    /// that effort when the settings chose adaptive thinking, else the budget
    /// of that level. An effort neither knows leaves them as they are.
    #[must_use]
    pub fn with_effort(mut self, effort: Option<&str>) -> Self {
        let Some(effort) = effort.map(str::trim) else {
            return self;
        };
        if let Thinking::Adaptive(_) = self.thinking {
            if let Some(e) = EFFORTS.iter().find(|e| **e == effort) {
                self.thinking = Thinking::Adaptive(e);
            }
        } else if let Some((_, budget)) = THINKING_LEVELS.iter().find(|(name, _)| *name == effort) {
            self.thinking = Thinking::Budget(*budget);
        }
        self
    }
}

/// The `anthropic-beta` values a request needs.
#[must_use]
pub fn betas(opts: &Options, has_tools: bool, oauth: bool) -> Vec<&'static str> {
    let mut out = Vec::new();
    if oauth {
        out.push(crate::oauth::OAUTH_BETA);
    }
    if has_tools && opts.thinking.is_on() {
        out.push(INTERLEAVED_THINKING_BETA);
        out.push(FINE_GRAINED_TOOL_STREAMING_BETA);
    }
    out
}

/// A tool id the API accepts: `[A-Za-z0-9_-]`, at most 64 characters.
#[must_use]
pub fn sanitize_tool_id(id: &str) -> String {
    sanitize(id, 64)
}

/// A tool name the API accepts: `[A-Za-z0-9_-]`, at most 128 characters, so
/// `builtin.read` goes out as `builtin_read`. The stream maps it back through
/// the request's own tool list.
#[must_use]
pub fn wire_tool_name(name: &str) -> String {
    sanitize(name, 128)
}

fn sanitize(s: &str, max: usize) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(max)
        .collect()
}

/// The whole request body with default options and nothing remembered.
///
/// # Errors
///
/// As [`build_body_with`].
pub fn build_body(req: &ModelRequest, caps: &Capabilities) -> Result<Value, ProviderError> {
    build_body_with(req, caps, &Options::default(), None)
}

/// The whole request body, ready to `POST`.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] when the request asks for something the
/// declared [`Capabilities`] rule out — an image to a provider without
/// `images`, say. Rejecting is the point: silently dropping a block would send
/// the model a conversation that never happened.
pub fn build_body_with(
    req: &ModelRequest,
    caps: &Capabilities,
    opts: &Options,
    memory: Option<&ReasoningMemory>,
) -> Result<Value, ProviderError> {
    let mut system = String::new();
    if let Some(s) = &req.system {
        system.push_str(s);
    }
    // Signed thinking goes back only while thinking is on.
    let memory = memory.filter(|_| opts.thinking.is_on());

    let mut messages = Vec::with_capacity(req.messages.len());
    for (i, m) in req.messages.iter().enumerate() {
        // Anthropic has no system role inside `messages`; an in-band system
        // message is hoisted rather than rejected.
        if m.role == MessageRole::System {
            for block in &m.content {
                if let ContentBlock::Text { text } = block {
                    if !system.is_empty() {
                        system.push_str("\n\n");
                    }
                    system.push_str(text);
                }
            }
            continue;
        }
        let mark = caps.cache && req.cache_breakpoint == Some(i);
        if let Some(value) = message(m, caps, mark, opts, memory)? {
            messages.push(value);
        }
    }

    let mut body = Map::new();
    body.insert("model".to_owned(), json!(req.model));
    body.insert("max_tokens".to_owned(), json!(req.max_output_tokens));
    body.insert("stream".to_owned(), json!(true));
    body.insert("messages".to_owned(), Value::Array(messages));
    if !system.is_empty() {
        body.insert("system".to_owned(), json!(system));
    }
    match opts.thinking {
        Thinking::Off => {
            if let Some(t) = req.temperature {
                body.insert("temperature".to_owned(), json!(t));
            }
        }
        // With thinking on the API takes no temperature but its own.
        Thinking::Budget(budget) => {
            let cap = if caps.max_output > 0 {
                caps.max_output
            } else {
                u64::MAX
            };
            let max = req.max_output_tokens.saturating_add(budget).min(cap);
            let budget = budget
                .min(max.saturating_sub(MIN_THINKING_BUDGET))
                .max(MIN_THINKING_BUDGET);
            let max = max.max(budget + 1);
            body.insert("max_tokens".to_owned(), json!(max));
            body.insert(
                "thinking".to_owned(),
                json!({ "type": "enabled", "budget_tokens": budget }),
            );
        }
        Thinking::Adaptive(effort) => {
            body.insert("thinking".to_owned(), json!({ "type": "adaptive" }));
            body.insert("output_config".to_owned(), json!({ "effort": effort }));
        }
    }
    if !req.stop.is_empty() {
        body.insert("stop_sequences".to_owned(), json!(req.stop));
    }
    // A provider without `tools` is never sent tool descriptors — not an empty
    // array, no key at all.
    if caps.tools && !req.tools.is_empty() {
        body.insert(
            "tools".to_owned(),
            Value::Array(
                req.tools
                    .iter()
                    .map(|t| {
                        json!({
                            "name": wire_tool_name(&t.name),
                            "description": t.description,
                            "input_schema": t.input_schema,
                        })
                    })
                    .collect(),
            ),
        );
    }
    Ok(Value::Object(body))
}

/// `None` when every block of the message was dropped, which would otherwise
/// put an empty `content` array on the wire and be rejected.
fn message(
    m: &Message,
    caps: &Capabilities,
    mark: bool,
    opts: &Options,
    memory: Option<&ReasoningMemory>,
) -> Result<Option<Value>, ProviderError> {
    let mut blocks = Vec::with_capacity(m.content.len());
    // An assistant turn this provider streamed gets its signed thinking back,
    // first, as it came.
    if m.role == MessageRole::Assistant {
        if let Some(reasoning) = memory
            .zip(anchor_of(&m.content))
            .and_then(|(memory, anchor)| memory.recall(&anchor))
        {
            blocks.extend(reasoning.iter().map(crate::reasoning::Reasoning::to_wire));
        }
    }
    for b in &m.content {
        if let Some(v) = block(b, caps)? {
            blocks.push(v);
        }
    }
    if blocks.is_empty() {
        return Ok(None);
    }
    if mark {
        // The breakpoint marks the *end* of the stable prefix, so the marker
        // goes on the last block of that message: everything up to and
        // including it is cacheable.
        if let Some(Value::Object(last)) = blocks.last_mut() {
            let control = match opts.cache_ttl {
                CacheTtl::FiveMinutes => json!({ "type": "ephemeral" }),
                CacheTtl::OneHour => json!({ "type": "ephemeral", "ttl": "1h" }),
            };
            last.insert("cache_control".to_owned(), control);
        }
    }
    Ok(Some(json!({
        "role": match m.role {
            MessageRole::Assistant => "assistant",
            // `System` was hoisted before we got here.
            _ => "user",
        },
        "content": blocks,
    })))
}

fn block(b: &ContentBlock, caps: &Capabilities) -> Result<Option<Value>, ProviderError> {
    Ok(match b {
        ContentBlock::Text { text } => Some(json!({ "type": "text", "text": text })),
        ContentBlock::Image { media_type, data } => {
            if !caps.images {
                return Err(ProviderError::BadRequest(format!(
                    "this model does not accept images, and a message carries a {media_type} block"
                )));
            }
            Some(json!({
                "type": "image",
                "source": { "type": "base64", "media_type": media_type, "data": data },
            }))
        }
        // The `CallId` is the Anthropic id, sanitised the same way on both
        // halves of the pairing so they still match.
        ContentBlock::ToolUse { call, name, input } => Some(json!({
            "type": "tool_use",
            "id": sanitize_tool_id(&call.to_string()),
            "name": wire_tool_name(name),
            "input": input,
        })),
        ContentBlock::ToolResult { call, outcome } => {
            let (is_error, text) = outcome_text(outcome);
            Some(json!({
                "type": "tool_result",
                "tool_use_id": sanitize_tool_id(&call.to_string()),
                "is_error": is_error,
                "content": [{ "type": "text", "text": text }],
            }))
        }
        // The transcript's thinking carries no signature, and an unsigned
        // block is a 400. The signed original is put back from memory in
        // `message`; this copy stays in the transcript and off the wire.
        ContentBlock::Thinking { .. } => None,
        // `ContentBlock` is `#[non_exhaustive]`: a block this build does not
        // know is not silently dropped, because the model would then be
        // answering a conversation that never happened.
        other => {
            return Err(ProviderError::BadRequest(format!(
                "this build cannot express {other:?} to Anthropic"
            )));
        }
    })
}

/// What the model is told a tool did, and whether it failed.
///
/// The same [`Outcome`] the transcript carries — a denial reads identically to
/// the person and to the model, instead of being a structured value in one and
/// a rendered apology in the other.
fn outcome_text(outcome: &Outcome) -> (bool, String) {
    match outcome {
        Outcome::Ok { value, surface } => (
            false,
            value
                .as_ref()
                .map(ToString::to_string)
                .or_else(|| surface.as_ref().map(|s| json!(s).to_string()))
                .unwrap_or_else(|| "ok".to_owned()),
        ),
        Outcome::Denied { reason, .. } => (true, format!("denied by policy: {reason}")),
        Outcome::Truncated {
            bytes_emitted,
            limit,
            surface,
        } => (
            false,
            format!(
                "{}\n\n[truncated: {bytes_emitted} bytes produced, {limit} allowed]",
                surface
                    .as_ref()
                    .map_or_else(String::new, |s| json!(s).to_string())
            ),
        ),
        Outcome::Cancelled { reason } => (true, format!("cancelled: {reason:?}")),
        Outcome::Unloaded { ext } => (true, format!("extension `{ext}` is no longer loaded")),
        Outcome::Failed { code, message } => (true, format!("{code}: {message}")),
        other => (true, format!("{other:?}")),
    }
}
