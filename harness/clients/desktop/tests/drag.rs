//! Drags, through the headless driver's finger (`Headless::drag`: lands, rests, moves 10 points a frame, lifts; the
//! JS responder hears it as touches): the splitters (the rail's, a session panel's, the bottom pane's) and the bottom
//! pane's tabs. The rail's own drag (a folder; the sidebar lists no session): `sessions_rail.rs`.
//! Sizes at 1280 by 800 with the fake's `[layout.size]` (left 32, below 10): the top bar 32 and the bottom strip 22
//! (the body 746 high), the rail 256 points, the session strip 28 under the top bar (decision 0179: the panes start 28 lower), the panes 4 in from the centre with 1 of border, a session's panel 320
//! (not saved), the bottom pane 220 while a view is placed `below` (`ui/shell.ts`).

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
    node.calls("blocks").pop()?["blocks"]
        .as_array()?
        .iter()
        .find(|b| b["key"] == key)
        .cloned()
}

/// One agent, the views given, IDE mode (the default: the side and bottom panes open).
fn ide(node: &Node, views: Value) -> Headless {
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    node.answer("views", views);
    let mut app = start_desktop(node);
    app.wait_for("text:Commands").unwrap();
    app.wait_for_gone("text:Agent mode", GONE).unwrap();
    app
}

#[test]
fn the_rails_splitter_widens_the_rail_saves_its_size_and_clamps() {
    let node = Node::new();
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let mut app = start_desktop(&node);
    app.wait_for("text:Commands").unwrap();
    let grip = splitter(&app, 254.0, 400.0, 746.0);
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

/// One shell session (no bottom pane: no view is placed below), a view that applies to any session: its button opens it in the pane's panel.
fn panel(node: &Node) -> Headless {
    node.terminals(json!([agent("t-01", "shell", "C:/p/shop", "running")]));
    node.answer("views", json!([view("files:tree", "Files", "pane.right")]));
    let mut app = start_desktop(node);
    app.wait_for("label:Files").unwrap();
    app.press("label:Files").unwrap();
    node.wait_call(&mut app, "blocks", |_| block(node, "files:tree").is_some());
    app
}

#[test]
fn the_panels_splitter_widens_it_leftward_and_clamps_without_saving() {
    let node = Node::new();
    let mut app = panel(&node);
    // The pane is a card 4 in from the centre (260 to 1276, its inside 261 to 1275, from 93 under its header and the
    // strip, 680 high); the panel is 320 wide, its band left of it.
    let grip = splitter(&app, 957.0, 400.0, 680.0);
    assert_eq!(rect(&app, &grip).x, 955.0);
    assert_eq!(rect(&app, &grip).y, 93.0);
    let files = block(&node, "files:tree").unwrap();
    assert_eq!(
        (files["x"].as_f64(), files["y"].as_f64()),
        (Some(1275.0 - 320.0 + 4.0), Some(93.0 + 28.0))
    );

    // 80 points left: 400 points.
    app.drag(&grip, by(-80.0, 0.0)).unwrap();
    assert_eq!(rect(&app, &grip).x, 875.0);
    node.wait_call(&mut app, "blocks", |_| {
        block(&node, "files:tree").is_some_and(|b| b["x"] == 1275 - 400 + 4)
    });

    // Far left: the terminal keeps 240 points of the 1016-point pane (its border's point included).
    app.drag(&grip, by(-900.0, 0.0)).unwrap();
    assert_eq!(rect(&app, &grip).x, 260.0 + 240.0 - 1.0);

    // Far right: its 200-point floor.
    app.drag(&grip, by(900.0, 0.0)).unwrap();
    assert_eq!(rect(&app, &grip).x, 1075.0);
    // Its width lasts the run: nothing is written.
    node.never(&mut app, "layout", |_| true);
}

#[test]
fn the_bottom_panes_splitter_raises_it_saves_and_clamps() {
    let node = Node::new();
    let mut app = ide(&node, two_below());
    // Under the centre column: from the rail's edge to the window's (no side view), 32 + 746 - 220 = 558 points down.
    let grip = splitter(&app, 500.0, 560.0, 1024.0);
    assert_eq!(rect(&app, &grip).y, 558.0);

    // 64 points up: 284 points, (284 - 60) / 16 = 14 rows.
    app.drag(&grip, by(0.0, -64.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 1)["size"]["below"], 14);
    assert_eq!(rect(&app, &grip).y, 494.0);

    // Far up: half the window (400 points); the file keeps 40 rows.
    app.drag(&grip, by(0.0, -900.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 2)["size"]["below"], 40);
    assert_eq!(rect(&app, &grip).y, 778.0 - 400.0);

    // Far down: its 140-point floor.
    app.drag(&grip, by(0.0, 900.0)).unwrap();
    assert_eq!(saved(&node, &mut app, 3)["size"]["below"], 3);
    assert_eq!(rect(&app, &grip).y, 778.0 - 140.0);
}

/// Two views in the bottom pane (a session's panel has no tabs: the bottom pane's row is the only one).
fn two_below() -> Value {
    json!([
        view("logs:panel", "Logs", "below"),
        view("git:panel", "Git", "below")
    ])
}

#[test]
fn a_tab_dropped_on_its_own_row_moves_nothing() {
    let node = Node::new();
    let mut app = ide(&node, two_below());
    app.wait_for("text:Git").unwrap();
    let from = rect(&app, "text:Git");
    let to = rect(&app, "text:Logs");
    app.drag("text:Git", by(to.x - from.x, to.y - from.y))
        .unwrap();
    node.never(&mut app, "layout", |_| true);
    // The drag took the views off screen; released, the pane shows its first again.
    node.wait_call(&mut app, "blocks", |_| {
        block(&node, "logs:panel").is_some_and(|b| b["y"].as_f64() > Some(500.0))
    });
}

#[test]
fn a_tab_moved_under_six_points_is_a_press_and_moves_nothing() {
    let node = Node::new();
    let mut app = ide(&node, two_below());
    app.wait_for("text:Git").unwrap();
    // The pane shows its first view until another tab is pressed.
    node.wait_call(&mut app, "blocks", |_| block(&node, "logs:panel").is_some());
    app.drag("text:Git", by(3.0, 2.0)).unwrap();
    node.wait_call(&mut app, "blocks", |_| {
        block(&node, "git:panel").is_some() && block(&node, "logs:panel").is_none()
    });
    node.never(&mut app, "layout", |_| true);
}

#[test]
fn a_tab_released_outside_every_tab_row_moves_nothing() {
    let node = Node::new();
    let mut app = ide(&node, two_below());
    app.wait_for("text:Git").unwrap();
    // Up into the centre column, over no tab row.
    app.drag("text:Git", by(-100.0, -300.0)).unwrap();
    node.never(&mut app, "layout", |_| true);
    node.wait_call(&mut app, "blocks", |_| {
        block(&node, "logs:panel").is_some_and(|b| b["y"].as_f64() > Some(500.0))
    });
}
