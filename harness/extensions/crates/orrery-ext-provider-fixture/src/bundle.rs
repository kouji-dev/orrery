//! What this crate contributes, through the same door a stranger's provider
//! goes through.
//!
//! # Why the fixture is registered at all
//!
//! It opens no socket and wants no key, so `ProviderChoice::Fixture` stays: the
//! suite must not need the extension host to be up in order to replay a
//! committed stream. But its manifest has always said `providers = ["fixture"]`,
//! and once a manifest is *held* to what it declares, a bundle that promises a
//! provider and hands one over is the only honest shape. So it hands one over,
//! and `--provider fixture:<path>` reaches it either way.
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
        .with_windows(
            orrery_ext_api::def::WindowSheet::from("the recording's own capabilities", "")
                .with(ID, crate::WINDOW),
        )
}

fn build() -> BuildProvider {
    Arc::new(|settings: &ProviderSettings, _ctx: &ProviderCtx| {
        let Some(path) = settings.get(PATH) else {
            return Err(ProviderError::BadRequest(
                "a fixture provider needs a stream: `--provider fixture:<path-to.jsonl>`"
                    .to_owned(),
            ));
        };
        crate::FixtureProvider::load(std::path::Path::new(path))
            .map(|p| Arc::new(p) as Arc<dyn Provider>)
            .map_err(|e| ProviderError::BadRequest(e.to_string()))
    })
}
