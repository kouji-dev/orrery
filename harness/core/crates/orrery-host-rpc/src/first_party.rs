//! The runtimes this build registers for itself.
//!
//! # Why these are here and not privileged
//!
//! `node` and `python` used to be a `match` in [`RpcHost::argv`](crate::RpcHost):
//! two arms that turned a [`RuntimeKind`] into an interpreter and an entry
//! point, and a third that refused everything else. The refusal was the bug —
//! a Deno or Ruby extension host had no way in that did not involve editing
//! this crate.
//!
//! Each of these is now an ordinary [`RuntimeDef`], built from the same
//! [`DeclaredRuntime`] a stranger writes in a `[runtime]` table, and handed to
//! [`RpcHost::with`](crate::RpcHost::with) by the same door. `runtime = "node"`
//! resolves through the registry exactly as `runtime = "deno"` does; the only
//! difference is who wrote the row.
//!
//! **The SDK is not here.** `@orrery/ext` and the vendoring step moved to
//! `orrery-ext-runtime-node`, which registers a `node` [`RuntimeDef`] with a
//! [`Launcher::vendor`](orrery_ext_api::runtime::Launcher::vendor) that writes
//! it. [`node`] below is the argv and nothing more: a build that wants the SDK
//! vendored registers that crate's def instead of this one.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task D.

use std::sync::Arc;

use orrery_ext_api::manifest::RuntimeKind;
use orrery_ext_api::runtime::{DeclaredRuntime, Launch, LaunchCtx, Launcher, RuntimeDef};

/// `node <root>/index.mjs`, the convention the SDK scaffolds.
#[must_use]
pub fn node() -> RuntimeDef {
    DeclaredRuntime::new(RuntimeKind::Node, "node")
        .entry("index.mjs")
        .args(["{entry}"])
        .with_probe(["node", "--version"])
        .into_def("Node.js")
}

/// `python <root>/main.py`, the same convention one language over.
#[must_use]
pub fn python() -> RuntimeDef {
    DeclaredRuntime::new(RuntimeKind::Python, "python")
        .entry("main.py")
        .args(["{entry}"])
        .with_probe(["python", "--version"])
        .into_def("Python")
}

/// A child process whose argv is entirely the manifest's business.
///
/// `runtime = "process"` is the case where nothing is implied: the extension's
/// `[process]` table names the program, and this launcher exists only to say so
/// when the table is missing.
#[must_use]
pub fn process() -> RuntimeDef {
    RuntimeDef::new(
        RuntimeKind::Process,
        "Child process",
        Arc::new(NeedsProcessTable),
    )
}

/// A runtime that implies no argv at all.
///
/// Its whole job is the error. `runtime = "process"` with no `[process]` table
/// is caught by the manifest parser, so this is the second line: a runtime
/// registered without a launcher of its own, asked to start something.
#[derive(Clone, Copy, Debug, Default)]
pub struct NeedsProcessTable;

impl Launcher for NeedsProcessTable {
    fn launch(&self, ctx: LaunchCtx<'_>) -> Result<Launch, String> {
        Err(format!(
            "a `{runtime}` extension needs a [process] table naming the command to run",
            runtime = ctx.manifest.runtime
        ))
    }
}

/// The runtimes this crate registers for itself, as a list rather than a match.
///
/// **`node` is deliberately absent.** `orrery-ext-runtime-node` registers one
/// whose [`Launcher::vendor`] writes `@orrery/ext` beside the extension, and a
/// fallback here would silently shadow it in a build where that crate is
/// linked — which is the regression wave 1 found: the node tests passed only
/// because `node_modules` was already on disk. A build with no node runtime
/// registered has no node runtime, and says so.
///
/// [`Launcher::vendor`]: orrery_ext_api::runtime::Launcher::vendor
#[must_use]
pub fn defs() -> Vec<RuntimeDef> {
    vec![python(), process()]
}
