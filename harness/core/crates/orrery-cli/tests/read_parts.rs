//! Reading and searching exactly what was asked, through the binary: any part
//! of a file under a small cap, one file searched, and an argument no tool
//! takes said rather than dropped.

mod common;

use std::path::Path;

use common::{args, base, home_with, orrery_in};
use serde_json::{Value, json};

/// A 32k window's cap on one result (`tools.outputShare`, 10%), and no rule
/// beyond the defaults: a shell command would be refused.
const SMALL: &str = "[tools]\noutputMaxTokens = 3200\n";

struct Rig {
    home: tempfile::TempDir,
    dir: tempfile::TempDir,
}

impl Rig {
    fn new() -> Self {
        Self {
            home: home_with(SMALL),
            dir: common::workspace(),
        }
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.dir.path().join(name), text).unwrap();
    }

    /// What the model reads back from one call of `tool`.
    fn call(&self, tool: &str, input: &Value) -> String {
        let pass = pass(self.dir.path(), tool, input);
        let base = base(self.dir.path(), &[&pass, "text-turn.jsonl"]);
        let out = orrery_in(
            self.home.path(),
            &args(&base, &["run", "-p", "go", "--json"]),
        );
        common::jsonl(&out.stdout)
            .iter()
            .find(|e| e["type"] == "TOOL_CALL_RESULT")
            .and_then(|e| e["content"].as_str())
            .map(|content| {
                let value: Value = serde_json::from_str(content).unwrap_or(Value::Null);
                value["text"].as_str().unwrap_or(content).to_owned()
            })
            .unwrap_or_else(|| {
                panic!(
                    "no result: {}\n{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                )
            })
    }
}

fn pass(dir: &Path, tool: &str, input: &Value) -> String {
    let path = dir.join("call.jsonl");
    let call = "0192f3a0-0000-7000-8000-0000000000c1";
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    std::fs::write(
        &path,
        format!(
            "{{\"t\":\"started\",\"id\":\"m\"}}\n\
             {{\"t\":\"tool-use-start\",\"call\":\"{call}\",\"name\":\"{tool}\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"{call}\",\"json_fragment\":{fragment}}}\n\
             {{\"t\":\"tool-use-end\",\"call\":\"{call}\"}}\n\
             {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
        ),
    )
    .unwrap();
    path.display().to_string()
}

/// 1,500 lines, about 60 KB, with quotes and accents: they cost more in JSON
/// than on disk.
fn long() -> String {
    (1..=1500).fold(String::new(), |mut text, n| {
        text.push_str(&format!("line {n}: \"é\" and\tsome more words\r\n"));
        text
    })
}

/// The number after `offset ` in the last line, when it names a next call.
fn next(result: &str) -> Option<u64> {
    let last = result.lines().last()?;
    let (_, after) = last.rsplit_once("offset ")?;
    after.trim_end_matches([']', '.']).parse().ok()
}

// The agent can read any part of a file.

#[test]
fn lines_from_the_middle_of_a_long_file_arrive_whole() {
    let rig = Rig::new();
    rig.write("long.txt", &long());
    let got = rig.call(
        "builtin.read",
        &json!({ "path": "long.txt", "offset": 700, "limit": 21 }),
    );
    for n in [700, 710, 720] {
        assert!(got.contains(&format!("line {n}: \"é\"")), "{n}: {got}");
    }
    assert!(
        !got.contains("line 699:") && !got.contains("line 721:"),
        "{got}"
    );
    assert!(
        got.contains("[lines 700 to 720 of 1500. For more: offset 721]"),
        "{got}"
    );
}

#[test]
fn following_the_last_line_reads_the_whole_file() {
    let rig = Rig::new();
    let text = long();
    rig.write("long.txt", &text);
    let mut read = String::new();
    let mut offset = Some(1);
    let mut pages = 0;
    while let Some(at) = offset {
        let got = rig.call("builtin.read", &json!({ "path": "long.txt", "offset": at }));
        assert!(!got.contains("[cut:"), "the page fits the cap: {got}");
        offset = next(&got);
        read.push_str(&got[..got.rfind("[lines ").expect("it says which lines")]);
        pages += 1;
        assert!(pages < 20, "it ends");
    }
    assert!(pages > 3, "a small window takes several pages: {pages}");
    // Whether the last line stands on a line of its own is not the file's.
    assert_eq!(
        read.replace(['\r', '\n'], ""),
        text.replace(['\r', '\n'], "")
    );
}

#[test]
fn a_cut_output_names_the_call_that_reads_the_rest() {
    let rig = Rig::new();
    rig.write("long.txt", &long());
    let cut = rig.call(
        "builtin.grep",
        &json!({ "pattern": "^line", "max_matches": 1000 }),
    );
    let from: u64 = cut
        .split_once("read it with offset ")
        .and_then(|(_, rest)| rest.split_once('.'))
        .and_then(|(n, _)| n.parse().ok())
        .unwrap_or_else(|| panic!("it names the offset: {cut}"));
    let path = cut
        .split_once("whole output is in ")
        .and_then(|(_, rest)| rest.split_once(": read it"))
        .map(|(path, _)| path.to_owned())
        .expect("and the path");
    let got = rig.call(
        "builtin.read",
        &json!({ "path": path, "offset": from, "limit": 3 }),
    );
    assert!(!cut.contains(&format!("line {from}: ")), "left out: {cut}");
    assert!(got.contains(&format!("line {from}: ")), "{got}");
}

// Searching one file finds what is in it.

#[test]
fn searching_one_file_finds_a_line_of_its_middle() {
    let rig = Rig::new();
    rig.write("long.txt", &long());
    let got = rig.call(
        "builtin.grep",
        &json!({ "pattern": "^line 751:", "path": "long.txt" }),
    );
    assert!(got.contains("long.txt:751: line 751:"), "{got}");
}

#[test]
fn a_path_that_is_not_there_is_an_error() {
    let rig = Rig::new();
    for tool in ["builtin.grep", "builtin.glob"] {
        let got = rig.call(tool, &json!({ "pattern": "x", "path": "nowhere" }));
        assert!(got.contains("no such file or folder"), "{tool}: {got}");
        assert!(
            !got.contains("no match") && !got.contains("nothing matches"),
            "{tool}: {got}"
        );
    }
}

// A tool says which arguments it ignored.

#[test]
fn an_argument_the_tool_does_not_take_is_named() {
    let rig = Rig::new();
    rig.write("a.txt", "one\n");
    let got = rig.call("builtin.grep", &json!({ "pattern": "one", "glob": "*.rs" }));
    assert!(got.starts_with("[ignored: grep takes no `glob`."), "{got}");
    assert!(got.contains("a.txt:1: one"), "it still runs: {got}");
}

#[test]
fn an_append_is_refused_and_nothing_is_written() {
    let rig = Rig::new();
    rig.write("a.txt", "one\n");
    let got = rig.call(
        "builtin.write",
        &json!({ "path": "a.txt", "content": "two\n", "append": true }),
    );
    assert!(got.contains("append"), "{got}");
    let kept = std::fs::read_to_string(rig.dir.path().join("a.txt")).unwrap();
    assert_eq!(kept, "one\n");
}
