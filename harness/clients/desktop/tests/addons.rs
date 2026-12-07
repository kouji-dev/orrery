//! Add-ons' Kind and Sort picks, the Loaded switch and a linked folder's newer build, over the list as
//! `orrery ext browse --json` gives it (`orrery-registry/src/browse.rs` `Row`).

mod common;

use std::time::Duration;

use common::*;
use serde_json::json;

/// Anthropic installed and loaded, Ollama installed and turned off, Jira and Zed Notes listed only; Backlog a linked
/// folder whose newer build has the same version.
fn addons(node: &Node) -> nsh_testing::Headless {
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    node.answer(
        "browse",
        json!([
            { "id": "anthropic", "name": "Anthropic", "description": "Claude models through the Messages API.", "version": "0.3.0", "kinds": ["provider"], "groups": ["agent"], "author": "kouji-dev", "installed": true, "loaded": true, "updated": "2026-09-01" },
            { "id": "ollama", "name": "Ollama", "description": "Local models served by Ollama.", "version": "0.3.0", "kinds": ["provider"], "groups": ["agent"], "installed": true, "loaded": false, "updated": "2026-08-01" },
            { "id": "jira", "name": "Jira", "description": "Jira issues as tools.", "version": "0.4.2", "kinds": ["tools"], "groups": ["agent"], "installed": false, "updated": "2026-11-20" },
            { "id": "zed-notes", "name": "Zed Notes", "description": "Notes beside your agents.", "version": "1.0.0", "kinds": ["ui"], "groups": ["workspace"], "installed": false, "updated": "2026-11-30" },
            { "id": "backlog", "name": "Backlog", "description": "Tickets for each project.", "version": "0.1.0", "update": "0.1.0", "kinds": ["ui"], "groups": ["workspace"], "installed": true, "loaded": true },
        ]),
    );
    let mut app = start(node);
    app.wait_for("id:rail >> label:New session").unwrap();
    app.press(&bar_icon(&app, ADDONS)).unwrap();
    app.wait_for("text:Jira").unwrap();
    app
}

#[test]
fn the_kind_pick_keeps_the_rows_of_that_kind() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("text:Anthropic").unwrap();
    app.press("text:All kinds").unwrap();
    app.press("text:tools").unwrap();
    app.wait_for_gone("text:Anthropic", GONE).unwrap();
    app.wait_for("text:Jira").unwrap();

    // The loaded state is said in words; a linked folder's newer build does not say "to" its own version.
    app.press("text:tools").unwrap();
    app.press("text:All kinds").unwrap();
    app.wait_for("text:Unloaded").unwrap();
    app.wait_for("text:Loaded").unwrap();
    app.wait_for("text:↑ Update (newer build)").unwrap();
}

#[test]
fn the_roles_say_what_fills_them_and_a_missing_one_lists_its_candidates() {
    let node = Node::new();
    let mut app = addons(&node);
    // Anthropic fills provider; Ollama is turned off and does not count; this app is the client.
    app.wait_for("text:provider").unwrap();
    app.wait_for("text:anthropic").unwrap();
    app.wait_for("text:this app").unwrap();
    // No session store is installed: missing, with the command.
    app.wait_for("text:session store").unwrap();
    app.wait_for("text:orrery install <session-store>").unwrap();
    app.press("text:missing").unwrap();
    // The list keeps that kind: nothing of it here, and the way back.
    app.wait_for_gone("text:Jira", GONE).unwrap();
    app.wait_for("text:Pick All kinds or All tags.").unwrap();
}

/// A row's Loaded switch: its track, at the start of the view labelled `Load <title>` (a press goes up to the switch).
fn switch(app: &nsh_testing::Headless, title: &str) -> String {
    let r = rect(app, &format!("label:Load {title}"));
    at(app, r.x + 17.0, r.y + r.h / 2.0)
}

#[test]
fn the_switch_turns_one_off_and_says_when_it_applies() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("label:Load Backlog").unwrap();
    app.press(&switch(&app, "Backlog")).unwrap();
    let sent = node.wait_call(&mut app, "extEnabled", |d| d["id"] == "backlog");
    assert_eq!(sent["enabled"], false);
    // Said once under the list, and the list read again.
    app.wait_for("text:/^Saved in your config\\.toml\\. Orrery agents drop/").unwrap();
    node.wait_call(&mut app, "browse", |_| node.calls("browse").len() > 1);
}

#[test]
fn the_switch_turns_one_on_again() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("label:Load Ollama").unwrap();
    app.press(&switch(&app, "Ollama")).unwrap();
    let sent = node.wait_call(&mut app, "extEnabled", |d| d["id"] == "ollama");
    assert_eq!(sent["enabled"], true);
}

#[test]
fn the_last_provider_asks_first_and_cancel_sends_nothing() {
    let node = Node::new();
    let mut app = addons(&node);
    // Anthropic is the only provider loaded (Ollama is off).
    app.wait_for("label:Load Anthropic").unwrap();
    app.press(&switch(&app, "Anthropic")).unwrap();
    app.wait_for("text:Turn off Anthropic?").unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Turn off Anthropic?", GONE).unwrap();
    node.never(&mut app, "extEnabled", |_| true);

    // Asked again and answered: it is sent.
    app.press(&switch(&app, "Anthropic")).unwrap();
    app.press("text:Turn off").unwrap();
    let sent = node.wait_call(&mut app, "extEnabled", |d| d["id"] == "anthropic");
    assert_eq!(sent["enabled"], false);
}

#[test]
fn a_refusal_shows_its_fix() {
    let node = Node::new();
    node.on("extEnabled", |_| Err(refused("No extension `backlog` is installed", "Press Refresh, or install it first")));
    let mut app = addons(&node);
    app.wait_for("label:Load Backlog").unwrap();
    app.press(&switch(&app, "Backlog")).unwrap();
    app.wait_for("text:/No extension `backlog` is installed\\. Press Refresh, or install it first/").unwrap();
    // Nothing changed: no note that a change applies.
    assert!(app.wait_for_gone("text:/^Saved in your config/", GONE).is_ok());
}

#[test]
fn the_sort_pick_puts_the_recently_updated_first() {
    let node = Node::new();
    let mut app = addons(&node);
    // Installed first: Anthropic (installed) above Jira, in the Orrery agent group.
    app.wait_for("text:Anthropic").unwrap();
    assert!(rect(&app, "text:Anthropic").y < rect(&app, "text:Jira").y);

    app.press("text:Installed first").unwrap();
    app.press("text:Recently updated").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(rect(&app, "text:Jira").y < rect(&app, "text:Anthropic").y, "Jira was updated last: it comes first");
}

#[test]
fn esc_a_terminal_kept_closes_the_question_and_leaves_add_ons_open() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("label:Load Anthropic").unwrap();
    app.press(&switch(&app, "Anthropic")).unwrap();
    app.wait_for("text:Turn off Anthropic?").unwrap();
    // The agent's terminal kept the keys behind the screen: its Esc reaches the shell, not the program.
    app.type_text("label:claude · shop", "\u{1b}").unwrap();
    app.wait_for_gone("text:Turn off Anthropic?", GONE).unwrap();
    app.wait_for("text:Jira").unwrap();
    node.never(&mut app, "extEnabled", |_| true);
    node.never(&mut app, "input", |_| true);
}
