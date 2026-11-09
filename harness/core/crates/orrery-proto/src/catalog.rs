//! Our catalog (decision 0123): what an extension or the agent composes, in
//! A2UI's format ([`crate::a2ui`]).
//!
//! What a sender writes is an A2UI surface: flat components with ids, named
//! by [`CATALOG_IDS`] (PascalCase, A2UI's basic catalog's names where they
//! overlap), and a data model. The binder (`orrery-bind`) resolves it into a
//! **bound** tree, typed here as [`Node`]: every value concrete, every hidden
//! `Show` already dropped. Clients draw a bound [`Node`]; [`text_form`] gives
//! its plain text where nothing draws.
//!
//! The bound tree is the clients' own shape, not what a sender writes:
//! `{"type": "<kind>", "key": …, "weight": …, …props}` with lowercase kinds
//! (`box` is A2UI's `Card`, `kv` its `KeyValue`), so the drawing code of every
//! kept component is unchanged (plan 50 step 4).
//!
//! # Limits
//!
//! - Bound values are typed: a prop that is a string must be a string after
//!   binding. A number bound into `Stat.value` or a `KeyValue` item's `value`
//!   must be formatted (`formatNumber`, `formatString`); a raw number is
//!   refused at deserialization.
//! - `stack` (the old name for `row`/`column`) still parses as
//!   [`Component::Stack`] in the bound tree; no sender can write it.
//! - `custom` is the bound form of a component outside this catalog (decision
//!   0123 §7): drawn by a client that knows its kind, else its fallback, else
//!   its props as text. It is not in [`CATALOG_IDS`].
//! - An input (`textfield`, `checkbox`, `choicepicker`) carries the data model
//!   `path` it writes to; `""` when its value is a literal, which a client keeps
//!   locally and never sends.
//! - `validate` checks what can be checked without the client: raster and
//!   image caps, `alt`, heading levels, callout tones and tab keys. Sizes and
//!   update rates are `[limits]` keys, checked by the host, not here.
//! - A table row is `[cell…]` or `{key, cells}`: `rowAction` sends the row's
//!   `key` as `value` when it has one, else its index.
//! - A `stat` is empty when its `value` is `""`; a `task` when it has no items.

use serde::{Deserialize, Serialize};

use crate::surface::{
    self, Cell, ChartKind, Choice, Hunk, LegendItem, RasterLabels, Series, Status, SurfaceError,
    TaskItem, TextStyle, TreeNode,
};
use crate::ui::{ActionId, ListItem};

/// The catalog this crate speaks, by its A2UI `catalogId`. A client says
/// which catalogs it draws.
pub const CATALOG_VERSION: &str = crate::a2ui::CATALOG_ID;

/// The 33 components of our catalog (decision 0123 §3), in its order. The one
/// catalog list; `orrery-ext-api` re-exports it.
pub const CATALOG_IDS: &[&str] = &[
    "Row",
    "Column",
    "Card",
    "Tabs",
    "Collapsible",
    "Divider",
    "Show",
    "Text",
    "Heading",
    "Link",
    "Badge",
    "Callout",
    "KeyValue",
    "Code",
    "Markdown",
    "Table",
    "List",
    "Tree",
    "Stream",
    "Chart",
    "Stat",
    "Task",
    "Button",
    "TextField",
    "CheckBox",
    "ChoicePicker",
    "Question",
    "Progress",
    "Image",
    "Raster",
    "Files",
    "Diff",
    "Command",
];

/// The functions an `@call` may name (decision 0123 §5): A2UI's where the
/// meaning is the same, then ours. Nothing else runs.
pub const FUNCTIONS: &[&str] = &[
    "formatString",
    "formatNumber",
    "formatDate",
    "pluralize",
    "and",
    "or",
    "not",
    "openUrl",
    "required",
    "regex",
    "length",
    "numeric",
    "email",
    "eq",
    "ne",
    "gt",
    "ge",
    "lt",
    "le",
    "in",
    "empty",
    "if",
    "formatDuration",
    "formatBytes",
    "formatPercent",
    "formatRelative",
];

/// One bound catalog node: its common props and what it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(rename = "CatalogNode")]
pub struct Node {
    /// A stable handle for client-local state (the selected tab, open,
    /// scroll) and for `ui.intent.node`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Inside a `row` or a `column`: this node's share of the space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u32>,
    /// What it is.
    #[serde(flatten)]
    pub component: Component,
}

impl Node {
    /// A node with no key and no weight.
    #[must_use]
    pub fn new(component: Component) -> Self {
        Self {
            key: None,
            weight: None,
            component,
        }
    }

    /// The node's catalog id, as on the wire (`stack` for the old name).
    #[must_use]
    pub fn id(&self) -> &'static str {
        self.component.id()
    }

    /// Check what can be checked without knowing the client, recursing into
    /// children, tabs and a custom's fallback.
    ///
    /// # Errors
    ///
    /// [`CatalogError`] naming the JSON path of the first bad node and why.
    pub fn validate(&self) -> Result<(), CatalogError> {
        validate_at(self, "")
    }
}

/// A tone: how a badge, a stat or a callout is meant, never a colour.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    /// Nothing to notice. Not a callout's.
    Neutral,
    /// For information.
    Info,
    /// Went right.
    Success,
    /// Might go wrong.
    Warning,
    /// Went wrong.
    Error,
}

/// How a run inside a `text`'s `spans` is meant.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SpanStyle {
    /// Bold.
    Bold,
    /// Dimmer.
    Dim,
    /// Monospace.
    Code,
    /// A key to press.
    Kbd,
    /// A file reference, opened only through the host.
    File,
    /// An elapsed time.
    Elapsed,
}

/// One run of a `text`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Span {
    /// The run.
    pub text: String,
    /// How it is meant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<SpanStyle>,
}

/// One tab of a `tabs`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Tab {
    /// Its handle, unique among its siblings.
    pub key: String,
    /// What the tab says.
    pub label: String,
    /// What it shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

/// One pair of a `kv`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct KvItem {
    /// The key.
    pub label: String,
    /// The value, already formatted.
    pub value: String,
}

/// A column's alignment.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    /// Left.
    Left,
    /// Right: numbers.
    Right,
    /// Centred.
    Center,
}

/// A `table` column: a title, or a title with its alignment and priority.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Column {
    /// Just its title.
    Title(String),
    /// With its options.
    Full {
        /// Its title.
        title: String,
        /// How its cells align.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<Align>,
        /// Lower priority is dropped first when narrow.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        priority: Option<u32>,
    },
}

impl Column {
    /// The column's title.
    #[must_use]
    pub fn title(&self) -> &str {
        match self {
            Column::Title(t) | Column::Full { title: t, .. } => t,
        }
    }
}

/// A `table` cell: a string, or a [`Cell`] with its style.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum TableCell {
    /// Just the text.
    Text(String),
    /// With its style.
    Cell(Cell),
}

impl TableCell {
    /// The cell's text.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            TableCell::Text(t) => t,
            TableCell::Cell(c) => &c.text,
        }
    }
}

/// A `table` row: its cells, or its cells with a key that names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum TableRow {
    /// Just its cells: `rowAction` sends its index.
    Cells(Vec<TableCell>),
    /// With a key: `rowAction` sends the key.
    Keyed {
        /// What names the row: sent as `value` when it is chosen.
        key: String,
        /// Its cells.
        cells: Vec<TableCell>,
    },
}

impl TableRow {
    /// The row's cells.
    #[must_use]
    pub fn cells(&self) -> &[TableCell] {
        match self {
            TableRow::Cells(c) | TableRow::Keyed { cells: c, .. } => c,
        }
    }

    /// The row's key, when it has one.
    #[must_use]
    pub fn key(&self) -> Option<&str> {
        match self {
            TableRow::Cells(_) => None,
            TableRow::Keyed { key, .. } => Some(key),
        }
    }
}

/// How a `list` draws its items.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ListStyle {
    /// `-` per item.
    Bullet,
    /// `1.` per item.
    Number,
    /// A cursor; choosing sends `action`.
    Select,
}

/// A log line's level.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LogLevel {
    /// Debug.
    Debug,
    /// Info.
    Info,
    /// Warning.
    Warn,
    /// Error.
    Error,
}

impl LogLevel {
    fn word(self) -> &'static str {
        match self {
            LogLevel::Debug => "debug",
            LogLevel::Info => "info",
            LogLevel::Warn => "warn",
            LogLevel::Error => "error",
        }
    }
}

/// One line of a `stream`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StreamLine {
    /// The line.
    pub text: String,
    /// Its level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<LogLevel>,
    /// When, in epoch ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ts: Option<u64>,
}

/// How a `task` is drawn.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TaskStyle {
    /// A checklist.
    List,
    /// A vertical pipeline.
    Pipeline,
}

/// A button's tone.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ButtonTone {
    /// Ordinary.
    Default,
    /// The one to press.
    Primary,
    /// Destroys something.
    Danger,
}

/// How a `checkbox` or a `choicepicker` is drawn: `select`/`radio` for a
/// choice, `check`/`toggle` for a bool.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FieldStyle {
    /// A choice, as a dropdown.
    Select,
    /// A choice, as radio buttons.
    Radio,
    /// A bool, as a checkbox.
    Check,
    /// A bool, as a switch.
    Toggle,
}

/// What a `textfield` takes (A2UI's `TextField.variant`).
#[non_exhaustive]
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum TextFieldVariant {
    /// One line.
    #[default]
    ShortText,
    /// Several lines.
    LongText,
    /// A number.
    Number,
    /// A line never echoed: a token, a password.
    Obscured,
}

/// A changed file's status in a `files`.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FileStatus {
    /// New.
    Added,
    /// Changed.
    Modified,
    /// Gone.
    Deleted,
    /// Moved.
    Renamed,
}

/// One entry of a `files`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FileEntry {
    /// The path, `/`-separated.
    pub path: String,
    /// How it changed.
    pub status: FileStatus,
    /// Lines added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add: Option<u64>,
    /// Lines removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub del: Option<u64>,
}

fn yes() -> bool {
    true
}

/// What a bound node is. Every variant is a struct variant, named on the
/// wire one by one (the crate's rules).
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type")]
pub enum Component {
    // ── Layout ─────────────────────────────────────────────────────────────
    /// Children left to right.
    #[serde(rename = "row")]
    Row {
        /// The contents.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<Node>,
        /// Cells between children.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<u16>,
        /// Wrap onto the next line when narrow.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        wrap: bool,
        /// The most lines a wrapped row takes.
        #[serde(default, rename = "maxRows", skip_serializing_if = "Option::is_none")]
        max_rows: Option<u32>,
    },
    /// Children top to bottom.
    #[serde(rename = "column")]
    Column {
        /// The contents.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<Node>,
        /// Cells between children.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<u16>,
        /// Wrap when narrow.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        wrap: bool,
        /// The most rows it takes.
        #[serde(default, rename = "maxRows", skip_serializing_if = "Option::is_none")]
        max_rows: Option<u32>,
    },
    /// A titled border around children.
    #[serde(rename = "box")]
    Box {
        /// Its title.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// The contents.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<Node>,
    },
    /// Several views in one place; the selected tab is local to each client.
    #[serde(rename = "tabs")]
    Tabs {
        /// The tabs.
        tabs: Vec<Tab>,
        /// The tab shown first, by key.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<String>,
    },
    /// A titled group that opens and closes, locally to each client.
    #[serde(rename = "collapsible")]
    Collapsible {
        /// Its title.
        title: String,
        /// Whether it starts open.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        open: bool,
        /// The contents.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<Node>,
    },
    /// One line, with an optional label.
    #[serde(rename = "divider")]
    Divider {
        /// Its label.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    /// The old name for `row`/`column` (decision 0002): parses and round-trips,
    /// not in [`CATALOG_IDS`]. Send `row` or `column`.
    #[serde(rename = "stack")]
    Stack {
        /// Which way.
        dir: surface::StackDir,
        /// A heading.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// Whether it starts folded.
        #[serde(default)]
        collapsed: bool,
        /// The contents.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<Node>,
    },
    // ── Text ───────────────────────────────────────────────────────────────
    /// A run of text.
    #[serde(rename = "text")]
    Text {
        /// The text; `spans` replace it when present.
        value: String,
        /// How it is meant.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<TextStyle>,
        /// Inline runs.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        spans: Vec<Span>,
    },
    /// A heading, levels 1 to 3.
    #[serde(rename = "heading")]
    Heading {
        /// Its text.
        text: String,
        /// 1, 2 or 3.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        level: Option<u8>,
    },
    /// A link, opened by the host, which shows the real target.
    #[serde(rename = "link")]
    Link {
        /// What it says.
        label: String,
        /// Where it goes.
        href: String,
    },
    /// Status in a word.
    #[serde(rename = "badge")]
    Badge {
        /// The word.
        text: String,
        /// How it is meant.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<Tone>,
    },
    /// Info, a warning, an error or a success, where the fix is said.
    #[serde(rename = "callout")]
    Callout {
        /// Info, warning, error or success; never neutral.
        tone: Tone,
        /// Its title.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// What it says.
        text: String,
    },
    /// Key-value pairs.
    #[serde(rename = "kv")]
    Kv {
        /// The pairs.
        items: Vec<KvItem>,
        /// Shown when there are none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// Still arriving.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loading: bool,
    },
    /// A snippet.
    #[serde(rename = "code")]
    Code {
        /// The source.
        code: String,
        /// Its language, for highlighting.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
        /// Show line numbers.
        #[serde(
            default,
            rename = "lineNumbers",
            skip_serializing_if = "std::ops::Not::not"
        )]
        line_numbers: bool,
        /// The first line's number.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<u64>,
        /// Lines to highlight, by number.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        highlight: Vec<u64>,
    },
    /// Markdown.
    #[serde(rename = "markdown")]
    Markdown {
        /// The source.
        value: String,
        /// False while it still streams. Absent reads as complete.
        #[serde(default = "yes")]
        complete: bool,
    },
    // ── Data ───────────────────────────────────────────────────────────────
    /// Rows under headers.
    #[serde(rename = "table")]
    Table {
        /// The header row.
        columns: Vec<Column>,
        /// The body.
        #[serde(default)]
        rows: Vec<TableRow>,
        /// What choosing a row sends; the value is its `key`, else its index.
        #[serde(default, rename = "rowAction", skip_serializing_if = "Option::is_none")]
        row_action: Option<ActionId>,
        /// Shown when there are no rows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// Still arriving.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loading: bool,
    },
    /// A list to read or choose from.
    #[serde(rename = "list")]
    List {
        /// The entries.
        items: Vec<ListItem>,
        /// How it is drawn.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<ListStyle>,
        /// What choosing sends; the value is the item's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<ActionId>,
        /// The value the cursor starts on.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<String>,
        /// Shown when there are none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// Still arriving.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loading: bool,
    },
    /// A hierarchy.
    #[serde(rename = "tree")]
    Tree {
        /// The roots.
        nodes: Vec<TreeNode>,
        /// What choosing a node sends; the value is its `id`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<ActionId>,
        /// Shown when there are none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// Still arriving.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loading: bool,
    },
    /// Log lines.
    #[serde(rename = "stream")]
    Stream {
        /// Which channel.
        id: String,
        /// The lines so far.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lines: Vec<StreamLine>,
        /// Shown when there are none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// Still arriving.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loading: bool,
    },
    /// Numbers, drawn (decision 0090).
    #[serde(rename = "chart")]
    Chart {
        /// Which chart.
        kind: ChartKind,
        /// A heading.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// The values' unit.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
        /// The series.
        series: Vec<Series>,
        /// What each value is.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        labels: Vec<String>,
        /// Shown when there are no values.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// Still arriving.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loading: bool,
    },
    /// The number a panel opens on.
    #[serde(rename = "stat")]
    Stat {
        /// What it is.
        label: String,
        /// The value, already formatted.
        value: String,
        /// How it moved: `+12%`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        change: Option<String>,
        /// How it is meant.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<Tone>,
        /// Shown when `value` is empty.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// Still arriving.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loading: bool,
    },
    /// A checklist or a pipeline.
    #[serde(rename = "task")]
    Task {
        /// The entries.
        items: Vec<TaskItem>,
        /// How it is drawn.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<TaskStyle>,
        /// Shown when there are none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// Still arriving.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loading: bool,
    },
    // ── Inputs ─────────────────────────────────────────────────────────────
    /// A button.
    #[serde(rename = "button")]
    Button {
        /// What it says.
        label: String,
        /// What pressing it sends.
        action: ActionId,
        /// How it is meant.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<ButtonTone>,
        /// Shown, but cannot be pressed.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        disabled: bool,
    },
    /// Text typed into the data model at `path` (A2UI `TextField`).
    #[serde(rename = "textfield")]
    TextField {
        /// The data model pointer it writes to; `""` for a literal value.
        #[serde(default)]
        path: String,
        /// What is shown next to it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        /// What it holds now.
        #[serde(default)]
        value: String,
        /// What the empty field says.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
        /// What it takes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        variant: Option<TextFieldVariant>,
        /// How many lines a `longText` is tall.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<u16>,
        /// A regex the whole value must match (A2UI's `validationRegexp`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pattern: Option<String>,
        /// What is wrong with the value, shown under it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        /// A secret (decision 0127): drawn obscured; its press goes to its owner only.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        secret: bool,
    },
    /// A bool in the data model at `path` (A2UI `CheckBox`).
    #[serde(rename = "checkbox")]
    CheckBox {
        /// The data model pointer it writes to; `""` for a literal value.
        #[serde(default)]
        path: String,
        /// What it says.
        label: String,
        /// Checked.
        #[serde(default)]
        value: bool,
        /// A box or a switch.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<FieldStyle>,
    },
    /// One or several values out of a set, in the data model at `path` as a
    /// list (A2UI `ChoicePicker`).
    #[serde(rename = "choicepicker")]
    ChoicePicker {
        /// The data model pointer it writes to; `""` for a literal value.
        #[serde(default)]
        path: String,
        /// What is shown next to it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        /// The offered values.
        options: Vec<Choice>,
        /// The values chosen now.
        #[serde(default)]
        value: Vec<String>,
        /// More than one may be chosen.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        multi: bool,
        /// A dropdown or radio buttons.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<FieldStyle>,
    },
    /// A question: confirm, or pick one.
    #[serde(rename = "question")]
    Question {
        /// What is asked.
        prompt: String,
        /// The offered answers.
        #[serde(default)]
        choices: Vec<Choice>,
        /// More than one may be picked.
        #[serde(default)]
        multi: bool,
        /// An answer outside `choices` is accepted.
        #[serde(default)]
        free: bool,
        /// Used if the deadline passes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<String>,
        /// How long there is to answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deadline_ms: Option<u64>,
    },
    /// Something taking a while; no `total` is a spinner.
    #[serde(rename = "progress")]
    Progress {
        /// What is happening.
        label: String,
        /// How much is done.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        done: Option<u64>,
        /// How much there is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total: Option<u64>,
    },
    // ── Media ──────────────────────────────────────────────────────────────
    /// A picture, inline (decision 0090).
    #[serde(rename = "image")]
    Image {
        /// `image/png`, …
        mime: String,
        /// The bytes, base64.
        data: String,
        /// What it shows, in words.
        alt: String,
        /// A caption.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// Width in pixels.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        w: Option<u32>,
        /// Height in pixels.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        h: Option<u32>,
    },
    /// A grid of colours (decision 0090).
    #[serde(rename = "raster")]
    Raster {
        /// Width, in cells.
        w: u16,
        /// Height, in cells.
        h: u16,
        /// `w * h` colours, row by row, `0xRRGGBB`.
        cells: Vec<u32>,
        /// Row and column names.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        labels: Option<RasterLabels>,
        /// What the colours mean.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        legend: Option<Vec<LegendItem>>,
        /// What it shows, in words.
        alt: String,
    },
    // ── Agent and dev ──────────────────────────────────────────────────────
    /// Changed files; choosing one sends `action` with its path.
    #[serde(rename = "files")]
    Files {
        /// The files.
        files: Vec<FileEntry>,
        /// What choosing sends.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<ActionId>,
        /// Shown when there are none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
        /// Still arriving.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loading: bool,
    },
    /// A change to one file.
    #[serde(rename = "diff")]
    Diff {
        /// The file.
        path: String,
        /// The changed regions.
        #[serde(default)]
        hunks: Vec<Hunk>,
    },
    /// A command, its output, its exit code.
    #[serde(rename = "command")]
    Command {
        /// What was run.
        line: String,
        /// What it printed.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        output: String,
        /// Its exit code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<i32>,
        /// How far along.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<Status>,
    },
    /// A component outside this catalog (decisions 0093, 0123 §7): drawn by a
    /// client that knows its kind, else its fallback, else its props as text.
    #[serde(rename = "custom")]
    Custom {
        /// Its component name, as its own catalog spells it.
        kind: String,
        /// Whatever that renderer needs.
        #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
        props: serde_json::Value,
        /// What to show instead: a catalog node.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fallback: Option<std::boxed::Box<Node>>,
    },
}

impl Component {
    /// The catalog id, as on the wire.
    #[must_use]
    pub fn id(&self) -> &'static str {
        match self {
            Component::Row { .. } => "row",
            Component::Column { .. } => "column",
            Component::Box { .. } => "box",
            Component::Tabs { .. } => "tabs",
            Component::Collapsible { .. } => "collapsible",
            Component::Divider { .. } => "divider",
            Component::Stack { .. } => "stack",
            Component::Text { .. } => "text",
            Component::Heading { .. } => "heading",
            Component::Link { .. } => "link",
            Component::Badge { .. } => "badge",
            Component::Callout { .. } => "callout",
            Component::Kv { .. } => "kv",
            Component::Code { .. } => "code",
            Component::Markdown { .. } => "markdown",
            Component::Table { .. } => "table",
            Component::List { .. } => "list",
            Component::Tree { .. } => "tree",
            Component::Stream { .. } => "stream",
            Component::Chart { .. } => "chart",
            Component::Stat { .. } => "stat",
            Component::Task { .. } => "task",
            Component::Button { .. } => "button",
            Component::TextField { .. } => "textfield",
            Component::CheckBox { .. } => "checkbox",
            Component::ChoicePicker { .. } => "choicepicker",
            Component::Question { .. } => "question",
            Component::Progress { .. } => "progress",
            Component::Image { .. } => "image",
            Component::Raster { .. } => "raster",
            Component::Files { .. } => "files",
            Component::Diff { .. } => "diff",
            Component::Command { .. } => "command",
            Component::Custom { .. } => "custom",
        }
    }
}

/// What is wrong with a catalog node.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CatalogProblem {
    /// A rule the surface library already has: custom namespaced, the raster
    /// and image caps, `alt`.
    #[error(transparent)]
    Surface(#[from] SurfaceError),
    /// A heading level outside 1..=3.
    #[error("heading level {level} is not 1, 2 or 3: use 1 for the top, 3 for the least")]
    HeadingLevel {
        /// The level sent.
        level: u8,
    },
    /// A callout with the neutral tone.
    #[error("a callout's tone is info, warning, error or success: use a `text` for a neutral note")]
    NeutralCallout,
    /// Two tabs with one key.
    #[error("two tabs share the key `{key}`: give each tab its own key")]
    DuplicateTab {
        /// The shared key.
        key: String,
    },
}

/// A catalog node that is not well-formed, with where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogError {
    /// The JSON Pointer to the bad node from the structure's root (`""` is
    /// the root): `/children/2/tabs/0`.
    pub path: String,
    /// The node's catalog id.
    pub component: &'static str,
    /// What is wrong.
    pub problem: CatalogProblem,
}

impl std::fmt::Display for CatalogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let at = if self.path.is_empty() {
            "/"
        } else {
            &self.path
        };
        write!(f, "`{}` at `{at}`: {}", self.component, self.problem)
    }
}

impl std::error::Error for CatalogError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.problem)
    }
}

fn validate_at(node: &Node, path: &str) -> Result<(), CatalogError> {
    let fail = |problem: CatalogProblem| CatalogError {
        path: path.to_owned(),
        component: node.id(),
        problem,
    };
    let children = |children: &[Node], base: &str| -> Result<(), CatalogError> {
        for (i, child) in children.iter().enumerate() {
            validate_at(child, &format!("{base}/children/{i}"))?;
        }
        Ok(())
    };
    match &node.component {
        Component::Row { children: c, .. }
        | Component::Column { children: c, .. }
        | Component::Box { children: c, .. }
        | Component::Collapsible { children: c, .. }
        | Component::Stack { children: c, .. } => children(c, path),
        Component::Tabs { tabs, .. } => {
            let mut seen = std::collections::BTreeSet::new();
            for (i, tab) in tabs.iter().enumerate() {
                let at = format!("{path}/tabs/{i}");
                if !seen.insert(tab.key.as_str()) {
                    return Err(CatalogError {
                        path: at,
                        component: node.id(),
                        problem: CatalogProblem::DuplicateTab {
                            key: tab.key.clone(),
                        },
                    });
                }
                children(&tab.children, &at)?;
            }
            Ok(())
        }
        Component::Heading {
            level: Some(level), ..
        } if !(1..=3).contains(level) => Err(fail(CatalogProblem::HeadingLevel { level: *level })),
        Component::Callout {
            tone: Tone::Neutral,
            ..
        } => Err(fail(CatalogProblem::NeutralCallout)),
        Component::Raster {
            w, h, cells, alt, ..
        } => surface::check_raster(*w, *h, cells, alt).map_err(|e| fail(e.into())),
        Component::Image {
            mime, data, alt, ..
        } => surface::check_image(mime, data, alt).map_err(|e| fail(e.into())),
        Component::Custom { fallback, .. } => fallback
            .as_deref()
            .map_or(Ok(()), |f| validate_at(f, &format!("{path}/fallback"))),
        _ => Ok(()),
    }
}

/// The text form of a bound catalog node (decision 0086): what headless output,
/// `session/read` and stock AG-UI clients show. Plain: no colour, no box
/// drawing. For the kinds the surface library has, the same as
/// [`surface::text_form`].
#[must_use]
pub fn text_form(node: &Node) -> String {
    let lines = |nodes: &[Node]| nodes.iter().map(text_form).collect::<Vec<_>>();
    let titled = |title: Option<&String>, nodes: &[Node]| {
        title
            .cloned()
            .into_iter()
            .chain(lines(nodes))
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    };
    // An empty data kind says so: loading first, then its `empty` text.
    let data =
        |none: bool, empty: &Option<String>, loading: bool, body: String| match (none, loading) {
            (true, true) => "loading...".to_owned(),
            (true, false) => empty.clone().unwrap_or(body),
            _ => body,
        };
    let joined = |v: Vec<String>| v.join("\n");
    match &node.component {
        Component::Row { children, .. } | Component::Column { children, .. } => {
            titled(None, children)
        }
        Component::Box { title, children }
        | Component::Stack {
            title, children, ..
        } => titled(title.as_ref(), children),
        Component::Collapsible {
            title, children, ..
        } => titled(Some(title), children),
        Component::Tabs { tabs, .. } => joined(
            tabs.iter()
                .map(|t| titled(Some(&t.label), &t.children))
                .collect(),
        ),
        Component::Divider { label } => label
            .as_ref()
            .map_or_else(|| "---".to_owned(), |l| format!("--- {l} ---")),
        Component::Text { value, spans, .. } => {
            if spans.is_empty() {
                value.clone()
            } else {
                spans.iter().map(|s| s.text.as_str()).collect()
            }
        }
        Component::Badge { text, .. } => format!("[{text}]"),
        Component::Heading { text, .. } => text.clone(),
        Component::Link { label, href } => format!("{label} ({href})"),
        Component::Callout { tone, title, text } => {
            let tone = serde_json::to_value(tone)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            match title {
                Some(t) => format!("{tone}: {t}\n{text}"),
                None => format!("{tone}: {text}"),
            }
        }
        Component::Kv {
            items,
            empty,
            loading,
        } => data(
            items.is_empty(),
            empty,
            *loading,
            joined(
                items
                    .iter()
                    .map(|i| format!("{}: {}", i.label, i.value))
                    .collect(),
            ),
        ),
        Component::Code { code, .. } => code.clone(),
        Component::Markdown { value, .. } => value.clone(),
        Component::Table {
            columns,
            rows,
            empty,
            loading,
            ..
        } => {
            let mut out = columns
                .iter()
                .map(Column::title)
                .collect::<Vec<_>>()
                .join(" | ");
            for row in rows {
                out.push('\n');
                out.push_str(
                    &row.cells()
                        .iter()
                        .map(TableCell::text)
                        .collect::<Vec<_>>()
                        .join(" | "),
                );
            }
            data(rows.is_empty(), empty, *loading, out)
        }
        Component::List {
            items,
            style,
            empty,
            loading,
            ..
        } => data(
            items.is_empty(),
            empty,
            *loading,
            joined(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        let mark = match style {
                            Some(ListStyle::Bullet) => "- ".to_owned(),
                            Some(ListStyle::Number) => format!("{}. ", i + 1),
                            _ => String::new(),
                        };
                        match &item.detail {
                            Some(d) => format!("{mark}{} ({d})", item.label),
                            None => format!("{mark}{}", item.label),
                        }
                    })
                    .collect(),
            ),
        ),
        Component::Tree {
            nodes,
            empty,
            loading,
            ..
        } => data(
            nodes.is_empty(),
            empty,
            *loading,
            joined(nodes.iter().map(|n| n.label.clone()).collect()),
        ),
        Component::Stream {
            id,
            lines,
            empty,
            loading,
        } => {
            let body = if lines.is_empty() {
                format!("<stream {id}>")
            } else {
                joined(
                    lines
                        .iter()
                        .map(|l| match l.level {
                            Some(level) => format!("[{}] {}", level.word(), l.text),
                            None => l.text.clone(),
                        })
                        .collect(),
                )
            };
            data(lines.is_empty(), empty, *loading, body)
        }
        Component::Chart {
            kind,
            title,
            unit,
            series,
            labels,
            empty,
            loading,
        } => {
            let as_surface = crate::Surface::new(crate::SurfaceKind::Chart {
                kind: *kind,
                title: title.clone(),
                unit: unit.clone(),
                series: series.clone(),
                labels: labels.clone(),
            });
            data(
                series.iter().all(|s| s.values.is_empty()),
                empty,
                *loading,
                surface::text_form(&as_surface),
            )
        }
        Component::Stat {
            label,
            value,
            change,
            empty,
            loading,
            ..
        } => {
            let shown = match (value.is_empty(), loading) {
                (true, true) => "loading...".to_owned(),
                (true, false) => empty.clone().unwrap_or_default(),
                _ => value.clone(),
            };
            match change {
                Some(c) if !value.is_empty() => format!("{label}: {shown} ({c})"),
                _ => format!("{label}: {shown}"),
            }
        }
        Component::Task {
            items,
            empty,
            loading,
            ..
        } => data(
            items.is_empty(),
            empty,
            *loading,
            joined(
                items
                    .iter()
                    .map(|i| format!("[{:?}] {}", i.status, i.label))
                    .collect(),
            ),
        ),
        Component::Button { label, .. } => format!("[{label}]"),
        Component::TextField {
            label,
            value,
            variant,
            secret,
            ..
        } => {
            let shown =
                if (*secret || *variant == Some(TextFieldVariant::Obscured)) && !value.is_empty() {
                    "•••".to_owned()
                } else {
                    value.clone()
                };
            match label {
                Some(l) => format!("{l}: {shown}"),
                None => shown,
            }
        }
        Component::CheckBox { label, value, .. } => {
            format!("[{}] {label}", if *value { "x" } else { " " })
        }
        Component::ChoicePicker {
            label,
            options,
            value,
            ..
        } => {
            let chosen = options
                .iter()
                .filter(|o| value.contains(&o.value))
                .map(|o| o.label.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            match label {
                Some(l) => format!("{l}: {chosen}"),
                None => chosen,
            }
        }
        Component::Question {
            prompt, choices, ..
        } => {
            let choices = choices
                .iter()
                .map(|c| c.label.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("{prompt} [{choices}]")
        }
        Component::Progress { label, done, total } => match (done, total) {
            (Some(done), Some(total)) => format!("{label} {done}/{total}"),
            _ => label.clone(),
        },
        Component::Image { alt, .. } | Component::Raster { alt, .. } => alt.clone(),
        Component::Files {
            files,
            empty,
            loading,
            ..
        } => data(
            files.is_empty(),
            empty,
            *loading,
            joined(
                files
                    .iter()
                    .map(|f| {
                        let mark = match f.status {
                            FileStatus::Added => 'A',
                            FileStatus::Modified => 'M',
                            FileStatus::Deleted => 'D',
                            FileStatus::Renamed => 'R',
                        };
                        let mut line = format!("{mark} {}", f.path);
                        if let Some(add) = f.add {
                            line.push_str(&format!(" +{add}"));
                        }
                        if let Some(del) = f.del {
                            line.push_str(&format!(" -{del}"));
                        }
                        line
                    })
                    .collect(),
            ),
        ),
        Component::Diff { path, hunks } => format!("{path} ({} hunks)", hunks.len()),
        Component::Command {
            line, output, exit, ..
        } => {
            let mut out = vec![format!("$ {line}")];
            if !output.is_empty() {
                out.push(output.trim_end_matches('\n').to_owned());
            }
            if let Some(code) = exit {
                out.push(format!("exit {code}"));
            }
            joined(out)
        }
        Component::Custom {
            props, fallback, ..
        } => fallback
            .as_deref()
            .map_or_else(|| surface::props_text(props), text_form),
    }
}
