//! The extensions screen, headless (decisions 0144, 0149, 0150 §2): the list's
//! groups and updates from `orrery ext browse --json`, the consent's sentences,
//! and the filters' keys. A fake host answers; no harness, no network.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

type Log = Arc<Mutex<Vec<(String, Value)>>>;

/// One agent tab; `installed` answers `extensions`, `listed` answers `browse`
/// (the rows of `orrery ext browse --json`); every call is logged.
fn host(installed: Value, listed: Value) -> (HostChannel, Log) {
    let ch = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), json!("C:/p/shop"));
    params.insert("leader".into(), json!("ctrl+space"));
    params.insert(
        "sizes".into(),
        json!({ "right": 39, "left": 32, "below": 10 }),
    );
    params.insert("mono".into(), json!(false));
    params.insert("window".into(), json!(false));
    ch.set_params(params);
    let log: Log = Arc::default();
    let names = [
        "orrery.request",
        "orrery.launchers",
        "orrery.views",
        "orrery.extensions",
        "orrery.browse",
        "orrery.install",
    ];
    for name in names {
        let log = Arc::clone(&log);
        let installed = installed.clone();
        let listed = listed.clone();
        ch.handle(name, move |call| {
            let data = call.data().clone();
            log.lock().unwrap().push((name.to_owned(), data.clone()));
            call.resolve(match name {
                "orrery.request" => match data["t"].as_str().unwrap_or_default() {
                    "terminal.list" => json!({ "terminals": [{ "terminal": "t-01", "name": "claude · shop", "command": "claude", "cwd": "C:/p/shop", "state": "running" }] }),
                    _ => json!({}),
                },
                "orrery.launchers" | "orrery.views" => json!([]),
                "orrery.extensions" => json!({ "installed": installed, "broken": [] }),
                "orrery.browse" => json!({ "list": {}, "extensions": listed, "totals": {} }),
                _ => json!({ "text": "installed" }),
            });
        });
    }
    (ch, log)
}

fn shell(ch: HostChannel) -> Headless {
    let mut config = EngineConfig::new(orrery_app::bundles::shell());
    config.host = ch;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(120.0 * 8.0), Points(28.0 * 16.0));
    Headless::start(config).expect("the shell starts")
}

/// The shell with an agent tab, on the extensions screen (`ctrl+space e`).
fn open(installed: Value, listed: Value) -> (Headless, Log) {
    let (ch, log) = host(installed, listed);
    let mut app = shell(ch);
    app.wait_for("text:/claude · shop/").unwrap();
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": "e" }))
        .unwrap();
    (app, log)
}

/// A `browse` row as `orrery_registry::browse::Row` serialises it.
fn row(id: &str, name: &str, groups: &[&str], installed: bool, update: Option<&str>) -> Value {
    json!({
        "id": id, "name": name, "version": "1.0.0", "kinds": ["tools"], "groups": groups,
        "description": format!("The {name} extension, for the test."), "installed": installed,
        "loaded": installed, "builtin": false, "update": update,
        "mark": if update.is_some() { "update" } else if installed { "installed" } else { "available" },
        "subtitle": "",
    })
}

fn absent(app: &mut Headless, selector: &str) -> bool {
    app.wait_for_within(selector, Duration::from_millis(300))
        .is_err()
}

#[test]
fn a_listed_extension_shows_in_its_group_installs_and_an_update_shows() {
    let installed = json!([{
        "id": "git-graph", "title": "Git Graph", "description": "Branches drawn beside your agents.",
        "version": "1.0.0", "dev": false, "kinds": { "workspace": true, "agent": false },
        "views": [], "launchers": [], "requires": [],
    }]);
    let listed = json!([
        row(
            "git-graph",
            "Git Graph",
            &["workspace"],
            true,
            Some("1.1.0")
        ),
        row("ollama", "Ollama", &["agent"], false, None),
    ]);
    let (mut app, log) = open(installed, listed);
    // Not installed and only in `groups`: listed under its group.
    app.wait_for("text:/Ollama/").unwrap();
    app.wait_for("text:/ORRERY AGENT/").unwrap();
    // The installed one's newer version comes from the list.
    app.wait_for("text:/Updates 1/").unwrap();
    // Presses, not keys: headless the agent's terminal keeps the focus, so a screen's keys are not heard
    // (they are checked in a real terminal: `conpty/ade.py --only keys`).
    app.press("text:Update").unwrap();
    app.wait_for("text:/Install Git Graph 1.1.0/").unwrap();
    app.press("text:Cancel").unwrap();
    app.press("text:Install").unwrap();
    app.wait_for("text:/Install Ollama 1.0.0/").unwrap();
    app.press("text:Allow and install").unwrap();
    app.wait_for("text:/Ollama installed/").unwrap();
    let installs: Vec<Value> = log
        .lock()
        .unwrap()
        .iter()
        .filter(|(n, _)| n == "orrery.install")
        .map(|(_, d)| d.clone())
        .collect();
    assert_eq!(installs, vec![json!({ "id": "ollama" })]);
}

#[test]
fn the_consent_for_an_extension_in_both_groups_says_both_sentences() {
    let listed = json!([row(
        "claude-code",
        "Claude Code",
        &["workspace", "agent"],
        false,
        None
    )]);
    let (mut app, _) = open(json!([]), listed);
    app.wait_for("text:/Claude Code/").unwrap();
    // In both groups it is listed twice: one filter leaves one Install to press.
    app.press("text:/^ Workspace $/").unwrap();
    app.press("text:Install").unwrap();
    app.wait_for("text:/Install Claude Code/").unwrap();
    // Decision 0144 §2 word for word (0156 for the agent sentence), never lowercased.
    app.wait_for("text:/Works with every agent/").unwrap();
    app.wait_for(
        "text:/Only for Orrery's own agent. Does nothing for the other agents in your tabs./",
    )
    .unwrap();
    assert!(absent(&mut app, "text:/works with every agent/"));
}

// The filters' keys (`tab`, `shift+tab`) are checked in a real terminal: `conpty/ade.py --only keys`.
