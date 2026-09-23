//! The `fullscreen` layout (decision 0002): the whole screen, drawn from the
//! document the host declared.
//!
//! The regions are the layout node's children, in its order — banner, thread,
//! input, footer. Which exist and in what order is the host's; how each is
//! drawn is this client's. The banner is drawn as the first item of the
//! thread, so it scrolls away like the rest of the transcript instead of
//! costing rows for the whole session.
//!
//! # The thread is virtualized
//!
//! Its items are the banner, the session's turns in order, then the host's
//! notices. Only what is in view is measured and drawn: the walk starts at the
//! bottom and stops once the viewport (plus the scroll offset) is filled, so a
//! session with a thousand turns costs what the screen shows. A settled turn's
//! height is cached by `(turn, width)` — it can no longer change. The scroll
//! offset is rows up from the bottom: `0` follows the newest line, and while
//! scrolled up the view holds its place as content arrives below.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use orrery_client::TurnView;
use orrery_proto::{AgentState as HostState, InputMode, NodeId, NodeKind, UiDoc};

use super::App;
use crate::composer::CommandSpec;
use crate::live::{LiveRegion, Pin};
use crate::widgets;
use crate::widgets::pixel::AgentState;

/// One thing in the thread.
enum Item {
    /// The banner node's facts, as the banner widget reads them.
    Banner(serde_json::Value),
    /// A turn, by index into the store's turns; `pinned` when the agent's
    /// state rides on it.
    Turn { at: usize, pinned: bool },
    /// A host notice: a node in the thread's children.
    Notice(NodeId),
}

/// A blank row between items, so turns read as turns.
const GAP: u16 = 1;

/// The design's state, from the host's.
fn state_of(state: HostState) -> AgentState {
    match state {
        HostState::Loading => AgentState::Loading,
        HostState::Thinking => AgentState::Thinking,
        HostState::Executing => AgentState::Executing,
        HostState::Waiting => AgentState::Waiting,
        HostState::Done => AgentState::Done,
        HostState::Error => AgentState::Error,
        _ => AgentState::Idle,
    }
}

impl App {
    /// Whether the host declared a fullscreen layout.
    pub(super) fn fullscreen(&self) -> bool {
        self.may_fill
            && self.store.ui().is_some_and(|doc| {
            matches!(
                doc.nodes.get(&doc.root).map(|n| &n.kind),
                Some(NodeKind::Layout { .. })
            )
        })
    }

    /// Take in a change to the document: the commands the input completes,
    /// the model the footer names, and when the agent's state last moved.
    pub(super) fn sync_ui(&mut self) {
        let Some(doc) = self.store.ui() else { return };
        if self.ui_at.is_none() {
            self.ui_at = Some(self.now_ms);
        }
        let mut commands = None;
        let mut model = None;
        let mut status = None;
        for node in doc.nodes.values() {
            match &node.kind {
                NodeKind::Input { commands: c, .. } => commands = Some(c.clone()),
                NodeKind::Banner { model: m, .. } => model = Some(m.clone()),
                NodeKind::Status { state, title, .. } => status = Some((*state, title.clone())),
                _ => {}
            }
        }
        if let Some(commands) = commands {
            self.commands = commands
                .into_iter()
                .map(|c| CommandSpec {
                    name: c.name,
                    args: c.args,
                    summary: c.summary,
                })
                .collect();
        }
        if let Some(model) = model {
            self.model = model;
        }
        if status != self.status_seen {
            self.status_seen = status;
            self.status_at = self.now_ms;
        }
    }

    /// Whether the agent's state is still moving on screen: a running state
    /// always, `done` and `error` for their one play.
    pub(super) fn state_moving(&self) -> bool {
        match self.status_seen.as_ref().map(|(state, _)| state_of(*state)) {
            Some(
                AgentState::Loading
                | AgentState::Thinking
                | AgentState::Executing
                | AgentState::Waiting,
            ) => true,
            Some(state @ (AgentState::Done | AgentState::Error)) => {
                self.now_ms.saturating_sub(self.status_at) < state.cycle_ms() + 100
            }
            _ => false,
        }
    }

    /// Whether the banner's mark is still tracing itself.
    pub(super) fn opening(&self) -> bool {
        self.ui_at
            .is_some_and(|at| self.now_ms.saturating_sub(at) < widgets::banner::INTRO_MS + 100)
    }

    /// The input node: what it is for and what it says.
    fn input_node(&self) -> Option<(InputMode, String)> {
        let doc = self.store.ui()?;
        doc.nodes.values().find_map(|n| match &n.kind {
            NodeKind::Input {
                mode, placeholder, ..
            } => Some((*mode, placeholder.clone())),
            _ => None,
        })
    }

    /// The pin the agent's state puts on the thread's newest turn, if the
    /// state is one worth showing: always while something runs or waits, one
    /// play of `done` or `error`, never `idle`.
    fn ui_pin(&self, width: u16) -> Option<Pin> {
        let doc = self.store.ui()?;
        let (state, title, detail) = doc.nodes.values().find_map(|n| match &n.kind {
            NodeKind::Status {
                state,
                title,
                detail,
                ..
            } => Some((state_of(*state), title.clone(), detail.clone())),
            _ => None,
        })?;
        let age = self.now_ms.saturating_sub(self.status_at);
        let running = matches!(
            state,
            AgentState::Loading | AgentState::Thinking | AgentState::Executing | AgentState::Waiting
        );
        let showing = running
            || (matches!(state, AgentState::Done | AgentState::Error) && age < state.cycle_ms());
        if !showing {
            return None;
        }
        let title = if running {
            format!("{title} · {}s", age / 1000)
        } else {
            title
        };
        let style = match state {
            AgentState::Waiting => self.theme.text(Some(orrery_proto::TextStyle::Warning)),
            AgentState::Done => self.theme.text(Some(orrery_proto::TextStyle::Success)),
            AgentState::Error => self.theme.text(Some(orrery_proto::TextStyle::Error)),
            _ => self.theme.accent(),
        };
        let marked = self.theme.colour && width >= widgets::pixel::PIN_COLS + 24;
        let title = if marked {
            title
        } else {
            let glyph =
                super::SPINNER[usize::try_from(self.now_ms / 120).unwrap_or(0) % super::SPINNER.len()];
            format!("{glyph} {title}")
        };
        Some(Pin {
            state,
            ms: age,
            title,
            detail: detail.unwrap_or_default(),
            style,
            marked,
        })
    }

    /// The line a turn was started by: the host's echo, else what this
    /// client saw typed.
    fn echo(&self, turn: &TurnView) -> Option<String> {
        self.store
            .ui()
            .and_then(|doc| doc.turns.get(&turn.id))
            .and_then(|meta| meta.echo.clone())
            .or_else(|| self.prompts.get(&turn.id).cloned())
    }

    /// The thread's items, oldest first.
    fn items(&self, doc: &UiDoc, pinned: bool) -> Vec<Item> {
        let mut items = Vec::new();
        if let Some(banner) = doc.nodes.values().find_map(|n| match &n.kind {
            NodeKind::Banner {
                version,
                workspace,
                trusted,
                model,
                ..
            } => Some(serde_json::json!({
                "version": version,
                "workspace": workspace,
                "trusted": trusted,
                "model": model,
            })),
            _ => None,
        }) {
            items.push(Item::Banner(banner));
        }
        let turns = &self.store.state().turns;
        let last = turns.len().checked_sub(1);
        for at in 0..turns.len() {
            items.push(Item::Turn {
                at,
                pinned: pinned && Some(at) == last,
            });
        }
        if let Some(thread) = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Thread {}))
        {
            items.extend(thread.children.iter().cloned().map(Item::Notice));
        }
        items
    }

    /// Rows an item takes, gap included.
    fn item_height(&mut self, doc: &UiDoc, item: &Item, width: u16, pin: Option<&Pin>) -> u16 {
        let body = match item {
            Item::Banner(payload) => widgets::banner::measure(payload, width),
            Item::Turn { at, pinned } => {
                let turn = &self.store.state().turns[*at];
                let echo = self.echo(turn);
                match (pinned, pin) {
                    (true, Some(pin)) => {
                        LiveRegion::measure_pinned(Some(turn), echo.as_deref(), pin, width)
                    }
                    _ if turn.settled => {
                        let key = (turn.id.clone(), width);
                        if let Some(h) = self.heights.get(&key) {
                            *h
                        } else {
                            let h = App::turn_height_with(turn, echo.as_deref(), width);
                            self.heights.insert(key, h);
                            h
                        }
                    }
                    _ => LiveRegion::measure_with(Some(turn), echo.as_deref(), width),
                }
            }
            Item::Notice(id) => widgets::node::measure(doc, id, width),
        };
        if body == 0 { 0 } else { body.saturating_add(GAP) }
    }

    /// Draw one item into a buffer of its own height.
    fn draw_item(&self, doc: &UiDoc, item: &Item, width: u16, height: u16, pin: Option<&Pin>) -> Buffer {
        let area = Rect::new(0, 0, width, height.saturating_sub(GAP).max(1));
        let mut buf = Buffer::empty(Rect::new(0, 0, width, height.max(1)));
        match item {
            Item::Banner(payload) => {
                let opening = self.ui_at.map(|at| self.now_ms.saturating_sub(at));
                widgets::banner::render_at(payload, opening, area, &mut buf, &self.theme);
            }
            Item::Turn { at, pinned } => {
                let turn = &self.store.state().turns[*at];
                let echo = self.echo(turn);
                if *pinned || !turn.settled {
                    self.live.render_pinned(
                        Some(turn),
                        echo.as_deref(),
                        pin.filter(|_| *pinned),
                        area,
                        &mut buf,
                        &self.theme,
                    );
                } else {
                    let mut own = Buffer::empty(area);
                    App::draw_turn_with(turn, echo.as_deref(), &mut own, &self.theme);
                    buf.merge(&own);
                }
            }
            Item::Notice(id) => widgets::node::render_at(
                doc,
                id,
                self.node_cursor.get(id.as_str()).map(String::as_str),
                area,
                &mut buf,
                &self.theme,
            ),
        }
        buf
    }

    /// The thread: the window of items the scroll offset puts in view.
    fn draw_thread(&mut self, area: Rect, buf: &mut Buffer) {
        self.thread_rows = area.height;
        let Some(doc) = self.store.ui().cloned() else { return };
        let pin = self.ui_pin(area.width);
        let items = self.items(&doc, pin.is_some());
        let width = area.width;

        // While scrolled up, hold the view where it is as content grows below.
        if self.scroll > 0 {
            let total: u32 = (0..items.len())
                .map(|i| u32::from(self.item_height(&doc, &items[i], width, pin.as_ref())))
                .sum();
            if let Some(before) = self.last_total
                && total > before
            {
                let grew = u16::try_from(total - before).unwrap_or(u16::MAX);
                self.scroll = self.scroll.saturating_add(grew);
            }
            self.last_total = Some(total);
        } else {
            self.last_total = None;
        }

        // Walk up from the newest item until the viewport, plus the offset, is
        // filled. Nothing above that is measured.
        let need = u32::from(area.height) + u32::from(self.scroll);
        let mut placed: Vec<(usize, u16)> = Vec::new();
        let mut filled: u32 = 0;
        let mut reached_top = true;
        for i in (0..items.len()).rev() {
            let h = self.item_height(&doc, &items[i], width, pin.as_ref());
            if h == 0 {
                continue;
            }
            placed.push((i, h));
            filled += u32::from(h);
            if filled >= need && i > 0 {
                reached_top = false;
                break;
            }
        }
        // At the top of the transcript there is nothing further to scroll to.
        if reached_top {
            let most = filled.saturating_sub(u32::from(area.height));
            self.scroll = self.scroll.min(u16::try_from(most).unwrap_or(u16::MAX));
        }

        // Short content sits at the top, as a transcript does; long content
        // is anchored at the bottom, offset by the scroll.
        let bottom: i64 = if reached_top && filled <= u32::from(area.height) {
            i64::from(area.y) + i64::from(filled)
        } else {
            i64::from(area.y) + i64::from(area.height) + i64::from(self.scroll)
        };
        let mut edge = bottom;
        for (i, h) in placed {
            let top = edge - i64::from(h);
            let first = i64::from(area.y).max(top);
            let last = (i64::from(area.y) + i64::from(area.height)).min(edge);
            if first < last {
                let drawn = self.draw_item(&doc, &items[i], width, h, pin.as_ref());
                for y in first..last {
                    let from = u16::try_from(y - top).unwrap_or(0);
                    let to = u16::try_from(y).unwrap_or(0);
                    for x in 0..width {
                        buf[(area.x + x, to)] = drawn[(x, from)].clone();
                    }
                }
            }
            edge = top;
        }

        if self.scroll > 0 {
            let hint = "↓ more below · ctrl+end to follow";
            let row = area.height.saturating_sub(1);
            let x = area.width.saturating_sub(u16::try_from(hint.chars().count()).unwrap_or(0) + 1);
            widgets::put(
                buf,
                Rect {
                    x: area.x + x,
                    width: area.width - x,
                    ..area
                },
                row,
                hint,
                self.theme.muted(),
            );
        }
    }

    /// The node that takes the keys: the newest list with an action, or
    /// button, in the thread — the question the host is waiting on.
    fn active_node(&self) -> Option<(NodeId, NodeKind)> {
        let doc = self.store.ui()?;
        let thread = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Thread {}))?;
        thread.children.iter().rev().find_map(|id| {
            let node = doc.nodes.get(id)?;
            match &node.kind {
                NodeKind::List {
                    action: Some(_), ..
                }
                | NodeKind::Button { .. } => Some((id.clone(), node.kind.clone())),
                _ => None,
            }
        })
    }

    /// Keys for the active node: ↑↓ move a list's cursor over what can be
    /// chosen, Enter chooses or presses. `None` when there is no such node or
    /// the key is not one of those, so it falls through.
    pub(super) fn node_key(
        &mut self,
        key: crossterm::event::KeyEvent,
    ) -> Option<Vec<crate::event::Outgoing>> {
        use crossterm::event::KeyCode;
        let (id, kind) = self.active_node()?;
        if key.code == KeyCode::Esc {
            return Some(vec![crate::event::Outgoing::Cancel]);
        }
        match (&kind, key.code) {
            (
                NodeKind::List {
                    items,
                    selected,
                    action: Some(action),
                },
                code,
            ) => {
                let enabled: Vec<&str> = items
                    .iter()
                    .filter(|i| !i.disabled)
                    .map(|i| i.value.as_str())
                    .collect();
                let first = enabled.first().copied()?;
                let at = self
                    .node_cursor
                    .get(id.as_str())
                    .map(String::as_str)
                    .or(selected.as_deref())
                    .filter(|v| enabled.contains(v))
                    .unwrap_or(first)
                    .to_owned();
                let pos = enabled.iter().position(|v| *v == at).unwrap_or(0);
                match code {
                    KeyCode::Up | KeyCode::Down => {
                        let next = if code == KeyCode::Up {
                            pos.checked_sub(1).unwrap_or(enabled.len() - 1)
                        } else {
                            (pos + 1) % enabled.len()
                        };
                        self.node_cursor
                            .insert(id.as_str().to_owned(), enabled[next].to_owned());
                        self.dirty = true;
                        Some(Vec::new())
                    }
                    KeyCode::Enter => {
                        self.node_cursor.remove(id.as_str());
                        Some(vec![crate::event::Outgoing::UiIntent {
                            node: id.as_str().to_owned(),
                            action: action.0.clone(),
                            value: serde_json::Value::String(at),
                        }])
                    }
                    _ => None,
                }
            }
            (NodeKind::Button { action, .. }, KeyCode::Enter) => {
                Some(vec![crate::event::Outgoing::UiIntent {
                    node: id.as_str().to_owned(),
                    action: action.0.clone(),
                    value: serde_json::Value::Null,
                }])
            }
            _ => None,
        }
    }

    /// Scroll the thread by `rows`: positive is up, into the past.
    pub fn scroll_by(&mut self, rows: i32) {
        let next = i32::from(self.scroll) + rows;
        self.scroll = u16::try_from(next.max(0)).unwrap_or(u16::MAX);
        self.dirty = true;
    }

    /// Back to following the newest line.
    pub fn follow(&mut self) {
        self.scroll = 0;
        self.last_total = None;
        self.dirty = true;
    }

    /// Rows up from the bottom the thread is scrolled; `0` is following.
    #[must_use]
    pub fn scrolled(&self) -> u16 {
        self.scroll
    }

    /// The fullscreen screen: thread (banner first), queued lines, consent,
    /// input, and the footer or the command hints in its place.
    pub(super) fn draw_fullscreen(&mut self, buf: &mut Buffer) {
        let area = buf.area;
        let suggestions: Vec<CommandSpec> = self.suggestions().into_iter().cloned().collect();
        let hint_h = u16::try_from(suggestions.len().min(6)).unwrap_or(6);
        let footer_h = u16::from(hint_h == 0);
        let node = self.input_node();
        let masked = self.answering_secret()
            || (self.asking().is_none() && matches!(node, Some((InputMode::Secret, _))));
        let composer_h = self.composer.boxed_height(masked);
        let prompt = self.prompt().cloned();
        let consent_h = if prompt.is_some() {
            widgets::question::CONSENT_HEIGHT
        } else {
            0
        };
        let queued_h = u16::try_from(self.queued.len().min(3)).unwrap_or(3);
        let chrome = footer_h + composer_h + consent_h + hint_h + queued_h;
        let thread = Rect {
            height: area.height.saturating_sub(chrome),
            ..area
        };
        self.draw_thread(thread, buf);

        let row = |y: u16, h: u16| Rect {
            x: area.x,
            y,
            width: area.width,
            height: h,
        };
        let mut y = area.y + thread.height;
        for (_, line) in self.queued.iter().take(3) {
            widgets::put(
                buf,
                row(y, 1),
                0,
                &widgets::elide(&format!("  ⎿ queued: {line}"), usize::from(area.width)),
                self.theme.muted(),
            );
            y += 1;
        }
        if let Some(prompt) = &prompt {
            let remaining = self.remaining_ms(prompt);
            widgets::question::consent_bar(prompt, remaining, row(y, consent_h), buf, &self.theme);
            y += consent_h;
        }
        // The host says what the empty box says. The consent bar outranks it:
        // it is this client's own chrome and takes the keys.
        let placeholder = match (&prompt, &node) {
            (Some(_), _) => "answer above: a allow once · s always · d deny".to_owned(),
            (None, Some((_, said))) => said.clone(),
            (None, None) => super::PROMPT.to_owned(),
        };
        self.composer
            .render_boxed(row(y, composer_h), buf, &self.theme, masked, &placeholder);
        y += composer_h;
        if hint_h > 0 {
            self.draw_suggestions(&suggestions, y, area, buf);
        } else {
            self.footer
                .render_with(row(y, footer_h), buf, &self.theme, self.model.as_deref());
        }
    }
}
