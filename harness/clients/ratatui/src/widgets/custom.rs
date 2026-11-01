//! A custom surface: the component registered for its kind, else the fallback.
//!
//! Nothing is loaded at runtime (decision 0093 §4): a person's own client
//! compiles its components in and registers them through
//! [`crate::Client::builder`]; [`crate::components`] is consulted here and a
//! miss falls through to the fallback (or the payload as text), named by the
//! kind it stands in for, which puts a lazy fallback in front of the reader
//! rather than hiding it.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use orrery_proto::{Surface, SurfaceKind};

use crate::theme::Theme;

/// The kind and what to draw for it: the fallback, else the payload as text
/// (decision 0086).
fn parts(surface: &Surface) -> Option<(&String, std::borrow::Cow<'_, Surface>)> {
    match &surface.kind {
        SurfaceKind::Custom {
            kind,
            fallback: Some(fallback),
            ..
        } => Some((kind, std::borrow::Cow::Borrowed(&**fallback))),
        SurfaceKind::Custom {
            kind,
            payload,
            fallback: None,
        } => Some((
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

/// What this client's own component for the kind draws, when it has one.
fn registered(surface: &Surface, width: u16) -> Option<Vec<ratatui::text::Line<'static>>> {
    match &surface.kind {
        SurfaceKind::Custom { kind, payload, .. } => crate::components::draw(kind, payload, width),
        _ => None,
    }
}

/// Draw the fallback — or, for the kinds this client ships, the real thing.
pub fn render(surface: &Surface, area: Rect, buf: &mut Buffer, theme: &Theme) {
    if let Some(lines) = registered(surface, area.width) {
        for (row, line) in (area.y..area.bottom()).zip(lines) {
            buf.set_line(area.x, row, &line, area.width);
        }
        return;
    }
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
    if let Some(lines) = registered(surface, width) {
        return u16::try_from(lines.len()).unwrap_or(u16::MAX);
    }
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
