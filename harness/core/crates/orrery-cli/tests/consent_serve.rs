//! Plan 37, `serve` + `attach` · the prompt reaches the attached client and
//! the answer comes back over the control wire; with nobody attached the ask
//! is denied at once. Fixture provider only.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{base, home_with, workspace};

struct Served {
    child: Child,
    http: String,
    session: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const RULES: &str = "[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\nask = [\"write(./docs/**)\"]\n";

fn serve(dir: &std::path::Path, home: &std::path::Path) -> Served {
    let mut args = base(dir, &["tool-call-write-docs.jsonl", "text-turn.jsonl"]);
    args.push("serve".to_owned());
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(&args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let (mut pipe, mut http) = (String::new(), String::new());
    out.read_line(&mut pipe).unwrap();
    out.read_line(&mut http).unwrap();
    let mut session = String::new();
    let mut line = String::new();
    while {
        line.clear();
        err.read_line(&mut line).unwrap() > 0
    } {
        if let Some(id) = line.trim().strip_prefix("orrery: session ") {
            session = id.to_owned();
            break;
        }
    }
    assert!(!session.is_empty(), "serve names the session");
    // Keep draining stderr so the kernel never blocks on a full pipe.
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

/// A watcher whose stdout is collected as it arrives.
fn watch(dir: &std::path::Path, http: &str, home: &std::path::Path) -> (Child, Arc<Mutex<String>>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args([
            "--workspace",
            &dir.display().to_string(),
            "attach",
            http,
            "--ui",
            "json",
            "--since",
            "0",
        ])
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("attach runs");
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&seen);
    let out = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let mut s = sink.lock().unwrap();
            s.push_str(&line);
            s.push('\n');
        }
    });
    (child, seen)
}

/// A raw HTTP client that **declares what it draws** in its attach (plan 36 gap
/// 3, decision 0041 §2): `GET /events?client=..&draws=..`, read as it arrives.
fn watch_declared(
    http: &str,
    name: &str,
    draws: &[&str],
) -> (std::net::TcpStream, Arc<Mutex<String>>) {
    let host = http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap();
    let mut socket = std::net::TcpStream::connect(host).expect("HTTP answers");
    write!(
        socket,
        "GET /events?since=0&client={name}&draws={} HTTP/1.0\r\nHost: {host}\r\n\r\n",
        draws.join(",")
    )
    .unwrap();
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&seen);
    let read = socket.try_clone().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(read).lines().map_while(Result::ok) {
            let mut s = sink.lock().unwrap();
            s.push_str(&line);
            s.push('\n');
        }
    });
    (socket, seen)
}

/// Every Tier 1 element is required (plan 36 scope change, 2026-09-30).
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

fn draws_with(extra: &[&'static str]) -> Vec<&'static str> {
    TO_RUN.iter().chain(extra.iter()).copied().collect()
}

fn post_control(http: &str, body: &serde_json::Value) -> String {
    let host = http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap();
    let body = body.to_string();
    let mut socket = std::net::TcpStream::connect(host).expect("HTTP answers");
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).unwrap();
    answer
}

fn wait_for(what: &str, seen: &Arc<Mutex<String>>, needle: &str) -> String {
    let started = Instant::now();
    loop {
        let text = seen.lock().unwrap().clone();
        if text.contains(needle) {
            return text;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "no {what} in: {text}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn submit(served: &Served) {
    post_control(
        &served.http,
        &serde_json::json!({
            "t": "turn.submit",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": served.session,
            "input": { "text": "write it" },
        }),
    );
}

fn answer(served: &Served, prompt: &str, kind: &str) -> String {
    post_control(
        &served.http,
        &serde_json::json!({
            "t": "consent.answer",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": served.session,
            "prompt": prompt,
            "answer": kind,
        }),
    )
}

fn prompt_id(seen: &str) -> String {
    let line = seen
        .lines()
        .find(|l| l.contains("orrery.consent.request"))
        .expect("a request frame");
    let line = line.trim().strip_prefix("data:").unwrap_or(line).trim();
    let v: serde_json::Value = serde_json::from_str(line).unwrap();
    v["value"]["prompt"]["id"]
        .as_str()
        .expect("a prompt id")
        .to_owned()
}

#[test]
fn the_prompt_reaches_the_attached_client_and_the_answer_settles_it() {
    let (dir, home) = (workspace(), home_with(RULES));
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let served = serve(dir.path(), home.path());
    let (watcher, seen) = watch_declared(&served.http, "acme", &draws_with(&["consent"]));
    std::thread::sleep(Duration::from_millis(500));

    submit(&served);
    let text = wait_for("consent request", &seen, "orrery.consent.request");
    assert!(
        text.contains("write(./docs/**)"),
        "the prompt names the rule: {text}"
    );
    assert!(
        text.contains("deadline_ms"),
        "and carries its deadline: {text}"
    );
    assert!(
        !dir.path().join("docs/notes.md").exists(),
        "the write waits"
    );

    let reply = answer(&served, &prompt_id(&text), "allow-once");
    assert!(reply.contains("true"), "the answer was accepted: {reply}");
    let text = wait_for("run end", &seen, "RUN_FINISHED");
    assert!(
        dir.path().join("docs/notes.md").exists(),
        "allow once wrote the file"
    );
    assert!(
        text.contains("orrery.consent.resolved"),
        "every client is told it settled: {text}"
    );
    drop(watcher);
}

#[test]
fn deny_leaves_the_file_unwritten_and_the_run_finishes() {
    let (dir, home) = (workspace(), home_with(RULES));
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let served = serve(dir.path(), home.path());
    let (watcher, seen) = watch_declared(&served.http, "acme", &draws_with(&["consent"]));
    std::thread::sleep(Duration::from_millis(500));

    submit(&served);
    let text = wait_for("consent request", &seen, "orrery.consent.request");
    answer(&served, &prompt_id(&text), "deny");
    wait_for("run end", &seen, "RUN_FINISHED");
    assert!(!dir.path().join("docs/notes.md").exists());
    drop(watcher);
}

/// Found in the real-app run: `turn.cancel` while the prompt was open left
/// the bar up on every client until the deadline. The cancel settles it as
/// denied by `cancelled`, announced live, and the file stays unwritten.
#[test]
fn a_cancel_while_asking_settles_the_prompt_on_every_client() {
    let (dir, home) = (workspace(), home_with(RULES));
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let served = serve(dir.path(), home.path());
    let (watcher, seen) = watch_declared(&served.http, "acme", &draws_with(&["consent"]));
    std::thread::sleep(Duration::from_millis(500));

    let sent = post_control(
        &served.http,
        &serde_json::json!({
            "t": "turn.submit",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": served.session,
            "input": { "text": "write it" },
        }),
    );
    let turn = sent
        .split("\"turn\":\"")
        .nth(1)
        .and_then(|t| t.split('"').next())
        .expect("the run's id")
        .to_owned();
    wait_for("consent request", &seen, "orrery.consent.request");
    let reply = post_control(
        &served.http,
        &serde_json::json!({
            "t": "turn.cancel",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": served.session,
            "turn": turn,
        }),
    );
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    let text = wait_for("settled frame", &seen, "orrery.consent.resolved");
    let resolved = text
        .lines()
        .find(|l| l.contains("orrery.consent.resolved"))
        .unwrap();
    assert!(
        resolved.contains("\"by\":\"cancelled\"") && resolved.contains("\"answer\":\"deny\""),
        "settled as denied by the cancel: {resolved}"
    );
    wait_for("run end", &seen, "RUN_FINISHED");
    assert!(
        !dir.path().join("docs/notes.md").exists(),
        "the write never ran"
    );
    drop(watcher);
}

#[test]
fn with_nobody_attached_the_ask_is_denied_at_once() {
    let (dir, home) = (workspace(), home_with(RULES));
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let served = serve(dir.path(), home.path());
    submit(&served);
    std::thread::sleep(Duration::from_secs(3));
    assert!(!dir.path().join("docs/notes.md").exists());

    // A late client replays what happened: denied, naming why, long before
    // the 60 s deadline.
    let (mut watcher, seen) = watch(dir.path(), &served.http, home.path());
    let text = wait_for("the denial", &seen, "no attached client can answer consent");
    assert!(
        !text.contains("orrery.consent.request"),
        "nobody was asked: {text}"
    );
    let _ = watcher.kill();
}

/// Plan 36 gap 3: an HTTP client has no manifest. One that declares no draws at
/// attach counts as not able to answer: the ask is denied at once, naming why.
#[test]
fn a_client_that_declared_nothing_cannot_answer() {
    let (dir, home) = (workspace(), home_with(RULES));
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let served = serve(dir.path(), home.path());
    let (mut watcher, seen) = watch(dir.path(), &served.http, home.path());
    std::thread::sleep(Duration::from_millis(500));

    submit(&served);
    let text = wait_for("the denial", &seen, "no attached client can answer consent");
    assert!(
        text.contains("declared what it draws") || text.contains("declared no"),
        "{text}"
    );
    assert!(
        !text.contains("orrery.consent.request"),
        "nobody was asked: {text}"
    );
    assert!(!dir.path().join("docs/notes.md").exists());
    let _ = watcher.kill();
}

/// A client missing a required element (consent included) is refused at attach,
/// as a spawned client is, naming it and telling its author to implement it.
#[test]
fn a_client_missing_a_required_element_is_refused_at_attach() {
    let (dir, home) = (workspace(), home_with(RULES));
    let served = serve(dir.path(), home.path());
    let no_consent: Vec<&str> = TO_RUN.iter().copied().filter(|d| *d != "consent").collect();
    let (_socket, seen) = watch_declared(&served.http, "acme", &no_consent);
    let text = wait_for("the refusal", &seen, "implement");
    assert!(text.contains("403"), "{text}");
    assert!(text.contains("consent"), "names the element: {text}");
}
