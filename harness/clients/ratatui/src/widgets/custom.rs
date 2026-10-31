//! A custom surface. In the TUI, always the fallback.
//!
//! Open question 1, decided here: **no custom TUI renderers in phase 4.**
//! Allowing them in Rust means dynamically loading a renderer into this process
//! — libloading, an ABI, a version-skew story, and a crash in somebody's
//! extension taking the terminal with it — for a payoff of at most a nicer box
//! in eighty columns. So this widget draws the `fallback` (or the payload as text) and nothing
//! else, and names the kind it is standing in for, which puts a lazy fallback in
//! front of the reader rather than hiding it.
//!
//! The hook point, if an extension ever asks: a map from `kind` to a draw
//! closure, consulted right here and falling through to this code on a miss.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use orrery_proto::{Surface, SurfaceKind};

use crate::theme::Theme;

/// The kind and what to draw for it: the fallback, else the payload as text
/// (decision 0086).
fn parts(surface: &Surface) -> Option<(&String, std::borrow::Cow<'_, Surface>)> {
    match &surface.kind {
        SurfaceKind::Custom { kind, fallback: Some(fallback), .. } => Some((kind, std::borrow::Cow::Borrowed(&**fallback))),
        SurfaceKind::Custom { kind, payload, fallback: None } => Some((
            kind,
            std::borrow::Cow::Owned(Surface::new(SurfaceKind::Text {
                value: orrery_proto::surface::props_text(payload),
                style: None,
            })),
        )),
        _ => None,
    }
}

/// This client's own kinds, when it is one: the kind and the payload.
fn own(surface: &Surface) -> Option<(&str, &serde_json::Value)> {
    match &surface.kind {
        SurfaceKind::Custom { kind, payload, .. }
            if kind == super::banner::KIND || kind == super::banner::SESSION =>
        {
            Some((kind.as_str(), payload))
        }
        _ => None,
    }
}

/// Draw the fallback — or, for the kinds this client ships, the real thing.
pub fn render(surface: &Surface, area: Rect, buf: &mut Buffer, theme: &Theme) {
    match own(surface) {
        Some((super::banner::KIND, payload)) => {
            return super::banner::render(payload, area, buf, theme);
        }
        Some((_, payload)) => return super::banner::render_session(payload, area, buf, theme),
        None => {}
    }
    let Some((kind, fallback)) = parts(surface) else {
        return;
    };
    // A sub-agent's block, or an extension's segment: its fallback is the
    // drawing, so it is not labelled as a stand-in.
    if kind == orrery_cells::from::AGENT_RESULT_KIND {
        return super::render(&fallback, area, buf, theme);
    }
    super::put(
        buf,
        area,
        0,
        &super::elide(&format!("<{kind}>"), area.width as usize),
        theme.muted(),
    );
    if area.height > 1 {
        super::render(
            &fallback,
            Rect {
                x: area.x,
                y: area.y + 1,
                width: area.width,
                height: area.height - 1,
            },
            buf,
            theme,
        );
    }
}

/// The kind line plus whatever the fallback wants.
#[must_use]
pub fn measure(surface: &Surface, width: u16) -> u16 {
    match own(surface) {
        Some((super::banner::KIND, payload)) => return super::banner::measure(payload, width),
        Some(_) => return 1,
        None => {}
    }
    let Some((kind, fallback)) = parts(surface) else {
        return 0;
    };
    if kind == orrery_cells::from::AGENT_RESULT_KIND {
        return super::measure(&fallback, width);
    }
    super::measure(&fallback, width).saturating_add(1)
}
