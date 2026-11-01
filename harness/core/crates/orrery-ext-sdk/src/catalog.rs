//! Build a structure over the catalog `orrery/1` in code (decisions 0092,
//! 0094), instead of writing its JSON by hand.
//!
//! One function per catalog id, its required props as arguments; every other
//! prop is a method. A wrong id or a wrong prop is a compile error; a wrong
//! value (a heading level 4, a neutral callout) is the host's refusal, naming
//! the JSON path. The result is a plain [`serde_json::Value`] for
//! [`structure`](crate::structure) or a `[[provides.components]]` file.
//!
//! ```
//! use orrery_ext_sdk::catalog::{self as c, data, each, Format};
//! use serde_json::Value;
//!
//! let ci: Value = c::column()
//!     .child(c::text("${/workflow} · ${/status}"))
//!     .child(c::badge("${/failed} failed").tone(data("/failed").gt(0).then("error").otherwise("success")))
//!     .child(
//!         c::table(["job", "took"])
//!             .rows(each("/runs", [data("/name"), data("/ms").format(Format::Duration)]))
//!             .empty("No runs yet"),
//!     )
//!     .child(c::button("Rerun", "rerun").visible(data("/failed").gt(0)))
//!     .into();
//! assert_eq!(ci["children"][0]["type"], "text");
//! ```
//!
//! ```compile_fail
//! // `level` is a heading's prop, not a text's.
//! let _ = orrery_ext_sdk::catalog::text("x").level(2);
//! ```
//!
//! Values are `impl Into<Value>`: a literal, a [`Binding`], a node, or a
//! `json!` for a nested shape (a form field, a chart series, a keyed row);
//! nodes and bindings serialize, so they go inside `json!` as they are.
//!
//! Why not typed structs: `orrery_proto::catalog` has no room for a binding
//! in a value, and a parallel `Bindable<T>` tree would repeat its 32 types.
//! Ids and props are what a typo hits, and those are checked here.

use serde::Serialize;
use serde_json::{Map, Value};

/// A binding (decision 0092 §2): a value read from the data, formatted,
/// compared, or choosing between two values. Start one with [`data`],
/// [`all`] or [`any`].
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Binding(Map<String, Value>);

/// How a bound value is shown (`format`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Milliseconds: `450ms`, `1m 05s`.
    Duration,
    /// Bytes, 1024-based: `1.2 KB`.
    Bytes,
    /// `1,234,567.5`.
    Number,
    /// A fraction: `0.42` is `42%`.
    Percent,
    /// Unix milliseconds: `3m ago`.
    Relative,
    /// Unix milliseconds: `2026-10-31 14:05`, UTC.
    Date,
}

impl Format {
    fn as_str(self) -> &'static str {
        match self {
            Self::Duration => "duration",
            Self::Bytes => "bytes",
            Self::Number => "number",
            Self::Percent => "percent",
            Self::Relative => "relative",
            Self::Date => "date",
        }
    }
}

/// The value at `pointer` (RFC 6901), `{"$data": pointer}`. Inside [`each`]
/// the pointer is relative to the item. With no op it is a truthiness
/// condition.
#[must_use]
pub fn data(pointer: &str) -> Binding {
    Binding(Map::from_iter([("$data".to_owned(), Value::from(pointer))]))
}

/// True when every condition holds (`all`); an empty list is true.
#[must_use]
pub fn all(conditions: impl IntoIterator<Item = impl Into<Value>>) -> Binding {
    combine("all", conditions)
}

/// True when one condition holds (`any`); an empty list is false.
#[must_use]
pub fn any(conditions: impl IntoIterator<Item = impl Into<Value>>) -> Binding {
    combine("any", conditions)
}

fn combine(op: &str, conditions: impl IntoIterator<Item = impl Into<Value>>) -> Binding {
    let list = conditions.into_iter().map(Into::into).collect();
    Binding(Map::from_iter([(op.to_owned(), Value::Array(list))]))
}

/// One copy of `template` per item of the array at `pointer`: nodes for
/// `children`, rows for a table, tabs, items. A missing array is empty.
#[must_use]
pub fn each(pointer: &str, template: impl Into<Value>) -> Value {
    Value::Object(Map::from_iter([
        ("$data".to_owned(), Value::from(pointer)),
        ("each".to_owned(), template.into()),
    ]))
}

impl Binding {
    fn with(mut self, key: &str, v: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), v.into());
        self
    }
    /// `format`: how the value is shown.
    #[must_use]
    pub fn format(self, format: Format) -> Self {
        self.with("format", format.as_str())
    }
    /// Holds when the value equals `v` (numbers by value).
    #[must_use]
    pub fn eq(self, v: impl Into<Value>) -> Self {
        self.with("eq", v)
    }
    /// Holds when the value differs from `v`.
    #[must_use]
    pub fn ne(self, v: impl Into<Value>) -> Self {
        self.with("ne", v)
    }
    /// Holds when the value is greater (two numbers or two strings).
    #[must_use]
    pub fn gt(self, v: impl Into<Value>) -> Self {
        self.with("gt", v)
    }
    /// Greater or equal.
    #[must_use]
    pub fn ge(self, v: impl Into<Value>) -> Self {
        self.with("ge", v)
    }
    /// Less.
    #[must_use]
    pub fn lt(self, v: impl Into<Value>) -> Self {
        self.with("lt", v)
    }
    /// Less or equal.
    #[must_use]
    pub fn le(self, v: impl Into<Value>) -> Self {
        self.with("le", v)
    }
    /// `in`: holds when the value is one of these literals.
    #[must_use]
    pub fn one_of(self, values: impl IntoIterator<Item = impl Into<Value>>) -> Self {
        let list: Vec<Value> = values.into_iter().map(Into::into).collect();
        self.with("in", list)
    }
    /// `empty`: holds when the value is (`true`) or is not (`false`) empty.
    #[must_use]
    pub fn empty(self, is: bool) -> Self {
        self.with("empty", is)
    }
    /// `then`: the value while the condition holds.
    #[must_use]
    pub fn then(self, v: impl Into<Value>) -> Self {
        self.with("then", v)
    }
    /// `else`: the value otherwise; absent is `null`.
    #[must_use]
    pub fn otherwise(self, v: impl Into<Value>) -> Self {
        self.with("else", v)
    }
}

impl From<Binding> for Value {
    fn from(b: Binding) -> Self {
        Self::Object(b.0)
    }
}

/// `children` and `child` on the ids that hold nodes.
macro_rules! children {
    () => {
        /// `children`: an array of nodes, or an [`each`].
        #[must_use]
        pub fn children(self, v: impl Into<Value>) -> Self {
            self.set("children", v)
        }
        /// Append one node to `children`.
        #[must_use]
        pub fn child(mut self, node: impl Into<Value>) -> Self {
            let list = self
                .0
                .entry("children")
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(list) = list {
                list.push(node.into());
            }
            self
        }
    };
}

macro_rules! catalog {
    ($(
        $(#[$doc:meta])*
        $fn:ident -> $Ty:ident = $id:literal ($($req:ident = $rkey:literal),*) {$($opt:ident = $okey:literal),*} $($kids:ident)?;
    )*) => {$(
        $(#[$doc])*
        #[must_use]
        pub fn $fn($($req: impl Into<Value>),*) -> $Ty {
            #[allow(unused_mut)]
            let mut m = Map::new();
            m.insert("type".to_owned(), Value::from($id));
            $( m.insert($rkey.to_owned(), $req.into()); )*
            $Ty(m)
        }

        #[doc = concat!("A `", $id, "` node, from [`", stringify!($fn), "`]. Into a `Value` with `.into()`.")]
        #[derive(Clone, Debug, PartialEq, Serialize)]
        #[serde(transparent)]
        pub struct $Ty(Map<String, Value>);

        impl $Ty {
            fn set(mut self, key: &str, v: impl Into<Value>) -> Self {
                self.0.insert(key.to_owned(), v.into());
                self
            }
            $(
                #[doc = concat!("`", $okey, "`.")]
                #[must_use]
                pub fn $opt(self, v: impl Into<Value>) -> Self {
                    self.set($okey, v)
                }
            )*
            /// `key`: a stable handle for the client's local state.
            #[must_use]
            pub fn key(self, v: impl Into<Value>) -> Self {
                self.set("key", v)
            }
            /// `weight`: its share of the space inside a `row` or `column`.
            #[must_use]
            pub fn weight(self, v: impl Into<Value>) -> Self {
                self.set("weight", v)
            }
            /// `visible`: a condition; false drops the node.
            #[must_use]
            pub fn visible(self, v: impl Into<Value>) -> Self {
                self.set("visible", v)
            }
            $( $kids!(); )?
        }

        impl From<$Ty> for Value {
            fn from(n: $Ty) -> Self {
                Self::Object(n.0)
            }
        }

    )*};
}

catalog! {
    /// `row`: children left to right.
    row -> Row = "row" () { gap = "gap", wrap = "wrap", max_rows = "maxRows" } children;
    /// `column`: children top to bottom.
    column -> Column = "column" () { gap = "gap", wrap = "wrap", max_rows = "maxRows" } children;
    /// `box`: a titled border around children.
    box_ -> BoxNode = "box" () { title = "title" } children;
    /// `tabs`: `[{key, label, children}]`, or an [`each`].
    tabs -> Tabs = "tabs" (tabs = "tabs") { selected = "selected" };
    /// `collapsible`: a titled group that opens and closes.
    collapsible -> Collapsible = "collapsible" (title = "title") { open = "open" } children;
    /// `divider`: one line.
    divider -> Divider = "divider" () { label = "label" };
    /// `text`: a value, or `"${/ptr}"` to put data in.
    text -> Text = "text" (value = "value") { style = "style", spans = "spans" };
    /// `heading`: level 1, 2 or 3.
    heading -> Heading = "heading" (text = "text") { level = "level" };
    /// `link`: opened by the host only.
    link -> Link = "link" (label = "label", href = "href") {};
    /// `badge`: `[text]`.
    badge -> Badge = "badge" (text = "text") { tone = "tone" };
    /// `callout`: tone `info`, `warning`, `error` or `success`.
    callout -> Callout = "callout" (tone = "tone", text = "text") { title = "title" };
    /// `kv`: `[{label, value}]`, both strings.
    kv -> Kv = "kv" (items = "items") { empty = "empty", loading = "loading" };
    /// `code`: source, with a language.
    code -> Code = "code" (code = "code") { language = "language", line_numbers = "lineNumbers", start = "start", highlight = "highlight" };
    /// `markdown`: its source.
    markdown -> Markdown = "markdown" (value = "value") { complete = "complete" };
    /// `table`: `columns` titles or `[{title, align, priority}]`; rows `[cell…]` or `{key, cells}`.
    table -> Table = "table" (columns = "columns") { rows = "rows", row_action = "rowAction", empty = "empty", loading = "loading" };
    /// `list`: `[{value, label, detail, disabled}]`.
    list -> List = "list" (items = "items") { style = "style", action = "action", selected = "selected", empty = "empty", loading = "loading" };
    /// `tree`: `[{label, id, expanded, children}]`.
    tree -> Tree = "tree" (nodes = "nodes") { action = "action", empty = "empty", loading = "loading" };
    /// `stream`: log lines on channel `id`.
    stream -> Stream = "stream" (id = "id") { lines = "lines", empty = "empty", loading = "loading" };
    /// `chart`: a kind and `[{label, values}]`.
    chart -> Chart = "chart" (kind = "kind", series = "series") { labels = "labels", title = "title", unit = "unit", empty = "empty", loading = "loading" };
    /// `stat`: a label and a value, already a string.
    stat -> Stat = "stat" (label = "label", value = "value") { change = "change", tone = "tone", empty = "empty", loading = "loading" };
    /// `task`: `[{id, label, status}]`.
    task -> Task = "task" (items = "items") { style = "style", empty = "empty", loading = "loading" };
    /// `button`: pressing sends `action`.
    button -> Button = "button" (label = "label", action = "action") { tone = "tone", disabled = "disabled" };
    /// `form`: fields and a submit label.
    form -> Form = "form" (fields = "fields", submit = "submit") { action = "action" };
    /// `textarea`: its text goes under `name`.
    textarea -> Textarea = "textarea" (name = "name", action = "action") { label = "label", placeholder = "placeholder", rows = "rows", value = "value" };
    /// `question`: confirm, or pick one.
    question -> Question = "question" (prompt = "prompt") { choices = "choices", multi = "multi", free = "free", default_value = "default", deadline_ms = "deadline_ms" };
    /// `progress`: no `total` is a spinner.
    progress -> Progress = "progress" (label = "label") { done = "done", total = "total" };
    /// `image`: base64 bytes and the words for them.
    image -> Image = "image" (mime = "mime", data = "data", alt = "alt") { title = "title", w = "w", h = "h" };
    /// `raster`: `w * h` colours `0xRRGGBB`.
    raster -> Raster = "raster" (w = "w", h = "h", cells = "cells", alt = "alt") { labels = "labels", legend = "legend" };
    /// `files`: `[{path, status, add, del}]`.
    files -> Files = "files" (files = "files") { action = "action", empty = "empty", loading = "loading" };
    /// `diff`: a path and its hunks.
    diff -> Diff = "diff" (path = "path") { hunks = "hunks" };
    /// `command`: a line, its output and exit.
    command -> Command = "command" (line = "line") { output = "output", exit = "exit", status = "status" };
    /// `custom`: `<ext>.<name>`, drawn only by a client that knows it.
    custom -> Custom = "custom" (kind = "kind") { props = "props", fallback = "fallback" };
}
