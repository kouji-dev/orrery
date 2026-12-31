//! Board `#feedback-asks`: the pane button's state a view sets (`desk.self.status`, 04) on the pane's view button and
//! the strip's view tab, with its 300 ms ring and its 30 s "no answer"; and a view's notice with one action (03) on
//! the footer's Undo line, pressed back to the host by id. Against the fake node, on a manual clock.

use crate::common;

use std::time::Duration;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};

const CHANGES: &str = "changes:panel";
const NOTES: &str = "notes:pad";

/// `api` in a repository, shown and running; views: Changes (a repository's, its button in the pane header) and
/// Notes (a tab view, with its own icon).
fn opened(manual: bool) -> (Node, Headless) {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": [{ "name": "api", "dir": "C:/p/pay" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.channel.handle("orrery.tabs", |call| {
        call.resolve(json!({ "tabs": [{ "panes": ["api"], "shown": true }], "dropped": [] }))
    });
    node.channel
        .handle("orrery.tabsSave", |call| call.resolve(json!({})));
    node.on("git", |d: &Value| Ok(json!({ "code": 0, "out": format!("{}\nmain\n", d["folder"].as_str().unwrap_or_default()), "err": "" })));
    let mut changes = view(CHANGES, "Changes", "pane.right");
    changes["shows"] = json!("repository");
    let mut notes = view(NOTES, "Notes", "tab");
    notes["icon"] = json!("check-circle");
    node.answer("views", json!([changes, notes]));
    node.terminals(json!([{ "terminal": "t-01", "name": "api", "command": "pwsh", "cwd": "C:/p/pay", "state": "running" }]));
    let mut app = start_with(&node, |config| {
        config.environment.os = nsh_core::platform::Os::Windows;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;
        if manual {
            config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::now());
        }
    });
    if manual {
        app.run_for(Duration::from_secs(1)).unwrap();
    }
    app.wait_for("label:Pane api").unwrap();
    app.wait_for("label:Changes").unwrap();
    (node, app)
}

fn status(app: &mut Headless, key: &str, s: Value) {
    app.send_host_event(
        "view.status",
        json!({ "key": key, "ext": key.split(':').next().unwrap(), "status": s }),
    )
    .unwrap();
}

const BUTTON: &str = "label:Changes";

#[test]
fn a_views_button_shows_its_count_none_at_0_and_99_plus_past_99() {
    let (_node, mut app) = opened(false);
    status(&mut app, CHANGES, json!({ "count": 3 }));
    app.wait_for(&format!("{BUTTON} >> label:3")).unwrap();
    status(&mut app, CHANGES, json!({ "count": 0 }));
    app.wait_for_gone(&format!("{BUTTON} >> label:3"), Duration::from_secs(2))
        .unwrap();
    status(&mut app, CHANGES, json!({ "count": 150 }));
    app.wait_for(&format!("{BUTTON} >> label:99+")).unwrap();
    // The host forgot it (null, or its view closed): nothing.
    status(&mut app, CHANGES, Value::Null);
    app.wait_for_gone(&format!("{BUTTON} >> label:99+"), Duration::from_secs(2))
        .unwrap();
}

#[test]
fn loading_rings_only_after_300_ms_keeps_the_count_and_reads_no_answer_after_30_s() {
    let (_node, mut app) = opened(true);
    status(&mut app, CHANGES, json!({ "count": 3 }));
    app.run_for(Duration::from_millis(50)).unwrap();
    assert!(app.screen().id(&format!("{BUTTON} >> label:3")).is_ok());
    status(&mut app, CHANGES, json!({ "loading": true }));
    app.run_for(Duration::from_millis(200)).unwrap();
    assert!(
        app.screen()
            .id(&format!("{BUTTON} >> label:Loading"))
            .is_err(),
        "a fast read never flickers"
    );
    assert!(
        app.screen().id(&format!("{BUTTON} >> label:3")).is_ok(),
        "the count stays under 300 ms"
    );
    app.run_for(Duration::from_millis(200)).unwrap();
    assert!(
        app.screen()
            .id(&format!("{BUTTON} >> label:Loading"))
            .is_ok(),
        "the ring after 300 ms"
    );
    // The next count ends it.
    status(&mut app, CHANGES, json!({ "count": 5 }));
    app.run_for(Duration::from_millis(50)).unwrap();
    assert!(app.screen().id(&format!("{BUTTON} >> label:5")).is_ok());
    // Left loading, it never spins forever.
    status(&mut app, CHANGES, json!({ "loading": true }));
    app.run_for(Duration::from_secs(31)).unwrap();
    assert!(
        app.screen()
            .id(&format!("{BUTTON} >> label:Failed: no answer"))
            .is_ok(),
        "30 s: failed, no answer"
    );
}

#[test]
fn a_failed_read_keeps_its_count_in_the_error_colour_and_says_why() {
    let (_node, mut app) = opened(false);
    status(&mut app, CHANGES, json!({ "count": 5 }));
    status(
        &mut app,
        CHANGES,
        json!({ "failed": "git is not installed" }),
    );
    app.wait_for(&format!("{BUTTON} >> label:Failed: git is not installed"))
        .unwrap();
    assert!(
        app.screen().shows("5"),
        "the count is kept: {:?}",
        app.screen().texts()
    );
}

#[test]
fn a_view_tab_shows_its_state_in_the_strip_only_while_another_tab_is_shown() {
    let (_node, mut app) = opened(false);
    app.press("label:Pane actions").unwrap();
    app.hover("id:menu >> label:Open view").unwrap();
    app.wait_for("id:submenu >> label:Notes").unwrap();
    app.press("id:submenu >> label:Notes").unwrap();
    app.wait_for("label:Tab Notes · api").unwrap();
    status(&mut app, NOTES, json!({ "count": 4 }));
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(
        app.screen().id("label:Tab Notes · api >> label:4").is_err(),
        "hidden while its tab is shown"
    );
    app.press("label:Tab api").unwrap();
    app.wait_for("label:Tab Notes · api >> label:4").unwrap();
}

#[test]
fn a_notice_with_an_action_takes_the_undo_line_and_a_press_goes_back_by_its_id() {
    let (node, mut app) = opened(true);
    let ask = json!({ "op": "notify", "text": "Deleted note Release checklist", "action": { "label": "Restore", "id": "n-0123" } });
    app.send_host_event(
        "view.ask",
        json!({ "key": NOTES, "ext": "notes", "ask": ask }),
    )
    .unwrap();
    app.run_for(Duration::from_millis(100)).unwrap();
    // Named by its extension: never passes for the app's own line.
    assert!(app.shows("notes: Deleted note Release checklist"));
    app.press("label:Restore").unwrap();
    node.wait_call(&mut app, "noticeAction", |d| d["id"] == "n-0123");
    app.run_for(Duration::from_millis(100)).unwrap();
    assert!(
        app.screen().id("label:Restore").is_err(),
        "pressed, it goes at once"
    );

    // Not pressed: gone after the Undo's 8 s.
    let ask =
        json!({ "op": "notify", "text": "Moved", "action": { "label": "Open", "id": "n-4567" } });
    app.send_host_event(
        "view.ask",
        json!({ "key": NOTES, "ext": "notes", "ask": ask }),
    )
    .unwrap();
    app.run_for(Duration::from_millis(100)).unwrap();
    assert!(app.screen().id("label:Open").is_ok());
    app.run_for(Duration::from_secs(9)).unwrap();
    assert!(
        app.screen().id("label:Open").is_err(),
        "the action goes after 8 s"
    );

    // No action: the plain line, no button.
    app.send_host_event(
        "view.ask",
        json!({ "key": NOTES, "ext": "notes", "ask": { "op": "notify", "text": "Saved" } }),
    )
    .unwrap();
    app.run_for(Duration::from_millis(100)).unwrap();
    assert!(app.shows("notes: Saved"));
    assert!(app.screen().id("label:Undo").is_err());
}
