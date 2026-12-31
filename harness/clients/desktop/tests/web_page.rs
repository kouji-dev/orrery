//! The web page (decisions 0178, 0181; the Browser extension's `[pane.page]`, 0184 §9): its real view
//! (`harness/extensions/views/browser/views/page.tsx`), bundled as the window bundles a pane's copy (`bundles::pane_view`,
//! with its `[requires] web`), headless, its host answered here: `orrery.app` (its `__pane`, `tabs`, `openUrl`) and
//! `orrery.serveLocal`. The shell's side (the globe, the saved address, the keys back to a terminal) is in `pane.rs`.
//!
//! Not proven here: the page drawn in a child window (WebView2, WKWebView); only the window shows it.

mod common;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::GONE;
use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

fn web_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/views/browser")
}

/// Every call the page made: `orrery.app`'s and `orrery.serveLocal`'s, in order.
type Calls = Arc<Mutex<Vec<Value>>>;

/// The page as the window loads a copy of it, its pane saved at `state` (none: a new page).
fn page(state: Option<&str>) -> (Headless, Calls) {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let mut me = json!({ "id": "w1", "tab": "t1", "kind": "browser:page", "title": "Web page", "items": [], "shown": true });
    if let Some(s) = state {
        me["state"] = json!(s);
    }
    // Beside a session, in its folder: a page in no tab counts as a folder's own.
    let desk = json!({
        "folders": [{ "name": "shop", "sessions": [], "open": true, "active": true }],
        "tabs": [{ "id": "t1", "folder": "shop", "title": "Web page", "layout": "one", "panes": ["w1"], "active": true }],
        "panes": [{ "id": "w1", "tab": "t1", "kind": "browser:page", "title": "Web page", "items": [], "focused": true }],
        "sessions": [], "folder": "shop", "tab": "t1",
    });
    let calls: Calls = Arc::default();
    let log = Arc::clone(&calls);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        log.lock().unwrap().push(json!({ "app": d }));
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": null, "desk": desk, "tabs": [], "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": {} })),
            "props" => call.resolve(json!({ "__pane": me })),
            _ => call.resolve(Value::Null),
        }
    });
    let log = Arc::clone(&calls);
    channel.handle("orrery.serveLocal", move |call| {
        let d = call.data().clone();
        log.lock().unwrap().push(json!({ "serveLocal": d }));
        match d["path"].as_str().unwrap_or_default() {
            "C:/site/index.html" => call.resolve(json!({ "url": "http://127.0.0.1:5000/ab12/index.html", "address": "file:///C:/site/index.html", "root": "file:///C:/site/", "dir": false })),
            // As `local_web.rs` refuses: its own words.
            p => call.reply(Err(format!("{p} is not there: check the path, then try again"))),
        }
    });
    let web = ["http", "https", "file"].map(str::to_owned);
    let bundle = orrery_app::bundles::pane_view(&web_dir(), "views/page.tsx", &web)
        .expect("the web page compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(720.0), Points(480.0));
    (Headless::start(config).expect("the web page starts"), calls)
}

/// Waits for a call the page made that `pred` takes.
fn wait_call(app: &mut Headless, calls: &Calls, pred: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(v) = calls.lock().unwrap().iter().find(|v| pred(v)).cloned() {
            return v;
        }
        assert!(
            Instant::now() < end,
            "no matching call; made: {:?}",
            calls.lock().unwrap()
        );
        app.wait(Duration::from_millis(50)).unwrap();
    }
}

/// A `tabs` `setPane` the page sent with `field` = `value`.
fn set_pane(field: &'static str, value: &'static str) -> impl Fn(&Value) -> bool {
    move |v| {
        v["app"]["op"] == "tabs"
            && v["app"]["ask"] == "setPane"
            && v["app"]["args"]["pane"] == "w1"
            && v["app"]["args"][field] == value
    }
}

#[test]
fn a_new_page_asks_for_an_address_and_saves_the_one_typed_with_its_scheme() {
    let (mut app, calls) = page(None);
    app.wait_for("text:No page yet").unwrap();
    for b in [
        "label:Back",
        "label:Forward",
        "label:Reload",
        "label:History",
        "label:Open in your browser",
    ] {
        app.wait_for(b).unwrap();
    }
    app.wait_for("label:Address").unwrap();
    app.type_text("label:Address", "localhost:3000").unwrap();
    app.press_key("enter").unwrap();
    // A typed address gets its scheme; it is the pane's state, and names its tab.
    wait_call(&mut app, &calls, set_pane("state", "http://localhost:3000"));
    wait_call(&mut app, &calls, set_pane("title", "localhost:3000"));
    app.wait_for_gone("text:No page yet", GONE).unwrap();
}

#[test]
fn another_scheme_is_refused_with_the_reason() {
    let (mut app, calls) = page(None);
    app.wait_for("label:Address").unwrap();
    app.type_text("label:Address", "javascript://x").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:/Only web addresses .http or https. and files on this computer/")
        .unwrap();
    assert!(
        !calls
            .lock()
            .unwrap()
            .iter()
            .any(|v| v["app"]["ask"] == "setPane" && v["app"]["args"]["state"].is_string()),
        "nothing saved"
    );
}

#[test]
fn a_saved_address_loads_and_history_drops_over_the_page() {
    let (mut app, _calls) = page(Some("https://example.com/docs"));
    app.wait_for_gone("text:No page yet", GONE).unwrap();
    // History drops over the page: the pages this pane showed, and Clear. Esc closes it.
    app.wait_for("label:History").unwrap();
    app.press("label:History").unwrap();
    app.wait_for("label:History of this pane").unwrap();
    app.wait_for("label:Clear this pane's history").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("label:History of this pane", GONE)
        .unwrap();
    // The pane's keys while it has the keyboard: Ctrl+H opens History too.
    app.wait_for("label:Address").unwrap();
    app.press_key("ctrl+h").unwrap();
    app.wait_for("label:History of this pane").unwrap();
    app.wait_for("label:History").unwrap();
    app.press("label:History").unwrap();
    app.wait_for_gone("label:History of this pane", GONE)
        .unwrap();
    // What is typed is matched against the pane's history; a press takes the row.
    app.wait_for("label:Address").unwrap();
    // The test window's field keeps no selection: the address is deleted by hand.
    for _ in 0.."https://example.com/docs".len() {
        app.press_key("backspace").unwrap();
    }
    app.type_text("label:Address", "exam").unwrap();
    app.wait_for("label:From history").unwrap();
    app.press("label:Go to https://example.com/docs").unwrap();
    app.wait_for_gone("label:From history", GONE).unwrap();
}

#[test]
fn a_file_of_this_computer_is_served_and_shown_as_the_disks_address() {
    let (mut app, calls) = page(Some("C:/site/index.html"));
    wait_call(&mut app, &calls, |v| {
        v["serveLocal"]["path"] == "C:/site/index.html"
    });
    // The bar and `[[tabs]]` get the disk's address, never the loopback one.
    wait_call(
        &mut app,
        &calls,
        set_pane("state", "file:///C:/site/index.html"),
    );
    wait_call(&mut app, &calls, set_pane("title", "index.html"));
}

#[test]
fn a_file_that_cannot_be_served_says_why_with_try_again() {
    let (mut app, calls) = page(Some("C:/gone/a.html"));
    wait_call(&mut app, &calls, |v| {
        v["serveLocal"]["path"] == "C:/gone/a.html"
    });
    app.wait_for("text:Cannot open this file").unwrap();
    app.wait_for("text:/is not there: check the path/").unwrap();
    app.press("text:Try again").unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while calls
        .lock()
        .unwrap()
        .iter()
        .filter(|v| v["serveLocal"]["path"] == "C:/gone/a.html")
        .count()
        < 2
    {
        assert!(Instant::now() < end, "Try again served nothing again");
        app.wait(Duration::from_millis(50)).unwrap();
    }
}

#[test]
fn open_in_your_browser_asks_the_app_for_a_web_address_only() {
    let (mut app, calls) = page(Some("https://example.com/docs"));
    app.wait_for_gone("text:No page yet", GONE).unwrap();
    app.wait_for("label:Open in your browser").unwrap();
    app.press("label:Open in your browser").unwrap();
    wait_call(&mut app, &calls, |v| {
        v["app"]["op"] == "openUrl" && v["app"]["url"] == "https://example.com/docs"
    });
}
