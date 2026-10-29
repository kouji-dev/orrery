//! What the transcript cannot hold and the next request needs.
//!
//! With `store: false` OpenAI keeps nothing between requests, so reasoning
//! only carries over if the client sends it back: each `reasoning` output item,
//! with its `encrypted_content`, replayed verbatim before the items it preceded.
//! The item ids (`rs_…`, `msg_…`, `fc_…`) and the server's `call_…` ids go back
//! with them.
//!
//! None of that fits a [`ContentBlock`](orrery_proto::ContentBlock): a
//! `Thinking` block is text, and a [`CallId`] is a uuid. So this provider keeps
//! it beside the transcript, in memory, keyed by what the transcript *does*
//! hold:
//!
//! - a tool call is keyed by the [`CallId`] this crate minted for it, which is
//!   the id the kernel writes into the `ToolUse` and `ToolResult` blocks;
//! - a response is keyed by its first call, or — a response with no call — by
//!   the text it streamed.
//!
//! What it cannot find, it does without: a transcript from another provider,
//! from before a restart, or for another model replays as plain messages and
//! calls, with ids minted from the [`CallId`]. The model loses its earlier
//! reasoning; the request is still valid. That is the whole contract.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};

use orrery_proto::CallId;
use parking_lot::Mutex;
use serde_json::Value;

/// How many responses are remembered before the oldest is forgotten.
///
/// A bound rather than a leak: a long session's early reasoning is the least
/// useful and the most likely to have been compacted away already.
pub const CAPACITY: usize = 512;

/// One response, as it went out, for replay.
#[derive(Clone, Debug, PartialEq)]
pub struct Recorded {
    /// The model that produced it. Encrypted reasoning is only accepted back
    /// by the model that wrote it.
    pub model: String,
    /// The `response.output` items in order: `reasoning`, `message` and
    /// `function_call`, as the server sent them.
    pub items: Vec<Value>,
}

/// Where a response is found again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Anchor {
    Call(CallId),
    Text(u64),
}

#[derive(Debug, Default)]
struct Inner {
    /// `CallId` → the server's `call_…`.
    wire_ids: HashMap<CallId, String>,
    responses: HashMap<Anchor, Recorded>,
    /// Insertion order, for eviction.
    order: VecDeque<Anchor>,
}

/// The memory one provider instance keeps across its requests.
#[derive(Debug, Default)]
pub struct Replay {
    inner: Mutex<Inner>,
}

impl Replay {
    /// Nothing remembered.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Remember which server id a minted [`CallId`] stands for.
    pub fn bind_call(&self, call: CallId, wire_id: impl Into<String>) {
        self.inner.lock().wire_ids.insert(call, wire_id.into());
    }

    /// The id a call goes back out under.
    ///
    /// The server's own `call_…` when this instance minted the call; otherwise
    /// one made from the [`CallId`] — `call_` and 32 hex digits, inside the
    /// 64-character, `[A-Za-z0-9_-]` shape the API accepts, and the same for
    /// the call and its result so the two still pair.
    #[must_use]
    pub fn wire_id(&self, call: CallId) -> String {
        self.inner
            .lock()
            .wire_ids
            .get(&call)
            .cloned()
            .unwrap_or_else(|| foreign_id(call))
    }

    /// Remember a finished response.
    ///
    /// `first_call` is the first tool call it made, if any; `text` is every
    /// piece of prose it streamed, concatenated. A response with neither (an
    /// empty one) is not worth finding again and is dropped.
    pub fn record(&self, first_call: Option<CallId>, text: &str, recorded: Recorded) {
        let anchor = match first_call {
            Some(call) => Anchor::Call(call),
            None if !text.is_empty() => Anchor::Text(hash(text)),
            None => return,
        };
        let mut inner = self.inner.lock();
        if inner.responses.insert(anchor, recorded).is_none() {
            inner.order.push_back(anchor);
        }
        while inner.order.len() > CAPACITY {
            if let Some(old) = inner.order.pop_front() {
                inner.responses.remove(&old);
            }
        }
    }

    /// The response an assistant message came from, if this instance saw it.
    #[must_use]
    pub fn find(&self, first_call: Option<CallId>, text: &str) -> Option<Recorded> {
        let anchor = match first_call {
            Some(call) => Anchor::Call(call),
            None if !text.is_empty() => Anchor::Text(hash(text)),
            None => return None,
        };
        self.inner.lock().responses.get(&anchor).cloned()
    }
}

/// An id for a call this instance did not mint.
#[must_use]
pub fn foreign_id(call: CallId) -> String {
    format!("call_{}", call.as_uuid().simple())
}

fn hash(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use orrery_proto::CallId;
    use serde_json::json;

    use super::{CAPACITY, Recorded, Replay, foreign_id};

    fn rec(n: usize) -> Recorded {
        Recorded {
            model: "m".to_owned(),
            items: vec![json!({ "n": n })],
        }
    }

    #[test]
    fn a_foreign_call_gets_a_safe_stable_id() {
        let call = CallId::new();
        let id = foreign_id(call);
        assert!(id.len() <= 64, "{id}");
        assert!(
            id.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "{id}"
        );
        assert_eq!(Replay::new().wire_id(call), id);
    }

    #[test]
    fn a_minted_call_goes_back_under_the_servers_id() {
        let replay = Replay::new();
        let call = CallId::new();
        replay.bind_call(call, "call_abc");
        assert_eq!(replay.wire_id(call), "call_abc");
    }

    #[test]
    fn responses_are_found_by_call_or_by_text_and_the_oldest_is_forgotten() {
        let replay = Replay::new();
        let call = CallId::new();
        replay.record(Some(call), "ignored", rec(0));
        replay.record(None, "hello", rec(1));
        replay.record(None, "", rec(2));
        assert_eq!(replay.find(Some(call), ""), Some(rec(0)));
        assert_eq!(replay.find(None, "hello"), Some(rec(1)));
        assert_eq!(replay.find(None, ""), None);

        for n in 0..CAPACITY {
            replay.record(None, &format!("t{n}"), rec(n));
        }
        assert_eq!(replay.find(Some(call), ""), None, "evicted");
        assert!(replay.find(None, &format!("t{}", CAPACITY - 1)).is_some());
    }
}
