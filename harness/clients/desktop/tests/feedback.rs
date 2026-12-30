//! Send feedback (decision 0170): the host's call against a local fake HTTP server (never the real service), then
//! the dialog pressed and typed through over the fake host (`common`).

mod common;

#[allow(dead_code)]
#[path = "../src/feedback.rs"]
mod host;

use std::{
    io::{Read as _, Write as _},
    net::TcpListener,
    sync::mpsc,
    time::Duration,
};

use common::*;
use serde_json::{Value, json};

// ── The host's call ─────────────────────────────────────────────────────────────────────────────────────────────

/// One request on 127.0.0.1, answered `status` and `body`; the JSON it was sent comes back on the channel.
fn serve_once(status: u16, body: &'static str) -> (String, mpsc::Receiver<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/submit", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
            head.push(byte[0]);
        }
        let text = String::from_utf8_lossy(&head).to_lowercase();
        let length = text
            .lines()
            .find_map(|l| l.strip_prefix("content-length:"))
            .and_then(|n| n.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let mut sent = vec![0u8; length];
        let _ = stream.read_exact(&mut sent);
        let _ = tx.send(serde_json::from_slice(&sent).unwrap_or(Value::Null));
        let _ = write!(
            stream,
            "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    });
    (url, rx)
}

fn note() -> host::Note {
    host::Note::new(
        "Bug report",
        "A tab is lost after a restart.",
        Some("me@example.test"),
    )
    .unwrap()
}

const KEY: &str = "test-access-key-0123";

fn post_with(url: &str, key: &str, n: &host::Note) -> Result<(), host::Refused> {
    let rt = tokio::runtime::Runtime::new().unwrap();
    host::send(rt.handle(), url, &host::form(n, key, "0.30.0", "Windows"))
}

fn post(url: &str, n: &host::Note) -> Result<(), host::Refused> {
    post_with(url, KEY, n)
}

/// Refused, with the key in neither the reason nor the fix.
fn refusal(status: u16, body: &'static str) -> host::Refused {
    let (url, _sent) = serve_once(status, body);
    let r = post(&url, &note()).unwrap_err();
    assert!(
        !r.why.contains(KEY) && !r.fix.contains(KEY) && !r.offline,
        "{r:?}"
    );
    r
}

/// The error report (decision 0182): the errors and Orrery's own warnings wait in a file and go as one post, the
/// same line once with its count, secrets masked, INFO never; sent, the file is empty; refused, they wait for the
/// next one; and a report goes after 30 minutes, or sooner once 16 KB wait.
/// The kept error log is one per process: the report spec reads it alone, every other spec may write to it.
static LOG: std::sync::RwLock<()> = std::sync::RwLock::new(());

#[test]
fn the_error_report_posts_what_waits_and_keeps_it_until_it_was_sent() {
    let _log = LOG
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    use orrery_app::log;
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = std::env::temp_dir().join(format!("orrery-desktop-report-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("desktop.report");
    log::keep_errors(Some(file.clone()));
    log::write("ERROR", "panic", "report-test: index out of bounds");
    log::write(
        "WARN",
        "node",
        "report-test: the service did not answer token=abc123",
    );
    log::write(
        "WARN",
        "node",
        "report-test: the service did not answer token=abc123",
    );
    log::write("INFO", "app", "report-test: started");
    assert!(
        log::errors_waiting() > 0 && file.is_file(),
        "they wait on disk: a crash does not lose them"
    );

    // Refused: nothing is lost, the lines wait (with why it did not go).
    let (url, _sent) = serve_once(500, "{}");
    assert!(
        host::report(rt.handle(), &url, KEY, "0.30.16", "macOS")
            .unwrap()
            .is_err()
    );

    let (url, sent) = serve_once(200, r#"{"success":true}"#);
    host::report(rt.handle(), &url, KEY, "0.30.16", "macOS")
        .expect("lines wait")
        .unwrap();
    let form = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    let message = form["message"].as_str().unwrap();
    assert!(
        message.contains("panic: report-test: index out of bounds\n"),
        "{message}"
    );
    assert!(
        message.contains("node: report-test: the service did not answer token=*** (x2)"),
        "{message}"
    );
    assert!(
        message.contains("feedback: the error report was not sent"),
        "{message}"
    );
    assert!(
        !message.contains("abc123") && !message.contains("started"),
        "{message}"
    );
    assert_eq!(form["access_key"], KEY);
    assert_eq!(form["kind"], "Error report");
    assert_eq!(
        (form["version"].as_str(), form["system"].as_str()),
        (Some("0.30.16"), Some("macOS"))
    );
    assert!(
        form["subject"]
            .as_str()
            .unwrap()
            .starts_with("Orrery errors: 4 "),
        "{form}"
    );
    assert!(
        form.get("email").is_none() && form.get("replyto").is_none(),
        "nothing about the person: {form}"
    );

    // Sent: nothing waits, so the next look posts nothing (no server is even asked).
    assert_eq!(log::errors_waiting(), 0);
    assert!(
        host::report(
            rt.handle(),
            "http://127.0.0.1:9/submit",
            KEY,
            "0.30.16",
            "macOS"
        )
        .is_none()
    );

    // A report carries REPORT_MAX at most: the rest is counted.
    let long: Vec<(String, u32)> = (0..40)
        .map(|i| (format!("host: {i} {}", "x".repeat(2000)), 1))
        .collect();
    let big = host::report_form(&long, 0, KEY, "0.30.16", "macOS");
    let text = big["message"].as_str().unwrap();
    assert!(
        text.len() <= host::REPORT_MAX + 64 && text.contains("more that did not fit"),
        "{}",
        text.len()
    );

    // When: after 30 minutes, or with 16 KB waiting once the last report is 10 minutes old; never for nothing.
    let min = |m: u64| Duration::from_secs(m * 60);
    assert!(!host::due(0, min(600)));
    assert!(!host::due(100, min(29)) && host::due(100, min(30)));
    assert!(host::due(host::REPORT_SIZE, min(10)) && !host::due(host::REPORT_SIZE, min(9)));

    // Off: nothing is kept.
    log::keep_errors(None);
    log::write("ERROR", "host", "report-test: off");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whether a text on screen holds `part` (`shows` wants the whole text).
fn says(app: &nsh_testing::Headless, part: &str) -> bool {
    app.screen().texts().iter().any(|t| t.contains(part))
}

#[test]
fn a_200_is_sent_with_exactly_the_listed_fields() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (url, sent) = serve_once(
        200,
        r#"{"success":true,"body":{"data":{},"message":"Email sent successfully!"}}"#,
    );
    post(&url, &note()).unwrap();
    let body = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut keys: Vec<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "access_key",
            "email",
            "from_name",
            "kind",
            "message",
            "replyto",
            "subject",
            "system",
            "version"
        ]
    );
    assert_eq!(body["access_key"], KEY);
    assert_eq!(body["subject"], "[Orrery] Bug report");
    assert_eq!(body["from_name"], "Orrery feedback");
    assert_eq!(body["kind"], "Bug report");
    assert_eq!(body["message"], "A tab is lost after a restart.");
    assert_eq!(body["email"], "me@example.test");
    assert_eq!(body["replyto"], "me@example.test");
    assert_eq!(
        (body["version"].as_str(), body["system"].as_str()),
        (Some("0.30.0"), Some("Windows"))
    );
}

#[test]
fn without_an_email_no_reply_to_is_sent() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (url, sent) = serve_once(200, r#"{"success":true}"#);
    post(
        &url,
        &host::Note {
            email: None,
            ..note()
        },
    )
    .unwrap();
    let body = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        body.get("email").is_none() && body.get("replyto").is_none(),
        "{body}"
    );
}

#[test]
fn an_own_endpoint_without_a_key_gets_no_access_key() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (url, sent) = serve_once(200, r#"{"success":true}"#);
    post_with(&url, "", &note()).unwrap();
    let body = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(body.get("access_key").is_none(), "{body}");
}

#[test]
fn the_default_service_without_a_key_is_off() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    use orrery_config::ade::Feedback;
    assert_eq!(
        Feedback::default().target(),
        (!Feedback::DEFAULT_KEY.is_empty())
            .then_some((Feedback::DEFAULT_URL, Feedback::DEFAULT_KEY))
    );
    let off = Feedback {
        key: Some("  ".into()),
        ..Feedback::default()
    };
    assert_eq!(off.target(), None);
    let on = Feedback {
        key: Some("k".into()),
        ..Feedback::default()
    };
    assert_eq!(on.target(), Some((Feedback::DEFAULT_URL, "k")));
}

#[test]
fn each_refusal_says_why_and_what_to_do_without_the_key() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Web3Forms's 400: `body.message`.
    let r = refusal(
        400,
        r#"{"success":false,"body":{"data":{},"message":"Invalid email"}}"#,
    );
    assert!(
        r.why.contains("400") && r.why.contains("Invalid email") && r.fix.contains("mail app"),
        "{r:?}"
    );
    // Its 500: `error`.
    let r = refusal(500, r#"{"statusCode":500,"error":"Server broke"}"#);
    assert!(
        r.why.contains("500") && r.why.contains("Server broke"),
        "{r:?}"
    );
    let r = refusal(502, "oops");
    assert!(r.why.contains("502") && r.fix.contains("mail app"), "{r:?}");
    // Its 429.
    let r = refusal(
        429,
        r#"{"success":false,"message":"Too may requests. Please try later!"}"#,
    );
    assert!(
        r.why.contains("too many messages right now") && r.fix.contains("Try again"),
        "{r:?}"
    );
    // A 401 or 403: this app refused.
    for status in [401, 403] {
        let r = refusal(status, r#"{"success":false,"message":"Pro plan needed"}"#);
        assert!(
            r.why.contains("refused this app") && r.why.contains("desktop app"),
            "{r:?}"
        );
        assert_eq!(r.fix, "Copy the message and send it from your mail app.");
    }
    // `success: false` on a 200, the reason in `message` or `body.message`.
    let r = refusal(200, r#"{"success":false,"message":"Access key is wrong"}"#);
    assert!(
        r.why.contains("refused it") && r.why.contains("Access key is wrong"),
        "{r:?}"
    );
    let r = refusal(
        200,
        r#"{"success":false,"body":{"message":"Spam detected"}}"#,
    );
    assert!(r.why.contains("Spam detected"), "{r:?}");
}

#[test]
fn no_listener_says_offline() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Port 1: nothing listens there. A port asked from the system and freed is taken by a test running beside this one.
    let r = post("http://127.0.0.1:1/submit", &note()).unwrap_err();
    assert!(r.offline && r.why.contains("offline"), "{r:?}");
}

#[test]
fn a_note_that_does_not_hold_is_refused_before_any_request() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let bad = |kind: &str, message: &str, email: Option<&str>| {
        host::Note::new(kind, message, email).unwrap_err()
    };
    let ok = "A tab is lost.";
    assert!(bad("", ok, None).fix.contains("Bug report"));
    let unknown = bad("Bug report\u{1b}[2J and a made-up kind", ok, None);
    assert!(
        !unknown.why.contains("made-up"),
        "the caller's text is not echoed: {unknown:?}"
    );
    assert!(bad("Other", "  ", None).why.contains("empty"));
    assert!(
        bad("Other", &"x".repeat(host::MAX_MESSAGE + 1), None)
            .why
            .contains("5000")
    );
    assert!(
        bad("Other", ok, Some("not an address"))
            .fix
            .contains("name@example.com")
    );
    // Trimmed, counted in characters (not bytes); an empty email is none.
    let long = host::Note::new(
        "Other",
        &format!("  {}  ", "é".repeat(host::MAX_MESSAGE)),
        Some("  "),
    )
    .unwrap();
    assert_eq!(
        (long.message.as_str().chars().count(), long.email),
        (host::MAX_MESSAGE, None)
    );
}

// ── The action an agent runs (`orrery command run orrery.feedback`) ─────────────────────────────────────────────

/// Records each post; never reaches the network.
#[derive(Default)]
struct FakePost(std::sync::Mutex<Vec<(String, Value)>>);

impl host::Post for FakePost {
    fn post(&self, url: &str, form: &Value) -> Result<(), host::Refused> {
        self.0.lock().unwrap().push((url.to_owned(), form.clone()));
        Ok(())
    }
}

impl FakePost {
    fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

/// Answers every ask with `allow`, and keeps what it was asked.
struct FakeAsk {
    allow: bool,
    asked: std::sync::Mutex<Vec<host::Note>>,
}

impl FakeAsk {
    fn new(allow: bool) -> Self {
        Self {
            allow,
            asked: std::sync::Mutex::default(),
        }
    }
}

impl host::Ask for FakeAsk {
    fn ask(&self, note: &host::Note) -> Result<bool, host::Refused> {
        self.asked.lock().unwrap().push(note.clone());
        Ok(self.allow)
    }
}

const TARGET: Option<(&str, &str)> = Some(("http://127.0.0.1:9/submit", KEY));

fn input(kind: &str, message: &str) -> Value {
    json!({ "kind": kind, "message": message })
}

#[test]
fn the_action_checks_as_the_dialog_does_and_asks_nobody_about_a_bad_note() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (gate, ask, post) = (
        host::Gate::default(),
        FakeAsk::new(true),
        FakePost::default(),
    );
    let act = |i: Value| host::act(&i, TARGET, &gate, &ask, &post);
    assert!(
        act(input("Nope", "hi"))
            .unwrap_err()
            .fix
            .contains("Bug report")
    );
    assert!(
        act(input("Other", "   "))
            .unwrap_err()
            .why
            .contains("empty")
    );
    assert!(
        act(input("Other", &"x".repeat(host::MAX_MESSAGE + 1)))
            .unwrap_err()
            .why
            .contains("5000")
    );
    assert!(act(json!({})).is_err());
    assert!(
        ask.asked.lock().unwrap().is_empty() && post.count() == 0,
        "nobody asked, nothing posted"
    );
}

#[test]
fn the_action_refuses_with_the_key_when_sending_is_off() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (gate, ask, post) = (
        host::Gate::default(),
        FakeAsk::new(true),
        FakePost::default(),
    );
    let r = host::act(&input("Other", "hi"), None, &gate, &ask, &post).unwrap_err();
    assert!(
        r.why.contains("[feedback] url")
            && r.fix.contains("[feedback] url")
            && r.fix.contains("key"),
        "{r:?}"
    );
    assert!(ask.asked.lock().unwrap().is_empty() && post.count() == 0);
}

#[test]
fn a_no_sends_nothing_and_a_yes_sends_once_with_the_listed_fields() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (gate, post) = (host::Gate::default(), FakePost::default());
    let no = FakeAsk::new(false);
    let r = host::act(&input("Bug report", "It froze."), TARGET, &gate, &no, &post).unwrap_err();
    assert!(r.why.contains("said no"), "{r:?}");
    assert_eq!(post.count(), 0, "denied: nothing sent");
    let yes = FakeAsk::new(true);
    host::act(
        &input("Bug report", "  It froze.  "),
        TARGET,
        &gate,
        &yes,
        &post,
    )
    .unwrap();
    assert_eq!(
        yes.asked.lock().unwrap()[0].message.as_str(),
        "It froze.",
        "asked about exactly what is sent"
    );
    let sent = post.0.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    let (url, form) = &sent[0];
    assert_eq!(url, "http://127.0.0.1:9/submit");
    assert_eq!(
        (form["kind"].as_str(), form["message"].as_str()),
        (Some("Bug report"), Some("It froze."))
    );
    assert!(
        form.get("email").is_none(),
        "an agent sends no email: {form}"
    );
}

/// Blocks in its ask until told to answer.
struct SlowAsk(std::sync::Mutex<mpsc::Receiver<bool>>);

impl host::Ask for SlowAsk {
    fn ask(&self, _: &host::Note) -> Result<bool, host::Refused> {
        Ok(self.0.lock().unwrap().recv().unwrap_or(false))
    }
}

#[test]
fn a_second_ask_while_one_waits_is_refused_and_nothing_queues() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let gate = std::sync::Arc::new(host::Gate::default());
    let post = std::sync::Arc::new(FakePost::default());
    let (tx, rx) = mpsc::channel();
    let slow = std::sync::Arc::new(SlowAsk(std::sync::Mutex::new(rx)));
    let first = {
        let (gate, post, slow) = (gate.clone(), post.clone(), slow.clone());
        std::thread::spawn(move || {
            host::act(&input("Other", "first"), TARGET, &gate, &*slow, &*post)
        })
    };
    // The first holds the gate once it asks.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while gate.enter().is_ok() {
        assert!(
            std::time::Instant::now() < deadline,
            "the first never asked"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let r = host::act(
        &input("Other", "second"),
        TARGET,
        &gate,
        &FakeAsk::new(true),
        &*post,
    )
    .unwrap_err();
    assert!(r.why.contains("waiting"), "{r:?}");
    tx.send(true).unwrap();
    first.join().unwrap().unwrap();
    assert_eq!(post.count(), 1, "only the first was sent");
    assert!(gate.enter().is_ok(), "let go once it ended");
}

#[test]
fn the_window_asks_only_once_ready_and_its_answer_or_the_time_decides() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let note = host::Note::new("Other", "hi", None).unwrap();
    let ask = std::sync::Arc::new(host::ShellAsk::new(
        orrery_app::log::Shell::default(),
        Duration::from_millis(300),
    ));
    // No window has said it can ask: refused at once, with what to do.
    let started = std::time::Instant::now();
    let r = host::Ask::ask(&*ask, &note).unwrap_err();
    assert!(
        r.fix.contains("Send feedback") && started.elapsed() < Duration::from_millis(200),
        "{r:?}"
    );
    ask.ready();
    // Answered: the ask (id 1) gets it; a wrong id or a second answer does nothing.
    let waiting = {
        let (ask, note) = (ask.clone(), note.clone());
        std::thread::spawn(move || host::Ask::ask(&*ask, &note))
    };
    std::thread::sleep(Duration::from_millis(50));
    assert!(!ask.answered(99, true));
    assert!(ask.answered(1, false));
    assert!(!ask.answered(1, true), "answered once");
    assert_eq!(waiting.join().unwrap(), Ok(false));
    // Nobody answers: refused after the wait, and nothing is kept for a late answer.
    let r = host::Ask::ask(&*ask, &note).unwrap_err();
    assert!(r.why.contains("Nobody answered"), "{r:?}");
    assert!(!ask.answered(2, true), "too late");
}

#[test]
fn the_ask_writes_out_every_character_that_would_not_show() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let shown = host::shown("line one\nline\ttwo \u{1b}[2J\u{202E}evil\u{200B}\r");
    assert_eq!(
        shown,
        "line one\nline\ttwo \\u{1b}[2J\\u{202e}evil\\u{200b}\\u{d}"
    );
    assert_eq!(
        host::shown("Plain text, é and 日本."),
        "Plain text, é and 日本."
    );
}

/// The app lists the action for `orrery command list` and routes a run to it, ahead of any extension's of that id.
#[test]
fn the_app_lists_the_action_and_a_run_asks_then_sends_once() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    use orrery_app::host::Core;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    // A trusted workspace whose `[feedback]` names a local url over the person's own config.
    let ws = std::env::temp_dir().join(format!("orrery-feedback-action-{}", std::process::id()));
    std::fs::create_dir_all(ws.join(".orrery")).unwrap();
    std::fs::write(
        ws.join(".orrery/config-ade.toml"),
        "[feedback]\nurl = \"https://feedback.invalid/submit\"\nkey = \"k\"\n",
    )
    .unwrap();
    orrery_config::ade::trust_in_process(&ws);
    let core = Core::new(rt.handle().clone(), ws.clone());
    let post = std::sync::Arc::new(FakePost::default());
    let ask = std::sync::Arc::new(FakeAsk::new(true));
    host::register(&core, ask.clone(), post.clone());
    let listed = core
        .actions()
        .into_iter()
        .find(|a| a.action.id == host::ACTION)
        .expect("listed");
    assert!(
        listed.action.exposed && listed.loaded && listed.ext == "orrery",
        "{listed:?}"
    );
    assert_eq!(
        listed.action.input.keys().collect::<Vec<_>>(),
        ["kind", "message"]
    );

    let run = |i: Value| {
        let (tx, rx) = mpsc::channel();
        core.run_action(
            host::ACTION,
            i,
            json!({ "kind": "agent", "session": "t-01" }),
            Box::new(move |r| drop(tx.send(r))),
        );
        rx.recv_timeout(Duration::from_secs(5)).expect("answered")
    };
    // A wrong type is refused by the app before the handler.
    assert!(run(json!({ "kind": 1, "message": "hi" })).is_err());
    assert_eq!(
        run(input("Feature request", "Pin a session.")),
        Ok(json!({ "sent": true }))
    );
    assert_eq!(ask.asked.lock().unwrap().len(), 1, "asked once");
    let sent = post.0.lock().unwrap().clone();
    assert_eq!(sent.len(), 1, "sent once, through the fake");
    assert_eq!(
        sent[0].0, "https://feedback.invalid/submit",
        "`[feedback] url` as configured"
    );
    let _ = std::fs::remove_dir_all(&ws);
}

/// A trusted workspace whose `config-ade.toml` holds `text`.
fn workspace_with(name: &str, text: &str) -> std::path::PathBuf {
    let ws = std::env::temp_dir().join(format!("orrery-feedback-{name}-{}", std::process::id()));
    std::fs::create_dir_all(ws.join(".orrery")).unwrap();
    std::fs::write(ws.join(".orrery/config-ade.toml"), text).unwrap();
    orrery_config::ade::trust_in_process(&ws);
    ws
}

/// A no in the file stops the reports and drops what waits; a file that cannot be read sends nothing and keeps it.
#[test]
fn a_look_sends_only_with_a_yes_it_can_read() {
    let _log = LOG
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    use orrery_app::log;
    let ws = workspace_with("look", "");
    let file = ws.join("desktop.report");
    log::keep_errors(Some(file.clone()));
    let kept = || std::fs::read_to_string(&file).unwrap_or_default();
    let look = |text: &str, last: &mut Option<std::time::Instant>| {
        std::fs::write(orrery_config::ade::workspace_path(&ws), text).unwrap();
        let mut sent = None;
        host::look(&ws, last, |u, k| sent = Some((u.to_owned(), k.to_owned())));
        sent
    };
    const YES: &str = "[feedback]\nurl = \"https://r.invalid\"\nkey = \"k\"\n";
    let no = format!("{YES}errors = false\n");

    let mut last = None;
    log::write("ERROR", "app", "look-test: one");
    assert_eq!(look(&format!("{no}erors = \n"), &mut last), None);
    assert!(kept().contains("look-test: one"), "kept: {}", kept());
    assert!(last.is_none(), "the next look tries again");
    log::write("ERROR", "app", "look-test: unknown");
    assert!(!kept().contains("unknown"), "not kept while not known");
    assert_eq!(look(&no, &mut last), None);
    assert_eq!(kept(), "", "dropped with the no");
    // Another window of this home may send what is in the file: a no writes nothing there.
    log::write("ERROR", "app", "look-test: during the no");
    assert_eq!(kept(), "");
    assert_eq!(look(YES, &mut last), None, "nothing kept during it goes");

    log::write("ERROR", "app", "look-test: two");
    let to = Some(("https://r.invalid".to_owned(), "k".to_owned()));
    assert_eq!(look(YES, &mut last), to);
    assert_eq!(look(YES, &mut last), None, "not again so soon");
    assert_eq!(look(&no, &mut last), None);
    assert_eq!(kept(), "", "a no does not wait until a report is due");

    // A key with a slip in it may be the no: nothing goes, and what waits is dropped.
    assert_eq!(look(YES, &mut last), None);
    log::write("ERROR", "app", "look-test: slip");
    assert!(kept().contains("slip"));
    assert_eq!(look(&format!("{YES}eror = false\n"), &mut None), None);
    assert_eq!(kept(), "");

    // The switch: at once, both ways.
    assert_eq!(look(YES, &mut last), None);
    log::write("ERROR", "app", "look-test: three");
    assert!(kept().contains("three"));
    log::errors_switched(false);
    log::write("ERROR", "app", "look-test: four");
    assert_eq!(kept(), "");
    log::errors_switched(true);
    assert_eq!(kept(), "");
    log::keep_errors(None);
    let _ = std::fs::remove_dir_all(&ws);
}

/// A file that does not read never falls back to the default service: it may be the one that turned sending off.
#[test]
fn a_config_that_does_not_read_refuses_and_url_empty_is_off() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    use orrery_app::host::Core;
    // `url = ""` turned it off, and a later edit broke the file.
    let broken = workspace_with("broken", "[feedback]\nurl = \"\"\nkey = \n");
    let r = host::target_of(&broken).unwrap_err();
    assert!(
        r.why.contains("config-ade.toml") && r.fix.contains("Fix it, then send again"),
        "{r:?}"
    );
    // A key with a slip in it may name another inbox: never the default one then.
    for slip in [
        "[feedback]\nulr = \"https://mine\"\n",
        "[feedbck]\nurl = \"\"\n",
        "[[sessions]]\nname = \"feedb\"\nurl = \"\"\n",
    ] {
        let r = host::target_of(&workspace_with("slip", slip)).unwrap_err();
        assert!(r.why.contains("does not know"), "{r:?}");
    }
    let off = workspace_with("off", "[feedback]\nurl = \"\"\n");
    assert_eq!(host::target_of(&off), Ok(None));

    // Through the app: refused with the file's problem, nobody asked, nothing posted.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    for (ws, says) in [(&broken, "config-ade.toml"), (&off, "[feedback] url")] {
        let core = Core::new(rt.handle().clone(), ws.clone());
        let (post, ask) = (
            std::sync::Arc::new(FakePost::default()),
            std::sync::Arc::new(FakeAsk::new(true)),
        );
        host::register(&core, ask.clone(), post.clone());
        let (tx, rx) = mpsc::channel();
        core.run_action(
            host::ACTION,
            input("Other", "hi"),
            json!({ "kind": "agent" }),
            Box::new(move |r| drop(tx.send(r))),
        );
        let refused = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("answered")
            .unwrap_err();
        assert!(refused.contains(says), "{refused}");
        assert!(
            ask.asked.lock().unwrap().is_empty() && post.count() == 0,
            "nothing asked or sent"
        );
    }
    let _ = (
        std::fs::remove_dir_all(&broken),
        std::fs::remove_dir_all(&off),
    );
}

// ── The dialog ──────────────────────────────────────────────────────────────────────────────────────────────────

const MESSAGE: &str =
    "text:What happened, or what would you like? Links are welcome; images are not.";
const HINT: &str = "Enter: a new line · Ctrl+Enter: send";
const FOOTER: &str = "label:Send feedback";

fn up(node: &Node) -> nsh_testing::Headless {
    let mut app = start(node);
    ready(&mut app);
    app.wait(Duration::from_millis(300)).unwrap();
    if app.shows("Create") {
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:Create", GONE).unwrap();
    }
    app
}

fn opened(node: &Node) -> nsh_testing::Headless {
    let mut app = up(node);
    app.press(FOOTER).unwrap();
    app.wait_for(&format!("text:{HINT}")).unwrap();
    app
}

fn sends(node: &Node) -> Vec<Value> {
    node.calls("feedback")
        .into_iter()
        .filter(|d| d["op"] == "send")
        .collect()
}

#[test]
fn the_footer_opens_it_and_send_is_off_until_a_kind_and_a_message() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let node = Node::new();
    let mut app = opened(&node);
    app.wait_for("text:Sent with it: Orrery 0.30.0 · Windows. Nothing else: no file, no path, no session’s name.").unwrap();
    app.press("text:Send").unwrap();
    app.type_text(MESSAGE, "A tab is lost.").unwrap();
    app.press("text:Send").unwrap();
    node.never(&mut app, "feedback", |d| d["op"] == "send");
    app.press("text:Bug report").unwrap();
    app.press("text:Send").unwrap();
    let sent = node.wait_call(&mut app, "feedback", |d| d["op"] == "send");
    assert_eq!(
        sent,
        json!({ "op": "send", "kind": "Bug report", "message": "A tab is lost." })
    );
}

#[test]
fn ctrl_enter_sends_and_sent_closes_and_the_footer_says_so() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let node = Node::new();
    let mut app = opened(&node);
    app.press("text:Feature request").unwrap();
    app.type_text(MESSAGE, "Pin a session.").unwrap();
    app.press_key("ctrl+enter").unwrap();
    node.wait_call(&mut app, "feedback", |d| {
        d["op"] == "send" && d["kind"] == "Feature request"
    });
    app.wait_for("text:Sent. Thank you.").unwrap();
    app.wait_for("text:✓ Feedback sent. Thank you.").unwrap();
    app.wait_for_gone(&format!("text:{HINT}"), Duration::from_secs(4))
        .unwrap();
    app.wait_for_gone("text:Sent. Thank you.", Duration::from_secs(4))
        .unwrap();
    // The text went with it: a new dialog is empty.
    app.press(FOOTER).unwrap();
    app.wait_for(&format!("text:{HINT}")).unwrap();
    assert!(!app.shows("Pin a session."));
}

#[test]
fn failed_shows_the_three_ways_out_and_keeps_the_text() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let node = Node::new();
    node.on("feedback", |d| {
        Ok(if d["op"] == "about" {
            json!({ "on": true, "version": "0.30.0", "system": "Windows", "mail": "maintainer@example.test" })
        } else {
            json!({ "ok": false, "why": "The feedback service did not answer in 15 s.", "fix": "Try again, or copy the message and send it from your mail app.", "offline": false })
        })
    });
    let mut app = opened(&node);
    app.press("text:Other").unwrap();
    app.type_text(MESSAGE, "Hello there.").unwrap();
    app.press("text:Send").unwrap();
    app.wait_for("text:Try again").unwrap();
    assert!(says(&app, "did not answer in 15 s"));
    // The text stays: Copy the message, below, copies it from the field.
    app.press("text:Copy the message").unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(
        app.screen().clipboard(),
        Some("[Orrery] Other\n\nHello there.\n\n--\nOrrery 0.30.0 · Windows")
    );
    app.press("text:Open your mail app instead").unwrap();
    app.wait(GONE / 4).unwrap();
    let urls = app.screen().opened_urls().to_vec();
    assert!(
        urls.last().is_some_and(
            |u| u.starts_with("mailto:maintainer@example.test?subject=%5BOrrery%5D%20Other")
        ),
        "{urls:?}"
    );
    app.press("text:Try again").unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(sends(&node).len(), 2);
}

#[test]
fn offline_says_so_and_offers_the_same_ways_out() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let node = Node::new();
    node.on("feedback", |d| {
        Ok(if d["op"] == "about" {
            json!({ "on": true, "version": "0.30.0", "system": "Windows", "mail": "maintainer@example.test" })
        } else {
            json!({ "ok": false, "why": "You are offline: Orrery could not reach the feedback service.", "fix": "Check the connection, then send again; your text stays until you close Orrery.", "offline": true })
        })
    });
    let mut app = opened(&node);
    app.press("text:Bug report").unwrap();
    app.type_text(MESSAGE, "x").unwrap();
    app.press("text:Send").unwrap();
    app.wait_for("text:Open your mail app instead").unwrap();
    assert!(says(&app, "You are offline") && app.shows("Copy the message"));
}

#[test]
fn esc_cancels_and_the_draft_waits_for_the_next_open() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let node = Node::new();
    let mut app = opened(&node);
    app.press("text:Other").unwrap();
    app.type_text(MESSAGE, "Half a thought").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(&format!("text:{HINT}"), GONE).unwrap();
    assert!(sends(&node).is_empty());
    app.press(FOOTER).unwrap();
    app.wait_for(&format!("text:{HINT}")).unwrap();
    // The draft is still in the dialog: Send, on only with a kind and a message, sends it.
    app.press("text:Send").unwrap();
    app.wait(GONE / 4).unwrap();
    let sent = sends(&node);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["message"], "Half a thought");
    assert_eq!(sent[0]["kind"], "Other");
}

#[test]
fn commands_and_settings_open_the_same_dialog() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let node = Node::new();
    let mut app = up(&node);
    commands(&mut app);
    app.wait_for("text:Type a command").unwrap();
    app.type_text("text:Type a command", "feedback").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for(&format!("text:{HINT}")).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(&format!("text:{HINT}"), GONE).unwrap();
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.press("text:About").unwrap();
    app.press("text:Send feedback…").unwrap();
    app.wait_for(&format!("text:{HINT}")).unwrap();
    assert!(
        app.screen().opened_urls().is_empty(),
        "no mail app while sending is on"
    );
}

#[test]
fn with_sending_off_the_footer_opens_the_mail_app_and_no_dialog() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let node = Node::new();
    node.answer("feedback", json!({ "on": false, "version": "0.30.0", "system": "Windows", "mail": "maintainer@example.test" }));
    let mut app = up(&node);
    app.press(FOOTER).unwrap();
    app.wait(GONE / 4).unwrap();
    assert!(!app.shows(HINT));
    let urls = app.screen().opened_urls().to_vec();
    assert!(
        urls.len() == 1 && urls[0].starts_with("mailto:maintainer@example.test?"),
        "{urls:?}"
    );
}

const ASK_TITLE: &str = "text:Send this feedback to Orrery's makers?";

/// An agent's `orrery.feedback`: the window says it can ask, shows the kind and the whole message in the confirm
/// dialog, and answers the host with the person's press; Cancel is a no, Send a yes.
#[test]
fn an_agents_feedback_is_shown_in_full_and_only_send_allows_it() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let node = Node::new();
    let mut app = up(&node);
    node.wait_call(&mut app, "feedback", |d| d["op"] == "asker");
    let ask = |id: u64| json!({ "id": id, "kind": "Bug report", "shown": "The build hangs at link.\nSecond line \\u{1b}[2J" });

    node.channel.send("feedback.ask", ask(1)).unwrap();
    app.wait_for(ASK_TITLE).unwrap();
    assert!(
        says(&app, "Kind: Bug report")
            && says(&app, "The build hangs at link.")
            && says(&app, "Second line \\u{1b}[2J")
    );
    app.press("text:Cancel").unwrap();
    let no = node.wait_call(&mut app, "feedback", |d| d["op"] == "answer");
    assert_eq!(no, json!({ "op": "answer", "id": 1, "allow": false }));
    app.wait_for_gone(ASK_TITLE, GONE).unwrap();

    // Enter never presses Send.
    node.channel.send("feedback.ask", ask(2)).unwrap();
    app.wait_for(ASK_TITLE).unwrap();
    settled(&mut app);
    app.press_key("enter").unwrap();
    node.wait_call(&mut app, "feedback", |d| {
        d["op"] == "answer" && d["id"] == 2 && d["allow"] == false
    });

    node.channel.send("feedback.ask", ask(3)).unwrap();
    app.wait_for(ASK_TITLE).unwrap();
    settled(&mut app);
    app.press("text:Send").unwrap();
    node.wait_call(&mut app, "feedback", |d| {
        d["op"] == "answer" && d["id"] == 3 && d["allow"] == true
    });
    let answers = node
        .calls("feedback")
        .into_iter()
        .filter(|d| d["op"] == "answer")
        .count();
    assert_eq!(answers, 3, "one answer per ask");
    // The shell never sends the note itself: the host does, after the yes.
    assert!(sends(&node).is_empty());
}

#[test]
fn a_report_masks_its_lines_again_before_it_is_sent() {
    let _log = LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Lines an older version kept, masked by its shorter list.
    let kept = [
        (
            "git: push to https://bob:hunter2@github.com/o/r failed".to_owned(),
            1,
        ),
        ("host: refused ghp_abcDEF123".to_owned(), 2),
    ];
    let form = host::report_form(&kept, 0, KEY, "0.30.19", "Windows");
    let text = form["message"].as_str().unwrap();
    assert!(
        !text.contains("hunter2") && !text.contains("abcDEF123"),
        "{text}"
    );
    assert!(
        text.contains("https://***@github.com") && text.contains("ghp_*** (x2)"),
        "{text}"
    );
}
