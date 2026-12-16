//! The two screens a check compares: the node's emulator (the `Screen` it keeps per terminal, which answers a
//! snapshot) and a client's terminal (where a snapshot and the bytes after it are drawn), and what of a client's
//! screen counts: every cell with its attributes, the cursor, the modes, the pen, the title.

use std::num::NonZeroU16;

pub use orrery_node::terminal::screen::{Screen, Vt100Screen};

fn nz(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n.max(1)).expect("not zero")
}

/// The last title a program set (OSC 0 or 2).
#[derive(Default)]
pub struct Title(String);
impl vt100::Callbacks for Title {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.0 = String::from_utf8_lossy(title).into_owned();
    }
}

/// A client's terminal: what a person sees.
pub struct Client(vt100::Parser<Title>);
impl Client {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self(vt100::Parser::new_with_callbacks(
            nz(rows),
            nz(cols),
            2_000,
            Title::default(),
        ))
    }
    pub fn feed(&mut self, bytes: &[u8]) {
        self.0.process(bytes);
    }
    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.0.set_size(nz(rows), nz(cols));
    }
    /// Every scrollback row, oldest first: each cell with its attributes.
    pub fn scrollback(&mut self) -> Vec<Vec<Cell>> {
        let s = self.0.screen_mut();
        let (n, cols) = (s.scrollback_len(), s.size().1.get());
        let rows = (0..n)
            .map(|j| {
                s.set_scrollback(n - j);
                (0..cols)
                    .map(|c| cell(s.cell(0, c).expect("a cell inside the size")))
                    .collect()
            })
            .collect();
        s.set_scrollback(0);
        rows
    }

    pub fn view(&self) -> View {
        let s = self.0.screen();
        let (rows, cols) = (s.size().0.get(), s.size().1.get());
        let cells = (0..rows)
            .map(|r| {
                (0..cols)
                    .map(|c| cell(s.cell(r, c).expect("a cell inside the size")))
                    .collect()
            })
            .collect();
        View {
            size: (cols, rows),
            cells,
            wrapped: (0..rows).map(|r| s.row_wrapped(r)).collect(),
            cursor: s.cursor_position(),
            modes: format!(
                "alternate={} keypad={} app_cursor={} hide_cursor={} paste={} mouse={:?}/{:?} shape={:?}",
                s.alternate_screen(),
                s.application_keypad(),
                s.application_cursor(),
                s.hide_cursor(),
                s.bracketed_paste(),
                s.mouse_protocol_mode(),
                s.mouse_protocol_encoding(),
                s.cursor_style()
            ),
            pen: format!(
                "fg={:?} bg={:?} bold={} dim={} italic={} underline={} inverse={}",
                s.fgcolor(),
                s.bgcolor(),
                s.bold(),
                s.dim(),
                s.italic(),
                s.underline(),
                s.inverse()
            ),
            title: self.0.callbacks().0.clone(),
        }
    }
}

fn cell(x: &vt100::Cell) -> Cell {
    Cell {
        text: x.contents().to_owned(),
        fg: x.fgcolor(),
        bg: x.bgcolor(),
        flags: [
            x.bold(),
            x.dim(),
            x.italic(),
            x.underline(),
            x.inverse(),
            x.is_wide(),
            x.is_wide_continuation(),
        ],
    }
}

#[derive(PartialEq, Debug, Clone)]
pub struct Cell {
    pub text: String,
    pub fg: vt100::Color,
    pub bg: vt100::Color,
    /// bold, dim, italic, underline, inverse, wide, wide continuation.
    pub flags: [bool; 7],
}

/// A client's screen, as far as a person or the next byte can tell.
#[derive(PartialEq, Debug, Clone)]
pub struct View {
    pub size: (u16, u16),
    pub cells: Vec<Vec<Cell>>,
    pub wrapped: Vec<bool>,
    pub cursor: (u16, u16),
    pub modes: String,
    pub pen: String,
    pub title: String,
}

/// What of a view a check leaves out, because a snapshot is not asked to carry it (yet).
#[derive(Clone, Copy, Default)]
pub struct Ignore {
    pub title: bool,
}

/// `None` when equal; else the first difference, in words.
pub fn diff(want: &View, got: &View, ignore: Ignore) -> Option<String> {
    if want.size != got.size {
        return Some(format!("size: want {:?}, got {:?}", want.size, got.size));
    }
    for (r, (a, b)) in want.cells.iter().zip(&got.cells).enumerate() {
        if let Some(c) = (0..a.len()).find(|&c| a[c] != b[c]) {
            return Some(format!(
                "cell row {r} col {c}: want {:?}, got {:?}\n  want row: {:?}\n  got row:  {:?}",
                a[c],
                b[c],
                line(a),
                line(b)
            ));
        }
    }
    if let Some(r) = (0..want.wrapped.len()).find(|&r| want.wrapped[r] != got.wrapped[r]) {
        return Some(format!(
            "row {r} wrapped: want {}, got {}",
            want.wrapped[r], got.wrapped[r]
        ));
    }
    for (what, a, b) in [
        (
            "cursor",
            format!("{:?}", want.cursor),
            format!("{:?}", got.cursor),
        ),
        ("modes", want.modes.clone(), got.modes.clone()),
        ("pen", want.pen.clone(), got.pen.clone()),
    ] {
        if a != b {
            return Some(format!("{what}: want {a}, got {b}"));
        }
    }
    if !ignore.title && want.title != got.title {
        return Some(format!("title: want {:?}, got {:?}", want.title, got.title));
    }
    None
}

pub fn line(row: &[Cell]) -> String {
    row.iter()
        .map(|c| if c.text.is_empty() { " " } else { &c.text })
        .collect::<String>()
        .trim_end()
        .to_owned()
}
