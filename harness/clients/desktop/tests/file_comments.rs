//! Commenting on a file in the Files extension's File tab (`harness/extensions/views/files/views/comment.tsx`), as the
//! old ADE took one: the + beside the line numbers (hover, press, drag, release), alt+m on the caret's line, and
//! Comment at a selection in the Markdown preview. Each opens the app's box with `threads` (decision 0217), and a
//! thread's circle shows beside its line. On a picture a press takes the place (decision 0227). An app with no `threads` is tested in `extensions/views/files/test`.
//!
//! What the headless harness cannot drive, and how these tests stand in for it:
//! - `hover(selector)` puts the mouse at the middle of a view only, and `drag` is a finger (touches, `onPressDown`),
//!   never the mouse's `onMouseMove` with `pressedButton` nor `onMouseUp`: the column's mouse events are dispatched
//!   to it here (`EngineControl::dispatch_event`) as nsh-platform-windows' `input.rs` sends them (`hover`,
//!   `mouse_moved`, `onMouseUp`), each at a line's height.
//! - No step selects text in a `TextView`: the preview's selection is the platform's `onSelectionChange` event
//!   (`text`, `start`, `bounds`), dispatched to the views around the paragraph (the TextView's root hears it).

use crate::common;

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
    here().join("../../extensions/views/files")
}

/// What the fake node holds (path -> text) and every call the view made.
#[derive(Default)]
struct Disk {
    files: Vec<(String, String)>,
    /// What `threads.of` lists.
    marks: Vec<Value>,
    /// What `threads.picture` answers.
    picture: Value,
    calls: Vec<Value>,
    /// The session in front is stopped: its tab is a stand-in, and no agent runs.
    stopped: bool,
}

/// The session in `ROOT`, running.
fn tab() -> Value {
    json!({ "terminal": SESSION, "name": "api", "command": "claude", "cwd": ROOT, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent", "run": "claude", "branch": "main" })
}

/// What the app tells a view (`app.state`).
fn state(focused: Value, tabs: Value) -> Value {
    // The session's pane beside the file's, told with it.
    let panes = if focused.is_null() {
        json!([])
    } else {
        json!([{ "id": "p1", "tab": "t1", "kind": "terminal", "title": "api", "session": "api", "items": [], "focused": false }])
    };
    json!({ "focused": focused, "tabs": tabs, "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": {}, "desk": { "folders": [], "tabs": [], "panes": panes, "sessions": [{ "id": "api", "sessionId": "s-api", "name": "api", "dir": ROOT, "machine": orrery_app::machines::LOCAL, "running": tabs != json!([]) }] } })
}

/// The shell says which session is in front: a stopped one, a stand-in with no terminal among the tabs.
fn stopped_in_front(app: &mut Headless) {
    let mut front = tab();
    front["terminal"] = json!("session:api");
    front["state"] = json!("exited");
    app.send_host_event("app.state", state(front, json!([])))
        .unwrap();
}

/// The view `entry` of Files as the desktop window loads it (`window` and `desktop` set), a session running in
/// `ROOT`, its host answered from `disk` (`files_changes.rs`'s helper, trimmed to what a file tab reads).
fn files_view(entry: &str, disk: Arc<Mutex<Disk>>, props: Value) -> Headless {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let tab = tab();
    let calls = Arc::clone(&disk);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        let (marks, picture, stopped) = {
            let mut disk = calls.lock().unwrap();
            disk.calls.push(json!({ "app": d }));
            (disk.marks.clone(), disk.picture.clone(), disk.stopped)
        };
        match d["op"].as_str().unwrap_or_default() {
            // The sessions come after the views (`stopped_in_front`), as when the app opens.
            "state" if stopped => call.resolve(state(Value::Null, json!([]))),
            "state" => call.resolve(state(tab.clone(), json!([tab]))),
            "threads" if d["ask"] == "of" => {
                call.resolve(json!({ "session": d["session"], "marks": marks }))
            }
            "threads" if d["ask"] == "picture" => call.resolve(picture),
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
    file_tab_with(name, text, Vec::new())
}

/// The same, the session having the threads `marks`.
fn file_tab_with(name: &str, text: &str, marks: Vec<Value>) -> (Arc<Mutex<Disk>>, Headless) {
    let path = format!(r"{ROOT}\docs\{name}");
    let disk = Arc::new(Mutex::new(Disk {
        files: vec![(path.clone(), text.to_owned())],
        marks,
        ..Disk::default()
    }));
    let app = files_view("views/file.tsx", Arc::clone(&disk), pane(&path, name));
    (disk, app)
}

/// The Files pane's own props (`__pane`, decision 0184): its one item is the file, shown.
fn pane(path: &str, name: &str) -> Value {
    json!({ "__pane": { "id": "ed", "tab": "t1", "kind": "files:editor", "title": "Files", "items": [{ "id": path, "title": name, "props": { "path": path, "root": ROOT, "at": 1 } }], "item": path, "shown": true } })
}

/// One of the person's threads on `docs/<name>`, on the line `quote`.
fn mark(name: &str, thread: &str, quote: &str) -> Value {
    let you = json!({ "kind": "person", "label": "You", "face": "YO", "tone": 0 });
    json!({
        "thread": thread,
        "place": { "file": format!("docs/{name}"), "lines": [2, 2], "side": "new", "quote": quote },
        "state": "open", "comments": 1, "toSend": 1, "by": you,
        "words": [{ "by": you, "at": 1_700_000_000_000_u64, "text": "Rename it", "sent": false }]
    })
}

/// The `threads` calls of one kind (`ask`) the view made.
fn asks(disk: &Arc<Mutex<Disk>>, ask: &str) -> Vec<Value> {
    disk.lock()
        .unwrap()
        .calls
        .iter()
        .map(|c| c["app"].clone())
        .filter(|a| a["op"] == "threads" && a["ask"] == ask)
        .collect()
}

/// The first such call (or a panic after two seconds): the only one there is.
fn wait_ask(app: &mut Headless, disk: &Arc<Mutex<Disk>>, ask: &str) -> Value {
    for _ in 0..20 {
        let mut all = asks(disk, ask);
        if !all.is_empty() {
            assert_eq!(all.len(), 1, "asked once: {all:?}");
            return all.remove(0);
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!("no `threads` `{ask}`: {:?}", disk.lock().unwrap().calls);
}

const LINES: &str = "alpha\nbravo\ncharlie\ndelta\necho\n";

/// `notes.md` (`LINES`) shown as its source: the Editor with the column beside it.
fn source(marks: Vec<Value>) -> (Arc<Mutex<Disk>>, Headless) {
    let (disk, mut app) = file_tab_with("notes.md", LINES, marks);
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
    let (_disk, mut app) = source(Vec::new());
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

/// Press on line 2, drag to line 4, release: the app's box for lines 2 to 4, where the pointer is, with the lines' own
/// text and what stands around them, for the session in the file's folder.
#[test]
fn a_drag_over_lines_opens_the_apps_box_on_them() {
    let (disk, mut app) = source(Vec::new());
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
    assert!(asks(&disk, "write").is_empty(), "asked before the release");
    let y4 = line_y(&app, 4);
    mouse(&mut app, EventKind::MouseUp, 4, None, left);
    let w = wait_ask(&mut app, &disk, "write");
    assert_eq!(w["session"], "s-api");
    assert_eq!(
        w["place"],
        json!({ "file": "docs/notes.md", "lines": [2, 4], "side": "new", "quote": "bravo\ncharlie\ndelta", "before": "alpha", "after": "echo\n" })
    );
    let y = w["at"]["y"].as_f64().unwrap() as f32;
    assert!((y - y4).abs() < 1.0, "at the release: {y}, line 4 at {y4}");
    // No dialog of its own, and nothing for Review's queue.
    assert!(!app.shows("Add"));
    assert!(
        !disk
            .lock()
            .unwrap()
            .calls
            .iter()
            .any(|c| c["app"]["op"] == "run")
    );
}

/// alt+m comments on the caret's line.
#[test]
fn alt_m_comments_on_the_caret_line() {
    let (disk, mut app) = source(Vec::new());
    // The caret to line 3 the app's own way: ctrl+g, 3, enter.
    app.press_key("ctrl+g").unwrap();
    app.type_text("label:Go to a line", "3").unwrap();
    app.submit("label:Go to a line").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.press_key("alt+m").unwrap();
    let w = wait_ask(&mut app, &disk, "write");
    assert_eq!(w["place"]["lines"], json!([3, 3]));
    assert_eq!(w["place"]["quote"], "charlie");
}

/// A thread's circle shows in the +'s place on its line, found again where the text moved; a press on it floats its
/// words, and Reply there opens the app's card. Another line still has its +.
#[test]
fn a_threads_circle_is_on_its_line_and_opens_its_words() {
    let you = json!({ "kind": "person", "label": "You", "face": "YO", "tone": 0 });
    let mark = json!({
        "thread": "th-1",
        "place": { "file": "docs/notes.md", "lines": [2, 2], "side": "new", "quote": "charlie", "before": "bravo", "after": "delta" },
        "state": "open", "comments": 7, "toSend": 1, "by": you,
        "words": [{ "by": you, "at": 1_700_000_000_000_u64, "text": "Rename it", "sent": false }]
    });
    let (disk, mut app) = source(vec![mark]);
    assert_eq!(asks(&disk, "of").len(), 1, "asked once");
    mouse(&mut app, EventKind::MouseEnter, 2, None, None);
    mouse(&mut app, EventKind::MouseMove, 2, None, None);
    app.wait_for_within("text:+", Duration::from_secs(2))
        .unwrap();
    // Written on line 2, its text is on line 3 now.
    mouse(&mut app, EventKind::MouseMove, 3, None, None);
    app.wait_for_within("text:7", Duration::from_secs(2))
        .unwrap();
    assert!(!app.shows("+"), "the circle is in the +'s place");
    let c = rect(&app, COLUMN);
    let y3 = line_y(&app, 3);
    app.press_at(COLUMN, point(Points(c.w / 2.0), Points(y3 - c.y)))
        .unwrap();
    mouse(
        &mut app,
        EventKind::MouseUp,
        3,
        None,
        Some(MouseButton::Left),
    );
    app.wait_for("text:Rename it").unwrap();
    assert!(app.shows("moved from line 2"));
    assert!(
        asks(&disk, "write").is_empty(),
        "a press on the circle writes nothing"
    );
    app.press("text:Reply").unwrap();
    assert_eq!(wait_ask(&mut app, &disk, "open")["thread"], "th-1");
    app.wait_for_gone("text:Rename it", Duration::from_secs(2))
        .unwrap();
}

/// A thread whose lines are gone is counted over the file; a press asks for the session's list.
#[test]
fn a_thread_that_stands_nowhere_now_is_counted_over_the_file() {
    let (disk, mut app) = source(vec![
        mark("notes.md", "th-1", "charlie"),
        mark("notes.md", "th-2", "vanished line"),
    ]);
    app.wait_for("text:1 comment cannot be found here now")
        .unwrap();
    app.press("text:1 comment cannot be found here now")
        .unwrap();
    let open = wait_ask(&mut app, &disk, "open");
    assert_eq!(open["session"], "s-api");
    assert!(open["thread"].is_null(), "the list, not a card: {open}");
}

/// `docs\login.png`, 200 by 100, open in the File tab, its session having the threads `marks`.
fn picture_tab(marks: Vec<Value>) -> (Arc<Mutex<Disk>>, Headless) {
    const SRC: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let path = format!(r"{ROOT}\docs\login.png");
    let disk = Arc::new(Mutex::new(Disk {
        marks,
        picture: json!({ "id": "now", "src": SRC, "width": 200, "height": 100, "file": "app/docs/login.png", "kept": false, "session": "s-api" }),
        ..Disk::default()
    }));
    let app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        pane(&path, "login.png"),
    );
    (disk, app)
}

/// One of the person's threads on a spot of that picture, while it was the picture `id`. Its file has the name the app
/// gave with the picture, which the view cannot work out from the path.
fn pin(thread: &str, id: &str, n: u32) -> Value {
    let mut m = mark("login.png", thread, "");
    m["place"] = json!({ "file": "app/docs/login.png", "picture": { "id": id, "x": 41.2, "y": 18.5, "n": n } });
    m
}

const PICTURE: &str = "id:file-picture";
const MODE: &str = "text:Press a place to comment · to api";

/// The picture pressed at (`x`, `y`), in its own points.
fn press_picture(app: &mut Headless, x: f32, y: f32) {
    app.press_at(PICTURE, point(Points(x), Points(y))).unwrap();
}

/// alt+m, then a press: the app's box for that place in percent. The number it is given shows, its words open with a
/// press, and the next press on the picture asks again, until Esc ends the mode.
#[test]
fn a_press_on_a_picture_opens_the_box_at_its_percent() {
    let (disk, mut app) = picture_tab(Vec::new());
    app.wait_for("text:/200 × 100 px/").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    press_picture(&mut app, 20.0, 20.0);
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(
        asks(&disk, "write").is_empty(),
        "a press with the mode off asks nothing"
    );
    app.press_key("alt+m").unwrap();
    app.wait_for(MODE).unwrap();
    press_picture(&mut app, 82.4, 18.5);
    let w = wait_ask(&mut app, &disk, "write");
    assert_eq!(w["session"], "s-api");
    assert_eq!(
        w["place"],
        json!({ "file": format!(r"{ROOT}\docs\login.png"), "picture": { "id": "now", "x": 41.2, "y": 18.5 } })
    );
    app.send_host_event(
        "app.threads",
        json!({ "session": "s-api", "marks": [pin("th-1", "now", 1)], "gone": [] }),
    )
    .unwrap();
    app.wait_for("label:/Number 1, 1 comment/").unwrap();
    assert!(app.shows("Done"), "the mode stays on");
    press_picture(&mut app, 100.4, 90.2);
    app.wait(Duration::from_millis(300)).unwrap();
    let all = asks(&disk, "write");
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(
        all[1]["place"]["picture"],
        json!({ "id": "now", "x": 50.2, "y": 90.2 })
    );
    app.press("label:/Number 1, 1 comment/").unwrap();
    app.wait_for("text:Rename it").unwrap();
    // The words first, then the mode.
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Rename it", Duration::from_secs(2))
        .unwrap();
    assert!(app.shows("Done"), "the first Esc closes the words only");
    app.press_key("escape").unwrap();
    app.wait_for_gone(MODE, Duration::from_secs(2)).unwrap();
    press_picture(&mut app, 20.0, 20.0);
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(
        asks(&disk, "write").len(),
        2,
        "nothing asked after the mode"
    );
}

/// The file holds another picture than the one commented on: no number is drawn, and a line opens the session's list.
#[test]
fn a_picture_that_changed_says_how_many_comments_are_on_the_earlier_one() {
    let (disk, mut app) = picture_tab(vec![
        pin("th-1", "before", 1),
        pin("th-2", "before", 2),
        pin("th-3", "now", 1),
    ]);
    app.wait_for("text:2 comments cannot be found here now")
        .unwrap();
    app.wait_for("label:/Number 1, 1 comment/").unwrap();
    assert!(app.screen().id("label:/Number 2, 1 comment/").is_err());
    app.press("text:2 comments cannot be found here now")
        .unwrap();
    let open = wait_ask(&mut app, &disk, "open");
    assert_eq!(open["session"], "s-api");
    assert!(open["thread"].is_null(), "the list, not a card: {open}");
}

/// A stopped session in front has no terminal among the agents: its threads show and it takes a comment all the same.
#[test]
fn a_stopped_session_in_front_shows_its_threads_and_takes_a_comment() {
    let path = format!(r"{ROOT}\docs\notes.md");
    let disk = Arc::new(Mutex::new(Disk {
        files: vec![(path.clone(), LINES.to_owned())],
        marks: vec![mark("notes.md", "th-2", "vanished line")],
        stopped: true,
        ..Disk::default()
    }));
    // As after a restart: the file is restored by its path alone, so its folder is the one of the session in front.
    let mut props = pane(&path, "notes.md");
    props["__pane"]["items"][0]
        .as_object_mut()
        .unwrap()
        .remove("props");
    let mut app = files_view("views/file.tsx", Arc::clone(&disk), props);
    app.wait_for("text:Source").unwrap();
    stopped_in_front(&mut app);
    app.press("text:Source").unwrap();
    app.wait_for("text:1 comment cannot be found here now")
        .unwrap();
    assert_eq!(asks(&disk, "of")[0]["session"], "s-api");
    app.press_key("ctrl+g").unwrap();
    app.type_text("label:Go to a line", "3").unwrap();
    app.submit("label:Go to a line").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.press_key("alt+m").unwrap();
    assert_eq!(wait_ask(&mut app, &disk, "write")["session"], "s-api");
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

/// Text selected in a preview block shows Comment at it; Comment opens the app's box on the block's lines.
#[test]
fn a_selection_in_the_preview_comments_on_its_block() {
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
    let w = wait_ask(&mut app, &disk, "write");
    assert_eq!(
        w["place"],
        json!({ "file": "docs/plan.md", "lines": [3, 3], "side": "new", "quote": "Ship the *parser* first.", "before": "# Plan\n" })
    );
}
