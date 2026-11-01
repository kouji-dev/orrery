//! Your own components (decision 0093): a registry by element id.
//!
//! A [`Component`] draws a `custom` node (a catalog node or a surface) whose
//! `kind` it was registered under, from its props. A kind nobody registered
//! keeps the fallback order: the sender's fallback, then the text form
//! (decision 0086). Components are compiled into the client and registered
//! once, by [`crate::Client::builder`]; nothing is loaded while it runs.
//!
//! In the full screen the shared cell renderer calls them through
//! `orrery_cells::catalog::set_custom_draw`, installed on the first
//! [`register`]: a component is drawn at the width its place gives it (inside
//! a `box` or a `row`, the child's own), wherever a `custom` node or surface
//! is drawn (the thread, a pane, the band, the dock).
//!
//! # Limits
//!
//! - In the full screen a span keeps its colours (RGB as given; the named
//!   colours as the theme's red, green, yellow, accent, dim) and bold, dim,
//!   italic and underline; an RGB colour drops the span's modifiers, and an
//!   indexed colour is drawn in the theme's ink. Without colour (`NO_COLOR`,
//!   mono) every span is plain.
//! - A row wider than its width is cut with `…`.
//! - The registry is per process: one set of components for the client's life.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use serde_json::Value;

/// Draws one custom kind from its props.
///
/// Any `Fn(&Value, u16) -> Vec<Line<'static>>` is one, so a closure works as
/// well as a type.
pub trait Component: Send + Sync + 'static {
    /// The rows for `props` at `width` columns. A row wider than `width` is
    /// clipped; return no rows to draw nothing.
    fn lines(&self, props: &Value, width: u16) -> Vec<Line<'static>>;
}

impl<F> Component for F
where
    F: Fn(&Value, u16) -> Vec<Line<'static>> + Send + Sync + 'static,
{
    fn lines(&self, props: &Value, width: u16) -> Vec<Line<'static>> {
        self(props, width)
    }
}

static REGISTRY: RwLock<BTreeMap<String, Arc<dyn Component>>> = RwLock::new(BTreeMap::new());

/// Add `kind` to this process's registry (replacing one already there), and
/// hand the registry to the full screen's cell renderer.
pub(crate) fn register(kind: String, component: Arc<dyn Component>) {
    if let Ok(mut r) = REGISTRY.write() {
        r.insert(kind, component);
    }
    orrery_cells::catalog::set_custom_draw(Some(Arc::new(
        |kind: &str, props: &Value, w: usize| {
            draw(kind, props, u16::try_from(w).unwrap_or(u16::MAX))
                .map(|ls| ls.iter().map(cells).collect())
        },
    )));
}

/// What the registered component draws for `kind`, or `None` when no
/// component is registered for it (the fallback order applies).
#[must_use]
pub fn draw(kind: &str, props: &Value, width: u16) -> Option<Vec<Line<'static>>> {
    let component = REGISTRY.read().ok()?.get(kind)?.clone();
    Some(component.lines(props, width))
}

/// Whether `kind` has a component in this process.
#[must_use]
pub fn has(kind: &str) -> bool {
    REGISTRY.read().is_ok_and(|r| r.contains_key(kind))
}

/// A ratatui line as cells: each span's style as the renderer's classes.
fn cells(l: &Line<'_>) -> orrery_cells::Line {
    l.spans
        .iter()
        .map(|s| orrery_cells::t(s.content.as_ref(), &class(l.style.patch(s.style))))
        .collect()
}

/// A style as cell classes: an RGB colour as `rgb:` (as a raster's pixels),
/// a named one as the theme's nearest, then the modifiers.
fn class(st: Style) -> String {
    let hex = |c: Option<Color>| match c {
        Some(Color::Rgb(r, g, b)) => Some(format!("{:02x}{:02x}{:02x}", r, g, b)),
        _ => None,
    };
    if let Some(fg) = hex(st.fg) {
        return hex(st.bg).map_or_else(|| format!("rgb:{fg}"), |bg| format!("rgb:{fg}:{bg}"));
    }
    let mut c: Vec<&str> = Vec::new();
    match st.fg {
        Some(Color::Red | Color::LightRed) => c.push("er"),
        Some(Color::Green | Color::LightGreen) => c.push("ok"),
        Some(Color::Yellow | Color::LightYellow) => c.push("at"),
        Some(
            Color::Blue
            | Color::LightBlue
            | Color::Cyan
            | Color::LightCyan
            | Color::Magenta
            | Color::LightMagenta,
        ) => {
            c.push("ac");
        }
        Some(Color::Gray) => c.push("d"),
        Some(Color::DarkGray) => c.push("dd"),
        _ => {}
    }
    for (m, k) in [
        (Modifier::BOLD, "b"),
        (Modifier::DIM, "d"),
        (Modifier::ITALIC, "it"),
        (Modifier::UNDERLINED, "u"),
    ] {
        if st.add_modifier.contains(m) {
            c.push(k);
        }
    }
    if c.is_empty() {
        "i".into()
    } else {
        c.join(" ")
    }
}
