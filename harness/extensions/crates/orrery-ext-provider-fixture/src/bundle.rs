//! What this crate contributes, through the same door a stranger's provider
//! goes through.
//!
//! # Why the fixture is registered at all
//!
//! It opens no socket and wants no key. `orrery` links it no more (decision
//! 0066 §1): `--provider fixture:<path>` reaches this crate's process, shipped
//! beside the binary. The host reads the streams a person named on the command
//! line and hands them over as [`RECORDED`]; a `path` set in configuration is
//! read through the broker, under the manifest's grant.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B3.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{BuildProvider, ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_provider::{Provider, ProviderError};

/// The id configuration names, which is also this extension's own.
pub const ID: &str = "fixture";

/// The settings key naming the stream to replay.
pub const PATH: &str = "path";

/// The settings key carrying the streams themselves, one per pass, the last
/// repeating: a JSON array of `[path, text]`. Set by the host for
/// `--provider fixture:<path>`, which the person named and the host read.
pub const RECORDED: &str = "recorded";

/// The shipped manifest, compiled in so the binary and the source cannot drift.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fixtures;

#[async_trait]
impl NativeExtension for Fixtures {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-provider-fixture/orrery.toml"
    }

    /// None. A provider is never offered to the model as a tool.
    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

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

/// One stream, replayed. No key, no network.
#[must_use]
pub fn def() -> ProviderDef {
    ProviderDef::new(ID, "A recorded stream, replayed", build())
        .with_form("<path-to.jsonl>")
        .with_capabilities(crate::CAPABILITIES)
        .with_windows(
            orrery_ext_api::def::WindowSheet::from("the recording's own capabilities", "")
                .with(ID, crate::WINDOW),
        )
}

fn build() -> BuildProvider {
    Arc::new(|settings: &ProviderSettings, ctx: &ProviderCtx| {
        if let Some(json) = settings.get(RECORDED) {
            let pairs: Vec<(String, String)> = serde_json::from_str(json).map_err(|e| {
                ProviderError::BadRequest(format!(
                    "`{RECORDED}` is not a list of [path, text]: {e}"
                ))
            })?;
            let passes = pairs
                .iter()
                .map(|(path, text)| crate::FixtureProvider::parse(std::path::Path::new(path), text))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| ProviderError::BadRequest(e.to_string()))?;
            if passes.is_empty() {
                return Err(ProviderError::BadRequest(
                    "a fixture provider needs at least one stream".to_owned(),
                ));
            }
            return Ok(Arc::new(Recorded {
                passes,
                next: std::sync::atomic::AtomicUsize::new(0),
            }) as Arc<dyn Provider>);
        }
        let Some(path) = settings.get(PATH) else {
            return Err(ProviderError::BadRequest(
                "a fixture provider needs a stream: `--provider fixture:<path-to.jsonl>`"
                    .to_owned(),
            ));
        };
        // In its own process the host's broker reads the file, under its grant.
        if let Some(broker) = ctx.broker() {
            return Ok(Arc::new(Brokered {
                path: path.into(),
                broker,
            }) as Arc<dyn Provider>);
        }
        // Linked in (`orrery-harness`'s in-process tests only): one stream, std::fs.
        crate::FixtureProvider::load(std::path::Path::new(path))
            .map(|p| Arc::new(p) as Arc<dyn Provider>)
            .map_err(|e| ProviderError::BadRequest(e.to_string()))
    })
}

/// Streams handed over whole, one per pass, the last repeating.
struct Recorded {
    passes: Vec<crate::FixtureProvider>,
    next: std::sync::atomic::AtomicUsize,
}

impl Provider for Recorded {
    fn id(&self) -> &str {
        ID
    }

    fn capabilities(&self) -> &orrery_provider::Capabilities {
        self.passes[0].capabilities()
    }

    fn stream(
        &self,
        req: orrery_provider::ModelRequest,
        cancel: tokio_util::sync::CancellationToken,
    ) -> futures_core::stream::BoxStream<'static, Result<orrery_provider::ModelEvent, ProviderError>>
    {
        let i = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.passes[i.min(self.passes.len() - 1)].stream(req, cancel)
    }

    fn counter(&self) -> Arc<dyn orrery_provider::TokenCounter> {
        self.passes[0].counter()
    }

    fn auth(&self) -> Arc<dyn orrery_provider::ProviderAuth> {
        Arc::new(crate::NoAuth)
    }
}

/// The fixture in its own process: the stream is read through the broker
/// when it is asked for, then replayed.
struct Brokered {
    path: std::path::PathBuf,
    broker: Arc<dyn orrery_ext_api::BrokerFacade>,
}

/// The most one broker read asks for.
const CHUNK: u64 = 1 << 20;

async fn read_all(
    broker: &dyn orrery_ext_api::BrokerFacade,
    path: &std::path::Path,
) -> Result<String, ProviderError> {
    let mut bytes = Vec::new();
    loop {
        let chunk = broker
            .read(orrery_ext_api::ReadRequest::new(path, CHUNK).at(bytes.len() as u64))
            .await
            .map_err(|e| {
                ProviderError::BadRequest(format!("cannot read fixture `{}`: {e}", path.display()))
            })?;
        let done = chunk.eof || chunk.bytes.is_empty();
        bytes.extend(chunk.bytes);
        if done {
            break;
        }
    }
    String::from_utf8(bytes).map_err(|e| {
        ProviderError::BadRequest(format!("fixture `{}` is not UTF-8: {e}", path.display()))
    })
}

impl Provider for Brokered {
    fn id(&self) -> &str {
        ID
    }

    fn capabilities(&self) -> &orrery_provider::Capabilities {
        &crate::CAPABILITIES
    }

    fn stream(
        &self,
        req: orrery_provider::ModelRequest,
        cancel: tokio_util::sync::CancellationToken,
    ) -> futures_core::stream::BoxStream<'static, Result<orrery_provider::ModelEvent, ProviderError>>
    {
        use futures_util::StreamExt as _;
        let (path, broker) = (self.path.clone(), self.broker.clone());
        futures_util::stream::once(async move {
            let text = read_all(&*broker, &path).await?;
            crate::FixtureProvider::parse(&path, &text)
                .map_err(|e| ProviderError::BadRequest(e.to_string()))
        })
        .flat_map(move |loaded| match loaded {
            Ok(fixture) => fixture.stream(req.clone(), cancel.clone()),
            Err(e) => futures_util::stream::iter([Err(e)]).boxed(),
        })
        .boxed()
    }

    fn counter(&self) -> Arc<dyn orrery_provider::TokenCounter> {
        Arc::new(orrery_provider::HeuristicCounter::new())
    }

    fn auth(&self) -> Arc<dyn orrery_provider::ProviderAuth> {
        Arc::new(crate::NoAuth)
    }
}
