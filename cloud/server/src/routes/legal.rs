//! `/legal/terms`, `/legal/privacy`, `/legal/refunds`: the texts in
//! `docs/legal/*.md`, compiled in and rendered to one small HTML page each,
//! on the web app's colours (graphite, paper when the system is light).
//!
//! The renderer knows only what those files use: headings, paragraphs,
//! blockquotes, `-` lists, tables, `**bold**`, `` `code` `` and links. A link to
//! another legal text becomes its page; any other relative link keeps its
//! words and drops the link. The "DRAFT — not confirmed" quote at the top of a
//! file is drawn as a banner for as long as the file carries it.

use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

/// `(path segment, title, markdown)`.
const DOCS: &[(&str, &str, &str)] = &[
    (
        "terms",
        "Terms of Service",
        include_str!("../../../../docs/legal/terms.md"),
    ),
    (
        "privacy",
        "Privacy notice",
        include_str!("../../../../docs/legal/privacy.md"),
    ),
    (
        "refunds",
        "Refund policy",
        include_str!("../../../../docs/legal/refunds.md"),
    ),
];

pub async fn page(Path(doc): Path<String>) -> Response {
    let Some((slug, title, md)) = DOCS.iter().find(|(s, _, _)| *s == doc) else {
        return (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            shell(
                "Not found",
                "",
                "<h1>Not found</h1><p>The legal pages are <a href=\"/legal/terms\">Terms</a>, \
                 <a href=\"/legal/privacy\">Privacy</a> and <a href=\"/legal/refunds\">Refunds</a>.</p>",
            ),
        )
            .into_response();
    };
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        shell(title, slug, &render(md)),
    )
        .into_response()
}

fn shell(title: &str, current: &str, body: &str) -> String {
    let nav: String = DOCS
        .iter()
        .map(|(s, t, _)| {
            let cur = if *s == current {
                " aria-current=\"page\""
            } else {
                ""
            };
            format!("<a href=\"/legal/{s}\"{cur}>{t}</a>")
        })
        .collect::<Vec<_>>()
        .join("");
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Orrery Cloud</title>
<style>{CSS}</style>
</head>
<body>
<header><a class="brand" href="/">Orrery <span>Cloud</span></a><nav aria-label="Legal">{nav}</nav></header>
<main>
{body}
</main>
</body>
</html>
"#
    )
}

/// The web app's tokens (`cloud/web/src/tokens.css`): graphite, and paper
/// when the system asks for light.
const CSS: &str = r#"
:root { --bg: #121315; --panel: #17181a; --panel-2: #1d1e20; --hair: #353739; --ink: #dee0e2; --ink-2: #b0b1b3; --ink-3: #8a8b8c; --accent: #a855f7; --accent-ink: #c084fc; --attn: #e0a43a; --attn-fill: rgba(224, 164, 58, 0.10); --attn-line: rgba(224, 164, 58, 0.45); color-scheme: dark; }
@media (prefers-color-scheme: light) {
  :root { --bg: #dedede; --panel: #e8e8e8; --panel-2: #f2f2f2; --hair: #d1d1d1; --ink: #3b3b3b; --ink-2: #515151; --ink-3: #6e6e6e; --accent: #8d4dcc; --accent-ink: #8d4dcc; --attn: #996100; --attn-fill: rgba(153, 97, 0, 0.08); --attn-line: rgba(153, 97, 0, 0.40); color-scheme: light; }
}
* { box-sizing: border-box; }
html, body { margin: 0; background: var(--bg); color: var(--ink); }
body { font: 15px/1.6 "Inter", ui-sans-serif, system-ui, -apple-system, sans-serif; }
header { max-width: 760px; margin: 0 auto; padding: 18px 16px 0; display: flex; flex-wrap: wrap; align-items: center; gap: 8px 18px; }
.brand { color: var(--ink); text-decoration: none; font-weight: 600; margin-right: auto; }
.brand span { color: var(--ink-3); font-weight: 400; }
nav { display: flex; gap: 14px; font-size: 13px; }
nav a { color: var(--ink-3); text-decoration: none; }
nav a[aria-current="page"] { color: var(--ink); }
main { width: calc(100% - 32px); max-width: 728px; margin: 18px auto 48px; padding: 24px 16px; background: var(--panel-2); border: 1px solid var(--hair); border-radius: 12px; overflow-wrap: anywhere; }
@media (min-width: 640px) { main { padding: 28px 32px; } }
h1 { font-size: 24px; font-weight: 500; letter-spacing: -0.4px; margin: 8px 0 12px; }
h2 { font-size: 17px; font-weight: 600; margin: 28px 0 8px; }
h3 { font-size: 15px; font-weight: 600; margin: 20px 0 6px; }
p, li { color: var(--ink-2); }
strong { color: var(--ink); font-weight: 600; }
a { color: var(--accent-ink); }
code { font: 13px/1.4 "JetBrains Mono", ui-monospace, Menlo, monospace; background: var(--panel); border: 1px solid var(--hair); border-radius: 4px; padding: 0 4px; }
blockquote { margin: 0 0 16px; padding: 10px 14px; border-left: 3px solid var(--hair); color: var(--ink-3); }
blockquote.draft { border: 1px solid var(--attn-line); border-left-width: 3px; background: var(--attn-fill); border-radius: 6px; }
blockquote.draft strong { color: var(--attn); }
.table { overflow-x: auto; margin: 8px 0 16px; }
table { border-collapse: collapse; width: 100%; font-size: 14px; }
th, td { text-align: left; vertical-align: top; padding: 8px 10px; border-bottom: 1px solid var(--hair); }
th { color: var(--ink); font-weight: 600; }
td { color: var(--ink-2); }
ul { padding-left: 20px; }
"#;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A link's target as a page: another legal text, an absolute URL, or none.
fn href(target: &str) -> Option<String> {
    if target.starts_with("https://") || target.starts_with("http://") {
        return Some(target.to_string());
    }
    let name = target.rsplit('/').next()?.strip_suffix(".md")?;
    DOCS.iter()
        .any(|(s, _, _)| *s == name && !target.contains(".."))
        .then(|| format!("/legal/{name}"))
}

/// Bold and links on text that is not code.
fn emphasis(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                out.push_str(&format!("<strong>{}</strong>", emphasis(&after[..end])));
                rest = &after[end + 2..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('[') {
            if let Some((text, tail)) = after.split_once("](") {
                if let Some((target, tail)) = tail.split_once(')') {
                    match href(target) {
                        Some(h) => {
                            out.push_str(&format!("<a href=\"{}\">{}</a>", esc(&h), emphasis(text)))
                        }
                        None => out.push_str(&emphasis(text)),
                    }
                    rest = tail;
                    continue;
                }
            }
        }
        let ch = rest.chars().next().unwrap_or(' ');
        out.push_str(&esc(&ch.to_string()));
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// Code spans first (their text stays as written), then emphasis.
fn inline(s: &str) -> String {
    let mut out = String::new();
    for (i, part) in s.split('`').enumerate() {
        if i % 2 == 1 {
            out.push_str(&format!("<code>{}</code>", esc(part)));
        } else {
            out.push_str(&emphasis(part));
        }
    }
    out
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|c| c.trim().to_string())
        .collect()
}

/// The markdown of one legal text, as HTML.
pub fn render(md: &str) -> String {
    let lines: Vec<&str> = md.lines().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim_end();
        let t = line.trim_start();
        if t.is_empty() {
            i += 1;
        } else if let Some(h) = t.strip_prefix("### ") {
            out.push_str(&format!("<h3>{}</h3>\n", inline(h)));
            i += 1;
        } else if let Some(h) = t.strip_prefix("## ") {
            out.push_str(&format!("<h2>{}</h2>\n", inline(h)));
            i += 1;
        } else if let Some(h) = t.strip_prefix("# ") {
            out.push_str(&format!("<h1>{}</h1>\n", inline(h)));
            i += 1;
        } else if t.starts_with('>') {
            let mut text = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                text.push(lines[i].trim_start().trim_start_matches('>').trim());
                i += 1;
            }
            let text = text.join(" ");
            let class = if text.contains("DRAFT") {
                " class=\"draft\" role=\"note\""
            } else {
                ""
            };
            out.push_str(&format!(
                "<blockquote{class}>{}</blockquote>\n",
                inline(&text)
            ));
        } else if t.starts_with('|') {
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                rows.push(lines[i]);
                i += 1;
            }
            out.push_str("<div class=\"table\"><table>\n");
            for (n, row) in rows.iter().enumerate() {
                let cs = cells(row);
                if cs
                    .iter()
                    .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':')))
                {
                    continue;
                }
                let tag = if n == 0 { "th" } else { "td" };
                let tr: String = cs
                    .iter()
                    .map(|c| format!("<{tag}>{}</{tag}>", inline(c)))
                    .collect();
                out.push_str(&format!("<tr>{tr}</tr>\n"));
            }
            out.push_str("</table></div>\n");
        } else if t.starts_with("- ") {
            out.push_str("<ul>\n");
            while i < lines.len() && lines[i].trim_start().starts_with("- ") {
                let mut item = vec![lines[i].trim_start()[2..].trim()];
                i += 1;
                // Continuation lines are indented and belong to the item.
                while i < lines.len()
                    && lines[i].starts_with(' ')
                    && !lines[i].trim().is_empty()
                    && !lines[i].trim_start().starts_with("- ")
                {
                    item.push(lines[i].trim());
                    i += 1;
                }
                out.push_str(&format!("<li>{}</li>\n", inline(&item.join(" "))));
            }
            out.push_str("</ul>\n");
        } else {
            let mut text = Vec::new();
            while i < lines.len() {
                let l = lines[i].trim();
                if l.is_empty()
                    || l.starts_with('#')
                    || l.starts_with('>')
                    || l.starts_with('|')
                    || l.starts_with("- ")
                {
                    break;
                }
                text.push(l);
                i += 1;
            }
            out.push_str(&format!("<p>{}</p>\n", inline(&text.join(" "))));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_what_the_legal_texts_use() {
        let html = render(
            "> **DRAFT — not confirmed.** Words\n> more.\n\n# Title\n\n## 1 · Part\n\nA *plain* line with `[OWNER: x]` and **bold**\nwrapped, [Privacy](privacy.md), [pricing](../pricing.md), <script>.\n\n- one\n  continued\n- two\n\n| A | B |\n|---|---|\n| `c` | d |\n",
        );
        assert!(html.contains("<blockquote class=\"draft\" role=\"note\"><strong>DRAFT — not confirmed.</strong> Words more.</blockquote>"), "{html}");
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<h2>1 · Part</h2>"));
        assert!(html.contains("<code>[OWNER: x]</code>"));
        assert!(html.contains("<strong>bold</strong> wrapped"));
        assert!(html.contains("<a href=\"/legal/privacy\">Privacy</a>"));
        assert!(html.contains(", pricing, &lt;script&gt;."), "{html}");
        assert!(html.contains("<li>one continued</li>"));
        assert!(html.contains("<tr><th>A</th><th>B</th></tr>"));
        assert!(html.contains("<tr><td><code>c</code></td><td>d</td></tr>"));
        assert!(!html.contains("---"));
    }
}
