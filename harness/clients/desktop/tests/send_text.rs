//! Text that reaches a program presses no keys: what is pasted, dropped, sent by a view, an extension or New session is
//! cleaned of control characters, and text plus Enter is never sent to an agent that is asking something
//! (`forProgram`, `sendText`; the node's half: `a_guarded_input_never_answers_a_question`). A fake node and host.

use crate::common;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};

/// The end mark of a paste, then what would be keys.
const NASTY: &str = "one\u{1b}[201~\rtwo\u{9b}201~\u{3}\tthree\nfour";
const CLEAN: &str = "one[201~\rtwo201~\tthree\rfour";
const NAME: &str = "claude · shop";
const NEEDS: &str = "text:/claude · shop says it needs you. If it is asking something, this and Enter would answer it/";

fn framed(text: &str) -> String {
    format!("\u{1b}[200~{text}\u{1b}[201~")
}

/// A session running `run` (none: a plain shell) as `t-01`, in `state`, its program having printed `modes`.
fn session(run: Option<&str>, terminal: Value, modes: &str) -> (Node, Headless) {
    let node = Node::new();
    let mut s = json!({ "name": NAME, "folder": "home" });
    if let Some(run) = run {
        s["run"] = json!(run);
    }
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": [s.clone()],
            "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.terminals(json!([terminal]));
    let mut app = start_desktop(&node);
    node.wait_call(&mut app, "request", |d| {
        d["t"] == "terminal.attach" && d["terminal"] == "t-01"
    });
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 1, "text": format!("{modes}$ ") }),
    )
    .unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    (node, app)
}

fn claude(state: &str, modes: &str) -> (Node, Headless) {
    session(
        Some("claude"),
        agent("t-01", NAME, "C:/p/shop", state),
        modes,
    )
}

fn send(app: &mut Headless, id: &str, text: &str) {
    app.send_host_event(
        "view.ask",
        json!({ "key": "review:panel", "ext": "review", "id": id,
                "ask": { "op": "run", "name": "agent.send", "args": ["t-01", text] } }),
    )
    .unwrap();
}

fn answer(node: &Node, app: &mut Headless, id: &str) -> Value {
    node.wait_call(app, "answer", |d| d["id"] == id)
}

fn has(v: &Value, words: &str) -> bool {
    v.as_str().is_some_and(|s| s.contains(words))
}

/// The node's refusal, as the host hands it on.
fn coded(code: &str) -> String {
    json!({ "ok": false, "code": code, "error": "the agent is asking" }).to_string()
}

const PASTE: &str = "\u{1b}[?2004h";

#[test]
fn a_paste_ends_where_the_app_ends_it() {
    let (node, mut app) = claude("running", PASTE);
    app.set_clipboard(Some(NASTY.into()));
    let count = |text: &str| {
        node.calls("input")
            .iter()
            .filter(|d| d["text"] == text)
            .count()
    };
    let want = framed(CLEAN);
    for (i, way) in ["ctrl+v", "right click", "the terminal's own paste"]
        .iter()
        .enumerate()
    {
        match i {
            0 => app.press_key("ctrl+v").unwrap(),
            1 => app.right_click("id:term:t-01").unwrap(),
            _ => app
                .paste(&format!("label:{NAME}"), &nsh_core::PasteEvent::new(NASTY))
                .unwrap(),
        };
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while count(&want) <= i {
            assert!(
                std::time::Instant::now() < end,
                "{way}: {:?}",
                node.calls("input")
            );
            app.wait(std::time::Duration::from_millis(50)).unwrap();
        }
    }
    node.never(&mut app, "input", |d| {
        d["text"]
            .as_str()
            .is_some_and(|t| t.matches('\u{1b}').count() > 2)
    });
}

#[test]
fn without_paste_mode_a_paste_is_still_only_text() {
    let (node, mut app) = claude("running", "");
    app.paste(&format!("label:{NAME}"), &nsh_core::PasteEvent::new(NASTY))
        .unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == CLEAN);
}

#[test]
fn a_dropped_files_name_presses_no_keys() {
    for (modes, marks) in [(PASTE, 2), ("", 0)] {
        let (node, mut app) = claude("running", modes);
        app.drop_files(
            "id:term:t-01",
            vec!["file:///C:/p/a%1B%5B201~%0Db.txt".into()],
        )
        .unwrap();
        let got = node.wait_call(&mut app, "input", |d| has(&d["text"], "b.txt"));
        let t = got["text"].as_str().unwrap();
        assert_eq!(t.matches('\u{1b}').count(), marks, "{t:?}");
        assert!(!t.contains('\r'), "a line break in a name is Enter: {t:?}");
    }
}

#[test]
fn a_views_text_is_cleaned_and_sent_once_with_the_guard() {
    let (node, mut app) = claude("running", PASTE);
    send(&mut app, "a1", &format!("{NASTY}\n\n"));
    app.wait_for(&format!("text:Send to {NAME}?")).unwrap();
    settled(&mut app);
    app.press("text:Send").unwrap();
    assert_eq!(answer(&node, &mut app, "a1")["ok"], true);
    let sent = node.calls("terminalSend");
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        sent[0],
        json!({ "machine": orrery_app::machines::LOCAL, "terminal": "t-01", "text": format!("{}\r", framed(CLEAN)), "guard": "asking" })
    );
    node.never(&mut app, "input", |d| has(&d["text"], "one"));
}

#[test]
fn a_surfaces_prompt_takes_the_same_way() {
    let (node, mut app) = claude("running", PASTE);
    app.send_host_event("surface.send", json!({ "ext": "helper", "text": NASTY }))
        .unwrap();
    app.wait_for(&format!("text:Send to {NAME}?")).unwrap();
    settled(&mut app);
    app.press("text:Send").unwrap();
    let got = node.wait_call(&mut app, "terminalSend", |_| true);
    assert_eq!(got["text"], format!("{}\r", framed(CLEAN)));
}

#[test]
fn an_agent_asking_a_permission_takes_no_text() {
    let mut t = agent("t-01", NAME, "C:/p/shop", "needs-you");
    t["ask"] = json!({ "id": 3, "kind": "permission", "text": "Use Bash?" });
    let (node, mut app) = session(Some("claude"), t, PASTE);
    send(&mut app, "a1", "1");
    let a = answer(&node, &mut app, "a1");
    assert!(
        a["ok"] == false && has(&a["refused"]["why"], "is asking you something"),
        "{a}"
    );
    assert!(has(&a["refused"]["fix"], "then send again"), "{a}");
    assert!(app.screen().id(&format!("text:Send to {NAME}?")).is_err());
    assert!(node.calls("terminalSend").is_empty());
}

/// The question opened while the Send question showed, or with Always on: the node refuses, the caller keeps its text.
#[test]
fn a_question_that_opens_meanwhile_is_not_answered() {
    let (node, mut app) = claude("running", PASTE);
    node.on("terminalSend", |_| Err(coded("asking")));
    send(&mut app, "a1", "go on");
    app.wait_for(&format!("text:Send to {NAME}?")).unwrap();
    settled(&mut app);
    app.press("text:Always for review").unwrap();
    let a = answer(&node, &mut app, "a1");
    assert!(
        a["ok"] == false && has(&a["refused"]["why"], "is asking you something"),
        "{a}"
    );
}

#[test]
fn an_agent_that_may_be_asking_is_asked_about_even_with_always() {
    let (node, mut app) = claude("running", PASTE);
    send(&mut app, "a1", "first");
    app.wait_for(&format!("text:Send to {NAME}?")).unwrap();
    settled(&mut app);
    app.press("text:Always for review").unwrap();
    assert_eq!(answer(&node, &mut app, "a1")["ok"], true);

    // Only the node knows: it refuses, the question comes back with the warning, and Enter and `a` send nothing.
    node.on("terminalSend", |d| {
        if d["guard"] == "asking" {
            Err(coded("may_be_asking"))
        } else {
            Ok(json!({}))
        }
    });
    send(&mut app, "a2", "second");
    app.wait_for(NEEDS).unwrap();
    assert!(app.screen().id("text:Always for review").is_err());
    app.press_key("enter").unwrap();
    app.press_key("a").unwrap();
    node.never(&mut app, "terminalSend", |d| d["guard"] == "asked");
    app.wait_for(NEEDS).unwrap();
    settled(&mut app);
    app.press("text:Send").unwrap();
    assert_eq!(answer(&node, &mut app, "a2")["ok"], true);
    assert_eq!(node.calls("terminalSend").last().unwrap()["guard"], "asked");
}

#[test]
fn a_finished_agent_that_rang_takes_text_after_the_warning() {
    let (node, mut app) = claude("needs-you", PASTE);
    send(&mut app, "a1", "next");
    app.wait_for(NEEDS).unwrap();
    settled(&mut app);
    app.press("text:Send").unwrap();
    assert_eq!(answer(&node, &mut app, "a1")["ok"], true);
    assert_eq!(node.calls("terminalSend")[0]["guard"], "asked");
}

#[test]
fn a_plain_shell_is_named_and_always_asked_about() {
    let (node, mut app) = session(None, agent("t-01", NAME, "C:/p/shop", "running"), PASTE);
    send(&mut app, "a1", "rm -rf build");
    app.wait_for("text:/This is a shell: it runs the text as a command/")
        .unwrap();
    assert!(app.screen().id("text:Always for review").is_err());
    app.press_key("enter").unwrap();
    node.never(&mut app, "terminalSend", |_| true);
    app.press("text:Cancel").unwrap();
    assert!(has(
        &answer(&node, &mut app, "a1")["refused"]["why"],
        "declined"
    ));
}

#[test]
fn several_lines_without_paste_mode_and_empty_text_are_refused() {
    let (node, mut app) = claude("running", "");
    send(&mut app, "a1", "one\ntwo");
    let a = answer(&node, &mut app, "a1");
    assert!(
        a["ok"] == false && has(&a["refused"]["why"], "each line would be entered by itself"),
        "{a}"
    );
    send(&mut app, "a2", "\u{1b}\r\n");
    let a = answer(&node, &mut app, "a2");
    assert!(
        a["ok"] == false && has(&a["refused"]["why"], "no text"),
        "{a}"
    );
    // One line goes as it is, its tab as a space: a shell completes on a tab.
    send(&mut app, "a3", "one\ttwo\n");
    app.wait_for(&format!("text:Send to {NAME}?")).unwrap();
    settled(&mut app);
    app.press("text:Send").unwrap();
    let got = node.wait_call(&mut app, "terminalSend", |_| true);
    assert_eq!(got["text"], "one two\r");
}

/// Every line can be read before Send, not the first twelve.
#[test]
fn the_question_shows_the_whole_text() {
    let (_node, mut app) = claude("running", PASTE);
    let text: Vec<String> = (1..=40).map(|n| format!("line {n}")).collect();
    send(&mut app, "a1", &text.join("\n"));
    app.wait_for("text:/line 40/").unwrap();
}

/// Another view's text never takes the place of the one being read: a press meant for one would send the other.
#[test]
fn a_second_text_waits_its_turn_and_an_early_press_sends_nothing() {
    let (node, mut app) = claude("running", PASTE);
    send(&mut app, "a1", "the first");
    app.wait_for(&format!("text:Send to {NAME}?")).unwrap();
    // Under way as the question opened.
    app.press("text:Send").unwrap();
    send(&mut app, "a2", "the second");
    let a = answer(&node, &mut app, "a2");
    assert!(has(&a["refused"]["why"], "another text waits"), "{a}");
    node.never(&mut app, "terminalSend", |_| true);
    app.wait_for("text:/the first/").unwrap();
    settled(&mut app);
    app.press("text:Send").unwrap();
    assert_eq!(answer(&node, &mut app, "a1")["ok"], true);
}

/// Another screen over the question: whoever asked is answered, and nothing waits for ever.
#[test]
fn a_question_another_screen_replaces_is_answered() {
    let (node, mut app) = claude("running", PASTE);
    send(&mut app, "a1", "hello");
    app.wait_for(&format!("text:Send to {NAME}?")).unwrap();
    app.send_host_event(
        "view.ask",
        json!({ "key": "review:panel", "ext": "review", "id": "a2",
                "ask": { "op": "run", "name": "agent.new", "args": ["C:/p/shop"] } }),
    )
    .unwrap();
    let a = answer(&node, &mut app, "a1");
    assert!(has(&a["refused"]["why"], "closed by another screen"), "{a}");
    app.wait_for("text:Create").unwrap();
}

/// The tab is another object once renamed; what its program turns on still counts.
#[test]
fn a_renamed_session_still_takes_several_lines() {
    let (node, mut app) = claude("running", "");
    app.send_host_event(
        "terminal.renamed",
        json!({ "terminal": "t-01", "name": "fixes" }),
    )
    .unwrap();
    app.wait(std::time::Duration::from_millis(200)).unwrap();
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 2, "text": PASTE }),
    )
    .unwrap();
    send(&mut app, "a1", "one\ntwo");
    app.wait_for("text:Send to fixes?").unwrap();
    settled(&mut app);
    app.press("text:Send").unwrap();
    let got = node.wait_call(&mut app, "terminalSend", |_| true);
    assert_eq!(got["text"], format!("{}\r", framed("one\rtwo")));
}

#[test]
fn what_cannot_be_seen_is_said() {
    let (_node, mut app) = claude("running", PASTE);
    send(&mut app, "a1", "safe\u{202e}txt.exe");
    app.wait_for("text:/This text has hidden characters/")
        .unwrap();
    assert!(app.screen().id("text:Always for review").is_err());
    app.press("text:Cancel").unwrap();
    send(&mut app, "a2", &"x\n".repeat(30_000));
    app.wait_for("text:/Only its start is shown: 55,?999 more characters|Only its start is shown: \\d+ more/")
        .unwrap();
}

/// Below a screen of empty lines, more text: said, and no key sends it unread. A new line here and there is no gap.
#[test]
fn text_below_a_gap_is_said() {
    let (_node, mut app) = claude("running", PASTE);
    send(&mut app, "a1", &format!("fine{}not fine", "\n ".repeat(40)));
    app.wait_for("text:/There is more text below the empty lines/")
        .unwrap();
    app.press("text:Cancel").unwrap();
    send(&mut app, "a2", "one\n\n\ntwo");
    app.wait_for("text:Always for review").unwrap();
}

/// A run of blank lines before the last word, and a very large paste: neither holds up the window (a call is stopped
/// after 2 s, and a pattern over each took longer, or all the memory).
#[test]
fn huge_texts_do_not_stop_the_app() {
    let (node, mut app) = claude("running", PASTE);
    send(&mut app, "a1", &format!("a{}b", "\n".repeat(200_000)));
    app.wait_for(&format!("text:Send to {NAME}?")).unwrap();
    app.press("text:Cancel").unwrap();
    let big = "0123456789abcdef".repeat(600_000);
    app.paste(&format!("label:{NAME}"), &nsh_core::PasteEvent::new(&big))
        .unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["text"]
            .as_str()
            .is_some_and(|t| t.len() == big.len() + 12)
    });
}
