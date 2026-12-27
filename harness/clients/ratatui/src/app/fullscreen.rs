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

/// What stops a task: the command a person would type, `/tasks stop <id>`
/// (decision 0027).
pub(crate) fn stop_task(id: &str) -> crate::event::Outgoing {
    crate::event::Outgoing::Command {
        name: "tasks".to_owned(),
        args: Some(serde_json::Value::String(format!("stop {id}"))),
    }
}

/// A row of the tasks list as the keys need it: its task id, its state,
/// and its agent when it is one (decision 0031 §3).
pub(crate) type TaskRowRef = (String, String, Option<String>);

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
        // Reduced motion has no intro: the banner is drawn settled from the first frame.
        !self.reduced_motion
            && self
                .ui_at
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
            root.children.iter().any(|id| {
                matches!(
                    doc.nodes.get(id).map(|n| &n.kind),
                    Some(NodeKind::Dock { .. })
                )
            })
        })
    }

    /// The dock's own children, as the host placed them.
    pub(super) fn dock_children(doc: &UiDoc) -> Vec<NodeId> {
        doc.nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Dock { .. }))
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
            // The tasks list starts on its first row (decision 0027).
            Some(NodeKind::Element { el, .. }) if el == "tasks" => Some("0".into()),
            Some(NodeKind::List {
                items, selected, ..
            }) => selected
                .clone()
                .or_else(|| items.iter().find(|i| !i.disabled).map(|i| i.value.clone())),
            _ => None,
        }
    }

    /// Who the overlay's picker belongs to: its `props.requester`, set by the
    /// kernel on a flow's element (decision 0058 §5).
    pub(super) fn overlay_requester(&self) -> Option<orrery_proto::Requester> {
        let doc = self.store.ui()?;
        let overlay = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Overlay {}))?;
        overlay
            .children
            .iter()
            .rev()
            .find_map(|id| match &doc.nodes.get(id)?.kind {
                NodeKind::Element { el, props }
                    if orrery_cells::from::options(el, props).is_some_and(|n| n > 0) =>
                {
                    Some(props.get("requester"))
                }
                _ => None,
            })
            .flatten()
            .and_then(|r| serde_json::from_value(r.clone()).ok())
    }

    /// The node that takes the keys: the newest list with an action, or
    /// button, in the dock, else in the thread — the question the host is
    /// waiting on.
    /// The first overlay element whose props it cannot draw: it shows its
    /// error, Esc closes it, and it takes no other key.
    pub(super) fn failed_overlay(&self) -> Option<String> {
        let doc = self.store.ui()?;
        let ov = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Overlay {}))?;
        ov.children
            .iter()
            .find_map(|id| match doc.nodes.get(id).map(|n| &n.kind) {
                Some(NodeKind::Element { el, props }) if !draws(el, props) => {
                    Some(id.as_str().to_owned())
                }
                _ => None,
            })
    }

    pub(super) fn active_node(&self) -> Option<(NodeId, NodeKind)> {
        // Another connection's picker is theirs to answer (decision 0058 §5).
        if self.overlay_requester().is_some_and(|r| r.conn != self.own) {
            return None;
        }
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
                        if live
                            && orrery_cells::from::options(el, props).is_some_and(|n| n > 0)
                            && draws(el, props) =>
                    {
                        Some((id.clone(), node.kind.clone()))
                    }
                    _ => None,
                }
            })
    }

    /// The tasks list `/tasks` put in the dock (decision 0027): its node and
    /// its rows' ids, states and agents.
    pub(crate) fn tasks_node(&self) -> Option<(NodeId, Vec<TaskRowRef>)> {
        let doc = self.store.ui()?;
        let overlay = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Overlay {}))
            .map(|n| n.children.clone())
            .unwrap_or_default();
        Self::dock_children(doc)
            .into_iter()
            .chain(overlay)
            .find_map(|id| match &doc.nodes.get(&id)?.kind {
                NodeKind::Element { el, props } if el == "tasks" => {
                    let rows = props
                        .get("items")
                        .and_then(serde_json::Value::as_array)
                        .map(|a| {
                            a.iter()
                                .map(|r| {
                                    let s = |k: &str| {
                                        r.get(k)
                                            .and_then(serde_json::Value::as_str)
                                            .unwrap_or_default()
                                            .to_owned()
                                    };
                                    (
                                        s("id"),
                                        s("state"),
                                        Some(s("agent")).filter(|a| !a.is_empty()),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    Some((id, rows))
                }
                _ => None,
            })
    }

    /// Whether the footer shows the task indicator: anything running
    /// (decision 0031 §1).
    pub(crate) fn indicator_shown(&self) -> bool {
        self.store.ui().is_some_and(|doc| {
            doc.nodes.values().any(|n| match &n.kind {
                NodeKind::Footer { tasks, agents, .. } => {
                    tasks.unwrap_or(0) + agents.unwrap_or(0) > 0
                }
                _ => false,
            })
        })
    }

    /// Whether the indicator has focus now: it was given it and is still
    /// there to hold it.
    pub(crate) fn indicator_focused(&self) -> bool {
        self.indicator_focus && self.indicator_shown() && self.tasks_node().is_none()
    }

    /// The view on screen when it is not main's (decision 0031 §4): the
    /// `agentview` element the host put over the thread, and its props.
    pub(crate) fn agent_view(&self) -> Option<(NodeId, orrery_cells::el::agent::AgentViewV)> {
        let doc = self.store.ui()?;
        let overlay = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Overlay {}))?;
        overlay
            .children
            .iter()
            .find_map(|id| match &doc.nodes.get(id)?.kind {
                NodeKind::Element { el, props } if el == "agentview" => {
                    serde_json::from_value(props.clone())
                        .ok()
                        .map(|p| (id.clone(), p))
                }
                _ => None,
            })
    }

    /// The views the footer's switcher offers and the one on screen, as the
    /// host declared them (decision 0031 §4).
    pub(crate) fn views(&self) -> (Vec<String>, Option<String>) {
        self.store
            .ui()
            .and_then(|doc| {
                doc.nodes.values().find_map(|n| match &n.kind {
                    NodeKind::Footer { views, view, .. } => Some((views.clone(), view.clone())),
                    _ => None,
                })
            })
            .unwrap_or_default()
    }

    /// How each view in the switcher is doing (decision 0033 §2), by name,
    /// as the host declared it: `running`, `done`, `failed`, `stopped`.
    pub(crate) fn view_states(&self) -> std::collections::HashMap<String, String> {
        self.store
            .ui()
            .and_then(|doc| {
                doc.nodes.values().find_map(|n| match &n.kind {
                    NodeKind::Footer { view_states, .. } => Some(
                        view_states
                            .iter()
                            .map(|(k, v)| (k.clone(), v.word().to_owned()))
                            .collect(),
                    ),
                    _ => None,
                })
            })
            .unwrap_or_default()
    }

    /// Where the switcher's cursor is while it has focus: still shown, the
    /// list closed.
    pub(crate) fn switcher_cursor(&self) -> Option<usize> {
        let n = self.views().0.len();
        self.switcher_focus
            .filter(|_| n > 1 && self.tasks_node().is_none())
            .map(|i| i.min(n - 1))
    }

    /// Give the keys back to the input from the footer.
    fn unfocus_footer(&mut self) {
        self.indicator_focus = false;
        self.switcher_focus = None;
        self.dirty = true;
    }

    /// Focus the switcher, its cursor on the view on screen.
    fn focus_switcher(&mut self) -> bool {
        let (views, view) = self.views();
        if views.len() < 2 {
            return false;
        }
        let on = view.as_deref().unwrap_or("main");
        self.switcher_focus = Some(views.iter().position(|v| v == on).unwrap_or(0));
        self.indicator_focus = false;
        self.dirty = true;
        true
    }

    /// Keys while the switcher has focus (decision 0031 §4): ←→ move along
    /// it, Enter switches to the view under the cursor (`view.switch`), ↑
    /// goes to the indicator when it shows, else to the input, Esc to the
    /// input. Anything else gives the keys back and is typed as usual.
    fn switcher_key(
        &mut self,
        key: crossterm::event::KeyEvent,
    ) -> Option<Vec<crate::event::Outgoing>> {
        use crossterm::event::KeyCode;
        let at = self.switcher_cursor()?;
        let (views, _) = self.views();
        let n = views.len();
        match key.code {
            KeyCode::Left | KeyCode::Right => {
                let next = if key.code == KeyCode::Left {
                    at.checked_sub(1).unwrap_or(n - 1)
                } else {
                    (at + 1) % n
                };
                self.switcher_focus = Some(next);
                self.dirty = true;
                Some(Vec::new())
            }
            KeyCode::Enter => {
                self.unfocus_footer();
                // A new view starts at its newest line.
                self.scroll = 0;
                self.thread_focus = false;
                Some(vec![crate::event::Outgoing::UiIntent {
                    node: "tasks".to_owned(),
                    action: "view.switch".to_owned(),
                    value: serde_json::json!({ "agent": views[at] }),
                }])
            }
            KeyCode::Up => {
                self.switcher_focus = None;
                self.indicator_focus = self.indicator_shown();
                self.dirty = true;
                Some(Vec::new())
            }
            KeyCode::Esc => {
                self.unfocus_footer();
                Some(Vec::new())
            }
            KeyCode::Down => Some(Vec::new()),
            _ => {
                self.unfocus_footer();
                None
            }
        }
    }

    /// Open the tasks list from the indicator: Enter or a click (decision
    /// 0031 §3). The list takes the keys; Esc gives them to the input.
    pub(crate) fn open_tasks_list(&mut self) -> Vec<crate::event::Outgoing> {
        self.indicator_focus = false;
        self.dirty = true;
        vec![crate::event::Outgoing::UiIntent {
            node: "tasks".to_owned(),
            action: "open".to_owned(),
            value: serde_json::Value::Null,
        }]
    }

    /// The focus order's last stop (decision 0031 §2): ↓ from the input
    /// reaches the indicator only with the caret on the input's last line
    /// and history at its newest entry, and only while it shows; ↑ goes
    /// back. Focused, Enter opens the list and Esc gives the keys back;
    /// anything else gives them back and is typed as usual.
    pub(super) fn indicator_key(
        &mut self,
        key: crossterm::event::KeyEvent,
    ) -> Option<Vec<crate::event::Outgoing>> {
        use crossterm::event::{KeyCode, KeyModifiers};
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            if self.indicator_focus || self.switcher_focus.is_some() {
                self.unfocus_footer();
            }
            return None;
        }
        if self.switcher_cursor().is_some() {
            return self.switcher_key(key);
        }
        self.switcher_focus = None;
        if self.indicator_focused() {
            return match key.code {
                KeyCode::Enter => Some(self.open_tasks_list()),
                KeyCode::Up | KeyCode::Esc => {
                    self.unfocus_footer();
                    Some(Vec::new())
                }
                // On down the footer, to the view switcher (decision 0031 §4).
                KeyCode::Down => {
                    self.focus_switcher();
                    Some(Vec::new())
                }
                _ => {
                    self.unfocus_footer();
                    None
                }
            };
        }
        self.indicator_focus = false;
        // A process's log takes no typing, but ↓ still reaches the footer:
        // the way back is there.
        if key.code == KeyCode::Down
            && !key
                .modifiers
                .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT)
            && self.composer.at_bottom()
            && self.overlay.is_none()
            && (self.takes_typing() || self.agent_view().is_some())
        {
            if self.indicator_shown() {
                self.indicator_focus = true;
                self.dirty = true;
                return Some(Vec::new());
            }
            if self.focus_switcher() {
                return Some(Vec::new());
            }
        }
        None
    }

    /// Keys while the tasks list is open: ↑↓ move, Enter asks for the row's
    /// view (`view.switch`, decision 0031 §3), `x` stops the row under the
    /// cursor, Esc closes it and the input has the keys again. Other typing
    /// is swallowed: the list has the keys until it closes. Ctrl chords fall
    /// through.
    pub(super) fn tasks_key(
        &mut self,
        key: crossterm::event::KeyEvent,
    ) -> Option<Vec<crate::event::Outgoing>> {
        use crossterm::event::{KeyCode, KeyModifiers};
        let (id, rows) = self.tasks_node()?;
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return None;
        }
        let n = rows.len();
        let at = self
            .node_cursor
            .get(id.as_str())
            .and_then(|c| c.parse::<usize>().ok())
            .unwrap_or(0)
            .min(n.saturating_sub(1));
        match key.code {
            KeyCode::Up | KeyCode::Down if n > 0 => {
                let next = if key.code == KeyCode::Up {
                    at.checked_sub(1).unwrap_or(n - 1)
                } else {
                    (at + 1) % n
                };
                self.node_cursor
                    .insert(id.as_str().to_owned(), next.to_string());
                self.dirty = true;
                Some(Vec::new())
            }
            KeyCode::Char('x') => Some(
                rows.get(at)
                    .filter(|(_, st, _)| st == "running")
                    .map(|(task, _, _)| vec![stop_task(task)])
                    .unwrap_or_default(),
            ),
            KeyCode::Enter if n > 0 => {
                self.node_cursor.remove(id.as_str());
                let (task, _, agent) = &rows[at];
                let value = match agent {
                    Some(agent) => serde_json::json!({ "agent": agent, "task": task }),
                    None => serde_json::json!({ "task": task }),
                };
                Some(vec![crate::event::Outgoing::UiIntent {
                    node: id.as_str().to_owned(),
                    action: "view.switch".to_owned(),
                    value,
                }])
            }
            KeyCode::Esc | KeyCode::Enter => {
                self.node_cursor.remove(id.as_str());
                Some(vec![crate::event::Outgoing::UiIntent {
                    node: id.as_str().to_owned(),
                    action: "close".to_owned(),
                    value: serde_json::Value::Null,
                }])
            }
            _ => Some(Vec::new()),
        }
    }

    /// Whether the extensions list is open with words in its search, which has the keys.
    pub(super) fn searching(&self) -> bool {
        self.ext_focus == "search"
            && self
                .ext_query
                .as_deref()
                .is_some_and(|q| !q.trim().is_empty())
            && self.store.ui().is_some_and(|doc| {
                doc.nodes
                    .values()
                    .filter(|n| matches!(n.kind, NodeKind::Overlay {}))
                    .flat_map(|n| &n.children)
                    .any(|id| {
                        matches!(doc.nodes.get(id).map(|n| &n.kind),
                            Some(NodeKind::Element { el, .. }) if el == "extensions")
                    })
            })
    }

    /// `/extensions` (decisions 0100, 0107 §3): the focus moves between the
    /// filters, the search box and the list, top to bottom. ←→ (and Tab)
    /// send `filter` with the previous or next name, except in the search
    /// box, where every printable key types and typing (and Backspace) sends
    /// the whole query; Space marks the row under the
    /// cursor; `i` `u` `x` `l` send `act` for the marked rows, else the row;
    /// `r` retries the list, `p` the processes. Esc steps back: the search
    /// empties then gives the list the keys, the filters give it back, the
    /// list drops its marks, then asks to close (the host backs out of a
    /// detail first). ↑↓ and Enter on the list are the element's own
    /// (`node_key`).
    pub(super) fn extensions_key(
        &mut self,
        key: crossterm::event::KeyEvent,
    ) -> Option<Vec<crate::event::Outgoing>> {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        use serde_json::{Value, json};
        let Some((id, on_list, filter, rows, host_cursor)) = self.store.ui().and_then(|doc| {
            let overlay = doc
                .nodes
                .values()
                .find(|n| matches!(n.kind, NodeKind::Overlay {}))?;
            overlay
                .children
                .iter()
                .find_map(|id| match doc.nodes.get(id).map(|n| &n.kind) {
                    Some(NodeKind::Element { el, props })
                        if el == "extensions" && draws(el, props) =>
                    {
                        let detail = props.get("detail").is_some_and(|d| !d.is_null());
                        let procs = props.get("view").and_then(Value::as_str) == Some("processes");
                        let filter = props
                            .get("filter")
                            .and_then(Value::as_str)
                            .filter(|f| !f.is_empty())
                            .unwrap_or("all")
                            .to_owned();
                        let rows: Vec<String> = props
                            .get("rows")
                            .and_then(Value::as_array)
                            .map(|rs| {
                                rs.iter()
                                    .map(|r| {
                                        r.get("id")
                                            .and_then(Value::as_str)
                                            .unwrap_or_default()
                                            .to_owned()
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        let cursor = props
                            .get("cursor")
                            .or_else(|| props.get("selected"))
                            .and_then(Value::as_u64)
                            .and_then(|v| usize::try_from(v).ok());
                        Some((
                            id.as_str().to_owned(),
                            !detail && !procs,
                            filter,
                            rows,
                            cursor,
                        ))
                    }
                    _ => None,
                })
        }) else {
            // Closed, or its props fail (`failed_overlay` has Esc): a
            // search, a focus and marks from an earlier list are gone with it.
            self.ext_query = None;
            self.ext_focus = "list";
            self.ext_marked.clear();
            return None;
        };
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return None;
        }
        let send = |action: &str, value: Value| {
            Some(vec![crate::event::Outgoing::UiIntent {
                node: id.clone(),
                action: action.to_owned(),
                value,
            }])
        };
        let close = |me: &mut Self| {
            me.ext_query = None;
            me.ext_focus = "list";
            me.ext_marked.clear();
            me.node_cursor.remove(id.as_str());
            send("close", Value::Null)
        };
        if !on_list {
            // The details and the processes: Esc backs out, `p` toggles, Tab is swallowed.
            return match key.code {
                KeyCode::Esc => close(self),
                KeyCode::Char('p') => {
                    self.node_cursor.remove(id.as_str());
                    send("view", Value::Null)
                }
                KeyCode::Tab | KeyCode::Char('/') => Some(Vec::new()),
                _ => None,
            };
        }
        const FILTERS: [&str; 3] = ["all", "installed", "updates"];
        let at = FILTERS.iter().position(|f| *f == filter).unwrap_or(0);
        let to_filter = |me: &mut Self, step: usize| {
            me.node_cursor.remove(id.as_str());
            send("filter", json!(FILTERS[(at + step) % FILTERS.len()]))
        };
        let focus = |me: &mut Self, to: &'static str| {
            me.ext_focus = to;
            me.dirty = true;
            Some(Vec::new())
        };
        match self.ext_focus {
            "search" => match key.code {
                KeyCode::Char(c) => {
                    let q = self.ext_query.get_or_insert_with(String::new);
                    q.push(c);
                    let q = q.clone();
                    self.node_cursor.remove(id.as_str());
                    send("search", Value::String(q))
                }
                KeyCode::Backspace => {
                    let q = self.ext_query.get_or_insert_with(String::new);
                    q.pop();
                    let q = q.clone();
                    self.node_cursor.remove(id.as_str());
                    send("search", Value::String(q))
                }
                KeyCode::Esc if self.ext_query.as_deref().is_some_and(|q| !q.is_empty()) => {
                    self.ext_query = Some(String::new());
                    self.node_cursor.remove(id.as_str());
                    send("search", Value::String(String::new()))
                }
                KeyCode::Esc | KeyCode::Enter | KeyCode::Down => focus(self, "list"),
                KeyCode::Up => focus(self, "filters"),
                KeyCode::Tab => to_filter(self, 1),
                // shortcut: no caret inside the query, so ←→ do nothing (never the filter); a text caret when someone asks.
                _ => Some(Vec::new()),
            },
            "filters" => match key.code {
                KeyCode::Down => focus(self, "search"),
                KeyCode::Esc | KeyCode::Enter => focus(self, "list"),
                KeyCode::Left => to_filter(self, FILTERS.len() - 1),
                KeyCode::Right | KeyCode::Tab => to_filter(self, 1),
                KeyCode::Char('r') => send("retry", Value::Null),
                KeyCode::Char('p') => {
                    self.node_cursor.remove(id.as_str());
                    send("view", Value::Null)
                }
                _ => Some(Vec::new()),
            },
            _ => {
                let n = rows.len();
                let cur = self
                    .node_cursor
                    .get(id.as_str())
                    .and_then(|c| c.parse::<usize>().ok())
                    .or(host_cursor)
                    .unwrap_or(0)
                    .min(n.saturating_sub(1));
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') if cur == 0 => focus(self, "search"),
                    // j k move as ↓ ↑ do: the element's own keys.
                    KeyCode::Char('k') => self.node_key(KeyEvent::new(KeyCode::Up, key.modifiers)),
                    KeyCode::Char('j') => {
                        self.node_key(KeyEvent::new(KeyCode::Down, key.modifiers))
                    }
                    KeyCode::Left => to_filter(self, FILTERS.len() - 1),
                    KeyCode::Right | KeyCode::Tab => to_filter(self, 1),
                    KeyCode::Char(' ') => {
                        if let Some(row) = rows.get(cur) {
                            if let Some(i) = self.ext_marked.iter().position(|m| m == row) {
                                self.ext_marked.remove(i);
                            } else {
                                self.ext_marked.push(row.clone());
                            }
                            self.dirty = true;
                        }
                        Some(Vec::new())
                    }
                    KeyCode::Char(c @ ('i' | 'u' | 'x' | 'l')) => {
                        let ids = if self.ext_marked.is_empty() {
                            match rows.get(cur) {
                                Some(row) => vec![row.clone()],
                                None => return Some(Vec::new()),
                            }
                        } else {
                            // The batch's progress is the host's; the marks are spent.
                            std::mem::take(&mut self.ext_marked)
                        };
                        let what = match c {
                            'i' => "install",
                            'u' => "update",
                            'x' => "remove",
                            _ => "load",
                        };
                        self.dirty = true;
                        send("act", json!({ "do": what, "ids": ids }))
                    }
                    KeyCode::Char('r') => send("retry", Value::Null),
                    KeyCode::Char('p') => {
                        self.node_cursor.remove(id.as_str());
                        send("view", Value::Null)
                    }
                    KeyCode::Esc if !self.ext_marked.is_empty() => {
                        self.ext_marked.clear();
                        self.dirty = true;
                        Some(Vec::new())
                    }
                    KeyCode::Esc => close(self),
                    // No key opens the search (0107 §3): `/` on the list is nothing, never the prompt.
                    KeyCode::Char('/') => Some(Vec::new()),
                    _ => None,
                }
            }
        }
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
                    .or_else(|| {
                        props
                            .get("cursor")
                            .or_else(|| props.get("selected"))
                            .and_then(serde_json::Value::as_u64)
                            .and_then(|v| usize::try_from(v).ok())
                    })
                    .unwrap_or(0)
                    .min(n.saturating_sub(1));
                let choose = |i: usize| crate::event::Outgoing::UiIntent {
                    node: id.as_str().to_owned(),
                    action: "choose".to_owned(),
                    value: serde_json::json!(i),
                };
                match code {
                    KeyCode::Up | KeyCode::Down => {
                        let next = if code == KeyCode::Up {
                            at.checked_sub(1).unwrap_or(n - 1)
                        } else {
                            (at + 1) % n
                        };
                        self.node_cursor
                            .insert(id.as_str().to_owned(), next.to_string());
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

/// Whether an element's props draw: a node that cannot draw only shows its error.
fn draws(el: &str, props: &serde_json::Value) -> bool {
    orrery_cells::el::render(el, props.clone(), 80, true).is_ok()
}
