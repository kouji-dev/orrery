//! What a process extension offers beyond its `ext/load` answer (plan 39 P8):
//! registrations after load with their disposers (decision 0010 §2), its
//! policy and router hooks called over the wire (decision 0067), and the
//! door all of it reaches the extension through — its supervisor.
//!
//! - **Registrations after load** ([`register`] into [`Registrations`]) live
//!   as long as the process that made them: the starter hands the run's
//!   [`Registrations`] to the supervisor, which clears it when the process is
//!   parked, crashes or is stopped. A restarted guest registers again the way
//!   it did the first time. They are never written to the offers cache: only
//!   the `ext/load` answer is (decision 0066 §8), so the cache cannot serve a
//!   registration the process no longer holds.
//! - **Hooks** ([`RpcPolicy`], [`RpcRouter`]) are asked with a deadline,
//!   [`HOOK_DEADLINE`]. A policy that does not answer in time, crashed or is
//!   broken **denies**, naming the extension; a router that does not answer
//!   routes as the default router does (deliver as asked).
//! - **Tools registered after load** ([`RemoteTool`]) are the host registry's
//!   runtime tools (decision 0020): the harness dispatches them, checks
//!   first, and the call is a `tool/call` through the supervisor.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::offer::{
    CallError, Caller, Disposer, ExtCtx, ExtRegistry, PolicyHandler, RouteAnswer, RouterHandler, ToolCtx, ToolHandler,
    Visibility,
};
use orrery_jsonrpc::RpcError;
use orrery_proto::{ExtId, Outcome};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::protocol;
use crate::workflow::GuestCalls;

/// How long the host waits on a guest's policy or router hook before it
/// decides without it (decision 0067, provisional). Long enough for a parked
/// extension to start; a hook that needs more is better written as data.
pub const HOOK_DEADLINE: Duration = Duration::from_secs(5);

/// The way to one extension: its supervisor, once it exists. Made before the
/// supervisor (the starter needs it), opened right after; never keeps it alive.
#[derive(Clone, Default)]
pub struct Door(Arc<OnceLock<Weak<dyn GuestCalls>>>);

impl std::fmt::Debug for Door {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Door").field("open", &self.0.get().is_some()).finish()
    }
}

impl Door {
    /// Closed until [`open`](Self::open)ed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// From now on, calls go to `to`. A second open is ignored.
    pub fn open(&self, to: &Arc<dyn GuestCalls>) {
        let _ = self.0.set(Arc::downgrade(to));
    }
}

#[async_trait]
impl GuestCalls for Door {
    async fn call(&self, method: &str, params: Value, cancel: &CancellationToken) -> Result<Value, RpcError> {
        match self.0.get().and_then(Weak::upgrade) {
            Some(to) => to.call(method, params, cancel).await,
            None => Err(RpcError::internal("the extension is not loaded")),
        }
    }
}

/// What one run of a process registered after `ext/load`, by kind and name.
/// Cleared — every disposer run — when that run ends.
#[derive(Default)]
pub struct Registrations(parking_lot::Mutex<HashMap<(String, String), Disposer>>);

impl std::fmt::Debug for Registrations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registrations").field("held", &self.len()).finish()
    }
}

impl Registrations {
    /// None yet.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::default()
    }

    /// Keep `disposer` under `(kind, name)`.
    pub fn put(&self, kind: &str, name: &str, disposer: Disposer) {
        let old = self.0.lock().insert((kind.to_owned(), name.to_owned()), disposer);
        drop(old);
    }

    /// Dispose `(kind, name)`; whether it was held.
    pub fn remove(&self, kind: &str, name: &str) -> bool {
        let gone = self.0.lock().remove(&(kind.to_owned(), name.to_owned()));
        gone.map(Disposer::dispose).is_some()
    }

    /// Dispose everything: the run ended.
    pub fn clear(&self) {
        let all: Vec<Disposer> = self.0.lock().drain().map(|(_, d)| d).collect();
        drop(all);
    }

    /// How many it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.lock().len()
    }

    /// Whether it holds none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Register what a guest offers into the host's registry, through `door`;
/// each registration's disposer goes to `keep` with its kind and name. What
/// does not fit is a problem, in words, and the rest still registers.
pub fn register(
    offers: &Arc<ExtRegistry>,
    ext: &ExtId,
    door: &Door,
    tools: Vec<protocol::ToolWire>,
    offered: protocol::OffersWire,
    mut keep: impl FnMut(&str, &str, Disposer),
) -> Vec<String> {
    let mut problems = Vec::new();
    if tools.is_empty()
        && offered.state.is_empty()
        && offered.agents.is_empty()
        && offered.prompt_sections.is_empty()
        && offered.views.is_empty()
        && offered.policies.is_empty()
        && offered.hooks.is_empty()
    {
        return problems;
    }
    let ctx = ExtCtx::new(offers.clone(), ext.as_str(), offers.config_of(ext.as_str()));
    let mut put = |kind: &str, name: &str, done: Result<Disposer, String>| match done {
        Ok(d) => keep(kind, name, d),
        Err(e) => problems.push(e),
    };
    // shortcut: a tool registered after load is offered whatever its
    // `requires` and the grant say (the broker still refuses what is not
    // granted); filter by grant here if a tool that cannot work gets offered.
    for t in tools {
        let def = t.into_def();
        let name = def.name.clone();
        let handler = Arc::new(RemoteTool {
            door: door.clone(),
            ext: ext.clone(),
            tool: name.clone(),
            budget: def.ceiling.unwrap_or_default(),
        });
        put("tool", &name, ctx.tool(def, handler).map_err(|e| format!("tool `{name}`: {e}")));
    }
    for s in offered.state {
        let visibility = match s.visibility.as_str() {
            "public" => Visibility::Public,
            "run" => Visibility::Run,
            "private" => Visibility::Private,
            other => {
                put("state", &s.key, Err(format!("state `{}`: visibility `{other}` is not private, run or public", s.key)));
                continue;
            }
        };
        let key = s.key.clone();
        put("state", &key, ctx.state_shared(&s.key, s.initial, visibility).map_err(|e| e.to_string()));
    }
    for a in offered.agents {
        let name = a.name.clone();
        put("agent", &name, ctx.agent(a).map_err(|e| e.to_string()));
    }
    for p in offered.prompt_sections {
        put("prompt-section", &p.name, ctx.prompt_section(&p.name, p.text.clone()).map_err(|e| format!("prompt section `{}`: {e}", p.name)));
    }
    for v in offered.views {
        let name = v.event.to_string();
        put("view", &name, ctx.view(v).map_err(|e| e.to_string()));
    }
    // Data: evaluated here, in-process; a tool call never waits on the guest.
    for p in offered.policies {
        let name = p.name.clone();
        put("policy", &name, ctx.command_allowlist(&p.name, p.allowlist).map_err(|e| format!("policy `{name}`: {e}")));
    }
    // Code: asked over the wire with a deadline (decision 0067).
    for h in offered.hooks {
        let done = match h.kind.as_str() {
            "policy" => ctx.policy(&h.name, Arc::new(RpcPolicy::new(door.clone(), ext.clone(), &h.name))),
            "router" => ctx.router(&h.name, Arc::new(RpcRouter::new(door.clone(), ext.clone(), &h.name))),
            other => {
                put(&h.kind, &h.name, Err(format!("hook `{}`: kind `{other}` is not policy or router", h.name)));
                continue;
            }
        };
        put(&h.kind, &h.name, done.map_err(|e| format!("{} `{}`: {e}", h.kind, h.name)));
    }
    problems
}

/// Wait for `f` from a synchronous hook: only on a multi-thread runtime,
/// where another worker drives the connection meanwhile. `None` when it
/// cannot wait without deadlocking.
fn wait<F: std::future::Future>(f: F) -> Option<F::Output> {
    let handle = tokio::runtime::Handle::try_current().ok()?;
    (handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread)
        .then(|| tokio::task::block_in_place(|| handle.block_on(f)))
}

/// A tool a guest registered after load, called as `tool/call` through its
/// supervisor.
struct RemoteTool {
    door: Door,
    ext: ExtId,
    tool: String,
    budget: orrery_ext_api::ToolBudget,
}

/// The caller as `tool/call` names it.
fn caller_word(caller: &Caller) -> String {
    match caller {
        Caller::Agent(id) => format!("agent:{id}"),
        Caller::Person => "person".to_owned(),
        Caller::Client => "client".to_owned(),
        Caller::Extension(e) | Caller::Own(e) => format!("ext:{e}"),
    }
}

#[async_trait]
impl ToolHandler for RemoteTool {
    async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        let params = protocol::CallParams {
            call: orrery_proto::CallId::new().to_string(),
            tool: self.tool.clone(),
            input,
            budget: protocol::CeilingWire {
                wall_clock_ms: self.budget.wall_clock_ms,
                output_bytes: self.budget.output_bytes,
                memory_bytes: self.budget.memory_bytes,
            },
            caller: Some(caller_word(&ctx.caller)),
        };
        let deadline = Duration::from_millis(self.budget.wall_clock_ms.max(1)) + crate::node::CALL_GRACE;
        // shortcut: no cancel token reaches a runtime tool (as on the native
        // path, `ToolCtx` has none); the deadline is its only stop.
        let asked = tokio::time::timeout(deadline, self.door.call(protocol::CALL, json!(params), &CancellationToken::new())).await;
        let fail = |why: String| CallError::Failed(format!("`{}.{}`: {why}", self.ext, self.tool));
        let answer = asked.map_err(|_| fail("it did not answer in time".to_owned()))?.map_err(|e| fail(e.to_string()))?;
        let reply: protocol::CallReply = serde_json::from_value(answer).map_err(|e| fail(format!("its answer is not an outcome: {e}")))?;
        match reply.outcome {
            Outcome::Ok { surface, value } => {
                let value = value.unwrap_or(Value::Null);
                Ok(match surface {
                    Some(s) => orrery_ext_api::offer::with_surface(value, &s),
                    None => value,
                })
            }
            Outcome::Denied { reason, .. } => Err(CallError::Denied(reason)),
            Outcome::Failed { message, .. } => Err(CallError::Failed(message)),
            other => Err(fail(format!("{other:?}"))),
        }
    }
}

/// A guest's policy handler, asked as `policy/check`. It fails closed.
pub struct RpcPolicy {
    door: Door,
    ext: ExtId,
    name: String,
}

impl RpcPolicy {
    /// Policy `name` of `ext`, behind `door`.
    #[must_use]
    pub fn new(door: Door, ext: ExtId, name: &str) -> Self {
        Self { door, ext, name: name.to_owned() }
    }

    fn refused(&self, why: &str) -> Option<String> {
        Some(format!(
            "`{}`'s policy `{}` {why}, so the call is refused (an extension's policy fails closed)",
            self.ext, self.name
        ))
    }

    async fn ask(&self, agent: &str, subject: &str, tool: &str, input: &Value) -> Option<String> {
        let params = json!(protocol::PolicyCheckParams {
            name: self.name.clone(),
            agent: agent.to_owned(),
            subject: subject.to_owned(),
            tool: tool.to_owned(),
            input: input.clone(),
        });
        let asked = tokio::time::timeout(HOOK_DEADLINE, self.door.call(protocol::POLICY_CHECK, params, &CancellationToken::new())).await;
        match asked {
            Err(_) => self.refused(&format!("did not answer within {}s", HOOK_DEADLINE.as_secs())),
            Ok(Err(e)) => self.refused(&format!("could not answer ({e})")),
            Ok(Ok(v)) => match serde_json::from_value::<protocol::PolicyCheckReply>(v) {
                Ok(reply) => reply.deny,
                Err(e) => self.refused(&format!("answered with something unusable ({e})")),
            },
        }
    }
}

impl PolicyHandler for RpcPolicy {
    fn deny(&self, subject: &str, tool: &str, input: &Value) -> Option<String> {
        self.deny_for("", subject, tool, input)
    }

    fn deny_for(&self, agent: &str, subject: &str, tool: &str, input: &Value) -> Option<String> {
        wait(self.ask(agent, subject, tool, input))
            .unwrap_or_else(|| self.refused("cannot be asked from here (no multi-thread runtime)"))
    }

    fn deny_async<'a>(
        &'a self,
        agent: &'a str,
        subject: &'a str,
        tool: &'a str,
        input: &'a Value,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(self.ask(agent, subject, tool, input))
    }
}

/// A guest's router, asked as `router/route`. No answer in time is the
/// default route: deliver as asked.
pub struct RpcRouter {
    door: Door,
    ext: ExtId,
    name: String,
}

impl RpcRouter {
    /// Router `name` of `ext`, behind `door`.
    #[must_use]
    pub fn new(door: Door, ext: ExtId, name: &str) -> Self {
        Self { door, ext, name: name.to_owned() }
    }
}

impl RouterHandler for RpcRouter {
    fn route(&self, from: &str, to: &str, mode: &str, text: &str, agents: &[orrery_proto::AgentInfo]) -> RouteAnswer {
        let params = json!(protocol::RouterRouteParams {
            name: self.name.clone(),
            from: from.to_owned(),
            to: to.to_owned(),
            mode: mode.to_owned(),
            text: text.to_owned(),
            agents: agents.to_vec(),
        });
        let asked = wait(async {
            tokio::time::timeout(HOOK_DEADLINE, self.door.call(protocol::ROUTER_ROUTE, params, &CancellationToken::new())).await
        });
        let why = match asked {
            Some(Ok(Ok(v))) => match serde_json::from_value::<protocol::RouteWire>(v) {
                Ok(route) => return route.into(),
                Err(e) => format!("answered with something unusable ({e})"),
            },
            Some(Ok(Err(e))) => format!("could not answer ({e})"),
            Some(Err(_)) => format!("did not answer within {}s", HOOK_DEADLINE.as_secs()),
            None => "cannot be asked from here (no multi-thread runtime)".to_owned(),
        };
        tracing::warn!(
            target: "orrery.host.rpc",
            ext = %self.ext,
            router = %self.name,
            why,
            "a router hook did not decide; the message is delivered as asked"
        );
        RouteAnswer::Deliver
    }
}

/// `ext/call`: a tool, called through the host's registry as `ext` — every
/// check a model's call gets, the callee started if it is parked.
///
/// # Errors
///
/// The refusal or failure, its kind in the error's data.
pub async fn call_as(offers: &ExtRegistry, ext: &ExtId, params: Value) -> Result<Value, RpcError> {
    let p: protocol::ExtCallParams = serde_json::from_value(params).map_err(|e| RpcError::invalid_params(e.to_string()))?;
    match offers.call_tool(&Caller::Extension(ext.as_str().to_owned()), &p.tool, p.input).await {
        Ok(value) => Ok(json!(protocol::ExtCallReply { value })),
        Err(e) => {
            let (message, data) = protocol::ExtCallErrorData::of(&e);
            Err(RpcError::Rpc {
                code: protocol::EXT_CALL_FAILED,
                message,
                data: Some(json!(data)),
            })
        }
    }
}
