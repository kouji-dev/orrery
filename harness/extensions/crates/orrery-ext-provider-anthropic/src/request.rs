//! Building the `POST /v1/messages` body by hand.
//!
//! No vendored SDK. The body is a dozen keys and a content-block match; a
//! dependency would buy us a second opinion about serde versions and a
//! translation layer to debug when the API adds a field.
//!
//! The provider's own settings shape it too ([`Options`], decision 0109):
//! `reasoning` (a budget; `thinking` is its older name), `effort` (adaptive
//! thinking) and `cacheTtl`, with their `options.*` and `compat.*` successors.

use orrery_ext_api::def::{ProviderSettings, Reasoning};
use orrery_proto::{ContentBlock, Message, MessageRole, Outcome};
use orrery_provider::{Capabilities, ModelRequest, ProviderError};
use serde_json::{Map, Value, json};

use crate::endpoint::{entries, entry};
use crate::reasoning::{ReasoningMemory, anchor_of};

/// The beta that lets thinking continue between tool calls.
pub const INTERLEAVED_THINKING_BETA: &str = "interleaved-thinking-2025-05-14";
/// The beta `options.speed = "fast"` needs. Added by this provider itself.
pub const FAST_MODE_BETA: &str = "fast-mode-2026-02-01";
/// The smallest thinking budget the API accepts.
pub const MIN_THINKING_BUDGET: u64 = 1_024;

/// Marks a `system` message in `messages` as lasting one turn.
pub const CLEAR_AT_BETA: &str = "mid-conversation-system-clear-at-2026-08-21";
/// Lets the server clear old tool results.
pub const CONTEXT_MANAGEMENT_BETA: &str = "context-management-2025-06-27";
/// Lets a request say what to do with reasoning bound to an edited prefix.
pub const THINKING_BINDING_BETA: &str = "thinking-binding-controls-2026-08-01";

/// What each model can carry out for the context, first match wins (decision
/// 0115 §6): `system` messages in `messages`, one-turn reminders, tools loaded
/// by reference, and clearing on the server. Sonnet 5 and Haiku 5.5 have no
/// `system` message; a model not listed gets the fallbacks.
#[must_use]
pub fn context_sheet() -> Vec<(String, orrery_provider::ContextOps)> {
    use orrery_provider::ContextOps;
    let all = ContextOps {
        system_messages: true,
        one_turn_reminders: true,
        tool_references: true,
        server_clearing: true,
    };
    let no_system = ContextOps {
        tool_references: true,
        server_clearing: true,
        ..ContextOps::default()
    };
    [
        ("claude-opus-5", all),
        ("claude-opus-4-8", all),
        ("claude-fable-5", all),
        ("claude-mythos-5", all),
        ("claude-sonnet-5-5", all),
        ("claude-sonnet-5", no_system),
        ("claude-haiku-5", no_system),
        ("claude-sonnet-4-6", no_system),
        ("claude-opus-4", no_system),
    ]
    .into_iter()
    .map(|(prefix, ops)| (prefix.to_owned(), ops))
    .collect()
}

/// What `model` can carry out for the context.
#[must_use]
pub fn context_ops(model: &str) -> orrery_provider::ContextOps {
    context_sheet()
        .into_iter()
        .find(|(prefix, _)| model.starts_with(prefix.as_str()))
        .map(|(_, ops)| ops)
        .unwrap_or_default()
}

/// The betas a request's context operations need, after the `compat` allow list.
#[must_use]
pub fn context_betas(req: &ModelRequest, opts: &Options) -> Vec<&'static str> {
    let mut out = Vec::new();
    if !req.one_turn.is_empty() {
        out.push(CLEAR_AT_BETA);
    }
    if req.clear_results.is_some() {
        out.push(CONTEXT_MANAGEMENT_BETA);
    }
    if req.prefix_edited && opts.thinking.is_on() {
        out.push(THINKING_BINDING_BETA);
    }
    if let Some(allowed) = &opts.compat.betas {
        out.retain(|b| allowed.iter().any(|a| a == b));
    }
    out
}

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

/// Which thinking form the endpoint takes (`compat."thinking.type"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThinkingType {
    /// `thinking{type:"adaptive"}` with an effort.
    Adaptive,
    /// `thinking{type:"enabled", budget_tokens}`.
    Enabled,
    /// No thinking is ever sent.
    Disabled,
}

/// What the endpoint accepts (`compat`, decision 0109). A key left out is
/// Anthropic's own behaviour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compat {
    /// `cache_control` on the breakpoint. `false`: never sent.
    pub cache_control: bool,
    /// `cache_control.ttl`. `false`: a `1h` lifetime is sent as the default.
    pub cache_control_ttl: bool,
    /// `thinking.type`. `None`: the form the person's settings ask for.
    pub thinking_type: Option<ThinkingType>,
    /// `output_config.effort`. `false`: `output_config` is never sent.
    pub output_config_effort: bool,
    /// `anthropic-beta`: the betas allowed through. `None`: all of them.
    pub betas: Option<Vec<String>>,
}

impl Default for Compat {
    fn default() -> Self {
        Self {
            cache_control: true,
            cache_control_ttl: true,
            thinking_type: None,
            output_config_effort: true,
            betas: None,
        }
    }
}

/// What the provider's settings say about the request body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// `thinking` / `effort`, after `compat."thinking.type"` has shaped it.
    pub thinking: Thinking,
    /// `cacheTtl` / `options."cache_control.ttl"`.
    pub cache_ttl: CacheTtl,
    /// What the endpoint accepts.
    pub compat: Compat,
    /// `options."thinking.display"`: `summarized` or `omitted`.
    pub display: Option<&'static str>,
    /// `options.service_tier`: `auto` or `standard_only`.
    pub service_tier: Option<&'static str>,
    /// `options.inference_geo`, sent as written.
    pub inference_geo: Option<String>,
    /// `options.speed = "fast"`: `speed` on the body and the fast-mode beta.
    pub fast: bool,
}

/// The `thinking` levels and their budgets.
pub const THINKING_LEVELS: &[(&str, u64)] = &[("low", 1_024), ("medium", 8_192), ("high", 32_768)];
/// The `effort` levels.
pub const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];
/// `options."thinking.display"` values.
pub const DISPLAYS: &[&str] = &["summarized", "omitted"];
/// `options.service_tier` values.
pub const SERVICE_TIERS: &[&str] = &["auto", "standard_only"];

/// The effort a budget stands for, when the endpoint takes adaptive thinking
/// and the person chose a budget.
fn effort_for_budget(budget: u64) -> &'static str {
    match budget {
        0..=1_024 => "low",
        1_025..=8_192 => "medium",
        _ => "high",
    }
}

/// The budget an effort stands for, when the endpoint takes budgeted thinking
/// and the person chose an effort.
fn budget_for_effort(effort: &str) -> u64 {
    match effort {
        "low" => 1_024,
        "medium" => 8_192,
        _ => 32_768,
    }
}

/// The `options` / `compat` table's accepted names, for the error that
/// lists them.
const OPTIONS: &[&str] = &[
    "output_config.effort",
    "thinking.display",
    "cache_control.ttl",
    "service_tier",
    "speed",
    "inference_geo",
];
const COMPAT: &[&str] = &[
    "cache_control",
    "cache_control.ttl",
    "thinking.type",
    "output_config.effort",
    "anthropic-beta",
];

/// A `true` / `false` value from a table, named on failure.
fn flag(key: &str, raw: &str) -> Result<bool, ProviderError> {
    match raw.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(ProviderError::BadRequest(format!(
            "`{key} = \"{other}\"` is not a flag: use true or false in [providers.<name>]"
        ))),
    }
}

/// One choice from a table, named on failure with the values it takes.
fn choice(
    key: &str,
    raw: &str,
    choices: &'static [&'static str],
) -> Result<&'static str, ProviderError> {
    choices
        .iter()
        .find(|c| **c == raw.trim())
        .copied()
        .ok_or_else(|| {
            ProviderError::BadRequest(format!(
                "`{key} = \"{}\"` is not accepted: use {} in [providers.<name>]",
                raw.trim(),
                choices.join(", ")
            ))
        })
}

impl Options {
    /// Read `reasoning` (or its older name `thinking`), `effort` and
    /// `cache_ttl` (`cacheTtl`), then the `options` and `compat` tables.
    /// `options.output_config.effort` wins over `effort`, and
    /// `options."cache_control.ttl"` over `cache_ttl`. `effort` is the
    /// adaptive form, for models that take it.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] for a value outside the accepted set,
    /// or a key nothing in the table knows, naming the key and what it takes.
    pub fn from_settings(settings: &ProviderSettings) -> Result<Self, ProviderError> {
        let value = |k: &str| settings.get(k).map(str::trim).filter(|v| !v.is_empty());
        let options = entries(settings, "options");
        let compat_entries = entries(settings, "compat");
        for (name, _) in &options {
            if !OPTIONS.contains(&name.as_str()) {
                return Err(ProviderError::BadRequest(format!(
                    "`options.{name}` is not a provider option: use {} in [providers.<name>.options]",
                    OPTIONS.join(", ")
                )));
            }
        }
        for (name, _) in &compat_entries {
            if !COMPAT.contains(&name.as_str()) {
                return Err(ProviderError::BadRequest(format!(
                    "`compat.{name}` is not a compatibility key: use {} in [providers.<name>.compat]",
                    COMPAT.join(", ")
                )));
            }
        }
        let opt = |name: &str| {
            entry(&options, name)
                .map(str::trim)
                .filter(|v| !v.is_empty())
        };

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
        let effort = match opt("output_config.effort") {
            Some(effort) => Some(EFFORTS.iter().find(|e| **e == effort).copied().ok_or_else(
                || {
                    ProviderError::BadRequest(format!(
                        "`options.output_config.effort = \"{effort}\"` is not an effort: use {} \
                             in [providers.<name>.options]",
                        EFFORTS.join(", ")
                    ))
                },
            )?),
            None => value("effort")
                .map(|effort| {
                    EFFORTS
                        .iter()
                        .find(|e| **e == effort)
                        .copied()
                        .ok_or_else(|| {
                            ProviderError::BadRequest(format!(
                                "`effort = \"{effort}\"` is not an effort: use {} in \
                                 [providers.anthropic] (or options.output_config.effort)",
                                EFFORTS.join(", ")
                            ))
                        })
                })
                .transpose()?,
        };
        if let Some(effort) = effort {
            thinking = Thinking::Adaptive(effort);
        }

        // `compat."thinking.type"` shapes the thinking the person asked for; it
        // never turns thinking on by itself.
        let thinking_type = match entry(&compat_entries, "thinking.type").map(str::trim) {
            None => None,
            Some("adaptive") => Some(ThinkingType::Adaptive),
            Some("enabled") => Some(ThinkingType::Enabled),
            Some("disabled") => Some(ThinkingType::Disabled),
            Some(other) => {
                return Err(ProviderError::BadRequest(format!(
                    "`compat.thinking.type = \"{other}\"` is not a thinking type: use adaptive, \
                     enabled or disabled in [providers.<name>.compat]"
                )));
            }
        };
        thinking = match (thinking_type, thinking) {
            (Some(ThinkingType::Disabled), _) => Thinking::Off,
            (Some(ThinkingType::Adaptive), Thinking::Budget(b)) => {
                Thinking::Adaptive(effort_for_budget(b))
            }
            (Some(ThinkingType::Enabled), Thinking::Adaptive(e)) => {
                Thinking::Budget(budget_for_effort(e))
            }
            (_, unchanged) => unchanged,
        };

        let ttl = match opt("cache_control.ttl") {
            Some(ttl) => Some((
                ttl,
                "options.cache_control.ttl",
                "in [providers.<name>.options]",
            )),
            None => value("cache_ttl").map(|ttl| (ttl, "cacheTtl", "in [providers.anthropic]")),
        };
        let cache_ttl = match ttl {
            None | Some(("5m", _, _)) => CacheTtl::FiveMinutes,
            Some(("1h", _, _)) => CacheTtl::OneHour,
            Some((other, key, place)) => {
                return Err(ProviderError::BadRequest(format!(
                    "`{key} = \"{other}\"` is not a lifetime: use 5m or 1h {place}"
                )));
            }
        };

        // An empty list is "no betas": the key is present, its value empty.
        let betas = entry(&compat_entries, "anthropic-beta").map(|list| {
            list.split(',')
                .map(str::trim)
                .filter(|b| !b.is_empty())
                .map(str::to_owned)
                .collect()
        });
        let compat = Compat {
            cache_control: match entry(&compat_entries, "cache_control") {
                Some(v) => flag("compat.cache_control", v)?,
                None => true,
            },
            cache_control_ttl: match entry(&compat_entries, "cache_control.ttl") {
                Some(v) => flag("compat.\"cache_control.ttl\"", v)?,
                None => true,
            },
            thinking_type,
            output_config_effort: match entry(&compat_entries, "output_config.effort") {
                Some(v) => flag("compat.\"output_config.effort\"", v)?,
                None => true,
            },
            betas,
        };

        Ok(Self {
            thinking,
            cache_ttl,
            compat,
            display: opt("thinking.display")
                .map(|v| choice("options.\"thinking.display\"", v, DISPLAYS))
                .transpose()?,
            service_tier: opt("service_tier")
                .map(|v| choice("options.service_tier", v, SERVICE_TIERS))
                .transpose()?,
            inference_geo: opt("inference_geo").map(str::to_owned),
            fast: match opt("speed") {
                None => false,
                Some("fast") => true,
                Some(other) => {
                    return Err(ProviderError::BadRequest(format!(
                        "`options.speed = \"{other}\"` is not accepted: use \"fast\" or leave it \
                         unset in [providers.<name>.options]"
                    )));
                }
            },
        })
    }
}

impl Options {
    /// These options with a request's `effort` applied: the adaptive form at
    /// that effort when the settings chose adaptive thinking, else the budget
    /// of that level. An effort neither knows leaves them as they are.
    #[must_use]
    pub fn with_effort(&self, effort: Option<&str>) -> Self {
        let mut out = self.clone();
        let Some(effort) = effort.map(str::trim) else {
            return out;
        };
        if let Thinking::Adaptive(_) = self.thinking {
            if let Some(e) = EFFORTS.iter().find(|e| **e == effort) {
                out.thinking = Thinking::Adaptive(e);
            }
        } else if let Some((_, budget)) = THINKING_LEVELS.iter().find(|(name, _)| *name == effort) {
            out.thinking = Thinking::Budget(*budget);
        }
        out
    }
}

/// The `anthropic-beta` values a request needs, after the `compat` allow list
/// (`None` lets them all through; `Some(list)` keeps only those on it).
#[must_use]
pub fn betas(opts: &Options, has_tools: bool, oauth: bool) -> Vec<&'static str> {
    let mut out = Vec::new();
    if oauth {
        out.push(crate::oauth::OAUTH_BETA);
    }
    if has_tools && opts.thinking.is_on() {
        out.push(INTERLEAVED_THINKING_BETA);
    }
    if opts.fast {
        out.push(FAST_MODE_BETA);
    }
    if let Some(allowed) = &opts.compat.betas {
        out.retain(|b| allowed.iter().any(|a| a == b));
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

    let ops = context_ops(&req.model);
    // `cache_control` on a `system` message is a 400: the breakpoint goes on
    // the turn before it.
    let breakpoint = req
        .cache_breakpoint
        .filter(|at| *at < req.messages.len())
        .map(|at| {
            (0..=at)
                .rev()
                .find(|i| req.messages[*i].role != MessageRole::System)
                .unwrap_or(at)
        });
    let mut messages = Vec::with_capacity(req.messages.len());
    for (i, m) in req.messages.iter().enumerate() {
        if m.role == MessageRole::System {
            let next = req.messages.get(i + 1).map(|n| n.role);
            let after_user = messages
                .last()
                .and_then(|v: &Value| v["role"].as_str())
                .is_some_and(|r| r == "user")
                && req.messages[i - usize::from(i > 0)].role == MessageRole::User;
            // Text-only, right after a user turn, and last or before the
            // model's: anything else is marked text, which the API takes
            // anywhere (decision 0115 §6).
            let fits = i > 0 && after_user && matches!(next, None | Some(MessageRole::Assistant));
            if !ops.system_messages {
                // A model with none: hoisted rather than rejected.
                for block in &m.content {
                    if let ContentBlock::Text { text } = block {
                        if !system.is_empty() {
                            system.push_str("\n\n");
                        }
                        system.push_str(text);
                    }
                }
            } else if fits {
                let text: String = m
                    .content
                    .iter()
                    .filter_map(|b| match b {
                        ContentBlock::Text { text } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut value = json!({ "role": "system", "content": text });
                if req.one_turn.contains(&i) {
                    value["clear_at"] = json!("next_user_message");
                }
                messages.push(value);
            } else if let Some(value) = message(
                &Message {
                    role: MessageRole::User,
                    content: m.content.clone(),
                },
                caps,
                false,
                opts,
                memory,
                req,
            )? {
                messages.push(value);
            }
            continue;
        }
        let mark = caps.cache && opts.compat.cache_control && breakpoint == Some(i);
        if let Some(value) = message(m, caps, mark, opts, memory, req)? {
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
    let thinking = match opts.thinking {
        Thinking::Off => {
            if let Some(t) = req.temperature {
                body.insert("temperature".to_owned(), json!(t));
            }
            None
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
            Some(json!({ "type": "enabled", "budget_tokens": budget }))
        }
        Thinking::Adaptive(effort) => {
            // `compat.output_config.effort = false`: the endpoint is never sent it.
            if opts.compat.output_config_effort {
                body.insert("output_config".to_owned(), json!({ "effort": effort }));
            }
            Some(json!({ "type": "adaptive" }))
        }
    };
    if let Some(mut thinking) = thinking {
        if let Some(display) = opts.display {
            thinking["display"] = json!(display);
        }
        // Something before the newest message was edited: drop the reasoning
        // that no longer holds, rather than refuse the request (decision 0120 §7).
        if req.prefix_edited {
            thinking["block_binding"] = json!({ "prefix_mismatch_behavior": "drop_block" });
        }
        body.insert("thinking".to_owned(), thinking);
    }
    if let Some(clear) = &req.clear_results {
        let mut edit = json!({
            "type": "clear_tool_uses_20250919",
            "trigger": { "type": "input_tokens", "value": clear.trigger_tokens },
            "keep": { "type": "tool_uses", "value": clear.keep },
            "clear_at_least": { "type": "input_tokens", "value": clear.at_least_tokens },
        });
        if !clear.exclude.is_empty() {
            let names: Vec<_> = clear.exclude.iter().map(|n| wire_tool_name(n)).collect();
            edit["exclude_tools"] = json!(names);
        }
        body.insert("context_management".to_owned(), json!({ "edits": [edit] }));
    }
    if let Some(tier) = opts.service_tier {
        body.insert("service_tier".to_owned(), json!(tier));
    }
    if let Some(geo) = &opts.inference_geo {
        body.insert("inference_geo".to_owned(), json!(geo));
    }
    if opts.fast {
        body.insert("speed".to_owned(), json!("fast"));
    }
    if !req.stop.is_empty() {
        body.insert("stop_sequences".to_owned(), json!(req.stop));
    }
    // A provider without `tools` is never sent tool descriptors — not an empty
    // array, no key at all. Tool input streams eagerly on the tool itself, so
    // no beta is needed for it.
    if caps.tools && (!req.tools.is_empty() || !req.deferred_tools.is_empty()) {
        let declared = req.tools.iter().map(|t| {
            json!({
                "name": wire_tool_name(&t.name),
                "description": t.description,
                "input_schema": t.input_schema,
                "eager_input_streaming": true,
            })
        });
        // Known to the request and not loaded until a result refers to it, so
        // what a search finds leaves this list, and the prefix, alone.
        let deferred = req.deferred_tools.iter().map(|t| {
            json!({
                "name": wire_tool_name(&t.name),
                "description": t.description,
                "input_schema": t.input_schema,
                "eager_input_streaming": true,
                "defer_loading": true,
            })
        });
        body.insert(
            "tools".to_owned(),
            Value::Array(declared.chain(deferred).collect()),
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
    req: &ModelRequest,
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
        if let ContentBlock::ToolResult { call, outcome } = b
            && let Some(references) = tool_references(*call, outcome, req)
        {
            blocks.push(references);
            continue;
        }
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
                CacheTtl::OneHour if opts.compat.cache_control_ttl => {
                    json!({ "type": "ephemeral", "ttl": "1h" })
                }
                // `compat."cache_control.ttl" = false`: the default lifetime.
                _ => json!({ "type": "ephemeral" }),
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

/// A `tools.search` answer as references to what it found: the provider loads
/// the schemas, and the answer does not repeat them (decision 0118 §5). An
/// answer lists `tools` it can only have got from the deferred list.
fn tool_references(
    call: orrery_proto::CallId,
    outcome: &Outcome,
    req: &ModelRequest,
) -> Option<Value> {
    if req.deferred_tools.is_empty() {
        return None;
    }
    let Outcome::Ok {
        value: Some(value), ..
    } = outcome
    else {
        return None;
    };
    let content: Vec<Value> = value
        .get("tools")?
        .as_array()?
        .iter()
        .filter_map(|t| t.get("name").and_then(Value::as_str))
        .filter(|name| req.deferred_tools.iter().any(|d| d.name == *name))
        .map(|name| json!({ "type": "tool_reference", "tool_name": wire_tool_name(name) }))
        .collect();
    (!content.is_empty()).then(|| {
        json!({
            "type": "tool_result",
            "tool_use_id": sanitize_tool_id(&call.to_string()),
            "is_error": false,
            "content": content,
        })
    })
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
