//! The numbered chunks of a terminal's output and the bytes kept for a v1
//! replay.
//!
//! Knows nothing of who reads them: it numbers each chunk and keeps the last
//! bytes up to its capacity. [`Utf8Carry`] keeps a chunk from ending inside a
//! UTF-8 character: a client (and the emulator) never sees one cut in two.

use std::collections::VecDeque;

/// A chunk's number: the first chunk is 1; 0 is "none yet".
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChunkSeq(pub u64);

/// The kept output and the last chunk's number.
pub struct Log {
    kept: VecDeque<u8>,
    cap: usize,
    seq: ChunkSeq,
}

impl Log {
    /// Empty, keeping at most `cap` bytes.
    #[must_use]
    pub fn new(cap: usize) -> Self {
        Self {
            kept: VecDeque::new(),
            cap,
            seq: ChunkSeq::default(),
        }
    }

    /// Keep `data` as the next chunk; its number.
    pub fn push(&mut self, data: &[u8]) -> ChunkSeq {
        self.seq.0 += 1;
        self.kept.extend(data);
        let over = self.kept.len().saturating_sub(self.cap);
        self.kept.drain(..over);
        self.seq
    }

    /// The last chunk's number.
    #[must_use]
    pub fn seq(&self) -> ChunkSeq {
        self.seq
    }

    /// The kept bytes, oldest first.
    #[must_use]
    pub fn kept(&self) -> Vec<u8> {
        let (a, b) = self.kept.as_slices();
        [a, b].concat()
    }
}

/// The bytes of a UTF-8 character a read ended inside, carried to the next.
#[derive(Default)]
pub struct Utf8Carry(Vec<u8>);

impl Utf8Carry {
    /// What was carried and `bytes`, up to the last whole character; an
    /// unfinished one at the end is carried.
    pub fn whole(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = std::mem::take(&mut self.0);
        out.extend_from_slice(bytes);
        let keep = unfinished(&out);
        self.0 = out.split_off(out.len() - keep);
        out
    }

    /// What is carried, at the end of the output.
    pub fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.0)
    }
}

/// How many bytes at the end of `bytes` start a UTF-8 character not yet whole.
fn unfinished(bytes: &[u8]) -> usize {
    for back in 1..=bytes.len().min(3) {
        let b = bytes[bytes.len() - back];
        if b & 0xc0 == 0x80 {
            continue;
        }
        let need = match b {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => return 0,
        };
        return if back < need { back } else { 0 };
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_is_never_cut_in_two() {
        let text = "a\u{e9}\u{20ac}\u{1f600}b".as_bytes();
        for cut in 0..=text.len() {
            let mut carry = Utf8Carry::default();
            let mut got = carry.whole(&text[..cut]);
            assert!(std::str::from_utf8(&got).is_ok(), "cut at {cut}");
            got.extend(carry.whole(&text[cut..]));
            assert_eq!(got, text);
            assert!(carry.rest().is_empty());
        }
        let mut carry = Utf8Carry::default();
        assert_eq!(carry.whole(b"x\xe2\x82"), b"x");
        assert_eq!(
            carry.rest(),
            b"\xe2\x82",
            "what was left goes out at the end"
        );
        assert_eq!(
            Utf8Carry::default().whole(b"\xff\x80"),
            b"\xff\x80",
            "not UTF-8: nothing held"
        );
    }

    #[test]
    fn chunks_are_numbered_and_only_the_last_bytes_are_kept() {
        let mut log = Log::new(4);
        assert_eq!(log.seq(), ChunkSeq(0));
        assert_eq!(log.push(b"abc"), ChunkSeq(1));
        assert_eq!(log.push(b"def"), ChunkSeq(2));
        assert_eq!(log.kept(), b"cdef");
        assert_eq!(log.seq(), ChunkSeq(2));
    }
}
