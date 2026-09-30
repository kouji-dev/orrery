//! The other direction: a guest calling back into the broker.
//!
//! This is the whole reason the RPC crate has a bidirectional peer rather than
//! a request/response client. A guest's `ctx.proc.run(...)` is a request
//! travelling *up* the same connection its `tool/call` came down, while that
//! call is still in flight.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::{
    BrokerError, BrokerFacade, ListRequest, NetRequest, ReadRequest, SpawnRequest, WriteRequest,
};
use orrery_jsonrpc::{Handler, RpcError};
use orrery_proto::ExtId;
use serde_json::Value;

use crate::protocol;

/// Answers a guest's broker calls, and nothing else.
///
/// Every method a guest may name is on this list. There is no fall-through, no
/// "pass anything starting with `fs/`" — a method the host does not implement
/// is `method not found`, which is what keeps the guest's reachable surface
/// equal to the broker's.
pub struct BrokerBridge {
    ext: ExtId,
    broker: Arc<dyn BrokerFacade>,
    /// Where its state lives (decision 0010), when the host has a registry.
    offers: Option<Arc<orrery_ext_api::offer::ExtRegistry>>,
    /// The connection back to the guest, once it is up: `state/changed`
    /// goes down it (decision 0016).
    peer: parking_lot::Mutex<Option<orrery_jsonrpc::Peer>>,
    /// Its watches, by the id `state/watch` answered. Dropping the bridge —
    /// the guest went away — disposes every one.
    watches: parking_lot::Mutex<std::collections::HashMap<u64, orrery_ext_api::offer::Disposer>>,
    next_watch: std::sync::atomic::AtomicU64,
    /// Its event-bus subscriptions (decision 0014 §5), each a task forwarding
    /// to the guest. Dropping the bridge stops every one.
    subscriptions: Subscriptions,
}

/// Forwarding tasks, stopped when dropped.
#[derive(Default)]
struct Subscriptions(parking_lot::Mutex<std::collections::HashMap<u64, tokio::task::AbortHandle>>);

impl Drop for Subscriptions {
    fn drop(&mut self) {
        for (_, task) in self.0.lock().drain() {
            task.abort();
        }
    }
}

impl std::fmt::Debug for BrokerBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrokerBridge")
            .field("ext", &self.ext.as_str())
            .finish_non_exhaustive()
    }
}

impl BrokerBridge {
    /// A bridge for one extension.
    #[must_use]
    pub fn new(ext: ExtId, broker: Arc<dyn BrokerFacade>) -> Self {
        Self {
            ext,
            broker,
            offers: None,
            peer: parking_lot::Mutex::new(None),
            watches: parking_lot::Mutex::new(std::collections::HashMap::new()),
            next_watch: std::sync::atomic::AtomicU64::new(1),
            subscriptions: Subscriptions::default(),
        }
    }

    /// `events/subscribe`: the bus, by kind, forwarded to the guest as
    /// `events/event` notifications until it unsubscribes or goes away.
    fn subscribe(&self, offers: &Arc<orrery_ext_api::offer::ExtRegistry>, p: protocol::EventsSubscribeParams) -> Result<Value, RpcError> {
        let kinds = p
            .kinds
            .iter()
            .map(|k| orrery_ext_api::events::EventKind::parse(k))
            .collect::<Result<Vec<_>, _>>()
            .map_err(RpcError::invalid_params)?;
        let Some(peer) = self.peer.lock().clone() else {
            return Err(RpcError::internal("the guest's connection is not up yet"));
        };
        let subscription = self.next_watch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut sub = offers.bus().subscribe(&kinds);
        let task = tokio::spawn(async move {
            while let Some(received) = sub.next().await {
                peer.notify(
                    protocol::EVENTS_EVENT,
                    serde_json::to_value(protocol::EventsEventParams { subscription, received })
                        .expect("an event always serialises"),
                );
            }
        });
        self.subscriptions.0.lock().insert(subscription, task.abort_handle());
        Ok(serde_json::json!({ "subscription": subscription }))
    }

    /// The guest's connection, for the notifications the host sends it.
    pub fn set_peer(&self, peer: orrery_jsonrpc::Peer) {
        *self.peer.lock() = Some(peer);
    }

    /// `state/watch`: the registry's `watch`, as this extension.
    fn watch(&self, offers: &Arc<orrery_ext_api::offer::ExtRegistry>, p: protocol::StateWatchParams) -> Result<Value, RpcError> {
        use orrery_ext_api::offer::Caller;
        let caller = if p.ext == self.ext.as_str() {
            Caller::Own(p.ext.clone())
        } else {
            Caller::Extension(self.ext.as_str().to_owned())
        };
        let now = offers
            .state_read(&caller, &p.ext, &p.key)
            .map_err(|e| RpcError::invalid_params(e.to_string()))?;
        let Some(peer) = self.peer.lock().clone() else {
            return Err(RpcError::internal("the guest's connection is not up yet"));
        };
        let watch = self.next_watch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (ext, key) = (p.ext.clone(), p.key.clone());
        // The registry tells a new watch its value at once; the guest gets it
        // in the answer, so only later values are sent.
        let first = std::sync::atomic::AtomicBool::new(true);
        let disposer = offers
            .watch(
                &caller,
                &p.ext,
                &p.key,
                Arc::new(move |value| {
                    if !first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                        peer.notify(
                            protocol::STATE_CHANGED,
                            serde_json::to_value(protocol::StateChangedParams {
                                watch,
                                ext: ext.clone(),
                                key: key.clone(),
                                value: value.clone(),
                            })
                            .expect("a change always serialises"),
                        );
                    }
                }),
            )
            .map_err(|e| RpcError::invalid_params(e.to_string()))?;
        self.watches.lock().insert(watch, disposer);
        Ok(serde_json::json!({ "watch": watch, "value": now }))
    }

    /// Answer `state/set` and `state/get` against this registry, too.
    #[must_use]
    pub fn with_offers(mut self, offers: Option<Arc<orrery_ext_api::offer::ExtRegistry>>) -> Self {
        self.offers = offers;
        self
    }
}

/// A denial travels to the guest as a JSON-RPC error carrying the rule, so the
/// guest's own `catch` can tell "not allowed" from "it broke".
fn to_rpc(error: BrokerError) -> RpcError {
    match error {
        BrokerError::Denied { rule, reason } => RpcError::Rpc {
            code: -32001,
            message: reason,
            data: Some(serde_json::json!({ "denied": true, "rule": rule.to_string() })),
        },
        BrokerError::Cancelled { .. } => RpcError::Cancelled,
        other => RpcError::internal(other.to_string()),
    }
}

fn bad_params(e: serde_json::Error) -> RpcError {
    RpcError::invalid_params(e.to_string())
}

#[async_trait]
impl Handler for BrokerBridge {
    async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            protocol::EVENTS_SUBSCRIBE | protocol::EVENTS_UNSUBSCRIBE => {
                let Some(offers) = &self.offers else {
                    return Err(RpcError::internal("this host has no event bus"));
                };
                if method == protocol::EVENTS_SUBSCRIBE {
                    let p: protocol::EventsSubscribeParams = serde_json::from_value(params).map_err(bad_params)?;
                    self.subscribe(offers, p)
                } else {
                    let p: protocol::EventsUnsubscribeParams = serde_json::from_value(params).map_err(bad_params)?;
                    let gone = self.subscriptions.0.lock().remove(&p.subscription);
                    Ok(serde_json::json!({ "stopped": gone.map(|t| t.abort()).is_some() }))
                }
            }
            protocol::STATE_WATCH | protocol::STATE_UNWATCH => {
                let Some(offers) = &self.offers else {
                    return Err(RpcError::internal("this host keeps no extension state"));
                };
                if method == protocol::STATE_WATCH {
                    let p: protocol::StateWatchParams = serde_json::from_value(params).map_err(bad_params)?;
                    self.watch(offers, p)
                } else {
                    let p: protocol::StateUnwatchParams = serde_json::from_value(params).map_err(bad_params)?;
                    let gone = self.watches.lock().remove(&p.watch);
                    Ok(serde_json::json!({ "stopped": gone.map(orrery_ext_api::offer::Disposer::dispose).is_some() }))
                }
            }
            protocol::AGENTS_CHILDREN | protocol::AGENTS_INSPECT | protocol::AGENTS_MESSAGE | protocol::AGENTS_STOP => {
                let Some(offers) = &self.offers else {
                    return Err(RpcError::internal("this host runs no agents"));
                };
                // The same handle a native extension holds: core's checks
                // are the same (decision 0016 §1).
                let agents = orrery_ext_api::offer::ExtCtx::attach(offers.clone(), self.ext.as_str()).agents();
                if method == protocol::AGENTS_CHILDREN {
                    return Ok(serde_json::to_value(agents.children()).unwrap_or(Value::Null));
                }
                let p: protocol::AgentParams = serde_json::from_value(params).map_err(bad_params)?;
                let refused = |why: String| RpcError::invalid_params(why);
                match method {
                    protocol::AGENTS_INSPECT => agents.inspect(&p.id, p.thread).await.map_err(refused),
                    protocol::AGENTS_MESSAGE => {
                        let text = p.text.ok_or_else(|| RpcError::invalid_params("`text` is required: what to say"))?;
                        agents.message(&p.id, &text).map_err(refused)
                    }
                    _ => agents.stop(&p.id).map(|()| serde_json::json!({ "stopped": true })).map_err(refused),
                }
            }
            protocol::STATE_SET | protocol::STATE_GET => {
                let Some(offers) = &self.offers else {
                    return Err(RpcError::internal("this host keeps no extension state"));
                };
                let ctx = orrery_ext_api::offer::ExtCtx::attach(offers.clone(), self.ext.as_str());
                if method == protocol::STATE_SET {
                    let p: protocol::StateSetParams = serde_json::from_value(params).map_err(bad_params)?;
                    ctx.state_set(&p.key, p.value)
                        .map_err(|e| RpcError::invalid_params(e.to_string()))?;
                    Ok(Value::Null)
                } else {
                    let p: protocol::StateGetParams = serde_json::from_value(params).map_err(bad_params)?;
                    Ok(ctx.state_get(&p.key).unwrap_or(Value::Null))
                }
            }
            protocol::BROKER_LIST => {
                let p: protocol::ListParams = serde_json::from_value(params).map_err(bad_params)?;
                let mut request = ListRequest::new(&p.path, p.limit);
                request.recursive = p.recursive;
                let listing = self.broker.list(request).await.map_err(to_rpc)?;
                Ok(serde_json::to_value(protocol::ListReply {
                    entries: listing
                        .entries
                        .into_iter()
                        .map(|e| protocol::ListEntryWire {
                            path: e.path.display().to_string(),
                            is_dir: e.is_dir,
                            size: e.size,
                        })
                        .collect(),
                    truncated: listing.truncated,
                })
                .expect("a listing always serialises"))
            }
            protocol::BROKER_READ => {
                let p: protocol::ReadParams = serde_json::from_value(params).map_err(bad_params)?;
                let chunk = self
                    .broker
                    .read(ReadRequest::new(&p.path, p.limit).at(p.offset))
                    .await
                    .map_err(to_rpc)?;
                Ok(serde_json::to_value(protocol::ReadReply::from_bytes(
                    &chunk.bytes,
                    chunk.eof,
                    chunk.total,
                ))
                .expect("a read reply always serialises"))
            }
            protocol::BROKER_WRITE => {
                let p: protocol::WriteParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let mut request = WriteRequest::new(&p.path, p.text.into_bytes());
                request.atomic = p.atomic;
                self.broker.write(request).await.map_err(to_rpc)?;
                Ok(Value::Null)
            }
            protocol::BROKER_SPAWN => {
                let p: protocol::SpawnParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let mut request = SpawnRequest::new(&p.program, p.args);
                request.cwd = p.cwd.map(Into::into);
                request.timeout_ms = p.timeout_ms;
                let out = self.broker.spawn(request).await.map_err(to_rpc)?;
                Ok(serde_json::to_value(protocol::SpawnReply {
                    status: out.status,
                    stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                    truncated: out.truncated,
                })
                .expect("a spawn reply always serialises"))
            }
            protocol::BROKER_FETCH => {
                let request: NetRequestWire = serde_json::from_value(params).map_err(bad_params)?;
                let response = self
                    .broker
                    .fetch(NetRequest {
                        method: request.method,
                        url: request.url,
                        headers: request.headers,
                        body: request.body.map(String::into_bytes),
                    })
                    .await
                    .map_err(to_rpc)?;
                Ok(serde_json::json!({
                    "status": response.status,
                    "headers": response.headers,
                    "body": String::from_utf8_lossy(&response.body),
                }))
            }
            protocol::BROKER_CREDENTIAL => {
                let p: protocol::CredentialParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let value = self.broker.credential(&p.name).await.map_err(to_rpc)?;
                Ok(serde_json::to_value(protocol::CredentialReply { value })
                    .expect("a credential reply always serialises"))
            }
            other => Err(RpcError::method_not_found(other)),
        }
    }

    async fn notify(&self, method: &str, _params: Value) {
        tracing::debug!(
            target: "orrery.host.rpc",
            ext = %self.ext,
            method,
            "notification from a guest"
        );
    }
}

/// `broker/fetch`'s params, with a text body.
#[derive(serde::Deserialize)]
struct NetRequestWire {
    #[serde(default = "get")]
    method: String,
    url: String,
    #[serde(default)]
    headers: Vec<(String, String)>,
    #[serde(default)]
    body: Option<String>,
}

fn get() -> String {
    "GET".to_owned()
}

#[cfg(test)]
mod tests {
    use super::{BrokerBridge, to_rpc};
    use orrery_ext_api::{BrokerError, DeniesEverything};
    use orrery_jsonrpc::{Handler, RpcError};
    use std::sync::Arc;

    #[tokio::test]
    async fn a_method_the_broker_does_not_have_is_not_found() {
        let bridge = BrokerBridge::new("x".parse().unwrap(), Arc::new(DeniesEverything));
        let answer = bridge
            .request("fs/readFileSync", serde_json::json!({}))
            .await;
        assert!(
            matches!(answer, Err(RpcError::Rpc { code, .. }) if code == RpcError::METHOD_NOT_FOUND)
        );
    }

    #[tokio::test]
    async fn a_denial_reaches_the_guest_as_a_denial() {
        let bridge = BrokerBridge::new("x".parse().unwrap(), Arc::new(DeniesEverything));
        let answer = bridge
            .request(
                crate::protocol::BROKER_SPAWN,
                serde_json::json!({ "program": "java", "args": [] }),
            )
            .await;
        match answer {
            Err(RpcError::Rpc { data, .. }) => {
                assert_eq!(data.unwrap()["denied"], true);
            }
            other => panic!("expected a denial, got {other:?}"),
        }
    }

    #[test]
    fn a_cancellation_is_not_dressed_up_as_an_internal_error() {
        let cancelled = to_rpc(BrokerError::Cancelled {
            reason: orrery_proto::CancelReason::User,
        });
        assert!(matches!(cancelled, RpcError::Cancelled));
    }
}
