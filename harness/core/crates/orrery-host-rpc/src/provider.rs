//! Providers that run in an extension's process (plan 39 P7).
//!
//! [`RpcProvider`] is the host's [`Provider`] for one id a guest's `ext/load`
//! listed: `stream` is `provider/stream` down the connection, and each
//! `ModelEvent` comes back up as a `provider/event` notification, routed by
//! the [`BrokerBridge`](crate::BrokerBridge) to the stream it names through
//! [`ProviderStreams`]. Everything the trait answers without awaiting —
//! capabilities, prices, windows — crossed once, as data, in `ext/load`.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use orrery_ext_api::def::{ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::endpoint::{Extra, without_tables};
use orrery_jsonrpc::RpcError;
use orrery_proto::ExtId;
use orrery_proto::{AuthVar, Field, FieldKind, Surface, SurfaceKind};
use orrery_provider::{
    AuthCtx, AuthMethod, AuthState, Capabilities, EitherAuth, HeuristicCounter, ModelEvent,
    ModelList, ModelRequest, Provider, ProviderAuth, ProviderError, TokenCounter,
};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::protocol;
use crate::workflow::GuestCalls;

/// A declared OAuth sign-in, as it is listed.
const OAUTH: AuthMethod = AuthMethod::oauth("oauth", "Sign in with your own OAuth client");

/// What a provider that did not say is assumed to do.
// shortcut: a guess for a provider whose capabilities depend on its settings;
// ask the guest once built (`provider/capabilities`) when one needs better.
const ASSUMED: Capabilities = Capabilities {
    tools: true,
    images: false,
    cache: false,
    max_context: 128_000,
    max_output: 8_192,
};

/// Where a stream's credentials resolve on the host: its instance's store.
type Secrets = Option<Arc<dyn orrery_ext_api::creds::CredStore>>;

/// How many model events wait for their reader before the guest's
/// notifications wait too: backpressure through the pipe onto the guest.
pub const EVENTS_ROOM: usize = 256;

/// One open stream: its owner, where its events go, where it signs, and its
/// setup.
type OpenStreams = HashMap<u64, (ExtId, mpsc::Sender<ModelEvent>, Secrets, Setup)>;

/// What a stream's configured setup grants its requests (decision 0003:
/// config is the setup; plan 39 P7, provisional).
#[derive(Clone, Debug, Default)]
pub(crate) struct Setup {
    /// The endpoint it configured (`baseUrl`): that origin is reachable.
    pub(crate) base_url: Option<String>,
    /// Its own grant: the credential it signs with, and its parts.
    pub(crate) grant: Option<String>,
    /// The `headers` and `query` the host adds to its requests: a process never
    /// sees their values (decision 0112).
    pub(crate) extra: Arc<Extra>,
    /// Whether a person can be asked while this waits. A model list cannot: it
    /// runs under a timeout, often before any turn (decision 0112).
    pub(crate) asks: bool,
}

impl Setup {
    /// Whether credential `name` is this setup's own: its grant, or a part of it.
    pub(crate) fn owns_cred(&self, name: &str) -> bool {
        self.grant.as_deref().is_some_and(|g| {
            name == g
                || name
                    .strip_prefix(g)
                    .is_some_and(|rest| rest.starts_with('.'))
        })
    }
}

/// The streams in flight, by the id `provider/stream` named, each with the
/// extension allowed to feed it. One is shared by the host's providers and
/// every bridge.
#[derive(Clone, Default)]
pub struct ProviderStreams {
    open: Arc<parking_lot::Mutex<OpenStreams>>,
    next: Arc<AtomicU64>,
}

impl std::fmt::Debug for ProviderStreams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderStreams")
            .field("in_flight", &self.open.lock().len())
            .finish()
    }
}

/// Closes a stream's entry when the stream ends or is dropped.
struct Open {
    streams: ProviderStreams,
    stream: u64,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.streams.open.lock().remove(&self.stream);
    }
}

impl ProviderStreams {
    /// None in flight.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn open(
        &self,
        ext: ExtId,
        secrets: Secrets,
        setup: Setup,
    ) -> (Open, mpsc::Receiver<ModelEvent>) {
        let stream = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = mpsc::channel(EVENTS_ROOM);
        self.open.lock().insert(stream, (ext, tx, secrets, setup));
        (
            Open {
                streams: self.clone(),
                stream,
            },
            rx,
        )
    }

    /// The store stream `stream` signs with, when `ext` owns it and its
    /// instance gave one.
    pub(crate) fn secrets(&self, ext: &ExtId, stream: u64) -> Secrets {
        self.open
            .lock()
            .get(&stream)
            .filter(|(owner, _, _, _)| owner == ext)
            .and_then(|(_, _, secrets, _)| secrets.clone())
    }

    /// Stream `stream`'s setup, when `ext` owns it.
    pub(crate) fn setup(&self, ext: &ExtId, stream: u64) -> Option<Setup> {
        self.open
            .lock()
            .get(&stream)
            .filter(|(owner, _, _, _)| owner == ext)
            .map(|(_, _, _, setup)| setup.clone())
    }

    /// `provider/event` from `ext`: one event for the stream it names, once
    /// its reader has room. An event for a stream that has ended, or that
    /// another extension owns, is dropped.
    pub(crate) async fn event(&self, ext: &ExtId, params: Value) {
        let Ok(p) = serde_json::from_value::<protocol::ProviderEventParams>(params) else {
            tracing::debug!(target: "orrery.host.rpc", ext = %ext, "an unusable provider/event");
            return;
        };
        let tx = self
            .open
            .lock()
            .get(&p.stream)
            .filter(|(owner, _, _, _)| owner == ext)
            .map(|(_, tx, _, _)| tx.clone());
        if let Some(tx) = tx {
            let _ = tx.send(p.event).await;
        }
    }

    /// Nothing more can come from `ext`'s process: its streams' readers end
    /// once they have what already arrived.
    pub(crate) fn end(&self, ext: &ExtId) {
        self.open.lock().retain(|_, (owner, _, _, _)| owner != ext);
    }
}

/// One provider a guest serves, reached over its connection, built from one
/// settings table.
pub struct RpcProvider {
    id: String,
    ext: ExtId,
    settings: ProviderSettings,
    capabilities: Capabilities,
    context: Vec<(String, orrery_provider::ContextOps)>,
    guest: Arc<dyn GuestCalls>,
    streams: ProviderStreams,
    secrets: Secrets,
    grant: Option<String>,
    extra: Arc<Extra>,
    /// Its guest declared `request_delta`: a request continuing the last one
    /// carries only the messages after it.
    request_delta: bool,
}

impl std::fmt::Debug for RpcProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RpcProvider")
            .field("id", &self.id)
            .field("ext", &self.ext)
            .finish_non_exhaustive()
    }
}

impl RpcProvider {
    /// Provider `id` of `ext`, behind `guest`, built from `settings`.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        ext: ExtId,
        settings: ProviderSettings,
        capabilities: Capabilities,
        guest: Arc<dyn GuestCalls>,
        streams: ProviderStreams,
    ) -> Self {
        Self {
            id: id.into(),
            ext,
            settings,
            capabilities,
            context: Vec::new(),
            guest,
            streams,
            secrets: None,
            grant: None,
            extra: Arc::default(),
            request_delta: false,
        }
    }

    /// Its guest takes requests in parts (`request_delta` in its `ext/load`).
    #[must_use]
    pub fn with_request_delta(mut self, delta: bool) -> Self {
        self.request_delta = delta;
        self
    }

    /// What it can carry out for the context, per model prefix. A setup with
    /// its own endpoint gets none of it: a gateway may not take these fields.
    #[must_use]
    pub fn with_context(mut self, context: Vec<(String, orrery_provider::ContextOps)>) -> Self {
        if self.settings.base_url().is_none() {
            self.context = context;
        }
        self
    }

    /// The `headers` and `query` the host adds to this provider's requests.
    #[must_use]
    pub fn with_extra(mut self, extra: Extra) -> Self {
        self.extra = Arc::new(extra);
        self
    }

    fn setup(&self, asks: bool) -> Setup {
        Setup {
            base_url: self.settings.base_url().map(str::to_owned),
            // Only a setup with a store of its own owns a credential.
            grant: self.secrets.as_ref().and(self.grant.clone()),
            extra: Arc::clone(&self.extra),
            asks,
        }
    }

    /// Its credential lives under `grant`: what its setup's store signs with.
    #[must_use]
    pub fn with_grant(mut self, grant: impl Into<String>) -> Self {
        self.grant = Some(grant.into());
        self
    }

    /// Resolve what its guest signs with from `secrets`: the configured
    /// instance's store (its `apiKey`, its grant), host-side.
    #[must_use]
    pub fn with_secrets(mut self, secrets: Arc<dyn orrery_ext_api::creds::CredStore>) -> Self {
        self.secrets = Some(secrets);
        self
    }
}

/// [`protocol::ProviderStreamParams`] by reference, field for field and in
/// its order: the request is serialised from the kernel's copy, not cloned
/// into a `RequestWire` first.
#[derive(serde::Serialize)]
struct StreamParamsRef<'a> {
    stream: u64,
    provider: &'a str,
    settings: &'a ProviderSettings,
    request: RequestRef<'a>,
}

/// [`protocol::RequestWire`] by reference; its `skip_serializing_if`s kept.
#[derive(serde::Serialize)]
struct RequestRef<'a> {
    model: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<&'a str>,
    messages: &'a [orrery_proto::Message],
    tools: &'a [orrery_proto::ToolDescriptor],
    max_output_tokens: u64,
    /// Widened as a `Value` widened it, so the digits on the wire stay the same.
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f64>,
    stop: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    cache_breakpoint: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    effort: Option<&'a str>,
    #[serde(skip_serializing_if = "<[usize]>::is_empty")]
    one_turn: &'a [usize],
    #[serde(skip_serializing_if = "<[orrery_proto::ToolDescriptor]>::is_empty")]
    deferred_tools: &'a [orrery_proto::ToolDescriptor],
    #[serde(skip_serializing_if = "Option::is_none")]
    clear_results: Option<(u64, u32, u64, &'a [String])>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    prefix_edited: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    conversation: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    messages_base: Option<usize>,
}

/// `provider/stream`'s params for `req` as compact JSON: one serialisation,
/// with no copy of its messages and no `Value` of them. With `chain`, the
/// conversation's key and, when it continues the last request, how many
/// messages that one had: only the messages after them are written.
fn stream_params(
    stream: u64,
    provider: &str,
    settings: &ProviderSettings,
    req: &ModelRequest,
    chain: Option<(&str, Option<usize>)>,
) -> Vec<u8> {
    let base = chain
        .and_then(|(_, base)| base)
        .filter(|base| *base <= req.messages.len());
    let request = RequestRef {
        model: &req.model,
        system: req.system.as_deref(),
        messages: &req.messages[base.unwrap_or(0)..],
        tools: &req.tools,
        max_output_tokens: req.max_output_tokens,
        temperature: req.temperature.map(f64::from),
        stop: &req.stop,
        cache_breakpoint: req.cache_breakpoint,
        effort: req.effort.as_deref(),
        one_turn: &req.one_turn,
        deferred_tools: &req.deferred_tools,
        clear_results: req.clear_results.as_ref().map(|c| {
            (
                c.trigger_tokens,
                c.keep,
                c.at_least_tokens,
                c.exclude.as_slice(),
            )
        }),
        prefix_edited: req.prefix_edited,
        conversation: chain.map(|(key, _)| key),
        messages_base: base,
    };
    serde_json::to_vec(&StreamParamsRef {
        stream,
        provider,
        settings,
        request,
    })
    .expect("a request always serialises")
}

/// Where a stream is: the call still out, then the events it promised.
struct Run {
    call: Option<futures_util::future::BoxFuture<'static, Result<Value, RpcError>>>,
    rx: mpsc::Receiver<ModelEvent>,
    /// The guest's process is gone and its events are all read.
    ended: bool,
    got: u64,
    want: Option<u64>,
    tail: Option<ProviderError>,
    cancel: CancellationToken,
    _open: Open,
}

fn failed(id: &str, e: impl std::fmt::Display) -> ProviderError {
    ProviderError::Connection(format!("provider `{id}` in its own process: {e}"))
}

impl Provider for RpcProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn context_ops(&self, model: &str) -> orrery_provider::ContextOps {
        self.context
            .iter()
            .find(|(prefix, _)| model.starts_with(prefix.as_str()))
            .map(|(_, ops)| *ops)
            .unwrap_or_default()
    }

    /// Dropping the stream, or cancelling `cancel`, sends `$/cancel` and the
    /// guest stops its own request.
    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let (open, rx) =
            self.streams
                .open(self.ext.clone(), self.secrets.clone(), self.setup(true));
        // In parts only for a guest that said it takes them, on a chain the kernel named.
        let chain = self
            .request_delta
            .then(orrery_session::Continuation::current)
            .flatten();
        let chain_ref = chain.as_ref().map(|c| (c.key.as_str(), c.base));
        let params = stream_params(open.stream, &self.id, &self.settings, &req, chain_ref);
        // A guest that does not hold the base is sent the request whole, once, unseen.
        let resend = chain.filter(|c| c.base.is_some()).map(|c| {
            (
                c.key,
                req,
                self.settings.clone(),
                open.stream,
                self.id.clone(),
            )
        });
        let (guest, token, id) = (self.guest.clone(), cancel.clone(), self.id.clone());
        let call = Box::pin(async move {
            let answer = guest
                .call_serialized(protocol::PROVIDER_STREAM, params, &token)
                .await;
            match (answer, resend) {
                (Err(RpcError::Rpc { code, .. }), Some((key, req, settings, stream, provider)))
                    if code == protocol::NEED_FULL =>
                {
                    let whole =
                        stream_params(stream, &provider, &settings, &req, Some((&key, None)));
                    drop(req);
                    guest
                        .call_serialized(protocol::PROVIDER_STREAM, whole, &token)
                        .await
                }
                (answer, _) => answer,
            }
        });
        let run = Run {
            call: Some(call),
            rx,
            ended: false,
            got: 0,
            want: None,
            tail: None,
            cancel,
            _open: open,
        };
        Box::pin(futures_util::stream::unfold(run, move |mut run| {
            let id = id.clone();
            async move {
                loop {
                    if let Some(want) = run.want {
                        if run.got < want
                            && let Some(event) = run.rx.recv().await
                        {
                            run.got += 1;
                            return Some((Ok(event), run));
                        }
                        return run.tail.take().map(|e| (Err(e), run));
                    }
                    enum Next {
                        Event(Option<ModelEvent>),
                        Answer(Result<Value, RpcError>),
                        Cancelled,
                    }
                    let next = {
                        let Run {
                            call,
                            rx,
                            ended,
                            cancel,
                            ..
                        } = &mut run;
                        let call = call
                            .as_mut()
                            .expect("a stream without its answer has its call");
                        tokio::select! {
                            biased;
                            event = rx.recv(), if !*ended => Next::Event(event),
                            answer = call => Next::Answer(answer),
                            () = cancel.cancelled() => Next::Cancelled,
                        }
                    };
                    match next {
                        // Its process is gone (`ProviderStreams::end`): the call fails next.
                        Next::Event(None) => run.ended = true,
                        Next::Event(Some(event)) => {
                            run.got += 1;
                            return Some((Ok(event), run));
                        }
                        Next::Answer(answer) => {
                            run.call = None;
                            let (want, tail) = match answer
                                .map(serde_json::from_value::<protocol::ProviderStreamReply>)
                            {
                                Ok(Ok(reply)) => (reply.events, reply.error),
                                Ok(Err(e)) => (
                                    run.got,
                                    Some(failed(&id, format!("an unusable answer: {e}"))),
                                ),
                                Err(e) => (run.got, Some(failed(&id, e))),
                            };
                            (run.want, run.tail) = (Some(want), tail);
                        }
                        Next::Cancelled => return None,
                    }
                }
            }
        }))
    }

    // shortcut: a heuristic, not the guest's counter; send counts over the
    // wire when a provider's real tokeniser matters for compaction.
    fn counter(&self) -> Arc<dyn TokenCounter> {
        Arc::new(HeuristicCounter::default())
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        Arc::new(NotOverTheWire)
    }

    /// `provider/models` down the connection. Its broker requests sign with
    /// this instance's store, as a stream's do. A guest that does not know the
    /// method cannot list.
    fn models(&self) -> ModelList {
        let (open, _rx) =
            self.streams
                .open(self.ext.clone(), self.secrets.clone(), self.setup(false));
        let params = serde_json::json!(protocol::ProviderModelsParams {
            stream: open.stream,
            provider: self.id.clone(),
            settings: self.settings.clone(),
        });
        let (guest, id) = (self.guest.clone(), self.id.clone());
        Box::pin(async move {
            let _open = open;
            let answer = guest
                .call(protocol::PROVIDER_MODELS, params, &CancellationToken::new())
                .await;
            match answer {
                Err(RpcError::Rpc {
                    code: RpcError::METHOD_NOT_FOUND,
                    ..
                }) => Ok(None),
                Err(e) => Err(failed(&id, e)),
                Ok(value) => match serde_json::from_value::<protocol::ProviderModelsReply>(value) {
                    Ok(protocol::ProviderModelsReply { error: Some(e), .. }) => Err(e),
                    Ok(reply) => Ok(reply.models),
                    Err(e) => Err(failed(&id, format!("an unusable answer: {e}"))),
                },
            }
        })
    }
}

/// A key under the provider's grant, held by the host's store for that
/// instance (its `apiKey`, a stored key, the variables it declared): what a
/// provider in its own process signs in with. The guest never sees the value
/// (decision 0066 (b)).
struct KeyAuth {
    grant: String,
    store: Arc<dyn orrery_ext_api::creds::CredStore>,
    vars: &'static [AuthVar],
    methods: [AuthMethod; 1],
    /// A missing key is `NeedsLogin` (a hosted API), not `Anonymous` (a
    /// server on this machine): read from the declared variables.
    required: bool,
}

impl KeyAuth {
    /// `vars` are what the method reads; `required` whether a missing key
    /// is a login to do.
    fn new(
        grant: String,
        store: Arc<dyn orrery_ext_api::creds::CredStore>,
        vars: &'static [AuthVar],
        required: bool,
    ) -> Self {
        Self {
            grant,
            store,
            vars,
            methods: [AuthMethod::api_key("api-key", "API key", vars)],
            required,
        }
    }

    /// Whether the grant, or any part a variable names, holds a value.
    async fn has(&self) -> Result<bool, ProviderError> {
        let auth = |e: orrery_ext_api::BrokerError| ProviderError::Auth(e.to_string());
        if self.store.has(&self.grant).await.map_err(auth)? {
            return Ok(true);
        }
        for var in self.vars.iter().filter(|v| !v.key.is_empty()) {
            if self
                .store
                .has(&var.grant_name(&self.grant))
                .await
                .map_err(auth)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[async_trait]
impl ProviderAuth for KeyAuth {
    fn methods(&self) -> &[AuthMethod] {
        &self.methods
    }

    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(match self.has().await? {
            true => AuthState::Ready {
                account: None,
                expires_at: None,
            },
            false if self.required => AuthState::NeedsLogin {
                reason: format!(
                    "no key for `{grant}`: run `/providers {grant}` (or `orrery providers add {grant}`), or set {var}",
                    grant = self.grant,
                    var = self.vars.first().map_or_else(
                        || orrery_ext_api::creds::EnvCredStore::var(&self.grant),
                        |v| v.name.to_owned()
                    ),
                ),
            },
            false => AuthState::Anonymous,
        })
    }

    async fn login(&self, ctx: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        let form = Surface::new(SurfaceKind::Form {
            fields: vec![Field {
                name: "api_key".to_owned(),
                label: match self.required {
                    true => format!("API key for `{}`", self.grant),
                    false => format!(
                        "API key for `{}` (leave blank for a local server)",
                        self.grant
                    ),
                },
                // Secret, so no client echoes it into a transcript.
                kind: FieldKind::Secret {},
                required: self.required,
                default: None,
            }],
            submit: "Save".to_owned(),
        });
        let answer = ctx.ask(form).await?;
        let key = answer
            .get("api_key")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let store = |e: orrery_ext_api::BrokerError| ProviderError::Auth(e.to_string());
        if key.is_empty() {
            if self.required {
                return Err(ProviderError::Auth(format!(
                    "`{}` cannot be used without a key; nothing was stored",
                    self.grant
                )));
            }
            // Blank is "this server wants no key": clear a stale one.
            self.store.clear(&self.grant).await.map_err(store)?;
            return Ok(AuthState::Anonymous);
        }
        self.store.put(&self.grant, &key).await.map_err(store)?;
        self.state().await
    }

    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        // A key has nothing to renew.
        self.state().await
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        self.store
            .clear(&self.grant)
            .await
            .map_err(|e| ProviderError::Auth(e.to_string()))
    }
}

/// A login for a provider in its own process.
// shortcut: `state`/`login`/`refresh`/`logout` are not on the wire yet (plan
// 39 P7, with decision 0066 open question 1); the fixture needs none.
struct NotOverTheWire;

fn unsupported() -> ProviderError {
    ProviderError::Auth(
        "signing in to a provider in its own process is not supported yet".to_owned(),
    )
}

#[async_trait]
impl ProviderAuth for NotOverTheWire {
    fn methods(&self) -> &[AuthMethod] {
        &[]
    }

    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }

    async fn login(&self, _: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        Err(unsupported())
    }

    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        Err(unsupported())
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        Err(unsupported())
    }
}

/// The variables a guest declared, as the `&'static` set a [`ProviderDef`]
/// holds. shortcut: leaked per load (a few short names per provider, for the
/// life of the process); upgrade when `ProviderDef::vars` owns its strings.
fn leak_vars(vars: &[protocol::AuthVarWire]) -> &'static [orrery_proto::AuthVar] {
    if vars.is_empty() {
        return &[];
    }
    let leak = |s: &str| -> &'static str { Box::leak(s.to_owned().into_boxed_str()) };
    Box::leak(
        vars.iter()
            .map(|v| orrery_proto::AuthVar {
                name: leak(&v.name),
                key: leak(&v.key),
                required: v.required,
                secret: v.secret,
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}

/// The providers a guest's `ext/load` listed, as the host registers them:
/// each builds an [`RpcProvider`] from the settings it is given.
#[must_use]
pub fn provider_defs(
    ext: &ExtId,
    guest: Arc<dyn GuestCalls>,
    streams: ProviderStreams,
    listed: &[protocol::ProviderWire],
) -> Vec<ProviderDef> {
    listed
        .iter()
        .map(|wire| {
            let (id, ext, guest, streams) =
                (wire.id.clone(), ext.clone(), guest.clone(), streams.clone());
            let grant = wire.grant.clone();
            let capabilities = wire.capabilities.unwrap_or(ASSUMED);
            let context = wire.context.clone();
            let request_delta = wire.request_delta;
            let mut def = ProviderDef::new(
                wire.id.clone(),
                wire.label.clone(),
                Arc::new(move |settings: &ProviderSettings, ctx: &ProviderCtx| {
                    // Read here, on the host: a bad table fails when the provider
                    // is built, and its values never cross to the process.
                    let extra = Extra::from_settings(settings)?;
                    Ok(Arc::new(
                        RpcProvider::new(
                            id.clone(),
                            ext.clone(),
                            without_tables(settings),
                            capabilities,
                            guest.clone(),
                            streams.clone(),
                        )
                        .with_secrets(ctx.creds())
                        .with_grant(grant.clone())
                        .with_extra(extra)
                        .with_context(context.clone())
                        .with_request_delta(request_delta),
                    ) as Arc<dyn Provider>)
                }),
            )
            .with_grant(wire.grant.clone())
            .with_form(wire.form.clone())
            .with_endpoint(wire.endpoint.clone())
            .with_prices(wire.prices.clone())
            .with_windows(wire.windows.clone());
            def.key_help = wire.key_help.clone();
            def.vars = leak_vars(&wire.vars);
            def.multi = wire.multi;
            def.settings = wire.settings.clone();
            def.capabilities = wire.capabilities;
            def.context = wire.context.clone();
            def.login_command = wire.login_command.clone();
            def.login_warning = wire.login_warning.clone();
            def.login_foot = wire.login_foot.clone();
            if wire.signs_in || wire.oauth.is_some() {
                // The host keeps the key and runs a declared OAuth sign-in;
                // the provider names a credential per request and never sees
                // either (decision 0066 (b)).
                let (grant, vars, oauth) = (wire.grant.clone(), def.vars, wire.oauth.clone());
                let required = vars.iter().any(|v| v.required);
                // A key method always names a variable, so a setup asks for the
                // key itself (an optional one may be left blank): one derived
                // from the grant when the provider declared none.
                let key_vars: &'static [AuthVar] = if vars.is_empty() {
                    let name = orrery_ext_api::creds::EnvCredStore::var(&grant);
                    Box::leak(Box::new([AuthVar::secret(Box::leak(
                        name.into_boxed_str(),
                    ))
                    .optional()]))
                } else {
                    vars
                };
                let prompt = format!("How do you want to sign in to {}?", wire.label);
                def = def.with_auth(Arc::new(
                    move |settings: &ProviderSettings, ctx: &ProviderCtx| {
                        let key =
                            Arc::new(KeyAuth::new(grant.clone(), ctx.creds(), key_vars, required));
                        let Some(decl) = &oauth else {
                            return key as Arc<dyn ProviderAuth>;
                        };
                        // A bad `oauthRedirectPort` falls back to the declared one here; the
                        // sign-in then names the port it could not use.
                        let client =
                            orrery_oauth::OAuthClient::from_settings(settings).unwrap_or_default();
                        let signed = Arc::new(orrery_oauth::OAuthAuth::new(
                            OAUTH,
                            orrery_oauth::OAuthShape::from_decl(decl),
                            client,
                            ctx.creds(),
                            grant.clone(),
                        ));
                        // OAuth alone when it declared no variable a key is read from.
                        if vars.is_empty() {
                            return signed as Arc<dyn ProviderAuth>;
                        }
                        let method = key.methods()[0];
                        Arc::new(
                            EitherAuth::new(prompt.clone())
                                .or(method, key)
                                .or(OAUTH, signed),
                        ) as Arc<dyn ProviderAuth>
                    },
                ));
            }
            def
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn text(stream: u64) -> Value {
        serde_json::json!({ "stream": stream, "event": { "t": "text-delta", "text": "x" } })
    }

    /// A reader that falls behind holds the guest's events back at the bound,
    /// and one that frees room lets the next through.
    #[tokio::test]
    async fn events_wait_for_room_past_the_bound() {
        let (streams, ext): (ProviderStreams, ExtId) =
            (ProviderStreams::new(), "g".parse().unwrap());
        let (open, mut rx) = streams.open(ext.clone(), None, Setup::default());
        for _ in 0..EVENTS_ROOM {
            streams.event(&ext, text(open.stream)).await;
        }
        let full = tokio::time::timeout(
            Duration::from_millis(100),
            streams.event(&ext, text(open.stream)),
        );
        assert!(full.await.is_err(), "an event went past the bound");
        rx.recv().await.expect("one waiting");
        let roomy = tokio::time::timeout(
            Duration::from_secs(5),
            streams.event(&ext, text(open.stream)),
        );
        assert!(roomy.await.is_ok(), "room freed, the event still waited");
    }

    /// The serialised params, framed, are the bytes the old path wrote: the
    /// `ProviderStreamParams` made into a `Value`, in a request envelope.
    /// Every optional field set and unset, and a temperature an `f32` cannot
    /// hold exactly.
    #[test]
    fn stream_params_match_the_wire_type_byte_for_byte() {
        use orrery_proto::{Message, MessageRole, ToolDescriptor};
        let tool = ToolDescriptor {
            name: "read".into(),
            description: "Read a file.".into(),
            input_schema: serde_json::json!({ "type": "object" }),
            atomic: false,
        };
        let mut full = ModelRequest::new(
            "m",
            vec![Message::text(MessageRole::User, "hi \"there\"")].into(),
            512,
        );
        full.system = Some("sys".into());
        full.tools = vec![tool.clone()].into();
        full.temperature = Some(0.7);
        full.stop = vec!["END".into()];
        full.cache_breakpoint = Some(1);
        full.effort = Some("high".into());
        full.one_turn = vec![0];
        full.deferred_tools = vec![tool].into();
        full.clear_results = Some(orrery_provider::ClearResults {
            trigger_tokens: 10,
            keep: 2,
            at_least_tokens: 3,
            exclude: vec!["read".into()],
        });
        full.prefix_edited = true;
        let bare = ModelRequest::new("m", Vec::<Message>::new().into(), 1);
        let settings: ProviderSettings = [("model", "m")].into_iter().collect();
        for req in [full, bare] {
            let old = serde_json::json!(protocol::ProviderStreamParams {
                stream: 7,
                provider: "p".to_owned(),
                settings: settings.clone(),
                request: (&req).into(),
            });
            let id = orrery_jsonrpc::Id::Num(3);
            let was = serde_json::to_vec(&orrery_jsonrpc::Envelope::request(
                id.clone(),
                protocol::PROVIDER_STREAM,
                old,
            ))
            .expect("serialises");
            let params = stream_params(7, "p", &settings, &req, None);
            let now = orrery_jsonrpc::client::request_body(&id, protocol::PROVIDER_STREAM, &params);
            assert_eq!(String::from_utf8(now), String::from_utf8(was));
        }
    }

    /// Once its process is gone, a stream's reader gets what arrived, then ends.
    #[tokio::test]
    async fn ending_an_extension_ends_its_readers() {
        let (streams, ext): (ProviderStreams, ExtId) =
            (ProviderStreams::new(), "g".parse().unwrap());
        let (open, mut rx) = streams.open(ext.clone(), None, Setup::default());
        streams.event(&ext, text(open.stream)).await;
        streams.end(&ext);
        assert!(rx.recv().await.is_some(), "what arrived is still read");
        let ended = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await;
        assert!(matches!(ended, Ok(None)), "the reader waits forever");
    }

    /// Five passes of a conversation, a tool call each: what each request
    /// carries, the one before plus the call and its result.
    fn five_passes() -> Vec<ModelRequest> {
        use orrery_proto::{CallId, ContentBlock, Message, MessageRole, Outcome};
        let mut said = vec![Message::text(MessageRole::User, "find it")];
        let mut requests = Vec::new();
        for pass in 0..5 {
            let mut req = ModelRequest::new("m", said.clone().into(), 64);
            req.system = Some("sys".into());
            req.cache_breakpoint = Some(said.len().saturating_sub(1));
            requests.push(req);
            let call = CallId::new();
            said.push(Message {
                role: MessageRole::Assistant,
                content: vec![ContentBlock::ToolUse {
                    call,
                    name: "read".into(),
                    input: serde_json::json!({ "path": format!("f{pass}") }),
                }],
            });
            said.push(Message {
                role: MessageRole::User,
                content: vec![ContentBlock::ToolResult {
                    call,
                    outcome: Outcome::Ok {
                        surface: None,
                        value: Some(serde_json::json!({ "text": format!("body {pass}") })),
                    },
                }],
            });
        }
        requests
    }

    /// The guest's provider, recording each request its code is handed.
    struct Capture(Arc<parking_lot::Mutex<Vec<ModelRequest>>>);

    impl Provider for Capture {
        fn id(&self) -> &str {
            "capture"
        }
        fn capabilities(&self) -> &Capabilities {
            &ASSUMED
        }
        fn stream(
            &self,
            req: ModelRequest,
            _: CancellationToken,
        ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
            self.0.lock().push(req);
            Box::pin(futures_util::stream::empty())
        }
        fn counter(&self) -> Arc<dyn TokenCounter> {
            Arc::new(HeuristicCounter::default())
        }
        fn auth(&self) -> Arc<dyn ProviderAuth> {
            Arc::new(NotOverTheWire)
        }
        fn models(&self) -> ModelList {
            Box::pin(async { Ok(None) })
        }
    }

    struct CaptureGuest(Arc<parking_lot::Mutex<Vec<ModelRequest>>>);

    #[async_trait]
    impl orrery_ext_api::NativeExtension for CaptureGuest {
        fn manifest(&self) -> &str {
            r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "capture"
version = "0.1.0"

[provides]
providers = ["capture"]
"#
        }
        fn tools(&self) -> Vec<orrery_ext_api::ToolDef> {
            Vec::new()
        }
        fn providers(&self) -> Vec<ProviderDef> {
            let seen = Arc::clone(&self.0);
            vec![ProviderDef::new(
                "capture",
                "Records what it is sent",
                Arc::new(move |_: &ProviderSettings, _: &ProviderCtx| {
                    Ok(Arc::new(Capture(Arc::clone(&seen))) as Arc<dyn Provider>)
                }),
            )]
        }
        async fn call(
            &self,
            tool: &str,
            _: Value,
            _: &orrery_ext_api::CallCtx,
        ) -> Result<orrery_proto::Outcome, orrery_ext_api::HostError> {
            Err(orrery_ext_api::HostError::NoSuchTool {
                ext: ExtId::new("capture").expect("an id"),
                tool: tool.to_owned(),
            })
        }
    }

    /// A provider served by the Rust SDK on the other end of a pipe, as the
    /// host builds it, and what its code was handed.
    async fn served() -> (
        Arc<dyn Provider>,
        Arc<parking_lot::Mutex<Vec<ModelRequest>>>,
    ) {
        let seen = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let ext = ExtId::new("capture").expect("an id");
        let broker = Arc::new(orrery_ext_api::testing::MockBroker::new(Vec::new()));
        let streams = ProviderStreams::new();
        let bridge =
            crate::BrokerBridge::new(ext.clone(), broker).with_provider_streams(streams.clone());
        let (a, b) = tokio::io::duplex(64 * 1024);
        let (ar, aw) = tokio::io::split(a);
        let (br, bw) = tokio::io::split(b);
        let host = orrery_jsonrpc::Peer::spawn(
            ar,
            aw,
            orrery_jsonrpc::Framing::ContentLength,
            Arc::new(bridge),
        );
        tokio::spawn(orrery_ext_sdk::serve_on(
            Arc::new(CaptureGuest(Arc::clone(&seen))),
            br,
            bw,
            None,
        ));
        let loaded = host
            .call(
                protocol::LOAD,
                serde_json::json!({ "config": {} }),
                &CancellationToken::new(),
            )
            .await
            .expect("it loads");
        let loaded: protocol::LoadReply = serde_json::from_value(loaded).expect("a load reply");
        assert!(
            loaded.providers[0].request_delta,
            "the Rust SDK takes requests in parts"
        );
        let defs = provider_defs(&ext, Arc::new(host), streams, &loaded.providers);
        let ctx = ProviderCtx::new(Arc::new(orrery_ext_api::MemoryCredStore::default()));
        let provider = (defs[0].build)(&ProviderSettings::new(), &ctx).expect("it builds");
        (provider, seen)
    }

    async fn stream_in(
        provider: &Arc<dyn Provider>,
        req: ModelRequest,
        chain: Option<orrery_session::Continuation>,
    ) {
        use futures_util::StreamExt as _;
        let run = async {
            let events: Vec<_> = provider
                .stream(req, CancellationToken::new())
                .collect()
                .await;
            assert!(events.iter().all(Result::is_ok), "{events:?}");
        };
        match chain {
            Some(chain) => orrery_session::CONTINUATION.scope(chain, run).await,
            None => run.await,
        }
    }

    /// Sent in parts, each request reaches the provider's code exactly as the
    /// same request sent whole does, field for field; a key the guest never
    /// held is sent whole after its `need_full`, unseen by anyone.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_request_in_parts_reaches_the_provider_as_the_whole_one() {
        let requests = five_passes();
        let (whole, seen_whole) = served().await;
        for req in &requests {
            stream_in(&whole, req.clone(), None).await;
        }
        let (parts, seen_parts) = served().await;
        let mut base = None;
        for req in &requests {
            let chain = orrery_session::Continuation {
                key: "branch.1".into(),
                base,
            };
            stream_in(&parts, req.clone(), Some(chain)).await;
            base = Some(req.messages.len());
        }
        assert_eq!(*seen_whole.lock(), requests, "sent whole");
        assert_eq!(*seen_parts.lock(), requests, "sent in parts");

        // A conversation this guest never held: `need_full`, then whole.
        let last = requests.last().expect("five").clone();
        let chain = orrery_session::Continuation {
            key: "branch.2".into(),
            base: Some(3),
        };
        stream_in(&parts, last.clone(), Some(chain)).await;
        assert_eq!(
            seen_parts.lock().last(),
            Some(&last),
            "sent whole after need_full"
        );
    }

    /// What one `provider/stream` was sent, as bytes, and an answer.
    struct Wire(parking_lot::Mutex<Vec<String>>, bool);

    #[async_trait]
    impl GuestCalls for Wire {
        async fn call(&self, _: &str, _: Value, _: &CancellationToken) -> Result<Value, RpcError> {
            unreachable!("a stream is sent serialised")
        }
        async fn call_serialized(
            &self,
            _: &str,
            params: Vec<u8>,
            _: &CancellationToken,
        ) -> Result<Value, RpcError> {
            let text = String::from_utf8(params).expect("UTF-8");
            let first = self.0.lock().is_empty();
            self.0.lock().push(text);
            if self.1 && first {
                return Err(RpcError::Rpc {
                    code: protocol::NEED_FULL,
                    message: "not held".into(),
                    data: None,
                });
            }
            Ok(serde_json::json!({ "events": 0 }))
        }
    }

    /// A guest that did not declare `request_delta` is sent every request
    /// whole, with no key; one that did is sent the part, then the whole
    /// after a `need_full`.
    #[tokio::test]
    async fn only_a_guest_that_declared_is_sent_parts() {
        use futures_util::StreamExt as _;
        let req = five_passes().pop().expect("five");
        let chain = orrery_session::Continuation {
            key: "k".into(),
            base: Some(7),
        };
        let provider = |delta: bool, need_full: bool| {
            let wire = Arc::new(Wire(parking_lot::Mutex::default(), need_full));
            let p = RpcProvider::new(
                "p",
                ExtId::new("g").expect("an id"),
                ProviderSettings::default(),
                ASSUMED,
                Arc::clone(&wire) as Arc<dyn GuestCalls>,
                ProviderStreams::new(),
            )
            .with_request_delta(delta);
            (p, wire)
        };
        for (delta, need_full) in [(false, false), (true, true)] {
            let (p, wire) = provider(delta, need_full);
            orrery_session::CONTINUATION
                .scope(chain.clone(), async {
                    let _: Vec<_> = p
                        .stream(req.clone(), CancellationToken::new())
                        .collect()
                        .await;
                })
                .await;
            let sent = wire.0.lock().clone();
            if delta {
                assert_eq!(sent.len(), 2, "the part, then the whole");
                assert!(
                    sent[0].contains(r#""conversation":"k","messages_base":7"#),
                    "{}",
                    sent[0]
                );
                let part: protocol::ProviderStreamParams =
                    serde_json::from_str(&sent[0]).expect("params");
                assert_eq!(part.request.messages.len(), req.messages.len() - 7);
                assert!(
                    sent[1].contains(r#""conversation":"k""#) && !sent[1].contains("messages_base")
                );
                let whole: protocol::ProviderStreamParams =
                    serde_json::from_str(&sent[1]).expect("params");
                assert_eq!(whole.request.messages.len(), req.messages.len());
            } else {
                assert_eq!(sent.len(), 1);
                assert!(!sent[0].contains("conversation") && !sent[0].contains("messages_base"));
            }
        }
    }
}
