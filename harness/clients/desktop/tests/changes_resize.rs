//! The border between the Changes dialog's file list and its diff (`extensions/views/changes/views/desktop.tsx`),
//! dragged by the headless driver's finger: the list's width follows, stays in its bounds, and is saved once a drag
//! (`setStored("listWidth")`). At 1100 by 700: the list 360 wide until a drag, then 240 to 780 (the diff keeps 320).

mod common;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::{at, rect};
use nsh_core::{Points, Size, geometry::point};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

type Saves = Arc<Mutex<Vec<Value>>>;

/// The dialog on a repository with one changed file; `kept` is what the app's state holds of an earlier run.
fn dialog(kept: Value) -> (Saves, Headless) {
    let saves = Saves::default();
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let tab = json!({ "terminal": "t-01", "name": "pay", "command": "claude", "cwd": "C:/p/pay", "machine": "this computer", "state": "running", "kind": "agent", "branch": "main" });
    let heard = Arc::clone(&saves);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true }, "settings": {}, "shared": {}, "stored": kept })),
            "props" => call.resolve(json!({})),
            "setStored" => {
                heard.lock().unwrap().push(d);
                call.resolve(Value::Null);
            }
            _ => call.resolve(Value::Null),
        }
    });
    channel.handle("orrery.view", |call| {
        let r = call.data().clone();
        let args: Vec<&str> = r["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let ok = |out: &str| json!({ "code": 0, "stdout": out, "stderr": "", "truncated": false });
        let answer = match r["t"].as_str().unwrap_or_default() {
            "view.exec" => match args.as_slice() {
                [
                    ..,
                    "status",
                    "--porcelain=v1",
                    "-z",
                    "--untracked-files=all",
                ] => ok(" M src/b.ts\0"),
                [.., "diff", "--numstat", "-z"] => ok("3\t0\tsrc/b.ts\0"),
                [.., "symbolic-ref", "--short", "-q", "HEAD"] => ok("main\n"),
                [.., "rev-parse", "--show-toplevel"] => ok("C:/p/pay\n"),
                [.., "cat-file", "-s", _] => ok("100\n"),
                _ => ok(""),
            },
            "view.read" => json!({ "text": "a\nb\n" }),
            "view.list" => json!({ "entries": [] }),
            "view.watch" => json!({ "watch": "w-1" }),
            _ => Value::Null,
        };
        call.resolve(answer);
    });
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/views/changes");
    let mut config = EngineConfig::new(
        orrery_app::bundles::view(&dir, "views/desktop.tsx").expect("the view compiles"),
    );
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(1100.0), Points(700.0));
    config.environment.os = nsh_core::platform::Os::Windows;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    let mut app = Headless::start(config).expect("the view starts");
    app.wait_for("text:1 change").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    (saves, app)
}

/// The border's 7-point band when the list is `list` wide: it lies over the edge, 3 points on each side of its rule.
fn border(app: &Headless, list: f32) -> String {
    let sel = at(app, list - 2.0, 400.0);
    let r = rect(app, &sel);
    assert!(
        (r.w - 7.0).abs() < 0.5 && (r.x - (list - 3.0)).abs() < 1.0,
        "no border at {list}: {r:?}"
    );
    sel
}

fn drag(app: &mut Headless, list: f32, dx: f32) {
    let grip = border(app, list);
    app.drag(&grip, point(Points(dx), Points(0.0))).unwrap();
}

/// The widths saved so far, once there are `n`; a little longer first, so a second write of one drag would show.
fn saved(saves: &Saves, app: &mut Headless, n: usize) -> Vec<Value> {
    let end = Instant::now() + Duration::from_secs(5);
    while saves.lock().unwrap().len() < n {
        assert!(Instant::now() < end, "the width was not saved");
        app.wait(Duration::from_millis(20)).unwrap();
    }
    app.wait(Duration::from_millis(200)).unwrap();
    let all = saves.lock().unwrap();
    assert!(all.iter().all(|s| s["key"] == "listWidth"), "{all:?}");
    all.iter().map(|s| s["value"].clone()).collect()
}

#[test]
fn dragging_the_border_sizes_the_list_within_bounds_and_saves_once_a_drag() {
    let (saves, mut app) = dialog(json!({}));
    drag(&mut app, 360.0, 80.0);
    assert_eq!(saved(&saves, &mut app, 1), [json!(440)]);
    // Far right: the diff keeps 320 points. Far left: the list keeps 240.
    drag(&mut app, 440.0, 900.0);
    assert_eq!(saved(&saves, &mut app, 2), [json!(440), json!(780)]);
    drag(&mut app, 780.0, -900.0);
    assert_eq!(
        saved(&saves, &mut app, 3),
        [json!(440), json!(780), json!(240)]
    );
    border(&app, 240.0);
}

#[test]
fn a_kept_width_is_used_and_one_that_is_not_a_width_is_the_default() {
    let (saves, app) = dialog(json!({ "listWidth": 500 }));
    border(&app, 500.0);
    let (_, app) = dialog(json!({ "listWidth": "wide" }));
    border(&app, 360.0);
    assert!(saves.lock().unwrap().is_empty(), "opening saves nothing");
}
