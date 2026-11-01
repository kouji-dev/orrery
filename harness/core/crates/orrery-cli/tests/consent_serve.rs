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
    serve_with(dir, home, &[])
}

fn serve_with(dir: &std::path::Path, home: &std::path::Path, env: &[(&str, &str)]) -> Served {
    let mut args = base(dir, &["tool-call-write-docs.jsonl", "text-turn.jsonl"]);
    args.push("serve".to_owned());
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(&args)
        .envs(env.iter().copied())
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
        .env("ORRERY_SHIPPED_DIR", common::shipped())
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
    post_control_as(http, body, None)
}

/// `POST /control` as the `GET /events` subscription numbered `conn`
/// (`x-orrery-conn`, decision 0058), or as nobody.
fn post_control_as(http: &str, body: &serde_json::Value, conn: Option<&str>) -> String {
    let host = http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap();
    let body = body.to_string();
    let mut socket = std::net::TcpStream::connect(host).expect("HTTP answers");
    let named = conn.map_or_else(String::new, |c| format!("x-orrery-conn: {c}\r\n"));
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\n{named}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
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

/// The number `GET /events` gave the subscription (`x-orrery-conn`).
fn conn_of(seen: &str) -> String {
    seen.lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("x-orrery-conn:")
                .map(|n| n.trim().to_owned())
        })
        .expect("GET /events names its connection")
}

/// Answer as the subscription `seen` is the stream of: the client that
/// declared it draws consent (decision 0058 §4).
fn answer(served: &Served, seen: &str, prompt: &str, kind: &str) -> String {
    answer_as(served, Some(&conn_of(seen)), prompt, kind)
}

fn answer_as(served: &Served, conn: Option<&str>, prompt: &str, kind: &str) -> String {
    post_control_as(
        &served.http,
        &serde_json::json!({
            "t": "consent.answer",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": served.session,
            "prompt": prompt,
            "answer": kind,
        }),
        conn,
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

    let reply = answer(&served, &text, &prompt_id(&text), "allow-once");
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
    answer(&served, &text, &prompt_id(&text), "deny");
    wait_for("run end", &seen, "RUN_FINISHED");
    assert!(!dir.path().join("docs/notes.md").exists());
    drop(watcher);
}

/// Decision 0058 §4: a `consent.answer` from a sender that does not draw
/// consent (here, a `POST /control` naming no subscription) is refused with
/// `consent_not_granted`, naming both requirements; the prompt stays open and
/// the client that may answer still can.
#[test]
fn an_answer_from_a_client_without_the_grant_is_refused_and_the_prompt_stays() {
    let (dir, home) = (workspace(), home_with(RULES));
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let served = serve(dir.path(), home.path());
    let (watcher, seen) = watch_declared(&served.http, "acme", &draws_with(&["consent"]));
    std::thread::sleep(Duration::from_millis(500));

    submit(&served);
    let text = wait_for("consent request", &seen, "orrery.consent.request");
    let prompt = prompt_id(&text);
    let refused = answer_as(&served, None, &prompt, "allow-once");
    assert!(refused.starts_with("HTTP/1.1 403"), "{refused}");
    assert!(
        refused
            .to_ascii_lowercase()
            .contains("x-orrery-code: consent_not_granted"),
        "{refused}"
    );
    assert!(
        refused.contains("`consent` element") && refused.contains("`consent` grant"),
        "names both requirements: {refused}"
    );
    assert!(
        !seen.lock().unwrap().contains("orrery.consent.resolved"),
        "the prompt stays open"
    );
    let reply = answer(&served, &text, &prompt, "allow-once");
    assert!(
        reply.contains("true"),
        "the client with the grant answers: {reply}"
    );
    wait_for("run end", &seen, "RUN_FINISHED");
    drop(watcher);
}

/// A container session's consent (decision 0058 §3, G36): the node's bridge
/// presents the secret and forwards each client's sender; the `serve` inside
/// checks that sender, so a client without the grant is refused through the
/// bridge exactly as when attached, and one with it answers.
#[test]
fn through_the_bridge_the_forwarded_sender_is_who_answers_consent() {
    const SECRET: &str = "bridge-s3cret";
    let (dir, home) = (workspace(), home_with(RULES));
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let served = serve_with(
        dir.path(),
        home.path(),
        &[(orrery_transport::node::BRIDGE_ENV, SECRET)],
    );
    let host = served
        .http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    // A container's serve takes nobody but its node's bridge (G80).
    let refused = post_control(&served.http, &serde_json::json!({ "t": "sessions.list" }));
    assert!(refused.starts_with("HTTP/1.1 403"), "{refused}");

    let rt = tokio::runtime::Runtime::new().unwrap();
    let draws: Vec<String> = draws_with(&["consent"])
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let (mut frames, bridge) = rt.block_on(async {
        orrery_transport::listener::ws::connect(
            &format!("ws://{host}{}", orrery_transport::listener::ws::PATH),
            orrery_transport::frame::Hello {
                session: Some(served.session.clone()),
                client: Some("orrery-node".to_owned()),
                draws: Some(draws.clone()),
                bridge: Some(SECRET.to_owned()),
                ..orrery_transport::frame::Hello::default()
            },
            None,
        )
        .await
        .expect("the bridge connects")
        .into_split()
    });
    // What the bridge sees, one event per line, as the HTTP watcher read it.
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&seen);
    rt.spawn(async move {
        while let Some(f) = frames.next_frame().await {
            let line = serde_json::to_string(&f.event).unwrap_or_default();
            let mut s = sink.lock().unwrap();
            s.push_str(&line);
            s.push('\n');
        }
    });
    let phone = orrery_proto::Sender {
        conn: orrery_proto::ConnId(4242),
        client: Some("phone".to_owned()),
        draws: draws.clone(),
        grants: vec![],
        user: None,
        account: None,
    };
    let ade = orrery_proto::Sender {
        client: Some("ade".to_owned()),
        grants: vec!["draw".to_owned(), "consent".to_owned()],
        ..phone.clone()
    };
    let submit: orrery_proto::Request = serde_json::from_value(serde_json::json!({
        "t": "turn.submit",
        "id": orrery_proto::ReqId::new().to_string(),
        "session": served.session,
        "input": { "text": "write it" },
    }))
    .unwrap();
    rt.block_on(bridge.request_from(&submit, &ade))
        .expect("the turn starts");
    let text = wait_for("consent request", &seen, "orrery.consent.request");
    let prompt = prompt_id(&text);

    let answer: orrery_proto::Request = serde_json::from_value(serde_json::json!({
        "t": "consent.answer",
        "id": orrery_proto::ReqId::new().to_string(),
        "session": served.session,
        "prompt": prompt,
        "answer": "allow-once",
    }))
    .unwrap();
    let refused = rt
        .block_on(bridge.request_from(&answer, &phone))
        .expect_err("a forwarded sender without the grant is refused");
    assert!(
        format!("{refused:?}").contains("consent_not_granted"),
        "{refused:?}"
    );
    assert!(
        !seen.lock().unwrap().contains("orrery.consent.resolved"),
        "the prompt stays open"
    );
    let ok = rt
        .block_on(bridge.request_from(&answer, &ade))
        .expect("a forwarded sender with the grant answers");
    assert_eq!(ok["accepted"], true, "{ok}");
    wait_for("run end", &seen, "RUN_FINISHED");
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
