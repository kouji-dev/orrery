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
    frame_cells(cols, rows, colors, want, views).0
}

/// As [`frame_with`], with the cells too (their colours).
fn frame_cells(
    cols: u16,
    rows: u16,
    colors: ColorDepth,
    want: &str,
    views: Value,
) -> (Vec<String>, ratatui_core::buffer::Buffer) {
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
    // As the app in true colour: its own page as the terminal's surfaces (`tui::capabilities`).
    if colors == ColorDepth::TrueColor {
        caps.background_color = Some([0x0d, 0x0e, 0x10]);
        caps.foreground_color = Some([0xde, 0xe0, 0xe2]);
    }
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
        let mut buf = term.backend().buffer().clone();
        if colors == ColorDepth::TrueColor {
            orrery_app::tui::graphite(&mut buf, &[]);
        }
        let lines: Vec<String> = (0..rows)
            .map(|y| {
                (0..cols)
                    .map(|x| buf[(x, y)].symbol().to_owned())
                    .collect::<String>()
            })
            .collect();
        if lines.iter().any(|l| l.contains(want)) || Instant::now() > deadline {
            view.stop();
            return (lines, buf);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_terminal_tab_shows_the_commands_output() {
    let lines = frame(120, 28, ColorDepth::TrueColor, "12 passed");
    assert!(lines.iter().any(|l| l.contains("12 passed")), "{lines:#?}");
    assert!(
        lines[1].contains("◉rrery") && lines[1].contains("+ New agent"),
        "{}",
        lines[1]
    );
    assert!(
        // `running`: the node said nothing more (decision 0151).
        lines[2].contains("claude · shop") && lines[2].contains("● running"),
        "{}",
        lines[2]
    );
}

#[test]
fn the_chrome_draws_the_boards_colours() {
    use ratatui_core::style::Color;
    let (lines, buf) = frame_cells(120, 28, ColorDepth::TrueColor, "12 passed", json!([]));
    // The cell where `text` starts on row `y`.
    let at = |y: u16, text: &str| {
        let s = &lines[y as usize];
        let byte = s.find(text).unwrap_or_else(|| panic!("{text} not in {s}"));
        (s[..byte].chars().count() as u16, y)
    };
    // In true colour the ADE draws the boards' graphite itself (`tui::graphite`): the page, the ink and the
    // accents exactly; nsh's grays are steps over the page, within one of the tokens.
    let near = |c: Color, [r, g, b]: [u8; 3]| match c {
        Color::Rgb(x, y, z) => x.abs_diff(r) <= 1 && y.abs_diff(g) <= 1 && z.abs_diff(b) <= 1,
        _ => false,
    };
    let accent = Color::Rgb(0xc3, 0x9a, 0xfc);
    // `.pri`: + New agent, --accent-on on --accent-fill.
    let new_agent = &buf[at(1, "New agent")];
    assert_eq!(new_agent.bg, Color::Rgb(0xb0, 0x82, 0xf7));
    assert_eq!(new_agent.fg, Color::Rgb(0x0d, 0x0d, 0x0f));
    // `.bgp`: the title and key bars on --panel-2; `.b2`: a secondary button on --panel-3.
    let bar = buf[at(1, "rrery")].bg;
    // The brand: the mark in the accent as the wordmark's O, then the `beta` badge in the attention colour.
    assert_eq!(buf[at(1, "◉rrery")].fg, accent, "the mark");
    assert!(
        near(buf[at(1, "beta")].fg, [0xd9, 0xa4, 0x41]),
        "{:?}",
        buf[at(1, "beta")].fg
    );
    assert!(near(bar, [0x1d, 0x1e, 0x20]), "the bar: {bar:?}");
    assert_eq!(buf[at(27, "new agent")].bg, bar);
    let button = buf[at(1, "Extensions")].bg;
    assert!(
        near(button, [0x23, 0x24, 0x27]),
        "a secondary button: {button:?}"
    );
    // The body: --ink on --term-bg.
    let body = &buf[at(2, "claude · shop")];
    assert_eq!(
        (body.fg, body.bg),
        (Color::Rgb(0xde, 0xe0, 0xe2), Color::Rgb(0x0d, 0x0e, 0x10))
    );
    // `.tabon`: the shown tab's name in the accent, with its ✕; `.ac`: the key in the key bar.
    assert_eq!(buf[at(1, "claude · shop")].fg, accent, "the shown tab");
    assert!(lines[1].contains("claude · shop ✕ ▕"), "{}", lines[1]);
    // The shown tab is a box: on the accent's tint (lifted as the bar is), its top edge on the row above and
    // its right edge after its ✕, both in the accent.
    let tint = buf[at(1, "claude · shop")].bg;
    assert!(
        near(tint, [0x3c, 0x2c, 0x4e]),
        "the shown tab's tint: {tint:?}"
    );
    let (x, _) = at(1, "1 ● claude");
    assert_eq!(buf[(x, 0)].symbol(), "▁", "{}", lines[0]);
    assert_eq!(buf[(x, 0)].fg, accent, "its top edge");
    assert_eq!(buf[at(1, "▕")].fg, accent, "its right edge");
    assert!(
        lines[0].trim().chars().all(|c| c == '▁'),
        "only the edge on the first row: {}",
        lines[0]
    );
    assert_eq!(
        buf[at(27, "t new agent")].fg,
        accent,
        "a key of the key bar"
    );
    // `.bg-lv`: the tab's state on its tint, --sem-live on the boards' teal (a tint keeps its hue).
    let state = &buf[at(2, "running")];
    assert_eq!(
        (state.fg, state.bg),
        (Color::Rgb(0x3f, 0xb6, 0xc4), Color::Rgb(0x16, 0x2c, 0x30))
    );
}

#[test]
fn at_80_columns_the_buttons_fold() {
    let lines = frame(80, 22, ColorDepth::TrueColor, "12 passed");
    assert!(
        lines[1].contains('+') && !lines[1].contains("New agent"),
        "{}",
        lines[1]
    );
    assert!(lines.last().unwrap().contains("t new"), "{lines:#?}");
}

#[test]
fn at_40_columns_the_title_bar_keeps_the_active_tab() {
    let lines = frame(40, 20, ColorDepth::TrueColor, "claude · shop");
    assert!(
        lines[1].starts_with(" ◉ ") && lines[1].contains("1 ● claude · shop"),
        "{}",
        lines[1]
    );
    assert!(lines.iter().all(|l| l.chars().count() <= 40));
}

#[test]
fn without_colour_buttons_are_in_brackets() {
    let lines = frame(80, 22, ColorDepth::Monochrome, "[+]");
    assert!(lines[1].contains("[+]"), "{}", lines[1]);
}

#[test]
fn at_80_columns_a_side_view_is_an_inner_tab_and_the_terminal_still_shows() {
    let changes = json!([{
        "key": "changes:panel", "ext": "changes", "surface": "panel", "title": "Changes",
        "place": "pane.right", "dev": true, "state": "ready", "detail": null,
    }]);
    let lines = frame_with(80, 22, ColorDepth::TrueColor, "12 passed", changes);
    assert!(
        lines[4].contains("Terminal") && lines[4].contains("Changes"),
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

#[test]
fn a_linked_rust_view_being_built_says_so_over_the_last_good_one() {
    let changes = json!([{
        "key": "changes-rs:panel", "ext": "changes-rs", "surface": "panel", "title": "Changes",
        "place": "pane.right", "dev": true, "state": "building", "detail": null,
    }]);
    let lines = frame_with(120, 28, ColorDepth::TrueColor, "building…", changes);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("│ ◌ building… (the last good")),
        "{lines:#?}"
    );
}

/// A data-only launcher extension in `root/<id>`, as Orrery ships codex and pi.
fn launcher(root: &std::path::Path, id: &str, title: &str, detect: &str) {
    let dir = root.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("orrery.toml"),
        format!(
            "api = \"orrery-ext/2\"\nruntime = \"none\"\n\n[extension]\nid = \"{id}\"\nversion = \"0.1.0\"\n\n[[provides.launchers]]\nid = \"{id}\"\ntitle = \"{title}\"\ncommand = \"{id}\"\nargs = []\ndetect = [{detect}]\ninstall = \"https://example.test/{id}\"\n\n[requires]\nspawn = [\"{id}\"]\n"
        ),
    )
    .unwrap();
}

#[test]
fn new_agent_lists_the_launchers_that_come_with_orrery() {
    use orrery_app::extensions::{launchers, shipped_in};
    let shipped = tempfile::tempdir().unwrap();
    launcher(shipped.path(), "claude-code", "Claude Code", "");
    launcher(
        shipped.path(),
        "codex",
        "Codex",
        "\"orrery-no-such-program-xyz\"",
    );
    let list = launchers(&[], &shipped_in(shipped.path()));
    let titles: Vec<_> = list
        .iter()
        .map(|l| (l["title"].clone(), l["found"].clone(), l["shipped"].clone()))
        .collect();
    assert_eq!(
        titles,
        vec![
            (json!("Claude Code"), json!(true), json!(true)),
            (json!("Codex"), json!(false), json!(true))
        ]
    );

    // An installed (or linked) extension of the same id wins over the shipped one.
    let mine = tempfile::tempdir().unwrap();
    launcher(mine.path(), "codex", "My Codex", "");
    let both = launchers(&shipped_in(mine.path()), &shipped_in(shipped.path()));
    assert_eq!(both.len(), 2, "{both:#?}");
    assert!(
        both.iter()
            .any(|l| l["title"] == "My Codex" && l["shipped"] == false)
    );
    assert!(both.iter().all(|l| l["title"] != "Codex"));

    // New agent shows them with nothing installed: found first, the missing one with its link, then any command.
    let channel = HostChannel::new();
    fake_node(&channel, json!([]), "", false);
    channel.handle("orrery.launchers", move |call| call.resolve(json!(list)));
    let mut app = shell(channel, 120.0, 28.0);
    app.wait_for("text:/Claude Code +found on this computer/")
        .unwrap();
    app.wait_for("text:/Codex +not installed · https:.*example.test.codex/")
        .unwrap();
    app.wait_for("text:/Other command/").unwrap();
}

/// Typing reaches the agent (nsh 0.6.1's Terminal takes no typing in a
/// terminal, so the terminal client sends the keys as `typed`): the shell says
/// when the agent has the keys (`keysToAgent`), for an agent already running and
/// for one just started from New agent, and passes `typed` to its terminal as its
/// program reads it (application cursor keys, bracketed paste).
#[test]
fn typing_reaches_the_agents_terminal() {
    for start in [false, true] {
        let channel = HostChannel::new();
        let running = if start {
            json!([])
        } else {
            serde_json::from_str(ONE_AGENT).unwrap()
        };
        fake_node(&channel, running, "prompt> ", false);
        let typed = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = Arc::clone(&typed);
        channel.handle("orrery.input", move |call| {
            log.lock()
                .unwrap()
                .push(call.data()["text"].as_str().unwrap_or_default().to_owned());
        });
        let keys = Arc::new(Mutex::new(Vec::<bool>::new()));
        let log = Arc::clone(&keys);
        channel.handle("orrery.keysToAgent", move |call| {
            log.lock().unwrap().push(call.data()["on"] == true)
        });
        let events = channel.clone();
        let mut options = AppOptions::default();
        options.host = channel;
        let mut view = AppView::new(options);
        let mut term = Terminal::new(TestBackend::new(120, 28)).unwrap();
        term.draw(|f| view.render(f, f.area())).unwrap();
        view.load(orrery_app::bundles::shell()).unwrap();
        let text = |term: &Terminal<TestBackend>| {
            let buf = term.backend().buffer();
            (0..28u16)
                .map(|y| {
                    (0..120u16)
                        .map(|x| buf[(x, y)].symbol().to_owned())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let until =
            |view: &mut AppView, term: &mut Terminal<TestBackend>, done: &dyn Fn(&str) -> bool| {
                let deadline = Instant::now() + Duration::from_secs(10);
                loop {
                    term.draw(|f| view.render(f, f.area())).unwrap();
                    if done(&text(term)) || Instant::now() > deadline {
                        return done(&text(term));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            };
        if start {
            assert!(
                until(&mut view, &mut term, &|t| t
                    .contains("found on this computer")),
                "{}",
                text(&term)
            );
            view.handle(nsh_platform_tui::Input::Key {
                key: "Enter".into(),
                modifiers: nsh_platform_tui::Modifiers::default(),
                release: false,
            });
        }
        assert!(
            until(&mut view, &mut term, &|t| t.contains("prompt>")),
            "start={start}\n{}",
            text(&term)
        );
        let on = || keys.lock().unwrap().last().copied();
        assert!(
            until(&mut view, &mut term, &|_| on() == Some(true)),
            "start={start}: keysToAgent {:?}",
            keys.lock().unwrap()
        );
        let terminal = if start { "t-02" } else { "t-01" };
        let send = |text: &str, paste: bool| {
            let _ = events.send("typed", json!({ "text": text, "paste": paste }));
        };
        let count = || typed.lock().unwrap().len();
        send("ls\r", false);
        assert!(
            until(&mut view, &mut term, &|_| count() >= 1),
            "start={start}: nothing typed"
        );
        // The program asks for application cursor keys and bracketed paste.
        let _ = events.send(
            "terminal.output",
            json!({ "terminal": terminal, "seq": 2, "text": "\x1b[?1h\x1b[?2004h" }),
        );
        until(&mut view, &mut term, &|_| false);
        send("\x1b[A", false);
        send("a\rb", true);
        assert!(
            until(&mut view, &mut term, &|_| count() >= 3),
            "start={start}: {:?}",
            typed.lock().unwrap()
        );
        view.stop();
        assert_eq!(
            *typed.lock().unwrap(),
            ["ls\r", "\x1bOA", "\x1b[200~a\rb\x1b[201~"],
            "start={start}"
        );
    }
}

/// A block's state badges sit on the boards' tints: `.bg-at` (refused) and `.bg-er` (stopped), each in its
/// own colour. (`the_chrome_draws_the_boards_colours` has `.bg-lv`.)
#[test]
fn a_blocks_badges_draw_the_boards_tints() {
    use ratatui_core::style::Color;
    for (state, text, detail, fg, bg) in [
        (
            "refused",
            "Refused",
            json!({ "why": "it may not run gh", "fix": "add gh" }),
            [0xd9, 0xa4, 0x41],
            [0x32, 0x29, 0x19],
        ),
        (
            "stopped",
            "This view stopped",
            json!("it panicked"),
            [0xe0, 0x6c, 0x7a],
            [0x33, 0x1f, 0x23],
        ),
    ] {
        let views = json!([{
            "key": "changes:panel", "ext": "changes", "surface": "panel", "title": "Changes",
            "place": "pane.right", "dev": false, "state": state, "detail": detail,
        }]);
        let (lines, buf) = frame_cells(120, 28, ColorDepth::TrueColor, text, views);
        let (y, l) = lines
            .iter()
            .enumerate()
            .find(|(_, l)| l.contains(text))
            .unwrap_or_else(|| panic!("{state}: {lines:#?}"));
        let cell = &buf[(l[..l.find(text).unwrap()].chars().count() as u16, y as u16)];
        let rgb = |[r, g, b]: [u8; 3]| Color::Rgb(r, g, b);
        assert_eq!((cell.fg, cell.bg), (rgb(fg), rgb(bg)), "{state}");
    }
}

/// The boards' greys: muted text is `--ink-3` (`.d`), a block's edge and its ✕ `--ink-4` (`.dd`).
#[test]
fn the_greys_are_the_boards() {
    use ratatui_core::style::Color;
    let views = json!([{
        "key": "changes:panel", "ext": "changes", "surface": "panel", "title": "Changes",
        "place": "pane.right", "dev": false, "state": "ready", "detail": null,
    }]);
    let (lines, buf) = frame_cells(120, 28, ColorDepth::TrueColor, "12 passed", views);
    let at = |y: usize, text: &str| {
        let s = &lines[y];
        let byte = s.find(text).unwrap_or_else(|| panic!("{text} not in {s}"));
        (s[..byte].chars().count() as u16, y as u16)
    };
    assert_eq!(
        buf[at(2, "this computer")].fg,
        Color::Rgb(0x8a, 0x8b, 0x8c),
        "muted text"
    );
    assert_eq!(
        buf[at(27, "new agent")].fg,
        Color::Rgb(0x8a, 0x8b, 0x8c),
        "muted text on a bar"
    );
    // An edge of a tab that is not shown is `--ink-4` too (here the only tab is shown: its edge is the accent's).
    assert_eq!(
        buf[at(1, "▕")].fg,
        Color::Rgb(0xc3, 0x9a, 0xfc),
        "the shown tab's edge"
    );
    let edge = lines
        .iter()
        .position(|l| l.contains('│'))
        .unwrap_or_else(|| panic!("{lines:#?}"));
    assert_eq!(
        buf[at(edge + 1, "│")].fg,
        Color::Rgb(0x68, 0x69, 0x6b),
        "a block's edge: {}",
        lines[edge + 1]
    );
}

/// The tints a person reaches by using the shell, on the boards' colours: the layout bar (`.bg-ac`), the
/// notice after Done (`.bg-ok`) and the filter shown in Extensions (`.sel`).
#[test]
fn the_shells_tints_draw_the_boards_colours() {
    use nsh_platform_tui::{Input, Modifiers};
    use ratatui_core::style::Color;
    let channel = HostChannel::new();
    fake_node(
        &channel,
        serde_json::from_str(ONE_AGENT).unwrap(),
        "  12 passed\r\n",
        false,
    );
    channel.handle("orrery.views", |call| {
        call.resolve(json!([{
            "key": "changes:panel", "ext": "changes", "surface": "panel", "title": "Changes",
            "place": "pane.right", "dev": false, "state": "ready", "detail": null,
        }]))
    });
    channel.handle("orrery.layout", |call| {
        call.resolve(json!({ "file": "config-ade.toml" }))
    });
    let events = channel.clone();
    let mut options = AppOptions::default();
    options.capabilities =
        orrery_app::tui::capabilities(|k| (k == "WT_SESSION").then(|| "1".to_owned()));
    options.host = channel;
    let mut view = AppView::new(options);
    let mut term = Terminal::new(TestBackend::new(120, 28)).unwrap();
    term.draw(|f| view.render(f, f.area())).unwrap();
    view.load(orrery_app::bundles::shell()).unwrap();
    let mut cell = |view: &mut AppView, text: &str| -> Option<(Color, Color)> {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            term.draw(|f| view.render(f, f.area())).unwrap();
            let mut buf = term.backend().buffer().clone();
            orrery_app::tui::graphite(&mut buf, &[]);
            for y in 0..28u16 {
                let line: String = (0..120u16)
                    .map(|x| buf[(x, y)].symbol().to_owned())
                    .collect();
                if let Some(byte) = line.find(text) {
                    let c = &buf[(line[..byte].chars().count() as u16, y)];
                    return Some((c.fg, c.bg));
                }
            }
            if Instant::now() > deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let leader = |k: &str| {
        let _ = events.send("leader", json!({ "key": null }));
        let _ = events.send("leader", json!({ "key": k }));
    };
    let rgb = |n: u32| Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8);
    cell(&mut view, "12 passed");
    leader("l");
    assert_eq!(
        cell(&mut view, "Layout "),
        Some((rgb(0xc39afc), rgb(0x2c1c3e))),
        "the layout bar"
    );
    view.handle(Input::Key {
        key: "Enter".into(),
        modifiers: Modifiers::default(),
        release: false,
    });
    assert_eq!(
        cell(&mut view, "✓ Layout saved"),
        Some((rgb(0x57c98a), rgb(0x192c24))),
        "the notice"
    );
    leader("e");
    assert_eq!(
        cell(&mut view, " All "),
        Some((rgb(0xdee0e2), rgb(0x20172c))),
        "the filter shown"
    );
    view.stop();
}
