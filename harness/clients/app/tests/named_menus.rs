//! Named menus in the terminal ADE (decision 0190 §7): it has no context menu, so what extensions add to the tab's
//! menu (`app.tab`) is in its command palette (`ctrl+space :`), run on the shown tab. The fixture
//! (`tests/fixtures/named-menus/tabs`) is read as the host reads it (`orrery_app::menus::items`); a fake host answers
//! the rest. No harness, no network.

use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/named-menus");

/// One agent tab; `orrery.menuItems` from the fixture, with `off` turned off; every `runAction` recorded.
fn host(off: &[&str]) -> (HostChannel, Arc<Mutex<Vec<Value>>>) {
    let ch = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), json!("C:/p/shop"));
    params.insert("leader".into(), json!("ctrl+space"));
    params.insert(
        "sizes".into(),
        json!({ "right": 39, "left": 32, "below": 10 }),
    );
    params.insert("mono".into(), json!(false));
    params.insert("window".into(), json!(false));
    ch.set_params(params);
    ch.handle("orrery.request", |call| {
        let answer = match call.data()["t"].as_str().unwrap_or_default() {
            "terminal.list" => json!({ "terminals": [{ "terminal": "t-01", "name": "claude · shop", "command": "claude", "cwd": "C:/p/shop", "state": "running" }] }),
            _ => json!({}),
        };
        call.resolve(answer);
    });
    ch.handle("orrery.launchers", |call| call.resolve(json!([])));
    ch.handle("orrery.views", |call| call.resolve(json!([])));
    ch.handle("orrery.extensions", |call| {
        call.resolve(json!({ "installed": [], "broken": [] }))
    });
    let installed = orrery_app::extensions::shipped_in(Path::new(FIXTURES));
    let off: HashSet<String> = off.iter().map(|s| (*s).to_owned()).collect();
    let listed = orrery_app::menus::items(&installed, &off, &orrery_app::menus::app_menus());
    ch.handle("orrery.menuItems", move |call| call.resolve(listed.clone()));
    let runs: Arc<Mutex<Vec<Value>>> = Arc::default();
    let log = Arc::clone(&runs);
    ch.handle("orrery.runAction", move |call| {
        log.lock().unwrap().push(call.data().clone());
        call.resolve(json!(null));
    });
    (ch, runs)
}

/// The shell with the agent's tab, on Commands (`ctrl+space :`).
fn commands(off: &[&str]) -> (Headless, Arc<Mutex<Vec<Value>>>) {
    let (ch, runs) = host(off);
    let mut config = EngineConfig::new(orrery_app::bundles::shell());
    config.host = ch;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(120.0 * 8.0), Points(28.0 * 16.0));
    let mut app = Headless::start(config).expect("the shell starts");
    app.wait_for("text:/claude · shop/").unwrap();
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": ":" }))
        .unwrap();
    (app, runs)
}

/// `app.tab`'s item is in Commands; choosing it runs its action on the shown tab, for a palette caller. The
/// `app.folder` item is not: the terminal has no folders.
#[test]
fn the_palette_lists_and_runs_the_tabs_added_items() {
    let (mut app, runs) = commands(&[]);
    app.wait_for("text:/Copy the tab's name/").unwrap();
    assert!(
        app.screen().id("text:/Open its pull requests/").is_err(),
        "no folder menu in a terminal"
    );
    app.press("text:/Copy the tab's name/").unwrap();
    for _ in 0..100 {
        if !runs.lock().unwrap().is_empty() {
            break;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    let run = runs
        .lock()
        .unwrap()
        .first()
        .cloned()
        .expect("the shell sent runAction");
    assert_eq!(
        run,
        json!({ "id": "tabs.copy-name", "input": { "name": "claude · shop" }, "caller": { "kind": "palette" } })
    );
}

/// A turned-off extension's item says "(stopped)"; choosing it says how to start it and runs nothing.
#[test]
fn a_stopped_extensions_item_says_how_to_start_it() {
    let (mut app, runs) = commands(&["tabs"]);
    app.wait_for("text:/Copy the tab's name \\(stopped\\)/")
        .unwrap();
    app.press("text:/Copy the tab's name/").unwrap();
    app.wait_for("text:/Tab tools is stopped/").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert!(runs.lock().unwrap().is_empty());
}
