//! Responses API stream events onto [`ModelEvent`].
//!
//! Every frame names itself in its JSON `type` (and in the SSE `event:` line,
//! which says the same). The ones that matter:
//!
//! | event | becomes |
//! |---|---|
//! | `response.created` | [`ModelEvent::Started`] |
//! | `response.output_text.delta`, `response.refusal.delta` | [`ModelEvent::TextDelta`] |
//! | `response.reasoning_summary_text.delta`, `response.reasoning_text.delta` | [`ModelEvent::ThinkingDelta`] |
//! | `response.output_item.added` (a `function_call`) | [`ModelEvent::ToolUseStart`] |
//! | `response.function_call_arguments.delta` / `.done` | [`ModelEvent::ToolUseDelta`] |
//! | `response.output_item.done` (a `function_call`) | [`ModelEvent::ToolUseEnd`] |
//! | `response.completed` / `.incomplete` | [`ModelEvent::Usage`], then [`ModelEvent::Done`] |
//! | `response.failed`, `error` | a classified [`ProviderError`] |
//!
//! Every other event (`content_part.added`, `output_text.done`, …) repeats
//! what the deltas already said and is ignored.
//!
//! # What it remembers
//!
//! Each finished output item is kept, and when the response completes they go
//! to [`Replay`] so the next request can send the reasoning back.
//!
//! # Usage
//!
//! `input_tokens` on this wire already includes the cached ones, which is what
//! [`Usage::input_tokens`] means too, so it is passed through and
//! `input_tokens_details.cached_tokens` becomes [`Usage::cache_hits`].
//! `output_tokens` already includes `output_tokens_details.reasoning_tokens`;
//! [`Usage`] has no separate field for them, and they are billed as output, so
//! they stay counted there.

use std::collections::BTreeMap;
use std::sync::Arc;

use orrery_openai_wire::classify_wire_error;
use orrery_openai_wire::sse::SseEvent;
use orrery_proto::{CallId, Usage};
use orrery_provider::{ModelEvent, ProviderError, StopReason};
use serde_json::Value;

use crate::replay::{Recorded, Replay};

#[derive(Debug)]
struct OpenCall {
    call: CallId,
    /// The arguments streamed so far, so `.done` can send only what is missing.
    args: String,
    closed: bool,
}

/// Turns Responses API events into provider-neutral events.
#[derive(Debug)]
pub struct EventMapper {
    model: String,
    replay: Arc<Replay>,
    /// `output_index` → the call minted for it.
    calls: BTreeMap<u64, OpenCall>,
    first_call: Option<CallId>,
    /// Every piece of prose emitted, which is what the transcript will hold
    /// and therefore what [`Replay`] finds the response by.
    text: String,
    saw_output_text: bool,
    saw_refusal: bool,
    /// Finished output items, by `output_index`.
    items: BTreeMap<u64, Value>,
    started: bool,
    finished: bool,
}

impl EventMapper {
    /// A mapper for one response to a request for `model`.
    #[must_use]
    pub fn new(model: impl Into<String>, replay: Arc<Replay>) -> Self {
        Self {
            model: model.into(),
            replay,
            calls: BTreeMap::new(),
            first_call: None,
            text: String::new(),
            saw_output_text: false,
            saw_refusal: false,
            items: BTreeMap::new(),
            started: false,
            finished: false,
        }
    }

    /// Whether a terminal event (`response.completed` or `.incomplete`) has
    /// been seen. A stream that ends without one was cut off.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Map one frame.
    ///
    /// # Errors
    ///
    /// [`ProviderError`] for `response.failed` and `error` events, classified;
    /// for an incomplete response whose reason this build cannot name; and for
    /// a frame that is not the JSON its type promises.
    pub fn frame(&mut self, ev: &SseEvent) -> Result<Vec<ModelEvent>, ProviderError> {
        let data = ev.data.trim();
        if data.is_empty() || data == "[DONE]" {
            return Ok(Vec::new());
        }
        let v: Value = serde_json::from_str(data).map_err(|e| {
            ProviderError::BadRequest(format!("a Responses API event is not JSON: {e}"))
        })?;
        let kind = v["type"].as_str().unwrap_or(ev.name.as_str()).to_owned();

        let mut out = Vec::new();
        if !self.started && kind.starts_with("response.") {
            self.started = true;
            out.push(ModelEvent::Started {
                id: v["response"]["id"].as_str().unwrap_or_default().to_owned(),
            });
        }

        match kind.as_str() {
            "response.output_item.added" => {
                let item = &v["item"];
                if item["type"] == "function_call" {
                    self.open_call(index(&v), item, &mut out)?;
                }
            }
            "response.output_text.delta" => {
                self.saw_output_text = true;
                self.text_delta(&v, &mut out);
            }
            "response.refusal.delta" => {
                self.saw_refusal = true;
                self.text_delta(&v, &mut out);
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                if let Some(text) = v["delta"].as_str().filter(|t| !t.is_empty()) {
                    out.push(ModelEvent::ThinkingDelta {
                        text: text.to_owned(),
                    });
                }
            }
            // A summary comes in parts; a blank line between them keeps two
            // paragraphs from running into one.
            "response.reasoning_summary_part.added"
                if v["summary_index"].as_u64().unwrap_or(0) > 0 =>
            {
                out.push(ModelEvent::ThinkingDelta {
                    text: "\n\n".to_owned(),
                });
            }
            "response.function_call_arguments.delta" => {
                let delta = v["delta"].as_str().unwrap_or_default();
                let open = self.call_at(index(&v))?;
                if !delta.is_empty() {
                    open.args.push_str(delta);
                    out.push(ModelEvent::ToolUseDelta {
                        call: open.call,
                        json_fragment: delta.to_owned(),
                    });
                }
            }
            "response.function_call_arguments.done" => {
                let full = v["arguments"].as_str().unwrap_or_default();
                let open = self.call_at(index(&v))?;
                catch_up(open, full, &mut out);
            }
            "response.output_item.done" => {
                let i = index(&v);
                let item = v["item"].clone();
                if item["type"] == "function_call" {
                    if !self.calls.contains_key(&i) {
                        self.open_call(i, &item, &mut out)?;
                    }
                    let open = self.call_at(i)?;
                    catch_up(
                        open,
                        item["arguments"].as_str().unwrap_or_default(),
                        &mut out,
                    );
                    if !open.closed {
                        open.closed = true;
                        out.push(ModelEvent::ToolUseEnd { call: open.call });
                    }
                }
                self.items.insert(i, item);
            }
            "response.completed" => {
                let stop = if self.first_call.is_some() {
                    StopReason::ToolUse
                } else if self.saw_refusal && !self.saw_output_text {
                    StopReason::Refusal
                } else {
                    StopReason::EndTurn
                };
                self.finish(&v["response"], Ok(stop), &mut out)?;
            }
            "response.incomplete" => {
                let reason = v["response"]["incomplete_details"]["reason"]
                    .as_str()
                    .unwrap_or("unknown")
                    .to_owned();
                let stop = match reason.as_str() {
                    "max_output_tokens" => Ok(StopReason::MaxTokens),
                    "content_filter" => Ok(StopReason::Refusal),
                    // "The turn ended normally" is exactly the lie that hides
                    // a truncation, so an unknown reason is an error.
                    other => Err(ProviderError::BadRequest(format!(
                        "the response ended incomplete: {other}"
                    ))),
                };
                self.finish(&v["response"], stop, &mut out)?;
            }
            "response.failed" => {
                let error = &v["response"]["error"];
                return Err(wire_error(error));
            }
            "error" => {
                // `{type: "error", code, message}`, or the same nested under
                // `error` on some gateways.
                let error = if v["error"].is_object() {
                    &v["error"]
                } else {
                    &v
                };
                return Err(wire_error(error));
            }
            _ => {}
        }
        Ok(out)
    }

    /// Close any call the server left open. Called when the byte stream ends,
    /// so a consumer never holds a call with no end.
    pub fn close(&mut self) -> Vec<ModelEvent> {
        let mut out = Vec::new();
        for open in self.calls.values_mut() {
            if !open.closed {
                open.closed = true;
                out.push(ModelEvent::ToolUseEnd { call: open.call });
            }
        }
        out
    }

    fn text_delta(&mut self, v: &Value, out: &mut Vec<ModelEvent>) {
        if let Some(text) = v["delta"].as_str().filter(|t| !t.is_empty()) {
            self.text.push_str(text);
            out.push(ModelEvent::TextDelta {
                text: text.to_owned(),
            });
        }
    }

    fn open_call(
        &mut self,
        i: u64,
        item: &Value,
        out: &mut Vec<ModelEvent>,
    ) -> Result<(), ProviderError> {
        let Some(name) = item["name"].as_str() else {
            return Err(ProviderError::BadRequest(format!(
                "function call at output {i} has no name"
            )));
        };
        // The server's `call_…` is not a uuid and `CallId` is. Mint one, and
        // remember which server id it stands for so the call and its result
        // go back out under the id the server gave.
        let call = CallId::new();
        if let Some(wire) = item["call_id"].as_str() {
            self.replay.bind_call(call, wire);
        }
        self.first_call.get_or_insert(call);
        out.push(ModelEvent::ToolUseStart {
            call,
            name: name.to_owned(),
        });
        let mut open = OpenCall {
            call,
            args: String::new(),
            closed: false,
        };
        catch_up(
            &mut open,
            item["arguments"].as_str().unwrap_or_default(),
            out,
        );
        self.calls.insert(i, open);
        Ok(())
    }

    fn call_at(&mut self, i: u64) -> Result<&mut OpenCall, ProviderError> {
        self.calls.get_mut(&i).ok_or_else(|| {
            ProviderError::BadRequest(format!(
                "function call arguments for output {i}, which was never opened"
            ))
        })
    }

    fn finish(
        &mut self,
        response: &Value,
        stop: Result<StopReason, ProviderError>,
        out: &mut Vec<ModelEvent>,
    ) -> Result<(), ProviderError> {
        self.finished = true;
        // Some gateways leave `encrypted_content` off `output_item.done` and
        // put it only on the terminal response; take it from there.
        if let Some(output) = response["output"].as_array() {
            for (i, item) in output.iter().enumerate() {
                let i = i as u64;
                match self.items.get_mut(&i) {
                    Some(kept) => {
                        if kept["encrypted_content"].is_null()
                            && item["encrypted_content"].is_string()
                        {
                            kept["encrypted_content"] = item["encrypted_content"].clone();
                        }
                    }
                    None => {
                        self.items.insert(i, item.clone());
                    }
                }
            }
        }
        out.extend(self.close());
        if let Some(usage) = usage(&response["usage"]) {
            out.push(ModelEvent::Usage { usage });
        }
        self.replay.record(
            self.first_call,
            &self.text,
            Recorded {
                model: self.model.clone(),
                items: self
                    .items
                    .values()
                    .filter(|i| {
                        matches!(
                            i["type"].as_str(),
                            Some("reasoning" | "message" | "function_call")
                        )
                    })
                    .cloned()
                    .collect(),
            },
        );
        out.push(ModelEvent::Done { stop: stop? });
        Ok(())
    }
}

fn index(v: &Value) -> u64 {
    v["output_index"].as_u64().unwrap_or(0)
}

/// Send whatever part of `full` the stream has not already delivered.
fn catch_up(open: &mut OpenCall, full: &str, out: &mut Vec<ModelEvent>) {
    if let Some(rest) = full.strip_prefix(open.args.as_str())
        && !rest.is_empty()
    {
        open.args.push_str(rest);
        out.push(ModelEvent::ToolUseDelta {
            call: open.call,
            json_fragment: rest.to_owned(),
        });
    }
}

/// `{code, message}` from a failed response or an `error` event.
fn wire_error(error: &Value) -> ProviderError {
    let code = error["code"]
        .as_str()
        .or_else(|| error["type"].as_str())
        .unwrap_or_default();
    let message = error["message"].as_str().unwrap_or_default();
    crate::classify_code(code, message).unwrap_or_else(|| classify_wire_error(code, code, message))
}

/// The terminal `usage` object.
#[must_use]
pub fn usage(v: &Value) -> Option<Usage> {
    if !v.is_object() {
        return None;
    }
    Some(Usage {
        // Already includes the cached tokens, as `Usage::input_tokens` does.
        input_tokens: v["input_tokens"].as_u64().unwrap_or(0),
        // Already includes `output_tokens_details.reasoning_tokens`.
        output_tokens: v["output_tokens"].as_u64().unwrap_or(0),
        cache_hits: v["input_tokens_details"]["cached_tokens"]
            .as_u64()
            .unwrap_or(0),
        micro_usd: None,
    })
}
