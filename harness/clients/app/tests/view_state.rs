//! A JSX view's `machines()`, `settings()` and `shared(key)` (decision 0143 §1),
//! answered by the host's real `orrery.app` (`Core::serve_view`). No node.

use std::{path::Path, sync::Once};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use orrery_app::host::Core;
use serde_json::json;

static HOME: Once = Once::new();

/// One Orrery home for the whole binary, set before any test reads it: `[extensions.fx] limit = 3`.
fn home() {
    HOME.call_once(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        std::fs::write(dir.join("config.toml"), "[extensions.fx]\nlimit = 3\n").unwrap();
        // SAFETY: inside `call_once`, before any test of this binary starts a thread that reads it.
        unsafe { std::env::set_var("ORRERY_HOME", &dir) };
    });
}

/// `source` as `fx`'s view `key`, served by `core`.
fn view(core: &Core, dir: &Path, key: &str, source: &str) -> Headless {
    std::fs::create_dir_all(dir.join("views")).unwrap();
    std::fs::write(dir.join("views/panel.tsx"), source).unwrap();
    let channel = HostChannel::new();
    core.serve_view(&channel, key, "fx", "panel");
    let bundle = orrery_app::bundles::view(dir, "views/panel.tsx").expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(60.0 * 8.0), Points(10.0 * 16.0));
    Headless::start(config).expect("the view starts")
}

#[test]
fn machines_lists_every_machine_the_shell_knows() {
    home();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
    core.shared.lock().machines = json!([
        { "name": orrery_app::machines::LOCAL, "ssh": null, "local": true, "state": "connected" },
        { "name": "box", "ssh": "me@box", "local": false, "state": "lost" },
    ]);
    let dir = tempfile::tempdir().unwrap();
    let mut app = view(
        &core,
        dir.path(),
        "fx:panel",
        r#"import { Text } from "@getorrery/app/ui";
import { machines } from "@getorrery/app";
export default function Panel() {
  return <Text>{machines().map((m) => `${m.name}=${m.connected}`).join(" ")}</Text>;
}
"#,
    );
    app.wait_for("text:local=true box=false").unwrap();
    drop(rt);
}

#[test]
fn settings_are_the_extensions_table_of_config_toml() {
    home();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
    let dir = tempfile::tempdir().unwrap();
    let mut app = view(
        &core,
        dir.path(),
        "fx:panel",
        r#"import { Text } from "@getorrery/app/ui";
import { settings } from "@getorrery/app";
export default function Panel() {
  return <Text>{`limit ${settings().limit ?? "none"}`}</Text>;
}
"#,
    );
    app.wait_for("text:limit 3").unwrap();
    drop(rt);
}

#[test]
fn a_view_started_later_reads_what_was_shared_before() {
    home();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
    let first = tempfile::tempdir().unwrap();
    let mut a = view(
        &core,
        first.path(),
        "fx:a",
        r#"import { host, signal } from "nsh";
import { Text } from "@getorrery/app/ui";
import { setShared } from "@getorrery/app";
export default function Panel() {
  const said = signal("storing");
  setShared("count", 7);
  // Asked after the set: once it answers, the host holds the value.
  host.call("orrery.app", { op: "shared", key: "count" }).then((v) => said.set(`stored ${v}`));
  return <Text>{said()}</Text>;
}
"#,
    );
    a.wait_for("text:stored 7").unwrap();
    let second = tempfile::tempdir().unwrap();
    let mut b = view(
        &core,
        second.path(),
        "fx:b",
        r#"import { Text } from "@getorrery/app/ui";
import { shared } from "@getorrery/app";
export default function Panel() {
  return <Text>{`count ${shared("count") ?? "none"}`}</Text>;
}
"#,
    );
    b.wait_for("text:count 7").unwrap();
    drop(rt);
}
