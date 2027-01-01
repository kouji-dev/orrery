//! Comments in the shell (decision 0217, proposed; boards `#comments-*`) over a fake host that keeps them
//! (`orrery.threads`, as `app/src/threads.rs` answers it): the box a view asks for, the list of every session and the
//! one of a session, a thread's card, Send, Resolve, and what a window says when a file does not read. The circle a
//! view draws is `file_comments.rs`'s and `files_changes.rs`'s.

use crate::common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use nsh_core::geometry::Points;
use nsh_engine::HostCall;
use nsh_testing::Headless;
use serde_json::{Value, json};

const PASTE: &str = "\u{1b}[?2004h";
const BAR: &str = "label:Comments";
const CARD: &str = "label:Comment thread";
const LIST: &str = "label:Comments list";
const NOW: &str = "label:The lines as they are now";
const SAID: &str = "label:Comments of the thread";
/// The comment itself: the card's title has the same words.
const KEEP: &str = "label:Comments of the thread >> text:Keep it.";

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
    /// The file as it is now, for `now`; none: the host answers nothing.
    file: Arc<Mutex<Option<String>>>,
    /// The op the host refuses.
    refuse: Arc<Mutex<Option<&'static str>>>,
}

fn comment(id: &str, at: u64, text: &str, sent: bool) -> Value {
    json!({ "id": id, "by": { "kind": "person" }, "at": at, "text": text,
            "sent": if sent { json!([{ "to": "s-1", "at": at }]) } else { json!([]) } })
}
fn thread(id: &str, file: &str, line: u32, comments: Value) -> Value {
    json!({ "id": id, "state": "open", "at": 1, "comments": comments,
            "place": { "file": file, "lines": [line, line], "side": "new", "quote": "  retries?: number" } })
}
/// What the agent of checkout-fix wrote.
fn answer(id: &str, at: u64, text: &str, done: bool) -> Value {
    let mut c = comment(id, at, text, false);
    c["by"] =
        json!({ "kind": "agent", "session": "s-1", "name": "checkout-fix", "agent": "claude" });
    if done {
        c["done"] = json!(true);
    }
    c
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
            if me.refuse.lock().unwrap().is_some_and(|op| d["op"] == op) {
                return call.reply(Err(refused(
                    "the comment is over 20,000 characters, and this one has 23,410 of them",
                    "write it in two comments, or put the long part in a file and name it",
                )));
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
                "targets" => json!([{ "session": "s-2", "name": "refunds-api" }]),
                "clear" => json!({ "gone": [] }),
                "picture-path" => json!({ "path": "C:/p/refunds/shots/login.png" }),
                "now" => match &*me.file.lock().unwrap() {
                    Some(text) => json!({ "text": text }),
                    None => json!({}),
                },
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
    window_in(threads, problems, left, stopped, 800.0)
}
fn window_in(
    threads: Value,
    problems: Value,
    left: Value,
    stopped: bool,
    high: f32,
) -> (Node, Kept, Headless) {
    let files = json!([{ "key": "files:tree", "ext": "files", "name": "open-file" }]);
    let running = if stopped {
        vec![]
    } else {
        vec![agent("t-01", "checkout-fix", "C:/p/shop", "running")]
    };
    window_of(threads, problems, left, running, high, files)
}
/// The same window, its extensions with these `commands`.
fn window_commands(threads: Value, commands: Value) -> (Node, Kept, Headless) {
    let running = vec![agent("t-01", "checkout-fix", "C:/p/shop", "running")];
    window_of(threads, json!([]), json!([]), running, 800.0, commands)
}
/// `running`: the terminals of the sessions that run, checkout-fix's first.
fn window_of(
    threads: Value,
    problems: Value,
    left: Value,
    running: Vec<Value>,
    high: f32,
    commands: Value,
) -> (Node, Kept, Headless) {
    let stopped = running.is_empty();
    let node = Node::new();
    let kept = Kept::serve(&node, threads, problems, left);
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": [
            { "id": "s-1", "name": "checkout-fix", "folder": "home", "dir": "C:/p/shop", "run": "claude" },
            { "id": "s-2", "name": "refunds-api", "folder": "home", "dir": "C:/p/refunds", "run": "claude" },
        ], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.answer("viewCommands", commands);
    if !stopped {
        node.terminals(json!(running));
    }
    let mut app = start_with(&node, |config| {
        config.environment.os = nsh_core::platform::Os::Windows;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;
        config.viewport.height = Points(high);
    });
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
/// The app says that checkout-fix wrote in these threads.
fn answered(app: &mut Headless, threads: &[&str], begun: u32) {
    app.send_host_event(
        "threads.answered",
        json!({ "session": "s-1", "name": "checkout-fix", "threads": threads, "begun": begun }),
    )
    .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
}
/// checkout-fix's card of `c-1`, about line 2 of a.ts, over the window: `comments` are its own.
fn card(comments: Value) -> (Node, Kept, Headless) {
    card_of(thread("c-1", "a.ts", 2, comments), None, 800.0)
}
/// The card of `t` (`c-1`), whose file reads `file` now, in a window `high` points tall.
fn card_of(t: Value, file: Option<String>, high: f32) -> (Node, Kept, Headless) {
    let (node, kept, mut app) = window_in(
        json!([entry("s-1", "checkout-fix", true, json!([t]))]),
        json!([]),
        json!([]),
        false,
        high,
    );
    *kept.file.lock().unwrap() = file;
    open_card(&mut app);
    (node, kept, app)
}
/// The card of checkout-fix's `c-1`.
fn open_card(app: &mut Headless) {
    ask(
        app,
        "open",
        "a1",
        json!({ "session": "s-1", "thread": "c-1", "at": { "x": 10, "y": 20 } }),
    );
    app.wait_for(CARD).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
}
/// The same card, while the agent of refunds-api runs too.
fn card_beside_another(comments: Value) -> (Node, Kept, Headless) {
    let (node, kept, mut app) = window_of(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([thread("c-1", "a.ts", 2, comments)])
        )]),
        json!([]),
        json!([]),
        vec![
            agent("t-01", "checkout-fix", "C:/p/shop", "running"),
            agent("t-02", "refunds-api", "C:/p/refunds", "running"),
        ],
        800.0,
        json!([{ "key": "files:tree", "ext": "files", "name": "open-file" }]),
    );
    open_card(&mut app);
    (node, kept, app)
}
fn state(app: &mut Headless, state: &str) {
    app.send_host_event(
        "terminal.state",
        json!({ "terminal": "t-01", "state": state }),
    )
    .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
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

/// A comment on a thing of an extension: the session comes to the front and the extension's own `<id>.show-comment` is told
/// the place, from the list and with Open, never a word of the comment. Another extension's command of that name is not
/// called, and the card has no Open then.
#[test]
fn a_thread_on_an_extensions_thing_opens_there() {
    let place = json!({ "view": "maps", "at": "pin 4", "label": "Pin 4", "quote": "Near: the bridge" });
    let one = json!({ "id": "c-9", "place": place, "state": "open", "comments": [comment("k-9", 9, "Move this pin.", true)] });
    for (ext, opens) in [("maps", true), ("other", false)] {
        let (node, _kept, mut app) = window_commands(
            json!([entry("s-2", "refunds-api", true, json!([one]))]),
            json!([{ "key": format!("{ext}:open"), "ext": ext, "name": "maps.show-comment" }]),
        );
        open_list(&mut app);
        app.press("text:Move this pin.").unwrap();
        app.wait_for(CARD).unwrap();
        app.wait_for("label:Pane refunds-api").unwrap();
        if !opens {
            app.wait(Duration::from_millis(300)).unwrap();
            assert!(app.screen().id("text:Open").is_err(), "an Open that opens nothing");
            assert!(node.calls("viewCommand").is_empty());
            continue;
        }
        node.wait_call(&mut app, "viewCommand", |d| d["name"] == "maps.show-comment");
        app.press("text:Open").unwrap();
        app.wait(Duration::from_millis(200)).unwrap();
        let told = node.calls("viewCommand");
        assert_eq!(told.len(), 2, "{told:?}");
        for d in told {
            assert_eq!(d["key"], "maps:open");
            assert_eq!(d["args"][0], "refunds-api");
            let given: Value = serde_json::from_str(d["args"][1].as_str().unwrap()).unwrap();
            assert_eq!(given, json!({ "at": "pin 4", "label": "Pin 4", "quote": "Near: the bridge" }));
            assert!(!d.to_string().contains("Move this pin"), "{d}");
        }
    }
}

/// A comment on a picture: its row names the number, and the picture that was commented on opens with its session in front.
/// One that is gone leaves the thread's card, with its words.
#[test]
fn a_thread_on_a_picture_opens_its_picture() {
    let place = json!({ "file": "shots/login.png", "picture": { "id": "abcdefgh234567ab", "x": 41.2, "y": 18.5, "n": 2 } });
    let one = json!({ "id": "c-9", "place": place, "state": "open", "at": 1, "comments": [comment("k-9", 9, "Two fields.", true)] });
    for gone in [false, true] {
        let (node, kept, mut app) = window_commands(
            json!([entry("s-2", "refunds-api", true, json!([one]))]),
            json!([{ "key": "files:tree", "ext": "files", "name": "open-picture" }]),
        );
        *kept.refuse.lock().unwrap() = gone.then_some("picture-path");
        open_list(&mut app);
        app.wait_for("text:shots/login.png · number 2").unwrap();
        app.press("text:Two fields.").unwrap();
        app.wait_for(CARD).unwrap();
        app.wait_for("label:Pane refunds-api").unwrap();
        let asked = kept.wait(&mut app, "picture-path");
        assert_eq!(
            (&asked["session"], &asked["thread"]),
            (&json!("s-2"), &json!("c-9"))
        );
        if gone {
            node.never(&mut app, "viewCommand", |_| true);
        } else {
            let open = node.wait_call(&mut app, "viewCommand", |d| d["name"] == "open-picture");
            assert_eq!(open["key"], "files:tree");
            assert_eq!(
                open["args"],
                json!(["C:/p/refunds/shots/login.png", "C:/p/refunds"])
            );
        }
        app.wait_for(CARD).unwrap();
        app.wait_for("text:Two fields.").unwrap();
    }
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

/// Its words are letters, whatever they hold; only the person resolves.
#[test]
fn an_answer_comes_in_while_the_card_is_open_and_the_draft_stays() {
    let (_node, kept, mut app) = card(json!([comment("k-1", 9, "Keep it.", true)]));
    app.type_text("label:Your reply", "half a thought").unwrap();
    changed(
        &mut app,
        "s-1",
        json!([thread(
            "c-1",
            "a.ts",
            2,
            json!([
                comment("k-1", 9, "Keep it.", true),
                answer(
                    "k-2",
                    10,
                    "**Kept.** See [the notes](https://evil.example/a)",
                    true
                )
            ])
        )]),
        json!([]),
    );
    app.wait_for("text:**Kept.** See [the notes](https://evil.example/a)")
        .unwrap();
    app.wait_for("text:agent").unwrap();
    app.wait_for("text:says it is done").unwrap();
    assert_eq!(typed(&app, "label:Your reply"), "half a thought");
    // The field still has the keys: what is typed goes on.
    app.type_text("label:Your reply", " and more").unwrap();
    assert_eq!(typed(&app, "label:Your reply"), "half a thought and more");
    app.wait_for("text:Resolve").unwrap();
    assert_eq!(kept.count("resolve"), 0);
}

#[test]
fn reading_up_is_not_moved_by_an_answer() {
    let mut said: Vec<Value> = (0..30)
        .map(|i| comment(&format!("k-{i}"), 9 + i, &format!("note {i}"), true))
        .collect();
    let (_node, _kept, mut app) = card(json!(said));
    let end = rect(&app, "text:note 29").y;
    app.wheel(
        "text:note 29",
        nsh_core::geometry::point(Points(0.0), Points(-9000.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let up = rect(&app, "text:note 29").y;
    assert!(up > end + 200.0, "read up: {end} is at {up}");
    let mut write = |app: &mut Headless, c: Value| {
        said.push(c);
        changed(
            app,
            "s-1",
            json!([thread("c-1", "a.ts", 2, json!(said))]),
            json!([]),
        );
        app.wait(Duration::from_millis(300)).unwrap();
    };
    write(&mut app, answer("k-30", 50, "An answer.", false));
    assert_eq!(rect(&app, "text:note 29").y, up, "an answer moves nothing");
    write(&mut app, comment("k-31", 51, "My own.", false));
    let own = rect(&app, "text:note 29").y;
    assert!(own < up - 200.0, "your own is shown: {up} is at {own}");
    // At the end too the next one moves nothing, neither what is read nor the field: a button says it and goes there.
    let field = rect(&app, "label:Your reply").y;
    assert!(app.screen().id("text:New answer").is_err());
    write(&mut app, answer("k-32", 52, "Another one.", false));
    assert_eq!(rect(&app, "text:note 29").y, own, "read at the end");
    assert_eq!(rect(&app, "label:Your reply").y, field);
    app.press("text:New answer").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let next = rect(&app, "text:note 29").y;
    assert!(next < own, "gone to: {own} is at {next}");
    gone(&mut app, "text:New answer");
}

/// The card of one comment has the room of an answer from the start; a longer one goes on under its end.
#[test]
fn an_answer_moves_neither_the_field_nor_what_is_read() {
    let one = comment("k-1", 9, "Keep it.", true);
    let (_node, _kept, mut app) = card(json!([one]));
    let places = |app: &Headless| {
        [KEEP, "label:Your reply", "text:Reply", CARD].map(|s| {
            let at = rect(app, s);
            (at.y, at.h)
        })
    };
    let before = places(&app);
    let say = |app: &mut Headless, said: Value| {
        changed(
            app,
            "s-1",
            json!([thread("c-1", "a.ts", 2, said)]),
            json!([]),
        );
        app.wait(Duration::from_millis(300)).unwrap();
        assert_eq!(places(app), before);
    };
    let short = answer("k-2", 10, "Kept.", false);
    say(&mut app, json!([one, short]));
    let (list, words) = (rect(&app, SAID), rect(&app, "text:Kept."));
    assert!(
        words.y + words.h <= list.y + list.h,
        "seen: {words:?} of {list:?}"
    );
    assert!(app.screen().id("text:New answer").is_err());
    let long = answer("k-3", 11, &"A reason of its own. ".repeat(60), false);
    say(&mut app, json!([one, short, long]));
    app.wait_for("text:New answer").unwrap();
}

/// Your unsent words under an answer, deleted: the answer that is last again is no new one.
#[test]
fn a_deleted_reply_makes_no_answer_new() {
    let mut said: Vec<Value> = (0..30)
        .map(|i| comment(&format!("k-{i}"), 9 + i, &format!("note {i}"), true))
        .collect();
    said.push(answer(
        "k-30",
        50,
        &"An answer of its own. ".repeat(60),
        false,
    ));
    let with = |said: &[Value]| json!([thread("c-1", "a.ts", 2, json!(said))]);
    let own = comment("k-31", 51, "My own.", false);
    let (_node, _kept, mut app) = card(json!([said.clone(), vec![own]].concat()));
    changed(&mut app, "s-1", with(&said), json!([]));
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(app.screen().id("text:My own.").is_err());
    assert!(app.screen().id("text:New answer").is_err());
}

/// Opened before it was sent: the room of an answer comes with the send, never while a reply is typed.
#[test]
fn a_thread_sent_while_it_is_open_gets_the_room_of_an_answer() {
    let one = |sent| {
        json!([thread(
            "c-1",
            "a.ts",
            2,
            json!([comment("k-1", 9, "Keep it.", sent)])
        )])
    };
    let (_node, _kept, mut app) = card(json!([comment("k-1", 9, "Keep it.", false)]));
    let small = rect(&app, SAID).h;
    assert!(small < 150.0, "{small}");
    app.type_text("label:Your reply", "half").unwrap();
    changed(&mut app, "s-1", one(true), json!([]));
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(rect(&app, SAID).h, small, "not under what is typed");
    // Written: the field is empty again.
    app.press("text:Reply").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let sent = rect(&app, SAID).h;
    assert!(sent >= 200.0, "{sent}");
}

/// A thread of line 2 with its neighbours, the person's comment and `n` answers.
fn placed(n: u64) -> Value {
    let mut all = vec![comment("k-1", 9, "Keep it.", true)];
    all.extend((0..n).map(|i| answer(&format!("k-a{i}"), 10 + i, &format!("Answer {i}"), i == 0)));
    let mut t = thread("c-1", "a.ts", 2, json!(all));
    t["place"]["before"] = json!("export interface Cart {");
    t["place"]["after"] = json!("  total: number");
    t
}
fn file(line: &str) -> Option<String> {
    Some(format!(
        "// Cart\nexport interface Cart {{\n{line}  total: number\n}}\n"
    ))
}

/// Asked once an agent wrote, and again after each answer: never before.
#[test]
fn now_shows_the_changed_lines() {
    let (_node, kept, mut app) = card(placed(0)["comments"].clone());
    let say = |app: &mut Headless, n| changed(app, "s-1", json!([placed(n)]), json!([]));
    say(&mut app, 0);
    assert_eq!(kept.count("now"), 0, "nobody answered yet");
    *kept.file.lock().unwrap() = file("  retries: number\n");
    say(&mut app, 1);
    let asked = kept.wait(&mut app, "now");
    assert_eq!(
        (&asked["session"], &asked["thread"]),
        (&json!("s-1"), &json!("c-1"))
    );
    app.wait_for("text:Now · line 3").unwrap();
    assert!(app.screen().id(NOW).is_err(), "folded: it came late");
    app.press("text:Show").unwrap();
    app.wait_for(&format!("{NOW} >> text:/^\\s*retries: number$/"))
        .unwrap();
    app.press("text:Hide").unwrap();
    // Taken out: never the line that came after them.
    *kept.file.lock().unwrap() = file("");
    say(&mut app, 2);
    app.wait_for("text:These lines are not there any more.")
        .unwrap();
    assert!(app.screen().id("text:Now · line 3").is_err());
    *kept.file.lock().unwrap() = Some("another file".into());
    say(&mut app, 3);
    app.wait_for("text:These lines cannot be found now.")
        .unwrap();
    // The host cannot read it: nothing is said of it.
    *kept.file.lock().unwrap() = None;
    say(&mut app, 4);
    app.wait_for("text:Answer 3").unwrap();
    gone(&mut app, "text:These lines cannot be found now.");
    assert_eq!(kept.count("now"), 4);
}

#[test]
fn now_says_nothing_changed() {
    let (_node, kept, mut app) = card(json!([comment("k-1", 9, "Keep it.", true)]));
    *kept.file.lock().unwrap() =
        Some("export interface Cart {\n  retries?: number\n  total: number\n}\n".into());
    changed(&mut app, "s-1", json!([placed(1)]), json!([]));
    app.wait_for("text:These lines are as they were.").unwrap();
    app.wait_for("text:says it is done").unwrap();
}

/// What is read and typed stays where it is: Now stands above them.
#[test]
fn now_comes_in_and_nothing_moves() {
    let (_node, kept, mut app) = card_of(placed(0), file("  retries: number\n"), 800.0);
    app.type_text("label:Your reply", "half a thought").unwrap();
    let still = |app: &Headless| [KEEP, "label:Your reply", CARD].map(|s| rect(app, s).y);
    let opened = still(&app);
    *kept.hold.lock().unwrap() = Some("now");
    changed(&mut app, "s-1", json!([placed(1)]), json!([]));
    app.wait_for("text:Answer 0").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(still(&app), opened, "the answer itself");
    let places = |app: &Headless| {
        [KEEP, "text:Answer 0", "label:Your reply", CARD].map(|s| rect(app, s).y)
    };
    let before = places(&app);
    kept.release(json!({ "text": file("  retries: number\n").unwrap() }));
    app.wait_for("text:Now · line 3").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(places(&app), before);
    // The person's own press unfolds them; the next answer keeps their height, whatever they are by then.
    app.press("text:Show").unwrap();
    app.wait_for(NOW).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let tall = rect(&app, NOW).h;
    *kept.file.lock().unwrap() = file("  retries: number\n  pause: number\n  max: number\n");
    changed(&mut app, "s-1", json!([placed(2)]), json!([]));
    app.wait_for("text:Now · lines 3 to 5").unwrap();
    assert_eq!(rect(&app, NOW).h, tall);
    assert_eq!(typed(&app, "label:Your reply"), "half a thought");
}

/// An answered thread opens with its lines as they are now, in one go.
#[test]
fn an_answered_card_opens_with_now() {
    let (_node, _kept, app) = card_of(placed(1), file("  retries: number\n"), 800.0);
    assert!(app.screen().id(NOW).is_ok());
    assert!(app.screen().id("text:Hide").is_ok());
}

/// 40 lines in the quote, 12 in Now and a long answer: the lines scroll, the answer is what the card is for.
fn crowded(high: f32) -> (Node, Kept, Headless) {
    let lines = |word: &str| {
        (1..=40)
            .map(|i| format!("{word} {i}\n"))
            .collect::<String>()
    };
    let mut t = placed(1);
    t["place"]["lines"] = json!([3, 42]);
    t["place"]["quote"] = json!(lines("  was").trim_end());
    t["comments"][1]["text"] = json!(lines("reason"));
    card_of(t, file(&lines("  is")), high)
}
#[test]
fn long_lines_leave_the_answer_its_room() {
    let (_node, _kept, app) = crowded(800.0);
    assert!(app.screen().id(NOW).is_ok());
    let (card, said) = (rect(&app, CARD), rect(&app, SAID));
    assert!(card.h <= 640.0, "{card:?}");
    assert!(said.h >= 190.0, "{said:?} of {card:?}");
}
#[test]
fn a_reply_refused_in_a_low_window_keeps_its_button() {
    let (_node, kept, mut app) = crowded(400.0);
    let inside = |app: &Headless| {
        let (card, reply) = (rect(app, CARD), rect(app, "text:Reply"));
        assert!(
            card.y >= 0.0 && card.y + card.h <= 400.0 && reply.y + reply.h <= card.y + card.h,
            "{reply:?} of {card:?}"
        );
        assert!(rect(app, SAID).h >= 60.0, "{:?}", rect(app, SAID));
    };
    inside(&app);
    *kept.refuse.lock().unwrap() = Some("write");
    app.type_text("label:Your reply", "No.").unwrap();
    app.press("text:Reply").unwrap();
    app.wait_for("text:/^Not written: /").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    inside(&app);
    assert_eq!(typed(&app, "label:Your reply"), "No.");
}

/// Under To send and Resolved the answered thread is not in view: the bottom line says it.
#[test]
fn an_answer_is_said_when_the_list_shows_other_comments() {
    let (_node, _kept, mut app) = window(two_threads(), false);
    app.wait_for("label:Comments of this session").unwrap();
    app.press("label:Comments of this session").unwrap();
    app.wait_for(LIST).unwrap();
    app.press("text:To send 0").unwrap();
    answered(&mut app, &["c-1"], 0);
    app.wait_for("text:Session “checkout-fix” answered 1 comment")
        .unwrap();
}

/// Two threads of checkout-fix, the first one answered.
fn two_threads() -> Value {
    json!([entry(
        "s-1",
        "checkout-fix",
        true,
        json!([
            placed(1),
            thread(
                "c-2",
                "b.ts",
                1,
                json!([comment("k-2", 90, "And that.", true)])
            )
        ])
    )])
}

#[test]
fn the_line_joins_a_second_answer_and_show_opens_the_list() {
    let (_node, _kept, mut app) = window(two_threads(), false);
    answered(&mut app, &["c-1"], 0);
    app.wait_for("text:Session “checkout-fix” answered 1 comment")
        .unwrap();
    answered(&mut app, &["c-1", "c-2"], 0);
    app.wait_for("text:Session “checkout-fix” answered 2 comments")
        .unwrap();
    app.press("label:Show").unwrap();
    app.wait_for(LIST).unwrap();
    app.wait_for(&format!("{LIST} >> text:says it is done"))
        .unwrap();
    app.press_key("escape").unwrap();
    gone(&mut app, LIST);
    // Pressed, the line went: the next answer has its own, and one thread opens its card.
    answered(&mut app, &["c-1"], 0);
    app.wait_for("text:Session “checkout-fix” answered 1 comment")
        .unwrap();
    app.press("label:Show").unwrap();
    app.wait_for(CARD).unwrap();
}

#[test]
fn no_line_while_its_card_is_open() {
    let (_node, _kept, mut app) = window(two_threads(), false);
    ask(
        &mut app,
        "open",
        "a1",
        json!({ "session": "s-1", "thread": "c-1", "at": { "x": 10, "y": 20 } }),
    );
    app.wait_for(CARD).unwrap();
    answered(&mut app, &["c-1"], 0);
    assert!(app.screen().id("label:Show").is_err());
    // Another thread's is said, and the open one is not counted.
    answered(&mut app, &["c-1", "c-2"], 0);
    app.wait_for("text:Session “checkout-fix” answered 1 comment")
        .unwrap();
    app.press("label:Dismiss").unwrap();
    app.press_key("escape").unwrap();
    gone(&mut app, CARD);
    app.press("label:Comments of this session").unwrap();
    app.wait_for(LIST).unwrap();
    answered(&mut app, &["c-1", "c-2"], 0);
    assert!(app.screen().id("label:Show").is_err(), "its list is open");
}

const STOPPED: &str = "text:· the agent stopped without an answer";

#[test]
fn an_agent_that_stops_without_an_answer_is_said() {
    let (_node, kept, mut app) = card_of(placed(0), file("  retries: number\n"), 800.0);
    state(&mut app, "working");
    assert!(app.screen().id(STOPPED).is_err(), "it works");
    assert_eq!(kept.count("now"), 0);
    let field = rect(&app, "label:Your reply").y;
    state(&mut app, "idle");
    app.wait_for(STOPPED).unwrap();
    app.wait_for("text:Now · line 3").unwrap();
    assert_eq!(rect(&app, "label:Your reply").y, field, "nothing moved");
    app.press_key("escape").unwrap();
    gone(&mut app, CARD);
    open_list(&mut app);
    app.wait_for(&format!("{LIST} >> text:the agent stopped"))
        .unwrap();
    app.wait_for(&format!("{LIST} >> text:your turn on 1"))
        .unwrap();
    state(&mut app, "working");
    gone(&mut app, &format!("{LIST} >> text:the agent stopped"));
}

/// It shows nothing but that it runs, 10 s after the send: the card says so, and no number counts it.
#[test]
fn a_silent_agent_is_said_and_not_counted() {
    const SILENT: &str = "text:Sent. This agent does not say when it stops.";
    let (_node, kept, mut app) = window(
        json!([entry(
            "s-1",
            "checkout-fix",
            true,
            json!([placed(0), {
                "id": "c-2", "state": "open", "at": 1, "place": {},
                "comments": [comment("k-2", 9, "And that.", false)],
            }])
        )]),
        false,
    );
    *kept.messages.lock().unwrap() = vec![message("And that.", &["k-2"], 0)];
    open_list(&mut app);
    app.press("text:Send").unwrap();
    app.wait_for("text:Send 1 comment to checkout-fix?")
        .unwrap();
    settled(&mut app);
    app.press_key("enter").unwrap();
    kept.wait(&mut app, "sent");
    open_card(&mut app);
    assert!(app.screen().id(SILENT).is_err(), "it may still start");
    app.wait(Duration::from_secs(10)).unwrap();
    app.wait_for(SILENT).unwrap();
    app.press_key("escape").unwrap();
    gone(&mut app, CARD);
    open_list(&mut app);
    assert!(
        app.screen()
            .id(&format!("{LIST} >> text:your turn on 1"))
            .is_err()
    );
    open_card(&mut app);
    state(&mut app, "working");
    gone(&mut app, SILENT);
}

/// The words in the field go with it; the question names the other session, whose terminal gets the text.
#[test]
fn a_thread_goes_to_another_session() {
    let (node, kept, mut app) = card_beside_another(json!([comment("k-1", 9, "Keep it.", true)]));
    *kept.messages.lock().unwrap() =
        vec![message("The whole thread.", &["k-1", "k-new"], 2)];
    app.type_text("label:Your reply", "Do you agree?").unwrap();
    app.press("text:Send to…").unwrap();
    app.wait_for("label:Send to refunds-api").unwrap();
    app.press("label:Send to refunds-api").unwrap();
    app.wait_for("text:Send this thread to refunds-api?")
        .unwrap();
    assert!(app.screen().id("text:Always for Comments").is_err());
    app.wait_for("text:/^2 older comments of it are not sent/")
        .unwrap();
    assert_eq!(kept.wait(&mut app, "write")["text"], "Do you agree?");
    let asked = kept.wait(&mut app, "compose");
    assert_eq!(
        (&asked["session"], &asked["thread"], &asked["to"]),
        (&json!("s-1"), &json!("c-1"), &json!("s-2"))
    );
    settled(&mut app);
    app.press_key("enter").unwrap();
    let typed = node.wait_call(&mut app, "terminalSend", |_| true);
    assert_eq!(typed["terminal"], "t-02");
    assert!(
        typed["text"].as_str().unwrap().contains("The whole thread."),
        "{typed}"
    );
    let sent = kept.wait(&mut app, "sent");
    assert_eq!(
        (&sent["session"], &sent["comments"], &sent["to"]),
        (&json!("s-1"), &json!(["k-1", "k-new"]), &json!("s-2"))
    );
    let mut mine = comment("k-new", 10, "Do you agree?", false);
    mine["sent"] = json!([{ "to": "s-2", "at": 11 }]);
    let all = json!([comment("k-1", 9, "Keep it.", true), mine]);
    changed(
        &mut app,
        "s-1",
        json!([thread("c-1", "a.ts", 2, all)]),
        json!([]),
    );
    app.wait_for(&format!("{CARD} >> text:/^sent .* to refunds-api$/"))
        .unwrap();
}

#[test]
fn a_declined_send_to_another_session_leaves_the_words_to_send() {
    let (node, kept, mut app) = card_beside_another(json!([comment("k-1", 9, "Keep it.", true)]));
    *kept.messages.lock().unwrap() = vec![message("The whole thread.", &["k-1", "k-new"], 0)];
    app.type_text("label:Your reply", "Do you agree?").unwrap();
    app.press("text:Send to…").unwrap();
    app.wait_for("label:Send to refunds-api").unwrap();
    app.press("label:Send to refunds-api").unwrap();
    app.wait_for("text:Send this thread to refunds-api?")
        .unwrap();
    settled(&mut app);
    app.press("text:Cancel").unwrap();
    app.wait_for(CARD).unwrap();
    let all = json!([
        comment("k-1", 9, "Keep it.", true),
        comment("k-new", 10, "Do you agree?", false)
    ]);
    changed(
        &mut app,
        "s-1",
        json!([thread("c-1", "a.ts", 2, all)]),
        json!([]),
    );
    app.wait_for(&format!("{CARD} >> text:to send")).unwrap();
    assert_eq!((kept.count("write"), kept.count("sent")), (1, 0));
    assert!(node.calls("terminalSend").is_empty());
}

/// refunds-api is stopped. Esc closes the list, then the card.
#[test]
fn no_other_session_says_what_to_do() {
    const NONE: &str = "text:No other agent runs in this folder. Start one, then send.";
    let (_node, _kept, mut app) = card(json!([comment("k-1", 9, "Keep it.", true)]));
    app.press("text:Send to…").unwrap();
    app.wait_for(NONE).unwrap();
    app.press_key("escape").unwrap();
    gone(&mut app, NONE);
    app.wait_for(CARD).unwrap();
    app.press_key("escape").unwrap();
    gone(&mut app, CARD);
}

#[test]
fn another_sessions_answer_opens_the_thread_where_it_is() {
    let (_node, _kept, mut app) = window(two_threads(), false);
    app.send_host_event(
        "threads.answered",
        json!({ "session": "s-1", "by": "s-2", "name": "refunds-api", "threads": ["c-1"], "begun": 0 }),
    )
    .unwrap();
    app.wait_for("text:Session “refunds-api” answered 1 comment")
        .unwrap();
    app.press("label:Show").unwrap();
    app.wait_for(CARD).unwrap();
    app.wait_for(&format!("{CARD} >> text:Answer 0")).unwrap();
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
