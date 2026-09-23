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

use orrery_client::{SurfaceView, TurnView};

use crate::testing::as_surface;
use crate::theme::Theme;
use crate::widgets;
use crate::widgets::pixel::{self, AgentState, PIN_COLS, PIN_ROWS};

/// The gutter prose is drawn behind: the mark, then a space.
const GUTTER: u16 = 2;

/// The mark's gutter: the mark, then a space.
const MARK_GUTTER: u16 = PIN_COLS + 1;

/// The state's words: its title, then the dim line under it. The mark is
/// exactly as tall, and sits beside them.
const WORDS: u16 = 2;
const _: () = assert!(PIN_ROWS == WORDS);

/// The agent's state, pinned to the last element of the live turn.
#[derive(Clone, Debug)]
pub struct Pin {
    /// Which of the design's states.
    pub state: AgentState,
    /// How far into its animation.
    pub ms: u64,
    /// What it is doing: `thinking · 3s`.
    pub title: String,
    /// The dim line under it.
    pub detail: String,
    /// The title's colour.
    pub style: ratatui::style::Style,
    /// Whether the pixel mark is drawn; without it the words lead with a
    /// spinner glyph instead.
    pub marked: bool,
}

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
        self.render_pinned(turn, prompt, None, area, buf, theme);
    }

    /// The same, with the agent's state pinned to the last thing in the turn:
    /// its words under that element, and its mark in the gutter on their
    /// left, at the element's foot. With a pin the view follows the tail, so
    /// the newest line and the mark under it are always on screen.
    pub fn render_pinned(
        &self,
        turn: Option<&TurnView>,
        prompt: Option<&str>,
        pin: Option<&Pin>,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
    ) {
        let Some(pin) = pin else {
            self.draw(turn, prompt, None, area, buf, theme);
            return;
        };
        let total = Self::height_pinned(turn, prompt, pin, area.width);
        if total <= area.height {
            self.draw(turn, prompt, Some(pin), area, buf, theme);
            return;
        }
        // Draw it all off screen, then show the bottom of it.
        let full = Rect {
            y: 0,
            height: total,
            ..area
        };
        let mut off = Buffer::empty(full);
        self.draw(turn, prompt, Some(pin), full, &mut off, theme);
        let skip = total - area.height;
        for row in 0..area.height {
            for col in area.x..area.x.saturating_add(area.width) {
                buf[(col, area.y + row)] = off[(col, skip + row)].clone();
            }
        }
    }

    /// Rows the turn takes with a pin on its last element: what a thread
    /// that lays turns out one under another needs to know.
    #[must_use]
    pub fn measure_pinned(
        turn: Option<&TurnView>,
        prompt: Option<&str>,
        pin: &Pin,
        width: u16,
    ) -> u16 {
        Self::height_pinned(turn, prompt, pin, width)
    }

    fn height_pinned(turn: Option<&TurnView>, prompt: Option<&str>, pin: &Pin, width: u16) -> u16 {
        let echo = u16::try_from(prompt_lines(prompt, width).len()).unwrap_or(u16::MAX);
        let views = turn.map_or(&[][..], |t| t.surfaces.as_slice());
        let (last, rest) = match views.split_last() {
            Some((last, rest)) => (Some(last), rest),
            None => (None, views),
        };
        let above = rest
            .iter()
            .map(|view| surface_height(&as_surface(view), width))
            .fold(echo, u16::saturating_add);
        above.saturating_add(pinned_height(last, pin, width))
    }

    fn draw(
        &self,
        turn: Option<&TurnView>,
        prompt: Option<&str>,
        pin: Option<&Pin>,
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
        let views = turn.map_or(&[][..], |t| t.surfaces.as_slice());
        let (pinned, rest) = match (pin, views.split_last()) {
            (Some(_), Some((last, rest))) => (Some(last), rest),
            _ => (None, views),
        };
        for view in rest {
            if y >= bottom {
                return;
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
            let at = Rect {
                x,
                y,
                width,
                height: want,
            };
            self.draw_surface(view, &surface, at, buf, theme);
            y = y.saturating_add(want);
        }
        let Some(pin) = pin else { return };
        if y >= bottom {
            return;
        }
        let block = Rect {
            y,
            height: bottom - y,
            ..area
        };
        // The column right of the gutter: the last element, then the state's
        // words under it. Without the mark, the column is the whole width.
        // The mark sits at the block's foot, beside the words, so a long
        // reply does not carry it off the top.
        let column = if pin.marked {
            let foot = y
                .saturating_add(pinned_height(pinned, pin, area.width))
                .saturating_sub(PIN_ROWS)
                .max(y);
            let at = Rect {
                y: foot,
                height: bottom.saturating_sub(foot),
                ..block
            };
            pixel::mark_small(pin.state, pin.ms, at, buf);
            Rect {
                x: area.x.saturating_add(MARK_GUTTER),
                width: area.width.saturating_sub(MARK_GUTTER).max(1),
                ..block
            }
        } else {
            block
        };
        let mut y = column.y;
        if let Some(view) = pinned {
            let surface = as_surface(view);
            let want = widgets::measure(&surface, column.width).min(bottom - y);
            let at = Rect {
                y,
                height: want,
                ..column
            };
            self.draw_surface(view, &surface, at, buf, theme);
            y = y.saturating_add(want);
        }
        let words = Rect {
            y,
            height: bottom.saturating_sub(y),
            ..column
        };
        let width = usize::from(words.width);
        widgets::put(buf, words, 0, &widgets::elide(&pin.title, width), pin.style);
        widgets::put(buf, words, 1, &widgets::elide(&pin.detail, width), theme.muted());
    }

    /// Draw one surface of the turn, with the live cursor on a question and
    /// the field being answered: also what the dock draws (decision 0004).
    pub(crate) fn draw_surface(
        &self,
        view: &SurfaceView,
        surface: &orrery_proto::Surface,
        at: Rect,
        buf: &mut Buffer,
        theme: &Theme,
    ) {
        match &surface.kind {
            // A question is attributed to whoever asked it. A consent
            // prompt is not a surface at all; it is the client's chrome.
            orrery_proto::SurfaceKind::Question { .. } => {
                widgets::question::render_attributed(
                    surface,
                    Some(&view.id),
                    &self.selection,
                    at,
                    buf,
                    theme,
                );
            }
            orrery_proto::SurfaceKind::Form { .. } => {
                widgets::form::render_at(surface, self.field, at, buf, theme);
            }
            orrery_proto::SurfaceKind::Stack { .. } => widgets::stack::render_live(
                surface,
                Some((&self.selection, self.field)),
                at,
                buf,
                theme,
            ),
            _ => widgets::render(surface, at, buf, theme),
        }
    }
}

/// Rows one surface takes in the turn, prose behind its gutter mark.
fn surface_height(surface: &orrery_proto::Surface, width: u16) -> u16 {
    if is_prose(surface) {
        widgets::measure(surface, width.saturating_sub(GUTTER).max(1))
    } else {
        widgets::measure(surface, width)
    }
}

/// Rows the pinned block takes: the last element, then the state's two lines,
/// which the mark is as tall as.
fn pinned_height(last: Option<&SurfaceView>, pin: &Pin, width: u16) -> u16 {
    let column = if pin.marked {
        width.saturating_sub(MARK_GUTTER).max(1)
    } else {
        width
    };
    let element = last.map_or(0, |view| widgets::measure(&as_surface(view), column));
    element.saturating_add(WORDS)
}
