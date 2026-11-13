//! A view per agent (decision 0031 §4): what the host draws in place of
//! main's thread when a person switches to an agent, or to a process's log.
//!
//! The view is one host-declared element, `agentview`, in the overlay
//! region: it covers the whole thread area. Its props are the agent's thread
//! from its start — read from the agent's own branch — and the host redraws
//! them as the branch grows, so a client follows it live by applying ops
//! like any other. A process's view is the tail of its log, read-only.
//!
//! Everything here is a pure function of what the store and the tasks say,
//! so it is tested without a run.

use orrery_proto::{ContentBlock, Outcome, TaskInfo};
use orrery_session::{TurnKind, TurnRow};
use serde_json::{Value, json};

/// The view's node id, in the overlay.
pub const NODE: &str = "agent-view";

/// The element the view is.
pub const EL: &str = "agentview";

/// At most this many items go out: the newest. A long thread keeps its
/// tail, which is what a person following it reads.
pub const MAX_ITEMS: usize = 400;

/// At most this many log lines go out, the newest.
pub const LOG_LINES: usize = 400;

/// At most this many bytes of a log are read, from its end.
const LOG_BYTES: u64 = 64 * 1024;

/// A call's main argument, for its one line (decision 0024): `bash` → the
/// command, `read` / `write` / `edit` → the path, `glob` / `grep` → the
/// pattern, anything else → its first string argument. First line only, cut
/// at 200 characters — the client cuts it to the row.
#[must_use]
pub fn main_arg(name: &str, input: &Value) -> String {
    let short = name.rsplit('.').next().unwrap_or(name);
    let key = match short {
        "bash" => Some("command"),
        "read" | "write" | "edit" => Some("path"),
        "glob" | "grep" => Some("pattern"),
        _ => None,
    };
    let text = key
        .and_then(|k| input.get(k))
        .and_then(Value::as_str)
        .or_else(|| {
            input
                .as_object()
                .and_then(|o| o.values().find_map(Value::as_str))
        })
        .map_or_else(
            || {
                if input.is_null() {
                    String::new()
                } else {
                    input.to_string()
                }
            },
            str::to_owned,
        );
    let first = text.lines().next().unwrap_or_default();
    if first.chars().count() > 200 {
        format!("{}…", first.chars().take(199).collect::<String>())
    } else {
        first.to_owned()
    }
}

fn outcome_word(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Failed { .. } => "failed",
        Outcome::Denied { .. } => "denied",
        Outcome::Cancelled { .. } => "cancelled",
        _ => "ok",
    }
}

/// An agent's thread as the view's items, oldest first, and how many model
/// passes it made: its brief (the first input), each message that reached
/// it, what it said, and each tool call as one folded line whose state its
/// result settles. `sent` is what the person typed into the view that its
/// thread does not show yet: drawn pending until it does.
#[must_use]
pub fn items_of(rows: &[TurnRow], sent: &[String]) -> (Vec<Value>, u32) {
    let mut items: Vec<Value> = Vec::new();
    let mut calls: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut turns = 0u32;
    let mut seen_input = false;
    let mut inputs: Vec<&str> = Vec::new();
    for row in rows {
        match &row.kind {
            TurnKind::User { input, .. } => {
                let text = input.text.trim();
                if text.is_empty() {
                    continue;
                }
                inputs.push(text);
                let t = if seen_input { "user" } else { "brief" };
                seen_input = true;
                items.push(json!({ "t": t, "text": text }));
            }
            TurnKind::Assistant { content, .. } => {
                turns += 1;
                for block in content {
                    match block {
                        ContentBlock::Text { text } if !text.trim().is_empty() => {
                            items.push(json!({ "t": "text", "text": text.trim() }));
                        }
                        ContentBlock::ToolUse { call, name, input } => {
                            calls.insert(call.to_string(), items.len());
                            items.push(json!({
                                "t": "tool",
                                "name": name,
                                "arg": main_arg(name, input),
                                "state": "running",
                            }));
                        }
                        _ => {}
                    }
                }
            }
            TurnKind::ToolResult { call, outcome, .. } => {
                if let Some(at) = calls.get(&call.to_string()) {
                    items[*at]["state"] = json!(outcome_word(outcome));
                }
            }
            _ => {}
        }
    }
    for s in sent {
        if !inputs.iter().any(|i| i.ends_with(s.trim())) {
            items.push(json!({ "t": "sent", "text": s }));
        }
    }
    let skip = items.len().saturating_sub(MAX_ITEMS);
    (items.split_off(skip), turns)
}

/// An agent's view: its header's facts and its thread.
#[must_use]
pub fn agent_props(
    id: &str,
    state: &str,
    age: &str,
    rows: &[TurnRow],
    sent: &[String],
    notes: &[String],
) -> Value {
    let (mut items, turns) = items_of(rows, sent);
    items.extend(notes.iter().map(|n| json!({ "t": "note", "text": n })));
    json!({
        "kind": "agent",
        "id": id,
        "name": id,
        "state": state,
        "age": age,
        "turns": turns,
        "items": items,
    })
}

/// A process's view: its header's facts and its log's last lines.
#[must_use]
pub fn process_props(task: &TaskInfo, now_ms: i64, log: &str) -> Value {
    let lines: Vec<&str> = log.lines().collect();
    let skip = lines.len().saturating_sub(LOG_LINES);
    let items: Vec<Value> = lines[skip..]
        .iter()
        .map(|l| json!({ "t": "log", "text": l.trim_end() }))
        .collect();
    let mut props = json!({
        "kind": "process",
        "id": task.id,
        "name": task.label,
        "state": task.state.word(),
        "age": orrery_agents::tasks::age(task.started_ms, now_ms),
        "items": items,
    });
    if let Some(port) = task.port {
        props["port"] = json!(port);
    }
    props
}

/// The end of a log file, as text: at most [`LOG_BYTES`] from its end,
/// starting on a whole line. Empty when it cannot be read.
#[must_use]
pub fn tail(path: &std::path::Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map_or(0, |m| m.len());
    let from = len.saturating_sub(LOG_BYTES);
    if f.seek(SeekFrom::Start(from)).is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    let _ = f.read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if from > 0 {
        text.split_once('\n')
            .map_or(text.clone(), |(_, rest)| rest.to_owned())
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_proto::{CallId, ExtId, ToolRef, UserInput};

    fn row(kind: TurnKind) -> TurnRow {
        TurnRow {
            id: orrery_proto::TurnId::new(),
            branch: orrery_proto::BranchId::new(),
            seq: orrery_proto::Seq(0),
            kind,
            created_at: 0,
        }
    }

    fn call(name: &str, input: Value) -> (CallId, TurnRow) {
        let call = CallId::new();
        let r = row(TurnKind::Assistant {
            by: orrery_proto::Origin::Main,
            content: vec![ContentBlock::ToolUse {
                call,
                name: name.into(),
                input,
            }],
            usage: orrery_proto::Usage::default(),
        });
        (call, r)
    }

    fn result(call: CallId, outcome: Outcome) -> TurnRow {
        row(TurnKind::ToolResult {
            call,
            r#ref: ToolRef {
                ext: ExtId::new("builtin").unwrap(),
                name: "bash".into(),
            },
            outcome,
        })
    }

    /// Decision 0031 §4: the brief, each call as one folded line whose
    /// result settles its state, what the agent said, and a message typed
    /// into the view pending until its thread shows it.
    #[test]
    fn an_agents_thread_is_its_brief_its_calls_and_what_it_said() {
        let (c1, a1) = call(
            "builtin.bash",
            json!({ "command": "dir /s\nmore", "timeout_ms": 5 }),
        );
        let (c2, a2) = call("builtin.read", json!({ "path": "src/lib.rs" }));
        let (_c3, a3) = call("builtin.glob", json!({ "pattern": "**/*.rs" }));
        let rows = vec![
            row(TurnKind::User {
                by: orrery_proto::Origin::Person,
                input: UserInput::text("find the top 3 folders"),
            }),
            a1,
            result(
                c1,
                Outcome::Ok {
                    surface: None,
                    value: Some(json!("…")),
                },
            ),
            a2,
            result(
                c2,
                Outcome::Failed {
                    code: "io".into(),
                    message: "no such file".into(),
                },
            ),
            row(TurnKind::User {
                by: orrery_proto::Origin::Person,
                input: UserInput::text("look in src only"),
            }),
            a3,
            row(TurnKind::Assistant {
                by: orrery_proto::Origin::Main,
                content: vec![ContentBlock::Text {
                    text: "The top 3: a, b, c.".into(),
                }],
                usage: orrery_proto::Usage::default(),
            }),
        ];
        let (items, turns) = items_of(&rows, &["look in src only".into(), "and tests".into()]);
        assert_eq!(turns, 4);
        let t: Vec<&str> = items.iter().map(|i| i["t"].as_str().unwrap()).collect();
        assert_eq!(t, ["brief", "tool", "tool", "user", "tool", "text", "sent"]);
        assert_eq!(items[1]["arg"], "dir /s");
        assert_eq!(items[1]["state"], "ok");
        assert_eq!(items[2]["state"], "failed");
        assert_eq!(items[4]["state"], "running", "no result yet");
        assert_eq!(items[4]["arg"], "**/*.rs");
        assert_eq!(
            items[6]["text"], "and tests",
            "only what the thread does not show yet"
        );
        let props = agent_props(
            "dir-finder-1",
            "running",
            "3m",
            &rows,
            &[],
            &["not delivered".into()],
        );
        assert_eq!(props["turns"], 4);
        assert_eq!(props["el"], Value::Null);
        assert_eq!(
            props["items"].as_array().unwrap().last().unwrap()["t"],
            "note"
        );
    }

    /// A long thread keeps its newest items.
    #[test]
    fn a_long_thread_keeps_its_tail() {
        let mut rows = vec![row(TurnKind::User {
            by: orrery_proto::Origin::Person,
            input: UserInput::text("brief"),
        })];
        for i in 0..(MAX_ITEMS + 10) {
            rows.push(row(TurnKind::Assistant {
                by: orrery_proto::Origin::Main,
                content: vec![ContentBlock::Text {
                    text: format!("step {i}"),
                }],
                usage: orrery_proto::Usage::default(),
            }));
        }
        let (items, turns) = items_of(&rows, &[]);
        assert_eq!(items.len(), MAX_ITEMS);
        assert_eq!(turns as usize, MAX_ITEMS + 10);
        assert_eq!(
            items.last().unwrap()["text"],
            format!("step {}", MAX_ITEMS + 9)
        );
    }

    /// A process's view is its log's last lines, read from the end.
    #[test]
    fn a_process_view_is_the_tail_of_its_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("t1.log");
        let body: String = (0..(LOG_LINES + 5))
            .map(|i| format!("line {i}\r\n"))
            .collect();
        std::fs::write(&log, body).unwrap();
        let task = TaskInfo {
            id: "t1".into(),
            kind: orrery_proto::TaskKind::Process,
            label: "pnpm dev".into(),
            state: orrery_proto::TaskState::Running,
            started_ms: 1_000,
            attached: false,
            agent: None,
            port: Some(5173),
            log: Some(log.display().to_string()),
            pid: None,
            exit: None,
        };
        let props = process_props(&task, 61_000, &tail(&log));
        assert_eq!(props["kind"], "process");
        assert_eq!(props["age"], "1m");
        assert_eq!(props["port"], 5173);
        let items = props["items"].as_array().unwrap();
        assert_eq!(items.len(), LOG_LINES);
        assert_eq!(
            items.last().unwrap()["text"],
            format!("line {}", LOG_LINES + 4)
        );
        assert_eq!(tail(&dir.path().join("missing.log")), "");
    }

    /// Decision 0024's rule, host side.
    #[test]
    fn the_main_argument_follows_decision_0024() {
        assert_eq!(
            main_arg("builtin.bash", &json!({ "command": "git diff\nx" })),
            "git diff"
        );
        assert_eq!(
            main_arg(
                "builtin.write",
                &json!({ "content": "big", "path": "a.rs" })
            ),
            "a.rs"
        );
        assert_eq!(
            main_arg("agents.spawn", &json!({ "name": "r", "task": "t" })),
            "r"
        );
        assert_eq!(main_arg("x.y", &json!({ "n": 3 })), r#"{"n":3}"#);
        assert_eq!(
            main_arg("builtin.bash", &json!({ "command": "y".repeat(300) }))
                .chars()
                .count(),
            200
        );
    }
}
