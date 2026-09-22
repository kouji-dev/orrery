//! The banner an interactive session opens with: the orrery, the version,
//! where it is, and which model it will talk to.
//!
//! # A first-party custom surface
//!
//! The host publishes it as [`SurfaceKind::Custom`] of kind [`KIND`], with the
//! facts as the payload and a markdown fallback. This client draws its own kind
//! itself — the glyph needs pixels, which no core surface carries — and every
//! other client draws the fallback, exactly as it would any custom surface it
//! has no renderer for. It is the hook point [`super::custom`] names, used for
//! the kinds this client ships, not a door for loading renderers.
//!
//! # The glyph
//!
//! The ADE icon's orbit and core, without the tile behind them, rasterized from
//! the SVG's own geometry by [`super::orbit`]. The client spins it once as the
//! session opens ([`render_turned`]); in scrollback it is still. A monochrome
//! terminal gets the text alone: a grey smudge is not the icon.
//!
//! [`SurfaceKind::Custom`]: orrery_proto::SurfaceKind::Custom

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use orrery_proto::TextStyle;

use crate::theme::Theme;

/// The custom kind the host publishes the banner as.
pub const KIND: &str = "orrery.banner";

/// The custom kind the host publishes when the model in use changes. Drawn as
/// one line; its payload's `model` is also what the footer names.
pub const SESSION: &str = "orrery.session";

/// The widest the banner box gets, however wide the terminal.
const MAX_WIDTH: u16 = 96;

/// The glyph's size, in pixels: 20 columns by 10 rows.
pub const GLYPH_PX: usize = 20;
/// Rows the glyph takes.
const GLYPH_ROWS: u16 = (GLYPH_PX / 2) as u16;
/// Columns the glyph takes, and the gap after it.
const GLYPH_COLS: u16 = GLYPH_PX as u16 + 3;

/// One string field of the payload.
fn field<'a>(payload: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    payload.get(key).and_then(serde_json::Value::as_str)
}

/// Draw it, still.
pub fn render(payload: &serde_json::Value, area: Rect, buf: &mut Buffer, theme: &Theme) {
    render_turned(payload, 0.0, area, buf, theme);
}

/// Draw it with the orbit turned by `degrees`: a rounded box, the glyph on the
/// left, the facts beside it.
pub fn render_turned(
    payload: &serde_json::Value,
    degrees: f32,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
) {
    let width = area.width.min(MAX_WIDTH);
    if area.height < 3 || width < 8 {
        return render_inside(payload, degrees, area, buf, theme);
    }
    let border = theme.accent();
    let inner = usize::from(width - 2);
    super::put(buf, area, 0, &format!("╭{}╮", "─".repeat(inner)), border);
    let bottom = area.height - 1;
    super::put(
        buf,
        area,
        bottom,
        &format!("╰{}╯", "─".repeat(inner)),
        border,
    );
    for row in 1..bottom {
        super::put(buf, area, row, "│", border);
        if let Some(cell) = buf.cell_mut((area.x + width - 1, area.y + row)) {
            cell.set_symbol("│").set_style(border);
        }
    }
    render_inside(
        payload,
        degrees,
        Rect {
            x: area.x + 2,
            y: area.y + 1,
            width: width - 4,
            height: area.height - 2,
        },
        buf,
        theme,
    );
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

fn render_inside(
    payload: &serde_json::Value,
    degrees: f32,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
) {
    let text_area = if theme.colour && area.width > GLYPH_COLS + 20 {
        super::orbit::paint(&super::orbit::glyph(GLYPH_PX, degrees), area, buf);
        Rect {
            x: area.x + GLYPH_COLS,
            width: area.width - GLYPH_COLS,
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

    let mut lines: Vec<(String, Style)> = vec![
        (
            format!("Orrery  v{version}"),
            theme.text(Some(TextStyle::Emphasis)),
        ),
        (workspace.to_owned(), theme.muted()),
    ];
    if !trusted {
        lines.push((
            "untrusted: its own configuration is not in force (orrery trust grant)".to_owned(),
            theme.text(Some(TextStyle::Warning)),
        ));
    }
    lines.push((String::new(), Style::default()));
    lines.push(match model {
        Some(model) => (
            format!("model  {model}"),
            theme.text(Some(TextStyle::Success)),
        ),
        None => (
            "no model yet: /login to add a provider".to_owned(),
            theme.text(Some(TextStyle::Warning)),
        ),
    });
    lines.push((
        "/model switch  ·  /login add a provider  ·  /help".to_owned(),
        theme.muted(),
    ));
    // Centred beside the glyph.
    let top = text_area
        .height
        .saturating_sub(u16::try_from(lines.len()).unwrap_or(0))
        / 2;
    for (n, (text, style)) in lines.iter().enumerate() {
        let row = top + u16::try_from(n).unwrap_or(0);
        super::put(buf, text_area, row, &super::elide(text, width), *style);
    }
}

/// As tall as the glyph, plus the box around it.
#[must_use]
pub fn measure(_payload: &serde_json::Value, _width: u16) -> u16 {
    GLYPH_ROWS + 2
}
