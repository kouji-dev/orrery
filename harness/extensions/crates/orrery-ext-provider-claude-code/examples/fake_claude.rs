//! A scripted `claude`, for the tests: it speaks the recorded wire and calls
//! nothing. Pointed at by the `command` setting.
//!
//! - `FAKE_CLAUDE_DIR`: the fixtures folder.
//! - `FAKE_CLAUDE_TURNS`: comma-separated fixtures, one per model call. The
//!   process plays the next one on a user frame that asks for a call, or by
//!   itself when the last one ended holding tools.
//! - `FAKE_CLAUDE_LOG`: appends one JSON line per process start, input frame and tick.
//! - `FAKE_CLAUDE_STATUS`: `in` (default), `out`, `garbage`, or `key-only` (logged
//!   in only while `ANTHROPIC_API_KEY` is in its environment) for `auth status`.
//! - `FAKE_CLAUDE_REAL`: instead of all that, start this `claude` on an
//!   environment built from nothing, on a dummy key against `FAKE_CLAUDE_MOCK`.
//!
//! Through the real binary the guest's environment carries none of these, so
//! each also reads from `fake-claude.json` in the working directory: `{"turns":…}`.

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

static TURN: AtomicUsize = AtomicUsize::new(0);
/// Frames that arrived while waiting for something else: a real process keeps
/// its stdin too, and the extension does not wait for the handshake.
static LATER: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// `FAKE_CLAUDE_<NAME>`, else `name` in `fake-claude.json`.
fn setting(name: &str) -> Option<String> {
    std::env::var(format!("FAKE_CLAUDE_{}", name.to_ascii_uppercase()))
        .ok()
        .or_else(|| {
            let text = std::fs::read_to_string("fake-claude.json").ok()?;
            let file: Value = serde_json::from_str(&text).ok()?;
            file[name].as_str().map(str::to_owned)
        })
}

fn log(entry: &Value) {
    let Some(path) = setting("log") else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{entry}");
    }
}

fn emit(line: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// The MCP handshake a real process opens with, answered on stdin.
fn handshake(input: &mut impl Iterator<Item = String>) {
    for (request_id, message) in [
        (
            "mcp-init",
            json!({"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"claude-code","version":"2.1.318"}},"jsonrpc":"2.0","id":0}),
        ),
        (
            "mcp-ready",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        ),
        (
            "mcp-list",
            json!({"method":"tools/list","jsonrpc":"2.0","id":1}),
        ),
    ] {
        emit(
            &json!({"type":"control_request","request_id":request_id,"request":{"subtype":"mcp_message","server_name":"orrery","message":message}}),
        );
        read_until_answered(input, request_id);
    }
}

fn read_until_answered(input: &mut impl Iterator<Item = String>, request_id: &str) {
    for line in input.by_ref() {
        let frame: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        if frame["type"] != "control_response" {
            LATER.lock().expect("later lock").push_back(line);
            continue;
        }
        log(&json!({"stdin": frame}));
        if frame["response"]["request_id"] == request_id {
            return;
        }
    }
    // Its stdin closed: the extension is gone, and so is a real `claude`.
    std::process::exit(0);
}

/// Play the next fixture. `true` when it ended holding tools, so that the
/// next one follows with no user frame, as the real loop does.
fn play(input: &mut impl Iterator<Item = String>) -> bool {
    let turns = setting("turns").unwrap_or_default();
    let dir = setting("dir").unwrap_or_default();
    let names: Vec<&str> = turns.split(',').collect();
    // Across processes too, so a replay in a fresh process takes the next call.
    let n = next_turn();
    let Some(name) = names.get(n) else {
        eprintln!("the fake ran out of turns at {n}");
        std::process::exit(3);
    };
    let text = std::fs::read_to_string(format!("{dir}/{name}.jsonl")).expect("the fixture reads");
    let mut last_call = String::new();
    let mut held = false;
    for line in text.lines() {
        let frame: Value = serde_json::from_str(line).expect("the fixture is JSON");
        if frame["$wait"] == true {
            read_until_answered(input, &last_call);
            held = true;
            continue;
        }
        if frame["$hang"] == true {
            hang();
        }
        if let Some(raw) = frame["$raw"].as_str() {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{raw}");
            let _ = out.flush();
            continue;
        }
        if frame["type"] == "control_request" {
            frame["request_id"]
                .as_str()
                .unwrap_or_default()
                .clone_into(&mut last_call);
        }
        emit(&frame);
    }
    held
}

/// The call this process plays: a counter in a file beside the log, because a
/// replay is a new process that must take the next fixture.
fn next_turn() -> usize {
    let Some(path) = setting("log") else {
        return TURN.fetch_add(1, Ordering::SeqCst);
    };
    let path = format!("{path}.turn");
    let n: usize = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0);
    let _ = std::fs::write(&path, (n + 1).to_string());
    n
}

fn hang() -> ! {
    loop {
        log(&json!({"tick": true}));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn status() -> ! {
    let status = setting("status");
    let key_only = status.as_deref() == Some("key-only");
    let out_of_login = key_only && std::env::var_os("ANTHROPIC_API_KEY").is_none();
    let (code, out) = match status.as_deref().filter(|_| !key_only).or(out_of_login.then_some("out")) {
        Some("out") => (
            1,
            json!({"loggedIn":false,"authMethod":"none","apiProvider":"firstParty","loginExpiresAt":null}).to_string(),
        ),
        Some("garbage") => (0, "not json at all".to_owned()),
        _ => (
            0,
            json!({"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","loginExpiresAt":null}).to_string(),
        ),
    };
    println!("{out}");
    std::process::exit(code);
}

/// The ignored test's route: the real program, an environment from nothing, a
/// dummy key, the mock, and a dead proxy guarding everything else.
fn real(program: &str) -> ! {
    let home = std::env::var("FAKE_CLAUDE_HOME").expect("FAKE_CLAUDE_HOME");
    let mock = std::env::var("FAKE_CLAUDE_MOCK").expect("FAKE_CLAUDE_MOCK");
    let mut cmd = std::process::Command::new(program);
    cmd.args(std::env::args_os().skip(1)).env_clear();
    for name in [
        "SystemRoot",
        "SystemDrive",
        "TEMP",
        "TMP",
        "PATH",
        "ComSpec",
        "PATHEXT",
    ] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    // What the extension set, passed on; nothing of the shell's.
    for (name, value) in std::env::vars() {
        if name.starts_with("CLAUDE_CODE_") || name.starts_with("DISABLE_") {
            cmd.env(name, value);
        }
    }
    for name in ["ENABLE_TOOL_SEARCH", "MCP_TOOL_TIMEOUT"] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    cmd.env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("APPDATA", format!("{home}/AppData"))
        .env("LOCALAPPDATA", format!("{home}/Local"))
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("HTTP_PROXY", "http://127.0.0.1:9")
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("ANTHROPIC_API_KEY", "dummy-key-for-local-mock")
        .env("ANTHROPIC_BASE_URL", mock);
    let status = cmd.status().expect("the real claude starts");
    std::process::exit(status.code().unwrap_or(1));
}

fn main() {
    if let Ok(program) = std::env::var("FAKE_CLAUDE_REAL") {
        real(&program);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("auth") {
        status();
    }
    if args.first().map(String::as_str) == Some("--version") {
        println!("2.1.318 (Claude Code)");
        return;
    }
    let env: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| {
            k.starts_with("ANTHROPIC") || k.starts_with("CLAUDE") || k.starts_with("DISABLE")
        })
        .collect();
    let settings = args
        .iter()
        .position(|a| a == "--settings")
        .and_then(|i| args.get(i + 1))
        .and_then(|p| std::fs::read_to_string(p).ok());
    log(&json!({
        "start": args,
        "env": env,
        "cwd": std::env::current_dir().ok(),
        "settings": settings,
    }));

    let stdin = std::io::stdin();
    let mut input = stdin.lock().lines().map_while(Result::ok);
    handshake(&mut input);

    loop {
        let later = LATER.lock().expect("later lock").pop_front();
        let Some(line) = later.or_else(|| input.next()) else {
            return;
        };
        let frame: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        log(&json!({"stdin": frame}));
        match frame["type"].as_str() {
            Some("control_request") if frame["request"]["subtype"] == "initialize" => {
                emit(
                    &json!({"type":"control_response","response":{"subtype":"success","request_id":frame["request_id"],"response":{"models":[
                        {"value":"default"},
                        {"value":"sonnet","displayName":"Sonnet"},
                        {"value":"opus","displayName":"Opus"},
                        {"value":"haiku"},
                    ]}}}),
                );
            }
            Some("user") if frame["shouldQuery"] == false => {
                emit(
                    &json!({"type":"result","subtype":"success","is_error":false,"num_turns":0,"result":""}),
                );
            }
            Some("user") => {
                // A hold ending is the real loop going on by itself.
                while play(&mut input) {}
            }
            _ => {}
        }
    }
}
