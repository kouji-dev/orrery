//! A session's lifecycle (`ui/lifecycle.ts`, plan 61 T2) and its states, over the fake node and a fake sessions
//! store: Start, Continue, Stop (asks while its agent works; the session stays), Delete (asks, stops, removes), all in
//! the session tab's context menu (decision 0179); each state's mark on its tab, and a folder's strongest state on
//! the sidebar's row, in the full rail and the icons-only rail.

mod common;
#[path = "common/sessions.rs"]
mod store;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};
use store::*;

/// Claude Code continues (`--continue`); Codex has no `continue`.
fn launchers() -> Value {
    json!([
        { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "state": "hooks", "resume": ["--resume", "{session}"], "continue": ["--continue"], "glyph": "C", "found": true },
        { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": [], "resume": [], "glyph": "X", "found": true },
    ])
}

/// In `home` (in front): sh (a shell) and ag (Claude Code, with a CLI session) stopped, cx (Codex) stopped; in `work`:
/// wk working, rn running, nd needing you. Every session has a tab; `home` shows `sh`, `work` shows `wk`.
fn opened(node: &Node, icons: bool) -> (Store, Headless) {
    node.answer("launchers", launchers());
    if icons {
        let mut a = about();
        a["layout"]["rail"] = json!("icons");
        node.answer("about", a);
    }
    node.terminals(json!([
        kept("working", "t-01", "wk", "C:/p/wk"),
        kept("running", "t-02", "rn", "C:/p/rn"),
        kept("needs-you", "t-03", "nd", "C:/p/nd"),
    ]));
    let store = Store::new(
        node,
        json!([{ "name": "home", "open": true, "shown": true }, { "name": "work", "open": true }]),
        json!([
            { "name": "sh", "folder": "home", "dir": "C:/p/sh" },
            { "name": "ag", "folder": "home", "dir": "C:/p/ag", "run": "claude" },
            { "name": "re", "folder": "home", "dir": "C:/p/re", "run": "claude", "session": "abc" },
            { "name": "cx", "folder": "home", "dir": "C:/p/cx", "run": "codex" },
            { "name": "wk", "folder": "work", "dir": "C:/p/wk", "run": "claude" },
            { "name": "rn", "folder": "work", "dir": "C:/p/rn", "run": "claude" },
            { "name": "nd", "folder": "work", "dir": "C:/p/nd", "run": "claude" },
        ]),
    );
    let tabs: Vec<Value> = ["sh", "ag", "re", "cx", "wk", "rn", "nd"]
        .iter()
        .map(|n| {
            if matches!(*n, "sh" | "wk") {
                json!({ "panes": [n], "shown": true })
            } else {
                json!({ "panes": [n] })
            }
        })
        .collect();
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": tabs.clone(), "dropped": [] }))
    });
    node.channel.handle("orrery.tabsSave", |call| {
        let tabs = call.data()["tabs"].clone();
        call.resolve(json!({ "tabs": tabs, "dropped": [] }))
    });
    let mut app = start_desktop(node);
    app.wait_for(if icons {
        "id:rail >> label:Folder work"
    } else {
        "id:rail >> text:work"
    })
    .unwrap();
    app.wait_for("label:Tab sh").unwrap();
    (store, app)
}

/// Shows the folder `name` (its tab in the top bar), on the tab it last showed.
fn folder(app: &mut Headless, name: &str) {
    app.press(&format!("id:folder-tab:{name}")).unwrap();
}

/// `label` is drawn on `row`'s line.
fn on_row(app: &Headless, label: &str, row: &str) {
    let (l, r) = (rect(app, label), rect(app, row));
    assert!(
        (l.y + l.h / 2.0 - (r.y + r.h / 2.0)).abs() < 12.0,
        "{label} is not on {row}'s line: {l:?} {r:?}"
    );
}

/// Opens the context menu of the session tab `name`.
fn menu(app: &mut Headless, name: &str) {
    app.wait_for(&format!("label:Tab {name}")).unwrap();
    app.right_click(&format!("label:Tab {name}")).unwrap();
    app.wait_for("id:menu >> label:Rename").unwrap();
}

/// Presses the item `item` of the session tab `name`'s menu.
fn act(app: &mut Headless, name: &str, item: &str) {
    menu(app, name);
    app.press(&format!("id:menu >> label:{item}")).unwrap();
}

/// The menu of `name`'s tab offers `present` and not `absent`; it is closed again after.
fn offers(app: &mut Headless, name: &str, present: &[&str], absent: &[&str]) {
    menu(app, name);
    for p in present {
        app.wait_for(&format!("id:menu >> label:{p}")).unwrap();
    }
    for a in absent {
        assert!(
            app.screen().id(&format!("id:menu >> label:{a}")).is_err(),
            "{a} on {name}'s menu"
        );
    }
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:menu", GONE).unwrap();
}

#[test]
fn each_state_draws_its_mark() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    // The sidebar's row of a folder carries its strongest state: `work` needs you, `home` is stopped.
    app.wait_for("id:rail >> label:needs you").unwrap();
    let rail = |app: &Headless, l: &str| {
        app.screen()
            .count(&format!("id:rail >> label:{l}"))
            .unwrap()
    };
    assert_eq!((rail(&app, "needs you"), rail(&app, "stopped")), (1, 1));
    // The marks of the sessions are on their tabs, in the strip of the folder in front.
    folder(&mut app, "work");
    app.wait_for("label:Tab nd").unwrap();
    app.wait_for("id:tabstrip >> label:working").unwrap();
    let count = |app: &Headless, l: &str| {
        app.screen()
            .count(&format!("id:tabstrip >> label:{l}"))
            .unwrap()
    };
    assert_eq!(
        (
            count(&app, "working"),
            count(&app, "running"),
            count(&app, "needs you"),
            count(&app, "stopped")
        ),
        (1, 1, 1, 0)
    );
    on_row(&app, "id:tabstrip >> label:working", "label:Tab wk");
    on_row(&app, "id:tabstrip >> label:running", "label:Tab rn");
    on_row(&app, "id:tabstrip >> label:needs you", "label:Tab nd");
    // `home`'s four are stopped; Start on a tab runs the session, and its mark follows.
    folder(&mut app, "home");
    app.wait_for("label:Tab cx").unwrap();
    app.wait(GONE / 3).unwrap();
    assert_eq!(count(&app, "stopped"), 4);
    act(&mut app, "sh", "Start session");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while count(&app, "stopped") > 3 {
        assert!(
            std::time::Instant::now() < end,
            "sh never showed as running"
        );
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
}

#[test]
fn the_tab_menu_follows_the_state() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    // A stopped shell: Start only.
    offers(
        &mut app,
        "sh",
        &["Start session"],
        &["Stop session", "Continue last conversation"],
    );
    // A stopped agent whose launcher continues: Start and Continue.
    offers(
        &mut app,
        "ag",
        &["Start session", "Continue last conversation"],
        &["Stop session"],
    );
    // A launcher without `continue`: no Continue.
    offers(
        &mut app,
        "cx",
        &["Start session"],
        &["Continue last conversation", "Stop session"],
    );
    // Running: Stop only.
    folder(&mut app, "work");
    offers(
        &mut app,
        "rn",
        &["Stop session"],
        &["Start session", "Continue last conversation"],
    );
}

#[test]
fn start_runs_the_launcher_fresh_in_its_directory() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    act(&mut app, "ag", "Start session");
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "ag");
    assert_eq!(
        (open["command"].as_str(), open["cwd"].as_str()),
        (Some("claude"), Some("C:/p/ag"))
    );
    assert_eq!(
        open["args"],
        json!([]),
        "Start is fresh: no continue, no resume"
    );
    // A shell starts its shell, in its directory.
    act(&mut app, "sh", "Start session");
    let sh = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "sh");
    assert_eq!(sh["cwd"], "C:/p/sh");
}

#[test]
fn continue_adds_the_launchers_continue_or_resumes_its_session() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    act(&mut app, "ag", "Continue last conversation");
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "ag");
    assert_eq!(open["args"], json!(["--continue"]));
    // A session with its CLI's id resumes it.
    act(&mut app, "re", "Continue last conversation");
    let re = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "re");
    assert_eq!(re["args"], json!(["--resume", "abc"]));
}

#[test]
fn stop_closes_the_terminal_and_keeps_the_session() {
    let node = Node::new();
    let (store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "rn", "Stop session");
    node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-02"
    });
    store.never(&mut app, "sessionRemove");
    // Stopped now: its tab's menu offers Start again.
    offers(&mut app, "rn", &["Start session"], &["Stop session"]);
}

#[test]
fn stop_asks_first_while_the_agent_works() {
    let node = Node::new();
    let (store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "wk", "Stop session");
    app.wait_for("text:Stop wk?").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
    app.press("text:/^Stop$/").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-01"
    });
    store.never(&mut app, "sessionRemove");
}

#[test]
fn stop_asks_first_while_the_agent_waits_for_you() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "nd", "Stop session");
    app.wait_for("text:Stop nd?").unwrap();
    app.wait_for("text:/^Its agent is waiting for you/")
        .unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Stop nd?", GONE).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn a_second_question_waits_for_the_first() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "wk", "Stop session");
    app.wait_for("text:Stop wk?").unwrap();
    // The second, asked while the first shows (the dev command reaches past the dialog): it waits its turn.
    app.send_host_event("dev.run", json!({ "line": "close-session nd" }))
        .unwrap();
    app.wait(GONE / 3).unwrap();
    assert!(
        app.screen().id("text:Delete session nd?").is_err(),
        "the second replaced the first"
    );
    app.press("text:Cancel").unwrap();
    app.wait_for("text:Delete session nd?").unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Delete session nd?", GONE).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn icons_only_draws_a_folders_strongest_state() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, true);
    // `work` takes its strongest: needs you (over working and running); `home`'s four are stopped.
    let folder = "id:rail >> label:Folder work";
    app.wait_for("id:rail >> label:needs you").unwrap();
    on_row(&app, "id:rail >> label:needs you", folder);
    assert_eq!(
        app.screen().count("id:rail >> label:working").unwrap(),
        0,
        "the folder shows one state"
    );
    assert_eq!(app.screen().count("id:rail >> label:stopped").unwrap(), 1);
    // A press shows the folder: its tabs are in the strip, a session's state on its tab.
    app.press(folder).unwrap();
    app.wait_for("label:Tab wk").unwrap();
    app.wait_for("id:tabstrip >> label:working").unwrap();
}

#[test]
fn starting_again_closes_the_ended_terminal_in_the_node() {
    // A terminal that ended by itself stays in the node with its screen: started again, it is closed there, or
    // the next start of the window brings both back under one name.
    let node = Node::new();
    node.answer("launchers", launchers());
    // `zz` is the one shown: the double's attach would say `ag` runs.
    node.terminals(json!([
        kept("running", "t-01", "zz", "C:/p/zz"),
        kept("exited", "t-09", "ag", "C:/p/ag")
    ]));
    let (folders, sessions) = homed(
        json!([{ "name": "zz", "dir": "C:/p/zz", "run": "claude" }, { "name": "ag", "dir": "C:/p/ag", "run": "claude" }]),
    );
    let _store = Store::new(&node, folders, sessions);
    node.channel.handle("orrery.tabs", |call| call.resolve(json!({ "tabs": [{ "panes": ["zz"], "shown": true }, { "panes": ["ag"] }], "dropped": [] })));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab ag").unwrap();
    act(&mut app, "ag", "Start session");
    node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-09"
    });
    node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "ag");
}

#[test]
fn deleting_a_session_closes_its_ended_terminal_too() {
    // Left in the node, an ended terminal comes back as a tab at the next start, with no session to delete it from.
    let node = Node::new();
    node.answer("launchers", launchers());
    node.terminals(json!([
        kept("running", "t-01", "zz", "C:/p/zz"),
        kept("exited", "t-09", "ag", "C:/p/ag")
    ]));
    let (folders, sessions) = homed(
        json!([{ "name": "zz", "dir": "C:/p/zz", "run": "claude" }, { "name": "ag", "dir": "C:/p/ag", "run": "claude" }]),
    );
    let store = Store::new(&node, folders, sessions);
    node.channel.handle("orrery.tabs", |call| call.resolve(json!({ "tabs": [{ "panes": ["zz"], "shown": true }, { "panes": ["ag"] }], "dropped": [] })));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab ag").unwrap();
    act(&mut app, "ag", "Delete session…");
    // Not running: deleted at once, with Undo (no question).
    app.wait_for("text:Deleted session ag").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-09"
    });
    store.wait(&mut app, "sessionRemove", |d| *d == json!({ "name": "ag" }));
}

/// A terminal the node held from before the start (`started` -1): it does not take the front.
fn kept(state: &str, id: &str, name: &str, cwd: &str) -> Value {
    let mut t = agent(id, name, cwd, state);
    t["started"] = json!(-1);
    t
}

/// Decision 0200: `machin = "box"` is ignored, and the agent would run on this computer. It does not start.
#[test]
fn a_session_whose_row_has_a_key_no_one_knows_does_not_start() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({
            "folders": [{ "name": "home", "open": true, "shown": true }],
            "sessions": [
                { "name": "sh", "folder": "home", "dir": "C:/p/sh", "shell": "bash" },
                { "name": "ag", "folder": "home", "dir": "C:/p/ag", "run": "claude" },
                { "name": "re", "folder": "home", "dir": "C:/p/re", "run": "claude" },
            ],
            "shells": [{ "name": "bash", "command": "bash", "args": [] }], "shell": null, "home": "C:/Users/me", "found": [],
            "odd": { "sessions": { "ag": ["machin"] }, "shells": { "bash": ["arg"] } }
        }))
    });
    // Broken, then fixed by hand: the sessions are read again.
    for state in [
        json!({ "problem": "line 1: x", "file": "C:/c.toml", "yours": true, "unknown": [] }),
        json!({ "unknown": [] }),
    ] {
        node.channel.send("config.changed", state).unwrap();
        app.wait(std::time::Duration::from_millis(300)).unwrap();
    }
    act(&mut app, "ag", "Start session");
    app.wait_for("text:/ag has machin in config-ade.toml/")
        .unwrap();
    act(&mut app, "sh", "Start session");
    app.wait_for("text:/the shell bash has arg in config-ade.toml/")
        .unwrap();
    node.never(&mut app, "request:terminal.open", |_| true);
    act(&mut app, "re", "Start session");
    node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "re");

    // Fixed by hand: the next Start reads the file again and runs it as it is then.
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({
            "folders": [{ "name": "home", "open": true, "shown": true }],
            "sessions": [{ "name": "ag", "folder": "home", "dir": "C:/p/fixed", "run": "claude" }],
            "shells": [], "shell": null, "home": "C:/Users/me", "found": [], "odd": {}
        }))
    });
    act(&mut app, "ag", "Start session");
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "ag");
    assert_eq!(open["cwd"], "C:/p/fixed");
}
