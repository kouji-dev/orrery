//! A provider in an extension's process (plan 39 P7): the recording is read
//! through the host's broker, its events stream back as `provider/event`s in
//! order, and dropping the stream stops it. The guest is inline: `core/` names
//! no extension, not even in dev-dependencies.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt as _;
use futures_util::stream::BoxStream;
use orrery_ext_api::def::{ProviderCtx, ProviderDef, ProviderSettings, WindowSheet};
use orrery_ext_api::testing::MockBroker;
use orrery_ext_api::{
    BrokerFacade, CallCtx, HostError, NativeExtension, ReadRequest, ToolDef, wire,
};
use orrery_host_rpc::{BrokerBridge, ProviderStreams, provider_defs};
use orrery_jsonrpc::{Framing, Peer};
use orrery_proto::{Aspect, Capability, ExtId, Message, MessageRole, Outcome};
use orrery_provider::{
    AuthCtx, AuthMethod, AuthState, Capabilities, HeuristicCounter, ModelEvent, ModelRequest,
    Provider, ProviderAuth, ProviderError, TokenCounter,
};
use serde::Deserialize;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

const TOOL_CALL: &str = include_str!("../../../../clients/conformance/streams/tool-call.jsonl");
const NEVER_ENDS: &str = include_str!("../../../../clients/conformance/streams/never-ends.jsonl");

const MANIFEST: &str = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "fixture"
version = "0.1.0"

[provides]
providers = ["fixture"]
"#;

const WINDOW: u64 = 200_000;
const CAPS: Capabilities = Capabilities {
    tools: true,
    images: true,
    cache: true,
    max_context: WINDOW,
    max_output: 64_000,
};
const CHUNK: u64 = 1 << 20;
const KEY_VARS: &[orrery_proto::AuthVar] = &[orrery_proto::AuthVar::secret("FIXTURE_API_KEY")];

/// Replays a `.jsonl` recording: one `ModelEvent` per line, each after its
/// `delay_ms`, the file read through the broker the host grants.
struct Recorded {
    path: String,
    broker: Arc<dyn BrokerFacade>,
}

#[derive(Deserialize)]
struct Pace {
    #[serde(default)]
    delay_ms: u64,
}

async fn read_all(broker: &dyn BrokerFacade, path: &str) -> Result<String, ProviderError> {
    let mut bytes = Vec::new();
    loop {
        let chunk = broker
            .read(ReadRequest::new(path, CHUNK).at(bytes.len() as u64))
            .await
            .map_err(|e| ProviderError::BadRequest(format!("cannot read fixture `{path}`: {e}")))?;
        let done = chunk.eof || chunk.bytes.is_empty();
        bytes.extend(chunk.bytes);
        if done {
            break;
        }
    }
    String::from_utf8(bytes)
        .map_err(|e| ProviderError::BadRequest(format!("fixture `{path}` is not UTF-8: {e}")))
}

fn parse(text: &str) -> Result<Vec<(u64, ModelEvent)>, ProviderError> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let bad = |e: serde_json::Error| ProviderError::BadRequest(e.to_string());
            Ok((
                serde_json::from_str::<Pace>(l).map_err(bad)?.delay_ms,
                serde_json::from_str(l).map_err(bad)?,
            ))
        })
        .collect()
}

impl Provider for Recorded {
    fn id(&self) -> &str {
        "fixture"
    }

    fn capabilities(&self) -> &Capabilities {
        &CAPS
    }

    fn stream(
        &self,
        _req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let (path, broker) = (self.path.clone(), self.broker.clone());
        futures_util::stream::once(async move { parse(&read_all(&*broker, &path).await?) })
            .flat_map(move |lines| match lines {
                Ok(lines) => futures_util::stream::unfold((lines.into_iter(), cancel.clone()), |(mut lines, cancel)| async move {
                    let (delay, event) = lines.next()?;
                    tokio::select! {
                        () = tokio::time::sleep(Duration::from_millis(delay)) => Some((Ok(event), (lines, cancel))),
                        () = cancel.cancelled() => None,
                    }
                })
                .boxed(),
                Err(e) => futures_util::stream::iter([Err(e)]).boxed(),
            })
            .boxed()
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        Arc::new(HeuristicCounter::default())
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        Arc::new(NoAuth)
    }

    fn models(&self) -> orrery_provider::ModelList {
        Box::pin(async { Ok(Some(vec![orrery_provider::ModelInfo::new("replay")])) })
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

/// The guest: one provider, `fixture`, that replays the file its settings name.
struct Guest;

#[async_trait]
impl NativeExtension for Guest {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn providers(&self) -> Vec<ProviderDef> {
        vec![
            ProviderDef::new(
                "fixture",
                "A recorded stream, replayed",
                Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
                    let path = settings
                        .get("path")
                        .ok_or_else(|| ProviderError::BadRequest("no path".into()))?;
                    let broker = ctx.broker().ok_or_else(|| {
                        ProviderError::BadRequest("the host grants no broker".into())
                    })?;
                    Ok(Arc::new(Recorded {
                        path: path.to_owned(),
                        broker,
                    }) as Arc<dyn Provider>)
                }),
            )
            .with_capabilities(CAPS)
            .with_vars(KEY_VARS)
            .with_auth(Arc::new(|_: &ProviderSettings, _: &ProviderCtx| {
                Arc::new(NoAuth) as Arc<dyn ProviderAuth>
            }))
            .with_windows(
                WindowSheet::from("the recording's own capabilities", "").with("fixture", WINDOW),
            ),
        ]
    }

    async fn call(&self, tool: &str, _: Value, _: &CallCtx) -> Result<Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: ExtId::new("fixture").unwrap(),
            tool: tool.to_owned(),
        })
    }
}

/// The guest's providers as the host registers them, the guest served by the
/// SDK on the other end of a pipe, its broker holding `files`.
async fn start(files: &[(&str, &str)]) -> (Vec<ProviderDef>, Arc<MockBroker>) {
    let ext = ExtId::new("fixture").unwrap();
    let broker = Arc::new(MockBroker::new(vec![Capability {
        aspect: Aspect::Read,
        scope: vec![],
    }]));
    for (path, text) in files {
        broker.add_file(*path, text.as_bytes().to_vec());
    }
    let streams = ProviderStreams::new();
    let bridge =
        BrokerBridge::new(ext.clone(), broker.clone()).with_provider_streams(streams.clone());
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let (br, bw) = tokio::io::split(b);
    let host = Peer::spawn(ar, aw, Framing::ContentLength, Arc::new(bridge));
    tokio::spawn(orrery_ext_sdk::serve_on(Arc::new(Guest), br, bw, None));

    let loaded = host
        .call(
            wire::LOAD,
            serde_json::json!({ "config": {} }),
            &CancellationToken::new(),
        )
        .await
        .expect("it loads");
    let loaded: wire::LoadReply = serde_json::from_value(loaded).unwrap();
    assert_eq!(
        loaded
            .providers
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["fixture"]
    );
    (
        provider_defs(&ext, Arc::new(host), streams, &loaded.providers),
        broker,
    )
}

fn build(def: &ProviderDef, path: &str) -> Arc<dyn Provider> {
    let ctx = ProviderCtx::new(Arc::new(orrery_ext_api::MemoryCredStore::default()));
    (def.build)(&ProviderSettings::new().with("path", path), &ctx).expect("it builds")
}

fn request() -> ModelRequest {
    ModelRequest::new(
        "fixture",
        Arc::from(vec![Message::text(MessageRole::User, "hi")]),
        64,
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_fixture_streams_a_recorded_turn_in_order() {
    let (defs, broker) = start(&[("turns/tool-call.jsonl", TOOL_CALL)]).await;
    assert_eq!(
        defs[0].capabilities,
        Some(CAPS),
        "capabilities crossed as data"
    );
    assert_eq!(
        defs[0].windows.models.len(),
        1,
        "its window sheet crossed as data"
    );
    let provider = build(&defs[0], "turns/tool-call.jsonl");
    assert_eq!(*provider.capabilities(), CAPS);

    let got: Vec<ModelEvent> = tokio::time::timeout(
        Duration::from_secs(5),
        provider
            .stream(request(), CancellationToken::new())
            .map(|e| e.expect("no error"))
            .collect::<Vec<_>>(),
    )
    .await
    .expect("it ends");
    let want: Vec<ModelEvent> = TOOL_CALL
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(got, want, "every recorded event, in order");
    assert!(
        !broker.recorded().is_empty(),
        "the recording was read through the host's broker"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_missing_recording_is_the_providers_error() {
    let (defs, _) = start(&[]).await;
    let provider = build(&defs[0], "nowhere.jsonl");
    let got: Vec<_> = provider
        .stream(request(), CancellationToken::new())
        .collect()
        .await;
    assert!(
        matches!(got.as_slice(), [Err(ProviderError::BadRequest(_))]),
        "{got:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelling_mid_stream_stops_it() {
    let (defs, _) = start(&[("never-ends.jsonl", NEVER_ENDS)]).await;
    let provider = build(&defs[0], "never-ends.jsonl");
    let cancel = CancellationToken::new();
    let mut stream = provider.stream(request(), cancel.clone());

    let first = tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .expect("an event arrives");
    assert!(
        matches!(first, Some(Ok(ModelEvent::Started { .. }))),
        "{first:?}"
    );
    cancel.cancel();
    let rest = tokio::time::timeout(Duration::from_secs(5), stream.collect::<Vec<_>>())
        .await
        .expect("a cancelled stream ends at once, not after the recording's hour-long pause");
    assert!(
        rest.len() <= 1,
        "at most the event already on its way: {rest:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn its_models_are_listed_over_the_wire() {
    let (defs, _) = start(&[]).await;
    let provider = build(&defs[0], "unused.jsonl");
    let models = tokio::time::timeout(Duration::from_secs(5), provider.models())
        .await
        .expect("it answers");
    assert_eq!(
        models,
        Ok(Some(vec![orrery_provider::ModelInfo::new("replay")]))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_declared_key_is_kept_and_checked_on_the_host() {
    use orrery_ext_api::creds::CredStore as _;
    let (defs, _) = start(&[]).await;
    let store = Arc::new(orrery_ext_api::MemoryCredStore::default());
    let ctx = ProviderCtx::new(store.clone());
    let auth =
        (defs[0].auth.clone().expect("a login: it declared a key"))(&ProviderSettings::new(), &ctx);
    match auth.state().await {
        Ok(AuthState::NeedsLogin { reason }) => {
            assert!(reason.contains("FIXTURE_API_KEY"), "{reason}")
        }
        other => panic!("a required key that is missing is a login to do: {other:?}"),
    }
    store.put("fixture", "not-a-real-key").await.unwrap();
    assert!(matches!(auth.state().await, Ok(AuthState::Ready { .. })));
}
