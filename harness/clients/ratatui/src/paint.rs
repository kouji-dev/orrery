//! Rows of classed runs ([`orrery_cells`]) painted into a ratatui buffer.
//!
//! The elements decide what goes in every cell (decision 0007); this module
//! only says what each class looks like in a terminal, per theme:
//!
//! - **graphite** — the design's dark palette, in truecolor;
//! - **paper** — its light palette;
//! - **ansi-16** — the roles on the terminal's own sixteen colours;
//! - **mono** — no hue at all: ink, faint, bold, italic, underline, reverse.
//!
//! Classes cascade in the design stylesheet's order, so `b ac` is the accent
//! in bold and `chip er` is a chip. A character takes the cells the terminal
//! gives it ([`orrery_cells::cw`]): two for CJK and emoji.

use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};

use orrery_cells::{Fill, Item, Line, Seg};

/// The spinner's frames, 140 ms each.
pub const SPIN: [char; 6] = ['·', '✢', '✳', '∗', '✻', '✽'];

/// Which palette.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeKind {
    /// Dark, truecolor.
    #[default]
    Graphite,
    /// Light, truecolor.
    Paper,
    /// The terminal's sixteen colours.
    Ansi16,
    /// No colour.
    Mono,
}

impl ThemeKind {
    /// By its config name: `graphite`, `paper`, `ansi-16`, `mono`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "graphite" => ThemeKind::Graphite,
            "paper" => ThemeKind::Paper,
            "ansi-16" | "ansi16" => ThemeKind::Ansi16,
            "mono" => ThemeKind::Mono,
            _ => return None,
        })
    }

    /// Its config name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            ThemeKind::Graphite => "graphite",
            ThemeKind::Paper => "paper",
            ThemeKind::Ansi16 => "ansi-16",
            ThemeKind::Mono => "mono",
        }
    }

    /// Whether the elements are drawn in their mono form (`[words]` for
    /// marks).
    #[must_use]
    pub fn mono(self) -> bool {
        self == ThemeKind::Mono
    }
}

use crate::theme::{GRAPHITE, PAPER, Rgb};

fn rgb(c: u32) -> Color {
    Color::Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// `c` at `a` over `bg`: a translucent colour, flattened.
fn mix(c: u32, bg: u32, a: f32) -> u32 {
    let ch = |shift: u32| {
        let (x, y) = (((c >> shift) & 0xff) as f32, ((bg >> shift) & 0xff) as f32);
        ((y + (x - y) * a).round() as u32) & 0xff
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// How classes look in one theme.
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    /// The theme.
    pub kind: ThemeKind,
    /// The clock, for the spinner, blinking and the pixel mark.
    pub now_ms: u64,
    /// Paint the caret cell (otherwise only report where it is, for the
    /// terminal's own cursor).
    pub caret: bool,
    /// Reduced motion: nothing blinks, the spinner is one still `✻`. Read once from the
    /// process's setting by [`Paint::new`]; a test sets it here, never the global.
    pub still: bool,
}

impl Paint {
    /// A painter.
    #[must_use]
    pub fn new(kind: ThemeKind, now_ms: u64) -> Self {
        Self {
            kind,
            now_ms,
            caret: false,
            still: crate::marks::reduced(),
        }
    }

    /// Whether blinking things are in their bright half: always, under
    /// reduced motion, so nothing blinks.
    fn lit(&self, period_ms: u64) -> bool {
        self.still || (self.now_ms % period_ms) < period_ms / 2
    }

    fn truecolor(&self, p: &Rgb, cls: &str) -> Style {
        let has = |k: &str| cls.split_whitespace().any(|c| c == k);
        let mut fg = p.ink;
        let mut bg: Option<u32> = None;
        let mut st = Style::default();
        for (k, c) in [
            ("i", p.ink),
            ("b", p.ink),
            ("d2", p.ink2),
            ("d", p.ink3),
            ("dd", p.ink4),
        ] {
            if has(k) {
                fg = c;
            }
        }
        if has("b") {
            st = st.add_modifier(Modifier::BOLD);
        }
        for (k, c) in [
            ("ok", p.ok),
            ("er", p.er),
            ("at", p.at),
            ("lv", p.lv),
            ("ch", p.ch),
            ("ac", p.ac),
            // Fenced code: keyword, string, number, comment.
            ("ck", p.ac),
            ("cs", p.ok),
            ("cn", p.at),
            ("cc", p.ink3),
        ] {
            if has(k) {
                fg = c;
            }
        }
        if has("it") || has("cc") {
            st = st.add_modifier(Modifier::ITALIC);
        }
        if has("u") {
            st = st.add_modifier(Modifier::UNDERLINED);
        }
        if has("st") {
            st = st.add_modifier(Modifier::CROSSED_OUT);
        }
        if has("bgp") {
            bg = Some(p.panel2);
        }
        if has("code") {
            fg = p.ac;
            bg = Some(p.panel3);
        }
        if has("sel") {
            bg = Some(mix(p.accent, p.bg, 0.12));
        }
        if has("chip") {
            bg = Some(p.panel3);
            fg = p.ink;
        }
        if has("sel2") {
            bg = Some(p.ink2);
            fg = p.bg;
        }
        if has("btn") {
            bg = Some(p.fill);
            fg = p.on;
        }
        if has("addb") {
            bg = Some(if p.add_bg == 0 {
                mix(p.ok, p.bg, 0.12)
            } else {
                p.add_bg
            });
            fg = p.add_ink;
        }
        if has("delb") {
            bg = Some(if p.del_bg == 0 {
                mix(p.er, p.bg, 0.12)
            } else {
                p.del_bg
            });
            fg = p.del_ink;
        }
        if has("hl") {
            bg = Some(mix(p.at, p.bg, 0.55));
            fg = p.ink;
        }
        if has("hl2") {
            bg = Some(mix(p.at, p.bg, 0.22));
        }
        // Inverse keeps its hue: `inv ok` is green behind the text (the
        // switcher's open view, decision 0033 §2); plain `inv` is ink.
        if has("inv") {
            bg = Some(fg);
            fg = p.bg;
        }
        if has("blink") && !self.lit(1000) {
            fg = mix(fg, p.bg, 0.25);
        }
        st = st.fg(rgb(fg));
        if let Some(b) = bg {
            st = st.bg(rgb(b));
        }
        st
    }

    fn ansi(&self, cls: &str) -> Style {
        let has = |k: &str| cls.split_whitespace().any(|c| c == k);
        let mut st = Style::default();
        let mut fg = Color::Reset;
        let mut bg: Option<Color> = None;
        if has("d") {
            st = st.add_modifier(Modifier::DIM);
        }
        if has("dd") {
            fg = Color::DarkGray;
        }
        if has("b") {
            st = st.add_modifier(Modifier::BOLD);
        }
        for (k, c) in [
            ("ok", Color::Green),
            ("er", Color::Red),
            ("at", Color::Yellow),
            ("lv", Color::Cyan),
            ("ch", Color::Blue),
            ("ac", Color::Magenta),
            ("ck", Color::Magenta),
            ("cs", Color::Green),
            ("cn", Color::Yellow),
            ("cc", Color::DarkGray),
        ] {
            if has(k) {
                fg = c;
            }
        }
        if has("it") || has("cc") {
            st = st.add_modifier(Modifier::ITALIC);
        }
        if has("u") {
            st = st.add_modifier(Modifier::UNDERLINED);
        }
        if has("st") {
            st = st.add_modifier(Modifier::CROSSED_OUT);
        }
        if has("code") {
            fg = Color::Magenta;
        }
        if has("sel") || has("chip") {
            bg = Some(Color::DarkGray);
        }
        if has("sel2") {
            bg = Some(Color::Gray);
            fg = Color::Black;
        }
        if has("btn") {
            bg = Some(Color::Magenta);
            fg = Color::Black;
        }
        if has("addb") {
            fg = Color::Green;
        }
        if has("delb") {
            fg = Color::Red;
        }
        if has("hl") {
            bg = Some(Color::Yellow);
            fg = Color::Black;
        }
        if has("hl2") {
            st = st.add_modifier(Modifier::UNDERLINED);
        }
        if has("inv") {
            st = st.add_modifier(Modifier::REVERSED);
        }
        if has("blink") && !self.lit(1000) {
            st = st.add_modifier(Modifier::DIM);
        }
        st = st.fg(fg);
        if let Some(b) = bg {
            st = st.bg(b);
        }
        st
    }

    fn mono_style(cls: &str) -> Style {
        let has = |k: &str| cls.split_whitespace().any(|c| c == k);
        let mut st = Style::default();
        // The cells draw fenced code in mono as `b` and `d it`; `ck` / `cc` reach here only from another sender.
        if has("d") || has("dd") || has("cc") {
            st = st.add_modifier(Modifier::DIM);
        }
        if has("b") || has("ck") {
            st = st.add_modifier(Modifier::BOLD);
        }
        if has("it") || has("cc") {
            st = st.add_modifier(Modifier::ITALIC);
        }
        if has("u") || has("hl2") {
            st = st.add_modifier(Modifier::UNDERLINED);
        }
        if has("st") {
            st = st.add_modifier(Modifier::CROSSED_OUT);
        }
        if ["sel", "inv", "btn", "hl", "sel2"].iter().any(|k| has(k)) {
            st = st
                .remove_modifier(Modifier::DIM)
                .add_modifier(Modifier::REVERSED);
        }
        st
    }

    /// The style of a set of classes.
    #[must_use]
    pub fn style(&self, cls: &str) -> Style {
        // A raster's pixels carry their own colours (`rgb:top:bottom`).
        if cls.contains("rgb:")
            && self.kind != ThemeKind::Mono
            && let Some((fg, bg)) = orrery_cells::el::chart::parse_rgb(cls)
        {
            let st = Style::default().fg(rgb(fg));
            return bg.map_or(st, |b| st.bg(rgb(b)));
        }
        match self.kind {
            ThemeKind::Graphite => self.truecolor(&GRAPHITE, cls),
            ThemeKind::Paper => self.truecolor(&PAPER, cls),
            ThemeKind::Ansi16 => self.ansi(cls),
            ThemeKind::Mono => Self::mono_style(cls),
        }
    }

    /// Paint one row at `(x, y)`, clipped to `w` cells; returns where the
    /// caret is, if the row has one.
    pub fn row(&self, line: &Line, x: u16, y: u16, w: u16, buf: &mut Buffer) -> Option<Position> {
        let line = orrery_cells::hfit(line.clone(), usize::from(w));
        let mut cx = x;
        let mut caret = None;
        let end = x.saturating_add(w);
        let mut spin_at = 0u64;
        let mut last: Option<u16> = None;
        for seg in &line {
            match seg {
                Seg::T(text, cls) => {
                    let is_cur = cls.split_whitespace().any(|c| c == "cur");
                    if is_cur {
                        caret.get_or_insert(Position::new(cx, y));
                    }
                    let st = self.style(cls);
                    for ch in text.chars() {
                        let ch = orrery_cells::printable(ch);
                        let k = u16::try_from(orrery_cells::cw(ch)).unwrap_or(1);
                        if k == 0 {
                            // A combining mark joins the character before it, in its cell.
                            if let Some(px) = last
                                && let Some(cell) = buf.cell_mut((px, y))
                            {
                                let joined = format!("{}{ch}", cell.symbol());
                                cell.set_symbol(&joined);
                            }
                            continue;
                        }
                        // A wide character that does not fit is not drawn half.
                        if cx.saturating_add(k) > end {
                            break;
                        }
                        // The cell a wide character covers holds nothing of its own.
                        for i in 1..k {
                            if let Some(cell) = buf.cell_mut((cx + i, y)) {
                                cell.reset();
                                cell.set_style(st);
                            }
                        }
                        last = Some(cx);
                        if let Some(cell) = buf.cell_mut((cx, y)) {
                            cell.set_char(ch).set_style(st);
                            // Steady, never blinking: a caret that blinks redraws the
                            // input on every tick (decision 0018).
                            if is_cur && self.caret {
                                let caret_st = match self.kind {
                                    ThemeKind::Graphite => Style::default().bg(rgb(GRAPHITE.ink2)),
                                    ThemeKind::Paper => Style::default().bg(rgb(PAPER.ink2)),
                                    _ => Style::default().add_modifier(Modifier::REVERSED),
                                };
                                cell.set_style(caret_st);
                            }
                        }
                        cx += k;
                    }
                }
                Seg::Spin(cls) => {
                    // Reduced motion: one still `✻`.
                    let i = if self.still {
                        4
                    } else {
                        usize::try_from((self.now_ms / 140 + spin_at) % 6).unwrap_or(0)
                    };
                    spin_at += 1;
                    if cx < end
                        && let Some(cell) = buf.cell_mut((cx, y))
                    {
                        cell.set_char(SPIN[i]).set_style(self.style(cls));
                    }
                    cx += 1;
                }
                Seg::Px(mark) => {
                    if cx + 1 < end {
                        // Mono never reaches here (the element says the word);
                        // a stray mark is two blank cells.
                        crate::marks::draw(
                            &crate::marks::Spot {
                                kind: crate::marks::Kind::Tiny,
                                mark,
                                area: Rect::new(cx, y, 2, 1),
                                full: (2, 1),
                                theme: self.kind,
                                glyph: self
                                    .style(orrery_cells::el::chrome::state_class(&mark.state)),
                                now_ms: self.now_ms,
                            },
                            buf,
                        );
                    }
                    cx += 2;
                }
                Seg::Blank(n) => cx = cx.saturating_add(u16::try_from(*n).unwrap_or(u16::MAX)),
            }
        }
        caret
    }

    /// Paint rows top-down in `area`; returns the caret, if any row has one.
    pub fn items(&self, items: &[Item], area: Rect, buf: &mut Buffer) -> Option<Position> {
        let mut caret = None;
        let bottom = area.y.saturating_add(area.height);
        for (y, it) in (area.y..).zip(items.iter()) {
            if y >= bottom {
                break;
            }
            match it {
                Item::Line(l) => {
                    if let Some(c) = self.row(l, area.x, y, area.width, buf) {
                        caret.get_or_insert(c);
                    }
                }
                Item::Skip => {}
                Item::Blk(b) => {
                    let bw = u16::try_from(b.w).unwrap_or(area.width).min(area.width);
                    let h = u16::try_from(b.h.unwrap_or(b.lines.len().max(1))).unwrap_or(1);
                    let visible = h.min(bottom - y);
                    match &b.fill {
                        Fill::Pixel(mark) => crate::marks::draw(
                            &crate::marks::Spot {
                                kind: crate::marks::Kind::Block,
                                mark,
                                area: Rect::new(area.x, y, bw, visible),
                                full: (bw, h),
                                theme: self.kind,
                                glyph: self.style("ac"),
                                now_ms: self.now_ms,
                            },
                            buf,
                        ),
                        Fill::Preview { lines, theme } => {
                            let inner = Paint {
                                kind: ThemeKind::named(theme).unwrap_or(self.kind),
                                ..*self
                            };
                            inner.items(lines, Rect::new(area.x, y, bw, bottom - y), buf);
                        }
                    }
                    for (i, l) in b.lines.iter().enumerate() {
                        let ly = y + u16::try_from(i).unwrap_or(u16::MAX);
                        if ly >= bottom {
                            break;
                        }
                        self.row(l, area.x + bw, ly, area.width.saturating_sub(bw), buf);
                    }
                }
            }
        }
        caret
    }
}

/// A row as text with ANSI styling, for the normal screen (the exit
/// summary), where there is no buffer to paint into.
#[must_use]
pub fn ansi(paint: &Paint, line: &Line) -> String {
    use std::fmt::Write;
    let mut o = String::new();
    for seg in line {
        let (text, cls) = match seg {
            Seg::T(t, c) => (orrery_cells::printable_str(t), c.as_str()),
            Seg::Spin(c) => ("✻".to_owned(), c.as_str()),
            Seg::Px(_) => ("  ".to_owned(), ""),
            Seg::Blank(n) => (" ".repeat(*n), ""),
        };
        let st = paint.style(cls);
        let mut sgr: Vec<String> = Vec::new();
        if st.add_modifier.contains(Modifier::BOLD) {
            sgr.push("1".into());
        }
        if st.add_modifier.contains(Modifier::DIM) {
            sgr.push("2".into());
        }
        if st.add_modifier.contains(Modifier::ITALIC) {
            sgr.push("3".into());
        }
        if st.add_modifier.contains(Modifier::UNDERLINED) {
            sgr.push("4".into());
        }
        if st.add_modifier.contains(Modifier::REVERSED) {
            sgr.push("7".into());
        }
        if let Some(Color::Rgb(r, g, b)) = st.fg {
            sgr.push(format!("38;2;{r};{g};{b}"));
        }
        if sgr.is_empty() {
            o.push_str(&text);
        } else {
            let _ = write!(o, "\x1b[{}m{text}\x1b[0m", sgr.join(";"));
        }
    }
    o
}

/// Rows an element list takes, counting a block's height once.
#[must_use]
pub fn height(items: &[Item]) -> u16 {
    u16::try_from(items.len()).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_cells::t;

    fn text(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol().to_owned())
            .collect::<String>()
    }

    /// Reduced motion: a blinking thing stays in its bright half.
    #[test]
    fn nothing_blinks_under_reduced_motion() {
        let dark_half = Paint {
            still: false,
            ..Paint::new(ThemeKind::Graphite, 600)
        };
        assert!(!dark_half.lit(1000));
        assert!(
            Paint {
                still: true,
                ..dark_half
            }
            .lit(1000)
        );
    }

    #[test]
    fn a_row_is_one_cell_per_character_and_reports_its_caret() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 12, 1));
        let p = Paint::new(ThemeKind::Graphite, 0);
        let caret = p.row(
            &vec![t("› ", "ac"), t("hi", "i"), t(" ", "cur")],
            0,
            0,
            12,
            &mut buf,
        );
        assert_eq!(text(&buf, 0).trim_end(), "› hi");
        assert_eq!(caret, Some(Position::new(4, 0)));
        assert_eq!(buf[(0, 0)].fg, rgb(GRAPHITE.ac));
    }

    /// Hostile text never reaches the terminal as an order: an escape in a
    /// printed file or a command shows as `�`, and the row stays its width.
    #[test]
    fn control_characters_are_drawn_not_sent() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 12, 1));
        let p = Paint::new(ThemeKind::Graphite, 0);
        p.row(&vec![t("a\x1b[2Jb\x07\tc", "i")], 0, 0, 12, &mut buf);
        assert_eq!(text(&buf, 0).trim_end(), "a\u{FFFD}[2Jb\u{FFFD} c");
        assert!(!ansi(&p, &vec![t("x\x1b]52;c;aGk=\x07", "i")]).contains("\x1b]52"));
    }

    /// A wide character takes two cells and the next one is drawn after both; one that
    /// would straddle the edge is cut with the row, never drawn half.
    #[test]
    fn wide_characters_advance_by_their_width() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
        let p = Paint::new(ThemeKind::Graphite, 0);
        let row = vec![t("日本", "i"), t("e\u{301}", "i"), t(" ", "cur")];
        let caret = p.row(&row, 0, 0, 8, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), "日");
        assert_eq!(buf[(2, 0)].symbol(), "本");
        assert_eq!(buf[(4, 0)].symbol(), "e\u{301}");
        assert_eq!(caret, Some(Position::new(5, 0)));
        let mut buf = Buffer::empty(Rect::new(0, 0, 5, 1));
        p.row(&vec![t("日本語", "i")], 0, 0, 5, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), "日");
        assert_eq!(buf[(2, 0)].symbol(), "本");
        assert_eq!(buf[(4, 0)].symbol(), "…");
    }

    /// Decision 0018: the painted caret is steady, so an idle redraw leaves
    /// the input exactly as it was.
    #[test]
    fn the_caret_is_steady_whatever_the_clock() {
        for now in [0, 600, 1100, 1700] {
            let mut buf = Buffer::empty(Rect::new(0, 0, 12, 1));
            let mut p = Paint::new(ThemeKind::Graphite, now);
            p.caret = true;
            let _ = p.row(
                &vec![t("› ", "ac"), t("hi", "i"), t(" ", "cur")],
                0,
                0,
                12,
                &mut buf,
            );
            assert_eq!(buf[(4, 0)].bg, rgb(GRAPHITE.ink2), "at {now} ms");
        }
    }

    #[test]
    fn classes_cascade_in_the_stylesheets_order() {
        let p = Paint::new(ThemeKind::Graphite, 0);
        let s = p.style("b ac");
        assert_eq!(s.fg, Some(rgb(GRAPHITE.ac)));
        assert!(s.add_modifier.contains(Modifier::BOLD));
        assert_eq!(
            p.style("chip er").fg,
            Some(rgb(GRAPHITE.ink)),
            "a chip's ink wins"
        );
        assert_eq!(p.style("bgp d").bg, Some(rgb(GRAPHITE.panel2)));
    }

    /// Decision 0033 §2: the switcher's open view is inverse in its state's
    /// colour — `inv ok` is green behind the text; plain `inv` is ink.
    #[test]
    fn inverse_keeps_its_hue() {
        let p = Paint::new(ThemeKind::Graphite, 0);
        assert_eq!(p.style("inv ok").bg, Some(rgb(GRAPHITE.ok)));
        assert_eq!(p.style("inv ok").fg, Some(rgb(GRAPHITE.bg)));
        assert_eq!(p.style("inv").bg, Some(rgb(GRAPHITE.ink)));
    }

    #[test]
    fn mono_is_weight_and_reverse_never_hue() {
        let p = Paint::new(ThemeKind::Mono, 0);
        assert_eq!(p.style("er").fg, None);
        assert!(p.style("d").add_modifier.contains(Modifier::DIM));
        assert!(p.style("i sel").add_modifier.contains(Modifier::REVERSED));
        assert!(p.style("hl2").add_modifier.contains(Modifier::UNDERLINED));
    }

    #[test]
    fn code_kinds_have_their_colour_in_every_theme() {
        let g = Paint::new(ThemeKind::Graphite, 0);
        assert_eq!(g.style("ck").fg, Some(rgb(GRAPHITE.ac)));
        assert_eq!(g.style("cs").fg, Some(rgb(GRAPHITE.ok)));
        assert_eq!(g.style("cn").fg, Some(rgb(GRAPHITE.at)));
        assert!(g.style("cc").add_modifier.contains(Modifier::ITALIC));
        let a = Paint::new(ThemeKind::Ansi16, 0);
        assert_eq!(a.style("cs").fg, Some(Color::Green));
        let m = Paint::new(ThemeKind::Mono, 0);
        assert_eq!(m.style("ck").fg, None);
        assert!(m.style("ck").add_modifier.contains(Modifier::BOLD));
        assert!(m.style("cc").add_modifier.contains(Modifier::DIM));
    }
}
