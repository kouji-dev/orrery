//! The desktop shell, headless: it mounts on nsh's engine with no window, over a fake node on the host
//! channel (as the app's `tests/headless.rs`), and draws what the node holds with the components' desktop form.

use std::sync::{Arc, Mutex};

use crate::common;

use common::ready;
use nsh_core::{Points, Size};
use nsh_engine::{Bundle, EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// Every request the fake node was sent.
type Log = Arc<Mutex<Vec<Value>>>;

/// A node that holds `terminals` and finds Claude Code; the shell's launch parameters as the desktop host sets them.
fn fake_node(terminals: Value, log: Log) -> HostChannel {
    let listed = terminals.clone();
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), json!("C:/p/shop"));
    params.insert("leader".into(), json!("ctrl+space"));
    params.insert(
        "sizes".into(),
        json!({ "right": 39, "left": 32, "below": 10 }),
    );
    params.insert("mono".into(), json!(false));
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    params.insert("version".into(), json!("0.0.0"));
    channel.set_params(params);
    channel.handle("orrery.request", move |call| {
        log.lock().unwrap().push(call.data().clone());
        match call.data()["t"].as_str().unwrap_or_default() {
            "terminal.list" => call.resolve(json!({ "terminals": terminals.clone() })),
            "terminal.open" => call.resolve(json!({ "terminal": "t-02" })),
            _ => call.resolve(json!({})),
        }
    });
    channel.handle("orrery.launchers", |call| {
        call.resolve(json!([
            { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "found": true },
        ]));
    });
    channel.handle("orrery.views", |call| call.resolve(json!([])));
    channel.handle("orrery.surfaces", |call| call.resolve(json!([])));
    channel.handle("orrery.saved", |call| {
        call.resolve(json!({ "projects": [], "savedAgents": [] }))
    });
    channel.handle("orrery.machines", |call| call.resolve(json!([])));
    channel.handle("orrery.migration", |call| call.resolve(Value::Null));
    // A session per agent's terminal (`sessions.rs`): matched by name, so the rail lists it.
    let sessions: Vec<Value> = listed
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| {
            !t["name"]
                .as_str()
                .unwrap_or_default()
                .starts_with("terminal:")
        })
        .map(|t| json!({ "name": t["name"], "dir": t["cwd"], "run": t["command"] }))
        .collect();
    channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": sessions.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    // `[[tabs]]` (`sessions.rs`): nothing saved; what the shell writes is answered as written.
    channel.handle("orrery.tabs", |call| {
        call.resolve(json!({ "tabs": [], "dropped": [] }))
    });
    channel.handle("orrery.tabsSave", |call| {
        let tabs = call.data()["tabs"].clone();
        call.resolve(json!({ "tabs": tabs, "dropped": [] }))
    });
    channel.handle("orrery.extensions", |call| {
        call.resolve(json!({ "installed": [], "broken": [] }))
    });
    channel
}

fn shell(bundle: Bundle, terminals: Value) -> Headless {
    shell_logged(bundle, terminals, Log::default())
}

fn shell_logged(bundle: Bundle, terminals: Value, log: Log) -> Headless {
    let mut config = EngineConfig::new(bundle);
    config.host = fake_node(terminals, log);
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(1280.0), Points(800.0));
    Headless::start(config).expect("the desktop shell starts")
}

fn one_agent() -> Value {
    json!([{ "terminal": "t-01", "name": "claude · shop", "command": "claude", "cwd": "C:/p/shop", "state": "needs-you" }])
}

/// With `ORRERY_EMBED_SCREENS` the other tests here open the screens as a release holds them.
#[test]
fn the_screens_are_built_in_only_when_asked() {
    let asked = !cfg!(debug_assertions) || option_env!("ORRERY_EMBED_SCREENS").is_some();
    assert_eq!(orrery_desktop::built_in() > 0, asked);
    assert_eq!(orrery_app::bundles::built_in() > 0, asked);
}

#[test]
fn the_shell_draws_what_the_node_holds() {
    let mut app = shell(orrery_desktop::shell(), one_agent());
    // The tab and the session's header name the agent the node holds; the status bar counts it.
    app.wait_for("text:/claude · shop/").unwrap();
    app.wait_for("text:/· 1 session$/").unwrap();
    app.wait_for("text:1 needs you").unwrap();
    // The sidebar lists folders only (0179): `home` with its one session; the session's tab is in the strip.
    app.wait_for("id:rail >> text:home").unwrap();
    app.wait_for("label:Tab claude · shop").unwrap();
    ready(&mut app);
}

#[test]
fn with_no_agent_the_first_screen_asks_which_one_to_start() {
    let mut app = shell(orrery_desktop::shell(), json!([]));
    app.wait_for("text:/Start an agent/").unwrap();
    app.wait_for("text:/Claude Code/").unwrap();
}

/// `--dev`: the shell compiled from the checkout mounts as the built-in one does, and a folder that is no
/// checkout is refused with what to give instead.
#[test]
fn dev_compiles_the_shell_from_a_checkout() {
    let repo = common::here().join("../../..");
    assert!(orrery_desktop::stamp(&repo).is_some());
    let bundle = orrery_desktop::shell_from(&repo).expect("the checkout's shell compiles");
    let mut app = shell(bundle, one_agent());
    app.wait_for("text:/claude · shop/").unwrap();

    let nowhere = std::env::temp_dir().join("orrery-desktop-no-checkout");
    let why = orrery_desktop::shell_from(&nowhere).err().expect("refused");
    assert!(
        why.contains("give --dev the folder of an Orrery checkout"),
        "{why}"
    );
    assert!(orrery_desktop::stamp(&nowhere).is_none());
}
