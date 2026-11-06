//! Anthropic's frames onto [`ModelEvent`].
//!
//! The mapper is stateful because the wire format is: a
//! `content_block_delta` says only `index`, and what an index *means* was
//! decided by the `content_block_start` that opened it.

use std::collections::HashMap;
use std::sync::Arc;

use orrery_proto::{CallId, Usage};
use orrery_provider::{ModelEvent, ProviderError, StopReason};
use serde::Deserialize;

use crate::reasoning::{Reasoning, ReasoningMemory, anchor};
use crate::sse::SseEvent;

/// One Anthropic `stop_reason` string onto [`StopReason`].
///
/// # Errors
///
/// [`ProviderError::BadRequest`] for a reason this build has never heard of.
/// Deliberately not a silent `EndTurn`: "the turn finished normally" is exactly
/// the lie that hides a truncation, and a new stop reason is a thing a human
/// should look at.
pub fn stop_reason(raw: &str) -> Result<StopReason, ProviderError> {
    Ok(match raw {
        "end_turn" => StopReason::EndTurn,
        "tool_use" => StopReason::ToolUse,
        "max_tokens" => StopReason::MaxTokens,
        "stop_sequence" => StopReason::StopSequence,
        "refusal" => StopReason::Refusal,
        other => {
            return Err(ProviderError::BadRequest(format!(
                "unknown Anthropic stop_reason `{other}`: this build cannot say how the turn ended"
            )));
        }
    })
}

/// What an open content block is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Block {
    Text,
    /// Its text and signature so far.
    Thinking {
        text: String,
        signature: String,
    },
    /// Its opaque payload.
    Redacted(String),
    /// The call minted for this block.
    ToolUse(CallId),
}

#[derive(Debug, Deserialize)]
struct WireUsage {
    #[serde(default)]
    input_tokens: Option<u64>,
    #[serde(default)]
    output_tokens: Option<u64>,
    #[serde(default)]
    cache_read_input_tokens: Option<u64>,
    #[serde(default)]
    cache_creation_input_tokens: Option<u64>,
}

impl WireUsage {
    fn into_usage(self) -> Usage {
        Usage {
            // Cache creation is billed as input, and Anthropic reports it
            // separately from `input_tokens`. Summing them is what makes the
            // budget match the invoice.
            input_tokens: self.input_tokens.unwrap_or(0)
                + self.cache_read_input_tokens.unwrap_or(0)
                + self.cache_creation_input_tokens.unwrap_or(0),
            output_tokens: self.output_tokens.unwrap_or(0),
            cache_hits: self.cache_read_input_tokens.unwrap_or(0),
            // Pricing is not the provider's to know: the kernel holds the rate
            // card, because it is the thing that has to compare a spend to a
            // budget across providers.
            micro_usd: None,
        }
    }
}

/// Turns Anthropic frames into provider-neutral events.
#[derive(Debug, Default)]
pub struct EventMapper {
    blocks: HashMap<u64, Block>,
    /// Closed thinking and redacted blocks, in order, signatures kept.
    reasoning: Vec<Reasoning>,
    /// What anchors this response in the transcript.
    first_call: Option<CallId>,
    text: String,
    thinking: String,
    /// Where the reasoning is remembered when the response ends.
    memory: Option<Arc<ReasoningMemory>>,
    /// Wire tool name → the harness's own (`builtin_read` → `builtin.read`).
    tool_names: HashMap<String, String>,
    /// What this response already reported.
    reported: Usage,
}

impl EventMapper {
    /// A mapper with no blocks open.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A mapper that remembers this response's signed reasoning in `memory`
    /// when the response ends, so the next request can send it back.
    #[must_use]
    pub fn with_memory(memory: Arc<ReasoningMemory>) -> Self {
        Self {
            memory: Some(memory),
            ..Self::default()
        }
    }

    /// Maps the tool names the model calls back to the ones the request
    /// offered, undoing [`wire_tool_name`](crate::request::wire_tool_name).
    #[must_use]
    pub fn with_tool_names<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        self.tool_names = names
            .into_iter()
            .map(|n| (crate::request::wire_tool_name(n), n.to_owned()))
            .collect();
        self
    }

    /// The reasoning blocks closed so far, signatures and redacted data kept.
    #[must_use]
    pub fn reasoning(&self) -> &[Reasoning] {
        &self.reasoning
    }

    fn commit(&mut self) {
        let Some(memory) = &self.memory else { return };
        if self.reasoning.is_empty() {
            return;
        }
        let call = self.first_call.map(|c| c.to_string());
        if let Some(anchor) = anchor(call.as_deref(), &self.text, &self.thinking) {
            memory.remember(anchor, self.reasoning.clone());
        }
    }

    /// Map one frame. Most produce one event; `message_start` produces two and
    /// `ping` produces none.
    ///
    /// # Errors
    ///
    /// [`ProviderError`] when the frame is an `error` event — classified by its
    /// Anthropic error type — or when it is not the JSON its name promises.
    pub fn frame(&mut self, ev: &SseEvent) -> Result<Vec<ModelEvent>, ProviderError> {
        let json = |ev: &SseEvent| -> Result<serde_json::Value, ProviderError> {
            serde_json::from_str(&ev.data).map_err(|e| {
                ProviderError::BadRequest(format!("`{}` frame is not JSON: {e}", ev.name))
            })
        };
        match ev.name.as_str() {
            // Keep-alive. Not nothing — it proves the stream is alive — but it
            // carries no model output, so it maps to no event.
            "ping" => Ok(Vec::new()),
            "message_start" => {
                let v = json(ev)?;
                let id = v["message"]["id"].as_str().unwrap_or_default().to_owned();
                let mut out = vec![ModelEvent::Started { id }];
                if let Some(u) = Self::usage(&v["message"]["usage"])? {
                    out.push(ModelEvent::Usage {
                        usage: self.fresh(u),
                    });
                }
                Ok(out)
            }
            "content_block_start" => {
                let v = json(ev)?;
                let index = Self::index(&v)?;
                let block = &v["content_block"];
                match block["type"].as_str() {
                    Some("text") => {
                        self.blocks.insert(index, Block::Text);
                        Ok(Vec::new())
                    }
                    Some("thinking") => {
                        let text = block["thinking"].as_str().unwrap_or_default().to_owned();
                        let signature = block["signature"].as_str().unwrap_or_default().to_owned();
                        self.thinking.push_str(&text);
                        let out = if text.is_empty() {
                            Vec::new()
                        } else {
                            vec![ModelEvent::ThinkingDelta { text: text.clone() }]
                        };
                        self.blocks
                            .insert(index, Block::Thinking { text, signature });
                        Ok(out)
                    }
                    Some("redacted_thinking") => {
                        let data = block["data"].as_str().unwrap_or_default().to_owned();
                        self.blocks.insert(index, Block::Redacted(data));
                        Ok(Vec::new())
                    }
                    Some("tool_use" | "server_tool_use") => {
                        // Anthropic's `toolu_…` id is not a uuid, and `CallId`
                        // is. We mint our own and use it on the way back out
                        // too, so the two sides of a request match without a
                        // mapping table that could go stale.
                        let call = CallId::new();
                        self.first_call.get_or_insert(call);
                        self.blocks.insert(index, Block::ToolUse(call));
                        let name = block["name"].as_str().unwrap_or_default();
                        let name = self.tool_names.get(name).map_or(name, String::as_str);
                        Ok(vec![ModelEvent::ToolUseStart {
                            call,
                            name: name.to_owned(),
                        }])
                    }
                    other => Err(ProviderError::BadRequest(format!(
                        "unknown Anthropic content block type `{}`",
                        other.unwrap_or("<missing>")
                    ))),
                }
            }
            "content_block_delta" => {
                let v = json(ev)?;
                let index = Self::index(&v)?;
                let delta = &v["delta"];
                let text = |k: &str| delta[k].as_str().unwrap_or_default().to_owned();
                Ok(match delta["type"].as_str() {
                    Some("text_delta") => {
                        let t = text("text");
                        self.text.push_str(&t);
                        vec![ModelEvent::TextDelta { text: t }]
                    }
                    Some("thinking_delta") => {
                        let t = text("thinking");
                        self.thinking.push_str(&t);
                        if let Some(Block::Thinking { text, .. }) = self.blocks.get_mut(&index) {
                            text.push_str(&t);
                        }
                        vec![ModelEvent::ThinkingDelta { text: t }]
                    }
                    // The signature of a thinking block. Not model output, so
                    // no event, but kept: the block must go back with it (see
                    // `reasoning.rs`).
                    Some("signature_delta") => {
                        if let Some(Block::Thinking { signature, .. }) = self.blocks.get_mut(&index)
                        {
                            signature.push_str(&text("signature"));
                        }
                        Vec::new()
                    }
                    Some("input_json_delta") => {
                        let Some(Block::ToolUse(call)) = self.blocks.get(&index).cloned() else {
                            return Err(ProviderError::BadRequest(format!(
                                "input_json_delta for block {index}, which is not a tool use"
                            )));
                        };
                        vec![ModelEvent::ToolUseDelta {
                            call,
                            json_fragment: text("partial_json"),
                        }]
                    }
                    other => {
                        return Err(ProviderError::BadRequest(format!(
                            "unknown Anthropic delta type `{}`",
                            other.unwrap_or("<missing>")
                        )));
                    }
                })
            }
            "content_block_stop" => {
                let v = json(ev)?;
                let index = Self::index(&v)?;
                Ok(match self.blocks.remove(&index) {
                    Some(Block::ToolUse(call)) => vec![ModelEvent::ToolUseEnd { call }],
                    Some(Block::Thinking { text, signature }) => {
                        self.reasoning.push(Reasoning::Thinking { text, signature });
                        Vec::new()
                    }
                    Some(Block::Redacted(data)) => {
                        self.reasoning.push(Reasoning::Redacted { data });
                        Vec::new()
                    }
                    _ => Vec::new(),
                })
            }
            "message_delta" => {
                let v = json(ev)?;
                let mut out = Vec::new();
                if let Some(u) = Self::usage(&v["usage"])? {
                    out.push(ModelEvent::Usage {
                        usage: self.fresh(u),
                    });
                }
                // What the server cleared itself (decision 0119 §3).
                let applied = v["context_management"]["applied_edits"].as_array();
                let (tool_uses, tokens) =
                    applied.into_iter().flatten().fold((0, 0), |(n, t), e| {
                        (
                            n + e["cleared_tool_uses"].as_u64().unwrap_or(0),
                            t + e["cleared_input_tokens"].as_u64().unwrap_or(0),
                        )
                    });
                if tool_uses > 0 || tokens > 0 {
                    out.push(ModelEvent::Cleared { tool_uses, tokens });
                }
                if let Some(raw) = v["delta"]["stop_reason"].as_str() {
                    out.push(ModelEvent::Done {
                        stop: stop_reason(raw)?,
                    });
                    // Every block is closed by now: remember the turn.
                    self.commit();
                }
                Ok(out)
            }
            // `Done` already went out with `message_delta`'s stop reason; the
            // stop frame is the envelope closing, not a second ending.
            "message_stop" => Ok(Vec::new()),
            "error" => {
                let v = json(ev)?;
                Err(crate::classify_wire_error(
                    v["error"]["type"].as_str().unwrap_or_default(),
                    v["error"]["message"].as_str().unwrap_or_default(),
                ))
            }
            other => Err(ProviderError::BadRequest(format!(
                "unknown Anthropic event `{other}`"
            ))),
        }
    }

    fn index(v: &serde_json::Value) -> Result<u64, ProviderError> {
        v["index"].as_u64().ok_or_else(|| {
            ProviderError::BadRequest("content block frame has no `index`".to_owned())
        })
    }

    /// The API's usage is a running total for the response, and `message_delta`
    /// can repeat what `message_start` said: only what is new is passed on, as
    /// the kernel adds them up.
    fn fresh(&mut self, total: Usage) -> Usage {
        let new = Usage {
            input_tokens: total
                .input_tokens
                .saturating_sub(self.reported.input_tokens),
            output_tokens: total
                .output_tokens
                .saturating_sub(self.reported.output_tokens),
            cache_hits: total.cache_hits.saturating_sub(self.reported.cache_hits),
            micro_usd: total.micro_usd,
        };
        self.reported.input_tokens = self.reported.input_tokens.max(total.input_tokens);
        self.reported.output_tokens = self.reported.output_tokens.max(total.output_tokens);
        self.reported.cache_hits = self.reported.cache_hits.max(total.cache_hits);
        new
    }

    fn usage(v: &serde_json::Value) -> Result<Option<Usage>, ProviderError> {
        if v.is_null() {
            return Ok(None);
        }
        let wire: WireUsage = serde_json::from_value(v.clone())
            .map_err(|e| ProviderError::BadRequest(format!("usage is not usage: {e}")))?;
        Ok(Some(wire.into_usage()))
    }
}
