//! Plan 51 · ACP both ways, through the real binary. Fixture provider and the
//! scripted fixture agent only: no model, no network.
//!
//! - `orrery acp` (part A): an editor's JSON-RPC on stdin and stdout, a turn,
//!   consent answered in the editor, and `session/load` from the store.
//! - `orrery install acp:<id>` (part B): an agent from a local registry, then
//!   `orrery run -p` and `--json` on it.
//!
//! Before: `cargo xtask dev-extensions --shipped` (stages `acp` beside the
//! binary) and `cargo build -p orrery-ext-acp --example fixture_agent`.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use common::{FINAL_TAIL, base, home_with, orrery_in, workspace};
use serde_json::{Value, json};

const RULES: &str = "[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\nask = [\"write(./docs/**)\"]\n";

/// `orrery acp` with an editor's two pipes.
struct Editor {
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<Value>,
    next: u64,
}

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Editor {
    fn start(dir: &Path, home: &Path, streams: &[&str]) -> Self {
        let mut args = base(dir, streams);
        args.push("acp".to_owned());
        Self::with_args(&args, home)
    }

    fn with_args(args: &[String], home: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
            .args(args)
            .env("ORRERY_SHIPPED_DIR", common::shipped())
            .env_remove("ORRERY_HOME")
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("ProgramData", home.join("ProgramData"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the orrery binary runs");
        let stdout = child.stdout.take().expect("stdout");
        let stdin = child.stdin.take().expect("stdin");
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                // stdout is JSON-RPC only: anything else fails here.
                let value: Value = serde_json::from_str(&line)
                    .unwrap_or_else(|e| panic!("stdout is not JSON-RPC: {e}: {line}"));
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            lines,
            next: 0,
        }
    }

    fn send(&mut self, value: &Value) {
        writeln!(self.stdin, "{value}").expect("stdin");
        self.stdin.flush().expect("flush");
    }

    fn request(&mut self, method: &str, params: Value) -> u64 {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    /// Every message until the answer to `id`, and the answer. `on` answers
    /// the agent's own requests on the way.
    fn until(
        &mut self,
        id: u64,
        mut on: impl FnMut(&Value) -> Option<Value>,
    ) -> (Vec<Value>, Value) {
        let mut seen = Vec::new();
        loop {
            let message = self
                .lines
                .recv_timeout(Duration::from_secs(60))
                .unwrap_or_else(|_| panic!("no answer to {id}; saw {seen:#?}"));
            if message["id"].as_u64() == Some(id) && message.get("method").is_none() {
                return (seen, message);
            }
            if message.get("method").is_some()
                && message.get("id").is_some()
                && let Some(result) = on(&message)
            {
                let reply = json!({ "jsonrpc": "2.0", "id": message["id"], "result": result });
                self.send(&reply);
            }
            seen.push(message);
        }
    }
}

fn texts(seen: &[Value], kind: &str) -> String {
    seen.iter()
        .filter(|m| m["params"]["update"]["sessionUpdate"] == kind)
        .filter_map(|m| m["params"]["update"]["content"]["text"].as_str())
        .collect()
}

fn open(editor: &mut Editor, dir: &Path) -> String {
    let id = editor.request(
        "initialize",
        json!({ "protocolVersion": 1, "clientCapabilities": {} }),
    );
    let (_, init) = editor.until(id, |_| None);
    assert_eq!(init["result"]["protocolVersion"], 1, "{init}");
    assert_eq!(
        init["result"]["agentCapabilities"]["loadSession"], true,
        "{init}"
    );
    let id = editor.request(
        "session/new",
        json!({ "cwd": dir.display().to_string(), "mcpServers": [] }),
    );
    let (_, made) = editor.until(id, |_| None);
    made["result"]["sessionId"]
        .as_str()
        .unwrap_or_else(|| panic!("no session: {made}"))
        .to_owned()
}

fn prompt(editor: &mut Editor, session: &str, text: &str) -> u64 {
    editor.request(
        "session/prompt",
        json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] }),
    )
}

#[test]
fn an_editor_runs_a_turn_and_loads_it_back() {
    let (dir, home) = (workspace(), home_with(""));
    std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
    let session = {
        let mut editor = Editor::start(dir.path(), home.path(), &["text-turn.jsonl"]);
        let session = open(&mut editor, dir.path());
        let id = prompt(&mut editor, &session, "what is in this workspace?");
        let (seen, answer) = editor.until(id, |_| None);
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        assert!(
            texts(&seen, "agent_message_chunk").contains(FINAL_TAIL),
            "{seen:#?}"
        );
        session
    };
    // Another editor process, the same folder: the thread comes back.
    let mut editor = Editor::start(dir.path(), home.path(), &["text-turn.jsonl"]);
    let id = editor.request("initialize", json!({ "protocolVersion": 1 }));
    editor.until(id, |_| None);
    let id = editor.request(
        "session/load",
        json!({ "sessionId": session, "cwd": dir.path().display().to_string(), "mcpServers": [] }),
    );
    let (seen, loaded) = editor.until(id, |_| None);
    assert!(loaded.get("error").is_none(), "{loaded}");
    assert!(
        texts(&seen, "user_message_chunk").contains("what is in this workspace?"),
        "{seen:#?}"
    );
    assert!(
        texts(&seen, "agent_message_chunk").contains(FINAL_TAIL),
        "{seen:#?}"
    );
}

/// A part of a live session's id, or another form of it, never opens it a second time over the first.
#[test]
fn a_thread_is_loaded_by_its_exact_id_only() {
    let (dir, home) = (workspace(), home_with(""));
    std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
    let mut editor = Editor::start(dir.path(), home.path(), &["text-turn.jsonl"]);
    let session = open(&mut editor, dir.path());
    let id = prompt(&mut editor, &session, "hello");
    editor.until(id, |_| None);
    let part = session[..8].to_owned();
    for other in [
        part,
        String::new(),
        session.to_uppercase(),
        session.replace('-', ""),
    ] {
        for method in ["session/load", "session/resume"] {
            let id = editor.request(
                method,
                json!({ "sessionId": other, "cwd": dir.path().display().to_string(), "mcpServers": [] }),
            );
            let (_, answer) = editor.until(id, |_| None);
            let why = answer["error"]["message"].as_str().unwrap_or_default();
            assert!(why.contains("session/list"), "{method} `{other}`: {answer}");
        }
    }
    let id = editor.request(
        "session/load",
        json!({ "sessionId": session, "cwd": dir.path().display().to_string(), "mcpServers": [] }),
    );
    let (_, answer) = editor.until(id, |_| None);
    assert!(answer.get("error").is_none(), "the live one: {answer}");
}

#[test]
fn consent_is_answered_in_the_editor() {
    for (answer, written) in [("allow-once", true), ("deny", false)] {
        let (dir, home) = (workspace(), home_with(RULES));
        std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
        std::fs::create_dir_all(dir.path().join("docs")).unwrap();
        let mut editor = Editor::start(
            dir.path(),
            home.path(),
            &["tool-call-write-docs.jsonl", "text-turn.jsonl"],
        );
        let session = open(&mut editor, dir.path());
        let id = prompt(&mut editor, &session, "write the notes");
        let mut asked = Vec::new();
        let (seen, done) = editor.until(id, |m| {
            (m["method"] == "session/request_permission").then(|| {
                asked.push(m.clone());
                json!({ "outcome": { "outcome": "selected", "optionId": answer } })
            })
        });
        assert_eq!(asked.len(), 1, "asked once: {asked:#?}");
        let kinds: Vec<&str> = asked[0]["params"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|o| o["kind"].as_str())
            .collect();
        assert_eq!(
            kinds,
            ["allow_once", "allow_always", "reject_once", "reject_always"]
        );
        assert_eq!(done["result"]["stopReason"], "end_turn", "{done}");
        assert!(
            seen.iter()
                .any(|m| m["params"]["update"]["sessionUpdate"] == "tool_call"),
            "the tool call is shown: {seen:#?}"
        );
        assert_eq!(
            dir.path().join("docs/notes.md").exists(),
            written,
            "{answer}"
        );
    }
}

#[test]
fn the_mode_picker_switches_consent_and_saves_it() {
    let (dir, home) = (workspace(), home_with(RULES));
    std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let mut editor = Editor::start(
        dir.path(),
        home.path(),
        &["tool-call-write-docs.jsonl", "text-turn.jsonl"],
    );
    let id = editor.request("initialize", json!({ "protocolVersion": 1 }));
    editor.until(id, |_| None);
    let id = editor.request(
        "session/new",
        json!({ "cwd": dir.path().display().to_string(), "mcpServers": [] }),
    );
    let (_, made) = editor.until(id, |_| None);
    let mode = &made["result"]["configOptions"][1];
    assert_eq!(mode["id"], "mode", "{made}");
    assert_eq!(mode["category"], "mode", "{made}");
    assert_eq!(
        mode["currentValue"], "once",
        "asked first by default: {made}"
    );
    let session = made["result"]["sessionId"].as_str().unwrap().to_owned();
    let id = editor.request(
        "session/set_config_option",
        json!({ "sessionId": session, "configId": "mode", "value": "always" }),
    );
    let (_, set) = editor.until(id, |_| None);
    assert_eq!(
        set["result"]["configOptions"][1]["currentValue"], "always",
        "{set}"
    );
    // A write the rules mark `ask` now runs without the editor being asked.
    let id = prompt(&mut editor, &session, "write the notes");
    let mut asked = 0;
    let (_, done) = editor.until(id, |m| {
        (m["method"] == "session/request_permission").then(|| {
            asked += 1;
            json!({ "outcome": { "outcome": "cancelled" } })
        })
    });
    assert_eq!(asked, 0, "nothing asked: {done}");
    assert!(dir.path().join("docs/notes.md").exists(), "written: {done}");
    // Saved as the `consent` key: the file alone carries the choice.
    let config = std::fs::read_to_string(home.path().join(".orrery/config.toml")).unwrap();
    assert!(config.contains("consent = \"always\""), "{config}");
}

#[test]
fn a_session_new_without_a_model_asks_to_set_one_up() {
    let (dir, home) = (workspace(), home_with(""));
    std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
    let mut editor = Editor::start(dir.path(), home.path(), &[]);
    // An editor that runs terminal sign-ins (Zed) is offered `orrery` itself.
    let id = editor.request(
        "initialize",
        json!({ "protocolVersion": 1, "clientCapabilities": { "auth": { "terminal": true } } }),
    );
    let (_, init) = editor.until(id, |_| None);
    assert_eq!(
        init["result"]["authMethods"][0]["type"], "terminal",
        "{init}"
    );
    let id = editor.request(
        "session/new",
        json!({ "cwd": dir.path().display().to_string(), "mcpServers": [] }),
    );
    let (_, refused) = editor.until(id, |_| None);
    assert_eq!(refused["error"]["code"], -32000, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("run `orrery`"),
        "{refused}"
    );
}

/// The scripted ACP agent, built as an example of `orrery-ext-acp`.
fn fixture_agent() -> PathBuf {
    let bin = Path::new(env!("CARGO_BIN_EXE_orrery"));
    let exe = bin
        .parent()
        .expect("the profile dir")
        .join("examples")
        .join(format!("fixture_agent{}", std::env::consts::EXE_SUFFIX));
    assert!(
        exe.is_file(),
        "{} is missing: run `cargo build -p orrery-ext-acp --example fixture_agent` first",
        exe.display()
    );
    exe
}

/// A home with the fixture agent installed from a local registry.
fn installed() -> (tempfile::TempDir, tempfile::TempDir) {
    let (dir, home) = (workspace(), home_with(""));
    std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
    std::fs::write(dir.path().join("README.md"), "# Fixture\n").unwrap();
    let registry = home.path().join("registry.json");
    std::fs::write(
        &registry,
        json!({ "version": "1.0.0", "agents": [{
            "id": "fixture-agent",
            "name": "Fixture agent",
            "version": "0.1.0",
            "description": "A scripted ACP agent for tests and demos, with no model.",
            "distribution": { "local": { "cmd": fixture_agent().display().to_string(), "args": [] } },
        }] })
        .to_string(),
    )
    .unwrap();
    let out = orrery_in(
        home.path(),
        &[
            "install".to_owned(),
            "acp:fixture-agent".to_owned(),
            "--index".to_owned(),
            registry.display().to_string(),
            "--yes".to_owned(),
        ],
    );
    assert!(
        out.status.success(),
        "install: {}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("runs its own model and its own tools"),
        "install says the agent's tools are its own: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let package = home.path().join(".orrery/extensions/fixture-agent");
    assert!(
        package.join("agent.json").is_file(),
        "the package is installed"
    );
    (dir, home)
}

fn run(dir: &Path, home: &Path, rest: &[&str]) -> std::process::Output {
    let mut args = vec![
        "--workspace".to_owned(),
        dir.display().to_string(),
        "--provider".to_owned(),
        "fixture-agent:default".to_owned(),
    ];
    args.extend(rest.iter().map(|s| (*s).to_owned()));
    orrery_in(home, &args)
}

#[test]
fn an_installed_agent_answers_run_and_json() {
    let (dir, home) = installed();
    let out = run(dir.path(), home.path(), &["run", "-p", "use a tool"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("fixture agent heard: use a tool"),
        "run -p: {stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run(
        dir.path(),
        home.path(),
        &["--json", "run", "-p", "use a tool"],
    );
    let frames = common::jsonl(&out.stdout);
    let started: Vec<String> = frames
        .iter()
        .filter(|f| f["type"] == "TOOL_CALL_START")
        .filter_map(|f| f["toolCallName"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(
        started,
        [
            "fixture-agent.Read README.md",
            "fixture-agent.Edit notes.md"
        ],
        "the agent's own steps are rows under its name: {frames:#?}"
    );
    assert!(
        frames.iter().any(|f| f["type"] == "TOOL_CALL_RESULT"),
        "and they end: {frames:#?}"
    );
    assert!(
        frames.iter().any(|f| f["type"] == "RUN_FINISHED"),
        "{frames:#?}"
    );
    // The agent never asked for these files: Orrery did not run its tools.
    assert!(!dir.path().join("notes.md").exists());
}

#[test]
fn an_installed_agent_reads_and_writes_through_orrery() {
    let (dir, home) = installed();
    let out = run(
        dir.path(),
        home.path(),
        &["run", "-p", "read README.md then write out.txt"],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("first line: # Fixture."),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("wrote it."), "{stdout}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("out.txt")).unwrap_or_default(),
        "written by the fixture agent\n"
    );
}

#[test]
fn an_unknown_agent_lists_the_known_ones() {
    let (_dir, home) = installed();
    let out = orrery_in(
        home.path(),
        &[
            "install".to_owned(),
            "acp:nope".to_owned(),
            "--index".to_owned(),
            home.path().join("registry.json").display().to_string(),
            "--yes".to_owned(),
        ],
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains("no agent `nope`") && err.contains("fixture-agent"),
        "{err}"
    );
}

/// A home whose user layer sets up two fixture providers: `fixture` on the
/// text turn, in use, and `other` on the max-tokens stream. The two choices
/// are `fixture:text` and `other:truncated`.
fn two_models() -> (tempfile::TempDir, tempfile::TempDir, String, String) {
    let text = common::stream("text-turn.jsonl").display().to_string();
    let other = common::stream("max-tokens.jsonl").display().to_string();
    let home = home_with(&format!(
        "[providers]
default = \"fixture\"

[providers.fixture]
path = '{text}'
model = \"text\"

[providers.other]
kind = \"fixture\"
path = '{other}'
model = \"truncated\"
"
    ));
    std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
    (
        workspace(),
        home,
        "fixture:text".to_owned(),
        "other:truncated".to_owned(),
    )
}

fn plain(dir: &Path) -> Vec<String> {
    vec![
        "--workspace".to_owned(),
        dir.display().to_string(),
        "--state-dir".to_owned(),
        dir.join(".orrery").display().to_string(),
        "acp".to_owned(),
    ]
}

#[test]
fn the_editor_picks_the_model() {
    let (dir, home, text, other) = two_models();
    let mut editor = Editor::with_args(&plain(dir.path()), home.path());
    let id = editor.request("initialize", json!({ "protocolVersion": 1 }));
    editor.until(id, |_| None);
    let id = editor.request(
        "session/new",
        json!({ "cwd": dir.path().display().to_string(), "mcpServers": [] }),
    );
    let (_, made) = editor.until(id, |_| None);
    let select = &made["result"]["configOptions"][0];
    assert_eq!(select["category"], "model", "{made}");
    assert_eq!(select["currentValue"], text, "{made}");
    let values: Vec<&str> = select["options"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["value"].as_str())
        .collect();
    assert!(values.contains(&other.as_str()), "{made}");
    let session = made["result"]["sessionId"].as_str().unwrap().to_owned();

    let id = editor.request(
        "session/set_config_option",
        json!({ "sessionId": session, "configId": "model", "value": other }),
    );
    let (_, set) = editor.until(id, |_| None);
    assert_eq!(
        set["result"]["configOptions"][0]["currentValue"], other,
        "{set}"
    );
    let id = prompt(&mut editor, &session, "hello");
    let (seen, done) = editor.until(id, |_| None);
    assert!(done.get("error").is_none(), "{done}");
    // The other model's stream stops at its output limit: said in ACP's words.
    assert_eq!(done["result"]["stopReason"], "max_tokens", "{done}");
    assert!(
        texts(&seen, "agent_message_chunk").contains("Then it asks the provider"),
        "the next message went to the other model: {seen:#?}"
    );
    // Saved as `/model` saves it: the file alone carries the choice.
    let config = std::fs::read_to_string(home.path().join(".orrery/config.toml")).unwrap();
    assert!(config.contains("default = \"other\""), "{config}");

    let id = editor.request(
        "session/set_config_option",
        json!({ "sessionId": session, "configId": "model", "value": "nope:x" }),
    );
    let (_, refused) = editor.until(id, |_| None);
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("/providers nope"),
        "{refused}"
    );
}

#[test]
fn skills_are_the_editors_commands() {
    let (dir, home, _, _) = two_models();
    let skill = home.path().join(".orrery/skills/greet");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---
name: greet
description: Say hello the house way
---
Say hello.
",
    )
    .unwrap();
    let mut editor = Editor::with_args(&plain(dir.path()), home.path());
    let session = open(&mut editor, dir.path());
    // The list comes as an update once the session's screen names it.
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let mut offered = Value::Null;
    while std::time::Instant::now() < deadline && offered.is_null() {
        if let Ok(m) = editor.lines.recv_timeout(Duration::from_secs(1))
            && m["params"]["update"]["sessionUpdate"] == "available_commands_update"
        {
            offered = m["params"]["update"]["availableCommands"].clone();
        }
    }
    let names: Vec<&str> = offered
        .as_array()
        .map(|a| a.iter().filter_map(|c| c["name"].as_str()).collect())
        .unwrap_or_default();
    // The harness's own commands, then each skill by its name, as the
    // terminal lists them; the screens it cannot draw are not offered.
    assert!(
        names.contains(&"greet") && !names.contains(&"skill:greet"),
        "{offered}"
    );
    for own in ["model", "providers", "extensions"] {
        assert!(names.contains(&own), "{own}: {offered}");
    }
    assert!(!names.contains(&"tasks"), "{offered}");

    // `/extensions` is answered here: the installed and the available ones.
    let id = prompt(&mut editor, &session, "/extensions");
    let (seen, done) = editor.until(id, |_| None);
    assert_eq!(done["result"]["stopReason"], "end_turn", "{done}");
    assert!(
        texts(&seen, "agent_message_chunk").contains("**Installed**"),
        "{seen:#?}"
    );

    let id = prompt(&mut editor, &session, "/greet please");
    let (seen, done) = editor.until(id, |_| None);
    assert_eq!(done["result"]["stopReason"], "end_turn", "{done} {seen:#?}");
    assert!(
        texts(&seen, "agent_message_chunk").contains(FINAL_TAIL),
        "{seen:#?}"
    );
}

#[test]
fn an_agents_models_and_commands_reach_orrery() {
    let (dir, home) = installed();
    let config = home.path().join(".orrery/config.toml");
    let mut text = std::fs::read_to_string(&config).unwrap_or_default();
    text.push_str("\n[providers]\ndefault = \"fixture-agent\"\n\n[providers.fixture-agent]\nmodel = \"default\"\n");
    std::fs::write(&config, text).unwrap();
    // `/model` lists what the agent offers, by its id.
    let out = orrery_in(
        home.path(),
        &[
            "--workspace".to_owned(),
            dir.path().display().to_string(),
            "--json".to_owned(),
            "models".to_owned(),
        ],
    );
    let listed = String::from_utf8_lossy(&out.stdout);
    assert!(
        listed.contains("fixture-large") && listed.contains("fixture-small"),
        "{listed}
{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // Picked, the agent runs on it.
    let out = orrery_in(
        home.path(),
        &[
            "--workspace".to_owned(),
            dir.path().display().to_string(),
            "--provider".to_owned(),
            "fixture-agent:fixture-large".to_owned(),
            "run".to_owned(),
            "-p".to_owned(),
            "hi".to_owned(),
        ],
    );
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("[model fixture-large]"),
        "{said}
{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // Its own command, typed, runs as its command.
    let out = run(dir.path(), home.path(), &["run", "-p", "/review the diff"]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("review ran on the diff"),
        "{said}
{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn the_budget_stops_an_agent_inside_its_turn() {
    let (dir, home) = installed();
    let started = std::time::Instant::now();
    let out = run(
        dir.path(),
        home.path(),
        &["--budget", "0.001", "run", "-p", "cost then go slow"],
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "stopped inside the turn: {:?}
{err}",
        started.elapsed()
    );
    assert_eq!(out.status.code(), Some(3), "a budget stop exits 3: {err}");
}

/// `serve` + `attach` on an agent: the session is the node's, the turn the
/// agent's, and an attached client sees its answer and its own steps.
#[test]
fn an_agent_runs_under_serve_and_attach() {
    let (dir, home) = installed();
    let mut served = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args([
            "--workspace",
            &dir.path().display().to_string(),
            "--provider",
            "fixture-agent:default",
            "serve",
        ])
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("serve runs");
    let mut pipe = String::new();
    BufReader::new(served.stdout.take().unwrap())
        .read_line(&mut pipe)
        .unwrap();
    let out = orrery_in(
        home.path(),
        &[
            "attach".to_owned(),
            pipe.trim().to_owned(),
            "-p".to_owned(),
            "use a tool".to_owned(),
        ],
    );
    let _ = served.kill();
    let _ = served.wait();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("fixture agent heard: use a tool") && said.contains("Read README.md"),
        "{said}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
