//! A tool's output: capped where it enters the log, kept in a file when the
//! model does not get all of it, and cleared when room is needed (decision
//! 0119).

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use orrery_proto::{CallId, Outcome, ToolRef};
use serde_json::{Value, json};

/// What the model reads of an outcome, as text: a tool's `{text}` value as the
/// text itself, anything else as its JSON.
#[must_use]
pub(crate) fn model_text(outcome: &Outcome) -> String {
    text_of(outcome, Value::to_string).into_owned()
}

/// The same, as it is kept and cut: a value with no text is indented JSON, so
/// it has lines to cut at and to read by. One that indenting makes large stays
/// compact: a value nested deep can grow a hundred times.
#[must_use]
pub(crate) fn whole_text(outcome: &Outcome) -> Cow<'_, str> {
    text_of(outcome, |value| {
        indented(value).unwrap_or_else(|| value.to_string())
    })
}

/// `value` as indented JSON, unless that takes more than 4 MiB.
fn indented(value: &Value) -> Option<String> {
    struct Bounded(Vec<u8>);
    impl std::io::Write for Bounded {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.0.len() + buf.len() > 4 << 20 {
                return Err(std::io::ErrorKind::FileTooLarge.into());
            }
            self.0.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut out = Bounded(Vec::new());
    serde_json::to_writer_pretty(&mut out, value).ok()?;
    String::from_utf8(out.0).ok()
}

fn text_of(outcome: &Outcome, json: fn(&Value) -> String) -> Cow<'_, str> {
    match outcome {
        Outcome::Ok {
            value: Some(value), ..
        } => match value {
            Value::String(text) => text.into(),
            Value::Object(map) => map
                .get("text")
                .and_then(Value::as_str)
                .map_or_else(|| json(value).into(), Cow::from),
            other => json(other).into(),
        },
        Outcome::Ok {
            value: None,
            surface: Some(surface),
        }
        | Outcome::Truncated {
            surface: Some(surface),
            ..
        } => surface_text(surface, json).into(),
        other => serde_json::to_string(other).unwrap_or_default().into(),
    }
}

/// The words in a surface: its one `value` or `text`, when it has one.
fn surface_text(surface: &orrery_proto::Surface, json: fn(&Value) -> String) -> String {
    let value = serde_json::to_value(surface).unwrap_or_default();
    value
        .pointer("/kind/text")
        .or_else(|| value.pointer("/kind/value"))
        .and_then(Value::as_str)
        .map_or_else(|| json(&value), str::to_owned)
}

/// Where a call's whole output is kept.
#[must_use]
pub(crate) fn output_path(dir: &Path, session: &str, call: CallId) -> PathBuf {
    dir.join(session).join(format!("{call}.txt"))
}

/// Keep `text` at `path`, unless a copy is already there. `None` when it could
/// not be written: the model is told no copy was kept.
pub(crate) async fn keep(path: &Path, text: &str) -> Option<String> {
    if let Some(parent) = path.parent()
        && let Err(e) = tokio::fs::create_dir_all(parent).await
    {
        tracing::warn!(target: "orrery.kernel.output", error = %e, "the output folder could not be made");
        return None;
    }
    if tokio::fs::try_exists(path).await.unwrap_or(false) {
        return Some(path.display().to_string());
    }
    match tokio::fs::write(path, text).await {
        Ok(()) => Some(path.display().to_string()),
        Err(e) => {
            tracing::warn!(target: "orrery.kernel.output", error = %e, "a tool's output could not be kept");
            None
        }
    }
}

/// How many bytes of text the characters of `chars` that fit `room` are. The
/// room is counted as the cap counts it: in the bytes of their JSON.
pub(crate) fn fitting(chars: impl Iterator<Item = char>, room: usize) -> usize {
    let mut used = 0;
    chars
        .take_while(|c| {
            used += match c {
                '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
                '\0'..='\u{1f}' => 6,
                c => c.len_utf8(),
            };
            used <= room
        })
        .map(char::len_utf8)
        .sum()
}

/// `text` as the first and last parts that fit `cap` tokens, with a line saying
/// what was cut and where the rest is. A part ends at a line's end, unless that
/// would lose more than half of it.
#[must_use]
pub(crate) fn cut(text: &str, tokens: u64, cap: u64, path: Option<&str>) -> String {
    let room = usize::try_from(cap.saturating_mul(4)).unwrap_or(usize::MAX);
    // The line between the parts and what [`capped`] puts around them, where
    // the path is written twice.
    let around = 300 + 2 * path.map_or(0, |p| json!(p).to_string().len());
    // Most of what the cap allows, and half of it when the cap is tiny.
    let parts = (room / 10 * 9)
        .min(room.saturating_sub(around))
        .max(room / 2);
    let (head, tail) = (parts / 9 * 7, parts / 9 * 2);
    let mut to = fitting(text.chars(), head);
    // Never before the first part's end: a short text would be shown twice.
    let mut from = (text.len() - fitting(text.chars().rev(), tail)).max(to);
    let mut left = None;
    if to < from && text[to..from].contains('\n') {
        if let Some(end) = text[..to].rfind('\n').map(|i| i + 1)
            && end >= to / 2
        {
            to = end;
        }
        // From the byte before: the part may already start a line.
        if let Some(i) = text.as_bytes()[from - 1..].iter().position(|b| *b == b'\n')
            && i <= (text.len() - from) / 2
        {
            from += i;
        }
        let ends = |part: &str| part.matches('\n').count();
        let a = ends(&text[..to]) + 1;
        let b = ends(&text[..from]) + usize::from(!text[..from].ends_with('\n'));
        left = Some((a, b, text.lines().count()));
    }
    let (first, last) = (&text[..to], &text[from..]);
    let where_ = match (path, left) {
        (None, _) => "No copy could be kept.".to_owned(),
        (Some(p), None) => {
            format!("The whole output is in {p}: read parts of it with your tools.")
        }
        (Some(p), Some((a, b, lines))) => format!(
            "Lines {a} to {b} of {lines} are left out. The whole output is in {p}: read it with offset {a}."
        ),
    };
    let gap = if first.ends_with('\n') { "\n" } else { "\n\n" };
    format!(
        "{first}{gap}[cut: this output is {tokens} tokens and the limit is {cap}. {where_}]\n\n{last}"
    )
}

/// An outcome the model gets part of. The surface stays, so the thread shows
/// all of it.
#[must_use]
pub(crate) fn capped(
    outcome: Outcome,
    text: String,
    tokens: u64,
    cap: u64,
    path: Option<String>,
) -> Outcome {
    let surface = match outcome {
        Outcome::Ok { surface, .. } | Outcome::Truncated { surface, .. } => surface,
        Outcome::Failed { code, .. } => {
            return Outcome::Failed {
                code,
                message: text,
            };
        }
        other => return other,
    };
    Outcome::Ok {
        surface,
        value: Some(json!({
            "text": text,
            "capped": { "tokens": tokens, "cap": cap, "path": path },
        })),
    }
}

/// Whether `tool` can simply be run again to get its output back.
fn fetchable(tool: &ToolRef) -> bool {
    tool.ext.as_str() == "builtin" && matches!(tool.name.as_str(), "read" | "grep" | "glob")
}

/// The line that stands in for a cleared result (decision 0119 §2): what it
/// was, and how to get it back.
#[must_use]
pub(crate) fn cleared_line(
    tool: &ToolRef,
    input: Option<&Value>,
    text: &str,
    path: Option<&str>,
) -> String {
    let lines = text.lines().count();
    let about = input
        .and_then(|i| {
            ["path", "pattern", "command"]
                .iter()
                .find_map(|k| i.get(*k).and_then(Value::as_str))
        })
        .map_or_else(String::new, |what| {
            format!(" {}", what.chars().take(80).collect::<String>())
        });
    // Which part of a file a read was, so the same part can be asked for again.
    let part: String = ["offset", "limit"]
        .iter()
        .filter(|_| fetchable(tool))
        .filter_map(|k| Some((k, input?.get(*k).filter(|v| v.is_number())?)))
        .map(|(k, v)| format!(", {k} {v}"))
        .collect();
    let how = match path {
        Some(path) => format!("The whole output is in {path}."),
        None if fetchable(tool) => "Read it again if you need it.".to_owned(),
        None => "It was not kept.".to_owned(),
    };
    format!(
        "[cleared: {}{about}{part}, {lines} lines. {how}]",
        tool.name
    )
}

/// Whether a cleared result's output should be kept in a file first.
#[must_use]
pub(crate) fn keep_before_clearing(tool: &ToolRef) -> bool {
    !fetchable(tool)
}

/// Whether a result carries an image: cutting one leaves no image at all
/// (decision 0119, edge cases).
pub(crate) fn holds_image(outcome: &Outcome) -> bool {
    let Outcome::Ok {
        value: Some(value), ..
    } = outcome
    else {
        return false;
    };
    let is_image = |v: &Value| v.get("type").and_then(Value::as_str) == Some("image");
    is_image(value)
        || value
            .get("content")
            .and_then(Value::as_array)
            .is_some_and(|parts| parts.iter().any(is_image))
}

/// The calls a session's entries say were cleared, for a client that was not
/// there to see it (decision 0119, edge cases). A provider says how many, and
/// it clears oldest first among what may be fetched again.
#[must_use]
pub fn cleared_calls(
    entries: &[orrery_session::Entry],
    rows: &[orrery_session::TurnRow],
) -> std::collections::HashSet<orrery_proto::CallId> {
    use orrery_session::{EntryKind, TurnKind};
    let mut by_row = std::collections::HashSet::new();
    let mut by_provider = 0;
    for entry in entries {
        let EntryKind::ContextEdit { edits, .. } = &entry.kind else {
            continue;
        };
        if let Ok(list) = serde_json::from_value::<Vec<crate::shape::ContextEdit>>(edits.clone()) {
            for edit in list {
                if let crate::shape::ContextEdit::Clear { entry, .. } = edit {
                    by_row.insert(entry);
                }
            }
        } else if let Some(results) = edits
            .get(0)
            .and_then(|e| e.get("results"))
            .and_then(Value::as_u64)
        {
            by_provider = by_provider.max(results);
        }
    }
    let mut calls = std::collections::HashSet::new();
    for row in rows {
        if let TurnKind::ToolResult { call, .. } = &row.kind
            && by_row.contains(&row.id)
        {
            calls.insert(*call);
        }
    }
    calls.extend(
        rows.iter()
            .filter_map(|r| match &r.kind {
                TurnKind::ToolResult { call, r#ref, .. } if !keep_before_clearing(r#ref) => {
                    Some(*call)
                }
                _ => None,
            })
            .take(by_provider as usize),
    );
    calls
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_seen_where_a_tool_or_a_server_puts_it() {
        let ok = |value| Outcome::Ok {
            value: Some(value),
            surface: None,
        };
        assert!(holds_image(&ok(json!({ "type": "image", "data": "x" }))));
        assert!(holds_image(&ok(
            json!({ "content": [{ "type": "text" }, { "type": "image" }] })
        )));
        assert!(!holds_image(&ok(json!({ "text": "image" }))));
    }

    fn tool(name: &str) -> ToolRef {
        format!("builtin.{name}").parse().unwrap()
    }

    #[test]
    fn a_cut_keeps_both_ends_and_says_where_the_rest_is() {
        let text = format!("{}{}", "a".repeat(10_000), "z".repeat(10_000));
        let out = cut(&text, 5_000, 100, Some("/x/c.txt"));
        assert!(out.starts_with("aaa"));
        assert!(out.ends_with("zzz"));
        assert!(out.contains("this output is 5000 tokens and the limit is 100"));
        assert!(out.contains("/x/c.txt"));
        assert!(out.len() < 1_000, "{}", out.len());
    }

    #[test]
    fn a_cut_says_so_when_nothing_was_kept() {
        assert!(cut("hello", 5_000, 100, None).contains("No copy could be kept."));
    }

    #[test]
    fn a_cut_does_not_split_a_character() {
        let out = cut(&"é".repeat(1_000), 500, 10, None);
        assert!(out.contains('é'));
    }

    #[test]
    fn a_cut_fits_the_cap_whatever_the_text_is_made_of() {
        for piece in ["日本世界", "é", "\"\\", "\u{1}", "a\r\n", "word "] {
            let text = piece.repeat(20_000);
            // A window of 8k and of 32k, with a path as long as they get.
            for cap in [800, 3_200] {
                let path = format!("C:\\{}", "folder\\".repeat(20));
                let out = cut(&text, 99_999, cap, Some(&path));
                let whole = Outcome::Ok {
                    surface: None,
                    value: Some(json!({ "text": text })),
                };
                let size = capped(whole, out, 99_999, cap, Some(path)).model_len();
                assert!(size <= cap * 4, "{piece:?}: {size} of {}", cap * 4);
                assert!(size >= cap * 3, "{piece:?}: {size} of {}", cap * 4);
            }
        }
    }

    #[test]
    fn a_text_that_fits_is_not_shown_twice() {
        // Its value was over the cap for something else than its text.
        let out = cut("hello", 5_000, 100, None);
        assert_eq!(out.matches("hello").count(), 1, "{out}");
    }

    /// `from..=to` as numbered lines.
    fn numbered(from: usize, to: usize) -> String {
        (from..=to).map(|n| format!("line {n:03}\n")).collect()
    }

    #[test]
    fn a_cut_ends_at_lines_and_says_which_are_left_out() {
        // 10 bytes a line, as JSON; the room is 4000: 2800 from the head, 800 from the tail.
        let text = numbered(1, 900);
        let out = cut(&text, 2_025, 1_000, Some("/x/c.txt"));
        assert_eq!(
            out,
            format!(
                "{}\n[cut: this output is 2025 tokens and the limit is 1000. Lines 281 to 820 of 900 are left out. The whole output is in /x/c.txt: read it with offset 281.]\n\n{}",
                numbered(1, 280),
                numbered(821, 900)
            )
        );
        // The same without a copy: no line is named, for none can be read.
        let out = cut(&text, 2_025, 1_000, None);
        assert!(
            out.contains("limit is 1000. No copy could be kept.]"),
            "{out}"
        );
        assert!(out.ends_with(&numbered(821, 900)), "{out}");
    }

    #[test]
    fn a_part_that_already_ends_at_a_line_keeps_it() {
        // 10 bytes a line, as JSON: both parts fall exactly between two.
        let text = "12345678\n".repeat(1_000);
        let out = cut(&text, 2_500, 1_000, Some("/x/c.txt"));
        assert!(
            out.contains("Lines 281 to 920 of 1000 are left out."),
            "{out}"
        );
        assert!(out.contains("read it with offset 281."), "{out}");
    }

    #[test]
    fn a_cut_inside_one_line_names_no_line() {
        let text = format!("first\n{}\nlast", "x".repeat(10_000));
        let out = cut(&text, 2_500, 100, Some("/x/c.txt"));
        assert!(
            out.starts_with("first\nxxx") && out.ends_with("xxx\nlast"),
            "{out}"
        );
        assert!(
            out.contains("The whole output is in /x/c.txt: read parts of it with your tools."),
            "{out}"
        );
        assert!(!out.contains("left out"), "{out}");
    }

    #[test]
    fn a_long_line_does_not_empty_a_part() {
        // The head ends in line 2 and the tail starts in line 4, both long.
        let long = "x".repeat(5_000);
        let out = cut(
            &format!("a\n{long}\nb\n{long}\n"),
            2_500,
            100,
            Some("/x/c.txt"),
        );
        assert!(out.starts_with("a\nxxx") && out.ends_with("xxx\n"), "{out}");
        assert!(out.contains("Lines 2 to 4 of 4 are left out."), "{out}");
    }

    #[test]
    fn a_structured_value_is_kept_as_lines() {
        let ok = |value| Outcome::Ok {
            value: Some(value),
            surface: None,
        };
        let rows = ok(json!({ "rows": [1, 2] }));
        assert_eq!(whole_text(&rows), "{\n  \"rows\": [\n    1,\n    2\n  ]\n}");
        assert_eq!(model_text(&rows), r#"{"rows":[1,2]}"#);
        // One nested deep would grow a hundred times.
        let mut deep = json!(vec![0; 100_000]);
        for _ in 0..100 {
            deep = json!([deep]);
        }
        let deep = ok(json!({ "rows": deep }));
        assert_eq!(whole_text(&deep), model_text(&deep));
        // The text of a value is lent, not copied.
        let text = ok(json!({ "text": "hello" }));
        assert!(matches!(whole_text(&text), Cow::Borrowed("hello")));
    }

    #[test]
    fn a_cleared_read_says_which_part_it_was() {
        let line = cleared_line(
            &tool("read"),
            Some(&json!({ "path": "src/a.ts", "offset": 700, "limit": 20 })),
            "a\nb",
            None,
        );
        assert_eq!(
            line,
            "[cleared: read src/a.ts, offset 700, limit 20, 2 lines. Read it again if you need it.]"
        );
    }

    #[test]
    fn a_cleared_read_says_read_it_again() {
        let line = cleared_line(
            &tool("read"),
            Some(&json!({ "path": "src/a.ts" })),
            "a\nb\nc",
            None,
        );
        assert_eq!(
            line,
            "[cleared: read src/a.ts, 3 lines. Read it again if you need it.]"
        );
    }

    #[test]
    fn output_that_cannot_be_fetched_again_gives_its_path() {
        assert!(keep_before_clearing(&tool("bash")));
        assert!(!keep_before_clearing(&tool("read")));
        let line = cleared_line(
            &tool("bash"),
            Some(&json!({ "command": "make" })),
            "one",
            Some("/o/c.txt"),
        );
        assert_eq!(
            line,
            "[cleared: bash make, 1 lines. The whole output is in /o/c.txt.]"
        );
    }

    #[test]
    fn the_text_of_a_value_is_the_text_itself() {
        let out = Outcome::Ok {
            surface: None,
            value: Some(json!({ "text": "hello" })),
        };
        assert_eq!(model_text(&out), "hello");
    }

    #[tokio::test]
    async fn keeping_twice_keeps_the_first_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s/c.txt");
        assert!(keep(&path, "first").await.is_some());
        assert!(keep(&path, "second").await.is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
    }
}
