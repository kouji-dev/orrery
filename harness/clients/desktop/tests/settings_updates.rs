//! Settings › Updates, as the old ADE's: the Version row ("Orrery v… · stable channel · checked …", Check now, See
//! what changed), under it the update card (Install and restart, What's new), "You're up to date" or the failed
//! check; then New versions and Channel as word switches (`Seg`) that write their key once a press.

use crate::common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};

/// `about` answers what `setting` last wrote under `[updates]`; `update` answers `state` with `state`.
fn host(node: &Node, state: Value) {
    let a = Arc::new(Mutex::new(about()));
    let w = a.clone();
    node.on("setting", move |d| {
        if let (Some(["updates", k]), Some(v)) = (
            d["key"]
                .as_array()
                .map(|k| k.iter().filter_map(Value::as_str).collect::<Vec<_>>())
                .as_deref(),
            d["value"].as_str(),
        ) {
            w.lock().unwrap()["updates"][*k] = json!(v);
        }
        Ok(json!({ "file": "C:/Users/me/.orrery/config-ade.toml" }))
    });
    node.on("about", move |_| Ok(a.lock().unwrap().clone()));
    node.on("update", move |d| {
        Ok(if d["op"] == "state" {
            state.clone()
        } else {
            json!({ "state": "none", "current": "0.30.0" })
        })
    });
}

fn updates(node: &Node) -> Headless {
    let mut app = start(node);
    ready(&mut app);
    app.wait(Duration::from_millis(300)).unwrap();
    if app.shows("Create") {
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:Create", GONE).unwrap();
    }
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^Updates$/ >> nth=0").unwrap();
    app.wait_for("text:[updates] mode").unwrap();
    app
}

fn checked(app: &Headless, label: &str) -> bool {
    app.screen()
        .accessibility_state(&format!("label:{label}"))
        .unwrap_or_else(|e| panic!("{label}: {e}"))
        .checked
        == Some(nsh_core::Checked::True)
}

fn writes(node: &Node, key: &str) -> usize {
    node.calls("setting")
        .iter()
        .filter(|d| d["key"] == json!(["updates", key]))
        .count()
}

#[test]
fn a_seg_writes_its_key_once_a_press_and_shows_the_choice() {
    let node = Node::new();
    host(&node, json!({ "state": "none", "current": "0.30.0" }));
    let mut app = updates(&node);
    assert!(
        checked(&app, "Tell me") && !checked(&app, "Install"),
        "notify is the default"
    );
    app.press("label:Install").unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["updates", "mode"]) && d["value"] == "auto"
    });
    app.wait(Duration::from_millis(400)).unwrap();
    assert_eq!(writes(&node, "mode"), 1, "one press, one write");
    assert!(checked(&app, "Install") && !checked(&app, "Tell me"));
    app.press("label:Beta").unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["updates", "channel"]) && d["value"] == "beta"
    });
    app.wait(Duration::from_millis(400)).unwrap();
    assert_eq!(writes(&node, "channel"), 1);
    assert!(checked(&app, "Beta") && !checked(&app, "Stable"));
}

#[test]
fn the_version_row_comes_first_with_the_last_check() {
    let node = Node::new();
    host(
        &node,
        json!({ "state": "none", "current": "0.30.0", "checked": "2026-01-01T00:00:00Z" }),
    );
    let mut app = updates(&node);
    app.wait_for("text:/^Version$/").unwrap();
    app.wait_for("text:v0.30.0 · STABLE").unwrap();
    app.wait_for("text:/^Orrery v0.30.0 · stable channel · checked .* ago$/")
        .unwrap();
    app.wait_for("text:/^You're up to date · checked .* ago$/")
        .unwrap();
    assert!(
        rect(&app, "text:/^Version$/").y < rect(&app, "text:/^New versions$/").y,
        "Version is the first row"
    );
    assert!(rect(&app, "text:/^New versions$/").y < rect(&app, "text:/^Channel$/").y);

    let node = Node::new();
    host(
        &node,
        json!({ "state": "none", "current": "0.30.0", "checkError": "GitHub did not answer" }),
    );
    let mut app = updates(&node);
    app.wait_for("text:The last check failed: GitHub did not answer")
        .unwrap();
    assert!(!app.shows("text:/^You're up to date/"));
}

/// 0.31.0 is out, its notes' first line the summary.
const OUT: &str = r#"{ "state": "available", "version": "0.31.0", "current": "0.30.0", "notes": "Split panes.\nAnd more." }"#;

#[test]
fn check_now_with_an_update_shows_the_card() {
    let node = Node::new();
    host(&node, json!({ "state": "none", "current": "0.30.0" }));
    node.answer("update:check", serde_json::from_str(OUT).unwrap());
    let mut app = updates(&node);
    assert!(!app.shows("text:Orrery 0.31.0 is out"));
    app.press("text:Check now").unwrap();
    app.wait_for("text:Orrery 0.31.0 is out").unwrap();
    app.wait_for("text:Split panes.").unwrap();
    assert!(
        rect(&app, "text:/^Version$/").y < rect(&app, "text:Orrery 0.31.0 is out").y,
        "the card is under the Version row"
    );
}

#[test]
fn install_and_restart_on_the_card_sends_install() {
    let node = Node::new();
    host(&node, serde_json::from_str(OUT).unwrap());
    node.answer(
        "update:install",
        json!({ "state": "downloading", "version": "0.31.0", "current": "0.30.0" }),
    );
    let mut app = updates(&node);
    app.press("text:Install and restart").unwrap();
    node.wait_call(&mut app, "update", |d| d["op"] == "install");
    app.wait_for("text:Downloading…").unwrap();
}

#[test]
fn a_failed_install_says_why_on_the_card() {
    let node = Node::new();
    host(
        &node,
        json!({ "state": "failed", "version": "0.31.0", "current": "0.30.0", "error": "The download stopped. Check your connection and try again." }),
    );
    let mut app = updates(&node);
    app.wait_for("text:The download stopped. Check your connection and try again.")
        .unwrap();
    app.wait_for("text:Install and restart").unwrap();
}

#[test]
fn a_check_that_failed_with_no_version_says_why_and_shows_no_card() {
    let node = Node::new();
    host(
        &node,
        json!({ "state": "failed", "current": "0.30.0", "error": "this copy does not update itself: install Orrery from getorrery.dev" }),
    );
    let mut app = updates(&node);
    app.wait_for("text:The last check failed: this copy does not update itself: install Orrery from getorrery.dev").unwrap();
    assert_eq!(
        app.screen().count("text:Install and restart").unwrap(),
        0,
        "a card with nothing to install"
    );
}

#[test]
fn whats_new_on_the_card_opens_the_dialog_in_update_mode() {
    let node = Node::new();
    host(&node, serde_json::from_str(OUT).unwrap());
    node.answer("update:changelog", json!({ "current": "0.30.0", "releases": [release("v0.31.0", "2026-12-09", "Split panes.", &[("feat", "Split a pane in two")])] }));
    let mut app = updates(&node);
    app.press("text:/^What's new$/").unwrap();
    app.wait_for("text:What's new in Orrery").unwrap();
    app.wait_for("text:Update available").unwrap();
    app.wait_for("text:Split a pane in two").unwrap();
    app.wait_for("text:Install and restart").unwrap();
}

#[test]
fn check_now_asks_the_host_to_check() {
    let node = Node::new();
    host(&node, json!({ "state": "none", "current": "0.30.0" }));
    let mut app = updates(&node);
    app.press("text:Check now").unwrap();
    node.wait_call(&mut app, "update", |d| d["op"] == "check");
}

#[test]
fn see_what_changed_opens_the_changelog() {
    let node = Node::new();
    host(&node, json!({ "state": "none", "current": "0.30.0" }));
    let mut app = updates(&node);
    app.press("text:See what changed").unwrap();
    node.wait_call(&mut app, "update", |d| d["op"] == "changelog");
}

/// The popup at the bottom centre (board `#updates-popup`): What's new, Later, Update now; the chip and the popup
/// say the same download, then Restarting; Later takes the popup away and leaves the chip.
#[test]
fn the_popup_offers_the_update_shows_the_download_and_later_closes_it() {
    let node = Node::new();
    host(&node, serde_json::from_str(OUT).unwrap());
    node.answer(
        "update:install",
        json!({ "state": "downloading", "version": "0.31.0", "current": "0.30.0" }),
    );
    let mut app = start(&node);
    app.wait_for("text:Orrery 0.31.0 is out").unwrap();
    app.wait_for("text:Update to 0.31.0").unwrap();
    let pop = rect(&app, "label:Update");
    assert!(pop.y > 300.0, "the popup is at the bottom: {pop:?}");
    app.wait_for("text:What's new").unwrap();
    app.wait_for("text:Later").unwrap();
    let (title, later) = (
        rect(&app, "text:Orrery 0.31.0 is out"),
        rect(&app, "text:Later"),
    );
    assert!(
        later.x >= title.x + title.w,
        "at normal width the buttons sit right of the title: {title:?} {later:?}"
    );
    app.press("text:Update now").unwrap();
    node.wait_call(&mut app, "update", |d| d["op"] == "install");
    app.wait_for("text:Downloading Orrery 0.31.0…").unwrap();
    assert!(!app.shows("text:Later"), "no buttons while it downloads");
    node.channel.send("update", json!({ "state": "downloading", "version": "0.31.0", "percent": 42, "current": "0.30.0" })).unwrap();
    app.wait_for("text:Downloading 42%").unwrap();
    app.wait_for("text:42%").unwrap();
    node.channel
        .send(
            "update",
            json!({ "state": "ready", "version": "0.31.0", "current": "0.30.0" }),
        )
        .unwrap();
    app.wait_for("text:Restarting to finish the update…")
        .unwrap();
    app.wait_for("text:Restarting…").unwrap();
    // A failed install names no version: the popup keeps the one it offered, and Later closes it; the chip stays.
    node.channel.send("update", json!({ "state": "failed", "error": "The download stopped: try again.", "current": "0.30.0" })).unwrap();
    app.wait_for("text:The update did not install").unwrap();
    app.wait_for("text:Try again").unwrap();
    app.press("text:Later").unwrap();
    app.wait_for_gone("text:The update did not install", Duration::from_secs(5))
        .unwrap();
    app.wait_for("text:Update failed").unwrap();
}

/// Held back by a file not saved (board `#updates-popup`, `update-popup-waiting`): asked about once the download is
/// here; Cancel keeps the update in the popup, to be pressed again; Discard names the list the person was asked about.
#[test]
fn an_update_that_waits_for_a_save_can_be_pressed_again() {
    let node = Node::new();
    host(&node, serde_json::from_str(OUT).unwrap());
    node.answer(
        "update:install",
        json!({ "state": "ready", "version": "0.31.0", "current": "0.30.0", "waiting": ["retry.ts"], "rev": 4 }),
    );
    let mut app = start(&node);
    app.wait_for("text:Orrery 0.31.0 is out").unwrap();
    app.press("text:Update now").unwrap();
    app.wait_for("text:Restart to update?").unwrap();
    app.wait_for("text:Orrery restarts to finish the update, and the unsaved changes in retry.ts are dropped.")
        .unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Restart to update?", GONE).unwrap();
    app.wait_for("text:Orrery 0.31.0 is ready").unwrap();
    app.wait_for("text:retry.ts has unsaved changes. Save it, then press Update now.")
        .unwrap();
    app.wait_for("text:Update to 0.31.0").unwrap();
    app.press("text:Update now").unwrap();
    app.wait_for("text:Restart to update?").unwrap();
    // An extension's or an update's question takes no press in its first half second.
    settled(&mut app);
    node.answer(
        "update:install",
        json!({ "state": "ready", "version": "0.31.0", "current": "0.30.0" }),
    );
    app.press("text:Discard and restart").unwrap();
    node.wait_call(&mut app, "update", |d| {
        d["op"] == "install" && d["discard"] == 4
    });
    app.wait_for("text:Restarting…").unwrap();
    let asked = node
        .calls("update")
        .iter()
        .filter(|d| d["op"] == "install" && !d["discard"].is_null())
        .count();
    assert_eq!(asked, 1, "a press alone discards nothing");
}

/// An extension that keeps changing its names: asked again once, and that yes is for whatever is unsaved then.
#[test]
fn a_discard_is_asked_again_once_when_the_names_changed() {
    let node = Node::new();
    host(&node, serde_json::from_str(OUT).unwrap());
    let revs = Arc::new(Mutex::new(0));
    node.on("update:install", move |d| {
        let mut e = json!({ "state": "ready", "version": "0.31.0", "current": "0.30.0" });
        if d["discard"] != "all" {
            let mut rev = revs.lock().unwrap();
            *rev += 1;
            e["waiting"] = json!([format!("docs: {rev}.ts")]);
            e["rev"] = json!(*rev);
        }
        Ok(e)
    });
    let mut app = start(&node);
    app.wait_for("text:Update now").unwrap();
    app.press("text:Update now").unwrap();
    for name in ["1", "2"] {
        app.wait_for(&format!("text:Orrery restarts to finish the update, and the unsaved changes in docs: {name}.ts are dropped."))
            .unwrap();
        settled(&mut app);
        app.press("text:Discard and restart").unwrap();
    }
    app.wait_for("text:Restarting…").unwrap();
    let sent: Vec<Value> = node
        .calls("update")
        .iter()
        .filter(|d| d["op"] == "install")
        .map(|d| d["discard"].clone())
        .collect();
    assert_eq!(sent, [Value::Null, json!(1), json!("all")]);
}
