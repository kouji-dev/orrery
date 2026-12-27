//! The fullscreen screen, drawn from the design's elements (decision 0007).
//!
//! `layout(fullscreen)` → banner (the thread's first item) → thread →
//! overlay → dock → consent → input → footer. Every region is an element of
//! `orrery-cells`, fed from the host's document, the store and this client's
//! own view state; this module only arranges them and paints the rows.
//!
//! # The thread
//!
//! Its items are the banner, the turns, the host's notices, the status pin
//! and the queued lines. A settled turn's rows are computed once per width,
//! fold and theme and kept; what is live is computed each frame. Only the
//! rows in view are painted. The last column is the scroll track, reserved
//! whether it shows or not, so nothing reflows when it appears; while
//! scrolled up, a `↓ N new` row counts what arrived below.

use std::collections::HashMap;
use std::sync::Arc as Rc;

use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};

use orrery_cells::el::chrome::{
    self, BannerView, CmdItem, ConsentChoice, ConsentView, DockItem, DockView, FooterView,
    InputView, QueueItem, QueueView, SlashView, StatusView,
};
use orrery_cells::from::{self, Local, TurnOpts};
use orrery_cells::{Item as CItem, Line, dim, pad, t};
use orrery_platform::{Os, Paths};
use orrery_proto::{AgentState as HostState, InputMode, NodeKind, SurfaceKind, UiDoc};

use super::App;
use crate::paint::{Paint, ThemeKind};

/// What the thread keeps between frames: a settled turn's rows, by turn,
/// width, fold, selection and theme.
/// A settled turn's rows are keyed by turn, width, fold, selection and theme.
/// A turn's rows are cached by what shapes them: the turn, the width, its
/// reasoning open or not, selected or not, mono or not, and which of its
/// blocks are open (a bit per surface, in order).
type RowKey = (String, u16, bool, bool, bool, u64);

#[derive(Default)]
pub(crate) struct RowCache {
    rows: HashMap<RowKey, Rc<Vec<Line>>>,
}

impl RowCache {
    fn trim(&mut self) {
        if self.rows.len() > 4096 {
            self.rows.clear();
        }
    }
}

/// A client-side overlay: what this client opens over the thread itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overlay {
    /// `?` on an empty input: every key.
    Help {
        /// What is typed to filter them.
        filter: String,
    },
    /// `/theme`: the theme picker.
    Theme {
        /// The highlighted theme.
        at: usize,
        /// The theme to go back to on esc.
        was: ThemeKind,
    },
    /// ctrl+k: every command and setting in one list (element L2·3).
    Palette {
        /// What is typed.
        query: String,
        /// The entry under the cursor, among those that match.
        at: usize,
    },
    /// `/cost`: per turn, per model, the session (element L2·19).
    Cost,
    /// ctrl+r: prompt history, searched in the input (element L2·4).
    History {
        /// What is typed.
        query: String,
        /// How many matches back from the newest.
        back: usize,
    },
    /// ctrl+p: show or hide each pane for this session (plan 50).
    Panes {
        /// The pane under the cursor, among those listed.
        at: usize,
    },
}

/// An entry in the palette: what it says, its detail, what enter does.
#[derive(Clone, Debug)]
pub(crate) struct PaletteEntry {
    pub group: &'static str,
    pub label: String,
    pub detail: String,
    /// The line the input gets; run at once when it takes no arguments.
    pub line: String,
    pub runs: bool,
}

/// The keys the help sheet lists (element L2·5).
pub const KEYS: &[(&str, &str)] = &[
    ("enter", "send"),
    ("shift+enter", "newline"),
    ("↑ / ↓", "history"),
    ("← →", "move"),
    ("ctrl+r", "search history"),
    ("/", "commands"),
    ("!", "shell"),
    ("esc", "stop turn"),
    ("ctrl+o", "reasoning"),
    ("ctrl+k", "palette"),
    ("ctrl+p", "panes"),
    ("pgup/pgdn", "scroll"),
    ("ctrl+c", "interrupt · quit"),
];

/// The themes the picker offers (element L2·29).
pub const THEMES: &[(&str, &str)] = &[
    ("graphite", "dark · default"),
    ("paper", "light"),
    ("ansi-16", "your terminal palette"),
    ("mono", "no colour · words for marks"),
];

fn state_name(s: HostState) -> &'static str {
    match s {
        HostState::Loading => "loading",
        HostState::Thinking => "thinking",
        HostState::Executing => "executing",
        HostState::Waiting => "waiting",
        HostState::Done => "done",
        HostState::Error => "error",
        _ => "idle",
    }
}

fn secs(ms: u64) -> String {
    from::took(ms)
}

fn lines_of(items: Vec<CItem>) -> Vec<Line> {
    items
        .into_iter()
        .filter_map(|i| match i {
            CItem::Line(l) => Some(l),
            _ => None,
        })
        .collect()
}

/// One thing in the thread, top to bottom.
enum Thing {
    Banner,
    Turn(usize),
    Notice(orrery_proto::NodeId),
    Pin,
    Queue,
    /// An agent's thread, or a process's log, in place of main's (decision
    /// 0031 §4): the `agentview` element's body; its header is pinned.
    View(orrery_proto::NodeId),
}

impl App {
    /// The theme the elements are drawn in.
    pub(crate) fn kind(&self) -> ThemeKind {
        if self.theme.colour {
            self.theme_kind
        } else {
            ThemeKind::Mono
        }
    }

    fn mono(&self) -> bool {
        self.kind().mono()
    }

    /// The banner's view model, from the banner node.
    fn banner_view(doc: &UiDoc) -> Option<BannerView> {
        doc.nodes.values().find_map(|n| match &n.kind {
            NodeKind::Banner {
                name,
                version,
                workspace,
                trusted,
                model,
                harness,
                branch,
                provider,
                state,
                error,
                ..
            } => {
                let bare = model
                    .as_deref()
                    .map(|m| m.split_once(" · ").map_or(m, |(_, b)| b).to_owned());
                let prov = provider.clone().or_else(|| {
                    model
                        .as_deref()
                        .and_then(|m| m.split_once(" · "))
                        .map(|(p, _)| p.to_owned())
                });
                Some(BannerView {
                    harness: harness.clone().unwrap_or_else(|| name.to_lowercase()),
                    version: version.clone(),
                    path: tilde(workspace),
                    branch: branch.clone(),
                    trusted: *trusted,
                    model: bare,
                    provider: prov,
                    state: state.map_or("idle", state_name).to_owned(),
                    error: error.clone(),
                    client: Some("ratatui".to_owned()),
                })
            }
            _ => None,
        })
    }

    /// The status pin, from the host's status node, when a turn exists.
    fn status_view(&self, doc: &UiDoc) -> Option<StatusView> {
        if self
            .store
            .state()
            .turns
            .iter()
            .all(|t| t.id == orrery_client::DETACHED_TURN)
        {
            return None;
        }
        let (state, title, detail, since, tin, tout) =
            doc.nodes.values().find_map(|n| match &n.kind {
                NodeKind::Status {
                    state,
                    title,
                    detail,
                    since_ms,
                    tokens_in,
                    tokens_out,
                } => Some((
                    *state,
                    title.clone(),
                    detail.clone(),
                    *since_ms,
                    *tokens_in,
                    *tokens_out,
                )),
                _ => None,
            })?;
        let name = state_name(state);
        let age = self.now_ms.saturating_sub(self.status_at);
        let _ = since;
        let running = matches!(
            state,
            HostState::Loading | HostState::Thinking | HostState::Executing | HostState::Waiting
        );
        let elapsed = if running {
            secs(age)
        } else if matches!(state, HostState::Idle) {
            if age < 60_000 {
                "just now".to_owned()
            } else {
                format!("{} ago", secs(age))
            }
        } else {
            self.ended
                .as_ref()
                .map_or_else(|| secs(age), |e| secs(e.at.saturating_sub(self.started_ms)))
        };
        let title = match state {
            HostState::Idle => "Ready".to_owned(),
            _ => capitalise(&title),
        };
        let detail = detail.unwrap_or_else(|| match state {
            HostState::Idle => "type a prompt · / commands".to_owned(),
            _ => String::new(),
        });
        let tokens = match (tin, tout) {
            (Some(i), Some(o)) if running => {
                Some(format!("↑ {}  ↓ {}", from::kilo(i), from::kilo(o)))
            }
            _ => None,
        };
        Some(StatusView {
            state: name.into(),
            title,
            elapsed,
            detail,
            tokens,
            // Sixteen colours draw the state's dot too (decision 0121).
            spinner: false,
        })
    }

    /// The rows of one thread item at `cw` columns.
    fn thing_rows(
        &mut self,
        doc: &UiDoc,
        thing: &Thing,
        cw: usize,
        hidden: Option<&str>,
    ) -> Rc<Vec<Line>> {
        let m = self.mono();
        match thing {
            Thing::Banner => {
                let Some(b) = Self::banner_view(doc) else {
                    return Rc::new(vec![]);
                };
                // The banner's block is expanded into the rows it covers.
                let items = orrery_cells::soft(|| chrome::banner(&b, cw, m));
                self.banner_items = Some(items.clone());
                let mut rows = Vec::new();
                for i in items {
                    match i {
                        CItem::Blk(bk) => {
                            for k in 0..bk.h.unwrap_or(1) {
                                rows.push(if k == 0 {
                                    vec![t("\u{E010}", "blk")]
                                } else {
                                    vec![t("\u{E011}", "blk")]
                                });
                            }
                        }
                        CItem::Line(l) => rows.extend(orrery_cells::flow(l, cw)),
                        CItem::Skip => rows.push(vec![]),
                    }
                }
                rows.push(vec![]);
                Rc::new(rows)
            }
            Thing::Turn(at) => {
                // Extension segments drawn as nested blocks (decision 0076).
                let owned = self.segmented(&self.store.state().turns[*at]);
                let turn = owned.as_ref().unwrap_or(&self.store.state().turns[*at]);
                let open = self.open_thoughts.contains(&turn.id);
                let selected = self.selected_turn == Some(*at);
                let folds = turn
                    .surfaces
                    .iter()
                    .take(64)
                    .enumerate()
                    .filter(|(_, s)| self.expanded_tools.contains(&s.id))
                    .fold(0u64, |acc, (i, _)| acc | (1 << i));
                let key = (
                    turn.id.clone(),
                    u16::try_from(cw).unwrap_or(u16::MAX),
                    open,
                    selected,
                    m,
                    folds,
                );
                let stable =
                    turn.settled && hidden.is_none_or(|h| !turn.surfaces.iter().any(|s| s.id == h));
                if stable && let Some(r) = self.rows.rows.get(&key) {
                    return r.clone();
                }
                let echo = self.echo(turn);
                let meta = doc.turns.get(&turn.id);
                let expanded = &self.expanded_tools;
                let local = |id: &str| Local {
                    expanded: expanded.contains(id),
                    dur: self.tool_dur(id),
                    ..Local::default()
                };
                let opts = TurnOpts {
                    echo: echo.as_deref(),
                    fold_open: open,
                    now_ms: self.host_now(),
                    meta,
                    hidden,
                    local: Some(&local),
                    selected,
                    outcome: echo.as_deref().is_some_and(|e| !e.starts_with('/')),
                    doc: Some(doc),
                };
                let mut rows = orrery_cells::soft(|| from::turn(turn, &opts, cw, m));
                if rows.is_empty() {
                    return Rc::new(rows);
                }
                rows.push(vec![]);
                let rows = Rc::new(rows);
                if stable {
                    self.rows.trim();
                    self.rows.rows.insert(key, rows.clone());
                }
                rows
            }
            Thing::Notice(id) => {
                let cursor = self.node_cursor.get(id.as_str()).cloned();
                let open = self.expanded_tools.contains(id.as_str());
                let mut rows = from::notice(doc, id, cursor.as_deref(), open, cw, m);
                if !rows.is_empty() {
                    rows.push(vec![]);
                }
                Rc::new(rows)
            }
            Thing::View(id) => {
                let Some(NodeKind::Element { props, .. }) = doc.nodes.get(id).map(|n| &n.kind)
                else {
                    return Rc::new(vec![]);
                };
                let Ok(p) =
                    serde_json::from_value::<orrery_cells::el::agent::AgentViewV>(props.clone())
                else {
                    return Rc::new(vec![]);
                };
                let mut rows =
                    orrery_cells::soft(|| orrery_cells::el::agent::agent_view_body(&p, cw, m));
                rows.push(vec![]);
                Rc::new(rows)
            }
            Thing::Pin => {
                let Some(v) = self.status_view(doc) else {
                    return Rc::new(vec![]);
                };
                Rc::new(lines_of(orrery_cells::soft(|| chrome::status(&v, cw, m))))
            }
            Thing::Queue => {
                let items: Vec<QueueItem> = if let Some(kept) = &self.kept {
                    vec![QueueItem {
                        text: format!("{kept} · enter to send"),
                        state: "kept".into(),
                    }]
                } else {
                    self.queued
                        .iter()
                        .map(|(_, line)| QueueItem {
                            text: line.clone(),
                            state: "queued".into(),
                        })
                        .collect()
                };
                if items.is_empty() {
                    return Rc::new(vec![]);
                }
                let q = QueueView {
                    items,
                    selected: None,
                    note: None,
                };
                Rc::new(lines_of(orrery_cells::soft(|| chrome::queue(&q, cw, m))))
            }
        }
    }

    /// The host's clock as this client reckons it: what a fold still thinking
    /// counts from.
    fn host_now(&self) -> u64 {
        self.now_ms
    }

    fn things(&self, doc: &UiDoc, docked_node: Option<&orrery_proto::NodeId>) -> Vec<Thing> {
        // An agent's view covers main's whole thread (decision 0031 §4).
        if let Some((id, _)) = self.agent_view() {
            return vec![Thing::View(id)];
        }
        let mut out = vec![Thing::Banner];
        for (i, t) in self.store.state().turns.iter().enumerate() {
            if t.id == orrery_client::DETACHED_TURN && t.surfaces.is_empty() {
                continue;
            }
            out.push(Thing::Turn(i));
        }
        if let Some(thread) = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Thread {}))
        {
            for id in &thread.children {
                if Some(id) != docked_node {
                    out.push(Thing::Notice(id.clone()));
                }
            }
        }
        out.push(Thing::Pin);
        out.push(Thing::Queue);
        out
    }

    /// What the dock draws this frame, as rows.
    fn dock_rows(
        &self,
        doc: &UiDoc,
        w: usize,
    ) -> (Vec<Line>, Option<String>, Option<orrery_proto::NodeId>) {
        let m = self.mono();
        if !self.has_dock(doc) {
            return (vec![], None, None);
        }
        if let Some(view) = self.asking_view() {
            let surface = crate::testing::as_surface(&view);
            let (title, children) = match &surface.kind {
                SurfaceKind::Stack {
                    title, children, ..
                } => (title.clone(), children.clone()),
                _ => (None, vec![surface.clone()]),
            };
            let asked = children.iter().rev().find(|c| {
                matches!(
                    c.kind,
                    SurfaceKind::Question { .. } | SurfaceKind::Form { .. }
                )
            });
            // Untitled, the question itself heads the dock.
            let untitled = title.is_none();
            let (title, step) = split_step(title.as_deref().unwrap_or(""));
            let mut dv = DockView {
                title,
                step,
                state: "asking".into(),
                prompt: String::new(),
                items: vec![],
                selected: 0,
                busy: None,
                note: None,
                error: None,
                summary: None,
                form: None,
            };
            match asked.map(|a| &a.kind) {
                Some(SurfaceKind::Question {
                    prompt,
                    choices,
                    default,
                    multi,
                    ..
                }) => {
                    if untitled {
                        // A confirm's detail is on the line under the
                        // question (decision 0083 §1).
                        let (head, detail) = prompt.split_once('\n').unwrap_or((prompt, ""));
                        dv.title = head.to_owned();
                        dv.prompt = detail.to_owned();
                    } else {
                        dv.prompt.clone_from(prompt);
                    }
                    let picked = &self.live.selection.picked;
                    dv.items = choices
                        .iter()
                        .map(|c| DockItem {
                            label: match (*multi, picked.contains(&c.value)) {
                                (false, _) => c.label.clone(),
                                (true, true) => format!("[x] {}", c.label),
                                (true, false) => format!("[ ] {}", c.label),
                            },
                            detail: if default.as_deref() == Some(c.value.as_str()) {
                                "default".into()
                            } else {
                                String::new()
                            },
                        })
                        .collect();
                    dv.selected = self.live.selection.at;
                }
                Some(SurfaceKind::Form { fields, submit }) if fields.len() > 1 => {
                    let at = self.form.as_ref().map_or(0, |f| f.at);
                    let typed = self.composer.text().to_owned();
                    let mut fv = from::form_view(
                        fields,
                        submit,
                        &Local {
                            field: Some((at, typed)),
                            ..Local::default()
                        },
                    );
                    if let Some(state) = &self.form {
                        for (i, f) in fields.iter().enumerate() {
                            if let Some(v) = state.values.get(&f.name).and_then(|v| v.as_str()) {
                                fv.fields[i].value = v.to_owned();
                            }
                        }
                    }
                    dv.form = Some(fv);
                }
                // One field is answered in the input, which carries its label:
                // the dock only says what is being set up.
                Some(SurfaceKind::Form { .. }) => {}
                _ => {}
            }
            let mut rows = lines_of(orrery_cells::soft(|| chrome::dock(&dv, w, m)));
            // What the flow says before asking (the files a trust prompt is
            // about) goes under the rule, above the question.
            let extra: Vec<Line> = children
                .iter()
                .filter(|c| {
                    !matches!(
                        c.kind,
                        SurfaceKind::Question { .. } | SurfaceKind::Form { .. }
                    )
                })
                .flat_map(|c| from::surface_lines(c, &Local::default(), w.saturating_sub(2), m))
                .map(|l| [vec![orrery_cells::sp(2)], l].concat())
                .collect();
            if !extra.is_empty() && !rows.is_empty() {
                let tail = rows.split_off(1);
                rows.extend(extra);
                rows.extend(tail);
            }
            return (rows, Some(view.id.clone()), None);
        }
        let mut ids = Self::dock_children(doc);
        let overlaid: Vec<orrery_proto::NodeId> = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Overlay {}))
            .map(|n| n.children.clone())
            .unwrap_or_default();
        // The node the host waits on comes into the dock, unless it is in the
        // overlay, which draws it itself.
        let active = self
            .active_node()
            .map(|(id, _)| id)
            .filter(|id| !overlaid.contains(id));
        if let Some(id) = &active
            && !ids.contains(id)
        {
            ids.push(id.clone());
        }
        let mut rows = Vec::new();
        for id in &ids {
            let cursor = self.list_cursor(doc, id);
            let body = from::node(doc, id, cursor.as_deref(), w, m);
            let is_element = matches!(
                doc.nodes.get(id).map(|n| &n.kind),
                Some(NodeKind::Element { .. })
            );
            if !is_element && rows.is_empty() {
                rows.push(orrery_cells::rule(w, None, None, "ac", '─'));
            }
            rows.extend(body);
        }
        (rows, None, active)
    }

    /// The question's bar in `room` rows at most: its keys first, then as much of the request as is left, a page of it
    /// when it does not fit. What it shows is what [`Request::seen`] goes by, so the caller draws every row of it.
    pub(super) fn consent_rows(&mut self, w: usize, room: usize) -> Vec<Line> {
        let Some(p) = self.prompt().cloned() else {
            self.request = Request::default();
            return vec![];
        };
        let p = &p;
        let remaining = self.remaining_ms(p);
        // The tool the request is for is the call waiting on it: the newest
        // running one. The reason is the command, in the policy's words, and
        // all of it goes below, where nothing is cut.
        let running = self.store.live().and_then(|t| {
            t.surfaces
                .iter()
                .rev()
                .find_map(|s| match (&s.status, &s.kind) {
                    (
                        Some(orrery_proto::Status::Running | orrery_proto::Status::Pending) | None,
                        SurfaceKind::Stack {
                            title: Some(name), ..
                        },
                    ) => Some(name.clone()),
                    _ => None,
                })
        });
        // The bar's other words, on one row, with what would not show written out too.
        let plain = |s: &str| orrery_cells::request_rows(s, usize::MAX).join(" ");
        let tool = plain(running.as_deref().unwrap_or("this"));
        let folder = plain(&tilde_ws(&self.workspace_path()));
        let choice = |key: &str, label: &str| ConsentChoice {
            key: key.into(),
            label: label.into(),
        };
        let mut v = ConsentView {
            tool,
            command: String::new(),
            detail: if folder.is_empty() {
                folder
            } else {
                // One row, its end kept: the request needs the others.
                let keep = w.saturating_sub(4 + "workspace …".len());
                let mut from = folder.len();
                let mut cells = 0;
                for (i, c) in folder.char_indices().rev() {
                    cells += orrery_cells::cw(c);
                    if cells > keep {
                        break;
                    }
                    from = i;
                }
                let cut = if from > 0 { "…" } else { "" };
                format!("workspace {cut}{}", &folder[from..])
            },
            choices: vec![
                choice("y", "allow once"),
                choice("a", "allow always"),
                choice("n", "deny"),
                choice("d", "deny always"),
                choice("e", "explain"),
            ],
            state: if self.bar_waits() { "held" } else { "asking" }.into(),
            selected: self.consent_at,
            seconds: Some(remaining.div_ceil(1000)),
            queued: self
                .store
                .state()
                .turns
                .iter()
                .flat_map(|t| t.prompts.iter())
                .filter(|q| q.resolved.is_none())
                .count()
                .saturating_sub(1),
            more: None,
        };
        // The host used the fallback: a key pressed now would answer nothing.
        if remaining == 0 {
            v.choices.clear();
            v.detail = format!(
                "the deadline passed: denied — no answer in {} s",
                p.deadline_ms.div_ceil(1000)
            );
        }
        let m = self.mono();
        let bar = |v: &ConsentView| lines_of(orrery_cells::soft(|| chrome::consent(v, w, m)));
        let before = self.request.hint();
        self.request.cut(&p.id, &p.reason, w);
        // The box around it, its folder and its keys: the rows of a bar with one row of request, less that row.
        let around = bar(&v).len().saturating_sub(1);
        if self.request.rows.len() + around > room {
            // One more for the row that says where the page is.
            v.more = Some(self.request.page(room.saturating_sub(around + 1)));
        } else {
            self.request.whole();
            if self.explain {
                // The whole reason in words, unless it would push the keys off.
                let folder = std::mem::replace(&mut v.detail, plain(&p.reason));
                v.command = self.request.text();
                if bar(&v).len() > room {
                    v.detail = folder;
                }
            }
        }
        v.command = self.request.text();
        // The hints of the input and the footer were made before this: say it right in the next frame.
        self.dirty |= self.request.hint() != before;
        let mut rows = bar(&v);
        rows.truncate(room);
        rows
    }

    fn workspace_path(&self) -> String {
        self.store
            .ui()
            .and_then(|doc| {
                doc.nodes.values().find_map(|n| match &n.kind {
                    NodeKind::Banner { workspace, .. } => Some(workspace.clone()),
                    _ => None,
                })
            })
            .unwrap_or_default()
    }

    /// The input's view model: the host's label, hint and mode, and what is
    /// typed here.
    pub(crate) fn input_view(&self, consent: bool) -> InputView {
        let node = self.input_node();
        let (label, hint) = self.input_words();
        let secret = self.answering_secret()
            || (self.asking().is_none() && matches!(node, Some((InputMode::Secret, _))));
        // What was typed stays in sight while the question has the keys.
        let disabled = (consent && self.composer.text().trim().is_empty())
            || matches!(node, Some((InputMode::Disabled, _)));
        let full = self.composer.text();
        // A pasted block still in the input shows as its chip; what is typed
        // around it shows as text.
        let chip = self
            .paste_chip
            .as_ref()
            .filter(|(p, _)| full.contains(p.as_str()));
        let owned: String = match chip {
            Some((p, _)) => full.replacen(p.as_str(), "", 1).trim().to_owned(),
            None => full.to_owned(),
        };
        let text = owned.as_str();
        let lines: Vec<&str> = text.split('\n').collect();
        let busy = self.busy();
        let placeholder = match &node {
            _ if consent => self
                .request
                .hint()
                .map_or("answer the consent bar above to continue", |(_, say)| say)
                .to_owned(),
            _ if self.choosing_elsewhere().is_some() => "Type to queue a message".to_owned(),
            Some((_, p)) if p != crate::app::PROMPT && p != "Type a message, or / for commands" => {
                p.clone()
            }
            _ if busy && self.asking().is_none() && self.steerable() => {
                "Turn running · enter steers".to_owned()
            }
            _ if busy && self.asking().is_none() => "Turn running · enter queues".to_owned(),
            _ => "Ask anything · / commands".to_owned(),
        };
        let hint = hint.unwrap_or_else(|| {
            if busy && self.asking().is_none() && self.steerable() {
                "enter steer|esc stop".into()
            } else if busy && self.asking().is_none() {
                "enter queue|esc stop".into()
            } else {
                "enter send|shift+enter newline|↑ history".into()
            }
        });
        let hint = if consent && !disabled && self.box_takes_typing() {
            "shift+tab back to your message".into()
        } else {
            hint.replace(" · ", "|")
        };
        InputView {
            focus: !self.thread_focus && self.overlay.is_none() && !consent,
            disabled,
            label: label.filter(|_| !consent),
            text: (lines.len() <= 1 && !text.is_empty()).then(|| text.to_owned()),
            secret,
            lines: (lines.len() > 1).then(|| {
                let from = lines.len().saturating_sub(6);
                lines[from..].iter().map(|s| (*s).to_owned()).collect()
            }),
            placeholder,
            hint,
            error: self.input_error.clone(),
            chip: chip.map(|(_, n)| format!("[pasted {n} lines]")),
            vim: None,
        }
    }

    /// The slash popup, while a command is being typed.
    fn slash_view(&self) -> Option<SlashView> {
        let text = self.composer.text();
        if !text.starts_with('/')
            || text.contains(char::is_whitespace)
            || self.overlay.is_some()
            || self.thread_focus
        {
            return None;
        }
        let items: Vec<CmdItem> = self
            .all_commands()
            .iter()
            .filter(|c| c.name.starts_with('/'))
            .map(|c| CmdItem {
                name: c.name.clone(),
                usage: c.args.clone(),
                desc: c.summary.clone(),
                disabled: false,
                when: String::new(),
                when_short: String::new(),
            })
            .collect();
        let n = items.iter().filter(|c| c.name.starts_with(text)).count();
        Some(SlashView {
            query: text.to_owned(),
            items,
            selected: self.slash_at.min(n.saturating_sub(1)),
            state: "ready".into(),
            error: None,
            loading: None,
            shell: None,
        })
    }

    /// The key hints of whatever has focus, for the footer.
    fn focus_hints(&self, consent: bool, docked: bool) -> String {
        if let Some(o) = &self.overlay {
            return match o {
                Overlay::Help { .. } => "type filter|esc close".into(),
                Overlay::Theme { .. } => "↑↓ preview|enter keep|esc restore".into(),
                Overlay::Palette { .. } => "type filter|↑↓ move|enter run|esc close".into(),
                Overlay::Cost => "esc close".into(),
                Overlay::History { .. } => "ctrl+r older|enter use|esc cancel".into(),
                Overlay::Panes { .. } => "↑↓ move|space show/hide|esc close".into(),
            };
        }
        if self.bar_waits() {
            return "tab answer|esc deny & stop".into();
        }
        if let Some((why, _)) = self.request.hint().filter(|_| consent) {
            return format!("{why}|n deny|d never|esc deny & stop");
        }
        if consent {
            return "y allow|a always|n deny|d never|esc deny & stop".into();
        }
        if self.pane_focus.is_some() {
            return "esc close|F6 next|↑↓ scroll|x close".into();
        }
        if self.thread_focus || self.scroll > 0 {
            return "pgup/pgdn scroll|end follow|esc input".into();
        }
        if self.selected_turn.is_some() {
            return "c copy|r retry|e edit|esc".into();
        }
        if let Some((_, rows)) = self.tasks_node() {
            return match (
                rows.is_empty(),
                rows.iter().any(|(_, st, _)| st == "running"),
            ) {
                (true, _) => "esc close".into(),
                (false, true) => "↑↓ move|enter view|x stop|esc close".into(),
                (false, false) => "↑↓ move|enter view|esc close".into(),
            };
        }
        if self.switcher_cursor().is_some() {
            return "←→ move|enter switch|↑ back|esc input".into();
        }
        if self.indicator_focused() {
            return if self.views().0.len() > 1 {
                "enter tasks|↓ views|↑ input".into()
            } else {
                "enter tasks|↑ input".into()
            };
        }
        // Their question's keys are theirs; typing here still queues.
        if self.choosing_elsewhere().is_some() {
            return "enter queue".into();
        }
        if docked {
            return match self.asking().map(|(_, s)| s.kind) {
                Some(SurfaceKind::Question { choices, .. }) if choices.is_empty() => {
                    "enter answer|esc cancel".into()
                }
                Some(SurfaceKind::Question { multi: true, .. }) => {
                    "↑↓ move|space tick|enter send|esc cancel".into()
                }
                Some(SurfaceKind::Form { fields, .. }) if fields.len() > 1 => {
                    "enter next|esc cancel".into()
                }
                Some(SurfaceKind::Form { .. }) => "enter save|esc cancel".into(),
                _ => "↑↓ move|enter choose|esc cancel".into(),
            };
        }
        if self.busy() {
            let mut h = "esc stop|ctrl+c interrupt".to_owned();
            if self.has_thought() {
                h.push_str("|ctrl+o thinking");
            }
            return h;
        }
        // An extension's status segments take the room the longer hint
        // would: at 80 columns there is no gap left for them otherwise.
        // A bound key (decision 0083 §4) follows the host's hint as
        // `<key> <ext>: <rest>`, last so it drops first when narrow.
        let bound: Vec<String> = self
            .store
            .ui()
            .and_then(|doc| {
                doc.nodes.values().find_map(|n| match &n.kind {
                    NodeKind::Input {
                        keys,
                        mode: InputMode::Prompt,
                        ..
                    } => Some(keys),
                    _ => None,
                })
            })
            .into_iter()
            .flatten()
            .filter(|b| orrery_proto::ui::reserved_key(&b.key).is_none())
            .map(|b| match b.command.split_once('.') {
                Some((ext, rest)) => format!("{} {ext}: {rest}", b.key),
                None => format!("{} {}", b.key, b.command),
            })
            .collect();
        if !self.ext_status().is_empty() || !bound.is_empty() {
            return std::iter::once("? keys".to_owned())
                .chain(bound)
                .collect::<Vec<_>>()
                .join("|");
        }
        "? keys|/ commands".into()
    }

    fn footer_view(&self, doc: &UiDoc, consent: bool, docked: bool) -> FooterView {
        let (mode, tokens, micro, model, model_error, ctx, (tasks, agents)) = doc
            .nodes
            .values()
            .find_map(|n| match &n.kind {
                NodeKind::Footer {
                    mode,
                    tokens,
                    micro_usd,
                    model,
                    model_error,
                    context,
                    tasks,
                    agents,
                    ..
                } => Some((
                    mode.clone(),
                    *tokens,
                    *micro_usd,
                    model.clone(),
                    *model_error,
                    *context,
                    (*tasks, *agents),
                )),
                _ => None,
            })
            .unwrap_or_default();
        let model = model.or_else(|| {
            self.model
                .as_deref()
                .map(|m| m.split_once(" · ").map_or(m, |(_, b)| b).to_owned())
        });
        FooterView {
            mode: mode.unwrap_or_else(|| "default".into()),
            hints: self.focus_hints(consent, docked),
            tokens: tokens.filter(|t| *t > 0).map(from::kilo),
            cost: micro.map_or_else(|| "$ —".to_owned(), from::usd),
            model,
            model_error,
            ctx: ctx
                .filter(|c| c.limit > 0)
                .map(|c| u32::try_from(c.used * 100 / c.limit).unwrap_or(100)),
            armed: self
                .armed_at
                .is_some_and(|at| self.now_ms.saturating_sub(at) < 2000),
            tasks,
            agents,
            indicator: self.indicator_focused(),
            views: self.views().0,
            view: self.views().1,
            view_states: self.view_states(),
            switcher: self.switcher_cursor(),
        }
    }

    /// The overlay's rows, when one is open.
    /// The `ctrl+p` list: each pane that holds a mod, whether it shows, its mods' titles.
    pub(super) fn pane_toggles(&self, doc: &UiDoc) -> Vec<orrery_cells::placed::PaneToggle> {
        let (lp, rp, _) = orrery_cells::placed::regions(doc, &|id| self.dismissed.contains(id));
        [("left", lp, 0), ("right", rp, 1)]
            .into_iter()
            .filter(|(_, ids, _)| !ids.is_empty())
            .map(|(side, ids, k)| orrery_cells::placed::PaneToggle {
                side: side.into(),
                shown: !self.panes_hidden[k],
                names: ids
                    .iter()
                    .map(|id| {
                        doc.placed
                            .get(id)
                            .and_then(|p| p.title.clone())
                            .unwrap_or_else(|| id.to_string())
                    })
                    .collect::<Vec<_>>()
                    .join(" · "),
            })
            .collect()
    }

    fn overlay_rows(&self, doc: &UiDoc, w: usize, h: usize) -> Vec<Line> {
        let m = self.mono();
        if let Some(o) = &self.overlay {
            return match o {
                Overlay::Help { filter } => {
                    let keys = KEYS
                        .iter()
                        .map(|(k, a)| orrery_cells::el::input::KeyV {
                            key: (*k).into(),
                            action: (*a).into(),
                            disabled: false,
                        })
                        .collect();
                    let v = orrery_cells::el::input::HelpView {
                        keys,
                        filter: (!filter.is_empty()).then(|| filter.clone()),
                        note: None,
                        visible: Some(10),
                    };
                    lines_of(orrery_cells::soft(|| {
                        orrery_cells::el::input::help(&v, w, m)
                    }))
                }
                Overlay::History { .. } => Vec::new(),
                Overlay::Panes { at } => {
                    orrery_cells::placed::panes_list(&self.pane_toggles(doc), *at, w, m)
                }
                Overlay::Palette { query, at } => {
                    let entries = self.palette_entries(query);
                    let mut groups: Vec<orrery_cells::el::input::PaletteGroup> = Vec::new();
                    for e in &entries {
                        if groups.last().is_none_or(|g| g.label != e.group) {
                            groups.push(orrery_cells::el::input::PaletteGroup {
                                label: e.group.into(),
                                items: vec![],
                                loading: None,
                                error: None,
                            });
                        }
                        if let Some(g) = groups.last_mut() {
                            g.items.push(orrery_cells::el::input::PaletteItem {
                                label: e.label.clone(),
                                detail: e.detail.clone(),
                                disabled: false,
                            });
                        }
                    }
                    let v = orrery_cells::el::input::PaletteView {
                        query: query.clone(),
                        groups,
                        selected: entries.get(*at).map(|e| e.label.clone()),
                    };
                    lines_of(orrery_cells::soft(|| {
                        orrery_cells::el::input::palette(&v, w, m)
                    }))
                }
                Overlay::Cost => {
                    let v = self.cost_view(doc);
                    let inner = lines_of(orrery_cells::soft(|| {
                        orrery_cells::el::context::cost(&v, w.saturating_sub(4), m)
                    }));
                    orrery_cells::boxed(
                        inner,
                        w,
                        &orrery_cells::BoxOpts {
                            t: Some(vec![t("cost", "b")]),
                            r: Some(vec![t("esc", "d")]),
                            c: if m { "i".into() } else { "ac".into() },
                            k: if m {
                                orrery_cells::BoxKind::Heavy
                            } else {
                                orrery_cells::BoxKind::Round
                            },
                            ..Default::default()
                        },
                    )
                }
                Overlay::Theme { at, .. } => {
                    let v = orrery_cells::el::sessions::ThemeView {
                        themes: THEMES
                            .iter()
                            .map(|(id, l)| orrery_cells::el::sessions::ThemeRow {
                                id: (*id).into(),
                                label: (*l).into(),
                            })
                            .collect(),
                        selected: *at,
                        error: None,
                    };
                    let items = orrery_cells::soft(|| orrery_cells::el::sessions::theme(&v, w, m));
                    let mut rows = Vec::new();
                    for i in items {
                        match i {
                            CItem::Line(l) => rows.push(l),
                            CItem::Blk(b) => {
                                if let orrery_cells::Fill::Preview { lines, theme } = b.fill {
                                    for l in lines_of(lines) {
                                        rows.push(
                                            [vec![t(format!("\u{E020}{theme}"), "preview")], l]
                                                .concat(),
                                        );
                                    }
                                }
                            }
                            CItem::Skip => {}
                        }
                    }
                    rows
                }
            };
        }
        let Some(ov) = doc
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Overlay {}))
        else {
            return vec![];
        };
        // Another connection's picker shows no cursor (decision 0058 §5): a
        // cursor past the last row is on none.
        let theirs = self.choosing_elsewhere().is_some();
        let max = usize::MAX.to_string();
        let cursor = |id: &orrery_proto::NodeId| {
            if theirs {
                Some(max.as_str())
            } else {
                self.node_cursor.get(id.as_str()).map(String::as_str)
            }
        };
        // `/extensions`: the focus and the marks are this client's (decision 0107 §5).
        let view = serde_json::json!({ "focus": self.ext_focus, "marked": self.ext_marked });
        // An agent's view is not drawn over the thread's foot: it is the
        // thread (decision 0031 §4).
        ov.children
            .iter()
            .filter(|id| !matches!(doc.nodes.get(*id).map(|n| &n.kind), Some(NodeKind::Element { el, .. }) if el == "agentview"))
            .flat_map(|id| from::overlay_node(doc, id, cursor(id), &view, h, w, m))
            .collect()
    }

    /// What goes to the normal screen on the way out (element L2·35): how
    /// long, what it cost, how many tokens. `None` when the screen was never
    /// the fullscreen one.
    #[must_use]
    pub fn exit_summary(&self, w: usize) -> Option<Vec<Line>> {
        let doc = self.store.ui()?;
        let banner = Self::banner_view(doc)?;
        let turns = self
            .store
            .state()
            .turns
            .iter()
            .filter(|t| t.id != orrery_client::DETACHED_TURN)
            .count();
        let (tokens, micro) = doc
            .nodes
            .values()
            .find_map(|n| match &n.kind {
                NodeKind::Footer {
                    tokens, micro_usd, ..
                } => Some((*tokens, *micro_usd)),
                _ => None,
            })
            .unwrap_or_default();
        let mut rows = vec![(
            "duration".to_owned(),
            secs(self.now_ms.saturating_sub(self.ui_at.unwrap_or(0))),
        )];
        let cost = match (micro, tokens) {
            (Some(c), Some(t)) => format!("{} · {} tokens", from::usd(c), from::kilo(t)),
            (None, Some(t)) => format!("$ — · {} tokens", from::kilo(t)),
            _ => "$ — · — tokens".to_owned(),
        };
        rows.push(("cost".to_owned(), cost));
        rows.push(("turns".to_owned(), turns.to_string()));
        // The exact command that comes back to this session (decision 0019).
        let resume = doc.nodes.values().find_map(|n| match &n.kind {
            NodeKind::Banner {
                session: Some(s), ..
            } => Some(format!("orrery --resume {s}")),
            _ => None,
        });
        let v = orrery_cells::el::feedback::ExitView {
            harness: (turns > 0).then_some(banner.harness),
            rows,
            resume,
            error: None,
        };
        Some(lines_of(orrery_cells::soft(|| {
            orrery_cells::el::feedback::exit(&v, w, self.mono())
        })))
    }

    /// The palette's entries that match what is typed, grouped: commands,
    /// then settings.
    pub(crate) fn palette_entries(&self, query: &str) -> Vec<PaletteEntry> {
        let q = query.to_lowercase();
        let mut out: Vec<PaletteEntry> = self
            .all_commands()
            .iter()
            .filter(|c| c.name.starts_with('/'))
            .map(|c| PaletteEntry {
                group: "commands",
                label: c.name.clone(),
                detail: c.summary.clone(),
                line: if c.args.is_empty() {
                    c.name.clone()
                } else {
                    format!("{} ", c.name)
                },
                runs: c.args.is_empty(),
            })
            .collect();
        out.push(PaletteEntry {
            group: "settings",
            label: "ui.theme".into(),
            detail: self.theme_kind.name().into(),
            line: "/theme".into(),
            runs: true,
        });
        out.push(PaletteEntry {
            group: "settings",
            label: "keys".into(),
            detail: "? on an empty input".into(),
            line: "?".into(),
            runs: true,
        });
        out.retain(|e| {
            q.is_empty()
                || e.label.to_lowercase().contains(&q)
                || e.detail.to_lowercase().contains(&q)
        });
        out
    }

    /// `/cost` from what the host counted per turn.
    fn cost_view(&self, doc: &UiDoc) -> orrery_cells::el::context::CostView {
        use orrery_cells::el::content::CellV;
        let model = doc
            .nodes
            .values()
            .find_map(|n| match &n.kind {
                NodeKind::Footer { model, .. } => model.clone(),
                _ => None,
            })
            .unwrap_or_default();
        let mut turns = Vec::new();
        let (mut tok, mut micro, mut priced) = (0u64, 0u64, true);
        for (i, t) in self.store.state().turns.iter().enumerate() {
            let Some(meta) = doc.turns.get(&t.id) else {
                continue;
            };
            let Some(echo) = meta.echo.as_deref().filter(|e| !e.starts_with('/')) else {
                continue;
            };
            let tk = meta.tokens.unwrap_or(0);
            tok += tk;
            let cost = match meta.micro_usd {
                Some(c) => {
                    micro += c;
                    CellV::Plain(from::usd(c))
                }
                None => {
                    priced = false;
                    CellV::Styled("—".into(), "d".into())
                }
            };
            turns.push(vec![
                CellV::Plain(format!("{} {echo}", i + 1)),
                CellV::Plain(model.clone()),
                CellV::Plain(from::kilo(tk)),
                cost,
            ]);
        }
        let total = if micro == 0 && !priced {
            "$ —".to_owned()
        } else {
            format!("{}{}", if priced { "" } else { "≥ " }, from::usd(micro))
        };
        orrery_cells::el::context::CostView {
            state: if turns.is_empty() {
                "empty".into()
            } else {
                "ready".into()
            },
            models: vec![vec![
                CellV::Plain(model),
                CellV::Plain(String::new()),
                CellV::Plain(from::kilo(tok)),
                CellV::Plain(total.clone()),
            ]],
            turns,
            session: format!(
                "{} · {} tok",
                secs(self.now_ms.saturating_sub(self.ui_at.unwrap_or(0))),
                from::kilo(tok)
            ),
            total,
            selected: None,
            warn: (!priced).then(|| {
                "The provider reports no price for some turns; their cost is left out.".to_owned()
            }),
        }
    }

    /// The history entry ctrl+r lands on: the `back`-th newest that contains
    /// the query, and `k of n`.
    pub(crate) fn history_match(&self, query: &str, back: usize) -> (String, String) {
        let q = query.to_lowercase();
        let hits: Vec<&String> = self
            .composer
            .history()
            .iter()
            .rev()
            .filter(|h| h.to_lowercase().contains(&q))
            .collect();
        if hits.is_empty() {
            return (String::new(), "0 of 0".into());
        }
        let k = back.min(hits.len() - 1);
        (hits[k].clone(), format!("{} of {}", k + 1, hits.len()))
    }

    /// Draw the whole screen.
    pub(super) fn draw_fullscreen(&mut self, buf: &mut Buffer) {
        let screen = buf.area;
        let fw = usize::from(screen.width);
        let paint = Paint::new(self.kind(), self.now_ms);
        let Some(doc) = self.store.ui().cloned() else {
            return;
        };
        let consent = self.answerable();
        // Placed surfaces (plan 41): panes beside the thread column, from the
        // top row to the footer; folded into band rows when narrow.
        let dismissed = self.dismissed.clone();
        let (lp, rp, bp) = orrery_cells::placed::regions(&doc, &|id| dismissed.contains(id));
        // A pane hidden with ctrl+p gives its width to the thread; its mods keep running.
        let lp = if self.panes_hidden[0] { Vec::new() } else { lp };
        let rp = if self.panes_hidden[1] { Vec::new() } else { rp };
        let split = orrery_cells::placed::split(fw, !lp.is_empty(), !rp.is_empty());
        let folded: Vec<Vec<orrery_proto::NodeId>> = if split.folded {
            [lp.clone(), rp.clone()]
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect()
        } else {
            Vec::new()
        };
        self.placed_order = if split.folded {
            folded
                .iter()
                .filter_map(|p| p.first().map(|id| (id.clone(), 2)))
                .collect()
        } else {
            lp.iter()
                .map(|id| (id.clone(), 0))
                .chain(rp.iter().map(|id| (id.clone(), 1)))
                .collect()
        };
        self.placed_order
            .extend(bp.iter().map(|id| (id.clone(), 2)));
        if self
            .pane_focus
            .as_ref()
            .is_some_and(|f| !self.placed_order.iter().any(|(id, _)| id == f))
        {
            self.pane_focus = None;
        }
        let lx = if split.left > 0 { split.left + 1 } else { 0 };
        let area = Rect {
            x: screen.x + u16::try_from(lx).unwrap_or(0),
            width: u16::try_from(split.thread).unwrap_or(screen.width),
            ..screen
        };
        let w = usize::from(area.width);
        let mut band = orrery_cells::placed::band_rows(
            &doc,
            &folded,
            &bp,
            w,
            self.pane_focus.as_ref(),
            self.mono(),
        );

        let (mut dock, hidden, docked_node) = self.dock_rows(&doc, w);
        // Keys go to the dock only when it asks something: a question, or the
        // node the host waits on. The tasks list takes its own keys
        // (decision 0027).
        let docked = hidden.is_some() || docked_node.is_some();
        // The host's notices (decision 0083 §2), newest on top, over the
        // client's own toasts.
        let mut notes = self.notice_lines(w);
        // Toasts: right-aligned on the rows above the input, three seconds,
        // two at most (element L2·30).
        let now = self.now_ms;
        let toasts: Vec<Line> = self
            .toasts
            .iter()
            .filter(|(_, _, at)| now.saturating_sub(*at) < 3000)
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|(text, kind, _)| {
                orrery_cells::el::feedback::toast_line(
                    &orrery_cells::el::feedback::Toast {
                        kind: kind.clone(),
                        text: text.clone(),
                    },
                    w,
                    self.mono(),
                )
            })
            .collect();
        notes.extend(toasts);
        let m = self.mono();
        let input_rows: Vec<Line> = match (&self.overlay, self.slash_view()) {
            (Some(Overlay::History { query, back }), _) => {
                let (entry, count) = self.history_match(query, *back);
                let v = orrery_cells::el::input::SearchView {
                    scope: "history".into(),
                    query: query.clone(),
                    count,
                    state: "ready".into(),
                    entry,
                    rows: vec![],
                    note: None,
                    error: None,
                };
                lines_of(orrery_cells::soft(|| {
                    orrery_cells::el::input::search(&v, w, m)
                }))
            }
            (_, Some(sv)) => lines_of(orrery_cells::soft(|| chrome::slash(&sv, w, m))),
            _ => chrome::input_lines(&self.input_view(consent), w, m),
        };
        let mut footer = chrome::footer_lines(&self.footer_view(&doc, consent, docked), fw, m);
        super::ext::splice_status(&mut footer, &self.ext_status());

        if let Ok(path) = std::env::var("ORRERY_DEBUG_DOCK") {
            let dump: Vec<String> = dock.iter().map(|l| orrery_cells::plain(l)).collect();
            let _ = std::fs::write(
                path,
                format!(
                    "{:#?}
---
{}",
                    self.asking_view(),
                    dump.join(
                        "
"
                    )
                ),
            );
        }
        // An agent's view pins its header over the thread (decision 0031
        // §4): the thread's rows start under it.
        let head = self
            .agent_view()
            .map(|(_, p)| orrery_cells::el::agent::agent_view_head(&p, w, m))
            .unwrap_or_default();
        let full = area;
        let hh = u16::try_from(head.len())
            .unwrap_or(0)
            .min(full.height.saturating_sub(1));
        for (i, l) in head.iter().take(usize::from(hh)).enumerate() {
            self.paint_row(
                &paint,
                l,
                full.x,
                full.y + u16::try_from(i).unwrap_or(0),
                full.width,
                buf,
            );
        }
        let area = Rect {
            y: full.y + hh,
            height: full.height - hh,
            ..full
        };
        // The question first: the dock, the band and the notices give their rows when its request needs them. One row of
        // the thread stays.
        let room = usize::from(area.height).saturating_sub(1 + input_rows.len() + footer.len());
        let mut consent_rows = self.consent_rows(w, room);
        if !consent_rows.is_empty()
            && consent_rows.len() + dock.len() + band.len() + notes.len() > room
        {
            dock.clear();
            band.clear();
            notes.clear();
        }
        consent_rows.extend(notes);
        let chrome_h =
            dock.len() + band.len() + consent_rows.len() + input_rows.len() + footer.len();
        // A cloud session's setup and changes, between the thread and the dock.
        let session = self.session_rows(
            w,
            Self::session_cap(usize::from(area.height).saturating_sub(chrome_h)),
        );
        let below = chrome_h + session.len();
        let th = usize::from(area.height).saturating_sub(below).max(1);
        let th = th.min(usize::from(area.height));
        self.thread_rows = u16::try_from(th).unwrap_or(u16::MAX);
        // The overlay draws over the thread's rows: a list taller windows itself.
        let overlay = self.overlay_rows(&doc, w, th);

        // The thread: rows from the bottom up until the view, plus the
        // offset, is full.
        let cw = w.saturating_sub(1);
        let things = self.things(&doc, docked_node.as_ref());
        // What arrived below while scrolled up, for the `↓ N new` row.
        let count = self.store.state().turns.len();
        if self.scroll == 0 {
            self.seen_items = count;
            self.new_count = 0;
        } else if count > self.seen_items {
            self.new_count += count - self.seen_items;
            self.seen_items = count;
        }
        let scroll = usize::from(self.scroll);
        let need = th + scroll;
        let mut picked: Vec<Rc<Vec<Line>>> = Vec::new();
        let mut owners: Vec<usize> = Vec::new();
        let mut filled = 0usize;
        let mut reached_top = true;
        for (i, thing) in things.iter().enumerate().rev() {
            let rows = self.thing_rows(&doc, thing, cw, hidden.as_deref());
            filled += rows.len();
            owners.push(i);
            picked.push(rows);
            if filled >= need && i > 0 {
                reached_top = false;
                break;
            }
        }
        picked.reverse();
        owners.reverse();
        let owner_of: Vec<usize> = picked
            .iter()
            .zip(&owners)
            .flat_map(|(r, o)| std::iter::repeat_n(*o, r.len()))
            .collect();
        if let Ok(path) = std::env::var("ORRERY_DEBUG_THREAD") {
            let mut dump = format!(
                "th={th} things={} reached_top={reached_top}
",
                things.len()
            );
            for (k, r) in picked.iter().enumerate() {
                dump.push_str(&format!(
                    "== item {k} ({} rows)
",
                    r.len()
                ));
                for l in r.iter() {
                    dump.push_str(&format!(
                        "|{}|
",
                        orrery_cells::plain(l)
                    ));
                }
            }
            dump.push_str(&format!("{:#?}", self.store.state().turns));
            let _ = std::fs::write(path, dump);
        }
        let all: Vec<&Line> = picked.iter().flat_map(|r| r.iter()).collect();
        // The whole height, for the scroll thumb, once scrolled.
        let total = if scroll > 0 {
            let mut n = 0;
            for thing in &things {
                n += self.thing_rows(&doc, thing, cw, hidden.as_deref()).len();
            }
            n
        } else {
            all.len()
        };
        let mut scroll = scroll;
        if scroll > 0 {
            if let Some(before) = self.last_total
                && total as u32 > before
            {
                scroll += (total as u32 - before) as usize;
            }
            self.last_total = Some(u32::try_from(total).unwrap_or(u32::MAX));
        } else {
            self.last_total = None;
        }
        // A click or a drag on the scrollbar, landed now the height is known:
        // the bar's top row is the thread's top, its last row the bottom.
        if let Some(row) = self.bar_jump.take()
            && scroll > 0
        {
            let span = total.saturating_sub(th);
            let row = usize::from(row).min(th.saturating_sub(1));
            let top = span * row / th.saturating_sub(1).max(1);
            scroll = span - top;
        }
        let all: Vec<&Line> = if scroll > usize::from(self.scroll) {
            // Grown below: walk again, further up.
            let need = th + scroll;
            let mut rows: Vec<Rc<Vec<Line>>> = Vec::new();
            let mut n = 0;
            for thing in things.iter().rev() {
                let r = self.thing_rows(&doc, thing, cw, hidden.as_deref());
                n += r.len();
                rows.push(r);
                if n >= need {
                    break;
                }
            }
            rows.reverse();
            picked = rows;
            picked.iter().flat_map(|r| r.iter()).collect()
        } else {
            all
        };
        if reached_top {
            scroll = scroll.min(all.len().saturating_sub(th));
        }
        self.scroll = u16::try_from(scroll).unwrap_or(u16::MAX);
        let scroll = usize::from(self.scroll);
        let end = all.len().saturating_sub(scroll);
        let start = end.saturating_sub(th);
        let mut view: Vec<Line> = all[start..end].iter().map(|l| (*l).clone()).collect();
        let scrolled = scroll > 0;
        if scrolled {
            view.pop();
            while view.len() < th.saturating_sub(1) {
                view.push(vec![]);
            }
            view.push(chrome::new_pill(self.new_count, cw));
        }
        let lead = if !scrolled && view.len() < th && !reached_top {
            th - view.len()
        } else {
            0
        };
        for _ in 0..lead {
            view.insert(0, vec![]);
        }
        let trk = scrolled.then(|| {
            orrery_cells::screen::thumb(
                total.saturating_sub(end.saturating_sub(start) + scroll),
                th,
                total.max(1),
            )
        });
        self.bar = Some(crate::app::Bar {
            x: area.x + u16::try_from(cw).unwrap_or(0),
            y: area.y,
            th: u16::try_from(th).unwrap_or(0),
            scrollable: scrolled || !reached_top,
        });
        // Where each folded reasoning line landed, for a click on it.
        self.thought_rows.clear();
        self.fold_rows.clear();
        for (k, l) in view.iter().enumerate() {
            let text = orrery_cells::plain(l);
            // A foldable surface's first row — a tool call's line, an agent's
            // result — carries the mark naming it (decision 0024).
            if let Some(id) = orrery_cells::from::fold_mark(l) {
                self.fold_rows
                    .push((area.y + u16::try_from(k).unwrap_or(0), id.to_owned()));
                continue;
            }
            if !(text.contains(" Thought for ")
                || text.contains(" Thinking… ")
                || text.starts_with("[thought]")
                || text.starts_with("[thinking]"))
            {
                continue;
            }
            if let Some(Thing::Turn(at)) = k
                .checked_sub(lead)
                .and_then(|k| owner_of.get(start + k))
                .and_then(|o| things.get(*o))
                && let Some(turn) = self.store.state().turns.get(*at)
            {
                self.thought_rows
                    .push((area.y + u16::try_from(k).unwrap_or(0), turn.id.clone()));
            }
        }
        let dimmed = !overlay.is_empty();
        for (y, (i, l)) in (area.y..).zip(view.iter().enumerate()) {
            let l = if dimmed && !is_marker(l) {
                dim(l.clone())
            } else {
                l.clone()
            };
            let mut row = pad(l, cw);
            row.push(match trk {
                Some((s0, n)) if i >= s0 && i < s0 + n => t("┃", if m { "i" } else { "ac" }),
                Some(_) => t("│", "dd"),
                None => t(" ", ""),
            });
            self.paint_row(&paint, &row, area.x, y, area.width, buf);
        }
        // The banner's logo, where its block landed in view.
        if let Some(items) = &self.banner_items
            && let Some(at) = view.iter().position(|l| {
                l.first().is_some_and(
                    |s| matches!(s, orrery_cells::Seg::T(x, c) if c == "blk" && x == "\u{E010}"),
                )
            })
            && let Some(blk) = items.iter().find_map(|i| match i {
                CItem::Blk(b) => Some(b.clone()),
                _ => None,
            })
        {
            let top = area.y + u16::try_from(at).unwrap_or(0);
            let rows = u16::try_from(blk.h.unwrap_or(1))
                .unwrap_or(1)
                .min(area.y + self.thread_rows - top);
            paint.items(
                &[CItem::Blk(orrery_cells::Blk {
                    lines: blk.lines.clone(),
                    ..blk
                })],
                Rect::new(area.x, top, u16::try_from(cw).unwrap_or(0), rows),
                buf,
            );
        }
        // The overlay, over the foot of the thread.
        if !overlay.is_empty() {
            let oh = overlay.len().min(th);
            let oy = area.y + u16::try_from(th - oh).unwrap_or(0);
            for (i, l) in overlay.iter().take(oh).enumerate() {
                // Padded to the width, as the thread's rows are: a short row
                // would leave the dimmed thread showing past its end.
                let l = &pad(l.clone(), usize::from(area.width));
                self.paint_row(
                    &paint,
                    l,
                    area.x,
                    oy + u16::try_from(i).unwrap_or(0),
                    area.width,
                    buf,
                );
            }
        }
        let mut y = area.y + u16::try_from(th).unwrap_or(0);
        let mut caret = None;
        // Where each running task's `✕` lands, for a click on it.
        self.stop_rows.clear();
        for l in &session {
            self.paint_row(&paint, l, area.x, y, area.width, buf);
            y += 1;
        }
        for l in &dock {
            if let Some((col, id)) = orrery_cells::el::agent::stop_mark(l) {
                self.stop_rows
                    .push((y, area.x + u16::try_from(col).unwrap_or(0), id.to_owned()));
            }
            self.paint_row(&paint, l, area.x, y, area.width, buf);
            y += 1;
        }
        // The band: under the dock, above the input (decision 0087).
        for l in &band {
            self.paint_row(&paint, l, area.x, y, area.width, buf);
            y += 1;
        }
        for l in &consent_rows {
            self.paint_row(&paint, l, area.x, y, area.width, buf);
            y += 1;
        }
        let input_top = y;
        for l in &input_rows {
            if let Some(c) = self.paint_row(&paint, l, area.x, y, area.width, buf) {
                caret.get_or_insert(c);
            }
            y += 1;
        }
        // Where the task indicator lands, for a click on it (decision 0031).
        self.indicator_at = None;
        for l in &footer {
            if let Some((col, w)) = orrery_cells::el::chrome::indicator_mark(l) {
                self.indicator_at = Some((
                    y,
                    area.x + u16::try_from(col).unwrap_or(0),
                    u16::try_from(w).unwrap_or(0),
                ));
            }
            self.paint_row(&paint, l, screen.x, y, screen.width, buf);
            y += 1;
        }
        // The panes: sticky columns from the top row down to the footer.
        let ph = usize::from(screen.height).saturating_sub(footer.len());
        for (left, ids, pw) in [(true, &lp, split.left), (false, &rp, split.right)] {
            if pw == 0 {
                continue;
            }
            let iw = pw - 2;
            let k = usize::from(!left);
            let focus = self.pane_focus.clone().filter(|f| ids.contains(f));
            // A pane of tabs keeps the one last shown, out of focus too (as Ink).
            if focus.is_some() {
                self.pane_tab[k].clone_from(&focus);
            }
            let rows = orrery_cells::placed::pane_rows(
                &doc,
                ids,
                iw,
                focus.as_ref(),
                self.pane_tab[k].as_ref(),
                m,
            );
            self.pane_scroll[k] = self.pane_scroll[k].min(rows.len().saturating_sub(ph));
            let top = self.pane_scroll[k];
            let x = if left {
                screen.x
            } else {
                area.x + area.width + 1
            };
            for (i, y) in (screen.y..).take(ph).enumerate() {
                let row = rows.get(top + i);
                let mut l = orrery_cells::placed::pane_side(row, iw, focus.is_some(), left, m);
                if !overlay.is_empty() {
                    l = dim(l);
                }
                self.paint_row(&paint, &l, x, y, u16::try_from(pw).unwrap_or(0), buf);
                if let Some(r) = row {
                    self.picture_at(
                        r,
                        x + if left { 0 } else { 2 },
                        y,
                        screen.y + u16::try_from(ph).unwrap_or(0),
                        buf,
                    );
                }
            }
        }
        // Images in the thread, where their whole box is in view.
        let bottom = area.y + u16::try_from(th).unwrap_or(0);
        if overlay.is_empty() {
            for (i, l) in view.iter().enumerate() {
                self.picture_at(
                    l,
                    area.x,
                    area.y + u16::try_from(i).unwrap_or(0),
                    bottom,
                    buf,
                );
            }
        }
        self.caret = self
            .input_caret(input_top, area, caret)
            .filter(|_| self.shows_caret() && self.overlay.is_none() && !self.thread_focus);
    }

    /// An image box opening on row `l` at (`x`, `y`): reserved for the picture
    /// when the whole box is above `bottom` (decision 0090).
    fn picture_at(&self, l: &Line, x: u16, y: u16, bottom: u16, buf: &mut Buffer) {
        let mut col = 0usize;
        for s in l {
            if let orrery_cells::Seg::T(_, c) = s
                && let Some(spec) = c.strip_prefix(orrery_cells::el::chart::IMAGE_MARK)
                && let Some((size, key)) = spec.split_once(':')
                && let Some((cols, rows)) = size.split_once('x')
                && let (Ok(cols), Ok(rows)) = (cols.parse::<u16>(), rows.parse::<u16>())
                && y + rows <= bottom
            {
                let rect = Rect::new(x + u16::try_from(col).unwrap_or(0), y, cols, rows);
                crate::marks::picture(rect, key, buf);
                return;
            }
            col += s.width();
        }
    }

    /// Paint one row; the private-use markers stand for what the element
    /// draws itself (the banner's block, a theme preview).
    fn paint_row(
        &self,
        paint: &Paint,
        l: &Line,
        x: u16,
        y: u16,
        w: u16,
        buf: &mut Buffer,
    ) -> Option<Position> {
        if let Some(orrery_cells::Seg::T(mk, c)) = l.first() {
            if is_marker(l) {
                let rest: Line = l[1..].to_vec();
                return paint.row(&rest, x, y, w, buf);
            }
            if c == "preview"
                && let Some(theme) = mk.strip_prefix('\u{E020}')
            {
                let p = Paint {
                    kind: ThemeKind::named(theme).unwrap_or(paint.kind),
                    ..*paint
                };
                return p.row(&l[1..].to_vec(), x, y, w, buf);
            }
        }
        paint.row(l, x, y, w, buf)
    }

    /// Where the terminal's cursor goes in the input: the element puts the
    /// caret after what is typed, and this moves it back to the composer's.
    fn input_caret(&self, _top: u16, area: Rect, painted: Option<Position>) -> Option<Position> {
        let end = painted?;
        let text = self.composer.text();
        // shortcut: with a paste chip in the input the caret stays after the text; map it through the chip when chips edit in place.
        if self
            .paste_chip
            .as_ref()
            .is_some_and(|(p, _)| text.contains(p.as_str()))
        {
            return painted;
        }
        let before = &text[..self.composer.caret()];
        let lines: Vec<&str> = text.split('\n').collect();
        let last = lines.len() - 1;
        let at = before.matches('\n').count();
        // shortcut: the input shows its last six lines; a caret above them sits at the start of the first shown.
        let row = at.max(lines.len().saturating_sub(6));
        let col = if row == at {
            before.rsplit('\n').next().map_or(0, |l| l.chars().count())
        } else {
            0
        };
        let n = |c: usize| i64::try_from(c).unwrap_or(0);
        // Every row's text starts where the last one's does: the caret cell less its length.
        let x = i64::from(end.x) - n(lines[last].chars().count()) + n(col);
        // A long line shown by its end never puts the caret on the prefix.
        let x = u16::try_from(x.max(i64::from(area.x) + 4)).unwrap_or(end.x);
        let up = u16::try_from(last - row).unwrap_or(0);
        Some(Position::new(x, end.y.saturating_sub(up)))
    }
}

/// Whether a row stands for the banner's block (its logo is painted apart).
fn is_marker(l: &Line) -> bool {
    matches!(l.first(), Some(orrery_cells::Seg::T(mk, _)) if mk == "\u{E010}" || mk == "\u{E011}")
}

/// `~/northwind/payments` for a path under the home directory.
fn tilde(path: &str) -> String {
    let home = Os::home()
        .map(|h| h.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !home.is_empty() && path.starts_with(&home) {
        return format!("~{}", path[home.len()..].replace('\\', "/"));
    }
    path.replace('\\', "/")
}

fn tilde_ws(path: &str) -> String {
    tilde(path)
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// `Set up Gemini · 2/3` → the title and its step.
fn split_step(title: &str) -> (String, Option<String>) {
    match title.rsplit_once(" · ") {
        Some((t, s)) if s.contains('/') && s.chars().all(|c| c.is_ascii_digit() || c == '/') => {
            (t.to_owned(), Some(s.to_owned()))
        }
        _ => (title.to_owned(), None),
    }
}

/// How much of a question's request was on screen.
#[derive(Default)]
pub(super) struct Request {
    /// The question and the width the rows are cut for. A question's text never changes.
    of: Option<(String, usize)>,
    rows: Vec<String>,
    /// The first row shown and how many are.
    from: usize,
    shown: usize,
    /// The rows shown so far with no gap, from the first.
    seen: usize,
    /// The window has no room for one row of it.
    low: bool,
}

impl Request {
    /// The rows of `text` in a box `w` wide, cut once: another question or another width starts again.
    fn cut(&mut self, id: &str, text: &str, w: usize) {
        if self.of.as_ref().is_none_or(|(i, at)| i != id || *at != w) {
            *self = Request {
                of: Some((id.to_owned(), w)),
                rows: orrery_cells::request_rows(text, w.saturating_sub(4)),
                ..Request::default()
            };
        }
    }

    /// All of it is shown.
    fn whole(&mut self) {
        (self.from, self.shown, self.seen) = (0, self.rows.len(), self.rows.len());
        self.low = false;
    }

    /// `n` rows of it are shown. With no room for one, the first is drawn past the window's end and counts as not seen.
    fn page(&mut self, n: usize) -> chrome::More {
        let last = self.rows.len().saturating_sub(n.max(1));
        // At the end it stays at the end: a row less of room never hides the last one again.
        let ended = self.shown > 0 && self.from + self.shown >= self.rows.len();
        self.from = if ended { last } else { self.from.min(last) };
        self.shown = n.max(1);
        self.low = n == 0;
        if n > 0 && self.from <= self.seen {
            self.seen = self.seen.max(self.from + n);
        }
        chrome::More {
            first: self.from + 1,
            last: self.from + self.shown,
            total: self.rows.len(),
            wait: !self.seen(),
        }
    }

    fn text(&self) -> String {
        let end = (self.from + self.shown).min(self.rows.len());
        self.rows[self.from..end].join("\n")
    }

    /// Whether every row of it was shown.
    pub(super) fn seen(&self) -> bool {
        self.of.is_some() && self.seen >= self.rows.len()
    }

    /// What to do before it can be allowed, when something is: for the footer, and for the input.
    pub(super) fn hint(&self) -> Option<(&'static str, &'static str)> {
        (self.of.is_some() && !self.seen()).then_some(if self.low {
            (
                "larger window to allow",
                "make the window larger to allow · n deny",
            )
        } else {
            ("↓ the rest", "↓ the rest of the request · n deny")
        })
    }

    /// Whether only a part of it is on screen.
    pub(super) fn paged(&self) -> bool {
        self.shown < self.rows.len()
    }

    /// A page on or back, one row of the last one kept. Never past a row not drawn yet: several keys can come
    /// between two frames.
    pub(super) fn turn(&mut self, on: bool) {
        let by = self.shown.saturating_sub(1).max(1);
        let last = self.rows.len().saturating_sub(self.shown);
        self.from = if on {
            (self.from + by).min(last).min(self.seen)
        } else {
            self.from.saturating_sub(by)
        };
    }
}
