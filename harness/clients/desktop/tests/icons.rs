//! The agents' real marks and Orrery's Monogram (the kit's `AgentIcon` with a `brand`, and `Logo`): a session
//! running Claude Code shows its mark, not its text glyph, in its tab of the strip, the pane's switcher and the New session card;
//! a launcher with no known mark keeps its glyph; the top bar has the Logo. Against the fake node.

use crate::common;

use common::*;
use serde_json::{Value, json};

/// Claude Code with its real glyph (`✻`), and a launcher no mark is known for.
fn launchers(node: &Node) {
    node.answer(
        "launchers",
        json!([
            { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "glyph": "✻", "color": "#d97757", "found": true },
            { "ext": "mytool", "id": "mytool", "title": "My Tool", "command": "mytool", "args": [], "install": null, "glyph": "Ⓜ", "found": true },
        ]),
    );
}

fn term(id: &str, name: &str, command: &str) -> Value {
    json!({ "terminal": id, "name": name, "command": command, "cwd": "C:/p/pay", "state": "running" })
}

/// Two sessions, one running Claude Code and one running My Tool, each with its terminal.
fn open() -> (Node, nsh_testing::Headless) {
    let node = Node::new();
    launchers(&node);
    let list = json!([
        { "name": "stripe-retry", "folder": "home", "dir": "C:/p/pay", "run": "claude" },
        { "name": "helper", "folder": "home", "dir": "C:/p/pay", "run": "mytool" },
    ]);
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.terminals(json!([
        term("t-01", "stripe-retry", "claude"),
        term("t-02", "helper", "mytool")
    ]));
    let app = start(&node);
    (node, app)
}

#[test]
fn claude_code_shows_its_mark_in_its_tab_and_the_pane_switcher_not_its_glyph() {
    let (_node, mut app) = open();
    app.wait_for("label:Pane stripe-retry").unwrap();
    // The pane's switcher draws the mark, named for a screen reader.
    app.wait_for("label:Pane stripe-retry >> label:Claude Code")
        .unwrap();
    // Its tab in the strip under the top bar draws it too (the sidebar lists folders only, no marks).
    app.wait_for("id:tabstrip >> label:Claude Code").unwrap();
    assert_eq!(
        app.screen()
            .count("id:tabstrip >> label:Claude Code")
            .unwrap(),
        1,
        "the strip tab draws the mark"
    );
    assert!(
        !app.screen().shows("✻"),
        "Claude Code's text glyph is drawn: {:?}",
        app.screen().texts()
    );
}

#[test]
fn a_launcher_with_no_known_mark_keeps_its_glyph() {
    let (_node, mut app) = open();
    app.wait_for("label:Pane stripe-retry").unwrap();
    // helper has no tab yet (one running terminal is shown at start): open it from the strip's list, its tab draws the glyph.
    app.press("id:strip-more").unwrap();
    app.press("id:menu >> label:helper · running").unwrap();
    app.wait_for("text:Ⓜ").unwrap();
}

#[test]
fn the_new_session_card_shows_the_mark() {
    let (_node, mut app) = open();
    app.wait_for("label:Pane stripe-retry").unwrap();
    let before = app.screen().count("label:Claude Code").unwrap();
    app.press("id:rail >> label:New session").unwrap();
    app.wait_for("text:RUN").unwrap();
    // The card (named for its title) and the mark in it.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.screen().count("label:Claude Code").unwrap() < before + 2 {
        assert!(
            std::time::Instant::now() < end,
            "the Run card has no mark: {:?}",
            app.screen().texts()
        );
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
    assert!(
        !app.screen().shows("✻"),
        "Claude Code's text glyph is drawn in the dialog"
    );
    // My Tool's card keeps its glyph.
    assert!(
        app.screen().count("text:Ⓜ").unwrap() >= 1,
        "My Tool's card lost its glyph"
    );
}

#[test]
fn the_top_bar_draws_the_logo() {
    let (_node, mut app) = open();
    // The wordmark: the mark stands in for the O, then "rrery".
    app.wait_for("label:Orrery").unwrap();
    app.wait_for("text:rrery").unwrap();
}
