//! Getting frames out of the kernel and into whatever is drawing them.
//!
//! # Nothing here draws
//!
//! This module used to hold the two in-binary draw loops and a headless
//! scrollback built from a `ratatui::Buffer`, which is why the composition root
//! linked a renderer. Both are gone: a renderer is a contribution now, and what
//! is left is the adapter between a transport and
//! [`Frames`](orrery_client_host::Frames) — AG-UI events on one side, a trait
//! on the other, no renderer named on either.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md`, and
//! `harness/docs/plans/19-extension-seams.md` task C.

use std::collections::VecDeque;

use async_trait::async_trait;
use orrery_agui::{AguiEvent, Frame};
use orrery_client_host::Frames;
use orrery_transport::ClientStream;

/// Whether a frame is the end of a run: `RUN_FINISHED`, or a failed run's
/// `RUN_ERROR`, which is never followed by one (decision 0072).
#[must_use]
pub fn is_run_finished(frame: &Frame) -> bool {
    matches!(
        frame.event,
        AguiEvent::RunFinished { .. } | AguiEvent::RunError { .. }
    )
}

/// A hub subscription, as frames a renderer can read.
///
/// The batches survive: a hub that coalesces at a tick hands over everything it
/// has at once, and passing that through means a burst of text deltas costs one
/// draw rather than twenty. Flattening here would have moved the frame budget
/// into the renderer's lap.
pub struct HubFrames {
    stream: ClientStream,
    /// Whether the end of a run is the end of the frames.
    ///
    /// True for `run` and `attach`, which watch one turn. False for an
    /// interactive session, where the next prompt starts another.
    until_run_finished: bool,
    /// `run -p` whose main is woken by sub-agents' reports (decision 0032):
    /// how many runs there are once that is known, and how many ended so
    /// far. The frames end after that many.
    runs: Option<(tokio::sync::watch::Receiver<Option<usize>>, usize)>,
    done: bool,
    pending: VecDeque<Frame>,
}

impl HubFrames {
    /// Frames from this subscription.
    #[must_use]
    pub fn new(stream: ClientStream, until_run_finished: bool) -> Self {
        Self {
            stream,
            until_run_finished,
            runs: None,
            done: false,
            pending: VecDeque::new(),
        }
    }

    /// Frames of several runs in a row: they end after the `total`-th run
    /// has, `total` being sent once the last run is known (decision 0032 —
    /// `run -p` stays open for every sub-agent's report and main's answer).
    #[must_use]
    pub fn runs(stream: ClientStream, total: tokio::sync::watch::Receiver<Option<usize>>) -> Self {
        Self {
            runs: Some((total, 0)),
            ..Self::new(stream, false)
        }
    }

    /// The next batch off the transport, or nothing when there is no more.
    async fn pull(&mut self) -> Vec<Frame> {
        if self.done {
            return Vec::new();
        }
        if let Some((total, ended)) = &mut self.runs {
            loop {
                let known = *total.borrow();
                if known.is_some_and(|t| *ended >= t) {
                    self.done = true;
                    return Vec::new();
                }
                // Until the count is known, a run ending may have been the
                // last: wait for more frames or for the count, whichever
                // first. Once known, only frames are left to wait for.
                let batch = if known.is_some() {
                    self.stream.next_batch().await
                } else {
                    tokio::select! {
                        batch = self.stream.next_batch() => batch,
                        changed = total.changed() => {
                            if changed.is_err() {
                                self.done = true;
                                return Vec::new();
                            }
                            continue;
                        }
                    }
                };
                let Some(batch) = batch else {
                    self.done = true;
                    return Vec::new();
                };
                *ended += batch.iter().filter(|f| is_run_finished(f)).count();
                return batch;
            }
        }
        let Some(batch) = self.stream.next_batch().await else {
            self.done = true;
            return Vec::new();
        };
        // The whole batch is delivered even when the run ended inside it: a
        // frame the kernel emitted alongside `RunFinished` is a frame a reader
        // is owed.
        if self.until_run_finished && batch.iter().any(is_run_finished) {
            self.done = true;
        }
        batch
    }
}

#[async_trait]
impl Frames for HubFrames {
    async fn next_frame(&mut self) -> Option<Frame> {
        loop {
            if let Some(frame) = self.pending.pop_front() {
                return Some(frame);
            }
            let batch = self.pull().await;
            if batch.is_empty() {
                return None;
            }
            self.pending.extend(batch);
        }
    }

    async fn next_batch(&mut self) -> Vec<Frame> {
        if !self.pending.is_empty() {
            return self.pending.drain(..).collect();
        }
        self.pull().await
    }
}

/// Frames already in hand: a replay of stored turns.
pub struct VecFrames(VecDeque<Frame>);

impl VecFrames {
    /// These frames, then nothing.
    #[must_use]
    pub fn new(frames: Vec<Frame>) -> Self {
        Self(frames.into())
    }
}

#[async_trait]
impl Frames for VecFrames {
    async fn next_frame(&mut self) -> Option<Frame> {
        self.0.pop_front()
    }

    async fn next_batch(&mut self) -> Vec<Frame> {
        // All of it. A replay has no timing to respect, and drawing it one
        // frame at a time would repaint the live region once per stored event.
        self.0.drain(..).collect()
    }
}
