//! A session's lifecycle (`ui/lifecycle.ts`, plan 61 T2) and its states, over the fake node and a fake sessions
//! store: Start, Continue, Stop (asks while its agent works; the session stays), Delete (asks, stops, removes), all in
//! the session tab's context menu (decision 0179); each state's mark on its tab, and a folder's strongest state on
//! the sidebar's row, in the full rail and the icons-only rail.

use crate::common;
use crate::common::sessions as store;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use common::*;
use nsh_engine::HostCall;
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
        "id:rail >> label:/^Folder work,/"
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
    let folder = "id:rail >> label:/^Folder work,/";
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
    let close = node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-09"
    });
    // No stop: its program ended by itself, and what it left running goes on, unnamed.
    assert!(close["tree"].is_null(), "{close}");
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

// ── What a Stop leaves running (`terminal.close` with `tree`, `ui/left.ts`) ─────────────────────────────────────────────

/// The node names `programs` (`{ pid, name, why }`) as what a stop of `terminal` left, when the stop asks for the tree,
/// and nothing for any other terminal; End them ends them all.
fn leaves(node: &Node, terminal: &'static str, programs: Value) {
    node.on("request:terminal.close", move |d| {
        if d["tree"] != true {
            return Ok(json!({ "closed": d["terminal"] }));
        }
        let left = if d["terminal"] == terminal {
            programs.clone()
        } else {
            json!([])
        };
        Ok(json!({ "closed": d["terminal"], "left": left }))
    });
    node.answer("request:terminal.left", json!({ "left": [] }));
}

fn shown(app: &Headless, words: &str) -> bool {
    app.screen().texts().iter().any(|t| t.contains(words))
}

#[test]
fn stop_with_none_asks_nothing() {
    let node = Node::new();
    leaves(&node, "none", json!([]));
    let (_store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "rn", "Stop session");
    let close = node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-02"
    });
    assert_eq!(close["tree"], true, "{close}");
    app.wait(GONE / 2).unwrap();
    assert!(app.screen().id("text:Stop rn?").is_err(), "it asked");
    assert!(
        !shown(&app, "is stopped"),
        "nothing left, nothing said: {:?}",
        app.screen().texts()
    );
    node.never(&mut app, "request:terminal.left", |_| true);
}

#[test]
fn what_stays_is_named_with_end_them() {
    let node = Node::new();
    leaves(
        &node,
        "t-02",
        json!([{ "pid": 812, "name": "node", "why": "running" }, { "pid": 813, "name": "postgres", "why": "running" }]),
    );
    let (_store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "rn", "Stop session");
    app.wait_for("text:rn is stopped. Still running: node, postgres.")
        .unwrap();
    // Named, never ended without the press.
    node.never(&mut app, "request:terminal.left", |_| true);
    app.press("label:End them").unwrap();
    let left = node.wait_call(&mut app, "request:terminal.left", |_| true);
    assert_eq!(
        (left["terminal"].as_str(), left["end"].as_bool()),
        (Some("t-02"), Some(true))
    );
    assert!(left["pid"].is_null(), "no pid is ever sent: {left}");
    app.wait_for("text:✓ Ended: node, postgres.").unwrap();
    app.wait_for_gone("label:End them", GONE).unwrap();
    // Done: the notices keep the words, with no button.
    app.press("label:Notices").unwrap();
    app.wait_for(
        "id:menu >> label:rn is stopped. Still running: node (pid 812), postgres (pid 813).",
    )
    .unwrap();
    assert!(app.screen().id("id:menu >> label:End them").is_err());
}

#[test]
fn end_them_still_works_from_the_notices() {
    let node = Node::new();
    let code = json!([{ "pid": 9312, "name": "Code", "why": "window" }]);
    leaves(&node, "t-02", code.clone());
    // Its window asks whether to save: it still runs after the first press.
    node.answer("request:terminal.left", json!({ "left": code }));
    let (_store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "rn", "Stop session");
    app.wait_for("text:rn is stopped. Code is still open: it has a window of its own.")
        .unwrap();
    app.press("label:Dismiss").unwrap();
    app.wait_for_gone("label:End them", GONE).unwrap();
    app.press("label:Notices").unwrap();
    app.wait_for("id:menu >> label:End them").unwrap();
    app.press("id:menu >> label:End them").unwrap();
    app.wait_for(
        "text:✗ Still running: Code (pid 9312). It may be asking something in its window.",
    )
    .unwrap();
    // Not done: the button is still there, and the second press ends it.
    node.answer("request:terminal.left", json!({ "left": [] }));
    app.press("label:Notices").unwrap();
    app.wait_for("id:menu >> label:End them").unwrap();
    app.press("id:menu >> label:End them").unwrap();
    app.wait_for("text:✓ Ended: Code.").unwrap();
    assert_eq!(node.calls("request:terminal.left").len(), 2);
}

#[test]
fn what_the_system_refuses_has_no_button() {
    let node = Node::new();
    leaves(
        &node,
        "t-02",
        json!([{ "pid": 812, "name": "sudo", "why": "refused" }]),
    );
    let (_store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "rn", "Stop session");
    app.wait_for("text:rn is stopped. Orrery may not end sudo (pid 812): end it with the rights it was started with.")
        .unwrap();
    assert!(app.screen().id("label:End them").is_err());
}

#[test]
fn several_stops_of_one_moment_are_one_line() {
    let node = Node::new();
    node.on("request:terminal.close", |d| {
        let left = match d["terminal"].as_str() {
            Some("t-01") => json!([{ "pid": 5, "name": "postgres", "why": "running" }]),
            Some("t-02") => json!([{ "pid": 6, "name": "node", "why": "running" }]),
            _ => json!([]),
        };
        Ok(json!({ "closed": d["terminal"], "left": left }))
    });
    node.answer("request:terminal.left", json!({ "left": [] }));
    let (_store, mut app) = opened(&node, false);
    app.send_host_event("dev.run", json!({ "line": "pause" }))
        .unwrap();
    app.wait_for("text:Stop 3 agents?").unwrap();
    app.press("text:/^Stop all$/").unwrap();
    app.wait_for("text:3 sessions are stopped. Still running: postgres (wk), node (rn).")
        .unwrap();
    app.press("label:End them").unwrap();
    app.wait_for("text:✓ Ended: postgres (wk), node (rn).")
        .unwrap();
    // The one that left nothing is not asked again.
    let asked: Vec<Value> = node
        .calls("request:terminal.left")
        .iter()
        .map(|d| d["terminal"].clone())
        .collect();
    assert_eq!(asked, [json!("t-01"), json!("t-02")]);
}

#[test]
fn an_older_node_stops_as_before() {
    let node = Node::new();
    // It takes no notice of `tree`, and its answer has no `left`.
    node.answer("request:terminal.close", json!({ "closed": "t-02" }));
    let (store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "rn", "Stop session");
    node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-02"
    });
    app.wait(GONE / 2).unwrap();
    assert!(!shown(&app, "is stopped"), "{:?}", app.screen().texts());
    store.never(&mut app, "sessionRemove");
    offers(&mut app, "rn", &["Start session"], &["Stop session"]);
}

#[test]
fn a_deletes_undo_shows_first_and_end_them_after() {
    let node = Node::new();
    node.answer("launchers", launchers());
    node.terminals(json!([
        kept("running", "t-01", "zz", "C:/p/zz"),
        kept("exited", "t-09", "ag", "C:/p/ag")
    ]));
    leaves(
        &node,
        "t-09",
        json!([{ "pid": 812, "name": "node", "why": "running" }]),
    );
    let (folders, sessions) = homed(
        json!([{ "name": "zz", "dir": "C:/p/zz", "run": "claude" }, { "name": "ag", "dir": "C:/p/ag", "run": "claude" }]),
    );
    let store = Store::new(&node, folders, sessions);
    node.channel.handle("orrery.tabs", |call| call.resolve(json!({ "tabs": [{ "panes": ["zz"], "shown": true }, { "panes": ["ag"] }], "dropped": [] })));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab ag").unwrap();
    act(&mut app, "ag", "Delete session…");
    // Its program had ended by itself: deleted at once, with Undo, which nothing takes away.
    app.wait_for("text:Deleted session ag").unwrap();
    app.wait(GONE / 2).unwrap();
    app.wait_for("label:Undo").unwrap();
    assert!(app.screen().id("label:End them").is_err());
    store.wait(&mut app, "sessionRemove", |d| *d == json!({ "name": "ag" }));
    // The Undo's line gone, the other has its turn.
    app.press("label:Dismiss").unwrap();
    app.wait_for("text:ag is stopped. Still running: node.")
        .unwrap();
    app.press("label:End them").unwrap();
    node.wait_call(&mut app, "request:terminal.left", |d| {
        d["terminal"] == "t-09"
    });
}

/// What `terminal.left` answers for a stop this service does not know: it started again since.
fn unknown() -> Result<Value, String> {
    Err(json!({ "error": "this node does not know what that terminal left: it started again since. End them yourself", "code": "left_unknown" }).to_string())
}

#[test]
fn a_service_started_again_says_it_no_longer_knows_and_the_button_goes() {
    let node = Node::new();
    leaves(
        &node,
        "t-02",
        json!([{ "pid": 812, "name": "node", "why": "running" }]),
    );
    node.on("request:terminal.left", |_| unknown());
    let (_store, mut app) = opened(&node, false);
    folder(&mut app, "work");
    act(&mut app, "rn", "Stop session");
    app.wait_for("text:rn is stopped. Still running: node.")
        .unwrap();
    app.press("label:End them").unwrap();
    app.wait_for("text:✗ Not ended: node (pid 812). This node does not know what that terminal left: it started again since. End them yourself.")
        .unwrap();
    app.press("label:Notices").unwrap();
    app.wait_for("id:menu >> label:rn is stopped. Still running: node (pid 812).")
        .unwrap();
    assert!(app.screen().id("id:menu >> label:End them").is_err());
}

#[test]
fn programs_that_could_not_be_read_or_named_are_said() {
    let node = Node::new();
    node.on("request:terminal.close", |d| {
        Ok(match d["terminal"].as_str() {
            Some("t-01") => json!({ "closed": "t-01", "left": null }),
            Some("t-02") => json!({ "closed": "t-02", "left": [{ "pid": 6, "name": "node", "why": "running" }], "more": 50 }),
            _ => json!({ "closed": d["terminal"], "left": [] }),
        })
    });
    let (_store, mut app) = opened(&node, false);
    app.send_host_event("dev.run", json!({ "line": "pause" }))
        .unwrap();
    app.wait_for("text:Stop 3 agents?").unwrap();
    app.press("text:/^Stop all$/").unwrap();
    app.wait_for("text:3 sessions are stopped. Still running: node (rn) and 50 more. What wk started may still run: Orrery could not read the list of programs.")
        .unwrap();
}

/// `far` runs on devbox and `near` here, both in `home`. devbox's closes wait in `held` until the test answers them,
/// and its `terminal.left` answers what `left` gives.
fn with_devbox(
    node: &Node,
    left: impl Fn() -> Result<Value, String> + Send + Sync + 'static,
) -> (Store, Headless, Arc<Mutex<Vec<HostCall>>>) {
    let tabs = json!([{ "panes": ["near"], "shown": true }, { "panes": ["far"] }]);
    let (store, mut app, held) = devbox_window(node, left, "far", 1280.0, tabs);
    // Both read as running: devbox's terminals are listed after this computer's.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.screen().count("id:tabstrip >> label:running").unwrap() < 2 {
        assert!(std::time::Instant::now() < end, "far never ran");
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
    (store, app, held)
}

/// The window `width` points wide with `tabs`: `near` here, and `name` on devbox.
fn devbox_window(
    node: &Node,
    left: impl Fn() -> Result<Value, String> + Send + Sync + 'static,
    name: &'static str,
    width: f32,
    tabs: Value,
) -> (Store, Headless, Arc<Mutex<Vec<HostCall>>>) {
    node.answer("launchers", launchers());
    node.answer("machines", json!([
        { "name": orrery_app::machines::LOCAL, "ssh": null, "how": "local", "detail": null, "unused": false, "local": true, "state": "connected" },
        { "name": "devbox", "ssh": "me@devbox.example", "how": "ssh", "detail": null, "unused": false, "local": false, "state": "connected" },
    ]));
    let held: Arc<Mutex<Vec<HostCall>>> = Arc::default();
    let h = Arc::clone(&held);
    node.channel.handle("orrery.machineRequest", move |call| {
        let r = call.data()["request"].clone();
        match r["t"].as_str() {
            Some("terminal.list") => call
                .resolve(json!({ "terminals": [kept("running", "t-07", name, "/home/me/far")] })),
            Some("terminal.attach") => {
                call.resolve(json!({ "terminal": r["terminal"], "sub": 1, "seq": 0 }))
            }
            Some("terminal.close") => h.lock().unwrap().push(call),
            Some("terminal.left") => call.reply(left()),
            _ => call.resolve(json!({})),
        }
    });
    node.terminals(json!([kept("running", "t-01", "near", "C:/p/near")]));
    let (folders, sessions) = homed(json!([
        { "name": "near", "dir": "C:/p/near", "run": "claude" },
        { "name": name, "dir": "/home/me/far", "machine": "devbox", "run": "claude" },
    ]));
    let store = Store::new(node, folders, sessions);
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": tabs, "dropped": [] }))
    });
    let app = start_with(node, |config| {
        config.environment.os = nsh_core::platform::Os::Windows;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;
        config.viewport = nsh_core::Size::new(nsh_core::Points(width), nsh_core::Points(800.0));
    });
    (store, app, held)
}

/// Answers the close devbox holds with what it left: postgres.
fn far_stops(app: &mut Headless, held: &Mutex<Vec<HostCall>>) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let call = loop {
        if let Some(c) = held.lock().unwrap().pop() {
            break c;
        }
        assert!(std::time::Instant::now() < end, "devbox was never asked");
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    };
    call.resolve(
        json!({ "closed": "t-07", "left": [{ "pid": 9, "name": "postgres", "why": "running" }] }),
    );
}

#[test]
fn a_machine_away_keeps_its_button_and_the_next_press_ends_them() {
    let node = Node::new();
    let away = Arc::new(AtomicBool::new(true));
    let a = Arc::clone(&away);
    let (_store, mut app, held) = with_devbox(&node, move || {
        if a.load(Ordering::SeqCst) {
            Err(json!({ "error": "devbox is not connected: Reconnect it on the Machines screen (ctrl+space m)" }).to_string())
        } else {
            Ok(json!({ "left": [] }))
        }
    });
    act(&mut app, "far", "Stop session");
    far_stops(&mut app, &held);
    app.wait_for("text:far is stopped. Still running: postgres.")
        .unwrap();
    app.press("label:End them").unwrap();
    app.wait_for("text:✗ Not ended: postgres (pid 9). devbox is not connected: Reconnect it on the Machines screen (ctrl+space m).")
        .unwrap();
    // Connected again, its connection a new one: the same button works.
    away.store(false, Ordering::SeqCst);
    app.press("label:Notices").unwrap();
    app.wait_for("id:menu >> label:End them").unwrap();
    app.press("id:menu >> label:End them").unwrap();
    app.wait_for("text:✓ Ended: postgres.").unwrap();
    app.press("label:Notices").unwrap();
    app.wait_for("id:menu >> label:✓ Ended: postgres.").unwrap();
    assert!(app.screen().id("id:menu >> label:End them").is_err());
}

#[test]
fn another_machine_started_again_is_said_and_its_button_goes() {
    let node = Node::new();
    let (_store, mut app, held) = with_devbox(&node, unknown);
    act(&mut app, "far", "Stop session");
    far_stops(&mut app, &held);
    app.wait_for("text:far is stopped. Still running: postgres.")
        .unwrap();
    app.press("label:End them").unwrap();
    app.wait_for("text:/✗ Not ended: postgres .pid 9.. This node does not know/")
        .unwrap();
    app.press("label:Notices").unwrap();
    app.wait_for("id:menu >> label:far is stopped. Still running: postgres (pid 9).")
        .unwrap();
    assert!(app.screen().id("id:menu >> label:End them").is_err());
}

#[test]
fn a_stop_that_is_over_does_not_wait_for_a_slow_one() {
    let node = Node::new();
    leaves(
        &node,
        "t-01",
        json!([{ "pid": 812, "name": "node", "why": "running" }]),
    );
    let (_store, mut app, held) = with_devbox(&node, || Ok(json!({ "left": [] })));
    app.send_host_event("dev.run", json!({ "line": "pause" }))
        .unwrap();
    app.wait_for("text:Stop 2 agents?").unwrap();
    app.press("text:/^Stop all$/").unwrap();
    // devbox has not answered: near is told alone after 5 s.
    app.wait(std::time::Duration::from_secs(5)).unwrap();
    app.wait_for("text:near is stopped. Still running: node.")
        .unwrap();
    far_stops(&mut app, &held);
    app.wait_for("text:far is stopped. Still running: postgres.")
        .unwrap();
}

#[test]
fn a_delete_while_its_stop_goes_on_is_one_close_and_one_notice() {
    let node = Node::new();
    let (store, mut app, held) = with_devbox(&node, || Ok(json!({ "left": [] })));
    act(&mut app, "far", "Stop session");
    act(&mut app, "far", "Delete session…");
    app.wait_for("text:Delete session far?").unwrap();
    app.press("text:/^Delete$/").unwrap();
    app.wait(GONE / 2).unwrap();
    store.never(&mut app, "sessionRemove");
    assert_eq!(held.lock().unwrap().len(), 1, "one close for both");
    far_stops(&mut app, &held);
    store.wait(&mut app, "sessionRemove", |d| {
        *d == json!({ "name": "far" })
    });
    app.wait_for("text:far is stopped. Still running: postgres.")
        .unwrap();
    assert!(held.lock().unwrap().is_empty(), "closed again");
    app.press("label:Notices").unwrap();
    app.wait_for("id:menu >> label:far is stopped. Still running: postgres (pid 9).")
        .unwrap();
}

/// `with_devbox`, whose terminals are what `rows` holds when it is asked, and every request it gets, in order.
fn back_devbox(node: &Node) -> (Store, Headless, Arc<Mutex<Value>>, Arc<Mutex<Vec<Value>>>) {
    let (store, app, _) = with_devbox(node, unknown);
    let rows = Arc::new(Mutex::new(far("t-07", "far", 7)));
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (r, a) = (Arc::clone(&rows), Arc::clone(&asked));
    node.channel.handle("orrery.machineRequest", move |call| {
        let q = call.data()["request"].clone();
        a.lock().unwrap().push(q.clone());
        call.resolve(match q["t"].as_str() {
            Some("terminal.list") => r.lock().unwrap().clone(),
            Some("terminal.attach") => json!({ "terminal": q["terminal"], "sub": 1, "seq": 0 }),
            // An older node's: it does not say when it started.
            Some("terminal.open") => json!({ "terminal": "t-02" }),
            _ => json!({}),
        });
    });
    (store, app, rows, asked)
}

/// devbox's list: one running terminal.
fn far(id: &str, name: &str, started: u64) -> Value {
    let mut row = kept("running", id, name, "/home/me/far");
    row["started"] = json!(started);
    json!({ "terminals": [row] })
}

/// devbox is lost, then back.
fn cut(app: &mut Headless) {
    for state in ["lost", "connected"] {
        app.send_host_event(
            "machine.state",
            json!({ "name": "devbox", "ssh": "me@devbox.example", "how": "ssh", "unused": false, "local": false, "state": state }),
        )
        .unwrap();
        app.wait(GONE / 4).unwrap();
    }
}

fn count(asked: &Mutex<Vec<Value>>, t: &str) -> usize {
    asked.lock().unwrap().iter().filter(|q| q["t"] == t).count()
}

/// An older node numbers its terminals from 1 at each start: after a restart, the id a tab holds can be another's.
#[test]
fn a_machine_started_again_never_shows_another_agent_in_a_tab() {
    let node = Node::new();
    let (_store, mut app, rows, asked) = back_devbox(&node);
    // Once more as it was, so the tab knows when its terminal started.
    cut(&mut app);
    asked.lock().unwrap().clear();
    *rows.lock().unwrap() = far("t-07", "someone", 99);
    cut(&mut app);
    app.wait_for("text:far stopped while devbox was away: press Start to open it again.")
        .unwrap();
    assert_eq!(
        count(&asked, "terminal.close"),
        0,
        "that id is another's now"
    );
    assert_eq!(count(&asked, "terminal.input"), 0);
    // Start opens it again, in a terminal of its own.
    act(&mut app, "far", "Start session");
    app.wait(GONE / 2).unwrap();
    assert_eq!(count(&asked, "terminal.open"), 1);
    assert_eq!(count(&asked, "terminal.close"), 0);
}

#[test]
fn a_cut_link_attaches_the_same_terminal_again() {
    let node = Node::new();
    let (_store, mut app, rows, asked) = back_devbox(&node);
    // Stopped there meanwhile, then started here: this node says when only in its list.
    *rows.lock().unwrap() = json!({ "terminals": [] });
    cut(&mut app);
    *rows.lock().unwrap() = far("t-02", "far", 42);
    act(&mut app, "far", "Start session");
    app.wait(GONE / 2).unwrap();
    assert_eq!(count(&asked, "terminal.open"), 1);
    asked.lock().unwrap().clear();
    cut(&mut app);
    assert_eq!(
        count(&asked, "terminal.attach"),
        1,
        "the same view attaches once"
    );
    assert_eq!(
        count(&asked, "terminal.detach"),
        0,
        "and was never taken down"
    );
    assert_eq!(
        app.screen().count("id:tabstrip >> label:running").unwrap(),
        2,
        "far and near still run"
    );
}

/// The Machines screen reads the list too: when that is what says "connected" first, the agents come back all the same.
#[test]
fn a_machine_found_connected_by_the_machines_screen_has_its_agents_back() {
    let node = Node::new();
    let (_store, mut app, _rows, asked) = back_devbox(&node);
    app.send_host_event(
        "machine.state",
        json!({ "name": "devbox", "ssh": "me@devbox.example", "how": "ssh", "unused": false, "local": false, "state": "lost" }),
    )
    .unwrap();
    app.wait(GONE / 4).unwrap();
    asked.lock().unwrap().clear();
    app.send_host_event("dev.run", json!({ "line": "machines" }))
        .unwrap();
    app.wait(GONE / 2).unwrap();
    assert_eq!(count(&asked, "terminal.list"), 1);
}

fn devbox(app: &mut Headless, state: &str) {
    app.send_host_event(
        "machine.state",
        json!({ "name": "devbox", "ssh": "me@devbox.example", "how": "ssh", "unused": false, "local": false, "state": state }),
    )
    .unwrap();
    app.wait(GONE / 4).unwrap();
}

/// While devbox is away nothing says that `far` runs, nothing offers to stop it, and what is typed is not lost unsaid.
#[test]
fn a_session_says_that_its_machine_is_not_connected() {
    let node = Node::new();
    let (_store, mut app, _rows, asked) = back_devbox(&node);
    app.press("label:Tab far").unwrap();
    app.wait_for("label:Stop session").unwrap();
    assert!(app.screen().id("label:devbox not connected").is_err());
    devbox(&mut app, "lost");
    app.wait_for("label:devbox not connected").unwrap();
    assert!(app.screen().id("label:Stop session").is_err());
    // Its mark, and the count at the bottom: near alone is known to run.
    assert_eq!(
        app.screen()
            .count("id:tabstrip >> label:not connected")
            .unwrap(),
        1
    );
    app.wait_for("text:1 running").unwrap();
    app.type_text("id:term:devbox/t-07", "a").unwrap();
    app.wait_for("text:✗ devbox is not connected: what you type does not reach far. Press Reconnect in its header.")
        .unwrap();
    node.never(&mut app, "machineInput", |_| true);
    // Its tab's menu: Stop is off.
    act(&mut app, "far", "Stop session");
    app.wait(GONE / 4).unwrap();
    assert_eq!(count(&asked, "terminal.close"), 0);
    app.press_key("escape").unwrap();
    app.send_host_event("dev.run", json!({ "line": "goto" }))
        .unwrap();
    app.wait_for("text:devbox not connected").unwrap();
    app.press_key("escape").unwrap();
    app.press("label:Reconnect devbox").unwrap();
    let to = node.wait_call(&mut app, "machineConnect", |_| true);
    assert_eq!(to["name"], "devbox");
    // The one here says nothing of it.
    app.press("label:Tab near").unwrap();
    app.wait_for("label:Stop session").unwrap();
    assert!(app.screen().id("label:devbox not connected").is_err());
    app.press("label:Tab far").unwrap();
    devbox(&mut app, "connected");
    app.wait_for("label:Stop session").unwrap();
    assert!(app.screen().id("label:devbox not connected").is_err());
    app.wait_for("text:2 running").unwrap();
    app.type_text("id:term:devbox/t-07", "b").unwrap();
    node.wait_call(&mut app, "machineInput", |d| d["text"] == "b");
}

/// Reconnect in a menu opened while devbox was away, pressed once it is back: nothing is asked and nothing is said.
#[test]
fn reconnect_in_a_menu_left_open_does_nothing_once_the_machine_is_back() {
    let node = Node::new();
    let (_store, mut app, _rows, _asked) = back_devbox(&node);
    app.press("label:Tab far").unwrap();
    devbox(&mut app, "lost");
    app.right_click("label:Tab far").unwrap();
    app.wait_for("text:Reconnect devbox").unwrap();
    devbox(&mut app, "connected");
    app.press("text:Reconnect devbox").unwrap();
    node.never(&mut app, "machineConnect", |_| true);
    assert!(!app.shows("No machine named"));
}

/// Narrow, the header keeps some 12 characters of the name; the tag stays whole, and Reconnect.
#[test]
fn a_narrow_pane_of_a_machine_that_is_away_keeps_the_sessions_name() {
    const NAME: &str = "refunds-of-last-month";
    // The window's width, its panes, and what the tag says: one of two at some 300 points, then one at some 480.
    for (width, panes, says) in [
        (620.0, json!([NAME, "near"]), "away"),
        (492.0, json!([NAME]), "devbox not connected"),
    ] {
        let node = Node::new();
        let (_store, mut app, _held) = devbox_window(
            &node,
            unknown,
            NAME,
            width,
            json!([{ "split": "row", "panes": panes, "shown": true }]),
        );
        app.wait_for(&format!("label:Pane {NAME}")).unwrap();
        devbox(&mut app, "lost");
        let tag = format!("label:devbox not connected >> text:{says}");
        app.wait_for(&tag).unwrap();
        let name = rect(&app, &format!("label:Pane {NAME} >> text:{NAME}"));
        let tag = rect(&app, &tag);
        let again = rect(&app, "label:Reconnect devbox");
        assert!(name.w >= 12.0 * 6.0, "{width}: {name:?}");
        assert!(name.x + name.w <= tag.x, "{width}: {name:?} {tag:?}");
        assert!(tag.x + tag.w <= again.x, "{width}: {tag:?} {again:?}");
    }
}

/// A stopped session of a machine that is away: Start is off, in the pane and by any other way.
#[test]
fn nothing_starts_on_a_machine_that_is_not_connected() {
    let node = Node::new();
    let (_store, mut app, rows, asked) = back_devbox(&node);
    app.press("label:Tab far").unwrap();
    *rows.lock().unwrap() = json!({ "terminals": [] });
    cut(&mut app);
    app.wait_for("label:far is stopped").unwrap();
    devbox(&mut app, "lost");
    app.wait_for("text:devbox is not connected: this session starts there once it is")
        .unwrap();
    app.press("text:/^Start session$/").unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(count(&asked, "terminal.open"), 0);
    app.press("text:Reconnect devbox").unwrap();
    node.wait_call(&mut app, "machineConnect", |d| d["name"] == "devbox");
    devbox(&mut app, "connected");
    app.press("text:/^Start session$/").unwrap();
    app.wait(GONE / 2).unwrap();
    assert_eq!(count(&asked, "terminal.open"), 1);
}

/// The session in front stays in front, with its Start: what is typed next never goes to the one beside it.
#[test]
fn the_session_in_front_stays_in_front_when_its_machine_started_again() {
    let node = Node::new();
    let (_store, mut app, rows, asked) = back_devbox(&node);
    app.press("label:Tab far").unwrap();
    app.wait(GONE / 4).unwrap();
    cut(&mut app);
    *rows.lock().unwrap() = far("t-07", "someone", 99);
    cut(&mut app);
    app.wait_for("text:/^Start session$/").unwrap();
    app.wait(GONE / 2).unwrap();
    app.wait_for("text:/^Start session$/").unwrap();
    app.press("text:/^Start session$/").unwrap();
    app.wait(GONE / 2).unwrap();
    assert_eq!(count(&asked, "terminal.open"), 1);
}

/// "Send to far?" is open when its machine starts again and gives its id to another terminal: the text goes nowhere.
#[test]
fn a_text_asked_about_before_a_restart_never_reaches_who_has_the_id_now() {
    let node = Node::new();
    let (_store, mut app, rows, asked) = back_devbox(&node);
    cut(&mut app);
    app.send_host_event(
        "view.ask",
        json!({ "key": "review:panel", "ext": "review", "id": "1",
                "ask": { "op": "run", "name": "agent.send", "args": ["devbox/t-07", "run it"] } }),
    )
    .unwrap();
    app.wait_for("text:/^Send to far/").unwrap();
    *rows.lock().unwrap() = far("t-07", "someone", 99);
    cut(&mut app);
    asked.lock().unwrap().clear();
    app.wait(std::time::Duration::from_secs(1)).unwrap();
    app.press("text:/^Send$/").unwrap();
    let said = node.wait_call(&mut app, "answer", |d| d["id"] == "1");
    assert!(said.to_string().contains("far has stopped"), "{said}");
    node.never(&mut app, "terminalSend", |_| true);
}
