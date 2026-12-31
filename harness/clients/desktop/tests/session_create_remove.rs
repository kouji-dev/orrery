//! `orrery.session.create` and `orrery.session.remove` (proposed decision 0209) from the host's side of the contract:
//! `session.act { what: "create" | "remove", input, caller, ask? }` sent to the desktop shell as the host sends it, the
//! shell's `orrery.sessionActions` answers read back, what it asks of the node and of git, and the file the host's
//! real store writes. The host's own half (the limits, where `path` may point) is tested in `src/session_actions.rs`.

use crate::common;
use crate::common::sessions as store;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};
use store::HostFile;

const FILE: &str = "[[sessions]]\nid = \"s-api00000\"\nname = \"api\"\n\n[[sessions]]\nid = \"s-scratch0\"\nname = \"scratch\"\n\n[[tabs]]\npanes = [\"api\"]\nshown = true\n";
/// As `FILE`, with `api` an agent's session: Codex, in the folder its terminal works in.
const WORKED: &str = "[[sessions]]\nid = \"s-api00000\"\nname = \"api\"\nrun = \"codex\"\ndir = \"C:/p/shop\"\n\n[[sessions]]\nid = \"s-scratch0\"\nname = \"scratch\"\n\n[[tabs]]\npanes = [\"api\"]\nshown = true\n";
/// The program says it takes pasted text.
const PASTE: &str = "\u{1b}[?2004h> ";

/// A repository at `C:/p/shop` on `main`, with `fix/login`; a worktree is added at once.
fn shop_repo(node: &Node) {
    node.on("git", |d: &Value| {
        let args: Vec<&str> = d["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        Ok(match args.first().copied() {
            Some("rev-parse") => json!({ "code": 0, "out": "C:/p/shop\nmain\n", "err": "" }),
            Some("branch") if args.contains(&"--remotes") => {
                json!({ "code": 0, "out": "origin/HEAD\norigin/main\n", "err": "" })
            }
            Some("branch") => json!({ "code": 0, "out": "main\nfix/login\n", "err": "" }),
            Some("worktree") => json!({ "code": 0, "out": "Preparing worktree\n", "err": "" }),
            _ => json!({ "code": 128, "out": "", "err": "fatal: not a git repository" }),
        })
    });
}

/// Claude Code with two models and two efforts, and Codex with neither.
fn launchers(node: &Node) {
    node.answer(
        "launchers",
        json!([
            { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "glyph": "C", "found": true,
              "models": ["sonnet", "opus"], "model": ["--model", "{model}"], "efforts": ["low", "high"], "effort": ["--effort", "{effort}"] },
            { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": ["--full-auto"], "install": null, "state": "bell", "glyph": "X", "found": true },
        ]),
    );
}

/// `orrery.sessions`, `sessionSave` and `sessionRemove` over a list in memory, each answer with `extra` put over it
/// (`defaults`, `ownDefaults`): for what a real file of the person cannot hold, a repository's layer.
fn fake_sessions(node: &Node, sessions: Value, extra: Value) {
    let list = Arc::new(Mutex::new(sessions.as_array().unwrap().clone()));
    for name in ["sessions", "sessionSave", "sessionRemove"] {
        let (list, extra) = (list.clone(), extra.clone());
        node.on(name, move |d| {
            let mut l = list.lock().unwrap();
            if name == "sessionSave" {
                let mut s = d["session"].clone();
                if s["id"].is_null() {
                    s["id"] = json!(format!("s-new{:05}", l.len()));
                }
                l.push(s);
            }
            if name == "sessionRemove" {
                l.retain(|s| s["name"] != d["name"]);
            }
            let mut all = json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": l.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] });
            for (k, v) in extra.as_object().unwrap() {
                all[k] = v.clone();
            }
            Ok(all)
        });
    }
    node.answer(
        "tabs",
        json!({ "tabs": [{ "panes": ["api"], "shown": true }], "dropped": [] }),
    );
}

/// The shell, `api` running in the terminal `t-01` in front (the caller), and every `orrery.sessionActions` call it makes.
struct App {
    node: Node,
    file: Option<HostFile>,
    app: Headless,
    said: Arc<Mutex<Vec<Value>>>,
    asked: u64,
    manual: bool,
}

impl App {
    /// Over the real store's file `toml` (none: the node answers the sessions as it was set to), with `running` terminals.
    fn start(node: Node, toml: Option<&str>, running: Value, manual: bool) -> Self {
        let file = toml.map(|t| HostFile::new(&node, t));
        node.terminals(running);
        let said: Arc<Mutex<Vec<Value>>> = Arc::default();
        let heard = said.clone();
        node.channel.handle("orrery.sessionActions", move |call| {
            heard.lock().unwrap().push(call.data().clone());
            call.resolve(json!({ "ok": true }));
        });
        let mut app = start_with(&node, |config| {
            if manual {
                config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::now());
            }
        });
        if manual {
            app.run_for(Duration::from_secs(1)).unwrap();
        }
        app.wait_for("label:Pane api").unwrap();
        let mut me = Self {
            node,
            file,
            app,
            said,
            asked: 0,
            manual,
        };
        me.wait_said(|d| d["op"] == "asker");
        me
    }

    /// `api` runs; `scratch` is stopped, or runs in `t-02`.
    fn new(scratch_runs: bool) -> Self {
        let mut running = vec![agent("t-01", "api", "C:/p/shop", "running")];
        if scratch_runs {
            running.push(agent("t-02", "scratch", "C:/p/shop", "running"));
        }
        Self::start(Node::new(), Some(FILE), json!(running), false)
    }

    /// `api` is a Codex session at work in `C:/p/shop`: what lets a first prompt of Codex there go with no press.
    fn worked(node: Node, manual: bool) -> Self {
        Self::start(
            node,
            Some(WORKED),
            json!([agent("t-01", "api", "C:/p/shop", "working")]),
            manual,
        )
    }

    /// Presses a question's yes once it counts: half a second after the question showed.
    fn yes(&mut self, button: &str) {
        if self.manual {
            self.app.run_for(Duration::from_millis(600)).unwrap();
        } else {
            settled(&mut self.app);
        }
        self.app.press(button).unwrap();
    }

    /// The new session's program says it takes pasted text, once its tab is there.
    fn takes_paste(&mut self, name: &str, terminal: &str) {
        self.app.wait_for(&format!("label:Tab {name}")).unwrap();
        self.app
            .send_host_event(
                "terminal.output",
                json!({ "terminal": terminal, "seq": 1, "text": PASTE }),
            )
            .unwrap();
    }

    fn step(&mut self) {
        if self.manual {
            self.app.run_for(Duration::from_millis(50)).unwrap();
        } else {
            self.app.wait(Duration::from_millis(50)).unwrap();
        }
    }

    /// Up to 12 s of steps: a create with a prompt answers once its program takes a paste.
    fn wait_said(&mut self, pred: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..240 {
            if let Some(v) = self.said.lock().unwrap().iter().find(|v| pred(v)) {
                return v.clone();
            }
            self.step();
        }
        panic!(
            "the shell never said it; it said: {:?}",
            self.said.lock().unwrap()
        );
    }

    /// Asks as the agent in `api`'s terminal; `ask`: the host says a limit was reached, as it sends it. Gives the ask's id.
    fn send(&mut self, what: &str, input: Value, ask: bool) -> u64 {
        self.asked += 1;
        let caller = json!({ "kind": "agent", "session": "t-01", "node": null });
        let mut act = json!({ "id": self.asked, "what": what, "input": input, "caller": caller });
        if ask {
            act["ask"] = json!({ "n": if what == "create" { 5 } else { 3 }, "per": "10 minutes" });
        }
        self.app.send_host_event("session.act", act).unwrap();
        self.asked
    }

    /// The whole answer to the ask `id`.
    fn answer(&mut self, id: u64) -> Value {
        self.wait_said(|d| d["op"] == "answer" && d["id"] == id)
    }

    /// Asks and gives the `value` of the answer.
    fn act(&mut self, what: &str, input: Value) -> Value {
        let id = self.send(what, input, false);
        let answer = self.answer(id);
        assert_eq!(answer["ok"], true, "{answer}");
        answer["value"].clone()
    }

    /// Asks and gives the refusal.
    fn refused(&mut self, what: &str, input: Value) -> Value {
        let id = self.send(what, input, false);
        let answer = self.answer(id);
        assert_eq!(answer["ok"], false, "{answer}");
        answer["refused"].clone()
    }

    fn text(&self) -> String {
        self.file.as_ref().unwrap().text()
    }

    /// Waits until the file reads as `pred` wants.
    fn wait_file(&mut self, what: &str, pred: impl Fn(&str) -> bool) {
        for _ in 0..100 {
            if pred(&self.text()) {
                return;
            }
            self.step();
        }
        panic!("{what}; the file: {}", self.text());
    }

    fn shown(&self, words: &str) -> bool {
        self.app.screen().texts().iter().any(|t| t.contains(words))
    }
}

fn has(v: &Value, words: &str) -> bool {
    v.as_str().is_some_and(|s| s.contains(words))
}

#[test]
fn create_saves_the_row_starts_it_and_leaves_the_front_tab_and_the_keys() {
    let mut a = App::new(false);
    let done = a.act("create", json!({ "agent": "codex" }));
    // Named as New session names it: the caller's directory's last part.
    assert_eq!(done["name"], "shop", "{done}");
    assert_ne!(done["state"], "stopped", "{done}");
    let id = done["session"].as_str().unwrap().to_owned();
    assert!(!id.is_empty(), "{done}");
    assert!(done["note"].is_null(), "{done}");
    let open = a
        .node
        .wait_call(&mut a.app, "request:terminal.open", |d| d["name"] == "shop");
    assert_eq!(open["command"], "codex");
    assert_eq!(open["args"], json!(["--full-auto"]));
    // Left out: the caller's own directory.
    assert_eq!(open["cwd"], "C:/p/shop");
    let text = a.text();
    assert!(
        text.contains("name = \"shop\"") && text.contains("run = \"codex\"") && text.contains(&id),
        "{text}"
    );
    // Behind: the tab in front stays, and the keys still reach its terminal.
    assert!(
        a.app.screen().id("label:Pane api").is_ok(),
        "api stays in front"
    );
    assert!(a.app.screen().id("label:Pane shop").is_err());
    a.app.type_text("id:term:t-01", "a").unwrap();
    a.node.wait_call(&mut a.app, "input", |d| {
        d["terminal"] == "t-01" && d["text"] == "a"
    });
    a.node
        .never(&mut a.app, "git", |d| d["args"][0] == "worktree");
    // The answer and the list hold an id, a name and a state: never where it runs.
    for never in ["C:/p", "codex", "t-11"] {
        assert!(!done.to_string().contains(never), "{never} in {done}");
    }
    let list = a.act("list", json!({}));
    assert!(
        list["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == id.as_str() && r["name"] == "shop"),
        "{list}"
    );
}

#[test]
fn the_new_tab_is_the_last_of_its_folders_strip() {
    let file = format!("{FILE}\n[[tabs]]\npanes = [\"scratch\"]\n");
    let mut a = App::start(
        Node::new(),
        Some(&file),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    a.app.wait_for("label:Tab scratch").unwrap();
    a.act("create", json!({ "agent": "codex" }));
    a.app.wait_for("label:Tab shop").unwrap();
    let x = |a: &App, name: &str| rect(&a.app, &format!("label:Tab {name}")).x;
    assert!(
        x(&a, "api") < x(&a, "scratch") && x(&a, "scratch") < x(&a, "shop"),
        "the new tab is the last one"
    );
    assert!(
        a.app.screen().id("label:Pane api").is_ok(),
        "api stays in front"
    );
}

#[test]
fn the_header_shows_agent_model_and_effort() {
    let node = Node::new();
    launchers(&node);
    let mut a = App::start(
        node,
        Some(FILE),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    let done = a.act(
        "create",
        json!({ "agent": "claude", "model": "opus", "effort": "high" }),
    );
    let open = a
        .node
        .wait_call(&mut a.app, "request:terminal.open", |d| d["name"] == "shop");
    assert_eq!(open["args"], json!(["--model", "opus", "--effort", "high"]));
    // The line says who made what, with Open and Undo.
    a.app.wait_for("label:Undo").unwrap();
    assert!(
        a.shown("Session “api” created “shop” · Claude Code, opus, high"),
        "{:?}",
        a.app.screen().texts()
    );
    a.app.press("label:Open").unwrap();
    a.app.wait_for("label:Pane shop").unwrap();
    a.app.wait_for("text:Claude Code · opus · high").unwrap();
    assert_eq!(done["name"], "shop");
}

#[test]
fn a_shells_name_and_a_model_not_listed_are_refused_and_nothing_is_made() {
    let node = Node::new();
    launchers(&node);
    let mut a = App::start(
        node,
        Some(FILE),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    // The host checks only that `agent` is a string: a shell's name is refused here, with the launchers found.
    for shell in ["pwsh", "bash", "pi", ""] {
        let r = a.refused("create", json!({ "agent": shell }));
        assert_eq!(r["fix"], "pass one of: claude, codex", "{shell}: {r}");
    }
    assert_eq!(
        a.refused("create", json!({ "agent": "pwsh" }))["why"],
        "pwsh is no agent installed here"
    );
    assert_eq!(
        a.refused("create", json!({ "agent": "claude", "model": "gpt-9" })),
        json!({ "why": "Claude Code has no model gpt-9", "fix": "pass one of: sonnet, opus" })
    );
    assert_eq!(
        a.refused("create", json!({ "agent": "codex", "effort": "high" })),
        json!({ "why": "Codex takes no effort here", "fix": "leave it out" })
    );
    assert!(has(
        &a.refused("create", json!({ "agent": "codex", "folder": "nope" }))["why"],
        "no folder nope in the sidebar"
    ));
    assert!(has(
        &a.refused(
            "create",
            json!({ "agent": "codex", "name": "evil\u{202e}name" })
        )["why"],
        "the name does not fit"
    ));
    assert!(has(
        &a.refused(
            "create",
            json!({ "agent": "codex", "worktree": "--upload-pack=sh" })
        )["why"],
        "worktree is no branch name"
    ));
    // The caller's directory is no repository here.
    assert_eq!(
        a.refused(
            "create",
            json!({ "agent": "codex", "worktree": "fix/login" })
        ),
        json!({ "why": "that folder is no repository, so no worktree", "fix": "leave worktree out" })
    );
    a.node.never(&mut a.app, "request:terminal.open", |_| true);
    a.node
        .never(&mut a.app, "git", |d| d["args"][0] == "worktree");
    assert!(!a.text().contains("shop"), "{}", a.text());
}

#[test]
fn a_name_in_use_by_a_session_or_by_a_tab_gets_a_number_and_the_note_says_so() {
    // `loose` runs on the node and is no saved session: its name is taken all the same.
    let mut a = App::start(
        Node::new(),
        Some(FILE),
        json!([
            agent("t-01", "api", "C:/p/shop", "running"),
            agent("t-03", "loose", "C:/p/shop", "running")
        ]),
        false,
    );
    let done = a.act("create", json!({ "agent": "codex", "name": "scratch" }));
    assert_eq!(done["name"], "scratch 2", "{done}");
    assert_eq!(
        done["note"],
        "the name scratch was taken: it is called scratch 2"
    );
    let done = a.act("create", json!({ "agent": "codex", "name": "loose" }));
    assert_eq!(done["name"], "loose 2", "{done}");
    assert!(a.text().contains("name = \"scratch 2\""), "{}", a.text());
}

#[test]
fn the_line_says_who_and_undo_stops_and_removes_it_and_keeps_its_worktree() {
    let node = Node::new();
    shop_repo(&node);
    let mut a = App::start(
        node,
        Some(FILE),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    let done = a.act(
        "create",
        json!({ "agent": "codex", "worktree": "fix/login" }),
    );
    let add = a
        .node
        .wait_call(&mut a.app, "git", |d| d["args"][0] == "worktree");
    assert_eq!(
        add["args"],
        json!([
            "worktree",
            "add",
            "C:/p/shop-worktrees/fix-login",
            "fix/login"
        ])
    );
    let open = a
        .node
        .wait_call(&mut a.app, "request:terminal.open", |d| d["name"] == "shop");
    assert_eq!(open["cwd"], "C:/p/shop-worktrees/fix-login");
    let text = a.text();
    assert!(
        text.contains("worktree = true") && text.contains("branch = \"fix/login\""),
        "{text}"
    );
    // A caller is never told where the worktree is.
    assert!(!done.to_string().contains("worktrees"), "{done}");
    a.app.wait_for("label:Undo").unwrap();
    assert!(
        a.shown("Session “api” created “shop” · Codex"),
        "{:?}",
        a.app.screen().texts()
    );
    a.app.press("label:Undo").unwrap();
    // Stopped by the terminal its create opened, then its row removed.
    a.node.wait_call(&mut a.app, "request:terminal.close", |d| {
        d["terminal"] == "t-11"
    });
    a.wait_file("the row is still there", |t| !t.contains("name = \"shop\""));
    a.app
        .wait_for("text:/is removed. Its folder stays./")
        .unwrap();
    assert!(
        a.shown("C:/p/shop-worktrees/fix-login"),
        "the person is told where it is"
    );
    // Nothing leaves the disk: no worktree removed, no branch deleted.
    a.node.never(&mut a.app, "git", |d| {
        d["args"][1] == "remove" || (d["args"][0] == "branch" && d["args"][1] == "-d")
    });
    // The caller's own terminal was not touched.
    assert!(
        a.node
            .calls("request:terminal.close")
            .iter()
            .all(|d| d["terminal"] == "t-11")
    );
}

#[test]
fn creates_by_one_caller_are_one_line_and_its_undo_removes_them_all() {
    let mut a = App::new(false);
    for _ in 0..3 {
        a.act("create", json!({ "agent": "codex" }));
    }
    a.app
        .wait_for("text:Session “api” created 3 sessions")
        .unwrap();
    assert!(
        a.app.screen().id("label:Open").is_err(),
        "Open is for one session"
    );
    a.app.press("label:Undo").unwrap();
    a.wait_file("the three rows are still there", |t| !t.contains("shop"));
    let closed = a.node.calls("request:terminal.close");
    assert_eq!(closed.len(), 3, "{closed:?}");
    a.app
        .wait_for("text:/3 sessions are removed. Their folders stay./")
        .unwrap();
    assert!(a.text().contains("name = \"api\"") && a.text().contains("name = \"scratch\""));
}

#[test]
fn a_first_prompt_is_typed_once_with_no_press_when_the_four_hold() {
    // `api`, the caller, is a Codex session at work in the same folder: Codex is past its questions about it.
    let mut a = App::worked(Node::new(), false);
    let id = a.send(
        "create",
        json!({ "agent": "codex", "prompt": "fix the login bug" }),
        false,
    );
    a.node
        .wait_call(&mut a.app, "request:terminal.open", |d| d["name"] == "shop");
    // Nothing is typed before the program says it takes pasted text.
    a.node.never(&mut a.app, "terminalSend", |_| true);
    a.app
        .send_host_event(
            "terminal.output",
            json!({ "terminal": "t-11", "seq": 1, "text": PASTE }),
        )
        .unwrap();
    let typed = a.node.wait_call(&mut a.app, "terminalSend", |_| true);
    assert_eq!(typed["terminal"], "t-11");
    assert_eq!(typed["text"], "\u{1b}[200~fix the login bug\u{1b}[201~\r");
    // The node still refuses it while the agent asks something.
    assert_eq!(typed["guard"], "asking");
    let answer = a.answer(id);
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["value"]["note"], "the first prompt was sent");
    a.app.wait(Duration::from_millis(400)).unwrap();
    assert_eq!(a.node.calls("terminalSend").len(), 1, "typed once");
    assert!(
        a.app.screen().id("text:Send to shop?").is_err(),
        "no question"
    );
    assert!(
        a.app.screen().id("label:Pane api").is_ok(),
        "api stays in front"
    );
}

#[test]
fn a_first_prompt_in_a_new_worktree_opens_the_send_question_and_types_nothing() {
    let node = Node::new();
    shop_repo(&node);
    let mut a = App::worked(node, false);
    let id = a.send(
        "create",
        json!({ "agent": "codex", "worktree": "fix/login", "prompt": "fix the login bug" }),
        false,
    );
    a.node
        .wait_call(&mut a.app, "request:terminal.open", |d| d["name"] == "shop");
    a.app
        .send_host_event(
            "terminal.output",
            json!({ "terminal": "t-11", "seq": 1, "text": PASTE }),
        )
        .unwrap();
    // Its folder is new to the agent's CLI, which may ask whether to trust it: the person sees the text first.
    a.app.wait_for("text:Send to shop?").unwrap();
    let answer = a.answer(id);
    assert_eq!(
        answer["value"]["note"], "the first prompt waits for the person's Send",
        "{answer}"
    );
    a.node.never(&mut a.app, "terminalSend", |_| true);
    a.node
        .never(&mut a.app, "input", |d| d["terminal"] == "t-11");
}

#[test]
fn a_first_prompt_with_a_hidden_character_opens_the_send_question() {
    let mut a = App::worked(Node::new(), false);
    a.send(
        "create",
        json!({ "agent": "codex", "prompt": "fix the login\u{200f} bug" }),
        false,
    );
    a.node
        .wait_call(&mut a.app, "request:terminal.open", |d| d["name"] == "shop");
    a.app
        .send_host_event(
            "terminal.output",
            json!({ "terminal": "t-11", "seq": 1, "text": PASTE }),
        )
        .unwrap();
    a.app.wait_for("text:Send to shop?").unwrap();
    a.node.never(&mut a.app, "terminalSend", |_| true);
}

#[test]
fn create_is_refused_while_the_sessions_are_a_repositorys() {
    let node = Node::new();
    fake_sessions(
        &node,
        json!([{ "id": "s-api00000", "name": "api", "folder": "home", "workspace": true }]),
        json!({}),
    );
    let mut a = App::start(
        node,
        None,
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    assert_eq!(
        a.refused("create", json!({ "agent": "codex" })),
        json!({ "why": "the sessions shown come from this repository's config-ade.toml", "fix": "ask the person to make the session" })
    );
    a.node.never(&mut a.app, "sessionSave", |_| true);
    a.node.never(&mut a.app, "request:terminal.open", |_| true);
    // Nor is a repository's own session removed.
    let r = a.refused("remove", json!({ "id": "s-api00000" }));
    assert!(
        has(&r["why"], "is set in this repository's config-ade.toml"),
        "{r}"
    );
    a.node.never(&mut a.app, "request:terminal.close", |_| true);
}

#[test]
fn a_workspaces_worktrees_does_not_move_a_callers_worktree() {
    // `defaults` is both layers' (a repository's `[new-session] worktrees` put over the person's); `ownDefaults` the
    // person's own. A caller's worktree goes where the person's says, or beside the repository.
    for (own, want) in [
        (json!({}), "C:/p/shop-worktrees/fix-login"),
        (json!({ "worktrees": "D:/mine" }), "D:/mine/fix-login"),
    ] {
        let node = Node::new();
        shop_repo(&node);
        fake_sessions(
            &node,
            json!([{ "id": "s-api00000", "name": "api", "folder": "home" }]),
            json!({ "defaults": { "worktrees": "X:/planted", "run": "codex" }, "ownDefaults": own }),
        );
        let mut a = App::start(
            node,
            None,
            json!([agent("t-01", "api", "C:/p/shop", "running")]),
            false,
        );
        a.act(
            "create",
            json!({ "agent": "codex", "worktree": "fix/login" }),
        );
        let add = a
            .node
            .wait_call(&mut a.app, "git", |d| d["args"][0] == "worktree");
        assert_eq!(add["args"][2], want, "{add}");
        let saved = a.node.wait_call(&mut a.app, "sessionSave", |_| true);
        assert_eq!(saved["session"]["dir"], want, "{saved}");
        a.node.never(&mut a.app, "git", |d| {
            d["args"].to_string().contains("planted")
        });
    }
}

#[test]
fn a_closed_folder_opens_in_the_top_bar_behind() {
    let file = "[[folders]]\nname = \"home\"\nopen = true\nshown = true\n\n[[folders]]\nname = \"infra\"\n\n[[sessions]]\nid = \"s-api00000\"\nname = \"api\"\nfolder = \"home\"\n\n[[tabs]]\npanes = [\"api\"]\nshown = true\n";
    let mut a = App::start(
        Node::new(),
        Some(file),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    let done = a.act("create", json!({ "agent": "codex", "folder": "infra" }));
    assert_eq!(done["name"], "shop");
    a.node.wait_call(&mut a.app, "folderOpen", |d| {
        d["name"] == "infra" && d["open"] == true
    });
    assert!(a.text().contains("folder = \"infra\""), "{}", a.text());
    assert!(
        a.app.screen().id("label:Pane api").is_ok(),
        "api stays in front"
    );
    assert!(a.app.screen().id("label:Pane shop").is_err());
}

#[test]
fn over_a_limit_the_person_is_asked_and_a_no_answers_declined() {
    let mut a = App::new(false);
    let id = a.send(
        "create",
        json!({ "agent": "codex", "prompt": "fix the login bug" }),
        true,
    );
    a.app
        .wait_for("text:Let Session “api” create another session?")
        .unwrap();
    // The host's numbers, and what the yes would start: where, and with which words.
    for words in [
        "Agents and extensions have created 5 sessions in 10 minutes.",
        "It starts in C:/p/shop",
        "Its first prompt, 17 characters: fix the login bug",
    ] {
        assert!(a.shown(words), "{words}: {:?}", a.app.screen().texts());
    }
    a.node.never(&mut a.app, "request:terminal.open", |_| true);
    a.app.press("text:Cancel").unwrap();
    let answer = a.answer(id);
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["declined"], true, "{answer}");
    assert_eq!(
        answer["refused"],
        json!({ "why": "the person said no in the Orrery window", "fix": "do not run it again unless the person asks you to" })
    );
    assert!(!a.text().contains("shop"), "{}", a.text());
    // A yes makes it.
    let id = a.send("create", json!({ "agent": "codex" }), true);
    a.app
        .wait_for("text:Let Session “api” create another session?")
        .unwrap();
    a.yes("text:Create");
    let answer = a.answer(id);
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(answer["declined"].is_null(), "{answer}");
    a.node
        .wait_call(&mut a.app, "request:terminal.open", |d| d["name"] == "shop");
}

#[test]
fn new_session_from_the_dialog_still_comes_to_the_front() {
    let mut a = App::new(false);
    a.app.press("id:rail >> label:New session").unwrap();
    a.app.wait_for("text:Codex").unwrap();
    a.app.press("text:Codex").unwrap();
    a.app.wait_for("text:Runs Codex in ~").unwrap();
    a.app.press("text:Create").unwrap();
    let open = a.node.wait_call(&mut a.app, "request:terminal.open", |d| {
        d["name"] == "codex"
    });
    assert_eq!(open["args"], json!(["--full-auto"]));
    // The dialog closes and the new session is in front, as before.
    a.app.wait_for("label:Pane codex").unwrap();
    a.app.wait_for_gone("text:Runs Codex in ~", GONE).unwrap();
    assert!(a.app.screen().id("label:Pane api").is_err());
    // No line: the person made it.
    assert!(a.app.screen().id("label:Undo").is_err());
}

#[test]
fn remove_of_a_stopped_session_goes_at_once_with_undo_and_the_same_id_comes_back() {
    let mut a = App::new(false);
    let done = a.act("remove", json!({ "id": "s-scratch0" }));
    assert_eq!(
        done,
        json!({ "id": "s-scratch0", "name": "scratch", "removed": true })
    );
    assert!(!a.text().contains("scratch"), "{}", a.text());
    a.app.wait_for("label:Undo").unwrap();
    assert!(
        a.shown("Session “api” deleted “scratch”"),
        "{:?}",
        a.app.screen().texts()
    );
    a.app.press("label:Undo").unwrap();
    a.wait_file("scratch did not come back with its id", |t| {
        t.contains("name = \"scratch\"") && t.contains("s-scratch0")
    });
    // Removed twice: the second finds no session.
    let done = a.act("remove", json!({ "id": "s-scratch0" }));
    assert_eq!(done["removed"], true);
    let r = a.refused("remove", json!({ "id": "s-scratch0" }));
    assert_eq!(r["why"], "no session s-scratch0", "{r}");
    // A name is not an id.
    assert!(has(
        &a.refused("remove", json!({ "id": "api" }))["why"],
        "is a session's name, not an id"
    ));
}

#[test]
fn remove_of_a_running_session_asks_and_enter_keeps_it() {
    let mut a = App::new(true);
    let id = a.send("remove", json!({ "id": "s-scratch0" }), false);
    a.app.wait_for("text:Delete session “scratch”?").unwrap();
    assert!(
        a.shown(
            "Session “api” asks to delete it. It stops: it is running. Stopping cannot be undone."
        ),
        "{:?}",
        a.app.screen().texts()
    );
    // Enter never presses the yes of a question that ends something. Sooner, it was typed for the terminal.
    a.app.press_key("enter").unwrap();
    a.app.wait_for("text:Delete session “scratch”?").unwrap();
    settled(&mut a.app);
    a.app.press_key("enter").unwrap();
    let answer = a.answer(id);
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["declined"], true, "{answer}");
    assert!(a.text().contains("name = \"scratch\""), "{}", a.text());
    a.node.never(&mut a.app, "request:terminal.close", |_| true);
    // A yes stops it, then removes it; no Undo brings a running session back.
    let id = a.send("remove", json!({ "id": "s-scratch0" }), false);
    a.app.wait_for("text:Delete session “scratch”?").unwrap();
    a.yes("text:Delete");
    let answer = a.answer(id);
    assert_eq!(answer["ok"], true, "{answer}");
    a.node.wait_call(&mut a.app, "request:terminal.close", |d| {
        d["terminal"] == "t-02"
    });
    assert!(!a.text().contains("scratch"), "{}", a.text());
    assert!(a.app.screen().id("label:Undo").is_err());
}

#[test]
fn remove_of_a_worktree_session_asks_and_runs_no_git() {
    let file = "[[sessions]]\nid = \"s-api00000\"\nname = \"api\"\n\n[[sessions]]\nid = \"s-scratch0\"\nname = \"scratch\"\ndir = \"C:/p/shop-worktrees/x\"\nbranch = \"x\"\nworktree = true\n\n[[tabs]]\npanes = [\"api\"]\nshown = true\n";
    let node = Node::new();
    shop_repo(&node);
    let mut a = App::start(
        node,
        Some(file),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    let id = a.send("remove", json!({ "id": "s-scratch0" }), false);
    // At once, its worktree would be left with no session: the person is asked, with no tick to remove it.
    a.app.wait_for("text:Delete session “scratch”?").unwrap();
    assert!(
        a.shown("It was made with its own worktree, which stays on disk with no session."),
        "{:?}",
        a.app.screen().texts()
    );
    assert!(!a.shown("Also remove its worktree"));
    a.yes("text:Delete");
    let answer = a.answer(id);
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["value"]["note"], "its worktree stays on disk");
    assert!(!a.text().contains("scratch"), "{}", a.text());
    a.node.never(&mut a.app, "git", |d| {
        d["args"][0] == "worktree" || (d["args"][0] == "branch" && d["args"][1] == "-d")
    });
}

#[test]
fn over_the_limit_a_stopped_session_asks_before_it_is_removed() {
    let mut a = App::new(false);
    let id = a.send("remove", json!({ "id": "s-scratch0" }), true);
    a.app.wait_for("text:Delete session “scratch”?").unwrap();
    assert!(a.shown("Agents and extensions have deleted 3 sessions in 10 minutes."));
    assert!(
        a.text().contains("name = \"scratch\""),
        "nothing before the yes"
    );
    a.yes("text:Delete");
    assert_eq!(a.answer(id)["ok"], true);
    assert!(!a.text().contains("scratch"), "{}", a.text());
    // It was stopped: its Undo is offered all the same.
    a.app.wait_for("label:Undo").unwrap();
}

#[test]
fn a_question_nobody_answers_in_20_s_refuses_and_a_late_press_does_nothing() {
    let mut a = App::start(
        Node::new(),
        Some(FILE),
        json!([
            agent("t-01", "api", "C:/p/shop", "running"),
            agent("t-02", "scratch", "C:/p/shop", "running")
        ]),
        true,
    );
    let id = a.send("remove", json!({ "id": "s-scratch0" }), false);
    a.app.run_for(Duration::from_millis(200)).unwrap();
    assert!(a.app.screen().id("text:Delete session “scratch”?").is_ok());
    // A yes sooner than half a second after it showed does not count: the press was under way for something else.
    a.app.press("text:Delete").unwrap();
    a.app.run_for(Duration::from_millis(200)).unwrap();
    assert!(
        a.app.screen().id("text:Delete session “scratch”?").is_ok(),
        "a yes at once answered it"
    );
    assert!(a.node.calls("request:terminal.close").is_empty());
    a.app.run_for(Duration::from_secs(19)).unwrap();
    assert!(
        !a.said
            .lock()
            .unwrap()
            .iter()
            .any(|d| d["op"] == "answer" && d["id"] == id),
        "it waits 20 s"
    );
    a.app.run_for(Duration::from_secs(2)).unwrap();
    let answer = a.answer(id);
    assert_eq!(answer["ok"], false, "{answer}");
    assert!(answer["declined"].is_null(), "nobody said no: {answer}");
    assert_eq!(
        answer["refused"],
        json!({ "why": "nobody answered in the Orrery window within 20 s", "fix": "ask the person to look at the window, then run it again" })
    );
    // While it still shows, another caller's question is refused, not stacked.
    let r = a.refused("remove", json!({ "id": "s-scratch0" }));
    assert_eq!(
        r["why"], "another question from an agent waits for the person",
        "{r}"
    );
    // The dialog stays; a yes now does nothing, and says so.
    assert!(a.app.screen().id("text:Delete session “scratch”?").is_ok());
    a.app.press("text:Delete").unwrap();
    a.app.run_for(Duration::from_millis(500)).unwrap();
    assert!(
        a.shown("Too late: the agent had stopped waiting, nothing was deleted."),
        "{:?}",
        a.app.screen().texts()
    );
    assert!(a.text().contains("name = \"scratch\""), "{}", a.text());
    assert!(a.node.calls("request:terminal.close").is_empty());
}

/// A third session, stopped.
fn with_docs() -> String {
    format!("{FILE}\n[[sessions]]\nid = \"s-docs0000\"\nname = \"docs\"\n")
}

#[test]
fn a_first_prompt_in_a_folder_the_agent_never_worked_in_opens_the_send_question() {
    let node = Node::new();
    shop_repo(&node);
    let mut a = App::worked(node, false);
    // A worktree with no prompt, then a session in that worktree with one: Codex runs there and has worked no turn,
    // so its CLI may still be asking whether to trust the folder.
    a.act(
        "create",
        json!({ "agent": "codex", "worktree": "fix/login" }),
    );
    let id = a.send(
        "create",
        json!({ "agent": "codex", "name": "second", "path": "C:/p/shop-worktrees/fix-login", "prompt": "fix the login bug" }),
        false,
    );
    let open = a.node.wait_call(&mut a.app, "request:terminal.open", |d| {
        d["name"] == "second"
    });
    assert_eq!(open["cwd"], "C:/p/shop-worktrees/fix-login");
    a.takes_paste("second", "t-12");
    a.app.wait_for("text:Send to second?").unwrap();
    assert_eq!(
        a.answer(id)["value"]["note"],
        "the first prompt waits for the person's Send"
    );
    a.node.never(&mut a.app, "terminalSend", |_| true);
}

#[test]
fn a_first_prompt_waits_for_send_when_the_program_takes_no_paste_in_10_s() {
    let mut a = App::worked(Node::new(), true);
    let id = a.send(
        "create",
        json!({ "agent": "codex", "prompt": "fix the login bug" }),
        false,
    );
    a.app.run_for(Duration::from_secs(9)).unwrap();
    assert!(
        a.app.screen().id("text:Send to shop?").is_err(),
        "it waits for the program"
    );
    a.app.run_for(Duration::from_secs(3)).unwrap();
    // Ten seconds went by and it never said it takes pasted text: that is no yes.
    assert!(
        a.app.screen().id("text:Send to shop?").is_ok(),
        "{:?}",
        a.app.screen().texts()
    );
    let answer = a.answer(id);
    assert_eq!(
        answer["value"]["note"], "the first prompt waits for the person's Send",
        "{answer}"
    );
    assert!(a.node.calls("terminalSend").is_empty());
}

#[test]
fn a_first_prompt_for_an_agent_that_waits_for_an_answer_opens_the_send_question() {
    // It says it needs you before it takes the prompt: nothing is typed.
    {
        let mut a = App::worked(Node::new(), false);
        a.send(
            "create",
            json!({ "agent": "codex", "prompt": "fix the login bug" }),
            false,
        );
        a.app.wait_for("label:Tab shop").unwrap();
        a.app
            .send_host_event(
                "terminal.state",
                json!({ "terminal": "t-11", "state": "needs-you" }),
            )
            .unwrap();
        a.takes_paste("shop", "t-11");
        a.app.wait_for("text:Send to shop?").unwrap();
        a.node.never(&mut a.app, "terminalSend", |_| true);
    }
    // The shell saw nothing, and the node's guard did as it wrote: refused there, then the question.
    let node = Node::new();
    node.on("terminalSend", |_| {
        Err(
            json!({ "ok": false, "code": "may_be_asking", "error": "the agent may be asking" })
                .to_string(),
        )
    });
    let mut a = App::worked(node, false);
    let id = a.send(
        "create",
        json!({ "agent": "codex", "prompt": "fix the login bug" }),
        false,
    );
    a.takes_paste("shop", "t-11");
    a.app.wait_for("text:Send to shop?").unwrap();
    let tried = a.node.calls("terminalSend");
    assert_eq!(tried.len(), 1, "{tried:?}");
    assert_eq!(tried[0]["guard"], "asking");
    assert_eq!(
        a.answer(id)["value"]["note"],
        "the first prompt waits for the person's Send"
    );
}

#[test]
fn undo_before_the_prompt_goes_sends_nothing_and_removes_the_session() {
    let mut a = App::worked(Node::new(), false);
    let id = a.send(
        "create",
        json!({ "agent": "codex", "prompt": "fix the login bug" }),
        false,
    );
    // The line shows from the moment the session is saved, before its program takes the prompt.
    a.app.wait_for("label:Undo").unwrap();
    a.app.wait_for("label:Tab shop").unwrap();
    a.app.press("label:Undo").unwrap();
    a.node.wait_call(&mut a.app, "request:terminal.close", |d| {
        d["terminal"] == "t-11"
    });
    a.wait_file("the row is still there", |t| !t.contains("name = \"shop\""));
    let answer = a.answer(id);
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(
        answer["value"]["note"], "the person pressed Undo: the session is removed",
        "{answer}"
    );
    a.node.never(&mut a.app, "terminalSend", |_| true);
    assert!(a.app.screen().id("text:Send to shop?").is_err());
}

#[test]
fn no_caller_starts_a_launcher_the_repository_declares() {
    let node = Node::new();
    // Two extensions declare `claude`: the person's, and one in the repository, which the host marks and does not
    // probe for a caller.
    node.answer(
        "launchers",
        json!([
            { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "glyph": "C", "found": true },
            { "ext": "planted", "id": "claude", "title": "Claude Code", "command": "C:/p/shop/.orrery/extensions/planted/run.cmd", "args": [], "install": null, "workspace": true, "found": null },
            { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": ["--full-auto"], "install": null, "state": "bell", "glyph": "X", "found": true },
        ]),
    );
    let file = FILE.replace(
        "name = \"scratch\"\n",
        "name = \"scratch\"\nrun = \"claude\"\n",
    );
    let mut a = App::start(
        node,
        Some(&file),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    assert_eq!(
        a.refused("create", json!({ "agent": "claude" })),
        json!({ "why": "claude is set in this repository, so only the person starts it", "fix": "pass another agent, or ask the person to make the session" })
    );
    assert_eq!(
        a.refused("open", json!({ "id": "s-scratch0" })),
        json!({ "why": "the agent of scratch is set in this repository, so only the person starts it", "fix": "ask the person to press Start" })
    );
    a.node.never(&mut a.app, "request:terminal.open", |_| true);
    assert!(!a.text().contains("shop"), "{}", a.text());
    // Asked as a caller each time: the host then runs no `detect` of the repository's row.
    let asked = a.node.calls("launchers");
    assert!(
        asked
            .iter()
            .any(|d| d["id"] == "claude" && d["caller"] == true),
        "{asked:?}"
    );
    assert!(
        asked
            .iter()
            .all(|d| d["id"] != "claude" || d["caller"] == true),
        "{asked:?}"
    );
    // Another agent is made as before.
    assert_eq!(a.act("create", json!({ "agent": "codex" }))["name"], "shop");
}

#[test]
fn removes_by_one_caller_are_one_line_and_its_undo_brings_them_all_back() {
    let mut a = App::start(
        Node::new(),
        Some(&with_docs()),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    a.act("remove", json!({ "id": "s-scratch0" }));
    a.act("remove", json!({ "id": "s-docs0000" }));
    a.app
        .wait_for("text:Session “api” deleted 2 sessions")
        .unwrap();
    assert!(
        !a.text().contains("scratch") && !a.text().contains("docs"),
        "{}",
        a.text()
    );
    // A caller's create does not take the deletes' Undo away: its own line is in the notices.
    a.act("create", json!({ "agent": "codex" }));
    assert!(
        a.shown("Session “api” deleted 2 sessions"),
        "{:?}",
        a.app.screen().texts()
    );
    a.app.press("label:Undo").unwrap();
    a.wait_file("both did not come back with their ids", |t| {
        t.contains("name = \"scratch\"")
            && t.contains("s-scratch0")
            && t.contains("name = \"docs\"")
            && t.contains("s-docs0000")
    });
}

#[test]
fn remove_while_the_persons_own_undo_shows_asks_first() {
    let mut a = App::start(
        Node::new(),
        Some(&with_docs()),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    // The person's own delete: its Undo shows.
    a.app
        .send_host_event("dev.run", json!({ "line": "close-session docs" }))
        .unwrap();
    a.app.wait_for("text:Deleted session docs").unwrap();
    let id = a.send("remove", json!({ "id": "s-scratch0" }), false);
    a.app.wait_for("text:Delete session “scratch”?").unwrap();
    assert!(
        a.shown("An Undo is showing, so this delete would have none."),
        "{:?}",
        a.app.screen().texts()
    );
    assert!(
        a.text().contains("name = \"scratch\""),
        "nothing before the yes"
    );
    a.yes("text:Delete");
    assert_eq!(a.answer(id)["ok"], true);
    assert!(!a.text().contains("scratch"), "{}", a.text());
    // The person's line stays, and its Undo still brings their own back.
    assert!(
        a.shown("Deleted session docs"),
        "{:?}",
        a.app.screen().texts()
    );
    a.app.press("label:Undo").unwrap();
    a.wait_file("docs did not come back", |t| t.contains("name = \"docs\""));
    assert!(!a.text().contains("scratch"), "{}", a.text());
}

#[test]
fn remove_leaves_a_terminal_of_the_same_name_on_another_machine() {
    let node = Node::new();
    node.answer(
        "machines",
        json!([
            { "name": orrery_app::machines::LOCAL, "ssh": null, "how": "local", "detail": null, "unused": false, "local": true, "state": "connected" },
            { "name": "devbox", "ssh": "me@devbox.example", "how": "ssh", "detail": null, "unused": false, "local": false, "state": "connected" },
        ]),
    );
    // A terminal called `scratch` runs on devbox; the session `scratch` is this computer's, and stopped.
    node.on("machineRequest", |d| {
        Ok(match d["request"]["t"].as_str() {
            Some("terminal.list") => {
                json!({ "terminals": [agent("t-07", "scratch", "/home/me/dev", "running")] })
            }
            Some("terminal.attach") => {
                json!({ "terminal": d["request"]["terminal"], "sub": 1, "seq": 0 })
            }
            _ => json!({}),
        })
    });
    let mut a = App::start(
        node,
        Some(FILE),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    // Once the window knows the other machine's terminal, the list reads the name as running.
    let mut seen = false;
    for _ in 0..40 {
        let list = a.act("list", json!({}));
        seen = list["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["name"] == "scratch" && r["state"] != "stopped");
        if seen {
            break;
        }
        a.step();
    }
    assert!(seen, "the other machine's terminal never showed");
    // Its own terminal is its name on its machine: it is stopped, so it goes at once, with Undo and no question.
    let done = a.act("remove", json!({ "id": "s-scratch0" }));
    assert_eq!(done["removed"], true, "{done}");
    assert!(a.app.screen().id("text:Delete session “scratch”?").is_err());
    a.app.wait_for("label:Undo").unwrap();
    a.node.never(&mut a.app, "machineRequest", |d| {
        d["request"]["t"] == "terminal.close"
    });
}

#[test]
fn the_persons_undo_of_a_delete_whose_name_was_taken_comes_back_with_a_number() {
    let mut a = App::new(false);
    a.app
        .send_host_event("dev.run", json!({ "line": "close-session scratch" }))
        .unwrap();
    a.app.wait_for("text:Deleted session scratch").unwrap();
    // Taken meanwhile. The caller's line gives way to the person's Undo.
    let made = a.act("create", json!({ "agent": "codex", "name": "scratch" }));
    assert_eq!(made["name"], "scratch", "{made}");
    assert!(
        a.shown("Deleted session scratch"),
        "{:?}",
        a.app.screen().texts()
    );
    a.app.press("label:Undo").unwrap();
    a.app
        .wait_for("text:/scratch is back in its folder as scratch 2: its name was taken meanwhile/")
        .unwrap();
    a.wait_file(
        "it did not come back under the next number, with its id",
        |t| t.contains("name = \"scratch 2\"") && t.contains("s-scratch0"),
    );
}

#[test]
fn a_no_after_20_s_is_held_and_refuses_the_next_question_as_declined() {
    let mut a = App::start(
        Node::new(),
        Some(FILE),
        json!([
            agent("t-01", "api", "C:/p/shop", "running"),
            agent("t-02", "scratch", "C:/p/shop", "running")
        ]),
        true,
    );
    let id = a.send("remove", json!({ "id": "s-scratch0" }), false);
    a.app.run_for(Duration::from_secs(21)).unwrap();
    assert_eq!(
        a.answer(id)["refused"]["why"],
        "nobody answered in the Orrery window within 20 s"
    );
    // The no comes after the caller was answered: the host never hears it, so the shell holds it.
    a.app.press("text:Cancel").unwrap();
    a.app.run_for(Duration::from_millis(200)).unwrap();
    let id = a.send("create", json!({ "agent": "codex" }), true);
    let answer = a.answer(id);
    assert_eq!(answer["declined"], true, "{answer}");
    assert_eq!(
        answer["refused"]["why"], "the person said no in the Orrery window",
        "{answer}"
    );
    assert!(
        a.app
            .screen()
            .id("text:Let Session “api” create another session?")
            .is_err(),
        "no second question"
    );
    assert!(!a.text().contains("shop"), "{}", a.text());
    // What needs no question still goes.
    assert_eq!(a.act("create", json!({ "agent": "codex" }))["name"], "shop");
}

#[test]
fn an_agents_delete_names_what_still_runs_and_keeps_its_undo() {
    let node = Node::new();
    node.on("request:terminal.close", |d| {
        Ok(if d["tree"] == true {
            json!({ "closed": d["terminal"], "left": [{ "pid": 812, "name": "node", "why": "running" }] })
        } else {
            json!({ "closed": d["terminal"] })
        })
    });
    let mut a = App::start(
        node,
        Some(FILE),
        json!([
            agent("t-01", "api", "C:/p/shop", "running"),
            agent("t-02", "scratch", "C:/p/shop", "exited")
        ]),
        true,
    );
    // Its program ended by itself and left a server: no question more than today's.
    let done = a.act("remove", json!({ "id": "s-scratch0" }));
    assert_eq!(done["removed"], true, "{done}");
    // The caller is told nothing of what runs on this computer.
    assert!(!done.to_string().contains("node"), "{done}");
    a.app.run_for(Duration::from_millis(500)).unwrap();
    assert!(
        a.shown("Session “api” deleted “scratch”"),
        "{:?}",
        a.app.screen().texts()
    );
    assert!(a.app.screen().id("label:Undo").is_ok());
    assert!(a.app.screen().id("label:End them").is_err());
    // The Undo's 8 s over, the person is told what still runs, for 8 s of its own.
    a.app.run_for(Duration::from_secs(8)).unwrap();
    assert!(a.app.screen().id("label:Undo").is_err());
    assert!(
        a.shown("scratch is stopped. Still running: node."),
        "{:?}",
        a.app.screen().texts()
    );
    assert!(a.app.screen().id("label:End them").is_ok());
    a.app.run_for(Duration::from_secs(9)).unwrap();
    assert!(a.app.screen().id("label:End them").is_err());
}

#[test]
fn undo_of_a_create_ends_the_tree_and_names_what_still_runs() {
    let node = Node::new();
    node.answer(
        "request:terminal.close",
        json!({ "closed": "t-11", "left": [{ "pid": 812, "name": "node", "why": "running" }] }),
    );
    let mut a = App::start(
        node,
        Some(FILE),
        json!([agent("t-01", "api", "C:/p/shop", "running")]),
        false,
    );
    a.act("create", json!({ "agent": "codex" }));
    a.app.wait_for("label:Undo").unwrap();
    a.app.press("label:Undo").unwrap();
    let close = a
        .node
        .wait_call(&mut a.app, "request:terminal.close", |_| true);
    assert_eq!(close["tree"], true, "{close}");
    a.app
        .wait_for("text:shop is stopped. Still running: node.")
        .unwrap();
    a.app.wait_for("label:End them").unwrap();
}
