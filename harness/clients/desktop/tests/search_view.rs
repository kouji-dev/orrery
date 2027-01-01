//! Search's desktop view (`extensions/views/search/views/desktop.tsx`): what was found belongs to the session it was
//! searched in, or a Replace for one worktree would act on another's lines.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostCall, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// The app's state with the session of `cwd` in front.
fn state(cwd: &str) -> Value {
    let tab = json!({ "terminal": cwd, "name": cwd, "command": "claude", "cwd": cwd, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent" });
    json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true }, "settings": {}, "shared": {}, "desk": { "folders": [], "tabs": [], "panes": [], "sessions": [] } })
}

/// The view on the session of `C:/p/one`, and its `rg` calls, kept until the test answers them.
fn start() -> (Headless, Arc<Mutex<Vec<HostCall>>>) {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    channel.handle("orrery.app", |call| {
        let answer = match call.data()["op"].as_str().unwrap_or_default() {
            "state" => state("C:/p/one"),
            _ => Value::Null,
        };
        call.resolve(answer);
    });
    let held: Arc<Mutex<Vec<HostCall>>> = Arc::default();
    let rg = Arc::clone(&held);
    channel.handle("orrery.view", move |call| {
        if call.data()["cmd"] == "rg" {
            rg.lock().unwrap().push(call);
        } else {
            call.resolve(Value::Null);
        }
    });
    let dir = crate::common::here().join("../../extensions/views/search");
    let bundle = orrery_app::bundles::view(&dir, "views/panel.tsx").expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(900.0), Points(600.0));
    (Headless::start(config).expect("the view starts"), held)
}

/// The oldest search answered with one line of `file`; the folder it ran in.
fn answer(app: &mut Headless, held: &Mutex<Vec<HostCall>>, file: &str) -> String {
    for _ in 0..50 {
        if !held.lock().unwrap().is_empty() {
            let call = held.lock().unwrap().remove(0);
            let cwd = call.data()["cwd"].as_str().unwrap_or_default().to_owned();
            call.resolve(json!({ "code": 0, "stdout": format!("{file}:1:foo\n"), "stderr": "", "truncated": false }));
            app.wait(Duration::from_millis(300)).unwrap();
            return cwd;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!("no search ran: {:?}", app.screen().texts());
}

#[test]
fn another_session_in_front_drops_the_search_that_runs_and_what_was_found() {
    let (mut app, held) = start();
    app.type_text("label:Search in files", "foo").unwrap();
    app.submit("label:Search in files").unwrap();
    app.wait_for("text:Searching…").unwrap();
    app.send_host_event("app.state", state("C:/p/two")).unwrap();
    app.wait_for("text:Search in files").unwrap();
    assert_eq!(answer(&mut app, &held, "one.ts"), "C:/p/one");
    assert!(
        !app.screen().matches("text:one.ts").unwrap(),
        "{:?}",
        app.screen().texts()
    );

    app.submit("label:Search in files").unwrap();
    assert_eq!(answer(&mut app, &held, "two.ts"), "C:/p/two");
    app.wait_for("text:two.ts").unwrap();
    app.send_host_event("app.state", state("C:/p/one")).unwrap();
    app.wait_for("text:Search in files").unwrap();
    assert!(
        !app.screen().matches("text:two.ts").unwrap(),
        "{:?}",
        app.screen().texts()
    );
}
