//! Extensions' views, headless: compiled as the app compiles them, mounted on nsh's engine with a fake host on the
//! channel. No paid API, no real node.

use std::{
    sync::{Arc, Mutex},
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

fn cells(cols: f32, rows: f32) -> Size<Points> {
    Size::new(Points(cols * 8.0), Points(rows * 16.0))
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

#[test]
fn a_shipped_extension_s_views_run_unless_installed_or_asking_for_requires() {
    use orrery_app::extensions::{add_shipped_views, shipped_in};
    let write = |root: &std::path::Path, id: &str, requires: &str| {
        let dir = root.join(id);
        std::fs::create_dir_all(dir.join("views")).unwrap();
        std::fs::write(
            dir.join("views/panel.tsx"),
            "export default () => null;
",
        )
        .unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            format!(
                "api = \"orrery-ext/2\"
runtime = \"none\"

[extension]
id = \"{id}\"
version = \"0.1.0\"

[surface.{id}]
entry = \"views/panel.tsx\"
place = \"pane.left\"
title = \"P\"
{requires}"
            ),
        )
        .unwrap();
    };
    let shipped = tempfile::tempdir().unwrap();
    write(shipped.path(), "projects", "");
    write(
        shipped.path(),
        "asks",
        "
[requires]
spawn = [\"git\"]
",
    );
    let mut list = Vec::new();
    add_shipped_views(&mut list, shipped_in(shipped.path()));
    let ids: Vec<_> = list.iter().map(|i| i.id.clone()).collect();
    assert_eq!(
        ids,
        vec!["projects"],
        "the one asking for [requires] is skipped"
    );
    assert!(list[0].manifest.views.contains_key("projects"));

    // An installed one of the same id wins.
    let installed = tempfile::tempdir().unwrap();
    write(installed.path(), "projects", "");
    let mut mine = shipped_in(installed.path());
    add_shipped_views(&mut mine, shipped_in(shipped.path()));
    assert_eq!(mine.len(), 1);
    assert!(mine[0].dir.starts_with(installed.path()));
}
