//! The host's sessions store, faked (`orrery.sessions` and its calls, as `app/src/sessions.rs` answers them: the
//! whole list after each), for the tests of the rail, its menus and Go to: `use crate::common::sessions as store;`.
//! One module for every file, so `NEXT_FILE` gives each `HostFile` a folder of its own.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use crate::common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};

/// The fake store: the folders and sessions, and every call made to it, in order.
#[derive(Clone)]
pub struct Store {
    state: Arc<Mutex<(Vec<Value>, Vec<Value>)>>,
    pub log: Arc<Mutex<Vec<(String, Value)>>>,
}

fn take_out(list: &mut Vec<Value>, name: &str) -> Option<Value> {
    let i = list.iter().position(|v| v["name"] == name)?;
    Some(list.remove(i))
}
fn put(list: &mut Vec<Value>, v: Value, before: &Value) {
    let at = before
        .as_str()
        .and_then(|b| list.iter().position(|x| x["name"] == b))
        .unwrap_or(list.len());
    list.insert(at, v);
}

impl Store {
    /// Answers these calls on `node`'s channel over `folders` and `sessions`.
    pub fn new(node: &Node, folders: Value, sessions: Value) -> Self {
        let store = Store {
            state: Arc::new(Mutex::new((
                folders.as_array().unwrap().clone(),
                sessions.as_array().unwrap().clone(),
            ))),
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
            "folderOpen",
            "folderPin",
            "lineSave",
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
        let mut st = self.state.lock().unwrap();
        let (folders, sessions) = &mut *st;
        match name {
            "sessionSave" => {
                let s = d["session"].clone();
                let new = s["name"].as_str().unwrap_or_default();
                if d["was"] != new && sessions.iter().any(|x| x["name"] == new) {
                    return Err(refused(
                        &format!("A session named {new} exists already"),
                        "Type another name.",
                    ));
                }
                match d["was"]
                    .as_str()
                    .and_then(|w| sessions.iter().position(|x| x["name"] == w))
                {
                    Some(i) => sessions[i] = s,
                    None => sessions.push(s),
                }
            }
            "sessionRemove" => drop(take_out(sessions, d["name"].as_str().unwrap_or_default())),
            "sessionMove" => {
                let mut s = take_out(sessions, d["name"].as_str().unwrap_or_default())
                    .ok_or("no such session")?;
                match d["folder"].as_str() {
                    Some(f) => s["folder"] = json!(f),
                    None => drop(s.as_object_mut().unwrap().remove("folder")),
                }
                put(sessions, s, &d["before"]);
            }
            "folderSave" => {
                let new = d["name"].as_str().unwrap_or_default().to_owned();
                if d["was"] != new.as_str() && folders.iter().any(|x| x["name"] == new) {
                    return Err(refused(
                        &format!("A folder named {new} exists already"),
                        "Type another name.",
                    ));
                }
                match d["was"].as_str() {
                    Some(was) => {
                        for f in folders.iter_mut().filter(|f| f["name"] == was) {
                            f["name"] = json!(new);
                        }
                        for s in sessions.iter_mut().filter(|s| s["folder"] == was) {
                            s["folder"] = json!(new);
                        }
                    }
                    None => {
                        let mut f = json!({ "name": new });
                        if d["description"].is_string() {
                            f["description"] = d["description"].clone();
                        }
                        // A place: open, pinned only when asked.
                        if d["view"].is_string() {
                            f["view"] = d["view"].clone();
                            f["open"] = json!(true);
                            if d["pinned"] == true {
                                f["pinned"] = json!(true);
                            }
                        }
                        folders.push(f);
                    }
                }
            }
            "folderRemove" => {
                let n = d["name"].as_str().unwrap_or_default();
                drop(take_out(folders, n));
                for s in sessions.iter_mut().filter(|s| s["folder"] == n) {
                    s.as_object_mut().unwrap().remove("folder");
                }
            }
            // As the host writes it: an open folder has `open = true`, a closed one no key.
            "folderOpen" => {
                for f in folders.iter_mut().filter(|f| f["name"] == d["name"]) {
                    match d["open"].as_bool() {
                        Some(true) => f["open"] = json!(true),
                        _ => drop(f.as_object_mut().unwrap().remove("open")),
                    }
                }
            }
            "folderPin" => {
                for f in folders.iter_mut().filter(|f| f["name"] == d["name"]) {
                    pin(f, d["pinned"] == true);
                }
            }
            // A folder's line by its name, a session's by its id; an empty one goes.
            "lineSave" => {
                let (row, key) = match d["folder"].as_str() {
                    Some(f) => (folders.iter_mut().find(|x| x["name"] == f), "description"),
                    None => (
                        sessions.iter_mut().find(|x| x["id"] == d["session"]),
                        "line",
                    ),
                };
                let row = row.ok_or("no such folder or session")?;
                match d["text"].as_str().map(str::trim).unwrap_or_default() {
                    "" => drop(row.as_object_mut().unwrap().remove(key)),
                    text => row[key] = json!(text),
                }
            }
            "folderMove" => {
                let mut f = take_out(folders, d["name"].as_str().unwrap_or_default())
                    .ok_or("no such folder")?;
                if let Some(on) = d["pinned"].as_bool() {
                    pin(&mut f, on);
                }
                put(folders, f, &d["before"]);
            }
            _ => {}
        }
        Ok(
            json!({ "folders": folders, "sessions": sessions, "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }),
        )
    }

    /// The data of every `name` call, in order.
    pub fn calls(&self, name: &str) -> Vec<Value> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, d)| d.clone())
            .collect()
    }

    /// Waits for a `name` call `pred` takes; the test fails when none comes.
    pub fn wait(&self, app: &mut Headless, name: &str, pred: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..300 {
            if let Some(v) = self.calls(name).into_iter().find(|v| pred(v)) {
                return v;
            }
            app.wait(std::time::Duration::from_millis(50)).unwrap();
        }
        panic!(
            "no matching `{name}`; the store heard: {:?}",
            self.log.lock().unwrap()
        );
    }

    /// Lets the shell run a while, then checks no `name` call came.
    pub fn never(&self, app: &mut Headless, name: &str) {
        app.wait(std::time::Duration::from_millis(400)).unwrap();
        assert!(
            self.calls(name).is_empty(),
            "`{name}` must not have come: {:?}",
            self.calls(name)
        );
    }
}

/// The extensions the window knows: `web`, whose page fills folders, and `notes`, whose pad does not. Answers every
/// `panes` the shell posts, in order: the copies the host would run.
pub fn pages(node: &Node) -> Arc<Mutex<Vec<Value>>> {
    let kinds = json!({ "kinds": [
        { "kind": "web:page", "ext": "web", "pane": "page", "title": "Web page", "extTitle": "Web", "items": false, "folder": { "many": true } },
        { "kind": "notes:pad", "ext": "notes", "pane": "pad", "title": "Pad", "items": false },
    ], "actions": [] });
    node.channel
        .handle("orrery.paneKinds", move |call| call.resolve(kinds.clone()));
    let posts: Arc<Mutex<Vec<Value>>> = Arc::default();
    let log = Arc::clone(&posts);
    node.channel.handle("orrery.panes", move |call| {
        log.lock().unwrap().push(call.data()["panes"].clone());
    });
    posts
}

fn pin(folder: &mut Value, on: bool) {
    folder["open"] = json!(true);
    if on {
        folder["pinned"] = json!(true);
    } else {
        folder.as_object_mut().unwrap().remove("pinned");
    }
}

/// Two loose sessions (a shell at home, docs-site in a repository), payments with api, infra with tf.
pub fn fixture(node: &Node) -> Store {
    Store::new(
        node,
        json!([{ "name": "payments" }, { "name": "infra" }]),
        json!([
            { "name": "shell" },
            { "name": "docs", "dir": "C:/Users/me/code/docs-site", "branch": "main" },
            { "name": "api", "folder": "payments", "dir": "C:\\Users\\me\\code\\payments-service", "branch": "main", "run": "claude" },
            { "name": "tf", "folder": "infra", "dir": "C:/Users/me/code/infra" },
        ]),
    )
}

/// The same sessions as `fixture` as the host lists them since decision 0179 (every session in a folder): the open
/// folder `home` in front holds shell and docs; payments and infra are closed, with api and tf.
pub fn fixture_folders(node: &Node) -> Store {
    Store::new(
        node,
        json!([{ "name": "home", "open": true, "shown": true }, { "name": "payments" }, { "name": "infra" }]),
        json!([
            { "name": "shell", "folder": "home" },
            { "name": "docs", "folder": "home", "dir": "C:/Users/me/code/docs-site", "branch": "main" },
            { "name": "api", "folder": "payments", "dir": "C:/Users/me/code/payments-service", "branch": "main", "run": "claude" },
            { "name": "tf", "folder": "infra", "dir": "C:/Users/me/code/infra" },
        ]),
    )
}

// ── The host's real store, over a real file ─────────────────────────────────────────────────────────────────────

static NEXT_FILE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The host's own store (`app/src/sessions.rs`: `sessions`, the folder and session calls, `tabs`, `tabsSave`) answering
/// on `node` over a `config-ade.toml` written in a temp folder: what the file says is read as the app reads it
/// (the `home` folder made, `open` and `shown` read), and what the shell saves is in `text()` after. The folder goes
/// when this is dropped; nothing of the person's home is read or written.
pub struct HostFile {
    dir: std::path::PathBuf,
}

impl HostFile {
    pub fn new(node: &Node, toml: &str) -> Self {
        let n = NEXT_FILE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "orrery-desktop-hostfile-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config-ade.toml"), toml).unwrap();
        let me = Self { dir };
        me.serve(node);
        me
    }

    /// Answers on another node too: a second start over the same file.
    pub fn serve(&self, node: &Node) {
        let (file, workspace) = (self.dir.join("config-ade.toml"), self.dir.join("workspace"));
        for name in [
            "sessions",
            "sessionSave",
            "sessionRemove",
            "sessionMove",
            "folderSave",
            "folderRemove",
            "folderMove",
            "folderOpen",
            "folderPin",
            "lineSave",
        ] {
            let (file, workspace) = (file.clone(), workspace.clone());
            node.on(name, move |d| {
                orrery_app::sessions::answer(&file, &workspace, name, d)
            });
        }
        for name in ["tabs", "tabsSave"] {
            let (file, workspace) = (file.clone(), workspace.clone());
            node.on(name, move |d| {
                orrery_app::sessions::tabs(&file, &workspace, name, d)
            });
        }
    }

    /// The file as it is now.
    pub fn text(&self) -> String {
        std::fs::read_to_string(self.dir.join("config-ade.toml")).unwrap()
    }
}

impl Drop for HostFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
