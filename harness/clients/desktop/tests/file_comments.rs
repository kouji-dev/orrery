//! Commenting on a file in the Files extension's File tab (`harness/extensions/views/files/views/comment.tsx`), as the
//! old ADE took one: the + beside the line numbers (hover, press, drag, release: the dialog), alt+m on the caret's
//! line, and Comment at a selection in the Markdown preview. A comment goes to Review with
//! `run("review.comment", [session, path, where, text])`.
//!
//! What the headless harness cannot drive, and how these tests stand in for it:
//! - `hover(selector)` puts the mouse at the middle of a view only, and `drag` is a finger (touches, `onPressDown`),
//!   never the mouse's `onMouseMove` with `pressedButton` nor `onMouseUp`: the column's mouse events are dispatched
//!   to it here (`EngineControl::dispatch_event`) as nsh-platform-windows' `input.rs` sends them (`hover`,
//!   `mouse_moved`, `onMouseUp`), each at a line's height.
//! - No step selects text in a `TextView`: the preview's selection is the platform's `onSelectionChange` event
//!   (`text`, `start`, `bounds`), dispatched to the views around the paragraph (the TextView's root hears it).

mod common;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_core::{
    Bounds, EventKind, EventPayload, MouseButton, MouseEvent, NodeId, PayloadValue, Points, Size,
    geometry::point,
};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// The agent's folder, as the dev home's sessions write it: backslashes.
const ROOT: &str = r"C:\p\shop";
/// The session running there (`terminal` of the focused tab).
const SESSION: &str = "t-01";
/// The column beside the Editor's line numbers.
const COLUMN: &str = "label:Comment on lines: press + beside a line, drag over more, release";

fn files_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/views/files")
}

/// What the fake node holds (path -> text) and every call the view made.
#[derive(Default)]
struct Disk {
    files: Vec<(String, String)>,
    calls: Vec<Value>,
}

/// The view `entry` of Files as the desktop window loads it (`window` and `desktop` set), a session running in
/// `ROOT`, its host answered from `disk` (`files_changes.rs`'s helper, trimmed to what a file tab reads).
fn files_view(entry: &str, disk: Arc<Mutex<Disk>>, props: Value) -> Headless {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let tab = json!({ "terminal": SESSION, "name": "api", "command": "claude", "cwd": ROOT, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent", "run": "claude", "branch": "main" });
    let calls = Arc::clone(&disk);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        calls.lock().unwrap().calls.push(json!({ "app": d }));
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": {} })),
            "props" => call.resolve(props.clone()),
            _ => call.resolve(Value::Null),
        }
    });
    let d2 = Arc::clone(&disk);
    channel.handle("orrery.view", move |call| {
        let r = call.data().clone();
        let mut disk = d2.lock().unwrap();
        disk.calls.push(r.clone());
        let path = r["path"].as_str().unwrap_or_default().to_owned();
        let answer = match r["t"].as_str().unwrap_or_default() {
            "view.read" => disk
                .files
                .iter()
                .find(|(p, _)| *p == path)
                .map(|(_, t)| json!({ "text": t }))
                .ok_or(format!("could not read `{path}`")),
            "view.watch" => Ok(json!({ "watch": "w-1" })),
            // No git here: nothing to compare with, so a Markdown file opens on its preview.
            "view.exec" => Ok(json!({ "code": 1, "stdout": "", "stderr": "", "truncated": false })),
            _ => Ok(Value::Null),
        };
        drop(disk);
        match answer {
            Ok(v) => call.resolve(v),
            Err(e) => call.reply(Err(json!({ "error": e }).to_string())),
        }
    });
    let bundle = orrery_app::bundles::view(&files_dir(), entry).expect("the Files view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(480.0), Points(600.0));
    Headless::start(config).expect("the Files view starts")
}

/// `docs\<name>` holding `text`, open in the File tab.
fn file_tab(name: &str, text: &str) -> (Arc<Mutex<Disk>>, Headless) {
    let path = format!(r"{ROOT}\docs\{name}");
    let disk = Arc::new(Mutex::new(Disk {
        files: vec![(path.clone(), text.to_owned())],
        ..Disk::default()
    }));
    let app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        // The Files pane's own props (`__pane`, decision 0184): its one item is the file, shown.
        json!({ "__pane": { "id": "ed", "tab": "t1", "kind": "files:editor", "title": "Files", "items": [{ "id": path, "title": name, "props": { "path": path, "root": ROOT, "at": 1 } }], "item": path, "shown": true } }),
    );
    (disk, app)
}

/// The `run` calls the view made: `[name, args]`.
fn runs(disk: &Arc<Mutex<Disk>>) -> Vec<Value> {
    disk.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c["app"]["op"] == "run")
        .map(|c| json!([c["app"]["name"], c["app"]["args"]]))
        .collect()
}

/// The `run` calls once one came (or after two seconds).
fn wait_run(app: &mut Headless, disk: &Arc<Mutex<Disk>>) -> Vec<Value> {
    for _ in 0..20 {
        let r = runs(disk);
        if !r.is_empty() {
            return r;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    runs(disk)
}

const LINES: &str = "alpha\nbravo\ncharlie\ndelta\necho\n";

/// `notes.md` (`LINES`) shown as its source: the Editor with the column beside it.
fn source() -> (Arc<Mutex<Disk>>, Headless) {
    let (disk, mut app) = file_tab("notes.md", LINES);
    // A Markdown file opens on its preview (decision 0168): its source is one press away.
    app.wait_for("text:Source").unwrap();
    app.press("text:Source").unwrap();
    app.wait_for("text:bravo").unwrap();
    app.wait_for(COLUMN).unwrap();
    // The Editor measures where it is after its layout.
    app.wait(Duration::from_millis(300)).unwrap();
    (disk, app)
}

/// The middle height of line `n` (its number in the gutter), in the root view's points.
fn line_y(app: &Headless, n: u32) -> f32 {
    let r = rect(app, &format!("text:{n}"));
    r.y + r.h / 2.0
}

/// The mouse at line `n`'s height over the column, as the window's backend reports it: `kind`, the button `held`
/// down, the one `released` (`onMouseUp`).
fn mouse(
    app: &mut Headless,
    kind: EventKind,
    n: u32,
    held: Option<MouseButton>,
    released: Option<MouseButton>,
) {
    let column: NodeId = app.screen().id(COLUMN).unwrap();
    let c = rect(app, COLUMN);
    let y = line_y(app, n);
    let mut e = MouseEvent::new(
        point(Points(c.w / 2.0), Points(y - c.y)),
        point(Points(c.x + c.w / 2.0), Points(y)),
        Default::default(),
        held,
    );
    e.button = released;
    app.engine()
        .control()
        .dispatch_event(column, kind, EventPayload::Mouse(e));
    app.settle();
}

/// The pointer over the column shows a + on the line it is over, once the Editor said where its lines are (a turn
/// after the pointer came, with no further move: the bug seen in the window was a + that never came).
#[test]
fn hovering_the_column_shows_a_plus_on_the_line() {
    let (_disk, mut app) = source();
    assert!(!app.shows("+"), "a + before the pointer came");
    mouse(&mut app, EventKind::MouseEnter, 2, None, None);
    mouse(&mut app, EventKind::MouseMove, 2, None, None);
    app.wait_for_within("text:+", Duration::from_secs(2))
        .unwrap();
    let plus = rect(&app, "text:+");
    let y = line_y(&app, 2);
    assert!(
        plus.y <= y && y <= plus.y + plus.h,
        "the + is not on line 2: {plus:?}, line 2 at {y}"
    );
    // Leaving takes it away.
    mouse(&mut app, EventKind::MouseLeave, 2, None, None);
    app.wait_for_gone("text:+", Duration::from_secs(2)).unwrap();
}

/// Press on line 2, drag to line 4, release: the dialog for lines 2-4; a note added goes to Review with the session,
/// the path in the folder, the lines and the note; the lines keep their mark.
#[test]
fn a_drag_over_lines_opens_the_dialog_and_add_sends_it_to_review() {
    let (disk, mut app) = source();
    mouse(&mut app, EventKind::MouseEnter, 2, None, None);
    mouse(&mut app, EventKind::MouseMove, 2, None, None);
    app.wait_for_within("text:+", Duration::from_secs(2))
        .unwrap();
    let c = rect(&app, COLUMN);
    let y2 = line_y(&app, 2);
    app.press_at(COLUMN, point(Points(c.w / 2.0), Points(y2 - c.y)))
        .unwrap();
    let left = Some(MouseButton::Left);
    mouse(&mut app, EventKind::MouseMove, 3, left, None);
    mouse(&mut app, EventKind::MouseMove, 4, left, None);
    mouse(&mut app, EventKind::MouseUp, 4, None, left);
    app.wait_for("text:Comment on notes.md · lines 2-4")
        .unwrap();
    assert!(runs(&disk).is_empty(), "sent before Add");
    app.type_text("label:Comment on lines 2-4", "Say why")
        .unwrap();
    app.press("text:Add").unwrap();
    let r = wait_run(&mut app, &disk);
    assert_eq!(
        r,
        vec![json!([
            "review.comment",
            [SESSION, "docs/notes.md", "lines 2-4", "Say why"]
        ])]
    );
    app.wait_for_gone(
        "text:Comment on notes.md · lines 2-4",
        Duration::from_secs(2),
    )
    .unwrap();
    // The mark: the preview's block holding the lines says so (the Editor's gutter bar is a decoration of nsh's,
    // which the headless screen draws as a plain strip).
    // The preview is hidden while Source shows alone: Both shows it beside.
    app.press("text:Both").unwrap();
    app.wait_for("label:Commented · lines 2-4").unwrap();
}

/// alt+m comments on the caret's line; esc closes the dialog and sends nothing; enter adds.
#[test]
fn alt_m_comments_on_the_caret_line_esc_cancels_enter_adds() {
    let (disk, mut app) = source();
    // The caret to line 3 the app's own way: ctrl+g, 3, enter.
    app.press_key("ctrl+g").unwrap();
    app.type_text("label:Go to a line", "3").unwrap();
    app.submit("label:Go to a line").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.press_key("alt+m").unwrap();
    app.wait_for("text:Comment on notes.md · line 3").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Comment on notes.md · line 3", Duration::from_secs(2))
        .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(
        runs(&disk).is_empty(),
        "esc sent the comment: {:?}",
        runs(&disk)
    );
    app.press_key("alt+m").unwrap();
    app.wait_for("text:Comment on notes.md · line 3").unwrap();
    app.type_text("label:Comment on line 3", "Rename it")
        .unwrap();
    app.submit("label:Comment on line 3").unwrap();
    let r = wait_run(&mut app, &disk);
    assert_eq!(
        r,
        vec![json!([
            "review.comment",
            [SESSION, "docs/notes.md", "line 3", "Rename it"]
        ])]
    );
}

/// The views from `id` up to the root, innermost first.
fn ancestors(app: &Headless, id: NodeId) -> Vec<NodeId> {
    let parents: HashMap<NodeId, NodeId> = app
        .screen()
        .layout_nodes()
        .into_iter()
        .map(|n| (n.id, n.parent))
        .collect();
    let mut out = vec![id];
    let mut at = id;
    while let Some(&p) = parents.get(&at) {
        if p == at || out.contains(&p) {
            break;
        }
        out.push(p);
        at = p;
    }
    out
}

/// Text selected in a preview block shows Comment at it; Comment opens the dialog for the block's lines, the
/// selection quoted; Add sends the quote first, then the note; the block keeps a mark.
#[test]
fn a_selection_in_the_preview_comments_on_its_block_quoting_it() {
    let (disk, mut app) = file_tab("plan.md", "# Plan\n\nShip the *parser* first.\n");
    // The preview's paragraph (the source line reads `*parser*`).
    let paragraph = "text:Ship the parser first.";
    app.wait_for(paragraph).unwrap();
    assert!(!app.shows("Comment on selection"));
    let text: NodeId = app.screen().id(paragraph).unwrap();
    let selection = EventPayload::Map(vec![
        ("text", PayloadValue::Str("parser".into())),
        ("start", PayloadValue::Number(9.0)),
        (
            "bounds",
            PayloadValue::Bounds(Bounds::new(
                point(Points(60.0), Points(0.0)),
                Size::new(Points(44.0), Points(20.0)),
            )),
        ),
    ]);
    for id in ancestors(&app, text) {
        app.engine()
            .control()
            .dispatch_event(id, EventKind::SelectionChange, selection.clone());
    }
    app.settle();
    app.wait_for("label:Comment on selection").unwrap();
    app.press("label:Comment on selection").unwrap();
    app.wait_for("text:Comment on plan.md · line 3").unwrap();
    assert!(
        app.shows("“parser”"),
        "the quote is missing: {}",
        app.screen().texts().join(" | ")
    );
    app.type_text("label:Comment on line 3", "Not yet").unwrap();
    app.press("text:Add").unwrap();
    let r = wait_run(&mut app, &disk);
    assert_eq!(
        r,
        vec![json!([
            "review.comment",
            [SESSION, "docs/plan.md", "line 3", "> parser\nNot yet"]
        ])]
    );
    app.wait_for("label:Commented · line 3").unwrap();
}
