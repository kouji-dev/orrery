//! `GenerateContentResponse` chunks onto [`ModelEvent`].
//!
//! Each SSE frame is one whole `GenerateContentResponse`:
//!
//! ```json
//! {"candidates":[{"content":{"role":"model","parts":[{"text":"Hel"}]}}],
//!  "usageMetadata":{"promptTokenCount":9,"candidatesTokenCount":1},
//!  "responseId":"abc"}
//! ```
//!
//! # What the mapper holds on to
//!
//! - **Usage is cumulative**, repeated on every chunk. The kernel sums
//!   [`ModelEvent::Usage`], so only the last one is emitted, once, at the end.
//! - **`thoughtSignature`** on any part, remembered in the [`SignatureMemo`] —
//!   for a call, under its [`CallId`]; for prose and thoughts, under the whole
//!   text of the pass, which is how the kernel keeps them.
//! - **The finish reason**, so `Done` comes after the usage and after every
//!   call is closed.
//!
//! # What it refuses to guess
//!
//! A finish reason this build does not know, or one that says the model broke
//! (`MALFORMED_FUNCTION_CALL`, `OTHER`, …), is an error, not `EndTurn`; and a
//! stream that ends with no finish reason at all is one too. "The turn ended
//! normally" is exactly the lie that hides a truncation.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use orrery_openai_wire::sse::SseEvent;
use orrery_proto::{CallId, Usage};
use orrery_provider::{ModelEvent, ProviderError, StopReason};
use serde_json::Value;

use crate::memo::{CallMemo, SignatureMemo, valid_signature};

/// Minted ids for calls Gemini sent without one (or with a duplicate): unique
/// across every response this process reads.
static MINTED: AtomicU64 = AtomicU64::new(0);

/// One `finishReason` onto [`StopReason`].
///
/// # Errors
///
/// [`ProviderError::BadRequest`] for a reason that means the response is not
/// usable (`MALFORMED_FUNCTION_CALL`, `OTHER`, …) or one this build has never
/// heard of.
pub fn stop_reason(raw: &str) -> Result<StopReason, ProviderError> {
    Ok(match raw {
        "STOP" => StopReason::EndTurn,
        "MAX_TOKENS" => StopReason::MaxTokens,
        "SAFETY"
        | "RECITATION"
        | "BLOCKLIST"
        | "PROHIBITED_CONTENT"
        | "SPII"
        | "IMAGE_SAFETY"
        | "IMAGE_PROHIBITED_CONTENT"
        | "IMAGE_RECITATION" => StopReason::Refusal,
        "MALFORMED_FUNCTION_CALL"
        | "UNEXPECTED_TOOL_CALL"
        | "TOO_MANY_TOOL_CALLS"
        | "LANGUAGE"
        | "OTHER"
        | "NO_IMAGE"
        | "IMAGE_OTHER"
        | "FINISH_REASON_UNSPECIFIED" => {
            return Err(ProviderError::BadRequest(format!(
                "Gemini stopped with `{raw}`: the response is not usable"
            )));
        }
        other => {
            return Err(ProviderError::BadRequest(format!(
                "unknown finishReason `{other}`: this build cannot say how the turn ended"
            )));
        }
    })
}

/// `usageMetadata` onto [`Usage`].
///
/// `input_tokens` is `promptTokenCount`, which already includes
/// `cachedContentTokenCount` — the [`Usage`] contract is that cache hits are
/// counted in the input, and reported again in `cache_hits`. Output is the
/// visible tokens plus `thoughtsTokenCount`: thinking is billed as output.
#[must_use]
pub fn usage(meta: &Value) -> Usage {
    let n = |k: &str| meta.get(k).and_then(Value::as_u64).unwrap_or(0);
    Usage {
        input_tokens: n("promptTokenCount") + n("toolUsePromptTokenCount"),
        output_tokens: n("candidatesTokenCount") + n("thoughtsTokenCount"),
        cache_hits: n("cachedContentTokenCount"),
        micro_usd: None,
    }
}

/// Turns Gemini response chunks into provider-neutral events.
#[derive(Debug)]
pub struct EventMapper {
    model: String,
    memo: Arc<SignatureMemo>,
    started: bool,
    called: bool,
    /// Wire ids already used in this response, so a duplicate gets its own.
    ids: HashSet<String>,
    thought: String,
    thought_sig: Option<String>,
    text: String,
    text_sig: Option<String>,
    usage: Option<Usage>,
    stop: Option<StopReason>,
    closed: bool,
}

impl EventMapper {
    /// A mapper for one response from `model`, remembering into `memo`.
    #[must_use]
    pub fn new(model: impl Into<String>, memo: Arc<SignatureMemo>) -> Self {
        Self {
            model: model.into(),
            memo,
            started: false,
            called: false,
            ids: HashSet::new(),
            thought: String::new(),
            thought_sig: None,
            text: String::new(),
            text_sig: None,
            usage: None,
            stop: None,
            closed: false,
        }
    }

    /// Map one frame.
    ///
    /// # Errors
    ///
    /// [`ProviderError`] when the frame carries an `error` object, when the
    /// prompt was blocked, when the finish reason is not usable, or when the
    /// frame is not JSON.
    pub fn frame(&mut self, ev: &SseEvent) -> Result<Vec<ModelEvent>, ProviderError> {
        let data = ev.data.trim();
        if data.is_empty() {
            return Ok(Vec::new());
        }
        let v: Value = serde_json::from_str(data).map_err(|e| {
            ProviderError::BadRequest(format!("a Gemini stream chunk is not JSON: {e}"))
        })?;
        // A failure after the 200 arrives as an `error` object in a chunk.
        if let Some(error) = v.get("error").filter(|e| !e.is_null()) {
            let status = error
                .get("code")
                .and_then(Value::as_u64)
                .and_then(|c| u16::try_from(c).ok())
                .unwrap_or(500);
            return Err(crate::classify(status, None, data));
        }

        let mut out = Vec::new();
        if !self.started {
            self.started = true;
            out.push(ModelEvent::Started {
                id: v
                    .get("responseId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            });
        }

        let candidate = v.get("candidates").and_then(|c| c.get(0));
        if candidate.is_none()
            && let Some(reason) = v
                .get("promptFeedback")
                .and_then(|f| f.get("blockReason"))
                .and_then(Value::as_str)
        {
            return Err(ProviderError::Refusal(format!(
                "Gemini blocked the prompt: {reason}"
            )));
        }
        if let Some(candidate) = candidate {
            let parts = candidate
                .get("content")
                .and_then(|c| c.get("parts"))
                .and_then(Value::as_array);
            for part in parts.into_iter().flatten() {
                self.part(part, &mut out);
            }
            if let Some(raw) = candidate
                .get("finishReason")
                .and_then(Value::as_str)
                .filter(|r| !r.is_empty())
            {
                self.stop = Some(stop_reason(raw)?);
            }
        }
        if let Some(meta) = v.get("usageMetadata").filter(|m| m.is_object()) {
            self.usage = Some(usage(meta));
        }
        Ok(out)
    }

    fn part(&mut self, part: &Value, out: &mut Vec<ModelEvent>) {
        let signature = part
            .get("thoughtSignature")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        if let Some(function) = part.get("functionCall") {
            let name = function
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let given = function
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty() && !self.ids.contains(*id));
            let wire_id = match given {
                Some(id) => id.to_owned(),
                None => format!("{name}_{}", MINTED.fetch_add(1, Ordering::Relaxed) + 1),
            };
            self.ids.insert(wire_id.clone());
            let args = function
                .get("args")
                .filter(|a| a.is_object())
                .map_or_else(|| "{}".to_owned(), Value::to_string);
            // Ours, not Gemini's: `CallId` is a uuid and Gemini's id is not.
            // Gemini's is remembered and put back on the way out.
            let call = CallId::new();
            self.memo.record_call(
                call,
                CallMemo {
                    model: self.model.clone(),
                    wire_id: Some(wire_id),
                    signature: signature.filter(|s| valid_signature(s)),
                },
            );
            self.called = true;
            out.push(ModelEvent::ToolUseStart { call, name });
            out.push(ModelEvent::ToolUseDelta {
                call,
                json_fragment: args,
            });
            out.push(ModelEvent::ToolUseEnd { call });
            return;
        }

        if let Some(text) = part.get("text").and_then(Value::as_str) {
            let thought = part.get("thought").and_then(Value::as_bool) == Some(true);
            let (buffer, sig) = if thought {
                (&mut self.thought, &mut self.thought_sig)
            } else {
                (&mut self.text, &mut self.text_sig)
            };
            buffer.push_str(text);
            // A later part without a signature does not clear an earlier one.
            if signature.is_some() {
                *sig = signature;
            }
            if !text.is_empty() {
                out.push(if thought {
                    ModelEvent::ThinkingDelta {
                        text: text.to_owned(),
                    }
                } else {
                    ModelEvent::TextDelta {
                        text: text.to_owned(),
                    }
                });
            }
            return;
        }

        // A signature on a part with nothing else in it belongs to the prose.
        if signature.is_some() {
            self.text_sig = signature;
        }
    }

    /// What is left when the stream ends: the usage, then `Done`.
    ///
    /// Idempotent: a second call yields nothing.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] when the stream ended without a finish
    /// reason — a cut connection is not a finished turn.
    pub fn close(&mut self) -> Result<Vec<ModelEvent>, ProviderError> {
        if self.closed {
            return Ok(Vec::new());
        }
        self.closed = true;
        if let Some(sig) = &self.thought_sig {
            self.memo.record_text(true, &self.thought, &self.model, sig);
        }
        if let Some(sig) = &self.text_sig {
            self.memo.record_text(false, &self.text, &self.model, sig);
        }
        let Some(stop) = self.stop else {
            return Err(ProviderError::BadRequest(
                "Gemini's stream ended without a finish reason".to_owned(),
            ));
        };
        let mut out = Vec::new();
        if let Some(usage) = self.usage.take() {
            out.push(ModelEvent::Usage { usage });
        }
        // Gemini says STOP after a function call; the kernel needs to know a
        // tool is waiting.
        let stop = if self.called && stop == StopReason::EndTurn {
            StopReason::ToolUse
        } else {
            stop
        };
        out.push(ModelEvent::Done { stop });
        Ok(out)
    }
}
