//! A process extension calling another extension's tool, and registering
//! after `ext/load` (decision 0010 §2 and §4, plan 39 P8).
//!
//! - `ctx.call("<ext>.<tool>", input)` on an `ExtCtx` or a `ToolCtx` goes
//!   through the registry's dispatch; in a guest that dispatch is
//!   [`RpcDispatch`], an `ext/call` to the host, which checks it as any call
//!   by `ext:<id>` and starts the callee if it is parked.
//! - Everything the extension registers after `ext/load` — through a clone of
//!   the `ExtCtx` it was handed — goes up as `ext/register`, and each
//!   disposer it runs as `ext/unregister`, through [`forward`].

use std::sync::{Arc, Weak};

use async_trait::async_trait;
use orrery_ext_api::offer::{CallError, Caller, ExtRegistry, OfferEvent, ToolDispatch};
use orrery_ext_api::wire;
use orrery_jsonrpc::{Peer, RpcError};
use serde_json::{Value, json};

/// The registry's dispatch in a guest: every call is an `ext/call`.
#[derive(Clone, Debug)]
pub struct RpcDispatch {
    peer: Peer,
}

impl RpcDispatch {
    /// Calls go to the host behind `peer`.
    #[must_use]
    pub fn new(peer: Peer) -> Self {
        Self { peer }
    }
}

#[async_trait]
impl ToolDispatch for RpcDispatch {
    async fn dispatch(&self, _caller: &Caller, tool: &str, input: Value) -> Result<Value, CallError> {
        // The host knows which extension asks: the caller is always this one.
        let params = json!(wire::ExtCallParams { tool: tool.to_owned(), input });
        let cancel = crate::agents::current();
        match self.peer.call(wire::EXT_CALL, params, &cancel).await {
            Ok(answer) => serde_json::from_value::<wire::ExtCallReply>(answer)
                .map(|r| r.value)
                .map_err(|e| CallError::Failed(format!("the host answered `{}` with something unusable: {e}", wire::EXT_CALL))),
            Err(RpcError::Rpc { message, data, .. }) => Err(data
                .and_then(|d| serde_json::from_value::<wire::ExtCallErrorData>(d).ok())
                .unwrap_or(wire::ExtCallErrorData::Failed)
                .into_error(message)),
            Err(e) => Err(CallError::Failed(e.to_string())),
        }
    }
}

/// What one registration event sends up, if anything.
fn up(registry: &ExtRegistry, id: &str, event: &OfferEvent) -> Option<(&'static str, Value)> {
    let OfferEvent::Registered { ext, kind, name, present } = event else {
        return None;
    };
    if ext != id {
        return None;
    }
    if !present {
        return Some((wire::EXT_UNREGISTER, json!(wire::UnregisterParams { kind: kind.clone(), name: name.clone() })));
    }
    let mut params = wire::RegisterParams::default();
    let offers = &mut params.offers;
    match kind.as_str() {
        "tool" => params.tools = registry.tools().into_iter().filter(|(_, d)| &d.name == name).map(|(_, d)| crate::guest::to_wire(d)).collect(),
        "state" => {
            let own = Caller::Own(id.to_owned());
            let visibility = registry.show(id)?.1.into_iter().find(|(k, _)| k == name)?.1;
            offers.state.push(wire::StateWire {
                key: name.clone(),
                initial: registry.state_read(&own, id, name).unwrap_or(Value::Null),
                visibility: crate::guest::visibility_name(visibility).to_owned(),
            });
        }
        "prompt-section" => {
            offers.prompt_sections = registry
                .prompt_sections()
                .into_iter()
                .filter(|(_, n, _)| n == name)
                .map(|(_, name, text)| wire::PromptSectionWire { name, text })
                .collect();
        }
        "agent" => offers.agents = registry.agent_definitions().into_iter().filter(|a| &a.name == name).collect(),
        "view" => offers.views = registry.views().into_iter().filter(|(_, v)| v.event.to_string() == *name).map(|(_, v)| v).collect(),
        "policy" => match registry.command_allowlists(id).into_iter().find(|(n, _)| n == name) {
            Some((name, allowlist)) => offers.policies.push(wire::PolicyWire { name, allowlist }),
            None => offers.hooks.push(wire::HookWire { kind: "policy".into(), name: name.clone() }),
        },
        "router" => offers.hooks.push(wire::HookWire { kind: "router".into(), name: name.clone() }),
        // A driver or a lifecycle is code the host cannot call over the wire yet.
        _ => return None,
    }
    Some((wire::EXT_REGISTER, json!(params)))
}

/// From now on, send every registration and disposal in `registry` up to the
/// host, in order, through `send`. Called once `ext/load` has answered, so
/// what `register` did is not sent twice. A state key registered later also
/// mirrors its writes, as the ones in the load answer do.
pub(crate) fn forward(
    registry: &Arc<ExtRegistry>,
    id: &str,
    send: Arc<dyn Fn(&'static str, Value) + Send + Sync>,
    mirror: Arc<dyn Fn(&str) + Send + Sync>,
) {
    let (weak, id): (Weak<ExtRegistry>, String) = (Arc::downgrade(registry), id.to_owned());
    registry.listen(Arc::new(move |event| {
        let Some(registry) = weak.upgrade() else {
            return;
        };
        if let Some((method, params)) = up(&registry, &id, event) {
            send(method, params);
            if let OfferEvent::Registered { kind, name, present: true, .. } = event
                && kind == "state"
            {
                mirror(name);
            }
        }
    }));
}
