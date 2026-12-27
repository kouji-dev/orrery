//! The terminal design, as cells.
//!
//! The TUI design (frozen in `harness/clients/conformance/design/source/`) is the spec for how a harness looks in a terminal: 63
//! elements, each in every state, at 80 and at 40 columns, in colour and in
//! mono. This crate is that design, ported line for line: every element is a
//! pure function from a view model and a width to [`Item`]s — rows of
//! [`Seg`]ments, each a run of text and the classes that say how it is meant
//! (`b` bold, `d` dim, `ok`, `er`, `sel` …). A renderer maps classes to its
//! own styles through a theme; it never decides *what* goes in a cell.
//!
//! # Why a port and not a reading
//!
//! "Pixel perfect" is only checkable against something. The design's own
//! renderer runs headless (`harness/clients/conformance/design/generate.mjs`)
//! and writes every element-state as goldens; `tests/design.rs` draws the
//! same element-states here and compares them cell by cell, text *and*
//! classes. The TypeScript clients run the same goldens. Where the design
//! and this crate disagree, the test names the element, the state, the width
//! and the first cell that differs.
//!
//! # Soft and hard fitting
//!
//! As in the design, an element is drawn in *soft* mode: a line that would
//! overflow is kept whole by [`fit`] and wrapped afterwards by [`flow`], with
//! its continuation indented under the text. Outside an element (a screen
//! composing a footer by hand) [`fit`] cuts with an ellipsis instead.
//! [`hfit`] always cuts.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::cell::Cell;

pub mod catalog;
pub mod el;
pub mod from;
pub mod golden;
pub mod placed;
pub mod screen;
pub mod session;

/// One run of cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seg {
    /// Text, and the classes on it (space separated, possibly empty).
    T(String, String),
    /// The 2-cell mark: an animation in one of its states (`orrery`,
    /// `thinking`). How it is drawn (an image, pixels, a glyph) is the
    /// client's choice by what the terminal can show (decision 0043).
    Px(AnimRef),
    /// The 1-cell spinner (`· ✢ ✳ ∗ ✻ ✽`), with its class.
    Spin(String),
    /// `w` cells the renderer fills itself (the theme preview).
    Blank(usize),
}

impl Seg {
    /// How many cells it takes.
    #[must_use]
    pub fn width(&self) -> usize {
        match self {
            Seg::T(t, _) => chars(t),
            Seg::Px(_) => 2,
            Seg::Spin(_) => 1,
            Seg::Blank(w) => *w,
        }
    }
}

/// An animation and the state it is in: what a mark names (decision 0043).
/// The cell box it fills belongs to the element (16 x 8 in the banner, 2 x 1
/// in the status), never to what the client picks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimRef {
    /// The definition's id, as the host sent it (`orrery`).
    pub anim: String,
    /// A state of it (`idle`, `loading`, `thinking`, `executing`, `waiting`,
    /// `done`, `error` for the mark).
    pub state: String,
}

impl AnimRef {
    /// The Orrery mark in `state`: the one animation the host sends today.
    #[must_use]
    pub fn orrery(state: impl Into<String>) -> Self {
        Self {
            anim: "orrery".into(),
            state: state.into(),
        }
    }
}

/// A row of runs.
pub type Line = Vec<Seg>;

/// What an element draws on one row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// A row of runs.
    Line(Line),
    /// A fixed-width block beside rows: the banner's logo (half blocks, or a
    /// picture of finer pixels on an image terminal: the client's choice), the theme
    /// preview.
    Blk(Blk),
    /// A row a block above already covers.
    Skip,
}

/// A fixed-width block, and the rows beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blk {
    /// Its width in cells.
    pub w: usize,
    /// Its height in rows, when fixed.
    pub h: Option<usize>,
    /// What fills it.
    pub fill: Fill,
    /// The rows beside it, `W - w` wide.
    pub lines: Vec<Line>,
}

/// What fills a [`Blk`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fill {
    /// The mark, large (16 × 8 cells), naming an animation and a state.
    Pixel(AnimRef),
    /// Rows drawn in another theme: the theme picker's preview.
    Preview {
        /// The rows.
        lines: Vec<Item>,
        /// The theme they are drawn in (`graphite`, `paper`, `ansi-16`, `mono`).
        theme: String,
    },
}

impl From<Line> for Item {
    fn from(l: Line) -> Self {
        Item::Line(l)
    }
}

// ── Building runs ───────────────────────────────────────────────────────────

/// A run of text with classes.
#[must_use]
pub fn t(text: impl Into<String>, cls: &str) -> Seg {
    Seg::T(text.into(), cls.to_owned())
}

/// `n` spaces, unstyled.
#[must_use]
pub fn sp(n: isize) -> Seg {
    Seg::T(" ".repeat(n.max(0) as usize), String::new())
}

fn spu(n: usize) -> Seg {
    Seg::T(" ".repeat(n), String::new())
}

/// The spinner, in a class (`ac` when none).
#[must_use]
pub fn spin(cls: &str) -> Seg {
    Seg::Spin(if cls.is_empty() {
        "ac".into()
    } else {
        cls.into()
    })
}

/// The glyph in colour, the `[word]` in mono (bold when it is an error or a
/// warning).
#[must_use]
pub fn g(m: bool, glyph: &str, word: &str, cls: &str) -> Seg {
    if m {
        t(
            format!("[{word}]"),
            if cls == "er" || cls == "at" { "b" } else { "i" },
        )
    } else {
        t(glyph, cls)
    }
}

/// The agent-state mark: the pixel mark in colour, `[state]` in mono.
#[must_use]
pub fn mark(m: bool, state: &str) -> Seg {
    if m {
        t(format!("[{state}]"), "b")
    } else {
        Seg::Px(AnimRef::orrery(state))
    }
}

/// Cells in a line.
#[must_use]
pub fn len(l: &[Seg]) -> usize {
    l.iter().map(Seg::width).sum()
}

/// Cells `ch` takes on a terminal, as drawn ([`printable`]): 2 for CJK and emoji, 0 for a
/// combining mark, 1 otherwise.
#[must_use]
pub fn cw(ch: char) -> usize {
    unicode_width::UnicodeWidthChar::width(printable(ch)).unwrap_or(1)
}

/// Cells a string takes: the sum of [`cw`].
#[must_use]
pub fn chars(s: &str) -> usize {
    s.chars().map(cw).sum()
}

/// The longest start of `s` that fits in `n` cells.
fn take_w(s: &str, n: usize) -> &str {
    let mut used = 0;
    for (i, ch) in s.char_indices() {
        used += cw(ch);
        if used > n {
            return &s[..i];
        }
    }
    s
}

// ── Fitting ─────────────────────────────────────────────────────────────────

thread_local! {
    static SOFT: Cell<u32> = const { Cell::new(0) };
}

/// Run `f` in soft mode, where [`fit`] keeps a line whole for [`flow`] to
/// wrap.
pub fn soft<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            SOFT.with(|s| s.set(self.0));
        }
    }
    let _restore = Restore(SOFT.with(|s| s.replace(1)));
    f()
}

fn is_soft() -> bool {
    SOFT.with(Cell::get) != 0
}

/// What a terminal may be handed of `ch` (audit #5): a control character (ESC, BEL, CR, the
/// C1 range…) is drawn as `�`, so text from a model, a tool or a feed can never send the
/// terminal an order: set the clipboard, move the cursor over a prompt, retitle the window.
#[must_use]
pub fn printable(ch: char) -> char {
    match ch {
        // A tab has no width of its own in a cell: a space, never a mark.
        '\t' => ' ',
        c if c.is_control() => '\u{FFFD}',
        c => c,
    }
}

/// [`printable`] over a whole string.
#[must_use]
pub fn printable_str(s: &str) -> String {
    s.chars().map(printable).collect()
}

/// Cut a line to `w` cells, ending in `…`.
#[must_use]
pub fn hfit(l: Line, w: usize) -> Line {
    if len(&l) <= w {
        return l;
    }
    let mut o = Vec::new();
    let mut n = 0usize;
    for s in l {
        let k = s.width();
        if n + k < w {
            o.push(s);
            n += k;
            continue;
        }
        let cls = match &s {
            Seg::T(text, c) => {
                let r = w as isize - 1 - n as isize;
                if r > 0 {
                    o.push(Seg::T(take_w(text, r as usize).to_owned(), c.clone()));
                }
                c.clone()
            }
            _ => "d".into(),
        };
        o.push(Seg::T("…".into(), cls));
        break;
    }
    o
}

/// [`hfit`], except in soft mode, where the line is kept for [`flow`].
#[must_use]
pub fn fit(l: Line, w: usize) -> Line {
    if is_soft() { l } else { hfit(l, w) }
}

/// Pad a line to `w` cells, or fit it.
#[must_use]
pub fn pad(mut l: Line, w: usize) -> Line {
    let n = len(&l);
    if n < w {
        l.push(spu(w - n));
        l
    } else {
        fit(l, w)
    }
}

/// `a` on the left, `b` on the right. With `keep`, `a` is cut before `b` is
/// dropped.
#[must_use]
pub fn lr(a: Line, b: Line, w: usize, keep: bool) -> Line {
    let n = len(&a);
    let m = len(&b);
    if n + m < w {
        let mut o = a;
        o.push(spu(w - n - m));
        o.extend(b);
        return o;
    }
    if keep && m + 4 < w {
        let fa = hfit(a, w - m - 1);
        let gap = (w as isize - len(&fa) as isize - m as isize).max(1);
        let mut o = fa;
        o.push(sp(gap));
        o.extend(b);
        return o;
    }
    fit(a, w)
}

/// A line centred in `w` cells.
#[must_use]
pub fn center(l: Line, w: usize) -> Line {
    let lead = (w as isize - len(&l) as isize).div_euclid(2);
    let mut o = vec![sp(lead)];
    o.extend(l);
    o
}

/// Cut text to `n` cells from the right, ending in `…`.
#[must_use]
pub fn tr(s: &str, n: usize) -> String {
    if chars(s) <= n {
        return s.to_owned();
    }
    let mut o = take_w(s, n.saturating_sub(1)).to_owned();
    o.push('…');
    o
}

/// Cut text to `n` cells from the left, starting with `…`.
#[must_use]
pub fn tr_l(s: &str, n: usize) -> String {
    if chars(s) <= n {
        return s.to_owned();
    }
    let room = n.saturating_sub(1);
    let (mut used, mut from) = (0, s.len());
    for (i, ch) in s.char_indices().rev() {
        used += cw(ch);
        if used > room {
            break;
        }
        from = i;
    }
    format!("…{}", &s[from..])
}

/// Text cut and padded to exactly `n` cells, left-aligned.
#[must_use]
pub fn ps(s: &str, n: usize) -> String {
    let s = tr(s, n);
    let k = chars(&s);
    s + &" ".repeat(n.saturating_sub(k))
}

/// Text cut and padded to exactly `n` cells, right-aligned.
#[must_use]
pub fn pr(s: &str, n: usize) -> String {
    let s = tr(s, n);
    let k = chars(&s);
    " ".repeat(n.saturating_sub(k)) + &s
}

/// Word-wrap text to `n` cells (at least 4), hard-breaking long words.
#[must_use]
pub fn wrap(text: &str, n: isize) -> Vec<String> {
    let n = n.max(4) as usize;
    let mut out = Vec::new();
    for para in text.split('\n') {
        let (mut line, mut lw) = (String::new(), 0);
        for w in para.split(' ') {
            let ww = chars(w);
            if line.is_empty() {
                line = w.to_owned();
                lw = ww;
            } else if lw + 1 + ww <= n {
                line.push(' ');
                line.push_str(w);
                lw += 1 + ww;
            } else {
                out.push(std::mem::take(&mut line));
                line = w.to_owned();
                lw = ww;
            }
            if lw > n {
                // One pass: re-collecting the rest per chunk was quadratic in a long word.
                let (mut row, mut rw) = (String::new(), 0);
                for ch in std::mem::take(&mut line).chars() {
                    let k = cw(ch);
                    if rw + k > n && rw > 0 {
                        out.push(std::mem::take(&mut row));
                        rw = 0;
                    }
                    row.push(ch);
                    rw += k;
                }
                (line, lw) = (row, rw);
            }
        }
        out.push(line);
    }
    out
}

/// The rows a request's text takes, `w` cells wide (run9 §11). `\r\n` and `\n` start a row; a tab is a
/// space; a character that would not show (a control, a direction override, a zero-width one) is written
/// out as `\u{hex}`, an emoji's joiner and variation selector too: terminals disagree on their width. A row breaks after the last space
/// that fits, else at the cell limit, so no character is dropped and the rows joined back are the text.
#[must_use]
pub fn request_rows(text: &str, w: usize) -> Vec<String> {
    let w = w.max(1);
    let parts: Vec<&str> = text.split('\n').collect();
    let last = parts.len() - 1;
    let mut rows = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let line = if i < last {
            part.strip_suffix('\r').unwrap_or(part)
        } else {
            part
        };
        request_line(line, w, &mut rows);
    }
    rows
}

/// One character as drawn (or its written-out escape): its text, its cells, and whether it is a space
/// (a row may break after it).
struct ReqUnit {
    text: String,
    w: usize,
    space: bool,
}

/// Characters that do not show as themselves: written out, never sent to the terminal.
fn written(c: char) -> bool {
    c.is_control()
        || matches!(
            c as u32,
            0xAD | 0x34F
                | 0x61C
                | 0x115F..=0x1160
                | 0x1680
                | 0xA0
                | 0x2000..=0x200A
                | 0x202F
                | 0x205F
                | 0x2800
                | 0x3000
                | 0x3164
                | 0xFE00..=0xFE0F
                | 0xFFA0
                | 0xE0100..=0xE01EF
                | 0x180E
                | 0x200B..=0x200F
                | 0x2028..=0x202E
                | 0x2060..=0x206F
                | 0xFEFF
                | 0xFFF9..=0xFFFB
                | 0xE0000..=0xE007F
        )
}

fn request_line(line: &str, w: usize, rows: &mut Vec<String>) {
    let cs: Vec<char> = line.chars().collect();
    if cs.is_empty() {
        rows.push(String::new());
        return;
    }
    let mut units: Vec<ReqUnit> = Vec::with_capacity(cs.len());
    for &ch in &cs {
        let (text, cells) = if ch == '\t' {
            (" ".to_owned(), 1)
        } else if written(ch) {
            let esc = format!("\\u{{{:x}}}", ch as u32);
            let n = esc.len();
            (esc, n)
        } else {
            (ch.to_string(), cw(ch))
        };
        // A zero-width mark (a combining one, a joiner) stays with the character before it.
        if cells == 0 && !units.is_empty() {
            let last = units.len() - 1;
            units[last].text.push_str(&text);
            continue;
        }
        let space = text == " ";
        units.push(ReqUnit {
            text,
            w: cells,
            space,
        });
    }
    let mut start = 0;
    while start < units.len() {
        let (mut end, mut used, mut brk) = (start, 0, None);
        while end < units.len() && used + units[end].w <= w {
            used += units[end].w;
            end += 1;
            if units[end - 1].space {
                brk = Some(end);
            }
        }
        let cut = if end == units.len() {
            end
        } else {
            brk.unwrap_or(end.max(start + 1))
        };
        rows.push(units[start..cut].iter().map(|u| u.text.as_str()).collect());
        start = cut;
    }
}

// ── Boxes and rules ─────────────────────────────────────────────────────────

/// Which box-drawing set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoxKind {
    /// `╭─╮` — idle.
    #[default]
    Round,
    /// `┌─┐`.
    Square,
    /// `┏━┓` — focused, in mono.
    Heavy,
    /// `╔═╗`.
    Double,
    /// `┌┄┐` — an extension in fallback; the only use of `┄`.
    Dashed,
}

impl BoxKind {
    fn chars(self) -> [char; 6] {
        let s = match self {
            BoxKind::Round => "╭╮╰╯─│",
            BoxKind::Square => "┌┐└┘─│",
            BoxKind::Heavy => "┏┓┗┛━┃",
            BoxKind::Double => "╔╗╚╝═║",
            BoxKind::Dashed => "┌┐└┘┄┆",
        };
        let mut o = [' '; 6];
        for (i, c) in s.chars().enumerate() {
            o[i] = c;
        }
        o
    }
}

/// How a box is drawn: its set, its colour class, and what its borders say.
#[derive(Clone, Debug, Default)]
pub struct BoxOpts {
    /// The set.
    pub k: BoxKind,
    /// The border's class; `dd` when empty.
    pub c: String,
    /// Top-left label.
    pub t: Option<Line>,
    /// Top-right label.
    pub r: Option<Line>,
    /// Bottom-left label.
    pub bl: Option<Line>,
    /// Bottom-right label.
    pub b: Option<Line>,
}

fn edge(
    k: [char; 6],
    l_ch: char,
    r_ch: char,
    l: Option<&Line>,
    r: Option<&Line>,
    w: usize,
    c: &str,
) -> Line {
    let h = k[4];
    let mut ls: Line = match l {
        Some(l) => {
            let mut v = vec![t(format!("{l_ch}{h} "), c)];
            v.extend(l.iter().cloned());
            v.push(t(" ", c));
            v
        }
        None => vec![t(format!("{l_ch}{h}"), c)],
    };
    let mut rs: Line = match r {
        Some(r) => {
            let mut v = vec![t(" ", c)];
            v.extend(r.iter().cloned());
            v.push(t(format!(" {h}{r_ch}"), c));
            v
        }
        None => vec![t(format!("{h}{r_ch}"), c)],
    };
    if len(&ls) + len(&rs) > w {
        rs = vec![t(format!("{h}{r_ch}"), c)];
    }
    if len(&ls) + len(&rs) > w {
        ls = hfit(ls, w.saturating_sub(len(&rs)));
    }
    let fill = w.saturating_sub(len(&ls) + len(&rs));
    let mut o = ls;
    o.push(t(h.to_string().repeat(fill), c));
    o.extend(rs);
    o
}

/// Rows in a box `w` wide; the rows are flowed to `w - 4` first.
#[must_use]
pub fn boxed(inner: Vec<Line>, w: usize, o: &BoxOpts) -> Vec<Line> {
    let k = o.k.chars();
    let c = if o.c.is_empty() { "dd" } else { o.c.as_str() };
    let iw = w.saturating_sub(4);
    let mut out = vec![edge(k, k[0], k[1], o.t.as_ref(), o.r.as_ref(), w, c)];
    for l in inner {
        for l in flow(l, iw) {
            let mut row = vec![t(format!("{} ", k[5]), c)];
            row.extend(pad(l, iw));
            row.push(t(format!(" {}", k[5]), c));
            out.push(row);
        }
    }
    out.push(edge(k, k[2], k[3], o.bl.as_ref(), o.b.as_ref(), w, c));
    out
}

/// A rule `w` wide, carrying a label on the left and one on the right.
#[must_use]
pub fn rule(w: usize, l: Option<Line>, r: Option<Line>, c: &str, ch: char) -> Line {
    let mut left: Line = match l {
        Some(l) if !l.is_empty() => {
            let mut v = vec![t(format!("{ch}{ch} "), c)];
            v.extend(l);
            v.push(t(" ", c));
            v
        }
        _ => Vec::new(),
    };
    let mut right: Line = match r {
        Some(r) if !r.is_empty() => {
            let mut v = vec![t(" ", c)];
            v.extend(r);
            v.push(t(format!(" {ch}{ch}"), c));
            v
        }
        _ => Vec::new(),
    };
    if len(&left) + len(&right) + 2 > w {
        right = Vec::new();
    }
    if len(&left) + 2 > w {
        left = hfit(left, w.saturating_sub(2));
    }
    let fill = w.saturating_sub(len(&left) + len(&right));
    let mut o = left;
    o.push(t(ch.to_string().repeat(fill), c));
    o.extend(right);
    o
}

/// [`rule`] with `─` in the default class.
#[must_use]
pub fn rule_d(w: usize, l: Line, r: Option<Line>, c: &str) -> Line {
    rule(w, Some(l), r, c, '─')
}

// ── Classes ─────────────────────────────────────────────────────────────────

fn add_cls(c: &str, extra: &str) -> String {
    format!("{c} {extra}").trim().to_owned()
}

/// Mark a line selected: every text run gains `sel`.
#[must_use]
pub fn sel(l: Line) -> Line {
    l.into_iter()
        .map(|s| match s {
            Seg::T(x, c) => Seg::T(x, add_cls(&c, "sel")),
            other => other,
        })
        .collect()
}

/// Dim a line: every text run becomes `dd`.
#[must_use]
pub fn dim(l: Line) -> Line {
    cls(l, "dd")
}

/// Every text run of a line in one class.
#[must_use]
pub fn cls(l: Line, c: &str) -> Line {
    l.into_iter()
        .map(|s| match s {
            Seg::T(x, _) => Seg::T(x, c.to_owned()),
            other => other,
        })
        .collect()
}

// ── Shared blocks ───────────────────────────────────────────────────────────

/// Key hints — `enter send|esc stop` — as `key label · key label`, dropping
/// whatever does not fit in `w`.
#[must_use]
pub fn keys(spec: &str, w: usize, lead: usize) -> Line {
    let mut o: Line = if lead > 0 {
        vec![spu(lead)]
    } else {
        Vec::new()
    };
    let base = usize::from(lead > 0);
    let mut n = lead;
    for p in spec.split('|') {
        let (k, lb) = match p.find(' ') {
            Some(j) => (&p[..j], &p[j..]),
            None => (p, ""),
        };
        let add = if o.len() > base { 3 } else { 0 } + chars(k) + chars(lb);
        if n + add > w {
            break;
        }
        if o.len() > base {
            o.push(t(" · ", "dd"));
        }
        o.push(t(k, "d2"));
        o.push(t(lb, "d"));
        n += add;
    }
    o
}

/// Text wrapped after a lead-in; continuation rows are indented by the
/// lead-in's width, or start with `cont`.
#[must_use]
pub fn para(first: Line, text: &str, w: usize, c: &str, cont: Option<Seg>) -> Vec<Line> {
    let k = len(&first);
    wrap(text, w as isize - k as isize)
        .into_iter()
        .enumerate()
        .map(|(i, x)| {
            let mut l = if i == 0 {
                first.clone()
            } else {
                vec![cont.clone().unwrap_or_else(|| spu(k))]
            };
            l.push(t(x, c));
            l
        })
        .collect()
}

/// The user's prompt echoed: `> …` on a tinted band.
#[must_use]
pub fn user(text: &str, w: usize) -> Vec<Line> {
    wrap(text, w as isize - 2)
        .into_iter()
        .enumerate()
        .map(|(i, x)| {
            let fill = (w as isize - 2 - chars(&x) as isize).max(0) as usize;
            vec![
                t(if i == 0 { "> " } else { "  " }, "bgp d"),
                t(x, "bgp i"),
                sp(0),
                t(" ".repeat(fill), "bgp"),
            ]
        })
        .collect()
}

/// Model prose under a `●` gutter; with `caret`, the caret after the last
/// character.
#[must_use]
pub fn prose(text: &str, w: usize, dimmed: bool, caret: bool) -> Vec<Line> {
    let c = if dimmed { "dd" } else { "i" };
    let mut ls = para(vec![t("● ", c)], text, w, c, None);
    if caret {
        let last = ls.last_mut().expect("para yields a row");
        if len(last) < w {
            last.push(t(" ", "cur"));
        } else {
            ls.push(vec![sp(2), t(" ", "cur")]);
        }
    }
    ls
}

/// A tool call's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolState {
    /// Finished well.
    #[default]
    Ok,
    /// Running.
    Run,
    /// Failed.
    Err,
    /// Waiting on consent.
    Wait,
    /// Denied.
    Deny,
    /// Not live: dim.
    Dim,
}

impl ToolState {
    fn look(self) -> (&'static str, &'static str, &'static str) {
        match self {
            ToolState::Ok => ("●", "ok", "ok"),
            ToolState::Run => ("●", "lv blink", "running"),
            ToolState::Err => ("●", "er", "error"),
            ToolState::Wait => ("●", "at", "waiting"),
            ToolState::Deny => ("●", "dd", "denied"),
            ToolState::Dim => ("●", "dd", ""),
        }
    }
}

/// A tool call's head row: `● Name args      dur`, the state as the
/// gutter's colour (and `[state]` on the right in mono).
#[must_use]
pub fn tool(
    name: &str,
    args: &str,
    w: usize,
    m: bool,
    st: ToolState,
    dur: Option<&str>,
    selected: bool,
) -> Vec<Line> {
    let (glyph, c, word) = st.look();
    let mut right = Vec::new();
    if m && !word.is_empty() {
        right.push(t(
            format!("[{word}]"),
            if matches!(st, ToolState::Err | ToolState::Wait) {
                "b"
            } else {
                "i"
            },
        ));
        right.push(sp(isize::from(dur.is_some())));
    }
    if let Some(d) = dur {
        right.push(t(d, if st == ToolState::Run { "lv" } else { "d" }));
    }
    let left = vec![
        t(format!("{glyph} "), if m { "i" } else { c }),
        t(name, if st == ToolState::Deny { "dd" } else { "b" }),
        t(format!(" {args}"), "d"),
    ];
    let l = lr(left, right, w, true);
    vec![if selected { sel(l) } else { l }]
}

/// A tool result under `⎿` (or aligned under one, when not `first`).
#[must_use]
pub fn res(text: &str, w: usize, c: &str, first: bool) -> Vec<Line> {
    para(
        vec![t(if first { "  ⎿ " } else { "    " }, "dd")],
        text,
        w,
        c,
        None,
    )
}

/// How a turn ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// `✓ done`.
    Done,
    /// `× interrupted`.
    Interrupted,
    /// `✗ error`.
    Error,
}

/// The line that closes a turn.
#[must_use]
pub fn outcome(k: Outcome, detail: &str, w: usize, m: bool) -> Line {
    let (glyph, c, word) = match k {
        Outcome::Done => ("✓ done", "ok", "done"),
        Outcome::Interrupted => ("× interrupted", "at", "interrupted"),
        Outcome::Error => ("✗ error", "er", "error"),
    };
    fit(
        vec![
            if m {
                t(format!("[{word}]"), "b")
            } else {
                t(glyph, c)
            },
            t(format!(" · {detail}"), "d"),
        ],
        w,
    )
}

// ── Tables ──────────────────────────────────────────────────────────────────

/// A table column.
#[derive(Clone, Debug, Default)]
pub struct Col {
    /// Header.
    pub h: String,
    /// Width in cells.
    pub w: usize,
    /// Right-aligned.
    pub right: bool,
    /// Drop priority: the highest goes first when the table is too wide; `0`
    /// never drops.
    pub p: u32,
    /// Takes the slack.
    pub flex: bool,
    /// Cuts from the left (`…/retry.ts`).
    pub trl: bool,
}

/// A table row: cells, each with an optional class.
#[derive(Clone, Debug, Default)]
pub struct TRow {
    /// Cells, by column.
    pub c: Vec<(String, Option<String>)>,
    /// Dimmed and skipped.
    pub dis: bool,
    /// The class of cells that name none.
    pub cls: Option<String>,
}

/// How a table is drawn.
#[derive(Clone, Debug, Default)]
pub struct TableOpts {
    /// Cells before the first column; `2` when `None`.
    pub lead: Option<usize>,
    /// No header row.
    pub no_head: bool,
    /// The sorted column, and whether descending.
    pub sort: Option<(usize, bool)>,
    /// The column the header focus is on.
    pub hfocus: Option<usize>,
    /// The selected row.
    pub sel: Option<usize>,
}

/// A table that drops columns by priority rather than wrap.
#[must_use]
pub fn table(cols: &[Col], rows: &[TRow], w: usize, o: &TableOpts) -> Vec<Line> {
    let lead = o.lead.unwrap_or(2);
    let mut vis: Vec<(usize, Col)> = cols.iter().cloned().enumerate().collect();
    let tot = |v: &[(usize, Col)]| {
        v.iter().map(|c| c.1.w).sum::<usize>() + v.len().saturating_sub(1) * 2 + lead
    };
    while tot(&vis) > w {
        let drop = vis
            .iter()
            .enumerate()
            .filter(|(_, c)| c.1.p > 0)
            .max_by_key(|(i, c)| (c.1.p, std::cmp::Reverse(*i)))
            .map(|(i, _)| i);
        let Some(i) = drop else { break };
        vis.remove(i);
    }
    let slack = w as isize - tot(&vis) as isize;
    if let Some(fx) = vis.iter_mut().find(|c| c.1.flex) {
        fx.1.w = (fx.1.w as isize + slack).max(4) as usize;
    }
    let cell = |v: &(String, Option<String>), c: &Col, k: &str| {
        let s = if c.trl { tr_l(&v.0, c.w) } else { v.0.clone() };
        let text = if c.right { pr(&s, c.w) } else { ps(&s, c.w) };
        t(text, v.1.as_deref().unwrap_or(k))
    };
    let mut out = Vec::new();
    if !o.no_head {
        let mut h = vec![spu(lead)];
        for (j, (i, c)) in vis.iter().enumerate() {
            if j > 0 {
                h.push(spu(2));
            }
            let mut lab = c.h.clone();
            if let Some((s, desc)) = o.sort
                && s == *i
            {
                lab.push_str(if desc { " ▾" } else { " ▴" });
            }
            let text = if c.right {
                pr(&lab, c.w)
            } else {
                ps(&lab, c.w)
            };
            h.push(t(text, if o.hfocus == Some(*i) { "b u" } else { "b" }));
        }
        out.push(h);
    }
    for (ri, r) in rows.iter().enumerate() {
        let is_sel = o.sel == Some(ri);
        let mut l = vec![if is_sel {
            t("❯ ", "ac")
        } else if lead != 2 {
            spu(lead)
        } else {
            t(" ".repeat(lead), "")
        }];
        let k = if r.dis {
            "dd"
        } else {
            r.cls.as_deref().unwrap_or("i")
        };
        for (j, (i, c)) in vis.iter().enumerate() {
            if j > 0 {
                l.push(spu(2));
            }
            let empty = (String::new(), None);
            let v = r.c.get(*i).unwrap_or(&empty);
            l.push(cell(v, c, k));
        }
        let l = if r.dis { dim(l) } else { l };
        out.push(if is_sel { sel(l) } else { l });
    }
    out
}

// ── Flow ────────────────────────────────────────────────────────────────────

enum Unit {
    Ch(char, String),
    Obj(Seg),
}

impl Unit {
    fn w(&self) -> usize {
        match self {
            Unit::Ch(ch, _) => cw(*ch),
            Unit::Obj(s) => s.width(),
        }
    }
    fn is_space(&self) -> bool {
        matches!(self, Unit::Ch(' ', _))
    }
}

fn build(units: &[Unit]) -> Line {
    let mut o: Line = Vec::new();
    for u in units {
        match u {
            Unit::Obj(s) => o.push(s.clone()),
            Unit::Ch(ch, c) => {
                if let Some(Seg::T(text, pc)) = o.last_mut()
                    && pc == c
                {
                    text.push(*ch);
                    continue;
                }
                o.push(Seg::T(ch.to_string(), c.clone()));
            }
        }
    }
    o
}

/// Wrap a line that overflows `w` at word boundaries; the continuation is
/// indented under the text (past a short lead such as `● ` or `⎿ `).
#[must_use]
pub fn flow(l: Line, w: usize) -> Vec<Line> {
    flow_with(l, w, true)
}

/// [`flow`] without the hanging indent: every continuation starts at the
/// left edge (a catalog `text`'s spans, board H1-Content-41).
#[must_use]
pub fn flow_flat(l: Line, w: usize) -> Vec<Line> {
    flow_with(l, w, false)
}

fn flow_with(l: Line, w: usize, hang: bool) -> Vec<Line> {
    if len(&l) <= w {
        return vec![l];
    }
    let mut it: Vec<Unit> = Vec::new();
    for s in l {
        match s {
            Seg::T(text, c) => it.extend(text.chars().map(|ch| Unit::Ch(ch, c.clone()))),
            other => it.push(Unit::Obj(other)),
        }
    }
    let mut ind = 0;
    while ind < it.len() && it[ind].is_space() {
        ind += 1;
    }
    let mut k = ind;
    while k < it.len() && k < ind + 4 && !it[k].is_space() {
        k += 1;
    }
    if k < it.len() && k - ind <= 3 && it[k].is_space() {
        ind = k + 1;
    }
    let ind = if hang { ind.min(12) } else { 0 };
    let mut out = Vec::new();
    let mut rest: &[Unit] = &it;
    let mut first = true;
    while !rest.is_empty() {
        let lead = if first { 0 } else { ind };
        let room = w.saturating_sub(lead);
        let (mut n, mut used, mut br) = (0usize, 0usize, None::<usize>);
        while n < rest.len() && used + rest[n].w() <= room {
            if rest[n].is_space() {
                br = Some(n);
            }
            used += rest[n].w();
            n += 1;
        }
        let mut row: Line = if lead > 0 {
            vec![spu(lead)]
        } else {
            Vec::new()
        };
        if n >= rest.len() {
            row.extend(build(rest));
            out.push(row);
            break;
        }
        let cut = match br {
            Some(b) if b > 0 => b,
            _ => n.max(1),
        };
        row.extend(build(&rest[..cut]));
        out.push(row);
        rest = &rest[cut..];
        while rest.first().is_some_and(Unit::is_space) {
            rest = &rest[1..];
        }
        first = false;
    }
    out
}

/// Flow every line of an element's rows to `w`; blocks pass through.
#[must_use]
pub fn flow_items(items: Vec<Item>, w: usize) -> Vec<Item> {
    items
        .into_iter()
        .flat_map(|i| match i {
            Item::Line(l) => flow(l, w).into_iter().map(Item::Line).collect::<Vec<_>>(),
            other => vec![other],
        })
        .collect()
}

/// Lines as items.
#[must_use]
pub fn items(lines: Vec<Line>) -> Vec<Item> {
    lines.into_iter().map(Item::Line).collect()
}

/// The text runs of a line, joined — for tests and plain output.
#[must_use]
pub fn plain(l: &[Seg]) -> String {
    l.iter()
        .map(|s| match s {
            Seg::T(x, _) => x.clone(),
            Seg::Px(_) => "  ".into(),
            Seg::Spin(_) => "✻".into(),
            Seg::Blank(w) => " ".repeat(*w),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hfit_cuts_with_an_ellipsis_in_the_runs_class() {
        let l = hfit(vec![t("abcdef", "b"), t("gh", "d")], 5);
        assert_eq!(l, vec![t("abcd", "b"), t("…", "b")]);
    }

    #[test]
    fn soft_mode_keeps_the_line_for_flow() {
        let l = vec![t("● ", "i"), t("one two three four", "i")];
        assert_eq!(soft(|| fit(l.clone(), 8)), l);
        let rows = flow(l, 10);
        assert_eq!(
            rows.iter().map(|r| plain(r)).collect::<Vec<_>>(),
            vec!["● one two", "  three", "  four"]
        );
    }

    /// A wide character takes two cells: a CJK or emoji line wraps at the column, and one
    /// that would straddle the edge starts the next row.
    #[test]
    fn wide_characters_wrap_at_the_right_column() {
        assert_eq!(chars("日本語"), 6);
        assert_eq!(chars("ok 🚀"), 5);
        assert_eq!(chars("e\u{301}"), 1, "a combining mark takes no cell");
        let rows = flow(vec![t("日本語日本語", "i")], 7);
        assert_eq!(
            rows.iter().map(|r| plain(r)).collect::<Vec<_>>(),
            ["日本語", "日本語"]
        );
        let rows = flow(vec![t("🚀🚀🚀🚀", "i")], 5);
        assert_eq!(
            rows.iter().map(|r| plain(r)).collect::<Vec<_>>(),
            ["🚀🚀", "🚀🚀"]
        );
        assert_eq!(wrap("日本語日本語", 7), ["日本語", "日本語"]);
        assert_eq!(wrap("a 🚀🚀🚀", 5), ["a", "🚀🚀", "🚀"]);
        assert_eq!(
            hfit(vec![t("日本語", "i")], 5),
            vec![t("日本", "i"), t("…", "i")]
        );
        assert_eq!(tr("日本語", 4), "日…");
        assert_eq!(tr_l("日本語", 4), "…語");
    }

    /// A word longer than the row is cut into rows of exactly `n`, in one pass.
    #[test]
    fn a_long_word_is_chunked() {
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("ab abcdefgh", 4), ["ab", "abcd", "efgh"]);
        assert_eq!(wrap(&"x".repeat(100_000), 80).len(), 1250);
    }

    #[test]
    fn keys_drop_what_does_not_fit() {
        assert_eq!(
            plain(&keys("enter send|esc stop|ctrl+o thinking", 21, 0)),
            "enter send · esc stop"
        );
    }

    #[test]
    fn a_box_with_labels() {
        let b = boxed(
            vec![vec![t("hi", "i")]],
            12,
            &BoxOpts {
                t: Some(vec![t("x", "b")]),
                ..Default::default()
            },
        );
        assert_eq!(
            b.iter().map(|r| plain(r)).collect::<Vec<_>>(),
            vec!["╭─ x ──────╮", "│ hi       │", "╰──────────╯"]
        );
    }
}
