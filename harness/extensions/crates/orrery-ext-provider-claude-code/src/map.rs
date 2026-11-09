//! Claude Code's `stream_event`s onto [`ModelEvent`], and its errors onto
//! [`ProviderError`]. No retries: the kernel decides.

use std::collections::HashMap;

use orrery_proto::{CallId, Usage};
use orrery_provider::{ModelEvent, ProviderError, StopReason};
use serde_json::Value;

use crate::history::ToolMap;

/// The usage in a frame. Cache creation and reads are billed as input, and the
/// Messages API reports them apart from `input_tokens`.
fn usage(v: &Value) -> Option<Usage> {
    v.as_object()?;
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    Some(Usage {
        input_tokens: n("input_tokens")
            + n("cache_read_input_tokens")
            + n("cache_creation_input_tokens"),
        output_tokens: n("output_tokens"),
        cache_hits: n("cache_read_input_tokens"),
        micro_usd: None,
    })
}

/// One response's frames into events.
#[derive(Debug, Default)]
pub struct Mapper {
    tools: HashMap<u64, CallId>,
    /// Its text so far.
    pub text: String,
    /// Its tool calls, in order: Orrery's id and `claude`'s.
    pub calls: Vec<(CallId, String)>,
    /// How it ended, once `message_delta` said.
    pub stop: Option<StopReason>,
    /// `message_stop` has arrived.
    pub stopped: bool,
    /// What has been passed on so far: the API's usage is a running total.
    reported: Usage,
}

impl Mapper {
    /// Map one `stream_event`'s `event`.
    ///
    /// # Errors
    ///
    /// What this build cannot read, in words.
    pub fn event(&mut self, ev: &Value, map: &ToolMap) -> Result<Vec<ModelEvent>, String> {
        Ok(match ev["type"].as_str().unwrap_or("<missing>") {
            "ping" => Vec::new(),
            "message_start" => {
                let mut out = vec![ModelEvent::Started {
                    id: ev["message"]["id"].as_str().unwrap_or_default().to_owned(),
                }];
                out.extend(
                    usage(&ev["message"]["usage"]).map(|total| ModelEvent::Usage {
                        usage: self.fresh(total),
                    }),
                );
                out
            }
            "content_block_start" => self.start(ev, map)?,
            "content_block_delta" => self.delta(ev)?,
            "content_block_stop" => ev["index"]
                .as_u64()
                .and_then(|i| self.tools.remove(&i))
                .map(|call| ModelEvent::ToolUseEnd { call })
                .into_iter()
                .collect(),
            "message_delta" => {
                if let Some(raw) = ev["delta"]["stop_reason"].as_str() {
                    self.stop = Some(stop_reason(raw)?);
                }
                usage(&ev["usage"])
                    .map(|total| ModelEvent::Usage {
                        usage: self.fresh(total),
                    })
                    .into_iter()
                    .collect()
            }
            "message_stop" => {
                self.stopped = true;
                Vec::new()
            }
            other => return Err(format!("a stream event of type `{other}`")),
        })
    }

    /// Only what is new since the last report, as Anthropic's own mapper: a
    /// `message_delta` repeats the input `message_start` gave, and the kernel
    /// adds every report up.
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

    fn start(&mut self, ev: &Value, map: &ToolMap) -> Result<Vec<ModelEvent>, String> {
        let block = &ev["content_block"];
        match block["type"].as_str() {
            Some("text" | "thinking" | "redacted_thinking") => Ok(Vec::new()),
            Some("tool_use") => {
                let index = ev["index"].as_u64().ok_or("a tool block with no index")?;
                let call = CallId::new();
                self.tools.insert(index, call);
                self.calls
                    .push((call, block["id"].as_str().unwrap_or_default().to_owned()));
                Ok(vec![ModelEvent::ToolUseStart {
                    call,
                    name: map.original(block["name"].as_str().unwrap_or_default()),
                }])
            }
            other => Err(format!(
                "a content block of type `{}`",
                other.unwrap_or("<missing>")
            )),
        }
    }

    fn delta(&mut self, ev: &Value) -> Result<Vec<ModelEvent>, String> {
        let delta = &ev["delta"];
        let text = |k: &str| delta[k].as_str().unwrap_or_default().to_owned();
        Ok(match delta["type"].as_str() {
            Some("text_delta") => {
                let t = text("text");
                self.text.push_str(&t);
                vec![ModelEvent::TextDelta { text: t }]
            }
            Some("thinking_delta") => vec![ModelEvent::ThinkingDelta {
                text: text("thinking"),
            }],
            // Thinking's signature is `claude`'s to keep, in the live process.
            Some("signature_delta") => Vec::new(),
            Some("input_json_delta") => {
                let call = ev["index"]
                    .as_u64()
                    .and_then(|i| self.tools.get(&i).copied())
                    .ok_or("input_json_delta for a block that is not a tool")?;
                vec![ModelEvent::ToolUseDelta {
                    call,
                    json_fragment: text("partial_json"),
                }]
            }
            other => {
                return Err(format!(
                    "a delta of type `{}`",
                    other.unwrap_or("<missing>")
                ));
            }
        })
    }
}

fn stop_reason(raw: &str) -> Result<StopReason, String> {
    Ok(match raw {
        "end_turn" => StopReason::EndTurn,
        "tool_use" => StopReason::ToolUse,
        "max_tokens" => StopReason::MaxTokens,
        "stop_sequence" => StopReason::StopSequence,
        "refusal" => StopReason::Refusal,
        other => return Err(format!("a stop reason `{other}`")),
    })
}

/// A failed `result` frame: `api_error_status` and its words.
#[must_use]
pub fn classify(result: &Value) -> ProviderError {
    let text = result["result"].as_str().unwrap_or_default();
    match result["api_error_status"].as_u64() {
        Some(429) => ProviderError::RateLimited {
            retry_after_ms: None,
        },
        Some(401 | 403) => ProviderError::Auth(format!(
            "Claude Code's login was refused ({text}). Run `claude auth login`, then send your message again."
        )),
        Some(404) => ProviderError::NoSuchModel(text.to_owned()),
        Some(status @ 500..=599) => ProviderError::ServerError {
            status: u16::try_from(status).unwrap_or(500),
        },
        _ if text.to_ascii_lowercase().contains("too long") => {
            let numbers: Vec<u64> = text
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|s| s.parse().ok())
                .collect();
            let (tokens, max) = match numbers.as_slice() {
                [tokens, max, ..] => (*tokens, *max),
                _ => (0, 0),
            };
            ProviderError::ContextTooLong { tokens, max }
        }
        _ => ProviderError::BadRequest(format!("Claude Code said: {text}")),
    }
}

/// What the usage-credit guard says (decision 0114 §7).
pub const CREDITS: &str = "Stopped: that response drew on usage credits, not your plan's limits. To let Claude Code use them, set this and send your message again: orrery config set providers.claude-code.allowUsageCredits true";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `message_delta` repeats the input `message_start` reported: the input
    /// is counted once, or a context fills at half its size.
    #[test]
    fn input_is_counted_once() {
        let map = ToolMap::new(&[]);
        let mut m = Mapper::default();
        let mut total = (0, 0);
        for ev in [
            json!({"type":"message_start","message":{"id":"m","usage":{"input_tokens":100,"cache_read_input_tokens":50,"output_tokens":1}}}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"input_tokens":100,"cache_read_input_tokens":50,"output_tokens":9}}),
        ] {
            for e in m.event(&ev, &map).unwrap() {
                if let ModelEvent::Usage { usage } = e {
                    total.0 += usage.input_tokens;
                    total.1 += usage.output_tokens;
                }
            }
        }
        assert_eq!(total, (150, 9));
    }

    #[test]
    fn a_tool_block_goes_start_delta_end_with_its_own_name_back() {
        let map = ToolMap::new(&[orrery_proto::ToolDescriptor {
            name: "builtin.read".to_owned(),
            description: String::new(),
            input_schema: json!({}),
            atomic: false,
        }]);
        let mut m = Mapper::default();
        let start = m
            .event(
                &json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"toolu_1","name":"mcp__orrery__builtin_read","input":{}}}),
                &map,
            )
            .unwrap();
        let [ModelEvent::ToolUseStart { call, name }] = start.as_slice() else {
            panic!("{start:?}");
        };
        assert_eq!(name, "builtin.read");
        assert_eq!(m.calls[0].1, "toolu_1");
        let delta = m
            .event(
                &json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{}"}}),
                &map,
            )
            .unwrap();
        assert!(matches!(&delta[0], ModelEvent::ToolUseDelta { call: c, .. } if c == call));
        let end = m
            .event(&json!({"type":"content_block_stop","index":2}), &map)
            .unwrap();
        assert!(matches!(&end[0], ModelEvent::ToolUseEnd { call: c } if c == call));
    }

    #[test]
    fn what_it_cannot_read_it_says() {
        let mut m = Mapper::default();
        let map = ToolMap::default();
        assert!(
            m.event(&json!({"type":"new_thing"}), &map)
                .unwrap_err()
                .contains("new_thing")
        );
        assert!(
            m.event(
                &json!({"type":"message_delta","delta":{"stop_reason":"odd"}}),
                &map
            )
            .unwrap_err()
            .contains("odd")
        );
    }

    #[test]
    fn statuses_classify() {
        let of = |s: u64| classify(&json!({"is_error":true,"api_error_status":s,"result":"x"}));
        assert!(matches!(of(429), ProviderError::RateLimited { .. }));
        assert!(matches!(
            of(529),
            ProviderError::ServerError { status: 529 }
        ));
        assert!(matches!(of(401), ProviderError::Auth(_)));
        assert!(of(401).to_string().contains("claude auth login"));
        let long = classify(
            &json!({"is_error":true,"api_error_status":400,"result":"prompt is too long: 300 tokens > 200 maximum"}),
        );
        assert_eq!(
            long,
            ProviderError::ContextTooLong {
                tokens: 300,
                max: 200
            }
        );
    }
}
