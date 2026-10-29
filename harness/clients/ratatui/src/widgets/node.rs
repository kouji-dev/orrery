//! The UI document's content nodes (decision 0002, Tier 2), drawn.
//!
//! A `surface` node is the surface library's, drawn by [`super::render`]. The
//! kinds 0002 added — a navigable list, a button, a command and its output, a
//! collapsible group — are drawn here, from the node alone, so any node the
//! host puts in the thread is on screen whatever it is. Structure nodes
//! (layout, banner, input, footer, status) are the layout manager's, not this
//! module's; one that reaches here is drawn as a loud marker.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use orrery_proto::{NodeId, NodeKind, Status, TextStyle, UiDoc};

use crate::theme::Theme;

/// Every `NodeKind` tag this renderer draws in the thread.
pub const HANDLED: &[&str] = &["surface", "list", "button", "command", "collapsible"];

/// The lines a node draws, each with its style. One place that knows each
/// kind, so measuring and drawing cannot disagree.
fn lines(
    doc: &UiDoc,
    id: &NodeId,
    cursor: Option<&str>,
    width: u16,
    depth: usize,
) -> Vec<(String, Option<TextStyle>)> {
    let Some(node) = doc.nodes.get(id) else {
        return Vec::new();
    };
    let indent = "  ".repeat(depth);
    let mut out = Vec::new();
    let mut push = |text: String, style: Option<TextStyle>| {
        for line in super::wrap(
            &text,
            width
                .saturating_sub(u16::try_from(indent.len()).unwrap_or(0))
                .max(1),
        ) {
            out.push((format!("{indent}{line}"), style));
        }
    };
    match &node.kind {
        NodeKind::List {
            items, selected, ..
        } => {
            let at = cursor.or(selected.as_deref());
            for item in items {
                let cursor = if at == Some(item.value.as_str()) {
                    "› "
                } else {
                    "  "
                };
                let detail = item
                    .detail
                    .as_ref()
                    .map(|d| format!("  {d}"))
                    .unwrap_or_default();
                let style = if item.disabled {
                    Some(TextStyle::Muted)
                } else if cursor == "› " {
                    Some(TextStyle::Emphasis)
                } else {
                    None
                };
                push(format!("{cursor}{}{detail}", item.label), style);
            }
        }
        NodeKind::Button { label, .. } => push(format!("[ {label} ]"), Some(TextStyle::Emphasis)),
        NodeKind::Command {
            line,
            output,
            exit,
            status,
        } => {
            let mark = match status {
                Status::Running | Status::Pending => "…",
                Status::Failed => "✗",
                Status::Cancelled => "⨯",
                _ => "✓",
            };
            push(format!("{mark} $ {line}"), Some(TextStyle::Code));
            for l in output.lines() {
                push(format!("  {l}"), Some(TextStyle::Muted));
            }
            if let Some(code) = exit {
                let style = if *code == 0 {
                    TextStyle::Success
                } else {
                    TextStyle::Error
                };
                push(format!("  exit {code}"), Some(style));
            }
        }
        NodeKind::Collapsible { title, open } => {
            let mark = if *open { "▾" } else { "▸" };
            push(format!("{mark} {title}"), Some(TextStyle::Emphasis));
            if *open {
                for child in &node.children {
                    out.extend(lines(doc, child, None, width, depth + 1));
                }
                return out;
            }
        }
        NodeKind::Surface { .. } => {}
        other => push(
            format!(
                "⚠ {} is structure, not content: the layout draws it",
                serde_json::to_value(other)
                    .ok()
                    .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_owned))
                    .unwrap_or_else(|| "a node".to_owned())
            ),
            Some(TextStyle::Warning),
        ),
    }
    out
}

/// Rows a node wants at this width.
#[must_use]
pub fn measure(doc: &UiDoc, id: &NodeId, width: u16) -> u16 {
    match doc.nodes.get(id).map(|n| &n.kind) {
        Some(NodeKind::Surface { surface }) => super::measure(surface, width),
        Some(_) => u16::try_from(lines(doc, id, None, width, 0).len()).unwrap_or(u16::MAX),
        None => 0,
    }
}

/// Draw a node into `area`.
pub fn render(doc: &UiDoc, id: &NodeId, area: Rect, buf: &mut Buffer, theme: &Theme) {
    render_at(doc, id, None, area, buf, theme);
}

/// The same, with a list's cursor where this client has moved it rather than
/// where the host declared it.
pub fn render_at(
    doc: &UiDoc,
    id: &NodeId,
    cursor: Option<&str>,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
) {
    match doc.nodes.get(id).map(|n| &n.kind) {
        Some(NodeKind::Surface { surface }) => super::render(surface, area, buf, theme),
        Some(_) => {
            for (row, (text, style)) in lines(doc, id, cursor, area.width, 0).iter().enumerate() {
                let row = u16::try_from(row).unwrap_or(u16::MAX);
                if row >= area.height {
                    break;
                }
                super::put(buf, area, row, text, theme.text(*style));
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> UiDoc {
        serde_json::from_value(serde_json::json!({
            "root": "root",
            "nodes": {
                "root": { "type": "layout", "mode": "fullscreen", "children": ["thread"] },
                "thread": { "type": "thread", "children": ["pick", "go", "group"] },
                "pick": { "type": "list", "selected": "b", "action": "select", "items": [
                    { "value": "a", "label": "alpha" },
                    { "value": "b", "label": "beta", "detail": "the second" },
                    { "value": "c", "label": "gamma", "disabled": true }
                ]},
                "go": { "type": "button", "label": "Retry", "action": "press" },
                "group": { "type": "collapsible", "title": "cargo test", "open": true, "children": ["run"] },
                "run": { "type": "command", "line": "cargo test", "output": "ok\n", "exit": 0, "status": "done" }
            }
        }))
        .expect("a document")
    }

    fn screen(id: &str) -> Vec<String> {
        let doc = doc();
        let id = NodeId::new(id);
        let h = measure(&doc, &id, 40);
        let mut buf = Buffer::empty(Rect::new(0, 0, 40, h));
        render(&doc, &id, buf.area, &mut buf, &Theme::colour());
        crate::scrollback::lines_of(&buf)
    }

    #[test]
    fn a_list_shows_its_cursor_and_what_cannot_be_chosen() {
        let lines = screen("pick");
        assert_eq!(lines.len(), 3);
        assert!(lines[1].starts_with("› beta  the second"), "{lines:?}");
        assert!(lines[0].starts_with("  alpha"));
    }

    #[test]
    fn a_button_and_an_open_group_with_its_command() {
        assert_eq!(screen("go"), ["[ Retry ]"]);
        let lines = screen("group");
        assert_eq!(lines[0].trim_end(), "▾ cargo test");
        assert!(lines[1].contains("✓ $ cargo test"), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("exit 0")), "{lines:?}");
    }
}
