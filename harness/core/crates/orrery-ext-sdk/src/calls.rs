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

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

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
    async fn dispatch(
        &self,
        _caller: &Caller,
        tool: &str,
        input: Value,
    ) -> Result<Value, CallError> {
        // The host knows which extension asks: the caller is always this one.
        let params = json!(wire::ExtCallParams {
            tool: tool.to_owned(),
            input
        });
        let cancel = crate::agents::current();
        match self.peer.call(wire::EXT_CALL, params, &cancel).await {
            Ok(answer) => serde_json::from_value::<wire::ExtCallReply>(answer)
                .map(|r| r.value)
                .map_err(|e| {
                    CallError::Failed(format!(
                        "the host answered `{}` with something unusable: {e}",
                        wire::EXT_CALL
                    ))
                }),
            Err(RpcError::Rpc { message, data, .. }) => Err(data
                .and_then(|d| serde_json::from_value::<wire::ExtCallErrorData>(d).ok())
                .unwrap_or(wire::ExtCallErrorData::Failed)
                .into_error(message)),
            Err(e) => Err(CallError::Failed(e.to_string())),
        }
    }
}

/// The name the host keeps an interceptor rule by: the rule itself, as JSON.
/// Must match `orrery_host_rpc::rule_name` (tested against it).
fn rule_name(rule: &orrery_ext_api::intercept::InterceptRule) -> String {
    format!("rule:{}", serde_json::to_string(rule).unwrap_or_default())
}

/// What one registration event sends up, if anything. `rules` maps this
/// side's name for a rule (`rule-<n>`) to the host's, for its removal.
fn up(
    registry: &ExtRegistry,
    id: &str,
    event: &OfferEvent,
    rules: &Mutex<HashMap<String, String>>,
) -> Option<(&'static str, Value)> {
    let OfferEvent::Registered {
        ext,
        kind,
        name,
        present,
    } = event
    else {
        return None;
    };
    if ext != id {
        return None;
    }
    if !present {
        // The host keys what it registered by the wire's word for the kind.
        let kind = match kind.as_str() {
            "context-builder" => "context",
            "context-section" => "section",
            "tool-selector" => "selector",
            "mcp-connector" => "connector",
            other => other,
        };
        let name = match kind {
            "intercept-rule" => rules
                .lock()
                .expect("rule names")
                .remove(name)
                .unwrap_or_else(|| name.clone()),
            _ => name.clone(),
        };
        return Some((
            wire::EXT_UNREGISTER,
            json!(wire::UnregisterParams {
                kind: kind.to_owned(),
                name
            }),
        ));
    }
    let mut params = wire::RegisterParams::default();
    let offers = &mut params.offers;
    match kind.as_str() {
        "tool" => {
            params.tools = registry
                .tools()
                .into_iter()
                .filter(|(_, d)| &d.name == name)
                .map(|(_, d)| crate::guest::to_wire(d))
                .collect()
        }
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
        "agent" => {
            offers.agents = registry
                .agent_definitions()
                .into_iter()
                .filter(|a| &a.name == name)
                .collect()
        }
        "view" => {
            offers.views = registry
                .views()
                .into_iter()
                .filter(|(_, v)| v.event.to_string() == *name)
                .map(|(_, v)| v)
                .collect()
        }
        "policy" => match registry
            .command_allowlists(id)
            .into_iter()
            .find(|(n, _)| n == name)
        {
            Some((name, allowlist)) => offers.policies.push(wire::PolicyWire { name, allowlist }),
            None => offers
                .hooks
                .push(wire::HookWire::new("policy", name.clone())),
        },
        "router" => offers
            .hooks
            .push(wire::HookWire::new("router", name.clone())),
        // A rule has no name to find it by; the newest is the one just registered.
        "intercept-rule" => {
            let rule = registry
                .intercept_rules()
                .into_iter()
                .rfind(|(e, _)| e == id)
                .map(|(_, r)| r)?;
            rules
                .lock()
                .expect("rule names")
                .insert(name.clone(), rule_name(&rule));
            offers.rules.push(rule);
        }
        "context-section" => {
            offers.context_sections = registry
                .sections()
                .into_iter()
                .filter(|(e, d, _)| e == id && &d.name == name)
                .map(|(_, d, _)| d)
                .collect();
        }
        // A lifecycle is code the host cannot call over the wire.
        kind => offers
            .hooks
            .push(crate::hooks::wire_of(registry, id, kind, name)?),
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
    let rules = Mutex::new(HashMap::new());
    registry.listen(Arc::new(move |event| {
        let Some(registry) = weak.upgrade() else {
            return;
        };
        if let Some((method, params)) = up(&registry, &id, event, &rules) {
            send(method, params);
            if let OfferEvent::Registered {
                kind,
                name,
                present: true,
                ..
            } = event
                && kind == "state"
            {
                mirror(name);
            }
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disposed hook goes up under the word the host registered it by.
    #[test]
    fn a_removed_hook_is_unregistered_by_its_wire_kind() {
        let registry = ExtRegistry::new();
        let gone = OfferEvent::Registered {
            ext: "x".into(),
            kind: "context-builder".into(),
            name: "trim".into(),
            present: false,
        };
        let rules = Mutex::new(HashMap::new());
        let (method, params) = up(&registry, "x", &gone, &rules).unwrap();
        assert_eq!(method, wire::EXT_UNREGISTER);
        assert_eq!(params, json!({ "kind": "context", "name": "trim" }));
        assert!(
            up(&registry, "y", &gone, &rules).is_none(),
            "another extension's is not ours to send"
        );
    }

    /// A rule registered after load is removed under the name the host kept
    /// it by, not this side's counter.
    #[test]
    fn a_removed_rule_is_unregistered_by_the_hosts_name() {
        use orrery_ext_api::intercept::InterceptRule;
        let registry = ExtRegistry::new();
        let rule = InterceptRule::Refuse {
            tools: vec!["builtin.web*".into()],
            reason: "offline".into(),
        };
        let ctx = orrery_ext_api::offer::ExtCtx::new(registry.clone(), "x", Value::Null);
        let kept = ctx.intercept_rule(rule.clone()).unwrap();
        let rules = Mutex::new(HashMap::new());
        let added = OfferEvent::Registered {
            ext: "x".into(),
            kind: "intercept-rule".into(),
            name: "rule-7".into(),
            present: true,
        };
        let (method, params) = up(&registry, "x", &added, &rules).unwrap();
        assert_eq!(method, wire::EXT_REGISTER);
        assert_eq!(params["offers"]["rules"][0], json!(rule));

        drop(kept);
        let gone = OfferEvent::Registered {
            ext: "x".into(),
            kind: "intercept-rule".into(),
            name: "rule-7".into(),
            present: false,
        };
        let (method, params) = up(&registry, "x", &gone, &rules).unwrap();
        assert_eq!(method, wire::EXT_UNREGISTER);
        assert_eq!(
            params["name"],
            json!(orrery_host_rpc::rule_name(&rule)),
            "the host's name for it"
        );
        assert_eq!(
            rule_name(&rule),
            orrery_host_rpc::rule_name(&rule),
            "both sides name it alike"
        );
    }
}
