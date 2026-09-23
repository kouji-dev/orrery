//! Building the `POST /v1/responses` body by hand.
//!
//! # Where this differs from chat completions
//!
//! - the system prompt is `instructions`, not a message;
//! - the conversation is `input`, a list of *items*: messages, `function_call`,
//!   `function_call_output` and `reasoning`, each its own entry;
//! - the output cap is `max_output_tokens`, and the API refuses one below
//!   [`MIN_OUTPUT_TOKENS`];
//! - `store: false`, so OpenAI keeps nothing between requests and reasoning
//!   only carries over because [`Replay`] sends it back;
//! - there is no `stop` parameter on this API, so
//!   [`ModelRequest::stop`] is not sent. The kernel still sees every token and
//!   can stop on its own;
//! - `prompt_cache_key` would be the session id, and [`ModelRequest`] carries
//!   none, so it is omitted and OpenAI's automatic prefix cache does the work.

use orrery_openai_wire::request::outcome_text;
use orrery_proto::{CallId, ContentBlock, Message, MessageRole};
use orrery_provider::{Capabilities, ModelRequest, ProviderError};
use serde_json::{Map, Value, json};

use crate::replay::Replay;

/// The smallest `max_output_tokens` the Responses API accepts.
pub const MIN_OUTPUT_TOKENS: u64 = 16;

/// How hard a reasoning model thinks: the `effort` setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effort {
    /// No reasoning. Sent as `effort: "none"`, with no summary asked for.
    None,
    /// `low`.
    Low,
    /// `medium`.
    Medium,
    /// `high`.
    High,
}

impl Effort {
    /// Every value the setting accepts, in the order a picker shows them.
    pub const CHOICES: &'static [&'static str] = &["none", "low", "medium", "high"];

    /// Read the setting.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] naming the accepted values, so a typo in
    /// `config.toml` fails at build time with its fix rather than as a 400
    /// from the first turn.
    pub fn parse(raw: &str) -> Result<Self, ProviderError> {
        Ok(match raw.trim().to_ascii_lowercase().as_str() {
            "none" | "off" => Self::None,
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            other => {
                return Err(ProviderError::BadRequest(format!(
                    "`effort = \"{other}\"` is not an OpenAI reasoning effort: set \
                     `[providers.openai] effort` to one of {}",
                    Self::CHOICES.join(", ")
                )));
            }
        })
    }

    /// The wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// The whole request body, ready to `POST`.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] when the request carries something the
/// declared [`Capabilities`] rule out, rather than dropping it and sending the
/// model a conversation that never happened.
pub fn build_body(
    req: &ModelRequest,
    caps: &Capabilities,
    effort: Option<Effort>,
    replay: &Replay,
) -> Result<Value, ProviderError> {
    let mut input: Vec<Value> = Vec::with_capacity(req.messages.len());
    for m in req.messages.iter() {
        match m.role {
            MessageRole::Assistant => assistant(&mut input, m, &req.model, replay)?,
            MessageRole::System => system(&mut input, m),
            // The person, a tool result, and any role added later: all input.
            _ => user(&mut input, m, caps, replay)?,
        }
    }

    let mut body = Map::new();
    body.insert("model".to_owned(), json!(req.model));
    body.insert("input".to_owned(), Value::Array(input));
    if let Some(system) = &req.system {
        body.insert("instructions".to_owned(), json!(system.to_string()));
    }
    body.insert(
        "max_output_tokens".to_owned(),
        json!(req.max_output_tokens.max(MIN_OUTPUT_TOKENS)),
    );
    body.insert("store".to_owned(), json!(false));
    body.insert("stream".to_owned(), json!(true));
    if let Some(t) = req.temperature {
        body.insert("temperature".to_owned(), json!(t));
    }
    // Never `"tools": []`.
    if caps.tools && !req.tools.is_empty() {
        body.insert(
            "tools".to_owned(),
            Value::Array(
                req.tools
                    .iter()
                    .map(|t| {
                        json!({
                            "type": "function",
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.input_schema,
                            // Strict mode rewrites what a schema may say
                            // (every property required, no open objects), and
                            // the kernel validates the arguments anyway.
                            "strict": false,
                        })
                    })
                    .collect(),
            ),
        );
    }
    match effort {
        None => {}
        Some(Effort::None) => {
            body.insert("reasoning".to_owned(), json!({ "effort": "none" }));
        }
        Some(e) => {
            body.insert(
                "reasoning".to_owned(),
                json!({ "effort": e.as_str(), "summary": "auto" }),
            );
            // The one way reasoning survives `store: false`: it comes back
            // encrypted, and goes out again on the next request.
            body.insert("include".to_owned(), json!(["reasoning.encrypted_content"]));
        }
    }
    Ok(Value::Object(body))
}

/// A mid-conversation system message, as the `developer` role this API reads.
fn system(out: &mut Vec<Value>, m: &Message) {
    let text = texts(m).collect::<Vec<_>>().join("\n");
    if !text.is_empty() {
        out.push(json!({ "role": "developer", "content": text }));
    }
}

/// A user message becomes its tool results — one `function_call_output` each,
/// first, so each sits right after the calls it answers — then its own words.
fn user(
    out: &mut Vec<Value>,
    m: &Message,
    caps: &Capabilities,
    replay: &Replay,
) -> Result<(), ProviderError> {
    let mut content: Vec<Value> = Vec::new();
    for b in &m.content {
        match b {
            ContentBlock::Text { text } => {
                content.push(json!({ "type": "input_text", "text": text }));
            }
            ContentBlock::Image { media_type, data } => {
                if !caps.images {
                    return Err(ProviderError::BadRequest(format!(
                        "this model does not accept images, and a message carries a \
                         {media_type} block"
                    )));
                }
                content.push(json!({
                    "type": "input_image",
                    "detail": "auto",
                    "image_url": format!("data:{media_type};base64,{data}"),
                }));
            }
            ContentBlock::ToolResult { call, outcome } => out.push(json!({
                "type": "function_call_output",
                "call_id": replay.wire_id(*call),
                "output": outcome_text(outcome),
            })),
            // Reasoning in a user turn is nobody's; it stays in the transcript.
            ContentBlock::Thinking { .. } => {}
            other => {
                return Err(ProviderError::BadRequest(format!(
                    "this build cannot express {other:?} to the OpenAI Responses API"
                )));
            }
        }
    }
    if !content.is_empty() {
        out.push(json!({ "role": "user", "content": content }));
    }
    Ok(())
}

/// One piece of an assistant turn, as the transcript holds it.
enum Piece<'a> {
    Text(String),
    Call {
        call: CallId,
        name: &'a str,
        input: &'a Value,
    },
}

/// An assistant message becomes its items.
///
/// When [`Replay`] remembers the response it came from, and the model is the
/// same, the items go out in the order the server produced them, with their
/// ids and with the reasoning between them. Otherwise the transcript's text
/// and calls go out alone: valid, and without the reasoning.
fn assistant(
    out: &mut Vec<Value>,
    m: &Message,
    model: &str,
    replay: &Replay,
) -> Result<(), ProviderError> {
    let mut pieces: Vec<Piece<'_>> = Vec::new();
    for b in &m.content {
        match b {
            ContentBlock::Text { text } => match pieces.last_mut() {
                Some(Piece::Text(run)) => run.push_str(text),
                _ => pieces.push(Piece::Text(text.clone())),
            },
            ContentBlock::ToolUse { call, name, input } => pieces.push(Piece::Call {
                call: *call,
                name,
                input,
            }),
            // Its text alone is not what the API accepts back; the encrypted
            // item is, and that comes from `Replay`.
            ContentBlock::Thinking { .. } => {}
            other => {
                return Err(ProviderError::BadRequest(format!(
                    "this build cannot express {other:?} in an assistant turn to the \
                     OpenAI Responses API"
                )));
            }
        }
    }

    let first_call = pieces.iter().find_map(|p| match p {
        Piece::Call { call, .. } => Some(*call),
        Piece::Text(_) => None,
    });
    let all_text: String = pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Text(t) => Some(t.as_str()),
            Piece::Call { .. } => None,
        })
        .collect();

    let recorded = replay
        .find(first_call, &all_text)
        .filter(|r| r.model == model);
    let Some(recorded) = recorded else {
        for p in &pieces {
            out.push(plain(p, replay));
        }
        return Ok(());
    };

    let mut used = vec![false; pieces.len()];
    let mut reasoning: Vec<Value> = Vec::new();
    for item in &recorded.items {
        match item["type"].as_str() {
            Some("reasoning") => reasoning.push(item.clone()),
            Some("message") => {
                let Some(i) =
                    (0..pieces.len()).find(|&i| !used[i] && matches!(pieces[i], Piece::Text(_)))
                else {
                    continue;
                };
                used[i] = true;
                out.append(&mut reasoning);
                let Piece::Text(text) = &pieces[i] else {
                    continue;
                };
                let mut msg = json!({
                    "type": "message",
                    "role": "assistant",
                    "status": "completed",
                    "content": [{ "type": "output_text", "text": text, "annotations": [] }],
                });
                if let Some(id) = item["id"].as_str() {
                    msg["id"] = json!(id);
                }
                if let Some(phase) = item.get("phase").filter(|p| p.is_string()) {
                    msg["phase"] = phase.clone();
                }
                out.push(msg);
            }
            Some("function_call") => {
                let wire = item["call_id"].as_str().unwrap_or_default();
                let Some(i) = (0..pieces.len()).find(|&i| {
                    !used[i]
                        && matches!(pieces[i], Piece::Call { call, .. } if replay.wire_id(call) == wire)
                }) else {
                    continue;
                };
                used[i] = true;
                out.append(&mut reasoning);
                let mut call = plain(&pieces[i], replay);
                if let Some(id) = item["id"].as_str().filter(|id| id.starts_with("fc")) {
                    call["id"] = json!(id);
                }
                out.push(call);
            }
            _ => {}
        }
    }
    // Reasoning with nothing after it is refused ("provided without its
    // required following item"), so a trailing run is dropped. Whatever the
    // transcript has that the record did not goes out plain.
    for (i, p) in pieces.iter().enumerate() {
        if !used[i] {
            out.push(plain(p, replay));
        }
    }
    Ok(())
}

/// A piece with no ids and no reasoning: what any model accepts.
fn plain(p: &Piece<'_>, replay: &Replay) -> Value {
    match p {
        Piece::Text(text) => json!({ "role": "assistant", "content": text }),
        Piece::Call { call, name, input } => json!({
            "type": "function_call",
            "call_id": replay.wire_id(*call),
            "name": name,
            // A *string* of JSON, not an object.
            "arguments": serde_json::to_string(input).unwrap_or_else(|_| "{}".to_owned()),
        }),
    }
}

fn texts(m: &Message) -> impl Iterator<Item = &str> {
    m.content.iter().filter_map(|b| match b {
        ContentBlock::Text { text } => Some(text.as_str()),
        _ => None,
    })
}
