//! Two accounts of one agent, side by side (board `new-session-accounts`, `account-tag`, `account-missing`,
//! `settings-accounts`): New session's field and its dialog, Edit session, Continue, the header, a start that cannot
//! be on its account, the folder's memory, Settings and a caller's create. No agent runs: the host's answers
//! (`accountAdd`, `accountState`, `accountRemove`, `terminal.open`) are given here in the shapes it answers them.

use crate::common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};

/// `orrery.launchers`: Claude Code can have accounts, Codex's extension says nothing of them.
fn launchers(node: &Node) {
    node.answer(
        "launchers",
        json!([
            { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "resume": ["--resume", "{session}"], "continue": ["--continue"], "glyph": "C", "account": { "usual": "~/.claude" }, "found": true },
            { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": [], "install": null, "glyph": "X", "found": true },
        ]),
    );
}
fn work() -> Value {
    json!({ "agent": "claude", "name": "Work", "folder": "~/.claude-work" })
}

/// The host's list over `folders`, `sessions` and `accounts`, changed by the calls as the host changes it.
fn host(node: &Node, folders: Value, sessions: Value, accounts: Value) -> Arc<Mutex<Value>> {
    let all = Arc::new(Mutex::new(json!({
        "folders": folders, "sessions": sessions, "shells": [], "shell": null, "home": "C:/Users/me", "found": [],
        "defaults": {}, "ownDefaults": { "accounts": accounts },
    })));
    for name in [
        "sessions",
        "sessionSave",
        "sessionMove",
        "folderSave",
        "folderRemove",
        "folderMove",
        "accountAdd",
        "accountRemove",
    ] {
        let all = all.clone();
        node.on(name, move |d| {
            let mut s = all.lock().unwrap();
            match name {
                "sessionSave" => {
                    let rows = s["sessions"].as_array_mut().unwrap();
                    match rows.iter_mut().find(|x| x["name"] == d["was"]) {
                        Some(row) => *row = d["session"].clone(),
                        None => rows.push(d["session"].clone()),
                    }
                }
                "folderSave" => {
                    let rows = s["folders"].as_array_mut().unwrap();
                    match rows.iter_mut().find(|x| x["name"] == d["was"]) {
                        // As `folderSave`: the agents named, `null` taken out, the others as they were.
                        Some(row) => {
                            for (agent, name) in d["account"].as_object().into_iter().flatten() {
                                row["account"][agent] = name.clone();
                            }
                            if let Some(kept) = row["account"].as_object_mut() {
                                kept.retain(|_, name| !name.is_null());
                            }
                        }
                        None => rows.push(json!({ "name": d["name"], "open": true, "account": d["account"] })),
                    }
                }
                "folderRemove" => s["folders"].as_array_mut().unwrap().retain(|x| x["name"] != d["name"]),
                "accountAdd" => {
                    let rows = s["ownDefaults"]["accounts"].as_array_mut().unwrap();
                    if let Some(usual) = d["usual"].as_str() {
                        rows.push(json!({ "agent": d["agent"], "name": usual }));
                    }
                    if !rows.iter().any(|a| a["agent"] == d["agent"] && a["name"] == d["name"]) {
                        let mut row = json!({ "agent": d["agent"], "name": d["name"], "folder": d["folder"] });
                        // As the file has it: a typed command is its words.
                        match &d["key"] {
                            Value::Null => {}
                            Value::String(line) if !line.starts_with('$') => {
                                row["key"] = line.split(' ').collect();
                            }
                            key => row["key"] = key.clone(),
                        }
                        rows.push(row);
                    }
                    return Ok(json!({ "account": d["name"], "signedIn": false }));
                }
                "accountRemove" => {
                    s["ownDefaults"]["accounts"].as_array_mut().unwrap().retain(|a| a["agent"] != d["agent"] || a["name"] != d["name"]);
                    return Ok(json!({}));
                }
                _ => {}
            }
            Ok(s.clone())
        });
    }
    node.answer("accountState", json!({ "signedIn": true }));
    all
}

/// New session on Claude Code, in the folder `payments`, with these accounts; the folder remembers `kept`.
fn dialog(node: &Node, accounts: Value, kept: Value) -> Headless {
    dialog_in(node, accounts, kept, start)
}

/// As `dialog`, in the app that `begin` starts.
fn dialog_in(
    node: &Node,
    accounts: Value,
    kept: Value,
    begin: impl FnOnce(&Node) -> Headless,
) -> Headless {
    launchers(node);
    host(
        node,
        json!([{ "name": "payments", "open": true, "shown": true, "account": kept }]),
        json!([]),
        accounts,
    );
    let mut app = begin(node);
    app.wait_for("text:No session open in this folder").unwrap();
    app.press("id:rail >> label:New session").unwrap();
    app.press("text:Claude Code").unwrap();
    app
}

/// `api`, a Claude Code session with `row` put over it, stopped in its pane (`running`: the terminal `t-01` with that put over it).
fn session(node: &Node, accounts: Value, row: Value, running: Option<Value>) -> Headless {
    launchers(node);
    let mut api = json!({ "id": "s-api00000", "name": "api", "folder": "payments", "dir": "C:/p/api", "run": "claude" });
    for (k, v) in row.as_object().unwrap() {
        api[k] = v.clone();
    }
    host(
        node,
        json!([{ "name": "payments", "open": true, "shown": true }, { "name": "home", "open": true }]),
        json!([api]),
        accounts,
    );
    if let Some(over) = running {
        let mut t = agent("t-01", "api", "C:/p/api", "running");
        for (k, v) in over.as_object().unwrap() {
            t[k] = v.clone();
        }
        node.terminals(json!([t]));
    }
    node.answer(
        "tabs",
        json!({ "tabs": [{ "panes": ["api"], "shown": true }], "dropped": [] }),
    );
    let mut app = start_desktop(node);
    app.wait_for("label:Pane api").unwrap();
    app
}

/// The host's refusal of a start, with its code.
fn no_account(code: &str, why: &str) -> String {
    json!({ "code": code, "refused": { "why": why, "fix": "Edit the session" } }).to_string()
}

#[test]
fn new_session_picks_the_folders_account() {
    let node = Node::new();
    let mut app = dialog(&node, json!([work()]), json!({ "claude": "Work" }));
    // Its sign-in is asked for the picked account alone.
    let asked = node.wait_call(&mut app, "accountState", |_| true);
    assert_eq!(asked, json!({ "agent": "claude", "name": "Work" }));
    app.press("text:Create").unwrap();
    let saved = node.wait_call(&mut app, "sessionSave", |_| true);
    assert_eq!(saved["session"]["account"], "Work");
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(
        (&open["launcher"], &open["account"]),
        (&json!("claude"), &json!("Work"))
    );
    // Nothing to remember: it is what the folder had.
    node.never(&mut app, "folderSave", |_| true);
}

#[test]
fn another_pick_is_remembered_and_the_usual_one_is_no_entry() {
    let node = Node::new();
    let mut app = dialog(
        &node,
        json!([work()]),
        json!({ "claude": "Work", "codex": "Lab" }),
    );
    app.press("label:Usual").unwrap();
    app.wait_for("text:~/.claude").unwrap();
    app.press("text:Create").unwrap();
    let saved = node.wait_call(&mut app, "sessionSave", |_| true);
    assert!(saved["session"].get("account").is_none(), "{saved}");
    let kept = node.wait_call(&mut app, "folderSave", |_| true);
    assert_eq!(
        (&kept["was"], &kept["account"]),
        (&json!("payments"), &json!({ "claude": null })),
        "this agent's alone: codex's may be another in the file by now"
    );
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert!(
        open.get("account").is_none() && open.get("launcher").is_none(),
        "as it always was: {open}"
    );
}

/// The boxes are one stop, and the arrows move the pick.
#[test]
fn the_arrows_move_the_pick() {
    let node = Node::new();
    // On Linux: the driver hands a view its raw keys there only (`onKeyDown`), as the boxes read the arrows.
    let mut app = dialog_in(&node, json!([work()]), json!({}), |node| {
        start_with(node, |config| {
            config.environment.os = nsh_core::platform::Os::Linux;
            config.environment.idiom = nsh_core::platform::Idiom::Desktop;
        })
    });
    app.wait_for("label:Account, Usual").unwrap();
    // From Directory, the field before Run: few stops are between it and the boxes.
    let dir = field_after(&app, "text:DIRECTORY");
    app.type_text(&dir, "C:/p/api").unwrap();
    // One `tab` stop for them all, past that field's own button.
    let mut stops = 0;
    while app.screen().id("label:Account, Work").is_err() {
        stops += 1;
        assert!(
            stops < 6,
            "no `tab`, then `right`, moves the pick: {:?}",
            app.screen().texts()
        );
        app.press_key("tab").unwrap();
        app.press_key("right").unwrap();
        app.wait(Duration::from_millis(50)).unwrap();
    }
    app.press_key("right").unwrap();
    app.wait_for("label:Account, Usual").unwrap();
    app.press_key("left").unwrap();
    app.wait_for("label:Account, Work").unwrap();
    // The next stop is the button, not the second box.
    app.press_key("tab").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:Add an account of Claude Code").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Add an account of Claude Code", GONE)
        .unwrap();
    app.press("text:Create").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["account"], "Work", "what the arrows picked");
}

#[test]
fn an_agent_with_one_account_has_no_field() {
    let node = Node::new();
    let mut app = dialog(&node, json!([]), json!({}));
    // One that can have more: where it is, and the button. Nothing is asked of it.
    app.wait_for("text:~/.claude").unwrap();
    app.wait_for("text:Add an account").unwrap();
    app.press("text:Codex").unwrap();
    app.wait_for_gone("text:ACCOUNT", GONE).unwrap();
    app.press("text:Claude Code").unwrap();
    app.press("text:Create").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert!(
        open.get("account").is_none() && open.get("launcher").is_none(),
        "{open}"
    );
    node.never(&mut app, "accountState", |_| true);
}

#[test]
fn sign_in_adds_and_picks() {
    let node = Node::new();
    let mut app = dialog(&node, json!([]), json!({}));
    app.press("text:Add an account").unwrap();
    app.wait_for("text:Add an account of Claude Code").unwrap();
    // No name yet: said, and nothing is asked of the host.
    app.press("text:Sign in").unwrap();
    app.wait_for("text:Type a name for it, like Work.").unwrap();
    node.never(&mut app, "accountAdd", |_| true);
    app.type_text("label:Account name", "Work").unwrap();
    app.type_text("label:Usual account name", "Personal")
        .unwrap();
    app.press("text:Sign in").unwrap();
    // The folder follows the name.
    assert_eq!(
        node.wait_call(&mut app, "accountAdd", |_| true),
        json!({ "agent": "claude", "name": "Work", "folder": "~/.claude-work", "usual": "Personal" })
    );
    app.wait_for_gone("text:Add an account of Claude Code", GONE)
        .unwrap();
    app.wait_for("label:Account, Work").unwrap();
    app.wait_for("label:Personal").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "sessionSave", |_| true)["session"]["account"],
        "Work"
    );
}

/// A refusal is said in the dialog, which keeps what was typed; Return on its Cancel makes no session.
#[test]
fn a_refused_account_keeps_the_dialog() {
    let node = Node::new();
    let mut app = dialog(&node, json!([]), json!({}));
    let why = "Claude Code says it is signed in with an empty folder, so two folders would share one account";
    node.on("accountAdd", move |_| {
        Err(refused(why, "Nothing was added"))
    });
    app.press("text:Add an account").unwrap();
    app.type_text("label:Account name", "Work").unwrap();
    app.press("text:Sign in").unwrap();
    app.wait_for(&format!("text:{why}. Nothing was added"))
        .unwrap();
    app.wait_for("text:Work").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Add an account of Claude Code", GONE)
        .unwrap();
    app.wait_for("text:New session").unwrap();
    node.never(&mut app, "sessionSave", |_| true);
}

#[test]
fn a_prompt_waits_for_the_sign_in_and_is_kept() {
    let node = Node::new();
    let mut app = dialog(&node, json!([work()]), json!({ "claude": "Work" }));
    node.answer("accountState", json!({ "signedIn": false }));
    app.type_text(
        "text:/optional: what the agent should do/",
        "Fix the refund",
    )
    .unwrap();
    app.press("text:Create").unwrap();
    app.wait_for("text:Work is not signed in yet. Create the session without a prompt, sign in, then send it.").unwrap();
    app.wait_for("text:Fix the refund").unwrap();
    node.never(&mut app, "sessionSave", |_| true);
    // Signed in meanwhile: asked again, and it goes.
    node.answer("accountState", json!({ "signedIn": true }));
    app.press("text:Create").unwrap();
    node.wait_call(&mut app, "sessionSave", |_| true);
}

#[test]
fn a_picked_account_not_signed_in_says_so_and_create_works() {
    let node = Node::new();
    node.answer("accountState", json!({ "signedIn": false }));
    launchers(&node);
    host(
        &node,
        json!([{ "name": "payments", "open": true, "shown": true }]),
        json!([]),
        json!([work()]),
    );
    node.answer("accountState", json!({ "signedIn": false }));
    let mut app = start(&node);
    app.wait_for("text:No session open in this folder").unwrap();
    app.press("id:rail >> label:New session").unwrap();
    app.press("text:Claude Code").unwrap();
    app.press("label:Work").unwrap();
    app.wait_for("label:Work, not signed in").unwrap();
    app.wait_for(
        "text:Work is not signed in yet: Claude Code asks you to sign in when the session starts.",
    )
    .unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.open", |_| true)["account"],
        "Work"
    );
}

#[test]
fn another_account_is_a_restart_and_a_new_conversation() {
    let node = Node::new();
    let mut app = session(
        &node,
        json!([work()]),
        json!({ "session": "abc" }),
        Some(json!({})),
    );
    app.right_click("label:Tab api").unwrap();
    app.press("id:menu >> label:Edit session…").unwrap();
    app.press("label:Work").unwrap();
    app.wait_for("text:Its conversation stays in Usual. It starts a new one in Work.")
        .unwrap();
    app.wait_for("text:Applies when the session restarts")
        .unwrap();
    app.press("text:Save").unwrap();
    let saved = node.wait_call(&mut app, "sessionSave", |_| true);
    assert_eq!(saved["session"]["account"], "Work");
    assert!(
        saved["session"].get("session").is_none(),
        "the conversation is the other account's: {saved}"
    );
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.close", |_| true)["terminal"],
        "t-01"
    );
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(
        (&open["account"], &open["args"]),
        (&json!("Work"), &json!([]))
    );
    // Not what New session does: the folder goes on with the account it had.
    node.never(&mut app, "folderSave", |_| true);
}

#[test]
fn continue_stays_on_its_account() {
    let node = Node::new();
    let mut app = session(&node, json!([work()]), json!({ "account": "Work" }), None);
    app.press("label:Continue the last conversation").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(
        (&open["account"], &open["args"]),
        (&json!("Work"), &json!(["--continue"]))
    );
}

/// The row was edited since: the header says what runs, not what the file says. The usual one is said too.
#[test]
fn the_header_says_the_account_of_the_process() {
    let node = Node::new();
    let mut app = session(
        &node,
        json!([work()]),
        json!({}),
        Some(json!({ "account": "Work" })),
    );
    app.wait_for("label:Account Work").unwrap();
    let node = Node::new();
    let mut app = session(
        &node,
        json!([work()]),
        json!({ "account": "Work" }),
        Some(json!({})),
    );
    app.wait_for("label:Account Usual").unwrap();
}

#[test]
fn a_person_with_one_account_sees_no_tag() {
    let node = Node::new();
    let mut app = session(
        &node,
        json!([{ "agent": "claude", "name": "Personal" }]),
        json!({}),
        Some(json!({})),
    );
    app.wait_for("text:Claude Code").unwrap();
    assert!(app.screen().id("label:Account Personal").is_err());
    node.never(&mut app, "accountState", |_| true);
    // The same window, once there is a second one.
    listed(
        &node,
        json!({}),
        json!([{ "agent": "claude", "name": "Personal" }, work()]),
    );
    read_again(&mut app);
    app.wait_for("label:Account Personal").unwrap();
}

#[test]
fn the_header_keeps_the_account_when_narrow() {
    let node = Node::new();
    launchers(&node);
    host(
        &node,
        json!([{ "name": "home", "open": true, "shown": true }]),
        json!([{ "name": "a session with quite a long name", "folder": "home", "dir": "C:/p/a/long/way/down/in/the/tree", "run": "claude", "account": "Work" }]),
        json!([work()]),
    );
    node.answer("tabs", json!({ "tabs": [{ "panes": ["a session with quite a long name"], "shown": true }], "dropped": [] }));
    let mut app = start_with(&node, |c| {
        c.viewport = nsh_core::Size::new(nsh_core::Points(640.0), nsh_core::Points(400.0));
    });
    app.wait_for("label:Account Work").unwrap();
    let tag = rect(&app, "label:Account Work");
    let word = rect(&app, "label:Account Work >> text:Work");
    assert!(
        word.w > 20.0 && word.x + word.w <= tag.x + tag.w,
        "{word:?} in {tag:?}"
    );
    assert!(
        tag.x + tag.w < rect(&app, "label:Start session").x,
        "left of the buttons: {tag:?}"
    );
}

/// Two long names are told apart by their ends.
#[test]
fn a_long_name_is_cut_in_the_middle() {
    let node = Node::new();
    let long = "Client Meridian Healthcare, 2026";
    let row = json!({ "agent": "claude", "name": long, "folder": "~/.claude-meridian" });
    let mut app = session(&node, json!([row]), json!({ "account": long }), None);
    let word = format!("label:Account {long} >> text:Client…hcare, 2026");
    app.wait_for(&word).unwrap();
    let (tag, word) = (
        rect(&app, &format!("label:Account {long}")),
        rect(&app, &word),
    );
    assert!(word.x + word.w <= tag.x + tag.w, "{word:?} in {tag:?}");
}

/// What its agent does not get of the person's environment is said once for an account.
#[test]
fn what_is_taken_away_is_said_once() {
    let node = Node::new();
    node.answer(
        "request:terminal.open",
        json!({ "terminal": "t-11", "without": ["ANTHROPIC_API_KEY"] }),
    );
    let mut app = session(&node, json!([work()]), json!({ "account": "Work" }), None);
    app.press("label:Start session").unwrap();
    let line = "text:/api runs on Work, without ANTHROPIC_API_KEY from your environment: that key would have paid instead/";
    app.wait_for(line).unwrap();
    app.press("label:Stop session").unwrap();
    app.wait_for("label:api is stopped").unwrap();
    // Another line takes its place in the footer.
    node.on("request:terminal.open", |_| {
        Err(refused("the disk is full", "Free some space"))
    });
    app.press("label:Start session").unwrap();
    app.wait_for_gone(line, GONE).unwrap();
    node.answer(
        "request:terminal.open",
        json!({ "terminal": "t-12", "without": ["ANTHROPIC_API_KEY"] }),
    );
    app.press("label:Start session").unwrap();
    app.wait_for_gone("label:api is stopped", GONE).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(app.screen().id(line).is_err(), "said once for Work");
}

/// GitHub Copilot's sign-in does not move with its folder: its dialog asks where the key comes from, in a window of any
/// width, and the line of an added one says it.
#[test]
fn an_agent_with_a_key_asks_where_it_comes_from() {
    const DIALOG: &str = "text:Add an account of GitHub Copilot";
    const KEY: &str = "label:Where its key comes from";
    for width in [1280.0, 700.0] {
        let node = Node::new();
        host(
            &node,
            json!([{ "name": "payments", "open": true, "shown": true }]),
            json!([]),
            json!([]),
        );
        node.answer("launchers", json!([
            { "ext": "copilot", "id": "copilot", "title": "GitHub Copilot", "command": "copilot", "args": [], "install": null, "glyph": "G", "account": { "usual": "~/.copilot", "key": { "variable": "COPILOT_GITHUB_TOKEN", "example": "gh auth token --user NAME" } }, "found": true },
        ]));
        // Nobody can ask it whether an added account is signed in.
        node.answer("accountState", json!({ "signedIn": null }));
        let mut app = start(&node);
        app.wait_for("text:No session open in this folder").unwrap();
        app.press("id:rail >> label:New session").unwrap();
        app.press("text:GitHub Copilot").unwrap();
        app.press("text:Add an account").unwrap();
        app.wait_for(DIALOG).unwrap();
        app.set_viewport(nsh_core::Size::new(
            nsh_core::Points(width),
            nsh_core::Points(800.0),
        ))
        .unwrap();
        app.wait_for(KEY).unwrap();
        let field = rect(&app, KEY);
        assert!(
            field.x >= 0.0 && field.x + field.w <= width,
            "{field:?} in {width}"
        );
        app.type_text("label:Account name", "Work").unwrap();
        // No sign-in follows: the button says what it does. Without a key's place nothing is asked of the host.
        app.press("text:Add account").unwrap();
        app.wait_for(
            "text:Type where its key comes from, like gh auth token --user NAME.",
        )
        .unwrap();
        node.never(&mut app, "accountAdd", |_| true);
        app.type_text(KEY, "gh auth token --user me-work").unwrap();
        app.press("text:Add account").unwrap();
        assert_eq!(
            node.wait_call(&mut app, "accountAdd", |_| true),
            json!({ "agent": "copilot", "name": "Work", "folder": "~/.copilot-work", "key": "gh auth token --user me-work" })
        );
        app.wait_for_gone(DIALOG, GONE).unwrap();
        app.wait_for("label:Account, Work").unwrap();
        app.wait_for("text:~/.copilot-work · key from gh").unwrap();
    }
}

/// The reason is the host's, and Start session asks for the key again.
#[test]
fn a_key_that_fails_is_said_in_the_pane() {
    let node = Node::new();
    let mut row = work();
    row["key"] = json!(["gh", "auth", "token"]);
    let mut app = session(&node, json!([row]), json!({ "account": "Work" }), None);
    let why = "Work's key could not be had: `gh` ended with an error: no oauth token found";
    node.on("request:terminal.open", move |_| {
        Err(no_account("account-key", why))
    });
    app.press("label:Start session").unwrap();
    app.wait_for("label:api is not started").unwrap();
    app.wait_for(&format!("text:{why}.")).unwrap();
    app.wait_for("text:/^Edit session$/").unwrap();
    app.wait_for("text:Open config-ade.toml").unwrap();
    node.answer("request:terminal.open", json!({ "terminal": "t-11" }));
    app.press("text:Start session").unwrap();
    app.wait_for_gone("label:api is not started", GONE).unwrap();
    assert!(
        node.calls("request:terminal.open")
            .iter()
            .all(|o| o["account"] == "Work"),
        "never on another one"
    );
}

/// The host's list with `api` (`row` put over it) and these accounts, for the next read.
fn listed(node: &Node, row: Value, accounts: Value) {
    let mut api = json!({ "id": "s-api00000", "name": "api", "folder": "payments", "dir": "C:/p/api", "run": "claude" });
    for (k, v) in row.as_object().unwrap() {
        api[k] = v.clone();
    }
    node.answer("sessions", json!({ "folders": [{ "name": "payments", "open": true, "shown": true }, { "name": "home", "open": true }], "sessions": [api], "shells": [], "shell": null, "home": "C:/Users/me", "found": [], "ownDefaults": { "accounts": accounts } }));
}
/// What the host says when the file changed.
fn read_again(app: &mut Headless) {
    app.send_host_event("extensions.changed", json!({}))
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
}

/// The folder remembers Work, and Work is gone or broken: said, and nothing is made or forgotten until the person picks.
#[test]
fn a_remembered_account_that_cannot_be_used_is_not_replaced() {
    let broken = json!({ "agent": "claude", "name": "Work", "folder": "work", "why": "it is no whole path" });
    for (rows, why) in [
        (
            json!([]),
            "text:✗ Claude Code has no account Work in config-ade.toml. Pick an account, or put that right.",
        ),
        (
            json!([broken]),
            "text:✗ The account Work of Claude Code does not hold: it is no whole path. Pick an account, or put that right.",
        ),
    ] {
        let node = Node::new();
        let mut app = dialog(&node, rows, json!({ "claude": "Work" }));
        app.wait_for(why).unwrap();
        app.wait_for("label:Account, none picked").unwrap();
        app.wait_for("label:Work, cannot be used").unwrap();
        // It is no box to press.
        let off = app.press("label:Work, cannot be used").unwrap_err();
        assert!(off.to_string().contains("is disabled"), "{off}");
        app.press("text:Create").unwrap();
        app.wait_for("text:/^Pick an account under Run/").unwrap();
        node.never(&mut app, "sessionSave", |_| true);
        node.never(&mut app, "folderSave", |_| true);
        app.press("label:Usual").unwrap();
        app.wait_for("label:Account, Usual").unwrap();
        app.press("text:Create").unwrap();
        let saved = node.wait_call(&mut app, "sessionSave", |_| true);
        assert!(saved["session"].get("account").is_none(), "{saved}");
        let kept = node.wait_call(&mut app, "folderSave", |_| true);
        assert_eq!(
            kept["account"],
            json!({ "claude": null }),
            "the person's pick is what is kept"
        );
    }
}

/// Its extension lost its accounts: the field says so, where one with none has no field.
#[test]
fn an_extension_that_lost_its_accounts_is_said() {
    let node = Node::new();
    launchers(&node);
    host(
        &node,
        json!([{ "name": "payments", "open": true, "shown": true, "account": { "codex": "Lab" } }]),
        json!([]),
        json!([{ "agent": "codex", "name": "Lab", "folder": "~/.codex-lab" }]),
    );
    let mut app = start(&node);
    app.wait_for("text:No session open in this folder").unwrap();
    app.press("id:rail >> label:New session").unwrap();
    app.press("text:Codex").unwrap();
    app.wait_for(
        "text:✗ Codex's extension does not know accounts. Pick an account, or put that right.",
    )
    .unwrap();
    app.press("text:Create").unwrap();
    app.wait_for("text:/^Pick an account under Run/").unwrap();
    node.never(&mut app, "sessionSave", |_| true);
}

/// The unnamed usual one reads as Usual: two boxes would.
#[test]
fn an_added_account_is_never_called_usual() {
    let node = Node::new();
    let mut app = dialog(&node, json!([]), json!({}));
    app.press("text:Add an account").unwrap();
    app.type_text("label:Account name", "usual").unwrap();
    app.press("text:Sign in").unwrap();
    app.wait_for("text:Usual is what the account you use now is called: type another name.")
        .unwrap();
    node.never(&mut app, "accountAdd", |_| true);
}

/// Work answers while Lab is picked: the prompt would go to Lab, so Lab is asked too.
#[test]
fn an_account_picked_while_checking_is_checked() {
    let node = Node::new();
    let lab = json!({ "agent": "claude", "name": "Lab", "folder": "~/.claude-lab" });
    let mut app = dialog(&node, json!([work(), lab]), json!({ "claude": "Work" }));
    app.type_text(
        "text:/optional: what the agent should do/",
        "Fix the refund",
    )
    .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let held: Arc<Mutex<Vec<nsh_engine::HostCall>>> = Arc::default();
    let keep = held.clone();
    node.channel.handle("orrery.accountState", move |call| {
        keep.lock().unwrap().push(call)
    });
    app.press("text:Create").unwrap();
    app.wait_for("text:Checking…").unwrap();
    app.press("label:Lab").unwrap();
    // Every question is answered by its own account, those that come meanwhile too.
    for _ in 0..20 {
        for call in held.lock().unwrap().drain(..) {
            let signed = call.data()["name"] == "Work";
            call.resolve(json!({ "signedIn": signed }));
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    app.wait_for("text:Lab is not signed in yet. Create the session without a prompt, sign in, then send it.").unwrap();
    app.wait_for("text:Fix the refund").unwrap();
    node.never(&mut app, "sessionSave", |_| true);
}

/// Start is in the pane whatever the reason, and the reason goes when what it names changed.
#[test]
fn a_reason_put_right_goes_and_start_stands_there() {
    let node = Node::new();
    let mut app = session(&node, json!([]), json!({ "account": "Work" }), None);
    node.on("request:terminal.open", |_| {
        Err(no_account(
            "account-unknown",
            "No account Work of Claude Code in your file",
        ))
    });
    app.press("label:Start session").unwrap();
    app.wait_for("label:api is not started").unwrap();
    app.wait_for("text:No account Work of Claude Code in your file.")
        .unwrap();
    app.wait_for("text:Start session").unwrap();
    // Read again with nothing changed: the reason stays.
    read_again(&mut app);
    app.wait_for("label:api is not started").unwrap();
    listed(&node, json!({ "account": "Work" }), json!([work()]));
    read_again(&mut app);
    app.wait_for("label:api is stopped").unwrap();
    node.answer("request:terminal.open", json!({ "terminal": "t-11" }));
    app.press("text:Start session").unwrap();
    app.wait_for_gone("label:api is stopped", GONE).unwrap();
}

/// Written by hand: a shell in its place would look like the agent's account.
#[test]
fn an_account_with_no_agent_does_not_start_a_shell() {
    let node = Node::new();
    let mut app = session(
        &node,
        json!([work()]),
        json!({ "run": null, "account": "Work" }),
        None,
    );
    app.press("label:Start session").unwrap();
    app.wait_for("text:api names the account Work and no agent to use it.")
        .unwrap();
    app.wait_for("text:Open config-ade.toml").unwrap();
    node.never(&mut app, "request:terminal.open", |_| true);
}

/// A service older than the app would start it on the usual account.
#[test]
fn an_older_service_is_restarted_first() {
    let node = Node::new();
    // As the host says it of a service of another build, which waits for the person here (`[updates] service = "ask"`).
    node.answer("boot", json!({ "phase": "ready", "older": true, "seq": 1 }));
    node.answer(
        "update:state",
        json!({ "state": "none", "current": "0.30.0", "service": "ask" }),
    );
    node.channel
        .handle("orrery.heal", |call| call.resolve(Value::Null));
    let replaced = Arc::new(Mutex::new(false));
    let asked = replaced.clone();
    node.channel.handle("orrery.bootReplace", move |call| {
        *asked.lock().unwrap() = true;
        call.resolve(Value::Null);
    });
    let mut app = session(&node, json!([work()]), json!({ "account": "Work" }), None);
    // The boot screen fades over the shell first, and takes the presses meanwhile.
    app.wait_for_gone("text:/^Orrery$/", Duration::from_secs(3))
        .unwrap();
    node.on("request:terminal.open", |_| {
        Err(json!({ "code": "account-service", "refused": { "why": "This computer's Orrery service is older than the app and would use your usual account", "fix": "Restart the service, then start api again" } }).to_string())
    });
    app.press("label:Start session").unwrap();
    app.wait_for("text:This computer's Orrery service is older than the app and would use your usual account. Restart the service, then start api again").unwrap();
    assert!(!*replaced.lock().unwrap(), "nothing restarts unasked");
    app.press("text:Restart service").unwrap();
    for _ in 0..100 {
        if *replaced.lock().unwrap() {
            break;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    assert!(*replaced.lock().unwrap(), "the press asked for no restart");
    node.channel
        .send("boot", json!({ "phase": "ready", "seq": 2 }))
        .unwrap();
    app.wait_for("label:api is stopped").unwrap();
}

/// The caller's own account is gone: nothing starts on the usual one in its place.
#[test]
fn an_agent_whose_account_is_gone_makes_no_session_on_another() {
    let node = Node::new();
    let mut app = session(
        &node,
        json!([]),
        json!({ "account": "Work" }),
        Some(json!({ "account": "Work" })),
    );
    let said: Arc<Mutex<Vec<Value>>> = Arc::default();
    let heard = said.clone();
    node.channel.handle("orrery.sessionActions", move |call| {
        heard.lock().unwrap().push(call.data().clone());
        call.resolve(json!({ "ok": true }));
    });
    app.send_host_event("session.act", json!({ "id": 1, "what": "create", "input": { "agent": "claude", "name": "tests" }, "caller": { "kind": "agent", "session": "t-01" } })).unwrap();
    node.never(&mut app, "sessionSave", |_| true);
    let said = said.lock().unwrap();
    assert_eq!(
        said.iter().find(|v| v["id"] == 1).unwrap()["refused"],
        json!({ "why": "your own session is on Work, which cannot be used. Claude Code has no account Work in config-ade.toml", "fix": "ask the person to put it right, or pass account, one of: Usual" })
    );
}

#[test]
fn a_missing_folder_offers_make_it() {
    let node = Node::new();
    let mut app = session(&node, json!([work()]), json!({ "account": "Work" }), None);
    node.on("request:terminal.open", |_| {
        Err(no_account(
            "account-folder",
            "Work's folder ~/.claude-work is not there",
        ))
    });
    app.press("label:Start session").unwrap();
    app.wait_for("label:api is not started").unwrap();
    app.wait_for("text:Work's folder ~/.claude-work is not there.")
        .unwrap();
    app.wait_for("text:/^Edit session$/").unwrap();
    node.answer("request:terminal.open", json!({ "terminal": "t-11" }));
    app.press("text:Make it").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "accountAdd", |_| true),
        json!({ "agent": "claude", "name": "Work", "folder": "~/.claude-work" })
    );
    app.wait_for_gone("label:api is not started", GONE).unwrap();
    assert!(
        node.calls("request:terminal.open")
            .iter()
            .all(|o| o["account"] == "Work"),
        "never on another one"
    );
}

/// Refused before the node is asked: another machine, an extension with no accounts, a repository's row.
#[test]
fn an_account_that_cannot_be_opens_nothing() {
    for (row, why, offer) in [
        (
            json!({ "account": "Work", "machine": "devbox" }),
            "text:Accounts are for this computer.",
            "text:/^Edit session$/",
        ),
        (
            json!({ "account": "Work", "run": "codex" }),
            "text:Codex's extension does not know accounts.",
            "text:Add-ons",
        ),
    ] {
        let node = Node::new();
        let mut app = session(&node, json!([work()]), row, None);
        app.press("label:Start session").unwrap();
        app.wait_for(why).unwrap();
        app.wait_for(offer).unwrap();
        node.never(&mut app, "request:terminal.open", |_| true);
        node.never(&mut app, "machineRequest", |d| {
            d["request"]["t"] == "terminal.open"
        });
    }
    let node = Node::new();
    let mut app = session(
        &node,
        json!([work()]),
        json!({ "account": "Work", "workspace": true }),
        None,
    );
    let all = node.calls("sessions").len();
    assert!(all > 0);
    node.on("sessions", |_| {
        Ok(json!({ "folders": [{ "name": "payments", "open": true, "shown": true }], "sessions": [{ "name": "api", "folder": "payments", "run": "claude", "workspace": true }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [], "odd": { "sessions": { "api": ["account"] } } }))
    });
    app.send_host_event("extensions.changed", json!({}))
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.press("label:Start session").unwrap();
    app.wait_for("text:The repository's file names an account. Only your own file does.")
        .unwrap();
    app.wait_for("text:Open the file").unwrap();
    node.never(&mut app, "request:terminal.open", |_| true);
}

#[test]
fn undo_of_a_deleted_folder_brings_its_accounts_back() {
    let node = Node::new();
    launchers(&node);
    host(
        &node,
        json!([{ "name": "home", "open": true, "shown": true }, { "name": "payments", "open": true, "account": { "claude": "Work" } }]),
        json!([]),
        json!([work()]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:payments").unwrap();
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Delete folder").unwrap();
    app.wait_for_gone("id:rail >> text:payments", GONE).unwrap();
    app.press("text:Undo").unwrap();
    let back = node.wait_call(&mut app, "folderSave", |_| true);
    assert_eq!(
        (&back["name"], &back["account"]),
        (&json!("payments"), &json!({ "claude": "Work" }))
    );
}

#[test]
fn settings_lists_the_accounts_and_removes_one() {
    let node = Node::new();
    let wrong = json!({ "agent": "claude", "name": "Client", "folder": "~/.claude-work", "why": "~/.claude-work is the folder of Work." });
    let mut app = session(
        &node,
        json!([work(), wrong]),
        json!({ "account": "Work" }),
        None,
    );
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^New session$/ >> nth=0").unwrap();
    app.wait_for("text:1 session").unwrap();
    app.wait_for("text:✗ ~/.claude-work is the folder of Work.")
        .unwrap();
    app.press("text:/^Remove$/").unwrap();
    app.wait_for("text:1 session is on Work. It will not start until you pick another account for it. Its folder and its sign-in stay on your disk.").unwrap();
    node.never(&mut app, "accountRemove", |_| true);
    settled(&mut app);
    // The dialog's, drawn after the row's.
    app.press("text:/^Remove$/ >> nth=1").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "accountRemove", |_| true),
        json!({ "agent": "claude", "name": "Work" })
    );
    app.press("text:Undo").unwrap();
    // As it was, with no question to the agent.
    assert_eq!(
        node.wait_call(&mut app, "accountAdd", |_| true),
        json!({ "agent": "claude", "name": "Work", "folder": "~/.claude-work", "back": true })
    );
}

#[test]
fn undo_of_a_removed_account_gives_its_key_back() {
    let node = Node::new();
    let mut row = work();
    row["key"] = json!(["gh", "auth", "token"]);
    let mut app = session(&node, json!([row]), json!({}), None);
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^New session$/ >> nth=0").unwrap();
    app.wait_for("text:Claude Code · ~/.claude-work · key from gh")
        .unwrap();
    app.press("text:/^Remove$/").unwrap();
    node.wait_call(&mut app, "accountRemove", |_| true);
    app.press("text:Undo").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "accountAdd", |_| true),
        json!({ "agent": "claude", "name": "Work", "folder": "~/.claude-work", "key": ["gh", "auth", "token"], "back": true })
    );
}

/// Opened from a session on an added account, Orrery cannot know the folder the person had set: both rows of the usual one say so.
#[test]
fn a_usual_folder_that_may_be_another_one_is_said() {
    let node = Node::new();
    let said = "text:This is ~/.claude. Orrery was opened from a session on another account and cannot see a CLAUDE_CONFIG_DIR of your own: if you set one, open Orrery from outside its sessions.";
    let unsure = |node: &Node| {
        node.answer("launchers", json!([
            { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "resume": ["--resume", "{session}"], "continue": ["--continue"], "glyph": "C", "account": { "usual": "~/.claude", "unsure": "CLAUDE_CONFIG_DIR" }, "found": true },
        ]));
    };
    let named = json!({ "agent": "claude", "name": "Personal", "usual": true });
    host(
        &node,
        json!([{ "name": "payments", "open": true, "shown": true }]),
        json!([]),
        json!([work(), named]),
    );
    unsure(&node);
    let mut app = start(&node);
    app.wait_for("text:No session open in this folder").unwrap();
    app.press("id:rail >> label:New session").unwrap();
    app.press("text:Claude Code").unwrap();
    app.wait_for(said).unwrap();
    app.press("label:Work").unwrap();
    app.wait_for_gone(said, GONE).unwrap();
    app.press("text:Cancel").unwrap();
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^New session$/ >> nth=0").unwrap();
    app.wait_for(said).unwrap();
}

/// A caller names an account of the person's: another than the one it would get is asked first, and a wrong name is
/// refused with the names there are. Left out, it is the caller's own.
#[test]
fn an_agents_session_says_its_account() {
    let node = Node::new();
    let mut app = session(&node, json!([work()]), json!({}), Some(json!({})));
    let said: Arc<Mutex<Vec<Value>>> = Arc::default();
    let heard = said.clone();
    node.channel.handle("orrery.sessionActions", move |call| {
        heard.lock().unwrap().push(call.data().clone());
        call.resolve(json!({ "ok": true }));
    });
    let ask = |app: &mut Headless, id: u64, input: Value| {
        app.send_host_event("session.act", json!({ "id": id, "what": "create", "input": input, "caller": { "kind": "agent", "session": "t-01" } })).unwrap();
    };
    let answer = |app: &mut Headless, id: u64| {
        for _ in 0..100 {
            if let Some(v) = said.lock().unwrap().iter().find(|v| v["id"] == id) {
                return v.clone();
            }
            app.wait(Duration::from_millis(50)).unwrap();
        }
        panic!("no answer to {id}");
    };
    ask(
        &mut app,
        1,
        json!({ "agent": "claude", "name": "tests", "account": "Client" }),
    );
    let no = answer(&mut app, 1);
    assert_eq!(
        no["refused"]["fix"],
        "pass one of: Usual, Work; or leave account out"
    );

    ask(
        &mut app,
        2,
        json!({ "agent": "claude", "name": "tests", "account": "Work" }),
    );
    app.wait_for("text:Let Session “api” create another session?")
        .unwrap();
    app.wait_for("text:/It would be on Usual. This asks for Work, which is what pays then./")
        .unwrap();
    node.never(&mut app, "sessionSave", |_| true);
    settled(&mut app);
    app.press("text:Create").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "sessionSave", |_| true)["session"]["account"],
        "Work"
    );
    app.wait_for("text:Session “api” created “tests” · Claude Code · Work")
        .unwrap();
    assert_eq!(answer(&mut app, 2)["ok"], true);

    ask(&mut app, 3, json!({ "agent": "claude", "name": "more" }));
    assert_eq!(answer(&mut app, 3)["ok"], true);
    let more = node.wait_call(&mut app, "sessionSave", |d| d["session"]["name"] == "more");
    assert!(
        more["session"].get("account").is_none(),
        "the caller's own is the usual one: {more}"
    );
}
