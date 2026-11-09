//! Plan 50 step 3 (decision 0122), through the binary: a process extension
//! creates an A2UI surface (`ui/a2ui`), a client attached to `serve` receives
//! its structure under `/ui/components`, its node, and its data model under
//! `/data/<owner>/<id>`; a `ui.intent` on the node reaches the extension as a
//! `ui/a2ui` `action`, whose answer (`updateDataModel`, `ui/status`) comes
//! back to the client.
//!
//! The extension is a few lines of stdlib Python speaking raw JSON-RPC, like
//! `extensions/examples/ci-watch`. No model is called: the fixture provider
//! is configured and never asked. Its own home, so nothing of the
//! developer's `~/.orrery` (or a key) is read.
//!
//! Plan 50 step 7 through the binary too: the two worked examples. The
//! declared mod `ci-watch-toml` in `run -p --json` (its text form, its feed in
//! the data model under `/data`, a rewritten status file as a `/data` delta),
//! and the code-mode `ci-watch` through `serve` + `attach` (create, data, a
//! chosen job as an `action`, the data it changes).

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

/// Creates `runs`, a surface reading `{failed: 2}`; on an `action` sets
/// `failed` to 0 and says which action arrived in a status segment.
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
        request("ui/a2ui", {"version": "1.0", "createSurface": {"surfaceId": "runs",
            "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json",
            "components": [{"id": "root", "component": "Text",
                            "text": {"@call": "formatString", "args": {"value": "${/failed} failed"}}}],
            "dataModel": {"failed": 2},
            "metadata": {"extensions": {"dev_getorrery": {"place": "pane.right"}}}}})
    elif method == "ui/a2ui" and "action" in params:
        act = params["action"]
        request("ui/a2ui", {"version": "1.0", "updateDataModel": {"surfaceId": act["surfaceId"], "path": "/failed", "value": 0}})
        request("ui/status", {"key": "pressed", "text": "pressed %s" % act["name"]})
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

/// The `/data` root as a client holding only what it was sent has it: every
/// snapshot's `data`, then every `STATE_DELTA` op under `/data`, in order.
fn data_root(frames: &[serde_json::Value]) -> serde_json::Value {
    let mut root = json!({});
    for f in frames {
        if f["type"] == "STATE_SNAPSHOT" && f["snapshot"].get("ui").is_some() {
            root = json!({ "data": f["snapshot"]["data"].clone() });
        }
        for op in f["delta"].as_array().into_iter().flatten() {
            let path = op["path"].as_str().unwrap_or_default();
            if path != "/data" && !path.starts_with("/data/") {
                continue;
            }
            let (parent, last) = path.rsplit_once('/').unwrap_or(("", path));
            let last = last.replace("~1", "/").replace("~0", "~");
            let mut at = &mut root;
            for t in parent.split('/').skip(1) {
                let t = t.replace("~1", "/").replace("~0", "~");
                if at.is_array() {
                    let i: usize = t.parse().unwrap_or(0);
                    at = &mut at[i];
                } else {
                    if at.get(&t).is_none() {
                        at[&t] = json!({});
                    }
                    at = &mut at[&t];
                }
            }
            match (op["op"].as_str(), at) {
                (Some("remove"), serde_json::Value::Object(m)) => {
                    m.remove(&last);
                }
                (Some("remove"), serde_json::Value::Array(a)) => {
                    if let Ok(i) = last.parse::<usize>() {
                        if i < a.len() {
                            a.remove(i);
                        }
                    }
                }
                (Some("add"), serde_json::Value::Array(a)) => match last.parse::<usize>() {
                    Ok(i) if i <= a.len() => a.insert(i, op["value"].clone()),
                    _ => a.push(op["value"].clone()),
                },
                (_, serde_json::Value::Array(a)) => {
                    if let Some(slot) = last.parse::<usize>().ok().and_then(|i| a.get_mut(i)) {
                        *slot = op["value"].clone();
                    }
                }
                (_, at) => at[&last] = op["value"].clone(),
            }
        }
    }
    root
}

/// The value at `pointer` under the surface at `at` (`/data/<owner>/<id>`),
/// as a client folded it.
fn data_at(frames: &[serde_json::Value], at: &str, pointer: &str) -> serde_json::Value {
    data_root(frames)
        .pointer(&format!("{at}{pointer}"))
        .cloned()
        .unwrap_or(serde_json::Value::Null)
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
            && p.contains(r#""ext:panel#runs":{"catalogId""#)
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

    // A press on the node that is not one of the host's events goes to its
    // owner as a `ui/a2ui` action.
    let node = orrery_proto::placed_node("ext:panel", "runs");
    let answer = post_control(
        http,
        &json!({
            "t": "ui.intent", "id": orrery_proto::ReqId::new().to_string(), "session": session,
            "node": node, "action": "retry",
            "value": { "sourceComponentId": "root", "context": {} },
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

/// `field` of the data model at `at` is `value`, as a client folded it.
fn data_is(frames: &[serde_json::Value], at: &str, field: &str, value: &serde_json::Value) -> bool {
    &data_at(frames, at, &format!("/{field}")) == value
}

/// Plan 50 step 7: the declared mod in `run -p --json`. Its surface arrives as
/// a placed frame with its text form, its file feed rides AG-UI state under
/// `/data` (`/feeds/status/rows`), and rewriting `.ci/status.json` mid-run is
/// a `/data` delta.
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
    let row = "/feeds/status/rows/0";
    let seen = frames(&printed.lock().unwrap().clone());
    assert!(
        seen.iter().any(|f| f
            .to_string()
            .contains(r#""component":"ext:ci-watch-toml#ci""#)),
        "the node names the mod's surface: {seen:#?}"
    );
    assert_eq!(
        data_at(&seen, at, &format!("{row}/failed")),
        json!(1),
        "the feed's rows ride AG-UI state under `/data`: {seen:#?}"
    );

    // CI goes green: the next poll reads the file, and the change is a delta.
    std::fs::write(&status, STATUS_GREEN).expect("the status file is rewritten");
    wait_for(
        &printed,
        "the rewritten file never arrived as a `/data` delta",
        |p| data_at(&frames(p), at, &format!("{row}/failed")) == json!(0),
    );
    let seen = frames(&printed.lock().unwrap().clone());
    assert_eq!(
        data_at(&seen, at, &format!("{row}/status")),
        json!("passing")
    );
    assert!(
        delta_at(&seen, &format!("{at}{row}/status"), &json!("passing")),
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

/// Plan 50 step 7: the code-mode example through `serve` + `attach`. It
/// creates its surface empty, sends its data, and a chosen job (`rerun`, the
/// job's name as `context.value`) reaches it as an `action`; the data it
/// sends back marks the job rerunning.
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

    // Created empty, then the extension's data.
    wait_for(
        &printed,
        "the code-mode component never reached the client",
        |p| {
            p.contains(r#""component":"ext:ci-watch#ci""#)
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
            f["snapshot"]["ui"]["components"]["ext:ci-watch#ci"]["components"][0]["component"]
                == "Column"
                || f["delta"].as_array().is_some_and(|ops| {
                    ops.iter().any(|op| {
                        (op["path"] == "/ui/components"
                            && op["value"]["ext:ci-watch#ci"]["components"][0]["component"]
                                == "Column")
                            || (op["path"] == "/ui/components/ext:ci-watch#ci"
                                && op["value"]["components"][0]["component"] == "Column")
                    })
                })
        }),
        "the surface's components are `ci.json`'s, under `/ui/components`: {text}"
    );

    // Choosing `test` in the jobs list.
    let node = orrery_proto::placed_node("ext:ci-watch", "ci");
    let answer = post_control(
        &served.http,
        &json!({
            "t": "ui.intent", "id": orrery_proto::ReqId::new().to_string(), "session": served.session,
            "node": node, "action": "rerun",
            "value": { "sourceComponentId": "jobs", "context": { "value": "test" } },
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

/// Creates `runs` once per home (a marker in its data dir), then pipelines its
/// `updateDataModel` without awaiting a reply: what ci-watch does on `ext/load`.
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
            send({"jsonrpc": "2.0", "id": 1, "method": "ui/a2ui", "params": {"version": "1.0", "createSurface": {
                  "surfaceId": "runs", "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json",
                  "components": [{"id": "root", "component": "Text",
                                  "text": {"@call": "formatString", "args": {"value": "${/failed} failed"}}}],
                  "dataModel": {"failed": 0},
                  "metadata": {"extensions": {"dev_getorrery": {"place": "pane.right"}}}}}})
            send({"jsonrpc": "2.0", "id": 2, "method": "ui/a2ui", "params": {"version": "1.0",
                  "updateDataModel": {"surfaceId": "runs", "path": "/failed", "value": 1}}})
    elif method == "ext/shutdown":
        send({"jsonrpc": "2.0", "id": ident, "result": {}})
        break
    elif method is not None and ident is not None:
        send({"jsonrpc": "2.0", "id": ident, "error": {"code": -32601, "message": method}})
"#;

/// Regression: in `run -p` (no screen) a pipelined data update after its create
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
        "the `updateDataModel` reaches the frames: {first}"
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

/// A mod with no process (plan 50 step 5, step 8): a feed that fails says why
/// in its data, a `turn.end` rule runs `state.inc`, and `/state` is kept for
/// the workspace, all seen in `run -p --json`.
const WATCH_MANIFEST: &str = r#"[extension]
api     = "orrery-ext/2"
name    = "watch"
version = "0.1.0"
runtime = "none"

[surface.watch]
path = "./watch.json"
"#;

const WATCH_MOD: &str = r#"{
  "place": "band",
  "title": "Watch",
  "state": { "turns": 0 },
  "feeds": { "api": { "http": { "url": "http://localhost:9/none" }, "every": 3 } },
  "on": [ { "event": "turn.end", "do": [ { "event": { "name": "state.inc", "context": { "path": "/turns", "by": 1 } } } ] } ],
  "a2ui": { "version": "1.0", "createSurface": {
    "surfaceId": "watch",
    "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json",
    "components": [ { "id": "root", "component": "Text",
      "text": { "@call": "formatString", "args": { "value": "${/state/turns} turns · api ${/feeds/api/status}" } } } ] } }
}"#;

const QUICK_TURN: &str = r#"{"t":"started","id":"msg_fixture_quick"}
{"delay_ms":2500,"t":"text-delta","text":"WATCHED"}
{"t":"done","stop":"end-turn"}
"#;

/// Every file under `dir` whose name ends with `suffix`.
fn files_ending(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files_ending(&p, suffix));
        } else if p.to_string_lossy().ends_with(suffix) {
            out.push(p);
        }
    }
    out
}

#[test]
fn a_mod_says_why_its_feed_failed_and_its_rule_keeps_state() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = common::workspace();
    let pkg = work.path().join("watch");
    std::fs::create_dir_all(&pkg).expect("the package");
    std::fs::write(pkg.join("orrery.toml"), WATCH_MANIFEST).expect("the manifest");
    std::fs::write(pkg.join("watch.json"), WATCH_MOD).expect("the mod file");
    install(home.path(), work.path(), &pkg, "watch");
    let turn = work.path().join("quick-turn.jsonl");
    std::fs::write(&turn, QUICK_TURN).expect("the stream");

    let workspace = work.path().display().to_string();
    let state = work.path().join(".orrery");
    let state_arg = state.display().to_string();
    let provider = format!("fixture:{}", turn.display());
    let out = orrery(
        home.path(),
        work.path(),
        &[
            "--workspace",
            &workspace,
            "--state-dir",
            &state_arg,
            "--provider",
            &provider,
            "run",
            "-p",
            "watch",
            "--json",
        ],
    )
    .stdin(Stdio::null())
    .output()
    .expect("run -p runs");
    let printed = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "run -p exits 0: {}\n{printed}",
        String::from_utf8_lossy(&out.stderr)
    );
    let seen = frames(&printed);
    let at = "/data/ext:watch/watch";
    assert_eq!(
        data_at(&seen, at, "/feeds/api/status"),
        json!("error"),
        "a feed that cannot be reached says so: {printed}"
    );
    let why = data_at(&seen, at, "/feeds/api/error");
    assert!(
        why.as_str().is_some_and(|w| !w.is_empty()),
        "and why: {why}"
    );
    assert_eq!(
        data_at(&seen, at, "/feeds/api/rows"),
        json!([]),
        "no rows came"
    );

    // The rule ran `state.inc` at the turn's end; the state is kept for the workspace.
    let started = Instant::now();
    let kept = loop {
        let files = files_ending(&state, "watch.watch.json");
        let files = if files.is_empty() {
            files_ending(home.path(), "watch.watch.json")
        } else {
            files
        };
        if let Some(text) = files.first().and_then(|f| std::fs::read_to_string(f).ok()) {
            break text;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the state was never kept: {printed}"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    let kept: serde_json::Value = serde_json::from_str(&kept).expect("the kept state is JSON");
    assert_eq!(kept["turns"], json!(1), "turn.end ran state.inc: {kept}");
}
