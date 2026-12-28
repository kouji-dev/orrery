//! A tiny `NativeExtension` served over an in-memory pipe, the host played by
//! a bare `orrery_jsonrpc::Peer`: load, call, a broker round trip, `$/cancel`
//! and `ext/shutdown`.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::allowlist::CommandAllowlist;
use orrery_ext_api::offer::{ExtCtx, Visibility};
use orrery_ext_api::view::ViewDecl;
use orrery_ext_api::wire;
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ReadRequest, ToolDef};
use orrery_jsonrpc::{Framing, Handler, Id, Peer, RpcError, cancel};
use orrery_proto::{CancelReason, Outcome};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// `ext/load` sets the process-wide config, so tests that load run one at a time.
static LOADS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const MANIFEST: &str = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "probe"
version = "0.1.0"

[provides]
tools = ["echo", "peek", "wait", "pause"]
"#;

/// `echo` hands its input back, `peek` reads a file through the broker, `wait`
/// runs until it is cancelled and says so on `stopped`, `pause` sleeps for
/// `ms` unless it is cancelled. `register` offers one state key, `turns`.
#[derive(Default)]
struct Probe {
    stopped: Arc<Notify>,
}

#[async_trait]
impl NativeExtension for Probe {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![
            ToolDef::new("echo").described("hands its input back"),
            ToolDef::new("peek"),
            ToolDef::new("wait"),
            ToolDef::new("pause"),
        ]
    }

    async fn register(&self, ctx: &ExtCtx) -> Result<(), HostError> {
        // `keep`: the key lives as long as the extension, not as this guard.
        if let Ok(key) = ctx.state_shared("turns", json!(0), Visibility::Public) {
            key.keep();
        }
        if let Ok(section) = ctx.prompt_section("probe", "The probe is here.") {
            section.keep();
        }
        if let Ok(view) = ctx.view(ViewDecl::floor("error")) {
            view.keep();
        }
        if let Ok(policy) = ctx.command_allowlist("ls-only", ls_only()) {
            policy.keep();
        }
        ctx.subscribes(&[orrery_ext_api::events::EventKind::Turn]);
        Ok(())
    }

    async fn call(&self, tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError> {
        Ok(match tool {
            "echo" => Outcome::Ok {
                surface: None,
                value: Some(input),
            },
            "peek" => match ctx.broker.read(ReadRequest::new("notes.txt", 64)).await {
                Ok(chunk) => Outcome::Ok {
                    surface: None,
                    value: Some(json!(String::from_utf8_lossy(&chunk.bytes))),
                },
                Err(e) => e.into_outcome(),
            },
            "budget" => Outcome::Ok {
                surface: None,
                value: Some(json!(ctx.budget)),
            },
            "pause" => {
                let ms = input["ms"].as_u64().unwrap_or(0);
                tokio::select! {
                    () = tokio::time::sleep(Duration::from_millis(ms)) => Outcome::Ok {
                        surface: None,
                        value: Some(json!("paused")),
                    },
                    () = ctx.cancel.cancelled() => Outcome::Cancelled { reason: CancelReason::User },
                }
            }
            _ => {
                ctx.cancel.cancelled().await;
                self.stopped.notify_one();
                Outcome::Cancelled {
                    reason: CancelReason::User,
                }
            }
        })
    }
}

fn ls_only() -> CommandAllowlist {
    CommandAllowlist {
        agent: "probe".into(),
        tool: "builtin.bash".into(),
        patterns: vec!["ls *".into()],
        written: "ls *".into(),
    }
}

/// The host's side: accepts `ext/hello`, answers `broker/read`.
struct Host;

#[async_trait]
impl Handler for Host {
    async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            orrery_ext_sdk::HELLO if params["token"] == "secret" => Ok(json!({})),
            orrery_ext_sdk::HELLO => Err(RpcError::invalid_params("wrong token")),
            wire::BROKER_READ => {
                let p: wire::ReadParams = serde_json::from_value(params).unwrap();
                assert_eq!(p.path, "notes.txt");
                Ok(json!(wire::ReadReply::from_bytes(
                    b"from the host",
                    true,
                    Some(13)
                )))
            }
            other => Err(RpcError::method_not_found(other)),
        }
    }
}

/// The host's peer, and the guest serving `ext` on the other end.
fn start(ext: Probe) -> (Peer, JoinHandle<std::io::Result<()>>) {
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let (br, bw) = tokio::io::split(b);
    let host = Peer::spawn(ar, aw, Framing::ContentLength, Arc::new(Host));
    let guest = tokio::spawn(orrery_ext_sdk::serve_on(
        Arc::new(ext),
        br,
        bw,
        Some("secret".to_owned()),
    ));
    (host, guest)
}

async fn call(
    host: &Peer,
    tool: &str,
    input: Value,
    cancel: &CancellationToken,
) -> Result<Outcome, RpcError> {
    let params = json!(wire::CallParams {
        call: format!("call-{tool}"),
        tool: tool.to_owned(),
        input,
        budget: wire::CeilingWire {
            wall_clock_ms: 5_000,
            output_bytes: 1 << 20,
            memory_bytes: None,
            result_bytes: Some(6_400),
        },
        caller: Some("agent:main".to_owned()),
        at: None,
    });
    let reply: wire::CallReply =
        serde_json::from_value(host.call(wire::CALL, params, cancel).await?).unwrap();
    Ok(reply.outcome)
}

#[tokio::test]
async fn ext_load_lists_the_tools_and_takes_the_config() {
    let _one = LOADS.lock().await;
    let (host, _guest) = start(Probe::default());
    let reply = host
        .call(
            wire::LOAD,
            json!({ "config": { "model": "small" }, "data_dir": "/data/probe" }),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    let reply: wire::LoadReply = serde_json::from_value(reply).unwrap();
    let names: Vec<_> = reply.tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["echo", "peek", "wait", "pause"]);
    assert_eq!(reply.tools[0].description, "hands its input back");
    assert!(reply.problems.is_empty(), "{:?}", reply.problems);
    assert_eq!(orrery_ext_sdk::config()["model"], "small");
    assert_eq!(
        orrery_ext_sdk::data_dir().as_deref(),
        Some(std::path::Path::new("/data/probe"))
    );
}

#[tokio::test]
async fn a_tool_sees_the_budget_the_host_sent() {
    let (host, _guest) = start(Probe::default());
    let outcome = call(&host, "budget", json!({}), &CancellationToken::new())
        .await
        .unwrap();
    let Outcome::Ok { value: Some(v), .. } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(v["result_bytes"], 6_400);
}

#[tokio::test]
async fn tool_call_returns_the_tools_outcome() {
    let (host, _guest) = start(Probe::default());
    let outcome = call(&host, "echo", json!({ "x": 1 }), &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        outcome,
        Outcome::Ok {
            surface: None,
            value: Some(json!({ "x": 1 })),
        }
    );
}

#[tokio::test]
async fn a_broker_call_from_the_tool_reaches_the_host() {
    let (host, _guest) = start(Probe::default());
    let outcome = call(&host, "peek", json!({}), &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        outcome,
        Outcome::Ok {
            surface: None,
            value: Some(json!("from the host")),
        }
    );
}

#[tokio::test]
async fn cancel_ends_a_long_call_in_the_guest() {
    let probe = Probe::default();
    let stopped = probe.stopped.clone();
    let (host, _guest) = start(probe);
    let cancel = CancellationToken::new();
    let running = tokio::spawn({
        let host = host.clone();
        let cancel = cancel.clone();
        async move { call(&host, "wait", json!({}), &cancel).await }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    cancel.cancel();
    assert!(matches!(running.await.unwrap(), Err(RpcError::Cancelled)));
    tokio::time::timeout(Duration::from_secs(5), stopped.notified())
        .await
        .expect("the tool saw its token fire");
}

#[tokio::test]
async fn cancel_by_id_stops_only_that_call() {
    let probe = Probe::default();
    let stopped = probe.stopped.clone();
    let (host, _guest) = start(probe);
    let stop_first = CancellationToken::new();
    let never = CancellationToken::new();
    let first = call(&host, "wait", json!({}), &stop_first);
    let second = call(&host, "pause", json!({ "ms": 100 }), &never);
    let canceller = async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        // An id no call is waiting on is a no-op, not a cancel-all.
        host.notify(cancel::METHOD, cancel::params(&Id::Num(9_999)));
        tokio::time::sleep(Duration::from_millis(20)).await;
        stop_first.cancel();
    };

    let (first, second, ()) = tokio::join!(first, second, canceller);
    assert!(matches!(first, Err(RpcError::Cancelled)), "{first:?}");
    assert_eq!(
        second.unwrap(),
        Outcome::Ok {
            surface: None,
            value: Some(json!("paused")),
        },
        "the other call runs to the end"
    );
    tokio::time::timeout(Duration::from_secs(5), stopped.notified())
        .await
        .expect("the cancelled call's tool saw its own token fire");
}

#[tokio::test]
async fn ext_load_reports_the_state_register_offered() {
    let _one = LOADS.lock().await;
    let (host, _guest) = start(Probe::default());
    let reply = host
        .call(wire::LOAD, json!({}), &CancellationToken::new())
        .await
        .unwrap();
    let reply: wire::LoadReply = serde_json::from_value(reply).unwrap();
    assert!(reply.problems.is_empty(), "{:?}", reply.problems);
    let turns = reply
        .offers
        .state
        .iter()
        .find(|s| s.key == "turns")
        .expect("the key `register` offered is in the reply");
    assert_eq!(turns.initial, json!(0));
    assert_eq!(turns.visibility, "public");
}

#[tokio::test]
async fn ext_load_reports_the_prompt_sections_and_views_register_offered() {
    let _one = LOADS.lock().await;
    let (host, _guest) = start(Probe::default());
    let reply = host
        .call(wire::LOAD, json!({}), &CancellationToken::new())
        .await
        .unwrap();
    let reply: wire::LoadReply = serde_json::from_value(reply).unwrap();
    assert!(reply.problems.is_empty(), "{:?}", reply.problems);
    assert_eq!(
        reply.offers.prompt_sections,
        vec![wire::PromptSectionWire {
            name: "probe".into(),
            text: "The probe is here.".into(),
        }]
    );
    assert_eq!(reply.offers.views, vec![ViewDecl::floor("error")]);
}

#[tokio::test]
async fn ext_load_reports_the_policies_register_offered_as_data() {
    let _one = LOADS.lock().await;
    let (host, _guest) = start(Probe::default());
    let reply = host
        .call(wire::LOAD, json!({}), &CancellationToken::new())
        .await
        .unwrap();
    let reply: wire::LoadReply = serde_json::from_value(reply).unwrap();
    assert!(reply.problems.is_empty(), "{:?}", reply.problems);
    assert_eq!(
        reply.offers.policies,
        vec![wire::PolicyWire {
            name: "ls-only".into(),
            allowlist: ls_only()
        }]
    );
}

#[tokio::test]
async fn ext_load_reports_the_kinds_register_subscribed_to() {
    let _one = LOADS.lock().await;
    let (host, _guest) = start(Probe::default());
    let reply = host
        .call(wire::LOAD, json!({}), &CancellationToken::new())
        .await
        .unwrap();
    let reply: wire::LoadReply = serde_json::from_value(reply).unwrap();
    assert_eq!(
        reply.offers.subscribes,
        vec![orrery_ext_api::events::EventKind::Turn]
    );
}

#[tokio::test]
async fn ext_shutdown_ends_the_guest() {
    let (host, guest) = start(Probe::default());
    host.call(wire::SHUTDOWN, json!({}), &CancellationToken::new())
        .await
        .unwrap();
    host.close();
    tokio::time::timeout(Duration::from_secs(5), guest)
        .await
        .expect("serve_on returns")
        .unwrap()
        .unwrap();
}
