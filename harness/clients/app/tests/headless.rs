//! The app, headless (plan 53 C7): the shell and a view on nsh's engine with no
//! terminal, a fake node answering on the host channel, and the shell's
//! terminal frames drawn into an in-memory ratatui buffer at 120, 80 and 40
//! columns, with and without colour. No paid API, no real node.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_platform_tui::{AppOptions, AppView, ColorDepth, TerminalCapabilities};
use nsh_testing::Headless;
use ratatui_core::{backend::TestBackend, terminal::Terminal};
use serde_json::{Value, json};

/// A node that holds `terminals`, finds Claude Code, and prints `output` to
/// any terminal attached. Every request is recorded.
fn fake_node(
    channel: &HostChannel,
    terminals: Value,
    output: &'static str,
    mono: bool,
) -> Arc<Mutex<Vec<Value>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), json!("C:/p/shop"));
    params.insert("leader".into(), json!("ctrl+space"));
    params.insert(
        "sizes".into(),
        json!({ "right": 39, "left": 32, "below": 10 }),
    );
    params.insert("mono".into(), json!(mono));
    params.insert("window".into(), json!(false));
    channel.set_params(params);
    let log = Arc::clone(&seen);
    let events = channel.clone();
    channel.handle("orrery.request", move |call| {
        let request = call.data().clone();
        log.lock().unwrap().push(request.clone());
        match request["t"].as_str().unwrap_or_default() {
            "terminal.list" => call.resolve(json!({ "terminals": terminals.clone() })),
            "terminal.open" => call.resolve(json!({ "terminal": "t-02" })),
            "terminal.attach" => {
                let terminal = request["terminal"].clone();
                let _ = events.send(
                    "terminal.output",
                    json!({ "terminal": terminal, "seq": 1, "text": output }),
                );
                call.resolve(json!({ "terminal": terminal, "seq": 1 }));
            }
            _ => call.resolve(json!({})),
        }
    });
    channel.handle("orrery.launchers", |call| {
        call.resolve(json!([
            { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "found": true },
            { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": [], "install": "https://example.test/codex", "found": false },
        ]));
    });
    channel.handle("orrery.views", |call| call.resolve(json!([])));
    channel.handle("orrery.extensions", |call| {
        call.resolve(json!({ "installed": [], "broken": [] }))
    });
    seen
}

fn cells(cols: f32, rows: f32) -> Size<Points> {
    Size::new(Points(cols * 8.0), Points(rows * 16.0))
}

fn shell(channel: HostChannel, cols: f32, rows: f32) -> Headless {
    let mut config = EngineConfig::new(orrery_app::bundles::shell());
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = cells(cols, rows);
    Headless::start(config).expect("the shell starts")
}

const ONE_AGENT: &str = r#"[{ "terminal": "t-01", "name": "claude · shop", "command": "claude", "cwd": "C:/p/shop", "state": "running" }]"#;

#[test]
fn first_run_asks_which_agent_in_which_folder() {
    let channel = HostChannel::new();
    let seen = fake_node(&channel, json!([]), "", false);
    let mut app = shell(channel, 120.0, 28.0);
    app.wait_for("text:/Start an agent/").unwrap();
    app.wait_for("text:/Claude Code +found on this computer/")
        .unwrap();
    app.wait_for("text:/Codex +not installed/").unwrap();
    app.wait_for("text:/Other command/").unwrap();
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .any(|r| r["t"] == "terminal.list")
    );
}

#[test]
fn starting_an_agent_opens_its_terminal_on_the_node() {
    let channel = HostChannel::new();
    let seen = fake_node(&channel, json!([]), "hello from claude", false);
    let mut app = shell(channel, 120.0, 28.0);
    app.wait_for("text:/Claude Code +found/").unwrap();
    app.press("text:Start").unwrap();
    app.wait_for("text:/claude · shop/").unwrap();
    let seen = seen.lock().unwrap();
    let open = seen
        .iter()
        .find(|r| r["t"] == "terminal.open")
        .expect("terminal.open sent");
    assert_eq!(open["command"], "claude");
    assert_eq!(open["cwd"], "C:/p/shop");
    assert!(
        seen.iter()
            .any(|r| r["t"] == "terminal.attach" && r["terminal"] == "t-02")
    );
}

#[test]
fn a_refused_view_call_is_shown_in_its_block() {
    let channel = HostChannel::new();
    fake_node(
        &channel,
        serde_json::from_str(ONE_AGENT).unwrap(),
        "",
        false,
    );
    let mut app = shell(channel, 120.0, 28.0);
    app.wait_for("text:/claude · shop/").unwrap();
    app.send_host_event(
        "views",
        json!([{
            "key": "changes:panel", "ext": "changes", "surface": "panel", "title": "Changes",
            "place": "pane.right", "dev": false, "state": "refused",
            "detail": { "why": "`changes` may not run `gh`: its [requires] spawn lists git only", "fix": "add \"gh\" to [requires] spawn in its orrery.toml" },
        }]),
    )
    .unwrap();
    app.wait_for("text:/◆ Refused/").unwrap();
    app.wait_for("text:/may not run `gh`.*Nothing ran/")
        .unwrap();
    app.wait_for("text:/add \"gh\" to \\[requires\\] spawn/")
        .unwrap();
}

/// A linked extension's folder with one view.
fn linked_view(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("views")).unwrap();
    std::fs::write(dir.path().join("views/panel.tsx"), source).unwrap();
    dir
}

fn view_app(dir: &std::path::Path, channel: HostChannel) -> Headless {
    let bundle = orrery_app::bundles::view(dir, "views/panel.tsx").expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = cells(39.0, 20.0);
    Headless::start(config).expect("the view starts")
}

#[test]
fn a_linked_view_renders_with_its_own_imports() {
    let dir = linked_view(
        r#"import { Text, View } from "@getorrery/app/ui";
import { focused } from "@getorrery/app";
import { label } from "./label";
export default function Panel() {
  return <View><Text>{label("Changes")}</Text><Text>{focused()?.name ?? "no agent"}</Text></View>;
}
"#,
    );
    std::fs::write(
        dir.path().join("views/label.ts"),
        "export const label = (s: string) => `${s} ready`;\n",
    )
    .unwrap();
    let channel = HostChannel::new();
    channel.handle("orrery.app", |call| {
        call.resolve(json!({ "focused": { "name": "claude · shop" }, "tabs": [] }))
    });
    let mut app = view_app(dir.path(), channel);
    app.wait_for("text:Changes ready").unwrap();
    app.wait_for("text:claude · shop").unwrap();
}

#[test]
fn a_view_hears_a_refusal_with_its_why_and_fix() {
    let dir = linked_view(
        r#"import { signal, Text } from "nsh";
import { exec } from "@getorrery/app";
export default function Panel() {
  const said = signal("asking");
  // A denial is a value (invariant 11): the promise resolves with it.
  exec("gh", ["run", "list"]).then((r) =>
    said.set(r.ok ? "ran" : "refused" in r ? `refused: ${r.refused.why} / ${r.refused.fix}` : `failed: ${r.error}`),
  );
  return <Text>{said()}</Text>;
}
"#,
    );
    let channel = HostChannel::new();
    let asked = Arc::new(Mutex::new(Value::Null));
    let log = Arc::clone(&asked);
    channel.handle("orrery.app", |call| {
        call.resolve(json!({ "focused": null, "tabs": [] }))
    });
    channel.handle("orrery.view", move |call| {
        *log.lock().unwrap() = call.data().clone();
        let reply = json!({ "t": "reply", "ok": false, "error": "refused", "refused": { "why": "may run git only", "fix": "add gh to [requires] spawn" } });
        call.reject(reply.to_string());
    });
    let mut app = view_app(dir.path(), channel);
    app.wait_for("text:refused: may run git only / add gh to [requires] spawn")
        .unwrap();
    assert_eq!(asked.lock().unwrap()["t"], "view.exec");
    assert_eq!(asked.lock().unwrap()["cmd"], "gh");
}

#[test]
fn a_view_that_does_not_compile_says_where() {
    let dir = linked_view("export default function Panel( { return <Text>broken</Text>; }\n");
    let err = orrery_app::bundles::view(dir.path(), "views/panel.tsx").unwrap_err();
    assert!(err.starts_with("views/panel.tsx:"), "{err}");
    let err = orrery_app::bundles::view(dir.path(), "views/missing.tsx").unwrap_err();
    assert!(err.contains("fix `entry`"), "{err}");
}

/// The shell drawn by the terminal backend into `cols` × `rows` cells, once
/// `want` shows (or the last frame after 10 s): each row as text.
fn frame(cols: u16, rows: u16, colors: ColorDepth, want: &str) -> Vec<String> {
    frame_with(cols, rows, colors, want, json!([]))
}

/// As [`frame`], with the host listing `views`.
fn frame_with(cols: u16, rows: u16, colors: ColorDepth, want: &str, views: Value) -> Vec<String> {
    let channel = HostChannel::new();
    fake_node(
        &channel,
        serde_json::from_str(ONE_AGENT).unwrap(),
        "  > fix the failing checkout test\r\n    12 passed\r\n",
        colors == ColorDepth::Monochrome,
    );
    channel.handle("orrery.views", move |call| call.resolve(views.clone()));
    let mut caps = TerminalCapabilities::default();
    caps.colors = colors;
    let mut options = AppOptions::default();
    options.capabilities = caps;
    options.host = channel;
    let mut view = AppView::new(options);
    let mut term = Terminal::new(TestBackend::new(cols, rows)).unwrap();
    term.draw(|f| view.render(f, f.area())).unwrap();
    view.load(orrery_app::bundles::shell()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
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
        if lines.iter().any(|l| l.contains(want)) || Instant::now() > deadline {
            view.stop();
            return lines;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_terminal_tab_shows_the_commands_output() {
    let lines = frame(120, 28, ColorDepth::TrueColor, "12 passed");
    assert!(lines.iter().any(|l| l.contains("12 passed")), "{lines:#?}");
    assert!(
        lines[0].contains("◉ orrery") && lines[0].contains("+ New agent"),
        "{}",
        lines[0]
    );
    assert!(
        // `running`: the node said nothing more (decision 0151).
        lines[1].contains("claude · shop") && lines[1].contains("● running"),
        "{}",
        lines[1]
    );
}

#[test]
fn at_80_columns_the_buttons_fold() {
    let lines = frame(80, 22, ColorDepth::TrueColor, "12 passed");
    assert!(
        lines[0].contains('+') && !lines[0].contains("New agent"),
        "{}",
        lines[0]
    );
    assert!(lines.last().unwrap().contains("t new"), "{lines:#?}");
}

#[test]
fn at_40_columns_the_title_bar_keeps_the_active_tab() {
    let lines = frame(40, 20, ColorDepth::TrueColor, "claude · shop");
    assert!(
        lines[0].starts_with(" ◉ ") && lines[0].contains("1 ● claude · shop"),
        "{}",
        lines[0]
    );
    assert!(lines.iter().all(|l| l.chars().count() <= 40));
}

#[test]
fn without_colour_buttons_are_in_brackets() {
    let lines = frame(80, 22, ColorDepth::Monochrome, "[+]");
    assert!(lines[0].contains("[+]"), "{}", lines[0]);
}

#[test]
fn at_80_columns_a_side_view_is_an_inner_tab_and_the_terminal_still_shows() {
    let changes = json!([{
        "key": "changes:panel", "ext": "changes", "surface": "panel", "title": "Changes",
        "place": "pane.right", "dev": true, "state": "ready", "detail": null,
    }]);
    let lines = frame_with(80, 22, ColorDepth::TrueColor, "12 passed", changes);
    assert!(
        lines[3].contains("Terminal") && lines[3].contains("Changes"),
        "{lines:#?}"
    );
    assert!(lines.iter().any(|l| l.contains("12 passed")), "{lines:#?}");
    assert!(lines.last().unwrap().contains("t new"), "{lines:#?}");
}

#[test]
fn a_view_imports_every_name_nsh_and_nsh_base_both_export() {
    // `keymap` is the one name both export (nsh 0.6.1); it must not be ambiguous.
    let dir = linked_view(
        r#"import { keymap, Text, Terminal } from "@getorrery/app/ui";
export default function Panel() {
  const stop = keymap.bind("ctrl+g", () => {});
  stop();
  return <Text>{typeof Terminal === "function" ? "keys bound" : "no Terminal"}</Text>;
}
"#,
    );
    let channel = HostChannel::new();
    channel.handle("orrery.app", |call| {
        call.resolve(json!({ "focused": null, "tabs": [] }))
    });
    let mut app = view_app(dir.path(), channel);
    app.wait_for("text:keys bound").unwrap();
}
