//! A runtime, as whoever built it **declares** it rather than as core enumerates it.
//!
//! # What this replaces
//!
//! `RuntimeKind` was a closed list of five, and `orrery-host-rpc` held a `match`
//! that turned two of them into an interpreter and an entry point:
//! `Node => node index.mjs`, `Python => python main.py`. A Deno, Ruby or JVM
//! extension host could not exist without an arm in that match, and a person
//! outside this repository cannot add one. Theirs was always the runtime the
//! match had no arm for.
//!
//! A [`RuntimeDef`] moves the argv to the crate that knows it. Core keeps the
//! *capability* — "something that can start an extension" — and learns nothing
//! about who implements it.
//!
//! # Three tiers, one trait
//!
//! - A first-party runtime is a [`RuntimeDef`] whose [`Launcher`] is a Rust type
//!   in its own crate, so it can vendor an SDK and probe for its interpreter.
//! - A third-party runtime is exactly the same thing, registered the same way.
//! - A [`DeclaredRuntime`] is the zero-Rust tier: a `[runtime]` table, no crate,
//!   no compiler. Enough to wrap an interpreter that is already on the machine.
//!
//! # A `[runtime]` table is argv from configuration
//!
//! This is the one genuinely dangerous part of task D, and it is answered by
//! refusing to be clever. [`DeclaredRuntime`] builds an **argv** — a program and
//! a list of arguments handed to the OS with no shell between them. There is no
//! `sh -c`, no word splitting, no globbing, no environment interpolation, and no
//! backticks. Exactly two placeholders expand, `{root}` and `{entry}`, and a
//! placeholder that is neither is a **refusal** rather than a literal, so a typo
//! cannot quietly become part of a command line.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task D.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::manifest::{Channel, ExtensionManifest, RuntimeKind};
use orrery_proto::ExtId;

/// One child process, as an argv.
///
/// Deliberately not a `std::process::Command`: this crate is published and an
/// extension author must be able to *assert* what their launcher produces. A
/// `Command` can only be executed, not compared.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    /// The program. Absolute, relative to the extension root, or a name on
    /// `PATH` — it is passed to the OS as written.
    pub program: String,
    /// Its arguments, already expanded. One element per argument: the OS never
    /// splits these, and neither does anything here.
    pub args: Vec<String>,
    /// Extra environment for the child, on top of what the broker allows.
    pub env: BTreeMap<String, String>,
    /// The working directory. `None` means "inherit", which is almost never
    /// what an extension wants.
    pub cwd: Option<PathBuf>,
}

impl Launch {
    /// A launch of `program` with no arguments.
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            ..Self::default()
        }
    }

    /// Add one argument.
    #[must_use]
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Add several arguments, in order.
    #[must_use]
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Set one environment variable.
    #[must_use]
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    /// Set several environment variables.
    #[must_use]
    pub fn envs<I, K, V>(mut self, vars: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.env
            .extend(vars.into_iter().map(|(k, v)| (k.into(), v.into())));
        self
    }

    /// Run the child in this directory.
    #[must_use]
    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cwd = Some(dir.into());
        self
    }
}

/// What a [`Launcher`] is told about the extension it is starting.
///
/// Borrowed, not owned: a launcher reads the manifest and the root and produces
/// an argv. It is not given anything it could write through.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct LaunchCtx<'a> {
    /// Whose extension this is.
    pub ext: &'a ExtId,
    /// Where its files are. `{root}` expands to this.
    pub root: &'a Path,
    /// What it declared.
    pub manifest: &'a ExtensionManifest,
    /// Start this file instead of the runtime's default entry: a client's
    /// `entry` (decision 0037 §1).
    pub entry: Option<&'a str>,
}

impl<'a> LaunchCtx<'a> {
    /// Everything a launcher gets.
    #[must_use]
    pub fn new(ext: &'a ExtId, root: &'a Path, manifest: &'a ExtensionManifest) -> Self {
        Self {
            ext,
            root,
            manifest,
            entry: None,
        }
    }

    /// Start `entry` (relative to the root) rather than the default.
    #[must_use]
    pub fn with_entry(mut self, entry: &'a str) -> Self {
        self.entry = Some(entry);
        self
    }
}

/// How one runtime starts an extension.
///
/// The two defaulted methods are defaulted so that a launcher which only knows
/// an argv — the common case — writes one method. A defaulted trait method is
/// the established non-breaking addition in this crate; see
/// [`BrokerFacade`](crate::broker::BrokerFacade).
pub trait Launcher: Send + Sync + std::fmt::Debug {
    /// The argv that starts this extension.
    ///
    /// # Errors
    ///
    /// A sentence a person can act on. It lands in the ledger at
    /// [`LoadStage::Resolve`](orrery_proto::LoadStage::Resolve), before anything
    /// is spawned.
    fn launch(&self, ctx: LaunchCtx<'_>) -> Result<Launch, String>;

    /// Put whatever the guest needs to import beside its files.
    ///
    /// Called once per extension, when the host is told where the files are.
    /// A runtime with nothing to vendor does not implement this.
    ///
    /// # Errors
    ///
    /// Whatever the filesystem said. A read-only extension directory is a real
    /// possibility and is **not** fatal to a load: the host logs it and lets the
    /// guest fail with its own interpreter's message, which names the specifier
    /// it could not resolve.
    fn vendor(&self, _root: &Path) -> io::Result<()> {
        Ok(())
    }

    /// Whether this runtime could run anything on this machine.
    ///
    /// # Errors
    ///
    /// A sentence naming what is missing, so "it does not work" becomes
    /// "install `deno`".
    fn probe(&self) -> Result<(), String> {
        Ok(())
    }
}

/// A runtime, registered.
///
/// `id` is what a manifest's `runtime = "…"` has to say to select it, which is
/// the whole of the coupling between an extension and the thing that starts it.
#[derive(Clone)]
pub struct RuntimeDef {
    /// What `runtime = "…"` must name.
    pub id: RuntimeKind,
    /// What a person is shown.
    pub label: String,
    /// How it starts an extension.
    pub launch: Arc<dyn Launcher>,
    /// The channel its guests speak on when their manifest has no `[process]`
    /// table (decision 0066 §4). [`Channel::Stdio`] unless the runtime's SDK
    /// connects to a pipe.
    pub channel: Channel,
}

impl RuntimeDef {
    /// Register one runtime.
    #[must_use]
    pub fn new(id: RuntimeKind, label: impl Into<String>, launch: Arc<dyn Launcher>) -> Self {
        Self {
            id,
            label: label.into(),
            launch,
            channel: Channel::Stdio,
        }
    }

    /// Its guests speak on `channel`: a runtime whose SDK connects to the pipe
    /// says so here.
    #[must_use]
    pub fn with_channel(mut self, channel: Channel) -> Self {
        self.channel = channel;
        self
    }
}

impl std::fmt::Debug for RuntimeDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeDef")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("launch", &self.launch)
            .field("channel", &self.channel)
            .finish()
    }
}

/// The zero-Rust tier: a runtime described by a `[runtime]` table.
///
/// ```toml
/// [runtime]
/// id      = "deno"
/// command = "deno"
/// args    = ["run", "--allow-read", "{entry}"]
/// entry   = "main.ts"
/// probe   = ["deno", "--version"]
/// ```
///
/// # What it will not do
///
/// It builds an argv and nothing else. `command` and every element of `args`
/// expand exactly two placeholders — `{root}` and `{entry}` — and any other
/// `{…}` is refused rather than passed through. Nothing is handed to a shell,
/// nothing is word-split, and `env` values are taken literally, so a value
/// cannot smuggle an argument in. See the module docs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclaredRuntime {
    /// What `runtime = "…"` must name.
    pub id: RuntimeKind,
    /// The program. `./x` is resolved inside the extension's root; anything
    /// else is left for the OS to find on `PATH`.
    pub command: String,
    /// Its arguments, before expansion.
    #[serde(default)]
    pub args: Vec<String>,
    /// The file inside the extension that `{entry}` expands to.
    #[serde(default)]
    pub entry: Option<String>,
    /// Extra environment for every extension on this runtime. Literal.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// An argv that succeeds when this runtime is installed. Empty means
    /// "assume it is there and let the spawn say otherwise".
    #[serde(default)]
    pub probe: Vec<String>,
}

impl DeclaredRuntime {
    /// A runtime that runs `command` and nothing more.
    #[must_use]
    pub fn new(id: RuntimeKind, command: impl Into<String>) -> Self {
        Self {
            id,
            command: command.into(),
            args: Vec::new(),
            entry: None,
            env: BTreeMap::new(),
            probe: Vec::new(),
        }
    }

    /// Set the arguments, before expansion.
    #[must_use]
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    /// Set what `{entry}` means, relative to the extension's root.
    #[must_use]
    pub fn entry(mut self, entry: impl Into<String>) -> Self {
        self.entry = Some(entry.into());
        self
    }

    /// Set the environment every extension on this runtime gets.
    #[must_use]
    pub fn env<I, K, V>(mut self, vars: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.env = vars
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        self
    }

    /// Set the argv that proves this runtime is installed.
    ///
    /// Named `with_probe` because [`probe`](Launcher::probe) is the trait
    /// method that *runs* it.
    #[must_use]
    pub fn with_probe<I, S>(mut self, probe: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.probe = probe.into_iter().map(Into::into).collect();
        self
    }

    /// Register this as a runtime, under `label`.
    #[must_use]
    pub fn into_def(self, label: impl Into<String>) -> RuntimeDef {
        RuntimeDef::new(self.id.clone(), label, Arc::new(self))
    }
}

impl Launcher for DeclaredRuntime {
    fn launch(&self, ctx: LaunchCtx<'_>) -> Result<Launch, String> {
        let entry = ctx
            .entry
            .or(self.entry.as_deref())
            .map(|e| ctx.root.join(e));
        let entry = entry.as_deref();

        let command = expand(&self.command, ctx.root, entry)?;
        // `./x` means "inside this extension", as a `[process]` command does.
        let program = if command.starts_with("./") || command.starts_with(".\\") {
            ctx.root.join(&command).to_string_lossy().into_owned()
        } else {
            command
        };

        let mut args = Vec::with_capacity(self.args.len());
        for arg in &self.args {
            args.push(expand(arg, ctx.root, entry)?);
        }

        Ok(Launch {
            program,
            args,
            env: self.env.clone(),
            cwd: Some(ctx.root.to_path_buf()),
        })
    }

    fn probe(&self) -> Result<(), String> {
        let Some((program, args)) = self.probe.split_first() else {
            return Ok(());
        };
        let status = crate::proc::command(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| format!("`{program}` did not run: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`{program}` answered {status}"))
        }
    }
}

/// Expand `{root}` and `{entry}`, and refuse everything else.
///
/// Refusing an unknown placeholder rather than leaving it literal is the whole
/// safety property: `{home}` in a `[runtime]` table is a mistake somebody should
/// be told about, not an argument beginning with a brace.
fn expand(template: &str, root: &Path, entry: Option<&Path>) -> Result<String, String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if let Some(after) = tail.strip_prefix("{root}") {
            out.push_str(&root.display().to_string());
            rest = after;
        } else if let Some(after) = tail.strip_prefix("{entry}") {
            let entry = entry.ok_or_else(|| {
                format!("`{template}` uses `{{entry}}`, and this runtime declares no `entry`")
            })?;
            out.push_str(&entry.display().to_string());
            rest = after;
        } else {
            let end = tail.find('}').map_or(tail.len(), |e| e + 1);
            return Err(format!(
                "`{placeholder}` in `{template}` is not a placeholder a [runtime] table may \
                 use: only `{{root}}` and `{{entry}}` expand",
                placeholder = &tail[..end]
            ));
        }
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(runtime: &str) -> ExtensionManifest {
        let src = format!(
            "api = \"orrery-ext/1\"\nruntime = \"{runtime}\"\n\n\
             [extension]\nid = \"stub\"\nversion = \"0.1.0\"\n\n\
             [provides]\ntools = [\"ping\"]\n"
        );
        ExtensionManifest::from_toml_str(&src, "stub/orrery.toml").expect("it parses")
    }

    fn launch_of(declared: &DeclaredRuntime, root: &Path) -> Result<Launch, String> {
        let manifest = manifest(&declared.id.to_string());
        let ext = manifest.name.clone();
        declared.launch(LaunchCtx::new(&ext, root, &manifest))
    }

    /// A `[runtime]` table is what a stranger writes, so it is what is parsed.
    #[test]
    fn a_runtime_table_becomes_an_argv() {
        let declared: DeclaredRuntime = toml::from_str(
            r#"
id      = "deno"
command = "deno"
args    = ["run", "--allow-read={root}", "{entry}"]
entry   = "main.ts"
probe   = ["deno", "--version"]
"#,
        )
        .expect("the table parses");

        assert_eq!(declared.id, RuntimeKind::Custom("deno".to_owned()));
        let root = Path::new("/ext/root");
        let launch = launch_of(&declared, root).expect("it launches");
        assert_eq!(launch.program, "deno");
        assert_eq!(
            launch.args,
            vec![
                "run".to_owned(),
                format!("--allow-read={}", root.display()),
                root.join("main.ts").display().to_string(),
            ]
        );
        assert_eq!(launch.cwd.as_deref(), Some(root));
    }

    /// The security property, asserted rather than documented: there is no
    /// shell, so a value that looks like one is one argument.
    #[test]
    fn nothing_is_shell_interpolated() {
        let declared = DeclaredRuntime::new(RuntimeKind::Custom("stub".to_owned()), "stub-runtime")
            .args(["$HOME && rm -rf /", "`whoami`", "a b c"]);
        let launch = launch_of(&declared, Path::new("/ext/root")).expect("it launches");
        assert_eq!(launch.program, "stub-runtime");
        assert_eq!(
            launch.args,
            vec![
                "$HOME && rm -rf /".to_owned(),
                "`whoami`".to_owned(),
                "a b c".to_owned(),
            ],
            "argv is argv: nothing split it and nothing expanded it"
        );
    }

    /// A placeholder nobody defined is a refusal, not a literal brace on a
    /// command line.
    #[test]
    fn an_unknown_placeholder_is_refused() {
        let declared = DeclaredRuntime::new(RuntimeKind::Custom("stub".to_owned()), "stub")
            .args(["--home={home}"]);
        let message = launch_of(&declared, Path::new("/ext/root")).expect_err("it is refused");
        assert!(message.contains("{home}"), "{message}");
        assert!(
            message.contains("{root}"),
            "it says what does expand: {message}"
        );
    }

    /// `{entry}` with no `entry` names the table's mistake rather than spawning
    /// something that ends in a brace.
    #[test]
    fn entry_without_an_entry_is_refused() {
        let declared =
            DeclaredRuntime::new(RuntimeKind::Custom("stub".to_owned()), "stub").args(["{entry}"]);
        let message = launch_of(&declared, Path::new("/ext/root")).expect_err("it is refused");
        assert!(message.contains("entry"), "{message}");
    }

    /// A relative command belongs to the extension, as a `[process]` command
    /// does.
    #[test]
    fn a_relative_command_resolves_inside_the_extension() {
        let declared = DeclaredRuntime::new(RuntimeKind::Custom("stub".to_owned()), "./bin/run");
        let root = Path::new("/ext/root");
        let launch = launch_of(&declared, root).expect("it launches");
        assert!(
            launch.program.contains("ext"),
            "the program is inside the root: {}",
            launch.program
        );
    }

    /// A probe nobody declared cannot fail.
    #[test]
    fn an_undeclared_probe_passes() {
        let declared = DeclaredRuntime::new(RuntimeKind::Custom("stub".to_owned()), "stub");
        assert!(Launcher::probe(&declared).is_ok());
    }

    /// A probe for a program that is not there says so.
    #[test]
    fn a_probe_for_a_missing_program_fails() {
        let declared = DeclaredRuntime::new(RuntimeKind::Custom("stub".to_owned()), "stub")
            .with_probe(["orrery-no-such-interpreter-9f3a", "--version"]);
        let message = Launcher::probe(&declared).expect_err("nothing by that name exists");
        assert!(
            message.contains("orrery-no-such-interpreter-9f3a"),
            "{message}"
        );
    }

    /// The builders and `into_def` are the API an extension author uses.
    #[test]
    fn a_def_carries_its_id_and_label() {
        let def = DeclaredRuntime::new(RuntimeKind::Custom("deno".to_owned()), "deno")
            .entry("main.ts")
            .env([("ORRERY_RUNTIME", "deno")])
            .into_def("Deno");
        assert_eq!(def.id, RuntimeKind::Custom("deno".to_owned()));
        assert_eq!(def.label, "Deno");
        assert!(format!("{def:?}").contains("deno"));
    }
}
