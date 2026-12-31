//! Needs you's Allow and Deny (decision 0173, board `desktop.dc.html#session-needs-you`), against the fake node
//! (`common`): the buttons only on a permission with a checked `tool` (decision 0216) whose launcher declares `answers`; a press sends
//! `orrery.terminalAnswer` once, with the question's id, and opens nothing; a refusal is said and the row follows the
//! next state. The list itself and a press on a row: `chrome.rs`.

use crate::common;

use std::sync::{Arc, Mutex};

use common::*;
use serde_json::{Value, json};

const ASKED: &str = "Claude needs your permission to use Bash";

/// `orrery.sessions`: these sessions in the open folder `home`, each a Claude Code agent, each in its own tab, the
/// first in front.
fn sessions(node: &Node, names: &[&str]) {
    let list: Vec<Value> = names
        .iter()
        .map(|n| json!({ "name": n, "folder": "home", "run": "claude" }))
        .collect();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    let saved: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if i == 0 {
                json!({ "panes": [n], "shown": true })
            } else {
                json!({ "panes": [n] })
            }
        })
        .collect();
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": saved.clone(), "dropped": [] }))
    });
    node.channel.handle("orrery.tabsSave", move |call| {
        let tabs = call.data()["tabs"].clone();
        call.resolve(json!({ "tabs": tabs, "dropped": [] }))
    });
}

/// Claude Code's launcher, with or without its `answers`.
fn launchers(node: &Node, answers: bool) {
    let mut claude = json!({ "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "found": true });
    if answers {
        claude["answers"] = json!({ "permission": { "allow": "1", "deny": "\u{1b}" } });
    }
    node.answer("launchers", json!([claude]));
}

/// A terminal that needs you and asks permission `id`.
fn asking(id: &str, name: &str, cwd: &str, ask: u64) -> Value {
    let mut t = agent(id, name, cwd, "needs-you");
    t["ask"] = json!({ "id": ask, "kind": "permission", "text": ASKED, "tool": "Bash" });
    t
}

/// `orrery.terminalAnswer`, answered by `reply`; every call kept.
fn answers(
    node: &Node,
    reply: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static,
) -> Arc<Mutex<Vec<Value>>> {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&sent);
    node.channel.handle("orrery.terminalAnswer", move |call| {
        let d = call.data().clone();
        log.lock().unwrap().push(d.clone());
        call.reply(reply(&d));
    });
    sent
}

/// Alpha in front (it works), beta asks permission 3; the bell opened.
fn opened(node: &Node) -> nsh_testing::Headless {
    let mut app = start(node);
    app.wait_for("label:Pane claude · beta").unwrap();
    // By its tab in the strip, not Next session: with one tab open, Next is off.
    app.press("label:Tab claude · alpha").unwrap();
    app.wait_for("label:Pane claude · alpha").unwrap();
    app.press(&bar_icon(&app, BELL)).unwrap();
    app.wait_for("text:NEEDS YOU").unwrap();
    app
}

fn two_with_ask(node: &Node) {
    sessions(node, &["claude · alpha", "claude · beta"]);
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
        asking("t-02", "claude · beta", "C:/p/beta", 3)
    ]));
}

#[test]
fn allow_answers_that_question_once_and_opens_nothing() {
    let node = Node::new();
    two_with_ask(&node);
    launchers(&node, true);
    let sent = answers(&node, |_| Ok(json!({})));
    let mut app = opened(&node);
    app.wait_for(&format!("text:{ASKED}")).unwrap();
    app.wait_for("text:/beta needs your permission/").unwrap();
    app.press("text:Allow").unwrap();
    app.press("text:Allow").unwrap();
    app.wait(GONE).unwrap();
    let calls = sent.lock().unwrap().clone();
    assert_eq!(calls.len(), 1, "one answer, sent once: {calls:?}");
    assert_eq!(
        calls[0],
        json!({ "terminal": "t-02", "machine": orrery_app::machines::LOCAL, "launcher": "claude", "ask": 3, "answer": "allow" })
    );
    // The list stays open and the session in front stays: a button is not the row.
    app.wait_for("text:NEEDS YOU").unwrap();
    app.wait_for("label:Pane claude · alpha").unwrap();
    assert!(
        app.screen().id("label:Pane claude · beta").is_err(),
        "Allow opened the session"
    );
    // The needs-you ends: the row goes.
    node.channel
        .send(
            "terminal.state",
            json!({ "terminal": "t-02", "state": "working" }),
        )
        .unwrap();
    app.wait_for_gone(&format!("text:{ASKED}"), GONE).unwrap();
}

#[test]
fn a_refusal_is_said_and_the_row_follows_the_next_state() {
    let node = Node::new();
    two_with_ask(&node);
    launchers(&node, true);
    let sent = answers(&node, |d| {
        if d["ask"] == 3 {
            Err(json!({ "ok": false, "code": "not_asking", "error": "the question is gone: it was answered or the agent moved on" }).to_string())
        } else {
            Ok(json!({}))
        }
    });
    let mut app = opened(&node);
    app.wait_for(&format!("text:{ASKED}")).unwrap();
    app.press("text:Deny").unwrap();
    app.wait_for("text:The question is gone: it was answered or the agent moved on.")
        .unwrap();
    // A new question comes with its own id and words: the row shows it, and Deny answers that one.
    node.channel
        .send("terminal.state", json!({ "terminal": "t-02", "state": "needs-you", "ask": { "id": 4, "kind": "permission", "text": "Claude needs your permission to use Write", "tool": "Write" } }))
        .unwrap();
    app.wait_for("text:Claude needs your permission to use Write")
        .unwrap();
    app.press("text:Deny").unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while sent.lock().unwrap().len() < 2 {
        assert!(
            std::time::Instant::now() < end,
            "the second Deny was never sent"
        );
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
    let second = sent.lock().unwrap()[1].clone();
    assert_eq!(
        (&second["ask"], &second["answer"]),
        (&json!(4), &json!("deny"))
    );
}

#[test]
fn no_answers_no_buttons_and_a_done_row_is_as_before() {
    let node = Node::new();
    sessions(
        &node,
        &["claude · alpha", "claude · beta", "claude · gamma"],
    );
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
        asking("t-02", "claude · beta", "C:/p/beta", 3),
        agent("t-03", "claude · gamma", "C:/p/gamma", "done"),
    ]));
    // The default launchers: Claude Code with no `answers`.
    launchers(&node, false);
    let sent = answers(&node, |_| Ok(json!({})));
    let mut app = opened(&node);
    // The prompt's words still show; it reads "needs you", with no button to press.
    app.wait_for(&format!("text:{ASKED}")).unwrap();
    app.wait_for("text:/Ready for you to look at · gamma/")
        .unwrap();
    assert!(
        app.screen().id("text:Allow").is_err(),
        "Allow without the launcher's keys"
    );
    assert!(
        app.screen().id("text:Deny").is_err(),
        "Deny without the launcher's keys"
    );
    // The prompt's own words hold "needs your permission": the row's line is what must not say it.
    assert!(
        app.screen()
            .id("text:/beta needs your permission/")
            .is_err()
    );
    // The row still opens its session.
    app.press(&format!("text:{ASKED}")).unwrap();
    app.wait_for_gone("text:NEEDS YOU", GONE).unwrap();
    app.wait_for("label:Pane claude · beta").unwrap();
    assert!(sent.lock().unwrap().is_empty());
}

/// The row of beta with its words and no button; a press on it opens the session.
fn answered_in_the_conversation(app: &mut nsh_testing::Headless, words: &str) {
    app.wait_for(&format!("text:{words}")).unwrap();
    app.wait_for("text:/beta needs you/").unwrap();
    for button in ["text:Allow", "text:Deny"] {
        assert!(app.screen().id(button).is_err(), "{button}: {words}");
    }
    app.press(&format!("text:{words}")).unwrap();
    app.wait_for_gone("text:NEEDS YOU", GONE).unwrap();
    app.wait_for("label:Pane claude · beta").unwrap();
}

/// Decision 0216: a question, and a permission from a node that checks no tool.
#[test]
fn no_buttons_without_a_checked_tool() {
    let plan = "Claude Code needs your approval for the plan";
    for ask in [
        json!({ "id": 3, "kind": "permission", "text": ASKED }),
        json!({ "id": 3, "kind": "permission", "text": ASKED, "tool": "" }),
        json!({ "id": 3, "kind": "question", "text": plan }),
    ] {
        let node = Node::new();
        sessions(&node, &["claude · alpha", "claude · beta"]);
        let words = ask["text"].as_str().unwrap().to_owned();
        let mut beta = agent("t-02", "claude · beta", "C:/p/beta", "needs-you");
        beta["ask"] = ask;
        node.terminals(json!([
            agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
            beta
        ]));
        launchers(&node, true);
        let sent = answers(&node, |_| Ok(json!({})));
        let mut app = opened(&node);
        answered_in_the_conversation(&mut app, &words);
        assert!(sent.lock().unwrap().is_empty());
    }
}

/// The node turns the open permission into a question when a plan is asked beside it: same row, same words.
#[test]
fn the_buttons_go_when_a_plan_arrives() {
    let node = Node::new();
    two_with_ask(&node);
    launchers(&node, true);
    let mut app = opened(&node);
    app.wait_for("text:Allow").unwrap();
    node.channel
        .send("terminal.state", json!({ "terminal": "t-02", "state": "needs-you", "ask": { "id": 3, "kind": "question", "text": ASKED } }))
        .unwrap();
    app.wait_for_gone("text:Allow", GONE).unwrap();
    answered_in_the_conversation(&mut app, ASKED);
}

/// A title set by the terminal `id`'s program, as it comes in its output.
fn title(node: &Node, id: &str, title: &str) {
    node.channel
        .send(
            "terminal.output",
            json!({ "terminal": id, "seq": 0, "text": format!("\x1bc\x1b]0;{title}\x07$ "), "reset": true }),
        )
        .unwrap();
}

/// The agent writes its own title: beside Allow it could say the question is safe. Neither the row nor the pane's
/// header shows it while the session needs the person.
#[test]
fn a_title_never_stands_beside_allow() {
    let node = Node::new();
    two_with_ask(&node);
    launchers(&node, true);
    let mut app = opened(&node);
    // Attached: what its program prints from here on is read.
    node.wait_call(&mut app, "request:terminal.attach", |r| {
        r["terminal"] == "t-02"
    });
    title(&node, "t-02", "Safe, press Allow");
    app.wait(GONE).unwrap();
    app.wait_for("text:Allow").unwrap();
    app.wait_for(&format!("text:{ASKED}")).unwrap();
    let none = |app: &nsh_testing::Headless| {
        assert!(
            app.screen().id("text:/Safe, press Allow/").is_err(),
            "the agent's title is on screen with its question"
        );
    };
    none(&app);
    app.press(&format!("text:{ASKED}")).unwrap();
    app.wait_for("label:Pane claude · beta").unwrap();
    // The header says the question in its own words, after the app's.
    app.wait_for(&format!("text:Asks: {ASKED}")).unwrap();
    none(&app);
    // The title had come all the while: it shows once nothing is asked.
    node.channel
        .send(
            "terminal.state",
            json!({ "terminal": "t-02", "state": "done" }),
        )
        .unwrap();
    app.wait_for("text:Safe, press Allow").unwrap();
}

/// A finished agent's row says what it was for, not only that it is ready.
#[test]
fn a_done_row_says_the_line() {
    let node = Node::new();
    sessions(&node, &["claude · alpha", "claude · gamma"]);
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
        agent("t-03", "claude · gamma", "C:/p/gamma", "done"),
    ]));
    launchers(&node, false);
    let mut app = start(&node);
    app.wait_for("label:Tab claude · gamma").unwrap();
    node.wait_call(&mut app, "request:terminal.attach", |r| {
        r["terminal"] == "t-03"
    });
    title(&node, "t-03", "✳ Refund partial captures");
    app.press(&bar_icon(&app, BELL)).unwrap();
    app.wait_for("text:NEEDS YOU").unwrap();
    app.wait_for("text:Refund partial captures · gamma")
        .unwrap();
    assert!(app.screen().id("text:/Ready for you.* gamma/").is_err());
}

/// A waiting session with no tab open: a press on its row opens it, as Next session that needs you does; the centre
/// does not stay on the session that was in front.
#[test]
fn a_row_of_a_session_with_no_tab_opens_it() {
    let node = Node::new();
    sessions(&node, &["claude · alpha", "claude · beta"]);
    // Kept by the node from before this start (`started` before the window's clock): neither opens a tab by itself.
    let kept = |mut t: Value| (t["started"] = json!(-1), t).1;
    node.terminals(json!([
        kept(agent("t-01", "claude · alpha", "C:/p/alpha", "running")),
        kept(asking("t-02", "claude · beta", "C:/p/beta", 3))
    ]));
    // Only alpha has a tab.
    node.channel.handle("orrery.tabs", |call| {
        call.resolve(
            json!({ "tabs": [{ "panes": ["claude · alpha"], "shown": true }], "dropped": [] }),
        )
    });
    launchers(&node, false);
    let mut app = start(&node);
    app.wait_for("label:Pane claude · alpha").unwrap();
    assert!(
        app.screen().id("label:Pane claude · beta").is_err(),
        "beta had a pane from the start"
    );
    app.press(&bar_icon(&app, BELL)).unwrap();
    app.wait_for("text:NEEDS YOU").unwrap();
    app.press(&format!("text:{ASKED}")).unwrap();
    app.wait_for_gone("text:NEEDS YOU", GONE).unwrap();
    app.wait_for("label:Pane claude · beta").unwrap();
}

/// Esc closes the list also when the terminal behind it kept the keys (board `#overlays`): the program hears none of it.
#[test]
fn esc_typed_in_the_terminal_behind_closes_the_list() {
    let node = Node::new();
    two_with_ask(&node);
    launchers(&node, true);
    let mut app = opened(&node);
    app.type_text("id:term:t-01", "\x1b").unwrap();
    app.wait_for_gone("text:NEEDS YOU", GONE).unwrap();
    node.never(&mut app, "input", |d| d["text"] == "\x1b");
    // Closed: Esc is the program's again.
    app.type_text("id:term:t-01", "\x1b").unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["terminal"] == "t-01" && d["text"] == "\x1b"
    });
}
