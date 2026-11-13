//! Streaming markdown as rows.
//!
//! A line is final once its newline arrives: nothing drawn above the last
//! line ever changes. A half-open fence is code at once, so closing it later
//! only adds its `└`.
//!
//! The markup is formatted, not shown: a heading is its title (the accent,
//! bold; levels 1 and 2 underlined by a rule), emphasis is bold, italic or
//! struck through, a quote hangs off a bar, a list nests by its indent.

use super::highlight::{State, highlight};
use crate::{Col, Line, TRow, TableOpts, fit, g, t, table};

fn with(base: &str, extra: &str) -> String {
    format!("{base} {extra}").trim().to_owned()
}

/// The closing `mark` in `rest` after an opener of the same length, for a
/// span that neither starts nor ends on a space.
fn span<'a>(rest: &'a str, mark: &str) -> Option<&'a str> {
    let body = rest.strip_prefix(mark)?;
    if body.starts_with(' ') || body.starts_with(mark.chars().next()?) {
        return None;
    }
    let end = body.find(mark)?;
    let inner = &body[..end];
    (!inner.is_empty() && !inner.ends_with(' ')).then_some(inner)
}

fn inline(
    text: &str,
    base: &str,
    code: &str,
    link: Option<usize>,
    links: &mut usize,
    w: usize,
) -> Line {
    let mut o: Line = Vec::new();
    let mut buf = String::new();
    let flush = |buf: &mut String, o: &mut Line| {
        if !buf.is_empty() {
            o.push(t(std::mem::take(buf), base));
        }
    };
    // A byte offset and a slice: building the rest per character was quadratic in a line.
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let ch = rest.chars().next().expect("i is on a char boundary");
        let prev_word = text[..i]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        // Emphasis, longest marker first; `_` only at a word's edge, so
        // snake_case stays as written.
        let mut found = None;
        for (mark, extra) in [
            ("***", "b it"),
            ("**", "b"),
            ("__", "b"),
            ("~~", "st d"),
            ("*", "it"),
            ("_", "it"),
        ] {
            if mark.starts_with('_') && prev_word {
                continue;
            }
            if let Some(inner) = span(rest, mark) {
                let after = rest[mark.len() * 2 + inner.len()..].chars().next();
                if mark.starts_with('_') && after.is_some_and(char::is_alphanumeric) {
                    continue;
                }
                found = Some((mark.len(), inner.to_owned(), extra));
                break;
            }
        }
        if let Some((n, inner, extra)) = found {
            flush(&mut buf, &mut o);
            o.extend(inline(&inner, &with(base, extra), code, link, links, w));
            i += n * 2 + inner.len();
            continue;
        }
        if ch == '`'
            && let Some(end) = rest[1..].find('`')
        {
            flush(&mut buf, &mut o);
            o.push(t(&rest[1..=end], code));
            i += end + 2;
            continue;
        }
        if ch == '['
            && let Some(close) = rest.find("](")
            && let Some(end) = rest[close..].find(')')
        {
            flush(&mut buf, &mut o);
            let label = &rest[1..close];
            let url = &rest[close + 2..close + end];
            let focused = link == Some(*links);
            *links += 1;
            o.push(t(label, if focused { "u b sel" } else { "u ac" }));
            let shown = url
                .trim_start_matches("https://")
                .trim_start_matches("http://");
            o.push(t(
                if w >= 60 {
                    format!(" ({shown})")
                } else {
                    String::new()
                },
                "d",
            ));
            i += close + end + 1;
            continue;
        }
        buf.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut buf, &mut o);
    o
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|c| c.trim().to_owned())
        .collect()
}

/// A thematic break: three or more of one of `-*_`, spaces allowed.
fn is_break(s: &str) -> bool {
    let s: String = s.chars().filter(|c| *c != ' ').collect();
    s.len() >= 3 && ['-', '*', '_'].iter().any(|m| s.chars().all(|c| c == *m))
}

/// The leading indent in columns, a tab counting four.
fn indent(raw: &str) -> usize {
    raw.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

/// A list item: its marker (`•`-ish or `3.`) and its text.
fn item(trimmed: &str) -> Option<(Option<String>, &str)> {
    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
    {
        return Some((None, rest));
    }
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 9 {
        return None;
    }
    let rest = &trimmed[digits..];
    let rest = rest
        .strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))?;
    Some((Some(trimmed[..digits].to_owned()), rest))
}

/// Markdown source as rows at `w` columns.
#[must_use]
pub fn render(src: &str, w: usize, m: bool, streaming: bool, link: Option<usize>) -> Vec<Line> {
    render_from(src, &Mark::default(), w, m, streaming, link).0
}

/// Where a render can pick up again: every line before `byte` is finished, and drew `rows`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Mark {
    /// The start of the first line whose rows may still change.
    pub byte: usize,
    /// Rows the lines before it drew.
    pub rows: usize,
    fence: Option<String>,
    /// Inside a fence: a comment or string the line before left open.
    hl: State,
    links: usize,
}

/// The rows of `src` from `from` on, and the mark before the group that holds the last line.
pub(crate) fn render_from(
    src: &str,
    from: &Mark,
    w: usize,
    m: bool,
    streaming: bool,
    link: Option<usize>,
) -> (Vec<Line>, Mark) {
    let code = if m { "i" } else { "code" };
    let mut o: Vec<Line> = Vec::new();
    let mut links = from.links;
    let lines: Vec<&str> = src[from.byte..].split('\n').collect();
    let mut i = 0;
    let mut fence: Option<String> = from.fence.clone();
    let mut hl = from.hl.clone();
    let mut at = from.clone();
    let (mut seen, mut byte) = (0, from.byte);
    while i < lines.len() {
        // The lines before `i` are finished: the last line is only consumed after this.
        for l in &lines[seen..i] {
            byte += l.len() + 1;
        }
        seen = i;
        at = Mark {
            byte,
            rows: from.rows + o.len(),
            fence: fence.clone(),
            hl: hl.clone(),
            links,
        };
        let raw = lines[i];
        let last = i + 1 == lines.len();
        if let Some(lang) = &fence {
            if raw.trim_start().starts_with("```") {
                o.push(vec![t("└", "dd")]);
                fence = None;
                hl = State::default();
            } else {
                let (coloured, next) = highlight(lang, raw, &hl, m);
                hl = next;
                let mut l = vec![t("│ ", "dd")];
                l.extend(coloured);
                o.push(l);
            }
            i += 1;
            continue;
        }
        if let Some(lang) = raw.trim_start().strip_prefix("```") {
            o.push(vec![t("┌ ", "dd"), t(lang.trim(), "d")]);
            fence = Some(lang.trim().to_owned());
            i += 1;
            continue;
        }
        if raw.trim_start().starts_with('|') {
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                rows.push(lines[i]);
                i += 1;
            }
            let parsed: Vec<Vec<String>> = rows.iter().map(|r| cells(r)).collect();
            let sep = parsed.get(1).is_some_and(|r| {
                r.iter()
                    .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':'))
            });
            let n = parsed[0].len();
            let even = parsed.iter().all(|r| r.len() == n);
            if sep && even {
                let cols: Vec<Col> = parsed[0]
                    .iter()
                    .enumerate()
                    .map(|(j, h)| {
                        let wd = parsed
                            .iter()
                            .map(|r| crate::chars(&r[j]))
                            .max()
                            .unwrap_or(1);
                        Col {
                            h: h.clone(),
                            w: wd,
                            ..Default::default()
                        }
                    })
                    .collect();
                let body: Vec<TRow> = parsed[2..]
                    .iter()
                    .map(|r| TRow {
                        c: r.iter().map(|c| (c.clone(), None)).collect(),
                        ..Default::default()
                    })
                    .collect();
                o.extend(table(&cols, &body, w, &TableOpts::default()));
            } else {
                for r in &rows {
                    o.push(vec![t(*r, "i")]);
                }
                o.push(fit(
                    vec![
                        g(m, "▲", "warn", "at"),
                        t(" table has uneven rows; shown as text", "d"),
                    ],
                    w,
                ));
            }
            continue;
        }
        let trimmed = raw.trim_start();
        if let Some(level) = (1..=6).find(|n| {
            trimmed.starts_with(&format!("{} ", "#".repeat(*n))) || trimmed == "#".repeat(*n)
        }) {
            let title = trimmed[level..].trim().trim_end_matches('#').trim_end();
            let base = if level <= 3 { "b ac" } else { "b" };
            o.push(inline(title, base, code, link, &mut links, w));
            // The rule only under a finished line, so a streaming title does
            // not drag it along.
            if level <= 2 && !(streaming && last) {
                let n = crate::chars(title).clamp(1, w.max(1));
                o.push(vec![if level == 1 {
                    t("━".repeat(n), "ac")
                } else {
                    t("─".repeat(n), "dd")
                }]);
            }
        } else if is_break(trimmed) {
            o.push(vec![t("─".repeat(w.max(1)), "dd")]);
        } else if trimmed.starts_with('>') {
            let mut depth = 0;
            let mut rest = trimmed;
            while let Some(r) = rest.strip_prefix('>') {
                depth += 1;
                rest = r.trim_start();
            }
            let mut l = vec![t("│ ".repeat(depth), "dd")];
            l.extend(inline(rest, "d2 it", code, link, &mut links, w));
            o.push(l);
        } else if let Some((num, text)) = item(trimmed) {
            let depth = indent(raw) / 2;
            let pad = "  ".repeat(depth);
            let mut l = vec![match &num {
                Some(n) => t(format!("{pad}{n}. "), "ac"),
                None => t(format!("{pad}{} ", ["•", "◦", "▪"][depth % 3]), "ac"),
            }];
            let task = text.strip_prefix("[ ] ").map(|r| (false, r)).or_else(|| {
                text.strip_prefix("[x] ")
                    .or_else(|| text.strip_prefix("[X] "))
                    .map(|r| (true, r))
            });
            match task {
                Some((done, r)) => {
                    l.push(if done {
                        g(m, "■", "x", "ok")
                    } else {
                        g(m, "□", " ", "d")
                    });
                    l.push(t(" ", ""));
                    l.extend(inline(
                        r,
                        if done { "d st" } else { "i" },
                        code,
                        link,
                        &mut links,
                        w,
                    ));
                }
                None => l.extend(inline(text, "i", code, link, &mut links, w)),
            }
            o.push(l);
        } else if trimmed.is_empty() {
            o.push(Vec::new());
        } else {
            o.push(inline(trimmed, "i", code, link, &mut links, w));
        }
        i += 1;
    }
    if streaming && let Some(l) = o.last_mut() {
        l.push(t(" ", "cur"));
    }
    (o.into_iter().map(|l| fit(l, w)).collect(), at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Seg;

    fn runs(l: &Line) -> Vec<(String, String)> {
        l.iter()
            .filter_map(|s| {
                if let Seg::T(x, c) = s {
                    Some((x.clone(), c.clone()))
                } else {
                    None
                }
            })
            .collect()
    }

    fn text(l: &Line) -> String {
        runs(l).into_iter().map(|(x, _)| x).collect()
    }

    #[test]
    fn headings_drop_their_hashes_and_carry_the_level() {
        let o = render(
            "# Title\n## Sub\n### Third\n#### Fourth",
            40,
            false,
            false,
            None,
        );
        let rows: Vec<String> = o.iter().map(text).collect();
        assert_eq!(rows, ["Title", "━━━━━", "Sub", "───", "Third", "Fourth"]);
        assert_eq!(runs(&o[0]), [("Title".into(), "b ac".into())]);
        assert_eq!(runs(&o[1])[0].1, "ac");
        assert_eq!(runs(&o[5]), [("Fourth".into(), "b".into())]);
    }

    #[test]
    fn a_streaming_title_has_no_rule_yet() {
        let o = render("# Tit", 40, false, true, None);
        assert_eq!(o.len(), 1);
    }

    #[test]
    fn emphasis_is_formatted_not_shown() {
        let o = render(
            "a **b** *c* ~~d~~ ***e*** snake_case_name _f_",
            80,
            false,
            false,
            None,
        );
        let r = runs(&o[0]);
        assert_eq!(text(&o[0]), "a b c d e snake_case_name f");
        assert!(r.contains(&("b".into(), "i b".into())));
        assert!(r.contains(&("c".into(), "i it".into())));
        assert!(r.contains(&("d".into(), "i st d".into())));
        assert!(r.contains(&("e".into(), "i b it".into())));
        assert!(r.contains(&("f".into(), "i it".into())));
    }

    #[test]
    fn lists_nest_quotes_hang_and_breaks_rule() {
        let o = render(
            "- a\n  - b\n    - c\n1. one\n- [ ] todo\n- [x] done\n> quoted\n---",
            20,
            false,
            false,
            None,
        );
        let rows: Vec<String> = o.iter().map(text).collect();
        assert_eq!(
            rows,
            [
                "• a",
                "  ◦ b",
                "    ▪ c",
                "1. one",
                "• □ todo",
                "• ■ done",
                "│ quoted",
                "─".repeat(20).as_str()
            ]
        );
        assert_eq!(runs(&o[6])[1].1, "d2 it");
        let mono = render("- [x] done", 20, true, false, None);
        assert_eq!(text(&mono[0]), "• [x] done");
    }

    fn own(r: &[(&str, &str)]) -> Vec<(String, String)> {
        r.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    #[test]
    fn a_tagged_fence_is_coloured_an_untagged_one_is_not() {
        let o = render(
            "```rs\nlet a = 1;\n```\n```\nlet a = 1;\n```",
            40,
            false,
            false,
            None,
        );
        assert_eq!(
            runs(&o[1]),
            own(&[
                ("│ ", "dd"),
                ("let", "ck"),
                (" a = ", "i"),
                ("1", "cn"),
                (";", "i")
            ])
        );
        assert_eq!(runs(&o[4]), own(&[("│ ", "dd"), ("let a = 1;", "i")]));
    }

    /// A comment open at one line's end colours the next, also when the render resumes from a mark.
    #[test]
    fn a_fence_carries_its_open_comment_line_to_line() {
        let src = "```ts\n/* a\nb */ x\n```";
        let o = render(src, 40, false, false, None);
        assert_eq!(runs(&o[2])[1], ("b */".into(), "cc".into()));
        let (_, mark) = render_from("```ts\n/* a\nb", &Mark::default(), 40, false, true, None);
        let (rest, _) = render_from(src, &mark, 40, false, false, None);
        assert_eq!(rest[0], o[2]);
    }
}
