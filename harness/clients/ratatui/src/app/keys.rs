//! The keys the design gives the fullscreen elements (decision 0007): the
//! overlays this client opens (help, the theme picker), the slash popup's
//! cursor, the thread's focus while scrolled, a selected message's actions,
//! and ctrl+c armed to quit.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::App;
use super::screen::{Overlay, THEMES};
use crate::event::Outgoing;
use crate::paint::ThemeKind;

/// Something this client asks its terminal to do: what a key or a turn
/// changes outside the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Put text on the clipboard (OSC 52).
    Copy(String),
    /// Set the window title.
    Title(String),
    /// Ring the bell.
    Bell,
    /// Post a notification (OSC 9), when the window is not focused.
    Notify(String),
    /// Say what this program is doing (OSC 7501, decision 0205): a record's fields.
    Status(&'static str),
}

impl App {
    /// What the terminal should do, since the last time it was asked.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// The window gained or lost focus: a turn that ends while it is away
    /// rings and says so (element L2·36).
    pub fn focus(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn close_overlay(&mut self) {
        if let Some(Overlay::Theme { was, .. }) = self.overlay.take() {
            self.theme_kind = was;
            self.theme = if was == ThemeKind::Mono {
                crate::theme::Theme::monochrome()
            } else {
                crate::theme::Theme::colour()
            };
            self.rows_clear();
        }
    }

    pub(crate) fn rows_clear(&mut self) {
        self.rows = super::screen::RowCache::default();
    }

    /// Open the theme picker on the theme in use.
    pub fn open_theme_picker(&mut self) {
        let was = self.theme_kind;
        let at = THEMES
            .iter()
            .position(|(id, _)| ThemeKind::named(id) == Some(was))
            .unwrap_or(0);
        self.overlay = Some(Overlay::Theme { at, was });
        self.dirty = true;
    }

    /// Open the key sheet.
    pub fn open_help(&mut self) {
        self.overlay = Some(Overlay::Help {
            filter: String::new(),
        });
        self.dirty = true;
    }

    /// Keys while an overlay is open: it has them all.
    fn overlay_key(&mut self, key: KeyEvent) -> Option<Vec<Outgoing>> {
        let overlay = self.overlay.clone()?;
        match (overlay, key.code) {
            (_, KeyCode::Esc) => self.close_overlay(),
            (Overlay::Help { mut filter }, code) => {
                match code {
                    KeyCode::Char('?') if filter.is_empty() => {
                        self.overlay = None;
                        return Some(Vec::new());
                    }
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        filter.push(c)
                    }
                    KeyCode::Backspace => {
                        filter.pop();
                    }
                    _ => return Some(Vec::new()),
                }
                self.overlay = Some(Overlay::Help { filter });
            }
            (Overlay::Cost, _) => {}
            (
                Overlay::History {
                    mut query,
                    mut back,
                },
                code,
            ) => {
                match code {
                    KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        back += 1
                    }
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        query.push(c);
                        back = 0;
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        back = 0;
                    }
                    KeyCode::Enter => {
                        let (entry, _) = self.history_match(&query, back);
                        self.overlay = None;
                        if !entry.is_empty() {
                            self.composer.set_text(entry);
                        }
                        return Some(Vec::new());
                    }
                    _ => {}
                }
                self.overlay = Some(Overlay::History { query, back });
            }
            (Overlay::Palette { mut query, mut at }, code) => {
                let n = self.palette_entries(&query).len();
                match code {
                    KeyCode::Up => at = at.checked_sub(1).unwrap_or(n.saturating_sub(1)),
                    KeyCode::Down => at = if n == 0 { 0 } else { (at + 1) % n },
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        query.push(c);
                        at = 0;
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        at = 0;
                    }
                    KeyCode::Enter => {
                        let entry = self.palette_entries(&query).get(at).cloned();
                        self.overlay = None;
                        let Some(e) = entry else {
                            return Some(Vec::new());
                        };
                        match e.line.as_str() {
                            "?" => self.open_help(),
                            "/theme" if e.group == "settings" || !self.host_runs("/theme") => {
                                self.open_theme_picker()
                            }
                            _ if e.runs => {
                                self.composer.set_text(e.line);
                                return Some(
                                    self.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
                                );
                            }
                            _ => self.composer.set_text(e.line),
                        }
                        return Some(Vec::new());
                    }
                    _ => {}
                }
                self.overlay = Some(Overlay::Palette { query, at });
            }
            (Overlay::Panes { at }, code) => {
                let rows = self
                    .store
                    .ui()
                    .map(|d| self.pane_toggles(d))
                    .unwrap_or_default();
                let n = rows.len();
                let at = match code {
                    KeyCode::Up => at.checked_sub(1).unwrap_or(n.saturating_sub(1)),
                    KeyCode::Down => {
                        if n == 0 {
                            0
                        } else {
                            (at + 1) % n
                        }
                    }
                    KeyCode::Char(' ') | KeyCode::Enter => {
                        if let Some(r) = rows.get(at) {
                            let k = usize::from(r.side == "right");
                            self.panes_hidden[k] = !self.panes_hidden[k];
                        }
                        at
                    }
                    _ => return Some(Vec::new()),
                };
                self.overlay = Some(Overlay::Panes { at });
            }
            (Overlay::Theme { at, was }, code) => {
                let n = THEMES.len();
                let at = match code {
                    KeyCode::Up => at.checked_sub(1).unwrap_or(n - 1),
                    KeyCode::Down => (at + 1) % n,
                    KeyCode::Enter => {
                        self.overlay = None;
                        self.toasts.push((
                            format!("theme set to {}", THEMES[at].0),
                            "info".into(),
                            self.now_ms,
                        ));
                        return Some(Vec::new());
                    }
                    _ => return Some(Vec::new()),
                };
                // The screen behind redraws in the highlighted theme.
                self.theme_kind = ThemeKind::named(THEMES[at].0).unwrap_or(was);
                self.theme = if self.theme_kind == ThemeKind::Mono {
                    crate::theme::Theme::monochrome()
                } else {
                    crate::theme::Theme::colour()
                };
                self.rows_clear();
                self.overlay = Some(Overlay::Theme { at, was });
            }
        }
        Some(Vec::new())
    }

    /// The fullscreen keys that come before the rest; `None` falls through.
    pub(super) fn screen_key(&mut self, key: KeyEvent) -> Option<Vec<Outgoing>> {
        if !self.fullscreen() {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // ctrl+c again within two seconds quits, whatever is going on (a run
        // is stopped first); the first press still stops, clears, denies or
        // closes, and arms (element L1·11).
        if ctrl && key.code == KeyCode::Char('c') {
            if self
                .armed_at
                .is_some_and(|at| self.now_ms.saturating_sub(at) < 2000)
            {
                self.running = false;
                let mut out = Vec::new();
                if self.busy() {
                    out.push(Outgoing::Cancel);
                }
                out.push(Outgoing::Exit);
                return Some(out);
            }
            self.armed_at = Some(self.now_ms);
            if !self.busy()
                && self.composer.text().is_empty()
                && self.prompt().is_none()
                && self.overlay.is_none()
            {
                return Some(Vec::new());
            }
        } else {
            self.armed_at = None;
        }
        if self.overlay.is_some() {
            return self.overlay_key(key);
        }
        // ctrl+k: the palette; ctrl+r: history, searched in the input.
        if ctrl && key.code == KeyCode::Char('k') && self.takes_typing() {
            self.overlay = Some(Overlay::Palette {
                query: String::new(),
                at: 0,
            });
            return Some(Vec::new());
        }
        // ctrl+p: show or hide each pane for this session (plan 50).
        if ctrl && key.code == KeyCode::Char('p') && self.takes_typing() {
            self.overlay = Some(Overlay::Panes { at: 0 });
            return Some(Vec::new());
        }
        if ctrl
            && key.code == KeyCode::Char('r')
            && self.takes_typing()
            && !self.composer.history().is_empty()
        {
            self.overlay = Some(Overlay::History {
                query: String::new(),
                back: 0,
            });
            return Some(Vec::new());
        }
        // shift+tab cycles the permission mode where the policy has modes;
        // this one has only its default, and says so rather than pretend.
        if key.code == KeyCode::BackTab && self.takes_typing() {
            self.toasts.push((
                "permission modes: only default is wired in this harness".into(),
                "info".into(),
                self.now_ms,
            ));
            return Some(Vec::new());
        }
        // The thread has the keys while scrolled: esc gives them back.
        if self.thread_focus || self.scroll > 0 {
            match key.code {
                KeyCode::Esc => {
                    self.thread_focus = false;
                    self.follow();
                    return Some(Vec::new());
                }
                KeyCode::End => {
                    self.follow();
                    return Some(Vec::new());
                }
                KeyCode::Up if !ctrl && self.scroll > 0 => {
                    self.scroll_by(1);
                    return Some(Vec::new());
                }
                KeyCode::Down if !ctrl && self.scroll > 0 => {
                    self.scroll_by(-1);
                    if self.scroll == 0 {
                        self.thread_focus = false;
                    }
                    return Some(Vec::new());
                }
                _ => {}
            }
        }
        // A selected message: its actions.
        if let Some(at) = self.selected_turn {
            let n = self.store.state().turns.len();
            match key.code {
                KeyCode::Esc => self.selected_turn = None,
                KeyCode::Up => self.selected_turn = self.prompted_before(at).or(Some(at)),
                KeyCode::Down => self.selected_turn = self.prompted_after(at),
                // ctrl+o on a selected turn: its tool calls whole, or back to
                // their preview (element L2·13).
                KeyCode::Char('o') if ctrl => {
                    let ids: Vec<String> = self
                        .store
                        .state()
                        .turns
                        .get(at)
                        .map(|t| {
                            t.surfaces
                                .iter()
                                .filter(|s| matches!(&s.kind, orrery_proto::SurfaceKind::Stack { children, .. } if orrery_cells::from::is_tool_call(children)))
                                .map(|s| s.id.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    let open = ids.iter().all(|id| self.expanded_tools.contains(id));
                    for id in ids {
                        if open {
                            self.expanded_tools.remove(&id);
                        } else {
                            self.expanded_tools.insert(id);
                        }
                    }
                }
                KeyCode::Char('c') => {
                    let text = self.turn_text(at);
                    self.effects.push(super::keys::Effect::Copy(text.clone()));
                    let lines = text.lines().count();
                    self.toasts.push((
                        format!("copied {lines} line{}", if lines == 1 { "" } else { "s" }),
                        "success".into(),
                        self.now_ms,
                    ));
                    self.selected_turn = None;
                }
                KeyCode::Char('e') => {
                    if let Some(line) = self.store.state().turns.get(at).and_then(|t| self.echo(t))
                    {
                        self.composer.set_text(line);
                    }
                    self.selected_turn = None;
                }
                KeyCode::Char('r') => {
                    let line = self.store.state().turns.get(at).and_then(|t| self.echo(t));
                    self.selected_turn = None;
                    if let Some(line) = line
                        && !self.busy()
                    {
                        self.typed.push_back(line.clone());
                        return Some(vec![Outgoing::Submit(line)]);
                    }
                }
                _ => return Some(Vec::new()),
            }
            let _ = n;
            self.rows_clear();
            return Some(Vec::new());
        }
        // shift+↑ from the input selects the newest prompt (element L1·3).
        if key.code == KeyCode::Up && key.modifiers.contains(KeyModifiers::SHIFT) {
            let n = self.store.state().turns.len();
            self.selected_turn = self.prompted_before(n);
            self.rows_clear();
            return Some(Vec::new());
        }
        // The slash popup's cursor.
        if let Some(n) = self.slash_matches() {
            match key.code {
                KeyCode::Up => {
                    self.slash_at = self.slash_at.checked_sub(1).unwrap_or(n.saturating_sub(1));
                    return Some(Vec::new());
                }
                KeyCode::Down => {
                    self.slash_at = if n == 0 { 0 } else { (self.slash_at + 1) % n };
                    return Some(Vec::new());
                }
                KeyCode::Tab if n > 0 || self.prompt().is_none() => {
                    if let Some(name) = self.slash_pick() {
                        self.composer.set_text(format!("{name} "));
                    }
                    self.slash_at = 0;
                    return Some(Vec::new());
                }
                KeyCode::Enter
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) =>
                {
                    if let Some(name) = self.slash_pick() {
                        self.composer.set_text(name);
                    }
                    self.slash_at = 0;
                }
                // Stopping outranks closing the list while a question waits.
                KeyCode::Esc if self.prompt().is_none() => {
                    self.composer.set_text(String::new());
                    self.slash_at = 0;
                    return Some(Vec::new());
                }
                _ => self.slash_at = 0,
            }
        }
        // 1-3 on an empty input put the welcome's suggestion in it.
        if let KeyCode::Char(c @ '1'..='9') = key.code
            && self.composer.text().is_empty()
            && self.takes_typing()
            && let Some(s) = self.suggestion(usize::from(c as u8 - b'1'))
        {
            self.composer.set_text(s);
            return Some(Vec::new());
        }
        // backspace with nothing typed after a pasted chip drops the paste;
        // esc clears a refused paste's error.
        if let Some((pasted, _)) = self.paste_chip.clone()
            && self.composer.text().contains(pasted.as_str())
            && key.code == KeyCode::Backspace
            && self.composer.text().ends_with(pasted.as_str())
            && self.composer.caret() == self.composer.text().len()
        {
            let rest = self.composer.text().replacen(pasted.as_str(), "", 1);
            self.composer.set_text(rest);
            self.paste_chip = None;
            return Some(Vec::new());
        }
        if self.input_error.is_some()
            && matches!(
                key.code,
                KeyCode::Esc | KeyCode::Char(_) | KeyCode::Backspace
            )
        {
            self.input_error = None;
            if key.code == KeyCode::Esc {
                return Some(Vec::new());
            }
        }
        // `?` on an empty input: the key sheet.
        if key.code == KeyCode::Char('?') && self.composer.text().is_empty() && self.takes_typing()
        {
            self.open_help();
            return Some(Vec::new());
        }
        None
    }

    /// The welcome's `n`-th suggestion, while the welcome is in the thread.
    fn suggestion(&self, n: usize) -> Option<String> {
        let doc = self.store.ui()?;
        doc.nodes.values().find_map(|node| match &node.kind {
            orrery_proto::NodeKind::Element { el, props } if el == "firstrun" => props
                .get("suggestions")?
                .get(n)?
                .as_str()
                .map(str::to_owned),
            _ => None,
        })
    }

    /// How many commands the popup lists, while one is being typed.
    fn slash_matches(&self) -> Option<usize> {
        let text = self.composer.text();
        if !text.starts_with('/') || text.contains(char::is_whitespace) || !self.takes_typing() {
            return None;
        }
        // Every match: the popup scrolls to follow the cursor.
        Some(
            self.all_commands()
                .iter()
                .filter(|c| c.name.starts_with(text))
                .count(),
        )
    }

    fn slash_pick(&self) -> Option<String> {
        let text = self.composer.text();
        self.all_commands()
            .iter()
            .filter(|c| c.name.starts_with(text))
            .nth(self.slash_at)
            .map(|c| c.name.clone())
    }

    fn prompted_before(&self, at: usize) -> Option<usize> {
        let turns = &self.store.state().turns;
        (0..at.min(turns.len()))
            .rev()
            .find(|&i| self.echo(&turns[i]).is_some_and(|e| !e.starts_with('/')))
    }

    fn prompted_after(&self, at: usize) -> Option<usize> {
        let turns = &self.store.state().turns;
        (at + 1..turns.len()).find(|&i| self.echo(&turns[i]).is_some_and(|e| !e.starts_with('/')))
    }

    /// A turn's answer as plain text: what `c` copies.
    fn turn_text(&self, at: usize) -> String {
        let Some(turn) = self.store.state().turns.get(at) else {
            return String::new();
        };
        turn.surfaces
            .iter()
            .filter_map(|s| match &s.kind {
                orrery_proto::SurfaceKind::Markdown { value, .. } => Some(value.clone()),
                orrery_proto::SurfaceKind::Text { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}
