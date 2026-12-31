//! Views in the sidebar (decision 0191, board `#sidebar-sections`): a view placed `sidebar.top` or `sidebar.bottom` is a
//! section, its header then its view at its set height; the folders keep the middle and three rows. Against the fake
//! node, which lists the views as the host does (the place and the height already resolved from the manifest and
//! `[layout]`: `orrery-app`'s `pass.rs` and `layout.rs` test that part).
//!
//! The window is 1280 by 800: the body is 800 - 32 - 22 = 746 points tall, the full rail 256 wide (255 inside its border).

use crate::common;

use common::*;
use nsh_core::{Points, Size};
use serde_json::{Value, json};

const BODY: i64 = 746;
const TOP: i64 = 32;
const W: i64 = 255;

fn sidebar(key: &str, title: &str, place: &str, height: &str) -> Value {
    let mut v = view(key, title, place);
    v["height"] = json!(height);
    v
}

/// The shell over `views`, `[layout] folded` as `folded`, in a window `h` points tall.
fn open(views: Value, folded: &[&str], h: f32) -> (Node, nsh_testing::Headless) {
    let node = Node::new();
    node.answer("views", views);
    let mut about = about();
    about["layout"]["folded"] = json!(folded);
    node.answer("about", about);
    let app = start_with(&node, |c| c.viewport = Size::new(Points(1280.0), Points(h)));
    (node, app)
}

fn block<'a>(b: &'a Value, key: &str) -> Option<&'a Value> {
    b["blocks"]
        .as_array()
        .and_then(|l| l.iter().find(|x| x["key"] == key))
}
fn rect_of(b: &Value, key: &str) -> (i64, i64, i64, i64) {
    let r = block(b, key).unwrap_or_else(|| panic!("no block for {key}: {b}"));
    (
        r["x"].as_i64().unwrap(),
        r["y"].as_i64().unwrap(),
        r["w"].as_i64().unwrap(),
        r["h"].as_i64().unwrap(),
    )
}
/// The last `blocks` the shell posted, once `pred` holds for it.
fn blocks_when(
    node: &Node,
    app: &mut nsh_testing::Headless,
    pred: impl Fn(&Value) -> bool,
) -> Value {
    node.wait_call(app, "blocks", |_| true);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let last = node.calls("blocks").pop().unwrap_or(Value::Null);
        if pred(&last) {
            return last;
        }
        assert!(
            std::time::Instant::now() < end,
            "the blocks never matched; the last: {last}"
        );
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
}

fn two() -> Value {
    json!([
        sidebar("backlog:list", "Backlog", "sidebar.top", "25%"),
        sidebar("prs:list", "Pull requests", "sidebar.bottom", "140px")
    ])
}

#[test]
fn a_section_at_each_end_shows_its_view_under_its_header_at_its_height() {
    let (node, mut app) = open(two(), &[], 800.0);
    app.wait_for("text:BACKLOG").unwrap();
    app.wait_for("text:PULL REQUESTS").unwrap();
    let b = blocks_when(&node, &mut app, |b| {
        block(b, "backlog:list").is_some() && block(b, "prs:list").is_some()
    });
    // 25% of 746, rounded: under the 28-point header.
    assert_eq!(rect_of(&b, "backlog:list"), (0, TOP + 28, W, 187));
    // 140 points, at the very bottom of the sidebar.
    assert_eq!(rect_of(&b, "prs:list"), (0, TOP + BODY - 140, W, 140));
}

#[test]
fn a_share_follows_the_sidebar_and_pixels_do_not() {
    let views = || {
        json!([
            sidebar("backlog:list", "Backlog", "sidebar.top", "30%"),
            sidebar("prs:list", "Pull requests", "sidebar.bottom", "140px")
        ])
    };
    for (window, share) in [(800.0, 224), (700.0, 194)] {
        let (node, mut app) = open(views(), &[], window);
        let b = blocks_when(&node, &mut app, |b| {
            block(b, "backlog:list").is_some() && block(b, "prs:list").is_some()
        });
        assert_eq!(
            rect_of(&b, "backlog:list").3,
            share,
            "30% of the body of a {window}-point window"
        );
        assert_eq!(rect_of(&b, "prs:list").3, 140);
    }
}

#[test]
fn a_press_on_the_header_folds_the_section_and_saves_it() {
    let (node, mut app) = open(two(), &[], 800.0);
    blocks_when(&node, &mut app, |b| block(b, "backlog:list").is_some());
    // The blocks are posted before the screen they were measured on is here.
    app.wait_for("label:Section Backlog").unwrap();
    app.press("label:Section Backlog").unwrap();
    // Folded: its header only; its view hidden (no block), the bottom one where it was.
    let b = blocks_when(&node, &mut app, |b| {
        block(b, "backlog:list").is_none() && block(b, "prs:list").is_some()
    });
    assert_eq!(rect_of(&b, "prs:list"), (0, TOP + BODY - 140, W, 140));
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["layout", "folded"]) && d["value"] == "backlog:list"
    });
    // Pressed again: open, and the list written empty.
    app.press("label:Section Backlog").unwrap();
    blocks_when(&node, &mut app, |b| block(b, "backlog:list").is_some());
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["layout", "folded"]) && d["value"] == ""
    });
}

#[test]
fn several_stack_in_order_and_a_folded_one_is_its_header_only() {
    let views = json!([
        sidebar("backlog:list", "Backlog", "sidebar.top", "20%"),
        sidebar("machines:list", "Machines", "sidebar.top", "25%"),
        sidebar("notes:list", "Notes", "sidebar.top", "100px"),
    ]);
    let (node, mut app) = open(views, &["machines:list"], 800.0);
    app.wait_for("text:MACHINES").unwrap();
    let b = blocks_when(&node, &mut app, |b| {
        block(b, "backlog:list").is_some() && block(b, "notes:list").is_some()
    });
    assert!(
        block(&b, "machines:list").is_none(),
        "folded at start, from [layout] folded"
    );
    // 20% of 746 = 149; then its rule, Machines' header and rule, Notes' header.
    assert_eq!(rect_of(&b, "backlog:list"), (0, TOP + 28, W, 149));
    assert_eq!(
        rect_of(&b, "notes:list"),
        (0, TOP + 28 + 149 + 1 + 28 + 1 + 28, W, 100)
    );
}

#[test]
fn a_short_window_cuts_each_section_by_the_same_share_and_keeps_three_rows() {
    // 400 tall: the body 346; 25% (87) and 140 ask 227, the rest leaves 346 - 116 - 2 * 29 = 172.
    let (node, mut app) = open(two(), &[], 400.0);
    let b = blocks_when(&node, &mut app, |b| {
        block(b, "backlog:list").is_some() && block(b, "prs:list").is_some()
    });
    let (_, ty, _, th) = rect_of(&b, "backlog:list");
    let (_, by, _, bh) = rect_of(&b, "prs:list");
    assert_eq!((th, bh), (65, 106), "87 and 140 by 172 / 227, whole points");
    let middle = (by - 28 - 1) - (ty + th + 1);
    assert!(
        middle >= 28 + 4 + 3 * 28,
        "the folders keep their header and three rows: {middle}"
    );
}

#[test]
fn a_described_folder_keeps_three_rows_of_two_lines() {
    let node = Node::new();
    node.answer("views", two());
    node.answer("sessions", json!({ "folders": [{ "name": "home", "open": true, "description": "Notes" }], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    let mut app = start_with(&node, |c| {
        c.viewport = Size::new(Points(1280.0), Points(400.0))
    });
    app.wait_for("id:rail >> text:Notes").unwrap();
    // 400 tall, as above, with rows of 44: 346 - 164 - 2 * 29 = 124 for the 227 asked.
    let b = blocks_when(&node, &mut app, |b| {
        block(b, "prs:list").is_some_and(|r| r["h"] == 76)
    });
    assert_eq!(rect_of(&b, "backlog:list").3, 47, "87 by 124 / 227");
}

#[test]
fn a_folded_away_sidebar_hides_the_sections() {
    let (node, mut app) = open(two(), &[], 800.0);
    blocks_when(&node, &mut app, |b| block(b, "backlog:list").is_some());
    app.wait_for("text:BACKLOG").unwrap();
    app.press(&bar_icon(&app, SIDEBAR)).unwrap();
    blocks_when(&node, &mut app, |b| {
        block(b, "backlog:list").is_none() && block(b, "prs:list").is_none()
    });
    app.wait_for_gone("text:BACKLOG", GONE).unwrap();
}
