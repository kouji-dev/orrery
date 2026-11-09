//! The OpenAI chat-completions wire, shared by four provider extensions.
//!
//! **This crate is not an extension.** It ships no `orrery.toml`, contributes
//! nothing and is never loaded. It is the bytes: the request builder, the SSE
//! parser, the event mapper, the transport and the optional-key auth that
//! `orrery-ext-provider-openai-compat` and `-vllm` speak. `-ollama` and
//! `-gemini` are on their vendors' native APIs and take only the transport, the
//! SSE splitter and the auth from here. Each of those four ships its own manifest, and that is the point —
//! one manifest for four endpoints asked for `https://**` and a Gemini key on
//! behalf of somebody running a model on `localhost:11434`.
//!
//! This is the code that makes "run a local model" possible at all: ollama,
//! vllm, llama.cpp's server, LM Studio and every hosted gateway that speaks the
//! same nine keys are one `base_url` apart from each other.
//!
//! Three rules this crate is built around, the same three the Anthropic
//! provider states:
//!
//! - **It never sleeps and never retries.** A 429 becomes
//!   [`ProviderError::RateLimited`] and the kernel decides what that is worth.
//! - **It never sees a credential.** [`auth::OptionalKeyAuth`] asks a named
//!   grant, and a server that wants no key is
//!   [`AuthState::Anonymous`](orrery_provider::AuthState::Anonymous) rather
//!   than a login prompt nobody can satisfy.
//! - **Dropping the stream aborts the request.** The HTTP side lives behind
//!   [`ChatTransport`], and both implementations stop producing when the token
//!   fires.
//!
//! # Why the transport is a trait
//!
//! No machine running this suite has ollama on it. Every test here replays a
//! committed byte stream through [`RecordedTransport`], so the parser, the
//! mapper, the failure classification and the cancellation path are all covered
//! without a socket. See [`transport`].
//!
//! Implementation plan: `harness/docs/plans/03-provider-layer.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod auth;
pub mod map;
pub mod request;
pub mod sse;
pub mod transport;

use std::sync::Arc;

use futures_core::stream::BoxStream;
use futures_util::StreamExt;
use orrery_provider::{
    Capabilities, HeuristicCounter, ModelEvent, ModelInfo, ModelList, ModelRequest, Provider,
    ProviderAuth, ProviderError, TokenCounter,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::auth::{CredStore, OptionalKeyAuth};
use crate::map::EventMapper;
use crate::sse::SseParser;
use crate::transport::{ChatTransport, HttpEvent, HttpRequest};

/// The grant the generic `openai-compat` endpoint asks the broker for.
///
/// Also the id [`OpenAiCompatProvider`] reports until
/// [`with_id`](OpenAiCompatProvider::with_id) says otherwise.
pub const GRANT: &str = "openai-compat";

/// What a locally-served model is assumed to do until a profile says otherwise.
///
/// Conservative on purpose: a 8k window and no images is what a small model on
/// a laptop actually has, and a context assembler that believed 128k would
/// build a request the server rejects. Override with
/// [`with_capabilities`](OpenAiCompatProvider::with_capabilities).
#[must_use]
pub const fn default_capabilities() -> Capabilities {
    Capabilities {
        tools: true,
        images: false,
        // No compatible server exposes a prompt-cache breakpoint, so
        // `cache_breakpoint` is ignored. The trait documents that as a no-op.
        cache: false,
        max_context: 8_192,
        max_output: 4_096,
    }
}

/// An OpenAI-compatible chat-completions endpoint.
#[derive(Clone)]
pub struct OpenAiCompatProvider {
    id: String,
    base_url: String,
    model_prefix: Option<String>,
    transport: Arc<dyn ChatTransport>,
    auth: Arc<OptionalKeyAuth>,
    capabilities: Capabilities,
    limit: request::OutputLimit,
}

impl std::fmt::Debug for OpenAiCompatProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiCompatProvider")
            .field("id", &self.id)
            .field("base_url", &self.base_url)
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}

impl OpenAiCompatProvider {
    /// A provider over a transport of the caller's choosing.
    ///
    /// `base_url` is the server's root — `http://localhost:11434/v1` for
    /// ollama, `http://localhost:8000/v1` for vllm. A trailing slash is
    /// trimmed; `/chat/completions` is appended.
    #[must_use]
    pub fn new(
        base_url: impl Into<String>,
        transport: Arc<dyn ChatTransport>,
        store: Arc<dyn CredStore>,
    ) -> Self {
        Self {
            id: "openai-compat".to_owned(),
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            model_prefix: None,
            transport,
            auth: Arc::new(OptionalKeyAuth::new(GRANT, store)),
            capabilities: default_capabilities(),
            limit: request::OutputLimit::default(),
        }
    }

    /// A provider over the real HTTP transport.
    #[cfg(feature = "http")]
    #[must_use]
    pub fn over_http(base_url: impl Into<String>, store: Arc<dyn CredStore>) -> Self {
        Self::new(
            base_url,
            Arc::new(transport::ReqwestTransport::new().with_creds(Arc::clone(&store))),
            store,
        )
    }

    /// Replace the login this endpoint reports and signs with.
    ///
    /// The difference between a local server and a hosted one is entirely in
    /// here: [`OptionalKeyAuth::required`](crate::auth::OptionalKeyAuth::required)
    /// makes a missing key `NeedsLogin`, and the plain constructor makes it
    /// `Anonymous`. One endpoint kind, two honest answers.
    #[must_use]
    pub fn with_auth(mut self, auth: Arc<OptionalKeyAuth>) -> Self {
        self.auth = auth;
        self
    }

    /// Report a different provider id — `ollama`, `vllm`, whatever the profile
    /// calls this endpoint. The router selects on it, so one build can serve
    /// two local servers at once.
    #[must_use]
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = id.into();
        self
    }

    /// Declare what this endpoint's model can do.
    #[must_use]
    pub fn with_capabilities(mut self, capabilities: Capabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// Spell the output cap the way this endpoint reads it. Both spellings by
    /// default; a server that refuses both names one.
    #[must_use]
    pub fn with_output_limit(mut self, limit: request::OutputLimit) -> Self {
        self.limit = limit;
        self
    }

    /// How this endpoint is sent the output cap.
    #[must_use]
    pub fn output_limit(&self) -> request::OutputLimit {
        self.limit
    }

    /// Only serve models whose id starts with this.
    ///
    /// A router with two local endpoints has to be able to say which one owns
    /// `qwen2.5-coder`, and the alternative is a round trip to `/v1/models`
    /// that a server behind a cold start will not answer quickly.
    #[must_use]
    pub fn serving(mut self, prefix: impl Into<String>) -> Self {
        self.model_prefix = Some(prefix.into());
        self
    }

    /// Where a completion is posted.
    #[must_use]
    pub fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base_url)
    }

    /// Where the model list is read from: `GET {base_url}/models`.
    ///
    /// The one listing endpoint every server this crate speaks to has —
    /// ollama, vllm, llama.cpp, LM Studio and Gemini's compatible surface all
    /// answer it in the same `{"data": [{"id": …}]}` shape.
    #[must_use]
    pub fn models_endpoint(&self) -> String {
        format!("{}/models", self.base_url)
    }

    /// The request, unsigned: the pump names the grant, when it holds a key,
    /// and the transport signs it.
    fn http_request(&self, body: &serde_json::Value) -> HttpRequest {
        HttpRequest {
            url: self.endpoint(),
            headers: vec![
                ("content-type".to_owned(), "application/json".to_owned()),
                ("accept".to_owned(), "text/event-stream".to_owned()),
            ],
            body: body.to_string().into_bytes(),
            cred: None,
        }
    }
}

impl Provider for OpenAiCompatProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        if let Some(prefix) = &self.model_prefix
            && !req.model.starts_with(prefix.as_str())
        {
            let model = req.model.clone();
            return once_err(ProviderError::NoSuchModel(format!(
                "no model named `{model}`"
            )));
        }
        let body = match request::build_body(&req, &self.capabilities, self.limit) {
            Ok(b) => b,
            Err(e) => return once_err(e),
        };

        let (tx, rx) = mpsc::channel(32);
        // A *child* token, so that dropping the stream cancels the request even
        // when the caller's own token is still live.
        let child = cancel.child_token();
        let guard = child.clone().drop_guard();
        let transport = Arc::clone(&self.transport);
        let mut http = self.http_request(&body);
        let auth = Arc::clone(&self.auth);
        let names: Vec<String> = req.tools.iter().map(|t| t.name.clone()).collect();

        tokio::spawn(async move {
            // Asked inside the task: whether a key is held is a broker call.
            match auth.bearer().await {
                Ok(cred) => http.cred = cred,
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            }
            let mapper = EventMapper::new().with_tool_names(names.iter().map(String::as_str));
            pump(transport, http, child, tx, mapper).await;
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

    fn models(&self) -> ModelList {
        let url = self.models_endpoint();
        let auth = Arc::clone(&self.auth);
        let transport = Arc::clone(&self.transport);
        let prefix = self.model_prefix.clone();
        Box::pin(async move {
            // Signed whenever a key is held: an unsigned list from a hosted
            // endpoint is a 404 from Gemini, not an empty list.
            let req = HttpRequest {
                url,
                headers: vec![("accept".to_owned(), "application/json".to_owned())],
                body: Vec::new(),
                cred: auth.bearer().await?,
            };
            let (status, body) = read_whole(transport.get(req, CancellationToken::new())).await?;
            let text = String::from_utf8_lossy(&body);
            if !(200..300).contains(&status) {
                return Err(classify(status, None, &text));
            }
            let mut models = parse_models(&text)?;
            if let Some(prefix) = prefix {
                models.retain(|m| m.id.starts_with(prefix.as_str()));
            }
            Ok(Some(models))
        })
    }
}

/// Drain a response: its status and every byte of its body.
async fn read_whole(
    mut events: BoxStream<'static, Result<HttpEvent, ProviderError>>,
) -> Result<(u16, Vec<u8>), ProviderError> {
    // A body with no head is a recorded one, which is a 200 by construction.
    let mut status = 200;
    let mut body = Vec::new();
    while let Some(event) = events.next().await {
        match event? {
            HttpEvent::Head { status: code, .. } => status = code,
            HttpEvent::Chunk(bytes) => body.extend_from_slice(&bytes),
        }
    }
    Ok((status, body))
}

/// `{"data": [{"id": "qwen3:4b"}, …]}` into models, sorted by id.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] when the body is not that shape: a server that
/// answered something else is not one this crate knows how to list.
pub fn parse_models(body: &str) -> Result<Vec<ModelInfo>, ProviderError> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| ProviderError::BadRequest(format!("the model list is not JSON: {e}")))?;
    let data = value
        .get("data")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| {
            ProviderError::BadRequest("the model list has no `data` array".to_owned())
        })?;
    let mut models: Vec<ModelInfo> = data
        .iter()
        .filter_map(|m| m.get("id").and_then(serde_json::Value::as_str))
        // Gemini's compatible surface prefixes every id with `models/`, and a
        // chat request wants the id without it.
        .map(|id| ModelInfo::new(id.strip_prefix("models/").unwrap_or(id)))
        .collect();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup();
    Ok(models)
}

/// Dial `base_url` the way this provider was built to.
///
/// Every provider extension over this wire builds through here rather than
/// picking a transport itself, so the choice is written once:
///
/// - in its own process (`ctx` carries the host's broker), through
///   [`BrokerTransport`](transport::BrokerTransport): the host dials and
///   signs, and the provider holds no socket and no secret (decision 0066);
/// - linked into the host, through `ReqwestTransport`, signing from `ctx`'s
///   store — until plan 39 P9 moves the last of them out.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] linked in without the `http` feature, which
/// leaves the crate the parser, the mapper and `RecordedTransport`.
pub fn connect(
    base_url: &str,
    ctx: &orrery_ext_api::def::ProviderCtx,
) -> Result<OpenAiCompatProvider, ProviderError> {
    Ok(OpenAiCompatProvider::new(
        base_url,
        transport_for(ctx)?,
        ctx.creds(),
    ))
}

/// The transport a provider built with `ctx` dials through: the broker when
/// it has one, else the network directly.
///
/// # Errors
///
/// As [`connect`].
pub fn transport_for(
    ctx: &orrery_ext_api::def::ProviderCtx,
) -> Result<Arc<dyn ChatTransport>, ProviderError> {
    if let Some(broker) = ctx.broker() {
        return Ok(Arc::new(transport::BrokerTransport::new(broker)));
    }
    #[cfg(feature = "http")]
    {
        Ok(Arc::new(
            transport::ReqwestTransport::new().with_creds(ctx.creds()),
        ))
    }
    #[cfg(not(feature = "http"))]
    {
        Err(ProviderError::BadRequest(
            "this build of `orrery-openai-wire` has no transport: it was compiled \
             without the `http` feature and given no broker"
                .to_owned(),
        ))
    }
}

fn once_err(e: ProviderError) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
    Box::pin(futures_util::stream::once(async move { Err(e) }))
}

/// Reads one response to completion, cancellation or failure.
async fn pump(
    transport: Arc<dyn ChatTransport>,
    req: HttpRequest,
    cancel: CancellationToken,
    tx: mpsc::Sender<Result<ModelEvent, ProviderError>>,
    mut mapper: EventMapper,
) {
    let mut events = transport.send(req, cancel.clone());
    let mut parser = SseParser::new();
    // `None` until the head arrives. A transport that yields a body chunk
    // without one is a recorded stream, which is a 200 by construction.
    let mut status: Option<u16> = None;
    let mut error_body: Vec<u8> = Vec::new();
    let mut retry_after: Option<String> = None;

    loop {
        let next = tokio::select! {
            e = events.next() => e,
            () = cancel.cancelled() => return,
        };
        let Some(next) = next else { break };
        let event = match next {
            Ok(e) => e,
            Err(e) => {
                let _ = tx.send(Err(e)).await;
                return;
            }
        };
        match event {
            HttpEvent::Head {
                status: code,
                headers,
            } => {
                status = Some(code);
                retry_after = headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("retry-after"))
                    .map(|(_, v)| v.clone());
            }
            HttpEvent::Chunk(bytes) => {
                // A failing response is not SSE: it is one JSON object, and it
                // has to be read whole before it can be classified.
                if status.is_some_and(|s| !(200..300).contains(&s)) {
                    // Enough to classify it; an endless error page is not kept.
                    let room = (1usize << 20).saturating_sub(error_body.len());
                    error_body.extend_from_slice(&bytes[..bytes.len().min(room)]);
                    continue;
                }
                let frames = match parser.push(&bytes) {
                    Ok(f) => f,
                    Err(e) => {
                        let _ = tx.send(Err(e)).await;
                        return;
                    }
                };
                if !emit(&mut mapper, frames, &tx).await {
                    return;
                }
            }
        }
    }

    if let Some(code) = status.filter(|s| !(200..300).contains(s)) {
        let text = String::from_utf8_lossy(&error_body).into_owned();
        let _ = tx
            .send(Err(classify(code, retry_after.as_deref(), &text)))
            .await;
        return;
    }

    // A stream that ended without a blank line after its last frame still has
    // that frame; losing it would turn "the turn ended" into "the turn hung".
    let tail = parser.finish();
    if !emit(&mut mapper, tail, &tx).await {
        return;
    }
    // And a server that closed without `[DONE]` still left tool calls open.
    for ev in mapper.close() {
        if tx.send(Ok(ev)).await.is_err() {
            return;
        }
    }
}

/// Maps and forwards frames. Returns false when the pump should stop.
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

/// An HTTP status onto the classification the kernel acts on.
///
/// The codes are stable across providers on purpose: an `anthropic` 429 and an
/// `openai-compat` 429 both read `rate_limited`, so a dashboard needs no
/// per-vendor table.
#[must_use]
pub fn classify(status: u16, retry_after: Option<&str>, body: &str) -> ProviderError {
    let message = message_of(body).unwrap_or_else(|| body.trim().to_owned());
    match status {
        401 | 403 => ProviderError::Auth(message),
        404 => ProviderError::NoSuchModel(message),
        408 => ProviderError::Timeout { elapsed_ms: 0 },
        429 => ProviderError::RateLimited {
            // `Retry-After` is seconds on this wire. A malformed one is not a
            // reason to fail the turn — the kernel has its own backoff.
            retry_after_ms: retry_after
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(|s| s.saturating_mul(1_000)),
        },
        // A context overflow is a 400 on this wire, with the numbers only in
        // prose. Reporting it as `BadRequest` would make the kernel fail the
        // turn instead of compacting, so the shape of the message is what
        // separates the two.
        400 if is_context_overflow(&message) => ProviderError::ContextTooLong { tokens: 0, max: 0 },
        // Gemini's compatible surface says a bad key with a 400, not a 401.
        400 if is_bad_key(&message) => ProviderError::Auth(message),
        400..=499 => ProviderError::BadRequest(message),
        500..=599 => ProviderError::ServerError { status },
        other => ProviderError::BadRequest(format!("unexpected status {other}: {message}")),
    }
}

/// Whether a 400 is really "your key is wrong", said in prose.
fn is_bad_key(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    m.contains("api key") && (m.contains("valid") || m.contains("invalid"))
}

/// An error object inside a chunk, classified the same way a status is.
#[must_use]
pub fn classify_wire_error(kind: &str, code: &str, message: &str) -> ProviderError {
    let text = if message.is_empty() {
        format!("{kind} {code}").trim().to_owned()
    } else {
        message.to_owned()
    };
    match (kind, code) {
        (_, "rate_limit_exceeded") | ("rate_limit_error", _) => ProviderError::RateLimited {
            retry_after_ms: None,
        },
        (_, "context_length_exceeded") => ProviderError::ContextTooLong { tokens: 0, max: 0 },
        ("invalid_request_error", _) if is_context_overflow(&text) => {
            ProviderError::ContextTooLong { tokens: 0, max: 0 }
        }
        ("authentication_error" | "permission_error", _) => ProviderError::Auth(text),
        ("server_error" | "api_error" | "internal_server_error", _) => {
            ProviderError::ServerError { status: 500 }
        }
        ("model_not_found" | "not_found_error", _) => ProviderError::NoSuchModel(text),
        _ => ProviderError::BadRequest(text),
    }
}

/// Whether a 400 is really "your context is too long".
///
/// Matched on words rather than a code because no two compatible servers agree
/// on the code, and the kernel's answer — compact and retry — is worth more
/// than the elegance of a table.
fn is_context_overflow(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    (m.contains("context") && (m.contains("length") || m.contains("window") || m.contains("size")))
        || m.contains("too many tokens")
        || m.contains("maximum context")
}

/// `{"error": {"message": "…"}}`, or `{"error": "…"}`, or neither.
fn message_of(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let error = v.get("error")?;
    error
        .get("message")
        .and_then(serde_json::Value::as_str)
        .or_else(|| error.as_str())
        .map(ToOwned::to_owned)
}

/// A `reqwest` failure onto the classification.
#[cfg(feature = "http")]
#[must_use]
pub fn from_reqwest(e: &reqwest::Error) -> ProviderError {
    if e.is_timeout() {
        return ProviderError::Timeout { elapsed_ms: 0 };
    }
    ProviderError::Connection(e.to_string())
}
