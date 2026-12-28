//! The pixel mark and wordmark, drawn in a terminal.
//!
//! The mark's frames come from the animation definition the host sends
//! (decision 0043; `orrery.ui.anim`), read through `orrery-anim`. This client
//! carries no frames of its own: until the definition arrives, the host's
//! built-in copy of it stands in (see [`crate::marks::def`]).
//!
//! One cell is two pixels stacked: `▀` in the top pixel's colour on the bottom
//! pixel's. Transparent pixels are the terminal's own background. A 13 px
//! sprite with its 1 px motion margin is 15 columns by 8 rows.
//!
//! Beside a message the mark is packed small: the same frames pooled to 7 × 7
//! dots, as braille, 4 columns by 2 rows — the height of the two lines of
//! words it sits beside.

use orrery_anim::Sprite;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

/// What the agent is doing, as the design names its states.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AgentState {
    /// Ready. The mark in grey, breathing; the banner at rest shows `static`.
    Idle,
    /// Connecting or booting: the ring draws itself, the planet pops in and orbits.
    Loading,
    /// The model is reasoning: the planet pulses.
    Thinking,
    /// Running tools or commands: the planet orbits the ring.
    Executing,
    /// Needs a human: approval or a question. Amber, a ripple off the planet.
    Waiting,
    /// The turn finished: green, the planet settles and pops, then holds.
    Done,
    /// Failed or interrupted: red, a shake every 2.4 s.
    Error,
}

impl AgentState {
    /// The state's name in the definition: `idle`, `thinking`, …
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            AgentState::Idle => "idle",
            AgentState::Loading => "loading",
            AgentState::Thinking => "thinking",
            AgentState::Executing => "executing",
            AgentState::Waiting => "waiting",
            AgentState::Done => "done",
            AgentState::Error => "error",
        }
    }

    /// The state a definition's name stands for; an unknown name is idle.
    #[must_use]
    pub fn named(name: &str) -> Self {
        match name {
            "loading" => AgentState::Loading,
            "thinking" => AgentState::Thinking,
            "executing" => AgentState::Executing,
            "waiting" => AgentState::Waiting,
            "done" => AgentState::Done,
            "error" => AgentState::Error,
            _ => AgentState::Idle,
        }
    }

    /// How long one full cycle of it lasts.
    #[must_use]
    pub fn cycle_ms(self) -> u64 {
        let def = crate::marks::def("orrery");
        // The pixel frames' own cycle: it is what plays when `done` and
        // `error` hold the live region for their one play. Rounded up, so the
        // cycle's end is past the last frame at a fractional fps.
        def.pixel
            .as_ref()
            .and_then(|p| p.themes.get("graphite")?.get(self.name()))
            .map_or(1000, |s| {
                (s.frames.len() as f64 * 1000.0 / s.fps.max(1.0)).ceil() as u64
            })
    }
}

/// Columns the state mark takes.
pub const MARK_COLS: u16 = 15;
/// Terminal rows the state mark takes.
pub const MARK_ROWS: u16 = 8;

fn rgb(pixel: u32) -> Color {
    Color::Rgb(
        ((pixel >> 16) & 0xff) as u8,
        ((pixel >> 8) & 0xff) as u8,
        (pixel & 0xff) as u8,
    )
}

/// Draw a sprite at the top left of `area`, two pixel rows per terminal row,
/// clipped to it.
pub fn paint_sprite(sprite: &Sprite, area: Rect, buf: &mut Buffer) {
    let height = u16::try_from(sprite.h.div_ceil(2)).unwrap_or(u16::MAX);
    let width = u16::try_from(sprite.w).unwrap_or(u16::MAX);
    for cy in 0..height.min(area.height) {
        for cx in 0..width.min(area.width) {
            let (x, y) = (usize::from(cx), usize::from(cy) * 2);
            let (symbol, style) = match (sprite.at(x, y), sprite.at(x, y + 1)) {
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

/// Columns the pooled mark takes beside a message.
pub const PIN_COLS: u16 = 4;
/// Terminal rows the pooled mark takes beside a message.
pub const PIN_ROWS: u16 = 2;

/// The braille bit of each pixel in a cell, by `[row][column]`.
const BRAILLE: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// How bright a colour reads, `0..=2550`.
fn luma(pixel: u32) -> u64 {
    u64::from(((pixel >> 16) & 0xff) * 3 + ((pixel >> 8) & 0xff) * 6 + (pixel & 0xff))
}

/// The bands a frame `m` pixels across is pooled by for a text line: the
/// centre pixel alone, then pairs outward from it, the motion margin folded
/// into the outermost pair. The mark stays symmetric about its core, and a
/// 15 px frame becomes 7 dots.
fn bands(m: usize) -> Vec<Vec<usize>> {
    let c = (m - 1) / 2;
    let mut out: Vec<Vec<usize>> = vec![vec![c]];
    let mut lo = c as isize - 2;
    while lo >= 1 {
        let l = lo as usize;
        out.insert(0, vec![l, l + 1]);
        out.push(vec![m - 2 - l, m - 1 - l]);
        lo -= 2;
    }
    let mut x = lo + 1;
    while x >= 0 {
        out[0].insert(0, x as usize);
        let last = out.len() - 1;
        out[last].push(m - 1 - x as usize);
        x -= 1;
    }
    out
}

/// A sprite pooled to a text line's dots: a dot is lit when any pixel under it
/// is, so the 1 px strokes survive; it takes the colour that covers it most,
/// weighted by how bright it is, so the planet wins over the ring around it.
#[must_use]
pub fn pool(sprite: &Sprite) -> Sprite {
    let b = bands(sprite.w.max(3));
    let n = b.len();
    let mut px = vec![None; n * n];
    for (dy, ys) in b.iter().enumerate() {
        for (dx, xs) in b.iter().enumerate() {
            let mut score: Vec<(u32, f64)> = Vec::new();
            for &y in ys {
                for &x in xs {
                    let Some(c) = sprite.at(x, y) else { continue };
                    let l = luma(c) as f64 / 2550.0;
                    let w = 0.25 + l * l;
                    match score.iter_mut().find(|(k, _)| *k == c) {
                        Some((_, s)) => *s += w,
                        None => score.push((c, w)),
                    }
                }
            }
            let mut best: Option<(u32, f64)> = None;
            for &(c, s) in &score {
                if best.is_none_or(|(_, bs)| s > bs) {
                    best = Some((c, s));
                }
            }
            px[dy * n + dx] = best.map(|(c, _)| c);
        }
    }
    Sprite { w: n, h: n, px }
}

/// Draw a pooled sprite as braille, a 2×4 block of dots per cell, clipped to
/// `area`.
///
/// A braille cell has one colour, so it takes the colour its lit dots are
/// most of, weighted by how bright each is.
pub fn paint_small(sprite: &Sprite, area: Rect, buf: &mut Buffer) {
    /// What every lit pixel counts for before its brightness: a quarter of white's.
    const FLOOR: u64 = 2550 * 2550 / 4;
    let height = u16::try_from(sprite.h.div_ceil(4)).unwrap_or(u16::MAX);
    let width = u16::try_from(sprite.w.div_ceil(2)).unwrap_or(u16::MAX);
    for cy in 0..height.min(area.height) {
        for cx in 0..width.min(area.width) {
            let (x0, y0) = (usize::from(cx) * 2, usize::from(cy) * 4);
            let mut bits = 0u32;
            let mut weights: Vec<(u32, u64)> = Vec::new();
            for (dy, row) in BRAILLE.iter().enumerate() {
                for (dx, bit) in row.iter().enumerate() {
                    let Some(c) = sprite.at(x0 + dx, y0 + dy) else {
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

/// Draw a sprite at text size: two cells of one row (decision 0007, the
/// design's 2-cell mark), the sprite pooled to 4 × 4 braille dots. A dot is
/// lit when enough of its pixels are; each cell takes the colour its lit
/// pixels are most of, weighted by brightness.
pub fn paint_tiny(sprite: &Sprite, area: Rect, buf: &mut Buffer) {
    const DOTS: usize = 4;
    // The sprite's motion margin is one pixel all round.
    let n = sprite.w.saturating_sub(2).max(DOTS);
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
                        if let Some(c) = sprite.at(x, y) {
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

/// The sprite of a state `ms` into it, on a light palette when `light`.
#[must_use]
pub fn frame(state: AgentState, light: bool, ms: u64) -> Option<Sprite> {
    let def = crate::marks::def("orrery");
    orrery_anim::pixel_for(
        &def,
        if light { "paper" } else { "graphite" },
        state.name(),
        ms,
    )
}

/// Draw the state mark `ms` into its animation; `light` on a light palette.
pub fn mark(state: AgentState, light: bool, ms: u64, area: Rect, buf: &mut Buffer) {
    if let Some(s) = frame(state, light, ms) {
        paint_sprite(&s, area, buf);
    }
}

/// Draw the state mark `ms` into its animation, packed small.
pub fn mark_small(state: AgentState, ms: u64, area: Rect, buf: &mut Buffer) {
    if let Some(s) = frame(state, false, ms) {
        paint_small(&pool(&s), area, buf);
    }
}

/// A still image: the wordmark.
pub struct Still {
    /// `0xRRGGBB` per palette key, `a` first.
    pub palette: &'static [u32],
    /// Top row first; `.` is transparent.
    pub rows: &'static [&'static str],
}

/// The pixel wordmark "Orrery", small (cap 5 px), as the design pairs it with
/// the 13 px mark. It is not an animation, so it is not in the definition.
pub const WORDMARK_SM: Still = Still {
    palette: &[0xa855f7, 0xe8ebf2],
    rows: &[
        ".aaa..........................",
        "a...a.b.bb.b.bb..bb..b.bb.b..b",
        "a...a.bb...bb...bbbb.bb...b..b",
        "a...a.b....b....b....b....b..b",
        ".aaa..b....b.....bbb.b.....bbb",
        ".............................b",
        "...........................bb.",
    ],
};

/// Draw a still: the wordmark.
pub fn still(still: &Still, area: Rect, buf: &mut Buffer) {
    let height = u16::try_from(still.rows.len().div_ceil(2)).unwrap_or(u16::MAX);
    let colour = |row: Option<&&str>, x: usize| -> Option<u32> {
        let key = row?.as_bytes().get(x).copied()?;
        if key == b'.' {
            return None;
        }
        still
            .palette
            .get(usize::from(key.wrapping_sub(b'a')))
            .copied()
    };
    let width = u16::try_from(still.rows.first().map_or(0, |r| r.len())).unwrap_or(u16::MAX);
    for cy in 0..height.min(area.height) {
        for cx in 0..width.min(area.width) {
            let (x, y) = (usize::from(cx), usize::from(cy) * 2);
            let (symbol, style) = match (
                colour(still.rows.get(y), x),
                colour(still.rows.get(y + 1), x),
            ) {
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

/// The small pixel wordmark.
#[must_use]
pub fn wordmark() -> &'static Still {
    &WORDMARK_SM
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

    const STATES: [AgentState; 7] = [
        AgentState::Idle,
        AgentState::Loading,
        AgentState::Thinking,
        AgentState::Executing,
        AgentState::Waiting,
        AgentState::Done,
        AgentState::Error,
    ];

    #[test]
    fn every_state_the_design_names_is_in_the_definition() {
        let def = crate::marks::def("orrery");
        let names: Vec<&str> = STATES.iter().map(|s| s.name()).collect();
        assert_eq!(
            names,
            [
                "idle",
                "loading",
                "thinking",
                "executing",
                "waiting",
                "done",
                "error"
            ]
        );
        for s in STATES {
            assert!(def.states.contains_key(s.name()), "{}", s.name());
            assert_eq!(AgentState::named(s.name()), s);
            for light in [false, true] {
                let sprite = frame(s, light, 0).unwrap_or_else(|| panic!("{}", s.name()));
                assert_eq!((sprite.w, sprite.h), (16, 16), "{}", s.name());
            }
        }
    }

    #[test]
    fn the_mark_is_fifteen_by_eight_and_floats_on_the_terminal() {
        assert_eq!((MARK_COLS, MARK_ROWS), (15, 8));
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 10));
        mark(
            AgentState::Idle,
            false,
            0,
            Rect::new(0, 0, 20, 10),
            &mut buf,
        );
        assert_eq!(buf[(0, 0)].symbol(), " ", "the margin is transparent");
        let drawn = (0..8)
            .flat_map(|y| (0..15).map(move |x| (x, y)))
            .filter(|&(x, y)| buf[(x, y)].symbol() != " ")
            .count();
        assert!(drawn > 20, "the ring and planet are drawn: {drawn}");
    }

    /// The light frames: the same states and sizes, the status colour paper's
    /// own, no white planet, and a mark drawn from them on paper.
    #[test]
    fn on_paper_the_mark_uses_the_light_frames() {
        let colours = |light| -> Vec<Color> {
            let mut buf = Buffer::empty(Rect::new(0, 0, 20, 10));
            mark(
                AgentState::Waiting,
                light,
                0,
                Rect::new(0, 0, 20, 10),
                &mut buf,
            );
            (0..8)
                .flat_map(|y| (0..15).map(move |x| (x, y)))
                .flat_map(|p| [buf[p].fg, buf[p].bg])
                .collect()
        };
        let (dark, light) = (colours(false), colours(true));
        assert!(light.contains(&rgb(0x85_5400)), "paper's amber");
        assert!(!light.contains(&rgb(0xd9_a441)), "not graphite's");
        assert!(dark.contains(&rgb(0xd9_a441)));
        assert!(dark.contains(&rgb(0xff_ffff)), "a white planet on graphite");
        assert!(!light.contains(&rgb(0xff_ffff)), "none on paper");
    }

    #[test]
    fn bands_pool_fifteen_pixels_to_seven_symmetric_dots() {
        let b = bands(15);
        assert_eq!(
            b,
            vec![
                vec![0, 1, 2],
                vec![3, 4],
                vec![5, 6],
                vec![7],
                vec![8, 9],
                vec![10, 11],
                vec![12, 13, 14]
            ]
        );
    }

    #[test]
    fn packed_small_it_is_a_text_line_tall() {
        assert_eq!((PIN_COLS, PIN_ROWS), (4, 2));
        for s in STATES {
            let pooled = pool(&frame(s, false, 0).unwrap());
            assert_eq!((pooled.w, pooled.h), (7, 7), "{}", s.name());
        }
        let mut buf = Buffer::empty(Rect::new(0, 0, 8, 4));
        mark_small(AgentState::Idle, 0, Rect::new(0, 0, 8, 4), &mut buf);
        let drawn: Vec<(u16, u16)> = (0..4)
            .flat_map(|y| (0..8).map(move |x| (x, y)))
            .filter(|&(x, y)| buf[(x, y)].symbol() != " ")
            .collect();
        assert!(drawn.len() >= 6, "the ring and planet are drawn: {drawn:?}");
        assert!(
            drawn.iter().all(|&(x, y)| x < PIN_COLS && y < PIN_ROWS),
            "and nothing outside it: {drawn:?}"
        );
    }

    #[test]
    fn the_planet_carries_its_cell_round_the_small_mark() {
        let white = Color::Rgb(0xff, 0xff, 0xff);
        let lit: std::collections::BTreeSet<(u16, u16)> = (0..16)
            .flat_map(|i| {
                let mut buf = Buffer::empty(Rect::new(0, 0, 4, 2));
                mark_small(
                    AgentState::Executing,
                    i * 1800 / 16 + 1,
                    Rect::new(0, 0, 4, 2),
                    &mut buf,
                );
                (0..2u16)
                    .flat_map(|y| (0..4u16).map(move |x| (x, y)))
                    .filter(|&(x, y)| buf[(x, y)].fg == white)
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(
            lit.len() >= 4,
            "white visits the cells round one orbit: {lit:?}"
        );
    }

    #[test]
    fn states_animate_and_loop() {
        assert_ne!(
            frame(AgentState::Executing, false, 0),
            frame(AgentState::Executing, false, 200)
        );
        let cycle = AgentState::Executing.cycle_ms();
        assert_eq!(
            frame(AgentState::Executing, false, 0),
            frame(AgentState::Executing, false, cycle)
        );
    }

    #[test]
    fn done_settles_and_holds() {
        // From the state's own cycle: the motion changed on 2026-11-10 and a
        // hard-coded 2,950 ms no longer fell inside it.
        let cycle = AgentState::Done.cycle_ms();
        let settled = frame(AgentState::Done, false, cycle);
        assert_ne!(frame(AgentState::Done, false, cycle / 2), settled);
        assert_eq!(frame(AgentState::Done, false, 60_000), settled);
    }

    #[test]
    fn tiny_is_two_braille_cells() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 4, 1));
        paint_tiny(
            &frame(AgentState::Idle, false, 0).unwrap(),
            Rect::new(0, 0, 2, 1),
            &mut buf,
        );
        assert!(buf[(0, 0)].symbol() != " " && buf[(1, 0)].symbol() != " ");
        assert_eq!(buf[(2, 0)].symbol(), " ");
    }
}
