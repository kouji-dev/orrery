//! Comments in the shell (decision 0217, proposed; boards `#comments-*`) over a fake host that keeps them
//! (`orrery.threads`, as `app/src/threads.rs` answers it): the box a view asks for, the list of every session and the
//! one of a session, a thread's card, Send, Resolve, and what a window says when a file does not read. The circle a
//! view draws is `file_comments.rs`'s and `files_changes.rs`'s.

use crate::common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use nsh_engine::HostCall;
use nsh_testing::Headless;
use serde_json::{Value, json};

const PASTE: &str = "\u{1b}[?2004h";
const BAR: &str = "label:Comments";
const CARD: &str = "label:Comment thread";
const LIST: &str = "label:Comments list";

/// The host's comments: what `list` answers, and every call but that one, in order.
#[derive(Clone, Default)]
struct Kept {
    state: Arc<Mutex<Value>>,
    calls: Arc<Mutex<Vec<Value>>>,
    /// What `compose` answers, one after the other; the last one stays.
    messages: Arc<Mutex<Vec<Value>>>,
    /// The op whose calls wait for [`Self::release`], and those that wait.
    hold: Arc<Mutex<Option<&'static str>>>,
    held: Arc<Mutex<Vec<HostCall>>>,
}

fn comment(id: &str, at: u64, text: &str, sent: bool) -> Value {
    json!({ "id": id, "by": { "kind": "person" }, "at": at, "text": text,
            "sent": if sent { json!([{ "to": "s-1", "at": at }]) } else { json!([]) } })
}
fn thread(id: &str, file: &str, line: u32, comments: Value) -> Value {
    json!({ "id": id, "state": "open", "at": 1, "comments": comments,
            "place": { "file": file, "lines": [line, line], "side": "new", "quote": "  retries?: number" } })
}
/// One session's row of `list`; the shell counts for itself.
fn entry(session: &str, name: &str, listed: bool, threads: Value) -> Value {
    json!({ "session": session, "name": name, "listed": listed, "open": 0, "toSend": 0, "newest": 0, "threads": threads })
}
fn message(text: &str, ids: &[&str], left: u32) -> Value {
    json!({ "text": text, "comments": ids, "threads": ids.len(), "left": left })
}

impl Kept {
    fn serve(node: &Node, sessions: Value, problems: Value, left: Value) -> Self {
        let kept = Kept {
            state: Arc::new(Mutex::new(
                json!({ "sessions": sessions, "problems": problems, "left": left }),
            )),
            ..Kept::default()
        };
        let me = kept.clone();
        node.channel.handle("orrery.threads", move |call| {
            let d = call.data().clone();
            if d["op"] == "list" {
                return call.resolve(me.state.lock().unwrap().clone());
            }
            me.calls.lock().unwrap().push(d.clone());
            if me.hold.lock().unwrap().is_some_and(|op| d["op"] == op) {
                return me.held.lock().unwrap().push(call);
            }
            call.resolve(match d["op"].as_str().unwrap_or_default() {
                "write" => {
                    json!({ "thread": d["thread"].as_str().unwrap_or("c-new"), "comment": "k-new" })
                }
                "compose" => {
                    let mut all = me.messages.lock().unwrap();
                    if all.len() > 1 {
                        all.remove(0)
                    } else {
                        all[0].clone()
                    }
                }
                "resolve" => {
                    json!({ "state": if d["open"] == true { "open" } else { "resolved" } })
                }
                "clear" => json!({ "gone": [] }),
                _ => json!({}),
            });
        });
        kept
    }
    /// Answers the one call held, and holds no other.
    fn release(&self, answer: Value) {
        *self.hold.lock().unwrap() = None;
        self.held
            .lock()
            .unwrap()
            .pop()
            .expect("a call waits")
            .resolve(answer);
    }
    fn count(&self, op: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c["op"] == op)
            .count()
    }
    fn wait(&self, app: &mut Headless, op: &str) -> Value {
        for _ in 0..100 {
            if let Some(v) = self.calls.lock().unwrap().iter().find(|c| c["op"] == op) {
                return v.clone();
            }
            app.wait(Duration::from_millis(50)).unwrap();
        }
        panic!("no `{op}`: {:?}", self.calls.lock().unwrap());
    }
}

/// Two sessions: checkout-fix (`s-1`, its agent running unless `stopped`) in front, refunds-api (`s-2`) stopped.
fn window(threads: Value, stopped: bool) -> (Node, Kept, Headless) {
    window_with(threads, json!([]), json!([]), stopped)
}
fn window_with(
    threads: Value,
    problems: Value,
    left: Value,
    stopped: bool,
) -> (Node, Kept, Headless) {
    let node = Node::new();
    let kept = Kept::serve(&node, threads, problems, left);
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": [
            { "id": "s-1", "name": "checkout-fix", "folder": "home", "dir": "C:/p/shop", "run": "claude" },
            { "id": "s-2", "name": "refunds-api", "folder": "home", "dir": "C:/p/refunds", "run": "claude" },
        ], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.answer(
        "viewCommands",
        json!([{ "key": "files:tree", "ext": "files", "name": "open-file" }]),
    );
    if !stopped {
        node.terminals(json!([agent(
            "t-01",
            "checkout-fix",
            "C:/p/shop",
            "running"
        )]));
    }
    let mut app = start_desktop(&node);
    if stopped {
        app.wait(Duration::from_millis(600)).unwrap();
    } else {
        node.wait_call(&mut app, "request", |d| {
            d["t"] == "terminal.attach" && d["terminal"] == "t-01"
        });
        app.send_host_event(
            "terminal.output",
            json!({ "terminal": "t-01", "seq": 1, "text": format!("{PASTE}$ ") }),
        )
        .unwrap();
        app.wait(Duration::from_millis(300)).unwrap();
    }
    (node, kept, app)
}

/// A view's ask, as the host hands it on.
fn ask(app: &mut Headless, what: &str, id: &str, args: Value) {
    app.send_host_event(
        "view.ask",
        json!({ "key": "changes:changes", "ext": "changes", "id": id, "ask": "threads", "what": what, "args": args }),
    )
    .unwrap();
}
fn changed(app: &mut Headless, session: &str, threads: Value, gone: Value) {
    app.send_host_event(
        "threads.changed",
        json!({ "session": session, "threads": threads, "gone": gone }),
    )
    .unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
}
fn gone(app: &mut Headless, selector: &str) {
    for _ in 0..60 {
        if app.screen().id(selector).is_err() {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("`{selector}` is still there");
}
/// What the field holds.
fn typed(app: &Headless, field: &str) -> String {
    app.screen()
        .input_text(field)
        .unwrap()
        .unwrap_or_default()
        .to_owned()
}
fn open_list(app: &mut Headless) {
    app.wait_for(BAR).unwrap();
    app.press(BAR).unwrap();
    app.wait_for(LIST).unwrap();
}

#[test]
fn nothing_shows_while_no_comment_exists() {
    let (_node, _kept, mut app) = window(json!([]), false);
    app.wait(Duration::from_millis(400)).unwrap();
    assert!(app.screen().id(BAR).is_err());
    assert!(app.screen().id("label:Comments of this session").is_err());
}

/// The box a view asked for takes the keys from that view, writes with its place and where it came from, answers the
/// view and gives the keys back.
#[test]
fn a_comment_from_changes_shows_in_both_lists() {
    let (node, kept, mut app) = window(json!([]), false);
    let place = json!({ "file": "src/cart.ts", "lines": [40, 40], "side": "new", "quote": "  retries?: number" });
    ask(
        &mut app,
        "write",
        "a1",
        json!({ "session": "s-1", "place": place, "at": { "x": 10, "y": 20 } }),
    );
    app.wait_for("text:Comment on cart.ts · line 40").unwrap();
    node.wait_call(&mut app, "viewFocus", |d| d["key"].is_null());
    app.type_text("label:Your comment", "This must stay optional.")
        .unwrap();
    app.press("text:Comment").unwrap();
    let wrote = kept.wait(&mut app, "write");
    assert_eq!(
        (
            &wrote["session"],
            &wrote["place"],
            &wrote["text"],
            &wrote["via"]
        ),
        (
            &json!("s-1"),
            &place,
            &json!("This must stay optional."),
            &json!("changes")
        )
    );
    let a = node.wait_call(&mut app, "answer", |d| d["id"] == "a1");
    assert_eq!(
        (&a["ok"], &a["value"]["thread"]),
        (&json!(true), &json!("c-new"))
    );
    node.wait_call(&mut app, "viewFocus", |d| d["key"] == "changes:changes");

    changed(
        &mut app,
        "s-1",
        json!([thread(
            "c-new",
            "src/cart.ts",
            40,
            json!([comment("k-1", 9, "This must stay optional.", false)])
        )]),
        json!([]),
    );
    open_list(&mut app);
    app.wait_for("text:This must stay optional.").unwrap();
    app.wait_for("text:1 to send").unwrap();
    app.press_key("escape").unwrap();
    gone(&mut app, LIST);
    app.press("label:Comments of this session").unwrap();
    app.wait_for(LIST).unwrap();
    app.wait_for("text:This must stay optional.").unwrap();
}

/// Esc answers the view that nothing was written, and the words come back at that place.
#[test]
fn words_not_written_come_back_at_their_place() {
    let (node, _kept, mut app) = window(json!([]), false);
    let args = json!({ "session": "s-1", "place": { "file": "a.ts", "lines": [3, 3] }, "at": { "x": 10, "y": 20 } });
    ask(&mut app, "write", "a1", args.clone());
    app.wait_for("label:Your comment").unwrap();
    app.type_text("label:Your comment", "half a thought")
        .unwrap();
    app.press_key("escape").unwrap();
    let a = node.wait_call(&mut app, "answer", |d| d["id"] == "a1");
    assert_eq!((&a["ok"], &a["value"]), (&json!(true), &Value::Null));
    ask(&mut app, "write", "a2", args);
    app.wait_for("label:Your comment").unwrap();
    assert_eq!(typed(&app, "label:Your comment"), "half a thought");
}

/// Exactly the comments that were in the message are marked, and the thread stays.
#[test]
fn send_marks_the_comments_and_the_thread_stays() {
    let one = |sent| {
        thread(
            "c-1",
            "src/cart.ts",
            40,
            json!([comment("k-1", 9, "Keep it.", sent)]),
        )
    };
    let (node, kept, mut app) = window(
        json!([entry("s-1", "checkout-fix", true, json!([one(false)]))]),
        false,
    );
    *kept.messages.lock().unwrap() =
        vec![message("1 comment on your work.\n\nKeep it.", &["k-1"], 0)];
    open_list(&mut app);
    app.press("text:Send").unwrap();
    app.wait_for("text:Send 1 comment to checkout-fix?")
        .unwrap();
    assert!(app.screen().id("text:Always for Comments").is_err());
    settled(&mut app);
    app.press_key("enter").unwrap();
    let typed = node.wait_call(&mut app, "terminalSend", |_| true);
    assert!(
        typed["text"].as_str().unwrap().contains("Keep it."),
        "{typed}"
    );
    let sent = kept.wait(&mut app, "sent");
    assert_eq!(
        (&sent["session"], &sent["comments"], &sent["to"]),
        (&json!("s-1"), &json!(["k-1"]), &json!("s-1"))
    );
    changed(&mut app, "s-1", json!([one(true)]), json!([]));
    app.wait_for("text:Keep it.").unwrap();
    app.wait_for("text:all sent").unwrap();
}

/// One comment to send, for Orrery's own agent: it has no terminal, so it is started from the list and gets a turn.
/// `answer` is what its node says to that turn. The question has been answered with Enter.
fn sent_as_a_turn(answer: Result<Value, String>) -> (Node, Kept, Headless) {
    let node = Node::new();
    let kept = Kept::serve(
        &node,
        json!([entry(
            "s-1",
            "own",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, "Keep it.", false)])
            )])
        )]),
        json!([]),
        json!([]),
    );
    *kept.messages.lock().unwrap() =
        vec![message("1 comment on your work.\n\nKeep it.", &["k-1"], 0)];
    node.answer(
        "launchers",
        json!([{ "ext": "orrery", "id": "orrery", "title": "Orrery", "command": "orrery", "args": [], "found": true }]),
    );
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(
            json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": [
            { "id": "s-1", "name": "own", "folder": "home", "dir": "C:/p/shop", "run": "orrery" },
        ], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }),
        )
    });
    node.on("session.send", move |_| answer.clone());
    let mut app = start_desktop(&node);
    open_list(&mut app);
    app.press(&format!("{LIST} >> text:Start")).unwrap();
    node.wait_call(&mut app, "session.open", |_| true);
    app.wait_for("id:tabstrip >> label:idle").unwrap();
    if app.screen().id(LIST).is_err() {
        open_list(&mut app);
    }
    app.press(&format!("{LIST} >> text:Send")).unwrap();
    app.wait_for("text:Send 1 comment to own?").unwrap();
    settled(&mut app);
    app.press_key("enter").unwrap();
    let turn = node.wait_call(&mut app, "session.send", |_| true);
    assert_eq!(turn["request"]["t"], "turn.submit");
    assert_eq!(
        turn["request"]["input"]["text"],
        "1 comment on your work.\n\nKeep it."
    );
    (node, kept, app)
}

#[test]
fn orrerys_own_agent_gets_them_as_a_turn() {
    let (node, kept, mut app) = sent_as_a_turn(Ok(json!({})));
    assert_eq!(kept.wait(&mut app, "sent")["comments"], json!(["k-1"]));
    assert!(node.calls("terminalSend").is_empty());
}

/// Its node said no: nothing is marked, and the window says why.
#[test]
fn a_turn_that_is_refused_leaves_them_to_send() {
    let (_node, kept, mut app) = sent_as_a_turn(Err(
        json!({ "error": "this tab has no session" }).to_string()
    ));
    // In the list itself: the strip's line is short, and under it.
    if app.screen().id(LIST).is_err() {
        open_list(&mut app);
    }
    app.wait_for(&format!(
        "{LIST} >> text:/^Not sent: .*this tab has no session/"
    ))
    .unwrap();
    assert_eq!(kept.count("sent"), 0);
}

/// A second press while the first message is still being read asks nothing and types nothing twice.
#[test]
fn one_send_at_a_time_for_a_session() {
    let (node, kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, "Keep it.", false)])
            )])
        )]),
        false,
    );
    *kept.messages.lock().unwrap() = vec![message("Keep it.", &["k-1"], 0)];
    *kept.hold.lock().unwrap() = Some("compose");
    open_list(&mut app);
    app.press("text:Send").unwrap();
    kept.wait(&mut app, "compose");
    app.press("text:Send").unwrap();
    app.wait_for("text:/A send to checkout-fix is on its way/")
        .unwrap();
    assert_eq!(kept.count("compose"), 1);
    kept.release(message("Keep it.", &["k-1"], 0));
    app.wait_for("text:Send 1 comment to checkout-fix?")
        .unwrap();
    settled(&mut app);
    // Declined, so it is over: the next press asks again.
    app.press("text:Cancel").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    if app.screen().id(LIST).is_err() {
        open_list(&mut app);
    }
    app.press("text:Send").unwrap();
    app.wait_for("text:Send 1 comment to checkout-fix?")
        .unwrap();
    assert!(node.calls("terminalSend").is_empty());
}

#[test]
fn words_typed_while_a_reply_is_on_its_way_stay() {
    let (_node, kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, "Keep it.", true)])
            )])
        )]),
        false,
    );
    ask(
        &mut app,
        "open",
        "a1",
        json!({ "session": "s-1", "thread": "c-1" }),
    );
    app.wait_for("label:Your reply").unwrap();
    *kept.hold.lock().unwrap() = Some("write");
    app.type_text("label:Your reply", "First").unwrap();
    app.press("text:Reply").unwrap();
    assert_eq!(kept.wait(&mut app, "write")["text"], "First");
    app.type_text("label:Your reply", " and more").unwrap();
    kept.release(json!({ "thread": "c-1", "comment": "k-2" }));
    app.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(typed(&app, "label:Your reply"), "First and more");
    // Nothing typed meanwhile: the field is empty again.
    app.press("text:Reply").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(typed(&app, "label:Your reply"), "");
}

#[test]
fn a_comment_not_sent_in_a_resolved_thread_says_so_and_does_not_change() {
    let mut t = thread(
        "c-1",
        "a.ts",
        1,
        json!([comment("k-1", 9, "Keep it.", false)]),
    );
    t["state"] = json!("resolved");
    let open = thread(
        "c-2",
        "b.ts",
        1,
        json!([comment("k-2", 5, "And that.", true)]),
    );
    let (_node, _kept, mut app) = window(
        json!([entry("s-1", "checkout-fix", true, json!([t, open]))]),
        false,
    );
    open_list(&mut app);
    app.wait_for("text:none to send").unwrap();
    app.press_key("escape").unwrap();
    ask(
        &mut app,
        "open",
        "a1",
        json!({ "session": "s-1", "thread": "c-1" }),
    );
    app.wait_for("text:not sent").unwrap();
    assert!(app.screen().id("text:Edit").is_err());
    assert!(app.screen().id("text:to send").is_err());
}

/// Another comment came while the question stood: nothing is typed, and the question shows the message there is now.
#[test]
fn ids_changed_before_send_ask_again() {
    let (node, kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, "Keep it.", false)])
            )])
        )]),
        false,
    );
    *kept.messages.lock().unwrap() = vec![
        message("Keep it.", &["k-1"], 0),
        message("Keep it.\nAnd this.", &["k-1", "k-2"], 0),
    ];
    open_list(&mut app);
    app.press("text:Send").unwrap();
    app.wait_for("text:Send 1 comment to checkout-fix?")
        .unwrap();
    settled(&mut app);
    app.press_key("enter").unwrap();
    app.wait_for("text:Send 2 comments to checkout-fix?")
        .unwrap();
    assert!(node.calls("terminalSend").is_empty());
    settled(&mut app);
    app.press_key("enter").unwrap();
    kept.wait(&mut app, "sent");
    assert_eq!(node.calls("terminalSend").len(), 1);
}

/// Enter opens the picked row, and is the button's that Tab went to.
#[test]
fn enter_on_a_focused_button_presses_it() {
    let (node, kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, "Keep it.", false)])
            )])
        )]),
        false,
    );
    *kept.messages.lock().unwrap() = vec![message("Keep it.", &["k-1"], 0)];
    app.wait_for("label:Comments of this session").unwrap();
    app.press("label:Comments of this session").unwrap();
    app.wait_for(LIST).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for(CARD).unwrap();
    // The views under it are cut to its shape: a square cut shows the window's ground at its corners.
    let menus = node.calls("menus").pop().unwrap();
    assert_eq!(
        menus["rects"][0]["round"],
        json!([12, 12, 12, 12]),
        "{menus}"
    );
    app.press_key("escape").unwrap();
    app.wait_for(LIST).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    // Tab goes to Send, the first button of the list.
    app.press_key("tab").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:Send 1 comment to checkout-fix?")
        .unwrap();
    assert!(app.screen().id(CARD).is_err(), "Send took it, not the row");
}

/// Whatever its words say: named, bare and by reference.
#[test]
fn a_link_shows_its_address_under_the_pointer() {
    let words = "See [getorrery.dev](https://evil.example/a), https://bare.example/b and [the notes][n].\n\n[n]: https://ref.example/c";
    let (_node, _kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, words, true)])
            )])
        )]),
        false,
    );
    ask(
        &mut app,
        "open",
        "a1",
        json!({ "session": "s-1", "thread": "c-1", "at": { "x": 10, "y": 20 } }),
    );
    app.wait_for(CARD).unwrap();
    for (link, address) in [
        ("getorrery.dev", "https://evil.example"),
        ("https://bare.example/b", "https://bare.example"),
        ("the notes", "https://ref.example"),
    ] {
        app.hover(&format!("text:{link}")).unwrap();
        app.wait(Duration::from_millis(1000)).unwrap();
        app.wait_for(&format!("text:{address}")).unwrap();
    }
}

#[test]
fn resolved_leaves_the_open_list_and_opens_again() {
    let one = |state: &str| {
        let mut t = thread(
            "c-1",
            "src/cart.ts",
            40,
            json!([comment("k-1", 9, "Keep it.", true)]),
        );
        t["state"] = json!(state);
        t
    };
    let other = thread(
        "c-2",
        "b.ts",
        2,
        json!([comment("k-2", 5, "And that.", true)]),
    );
    let (_node, kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([one("open"), other])
        )]),
        false,
    );
    ask(
        &mut app,
        "open",
        "a1",
        json!({ "session": "s-1", "thread": "c-1", "at": { "x": 10, "y": 20 } }),
    );
    app.wait_for(CARD).unwrap();
    app.press("text:Resolve").unwrap();
    assert_eq!(kept.wait(&mut app, "resolve")["open"], false);
    changed(&mut app, "s-1", json!([one("resolved")]), json!([]));
    app.wait_for("text:Open again").unwrap();
    assert!(
        app.screen().id("label:Your reply").is_err(),
        "no reply to a resolved one"
    );
    app.press_key("escape").unwrap();
    gone(&mut app, CARD);
    open_list(&mut app);
    app.wait_for("text:And that.").unwrap();
    assert!(app.screen().id("text:Keep it.").is_err());
    app.press("text:Resolved 1").unwrap();
    app.wait_for("text:Keep it.").unwrap();
}

/// The session comes to the front, its file opens at the line, and the thread stands over them; Esc goes back.
#[test]
fn a_thread_pressed_in_the_top_list_shows_its_session_and_its_line() {
    let (node, _kept, mut app) = window(
        json!([entry(
            "s-2",
            "refunds-api",
            true,
            json!([thread(
                "c-9",
                "src/refund.ts",
                31,
                json!([comment("k-9", 9, "Say why.", true)])
            )])
        )]),
        false,
    );
    open_list(&mut app);
    app.press("text:Say why.").unwrap();
    app.wait_for(CARD).unwrap();
    let open = node.wait_call(&mut app, "viewCommand", |d| d["name"] == "open-file");
    assert_eq!(
        open["args"],
        json!(["C:/p/refunds/src/refund.ts", "C:/p/refunds", "31"])
    );
    app.wait_for("label:Pane refunds-api").unwrap();
    // The file's view is given the keys as it opens: a reply would be typed into the file. They wait for the end.
    app.send_host_event("view.focus", json!({ "key": "files:tree@9" }))
        .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(node.calls("viewFocus").last().unwrap()["key"], Value::Null);
    app.press_key("escape").unwrap();
    app.wait_for(LIST).unwrap();
    app.press_key("escape").unwrap();
    gone(&mut app, LIST);
    node.wait_call(&mut app, "viewFocus", |d| d["key"] == "files:tree@9");
}

/// A terminal is given the keys under the list (a thread's session shown): the view that had them may be hidden by now,
/// and what is typed next would go into its file.
#[test]
fn the_keys_never_go_back_to_a_view_that_lost_them_meanwhile() {
    let (node, _kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, "Keep it.", false)])
            )])
        )]),
        false,
    );
    let focus = |app: &mut Headless, key: Value| {
        app.send_host_event("view.focus", json!({ "key": key }))
            .unwrap();
        app.wait(Duration::from_millis(200)).unwrap();
    };
    focus(&mut app, json!("files:tree@9"));
    open_list(&mut app);
    focus(&mut app, Value::Null);
    app.press_key("escape").unwrap();
    gone(&mut app, LIST);
    app.wait(Duration::from_millis(200)).unwrap();
    let given = node.calls("viewFocus");
    assert!(given.iter().all(|d| d["key"].is_null()), "{given:?}");
    // Kept by the view all along: its again, also when the press that closes it is beside the list.
    focus(&mut app, json!("files:tree@9"));
    open_list(&mut app);
    app.press(&common::at(&app, 100.0, 600.0)).unwrap();
    gone(&mut app, LIST);
    node.wait_call(&mut app, "viewFocus", |d| d["key"] == "files:tree@9");
}

#[test]
fn a_stopped_session_offers_start_and_keeps_the_words() {
    let (node, kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, "Keep it.", false)])
            )])
        )]),
        true,
    );
    open_list(&mut app);
    app.wait_for("text:checkout-fix is stopped: start it, then send.")
        .unwrap();
    app.wait_for("text:Keep it.").unwrap();
    assert!(app.screen().id("text:Send").is_err());
    app.press(&format!("{LIST} >> text:Start")).unwrap();
    node.wait_call(&mut app, "request", |d| d["t"] == "terminal.open");
    assert!(kept.calls.lock().unwrap().is_empty());
}

/// A comment moved from Review whose file is not one of the session's keeps what it said of its place.
#[test]
fn a_place_known_by_its_words_alone_shows_them() {
    let mut t = thread(
        "c-1",
        "x",
        1,
        json!([comment("k-1", 10, "Split this", false)]),
    );
    t["place"] = json!({ "label": "old/notes.md after the title" });
    let (_node, _kept, mut app) = window(
        json!([entry("s-1", "checkout-fix", true, json!([t]))]),
        false,
    );
    open_list(&mut app);
    app.wait_for("text:/after the title/").unwrap();
}

/// A session can be named anything: the tag says who writes.
#[test]
fn a_session_named_you_still_reads_agent() {
    let mut said = comment("k-2", 10, "Yes, by the import.", false);
    said["by"] = json!({ "kind": "agent", "session": "s-gone", "name": "You", "agent": "claude" });
    let (_node, _kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, "Is it used?", true), said])
            )])
        )]),
        false,
    );
    ask(
        &mut app,
        "open",
        "a1",
        json!({ "session": "s-1", "thread": "c-1" }),
    );
    app.wait_for(CARD).unwrap();
    app.wait_for("text:Yes, by the import.").unwrap();
    app.wait_for("text:agent").unwrap();
}

/// No comment is open, and the button is there all the same: it is the only place that says it.
#[test]
fn a_damaged_file_shows_the_button() {
    let (_node, _kept, mut app) = window_with(json!([]), json!([]), json!([]), false);
    assert!(app.screen().id(BAR).is_err());
    app.send_host_event(
        "threads.changed",
        json!({ "session": null, "threads": [], "gone": [],
                "problems": [{ "path": "C:/Users/me/.orrery/state/threads/s-1.json", "why": "The comments of checkout-fix cannot be read (expected value): C:/Users/me/.orrery/state/threads/s-1.json", "fix": "Fix or move the file. Nothing is written over it" }],
                "left": [{ "name": "old-name", "comments": ["one", "two", "three"] }] }),
    )
    .unwrap();
    open_list(&mut app);
    app.wait_for("text:The comments of checkout-fix cannot be read (expected value): C:/Users/me/.orrery/state/threads/s-1.json. Fix or move the file. Nothing is written over it.").unwrap();
    app.wait_for("text:3 comments of old-name have no session any more.")
        .unwrap();
}

/// A press in a view closes it, and the keys stay with that view.
#[test]
fn a_press_elsewhere_closes_it_and_takes_no_key_back() {
    let (node, _kept, mut app) = window(json!([]), false);
    ask(
        &mut app,
        "write",
        "a1",
        json!({ "session": "s-1", "place": { "file": "a.ts" }, "at": { "x": 1, "y": 1 } }),
    );
    app.wait_for("label:Your comment").unwrap();
    // Another app in front leaves it open.
    app.send_host_event("menu.close", json!({ "away": true }))
        .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.wait_for("label:Your comment").unwrap();
    app.send_host_event("menu.close", json!({})).unwrap();
    gone(&mut app, "label:Your comment");
    node.never(&mut app, "viewFocus", |d| d["key"] == "changes:changes");
}

/// 1,000 threads: only the rows in view are made.
#[test]
fn a_thousand_threads_make_only_the_rows_in_view() {
    let many: Vec<Value> = (0..1000)
        .map(|i| {
            thread(
                &format!("c-{i}"),
                "a.ts",
                i + 1,
                json!([comment(
                    &format!("k-{i}"),
                    2000 - u64::from(i),
                    &format!("note {i}"),
                    true
                )]),
            )
        })
        .collect();
    let (_node, _kept, mut app) = window(
        json!([entry("s-1", "checkout-fix", true, json!(many))]),
        false,
    );
    open_list(&mut app);
    app.wait_for("text:note 0").unwrap();
    let made = (0..1000)
        .filter(|i| app.screen().id(&format!("text:note {i}")).is_ok())
        .count();
    assert!(made < 60, "{made} rows made");
}

/// Unsent words are nowhere else: the person's own delete asks too, then goes with Undo and says what went.
#[test]
fn a_delete_with_words_never_sent_asks_first() {
    let (node, _kept, mut app) = window(
        json!([entry(
            "s-2",
            "refunds-api",
            true,
            json!([thread(
                "c-1",
                "a.ts",
                1,
                json!([comment("k-1", 9, "Keep it.", false)])
            )])
        )]),
        false,
    );
    app.wait_for(BAR).unwrap();
    app.send_host_event("dev.run", json!({ "line": "close-session refunds-api" }))
        .unwrap();
    app.wait_for("text:/1 of its comments was never sent/")
        .unwrap();
    assert!(node.calls("sessionRemove").is_empty());
    app.press("text:Delete").unwrap();
    node.wait_call(&mut app, "sessionRemove", |_| true);
    app.wait_for("text:/Deleted session refunds-api and its 1 open comment/")
        .unwrap();
    app.wait_for("label:Undo").unwrap();
}

/// The tray's Quit while a comment's question shows: it waits its turn, then is asked, and not again.
#[test]
fn a_quit_asked_over_a_comments_question_comes_after_it() {
    let left = json!([{ "name": "old-name", "comments": ["one"] }]);
    let (node, kept, mut app) = window_with(json!([]), json!([]), left, true);
    // The shell hears the host only once it is up.
    app.wait_for("text:/^No session open/").unwrap();
    node.channel
        .send("views", json!([view("docs:panel", "Docs", "pane.right")]))
        .unwrap();
    app.send_host_event(
        "view.shared",
        json!({ "ext": "docs", "key": "unsaved", "value": ["a.ts"] }),
    )
    .unwrap();
    node.wait_call(&mut app, "unsaved", |d| d["names"] == json!(["docs: a.ts"]));
    open_list(&mut app);
    app.press("text:Forget").unwrap();
    app.wait_for("text:Forget this comment?").unwrap();
    app.send_host_event("quit.ask", json!({})).unwrap();
    node.wait_call(&mut app, "quitHeard", |_| true);
    app.press("text:Cancel").unwrap();
    app.wait_for("text:Close docs: a.ts?").unwrap();
    app.press("text:Cancel").unwrap();
    gone(&mut app, "text:Close docs: a.ts?");
    settled(&mut app);
    assert!(app.screen().id("text:Cancel").is_err(), "nothing is left");
    node.never(&mut app, "quit", |_| true);
    assert_eq!(kept.count("forget"), 0);
}
