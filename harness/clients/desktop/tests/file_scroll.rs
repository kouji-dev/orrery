//! A file shown again in the Files extension's File tab (`harness/extensions/views/files/views/file.tsx`) opens where
//! it was left, as the old ADE kept Monaco's view state per file: its scroll and its caret. A line handed over
//! (`open` with a `line`: Search, a comment) wins over that place.
//!
//! The Editor's scroll is not readable from the headless screen: a row's height on screen stands for it (the same
//! row at the same height = the same scroll).

mod common;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

const ROOT: &str = r"C:\p\shop";
const SESSION: &str = "t-01";
const A: &str = r"C:\p\shop\src\a.ts";
const B: &str = r"C:\p\shop\src\b.ts";
const MD: &str = r"C:\p\shop\docs\notes.md";

fn files_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/views/files")
}

/// The Files pane's own props (`__pane`, decision 0184): its items are the open files, `shown` the one in front.
/// Each item is `(path, at, line)`; `files_changes.rs`'s `pane_props`, for more than one file.
fn pane_props(items: &[(&str, u32, Option<u32>)], shown: &str) -> Value {
    let items: Vec<Value> = items
        .iter()
        .map(|(path, at, line)| {
            let mut props = json!({ "path": path, "root": ROOT, "at": at });
            if let Some(l) = line {
                props["line"] = json!(l);
            }
            json!({ "id": path, "title": path.rsplit(['\\', '/']).next().unwrap_or(path), "props": props })
        })
        .collect();
    json!({ "__pane": { "id": "ed", "tab": "t1", "kind": "files:editor", "title": "Files", "items": items, "item": shown, "shown": true } })
}

/// The File tab as the desktop window loads it, `a.ts` (300 rows) open, `b.ts` on disk; `file_comments.rs`'s helper.
fn file_tab() -> Headless {
    let a: String = (1..=300).map(|i| format!("row {i:03}\n")).collect();
    let md: String = (0..120)
        .map(|i| format!("Paragraph {i:03}: some words to read.\n\n"))
        .collect();
    let files: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(vec![
        (A.into(), a),
        (B.into(), "only bravo\n".into()),
        (MD.into(), md),
    ]));
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let tab = json!({ "terminal": SESSION, "name": "api", "command": "claude", "cwd": ROOT, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent", "run": "claude", "branch": "main" });
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": {} })),
            "props" => call.resolve(pane_props(&[(A, 1, None)], A)),
            _ => call.resolve(Value::Null),
        }
    });
    channel.handle("orrery.view", move |call| {
        let r = call.data().clone();
        let path = r["path"].as_str().unwrap_or_default().to_owned();
        let answer = match r["t"].as_str().unwrap_or_default() {
            "view.read" => files
                .lock()
                .unwrap()
                .iter()
                .find(|(p, _)| *p == path)
                .map(|(_, t)| json!({ "text": t }))
                .ok_or(format!("could not read `{path}`")),
            "view.watch" => Ok(json!({ "watch": "w-1" })),
            // No git: nothing to compare with, the file opens on its text.
            "view.exec" => Ok(json!({ "code": 1, "stdout": "", "stderr": "", "truncated": false })),
            _ => Ok(Value::Null),
        };
        match answer {
            Ok(v) => call.resolve(v),
            Err(e) => call.reply(Err(json!({ "error": e }).to_string())),
        }
    });
    let bundle =
        orrery_app::bundles::view(&files_dir(), "views/file.tsx").expect("the Files view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(480.0), Points(600.0));
    let mut app = Headless::start(config).expect("the Files view starts");
    app.wait_for("text:row 001").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app
}

/// Show `path` in the tab, as the tree or Search does (`at` new each time; `line` from 1).
fn open(app: &mut Headless, path: &str, at: u32, line: Option<u32>) {
    // The pane holds the three files, `path` in front: a view hears its pane changed on `tab.props`.
    let items: Vec<(&str, u32, Option<u32>)> = [A, B, MD]
        .into_iter()
        .map(|p| {
            if p == path {
                (p, at, line)
            } else {
                (p, 1, None)
            }
        })
        .collect();
    app.send_host_event("tab.props", pane_props(&items, path))
        .unwrap();
}

/// The caret to line 150 (ctrl+g), then the text scrolled 100 points on from where that put it.
fn leave_on_150(app: &mut Headless) {
    app.press_key("ctrl+g").unwrap();
    app.type_text("label:Go to a line", "150").unwrap();
    app.submit("label:Go to a line").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    // The Editor scrolls itself (no scroll view of nsh's around it): a wheel turned over a row moves it.
    app.wheel(
        "text:row 150",
        nsh_core::geometry::point(Points(0.0), Points(100.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
}

#[test]
fn a_file_shown_again_opens_where_it_was_left() {
    let mut app = file_tab();
    leave_on_150(&mut app);
    let y = rect(&app, "text:row 150").y;
    assert!(app.shows("Ln 150, Col 1"));
    open(&mut app, B, 2, None);
    app.wait_for("text:only bravo").unwrap();
    app.wait_for_gone("text:row 150", Duration::from_secs(2))
        .unwrap();
    open(&mut app, A, 3, None);
    app.wait_for("text:row 150").unwrap();
    // The place is set again after the Editor's next layouts.
    app.wait(Duration::from_millis(400)).unwrap();
    let back = rect(&app, "text:row 150").y;
    assert!(
        (back - y).abs() < 1.0,
        "row 150 was at {y}, is at {back} after showing the file again"
    );
    assert!(
        app.shows("Ln 150, Col 1"),
        "the caret moved: {}",
        app.screen().texts().join(" | ")
    );
}

/// A Markdown file opens on its preview; wheeled down, another file shown, back: the same paragraph at the same height.
#[test]
fn a_markdown_preview_shown_again_is_where_it_was_left() {
    const PARA: &str = "text:Paragraph 012: some words to read.";
    let mut app = file_tab();
    open(&mut app, MD, 2, None);
    app.wait_for("text:Paragraph 001: some words to read.")
        .unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    app.wheel(
        "text:Paragraph 001: some words to read.",
        nsh_core::geometry::point(Points(0.0), Points(300.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    let y = rect(&app, PARA).y;
    open(&mut app, B, 3, None);
    app.wait_for("text:only bravo").unwrap();
    app.wait_for_gone(PARA, Duration::from_secs(2)).unwrap();
    open(&mut app, MD, 4, None);
    app.wait_for(PARA).unwrap();
    // The place is set again after the preview's next layouts.
    app.wait(Duration::from_millis(400)).unwrap();
    let back = rect(&app, PARA).y;
    assert!(
        (back - y).abs() < 1.0,
        "paragraph 12 was at {y}, is at {back} after showing the file again"
    );
}

#[test]
fn a_line_handed_over_wins_over_where_the_file_was_left() {
    let mut app = file_tab();
    leave_on_150(&mut app);
    open(&mut app, B, 2, None);
    app.wait_for("text:only bravo").unwrap();
    open(&mut app, A, 3, Some(20));
    app.wait_for("text:row 020").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert!(
        app.shows("Ln 20, Col 1"),
        "the handed line lost: {}",
        app.screen().texts().join(" | ")
    );
}
