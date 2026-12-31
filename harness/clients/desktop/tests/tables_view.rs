//! The Tables extension's view (`harness/extensions/views/tables`), headless with the desktop's params, given its file
//! as the Files pane gives it to a viewer (decision 0212) and its `view.*` calls answered here as a node would. The
//! parser's own rules are in the extension's `test/csv.test.ts`; how long a big file takes is measured by hand, in a
//! release build.

mod common;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_core::{Point, Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

const PATH: &str = r"C:\p\shop\price-list.csv";
const OTHER: &str = r"C:\p\shop\other.csv";
const HEIGHT: f32 = 600.0;

/// The file on disk (none: deleted), and every call the view made.
#[derive(Default)]
struct Node {
    text: Option<String>,
    calls: Vec<Value>,
}
type Disk = Arc<Mutex<Node>>;

/// What the pane gives its viewer: the file, at `line` when one is asked for (`at`: which ask this is).
fn given(line: Option<u32>, at: u32) -> Value {
    file(PATH, line, at)
}

fn file(path: &str, line: Option<u32>, at: u32) -> Value {
    json!({
        "file": { "path": path, "root": r"C:\p\shop", "line": line, "at": at },
        "__pane": { "id": "ed", "tab": "t1", "kind": "files:editor", "title": "Files", "items": [{ "id": PATH, "title": "price-list.csv" }, { "id": OTHER, "title": "other.csv" }], "item": path, "shown": true },
    })
}

fn table(text: &str, props: Value) -> (Disk, Headless) {
    let disk = Arc::new(Mutex::new(Node {
        text: Some(text.to_owned()),
        calls: Vec::new(),
    }));
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let asked = Arc::clone(&disk);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        let op = d["op"].as_str().unwrap_or_default().to_owned();
        asked.lock().unwrap().calls.push(d);
        match op.as_str() {
            "state" => call.resolve(json!({ "focused": null, "tabs": [], "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": {} })),
            "props" => call.resolve(props.clone()),
            _ => call.resolve(Value::Null),
        }
    });
    let read = Arc::clone(&disk);
    channel.handle("orrery.view", move |call| {
        let d = call.data().clone();
        let t = d["t"].as_str().unwrap_or_default().to_owned();
        let mut node = read.lock().unwrap();
        node.calls.push(d);
        let text = node.text.clone();
        drop(node);
        match (t.as_str(), text) {
            ("view.read", Some(text)) => call.resolve(json!({ "text": text })),
            ("view.read", None) => call.reply(Err(json!({ "error": format!("could not read `{PATH}`: check it exists"), "code": "missing" }).to_string())),
            ("view.watch", _) => call.resolve(json!({ "watch": "w-1" })),
            _ => call.resolve(Value::Null),
        }
    });
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/views/tables");
    let bundle =
        orrery_app::bundles::view(&dir, "views/table.tsx").expect("the Tables view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(800.0), Points(HEIGHT));
    config.environment.os = nsh_core::platform::Os::Windows;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    (
        disk,
        Headless::start(config).expect("the Tables view starts"),
    )
}

/// `sku,name,price` and `rows` rows, `name-0` on line 2.
fn list(rows: usize) -> String {
    let mut text = "sku,name,price\n".to_owned();
    for i in 0..rows {
        text += &format!("SH-{i},name-{i},{i}.50\n");
    }
    text
}

fn calls(disk: &Disk, t: &str) -> usize {
    let node = disk.lock().unwrap();
    node.calls.iter().filter(|c| c["t"] == t).count()
}

/// The texts put on the clipboard, through the app.
fn copied(disk: &Disk) -> Vec<Value> {
    let node = disk.lock().unwrap();
    node.calls
        .iter()
        .filter(|c| c["op"] == "run" && c["name"] == "clipboard")
        .map(|c| c["args"][0].clone())
        .collect()
}

fn in_view(app: &Headless, selector: &str) {
    let r = rect(app, selector);
    assert!(
        r.y >= 0.0 && r.y + r.h <= HEIGHT,
        "{selector} is out of view: {r:?}"
    );
}

#[test]
fn a_big_file_shows_its_first_rows_and_makes_only_those_in_view() {
    let (disk, mut app) = table(&list(50_000), given(None, 1));
    app.wait_for("text:name-0").unwrap();
    app.wait_for("text:50000 rows · 3 columns").unwrap();
    let made = |app: &Headless| {
        let texts = app.screen().texts();
        texts.iter().filter(|t| t.starts_with("name-")).count()
    };
    assert!((10..200).contains(&made(&app)), "{} rows made", made(&app));

    // To the last row by the keys, in the name's column (the line's number and the sku are before it).
    for key in ["down", "right", "right", "ctrl+end"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("text:name-49999").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    in_view(&app, "text:name-49999");
    assert!(made(&app) < 200, "{} rows made", made(&app));
    app.press_key("ctrl+c").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(copied(&disk), [json!("name-49999")]);

    assert_eq!(calls(&disk, "view.read"), 1, "one read");
    assert_eq!(calls(&disk, "view.watch"), 1, "one watch");
    assert_eq!(calls(&disk, "view.exec"), 0, "no git");
}

#[test]
fn a_line_from_search_is_in_view() {
    // Past the rows found first, so it waits for the rest.
    let (_disk, mut app) = table(&list(5_000), given(Some(4_000), 1));
    app.wait_for("text:name-3998").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    in_view(&app, "text:name-3998");
    in_view(&app, "text:4000");

    app.send_host_event("tab.props", given(Some(100), 2))
        .unwrap();
    app.wait_for("text:name-98").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    in_view(&app, "text:name-98");
}

#[test]
fn a_change_on_disk_keeps_the_row_and_a_deleted_file_says_so() {
    let (disk, mut app) = table(&list(500), given(None, 1));
    app.wait_for("text:500 rows · 3 columns").unwrap();
    app.wheel("text:name-3", Point::new(Points(0.0), Points(2800.0)))
        .unwrap();
    app.wait_for("text:name-110").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    let before = rect(&app, "text:name-110");
    in_view(&app, "text:name-110");

    let changed = |app: &mut Headless| {
        app.send_host_event(
            "view.changed",
            json!({ "watch": "w-1", "path": "C:/p/shop/price-list.csv" }),
        )
        .unwrap();
    };
    disk.lock().unwrap().text = Some(list(501).replace("name-110,", "renamed-110,"));
    changed(&mut app);
    app.wait_for("text:renamed-110").unwrap();
    app.wait_for("text:501 rows · 3 columns").unwrap();
    let after = rect(&app, "text:renamed-110");
    assert!(
        (after.y - before.y).abs() < 1.0,
        "the row moved from {before:?} to {after:?}"
    );

    disk.lock().unwrap().text = None;
    changed(&mut app);
    app.wait_for("text:price-list.csv is not there any more.")
        .unwrap();
    app.wait_for("text:Text shows what the last commit held.")
        .unwrap();
    assert_eq!(calls(&disk, "view.read"), 3, "one read a change");
    assert_eq!(calls(&disk, "view.exec"), 0, "no git");
}

/// Each file opens again on the row it was left at, and the line Search asked for is not gone to a second time.
#[test]
fn a_table_shown_again_after_another_is_where_it_was_left() {
    let (_disk, mut app) = table(&list(5_000), given(Some(100), 1));
    app.wait_for("text:name-98").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    app.wheel("text:name-90", Point::new(Points(0.0), Points(2800.0)))
        .unwrap();
    app.wait_for("text:name-190").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    in_view(&app, "text:name-190");
    let left = rect(&app, "text:name-190").y;

    app.send_host_event("tab.props", file(OTHER, None, 2))
        .unwrap();
    app.wait_for("text:name-0").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    in_view(&app, "text:name-0");

    app.send_host_event("tab.props", given(Some(100), 1))
        .unwrap();
    app.wait_for("text:name-190").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    let back = rect(&app, "text:name-190").y;
    // The first row in view is kept, put at the top: up to its height (28) away.
    assert!(
        (back - left).abs() <= 28.0,
        "name-190 was at {left}, is at {back}"
    );
}

/// A line end in a cell is drawn as a sign. Copied, it is a space, as a tab is: pasted in a terminal it runs nothing.
#[test]
fn a_cell_of_two_lines_is_drawn_and_copied_on_one() {
    let (disk, mut app) = table(
        "name\n\"two\nlines\"\n\"cd x\r\nrm\ty\r\"\n",
        given(None, 1),
    );
    app.wait_for("text:two⏎lines").unwrap();
    app.wait_for("text:2 rows · 1 column").unwrap();
    for key in ["down", "right", "ctrl+c", "down", "ctrl+c"] {
        app.press_key(key).unwrap();
    }
    app.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(copied(&disk), [json!("two lines"), json!("cd x rm y ")]);
}
