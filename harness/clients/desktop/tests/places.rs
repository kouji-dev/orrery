//! A folder an extension fills (decision 0215), as it is drawn and what the person does to it: its icon in place of an
//! initial and a number, its page over the whole centre, its menu, Go to and New session. What keeps its tab and its
//! page is `folders.rs`; the menu's items by state are `ui/menus.test.ts`.

use crate::common;
use crate::common::sessions as store;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};
use store::*;

type Posts = Arc<Mutex<Vec<Value>>>;

/// home in front with api running, and the folder Web behind it, pinned when `pinned`; `pads` more tabs of home.
fn opened(node: &Node, pinned: bool, pads: &[&str]) -> (Store, Posts, Headless) {
    node.terminals(json!([agent("t-01", "api", "C:/Users/me", "running")]));
    let store = Store::new(
        node,
        json!([{ "name": "home", "open": true, "shown": true }, { "name": "Web", "open": true, "pinned": pinned, "view": "web:page" }]),
        json!([{ "id": "s-api", "name": "api", "folder": "home", "run": "claude" }]),
    );
    let posts = pages(node);
    let mut tabs = vec![
        json!({ "panes": ["api"], "shown": true }),
        json!({ "panes": ["web:page https://example.com"], "folder": "Web" }),
    ];
    tabs.extend(
        pads.iter()
            .map(|p| json!({ "panes": [p], "folder": "home" })),
    );
    node.answer("tabs", json!({ "tabs": tabs, "dropped": [] }));
    let mut app = start_desktop(node);
    app.wait_for("id:folderstrip >> id:folder-tab:Web").unwrap();
    app.wait_for("label:Pane api").unwrap();
    (store, posts, app)
}

/// Shows Web and waits for its page; answers the page's pane.
fn show(app: &mut Headless, posts: &Posts) -> String {
    app.press("id:folder-tab:Web").unwrap();
    for _ in 0..100 {
        let last = posts.lock().unwrap().last().cloned().unwrap_or_default();
        if last[0]["place"] == true {
            return last[0]["id"].as_str().unwrap().to_owned();
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("no page ran: {:?}", posts.lock().unwrap());
}

#[test]
fn a_place_has_its_icon_and_no_number() {
    let node = Node::new();
    let (_store, posts, mut app) = opened(&node, true, &[]);
    app.wait_for("id:rail >> label:Folder Web, pinned").unwrap();
    app.wait_for("id:folderstrip >> label:Folder Web, extension, pinned")
        .unwrap();
    let screen = app.screen();
    assert!(screen.id("id:rail >> text:W").is_err(), "no initial");
    assert!(screen.id("id:rail >> text:H").is_ok(), "home has its own");
    assert!(
        screen.id("id:rail >> text:0").is_err() && screen.id("id:folderstrip >> text:0").is_err(),
        "no number of sessions"
    );
    // What its page says of itself is drawn where the number would be.
    let pane = show(&mut app, &posts);
    app.send_host_event(
        "view.ask",
        json!({ "id": "q1", "key": "web:page@x", "ext": "web", "ask": { "op": "tabs", "ask": "setPane", "args": { "pane": pane, "badge": "10" } } }),
    )
    .unwrap();
    app.wait_for("id:rail >> text:10").unwrap();
    // Pinned, it stays among the places: no group Pinned for it.
    let ys =
        ["Apps", "Web", "Others", "home"].map(|f| rect(&app, &format!("id:rail >> text:{f}")).y);
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "{ys:?}");
    assert!(app.screen().id("id:rail >> text:Pinned").is_err());
    app.wait_for("id:folderstrip >> text:10").unwrap();
    app.wait_for("text:2 folders · 1 session").unwrap();
}

/// In rows of two lines a place says its description, else its extension when its name is another, else nothing.
#[test]
fn the_second_line_of_a_place() {
    let node = Node::new();
    pages(&node);
    let _store = Store::new(
        &node,
        json!([
            { "name": "home", "open": true, "description": "Mine" },
            { "name": "Web", "open": true, "view": "web:page" },
            { "name": "Shop, live", "view": "web:page" },
            { "name": "Docs", "view": "web:page", "description": "Our manual" },
        ]),
        json!([]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:Our manual").unwrap();
    // The extension is called Web: the row of that name does not say it twice, Shop's says it once.
    assert_eq!(app.screen().count("id:rail >> text:/^Web$/").unwrap(), 2);
    assert!(app.screen().id("id:rail >> text:Extension").is_err());
    let (name, shop) = (
        rect(&app, "id:rail >> label:Folder Web"),
        rect(&app, "id:rail >> label:Folder Shop, live, Web"),
    );
    assert_eq!((name.h, shop.h), (44.0, 44.0), "one rhythm");
}

#[test]
fn an_icons_only_place_says_whose_it_is() {
    let node = Node::new();
    let mut a = about();
    a["layout"]["rail"] = json!("icons");
    node.answer("about", a);
    let (_store, _posts, mut app) = opened(&node, true, &[]);
    app.hover("id:rail >> label:Folder Web, pinned").unwrap();
    app.wait_for("text:Web · extension · pinned").unwrap();
}

/// No strip, card or header: the page starts under the top bar and ends at the window's edge. The terminals behind it
/// keep their size, there and back.
#[test]
fn a_place_fills_the_centre() {
    let node = Node::new();
    let (_store, posts, mut app) = opened(&node, false, &[]);
    app.wait(Duration::from_millis(600)).unwrap();
    let sized = node.calls("request:terminal.resize").len();
    let pane = show(&mut app, &posts);
    app.wait_for_gone("id:tabstrip", GONE).unwrap();
    assert!(app.screen().id("label:Close pane").is_err(), "no header");
    let block = node.wait_call(&mut app, "blocks", |b| {
        b["blocks"][0]["key"] == format!("web:page@{pane}")
    })["blocks"][0]
        .clone();
    let at = |k: &str| block[k].as_f64().unwrap() as f32;
    let (rail, bar) = (rect(&app, "id:rail"), rect(&app, "id:folderstrip"));
    assert!(
        (at("x") - (rail.x + rail.w)).abs() < 1.5,
        "{block} {rail:?}"
    );
    assert!((at("y") - (bar.y + bar.h)).abs() < 1.5, "{block} {bar:?}");
    assert!((at("x") + at("w") - 1280.0).abs() < 1.5, "{block}");
    app.press("id:folder-tab:home").unwrap();
    app.wait_for("label:Pane api").unwrap();
    app.wait(Duration::from_millis(600)).unwrap();
    assert_eq!(node.calls("request:terminal.resize").len(), sized);
}

/// The only one of its extension: Turn off, at once when nothing else of it is open, and Undo turns it on again.
#[test]
fn turn_off_goes_at_once_and_undo_turns_it_on() {
    let node = Node::new();
    let (store, _posts, mut app) = opened(&node, false, &["notes:pad"]);
    app.right_click("id:rail >> text:Web").unwrap();
    app.wait_for("id:menu >> label:Rename").unwrap();
    for gone in [
        "New session here…",
        "Description…",
        "Delete folder",
        "Remove duplicate sessions",
    ] {
        assert!(
            app.screen()
                .id(&format!("id:menu >> label:{gone}"))
                .is_err(),
            "{gone}"
        );
    }
    app.press("id:menu >> label:Turn off Web").unwrap();
    let off = node.wait_call(&mut app, "extEnabled", |_| true);
    assert_eq!(off, json!({ "id": "web", "enabled": false }));
    app.wait_for("text:Web is off · Add-ons turns it on again")
        .unwrap();
    app.press("label:Undo").unwrap();
    node.wait_call(&mut app, "extEnabled", |d| d["enabled"] == true);
    store.never(&mut app, "folderRemove");
}

#[test]
fn turn_off_asks_when_pages_are_open() {
    let node = Node::new();
    let (_store, _posts, mut app) = opened(&node, false, &["web:page", "web:page"]);
    app.right_click("id:rail >> text:Web").unwrap();
    app.press("id:menu >> label:Turn off Web").unwrap();
    app.wait_for("text:Turn off Web?").unwrap();
    app.wait_for("text:2 web pages beside your sessions close too. Add-ons turns it on again.")
        .unwrap();
    node.never(&mut app, "extEnabled", |_| true);
    app.press("text:Turn off").unwrap();
    node.wait_call(&mut app, "extEnabled", |d| d["enabled"] == false);
}

/// What a view of it says itself is unsaved counts too: a surface has no pane to mark. Another extension's does not.
#[test]
fn turn_off_asks_about_what_a_view_says_is_unsaved() {
    let node = Node::new();
    let (_store, _posts, mut app) = opened(&node, false, &["notes:pad"]);
    let views = json!([
        view("web:panel", "Web", "tab"),
        view("notes:panel", "Notes", "tab")
    ]);
    node.channel.send("views", views).unwrap();
    for (ext, name) in [("web", "form"), ("notes", "todo.md")] {
        app.send_host_event(
            "view.shared",
            json!({ "ext": ext, "key": "unsaved", "value": [name] }),
        )
        .unwrap();
    }
    node.wait_call(&mut app, "unsaved", |d| {
        d["names"] == json!(["web: form", "notes: todo.md"])
    });
    app.right_click("id:rail >> text:Web").unwrap();
    app.press("id:menu >> label:Turn off Web").unwrap();
    app.wait_for("text:web: form has unsaved changes. Save first, or they are lost. Add-ons turns it on again.")
        .unwrap();
    node.never(&mut app, "extEnabled", |_| true);
    app.press("text:Turn off").unwrap();
    node.wait_call(&mut app, "extEnabled", |d| d["enabled"] == false);
}

/// One of two is deleted, its page with it; Undo saves the place again.
#[test]
fn one_of_two_is_deleted_and_undo_brings_it_back() {
    let node = Node::new();
    let store = Store::new(
        &node,
        json!([{ "name": "home", "open": true, "shown": true }, { "name": "Web", "open": true, "view": "web:page" }, { "name": "Docs", "open": true, "view": "web:page" }]),
        json!([{ "name": "api", "folder": "home" }]),
    );
    pages(&node);
    let mut app = start_desktop(&node);
    app.wait_for("id:folder-tab:Docs").unwrap();
    app.right_click("id:rail >> text:Docs").unwrap();
    app.press("id:menu >> label:Delete folder").unwrap();
    app.wait_for("text:Deleted folder Docs · its page closed")
        .unwrap();
    app.press("label:Undo").unwrap();
    store.wait(&mut app, "folderSave", |d| {
        d["name"] == "Docs" && d["view"] == "web:page"
    });
}

#[test]
fn go_to_opens_a_place() {
    let node = Node::new();
    let (_store, _posts, mut app) = opened(&node, false, &[]);
    app.send_host_event("leader", json!({ "key": "f" }))
        .unwrap();
    let field = "text:Go to a session, a folder, a view, a command or a file";
    app.wait_for(field).unwrap();
    app.type_text(field, "# Web").unwrap();
    app.wait_for("text:folder · extension").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone(field, GONE).unwrap();
    app.wait_for_gone("id:tabstrip", GONE).unwrap();
}

/// A place holds no session: New session opens on the folder of sessions the person was in, and does not offer Web.
#[test]
fn new_session_goes_to_the_folder_of_sessions() {
    let node = Node::new();
    let (store, posts, mut app) = opened(&node, false, &[]);
    show(&mut app, &posts);
    app.press("id:rail >> label:New session").unwrap();
    app.wait_for("text:Opens your shell in ~").unwrap();
    app.press("text:Create").unwrap();
    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert_eq!(saved["session"]["folder"], "home");
}

/// The page of Web is a tab between home's two, and has no number in home's strip.
#[test]
fn the_number_keys_count_the_strip_in_front() {
    let node = Node::new();
    let (_store, _posts, mut app) = opened(&node, false, &["notes:pad"]);
    app.send_host_event("leader", json!({ "key": "2" }))
        .unwrap();
    app.wait_for_gone("label:Pane api", GONE).unwrap();
    assert!(
        app.screen().id("id:tabstrip").is_ok(),
        "home's pad, not Web"
    );
}
