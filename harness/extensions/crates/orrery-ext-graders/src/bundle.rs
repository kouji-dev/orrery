//! What this crate contributes, and how it stopped being wired by hand.
//!
//! # Found by a test, not by a review
//!
//! `wires_not_encodes` was written to catch a facade that *encodes* an
//! extension rather than *wiring* one, and the first thing it found was this
//! crate: `orrery_ext_graders::graders(..)` names no vendor and lives in the
//! one crate allowed to name an extension, so neither existing guard could see
//! it, and graders sat wired-by-hand through four plans. `[provides]` had
//! accepted `graders = [...]` the whole time and nothing read it.
//!
//! So the three graders are contributed the way a provider is: declared in the
//! manifest, handed over through [`NativeExtension::graders`], and resolved by
//! a registry that has never heard of this crate.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B3.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{GraderCtx, GraderDef};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_grader::Grader;

/// The shipped manifest, compiled in so the binary and the source cannot drift.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// This crate, as the loader sees it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Graders;

#[async_trait]
impl NativeExtension for Graders {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-graders/orrery.toml"
    }

    /// None. A grader scores a case; it is never offered to the model.
    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn graders(&self) -> Vec<GraderDef> {
        defs()
    }

    async fn call(
        &self,
        tool: &str,
        _input: serde_json::Value,
        _ctx: &CallCtx,
    ) -> Result<orrery_proto::Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: orrery_proto::ExtId::new("graders").expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

/// Every grader this extension provides, under the ids a suite file names.
///
/// The judge is optional because a judge costs money: a harness with no
/// provider bound for grading gets the two free graders rather than a failure
/// at load time. That is what a `None` from a [`GraderDef::build`] means.
#[must_use]
pub fn defs() -> Vec<GraderDef> {
    vec![
        GraderDef::new(
            "assertion",
            "Declared checks on files, diffs and tool calls",
            Arc::new(|ctx: &GraderCtx| {
                let mut grader = crate::AssertionGrader::new(ctx.broker());
                if let Some(store) = ctx.store() {
                    grader = grader.with_transcript(store);
                }
                Some(Arc::new(grader) as Arc<dyn Grader>)
            }),
        ),
        GraderDef::new(
            "command",
            "The exit code of a suite's own script",
            Arc::new(|ctx: &GraderCtx| {
                Some(Arc::new(crate::CommandGrader::new(ctx.broker())) as Arc<dyn Grader>)
            }),
        ),
        GraderDef::new(
            "model",
            "A judge model with a rubric, with its own cost counted",
            Arc::new(|ctx: &GraderCtx| {
                let (provider, model) = ctx.judge()?;
                Some(Arc::new(crate::ModelGrader::new(provider, model)) as Arc<dyn Grader>)
            }),
        ),
    ]
}
