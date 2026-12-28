//! The screen, as the host declares it (decision 0002).
//!
//! One [`View`] per session owns the [`UiDoc`] — layout, banner, thread,
//! dock, input, footer, the agent's state — and turns every change into the ops a
//! client applies. The harness never draws: it says what is on screen, the
//! [`Publisher`](crate::session::Publisher) puts it on the hub, and every
//! client renders the same document.
//!
//! Each mutation returns the ops it produced, and nothing when nothing
//! changed, so a status set to what it already says costs no frame.

use std::collections::BTreeMap;

use orrery_proto::ui::node_path;
use orrery_proto::{
    AgentState, CommandSpec, InputMode, LayoutMode, Node, NodeId, NodeKind, Placed, PlacedState,
    Placement, Surface, TurnMeta, UiDoc, UiOp,
};

/// The root: how the screen is laid out.
pub const ROOT: &str = "root";
/// The banner node.
pub const BANNER: &str = "banner";
/// The thread node.
pub const THREAD: &str = "thread";
/// The dock: where a question waits, directly above the input (decision 0004).
pub const DOCK: &str = "dock";
/// The input node.
pub const INPUT: &str = "input";
/// The footer node.
pub const FOOTER: &str = "footer";
/// The agent's state.
pub const STATUS: &str = "status";
/// Where a picker, the help sheet or the palette covers the thread
/// (decision 0007).
pub const OVERLAY: &str = "overlay";
/// The welcome under the banner on an empty thread (element L2·28).
pub const WELCOME: &str = "welcome";
/// What the settings hold that does not count, until the first line typed.
pub const SETTINGS: &str = "settings";

/// What a stopped extension's status segment ends with (decision 0089 §2).
// shortcut: a text mark, as `ExtStatus` has no state field; give it one when
// the clients draw `stopped` segments themselves (plan 41 W3).
pub const STOPPED_MARK: &str = " · stopped · /ext restart";

/// The node a placed surface takes: one per owner and id, so two owners
/// never touch each other's. Shared with the host, which finds a
/// component's owner by it (decision 0092 §6).
pub use orrery_proto::placed_node;

/// The name a footer segment is filed under: an extension's id, or the
/// owner itself (`agent`, `config`).
fn segment_owner(owner: &str) -> &str {
    owner.strip_prefix("ext:").unwrap_or(owner)
}

/// What an empty thread offers to start with, from the workspace itself:
/// its branch, its README, its tests. Three at most, and the tips.
#[must_use]
pub fn welcome(workspace: &std::path::Path) -> serde_json::Value {
    let mut suggestions = Vec::new();
    if let Some(branch) =
        git_branch(workspace).filter(|b| !matches!(b.as_str(), "main" | "master" | "trunk"))
    {
        suggestions.push(format!("Pick up the work on {branch}: what is left to do?"));
    }
    let readme = ["README.md", "README", "readme.md"]
        .iter()
        .any(|f| workspace.join(f).exists());
    if readme {
        suggestions.push("Explain what this project does and how it is laid out".to_owned());
    }
    let tests = ["tests", "test", "__tests__", "spec"]
        .iter()
        .any(|d| workspace.join(d).is_dir());
    suggestions.push(if tests {
        "Run the tests and fix what fails".to_owned()
    } else {
        "Find the riskiest code here and review it".to_owned()
    });
    suggestions.truncate(3);
    let empty = std::fs::read_dir(workspace).map_or(true, |mut d| d.next().is_none());
    serde_json::json!({
        "suggestions": suggestions,
        "tips": ["/ commands · ! shell · ? keys", "shift+enter adds a line · esc stops a turn · ctrl+o opens reasoning"],
        "state": if empty { "empty" } else { "ready" },
    })
}

/// The footer's facts, to change one of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FooterFacts {
    /// The permission mode.
    pub mode: Option<String>,
    /// Tokens this session.
    pub tokens: Option<u64>,
    /// Cost this session, micro-USD.
    pub micro_usd: Option<u64>,
    /// The model.
    pub model: Option<String>,
    /// The model cannot be reached.
    pub model_error: bool,
    /// How full the context window is.
    pub context: Option<orrery_proto::ContextUse>,
    /// The status line's slots.
    pub slots: Vec<String>,
    /// Background tasks running (decision 0027): processes since decision
    /// 0031; `None` hides the count.
    pub tasks: Option<u32>,
    /// Agents running, attached ones included (decision 0031).
    pub agents: Option<u32>,
    /// The views the switcher offers (decision 0031 §4); empty hides it.
    pub views: Vec<String>,
    /// The view on screen; `None` is main's.
    pub view: Option<String>,
    /// How each view but main's is doing (decision 0033 §2).
    pub view_states: std::collections::BTreeMap<String, orrery_proto::ViewState>,
    /// Extensions' status segments (decision 0083 §3).
    pub ext_status: Vec<orrery_proto::ui::ExtStatus>,
}

/// How many notices the host keeps on screen at once.
const MAX_NOTICES: usize = 5;

/// What the empty input box says when a message can be typed.
pub const PROMPT_PLACEHOLDER: &str = "Type a message, or / for commands";

/// The facts the banner states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    /// The product's name.
    pub name: String,
    /// Its version.
    pub version: String,
    /// The workspace the session runs in.
    pub workspace: String,
    /// Whether that workspace's own configuration is in force.
    pub trusted: bool,
    /// The model in use, as `provider · model`.
    pub model: Option<String>,
    /// The harness running, by name.
    pub harness: Option<String>,
    /// The workspace's git branch.
    pub branch: Option<String>,
    /// The session's id, for `orrery --resume` (decision 0019).
    pub session: Option<String>,
}

/// The branch a workspace has checked out, from its `HEAD` — `.git` a
/// directory, or a worktree's `.git` file pointing at one. `None` outside git
/// or on a detached head.
#[must_use]
pub fn git_branch(workspace: &std::path::Path) -> Option<String> {
    let mut dir = workspace.to_path_buf();
    loop {
        let dot = dir.join(".git");
        let gitdir = if dot.is_dir() {
            Some(dot)
        } else if dot.is_file() {
            let text = std::fs::read_to_string(&dot).ok()?;
            let at = text.trim().strip_prefix("gitdir:")?.trim();
            let p = std::path::PathBuf::from(at);
            Some(if p.is_absolute() { p } else { dir.join(p) })
        } else {
            None
        };
        if let Some(g) = gitdir {
            let head = std::fs::read_to_string(g.join("HEAD")).ok()?;
            return head
                .trim()
                .strip_prefix("ref: refs/heads/")
                .map(str::to_owned);
        }
        if !dir.pop() {
            return None;
        }
    }
}

/// The host's copy of the screen.
#[derive(Clone, Debug)]
pub struct View {
    doc: UiDoc,
    /// Where each placed surface is, by `(owner, id)`: the document holds the
    /// drawn ones, this the `footer` and `hidden` ones too (decision 0087).
    placements: BTreeMap<(String, String), Placement>,
    /// `[ui.toast] show = false`: notices are not drawn.
    no_toasts: bool,
}

fn id(s: &str) -> NodeId {
    NodeId::new(s)
}

/// The ops that turn `before` into `after` at `path`: an object is compared
/// field by field, all the way down, and anything else that differs (a list
/// too) is replaced whole.
fn changed(path: &str, before: &serde_json::Value, after: &serde_json::Value, ops: &mut Vec<UiOp>) {
    use serde_json::Value;
    if before == after {
        return;
    }
    let (Value::Object(old), Value::Object(new)) = (before, after) else {
        ops.push(UiOp::Replace {
            path: path.to_owned(),
            value: after.clone(),
        });
        return;
    };
    // A JSON Pointer token: `~` and `/` are written `~0` and `~1`.
    let at = |key: &str| format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
    for (key, value) in new {
        match old.get(key) {
            Some(was) => changed(&at(key), was, value, ops),
            None => ops.push(UiOp::Add {
                path: at(key),
                value: value.clone(),
            }),
        }
    }
    for key in old.keys().filter(|k| !new.contains_key(*k)) {
        ops.push(UiOp::Remove { path: at(key) });
    }
}

impl View {
    /// The screen a session opens on: the banner, an empty thread, the dock
    /// (empty until something asks), the input ready for a message, and the
    /// footer saying the agent is idle.
    #[must_use]
    pub fn new(banner: Banner, commands: Vec<CommandSpec>) -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert(
            id(ROOT),
            Node::new(NodeKind::layout(LayoutMode::Fullscreen)).with_children([
                id(BANNER),
                id(THREAD),
                id(OVERLAY),
                id(DOCK),
                id(INPUT),
                id(FOOTER),
            ]),
        );
        nodes.insert(
            id(BANNER),
            Node::new(NodeKind::Banner {
                name: banner.name,
                version: banner.version,
                logo: Some("orrery".to_owned()),
                workspace: banner.workspace,
                trusted: banner.trusted,
                model: banner.model.clone(),
                harness: banner.harness,
                branch: banner.branch,
                provider: banner
                    .model
                    .as_deref()
                    .and_then(|m| m.split_once(" · "))
                    .map(|(p, _)| p.to_owned()),
                state: None,
                error: None,
                session: banner.session,
            }),
        );
        nodes.insert(id(THREAD), Node::new(NodeKind::Thread {}));
        nodes.insert(id(OVERLAY), Node::new(NodeKind::Overlay {}));
        nodes.insert(id(DOCK), Node::new(NodeKind::dock()));
        nodes.insert(
            id(INPUT),
            Node::new(NodeKind::Input {
                placeholder: PROMPT_PLACEHOLDER.to_owned(),
                mode: InputMode::Prompt,
                commands,
                label: None,
                hint: None,
                multiline: false,
                keys: Vec::new(),
                staged: None,
            }),
        );
        nodes.insert(
            id(FOOTER),
            Node::new(NodeKind::Footer {
                mode: Some("default".to_owned()),
                tokens: None,
                micro_usd: None,
                model: banner
                    .model
                    .as_deref()
                    .map(|m| m.split_once(" · ").map_or(m, |(_, m)| m).to_owned()),
                model_error: false,
                context: None,
                slots: Vec::new(),
                tasks: None,
                agents: None,
                views: Vec::new(),
                view: None,
                view_states: std::collections::BTreeMap::new(),
                ext_status: Vec::new(),
            })
            .with_children([id(STATUS)]),
        );
        nodes.insert(
            id(STATUS),
            Node::new(NodeKind::Status {
                state: AgentState::Idle,
                title: "ready".to_owned(),
                detail: None,
                since_ms: 0,
                tokens_in: None,
                tokens_out: None,
            }),
        );
        Self {
            doc: UiDoc {
                root: id(ROOT),
                nodes,
                turns: BTreeMap::new(),
                placed: BTreeMap::new(),
                components: BTreeMap::new(),
            },
            placements: BTreeMap::new(),
            no_toasts: false,
        }
    }

    /// The document as it stands: what a snapshot sends.
    #[must_use]
    pub fn doc(&self) -> &UiDoc {
        &self.doc
    }

    /// Swap one node's kind, keeping its children. Nothing if unchanged.
    fn set(&mut self, node: &str, kind: NodeKind) -> Vec<UiOp> {
        let key = id(node);
        let children = self
            .doc
            .nodes
            .get(&key)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        let next = Node::new(kind).with_children(children);
        if self.doc.nodes.get(&key) == Some(&next) {
            return Vec::new();
        }
        let value = serde_json::to_value(&next).unwrap_or(serde_json::Value::Null);
        self.doc.nodes.insert(key.clone(), next);
        vec![UiOp::Replace {
            path: node_path(&key),
            value,
        }]
    }

    /// The node's kind, to change one field of it.
    fn kind(&self, node: &str) -> Option<NodeKind> {
        self.doc.nodes.get(&id(node)).map(|n| n.kind.clone())
    }

    /// What the agent is doing now. `since_ms` is the hub's clock, so a client
    /// counts the seconds itself.
    pub fn status(
        &mut self,
        state: AgentState,
        title: &str,
        detail: Option<&str>,
        since_ms: u64,
    ) -> Vec<UiOp> {
        // The same state again is not a new state: keep when it began, and
        // the turn's tokens so far.
        let (since_ms, tokens_in, tokens_out) = match self.kind(STATUS) {
            Some(NodeKind::Status {
                state: was,
                title: said,
                since_ms: began,
                tokens_in,
                tokens_out,
                ..
            }) if was == state && said == title => (began, tokens_in, tokens_out),
            Some(NodeKind::Status {
                tokens_in,
                tokens_out,
                ..
            }) if state != AgentState::Idle => (since_ms, tokens_in, tokens_out),
            _ => (since_ms, None, None),
        };
        self.set(
            STATUS,
            NodeKind::Status {
                state,
                title: title.to_owned(),
                detail: detail.map(str::to_owned),
                since_ms,
                tokens_in,
                tokens_out,
            },
        )
    }

    /// The model the banner names, and its provider (decision 0007): named
    /// `provider · model`, the banner shows them apart.
    pub fn model(&mut self, model: Option<String>) -> Vec<UiOp> {
        let (provider, bare) = match model.as_deref().and_then(|m| m.split_once(" · ")) {
            Some((p, m)) => (Some(p.to_owned()), Some(m.to_owned())),
            None => (None, model.clone()),
        };
        let mut ops = match self.kind(BANNER) {
            Some(NodeKind::Banner {
                name,
                version,
                logo,
                workspace,
                trusted,
                harness,
                branch,
                state,
                error,
                session,
                ..
            }) => self.set(
                BANNER,
                NodeKind::Banner {
                    name,
                    version,
                    logo,
                    workspace,
                    trusted,
                    model,
                    harness,
                    branch,
                    provider,
                    state,
                    error,
                    session,
                },
            ),
            _ => Vec::new(),
        };
        ops.extend(self.footer_with(|f| f.model = bare));
        ops
    }

    /// The session turns go to changed (`/new`): the exit summary names the
    /// new one (decision 0019).
    pub fn session(&mut self, session: String) -> Vec<UiOp> {
        match self.kind(BANNER) {
            Some(NodeKind::Banner {
                session: Some(now), ..
            }) if now == session => Vec::new(),
            Some(NodeKind::Banner { .. }) => {
                if let Some(Node {
                    kind: NodeKind::Banner { session: s, .. },
                    ..
                }) = self.doc.nodes.get_mut(&id(BANNER))
                {
                    *s = Some(session.clone());
                }
                vec![UiOp::Add {
                    path: orrery_proto::ui::field_path(&id(BANNER), "session"),
                    value: serde_json::Value::String(session),
                }]
            }
            _ => Vec::new(),
        }
    }

    /// Change the footer's facts.
    pub fn footer_with(&mut self, edit: impl FnOnce(&mut FooterFacts)) -> Vec<UiOp> {
        let Some(NodeKind::Footer {
            mode,
            tokens,
            micro_usd,
            model,
            model_error,
            context,
            slots,
            tasks,
            agents,
            views,
            view,
            view_states,
            ext_status,
        }) = self.kind(FOOTER)
        else {
            return Vec::new();
        };
        let mut f = FooterFacts {
            mode,
            tokens,
            micro_usd,
            model,
            model_error,
            context,
            slots,
            tasks,
            agents,
            views,
            view,
            view_states,
            ext_status,
        };
        edit(&mut f);
        self.set(
            FOOTER,
            NodeKind::Footer {
                mode: f.mode,
                tokens: f.tokens,
                micro_usd: f.micro_usd,
                model: f.model,
                model_error: f.model_error,
                context: f.context,
                slots: f.slots,
                tasks: f.tasks,
                agents: f.agents,
                views: f.views,
                view: f.view,
                view_states: f.view_states,
                ext_status: f.ext_status,
            },
        )
    }

    /// Set (`Some`) or clear one extension's status segment (decision 0083
    /// §3): latest text only, in the order segments were first set.
    pub fn ext_status(&mut self, ext: &str, key: &str, text: Option<&str>) -> Vec<UiOp> {
        self.footer_with(|f| {
            let at = f
                .ext_status
                .iter()
                .position(|s| s.ext == ext && s.key == key);
            match (at, text) {
                (Some(at), Some(text)) => text.clone_into(&mut f.ext_status[at].text),
                (None, Some(text)) => f.ext_status.push(orrery_proto::ui::ExtStatus {
                    ext: ext.to_owned(),
                    key: key.to_owned(),
                    text: text.to_owned(),
                }),
                (Some(at), None) => {
                    f.ext_status.remove(at);
                }
                (None, None) => {}
            }
        })
    }

    /// The host's notice an extension asked for (decision 0083 §2): newest
    /// first in the `toast` element under [`orrery_proto::ui::NOTICES`], a
    /// child of the root while any is left.
    pub fn notify(&mut self, notice: orrery_proto::ui::Notice) -> Vec<UiOp> {
        if self.no_toasts {
            return Vec::new();
        }
        let mut notices = self.notices();
        notices.toasts.insert(0, notice);
        // shortcut: the newest few are kept, older ones dropped unseen; expiry is the client's.
        notices.toasts.truncate(MAX_NOTICES);
        self.put_notices(notices)
    }

    /// A person dismissed a notice: `false` when there was none by that id.
    pub fn dismiss(&mut self, notice: &str) -> (bool, Vec<UiOp>) {
        let mut notices = self.notices();
        let before = notices.toasts.len();
        notices.toasts.retain(|n| n.id != notice);
        if notices.toasts.len() == before {
            return (false, Vec::new());
        }
        (true, self.put_notices(notices))
    }

    fn notices(&self) -> orrery_proto::ui::Notices {
        match self.kind(orrery_proto::ui::NOTICES) {
            Some(NodeKind::Element { props, .. }) => {
                serde_json::from_value(props).unwrap_or_default()
            }
            _ => orrery_proto::ui::Notices::default(),
        }
    }

    fn put_notices(&mut self, notices: orrery_proto::ui::Notices) -> Vec<UiOp> {
        if notices.toasts.is_empty() {
            return self.take(ROOT, orrery_proto::ui::NOTICES);
        }
        let node = Node::new(NodeKind::Element {
            el: "toast".to_owned(),
            props: serde_json::to_value(&notices).unwrap_or_default(),
        });
        self.put(ROOT, orrery_proto::ui::NOTICES, node)
    }

    /// The keys bound to commands (decision 0083 §4), on the input.
    pub fn keys(&mut self, keys: Vec<orrery_proto::ui::KeyBinding>) -> Vec<UiOp> {
        match self.kind(INPUT) {
            Some(NodeKind::Input {
                placeholder,
                mode,
                commands,
                label,
                hint,
                multiline,
                staged,
                ..
            }) => self.set(
                INPUT,
                NodeKind::Input {
                    placeholder,
                    mode,
                    commands,
                    label,
                    hint,
                    multiline,
                    keys,
                    staged,
                },
            ),
            _ => Vec::new(),
        }
    }

    /// Whether the answer being typed may span lines (an extension's
    /// multiline `text` ask); back to one line with the next prompt.
    pub fn multiline(&mut self, on: bool) -> Vec<UiOp> {
        match self.kind(INPUT) {
            Some(NodeKind::Input {
                placeholder,
                mode,
                commands,
                label,
                hint,
                keys,
                staged,
                ..
            }) => self.set(
                INPUT,
                NodeKind::Input {
                    placeholder,
                    mode,
                    commands,
                    label,
                    hint,
                    multiline: on,
                    keys,
                    staged,
                },
            ),
            _ => Vec::new(),
        }
    }

    /// How full the context is, in the footer. `used` is the newest prompt's
    /// size, `None` to keep the last one; `limit` the model's window, `None`
    /// when unknown — then there is no meter at all rather than a guessed one.
    pub fn context(&mut self, used: Option<u64>, limit: Option<u64>) -> Vec<UiOp> {
        self.footer_with(|f| {
            let used = used.or(f.context.map(|c| c.used));
            f.context = match (used, limit.filter(|l| *l > 0)) {
                (Some(used), Some(limit)) => Some(orrery_proto::ContextUse { used, limit }),
                _ => None,
            };
        })
    }

    /// A turn ended: what it took, on its outcome line, and the session's
    /// running totals in the footer.
    pub fn settled(
        &mut self,
        turn: &str,
        ms: u64,
        tools: u32,
        tokens: u64,
        micro_usd: Option<u64>,
    ) -> Vec<UiOp> {
        let mut meta = self.doc.turns.get(turn).cloned().unwrap_or_default();
        meta.ms = Some(ms);
        meta.tools = Some(tools);
        meta.tokens = Some(tokens);
        meta.micro_usd = micro_usd;
        let mut ops = self.put_turn(turn, meta);
        ops.extend(self.footer_with(|f| {
            f.tokens = Some(f.tokens.unwrap_or(0).saturating_add(tokens));
            if let Some(c) = micro_usd {
                f.micro_usd = Some(f.micro_usd.unwrap_or(0).saturating_add(c));
            }
        }));
        ops
    }

    /// Swap a node that is already on screen for `value`: an op for each
    /// field that differs, and none when nothing does. `None` when the node
    /// is not there yet.
    ///
    /// A panel drawn every second is the reason: sent whole, a list of
    /// twenty rows went out again for a clock that moved.
    fn swap(&mut self, key: &NodeId, value: &Node) -> Option<Vec<UiOp>> {
        let old = self.doc.nodes.get(key)?;
        let mut ops = Vec::new();
        if old != value {
            match (&old.kind, &value.kind) {
                // Only props differ: diffed in place, not via two whole-node copies (fields all named).
                (
                    NodeKind::Element { el: a, props: was },
                    NodeKind::Element { el: b, props: now },
                ) if a == b && old.children == value.children => {
                    changed(&format!("{}/props", node_path(key)), was, now, &mut ops);
                }
                _ => {
                    let before = serde_json::to_value(old).unwrap_or(serde_json::Value::Null);
                    let after = serde_json::to_value(value).unwrap_or(serde_json::Value::Null);
                    changed(&node_path(key), &before, &after, &mut ops);
                }
            }
            self.doc.nodes.insert(key.clone(), value.clone());
        }
        Some(ops)
    }

    /// Put an element in a region (the overlay, the dock), after what is
    /// there; an element already there is changed in place, field by field,
    /// and one that is the same again is not a frame.
    pub fn put(&mut self, region: &str, node: &str, value: Node) -> Vec<UiOp> {
        let key = id(node);
        if let Some(ops) = self.swap(&key, &value) {
            return ops;
        }
        let json = serde_json::to_value(&value).unwrap_or(serde_json::Value::Null);
        self.doc.nodes.insert(key.clone(), value);
        let mut ops = vec![UiOp::Add {
            path: node_path(&key),
            value: json,
        }];
        let Some(parent) = self.doc.nodes.get_mut(&id(region)) else {
            return ops;
        };
        ops.push(if parent.children.is_empty() {
            UiOp::Add {
                path: format!("{}/children", node_path(&id(region))),
                value: serde_json::json!([node]),
            }
        } else {
            UiOp::Add {
                path: format!("{}/children/-", node_path(&id(region))),
                value: serde_json::json!(node),
            }
        });
        parent.children.push(key);
        ops
    }

    /// Take an element out of a region.
    pub fn take(&mut self, region: &str, node: &str) -> Vec<UiOp> {
        let key = id(node);
        if self.doc.nodes.remove(&key).is_none() {
            return Vec::new();
        }
        let mut ops = Vec::new();
        if let Some(parent) = self.doc.nodes.get_mut(&id(region))
            && let Some(at) = parent.children.iter().position(|c| c == &key)
        {
            parent.children.remove(at);
            ops.push(UiOp::Remove {
                path: format!("{}/children/{at}", node_path(&id(region))),
            });
        }
        ops.push(UiOp::Remove {
            path: node_path(&key),
        });
        ops
    }

    /// What the input box is for, and what it says while empty. No label and
    /// no hint: see [`View::input_labelled`].
    pub fn input(&mut self, mode: InputMode, placeholder: &str) -> Vec<UiOp> {
        self.input_labelled(mode, placeholder, None, None)
    }

    /// The same, saying what is being typed — `label`, drawn in the box
    /// before the value — and what to do — `hint`, a line under the box
    /// (decision 0004).
    pub fn input_labelled(
        &mut self,
        mode: InputMode,
        placeholder: &str,
        label: Option<&str>,
        hint: Option<&str>,
    ) -> Vec<UiOp> {
        match self.kind(INPUT) {
            Some(NodeKind::Input {
                commands,
                keys,
                staged,
                ..
            }) => self.set(
                INPUT,
                NodeKind::Input {
                    placeholder: placeholder.to_owned(),
                    mode,
                    commands,
                    label: label.map(str::to_owned),
                    hint: hint.map(str::to_owned),
                    multiline: false,
                    keys,
                    staged,
                },
            ),
            _ => Vec::new(),
        }
    }

    /// `prompt.stage` (decision 0124 §7): `text` goes in the box, once, as
    /// `by`'s; the person sends it. Everything else about the input is kept.
    pub fn stage(&mut self, by: &str, text: &str) -> Vec<UiOp> {
        let Some(NodeKind::Input {
            placeholder,
            mode,
            commands,
            label,
            hint,
            multiline,
            keys,
            staged,
        }) = self.kind(INPUT)
        else {
            return Vec::new();
        };
        let seq = staged.map_or(1, |s| s.seq + 1);
        self.set(
            INPUT,
            NodeKind::Input {
                placeholder,
                mode,
                commands,
                label,
                hint,
                multiline,
                keys,
                staged: Some(orrery_proto::ui::Staged {
                    text: text.to_owned(),
                    by: by.to_owned(),
                    seq,
                }),
            },
        )
    }

    /// The commands the input offers, everything else about it kept.
    pub fn commands(&mut self, commands: Vec<CommandSpec>) -> Vec<UiOp> {
        match self.kind(INPUT) {
            Some(NodeKind::Input {
                placeholder,
                mode,
                label,
                hint,
                multiline,
                keys,
                staged,
                ..
            }) => self.set(
                INPUT,
                NodeKind::Input {
                    placeholder,
                    mode,
                    commands,
                    label,
                    hint,
                    multiline,
                    keys,
                    staged,
                },
            ),
            _ => Vec::new(),
        }
    }

    /// Put a node in the thread, after what is there: the node, then its id
    /// among the thread's children. A node already there is changed in place,
    /// as [`View::put`] does.
    pub fn notice(&mut self, node: &str, value: Node) -> Vec<UiOp> {
        let key = id(node);
        if let Some(ops) = self.swap(&key, &value) {
            return ops;
        }
        let json = serde_json::to_value(&value).unwrap_or(serde_json::Value::Null);
        self.doc.nodes.insert(key.clone(), value);
        let mut ops = vec![UiOp::Add {
            path: node_path(&key),
            value: json,
        }];
        let thread = self
            .doc
            .nodes
            .get_mut(&id(THREAD))
            .expect("every screen has a thread");
        // An empty child list is not on the wire at all, so the first child
        // brings the list with it.
        ops.push(if thread.children.is_empty() {
            UiOp::Add {
                path: format!("{}/children", node_path(&id(THREAD))),
                value: serde_json::json!([node]),
            }
        } else {
            UiOp::Add {
                path: format!("{}/children/-", node_path(&id(THREAD))),
                value: serde_json::json!(node),
            }
        });
        thread.children.push(key);
        ops
    }

    /// Take a notice out of the thread: out of the children, then the node.
    pub fn drop_notice(&mut self, node: &str) -> Vec<UiOp> {
        let key = id(node);
        if self.doc.nodes.remove(&key).is_none() {
            return Vec::new();
        }
        let thread = self
            .doc
            .nodes
            .get_mut(&id(THREAD))
            .expect("every screen has a thread");
        let mut ops = Vec::new();
        if let Some(at) = thread.children.iter().position(|c| c == &key) {
            thread.children.remove(at);
            // The last one takes the list with it: the host's copy omits an empty `children`.
            let path = if thread.children.is_empty() {
                format!("{}/children", node_path(&id(THREAD)))
            } else {
                format!("{}/children/{at}", node_path(&id(THREAD)))
            };
            ops.push(UiOp::Remove { path });
        }
        ops.push(UiOp::Remove {
            path: node_path(&key),
        });
        ops
    }

    /// Back to taking a message: no label, no hint.
    pub fn input_prompt(&mut self) -> Vec<UiOp> {
        self.input(InputMode::Prompt, PROMPT_PLACEHOLDER)
    }

    /// The line a turn was started by, echoed above it.
    pub fn echo(&mut self, turn: &str, line: &str) -> Vec<UiOp> {
        let mut meta = self.doc.turns.get(turn).cloned().unwrap_or_default();
        meta.echo = Some(line.to_owned());
        self.put_turn(turn, meta)
    }

    /// Mark a run as one that input joins (decision 0008).
    pub fn steerable(&mut self, turn: &str) -> Vec<UiOp> {
        let mut meta = self.doc.turns.get(turn).cloned().unwrap_or_default();
        meta.steerable = true;
        self.put_turn(turn, meta)
    }

    fn put_turn(&mut self, turn: &str, meta: TurnMeta) -> Vec<UiOp> {
        if self.doc.turns.get(turn) == Some(&meta) {
            return Vec::new();
        }
        let first = self.doc.turns.is_empty();
        self.doc.turns.insert(turn.to_owned(), meta.clone());
        let meta = serde_json::to_value(&meta).unwrap_or(serde_json::Value::Null);
        // An empty `turns` is not on the wire at all, so the first one brings
        // the map with it.
        if first {
            vec![UiOp::Add {
                path: "/turns".to_owned(),
                value: serde_json::json!({ turn: meta }),
            }]
        } else {
            vec![UiOp::Add {
                path: format!("/turns/{}", orrery_proto::ui::escape(turn)),
                value: meta,
            }]
        }
    }
}

/// Placed surfaces (decisions 0087 to 0089): beside the thread, above the
/// input, in the footer, in the thread, or nowhere. They belong to the
/// session, not a turn: nothing here is sealed, and the thread's own
/// children (and so its scroll) move only for `inline`.
impl View {
    /// Place `surface`, or replace the one `placed.owner` placed under
    /// `placed.id`: in place when the placement is the same, at the end of
    /// the new placement's stack when it moved.
    pub fn place(&mut self, placed: Placed, surface: Surface) -> Vec<UiOp> {
        let key = (placed.owner.clone(), placed.id.clone());
        let mut ops = Vec::new();
        if self
            .placements
            .get(&key)
            .is_some_and(|was| *was != placed.placement)
        {
            ops.extend(self.unplace(&placed.owner, &placed.id));
        }
        let node = placed_node(&placed.owner, &placed.id);
        let placement = placed.placement;
        match placement {
            Placement::Hidden => {}
            Placement::Footer => {
                let text = orrery_proto::surface::text_form(&surface);
                let line = text.lines().next().unwrap_or_default().to_owned();
                let line = if placed.state == PlacedState::Stopped {
                    format!("{line}{STOPPED_MARK}")
                } else {
                    line
                };
                ops.extend(self.ext_status(segment_owner(&placed.owner), &placed.id, Some(&line)));
            }
            Placement::Inline => {
                let value = Node::new(node_kind(surface));
                // A component's data changing leaves its node as it was.
                if self.doc.nodes.get(&id(&node)) != Some(&value) {
                    ops.extend(self.notice(&node, value));
                }
                ops.extend(self.put_placed(&node, Some(placed)));
            }
            _ => {
                let key = id(&node);
                let value = Node::new(node_kind(surface));
                let fresh = !self.doc.nodes.contains_key(&key);
                if self.doc.nodes.get(&key) != Some(&value) {
                    let json = serde_json::to_value(&value).unwrap_or(serde_json::Value::Null);
                    self.doc.nodes.insert(key.clone(), value);
                    ops.push(UiOp::Add {
                        path: node_path(&key),
                        value: json,
                    });
                }
                ops.extend(self.put_placed(&node, Some(placed)));
                if fresh {
                    let container = container_of(placement);
                    if let Some(n) = self.doc.nodes.get_mut(&id(container)) {
                        match (&mut n.kind, placement) {
                            (NodeKind::Layout { left, .. }, Placement::PaneLeft) => left.push(key),
                            (NodeKind::Layout { right, .. }, Placement::PaneRight) => {
                                right.push(key)
                            }
                            (NodeKind::Dock { band }, Placement::Band) => band.push(key),
                            _ => {}
                        }
                    }
                    ops.extend(self.reput(container));
                }
            }
        }
        self.placements.insert(key, placement);
        ops
    }

    /// A structure at `/ui/components/<name>` (decision 0092 §4), sent once:
    /// nothing when the client has it already.
    pub fn structure(&mut self, name: &str, structure: &serde_json::Value) -> Vec<UiOp> {
        if self.doc.components.get(name) == Some(structure) {
            return Vec::new();
        }
        // An empty `components` is not on the wire, so the first brings the map.
        let first = self.doc.components.is_empty();
        self.doc
            .components
            .insert(name.to_owned(), structure.clone());
        vec![if first {
            UiOp::Add {
                path: "/components".to_owned(),
                value: serde_json::json!({ name: structure }),
            }
        } else {
            UiOp::Add {
                path: format!("/components/{}", orrery_proto::ui::escape(name)),
                value: structure.clone(),
            }
        }]
    }

    /// Take away what `owner` placed under `placed_id`; nothing when it
    /// placed nothing there.
    pub fn unplace(&mut self, owner: &str, placed_id: &str) -> Vec<UiOp> {
        let Some(placement) = self
            .placements
            .remove(&(owner.to_owned(), placed_id.to_owned()))
        else {
            return Vec::new();
        };
        let node = placed_node(owner, placed_id);
        match placement {
            Placement::Hidden => Vec::new(),
            Placement::Footer => self.ext_status(segment_owner(owner), placed_id, None),
            Placement::Inline => {
                let mut ops = self.put_placed(&node, None);
                ops.extend(self.drop_notice(&node));
                ops
            }
            _ => {
                let key = id(&node);
                let container = container_of(placement);
                if let Some(n) = self.doc.nodes.get_mut(&id(container)) {
                    match &mut n.kind {
                        NodeKind::Layout { left, right, .. } => {
                            left.retain(|c| c != &key);
                            right.retain(|c| c != &key);
                        }
                        NodeKind::Dock { band } => band.retain(|c| c != &key),
                        _ => {}
                    }
                }
                let mut ops = self.reput(container);
                ops.extend(self.put_placed(&node, None));
                if self.doc.nodes.remove(&key).is_some() {
                    ops.push(UiOp::Remove {
                        path: node_path(&key),
                    });
                }
                ops
            }
        }
    }

    /// An extension crashed (`Stopped`) or came back (`Live`): every
    /// surface it placed and every status segment it set says so
    /// (decision 0089 §2).
    pub fn set_state_for_ext(&mut self, ext: &str, state: PlacedState) -> Vec<UiOp> {
        let owner = format!("ext:{ext}");
        let nodes: Vec<String> = self
            .doc
            .placed
            .iter()
            .filter(|(_, p)| p.owner == owner && p.state != state)
            .map(|(k, _)| k.as_str().to_owned())
            .collect();
        let mut ops = Vec::new();
        for node in nodes {
            if let Some(mut placed) = self.doc.placed.get(&id(&node)).cloned() {
                placed.state = state;
                ops.extend(self.put_placed(&node, Some(placed)));
            }
        }
        ops.extend(self.footer_with(|f| {
            for s in f.ext_status.iter_mut().filter(|s| s.ext == ext) {
                let bare = s
                    .text
                    .strip_suffix(STOPPED_MARK)
                    .unwrap_or(&s.text)
                    .to_owned();
                s.text = if state == PlacedState::Stopped {
                    format!("{bare}{STOPPED_MARK}")
                } else {
                    bare
                };
            }
        }));
        ops
    }

    /// An extension was unloaded or uninstalled: what it placed and its
    /// status segments go (decision 0089 §2). Returns the ids it had placed,
    /// for the `ui.unplaced` frames, and the ops.
    pub fn remove_ext(&mut self, ext: &str) -> (Vec<String>, Vec<UiOp>) {
        let owner = format!("ext:{ext}");
        let ids: Vec<String> = self
            .placements
            .keys()
            .filter(|(o, _)| *o == owner)
            .map(|(_, i)| i.clone())
            .collect();
        let mut ops = Vec::new();
        for i in &ids {
            ops.extend(self.unplace(&owner, i));
        }
        ops.extend(self.footer_with(|f| f.ext_status.retain(|s| s.ext != ext)));
        (ids, ops)
    }

    /// `[ui.<element>] show = false` (decision 0087 §5): the element leaves
    /// the screen. Its node stays in the document, so the host's later
    /// changes to it still apply; it is no one's child.
    pub fn hide_chrome(&mut self, hidden: &[String]) -> Vec<UiOp> {
        let mut ops = Vec::new();
        for element in hidden {
            let (parent, node) = match element.as_str() {
                "banner" => (ROOT, BANNER),
                "thread" => (ROOT, THREAD),
                "dock" => (ROOT, DOCK),
                "footer" => (ROOT, FOOTER),
                "status" => (FOOTER, STATUS),
                "toast" => {
                    self.no_toasts = true;
                    ops.extend(self.take(ROOT, orrery_proto::ui::NOTICES));
                    continue;
                }
                // shortcut: the other Tier 1 elements are drawn inside a turn or a flow,
                // not as nodes of this document; hiding them waits on the clients (plan 41 W3).
                _ => continue,
            };
            let gone = self.doc.nodes.get_mut(&id(parent)).is_some_and(|n| {
                let before = n.children.len();
                n.children.retain(|c| c.as_str() != node);
                before != n.children.len()
            });
            if gone {
                ops.extend(self.reput(parent));
            }
        }
        ops
    }

    /// The whole node again, as it stands: one op.
    fn reput(&self, node: &str) -> Vec<UiOp> {
        let key = id(node);
        self.doc.nodes.get(&key).map_or_else(Vec::new, |n| {
            vec![UiOp::Replace {
                path: node_path(&key),
                value: serde_json::to_value(n).unwrap_or(serde_json::Value::Null),
            }]
        })
    }

    /// Set (`Some`) or drop the `placed` entry for a node.
    fn put_placed(&mut self, node: &str, placed: Option<Placed>) -> Vec<UiOp> {
        let key = id(node);
        let path = format!("/placed/{}", orrery_proto::ui::escape(node));
        match placed {
            Some(placed) => {
                if self.doc.placed.get(&key) == Some(&placed) {
                    return Vec::new();
                }
                let first = self.doc.placed.is_empty();
                let value = serde_json::to_value(&placed).unwrap_or(serde_json::Value::Null);
                self.doc.placed.insert(key, placed);
                // An empty `placed` is not on the wire, so the first brings the map.
                vec![if first {
                    UiOp::Add {
                        path: "/placed".to_owned(),
                        value: serde_json::json!({ node: value }),
                    }
                } else {
                    UiOp::Add { path, value }
                }]
            }
            None => {
                if self.doc.placed.remove(&key).is_none() {
                    return Vec::new();
                }
                vec![UiOp::Remove {
                    path: if self.doc.placed.is_empty() {
                        "/placed".to_owned()
                    } else {
                        path
                    },
                }]
            }
        }
    }
}

/// The node a placed surface becomes: a component's (decision 0092 §4)
/// names its structure and its data; any other surface is drawn as itself.
fn node_kind(surface: Surface) -> NodeKind {
    if let orrery_proto::SurfaceKind::Custom { kind, payload, .. } = &surface.kind
        && kind == orrery_proto::ui::COMPONENT_KIND
        && let (Some(component), Some(data)) = (
            payload.get("component").and_then(serde_json::Value::as_str),
            payload.get("data").and_then(serde_json::Value::as_str),
        )
    {
        return NodeKind::Component {
            component: component.to_owned(),
            data: data.to_owned(),
        };
    }
    NodeKind::Surface { surface }
}

/// The node a pane or band placement hangs under.
fn container_of(placement: Placement) -> &'static str {
    if placement == Placement::Band {
        DOCK
    } else {
        ROOT
    }
}

/// What a `link` may open (decision 0094 §3): an `http(s)` URL as written,
/// or a path inside `workspace` that exists, made absolute. Anything else
/// (`file:`, `javascript:`, an absolute path, `..`, a link out of the
/// workspace) is refused, saying what a link may name.
pub(crate) fn link_target(
    target: &str,
    workspace: &std::path::Path,
) -> Result<std::ffi::OsString, String> {
    let refuse = |why: &str| {
        Err(format!(
            "The link to `{target}` was not opened: {why}. A link opens an http(s) URL or a path inside the workspace; fix the component's `href`"
        ))
    };
    if target.is_empty() || target.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return refuse("it is empty or holds spaces or control characters");
    }
    let lower = target.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        return if rest.is_empty() {
            refuse("it names no host")
        } else {
            Ok(target.into())
        };
    }
    let relative = std::path::Path::new(target);
    if target.contains(':')
        || !relative.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
    {
        return refuse(
            "it is neither an http(s) URL nor a path inside the workspace (no scheme, no absolute path, no `..`)",
        );
    }
    let path = std::path::absolute(workspace.join(relative))
        .map_err(|e| format!("The link to `{target}` was not opened: {e}"))?;
    // A link inside the workspace may still point out of it.
    match (path.canonicalize(), workspace.canonicalize()) {
        (Ok(real), Ok(root)) if real.starts_with(&root) => Ok(path.into_os_string()),
        (Ok(_), Ok(_)) => refuse("it leads out of the workspace"),
        _ => refuse("nothing is there in the workspace"),
    }
}

/// Open `target` (checked by [`link_target`]) with the system's opener
/// ([`Desktop::OPENER`]), the target passed as one argument and never through
/// a shell. What it opened, or why not.
pub(crate) fn open_target(target: &str, workspace: &std::path::Path) -> Result<String, String> {
    use orrery_platform::{Desktop, Os};
    let checked = link_target(target, workspace)?;
    let opener = <Os as Desktop>::OPENER;
    let mut child = std::process::Command::new(opener)
        .arg(&checked)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("The link to `{target}` was not opened: `{opener}` did not start ({e}). Open it yourself"))?;
    // Reaped off the caller's path: the opener exits once it has handed over.
    std::thread::spawn(move || child.wait());
    Ok(checked.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_opens_only_http_urls_and_workspace_paths() {
        let root = std::env::temp_dir().join(format!("orrery-link-{}", std::process::id()));
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/a.md"), "a").unwrap();
        assert_eq!(
            link_target("https://example.com/pr/1", &root).unwrap(),
            "https://example.com/pr/1"
        );
        assert!(link_target("HTTP://example.com", &root).is_ok());
        assert!(
            link_target("docs/a.md", &root)
                .unwrap()
                .to_string_lossy()
                .ends_with("a.md")
        );
        for bad in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "../outside",
            "docs/../../outside",
            "/etc/passwd",
            r"C:\Windows",
            "https://",
            "https://a b",
            "docs/missing.md",
            "",
        ] {
            let why = link_target(bad, &root).unwrap_err();
            assert!(why.contains("fix the component's `href`"), "{bad}: {why}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    fn view() -> View {
        View::new(
            Banner {
                name: "Orrery".into(),
                version: "0.1.0".into(),
                workspace: "~/w".into(),
                trusted: true,
                model: None,
                harness: None,
                branch: None,
                session: None,
            },
            vec![CommandSpec {
                name: "/model".into(),
                args: String::new(),
                summary: "pick a model".into(),
            }],
        )
    }

    /// Apply ops the way a client does, to prove the host's copy and the
    /// client's agree.
    fn client_copy(view: &View, ops: &[UiOp], mut doc: serde_json::Value) -> serde_json::Value {
        for op in ops {
            let wire = match op {
                UiOp::Add { path, value } => orrery_agui::PatchOp::Add {
                    path: path.clone(),
                    value: value.clone(),
                },
                UiOp::Replace { path, value } => orrery_agui::PatchOp::Replace {
                    path: path.clone(),
                    value: value.clone(),
                },
                UiOp::Remove { path } => orrery_agui::PatchOp::Remove { path: path.clone() },
                _ => unreachable!(),
            };
            orrery_agui::apply_patch(&mut doc, &wire, op.path()).expect("applies");
        }
        assert_eq!(doc, serde_json::to_value(view.doc()).unwrap());
        doc
    }

    #[test]
    fn the_context_meter_needs_a_known_window_and_keeps_its_last_reading() {
        let mut v = view();
        let wire = serde_json::to_value(v.doc()).unwrap();
        let context = |v: &View| match &v.doc().nodes[&id(FOOTER)].kind {
            NodeKind::Footer { context, .. } => *context,
            _ => unreachable!(),
        };
        assert!(
            v.context(Some(812), None).is_empty(),
            "no window: no meter, nothing sent"
        );
        assert_eq!(context(&v), None);
        let ops = v.context(Some(50_000), Some(200_000));
        let wire = client_copy(&v, &ops, wire);
        assert_eq!(
            context(&v),
            Some(orrery_proto::ContextUse {
                used: 50_000,
                limit: 200_000
            })
        );
        // A turn with no pass keeps the reading; a new model's window moves it.
        let ops = v.context(None, Some(100_000));
        client_copy(&v, &ops, wire);
        assert_eq!(
            context(&v),
            Some(orrery_proto::ContextUse {
                used: 50_000,
                limit: 100_000
            })
        );
        // A model nothing lists drops the meter rather than keep a stale limit.
        v.context(Some(1), None);
        assert_eq!(context(&v), None);
    }

    #[test]
    fn the_branch_is_read_from_head_in_a_worktree_too() {
        // Not this checkout: CI checks a pull request out on a detached HEAD.
        let tmp = std::env::temp_dir().join(format!("orrery-git-{}", std::process::id()));
        let _ = std::fs::create_dir_all(tmp.join("real/.git"));
        std::fs::write(
            tmp.join("real/.git/HEAD"),
            "ref: refs/heads/fix/stripe-retry
",
        )
        .unwrap();
        let _ = std::fs::create_dir_all(tmp.join("wt"));
        std::fs::write(
            tmp.join("wt/.git"),
            format!("gitdir: {}", tmp.join("real/.git").display()),
        )
        .unwrap();
        assert_eq!(
            git_branch(&tmp.join("real")).as_deref(),
            Some("fix/stripe-retry")
        );
        assert_eq!(
            git_branch(&tmp.join("wt")).as_deref(),
            Some("fix/stripe-retry")
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_session_opens_on_the_whole_screen() {
        let v = view();
        v.doc().validate().expect("a well-formed screen");
        let json = serde_json::to_value(v.doc()).unwrap();
        assert_eq!(
            json["nodes"]["root"]["children"],
            serde_json::json!(["banner", "thread", "overlay", "dock", "input", "footer"]),
            "the overlay covers the thread's foot, the dock sits between it and the input (decisions 0004, 0007)"
        );
        assert_eq!(json["nodes"]["dock"]["type"], "dock");
        assert_eq!(json["nodes"]["status"]["state"], "idle");
        assert_eq!(json["nodes"]["input"]["commands"][0]["name"], "/model");
    }

    #[test]
    fn a_change_is_one_op_and_no_change_is_none() {
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let ops = v.status(
            AgentState::Thinking,
            "thinking",
            Some("esc to interrupt"),
            10,
        );
        assert_eq!(ops.len(), 1);
        let base = client_copy(&v, &ops, base);
        assert!(
            v.status(
                AgentState::Thinking,
                "thinking",
                Some("esc to interrupt"),
                99
            )
            .is_empty(),
            "the same state again is not a frame"
        );
        let ops = v.model(Some("localco · small-1".into()));
        let base = client_copy(&v, &ops, base);
        let ops = v.input_labelled(
            InputMode::Secret,
            "paste the key",
            Some("Example API key"),
            Some("paste the key · enter to save · esc cancel"),
        );
        assert_eq!(ops.len(), 1);
        let base = client_copy(&v, &ops, base);
        let Some(NodeKind::Input { label, hint, .. }) = v.kind(INPUT) else {
            panic!("an input");
        };
        assert_eq!(label.as_deref(), Some("Example API key"));
        assert!(hint.is_some());
        let ops = v.input_prompt();
        let base = client_copy(&v, &ops, base);
        assert!(
            matches!(
                v.kind(INPUT),
                Some(NodeKind::Input {
                    label: None,
                    hint: None,
                    ..
                })
            ),
            "back to a message, the label and hint go"
        );
        let mut ops = v.echo("run-1", "hello");
        ops.extend(v.echo("run-2", "again"));
        client_copy(&v, &ops, base);
    }

    /// `/extensions` and `/ps` redraw every second: the same panel again is
    /// not a frame, and a moved clock sends the clock, not the list.
    #[test]
    fn an_element_put_again_sends_only_what_changed() {
        let panel = |up: &str, rows: &[&str]| {
            Node::new(NodeKind::Element {
                el: "extensions".into(),
                props: serde_json::json!({
                    "rows": rows,
                    "totals": { "up": up, "a/b": 1 },
                    "detail": null,
                }),
            })
        };
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let rows = ["builtin", "fixture", "ratatui"];
        let ops = v.put(OVERLAY, "extensions", panel("1s", &rows));
        let base = client_copy(&v, &ops, base);

        assert!(
            v.put(OVERLAY, "extensions", panel("1s", &rows)).is_empty(),
            "the same panel again is not a frame"
        );

        let ops = v.put(OVERLAY, "extensions", panel("2s", &rows));
        assert_eq!(ops.len(), 1, "{ops:?}");
        assert!(
            matches!(&ops[0], UiOp::Replace { path, value }
                if path.ends_with("/props/totals/up") && value == "2s"),
            "{ops:?}"
        );
        let base = client_copy(&v, &ops, base);

        // A field that comes, one that goes, and a list that changed: the
        // client's copy still matches the host's.
        let reshaped = Node::new(NodeKind::Element {
            el: "extensions".into(),
            props: serde_json::json!({
                "rows": ["builtin"],
                "totals": { "up": "2s" },
                "batch": { "done": 1 },
            }),
        });
        let ops = v.put(OVERLAY, "extensions", reshaped);
        let base = client_copy(&v, &ops, base);

        // The same holds for a notice in the thread.
        let ops = v.notice("n1", panel("1s", &rows));
        let base = client_copy(&v, &ops, base);
        assert!(v.notice("n1", panel("1s", &rows)).is_empty());
        let ops = v.notice("n1", panel("3s", &rows));
        assert_eq!(ops.len(), 1, "{ops:?}");
        client_copy(&v, &ops, base);
    }

    /// Props diffed in place and a node that changed kind both leave the
    /// client's copy equal to the host's.
    #[test]
    fn an_element_that_changes_el_or_props_stays_in_step() {
        let el = |el: &str, n: u64| {
            Node::new(NodeKind::Element {
                el: el.into(),
                props: serde_json::json!({
                    "thread": [{ "n": n }, { "n": 0 }],
                    "head": { "n": n },
                }),
            })
        };
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let ops = v.put(OVERLAY, "agentview", el("agentview", 1));
        let base = client_copy(&v, &ops, base);
        let ops = v.put(OVERLAY, "agentview", el("agentview", 2));
        assert!(
            ops.iter().all(|op| op.path().contains("/props/")),
            "{ops:?}"
        );
        let base = client_copy(&v, &ops, base);
        let ops = v.put(OVERLAY, "agentview", el("other", 2));
        assert_eq!(ops.len(), 1, "only `el` changed: {ops:?}");
        client_copy(&v, &ops, base);
    }

    #[test]
    fn a_notice_goes_into_the_thread_and_out_again() {
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let pick = Node::new(NodeKind::List {
            items: Vec::new(),
            selected: None,
            action: Some(orrery_proto::ActionId::new("select")),
        });
        let ops = v.notice("pick", pick.clone());
        let base = client_copy(&v, &ops, base);
        let ops = v.notice("pick-2", pick);
        let base = client_copy(&v, &ops, base);
        assert_eq!(
            v.doc().nodes[&id(THREAD)].children,
            [id("pick"), id("pick-2")]
        );
        v.doc().validate().expect("still a tree");
        let ops = v.drop_notice("pick");
        client_copy(&v, &ops, base);
        assert_eq!(v.doc().nodes[&id(THREAD)].children, [id("pick-2")]);
        assert!(v.drop_notice("pick").is_empty(), "gone is gone");
    }

    #[test]
    fn a_state_keeps_when_it_began_until_it_changes() {
        let mut v = view();
        v.status(AgentState::Executing, "running  shell", None, 100);
        v.status(AgentState::Executing, "running  shell", Some("dir"), 900);
        let Some(NodeKind::Status { since_ms, .. }) = v.kind(STATUS) else {
            panic!("a status");
        };
        assert_eq!(since_ms, 100, "the same state, re-said, still began at 100");
        v.status(AgentState::Thinking, "thinking", None, 1000);
        let Some(NodeKind::Status { since_ms, .. }) = v.kind(STATUS) else {
            panic!("a status");
        };
        assert_eq!(since_ms, 1000);
    }

    /// Decision 0083 §2–4: notices, status segments and keys travel as ops
    /// a client applies to the same document.
    #[test]
    fn notices_status_and_keys_are_ops_a_client_applies() {
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let notice = |id: &str| orrery_proto::ui::Notice {
            id: id.into(),
            level: orrery_proto::ui::NoticeLevel::Info,
            text: "hi".into(),
            source: "git".into(),
        };
        let ops = v.notify(notice("n-1"));
        let base = client_copy(&v, &ops, base);
        let ops = v.notify(notice("n-2"));
        let base = client_copy(&v, &ops, base);
        let ops = v.ext_status("git", "branch", Some("main"));
        let base = client_copy(&v, &ops, base);
        let ops = v.keys(vec![orrery_proto::ui::KeyBinding {
            key: "ctrl+g".into(),
            command: "git.status".into(),
        }]);
        let base = client_copy(&v, &ops, base);
        let ops = v.multiline(true);
        let base = client_copy(&v, &ops, base);
        let ops = v.input_prompt();
        let base = client_copy(&v, &ops, base);
        assert!(
            matches!(&v.doc().nodes[&id(INPUT)].kind, NodeKind::Input { multiline: false, keys, .. } if keys.len() == 1),
            "the next prompt is one line again, and keeps its keys"
        );
        let (_, ops) = v.dismiss("n-1");
        let base = client_copy(&v, &ops, base);
        let (_, ops) = v.dismiss("n-2");
        client_copy(&v, &ops, base);
        assert!(!v.doc().nodes.contains_key(&id(orrery_proto::ui::NOTICES)));
    }

    fn placed(owner: &str, at: &str, placement: Placement) -> Placed {
        Placed {
            matches: None,
            id: at.into(),
            placement,
            owner: owner.into(),
            title: None,
            state: PlacedState::Live,
            fallback: None,
        }
    }

    fn text(value: &str) -> Surface {
        Surface::new(orrery_proto::SurfaceKind::Text {
            value: value.into(),
            style: None,
        })
    }

    fn right(v: &View) -> Vec<NodeId> {
        match &v.doc().nodes[&id(ROOT)].kind {
            NodeKind::Layout { right, .. } => right.clone(),
            _ => unreachable!(),
        }
    }

    fn band(v: &View) -> Vec<NodeId> {
        match &v.doc().nodes[&id(DOCK)].kind {
            NodeKind::Dock { band } => band.clone(),
            _ => unreachable!(),
        }
    }

    fn segments(v: &View) -> Vec<orrery_proto::ui::ExtStatus> {
        match &v.doc().nodes[&id(FOOTER)].kind {
            NodeKind::Footer { ext_status, .. } => ext_status.clone(),
            _ => unreachable!(),
        }
    }

    /// Decision 0087 §4 and 0088 §1: several in one placement stack in
    /// arrival order, the same id replaces in place, a new placement moves
    /// it to the end of the other stack; the client's copy agrees and the
    /// document stays well-formed.
    #[test]
    fn placed_surfaces_stack_replace_in_place_and_move() {
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let thread_before = v.doc().nodes[&id(THREAD)].children.clone();
        let ops = v.place(
            placed("ext:ci", "ci", Placement::PaneRight),
            text("3 green"),
        );
        let base = client_copy(&v, &ops, base);
        let ops = v.place(
            placed("agent", "plan", Placement::PaneRight),
            text("step 1"),
        );
        let base = client_copy(&v, &ops, base);
        assert_eq!(
            right(&v),
            [
                id(&placed_node("ext:ci", "ci")),
                id(&placed_node("agent", "plan"))
            ]
        );
        v.doc().validate().expect("well-formed with two in a pane");

        let ops = v.place(placed("ext:ci", "ci", Placement::PaneRight), text("1 red"));
        let base = client_copy(&v, &ops, base);
        assert_eq!(
            right(&v)[0],
            id(&placed_node("ext:ci", "ci")),
            "replaced in place"
        );
        let node = &v.doc().nodes[&id(&placed_node("ext:ci", "ci"))];
        assert!(matches!(&node.kind, NodeKind::Surface { surface } if surface == &text("1 red")));

        let ops = v.place(placed("ext:ci", "ci", Placement::Band), text("1 red"));
        let base = client_copy(&v, &ops, base);
        assert_eq!(
            right(&v),
            [id(&placed_node("agent", "plan"))],
            "moved out of the pane"
        );
        assert_eq!(band(&v), [id(&placed_node("ext:ci", "ci"))]);
        assert_eq!(
            v.doc().placed[&id(&placed_node("ext:ci", "ci"))].placement,
            Placement::Band
        );
        v.doc().validate().expect("still well-formed after a move");

        let ops = v.unplace("ext:ci", "ci");
        let base = client_copy(&v, &ops, base);
        assert!(band(&v).is_empty());
        assert!(v.unplace("ext:ci", "ci").is_empty(), "gone is gone");
        assert!(
            v.unplace("ext:other", "plan").is_empty(),
            "an owner changes only what it placed"
        );
        let ops = v.unplace("agent", "plan");
        client_copy(&v, &ops, base);
        assert!(v.doc().placed.is_empty());
        assert_eq!(
            v.doc().nodes[&id(THREAD)].children,
            thread_before,
            "the thread is untouched"
        );
        v.doc().validate().expect("well-formed when empty again");
    }

    /// `inline` is a thread surface; `footer` a status segment; `hidden`
    /// is recorded and not drawn.
    #[test]
    fn inline_footer_and_hidden_placements() {
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let ops = v.place(placed("agent", "chart", Placement::Inline), text("a chart"));
        let base = client_copy(&v, &ops, base);
        assert_eq!(
            v.doc().nodes[&id(THREAD)].children,
            [id(&placed_node("agent", "chart"))]
        );
        let ops = v.place(
            placed("ext:ci", "ci", Placement::Footer),
            text("3 green\nmore"),
        );
        let base = client_copy(&v, &ops, base);
        assert_eq!(segments(&v)[0].ext, "ci");
        assert_eq!(segments(&v)[0].text, "3 green", "one line");
        let ops = v.place(placed("ext:ci", "quiet", Placement::Hidden), text("x"));
        assert!(ops.is_empty(), "hidden draws nothing");
        assert!(
            !v.doc()
                .nodes
                .contains_key(&id(&placed_node("ext:ci", "quiet")))
        );
        v.doc().validate().expect("well-formed");
        let mut ops = v.unplace("ext:ci", "ci");
        ops.extend(v.unplace("agent", "chart"));
        client_copy(&v, &ops, base);
        assert!(segments(&v).is_empty());
        assert!(v.doc().nodes[&id(THREAD)].children.is_empty());
    }

    /// Decision 0089 §2: a crash marks what the extension placed and its
    /// segments stopped; unloading removes them.
    #[test]
    fn a_crash_stops_and_an_unload_removes_an_extensions_placements() {
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let mut ops = v.place(placed("ext:ci", "ci", Placement::PaneLeft), text("3 green"));
        ops.extend(v.place(placed("agent", "plan", Placement::Band), text("step 1")));
        ops.extend(v.ext_status("ci", "branch", Some("main")));
        let base = client_copy(&v, &ops, base);

        let ops = v.set_state_for_ext("ci", PlacedState::Stopped);
        let base = client_copy(&v, &ops, base);
        assert_eq!(
            v.doc().placed[&id(&placed_node("ext:ci", "ci"))].state,
            PlacedState::Stopped
        );
        assert_eq!(
            v.doc().placed[&id(&placed_node("agent", "plan"))].state,
            PlacedState::Live,
            "only the extension's"
        );
        assert_eq!(segments(&v)[0].text, format!("main{STOPPED_MARK}"));
        assert!(
            v.set_state_for_ext("ci", PlacedState::Stopped).is_empty(),
            "stopped twice is one change"
        );
        let ops = v.set_state_for_ext("ci", PlacedState::Live);
        let base = client_copy(&v, &ops, base);
        assert_eq!(segments(&v)[0].text, "main", "back up, the mark goes");

        let (ids, ops) = v.remove_ext("ci");
        client_copy(&v, &ops, base);
        assert_eq!(ids, ["ci"]);
        assert!(segments(&v).is_empty());
        assert_eq!(v.doc().placed.len(), 1, "the agent's stays");
        v.doc().validate().expect("well-formed");
    }

    /// `[ui.<element>] show = false` takes the element off the screen.
    #[test]
    fn hidden_chrome_leaves_the_screen() {
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let ops = v.hide_chrome(&["banner".to_owned(), "toast".to_owned(), "status".to_owned()]);
        client_copy(&v, &ops, base);
        assert!(!v.doc().nodes[&id(ROOT)].children.contains(&id(BANNER)));
        assert!(v.doc().nodes[&id(FOOTER)].children.is_empty());
        assert!(
            v.notify(orrery_proto::ui::Notice {
                id: "n".into(),
                level: orrery_proto::ui::NoticeLevel::Info,
                text: "hi".into(),
                source: "git".into(),
            })
            .is_empty()
        );
        v.doc().validate().expect("well-formed");
    }
}
