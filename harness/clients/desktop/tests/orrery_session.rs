//! Orrery's own agent as a session of the desktop: it opens in the session's directory, and Stop, Delete and Edit's
//! restart wait until the host says its session is over before they go on, so nothing runs on in a folder that is
//! about to be removed. The host's side is `app/tests/orrery_session.rs`.

use crate::common;
use crate::common::sessions as store;

use std::sync::{Arc, Mutex};

use common::*;
use nsh_engine::HostCall;
use nsh_testing::Headless;
use serde_json::{Value, json};
use store::*;

const DIR: &str = "C:/p/shop-worktrees/fix";

/// The host's `session.close`: every call, and those that end a session kept until the test answers them.
#[derive(Clone, Default)]
struct Ends {
    calls: Arc<Mutex<Vec<Value>>>,
    held: Arc<Mutex<Vec<HostCall>>>,
}

impl Ends {
    fn serve(node: &Node) -> Self {
        let me = Self::default();
        let ends = me.clone();
        node.channel.handle("orrery.session.close", move |call| {
            ends.calls.lock().unwrap().push(call.data().clone());
            if call.data()["end"] == true {
                ends.held.lock().unwrap().push(call);
            } else {
                call.resolve(Value::Null);
            }
        });
        me
    }

    /// The tabs whose session was asked to end.
    fn asked(&self) -> Vec<Value> {
        let calls = self.calls.lock().unwrap();
        let ends = calls.iter().filter(|c| c["end"] == true);
        ends.map(|c| c["key"].clone()).collect()
    }

    /// Waits for the one end asked, which is the tab `key`'s.
    fn wait(&self, app: &mut Headless, key: &Value) {
        for _ in 0..100 {
            if !self.asked().is_empty() {
                assert_eq!(self.asked(), std::slice::from_ref(key));
                return;
            }
            app.wait(std::time::Duration::from_millis(50)).unwrap();
        }
        panic!(
            "no session was ended: the host heard {:?}",
            self.calls.lock().unwrap()
        );
    }

    /// Waits until `n` ends were asked in all.
    fn again(&self, app: &mut Headless, n: usize) {
        for _ in 0..100 {
            if self.asked().len() >= n {
                return;
            }
            app.wait(std::time::Duration::from_millis(50)).unwrap();
        }
        panic!("{n} ends expected: {:?}", self.asked());
    }

    /// Answers the end that waits.
    fn answer(&self, result: Result<Value, String>) {
        let call = self.held.lock().unwrap().pop().expect("an end waits");
        call.reply(result);
    }
}

/// `orr` (Orrery's own agent, in a worktree New session made) in front, started; answers its tab's key too.
fn running(node: &Node) -> (Store, Ends, Headless, Value) {
    let (store, ends, mut app) = stopped(node);
    act(&mut app, "Start session");
    let key = node.wait_call(&mut app, "session.open", |_| true)["key"].clone();
    app.wait_for("id:tabstrip >> label:idle").unwrap();
    (store, ends, app, key)
}

fn stopped(node: &Node) -> (Store, Ends, Headless) {
    node.answer(
        "launchers",
        json!([{ "ext": "orrery", "id": "orrery", "title": "Orrery", "command": "orrery", "args": [], "found": true }]),
    );
    node.on("git", |d| {
        Ok(match d["args"][0].as_str() {
            Some("rev-parse") if d["args"][2] == "--git-common-dir" => {
                json!({ "code": 0, "out": "C:/p/shop/.git\n", "err": "" })
            }
            // Its worktree is clean, and `fix` is merged.
            Some("status") => json!({ "code": 0, "out": "## fix\0", "err": "" }),
            Some("rev-list") => json!({ "code": 0, "out": "0\n", "err": "" }),
            Some("worktree" | "branch" | "ls-files") => json!({ "code": 0, "out": "", "err": "" }),
            _ => json!({ "code": 128, "out": "", "err": "fatal: not a git repository" }),
        })
    });
    let (folders, sessions) = homed(
        json!([{ "name": "orr", "dir": DIR, "branch": "fix", "run": "orrery", "worktree": true }]),
    );
    let store = Store::new(node, folders, sessions);
    node.answer(
        "tabs",
        json!({ "tabs": [{ "panes": ["orr"], "shown": true }], "dropped": [] }),
    );
    let ends = Ends::serve(node);
    let mut app = start_desktop(node);
    app.wait_for("label:Tab orr").unwrap();
    (store, ends, app)
}

/// Presses `item` in the menu of `orr`'s tab.
fn act(app: &mut Headless, item: &str) {
    app.right_click("label:Tab orr").unwrap();
    app.press(&format!("id:menu >> label:{item}")).unwrap();
}

#[test]
fn the_agent_opens_in_the_sessions_directory() {
    let node = Node::new();
    let (_store, _ends, _app, _key) = running(&node);
    let opened = node.calls("session.open");
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert_eq!(opened[0]["folder"], DIR);
}

#[test]
fn a_refused_folder_is_said_in_the_tab() {
    let node = Node::new();
    node.on("session.open", |_| {
        Err(
            json!({ "error": "`C:/p/shop-worktrees/fix` does not exist: pick another directory" })
                .to_string(),
        )
    });
    let (_store, ends, mut app) = stopped(&node);
    act(&mut app, "Start session");
    app.wait_for("text:/does not exist: pick another directory/")
        .unwrap();
    // What it says to do works: the tab reads as ended, and Start opens it again.
    app.wait_for("text:/Press Start session/").unwrap();
    app.wait_for("id:tabstrip >> label:exited").unwrap();
    node.answer("session.open", json!({ "session": "s-2" }));
    act(&mut app, "Start session");
    // What the failed open may have left is ended first.
    ends.again(&mut app, 1);
    assert_eq!(node.calls("session.open").len(), 1);
    ends.answer(Ok(Value::Null));
    app.wait_for("id:tabstrip >> label:idle").unwrap();
    app.wait_for_gone(
        "text:/does not exist: pick another directory · Press/",
        GONE,
    )
    .unwrap();
    assert_eq!(node.calls("session.open").len(), 2);
}

#[test]
fn stop_ends_the_session_and_shows_it_stopped_only_then() {
    let node = Node::new();
    let (store, ends, mut app, key) = running(&node);
    act(&mut app, "Stop session");
    ends.wait(&mut app, &key);
    app.wait(GONE / 3).unwrap();
    assert!(
        app.screen().id("id:tabstrip >> label:stopped").is_err(),
        "shown as stopped while it still runs"
    );
    ends.answer(Ok(Value::Null));
    app.wait_for("id:tabstrip >> label:stopped").unwrap();
    store.never(&mut app, "sessionRemove");
}

#[test]
fn an_end_that_fails_keeps_the_tab_to_try_again_and_says_so() {
    let node = Node::new();
    let (store, ends, mut app, key) = running(&node);
    act(&mut app, "Stop session");
    ends.wait(&mut app, &key);
    ends.answer(Err(
        json!({ "error": "the node did not answer" }).to_string()
    ));
    app.wait_for("text:/orr did not stop: the node did not answer/")
        .unwrap();
    app.wait_for("id:tabstrip >> label:idle").unwrap();
    // Delete asks the host again, and keeps the session while the answer is no.
    act(&mut app, "Delete session…");
    app.press("text:/^Delete$/").unwrap();
    ends.again(&mut app, 2);
    ends.answer(failed_end());
    app.wait_for("text:/orr did not stop, so it is kept/")
        .unwrap();
    store.never(&mut app, "sessionRemove");
    act(&mut app, "Stop session");
    ends.again(&mut app, 3);
    ends.answer(Ok(Value::Null));
    app.wait_for("id:tabstrip >> label:stopped").unwrap();
    assert_eq!(node.calls("session.open").len(), 1);
}

#[test]
fn start_makes_no_second_agent_while_a_failed_open_may_still_run() {
    let node = Node::new();
    node.on("session.open", |_| {
        Err(json!({ "error": "the node did not say" }).to_string())
    });
    let (_store, ends, mut app) = stopped(&node);
    act(&mut app, "Start session");
    app.wait_for("id:tabstrip >> label:exited").unwrap();
    act(&mut app, "Start session");
    ends.again(&mut app, 1);
    ends.answer(failed_end());
    app.wait_for("text:/orr did not start/").unwrap();
    assert_eq!(node.calls("session.open").len(), 1);
}

#[test]
fn delete_removes_the_worktree_and_the_session_only_after_the_end() {
    let node = Node::new();
    let (store, ends, mut app, key) = running(&node);
    act(&mut app, "Delete session…");
    app.press("label:Also remove its worktree and branch fix")
        .unwrap();
    app.press("text:/^Delete$/").unwrap();
    ends.wait(&mut app, &key);
    let removes = |d: &Value| d["args"][0] == "worktree" && d["args"][1] == "remove";
    node.never(&mut app, "git", removes);
    store.never(&mut app, "sessionRemove");
    ends.answer(Ok(Value::Null));
    let removed = node.wait_call(&mut app, "git", removes);
    assert_eq!(removed["args"], json!(["worktree", "remove", DIR]));
    store.wait(&mut app, "sessionRemove", |d| {
        *d == json!({ "name": "orr" })
    });
}

/// Saves another directory for `orr`, which restarts it.
fn edit_dir(app: &mut Headless, to: &str) {
    act(app, "Edit session…");
    app.wait_for("text:Edit session").unwrap();
    let dir = field_after(app, "text:DIRECTORY");
    app.clear(&dir).unwrap();
    app.type_text(&dir, to).unwrap();
    app.wait_for(&format!("text:Restarts in {to}")).unwrap();
    app.press("text:Save").unwrap();
    app.wait_for_gone("text:Save", GONE).unwrap();
}

#[test]
fn edits_restart_opens_the_new_directory_only_after_the_end() {
    let node = Node::new();
    let (_store, ends, mut app, key) = running(&node);
    edit_dir(&mut app, "C:/p/other");
    ends.wait(&mut app, &key);
    app.wait(GONE / 3).unwrap();
    assert_eq!(
        node.calls("session.open").len(),
        1,
        "started again before the first was over"
    );
    ends.answer(Ok(Value::Null));
    node.wait_call(&mut app, "session.open", |d| d["folder"] == "C:/p/other");
}

/// Decision 0167: a pane's close closes the view only.
#[test]
fn closing_the_pane_ends_nothing() {
    let node = Node::new();
    let (_store, ends, mut app, _key) = running(&node);
    app.press("label:Close pane").unwrap();
    app.wait_for_gone("label:Pane orr", GONE).unwrap();
    app.wait(GONE / 3).unwrap();
    assert!(ends.asked().is_empty(), "{:?}", ends.asked());
}

/// The host's `session.state` of the tab `key`: a turn that runs or ended, and what it asks.
fn turn(app: &mut Headless, key: &Value, live: bool, prompts: Value) {
    let state = json!({
        "last_seq": 3, "live": live.then_some("turn-1"), "gaps": [], "bound": {},
        "turns": [{ "id": "turn-1", "settled": !live, "cancelled": false, "error": null, "surfaces": [], "prompts": prompts }],
    });
    app.send_host_event(
        "session.state",
        json!({ "key": key, "conn": 0, "state": state }),
    )
    .unwrap();
}

#[test]
fn stop_asks_first_while_the_agent_works() {
    let node = Node::new();
    let (_store, ends, mut app, key) = running(&node);
    turn(&mut app, &key, true, json!([]));
    app.wait_for("id:tabstrip >> label:working").unwrap();
    act(&mut app, "Stop session");
    app.wait_for("text:Stop orr?").unwrap();
    app.wait_for("text:/^Its agent is working/").unwrap();
    assert!(ends.asked().is_empty(), "ended before the answer");
    // The first is the turn's own Stop, in the conversation under the question.
    app.press("text:/^Stop$/ >> nth=1").unwrap();
    ends.wait(&mut app, &key);
}

#[test]
fn stop_asks_first_while_a_prompt_is_open() {
    let node = Node::new();
    let (_store, ends, mut app, key) = running(&node);
    turn(
        &mut app,
        &key,
        true,
        json!([{ "id": "prompt-1", "reason": "builtin.write wants to write a.md", "deadline_ms": 30000, "resolved": null }]),
    );
    app.wait_for("id:tabstrip >> label:needs you").unwrap();
    act(&mut app, "Stop session");
    app.wait_for("text:/^Its agent is waiting for you/")
        .unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Stop orr?", GONE).unwrap();
    assert!(ends.asked().is_empty(), "{:?}", ends.asked());
}

#[test]
fn stop_asks_nothing_once_the_turn_ended() {
    let node = Node::new();
    let (_store, ends, mut app, key) = running(&node);
    turn(&mut app, &key, true, json!([]));
    app.wait_for("id:tabstrip >> label:working").unwrap();
    turn(&mut app, &key, false, json!([]));
    app.wait_for("id:tabstrip >> label:idle").unwrap();
    act(&mut app, "Stop session");
    ends.wait(&mut app, &key);
}

#[test]
fn a_lost_session_no_longer_reads_as_working() {
    let node = Node::new();
    let (_store, _ends, mut app, key) = running(&node);
    turn(&mut app, &key, true, json!([]));
    app.wait_for("id:tabstrip >> label:working").unwrap();
    app.send_host_event("session.lost", json!({ "key": key, "why": "it closed" }))
        .unwrap();
    app.wait_for("id:tabstrip >> label:idle").unwrap();
}

#[test]
fn delete_waits_for_a_stop_still_going_on() {
    let node = Node::new();
    let (store, ends, mut app, key) = running(&node);
    act(&mut app, "Stop session");
    ends.wait(&mut app, &key);
    act(&mut app, "Delete session…");
    app.press("text:/^Delete$/").unwrap();
    store.never(&mut app, "sessionRemove");
    assert_eq!(ends.asked().len(), 1, "ended once");
    ends.answer(Ok(Value::Null));
    store.wait(&mut app, "sessionRemove", |_| true);
}

#[test]
fn stop_all_and_quit_ends_the_agent_before_the_app_goes() {
    let node = Node::new();
    let (_store, ends, mut app, key) = running(&node);
    app.send_host_event("leader", json!({ "key": "q" }))
        .unwrap();
    app.wait_for("text:Close the window · 1 session keeps running")
        .unwrap();
    app.press("text:Stop all and quit").unwrap();
    ends.wait(&mut app, &key);
    node.never(&mut app, "quit", |_| true);
    ends.answer(Ok(Value::Null));
    node.wait_call(&mut app, "quit", |_| true);
}

/// The host could not end it.
fn failed_end() -> Result<Value, String> {
    Err(json!({ "error": "the node did not answer" }).to_string())
}

#[test]
fn delete_keeps_a_session_that_did_not_stop_and_its_worktree() {
    let node = Node::new();
    let (store, ends, mut app, key) = running(&node);
    act(&mut app, "Delete session…");
    app.press("label:Also remove its worktree and branch fix")
        .unwrap();
    app.press("text:/^Delete$/").unwrap();
    ends.wait(&mut app, &key);
    ends.answer(failed_end());
    app.wait_for("text:/orr did not stop, so it is kept: the node did not answer/")
        .unwrap();
    node.never(&mut app, "git", |d| {
        d["args"][0] == "worktree" && d["args"][1] == "remove"
    });
    store.never(&mut app, "sessionRemove");
    // Its tab stays, to try again.
    app.wait_for("id:tabstrip >> label:idle").unwrap();
}

#[test]
fn edits_restart_starts_no_second_agent_when_the_first_did_not_stop() {
    let node = Node::new();
    let (_store, ends, mut app, key) = running(&node);
    edit_dir(&mut app, "C:/p/other");
    ends.wait(&mut app, &key);
    ends.answer(failed_end());
    app.wait_for("text:/orr did not stop, so it runs on as it was: the node did not answer/")
        .unwrap();
    app.wait(GONE / 3).unwrap();
    assert_eq!(node.calls("session.open").len(), 1);
}

#[test]
fn two_edits_during_one_end_start_one_agent() {
    let node = Node::new();
    let (_store, ends, mut app, key) = running(&node);
    edit_dir(&mut app, "C:/p/other");
    ends.wait(&mut app, &key);
    edit_dir(&mut app, "C:/p/third");
    ends.answer(Ok(Value::Null));
    node.wait_call(&mut app, "session.open", |d| d["folder"] == "C:/p/third");
    app.wait(GONE / 3).unwrap();
    assert_eq!(
        node.calls("session.open").len(),
        2,
        "the first and one more"
    );
}

#[test]
fn stop_all_and_quit_stays_open_when_an_agent_did_not_stop() {
    let node = Node::new();
    let (_store, ends, mut app, key) = running(&node);
    app.send_host_event("leader", json!({ "key": "q" }))
        .unwrap();
    app.press("text:Stop all and quit").unwrap();
    ends.wait(&mut app, &key);
    ends.answer(failed_end());
    app.wait_for("text:/orr did not stop: the node did not answer/")
        .unwrap();
    node.never(&mut app, "quit", |_| true);
    app.press("text:Close window").unwrap();
    node.wait_call(&mut app, "quit", |_| true);
}

#[test]
fn stop_all_and_quit_ends_what_a_failed_start_may_have_left() {
    let node = Node::new();
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    node.on("session.open", |_| {
        Err(json!({ "error": "the node did not say" }).to_string())
    });
    let (_store, ends, mut app) = stopped(&node);
    act(&mut app, "Start session");
    let key = node.wait_call(&mut app, "session.open", |_| true)["key"].clone();
    app.wait_for("id:tabstrip >> label:exited").unwrap();
    app.send_host_event("leader", json!({ "key": "q" }))
        .unwrap();
    app.press("text:Stop all and quit").unwrap();
    ends.wait(&mut app, &key);
    node.never(&mut app, "quit", |_| true);
    ends.answer(Ok(Value::Null));
    node.wait_call(&mut app, "quit", |_| true);
}
