//! The desktop's drawn menu (the kit's `openMenu`, `bits.tsx`'s `popup`), on a Windows desktop: where it opens, how
//! it closes, its keys, a submenu by Right and by hover, the window's foot, what it tells the host so the views'
//! windows let it show (`orrery.menus`), its look (an icon on every item, the danger item), and a dropdown (`Pick`).

use crate::common;
use crate::common::sessions as store;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::*;
use nsh_core::{Points, Size};
use serde_json::{Value, json};
use store::*;

fn item(label: &str) -> String {
    format!("id:menu >> label:{label}")
}
fn sub(label: &str) -> String {
    format!("id:submenu >> label:{label}")
}

/// Every `orrery.menus` the shell posts: the rectangles a host cuts out of the views' windows.
fn holes(node: &Node) -> Arc<Mutex<Vec<Value>>> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    node.channel.handle("orrery.menus", move |call| {
        l.lock().unwrap().push(call.data()["rects"].clone())
    });
    log
}
/// Waits for the last `orrery.menus` to hold `n` rectangles, and gives them.
fn holes_now(
    app: &mut nsh_testing::Headless,
    log: &Arc<Mutex<Vec<Value>>>,
    n: usize,
) -> Vec<Value> {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let last = log.lock().unwrap().last().cloned().unwrap_or(json!([]));
        let rects = last.as_array().cloned().unwrap_or_default();
        if rects.len() == n {
            return rects;
        }
        assert!(
            Instant::now() < end,
            "the shell never posted {n} menu rectangles; last: {last}"
        );
        app.wait(Duration::from_millis(50)).unwrap();
    }
}
fn num(v: &Value, k: &str) -> f32 {
    v[k].as_f64().unwrap_or(-1.0) as f32
}

/// Every session is in a folder (decision 0179): home (shell), payments (api), infra (tf, ci); all open in the top bar.
fn homed(node: &Node) -> Store {
    Store::new(
        node,
        json!([{ "name": "home", "open": true }, { "name": "payments", "open": true }, { "name": "infra", "open": true }]),
        json!([
            { "name": "shell", "folder": "home" },
            { "name": "api", "folder": "payments", "dir": "C:/Users/me/code/payments-service", "run": "claude" },
            { "name": "tf", "folder": "infra", "dir": "C:/Users/me/code/infra" },
            { "name": "ci", "folder": "infra" },
        ]),
    )
}

/// The fixture with infra in front and two stopped session tabs in it, tf first (a menu on it has every item enabled).
fn opened(node: &Node) -> (Store, nsh_testing::Headless) {
    node.answer(
        "tabs",
        json!({ "tabs": [{ "panes": ["tf"], "shown": true }, { "panes": ["ci"] }], "dropped": [] }),
    );
    let store = homed(node);
    let mut app = start_desktop(node);
    // Home is in front at start: bring infra in front, where the two tabs are.
    app.wait_for("id:rail >> text:infra").unwrap();
    app.press("id:rail >> text:infra").unwrap();
    app.wait_for("id:tabstrip >> label:Tab tf").unwrap();
    (store, app)
}
/// The session tab the menus open on.
const TAB: &str = "id:tabstrip >> label:Tab tf";

/// A session tab's menu opens at the pointer, every item an icon then its words (24 high, 13 point text), the removing item in the error colour, and tells the host where it is so the views' windows let it show.
#[test]
fn it_opens_at_the_pointer_each_item_an_icon_then_its_text_and_tells_the_host_where() {
    let node = Node::new();
    let log = holes(&node);
    let (_store, mut app) = opened(&node);
    let row = rect(&app, TAB);
    app.right_click(TAB).unwrap();
    app.wait_for(&item("Rename")).unwrap();
    // The host is told where it is, in the window's points: its corner at the pointer (a box of 1 under it).
    let r = holes_now(&mut app, &log, 1);
    assert_eq!(r[0]["key"], "menu");
    let (px, py) = (row.x + row.w / 2.0, row.y + row.h / 2.0);
    assert!(
        (num(&r[0], "x") - px).abs() <= 1.0 && (num(&r[0], "y") - py - 1.0).abs() <= 1.0,
        "pointer {px},{py}; menu {r:?}"
    );
    // Its items inside its hairline and padding (5); at least 180 wide.
    let m = rect(&app, "id:menu");
    assert!(
        num(&r[0], "w") >= 180.0 && (m.w + 10.0 - num(&r[0], "w")).abs() <= 1.0,
        "{m:?} in {r:?}"
    );
    // Compact: 24 high, text 13, the words after the icon's room (8, 14, 8): `menus.ts` checks each has an icon.
    for l in [
        "Close tab",
        "Rename",
        "Description…",
        "Edit session…",
        "Move to folder",
        "Start session",
        "Delete session…",
    ] {
        let it = rect(&app, &item(l));
        assert_eq!(it.h, 24.0, "{l} is 24 high");
        let words = format!("{} >> text:{l}", item(l));
        assert_eq!(rect(&app, &words).x - it.x, 30.0, "{l}: icon, then text");
        assert_eq!(
            app.screen().span_style(&words).unwrap().font_size,
            Points(13.0)
        );
    }
    // Delete removes the session: in the error colour, Rename in the ink.
    let colour = |l: &str| {
        app.screen()
            .span_style(&format!("{} >> text:{l}", item(l)))
            .unwrap()
            .color
    };
    assert_ne!(colour("Delete session…"), colour("Rename"));
    app.press_key("escape").unwrap();
    app.wait_for_gone(&item("Rename"), GONE).unwrap();
    holes_now(&mut app, &log, 0);
}

/// Esc, a press outside the menu (on the sidebar) and the host's close message each close the menu.
#[test]
fn esc_a_press_outside_and_the_hosts_close_each_close_it() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    app.right_click(TAB).unwrap();
    app.wait_for(&item("Rename")).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(&item("Rename"), GONE).unwrap();

    app.right_click(TAB).unwrap();
    app.wait_for(&item("Rename")).unwrap();
    app.wait_for("id:rail >> text:infra").unwrap();
    app.press("id:rail >> text:infra").unwrap();
    app.wait_for_gone(&item("Rename"), GONE).unwrap();

    // A press on a view's window, or the window losing the focus: the host says so (the folder pressed is the one in front).
    app.right_click(TAB).unwrap();
    app.wait_for(&item("Rename")).unwrap();
    app.send_host_event("menu.close", json!({})).unwrap();
    app.wait_for_gone(&item("Rename"), GONE).unwrap();
}

/// Home and End go to the first and last item, the arrows move between them, and Enter picks the one reached (Edit session opens its dialog; Delete session of a stopped one deletes at once, with Undo).
#[test]
fn home_end_arrows_and_enter_pick() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click(TAB).unwrap();
    app.wait_for(&item("Rename")).unwrap();
    // Home, five Down: Edit session… (after Close tab, Close others, Close to the right, Rename, Description…).
    app.press_key("home").unwrap();
    for _ in 0..5 {
        app.press_key("down").unwrap();
    }
    app.press_key("enter").unwrap();
    app.wait_for("text:Edit session").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Edit session", GONE).unwrap();
    // End: Delete session… (`tf` is stopped: deleted at once with Undo, UX A16; a running one asks, `menus.rs`).
    app.right_click(TAB).unwrap();
    app.wait_for(&item("Rename")).unwrap();
    app.press_key("end").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:Deleted session tf").unwrap();
    store.wait(&mut app, "sessionRemove", |d| *d == json!({ "name": "tf" }));
}

/// Move to folder opens its folders by the Right key and by hover, beside its item and as tall as its three folders; Left closes it, a press on a folder moves the session there, and the host hears both menus.
#[test]
fn a_submenu_opens_by_right_and_by_hover_beside_its_item_and_the_host_hears_both() {
    let node = Node::new();
    let log = holes(&node);
    let (store, mut app) = opened(&node);
    app.right_click(TAB).unwrap();
    app.wait_for(&item("Rename")).unwrap();
    app.press_key("home").unwrap();
    for _ in 0..6 {
        app.press_key("down").unwrap();
    }
    app.press_key("right").unwrap();
    app.wait_for(&sub("payments")).unwrap();
    // The host cuts both out: the submenu right of the menu, its first item level with Move to folder (the
    // menu's third, under its hairline and padding), as tall as its three folders.
    let r = holes_now(&mut app, &log, 2);
    assert!(
        (num(&r[1], "x") - num(&r[0], "x") - num(&r[0], "w")).abs() <= 1.0,
        "on the right of the menu: {r:?}"
    );
    let (trigger, inner) = (
        rect(&app, &item("Move to folder")),
        rect(&app, "id:submenu"),
    );
    assert!(
        (inner.y - trigger.y).abs() <= 1.0,
        "level with its item: {trigger:?} {inner:?}"
    );
    // The hole is where nsh drew it: its items inside its hairline and padding.
    assert!(
        (num(&r[1], "x") + 5.0 - inner.x).abs() <= 1.0
            && (num(&r[1], "y") + 5.0 - inner.y).abs() <= 1.0,
        "{r:?} vs {inner:?}"
    );
    assert_eq!((num(&r[1], "h"), inner.h), (3.0 * 24.0 + 10.0, 3.0 * 24.0));
    // Left closes it, the menu stays.
    app.press_key("left").unwrap();
    app.wait_for_gone(&sub("payments"), GONE).unwrap();
    app.wait_for(&item("Rename")).unwrap();
    // The pointer over its item opens it again; a press picks.
    app.hover(&item("Move to folder")).unwrap();
    app.wait_for(&sub("payments")).unwrap();
    app.press(&sub("payments")).unwrap();
    store.wait(&mut app, "sessionMove", |d| {
        *d == json!({ "name": "tf", "folder": "payments", "before": null })
    });
    app.wait_for_gone(&sub("payments"), GONE).unwrap();
}

/// A menu opened near the window's foot opens above the pointer and stays inside the window.
#[test]
fn near_the_windows_foot_it_opens_above_and_stays_inside() {
    let node = Node::new();
    let log = holes(&node);
    let (_store, mut app) = opened(&node);
    let r = rect(&app, "id:rail >> text:infra");
    let h = (r.y + r.h + 40.0).round();
    app.set_viewport(Size::new(Points(1280.0), Points(h)))
        .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    let row = rect(&app, "id:rail >> text:infra");
    app.right_click("id:rail >> text:infra").unwrap();
    app.wait_for(&item("Delete folder")).unwrap();
    let m = &holes_now(&mut app, &log, 1)[0];
    let (top, foot) = (num(m, "y"), num(m, "y") + num(m, "h"));
    assert!(top >= 0.0 && foot <= h, "inside the window ({h}): {m}");
    assert!(
        foot <= row.y + row.h / 2.0 + 1.0,
        "above the pointer: row {row:?}, menu {m}"
    );
}

/// A dropdown lists its choices under the control, marks the one set and sends the one pressed.
#[test]
fn a_pick_lists_its_choices_marks_the_one_set_and_sends_the_one_pressed() {
    let node = Node::new();
    let mut a = about();
    a["keys"] = json!({ "preset": "orrery", "bind": { "settings": "alt+s" } });
    node.answer("about", a);
    let mut app = start_desktop(&node);
    app.wait_for("label:Settings").unwrap();
    app.send_host_event("chord", json!({ "chord": "alt+s" }))
        .unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    let log = holes(&node);
    let control = "label:Keys preset";
    app.press(control).unwrap();
    app.wait_for(&item("VS Code")).unwrap();
    let checked = |app: &nsh_testing::Headless, l: &str| {
        app.screen().accessibility_state(&item(l)).unwrap().checked == Some(nsh_core::Checked::True)
    };
    assert!(checked(&app, "Orrery (the leader, Ctrl+B)") && !checked(&app, "VS Code"));
    // Under the control, at least as wide.
    let c = rect(&app, control);
    let m = &holes_now(&mut app, &log, 1)[0];
    assert!(
        num(m, "y") >= c.y + c.h && num(m, "w") >= c.w - 1.0,
        "under it: {c:?} {m}"
    );
    app.press(&item("VS Code")).unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["keys", "preset"]) && d["value"] == "vscode"
    });
    app.wait_for_gone(&item("VS Code"), GONE).unwrap();
}
