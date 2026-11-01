//! Providers served from a process (plan 39 P7): the host's `RpcProvider`
//! streams over an in-memory pipe, each `ModelEvent` a `provider/event` the
//! host's `BrokerBridge` routes back to the stream, and a dropped stream is a
//! `$/cancel` the guest's provider sees.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use futures_util::StreamExt as _;
use orrery_ext_api::def::{ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::testing::MockBroker;
use orrery_ext_api::wire;
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_host_rpc::{BrokerBridge, ProviderStreams, provider_defs};
use orrery_jsonrpc::{Framing, Peer};
use orrery_proto::{ExtId, Message, MessageRole, Outcome};
use orrery_provider::{
    AuthCtx, AuthMethod, AuthState, Capabilities, HeuristicCounter, ModelEvent, ModelRequest,
    Provider, ProviderAuth, ProviderError, StopReason, TokenCounter,
};
use serde_json::Value;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const MANIFEST: &str = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "scripted"
version = "0.1.0"

[provides]
providers = ["scripted"]
"#;

const CAPS: Capabilities = Capabilities {
    tools: true,
    images: false,
    cache: false,
    max_context: 1000,
    max_output: 100,
};

/// Says each word of its `words` setting as a text delta, then `done`. With
/// `hang`, says the first word and waits on its cancel, then notifies.
struct Scripted {
    words: Vec<String>,
    hang: bool,
    stopped: Arc<Notify>,
}

impl Provider for Scripted {
    fn id(&self) -> &str {
        "scripted"
    }

    fn capabilities(&self) -> &Capabilities {
        &CAPS
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        assert_eq!(req.model, "m1", "the request crossed whole");
        let mut events: Vec<_> = self
            .words
            .iter()
            .map(|w| Ok(ModelEvent::TextDelta { text: w.clone() }))
            .collect();
        if self.hang {
            let stopped = self.stopped.clone();
            let first = events.remove(0);
            let hang = futures_util::stream::once(async move {
                cancel.cancelled().await;
                stopped.notify_one();
                Err(ProviderError::Connection("cancelled".into()))
            });
            return futures_util::stream::iter([first]).chain(hang).boxed();
        }
        events.push(Ok(ModelEvent::Done {
            stop: StopReason::EndTurn,
        }));
        futures_util::stream::iter(events).boxed()
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        Arc::new(HeuristicCounter::default())
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        Arc::new(NoAuth)
    }
}

struct NoAuth;

#[async_trait]
impl ProviderAuth for NoAuth {
    fn methods(&self) -> &[AuthMethod] {
        &[]
    }
    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }
    async fn login(&self, _: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }
    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }
    async fn logout(&self) -> Result<(), ProviderError> {
        Ok(())
    }
}

struct Ext {
    stopped: Arc<Notify>,
}

#[async_trait]
impl NativeExtension for Ext {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn providers(&self) -> Vec<ProviderDef> {
        let stopped = self.stopped.clone();
        vec![
            ProviderDef::new(
                "scripted",
                "says its words",
                Arc::new(move |settings: &ProviderSettings, _: &ProviderCtx| {
                    let words = settings
                        .get("words")
                        .ok_or_else(|| ProviderError::BadRequest("no words".into()))?;
                    Ok(Arc::new(Scripted {
                        words: words.split(' ').map(str::to_owned).collect(),
                        hang: settings.get("hang").is_some(),
                        stopped: stopped.clone(),
                    }) as Arc<dyn Provider>)
                }),
            )
            .with_capabilities(CAPS),
        ]
    }

    async fn call(&self, tool: &str, _: Value, _: &CallCtx) -> Result<Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: ExtId::new("scripted").unwrap(),
            tool: tool.to_owned(),
        })
    }
}

/// The guest's providers as the host registers them, the guest serving them
/// on the other end of a pipe.
async fn start(stopped: Arc<Notify>) -> Vec<ProviderDef> {
    let ext = ExtId::new("scripted").unwrap();
    let streams = ProviderStreams::new();
    let bridge = BrokerBridge::new(ext.clone(), Arc::new(MockBroker::new(Vec::new())))
        .with_provider_streams(streams.clone());
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let (br, bw) = tokio::io::split(b);
    let host = Peer::spawn(ar, aw, Framing::ContentLength, Arc::new(bridge));
    tokio::spawn(orrery_ext_sdk::serve_on(
        Arc::new(Ext { stopped }),
        br,
        bw,
        None,
    ));

    let loaded = host
        .call(
            wire::LOAD,
            serde_json::json!({ "config": {} }),
            &CancellationToken::new(),
        )
        .await
        .expect("it loads");
    let loaded: wire::LoadReply = serde_json::from_value(loaded).unwrap();
    assert_eq!(loaded.providers.len(), 1, "ext/load lists the provider");
    assert_eq!(
        loaded.providers[0].capabilities,
        Some(CAPS),
        "its capabilities cross as data"
    );
    provider_defs(&ext, Arc::new(host), streams, &loaded.providers)
}

fn request() -> ModelRequest {
    ModelRequest::new(
        "m1",
        Arc::from(vec![Message::text(MessageRole::User, "hi")]),
        64,
    )
}

fn ctx() -> ProviderCtx {
    ProviderCtx::new(Arc::new(orrery_ext_api::MemoryCredStore::default()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_provider_streams_its_events_in_order() {
    let defs = start(Arc::default()).await;
    let settings = ProviderSettings::new().with("words", "one two three four five");
    let provider = (defs[0].build)(&settings, &ctx()).expect("it builds");
    assert_eq!(*provider.capabilities(), CAPS);

    let events: Vec<_> = tokio::time::timeout(
        Duration::from_secs(5),
        provider
            .stream(request(), CancellationToken::new())
            .collect::<Vec<_>>(),
    )
    .await
    .expect("it ends");
    let events: Vec<_> = events.into_iter().map(|e| e.expect("no error")).collect();
    let mut want: Vec<_> = ["one", "two", "three", "four", "five"]
        .iter()
        .map(|w| ModelEvent::TextDelta {
            text: (*w).to_owned(),
        })
        .collect();
    want.push(ModelEvent::Done {
        stop: StopReason::EndTurn,
    });
    assert_eq!(events, want);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_failure_reaches_the_host_as_the_providers_error() {
    let defs = start(Arc::default()).await;
    let provider =
        (defs[0].build)(&ProviderSettings::new(), &ctx()).expect("the host's half always builds");
    let events: Vec<_> = provider
        .stream(request(), CancellationToken::new())
        .collect()
        .await;
    assert_eq!(
        events,
        vec![Err(ProviderError::BadRequest("no words".into()))]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_a_stream_cancels_it_in_the_guest() {
    let stopped = Arc::new(Notify::new());
    let defs = start(stopped.clone()).await;
    let settings = ProviderSettings::new()
        .with("words", "first second")
        .with("hang", "1");
    let provider = (defs[0].build)(&settings, &ctx()).expect("it builds");

    let mut stream = provider.stream(request(), CancellationToken::new());
    let first = tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .expect("an event arrives");
    assert_eq!(
        first,
        Some(Ok(ModelEvent::TextDelta {
            text: "first".into()
        }))
    );
    drop(stream);

    tokio::time::timeout(Duration::from_secs(5), stopped.notified())
        .await
        .expect("the guest's provider saw the cancel");
}
