//! Token counting, and how honest it is about itself.

use orrery_proto::{ContentBlock, Message};

/// Counts tokens for one provider family.
pub trait TokenCounter: Send + Sync {
    /// The whole conversation, including whatever per-message framing the
    /// provider adds.
    fn count_messages(&self, messages: &[Message]) -> u64;
    /// One run of text.
    fn count_text(&self, text: &str) -> u64;
    /// True when this is a real tokenizer rather than an estimate.
    ///
    /// Compaction keeps a bigger safety margin when false (translation #6).
    fn is_exact(&self) -> bool {
        false
    }
    /// True when `count_messages` of a slice is the sum of its messages
    /// counted one by one; eliding then subtracts instead of recounting.
    fn is_additive(&self) -> bool {
        false
    }
    /// For an additive counter, a key two counters share only when they count
    /// every message alike, so a store may keep each message's count between
    /// passes. `None`, the default, keeps nothing.
    fn cache_key(&self) -> Option<u64> {
        None
    }
}

/// Characters over four, plus a fixed per-block overhead.
///
/// Phase 1 ships this for every provider. An exact tokenizer is a large
/// dependency per provider family and the margin covers us — see the plan's
/// open question 1.
#[derive(Copy, Clone, Debug)]
pub struct HeuristicCounter {
    chars_per_token: u64,
    per_block_overhead: u64,
    per_message_overhead: u64,
}

impl Default for HeuristicCounter {
    fn default() -> Self {
        Self::new()
    }
}

impl HeuristicCounter {
    /// The default estimate: four characters a token, four tokens of framing a
    /// block, four more a message.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            chars_per_token: 4,
            per_block_overhead: 4,
            per_message_overhead: 4,
        }
    }

    /// Round up: half a token still occupies one.
    const fn chars(&self, n: u64) -> u64 {
        n.div_ceil(self.chars_per_token)
    }

    fn block(&self, block: &ContentBlock) -> u64 {
        let body = match block {
            ContentBlock::Text { text } | ContentBlock::Thinking { text } => {
                self.chars(text.len() as u64)
            }
            // Base64 is not prose; it is billed per tile, not per character.
            // A flat estimate beats a character count that is wrong by 100x.
            ContentBlock::Image { data, .. } => 1_500u64.min(self.chars(data.len() as u64)),
            ContentBlock::ToolUse { name, input, .. } => {
                self.chars(name.len() as u64) + self.chars(json_len(input))
            }
            ContentBlock::ToolResult { outcome, .. } => self.chars(outcome.model_len()),
            // `ContentBlock` is `#[non_exhaustive]`: an unknown block still
            // costs *something*, so the estimate never shrinks below reality.
            _ => 0,
        };
        body.saturating_add(self.per_block_overhead)
    }
}

/// Counts bytes written, so a length needs no `String`.
struct ByteCount(u64);

impl std::io::Write for ByteCount {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 += buf.len() as u64;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn json_len(v: &serde_json::Value) -> u64 {
    let mut n = ByteCount(0);
    serde_json::to_writer(&mut n, v).map_or(0, |()| n.0)
}

impl TokenCounter for HeuristicCounter {
    fn count_messages(&self, messages: &[Message]) -> u64 {
        messages.iter().fold(0u64, |acc, m| {
            let blocks = m
                .content
                .iter()
                .fold(0u64, |a, b| a.saturating_add(self.block(b)));
            acc.saturating_add(blocks)
                .saturating_add(self.per_message_overhead)
        })
    }

    fn count_text(&self, text: &str) -> u64 {
        self.chars(text.len() as u64)
    }

    fn is_exact(&self) -> bool {
        false
    }

    fn is_additive(&self) -> bool {
        true
    }

    /// Its three numbers, under a tag of its own: the same numbers count alike.
    fn cache_key(&self) -> Option<u64> {
        Some(
            0x4845_5552_0000_0000
                ^ (self.chars_per_token << 32)
                ^ (self.per_block_overhead << 16)
                ^ self.per_message_overhead,
        )
    }
}

#[cfg(test)]
mod tests {
    use orrery_proto::{CallId, Outcome};

    use super::*;

    /// A result counts what the model is sent, not the surface beside it. Counted
    /// whole, a 30 KB read looked like 60 KB and stopped a 20k window.
    #[test]
    fn a_tool_result_counts_what_the_model_is_sent() {
        let text = "x".repeat(30_000);
        let block = ContentBlock::ToolResult {
            call: CallId::new(),
            outcome: Outcome::Ok {
                surface: Some(orrery_proto::Surface::new(
                    orrery_proto::SurfaceKind::Text {
                        value: text.clone(),
                        style: None,
                    },
                )),
                value: Some(serde_json::json!({ "text": text })),
            },
        };
        let tokens = HeuristicCounter::new().block(&block);
        assert!((7_500..7_600).contains(&tokens), "{tokens}");
    }

    /// The byte counter gives the length `to_string` gave, escapes and non-ASCII included.
    #[test]
    fn counted_lengths_match_serialised_lengths() {
        let value = serde_json::json!({
            "path": "C:\\dir\\é.rs", "n": [1, 2.5, null, true], "q": "\"quoted\"\n\u{1F600}",
        });
        assert_eq!(
            json_len(&value),
            serde_json::to_string(&value).unwrap().len() as u64
        );
        let outcomes = [
            Outcome::Ok {
                surface: None,
                value: Some(value),
            },
            Outcome::surface(orrery_proto::Surface::new(
                orrery_proto::SurfaceKind::Text {
                    value: "line\tone\u{e9}".into(),
                    style: None,
                },
            )),
            Outcome::Failed {
                code: "io".into(),
                message: "no \"such\" file".into(),
            },
            Outcome::ok(),
        ];
        for outcome in outcomes {
            let expected = match &outcome {
                Outcome::Ok { value: Some(v), .. } => serde_json::to_string(v),
                Outcome::Ok {
                    value: None,
                    surface: Some(s),
                } => serde_json::to_string(s),
                other => serde_json::to_string(other),
            };
            assert_eq!(
                outcome.model_len(),
                expected.unwrap().len() as u64,
                "{outcome:?}"
            );
        }
    }
}
