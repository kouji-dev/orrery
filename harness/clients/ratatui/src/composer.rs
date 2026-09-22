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

/// One command the host can run, as it described it: what is typed, what it
/// takes, and what it does.
///
/// The host publishes these from its command registry (with the banner), so
/// what this client completes and hints is what the host will actually run.
/// This client keeps no list of its own.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct CommandSpec {
    /// `/model`, or `!` for the shell.
    pub name: String,
    /// A usage hint: `[provider]`, `<command>`.
    #[serde(default)]
    pub args: String,
    /// One line.
    #[serde(default)]
    pub summary: String,
}

impl CommandSpec {
    /// How it is typed, arguments and all: `/login [provider]`, `!<command>`.
    #[must_use]
    pub fn usage(&self) -> String {
        match (self.name.as_str(), self.args.as_str()) {
            ("!", args) => format!("!{args}"),
            (name, "") => name.to_owned(),
            (name, args) => format!("{name} {args}"),
        }
    }
}

/// What the line so far suggests, from `specs`.
///
/// - The start of a command name (`/lo`): every command it could be.
/// - A whole name and a space, or more (`/login `, `/login oll`): that one
///   command, for its arguments.
/// - `!` and anything: the shell.
#[must_use]
pub fn suggest<'a>(line: &str, specs: &'a [CommandSpec]) -> Vec<&'a CommandSpec> {
    if line.starts_with('!') {
        return specs.iter().filter(|s| s.name == "!").collect();
    }
    if !line.starts_with('/') {
        return Vec::new();
    }
    match line.split_once(char::is_whitespace) {
        Some((name, _)) => specs.iter().filter(|s| s.name == name).collect(),
        None => specs
            .iter()
            .filter(|s| s.name.starts_with(line) && s.name != "!")
            .collect(),
    }
}

/// A typed line as a command, when it is one: `/login ollama` is `login` with
/// `"ollama"`.
#[must_use]
pub fn command(line: &str) -> Option<Outgoing> {
    let line = line.trim();
    // `!git status`: a shell command, run by the host in the workspace.
    if let Some(shell) = line.strip_prefix('!') {
        return Some(Outgoing::Command {
            name: "shell".to_owned(),
            args: Some(serde_json::Value::String(shell.trim().to_owned())),
        });
    }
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

    /// Replace what is typed: Tab completing a command name.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.browsing = None;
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
                    // Leaving is this client's to do, not a request.
                    Some(Outgoing::Command { name, .. }) if name == "quit" || name == "exit" => {
                        Action::Send(Outgoing::Exit)
                    }
                    Some(command) => Action::Send(command),
                    None => Action::Send(Outgoing::Submit(text)),
                }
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

    /// Rows the boxed input needs: its lines, or one when masked, plus the
    /// border above and below.
    #[must_use]
    pub fn boxed_height(&self, masked: bool) -> u16 {
        let inner = if masked { 1 } else { self.height() };
        inner.saturating_add(2)
    }

    /// Draw it in a rounded box, with `placeholder` in it while it is empty.
    pub fn render_boxed(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        masked: bool,
        placeholder: &str,
    ) {
        if area.height < 3 || area.width < 4 {
            self.render_as(area, buf, theme, masked);
            return;
        }
        let border = theme.muted();
        let inner = usize::from(area.width - 2);
        crate::widgets::put(buf, area, 0, &format!("╭{}╮", "─".repeat(inner)), border);
        let bottom = area.height - 1;
        crate::widgets::put(
            buf,
            area,
            bottom,
            &format!("╰{}╯", "─".repeat(inner)),
            border,
        );
        for row in 1..bottom {
            crate::widgets::put(buf, area, row, "│", border);
            if let Some(cell) = buf.cell_mut((area.x + area.width - 1, area.y + row)) {
                cell.set_symbol("│").set_style(border);
            }
        }
        let body = Rect {
            x: area.x + 2,
            y: area.y + 1,
            width: area.width - 4,
            height: area.height - 2,
        };
        if self.text.is_empty() {
            crate::widgets::put(buf, body, 0, &format!("> {placeholder}"), theme.muted());
            return;
        }
        self.render_as(body, buf, theme, masked);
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
