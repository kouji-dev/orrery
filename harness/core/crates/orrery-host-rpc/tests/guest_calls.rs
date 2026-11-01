//! Plan 40 W3.1: a guest's `session/*`, `model/*`, `run/*`, `timer/*`,
//! `tools/*`, `ui/*` and `person/ask` reach the registry's facades over the
//! RPC bridge, as the calling extension, behind its `[requires]` aspects.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::facades::{
    ModelFacade, RunFacade, SessionFacade, TimerFacade, ToolsFacade, UiFacade,
};
use orrery_ext_api::offer::{ExtRegistry, PersonAsker};
use orrery_ext_api::wire::{
    CallAt, ModelCallParams, ModelCallReply, RunSendParams, RunStatusReply, SessionAppendParams,
    SessionInfo, SessionReadParams, SessionReadReply, TimerSetParams, UiNotifyParams,
    UiStatusParams,
};
use orrery_ext_api::{DeniesEverything, EntryId, ExtensionManifest};
use orrery_host_rpc::{BrokerBridge, in_memory_pair, protocol};
use orrery_jsonrpc::{Handler, Peer, RpcError};
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const EXT: &str = "acme";

/// Every facade at once, recording who called and answering in kind.
#[derive(Default)]
struct Fake {
    seen: Mutex<Vec<String>>,
}

impl Fake {
    fn saw(&self, what: &str, ext: &str) {
        assert_eq!(ext, EXT, "{what} is called as the extension");
        self.seen.lock().push(what.to_owned());
    }
}

#[async_trait]
impl RunFacade for Fake {
    async fn send(
        &self,
        ext: &str,
        params: RunSendParams,
    ) -> Result<orrery_proto::SendResult, String> {
        self.saw(&format!("send:{}", params.input.text), ext);
        Ok(orrery_proto::SendResult::Queued)
    }
    async fn status(&self, ext: &str) -> Result<RunStatusReply, String> {
        self.saw("status", ext);
        Ok(RunStatusReply::new("running", 2))
    }
}

#[async_trait]
impl ModelFacade for Fake {
    async fn complete(
        &self,
        ext: &str,
        at: Option<&CallAt>,
        _: ModelCallParams,
    ) -> Result<ModelCallReply, String> {
        self.saw(
            &format!("complete:{}", at.map_or("-", |a| a.agent.as_str())),
            ext,
        );
        let events = vec![orrery_provider::ModelEvent::TextDelta { text: "hi".into() }];
        Ok(ModelCallReply::new(
            "fixture:echo",
            events,
            orrery_proto::Usage::default(),
        ))
    }
    async fn list(&self, ext: &str) -> Result<Vec<String>, String> {
        self.saw("list", ext);
        Ok(vec!["fixture:echo".into()])
    }
}

#[async_trait]
impl SessionFacade for Fake {
    async fn info(&self, ext: &str) -> Result<SessionInfo, String> {
        self.saw("info", ext);
        serde_json::from_value(json!({
            "session": orrery_proto::SessionId::new(),
            "branch": orrery_proto::BranchId::new(),
            "workspace": "w", "profile": "p", "model": "fixture:echo", "window": 1000,
        }))
        .map_err(|e| e.to_string())
    }
    async fn read(&self, ext: &str, params: SessionReadParams) -> Result<SessionReadReply, String> {
        self.saw(&format!("read:{:?}", params.limit), ext);
        Ok(SessionReadReply {
            messages: Vec::new(),
            next: Some("e-2".into()),
        })
    }
    async fn append(&self, ext: &str, params: SessionAppendParams) -> Result<EntryId, String> {
        self.saw(&format!("append:{}", params.text), ext);
        Ok("e-1".into())
    }
}

#[async_trait]
impl ToolsFacade for Fake {
    async fn hide(&self, ext: &str, tools: Vec<String>) -> Result<Vec<String>, String> {
        self.saw(&format!("hide:{}", tools.join(",")), ext);
        Ok(vec!["read".into()])
    }
    async fn show(&self, ext: &str, tools: Vec<String>) -> Result<Vec<String>, String> {
        self.saw(&format!("show:{}", tools.join(",")), ext);
        Ok(vec!["read".into(), "bash".into()])
    }
}

#[async_trait]
impl UiFacade for Fake {
    async fn notify(&self, ext: &str, params: UiNotifyParams) -> Result<(), String> {
        self.saw(&format!("notify:{}", params.text), ext);
        Ok(())
    }
    async fn status(&self, ext: &str, params: UiStatusParams) -> Result<(), String> {
        self.saw(&format!("ui-status:{}", params.key), ext);
        Ok(())
    }
}

#[async_trait]
impl TimerFacade for Fake {
    async fn set(&self, ext: &str, params: TimerSetParams) -> Result<u64, String> {
        self.saw(&format!("timer:{}", params.tag), ext);
        Ok(9)
    }
    async fn cancel(&self, ext: &str, timer: u64) -> Result<bool, String> {
        self.saw(&format!("cancel:{timer}"), ext);
        Ok(true)
    }
}

/// Answers with the first choice, or `typed` when there are none.
struct Asker;

#[async_trait]
impl PersonAsker for Asker {
    async fn ask(&self, _: &str, choices: &[String]) -> Result<String, String> {
        Ok(choices.first().cloned().unwrap_or_else(|| "typed".into()))
    }
}

/// Draws every kind itself: answers JSON for `many` and `form`.
struct KindAsker;

#[async_trait]
impl PersonAsker for KindAsker {
    async fn ask(&self, _: &str, _: &[String]) -> Result<String, String> {
        Err("asked without a kind".into())
    }

    async fn ask_kind(&self, params: &protocol::PersonAskParams) -> Result<String, String> {
        Ok(match &params.kind {
            Some(protocol::AskKind::Form { .. }) => r#"{"name":"Ada"}"#.to_owned(),
            Some(protocol::AskKind::Choose {
                many: true,
                choices,
            }) => serde_json::to_string(choices).unwrap(),
            _ => "one".to_owned(),
        })
    }
}

/// The guest's side: the notifications the host sends it.
#[derive(Default)]
struct Guest(Mutex<Vec<(String, Value)>>);

#[async_trait]
impl Handler for Guest {
    async fn notify(&self, method: &str, params: Value) {
        self.0.lock().push((method.to_owned(), params));
    }
}

fn manifest(requires: &str) -> Arc<ExtensionManifest> {
    let src = format!(
        "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n[extension]\nid = \"{EXT}\"\nversion = \"0.1.0\"\n\n\
         [provides]\ntools = [\"t\"]\n\n[requires]\n{requires}\n"
    );
    Arc::new(ExtensionManifest::from_toml_str(&src, "acme/orrery.toml").expect("it parses"))
}

const ALL: &str =
    "model = true\n\"run.send\" = true\n\"session.read\" = true\n\"session.write\" = true";

struct Rig {
    fake: Arc<Fake>,
    guest: Arc<Guest>,
    peer: Peer,
    _host: Peer,
}

impl Rig {
    async fn call(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        self.peer
            .call(method, params, &CancellationToken::new())
            .await
    }
}

fn rig(requires: &str, wired: bool) -> Rig {
    rig_asking(requires, wired, Arc::new(Asker))
}

fn rig_asking(requires: &str, wired: bool, asker: Arc<dyn PersonAsker>) -> Rig {
    let fake = Arc::new(Fake::default());
    let offers = ExtRegistry::new();
    if wired {
        offers.set_run(fake.clone());
        offers.set_model(fake.clone());
        offers.set_session(fake.clone());
        offers.set_tools(fake.clone());
        offers.set_ui(fake.clone());
        offers.set_timers(fake.clone());
        offers.set_asker(asker);
    }
    let bridge = Arc::new(
        BrokerBridge::new(EXT.parse().unwrap(), Arc::new(DeniesEverything))
            .with_offers(Some(offers))
            .with_manifest(manifest(requires)),
    );
    let guest = Arc::new(Guest::default());
    let (host, peer) = in_memory_pair(bridge.clone(), guest.clone());
    bridge.set_peer(host.clone());
    Rig {
        fake,
        guest,
        peer,
        _host: host,
    }
}

#[tokio::test]
async fn every_method_reaches_its_facade_as_the_extension() {
    let r = rig(ALL, true);
    assert_eq!(
        r.call(protocol::SESSION_INFO, json!({})).await.unwrap()["window"],
        1000
    );
    let read = r
        .call(
            protocol::SESSION_READ,
            json!({ "branch": orrery_proto::BranchId::new(), "limit": 5 }),
        )
        .await;
    assert_eq!(read.unwrap()["next"], "e-2");
    assert_eq!(
        r.call(protocol::SESSION_APPEND, json!({ "text": "note" }))
            .await
            .unwrap(),
        json!({ "entry": "e-1" })
    );
    assert_eq!(
        r.call(protocol::MODEL_LIST, json!({})).await.unwrap()["models"],
        json!(["fixture:echo"])
    );
    let reply = r
        .call(protocol::MODEL_COMPLETE, json!({ "messages": [] }))
        .await
        .unwrap();
    assert_eq!(reply["model"], "fixture:echo");
    assert_eq!(
        reply["events"].as_array().map(Vec::len),
        Some(1),
        "unstreamed, the events come in the reply"
    );
    assert_eq!(
        r.call(protocol::RUN_SEND, json!({ "input": { "text": "go" } }))
            .await
            .unwrap(),
        json!("queued")
    );
    assert_eq!(
        r.call(protocol::RUN_STATUS, json!({})).await.unwrap()["pending"],
        2
    );
    assert_eq!(
        r.call(
            protocol::TIMER_SET,
            json!({ "after_ms": 10, "tag": "tick" })
        )
        .await
        .unwrap(),
        json!({ "timer": 9 })
    );
    assert_eq!(
        r.call(protocol::TIMER_CANCEL, json!({ "timer": 9 }))
            .await
            .unwrap(),
        json!({ "cancelled": true })
    );
    assert_eq!(
        r.call(protocol::TOOLS_HIDE, json!({ "tools": ["bash"] }))
            .await
            .unwrap()["visible"],
        json!(["read"])
    );
    assert_eq!(
        r.call(protocol::TOOLS_SHOW, json!({ "tools": ["bash"] }))
            .await
            .unwrap()["visible"],
        json!(["read", "bash"])
    );
    assert_eq!(
        r.call(
            protocol::UI_NOTIFY,
            json!({ "level": "warn", "text": "hey" })
        )
        .await
        .unwrap(),
        json!({})
    );
    assert_eq!(
        r.call(protocol::UI_STATUS, json!({ "key": "k", "text": "on" }))
            .await
            .unwrap(),
        json!({})
    );
    assert_eq!(
        *r.fake.seen.lock(),
        [
            "info",
            "read:Some(5)",
            "append:note",
            "list",
            "complete:-",
            "send:go",
            "status",
            "timer:tick",
            "cancel:9",
            "hide:bash",
            "show:bash",
            "notify:hey",
            "ui-status:k",
        ]
    );
}

#[tokio::test]
async fn a_streamed_completion_sends_its_events_down_and_names_where_it_ran() {
    let r = rig(ALL, true);
    let at = CallAt::new(
        orrery_proto::SessionId::new(),
        orrery_proto::BranchId::new(),
        "sub-1",
    );
    let reply = r
        .call(
            protocol::MODEL_COMPLETE,
            json!({ "messages": [], "stream": 4, "at": at }),
        )
        .await
        .unwrap();
    assert_eq!(
        reply["events"],
        json!([]),
        "streamed, the reply carries none"
    );
    assert_eq!(*r.fake.seen.lock(), ["complete:sub-1"]);
    // The notification is sent before the answer; give the reader a moment.
    for _ in 0..100 {
        if !r.guest.0.lock().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let got = r.guest.0.lock().clone();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, protocol::MODEL_EVENT);
    assert_eq!(got[0].1["stream"], 4);
}

#[tokio::test]
async fn a_missing_aspect_is_refused_naming_it_and_how_to_grant_it() {
    let r = rig("", true);
    for (method, params, aspect) in [
        (protocol::MODEL_COMPLETE, json!({ "messages": [] }), "model"),
        (
            protocol::RUN_SEND,
            json!({ "input": { "text": "go" } }),
            "run.send",
        ),
        (
            protocol::SESSION_READ,
            json!({ "branch": orrery_proto::BranchId::new() }),
            "session.read",
        ),
        (
            protocol::SESSION_APPEND,
            json!({ "text": "x" }),
            "session.write",
        ),
    ] {
        match r.call(method, params).await {
            Err(RpcError::Rpc { message, data, .. }) => {
                assert!(
                    message.contains(aspect) && message.contains("[requires]"),
                    "{method}: {message}"
                );
                assert_eq!(data.unwrap()["aspect"], aspect);
            }
            other => panic!("{method}: expected a refusal, got {other:?}"),
        }
    }
    assert!(
        r.fake.seen.lock().is_empty(),
        "nothing refused reached a facade"
    );
    // Its own spawned agent is its to message without the grant.
    let to_own = r
        .call(
            protocol::RUN_SEND,
            json!({ "input": { "text": "go" }, "to": "sub-1" }),
        )
        .await;
    assert!(to_own.is_ok(), "{to_own:?}");
}

#[tokio::test]
async fn an_unwired_facade_says_which_setter_is_missing() {
    let r = rig(ALL, false);
    match r
        .call(protocol::TOOLS_HIDE, json!({ "tools": ["x"] }))
        .await
    {
        Err(RpcError::Rpc { message, .. }) => assert!(message.contains("set_tools"), "{message}"),
        other => panic!("expected an error, got {other:?}"),
    }
    // `ui/*` before the UI is wired is held for it, not refused (decision 0088 §5).
    assert!(
        r.call(protocol::UI_NOTIFY, json!({ "text": "hey" }))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn session_read_naming_a_grade_stays_the_graders() {
    let r = rig(ALL, true);
    let answer = r
        .call(
            protocol::SESSION_READ,
            json!({ "grade": 1, "branch": orrery_proto::BranchId::new() }),
        )
        .await;
    assert!(answer.is_err(), "no graders here: {answer:?}");
    assert!(
        r.fake.seen.lock().is_empty(),
        "the session facade was not asked"
    );
}

#[tokio::test]
async fn person_ask_takes_a_kind() {
    let r = rig(ALL, true);
    let confirm = r
        .call(
            protocol::PERSON_ASK,
            json!({ "question": "ok?", "kind": { "t": "confirm" } }),
        )
        .await;
    assert_eq!(confirm.unwrap(), json!("yes"));
    let many = r
        .call(protocol::PERSON_ASK, json!({ "question": "which?", "kind": { "t": "choose", "choices": ["a", "b"], "many": true } }))
        .await;
    assert_eq!(many.unwrap(), json!(["a"]));
    let text = r
        .call(
            protocol::PERSON_ASK,
            json!({ "question": "name?", "kind": { "t": "text" } }),
        )
        .await;
    assert_eq!(text.unwrap(), json!("typed"));
    let form = r
        .call(
            protocol::PERSON_ASK,
            json!({ "question": "f", "kind": { "t": "form", "fields": [] } }),
        )
        .await;
    assert!(form.is_err(), "{form:?}");
    let plain = r
        .call(
            protocol::PERSON_ASK,
            json!({ "question": "pick", "choices": ["x"] }),
        )
        .await;
    assert_eq!(plain.unwrap(), json!("x"));
}

#[tokio::test]
async fn kinds_reach_the_asker_whole_and_json_answers_come_back_as_json() {
    let r = rig_asking(ALL, true, Arc::new(KindAsker));
    let form = r
        .call(
            protocol::PERSON_ASK,
            json!({ "question": "who?", "kind": { "t": "form", "fields": [] } }),
        )
        .await;
    assert_eq!(form.unwrap(), json!({ "name": "Ada" }));
    let many = r
        .call(protocol::PERSON_ASK, json!({ "question": "which?", "kind": { "t": "choose", "choices": ["a", "b"], "many": true } }))
        .await;
    assert_eq!(many.unwrap(), json!(["a", "b"]));
    let text = r
        .call(
            protocol::PERSON_ASK,
            json!({ "question": "name?", "kind": { "t": "text" } }),
        )
        .await;
    assert_eq!(text.unwrap(), json!("one"));
}
