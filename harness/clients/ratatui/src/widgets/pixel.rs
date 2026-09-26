//! The design's pixel mark and wordmark, drawn in a terminal.
//!
//! Everything drawn here comes from [`super::pixel_frames`], which is generated
//! from `design/ADE/orrery-pixel.js` — the same engine `design/Orrery Marks.html`
//! draws its "Agent states" and "In a terminal" sections with. Nothing is
//! re-drawn by hand here, so the TUI shows exactly what the design sheet does.
//!
//! One cell is two pixels stacked: `▀` in the top pixel's colour on the bottom
//! pixel's. Transparent pixels are the terminal's own background. A 13 px
//! sprite with its 1 px motion margin is 15 columns by 8 rows.
//!
//! Beside a message the mark is packed small: the same frames pooled to 7 × 7
//! dots, as braille, 4 columns by 2 rows — the height of the two lines of
//! words it sits beside.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::pixel_frames::{self as frames, Anim, Still};

/// What the agent is doing, as the design names its states.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AgentState {
    /// Ready. Static mark; the core blinks every three seconds.
    Idle,
    /// Connecting or booting: the pen traces the curve, as in the splash.
    Loading,
    /// The model is reasoning: a comet orbits the dimmed curve.
    Thinking,
    /// Running tools or commands: light chases round the petals.
    Executing,
    /// Needs a human: approval or a question. Dims, bobs, amber core.
    Waiting,
    /// The turn finished: green sweeps along the curve, a hop, then holds.
    Done,
    /// Failed or interrupted: a shake, a torn frame, the core goes out.
    Error,
}

impl AgentState {
    /// Its animation.
    #[must_use]
    pub fn anim(self) -> &'static Anim {
        match self {
            AgentState::Idle => &frames::IDLE,
            AgentState::Loading => &frames::LOADING,
            AgentState::Thinking => &frames::THINKING,
            AgentState::Executing => &frames::EXECUTING,
            AgentState::Waiting => &frames::WAITING,
            AgentState::Done => &frames::DONE,
            AgentState::Error => &frames::ERROR,
        }
    }

    /// Its animation pooled for a text line: the same frames, at the same
    /// speed, [`frames::SMALL`] dots a side.
    #[must_use]
    pub fn small(self) -> &'static Anim {
        match self {
            AgentState::Idle => &frames::SMALL_IDLE,
            AgentState::Loading => &frames::SMALL_LOADING,
            AgentState::Thinking => &frames::SMALL_THINKING,
            AgentState::Executing => &frames::SMALL_EXECUTING,
            AgentState::Waiting => &frames::SMALL_WAITING,
            AgentState::Done => &frames::SMALL_DONE,
            AgentState::Error => &frames::SMALL_ERROR,
        }
    }

    /// Its animation on a light palette (paper): the design's light frames.
    #[must_use]
    pub fn anim_on(self, light: bool) -> &'static Anim {
        if !light {
            return self.anim();
        }
        match self {
            AgentState::Idle => &frames::LIGHT_IDLE,
            AgentState::Loading => &frames::LIGHT_LOADING,
            AgentState::Thinking => &frames::LIGHT_THINKING,
            AgentState::Executing => &frames::LIGHT_EXECUTING,
            AgentState::Waiting => &frames::LIGHT_WAITING,
            AgentState::Done => &frames::LIGHT_DONE,
            AgentState::Error => &frames::LIGHT_ERROR,
        }
    }

    /// How long one full cycle of it lasts.
    #[must_use]
    pub fn cycle_ms(self) -> u64 {
        let anim = self.anim();
        anim.frames.len() as u64 * 1000 / u64::from(anim.fps.max(1))
    }
}

/// Columns and terminal rows the state mark takes.
pub const MARK_COLS: u16 = (frames::SIZE + 2) as u16;
/// See [`MARK_COLS`].
pub const MARK_ROWS: u16 = (frames::SIZE + 3) as u16 / 2;

fn rgb(pixel: u32) -> Color {
    Color::Rgb(
        ((pixel >> 16) & 0xff) as u8,
        ((pixel >> 8) & 0xff) as u8,
        (pixel & 0xff) as u8,
    )
}

/// Draw rows of palette keys at the top left of `area`, two pixel rows per
/// terminal row, clipped to it.
pub fn paint(rows: &[&str], palette: &[u32], area: Rect, buf: &mut Buffer) {
    let colour = |row: Option<&&str>, x: usize| -> Option<u32> {
        let key = row?.as_bytes().get(x).copied()?;
        if key == b'.' {
            return None;
        }
        palette.get(usize::from(key.wrapping_sub(b'a'))).copied()
    };
    let height = u16::try_from(rows.len().div_ceil(2)).unwrap_or(u16::MAX);
    let width = u16::try_from(rows.first().map_or(0, |r| r.len())).unwrap_or(u16::MAX);
    for cy in 0..height.min(area.height) {
        for cx in 0..width.min(area.width) {
            let (x, y) = (usize::from(cx), usize::from(cy) * 2);
            let (symbol, style) = match (colour(rows.get(y), x), colour(rows.get(y + 1), x)) {
                (Some(t), Some(b)) => ("▀", Style::default().fg(rgb(t)).bg(rgb(b))),
                (Some(t), None) => ("▀", Style::default().fg(rgb(t))),
                (None, Some(b)) => ("▄", Style::default().fg(rgb(b))),
                (None, None) => continue,
            };
            if let Some(cell) = buf.cell_mut((area.x + cx, area.y + cy)) {
                cell.set_symbol(symbol).set_style(style);
            }
        }
    }
}

/// Columns and terminal rows the state mark takes packed small: the 13 px
/// frames pooled to 7 × 7 dots, as braille, two by four dots to a cell. Two
/// lines tall, the height of the state's two lines of words beside it: what
/// sits beside a message, as a spinner would.
pub const PIN_COLS: u16 = frames::SMALL.div_ceil(2) as u16;
/// See [`PIN_COLS`].
pub const PIN_ROWS: u16 = frames::SMALL.div_ceil(4) as u16;

/// The braille bit of each pixel in a cell, by `[row][column]`.
const BRAILLE: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// How bright a colour reads, `0..=2550`.
fn luma(pixel: u32) -> u64 {
    u64::from(((pixel >> 16) & 0xff) * 3 + ((pixel >> 8) & 0xff) * 6 + (pixel & 0xff))
}

/// Draw rows of palette keys at the top left of `area` as braille, a 2×4
/// block of pixels per cell, clipped to it.
///
/// A braille cell has one colour, so it takes the colour its lit pixels
/// are most of, weighted by how bright each is — as the frames were pooled:
/// the comet, a lit petal or the core carries its cell over the dimmed curve.
pub fn paint_small(rows: &[&str], palette: &[u32], area: Rect, buf: &mut Buffer) {
    /// What every lit pixel counts for before its brightness: a quarter of white's.
    const FLOOR: u64 = 2550 * 2550 / 4;
    let key = |x: usize, y: usize| -> Option<u8> {
        let k = rows.get(y)?.as_bytes().get(x).copied()?;
        (k != b'.').then_some(k)
    };
    let colour = |k: u8| palette.get(usize::from(k.wrapping_sub(b'a'))).copied();
    let height = u16::try_from(rows.len().div_ceil(4)).unwrap_or(u16::MAX);
    let width = u16::try_from(rows.first().map_or(0, |r| r.len()).div_ceil(2)).unwrap_or(u16::MAX);
    for cy in 0..height.min(area.height) {
        for cx in 0..width.min(area.width) {
            let (x0, y0) = (usize::from(cx) * 2, usize::from(cy) * 4);
            let mut bits = 0u32;
            let mut weights: Vec<(u32, u64)> = Vec::new();
            for (dy, row) in BRAILLE.iter().enumerate() {
                for (dx, bit) in row.iter().enumerate() {
                    let Some(c) = key(x0 + dx, y0 + dy).and_then(colour) else {
                        continue;
                    };
                    bits |= bit;
                    let w = FLOOR + luma(c) * luma(c);
                    match weights.iter_mut().find(|(k, _)| *k == c) {
                        Some((_, n)) => *n += w,
                        None => weights.push((c, w)),
                    }
                }
            }
            let Some(&(fg, _)) = weights.iter().max_by_key(|&&(c, w)| (w, luma(c))) else {
                continue;
            };
            let glyph = char::from_u32(0x2800 + bits).unwrap_or(' ');
            if let Some(cell) = buf.cell_mut((area.x + cx, area.y + cy)) {
                cell.set_char(glyph).set_style(Style::default().fg(rgb(fg)));
            }
        }
    }
}

/// Draw the state mark `ms` into its animation, packed small.
pub fn mark_small(state: AgentState, ms: u64, area: Rect, buf: &mut Buffer) {
    let anim = state.small();
    paint_small(at(anim, ms), anim.palette, area, buf);
}

/// Draw the state mark at text size: two cells of one row (decision 0007,
/// the design's 2-cell mark), the 13 px frame pooled to 4 × 4 braille dots.
/// A dot is lit when enough of its pixels are; each cell takes the colour
/// its lit pixels are most of, weighted by brightness.
pub fn mark_tiny(state: AgentState, light: bool, ms: u64, area: Rect, buf: &mut Buffer) {
    const DOTS: usize = 4;
    let anim = state.anim_on(light);
    let rows = at(anim, ms);
    let palette = anim.palette;
    let key = |x: usize, y: usize| -> Option<u32> {
        let k = rows.get(y)?.as_bytes().get(x).copied()?;
        if k == b'.' {
            return None;
        }
        palette.get(usize::from(k.wrapping_sub(b'a'))).copied()
    };
    let n = frames::SIZE;
    let span = |d: usize| (1 + d * n / DOTS, 1 + (d + 1) * n / DOTS);
    for cx in 0..2u16.min(area.width) {
        let mut bits = 0u32;
        let mut weights: Vec<(u32, u64)> = Vec::new();
        for (dy, bits_row) in BRAILLE.iter().enumerate().take(DOTS) {
            for (ddx, bit) in bits_row.iter().enumerate() {
                let dx = usize::from(cx) * 2 + ddx;
                let ((x0, x1), (y0, y1)) = (span(dx), span(dy));
                let (mut lit, mut all) = (0u32, 0u32);
                for y in y0..y1 {
                    for x in x0..x1 {
                        all += 1;
                        if let Some(c) = key(x, y) {
                            lit += 1;
                            let w = luma(c) * luma(c) + 1;
                            match weights.iter_mut().find(|(k, _)| *k == c) {
                                Some((_, v)) => *v += w,
                                None => weights.push((c, w)),
                            }
                        }
                    }
                }
                if lit * 10 >= all * 3 {
                    bits |= bit;
                }
            }
        }
        let Some(&(fg, _)) = weights.iter().max_by_key(|&&(c, w)| (w, luma(c))) else {
            continue;
        };
        if bits == 0 {
            continue;
        }
        let glyph = char::from_u32(0x2800 + bits).unwrap_or(' ');
        if let Some(cell) = buf.cell_mut((area.x + cx, area.y)) {
            cell.set_char(glyph).set_style(Style::default().fg(rgb(fg)));
        }
    }
}

/// The frame of a state `ms` into it, looping.
#[must_use]
pub fn frame(state: AgentState, ms: u64) -> &'static [&'static str] {
    at(state.anim(), ms)
}

/// The frame of an animation `ms` into it, looping.
fn at(anim: &'static Anim, ms: u64) -> &'static [&'static str] {
    let n = anim.frames.len().max(1) as u64;
    let at = (ms * u64::from(anim.fps) / 1000) % n;
    anim.frames[usize::try_from(at).unwrap_or(0)]
}

/// Draw the state mark `ms` into its animation; `light` on a light palette.
pub fn mark(state: AgentState, light: bool, ms: u64, area: Rect, buf: &mut Buffer) {
    let anim = state.anim_on(light);
    paint(at(anim, ms), anim.palette, area, buf);
}

/// Draw a still: the wordmark.
pub fn still(still: &Still, area: Rect, buf: &mut Buffer) {
    paint(still.rows, still.palette, area, buf);
}

/// The small pixel wordmark, as the design pairs it with the 13 px mark.
#[must_use]
pub fn wordmark() -> &'static Still {
    &frames::WORDMARK_SM
}

/// Columns and terminal rows a still takes.
#[must_use]
pub fn cells(still: &Still) -> (u16, u16) {
    (
        u16::try_from(still.rows.first().map_or(0, |r| r.len())).unwrap_or(u16::MAX),
        u16::try_from(still.rows.len().div_ceil(2)).unwrap_or(u16::MAX),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_the_design_names_is_here() {
        let names: Vec<&str> = frames::STATES.iter().map(|a| a.name).collect();
        assert_eq!(
            names,
            ["idle", "loading", "thinking", "executing", "waiting", "done", "error"]
        );
        for anim in frames::STATES {
            for f in anim.frames {
                assert_eq!(f.len(), frames::SIZE + 2, "{} rows", anim.name);
                assert!(f.iter().all(|r| r.len() == frames::SIZE + 2), "{} cols", anim.name);
            }
        }
    }

    #[test]
    fn the_mark_is_fifteen_by_eight_and_floats_on_the_terminal() {
        assert_eq!((MARK_COLS, MARK_ROWS), (15, 8));
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 10));
        mark(AgentState::Idle, false, 0, Rect::new(0, 0, 20, 10), &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), " ", "the margin is transparent");
        let drawn = (0..8)
            .flat_map(|y| (0..15).map(move |x| (x, y)))
            .filter(|&(x, y)| buf[(x, y)].symbol() != " ")
            .count();
        assert!(drawn > 20, "the curve and core are drawn: {drawn}");
    }

    /// The design's light frames: the same states and sizes, the core in deep
    /// violet, and a mark drawn from them on paper.
    #[test]
    fn on_paper_the_mark_uses_the_design_s_light_frames() {
        let names: Vec<&str> = frames::LIGHT_STATES.iter().map(|a| a.name).collect();
        let dark: Vec<&str> = frames::STATES.iter().map(|a| a.name).collect();
        assert_eq!(names, dark);
        for (light, dark) in frames::LIGHT_STATES.iter().zip(frames::STATES) {
            assert_eq!(light.frames.len(), dark.frames.len(), "{}", light.name);
            assert!(light.frames.iter().all(|f| f.len() == frames::SIZE + 2));
        }
        assert!(frames::LIGHT_IDLE.palette.contains(&0x2b_1450), "the core is deep violet");
        assert!(!frames::LIGHT_IDLE.palette.contains(&0xff_ffff), "no white core on paper");
        assert_eq!(AgentState::Idle.anim_on(true).palette, frames::LIGHT_IDLE.palette);
        assert_eq!(AgentState::Idle.anim_on(false).palette, frames::IDLE.palette);
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 10));
        mark(AgentState::Idle, true, 0, Rect::new(0, 0, 20, 10), &mut buf);
        let drawn: Vec<Color> = (0..8)
            .flat_map(|y| (0..15).map(move |x| (x, y)))
            .flat_map(|p| [buf[p].fg, buf[p].bg])
            .collect();
        assert!(drawn.contains(&rgb(0xd4_2f7c)), "drawn in the light gradient");
        assert!(!drawn.contains(&rgb(0xff_5d9e)), "not the dark one");
    }

    #[test]
    fn packed_small_it_is_a_text_line_tall() {
        assert_eq!((PIN_COLS, PIN_ROWS), (4, 2));
        for (big, small) in frames::STATES.iter().zip(frames::SMALL_STATES) {
            assert_eq!((big.name, big.fps), (small.name, small.fps));
            assert_eq!(big.frames.len(), small.frames.len(), "{} frames", big.name);
            for f in small.frames {
                assert_eq!(f.len(), frames::SMALL, "{} rows", small.name);
                assert!(f.iter().all(|r| r.len() == frames::SMALL), "{} cols", small.name);
            }
        }
        let mut buf = Buffer::empty(Rect::new(0, 0, 8, 4));
        mark_small(AgentState::Idle, 0, Rect::new(0, 0, 8, 4), &mut buf);
        let drawn: Vec<(u16, u16)> = (0..4)
            .flat_map(|y| (0..8).map(move |x| (x, y)))
            .filter(|&(x, y)| buf[(x, y)].symbol() != " ")
            .collect();
        assert!(drawn.len() >= 6, "the curve and core are drawn: {drawn:?}");
        assert!(
            drawn.iter().all(|&(x, y)| x < PIN_COLS && y < PIN_ROWS),
            "and nothing outside it: {drawn:?}"
        );
    }

    #[test]
    fn the_comet_carries_its_cell_round_the_small_mark() {
        let white = Color::Rgb(0xff, 0xff, 0xff);
        let lit: std::collections::BTreeSet<(u16, u16)> = (0..30)
            .flat_map(|i| {
                let mut buf = Buffer::empty(Rect::new(0, 0, 4, 2));
                mark_small(AgentState::Thinking, i * 1000 / 12, Rect::new(0, 0, 4, 2), &mut buf);
                (0..2u16)
                    .flat_map(|y| (0..4u16).map(move |x| (x, y)))
                    .filter(|&(x, y)| buf[(x, y)].fg == white)
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(lit.len() >= 6, "white visits most cells in one orbit: {lit:?}");
    }

    #[test]
    fn states_animate_and_loop() {
        assert_ne!(frame(AgentState::Thinking, 0), frame(AgentState::Thinking, 200));
        let cycle = AgentState::Thinking.cycle_ms();
        assert_eq!(frame(AgentState::Thinking, 0), frame(AgentState::Thinking, cycle));
    }
}
