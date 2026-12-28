//! A file as its lines, read through the broker in pieces.
//!
//! What `read` and `grep` on one file share: whole lines with their numbers,
//! while memory holds one piece and at most [`MAX_LINE`] of one line.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use orrery_ext_api::{CallCtx, ReadRequest};
use orrery_proto::Outcome;

use crate::cancelled;

/// The most of one line that is held. The rest is passed over.
pub(crate) const MAX_LINE: usize = 1 << 20;

/// One line, its end included as the file has it.
pub(crate) struct Line {
    /// Counted from 1.
    pub(crate) number: u64,
    /// Its first [`MAX_LINE`] bytes.
    pub(crate) bytes: Vec<u8>,
    /// Whether `bytes` is only its start.
    pub(crate) cut: bool,
}

/// The lines of one file, in order.
pub(crate) struct Lines<'a> {
    ctx: &'a CallCtx,
    path: PathBuf,
    piece: Vec<u8>,
    /// Where in `piece` the next line starts, or the rest of a cut one.
    at: usize,
    /// Where in the file the next piece starts.
    offset: u64,
    /// When to stop reading, so that what was found is still answered.
    until: Instant,
    /// No piece comes after this one.
    done: bool,
    /// Why the file was not read to its end, when it was not.
    stopped: Option<&'static str>,
    /// The last line given out was cut, and its rest is still ahead.
    inside: bool,
    /// The first piece holds a NUL byte.
    pub(crate) binary: bool,
    /// How many lines were given out or passed over.
    pub(crate) number: u64,
}

impl<'a> Lines<'a> {
    /// Read the first piece.
    pub(crate) async fn open(ctx: &'a CallCtx, path: &Path) -> Result<Self, Outcome> {
        // A call past its time is cut off with nothing: a quarter is left to answer.
        let time = Duration::from_millis(ctx.budget.wall_clock_ms / 4 * 3);
        let mut lines = Self {
            ctx,
            path: path.to_path_buf(),
            piece: Vec::new(),
            at: 0,
            offset: 0,
            until: Instant::now() + time.min(Duration::from_secs(3_600)),
            done: false,
            stopped: None,
            inside: false,
            binary: false,
            number: 0,
        };
        lines.fill().await?;
        lines.binary = lines.piece.contains(&0);
        Ok(lines)
    }

    async fn fill(&mut self) -> Result<(), Outcome> {
        if self.ctx.is_cancelled() {
            return Err(cancelled());
        }
        self.piece = Vec::new();
        self.at = 0;
        if self.offset > 0 && Instant::now() >= self.until {
            self.stopped = Some("the call's time was running out");
            self.done = true;
            return Ok(());
        }
        let budget = &self.ctx.budget;
        let chunk = self
            .ctx
            .broker
            .read(ReadRequest::new(&self.path, budget.output_bytes).at(self.offset))
            .await
            .map_err(orrery_ext_api::BrokerError::into_outcome)?;
        // A host that sends no `result_bytes` is older, and reads the start of
        // the file whatever the offset: a second piece would be the first again.
        if budget.result_bytes.is_none() && !chunk.eof {
            self.stopped = Some("the rest needs a newer Orrery");
        }
        self.done = chunk.eof || self.stopped.is_some() || chunk.bytes.is_empty();
        self.offset += chunk.bytes.len() as u64;
        self.piece = chunk.bytes;
        Ok(())
    }

    /// Go past the end of the line at hand. `false`: the file ended first.
    async fn pass(&mut self) -> Result<bool, Outcome> {
        loop {
            let rest = &self.piece[self.at..];
            if let Some(n) = rest.iter().position(|b| *b == b'\n') {
                self.at += n + 1;
                return Ok(true);
            }
            self.at = self.piece.len();
            if self.done {
                return Ok(false);
            }
            self.fill().await?;
        }
    }

    /// Go to line `from` without holding the ones before it.
    pub(crate) async fn skip_to(&mut self, from: u64) -> Result<(), Outcome> {
        while self.number + 1 < from && self.more().await? {
            self.number += 1;
            self.pass().await?;
        }
        Ok(())
    }

    /// Whether there is a byte after what was given out.
    async fn more(&mut self) -> Result<bool, Outcome> {
        while self.at == self.piece.len() {
            if self.done {
                return Ok(false);
            }
            self.fill().await?;
        }
        Ok(true)
    }

    /// The next line, or `None` after the last one.
    pub(crate) async fn next(&mut self) -> Result<Option<Line>, Outcome> {
        if self.inside {
            self.inside = false;
            self.pass().await?;
        }
        let mut bytes = Vec::new();
        while self.more().await? {
            let rest = &self.piece[self.at..];
            let end = rest.iter().position(|b| *b == b'\n');
            let room = MAX_LINE - bytes.len();
            // Its end is not counted in what a line may hold.
            self.inside = end.unwrap_or(rest.len()) > room;
            let taken = if self.inside {
                room
            } else {
                end.map_or(rest.len(), |n| n + 1)
            };
            bytes.extend_from_slice(&rest[..taken]);
            self.at += taken;
            if self.inside || end.is_some() {
                break;
            }
        }
        if bytes.is_empty() {
            return Ok(None);
        }
        self.number += 1;
        Ok(Some(Line {
            number: self.number,
            bytes,
            cut: self.inside,
        }))
    }

    /// How many lines the file has, when its end is in the piece already read.
    pub(crate) fn total(&self) -> Option<u64> {
        if !self.done || self.stopped.is_some() {
            return None;
        }
        let mut rest = &self.piece[self.at..];
        if self.inside {
            let end = rest.iter().position(|b| *b == b'\n');
            rest = end.map_or(&[], |n| &rest[n + 1..]);
        }
        let ends = rest.iter().filter(|b| **b == b'\n').count() as u64;
        Some(self.number + ends + u64::from(rest.last().is_some_and(|b| *b != b'\n')))
    }

    /// What to say when everything that was read was given out, and the file
    /// goes on.
    pub(crate) fn cut_short(&self) -> Option<String> {
        self.stopped
            .filter(|_| self.at == self.piece.len())
            .map(|why| format!("only the first {} bytes were read: {why}", self.offset))
    }
}
