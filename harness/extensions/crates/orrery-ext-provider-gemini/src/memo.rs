//! What Gemini said that the transcript has no field for.
//!
//! Two things come back on a response that have to go back out on the next
//! request, and [`ContentBlock`](orrery_proto::ContentBlock) carries neither:
//!
//! - **`thoughtSignature`**, an opaque base64 blob on any part. Gemini 3
//!   refuses a request whose current tool round replays a `functionCall`
//!   without the signature it was sent with; on text and thought parts it is
//!   what keeps the model's reasoning chain across turns.
//! - **the function-call `id`** Gemini minted, which Gemini 3 matches a
//!   `functionResponse` against.
//!
//! So the provider remembers them, keyed by what the transcript *does* hold:
//! the [`CallId`] minted for each call, and the text of the thinking and prose
//! of one response (the kernel concatenates each into one block per pass, and
//! the mapper records them the same way). Each entry names the model that
//! produced it, and a signature is only replayed to that same model — another
//! model's signature is a 400, not a hint.
//!
//! Bounded: the oldest entries go first once [`CAPACITY`] is reached. A
//! signature older than that is from a tool round long settled, which Gemini
//! does not validate.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

use orrery_proto::CallId;
use parking_lot::Mutex;

/// How many entries are kept before the oldest is dropped.
pub const CAPACITY: usize = 4_096;

/// What was remembered about one function call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallMemo {
    /// The model that made the call.
    pub model: String,
    /// The id Gemini gave the call, or the one minted for it when Gemini gave
    /// none (or a duplicate).
    pub wire_id: Option<String>,
    /// The `thoughtSignature` on the `functionCall` part.
    pub signature: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Call(CallId),
    /// `(thought, hash of the text)`.
    Text(bool, u64),
}

#[derive(Debug, Default)]
struct Inner {
    calls: HashMap<CallId, CallMemo>,
    /// `(thought, text hash)` to `(model, signature)`.
    texts: HashMap<(bool, u64), (String, String)>,
    order: VecDeque<Key>,
}

impl Inner {
    fn touch(&mut self, key: Key) {
        self.order.push_back(key);
        while self.order.len() > CAPACITY {
            match self.order.pop_front() {
                Some(Key::Call(id)) => {
                    self.calls.remove(&id);
                }
                Some(Key::Text(thought, hash)) => {
                    self.texts.remove(&(thought, hash));
                }
                None => break,
            }
        }
    }
}

/// The signatures and call ids one provider instance has been sent.
#[derive(Debug, Default)]
pub struct SignatureMemo {
    inner: Mutex<Inner>,
}

fn hash(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// Whether `signature` is something Gemini will accept back: base64, which
/// Google types as `bytes`. Anything else is dropped rather than replayed.
#[must_use]
pub fn valid_signature(signature: &str) -> bool {
    !signature.is_empty() && signature.len() % 4 == 0 && {
        let body = signature.trim_end_matches('=');
        signature.len() - body.len() <= 2
            && body
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
    }
}

impl SignatureMemo {
    /// Nothing remembered.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Remember one call.
    pub fn record_call(&self, call: CallId, memo: CallMemo) {
        let mut inner = self.inner.lock();
        if inner.calls.insert(call, memo).is_none() {
            inner.touch(Key::Call(call));
        }
    }

    /// What is remembered about `call`, if anything.
    #[must_use]
    pub fn call(&self, call: CallId) -> Option<CallMemo> {
        self.inner.lock().calls.get(&call).cloned()
    }

    /// Remember the signature a run of prose (`thought = false`) or reasoning
    /// (`thought = true`) ended with. An invalid signature is not remembered.
    pub fn record_text(&self, thought: bool, text: &str, model: &str, signature: &str) {
        if !valid_signature(signature) {
            return;
        }
        let key = (thought, hash(text));
        let mut inner = self.inner.lock();
        if inner
            .texts
            .insert(key, (model.to_owned(), signature.to_owned()))
            .is_none()
        {
            inner.touch(Key::Text(key.0, key.1));
        }
    }

    /// The signature `text` was sent with, when `model` is the one that sent it.
    #[must_use]
    pub fn text_signature(&self, thought: bool, text: &str, model: &str) -> Option<String> {
        self.inner
            .lock()
            .texts
            .get(&(thought, hash(text)))
            .filter(|(m, _)| m == model)
            .map(|(_, s)| s.clone())
    }

    /// How many entries are held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.lock().order.len()
    }

    /// Whether nothing is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_base64_is_a_signature() {
        assert!(valid_signature("c2lnLTE="));
        assert!(valid_signature("AAAA"));
        assert!(!valid_signature(""));
        assert!(!valid_signature("abc"));
        assert!(!valid_signature("skip_thought_signature_validator"));
        assert!(!valid_signature("a==="));
    }

    #[test]
    fn a_text_signature_is_only_given_back_to_the_model_that_made_it() {
        let memo = SignatureMemo::new();
        memo.record_text(false, "hello", "gemini-2.5-flash", "c2lnLTE=");
        assert_eq!(
            memo.text_signature(false, "hello", "gemini-2.5-flash")
                .as_deref(),
            Some("c2lnLTE=")
        );
        assert_eq!(memo.text_signature(false, "hello", "gemini-2.5-pro"), None);
        assert_eq!(memo.text_signature(true, "hello", "gemini-2.5-flash"), None);
        memo.record_text(false, "bad", "gemini-2.5-flash", "not base64!");
        assert_eq!(memo.text_signature(false, "bad", "gemini-2.5-flash"), None);
    }

    #[test]
    fn the_oldest_entries_go_first() {
        let memo = SignatureMemo::new();
        let first = CallId::new();
        memo.record_call(first, CallMemo::default());
        for _ in 0..CAPACITY {
            memo.record_call(CallId::new(), CallMemo::default());
        }
        assert_eq!(memo.len(), CAPACITY);
        assert!(memo.call(first).is_none());
    }
}
