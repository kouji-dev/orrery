//! Named menus (decision 0190, plan 64 step 5): items extensions add to the app's menus. The fixture extensions
//! (`tests/fixtures/named-menus/pr`, `tests/fixtures/named-menus-long/many`) are read as the host reads them
//! (`orrery_app::menus::items` over their manifests: the subject check, `app.*`), and the answer is the shell's
//! `orrery.menuItems`; the shell draws the added group and runs a chosen item through `orrery.runAction`.
//!
//! What the window does that this does not: the host running the action in the extension's view (`run_action`, tested
//! in `app/src/host.rs`); here `runAction` is recorded and answered.

mod common;
#[path = "common/sessions.rs"]
mod store;

use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex},
};

use common::*;
use nsh_core::{Points, Size};
use serde_json::{Value, json};
use store::*;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

/// An item of the open menu, by its words.
fn item(label: &str) -> String {
    format!("id:menu >> label:{label}")
}

/// `orrery.menuItems` as the host answers it for the extensions in `fixtures/<dir>`, with `off` turned off; and every
/// `orrery.runAction` the shell sends, recorded and answered with `answer`.
fn host(
    node: &Node,
    dir: &str,
    off: &[&str],
    answer: Result<Value, String>,
) -> Arc<Mutex<Vec<Value>>> {
    let installed = orrery_app::extensions::shipped_in(&Path::new(FIXTURES).join(dir));
    let off: HashSet<String> = off.iter().map(|s| (*s).to_owned()).collect();
    let listed = orrery_app::menus::items(&installed, &off, &orrery_app::menus::app_menus());
    node.channel
        .handle("orrery.menuItems", move |call| call.resolve(listed.clone()));
    let runs: Arc<Mutex<Vec<Value>>> = Arc::default();
    let log = Arc::clone(&runs);
    node.channel.handle("orrery.runAction", move |call| {
        log.lock().unwrap().push(call.data().clone());
        call.reply(answer.clone());
    });
    runs
}

/// payments (api, an agent, running) and infra (tf), both open in the top bar.
fn sessions(node: &Node) -> Store {
    node.terminals(json!([agent(
        "t-01",
        "api",
        "C:/Users/me/code/payments-service",
        "running"
    )]));
    Store::new(
        node,
        json!([{ "name": "payments", "open": true }, { "name": "infra", "open": true }]),
        json!([
            { "name": "api", "folder": "payments", "dir": "C:/Users/me/code/payments-service", "run": "claude" },
            { "name": "tf", "folder": "infra", "dir": "C:/Users/me/code/infra" },
        ]),
    )
}

/// Brings payments in front and opens api's tab menu.
fn api_tab_menu(app: &mut nsh_testing::Headless) {
    app.wait_for("id:rail >> text:payments").unwrap();
    app.press("id:rail >> text:payments").unwrap();
    app.wait_for("id:tabstrip >> label:Tab api").unwrap();
    app.right_click("label:Tab api").unwrap();
    app.wait_for(&item("Close tab")).unwrap();
}

/// The waited-for `runAction`, or the test's failure.
fn wait_run(app: &mut nsh_testing::Headless, runs: &Arc<Mutex<Vec<Value>>>) -> Value {
    for _ in 0..100 {
        if let Some(v) = runs.lock().unwrap().first().cloned() {
            return v;
        }
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
    panic!("the shell never sent `runAction`");
}

/// "Show its branches" is on the session's menu: on api's tab it sits last,
/// under one rule, after the owner's items; "Go to a line" fits no menu and is nowhere.
#[test]
fn an_added_item_sits_last_under_one_rule() {
    let node = Node::new();
    let runs = host(&node, "named-menus", &[], Ok(json!({ "shown": true })));
    let _store = sessions(&node);
    let mut app = start_desktop(&node);
    api_tab_menu(&mut app);
    app.wait_for(&item("Show its branches")).unwrap();
    let (owner, added) = (
        rect(&app, &item("Delete session…")),
        rect(&app, &item("Show its branches")),
    );
    assert!(
        added.y > owner.y,
        "the added item after the owner's: {owner:?} {added:?}"
    );
    assert!(
        app.screen().id(&item("Go to a line")).is_err(),
        "an item that fits no menu is left out"
    );
    // Choosing it runs its action with the session's name, for a menu caller.
    app.press(&item("Show its branches")).unwrap();
    let run = wait_run(&mut app, &runs);
    assert_eq!(
        run,
        json!({ "id": "pr.branches", "input": { "session": "api" }, "caller": { "kind": "menu", "menu": "app.session" } })
    );
}

/// `on = "app.folder"`: a folder's menu (its row in the sidebar) ends with the extension's item, given the folder.
/// Needs rail.tsx to build the menu with the folder's name (`folderMenu(name)`).
#[test]
fn a_folders_menu_takes_app_folder_items() {
    let node = Node::new();
    let runs = host(&node, "named-menus", &[], Ok(Value::Null));
    let _store = sessions(&node);
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:infra").unwrap();
    app.right_click("id:rail >> text:infra").unwrap();
    app.wait_for(&item("Open its pull requests")).unwrap();
    assert!(rect(&app, &item("Open its pull requests")).y > rect(&app, &item("Delete folder")).y);
    app.press(&item("Open its pull requests")).unwrap();
    let run = wait_run(&mut app, &runs);
    assert_eq!(run["input"], json!({ "folder": "infra" }));
    assert_eq!(run["caller"]["menu"], "app.folder");
}

/// An item of a turned-off extension stays, marked "stopped"; choosing it says how to start it and runs nothing.
#[test]
fn a_stopped_extensions_item_says_how_to_start_it() {
    let node = Node::new();
    let runs = host(&node, "named-menus", &["pr"], Ok(Value::Null));
    let _store = sessions(&node);
    let mut app = start_desktop(&node);
    api_tab_menu(&mut app);
    app.wait_for(&item("Show its branches")).unwrap();
    app.press(&item("Show its branches")).unwrap();
    app.wait_for("text:/Pull requests is stopped/").unwrap();
    app.wait(GONE / 3).unwrap();
    assert!(runs.lock().unwrap().is_empty(), "nothing runs");
}

/// A failing action says why, in the host's words.
#[test]
fn a_failing_action_says_why() {
    let node = Node::new();
    let why = json!({ "refused": { "why": "`pr.branches` got no answer in 30 s", "fix": "look at pr's view, then run it again" } });
    let _runs = host(&node, "named-menus", &[], Err(why.to_string()));
    let _store = sessions(&node);
    let mut app = start_desktop(&node);
    api_tab_menu(&mut app);
    app.press(&item("Show its branches")).unwrap();
    app.wait_for("text:/got no answer in 30 s/").unwrap();
}

/// An extension removed (or installed, or turned off) changes no view: the host's `extensions.changed` makes the shell
/// read the items again, so the removed extension's item leaves the menu without a restart.
#[test]
fn a_removed_extensions_item_leaves_on_extensions_changed() {
    let node = Node::new();
    let installed = orrery_app::extensions::shipped_in(&Path::new(FIXTURES).join("named-menus"));
    let first = json!(orrery_app::menus::items(
        &installed,
        &HashSet::new(),
        &orrery_app::menus::app_menus()
    ));
    let answer = Arc::new(Mutex::new(first));
    let a = Arc::clone(&answer);
    node.channel.handle("orrery.menuItems", move |call| {
        call.resolve(a.lock().unwrap().clone())
    });
    let _store = sessions(&node);
    let mut app = start_desktop(&node);
    api_tab_menu(&mut app);
    app.wait_for(&item("Show its branches")).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(&item("Close tab"), std::time::Duration::from_secs(2))
        .unwrap();
    // `pr` removed: the host lists no item now, and says the extensions changed.
    *answer.lock().unwrap() = json!({ "items": [] });
    let _ = node.channel.send("extensions.changed", json!({}));
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    app.right_click("label:Tab api").unwrap();
    app.wait_for(&item("Close tab")).unwrap();
    assert!(
        app.screen().id(&item("Show its branches")).is_err(),
        "the removed extension's item is still offered"
    );
}

/// Sixteen added items in a 400-point window: the menu stops 16 points short of the window's height and scrolls.
#[test]
fn a_long_menu_scrolls() {
    let node = Node::new();
    let _runs = host(&node, "named-menus-long", &[], Ok(Value::Null));
    let _store = sessions(&node);
    let mut app = start_with(&node, |config| {
        config.environment.os = nsh_core::platform::Os::Windows;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;
        config.viewport = Size::new(Points(1280.0), Points(400.0));
    });
    api_tab_menu(&mut app);
    app.wait_for(&item("Item 16")).unwrap();
    let scroll = rect(&app, "id:menu-scroll");
    assert!(scroll.h <= 400.0 - 16.0 + 0.5, "capped: {scroll:?}");
    let last = rect(&app, &item("Item 16"));
    assert!(
        last.y >= scroll.y + scroll.h,
        "the last item is below the fold: {last:?} {scroll:?}"
    );
    app.scroll("id:menu-scroll", Points(2000.0)).unwrap();
    let last = rect(&app, &item("Item 16"));
    assert!(
        last.y + last.h <= scroll.y + scroll.h + 0.5,
        "scrolled into view: {last:?} {scroll:?}"
    );
}
