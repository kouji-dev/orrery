//! The real `claude` of this computer as a session of the desktop app: the launcher Orrery ships, in a terminal of a
//! real node, against a local mock. What the app does with an agent rests on that program's own behaviour: its hooks
//! (the state, the words a line is written from, the tool a permission is for), a paste, the keys of Allow and Deny,
//! and going on with a conversation. Run it with a new version of the program, and after a change of the launcher:
//!
//!     cargo test -p orrery-cli --test real_claude -- --ignored
//!
//! Limits: Claude Code asks for a permission only outside its auto mode, which is its default: the session here starts
//! in `manual`. Every variable that matters is given to the terminal itself: on Windows one gets the person's own.

mod common;
#[path = "../../../../extensions/crates/orrery-ext-provider-claude-code/tests/mock/mod.rs"]
mod mock;

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use base64::Engine as _;
use mock::{KEY, Mock, Reply, last_user};
use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(40);

fn b64(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(text)
}

/// A node in a home of its own, over `orrery node --stdio`.
struct Node {
    home: tempfile::TempDir,
    work: PathBuf,
    child: Child,
    to: Option<ChildStdin>,
    lines: Receiver<Value>,
    asked: usize,
    /// What the terminal printed, for a test that waits in vain.
    out: String,
    mock: Mock,
}

fn orrery(home: &Path, work: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    for (name, _) in std::env::vars_os() {
        if name
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("ORRERY_")
        {
            cmd.env_remove(name);
        }
    }
    cmd.env("ORRERY_HOME", home.join("orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("ProgramData", home.join("ProgramData"))
        .arg("--workspace")
        .arg(work)
        .args(args)
        .stderr(Stdio::null());
    cmd
}

impl Node {
    fn new(reply: fn(&Value) -> Reply) -> Self {
        let home = tempfile::tempdir().unwrap();
        // macOS: `/var` is a link, and Claude Code trusts the folder's real path.
        let root = if cfg!(windows) {
            home.path().to_owned()
        } else {
            home.path().canonicalize().unwrap()
        };
        let work = root.join("work");
        for dir in [&work, &root.join("claude")] {
            std::fs::create_dir(dir).unwrap();
        }
        // Set up, the folder trusted and the key approved: no question before the first prompt.
        let trusted = work.display().to_string().replace('\\', "/");
        let config = json!({
            "hasCompletedOnboarding": true, "theme": "dark",
            "customApiKeyResponses": { "approved": [&KEY[KEY.len() - 20..]], "rejected": [] },
            "projects": { trusted: { "hasTrustDialogAccepted": true } },
        });
        std::fs::write(root.join("claude/.claude.json"), config.to_string()).unwrap();
        let mut child = orrery(home.path(), &work, &["node", "--stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, lines) = channel();
        let out = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = serde_json::from_str::<Value>(&line).map(|v| tx.send(v));
            }
        });
        let to = child.stdin.take();
        let mut node = Self {
            home,
            work,
            child,
            to,
            lines,
            asked: 0,
            out: String::new(),
            mock: Mock::new(reply),
        };
        node.send(&json!({ "format": "json", "protocol": "1.0", "client": "test" }));
        node.next(|m| m.get("protocol").is_some());
        node
    }

    fn send(&mut self, v: &Value) {
        writeln!(self.to.as_mut().unwrap(), "{v}").unwrap();
    }

    fn next(&mut self, is: impl Fn(&Value) -> bool) -> Value {
        loop {
            let line = self.lines.recv_timeout(WAIT).expect("a line in time");
            if line["t"] == "terminal.output" {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(line["data"].as_str().unwrap());
                self.out.push_str(&String::from_utf8_lossy(&bytes.unwrap()));
            }
            if is(&line) {
                return line;
            }
        }
    }

    fn ask(&mut self, mut request: Value) -> Value {
        self.asked += 1;
        let id = format!("q{}", self.asked);
        request["id"] = json!(id);
        self.send(&request);
        self.next(|m| m["t"] == "reply" && m["reqId"] == id.as_str())
    }

    /// Starts the shipped launcher with `more` after its arguments, and waits until it takes a paste, as the app does.
    fn claude(&mut self, more: &[&str]) -> String {
        let toml = include_str!(
            "../../../../extensions/crates/orrery-ext-provider-claude-code/orrery.toml"
        );
        let toml: toml::Value = toml::from_str(toml).unwrap();
        let launcher = &toml["provides"]["launchers"][0];
        let own = launcher["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap());
        let args: Vec<&str> = own.chain(more.iter().copied()).collect();
        let env = json!({
            "ANTHROPIC_BASE_URL": self.mock.url, "ANTHROPIC_API_KEY": KEY,
            "CLAUDE_CONFIG_DIR": self.work.with_file_name("claude"),
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_AUTOUPDATER": "1",
        });
        let opened = self.ask(json!({
            "t": "terminal.open", "command": launcher["command"].as_str(), "args": args, "cwd": self.work,
            "cols": 110, "rows": 34, "state": launcher["state"].as_str(), "env": env,
        }));
        let id = opened["value"]["terminal"]
            .as_str()
            .unwrap_or_else(|| panic!("{opened}"))
            .to_owned();
        self.ask(json!({ "t": "terminal.attach", "terminal": id }));
        self.out.clear();
        while !(self.out.contains("\x1b[?2004h") && self.out.contains('❯')) {
            self.next(|m| m["t"] == "terminal.output");
        }
        id
    }

    /// The bytes the app types for a text: one paste, then Enter.
    fn paste(&mut self, id: &str, text: &str) -> Value {
        let data = b64(&format!("\x1b[200~{text}\x1b[201~\r"));
        self.ask(json!({ "t": "terminal.input", "terminal": id, "data": data, "guard": "asking" }))
    }

    /// The terminal's row, once `is` holds.
    fn until(&mut self, id: &str, what: &str, is: impl Fn(&Value) -> bool) -> Value {
        let began = Instant::now();
        loop {
            let list = self.ask(json!({ "t": "terminal.list" }));
            let rows = list["value"]["terminals"].as_array().unwrap();
            let row = rows.iter().find(|r| r["terminal"] == id).unwrap().clone();
            if is(&row) {
                return row;
            }
            assert!(began.elapsed() < WAIT, "{what}: {row}\n{}", self.shown());
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Waits for the answer to a prompt: `done` alone may still be the one before.
    fn said(&mut self, id: &str, answer: &str) -> Value {
        let began = Instant::now();
        loop {
            let said = self.ask(json!({ "t": "terminal.said", "terminal": id }))["value"].clone();
            if said["answer"] == answer {
                self.until(id, "its turn ends", |r| r["state"] == "done");
                return said;
            }
            assert!(began.elapsed() < WAIT, "{answer}: {said}\n{}", self.shown());
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The end of what the terminal printed, without its codes, and how often the model was asked.
    fn shown(&self) -> String {
        let mut text = String::new();
        let mut left = self.out.chars();
        while let Some(c) = left.next() {
            if c != '\x1b' {
                text.push(c);
            } else if left.next() == Some('[') {
                left.by_ref().find(|c| c.is_ascii_alphabetic());
            }
        }
        let from = text.char_indices().rev().nth(1500).map_or(0, |(i, _)| i);
        let seen = self.mock.seen();
        let last = seen.last().map(last_user).unwrap_or_default();
        format!(
            "asked {} times, last: {last}\n{}",
            seen.len(),
            &text[from..]
        )
    }

    fn close(&mut self, id: &str) {
        self.ask(json!({ "t": "terminal.close", "terminal": id }));
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        drop(self.to.take());
        let _ = orrery(self.home.path(), &self.work, &["node", "down"])
            .stdout(Stdio::null())
            .status();
        let _ = self.child.wait();
    }
}

fn reply(body: &Value) -> Reply {
    let last = last_user(body);
    // First: after a Deny the refused tool's result stands in the same message as the next prompt.
    if last.contains("AND-NOW") {
        Reply::Text("SECOND-ANSWER")
    } else if last.contains("tool_result") {
        Reply::Text("THE-TOOL-RAN")
    } else if last.contains("MAKE-THE-FOLDER")
        && body["tools"].as_array().is_some_and(|t| !t.is_empty())
    {
        Reply::Tool(
            "Bash",
            json!({ "command": "mkdir made", "description": "Make a folder" }),
        )
    } else {
        Reply::Text("FIRST-ANSWER")
    }
}

/// The requests of the conversation: those with tools. Claude Code asks for a title beside them.
fn turns(node: &Node) -> Vec<Value> {
    let seen = node.mock.seen();
    seen.into_iter()
        .filter(|b| b["tools"].as_array().is_some_and(|t| !t.is_empty()))
        .collect()
}

/// What New session, a comment, a review, a ticket and Allow and Deny rest on.
#[test]
#[ignore = "runs the real claude against a local mock"]
fn a_session_takes_text_says_its_words_and_is_answered() {
    let mut node = Node::new(reply);
    let id = node.claude(&[
        "--model",
        "sonnet",
        "--effort",
        "low",
        "--permission-mode",
        "manual",
    ]);

    // Several lines are one prompt, and the words a line is written from come from its hooks.
    let sent = node.paste(&id, "Rework refunds\n- line 12: say why\nfor all shops");
    assert_eq!(sent["ok"], true, "{sent}");
    let said = node.said(&id, "FIRST-ANSWER");
    assert_eq!(
        said["prompt"],
        "Rework refunds\n- line 12: say why\nfor all shops"
    );
    let first = turns(&node).remove(0);
    assert!(
        first["model"].as_str().unwrap().contains("sonnet"),
        "{}",
        first["model"]
    );
    assert_eq!(
        first["output_config"]["effort"], "low",
        "New session's Effort"
    );

    // A permission: which tool, and nothing else is typed into it.
    let made = node.work.join("made");
    let asks = |r: &Value| r["state"] == "needs-you" && r["ask"]["kind"] == "permission";
    assert_eq!(node.paste(&id, "MAKE-THE-FOLDER")["ok"], true);
    let ask = node.until(&id, "it asks", asks)["ask"].clone();
    assert_eq!(ask["tool"], "Bash", "{ask}");
    assert_eq!(node.paste(&id, "a comment")["code"], "asking");
    assert!(!made.exists());
    let answers = |node: &mut Node, ask: &Value, keys: &str| {
        let r = node.ask(
            json!({ "t": "terminal.answer", "terminal": id, "ask": ask["id"], "input": b64(keys) }),
        );
        assert_eq!(r["ok"], true, "{r}");
    };
    answers(&mut node, &ask, "1");
    node.said(&id, "THE-TOOL-RAN");
    assert!(made.exists(), "Allow runs the tool");

    std::fs::remove_dir(&made).unwrap();
    assert_eq!(node.paste(&id, "MAKE-THE-FOLDER")["ok"], true);
    let ask = node.until(&id, "it asks again", asks)["ask"].clone();
    let before = turns(&node).len();
    answers(&mut node, &ask, "\x1b");
    node.until(&id, "the question goes", |r| r.get("ask").is_none());
    // It takes the next text after a no.
    let taken = node.ask(json!({ "t": "terminal.input", "terminal": id, "data": b64("\x1b[200~AND-NOW\x1b[201~\r"), "guard": "asked" }));
    assert_eq!(taken["ok"], true, "{taken}");
    let said = node.said(&id, "SECOND-ANSWER");
    assert_eq!(
        said["prompt"], "Rework refunds\n- line 12: say why\nfor all shops",
        "the first one stays"
    );
    assert!(!made.exists(), "Deny runs nothing");
    assert_eq!(
        turns(&node).len(),
        before + 1,
        "a no asks the model nothing"
    );
    assert!(node.mock.keys(), "another key than the test's was sent");
    node.close(&id);
}

/// The launcher's `continue` (a stopped session's Start) and `resume` (a saved agent's).
#[test]
#[ignore = "runs the real claude against a local mock"]
fn a_stopped_session_goes_on_with_its_conversation() {
    let mut node = Node::new(reply);
    let id = node.claude(&["--model", "haiku"]);
    node.paste(&id, "Rework refunds");
    node.said(&id, "FIRST-ANSWER");
    node.close(&id);

    let projects = node.work.with_file_name("claude").join("projects");
    let folder = std::fs::read_dir(&projects)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut kept = std::fs::read_dir(folder)
        .unwrap()
        .filter_map(|f| Some(f.ok()?.path()));
    let session = kept
        .find(|f| f.extension().is_some_and(|e| e == "jsonl"))
        .unwrap();
    let session = session.file_stem().unwrap().to_str().unwrap().to_owned();
    for more in [&["--continue"][..], &["--resume", &session]] {
        let id = node.claude(&[&["--model", "haiku"], more].concat());
        node.paste(&id, "AND-NOW");
        node.said(&id, "SECOND-ANSWER");
        let last = turns(&node).pop().unwrap()["messages"].to_string();
        assert!(
            last.contains("Rework refunds") && last.contains("FIRST-ANSWER"),
            "{more:?}: {last}"
        );
        node.close(&id);
    }
    assert!(node.mock.keys());
}
