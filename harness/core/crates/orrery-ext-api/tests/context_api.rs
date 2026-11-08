//! Decision 0016: the Rust native binding of the context API has every call
//! `harness/protocol/context-api.json` lists for an extension.

use std::sync::{Arc, Mutex};

use orrery_ext_api::facades::{
    ModelFacade, RunFacade, SessionFacade, TimerFacade, ToolsFacade, UiFacade,
};
use orrery_ext_api::offer::{AgentsFacade, ExtCtx, ExtRegistry, SpawnRequest, Visibility};
use orrery_ext_api::wire::{
    CallAt, ModelCallParams, ModelCallReply, RunSendParams, RunStatusReply, SessionAppendParams,
    SessionInfo, SessionReadParams, SessionReadReply, TimerSetParams, UiNotifyParams,
    UiStatusParams,
};
use orrery_proto::{AgentInfo, AgentStatus, Availability, BranchId, SendResult, UserInput};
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
        status: AgentStatus::Busy {
            task: String::new(),
        },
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
        vec![
            agent("main", None),
            agent("sub-1", Some("main")),
            agent("sub-2", Some("main")),
        ]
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
        self.said
            .lock()
            .unwrap()
            .push(format!("{from} → {id}: {text}"));
        Ok(json!({ "to": id }))
    }
    fn stop(&self, by: &str, id: &str) -> Result<(), String> {
        self.said.lock().unwrap().push(format!("{by} stopped {id}"));
        Ok(())
    }
}

/// Every host service, recording who asked for what.
#[derive(Default)]
struct FakeHost {
    said: Mutex<Vec<String>>,
}

impl FakeHost {
    fn log(&self, line: String) {
        self.said.lock().unwrap().push(line);
    }
}

#[async_trait::async_trait]
impl RunFacade for FakeHost {
    async fn send(&self, ext: &str, params: RunSendParams) -> Result<SendResult, String> {
        self.log(format!("{ext} sent {}", params.input.text));
        Ok(SendResult::Delivered)
    }
    async fn status(&self, _ext: &str) -> Result<RunStatusReply, String> {
        Ok(RunStatusReply::new("running", 1))
    }
}

#[async_trait::async_trait]
impl ModelFacade for FakeHost {
    async fn complete(
        &self,
        ext: &str,
        at: Option<&CallAt>,
        _params: ModelCallParams,
    ) -> Result<ModelCallReply, String> {
        self.log(format!(
            "{ext} completed at {:?}",
            at.map(|a| a.agent.clone())
        ));
        Ok(ModelCallReply::new(
            "fixture:echo",
            vec![],
            orrery_proto::Usage::default(),
        ))
    }
    async fn list(&self, _ext: &str) -> Result<Vec<String>, String> {
        Ok(vec!["fixture:echo".to_owned()])
    }
}

#[async_trait::async_trait]
impl SessionFacade for FakeHost {
    async fn info(&self, _ext: &str) -> Result<SessionInfo, String> {
        serde_json::from_value(json!({
            "session": orrery_proto::SessionId::new(), "branch": BranchId::new(),
            "workspace": "w", "profile": "default", "model": "fixture:echo", "window": 1000
        }))
        .map_err(|e| e.to_string())
    }
    async fn read(
        &self,
        _ext: &str,
        params: SessionReadParams,
    ) -> Result<SessionReadReply, String> {
        Ok(SessionReadReply {
            messages: vec![],
            next: params.after,
        })
    }
    async fn append(&self, ext: &str, params: SessionAppendParams) -> Result<String, String> {
        self.log(format!("{ext} appended {}", params.text));
        Ok("e1".to_owned())
    }
}

#[async_trait::async_trait]
impl ToolsFacade for FakeHost {
    async fn hide(&self, _ext: &str, tools: Vec<String>) -> Result<Vec<String>, String> {
        Ok(vec!["builtin.read".to_owned()]
            .into_iter()
            .filter(|t| !tools.contains(t))
            .collect())
    }
    async fn show(&self, _ext: &str, mut tools: Vec<String>) -> Result<Vec<String>, String> {
        tools.push("builtin.read".to_owned());
        Ok(tools)
    }
}

#[async_trait::async_trait]
impl UiFacade for FakeHost {
    async fn notify(&self, ext: &str, params: UiNotifyParams) -> Result<(), String> {
        self.log(format!("{ext} notified {}", params.text));
        Ok(())
    }
    async fn status(&self, ext: &str, params: UiStatusParams) -> Result<(), String> {
        self.log(format!("{ext} status {}={:?}", params.key, params.text));
        Ok(())
    }
}

#[async_trait::async_trait]
impl TimerFacade for FakeHost {
    async fn set(&self, _ext: &str, _params: TimerSetParams) -> Result<u64, String> {
        Ok(7)
    }
    async fn cancel(&self, _ext: &str, timer: u64) -> Result<bool, String> {
        Ok(timer == 7)
    }
}

fn extension_calls() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../protocol/context-api.json"
    ))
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

/// Extension calls this test does not drive. A name leaves this list the moment
/// its arm above is written.
const NOT_HERE: &[&str] = &[
    // Elsewhere: the broker, registration, workflows, providers, surfaces.
    "broker.list",
    "broker.read",
    "broker.write",
    "broker.spawn",
    "broker.check",
    "broker.fetch",
    "broker.fetchStream",
    "broker.credential",
    "broker.hasCredential",
    "ext.register",
    "ext.unregister",
    "ext.call",
    "workflow.step",
    "provider.event",
    "ui.surface",
    "agents.spawn",
    "agents.join",
    "agents.list",
    "agents.limit",
    "person.ask",
    "judge.complete",
    // Plan 41: the wire shape is here; the host's facade is W2.2, the SDKs W2.6.
    "ui.show",
    "ui.hide",
    // Plan 42: both SDKs send it over the wire (W2.6); `ExtCtx` gets it with the
    // host's store and its `UiFacade` method (W2.1).
    "ui.data",
];

#[tokio::test]
async fn the_native_binding_implements_every_extension_call() {
    let reg = ExtRegistry::new();
    let tree = Arc::new(FakeTree::default());
    reg.set_agents(tree.clone());
    let theme = ExtCtx::new(reg.clone(), "theme", json!({}));
    theme
        .state_shared("current", json!("dark"), Visibility::Public)
        .unwrap()
        .keep();
    let me = ExtCtx::new(reg.clone(), "status", json!({ "model": "fixture:echo" }));
    // Before the host wires anything, a call says what is missing.
    let unwired = me.run_status().await.unwrap_err();
    assert!(unwired.contains("set_run"), "{unwired}");
    let host = Arc::new(FakeHost::default());
    reg.set_run(host.clone());
    reg.set_model(host.clone());
    reg.set_session(host.clone());
    reg.set_tools(host.clone());
    reg.set_ui(host.clone());
    reg.set_timers(host.clone());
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
                watch = Some(
                    me.watch(
                        "theme",
                        "current",
                        Arc::new(move |v| h.lock().unwrap().push(v.clone())),
                    )
                    .unwrap(),
                );
                theme.state_set("current", json!("light")).unwrap();
            }
            "state.unwatch" => {
                watch.take().expect("watched first").dispose();
                theme.state_set("current", json!("dark")).unwrap();
            }
            "events.subscribe" => {
                let mut sub = me
                    .events()
                    .subscribe(&[orrery_ext_api::events::EventKind::State]);
                theme.state_set("current", json!("light")).unwrap();
                assert!(matches!(
                    sub.try_next(),
                    Some(orrery_ext_api::events::Received::Event { .. })
                ));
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
                assert_eq!(
                    me.agents().inspect("sub-1", true).await.unwrap()["thread"],
                    json!(true)
                );
                let refused = me.agents().inspect("sub-2", false).await.unwrap_err();
                assert!(
                    refused.contains("not an agent `status` spawned") && refused.contains("sub-1"),
                    "{refused}"
                );
            }
            "agents.message" => {
                me.agents().message("sub-1", "narrow it to src/").unwrap();
                assert!(
                    me.agents().message("main", "hi").is_err(),
                    "main is nobody's child"
                );
            }
            "agents.stop" => {
                me.agents().stop("sub-1").unwrap();
                assert!(me.agents().stop("sub-2").is_err());
                assert_eq!(
                    *tree.said.lock().unwrap(),
                    [
                        "ext:status → sub-1: narrow it to src/",
                        "ext:status stopped sub-1"
                    ]
                );
            }
            "config.get" => assert_eq!(me.config_get("model"), Some(json!("fixture:echo"))),
            "run.send" => {
                let sent = me
                    .send(RunSendParams::new(UserInput {
                        text: "go on".into(),
                        ..UserInput::default()
                    }))
                    .await;
                assert_eq!(sent.unwrap(), SendResult::Delivered);
            }
            "run.status" => assert_eq!(me.run_status().await.unwrap().pending, 1),
            "model.complete" => {
                let at = CallAt::new(orrery_proto::SessionId::new(), BranchId::new(), "main");
                assert_eq!(
                    me.complete(Some(&at), ModelCallParams::new(vec![]))
                        .await
                        .unwrap()
                        .model,
                    "fixture:echo"
                );
            }
            "model.list" => assert_eq!(me.models().await.unwrap(), ["fixture:echo"]),
            "session.info" => assert_eq!(me.session_info().await.unwrap().window, 1000),
            "session.read" => {
                let page = SessionReadParams {
                    grade: None,
                    branch: BranchId::new(),
                    after: Some("e9".into()),
                    limit: Some(5),
                };
                assert_eq!(
                    me.session_read(page).await.unwrap().next.as_deref(),
                    Some("e9")
                );
            }
            "session.append" => assert_eq!(
                me.session_append(SessionAppendParams::new("note"))
                    .await
                    .unwrap(),
                "e1"
            ),
            "tools.hide" => assert!(
                me.tools_hide(vec!["builtin.read".into()])
                    .await
                    .unwrap()
                    .is_empty()
            ),
            "tools.show" => assert_eq!(me.tools_show(vec![]).await.unwrap(), ["builtin.read"]),
            "ui.notify" => {
                let note: UiNotifyParams =
                    serde_json::from_value(json!({ "text": "saved" })).unwrap();
                me.ui_notify(note).await.unwrap();
            }
            "ui.status" => me
                .ui_status(UiStatusParams {
                    key: "goal".into(),
                    text: Some("2/3".into()),
                })
                .await
                .unwrap(),
            "timer.set" => assert_eq!(
                me.timer(TimerSetParams::new(1000, "tick")).await.unwrap(),
                7
            ),
            "timer.cancel" => assert!(me.timer_cancel(7).await.unwrap()),
            // Not part of the native context API this test drives: each has its own
            // tests where it lives (the broker, registration, workflows, providers),
            // or lands with plan 40 waves 2–3 (decision 0073 §4: listed first).
            other if NOT_HERE.contains(&other) => {}
            other => panic!("`{other}` is in context-api.json but not in the Rust native binding"),
        }
    }
    for name in NOT_HERE {
        assert!(
            extension_calls().iter().any(|c| c == name),
            "`{name}` is listed here but no longer in context-api.json: drop it"
        );
    }
    assert_eq!(heard.lock().unwrap()[..2], [json!("dark"), json!("light")]);
    let said = host.said.lock().unwrap();
    assert!(
        said.iter().all(|line| line.starts_with("status ")),
        "every call carries its extension: {said:?}"
    );
}
