//! `orrery node` (platform plan 01): one kernel holding many sessions, two
//! clients on one session, a pipe client answering consent, tokens, and
//! `node status --json`. Fixture provider only; every node runs in a home of
//! its own, so its key and pipe are the test's.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::{FINAL_TAIL, base, home_with, workspace};
use orrery_transport::frame::Hello;
use orrery_transport::listener::pipe;

const RULES: &str = "[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\nask = [\"write(./docs/**)\"]\n";

/// Every Tier 1 element: what a first-party client declares it draws.
const TO_RUN: &[&str] = &[
    "layout",
    "banner",
    "thread",
    "message",
    "dock",
    "input",
    "footer",
    "status",
    "fullscreen",
    "overlay",
    "consent",
    "trust",
    "toast",
    "retry",
    "update",
    "exit",
    "notify",
    "mode",
];

fn sandboxed<'a>(cmd: &'a mut Command, home: &Path) -> &'a mut Command {
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped());
    // `ORRERY_HOME` wins over `HOME`: left set, every test shares one home, or a real one.
    cmd.env_remove("ORRERY_HOME")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env_remove("ORRERY_ENDPOINT")
        .env_remove("ORRERY_TOKEN")
        .env_remove("ORRERY_NODE_TOKEN")
        .env_remove("ORRERY_NODE_ID")
        .env_remove("ORRERY_SESSION")
}

/// A foreground `orrery node run`, and where it listens.
struct Node {
    child: Child,
    pipe: String,
    http: String,
}

impl Drop for Node {
    fn drop(&mut self) {
        // Asked first, so its sessions end `closed`; then the child this
        // test started, by its own handle.
        let _ = try_post(&self.http, &serde_json::json!({ "t": "node.stop" }));
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn node(dir: &Path, home: &Path, streams: &[&str]) -> Node {
    let mut args = base(dir, streams);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let (mut pipe, mut http) = (String::new(), String::new());
    out.read_line(&mut pipe).unwrap();
    out.read_line(&mut http).unwrap();
    let mut err = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        let mut sink = String::new();
        let _ = err.read_to_string(&mut sink);
    });
    let (pipe, http) = (pipe.trim().to_owned(), http.trim().to_owned());
    assert!(
        pipe.starts_with("pipe:orrery-node-"),
        "the node's pipe: {pipe}"
    );
    assert!(
        http.starts_with("http://127.0.0.1:"),
        "loopback by default: {http}"
    );
    Node { child, pipe, http }
}

fn orrery(dir: &Path, home: &Path, args: &[&str]) -> Output {
    sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

fn try_post(http: &str, body: &serde_json::Value) -> std::io::Result<String> {
    try_post_as(http, body, None)
}

fn try_post_as(
    http: &str,
    body: &serde_json::Value,
    bearer: Option<&str>,
) -> std::io::Result<String> {
    let host = http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    let body = body.to_string();
    let mut socket = std::net::TcpStream::connect(&host)?;
    let auth = bearer
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut answer = String::new();
    socket.read_to_string(&mut answer)?;
    Ok(answer)
}

fn status(dir: &Path, home: &Path) -> serde_json::Value {
    let out = orrery(dir, home, &["node", "status", "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "status --json is JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ok() {
        assert!(started.elapsed() < Duration::from_secs(30), "never: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `node status --json`: its shape when nothing runs, when a node runs, and
/// after `new` started a second session; then `node down` stops it.
#[tokio::test(flavor = "multi_thread")]
async fn node_status_json_lists_sessions() {
    let (dir, home) = (workspace(), home_with(""));
    let before = status(dir.path(), home.path());
    assert_eq!(
        before,
        serde_json::json!({ "running": false, "sessions": [] })
    );

    let mut node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let now = status(dir.path(), home.path());
    assert_eq!(now["running"], true, "{now}");
    assert_eq!(now["pid"], node.child.id(), "{now}");
    assert_eq!(now["pipe"], node.pipe.as_str());
    assert_eq!(now["http"], node.http.as_str());
    assert!(
        now["fingerprint"].as_str().is_some_and(|f| !f.is_empty()),
        "{now}"
    );
    let record = std::fs::read_to_string(home.path().join(".orrery/node/node.json")).unwrap();
    let record: serde_json::Value = serde_json::from_str(&record).unwrap();
    assert!(
        record["born"].as_str().is_some_and(|b| !b.is_empty()),
        "the record tells its process from another with its id: {record}"
    );
    let sessions = now["sessions"].as_array().expect("a list");
    assert_eq!(sessions.len(), 1, "the session it opened: {now}");
    for key in ["id", "clients", "started_ms"] {
        assert!(
            sessions[0].get(key).is_some(),
            "each session has `{key}`: {now}"
        );
    }

    let name = node.pipe.trim_start_matches("pipe:").to_owned();
    let made = pipe::connect(
        &name,
        Hello {
            session: Some("new".into()),
            ..Hello::default()
        },
    )
    .await
    .expect("a new session");
    let made_id = made.ack().session.clone().expect("named");
    // Where it streams from: the node's machine (its host name before a join).
    assert!(
        made.ack().machine.as_deref().is_some_and(|m| !m.is_empty()),
        "{:?}",
        made.ack()
    );
    let now = status(dir.path(), home.path());
    let ids: Vec<&str> = now["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 2, "{now}");
    assert_eq!(ids[1], made_id, "the new one is listed: {now}");
    drop(made);

    let down = orrery(dir.path(), home.path(), &["node", "down"]);
    assert!(
        down.status.success(),
        "{}",
        String::from_utf8_lossy(&down.stderr)
    );
    wait_until("the node exits", || {
        matches!(node.child.try_wait(), Ok(Some(_)))
    });
    assert_eq!(status(dir.path(), home.path())["running"], false);
}

/// For scripts and the install script: a stopped node is exit 1 without
/// `--json` (`orrery node status || orrery node up`), 0 with it (its readers
/// look at `running`); `orrery --version --json` is one JSON object.
#[test]
fn node_status_exit_code_and_version_json() {
    let (dir, home) = (workspace(), home_with(""));
    let plain = orrery(dir.path(), home.path(), &["node", "status"]);
    assert_eq!(
        plain.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&plain.stderr)
    );
    assert!(String::from_utf8_lossy(&plain.stderr).contains("orrery node up"));
    let json = orrery(dir.path(), home.path(), &["node", "status", "--json"]);
    assert!(json.status.success());
    let version = orrery(dir.path(), home.path(), &["--version", "--json"]);
    assert!(version.status.success());
    let v: serde_json::Value = serde_json::from_slice(&version.stdout).expect("one JSON object");
    assert_eq!(v["name"], "orrery");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
    assert!(v["os"].is_string() && v["providers"].is_array(), "{v}");
    assert_eq!(
        v["build"],
        orrery_transport::BUILD,
        "the build `node.info` answers too"
    );
}

/// The first node started becomes the default (decision 0187): `node list`
/// marks it, `node default` prints it, an unknown id is refused with the fix,
/// and the key is in `config.toml`.
#[test]
fn the_first_node_is_the_default_and_node_default_names_it() {
    let (dir, home) = (workspace(), home_with(""));
    let none = orrery(dir.path(), home.path(), &["node", "default"]);
    assert_eq!(none.status.code(), Some(1), "no default before any node");
    assert!(String::from_utf8_lossy(&none.stderr).contains("orrery node up"));

    let running = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let list = orrery(dir.path(), home.path(), &["node", "list", "--json"]);
    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&list.stdout).expect("one JSON object");
    let id = v["nodes"][0]["id"].as_str().expect("an id").to_owned();
    assert_eq!(v["nodes"].as_array().map(Vec::len), Some(1), "{v}");
    assert_eq!(v["nodes"][0]["running"], true, "{v}");
    assert_eq!(
        v["nodes"][0]["default"], true,
        "the first node started: {v}"
    );
    assert_eq!(v["default"], id.as_str());

    let printed = orrery(dir.path(), home.path(), &["node", "default"]);
    assert!(printed.status.success());
    assert_eq!(String::from_utf8_lossy(&printed.stdout).trim(), id);
    let config = std::fs::read_to_string(home.path().join(".orrery/config.toml")).unwrap();
    assert!(config.contains(&format!("default = \"{id}\"")), "{config}");

    let wrong = orrery(dir.path(), home.path(), &["node", "default", "nope"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("orrery node list"));
    let again = orrery(dir.path(), home.path(), &["node", "default", &id]);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    drop(running);
}

/// Two `orrery attach` on one session: one watches, the other submits, and
/// both see the turn.
#[test]
fn node_two_clients_one_session_see_each_others_turns() {
    let (dir, home) = (workspace(), home_with(""));
    let node = node(
        dir.path(),
        home.path(),
        &["tool-call.jsonl", "text-turn.jsonl"],
    );
    let session = status(dir.path(), home.path())["sessions"][0]["id"]
        .as_str()
        .expect("a session")
        .to_owned();

    let attach = |extra: &[&str]| {
        let mut args = vec![
            "--workspace".to_owned(),
            dir.path().display().to_string(),
            "attach".to_owned(),
        ];
        args.extend(extra.iter().map(|s| (*s).to_owned()));
        sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("attach runs")
    };
    // The watcher names the session; the submitter takes the node's first,
    // which is the same one.
    let watcher = attach(&[&session, "--ui", "json"]);
    let http = node.http.clone();
    wait_until("the watcher is attached", || {
        try_post(&http, &serde_json::json!({ "t": "sessions.list" }))
            .is_ok_and(|a| a.contains("\"clients\":1"))
    });
    let submitter = attach(&["--ui", "json", "-p", "what is in Cargo.toml?"]);

    let submitter = submitter
        .wait_with_output()
        .expect("the submitter finishes");
    let watcher = watcher.wait_with_output().expect("the watcher finishes");
    for (who, out) in [("submitter", &submitter), ("watcher", &watcher)] {
        let seen = String::from_utf8_lossy(&out.stdout);
        assert!(
            seen.contains("RUN_FINISHED"),
            "the {who} saw the turn end: {seen}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(seen.contains(FINAL_TAIL), "and its text: {seen}");
    }
}

/// A pipe client that draws consent answers the prompt (platform plan 01 gap
/// 5): the write waits for it, and goes ahead once it allows.
#[tokio::test(flavor = "multi_thread")]
async fn node_pipe_client_answers_consent() {
    let (dir, home) = (workspace(), home_with(RULES));
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let node = node(
        dir.path(),
        home.path(),
        &["tool-call-write-docs.jsonl", "text-turn.jsonl"],
    );
    let name = node.pipe.trim_start_matches("pipe:").to_owned();

    // A watcher that declares nothing: it cannot answer, and it does not
    // stop the one that can.
    let _watcher = pipe::connect(&name, Hello::default())
        .await
        .expect("watcher");
    let mut tui = pipe::connect(
        &name,
        Hello {
            client: Some("tui".into()),
            draws: Some(TO_RUN.iter().map(|s| (*s).to_owned()).collect()),
            ..Hello::default()
        },
    )
    .await
    .expect("the answering client attaches");
    let session: orrery_proto::SessionId = tui.ack().session.as_deref().unwrap().parse().unwrap();
    tui.send(&orrery_proto::Request::TurnSubmit {
        id: orrery_proto::ReqId::new(),
        session,
        input: orrery_proto::UserInput::text("write it"),
    })
    .await
    .expect("submit");

    let prompt = loop {
        let frame = tokio::time::timeout(Duration::from_secs(30), tui.next_frame())
            .await
            .expect("a prompt in time")
            .expect("the connection stays open");
        if let orrery_agui::AguiEvent::Custom { name, value } = &frame.event
            && name == "orrery.consent.request"
        {
            break value["prompt"]["id"].as_str().expect("an id").to_owned();
        }
    };
    assert!(
        !dir.path().join("docs/notes.md").exists(),
        "the write waits for the answer"
    );
    tui.send(&orrery_proto::Request::ConsentAnswer {
        id: orrery_proto::ReqId::new(),
        prompt: prompt.parse().unwrap(),
        answer: orrery_proto::ConsentAnswerKind::AllowOnce,
    })
    .await
    .expect("answer");
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(30), tui.next_frame())
            .await
            .expect("the resolution in time")
            .expect("open");
        if let orrery_agui::AguiEvent::Custom { name, value } = &frame.event
            && name == "orrery.consent.resolved"
        {
            assert_eq!(
                value["by"], "user",
                "the pipe client's answer settled it: {value}"
            );
            break;
        }
    }
    wait_until("the file is written", || {
        dir.path().join("docs/notes.md").exists()
    });
}

/// A token the node did not issue is refused, on the pipe and over HTTP, and
/// the message says how to get one. The node's own token is accepted.
#[test]
fn node_token_refused_names_how_to_get_one() {
    let (dir, home) = (workspace(), home_with(""));
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);

    let bad = orrery(
        dir.path(),
        home.path(),
        &[
            "attach",
            "--token",
            "orrery1.forged.token",
            "--ui",
            "json",
            "-p",
            "hi",
        ],
    );
    assert_eq!(bad.status.code(), Some(2), "refused is a usage error");
    let said = String::from_utf8_lossy(&bad.stderr);
    assert!(
        said.contains("orrery node token"),
        "the refusal says how to get one: {said}"
    );

    let answer = try_post_as(
        &node.http,
        &serde_json::json!({ "t": "sessions.list" }),
        Some("orrery1.forged.token"),
    )
    .unwrap();
    assert!(answer.starts_with("HTTP/1.1 401"), "{answer}");
    assert!(answer.contains("orrery node token"), "{answer}");

    let issued = orrery(
        dir.path(),
        home.path(),
        &["node", "token", "--name", "phone"],
    );
    assert!(issued.status.success());
    let token = String::from_utf8_lossy(&issued.stdout).trim().to_owned();
    assert!(token.starts_with("orrery1."), "{token}");
    let answer = try_post_as(
        &node.http,
        &serde_json::json!({ "t": "sessions.list" }),
        Some(&token),
    )
    .unwrap();
    assert!(
        answer.starts_with("HTTP/1.1 200"),
        "the node's own token is good: {answer}"
    );
}

/// `machine/session` naming another machine goes through the relay, which
/// needs a sign-in: without one it is refused, naming `orrery login`;
/// nothing running is said with the command that starts one.
#[test]
fn attach_names_what_it_cannot_reach() {
    let (dir, home) = (workspace(), home_with(""));
    let remote = orrery(
        dir.path(),
        home.path(),
        &["attach", "some-other-box/abc", "--ui", "json"],
    );
    assert_eq!(remote.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&remote.stderr).contains("orrery login"),
        "{}",
        String::from_utf8_lossy(&remote.stderr)
    );

    let nothing = orrery(dir.path(), home.path(), &["attach", "--ui", "json"]);
    assert_eq!(nothing.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&nothing.stderr).contains("orrery node up"),
        "{}",
        String::from_utf8_lossy(&nothing.stderr)
    );
}

/// `node up` with its output captured (`$(orrery node up)`, `.output()`,
/// the install script): it returns once the node listens, and the node,
/// which holds none of the caller's pipe, keeps running; plain `down` with
/// nothing registered says nothing about login.
#[test]
fn node_up_returns_when_its_output_is_captured() {
    let (dir, home) = (workspace(), home_with(""));
    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.extend(["node".to_owned(), "up".to_owned()]);
    let started = Instant::now();
    let child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let Ok(up) = rx.recv_timeout(Duration::from_secs(45)) else {
        let _ = orrery(dir.path(), home.path(), &["node", "down"]);
        panic!("`node up` held its caller's pipe: still open after 45s");
    };
    let up = up.expect("node up ran");
    let took = started.elapsed();
    let said = String::from_utf8_lossy(&up.stderr).into_owned();
    let now = status(dir.path(), home.path());
    let down = orrery(dir.path(), home.path(), &["node", "down"]);
    assert!(up.status.success(), "{said}");
    assert!(
        String::from_utf8_lossy(&up.stdout).starts_with("pipe:orrery-node-"),
        "stdout names the pipe: {}",
        String::from_utf8_lossy(&up.stdout)
    );
    assert_eq!(
        now["running"], true,
        "still running after `up` returned: {now}"
    );
    assert!(took < Duration::from_secs(40), "took {took:?}");

    let down_said = String::from_utf8_lossy(&down.stderr);
    assert!(down.status.success(), "{down_said}");
    assert!(down_said.contains("node down"), "{down_said}");
    assert!(
        !down_said.contains("--uninstall"),
        "nothing registered, nothing to say: {down_said}"
    );
    assert_eq!(status(dir.path(), home.path())["running"], false);
}

/// `orrery` with output to files: a detached node inherits every handle it
/// can, and a pipe it holds would keep `.output()` waiting until it stops.
#[cfg(windows)]
fn orrery_to_files(dir: &Path, home: &Path, args: &[&str]) -> (bool, String) {
    let out = home.join("out.txt");
    let err = home.join("err.txt");
    let ok = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home)
        .arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&out).expect("out file"))
        .stderr(std::fs::File::create(&err).expect("err file"))
        .status()
        .expect("the orrery binary runs")
        .success();
    let said = std::fs::read_to_string(&out).unwrap_or_default()
        + &std::fs::read_to_string(&err).unwrap_or_default();
    (ok, said)
}

/// The real Windows logon task (`node up --install`): registered for this
/// user under a name of its home's own, it carries that home, this binary
/// and the workspace; run by hand after the node was killed it brings the
/// node back; `down --uninstall` removes it. Registers a real scheduled
/// task, so it is not run by default:
/// `cargo test -p orrery-cli --test node windows_logon_task -- --ignored`.
#[cfg(windows)]
#[test]
#[ignore = "registers a real scheduled task on this machine"]
fn windows_logon_task_brings_the_node_back() {
    struct Cleanup<'a>(&'a Path, &'a Path, String);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            let _ = Command::new("schtasks")
                .args(["/Delete", "/F", "/TN", &self.2])
                .output();
            let _ = orrery_to_files(self.0, self.1, &["node", "down"]);
        }
    }
    let schtasks = |args: &[&str]| {
        Command::new("schtasks")
            .args(args)
            .output()
            .expect("schtasks runs")
    };
    let (dir, home) = (workspace(), home_with(""));
    let (ok, said) = orrery_to_files(dir.path(), home.path(), &["node", "up", "--install"]);
    let first = status(dir.path(), home.path());
    let task = first["pipe"]
        .as_str()
        .and_then(|p| p.strip_prefix("pipe:"))
        .expect("a pipe name")
        .to_owned();
    let _cleanup = Cleanup(dir.path(), home.path(), task.clone());
    assert!(ok, "{said}");
    assert!(said.contains(&format!("scheduled task `{task}`")), "{said}");

    let xml = schtasks(&["/Query", "/TN", &task, "/XML"]);
    assert!(xml.status.success(), "the task is registered");
    let xml = String::from_utf8_lossy(&xml.stdout);
    let exe = env!("CARGO_BIN_EXE_orrery").replace('/', "\\");
    for part in [
        "<LogonTrigger>".to_owned(),
        format!("HOME={}", home.path().display()),
        exe,
        format!(
            "<WorkingDirectory>{}</WorkingDirectory>",
            dir.path().display()
        ),
        " node up".to_owned(),
    ] {
        assert!(xml.contains(&part), "{part} not in {xml}");
    }

    // A second `up --install` is the same node and the same task.
    let (ok, said) = orrery_to_files(dir.path(), home.path(), &["node", "up", "--install"]);
    assert!(ok && said.contains("already running"), "{said}");

    // Killed (by its pid), then the task run by hand, as a logon would.
    let pid = first["pid"].as_u64().expect("a pid").to_string();
    assert!(
        Command::new("taskkill")
            .args(["/F", "/PID", &pid])
            .output()
            .expect("taskkill runs")
            .status
            .success()
    );
    wait_until("the node is gone", || {
        status(dir.path(), home.path())["running"] == false
    });
    assert!(schtasks(&["/Run", "/TN", &task]).status.success());
    wait_until("the task brings the node back", || {
        let now = status(dir.path(), home.path());
        now["running"] == true && now["pid"] != first["pid"]
    });
    assert_eq!(
        status(dir.path(), home.path())["fingerprint"],
        first["fingerprint"],
        "the same home's node"
    );

    // `status` names the task; plain `down` stops the node, keeps the task
    // and says how to remove it.
    let (_, said) = orrery_to_files(dir.path(), home.path(), &["node", "status"]);
    assert!(
        said.contains(&format!("startup  at login: scheduled task `{task}`")),
        "{said}"
    );
    let (ok, said) = orrery_to_files(dir.path(), home.path(), &["node", "down"]);
    assert!(ok, "{said}");
    assert!(said.contains("node down"), "{said}");
    assert!(
        said.contains(&format!("scheduled task `{task}`"))
            && said.contains("orrery node down --uninstall"),
        "{said}"
    );
    assert!(
        schtasks(&["/Query", "/TN", &task]).status.success(),
        "plain `down` keeps the task"
    );

    let (ok, said) = orrery_to_files(dir.path(), home.path(), &["node", "down", "--uninstall"]);
    assert!(ok, "{said}");
    assert!(said.contains("no longer starts at login"), "{said}");
    assert!(
        !schtasks(&["/Query", "/TN", &task]).status.success(),
        "the task is gone"
    );
    assert_eq!(status(dir.path(), home.path())["running"], false);
}

/// Decision 0058 §5, through the real binary: two clients on one session,
/// one opens `/mcp add`; its form names it as the requester, the other's
/// answer is refused `not_requester` (naming who is choosing), and the
/// requester hanging up cancels the flow for everyone.
#[tokio::test(flavor = "multi_thread")]
async fn node_a_question_is_answered_only_by_the_client_that_asked() {
    let (dir, home) = (workspace(), home_with(""));
    let node = node(dir.path(), home.path(), &["text-turn.jsonl"]);
    let name = node.pipe.trim_start_matches("pipe:").to_owned();
    let declared = |client: &str| Hello {
        client: Some(client.into()),
        draws: Some(TO_RUN.iter().map(|s| (*s).to_owned()).collect()),
        ..Hello::default()
    };
    let asker = pipe::connect(&name, declared("tui-a")).await.expect("a");
    let mut other = pipe::connect(&name, declared("tui-b")).await.expect("b");
    let (a, b) = (
        asker.ack().conn.expect("a number"),
        other.ack().conn.expect("a number"),
    );
    assert_ne!(a, b, "each connection is its own");
    let session: orrery_proto::SessionId = asker.ack().session.as_deref().unwrap().parse().unwrap();
    // A client reads what it is sent: one that does not stalls its own pipe.
    let (mut frames, mut asker) = asker.into_split();
    let reading = tokio::spawn(async move { while frames.next_frame().await.is_some() {} });

    asker
        .send(&orrery_proto::Request::Command {
            id: orrery_proto::ReqId::new(),
            session,
            name: "mcp".into(),
            args: Some(serde_json::json!("add")),
        })
        .await
        .expect("command");
    let mut seen = String::new();
    let surface = loop {
        let frame = tokio::time::timeout(Duration::from_secs(30), other.next_frame())
            .await
            .unwrap_or_else(|_| panic!("the form in time: {seen}"))
            .expect("open");
        let value = serde_json::to_value(&frame).unwrap();
        if let Some(asked) = asked_by(&value) {
            assert_eq!(asked["requester"]["conn"], a.0, "{asked}");
            assert_eq!(asked["requester"]["client"], "tui-a", "{asked}");
            break asked["id"].as_str().expect("an id").to_owned();
        }
        seen.push_str(&value.to_string());
        seen.push('\n');
    };

    // Neither an answer nor Esc (a `turn.cancel` for "the live run") from the
    // other screen closes it: both are refused, naming who is choosing.
    for request in [
        orrery_proto::Request::Intent {
            id: orrery_proto::ReqId::new(),
            session,
            surface: surface.parse().unwrap(),
            value: serde_json::json!({ "name": "x", "command": "y" }),
        },
        orrery_proto::Request::TurnCancel {
            id: orrery_proto::ReqId::new(),
            session,
            turn: orrery_proto::TurnId::new(),
        },
    ] {
        other.send(&request).await.expect("send");
        let reply = loop {
            match tokio::time::timeout(Duration::from_secs(30), other.next_message())
                .await
                .expect("a reply in time")
                .expect("open")
            {
                orrery_transport::reply::Inbound::Reply(r) => break r,
                orrery_transport::reply::Inbound::Frame(_) => {}
            }
        };
        assert!(!reply.ok, "{reply:?}");
        assert_eq!(reply.code.as_deref(), Some("not_requester"), "{reply:?}");
        assert!(
            reply
                .error
                .as_deref()
                .is_some_and(|e| e.contains("tui-a is choosing")),
            "names who is choosing: {reply:?}"
        );
    }

    // The asker leaves: its flow is over for everyone.
    reading.abort();
    let _ = reading.await;
    drop(asker);
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(30), other.next_frame())
            .await
            .expect("the flow ends in time")
            .expect("open");
        if matches!(frame.event, orrery_agui::AguiEvent::RunFinished { .. }) {
            break;
        }
    }
    assert!(
        !std::fs::read_to_string(home.path().join(".orrery/config.toml"))
            .unwrap_or_default()
            .contains("[mcp_servers.x]"),
        "nothing was added"
    );
}

/// The object in a frame that carries a `requester`: a flow's question.
fn asked_by(value: &serde_json::Value) -> Option<&serde_json::Value> {
    match value {
        serde_json::Value::Object(o) if o.contains_key("requester") && o.contains_key("id") => {
            Some(value)
        }
        serde_json::Value::Object(o) => o.values().find_map(asked_by),
        serde_json::Value::Array(a) => a.iter().find_map(asked_by),
        _ => None,
    }
}
