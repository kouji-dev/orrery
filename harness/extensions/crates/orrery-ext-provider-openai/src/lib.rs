//! OpenAI, on its native Responses API: one host, one key.
//!
//! # Why this is its own crate
//!
//! Decision 0003: one extension per vendor, on the vendor's own wire.
//! `openai-compat` speaks chat completions for any server that does, and that
//! is all it should be. OpenAI's Responses API has what chat completions does
//! not: reasoning summaries, encrypted reasoning that survives `store: false`,
//! and cached and reasoning token counts on every response.
//!
//! # What it borrows
//!
//! The transport seam ([`ChatTransport`], [`RecordedTransport`](transport::RecordedTransport)),
//! the SSE splitter and the status classification come from
//! `orrery-openai-wire`, which ships no manifest and is never loaded. The
//! request body ([`request`]) and the event mapper ([`map`]) are this crate's.
//!
//! # The three rules
//!
//! - **It never sleeps and never retries.** A 429 becomes
//!   [`ProviderError::RateLimited`] and the kernel decides.
//! - **It never holds a credential.** [`auth::KeyAuth`] asks the `openai`
//!   grant.
//! - **Dropping the stream aborts the request.**
//!
//! Implementation plan: `harness/docs/plans/23-provider-setup.md`, step 2b.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod auth;
pub mod map;
pub mod prices;
pub mod replay;
pub mod request;
pub mod windows;

use std::sync::Arc;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use futures_util::StreamExt;
use orrery_ext_api::def::{
    BuildAuth, Endpoint, ProviderCtx, ProviderDef, ProviderSettings, SettingSpec,
};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_openai_wire::auth::CredStore;
use orrery_openai_wire::sse::{SseEvent, SseParser};
use orrery_provider::{
    Capabilities, HeuristicCounter, ModelEvent, ModelInfo, ModelList, ModelRequest, Provider,
    ProviderAuth, ProviderError, TokenCounter,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub use orrery_openai_wire::transport;

use crate::auth::KeyAuth;
use crate::map::EventMapper;
use crate::replay::Replay;
use crate::request::Effort;
use crate::transport::{ChatTransport, HttpEvent, HttpRequest};

/// The manifest this extension ships.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The one provider id this extension contributes.
pub const ID: &str = "openai";

/// The grant the key lives under, and the one word in `[requires] creds`.
pub const GRANT: &str = "openai";

/// Where the API lives — the one host `[requires] net` grants.
pub const BASE_URL: &str = "https://api.openai.com";

/// Where a person gets a key.
pub const KEY_HELP: &str = "https://platform.openai.com/api-keys";

/// The settings key for reasoning effort.
pub const EFFORT: &str = "effort";

/// What an OpenAI model is assumed to do: the current GPT-5 family's window.
/// A smaller model overflows into [`ProviderError::ContextTooLong`], which the
/// kernel answers by compacting.
#[must_use]
pub const fn default_capabilities() -> Capabilities {
    Capabilities {
        tools: true,
        images: true,
        // OpenAI caches prefixes by itself; there is no breakpoint to mark.
        cache: false,
        max_context: 400_000,
        max_output: 128_000,
    }
}

/// OpenAI over the Responses API.
#[derive(Clone)]
pub struct OpenAiProvider {
    base_url: String,
    transport: Arc<dyn ChatTransport>,
    auth: Arc<KeyAuth>,
    capabilities: Capabilities,
    effort: Option<Effort>,
    replay: Arc<Replay>,
}

impl std::fmt::Debug for OpenAiProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiProvider")
            .field("base_url", &self.base_url)
            .field("effort", &self.effort)
            .finish_non_exhaustive()
    }
}

impl OpenAiProvider {
    /// A provider over a transport of the caller's choosing.
    ///
    /// `base_url` is the origin — `https://api.openai.com`, or a proxy's. A
    /// trailing `/` or `/v1` is trimmed; `/v1/responses` is appended.
    #[must_use]
    pub fn new(
        base_url: impl Into<String>,
        transport: Arc<dyn ChatTransport>,
        store: Arc<dyn CredStore>,
    ) -> Self {
        let base = base_url.into();
        let base = base.trim_end_matches('/');
        let base = base.strip_suffix("/v1").unwrap_or(base);
        Self {
            base_url: base.to_owned(),
            transport,
            auth: Arc::new(KeyAuth::new(GRANT, store)),
            capabilities: default_capabilities(),
            effort: None,
            replay: Arc::new(Replay::new()),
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

    /// Replace the login, e.g. with one under another grant.
    #[must_use]
    pub fn with_auth(mut self, auth: Arc<KeyAuth>) -> Self {
        self.auth = auth;
        self
    }

    /// Ask for this reasoning effort.
    #[must_use]
    pub fn with_effort(mut self, effort: Option<Effort>) -> Self {
        self.effort = effort;
        self
    }

    /// Keep reasoning items in `replay`, shared with the next stream's provider.
    #[must_use]
    pub fn with_replay(mut self, replay: Arc<Replay>) -> Self {
        self.replay = replay;
        self
    }

    /// Declare what the model can do.
    #[must_use]
    pub fn with_capabilities(mut self, capabilities: Capabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// Where a response is requested.
    #[must_use]
    pub fn endpoint(&self) -> String {
        format!("{}/v1/responses", self.base_url)
    }

    /// Where the model list is read.
    #[must_use]
    pub fn models_endpoint(&self) -> String {
        format!("{}/v1/models", self.base_url)
    }

    /// The body this provider would send for `req`, without sending it.
    ///
    /// # Errors
    ///
    /// As [`request::build_body`].
    pub fn body(&self, req: &ModelRequest) -> Result<serde_json::Value, ProviderError> {
        request::build_body(req, &self.capabilities, self.effort, &self.replay)
    }

    /// The request, unsigned: the pump names the grant and the transport
    /// signs it.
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

impl Provider for OpenAiProvider {
    fn id(&self) -> &str {
        ID
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let body = match self.body(&req) {
            Ok(b) => b,
            Err(e) => return once_err(e),
        };
        let (tx, rx) = mpsc::channel(32);
        // A *child* token, so dropping the stream cancels the request even
        // when the caller's own token is still live.
        let child = cancel.child_token();
        let guard = child.clone().drop_guard();
        let transport = Arc::clone(&self.transport);
        let mut http = self.http_request(&body);
        let mapper = EventMapper::new(req.model.clone(), Arc::clone(&self.replay));
        let auth = Arc::clone(&self.auth);

        tokio::spawn(async move {
            // Asked inside the task: whether a key is held is a broker call.
            match auth.bearer().await {
                Ok(cred) => http.cred = cred,
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            }
            pump(transport, http, mapper, child, tx).await;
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
        Box::pin(async move {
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
            Ok(Some(parse_models(&text)?))
        })
    }
}

/// `GET /v1/models` into the models a conversation can use, sorted by id.
///
/// The list also holds embeddings, speech, image and moderation models; a
/// picker that offered `text-embedding-3-small` for a chat would be offering
/// a 400.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] when the body is not `{"data": [{"id": …}]}`.
pub fn parse_models(body: &str) -> Result<Vec<ModelInfo>, ProviderError> {
    const NOT_CHAT: &[&str] = &[
        "embedding",
        "tts",
        "whisper",
        "dall-e",
        "image",
        "moderation",
        "audio",
        "realtime",
        "transcribe",
        "davinci",
        "babbage",
        "sora",
    ];
    let mut models = orrery_openai_wire::parse_models(body)?;
    models.retain(|m| !NOT_CHAT.iter().any(|n| m.id.contains(n)));
    Ok(models)
}

/// An HTTP failure onto the classification the kernel acts on.
///
/// The body's `error.code` is read first — `context_length_exceeded` is a 400
/// the kernel must answer by compacting, and `insufficient_quota` is a 429 no
/// amount of waiting fixes — and everything else is the wire's
/// [`classify`](orrery_openai_wire::classify).
#[must_use]
pub fn classify(status: u16, retry_after: Option<&str>, body: &str) -> ProviderError {
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let error = parsed.as_ref().map(|v| &v["error"]);
    let code = error.and_then(|e| e["code"].as_str()).unwrap_or_default();
    let message = error
        .and_then(|e| e["message"].as_str())
        .unwrap_or_default();
    classify_code(code, message)
        .unwrap_or_else(|| orrery_openai_wire::classify(status, retry_after, body))
}

/// The error codes whose meaning is not the status's.
#[must_use]
pub fn classify_code(code: &str, message: &str) -> Option<ProviderError> {
    match code {
        "context_length_exceeded" => Some(ProviderError::ContextTooLong { tokens: 0, max: 0 }),
        "insufficient_quota" => Some(ProviderError::BadRequest(format!(
            "{message} (the OpenAI account is out of credit: add some at \
             https://platform.openai.com/settings/organization/billing)"
        ))),
        "invalid_api_key" => Some(ProviderError::Auth(format!(
            "{message} (run `/providers openai` to change the key)"
        ))),
        "model_not_found" => Some(ProviderError::NoSuchModel(message.to_owned())),
        _ => None,
    }
}

/// Drain a response: its status and every byte of its body.
async fn read_whole(
    mut events: BoxStream<'static, Result<HttpEvent, ProviderError>>,
) -> Result<(u16, Vec<u8>), ProviderError> {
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

fn once_err(e: ProviderError) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
    Box::pin(futures_util::stream::once(async move { Err(e) }))
}

/// Reads one response to completion, cancellation or failure.
async fn pump(
    transport: Arc<dyn ChatTransport>,
    req: HttpRequest,
    mut mapper: EventMapper,
    cancel: CancellationToken,
    tx: mpsc::Sender<Result<ModelEvent, ProviderError>>,
) {
    let mut events = transport.send(req, cancel.clone());
    let mut parser = SseParser::new();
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
                // A failing response is one JSON object, read whole.
                if status.is_some_and(|s| !(200..300).contains(&s)) {
                    error_body.extend_from_slice(&bytes);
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

    let tail = parser.finish();
    if !emit(&mut mapper, tail, &tx).await {
        return;
    }
    if !mapper.is_finished() {
        for ev in mapper.close() {
            if tx.send(Ok(ev)).await.is_err() {
                return;
            }
        }
        // Retryable: the request was fine, the connection was not.
        let _ = tx
            .send(Err(ProviderError::Connection(
                "the OpenAI stream ended before the response finished".to_owned(),
            )))
            .await;
    }
}

/// Maps and forwards frames. Returns false when the pump should stop.
async fn emit(
    mapper: &mut EventMapper,
    frames: Vec<SseEvent>,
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

/// Dial `base_url` through the host's broker in its own process, or the
/// network linked in ([`orrery_openai_wire::transport_for`]).
///
/// # Errors
///
/// [`ProviderError::BadRequest`] linked in without the `http` feature.
pub fn connect(base_url: &str, ctx: &ProviderCtx) -> Result<OpenAiProvider, ProviderError> {
    Ok(OpenAiProvider::new(
        base_url,
        orrery_openai_wire::transport_for(ctx)?,
        ctx.creds(),
    ))
}

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct OpenAi;

#[async_trait]
impl NativeExtension for OpenAi {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-openai/orrery.toml"
    }

    /// None. A provider is never offered to the model as a tool.
    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    /// Exactly one, matching the one word in `[provides] providers`.
    fn providers(&self) -> Vec<ProviderDef> {
        vec![def()]
    }

    async fn call(
        &self,
        tool: &str,
        _input: serde_json::Value,
        _ctx: &CallCtx,
    ) -> Result<orrery_proto::Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: orrery_proto::ExtId::new(ID).expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

/// The one [`ProviderDef`] this crate contributes.
///
/// A fixed endpoint (never asked; `baseUrl` still overrides it by hand), a
/// required key under its own grant, and one advanced setting: `reasoning`.
#[must_use]
pub fn def() -> ProviderDef {
    // A process extension builds a provider per stream: reasoning items must
    // outlive one stream.
    let replay = Arc::new(Replay::new());
    ProviderDef::new(
        ID,
        "OpenAI",
        Arc::new(move |settings: &ProviderSettings, ctx: &ProviderCtx| {
            let effort = effort_of(settings)?;
            let base_url = settings.base_url().unwrap_or(BASE_URL);
            Ok(Arc::new(
                connect(base_url, ctx)?
                    .with_effort(effort)
                    .with_replay(Arc::clone(&replay)),
            ) as Arc<dyn Provider>)
        }),
    )
    .with_capabilities(default_capabilities())
    .with_vars(auth::OPENAI_VARS)
    .with_auth(build_auth())
    .with_endpoint(Endpoint::Fixed(BASE_URL.to_owned()))
    .with_key_help(KEY_HELP)
    .with_prices(prices::sheet())
    .with_windows(windows::sheet())
    .with_setting(SettingSpec::reasoning(
        "How hard a reasoning model thinks before it answers (`reasoning.effort`); unset \
         leaves the model's default, `off` sends `none`. `effort` is the older name.",
    ))
}

/// The reasoning effort the settings ask for: `reasoning` (decision 0049),
/// else `effort`, its older name.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] for a value outside either key's set.
pub fn effort_of(settings: &ProviderSettings) -> Result<Option<Effort>, ProviderError> {
    use orrery_ext_api::def::Reasoning;
    Ok(match settings.reasoning()? {
        Some(Reasoning::Off) => Some(Effort::None),
        Some(Reasoning::Low) => Some(Effort::Low),
        Some(Reasoning::Medium) => Some(Effort::Medium),
        Some(Reasoning::High) => Some(Effort::High),
        Some(_) | None => settings.get(EFFORT).map(Effort::parse).transpose()?,
    })
}

fn build_auth() -> BuildAuth {
    Arc::new(|_settings: &ProviderSettings, ctx: &ProviderCtx| {
        Arc::new(KeyAuth::new(GRANT, ctx.creds())) as Arc<dyn ProviderAuth>
    })
}
