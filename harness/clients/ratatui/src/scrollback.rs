//! Where a settled turn goes, and why it is never drawn again.
//!
//! `ratatui`'s [`Terminal::insert_before`] emits a block of lines *above* the
//! viewport, into the terminal's own scrollback. Once emitted it belongs to the
//! terminal: selection works, the scrollwheel works, and nothing here can or
//! should repaint it. That is the whole hybrid model (§6.4) in one call.
//!
//! [`Terminal::insert_before`]: ratatui::Terminal::insert_before

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Somewhere a settled turn can be printed once.
///
/// A trait rather than a concrete terminal so the scrollback tests can assert
/// what was emitted without a tty — and so nothing in this crate can quietly
/// start redrawing history, because the only method takes a fresh buffer.
pub trait Scrollback {
    /// How wide the emitted block may be.
    fn width(&self) -> u16;

    /// Print `height` lines above the viewport, drawn by `render`.
    ///
    /// # Errors
    ///
    /// Whatever the terminal said.
    fn insert_before(
        &mut self,
        height: u16,
        render: &mut dyn FnMut(&mut Buffer),
    ) -> std::io::Result<()>;
}

/// A [`Scrollback`] that keeps what it was given.
///
/// The test double, and the only way to assert "printed once": a real terminal
/// forgets, on purpose.
#[derive(Clone, Debug)]
pub struct Recording {
    width: u16,
    blocks: Vec<Vec<String>>,
}

impl Recording {
    /// An empty recorder at a fixed width.
    #[must_use]
    pub fn new(width: u16) -> Self {
        Self {
            width,
            blocks: Vec::new(),
        }
    }

    /// Every block emitted, oldest first.
    #[must_use]
    pub fn blocks(&self) -> &[Vec<String>] {
        &self.blocks
    }

    /// Everything emitted so far, as text.
    #[must_use]
    pub fn text(&self) -> String {
        self.blocks
            .iter()
            .map(|block| block.join("\n"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Scrollback for Recording {
    fn width(&self) -> u16 {
        self.width
    }

    fn insert_before(
        &mut self,
        height: u16,
        render: &mut dyn FnMut(&mut Buffer),
    ) -> std::io::Result<()> {
        let mut buf = Buffer::empty(Rect::new(0, 0, self.width, height.max(1)));
        render(&mut buf);
        self.blocks.push(lines_of(&buf));
        Ok(())
    }
}

/// A scrollback that keeps what was printed instead of drawing it.
///
/// What `orrery attach --ui ratatui` falls back to when there is no terminal to
/// put into raw mode. The point is not to pretend there is a TUI: it is that a
/// piped `attach` still shows the turn, in the same words the TUI would have
/// used, so a test and a CI log see what a person would.
///
/// It lives here rather than in the binary because drawing into a
/// [`ratatui::buffer::Buffer`] is this crate's job: a composition root that
/// owned this owned a renderer, and linked `ratatui` to do it.
#[derive(Debug, Default)]
pub struct HeadlessScrollback {
    /// Every line, in the order it was printed.
    pub lines: Vec<String>,
    width: u16,
}

impl HeadlessScrollback {
    /// One this wide.
    #[must_use]
    pub fn new(width: u16) -> Self {
        Self {
            lines: Vec::new(),
            width: width.max(1),
        }
    }
}

impl Scrollback for HeadlessScrollback {
    fn width(&self) -> u16 {
        self.width
    }

    fn insert_before(
        &mut self,
        height: u16,
        render: &mut dyn FnMut(&mut Buffer),
    ) -> std::io::Result<()> {
        let mut buf = Buffer::empty(Rect::new(0, 0, self.width, height.max(1)));
        render(&mut buf);
        self.lines.extend(lines_of(&buf));
        Ok(())
    }
}

/// A buffer's rows as trimmed strings. The snapshot format for every test here.
#[must_use]
pub fn lines_of(buf: &Buffer) -> Vec<String> {
    (0..buf.area.height)
        .map(|y| {
            let mut line = String::new();
            for x in 0..buf.area.width {
                line.push_str(buf[(x, y)].symbol());
            }
            line.trim_end().to_owned()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A piped `attach` still shows the turn: the lines are kept, flattened,
    /// in the order they were printed.
    #[test]
    fn a_headless_scrollback_keeps_every_line() {
        let mut sink = HeadlessScrollback::new(12);
        sink.insert_before(1, &mut |buf: &mut Buffer| {
            buf.set_string(0, 0, "first", ratatui::style::Style::default());
        })
        .expect("a headless scrollback cannot fail");
        sink.insert_before(2, &mut |buf: &mut Buffer| {
            buf.set_string(0, 1, "second", ratatui::style::Style::default());
        })
        .expect("a headless scrollback cannot fail");

        assert_eq!(sink.lines, vec!["first", "", "second"]);
        assert_eq!(sink.width(), 12);
    }

    /// A zero width would make an empty buffer and lose the turn.
    #[test]
    fn a_zero_width_is_widened_to_one() {
        assert_eq!(HeadlessScrollback::new(0).width(), 1);
    }
}
