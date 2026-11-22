//! Plan 53 wave 3, headless: layout mode, machines, the consent asked again,
//! `call`, and a view's `run` / `openTab` answered by the shell. The shell and
//! views run on nsh's engine with a fake node and fake machines on the host
//! channel; no terminal, no real SSH, no paid API.

use std::sync::{Arc, Mutex};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

type Log = Arc<Mutex<Vec<(String, Value)>>>;

const DEVBOX: &str = "devbox";

/// The shell's host: one local agent, `views`, `machines`; every call it
/// makes is logged by name. `answer` decides the machine calls.
fn host(
    views: Value,
    machines: Value,
    answer: fn(&str, &Value) -> Result<Value, String>,
) -> (HostChannel, Log) {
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
        "orrery.layout",
        "orrery.machineCheck",
        "orrery.machineAdd",
        "orrery.machineRemove",
        "orrery.machineConnect",
        "orrery.machineRequest",
        "orrery.consent",
        "orrery.answer",
        "orrery.viewProps",
        "orrery.input",
        "orrery.launchers",
        "orrery.extensions",
    ];
    for name in names {
        let log = Arc::clone(&log);
        ch.handle(name, move |call| {
            let data = call.data().clone();
            log.lock().unwrap().push((name.to_owned(), data.clone()));
            let got = match name {
                "orrery.request" => match data["t"].as_str().unwrap_or_default() {
                    "terminal.list" => Ok(json!({ "terminals": [{ "terminal": "t-01", "name": "claude · shop", "command": "claude", "cwd": "C:/p/shop", "state": "running" }] })),
                    _ => Ok(json!({})),
                },
                "orrery.launchers" => Ok(json!([{ "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "found": true }])),
                "orrery.extensions" => Ok(json!({ "installed": [], "broken": [] })),
                other => answer(other, &data),
            };
            match got {
                Ok(v) => call.resolve(v),
                Err(e) => call.reject(e),
            }
        });
    }
    ch.handle("orrery.views", move |call| call.resolve(views.clone()));
    ch.handle("orrery.machines", move |call| {
        call.resolve(machines.clone())
    });
    (ch, log)
}

/// Lets the app take what came in (the engine's own clock runs).
fn pause(app: &mut Headless) {
    std::thread::sleep(std::time::Duration::from_millis(20));
    app.catch_up();
}

fn ok(_: &str, _: &Value) -> Result<Value, String> {
    Ok(json!({}))
}

fn shell(ch: HostChannel, cols: f32, rows: f32) -> Headless {
    let mut config = EngineConfig::new(orrery_app::bundles::shell());
    config.host = ch;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(cols * 8.0), Points(rows * 16.0));
    Headless::start(config).expect("the shell starts")
}

fn calls(log: &Log, name: &str) -> Vec<Value> {
    log.lock()
        .unwrap()
        .iter()
        .filter(|(n, _)| n == name)
        .map(|(_, d)| d.clone())
        .collect()
}

fn leader(app: &mut Headless, key: &str) {
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": key }))
        .unwrap();
}

fn changes() -> Value {
    json!([{
        "key": "changes:panel", "ext": "changes", "surface": "panel", "title": "Changes",
        "place": "pane.right", "dev": false, "state": "ready", "detail": null,
    }])
}

fn this_computer() -> Value {
    json!([{ "name": "this computer", "ssh": null, "local": true, "state": "connected" }])
}

#[test]
fn layout_mode_moves_a_view_and_done_writes_the_layout() {
    let (ch, log) = host(changes(), this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    leader(&mut app, "l");
    app.wait_for("text:/Layout +Changes: right, 39 columns/")
        .unwrap();
    app.press("text:Left").unwrap();
    app.wait_for("text:/Changes: left, 32 columns/").unwrap();
    app.press("text:Wider").unwrap();
    app.wait_for("text:/Changes: left, 33 columns/").unwrap();
    app.press("text:Done").unwrap();
    app.wait_for("text:/Layout saved/").unwrap();
    let saved = calls(&log, "orrery.layout");
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert_eq!(saved[0]["left"], json!(["changes:panel"]));
    assert_eq!(saved[0]["right"], json!([]));
    assert_eq!(saved[0]["size"]["left"], 33);
}

#[test]
fn a_hidden_view_stays_hidden_and_commands_shows_it_again() {
    let mut hidden = changes();
    hidden[0]["hidden"] = json!(true);
    let (ch, log) = host(hidden, this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    // `[layout] hidden` lists it: no block, no header.
    pause(&mut app);
    assert!(
        app.wait_for_within("text:/Changes +✕/", std::time::Duration::from_millis(300))
            .is_err()
    );
    leader(&mut app, ":");
    app.press("text:/Show Changes/").unwrap();
    app.wait_for("text:/Changes shown again/").unwrap();
    let saved = calls(&log, "orrery.layout");
    assert_eq!(saved[0]["hidden"], json!([]), "{saved:?}");
    assert_eq!(saved[0]["right"], json!(["changes:panel"]));
}

#[test]
fn layout_mode_s_hide_is_saved_as_hidden() {
    let (ch, log) = host(changes(), this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    leader(&mut app, "l");
    app.wait_for("text:/Changes: right, 39 columns/").unwrap();
    // The last view hidden ends layout mode and saves.
    app.press("text:Hide").unwrap();
    app.wait_for("text:/Layout saved/").unwrap();
    assert_eq!(
        calls(&log, "orrery.layout")[0]["hidden"],
        json!(["changes:panel"])
    );
}

#[test]
fn a_tab_shows_what_its_agent_reports() {
    let (ch, log) = host(json!([]), this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    app.wait_for("text:/● running/").unwrap();
    app.send_host_event(
        "terminal.state",
        json!({ "terminal": "t-01", "state": "working" }),
    )
    .unwrap();
    app.wait_for("text:/● working/").unwrap();
    app.send_host_event(
        "terminal.state",
        json!({ "terminal": "t-01", "state": "done" }),
    )
    .unwrap();
    app.wait_for("text:/✓ done/").unwrap();
    app.send_host_event("terminal.exit", json!({ "terminal": "t-01", "code": 0 }))
        .unwrap();
    app.wait_for("text:/■ exited/").unwrap();
    // New agent passes the launcher's `state` to `terminal.open` (decision 0151).
    leader(&mut app, "t");
    app.wait_for("text:/Claude Code +found/").unwrap();
    app.press("text:Start").unwrap();
    for _ in 0..100 {
        if calls(&log, "orrery.request")
            .iter()
            .any(|r| r["t"] == "terminal.open")
        {
            break;
        }
        pause(&mut app);
    }
    let open = calls(&log, "orrery.request")
        .into_iter()
        .find(|r| r["t"] == "terminal.open")
        .unwrap();
    assert_eq!(open["state"], "hooks");
}

#[test]
fn needs_you_on_another_tab_raises_the_band() {
    let (ch, _) = host(json!([]), this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    app.send_host_event("view.ask", json!({ "key": "x:y", "ext": "x", "ask": { "op": "run", "name": "new-agent", "args": [] }, "id": "q" }))
        .unwrap();
    app.press("text:Start").unwrap();
    app.wait_for("text:/2 ● claude/").unwrap();
    app.send_host_event(
        "terminal.state",
        json!({ "terminal": "t-01", "state": "needs-you" }),
    )
    .unwrap();
    app.wait_for("text:/◆ claude · shop needs you/").unwrap();
}

#[test]
fn layout_mode_without_a_view_says_where_to_get_one() {
    let (ch, _) = host(json!([]), this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    leader(&mut app, "l");
    app.wait_for("text:/No view beside this tab to lay out/")
        .unwrap();
}

fn three_machines() -> Value {
    json!([
        { "name": "this computer", "ssh": null, "local": true, "state": "connected" },
        { "name": DEVBOX, "ssh": "me@devbox.example", "local": false, "state": "connected" },
        { "name": "gpu-box", "ssh": "me@gpu-box.example", "local": false, "state": "offline", "since": 0, "error": "ssh: connect to host gpu-box.example port 22: timed out" },
    ])
}

/// devbox holds one agent; removing it is refused while it runs.
fn devbox(name: &str, data: &Value) -> Result<Value, String> {
    match name {
        "orrery.machineRequest" if data["request"]["t"] == "terminal.list" => Ok(json!({
            "terminals": [{ "terminal": "t-01", "name": "codex · api", "command": "codex", "cwd": "/srv/api", "state": "running" }]
        })),
        "orrery.machineRemove" => Err("devbox has running agents: codex · api. Close their tabs (ctrl+space w) first, then remove it.".into()),
        "orrery.machineCheck" => Ok(json!({ "state": "failed", "error": "ssh: connect to host devbox.example port 22: timed out", "fix": "Check that `ssh me@devbox.example` works in a shell." })),
        _ => Ok(json!({})),
    }
}

#[test]
fn the_machines_screen_lists_every_machine_and_refuses_a_remove_with_running_agents() {
    let (ch, log) = host(json!([]), three_machines(), devbox);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    // devbox connects: its agent joins the tab bar, marked @devbox.
    app.send_host_event(
        "machine.state",
        json!({ "name": DEVBOX, "ssh": "me@devbox.example", "local": false, "state": "connected" }),
    )
    .unwrap();
    app.wait_for("text:/codex · api @devbox/").unwrap();
    leader(&mut app, "m");
    app.wait_for("text:/Machines/").unwrap();
    app.wait_for("text:/devbox +ssh me@devbox.example/")
        .unwrap();
    app.wait_for("text:/○ offline/").unwrap();
    app.wait_for("text:/● this computer +● devbox +○ gpu-box/")
        .unwrap();
    app.press("text:/devbox +ssh me@devbox.example/").unwrap();
    app.wait_for("text:/codex · api +● running/").unwrap();
    app.press("text:Remove").unwrap();
    app.wait_for("text:/devbox has running agents: codex · api/")
        .unwrap();
    assert_eq!(calls(&log, "orrery.machineRemove")[0]["name"], DEVBOX);
}

#[test]
fn adding_a_machine_that_ssh_cannot_reach_shows_ssh_s_error_and_the_check() {
    let (ch, log) = host(json!([]), this_computer(), devbox);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    leader(&mut app, "m");
    app.press("text:/\\+ Add a machine/").unwrap();
    app.wait_for("text:Add a machine").unwrap();
    app.type_text("label:Name", DEVBOX).unwrap();
    app.type_text("label:SSH address", "me@devbox.example")
        .unwrap();
    app.press("text:Connect").unwrap();
    app.wait_for("text:/✗ Could not connect/").unwrap();
    app.wait_for("text:/port 22: timed out/").unwrap();
    app.wait_for("text:/Check that `ssh me@devbox.example` works in a shell/")
        .unwrap();
    app.wait_for("text:Try again").unwrap();
    let asked = calls(&log, "orrery.machineCheck");
    assert_eq!(
        asked[0],
        json!({ "name": DEVBOX, "ssh": "me@devbox.example" })
    );
    assert!(calls(&log, "orrery.machineAdd").is_empty());
}

#[test]
fn a_lost_machine_keeps_its_tab_and_offers_retry() {
    let (ch, log) = host(json!([]), three_machines(), devbox);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    app.send_host_event(
        "machine.state",
        json!({ "name": DEVBOX, "state": "connected" }),
    )
    .unwrap();
    app.press("text:/codex · api @devbox/").unwrap();
    app.wait_for("text:/devbox \\(ssh\\)/").unwrap();
    app.send_host_event(
        "machine.state",
        json!({ "name": DEVBOX, "state": "lost", "retryIn": 5 }),
    )
    .unwrap();
    app.wait_for(
        "text:/Lost the connection to devbox. The agent keeps running there. Retrying in 5 s./",
    )
    .unwrap();
    app.wait_for("text:/◌ reconnecting/").unwrap();
    app.press("text:Retry now").unwrap();
    assert_eq!(calls(&log, "orrery.machineConnect")[0]["name"], DEVBOX);
    // Back: the line goes, and its terminal attaches again (the replay).
    let attaches = || {
        calls(&log, "orrery.machineRequest")
            .iter()
            .filter(|r| r["request"]["t"] == "terminal.attach")
            .count()
    };
    let before = attaches();
    app.send_host_event(
        "machine.state",
        json!({ "name": DEVBOX, "state": "connected" }),
    )
    .unwrap();
    app.wait_for("text:/● running/").unwrap();
    for _ in 0..100 {
        if attaches() > before {
            break;
        }
        pause(&mut app);
    }
    assert!(attaches() > before, "no attach after the reconnect");
}

#[test]
fn new_agent_lists_the_machines_under_where() {
    let (ch, _) = host(json!([]), three_machines(), devbox);
    let mut app = shell(ch, 120.0, 30.0);
    app.wait_for("text:/claude · shop/").unwrap();
    leader(&mut app, "t");
    app.wait_for("text:/Where/").unwrap();
    app.wait_for("text:/◉ this computer/").unwrap();
    app.wait_for("text:/devbox +ssh +● connected/").unwrap();
    app.wait_for("text:/gpu-box +ssh +○ offline/").unwrap();
    app.press("text:/devbox +ssh/").unwrap();
    app.wait_for("text:/Claude Code +on devbox/").unwrap();
}

#[test]
fn a_linked_view_asking_for_more_asks_the_consent_in_its_block() {
    let consent = json!([{
        "key": "changes:panel", "ext": "changes", "surface": "panel", "title": "Changes",
        "place": "pane.right", "dev": true, "state": "consent",
        "detail": { "asks": [{ "aspect": "spawn", "scope": ["git", "gh"] }], "was": [{ "aspect": "spawn", "scope": ["git"] }] },
    }]);
    let (ch, log) = host(consent, this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/◆ Changes asks for more/").unwrap();
    app.wait_for("text:/run +git, gh/").unwrap();
    app.wait_for("text:Keep the last version").unwrap();
    app.press("text:Allow and reload").unwrap();
    for _ in 0..100 {
        if !calls(&log, "orrery.consent").is_empty() {
            break;
        }
        pause(&mut app);
    }
    assert_eq!(
        calls(&log, "orrery.consent")[0],
        json!({ "key": "changes:panel", "allow": true })
    );
}

/// The shell asked by a view (`view.ask`, as the host sends it): its answer
/// comes back as `orrery.answer`.
fn asked(app: &mut Headless, log: &Log, id: &str, ask: Value) -> Value {
    app.send_host_event(
        "view.ask",
        json!({ "key": "review:panel", "ext": "review", "ask": ask, "id": id }),
    )
    .unwrap();
    for _ in 0..200 {
        if let Some(a) = calls(log, "orrery.answer")
            .into_iter()
            .find(|a| a["id"] == id)
        {
            return a;
        }
        pause(app);
    }
    panic!("no answer to {id}");
}

/// The answer to `id`, once the shell gives one; `None` after `ms` without one.
fn answer_within(app: &mut Headless, log: &Log, id: &str, ms: u64) -> Option<Value> {
    for _ in 0..(ms / 20) {
        if let Some(a) = calls(log, "orrery.answer")
            .into_iter()
            .find(|a| a["id"] == id)
        {
            return Some(a);
        }
        // A real clock here: wait a little, then let the app take its events
        // (the tab title is always on screen, so this only pumps).
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.wait_for("text:/claude · shop/").unwrap();
    }
    None
}

fn ask_only(app: &mut Headless, id: &str, ask: Value) {
    app.send_host_event(
        "view.ask",
        json!({ "key": "review:panel", "ext": "review", "ask": ask, "id": id }),
    )
    .unwrap();
}

/// Decision 0153: a view's `agent.send` types nothing until the person says
/// yes in a panel the app draws; Cancel answers a refusal; "Always" holds for
/// that extension; an unknown agent is refused at once.
#[test]
fn agent_send_asks_the_person_first_then_pastes_and_enter() {
    let (ch, log) = host(json!([]), this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    let send = |text: &str| json!({ "op": "run", "name": "agent.send", "args": ["t-01", text] });
    let pasted = |log: &Log, text: &str| {
        calls(log, "orrery.input").iter().any(|d| {
            d["terminal"] == "t-01" && d["text"] == format!("\u{1b}[200~{text}\u{1b}[201~\r")
        })
    };

    // Asked, not typed.
    ask_only(&mut app, "a1", send("fix the review comments"));
    app.wait_for("text:/Send to claude · shop/").unwrap();
    app.wait_for("text:/review wants to type this into claude · shop/")
        .unwrap();
    assert!(
        answer_within(&mut app, &log, "a1", 200).is_none(),
        "no answer before the person decides"
    );
    assert!(
        !pasted(&log, "fix the review comments"),
        "nothing typed before yes"
    );
    app.press("text:Send").unwrap();
    let a = answer_within(&mut app, &log, "a1", 4000).expect("answered after Send");
    assert_eq!(a["ok"], true, "{a}");
    assert!(pasted(&log, "fix the review comments"));

    // Cancel: refused, nothing typed.
    ask_only(&mut app, "a2", send("drop the table"));
    app.wait_for("text:/Send to claude · shop/").unwrap();
    app.press("text:Cancel").unwrap();
    let a = answer_within(&mut app, &log, "a2", 4000).expect("answered after Cancel");
    assert_eq!(a["ok"], false, "{a}");
    assert!(
        a["refused"]["why"].as_str().unwrap().contains("declined"),
        "{a}"
    );
    assert!(!pasted(&log, "drop the table"));

    // Always for review: this one and the next go without a panel.
    ask_only(&mut app, "a3", send("first"));
    app.wait_for("text:/Send to claude · shop/").unwrap();
    app.press("text:/Always for review/").unwrap();
    assert_eq!(
        answer_within(&mut app, &log, "a3", 4000).unwrap()["ok"],
        true
    );
    let a = asked(&mut app, &log, "a4", send("second"));
    assert_eq!(a["ok"], true, "{a}");
    assert!(pasted(&log, "second"));

    // An unknown agent: refused at once, no panel.
    let a = asked(
        &mut app,
        &log,
        "a5",
        json!({ "op": "run", "name": "agent.send", "args": ["t-99", "hi"] }),
    );
    assert_eq!(a["ok"], false);
    assert!(
        a["refused"]["why"].as_str().unwrap().contains("t-99"),
        "{a}"
    );
    assert!(
        a["refused"]["fix"].as_str().unwrap().contains("agents()"),
        "{a}"
    );
}

#[test]
fn agent_new_opens_new_agent_with_the_folder_filled_in() {
    let (ch, log) = host(json!([]), this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    let a = asked(
        &mut app,
        &log,
        "n1",
        json!({ "op": "run", "name": "agent.new", "args": ["C:/p/shop-wt/fix-login"] }),
    );
    assert_eq!(a["ok"], true, "{a}");
    app.wait_for("text:New agent").unwrap();
    // Opened, not started: the person presses Start.
    assert!(
        calls(&log, "orrery.request")
            .iter()
            .all(|r| r["t"] != "terminal.open")
    );
    app.press("text:Start").unwrap();
    for _ in 0..100 {
        if calls(&log, "orrery.request")
            .iter()
            .any(|r| r["t"] == "terminal.open")
        {
            break;
        }
        pause(&mut app);
    }
    let open = calls(&log, "orrery.request")
        .into_iter()
        .find(|r| r["t"] == "terminal.open")
        .unwrap();
    assert_eq!(open["cwd"], "C:/p/shop-wt/fix-login");
}

#[test]
fn run_answers_with_what_happened() {
    let (ch, log) = host(json!([]), this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    let a = asked(
        &mut app,
        &log,
        "r1",
        json!({ "op": "run", "name": "extensions", "args": [] }),
    );
    assert_eq!(a["ok"], true);
    let a = asked(
        &mut app,
        &log,
        "r2",
        json!({ "op": "run", "name": "nope", "args": ["x"] }),
    );
    assert_eq!(a["ok"], false);
    assert!(
        a["error"]
            .as_str()
            .unwrap()
            .contains("`nope` is not a command"),
        "{a}"
    );
}

#[test]
fn open_tab_passes_its_props_to_the_view() {
    let ci = json!([{
        "key": "review:panel", "ext": "review", "surface": "panel", "title": "Review",
        "place": "tab", "dev": false, "state": "ready", "detail": null,
    }]);
    let (ch, log) = host(ci, this_computer(), ok);
    let mut app = shell(ch, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    let a = asked(
        &mut app,
        &log,
        "o1",
        json!({ "op": "openTab", "surface": "panel", "props": { "file": "src/a.rs" } }),
    );
    assert_eq!(a["ok"], true, "{a}");
    assert_eq!(a["value"]["tab"], "view:review:panel");
    let props = calls(&log, "orrery.viewProps");
    assert_eq!(
        props[0],
        json!({ "key": "review:panel", "props": { "file": "src/a.rs" } })
    );
    let a = asked(
        &mut app,
        &log,
        "o2",
        json!({ "op": "openTab", "surface": "gone", "props": {} }),
    );
    assert_eq!(a["ok"], false);
}

/// A view's folder with `panel.tsx`.
fn view(source: &str, ch: HostChannel) -> (tempfile::TempDir, Headless) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("panel.tsx"), source).unwrap();
    let bundle = orrery_app::bundles::view(dir.path(), "panel.tsx").expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = ch;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(39.0 * 8.0), Points(20.0 * 16.0));
    let app = Headless::start(config).expect("the view starts");
    (dir, app)
}

fn view_host() -> (HostChannel, Arc<Mutex<Vec<Value>>>) {
    let ch = HostChannel::new();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    ch.handle("orrery.app", |call| match call.data()["op"].as_str() {
        Some("props") => call.resolve(json!({ "file": "src/a.rs" })),
        Some("run") => call.reject(json!({ "ok": false, "refused": { "why": "no agent t-99 is open", "fix": "pass an id from agents()" } }).to_string()),
        _ => call.resolve(json!({ "focused": null, "tabs": [] })),
    });
    ch.handle("orrery.view", move |call| {
        log.lock().unwrap().push(call.data().clone());
        if call.data()["method"] == "summary" {
            call.resolve(json!({ "lines": 3 }));
        } else {
            call.reject(json!({ "t": "reply", "ok": false, "refused": { "why": "`review` serves no `nope`", "fix": "add it to [provides] calls" } }).to_string());
        }
    });
    (ch, seen)
}

#[test]
fn call_reaches_the_extension_s_process_and_answers_a_result() {
    let (ch, seen) = view_host();
    let (_dir, mut app) = view(
        r#"import { signal, Text, View } from "nsh";
import { call } from "@getorrery/app";
export default function Panel() {
  const a = signal("asking");
  const b = signal("asking");
  call("summary", { file: "a.rs" }).then((r) => a.set(r.ok ? `lines ${(r.value as any).lines}` : "failed"));
  call("nope").then((r) => b.set(!r.ok && "refused" in r ? `refused: ${r.refused.fix}` : "?"));
  return <View><Text>{a()}</Text><Text>{b()}</Text></View>;
}
"#,
        ch,
    );
    app.wait_for("text:lines 3").unwrap();
    app.wait_for("text:refused: add it to [provides] calls")
        .unwrap();
    let first = seen.lock().unwrap()[0].clone();
    assert_eq!(
        first,
        json!({ "t": "view.call", "method": "summary", "params": { "file": "a.rs" } })
    );
}

#[test]
fn a_view_reads_its_props_and_hears_run_s_refusal() {
    let (ch, _) = view_host();
    let (_dir, mut app) = view(
        r#"import { signal, Text, View } from "nsh";
import { props, run } from "@getorrery/app";
export default function Panel() {
  const said = signal("asking");
  run("agent.send", ["t-99", "hi"]).then((r) => said.set(!r.ok && "refused" in r ? `refused: ${r.refused.why}` : "ran"));
  return <View><Text>{`file ${String(props().file ?? "none")}`}</Text><Text>{said()}</Text></View>;
}
"#,
        ch,
    );
    app.wait_for("text:file src/a.rs").unwrap();
    app.wait_for("text:refused: no agent t-99 is open").unwrap();
}
