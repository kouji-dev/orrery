//! What every test here shares: a provider over recorded bytes, and a
//! transport that remembers what it was asked. No socket is opened anywhere.

#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use futures_core::stream::BoxStream;
use futures_util::StreamExt;
use orrery_ext_api::{CredStore, MemoryCredStore};
use orrery_ext_provider_gemini::{BASE_URL, GeminiProvider};
use orrery_openai_wire::transport::{ChatTransport, HttpEvent, HttpRequest, RecordedTransport};
use orrery_proto::{Message, MessageRole};
use orrery_provider::{ModelEvent, ModelRequest, Provider, ProviderError};
use tokio_util::sync::CancellationToken;

/// A key nobody could use: the tests never leave the process.
pub const KEY: &str = "test-key-not-real";

pub fn fixture(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Records every request, and replays one body for all of them.
pub struct Seen {
    pub inner: RecordedTransport,
    pub asked: Mutex<Vec<(&'static str, HttpRequest)>>,
}

impl Seen {
    pub fn new(inner: RecordedTransport) -> Arc<Self> {
        Arc::new(Self {
            inner,
            asked: Mutex::new(Vec::new()),
        })
    }

    pub fn asked(&self) -> Vec<(&'static str, HttpRequest)> {
        self.asked.lock().unwrap().clone()
    }
}

impl ChatTransport for Seen {
    fn send(
        &self,
        req: HttpRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<HttpEvent, ProviderError>> {
        self.asked.lock().unwrap().push(("POST", req.clone()));
        self.inner.send(req, cancel)
    }

    fn get(
        &self,
        req: HttpRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<HttpEvent, ProviderError>> {
        self.asked.lock().unwrap().push(("GET", req.clone()));
        self.inner.send(req, cancel)
    }
}

pub async fn store_with_key() -> Arc<dyn CredStore> {
    let store = MemoryCredStore::default();
    store.put("gemini", KEY).await.expect("put");
    Arc::new(store)
}

pub async fn provider(transport: Arc<dyn ChatTransport>) -> GeminiProvider {
    GeminiProvider::new(BASE_URL, transport, store_with_key().await)
}

pub fn request(model: &str) -> ModelRequest {
    ModelRequest::new(
        model,
        Arc::from([Message::text(MessageRole::User, "hello")]),
        1024,
    )
}

pub async fn drain(
    provider: &GeminiProvider,
    req: ModelRequest,
) -> Vec<Result<ModelEvent, ProviderError>> {
    provider
        .stream(req, CancellationToken::new())
        .collect()
        .await
}

pub async fn events(provider: &GeminiProvider, req: ModelRequest) -> Vec<ModelEvent> {
    drain(provider, req)
        .await
        .into_iter()
        .map(|e| e.unwrap_or_else(|e| panic!("{e}")))
        .collect()
}

pub fn text_of(events: &[ModelEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

pub fn thinking_of(events: &[ModelEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::ThinkingDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}
