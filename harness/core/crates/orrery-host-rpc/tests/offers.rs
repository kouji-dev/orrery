//! Decisions 0010 and 0020 over the wire: an out-of-process guest registers
//! state and agent definitions the same way a native extension does, and
//! everything callable is a tool — one that may carry a command, called with
//! `tool/call`, told who called.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::offer::{Caller, ExtRegistry};
use orrery_host::ExtensionTable;
use orrery_host_rpc::RpcHost;
use orrery_proto::{ExtId, Grant, Layer, LoadOutcome, Outcome, Subject};

/// Call one of a loaded guest's tools, as `subject`, and return what it said.
async fn call(table: &ExtensionTable, tool: &str, subject: Subject) -> serde_json::Value {
    let ctx = orrery_tools::CallCtx::new(
        orrery_proto::CallId::new(),
        subject,
        orrery_proto::AgentScope {
            agent: "main".into(),
            branch: orrery_proto::BranchId::new(),
            tools: vec!["*".into()],
            grant: Grant::nothing(),
        },
        orrery_tools::ToolBudget::new(30_000, 1 << 20),
    );
    match table
        .call_tool(&tool.parse().unwrap(), serde_json::json!({}), &ctx)
        .await
        .unwrap()
    {
        Outcome::Ok { value, .. } => value.unwrap_or_default(),
        other => panic!("{tool}: {other:?}"),
    }
}

fn node_or_skip() -> bool {
    let found = std::process::Command::new("node")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !found {
        eprintln!("skipped: no `node` on PATH");
    }
    found
}

fn sdk() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/node/ext-sdk/src/index.mjs")
        .canonicalize()
        .expect("the SDK is in the tree")
}

/// A guest written with the SDK, offering one state key, one tool with a
/// command, and one agent definition, in a directory of its own.
fn guest(dir: &Path) {
    let url = format!(
        "file:///{}",
        sdk()
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
    );
    std::fs::write(
        dir.join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n[extension]\nid = \"lamp\"\nversion = \"0.1.0\"\n\n[requires]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("index.mjs"),
        format!(
            r#"import {{ defineExtension }} from "{url}";
export default defineExtension({{
  state: {{ on: {{ initial: false, visibility: "public" }} }},
  tools: {{
    flip: {{
      description: "Turn the lamp on or off",
      command: "lamp",
      async run(_input, ctx) {{
        const on = await ctx.state.get("on");
        await ctx.state.set("on", !on);
        return `lamp ${{!on ? "on" : "off"}} for ${{ctx.caller}}`;
      }},
    }},
  }},
  agents: {{ electrician: {{ description: "Fixes lamps", prompt: "You fix lamps.", tools: ["builtin.read"] }} }},
}});
"#
        ),
    )
    .unwrap();
}

#[tokio::test]
async fn a_node_guest_registers_and_answers_a_tool_with_a_command() {
    if !node_or_skip() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    guest(dir.path());
    let offers = ExtRegistry::new();
    // `[extensions.lamp]`: declared, so it offers its state and persona (decision 0010 §1).
    offers.set_config("lamp", serde_json::json!({}));
    let host = Arc::new(RpcHost::node());
    let id: ExtId = "lamp".parse().unwrap();
    host.install(&id, dir.path().to_path_buf());
    host.set_offers(offers.clone());
    let table = ExtensionTable::new();
    let manifest = Arc::new(ExtensionManifest::from_path(dir.path().join("orrery.toml")).unwrap());
    let outcome = table
        .load(host.clone(), manifest, Layer::Project, Grant::nothing())
        .await;
    assert!(
        matches!(outcome, LoadOutcome::Ok { .. }),
        "{outcome:?} (stderr: {:?})",
        host.stderr_tail(&id)
    );

    let (_, state, _) = offers.show("lamp").expect("it registered");
    assert_eq!(state.len(), 1);
    // The tool crosses the wire with its command (decision 0020).
    let mut registry = orrery_tools::Registry::new();
    table.register_into(&mut registry, &id);
    let flip = registry
        .entries()
        .find(|e| e.r#ref.name == "flip")
        .expect("the tool");
    assert_eq!(flip.spec.command.as_deref(), Some("lamp"));
    // Decision 0013: a Node guest's persona crosses the wire whole.
    let persona = offers
        .agent_definitions()
        .into_iter()
        .find(|d| d.name == "electrician")
        .expect("a persona");
    assert_eq!(persona.description.as_deref(), Some("Fixes lamps"));
    assert_eq!(persona.prompt.as_deref(), Some("You fix lamps."));
    assert_eq!(persona.tools, vec!["builtin.read".to_owned()]);

    let said = call(&table, "lamp.flip", Subject::Agent).await;
    assert_eq!(said, serde_json::json!("lamp on for agent:main"));
    let said = call(&table, "lamp.flip", Subject::Person).await;
    assert_eq!(
        said,
        serde_json::json!("lamp off for person"),
        "the guest is told who called"
    );
    assert_eq!(
        offers.state_read(&Caller::Person, "lamp", "on").unwrap(),
        serde_json::json!(false),
        "the guest's state/set reached the host"
    );

    orrery_host::ExtensionHost::unload(host.as_ref(), &id)
        .await
        .unwrap();
    assert!(
        offers.show("lamp").is_none(),
        "unloading removes what it registered"
    );
    assert!(offers.agent_definitions().is_empty(), "…its personas too");
}

/// A guest that watches another extension's key from a tool, keeping
/// what it hears and the `stop()` it was given.
fn watcher(dir: &Path) {
    let url = format!(
        "file:///{}",
        sdk()
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
    );
    std::fs::write(
        dir.join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n[extension]\nid = \"status\"\nversion = \"0.1.0\"\n\n[requires]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("index.mjs"),
        format!(
            r#"import {{ defineExtension }} from "{url}";
const heard = [];
let stop = null;
export default defineExtension({{
  tools: {{
    follow: {{ async run(_a, ctx) {{ stop = await ctx.watch("theme", "current", (v) => heard.push(v)); return "ok"; }} }},
    peek: {{ async run(_a, ctx) {{
      try {{ await ctx.watch("theme", "history", () => {{}}); return "watched"; }}
      catch (e) {{ return String(e.message ?? e); }}
    }} }},
    unfollow: {{ async run() {{ await stop(); return "stopped"; }} }},
    heard: {{ async run() {{ return heard; }} }},
  }},
}});
"#
        ),
    )
    .unwrap();
}

/// Decision 0016 over RPC: a Node guest calls `ctx.watch` — the same call a
/// native extension makes — is told the value now and each change, is
/// refused a private key by name, and `stop()` ends it.
#[tokio::test]
async fn a_node_guest_watches_another_extensions_state() {
    if !node_or_skip() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    watcher(dir.path());
    let offers = ExtRegistry::new();
    let theme = orrery_ext_api::offer::ExtCtx::new(offers.clone(), "theme", serde_json::json!({}));
    theme
        .state_shared(
            "current",
            serde_json::json!("dark"),
            orrery_ext_api::offer::Visibility::Public,
        )
        .unwrap()
        .keep();
    theme
        .state_private("history", serde_json::json!([]))
        .unwrap()
        .keep();

    let host = Arc::new(RpcHost::node());
    let id: ExtId = "status".parse().unwrap();
    host.install(&id, dir.path().to_path_buf());
    host.set_offers(offers.clone());
    let table = ExtensionTable::new();
    let manifest = Arc::new(ExtensionManifest::from_path(dir.path().join("orrery.toml")).unwrap());
    let outcome = table
        .load(host.clone(), manifest, Layer::Project, Grant::nothing())
        .await;
    assert!(
        matches!(outcome, LoadOutcome::Ok { .. }),
        "{outcome:?} (stderr: {:?})",
        host.stderr_tail(&id)
    );

    let status = |tool: &'static str| call(&table, tool, Subject::Person);
    assert_eq!(status("status.follow").await, serde_json::json!("ok"));
    theme
        .state_set("current", serde_json::json!("light"))
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        status("status.heard").await,
        serde_json::json!(["dark", "light"])
    );

    let refused = status("status.peek").await;
    assert!(
        refused
            .as_str()
            .unwrap_or_default()
            .contains("theme.history"),
        "{refused}"
    );

    assert_eq!(
        status("status.unfollow").await,
        serde_json::json!("stopped")
    );
    theme
        .state_set("current", serde_json::json!("dark"))
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        status("status.heard").await,
        serde_json::json!(["dark", "light"]),
        "stopped: nothing more"
    );

    orrery_host::ExtensionHost::unload(host.as_ref(), &id)
        .await
        .unwrap();
}

/// Decision 0016: the RPC wire has a method for every call
/// `harness/protocol/context-api.json` lists for an extension.
#[test]
fn the_rpc_wire_names_every_extension_call() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../protocol/context-api.json"
    ))
    .unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    // Every method the wire defines (decision 0073: extension and host calls alike).
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../orrery-ext-api/src/wire.rs"
    ))
    .unwrap();
    let methods: Vec<&str> = source
        .lines()
        .filter_map(|l| l.trim().strip_prefix("pub const "))
        .filter_map(|l| {
            l.split_once(": &str = \"")
                .map(|(_, v)| v.trim_end_matches("\";"))
        })
        .collect();
    for call in doc["calls"].as_array().unwrap() {
        // A client-only call, or one an SDK answers itself (`config.get`).
        if (call["client"] == serde_json::json!(true)
            && call["extension"] != serde_json::json!(true))
            || call["wire"] == serde_json::json!(false)
        {
            continue;
        }
        let wire = call["name"].as_str().unwrap().replace('.', "/");
        assert!(
            methods.contains(&wire.as_str()),
            "`{wire}` is in context-api.json but not on the RPC wire"
        );
    }
}

/// A guest that subscribes to the run's event bus from a tool.
fn subscriber(dir: &Path) {
    let url = format!(
        "file:///{}",
        sdk()
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
    );
    std::fs::write(
        dir.join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n[extension]\nid = \"tracer\"\nversion = \"0.1.0\"\n\n[requires]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("index.mjs"),
        format!(
            r#"import {{ defineExtension }} from "{url}";
const heard = [];
let stop = null;
export default defineExtension({{
  tools: {{
    follow: {{ async run(_a, ctx) {{ stop = await ctx.events.subscribe(["agent"], (r) => heard.push(r.t === "event" ? r.event.what : "lagged")); return "ok"; }} }},
    bad: {{ async run(_a, ctx) {{
      try {{ await ctx.events.subscribe(["nope"], () => {{}}); return "subscribed"; }}
      catch (e) {{ return String(e.message ?? e); }}
    }} }},
    unfollow: {{ async run() {{ await stop(); return "stopped"; }} }},
    heard: {{ async run() {{ return heard; }} }},
  }},
}});
"#
        ),
    )
    .unwrap();
}

/// Decision 0014 §5 over RPC: a Node guest subscribes by kind with
/// `ctx.events.subscribe`, gets only those kinds, a bad kind is refused by
/// name, and `stop()` ends it.
#[tokio::test]
async fn a_node_guest_subscribes_to_the_run_s_events() {
    if !node_or_skip() {
        return;
    }
    use orrery_ext_api::events::{BusEvent, EventKind};
    let dir = tempfile::tempdir().unwrap();
    subscriber(dir.path());
    let offers = ExtRegistry::new();
    let host = Arc::new(RpcHost::node());
    let id: ExtId = "tracer".parse().unwrap();
    host.install(&id, dir.path().to_path_buf());
    host.set_offers(offers.clone());
    let table = ExtensionTable::new();
    let manifest = Arc::new(ExtensionManifest::from_path(dir.path().join("orrery.toml")).unwrap());
    let outcome = table
        .load(host.clone(), manifest, Layer::Project, Grant::nothing())
        .await;
    assert!(
        matches!(outcome, LoadOutcome::Ok { .. }),
        "{outcome:?} (stderr: {:?})",
        host.stderr_tail(&id)
    );

    let tracer = |tool: &'static str| call(&table, tool, Subject::Person);
    assert_eq!(tracer("tracer.follow").await, serde_json::json!("ok"));
    offers
        .bus()
        .publish(BusEvent::new(EventKind::Agent, "spawned").agent("sub-1"));
    offers
        .bus()
        .publish(BusEvent::new(EventKind::Lock, "locked"));
    offers
        .bus()
        .publish(BusEvent::new(EventKind::Agent, "changed").agent("sub-1"));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        tracer("tracer.heard").await,
        serde_json::json!(["spawned", "changed"]),
        "only the kinds asked"
    );

    let refused = tracer("tracer.bad").await;
    assert!(
        refused
            .as_str()
            .unwrap_or_default()
            .contains("no event kind `nope`"),
        "{refused}"
    );

    assert_eq!(
        tracer("tracer.unfollow").await,
        serde_json::json!("stopped")
    );
    offers
        .bus()
        .publish(BusEvent::new(EventKind::Agent, "spawned").agent("sub-2"));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        tracer("tracer.heard").await,
        serde_json::json!(["spawned", "changed"]),
        "stopped: nothing more"
    );

    orrery_host::ExtensionHost::unload(host.as_ref(), &id)
        .await
        .unwrap();
}

/// A tree of two: `sub-1` is the guest's, `sub-2` another extension's.
#[derive(Default)]
struct TwoAgents {
    said: parking_lot::Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl orrery_ext_api::offer::AgentsFacade for TwoAgents {
    async fn spawn(
        &self,
        _parent: &str,
        _request: orrery_ext_api::offer::SpawnRequest,
    ) -> Result<String, String> {
        Err("not here".into())
    }
    fn list(&self) -> Vec<orrery_proto::AgentInfo> {
        ["sub-1", "sub-2"]
            .iter()
            .map(|id| orrery_proto::AgentInfo {
                id: (*id).to_owned(),
                parent: Some("main".into()),
                depth: 1,
                status: orrery_proto::AgentStatus::Busy {
                    task: "scan".into(),
                },
                availability: orrery_proto::Availability::Open,
                locked_by: None,
            })
            .collect()
    }
    fn limit_exceeded(&self, _key: &str, _asked: u64, _limit: u64) {}
    fn owner(&self, id: &str) -> Option<String> {
        Some(if id == "sub-1" { "keeper" } else { "other" }.to_owned())
    }
    async fn inspect(&self, id: &str, _thread: bool) -> Result<serde_json::Value, String> {
        Ok(serde_json::json!({ "agent": id, "state": "busy" }))
    }
    fn message(&self, from: &str, id: &str, text: &str) -> Result<serde_json::Value, String> {
        self.said.lock().push(format!("{from} → {id}: {text}"));
        Ok(serde_json::json!({ "to": id }))
    }
    fn stop(&self, by: &str, id: &str) -> Result<(), String> {
        self.said.lock().push(format!("{by} stopped {id}"));
        Ok(())
    }
}

/// Decision 0032 §2 over RPC: a Node guest lists, inspects, messages and
/// stops its own agents through `ctx.agents` — core's checks, as a native
/// extension gets them — and is refused another extension's agent by name.
#[tokio::test]
async fn a_node_guest_reaches_its_own_agents_only() {
    if !node_or_skip() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "file:///{}",
        sdk()
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
    );
    std::fs::write(
        dir.path().join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n[extension]\nid = \"keeper\"\nversion = \"0.1.0\"\n\n[requires]\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("index.mjs"),
        format!(
            r#"import {{ defineExtension }} from "{url}";
export default defineExtension({{
  tools: {{
    tend: {{ async run(_a, ctx) {{
      const kids = await ctx.agents.children();
      const look = await ctx.agents.inspect(kids[0].id);
      await ctx.agents.message(kids[0].id, "narrow it");
      await ctx.agents.stop(kids[0].id);
      let refused = "";
      try {{ await ctx.agents.stop("sub-2"); }} catch (e) {{ refused = String(e.message ?? e); }}
      return {{ kids: kids.map((k) => k.id), state: look.state, refused }};
    }} }},
  }},
}});
"#
        ),
    )
    .unwrap();
    let offers = ExtRegistry::new();
    let tree = Arc::new(TwoAgents::default());
    offers.set_agents(tree.clone());
    let host = Arc::new(RpcHost::node());
    let id: ExtId = "keeper".parse().unwrap();
    host.install(&id, dir.path().to_path_buf());
    host.set_offers(offers.clone());
    let table = ExtensionTable::new();
    let manifest = Arc::new(ExtensionManifest::from_path(dir.path().join("orrery.toml")).unwrap());
    let outcome = table
        .load(host.clone(), manifest, Layer::Project, Grant::nothing())
        .await;
    assert!(
        matches!(outcome, LoadOutcome::Ok { .. }),
        "{outcome:?} (stderr: {:?})",
        host.stderr_tail(&id)
    );

    let said = call(&table, "keeper.tend", Subject::Person).await;
    assert_eq!(said["kids"], serde_json::json!(["sub-1"]), "{said}");
    assert_eq!(said["state"], "busy");
    let refused = said["refused"].as_str().unwrap_or_default();
    assert!(
        refused.contains("not an agent `keeper` spawned") && refused.contains("sub-1"),
        "{said}"
    );
    assert_eq!(
        *tree.said.lock(),
        ["ext:keeper → sub-1: narrow it", "ext:keeper stopped sub-1"]
    );

    orrery_host::ExtensionHost::unload(host.as_ref(), &id)
        .await
        .unwrap();
}
