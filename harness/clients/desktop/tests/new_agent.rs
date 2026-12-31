//! New session, pressed and typed through: the defaults, a shell, an agent with its model and effort, a new folder,
//! the directory's branch and a new worktree, a refusal, the first prompt's question, Cancel. The host's session
//! calls (`sessions`, `sessionSave`, `folderSave`…) are answered here as `app/src/sessions.rs` answers them.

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
    /// The next `sessionSave` is refused with this.
    refuse: Arc<Mutex<Option<String>>>,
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
            refuse: Arc::default(),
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
                if let Some(why) = self.refuse.lock().unwrap().take() {
                    return Err(why);
                }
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
            // A new folder is open in the top bar, as the host writes it (decision 0179).
            "folderSave" => s["folders"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "name": d["name"], "open": true })),
            "folderOpen" => s["folders"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .filter(|f| f["name"] == d["name"])
                .for_each(|f| f["open"] = d["open"].clone()),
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

    fn sent(&self, name: &str) -> usize {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == name)
            .count()
    }
}

/// No session open: the rail's + opens the New session dialog, its launchers read.
fn dialog(node: &Node, state: Value) -> (nsh_testing::Headless, Store) {
    let store = Store::new(node, state);
    let mut app = start(node);
    app.wait_for("text:No session open").unwrap();
    app.press("id:rail >> label:New session").unwrap();
    app.wait_for("text:Codex").unwrap();
    (app, store)
}

/// While the agents are checked, each one's card is there with "checking" and takes no press; then each says its
/// own state: installed (a card to pick) or not installed.
#[test]
fn each_agent_card_says_checking_then_its_own_state() {
    let node = Node::new();
    let list = |found: Value| {
        json!([
            { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": [], "install": null, "glyph": "X", "found": found },
            { "ext": "pi", "id": "pi", "title": "Pi", "command": "pi", "args": [], "install": "https://example.test/pi", "found": if found.is_null() { Value::Null } else { json!(false) } },
        ])
    };
    node.channel.handle("orrery.launchers", move |call| {
        if call.data()["probe"] == false {
            return call.reply(Ok(list(Value::Null)));
        }
        // The check takes its time, as the host's does: answered from its own thread.
        let found = list(json!(true));
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            call.reply(Ok(found));
        });
    });
    let _store = Store::new(&node, json!({}));
    let mut app = start(&node);
    app.wait_for("text:No session open").unwrap();
    app.press("id:rail >> label:New session").unwrap();
    app.wait_for("label:Codex, checking").unwrap();
    app.wait_for("label:Pi, checking").unwrap();
    app.wait_for("text:Checking which agent CLIs are installed…")
        .unwrap();
    app.wait_for("label:Pi, not installed").unwrap();
    assert!(app.wait_for_gone("label:Codex, checking", GONE).is_ok());
    assert!(
        app.wait_for_gone("text:Checking which agent CLIs are installed…", GONE)
            .is_ok()
    );
    app.press("label:Codex").unwrap();
    app.wait_for("text:/Runs Codex in/").unwrap();
}

#[test]
fn the_defaults_are_the_system_shell_the_home_folder_and_the_home_directory() {
    let node = Node::new();
    let (mut app, _) = dialog(&node, json!({}));
    app.wait_for("text:System shell").unwrap();
    // With no folder at all the Folder field offers `home` (never "No folder").
    app.wait_for("text:home").unwrap();
    assert!(app.screen().id("text:No folder").is_err());
    app.wait_for("text:Your terminal’s default · ~").unwrap();
    app.wait_for("text:Opens your shell in ~").unwrap();
    app.wait_for("text:Any directory. Not a repository, so no branch to pick.")
        .unwrap();
    // A shell: no model, no effort, no first prompt, no branch.
    for gone in [
        "text:MODEL",
        "text:EFFORT",
        "text:FIRST PROMPT",
        "text:BRANCH",
    ] {
        assert!(
            app.wait_for_gone(gone, GONE).is_ok(),
            "{gone} is drawn for a shell"
        );
    }
    // Not installed: said, not offered.
    app.wait_for("text:/not installed/").unwrap();
}

#[test]
fn create_with_the_system_shell_saves_then_starts_it_in_the_home_folder() {
    let node = Node::new();
    let (mut app, store) = dialog(&node, json!({}));
    app.press("text:Create").unwrap();
    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert_eq!(saved["session"], json!({ "name": "shell" }));
    assert!(saved["was"].is_null());
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["command"], "pwsh");
    assert_eq!(open["args"], json!(["-NoLogo"]));
    assert_eq!(open["cwd"], "C:/Users/me");
    assert_eq!(open["name"], "shell");
    app.wait_for_gone("text:Opens your shell in ~", GONE)
        .unwrap();
}

#[test]
fn a_configured_default_shell_is_picked_and_runs_its_command() {
    let node = Node::new();
    let shells = json!([{ "name": "bash", "command": "bash.exe", "args": ["-l"] }, { "name": "cmd", "command": "cmd.exe", "args": [] }]);
    let (mut app, store) = dialog(&node, json!({ "shells": shells, "shell": "bash" }));
    // Set as the default: no System shell to pick.
    app.wait_for("text:cmd").unwrap();
    assert!(app.wait_for_gone("text:System shell", GONE).is_ok());
    app.press("text:Create").unwrap();
    // The default is not written: the session follows `[terminal] shell`.
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"],
        json!({ "name": "bash" })
    );
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["command"], "bash.exe");
    assert_eq!(open["args"], json!(["-l"]));
    assert_eq!(open["name"], "bash");
}

#[test]
fn another_shell_picked_is_saved_with_the_session() {
    let node = Node::new();
    let shells = json!([{ "name": "bash", "command": "bash.exe", "args": [] }, { "name": "cmd", "command": "cmd.exe", "args": [] }]);
    let (mut app, store) = dialog(&node, json!({ "shells": shells, "shell": "bash" }));
    app.press("text:cmd").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"],
        json!({ "name": "cmd", "shell": "cmd" })
    );
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.open", |_| true)["command"],
        "cmd.exe"
    );
}

#[test]
fn an_agent_shows_model_and_effort_and_starts_through_its_launcher() {
    let node = Node::new();
    node.answer(
        "launchers",
        json!([{ "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "resume": ["--resume", "{session}"], "glyph": "C", "color": "#d97757", "found": true,
                 "models": ["sonnet", "opus"], "model": ["--model", "{model}"], "efforts": ["low", "medium", "high"], "effort": ["--effort", "{effort}"], "env": { "PROBE": "1" } },
               { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": ["--full-auto"], "install": null, "state": "bell", "found": true }]),
    );
    let (mut app, store) = dialog(&node, json!({}));
    app.press("text:Claude Code").unwrap();
    app.wait_for("text:MODEL").unwrap();
    app.wait_for("text:EFFORT").unwrap();
    app.wait_for("text:FIRST PROMPT").unwrap();
    app.wait_for("text:Runs Claude Code in ~").unwrap();
    app.press("text:high").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"],
        json!({ "name": "claude", "run": "claude" })
    );
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["command"], "claude");
    assert_eq!(open["args"], json!(["--effort", "high"]));
    assert_eq!(open["name"], "claude");
    assert_eq!(open["state"], "hooks");
    assert_eq!(open["env"], json!({ "PROBE": "1" }));
}

#[test]
fn new_folder_is_typed_in_place_and_made_first() {
    let node = Node::new();
    let (mut app, store) = dialog(&node, json!({ "folders": [{ "name": "infra" }] }));
    // The Folder field starts on infra, the first folder; its list ends with New folder….
    let folder = field_after(&app, "text:FOLDER");
    app.press(&folder).unwrap();
    app.press("text:New folder…").unwrap();
    app.type_text("text:New folder’s name", "payments").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        store.wait(&mut app, "folderSave", |_| true)["name"],
        "payments"
    );
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"]["folder"],
        "payments"
    );
}

/// The button beside Folder opens the name field with no trip through the list; it is the Directory button's size.
#[test]
fn the_new_folder_button_opens_the_name_field() {
    let node = Node::new();
    let (mut app, store) = dialog(&node, json!({ "folders": [{ "name": "infra" }] }));
    let size = |sel: &str| {
        let r = rect(&app, sel);
        (r.w.round(), r.h.round())
    };
    assert_eq!(size("label:New folder"), (28.0, 28.0));
    // The Directory button is the field's height, as this one.
    assert_eq!(size("label:Choose a folder…"), (28.0, 28.0));
    app.press("label:New folder").unwrap();
    app.type_text("text:New folder’s name", "payments").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        store.wait(&mut app, "folderSave", |_| true)["name"],
        "payments"
    );
}

/// A repository at `C:/p/shop` on `main`, with `fix/login`; a worktree added at once.
fn shop_repo(node: &Node) {
    node.on("git", |d: &Value| {
        let args: Vec<&str> = d["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
        let shop = d["folder"].as_str().unwrap_or_default().starts_with("C:/p/shop");
        let big = d["folder"].as_str().unwrap_or_default().starts_with("C:/p/big");
        Ok(match args.first().copied() {
            Some("rev-parse") if big => json!({ "code": 0, "out": "C:/p/big\nmain\n", "err": "" }),
            Some("branch") if big && !args.contains(&"--remotes") => json!({ "code": 0, "out": format!("main\n{}", (1..=12).map(|i| format!("b{i:02}\n")).collect::<String>()), "err": "" }),
            Some("rev-parse") if shop => json!({ "code": 0, "out": "C:/p/shop\nmain\n", "err": "" }),
            Some("branch") if args.contains(&"--remotes") => json!({ "code": 0, "out": "origin/HEAD\norigin/main\norigin/feat/pay\n", "err": "" }),
            Some("branch") => json!({ "code": 0, "out": "main\nfix/login\n", "err": "" }),
            Some("worktree") => json!({ "code": 0, "out": "Preparing worktree (checking out 'fix/login')\n", "err": "" }),
            _ => json!({ "code": 128, "out": "", "err": "fatal: not a git repository" }),
        })
    });
}

fn type_dir(app: &mut nsh_testing::Headless, dir: &str) {
    let field = field_after(app, "text:DIRECTORY");
    app.type_text(&field, dir).unwrap();
}

#[test]
fn branch_and_worktree_appear_only_for_a_repository() {
    let node = Node::new();
    shop_repo(&node);
    let (mut app, _) = dialog(&node, json!({}));
    // The home folder is no repository.
    app.wait_for("text:Any directory. Not a repository, so no branch to pick.")
        .unwrap();
    assert!(app.wait_for_gone("text:BRANCH", GONE).is_ok());
    type_dir(&mut app, "C:/p/shop");
    app.wait_for("text:A repository: pick its branch, or a new worktree.")
        .unwrap();
    app.wait_for("text:BRANCH").unwrap();
    app.wait_for("text:In a new worktree").unwrap();
    app.wait_for("text:checked out: main").unwrap();
    let head = node.wait_call(&mut app, "git", |d| {
        d["args"][0] == "rev-parse" && d["folder"] == "C:/p/shop"
    });
    assert_eq!(head["machine"], orrery_app::machines::LOCAL);
}

#[test]
fn in_a_new_worktree_adds_it_then_saves_and_starts_the_session_there() {
    let node = Node::new();
    shop_repo(&node);
    let (mut app, store) = dialog(&node, json!({}));
    type_dir(&mut app, "C:/p/shop");
    app.wait_for("text:checked out: main").unwrap();
    app.press("text:main").unwrap();
    app.press("text:fix/login").unwrap();
    app.press("text:In a new worktree").unwrap();
    app.wait_for("text:→ C:/p/shop-worktrees/fix-login")
        .unwrap();
    node.never(&mut app, "git", |d| d["args"][0] == "worktree");
    app.press("text:Create").unwrap();

    let add = node.wait_call(&mut app, "git", |d| d["args"][0] == "worktree");
    assert_eq!(
        add["args"],
        json!([
            "worktree",
            "add",
            "C:/p/shop-worktrees/fix-login",
            "fix/login"
        ])
    );
    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert_eq!(
        saved["session"],
        json!({ "name": "shop", "dir": "C:/p/shop-worktrees/fix-login", "branch": "fix/login", "worktree": true })
    );
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.open", |_| true)["cwd"],
        "C:/p/shop-worktrees/fix-login"
    );
}

/// Another branch than the one checked out goes in a new worktree with no press on the switch: it is on and locked
/// (a press on it changes nothing), and Create adds the worktree. It was a refusal before ("turn In a new worktree
/// on"), which a Mac user got with the switch turned on by hand: a Return after the click had turned it off unseen.
#[test]
fn another_branch_goes_in_a_new_worktree_without_the_switch() {
    let node = Node::new();
    shop_repo(&node);
    let (mut app, store) = dialog(&node, json!({}));
    type_dir(&mut app, "C:/p/shop");
    app.wait_for("text:checked out: main").unwrap();
    app.press("text:main").unwrap();
    app.press("text:fix/login").unwrap();
    app.wait_for("text:→ C:/p/shop-worktrees/fix-login")
        .unwrap();
    // Locked: a press leaves it on.
    app.press("text:In a new worktree").unwrap();
    app.wait_for("text:→ C:/p/shop-worktrees/fix-login")
        .unwrap();
    app.press("text:Create").unwrap();

    let add = node.wait_call(&mut app, "git", |d| d["args"][0] == "worktree");
    assert_eq!(
        add["args"],
        json!([
            "worktree",
            "add",
            "C:/p/shop-worktrees/fix-login",
            "fix/login"
        ])
    );
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"]["dir"],
        "C:/p/shop-worktrees/fix-login"
    );
}

/// The branch list has two groups: the branches here under Local, origin's that are not here yet under Origin (never
/// its HEAD, never one that is here already). One from Origin is added as a worktree by its own name: git makes the
/// branch, tracking origin's.
#[test]
fn the_branches_are_grouped_local_and_origin_and_an_origin_one_is_added_by_its_name() {
    let node = Node::new();
    shop_repo(&node);
    let (mut app, store) = dialog(&node, json!({}));
    type_dir(&mut app, "C:/p/shop");
    app.wait_for("text:checked out: main").unwrap();
    node.wait_call(&mut app, "git", |d| d["args"][2] == "--remotes");
    app.press("text:main").unwrap();
    app.wait_for("id:menu >> text:LOCAL").unwrap();
    app.wait_for("id:menu >> text:ORIGIN").unwrap();
    app.wait_for("id:menu >> text:fix/login").unwrap();
    assert!(
        app.screen().id("id:menu >> text:origin/main").is_err(),
        "main is here already"
    );
    assert!(app.screen().id("id:menu >> text:origin/HEAD").is_err());
    app.press("id:menu >> text:origin/feat/pay").unwrap();
    app.press("text:In a new worktree").unwrap();
    app.wait_for("text:→ C:/p/shop-worktrees/feat-pay").unwrap();
    app.press("text:Create").unwrap();
    let add = node.wait_call(&mut app, "git", |d| d["args"][0] == "worktree");
    assert_eq!(
        add["args"],
        json!([
            "worktree",
            "add",
            "C:/p/shop-worktrees/feat-pay",
            "feat/pay"
        ])
    );
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"]["branch"],
        "feat/pay"
    );
}

/// More than ten branches: the list has a filter field over it, and the one picked is still the session's.
#[test]
fn a_branch_picked_from_a_long_list_is_the_sessions() {
    let node = Node::new();
    shop_repo(&node);
    let (mut app, store) = dialog(&node, json!({}));
    type_dir(&mut app, "C:/p/big");
    app.wait_for("text:checked out: main").unwrap();
    node.wait_call(&mut app, "git", |d| d["args"][2] == "--remotes");
    app.press("text:main").unwrap();
    app.wait_for("id:menu >> text:b07").unwrap();
    app.press("id:menu >> text:b07").unwrap();
    app.wait_for("text:b07").unwrap();
    assert!(app.wait_for_gone("id:menu", GONE).is_ok());
    app.press("text:In a new worktree").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"]["branch"],
        "b07"
    );
}

#[test]
fn a_refusal_shows_the_hosts_words_and_starts_nothing() {
    let node = Node::new();
    let (mut app, store) = dialog(&node, json!({}));
    *store.refuse.lock().unwrap() = Some(refused(
        "A session named shell exists already",
        "type another name",
    ));
    app.press("text:Create").unwrap();
    app.wait_for("text:/A session named shell exists already\\. type another name/")
        .unwrap();
    // Still on the dialog, to fix and create again.
    app.wait_for("text:Opens your shell in ~").unwrap();
    node.never(&mut app, "request:terminal.open", |_| true);
}

#[test]
fn a_name_typed_is_the_sessions() {
    let node = Node::new();
    let (mut app, store) = dialog(&node, json!({ "sessions": [{ "name": "shell" }] }));
    // Taken: the default is made unique.
    app.wait_for("text:shell 2").unwrap();
    let name = field_after(&app, "text:NAME");
    app.type_text(&name, "api server").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"]["name"],
        "api server"
    );
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.open", |_| true)["name"],
        "api server"
    );
}

#[test]
fn the_first_prompt_is_sent_only_after_yes() {
    let node = Node::new();
    let (mut app, _) = dialog(&node, json!({}));
    app.press("text:Claude Code").unwrap();
    app.type_text(
        "text:/optional: what the agent should do first/",
        "fix the login bug",
    )
    .unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.open", |_| true)["command"],
        "claude"
    );
    // Nothing to look at until its program is ready.
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(app.screen().id("text:Send to claude?").is_err());
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-11", "seq": 1, "text": "\x1b[?2004h> " }),
    )
    .unwrap();
    app.wait_for("text:Send to claude?").unwrap();
    node.never(&mut app, "terminalSend", |_| true);
    settled(&mut app);
    app.press("text:Send").unwrap();
    let typed = node.wait_call(&mut app, "terminalSend", |_| true);
    assert_eq!(typed["terminal"], "t-11");
    assert_eq!(typed["text"], "\u{1b}[200~fix the login bug\u{1b}[201~\r");
    node.never(&mut app, "input", |_| true);
}

#[test]
fn cancel_sends_nothing() {
    let node = Node::new();
    let (mut app, store) = dialog(&node, json!({}));
    app.press("text:Codex").unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Runs Codex in ~", GONE).unwrap();
    node.never(&mut app, "request:terminal.open", |_| true);
    assert_eq!(store.sent("sessionSave"), 0);
}

#[test]
fn the_dialog_is_600_wide_with_run_cards_three_a_row_32_high() {
    let node = Node::new();
    let (app, _) = dialog(&node, json!({}));
    let mid = |r: Rect| r.y + r.h / 2.0;
    let boxes: Vec<Rect> = app
        .screen()
        .layout_nodes()
        .into_iter()
        .filter(|n| !n.hidden)
        .map(|n| Rect {
            x: n.bounds.origin.x.0,
            y: n.bounds.origin.y.0,
            w: n.bounds.size.width.0,
            h: n.bounds.size.height.0,
        })
        .collect();
    let around = |t: Rect, h: f32| {
        boxes
            .iter()
            .copied()
            .filter(|b| {
                (b.h - h).abs() < 0.5
                    && b.x <= t.x
                    && t.x < b.x + b.w
                    && b.y <= t.y
                    && t.y < b.y + b.h
            })
            .last()
    };
    let name = rect(&app, "text:NAME");
    assert!(
        boxes
            .iter()
            .any(|b| (b.w - 600.0).abs() < 0.5 && b.x < name.x && name.x < b.x + b.w),
        "no 600-point dialog around NAME"
    );
    // System shell, Claude Code, Codex on one line; Pi (not installed) starts the next, a card and a gap lower.
    let [shell, claude, codex] =
        ["text:System shell", "text:Claude Code", "text:Codex"].map(|s| rect(&app, s));
    let pi = rect(&app, "text:Pi");
    assert!(
        (mid(shell) - mid(claude)).abs() < 1.0 && (mid(claude) - mid(codex)).abs() < 1.0,
        "the first three cards share a row"
    );
    assert!(shell.x < claude.x && claude.x < codex.x);
    assert!(
        (mid(pi) - mid(shell) - 38.0).abs() < 1.0,
        "the fourth card is one row (32 + 6) lower: {pi:?} {shell:?}"
    );
    let card = around(codex, 32.0).expect("Codex's card is 32 high");
    assert!(
        (card.w - around(shell, 32.0).expect("a 32-high card").w).abs() < 0.5,
        "the cards share the width"
    );
    // Not installed: said at the card's right, on the name's line.
    let note = rect(&app, "text:not installed");
    assert!(note.x > pi.x && (mid(note) - mid(pi)).abs() < 1.5);
}

#[test]
fn new_session_defaults_preselect_run_propose_the_branch_and_place_the_worktree() {
    let node = Node::new();
    shop_repo(&node);
    let defaults = json!({ "run": "claude", "branch": "agent/{name}", "worktrees": "{repo}-wt" });
    let (mut app, store) = dialog(&node, json!({ "defaults": defaults }));
    app.wait_for("text:Runs Claude Code in ~").unwrap();
    type_dir(&mut app, "C:/p/shop");
    app.wait_for("text:checked out: main").unwrap();
    app.press("text:main").unwrap();
    app.press("text:+ New branch…").unwrap();
    app.press("text:In a new worktree").unwrap();
    // No name typed: `{name}` has nothing to stand for, so nothing is proposed yet.
    assert!(app.wait_for_gone("text:/→ /", GONE).is_ok());
    let name = field_after(&app, "text:NAME");
    app.type_text(&name, "Fix Login").unwrap();
    app.wait_for("text:→ C:/p/shop-wt/agent-fix-login").unwrap();
    app.press("text:Create").unwrap();
    let add = node.wait_call(&mut app, "git", |d| d["args"][0] == "worktree");
    assert_eq!(
        add["args"],
        json!([
            "worktree",
            "add",
            "-b",
            "agent/fix-login",
            "C:/p/shop-wt/agent-fix-login"
        ])
    );
    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert_eq!(
        saved["session"],
        json!({ "name": "Fix Login", "dir": "C:/p/shop-wt/agent-fix-login", "branch": "agent/fix-login", "run": "claude", "worktree": true })
    );
}

#[test]
fn a_default_run_names_a_shell_or_falls_back_to_the_default_one() {
    let node = Node::new();
    let shells = json!([{ "name": "bash", "command": "bash.exe", "args": [] }]);
    let (mut app, store) = dialog(
        &node,
        json!({ "shells": shells, "defaults": { "run": "bash" } }),
    );
    app.wait_for("text:Opens your shell in ~").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"],
        json!({ "name": "bash", "shell": "bash" })
    );

    // Pi is not installed: the system shell, said nowhere.
    let node = Node::new();
    let (mut app, store) = dialog(&node, json!({ "defaults": { "run": "pi" } }));
    app.wait_for("text:Opens your shell in ~").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"],
        json!({ "name": "shell" })
    );
}

/// A view's `run(name, args)`, as the host relays it.
fn view_run(app: &mut nsh_testing::Headless, id: &str, name: &str, args: Value) {
    let ask = json!({ "op": "run", "name": name, "args": args });
    app.send_host_event(
        "view.ask",
        json!({ "id": id, "key": "backlog:backlog", "ext": "backlog", "ask": ask }),
    )
    .unwrap();
}

/// Audit B10: `shell.can agent.new.prompt` answers true, with nothing opened; an unknown capability answers false.
#[test]
fn shell_can_says_agent_new_takes_a_prompt_and_opens_nothing() {
    let node = Node::new();
    let _store = Store::new(&node, json!({}));
    let mut app = start(&node);
    app.wait_for("text:No session open").unwrap();
    view_run(&mut app, "c1", "shell.can", json!(["agent.new.prompt"]));
    let a = node.wait_call(&mut app, "answer", |d| d["id"] == "c1");
    assert_eq!(
        (a["ok"].clone(), a["value"].clone()),
        (json!(true), json!(true)),
        "{a}"
    );
    view_run(&mut app, "c2", "shell.can", json!(["teleport"]));
    assert_eq!(
        node.wait_call(&mut app, "answer", |d| d["id"] == "c2")["value"],
        false
    );
    assert!(
        app.wait_for_gone("text:Create", GONE).is_ok(),
        "New session opened"
    );
}

/// Audit B10: `agent.new <folder> <prompt>` opens New session in that directory with the prompt as its first prompt;
/// Create starts the agent, and the prompt is typed only after the person says yes.
#[test]
fn agent_new_with_a_prompt_seeds_the_first_prompt() {
    let node = Node::new();
    let store = Store::new(&node, json!({}));
    let mut app = start(&node);
    app.wait_for("text:No session open").unwrap();
    view_run(
        &mut app,
        "c1",
        "agent.new",
        json!(["C:/p/shop", "Fix login\n\nUsers get a 500."]),
    );
    app.wait_for("text:FIRST PROMPT").unwrap();
    app.press("text:Claude Code").unwrap();
    app.wait_for("text:Runs Claude Code in C:/p/shop").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        store.wait(&mut app, "sessionSave", |_| true)["session"]["dir"],
        "C:/p/shop"
    );
    // Several lines wait for the program's paste mode, and so does the question: until then there is nothing to look at.
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(app.screen().id("text:Send to shop?").is_err());
    view_run(&mut app, "c2", "agent.new", json!(["C:/p/other"]));
    app.wait_for("text:Opens your shell in C:/p/other").unwrap();
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-11", "seq": 1, "text": "\x1b[?2004h> " }),
    )
    .unwrap();
    // A screen opened meanwhile is not replaced by the question: it comes once that one is closed.
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(app.screen().id("text:Send to shop?").is_err());
    app.press("text:Cancel").unwrap();
    app.wait_for("text:Send to shop?").unwrap();
    app.wait_for("text:/shop just started. If it is asking something/")
        .unwrap();
    settled(&mut app);
    app.press("text:Send").unwrap();
    let typed = node.wait_call(&mut app, "terminalSend", |_| true);
    assert_eq!(
        typed["text"],
        "\u{1b}[200~Fix login\r\rUsers get a 500.\u{1b}[201~\r"
    );
}

/// A seeded prompt with a shell picked is refused with what to do, not dropped.
#[test]
fn a_seeded_prompt_with_a_shell_is_refused_with_the_fix() {
    let node = Node::new();
    let store = Store::new(&node, json!({}));
    let mut app = start(&node);
    app.wait_for("text:No session open").unwrap();
    view_run(
        &mut app,
        "c1",
        "agent.new",
        json!(["C:/p/shop", "Fix login"]),
    );
    app.wait_for("text:FIRST PROMPT").unwrap();
    app.press("text:Create").unwrap();
    app.wait_for("text:A first prompt goes to an agent: pick one under Run, or clear the prompt.")
        .unwrap();
    assert_eq!(store.sent("sessionSave"), 0);
}

/// An older view's `agent.new <folder>` (one argument, spaces in it): the whole of it is the directory, no prompt.
#[test]
fn agent_new_with_the_folder_alone_keeps_spaces_and_seeds_nothing() {
    let node = Node::new();
    let _store = Store::new(&node, json!({}));
    let mut app = start(&node);
    app.wait_for("text:No session open").unwrap();
    view_run(&mut app, "c1", "agent.new", json!(["C:/My Projects/shop"]));
    app.wait_for("text:Opens your shell in C:/My Projects/shop")
        .unwrap();
    app.press("text:Claude Code").unwrap();
    app.wait_for("text:FIRST PROMPT").unwrap();
    assert!(app.screen().id("text:Fix login").is_err());
}

fn two_machines(node: &Node) {
    node.answer(
        "machines",
        json!([
            { "name": orrery_app::machines::LOCAL, "ssh": null, "how": "local", "detail": null, "unused": false, "local": true, "state": "connected" },
            { "name": "devbox", "ssh": "me@devbox", "how": "ssh", "detail": null, "unused": false, "local": false, "state": "connected" },
        ]),
    );
}

/// Audit A9: Machines › Open on a machine with no session opens New session with Machine set to it; the directory is
/// asked for there, and the session is saved and started on that machine.
#[test]
fn machines_open_presets_the_machine_and_the_session_is_saved_there() {
    let node = Node::new();
    two_machines(&node);
    let store = Store::new(&node, json!({}));
    let mut app = start(&node);
    app.wait_for("text:No session open").unwrap();
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": "m" }))
        .unwrap();
    app.wait_for("text:Every computer Orrery runs agents on")
        .unwrap();
    app.press("text:Open").unwrap();
    app.wait_for("text:MACHINE").unwrap();
    app.press("text:Create").unwrap();
    app.wait_for("text:/Type the directory on devbox the session starts in/")
        .unwrap();
    assert_eq!(store.sent("sessionSave"), 0);
    type_dir(&mut app, "/home/me/api");
    app.press("text:Create").unwrap();
    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert_eq!(saved["session"]["machine"], "devbox", "{saved}");
    assert_eq!(saved["session"]["dir"], "/home/me/api");
}

/// With another machine connected, New session offers Machine (this computer first); with none, it is not drawn.
#[test]
fn machine_is_offered_only_while_another_machine_is_connected() {
    let node = Node::new();
    let (mut app, store) = dialog(&node, json!({}));
    assert!(
        app.wait_for_gone("text:MACHINE", GONE).is_ok(),
        "Machine drawn with one computer"
    );
    app.press("text:Create").unwrap();
    assert!(
        store.wait(&mut app, "sessionSave", |_| true)["session"]
            .get("machine")
            .is_none()
    );

    let node = Node::new();
    two_machines(&node);
    let (mut app, _) = dialog(&node, json!({}));
    app.wait_for("text:MACHINE").unwrap();
    app.wait_for("text:this computer").unwrap();
}

#[test]
fn a_quit_not_made_keeps_the_typed_prompt() {
    let node = Node::new();
    node.answer("views", json!([view("docs:panel", "Docs", "pane.right")]));
    let (mut app, _) = dialog(&node, json!({}));
    app.send_host_event(
        "view.shared",
        json!({ "ext": "docs", "key": "unsaved", "value": ["a.ts"] }),
    )
    .unwrap();
    node.wait_call(&mut app, "unsaved", |d| d["names"] == json!(["docs: a.ts"]));
    app.press("text:Claude Code").unwrap();
    app.type_text(
        "text:/optional: what the agent should do first/",
        "fix the login bug",
    )
    .unwrap();
    app.send_host_event("quit.ask", json!({})).unwrap();
    app.wait_for("text:Close docs: a.ts?").unwrap();
    app.press("text:Cancel >> nth=1").unwrap();
    app.wait_for_gone("text:Close docs: a.ts?", GONE).unwrap();
    app.wait_for("text:fix the login bug").unwrap();
    // Going on closes the screen.
    app.send_host_event("quit.ask", json!({})).unwrap();
    app.press("text:Discard").unwrap();
    node.wait_call(&mut app, "quit", |_| true);
    app.wait_for_gone("text:Codex", GONE).unwrap();
}
