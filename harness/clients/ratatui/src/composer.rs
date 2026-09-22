//! Multi-line input, history, and the control keys.
//!
//! It never talks to the kernel. It produces [`Outgoing`] and the loop hands
//! those to the session, which owns `seq` and the pending queue — so a dropped
//! connection resumes the turn instead of losing it.
//!
//! # Paste
//!
//! Bracketed paste is enabled by the terminal setup, so a pasted block arrives
//! as one [`KeyCode`] run between `Paste` brackets rather than as keystrokes
//! ending in Enter. Without it, pasting a three-line snippet submits the first
//! line and leaves two lines of orphan text in the composer; with it, the whole
//! block lands in the buffer and the person presses Enter when they mean to.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::event::Outgoing;
use crate::theme::Theme;

/// The commands offered as completion when a line starts with `/`.
///
/// Completion only: the host decides what a command does, and a command not
/// listed here is still sent, and answered in words if nothing knows it.
pub const COMMANDS: &[&str] = &["/model", "/login", "/help"];

/// A typed line as a command, when it is one: `/login ollama` is `login` with
/// `"ollama"`.
#[must_use]
pub fn command(line: &str) -> Option<Outgoing> {
    let line = line.trim();
    let rest = line.strip_prefix('/')?;
    // `//` and `/ ` are text, not commands: a path, a comment, a slash.
    let (name, arg) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let arg = arg.trim();
    Some(Outgoing::Command {
        name: name.to_owned(),
        args: (!arg.is_empty()).then(|| serde_json::Value::String(arg.to_owned())),
    })
}

/// How the composer is drawn and what it holds.
#[derive(Clone, Debug, Default)]
pub struct Composer {
    text: String,
    history: Vec<String>,
    /// `None` means "editing a fresh line", `Some(n)` means history entry `n`.
    browsing: Option<usize>,
    /// What was being typed before the person walked into history.
    stashed: String,
}

/// What a key did to the composer.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Nothing the loop needs to know about.
    None,
    /// Redraw everything: `^L`.
    Redraw,
    /// Send this.
    Send(Outgoing),
}

impl Composer {
    /// An empty composer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// What is in it.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Every line submitted so far, oldest first.
    #[must_use]
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Empty it and hand back what was in it, **without** keeping it in
    /// history: an answer typed into a question, which may be a key.
    pub fn take(&mut self) -> String {
        self.browsing = None;
        std::mem::take(&mut self.text)
    }

    /// The commands the line so far could complete to, when it is the start of
    /// one.
    #[must_use]
    pub fn completions(&self) -> Vec<&'static str> {
        let text = self.text.as_str();
        if !text.starts_with('/') || text.contains(char::is_whitespace) {
            return Vec::new();
        }
        COMMANDS
            .iter()
            .copied()
            .filter(|c| c.starts_with(text) && *c != text)
            .collect()
    }

    /// Take a pasted block. One buffer, whatever newlines are in it.
    ///
    /// Newlines are kept rather than treated as submits: that is the whole
    /// point of bracketed paste.
    pub fn paste(&mut self, block: &str) {
        self.text.push_str(block);
    }

    /// Feed one key.
    ///
    /// `in_turn` says whether a turn is running, because `^C` means two
    /// different things: cancel the turn, or clear the line.
    pub fn key(&mut self, key: KeyEvent, in_turn: bool) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('c') if ctrl => {
                if in_turn {
                    // Cancel, never exit. `^C` in a coding agent means "stop
                    // what you are doing", and a client that exited instead
                    // would throw away the transcript to stop a `cargo build`.
                    return Action::Send(Outgoing::Cancel);
                }
                self.text.clear();
                Action::None
            }
            KeyCode::Char('d') if ctrl => Action::Send(Outgoing::Exit),
            KeyCode::Char('l') if ctrl => Action::Redraw,
            KeyCode::Char('u') if ctrl => {
                self.text.clear();
                Action::None
            }
            KeyCode::Char(c) => {
                self.text.push(c);
                Action::None
            }
            KeyCode::Backspace => {
                self.text.pop();
                Action::None
            }
            // Shift+Enter, or Alt+Enter: a newline, not a submit.
            KeyCode::Enter
                if key.modifiers.contains(KeyModifiers::SHIFT)
                    || key.modifiers.contains(KeyModifiers::ALT) =>
            {
                self.text.push('\n');
                Action::None
            }
            KeyCode::Enter => {
                let text = std::mem::take(&mut self.text);
                self.browsing = None;
                if text.trim().is_empty() {
                    return Action::None;
                }
                self.history.push(text.clone());
                match command(&text) {
                    Some(command) => Action::Send(command),
                    None => Action::Send(Outgoing::Submit(text)),
                }
            }
            // Complete the command being typed, to the first that fits.
            KeyCode::Tab => {
                if let Some(first) = self.completions().first() {
                    self.text = format!("{first} ");
                }
                Action::None
            }
            KeyCode::Up => {
                self.walk(true);
                Action::None
            }
            KeyCode::Down => {
                self.walk(false);
                Action::None
            }
            _ => Action::None,
        }
    }

    fn walk(&mut self, back: bool) {
        if self.history.is_empty() {
            return;
        }
        let next = match (self.browsing, back) {
            (None, true) => {
                self.stashed = self.text.clone();
                Some(self.history.len() - 1)
            }
            (Some(0), true) => Some(0),
            (Some(n), true) => Some(n - 1),
            (Some(n), false) if n + 1 < self.history.len() => Some(n + 1),
            (Some(_), false) => None,
            (None, false) => None,
        };
        self.browsing = next;
        self.text = match next {
            Some(n) => self.history[n].clone(),
            None => std::mem::take(&mut self.stashed),
        };
    }

    /// How many rows it needs.
    #[must_use]
    pub fn height(&self) -> u16 {
        u16::try_from(self.text.split('\n').count())
            .unwrap_or(1)
            .max(1)
    }

    /// Draw it.
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.render_as(area, buf, theme, false);
    }

    /// Draw it, with every character hidden when `masked`: the composer is
    /// where a form's secret field is typed.
    pub fn render_as(&self, area: Rect, buf: &mut Buffer, theme: &Theme, masked: bool) {
        if masked {
            let dots = "•".repeat(self.text.chars().count());
            crate::widgets::put(buf, area, 0, &format!("> {dots}"), theme.text(None));
            return;
        }
        for (row, line) in self.text.split('\n').enumerate() {
            let Ok(row) = u16::try_from(row) else { break };
            if row >= area.height {
                break;
            }
            let prefix = if row == 0 { "> " } else { "  " };
            crate::widgets::put(buf, area, row, &format!("{prefix}{line}"), theme.text(None));
        }
    }
}
