//! The buffer a re-attaching client is served from.
//!
//! # Coalescing and replay do not conflict
//!
//! They read from different places. A slow client loses intermediate
//! **frames**; a re-attaching client is served from here, and from the session
//! store behind it, which has every settled turn in full. The kernel buffers
//! frames only for as long as a connected client might still be behind.
//!
//! # A live session's ring is bounded by size, not only by count
//!
//! A frame can be a few bytes or a megabyte, so a count alone bounds nothing:
//! a panel redrawn every second filled 8192 slots with whole copies of
//! itself. A [`ReplayRing::bounded`] ring therefore also holds at most a
//! number of bytes, counted as the frames cost in memory (a JSON tree is
//! several times its text), and folds a `STATE_DELTA` made only of `replace` ops
//! into the one before it when that one is the same kind: the later values
//! are the state, and the earlier ones are in nobody's future. Sitting idle
//! with a clock on screen costs one slot, however long it sits.
//!
//! Limits: a client further behind than the budget reaches is told
//! [`ReplayError::TooOld`] sooner than the count alone would, and reads the
//! session store instead. A folded frame says where it starts in
//! `merged_from`, as a coalesced one does. [`ReplayRing::new`] does neither:
//! `orrery replay` needs every frame as it was published.

use std::collections::VecDeque;

use orrery_agui::{AguiEvent, Frame, PatchOp};

use crate::error::ReplayError;

/// A bounded ring of recent frames, in `seq` order.
#[derive(Debug)]
pub struct ReplayRing {
    cap: usize,
    /// The most bytes held, by [`held_len`]. `None`: every frame up to `cap`, as it came.
    budget: Option<usize>,
    bytes: usize,
    /// Each frame with its [`held_len`] (0 when there is no budget).
    frames: VecDeque<(Frame, usize)>,
}

/// A `STATE_DELTA` whose every op is a `replace`: applying it twice, or after
/// a later one of its kind, leaves the same state.
fn replaces_only(frame: &Frame) -> bool {
    matches!(&frame.event, AguiEvent::StateDelta { delta }
        if !delta.is_empty() && delta.iter().all(|op| matches!(op, PatchOp::Replace { .. })))
}

/// What one JSON token (a key, a string, a number, a bracket) costs held as a
/// `serde_json::Value` beyond its text: the node, its map entry, its allocation.
const HELD_PER_TOKEN: usize = 16;

/// What the frame costs held in memory, estimated without building it: its
/// bytes on the wire, plus [`HELD_PER_TOKEN`] for each token the writer is
/// handed (the compact writer gets each one in its own write).
fn held_len(frame: &Frame) -> usize {
    struct Count {
        bytes: usize,
        writes: usize,
    }
    impl std::io::Write for Count {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.bytes += buf.len();
            self.writes += 1;
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count {
        bytes: 0,
        writes: 0,
    };
    // A frame that will not serialise takes no room here and fails where it is sent.
    let _ = serde_json::to_writer(&mut count, &frame.event);
    count.bytes + count.writes * HELD_PER_TOKEN
}

impl ReplayRing {
    /// A ring holding at most `cap` frames.
    ///
    /// # Panics
    ///
    /// If `cap` is zero — a ring that holds nothing would turn every
    /// re-attachment into a session-store read, which is exactly what it is
    /// here to avoid.
    #[must_use]
    pub fn new(cap: usize) -> Self {
        assert!(cap > 0, "a replay ring of zero frames buffers nothing");
        Self {
            cap,
            budget: None,
            bytes: 0,
            frames: VecDeque::with_capacity(cap.min(1024)),
        }
    }

    /// A ring for a live session: at most `cap` frames and `max_bytes` held
    /// in memory (estimated), whichever is reached first, with superseded `replace`-only deltas
    /// folded (see the module). The newest frame is always kept, whatever its
    /// size.
    ///
    /// # Panics
    ///
    /// If `cap` is zero, as [`ReplayRing::new`].
    #[must_use]
    pub fn bounded(cap: usize, max_bytes: usize) -> Self {
        Self {
            budget: Some(max_bytes),
            ..Self::new(cap)
        }
    }

    /// Add a frame, dropping the oldest while over the count or the budget.
    pub fn push(&mut self, frame: Frame) {
        let fold = self.budget.is_some()
            && replaces_only(&frame)
            && self
                .frames
                .back()
                .is_some_and(|(back, _)| replaces_only(back));
        let frames = if fold && let Some((back, size)) = self.frames.pop_back() {
            self.bytes -= size;
            crate::coalesce::merge(vec![back, frame])
        } else {
            vec![frame]
        };
        for frame in frames {
            let size = self.budget.map_or(0, |_| held_len(&frame));
            self.bytes += size;
            self.frames.push_back((frame, size));
        }
        while self.frames.len() > self.cap
            || (self.frames.len() > 1 && self.budget.is_some_and(|max| self.bytes > max))
        {
            if let Some((_, size)) = self.frames.pop_front() {
                self.bytes -= size;
            }
        }
    }

    /// The earliest `seq` still buffered: where the first frame starts, when
    /// it stands for several.
    #[must_use]
    pub fn earliest(&self) -> Option<u64> {
        self.frames
            .front()
            .map(|(f, _)| f.merged_from.unwrap_or(f.seq))
    }

    /// The latest `seq` buffered.
    #[must_use]
    pub fn latest(&self) -> Option<u64> {
        self.frames.back().map(|(f, _)| f.seq)
    }

    /// How many bytes the buffered frames hold, estimated; 0 for a ring with no budget.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// How many frames are buffered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether nothing is buffered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Everything the ring still holds, oldest first.
    #[must_use]
    pub fn all(&self) -> Vec<Frame> {
        self.frames.iter().map(|(f, _)| f.clone()).collect()
    }

    /// Everything after `since`, contiguously.
    ///
    /// `since` is **exclusive**: `since = 5` returns 6 onwards. `None` means
    /// from the start of what is buffered.
    ///
    /// # Errors
    ///
    /// [`ReplayError::TooOld`] when the ring has already dropped what is being
    /// asked for. The caller falls back to `SessionStore::events_since`, which
    /// is the authority; this is only the fast path.
    pub fn since(&self, since: Option<u64>) -> Result<Vec<Frame>, ReplayError> {
        let Some(earliest) = self.earliest() else {
            return Ok(Vec::new());
        };
        match since {
            None if earliest > 1 => Err(ReplayError::TooOld { earliest }),
            None => Ok(self.all()),
            Some(since) => {
                // The client has seq `since`; it needs `since + 1` onwards. The
                // ring can serve that only if it still holds `since + 1`.
                if earliest > since + 1 {
                    return Err(ReplayError::TooOld { earliest });
                }
                Ok(self
                    .frames
                    .iter()
                    .filter(|(f, _)| f.seq > since)
                    .map(|(f, _)| f.clone())
                    .collect())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replace(seq: u64, path: &str, value: serde_json::Value) -> Frame {
        Frame::new(
            seq,
            AguiEvent::StateDelta {
                delta: vec![PatchOp::Replace {
                    path: path.to_owned(),
                    value,
                }],
            },
        )
    }

    fn text(seq: u64, delta: &str) -> Frame {
        Frame::new(
            seq,
            AguiEvent::TextMessageContent {
                message_id: "m".into(),
                delta: delta.to_owned(),
            },
        )
    }

    /// An hour of a panel redrawing its clock is one slot, not 3600.
    #[test]
    fn a_value_replaced_every_second_takes_one_slot_however_long_it_sits() {
        let mut ring = ReplayRing::bounded(8192, 1 << 20);
        ring.push(text(1, "hello"));
        ring.push(replace(
            2,
            "/ui/nodes/ps/props/procs",
            serde_json::json!(["0s"]),
        ));
        let after_one = ring.bytes();
        for seq in 3..=3600u64 {
            let path = if seq % 2 == 0 {
                "/ui/nodes/ps/props/procs"
            } else {
                "/ui/nodes/ps/props/totals"
            };
            ring.push(replace(seq, path, serde_json::json!(["9s"])));
        }
        assert_eq!(ring.len(), 2, "the text, and one delta for the whole hour");
        assert!(
            ring.bytes() < after_one * 2,
            "two paths' worth, not an hour's"
        );
        assert_eq!(ring.latest(), Some(3600));

        // A client that saw part of it is given the rest, and no gap.
        let got = ring.since(Some(1800)).expect("the ring reaches back");
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].merged_from, got[0].seq), (Some(2), 3600));
        let AguiEvent::StateDelta { delta } = &got[0].event else {
            panic!("a state delta");
        };
        assert_eq!(delta.len(), 2, "each path once, with its last value");
    }

    /// Something else in between ends the run: order is never changed.
    #[test]
    fn only_neighbours_fold() {
        let mut ring = ReplayRing::bounded(64, 1 << 20);
        ring.push(replace(1, "/ui/nodes/a", serde_json::json!(1)));
        ring.push(text(2, "x"));
        ring.push(replace(3, "/ui/nodes/a", serde_json::json!(2)));
        assert_eq!(ring.len(), 3);

        // An `add` may insert into a list: it is never folded away.
        let add = Frame::new(
            4,
            AguiEvent::StateDelta {
                delta: vec![PatchOp::Add {
                    path: "/ui/nodes/t/children/-".into(),
                    value: serde_json::json!("n"),
                }],
            },
        );
        ring.push(add.clone());
        ring.push(add);
        assert_eq!(ring.len(), 5);
    }

    /// The budget drops the oldest, keeps the newest whatever its size, and a
    /// client behind it is told so.
    #[test]
    fn the_byte_budget_bounds_what_is_held() {
        let mut ring = ReplayRing::bounded(8192, 1000);
        for seq in 1..=100u64 {
            ring.push(text(seq, &"x".repeat(100)));
        }
        assert!(ring.bytes() <= 1000, "{} bytes held", ring.bytes());
        assert!(ring.len() < 10);
        assert_eq!(ring.latest(), Some(100));
        assert!(matches!(
            ring.since(Some(1)),
            Err(ReplayError::TooOld { .. })
        ));

        ring.push(text(101, &"x".repeat(5000)));
        assert_eq!(ring.len(), 1, "one frame over the budget is still held");
        assert_eq!(ring.latest(), Some(101));
    }

    /// A frame of many small values costs far more held than on the wire: the
    /// budget counts what it holds, and the ring stays under it.
    #[test]
    fn the_budget_counts_what_a_frame_holds_not_its_text() {
        let tree = |seq: u64| {
            let rows: Vec<serde_json::Value> = (0..50)
                .map(|i| serde_json::json!({ "id": i, "ok": true, "n": "x" }))
                .collect();
            Frame::new(
                seq,
                AguiEvent::StateDelta {
                    delta: vec![PatchOp::Add {
                        path: "/ui/nodes/t/children/-".into(),
                        value: serde_json::Value::Array(rows),
                    }],
                },
            )
        };
        let wire = serde_json::to_string(&tree(1).event)
            .expect("serialises")
            .len();
        let held = held_len(&tree(1));
        assert!(held > 3 * wire, "{held} held for {wire} on the wire");
        assert!(held < 64 * 1024 / 2, "two fit the budget below");

        let budget = 64 * 1024;
        let mut ring = ReplayRing::bounded(8192, budget);
        for seq in 1..=500u64 {
            ring.push(tree(seq));
            assert!(ring.bytes() <= budget, "{} held at {seq}", ring.bytes());
        }
        assert_eq!(ring.latest(), Some(500));
    }

    /// The ring of a hub with no replay (`Hub::without_replay`) holds the
    /// newest frame only, whatever came before.
    #[test]
    fn a_ring_for_nobody_holds_one_frame() {
        let mut ring = ReplayRing::bounded(1, 0);
        for seq in 1..=100u64 {
            ring.push(text(seq, &"x".repeat(50)));
        }
        assert_eq!(ring.len(), 1);
        assert_eq!(ring.latest(), Some(100));
        assert!(matches!(
            ring.since(Some(1)),
            Err(ReplayError::TooOld { .. })
        ));
    }

    /// `orrery replay` reads every frame back: no budget, no folding.
    #[test]
    fn a_ring_made_by_count_keeps_every_frame_as_it_came() {
        let mut ring = ReplayRing::new(64);
        for seq in 1..=10u64 {
            ring.push(replace(seq, "/ui/nodes/a", serde_json::json!(seq)));
        }
        assert_eq!(ring.len(), 10);
        assert_eq!(ring.bytes(), 0);
        assert_eq!(ring.since(None).expect("from the start").len(), 10);
    }
}
