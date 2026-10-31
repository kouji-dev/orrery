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

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::App;
use crate::event::Outgoing;

impl App {
    /// The key, if it is one the placed surfaces take now.
    pub(super) fn placed_key(&mut self, key: KeyEvent) -> Option<Vec<Outgoing>> {
        if !self.fullscreen() {
            return None;
        }
        let plain = !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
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
            let next = at.map_or(0, |i| i + 1);
            self.pane_focus = self.placed_order.get(next).map(|(id, _)| id.clone());
            return Some(Vec::new());
        }
        let i = at?;
        let region = self.placed_order[i].1;
        let page = usize::from(self.thread_rows.saturating_sub(2).max(1));
        let scroll = |app: &mut Self, by: isize| {
            let s = &mut app.pane_scroll[usize::from(region)];
            *s = s.saturating_add_signed(by);
        };
        let band_step = |app: &mut Self, back: bool| {
            let band: Vec<usize> = (0..app.placed_order.len()).filter(|k| app.placed_order[*k].1 == 2).collect();
            let p = band.iter().position(|k| *k == i).unwrap_or(0);
            let q = if back { p.saturating_sub(1) } else { (p + 1).min(band.len().saturating_sub(1)) };
            app.pane_focus = band.get(q).map(|k| app.placed_order[*k].0.clone());
        };
        match key.code {
            KeyCode::Esc => {
                let (id, _) = self.placed_order.remove(i);
                self.dismissed.insert(id);
                self.pane_focus = None;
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
                self.pane_focus = self.placed_order.get(i).or(self.placed_order.last()).map(|(id, _)| id.clone());
            }
            _ => return None,
        }
        Some(Vec::new())
    }
}
