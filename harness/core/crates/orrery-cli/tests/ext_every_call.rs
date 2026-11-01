//! Plan 40 W4.5: an example extension per runtime uses every plan-40 call,
//! driven through the binary.
//!
//! - **Node** — `harness/extensions/examples/node-every-call`.
//! - **Rust** — `orrery-ext-sdk/examples/showcase.rs`, built beside these
//!   tests as this crate's `ext_showcase` example and installed with
//!   `showcase.orrery.toml` as its manifest.
//!
//! Each calls a model, sends input to the run, reads and appends to the
//! session, gates `builtin.bash` at `tool.before`, keeps a context section,
//! sets a timer and asks the person: in `run -p --json` (the ask refused,
//! saying why) and under `serve` with a json client (the ask answered by the
//! client). The TUI half is `tests/conpty/ext_every_call.py`.
//!
//! **No model, no network, no key.** Every pass, and every `model.complete`
//! an extension makes, is the next stream under
//! `tests/fixtures/ext-every-call/`, replayed by the fixture provider. Every
//! run gets its own home: the sandbox is not credential-isolated otherwise.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

// The calls the fixture streams make, by the id the stream gives each.
const RECAP: &str = "0192f3a0-0000-7000-8000-000000000401";
const SHIP: &str = "0192f3a0-0000-7000-8000-000000000404";
const FORCE_PUSH: &str = "0192f3a0-0000-7000-8000-000000000405";
const DEMO: &str = "0192f3a0-0000-7000-8000-000000000411";
const RM_RF: &str = "0192f3a0-0000-7000-8000-000000000413";

/// The passes in order: the main run's, with each extension `model.complete`
/// taking the next one where it happens.
const NODE_STREAMS: &[&str] = &[
    "node/01-recap.jsonl",
    "node/02-recap-reply.jsonl",
    "node/03-nudge.jsonl",
    "node/04-ship.jsonl",
    "node/05-force-push.jsonl",
    "node/06-wait.jsonl",
    "node/07-done.jsonl",
];
const RUST_STREAMS: &[&str] = &[
    "rust/01-demo.jsonl",
    "rust/02-summary.jsonl",
    "rust/03-rm-rf.jsonl",
    "rust/04-done.jsonl",
];

/// A red bar that means "you do not have node" helps nobody.
fn node_or_skip() -> bool {
    let found = Command::new("node")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !found {
        eprintln!("skipped: no `node` on PATH");
    }
    found
}

fn fixture(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/ext-every-call")
        .join(rel)
}

/// `ext_showcase`, built by cargo beside this test binary.
fn showcase_exe() -> PathBuf {
    let mut dir = std::env::current_exe().expect("a test binary knows where it is");
    dir.pop();
    if dir.ends_with("deps") {
        dir.pop();
    }
    let exe = dir
        .join("examples")
        .join(format!("ext_showcase{}", std::env::consts::EXE_SUFFIX));
    assert!(
        exe.exists(),
        "the ext_showcase example must be built beside the test: {}",
        exe.display()
    );
    exe
}

/// Copy a directory's files (one level: the example has no subdirectories).
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the destination");
    for entry in std::fs::read_dir(from).expect("the source") {
        let entry = entry.expect("an entry");
        if entry.file_type().expect("a file type").is_file() {
            std::fs::copy(entry.path(), to.join(entry.file_name())).expect("a copy");
        }
    }
}

/// One runtime's example, ready to install from `work`.
#[derive(Clone, Copy)]
enum Ext {
    Node,
    Rust,
}

impl Ext {
    fn streams(self) -> &'static [&'static str] {
        match self {
            Ext::Node => NODE_STREAMS,
            Ext::Rust => RUST_STREAMS,
        }
    }

    /// Lay the package out in `work`; the relative path to install.
    fn package(self, work: &Path) -> &'static str {
        match self {
            Ext::Node => {
                let example = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../extensions/examples/node-every-call");
                copy_dir(&example, &work.join("node-every-call"));
                "./node-every-call"
            }
            Ext::Rust => {
                let pkg = work.join("showcase");
                std::fs::create_dir_all(&pkg).expect("the package");
                let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../orrery-ext-sdk/examples/showcase.orrery.toml");
                std::fs::copy(manifest, pkg.join("orrery.toml")).expect("the manifest");
                std::fs::copy(
                    showcase_exe(),
                    pkg.join(format!("showcase{}", std::env::consts::EXE_SUFFIX)),
                )
                .expect("the executable");
                "./showcase"
            }
        }
    }
}

/// A home, a workspace, and the extension installed into the user layer.
struct Rig {
    home: tempfile::TempDir,
    work: tempfile::TempDir,
}

impl Rig {
    fn new(ext: Ext) -> Self {
        let home = tempfile::tempdir().expect("a sandboxed home");
        let work = tempfile::tempdir().expect("a workspace");
        std::fs::create_dir_all(home.path().join("ProgramData")).expect("a sandboxed ProgramData");
        let pkg = ext.package(work.path());
        let rig = Self { home, work };
        let installed = rig.orrery(&own(&["install", pkg, "--to", "user", "--yes"]), &[]);
        assert!(
            installed.status.success(),
            "install: {}",
            String::from_utf8_lossy(&installed.stderr)
        );
        // Declared (decision 0010), or its state, hooks and sections never load.
        let id = match ext {
            Ext::Node => "every-call",
            Ext::Rust => "showcase",
        };
        let config = rig.home.path().join(".orrery/config.toml");
        let mut text = std::fs::read_to_string(&config).unwrap_or_default();
        text.push_str(&format!("\n[extensions.{id}]\n"));
        std::fs::write(&config, text).expect("the user config");
        // An unanswered workspace is not trusted, and `run` exits 4 for it.
        let workspace = rig.work.path().display().to_string();
        let trusted = rig.orrery(&own(&["--workspace", &workspace, "trust", "grant"]), &[]);
        assert!(
            trusted.status.success(),
            "trust: {}",
            String::from_utf8_lossy(&trusted.stderr)
        );
        rig
    }

    fn command(&self, argv: &[String], env: &[(&str, &str)]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
        for var in common::PROVIDER_KEYS {
            cmd.env_remove(var);
        }
        cmd.env("ORRERY_SHIPPED_DIR", common::shipped())
            .args(argv)
            .current_dir(self.work.path())
            .envs(env.iter().copied())
            .env("COLUMNS", "100")
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("ProgramData", self.home.path().join("ProgramData"));
        cmd
    }

    fn orrery(&self, argv: &[String], env: &[(&str, &str)]) -> Output {
        self.command(argv, env)
            .stdin(Stdio::null())
            .output()
            .expect("the orrery binary runs")
    }

    fn state(&self) -> PathBuf {
        self.work.path().join(".orrery")
    }

    /// Workspace, state dir and one `--provider fixture:` per pass.
    fn flags(&self, ext: Ext) -> Vec<String> {
        let mut argv = own(&[
            "--workspace",
            &self.work.path().display().to_string(),
            "--state-dir",
            &self.state().display().to_string(),
        ]);
        for stream in ext.streams() {
            argv.push("--provider".to_owned());
            argv.push(format!("fixture:{}", fixture(stream).display()));
        }
        argv
    }

    /// Every entry of every session in the state dir's store, as JSON.
    fn entries(&self) -> Vec<Value> {
        let store = orrery_harness::features::open_store(&self.state()).expect("the session store");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        rt.block_on(async {
            let mut out = Vec::new();
            for s in store.list_sessions().await.expect("sessions") {
                for e in store.entries(s.session, None).await.expect("entries") {
                    out.push(serde_json::to_value(&e).expect("an entry as JSON"));
                }
            }
            out
        })
    }
}

fn own(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}

/// Every object under `v`, at any depth, whose `t` is `t`.
fn tagged<'a>(v: &'a Value, t: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            if map.get("t").and_then(Value::as_str) == Some(t) {
                out.push(v);
            }
            map.values().for_each(|v| tagged(v, t, out));
        }
        Value::Array(items) => items.iter().for_each(|v| tagged(v, t, out)),
        _ => {}
    }
}

/// The session's `t` entries, as text.
fn logged(entries: &[Value], t: &str) -> Vec<String> {
    let mut found = Vec::new();
    for e in entries {
        tagged(e, t, &mut found);
    }
    found.into_iter().map(Value::to_string).collect()
}

/// The `TOOL_CALL_RESULT` frame of one call, as text.
fn result_of(frames: &[Value], call: &str) -> String {
    frames
        .iter()
        .find(|f| f["type"] == "TOOL_CALL_RESULT" && f["toolCallId"] == call)
        .map(Value::to_string)
        .unwrap_or_else(|| panic!("no result for call {call} in: {frames:#?}"))
}

/// What `run -p --json` and the session log say for every call the Node
/// example makes, with nobody to ask.
fn assert_node_run(rig: &Rig, out: &Output) {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    // The gate denied a call, so `run` exits 4: denied by policy (docs-site/automate/run.md).
    assert_eq!(out.status.code(), Some(4), "{stdout}\n{stderr}");
    let frames = common::jsonl(&out.stdout);

    // model.complete: the recap is the completion's text, and names its model.
    let recap = result_of(&frames, RECAP);
    assert!(
        recap.contains("RECAP-LINE the person asked for a recap"),
        "model.complete answered: {recap}"
    );
    // person.ask under `run`: refused, saying why.
    let ship = result_of(&frames, SHIP);
    assert!(
        ship.contains("non-interactive"),
        "the ask is refused with its reason: {ship}"
    );
    // tool.before gate: the force-push never ran.
    let push = result_of(&frames, FORCE_PUSH);
    assert!(
        push.contains("no force-push: push a new branch instead"),
        "the gate denied it: {push}"
    );

    let entries = rig.entries();
    // session.append: an ext.message, from the session read and the recap.
    let appended = logged(&entries, "ext.message");
    assert!(
        appended
            .iter()
            .any(|e| e.contains("every-call") && e.contains("Recap so far: RECAP-LINE")),
        "session.append wrote an ext.message: {appended:#?}"
    );
    // The timer fired during the slow pass, and onTimer sent input to the run,
    // recorded as the extension's.
    let sent = logged(&entries, "ext.send");
    assert!(
        sent.iter()
            .any(|e| e.contains("\"ext\":\"every-call\"") && e.contains("Time to wrap up")),
        "the timer fired and run.send queued input from ext:every-call: {sent:#?}"
    );
    // The queued input was a step of its own: the last pass answered it.
    assert!(
        stdout.contains("EVERY-CALL-DONE"),
        "the queued input ran: {stdout}"
    );
}

/// The same for the Rust showcase.
fn assert_rust_run(rig: &Rig, out: &Output) {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    // The gate denied a call, so `run` exits 4: denied by policy (docs-site/automate/run.md).
    assert_eq!(out.status.code(), Some(4), "{stdout}\n{stderr}");
    let frames = common::jsonl(&out.stdout);

    let demo = result_of(&frames, DEMO);
    assert!(
        demo.contains("not asked:") && demo.contains("non-interactive"),
        "the ask is refused with its reason: {demo}"
    );
    assert!(
        demo.contains("SUMMARY-LINE a test session"),
        "model.complete answered: {demo}"
    );
    assert!(
        demo.contains("entry") && demo.contains("timer"),
        "it appended and set a timer: {demo}"
    );
    let rm = result_of(&frames, RM_RF);
    assert!(
        rm.contains("showcase refuses `rm -rf`"),
        "the gate denied it: {rm}"
    );
    // ui.notify with no screen goes to stderr: set, then fired.
    assert!(
        stderr.contains("showcase: timer") && stderr.contains("set"),
        "the toast: {stderr}"
    );
    assert!(
        stderr.contains("fired (notes)"),
        "the timer fired mid-run: {stderr}"
    );

    let entries = rig.entries();
    let appended = logged(&entries, "ext.message");
    assert!(
        appended
            .iter()
            .any(|e| e.contains("showcase") && e.contains("for a summary")),
        "session.append wrote an ext.message: {appended:#?}"
    );
    let sent = logged(&entries, "ext.send");
    assert!(
        sent.iter().any(|e| e.contains("\"ext\":\"showcase\"") && e.contains("Carry on from the summary.")),
        "run.send was recorded as ext:showcase's: {sent:#?}"
    );
    assert!(
        stdout.contains("SHOWCASE-DONE"),
        "the run finished: {stdout}"
    );
}

fn run_p(rig: &Rig, ext: Ext, env: &[(&str, &str)]) -> Output {
    let mut argv = rig.flags(ext);
    argv.extend(own(&["run", "-p", "use every call", "--json"]));
    rig.orrery(&argv, env)
}

#[test]
fn node_every_call_in_run_p_json() {
    if !node_or_skip() {
        return;
    }
    let rig = Rig::new(Ext::Node);
    let out = run_p(&rig, Ext::Node, &[]);
    assert_node_run(&rig, &out);
}

#[test]
fn rust_showcase_in_run_p_json() {
    let rig = Rig::new(Ext::Rust);
    let out = run_p(&rig, Ext::Rust, &[]);
    assert_rust_run(&rig, &out);
}

/// The `recap` section, read from state, is in a pass after the recap: the
/// kernel's context debug line lists what each pass recalls.
#[test]
fn node_context_section_reaches_the_next_pass() {
    if !node_or_skip() {
        return;
    }
    let rig = Rig::new(Ext::Node);
    let out = run_p(
        &rig,
        Ext::Node,
        &[("RUST_LOG", "orrery.kernel.context=debug")],
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("## recap (every-call)") && stderr.contains("Recap so far: RECAP-LINE"),
        "the section is in a pass after the recap: {stderr}"
    );
}

/// `orrery serve`, its session id, and stderr drained.
struct Served {
    child: Child,
    http: String,
    session: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        // Our own child, by its handle.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn serve(rig: &Rig, ext: Ext) -> Served {
    let mut argv = rig.flags(ext);
    argv.push("serve".to_owned());
    let mut child = rig
        .command(&argv, &[])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("serve runs");
    let mut out = BufReader::new(child.stdout.take().expect("stdout"));
    let mut err = BufReader::new(child.stderr.take().expect("stderr"));
    let (mut pipe, mut http) = (String::new(), String::new());
    out.read_line(&mut pipe).expect("the pipe endpoint");
    out.read_line(&mut http).expect("the HTTP endpoint");
    let mut session = String::new();
    let mut line = String::new();
    while {
        line.clear();
        err.read_line(&mut line).expect("serve narrates") > 0
    } {
        if let Some(id) = line.trim().strip_prefix("orrery: session ") {
            session = id.to_owned();
            break;
        }
    }
    assert!(!session.is_empty(), "serve names the session");
    std::thread::spawn(move || {
        let mut sink = String::new();
        let _ = err.read_to_string(&mut sink);
    });
    Served {
        child,
        http: http.trim().to_owned(),
        session,
    }
}

/// `orrery attach --ui json`, its stdout collected as it arrives.
fn watch(rig: &Rig, served: &Served) -> (Child, Arc<Mutex<String>>) {
    let argv = own(&[
        "--workspace",
        &rig.work.path().display().to_string(),
        "attach",
        &served.http,
        "--ui",
        "json",
        "--since",
        "0",
    ]);
    let mut child = rig
        .command(&argv, &[])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("attach runs");
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&seen);
    let out = child.stdout.take().expect("stdout");
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let mut s = sink.lock().expect("the sink");
            s.push_str(&line);
            s.push('\n');
        }
    });
    (child, seen)
}

fn control(served: &Served, body: &Value) -> String {
    let host = served
        .http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .expect("a host");
    let body = body.to_string();
    let mut socket = std::net::TcpStream::connect(host).expect("HTTP answers");
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .expect("the request is written");
    let mut answer = String::new();
    socket.read_to_string(&mut answer).expect("an answer");
    answer
}

fn wait_for(what: &str, seen: &Arc<Mutex<String>>, needle: &str) -> String {
    let started = Instant::now();
    loop {
        let text = seen.lock().expect("the sink").clone();
        if text.contains(needle) {
            return text;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "no {what} in: {text}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The pending surface whose question says `prompt`, by id.
fn pending(seen: &str, prompt: &str) -> Option<String> {
    seen.lines()
        .filter_map(|l| {
            serde_json::from_str::<Value>(l.trim().strip_prefix("data:").unwrap_or(l).trim()).ok()
        })
        .filter(|e| e["type"] == "STATE_DELTA")
        .flat_map(|e| e["delta"].as_array().cloned().unwrap_or_default())
        .find_map(|op| {
            (op["value"]["status"] == "pending" && op["value"].to_string().contains(prompt))
                .then(|| {
                    op["path"]
                        .as_str()?
                        .strip_prefix("/surfaces/")
                        .map(str::to_owned)
                })
                .flatten()
        })
}

/// Submit a turn, answer the extension's confirm with "yes" as the json
/// client, and wait for the run's last word.
fn served_turn(rig: &Rig, ext: Ext, prompt: &str, last: &str) -> (String, Vec<Value>) {
    let served = serve(rig, ext);
    let (watcher, seen) = watch(rig, &served);
    std::thread::sleep(Duration::from_millis(500));
    let submitted = control(
        &served,
        &json!({
            "t": "turn.submit",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": served.session,
            "input": { "text": "use every call" },
        }),
    );
    assert!(submitted.starts_with("HTTP/1.1 200"), "{submitted}");

    let started = Instant::now();
    let surface = loop {
        if let Some(id) = pending(&seen.lock().expect("the sink"), prompt) {
            break id;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the ask `{prompt}` never reached the client: {}",
            seen.lock().expect("the sink")
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    let answered = control(
        &served,
        &json!({
            "t": "intent",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": served.session,
            "surface": surface,
            "value": "yes",
        }),
    );
    assert!(
        answered.contains("\"accepted\":true"),
        "the client's answer was taken: {answered}"
    );
    let text = wait_for("last word", &seen, last);
    // Read the log while serve still runs: its recorder writes behind.
    std::thread::sleep(Duration::from_secs(1));
    let entries = rig.entries();
    drop(watcher);
    drop(served);
    (text, entries)
}

#[test]
fn node_every_call_under_serve_with_the_ask_answered() {
    if !node_or_skip() {
        return;
    }
    let rig = Rig::new(Ext::Node);
    let (text, entries) = served_turn(&rig, Ext::Node, "Ship v1?", "EVERY-CALL-DONE");
    assert!(
        text.contains("RECAP-LINE"),
        "model.complete answered: {text}"
    );
    assert!(
        text.contains("\\\"shipped\\\":true") || text.contains("shipped\":true"),
        "the answer reached the tool: {text}"
    );
    assert!(text.contains("no force-push"), "the gate denied it: {text}");
    assert!(
        logged(&entries, "ext.message")
            .iter()
            .any(|e| e.contains("Recap so far: RECAP-LINE")),
        "session.append: {entries:#?}"
    );
    assert!(
        logged(&entries, "ext.send")
            .iter()
            .any(|e| e.contains("\"ext\":\"every-call\"") && e.contains("Time to wrap up")),
        "the timer fired and run.send went in: {entries:#?}"
    );
}

#[test]
fn rust_showcase_under_serve_with_the_ask_answered() {
    let rig = Rig::new(Ext::Rust);
    let (text, entries) = served_turn(&rig, Ext::Rust, "Summarise?", "SHOWCASE-DONE");
    assert!(
        text.contains("SUMMARY-LINE a test session"),
        "model.complete answered: {text}"
    );
    assert!(
        !text.contains("not asked:"),
        "the client answered the ask: {text}"
    );
    assert!(
        text.contains("showcase refuses"),
        "the gate denied it: {text}"
    );
    assert!(
        logged(&entries, "ext.message")
            .iter()
            .any(|e| e.contains("for a summary")),
        "session.append: {entries:#?}"
    );
    assert!(
        logged(&entries, "ext.send")
            .iter()
            .any(|e| e.contains("\"ext\":\"showcase\"")),
        "run.send: {entries:#?}"
    );
}
