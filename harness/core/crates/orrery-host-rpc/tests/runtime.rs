//! Plan 39 P8: what a process extension does after `ext/load` (decision
//! 0010), its policy and router hooks (decision 0067), and its calls to other
//! extensions — over an in-memory pipe, the guest served by the SDK, the host
//! a real supervisor and bridge. No process, no node.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::offer::{
    CallError, Caller, Disposer, ExtCtx, ExtRegistry, PolicyHandler, RouteAnswer, RouterHandler,
    ToolCtx, ToolHandler,
};
use orrery_ext_api::testing::MockBroker;
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef, wire};
use orrery_host_rpc::runtime::{self, Door, Registrations, RpcPolicy, RpcRouter};
use orrery_host_rpc::supervisor::{Activity, Running, Start, StartFailed};
use orrery_host_rpc::workflow::GuestCalls;
use orrery_host_rpc::{BrokerBridge, Supervisor, SupervisorConfig};
use orrery_jsonrpc::{Framing, Peer};
use orrery_proto::{ExtId, LoadStage, Outcome};
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const MANIFEST: &str = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "late"
version = "0.1.0"

[provides]
tools = ["grow", "shrink", "ask"]
"#;

/// `grow` registers `echo` after load, `shrink` disposes it, `ask` calls the
/// tool its input names through the host. `register` keeps its context and
/// offers two hooks: a policy refusing `rm`, a router sending everything to
/// `boss`.
#[derive(Default)]
struct Late {
    ctx: Mutex<Option<ExtCtx>>,
    echo: Mutex<Option<Disposer>>,
}

struct Echo;

#[async_trait]
impl ToolHandler for Echo {
    async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        Ok(json!({ "echo": input, "caller": format!("{:?}", ctx.caller) }))
    }
}

struct NoRm;

impl PolicyHandler for NoRm {
    fn deny(&self, _subject: &str, _tool: &str, input: &Value) -> Option<String> {
        input["command"]
            .as_str()
            .is_some_and(|c| c.starts_with("rm"))
            .then(|| "no rm here".to_owned())
    }
}

struct ToBoss;

impl RouterHandler for ToBoss {
    fn route(
        &self,
        _: &str,
        to: &str,
        _: &str,
        _: &str,
        _: &[orrery_proto::AgentInfo],
    ) -> RouteAnswer {
        if to == "boss" {
            RouteAnswer::Deliver
        } else {
            RouteAnswer::Redirect("boss".into())
        }
    }
}

#[async_trait]
impl NativeExtension for Late {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![
            ToolDef::new("grow"),
            ToolDef::new("shrink"),
            ToolDef::new("ask"),
        ]
    }

    async fn register(&self, ctx: &ExtCtx) -> Result<(), HostError> {
        ctx.policy("no-rm", Arc::new(NoRm))
            .expect("a policy")
            .keep();
        ctx.router("to-boss", Arc::new(ToBoss))
            .expect("a router")
            .keep();
        *self.ctx.lock() = Some(ctx.clone());
        Ok(())
    }

    async fn call(&self, tool: &str, input: Value, _: &CallCtx) -> Result<Outcome, HostError> {
        let ctx = self.ctx.lock().clone().expect("registered");
        let value = match tool {
            "grow" => {
                let d = ctx.tool(
                    ToolDef::new("echo").described("hands its input back"),
                    Arc::new(Echo),
                );
                *self.echo.lock() = Some(d.expect("echo registers"));
                json!("grown")
            }
            "shrink" => {
                if let Some(d) = self.echo.lock().take() {
                    d.dispose();
                }
                json!("shrunk")
            }
            _ => match ctx
                .call(
                    input["tool"].as_str().unwrap_or_default(),
                    json!({ "n": 1 }),
                )
                .await
            {
                Ok(v) => json!({ "ok": v }),
                Err(e) => {
                    json!({ "err": e.to_string(), "denied": matches!(e, CallError::Denied(_)) })
                }
            },
        };
        Ok(Outcome::Ok {
            surface: None,
            value: Some(value),
        })
    }
}

struct Host {
    offers: Arc<ExtRegistry>,
    sup: Arc<Supervisor>,
}

fn ext() -> ExtId {
    ExtId::new("late").unwrap()
}

/// The host side as `RpcHost` builds it: a supervisor whose every start pipes
/// to a fresh SDK guest, each run with its own registrations, the hooks of the
/// load answer registered in `offers`.
async fn host() -> Host {
    let offers = ExtRegistry::new();
    let door = Door::new();
    let start: Start = {
        let (offers, door) = (offers.clone(), door.clone());
        Arc::new(move |activity: Arc<Activity>| {
            let (offers, door) = (offers.clone(), door.clone());
            Box::pin(async move {
                let registrations = Registrations::new();
                let bridge = BrokerBridge::new(ext(), Arc::new(MockBroker::new(vec![])))
                    .with_offers(Some(offers))
                    .with_runtime(door, registrations.clone());
                let (a, b) = tokio::io::duplex(64 * 1024);
                let (ar, aw) = tokio::io::split(a);
                let (br, bw) = tokio::io::split(b);
                let bridge = Arc::new(bridge);
                let peer = Peer::spawn(
                    ar,
                    aw,
                    Framing::ContentLength,
                    activity.wrap(bridge.clone()),
                );
                bridge.set_peer(peer.clone());
                tokio::spawn(orrery_ext_sdk::serve_on(
                    Arc::new(Late::default()),
                    br,
                    bw,
                    None,
                ));
                let load = peer
                    .call(
                        wire::LOAD,
                        json!({ "config": {} }),
                        &CancellationToken::new(),
                    )
                    .await
                    .map_err(|e| StartFailed {
                        stage: LoadStage::Activate,
                        message: e.to_string(),
                    })?;
                Ok(Running {
                    conn: Arc::new(peer),
                    guest: None,
                    load,
                    holds: None,
                    ended: Some(Box::new(move || registrations.clear())),
                })
            })
        })
    };
    let sup = Arc::new(Supervisor::spawn(
        ext(),
        start,
        SupervisorConfig {
            idle_after: None,
            ..SupervisorConfig::default()
        },
    ));
    door.open(&(sup.clone() as Arc<dyn GuestCalls>));
    let reply: wire::LoadReply =
        serde_json::from_value(sup.start().await.expect("it starts")).unwrap();
    let names: Vec<_> = reply
        .offers
        .hooks
        .iter()
        .map(|h| (h.kind.as_str(), h.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [("policy", "no-rm"), ("router", "to-boss")],
        "the hooks are listed as code"
    );
    let problems = runtime::register(
        &offers,
        &ext(),
        &door,
        Vec::new(),
        reply.offers,
        |_, _, d| d.keep(),
    );
    assert!(problems.is_empty(), "{problems:?}");
    Host { offers, sup }
}

async fn call(host: &Host, tool: &str, input: Value) -> Value {
    let params = json!(wire::CallParams {
        call: orrery_proto::CallId::new().to_string(),
        tool: tool.to_owned(),
        input,
        budget: wire::CeilingWire {
            wall_clock_ms: 5_000,
            output_bytes: 1 << 20,
            memory_bytes: None,
            result_bytes: None,
        },
        caller: Some("agent:main".into()),
        at: None,
    });
    let answer = tokio::time::timeout(
        Duration::from_secs(5),
        host.sup.call(wire::CALL, params, &CancellationToken::new()),
    )
    .await
    .expect("it answers")
    .expect("it is reached");
    match serde_json::from_value::<wire::CallReply>(answer)
        .unwrap()
        .outcome
    {
        Outcome::Ok { value, .. } => value.unwrap_or_default(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tool_registered_after_load_is_callable_until_disposed() {
    let host = host().await;
    assert!(!host.offers.has_tool("late", "echo"));
    assert_eq!(call(&host, "grow", json!({})).await, json!("grown"));
    assert!(
        host.offers.has_tool("late", "echo"),
        "registered on the host before the call answered"
    );

    let got = host
        .offers
        .call_tool(&Caller::Person, "late.echo", json!({ "x": 1 }))
        .await
        .expect("it runs");
    assert_eq!(
        got["echo"],
        json!({ "x": 1 }),
        "called as `tool/call` in the guest: {got}"
    );
    assert_eq!(got["caller"], "Person", "the caller crossed the wire");

    assert_eq!(call(&host, "shrink", json!({})).await, json!("shrunk"));
    assert!(
        !host.offers.has_tool("late", "echo"),
        "its disposer reached the host as `ext/unregister`"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_a_run_registered_goes_when_the_run_ends() {
    let host = host().await;
    call(&host, "grow", json!({})).await;
    assert!(host.offers.has_tool("late", "echo"));
    // Restart is a stop, as parking or a crash is: the run's `Live` is dropped.
    host.sup.restart().await;
    assert!(
        !host.offers.has_tool("late", "echo"),
        "disposed with the run"
    );
    assert_eq!(
        host.offers.policies().len(),
        1,
        "the load answer's hooks stay while it is loaded"
    );
    // The next run registers again the way the first did.
    call(&host, "grow", json!({})).await;
    assert!(host.offers.has_tool("late", "echo"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_policy_hook_is_asked_and_a_router_hook_routes() {
    let host = host().await;
    let (_, policy) = host
        .offers
        .policies()
        .pop()
        .expect("the hook is a host policy");
    let ask = |cmd: &'static str| {
        let policy = policy.clone();
        async move {
            policy
                .deny_async("main", "agent", "builtin.bash", &json!({ "command": cmd }))
                .await
        }
    };
    assert_eq!(ask("rm -rf .").await.as_deref(), Some("no rm here"));
    assert_eq!(ask("ls").await, None);
    // The synchronous path waits the same way on a multi-thread runtime.
    let sync = policy.deny_for(
        "main",
        "agent",
        "builtin.bash",
        &json!({ "command": "rm x" }),
    );
    assert_eq!(sync.as_deref(), Some("no rm here"));

    let router = host
        .offers
        .router("late.to-boss")
        .expect("the hook is a host router");
    assert_eq!(
        router.route("a", "b", "steer", "hi", &[]),
        RouteAnswer::Redirect("boss".into())
    );
    assert_eq!(
        router.route("a", "boss", "steer", "hi", &[]),
        RouteAnswer::Deliver
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hook_that_cannot_answer_fails_closed_or_routes_by_default() {
    // A door never opened: the extension is not there to ask.
    let policy = RpcPolicy::new(Door::new(), ext(), "no-rm");
    let refused = policy
        .deny_async("main", "agent", "builtin.bash", &json!({}))
        .await
        .expect("it refuses");
    assert!(
        refused.contains("`late`") && refused.contains("no-rm") && refused.contains("fails closed"),
        "{refused}"
    );
    let router = RpcRouter::new(Door::new(), ext(), "to-boss");
    assert_eq!(
        router.route("a", "b", "steer", "hi", &[]),
        RouteAnswer::Deliver
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_extension_calls_another_through_the_host() {
    let host = host().await;
    struct Ping;
    #[async_trait]
    impl ToolHandler for Ping {
        async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
            Ok(json!({ "pong": input, "caller": format!("{:?}", ctx.caller) }))
        }
    }
    ExtCtx::new(host.offers.clone(), "other", json!({}))
        .tool(ToolDef::new("ping"), Arc::new(Ping))
        .unwrap()
        .keep();

    let got = call(&host, "ask", json!({ "tool": "other.ping" })).await;
    assert_eq!(got["ok"]["pong"], json!({ "n": 1 }), "{got}");
    assert_eq!(
        got["ok"]["caller"], "Extension(\"late\")",
        "the host names the calling extension"
    );

    let missing = call(&host, "ask", json!({ "tool": "nobody.nothing" })).await;
    assert!(
        missing["err"]
            .as_str()
            .unwrap()
            .contains("no tool `nobody.nothing`"),
        "{missing}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refusal_crosses_back_as_a_refusal() {
    let host = host().await;
    struct Refuses;
    #[async_trait]
    impl orrery_ext_api::offer::ToolDispatch for Refuses {
        async fn dispatch(
            &self,
            caller: &Caller,
            tool: &str,
            _: Value,
        ) -> Result<Value, CallError> {
            Err(CallError::Denied(format!("{caller:?} may not call {tool}")))
        }
    }
    host.offers.set_dispatch(Arc::new(Refuses));
    let got = call(&host, "ask", json!({ "tool": "other.ping" })).await;
    assert_eq!(got["denied"], true, "{got}");
    assert!(
        got["err"]
            .as_str()
            .unwrap()
            .contains("Extension(\"late\") may not call other.ping"),
        "{got}"
    );
}
