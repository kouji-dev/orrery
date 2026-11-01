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
//! **Launchers are core** (decision 0066 §3): what starts extensions cannot
//! itself be one. [`node_sdk`] is the `node` runtime a build registers: the
//! argv, a [`Launcher::vendor`](orrery_ext_api::runtime::Launcher::vendor) that
//! writes `@getorrery/ext` ([`crate::sdk`]) beside the extension, and the pipe
//! channel. [`node`] is the bare argv over stdio, for a guest that skips the SDK.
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

/// The file a node extension is started at, when its manifest does not say.
pub const NODE_ENTRY: &str = "index.mjs";

/// The node interpreter, as it is found on `PATH`.
pub const NODE: &str = "node";

/// Starting a node extension, and vendoring `@getorrery/ext` beside it.
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeRuntime;

impl Launcher for NodeRuntime {
    fn launch(&self, ctx: LaunchCtx<'_>) -> Result<Launch, String> {
        Ok(Launch::new(NODE)
            .arg(
                ctx.root
                    .join(ctx.entry.unwrap_or(NODE_ENTRY))
                    .to_string_lossy()
                    .into_owned(),
            )
            .cwd(ctx.root))
    }

    /// Write `@getorrery/ext` beside the extension, so `import … from "@getorrery/ext"`
    /// resolves with no network and no `node_modules` of the extension's own.
    fn vendor(&self, root: &std::path::Path) -> std::io::Result<()> {
        crate::sdk::vendor(root)
    }

    fn probe(&self) -> Result<(), String> {
        let status = orrery_ext_api::proc::command(NODE)
            .arg("--version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| format!("`{NODE}` did not run: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`{NODE} --version` answered {status}"))
        }
    }
}

/// The `node` runtime a build registers: [`NodeRuntime`] on the per-spawn pipe
/// (decision 0066 §4). The SDK it vendors connects to `ORRERY_EXT_ENDPOINT`, so
/// stdout is the extension's own, for logs.
#[must_use]
pub fn node_sdk() -> RuntimeDef {
    RuntimeDef::new(RuntimeKind::Node, "Node.js", Arc::new(NodeRuntime))
        .with_channel(orrery_ext_api::manifest::Channel::Pipe)
}

/// The runtimes this crate registers for itself, as a list rather than a match.
#[must_use]
pub fn defs() -> Vec<RuntimeDef> {
    vec![node_sdk(), python(), process()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::manifest::ExtensionManifest;
    use std::path::Path;

    /// The argv a node extension starts with, and the runtime it answers to.
    #[test]
    fn a_node_extension_is_started_at_its_entry() {
        let manifest = ExtensionManifest::from_toml_str(
            "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n\
             [extension]\nid = \"hello\"\nversion = \"0.1.0\"\n\n\
             [provides]\ntools = [\"greet\"]\n",
            "hello/orrery.toml",
        )
        .expect("it parses");
        let root = Path::new("/ext/hello");
        let launch = NodeRuntime
            .launch(LaunchCtx::new(&manifest.name, root, &manifest))
            .expect("it launches");
        assert_eq!(launch.program, NODE);
        assert!(launch.args[0].ends_with(NODE_ENTRY), "{:?}", launch.args);
        assert_eq!(launch.cwd.as_deref(), Some(root));
        assert!(defs().iter().any(|d| d.id == RuntimeKind::Node));
    }

    /// The vendoring step is reached through the trait, not through a name.
    #[test]
    fn vendoring_happens_through_the_launcher() {
        let dir = tempfile::tempdir().expect("a temporary extension root");
        let launcher: Arc<dyn Launcher> = Arc::new(NodeRuntime);
        launcher.vendor(dir.path()).expect("it vendors");
        assert!(
            crate::sdk::package_dir(dir.path())
                .join("src/index.mjs")
                .is_file()
        );
    }
}
