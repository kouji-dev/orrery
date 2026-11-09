//! Server-sent events, hand-rolled.
//!
//! The same push machine `orrery-ext-provider-anthropic` uses, and for the same
//! reason: an OpenAI-compatible endpoint uses none of what an SSE *library*
//! exists to provide — no `id:`, no `Last-Event-ID` resumption, no reconnection
//! — so what is left is a byte splitter.
//!
//! It is copied rather than shared because the two crates are separately
//! publishable extensions: `deps-check` rule 2 lets an extension reach core
//! only through a published crate, and a sixty-line splitter is not worth a
//! third one.

use orrery_provider::ProviderError;

/// One dispatched SSE frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SseEvent {
    /// The `event:` field, or `message` when the frame did not name one.
    /// OpenAI-compatible endpoints never name one.
    pub name: String,
    /// The `data:` fields, joined with newlines.
    pub data: String,
}

/// The most one event may hold, its lines together.
pub const MAX_FRAME: usize = 16 << 20;

/// Splits a byte stream into frames.
#[derive(Debug, Default)]
pub struct SseParser {
    /// Bytes not yet terminated by a newline. A frame may be split anywhere,
    /// including inside a UTF-8 sequence, so the buffer is bytes and decoding
    /// happens a whole line at a time.
    pending: Vec<u8>,
    name: Option<String>,
    data: String,
    open: bool,
}

impl SseParser {
    /// A parser with nothing buffered.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed bytes; get back whatever frames completed.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] when a line is not UTF-8 — a corrupt
    /// response rather than a transport hiccup, so it is terminal.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<SseEvent>, ProviderError> {
        let mut out = Vec::new();
        for byte in bytes {
            if *byte == b'\n' {
                let line = std::mem::take(&mut self.pending);
                let line = String::from_utf8(line).map_err(|e| {
                    ProviderError::BadRequest(format!("server-sent event is not UTF-8: {e}"))
                })?;
                if let Some(ev) = self.line(line.strip_suffix('\r').unwrap_or(&line)) {
                    out.push(ev);
                }
            } else {
                self.pending.push(*byte);
                // A line, or a frame, with no end in sight would grow without
                // limit: the stream is given up on, and the turn retries.
                if self.pending.len() + self.data.len() > MAX_FRAME {
                    return Err(ProviderError::Connection(format!(
                        "a server-sent event ran past {} MiB without ending; the stream was dropped",
                        MAX_FRAME >> 20
                    )));
                }
            }
        }
        Ok(out)
    }

    /// Dispatch a frame the stream ended without blank-lining.
    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut out = Vec::new();
        if !self.pending.is_empty() {
            let line = String::from_utf8_lossy(&std::mem::take(&mut self.pending)).into_owned();
            if let Some(ev) = self.line(line.strip_suffix('\r').unwrap_or(&line)) {
                out.push(ev);
            }
        }
        if let Some(ev) = self.dispatch() {
            out.push(ev);
        }
        out
    }

    fn line(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            return self.dispatch();
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, value) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => {
                self.name = Some(value.to_owned());
                self.open = true;
            }
            "data" => {
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(value);
                self.open = true;
            }
            _ => {}
        }
        None
    }

    fn dispatch(&mut self) -> Option<SseEvent> {
        if !self.open {
            return None;
        }
        self.open = false;
        Some(SseEvent {
            name: self.name.take().unwrap_or_else(|| "message".to_owned()),
            data: std::mem::take(&mut self.data),
        })
    }
}

#[cfg(test)]
mod frame_cap {
    #[test]
    fn an_endless_line_fails_instead_of_growing() {
        let mut p = super::SseParser::new();
        let chunk = vec![b'x'; 1 << 20];
        let mut failed = None;
        for _ in 0..20 {
            if let Err(e) = p.push(&chunk) {
                failed = Some(e);
                break;
            }
        }
        assert!(failed.is_some_and(|e| e.to_string().contains("MiB")));
    }
}
