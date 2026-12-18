//! What's new (`ui/screens/changelog.tsx`), drawn as the old ADE's What's new modal: "What's new in Orrery" over its
//! sub (Release notes / Update available / Updated), the version line, one section a release with its commits
//! features first behind their type chip, and View full changelog + Continue. Opened by hand it shows the releases
//! newer than this one (else the newest), after an update those crossed; an update out adds Install and restart.

mod common;

use common::*;
use serde_json::json;

/// The shell is up; with no session open the first run offers New session, which these tests close.
fn ready(app: &mut nsh_testing::Headless) {
    app.wait_for("text:Commands").unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    if app.shows("Create") {
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:Create", GONE).unwrap();
    }
}

fn shell(node: &Node) -> nsh_testing::Headless {
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let mut app = start(node);
    ready(&mut app);
    app
}

fn changelog_calls(node: &Node) -> usize {
    node.calls("update")
        .iter()
        .filter(|d| d["op"] == "changelog")
        .count()
}

fn colour(app: &nsh_testing::Headless, selector: &str) -> String {
    format!(
        "{:?}",
        app.screen()
            .span_style(selector)
            .unwrap_or_else(|e| panic!("{selector}: {e}"))
            .color
    )
}

/// 0.30.5 is out; this is 0.30.3.
fn update_available(node: &Node) {
    node.answer("update:state", json!({ "state": "available", "version": "0.30.5", "current": CURRENT, "notes": "Faster start." }));
    node.answer(
        "update:changelog",
        json!({ "current": CURRENT, "releases": [
            release("v0.30.5", "2026-12-09", "Split panes.", &[("feat", "Split a pane in two")]),
            release("v0.30.4", "2026-12-08", "Steadier.", &[("fix", "The rail keeps its width")]),
            release("v0.30.3", "2026-12-07", "Copy and paste.", &[("fix", "Right click pastes")]),
        ] }),
    );
}

#[test]
fn opened_by_hand_while_up_to_date_shows_the_newest_release_features_first() {
    let node = Node::new();
    let mut cl = changelog();
    cl["releases"][0]["commits"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "perf", "scope": "term", "msg": "Scrolls faster" }));
    node.answer("update:changelog", cl);
    let mut app = shell(&node);
    app.press("label:What's new").unwrap();
    for t in [
        "text:What's new in Orrery",
        "text:Release notes",
        "text:from v0.30.3 · 2026-12-07",
        "text:Copy and paste in terminals.",
        "text:FEAT",
        "text:FIX",
        "text:PERF",
        "text:term:",
        "text:View full changelog ↗",
    ] {
        app.wait_for(t).unwrap();
    }
    assert!(
        !app.shows("text:/^v0.30.2$/"),
        "up to date: the newest release first; the older ones load on demand"
    );
    // Features first, whatever order the feed gives.
    assert!(rect(&app, "text:OSC 52 copies").y < rect(&app, "text:Right click pastes").y);
    assert!(rect(&app, "text:Right click pastes").y < rect(&app, "text:Scrolls faster").y);
    // The old badge tones: feat the change colour, fix the add colour, perf the live one; the scope in the accent ink.
    assert_ne!(colour(&app, "text:FEAT"), colour(&app, "text:FIX"));
    assert_ne!(colour(&app, "text:FIX"), colour(&app, "text:PERF"));
    assert_ne!(
        colour(&app, "text:term:"),
        colour(&app, "text:Scrolls faster")
    );
    // Load older lists the releases before it, in the same dialog, then goes when none is left.
    app.press("text:Load older releases · 2 more").unwrap();
    app.wait_for("text:/^v0.30.2$/").unwrap();
    app.wait_for_gone("text:/^Load older releases/", GONE)
        .unwrap();
    app.press("text:Continue").unwrap();
    app.wait_for_gone("text:What's new in Orrery", GONE)
        .unwrap();
}

#[test]
fn the_update_chip_lists_only_the_newer_versions() {
    let node = Node::new();
    update_available(&node);
    let mut app = shell(&node);
    app.press("text:Update to 0.30.5").unwrap();
    app.wait_for("text:Update available").unwrap();
    app.wait_for("text:from v0.30.3 · 2 releases").unwrap();
    app.wait_for("text:v0.30.4").unwrap();
    app.wait_for("text:Split a pane in two").unwrap();
    assert!(
        !app.shows("text:/^v0.30.3$/"),
        "the version running is not part of the update"
    );
    // The chip opens the changelog; it does not install by itself.
    node.never(&mut app, "update", |d| d["op"] == "install");
    app.press("text:Continue").unwrap();
    app.wait_for_gone("text:Split a pane in two", GONE).unwrap();
}

#[test]
fn install_and_restart_sends_install() {
    let node = Node::new();
    update_available(&node);
    let mut app = shell(&node);
    app.press("text:Update to 0.30.5").unwrap();
    app.press("text:Install and restart").unwrap();
    node.wait_call(&mut app, "update", |d| d["op"] == "install");
    // The fake answers `downloading`: the button waits.
    app.wait_for("text:Downloading…").unwrap();
}

#[test]
fn a_failed_update_shows_its_error_and_the_button_again() {
    let node = Node::new();
    update_available(&node);
    node.answer("update:state", json!({ "state": "failed", "version": "0.30.5", "current": CURRENT, "error": "The download stopped. Check your connection and try again." }));
    let mut app = shell(&node);
    app.press("text:Update failed").unwrap();
    app.wait_for("text:/The download stopped/").unwrap();
    app.press("text:Install and restart").unwrap();
    node.wait_call(&mut app, "update", |d| d["op"] == "install");
}

#[test]
fn a_changelog_out_of_reach_says_why_and_retry_asks_again() {
    let node = Node::new();
    node.on("update:changelog", |_| {
        Err(refused(
            "The release feed is out of reach",
            "Check your connection, then press Retry",
        ))
    });
    let mut app = shell(&node);
    app.press("label:What's new").unwrap();
    app.wait_for("text:/^Couldn't load the changelog: .*The release feed is out of reach/")
        .unwrap();
    app.wait_for("text:View full changelog ↗").unwrap();
    let before = changelog_calls(&node);
    node.answer("update:changelog", changelog());
    app.press("text:Retry").unwrap();
    app.wait_for("text:Right click pastes").unwrap();
    assert!(changelog_calls(&node) > before);
}

/// The app updated itself from 0.30.1 to 0.30.3, whose notes were not seen yet.
fn updated(node: &Node) {
    let mut about = about();
    about["welcome"]["version"] = json!("0.30.1");
    node.answer("about", about);
    node.answer(
        "update:state",
        json!({ "state": "none", "current": CURRENT, "installed": { "version": CURRENT, "notes": "## 0.30.3\nFaster **start**.\n\n- Go to finds files" } }),
    );
}

#[test]
fn whats_new_after_an_update_lists_the_versions_crossed() {
    let node = Node::new();
    updated(&node);
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let mut app = start(&node);
    app.wait_for("text:Updated").unwrap();
    app.wait_for("text:from v0.30.1 · 2 releases").unwrap();
    app.wait_for("text:/^v0.30.2$/").unwrap();
    // 0.30.2 and 0.30.3 were crossed; 0.30.1 was the version before.
    assert!(!app.shows("text:/^v0.30.1$/"));
    app.press("text:Continue").unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["welcome", "version"]) && d["value"] == CURRENT
    });
    app.wait_for_gone("text:What's new in Orrery", GONE)
        .unwrap();
}

#[test]
fn whats_new_falls_back_to_the_notes_when_the_changelog_is_out_of_reach() {
    let node = Node::new();
    updated(&node);
    node.on("update:changelog", |_| {
        Err(refused(
            "The release feed is out of reach",
            "Try again later",
        ))
    });
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let mut app = start(&node);
    app.wait_for("text:Faster start.").unwrap();
    app.wait_for("text:Go to finds files").unwrap();
    assert!(!app.shows("text:Retry"));
}
