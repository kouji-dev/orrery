//! Rows as the design's goldens write them, and a comparison that says where
//! two renderings part.
//!
//! A row is `{ "t": text, "c": [[cells, classes], …] }`: its text cell by
//! cell, and runs of cells sharing classes. The 2-cell pixel mark is
//! `\u{E000}\u{E001}` with class `px:<state>`, the spinner `\u{E002}` with
//! `spin <cls>`. A block beside rows is `{ "blk": {…}, "lines": [row, …] }`.

use serde_json::{Value, json};

use crate::{Fill, Item, Line, Seg, hfit};

fn norm(c: &str) -> String {
    let mut v: Vec<&str> = c.split_whitespace().collect();
    v.sort_unstable();
    v.dedup();
    v.join(" ")
}

/// One line as a golden row, cut to `w` the way the design's page does.
#[must_use]
pub fn row(l: &Line, w: usize) -> Value {
    let mut text = String::new();
    let mut runs: Vec<(usize, String)> = Vec::new();
    let mut push = |ch: char, c: String, text: &mut String| {
        text.push(ch);
        match runs.last_mut() {
            Some((n, k)) if *k == c => *n += 1,
            _ => runs.push((1, c)),
        }
    };
    for s in hfit(l.clone(), w) {
        match s {
            Seg::T(x, c) => {
                let c = norm(&c);
                for ch in x.chars() {
                    push(ch, c.clone(), &mut text);
                }
            }
            Seg::Px(mark) => {
                let st = &mark.state;
                push('\u{E000}', format!("px:{st}"), &mut text);
                push('\u{E001}', format!("px:{st}"), &mut text);
            }
            Seg::Spin(c) => push('\u{E002}', norm(&format!("spin {c}")), &mut text),
            Seg::Blank(n) => {
                for _ in 0..n {
                    push(' ', "html".into(), &mut text);
                }
            }
        }
    }
    json!({ "t": text, "c": runs.into_iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>() })
}

/// An element's rows as golden rows.
#[must_use]
pub fn rows(items: &[Item], w: usize) -> Vec<Value> {
    items
        .iter()
        .map(|i| match i {
            Item::Line(l) => row(l, w),
            Item::Skip => json!({ "t": "", "c": [] }),
            Item::Blk(b) => {
                let mut blk = json!({ "w": b.w, "h": b.h, "state": Value::Null, "kind": "html" });
                if let Fill::Pixel(mark) = &b.fill {
                    blk["state"] = Value::String(mark.state.clone());
                    blk["kind"] = Value::String("pixel".into());
                    blk["anim"] = Value::String(mark.anim.clone());
                }
                json!({
                    "blk": blk,
                    "lines": b.lines.iter().map(|l| row(l, w - b.w)).collect::<Vec<_>>(),
                })
            }
        })
        .collect()
}

/// Normalise a golden row read from disk: classes sorted, so order is not a
/// difference.
#[must_use]
pub fn normalise(v: &Value) -> Value {
    if let Some(lines) = v.get("lines") {
        let mut o = v.clone();
        o["lines"] = Value::Array(
            lines
                .as_array()
                .into_iter()
                .flatten()
                .map(normalise)
                .collect(),
        );
        return o;
    }
    let runs = v["c"].as_array().cloned().unwrap_or_default();
    let mut merged: Vec<(u64, String)> = Vec::new();
    for r in runs {
        let n = r[0].as_u64().unwrap_or(0);
        let c = norm(r[1].as_str().unwrap_or(""));
        match merged.last_mut() {
            Some((m, k)) if *k == c => *m += n,
            _ => merged.push((n, c)),
        }
    }
    json!({ "t": v["t"], "c": merged.into_iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>() })
}

fn cell_classes(v: &Value) -> Vec<String> {
    let mut o = Vec::new();
    for r in v["c"].as_array().into_iter().flatten() {
        for _ in 0..r[0].as_u64().unwrap_or(0) {
            o.push(r[1].as_str().unwrap_or("").to_owned());
        }
    }
    o
}

/// What a set of classes paints in mono, where hue is gone: the ink, the
/// weight, the slant, the underline, reverse video, the caret. Two class sets
/// that paint the same are the same in mono.
#[must_use]
pub fn mono_paint(c: &str) -> String {
    let mut ink = "ink";
    let mut o: Vec<&str> = Vec::new();
    for k in c.split_whitespace() {
        match k {
            "d" | "dd" => ink = "ink-3",
            "b" => o.push("bold"),
            "it" => o.push("italic"),
            "u" | "hl2" => o.push("underline"),
            "sel" | "inv" | "btn" | "hl" | "sel2" => o.push("reverse"),
            "cur" => o.push("caret"),
            k if k.starts_with("px:") || k == "spin" || k == "html" => o.push(k),
            _ => {}
        }
    }
    if o.contains(&"reverse") {
        ink = "reverse";
        o.retain(|x| *x != "reverse");
    }
    o.push(ink);
    o.sort_unstable();
    o.dedup();
    o.join(" ")
}

fn mono_row(v: &Value) -> Value {
    if let Some(lines) = v.get("lines") {
        let mut o = v.clone();
        o["lines"] = Value::Array(
            lines
                .as_array()
                .into_iter()
                .flatten()
                .map(mono_row)
                .collect(),
        );
        return o;
    }
    let runs: Vec<Value> = v["c"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| json!([r[0], mono_paint(r[1].as_str().unwrap_or(""))]))
        .collect();
    normalise(&json!({ "t": v["t"], "c": runs }))
}

/// [`diff`], comparing what mono paints rather than class names.
#[must_use]
pub fn diff_mono(want: &[Value], got: &[Value]) -> Option<String> {
    let want: Vec<Value> = want.iter().map(mono_row).collect();
    let got: Vec<Value> = got.iter().map(mono_row).collect();
    diff(&want, &got)
}

/// Where two renderings first differ, as a sentence and both renderings in
/// plain text; `None` when they are the same.
#[must_use]
pub fn diff(want: &[Value], got: &[Value]) -> Option<String> {
    let want: Vec<Value> = want.iter().map(normalise).collect();
    let got: Vec<Value> = got.iter().map(normalise).collect();
    if want == got {
        return None;
    }
    let text = |rs: &[Value]| -> String {
        rs.iter()
            .map(|r| {
                if r.get("blk").is_some() {
                    let inner: Vec<String> = r["lines"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|l| l["t"].as_str().unwrap_or("").to_owned())
                        .collect();
                    format!("[blk {}] {}", r["blk"], inner.join(" ⏎ "))
                } else {
                    format!("|{}|", r["t"].as_str().unwrap_or(""))
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut first = String::new();
    for i in 0..want.len().max(got.len()) {
        let (a, b) = (want.get(i), got.get(i));
        if a == b {
            continue;
        }
        first = match (a, b) {
            (Some(a), Some(b)) if a.get("blk").is_none() && b.get("blk").is_none() => {
                let (at, bt) = (a["t"].as_str().unwrap_or(""), b["t"].as_str().unwrap_or(""));
                if at != bt {
                    format!("row {i}: text differs\n  want |{at}|\n  got  |{bt}|")
                } else {
                    let (ac, bc) = (cell_classes(a), cell_classes(b));
                    let j = ac
                        .iter()
                        .zip(&bc)
                        .position(|(x, y)| x != y)
                        .unwrap_or(ac.len().min(bc.len()));
                    format!(
                        "row {i}: classes differ at cell {j} ({:?}): want {:?}, got {:?}",
                        at.chars().nth(j).unwrap_or(' '),
                        ac.get(j),
                        bc.get(j)
                    )
                }
            }
            _ => format!("row {i}: want {a:?}\n  got {b:?}"),
        };
        break;
    }
    Some(format!(
        "{first}\n--- want\n{}\n--- got\n{}",
        text(&want),
        text(&got)
    ))
}
