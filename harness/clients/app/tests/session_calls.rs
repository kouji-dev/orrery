//! `orrery.sessions` and its calls from the window's own script, over a home on disk: the folder an installed
//! extension brings (decision 0215) and the lines the person's agent wrote (decision 0213). One test: `ORRERY_HOME` is
//! global to the process.

use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use orrery_app::host::Core;
use serde_json::{Value, json};

const SHELL: &str = r#"import { host, signal, Text } from "nsh";
const calls: [string, unknown][] = CALLS;
export default function Shell() {
  const said = signal("asking");
  (async () => {
    const out: unknown[] = [];
    for (const [name, data] of calls) out.push(await host.call(name, data).catch((e) => String(e)));
    host.post("test.done", out);
    said.set("done");
  })();
  return <Text>{said()}</Text>;
}
"#;

#[test]
fn an_installed_extension_brings_its_folder_and_the_written_lines_follow_their_rows() {
    let dir = tempfile::tempdir().unwrap();
    let (home, ws) = (dir.path().join("home"), dir.path().join("ws"));
    let ext = home.join("extensions").join("browser");
    std::fs::create_dir_all(ext.join("views")).unwrap();
    std::fs::create_dir_all(home.join("state")).unwrap();
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ext.join("orrery.toml"),
        "api = \"orrery-ext/2\"\nruntime = \"none\"\n\n[extension]\nid = \"browser\"\nversion = \"0.2.0\"\n\n[listing]\ntitle = \"Browser\"\n\n[pane.page]\nentry = \"views/page.tsx\"\ntitle = \"Web page\"\n\n[app.folder]\npane = \"page\"\nmany = true\n",
    )
    .unwrap();
    std::fs::write(
        home.join("config-ade.toml"),
        "[new-session.ask]\nagent = \"claude\"\n[[folders]]\nname = \"shop\"\nopen = true\n[[sessions]]\nname = \"api\"\nfolder = \"shop\"\nid = \"s-api\"\n",
    )
    .unwrap();
    let written = |text: &str| json!({ "text": text, "by": "Claude Code", "at": 1 });
    let lines = home.join("state").join("lines.json");
    std::fs::write(
        &lines,
        json!({
            "v": 1,
            "folders": { "shop": written("The shop's front") },
            "sessions": { "s-api": written("Refunds, half done") },
        })
        .to_string(),
    )
    .unwrap();
    // SAFETY: set before the runtime starts any thread that reads them; this binary has one test.
    unsafe {
        std::env::set_var("ORRERY_HOME", &home);
        std::env::set_var("ORRERY_HARNESS_BIN", dir.path().join("none"));
    }

    let rt = tokio::runtime::Runtime::new().unwrap();
    let core = Core::new(rt.handle().clone(), ws);
    orrery_app::sessions::serve(&core);
    let channel = HostChannel::clone(&core.shell);
    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    channel.handle("test.done", move |call| {
        let _ = tx.send(call.data().clone());
    });
    let calls = json!([
        ["orrery.sessions", null],
        ["orrery.folderSave", { "was": "shop", "name": "store" }],
        ["orrery.sessionRemove", { "name": "api" }],
        ["orrery.folderRemove", { "name": "Browser" }],
        ["orrery.folderRemove", { "name": "store" }],
    ]);
    let ui = dir.path().join("ui");
    std::fs::create_dir_all(ui.join("views")).unwrap();
    std::fs::write(
        ui.join("views/panel.tsx"),
        SHELL.replace("CALLS", &calls.to_string()),
    )
    .unwrap();
    let mut config = EngineConfig::new(
        orrery_app::bundles::view(&ui, "views/panel.tsx")
            .expect("it compiles")
            .with_policy(orrery_app::bundles::policy(
                r#"{ "host": ["orrery.*", "test.*"] }"#,
            )),
    );
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = nsh_core::Size::new(nsh_core::Points(400.0), nsh_core::Points(200.0));
    let mut app = Headless::start(config).expect("the script starts");
    app.wait_for("text:done").unwrap();
    let out = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();

    let first = &out[0];
    assert_eq!(first["added"], json!(["Browser"]), "{first}");
    assert_eq!(first["folders"][1]["view"], "browser:page");
    assert_eq!(first["folders"][0]["written"], "The shop's front");
    assert_eq!(first["folders"][0]["writtenBy"], "Claude Code");
    assert_eq!(first["sessions"][0]["written"], "Refunds, half done");
    assert_eq!(out[1]["folders"][0]["name"], "store");
    assert_eq!(
        out[1]["folders"][0]["written"], "The shop's front",
        "a rename keeps it"
    );
    assert!(
        out[3].as_str().unwrap().contains("turn Browser off"),
        "{}",
        out[3]
    );
    let left: Value = serde_json::from_str(&std::fs::read_to_string(&lines).unwrap()).unwrap();
    assert_eq!(
        (&left["folders"], &left["sessions"]),
        (&json!({}), &json!({})),
        "deleted rows take their lines along"
    );
}
