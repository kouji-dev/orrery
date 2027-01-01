//! A line the person's agent writes (decision 0213), from the window's side: the moments it asks for one, the window not
//! seen, what a failure leaves, the folder's menu, and whose line it is. The order of a line and the moments themselves:
//! `ui/lines.test.ts`; the menu's items by state: `ui/menus.test.ts`; what is sent to the agent is the host's.

use crate::common;
use crate::common::sessions as store;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use nsh_core::platform::Lifecycle;
use nsh_engine::HostCall;
use nsh_testing::Headless;
use serde_json::{Value, json};
use store::*;

type Asked = Arc<Mutex<Vec<Value>>>;

/// Two Claude Code sessions, api and web, at work in payments; `writes` as `orrery.about` has it. Every
/// `orrery.lineWrite` is kept, answered with `answer`; the store lists what `row` adds to payments and `mine` to api.
fn opened(writes: Value, answer: Value, row: Value, mine: Value) -> (Node, Store, Asked, Headless) {
    opened_with(true, writes, answer, row, mine)
}
/// `asks`: Claude Code's launcher says how to ask it.
fn opened_with(
    asks: bool,
    writes: Value,
    answer: Value,
    row: Value,
    mine: Value,
) -> (Node, Store, Asked, Headless) {
    let node = Node::new();
    let mut claude = json!({ "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "resume": ["--resume", "{session}"], "glyph": "C", "color": "#d97757", "found": true });
    if asks {
        claude["asks"] = json!(true);
    }
    node.answer("launchers", json!([claude]));
    let on = !writes.is_null();
    let mut a = about();
    a["writes"] = writes;
    node.answer("about", a);
    node.terminals(json!([
        agent("t-01", "api", "C:/Users/me/code/pay", "working"),
        agent("t-02", "web", "C:/Users/me/code/pay", "working"),
    ]));
    let with = |mut v: Value, more: Value| {
        v.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        v
    };
    let store = Store::new(
        &node,
        json!([with(
            json!({ "name": "payments", "open": true, "shown": true }),
            row
        )]),
        json!([
            with(json!({ "id": "s-api", "name": "api", "folder": "payments", "dir": "C:/Users/me/code/pay", "run": "claude" }), mine),
            { "id": "s-web", "name": "web", "folder": "payments", "dir": "C:/Users/me/code/pay", "run": "claude" },
        ]),
    );
    let asked: Asked = Arc::default();
    let log = Arc::clone(&asked);
    node.channel.handle("orrery.lineWrite", move |call| {
        log.lock().unwrap().push(call.data().clone());
        call.resolve(answer.clone());
    });
    node.channel.handle("orrery.ask.status", move |call| {
        call.resolve(json!({ "on": on, "agent": on.then_some("claude"), "lines": "finish", "tiers": {}, "candidates": [
            { "id": "claude", "title": "Claude Code", "canAsk": true, "checked": true, "installed": true, "ready": "yes", "sendsTo": "Anthropic" },
        ] }));
    });
    let mut app = start_desktop(&node);
    app.wait_for("label:Pane api").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    (node, store, asked, app)
}

fn state(app: &mut Headless, terminal: &str, state: &str, ask: Value) {
    app.send_host_event(
        "terminal.state",
        json!({ "terminal": terminal, "state": state, "ask": ask }),
    )
    .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
}
fn heard(asked: &Asked) -> Vec<Value> {
    std::mem::take(&mut *asked.lock().unwrap())
}
fn api(when: &str) -> Value {
    json!({ "session": "s-api", "terminal": "t-01", "machine": orrery_app::machines::LOCAL, "when": when })
}
fn payments(when: &str) -> Value {
    json!({ "folder": "payments", "when": when })
}

#[test]
fn a_finish_asks_for_the_session_and_once_for_its_folder() {
    let (_node, _store, asked, mut app) = opened(
        json!("finish"),
        json!({ "kept": true }),
        json!({}),
        json!({}),
    );
    assert_eq!(heard(&asked), [] as [Value; 0], "as the window found it");
    state(&mut app, "t-01", "done", Value::Null);
    assert_eq!(heard(&asked), [api("finish"), payments("finish")]);
    state(&mut app, "t-01", "working", Value::Null);
    // A question with words of its own is no moment; one with none is.
    state(
        &mut app,
        "t-01",
        "needs-you",
        json!({ "id": 3, "kind": "permission", "text": "Run rm?" }),
    );
    assert_eq!(heard(&asked), [] as [Value; 0]);
    state(&mut app, "t-01", "working", Value::Null);
    state(&mut app, "t-01", "needs-you", Value::Null);
    assert_eq!(heard(&asked), [api("finish")], "the folder is asked once");
}

/// Ten finishes nobody saw are one question for each session.
#[test]
fn nothing_is_asked_while_hidden_and_once_when_shown() {
    let (_node, _store, asked, mut app) = opened(
        json!("finish"),
        json!({ "kept": true }),
        json!({ "description": "Card payments" }),
        json!({}),
    );
    app.set_environment("window hidden", |e| e.lifecycle = Lifecycle::Background)
        .unwrap();
    for _ in 0..3 {
        state(&mut app, "t-01", "done", Value::Null);
        state(&mut app, "t-01", "working", Value::Null);
    }
    state(&mut app, "t-02", "done", Value::Null);
    assert_eq!(heard(&asked), [] as [Value; 0]);
    app.set_environment("window shown", |e| e.lifecycle = Lifecycle::Active)
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let got: Vec<Value> = heard(&asked).iter().map(|d| d["session"].clone()).collect();
    assert_eq!(
        got,
        ["s-api", "s-web"],
        "one each, no folder: it is described"
    );
}

/// Nothing on, `never`, this folder's own no, a line or a repository's row: the host is not called.
#[test]
fn no_call_is_made_where_none_may_be() {
    for (writes, row, mine) in [
        (json!(null), json!({}), json!({})),
        (json!("never"), json!({}), json!({})),
        (json!("finish"), json!({ "ask": false }), json!({})),
        (
            json!("finish"),
            json!({ "description": "Card payments" }),
            json!({ "line": "Rework refunds" }),
        ),
        (
            json!("finish"),
            json!({ "workspace": true }),
            json!({ "workspace": true }),
        ),
    ] {
        let (_node, _store, asked, mut app) =
            opened(writes.clone(), json!({ "kept": true }), row.clone(), mine);
        state(&mut app, "t-01", "done", Value::Null);
        assert_eq!(heard(&asked), [] as [Value; 0], "{writes} {row}");
    }
}

/// By itself a failure says nothing; from the menu it says why, with the fix. The line stays either way.
#[test]
fn a_failed_line_leaves_the_one_there_was() {
    let refused = json!({ "refused": { "code": "signed_out", "why": "Claude Code is signed out", "fix": "In a terminal: claude auth login" } });
    let (_node, _store, asked, mut app) = opened(
        json!("finish"),
        refused,
        json!({ "written": "Card payments and refunds", "writtenBy": "Claude Code" }),
        json!({}),
    );
    app.wait_for("id:rail >> text:Card payments and refunds")
        .unwrap();
    state(&mut app, "t-01", "done", Value::Null);
    assert_eq!(heard(&asked), [api("finish")], "the folder has its line");
    assert!(app.screen().id("text:/signed out/").is_err());
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Describe it with your agent")
        .unwrap();
    app.wait_for(
        "text:✗ No description for payments: Claude Code is signed out. In a terminal: claude auth login",
    )
    .unwrap();
    assert_eq!(heard(&asked), [payments("menu")]);
    app.wait_for("id:rail >> text:Card payments and refunds")
        .unwrap();
}

/// The answer is put on its row: the list is not read again for it.
#[test]
fn describe_it_says_who_is_asked_and_the_line_comes() {
    let (_node, store, _asked, mut app) = opened(
        json!("never"),
        json!({ "text": "Refunds and retries", "by": "Claude Code" }),
        json!({}),
        json!({}),
    );
    let read = store.calls("sessions").len();
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Describe it with your agent")
        .unwrap();
    app.wait_for("text:Asking Claude Code to describe payments…")
        .unwrap();
    app.wait_for("id:rail >> text:Refunds and retries").unwrap();
    app.hover("id:rail >> text:payments").unwrap();
    app.wait_for("text:/^payments\\s+Refunds and retries\\s+Written by Claude Code$/")
        .unwrap();
    assert_eq!(store.calls("sessions").len(), read);
}

/// Nothing is sent or written before the yes; the yes writes when, who, then the switch, and the folder pressed is
/// described with no second press. From a menu it starts on Only when I ask.
#[test]
fn the_first_press_asks_and_the_yes_describes() {
    let (node, _store, asked, mut app) = opened(
        json!(null),
        json!({ "text": "Refunds and retries", "by": "Claude Code" }),
        json!({}),
        json!({}),
    );
    let title = "text:Let Claude Code describe folders and sessions?";
    let press = |app: &mut Headless| {
        app.right_click("id:rail >> text:payments").unwrap();
        app.press("id:menu >> label:Describe it with your agent…")
            .unwrap();
        app.wait_for(title).unwrap();
        app.wait_for("text:Only when I ask").unwrap();
    };
    press(&mut app);
    app.press("text:Cancel").unwrap();
    app.wait_for_gone(title, GONE).unwrap();
    press(&mut app);
    app.press_key("escape").unwrap();
    app.wait_for_gone(title, GONE).unwrap();
    node.never(&mut app, "setting", |_| true);
    assert_eq!(heard(&asked), [] as [Value; 0]);

    press(&mut app);
    let mut a = about();
    a["writes"] = json!("never");
    node.answer("about", a);
    app.press("text:Use Claude Code").unwrap();
    app.wait_for("id:rail >> text:Refunds and retries").unwrap();
    assert_eq!(heard(&asked), [payments("menu")]);
    let wrote: Vec<(Value, Value)> = node
        .calls("setting")
        .iter()
        .map(|d| (d["key"][2].clone(), d["value"].clone()))
        .collect();
    assert_eq!(
        wrote,
        [
            (json!("lines"), json!("never")),
            (json!("agent"), json!("claude")),
            (json!("on"), json!("true"))
        ]
    );
}

/// The yes was given in another window, or `about` did not answer yet: described at once, and no switch is written over.
#[test]
fn a_yes_already_given_is_not_asked_again() {
    let (node, _store, asked, mut app) = opened(
        json!(null),
        json!({ "text": "Refunds and retries", "by": "Claude Code" }),
        json!({}),
        json!({}),
    );
    node.channel.handle("orrery.ask.status", |call| {
        call.resolve(json!({ "on": true, "agent": "claude", "lines": "finish", "tiers": {}, "candidates": [
            { "id": "claude", "title": "Claude Code", "canAsk": true, "checked": true, "installed": true, "ready": "yes", "sendsTo": "Anthropic" },
        ] }));
    });
    let mut a = about();
    a["writes"] = json!("finish");
    node.answer("about", a);
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Describe it with your agent…")
        .unwrap();
    app.wait_for("id:rail >> text:Refunds and retries").unwrap();
    assert_eq!(heard(&asked), [payments("menu")]);
    assert!(
        app.screen()
            .id("text:Let Claude Code describe folders and sessions?")
            .is_err()
    );
    node.never(&mut app, "setting", |_| true);
}

/// The settings cannot be read after the yes: the answer, paid for, still shows, and the failure is said with its fix.
#[test]
fn an_answer_is_kept_when_the_settings_cannot_be_read_after_the_yes() {
    let (node, _store, asked, mut app) = opened(
        json!(null),
        json!({ "text": "Refunds and retries", "by": "Claude Code" }),
        json!({}),
        json!({}),
    );
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Describe it with your agent…")
        .unwrap();
    app.wait_for("text:Use Claude Code").unwrap();
    node.on("about", |_| {
        Err(refused("config-ade.toml is locked", "Close what holds it"))
    });
    app.press("text:Use Claude Code").unwrap();
    app.wait_for("id:rail >> text:Refunds and retries").unwrap();
    app.wait_for("text:/config-ade.toml is locked. Close what holds it/")
        .unwrap();
    assert_eq!(heard(&asked), [payments("menu")]);
}

/// The agent asked is on the usual account: a session on an added one says so in its menu.
#[test]
fn a_session_on_another_account_is_not_offered() {
    let (_node, _store, _asked, mut app) = opened(
        json!("never"),
        json!({ "kept": true }),
        json!({}),
        json!({ "account": "Work" }),
    );
    app.right_click("id:tabstrip >> label:Tab api").unwrap();
    app.wait_for("id:menu >> text:on another account").unwrap();
}

#[test]
fn no_item_where_no_agent_can_be_asked() {
    let (_node, _store, _asked, mut app) =
        opened_with(false, json!(null), json!(null), json!({}), json!({}));
    app.right_click("id:rail >> text:payments").unwrap();
    app.wait_for("id:menu >> label:Description…").unwrap();
    assert!(app.screen().id("id:menu >> text:/your agent/").is_err());
}

/// A session, from its tab's menu: the host gets its terminal, and what fails is said with its name.
#[test]
fn a_session_is_described_from_its_menu() {
    let (_node, _store, asked, mut app) = opened(
        json!("never"),
        json!({ "why": "its agent did not say what it was asked. Type a description from its tab's menu" }),
        json!({}),
        json!({}),
    );
    app.right_click("id:tabstrip >> label:Tab api").unwrap();
    app.press("id:menu >> label:Describe it with your agent")
        .unwrap();
    app.wait_for("text:/^✗ No description for api: its agent did not say/")
        .unwrap();
    assert_eq!(heard(&asked), [api("menu")]);
}

/// Every session of forty that finished unseen, one question at a time: the next waits for the answer. The keys work
/// meanwhile, a new moment is not held up, and each answer changes its own row.
#[test]
fn forty_due_lines_are_asked_one_after_the_other() {
    let node = Node::new();
    let mut a = about();
    a["writes"] = json!("finish");
    node.answer("about", a);
    let name = |n: usize| format!("s{n:02}");
    let term = |n: usize| format!("t-{n:02}");
    node.terminals(Value::from(
        (0..40)
            .map(|n| agent(&term(n), &name(n), "C:/Users/me/code/pay", "working"))
            .collect::<Vec<_>>(),
    ));
    let rows: Vec<Value> = (0..40)
        .map(|n| json!({ "id": format!("s-{n:02}"), "name": name(n), "folder": "payments", "run": "claude" }))
        .collect();
    let store = Store::new(
        &node,
        json!([{ "name": "payments", "open": true, "shown": true, "description": "Card payments" }]),
        json!(rows),
    );
    let held: Arc<Mutex<Vec<HostCall>>> = Arc::default();
    let h = Arc::clone(&held);
    node.channel
        .handle("orrery.lineWrite", move |call| h.lock().unwrap().push(call));
    let mut app = start_desktop(&node);
    app.wait_for("text:/40 sessions/").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let read = store.calls("sessions").len();
    app.set_environment("window hidden", |e| e.lifecycle = Lifecycle::Background)
        .unwrap();
    for n in 0..40 {
        app.send_host_event(
            "terminal.state",
            json!({ "terminal": term(n), "state": "done" }),
        )
        .unwrap();
    }
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(held.lock().unwrap().is_empty());
    app.set_environment("window shown", |e| e.lifecycle = Lifecycle::Active)
        .unwrap();
    let next = |app: &mut Headless| {
        for _ in 0..100 {
            app.wait(Duration::from_millis(20)).unwrap();
            let mut open = held.lock().unwrap();
            assert!(open.len() < 2, "{} at once", open.len());
            if let Some(call) = open.pop() {
                return call;
            }
        }
        panic!("the next one was not asked");
    };
    let first = next(&mut app);
    // While it waits: Go to opens on its key and closes on Esc.
    app.send_host_event("leader", json!({ "key": "f" }))
        .unwrap();
    let field = "text:Go to a session, a folder, a view, a command or a file";
    app.wait_for(field).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(field, GONE).unwrap();
    // A session that finishes now has its own turn, the first still open.
    state(&mut app, "t-39", "working", Value::Null);
    state(&mut app, "t-39", "done", Value::Null);
    let own = next(&mut app);
    assert_eq!(own.data()["terminal"], "t-39");
    own.resolve(json!({ "kept": true, "why": "nothing was said since its line was written" }));
    let mut asked = vec![first.data()["terminal"].clone()];
    first.resolve(json!({ "text": "Line of the first" }));
    for _ in 1..40 {
        let call = next(&mut app);
        asked.push(call.data()["terminal"].clone());
        call.resolve(json!({ "text": "A line", "by": "Claude Code" }));
    }
    asked.sort_by_key(|t| t.as_str().unwrap().to_owned());
    asked.dedup();
    assert_eq!(asked.len(), 40, "each once: {asked:?}");
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(held.lock().unwrap().is_empty(), "and no more");
    assert_eq!(
        store.calls("sessions").len(),
        read,
        "no list was read for them"
    );
}

/// Nobody was asked: the folder's turn is not spent.
#[test]
fn a_folder_refused_as_busy_is_asked_at_the_next_moment() {
    let busy = json!({ "refused": { "code": "busy", "why": "your agent has enough questions", "fix": "Try again in a minute" } });
    let (_node, _store, asked, mut app) = opened(json!("finish"), busy, json!({}), json!({}));
    for _ in 0..2 {
        state(&mut app, "t-01", "done", Value::Null);
        assert_eq!(heard(&asked), [api("finish"), payments("finish")]);
        state(&mut app, "t-01", "working", Value::Null);
    }
}

/// Turned off, the written lines go at once; turned on, they come back.
#[test]
fn turning_it_off_hides_the_lines_and_on_brings_them_back() {
    let line = json!({ "written": "Card payments and refunds", "writtenBy": "Claude Code" });
    let (node, _store, _asked, mut app) =
        opened(json!("finish"), json!({ "kept": true }), line, json!({}));
    let shown = "id:rail >> text:Card payments and refunds";
    app.wait_for(shown).unwrap();
    // As the host lists them: no written line while it is off.
    for (writes, row) in [
        (
            json!(null),
            json!({ "name": "payments", "open": true, "shown": true }),
        ),
        (
            json!("finish"),
            json!({ "name": "payments", "open": true, "shown": true, "written": "Card payments and refunds" }),
        ),
    ] {
        let mut a = about();
        a["writes"] = writes.clone();
        node.answer("about", a);
        node.channel.handle("orrery.sessions", move |call| {
            call.resolve(json!({
                "folders": [row], "sessions": [{ "id": "s-api", "name": "api", "folder": "payments", "run": "claude" }],
                "shells": [], "shell": null, "home": "C:/Users/me", "found": [],
            }));
        });
        node.channel
            .send("config.changed", json!({ "unknown": [] }))
            .unwrap();
        if writes.is_null() {
            app.wait_for_gone(shown, GONE).unwrap();
        } else {
            app.wait_for(shown).unwrap();
        }
    }
}

#[test]
fn descriptions_by_your_agent_are_turned_off_for_one_folder() {
    let (node, _store, _asked, mut app) = opened(
        json!("finish"),
        json!({ "kept": true }),
        json!({}),
        json!({}),
    );
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Descriptions by your agent")
        .unwrap();
    let set = node.wait_call(&mut app, "setting", |_| true);
    assert_eq!(
        set,
        json!({ "key": ["folders", "payments", "ask"], "value": "false" })
    );
}

/// In the header and under the tab, with whose it is; never beside a question, nor for a terminal it is not about.
#[test]
fn a_written_line_says_whose_it_is_and_never_stands_beside_a_question() {
    let line = |at: &str| json!({ "written": "Retries wait longer", "writtenBy": "claude", "writtenAt": at });
    let (_node, _store, _asked, mut app) =
        opened(json!("never"), json!(null), json!({}), line("t-01"));
    app.wait_for("text:Retries wait longer").unwrap();
    app.hover("id:tabstrip >> label:Tab api").unwrap();
    app.wait_for("text:/^api\\s+Retries wait longer\\s+Written by Claude Code$/")
        .unwrap();
    app.hover("id:rail >> text:payments").unwrap();
    state(
        &mut app,
        "t-01",
        "needs-you",
        json!({ "id": 3, "kind": "permission", "text": "Run rm?" }),
    );
    app.wait_for_gone("text:/Retries wait longer/", GONE)
        .unwrap();
    let (_node, _store, _asked, app) = opened(json!("never"), json!(null), json!({}), line("t-00"));
    assert!(app.screen().id("text:/Retries wait longer/").is_err());
}
