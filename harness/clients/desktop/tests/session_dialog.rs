//! What the rail and the strip ask of New session and of the part that starts terminals: a folder's "New session here…",
//! Edit session (prefilled, Save, a rename, the restart note and Restart now) and Delete from a session's tab menu,
//! the caret's "Shell in ~", and a session that is not running opened again from the strip's list. The host's session calls are answered as `app/src/sessions.rs` does.

use crate::common;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::*;
use serde_json::{Value, json};

/// The host's folders, sessions and shells, changed by the calls the shell makes, every call recorded.
#[derive(Clone)]
struct Store {
    state: Arc<Mutex<Value>>,
    log: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Store {
    fn new(node: &Node, state: Value) -> Self {
        let mut all = json!({ "folders": [], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] });
        for (k, v) in state.as_object().unwrap() {
            all[k] = v.clone();
        }
        let store = Self {
            state: Arc::new(Mutex::new(all)),
            log: Arc::default(),
        };
        for name in [
            "sessions",
            "sessionSave",
            "sessionRemove",
            "sessionMove",
            "folderSave",
            "folderRemove",
            "folderMove",
        ] {
            let me = store.clone();
            node.channel.handle(format!("orrery.{name}"), move |call| {
                let d = call.data().clone();
                me.log.lock().unwrap().push((name.to_owned(), d.clone()));
                call.reply(me.apply(name, &d));
            });
        }
        store
    }

    fn apply(&self, name: &str, d: &Value) -> Result<Value, String> {
        let mut s = self.state.lock().unwrap();
        match name {
            "sessionSave" => {
                let list = s["sessions"].as_array_mut().unwrap();
                match d["was"].as_str() {
                    Some(was) => list
                        .iter_mut()
                        .filter(|x| x["name"] == was)
                        .for_each(|x| *x = d["session"].clone()),
                    None => list.push(d["session"].clone()),
                }
            }
            "sessionRemove" => s["sessions"]
                .as_array_mut()
                .unwrap()
                .retain(|x| x["name"] != d["name"]),
            "folderSave" => s["folders"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "name": d["name"] })),
            _ => {}
        }
        Ok(s.clone())
    }

    fn wait(
        &self,
        app: &mut nsh_testing::Headless,
        name: &str,
        pred: impl Fn(&Value) -> bool,
    ) -> Value {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(v) = self
                .log
                .lock()
                .unwrap()
                .iter()
                .find(|(n, d)| n == name && pred(d))
                .map(|(_, d)| d.clone())
            {
                return v;
            }
            assert!(
                Instant::now() < end,
                "the shell never sent a matching `{name}`: {:?}",
                self.log.lock().unwrap()
            );
            app.wait(Duration::from_millis(50)).unwrap();
        }
    }
}

/// `api` (a shell in `C:/p/api`, in `payments`) runs as `t-01` and has its tab; `docs` (in `home`) is saved and not running.
fn two(node: &Node) -> (nsh_testing::Headless, Store) {
    let store = Store::new(
        node,
        json!({ "folders": [{ "name": "home", "open": true }, { "name": "payments", "open": true }], "sessions": [{ "name": "api", "folder": "payments", "dir": "C:/p/api" }, { "name": "docs", "folder": "home", "dir": "C:/p/docs" }] }),
    );
    node.terminals(json!([{ "terminal": "t-01", "name": "api", "command": "pwsh", "cwd": "C:/p/api", "state": "running" }]));
    let mut app = start_desktop(node);
    app.wait_for("id:rail >> text:payments").unwrap();
    app.wait_for("id:tabstrip >> label:Tab api").unwrap();
    (app, store)
}

fn edit(app: &mut nsh_testing::Headless) {
    app.right_click("label:Tab api").unwrap();
    app.press("id:menu >> label:Edit session…").unwrap();
    app.wait_for("text:Edit session").unwrap();
}

/// A folder's "New session here…" opens the New session dialog with that folder, and Create saves the session in it and starts it.
#[test]
fn a_folders_new_session_here_opens_the_dialog_in_that_folder() {
    let node = Node::new();
    let (mut app, store) = two(&node);
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:New session here…").unwrap();
    app.wait_for("text:New session").unwrap();
    app.wait_for("text:Opens your shell in ~").unwrap();
    app.press("text:Create").unwrap();
    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert_eq!(
        saved["session"],
        json!({ "name": "shell", "folder": "payments" })
    );
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.open", |_| true)["name"],
        "shell"
    );
}

/// Edit session (from the session's tab menu) is prefilled, and a rename alone renames the running terminal without restarting it.
#[test]
fn edit_is_prefilled_and_a_rename_alone_renames_the_running_terminal() {
    let node = Node::new();
    let (mut app, store) = two(&node);
    edit(&mut app);
    app.wait_for("text:Save").unwrap();
    app.wait_for("text:Name and folder change at once").unwrap();
    assert!(
        app.wait_for_gone("text:Applies when the session restarts", GONE)
            .is_ok()
    );
    let name = field_after(&app, "text:NAME");
    app.clear(&name).unwrap();
    app.type_text(&name, "api server").unwrap();
    app.press("text:Save").unwrap();

    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert_eq!(saved["was"], "api");
    assert_eq!(
        saved["session"],
        json!({ "name": "api server", "folder": "payments", "dir": "C:/p/api" })
    );
    let rename = node.wait_call(&mut app, "request:terminal.rename", |_| true);
    assert_eq!(rename["terminal"], "t-01");
    assert_eq!(rename["name"], "api server");
    node.never(&mut app, "request:terminal.close", |_| true);
}

/// A new directory says it applies at the next restart, and Restart now restarts the terminal in it.
#[test]
fn a_new_directory_applies_on_restart_and_restart_now_restarts_it() {
    let node = Node::new();
    let (mut app, store) = two(&node);
    edit(&mut app);
    let dir = field_after(&app, "text:DIRECTORY");
    app.clear(&dir).unwrap();
    app.type_text(&dir, "C:/p/api2").unwrap();
    app.wait_for("text:Applies when the session restarts")
        .unwrap();
    app.wait_for("text:Restarts in C:/p/api2").unwrap();
    app.press("text:Save").unwrap();

    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"]["dir"],
        "C:/p/api2"
    );
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.close", |_| true)["terminal"],
        "t-01"
    );
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["cwd"], "C:/p/api2");
    assert_eq!(open["name"], "api");
}

/// With Restart now off, Save writes the new directory and leaves the terminal running.
#[test]
fn restart_now_off_saves_and_leaves_the_terminal_running() {
    let node = Node::new();
    let (mut app, store) = two(&node);
    edit(&mut app);
    let dir = field_after(&app, "text:DIRECTORY");
    app.clear(&dir).unwrap();
    app.type_text(&dir, "C:/p/api2").unwrap();
    app.press("text:Restart now").unwrap();
    app.wait_for("text:On restart: C:/p/api2").unwrap();
    app.press("text:Save").unwrap();
    store.wait(&mut app, "sessionSave", |_| true);
    node.never(&mut app, "request:terminal.close", |_| true);
    node.never(&mut app, "request:terminal.open", |_| true);
}

/// Delete session (from the tab's menu) always asks first, then stops the terminal and removes the session.
#[test]
fn delete_stops_the_terminal_and_removes_the_session() {
    let node = Node::new();
    let (mut app, store) = two(&node);
    app.right_click("label:Tab api").unwrap();
    app.press("id:menu >> label:Delete session…").unwrap();
    // It always asks first.
    app.wait_for("text:Delete session api?").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
    app.press("text:/^Delete$/").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.close", |_| true)["terminal"],
        "t-01"
    );
    assert_eq!(
        store.wait(&mut app, "sessionRemove", |_| true),
        json!({ "name": "api" })
    );
}

/// A session with no tab and no terminal, picked in the strip's list, gets its terminal started in its directory with its shell.
#[test]
fn a_session_not_running_starts_when_opened_from_the_strips_list() {
    let node = Node::new();
    let (mut app, _) = two(&node);
    // docs is in home: bring it in front, then pick it in the strip's list of sessions with no tab.
    app.press("id:rail >> text:home").unwrap();
    app.wait_for("label:1 more sessions").unwrap();
    app.press("id:strip-more").unwrap();
    app.press("id:menu >> label:docs · stopped").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["name"], "docs");
    assert_eq!(open["cwd"], "C:/p/docs");
    assert_eq!(open["command"], "pwsh");
}

/// The caret's "Shell in ~" saves a shell session and starts it in the home folder in one press.
#[test]
fn shell_in_home_is_one_press() {
    let node = Node::new();
    let (mut app, store) = two(&node);
    // The caret beside the rail header's +.
    app.press("label:More ways to start").unwrap();
    app.press("id:menu >> label:Shell in ~").unwrap();
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"],
        json!({ "name": "shell" })
    );
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["cwd"], "C:/Users/me");
    assert_eq!(open["name"], "shell");
}
