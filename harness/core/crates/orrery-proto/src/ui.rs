//! The UI document: the whole screen, declared by the host, drawn by any client.
//!
//! Decision 0002 (`harness/docs/decisions/0002-declarative-ui-tree.md`): the
//! harness never draws and never talks to a client directly. It owns one
//! [`UiDoc`] per session — layout, banner, thread, input, footer, the agent's
//! state — and keeps every client in sync with it over AG-UI: the whole
//! document as `STATE_SNAPSHOT` at `/ui`, every change as `STATE_DELTA`
//! JSON Patch under `/ui`. Whatever a person does comes back as an intent
//! addressed to a node.
//!
//! # Flat, by id
//!
//! Nodes live in one map and name their children by id, so a patch is always
//! `/ui/nodes/<id>/…` and never depends on a sibling's position: adding a node
//! is two ops (the node, then its id in the parent's `children`), and two
//! clients that saw the same ops hold the same tree.
//!
//! # Two tiers
//!
//! **Tier 1** — [`NodeKind::Layout`], [`NodeKind::Banner`], [`NodeKind::Thread`],
//! [`NodeKind::Dock`], [`NodeKind::Input`], [`NodeKind::Footer`],
//! [`NodeKind::Status`] — is the
//! structure, and only the host declares it: an extension that could emit an
//! input box or a status line could fake the chrome. **Tier 2** is content —
//! today's [`Surface`] library plus [`NodeKind::List`], [`NodeKind::Button`],
//! [`NodeKind::Command`] and [`NodeKind::Collapsible`] — and anyone may emit it.
//! Every renderer draws both tiers; conformance is what enforces it.
//!
//! # The thread's items are the turns
//!
//! Turn content keeps flowing as AG-UI text and tool-call events and turn
//! surfaces — that is what streams, and it is what AG-UI is for. The
//! [`NodeKind::Thread`] node says where turns go; its own children are only the
//! host's notices. What the host knows about a turn that the events do not say
//! — the line that started it — rides in [`UiDoc::turns`].
//!
//! # Placed surfaces
//!
//! Beside the thread, the layout has two pane regions (`left`, `right`) and
//! the dock has band rows (`band`) (decision 0087). They hold Tier 2 nodes by
//! id, as `children` does, and each one is a key of [`UiDoc::placed`], which
//! says who placed it and how it is doing. With nothing placed, all three are
//! empty and absent from the wire.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::surface::{Status, Surface};

/// A node's handle. Chosen by whoever declares the node — `banner`, `input`,
/// `notice-3` — and unique within the document.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(transparent)]
pub struct NodeId(pub String);

impl NodeId {
    /// A node id.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The id as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for NodeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What an action on a node is called: `select`, `press`, `toggle`. Comes back
/// in the intent with the node's id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct ActionId(pub String);

impl ActionId {
    /// An action id.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

/// How the screen is laid out. Declared by the host; every client implements
/// every mode.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LayoutMode {
    /// The client owns the whole screen: the banner on top, the thread under
    /// it, the dock and the input at its foot, the footer at the bottom. The
    /// thread scrolls in the client, virtualized.
    Fullscreen,
}

/// What the input box is for right now.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum InputMode {
    /// A message or a command.
    Prompt,
    /// A secret: masked as typed, never kept in history.
    Secret,
    /// The answer to the question on screen.
    Answer,
    /// Nothing can be typed.
    Disabled,
}

/// What the agent is doing, as the design's states name it.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AgentState {
    /// Ready.
    Idle,
    /// Connecting, booting, running a command.
    Loading,
    /// The model is reasoning.
    Thinking,
    /// A tool or a command is running.
    Executing,
    /// It needs a person: an approval or an answer.
    Waiting,
    /// The last turn finished.
    Done,
    /// The last turn failed or was stopped.
    Error,
}

/// How a view in the footer's switcher is doing (decision 0033 §2): running
/// is drawn plain, done green (`name ✓`), failed red (`name ✗`), stopped dim
/// (`name ■`).
#[non_exhaustive]
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum ViewState {
    /// Working.
    #[default]
    Running,
    /// Finished: an agent's report, a process that exited by itself.
    Done,
    /// Failed, stopped by a budget, killed, or lost.
    Failed,
    /// Stopped by a person.
    Stopped,
}

impl ViewState {
    /// The word on the wire.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            ViewState::Running => "running",
            ViewState::Done => "done",
            ViewState::Failed => "failed",
            ViewState::Stopped => "stopped",
        }
    }
}

impl From<crate::TaskState> for ViewState {
    fn from(state: crate::TaskState) -> Self {
        use crate::TaskState as T;
        match state {
            T::Running => ViewState::Running,
            T::Done | T::Exited => ViewState::Done,
            T::Stopped => ViewState::Stopped,
            T::Killed | T::Failed | T::Lost => ViewState::Failed,
        }
    }
}

/// A command the input box can complete and hint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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

/// One entry of a [`NodeKind::List`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListItem {
    /// What comes back when it is chosen.
    pub value: String,
    /// What is shown.
    pub label: String,
    /// A second, dimmer line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Shown, but cannot be chosen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

/// What a node *is*.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum NodeKind {
    // ── Tier 1: structure, host only ────────────────────────────────────────
    /// The root: how its children are arranged.
    Layout {
        /// Which arrangement.
        mode: LayoutMode,
        /// The left pane's placed surfaces, stacked in arrival order: a
        /// full-height column beside the thread (decision 0087).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        left: Vec<NodeId>,
        /// The right pane's, likewise.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        right: Vec<NodeId>,
    },
    /// Who is talking to whom: the product, its version, the workspace and
    /// the model.
    Banner {
        /// The product's name.
        name: String,
        /// Its version.
        version: String,
        /// A logo, by URL or a client-known name (`orrery`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        logo: Option<String>,
        /// The workspace the session runs in.
        workspace: String,
        /// Whether that workspace's own configuration is in force.
        trusted: bool,
        /// The model in use, when there is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        /// The harness running, by name (decision 0007).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        harness: Option<String>,
        /// The workspace's git branch.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
        /// The model's provider.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        provider: Option<String>,
        /// `loading` while the model resolves, `error` when the harness
        /// failed to load; idle otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<AgentState>,
        /// What failed, ending with what fixes it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        /// The session's id: what `orrery --resume <id>` takes, which the
        /// exit summary prints (decision 0019).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
    },
    /// Where the conversation goes. Its items are the session's turns; its own
    /// children are the host's notices.
    Thread {},
    /// Where a question waits for its answer, directly above the input
    /// (decision 0004). While a flow asks something — the live run's pending
    /// question or form, or a node waiting on an action — a client draws it
    /// here, under its title, instead of in the thread; once answered it goes
    /// back to the thread as one line. Its own children, when the host puts
    /// any there, are drawn here too.
    Dock {
        /// The band: placed surfaces drawn as rows above the input, in
        /// arrival order (decision 0087).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        band: Vec<NodeId>,
    },
    /// The input box.
    Input {
        /// What the empty box says: what the keys do right now.
        placeholder: String,
        /// What it is for.
        mode: InputMode,
        /// What `/` completes.
        #[serde(default)]
        commands: Vec<CommandSpec>,
        /// What is being typed, drawn in the box before the value:
        /// `API key ›` (decision 0004). `None` is a plain prompt.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        /// A line under the box: what to type or paste, and what the keys do.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hint: Option<String>,
        /// The answer may span lines (an extension's `text` ask with
        /// `multiline`, decision 0083): Enter adds a line, and the client's
        /// own submit chord sends it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        multiline: bool,
        /// Keys bound to commands (decision 0083 §4): a client sends the
        /// `command` when the key is pressed at the prompt. Never one of
        /// [`RESERVED_KEYS`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        keys: Vec<KeyBinding>,
        /// Text an extension staged (`prompt.stage`, decision 0124 §7): a
        /// client puts it in the box once per `seq`, and the person sends it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        staged: Option<Staged>,
    },
    /// The bottom row: the permission mode, the key hints of whatever has
    /// focus (the client's), tokens and cost, the model (decision 0007).
    Footer {
        /// The permission mode: `default`, `accept`, `plan`, `bypass`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<String>,
        /// Tokens used this session.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens: Option<u64>,
        /// What this session cost, in micro-USD, when the provider says.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        micro_usd: Option<u64>,
        /// The model.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        /// The model cannot be reached.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        model_error: bool,
        /// How full the context window is, when the limit is known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<ContextUse>,
        /// The status line the user declared (`ui.statusline`), in order.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        slots: Vec<String>,
        /// Background tasks running (decision 0027): processes, by kind
        /// since decision 0031. Absent at none, so the count is hidden.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tasks: Option<u32>,
        /// Agents running, attached ones included (decision 0031): the
        /// indicator's `2 agents`. Absent at none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agents: Option<u32>,
        /// The views a person can switch between (decisions 0031 §4, 0033
        /// §1): `main`, then each agent that runs, and the view on screen —
        /// a finished agent, a process's log — while it is open. Absent
        /// while there is only main's, so the switcher is hidden.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        views: Vec<String>,
        /// The view on screen, one of `views`; absent on main's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        view: Option<String>,
        /// How each view but main's is doing (decision 0033 §2), by name:
        /// the switcher draws `running` plain, `done` green, `failed` red,
        /// `stopped` dim. A view missing here is running.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        view_states: BTreeMap<String, ViewState>,
        /// Segments extensions set on the status line (`ui.status`, decision
        /// 0083 §3), in the order they were first set: latest text only, one
        /// per `(ext, key)`, gone once cleared.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ext_status: Vec<ExtStatus>,
    },
    /// The agent's state, pinned by the client to the thread's newest item.
    Status {
        /// Which state.
        state: AgentState,
        /// What it is doing: `thinking · 3s` is drawn from this and `since_ms`.
        title: String,
        /// A dimmer line under it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        /// When the state began, in milliseconds on the host's session clock,
        /// so a client can count the seconds without a patch per second.
        #[serde(default)]
        since_ms: u64,
        /// Tokens sent so far in this turn.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens_in: Option<u64>,
        /// Tokens received so far in this turn.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens_out: Option<u64>,
    },
    /// Where an element that covers the thread is drawn: a picker, the help
    /// sheet, the palette (decision 0007). Its children draw their own box
    /// over the foot of the thread, which dims under them.
    Overlay {},
    // ── Tier 2: content, anyone ────────────────────────────────────────────
    /// One of the surface library's.
    Surface {
        /// The surface.
        surface: Surface,
    },
    /// A navigable list; choosing an item sends `action` with its value.
    List {
        /// The entries.
        items: Vec<ListItem>,
        /// The value the cursor starts on.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<String>,
        /// What choosing sends. `None` is a list to read, not to choose from.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<ActionId>,
    },
    /// A button.
    Button {
        /// What it says.
        label: String,
        /// What pressing it sends.
        action: ActionId,
    },
    /// A command line, its output, and how it ended.
    Command {
        /// What was run.
        line: String,
        /// What it printed so far.
        #[serde(default)]
        output: String,
        /// Its exit code, once it has one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<i32>,
        /// How far along it is.
        status: Status,
    },
    /// A titled group that opens and closes.
    Collapsible {
        /// Its title.
        title: String,
        /// Whether its children are shown.
        open: bool,
    },
    /// One of the design's elements, by id, with its view model (decision
    /// 0007): `models`, `resume`, `plan`, `todos`, `consent`, `toast` …
    /// The props are the element's view model as `orrery-cells` and
    /// `@getorrery/cells` define it; `clients/conformance/design/props/` holds
    /// one for every state. The Tier 1 elements ([`TIER1_ELEMENTS`]) are the
    /// host's alone.
    Element {
        /// The element's id.
        el: String,
        /// Its view model.
        #[serde(default)]
        props: serde_json::Value,
    },
    /// A component (decision 0092): a structure over the catalog, bound to
    /// its data. Tier 2. A client reads the structure at
    /// `/ui/components/<component>` and the data at `data`, binds, and draws
    /// the bound [`crate::catalog::Node`]; a client that cannot draws its
    /// text form.
    Component {
        /// The structure's name: `<ext>.<name>`, or `<owner>#<id>` for one
        /// shown inline. A key of [`UiDoc::components`].
        component: String,
        /// A JSON Pointer from the AG-UI state root to the instance's data:
        /// `/data/<owner>/<id>` (under [`DATA_ROOT`]).
        data: String,
    },
}

/// Text staged into the input (decision 0124 §7).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Staged {
    /// What goes in the box.
    pub text: String,
    /// Who staged it: `ext:<id>`.
    pub by: String,
    /// One more each time: a client fills the box once per `seq`.
    pub seq: u64,
}

/// Where structures live in AG-UI shared state (decision 0092 §4):
/// `/ui/components/<name>`, sent once and cached by the client.
pub const COMPONENTS_ROOT: &str = "/ui/components";

/// Where each component instance's data lives in AG-UI shared state, a
/// sibling of `/ui`: `/data/<owner>/<id>`.
pub const DATA_ROOT: &str = "/data";

/// The custom surface kind a component placement travels as on `ui.placed`,
/// in the session log and to a client that does not bind: payload
/// `{component, data, value}` (and `structure` when inline), fallback its
/// text form (decision 0092 §5).
pub const COMPONENT_KIND: &str = "orrery.component";

/// The node a placed surface or component takes (decisions 0088, 0092 §6):
/// `placed:<owner>:<id>`, one per owner and id. The host places it and finds
/// a `ui.intent`'s owner by it, so both sides use this one function.
#[must_use]
pub fn placed_node(owner: &str, id: &str) -> String {
    format!("placed:{owner}:{id}")
}

/// Elements only the host may declare: they speak for the host or the
/// policy engine, so an extension that could emit one could fake them.
pub const TIER1_ELEMENTS: &[&str] = &[
    "banner",
    "thread",
    "message",
    "status",
    "dock",
    "consent",
    "input",
    "footer",
    "trust",
    "toast",
    "retry",
    "update",
    "exit",
    "notify",
    "mode",
    "agentview",
];

/// The one list of core ids: the screen's own structure first (`layout`, its
/// `fullscreen` mode, `overlay`: nodes, not elements with props), then
/// [`ELEMENTS`]. What every client draws and what a fallback may name;
/// `orrery-ext-api` re-exports it as `elements::CORE`.
pub const CORE_IDS: &[&str] = &[
    "layout",
    "fullscreen",
    "overlay",
    "banner",
    "thread",
    "message",
    "status",
    "fold",
    "dock",
    "consent",
    "input",
    "slash",
    "queue",
    "footer",
    "text",
    "markdown",
    "table",
    "tree",
    "diff",
    "progress",
    "stream",
    "task",
    "question",
    "form",
    "stack",
    "list",
    "button",
    "command",
    "collapsible",
    "custom",
    "mention",
    "attach",
    "palette",
    "search",
    "help",
    "vim",
    "actions",
    "rewind",
    "mode",
    "plan",
    "todos",
    "editapprove",
    "toolcard",
    "agents",
    "bg",
    "steer",
    "ctxmeter",
    "context",
    "cost",
    "models",
    "compact",
    "resume",
    "tree2",
    "oauth",
    "mcp",
    "skills",
    "trust",
    "firstrun",
    "theme",
    "toast",
    "retry",
    "update",
    "git",
    "statusline",
    "exit",
    "notify",
    "tasks",
    "agentview",
    "extensions",
    "chart",
    "raster",
    "image",
    "row",
    "column",
    "box",
    "tabs",
    "divider",
    "heading",
    "link",
    "badge",
    "callout",
    "kv",
    "code",
    "stat",
    "files",
    "textfield",
    "checkbox",
    "choicepicker",
];

/// The screen's structure ids at the head of [`CORE_IDS`]: Tier 1, drawn by
/// every client, never an element with props.
pub const STRUCTURE_IDS: &[&str] = CORE_IDS.split_at(3).0;

/// Every element the design names, Tier 1 and 2. An `Element` naming
/// anything else is drawn as the custom fallback.
pub const ELEMENTS: &[&str] = CORE_IDS.split_at(3).1;

/// The node the host's notices live in (decision 0083 §2): a
/// [`NodeKind::Element`] `toast` whose props are [`Notices`], a child of the
/// root layout while there is one to show. A client draws them latest first,
/// lets a person dismiss one — `ui.intent {node: "notices", action:
/// "dismiss", value: "<id>"}` — and may let them expire on its own clock.
pub const NOTICES: &str = "notices";

/// How loud a notice is.
#[non_exhaustive]
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum NoticeLevel {
    /// For information.
    #[default]
    Info,
    /// Worth a look.
    Warn,
    /// Something failed.
    Error,
}

/// One of the host's notices: a toast an extension asked for (`ui.notify`),
/// labelled with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Notice {
    /// Its handle, for `dismiss`.
    pub id: String,
    /// How loud.
    #[serde(default)]
    pub level: NoticeLevel,
    /// What it says.
    pub text: String,
    /// Who asked: the extension's id (`[extension] id` in its `orrery.toml`).
    pub source: String,
}

/// The `toast` element's props under [`NOTICES`]: latest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Notices {
    /// The notices, newest first.
    #[serde(default)]
    pub toasts: Vec<Notice>,
}

/// One extension's segment of the status line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExtStatus {
    /// The extension.
    pub ext: String,
    /// Which of its segments.
    pub key: String,
    /// What it says now.
    pub text: String,
}

/// A key bound to a command (decision 0083 §4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct KeyBinding {
    /// The key as written: `ctrl+g`, `f5`, `alt+r`.
    pub key: String,
    /// The command it runs, without the slash: `git.status`.
    pub command: String,
}

/// Keys only the host binds: Esc, Ctrl+C, Ctrl+D, Enter and Tab.
pub const RESERVED_KEYS: &[&str] = &["esc", "ctrl+c", "ctrl+d", "enter", "tab"];

/// The reserved key `key` spells, however it is written (`Escape`, `^C`,
/// `Ctrl-D`, `return`), or `None` when it is free to bind.
#[must_use]
pub fn reserved_key(key: &str) -> Option<&'static str> {
    let k = key.trim().to_ascii_lowercase().replace(['-', ' '], "+");
    let k = k
        .strip_prefix('^')
        .map_or(k.clone(), |rest| format!("ctrl+{rest}"));
    let k = k.replace("control+", "ctrl+");
    let k = match k.as_str() {
        "escape" => "esc",
        "return" => "enter",
        other => other,
    };
    RESERVED_KEYS.iter().copied().find(|r| *r == k)
}

/// How full the context window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ContextUse {
    /// Tokens in it.
    pub used: u64,
    /// Tokens it holds.
    pub limit: u64,
}

impl NodeKind {
    /// A layout with nothing placed beside the thread.
    #[must_use]
    pub fn layout(mode: LayoutMode) -> Self {
        NodeKind::Layout {
            mode,
            left: Vec::new(),
            right: Vec::new(),
        }
    }

    /// A dock with no band rows.
    #[must_use]
    pub fn dock() -> Self {
        NodeKind::Dock { band: Vec::new() }
    }

    /// The placed surfaces this node holds by id, outside `children`: a
    /// layout's panes, left then right, and a dock's band rows.
    pub fn placed_ids(&self) -> impl Iterator<Item = &NodeId> {
        let (a, b): (&[NodeId], &[NodeId]) = match self {
            NodeKind::Layout { left, right, .. } => (left, right),
            NodeKind::Dock { band } => (band, &[]),
            _ => (&[], &[]),
        };
        a.iter().chain(b)
    }

    /// An empty footer.
    #[must_use]
    pub fn footer() -> Self {
        NodeKind::Footer {
            mode: None,
            tokens: None,
            micro_usd: None,
            model: None,
            model_error: false,
            context: None,
            slots: Vec::new(),
            tasks: None,
            agents: None,
            views: Vec::new(),
            view: None,
            view_states: BTreeMap::new(),
            ext_status: Vec::new(),
        }
    }

    /// Whether only the host may declare a node of this kind.
    #[must_use]
    pub fn is_structure(&self) -> bool {
        match self {
            NodeKind::Element { el, .. } => TIER1_ELEMENTS.contains(&el.as_str()),
            NodeKind::Layout { .. }
            | NodeKind::Banner { .. }
            | NodeKind::Thread {}
            | NodeKind::Dock { .. }
            | NodeKind::Overlay {}
            | NodeKind::Input { .. }
            | NodeKind::Footer { .. }
            | NodeKind::Status { .. } => true,
            _ => false,
        }
    }
}

/// A node: what it is, and its children by id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Node {
    /// What it is.
    #[serde(flatten)]
    pub kind: NodeKind,
    /// Its children, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<NodeId>,
}

impl Node {
    /// A node with no children.
    #[must_use]
    pub fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            children: Vec::new(),
        }
    }

    /// The same, with these children.
    #[must_use]
    pub fn with_children(mut self, children: impl IntoIterator<Item = NodeId>) -> Self {
        self.children = children.into_iter().collect();
        self
    }
}

/// What the host knows about one turn that its events do not say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TurnMeta {
    /// The line that started it, echoed above it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub echo: Option<String>,
    /// How long it took, once settled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    /// How many tools it called.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<u32>,
    /// Tokens it used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    /// What it cost, in micro-USD, when the provider says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub micro_usd: Option<u64>,
    /// Whether input typed while it runs joins it (decision 0008): a kernel
    /// run, as opposed to a flow such as a picker. A client sends a prompt at
    /// once to a steerable run, and holds it until any other run ends.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub steerable: bool,
}

/// The whole screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UiDoc {
    /// The root node, a [`NodeKind::Layout`].
    pub root: NodeId,
    /// Every node, by id.
    pub nodes: BTreeMap<NodeId, Node>,
    /// What the host adds to each turn, by run id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub turns: BTreeMap<String, TurnMeta>,
    /// The placed surfaces, by node id: who placed each and how it is doing
    /// (decisions 0087 and 0088). Every node in a pane or the band is here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub placed: BTreeMap<NodeId, crate::Placed>,
    /// The structures [`NodeKind::Component`] nodes name, by name
    /// (`/ui/components`, decision 0092). Kept as JSON: a structure's values
    /// may be bindings, which only the binder resolves. Absent when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub components: BTreeMap<String, serde_json::Value>,
}

/// One change to the UI document: RFC 6902, with paths relative to `/ui`.
///
/// `/nodes/<id>` adds, swaps or removes a node; `/nodes/<id>/<field>` changes
/// one prop; `/nodes/<id>/children` swaps the child list, and
/// `/nodes/<id>/children/-` appends one child.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum UiOp {
    /// Put a value where there was none, or append to an array with `/-`.
    Add {
        /// A JSON Pointer, relative to `/ui`.
        path: String,
        /// What to add.
        value: serde_json::Value,
    },
    /// Swap the value at `path`.
    Replace {
        /// A JSON Pointer, relative to `/ui`.
        path: String,
        /// What it becomes.
        value: serde_json::Value,
    },
    /// Take the value at `path` away.
    Remove {
        /// A JSON Pointer, relative to `/ui`.
        path: String,
    },
}

impl UiOp {
    /// The pointer this op addresses, relative to `/ui`.
    #[must_use]
    pub fn path(&self) -> &str {
        match self {
            UiOp::Add { path, .. } | UiOp::Replace { path, .. } | UiOp::Remove { path } => path,
        }
    }
}

/// Escape one JSON Pointer reference token (RFC 6901 §3).
#[must_use]
pub fn escape(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

/// The pointer to a node, relative to `/ui`.
#[must_use]
pub fn node_path(id: &NodeId) -> String {
    format!("/nodes/{}", escape(id.as_str()))
}

/// The pointer to one field of a node, relative to `/ui`.
#[must_use]
pub fn field_path(id: &NodeId, field: &str) -> String {
    format!("{}/{}", node_path(id), escape(field))
}

/// A document that is not well-formed.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UiError {
    /// `root` names no node.
    #[error("the ui root `{0}` is not a node of the document")]
    MissingRoot(NodeId),
    /// The root is not a layout.
    #[error("the ui root `{0}` is not a layout: every screen starts with how it is laid out")]
    RootNotLayout(NodeId),
    /// A node names a child that does not exist.
    #[error("node `{parent}` names child `{child}`, which is not in the document")]
    MissingChild {
        /// The parent.
        parent: NodeId,
        /// The child it names.
        child: NodeId,
    },
    /// A node is reachable twice.
    #[error("node `{0}` has two parents: a node appears in one place")]
    SharedChild(NodeId),
    /// A structure node was declared by someone other than the host.
    #[error(
        "node `{0}` is structure (layout, banner, thread, dock, input, footer, status): \
         only the host declares it, so an extension cannot fake the chrome"
    )]
    StructureNotHost(NodeId),
    /// A pane or the band holds a structure node.
    #[error(
        "node `{0}` is structure and sits in a pane or the band: place a Tier 2 node \
         there (a surface, a list, an element other than the chrome)"
    )]
    StructureInPlacement(NodeId),
    /// A pane or the band holds a node `placed` does not list.
    #[error(
        "node `{0}` is in a pane or the band but not in `placed`: add it to `placed` \
         with its owner and placement, or take it out of the region"
    )]
    NotPlaced(NodeId),
    /// `placed` names a node that is not in the document.
    #[error(
        "`placed` names node `{0}`, which is not in the document: add the node, or drop the entry"
    )]
    MissingPlaced(NodeId),
}

impl UiDoc {
    /// Check that the document is a tree rooted at a layout, every child
    /// exists, and no node has two parents. A node in a pane or the band
    /// counts as a child of the layout or the dock, is not structure, and is
    /// listed in `placed`; every entry of `placed` is a node.
    ///
    /// # Errors
    ///
    /// [`UiError`] naming the first problem found.
    pub fn validate(&self) -> Result<(), UiError> {
        let root = self
            .nodes
            .get(&self.root)
            .ok_or_else(|| UiError::MissingRoot(self.root.clone()))?;
        if !matches!(root.kind, NodeKind::Layout { .. }) {
            return Err(UiError::RootNotLayout(self.root.clone()));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (id, node) in &self.nodes {
            for child in node.children.iter().chain(node.kind.placed_ids()) {
                let Some(found) = self.nodes.get(child) else {
                    return Err(UiError::MissingChild {
                        parent: id.clone(),
                        child: child.clone(),
                    });
                };
                if !seen.insert(child.clone()) {
                    return Err(UiError::SharedChild(child.clone()));
                }
                if node.kind.placed_ids().any(|p| p == child) {
                    if found.kind.is_structure() {
                        return Err(UiError::StructureInPlacement(child.clone()));
                    }
                    if !self.placed.contains_key(child) {
                        return Err(UiError::NotPlaced(child.clone()));
                    }
                }
            }
        }
        if let Some(ghost) = self.placed.keys().find(|id| !self.nodes.contains_key(*id)) {
            return Err(UiError::MissingPlaced(ghost.clone()));
        }
        Ok(())
    }
}

/// Check nodes an **extension** wants to put up: Tier 2 only.
///
/// # Errors
///
/// [`UiError::StructureNotHost`] for the first structure node.
pub fn check_contributed<'a>(
    nodes: impl IntoIterator<Item = (&'a NodeId, &'a Node)>,
) -> Result<(), UiError> {
    for (id, node) in nodes {
        if node.kind.is_structure() {
            return Err(UiError::StructureNotHost(id.clone()));
        }
    }
    Ok(())
}

// ── Animations (decision 0043) ──────────────────────────────────────────────

/// An animation the host sends once, at attach, as the AG-UI `CUSTOM` event
/// `orrery.ui.anim` (decision 0043): an SVG as a template plus the values that
/// change per frame, and the fallbacks a terminal that cannot show an image
/// draws instead. Nothing in it is specific to the Orrery mark.
///
/// Every optional field is additive: a client ignores what it does not know.
/// Nodes refer to a definition by `id` and a state name (`orrery`, `thinking`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnimDef {
    /// What nodes call it: `orrery`.
    pub id: String,
    /// The SVG's view box: `[x, y, width, height]`.
    pub view_box: [f64; 4],
    /// The SVG, with `{{name}}` where a value comes in. It has no width or
    /// height: the drawer scales it to its box.
    pub template: String,
    /// The per-frame slot names, in the order a frame lists its values.
    pub slots: Vec<String>,
    /// Values that depend on the size it is drawn at (thicker strokes, no glow
    /// when small). The first entry whose `below` exceeds the size in CSS px
    /// applies; the last has no `below`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sizes: Vec<AnimSize>,
    /// Per theme (`graphite`, `paper`): its colours, resolved, and every frame.
    pub themes: BTreeMap<String, AnimTheme>,
    /// Per state (`static`, `idle`, `loading`, `thinking`, `executing`,
    /// `waiting`, `done`, `error` for the mark): how its frames play.
    pub states: BTreeMap<String, AnimState>,
    /// What a truecolor terminal without images draws.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel: Option<AnimPixel>,
    /// A finer `pixel` for a large box on a terminal that shows images, for the
    /// states it has: any other state draws from `pixel`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_fine: Option<AnimPixel>,
    /// What a terminal without truecolor draws, per state.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub glyphs: BTreeMap<String, AnimGlyphs>,
}

/// Slot values for a range of drawn sizes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnimSize {
    /// This entry applies below this many CSS px. Absent on the last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<f64>,
    /// Slot name to value.
    pub statics: BTreeMap<String, String>,
}

/// One theme's slot values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnimTheme {
    /// Slot name to value, for slots that do not change per frame.
    pub statics: BTreeMap<String, String>,
    /// Per state: one row of values per frame, in [`AnimDef::slots`] order.
    pub frames: BTreeMap<String, Vec<Vec<String>>>,
}

/// How a state plays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnimState {
    /// Frames per second.
    pub fps: f64,
    /// How many frames it has.
    pub frames: u32,
    /// Whether it repeats; when not, it holds its last frame.
    #[serde(rename = "loop")]
    pub looping: bool,
    /// The frame a repeat starts at, when not the first (an intro plays once).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_from: Option<u32>,
}

/// The pixel fallback: a sprite per state, per theme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnimPixel {
    /// The sprite's width and height in pixels.
    pub size: u32,
    /// Theme, then state, to its frames.
    pub themes: BTreeMap<String, BTreeMap<String, AnimPixelState>>,
}

/// One state's pixel frames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnimPixelState {
    /// Frames per second. They repeat, unless the state's `loop` is off: then they hold the last.
    pub fps: f64,
    /// `#rrggbb` per palette key, `a` first.
    pub palette: Vec<String>,
    /// Each frame is rows of palette keys; `.` is transparent.
    pub frames: Vec<Vec<String>>,
}

/// The glyph fallback for one state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnimGlyphs {
    /// Milliseconds each glyph shows.
    pub ms: u32,
    /// The glyphs, repeating.
    pub frames: Vec<String>,
}

impl AnimDef {
    /// Whether the definition is complete: every state has its frames in every
    /// theme, each as wide as `slots`, and the template names no slot it lacks.
    ///
    /// # Errors
    ///
    /// A sentence naming the field that is wrong and what it must match.
    pub fn validate(&self) -> Result<(), String> {
        let id = &self.id;
        if self.themes.is_empty() {
            return Err(format!(
                "anim `{id}`: `themes` is empty; give it at least `graphite`"
            ));
        }
        for (state, spec) in &self.states {
            for (theme, t) in &self.themes {
                let Some(frames) = t.frames.get(state) else {
                    return Err(format!(
                        "anim `{id}`: `themes.{theme}.frames.{state}` is missing; `states.{state}` needs its frames in every theme"
                    ));
                };
                if frames.len() != spec.frames as usize {
                    return Err(format!(
                        "anim `{id}`: `themes.{theme}.frames.{state}` has {} frames but `states.{state}.frames` says {}",
                        frames.len(),
                        spec.frames
                    ));
                }
                if let Some(at) = frames.iter().position(|f| f.len() != self.slots.len()) {
                    return Err(format!(
                        "anim `{id}`: `themes.{theme}.frames.{state}[{at}]` has {} values but `slots` has {}",
                        frames[at].len(),
                        self.slots.len()
                    ));
                }
            }
            if spec.loop_from.is_some_and(|f| f >= spec.frames) {
                return Err(format!(
                    "anim `{id}`: `states.{state}.loopFrom` is past its last frame"
                ));
            }
        }
        if let Some(fine) = &self.pixel_fine {
            for (theme, states) in &fine.themes {
                for (state, st) in states {
                    if !self.states.contains_key(state) {
                        return Err(format!(
                            "anim `{id}`: `pixelFine.themes.{theme}.{state}` names a state `states` lacks; add it there or remove the frames"
                        ));
                    }
                    if st.frames.iter().any(|f| f.len() != fine.size as usize) {
                        return Err(format!(
                            "anim `{id}`: `pixelFine.themes.{theme}.{state}` has a frame that is not `pixelFine.size` ({}) rows",
                            fine.size
                        ));
                    }
                }
            }
        }
        let mut rest = self.template.as_str();
        while let Some(open) = rest.find("{{") {
            let Some(len) = rest[open..].find("}}") else {
                return Err(format!("anim `{id}`: `template` has an unclosed `{{{{`"));
            };
            let name = &rest[open + 2..open + len];
            let known = self.slots.iter().any(|s| s == name)
                || self.themes.values().all(|t| t.statics.contains_key(name))
                || (!self.sizes.is_empty()
                    && self.sizes.iter().all(|s| s.statics.contains_key(name)));
            if !known {
                return Err(format!(
                    "anim `{id}`: `template` names `{{{{{name}}}}}`, which is in no `slots`, theme `statics` or size `statics`"
                ));
            }
            rest = &rest[open + len + 2..];
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::SurfaceKind;

    fn id(s: &str) -> NodeId {
        NodeId::new(s)
    }

    fn screen() -> UiDoc {
        let mut nodes = BTreeMap::new();
        nodes.insert(
            id("root"),
            Node::new(NodeKind::layout(LayoutMode::Fullscreen)).with_children([
                id("banner"),
                id("thread"),
                id("dock"),
                id("input"),
                id("footer"),
            ]),
        );
        nodes.insert(
            id("banner"),
            Node::new(NodeKind::Banner {
                name: "Orrery".into(),
                version: "0.1.0".into(),
                logo: Some("orrery".into()),
                workspace: "~/w".into(),
                trusted: true,
                model: Some("localco · small-1".into()),
                harness: None,
                branch: None,
                provider: None,
                state: None,
                error: None,
                session: None,
            }),
        );
        nodes.insert(id("thread"), Node::new(NodeKind::Thread {}));
        nodes.insert(id("dock"), Node::new(NodeKind::dock()));
        nodes.insert(
            id("input"),
            Node::new(NodeKind::Input {
                staged: None,
                placeholder: "Type a message, or / for commands".into(),
                mode: InputMode::Prompt,
                commands: vec![CommandSpec {
                    name: "/model".into(),
                    args: String::new(),
                    summary: "pick a model".into(),
                }],
                label: None,
                hint: None,
                multiline: false,
                keys: Vec::new(),
            }),
        );
        nodes.insert(
            id("footer"),
            Node::new(NodeKind::footer()).with_children([id("status")]),
        );
        nodes.insert(
            id("status"),
            Node::new(NodeKind::Status {
                state: AgentState::Idle,
                title: "ready".into(),
                detail: None,
                since_ms: 0,
                tokens_in: None,
                tokens_out: None,
            }),
        );
        UiDoc {
            root: id("root"),
            nodes,
            turns: BTreeMap::new(),
            placed: BTreeMap::new(),
            components: BTreeMap::new(),
        }
    }

    fn surface(text: &str) -> Node {
        Node::new(NodeKind::Surface {
            surface: Surface::new(SurfaceKind::Text {
                value: text.into(),
                style: None,
            }),
        })
    }

    fn placed(id: &str, placement: crate::Placement) -> crate::Placed {
        crate::Placed {
            matches: None,
            id: id.into(),
            placement,
            owner: "ext:ci-watch".into(),
            title: None,
            state: crate::PlacedState::Live,
            fallback: None,
        }
    }

    /// A screen with a right pane and a band row, both placed.
    fn placed_screen() -> UiDoc {
        let mut doc = screen();
        doc.nodes.insert(id("ci"), surface("3 green"));
        doc.nodes.insert(id("deploy"), surface("deploying"));
        if let NodeKind::Layout { right, .. } = &mut doc.nodes.get_mut(&id("root")).unwrap().kind {
            right.push(id("ci"));
        }
        if let NodeKind::Dock { band } = &mut doc.nodes.get_mut(&id("dock")).unwrap().kind {
            band.push(id("deploy"));
        }
        doc.placed
            .insert(id("ci"), placed("ci", crate::Placement::PaneRight));
        doc.placed
            .insert(id("deploy"), placed("deploy", crate::Placement::Band));
        doc
    }

    /// Decision 0087 is additive: a document from before it goes out byte
    /// for byte as it came in.
    #[test]
    fn an_old_document_round_trips_byte_identical() {
        let old = serde_json::to_string(&screen()).unwrap();
        assert!(
            !old.contains("left") && !old.contains("band") && !old.contains("placed"),
            "{old}"
        );
        let back: UiDoc = serde_json::from_str(&old).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), old);
        let dock: Node = serde_json::from_str(r#"{"type":"dock"}"#).unwrap();
        assert_eq!(dock.kind, NodeKind::dock());
        assert_eq!(serde_json::to_string(&dock).unwrap(), r#"{"type":"dock"}"#);
        let layout: Node =
            serde_json::from_str(r#"{"type":"layout","mode":"fullscreen"}"#).unwrap();
        assert_eq!(layout.kind, NodeKind::layout(LayoutMode::Fullscreen));
    }

    #[test]
    fn panes_and_the_band_hold_placed_nodes() {
        let doc = placed_screen();
        doc.validate().expect("well-formed");
        let json = serde_json::to_value(&doc).unwrap();
        assert_eq!(json["nodes"]["root"]["right"][0], "ci");
        assert_eq!(json["nodes"]["dock"]["band"][0], "deploy");
        assert_eq!(json["placed"]["ci"]["placement"], "pane.right");
        assert_eq!(serde_json::from_value::<UiDoc>(json).unwrap(), doc);
    }

    #[test]
    fn a_broken_placement_says_where_and_how_to_fix_it() {
        let mut doc = placed_screen();
        doc.placed.remove(&id("ci"));
        let e = doc.validate().unwrap_err();
        assert_eq!(e, UiError::NotPlaced(id("ci")));
        assert!(e.to_string().contains("add it to `placed`"));

        let mut doc = placed_screen();
        if let NodeKind::Layout { left, .. } = &mut doc.nodes.get_mut(&id("root")).unwrap().kind {
            left.push(id("ghost"));
        }
        assert!(matches!(doc.validate(), Err(UiError::MissingChild { .. })));

        let mut doc = placed_screen();
        if let NodeKind::Layout { left, .. } = &mut doc.nodes.get_mut(&id("root")).unwrap().kind {
            left.push(id("deploy"));
        }
        assert_eq!(doc.validate(), Err(UiError::SharedChild(id("deploy"))));

        let mut doc = placed_screen();
        doc.nodes
            .get_mut(&id("thread"))
            .unwrap()
            .children
            .push(id("ci"));
        assert_eq!(doc.validate(), Err(UiError::SharedChild(id("ci"))));

        let mut doc = placed_screen();
        doc.nodes
            .get_mut(&id("root"))
            .unwrap()
            .children
            .retain(|c| c != &id("input"));
        if let NodeKind::Dock { band } = &mut doc.nodes.get_mut(&id("dock")).unwrap().kind {
            band.push(id("input"));
        }
        doc.placed
            .insert(id("input"), placed("input", crate::Placement::Band));
        let e = doc.validate().unwrap_err();
        assert_eq!(e, UiError::StructureInPlacement(id("input")));
        assert!(e.to_string().contains("Tier 2"));

        let mut doc = placed_screen();
        doc.placed
            .insert(id("gone"), placed("gone", crate::Placement::PaneLeft));
        assert_eq!(doc.validate(), Err(UiError::MissingPlaced(id("gone"))));
    }

    #[test]
    fn one_element_list() {
        assert_eq!(STRUCTURE_IDS, ["layout", "fullscreen", "overlay"]);
        assert_eq!(STRUCTURE_IDS.len() + ELEMENTS.len(), CORE_IDS.len());
        for el in [
            "chart",
            "raster",
            "image",
            "agents",
            "tasks",
            "agentview",
            "extensions",
        ] {
            assert!(ELEMENTS.contains(&el), "{el}");
        }
        for el in TIER1_ELEMENTS {
            assert!(ELEMENTS.contains(el), "{el}");
        }
    }

    #[test]
    fn a_screen_is_a_tree_rooted_at_a_layout() {
        screen().validate().expect("well-formed");
    }

    #[test]
    fn the_wire_shape_is_type_props_children() {
        let json = serde_json::to_value(screen()).expect("serialises");
        assert_eq!(json["root"], "root");
        assert_eq!(json["nodes"]["root"]["type"], "layout");
        assert_eq!(json["nodes"]["root"]["mode"], "fullscreen");
        assert_eq!(json["nodes"]["root"]["children"][1], "thread");
        assert_eq!(json["nodes"]["status"]["state"], "idle");
        assert_eq!(json["nodes"]["input"]["commands"][0]["name"], "/model");
        assert_eq!(json["nodes"]["dock"]["type"], "dock");
        assert!(
            json["nodes"]["input"].get("label").is_none(),
            "no label is not on the wire"
        );
        let back: UiDoc = serde_json::from_value(json).expect("round-trips");
        assert_eq!(back, screen());
    }

    #[test]
    fn a_broken_tree_says_where() {
        let mut doc = screen();
        doc.nodes
            .get_mut(&id("footer"))
            .unwrap()
            .children
            .push(id("ghost"));
        assert!(matches!(doc.validate(), Err(UiError::MissingChild { .. })));

        let mut doc = screen();
        doc.nodes
            .get_mut(&id("thread"))
            .unwrap()
            .children
            .push(id("status"));
        assert!(matches!(doc.validate(), Err(UiError::SharedChild(_))));

        let mut doc = screen();
        doc.root = id("thread");
        assert!(matches!(doc.validate(), Err(UiError::RootNotLayout(_))));
    }

    #[test]
    fn an_extension_cannot_declare_the_chrome() {
        let fake = Node::new(NodeKind::Input {
            staged: None,
            placeholder: "enter your key".into(),
            mode: InputMode::Secret,
            commands: Vec::new(),
            label: Some("API key".into()),
            hint: None,
            multiline: false,
            keys: Vec::new(),
        });
        let content = Node::new(NodeKind::Surface {
            surface: Surface::new(SurfaceKind::Text {
                value: "hi".into(),
                style: None,
            }),
        });
        assert!(check_contributed([(&id("c"), &content)]).is_ok());
        assert!(matches!(
            check_contributed([(&id("f"), &fake)]),
            Err(UiError::StructureNotHost(_))
        ));
        let dock = Node::new(NodeKind::dock());
        assert!(matches!(
            check_contributed([(&id("d"), &dock)]),
            Err(UiError::StructureNotHost(_))
        ));
    }

    /// Decision 0004: the input says what it wants. A document from before
    /// it — no label, no hint — still parses.
    #[test]
    fn the_input_carries_a_label_and_a_hint_and_old_documents_parse() {
        let old: Node = serde_json::from_value(serde_json::json!({
            "type": "input", "placeholder": "p", "mode": "prompt"
        }))
        .expect("an input from before decision 0004");
        assert!(matches!(
            old.kind,
            NodeKind::Input {
                label: None,
                hint: None,
                ..
            }
        ));
        let new = Node::new(NodeKind::Input {
            staged: None,
            placeholder: "paste the key".into(),
            mode: InputMode::Secret,
            commands: Vec::new(),
            label: Some("Example API key".into()),
            hint: Some("paste the key · enter to save · esc back".into()),
            multiline: false,
            keys: Vec::new(),
        });
        let json = serde_json::to_value(&new).expect("serialises");
        assert_eq!(json["label"], "Example API key");
        assert_eq!(json["hint"], "paste the key · enter to save · esc back");
        assert_eq!(serde_json::from_value::<Node>(json).expect("parses"), new);
        assert!(Node::new(NodeKind::dock()).kind.is_structure());
    }

    #[test]
    fn tier_two_kinds_round_trip() {
        for kind in [
            NodeKind::List {
                items: vec![ListItem {
                    value: "a".into(),
                    label: "alpha".into(),
                    detail: None,
                    disabled: false,
                }],
                selected: Some("a".into()),
                action: Some(ActionId::new("select")),
            },
            NodeKind::Button {
                label: "Retry".into(),
                action: ActionId::new("press"),
            },
            NodeKind::Command {
                line: "cargo test".into(),
                output: "ok".into(),
                exit: Some(0),
                status: Status::Done,
            },
            NodeKind::Collapsible {
                title: "details".into(),
                open: false,
            },
        ] {
            let node = Node::new(kind);
            let json = serde_json::to_string(&node).expect("serialises");
            let back: Node = serde_json::from_str(&json).expect("parses");
            assert_eq!(back, node, "{json}");
            assert!(!node.kind.is_structure());
        }
    }

    /// Decision 0083 §4: the host's keys, however they are written.
    #[test]
    fn reserved_keys_are_found_however_written() {
        for (written, key) in [
            ("Esc", "esc"),
            ("Escape", "esc"),
            ("^C", "ctrl+c"),
            ("Ctrl-D", "ctrl+d"),
            ("return", "enter"),
            ("TAB", "tab"),
        ] {
            assert_eq!(reserved_key(written), Some(key), "{written}");
        }
        for free in ["ctrl+g", "f5", "alt+r", "ctrl+shift+c"] {
            assert_eq!(reserved_key(free), None, "{free}");
        }
    }

    /// Decision 0083: the new fields are additive — an old footer and input
    /// parse, and the new ones are on the wire only when set.
    #[test]
    fn ext_status_multiline_and_keys_are_additive() {
        let footer: Node =
            serde_json::from_value(serde_json::json!({ "type": "footer" })).expect("an old footer");
        assert!(
            matches!(footer.kind, NodeKind::Footer { ref ext_status, .. } if ext_status.is_empty())
        );
        let json = serde_json::to_value(Node::new(NodeKind::footer())).unwrap();
        assert!(json.get("ext_status").is_none());
        let input: Node = serde_json::from_value(serde_json::json!({
            "type": "input", "placeholder": "p", "mode": "answer", "multiline": true,
            "keys": [{ "key": "ctrl+g", "command": "git.status" }]
        }))
        .expect("an input with keys");
        assert!(
            matches!(input.kind, NodeKind::Input { multiline: true, ref keys, .. } if keys[0].command == "git.status")
        );
    }
}
