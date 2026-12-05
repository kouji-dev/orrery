//! The desktop shell, headless: it mounts on nsh's engine with no window, over a fake node on the host
//! channel (as the app's `tests/headless.rs`), and draws what the node holds with the components' desktop form.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_core::{Points, Size};
use nsh_engine::{Bundle, EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// Every request the fake node was sent.
type Log = Arc<Mutex<Vec<Value>>>;

/// A node that holds `terminals` and finds Claude Code; the shell's launch parameters as the desktop host sets them.
fn fake_node(terminals: Value, log: Log) -> HostChannel {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), json!("C:/p/shop"));
    params.insert("leader".into(), json!("ctrl+space"));
    params.insert("sizes".into(), json!({ "right": 39, "left": 32, "below": 10 }));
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
    channel.handle("orrery.saved", |call| call.resolve(json!({ "projects": [], "savedAgents": [] })));
    channel.handle("orrery.machines", |call| call.resolve(json!([])));
    channel.handle("orrery.migration", |call| call.resolve(Value::Null));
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

#[test]
fn the_shell_draws_what_the_node_holds() {
    let mut app = shell(orrery_desktop::shell(), one_agent());
    // The rail's row and the session's header name the agent the node holds; the top bar counts it.
    app.wait_for("text:/claude · shop/").unwrap();
    app.wait_for("text:/1 agent/").unwrap();
    app.wait_for("text:/1 need you/").unwrap();
    // The rail's button, its words alone (the board's: an icon, then "Spawn"); the cell form pads them with spaces.
    app.wait_for("text:Spawn").unwrap();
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
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    assert!(orrery_desktop::stamp(&repo).is_some());
    let bundle = orrery_desktop::shell_from(&repo).expect("the checkout's shell compiles");
    let mut app = shell(bundle, one_agent());
    app.wait_for("text:/claude · shop/").unwrap();

    let nowhere = std::env::temp_dir().join("orrery-desktop-no-checkout");
    let why = orrery_desktop::shell_from(&nowhere).err().expect("refused");
    assert!(why.contains("give --dev the folder of an Orrery checkout"), "{why}");
    assert!(orrery_desktop::stamp(&nowhere).is_none());
}

/// A plain terminal (the bottom dock's Terminal tab) runs the person's shell in the focused agent's folder, and
/// is never an agent: not a tab, not in the counts. The node lists it by its `terminal:` name.
#[test]
fn the_terminal_dock_runs_the_shell_in_the_agents_folder_and_is_no_agent() {
    let log = Log::default();
    let held = json!([
        { "terminal": "t-01", "name": "claude · api", "command": "claude", "cwd": "C:/p/shop/api", "state": "running" },
        { "terminal": "t-09", "name": "terminal:pwsh 1", "command": "pwsh", "cwd": "C:/p/shop", "state": "running" },
    ]);
    let mut app = shell_logged(orrery_desktop::shell(), held, Arc::clone(&log));
    app.wait_for("text:/claude · api/").unwrap();
    app.wait_for("text:/1 agent running/").unwrap();
    app.wait_for_gone("text:/2 agents/", Duration::from_millis(500)).unwrap();

    // The dock opens on its Terminal tab, listing the one the node kept; a new one runs the shell.
    app.send_host_event("dev.run", json!({ "line": "terminal new" })).unwrap();
    app.wait_for("text:pwsh 2").unwrap();
    app.wait_for("text:pwsh 1").unwrap();
    let open = log
        .lock()
        .unwrap()
        .iter()
        .find(|r| r["t"] == "terminal.open")
        .cloned()
        .expect("terminal.open sent");
    // The workspace is a Windows folder: PowerShell first (`pwsh`), in the focused agent's folder.
    assert_eq!(open["command"], "pwsh");
    assert_eq!(open["cwd"], "C:/p/shop/api");
    assert_eq!(open["name"], "terminal:pwsh 2");
    assert!(open["cols"].as_u64().unwrap() >= 20, "{open}");
    // Still one agent: the rail's row, the count and the tabs never hold a plain terminal.
    app.wait_for("text:/1 agent running/").unwrap();
    app.wait_for_gone("text:/2 agents/", Duration::from_millis(500)).unwrap();
    app.wait_for_gone("text:/terminal:/", Duration::from_millis(500)).unwrap();
}
