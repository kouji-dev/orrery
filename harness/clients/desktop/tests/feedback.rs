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
        let Ok((mut stream, _)) = listener.accept() else { return };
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
        let _ = write!(stream, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    });
    (url, rx)
}

fn note() -> host::Note {
    host::Note { kind: "Bug report".into(), message: "A tab is lost after a restart.".into(), email: Some("me@example.test".into()) }
}

const KEY: &str = "test-access-key-0123";

fn post_with(url: &str, key: &str, n: &host::Note) -> Result<(), host::Refused> {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let form = host::form(n, key, "0.30.0", "Windows")?;
    host::send(rt.handle(), url, &form)
}

fn post(url: &str, n: &host::Note) -> Result<(), host::Refused> {
    post_with(url, KEY, n)
}

/// Refused, with the key in neither the reason nor the fix.
fn refusal(status: u16, body: &'static str) -> host::Refused {
    let (url, _sent) = serve_once(status, body);
    let r = post(&url, &note()).unwrap_err();
    assert!(!r.why.contains(KEY) && !r.fix.contains(KEY) && !r.offline, "{r:?}");
    r
}

/// Whether a text on screen holds `part` (`shows` wants the whole text).
fn says(app: &nsh_testing::Headless, part: &str) -> bool {
    app.screen().texts().iter().any(|t| t.contains(part))
}

#[test]
fn a_200_is_sent_with_exactly_the_listed_fields() {
    let (url, sent) =
        serve_once(200, r#"{"success":true,"body":{"data":{},"message":"Email sent successfully!"}}"#);
    post(&url, &note()).unwrap();
    let body = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut keys: Vec<&str> = body.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["access_key", "email", "from_name", "kind", "message", "replyto", "subject", "system", "version"]
    );
    assert_eq!(body["access_key"], KEY);
    assert_eq!(body["subject"], "[Orrery] Bug report");
    assert_eq!(body["from_name"], "Orrery feedback");
    assert_eq!(body["kind"], "Bug report");
    assert_eq!(body["message"], "A tab is lost after a restart.");
    assert_eq!(body["email"], "me@example.test");
    assert_eq!(body["replyto"], "me@example.test");
    assert_eq!((body["version"].as_str(), body["system"].as_str()), (Some("0.30.0"), Some("Windows")));
}

#[test]
fn without_an_email_no_reply_to_is_sent() {
    let (url, sent) = serve_once(200, r#"{"success":true}"#);
    post(&url, &host::Note { email: None, ..note() }).unwrap();
    let body = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(body.get("email").is_none() && body.get("replyto").is_none(), "{body}");
}

#[test]
fn an_own_endpoint_without_a_key_gets_no_access_key() {
    let (url, sent) = serve_once(200, r#"{"success":true}"#);
    post_with(&url, "", &note()).unwrap();
    let body = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(body.get("access_key").is_none(), "{body}");
}

#[test]
fn the_default_service_without_a_key_is_off() {
    use orrery_config::ade::Feedback;
    assert_eq!(Feedback::default().target(), (!Feedback::DEFAULT_KEY.is_empty()).then_some((Feedback::DEFAULT_URL, Feedback::DEFAULT_KEY)));
    let off = Feedback { key: Some("  ".into()), ..Feedback::default() };
    assert_eq!(off.target(), None);
    let on = Feedback { key: Some("k".into()), ..Feedback::default() };
    assert_eq!(on.target(), Some((Feedback::DEFAULT_URL, "k")));
}

#[test]
fn each_refusal_says_why_and_what_to_do_without_the_key() {
    // Web3Forms's 400: `body.message`.
    let r = refusal(400, r#"{"success":false,"body":{"data":{},"message":"Invalid email"}}"#);
    assert!(r.why.contains("400") && r.why.contains("Invalid email") && r.fix.contains("mail app"), "{r:?}");
    // Its 500: `error`.
    let r = refusal(500, r#"{"statusCode":500,"error":"Server broke"}"#);
    assert!(r.why.contains("500") && r.why.contains("Server broke"), "{r:?}");
    let r = refusal(502, "oops");
    assert!(r.why.contains("502") && r.fix.contains("mail app"), "{r:?}");
    // Its 429.
    let r = refusal(429, r#"{"success":false,"message":"Too may requests. Please try later!"}"#);
    assert!(r.why.contains("too many messages right now") && r.fix.contains("Try again"), "{r:?}");
    // A 401 or 403: this app refused.
    for status in [401, 403] {
        let r = refusal(status, r#"{"success":false,"message":"Pro plan needed"}"#);
        assert!(r.why.contains("refused this app") && r.why.contains("desktop app"), "{r:?}");
        assert_eq!(r.fix, "Copy the message and send it from your mail app.");
    }
    // `success: false` on a 200, the reason in `message` or `body.message`.
    let r = refusal(200, r#"{"success":false,"message":"Access key is wrong"}"#);
    assert!(r.why.contains("refused it") && r.why.contains("Access key is wrong"), "{r:?}");
    let r = refusal(200, r#"{"success":false,"body":{"message":"Spam detected"}}"#);
    assert!(r.why.contains("Spam detected"), "{r:?}");
}

#[test]
fn no_listener_says_offline() {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let r = post(&format!("http://127.0.0.1:{port}/submit"), &note()).unwrap_err();
    assert!(r.offline && r.why.contains("offline"), "{r:?}");
}

#[test]
fn a_form_that_does_not_hold_is_refused_before_any_request() {
    let bad = |n: host::Note| host::form(&n, KEY, "0.30.0", "Windows").unwrap_err();
    assert!(bad(host::Note { kind: String::new(), ..note() }).fix.contains("Bug report"));
    assert!(bad(host::Note { message: "  ".into(), ..note() }).why.contains("empty"));
    assert!(bad(host::Note { message: "x".repeat(host::MAX_MESSAGE + 1), ..note() }).why.contains("5000"));
    assert!(bad(host::Note { email: Some("not an address".into()), ..note() }).fix.contains("name@example.com"));
    assert!(host::form(&host::Note { message: "x".repeat(host::MAX_MESSAGE), ..note() }, KEY, "0.30.0", "Windows").is_ok());
}

// ── The dialog ──────────────────────────────────────────────────────────────────────────────────────────────────

const MESSAGE: &str = "text:What happened, or what would you like? Links are welcome; images are not.";
const HINT: &str = "Enter: a new line · Ctrl+Enter: send";
const FOOTER: &str = "label:Send feedback";

fn up(node: &Node) -> nsh_testing::Headless {
    let mut app = start(node);
    app.wait_for("text:Commands").unwrap();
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
    node.calls("feedback").into_iter().filter(|d| d["op"] == "send").collect()
}

#[test]
fn the_footer_opens_it_and_send_is_off_until_a_kind_and_a_message() {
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
    assert_eq!(sent, json!({ "op": "send", "kind": "Bug report", "message": "A tab is lost." }));
}

#[test]
fn ctrl_enter_sends_and_sent_closes_and_the_footer_says_so() {
    let node = Node::new();
    let mut app = opened(&node);
    app.press("text:Feature request").unwrap();
    app.type_text(MESSAGE, "Pin a session.").unwrap();
    app.press_key("ctrl+enter").unwrap();
    node.wait_call(&mut app, "feedback", |d| d["op"] == "send" && d["kind"] == "Feature request");
    app.wait_for("text:Sent. Thank you.").unwrap();
    app.wait_for("text:✓ Feedback sent. Thank you.").unwrap();
    app.wait_for_gone(&format!("text:{HINT}"), Duration::from_secs(4)).unwrap();
    app.wait_for_gone("text:Sent. Thank you.", Duration::from_secs(4)).unwrap();
    // The text went with it: a new dialog is empty.
    app.press(FOOTER).unwrap();
    app.wait_for(&format!("text:{HINT}")).unwrap();
    assert!(!app.shows("Pin a session."));
}

#[test]
fn failed_shows_the_three_ways_out_and_keeps_the_text() {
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
    assert_eq!(app.screen().clipboard(), Some("[Orrery] Other\n\nHello there.\n\n--\nOrrery 0.30.0 · Windows"));
    app.press("text:Open your mail app instead").unwrap();
    app.wait(GONE / 4).unwrap();
    let urls = app.screen().opened_urls().to_vec();
    assert!(urls.last().is_some_and(|u| u.starts_with("mailto:maintainer@example.test?subject=%5BOrrery%5D%20Other")), "{urls:?}");
    app.press("text:Try again").unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(sends(&node).len(), 2);
}

#[test]
fn offline_says_so_and_offers_the_same_ways_out() {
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
    let node = Node::new();
    let mut app = up(&node);
    app.press("text:Commands").unwrap();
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
    assert!(app.screen().opened_urls().is_empty(), "no mail app while sending is on");
}

#[test]
fn with_sending_off_the_footer_opens_the_mail_app_and_no_dialog() {
    let node = Node::new();
    node.answer("feedback", json!({ "on": false, "version": "0.30.0", "system": "Windows", "mail": "maintainer@example.test" }));
    let mut app = up(&node);
    app.press(FOOTER).unwrap();
    app.wait(GONE / 4).unwrap();
    assert!(!app.shows(HINT));
    let urls = app.screen().opened_urls().to_vec();
    assert!(urls.len() == 1 && urls[0].starts_with("mailto:maintainer@example.test?"), "{urls:?}");
}
