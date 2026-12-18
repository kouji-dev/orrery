//! The mouse wheel over the lists that scroll (`Headless::wheel` on a Windows desktop: the wheel goes to the scroll
//! view the platform's rule picks under the pointer): the rail of folders, Go to (a windowed list), Add-ons and Commands.

mod common;

use common::*;
use nsh_core::{Points, geometry::point};
use nsh_testing::Headless;
use serde_json::json;

fn down(app: &mut Headless, over: &str, dy: f32) {
    app.wheel(over, point(Points(0.0), Points(dy))).unwrap();
    app.wait(std::time::Duration::from_millis(100)).unwrap();
}

/// Whether any text on screen holds `part` (a matched name is drawn in runs).
fn showing(screen: &nsh_testing::Screen, part: &str) -> bool {
    screen.texts().iter().any(|t| t.contains(part))
}

/// Go to's list: the scroll view right of the rail whose rows run past it (the wheel turns at its middle).
fn go_to_list(app: &Headless) -> String {
    let n = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|n| {
            n.bounds.origin.x.0 > 300.0
                && n.scroll
                    .as_ref()
                    .and_then(|s| s.content_size)
                    .is_some_and(|c| c.height > n.bounds.size.height)
        })
        .expect("Go to's list scrolls");
    format!("view:{}", n.id)
}

fn wait_showing(app: &mut Headless, part: &str) {
    app.wait_until(part, std::time::Duration::from_secs(5), |s| {
        showing(s, part)
    })
    .unwrap();
}

/// The host's list: forty folders (the sidebar lists folders only), none holding a session of its own; the first is open (a tab opened under a closed folder would ask the host's `folderOpen`, which the fake does not answer).
fn forty_folders(node: &Node) {
    let list: Vec<_> = (0..40)
        .map(|i| json!({ "name": format!("folder-{i:02}"), "open": i == 0 }))
        .collect();
    node.answer("sessions", json!({ "folders": list, "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
}

/// The wheel over the sidebar moves its forty folders by the notch, and past the end stops with the last row at the foot.
#[test]
fn the_wheel_scrolls_the_rail_of_forty_folders() {
    let node = Node::new();
    forty_folders(&node);
    // One open agent: with none, Start is over the window.
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:folder-39").unwrap();
    let last = rect(&app, "id:rail >> text:folder-39");
    // 40 rows: the last is far under the window.
    assert!(last.y > 800.0, "folder-39 is at {last:?}");

    down(&mut app, "id:rail >> text:folder-02", 100.0);
    assert_eq!(rect(&app, "id:rail >> text:folder-39").y, last.y - 100.0);
    // Past the end: the last row comes to rest at the rail's foot, above the 22-point bottom strip.
    down(&mut app, "id:rail >> text:folder-10", 5000.0);
    let end = rect(&app, "id:rail >> text:folder-39");
    assert!(
        end.y + end.h <= 800.0 - 22.0 && end.y > 800.0 - 22.0 - 100.0,
        "folder-39 at {end:?}"
    );
}

/// The wheel moves Go to's window of rows over two hundred files: only the rows near the view are made.
#[test]
fn the_wheel_moves_go_tos_window_over_two_hundred_files() {
    let node = Node::new();
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let paths: Vec<_> = (0..200).map(|i| format!("zz/row-{i:03}.rs")).collect();
    node.answer("files", json!({ "paths": paths, "capped": false }));
    let mut app = start_desktop(&node);
    app.wait_for("text:claude · shop").unwrap();
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": "f" }))
        .unwrap();
    let field = "text:Go to a session, a folder, a view, a command or a file";
    app.wait_for(field).unwrap();
    node.wait_call(&mut app, "files", |_| true);
    app.type_text(field, "zz").unwrap();
    wait_showing(&mut app, "row-000");
    // A window of rows: the 200th is not made until the list comes near it.
    assert!(
        !showing(app.screen(), "row-199"),
        "Go to made every one of 200 rows"
    );

    let row = go_to_list(&app);
    down(&mut app, &row, 34.0 * 60.0);
    wait_showing(&mut app, "row-06");
    assert!(
        !showing(app.screen(), "row-000"),
        "the rows scrolled out are still made"
    );
    let row = go_to_list(&app);
    down(&mut app, &row, 34.0 * 400.0);
    wait_showing(&mut app, "row-199");
}

/// The wheel scrolls the Add-ons list.
#[test]
fn the_wheel_scrolls_add_ons() {
    let node = Node::new();
    let list: Vec<_> = (0..40)
        .map(|i| json!({ "id": format!("ext-{i:02}"), "name": format!("Ext {i:02}"), "description": "Something a person gets from it.", "version": "0.1.0", "groups": ["workspace"], "installed": false, "requires": [] }))
        .collect();
    node.answer("browse", json!(list));
    let mut app = start_desktop(&node);
    app.wait_for("text:Commands").unwrap();
    app.press(&bar_icon(&app, ADDONS)).unwrap();
    app.wait_for("text:Ext 39").unwrap();
    let last = rect(&app, "text:Ext 39");
    assert!(last.y > 800.0, "Ext 39 is at {last:?}");
    down(&mut app, "text:Ext 01", 200.0);
    assert_eq!(rect(&app, "text:Ext 39").y, last.y - 200.0);
}

/// The wheel scrolls the Commands palette, whose list is taller than it.
#[test]
fn the_wheel_scrolls_the_commands_palette() {
    let node = Node::new();
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let mut app = start_desktop(&node);
    app.wait_for("text:Commands").unwrap();
    app.press("text:Commands").unwrap();
    app.wait_for("text:Type a command").unwrap();
    app.wait_for("text:Machines").unwrap();
    // The palette is 460 points at most: its list overflows it, so the wheel has room to move it.
    let first = rect(&app, "text:Machines");
    down(&mut app, "text:Machines", 68.0);
    let moved = rect(&app, "text:Machines");
    assert!(
        moved.y < first.y,
        "the list did not move: Machines at {first:?}, then {moved:?}"
    );
    assert!(first.y - moved.y <= 68.0);
}

/// What's new with its older releases loaded: the wheel scrolls the dialog, and nothing behind it.
#[test]
fn the_wheel_scrolls_whats_new_and_not_the_rail_behind() {
    let node = Node::new();
    forty_folders(&node);
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let lines = [
        ("fix", "One"),
        ("fix", "Two"),
        ("fix", "Three"),
        ("fix", "Four"),
    ];
    let rels: Vec<_> = (0..12)
        .rev()
        .map(|i| release(&format!("v0.30.{i}"), "2026-12-07", "A summary.", &lines))
        .collect();
    node.answer(
        "update:changelog",
        json!({ "current": "0.30.11", "releases": rels }),
    );
    let mut app = start_desktop(&node);
    app.wait_for("text:Commands").unwrap();
    app.press("label:What's new").unwrap();
    app.press("text:/^Load older releases/").unwrap();
    app.wait_for("text:/^v0.30.5$/").unwrap();
    let (tag, row) = (
        rect(&app, "text:/^v0.30.5$/"),
        rect(&app, "id:rail >> text:folder-03"),
    );
    down(&mut app, "text:A summary. >> nth=0", 200.0);
    assert_eq!(rect(&app, "text:/^v0.30.5$/").y, tag.y - 200.0);
    assert_eq!(
        rect(&app, "id:rail >> text:folder-03").y,
        row.y,
        "the rail behind the dialog moved"
    );
}
