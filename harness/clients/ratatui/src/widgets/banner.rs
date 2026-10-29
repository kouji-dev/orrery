//! The banner an interactive session opens with: the mark, the pixel wordmark,
//! and which workspace and model it will talk to.
//!
//! # A first-party custom surface
//!
//! The host publishes it as [`SurfaceKind::Custom`] of kind [`KIND`], with the
//! facts as the payload and a markdown fallback. This client draws its own kind
//! itself — the mark and wordmark are pixels, which no core surface carries —
//! and every other client draws the fallback, exactly as it would any custom
//! surface it has no renderer for.
//!
//! # The layout is the design's
//!
//! `design/Orrery Marks.html`, section 05 "In a terminal": the 13 px mark, and
//! beside it the small pixel wordmark over a dim line of facts. As a session
//! opens the mark plays the `loading` state — the pen tracing the curve, as in
//! the splash — then settles to `idle`. A monochrome terminal gets the text.
//!
//! [`SurfaceKind::Custom`]: orrery_proto::SurfaceKind::Custom

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use orrery_proto::TextStyle;

use super::pixel::{self, AgentState, MARK_COLS, MARK_ROWS};
use crate::theme::Theme;

/// The custom kind the host publishes the banner as.
pub const KIND: &str = "orrery.banner";

/// The custom kind the host publishes when the model in use changes. Drawn as
/// one line; its payload's `model` is also what the footer names.
pub const SESSION: &str = "orrery.session";

/// How long the opening trace plays before the mark settles: the `loading`
/// state's pen stroke, without its blank tail.
pub const INTRO_MS: u64 = 2_000;

/// The gap between the mark and the text beside it.
const GAP: u16 = 2;

/// One string field of the payload.
fn field<'a>(payload: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    payload.get(key).and_then(serde_json::Value::as_str)
}

/// Draw it, settled.
pub fn render(payload: &serde_json::Value, area: Rect, buf: &mut Buffer, theme: &Theme) {
    render_at(payload, None, area, buf, theme);
}

/// Draw it `opening` ms into the session's opening, or settled when `None`.
pub fn render_at(
    payload: &serde_json::Value,
    opening: Option<u64>,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
) {
    let text_area = if theme.colour && area.width > MARK_COLS + GAP + 20 {
        match opening {
            Some(ms) if ms < INTRO_MS => pixel::mark(AgentState::Loading, false, ms, area, buf),
            _ => pixel::mark(AgentState::Idle, false, 0, area, buf),
        }
        Rect {
            x: area.x + MARK_COLS + GAP,
            width: area.width - MARK_COLS - GAP,
            ..area
        }
    } else {
        area
    };
    let width = text_area.width as usize;
    let version = field(payload, "version").unwrap_or_default();
    let workspace = field(payload, "workspace").unwrap_or_default();
    let trusted = payload
        .get("trusted")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let model = field(payload, "model");

    let mut row = 0u16;
    if theme.colour {
        let word = pixel::wordmark();
        pixel::still(word, text_area, buf);
        row = pixel::cells(word).1 + 1;
    } else {
        super::put(
            buf,
            text_area,
            row,
            "Orrery",
            theme.text(Some(TextStyle::Emphasis)),
        );
        row += 1;
    }
    let mut line = |text: &str, style: Style| {
        super::put(buf, text_area, row, &super::elide(text, width), style);
        row += 1;
    };
    line(&format!("v{version} · {workspace}"), theme.muted());
    if !trusted {
        line(
            "untrusted: its own configuration is not in force (orrery trust grant)",
            theme.text(Some(TextStyle::Warning)),
        );
    }
    match model {
        Some(model) => line(model, theme.text(Some(TextStyle::Success))),
        None => line(
            "no model yet: /providers to set one up",
            theme.text(Some(TextStyle::Warning)),
        ),
    }
    line("/model  /providers  /help", theme.muted());
}

/// One line: which model the session talks to now.
pub fn render_session(payload: &serde_json::Value, area: Rect, buf: &mut Buffer, theme: &Theme) {
    let model = field(payload, "model").unwrap_or("no model");
    let text = match field(payload, "saved") {
        Some(path) => format!("✓ Using {model} from the next message · saved to {path}"),
        None => format!("✓ Using {model} from the next message"),
    };
    super::put(
        buf,
        area,
        0,
        &super::elide(&text, area.width as usize),
        theme.text(Some(TextStyle::Success)),
    );
}

/// As tall as the mark.
#[must_use]
pub fn measure(_payload: &serde_json::Value, _width: u16) -> u16 {
    MARK_ROWS
}
