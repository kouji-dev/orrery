//! Plan 39 P5: the tool extensions are not compiled into `orrery`. `builtin`
//! loads as a process from the shipped `extensions/` folder beside the binary
//! (`cargo xtask dev-extensions --shipped`, staged by `common::shipped`), and a
//! `run -p` turn still calls `builtin.read` through it.

mod common;

use common::{CONTENTS, args, base, jsonl, orrery};

#[test]
fn run_p_calls_builtin_read_through_a_shipped_process_extension() {
    let dir = common::workspace();
    let base = base(dir.path(), &["tool-call.jsonl", "text-turn.jsonl"]);
    let out = orrery(&args(&base, &["run", "-p", "read it", "--json"]));
    assert_eq!(
        out.status.code(),
        Some(0),
        "exit 0; stderr was: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let frames = jsonl(&out.stdout);
    let result = frames
        .iter()
        .find(|f| f.get("type").and_then(serde_json::Value::as_str) == Some("TOOL_CALL_RESULT"))
        .expect("the tool call settled");
    let content = result
        .get("content")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    assert!(
        CONTENTS.contains("the-file-the-tool-really-read")
            && content.contains("the-file-the-tool-really-read"),
        "builtin.read returned the bytes on disk: {content}"
    );

    // The tool came from the shipped process, not from a native registration.
    let out = orrery(&args(&base, &["ext", "list", "--json"]));
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    let builtin = v["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["id"] == "builtin")
        .collect::<Vec<_>>();
    assert_eq!(builtin.len(), 1, "builtin is listed once: {v}");
    assert_eq!(builtin[0]["runtime"], "process", "{v}");
}
