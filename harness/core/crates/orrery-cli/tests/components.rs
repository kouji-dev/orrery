//! Plan 42 W2.1/W2.5 (decision 0092 §4–§6), through the binary: a process
//! extension shows a component, a client attached to `serve` receives its
//! structure under `/ui/components`, its node, and its data under
//! `/data/<owner>/<id>`; a `ui.intent` on the node reaches the extension as
//! `ui/event`, whose answer (`ui/data`, `ui/status`) comes back to the client.
//!
//! The extension is a few lines of stdlib Python speaking raw JSON-RPC, like
//! `extensions/examples/ci-watch`. No model is called: the fixture provider
//! is configured and never asked. Its own home, so nothing of the
//! developer's `~/.orrery` (or a key) is read.
//!
//! Plan 42 W5.2/W5.3 through the binary too: the two worked examples. The
//! declared `ci-watch-toml` in `run -p --json` (its text form, its data under
//! `/data`, a rewritten status file as a `/data` delta), and the code-mode
//! `ci-watch` through `serve` + `attach` (show, data, a chosen job as
//! `ui/event`, the data it changes).

mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

const MANIFEST: &str = r#"api      = "orrery-ext/1"
runtime  = "python"

[extension]
id       = "panel"
version  = "0.1.0"
resident = true

# Declared, as ci-watch does: an extension that provides nothing is never started.
[[provides.placements]]
id        = "runs"
placement = "pane.right"
title     = "Runs"

[requires]
ui = true
"#;

/// Shows `runs` as an inline structure bound to `{failed: 2}`; on `ui/event`
/// sets `failed` to 0 and says which action arrived in a status segment.
const MAIN: &str = r#"import json, sys

def send(message):
    body = json.dumps(message).encode("utf-8")
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()

def read():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        name, _, value = line.partition(b":")
        if name.strip().lower() == b"content-length":
            length = int(value.strip())
    return json.loads(sys.stdin.buffer.read(length).decode("utf-8"))

next_id = [100]
def request(method, params):
    next_id[0] += 1
    send({"jsonrpc": "2.0", "id": next_id[0], "method": method, "params": params})

while True:
    msg = read()
    if msg is None:
        break
    method, ident, params = msg.get("method"), msg.get("id"), msg.get("params") or {}
    if method is None:
        if "error" in msg:
            sys.stderr.write("panel: refused: %s\n" % json.dumps(msg["error"]))
        continue
    if method == "ext/load":
        send({"jsonrpc": "2.0", "id": ident, "result": {"tools": [], "problems": []}})
        request("ui/show", {"id": "runs", "placement": "pane.right",
                            "structure": {"type": "text", "value": "${/failed} failed"},
                            "data": {"failed": 2}})
    elif method == "ui/event":
        request("ui/data", {"id": params["id"], "set": {"failed": 0}})
        request("ui/status", {"key": "pressed", "text": "pressed %s" % params["action"]})
    elif method == "ext/shutdown":
        send({"jsonrpc": "2.0", "id": ident, "result": {}})
        break
    elif ident is not None:
        send({"jsonrpc": "2.0", "id": ident, "error": {"code": -32601, "message": method}})
"#;

/// A red bar that means "you do not have python" helps nobody.
fn python_or_skip() -> bool {
    let found = Command::new("python")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !found {
        eprintln!("skipped: no `python` on PATH");
    }
    found
}

/// A child killed when the test ends, whatever happens.
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn orrery(home: &Path, work: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    for var in common::PROVIDER_KEYS {
        cmd.env_remove(var);
    }
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args)
        .current_dir(work)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"));
    cmd
}

/// The extension installed into `home`'s user layer, declared, and `work`
/// trusted.
fn rig(home: &Path, work: &Path) {
    let pkg = work.join("panel");
    std::fs::create_dir_all(&pkg).expect("the package");
    std::fs::write(pkg.join("orrery.toml"), MANIFEST).expect("the manifest");
    std::fs::write(pkg.join("main.py"), MAIN).expect("the extension");
    install(home, work, &pkg, "panel");
}

/// A worked example in `harness/extensions/examples`.
fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/examples")
        .join(name)
}

/// `pkg` installed into `home`'s user layer with its grants (`--yes`),
/// declared as `[extensions.<id>]`, and `work` trusted.
fn install(home: &Path, work: &Path, pkg: &Path, id: &str) {
    std::fs::create_dir_all(home.join("ProgramData")).expect("a sandboxed ProgramData");
    let pkg = pkg.display().to_string();
    let installed = orrery(home, work, &["install", &pkg, "--to", "user", "--yes"])
        .stdin(Stdio::null())
        .output()
        .expect("orrery runs");
    assert!(
        installed.status.success(),
        "install: {}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let config = home.join(".orrery/config.toml");
    let mut text = std::fs::read_to_string(&config).unwrap_or_default();
    if !text.contains(&format!("[extensions.{id}]")) {
        text.push_str(&format!("\n[extensions.{id}]\n"));
        std::fs::write(&config, text).expect("the user config");
    }
    let workspace = work.display().to_string();
    let trusted = orrery(home, work, &["--workspace", &workspace, "trust", "grant"])
        .stdin(Stdio::null())
        .output()
        .expect("orrery runs");
    assert!(
        trusted.status.success(),
        "trust: {}",
        String::from_utf8_lossy(&trusted.stderr)
    );
}

/// `POST /control` over a plain socket.
fn post_control(http: &str, body: &serde_json::Value) -> String {
    use std::io::{Read, Write};
    let host = http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .expect("the endpoint names a host");
    let body = body.to_string();
    let mut socket = std::net::TcpStream::connect(host).expect("the HTTP listener answers");
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .expect("the request is written");
    let mut answer = String::new();
    socket
        .read_to_string(&mut answer)
        .expect("the answer is read");
    answer
}

/// Lines `child` prints, gathered as they come.
fn gather(child: &mut Child) -> Arc<Mutex<String>> {
    let printed = Arc::new(Mutex::new(String::new()));
    let out = child.stdout.take().expect("stdout is piped");
    let sink = Arc::clone(&printed);
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let mut p = sink.lock().unwrap();
            p.push_str(&line);
            p.push('\n');
        }
    });
    printed
}

/// Wait until `printed` satisfies `done`, or fail naming `what`.
fn wait_for(printed: &Mutex<String>, what: &str, done: impl Fn(&str) -> bool) {
    let started = Instant::now();
    while !done(&printed.lock().unwrap()) {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{what}: {}",
            printed.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `orrery serve` with the fixture provider, its endpoint and session.
struct Served {
    _child: Killed,
    http: String,
    session: String,
}

fn serve(home: &Path, work: &Path) -> Served {
    let mut args = common::base(work, &["text-turn.jsonl"]);
    args.push("serve".to_owned());
    let argv: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut served = Killed(
        orrery(home, work, &argv)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("serve runs"),
    );
    let mut out = BufReader::new(served.0.stdout.take().expect("stdout is piped"));
    let mut err = BufReader::new(served.0.stderr.take().expect("stderr is piped"));
    let (mut pipe, mut http) = (String::new(), String::new());
    out.read_line(&mut pipe).expect("serve printed the pipe");
    out.read_line(&mut http)
        .expect("serve printed the HTTP endpoint");
    let http = http.trim().to_owned();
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
    assert!(!session.is_empty(), "serve names the session on stderr");
    // Keep draining stderr, so serve never blocks on a full pipe.
    // Echoed, so a failure shows what serve said.
    std::thread::spawn(move || {
        for l in err.lines().map_while(Result::ok) {
            eprintln!("serve: {l}");
        }
    });
    Served {
        _child: served,
        http,
        session,
    }
}

/// `orrery attach --ui json --since 0` to `http`, and what it prints.
fn attach(home: &Path, work: &Path, http: &str) -> (Killed, Arc<Mutex<String>>) {
    let workspace = work.display().to_string();
    let mut watcher = Killed(
        orrery(
            home,
            work,
            &[
                "--workspace",
                &workspace,
                "attach",
                http,
                "--ui",
                "json",
                "--since",
                "0",
            ],
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("attach runs"),
    );
    let printed = gather(&mut watcher.0);
    (watcher, printed)
}

/// Every JSON frame in `text`. It takes the text, not the mutex: a `wait_for`
/// condition already holds the lock, and locking again would deadlock.
fn frames(text: &str) -> Vec<serde_json::Value> {
    text.lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// A `STATE_DELTA` op at `path` whose value is `value`.
fn delta_at(frames: &[serde_json::Value], path: &str, value: &serde_json::Value) -> bool {
    frames.iter().any(|f| {
        f["type"] == "STATE_DELTA"
            && f["delta"].as_array().is_some_and(|ops| {
                ops.iter()
                    .any(|op| op["path"] == path && &op["value"] == value)
            })
    })
}

#[test]
fn a_shown_component_reaches_the_client_and_its_action_reaches_the_extension() {
    if !python_or_skip() {
        return;
    }
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = common::workspace();
    rig(home.path(), work.path());

    let served = serve(home.path(), work.path());
    let (_watcher, printed) = attach(home.path(), work.path(), &served.http);
    let (http, session) = (&served.http, &served.session);

    // The structure, the node naming it and its data, and the data itself.
    wait_for(&printed, "the component never reached the client", |p| {
        p.contains(r#""component":"ext:panel#runs""#)
            && p.contains(r#""data":"/data/ext:panel/runs""#)
            && p.contains(r#""ext:panel#runs":{"type":"text""#)
            && p.contains(r#""failed":2"#)
    });
    let frames: Vec<serde_json::Value> = printed
        .lock()
        .unwrap()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    assert!(
        frames.iter().any(|f| {
            (f["type"] == "STATE_DELTA"
                && f["delta"].as_array().is_some_and(|ops| {
                    ops.iter().any(|op| {
                        op["path"]
                            .as_str()
                            .is_some_and(|p| p == "/data" || p.starts_with("/data/"))
                    })
                }))
                || (f["type"] == "STATE_SNAPSHOT"
                    && f["snapshot"]["data"]["ext:panel"]["runs"]["failed"] == 2)
        }),
        "the data rides AG-UI state at `/data`, beside `/ui`: {frames:#?}"
    );

    // A committed action on the node goes to its owner as `ui/event`.
    let node = orrery_proto::placed_node("ext:panel", "runs");
    let answer = post_control(
        http,
        &json!({
            "t": "ui.intent", "id": orrery_proto::ReqId::new().to_string(), "session": session,
            "node": node, "action": "retry", "value": null,
        }),
    );
    assert!(
        answer.contains(r#""accepted":true"#),
        "the intent reached the extension: {answer}"
    );
    wait_for(&printed, "the extension never answered the event", |p| {
        p.contains("pressed retry") && p.contains("/data/ext:panel/runs/failed")
    });

    // A node that is no component is still not accepted.
    let other = post_control(
        http,
        &json!({
            "t": "ui.intent", "id": orrery_proto::ReqId::new().to_string(), "session": session,
            "node": orrery_proto::placed_node("ext:panel", "nothing"), "action": "retry", "value": null,
        }),
    );
    assert!(other.contains(r#""accepted":false"#), "{other}");
}

/// What `.ci/status.json` holds at first: one job of three failed.
const STATUS: &str = r#"{ "workflow": "build", "status": "failed", "failed": 1, "total": 3,
  "jobs": [ { "name": "lint", "status": "passed" }, { "name": "test", "status": "failed" }, { "name": "build", "status": "passed" } ] }"#;

/// And after CI reran `test`.
const STATUS_GREEN: &str = r#"{ "workflow": "build", "status": "passing", "failed": 0, "total": 3,
  "jobs": [ { "name": "lint", "status": "passed" }, { "name": "test", "status": "passed" }, { "name": "build", "status": "passed" } ] }"#;

/// A turn that waits 8 s before its answer, so the declared pane is read,
/// and read again after the file changes, while `run -p` is still running.
const SLOW_TURN: &str = r#"{"t":"started","id":"msg_fixture_slow"}
{"delay_ms":8000,"t":"text-delta","text":"CI-LOOKED-AT"}
{"t":"done","stop":"end-turn"}
"#;

/// `field` of the data at `at` is `value`: in a `/data` delta, or in the
/// object a first `add` brought.
fn data_is(frames: &[serde_json::Value], at: &str, field: &str, value: &serde_json::Value) -> bool {
    delta_at(frames, &format!("{at}/{field}"), value)
        || frames.iter().any(|f| {
            let (owner, id) = at
                .trim_start_matches("/data/")
                .split_once('/')
                .expect("`/data/<owner>/<id>`");
            (f["type"] == "STATE_SNAPSHOT" && &f["snapshot"]["data"][owner][id][field] == value)
                || (f["type"] == "STATE_DELTA"
                    && f["delta"].as_array().is_some_and(|ops| {
                        ops.iter().any(|op| {
                            (op["path"] == at && &op["value"][field] == value)
                                || (op["path"] == "/data"
                                    && &op["value"][owner][id][field] == value)
                                || (op["path"] == format!("/data/{owner}")
                                    && &op["value"][id][field] == value)
                        })
                    }))
        })
}

/// Plan 42 W5.3: the declared example in `run -p --json`. Its component
/// arrives as a placed frame with its text form, its data rides AG-UI state
/// under `/data`, and rewriting `.ci/status.json` mid-run is a `/data` delta.
#[test]
fn the_declared_example_in_run_p_json_shows_its_text_form_and_data_deltas() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = common::workspace();
    std::fs::create_dir_all(work.path().join(".ci")).expect("the .ci folder");
    let status = work.path().join(".ci/status.json");
    std::fs::write(&status, STATUS).expect("the status file");
    install(
        home.path(),
        work.path(),
        &example("ci-watch-toml"),
        "ci-watch-toml",
    );
    let slow = work.path().join("slow-turn.jsonl");
    std::fs::write(&slow, SLOW_TURN).expect("the slow stream");

    let workspace = work.path().display().to_string();
    let state = work.path().join(".orrery").display().to_string();
    let provider = format!("fixture:{}", slow.display());
    let mut run = Killed(
        orrery(
            home.path(),
            work.path(),
            &[
                "--workspace",
                &workspace,
                "--state-dir",
                &state,
                "--provider",
                &provider,
                "run",
                "-p",
                "how is CI?",
                "--json",
            ],
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run -p runs"),
    );
    let err = run.0.stderr.take().expect("stderr is piped");
    std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            eprintln!("run: {l}");
        }
    });
    let printed = gather(&mut run.0);

    // The text form: what a client that does not bind shows.
    wait_for(
        &printed,
        "the declared pane's text form never reached the stream",
        |p| {
            p.contains("orrery.placed")
                && p.contains("build · failed")
                && p.contains("1 failed of 3")
        },
    );
    let at = "/data/ext:ci-watch-toml/ci";
    let seen = frames(&printed.lock().unwrap().clone());
    assert!(
        seen.iter()
            .any(|f| f.to_string().contains(r#""component":"ci-watch-toml.ci""#)),
        "the node names the declared component: {seen:#?}"
    );
    assert!(
        data_is(&seen, at, "failed", &json!(1)),
        "the file's data rides AG-UI state under `/data`: {seen:#?}"
    );

    // CI goes green: the next poll reads the file, and the change is a delta.
    std::fs::write(&status, STATUS_GREEN).expect("the status file is rewritten");
    wait_for(
        &printed,
        "the rewritten file never arrived as a `/data` delta",
        |p| delta_at(&frames(p), &format!("{at}/failed"), &json!(0)),
    );
    let seen = frames(&printed.lock().unwrap().clone());
    assert!(
        delta_at(&seen, &format!("{at}/status"), &json!("passing")),
        "only what changed is patched, field by field: {seen:#?}"
    );

    let started = Instant::now();
    let done = loop {
        if let Some(status) = run.0.try_wait().expect("run -p is waited on") {
            break status;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "run -p never finished: {}",
            printed.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(
        done.success(),
        "run -p exits 0: {}",
        printed.lock().unwrap()
    );
    wait_for(&printed, "the turn's answer", |p| {
        p.contains("CI-LOOKED-AT")
    });
}

/// Plan 42 W5.3: the code-mode example through `serve` + `attach`. It shows
/// its declared component from defaults, sends its data, and a chosen job
/// (`rerun`, the job's name as the value) reaches it as `ui/event`; the data
/// it sends back marks the job rerunning.
#[test]
fn the_code_mode_example_shows_feeds_and_hears_its_component() {
    if !python_or_skip() {
        return;
    }
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = common::workspace();
    install(home.path(), work.path(), &example("ci-watch"), "ci-watch");

    let served = serve(home.path(), work.path());
    let (_watcher, printed) = attach(home.path(), work.path(), &served.http);
    let at = "/data/ext:ci-watch/ci";

    // Shown from the schema's defaults, then the extension's data.
    wait_for(
        &printed,
        "the code-mode component never reached the client",
        |p| {
            p.contains(r#""component":"ci-watch.ci""#)
                && p.contains(r#""data":"/data/ext:ci-watch/ci""#)
        },
    );
    wait_for(
        &printed,
        "the extension's data never followed the show",
        |p| {
            let seen = frames(p);
            data_is(&seen, at, "workflow", &json!("build"))
                && data_is(&seen, at, "total", &json!(3))
        },
    );
    let text = printed.lock().unwrap().clone();
    assert!(
        frames(&text).iter().any(|f| {
            f["snapshot"]["ui"]["components"]["ci-watch.ci"]["type"] == "column"
                || f["delta"].as_array().is_some_and(|ops| {
                    ops.iter().any(|op| {
                        (op["path"] == "/ui/components"
                            && op["value"]["ci-watch.ci"]["type"] == "column")
                            || (op["path"] == "/ui/components/ci-watch.ci"
                                && op["value"]["type"] == "column")
                    })
                })
        }),
        "the structure is `ci.json`, under `/ui/components`: {text}"
    );

    // Choosing `test` in the jobs list.
    let node = orrery_proto::placed_node("ext:ci-watch", "ci");
    let answer = post_control(
        &served.http,
        &json!({
            "t": "ui.intent", "id": orrery_proto::ReqId::new().to_string(), "session": served.session,
            "node": node, "action": "rerun", "value": "test",
        }),
    );
    assert!(
        answer.contains(r#""accepted":true"#),
        "the intent reached the extension: {answer}"
    );
    wait_for(
        &printed,
        "the extension never changed the data after the event",
        |p| {
            // The defaults already had `failed: 0`: the job's own mark is the proof.
            frames(p).iter().any(|f| {
                let f = f.to_string();
                f.contains("rerunning") && f.contains(at)
            })
        },
    );
}

/// Shows `runs` once per home (a marker in its data dir), then pipelines its `ui/data`
/// without awaiting a reply: what ci-watch does on `ext/load`.
const FEED: &str = r#"import json, os, sys

def send(message):
    body = json.dumps(message).encode("utf-8")
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()

def read():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        name, _, value = line.partition(b":")
        if name.strip().lower() == b"content-length":
            length = int(value.strip())
    return json.loads(sys.stdin.buffer.read(length).decode("utf-8"))

while True:
    msg = read()
    if msg is None:
        break
    method, ident, params = msg.get("method"), msg.get("id"), msg.get("params") or {}
    if method is None and ident == 2 and "result" in msg:
        # Accepted by a session (an install's probe refuses it): never show again.
        os.makedirs(os.path.dirname(marker), exist_ok=True)
        open(marker, "w").close()
    elif method == "ext/load":
        send({"jsonrpc": "2.0", "id": ident, "result": {"tools": [], "problems": []}})
        marker = os.path.join(params["data_dir"], "shown")
        if not os.path.exists(marker):
            send({"jsonrpc": "2.0", "id": 1, "method": "ui/show", "params": {"id": "runs", "placement": "pane.right",
                  "structure": {"type": "text", "value": "${/failed} failed"}, "data": {"failed": 0}}})
            send({"jsonrpc": "2.0", "id": 2, "method": "ui/data", "params": {"id": "runs", "set": {"failed": 1}}})
    elif method == "ext/shutdown":
        send({"jsonrpc": "2.0", "id": ident, "result": {}})
        break
    elif method is not None and ident is not None:
        send({"jsonrpc": "2.0", "id": ident, "error": {"code": -32601, "message": method}})
"#;

/// Regression: in `run -p` (no screen) a pipelined `ui/data` after `ui/show`
/// stayed at the shown data. Two causes: the supervisor's handler wrapper
/// dropped `ordered`, so `ui/data` raced its `ui/show`; and data coalesced
/// for its tick went out after `RUN_FINISHED`, where `run -p` stops reading.
/// The last data must be in the frames and in the session log (a resumed
/// `run -p` draws it from the log alone: the extension does not show again).
#[test]
fn run_p_json_carries_the_last_data_sent_after_show() {
    if !python_or_skip() {
        return;
    }
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = common::workspace();
    let pkg = work.path().join("feed");
    std::fs::create_dir_all(&pkg).expect("the package");
    std::fs::write(
        pkg.join("orrery.toml"),
        MANIFEST.replace(r#"id       = "panel""#, r#"id       = "feed""#),
    )
    .expect("the manifest");
    std::fs::write(pkg.join("main.py"), FEED).expect("the extension");
    install(home.path(), work.path(), &pkg, "feed");

    let workspace = work.path().display().to_string();
    // A turn slow enough that the extension has loaded and shown before it ends.
    let slow = work.path().join("slow-turn.jsonl");
    std::fs::write(&slow, SLOW_TURN.replace("8000", "1500")).expect("the slow stream");
    let provider = format!("fixture:{}", slow.display());
    let run = |extra: &[&str]| {
        let mut args = vec![
            "--workspace",
            workspace.as_str(),
            "--provider",
            provider.as_str(),
        ];
        args.extend_from_slice(extra);
        args.extend_from_slice(&["run", "-p", "hi", "--json"]);
        let out = orrery(home.path(), work.path(), &args)
            .stdin(Stdio::null())
            .output()
            .expect("run -p runs");
        let (stdout, stderr) = (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr),
        );
        assert!(out.status.success(), "run -p exits 0: {stderr}\n{stdout}");
        stdout
    };
    let at = "/data/ext:feed/runs";

    let first = run(&[]);
    assert!(
        data_is(&frames(&first), at, "failed", &json!(1)),
        "the `ui/data` reaches the frames: {first}"
    );

    let resumed = run(&["--continue"]);
    assert!(
        data_is(&frames(&resumed), at, "failed", &json!(1)),
        "the session log holds the last data, drawn on resume: {resumed}"
    );
}

/// Sets a timer inside `ext/load`, before answering it; says in a status
/// segment whether the timer was refused or fired.
const TICKER: &str = r#"import json, sys

def send(message):
    body = json.dumps(message).encode("utf-8")
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()

def read():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        name, _, value = line.partition(b":")
        if name.strip().lower() == b"content-length":
            length = int(value.strip())
    return json.loads(sys.stdin.buffer.read(length).decode("utf-8"))

def status(text):
    send({"jsonrpc": "2.0", "id": 900, "method": "ui/status", "params": {"key": "ticker", "text": text}})

while True:
    msg = read()
    if msg is None:
        break
    method, ident, params = msg.get("method"), msg.get("id"), msg.get("params") or {}
    if method is None:
        if ident == 101 and "error" in msg:
            status("timer refused: %s" % msg["error"].get("message"))
        continue
    if method == "ext/load":
        send({"jsonrpc": "2.0", "id": 101, "method": "timer/set", "params": {"after_ms": 50, "tag": "tick"}})
        send({"jsonrpc": "2.0", "id": ident, "result": {"tools": [], "problems": []}})
    elif method == "timer/fired":
        status("fired %s" % params.get("tag"))
        if ident is not None:
            send({"jsonrpc": "2.0", "id": ident, "result": {}})
    elif method == "ext/shutdown":
        send({"jsonrpc": "2.0", "id": ident, "result": {}})
        break
    elif ident is not None:
        send({"jsonrpc": "2.0", "id": ident, "error": {"code": -32601, "message": method}})
"#;

/// Regression (plan 42, carried to plan 43 Phase 0): a `timer/set` sent while
/// `ext/load` is in flight was refused ("`timer/*` is not wired"), because
/// the harness wired timers only after extensions loaded.
#[test]
fn a_timer_set_inside_ext_load_fires() {
    if !python_or_skip() {
        return;
    }
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = common::workspace();
    let pkg = work.path().join("ticker");
    std::fs::create_dir_all(&pkg).expect("the package");
    std::fs::write(
        pkg.join("orrery.toml"),
        MANIFEST.replace(r#"id       = "panel""#, r#"id       = "ticker""#),
    )
    .expect("the manifest");
    std::fs::write(pkg.join("main.py"), TICKER).expect("the extension");
    install(home.path(), work.path(), &pkg, "ticker");

    let served = serve(home.path(), work.path());
    let (_watcher, printed) = attach(home.path(), work.path(), &served.http);
    wait_for(&printed, "the timer set in `ext/load` never fired", |p| {
        assert!(!p.contains("timer refused"), "the timer was refused: {p}");
        p.contains("fired tick")
    });
}
