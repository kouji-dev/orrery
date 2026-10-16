//! The node runtime: how a node extension is started, and the SDK it imports.
//!
//! # Why this is not in core
//!
//! `node index.mjs` is an *implementation*, and so is `@orrery/ext`. They lived
//! in `orrery-host-rpc` as a `match` arm and a module of `include_str!`, which
//! meant the harness could not gain a Deno or a Ruby runtime without an arm of
//! its own — and nobody outside this repository can add an arm. Core keeps the
//! capability, [`Launcher`], and this crate keeps the vendor.
//!
//! What is here is exactly what core gave up:
//!
//! - [`sdk`] — `@orrery/ext`, carried in the binary and written beside an
//!   extension so a bare specifier resolves with no `npm install`.
//! - [`NodeRuntime`] — the argv (`node <root>/index.mjs`), the vendoring step
//!   and the probe, behind the one trait a runtime implements.
//!
//! Registering it is one call: [`def`] returns the [`RuntimeDef`] a host is
//! built with, and nothing about it is privileged over a stranger's.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task D.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod sdk;

use std::io;
use std::path::Path;
use std::sync::Arc;

use orrery_ext_api::manifest::RuntimeKind;
use orrery_ext_api::runtime::{Launch, LaunchCtx, Launcher, RuntimeDef};

/// The file a node extension is started at, when its manifest does not say.
///
/// The convention the SDK scaffolds. A manifest with a `[process]` table names
/// its own argv and never reaches this.
pub const ENTRY: &str = "index.mjs";

/// The interpreter, as it is found on `PATH`.
pub const PROGRAM: &str = "node";

/// Starting a node extension.
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeRuntime;

impl Launcher for NodeRuntime {
    fn launch(&self, ctx: LaunchCtx<'_>) -> Result<Launch, String> {
        Ok(Launch::new(PROGRAM)
            .arg(ctx.root.join(ctx.entry.unwrap_or(ENTRY)).to_string_lossy().into_owned())
            .cwd(ctx.root))
    }

    /// Write `@orrery/ext` beside the extension, so `import … from "@orrery/ext"`
    /// resolves with no network and no `node_modules` of the extension's own.
    fn vendor(&self, root: &Path) -> io::Result<()> {
        sdk::vendor(root)
    }

    fn probe(&self) -> Result<(), String> {
        let status = orrery_ext_api::proc::command(PROGRAM)
            .arg("--version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| format!("`{PROGRAM}` did not run: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`{PROGRAM} --version` answered {status}"))
        }
    }
}

/// The node runtime, ready to register.
#[must_use]
pub fn def() -> RuntimeDef {
    RuntimeDef::new(RuntimeKind::Node, "Node.js", Arc::new(NodeRuntime))
}

/// The shipped manifest, compiled in so the binary and the source cannot drift.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// This crate, as the loader sees it.
///
/// # Why a runtime is an extension too
///
/// `features::runtime_def` was a `match` with three hardcoded arms, added the
/// same day the rule against exactly that was written. The match had moved out
/// of `orrery-host-rpc`; it had not gone. Registering [`NodeBundle`] is what
/// finishes the move: `runtime = "node"` resolves through the registry, and so
/// does `runtime = "deno"` the moment somebody registers one.
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeBundle;

#[async_trait::async_trait]
impl orrery_ext_api::NativeExtension for NodeBundle {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-runtime-node/orrery.toml"
    }

    /// None. A runtime starts a guest; it is never offered to the model.
    fn tools(&self) -> Vec<orrery_ext_api::ToolDef> {
        Vec::new()
    }

    fn runtimes(&self) -> Vec<RuntimeDef> {
        vec![def()]
    }

    async fn call(
        &self,
        tool: &str,
        _input: serde_json::Value,
        _ctx: &orrery_ext_api::CallCtx,
    ) -> Result<orrery_proto::Outcome, orrery_ext_api::HostError> {
        Err(orrery_ext_api::HostError::NoSuchTool {
            ext: orrery_proto::ExtId::new("runtime-node").expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::manifest::ExtensionManifest;

    fn manifest() -> ExtensionManifest {
        ExtensionManifest::from_toml_str(
            "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n\
             [extension]\nid = \"hello\"\nversion = \"0.1.0\"\n\n\
             [provides]\ntools = [\"greet\"]\n",
            "hello/orrery.toml",
        )
        .expect("it parses")
    }

    /// The argv core used to hardcode, now asserted where it belongs.
    #[test]
    fn a_node_extension_is_started_at_its_entry() {
        let manifest = manifest();
        let root = Path::new("/ext/hello");
        let launch = NodeRuntime
            .launch(LaunchCtx::new(&manifest.name, root, &manifest))
            .expect("it launches");
        assert_eq!(launch.program, PROGRAM);
        assert_eq!(launch.args.len(), 1);
        assert!(launch.args[0].ends_with(ENTRY), "{:?}", launch.args);
        assert_eq!(launch.cwd.as_deref(), Some(root));
    }

    /// Registering it says `runtime = "node"` and nothing else.
    #[test]
    fn the_def_answers_to_node() {
        assert_eq!(def().id, RuntimeKind::Node);
        assert_eq!(def().id.to_string(), "node");
    }

    /// The vendoring step is reached through the trait, not through a name.
    #[test]
    fn vendoring_happens_through_the_launcher() {
        let dir = tempfile::tempdir().expect("a temporary extension root");
        let launcher: Arc<dyn Launcher> = Arc::new(NodeRuntime);
        launcher.vendor(dir.path()).expect("it vendors");
        assert!(
            sdk::package_dir(dir.path()).join("src/index.mjs").is_file(),
            "the SDK landed where node's resolver looks"
        );
    }
}
