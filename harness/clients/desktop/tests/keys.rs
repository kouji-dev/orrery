//! The desktop's chords: a preset's (`[keys] preset = "vscode"`), one of `[keys.bind]`, the leader then `f`, and the
//! rail's `ctrl+b` (every preset but IntelliJ's) between the full rail and its icons, and `ctrl+alt` and an arrow
//! between a group's panes (every preset).

use crate::common;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};
use std::time::Duration;

const GOTO: &str = "text:Go to a session, a folder, a view, a command or a file";

/// One agent open, `[keys]` as given; the chords bound once `orrery.about` was read.
fn with_keys(keys: Value) -> nsh_testing::Headless {
    let node = Node::new();
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    // The folder every session is in (decision 0179): its tab, and the strip under it, hold the session's tab.
    node.answer("sessions", json!({ "folders": [{ "name": "home", "open": true }], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    let mut about = about();
    about["keys"] = keys;
    node.answer("about", about);
    no_saved_tabs(&node);
    let mut app = start(&node);
    ready(&mut app);
    node.wait_call(&mut app, "about", |_| true);
    app.wait(Duration::from_millis(200)).unwrap();
    app
}

/// `[[tabs]]` (`sessions.rs`): `saved` when asked; what the shell writes is answered.
fn saved_tabs(node: &Node, saved: Value) {
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": saved.clone(), "dropped": [] }))
    });
    node.channel.handle("orrery.tabsSave", |call| {
        let tabs = call.data()["tabs"].clone();
        call.resolve(json!({ "tabs": tabs, "dropped": [] }))
    });
}
fn no_saved_tabs(node: &Node) {
    saved_tabs(node, json!([]));
}

#[test]
fn ctrl_alt_right_moves_the_keys_to_the_next_pane_and_close_closes_that_one() {
    let node = Node::new();
    let list: Vec<Value> = ["a", "b"]
        .iter()
        .map(|n| json!({ "name": n, "run": "claude" }))
        .collect();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    saved_tabs(
        &node,
        json!([{ "split": "row", "panes": ["a", "b"], "shown": true }]),
    );
    node.terminals(json!([
        agent("t-01", "a", "C:/p/a", "running"),
        agent("t-02", "b", "C:/p/b", "running")
    ]));
    let mut about = about();
    // `terminal = []`: the window catches ctrl+w from a terminal too (unset, the program gets it).
    about["keys"] = json!({ "preset": "vscode", "bind": {}, "terminal": [] });
    node.answer("about", about);
    let mut app = start(&node);
    app.wait_for("label:Pane b").unwrap();
    node.wait_call(&mut app, "about", |_| true);
    app.wait(Duration::from_millis(200)).unwrap();
    app.send_host_event("chord", json!({ "chord": "ctrl+alt+right" }))
        .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.send_host_event("chord", json!({ "chord": "ctrl+w" }))
        .unwrap();
    app.wait_for_gone("label:Pane b", GONE).unwrap();
    app.wait_for("label:Pane a").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

/// `ctrl+alt+pagedown` and `ctrl+alt+pageup` (`next-folder`, `previous-folder`, in every preset) go round the open
/// folders, each on the tab it last showed; the tab-cycling keys stay inside the folder.
#[test]
fn ctrl_alt_page_down_and_up_go_round_the_open_folders_in_every_preset() {
    for preset in ["orrery", "vscode", "intellij"] {
        let node = Node::new();
        node.channel.handle("orrery.sessions", |call| {
            call.resolve(json!({
                "folders": [{ "name": "home", "open": true }, { "name": "work", "open": true }],
                "sessions": [{ "name": "a", "folder": "home", "run": "claude" }, { "name": "b", "folder": "work", "run": "claude" }],
                "shells": [], "shell": null, "home": "C:/Users/me", "found": []
            }))
        });
        saved_tabs(
            &node,
            json!([{ "panes": ["a"], "shown": true }, { "panes": ["b"], "shown": true }]),
        );
        node.terminals(json!([
            agent("t-01", "a", "C:/p/a", "running"),
            agent("t-02", "b", "C:/p/b", "running")
        ]));
        let mut about = about();
        about["keys"] = json!({ "preset": preset, "bind": {} });
        node.answer("about", about);
        let mut app = start(&node);
        app.wait_for("label:Pane a").unwrap();
        node.wait_call(&mut app, "about", |_| true);
        app.wait(Duration::from_millis(200)).unwrap();
        app.send_host_event("chord", json!({ "chord": "ctrl+alt+pagedown" }))
            .unwrap();
        app.wait_for("label:Pane b").unwrap();
        app.wait_for_gone("label:Pane a", GONE).unwrap();
        app.send_host_event("chord", json!({ "chord": "ctrl+alt+pageup" }))
            .unwrap();
        app.wait_for("label:Pane a").unwrap();
        app.wait_for_gone("label:Pane b", GONE).unwrap();
    }
}

#[test]
fn vscodes_ctrl_p_opens_go_to() {
    let mut app = with_keys(json!({ "preset": "vscode", "bind": {} }));
    // The window catches the chord (an agent's terminal has the keys) and tells the shell which.
    app.send_host_event("chord", json!({ "chord": "ctrl+p" }))
        .unwrap();
    app.wait_for(GOTO).unwrap();
}

/// config-ade.toml edited by hand while the window is open (UX A30): the host says `config.changed`, the shell reads
/// `[keys]` again and the new chord works, with no restart. A file that does not read is said, with what to do.
#[test]
fn a_config_edit_while_open_is_taken_without_a_restart() {
    let node = Node::new();
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    node.answer("sessions", json!({ "folders": [{ "name": "home", "open": true }], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    node.answer("about", about());
    no_saved_tabs(&node);
    let mut app = start(&node);
    ready(&mut app);
    node.wait_call(&mut app, "about", |_| true);
    app.wait(Duration::from_millis(200)).unwrap();
    app.send_host_event("chord", json!({ "chord": "ctrl+p" }))
        .unwrap();
    assert!(
        app.wait_for_gone(GOTO, GONE).is_ok(),
        "orrery's preset binds no ctrl+p"
    );

    node.channel
        .send(
            "config.changed",
            json!({ "problem": "line 3: expected `]`", "file": "C:/Users/me/.orrery/config-ade.toml", "yours": true, "unknown": [] }),
        )
        .unwrap();
    app.wait_for("text:/config-ade.toml is not read: line 3/")
        .unwrap();

    let mut edited = about();
    edited["keys"] = json!({ "preset": "vscode", "bind": {} });
    node.answer("about", edited);
    node.channel
        .send("config.changed", json!({ "unknown": [] }))
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.send_host_event("chord", json!({ "chord": "ctrl+p" }))
        .unwrap();
    app.wait_for(GOTO).unwrap();
}

#[test]
fn a_bound_chord_runs_its_command() {
    let mut app = with_keys(json!({ "preset": "orrery", "bind": { "settings": "alt+s" } }));
    app.send_host_event("chord", json!({ "chord": "alt+s" }))
        .unwrap();
    app.wait_for("text:[keys] leader").unwrap();
}

#[test]
fn the_leader_then_f_opens_go_to() {
    let mut app = with_keys(json!({ "preset": "orrery", "bind": {} }));
    // The host catches the leader, then the next key.
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.wait_for("text:leader…").unwrap();
    app.send_host_event("leader", json!({ "key": "f" }))
        .unwrap();
    app.wait_for(GOTO).unwrap();
    app.wait_for_gone("text:leader…", GONE).unwrap();
}

#[test]
fn ctrl_b_folds_the_rail_to_its_icons_and_back() {
    let mut app = with_keys(json!({ "preset": "orrery", "bind": {} }));
    app.wait_for("label:Pane claude · shop").unwrap();
    let full = rect(&app, "label:Pane claude · shop").x;
    app.send_host_event("chord", json!({ "chord": "ctrl+b" }))
        .unwrap();
    app.wait(GONE / 3).unwrap();
    // The icons-only rail: 48 wide, where the full one was 256.
    assert_eq!(
        full - rect(&app, "label:Pane claude · shop").x,
        256.0 - 48.0
    );
    app.send_host_event("chord", json!({ "chord": "ctrl+b" }))
        .unwrap();
    app.wait(GONE / 3).unwrap();
    assert_eq!(rect(&app, "label:Pane claude · shop").x, full);
}

#[test]
fn ctrl_b_unbound_leaves_the_rail_alone() {
    let mut app = with_keys(json!({ "preset": "orrery", "bind": { "sidebar": "" } }));
    app.wait_for("label:Pane claude · shop").unwrap();
    let full = rect(&app, "label:Pane claude · shop").x;
    app.send_host_event("chord", json!({ "chord": "ctrl+b" }))
        .unwrap();
    app.wait(GONE / 3).unwrap();
    assert_eq!(rect(&app, "label:Pane claude · shop").x, full);
}

// ── The old ADE's git, Performance and split keys (commit, push, graph, performance, split) ──────────────────────

/// A session `api` in a repository, shown; Changes, Git graph and Performance installed; `[keys]` as given. The
/// chords the shell hands the window (`orrery.chords`) are kept in the returned list, the last call last.
fn in_repo(
    keys: Value,
    tabs: Value,
) -> (Node, Headless, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
    let node = Node::new();
    let names: Vec<String> = tabs
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|t| t["panes"].as_array().cloned().unwrap_or_default())
        .filter_map(|p| p.as_str().map(str::to_owned))
        .collect();
    let sessions: Vec<Value> = names
        .iter()
        .map(|n| json!({ "name": n, "dir": format!("C:/p/{n}"), "run": "claude" }))
        .collect();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": sessions.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.on("git", |d: &Value| Ok(json!({ "code": 0, "out": format!("{}\nmain\n", d["folder"].as_str().unwrap_or_default()), "err": "" })));
    let mut changes = view("changes:panel", "Changes", "pane.right");
    changes["shows"] = json!("repository");
    node.answer(
        "views",
        json!([
            changes,
            view("git-graph:graph", "Git graph", "tab"),
            view("performance:processes", "Processes", "popup")
        ]),
    );
    let terms: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(i, n)| agent(&format!("t-0{}", i + 1), n, &format!("C:/p/{n}"), "running"))
        .collect();
    node.terminals(json!(terms));
    let mut about = about();
    about["keys"] = keys;
    node.answer("about", about);
    node.answer("tabs", json!({ "tabs": tabs, "dropped": [] }));
    let chords = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = std::sync::Arc::clone(&chords);
    node.channel.handle("orrery.chords", move |call| {
        seen.lock().unwrap().push(call.data()["chords"].clone());
        call.resolve(Value::Null);
    });
    let mut app = start(&node);
    app.wait_for(&format!("label:Pane {}", names[0])).unwrap();
    node.wait_call(&mut app, "about", |_| true);
    app.wait(Duration::from_millis(300)).unwrap();
    (node, app, chords)
}

fn one_session() -> Value {
    json!([{ "panes": ["api"], "shown": true }])
}

/// Sends a chord (`ctrl+enter`) or, with `leader:`, the leader then that key, as the window does.
fn press(app: &mut Headless, key: &str) {
    match key.strip_prefix("leader:") {
        Some(k) => {
            app.send_host_event("leader", json!({ "key": null }))
                .unwrap();
            app.send_host_event("leader", json!({ "key": k })).unwrap();
        }
        None => app
            .send_host_event("chord", json!({ "chord": key }))
            .unwrap(),
    }
    app.wait(Duration::from_millis(150)).unwrap();
}

/// Commit and push open Changes on the shown session, every press (UX B7: the view declares no `commit` or `push`
/// command, so a press while it shows runs none); graph opens the Git graph's tab, performance the Processes popup.
fn git_keys_run_their_commands(keys: Value, [commit, push, graph, perf]: [&str; 4]) {
    let (node, mut app, _) = in_repo(keys, one_session());
    let changes = |node: &Node| {
        node.calls("viewProps")
            .iter()
            .filter(|d| d["key"] == "changes:panel")
            .count()
    };
    let before = changes(&node);
    press(&mut app, commit);
    node.wait_call(&mut app, "viewProps", |d| d["key"] == "changes:panel");
    node.wait_call(&mut app, "viewFocus", |d| d["key"] == "changes:panel");
    press(&mut app, commit);
    press(&mut app, push);
    // Each press opened Changes again (its `viewProps` read git again); none ran a command the view lacks.
    assert_eq!(
        changes(&node) - before,
        3,
        "commit, commit, push: three openings of Changes"
    );
    node.never(&mut app, "viewCommand", |d| d["key"] == "changes:panel");
    press(&mut app, perf);
    node.wait_call(&mut app, "viewProps", |d| {
        d["key"] == "performance:processes"
    });
    press(&mut app, graph);
    node.wait_call(&mut app, "viewFocus", |d| d["key"] == "git-graph:graph");
}

#[test]
fn vscodes_git_performance_and_graph_chords_run_their_commands() {
    git_keys_run_their_commands(
        json!({ "preset": "vscode", "bind": {} }),
        ["ctrl+enter", "ctrl+shift+k", "ctrl+shift+g", "ctrl+shift+u"],
    );
}

#[test]
fn the_leader_runs_commit_push_graph_and_performance() {
    git_keys_run_their_commands(
        json!({ "preset": "orrery", "bind": {} }),
        ["leader:c", "leader:u", "leader:h", "leader:r"],
    );
}

#[test]
fn split_unsplits_a_split_tab_with_its_chord_and_the_leader() {
    for (keys, key) in [
        (json!({ "preset": "vscode", "bind": {} }), "ctrl+\\"),
        (json!({ "preset": "orrery", "bind": {} }), "leader:s"),
    ] {
        let (node, mut app, _) = in_repo(
            keys,
            json!([{ "split": "row", "panes": ["a", "b"], "shown": true }]),
        );
        app.wait_for("label:Pane b").unwrap();
        press(&mut app, key);
        // The focused pane goes to a tab of its own: two tabs saved.
        node.wait_call(&mut app, "tabsSave", |d| {
            d["tabs"].as_array().is_some_and(|t| t.len() == 2)
        });
    }
}

#[test]
fn the_window_takes_only_the_presets_chords_so_a_shells_keys_reach_the_terminal() {
    // ctrl+b too: the sidebar's chord is left to a terminal by default (Claude Code's background key, tmux's prefix).
    let shell = [
        "ctrl+c", "ctrl+d", "ctrl+r", "ctrl+l", "ctrl+a", "ctrl+e", "ctrl+k", "ctrl+u", "ctrl+w",
        "ctrl+b", "alt+b", "alt+f",
    ];
    let (_n, _app, chords) = in_repo(json!({ "preset": "orrery", "bind": {} }), one_session());
    let taken = chords
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("the shell hands the window its chords");
    for c in shell
        .iter()
        .chain(&["ctrl+enter", "ctrl+shift+k", "ctrl+\\"])
    {
        assert!(
            !taken.as_array().unwrap().iter().any(|t| t == c),
            "the orrery preset takes {c} from the terminal: {taken}"
        );
    }
    let (_n, _app, chords) = in_repo(json!({ "preset": "vscode", "bind": {} }), one_session());
    let taken = chords
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("the shell hands the window its chords");
    for c in [
        "ctrl+enter",
        "ctrl+shift+k",
        "ctrl+shift+g",
        "ctrl+shift+u",
        "ctrl+\\",
    ] {
        assert!(
            taken.as_array().unwrap().iter().any(|t| t == c),
            "vscode does not bind {c}: {taken}"
        );
    }
    // Every preset binds ctrl+w (close), but `[keys] terminal` unset leaves it to the terminal: a shell's keys all stay.
    for c in shell {
        assert!(
            !taken.as_array().unwrap().iter().any(|t| t == c),
            "vscode takes {c} from the terminal: {taken}"
        );
    }
}

// ── Find in terminal: the palette's row, the leader's `/` (`terminals.rs` has the row itself) ────────────────────

#[test]
fn find_in_terminal_is_a_command_of_the_palette() {
    let (_node, mut app, chords) =
        in_repo(json!({ "preset": "orrery", "bind": {} }), one_session());
    commands(&mut app);
    app.wait_for("text:Type a command").unwrap();
    app.type_text("text:Type a command", "find in").unwrap();
    app.wait_for("text:Find in terminal").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("label:Find in the terminal").unwrap();
    // Orrery's keys give it no direct chord: the leader's `/` only.
    assert!(
        chords
            .lock()
            .unwrap()
            .iter()
            .all(|c| !c.as_array().unwrap().iter().any(|x| x == "ctrl+f"))
    );
}

// ── `[keys] terminal`: a listed command's chord is left to the program while a terminal has the keys ─────────────

/// The chords the shell handed the window last.
fn last(chords: &std::sync::Mutex<Vec<Value>>) -> Vec<String> {
    let all = chords.lock().unwrap();
    let last = all
        .last()
        .cloned()
        .expect("the shell hands the window its chords");
    last.as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c.as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_listed_chord_is_left_to_a_terminal_and_caught_again_on_a_view_tab() {
    let (node, mut app, chords) = in_repo(
        json!({ "preset": "vscode", "bind": {}, "terminal": ["back"] }),
        one_session(),
    );
    let now = last(&chords);
    assert!(
        !now.contains(&"alt+shift+left".to_owned()),
        "back's chord is the terminal's: {now:?}"
    );
    for c in ["alt+shift+right", "ctrl+p", "ctrl+shift+g"] {
        assert!(now.contains(&c.to_owned()), "{c} is still caught: {now:?}");
    }
    // The Git graph's tab shown: no terminal has the keys, back's chord is caught again.
    press(&mut app, "ctrl+shift+g");
    node.wait_call(&mut app, "viewFocus", |d| d["key"] == "git-graph:graph");
    app.wait(Duration::from_millis(200)).unwrap();
    let now = last(&chords);
    assert!(
        now.contains(&"alt+shift+left".to_owned()),
        "back is caught on a view's tab: {now:?}"
    );
}

#[test]
fn settings_in_a_terminal_switch_writes_keys_terminal() {
    let (node, mut app, _) = in_repo(
        json!({ "preset": "vscode", "bind": { "settings": "alt+s" }, "terminal": null }),
        one_session(),
    );
    press(&mut app, "alt+s");
    app.wait_for("text:[keys] leader").unwrap();
    // The first row with a chord: New session (ctrl+shift+n). Off = left to the program.
    app.press("text:In a terminal >> nth=0").unwrap();
    // `[keys] terminal` unset reads as ["close", "sidebar"]: the whole list is written, the default's kept.
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["keys", "terminal"]) && d["value"] == "close,sidebar,new-agent"
    });
}

// ── Ctrl+W: closes the shown tab, a terminal keeps it unless `[keys] terminal` says otherwise ───────────────────

/// Waits until the chords the shell handed the window last match `pred`.
fn chords_when(
    app: &mut Headless,
    chords: &std::sync::Mutex<Vec<Value>>,
    pred: impl Fn(&[String]) -> bool,
) -> Vec<String> {
    let end = std::time::Instant::now() + GONE * 2;
    loop {
        let now = last(chords);
        if pred(&now) {
            return now;
        }
        assert!(
            std::time::Instant::now() < end,
            "the chords never matched; the last: {now:?}"
        );
        app.wait(Duration::from_millis(50)).unwrap();
    }
}

#[test]
fn ctrl_w_is_left_to_a_terminal_by_default_in_every_preset() {
    for preset in ["orrery", "vscode", "intellij"] {
        let (_n, mut app, chords) = in_repo(
            json!({ "preset": preset, "bind": {}, "terminal": null }),
            one_session(),
        );
        // forward's chord is in every preset: the chords of `[keys]` as read are handed over.
        let now = chords_when(&mut app, &chords, |c| {
            c.iter().any(|x| x == "alt+shift+right")
        });
        assert!(
            !now.iter().any(|x| x == "ctrl+w"),
            "{preset}: the window takes ctrl+w from the terminal: {now:?}"
        );
    }
}

#[test]
fn ctrl_w_closes_a_view_tab() {
    for (preset, open) in [
        ("vscode", "ctrl+shift+g"),
        ("orrery", "leader:h"),
        ("intellij", "alt+9"),
    ] {
        let (node, mut app, chords) = in_repo(
            json!({ "preset": preset, "bind": {}, "terminal": null }),
            one_session(),
        );
        press(&mut app, open);
        app.wait_for("label:Tab Git graph · api").unwrap();
        // No terminal has the keys: the window catches ctrl+w.
        chords_when(&mut app, &chords, |c| c.iter().any(|x| x == "ctrl+w"));
        press(&mut app, "ctrl+w");
        app.wait_for_gone("label:Tab Git graph · api", GONE)
            .unwrap();
        app.wait_for("label:Tab api").unwrap();
        node.never(&mut app, "request:terminal.close", |_| true);
    }
}

#[test]
fn ctrl_w_closes_the_shown_file_then_the_files_pane() {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": [{ "name": "sh", "dir": "C:/Users/me" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    saved_tabs(&node, json!([{ "panes": ["sh"], "shown": true }]));
    node.channel.handle("orrery.paneKinds", |call| {
        call.resolve(json!({ "kinds": [{ "kind": "files:editor", "ext": "files", "pane": "editor", "title": "Files", "icon": "file", "items": true, "once": "tab" }], "actions": [] }))
    });
    node.terminals(json!([{ "terminal": "t-01", "name": "sh", "command": "pwsh", "cwd": "C:/Users/me", "state": "running" }]));
    let mut about = about();
    about["keys"] = json!({ "preset": "vscode", "bind": {}, "terminal": null });
    node.answer("about", about);
    let chords = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = std::sync::Arc::clone(&chords);
    node.channel.handle("orrery.chords", move |call| {
        seen.lock().unwrap().push(call.data()["chords"].clone());
        call.resolve(Value::Null);
    });
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab sh").unwrap();
    node.wait_call(&mut app, "about", |_| true);
    // The shell's terminal has the keys: ctrl+w is its.
    let now = chords_when(&mut app, &chords, |c| c.iter().any(|x| x == "ctrl+p"));
    assert!(!now.iter().any(|x| x == "ctrl+w"), "{now:?}");
    // Two files opened by Files, in its pane beside the session (decision 0184): the pane has the keys.
    for (id, name) in [("a1", "retry.ts"), ("a2", "notes.md")] {
        let item = json!({ "id": format!("C:/p/{name}"), "title": name, "props": { "path": format!("C:/p/{name}"), "root": "C:/p" } });
        app.send_host_event("view.ask", json!({ "id": id, "key": "files:tree", "ext": "files", "ask": "tabs", "what": "openItem", "args": { "kind": "files:editor", "item": item, "once": "tab" } })).unwrap();
        app.wait_for(&format!("label:{name}")).unwrap();
    }
    chords_when(&mut app, &chords, |c| c.iter().any(|x| x == "ctrl+w"));
    // The shown file goes, the other stays; then the last one takes the pane with it. The session's tab stays.
    press(&mut app, "ctrl+w");
    app.wait_for_gone("label:notes.md", GONE).unwrap();
    app.wait_for("label:retry.ts").unwrap();
    press(&mut app, "ctrl+w");
    app.wait_for_gone("label:retry.ts", GONE).unwrap();
    app.wait_for("label:Tab sh").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn with_keys_terminal_empty_ctrl_w_closes_the_terminals_tab() {
    let (node, mut app, chords) = in_repo(
        json!({ "preset": "orrery", "bind": {}, "terminal": [] }),
        json!([{ "panes": ["api"], "shown": true }, { "panes": ["web"] }]),
    );
    // The session's terminal has the keys, and the window catches ctrl+w all the same.
    chords_when(&mut app, &chords, |c| c.iter().any(|x| x == "ctrl+w"));
    press(&mut app, "ctrl+w");
    app.wait_for_gone("label:Tab api", GONE).unwrap();
    app.wait_for("label:Tab web").unwrap();
    // Closing a tab never stops its session.
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn settings_close_switch_on_leaves_only_the_sidebar_in_keys_terminal() {
    let (node, mut app, _) = in_repo(
        json!({ "preset": "vscode", "bind": { "settings": "alt+s" }, "terminal": null }),
        one_session(),
    );
    press(&mut app, "alt+s");
    app.wait_for("text:[keys] leader").unwrap();
    // The second row with a chord: close (ctrl+w), off by default. On: the window takes it from a terminal too, and
    // the default's other entry (the sidebar's ctrl+b, UX A2) is kept.
    app.press("text:In a terminal >> nth=1").unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["keys", "terminal"]) && d["value"] == "sidebar"
    });
}
