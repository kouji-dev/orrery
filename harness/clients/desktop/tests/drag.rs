//! Drags, through the headless driver's finger (`Headless::drag`: lands, rests, moves 10 points a frame, lifts; the
//! JS responder hears it as touches): the four splitters and a pane tab dragged onto another pane's tab row.
//! Sizes at 1280 by 800 with the fake's `[layout.size]` (left 32, right 39, below 10): the rail 256 points, the side
//! pane 432, the bottom dock 220, the IDE rail's agents 403 of the body's 732 (`ui/shell.ts`).

mod common;

use common::*;
use nsh_core::{Points, geometry::point};
use nsh_testing::Headless;
use serde_json::{Value, json};

fn by(x: f32, y: f32) -> nsh_core::Point<Points> {
    point(Points(x), Points(y))
}

/// The splitter's band at a point: the shell draws it over everything but a screen, last.
fn splitter(app: &Headless, x: f32, y: f32, long: f32) -> String {
    let sel = at(app, x, y);
    let r = rect(app, &sel);
    assert!(
        (r.w == 4.0 && r.h == long) || (r.h == 4.0 && r.w == long),
        "the view at {x},{y} is not a splitter's band: {r:?}"
    );
    sel
}

/// The last `[layout]` the shell wrote, once it has written `n` of them.
fn saved(node: &Node, app: &mut Headless, n: usize) -> Value {
    node.wait_call(app, "layout", |_| node.calls("layout").len() >= n);
    node.calls("layout").pop().unwrap()
}

/// The last place the shell asked the host to draw `key` (`orrery.blocks`).
fn block(node: &Node, key: &str) -> Option<Value> {
    node.calls("blocks").pop()?["blocks"].as_array()?.iter().find(|b| b["key"] == key).cloned()
}

/// One agent, the views given, IDE mode (the side and bottom panes open).
fn ide(node: &Node, views: Value) -> Headless {
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    node.answer("views", views);
    let mut app = start_desktop(node);
    app.wait_for("text:Spawn").unwrap();
    app.press("text:IDE").unwrap();
    app.wait_for("text:AGENTS").unwrap();
    app
}

#[test]
fn the_rails_splitter_widens_the_rail_saves_its_size_and_clamps() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    let mut app = start_desktop(&node);
    app.wait_for("text:Spawn").unwrap();
    let grip = splitter(&app, 254.0, 400.0, 732.0);
    assert_eq!(rect(&app, &grip).x, 252.0);

    // 80 points right: 336 points, 42 columns.
    app.drag(&grip, by(80.0, 0.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 1)["size"]["left"], 42);
    assert_eq!(rect(&app, &grip).x, 332.0);

    // Far right: drawn at 40% of the window (512 points); the file keeps the layout mode's bound, 120 columns.
    app.drag(&grip, by(900.0, 0.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 2)["size"]["left"], 120);
    assert_eq!(rect(&app, &grip).x, 508.0);

    // Far left: drawn at its 220-point floor; the file keeps 3 columns.
    app.drag(&grip, by(-900.0, 0.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 3)["size"]["left"], 3);
    assert_eq!(rect(&app, &grip).x, 216.0);
}

#[test]
fn the_side_panes_splitter_widens_it_leftward_saves_and_clamps() {
    let node = Node::new();
    let mut app = ide(&node, json!([view("files:tree", "Files", "pane.right")]));
    let grip = splitter(&app, 850.0, 400.0, 732.0);
    assert_eq!(rect(&app, &grip).x, 848.0);

    // 80 points left: 512 points, (512 - 120) / 8 = 49 columns.
    app.drag(&grip, by(-80.0, 0.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 1)["size"]["right"], 49);
    assert_eq!(rect(&app, &grip).x, 768.0);
    assert_eq!(block(&node, "files:tree").unwrap()["x"], 1280 - 512 + 4);

    // Far left: drawn at half the window.
    app.drag(&grip, by(-900.0, 0.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 2)["size"]["right"], 120);
    assert_eq!(rect(&app, &grip).x, 640.0);

    // Far right: its 280-point floor.
    app.drag(&grip, by(900.0, 0.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 3)["size"]["right"], 3);
    assert_eq!(rect(&app, &grip).x, 1000.0);
}

#[test]
fn the_bottom_docks_splitter_raises_it_saves_and_clamps() {
    let node = Node::new();
    let mut app = ide(&node, json!([]));
    // Under the centre column: from the rail's edge to the window's (no side view), 556 points down.
    let grip = splitter(&app, 500.0, 558.0, 1024.0);
    assert_eq!(rect(&app, &grip).y, 556.0);

    // 64 points up: 284 points, (284 - 60) / 16 = 14 rows.
    app.drag(&grip, by(0.0, -64.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 1)["size"]["below"], 14);
    assert_eq!(rect(&app, &grip).y, 492.0);

    // Far up: half the window (400 points); the file keeps 40 rows.
    app.drag(&grip, by(0.0, -900.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 2)["size"]["below"], 40);
    assert_eq!(rect(&app, &grip).y, 776.0 - 400.0);

    // Far down: its 140-point floor.
    app.drag(&grip, by(0.0, 900.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 3)["size"]["below"], 3);
    assert_eq!(rect(&app, &grip).y, 776.0 - 140.0);
}

#[test]
fn the_ide_rails_split_moves_and_saves_nothing() {
    let node = Node::new();
    let mut app = ide(&node, json!([view("files:tree", "Files", "pane.left")]));
    // The agents take 403 of the body's 732 points; the band is under them, across the rail less its own grip.
    let grip = splitter(&app, 100.0, 449.0, 252.0);
    assert_eq!(rect(&app, &grip).y, 447.0);
    assert_eq!(block(&node, "files:tree").unwrap()["y"], 44 + 403 + 4 + 34);

    app.drag(&grip, by(0.0, 60.0)).unwrap();
    assert_eq!(rect(&app, &grip).y, 507.0);
    node.wait_call(&mut app, "blocks", |b| {
        b["blocks"].as_array().is_some_and(|l| l.iter().any(|v| v["key"] == "files:tree" && v["y"] == 44 + 463 + 4 + 34))
    });
    node.never(&mut app, "layout", |_| true);

    // Bounded to 15%..85% of the body, and the left view keeps 80 points under its tab row.
    app.drag(&grip, by(0.0, -900.0)).unwrap();
    assert_eq!(rect(&app, &grip).y, 44.0 + 120.0);
    app.drag(&grip, by(0.0, 900.0)).unwrap();
    assert_eq!(rect(&app, &grip).y, 44.0 + 732.0 - 34.0 - 4.0 - 80.0);
    node.never(&mut app, "layout", |_| true);
}

fn two_right() -> Value {
    json!([view("files:tree", "Files", "pane.right"), view("git:panel", "Git", "pane.right")])
}

#[test]
fn a_tab_dragged_onto_the_bottom_row_moves_its_view_there() {
    let node = Node::new();
    let mut app = ide(&node, two_right());
    app.wait_for("text:Git").unwrap();
    let from = rect(&app, "text:Git");
    let to = rect(&app, "text:Terminal");
    let (fx, fy) = (from.x + from.w / 2.0, from.y + from.h / 2.0);
    let (tx, ty) = (to.x + to.w / 2.0, to.y + to.h / 2.0);
    app.drag("text:Git", by(tx - fx, ty - fy)).unwrap();

    let draft = saved(&node, &mut app, 1);
    assert_eq!(draft["right"], json!(["files:tree"]));
    assert_eq!(draft["below"], json!(["git:panel"]));
    // The dock shows it, under its tab row.
    node.wait_call(&mut app, "blocks", |b| {
        b["blocks"].as_array().is_some_and(|l| l.iter().any(|v| v["key"] == "git:panel" && v["y"].as_f64() > Some(500.0)))
    });
}

#[test]
fn a_tab_moved_under_six_points_is_a_press_and_moves_nothing() {
    let node = Node::new();
    let mut app = ide(&node, two_right());
    app.wait_for("text:Git").unwrap();
    // The pane shows its first view until another tab is pressed.
    node.wait_call(&mut app, "blocks", |_| block(&node, "files:tree").is_some());
    app.drag("text:Git", by(3.0, 2.0)).unwrap();
    node.wait_call(&mut app, "blocks", |_| block(&node, "git:panel").is_some() && block(&node, "files:tree").is_none());
    node.never(&mut app, "layout", |_| true);
}

#[test]
fn a_tab_released_outside_every_tab_row_moves_nothing() {
    let node = Node::new();
    let mut app = ide(&node, two_right());
    app.wait_for("text:Git").unwrap();
    // Into the centre column, over no tab row.
    app.drag("text:Git", by(-400.0, 200.0)).unwrap();
    node.never(&mut app, "layout", |_| true);
    // The drag took the views off screen; released, they are back where they were.
    node.wait_call(&mut app, "blocks", |_| block(&node, "files:tree").is_some_and(|b| b["x"] == 1280 - 432 + 4));
}
