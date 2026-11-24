//! Coming from the old ADE (decision 0159, plan 55 M2), headless: the first
//! run's question with a fake `orrery.migration`, and New agent filled in with a
//! saved agent (`run("new-agent", ["saved:<name>"])`). No real harness, no old
//! ADE's data.

use std::sync::{Arc, Mutex};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

type Log = Arc<Mutex<Vec<(String, Value)>>>;

/// A node with no terminals, two launchers (Claude Code resumes, Codex cannot),
/// `check` as `orrery ade import --check --json` answers, and one saved agent.
fn fake(channel: &HostChannel, check: Value, agent: Value) -> Log {
    let log: Log = Arc::default();
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), json!("C:/p/shop"));
    params.insert("leader".into(), json!("ctrl+space"));
    params.insert("sizes".into(), json!({ "right": 39, "left": 32, "below": 10 }));
    params.insert("mono".into(), json!(false));
    params.insert("window".into(), json!(false));
    channel.set_params(params);
    let l = Arc::clone(&log);
    channel.handle("orrery.request", move |call| {
        let r = call.data().clone();
        l.lock().unwrap().push(("request".into(), r.clone()));
        match r["t"].as_str().unwrap_or_default() {
            "terminal.list" => call.resolve(json!({ "terminals": [] })),
            "terminal.open" => call.resolve(json!({ "terminal": "t-09" })),
            _ => call.resolve(json!({})),
        }
    });
    channel.handle("orrery.launchers", |call| {
        call.resolve(json!([
            { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "resume": ["--resume", "{session}"], "install": null, "found": true },
            { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": [], "resume": [], "install": null, "found": true },
        ]))
    });
    channel.handle("orrery.views", |call| call.resolve(json!([])));
    channel.handle("orrery.extensions", |call| call.resolve(json!({ "installed": [], "broken": [] })));
    let l = Arc::clone(&log);
    channel.handle("orrery.migration", move |call| {
        let op = call.data()["op"].as_str().unwrap_or_default().to_owned();
        l.lock().unwrap().push(("migration".into(), json!(op)));
        match op.as_str() {
            "check" => call.resolve(check.clone()),
            "import" => call.resolve(json!({ "found": true, "imported": { "projects": 22, "agents": 67 }, "migration": "imported" })),
            _ => call.resolve(json!({ "found": true, "migration": "skipped" })),
        }
    });
    channel.handle("orrery.saved", move |call| call.resolve(json!({ "projects": [], "savedAgents": [agent.clone()] })));
    let l = Arc::clone(&log);
    channel.handle("orrery.answer", move |call| l.lock().unwrap().push(("answer".into(), call.data().clone())));
    log
}

fn shell(channel: HostChannel) -> Headless {
    let mut config = EngineConfig::new(orrery_app::bundles::shell());
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(120.0 * 8.0), Points(28.0 * 16.0));
    Headless::start(config).expect("the shell starts")
}

fn found(migration: Value) -> Value {
    json!({ "found": true, "file": "C:/old/orrery.db", "projects": 22, "agents": 67,
            "skipped": [{ "name": "old-api", "why": "its folder is gone" }], "migration": migration })
}

fn agent(missing: bool) -> Value {
    json!({ "name": "checkout-fix", "project": "shop", "launcher": "claude", "folder": "C:/w/checkout-fix",
            "branch": "feat/checkout-fix", "session": true, "missing": missing })
}

fn ops(log: &Log, kind: &str) -> Vec<Value> {
    log.lock().unwrap().iter().filter(|(k, _)| k == kind).map(|(_, v)| v.clone()).collect()
}

#[test]
fn the_first_run_asks_first_and_yes_brings_them_over() {
    let channel = HostChannel::new();
    let log = fake(&channel, found(Value::Null), agent(false));
    let mut app = shell(channel);
    app.wait_for("text:/Bring over your projects and agents/").unwrap();
    app.wait_for("text:/22 projects · 67 agents/").unwrap();
    app.wait_for("text:/1 skipped: their folders are gone/").unwrap();
    assert_eq!(app.screen().count("text:/Start an agent/").unwrap(), 0, "the question comes before Start");
    app.press("text:Bring them over").unwrap();
    app.wait_for("text:/✓ 22 projects and 67 agents brought over; the Projects panel lists them/").unwrap();
    app.wait_for("text:/Start an agent/").unwrap();
    assert_eq!(ops(&log, "migration"), vec![json!("check"), json!("import")]);
}

#[test]
fn not_now_records_the_no_and_an_answer_is_never_asked_again() {
    let channel = HostChannel::new();
    let log = fake(&channel, found(Value::Null), agent(false));
    let mut app = shell(channel);
    app.wait_for("text:/Bring over your projects and agents/").unwrap();
    app.press("text:Not now").unwrap();
    app.wait_for("text:/Start an agent/").unwrap();
    assert_eq!(ops(&log, "migration"), vec![json!("check"), json!("skip")]);

    // Answered (`[migration] old-ade` set), or nothing found: Start, and no question.
    for check in [found(json!("skipped")), json!({ "found": false, "migration": null })] {
        let channel = HostChannel::new();
        fake(&channel, check, agent(false));
        let mut app = shell(channel);
        app.wait_for("text:/Start an agent/").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(app.screen().count("text:/Bring over/").unwrap(), 0);
    }
}

fn open_saved(app: &mut Headless) {
    app.wait_for("text:/Start an agent/").unwrap();
    app.send_host_event(
        "view.ask",
        json!({ "key": "projects:projects", "ext": "projects", "id": "ask-1",
                "ask": { "op": "run", "name": "new-agent", "args": ["saved:checkout-fix"] } }),
    )
    .unwrap();
}

#[test]
fn a_saved_agent_opens_new_agent_filled_in_and_start_resumes_it() {
    let channel = HostChannel::new();
    let log = fake(&channel, json!({ "found": false }), agent(false));
    let mut app = shell(channel);
    open_saved(&mut app);
    app.wait_for("text:/Saved agent +checkout-fix/").unwrap();
    app.wait_for("text:/resumes its session/").unwrap();
    app.press("text:Start").unwrap();
    app.wait_for("text:/claude · checkout-fix/").unwrap();
    let open = ops(&log, "request").into_iter().find(|r| r["t"] == "terminal.open").expect("terminal.open sent");
    assert_eq!(open["command"], "claude");
    assert_eq!(open["cwd"], "C:/w/checkout-fix");
    // The host puts the session in; the shell sends the name and the launcher's template only.
    assert_eq!(open["saved"], "checkout-fix");
    assert_eq!(open["resume"], json!(["--resume", "{session}"]));
    assert!(ops(&log, "answer").iter().any(|a| a["id"] == "ask-1" && a["ok"] == true));
}

#[test]
fn a_saved_agent_whose_folder_is_gone_says_so_and_start_is_refused() {
    let channel = HostChannel::new();
    let log = fake(&channel, json!({ "found": false }), agent(true));
    let mut app = shell(channel);
    open_saved(&mut app);
    app.wait_for("text:/C:.w.checkout-fix is gone: make the folder again/").unwrap();
    app.press("text:Start").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(ops(&log, "request").iter().all(|r| r["t"] != "terminal.open"));
}

#[test]
fn a_saved_agent_on_a_launcher_with_no_resume_opens_fresh_and_says_so() {
    let channel = HostChannel::new();
    let mut a = agent(false);
    a["launcher"] = json!("codex");
    let log = fake(&channel, json!({ "found": false }), a);
    let mut app = shell(channel);
    open_saved(&mut app);
    app.wait_for("text:/opens fresh: Codex cannot resume/").unwrap();
    app.press("text:Start").unwrap();
    app.wait_for("text:/codex · checkout-fix/").unwrap();
    let open = ops(&log, "request").into_iter().find(|r| r["t"] == "terminal.open").unwrap();
    assert!(open.get("saved").is_none() && open.get("resume").is_none());
}

#[test]
fn a_shipped_extension_s_views_run_unless_installed_or_asking_for_requires() {
    use orrery_app::extensions::{add_shipped_views, shipped_in};
    let write = |root: &std::path::Path, id: &str, requires: &str| {
        let dir = root.join(id);
        std::fs::create_dir_all(dir.join("views")).unwrap();
        std::fs::write(dir.join("views/panel.tsx"), "export default () => null;
").unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            format!("api = \"orrery-ext/2\"
runtime = \"none\"

[extension]
id = \"{id}\"
version = \"0.1.0\"

[surface.{id}]
entry = \"views/panel.tsx\"
place = \"pane.left\"
title = \"P\"
{requires}"),
        )
        .unwrap();
    };
    let shipped = tempfile::tempdir().unwrap();
    write(shipped.path(), "projects", "");
    write(shipped.path(), "asks", "
[requires]
spawn = [\"git\"]
");
    let mut list = Vec::new();
    add_shipped_views(&mut list, shipped_in(shipped.path()));
    let ids: Vec<_> = list.iter().map(|i| i.id.clone()).collect();
    assert_eq!(ids, vec!["projects"], "the one asking for [requires] is skipped");
    assert!(list[0].manifest.views.contains_key("projects"));

    // An installed one of the same id wins.
    let installed = tempfile::tempdir().unwrap();
    write(installed.path(), "projects", "");
    let mut mine = shipped_in(installed.path());
    add_shipped_views(&mut mine, shipped_in(shipped.path()));
    assert_eq!(mine.len(), 1);
    assert!(mine[0].dir.starts_with(installed.path()));
}
