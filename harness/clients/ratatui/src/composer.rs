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
/// end.
fn tail(text: &str, width: usize) -> String {
    let n = text.chars().count();
    text.chars().skip(n.saturating_sub(width)).collect()
}

/// How the composer is drawn and what it holds.
#[derive(Clone, Debug, Default)]
pub struct Composer {
    text: String,
    /// Where typing goes: a byte index into `text`, always on a char boundary.
    caret: usize,
    history: Vec<String>,
    /// Where submitted lines are appended; `None` keeps them in memory only.
    history_file: Option<std::path::PathBuf>,
    /// The history folder, waiting for the session's workspace to name the file.
    history_dir: Option<std::path::PathBuf>,
    /// `None` means "editing a fresh line", `Some(n)` means history entry `n`.
    browsing: Option<usize>,
    /// What was being typed before the person walked into history.
    stashed: String,
    /// The input takes a secret: a submitted line is kept nowhere.
    secret: bool,
}

/// How many submitted lines the history file keeps (Ink's `HISTORY_CAP`).
pub const HISTORY_CAP: usize = 500;

/// Where the history files live, as Ink's `historyDir`: `history/` under
/// `ORRERY_HOME`, else `~/.orrery`. `None` with no home.
#[must_use]
pub fn history_dir() -> Option<std::path::PathBuf> {
    use orrery_platform::Paths as _;
    let home = std::env::var_os("ORRERY_HOME")
        .filter(|h| !h.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| Some(orrery_platform::Os::home()?.join(".orrery")))?;
    Some(home.join("history"))
}

/// A workspace's history file in `dir`: one per workspace, whatever folder
/// this client process runs in (an installed client runs in its own).
#[must_use]
pub fn history_file_for(dir: &std::path::Path, workspace: &str) -> std::path::PathBuf {
    dir.join(format!("{}.jsonl", history_key(workspace)))
}

/// A workspace path as a file name: lowercase, every other character `-`, its last 150.
#[must_use]
pub fn history_key(workspace: &str) -> String {
    let key: Vec<char> = workspace
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                c
            } else {
                '-'
            }
        })
        .collect();
    key[key.len().saturating_sub(150)..].iter().collect()
}

/// One entry as the file holds it: a JSON string, so a newline survives.
fn history_line(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default() + "\n"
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

    /// Where typing goes: a byte index into [`Self::text`], on a char boundary.
    #[must_use]
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// Whether ↓ has nowhere left to go in the input (decision 0031 §2): the
    /// caret on the last line and history at its newest entry, not browsing.
    #[must_use]
    pub fn at_bottom(&self) -> bool {
        self.browsing.is_none() && self.on_last_line()
    }

    /// Every line submitted so far, oldest first.
    #[must_use]
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Keep history in a file under `dir` once the session's workspace is
    /// known ([`Self::workspace_known`]); until then it is kept in memory only.
    pub fn keep_history_in(&mut self, dir: Option<std::path::PathBuf>) {
        self.history_dir = dir;
    }

    /// Whether a history folder waits for the workspace to name its file.
    #[must_use]
    pub fn wants_workspace(&self) -> bool {
        self.history_dir.is_some() && self.history_file.is_none()
    }

    /// The session's workspace, from the banner: load its history file. Only
    /// the first workspace counts.
    pub fn workspace_known(&mut self, workspace: &str) {
        if !self.wants_workspace() || workspace.is_empty() {
            return;
        }
        let file = self
            .history_dir
            .as_deref()
            .map(|dir| history_file_for(dir, workspace));
        self.keep_history(file);
    }

    /// Load `file`'s entries (the last [`HISTORY_CAP`]; a longer file is cut to
    /// them) and append every line submitted from now on; lines submitted
    /// before are appended to it too. A file that cannot be read or written is
    /// ignored: history is a convenience.
    pub fn keep_history(&mut self, file: Option<std::path::PathBuf>) {
        let Some(file) = file else { return };
        let before = std::mem::take(&mut self.history);
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        // A torn line from a crash is skipped.
        let mut loaded: Vec<String> = lines
            .iter()
            .filter_map(|l| serde_json::from_str::<String>(l).ok())
            .collect();
        loaded.drain(..loaded.len().saturating_sub(HISTORY_CAP));
        if lines.len() > HISTORY_CAP {
            let kept: String = loaded
                .iter()
                .map(String::as_str)
                .map(history_line)
                .collect();
            let _ = std::fs::write(&file, kept);
        }
        self.history = loaded;
        self.history_file = Some(file);
        for line in before {
            self.remember(&line);
        }
    }

    /// Whether the input takes a secret now: while it does, nothing submitted
    /// enters history, in memory or on disk.
    pub fn set_secret(&mut self, secret: bool) {
        self.secret = secret;
    }

    /// Keep a submitted line, and append it to the history file. A line that
    /// starts with a space, or typed as a secret, is kept nowhere (a shell's
    /// `ignorespace`).
    fn remember(&mut self, text: &str) {
        if text.starts_with(' ') || self.secret {
            return;
        }
        self.history.push(text.to_owned());
        if self.history.len() > HISTORY_CAP {
            self.history.remove(0);
        }
        let Some(file) = &self.history_file else {
            return;
        };
        use std::io::Write as _;
        let _ = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(file)?
                    .write_all(history_line(text).as_bytes())
            });
    }

    /// Empty it and hand back what was in it, **without** keeping it in
    /// history: an answer typed into a question, which may be a key.
    pub fn take(&mut self) -> String {
        self.browsing = None;
        self.caret = 0;
        std::mem::take(&mut self.text)
    }

    /// Replace what is typed, the caret at its end: Tab completing a command name.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.caret = self.text.len();
        self.browsing = None;
    }

    /// Take a pasted block, at the caret. One buffer, whatever newlines are in it.
    ///
    /// Newlines are kept rather than treated as submits: that is the whole
    /// point of bracketed paste.
    pub fn paste(&mut self, block: &str) {
        self.insert(block);
    }

    fn insert(&mut self, s: &str) {
        self.text.insert_str(self.caret, s);
        self.caret += s.len();
    }

    /// Remove `from..to` (byte indices on char boundaries); the caret lands at `from`.
    fn cut(&mut self, from: usize, to: usize) {
        self.text.replace_range(from..to, "");
        self.caret = from;
    }

    fn prev_char(&self) -> usize {
        self.text[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next_char(&self) -> usize {
        self.text[self.caret..]
            .chars()
            .next()
            .map_or(self.caret, |c| self.caret + c.len_utf8())
    }

    fn line_start(&self) -> usize {
        self.text[..self.caret].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self) -> usize {
        self.text[self.caret..]
            .find('\n')
            .map_or(self.text.len(), |i| self.caret + i)
    }

    fn on_first_line(&self) -> bool {
        !self.text[..self.caret].contains('\n')
    }

    fn on_last_line(&self) -> bool {
        !self.text[self.caret..].contains('\n')
    }

    /// The start of the word before the caret: spaces, then the word.
    fn word_left(&self) -> usize {
        let before = &self.text[..self.caret];
        let end = before.trim_end().len();
        before[..end].rfind(char::is_whitespace).map_or(0, |i| {
            i + before[i..].chars().next().map_or(1, char::len_utf8)
        })
    }

    /// The end of the word after the caret: spaces, then the word.
    fn word_right(&self) -> usize {
        let after = &self.text[self.caret..];
        let start = after.len() - after.trim_start().len();
        after[start..]
            .find(char::is_whitespace)
            .map_or(self.text.len(), |i| self.caret + start + i)
    }

    /// The caret one line up or down, at the same column or the line's end.
    fn vertical(&mut self, up: bool) {
        let start = self.line_start();
        let col = self.text[start..self.caret].chars().count();
        let (from, to) = if up {
            let to = start - 1;
            (self.text[..to].rfind('\n').map_or(0, |i| i + 1), to)
        } else {
            let from = self.line_end() + 1;
            let to = self.text[from..]
                .find('\n')
                .map_or(self.text.len(), |i| from + i);
            (from, to)
        };
        self.caret = self.text[from..to]
            .char_indices()
            .nth(col)
            .map_or(to, |(i, _)| from + i);
    }

    /// Feed one key.
    ///
    /// `in_turn` says whether a turn is running, because `^C` means two
    /// different things: cancel the turn, or clear the line.
    pub fn key(&mut self, key: KeyEvent, in_turn: bool) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        // Ctrl+Alt is AltGr on Windows: a typed character, not a chord.
        let chord = ctrl != alt;
        match key.code {
            KeyCode::Char('c') if ctrl && !alt => {
                if in_turn {
                    // Cancel, never exit. `^C` in a coding agent means "stop
                    // what you are doing", and a client that exited instead
                    // would throw away the transcript to stop a `cargo build`.
                    return Action::Send(Outgoing::Cancel);
                }
                self.cut(0, self.text.len());
                Action::None
            }
            KeyCode::Char('d') if ctrl && !alt => Action::Send(Outgoing::Exit),
            KeyCode::Char('l') if ctrl && !alt => Action::Redraw,
            KeyCode::Char('u') if ctrl && !alt => {
                self.cut(0, self.text.len());
                Action::None
            }
            KeyCode::Char('a') if ctrl && !alt => {
                self.caret = self.line_start();
                Action::None
            }
            KeyCode::Char('e') if ctrl && !alt => {
                self.caret = self.line_end();
                Action::None
            }
            KeyCode::Char('w') if ctrl && !alt => {
                self.cut(self.word_left(), self.caret);
                Action::None
            }
            KeyCode::Char('b') if alt && !ctrl => {
                self.caret = self.word_left();
                Action::None
            }
            KeyCode::Char('f') if alt && !ctrl => {
                self.caret = self.word_right();
                Action::None
            }
            // A chord nobody handles is a key, never its letter.
            KeyCode::Char(_) if chord => Action::None,
            KeyCode::Char(c) => {
                self.insert(c.encode_utf8(&mut [0; 4]));
                Action::None
            }
            KeyCode::Backspace if alt => {
                self.cut(self.word_left(), self.caret);
                Action::None
            }
            KeyCode::Backspace => {
                self.cut(self.prev_char(), self.caret);
                Action::None
            }
            KeyCode::Delete => {
                let to = self.next_char();
                self.cut(self.caret, to);
                Action::None
            }
            KeyCode::Left if ctrl => {
                self.caret = self.word_left();
                Action::None
            }
            KeyCode::Right if ctrl => {
                self.caret = self.word_right();
                Action::None
            }
            KeyCode::Left => {
                self.caret = self.prev_char();
                Action::None
            }
            KeyCode::Right => {
                self.caret = self.next_char();
                Action::None
            }
            KeyCode::Home => {
                self.caret = self.line_start();
                Action::None
            }
            KeyCode::End => {
                self.caret = self.line_end();
                Action::None
            }
            // Shift+Enter, or Alt+Enter: a newline, not a submit.
            KeyCode::Enter
                if key.modifiers.contains(KeyModifiers::SHIFT)
                    || key.modifiers.contains(KeyModifiers::ALT) =>
            {
                self.insert("\n");
                Action::None
            }
            KeyCode::Enter => {
                let text = std::mem::take(&mut self.text);
                self.caret = 0;
                self.browsing = None;
                if text.trim().is_empty() {
                    return Action::None;
                }
                self.remember(&text);
                match command(&text) {
                    // Leaving is this client's to do, not a request.
                    Some(Outgoing::Command { name, .. }) if name == "quit" || name == "exit" => {
                        Action::Send(Outgoing::Exit)
                    }
                    Some(command) => Action::Send(command),
                    None => Action::Send(Outgoing::Submit(text)),
                }
            }

            // Between lines while there is one to go to; else history.
            KeyCode::Up if !self.on_first_line() => {
                self.vertical(true);
                Action::None
            }
            KeyCode::Down if !self.on_last_line() => {
                self.vertical(false);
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
            // Not browsing: ↓ keeps what is typed, as Ink does.
            (None, false) => return,
        };
        self.browsing = next;
        self.text = match next {
            Some(n) => self.history[n].clone(),
            None => std::mem::take(&mut self.stashed),
        };
        self.caret = self.text.len();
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
    /// Returns where the caret goes — the cell where the next character typed
    /// lands — for the terminal's own cursor. `None` when there is no room for one.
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
        let before = &self.text[..self.caret];
        let at_row = before.matches('\n').count();
        let at_col = before.rsplit('\n').next().unwrap_or("").chars().count();
        // The newest lines, when there are more than the box has rows, unless the caret is above them.
        let skip = lines
            .len()
            .saturating_sub(usize::from(body.height))
            .min(at_row);
        let mut at = None;
        for (row, line) in lines.iter().enumerate().skip(skip) {
            let Ok(r) = u16::try_from(row - skip) else {
                break;
            };
            if r >= body.height {
                break;
            }
            let lead_text = if row == 0 {
                prefix.as_str()
            } else {
                indent.as_str()
            };
            crate::widgets::put(buf, body, r, lead_text, lead);
            // shortcut: a line wider than the box shows its end, so a caret left of that sits at the line's start; scroll sideways when it matters.
            let shown = tail(line, room);
            crate::widgets::put(buf, rest, r, &shown, theme.text(None));
            if row == at_row {
                let hidden = line.chars().count() - shown.chars().count();
                at = Some((r, prefix_w + at_col.saturating_sub(hidden)));
            }
        }
        let (row, col) = at?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn press(c: &mut Composer, code: KeyCode, m: KeyModifiers) -> Action {
        c.key(KeyEvent::new(code, m), false)
    }

    /// The file is the workspace's, never the process folder's: two workspaces,
    /// two files; one workspace, one file from any current folder. Nothing is
    /// written before the workspace is known, and what was sent then is kept.
    #[test]
    fn history_is_keyed_by_the_workspace_not_the_process_folder() {
        let dir = std::path::Path::new("h");
        assert_ne!(
            history_file_for(dir, "C:\\work\\one"),
            history_file_for(dir, "C:\\work\\two")
        );
        // Made from the workspace alone: the process folder is not read.
        let cwd = history_key(&std::env::current_dir().unwrap().to_string_lossy());
        let a = history_file_for(dir, "/home/ada/proj");
        assert_eq!(a, history_file_for(dir, "/home/ada/proj"));
        assert_eq!(a, dir.join("-home-ada-proj.jsonl"));
        assert!(!a.to_string_lossy().contains(&cwd));

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let home =
            std::env::temp_dir().join(format!("orrery-hist-ws-{}-{nanos}", std::process::id()));
        let mut c = Composer::new();
        c.keep_history_in(Some(home.clone()));
        assert!(c.wants_workspace());
        c.paste("early");
        key(&mut c, KeyCode::Enter);
        assert!(
            !home.exists(),
            "nothing on disk before the workspace is known"
        );
        c.workspace_known("/home/ada/proj");
        assert!(!c.wants_workspace());
        assert_eq!(
            std::fs::read_to_string(history_file_for(&home, "/home/ada/proj")).unwrap(),
            "\"early\"\n"
        );
        c.workspace_known("/elsewhere");
        assert!(
            !history_file_for(&home, "/elsewhere").exists(),
            "the first workspace counts"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Item 82b: history survives a restart, a newline in an entry included;
    /// a line led by a space and an answer (`take`) are never kept; the file
    /// is cut to the cap; an unwritable file changes nothing.
    #[test]
    fn history_is_kept_per_folder_in_a_file_capped_at_500() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("orrery-history-{}-{nanos}", std::process::id()));
        let file = dir.join("history").join("ws.jsonl");
        let mut c = Composer::new();
        c.keep_history(Some(file.clone()));
        c.paste("two\nlines");
        key(&mut c, KeyCode::Enter);
        c.paste(" secret-ish");
        key(&mut c, KeyCode::Enter);
        c.paste("an answer");
        c.take();
        assert_eq!(c.history(), ["two\nlines"]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "\"two\\nlines\"\n");

        let mut again = Composer::new();
        again.keep_history(Some(file.clone()));
        assert_eq!(again.history(), ["two\nlines"]);
        key(&mut again, KeyCode::Up);
        assert_eq!(again.text(), "two\nlines");

        let many: String = (0..HISTORY_CAP + 20)
            .map(|i| history_line(&format!("p{i}")))
            .chain(["not json\n".to_owned()])
            .collect();
        std::fs::write(&file, many).unwrap();
        let mut capped = Composer::new();
        capped.keep_history(Some(file.clone()));
        assert_eq!(capped.history().len(), HISTORY_CAP);
        assert_eq!(capped.history()[0], "p20");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap().lines().count(),
            HISTORY_CAP
        );

        // A folder where a file should be: nothing is kept on disk, nothing fails.
        let mut blocked = Composer::new();
        blocked.keep_history(Some(dir.join("history")));
        blocked.paste("still works");
        key(&mut blocked, KeyCode::Enter);
        assert_eq!(blocked.history(), ["still works"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            history_key("C:\\Users\\Ada\\My Proj"),
            "c--users-ada-my-proj"
        );
    }

    /// A line submitted while the input takes a secret enters no history, in
    /// memory or in the file; the next ordinary line does.
    #[test]
    fn a_secret_line_is_never_kept() {
        let file = std::env::temp_dir().join(format!(
            "orrery-history-secret-{}.jsonl",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&file);
        let mut c = Composer::new();
        c.keep_history(Some(file.clone()));
        c.set_secret(true);
        c.paste("sk-very-secret");
        key(&mut c, KeyCode::Enter);
        assert!(c.history().is_empty());
        assert!(
            !std::fs::read_to_string(&file)
                .unwrap_or_default()
                .contains("sk-")
        );
        c.set_secret(false);
        c.paste("hello");
        key(&mut c, KeyCode::Enter);
        assert_eq!(c.history(), ["hello"]);
        let _ = std::fs::remove_file(&file);
    }

    fn key(c: &mut Composer, code: KeyCode) {
        press(c, code, KeyModifiers::NONE);
    }

    fn ctrl(c: &mut Composer, ch: char) {
        press(c, KeyCode::Char(ch), KeyModifiers::CONTROL);
    }

    fn alt(c: &mut Composer, code: KeyCode) {
        press(c, code, KeyModifiers::ALT);
    }

    fn typed(s: &str) -> Composer {
        let mut c = Composer::new();
        for ch in s.chars() {
            key(&mut c, KeyCode::Char(ch));
        }
        c
    }

    fn sent(c: &mut Composer) -> String {
        match press(c, KeyCode::Enter, KeyModifiers::NONE) {
            Action::Send(Outgoing::Submit(text)) => text,
            other => panic!("expected a submit, got {other:?}"),
        }
    }

    #[test]
    fn left_inserts_at_the_caret() {
        let mut c = typed("hello wrold");
        for _ in 0..3 {
            key(&mut c, KeyCode::Left);
        }
        key(&mut c, KeyCode::Char('X'));
        assert_eq!(sent(&mut c), "hello wrXold");
    }

    #[test]
    fn ctrl_a_goes_home_and_types_nothing() {
        let mut c = typed("abc def");
        ctrl(&mut c, 'a');
        key(&mut c, KeyCode::Char('1'));
        key(&mut c, KeyCode::Delete);
        key(&mut c, KeyCode::Char('2'));
        assert_eq!(sent(&mut c), "12bc def");
    }

    #[test]
    fn right_home_end_and_ctrl_e() {
        let mut c = typed("abc");
        key(&mut c, KeyCode::Home);
        key(&mut c, KeyCode::Right);
        key(&mut c, KeyCode::Char('X'));
        assert_eq!(c.text(), "aXbc");
        key(&mut c, KeyCode::End);
        key(&mut c, KeyCode::Char('Y'));
        ctrl(&mut c, 'a');
        ctrl(&mut c, 'e');
        key(&mut c, KeyCode::Char('Z'));
        assert_eq!(c.text(), "aXbcYZ");
        // Right at the end and Left at the start stay put.
        key(&mut c, KeyCode::Right);
        assert_eq!(c.caret(), c.text().len());
        key(&mut c, KeyCode::Home);
        key(&mut c, KeyCode::Left);
        assert_eq!(c.caret(), 0);
    }

    #[test]
    fn home_and_end_stay_on_the_caret_line() {
        let mut c = typed("one");
        press(&mut c, KeyCode::Enter, KeyModifiers::SHIFT);
        for ch in "two".chars() {
            key(&mut c, KeyCode::Char(ch));
        }
        key(&mut c, KeyCode::Home);
        key(&mut c, KeyCode::Char('>'));
        assert_eq!(c.text(), "one\n>two");
        ctrl(&mut c, 'e');
        assert_eq!(c.caret(), c.text().len());
    }

    #[test]
    fn backspace_and_delete_remove_around_the_caret() {
        let mut c = typed("abcd");
        key(&mut c, KeyCode::Left);
        key(&mut c, KeyCode::Left);
        key(&mut c, KeyCode::Backspace);
        assert_eq!(c.text(), "acd");
        key(&mut c, KeyCode::Delete);
        assert_eq!(c.text(), "ad");
        key(&mut c, KeyCode::End);
        key(&mut c, KeyCode::Delete);
        assert_eq!(c.text(), "ad");
        key(&mut c, KeyCode::Home);
        key(&mut c, KeyCode::Backspace);
        assert_eq!(c.text(), "ad");
    }

    #[test]
    fn ctrl_arrows_and_alt_b_f_move_by_word() {
        let mut c = typed("one two  three");
        press(&mut c, KeyCode::Left, KeyModifiers::CONTROL);
        assert_eq!(&c.text()[c.caret()..], "three");
        press(&mut c, KeyCode::Left, KeyModifiers::CONTROL);
        assert_eq!(&c.text()[c.caret()..], "two  three");
        alt(&mut c, KeyCode::Char('b'));
        assert_eq!(c.caret(), 0);
        alt(&mut c, KeyCode::Char('f'));
        assert_eq!(&c.text()[..c.caret()], "one");
        press(&mut c, KeyCode::Right, KeyModifiers::CONTROL);
        assert_eq!(&c.text()[..c.caret()], "one two");
        press(&mut c, KeyCode::Right, KeyModifiers::CONTROL);
        assert_eq!(c.caret(), c.text().len());
        assert_eq!(c.text(), "one two  three");
    }

    #[test]
    fn ctrl_w_and_alt_backspace_delete_the_word_before() {
        let mut c = typed("git commit  -m");
        ctrl(&mut c, 'w');
        assert_eq!(c.text(), "git commit  ");
        alt(&mut c, KeyCode::Backspace);
        assert_eq!(c.text(), "git ");
        key(&mut c, KeyCode::Home);
        ctrl(&mut c, 'w');
        assert_eq!(c.text(), "git ");
    }

    #[test]
    fn ctrl_u_clears_the_line() {
        let mut c = typed("abc");
        key(&mut c, KeyCode::Left);
        ctrl(&mut c, 'u');
        assert_eq!((c.text(), c.caret()), ("", 0));
    }

    #[test]
    fn an_unhandled_chord_never_types_its_letter() {
        let mut c = typed("ab");
        ctrl(&mut c, 'x');
        ctrl(&mut c, 'k');
        alt(&mut c, KeyCode::Char('x'));
        assert_eq!(c.text(), "ab");
        // Ctrl+Alt is AltGr: `@` on many layouts.
        press(
            &mut c,
            KeyCode::Char('@'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        );
        assert_eq!(c.text(), "ab@");
    }

    #[test]
    fn up_and_down_move_between_lines_before_history() {
        let mut c = typed("old");
        assert_eq!(sent(&mut c), "old");
        for ch in "abcd".chars() {
            key(&mut c, KeyCode::Char(ch));
        }
        press(&mut c, KeyCode::Enter, KeyModifiers::SHIFT);
        for ch in "xy".chars() {
            key(&mut c, KeyCode::Char(ch));
        }
        assert!(c.at_bottom());
        key(&mut c, KeyCode::Up);
        assert_eq!(&c.text()[..c.caret()], "ab");
        assert!(!c.at_bottom());
        key(&mut c, KeyCode::End);
        key(&mut c, KeyCode::Down);
        // The column is kept, or the line's end when it is shorter.
        assert_eq!(c.caret(), c.text().len());
        key(&mut c, KeyCode::Up);
        key(&mut c, KeyCode::Up);
        assert_eq!(c.text(), "old");
        key(&mut c, KeyCode::Down);
        assert_eq!(c.text(), "abcd\nxy");
        // ↓ when not browsing keeps what is typed.
        key(&mut c, KeyCode::Down);
        assert_eq!(c.text(), "abcd\nxy");
    }

    #[test]
    fn multi_byte_characters_are_never_split() {
        let mut c = typed("é日本 x");
        key(&mut c, KeyCode::Left);
        key(&mut c, KeyCode::Left);
        key(&mut c, KeyCode::Backspace);
        assert_eq!(c.text(), "é日 x");
        key(&mut c, KeyCode::Left);
        key(&mut c, KeyCode::Char('ü'));
        assert_eq!(c.text(), "éü日 x");
        key(&mut c, KeyCode::Delete);
        assert_eq!(c.text(), "éü x");
        key(&mut c, KeyCode::Home);
        key(&mut c, KeyCode::Right);
        assert_eq!(&c.text()[..c.caret()], "é");
        press(&mut c, KeyCode::Right, KeyModifiers::CONTROL);
        assert_eq!(&c.text()[..c.caret()], "éü");
        key(&mut c, KeyCode::End);
        press(&mut c, KeyCode::Enter, KeyModifiers::SHIFT);
        for ch in "日本".chars() {
            key(&mut c, KeyCode::Char(ch));
        }
        key(&mut c, KeyCode::Up);
        assert_eq!(&c.text()[..c.caret()], "éü");
        ctrl(&mut c, 'w');
        assert_eq!(c.text(), " x\n日本");
    }

    #[test]
    fn paste_lands_at_the_caret() {
        let mut c = typed("ad");
        key(&mut c, KeyCode::Left);
        c.paste("b\nc");
        assert_eq!(c.text(), "ab\ncd");
        assert_eq!(&c.text()[c.caret()..], "d");
    }

    #[test]
    fn set_text_and_history_put_the_caret_at_the_end() {
        let mut c = typed("abc");
        key(&mut c, KeyCode::Home);
        c.set_text("/model ");
        assert_eq!(c.caret(), c.text().len());
        key(&mut c, KeyCode::Home);
        assert!(matches!(
            press(&mut c, KeyCode::Enter, KeyModifiers::NONE),
            Action::Send(Outgoing::Command { .. })
        ));
        key(&mut c, KeyCode::Up);
        assert_eq!(c.caret(), c.text().len());
    }

    #[test]
    fn the_boxed_caret_is_where_typing_goes_on_a_second_line() {
        let mut c = typed("ab");
        press(&mut c, KeyCode::Enter, KeyModifiers::SHIFT);
        for ch in "cd".chars() {
            key(&mut c, KeyCode::Char(ch));
        }
        key(&mut c, KeyCode::Left);
        let area = Rect::new(0, 0, 20, 5);
        let mut buf = Buffer::empty(area);
        let at = c.render_boxed(area, &mut buf, &Theme::colour(), &Boxed::default());
        // Border, then `> ` and `c`: the caret sits on `d`.
        assert_eq!(at, Some(Position::new(5, 2)));
        key(&mut c, KeyCode::Up);
        let at = c.render_boxed(area, &mut buf, &Theme::colour(), &Boxed::default());
        assert_eq!(at, Some(Position::new(5, 1)));
    }
}
