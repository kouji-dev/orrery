//! The live region: the turn in flight, and nothing else.
//!
//! Everything here is redrawn at the frame budget. Everything in scrollback is
//! not redrawn at all. That split is the whole design (§6.4): a settled turn
//! costs nothing per frame and keeps the terminal's own selection, while the
//! turn being streamed is a normal ratatui viewport.
//!
//! # How a turn reads
//!
//! The way a person reads a transcript: what they asked, then what came back.
//! The prompt is echoed as `> …` above the turn, and prose from the model is
//! marked `⏺` in the gutter — the same two marks in the live region and in
//! scrollback, so a turn does not change shape when it settles.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use orrery_client::TurnView;

use crate::testing::as_surface;
use crate::theme::Theme;
use crate::widgets;

/// The gutter prose is drawn behind: the mark, then a space.
const GUTTER: u16 = 2;

/// How layout and state reach the live region.
#[derive(Clone, Debug, Default)]
pub struct LiveRegion {
    /// Which choice the cursor is on, for the turn's question surface.
    pub selection: widgets::question::Selection,
    /// Which field a degraded form is on.
    pub field: usize,
}

/// The lines a prompt echo takes at this width.
fn prompt_lines(prompt: Option<&str>, width: u16) -> Vec<String> {
    let Some(prompt) = prompt.filter(|p| !p.trim().is_empty()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (n, line) in widgets::wrap(prompt.trim_end(), width.saturating_sub(GUTTER).max(1))
        .into_iter()
        .enumerate()
    {
        let mark = if n == 0 { "> " } else { "  " };
        out.push(format!("{mark}{line}"));
    }
    // A blank line between what was asked and what came back.
    out.push(String::new());
    out
}

/// Whether a surface is prose that gets the gutter mark.
fn is_prose(surface: &orrery_proto::Surface) -> bool {
    matches!(surface.kind, orrery_proto::SurfaceKind::Markdown { .. })
}

impl LiveRegion {
    /// How many rows the turn's surfaces want at this width.
    #[must_use]
    pub fn measure(turn: Option<&TurnView>, width: u16) -> u16 {
        Self::measure_with(turn, None, width)
    }

    /// The same, with the prompt that started it echoed above.
    #[must_use]
    pub fn measure_with(turn: Option<&TurnView>, prompt: Option<&str>, width: u16) -> u16 {
        let echo = u16::try_from(prompt_lines(prompt, width).len()).unwrap_or(u16::MAX);
        let Some(turn) = turn else { return echo };
        turn.surfaces
            .iter()
            .map(|view| {
                let surface = as_surface(view);
                if is_prose(&surface) {
                    widgets::measure(&surface, width.saturating_sub(GUTTER).max(1))
                } else {
                    widgets::measure(&surface, width)
                }
            })
            .fold(echo, u16::saturating_add)
    }

    /// Draw the turn's surfaces, top-aligned, clipped to `area`.
    pub fn render(&self, turn: Option<&TurnView>, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.render_with(turn, None, area, buf, theme);
    }

    /// The same, with the prompt that started it echoed above.
    pub fn render_with(
        &self,
        turn: Option<&TurnView>,
        prompt: Option<&str>,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
    ) {
        let mut y = area.y;
        let bottom = area.y.saturating_add(area.height);
        for line in prompt_lines(prompt, area.width) {
            if y >= bottom {
                return;
            }
            widgets::put(
                buf,
                Rect {
                    y,
                    height: 1,
                    ..area
                },
                0,
                &line,
                theme.muted(),
            );
            y += 1;
        }
        let Some(turn) = turn else { return };
        for view in &turn.surfaces {
            if y >= bottom {
                break;
            }
            let surface = as_surface(view);
            let prose = is_prose(&surface);
            let (x, width) = if prose {
                (
                    area.x.saturating_add(GUTTER),
                    area.width.saturating_sub(GUTTER).max(1),
                )
            } else {
                (area.x, area.width)
            };
            let want = widgets::measure(&surface, width).min(bottom - y);
            let at = Rect {
                x,
                y,
                width,
                height: want,
            };
            if prose && want > 0 {
                widgets::put(
                    buf,
                    Rect {
                        x: area.x,
                        y,
                        width: GUTTER,
                        height: 1,
                    },
                    0,
                    "⏺",
                    theme.text(None),
                );
            }
            match &surface.kind {
                // A question is attributed to whoever asked it. A consent
                // prompt is not a surface at all; it is the client's chrome.
                orrery_proto::SurfaceKind::Question { .. } => {
                    widgets::question::render_attributed(
                        &surface,
                        Some(&view.id),
                        &self.selection,
                        at,
                        buf,
                        theme,
                    );
                }
                orrery_proto::SurfaceKind::Form { .. } => {
                    widgets::form::render_at(&surface, self.field, at, buf, theme);
                }
                orrery_proto::SurfaceKind::Stack { .. } => widgets::stack::render_live(
                    &surface,
                    Some((&self.selection, self.field)),
                    at,
                    buf,
                    theme,
                ),
                _ => widgets::render(&surface, at, buf, theme),
            }
            y = y.saturating_add(want);
        }
    }
}
