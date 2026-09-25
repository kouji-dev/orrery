//! The `fullscreen` layout (decision 0002): the whole screen, drawn from the
//! document the host declared.
//!
//! The regions are the layout node's children, in its order — banner, thread,
//! dock, input, footer. Which exist and in what order is the host's; how each
//! is drawn is this client's. The banner is drawn as the first item of the
//! thread, so it scrolls away like the rest of the transcript instead of
//! costing rows for the whole session.
//!
//! # The dock (decision 0004)
//!
//! When the layout declares a dock, whatever is waiting on an answer — the
//! live run's pending question or form, or the node the host waits on — is
//! drawn there, directly above the input, under its title, and not in the
//! thread. Once answered, the host closes it into one `✓` line, which is
//! thread content again. A layout without a dock keeps it in the thread.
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

use std::collections::HashMap;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use orrery_client::{SurfaceView, TurnView};
use orrery_proto::{AgentState as HostState, InputMode, NodeId, NodeKind, SurfaceKind, UiDoc};

use super::App;
use crate::composer::CommandSpec;
use crate::live::{Head, LiveRegion, Pin};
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

/// What the dock holds while something waits on an answer.
enum Docked {
    /// The live run's question or form, whole: a stack keeps its facts.
    Surface(SurfaceView),
    /// Nodes: the dock's own children, or the one the host waits on.
    Nodes(Vec<NodeId>),
}

/// Rows the thread keeps however tall the dock is: the dock never pushes the
/// conversation off the screen entirely.
const THREAD_MIN: u16 = 3;

/// How many drawn turns the thread keeps. A screen shows a handful; the rest
/// are what scrolling back over them again finds already drawn.
const DRAWN_KEEP: usize = 64;

/// What the thread keeps between frames (the scroll-lag fix): a settled turn
/// cannot change, so it is measured and drawn once per width and fold.
#[derive(Default)]
pub(crate) struct ThreadCache {
    /// A settled turn's height, gap included, by `(turn, width, open)`.
    heights: HashMap<(String, u16, bool), u16>,
    /// A settled turn drawn, by `(turn, width, open)`, and the frame it was
    /// last on screen.
    drawn: HashMap<(String, u16, bool), (Buffer, u64)>,
    /// The frame being drawn.
    frame: u64,
    /// Bumped whenever a fold opens or closes: the running total restarts.
    pub(crate) folds: u64,
    /// The settled turns at the front of the thread, summed.
    prefix: Option<Prefix>,
}

/// A running total of the first `n` turns' heights.
struct Prefix {
    width: u16,
    folds: u64,
    n: usize,
    sum: u32,
}

impl ThreadCache {
    /// Keep the most recently shown drawn turns, drop the rest.
    fn evict(&mut self) {
        if self.drawn.len() <= DRAWN_KEEP * 3 / 2 {
            return;
        }
        let mut ages: Vec<u64> = self.drawn.values().map(|(_, used)| *used).collect();
        ages.sort_unstable_by(|a, b| b.cmp(a));
        let floor = ages[DRAWN_KEEP - 1];
        self.drawn.retain(|_, (_, used)| *used >= floor);
    }
}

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
    pub(super) fn input_node(&self) -> Option<(InputMode, String)> {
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
            // The node waiting on an answer is in the dock, not here.
            let docked = self
                .has_dock(doc)
                .then(|| self.active_node().map(|(id, _)| id))
                .flatten();
            items.extend(
                thread
                    .children
                    .iter()
                    .filter(|id| Some(*id) != docked.as_ref())
                    .cloned()
                    .map(Item::Notice),
            );
        }
        items
    }

    /// Whether the layout declares a dock (decision 0004).
    fn has_dock(&self, doc: &UiDoc) -> bool {
        doc.nodes.get(&doc.root).is_some_and(|root| {
            root.children
                .iter()
                .any(|id| matches!(doc.nodes.get(id).map(|n| &n.kind), Some(NodeKind::Dock {})))
        })
    }

    /// The dock's own children, as the host placed them.
    fn dock_children(doc: &UiDoc) -> Vec<NodeId> {
        doc.nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Dock {}))
            .map(|n| n.children.clone())
            .unwrap_or_default()
    }

    /// What the dock holds right now, if the layout has one and anything is
    /// waiting on an answer.
    fn docked(&self, doc: &UiDoc) -> Option<Docked> {
        if !self.has_dock(doc) {
            return None;
        }
        if let Some(view) = self.asking_view() {
            return Some(Docked::Surface(view));
        }
        let mut nodes = Self::dock_children(doc);
        if let Some((id, _)) = self.active_node()
            && !nodes.contains(&id)
        {
            nodes.push(id);
        }
        (!nodes.is_empty()).then_some(Docked::Nodes(nodes))
    }

    /// A turn as the thread shows it: without the surface the dock is
    /// drawing.
    fn thread_turn<'a>(turn: &'a TurnView, hidden: Option<&str>) -> std::borrow::Cow<'a, TurnView> {
        match hidden {
            Some(id) if !turn.settled && turn.surfaces.iter().any(|s| s.id == id) => {
                let mut owned = turn.clone();
                owned.surfaces.retain(|s| s.id != id);
                std::borrow::Cow::Owned(owned)
            }
            _ => std::borrow::Cow::Borrowed(turn),
        }
    }

    /// The docked surface as the dock draws it: its title, and the surface
    /// without the title, which the dock's header says instead.
    fn dock_parts(view: &SurfaceView) -> (Option<String>, orrery_proto::Surface) {
        let mut surface = crate::testing::as_surface(view);
        let title = match &mut surface.kind {
            SurfaceKind::Stack { title, children, .. } => {
                // A one-field form is answered in the input, which carries its
                // label: drawing its row and button here too says it twice.
                children.retain(|c| !Self::answered_in_input(c));
                title.take()
            }
            _ => None,
        };
        (title, surface)
    }

    /// A form the input box answers on its own: one field.
    fn answered_in_input(surface: &orrery_proto::Surface) -> bool {
        matches!(&surface.kind, SurfaceKind::Form { fields, .. } if fields.len() == 1)
    }

    /// Where a list's cursor is: where this client moved it, else where the
    /// host declared it, else on the first item that can be chosen — the one
    /// Enter would choose, so the dock always shows it.
    fn list_cursor(&self, doc: &UiDoc, id: &NodeId) -> Option<String> {
        if let Some(at) = self.node_cursor.get(id.as_str()) {
            return Some(at.clone());
        }
        match doc.nodes.get(id).map(|n| &n.kind) {
            Some(NodeKind::List {
                items, selected, ..
            }) => selected
                .clone()
                .or_else(|| items.iter().find(|i| !i.disabled).map(|i| i.value.clone())),
            _ => None,
        }
    }

    /// Rows the dock wants at this width: its header, then what it holds.
    fn dock_height(&self, doc: &UiDoc, docked: &Docked, width: u16) -> u16 {
        let body = match docked {
            Docked::Surface(view) => widgets::measure(&Self::dock_parts(view).1, width),
            Docked::Nodes(ids) => ids
                .iter()
                .map(|id| widgets::node::measure(doc, id, width))
                .fold(0, u16::saturating_add),
        };
        body.saturating_add(1)
    }

    /// Draw the dock: a rule carrying the title — what is being set up and
    /// which step — then the question, the form or the nodes under it. What
    /// does not fit is clipped at the foot.
    fn draw_dock(&self, doc: &UiDoc, docked: &Docked, area: Rect, buf: &mut Buffer) {
        if area.height == 0 || area.width == 0 {
            return;
        }
        let (title, full) = match docked {
            Docked::Surface(view) => {
                let (title, surface) = Self::dock_parts(view);
                let h = widgets::measure(&surface, area.width).max(1);
                let mut off = Buffer::empty(Rect::new(0, 0, area.width, h));
                let at = *off.area();
                self.live.draw_surface(view, &surface, at, &mut off, &self.theme);
                (title, off)
            }
            Docked::Nodes(ids) => {
                let h = ids
                    .iter()
                    .map(|id| widgets::node::measure(doc, id, area.width))
                    .fold(0, u16::saturating_add)
                    .max(1);
                let mut off = Buffer::empty(Rect::new(0, 0, area.width, h));
                let mut y = 0;
                for id in ids {
                    let nh = widgets::node::measure(doc, id, area.width);
                    let cursor = self.list_cursor(doc, id);
                    widgets::node::render_at(
                        doc,
                        id,
                        cursor.as_deref(),
                        Rect::new(0, y, area.width, nh),
                        &mut off,
                        &self.theme,
                    );
                    y = y.saturating_add(nh);
                }
                (None, off)
            }
        };
        let width = usize::from(area.width);
        let rule = match title.filter(|t| !t.is_empty()) {
            Some(title) => {
                let head = widgets::elide(&format!("── {title} "), width);
                let fill = width.saturating_sub(head.chars().count());
                (head, "─".repeat(fill))
            }
            None => (String::new(), "─".repeat(width)),
        };
        widgets::put(buf, area, 0, &rule.0, self.theme.text(Some(orrery_proto::TextStyle::Emphasis)));
        let head_w = u16::try_from(rule.0.chars().count()).unwrap_or(area.width).min(area.width);
        widgets::put(
            buf,
            Rect {
                x: area.x + head_w,
                width: area.width - head_w,
                ..area
            },
            0,
            &rule.1,
            self.theme.muted(),
        );
        let rows = area.height.saturating_sub(1).min(full.area().height);
        for row in 0..rows {
            for x in 0..area.width {
                buf[(area.x + x, area.y + 1 + row)] = full[(x, row)].clone();
            }
        }
    }

    /// Rows an item takes, gap included. `hidden` is the live surface the
    /// dock is drawing, worked out once per frame.
    fn item_height(
        &self,
        cache: &mut ThreadCache,
        doc: &UiDoc,
        item: &Item,
        width: u16,
        pin: Option<&Pin>,
        hidden: Option<&str>,
    ) -> u16 {
        let body = match item {
            Item::Banner(payload) => widgets::banner::measure(payload, width),
            Item::Turn { at, pinned } => {
                let turn = &self.store.state().turns[*at];
                if turn.settled && !(*pinned && pin.is_some()) {
                    let key = (turn.id.clone(), width, self.open_thoughts.contains(&turn.id));
                    if let Some(h) = cache.heights.get(&key) {
                        return *h;
                    }
                    let echo = self.echo(turn);
                    let thought = self.thought(turn);
                    let head = Head {
                        echo: echo.as_deref(),
                        thought: thought.as_ref(),
                    };
                    let h = App::turn_height_with(turn, head, width);
                    let h = if h == 0 { 0 } else { h.saturating_add(GAP) };
                    cache.heights.insert(key, h);
                    return h;
                }
                let turn = &*Self::thread_turn(turn, hidden);
                let echo = self.echo(turn);
                let thought = self.thought(turn);
                let head = Head {
                    echo: echo.as_deref(),
                    thought: thought.as_ref(),
                };
                match (pinned, pin) {
                    (true, Some(pin)) => LiveRegion::measure_pinned(Some(turn), head, pin, width),
                    _ => LiveRegion::measure_with(Some(turn), head, width),
                }
            }
            Item::Notice(id) => widgets::node::measure(doc, id, width),
        };
        if body == 0 { 0 } else { body.saturating_add(GAP) }
    }

    /// Draw one item into a buffer of its own height.
    fn draw_item(
        &self,
        doc: &UiDoc,
        item: &Item,
        width: u16,
        height: u16,
        pin: Option<&Pin>,
        hidden: Option<&str>,
    ) -> Buffer {
        let area = Rect::new(0, 0, width, height.saturating_sub(GAP).max(1));
        let mut buf = Buffer::empty(Rect::new(0, 0, width, height.max(1)));
        match item {
            Item::Banner(payload) => {
                let opening = self.ui_at.map(|at| self.now_ms.saturating_sub(at));
                widgets::banner::render_at(payload, opening, area, &mut buf, &self.theme);
            }
            Item::Turn { at, pinned } => {
                let turn = &self.store.state().turns[*at];
                let turn = &*Self::thread_turn(turn, hidden);
                let echo = self.echo(turn);
                let thought = self.thought(turn);
                let head = Head {
                    echo: echo.as_deref(),
                    thought: thought.as_ref(),
                };
                if *pinned || !turn.settled {
                    self.live.render_pinned(
                        Some(turn),
                        head,
                        pin.filter(|_| *pinned),
                        area,
                        &mut buf,
                        &self.theme,
                    );
                } else {
                    let mut own = Buffer::empty(area);
                    App::draw_turn_with(turn, head, &mut own, &self.theme);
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

    /// Whether an item can no longer change: a settled turn the pin is not
    /// on. What the render cache and the running total rest on.
    fn stable(&self, item: &Item, pin: Option<&Pin>) -> Option<String> {
        match item {
            Item::Turn { at, pinned } => {
                let turn = &self.store.state().turns[*at];
                (turn.settled && !(*pinned && pin.is_some())).then(|| turn.id.clone())
            }
            _ => None,
        }
    }

    /// The thread's whole height, for holding the view while scrolled up.
    ///
    /// The settled turns at the front are summed once and kept: each frame
    /// adds only what came after them, so holding the view costs what is
    /// live, not the length of the session.
    fn total_height(
        &self,
        cache: &mut ThreadCache,
        doc: &UiDoc,
        items: &[Item],
        width: u16,
        pin: Option<&Pin>,
        hidden: Option<&str>,
    ) -> u32 {
        let first_turn = items
            .iter()
            .position(|i| matches!(i, Item::Turn { .. }))
            .unwrap_or(items.len());
        let valid = cache.prefix.as_ref().is_some_and(|p| {
            p.width == width && p.folds == cache.folds && first_turn + p.n <= items.len()
        });
        if !valid {
            cache.prefix = Some(Prefix {
                width,
                folds: cache.folds,
                n: 0,
                sum: 0,
            });
        }
        let (mut n, mut sum) = cache.prefix.as_ref().map_or((0, 0), |p| (p.n, p.sum));
        while let Some(item) = items.get(first_turn + n) {
            if self.stable(item, pin).is_none() {
                break;
            }
            sum += u32::from(self.item_height(cache, doc, item, width, pin, hidden));
            n += 1;
        }
        if let Some(p) = cache.prefix.as_mut() {
            p.n = n;
            p.sum = sum;
        }
        let before: u32 = items[..first_turn]
            .iter()
            .map(|i| u32::from(self.item_height(cache, doc, i, width, pin, hidden)))
            .sum();
        let after: u32 = items[first_turn + n..]
            .iter()
            .map(|i| u32::from(self.item_height(cache, doc, i, width, pin, hidden)))
            .sum();
        before + sum + after
    }

    /// The thread: the window of items the scroll offset puts in view.
    fn draw_thread(&mut self, area: Rect, hidden: Option<&str>, buf: &mut Buffer) {
        self.thread_rows = area.height;
        // The caches travel apart from `self` for the frame, so the store and
        // the document are only ever borrowed, never cloned.
        let mut cache = std::mem::take(&mut self.cache);
        cache.frame += 1;
        let mut scroll = self.scroll;
        let mut last_total = self.last_total;
        let mut rows: Vec<(u16, String)> = Vec::new();
        let mut pin_visible = false;
        if let Some(doc) = self.store.ui() {
            let pin = self.ui_pin(area.width);
            let items = self.items(doc, pin.is_some());
            let width = area.width;

            // While scrolled up, hold the view where it is as content grows
            // below.
            if scroll > 0 {
                let total = self.total_height(&mut cache, doc, &items, width, pin.as_ref(), hidden);
                if let Some(before) = last_total
                    && total > before
                {
                    let grew = u16::try_from(total - before).unwrap_or(u16::MAX);
                    scroll = scroll.saturating_add(grew);
                }
                last_total = Some(total);
            } else {
                last_total = None;
            }

            // Walk up from the newest item until the viewport, plus the
            // offset, is filled. Nothing above that is measured.
            let need = u32::from(area.height) + u32::from(scroll);
            let mut placed: Vec<(usize, u16)> = Vec::new();
            let mut filled: u32 = 0;
            let mut reached_top = true;
            for i in (0..items.len()).rev() {
                let h = self.item_height(&mut cache, doc, &items[i], width, pin.as_ref(), hidden);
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
            // At the top of the transcript there is nothing further to scroll
            // to.
            if reached_top {
                let most = filled.saturating_sub(u32::from(area.height));
                scroll = scroll.min(u16::try_from(most).unwrap_or(u16::MAX));
            }

            // Short content sits at the top, as a transcript does; long
            // content is anchored at the bottom, offset by the scroll.
            let bottom: i64 = if reached_top && filled <= u32::from(area.height) {
                i64::from(area.y) + i64::from(filled)
            } else {
                i64::from(area.y) + i64::from(area.height) + i64::from(scroll)
            };
            let mut edge = bottom;
            for (i, h) in placed {
                let top = edge - i64::from(h);
                let first = i64::from(area.y).max(top);
                let last = (i64::from(area.y) + i64::from(area.height)).min(edge);
                if first < last {
                    if let Item::Turn { at, pinned } = &items[i] {
                        let turn = &self.store.state().turns[*at];
                        if *pinned && pin.is_some() {
                            pin_visible = true;
                        }
                        // Where the folded reasoning line landed, for a click.
                        if turn.reasoning.is_some() {
                            let echo = self.echo(turn);
                            let thought = crate::live::Thought {
                                line: String::new(),
                                open: None,
                            };
                            let head = Head {
                                echo: echo.as_deref(),
                                thought: Some(&thought),
                            };
                            if let Some(row) = crate::live::thought_row(head, width) {
                                let y = top + i64::from(row);
                                if y >= first
                                    && y < last
                                    && let Ok(y) = u16::try_from(y)
                                {
                                    rows.push((y, turn.id.clone()));
                                }
                            }
                        }
                    }
                    let copy = |drawn: &Buffer, buf: &mut Buffer| {
                        for y in first..last {
                            let from = u16::try_from(y - top).unwrap_or(0);
                            let to = u16::try_from(y).unwrap_or(0);
                            for x in 0..width {
                                buf[(area.x + x, to)] = drawn[(x, from)].clone();
                            }
                        }
                    };
                    match self.stable(&items[i], pin.as_ref()) {
                        // A settled turn is drawn once per width and fold, and
                        // copied after that.
                        Some(id) => {
                            let key = (id.clone(), width, self.open_thoughts.contains(&id));
                            if !cache.drawn.contains_key(&key) {
                                let drawn =
                                    self.draw_item(doc, &items[i], width, h, pin.as_ref(), hidden);
                                cache.drawn.insert(key.clone(), (drawn, 0));
                            }
                            let frame = cache.frame;
                            if let Some((drawn, used)) = cache.drawn.get_mut(&key) {
                                *used = frame;
                                copy(drawn, buf);
                            }
                        }
                        None => {
                            let drawn =
                                self.draw_item(doc, &items[i], width, h, pin.as_ref(), hidden);
                            copy(&drawn, buf);
                        }
                    }
                }
                edge = top;
            }
            cache.evict();
        }
        self.cache = cache;
        self.scroll = scroll;
        self.last_total = last_total;
        self.thought_rows = rows;
        self.pin_visible = pin_visible;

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
    /// button, in the dock, else in the thread — the question the host is
    /// waiting on.
    pub(super) fn active_node(&self) -> Option<(NodeId, NodeKind)> {
        let doc = self.store.ui()?;
        let thread = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Thread {}))
            .map(|n| n.children.clone())
            .unwrap_or_default();
        let docked = Self::dock_children(doc);
        docked.iter().rev().chain(thread.iter().rev()).find_map(|id| {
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

    /// The fullscreen screen: thread (banner first), queued lines, the dock,
    /// consent, input and its hint, and the footer or the command hints in
    /// its place.
    pub(super) fn draw_fullscreen(&mut self, buf: &mut Buffer) {
        let area = buf.area;
        let suggestions: Vec<CommandSpec> = self.suggestions().into_iter().cloned().collect();
        let hint_h = u16::try_from(suggestions.len().min(6)).unwrap_or(6);
        let footer_h = u16::from(hint_h == 0);
        let node = self.input_node();
        let masked = self.answering_secret()
            || (self.asking().is_none() && matches!(node, Some((InputMode::Secret, _))));
        let (label, hint) = self.input_words();
        let composer_h = self.composer.boxed_height_for(&crate::composer::Boxed {
            masked,
            hint: hint.as_deref(),
            ..Default::default()
        });
        let prompt = self.prompt().cloned();
        let consent_h = if prompt.is_some() {
            widgets::question::CONSENT_HEIGHT
        } else {
            0
        };
        let waiting = self.waiting_lines();
        let queued_h = u16::try_from(waiting.len()).unwrap_or(3);
        let fixed = footer_h + composer_h + consent_h + hint_h + queued_h;
        // What the dock holds is worked out once a frame, and the thread is
        // told which live surface it is drawing.
        let docked = self.store.ui().and_then(|doc| self.docked(doc));
        let dock_h = match (self.store.ui(), &docked) {
            (Some(doc), Some(docked)) => self
                .dock_height(doc, docked, area.width)
                .min(area.height.saturating_sub(fixed + THREAD_MIN)),
            _ => 0,
        };
        let hidden = match &docked {
            Some(Docked::Surface(view)) => Some(view.id.clone()),
            _ => None,
        };
        let chrome = fixed + dock_h;
        let thread = Rect {
            height: area.height.saturating_sub(chrome),
            ..area
        };
        self.draw_thread(thread, hidden.as_deref(), buf);

        let row = |y: u16, h: u16| Rect {
            x: area.x,
            y,
            width: area.width,
            height: h,
        };
        let mut y = area.y + thread.height;
        for line in &waiting {
            widgets::put(
                buf,
                row(y, 1),
                0,
                &widgets::elide(line, usize::from(area.width)),
                self.theme.muted(),
            );
            y += 1;
        }
        // The dock: what waits on an answer, directly above the input.
        if let (Some(doc), Some(docked)) = (self.store.ui(), &docked)
            && dock_h > 0
        {
            self.draw_dock(doc, docked, row(y, dock_h), buf);
            y += dock_h;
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
        let boxed = crate::composer::Boxed {
            masked,
            placeholder: &placeholder,
            label: label.as_deref().filter(|_| prompt.is_none()),
            hint: hint.as_deref(),
        };
        let caret = self
            .composer
            .render_boxed(row(y, composer_h), buf, &self.theme, &boxed);
        self.caret = caret.filter(|_| self.takes_typing());
        y += composer_h;
        if hint_h > 0 {
            self.draw_suggestions(&suggestions, y, area, buf);
        } else {
            self.footer
                .render_with(row(y, footer_h), buf, &self.theme, self.model.as_deref());
        }
    }
}
