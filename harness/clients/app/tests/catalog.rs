//! The catalog on nsh (plan 53 F2, F3, F6): every conformance scenario
//! (`harness/clients/conformance/*.jsonl`) replayed through the same store
//! and binder the host runs (`orrery_app::session::project`), handed to
//! `OrreryTab` as the node would, and drawn by the terminal backend.
//!
//! What a scenario must show: every line of the scenario's own text (each
//! string its events carry) that ratatui's snapshot of it shows verbatim
//! (`ratatui/tests/snapshots/conformance__<name>.snap`), so ratatui's own
//! chrome is not asked of the app. A scenario passes when every such line is
//! on the app's screen, whole, on one row. A line counts when it is a phrase
//! or eight characters long: a lone short word (`run`, `agent`) is an id
//! more often than text, and ratatui's chrome uses the same words. The ones
//! that do not yet are [`GAPS`], each with why; a gap that starts passing
//! fails too, so the list stays true.
//!
//! A scenario whose own text that rule cannot pick (markdown drawn plain, a
//! one-word answer, deltas joined, a label ratatui draws with its mark, or
//! nothing drawn at all) has its lines written out in [`CHECKS`], read off
//! ratatui's snapshot, with what must not show. No scenario is checked by
//! nothing.

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use nsh_engine::{Bundle, Chunk, EngineConfig, HostChannel, Policy};
use nsh_platform_tui::{AppOptions, AppView, ColorDepth, TerminalCapabilities};
use nsh_testing::Headless;
use orrery_client::conformance::{SCENARIO_COUNT, Step, fixtures_dir, load_all, run};
use ratatui_core::{backend::TestBackend, terminal::Terminal};
use serde_json::{Value, json};

/// Scenarios the app does not draw yet, and why. Kept exact.
const GAPS: &[(&str, &str)] = &[];

/// What a scenario's frames put on ratatui's screen that the line rule above
/// cannot pick, as ratatui's snapshot shows it, and what must not show.
const CHECKS: &[(&str, &[&str], &[&str])] = &[
    // The markdown drawn, not its syntax.
    (
        "catalog-markdown",
        &[
            "Flaky tests",
            "• webhooks.retry races the retry timer",
            "• checkout.e2e times out on the preview host",
        ],
        &["**", "## "],
    ),
    // A turn the client never saw start still draws its answer, and not its placeholder id.
    ("reattach-since", &["⏺ resumed"], &["(detached)"]),
    // A gap is applied, not thrown away: the deltas either side of it, joined.
    ("seq-gap", &["one four"], &[]),
    // The channel re-pointed with one op: the new name, never the old.
    ("stream-surface", &["stream stderr"], &["stdout"]),
    // `core` opened by one op, `clients` still shut, the labels where they were.
    (
        "tree-surface",
        &["▾ harness", "    core", "    clients"],
        &["▸ core"],
    ),
    // The animation definition is kept, never drawn; the screen still draws.
    (
        "ui-anim",
        &["Type a message, or / for commands"],
        &["<svg", "viewBox", "graphite"],
    ),
    // An extension's model call is its own block, folded once finished: never the main loop's answer.
    (
        "ui-ext-segment",
        &["▸ ✓ git · model"],
        &["Retry webhooks on 5xx."],
    ),
];

/// A bundle of the shell's modules whose entry mounts one `OrreryTab`.
fn tab_bundle() -> Bundle {
    bundle_mounting(
        "import { mount } from \"nsh\";\nimport { OrreryTab } from \"catalog/index.js\";\nmount(OrreryTab, { id: \"t1\" });\n",
    )
}

/// The tab given the shell's view opener, which tells the host what it opened (`orrery.opened { key }`).
const OPENS: &str = "import { host, mount } from \"nsh\";\nimport { OrreryTab } from \"catalog/index.js\";\nmount(OrreryTab, { id: \"t1\", open: (key) => host.call(\"orrery.opened\", { key }) });\n";

/// The shell's modules, entered by `entry`.
fn bundle_mounting(entry: &str) -> Bundle {
    let mut chunks: Vec<Chunk> = orrery_app::bundles::shell_modules()
        .iter()
        .map(|(rel, code)| Chunk::source(orrery_app::compile::chunk_id(rel), (*code).to_owned()))
        .collect();
    let orrery = orrery_app::bundles::shell_modules()
        .iter()
        .find(|(r, _)| *r == "orrery.ts")
        .map(|(_, c)| (*c).to_owned())
        .expect("the shell has orrery.ts");
    chunks.push(Chunk::source("orrery", orrery));
    let caps = nsh_engine::parse_capabilities(r#"{ "host": ["orrery.*"] }"#).unwrap();
    Bundle::source(entry.to_owned())
        .with_chunks(chunks)
        .with_policy(Policy {
            harden: true,
            declared: Some(caps.clone()),
            granted: Some(caps),
        })
}

/// A host that attaches `t1` and sends `state` at once; every request a tab sends is recorded.
fn fake_host(state: Value, mono: bool) -> (HostChannel, Arc<Mutex<Vec<Value>>>) {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), json!("C:/p/shop"));
    params.insert("mono".into(), json!(mono));
    channel.set_params(params);
    let events = channel.clone();
    channel.handle("orrery.session.open", move |call| {
        let key = call.data()["key"].clone();
        let _ = events.send(
            "session.state",
            json!({ "key": key, "conn": 0, "state": state }),
        );
        call.resolve(json!({ "session": "sess-1", "conn": 0 }));
    });
    let sent = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&sent);
    channel.handle("orrery.session.send", move |call| {
        log.lock().unwrap().push(call.data()["request"].clone());
        call.resolve(Value::Null);
    });
    channel.handle("orrery.session.close", |call| call.resolve(Value::Null));
    (channel, sent)
}

/// The tab drawn into `cols` × `rows` cells until `done` holds of its rows
/// (or 4 s pass): the last frame, row by row.
fn draw(
    state: Value,
    cols: u16,
    rows: u16,
    colors: ColorDepth,
    done: impl Fn(&str) -> bool,
) -> Vec<String> {
    let (channel, _) = fake_host(state, colors == ColorDepth::Monochrome);
    let mut caps = TerminalCapabilities::default();
    caps.colors = colors;
    let mut options = AppOptions::default();
    options.capabilities = caps;
    options.host = channel;
    let mut view = AppView::new(options);
    let mut term = Terminal::new(TestBackend::new(cols, rows)).unwrap();
    term.draw(|f| view.render(f, f.area())).unwrap();
    view.load(tab_bundle()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        term.draw(|f| view.render(f, f.area())).unwrap();
        let buf = term.backend().buffer().clone();
        let lines: Vec<String> = (0..rows)
            .map(|y| {
                (0..cols)
                    .map(|x| buf[(x, y)].symbol().to_owned())
                    .collect::<String>()
            })
            .collect();
        let all = lines.join("\n");
        if (!all.contains("attaching") && done(&all)) || Instant::now() > deadline {
            view.stop();
            return lines;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Every string value under `v`.
fn strings(v: &Value, out: &mut String) {
    match v {
        Value::String(s) => {
            out.push_str(s);
            out.push('\n');
        }
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// ratatui's snapshot of a scenario, without its insta header.
fn ratatui_snapshot(name: &str) -> String {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ratatui/tests/snapshots")
        .join(format!("conformance__{name}.snap"));
    let text = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    text.split("\n---\n").nth(1).unwrap_or_default().to_owned()
}

/// What the host would send after the whole scenario: each frame folded into
/// a store and the host's thread as the tab's pump folds them, projected.
fn projected(steps: &[Step]) -> Value {
    let mut store = orrery_client::SurfaceStore::new();
    let mut thread = orrery_app::session::Thread::default();
    for step in steps {
        match step {
            Step::Event(frame) => {
                store.apply(frame);
                thread.fold(&store, frame.as_ref());
            }
            Step::Unknown { seq, what } => {
                store.apply_unknown(*seq, what);
            }
            Step::Expect(_) => {}
        }
    }
    thread.project(&store)
}

#[test]
fn every_conformance_scenario_shows_what_ratatui_shows() {
    let scenarios = load_all(&fixtures_dir()).expect("the fixtures load");
    assert_eq!(
        scenarios.len(),
        SCENARIO_COUNT,
        "the conformance set is the contract"
    );
    for (name, _, _) in CHECKS {
        assert!(
            scenarios.iter().any(|s| s.name == *name),
            "CHECKS names no scenario `{name}`"
        );
    }
    let mut passed = Vec::new();
    let mut failed = Vec::new();
    let (mut lines_checked, mut nothing_asked) = (0, Vec::new());
    for scenario in &scenarios {
        run(scenario).unwrap_or_else(|e| panic!("{e}"));
        let state = projected(&scenario.steps);
        let mut data = String::new();
        let raw = std::fs::read_to_string(&scenario.path).unwrap();
        for line in raw.lines().filter(|l| l.starts_with("{\"ev\"")) {
            strings(&serde_json::from_str::<Value>(line).unwrap(), &mut data);
        }
        let snapshot = ratatui_snapshot(&scenario.name);
        let (extra, absent) = CHECKS
            .iter()
            .find(|(n, _, _)| *n == scenario.name)
            .map_or((&[][..], &[][..]), |(_, p, a)| (*p, *a));
        for l in extra {
            assert!(
                snapshot.contains(l),
                "{}: `{l}` is not in ratatui's snapshot",
                scenario.name
            );
        }
        let mut want: BTreeSet<&str> = data
            .lines()
            .map(str::trim)
            // A lone short word is an id or a key more often than text: ratatui's
            // chrome says "history" and "agent" too.
            .filter(|l| (l.contains(' ') || l.chars().count() >= 8) && snapshot.contains(*l))
            .collect();
        want.extend(extra.iter().copied());
        lines_checked += want.len() + absent.len();
        if want.is_empty() {
            nothing_asked.push(scenario.name.clone());
        }
        let lines = draw(state, 100, 120, ColorDepth::TrueColor, |all| {
            want.iter().all(|w| all.contains(w))
        });
        let all = lines.join(
            "
",
        );
        let missing: Vec<&&str> = want.iter().filter(|w| !all.contains(**w)).collect();
        let shown: Vec<&&str> = absent.iter().filter(|a| all.contains(**a)).collect();
        if missing.is_empty() && shown.is_empty() {
            passed.push(scenario.name.clone());
        } else {
            failed.push((
                scenario.name.clone(),
                format!("{missing:?}, shows {shown:?}"),
            ));
        }
    }
    eprintln!(
        "catalog on nsh: {} of {} scenarios show what ratatui shows ({lines_checked} lines; nothing asked of {nothing_asked:?})",
        passed.len(),
        scenarios.len()
    );
    for (name, missing) in &failed {
        eprintln!("  FAIL {name}: missing {missing}");
    }
    assert!(
        nothing_asked.is_empty(),
        "these scenarios check nothing: give them CHECKS from ratatui's snapshot: {nothing_asked:?}"
    );
    let gaps: BTreeSet<&str> = GAPS.iter().map(|(n, _)| *n).collect();
    let now: BTreeSet<&str> = failed.iter().map(|(n, _)| n.as_str()).collect();
    let fixed: Vec<&&str> = gaps.difference(&now).collect();
    let new: Vec<&&str> = now.difference(&gaps).collect();
    assert!(
        new.is_empty(),
        "scenarios that stopped showing what they must: {new:?}"
    );
    assert!(
        fixed.is_empty(),
        "these pass now: take them out of GAPS: {fixed:?}"
    );
}

/// The last checkpoint's state of one scenario, projected.
fn scenario_state(name: &str) -> Value {
    let scenario = load_all(&fixtures_dir())
        .unwrap()
        .into_iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no scenario {name}"));
    run(&scenario).unwrap();
    projected(&scenario.steps)
}

/// A state with one prompt still open: the first `consent-prompt` checkpoint's turn.
fn open_prompt() -> Value {
    json!({
        "last_seq": 3, "live": "turn-1", "gaps": [], "bound": {},
        "turns": [{ "id": "turn-1", "settled": false, "cancelled": false, "error": null, "surfaces": [],
            "prompts": [{ "id": "prompt-1", "reason": "builtin.write wants to write docs/notes.md", "deadline_ms": 30000, "resolved": null }] }],
    })
}

fn headless(state: Value) -> (Headless, Arc<Mutex<Vec<Value>>>) {
    let (channel, sent) = fake_host(state, false);
    let mut config = EngineConfig::new(tab_bundle());
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport =
        nsh_core::Size::new(nsh_core::Points(100.0 * 8.0), nsh_core::Points(30.0 * 16.0));
    (Headless::start(config).expect("the tab starts"), sent)
}

#[test]
fn consent_is_drawn_by_the_app_and_answered_through_the_host() {
    let (mut app, sent) = headless(open_prompt());
    app.wait_for("text:/◆ builtin.write wants to write/")
        .unwrap();
    app.wait_for("text:/allow once/").unwrap();
    app.press("text:/allow once/").unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while sent.lock().unwrap().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let sent = sent.lock().unwrap();
    assert_eq!(
        sent[0],
        json!({ "t": "consent.answer", "prompt": "prompt-1", "answer": "allow-once" })
    );
}

#[test]
fn the_input_submits_a_turn_and_never_names_the_session() {
    let (mut app, sent) = headless(scenario_state("text-only"));
    app.wait_for("text:/three crates/").unwrap();
    app.type_text("text:/Type a message/", "fix the checkout test\n")
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while sent.lock().unwrap().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let sent = sent.lock().unwrap();
    assert_eq!(
        sent[0],
        json!({ "t": "turn.submit", "input": { "text": "fix the checkout test" } })
    );
}

/// The tab as the desktop client starts it (`params.desktop`): the board's drawing, in points.
fn headless_desktop(state: Value) -> (Headless, Arc<Mutex<Vec<Value>>>) {
    headless_desktop_with(state, tab_bundle(), |_| {})
}

/// As `headless_desktop`, from `bundle`, with more of the host's calls answered by `more`.
fn headless_desktop_with(
    state: Value,
    bundle: Bundle,
    more: impl FnOnce(&HostChannel),
) -> (Headless, Arc<Mutex<Vec<Value>>>) {
    let (channel, sent) = fake_host(state, false);
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), json!("C:/p/shop"));
    params.insert("mono".into(), json!(false));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    more(&channel);
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    // 480 points: the narrowest the desktop's centre gets.
    config.viewport = nsh_core::Size::new(nsh_core::Points(480.0), nsh_core::Points(640.0));
    (Headless::start(config).expect("the tab starts"), sent)
}

/// Waits up to 3 s for the first request the tab sends.
fn first_sent(sent: &Arc<Mutex<Vec<Value>>>) -> Value {
    let deadline = Instant::now() + Duration::from_secs(3);
    while sent.lock().unwrap().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    sent.lock().unwrap().first().cloned().unwrap_or(Value::Null)
}

#[test]
fn on_the_desktop_consent_is_a_card_answered_through_the_host() {
    let (mut app, sent) = headless_desktop(open_prompt());
    app.wait_for("text:/builtin.write wants to write/").unwrap();
    app.wait_for("text:/Allow once/").unwrap();
    app.wait_for("text:/Never/").unwrap();
    app.press("text:/Allow once/").unwrap();
    assert_eq!(
        first_sent(&sent),
        json!({ "t": "consent.answer", "prompt": "prompt-1", "answer": "allow-once" })
    );
}

#[test]
fn on_the_desktop_the_composer_submits_a_turn_and_draws_the_answer() {
    let (mut app, sent) = headless_desktop(scenario_state("text-only"));
    app.wait_for("text:/three crates/").unwrap();
    app.wait_for("text:/Send/").unwrap();
    // The desktop's composer takes several lines: the driver types a line break into it, so Enter is its own step.
    app.type_text("text:/Type a message/", "fix the checkout test")
        .unwrap();
    app.submit("text:/fix the checkout test/").unwrap();
    assert_eq!(
        first_sent(&sent),
        json!({ "t": "turn.submit", "input": { "text": "fix the checkout test" } })
    );
}

#[test]
fn on_the_desktop_a_tool_call_is_a_row_and_the_question_its_options() {
    let (mut app, _) = headless_desktop(scenario_state("tool-call"));
    app.wait_for("text:/builtin.read/").unwrap();
    app.wait_for("text:/Cargo.toml/").unwrap();
    let (mut app, sent) = headless_desktop(scenario_state("question-surface"));
    app.wait_for("text:/Which crate/").unwrap();
    app.press("text:/orrery-proto/").unwrap();
    let got = first_sent(&sent);
    assert_eq!(got["t"], json!("intent"), "{got}");
}

/// Every `name` call's data, recorded; answered with `answer`.
fn record(channel: &HostChannel, name: &str, answer: Value) -> Arc<Mutex<Vec<Value>>> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&log);
    channel.handle(name, move |call| {
        keep.lock().unwrap().push(call.data().clone());
        call.resolve(answer.clone());
    });
    log
}

#[test]
fn on_the_desktop_open_changes_opens_the_changes_view() {
    let mut state = scenario_state("text-only");
    state["changes"] = json!({ "files": [{ "path": "src/a.rs", "add": 3, "del": 1 }] });
    let mut opened = None;
    let (mut app, _) = headless_desktop_with(state, bundle_mounting(OPENS), |ch| {
        opened = Some(record(ch, "orrery.opened", Value::Null));
    });
    app.wait_for("text:/edited 1 file/").unwrap();
    app.press("text:open changes →").unwrap();
    // No Changes view is listed here: the JS one's key, which the shell says is missing when it is.
    assert_eq!(first_sent(&opened.unwrap())["key"], json!("changes:panel"));
}

#[test]
fn on_the_desktop_at_lists_the_folders_files_and_enter_inserts_one() {
    let mut files = None;
    let (mut app, sent) = headless_desktop_with(scenario_state("text-only"), tab_bundle(), |ch| {
        files = Some(record(
            ch,
            "orrery.files",
            json!({ "paths": ["src/main.rs", "src/lib.rs", "README.md"], "capped": false }),
        ));
    });
    let files = files.unwrap();
    app.wait_for("text:/three crates/").unwrap();

    // The paperclip starts a mention and lists the agent's folder; Escape closes it and keeps the text.
    app.press("label:Attach a file").unwrap();
    app.wait_for("text:Files in the agent's folder").unwrap();
    app.wait_for("text:README.md").unwrap();
    assert_eq!(first_sent(&files)["folder"], json!("C:/p/shop"));
    // Escape, which the focused field takes, closes it and keeps the text.
    app.press_key("Escape").unwrap();
    app.wait_for_gone(
        "text:Files in the agent's folder",
        Duration::from_millis(1500),
    )
    .unwrap();
    app.wait_for("text:/^@$/").unwrap();

    // Typed, it filters; Enter inserts the path instead of sending.
    app.type_text("text:/^@$/", "x look at @lib").unwrap();
    app.wait_for("text:src/lib.rs").unwrap();
    app.wait_for_gone("text:README.md", Duration::from_millis(1500))
        .unwrap();
    app.submit("text:/look at @lib/").unwrap();
    app.wait_for("text:/look at @src.lib.rs /").unwrap();
    assert!(
        sent.lock().unwrap().is_empty(),
        "Enter on a pick sent a turn"
    );

    // The arrows move the pick: down twice and up once is the second file.
    app.type_text("text:/look at @src.lib.rs /", "see @")
        .unwrap();
    app.wait_for("text:README.md").unwrap();
    app.press_key("Down").unwrap();
    app.press_key("Down").unwrap();
    app.press_key("Up").unwrap();
    app.submit("text:/see @$/").unwrap();
    app.wait_for("text:/see @src.lib.rs /").unwrap();
    assert!(
        sent.lock().unwrap().is_empty(),
        "Enter on a pick sent a turn"
    );
}

/// The Review view's shared `queue`, as the host hands it to the shell, with two comments for `agent`.
fn review_queue(agent: &str) -> Value {
    json!({ "ext": "review", "key": "queue", "value": { agent: {
        "agent": agent, "name": "Orrery", "cwd": "C:/p/shop", "machine": orrery_app::machines::LOCAL,
        "comments": [
            { "path": "src/a.rs", "header": "L:new:1", "where": "line 2", "text": "why two?" },
            { "path": "src/a.rs", "header": "@@ -10 +11,0 @@", "where": "lines 12-19", "text": "split this hunk" },
        ],
        "note": "ship it after",
        "message": "Review of your changes. Please address each comment: (the view's words)",
    } } })
}

/// Whether any text on screen contains `part`.
fn on_screen(app: &Headless, part: &str) -> bool {
    app.screen().texts().iter().any(|t| t.contains(part))
}

/// The tab with the host answering `orrery.viewShared` with `shared`; `orrery.viewCommand` posts recorded.
fn headless_review(shared: Value) -> (Headless, Arc<Mutex<Vec<Value>>>, Arc<Mutex<Vec<Value>>>) {
    let mut commands = None;
    let (app, sent) = headless_desktop_with(scenario_state("text-only"), tab_bundle(), |ch| {
        record(ch, "orrery.viewShared", shared);
        commands = Some(record(ch, "orrery.viewCommand", Value::Null));
    });
    (app, sent, commands.unwrap())
}

#[test]
fn on_the_desktop_the_review_card_shows_the_queue_kept_for_this_tab() {
    let (mut app, _, _) = headless_review(json!([review_queue("t1")]));
    app.wait_for("text:/Review · 2 comments in 1 file/")
        .unwrap();
    app.wait_for("text:src/a.rs").unwrap();
    app.wait_for("text:L2").unwrap();
    app.wait_for("text:L12-19").unwrap();
    app.wait_for("text:why two?").unwrap();
    app.wait_for("text:split this hunk").unwrap();
    app.wait_for("text:ship it after").unwrap();
}

#[test]
fn on_the_desktop_a_later_view_shared_event_updates_the_card() {
    let (mut app, _, _) = headless_review(json!([]));
    app.wait_for("text:/three crates/").unwrap();
    assert!(!on_screen(&app, "Review ·"), "a card with no queue");
    app.send_host_event("view.shared", review_queue("t1"))
        .unwrap();
    app.wait_for("text:/Review · 2 comments in 1 file/")
        .unwrap();
    let mut one = review_queue("t1");
    one["value"]["t1"]["comments"].as_array_mut().unwrap().pop();
    app.send_host_event("view.shared", one).unwrap();
    app.wait_for("text:/Review · 1 comment in 1 file/").unwrap();
    app.wait_for_gone("text:split this hunk", Duration::from_millis(1500))
        .unwrap();
}

#[test]
fn on_the_desktop_send_review_sends_the_views_message_as_one_turn_then_discards() {
    let (mut app, sent, commands) = headless_review(json!([review_queue("t1")]));
    app.wait_for("text:/Send review to Orrery/").unwrap();
    app.press("text:/Send review to Orrery/").unwrap();
    assert_eq!(
        first_sent(&sent),
        json!({ "t": "turn.submit", "input": { "text": "Review of your changes. Please address each comment: (the view's words)" } })
    );
    assert_eq!(
        first_sent(&commands),
        json!({ "key": "review:review", "name": "review.discard", "args": ["t1"] })
    );
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(sent.lock().unwrap().len(), 1, "more than the one turn");
    assert_eq!(
        commands.lock().unwrap().len(),
        1,
        "more than the one discard"
    );
}

#[test]
fn on_the_desktop_discard_asks_the_review_view_to_drop_this_tabs_comments() {
    let (mut app, sent, commands) = headless_review(json!([review_queue("t1")]));
    app.wait_for("text:Discard").unwrap();
    app.press("text:Discard").unwrap();
    assert_eq!(
        first_sent(&commands),
        json!({ "key": "review:review", "name": "review.discard", "args": ["t1"] })
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(sent.lock().unwrap().is_empty(), "Discard sent a turn");
}

#[test]
fn on_the_desktop_another_agents_queue_draws_no_card() {
    let (mut app, _, _) = headless_review(json!([review_queue("t9")]));
    app.wait_for("text:/three crates/").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    app.wait_for_gone("text:/Review ·/", Duration::from_millis(300))
        .unwrap();
    assert!(
        !on_screen(&app, "why two?"),
        "a card for another agent's queue"
    );
    // The same pipe draws it once the queue names this tab: the absence above was not a dead wire.
    app.send_host_event("view.shared", review_queue("t1"))
        .unwrap();
    app.wait_for("text:/Review · 2 comments/").unwrap();
}

#[test]
fn at_40_columns_and_without_colour_the_catalog_keeps_its_glyphs() {
    let lines = draw(
        scenario_state("catalog-badge"),
        40,
        30,
        ColorDepth::Monochrome,
        |all| all.contains("skipped"),
    );
    let all = lines.join("\n");
    for glyph in ["✓ passed", "✗ failing", "! flaky", "● running", "· skipped"] {
        assert!(all.contains(glyph), "{glyph} missing:\n{all}");
    }
    assert!(lines.iter().all(|l| l.chars().count() <= 40));
}

#[test]
fn a_json_surface_is_drawn_by_the_same_catalog() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("board.json"),
        r#"{"place":"pane.right","title":"PR board","state":{"open":"3 open"},"a2ui":{"version":"1.0","createSurface":{"surfaceId":"board","catalogId":"https://getorrery.dev/a2ui/catalog/v1.json","components":[{"id":"root","component":"Column","children":["h","n"]},{"id":"h","component":"Heading","text":"Pull requests"},{"id":"n","component":"Badge","text":{"@path":"/state/open"},"tone":"info"}]}}}"#,
    )
    .unwrap();
    let mut surface = orrery_app::session::json_surface(dir.path(), "./board.json").unwrap();
    surface["key"] = json!("prs:board");
    // Drawn in a tab whose state is a component node bound to it, as a placed surface arrives.
    let state = json!({
        "last_seq": 1, "live": null, "gaps": [], "turns": [],
        "ui": { "root": "root", "nodes": {
            "root": { "type": "layout", "mode": "fullscreen", "children": ["board"] },
            "board": { "type": "component", "component": "prs.board", "data": "/data/prs" } } },
        "bound": { "board": { "node": surface["node"] } },
    });
    let lines = draw(state, 80, 20, ColorDepth::TrueColor, |all| {
        all.contains("3 open")
    });
    let all = lines.join("\n");
    assert!(
        all.contains("Pull requests") && all.contains("● 3 open"),
        "{all}"
    );
    let refused = orrery_app::session::json_surface(dir.path(), "nope.json").unwrap_err();
    assert!(refused.contains("fix `path` under [surface]"), "{refused}");
}
