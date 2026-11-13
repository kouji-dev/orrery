//! Google Gemini on its native API: `streamGenerateContent`, one host, one key.
//!
//! # Why native
//!
//! This crate used to ride Gemini's OpenAI-compatible surface through
//! `orrery-openai-wire`. That cost it everything the native API has and the
//! compatible one does not — thinking with a level or a budget, streamed
//! thoughts, `thoughtSignature` (without which Gemini 3 refuses the next tool
//! round), cached-token usage — and it broke on the first field the two
//! disagree on (`max_tokens`). Decision 0003 §6: one extension per vendor, on
//! its native wire.
//!
//! # The wire
//!
//! - `POST {base}/v1beta/models/{model}:streamGenerateContent?alt=sse`, the key
//!   in `x-goog-api-key`. Server-sent events, one `GenerateContentResponse` per
//!   frame. See [`request`] and [`map`].
//! - `GET {base}/v1beta/models`, for the picker: every model that supports
//!   `generateContent`, `models/` stripped.
//!
//! # What is shared, and what is not
//!
//! The transport seam, the SSE splitter and the optional-key auth come from
//! `orrery-openai-wire`, because none of the three is OpenAI-shaped. Its
//! chat-completions request builder and event mapper are not used.
//!
//! # Why it is its own crate
//!
//! **A manifest is granted whole.** On its own, this extension asks for the one
//! host Google publishes and the one credential it reads, and nothing else.
//!
//! Implementation plan: `harness/docs/plans/23-provider-setup.md`, step 2b.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod map;
pub mod memo;
pub mod oauth;
pub mod prices;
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
use orrery_openai_wire::auth::{CredStore, OptionalKeyAuth};
use orrery_openai_wire::sse::SseParser;
use orrery_openai_wire::transport::{ChatTransport, HttpEvent, HttpRequest};
use orrery_provider::{
    AuthMethod, AuthVar, Capabilities, HeuristicCounter, ModelEvent, ModelInfo, ModelList,
    ModelRequest, Provider, ProviderAuth, ProviderError, TokenCounter,
};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::map::EventMapper;
use crate::memo::SignatureMemo;
use crate::request::Thinking;

/// The manifest this extension ships, parsed by the same parser a third
/// party's is.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The one provider id this extension contributes.
///
/// One, and the manifest declares exactly it. `ContributionKind::Provider` is
/// in `orrery_host::host::CHECKED`, so a second id added here and not there is
/// a degraded load rather than a surprise at the first turn.
pub const ID: &str = "gemini";

/// The grant Gemini's key lives under, and the one word in
/// `[requires] creds`.
///
/// The grant name does not decide which variable is read: [`GEMINI_VARS`]
/// declares `GEMINI_API_KEY` and `GOOGLE_API_KEY`, and the store walks them.
pub const GRANT: &str = "gemini";

/// The Gemini API's origin — the one host `[requires] net` grants, and the
/// endpoint the setup never asks for ([`Endpoint::Fixed`]).
pub const BASE_URL: &str = "https://generativelanguage.googleapis.com";

/// The API version every path is under.
pub const API_VERSION: &str = "v1beta";

/// Where a person gets a key, shown on the key step.
pub const KEY_HELP: &str = "https://aistudio.google.com/apikey";

/// Gemini's key, in Google's own names for it.
///
/// `GOOGLE_API_KEY` is listed second and is genuinely read: the store walks
/// this list in order rather than deriving one name from the grant. It is
/// second because `GEMINI_API_KEY` is the specific one, and somebody with both
/// set meant the specific one.
pub const GEMINI_VARS: &[AuthVar] = &[
    AuthVar::secret("GEMINI_API_KEY"),
    AuthVar::secret("GOOGLE_API_KEY").optional(),
];

/// Gemini's one way in, carrying [`GEMINI_VARS`].
pub const GEMINI_METHODS: &[AuthMethod] = &[AuthMethod::api_key(
    "api-key",
    "Gemini API key",
    GEMINI_VARS,
)];

/// What the Gemini family can do.
///
/// Every current Gemini takes tools and images and a million-token window.
/// `cache` is false because Gemini's caching is implicit — there is no
/// breakpoint to key on — though cached tokens are still reported in usage.
/// The kernel caps the output at its own `max_output_tokens`, which is lower.
#[must_use]
pub const fn default_capabilities() -> Capabilities {
    Capabilities {
        tools: true,
        images: true,
        cache: false,
        max_context: 1_048_576,
        max_output: 65_536,
    }
}

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gemini;

#[async_trait]
impl NativeExtension for Gemini {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-gemini/orrery.toml"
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
/// Its endpoint is [`Endpoint::Fixed`] — the setup never asks for a URL —
/// though `baseUrl` may still point it at a proxy or a test server. Its key is
/// **required**, so a missing one is
/// [`AuthState::NeedsLogin`](orrery_provider::AuthState::NeedsLogin) rather
/// than the `Anonymous` a local server reports. `reasoning` is its one extra
/// setting.
#[must_use]
pub fn def() -> ProviderDef {
    // A process extension builds a provider per stream: thought signatures must
    // outlive one stream.
    let memo = Arc::new(SignatureMemo::new());
    ProviderDef::new(
        ID,
        "Google Gemini",
        Arc::new(move |settings: &ProviderSettings, ctx: &ProviderCtx| {
            let thinking = thinking_of(settings)?;
            let base_url = settings.base_url().unwrap_or(BASE_URL);
            Ok(Arc::new(
                GeminiProvider::new(base_url, orrery_openai_wire::transport_for(ctx)?, ctx.creds())
                    .brokered(ctx.broker().is_some())
                    .with_thinking(thinking)
                    .with_memo(Arc::clone(&memo))
                    .with_oauth(oauth::auth(ctx.creds(), settings)?, oauth::pinned(settings)?),
            ) as Arc<dyn Provider>)
        }),
    )
    .with_capabilities(default_capabilities())
    .with_vars(GEMINI_VARS)
    .with_oauth(oauth::shape().decl())
    .with_auth(auth())
    .with_endpoint(Endpoint::Fixed(BASE_URL.to_owned()))
    .with_key_help(KEY_HELP)
    .with_prices(prices::sheet())
    .with_windows(windows::sheet())
    .with_setting(SettingSpec::reasoning(
        "How much the model thinks before it answers (`thinkingConfig`). Unset lets the \
         model decide; `off` is the least the model allows. `thinking` is the older name.",
    ))
    .with_setting(SettingSpec::new(
        "oauthClientId",
        "OAuth client id",
        "The client id of your own Google OAuth client, for signing in with Google. Orrery ships none.",
    ))
    .with_setting(SettingSpec::new(
        "oauthClientSecret",
        "OAuth client secret",
        "The secret of that desktop client, when Google issued one. `$VAR` reads it from the environment.",
    ))
}

/// How much the model thinks: `reasoning` (decision 0049), else `thinking`,
/// its older name.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] for a value outside either key's set.
pub fn thinking_of(settings: &ProviderSettings) -> Result<Thinking, ProviderError> {
    use orrery_ext_api::def::Reasoning;
    Ok(match settings.reasoning()? {
        Some(Reasoning::Off) => Thinking::Off,
        Some(Reasoning::Low) => Thinking::Low,
        Some(Reasoning::Medium) => Thinking::Medium,
        Some(Reasoning::High) => Thinking::High,
        Some(_) | None => Thinking::parse(settings.get("thinking"))?,
    })
}

/// Gemini's login: a key under the [`GRANT`], or Google OAuth with the
/// person's own client (listed even without `oauthClientId`; choosing it then
/// says what to set).
fn auth() -> BuildAuth {
    Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
        let client = orrery_oauth::OAuthClient::from_settings(settings).unwrap_or_default();
        let oauth =
            orrery_oauth::OAuthAuth::new(oauth::METHOD, oauth::shape(), client, ctx.creds(), GRANT);
        Arc::new(oauth::sign_in(
            Arc::new(required(ctx.creds())),
            Arc::new(oauth),
        )) as Arc<dyn ProviderAuth>
    })
}

fn required(store: Arc<dyn CredStore>) -> OptionalKeyAuth {
    OptionalKeyAuth::required(GRANT, store, GEMINI_METHODS)
}

/// The Gemini API, over a transport of the caller's choosing.
#[derive(Clone)]
pub struct GeminiProvider {
    root: String,
    transport: Arc<dyn ChatTransport>,
    auth: Arc<OptionalKeyAuth>,
    oauth: Arc<orrery_oauth::OAuthAuth>,
    pin_oauth: bool,
    /// Dialling through the host's broker: the OAuth record is named, not read.
    brokered: bool,
    capabilities: Capabilities,
    thinking: Thinking,
    memo: Arc<SignatureMemo>,
}

impl std::fmt::Debug for GeminiProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeminiProvider")
            .field("root", &self.root)
            .field("thinking", &self.thinking)
            .finish_non_exhaustive()
    }
}

impl GeminiProvider {
    /// A provider at `base_url`: the origin, with or without `/v1beta`.
    ///
    /// A `…/v1beta/openai` left in a configuration from when this crate spoke
    /// the compatible surface is read as the origin it is under.
    #[must_use]
    pub fn new(
        base_url: &str,
        transport: Arc<dyn ChatTransport>,
        store: Arc<dyn CredStore>,
    ) -> Self {
        let mut root = base_url.trim().trim_end_matches('/');
        for suffix in ["/openai", "/v1beta", "/v1"] {
            root = root.strip_suffix(suffix).unwrap_or(root);
        }
        Self {
            root: root.to_owned(),
            transport,
            auth: Arc::new(required(Arc::clone(&store))),
            oauth: Arc::new(orrery_oauth::OAuthAuth::new(
                oauth::METHOD,
                oauth::shape(),
                orrery_oauth::OAuthClient::default(),
                store,
                GRANT,
            )),
            pin_oauth: false,
            brokered: false,
            capabilities: default_capabilities(),
            thinking: Thinking::default(),
            memo: Arc::new(SignatureMemo::new()),
        }
    }

    /// Whether its transport is the host's broker (a provider in its own
    /// process): the OAuth record is then named for the host to renew and
    /// sign with, never read here.
    #[must_use]
    pub fn brokered(mut self, brokered: bool) -> Self {
        self.brokered = brokered;
        self
    }

    /// Ask for this much thinking.
    #[must_use]
    pub fn with_thinking(mut self, thinking: Thinking) -> Self {
        self.thinking = thinking;
        self
    }

    /// Sign with this OAuth half when there is no key (or always, when
    /// `pin` — `auth = "oauth"`).
    #[must_use]
    pub fn with_oauth(mut self, oauth: orrery_oauth::OAuthAuth, pin: bool) -> Self {
        self.oauth = Arc::new(oauth);
        self.pin_oauth = pin;
        self
    }

    /// Keep thought signatures in `memo`, shared with the next stream's provider.
    #[must_use]
    pub fn with_memo(mut self, memo: Arc<SignatureMemo>) -> Self {
        self.memo = memo;
        self
    }

    /// Declare what this endpoint's models can do.
    #[must_use]
    pub fn with_capabilities(mut self, capabilities: Capabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// The signatures and call ids this provider has been sent.
    #[must_use]
    pub fn memo(&self) -> &Arc<SignatureMemo> {
        &self.memo
    }

    /// Where a completion for `model` is posted.
    #[must_use]
    pub fn endpoint(&self, model: &str) -> String {
        format!(
            "{}/{API_VERSION}/models/{}:streamGenerateContent?alt=sse",
            self.root,
            request::bare_model(model)
        )
    }

    /// Where the model list is read from.
    #[must_use]
    pub fn models_endpoint(&self) -> String {
        format!("{}/{API_VERSION}/models?pageSize=1000", self.root)
    }

    /// The body [`stream`](Provider::stream) would post for `req`.
    ///
    /// # Errors
    ///
    /// As [`request::build_body`].
    pub fn body(&self, req: &ModelRequest) -> Result<Value, ProviderError> {
        request::build_body(req, &self.capabilities, self.thinking, &self.memo)
    }
}

impl Provider for GeminiProvider {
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
            Err(e) => return Box::pin(futures_util::stream::once(async move { Err(e) })),
        };
        let url = self.endpoint(&req.model);
        let model = request::bare_model(&req.model).to_owned();
        let (tx, rx) = mpsc::channel(32);
        // A *child* token, so that dropping the stream cancels the request even
        // when the caller's own token is still live.
        let child = cancel.child_token();
        let guard = child.clone().drop_guard();
        let transport = Arc::clone(&self.transport);
        let auth = Arc::clone(&self.auth);
        let oauth = Arc::clone(&self.oauth);
        let pin = self.pin_oauth;
        let brokered = self.brokered;
        let memo = Arc::clone(&self.memo);
        // The key is read inside the task: reading a credential is a broker
        // call, so it is async, and `stream` is not.
        tokio::spawn(async move {
            let signed = match oauth::header(&auth, &oauth, pin, brokered).await {
                Ok(h) => h,
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            };
            let mut http = HttpRequest {
                url,
                headers: vec![
                    ("content-type".to_owned(), "application/json".to_owned()),
                    ("accept".to_owned(), "text/event-stream".to_owned()),
                ],
                body: body.to_string().into_bytes(),
                cred: None,
            };
            signed.apply(&mut http);
            pump(transport, http, EventMapper::new(model, memo), child, tx).await;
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
        Arc::new(oauth::sign_in(
            Arc::clone(&self.auth),
            Arc::clone(&self.oauth),
        ))
    }

    /// `GET /v1beta/models`: every model that can `generateContent`.
    fn models(&self) -> ModelList {
        let url = self.models_endpoint();
        let auth = Arc::clone(&self.auth);
        let oauth = Arc::clone(&self.oauth);
        let pin = self.pin_oauth;
        let brokered = self.brokered;
        let transport = Arc::clone(&self.transport);
        Box::pin(async move {
            let signed = oauth::header(&auth, &oauth, pin, brokered).await?;
            let mut req = HttpRequest {
                url,
                headers: vec![("accept".to_owned(), "application/json".to_owned())],
                body: Vec::new(),
                cred: None,
            };
            signed.apply(&mut req);
            let mut events = transport.get(req, CancellationToken::new());
            let (mut status, mut retry_after, mut body) = (200, None, Vec::new());
            while let Some(event) = events.next().await {
                match event? {
                    HttpEvent::Head {
                        status: code,
                        headers,
                    } => {
                        status = code;
                        retry_after = retry_after_of(&headers);
                    }
                    HttpEvent::Chunk(bytes) => body.extend_from_slice(&bytes),
                }
            }
            let text = String::from_utf8_lossy(&body);
            if !(200..300).contains(&status) {
                return Err(classify(status, retry_after.as_deref(), &text));
            }
            parse_models(&text).map(Some)
        })
    }
}

/// `{"models": [{"name": "models/gemini-2.5-flash", "displayName": …,
/// "supportedGenerationMethods": ["generateContent", …]}]}` into models, in
/// the order Google lists them, keeping only those that can
/// `generateContent` (embedding models cannot).
///
/// # Errors
///
/// [`ProviderError::BadRequest`] when the body is not that shape.
pub fn parse_models(body: &str) -> Result<Vec<ModelInfo>, ProviderError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|e| ProviderError::BadRequest(format!("the model list is not JSON: {e}")))?;
    let Some(list) = value.get("models") else {
        // An account with access to nothing answers `{}`.
        return if value.is_object() {
            Ok(Vec::new())
        } else {
            Err(ProviderError::BadRequest(
                "the model list has no `models` array".to_owned(),
            ))
        };
    };
    let list = list.as_array().ok_or_else(|| {
        ProviderError::BadRequest("the model list's `models` is not an array".to_owned())
    })?;
    let mut out: Vec<ModelInfo> = Vec::new();
    for m in list {
        let generates = m
            .get("supportedGenerationMethods")
            .and_then(Value::as_array)
            .is_none_or(|methods| methods.iter().any(|x| x == "generateContent"));
        let Some(name) = m.get("name").and_then(Value::as_str) else {
            continue;
        };
        let id = request::bare_model(name);
        if !generates || out.iter().any(|o| o.id == id) {
            continue;
        }
        out.push(ModelInfo {
            id: id.to_owned(),
            label: m
                .get("displayName")
                .and_then(Value::as_str)
                .map(str::to_owned),
            context_window: None,
            max_output: m
                .get("outputTokenLimit")
                .and_then(Value::as_u64)
                .filter(|t| *t > 0),
        });
    }
    Ok(out)
}

fn retry_after_of(headers: &[(String, String)]) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("retry-after"))
        .map(|(_, v)| v.clone())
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
    // A transport that yields a body chunk without a head is a recorded
    // stream, which is a 200 by construction.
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
                retry_after = retry_after_of(&headers);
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
    // A last frame the server did not blank-line is still a frame.
    let tail = parser.finish();
    if !emit(&mut mapper, tail, &tx).await {
        return;
    }
    let last = match mapper.close() {
        Ok(events) => events.into_iter().map(Ok).collect(),
        Err(e) => vec![Err(e)],
    };
    for item in last {
        if tx.send(item).await.is_err() {
            return;
        }
    }
}

/// Maps and forwards frames. Returns false when the pump should stop.
async fn emit(
    mapper: &mut EventMapper,
    frames: Vec<orrery_openai_wire::sse::SseEvent>,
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

/// An HTTP status and Google's error body onto the classification the kernel
/// acts on.
///
/// Google's body is `{"error": {"code", "message", "status", "details"}}`. It
/// says a bad key with a **400** (`API_KEY_INVALID`), not a 401, and a context
/// overflow with a 400 whose numbers are only in prose. A 429's wait is in
/// `details[].retryDelay` (`"13s"`) as often as in `Retry-After`.
#[must_use]
pub fn classify(status: u16, retry_after: Option<&str>, body: &str) -> ProviderError {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let error = parsed.as_ref().and_then(|v| v.get("error"));
    let message = error
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
        .map_or_else(|| body.trim().to_owned(), str::to_owned);
    let message = if message.is_empty() {
        format!("HTTP {status}")
    } else {
        message
    };
    let bad_key = || {
        let m = message.to_ascii_lowercase();
        body.contains("API_KEY_INVALID")
            || (m.contains("api key") && (m.contains("valid") || m.contains("expired")))
    };
    let auth = || {
        ProviderError::Auth(format!(
            "{message} — change the key with `/providers {ID}` (or `orrery providers add {ID}`)"
        ))
    };
    // A quota or rate limit, whatever status carried it (a mid-stream error
    // chunk may have no code): retried, then a stop that says when (decision
    // 0029 §1).
    let exhausted = error
        .and_then(|e| e.get("status"))
        .and_then(Value::as_str)
        .is_some_and(|s| s == "RESOURCE_EXHAUSTED");
    let status = if exhausted { 429 } else { status };
    match status {
        401 | 403 => auth(),
        400 if bad_key() => auth(),
        400 if context_overflow(&message).is_some() => context_overflow(&message)
            .unwrap_or(ProviderError::ContextTooLong { tokens: 0, max: 0 }),
        404 => ProviderError::NoSuchModel(message),
        408 => ProviderError::Timeout { elapsed_ms: 0 },
        429 => ProviderError::RateLimited {
            retry_after_ms: retry_after
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(|s| s.saturating_mul(1_000))
                .or_else(|| retry_delay(error)),
        },
        400..=499 => ProviderError::BadRequest(message),
        500..=599 => ProviderError::ServerError { status },
        other => ProviderError::BadRequest(format!("unexpected status {other}: {message}")),
    }
}

/// `details: [{"@type": "…RetryInfo", "retryDelay": "13s"}]`, in ms.
fn retry_delay(error: Option<&Value>) -> Option<u64> {
    error?
        .get("details")?
        .as_array()?
        .iter()
        .filter_map(|d| d.get("retryDelay").and_then(Value::as_str))
        .find_map(|d| {
            let secs: f64 = d.trim().strip_suffix('s')?.parse().ok()?;
            // Whole milliseconds; a negative or absurd value is no answer.
            (secs.is_finite() && secs >= 0.0).then(|| (secs * 1_000.0).round() as u64)
        })
}

/// "The input token count (1200000) exceeds the maximum number of tokens
/// allowed (1048576)."
fn context_overflow(message: &str) -> Option<ProviderError> {
    let m = message.to_ascii_lowercase();
    let said =
        (m.contains("token count") && m.contains("exceeds")) || m.contains("too many tokens");
    if !said {
        return None;
    }
    let numbers: Vec<u64> = message
        .split(|c: char| !c.is_ascii_digit())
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
