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

use orrery_client::TurnView;
use orrery_proto::{AgentState as HostState, InputMode, NodeId, NodeKind, UiDoc};

use super::App;
use crate::composer::CommandSpec;
use crate::widgets;
use crate::widgets::pixel::AgentState;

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

    /// The line a turn was started by: the host's echo, else what this
    /// client saw typed.
    pub(super) fn echo(&self, turn: &TurnView) -> Option<String> {
        self.store
            .ui()
            .and_then(|doc| doc.turns.get(&turn.id))
            .and_then(|meta| meta.echo.clone())
            .or_else(|| self.prompts.get(&turn.id).cloned())
    }

    /// Whether the layout declares a dock (decision 0004).
    pub(super) fn has_dock(&self, doc: &UiDoc) -> bool {
        doc.nodes.get(&doc.root).is_some_and(|root| {
            root.children
                .iter()
                .any(|id| matches!(doc.nodes.get(id).map(|n| &n.kind), Some(NodeKind::Dock {})))
        })
    }

    /// The dock's own children, as the host placed them.
    pub(super) fn dock_children(doc: &UiDoc) -> Vec<NodeId> {
        doc.nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Dock {}))
            .map(|n| n.children.clone())
            .unwrap_or_default()
    }


    /// Where a list's cursor is: where this client moved it, else where the
    /// host declared it, else on the first item that can be chosen — the one
    /// Enter would choose, so the dock always shows it.
    pub(super) fn list_cursor(&self, doc: &UiDoc, id: &NodeId) -> Option<String> {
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
        let overlay = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Overlay {}))
            .map(|n| n.children.clone())
            .unwrap_or_default();
        // An element in the thread is a record, not a question, unless the
        // host is waiting for an answer (the input is in answer mode).
        let answering = matches!(self.input_node(), Some((InputMode::Answer, _)));
        overlay
            .iter()
            .rev()
            .map(|id| (id, true))
            .chain(docked.iter().rev().map(|id| (id, true)))
            .chain(thread.iter().rev().map(|id| (id, answering)))
            .find_map(|(id, live)| {
                let node = doc.nodes.get(id)?;
                match &node.kind {
                    NodeKind::List {
                        action: Some(_), ..
                    }
                    | NodeKind::Button { .. } => Some((id.clone(), node.kind.clone())),
                    NodeKind::Element { el, props }
                        if live && orrery_cells::from::options(el, props).is_some_and(|n| n > 0) =>
                    {
                        Some((id.clone(), node.kind.clone()))
                    }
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
            (NodeKind::Element { el, props }, code) => {
                let n = orrery_cells::from::options(el, props)?;
                let at = self
                    .node_cursor
                    .get(id.as_str())
                    .and_then(|c| c.parse::<usize>().ok())
                    .or_else(|| props.get("selected").and_then(serde_json::Value::as_u64).and_then(|v| usize::try_from(v).ok()))
                    .unwrap_or(0)
                    .min(n.saturating_sub(1));
                let choose = |i: usize| crate::event::Outgoing::UiIntent {
                    node: id.as_str().to_owned(),
                    action: "choose".to_owned(),
                    value: serde_json::json!(i),
                };
                match code {
                    KeyCode::Up | KeyCode::Down => {
                        let next = if code == KeyCode::Up { at.checked_sub(1).unwrap_or(n - 1) } else { (at + 1) % n };
                        self.node_cursor.insert(id.as_str().to_owned(), next.to_string());
                        self.dirty = true;
                        Some(Vec::new())
                    }
                    KeyCode::Enter => {
                        self.node_cursor.remove(id.as_str());
                        Some(vec![choose(at)])
                    }
                    KeyCode::Char(c) if c.is_ascii_digit() && c != '0' => {
                        let i = usize::from(c as u8 - b'1');
                        if i < n {
                            self.node_cursor.remove(id.as_str());
                            Some(vec![choose(i)])
                        } else {
                            Some(Vec::new())
                        }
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

}
