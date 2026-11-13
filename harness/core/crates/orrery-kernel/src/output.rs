//! A tool's output: capped where it enters the log, kept in a file when the
//! model does not get all of it, and cleared when room is needed (decision
//! 0119).

use std::path::{Path, PathBuf};

use orrery_proto::{CallId, Outcome, ToolRef};
use serde_json::{Value, json};

/// What the model reads of an outcome, as text: a tool's `{text}` value as the
/// text itself, anything else as its JSON.
#[must_use]
pub(crate) fn model_text(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Ok {
            value: Some(value), ..
        } => match value {
            Value::String(text) => text.clone(),
            Value::Object(map) => map
                .get("text")
                .and_then(Value::as_str)
                .map_or_else(|| value.to_string(), str::to_owned),
            other => other.to_string(),
        },
        Outcome::Ok {
            value: None,
            surface: Some(surface),
        }
        | Outcome::Truncated {
            surface: Some(surface),
            ..
        } => surface_text(surface),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

/// The words in a surface: its one `value` or `text`, when it has one.
fn surface_text(surface: &orrery_proto::Surface) -> String {
    let value = serde_json::to_value(surface).unwrap_or_default();
    value
        .pointer("/kind/text")
        .or_else(|| value.pointer("/kind/value"))
        .and_then(Value::as_str)
        .map_or_else(|| value.to_string(), str::to_owned)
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

/// `text` as the first and last parts that fit `cap` tokens, with a line saying
/// what was cut and where the rest is.
#[must_use]
pub(crate) fn cut(text: &str, tokens: u64, cap: u64, path: Option<&str>) -> String {
    let room = usize::try_from(cap.saturating_mul(4)).unwrap_or(usize::MAX);
    let head = room / 10 * 7;
    let tail = room / 10 * 2;
    // Slice by byte offsets: no Vec<char> copy of a long output.
    let total = text.chars().count();
    let at = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
    let first = &text[..at(head)];
    let last = &text[at(total.saturating_sub(tail))..];
    let where_ = path.map_or_else(
        || "No copy could be kept.".to_owned(),
        |p| format!("The whole output is in {p}: read parts of it with your tools."),
    );
    format!(
        "{first}\n\n[cut: this output is {tokens} tokens and the limit is {cap}. {where_}]\n\n{last}"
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
    let how = match path {
        Some(path) => format!("The whole output is in {path}."),
        None if fetchable(tool) => "Read it again if you need it.".to_owned(),
        None => "It was not kept.".to_owned(),
    };
    format!("[cleared: {}{about}, {lines} lines. {how}]", tool.name)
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
    fn a_cut_of_multibyte_text_matches_a_char_count() {
        let text = "héllo日本世界".repeat(50);
        let out = cut(&text, 10, 4, None);
        // The room is 16 characters: 16 / 10 * 7 = 7 from the head, 2 from the tail.
        let chars: Vec<char> = text.chars().collect();
        let head: String = chars[..7].iter().collect();
        let tail: String = chars[chars.len() - 2..].iter().collect();
        assert_eq!(
            out,
            format!(
                "{head}\n\n[cut: this output is 10 tokens and the limit is 4. No copy could be kept.]\n\n{tail}"
            )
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
