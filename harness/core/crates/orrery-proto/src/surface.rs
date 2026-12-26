//! The surface vocabulary: what a tool says it produced, before anybody decides
//! how to draw it.
//!
//! A surface is a *description*, not a rendering. The same `diff` is a side-by-side
//! pane in the desktop app, a coloured unified hunk in the terminal client and plain text
//! in a log, and the tool that produced it knows about none of that. Fifteen
//! variants cover it; anything else is [`SurfaceKind::Custom`]. A client with
//! no renderer for a custom surface draws its fallback when it carries one, and
//! its payload as text otherwise (decision 0086), so it still shows something
//! true.
//!
//! Every tagged enum here uses **struct variants**, without exception. Internal
//! tagging cannot be applied to a newtype variant wrapping a non-map, which
//! would break CBOR — see the round-trip test.

use serde::{Deserialize, Serialize};

use crate::ids::SurfaceId;

/// A surface that is not well-formed.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SurfaceError {
    /// `custom.kind` was not `<ext>.<name>`.
    #[error(
        "custom surface kind `{kind}` is not namespaced: expected `<ext>.<name>`, \
         so that two extensions cannot claim the same renderer"
    )]
    UnnamespacedCustomKind {
        /// The offending kind.
        kind: String,
    },
    /// A `raster` larger than [`RASTER_MAX_W`] × [`RASTER_MAX_H`].
    #[error(
        "raster is {w}×{h} cells, over the {RASTER_MAX_W}×{RASTER_MAX_H} cap: \
         scale it down, or send it as an `image`"
    )]
    RasterTooLarge {
        /// Its width.
        w: u16,
        /// Its height.
        h: u16,
    },
    /// A `raster` whose `cells` is not `w * h` long.
    #[error(
        "raster is {w}×{h} but carries {cells} cells: send exactly `w * h` cells, \
         row by row, one packed 0xRRGGBB each"
    )]
    RasterCellCount {
        /// Its width.
        w: u16,
        /// Its height.
        h: u16,
        /// How many cells it carries.
        cells: usize,
    },
    /// A `raster` or an `image` with an empty `alt`.
    #[error(
        "{kind} has no `alt`: say in a few words what it shows, since a client \
         that cannot draw it shows `alt` instead"
    )]
    MissingAlt {
        /// `raster` or `image`.
        kind: &'static str,
    },
    /// An `image` whose `mime` is not `image/*`.
    #[error(
        "image mime `{mime}` is not an image type: send `image/png`, `image/jpeg`, \
         `image/gif` or `image/webp`"
    )]
    ImageMime {
        /// The offending mime.
        mime: String,
    },
    /// An `image` whose `data` is not base64.
    #[error(
        "image data is not base64: send the file's bytes inline, base64-encoded; \
         a path or a URL is never read"
    )]
    ImageNotBase64,
    /// An `image` over [`IMAGE_MAX_BYTES`] once decoded.
    #[error(
        "image is {bytes} bytes, over the {IMAGE_MAX_BYTES}-byte cap (decision 0050): \
         resize or recompress it"
    )]
    ImageTooLarge {
        /// Its decoded size.
        bytes: usize,
    },
}

/// The widest a [`SurfaceKind::Raster`] may be, in cells.
pub const RASTER_MAX_W: u16 = 64;
/// The tallest a [`SurfaceKind::Raster`] may be, in cells.
pub const RASTER_MAX_H: u16 = 32;
/// The most an [`SurfaceKind::Image`] may hold, decoded (decision 0050).
pub const IMAGE_MAX_BYTES: usize = 5 * 1024 * 1024;

/// How far along whatever produced this surface is.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Not started.
    Pending,
    /// In flight; more patches are coming.
    Running,
    /// Finished, successfully.
    Done,
    /// Finished, unsuccessfully.
    Failed,
    /// Stopped before it finished.
    Cancelled,
}

/// A hint about how a run of text is meant, never a colour.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TextStyle {
    /// Ordinary prose.
    Plain,
    /// Secondary: a count, a path, a timing.
    Muted,
    /// Worth noticing.
    Emphasis,
    /// Monospace: an identifier, a command.
    Code,
    /// Something went wrong.
    Error,
    /// Something went right.
    Success,
    /// Something might go wrong.
    Warning,
}

/// One cell of a [`SurfaceKind::Table`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Cell {
    /// The cell's text, already formatted by whoever knows the units.
    pub text: String,
    /// How it is meant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<TextStyle>,
}

/// One node of a [`SurfaceKind::Tree`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TreeNode {
    /// What to show.
    pub label: String,
    /// A stable handle, when the client needs to address this node: what a
    /// catalog `tree`'s action sends. Also read as `value` (decision 0094),
    /// always written as `id`.
    #[serde(default, alias = "value", skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Whether the node starts open. Absent reads as closed (decision 0094).
    #[serde(default)]
    pub expanded: bool,
    /// Its children. A leaf has none.
    #[serde(default)]
    pub children: Vec<TreeNode>,
}

/// What a line of a diff is.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DiffLineKind {
    /// Unchanged.
    Context,
    /// Added.
    Add,
    /// Removed.
    Remove,
}

/// One line inside a [`Hunk`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DiffLine {
    /// Added, removed or unchanged.
    pub kind: DiffLineKind,
    /// The line itself, without its leading marker.
    pub text: String,
}

/// One changed region of a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Hunk {
    /// First line of the region in the old file, 1-based.
    pub old_start: u64,
    /// How many lines it covered.
    pub old_lines: u64,
    /// First line of the region in the new file, 1-based.
    pub new_start: u64,
    /// How many lines it covers.
    pub new_lines: u64,
    /// The lines.
    #[serde(default)]
    pub lines: Vec<DiffLine>,
}

/// One entry of a [`SurfaceKind::Task`] list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TaskItem {
    /// A stable handle, so a patch can update one item. Absent reads as
    /// empty (a catalog `task` names none, decision 0094).
    #[serde(default)]
    pub id: String,
    /// What to show.
    pub label: String,
    /// How far along it is.
    pub status: Status,
}

/// One option of a [`SurfaceKind::Question`] or of a choice [`Field`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Choice {
    /// What is sent back on selection.
    pub value: String,
    /// What is shown.
    pub label: String,
}

/// What a [`Field`] collects.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum FieldKind {
    /// A line of text.
    Text {},
    /// A line of text that must not be echoed, logged or stored.
    Secret {},
    /// A number, collected as text and parsed by whoever declared the field.
    Number {},
    /// A checkbox.
    Bool {},
    /// One of a fixed set.
    Choice {
        /// The options.
        choices: Vec<Choice>,
    },
}

/// One input of a [`SurfaceKind::Form`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Field {
    /// The key this field's value is submitted under.
    pub name: String,
    /// What is shown next to it.
    pub label: String,
    /// What it collects.
    pub kind: FieldKind,
    /// Whether the form can be submitted without it.
    pub required: bool,
    /// What it starts as.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

/// Which way a [`SurfaceKind::Stack`] lays its children out.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StackDir {
    /// Left to right.
    Row,
    /// Top to bottom.
    Column,
}

/// Which chart a [`SurfaceKind::Chart`] is (decision 0090).
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ChartKind {
    /// One value per label, across.
    Bars,
    /// One value per label, upright (a histogram).
    Columns,
    /// Parts of a whole per label.
    Stacked,
    /// One or more series over the labels.
    Line,
    /// A line, filled under.
    Area,
    /// Points: `values` read as x, y pairs.
    Scatter,
    /// One series in one row, no axes.
    Sparkline,
    /// Parts of one whole, with a legend.
    Donut,
    /// One value against its maximum.
    Gauge,
}

/// One series of a [`SurfaceKind::Chart`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Series {
    /// What it is, in the legend.
    pub label: String,
    /// Its values, one per label (x, y pairs for `scatter`).
    #[serde(default)]
    pub values: Vec<f64>,
}

/// The names of a [`SurfaceKind::Raster`]'s rows and columns.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RasterLabels {
    /// One per row, top first.
    #[serde(default)]
    pub rows: Vec<String>,
    /// Column names, left first; may be fewer than the columns (ends only).
    #[serde(default)]
    pub cols: Vec<String>,
}

/// One step of a [`SurfaceKind::Raster`]'s legend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LegendItem {
    /// The colour, packed `0xRRGGBB`.
    pub colour: u32,
    /// What it means.
    pub label: String,
}

/// What a surface *is*.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum SurfaceKind {
    /// A run of text.
    Text {
        /// The text.
        value: String,
        /// How it is meant.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<TextStyle>,
    },
    /// Rows under headers.
    Table {
        /// The header row.
        columns: Vec<String>,
        /// The body. Every row is expected to be `columns.len()` long.
        #[serde(default)]
        rows: Vec<Vec<Cell>>,
    },
    /// A hierarchy.
    Tree {
        /// The roots.
        #[serde(default)]
        nodes: Vec<TreeNode>,
    },
    /// A change to one file.
    Diff {
        /// The file.
        path: String,
        /// The changed regions.
        #[serde(default)]
        hunks: Vec<Hunk>,
    },
    /// Something taking a while. `done`/`total` absent means indeterminate.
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
    /// An append-only channel. The content arrives as
    /// [`SurfacePatch::Append`], which is the hot path.
    Stream {
        /// Which channel: `stdout`, `stderr`, a log name.
        id: String,
    },
    /// A checklist.
    Task {
        /// The entries.
        #[serde(default)]
        items: Vec<TaskItem>,
    },
    /// A question the run is blocked on.
    Question {
        /// What is being asked.
        prompt: String,
        /// The offered answers.
        #[serde(default)]
        choices: Vec<Choice>,
        /// Whether more than one may be picked.
        multi: bool,
        /// Whether an answer outside `choices` is accepted.
        free: bool,
        /// What is used if the deadline passes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<String>,
        /// How long there is to answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deadline_ms: Option<u64>,
    },
    /// Several values collected at once.
    Form {
        /// The inputs.
        #[serde(default)]
        fields: Vec<Field>,
        /// The submit button's label.
        submit: String,
    },
    /// Other surfaces, arranged.
    Stack {
        /// Which way.
        dir: StackDir,
        /// An optional heading.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// Whether it starts folded.
        collapsed: bool,
        /// The contents.
        #[serde(default)]
        children: Vec<Surface>,
    },
    /// Markdown. `complete` is false while it is still streaming, so a client
    /// knows not to trust a half-open code fence.
    Markdown {
        /// The source.
        value: String,
        /// Whether the last patch has arrived.
        complete: bool,
    },
    /// Anything an extension brought its own renderer for.
    Custom {
        /// `<ext>.<name>`, so two extensions cannot claim one renderer.
        kind: String,
        /// Whatever that renderer needs.
        payload: serde_json::Value,
        /// What to show instead, for a client that has no such renderer:
        /// core kinds only. Without one, a client draws the payload as text,
        /// one `key value` line each (decision 0086).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fallback: Option<Box<Surface>>,
    },
    /// Numbers, drawn (decision 0090). Its text form is its values.
    Chart {
        /// Which chart.
        kind: ChartKind,
        /// A heading.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// The values' unit: `ms`, `%`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
        /// The series.
        series: Vec<Series>,
        /// What each value is, in order.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        labels: Vec<String>,
    },
    /// A grid of colours, at most [`RASTER_MAX_W`] × [`RASTER_MAX_H`]
    /// (decision 0090). Its text form is `alt`.
    Raster {
        /// Its width, in cells.
        w: u16,
        /// Its height, in cells.
        h: u16,
        /// `w * h` colours, row by row, each packed `0xRRGGBB`.
        cells: Vec<u32>,
        /// The names of its rows and columns.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        labels: Option<RasterLabels>,
        /// What its colours mean, in order.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        legend: Option<Vec<LegendItem>>,
        /// What it shows, in words: drawn where it cannot be.
        alt: String,
    },
    /// A picture, inline and never a path (decision 0090), under decision
    /// 0050's limits. Its text form is `alt`.
    Image {
        /// `image/png`, `image/jpeg`, …
        mime: String,
        /// The file's bytes, base64.
        data: String,
        /// What it shows, in words: drawn where it cannot be.
        alt: String,
        /// A caption.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// Its width in pixels, when known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        w: Option<u32>,
        /// Its height in pixels, when known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        h: Option<u32>,
    },
}

impl SurfaceKind {
    /// Check what can be checked without knowing the client.
    ///
    /// `custom.kind` is namespaced; a `raster` fits its cap and carries
    /// `w * h` cells; an `image` is `image/*`, base64 and under
    /// [`IMAGE_MAX_BYTES`] decoded; both have an `alt`. It recurses into
    /// `stack.children` and `custom.fallback`.
    ///
    /// Deliberately *not* checked here: a `question` with a `deadline_ms` and
    /// no `default` is an error only when nobody is attending the session, and
    /// this crate does not know whether anybody is. That rule belongs to the
    /// surface differ (plan 09).
    ///
    /// # Errors
    ///
    /// [`SurfaceError`] describing the first problem found.
    pub fn validate(&self) -> Result<(), SurfaceError> {
        match self {
            SurfaceKind::Custom { kind, fallback, .. } => {
                check_custom_kind(kind)?;
                fallback.as_deref().map_or(Ok(()), Surface::validate)
            }
            SurfaceKind::Raster {
                w, h, cells, alt, ..
            } => check_raster(*w, *h, cells, alt),
            SurfaceKind::Image {
                mime, data, alt, ..
            } => check_image(mime, data, alt),
            SurfaceKind::Stack { children, .. } => {
                for child in children {
                    child.validate()?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

/// `custom.kind` is `<ext>.<name>`. Shared with the catalog (`catalog.rs`).
pub(crate) fn check_custom_kind(kind: &str) -> Result<(), SurfaceError> {
    let namespaced = kind
        .split_once('.')
        .is_some_and(|(ext, name)| !ext.is_empty() && !name.is_empty());
    if namespaced {
        Ok(())
    } else {
        Err(SurfaceError::UnnamespacedCustomKind {
            kind: kind.to_owned(),
        })
    }
}

/// A raster fits its cap, carries `w * h` cells and has an `alt`.
pub(crate) fn check_raster(w: u16, h: u16, cells: &[u32], alt: &str) -> Result<(), SurfaceError> {
    if w > RASTER_MAX_W || h > RASTER_MAX_H {
        return Err(SurfaceError::RasterTooLarge { w, h });
    }
    if cells.len() != usize::from(w) * usize::from(h) {
        return Err(SurfaceError::RasterCellCount {
            w,
            h,
            cells: cells.len(),
        });
    }
    if alt.trim().is_empty() {
        return Err(SurfaceError::MissingAlt { kind: "raster" });
    }
    Ok(())
}

/// An image is `image/*`, base64, under [`IMAGE_MAX_BYTES`] and has an `alt`.
pub(crate) fn check_image(mime: &str, data: &str, alt: &str) -> Result<(), SurfaceError> {
    if mime.strip_prefix("image/").is_none_or(str::is_empty) {
        return Err(SurfaceError::ImageMime {
            mime: mime.to_owned(),
        });
    }
    let bytes = base64_len(data).ok_or(SurfaceError::ImageNotBase64)?;
    if bytes > IMAGE_MAX_BYTES {
        return Err(SurfaceError::ImageTooLarge { bytes });
    }
    if alt.trim().is_empty() {
        return Err(SurfaceError::MissingAlt { kind: "image" });
    }
    Ok(())
}

/// The text form of a payload or props with no text rule of their own
/// (decision 0086): one `key value` line per key, strings unquoted; the same in
/// every client.
#[must_use]
pub fn props_text(props: &serde_json::Value) -> String {
    match props {
        serde_json::Value::Object(map) => {
            // Sorted, so the order is the same whatever serde_json's features.
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            keys.into_iter()
                .map(|k| match &map[k] {
                    serde_json::Value::String(s) => format!("{k} {s}"),
                    other => format!("{k} {other}"),
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The text form of a surface (decision 0086): what `orrery run -p`, `--json`,
/// `session/read` and stock AG-UI clients show where nothing draws. The same in
/// every client; not stored.
///
/// Deliberately plain: if the only way a fallback reads as useful is with
/// colour and box-drawing, it is not a fallback.
#[must_use]
pub fn text_form(surface: &Surface) -> String {
    match &surface.kind {
        SurfaceKind::Text { value, .. } | SurfaceKind::Markdown { value, .. } => value.clone(),
        SurfaceKind::Table { columns, rows } => {
            let mut out = columns.join(" | ");
            for row in rows {
                out.push('\n');
                out.push_str(
                    &row.iter()
                        .map(|c| c.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" | "),
                );
            }
            out
        }
        SurfaceKind::Tree { nodes } => nodes
            .iter()
            .map(|n| n.label.clone())
            .collect::<Vec<_>>()
            .join("\n"),
        SurfaceKind::Diff { path, hunks } => format!("{path} ({} hunks)", hunks.len()),
        SurfaceKind::Progress { label, done, total } => match (done, total) {
            (Some(done), Some(total)) => format!("{label} {done}/{total}"),
            _ => label.clone(),
        },
        SurfaceKind::Stream { id } => format!("<stream {id}>"),
        SurfaceKind::Task { items } => items
            .iter()
            .map(|i| format!("[{:?}] {}", i.status, i.label))
            .collect::<Vec<_>>()
            .join("\n"),
        SurfaceKind::Question {
            prompt, choices, ..
        } => {
            let choices = choices
                .iter()
                .map(|c| c.label.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("{prompt} [{choices}]")
        }
        SurfaceKind::Form { fields, submit } => {
            format!("{} fields, submit `{submit}`", fields.len())
        }
        SurfaceKind::Stack {
            title, children, ..
        } => {
            let mut out = title.clone().unwrap_or_default();
            for child in children {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&text_form(child));
            }
            out
        }
        // Its fallback, else its payload as `key value` lines.
        SurfaceKind::Custom {
            fallback, payload, ..
        } => fallback
            .as_deref()
            .map_or_else(|| props_text(payload), text_form),
        // Decision 0090: a chart gives its values; a raster and an image, `alt`.
        SurfaceKind::Chart {
            title,
            unit,
            series,
            labels,
            ..
        } => {
            let unit = unit.as_deref().unwrap_or("");
            let mut out: Vec<String> = title.iter().cloned().collect();
            for s in series {
                let values = s
                    .values
                    .iter()
                    .enumerate()
                    .map(|(i, v)| match labels.get(i) {
                        Some(l) => format!("{l} {v}{unit}"),
                        None => format!("{v}{unit}"),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push(format!("{}: {values}", s.label));
            }
            out.join("\n")
        }
        SurfaceKind::Raster { alt, .. } | SurfaceKind::Image { alt, .. } => alt.clone(),
    }
}

/// The decoded size of standard base64, padded or not, or `None` when `data`
/// is not base64. Checks the alphabet and the length; decodes nothing.
fn base64_len(data: &str) -> Option<usize> {
    let body = data.trim_end_matches('=');
    let pad = data.len() - body.len();
    let ok = pad <= 2
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
        && body.len() % 4 != 1
        && (pad == 0 || data.len() % 4 == 0);
    ok.then_some(body.len() * 3 / 4)
}

/// A surface, with the handle a patch addresses it by and how far along it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Surface {
    /// The handle. Absent for a surface nothing will ever patch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<SurfaceId>,
    /// How far along it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// What it is.
    pub kind: SurfaceKind,
    /// Who a flow's question belongs to (decision 0058 §5): a client on
    /// another connection draws it read-only. Absent: anyone answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requester: Option<crate::sender::Requester>,
}

impl Surface {
    /// A surface with no id and no status.
    #[must_use]
    pub fn new(kind: SurfaceKind) -> Self {
        Self {
            id: None,
            status: None,
            kind,
            requester: None,
        }
    }

    /// See [`SurfaceKind::validate`].
    ///
    /// # Errors
    ///
    /// [`SurfaceError`] describing the first problem found.
    pub fn validate(&self) -> Result<(), SurfaceError> {
        self.kind.validate()
    }
}

/// A change to a surface already on screen.
///
/// The whole point of the surface protocol: a streaming tool sends one
/// [`SurfacePatch::Append`] per chunk rather than a whole new surface, so the
/// hot path is a string and not a tree.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum SurfacePatch {
    /// Swap the whole surface.
    Replace {
        /// Which surface.
        id: SurfaceId,
        /// What it becomes.
        value: Surface,
    },
    /// Add to the end of a stream or a markdown body.
    Append {
        /// Which surface.
        id: SurfaceId,
        /// What to add.
        text: String,
    },
    /// Set one field, addressed by a path of keys.
    Set {
        /// Which surface.
        id: SurfaceId,
        /// The path from the surface's root to the field.
        path: Vec<String>,
        /// The new value.
        value: serde_json::Value,
    },
    /// Take the surface away.
    Remove {
        /// Which surface.
        id: SurfaceId,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text(value: &str) -> Surface {
        Surface::new(SurfaceKind::Text {
            value: value.into(),
            style: None,
        })
    }

    fn raster(w: u16, h: u16, cells: usize, alt: &str) -> SurfaceKind {
        SurfaceKind::Raster {
            w,
            h,
            cells: vec![0x2b2f36; cells],
            labels: None,
            legend: None,
            alt: alt.into(),
        }
    }

    fn image(mime: &str, data: &str, alt: &str) -> SurfaceKind {
        SurfaceKind::Image {
            mime: mime.into(),
            data: data.into(),
            alt: alt.into(),
            title: None,
            w: None,
            h: None,
        }
    }

    /// Decision 0086: a custom surface without a fallback parses and goes
    /// back out without one; one with a fallback still parses as before.
    #[test]
    fn custom_round_trips_with_and_without_a_fallback() {
        let bare = json!({"t": "custom", "kind": "ci.run", "payload": {"state": "red"}});
        let kind: SurfaceKind = serde_json::from_value(bare.clone()).unwrap();
        assert!(matches!(kind, SurfaceKind::Custom { fallback: None, .. }));
        assert_eq!(serde_json::to_value(&kind).unwrap(), bare);
        kind.validate().unwrap();

        let old = json!({"t": "custom", "kind": "ci.run", "payload": {},
            "fallback": {"kind": {"t": "text", "value": "red"}}});
        let kind: SurfaceKind = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(serde_json::to_value(&kind).unwrap(), old);
        let SurfaceKind::Custom {
            fallback: Some(f), ..
        } = &kind
        else {
            panic!("{kind:?}")
        };
        assert_eq!(**f, text("red"));
    }

    #[test]
    fn a_fallback_is_checked_too() {
        let kind = SurfaceKind::Custom {
            kind: "ci.run".into(),
            payload: json!({}),
            fallback: Some(Box::new(Surface::new(raster(2, 2, 3, "x")))),
        };
        assert!(matches!(
            kind.validate(),
            Err(SurfaceError::RasterCellCount { .. })
        ));
        let bad = SurfaceKind::Custom {
            kind: "run".into(),
            payload: json!({}),
            fallback: None,
        };
        assert!(matches!(
            bad.validate(),
            Err(SurfaceError::UnnamespacedCustomKind { .. })
        ));
    }

    #[test]
    fn props_read_as_key_value_lines() {
        assert_eq!(
            props_text(&json!({"state": "red", "runs": 3})),
            "runs 3\nstate red"
        );
        assert_eq!(props_text(&serde_json::Value::Null), "");
    }

    #[test]
    fn every_kind_has_a_text_form() {
        let s = |v: serde_json::Value| Surface::new(serde_json::from_value(v).unwrap());
        assert_eq!(text_form(&text("hi")), "hi");
        assert_eq!(
            text_form(&s(
                json!({"t": "markdown", "value": "# h", "complete": true})
            )),
            "# h"
        );
        assert_eq!(
            text_form(&s(
                json!({"t": "table", "columns": ["a", "b"], "rows": [[{"text": "1"}, {"text": "2"}]]})
            )),
            "a | b\n1 | 2"
        );
        assert_eq!(
            text_form(&s(
                json!({"t": "tree", "nodes": [{"label": "x", "expanded": true}, {"label": "y", "expanded": false}]})
            )),
            "x\ny"
        );
        assert_eq!(
            text_form(&s(json!({"t": "diff", "path": "a.rs"}))),
            "a.rs (0 hunks)"
        );
        assert_eq!(
            text_form(&s(
                json!({"t": "progress", "label": "dl", "done": 1, "total": 4})
            )),
            "dl 1/4"
        );
        assert_eq!(text_form(&s(json!({"t": "progress", "label": "dl"}))), "dl");
        assert_eq!(
            text_form(&s(json!({"t": "stream", "id": "stdout"}))),
            "<stream stdout>"
        );
        assert_eq!(
            text_form(&s(
                json!({"t": "question", "prompt": "go?", "choices": [{"value": "y", "label": "yes"}, {"value": "n", "label": "no"}], "multi": false, "free": false})
            )),
            "go? [yes, no]"
        );
        assert_eq!(
            text_form(&s(json!({"t": "form", "fields": [], "submit": "ok"}))),
            "0 fields, submit `ok`"
        );
        assert_eq!(
            text_form(&s(
                json!({"t": "stack", "dir": "column", "title": "T", "collapsed": false, "children": [{"kind": {"t": "text", "value": "a"}}]})
            )),
            "T\na"
        );
        assert_eq!(
            text_form(&s(
                json!({"t": "chart", "kind": "line", "title": "p95", "unit": "ms",
                "series": [{"label": "api", "values": [1.5, 2.0]}], "labels": ["mon", "tue"]})
            )),
            "p95\napi: mon 1.5ms, tue 2ms"
        );
        assert_eq!(
            text_form(&Surface::new(raster(1, 1, 1, "one cell"))),
            "one cell"
        );
        assert_eq!(
            text_form(&Surface::new(image("image/png", "AAAA", "a dot"))),
            "a dot"
        );
        let bare = SurfaceKind::Custom {
            kind: "ci.run".into(),
            payload: json!({"state": "red", "runs": 3}),
            fallback: None,
        };
        assert_eq!(text_form(&Surface::new(bare)), "runs 3\nstate red");
        let with = SurfaceKind::Custom {
            kind: "ci.run".into(),
            payload: json!({"state": "red"}),
            fallback: Some(Box::new(text("CI red"))),
        };
        assert_eq!(text_form(&Surface::new(with)), "CI red");
    }

    #[test]
    fn a_chart_round_trips() {
        let wire = json!({"t": "chart", "kind": "line", "title": "p95", "unit": "ms",
            "series": [{"label": "api", "values": [1.5, 2.0]}], "labels": ["mon", "tue"]});
        let kind: SurfaceKind = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&kind).unwrap(), wire);
        kind.validate().unwrap();
        let bare: SurfaceKind = serde_json::from_value(json!({"t": "chart", "kind": "sparkline",
            "series": [{"label": "cpu", "values": [3.0]}]}))
        .unwrap();
        assert!(
            matches!(bare, SurfaceKind::Chart { kind: ChartKind::Sparkline, ref labels, .. } if labels.is_empty())
        );
        for k in [
            "bars",
            "columns",
            "stacked",
            "line",
            "area",
            "scatter",
            "sparkline",
            "donut",
            "gauge",
        ] {
            serde_json::from_value::<ChartKind>(json!(k)).unwrap();
        }
    }

    #[test]
    fn a_raster_fits_its_cap_and_its_cells() {
        raster(64, 32, 64 * 32, "heat map").validate().unwrap();
        let wire = json!({"t": "raster", "w": 1, "h": 1, "cells": [0x00ff00],
            "labels": {"rows": ["a"], "cols": ["x"]},
            "legend": [{"colour": 0x00ff00, "label": "ok"}], "alt": "one green cell"});
        let kind: SurfaceKind = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&kind).unwrap(), wire);
        kind.validate().unwrap();

        let too_wide = raster(65, 1, 65, "x").validate().unwrap_err();
        assert!(matches!(
            too_wide,
            SurfaceError::RasterTooLarge { w: 65, h: 1 }
        ));
        assert!(too_wide.to_string().contains("scale it down"));
        assert!(matches!(
            raster(1, 33, 33, "x").validate(),
            Err(SurfaceError::RasterTooLarge { .. })
        ));
        let short = raster(2, 2, 3, "x").validate().unwrap_err();
        assert!(matches!(
            short,
            SurfaceError::RasterCellCount { cells: 3, .. }
        ));
        assert!(short.to_string().contains("exactly `w * h`"));
        assert!(matches!(
            raster(1, 1, 1, " ").validate(),
            Err(SurfaceError::MissingAlt { kind: "raster" })
        ));
    }

    #[test]
    fn an_image_is_an_image_inline_and_small() {
        image("image/png", "iVBORw0KGgo=", "a logo")
            .validate()
            .unwrap();
        image("image/png", "iVBORw0KGgo", "unpadded")
            .validate()
            .unwrap();
        let wire = json!({"t": "image", "mime": "image/png", "data": "AAAA", "alt": "a dot",
            "title": "dot", "w": 1, "h": 1});
        let kind: SurfaceKind = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&kind).unwrap(), wire);

        for mime in ["text/plain", "image/", "png"] {
            let e = image(mime, "AAAA", "x").validate().unwrap_err();
            assert!(matches!(e, SurfaceError::ImageMime { .. }), "{mime}");
            assert!(e.to_string().contains("image/png"));
        }
        for data in [
            "./logo.png",
            "C:\\logo.png",
            "https://x/y.png",
            "AAAAA",
            "A===",
        ] {
            assert_eq!(
                image("image/png", data, "x").validate(),
                Err(SurfaceError::ImageNotBase64),
                "{data}"
            );
        }
        let big = "A".repeat((IMAGE_MAX_BYTES / 3 + 1) * 4);
        let e = image("image/png", &big, "x").validate().unwrap_err();
        assert!(matches!(e, SurfaceError::ImageTooLarge { .. }));
        assert!(e.to_string().contains("resize"));
        let at_cap = "A".repeat(IMAGE_MAX_BYTES / 3 * 4);
        image("image/png", &at_cap, "x").validate().unwrap();
        assert!(matches!(
            image("image/png", "AAAA", "").validate(),
            Err(SurfaceError::MissingAlt { kind: "image" })
        ));
    }
}
