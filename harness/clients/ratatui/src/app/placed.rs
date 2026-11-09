//! Placed surfaces in fullscreen (plan 41 W3.2, decision 0087): the keys.
//!
//! `F6` moves the keys into the panes and the band, one placed surface at a
//! time, and back to the input after the last. While one has them: `↑↓` and
//! `PgUp`/`PgDn` scroll its pane (each pane keeps its own scroll) or move along
//! the band, `Esc` closes it for this session and gives the keys back
//! (decision 0088 §1), `x` or `Delete` (its ✕) closes it and moves to the
//! next. `F6` past the last leaves without closing. `^C`, `^D`, `Enter` and
//! `Tab` keep their meaning: they fall through untouched.
//!
//! Dismissing is this client's own: the host has no intent for it yet, so
//! another attached client still draws the surface.
//!
//! A catalog component (plan 42 W3.2, board `H2-Input-38-keys`) takes the
//! keys first while it has focus: `Tab` / `Shift+Tab` between its controls,
//! `↑↓` / `j k` move, `←→` / `h l` switch tabs, `Enter` activates, `Space`
//! presses or toggles. Only a committed action leaves, as `ui.intent`; what
//! it does not take falls through to the above. `Shift+F6` cycles backwards.
//!
//! While a component is typing (`catalog::typing`), characters, `Backspace`
//! and `Esc` are its own, `Enter` sends (`Key::Submit`, the prompt's chord)
//! and `Shift+Enter` / `Alt+Enter` is a newline. `Esc` leaves typing first;
//! the next `Esc` dismisses.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_cells::catalog::{self, Key, Reply};
use orrery_proto::{NodeId, NodeKind};

use super::App;
use crate::event::Outgoing;

impl App {
    /// The key, if it is one the placed surfaces take now.
    pub(super) fn placed_key(&mut self, key: KeyEvent) -> Option<Vec<Outgoing>> {
        if !self.fullscreen() {
            return None;
        }
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let at = self
            .pane_focus
            .as_ref()
            .and_then(|f| self.placed_order.iter().position(|(id, _)| id == f));
        if at.is_none() {
            self.pane_focus = None;
        }
        if key.code == KeyCode::F(6) && plain {
            if self.placed_order.is_empty() {
                return None;
            }
            let next = if key.modifiers.contains(KeyModifiers::SHIFT) {
                // Back: from the prompt to the last, from the first to the prompt.
                at.map_or(Some(self.placed_order.len() - 1), |i| i.checked_sub(1))
            } else {
                Some(at.map_or(0, |i| i + 1))
            };
            self.pane_focus = next
                .and_then(|n| self.placed_order.get(n))
                .map(|(id, _)| id.clone());
            if let Some(id) = self.pane_focus.clone()
                && let Some(root) = self.component_at(&id)
            {
                catalog::enter(
                    &root,
                    self.catalog_views
                        .entry(id.as_str().to_owned())
                        .or_default(),
                );
            }
            return Some(Vec::new());
        }
        let i = at?;
        if let Some(out) = self.component_key(&self.placed_order[i].0.clone(), key, plain) {
            return Some(out);
        }
        let region = self.placed_order[i].1;
        let page = usize::from(self.thread_rows.saturating_sub(2).max(1));
        let scroll = |app: &mut Self, by: isize| {
            let s = &mut app.pane_scroll[usize::from(region)];
            *s = s.saturating_add_signed(by);
        };
        let band_step = |app: &mut Self, back: bool| {
            let band: Vec<usize> = (0..app.placed_order.len())
                .filter(|k| app.placed_order[*k].1 == 2)
                .collect();
            let p = band.iter().position(|k| *k == i).unwrap_or(0);
            let q = if back {
                p.saturating_sub(1)
            } else {
                (p + 1).min(band.len().saturating_sub(1))
            };
            app.pane_focus = band.get(q).map(|k| app.placed_order[*k].0.clone());
        };
        match key.code {
            KeyCode::Esc => {
                let (id, _) = self.placed_order.remove(i);
                self.dismissed.insert(id);
                self.pane_focus = None;
            }
            // A pane of tabs: ← → switch the one shown, as in Ink.
            KeyCode::Left | KeyCode::Right if region < 2 => {
                let tabs: Vec<usize> = (0..self.placed_order.len())
                    .filter(|k| self.placed_order[*k].1 == region)
                    .collect();
                let p = tabs.iter().position(|k| *k == i).unwrap_or(0);
                let q = if key.code == KeyCode::Left {
                    (p + tabs.len() - 1) % tabs.len()
                } else {
                    (p + 1) % tabs.len()
                };
                let id = self.placed_order[tabs[q]].0.clone();
                if let Some(root) = self.component_at(&id) {
                    catalog::enter(
                        &root,
                        self.catalog_views
                            .entry(id.as_str().to_owned())
                            .or_default(),
                    );
                }
                self.pane_focus = Some(id);
            }
            KeyCode::Up if region == 2 => band_step(self, true),
            KeyCode::Down if region == 2 => band_step(self, false),
            KeyCode::Up => scroll(self, -1),
            KeyCode::Down => scroll(self, 1),
            KeyCode::PageUp if region < 2 => scroll(self, -(page as isize)),
            KeyCode::PageDown if region < 2 => scroll(self, page as isize),
            KeyCode::Char('x') | KeyCode::Delete if plain => {
                let (id, _) = self.placed_order.remove(i);
                self.dismissed.insert(id);
                self.pane_focus = self
                    .placed_order
                    .get(i)
                    .or(self.placed_order.last())
                    .map(|(id, _)| id.clone());
            }
            _ => return None,
        }
        Some(Vec::new())
    }

    /// A placed component's bound tree, when `id` is one and binds.
    fn component_at(&self, id: &NodeId) -> Option<orrery_proto::catalog::Node> {
        let doc = self.store.ui()?;
        let NodeKind::Component { component, data } = &doc.nodes.get(id)?.kind else {
            return None;
        };
        self.bound_node(doc, component, data, id.as_str())
    }

    /// A press on the surface `id`, resolved to its event and context.
    fn resolve_press(
        &self,
        id: &NodeId,
        action: String,
        value: serde_json::Value,
    ) -> (String, serde_json::Value) {
        let Some(doc) = self.store.ui() else {
            return (action, value);
        };
        let Some(NodeKind::Component { component, data }) = doc.nodes.get(id).map(|n| &n.kind)
        else {
            return (action, value);
        };
        let now = self
            .data_root
            .pointer(data)
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let view = self
            .catalog_views
            .get(id.as_str())
            .cloned()
            .unwrap_or_default();
        catalog::press(
            doc,
            component,
            &catalog::overlay(&now, &view),
            action,
            value,
        )
    }

    /// A key for the focused component, if it takes it.
    fn component_key(&mut self, id: &NodeId, key: KeyEvent, plain: bool) -> Option<Vec<Outgoing>> {
        let typing = self
            .catalog_views
            .get(id.as_str())
            .is_some_and(catalog::typing);
        let newline = key
            .modifiers
            .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT);
        let k = match key.code {
            // Typing (plan 42 audit): characters are text, Enter is the
            // prompt's submit chord and sends, Shift/Alt+Enter is a newline as
            // in the prompt. Esc and Backspace always go to the component
            // first: it passes them on when it is not typing, so Esc leaves
            // typing before it dismisses.
            KeyCode::Char(c) if typing && plain => Key::Char(c),
            KeyCode::Enter if typing && newline => Key::Enter,
            KeyCode::Enter if typing => Key::Submit,
            KeyCode::Esc => Key::Esc,
            KeyCode::Backspace => Key::Backspace,
            KeyCode::Up => Key::Up,
            KeyCode::Down => Key::Down,
            KeyCode::Left => Key::Left,
            KeyCode::Right => Key::Right,
            KeyCode::Char('k') if plain => Key::Up,
            KeyCode::Char('j') if plain => Key::Down,
            KeyCode::Char('h') if plain => Key::Left,
            KeyCode::Char('l') if plain => Key::Right,
            KeyCode::Char(' ') if plain => Key::Space,
            KeyCode::Enter if plain => Key::Enter,
            KeyCode::BackTab => Key::BackTab,
            KeyCode::Tab if key.modifiers.contains(KeyModifiers::SHIFT) => Key::BackTab,
            KeyCode::Tab => Key::Tab,
            // Any other character may start typing into the focused input.
            KeyCode::Char(c) if plain => Key::Char(c),
            _ => return None,
        };
        let root = self.component_at(id)?;
        match catalog::key(
            &root,
            self.catalog_views
                .entry(id.as_str().to_owned())
                .or_default(),
            k,
        ) {
            Reply::Pass => None,
            Reply::Moved => Some(Vec::new()),
            // A press is resolved here, against the data model with what was
            // typed laid over it (decision 0122 §4): the host gets the event's
            // name and its context.
            Reply::Act { action, value } => {
                let (action, value) = self.resolve_press(id, action, value);
                Some(vec![Outgoing::UiIntent {
                    node: id.as_str().to_owned(),
                    action,
                    value,
                }])
            }
        }
    }
}
