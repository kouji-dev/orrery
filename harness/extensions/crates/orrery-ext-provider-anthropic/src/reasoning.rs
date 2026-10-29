//! Signed thinking, kept by the provider so it can be sent back.
//!
//! Anthropic requires a thinking block to come back **with its signature**
//! (and a `redacted_thinking` block with its opaque `data`), unchanged, in the
//! next request of a tool loop. The provider-neutral transcript carries only
//! the thinking text, so the signed blocks are remembered here, keyed by the
//! assistant turn they belong to, and put back when that turn is sent again.
//!
//! The key (the *anchor*) is what the kernel's assistant message is sure to
//! contain: its first tool call id, else its text, else its thinking text.
//! A turn nobody remembers (a resumed session, another process) is sent
//! without thinking, which the API accepts for every turn but the one in
//! flight.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

use orrery_proto::ContentBlock;
use parking_lot::Mutex;
use serde_json::{Value, json};

/// How many turns are remembered. A tool loop needs the last one; a little
/// history covers a retried pass.
const CAPACITY: usize = 256;

/// One reasoning block, as the wire wants it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reasoning {
    /// `thinking`, with its signature.
    Thinking {
        /// The reasoning text.
        text: String,
        /// The signature `signature_delta` carried.
        signature: String,
    },
    /// `redacted_thinking`, opaque.
    Redacted {
        /// The encrypted payload.
        data: String,
    },
}

impl Reasoning {
    /// The request block.
    #[must_use]
    pub fn to_wire(&self) -> Value {
        match self {
            Self::Thinking { text, signature } => {
                json!({ "type": "thinking", "thinking": text, "signature": signature })
            }
            Self::Redacted { data } => json!({ "type": "redacted_thinking", "data": data }),
        }
    }
}

/// The anchor of a response, from what the response streamed.
#[must_use]
pub fn anchor(first_call: Option<&str>, text: &str, thinking: &str) -> Option<String> {
    if let Some(call) = first_call {
        return Some(format!("call:{call}"));
    }
    if !text.is_empty() {
        return Some(format!("text:{}", digest(text)));
    }
    if !thinking.is_empty() {
        return Some(format!("thinking:{}", digest(thinking)));
    }
    None
}

/// The anchor of an assistant message in the transcript.
#[must_use]
pub fn anchor_of(content: &[ContentBlock]) -> Option<String> {
    let mut text = String::new();
    let mut thinking = String::new();
    for block in content {
        match block {
            ContentBlock::ToolUse { call, .. } => {
                return anchor(Some(&call.to_string()), "", "");
            }
            ContentBlock::Text { text: t } => text.push_str(t),
            ContentBlock::Thinking { text: t } => thinking.push_str(t),
            _ => {}
        }
    }
    anchor(None, &text, &thinking)
}

fn digest(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}-{}", h.finish(), s.len())
}

/// Anchors to their reasoning, and the order they arrived in (for eviction).
type Remembered = (HashMap<String, Vec<Reasoning>>, VecDeque<String>);

/// The remembered turns.
#[derive(Debug, Default)]
pub struct ReasoningMemory {
    inner: Mutex<Remembered>,
}

impl ReasoningMemory {
    /// Nothing remembered.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Remember a turn's reasoning under its anchor.
    pub fn remember(&self, anchor: String, blocks: Vec<Reasoning>) {
        if blocks.is_empty() {
            return;
        }
        let mut guard = self.inner.lock();
        let (map, order) = &mut *guard;
        if map.insert(anchor.clone(), blocks).is_none() {
            order.push_back(anchor);
        }
        while order.len() > CAPACITY {
            if let Some(old) = order.pop_front() {
                map.remove(&old);
            }
        }
    }

    /// A turn's reasoning, when it is remembered.
    #[must_use]
    pub fn recall(&self, anchor: &str) -> Option<Vec<Reasoning>> {
        self.inner.lock().0.get(anchor).cloned()
    }
}
