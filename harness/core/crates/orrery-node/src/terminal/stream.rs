//! A client's subscription to a terminal (decision 0166): what waits for it,
//! what it has acknowledged, and when it must be resynced. The limits live here.
//!
//! Knows nothing of the pty or of how a screen is made: it queues chunks and
//! notes, and says [`Next::Resync`] when the client must be sent a snapshot.

use std::collections::VecDeque;
use std::sync::Arc;

use super::log::ChunkSeq;

/// Bytes a subscription may have unacknowledged before it is resynced: 1 MiB.
pub const UNACKED_LIMIT: usize = 1024 * 1024;

/// Scrollback lines a snapshot carries above the screen.
pub const SNAPSHOT_TAIL_LINES: usize = 500;

/// A subscription's id, unique on the node.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SubId(pub u64);

/// What to send next.
#[derive(Debug, PartialEq, Eq)]
pub enum Next<N> {
    /// A chunk of output.
    Chunk(ChunkSeq, Arc<[u8]>),
    /// Anything else the client hears, in order with the chunks.
    Note(N),
    /// What waited was dropped: send a snapshot, then call [`Subscription::resynced`].
    Resync,
}

enum Queued<N> {
    Chunk(ChunkSeq, Arc<[u8]>),
    Note(N),
}

/// One client's stream of one terminal.
pub struct Subscription<N> {
    queue: VecDeque<Queued<N>>,
    /// Chunks taken but not acknowledged: their numbers and sizes.
    taken: VecDeque<(ChunkSeq, usize)>,
    /// Bytes queued and taken, not acknowledged.
    unacked: usize,
    resync: bool,
    limit: usize,
}

impl<N> Subscription<N> {
    /// Nothing waiting; resynced past `limit` unacknowledged bytes.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            queue: VecDeque::new(),
            taken: VecDeque::new(),
            unacked: 0,
            resync: false,
            limit,
        }
    }

    /// A chunk of output. Past the limit, every waiting chunk is dropped
    /// (notes stay) and the next thing to send is a resync.
    pub fn offer(&mut self, seq: ChunkSeq, data: Arc<[u8]>) {
        if self.resync {
            return;
        }
        self.unacked += data.len();
        if self.unacked > self.limit {
            self.queue.retain(|q| matches!(q, Queued::Note(_)));
            self.taken.clear();
            self.unacked = 0;
            self.resync = true;
            return;
        }
        self.queue.push_back(Queued::Chunk(seq, data));
    }

    /// Something else the client hears, after what is queued.
    pub fn note(&mut self, note: N) {
        self.queue.push_back(Queued::Note(note));
    }

    /// The same, for what only its last value matters: it replaces the waiting one of its kind, so a client that reads
    /// nothing never owes more than one.
    pub fn latest(&mut self, note: N) {
        let kind = std::mem::discriminant(&note);
        self.queue
            .retain(|q| !matches!(q, Queued::Note(n) if std::mem::discriminant(n) == kind));
        self.queue.push_back(Queued::Note(note));
    }

    /// What to send next, if anything.
    pub fn take(&mut self) -> Option<Next<N>> {
        if self.resync {
            return Some(Next::Resync);
        }
        Some(match self.queue.pop_front()? {
            Queued::Chunk(seq, data) => {
                self.taken.push_back((seq, data.len()));
                Next::Chunk(seq, data)
            }
            Queued::Note(note) => Next::Note(note),
        })
    }

    /// The client took every chunk up to `seq`.
    pub fn ack(&mut self, seq: ChunkSeq) {
        while let Some(&(s, len)) = self.taken.front() {
            if s > seq {
                break;
            }
            self.taken.pop_front();
            self.unacked -= len;
        }
    }

    /// A snapshot was sent: the client is level with it, nothing is owed.
    pub fn resynced(&mut self) {
        self.resync = false;
        self.taken.clear();
        self.unacked = 0;
    }

    /// Bytes not acknowledged.
    #[cfg(test)]
    #[must_use]
    pub fn unacked(&self) -> usize {
        self.unacked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(n: usize) -> Arc<[u8]> {
        vec![b'x'; n].into()
    }

    fn drain(sub: &mut Subscription<&'static str>) -> Vec<String> {
        std::iter::from_fn(|| sub.take())
            .take_while(|n| *n != Next::Resync)
            .map(|n| match n {
                Next::Chunk(seq, _) => format!("c{}", seq.0),
                Next::Note(n) => n.to_owned(),
                Next::Resync => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn chunks_and_notes_come_out_in_order() {
        let mut sub = Subscription::new(100);
        sub.offer(ChunkSeq(1), chunk(10));
        sub.note("state");
        sub.offer(ChunkSeq(2), chunk(10));
        assert_eq!(drain(&mut sub), ["c1", "state", "c2"]);
        assert_eq!(sub.unacked(), 20);
        sub.ack(ChunkSeq(1));
        assert_eq!(sub.unacked(), 10);
        sub.ack(ChunkSeq(9));
        assert_eq!(sub.unacked(), 0);
    }

    #[test]
    fn the_latest_replaces_the_waiting_one_of_its_kind() {
        let mut sub = Subscription::new(100);
        for i in 0..1000 {
            sub.latest(Some(i));
        }
        sub.note(None);
        assert_eq!(sub.take(), Some(Next::Note(Some(999))));
        assert_eq!(sub.take(), Some(Next::Note(None)));
        assert_eq!(sub.take(), None);
    }

    #[test]
    fn acks_keep_it_from_resyncing() {
        let mut sub: Subscription<&str> = Subscription::new(100);
        for i in 1..=50 {
            sub.offer(ChunkSeq(i), chunk(10));
            let _ = sub.take();
            sub.ack(ChunkSeq(i));
        }
        assert_eq!(sub.take(), None);
    }

    #[test]
    fn past_the_limit_one_resync_then_it_goes_on() {
        let mut sub = Subscription::new(100);
        sub.offer(ChunkSeq(1), chunk(60));
        sub.note("renamed");
        sub.offer(ChunkSeq(2), chunk(60));
        sub.offer(ChunkSeq(3), chunk(60));
        assert_eq!(sub.take(), Some(Next::Resync));
        assert_eq!(sub.take(), Some(Next::Resync), "until it is sent");
        sub.resynced();
        assert_eq!(sub.unacked(), 0);
        sub.offer(ChunkSeq(4), chunk(10));
        assert_eq!(
            drain(&mut sub),
            ["renamed", "c4"],
            "notes kept, chunks dropped"
        );
    }

    #[test]
    fn one_that_never_acks_is_resynced_and_still_works() {
        let mut sub: Subscription<&str> = Subscription::new(100);
        let mut resyncs = 0;
        for i in 1..=100 {
            sub.offer(ChunkSeq(i), chunk(30));
            while let Some(next) = sub.take() {
                if next == Next::Resync {
                    resyncs += 1;
                    sub.resynced();
                }
            }
        }
        assert!(resyncs > 10, "{resyncs}");
    }
}
