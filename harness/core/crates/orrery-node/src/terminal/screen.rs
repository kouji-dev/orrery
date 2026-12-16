//! What is on a terminal's screen (decision 0166): an emulator fed every chunk
//! of output, which answers a snapshot that redraws it.
//!
//! Pure: no I/O, no clock. Knows nothing of the pty, clients or the wire. The
//! emulator (`vt100`) stays behind [`Screen`], so it can be replaced.
//!
//! A snapshot, written to a terminal of the same size, gives back:
//! - a reset first (`ESC c`), so it draws over anything;
//! - the window title;
//! - the normal screen's scrollback tail, then its grid with every cell's
//!   attributes, its saved cursor (`ESC 7`), scroll region and origin mode;
//! - when the alternate screen is on: the switch (`CSI ? 47 h`), then its grid,
//!   saved cursor, scroll region and origin mode;
//! - the cursor's place and visibility, application cursor keys and keypad,
//!   bracketed paste, mouse reporting mode and encoding, the cursor's style;
//! - the SGR the live output continues from;
//! - last, the bytes of an escape sequence or a UTF-8 character the output
//!   is in the middle of: the live output goes on with their rest.
//!
//! The emulator is fed only up to the last point at rest (no sequence or
//! character open): `vt100` loses the character after a UTF-8 character cut
//! across two chunks, and a snapshot taken mid-sequence would leave the
//! client printing the sequence's rest as text. What is held back is
//! [`HOLD_MAX`] bytes at most (a longer sequence is fed as it comes).
//!
//! Not given back (`vt100` does not keep them, or keeps them where they cannot
//! be read): character sets (line drawing by `ESC ( 0`), tab stops, the
//! saved cursor's origin mode, insert mode, the icon name, hyperlinks
//! (OSC 8), images, blink and strike-through, a wrapped line that straddles the
//! scrollback's edge (it is cut in two), and a cursor waiting to wrap in a
//! scroll region under origin mode (it lands on the last column).

use std::fmt::Write as _;
use std::num::NonZeroU16;

/// Lines of scrollback each terminal keeps.
pub const SCROLLBACK_LINES: usize = 2_000;

/// The most bytes of an open sequence held back from the emulator.
pub const HOLD_MAX: usize = 64 * 1024;

/// What the node needs of a terminal emulator; [`Vt100Screen`] is the one it uses.
pub trait Screen: Send {
    /// Take a chunk of the program's output.
    fn feed(&mut self, bytes: &[u8]);
    /// The terminal is now `cols` x `rows`.
    fn resize(&mut self, cols: u16, rows: u16);
    /// Bytes that, written to a freshly reset terminal of the same size,
    /// redraw the screen with up to `tail_lines` lines of scrollback above it.
    fn snapshot(&mut self, tail_lines: usize) -> Vec<u8>;
    /// `(cols, rows)`.
    fn size(&self) -> (u16, u16);
}

/// Keeps the window title, which `vt100` reports but does not store.
#[derive(Default)]
pub struct Title(Vec<u8>);

impl vt100::Callbacks for Title {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        title.clone_into(&mut self.0);
    }
}

/// [`Screen`] over the `vt100` crate.
pub struct Vt100Screen {
    parser: vt100::Parser<Title>,
    /// Output since the last point at rest, not yet fed to the emulator.
    held: Vec<u8>,
    /// Where the output is at the end of `held`.
    at: Rest,
}

fn nz(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n).unwrap_or(NonZeroU16::MIN)
}

impl Vt100Screen {
    /// A blank screen of `cols` x `rows` keeping [`SCROLLBACK_LINES`].
    #[must_use]
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            parser: vt100::Parser::new_with_callbacks(
                nz(rows),
                nz(cols),
                SCROLLBACK_LINES,
                Title::default(),
            ),
            held: Vec::new(),
            at: Rest::Ground,
        }
    }

    /// The emulator's screen, for checks that compare two screens.
    #[must_use]
    pub fn emulator(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    /// The window title the program set last.
    #[must_use]
    pub fn title(&self) -> String {
        String::from_utf8_lossy(&self.parser.callbacks().0).into_owned()
    }
}

impl Screen for Vt100Screen {
    fn feed(&mut self, bytes: &[u8]) {
        let start = self.held.len();
        let mut rest = None;
        for (i, &b) in bytes.iter().enumerate() {
            self.at = self.at.step(b);
            if self.at == Rest::Ground {
                rest = Some(start + i + 1);
            }
        }
        self.held.extend_from_slice(bytes);
        let upto = match rest {
            Some(at) => at,
            // shortcut: a sequence longer than HOLD_MAX (a huge OSC 52) reaches the emulator open; its snapshot may show its rest as text.
            None if self.held.len() > HOLD_MAX => self.held.len(),
            None => return,
        };
        self.parser.process(&self.held[..upto]);
        self.held.drain(..upto);
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        self.parser.set_size(nz(rows), nz(cols));
    }

    fn snapshot(&mut self, tail_lines: usize) -> Vec<u8> {
        let live = self.parser.screen();
        let alternate = live.alternate_screen();
        let mut out = String::from("\x1bc");
        let title: String = self.title().chars().filter(|c| !c.is_control()).collect();
        if !title.is_empty() {
            let _ = write!(out, "\x1b]2;{title}\x07");
        }
        // A copy to probe what vt100 keeps but does not show, and to reach the normal grid under the alternate one.
        let mut probe = vt100::Parser::new(nz(1), nz(1), 0);
        *probe.screen_mut() = live.clone();
        let alt_after = if alternate {
            let after = grid_after(&mut probe);
            probe.process(b"\x1b[?47l");
            Some(after)
        } else {
            None
        };
        // The normal grid: its scrollback tail, its contents, then what the probe found.
        write_tail(probe.screen_mut(), tail_lines, &mut out);
        let normal = probe.screen().contents_formatted();
        let normal_after = grid_after(&mut probe);
        out.push_str(&normal_after.before);
        out.push_str(&normal);
        out.push_str(&normal_after.after);
        if let Some(alt) = alt_after {
            out.push_str("\x1b[?47h");
            out.push_str(&alt.before);
            out.push_str(&live.contents_formatted());
            out.push_str(&alt.after);
        }
        out.push_str(&live.input_mode_formatted());
        out.push_str(&live.attributes_formatted());
        let mut out = out.into_bytes();
        out.extend_from_slice(&self.held);
        out
    }

    fn size(&self) -> (u16, u16) {
        let (rows, cols) = self.parser.screen().size();
        (cols.get(), rows.get())
    }
}

/// Where a byte stream is: at rest, or inside a sequence or a character.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Rest {
    Ground,
    /// Continuation bytes still owed.
    Utf8(u8),
    Esc,
    EscInter,
    Csi,
    /// OSC, DCS, SOS, PM, APC: ended by BEL or ST.
    Str,
    StrEsc,
}

impl Rest {
    fn step(self, b: u8) -> Self {
        const CAN: u8 = 0x18;
        const SUB: u8 = 0x1a;
        match self {
            Rest::Ground => match b {
                0x1b => Rest::Esc,
                0xc2..=0xdf => Rest::Utf8(1),
                0xe0..=0xef => Rest::Utf8(2),
                0xf0..=0xf4 => Rest::Utf8(3),
                _ => Rest::Ground,
            },
            Rest::Utf8(n) if b & 0xc0 == 0x80 => {
                if n == 1 {
                    Rest::Ground
                } else {
                    Rest::Utf8(n - 1)
                }
            }
            // Not a continuation: the character is broken; the byte starts afresh.
            Rest::Utf8(_) => Rest::Ground.step(b),
            Rest::Esc => match b {
                b'[' => Rest::Csi,
                b']' | b'P' | b'X' | b'^' | b'_' => Rest::Str,
                0x20..=0x2f => Rest::EscInter,
                0x1b => Rest::Esc,
                CAN | SUB => Rest::Ground,
                0x00..=0x1f => Rest::Esc,
                _ => Rest::Ground,
            },
            Rest::EscInter => match b {
                0x30..=0x7e | CAN | SUB => Rest::Ground,
                0x1b => Rest::Esc,
                _ => Rest::EscInter,
            },
            Rest::Csi => match b {
                0x40..=0x7e | CAN | SUB => Rest::Ground,
                0x1b => Rest::Esc,
                _ => Rest::Csi,
            },
            Rest::Str => match b {
                0x07 | CAN | SUB => Rest::Ground,
                0x1b => Rest::StrEsc,
                _ => Rest::Str,
            },
            Rest::StrEsc if b == b'\\' => Rest::Ground,
            // An ESC that is no terminator ends the string and starts a sequence.
            Rest::StrEsc => Rest::Esc.step(b),
        }
    }
}

/// What a grid needs around its contents: its saved cursor before them, its
/// scroll region and origin mode (and the cursor again, which those move) after.
struct Around {
    before: String,
    after: String,
}

/// Probe the active grid of `p` (a copy: this moves its cursor and modes).
fn grid_after(p: &mut vt100::Parser) -> Around {
    let rows = p.screen().size().0.get();
    let cursor = p.screen().cursor_position();
    let row = |p: &mut vt100::Parser, ask: &[u8]| {
        p.process(ask);
        p.screen().cursor_position().0
    };
    let (a, b) = (row(p, b"\x1b[1;1H"), row(p, b"\x1b[9999;1H"));
    let top = row(p, b"\x1b[?6h\x1b[1;1H");
    let bottom = row(p, b"\x1b[9999;1H");
    let full = (top, bottom) == (0, rows - 1);
    let origin = !full && (a, b) == (top, bottom);
    p.process(b"\x1b[?6l\x1b8");
    let (srow, scol) = p.screen().cursor_position();
    let mut before = p.screen().attributes_formatted();
    let _ = write!(before, "\x1b[{};{}H\x1b7", srow + 1, scol + 1);
    let mut after = String::new();
    if !full {
        let _ = write!(after, "\x1b[{};{}r", top + 1, bottom + 1);
        if origin {
            after.push_str("\x1b[?6h");
        }
        let (crow, ccol) = cursor;
        let crow = if origin {
            crow.saturating_sub(top)
        } else {
            crow
        };
        let cols = p.screen().size().1.get();
        let _ = write!(after, "\x1b[{};{}H", crow + 1, ccol.min(cols - 1) + 1);
    }
    Around { before, after }
}

/// The last `tail` lines of `screen`'s scrollback, then enough line feeds to
/// push them all above the visible rows, which are left blank.
fn write_tail(screen: &mut vt100::Screen, tail: usize, out: &mut String) {
    let k = tail.min(screen.scrollback_len());
    if k == 0 {
        return;
    }
    let (rows, cols) = screen.size();
    let (rows, cols) = (rows.get(), cols.get());
    let mut attrs = Sgr::default();
    for j in 0..k {
        // Scrolled back by `k - j`, the top visible row is the line wanted.
        screen.set_scrollback(k - j);
        write_row(screen, cols, &mut attrs, out);
        if j + 1 == k || !screen.row_wrapped(0) {
            out.push_str("\x1b[m\r\n");
            attrs = Sgr::default();
        }
    }
    screen.set_scrollback(0);
    out.push_str(&"\n".repeat(usize::from(rows - 1)));
}

/// Row 0 as it shows, up to its last cell that is not blank and plain: text
/// as text, blank cells erased (`ECH`) with their attributes, as `vt100`
/// leaves an erased cell.
fn write_row(screen: &vt100::Screen, cols: u16, attrs: &mut Sgr, out: &mut String) {
    let cell = |col| screen.cell(0, col);
    let plain = |c: &vt100::Cell| !c.has_contents() && Sgr::of(c) == Sgr::default();
    let Some(last) = (0..cols)
        .rev()
        .find(|&col| cell(col).is_some_and(|c| !plain(c)))
    else {
        return;
    };
    let mut col = 0;
    while col <= last {
        let Some(c) = cell(col) else { break };
        let now = Sgr::of(c);
        if now != *attrs {
            now.write(out);
            *attrs = now;
        }
        if c.has_contents() {
            out.push_str(c.contents());
            col += if c.is_wide() { 2 } else { 1 };
            continue;
        }
        let run = (col..=last)
            .take_while(|&k| cell(k).is_some_and(|k| !k.has_contents() && Sgr::of(k) == *attrs))
            .count();
        let run = u16::try_from(run).unwrap_or(1).max(1);
        let _ = write!(out, "\x1b[{run}X");
        if col + run <= last {
            let _ = write!(out, "\x1b[{run}C");
        }
        col += run;
    }
}

/// A cell's drawing attributes.
#[derive(Default, PartialEq, Eq)]
struct Sgr {
    fg: Option<vt100::Color>,
    bg: Option<vt100::Color>,
    flags: [bool; 5],
}

impl Sgr {
    fn of(cell: &vt100::Cell) -> Self {
        let colour = |c| (c != vt100::Color::Default).then_some(c);
        Self {
            fg: colour(cell.fgcolor()),
            bg: colour(cell.bgcolor()),
            flags: [
                cell.bold(),
                cell.dim(),
                cell.italic(),
                cell.underline(),
                cell.inverse(),
            ],
        }
    }

    fn write(&self, out: &mut String) {
        out.push_str("\x1b[0");
        for (on, code) in self.flags.iter().zip(["1", "2", "3", "4", "7"]) {
            if *on {
                let _ = write!(out, ";{code}");
            }
        }
        for (colour, base, bright, ext) in [(self.fg, 30, 90, 38), (self.bg, 40, 100, 48)] {
            let _ = match colour {
                Some(vt100::Color::Idx(i)) if i < 8 => write!(out, ";{}", base + u16::from(i)),
                Some(vt100::Color::Idx(i)) if i < 16 => {
                    write!(out, ";{}", bright + u16::from(i) - 8)
                }
                Some(vt100::Color::Idx(i)) => write!(out, ";{ext};5;{i}"),
                Some(vt100::Color::Rgb(r, g, b)) => write!(out, ";{ext};2;{r};{g};{b}"),
                Some(vt100::Color::Default) | None => Ok(()),
            };
        }
        out.push('m');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(cols: u16, rows: u16, bytes: &[u8]) -> Vt100Screen {
        let mut s = Vt100Screen::new(cols, rows);
        s.feed(bytes);
        s
    }

    /// What a client shows after drawing `s`'s snapshot on a terminal that had `noise` on it.
    fn redrawn(s: &mut Vt100Screen, noise: &[u8]) -> Vt100Screen {
        let (cols, rows) = s.size();
        let mut client = screen(cols, rows, noise);
        client.feed(&s.snapshot(500));
        client
    }

    /// Every row of scrollback, oldest first, as text.
    fn scrollback(s: &mut Vt100Screen) -> Vec<String> {
        let screen = s.parser.screen_mut();
        let n = screen.scrollback_len();
        let cols = screen.size().1.get();
        let lines = (0..n)
            .map(|j| {
                screen.set_scrollback(n - j);
                screen.rows(0, cols).next().unwrap_or_default()
            })
            .collect();
        screen.set_scrollback(0);
        lines
    }

    fn assert_same(a: &mut Vt100Screen, b: &mut Vt100Screen) {
        let (x, y) = (a.emulator(), b.emulator());
        assert_eq!(
            x.contents_formatted(),
            y.contents_formatted(),
            "cells and cursor"
        );
        assert_eq!(x.cursor_position(), y.cursor_position(), "cursor");
        assert_eq!(x.hide_cursor(), y.hide_cursor(), "cursor shown");
        assert_eq!(
            x.alternate_screen(),
            y.alternate_screen(),
            "alternate screen"
        );
        assert_eq!(
            x.input_mode_formatted(),
            y.input_mode_formatted(),
            "input modes"
        );
        assert_eq!(
            x.attributes_formatted(),
            y.attributes_formatted(),
            "current SGR"
        );
        assert_eq!(a.title(), b.title(), "title");
        assert_eq!(scrollback(a), scrollback(b), "scrollback");
        // The same bytes after it land the same way on both.
        for s in [&mut *a, &mut *b] {
            s.feed(b"\x1b[?47l\r\nafter\x1b[2;1Hx\r\n\r\n\r\n");
        }
        assert_eq!(
            a.emulator().contents_formatted(),
            b.emulator().contents_formatted(),
            "what follows"
        );
    }

    fn round_trip(cols: u16, rows: u16, bytes: &[u8]) {
        let mut a = screen(cols, rows, bytes);
        let mut b = redrawn(&mut a, b"\x1b[31mnoise\x1b[?1049h\x1b[?25l garbage");
        assert_same(&mut a, &mut b);
    }

    #[test]
    fn plain_output() {
        round_trip(40, 10, b"$ echo hi\r\nhi\r\n$ ");
    }

    #[test]
    fn colours_of_every_form() {
        round_trip(
            40,
            10,
            b"\x1b[1;31mred\x1b[0m \x1b[38;5;200m256\x1b[48;2;1;2;3m rgb \x1b[7;4minv\x1b[0m\r\n\x1b[2;3;92mbright\x1b[44m",
        );
    }

    #[test]
    fn the_alternate_screen_entered() {
        round_trip(
            30,
            8,
            b"shell line\r\n$ vim\x1b[?1049h\x1b[H\x1b[2Jfull screen\x1b[3;5Hhere\x1b[?1h\x1b=",
        );
    }

    #[test]
    fn the_cursor_hidden_and_modes_set() {
        round_trip(
            30,
            8,
            b"x\x1b[?25l\x1b[?2004h\x1b[?1002h\x1b[?1006h\x1b]2;my title\x07\x1b[5 q",
        );
    }

    #[test]
    fn a_wrapped_long_line() {
        let mut long = b"$ ".to_vec();
        long.extend(std::iter::repeat_n(b'w', 47));
        round_trip(20, 6, &long);
    }

    #[test]
    fn scrollback_present_and_cut_at_the_tail() {
        let mut bytes = Vec::new();
        for i in 0..40 {
            bytes.extend(format!("\x1b[3{}mline {i}\x1b[m\r\n", i % 8).as_bytes());
        }
        bytes.extend(b"a long wrapped line that goes past twenty columns\r\n$ ");
        round_trip(20, 5, &bytes);
        let mut a = screen(20, 5, &bytes);
        let (cols, rows) = a.size();
        let mut b = screen(cols, rows, b"");
        b.feed(&a.snapshot(3));
        assert_eq!(scrollback(&mut b).len(), 3, "only the tail");
        assert_eq!(
            scrollback(&mut b),
            scrollback(&mut a)[scrollback(&mut a).len() - 3..]
        );
    }

    #[test]
    fn a_scroll_region_and_saved_cursor() {
        round_trip(
            30,
            10,
            b"top\x1b[2;8r\x1b[5;3H\x1b[1;32m\x1b7\x1b[m\x1b[9;1Hstatus\x1b[4;2Hmid",
        );
        round_trip(30, 10, b"\x1b[3;7r\x1b[?6h\x1b[2;4Horigin");
    }

    #[test]
    fn wide_and_combining_characters() {
        round_trip(20, 4, "日本語 e\u{301} ok".as_bytes());
    }

    #[test]
    fn a_character_cut_across_chunks_keeps_the_next_one() {
        let text = "aé€😀b".as_bytes();
        for cut in 1..text.len() {
            let mut s = screen(20, 3, &text[..cut]);
            s.feed(&text[cut..]);
            assert_eq!(s.emulator().contents(), "aé€😀b", "cut at {cut}");
        }
    }

    #[test]
    fn a_snapshot_inside_a_sequence_carries_its_start() {
        let whole: &[u8] = b"ab\x1b[31mred\x1b]2;t\x07\x1b[1;5H\xe2\x82\xac end";
        for cut in 1..whole.len() {
            let mut node = screen(20, 3, &whole[..cut]);
            let mut client = screen(20, 3, b"");
            client.feed(&node.snapshot(500));
            client.feed(&whole[cut..]);
            node.feed(&whole[cut..]);
            assert_eq!(
                client.emulator().contents_formatted(),
                node.emulator().contents_formatted(),
                "cut at {cut}"
            );
        }
        let mut done = screen(20, 3, whole);
        assert!(done.held.is_empty(), "nothing held at rest");
        assert!(!done.snapshot(0).ends_with(b"\x1b"));
    }

    #[test]
    fn resize_follows() {
        let mut s = screen(20, 5, b"hello");
        s.resize(30, 8);
        assert_eq!(s.size(), (30, 8));
        let mut b = redrawn(&mut s, b"");
        assert_same(&mut s, &mut b);
    }
}
