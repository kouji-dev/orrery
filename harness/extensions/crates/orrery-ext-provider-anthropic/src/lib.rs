//! The Anthropic Messages provider: request builder, SSE parser, tool-use blocks, cache_control and usage.
//!
//! Hand-written, as §4.5 argues: `reqwest` with the workspace's rustls setup, a
//! `POST /v1/messages` body built out of `serde_json`, and a fifty-line SSE
//! splitter. No vendored SDK — the whole client is smaller than the translation
//! layer one would need.
//!
//! Three rules this crate is built around:
//!
//! - **It never sleeps and never retries.** A 429 becomes
//!   [`ProviderError::RateLimited`] and the kernel decides what that is worth.
//! - **It never sees a credential it was not issued.** [`auth::Signer`] asks
//!   a named grant: an API key, an auth token, or the OAuth record.
//! - **Dropping the stream aborts the request.** The HTTP response lives in a
//!   task that a cancellation token owns, so cancelling stops the meter rather
//!   than stopping the rendering.
//!
//! Implementation plan: `harness/docs/plans/03-provider-layer.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod auth;
pub mod bundle;
pub mod endpoint;
pub mod map;
pub mod oauth;
pub mod prices;
pub mod reasoning;
pub mod request;
pub mod sse;
pub mod windows;

use std::sync::Arc;

use futures_core::stream::BoxStream;
use futures_util::StreamExt;
use orrery_provider::{
    Capabilities, HeuristicCounter, ModelEvent, ModelInfo, ModelList, ModelRequest, Provider,
    ProviderAuth, ProviderError, TokenCounter,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use orrery_ext_api::def::ProviderSettings;
use orrery_ext_api::{BrokerError, BrokerFacade, ByteStream, CredUse, NetRequest};

use crate::auth::{CredStore, Credential, Pinned, Signer};
use crate::endpoint::Extra;
use crate::map::EventMapper;
use crate::reasoning::ReasoningMemory;
use crate::request::Options;
use crate::sse::SseParser;

/// The API version header this client speaks.
const API_VERSION: &str = "2023-06-01";

/// What this provider does, as the host must know it without building one.
pub const CAPABILITIES: Capabilities = Capabilities {
    tools: true,
    images: true,
    cache: true,
    max_context: 200_000,
    max_output: 64_000,
};
/// The grant this provider asks the broker for.
pub const GRANT: &str = "anthropic";

/// The manifest this extension ships, parsed by the same parser a third
/// party's is.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// Where the API lives.
pub const BASE_URL: &str = "https://api.anthropic.com";

/// Anthropic's Messages API.
#[derive(Clone)]
pub struct AnthropicProvider {
    client: reqwest::Client,
    base_url: String,
    signer: Arc<Signer>,
    /// In its own process, the host's broker dials and signs every request
    /// (decision 0066 (b)); `None` when linked in, where `client` dials.
    broker: Option<Arc<dyn BrokerFacade>>,
    auth: Arc<dyn ProviderAuth>,
    options: Options,
    /// The `headers` and `query` every request carries (decision 0109).
    extra: Arc<Extra>,
    memory: Arc<ReasoningMemory>,
    capabilities: Capabilities,
}

impl std::fmt::Debug for AnthropicProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnthropicProvider")
            .field("base_url", &self.base_url)
            .field("options", &self.options)
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}

impl AnthropicProvider {
    /// A provider that signs from `store` under the `anthropic` grant, with
    /// no settings.
    #[must_use]
    pub fn new(store: Arc<dyn CredStore>) -> Self {
        let oauth = Arc::new(orrery_oauth::OAuthAuth::new(
            oauth::METHOD,
            oauth::shape(),
            orrery_oauth::OAuthClient::default(),
            Arc::clone(&store),
            GRANT,
        ));
        Self::assemble(store, oauth, None, Options::default())
    }

    /// A provider configured by its `[providers.<name>]` table: `base_url`,
    /// `auth`, `headers`, `query`, `compat`, `options`, and the older
    /// `thinking`, `effort`, `cache_ttl`, `oauth_client_id`.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] for a setting outside its accepted
    /// values, naming the key and the values it takes.
    pub fn from_settings(
        store: Arc<dyn CredStore>,
        settings: &ProviderSettings,
    ) -> Result<Self, ProviderError> {
        install_crypto_provider();
        let options = Options::from_settings(settings)?;
        let extra = Extra::from_settings(settings)?;
        let pinned = Pinned::from_settings(settings)?;
        let oauth = Arc::new(oauth::auth(GRANT, Arc::clone(&store), settings)?);
        Ok(Self::assemble(store, oauth, pinned, options)
            .with_base_url(settings.base_url().unwrap_or(BASE_URL))
            .with_extra(extra))
    }

    /// The same, with the OAuth half supplied: what a test points at a
    /// loopback token endpoint.
    #[must_use]
    pub fn assemble(
        store: Arc<dyn CredStore>,
        oauth: Arc<orrery_oauth::OAuthAuth>,
        pinned: Option<Pinned>,
        options: Options,
    ) -> Self {
        install_crypto_provider();
        Self {
            client: reqwest::Client::new(),
            base_url: BASE_URL.to_owned(),
            signer: Arc::new(Signer::new(
                GRANT,
                Arc::clone(&store),
                Arc::clone(&oauth),
                pinned,
            )),
            broker: None,
            auth: Arc::new(auth::sign_in(GRANT, &store, oauth)),
            options,
            extra: Arc::new(Extra::default()),
            memory: Arc::new(ReasoningMemory::new()),
            capabilities: CAPABILITIES,
        }
    }

    /// Keep signed reasoning in `memory`, shared with the next stream's provider.
    #[must_use]
    pub fn with_memory(mut self, memory: Arc<ReasoningMemory>) -> Self {
        self.memory = memory;
        self
    }

    /// Point at another origin — a loopback server in a test, or a gateway.
    #[must_use]
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_owned();
        self
    }

    /// Add these headers and query pairs to every request, messages and model
    /// list alike (decision 0109).
    #[must_use]
    pub fn with_extra(mut self, extra: Extra) -> Self {
        self.extra = Arc::new(extra);
        self
    }

    /// Send every request through the host's broker, which dials and signs
    /// it: what a provider in its own process does. `None` keeps `reqwest`.
    #[must_use]
    pub fn with_broker(mut self, broker: Option<Arc<dyn BrokerFacade>>) -> Self {
        self.broker = broker;
        self
    }

    /// Override the declared capabilities, for a model that differs from the
    /// family default.
    #[must_use]
    pub fn with_capabilities(mut self, capabilities: Capabilities) -> Self {
        self.capabilities = capabilities;
        self
    }
}

/// The workspace pins rustls with `ring` and no provider from reqwest, so
/// somebody has to install one. Doing it here, once, keeps the desktop app and the
/// harness on a single crypto stack — and `install_default` failing means
/// another crate already did it, which is the outcome we wanted anyway.
pub(crate) fn install_crypto_provider() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

impl Provider for AnthropicProvider {
    fn id(&self) -> &str {
        "anthropic"
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn context_ops(&self, model: &str) -> orrery_provider::ContextOps {
        if self.base_url != BASE_URL {
            // A gateway may not take these fields.
            return orrery_provider::ContextOps::default();
        }
        request::context_ops(model)
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let options = self.options.with_effort(req.effort.as_deref());
        let context_betas = request::context_betas(&req, &options);
        let body = match request::build_body_with(
            &req,
            &self.capabilities,
            &options,
            Some(&self.memory),
        ) {
            Ok(b) => b,
            Err(e) => return Box::pin(futures_util::stream::once(async move { Err(e) })),
        };
        let (tx, rx) = mpsc::channel(32);
        // A *child* token, so that dropping the stream cancels the request even
        // when the caller's own token is still live. The guard below is what
        // turns "the consumer went away" into "the socket closed".
        let child = cancel.child_token();
        let guard = child.clone().drop_guard();
        let client = self.client.clone();
        let url = self
            .extra
            .append_query(&format!("{}/v1/messages", self.base_url));
        let extra = Arc::clone(&self.extra);
        let has_tools = body.get("tools").is_some();
        let mapper = EventMapper::with_memory(Arc::clone(&self.memory)).with_tool_names(
            req.tools
                .iter()
                .chain(req.deferred_tools.iter())
                .map(|t| t.name.as_str()),
        );

        // The credential is fetched **inside** the task, not before it:
        // reading one is a broker call (and may renew an OAuth token), so it
        // is async, and doing it here would make `stream` async.
        let signer = Arc::clone(&self.signer);
        if let Some(broker) = self.broker.clone() {
            tokio::spawn(async move {
                let cred = signer.cred_use().await;
                let mut betas = request::betas(&options, has_tools, is_oauth(&cred));
                betas.extend(&context_betas);
                let req = NetRequest {
                    method: "POST".to_owned(),
                    url,
                    headers: brokered_headers(&betas, "text/event-stream", true, extra.headers()),
                    body: Some(body.to_string().into_bytes()),
                };
                pump_brokered(broker, req, cred, mapper, child, tx).await;
            });
            return Box::pin(futures_util::stream::unfold(
                (rx, guard),
                |(mut rx, guard)| async move { rx.recv().await.map(|item| (item, (rx, guard))) },
            ));
        }
        // shortcut: linked in, the provider dials with its own reqwest and reads
        // its credential; goes with the in-process providers in plan 39 P9.
        tokio::spawn(async move {
            let credential = match signer.credential().await {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            };
            let mut betas = request::betas(&options, has_tools, credential.is_oauth());
            betas.extend(&context_betas);
            let signed = Signed {
                credential,
                betas: betas.join(","),
                headers: extra.headers().to_vec(),
            };
            pump(client, url, signed, body, mapper, child, tx).await;
        });

        Box::pin(futures_util::stream::unfold(
            (rx, guard),
            |(mut rx, guard)| async move { rx.recv().await.map(|item| (item, (rx, guard))) },
        ))
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        Arc::new(HeuristicCounter::new())
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        Arc::clone(&self.auth) as Arc<dyn ProviderAuth>
    }

    /// `GET /v1/models`, the first page — which is every model the API
    /// currently serves; it pages at a size no model list has reached.
    fn models(&self) -> ModelList {
        let client = self.client.clone();
        let url = self
            .extra
            .append_query(&format!("{}/v1/models?limit=1000", self.base_url));
        let signer = Arc::clone(&self.signer);
        let options = self.options.clone();
        let extra = Arc::clone(&self.extra);
        if let Some(broker) = self.broker.clone() {
            return Box::pin(async move {
                let cred = signer.cred_use().await;
                let betas = request::betas(&options, false, is_oauth(&cred));
                let req = NetRequest {
                    method: "GET".to_owned(),
                    url,
                    headers: brokered_headers(&betas, "application/json", false, extra.headers()),
                    body: None,
                };
                let answer = broker
                    .fetch_stream(req, Some(cred))
                    .await
                    .map_err(from_broker)?;
                let text = collect(answer.body).await?;
                if !(200..300).contains(&answer.status) {
                    return Err(classify(answer.status, None, &text));
                }
                parse_models(&text).map(Some)
            });
        }
        Box::pin(async move {
            let credential = signer.credential().await?;
            let signed = Signed {
                betas: request::betas(&options, false, credential.is_oauth()).join(","),
                headers: extra.headers().to_vec(),
                credential,
            };
            let response = signed
                .apply(client.get(&url))
                .header("accept", "application/json")
                .send()
                .await
                .map_err(|e| from_reqwest(&e))?;
            let status = response.status().as_u16();
            let text = response.text().await.map_err(|e| from_reqwest(&e))?;
            if !(200..300).contains(&status) {
                return Err(classify(status, None, &text));
            }
            parse_models(&text).map(Some)
        })
    }
}

/// `{"data": [{"id": …, "display_name": …, "max_input_tokens": …, "max_tokens": …}]}` into
/// models, in the order the API gave them — newest first, which is the order a
/// picker wants. `max_input_tokens` is the model's live window (decision 0070),
/// never above the window [`windows`] lists for it: that sheet is the window
/// as this provider asks for it, with no long-context beta, so a model that
/// reaches 1M only behind one (Sonnet 4 / 4.5) stays at its 200K.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] when the body is not that shape.
pub fn parse_models(body: &str) -> Result<Vec<ModelInfo>, ProviderError> {
    let sheet = windows::sheet();
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| ProviderError::BadRequest(format!("the model list is not JSON: {e}")))?;
    let data = value
        .get("data")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| {
            ProviderError::BadRequest("the model list has no `data` array".to_owned())
        })?;
    Ok(data
        .iter()
        .filter_map(|m| {
            let id = m.get("id").and_then(serde_json::Value::as_str)?;
            Some(ModelInfo {
                id: id.to_owned(),
                label: m
                    .get("display_name")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
                context_window: m
                    .get("max_input_tokens")
                    .and_then(serde_json::Value::as_u64)
                    .filter(|t| *t > 0)
                    .map(|t| sheet.window(id).map_or(t, |listed| t.min(listed))),
                max_output: m
                    .get("max_tokens")
                    .and_then(serde_json::Value::as_u64)
                    .filter(|t| *t > 0),
            })
        })
        .collect())
}

/// A credential and the betas that go with it: every header that says who is
/// asking and what they may use. Nothing else identifies the client — no
/// borrowed user-agent, no injected system prompt.
struct Signed {
    credential: Credential,
    betas: String,
    headers: Vec<(String, String)>,
}

impl Signed {
    fn apply(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let (name, value) = self.credential.header();
        let mut request = request
            .header(name, value)
            .header("anthropic-version", API_VERSION);
        if !self.betas.is_empty() {
            request = request.header("anthropic-beta", &self.betas);
        }
        for (name, value) in &self.headers {
            request = request.header(name.as_str(), value.as_str());
        }
        request
    }
}

/// Runs one request to completion, cancellation or failure.
///
/// Every await is inside a `select!` against the token. That is the whole
/// cancellation story: on cancel this function returns, the `Response` it owns
/// is dropped, and `reqwest` closes the connection.
async fn pump(
    client: reqwest::Client,
    url: String,
    signed: Signed,
    body: serde_json::Value,
    mapper: EventMapper,
    cancel: CancellationToken,
    tx: mpsc::Sender<Result<ModelEvent, ProviderError>>,
) {
    let send = signed
        .apply(client.post(&url))
        .header("content-type", "application/json")
        .header("accept", "text/event-stream")
        .body(body.to_string())
        .send();

    let response = tokio::select! {
        r = send => r,
        () = cancel.cancelled() => return,
    };
    let response = match response {
        Ok(r) => r,
        Err(e) => {
            let _ = tx.send(Err(from_reqwest(&e))).await;
            return;
        }
    };

    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        let text = tokio::select! {
            t = response.text() => t.unwrap_or_default(),
            () = cancel.cancelled() => return,
        };
        let _ = tx
            .send(Err(classify(status, retry_after.as_deref(), &text)))
            .await;
        return;
    }

    let chunks = response
        .bytes_stream()
        .map(|c| c.map_err(|e| from_reqwest(&e)));
    drain(chunks, mapper, &cancel, &tx).await;
}

/// [`pump`], with the host's broker making the request and putting the
/// credential in: the provider holds neither a socket nor a secret.
async fn pump_brokered(
    broker: Arc<dyn BrokerFacade>,
    req: NetRequest,
    cred: CredUse,
    mapper: EventMapper,
    cancel: CancellationToken,
    tx: mpsc::Sender<Result<ModelEvent, ProviderError>>,
) {
    let answer = tokio::select! {
        a = broker.fetch_stream(req, Some(cred)) => a,
        () = cancel.cancelled() => return,
    };
    let answer = match answer {
        Ok(a) => a,
        Err(e) => {
            let _ = tx.send(Err(from_broker(e))).await;
            return;
        }
    };
    if !(200..300).contains(&answer.status) {
        let retry_after = answer
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("retry-after"))
            .map(|(_, v)| v.clone());
        let text = tokio::select! {
            t = collect(answer.body) => t.unwrap_or_default(),
            () = cancel.cancelled() => return,
        };
        let _ = tx
            .send(Err(classify(answer.status, retry_after.as_deref(), &text)))
            .await;
        return;
    }
    drain(
        answer.body.map(|c| c.map_err(from_broker)),
        mapper,
        &cancel,
        &tx,
    )
    .await;
}

/// Parses a body's chunks as SSE and forwards the mapped events, until it
/// ends, fails, or is cancelled.
async fn drain<B: AsRef<[u8]>>(
    chunks: impl futures_core::Stream<Item = Result<B, ProviderError>>,
    mut mapper: EventMapper,
    cancel: &CancellationToken,
    tx: &mpsc::Sender<Result<ModelEvent, ProviderError>>,
) {
    let mut parser = SseParser::new();
    let mut chunks = std::pin::pin!(chunks);

    loop {
        let chunk = tokio::select! {
            c = chunks.next() => c,
            () = cancel.cancelled() => return,
        };
        let Some(chunk) = chunk else { break };
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(Err(e)).await;
                return;
            }
        };
        let frames = match parser.push(chunk.as_ref()) {
            Ok(f) => f,
            Err(e) => {
                let _ = tx.send(Err(e)).await;
                return;
            }
        };
        if !emit(&mut mapper, frames, tx).await {
            return;
        }
    }

    // A stream that ended without a blank line after its last frame still has
    // that frame; losing it would turn "the turn ended" into "the turn hung".
    let tail = parser.finish();
    let _ = emit(&mut mapper, tail, tx).await;
}

/// The headers a brokered request carries. Never a credential: the host adds
/// that from the [`CredUse`].
fn brokered_headers(
    betas: &[&str],
    accept: &str,
    json_body: bool,
    extra: &[(String, String)],
) -> Vec<(String, String)> {
    let mut headers = vec![
        ("anthropic-version".to_owned(), API_VERSION.to_owned()),
        ("accept".to_owned(), accept.to_owned()),
    ];
    if json_body {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
    }
    if !betas.is_empty() {
        headers.push(("anthropic-beta".to_owned(), betas.join(",")));
    }
    headers.extend(extra.iter().cloned());
    headers
}

/// Whether a request signed this way needs the OAuth beta.
fn is_oauth(cred: &CredUse) -> bool {
    matches!(cred, CredUse::OAuth { .. })
}

/// A whole body, as text.
async fn collect(mut body: ByteStream) -> Result<String, ProviderError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = body.next().await {
        bytes.extend_from_slice(&chunk.map_err(from_broker)?);
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// A broker refusal or failure, classified.
fn from_broker(e: BrokerError) -> ProviderError {
    match e {
        BrokerError::Denied { .. } => ProviderError::Auth(e.to_string()),
        // The host's own "nothing stored under `x`" and "sign in again" are
        // not worth a retry; anything else it reports is the transport.
        BrokerError::Io { ref message } if message.contains("sign in") => {
            ProviderError::Auth(message.clone())
        }
        other => ProviderError::Connection(other.to_string()),
    }
}

/// Maps and forwards frames. Returns false when the pump should stop — the
/// consumer went away, or a frame was an error, which ends the stream the way a
/// real failure does.
async fn emit(
    mapper: &mut EventMapper,
    frames: Vec<sse::SseEvent>,
    tx: &mpsc::Sender<Result<ModelEvent, ProviderError>>,
) -> bool {
    for frame in frames {
        match mapper.frame(&frame) {
            Ok(events) => {
                for ev in events {
                    if tx.send(Ok(ev)).await.is_err() {
                        return false;
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(Err(e)).await;
                return false;
            }
        }
    }
    true
}

/// A transport failure, classified.
fn from_reqwest(e: &reqwest::Error) -> ProviderError {
    if e.is_timeout() {
        ProviderError::Timeout { elapsed_ms: 0 }
    } else {
        // Connect, TLS, reset, truncated body: all of them are "try again",
        // and none of them says the request was wrong.
        ProviderError::Connection(e.to_string())
    }
}

/// An HTTP status and body onto the classification the kernel acts on.
///
/// `retry_after` is the raw header. The spec allows a date there as well as a
/// number of seconds; a date we cannot parse is not a reason to stop treating a
/// 429 as a 429.
#[must_use]
pub fn classify(status: u16, retry_after: Option<&str>, body: &str) -> ProviderError {
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let field = |k: &str| -> String {
        parsed
            .as_ref()
            .and_then(|v| v["error"][k].as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let kind = field("type");
    let message = field("message");
    let detail = if message.is_empty() {
        format!("HTTP {status}")
    } else {
        message.clone()
    };

    match status {
        429 => ProviderError::RateLimited {
            retry_after_ms: retry_after
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(|s| s.saturating_mul(1_000)),
        },
        401 | 403 => ProviderError::Auth(detail),
        404 => ProviderError::NoSuchModel(detail),
        413 => too_long(&message).unwrap_or(ProviderError::ContextTooLong { tokens: 0, max: 0 }),
        400 | 422 => too_long(&message).unwrap_or(ProviderError::BadRequest(detail)),
        500..=599 => ProviderError::ServerError { status },
        _ if !kind.is_empty() => classify_wire_error(&kind, &message),
        _ => ProviderError::BadRequest(detail),
    }
}

/// An in-stream `error` event's Anthropic error type onto the classification.
///
/// The same vocabulary as an HTTP error body, because it *is* the same
/// vocabulary — Anthropic reports a mid-stream failure with the shape it would
/// have used for a rejected request.
#[must_use]
pub fn classify_wire_error(kind: &str, message: &str) -> ProviderError {
    let detail = if message.is_empty() {
        kind.to_owned()
    } else {
        message.to_owned()
    };
    match kind {
        // 529. Retryable, and the single most common reason a long session
        // stalls.
        "overloaded_error" => ProviderError::ServerError { status: 529 },
        "api_error" => ProviderError::ServerError { status: 500 },
        "rate_limit_error" => ProviderError::RateLimited {
            retry_after_ms: None,
        },
        "authentication_error" | "permission_error" => ProviderError::Auth(detail),
        "not_found_error" => ProviderError::NoSuchModel(detail),
        "request_too_large" => {
            too_long(message).unwrap_or(ProviderError::ContextTooLong { tokens: 0, max: 0 })
        }
        "invalid_request_error" => too_long(message).unwrap_or(ProviderError::BadRequest(detail)),
        _ => ProviderError::BadRequest(detail),
    }
}

/// Anthropic says "prompt is too long: 312000 tokens > 200000 maximum". Pulling
/// the two numbers out is worth the parsing: the kernel compacts to a target,
/// and a target it had to guess is a target it gets wrong.
fn too_long(message: &str) -> Option<ProviderError> {
    let lower = message.to_ascii_lowercase();
    if !(lower.contains("too long") || lower.contains("too large") || lower.contains("max_tokens"))
    {
        return None;
    }
    // "max_tokens: 64000 > 8192, which is the maximum allowed number of output
    // tokens": the output ceiling asked for is over the model's, which
    // compacting the context does not fix.
    if lower.contains("output tokens") {
        return None;
    }
    let numbers: Vec<u64> = message
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    Some(match numbers.as_slice() {
        [tokens, max, ..] => ProviderError::ContextTooLong {
            tokens: *tokens,
            max: *max,
        },
        _ => ProviderError::ContextTooLong { tokens: 0, max: 0 },
    })
}
