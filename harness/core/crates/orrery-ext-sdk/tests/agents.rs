//! Core's agent tree from a process extension: `ctx.agents_handle()` spawns,
//! lists and joins over `agents/*`, against a fake host on an in-memory pipe;
//! stopping the tool call stops its join on the host too.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::offer::{AgentsHandle, ExtCtx, SpawnContext, SpawnRequest};
use orrery_ext_api::wire;
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_jsonrpc::{Framing, Handler, Peer, RpcError, cancel};
use orrery_proto::Outcome;
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const MANIFEST: &str = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "delegator"
version = "0.1.0"

[provides]
tools = ["delegate"]
"#;

/// `delegate {task}`: list the run, spawn one attached child under the
/// calling agent, join it — the in-process API, unchanged.
#[derive(Default)]
struct Delegator {
    agents: Mutex<Option<AgentsHandle>>,
}

#[async_trait]
impl NativeExtension for Delegator {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![ToolDef::new("delegate")]
    }

    async fn register(&self, ctx: &ExtCtx) -> Result<(), HostError> {
        *self.agents.lock().unwrap() = Some(ctx.agents_handle());
        Ok(())
    }

    async fn call(&self, _tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError> {
        let tree = self
            .agents
            .lock()
            .unwrap()
            .as_ref()
            .and_then(AgentsHandle::get)
            .expect("a tree");
        let listed = tree.list().len();
        let request = SpawnRequest {
            task: input["task"].as_str().unwrap_or_default().to_owned(),
            context: SpawnContext::Summary,
            attached: true,
            max_turns: Some(4),
            ..SpawnRequest::default()
        };
        let parent = ctx.agent.clone().unwrap_or_default();
        let value = match tree.spawn(&parent, request).await {
            Ok(id) => match tree.join(&id).await {
                Ok(report) => json!({ "id": id, "report": report, "listed": listed }),
                Err(why) => json!({ "id": id, "refused": why }),
            },
            Err(why) => json!({ "refused": why }),
        };
        Ok(Outcome::Ok {
            surface: None,
            value: Some(value),
        })
    }
}

/// The host's tree: `hang` spawns a child whose join never ends.
#[derive(Default)]
struct Tree {
    spawned: Mutex<Vec<wire::AgentSpawnParams>>,
    joined: Notify,
    cancelled: Notify,
}

#[async_trait]
impl Handler for Tree {
    async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            wire::AGENTS_SPAWN => {
                let p: wire::AgentSpawnParams = serde_json::from_value(params).unwrap();
                let id = if p.task == "hang" {
                    "sub-hang"
                } else {
                    "sub-1"
                };
                self.spawned.lock().unwrap().push(p);
                Ok(json!({ "id": id }))
            }
            wire::AGENTS_LIST => Ok(json!([
                { "id": "main", "depth": 0, "status": { "state": "idle" }, "availability": "open" }
            ])),
            wire::AGENTS_JOIN if params["id"] == "sub-hang" => {
                self.joined.notify_one();
                std::future::pending().await
            }
            wire::AGENTS_JOIN => {
                Ok(json!({ "report": format!("{} is done", params["id"].as_str().unwrap()) }))
            }
            other => Err(RpcError::method_not_found(other)),
        }
    }

    async fn notify(&self, method: &str, params: Value) {
        if cancel::requested(method, &params).is_some() {
            self.cancelled.notify_one();
        }
    }
}

async fn start(tree: Arc<Tree>) -> Peer {
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let (br, bw) = tokio::io::split(b);
    let host = Peer::spawn(ar, aw, Framing::ContentLength, tree);
    tokio::spawn(orrery_ext_sdk::serve_on(
        Arc::new(Delegator::default()),
        br,
        bw,
        None,
    ));
    host.call(wire::LOAD, json!({}), &CancellationToken::new())
        .await
        .unwrap();
    host
}

async fn delegate(host: &Peer, task: &str, cancel: &CancellationToken) -> Result<Value, RpcError> {
    let params = json!(wire::CallParams {
        call: "call-1".to_owned(),
        tool: "delegate".to_owned(),
        input: json!({ "task": task }),
        budget: wire::CeilingWire {
            wall_clock_ms: 5_000,
            output_bytes: 1 << 20,
            memory_bytes: None,
            result_bytes: None,
        },
        caller: Some("agent:main".to_owned()),
        at: None,
    });
    let reply: wire::CallReply =
        serde_json::from_value(host.call(wire::CALL, params, cancel).await?).unwrap();
    match reply.outcome {
        Outcome::Ok {
            value: Some(value), ..
        } => Ok(value),
        other => panic!("expected a value, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_process_extension_spawns_lists_and_joins_a_child() {
    let tree = Arc::new(Tree::default());
    let host = start(tree.clone()).await;
    let value = delegate(&host, "review it", &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        value,
        json!({ "id": "sub-1", "report": "sub-1 is done", "listed": 1 })
    );
    let spawned = tree.spawned.lock().unwrap().clone();
    assert_eq!(spawned.len(), 1);
    let (parent, request) = spawned[0].clone().into_request().unwrap();
    assert_eq!(parent, "main", "the parent is the calling agent");
    assert_eq!(
        (request.context, request.attached, request.max_turns),
        (SpawnContext::Summary, true, Some(4))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stopping_the_call_stops_its_join_on_the_host() {
    let tree = Arc::new(Tree::default());
    let host = start(tree.clone()).await;
    let stop = CancellationToken::new();
    let running = tokio::spawn({
        let (host, stop) = (host.clone(), stop.clone());
        async move { delegate(&host, "hang", &stop).await }
    });
    tokio::time::timeout(Duration::from_secs(5), tree.joined.notified())
        .await
        .expect("the guest joined its child");
    stop.cancel();
    assert!(matches!(running.await.unwrap(), Err(RpcError::Cancelled)));
    tokio::time::timeout(Duration::from_secs(5), tree.cancelled.notified())
        .await
        .expect("the host was told to stop the join");
}
