//! Decision 0016: the Rust native binding of the context API has every call
//! `harness/protocol/context-api.json` lists for an extension.

use std::sync::{Arc, Mutex};

use orrery_ext_api::offer::{AgentsFacade, ExtCtx, ExtRegistry, SpawnRequest, Visibility};
use orrery_proto::{AgentInfo, AgentStatus, Availability};
use serde_json::{Value, json};

/// A tree of three: `sub-1` is `status`'s, `sub-2` another extension's.
#[derive(Default)]
struct FakeTree {
    said: Mutex<Vec<String>>,
}

fn agent(id: &str, parent: Option<&str>) -> AgentInfo {
    AgentInfo {
        id: id.to_owned(),
        parent: parent.map(str::to_owned),
        depth: u32::from(parent.is_some()),
        status: AgentStatus::Busy { task: String::new() },
        availability: Availability::Open,
        locked_by: None,
    }
}

#[async_trait::async_trait]
impl AgentsFacade for FakeTree {
    async fn spawn(&self, _parent: &str, _request: SpawnRequest) -> Result<String, String> {
        Err("not here".to_owned())
    }
    fn list(&self) -> Vec<AgentInfo> {
        vec![agent("main", None), agent("sub-1", Some("main")), agent("sub-2", Some("main"))]
    }
    fn limit_exceeded(&self, _key: &str, _asked: u64, _limit: u64) {}
    fn owner(&self, id: &str) -> Option<String> {
        match id {
            "sub-1" => Some("status".to_owned()),
            "sub-2" => Some("other".to_owned()),
            _ => None,
        }
    }
    async fn inspect(&self, id: &str, thread: bool) -> Result<Value, String> {
        Ok(json!({ "agent": id, "thread": thread }))
    }
    fn message(&self, from: &str, id: &str, text: &str) -> Result<Value, String> {
        self.said.lock().unwrap().push(format!("{from} → {id}: {text}"));
        Ok(json!({ "to": id }))
    }
    fn stop(&self, by: &str, id: &str) -> Result<(), String> {
        self.said.lock().unwrap().push(format!("{by} stopped {id}"));
        Ok(())
    }
}

fn extension_calls() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../protocol/context-api.json"))
        .expect("the fixture is in the tree");
    let doc: Value = serde_json::from_str(&text).expect("it is JSON");
    doc["calls"]
        .as_array()
        .expect("a list of calls")
        .iter()
        .filter(|c| c["extension"] == json!(true))
        .map(|c| c["name"].as_str().expect("a name").to_owned())
        .collect()
}

#[tokio::test]
async fn the_native_binding_implements_every_extension_call() {
    let reg = ExtRegistry::new();
    let tree = Arc::new(FakeTree::default());
    reg.set_agents(tree.clone());
    let theme = ExtCtx::new(reg.clone(), "theme", json!({}));
    theme.state_shared("current", json!("dark"), Visibility::Public).unwrap().keep();
    let me = ExtCtx::new(reg.clone(), "status", json!({}));
    me.state_private("seen", json!(0)).unwrap().keep();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let mut watch = None;
    let mut subscription = None;
    for call in extension_calls() {
        match call.as_str() {
            "state.get" => assert_eq!(me.state_get("seen"), Some(json!(0))),
            "state.set" => me.state_set("seen", json!(1)).unwrap(),
            "state.watch" => {
                let h = heard.clone();
                watch = Some(me.watch("theme", "current", Arc::new(move |v| h.lock().unwrap().push(v.clone()))).unwrap());
                theme.state_set("current", json!("light")).unwrap();
            }
            "state.unwatch" => {
                watch.take().expect("watched first").dispose();
                theme.state_set("current", json!("dark")).unwrap();
            }
            "events.subscribe" => {
                let mut sub = me.events().subscribe(&[orrery_ext_api::events::EventKind::State]);
                theme.state_set("current", json!("light")).unwrap();
                assert!(matches!(sub.try_next(), Some(orrery_ext_api::events::Received::Event { .. })));
                subscription = Some(sub);
            }
            // Dropping a subscription is unsubscribing.
            "events.unsubscribe" => drop(subscription.take().expect("subscribed first")),
            // Decision 0032 §2: its own agents, and only those.
            "agents.children" => {
                let ids: Vec<String> = me.agents().children().into_iter().map(|a| a.id).collect();
                assert_eq!(ids, ["sub-1"]);
            }
            "agents.inspect" => {
                assert_eq!(me.agents().inspect("sub-1", true).await.unwrap()["thread"], json!(true));
                let refused = me.agents().inspect("sub-2", false).await.unwrap_err();
                assert!(refused.contains("not an agent `status` spawned") && refused.contains("sub-1"), "{refused}");
            }
            "agents.message" => {
                me.agents().message("sub-1", "narrow it to src/").unwrap();
                assert!(me.agents().message("main", "hi").is_err(), "main is nobody's child");
            }
            "agents.stop" => {
                me.agents().stop("sub-1").unwrap();
                assert!(me.agents().stop("sub-2").is_err());
                assert_eq!(
                    *tree.said.lock().unwrap(),
                    ["ext:status → sub-1: narrow it to src/", "ext:status stopped sub-1"]
                );
            }
            other => panic!("`{other}` is in context-api.json but not in the Rust native binding"),
        }
    }
    assert_eq!(heard.lock().unwrap()[..2], [json!("dark"), json!("light")]);
}
