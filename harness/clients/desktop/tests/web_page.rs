//! The web page (decisions 0178, 0181; the Browser extension's `[pane.page]`, 0184 §9): its real view
//! (`harness/extensions/views/browser/views/page.tsx`), bundled as the window bundles a pane's copy (`bundles::pane_view`,
//! with its `[requires] web`), headless, its host answered here: `orrery.app` (its `__pane`, `tabs`, `openUrl`) and
//! `orrery.serveLocal`. The shell's side (the globe, the saved address, the keys back to a terminal) is in `pane.rs`.
//!
//! Not proven here: the page drawn in a child window (WebView2, WKWebView); only the window shows it. Nor that comment
//! mode's layer takes the pointer before that window does: the questions are read from the view, the answers sent to it.

use crate::common;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::GONE;
use nsh_core::{Command, EventKind, EventPayload, NodeId, PayloadValue, Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

fn web_dir() -> PathBuf {
    common::here().join("../../extensions/views/browser")
}

/// Every call the page made: `orrery.app`'s and `orrery.serveLocal`'s, in order.
type Calls = Arc<Mutex<Vec<Value>>>;

/// The page as the window loads a copy of it, its pane saved at `state` (none: a new page).
fn page(state: Option<&str>) -> (Headless, Calls) {
    page_beside(state, &[], &[], json!([]))
}

/// The same page with `beside` in terminals of its tab and `elsewhere` in its folder only (a session `api` has the lasting
/// id `s-api`); `marks` are the threads of each session.
fn page_beside(
    state: Option<&str>,
    beside: &[&str],
    elsewhere: &[&str],
    marks: Value,
) -> (Headless, Calls) {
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
    let sessions: Vec<Value> = beside
        .iter()
        .chain(elsewhere)
        .map(|s| json!({ "id": s, "sessionId": format!("s-{s}"), "name": s, "folder": "shop", "dir": "C:/shop", "machine": orrery_app::machines::LOCAL, "running": true }))
        .collect();
    let mut panes = vec![
        json!({ "id": "w1", "tab": "t1", "kind": "browser:page", "title": "Web page", "items": [], "focused": true }),
    ];
    panes.extend(beside.iter().map(|s| json!({ "id": format!("p-{s}"), "tab": "t1", "kind": "terminal", "title": s, "session": s, "items": [], "focused": false })));
    let ids: Vec<Value> = panes.iter().map(|p| p["id"].clone()).collect();
    let desk = json!({
        "folders": [{ "id": "shop", "name": "shop", "sessions": [], "open": true, "active": true }],
        "tabs": [{ "id": "t1", "folder": "shop", "title": "Web page", "layout": "one", "panes": ids, "active": true }],
        "panes": panes,
        "sessions": sessions, "folder": "shop", "tab": "t1",
    });
    let calls: Calls = Arc::default();
    let log = Arc::clone(&calls);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        log.lock().unwrap().push(json!({ "app": d }));
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": null, "desk": desk, "tabs": [], "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": {} })),
            "props" => call.resolve(json!({ "__pane": me })),
            "threads" if d["ask"] == "of" => call.resolve(json!({ "session": d["session"], "marks": marks })),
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
    wait_call_within(app, calls, Duration::from_secs(5), pred)
}
fn wait_call_within(
    app: &mut Headless,
    calls: &Calls,
    most: Duration,
    pred: impl Fn(&Value) -> bool,
) -> Value {
    let end = Instant::now() + most;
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

// ── Comments on the page (decision 0225) ────────────────────────────────────────────────────────────────────

const CART: &str = "http://localhost:3000/cart";
const LAYER: &str = "label:The page: press a part to comment on it";
const TO_API: &str = "label:Comments go to api: choose the session";

/// What the web view tells its view.
fn page_says(app: &mut Headless, kind: EventKind, data: Vec<(&'static str, PayloadValue)>) {
    let id: NodeId = app.screen().id("id:page").unwrap();
    app.engine()
        .control()
        .dispatch_event(id, kind, EventPayload::Map(data));
    app.settle();
}
fn loaded(app: &mut Headless) {
    app.wait_for("id:page").unwrap();
    page_says(app, EventKind::LoadStart, Vec::new());
    page_says(app, EventKind::Load, Vec::new());
}
/// Every question put in the page, in order.
fn questions(app: &Headless) -> Vec<Value> {
    app.screen()
        .commands()
        .iter()
        .filter(|(_, c)| matches!(c, Command::InjectJavaScript(..)))
        .map(|(_, c)| {
            // The command's text as it is printed: the question is the JSON at its end.
            let text = format!("{c:?}");
            let from = text.rfind("})({").expect("a question ends the script") + 3;
            let to = text.rfind(");true").expect("the script ends in true");
            let json: String = serde_json::from_str(&format!("\"{}\"", &text[from..to])).unwrap();
            serde_json::from_str(&json).unwrap()
        })
        .collect()
}
/// The last question of a kind, once one came that is not `after`.
fn asked(app: &mut Headless, op: &str, after: &str) -> Value {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let last = questions(app).into_iter().rfind(|q| q["op"] == op);
        if let Some(q) = last.filter(|q| q["n"] != after) {
            return q;
        }
        assert!(Instant::now() < end, "no `{op}` was asked");
        app.wait(Duration::from_millis(25)).unwrap();
    }
}
/// The page's answer to `q`.
fn page_answers(app: &mut Headless, q: &Value, mut more: Value) {
    more["n"] = q["n"].clone();
    more["href"] = json!(CART);
    more["w"] = q["w"].clone();
    page_says(
        app,
        EventKind::Message,
        vec![("data", PayloadValue::Str(more.to_string().into()))],
    );
}
fn pay() -> Value {
    json!({ "part": { "tag": "button", "text": "Pay 12.00", "find": "#pay", "near": "Total 12.00", "box": { "x": 100, "y": 100, "w": 80, "h": 30 }, "spot": [50, 50], "holds": false } })
}
fn press_part(app: &mut Headless) -> Value {
    let before = questions(app)
        .last()
        .map_or(String::new(), |q| q["n"].as_str().unwrap().to_owned());
    app.press(LAYER).unwrap();
    asked(app, "part", &before)
}
/// Every box the view asked the app for.
fn boxes(calls: &Calls) -> Vec<Value> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|v| v["app"]["op"] == "threads" && v["app"]["ask"] == "write")
        .map(|v| v["app"].clone())
        .collect()
}
fn on_page(thread: &str, page: &str, state: &str) -> Value {
    json!({ "thread": thread, "state": state, "comments": 1, "toSend": 0,
        "by": { "kind": "person", "label": thread, "face": "Y", "tone": 1 },
        "place": { "view": "browser", "at": format!("{page} #pay {thread}"), "label": "button \"Pay 12.00\"",
            "quote": format!("Address: {page}\nElement: button\nText: Pay 12.00\nFind: #pay") } })
}

/// With the mode off a page gets no script, whatever threads the session has elsewhere; another site never does.
#[test]
fn no_script_runs_while_nothing_is_used() {
    let other = json!([on_page("T-1", "http://localhost:4000/", "open"), on_page("T-2", CART, "resolved")]);
    let (mut app, _) = page_beside(Some(CART), &["api"], &[], other);
    loaded(&mut app);
    app.wait(Duration::from_millis(500)).unwrap();
    assert_eq!(questions(&app), Vec::<Value>::new());

    let here = json!([on_page("T-1", CART, "open"), on_page("T-2", "https://example.com/", "open")]);
    let (mut app, _) = page_beside(Some("https://example.com/"), &["api"], &[], here);
    loaded(&mut app);
    app.wait_for("label:Comment").unwrap();
    app.press("label:Comment").unwrap();
    app.wait_for("text:Comments work on pages of this computer").unwrap();
    assert!(app.screen().id(LAYER).is_err(), "the mode came on");
    assert_eq!(questions(&app), Vec::<Value>::new());
}

/// One press, one question, one box: with the part's place and the session in the tab. What comes late, twice or unasked
/// opens nothing.
#[test]
fn a_press_in_comment_mode_asks_for_one_box() {
    let (mut app, calls) = page_beside(Some(CART), &["api"], &["web"], json!([]));
    loaded(&mut app);
    app.press("label:Comment").unwrap();
    app.wait_for(TO_API).unwrap();
    let q = press_part(&mut app);
    assert_eq!(q["o"], "http://localhost:3000");
    page_answers(&mut app, &q, pay());
    wait_call(&mut app, &calls, |v| v["app"]["ask"] == "write");
    page_answers(&mut app, &q, pay());
    page_answers(&mut app, &json!({ "n": "part-99", "w": 720 }), pay());
    app.wait(Duration::from_millis(300)).unwrap();
    let asked = boxes(&calls);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0]["session"], "s-api");
    assert_eq!(asked[0]["place"]["label"], "button \"Pay 12.00\" · localhost:3000/cart");
    assert_eq!(
        asked[0]["place"]["quote"],
        format!("Address: {CART}\nElement: button\nText: Pay 12.00\nNear: Total 12.00\nFind: #pay")
    );

    // An answer after its second is over is late.
    let late = press_part(&mut app);
    app.wait(Duration::from_millis(1300)).unwrap();
    page_answers(&mut app, &late, pay());
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(boxes(&calls).len(), 1, "a late answer opened a box");
}

/// Esc, Done, the button and Ctrl+M end it; a load of the same site does not; another site does, and the bar says why.
#[test]
fn comment_mode_goes_off_every_way_and_stays_over_a_load() {
    let (mut app, _) = page_beside(Some(CART), &["api"], &[], json!([]));
    loaded(&mut app);
    for way in ["escape", "ctrl+m", "button", "done"] {
        app.press("label:Comment").unwrap();
        app.wait_for(LAYER).unwrap();
        app.wait_for("label:Comment, on").unwrap();
        match way {
            "button" => app.press("label:Comment, on").unwrap(),
            "done" => app.press("text:Done").unwrap(),
            key => app.press_key(key).unwrap(),
        };
        app.wait_for_gone(LAYER, GONE)
            .unwrap_or_else(|e| panic!("{way} left the mode on: {e}"));
    }
    app.press_key("ctrl+m").unwrap();
    app.wait_for(LAYER).unwrap();
    loaded(&mut app);
    app.wait(Duration::from_millis(200)).unwrap();
    app.wait_for(LAYER).unwrap();
    // The test window's field keeps no selection: what is typed would go after the address.
    app.clear("label:Address").unwrap();
    app.type_text("label:Address", "https://example.com").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone(LAYER, GONE).unwrap();
    app.wait_for("text:Comments work on pages of this computer").unwrap();
}

/// Two sessions in the tab, or none: the person says which before a box opens. No session at all: the button says why.
#[test]
fn the_session_is_asked_when_it_is_not_clear() {
    for (beside, elsewhere) in [(vec!["api", "web"], vec![]), (vec![], vec!["api", "web"])] {
        let (mut app, calls) = page_beside(Some(CART), &beside, &elsewhere, json!([]));
        loaded(&mut app);
        app.press("label:Comment").unwrap();
        app.wait_for(LAYER).unwrap();
        app.press(LAYER).unwrap();
        app.wait_for("label:Comment to api").unwrap();
        assert!(boxes(&calls).is_empty());
        let before = questions(&app)
            .last()
            .map_or(String::new(), |q| q["n"].as_str().unwrap().to_owned());
        app.press("label:Comment to web").unwrap();
        // The press goes on from where it was.
        let q = asked(&mut app, "part", &before);
        page_answers(&mut app, &q, pay());
        let made = wait_call(&mut app, &calls, |v| v["app"]["ask"] == "write");
        assert_eq!(made["app"]["session"], "s-web");
    }
    let (mut app, _) = page_beside(Some(CART), &[], &[], json!([]));
    loaded(&mut app);
    app.press("label:Comment").unwrap();
    app.wait_for("text:Open a session first: a comment goes to its agent").unwrap();
    assert!(app.screen().id(LAYER).is_err(), "the mode came on");
}

/// A page that gives no answer: the whole page can still be commented on, and an agent's read ends with an error.
#[test]
fn a_page_that_says_nothing_offers_the_whole_page() {
    let (mut app, calls) = page_beside(Some(CART), &["api"], &[], json!([]));
    loaded(&mut app);
    app.press("label:Comment").unwrap();
    app.wait_for(LAYER).unwrap();
    press_part(&mut app);
    app.wait_for("text:This page did not say what is there. Comment on the whole page?")
        .unwrap();
    assert!(boxes(&calls).is_empty());
    app.press("text:Whole page").unwrap();
    wait_call(&mut app, &calls, |v| v["app"]["ask"] == "write");
    let place = boxes(&calls)[0]["place"].clone();
    assert_eq!(place["label"], "the whole page · localhost:3000/cart");
    assert_eq!(place["quote"], format!("Address: {CART}"));

    app.send_host_event("shared", json!({ "key": "web:cmd:w1", "value": { "n": "r1", "op": "read", "arg": "" } }))
        .unwrap();
    asked(&mut app, "read", "");
    let said = wait_call_within(&mut app, &calls, Duration::from_secs(10), |v| {
        v["app"]["op"] == "setShared" && v["app"]["key"] == "web:ans:w1"
    });
    assert_eq!(said["app"]["value"]["ok"], false);
    let why = said["app"]["value"]["error"].as_str().unwrap();
    assert!(why.contains("browser.reload"), "{why}");
}

/// A circle stands beside the part the page reports, and opens its thread; a resolved thread has none, and the bar counts
/// the ones whose part is gone.
#[test]
fn circles_follow_the_page_and_open_their_thread() {
    let marks = json!([on_page("T-1", CART, "open"), on_page("T-2", CART, "open"), on_page("T-3", CART, "resolved")]);
    let (mut app, calls) = page_beside(Some(CART), &["api"], &[], marks);
    loaded(&mut app);
    let q = asked(&mut app, "marks", "");
    assert_eq!(q["marks"].as_array().unwrap().len(), 2, "{q}");
    let at = |y: u32| json!({ "marks": [{ "as": "same", "box": { "x": 100, "y": y, "w": 80, "h": 30 } }, { "as": "gone", "box": null }] });
    page_answers(&mut app, &q, at(100));
    let circle = "label:1 comment, begun by T-1";
    app.wait_for(circle).unwrap();
    app.wait_for("text:1 not on this page now").unwrap();
    for gone in ["T-2", "T-3"] {
        assert!(app.screen().id(&format!("label:1 comment, begun by {gone}")).is_err(), "{gone} has a circle");
    }
    let first = common::rect(&app, circle);
    assert!((first.x - 184.0).abs() <= 2.0, "{first:?}");
    page_answers(&mut app, &q, at(200));
    app.wait(Duration::from_millis(100)).unwrap();
    let second = common::rect(&app, circle);
    assert!((second.y - first.y - 100.0).abs() <= 2.0, "{first:?} then {second:?}");

    app.press(circle).unwrap();
    wait_call(&mut app, &calls, |v| {
        v["app"]["ask"] == "open" && v["app"]["thread"] == "T-1" && v["app"]["session"] == "s-api"
    });
    app.press("text:Hide circles").unwrap();
    app.wait_for_gone(circle, GONE).unwrap();
    app.wait_for("text:Show circles").unwrap();
}
