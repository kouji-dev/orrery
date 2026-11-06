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

/// One open stream: its owner, where its events go, where it signs, and its
/// setup.
type OpenStreams = HashMap<u64, (ExtId, mpsc::UnboundedSender<ModelEvent>, Secrets, Setup)>;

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
    ) -> (Open, mpsc::UnboundedReceiver<ModelEvent>) {
        let stream = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = mpsc::unbounded_channel();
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

    /// `provider/event` from `ext`: one event for the stream it names. An event
    /// for a stream that has ended, or that another extension owns, is dropped.
    pub(crate) fn event(&self, ext: &ExtId, params: Value) {
        let Ok(p) = serde_json::from_value::<protocol::ProviderEventParams>(params) else {
            tracing::debug!(target: "orrery.host.rpc", ext = %ext, "an unusable provider/event");
            return;
        };
        if let Some((owner, tx, _, _)) = self.open.lock().get(&p.stream)
            && owner == ext
        {
            let _ = tx.send(p.event);
        }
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
        }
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

/// Where a stream is: the call still out, then the events it promised.
struct Run {
    call: Option<futures_util::future::BoxFuture<'static, Result<Value, RpcError>>>,
    rx: mpsc::UnboundedReceiver<ModelEvent>,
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
        let params = serde_json::json!(protocol::ProviderStreamParams {
            stream: open.stream,
            provider: self.id.clone(),
            settings: self.settings.clone(),
            request: (&req).into(),
        });
        let (guest, token, id) = (self.guest.clone(), cancel.clone(), self.id.clone());
        let call =
            Box::pin(async move { guest.call(protocol::PROVIDER_STREAM, params, &token).await });
        let run = Run {
            call: Some(call),
            rx,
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
                            call, rx, cancel, ..
                        } = &mut run;
                        let call = call
                            .as_mut()
                            .expect("a stream without its answer has its call");
                        tokio::select! {
                            biased;
                            event = rx.recv() => Next::Event(event),
                            answer = call => Next::Answer(answer),
                            () = cancel.cancelled() => Next::Cancelled,
                        }
                    };
                    match next {
                        // The sender lives in the open entry, so `None` cannot happen here.
                        Next::Event(None) => {}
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
                        .with_context(context.clone()),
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
