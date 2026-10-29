//! A cloud session's setup and live changes (platform plan 07, decision
//! 0046 §3, §6), drawn just above the input.
//!
//! The rows are `orrery_cells::session`'s, the same as every other client's.
//! The changes come off the store (`changes`); the setup progress does not —
//! the store ignores `orrery.session.setup` — so this client folds each body
//! into a [`SetupView`] as the frame goes by. A plain local session has
//! neither, and nothing is drawn.

use orrery_agui::{AguiEvent, Frame};
use orrery_cells::session::{ChangesView, SETUP_EVENT, changes_lines, git_outcome, setup_lines};
use orrery_cells::{Line, res, sp, t};
use orrery_proto::ChangeKind;

use super::App;

impl App {
    /// Fold a setup event in. Returns whether it was one.
    pub(super) fn note_setup(&mut self, frame: &Frame) -> bool {
        match &frame.event {
            AguiEvent::Custom { name, value } if name == SETUP_EVENT => {
                self.setup.apply(value);
                true
            }
            _ => false,
        }
    }

    /// Whether the setup block is still moving (its spinner, its blink).
    pub(super) fn setup_moving(&self) -> bool {
        self.setup.visible && self.setup.busy()
    }

    /// The setup block then the changes block, at most `cap` rows between
    /// them. Setup comes first: it is what the person waits on.
    pub(crate) fn session_rows(&self, w: usize, cap: usize) -> Vec<Line> {
        let m = self.kind().mono();
        let mut setup = setup_lines(&self.setup, w, m);
        // A message sent while the container comes up waits for it (decision
        // 0046 §3): say so, rather than letting it vanish until the turn starts.
        if !setup.is_empty() && self.setup.busy() {
            for line in self.typed.iter().take(1) {
                setup.extend(res(
                    &format!("queued: {line} · runs once setup is ready"),
                    w,
                    "d",
                    false,
                ));
            }
        }
        let mut rows = cap_tail(setup, cap);
        let left = cap.saturating_sub(rows.len());
        if let Some(changes) = &self.store.state().changes {
            let view = ChangesView {
                changes: Some(changes.clone()),
                machine: None,
                git: git_outcome(&self.store.state().turns),
            };
            let files = changes
                .files
                .iter()
                .filter(|f| f.kind != ChangeKind::Clean)
                .count();
            rows.extend(cap_changes(changes_lines(&view, w, m), left, files));
        }
        rows
    }

    /// The most rows the session blocks take out of `rows` of free space:
    /// half, so the turn in flight keeps the rest.
    pub(crate) fn session_cap(rows: usize) -> usize {
        rows / 2
    }
}

/// The setup block cut to `max` rows: its head, then the newest of the rest.
fn cap_tail(rows: Vec<Line>, max: usize) -> Vec<Line> {
    if rows.len() <= max {
        return rows;
    }
    if max == 0 {
        return Vec::new();
    }
    let mut it = rows.into_iter();
    let head = it.next();
    let rest: Vec<Line> = it.collect();
    let skip = rest.len().saturating_sub(max - 1);
    head.into_iter()
        .chain(rest.into_iter().skip(skip))
        .collect()
}

/// The changes block cut to `max` rows: its head, the first files, and
/// `… n more` for the files that did not fit.
fn cap_changes(rows: Vec<Line>, max: usize, files: usize) -> Vec<Line> {
    if rows.len() <= max {
        return rows;
    }
    match max {
        0 => Vec::new(),
        1 => rows.into_iter().take(1).collect(),
        _ => {
            let shown = max - 2;
            let mut o: Vec<Line> = rows.into_iter().take(1 + shown).collect();
            o.push(vec![
                sp(2),
                t(format!("… {} more", files.saturating_sub(shown)), "d"),
            ]);
            o
        }
    }
}
