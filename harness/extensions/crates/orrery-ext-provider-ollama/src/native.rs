//! Ollama's own API, `POST /api/chat`, rather than its OpenAI-compatible one.
//!
//! # Why not `/v1`
//!
//! Measured, not assumed. Through `/v1/chat/completions` Ollama runs every
//! model in the server's default window — 4,096 tokens unless the server's
//! `OLLAMA_CONTEXT_LENGTH` says more — and **ignores** `options.num_ctx`: a
//! request that asks for 16,384 is served in 4,096, and loading the model at
//! 16,384 first does not help, because the next `/v1` request loads it back at
//! the default. A coding agent's system prompt and tool schemas take most of
//! 4,096 before anybody has typed a word, so a conversation stopped fitting
//! after two messages.
//!
//! `/api/chat` takes `options.num_ctx` per request, and Ollama loads the model
//! at that size and keeps it there. It also takes `keep_alive`, so the model
//! stays in memory between messages instead of being unloaded after five
//! idle minutes, and it reports real token counts.
//!
//! # The wire
//!
//! Newline-delimited JSON, one object per line:
//!
//! ```json
//! {"message":{"role":"assistant","content":"Hel","thinking":""},"done":false}
//! {"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"read","arguments":{"path":"a"}}}]},"done":false}
//! {"done":true,"done_reason":"stop","prompt_eval_count":812,"eval_count":40}
//! ```
//!
//! Tool calls arrive whole — arguments as an object, not string fragments — so
//! each becomes a start, one argument delta and an end. A tool result goes back
//! as `{"role":"tool","tool_name":…}`, the name of the call it answers.
//!
//! `think` (`true`/`false`) is sent only when the `think` setting says so;
//! unset, the model decides.

use std::collections::HashMap;
use std::sync::Arc;

use futures_core::stream::BoxStream;
use futures_util::StreamExt;
use orrery_ext_api::creds::CredStore;
use orrery_openai_wire::auth::OptionalKeyAuth;
use orrery_openai_wire::transport::{ChatTransport, HttpEvent, HttpRequest};
use orrery_proto::{CallId, ContentBlock, Message, MessageRole, Usage};
use orrery_provider::{
    Capabilities, HeuristicCounter, ModelEvent, ModelInfo, ModelList, ModelRequest, Provider,
    ProviderAuth, ProviderError, StopReason, TokenCounter,
};
use serde_json::{Map, Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// How long Ollama keeps the model loaded after a request. Long enough that a
/// person reading an answer does not come back to a cold model.
pub const KEEP_ALIVE: &str = "30m";

/// A model served by Ollama's own API.
#[derive(Clone)]
pub struct OllamaProvider {
    root: String,
    transport: Arc<dyn ChatTransport>,
    auth: Arc<OptionalKeyAuth>,
    capabilities: Capabilities,
    think: Option<bool>,
}

impl std::fmt::Debug for OllamaProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OllamaProvider")
            .field("root", &self.root)
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}

impl OllamaProvider {
    /// A provider at `base_url`, which may be the server's root or its
    /// OpenAI-compatible `/v1` — settings written before this used the latter.
    #[must_use]
    pub fn new(
        base_url: &str,
        transport: Arc<dyn ChatTransport>,
        store: Arc<dyn CredStore>,
        capabilities: Capabilities,
    ) -> Self {
        let trimmed = base_url.trim_end_matches('/');
        let root = trimmed.strip_suffix("/v1").unwrap_or(trimmed).to_owned();
        Self {
            root,
            transport,
            auth: Arc::new(OptionalKeyAuth::new(super::ID, store)),
            capabilities,
            think: None,
        }
    }

    /// Ask a thinking model to think (`Some(true)`), not to (`Some(false)`),
    /// or leave it to the model (`None`).
    #[must_use]
    pub fn with_think(mut self, think: Option<bool>) -> Self {
        self.think = think;
        self
    }

    /// Where a chat is posted.
    #[must_use]
    pub fn endpoint(&self) -> String {
        format!("{}/api/chat", self.root)
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![("content-type".to_owned(), "application/json".to_owned())]
    }
}

/// The grant, named for the transport to sign with, when it holds a key. A
/// local server wants none; one behind a proxy might. A store that refuses
/// (this manifest asks for no `creds`) is the local case, not a failure.
async fn signed(auth: &OptionalKeyAuth, mut req: HttpRequest) -> HttpRequest {
    req.cred = auth.bearer().await.unwrap_or(None);
    req
}

/// The request body. `think` goes on the wire only when it is `Some`.
///
/// # Errors
///
/// [`ProviderError::BadRequest`] for a block this wire cannot carry.
pub fn build_body(
    req: &ModelRequest,
    caps: &Capabilities,
    think: Option<bool>,
) -> Result<Value, ProviderError> {
    let mut messages = Vec::with_capacity(req.messages.len() + 1);
    if let Some(system) = &req.system {
        messages.push(json!({ "role": "system", "content": system.to_string() }));
    }
    // A tool result names the tool it answers, and the transcript's result
    // only holds the call id.
    let names: HashMap<CallId, &str> = req
        .messages
        .iter()
        .flat_map(|m| &m.content)
        .filter_map(|b| match b {
            ContentBlock::ToolUse { call, name, .. } => Some((*call, name.as_str())),
            _ => None,
        })
        .collect();
    for m in req.messages.iter() {
        push_message(&mut messages, m, caps, &names)?;
    }
    let mut options = Map::new();
    options.insert("num_ctx".to_owned(), json!(caps.max_context));
    options.insert("num_predict".to_owned(), json!(req.max_output_tokens));
    if let Some(t) = req.temperature {
        options.insert("temperature".to_owned(), json!(t));
    }
    if !req.stop.is_empty() {
        options.insert("stop".to_owned(), json!(req.stop));
    }
    let mut body = Map::new();
    body.insert("model".to_owned(), json!(req.model));
    body.insert("messages".to_owned(), Value::Array(messages));
    body.insert("stream".to_owned(), json!(true));
    body.insert("keep_alive".to_owned(), json!(KEEP_ALIVE));
    body.insert("options".to_owned(), Value::Object(options));
    if let Some(think) = think {
        body.insert("think".to_owned(), json!(think));
    }
    if caps.tools && !req.tools.is_empty() {
        body.insert(
            "tools".to_owned(),
            Value::Array(
                req.tools
                    .iter()
                    .map(|t| {
                        json!({
                            "type": "function",
                            "function": {
                                "name": t.name,
                                "description": t.description,
                                "parameters": t.input_schema,
                            },
                        })
                    })
                    .collect(),
            ),
        );
    }
    Ok(Value::Object(body))
}

fn push_message(
    out: &mut Vec<Value>,
    m: &Message,
    caps: &Capabilities,
    names: &HashMap<CallId, &str>,
) -> Result<(), ProviderError> {
    let role = match m.role {
        MessageRole::Assistant => "assistant",
        MessageRole::System => "system",
        _ => "user",
    };
    let mut text = String::new();
    let mut images = Vec::new();
    let mut tool_calls = Vec::new();
    let mut results = Vec::new();
    for block in &m.content {
        match block {
            ContentBlock::Text { text: t } => {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(t);
            }
            ContentBlock::Image { media_type, data } => {
                if !caps.images {
                    return Err(ProviderError::BadRequest(format!(
                        "this model does not accept images, and a message carries a {media_type} block"
                    )));
                }
                images.push(json!(data));
            }
            // Arguments are an object on this wire, not a string of JSON.
            ContentBlock::ToolUse { name, input, .. } => {
                tool_calls.push(json!({ "function": { "name": name, "arguments": input } }));
            }
            ContentBlock::ToolResult { call, outcome } => {
                let mut result = Map::new();
                result.insert("role".to_owned(), json!("tool"));
                result.insert(
                    "content".to_owned(),
                    json!(orrery_openai_wire::request::outcome_text(outcome)),
                );
                if let Some(name) = names.get(call) {
                    result.insert("tool_name".to_owned(), json!(name));
                }
                results.push(Value::Object(result));
            }
            ContentBlock::Thinking { .. } => {}
            other => {
                return Err(ProviderError::BadRequest(format!(
                    "this build cannot express {other:?} to Ollama"
                )));
            }
        }
    }
    if !text.is_empty() || !images.is_empty() || !tool_calls.is_empty() {
        let mut msg = Map::new();
        msg.insert("role".to_owned(), json!(role));
        msg.insert("content".to_owned(), json!(text));
        if !images.is_empty() {
            msg.insert("images".to_owned(), Value::Array(images));
        }
        if !tool_calls.is_empty() {
            msg.insert("tool_calls".to_owned(), Value::Array(tool_calls));
        }
        out.push(Value::Object(msg));
    }
    out.extend(results);
    Ok(())
}

/// What one line of the stream says.
#[derive(Debug, Default)]
struct Mapper {
    started: bool,
    called: bool,
}

impl Mapper {
    fn line(&mut self, line: &Value) -> Result<Vec<ModelEvent>, ProviderError> {
        if let Some(error) = line.get("error").and_then(Value::as_str) {
            return Err(ProviderError::BadRequest(error.to_owned()));
        }
        let mut out = Vec::new();
        if !self.started {
            self.started = true;
            out.push(ModelEvent::Started {
                id: line
                    .get("created_at")
                    .and_then(Value::as_str)
                    .unwrap_or("ollama")
                    .to_owned(),
            });
        }
        if let Some(message) = line.get("message") {
            if let Some(thinking) = message.get("thinking").and_then(Value::as_str)
                && !thinking.is_empty()
            {
                out.push(ModelEvent::ThinkingDelta {
                    text: thinking.to_owned(),
                });
            }
            if let Some(content) = message.get("content").and_then(Value::as_str)
                && !content.is_empty()
            {
                out.push(ModelEvent::TextDelta {
                    text: content.to_owned(),
                });
            }
            for call in message
                .get("tool_calls")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let function = &call["function"];
                let Some(name) = function.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let id = CallId::new();
                let arguments = match function.get("arguments") {
                    Some(Value::String(s)) => s.clone(),
                    Some(v) => v.to_string(),
                    None => "{}".to_owned(),
                };
                self.called = true;
                out.push(ModelEvent::ToolUseStart {
                    call: id,
                    name: name.to_owned(),
                });
                out.push(ModelEvent::ToolUseDelta {
                    call: id,
                    json_fragment: arguments,
                });
                out.push(ModelEvent::ToolUseEnd { call: id });
            }
        }
        if line.get("done").and_then(Value::as_bool) == Some(true) {
            let usage = Usage {
                input_tokens: line
                    .get("prompt_eval_count")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                output_tokens: line.get("eval_count").and_then(Value::as_u64).unwrap_or(0),
                ..Usage::default()
            };
            out.push(ModelEvent::Usage { usage });
            let stop = match line.get("done_reason").and_then(Value::as_str) {
                Some("length") => StopReason::MaxTokens,
                _ if self.called => StopReason::ToolUse,
                _ => StopReason::EndTurn,
            };
            out.push(ModelEvent::Done { stop });
        }
        Ok(out)
    }
}

/// Drain a response into events: status first, then one JSON object per line.
async fn pump(
    transport: Arc<dyn ChatTransport>,
    req: HttpRequest,
    cancel: CancellationToken,
    tx: mpsc::Sender<Result<ModelEvent, ProviderError>>,
) {
    let mut events = transport.send(req, cancel.clone());
    let mut status = 200;
    let mut buffer: Vec<u8> = Vec::new();
    let mut failed: Vec<u8> = Vec::new();
    let mut mapper = Mapper::default();
    let mut done = false;
    loop {
        let next = tokio::select! {
            e = events.next() => e,
            () = cancel.cancelled() => return,
        };
        let Some(next) = next else { break };
        let chunk = match next {
            Ok(HttpEvent::Head { status: code, .. }) => {
                status = code;
                continue;
            }
            Ok(HttpEvent::Chunk(bytes)) => bytes,
            Err(e) => {
                let _ = tx.send(Err(e)).await;
                return;
            }
        };
        if !(200..300).contains(&status) {
            failed.extend_from_slice(&chunk);
            continue;
        }
        buffer.extend_from_slice(&chunk);
        while let Some(at) = buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=at).collect();
            let text = String::from_utf8_lossy(&line);
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let value: Value = match serde_json::from_str(text) {
                Ok(v) => v,
                Err(e) => {
                    let _ = tx
                        .send(Err(ProviderError::BadRequest(format!(
                            "Ollama sent a line that is not JSON: {e}"
                        ))))
                        .await;
                    return;
                }
            };
            match mapper.line(&value) {
                Ok(events) => {
                    for event in events {
                        done |= matches!(event, ModelEvent::Done { .. });
                        if tx.send(Ok(event)).await.is_err() {
                            return;
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            }
        }
    }
    if !(200..300).contains(&status) {
        let body = String::from_utf8_lossy(&failed);
        let message = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| body.trim().to_owned());
        let error = if status == 404 {
            ProviderError::NoSuchModel(message)
        } else {
            orrery_openai_wire::classify(status, None, &message)
        };
        let _ = tx.send(Err(error)).await;
        return;
    }
    // A stream that ended without `done` still ended.
    if !done {
        let _ = tx
            .send(Ok(ModelEvent::Done {
                stop: StopReason::EndTurn,
            }))
            .await;
    }
}

impl Provider for OllamaProvider {
    fn id(&self) -> &str {
        super::ID
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let body = match build_body(&req, &self.capabilities, self.think) {
            Ok(b) => b,
            Err(e) => return Box::pin(futures_util::stream::once(async move { Err(e) })),
        };
        let http = HttpRequest {
            url: self.endpoint(),
            headers: self.headers(),
            body: body.to_string().into_bytes(),
            cred: None,
        };
        let (tx, rx) = mpsc::channel(64);
        let child = cancel.child_token();
        let guard = child.clone().drop_guard();
        let transport = Arc::clone(&self.transport);
        let auth = Arc::clone(&self.auth);
        tokio::spawn(async move { pump(transport, signed(&auth, http).await, child, tx).await });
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

    /// `GET /api/tags`: the models this server has pulled.
    fn models(&self) -> ModelList {
        let req = HttpRequest {
            url: format!("{}/api/tags", self.root),
            headers: self.headers(),
            body: Vec::new(),
            cred: None,
        };
        let transport = Arc::clone(&self.transport);
        let auth = Arc::clone(&self.auth);
        Box::pin(async move {
            let req = signed(&auth, req).await;
            let mut events = transport.get(req, CancellationToken::new());
            let (mut status, mut body) = (200, Vec::new());
            while let Some(event) = events.next().await {
                match event? {
                    HttpEvent::Head { status: code, .. } => status = code,
                    HttpEvent::Chunk(bytes) => body.extend_from_slice(&bytes),
                }
            }
            let text = String::from_utf8_lossy(&body);
            if !(200..300).contains(&status) {
                return Err(orrery_openai_wire::classify(status, None, &text));
            }
            let value: Value = serde_json::from_str(&text).map_err(|e| {
                ProviderError::BadRequest(format!("the model list is not JSON: {e}"))
            })?;
            let mut models: Vec<ModelInfo> = value
                .get("models")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("name").and_then(Value::as_str))
                .map(ModelInfo::new)
                .collect();
            models.sort_by(|a, b| a.id.cmp(&b.id));
            Ok(Some(models))
        })
    }
    /// The window it asks for: every request carries it as
    /// `options.num_ctx`, and Ollama loads the model at that size. Known, not
    /// guessed — whatever model is named.
    fn context_window(&self, _model: &str) -> Option<u64> {
        Some(self.capabilities.max_context)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::MemoryCredStore;
    use orrery_openai_wire::transport::RecordedTransport;

    fn caps() -> Capabilities {
        Capabilities {
            max_context: 16_384,
            ..orrery_openai_wire::default_capabilities()
        }
    }

    fn provider(body: &str) -> OllamaProvider {
        OllamaProvider::new(
            "http://localhost:11434/v1",
            Arc::new(RecordedTransport::ok(body.as_bytes().to_vec()).with_chunk_size(9)),
            Arc::new(MemoryCredStore::default()),
            caps(),
        )
    }

    fn request() -> ModelRequest {
        ModelRequest::new(
            "qwen3:4b",
            Arc::from([Message::text(MessageRole::User, "hi")]),
            512,
        )
    }

    #[test]
    fn it_reports_the_window_it_asks_for() {
        assert_eq!(provider("").context_window("qwen3:4b"), Some(16_384));
    }

    #[test]
    fn the_window_and_keep_alive_go_on_every_request() {
        let body = build_body(&request(), &caps(), None).unwrap();
        assert_eq!(body["options"]["num_ctx"], 16_384);
        assert!(body.get("think").is_none(), "unset leaves it to the model");
        assert_eq!(body["options"]["num_predict"], 512);
        assert_eq!(body["keep_alive"], KEEP_ALIVE);
        assert_eq!(body["stream"], true);
        assert_eq!(provider("").endpoint(), "http://localhost:11434/api/chat");
    }

    #[tokio::test]
    async fn text_thinking_tools_and_usage_are_mapped() {
        let body = concat!(
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"thinking\":\"hmm\"},\"done\":false}\n",
            "{\"message\":{\"role\":\"assistant\",\"content\":\"Hel\"},\"done\":false}\n",
            "{\"message\":{\"role\":\"assistant\",\"content\":\"lo\"},\"done\":false}\n",
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"tool_calls\":[{\"function\":{\"name\":\"read\",\"arguments\":{\"path\":\"a\"}}}]},\"done\":false}\n",
            "{\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":812,\"eval_count\":40}\n",
        );
        let events: Vec<ModelEvent> = provider(body)
            .stream(request(), CancellationToken::new())
            .map(|e| e.expect("no error"))
            .collect()
            .await;
        let text: String = events
            .iter()
            .filter_map(|e| match e {
                ModelEvent::TextDelta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, "Hello");
        assert!(
            events
                .iter()
                .any(|e| matches!(e, ModelEvent::ThinkingDelta { text } if text == "hmm"))
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, ModelEvent::ToolUseStart { name, .. } if name == "read"))
        );
        assert!(events.iter().any(|e| matches!(e, ModelEvent::ToolUseDelta { json_fragment, .. } if json_fragment == r#"{"path":"a"}"#)));
        assert!(events.iter().any(|e| matches!(e, ModelEvent::Usage { usage } if usage.input_tokens == 812 && usage.output_tokens == 40)));
        assert_eq!(
            events.last(),
            Some(&ModelEvent::Done {
                stop: StopReason::ToolUse
            }),
            "a turn that called a tool stops for the tool"
        );
    }

    #[tokio::test]
    async fn a_missing_model_is_said_as_one() {
        let provider = OllamaProvider::new(
            "http://localhost:11434",
            Arc::new(RecordedTransport::failing(
                404,
                Vec::new(),
                r#"{"error":"model \"nope\" not found, try pulling it first"}"#,
            )),
            Arc::new(MemoryCredStore::default()),
            caps(),
        );
        let first = provider
            .stream(request(), CancellationToken::new())
            .next()
            .await
            .expect("an item");
        assert!(matches!(first, Err(ProviderError::NoSuchModel(m)) if m.contains("not found")));
    }

    #[test]
    fn a_tool_result_goes_back_as_a_tool_message() {
        let call = CallId::new();
        let req = ModelRequest::new(
            "qwen3:4b",
            Arc::from([
                Message {
                    role: MessageRole::Assistant,
                    content: vec![ContentBlock::ToolUse {
                        call,
                        name: "read".into(),
                        input: json!({ "path": "a" }),
                    }],
                },
                Message {
                    role: MessageRole::User,
                    content: vec![ContentBlock::ToolResult {
                        call,
                        outcome: orrery_proto::Outcome::ok(),
                    }],
                },
            ]),
            64,
        );
        let body = build_body(&req, &caps(), None).unwrap();
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(
            messages[0]["tool_calls"][0]["function"]["arguments"]["path"],
            "a"
        );
        assert_eq!(messages[1]["role"], "tool");
        assert_eq!(
            messages[1]["tool_name"], "read",
            "named for the call it answers"
        );
    }

    #[test]
    fn think_goes_on_the_wire_only_when_set() {
        assert_eq!(
            build_body(&request(), &caps(), Some(true)).unwrap()["think"],
            true
        );
        assert_eq!(
            build_body(&request(), &caps(), Some(false)).unwrap()["think"],
            false
        );
    }
}
