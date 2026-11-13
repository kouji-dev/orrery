//! The conversations a host sends in parts (`request_delta`): each request
//! whole again before a provider's code sees it, from what the last one left.
//!
//! At most [`HELD`] conversations, the least recently used dropped: nothing
//! here grows with time (decision 0131). A conversation dropped, or not yet
//! seen, is answered `need_full` and the host sends it whole.

use orrery_proto::Message;

/// How many conversations are kept at once.
pub const HELD: usize = 8;

/// The conversations held, the most recently used last.
#[derive(Debug, Default)]
pub struct Conversations {
    held: Vec<(String, Vec<Message>)>,
}

impl Conversations {
    /// The whole conversation for a request under `key`: `messages` alone
    /// when `base` is `None`; else the first `base` held under `key`, then
    /// `messages`. `None` when fewer than `base` are held: the host must send
    /// it whole. The key's messages leave the cache until [`Self::put`].
    pub fn assemble(
        &mut self,
        key: &str,
        base: Option<usize>,
        messages: Vec<Message>,
    ) -> Option<Vec<Message>> {
        let at = self.held.iter().position(|(k, _)| k == key);
        let held = at.map(|at| self.held.remove(at).1);
        let Some(base) = base else {
            // A whole request starts a new chain: the conversation's older chains are done.
            let conversation = conversation_of(key);
            self.held
                .retain(|(k, _)| conversation_of(k) != conversation);
            return Some(messages);
        };
        let mut held = held.filter(|h| h.len() >= base)?;
        // A request sent again (a retry) holds more than its base: the extra is its own.
        held.truncate(base);
        held.extend(messages);
        Some(held)
    }

    /// Keep `messages` as `key`'s last request, dropping the least recently
    /// used past [`HELD`].
    pub fn put(&mut self, key: String, messages: Vec<Message>) {
        self.held.retain(|(k, _)| *k != key);
        self.held.push((key, messages));
        if self.held.len() > HELD {
            self.held.remove(0);
        }
    }

    /// How many conversations are held.
    #[cfg(test)]
    fn len(&self) -> usize {
        self.held.len()
    }
}

/// A key's conversation: what comes before its last `.`, the chain after it.
fn conversation_of(key: &str) -> &str {
    key.rsplit_once('.')
        .map_or(key, |(conversation, _)| conversation)
}

#[cfg(test)]
mod tests {
    use orrery_proto::MessageRole;

    use super::*;

    fn said(n: usize) -> Vec<Message> {
        (0..n)
            .map(|i| Message::text(MessageRole::User, i.to_string()))
            .collect()
    }

    /// A whole request is kept; a part is put after its base; a base past
    /// what is held, or a key never seen, asks for the whole.
    #[test]
    fn parts_join_what_is_held_or_ask_for_the_whole() {
        let mut c = Conversations::default();
        let whole = c.assemble("a", None, said(3)).expect("whole");
        c.put("a".into(), whole);
        let joined = c
            .assemble("a", Some(3), said(5)[3..].to_vec())
            .expect("joined");
        assert_eq!(joined, said(5));
        c.put("a".into(), joined);
        // A retry of the same request: the base is below what is held.
        let again = c
            .assemble("a", Some(3), said(5)[3..].to_vec())
            .expect("again");
        assert_eq!(again, said(5));
        c.put("a".into(), again);
        assert!(
            c.assemble("a", Some(6), said(1)).is_none(),
            "past what is held"
        );
        assert!(c.assemble("b", Some(0), said(1)).is_none(), "never seen");
    }

    /// A new chain of a conversation, sent whole, ends its older chains; another
    /// conversation's are kept.
    #[test]
    fn a_new_chain_ends_the_older_ones() {
        let mut c = Conversations::default();
        c.put("p/branch.1".into(), said(4));
        c.put("p/other.1".into(), said(2));
        let whole = c.assemble("p/branch.2", None, said(5)).expect("whole");
        c.put("p/branch.2".into(), whole);
        assert!(
            c.assemble("p/branch.1", Some(4), Vec::new()).is_none(),
            "ended"
        );
        assert!(
            c.assemble("p/other.1", Some(2), Vec::new()).is_some(),
            "kept"
        );
    }

    /// Never more than eight: the least recently used goes first.
    #[test]
    fn at_most_eight_conversations_are_held() {
        let mut c = Conversations::default();
        for i in 0..20 {
            c.put(format!("k{i}"), said(2));
            assert!(c.len() <= HELD);
        }
        assert_eq!(c.len(), HELD);
        assert!(c.assemble("k11", Some(2), Vec::new()).is_none(), "dropped");
        assert!(c.assemble("k19", Some(2), Vec::new()).is_some(), "kept");
    }
}
