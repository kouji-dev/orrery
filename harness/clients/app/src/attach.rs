//! One shown terminal's subscription to the node (decision 0166, plan 60 "the parts"): the attach's snapshot, the
//! live chunks in order, a stale subscription's frames dropped, a missing chunk turned into a new attach, the
//! resync. Pure: no I/O, no clock. `host.rs` sends what it says and batches the output; the shell draws it.
//!
//! A node that answers an attach without `sub` is an older one (v1): its replay is taken as the screen and a chunk
//! heard twice is dropped, as before.

use base64::Engine as _;
use serde_json::Value;

/// What to do with what came.
#[derive(Debug, PartialEq, Eq)]
pub enum Take {
    /// Clear the terminal and draw `bytes` (a snapshot, a resync, a v1 replay); `seq` is the last chunk they hold.
    Reset { bytes: Vec<u8>, seq: u64 },
    /// Live output, the chunk `seq`.
    Bytes { bytes: Vec<u8>, seq: u64 },
    /// The terminal's size, as the node has it.
    Size { cols: u64, rows: u64 },
    /// Another frame for the shell, as it came (`terminal.state`, `terminal.exit`, `terminal.renamed`).
    Frame(Value),
    /// A chunk is missing: attach again, for a new snapshot.
    Reattach,
}

#[derive(Debug, Default)]
enum Mode {
    /// Never attached here: every frame passes as it comes.
    #[default]
    Loose,
    /// Attaches are in flight (`pending` of them): frames wait for the last reply, except the old stream's.
    Attaching {
        pending: u32,
        old: Option<u64>,
        held: Vec<Value>,
    },
    /// Streaming to subscription `sub`; the next chunk is `next`.
    V2 { sub: u64, next: u64 },
    /// An older node: the next output is the replay; chunks up to `seen` were taken.
    V1 { replay: bool, seen: u64 },
}

/// A terminal's subscription, as this client keeps it.
#[derive(Debug, Default)]
pub struct Sub {
    mode: Mode,
}

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

fn decode(v: &Value) -> Vec<u8> {
    B64.decode(v.as_str().unwrap_or_default())
        .unwrap_or_default()
}

impl Sub {
    /// The subscription to acknowledge, when it streams with one.
    #[must_use]
    pub fn sub(&self) -> Option<u64> {
        match self.mode {
            Mode::V2 { sub, .. } => Some(sub),
            _ => None,
        }
    }

    /// An attach goes out: what comes until its reply waits for it.
    pub fn begin(&mut self) {
        self.mode = match std::mem::take(&mut self.mode) {
            Mode::Attaching { pending, old, held } => Mode::Attaching {
                pending: pending + 1,
                old,
                held,
            },
            Mode::V2 { sub, .. } => Mode::Attaching {
                pending: 1,
                old: Some(sub),
                held: Vec::new(),
            },
            _ => Mode::Attaching {
                pending: 1,
                old: None,
                held: Vec::new(),
            },
        };
    }

    /// An attach's reply: the screen, then what waited for it. Only the last of several in flight counts.
    pub fn attached(&mut self, reply: &Value) -> Vec<Take> {
        let held = match std::mem::take(&mut self.mode) {
            Mode::Attaching { pending, old, held } if pending > 1 => {
                self.mode = Mode::Attaching {
                    pending: pending - 1,
                    old,
                    held,
                };
                return Vec::new();
            }
            Mode::Attaching { held, .. } => held,
            _ => Vec::new(),
        };
        let seq = reply["seq"].as_u64().unwrap_or(0);
        let mut out = Vec::new();
        match reply["sub"].as_u64() {
            Some(sub) => {
                self.mode = Mode::V2 { sub, next: seq + 1 };
                out.push(Take::Reset {
                    bytes: decode(&reply["snapshot"]),
                    seq,
                });
                if let (Some(cols), Some(rows)) = (
                    reply["size"]["cols"].as_u64(),
                    reply["size"]["rows"].as_u64(),
                ) {
                    out.push(Take::Size { cols, rows });
                }
            }
            None => {
                self.mode = Mode::V1 {
                    replay: true,
                    seen: 0,
                }
            }
        }
        for frame in held {
            out.extend(self.frame(&frame));
        }
        out
    }

    /// An attach failed: nothing streams until the next one.
    pub fn failed(&mut self) {
        if let Mode::Attaching { pending, .. } = &mut self.mode
            && *pending > 1
        {
            *pending -= 1;
            return;
        }
        self.mode = Mode::Loose;
    }

    /// A frame for this terminal.
    pub fn frame(&mut self, f: &Value) -> Vec<Take> {
        let t = f["t"].as_str().unwrap_or_default();
        let sub = f["sub"].as_u64();
        let seq = f["seq"].as_u64();
        match &mut self.mode {
            Mode::Attaching { old, held, .. } => {
                // The stream being replaced still sends until the node reads the attach.
                if sub.is_none() || sub != *old {
                    held.push(f.clone());
                }
                Vec::new()
            }
            Mode::V2 { sub: cur, next } => {
                if sub != Some(*cur) {
                    return Vec::new();
                }
                match t {
                    "terminal.output" => match seq {
                        Some(n) if n == *next => {
                            *next += 1;
                            vec![Take::Bytes {
                                bytes: decode(&f["data"]),
                                seq: n,
                            }]
                        }
                        Some(n) if n < *next => Vec::new(),
                        _ => {
                            // Attached again at once: this stream's later frames are the old one's.
                            let old = Some(*cur);
                            self.mode = Mode::Attaching {
                                pending: 1,
                                old,
                                held: Vec::new(),
                            };
                            vec![Take::Reattach]
                        }
                    },
                    "terminal.resync" => {
                        let n = seq.unwrap_or(0);
                        *next = n + 1;
                        let mut out = vec![Take::Reset {
                            bytes: decode(&f["snapshot"]),
                            seq: n,
                        }];
                        if let (Some(cols), Some(rows)) =
                            (f["size"]["cols"].as_u64(), f["size"]["rows"].as_u64())
                        {
                            out.push(Take::Size { cols, rows });
                        }
                        out
                    }
                    _ => loose(f),
                }
            }
            Mode::V1 { replay, seen } => {
                if t != "terminal.output" {
                    return loose(f);
                }
                let bytes = decode(&f["data"]);
                let Some(n) = seq else {
                    return vec![Take::Bytes { bytes, seq: 0 }];
                };
                // The replay is numbered as its last chunk: taken whatever its number, so a node started again
                // (numbers from 1) is heard too.
                if std::mem::take(replay) {
                    *seen = n;
                    // The replay is the whole kept output: drawn on a cleared terminal, as a snapshot is.
                    return vec![Take::Reset {
                        bytes: [&b"\x1bc"[..], &bytes].concat(),
                        seq: n,
                    }];
                }
                if n <= *seen {
                    // The same chunk from another stream the older node keeps for an earlier attach.
                    return Vec::new();
                }
                *seen = n;
                vec![Take::Bytes { bytes, seq: n }]
            }
            Mode::Loose => loose(f),
        }
    }
}

/// A frame read as it is, with no subscription to check.
fn loose(f: &Value) -> Vec<Take> {
    match f["t"].as_str().unwrap_or_default() {
        "terminal.output" => vec![Take::Bytes {
            bytes: decode(&f["data"]),
            seq: f["seq"].as_u64().unwrap_or(0),
        }],
        "terminal.resync" => vec![Take::Reset {
            bytes: decode(&f["snapshot"]),
            seq: f["seq"].as_u64().unwrap_or(0),
        }],
        "terminal.size" => match (f["cols"].as_u64(), f["rows"].as_u64()) {
            (Some(cols), Some(rows)) => vec![Take::Size { cols, rows }],
            _ => Vec::new(),
        },
        _ => vec![Take::Frame(f.clone())],
    }
}

#[cfg(test)]
mod tests {
    use super::{B64, Sub, Take};
    use base64::Engine as _;
    use serde_json::{Value, json};

    fn out(sub: u64, seq: u64, text: &str) -> Value {
        json!({ "t": "terminal.output", "terminal": "t-01", "sub": sub, "seq": seq, "data": B64.encode(text) })
    }
    fn reply(sub: u64, seq: u64, snapshot: &str) -> Value {
        json!({ "terminal": "t-01", "sub": sub, "seq": seq, "state": "running", "size": { "cols": 80, "rows": 24 }, "snapshot": B64.encode(snapshot) })
    }
    fn bytes(seq: u64, text: &str) -> Take {
        Take::Bytes {
            bytes: text.as_bytes().to_vec(),
            seq,
        }
    }
    fn reset(seq: u64, text: &str) -> Take {
        Take::Reset {
            bytes: text.as_bytes().to_vec(),
            seq,
        }
    }

    #[test]
    fn the_snapshot_comes_first_then_the_chunks_in_order_even_those_heard_before_the_reply() {
        let mut s = Sub::default();
        s.begin();
        // The reply is read after the first chunk reached the listener.
        assert_eq!(s.frame(&out(7, 42, "a")), []);
        let got = s.attached(&reply(7, 41, "\x1bcscreen"));
        assert_eq!(
            got,
            [
                reset(41, "\x1bcscreen"),
                Take::Size { cols: 80, rows: 24 },
                bytes(42, "a")
            ]
        );
        assert_eq!(s.frame(&out(7, 43, "b")), [bytes(43, "b")]);
        // A chunk already taken (the snapshot held it) is not taken again.
        assert_eq!(s.frame(&out(7, 43, "b")), []);
        assert_eq!(s.sub(), Some(7));
    }

    #[test]
    fn a_replaced_subscriptions_frames_are_dropped() {
        let mut s = Sub::default();
        s.begin();
        s.attached(&reply(7, 1, "\x1bc"));
        // Reloaded: attached again on the same connection; the old stream still sends until the node reads it.
        s.begin();
        assert_eq!(s.frame(&out(7, 2, "old")), []);
        assert_eq!(s.frame(&out(8, 3, "new")), []);
        let got = s.attached(&reply(8, 2, "\x1bcS"));
        assert_eq!(
            got,
            [
                reset(2, "\x1bcS"),
                Take::Size { cols: 80, rows: 24 },
                bytes(3, "new")
            ]
        );
        assert_eq!(s.frame(&out(7, 4, "late")), []);
        assert_eq!(
            s.frame(&json!({ "t": "terminal.exit", "terminal": "t-01", "sub": 7, "code": 0 })),
            []
        );
        assert_eq!(
            s.frame(&json!({ "t": "terminal.exit", "terminal": "t-01", "sub": 8, "code": 0 }))
                .len(),
            1
        );
    }

    #[test]
    fn two_attaches_in_flight_take_only_the_last_reply() {
        let mut s = Sub::default();
        s.begin();
        s.begin();
        assert_eq!(s.attached(&reply(7, 1, "\x1bcA")), []);
        assert_eq!(s.frame(&out(7, 2, "a")), []);
        assert_eq!(s.frame(&out(8, 2, "b")), []);
        let got = s.attached(&reply(8, 1, "\x1bcB"));
        assert_eq!(
            got,
            [
                reset(1, "\x1bcB"),
                Take::Size { cols: 80, rows: 24 },
                bytes(2, "b")
            ]
        );
    }

    #[test]
    fn a_gap_asks_for_a_new_attach() {
        let mut s = Sub::default();
        s.begin();
        s.attached(&reply(7, 1, ""));
        assert_eq!(s.frame(&out(7, 2, "a")), [bytes(2, "a")]);
        assert_eq!(s.frame(&out(7, 4, "c")), [Take::Reattach]);
        // The host attaches again (the subscription already waits for it): the new snapshot holds what was missed,
        // and the old stream's frames are dropped meanwhile.
        assert_eq!(s.frame(&out(7, 5, "d")), []);
        assert_eq!(s.attached(&reply(9, 5, "S"))[0], reset(5, "S"));
        assert_eq!(s.frame(&out(9, 6, "e")), [bytes(6, "e")]);
    }

    #[test]
    fn a_resync_redraws_and_goes_on_from_its_number() {
        let mut s = Sub::default();
        s.begin();
        s.attached(&reply(7, 1, ""));
        let resync = json!({ "t": "terminal.resync", "terminal": "t-01", "sub": 7, "seq": 97, "size": { "cols": 120, "rows": 30 }, "snapshot": B64.encode("\x1bcnow") });
        assert_eq!(
            s.frame(&resync),
            [
                reset(97, "\x1bcnow"),
                Take::Size {
                    cols: 120,
                    rows: 30
                }
            ]
        );
        assert_eq!(s.frame(&out(7, 50, "old")), []);
        assert_eq!(s.frame(&out(7, 98, "x")), [bytes(98, "x")]);
        let size =
            json!({ "t": "terminal.size", "terminal": "t-01", "sub": 7, "cols": 100, "rows": 30 });
        assert_eq!(
            s.frame(&size),
            [Take::Size {
                cols: 100,
                rows: 30
            }]
        );
    }

    #[test]
    fn an_exited_terminal_answers_then_says_it_exited() {
        let mut s = Sub::default();
        s.begin();
        let exit = json!({ "t": "terminal.exit", "terminal": "t-01", "sub": 7, "code": 1 });
        assert_eq!(s.frame(&exit), []);
        let got = s.attached(&json!({ "terminal": "t-01", "sub": 7, "seq": 3, "state": "exited", "size": {}, "snapshot": B64.encode("bye") }));
        assert_eq!(got, [reset(3, "bye"), Take::Frame(exit)]);
    }

    #[test]
    fn an_older_node_without_sub_replays_and_each_chunk_is_taken_once() {
        let mut s = Sub::default();
        s.begin();
        let v1 = |seq: u64, text: &str| json!({ "t": "terminal.output", "terminal": "t-01", "seq": seq, "data": B64.encode(text) });
        assert_eq!(s.frame(&v1(2, "$ ls\r\n")), []);
        let got = s.attached(&json!({ "terminal": "t-01", "seq": 2, "state": "running" }));
        assert_eq!(got, [reset(2, "\x1bc$ ls\r\n")]);
        assert_eq!(s.sub(), None);
        // Attached twice on one connection, the older node sends each chunk once a stream.
        assert_eq!(s.frame(&v1(3, "a")), [bytes(3, "a")]);
        assert_eq!(s.frame(&v1(3, "a")), []);
        // Attached again: the replay is taken whatever its number (a node started again numbers from 1).
        s.begin();
        s.attached(&json!({ "terminal": "t-01", "seq": 1 }));
        assert_eq!(s.frame(&v1(1, "PS> ")), [reset(1, "\x1bcPS> ")]);
        assert_eq!(s.frame(&v1(2, "x")), [bytes(2, "x")]);
    }

    #[test]
    fn a_failed_attach_lets_frames_pass_again() {
        let mut s = Sub::default();
        s.begin();
        s.failed();
        assert_eq!(s.frame(&json!({ "t": "terminal.output", "terminal": "t-01", "seq": 1, "data": B64.encode("a") })), [bytes(1, "a")]);
    }
}
