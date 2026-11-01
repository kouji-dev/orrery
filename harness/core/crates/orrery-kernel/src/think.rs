//! Inline reasoning, moved out of the answer (decision 0005).
//!
//! Some models — local ones above all — write their reasoning into the answer
//! text, wrapped in `<think>…</think>`, instead of on a channel of its own.
//! Left alone, all of it lands in the answer: the one place it should not be.
//!
//! [`InlineThinking`] turns a `<think>` block at the **start** of a pass's text
//! into [`ModelEvent::ThinkingDelta`]s, whatever provider produced it. It is
//! chunk-split safe — `<th` in one delta and `ink>` in the next is still a tag
//! — and it never touches a tag that appears after the answer has begun: a
//! model explaining the `<think>` syntax is answering, not thinking.
//!
//! It is idempotent: running a split stream through it again changes nothing,
//! so the host's narrating wrapper and the kernel can both apply it.

use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use orrery_provider::{ModelEvent, ProviderError};

const OPEN: &str = "<think>";
const CLOSE: &str = "</think>";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// No answer text yet: a `<think>` may still open.
    Start,
    /// Inside the block.
    Thinking,
    /// Just past `</think>`: the whitespace the model put after it is dropped.
    AfterClose,
    /// The answer has begun. Everything passes untouched.
    Answer,
}

/// The splitter's state for one pass.
#[derive(Clone, Debug)]
pub struct InlineThinking {
    mode: Mode,
    /// Text held back because it may be the start of a tag.
    held: String,
}

impl Default for InlineThinking {
    fn default() -> Self {
        Self::new()
    }
}

impl InlineThinking {
    /// A splitter at the start of a pass.
    #[must_use]
    pub fn new() -> Self {
        Self {
            mode: Mode::Start,
            held: String::new(),
        }
    }

    /// Feed one event; get back what it becomes, in order.
    pub fn feed(&mut self, event: ModelEvent) -> Vec<ModelEvent> {
        match event {
            ModelEvent::TextDelta { text } => self.text(&text),
            // Neither says anything about where the answer begins.
            ModelEvent::ThinkingDelta { .. }
            | ModelEvent::Started { .. }
            | ModelEvent::Usage { .. } => vec![event],
            // A tool call or the end ends the chance of a leading tag, and
            // whatever was held back goes out first, as what it was.
            other => {
                let mut out = self.flush();
                if self.mode == Mode::Start {
                    self.mode = Mode::Answer;
                }
                out.push(other);
                out
            }
        }
    }

    /// Whatever is still held back, once the stream has ended.
    pub fn flush(&mut self) -> Vec<ModelEvent> {
        if self.held.is_empty() {
            return Vec::new();
        }
        let held = std::mem::take(&mut self.held);
        match self.mode {
            Mode::Thinking => vec![ModelEvent::ThinkingDelta { text: held }],
            Mode::Start | Mode::AfterClose | Mode::Answer => {
                self.mode = Mode::Answer;
                vec![ModelEvent::TextDelta { text: held }]
            }
        }
    }

    fn text(&mut self, text: &str) -> Vec<ModelEvent> {
        let mut out = Vec::new();
        self.held.push_str(text);
        loop {
            match self.mode {
                Mode::Answer => {
                    if !self.held.is_empty() {
                        out.push(ModelEvent::TextDelta {
                            text: std::mem::take(&mut self.held),
                        });
                    }
                    return out;
                }
                Mode::Start => {
                    let body = self.held.trim_start();
                    if body.is_empty() {
                        return out;
                    }
                    if let Some(rest) = body.strip_prefix(OPEN) {
                        self.held = rest.to_owned();
                        self.mode = Mode::Thinking;
                    } else if OPEN.starts_with(body) {
                        // `<thi` so far: wait for the rest.
                        return out;
                    } else {
                        self.mode = Mode::Answer;
                    }
                }
                Mode::Thinking => {
                    if let Some(at) = self.held.find(CLOSE) {
                        let thought = self.held[..at].to_owned();
                        self.held = self.held[at + CLOSE.len()..].to_owned();
                        if !thought.is_empty() {
                            out.push(ModelEvent::ThinkingDelta { text: thought });
                        }
                        self.mode = Mode::AfterClose;
                    } else {
                        // Keep back only what could be the start of `</think>`.
                        let keep = partial_suffix(&self.held, CLOSE);
                        let cut = self.held.len() - keep;
                        if cut > 0 {
                            let thought: String = self.held.drain(..cut).collect();
                            out.push(ModelEvent::ThinkingDelta { text: thought });
                        }
                        return out;
                    }
                }
                Mode::AfterClose => {
                    let body = self.held.trim_start();
                    if body.is_empty() {
                        self.held.clear();
                        return out;
                    }
                    self.held = body.to_owned();
                    self.mode = Mode::Answer;
                }
            }
        }
    }
}

/// How many bytes at the end of `text` are a proper prefix of `tag`.
fn partial_suffix(text: &str, tag: &str) -> usize {
    (1..tag.len())
        .rev()
        .find(|&n| {
            text.len() >= n
                && text.is_char_boundary(text.len() - n)
                && tag.starts_with(&text[text.len() - n..])
        })
        .unwrap_or(0)
}

/// A provider stream with any leading `<think>` block moved into reasoning.
#[must_use]
pub fn split_inline_thinking(
    stream: BoxStream<'static, Result<ModelEvent, ProviderError>>,
) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
    let state = std::sync::Arc::new(parking_lot::Mutex::new(InlineThinking::new()));
    let tail = state.clone();
    stream
        .flat_map(move |item| {
            let out: Vec<Result<ModelEvent, ProviderError>> = match item {
                Ok(event) => state.lock().feed(event).into_iter().map(Ok).collect(),
                Err(e) => {
                    let mut out: Vec<_> = state.lock().flush().into_iter().map(Ok).collect();
                    out.push(Err(e));
                    out
                }
            };
            futures_util::stream::iter(out)
        })
        .chain(
            futures_util::stream::once(async move { tail }).flat_map(|state| {
                futures_util::stream::iter(state.lock().flush().into_iter().map(Ok))
            }),
        )
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> ModelEvent {
        ModelEvent::TextDelta { text: t.into() }
    }
    fn thought(t: &str) -> ModelEvent {
        ModelEvent::ThinkingDelta { text: t.into() }
    }

    /// Run chunks through, then merge adjacent events of one kind.
    fn run(chunks: &[&str]) -> Vec<ModelEvent> {
        let mut s = InlineThinking::new();
        let mut out = Vec::new();
        for c in chunks {
            out.extend(s.feed(text(c)));
        }
        out.extend(s.flush());
        let mut merged: Vec<ModelEvent> = Vec::new();
        for e in out {
            match (merged.last_mut(), &e) {
                (Some(ModelEvent::TextDelta { text: a }), ModelEvent::TextDelta { text: b })
                | (
                    Some(ModelEvent::ThinkingDelta { text: a }),
                    ModelEvent::ThinkingDelta { text: b },
                ) => {
                    a.push_str(b);
                }
                _ => merged.push(e),
            }
        }
        merged
    }

    #[test]
    fn a_leading_block_becomes_reasoning() {
        assert_eq!(
            run(&["<think>plan it</think>\n\nThe answer."]),
            vec![thought("plan it"), text("The answer.")]
        );
    }

    #[test]
    fn a_tag_split_across_chunks_is_still_a_tag() {
        assert_eq!(
            run(&["  <th", "ink>pl", "an</th", "ink>", "\n", "Ans", "wer"]),
            vec![thought("plan"), text("Answer")]
        );
    }

    #[test]
    fn no_tag_passes_untouched() {
        assert_eq!(run(&["Hello", " world"]), vec![text("Hello world")]);
    }

    #[test]
    fn a_tag_after_the_answer_began_is_left_alone() {
        assert_eq!(
            run(&["Use ", "<think>x</think> to reason."]),
            vec![text("Use <think>x</think> to reason.")]
        );
    }

    #[test]
    fn an_unclosed_block_is_all_reasoning() {
        assert_eq!(
            run(&["<think>still going", " <"]),
            vec![thought("still going <")]
        );
    }

    #[test]
    fn a_lone_lt_that_is_not_a_tag_is_answer() {
        assert_eq!(run(&["<", "b>bold</b>"]), vec![text("<b>bold</b>")]);
    }

    #[test]
    fn it_is_idempotent() {
        let mut s = InlineThinking::new();
        let mut out = Vec::new();
        for e in run(&["<think>a</think>b"]) {
            out.extend(s.feed(e));
        }
        out.extend(s.flush());
        assert_eq!(out, vec![thought("a"), text("b")]);
    }

    #[test]
    fn a_tool_call_flushes_what_was_held() {
        let mut s = InlineThinking::new();
        let mut out = s.feed(text("<thi"));
        out.extend(s.feed(ModelEvent::Done {
            stop: orrery_provider::StopReason::EndTurn,
        }));
        assert_eq!(
            out,
            vec![
                text("<thi"),
                ModelEvent::Done {
                    stop: orrery_provider::StopReason::EndTurn
                }
            ]
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_stream_adapter_splits_and_flushes() {
        let events: Vec<Result<ModelEvent, ProviderError>> =
            vec![Ok(text("<think>a")), Ok(text("b</thi"))];
        let out: Vec<ModelEvent> =
            split_inline_thinking(futures_util::stream::iter(events).boxed())
                .map(|e| e.expect("ok"))
                .collect()
                .await;
        assert_eq!(out, vec![thought("a"), thought("b"), thought("</thi")]);
    }
}
