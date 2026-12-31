//! The session actions (decision 0207) from the host's side of the contract: `session.act` sent to the desktop shell
//! as the host sends it, the shell's `orrery.sessionActions` answers read back, and the file the host's real store
//! writes. The host's own half (the actions, the refusals) is tested in `src/session_actions.rs`.

use crate::common;
use crate::common::sessions as store;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};
use store::HostFile;

const FILE: &str = "[[sessions]]\nid = \"s-api00000\"\nname = \"api\"\n\n[[sessions]]\nid = \"s-scratch0\"\nname = \"scratch\"\n\n[[tabs]]\npanes = [\"api\"]\nshown = true\n";

/// The shell over a real config file, `api` running in the terminal `t-01` in front and `scratch` stopped (or running
/// in `t-02`), and every `orrery.sessionActions` call it makes.
struct App {
    node: Node,
    file: HostFile,
    app: Headless,
    said: Arc<Mutex<Vec<Value>>>,
    asked: u64,
}

impl App {
    fn new(scratch_runs: bool) -> Self {
        let node = Node::new();
        let file = HostFile::new(&node, FILE);
        let mut running = vec![agent("t-01", "api", "C:/p/shop", "running")];
        if scratch_runs {
            running.push(agent("t-02", "scratch", "C:/p/shop", "running"));
        }
        node.terminals(json!(running));
        node.on("request:terminal.rename", |d| {
            Ok(json!({ "name": d["name"] }))
        });
        let said: Arc<Mutex<Vec<Value>>> = Arc::default();
        let heard = said.clone();
        node.channel.handle("orrery.sessionActions", move |call| {
            heard.lock().unwrap().push(call.data().clone());
            call.resolve(json!({ "ok": true }));
        });
        let mut app = start(&node);
        app.wait_for("label:Pane api").unwrap();
        let mut me = Self {
            node,
            file,
            app,
            said,
            asked: 0,
        };
        me.wait_said(|d| d["op"] == "asker");
        me
    }

    fn wait_said(&mut self, pred: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(v) = self.said.lock().unwrap().iter().find(|v| pred(v)) {
                return v.clone();
            }
            assert!(
                Instant::now() < end,
                "the shell never said it; it said: {:?}",
                self.said.lock().unwrap()
            );
            self.app.wait(Duration::from_millis(50)).unwrap();
        }
    }

    /// Asks as the agent in `api`'s terminal and gives the `value` of the answer.
    fn act(&mut self, what: &str, input: Value) -> Value {
        self.asked += 1;
        let id = self.asked;
        let caller = json!({ "kind": "agent", "session": "t-01", "node": null });
        self.app
            .send_host_event(
                "session.act",
                json!({ "id": id, "what": what, "input": input, "caller": caller }),
            )
            .unwrap();
        let answer = self.wait_said(|d| d["op"] == "answer" && d["id"] == id);
        assert_eq!(answer["ok"], true, "{answer}");
        answer["value"].clone()
    }
}

#[test]
fn list_gives_id_name_state_and_folder_and_nothing_else() {
    let mut a = App::new(false);
    let list = a.act("list", json!({}));
    assert_eq!(list["current"], "s-api00000", "{list}");
    let rows = list["sessions"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{list}");
    for row in rows {
        let mut keys: Vec<&String> = row.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["folder", "id", "name", "state"], "{row}");
    }
    let text = list.to_string();
    for never in [
        "\"dir\"",
        "\"session\"",
        "\"machine\"",
        "\"run\"",
        "\"shell\"",
        "\"branch\"",
        "t-01",
    ] {
        assert!(!text.contains(never), "{never} in {text}");
    }
}

#[test]
fn rename_changes_the_row_and_the_terminal_and_shows_who_with_undo() {
    let mut a = App::new(true);
    let done = a.act(
        "rename",
        json!({ "id": "s-scratch0", "name": "stripe-retry" }),
    );
    assert_eq!(
        done,
        json!({ "id": "s-scratch0", "name": "stripe-retry", "was": "scratch" })
    );
    a.node
        .wait_call(&mut a.app, "request:terminal.rename", |d| {
            d["terminal"] == "t-02" && d["name"] == "stripe-retry"
        });
    let text = a.file.text();
    assert!(
        text.contains("name = \"stripe-retry\"") && text.contains("s-scratch0"),
        "{text}"
    );
    a.app.wait_for("label:Undo").unwrap();
    let shown = a.app.screen().texts();
    assert!(
        shown
            .iter()
            .any(|t| t.contains("renamed") && t.contains("scratch") && t.contains("stripe-retry")),
        "{shown:?}"
    );
    a.app.press("label:Undo").unwrap();
    a.node
        .wait_call(&mut a.app, "request:terminal.rename", |d| {
            d["terminal"] == "t-02" && d["name"] == "scratch"
        });
    assert_eq!(a.node.calls("request:terminal.rename").len(), 2);
    let text = a.file.text();
    assert!(
        text.contains("name = \"scratch\"") && !text.contains("stripe-retry"),
        "{text}"
    );
}

#[test]
fn a_running_session_renamed_in_its_tab_still_runs_under_the_new_name() {
    let mut a = App::new(false);
    a.act("rename", json!({ "id": "s-api00000", "name": "billing" }));
    a.node
        .wait_call(&mut a.app, "request:terminal.rename", |d| {
            d["terminal"] == "t-01"
        });
    a.app.wait_for("label:Pane billing").unwrap();
    let list = a.act("list", json!({}));
    let row = list["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "s-api00000")
        .unwrap()
        .clone();
    assert_eq!(row["name"], "billing");
    assert_ne!(row["state"], "stopped", "{list}");
}

#[test]
fn open_starts_a_stopped_session_and_leaves_the_front_tab() {
    let mut a = App::new(false);
    let done = a.act("open", json!({ "id": "s-scratch0" }));
    assert_eq!(done["id"], "s-scratch0");
    assert_ne!(done["state"], "stopped", "{done}");
    a.node
        .wait_call(&mut a.app, "request:terminal.open", |_| true);
    assert!(
        a.app.screen().id("label:Pane api").is_ok(),
        "api stays in front"
    );
    assert!(a.app.screen().id("label:Pane scratch").is_err());
}

#[test]
fn focus_right_after_a_key_leaves_the_tab_and_offers_show() {
    let mut a = App::new(true);
    // A key typed in the terminal, as the other tests of a terminal type one.
    a.app.type_text("id:term:t-01", "a").unwrap();
    a.node.wait_call(&mut a.app, "input", |d| {
        d["terminal"] == "t-01" && d["text"] == "a"
    });
    let done = a.act("focus", json!({ "id": "s-scratch0" }));
    assert_eq!(
        (&done["shown"], &done["keys"]),
        (&json!(false), &json!(false)),
        "{done}"
    );
    assert!(done["note"].is_string(), "{done}");
    a.app.wait_for("label:Show").unwrap();
    assert!(a.app.screen().id("label:Pane api").is_ok());
}
