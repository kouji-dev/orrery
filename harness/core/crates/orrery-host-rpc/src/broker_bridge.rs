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

mod guest_calls;

tokio::task_local! {
    /// The call the guest request being answered names ([`protocol::CALL_FIELD`]).
    static CALL: Option<String>;
}

/// One `tool/call` in flight on a guest: what an in-process tool would have
/// been handed for it.
struct Active {
    ext: ExtId,
    broker: Arc<dyn BrokerFacade>,
    ui: orrery_ext_api::SurfaceSink,
    /// The id its last surface went out under.
    shown: Option<orrery_proto::SurfaceId>,
}

/// The calls in flight on a host's guests, by call id: a guest's `broker/*`
/// and `ui/surface` during a call reach that call's own broker (its consent
/// prompts, its cancel) and surface sink, exactly as `ctx.broker` and
/// `ctx.ui` do on the native path.
#[derive(Clone, Default)]
pub struct ActiveCalls(Arc<parking_lot::Mutex<std::collections::HashMap<String, Active>>>);

impl ActiveCalls {
    /// `ctx`'s call is in flight until the answer is dropped.
    #[must_use]
    pub fn enter(&self, ext: &ExtId, ctx: &orrery_ext_api::CallCtx) -> Entered {
        let call = ctx.call.to_string();
        self.0.lock().insert(
            call.clone(),
            Active {
                ext: ext.clone(),
                broker: ctx.broker.clone(),
                ui: ctx.ui.clone(),
                shown: None,
            },
        );
        Entered {
            calls: self.clone(),
            call,
        }
    }

    /// The call `named` names; a guest that names none (an SDK older than
    /// [`protocol::CALL_FIELD`]) gets the one call in flight on `ext`, if
    /// there is exactly one. `Err` when it named a call that has settled.
    fn find<T>(
        &self,
        ext: &ExtId,
        named: Option<&str>,
        f: impl FnOnce(&mut Active) -> T,
    ) -> Result<Option<T>, ()> {
        let mut calls = self.0.lock();
        match named {
            Some(call) => calls.get_mut(call).map(f).map(Some).ok_or(()),
            None => {
                let mut mine = calls.values_mut().filter(|a| &a.ext == ext);
                Ok(match (mine.next(), mine.next()) {
                    (Some(active), None) => Some(f(active)),
                    _ => None,
                })
            }
        }
    }
}

/// A call in flight, until dropped.
pub struct Entered {
    calls: ActiveCalls,
    call: String,
}

impl Entered {
    /// The id the call's last `ui/surface` went out under, for its result to
    /// name — what `SurfaceSink::emit` does for an in-process tool.
    #[must_use]
    pub fn shown(&self) -> Option<orrery_proto::SurfaceId> {
        self.calls.0.lock().get(&self.call).and_then(|a| a.shown)
    }
}

impl Drop for Entered {
    fn drop(&mut self) {
        self.calls.0.lock().remove(&self.call);
    }
}

/// The bridge's broker once it knows the calls in flight: each request goes to
/// the broker of the call it names, and one outside any call to the host's.
struct Routed {
    ext: ExtId,
    calls: ActiveCalls,
    host: Arc<dyn BrokerFacade>,
}

impl Routed {
    fn broker(&self) -> Arc<dyn BrokerFacade> {
        let named = CALL.try_with(Clone::clone).ok().flatten();
        match self
            .calls
            .find(&self.ext, named.as_deref(), |a| a.broker.clone())
        {
            Ok(Some(broker)) => broker,
            Ok(None) => self.host.clone(),
            // Its call settled: a cancelled call's late write is refused, as
            // a native one's is.
            Err(()) => Arc::new(orrery_ext_api::DeniesEverything),
        }
    }
}

#[async_trait]
impl BrokerFacade for Routed {
    async fn read(
        &self,
        req: ReadRequest,
    ) -> orrery_ext_api::BrokerResult<orrery_ext_api::ReadChunk> {
        self.broker().read(req).await
    }
    async fn list(
        &self,
        req: ListRequest,
    ) -> orrery_ext_api::BrokerResult<orrery_ext_api::Listing> {
        self.broker().list(req).await
    }
    async fn write(&self, req: WriteRequest) -> orrery_ext_api::BrokerResult<()> {
        self.broker().write(req).await
    }
    async fn spawn(
        &self,
        req: SpawnRequest,
    ) -> orrery_ext_api::BrokerResult<orrery_ext_api::SpawnOutput> {
        self.broker().spawn(req).await
    }
    async fn fetch(
        &self,
        req: NetRequest,
    ) -> orrery_ext_api::BrokerResult<orrery_ext_api::NetResponse> {
        self.broker().fetch(req).await
    }
    async fn fetch_stream(
        &self,
        req: NetRequest,
        cred: Option<orrery_ext_api::CredUse>,
    ) -> orrery_ext_api::BrokerResult<orrery_ext_api::FetchStream> {
        self.broker().fetch_stream(req, cred).await
    }
    async fn credential(&self, name: &str) -> orrery_ext_api::BrokerResult<String> {
        self.broker().credential(name).await
    }
    async fn store_credential(&self, name: &str, secret: &str) -> orrery_ext_api::BrokerResult<()> {
        self.broker().store_credential(name, secret).await
    }
    async fn forget_credential(&self, name: &str) -> orrery_ext_api::BrokerResult<()> {
        self.broker().forget_credential(name).await
    }
    async fn has_credential(&self, name: &str) -> orrery_ext_api::BrokerResult<bool> {
        self.broker().has_credential(name).await
    }
    async fn check(
        &self,
        action: orrery_ext_api::CheckAction,
    ) -> orrery_ext_api::BrokerResult<orrery_ext_api::CheckVerdict> {
        self.broker().check(action).await
    }
    async fn approve_endpoint(
        &self,
        origin: &str,
        cred: &str,
        ask: bool,
    ) -> orrery_ext_api::BrokerResult<()> {
        self.broker().approve_endpoint(origin, cred, ask).await
    }
    fn with_secrets(
        &self,
        secrets: Arc<dyn orrery_ext_api::creds::CredStore>,
    ) -> Option<Arc<dyn BrokerFacade>> {
        self.broker().with_secrets(secrets)
    }
    fn with_granted(&self, granted: orrery_ext_api::Granted) -> Option<Arc<dyn BrokerFacade>> {
        self.broker().with_granted(granted)
    }
}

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
    /// Its requests in flight, by the id a `$/cancel` names — and its
    /// `broker/fetchStream` bodies still flowing, by [`protocol::net_stream_id`].
    joins: Joins,
    /// The workflow runs in flight on its engine, when it serves one.
    workflows: Option<crate::workflow::WorkflowRuns>,
    /// The gradings in flight on its graders, when it serves any.
    gradings: Option<crate::grader::Gradings>,
    /// The provider streams in flight, fed by its `provider/event`s.
    provider_streams: Option<crate::provider::ProviderStreams>,
    /// Its `tool/call`s in flight: where `ui/surface` draws.
    calls: ActiveCalls,
    /// Its manifest, which binds each credential to the domains it may sign
    /// for. Without one, no request it makes is signed.
    manifest: Option<Arc<orrery_ext_api::manifest::ExtensionManifest>>,
    /// One of ours (decision 0069 §5): the `net` and `creds` its manifest
    /// declares are granted unless a rule denies them (decision 0068 §2).
    shipped: bool,
    /// Its supervisor, which the hooks and tools it registers call through.
    door: crate::runtime::Door,
    /// What this run registered after `ext/load` (decision 0010 §2). Without
    /// one, `ext/register` is refused.
    registrations: Option<Arc<crate::runtime::Registrations>>,
}

type Joins = Arc<
    parking_lot::Mutex<
        std::collections::HashMap<orrery_jsonrpc::Id, tokio_util::sync::CancellationToken>,
    >,
>;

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
            joins: Joins::default(),
            workflows: None,
            gradings: None,
            provider_streams: None,
            calls: ActiveCalls::default(),
            manifest: None,
            shipped: false,
            door: crate::runtime::Door::new(),
            registrations: None,
        }
    }

    /// Let it register after `ext/load` into `registrations`, its hooks and
    /// tools reached through `door` (plan 39 P8).
    #[must_use]
    pub fn with_runtime(
        mut self,
        door: crate::runtime::Door,
        registrations: Arc<crate::runtime::Registrations>,
    ) -> Self {
        self.door = door;
        self.registrations = Some(registrations);
        self
    }

    /// It was shipped beside `orrery`: see the field.
    #[must_use]
    pub fn with_shipped(mut self, shipped: bool) -> Self {
        self.shipped = shipped;
        self
    }

    /// Sign its requests only for the domains `manifest` binds each
    /// credential to.
    #[must_use]
    pub fn with_manifest(
        mut self,
        manifest: Arc<orrery_ext_api::manifest::ExtensionManifest>,
    ) -> Self {
        self.manifest = Some(manifest);
        self
    }

    /// The broker a request answers with: the configured instance's
    /// credentials when it names a `provider/stream` this extension owns.
    fn broker_for(&self, params: &Value) -> Arc<dyn BrokerFacade> {
        params
            .get(protocol::PROVIDER_STREAM_FIELD)
            .and_then(Value::as_u64)
            .zip(self.provider_streams.as_ref())
            .and_then(|(stream, streams)| streams.secrets(&self.ext, stream))
            .and_then(|secrets| self.broker.with_secrets(secrets))
            .unwrap_or_else(|| self.broker.clone())
    }

    /// The setup of the provider stream a request names, when this extension
    /// owns it.
    fn setup_for(&self, params: &Value) -> Option<crate::provider::Setup> {
        params
            .get(protocol::PROVIDER_STREAM_FIELD)
            .and_then(Value::as_u64)
            .zip(self.provider_streams.as_ref())
            .and_then(|(stream, streams)| streams.setup(&self.ext, stream))
    }

    /// Answer a guest's requests during a call as that call: its broker, its
    /// surface sink.
    #[must_use]
    pub fn with_calls(mut self, calls: ActiveCalls) -> Self {
        self.broker = Arc::new(Routed {
            ext: self.ext.clone(),
            calls: calls.clone(),
            host: self.broker,
        });
        self.calls = calls;
        self
    }

    /// `ui/surface`: the call's own sink draws it. A call that has settled
    /// has nowhere to draw, and the surface is dropped.
    fn surface(&self, params: Value) -> Result<Value, RpcError> {
        let p: protocol::UiSurfaceParams = serde_json::from_value(params).map_err(bad_params)?;
        let Ok(Some(ui)) = self.calls.find(&self.ext, Some(&p.call), |a| a.ui.clone()) else {
            return Ok(Value::Null);
        };
        let id = ui.emit(p.surface).id;
        let _ = self
            .calls
            .find(&self.ext, Some(&p.call), |a| a.shown = id.or(a.shown));
        Ok(Value::Null)
    }

    /// Core's tree as this extension holds it: what it spawns is recorded as
    /// its (decision 0014 §6), and core's checks are a native extension's.
    fn agents(&self) -> Result<orrery_ext_api::offer::AgentsHandle, RpcError> {
        let Some(offers) = &self.offers else {
            return Err(RpcError::internal("this host runs no agents"));
        };
        Ok(orrery_ext_api::offer::ExtCtx::attach(offers.clone(), self.ext.as_str()).agents())
    }

    /// `agents/join`, until the agent ends or `cancel` fires. Cancelling ends
    /// the wait; the agent goes on.
    async fn join(
        &self,
        params: Value,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Result<Value, RpcError> {
        let p: protocol::AgentParams = serde_json::from_value(params).map_err(bad_params)?;
        let agents = self.agents()?;
        let peer = self.peer.lock().clone();
        // The extension went away: nobody reads the answer.
        let gone = async {
            match &peer {
                Some(peer) => peer.closed().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = gone => Err(RpcError::Closed),
            report = agents.join(&p.id) => {
                let report = report.map_err(RpcError::invalid_params)?;
                Ok(serde_json::to_value(protocol::AgentJoinReply { report }).expect("a report always serialises"))
            }
            () = cancel.cancelled() => Err(RpcError::Cancelled),
        }
    }

    /// `events/subscribe`: the bus, by kind, forwarded to the guest as
    /// `events/event` notifications until it unsubscribes or goes away.
    fn subscribe(
        &self,
        offers: &Arc<orrery_ext_api::offer::ExtRegistry>,
        p: protocol::EventsSubscribeParams,
    ) -> Result<Value, RpcError> {
        let kinds = p
            .kinds
            .iter()
            .map(|k| orrery_ext_api::events::EventKind::parse(k))
            .collect::<Result<Vec<_>, _>>()
            .map_err(RpcError::invalid_params)?;
        let Some(peer) = self.peer.lock().clone() else {
            return Err(RpcError::internal("the guest's connection is not up yet"));
        };
        let subscription = self
            .next_watch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut sub = offers.bus().subscribe(&kinds);
        let task = tokio::spawn(async move {
            while let Some(received) = sub.next().await {
                peer.notify(
                    protocol::EVENTS_EVENT,
                    serde_json::to_value(protocol::EventsEventParams {
                        subscription,
                        received,
                    })
                    .expect("an event always serialises"),
                );
            }
        });
        self.subscriptions
            .0
            .lock()
            .insert(subscription, task.abort_handle());
        Ok(serde_json::json!({ "subscription": subscription }))
    }

    /// Whether the guest holds a watch or a subscription open: something the
    /// host pushes to it, so it is not idle however quiet it is.
    #[must_use]
    pub fn holds_open(&self) -> bool {
        !self.watches.lock().is_empty() || !self.subscriptions.0.lock().is_empty()
    }

    /// The guest's connection, for the notifications the host sends it.
    pub fn set_peer(&self, peer: orrery_jsonrpc::Peer) {
        *self.peer.lock() = Some(peer);
    }

    /// `state/watch`: the registry's `watch`, as this extension.
    fn watch(
        &self,
        offers: &Arc<orrery_ext_api::offer::ExtRegistry>,
        p: protocol::StateWatchParams,
    ) -> Result<Value, RpcError> {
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
        let watch = self
            .next_watch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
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

    /// Answer `workflow/step` from the runs its engine has in flight.
    #[must_use]
    pub fn with_workflow_runs(mut self, runs: crate::workflow::WorkflowRuns) -> Self {
        self.workflows = Some(runs);
        self
    }

    /// `workflow/step`: one step of a run in flight, on the steps the host
    /// gave that run — the kernel's, as on the native path. It stops when the
    /// guest cancels the request or the host cancels the run.
    async fn step(
        &self,
        params: Value,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Result<Value, RpcError> {
        let p: protocol::WorkflowStepParams = serde_json::from_value(params).map_err(bad_params)?;
        let (calls, run_cancel) = self
            .workflows
            .as_ref()
            .and_then(|runs| runs.get(p.run))
            .ok_or_else(|| {
                RpcError::invalid_params(format!("no workflow run {} is in flight", p.run))
            })?;
        let step = async {
            match p.step {
                protocol::StepWire::Agent {
                    subagent,
                    input,
                    budget,
                } => calls.agent(&subagent, input, budget).await,
                protocol::StepWire::Tool { r#ref, input } => calls.tool(&r#ref, input).await,
            }
        };
        tokio::select! {
            done = step => match done {
                Ok(result) => Ok(serde_json::to_value(result).expect("a step result always serialises")),
                Err(e) => Err(RpcError::Rpc {
                    code: protocol::STEP_FAILED,
                    message: e.message,
                    data: Some(serde_json::json!({ "code": e.code })),
                }),
            },
            () = cancel.cancelled() => Err(RpcError::Cancelled),
            () = run_cancel.cancelled() => Err(RpcError::Cancelled),
        }
    }

    /// Route its `provider/event`s to the streams they name (plan 39 P7).
    #[must_use]
    pub fn with_provider_streams(mut self, streams: crate::provider::ProviderStreams) -> Self {
        self.provider_streams = Some(streams);
        self
    }

    /// Answer `session/read` and `judge/complete` from the gradings its
    /// graders have in flight.
    #[must_use]
    pub fn with_gradings(mut self, gradings: crate::grader::Gradings) -> Self {
        self.gradings = Some(gradings);
        self
    }

    /// `session/read` or `judge/complete`, for a grading in flight.
    async fn grading(
        &self,
        method: &str,
        params: Value,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Result<Value, RpcError> {
        let gradings = self
            .gradings
            .as_ref()
            .ok_or_else(|| RpcError::invalid_params(format!("`{}` serves no graders", self.ext)))?;
        if method == protocol::SESSION_READ {
            gradings.session_read(params, cancel).await
        } else {
            gradings.judge_complete(params, cancel).await
        }
    }

    /// `broker/fetchStream`: the host makes the request — signing it, when a
    /// credential is named, with a value the guest never sees — answers with
    /// the status and headers, and sends the body down as `net/chunk`s, then
    /// `net/end`. A `$/cancel` naming [`protocol::net_stream_id`], the guest
    /// hanging up, or the call's own stop ends it and drops the request.
    async fn fetch_stream(&self, params: Value) -> Result<Value, RpcError> {
        use futures_util::StreamExt as _;
        let broker = self.broker_for(&params);
        // The endpoint the person configured for this provider (decision 0003):
        // its origin is theirs to reach, and its credential may go there.
        let setup = self.setup_for(&params).unwrap_or_default();
        let mut p: protocol::FetchStreamParams =
            serde_json::from_value(params).map_err(bad_params)?;
        let to_configured = setup
            .base_url
            .as_deref()
            .is_some_and(|base| same_origin(base, &p.request.url));
        // The setup's `headers` and `query`, on its own endpoint only: a value
        // can be a secret, and the process never held it (decision 0112).
        if to_configured {
            p.request.url = setup.extra.append_query(&p.request.url);
            p.request.headers.extend_from_slice(setup.extra.headers());
        }
        let own_cred = p.cred.as_ref().is_some_and(|c| setup.owns_cred(c.name()));
        // What this request is granted outside the rules (plan 39 P7,
        // provisional): a shipped extension's declared `net`/`creds`, and the
        // configured endpoint. A deny rule still wins, in the broker.
        let granted = orrery_ext_api::Granted {
            net: to_configured
                || (self.shipped
                    && self
                        .manifest
                        .as_ref()
                        .is_some_and(|m| m.declares_net(&p.request.url))),
            creds: p.cred.is_some() && (self.shipped || to_configured || own_cred),
        };
        let broker = broker.with_granted(granted).unwrap_or(broker);
        // Invariant 2: a credential goes only where its manifest says it may,
        // or to the endpoint its setup configured.
        if let Some(cred) = &p.cred {
            let refusal = match &self.manifest {
                Some(m) if to_configured && m.declares_cred(cred.name()) => None,
                Some(m) => m.cred_refusal(cred.name(), &p.request.url),
                None => Some(format!(
                    "`{}` has no manifest on this host, so credential `{}` signs nothing",
                    self.ext,
                    cred.name()
                )),
            };
            if let Some(reason) = refusal {
                return Err(to_rpc(BrokerError::denied(reason)));
            }
            // A key its manifest binds elsewhere, going to the endpoint the setup
            // names: once per origin, a person says so (decision 0112).
            let leaves = self
                .manifest
                .as_ref()
                .is_some_and(|m| m.cred_refusal(cred.name(), &p.request.url).is_some());
            if leaves
                && let Some(origin) = orrery_ext_api::endpoint::origin_of(&p.request.url)
                && !orrery_ext_api::endpoint::is_this_machine(&origin)
            {
                broker
                    .approve_endpoint(&origin, cred.name(), setup.asks)
                    .await
                    .map_err(to_rpc)?;
            }
        }
        let Some(peer) = self.peer.lock().clone() else {
            return Err(RpcError::internal("the guest's connection is not up yet"));
        };
        let body = p
            .request
            .body_b64
            .as_deref()
            .map(protocol::ReadReply::decode_b64)
            .transpose()
            .map_err(|e| RpcError::invalid_params(format!("`body_b64` is not base64: {e}")))?;
        let request = NetRequest {
            method: p.request.method,
            url: p.request.url,
            headers: p.request.headers,
            body,
        };
        let answer = broker.fetch_stream(request, p.cred).await.map_err(to_rpc)?;
        let (stream, mut body) = (p.stream, answer.body);
        let id = orrery_jsonrpc::Id::Text(protocol::net_stream_id(stream));
        let stop = tokio_util::sync::CancellationToken::new();
        self.joins.lock().insert(id.clone(), stop.clone());
        let joins = self.joins.clone();
        tokio::spawn(async move {
            let error = loop {
                let next = tokio::select! {
                    next = body.next() => next,
                    () = stop.cancelled() => break Some("cancelled".to_owned()),
                    () = peer.closed() => break None,
                };
                match next {
                    // Room first: the next chunk is read only once the guest keeps up.
                    Some(Ok(bytes)) => {
                        let chunk =
                            serde_json::to_value(protocol::NetChunkParams::new(stream, &bytes))
                                .expect("a chunk always serialises");
                        tokio::select! {
                            () = peer.notify_paced(protocol::NET_CHUNK, chunk) => {}
                            () = stop.cancelled() => break Some("cancelled".to_owned()),
                        }
                    }
                    Some(Err(e)) => break Some(e.to_string()),
                    None => break None,
                }
            };
            joins.lock().remove(&id);
            // Dropped before the end is said: the request stops with it.
            drop(body);
            peer.notify(
                protocol::NET_END,
                serde_json::to_value(protocol::NetEndParams { stream, error })
                    .expect("an end always serialises"),
            );
        });
        Ok(serde_json::to_value(protocol::FetchStreamReply {
            stream,
            status: answer.status,
            headers: answer.headers,
        })
        .expect("a fetch reply always serialises"))
    }

    /// Answer `state/set` and `state/get` against this registry, too.
    #[must_use]
    pub fn with_offers(mut self, offers: Option<Arc<orrery_ext_api::offer::ExtRegistry>>) -> Self {
        self.offers = offers;
        self
    }
}

impl BrokerBridge {
    /// One request, with the id a `$/cancel` would name.
    async fn answer_with_id(
        &self,
        id: &orrery_jsonrpc::Id,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let cancel = tokio_util::sync::CancellationToken::new();
        self.joins.lock().insert(id.clone(), cancel.clone());
        let answer = match method {
            protocol::AGENTS_JOIN => self.join(params, cancel).await,
            protocol::WORKFLOW_STEP => self.step(params, cancel).await,
            protocol::SESSION_READ | protocol::JUDGE_COMPLETE
                if guest_calls::is_grading(method, &params) =>
            {
                self.grading(method, params, cancel).await
            }
            // Anything else is dropped when the guest cancels it: a
            // `broker/write` waiting on a consent prompt then settles it, as
            // a native tool's dropped write does.
            _ => tokio::select! {
                answer = self.request(method, params) => answer,
                () = cancel.cancelled() => Err(RpcError::Cancelled),
            },
        };
        self.joins.lock().remove(id);
        answer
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

/// A guest's calls answered in the order it sent them (see [`Handler::ordered`]).
const ORDERED: &[&str] = &[
    protocol::UI_NOTIFY,
    protocol::UI_STATUS,
    protocol::UI_SHOW,
    protocol::UI_HIDE,
    protocol::UI_A2UI,
    protocol::TOOLS_HIDE,
    protocol::TOOLS_SHOW,
    protocol::STATE_SET,
    protocol::STATE_GET,
    protocol::EXT_REGISTER,
    protocol::EXT_UNREGISTER,
];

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
                    let p: protocol::EventsSubscribeParams =
                        serde_json::from_value(params).map_err(bad_params)?;
                    self.subscribe(offers, p)
                } else {
                    let p: protocol::EventsUnsubscribeParams =
                        serde_json::from_value(params).map_err(bad_params)?;
                    let gone = self.subscriptions.0.lock().remove(&p.subscription);
                    Ok(serde_json::json!({ "stopped": gone.map(|t| t.abort()).is_some() }))
                }
            }
            protocol::STATE_WATCH | protocol::STATE_UNWATCH => {
                let Some(offers) = &self.offers else {
                    return Err(RpcError::internal("this host keeps no extension state"));
                };
                if method == protocol::STATE_WATCH {
                    let p: protocol::StateWatchParams =
                        serde_json::from_value(params).map_err(bad_params)?;
                    self.watch(offers, p)
                } else {
                    let p: protocol::StateUnwatchParams =
                        serde_json::from_value(params).map_err(bad_params)?;
                    let gone = self.watches.lock().remove(&p.watch);
                    Ok(
                        serde_json::json!({ "stopped": gone.map(orrery_ext_api::offer::Disposer::dispose).is_some() }),
                    )
                }
            }
            protocol::AGENTS_CHILDREN
            | protocol::AGENTS_INSPECT
            | protocol::AGENTS_MESSAGE
            | protocol::AGENTS_STOP => {
                let Some(offers) = &self.offers else {
                    return Err(RpcError::internal("this host runs no agents"));
                };
                // The same handle a native extension holds: core's checks
                // are the same (decision 0016 §1).
                let agents =
                    orrery_ext_api::offer::ExtCtx::attach(offers.clone(), self.ext.as_str())
                        .agents();
                if method == protocol::AGENTS_CHILDREN {
                    return Ok(serde_json::to_value(agents.children()).unwrap_or(Value::Null));
                }
                let p: protocol::AgentParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let refused = |why: String| RpcError::invalid_params(why);
                match method {
                    protocol::AGENTS_INSPECT => {
                        agents.inspect(&p.id, p.thread).await.map_err(refused)
                    }
                    protocol::AGENTS_MESSAGE => {
                        let text = p.text.ok_or_else(|| {
                            RpcError::invalid_params("`text` is required: what to say")
                        })?;
                        agents.message(&p.id, &text).map_err(refused)
                    }
                    _ => agents
                        .stop(&p.id)
                        .map(|()| serde_json::json!({ "stopped": true }))
                        .map_err(refused),
                }
            }
            protocol::EXT_REGISTER | protocol::EXT_UNREGISTER => {
                let (Some(offers), Some(registrations)) = (&self.offers, &self.registrations)
                else {
                    return Err(RpcError::internal(
                        "this host takes no registrations after load",
                    ));
                };
                if method == protocol::EXT_UNREGISTER {
                    let p: protocol::UnregisterParams =
                        serde_json::from_value(params).map_err(bad_params)?;
                    return Ok(
                        serde_json::json!({ "removed": registrations.remove(&p.kind, &p.name) }),
                    );
                }
                let mut p: protocol::RegisterParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let may = self.manifest.as_ref().is_some_and(|m| {
                    m.capabilities()
                        .iter()
                        .any(|c| c.aspect == orrery_proto::Aspect::Intercept)
                });
                let mut problems =
                    crate::runtime::withhold_intercept(&self.ext, &mut p.offers, may);
                problems.extend(crate::runtime::register(
                    offers,
                    &self.ext,
                    &self.door,
                    p.tools,
                    p.offers,
                    |kind, name, d| {
                        registrations.put(kind, name, d);
                    },
                ));
                if problems.is_empty() {
                    Ok(serde_json::json!({}))
                } else {
                    Err(RpcError::invalid_params(problems.join("; ")))
                }
            }
            // Another extension's tool, through the host's dispatch (decision 0010 §4).
            protocol::EXT_CALL => {
                let Some(offers) = &self.offers else {
                    return Err(RpcError::internal("this host reaches no other extension"));
                };
                crate::runtime::call_as(offers, &self.ext, params).await
            }
            protocol::AGENTS_SPAWN => {
                let p: protocol::AgentSpawnParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let (parent, request) = p.into_request().map_err(RpcError::invalid_params)?;
                let tree = self.agents()?.get().ok_or_else(|| {
                    RpcError::invalid_params("sub-agents need a run: none is going")
                })?;
                let id = tree
                    .spawn(&parent, request)
                    .await
                    .map_err(RpcError::invalid_params)?;
                Ok(serde_json::to_value(protocol::AgentSpawnReply { id })
                    .expect("an id always serialises"))
            }
            // The session's asker, as `ToolCtx::ask_person` reaches it natively.
            protocol::PERSON_ASK => self.person_ask(params).await,
            protocol::AGENTS_LIST => {
                let list = self
                    .agents()?
                    .get()
                    .map(|tree| tree.list())
                    .unwrap_or_default();
                Ok(serde_json::to_value(list).unwrap_or(Value::Null))
            }
            // Without the id a `$/cancel` would name: it waits until the agent ends.
            protocol::AGENTS_JOIN => {
                self.join(params, tokio_util::sync::CancellationToken::new())
                    .await
            }
            protocol::WORKFLOW_STEP => {
                self.step(params, tokio_util::sync::CancellationToken::new())
                    .await
            }
            protocol::SESSION_READ | protocol::JUDGE_COMPLETE
                if guest_calls::is_grading(method, &params) =>
            {
                self.grading(method, params, tokio_util::sync::CancellationToken::new())
                    .await
            }
            // The plan-40 host services, through the registry's facades.
            m if guest_calls::METHODS.contains(&m) => self.guest_call(m, params).await,
            protocol::STATE_SET | protocol::STATE_GET => {
                let Some(offers) = &self.offers else {
                    return Err(RpcError::internal("this host keeps no extension state"));
                };
                let ctx = orrery_ext_api::offer::ExtCtx::attach(offers.clone(), self.ext.as_str());
                if method == protocol::STATE_SET {
                    let p: protocol::StateSetParams =
                        serde_json::from_value(params).map_err(bad_params)?;
                    ctx.state_set(&p.key, p.value)
                        .map_err(|e| RpcError::invalid_params(e.to_string()))?;
                    Ok(Value::Null)
                } else {
                    let p: protocol::StateGetParams =
                        serde_json::from_value(params).map_err(bad_params)?;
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
            protocol::BROKER_CHECK => {
                let p: protocol::CheckParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let action = p.action().ok_or_else(|| {
                    RpcError::invalid_params(format!(
                        "`{}` is not an aspect broker/check knows: read, write, spawn or net",
                        p.aspect
                    ))
                })?;
                let verdict = self.broker.check(action).await.map_err(to_rpc)?;
                Ok(serde_json::to_value(protocol::CheckReply::of(&verdict))
                    .expect("a check reply always serialises"))
            }
            protocol::BROKER_SPAWN => {
                let p: protocol::SpawnParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let mut request = SpawnRequest::new(&p.program, p.args);
                request.cwd = p.cwd.map(Into::into);
                request.timeout_ms = p.timeout_ms;
                request.output_bytes = p.output_bytes;
                request.shell_line = p.shell_line;
                request.own = p.own;
                request.both_ends = p.both_ends;
                let out = self.broker.spawn(request).await.map_err(to_rpc)?;
                Ok(serde_json::to_value(protocol::SpawnReply {
                    status: out.status,
                    stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                    truncated: out.truncated,
                    timed_out: out.timed_out,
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
            protocol::BROKER_FETCH_STREAM => self.fetch_stream(params).await,
            protocol::BROKER_CREDENTIAL => {
                let p: protocol::CredentialParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let value = self.broker.credential(&p.name).await.map_err(to_rpc)?;
                Ok(serde_json::to_value(protocol::CredentialReply { value })
                    .expect("a credential reply always serialises"))
            }
            protocol::BROKER_HAS_CREDENTIAL => {
                let broker = self.broker_for(&params);
                let setup = self.setup_for(&params);
                let p: protocol::CredentialParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                // A setup's own credential is the setup's (decision 0003), as a
                // shipped extension's declared one is (plan 39 P7, provisional).
                let creds = (self.shipped
                    && self
                        .manifest
                        .as_ref()
                        .is_some_and(|m| m.declares_cred(&p.name)))
                    || setup.is_some_and(|s| s.owns_cred(&p.name));
                let broker = broker
                    .with_granted(orrery_ext_api::Granted { net: false, creds })
                    .unwrap_or(broker);
                let has = broker.has_credential(&p.name).await.map_err(to_rpc)?;
                Ok(serde_json::json!(protocol::HasCredentialReply { has }))
            }
            other => Err(RpcError::method_not_found(other)),
        }
    }

    /// Calls whose effect depends on this guest's earlier calls run in the
    /// order sent, since a guest may pipeline them (`ui/show` then `ui/data`
    /// unawaited). The peer keeps the order; only this bridge knows which
    /// methods need it. Each is quick and never calls back. Left out:
    /// `session/append` (may wait seconds for a lease, which would stall the
    /// screen's calls), and calls answered with an id the next one names
    /// (`timer/*`, `agents/*`): a guest must await those anyway.
    fn ordered(&self, method: &str) -> bool {
        ORDERED.contains(&method)
    }

    async fn request_with_id(
        &self,
        id: &orrery_jsonrpc::Id,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        if method == protocol::UI_SURFACE {
            return self.surface(params);
        }
        let call = params
            .get(protocol::CALL_FIELD)
            .and_then(Value::as_str)
            .map(str::to_owned);
        CALL.scope(call, self.answer_with_id(id, method, params))
            .await
    }

    async fn notify(&self, method: &str, params: Value) {
        if let Some(id) = orrery_jsonrpc::cancel::requested(method, &params) {
            if let Some(cancel) = self.joins.lock().get(&id) {
                cancel.cancel();
            }
            return;
        }
        if method == protocol::PROVIDER_EVENT {
            if let Some(streams) = &self.provider_streams {
                streams.event(&self.ext, params).await;
            }
            return;
        }
        if method == protocol::AGENTS_LIMIT {
            if let (Ok(p), Ok(Some(tree))) = (
                serde_json::from_value::<protocol::AgentLimitParams>(params),
                self.agents().map(|a| a.get()),
            ) {
                tree.limit_exceeded(&p.key, p.asked, p.limit);
            }
            return;
        }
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

    /// A `$/cancel` naming an `agents/join` ends that wait: the guest's
    /// tool call was stopped, so nothing waits for the answer. So does the
    /// guest going away.
    #[tokio::test]
    async fn a_cancel_or_a_guest_that_left_ends_a_join() {
        use orrery_ext_api::offer::{AgentsFacade, ExtRegistry, SpawnRequest};
        struct Never;
        #[async_trait::async_trait]
        impl AgentsFacade for Never {
            async fn spawn(&self, _: &str, _: SpawnRequest) -> Result<String, String> {
                Ok("sub-1".into())
            }
            fn list(&self) -> Vec<orrery_proto::AgentInfo> {
                Vec::new()
            }
            fn limit_exceeded(&self, _: &str, _: u64, _: u64) {}
            async fn join(&self, _: &str) -> Result<String, String> {
                std::future::pending().await
            }
            fn owner(&self, _: &str) -> Option<String> {
                Some("x".into())
            }
        }
        let offers = ExtRegistry::new();
        offers.set_agents(Arc::new(Never));
        let bridge = Arc::new(
            BrokerBridge::new("x".parse().unwrap(), Arc::new(DeniesEverything))
                .with_offers(Some(offers)),
        );
        let id = orrery_jsonrpc::Id::Num(7);
        let join = || {
            let (bridge, id) = (bridge.clone(), id.clone());
            tokio::spawn(async move {
                bridge
                    .request_with_id(
                        &id,
                        crate::protocol::AGENTS_JOIN,
                        serde_json::json!({ "id": "sub-1" }),
                    )
                    .await
            })
        };
        let waiting = join();
        while bridge.joins.lock().is_empty() {
            tokio::task::yield_now().await;
        }
        bridge
            .notify(
                orrery_jsonrpc::cancel::METHOD,
                orrery_jsonrpc::cancel::params(&id),
            )
            .await;
        assert!(matches!(waiting.await.unwrap(), Err(RpcError::Cancelled)));
        assert!(bridge.joins.lock().is_empty());

        let (host, guest) = tokio::io::duplex(1024);
        let (reader, writer) = tokio::io::split(host);
        bridge.set_peer(orrery_jsonrpc::Peer::spawn(
            reader,
            writer,
            orrery_jsonrpc::Framing::ContentLength,
            bridge.clone(),
        ));
        let waiting = join();
        while bridge.joins.lock().is_empty() {
            tokio::task::yield_now().await;
        }
        drop(guest);
        let ended = tokio::time::timeout(std::time::Duration::from_secs(5), waiting)
            .await
            .expect("the wait ends with the connection");
        assert!(matches!(ended.unwrap(), Err(RpcError::Closed)));
        assert!(bridge.joins.lock().is_empty());
    }

    #[test]
    fn a_cancellation_is_not_dressed_up_as_an_internal_error() {
        let cancelled = to_rpc(BrokerError::Cancelled {
            reason: orrery_proto::CancelReason::User,
        });
        assert!(matches!(cancelled, RpcError::Cancelled));
    }
}

/// Whether two URLs share a scheme, host and port.
fn same_origin(a: &str, b: &str) -> bool {
    use orrery_ext_api::endpoint::origin_of;
    origin_of(a).is_some_and(|o| origin_of(b) == Some(o))
}

#[cfg(test)]
mod origin_tests {
    #[test]
    fn same_origin_is_scheme_host_and_port() {
        assert!(super::same_origin(
            "http://127.0.0.1:9/v1",
            "http://127.0.0.1:9/v1/models"
        ));
        assert!(!super::same_origin(
            "http://127.0.0.1:9/v1",
            "http://127.0.0.1:10/v1"
        ));
        assert!(!super::same_origin(
            "http://a.example/v1",
            "https://a.example/v1"
        ));
        assert!(!super::same_origin(
            "http://a.example/v1",
            "http://evil.example/?a.example"
        ));
    }
}
