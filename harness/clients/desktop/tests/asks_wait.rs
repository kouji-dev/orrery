//! What a view asks the person through the app (`app/ui/sdk/app.ts`) waits as long as they take: nsh gives a host
//! call 30 s, and a comment being written past that said "The comment box did not open".

use std::time::{Duration, SystemTime};

use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

const VIEW: &str = r#"import { desk, run, threads } from "@getorrery/app";
import { signal, Text, View } from "@getorrery/app/ui";
export default function Panel() {
  const said = signal("");
  const say = (what: string) => (r: { ok: boolean }) => said.update((s) => `${s} ${what}:${r.ok}`);
  const ask = () => {
    void threads.write({ file: "a.ts" }, undefined, "s-api").then(say("write"));
    void desk.closePane("p-1").then(say("close"));
    void run("agent.send", ["t-1", "hello"]).then(say("send"));
    said.set("asked");
  };
  return <View><Text onPress={ask}>ask</Text><Text>{said()}</Text></View>;
}
"#;

#[test]
fn a_question_to_the_person_has_no_time_limit() {
    let dir = std::env::temp_dir().join(format!("orrery-asks-wait-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("views")).unwrap();
    std::fs::write(dir.join("views/panel.tsx"), VIEW).unwrap();
    let channel = HostChannel::new();
    // Calls the person has not answered yet: kept, as a dropped one would be answered.
    let open = std::sync::Mutex::new(Vec::new());
    channel.handle("orrery.app", move |call| {
        match call.data()["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": null, "tabs": [], "desk": { "folders": [], "tabs": [], "panes": [],
                "sessions": [{ "id": "api", "sessionId": "s-api", "name": "api", "dir": "C:/p", "machine": "local", "running": true }] } })),
            "threads" | "tabs" | "run" => open.lock().unwrap().push(call),
            _ => call.resolve(Value::Null),
        }
    });
    channel.handle("orrery.view", |call| call.resolve(Value::Null));
    let bundle = orrery_app::bundles::view(&dir, "views/panel.tsx").expect("the view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.clock = Clock::manual(SystemTime::now());
    let mut app = Headless::start(config).expect("the view starts");
    app.wait_for("text:ask").unwrap();
    app.press("text:ask").unwrap();
    app.wait_for("text:asked").unwrap();
    app.run_for(Duration::from_secs(120)).unwrap();
    assert!(app.shows("asked"), "{:?}", app.screen().texts());
    assert!(
        !app.screen().texts().iter().any(|t| t.contains(":false")),
        "{:?}",
        app.screen().texts()
    );
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}
