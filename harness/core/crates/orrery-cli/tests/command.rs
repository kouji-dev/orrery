//! `orrery command` (decision 0188, plan 64 step 3) on the real binary, in a
//! home of its own: `list`, `show` and `run` reach an app window through the
//! node, `--json` and readable, and every refusal exits non-zero with the fix.
//!
//! No app window can be opened here, so the window is a fake one on `orrery
//! node --stdio` speaking the relay (`actions.serve`, `actions.call`,
//! `actions.answer`) for a fixture extension `notes` with one exposed action
//! (`notes.note`) and one that is not (`notes.wipe`). The real app's side
//! (only exposed actions, the session check) is Orrery Desktop's
//! `orrery_command_reaches_the_app_through_the_node`, over a real node table.

mod common;

use std::io::{BufRead, BufReader, Read as _, Write};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use base64::Engine as _;
use common::{home_with, workspace};
use serde_json::{Value, json};

fn sandboxed<'a>(cmd: &'a mut Command, home: &Path) -> &'a mut Command {
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env_remove("ORRERY_HOME")
        .env_remove("ORRERY_TERMINAL")
        .env_remove("ORRERY_ENDPOINT")
        .env_remove("ORRERY_TOKEN")
        .env_remove("ORRERY_NODE_TOKEN")
        // The test may itself run in an Orrery terminal: never its node or session.
        .env_remove("ORRERY_NODE_ID")
        .env_remove("ORRERY_SESSION")
        .env_remove("ORRERY_SESSION_PROOF")
        .env_remove("ORRERY_ACCOUNT_VARS")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("ZELLIJ")
}

fn orrery(dir: &Path, home: &Path, args: &[&str]) -> Output {
    orrery_env(dir, home, args, &[])
}

fn orrery_env(dir: &Path, home: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    sandboxed(&mut cmd, home);
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

fn err(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Stops the node the test started, however the test ends.
struct Down<'a>(&'a Path, &'a Path);

impl Drop for Down<'_> {
    fn drop(&mut self) {
        let _ = orrery(self.0, self.1, &["node", "down"]);
    }
}

/// The fixture extension's actions, as the app lists them.
fn fixture() -> Vec<Value> {
    vec![
        json!({ "ext": "notes", "loaded": true, "action": {
            "id": "notes.note", "title": "Note", "description": "Adds a note to the session.", "exposed": true,
            "input": { "text": { "type": "string" } }, "returns": { "id": "string" } } }),
        json!({ "ext": "notes", "loaded": true, "action": {
            "id": "notes.wipe", "title": "Wipe", "description": "Deletes every note.", "exposed": false, "input": {} } }),
    ]
}

/// What the app answers one `actions.call`: only exposed actions, a run only for the session its tab shows.
fn answer(call: &Value) -> Value {
    let refused =
        |why: String, fix: &str| json!({ "ok": false, "refused": { "why": why, "fix": fix } });
    let id = call["action"].as_str().unwrap_or_default();
    let exposed: Vec<Value> = fixture()
        .into_iter()
        .filter(|a| a["action"]["exposed"] == true)
        .collect();
    let found = exposed.iter().find(|a| a["action"]["id"] == id).cloned();
    let unknown = || {
        refused(
            format!("no action `{id}`: no installed extension describes one by that name"),
            "`orrery command list` lists the actions",
        )
    };
    match call["ask"].as_str() {
        // The app's own action, run by `orrery install` / `remove` / `ext dev` from any terminal.
        Some("actions.run") if id == "orrery.extensions.reload" => {
            json!({ "ok": true, "value": { "extensions": 3 } })
        }
        Some("actions.list") => json!({ "ok": true, "value": { "actions": exposed } }),
        Some("actions.show") => found.map_or_else(unknown, |a| json!({ "ok": true, "value": a })),
        Some("actions.run") if call["session"] != "t-01" => refused(
            format!(
                "no session `{}` in this Orrery window",
                call["session"].as_str().unwrap_or_default()
            ),
            "pass `--session <id>` of one",
        ),
        Some("actions.run") if found.is_none() => unknown(),
        Some("actions.run") if !call["input"]["text"].is_string() => refused(
            format!("`{id}`: its input `text` wants a string"),
            "give it as a string",
        ),
        Some("actions.run") => {
            json!({ "ok": true, "value": { "id": "n1", "text": call["input"]["text"], "node": call["node"] } })
        }
        _ => json!({ "ok": false, "error": "unknown ask" }),
    }
}

/// A node started by `orrery node --stdio`, and the connection: the fake window on it once `serve` is called.
struct Window {
    child: Child,
    stdin: Arc<Mutex<Option<std::process::ChildStdin>>>,
    lines: mpsc::Receiver<Value>,
}

impl Window {
    fn open(dir: &Path, home: &Path) -> Self {
        let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
            .arg("--workspace")
            .arg(dir)
            .args(["node", "--stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the orrery binary runs");
        let stdin = Arc::new(Mutex::new(child.stdin.take()));
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        let answers = Arc::clone(&stdin);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                if v["t"] == "actions.call" {
                    let mut a = answer(&v);
                    a["t"] = json!("actions.answer");
                    a["call"] = v["call"].clone();
                    if let Some(w) = answers.lock().unwrap().as_mut() {
                        let _ = writeln!(w, "{a}");
                        let _ = w.flush();
                    }
                }
                // Calls are passed on too, answered already: a test reads what the window was asked.
                if tx.send(v).is_err() {
                    return;
                }
            }
        });
        let w = Self {
            child,
            stdin,
            lines,
        };
        w.send(json!({ "format": "json", "protocol": "1.0", "client": "test" }));
        let ack = w.next(|m| m.get("protocol").is_some() || m.get("refused").is_some());
        assert!(ack.get("refused").is_none(), "{ack}");
        w
    }

    fn send(&self, v: Value) {
        let mut w = self.stdin.lock().unwrap();
        let w = w.as_mut().expect("open");
        writeln!(w, "{v}").unwrap();
        w.flush().unwrap();
    }

    fn next(&self, matches: impl Fn(&Value) -> bool) -> Value {
        loop {
            let line = self
                .lines
                .recv_timeout(Duration::from_secs(30))
                .expect("a line in time");
            if matches(&line) {
                return line;
            }
        }
    }

    /// The value the node answers `ask` with.
    fn ask(&self, id: &str, mut ask: Value) -> Value {
        ask["id"] = json!(id);
        self.send(ask);
        let reply = self.next(|m| m["t"] == "reply" && m["reqId"] == id);
        assert_eq!(reply["ok"], true, "{reply}");
        reply["value"].clone()
    }

    /// Holds the actions, for the session `t-01`.
    fn serve(&self) {
        let served = self.ask(
            "s1",
            json!({ "t": "actions.serve", "sessions": ["t-01"], "seal": "w1" }),
        );
        assert_eq!(served["proves"], true, "{served}");
    }

    /// `orrery <args>` in a terminal of the node, as an agent's own command: the terminal's id.
    fn in_a_terminal(&self, dir: &Path, args: &[&str]) -> String {
        let opened = self.ask(
            "o1",
            json!({ "t": "terminal.open", "command": env!("CARGO_BIN_EXE_orrery"), "args": args,
                    "cwd": dir, "cols": 400, "rows": 24 }),
        );
        opened["terminal"].as_str().expect("an id").to_owned()
    }

    /// What `terminal` prints until its program ends, and its exit code.
    fn said_in(&self, terminal: &str) -> (String, Value) {
        self.send(json!({ "t": "terminal.attach", "terminal": terminal }));
        let mut said = Vec::new();
        loop {
            let frame = self.next(|m| m["t"] == "terminal.output" || m["t"] == "terminal.exit");
            if frame["t"] == "terminal.exit" {
                return (
                    String::from_utf8_lossy(&said).into_owned(),
                    frame["code"].clone(),
                );
            }
            let data = frame["data"].as_str().expect("bytes");
            said.extend(
                base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .expect("base64"),
            );
        }
    }

    /// The next call the window is asked for.
    fn called(&self) -> Value {
        self.next(|m| m["t"] == "actions.call")
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // EOF: `node --stdio` ends with its input.
        self.stdin.lock().unwrap().take();
        let _ = self.child.wait();
    }
}

/// The id of the one node this home runs.
fn node_id(dir: &Path, home: &Path) -> String {
    let list = orrery(dir, home, &["node", "list", "--json"]);
    let v: Value = serde_json::from_slice(&list.stdout).expect("one JSON object");
    v["nodes"][0]["id"].as_str().expect("an id").to_owned()
}

#[test]
fn with_no_window_open_a_call_is_refused_at_once_with_the_fix() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let _node = Window::open(dir.path(), home.path());
    let id = node_id(dir.path(), home.path());
    let started = Instant::now();
    let out = orrery(
        dir.path(),
        home.path(),
        &["command", "list", "--node", &id, "--json"],
    );
    assert_eq!(out.status.code(), Some(4), "{}", err(&out));
    assert!(err(&out).contains("open Orrery"), "{}", err(&out));
    assert!(out.stdout.is_empty(), "nothing on stdout for a refusal");
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "never left waiting"
    );
}

#[test]
fn list_show_and_run_reach_the_window_through_the_node() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let window = Window::open(dir.path(), home.path());
    window.serve();
    let id = node_id(dir.path(), home.path());
    let cmd = |args: &[&str]| orrery(dir.path(), home.path(), &[args, &["--node", &id]].concat());

    // `list --json`: one object, the exposed action only.
    let list = cmd(&["command", "list", "--json"]);
    assert!(list.status.success(), "{}", err(&list));
    let v: Value = serde_json::from_slice(&list.stdout).expect("one JSON object");
    let ids: Vec<&str> = v["actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["action"]["id"].as_str())
        .collect();
    assert_eq!(ids, ["notes.note"]);
    // Readable: the id and title, the description under them.
    let text = cmd(&["command", "list"]);
    let text = String::from_utf8_lossy(&text.stdout).into_owned();
    assert!(
        text.contains("notes.note  Note\n  Adds a note to the session."),
        "{text}"
    );

    let show = cmd(&["command", "show", "notes.note", "--json"]);
    let v: Value = serde_json::from_slice(&show.stdout).expect("one JSON object");
    assert_eq!(v["action"]["input"]["text"]["type"], "string");
    let shown =
        String::from_utf8_lossy(&cmd(&["command", "show", "notes.note"]).stdout).into_owned();
    assert!(
        shown.contains("  text: string") && shown.contains("From: notes"),
        "{shown}"
    );
    let hidden = cmd(&["command", "show", "notes.wipe"]);
    assert_eq!(hidden.status.code(), Some(4));
    assert!(
        err(&hidden).contains("no action `notes.wipe`"),
        "{}",
        err(&hidden)
    );

    // `run`: the input checked by the window, the result printed as JSON.
    let ran = cmd(&[
        "command",
        "run",
        "notes.note",
        "--input",
        r#"{"text":"hi"}"#,
        "--session",
        "t-01",
        "--json",
    ]);
    assert!(ran.status.success(), "{}", err(&ran));
    let v: Value = serde_json::from_slice(&ran.stdout).expect("one JSON object");
    assert_eq!(v, json!({ "id": "n1", "text": "hi", "node": id }));
    // The session from `ORRERY_SESSION`, as in a session's terminal.
    let from_env = orrery_env(
        dir.path(),
        home.path(),
        &[
            "command",
            "run",
            "notes.note",
            "--input",
            r#"{"text":"hi"}"#,
            "--node",
            &id,
        ],
        &[("ORRERY_SESSION", "t-01")],
    );
    assert!(from_env.status.success(), "{}", err(&from_env));
    let pretty: Value = serde_json::from_slice(&from_env.stdout).expect("readable is still JSON");
    assert_eq!(pretty["id"], "n1");

    let unexposed = cmd(&["command", "run", "notes.wipe", "--session", "t-01"]);
    assert_eq!(unexposed.status.code(), Some(4));
    assert!(
        err(&unexposed).contains("no action `notes.wipe`"),
        "{}",
        err(&unexposed)
    );
    let wrong = cmd(&[
        "command",
        "run",
        "notes.note",
        "--input",
        r#"{"text":3}"#,
        "--session",
        "t-01",
    ]);
    assert_eq!(wrong.status.code(), Some(4));
    assert!(err(&wrong).contains("wants a string"), "{}", err(&wrong));
    let stranger = cmd(&[
        "command",
        "run",
        "notes.note",
        "--input",
        r#"{"text":"hi"}"#,
        "--session",
        "t-99",
    ]);
    assert_eq!(stranger.status.code(), Some(4));
    assert!(
        err(&stranger).contains("no session `t-99`"),
        "{}",
        err(&stranger)
    );

    // Refused before the node is asked: bad JSON, not an object, no session.
    let bad = cmd(&[
        "command",
        "run",
        "notes.note",
        "--input",
        "{text:hi}",
        "--session",
        "t-01",
    ]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(
        err(&bad).contains("not JSON") && err(&bad).contains("--input '{"),
        "{}",
        err(&bad)
    );
    let array = cmd(&[
        "command",
        "run",
        "notes.note",
        "--input",
        "[1]",
        "--session",
        "t-01",
    ]);
    assert_eq!(array.status.code(), Some(2));
    assert!(err(&array).contains("not an object"), "{}", err(&array));
    let nobody = cmd(&["command", "run", "notes.note"]);
    assert_eq!(nobody.status.code(), Some(2));
    assert!(
        err(&nobody).contains("--session <id>") && err(&nobody).contains("ORRERY_SESSION"),
        "{}",
        err(&nobody)
    );
    drop(window);
}

/// `orrery <args>` with `input` piped in.
fn orrery_piped(dir: &Path, home: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    // What refuses it stops reading: a broken pipe is no failure here.
    let _ = child.stdin.take().unwrap().write_all(input);
    child.wait_with_output().expect("it ends")
}

const FROM_STDIN: [&str; 7] = [
    "command",
    "run",
    "notes.note",
    "--input",
    "-",
    "--session",
    "t-01",
];

#[test]
fn run_reads_its_input_from_stdin() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let window = Window::open(dir.path(), home.path());
    window.serve();
    let id = node_id(dir.path(), home.path());
    // What a shell would have mangled, behind the byte order mark Windows programs write.
    let text = "it's \"done\"\nré-essayé $HOME %PATH%";
    let input = format!("\u{feff}{}", json!({ "text": text }));
    let ran = orrery_piped(
        dir.path(),
        home.path(),
        &[&FROM_STDIN[..], &["--node", &id]].concat(),
        input.as_bytes(),
    );
    assert!(ran.status.success(), "{}", err(&ran));
    let v: Value = serde_json::from_slice(&ran.stdout).expect("JSON");
    assert_eq!(v["text"], text);
    drop(window);
}

/// Refused before any node is looked for.
#[test]
fn an_input_over_1_mb_is_refused() {
    let (dir, home) = (workspace(), home_with(""));
    let input = json!({ "text": "a".repeat(1024 * 1024) }).to_string();
    let out = orrery_piped(dir.path(), home.path(), &FROM_STDIN, input.as_bytes());
    assert_eq!(out.status.code(), Some(2), "{}", err(&out));
    assert!(err(&out).contains("at most 1 MB"), "{}", err(&out));
}

/// Typed at a prompt, `--input -` says what is missing and never waits for keys.
#[test]
fn a_terminal_as_stdin_is_refused() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let window = Window::open(dir.path(), home.path());
    let terminal = window.in_a_terminal(dir.path(), &FROM_STDIN);
    let (said, code) = window.said_in(&terminal);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("from a pipe"), "{said}");
}

/// A command in a session's terminal is proved to the window by the window's own seal; named another session, it is
/// not. The proof itself is in neither.
#[test]
fn another_session_is_asked_without_a_proof() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let window = Window::open(dir.path(), home.path());
    window.serve();
    let run = [
        "command",
        "run",
        "notes.note",
        "--input",
        r#"{"text":"hi"}"#,
    ];
    let own = window.in_a_terminal(dir.path(), &run);
    let call = window.called();
    assert_eq!(call["session"], own.as_str(), "{call}");
    assert_eq!(call["seal"], "w1", "{call}");
    assert!(
        call.get("proof").is_none() && call.get("from").is_none(),
        "{call}"
    );

    let other = window.in_a_terminal(dir.path(), &[&run[..], &["--session", "t-01"]].concat());
    let call = window.called();
    assert_eq!(call["session"], "t-01", "{call}");
    assert_eq!(call["from"], other.as_str(), "it says whose it is: {call}");
    assert!(
        call.get("seal").is_none() && call.get("proof").is_none(),
        "{call}"
    );
}

/// The server of a tmux keeps the variables of the session that started it: a pane opened from another session would
/// write as that one.
#[test]
fn inside_tmux_no_proof_is_shown_and_a_refusal_says_why() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let window = Window::open(dir.path(), home.path());
    window.serve();
    let opened = window.ask(
        "o1",
        json!({ "t": "terminal.open", "command": env!("CARGO_BIN_EXE_orrery"),
                "args": ["command", "run", "notes.note", "--input", r#"{"text":"hi"}"#],
                "cwd": dir.path(), "cols": 400, "rows": 24, "env": { "TMUX": "/tmp/tmux,1,0" } }),
    );
    let call = window.called();
    assert!(call.get("seal").is_none(), "{call}");
    // The fake window knows `t-01` alone, so this one is refused.
    let (said, code) = window.said_in(opened["terminal"].as_str().unwrap());
    assert_eq!(code, 4, "{said}");
    assert!(said.contains("run it outside tmux"), "{said}");
}

/// The person's own values are not there to give back: a node of that terminal would keep them from every usual session.
#[test]
fn no_node_starts_in_a_session_on_another_account() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let env = [("ORRERY_ACCOUNT_VARS", "CLAUDE_CONFIG_DIR")];
    for verb in ["up", "run"] {
        let out = orrery_env(dir.path(), home.path(), &["node", verb], &env);
        assert_eq!(out.status.code(), Some(2), "{verb}: {}", err(&out));
        assert!(
            err(&out).contains("session on another account"),
            "{}",
            err(&out)
        );
    }
    assert!(!home.path().join(".orrery/node/node.json").exists());
    // One that runs is reached from there as from anywhere.
    let up = orrery(dir.path(), home.path(), &["node", "up"]);
    assert!(up.status.success(), "{}", err(&up));
    let again = orrery_env(dir.path(), home.path(), &["node", "up"], &env);
    assert!(again.status.success(), "{}", err(&again));
}

/// Typed in a session's terminal, a node keeps nothing of that session: `orrery node up` is not the only way to start one.
#[test]
fn a_node_run_by_hand_in_a_session_keeps_none_of_it() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let mut node = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .arg("--workspace")
        .arg(dir.path())
        .args(["node", "run"])
        .envs([("ORRERY_SESSION", "t-09"), ("TMUX", "x")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the orrery binary runs");
    let up = Instant::now();
    while !orrery(dir.path(), home.path(), &["node", "status"])
        .status
        .success()
    {
        assert!(up.elapsed() < Duration::from_secs(30), "the node is up");
        std::thread::sleep(Duration::from_millis(100));
    }
    let window = Window::open(dir.path(), home.path());
    let (command, flag, line) = if cfg!(windows) {
        ("cmd", "/c", "echo [%TMUX%]")
    } else {
        ("sh", "-c", "echo [$TMUX]")
    };
    let opened = window.ask(
        "o1",
        json!({ "t": "terminal.open", "command": command, "args": [flag, line], "cwd": dir.path(), "cols": 200, "rows": 24 }),
    );
    let (said, _) = window.said_in(opened["terminal"].as_str().unwrap());
    // `cmd` prints the name of a variable that is not set.
    assert!(!said.contains("[x"), "{said}");
    drop(window);
    let _ = orrery(dir.path(), home.path(), &["node", "down"]);
    let _ = node.wait();
}

/// `request` on the node's `/control`.
fn post(http: &str, request: &Value) -> String {
    let host = http.trim_start_matches("http://");
    let body = request.to_string();
    let mut socket = std::net::TcpStream::connect(host).expect("the node listens");
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).unwrap();
    assert!(answer.contains(" 200 "), "{answer}");
    answer
}

/// Orrery's own agent has no terminal: its commands find `orrery`, their session and its proof all the same, in a session
/// a restarted node brings back too.
#[test]
fn orrerys_own_agent_speaks_for_its_session() {
    let (dir, home) = (
        workspace(),
        home_with("[permissions]\nallow = [\"tool(*)\", \"spawn(*)\"]\n"),
    );
    let _down = Down(dir.path(), home.path());
    let line = if cfg!(windows) {
        r#"echo {"text":"hi"}| orrery command run notes.note --input -"#
    } else {
        r#"echo '{"text":"hi"}' | orrery command run notes.note --input -"#
    };
    let call = "0192f3a0-0000-7000-8000-0000000000d1";
    let asks: String = [
        json!({ "t": "started", "id": "m1" }),
        json!({ "t": "tool-use-start", "call": call, "name": "builtin.bash" }),
        json!({ "t": "tool-use-delta", "call": call, "json_fragment": json!({ "command": line }).to_string() }),
        json!({ "t": "tool-use-end", "call": call }),
        json!({ "t": "done", "stop": "tool-use" }),
    ]
    .iter()
    .map(|l| format!("{l}\n"))
    .collect();
    let stream = dir.path().join("bash.jsonl");
    std::fs::write(&stream, asks).unwrap();
    let stream = format!("fixture:{}", stream.display());
    let then = format!("fixture:{}", common::stream("text-turn.jsonl").display());
    let up = || {
        let args = ["--provider", &stream, "--provider", &then, "node", "up"];
        let up = orrery(dir.path(), home.path(), &args);
        assert!(up.status.success(), "{}", err(&up));
        let window = Window::open(dir.path(), home.path());
        window.serve();
        window
    };
    let id = "0192f3a0-0000-7000-8000-000000000032";
    let proved = |window: &Window| {
        let call = window.called();
        assert_eq!(call["session"], id, "{call}");
        assert_eq!(call["seal"], "w1", "{call}");
        assert_eq!(call["input"], json!({ "text": "hi" }), "{call}");
    };
    let window = up();
    window.ask(
        "n1",
        json!({ "t": "sessions.new", "session": id, "prompt": "answer it" }),
    );
    proved(&window);
    let started = Instant::now();
    loop {
        let listed = window.ask("l1", json!({ "t": "sessions.list" }));
        let rows = listed["sessions"].as_array().expect("rows");
        if rows.iter().any(|r| r["id"] == id && r["state"] == "done") {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "{listed}");
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(window);

    let down = orrery(dir.path(), home.path(), &["node", "down"]);
    assert!(down.status.success(), "{}", err(&down));
    let window = up();
    let record = std::fs::read_to_string(home.path().join(".orrery/node/node.json")).unwrap();
    let node: Value = serde_json::from_str(&record).unwrap();
    post(
        node["http"].as_str().expect("an address"),
        &json!({ "t": "turn.submit", "id": orrery_proto::ReqId::new().to_string(), "session": id, "input": { "text": "again" } }),
    );
    proved(&window);
}

/// A view-only package: nothing to start, so `--yes` installs it with no question.
fn view_package(work: &Path, id: &str) -> String {
    let pkg = work.join(id);
    std::fs::create_dir_all(pkg.join("views")).expect("the package directory");
    std::fs::write(pkg.join("views/panel.tsx"), "export default () => null;\n").expect("the view");
    std::fs::write(
        pkg.join("orrery.toml"),
        format!(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"{id}\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n\
             [surface.panel]\nentry = \"views/panel.tsx\"\nplace = \"pane.right\"\ntitle = \"Notes\"\n"
        ),
    )
    .expect("the manifest");
    pkg.display().to_string()
}

const RELOADED: &str = "reloaded in the open Orrery window";

/// `orrery install`, `remove` and `ext dev` tell the open window to reload its extensions, through the node,
/// as `orrery command run orrery.extensions.reload` would; the command's exit and stdout are unchanged.
#[test]
fn install_remove_and_ext_dev_tell_the_open_window_to_reload() {
    let (dir, home) = (workspace(), home_with(""));
    let _down = Down(dir.path(), home.path());
    let window = Window::open(dir.path(), home.path());
    window.serve();
    let id = node_id(dir.path(), home.path());
    let pkg = view_package(dir.path(), "jotter");
    let cmd = |args: &[&str]| orrery_env(dir.path(), home.path(), args, &[("ORRERY_NODE_ID", &id)]);
    let asked = || {
        let call = window.next(|m| m["t"] == "actions.call");
        assert_eq!(call["ask"], "actions.run", "{call}");
        assert_eq!(call["action"], "orrery.extensions.reload", "{call}");
        assert_eq!(call["input"], json!({}), "{call}");
    };

    let installed = cmd(&["install", &pkg, "--yes"]);
    assert_eq!(installed.status.code(), Some(0), "{}", err(&installed));
    assert!(err(&installed).contains(RELOADED), "{}", err(&installed));
    asked();

    let removed = cmd(&["remove", "jotter"]);
    assert_eq!(removed.status.code(), Some(0), "{}", err(&removed));
    assert!(err(&removed).contains(RELOADED), "{}", err(&removed));
    asked();

    let linked = cmd(&["ext", "dev", "-y", &pkg]);
    assert_eq!(linked.status.code(), Some(0), "{}", err(&linked));
    assert!(err(&linked).contains(RELOADED), "{}", err(&linked));
    asked();

    // `--json`: the window is still told; stderr stays JSON lines.
    let unlinked = cmd(&["ext", "dev", "--off", "jotter", "--json"]);
    assert_eq!(unlinked.status.code(), Some(0), "{}", err(&unlinked));
    assert!(!err(&unlinked).contains(RELOADED), "{}", err(&unlinked));
    asked();

    // A failed install tells nobody.
    let failed = cmd(&[
        "install",
        &dir.path().join("nothing-here").display().to_string(),
        "--yes",
    ]);
    assert_ne!(failed.status.code(), Some(0));
    assert!(!err(&failed).contains(RELOADED), "{}", err(&failed));
    drop(window);
}

/// No node, or a node with no window: the install works as before, silent about the app.
#[test]
fn with_no_node_or_no_window_an_install_says_nothing_of_the_app() {
    let (dir, home) = (workspace(), home_with(""));
    let pkg = view_package(dir.path(), "jotter");
    let alone = orrery(dir.path(), home.path(), &["install", &pkg, "--yes"]);
    assert_eq!(alone.status.code(), Some(0), "{}", err(&alone));
    assert!(!err(&alone).contains(RELOADED), "{}", err(&alone));

    let _down = Down(dir.path(), home.path());
    let _node = Window::open(dir.path(), home.path());
    let id = node_id(dir.path(), home.path());
    let started = Instant::now();
    let again = orrery_env(
        dir.path(),
        home.path(),
        &["remove", "jotter"],
        &[("ORRERY_NODE_ID", &id)],
    );
    assert_eq!(again.status.code(), Some(0), "{}", err(&again));
    assert!(!err(&again).contains(RELOADED), "{}", err(&again));
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "never left waiting"
    );
}
