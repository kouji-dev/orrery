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
use ratatui::layout::{Position, Rect};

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
    /// How it is typed, arguments and all: `/providers [name]`, `!<command>`.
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
/// - A whole name and a space, or more (`/providers `, `/providers oll`): that one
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

/// A typed line as a command, when it is one: `/providers ollama` is `providers` with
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
    // `/skill:<name>` is a command the host knows by its prefix (decision 0117).
    let word = name.strip_prefix("skill:").unwrap_or(name);
    if name.is_empty() || !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let arg = arg.trim();
    Some(Outgoing::Command {
        name: name.to_owned(),
        args: (!arg.is_empty()).then(|| serde_json::Value::String(arg.to_owned())),
    })
}

/// What the boxed input shows around what is typed (decision 0004).
#[derive(Clone, Copy, Debug, Default)]
pub struct Boxed<'a> {
    /// Every character typed is drawn as a dot: a secret.
    pub masked: bool,
    /// What the empty box says.
    pub placeholder: &'a str,
    /// What is being typed, drawn before the value: `Gemini API key ›`.
    pub label: Option<&'a str>,
    /// A line under the box: what to type, and what the keys do.
    pub hint: Option<&'a str>,
}

/// The last `width` characters of `text`: a line wider than the box shows its
/// end, where the caret is.
fn tail(text: &str, width: usize) -> String {
    let n = text.chars().count();
    text.chars().skip(n.saturating_sub(width)).collect()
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

    /// Whether ↓ has nowhere left to go in the input (decision 0031 §2): the
    /// caret on the last line — it is always at the end here — and history
    /// at its newest entry, not browsing.
    #[must_use]
    pub fn at_bottom(&self) -> bool {
        self.browsing.is_none()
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
    /// border above and below, plus the hint line under it when there is one.
    #[must_use]
    pub fn boxed_height(&self, masked: bool) -> u16 {
        let inner = if masked { 1 } else { self.height() };
        inner.saturating_add(2)
    }

    /// The same, for [`Boxed`]: the box, and the hint line under it.
    #[must_use]
    pub fn boxed_height_for(&self, boxed: &Boxed<'_>) -> u16 {
        self.boxed_height(boxed.masked)
            .saturating_add(u16::from(boxed.hint.is_some_and(|h| !h.is_empty())))
    }

    /// Draw it in a rounded box (decision 0004): `label ›` before the value,
    /// the placeholder while it is empty, the hint on the line under the box.
    ///
    /// Returns where the caret goes — the cell after the last character typed
    /// — for the terminal's own cursor. `None` when there is no room for one.
    pub fn render_boxed(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        boxed: &Boxed<'_>,
    ) -> Option<Position> {
        let hint = boxed.hint.filter(|h| !h.is_empty());
        let area = match hint {
            Some(hint) if area.height >= 4 => {
                let row = area.height - 1;
                crate::widgets::put(
                    buf,
                    area,
                    row,
                    &crate::widgets::elide(&format!("  {hint}"), usize::from(area.width)),
                    theme.muted(),
                );
                Rect {
                    height: row,
                    ..area
                }
            }
            _ => area,
        };
        if area.height < 3 || area.width < 6 {
            return self.render_line(area, buf, theme, boxed);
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
        self.render_line(body, buf, theme, boxed)
    }

    /// The box's inside: prefix, then the value, the dots or the placeholder.
    fn render_line(
        &self,
        body: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        boxed: &Boxed<'_>,
    ) -> Option<Position> {
        if body.width == 0 || body.height == 0 {
            return None;
        }
        let width = usize::from(body.width);
        // The label never takes more than half the line: the value is what is
        // being typed, and it needs the room.
        let prefix = match boxed.label.filter(|l| !l.is_empty()) {
            Some(label) => format!("{} › ", crate::widgets::elide(label, (width / 2).max(1))),
            None => "> ".to_owned(),
        };
        let indent = " ".repeat(prefix.chars().count());
        let lead = match (boxed.label.is_some(), self.text.is_empty()) {
            (true, _) => theme.accent(),
            (false, true) => theme.muted(),
            (false, false) => theme.text(None),
        };
        let caret = |row: u16, col: usize| {
            let col = u16::try_from(col).unwrap_or(u16::MAX).min(body.width - 1);
            Some(Position::new(
                body.x + col,
                body.y + row.min(body.height - 1),
            ))
        };
        let prefix_w = prefix.chars().count();
        let rest = Rect {
            x: body.x + u16::try_from(prefix_w).unwrap_or(0).min(body.width),
            width: body
                .width
                .saturating_sub(u16::try_from(prefix_w).unwrap_or(0)),
            ..body
        };
        if self.text.is_empty() {
            crate::widgets::put(buf, body, 0, &prefix, lead);
            crate::widgets::put(buf, rest, 0, boxed.placeholder, theme.muted());
            return caret(0, prefix_w);
        }
        // Room for the value and the caret after it.
        let room = usize::from(rest.width).saturating_sub(1);
        if boxed.masked {
            // One dot per character, never the character; the newest dots in
            // view once there are more than fit.
            let dots = tail(&"•".repeat(self.text.chars().count()), room);
            crate::widgets::put(buf, body, 0, &prefix, lead);
            crate::widgets::put(buf, rest, 0, &dots, theme.text(None));
            return caret(0, prefix_w + dots.chars().count());
        }
        let lines: Vec<&str> = self.text.split('\n').collect();
        // The newest lines, when there are more than the box has rows.
        let skip = lines.len().saturating_sub(usize::from(body.height));
        let mut end = None;
        for (row, line) in lines.iter().enumerate().skip(skip) {
            let Ok(r) = u16::try_from(row - skip) else {
                break;
            };
            let lead_text = if row == 0 {
                prefix.as_str()
            } else {
                indent.as_str()
            };
            crate::widgets::put(buf, body, r, lead_text, lead);
            // A line wider than the box shows its end, where the caret is.
            let shown = tail(line, room);
            crate::widgets::put(buf, rest, r, &shown, theme.text(None));
            end = Some((r, prefix_w + shown.chars().count()));
        }
        let (row, col) = end?;
        caret(row, col)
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
