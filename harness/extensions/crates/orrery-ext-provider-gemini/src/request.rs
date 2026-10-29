//! Building the `streamGenerateContent` body by hand.
//!
//! No vendored SDK, for the reason every provider here gives: the body is a
//! handful of keys and a content-block match.
//!
//! # Where Gemini differs from the other wires
//!
//! - The assistant is `role: "model"`, and there is no system role: the system
//!   prompt is `systemInstruction`, and a mid-conversation system message is
//!   folded into it.
//! - A tool call is a `functionCall` part with `args` as an object, and its
//!   result a `functionResponse` part in a **user** turn. Every result of one
//!   tool round goes in the same user turn.
//! - Gemini 3 matches a response to its call by `id`; Gemini 2.x has no ids and
//!   refuses one. See [`requires_call_ids`].
//! - `thoughtSignature` rides on a part and has to be sent back on the same
//!   part, to the same model. The transcript cannot hold it, so
//!   [`SignatureMemo`] does.
//! - The output cap, sampling and thinking live in `generationConfig`.

use std::collections::HashMap;

use orrery_proto::{CallId, ContentBlock, MessageRole, Outcome};
use orrery_provider::{Capabilities, ModelRequest, ProviderError};
use serde_json::{Map, Value, json};

use crate::memo::{SignatureMemo, valid_signature};

/// How hard the model is asked to think: the `thinking` setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Thinking {
    /// Not set: the model decides, and its thoughts are streamed.
    #[default]
    Dynamic,
    /// As little as the model allows. Gemini 2.5 Pro and Gemini 3 cannot turn
    /// it off entirely, so they get their lowest setting.
    Off,
    /// A little.
    Low,
    /// Some.
    Medium,
    /// A lot.
    High,
}

impl Thinking {
    /// The values the `thinking` setting accepts.
    pub const CHOICES: &'static [&'static str] = &["off", "low", "medium", "high"];

    /// Read the setting.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] for a value that is none of
    /// [`CHOICES`](Self::CHOICES), naming them — a typo in `config.toml` is
    /// said, not silently read as "unset".
    pub fn parse(value: Option<&str>) -> Result<Self, ProviderError> {
        let Some(raw) = value.map(str::trim).filter(|v| !v.is_empty()) else {
            return Ok(Self::Dynamic);
        };
        Ok(match raw.to_ascii_lowercase().as_str() {
            "off" | "none" | "false" => Self::Off,
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            _ => {
                return Err(ProviderError::BadRequest(format!(
                    "`thinking = \"{raw}\"` is not a setting Gemini knows: use one of {}, \
                     or leave it unset to let the model decide",
                    Self::CHOICES.join(", ")
                )));
            }
        })
    }
}

/// A model id without the `models/` prefix the list endpoint puts on it.
#[must_use]
pub fn bare_model(model: &str) -> &str {
    model.strip_prefix("models/").unwrap_or(model)
}

/// The major version in `gemini-<n>…` or `gemini-live-<n>…`.
#[must_use]
pub fn gemini_major(model: &str) -> Option<u32> {
    let id = bare_model(model).to_ascii_lowercase();
    let rest = id
        .strip_prefix("gemini-live-")
        .or_else(|| id.strip_prefix("gemini-"))?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Whether the model wants explicit ids on `functionCall` and
/// `functionResponse` — Gemini 3 and later. Gemini 2.x rejects them.
#[must_use]
pub fn requires_call_ids(model: &str) -> bool {
    gemini_major(model).is_some_and(|m| m >= 3)
}

/// Whether the model takes the discrete `thinkingLevel` rather than a token
/// `thinkingBudget`: Gemini 3 Pro and Flash, the `-latest` aliases, Gemma 4.
#[must_use]
pub fn uses_thinking_level(model: &str) -> bool {
    let id = bare_model(model).to_ascii_lowercase();
    if id == "gemini-flash-latest" || id == "gemini-flash-lite-latest" {
        return true;
    }
    if id.contains("gemma-4") || id.contains("gemma4") {
        return true;
    }
    // gemini-3-pro…, gemini-3.1-flash…, gemini-3.8-pro…
    id.match_indices("gemini-3").any(|(at, m)| {
        let mut rest = &id[at + m.len()..];
        if let Some(after) = rest.strip_prefix('.') {
            let digits = after.chars().take_while(char::is_ascii_digit).count();
            if digits == 0 {
                return false;
            }
            rest = &after[digits..];
        }
        rest.starts_with("-pro") || rest.starts_with("-flash")
    })
}

/// Whether the model thinks at all, and so accepts a `thinkingConfig`.
/// Gemini 2.0 and older refuse one.
#[must_use]
pub fn thinks(model: &str) -> bool {
    let id = bare_model(model).to_ascii_lowercase();
    uses_thinking_level(&id)
        || gemini_major(&id).is_some_and(|m| m >= 3)
        || id.contains("gemini-2.5")
        || id.ends_with("-latest")
}

/// The `thinkingConfig` for this model and setting, or `None` for a model
/// that does not think.
#[must_use]
pub fn thinking_config(model: &str, thinking: Thinking) -> Option<Value> {
    if !thinks(model) {
        return None;
    }
    let id = bare_model(model).to_ascii_lowercase();
    let level = uses_thinking_level(&id);
    let pro = id.contains("-pro");
    Some(match thinking {
        Thinking::Dynamic => json!({ "includeThoughts": true }),
        Thinking::Off if level => {
            // Gemini 3 cannot stop thinking; Pro's floor is LOW, Flash's MINIMAL.
            json!({ "thinkingLevel": if pro { "LOW" } else { "MINIMAL" } })
        }
        // 2.5 Pro's budget floor is 128; the rest take 0 as "off".
        Thinking::Off => json!({ "thinkingBudget": if pro { 128 } else { 0 } }),
        other if level => {
            let name = match other {
                Thinking::Low => "LOW",
                // Gemini 3 Pro (not 3.1) has no MEDIUM.
                Thinking::Medium if id.starts_with("gemini-3-pro") => "HIGH",
                Thinking::Medium => "MEDIUM",
                _ => "HIGH",
            };
            json!({ "includeThoughts": true, "thinkingLevel": name })
        }
        other => json!({ "includeThoughts": true, "thinkingBudget": budget(&id, other) }),
    })
}

/// Token budgets for the 2.5 family, which takes a number rather than a level.
/// `-1` is "dynamic", for a model this table does not know.
fn budget(id: &str, thinking: Thinking) -> i64 {
    let (low, medium, high) = if id.contains("2.5-pro") {
        (2_048, 8_192, 32_768)
    } else if id.contains("2.5-flash") {
        (2_048, 8_192, 24_576)
    } else {
        return -1;
    };
    match thinking {
        Thinking::Low => low,
        Thinking::Medium => medium,
        _ => high,
    }
}

/// A function-call id as Gemini accepts it: `[A-Za-z0-9_-]`, at most 64.
#[must_use]
pub fn sanitize_call_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect()
}

/// The whole request body, ready to `POST`.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] when the request asks for something the
/// declared [`Capabilities`] rule out, or carries a block this wire cannot
/// express. Rejecting is the point: silently dropping a block would send the
/// model a conversation that never happened.
pub fn build_body(
    req: &ModelRequest,
    caps: &Capabilities,
    thinking: Thinking,
    memo: &SignatureMemo,
) -> Result<Value, ProviderError> {
    let model = bare_model(&req.model);
    let ids = requires_call_ids(model);
    // A `functionResponse` needs the name of the call it answers, and the
    // transcript's tool result only holds the call id.
    let names: HashMap<CallId, &str> = req
        .messages
        .iter()
        .flat_map(|m| &m.content)
        .filter_map(|b| match b {
            ContentBlock::ToolUse { call, name, .. } => Some((*call, name.as_str())),
            _ => None,
        })
        .collect();
    let wire_id = |call: CallId| -> String {
        let minted = memo
            .call(call)
            .filter(|c| c.model == model)
            .and_then(|c| c.wire_id)
            .unwrap_or_else(|| call.to_string());
        sanitize_call_id(&minted)
    };

    let mut system: Vec<String> = req.system.iter().map(ToString::to_string).collect();
    let mut contents: Vec<Value> = Vec::with_capacity(req.messages.len());

    for m in req.messages.iter() {
        match m.role {
            MessageRole::System => {
                for b in &m.content {
                    if let ContentBlock::Text { text } = b {
                        system.push(text.clone());
                    }
                }
            }
            MessageRole::Assistant => {
                let mut parts = Vec::new();
                for b in &m.content {
                    match b {
                        ContentBlock::Thinking { text } => {
                            // Only a thought this model produced goes back, and
                            // only with its signature: without one it is noise
                            // Gemini would read as prose.
                            if let Some(sig) = memo.text_signature(true, text, model) {
                                parts.push(json!({
                                    "thought": true,
                                    "text": text,
                                    "thoughtSignature": sig,
                                }));
                            }
                        }
                        ContentBlock::Text { text } => {
                            let sig = memo.text_signature(false, text, model);
                            if text.trim().is_empty() && sig.is_none() {
                                continue;
                            }
                            let mut part = Map::new();
                            part.insert("text".to_owned(), json!(text));
                            if let Some(sig) = sig {
                                part.insert("thoughtSignature".to_owned(), json!(sig));
                            }
                            parts.push(Value::Object(part));
                        }
                        ContentBlock::ToolUse { call, name, input } => {
                            let mut function = Map::new();
                            function.insert("name".to_owned(), json!(name));
                            function.insert(
                                "args".to_owned(),
                                if input.is_object() {
                                    input.clone()
                                } else {
                                    json!({})
                                },
                            );
                            if ids {
                                function.insert("id".to_owned(), json!(wire_id(*call)));
                            }
                            let mut part = Map::new();
                            part.insert("functionCall".to_owned(), Value::Object(function));
                            if let Some(sig) = memo
                                .call(*call)
                                .filter(|c| c.model == model)
                                .and_then(|c| c.signature)
                                .filter(|s| valid_signature(s))
                            {
                                part.insert("thoughtSignature".to_owned(), json!(sig));
                            }
                            parts.push(Value::Object(part));
                        }
                        ContentBlock::Image { media_type, data } => {
                            parts.push(image(media_type, data, caps)?);
                        }
                        ContentBlock::ToolResult { .. } => {
                            return Err(ProviderError::BadRequest(
                                "a tool result in an assistant message cannot be sent to Gemini"
                                    .to_owned(),
                            ));
                        }
                        other => return Err(unsupported(other)),
                    }
                }
                if !parts.is_empty() {
                    contents.push(json!({ "role": "model", "parts": parts }));
                }
            }
            // The person, or a tool result being handed back.
            _ => {
                let mut responses = Vec::new();
                let mut parts = Vec::new();
                for b in &m.content {
                    match b {
                        ContentBlock::Text { text } => {
                            if !text.is_empty() {
                                parts.push(json!({ "text": text }));
                            }
                        }
                        ContentBlock::Image { media_type, data } => {
                            parts.push(image(media_type, data, caps)?);
                        }
                        ContentBlock::ToolResult { call, outcome } => {
                            let mut function = Map::new();
                            function.insert(
                                "name".to_owned(),
                                json!(names.get(call).copied().unwrap_or("tool")),
                            );
                            function.insert("response".to_owned(), response(outcome));
                            if ids {
                                function.insert("id".to_owned(), json!(wire_id(*call)));
                            }
                            responses.push(json!({ "functionResponse": function }));
                        }
                        // Reasoning is the model's, never the person's.
                        ContentBlock::Thinking { .. } => {}
                        ContentBlock::ToolUse { .. } => {
                            return Err(ProviderError::BadRequest(
                                "a tool call in a user message cannot be sent to Gemini".to_owned(),
                            ));
                        }
                        other => return Err(unsupported(other)),
                    }
                }
                if !responses.is_empty() {
                    push_responses(&mut contents, responses);
                }
                if !parts.is_empty() {
                    contents.push(json!({ "role": "user", "parts": parts }));
                }
            }
        }
    }

    let mut generation = Map::new();
    generation.insert("maxOutputTokens".to_owned(), json!(req.max_output_tokens));
    if let Some(t) = req.temperature {
        generation.insert("temperature".to_owned(), json!(t));
    }
    if !req.stop.is_empty() {
        generation.insert("stopSequences".to_owned(), json!(req.stop));
    }
    if let Some(config) = thinking_config(model, thinking) {
        generation.insert("thinkingConfig".to_owned(), config);
    }

    let mut body = Map::new();
    body.insert("contents".to_owned(), Value::Array(contents));
    let system = system.join("\n\n");
    if !system.trim().is_empty() {
        body.insert(
            "systemInstruction".to_owned(),
            json!({ "parts": [{ "text": system }] }),
        );
    }
    body.insert("generationConfig".to_owned(), Value::Object(generation));
    // Never `"tools": []` — an empty declaration list is a 400.
    if caps.tools && !req.tools.is_empty() {
        let declarations: Vec<Value> = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "description": t.description,
                    "parametersJsonSchema": t.input_schema,
                })
            })
            .collect();
        body.insert(
            "tools".to_owned(),
            json!([{ "functionDeclarations": declarations }]),
        );
        body.insert(
            "toolConfig".to_owned(),
            json!({ "functionCallingConfig": { "mode": "AUTO" } }),
        );
    }
    Ok(Value::Object(body))
}

/// Every result of one tool round goes in **one** user turn: when the turn
/// before is already the results of this round, they join it.
fn push_responses(contents: &mut Vec<Value>, responses: Vec<Value>) {
    if let Some(last) = contents.last_mut()
        && last["role"] == "user"
        && last["parts"]
            .as_array()
            .is_some_and(|p| !p.is_empty() && p.iter().all(|p| p.get("functionResponse").is_some()))
        && let Some(parts) = last["parts"].as_array_mut()
    {
        parts.extend(responses);
        return;
    }
    contents.push(json!({ "role": "user", "parts": responses }));
}

fn image(media_type: &str, data: &str, caps: &Capabilities) -> Result<Value, ProviderError> {
    if !caps.images {
        return Err(ProviderError::BadRequest(format!(
            "this model does not accept images, and a message carries a {media_type} block"
        )));
    }
    Ok(json!({ "inlineData": { "mimeType": media_type, "data": data } }))
}

fn unsupported(block: &ContentBlock) -> ProviderError {
    ProviderError::BadRequest(format!("this build cannot express {block:?} to Gemini"))
}

/// What the model is told a tool did: `{output}` when it worked, `{error}`
/// when it did not — Gemini reads the key.
fn response(outcome: &Outcome) -> Value {
    let text = orrery_openai_wire::request::outcome_text(outcome);
    match outcome {
        Outcome::Ok { .. } => json!({ "output": text }),
        _ => json!({ "error": text }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_off_the_id() {
        assert_eq!(gemini_major("gemini-2.5-flash"), Some(2));
        assert_eq!(gemini_major("models/gemini-3-pro-preview"), Some(3));
        assert_eq!(gemini_major("gemini-live-3.1-flash"), Some(3));
        assert_eq!(gemini_major("gemma-3-27b-it"), None);
        assert!(requires_call_ids("gemini-3-flash-preview"));
        assert!(!requires_call_ids("gemini-2.5-pro"));
    }

    #[test]
    fn gemini_3_takes_a_level_and_2_5_a_budget() {
        assert!(uses_thinking_level("gemini-3-pro-preview"));
        assert!(uses_thinking_level("gemini-3.1-flash-lite"));
        assert!(uses_thinking_level("gemini-flash-latest"));
        assert!(uses_thinking_level("gemma-4-12b"));
        assert!(!uses_thinking_level("gemini-2.5-pro"));
        assert!(!uses_thinking_level("gemini-3.x-pro"));
        assert!(thinks("gemini-2.5-flash-lite"));
        assert!(!thinks("gemini-2.0-flash"));
    }

    #[test]
    fn the_setting_is_read_loudly() {
        assert_eq!(Thinking::parse(None).unwrap(), Thinking::Dynamic);
        assert_eq!(Thinking::parse(Some("HIGH")).unwrap(), Thinking::High);
        let err = Thinking::parse(Some("loud")).unwrap_err().to_string();
        assert!(err.contains("off, low, medium, high"), "{err}");
    }

    #[test]
    fn thinking_config_per_family() {
        assert_eq!(
            thinking_config("gemini-2.5-flash", Thinking::Dynamic),
            Some(json!({ "includeThoughts": true }))
        );
        assert_eq!(
            thinking_config("gemini-2.5-flash", Thinking::Medium),
            Some(json!({ "includeThoughts": true, "thinkingBudget": 8192 }))
        );
        assert_eq!(
            thinking_config("gemini-2.5-pro", Thinking::Off),
            Some(json!({ "thinkingBudget": 128 }))
        );
        assert_eq!(
            thinking_config("gemini-2.5-flash", Thinking::Off),
            Some(json!({ "thinkingBudget": 0 }))
        );
        assert_eq!(
            thinking_config("gemini-3-flash-preview", Thinking::Low),
            Some(json!({ "includeThoughts": true, "thinkingLevel": "LOW" }))
        );
        assert_eq!(
            thinking_config("gemini-3-flash-preview", Thinking::Off),
            Some(json!({ "thinkingLevel": "MINIMAL" }))
        );
        assert_eq!(
            thinking_config("gemini-3-pro-preview", Thinking::Medium),
            Some(json!({ "includeThoughts": true, "thinkingLevel": "HIGH" }))
        );
        assert_eq!(thinking_config("gemini-2.0-flash", Thinking::High), None);
    }

    #[test]
    fn call_ids_are_sanitised_and_capped() {
        assert_eq!(sanitize_call_id("call:1/a b"), "call_1_a_b");
        assert_eq!(sanitize_call_id(&"x".repeat(80)).len(), 64);
    }
}
