//! `orrery ext` - list and test extensions.
//!
//! # No model, no network
//!
//! `ext list` and `ext test` both run against `orrery_ext_api::testing` — the
//! mock broker an extension author already writes their own tests with (plan
//! 06 task 8). Neither builds a kernel, opens a database or asks a provider for
//! anything, which is what makes `orrery ext test` runnable in a sandbox with
//! no key.
//!
//! # A name is a way in, not only a path
//!
//! `ext list` reports three things at once: what this build compiled in, what
//! the layers in force have **installed**, and how each one loads. Reporting
//! only the compiled-in set is how somebody installs an extension, runs the one
//! command named after listing them, and does not see it.
//!
//! # The status word says how far the command looked
//!
//! `ext list` reads a manifest and runs the run path's own skip test. **It does
//! not boot the guest**, and it printed `ok` anyway: an rpc extension was
//! listed `degrade 0.1.0 ok user search, shellout` while the run path logged
//! `Failed { stage: Activate }` and the turn answered no-such-tool for both
//! its tools. So the word is no longer chosen from what happens to be in
//! scope — [`report`] takes a [`Checked`] saying how far the caller actually
//! went, and derives the word from it. `ext list` can only pass
//! [`Checked::ManifestOnly`], which cannot print an unqualified `ok`; only a
//! caller holding a real [`LoadOutcome`] can.
//!
//! `ext test` therefore takes a name as well as a path. A compiled-in bundle has
//! no `orrery.toml` anywhere on disk - its manifest is a value its Rust returns
//! - so `orrery ext test builtin` cannot be a path, and used to fail with
//!   `could not read builtin/orrery.toml`.
//!
//! # A name and a path are told apart by how they are WRITTEN
//!
//! They used to be told apart by `Path::exists`, and then what the command
//! meant depended on what the shell happened to be sitting in. From the
//! directory it was installed from, `orrery ext test pyext` answered
//! `Activate: can't open file '...\ws\pyext\pyext\main.py'` - a relative
//! root joined a second time - while the same extension from an unrelated
//! directory answered `pyext 0.1.0 ok`. One command, two answers, and the
//! failing one was the command's own.
//!
//! So [`is_written_as_a_path`] asks the argument, not the filesystem: `./x`,
//! `../x`, `sub/x`, an absolute path or a `.toml` file is a path, and anything
//! else is a name. A stray directory cannot shadow a bundle, and somebody who
//! meant the directory is told to write `./x` rather than quietly given a
//! different answer. A path that is a path leaves [`absolute`] absolute, so
//! nothing downstream can join it twice.
//!
//! # It reports what the RUN PATH would do, not what a manifest says
//!
//! A driven acceptance run caught this command printing `ok` for an extension
//! the session skipped: `runtime = "native"` discovered on disk has no host in
//! this build, and phase 8's managed pin can refuse a load outright. Both
//! answers come from `orrery_harness::plan::skip_for` — the same call the
//! builder makes before it hands a manifest to a host — so the listing cannot
//! drift from the loader again. For a runtime this build **does** host,
//! `ext test` goes further and really starts the guest, which is the only way
//! an activation failure (a node extension that cannot resolve its SDK, say)
//! can show up in a report.
//!
//! Install and remove are **not** here: they are bare top-level verbs,
//! `orrery install <source>` and `orrery remove <name>`, in `cmd::install`.
//! What stays under `ext` is what is not an everyday action.
//!
//! Implementation plans: `harness/docs/plans/06-extension-host.md` for the
//! ledger and the test harness, `harness/docs/plans/15-registry-supply-chain.md`
//! for the registry itself.

use std::path::{Path, PathBuf};

use std::sync::Arc;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::testing::load_for_test;
use orrery_harness::plan::Skip;
use orrery_proto::{Capability, Consent, Grant, LoadOutcome};

use crate::args::{Cli, ExtCommand};
use crate::cmd::layers;
use crate::exit::{Exit, fail};
use crate::style;

/// The column widths the listing and `ext test` share.
///
/// Shared rather than measured per-listing on purpose: one extension read on
/// its own through `ext test` has to line up with the same extension read in a
/// list, or the two commands look like two different reports of two different
/// things. They were: `{}  {}  {status}{origin}  {contributions}` put every
/// column wherever the previous field happened to end.
const NAME_W: usize = 18;
/// How wide a version gets before it pushes its row out of line.
const VERSION_W: usize = 9;
/// `unchecked` is the longest status word. The hedge that follows it is not in
/// this column - see [`report`].
const STATUS_W: usize = 10;
/// `workspace` is the longest layer name, and `builtin` the commonest.
const ORIGIN_W: usize = 9;

/// Dispatch an `ext` subcommand.
pub fn dispatch(cli: &Cli, command: &ExtCommand) -> ! {
    match command {
        ExtCommand::List => list(cli),
        ExtCommand::Show { name } => show(cli, name),
        ExtCommand::Test { path } => test(cli, path.as_deref()),
    }
}

/// Every extension this build can see: compiled in, then installed.
fn list(cli: &Cli) -> ! {
    // The rules in force, because a load is gated on them. Listing an extension
    // as `ok` while the run path was about to cut half its tools away is the
    // defect a driven acceptance run caught: a python extension asking for
    // `spawn` under a `deny = ["spawn(*)"]` was listed `ok`, and this is the
    // command a person runs to find that out.
    let engine = engine(cli);
    let compiled = compiled_in();
    let managed = orrery_harness::plan::managed_registry();
    // Gathered before anything is printed, because a header is a promise of
    // rows and this is the only place that knows whether there are any.
    let installed = installed(cli);
    if compiled.is_empty() && installed.is_empty() {
        style::Report::warning("no extensions")
            .step("install one", "orrery install <source>")
            .note("this build has none compiled in, and none is installed")
            .eprint();
        Exit::Ok.exit();
    }
    header();
    for manifest in &compiled {
        // A compiled-in bundle is registered by `features::register_native`, so
        // there is no disk root to gate, no runtime to find a host for, and no
        // guest to start — but it is still an ordinary extension, so policy
        // still decides what it is granted.
        report(manifest, "builtin", None, &Checked::CompiledIn, &engine);
    }

    for found in &installed {
        let skip =
            orrery_harness::plan::skip_for(&found.manifest.runtime, &found.root, managed.as_ref());
        // A listing does not start processes. Saying so is the whole point:
        // what this checked is the manifest, the skip test and the policy gate,
        // and the word it prints may not claim more than that.
        report(
            &found.manifest,
            &found.layer,
            skip.as_ref(),
            &Checked::ManifestOnly,
            &engine,
        );
    }

    Exit::Ok.exit()
}

/// `orrery ext show <name>`: the live registry, as a session built now sees
/// it. Nothing in a file lists what an extension offers, so this is where a
/// person looks (decision 0010 §5).
fn show(cli: &Cli, name: &str) -> ! {
    // What the package declares (decisions 0037, 0039, 0040): its clients,
    // elements and grants, and what each client does not draw. Read from the
    // installed manifests, because a client is started when selected, not
    // loaded, so no session registers it.
    let packages = installed(cli);
    let mut elements = orrery_ext_api::elements::ElementRegistry::default();
    for found in &packages {
        if let Err(why) = elements.add(&found.manifest) {
            style::Report::warning(why).eprint();
        }
    }
    let declared = packages
        .iter()
        .find(|f| f.manifest.name.as_str() == name)
        .map(|f| declared_rows(&f.manifest, &elements));
    let session = crate::cmd::open_session(cli);
    let harness = session.harness();
    let tools: Vec<String> = harness
        .registry()
        .entries()
        .filter(|e| e.r#ref.ext.as_str() == name)
        // Each tool, with its command when it has one (decision 0020).
        .map(|e| match &e.spec.command {
            Some(c) => format!("{}  /{c}  {}", e.r#ref.name, e.spec.description),
            None => format!("{}  {}", e.r#ref.name, e.spec.description),
        })
        .collect();
    let offered = harness.offers().show(name);
    if tools.is_empty()
        && declared.as_ref().is_none_or(DeclaredRows::is_empty)
        && offered
            .as_ref()
            .is_none_or(|(a, s, c)| a.is_empty() && s.is_empty() && c.is_empty())
    {
        style::Report::warning(format!("`{name}` registered nothing"))
            .step("see what is loaded", "orrery ext list")
            .step(
                "declare it, if it offers on request",
                format!("[extensions.{name}] in config.toml"),
            )
            .eprint();
        Exit::Ok.exit();
    }
    println!("{}", style::strong(name));
    let section = |title: &str, rows: Vec<String>| {
        if !rows.is_empty() {
            println!(
                "
{}",
                style::strong(title)
            );
            for r in rows {
                println!("  {r}");
            }
        }
    };
    section("TOOLS", tools);
    if let Some(rows) = declared {
        section("CLIENTS", rows.clients);
        section("ELEMENTS", rows.elements);
        section("GRANTS", rows.grants);
    }
    if let Some((_, state, _)) = offered {
        section(
            "STATE",
            state
                .into_iter()
                .map(|(k, v)| format!("{k}  {}", format!("{v:?}").to_lowercase()))
                .collect(),
        );
    }
    Exit::Ok.exit()
}

/// What `ext show` prints for a package's clients, elements and grants.
#[derive(Default)]
struct DeclaredRows {
    clients: Vec<String>,
    elements: Vec<String>,
    grants: Vec<String>,
}

impl DeclaredRows {
    fn is_empty(&self) -> bool {
        self.clients.is_empty() && self.elements.is_empty() && self.grants.is_empty()
    }
}

/// The rows for a manifest: each client with what it is missing, each element with its fallback and fixture, the grants.
fn declared_rows(
    manifest: &ExtensionManifest,
    registry: &orrery_ext_api::elements::ElementRegistry,
) -> DeclaredRows {
    let known = registry.known();
    let mut rows = DeclaredRows::default();
    for client in &manifest.provides.clients {
        rows.clients.push(format!(
            "{}  {}  {}  {} element(s) drawn",
            client.id,
            client.role.as_str(),
            client.entry,
            client.draws.len()
        ));
        let a = orrery_ext_api::elements::assess(&client.draws, &known);
        if let Some(why) = a.refusal(&client.id) {
            rows.clients.push(format!("  cannot run: {why}"));
        }
        if let Some(why) = a.warning(&client.id) {
            rows.clients.push(format!("  {why}"));
        }
    }
    for element in &manifest.provides.elements {
        rows.elements.push(format!(
            "{}  fallback {}  fixture {}",
            element.id, element.fallback, element.fixture
        ));
    }
    if !manifest.grants.client.is_empty() {
        rows.grants.push(format!(
            "client: {}",
            manifest
                .grants
                .client
                .iter()
                .map(|g| g.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    rows
}

/// The column headers, printed once by the listing.
///
/// `ext test` prints none: one extension on its own is not a table, and a
/// header over a single row is furniture.
fn header() {
    println!(
        "{}  {}  {}  {}  {}",
        style::strong(&format!("{:<w$}", "EXTENSION", w = NAME_W)),
        style::strong(&format!("{:<w$}", "VERSION", w = VERSION_W)),
        style::strong(&format!("{:<w$}", "STATUS", w = STATUS_W)),
        style::strong(&format!("{:<w$}", "LAYER", w = ORIGIN_W)),
        style::strong("CONTRIBUTES")
    );
}

/// Run an extension's manifest through the same load a session would.
fn test(cli: &Cli, target: Option<&Path>) -> ! {
    let (manifest, origin) = resolve(cli, target);

    // A manifest in the source tree of a bundle this build compiled in names a
    // bundle that *is* live — `register_native` registered it at build time.
    // Pointing `ext test` at `orrery-ext-git/orrery.toml` is asking about that
    // bundle, not about loading a `native` extension out of a directory.
    let is_compiled_in = compiled_in()
        .iter()
        .any(|m| m.name == manifest.name && m.version == manifest.version);
    if is_compiled_in {
        println!(
            "{}",
            style::quiet("compiled in: this build registers it at startup, not from disk")
        );
    }

    // What the run path would decide, before anything is started: a runtime
    // with no host in this build, or a managed pin that refuses the load, is a
    // skip — and a skipped extension is not a pass, however well its manifest
    // parses.
    let skip = origin
        .as_ref()
        .filter(|_| !is_compiled_in)
        .and_then(|origin| {
            orrery_harness::plan::skip_for(
                &manifest.runtime,
                &origin.root,
                orrery_harness::plan::managed_registry().as_ref(),
            )
        });

    // The grants are what the manifest itself asks for. `ext test` answers
    // "does this load, and what does it contribute" - not "what happens when
    // somebody refuses it", which is the author's own test to write.
    let grants = grant_strings(&manifest.capabilities());
    let refs: Vec<&str> = grants.iter().map(String::as_str).collect();
    let harness = match origin.as_ref() {
        Some(origin) => load_for_test(&origin.src, &refs).unwrap_or_else(|e| fail(Exit::Usage, e)),
        None => orrery_ext_api::testing::load_parsed_for_test(manifest.clone(), &refs),
    };
    let outcome = harness.load_outcome();

    // For a runtime this build hosts, the manifest is only half the answer:
    // start the guest through the very host a session would use. This is what
    // catches an extension that parses, lists its tools, and then cannot
    // activate — the node worked example could not resolve its SDK and `ext
    // test` still said `ok`. It happens **before** the report, so the status
    // word is the guest's answer rather than the manifest's.
    let activated = origin
        .as_ref()
        .filter(|_| !is_compiled_in && skip.is_none())
        .and_then(|origin| activate(&manifest, &origin.root));

    let checked = match (&activated, is_compiled_in) {
        (Some(real), _) => Checked::Guest(real.clone()),
        (None, true) => Checked::CompiledIn,
        // No host for this runtime in this build. The skip above already says
        // so; hedging is still the honest word for what was checked.
        (None, false) => Checked::ManifestOnly,
    };

    // `ext test` answers the author's question - "does this load, and what does
    // it contribute" - so it is asked against the manifest's own ask rather than
    // against the operator's rules. What happens when somebody refuses it is
    // `ext list`'s answer, and the author's own test to write.
    report(&manifest, "", skip.as_ref(), &checked, &SelfGranted);
    println!(
        "{}",
        style::quiet(&format!(
            "no model, no network: {} broker call(s) recorded",
            harness.recorded().len()
        ))
    );
    if skip.is_some() {
        Exit::TaskFailed.exit();
    }
    if let Some(real) = &activated
        && !matches!(real, LoadOutcome::Ok { .. } | LoadOutcome::Degraded { .. })
    {
        Exit::TaskFailed.exit();
    }

    match outcome {
        LoadOutcome::Ok { .. } => Exit::Ok.exit(),
        _ => Exit::TaskFailed.exit(),
    }
}

/// Start the guest through the host a session would use, with the mock broker.
///
/// `None` when this build has no host for the runtime, which the skip above has
/// already reported. Everything here is local: a child process and a pipe, no
/// model, no network and no database.
fn activate(manifest: &ExtensionManifest, root: &Path) -> Option<LoadOutcome> {
    let ext = manifest.name.clone();
    let broker: Arc<dyn orrery_ext_api::BrokerFacade> = Arc::new(
        orrery_ext_api::testing::MockBroker::new(manifest.capabilities()),
    );
    let host = orrery_harness::features::host_for(&manifest.runtime, &ext, root, broker, None)?;
    let grant = Grant {
        capabilities: manifest.capabilities(),
        consent: Consent::Always,
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| {
            fail(
                Exit::Kernel,
                format!("no runtime to start the guest in: {e}"),
            )
        });
    Some(runtime.block_on(host.load(Arc::new(manifest.clone()), grant)))
}

/// One line for an outcome that is not a load.
fn describe(outcome: &LoadOutcome) -> String {
    match outcome {
        LoadOutcome::Failed { stage, message, .. } => format!("{stage:?}: {message}"),
        LoadOutcome::Skipped { reason, .. } => format!("skipped ({reason:?})"),
        other => format!("{other:?}"),
    }
}

/// Where an extension's files are, and what its `orrery.toml` said.
///
/// A compiled-in bundle has neither: its manifest is a value its own Rust
/// returns, and there is no directory a host could be pointed at.
struct Origin {
    /// The directory its files live in.
    root: PathBuf,
    /// The manifest text, so the parse a real load does is the parse here.
    src: String,
}

/// What `ext test` was pointed at: a directory, a manifest file, or a name.
fn resolve(cli: &Cli, target: Option<&Path>) -> (ExtensionManifest, Option<Origin>) {
    let Some(target) = target else {
        // The global `--workspace <PATH>` says which directory the workspace
        // root is, and every other command in this binary honours it. This one
        // read the process cwd, so `orrery --workspace X ext test` tested
        // whatever directory the shell happened to be in — which meant the
        // command only worked after a `cd`, and said nothing about why.
        let dir = cli
            .workspace
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|e| fail(Exit::Usage, e)));
        return from_dir(&dir);
    };
    if is_written_as_a_path(target) {
        return from_dir(&absolute(target));
    }

    // Written as a name, so it is a name — whatever happens to sit in the cwd.
    // Compiled-in first: that set is fixed at build time and cannot be shadowed
    // by something on disk.
    let name = target.to_string_lossy();
    if let Some(manifest) = compiled_in().into_iter().find(|m| m.name.as_str() == name) {
        return (manifest, None);
    }
    if let Some(found) = installed(cli)
        .into_iter()
        .find(|found| found.manifest.name.as_str() == name)
    {
        let origin = std::fs::read_to_string(&found.file).ok().map(|src| Origin {
            root: found.root.clone(),
            src,
        });
        return (found.manifest, origin);
    }

    // Somebody standing next to a directory of that name meant the directory,
    // and the answer says exactly what to type. It does **not** quietly use it:
    // that is the defect this replaced, where one command gave two answers
    // depending on where the shell was sitting.
    let beside = if target.exists() {
        format!(" — there is a `{name}` here; write `./{name}` if you meant the directory")
    } else {
        String::new()
    };
    fail(
        Exit::Usage,
        format!(
            "no extension named `{name}`: it is not compiled in ({compiled}), \
             and no layer in force has it installed{beside}",
            compiled = compiled_in()
                .iter()
                .map(|m| m.name.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    )
}

/// Whether the argument was **written** as a path rather than as a name.
///
/// By construction, not by what the filesystem happens to hold: a path says so
/// (`./x`, `../x`, `sub/x`, an absolute one, or a `.toml` file), and anything
/// else is a name. Deciding this with `Path::exists` is what made
/// `orrery ext test pyext` mean the installed bundle from one directory and a
/// relative `./pyext` from another — the relative root then joined twice and
/// the command reported a failure that was its own.
fn is_written_as_a_path(target: &Path) -> bool {
    if target.is_absolute() || target.extension().is_some_and(|e| e == "toml") {
        return true;
    }
    let raw = target.to_string_lossy();
    raw.starts_with('.') || raw.contains('/') || raw.contains('\\')
}

/// The same path, made absolute against the process directory.
///
/// A host is pointed at this root and joins the extension's own relative paths
/// onto it. A relative root that is joined a second time is how
/// `ws\pyext\main.py` became `ws\pyext\pyext\main.py`, so a root leaves here
/// absolute or it does not leave.
fn absolute(target: &Path) -> PathBuf {
    std::path::absolute(target).unwrap_or_else(|_| target.to_path_buf())
}

/// A manifest read from a directory or a file.
fn from_dir(dir: &Path) -> (ExtensionManifest, Option<Origin>) {
    let file = manifest_file(dir);
    let src = std::fs::read_to_string(&file).unwrap_or_else(|e| {
        fail(
            Exit::Usage,
            format!("could not read {}: {e}", file.display()),
        )
    });
    let manifest = ExtensionManifest::from_toml_str(&src, file.display().to_string())
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    // Absolute: a host joins the extension's own relative paths onto this
    // root, and a relative one joined twice is the `ws\pyext\pyext\main.py`
    // defect.
    let root = absolute(
        &file
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf),
    );
    (manifest, Some(Origin { root, src }))
}

/// The first-party bundles this build compiled in.
fn compiled_in() -> Vec<ExtensionManifest> {
    let mut native = orrery_host::NativeRegistry::new();
    orrery_harness::features::register_native(&mut native);
    orrery_host::NativeHost::new(native)
        .manifests()
        .into_iter()
        .map(|m| (*m).clone())
        .collect()
}

/// Every extension the layers in force have installed, with the layer that
/// contributed it.
///
/// This is plan 10's discovery pass, not a second walk of its own: what
/// `ext list` prints is what a session would load, or the command is a lie.
/// A manifest that will not parse is reported as a problem rather than aborting
/// the listing - one broken extension should not hide the other nine.
fn installed(cli: &Cli) -> Vec<Installed> {
    let resolved = layers::resolve(cli);
    let mut out = Vec::new();
    for found in &resolved.manifest.extensions {
        let layer = format!("{:?}", found.layer).to_lowercase();
        let file = if found.source.is_dir() {
            found.source.join("orrery.toml")
        } else {
            found.source.clone()
        };
        let Ok(src) = std::fs::read_to_string(&file) else {
            // stdout is the listing and stderr is the narration about it: an
            // extension whose manifest cannot even be opened has no row to put
            // in a table, and a half-row with `?` in every column was one.
            style::Report::warning(format!("`{}` could not be read", found.name))
                .note(format!(
                    "{} , contributed by the {layer} layer",
                    file.display()
                ))
                .eprint();
            continue;
        };
        let root = if found.source.is_dir() {
            found.source.clone()
        } else {
            file.parent()
                .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
        };
        match ExtensionManifest::from_toml_str(&src, file.display().to_string()) {
            Ok(manifest) => out.push(Installed {
                manifest,
                layer,
                file,
                root,
            }),
            Err(e) => style::Report::warning(format!("`{}` did not parse", found.name))
                .note(e.to_string().lines().next().unwrap_or_default().to_owned())
                .note(format!(
                    "{} , contributed by the {layer} layer",
                    file.display()
                ))
                .eprint(),
        }
    }
    out
}

/// One installed extension: its manifest, the layer that contributed it, and
/// the file it was read from.
struct Installed {
    manifest: ExtensionManifest,
    layer: String,
    file: PathBuf,
    /// The directory its files live in — what a host would be pointed at, and
    /// what the load gate looks beside for an install receipt.
    root: PathBuf,
}

/// `<dir>/orrery.toml`, or `<dir>` itself when it already names the file.
fn manifest_file(dir: &Path) -> PathBuf {
    if dir.is_file() {
        dir.to_path_buf()
    } else {
        dir.join("orrery.toml")
    }
}

/// How far the caller actually looked.
///
/// **The status word is derived from this and nothing else**, which is what
/// stops a listing claiming a guest it never started. `ext list` has no way to
/// construct [`Checked::Guest`]: only a caller holding a real [`LoadOutcome`]
/// from [`activate`] can, and that is `ext test`.
enum Checked {
    /// Registered by this build at startup. There is no guest to start, so
    /// `ok` here is the whole truth.
    CompiledIn,
    /// The manifest parsed and the run path's skip test ran. **The guest was
    /// not started**, so nothing here speaks for what it answers at `ext/load`.
    ManifestOnly,
    /// The guest was started through the host a session uses, and answered.
    Guest(LoadOutcome),
}

/// Who decides what an extension is granted, for the purposes of one report.
///
/// Two answers, and they are different questions rather than two opinions of
/// one: `ext list` asks the **operator's rules**, which is what the run path
/// asks; `ext test` asks the **manifest**, because an author testing their own
/// extension is not asking about somebody else's deny list.
trait Granting {
    /// What this extension gets.
    fn granted(&self, manifest: &ExtensionManifest) -> Vec<Capability>;
}

/// The manifest's own ask, granted in full. `ext test`.
struct SelfGranted;

impl Granting for SelfGranted {
    fn granted(&self, manifest: &ExtensionManifest) -> Vec<Capability> {
        manifest.capabilities()
    }
}

/// The rules in force, asked the way the loader asks them. `ext list`.
///
/// It is `orrery_broker::grant_for` — the function the run path calls — and not
/// a second reading of the same rules, because the whole point of this listing
/// is to say what the run path will do.
struct Policed {
    engine: orrery_policy::PolicyEngine,
    scope: orrery_proto::AgentScope,
}

impl Granting for Policed {
    fn granted(&self, manifest: &ExtensionManifest) -> Vec<Capability> {
        orrery_broker::grant_for(
            &self.engine,
            &manifest.name,
            &manifest.capabilities(),
            Consent::Always,
            &self.scope,
        )
        .capabilities
    }
}

/// The engine `ext list` asks, built from the layers in force.
fn engine(cli: &Cli) -> Policed {
    let resolved = layers::resolve(cli);
    let rules = std::sync::Arc::new(layers::rules(cli, &resolved));
    Policed {
        engine: orrery_policy::PolicyEngine::new(rules)
            .with_consent(orrery_policy::ConsentMode::Never),
        scope: orrery_proto::AgentScope {
            agent: "main".to_owned(),
            branch: orrery_proto::BranchId::new(),
            tools: vec!["*".to_owned()],
            // The main agent narrows nothing; only the rules decide here.
            grant: Grant::nothing(),
        },
    }
}

/// One extension, as the ledger prints it: what loaded, what degraded, and why.
///
/// `missing` is the function the real host calls, so a degraded line here says
/// the same words a session would.
fn report(
    manifest: &ExtensionManifest,
    origin: &str,
    skip: Option<&Skip>,
    checked: &Checked,
    granting: &dyn Granting,
) {
    let grants = granting.granted(manifest);
    let problems = orrery_ext_api::testing::missing(manifest, &grants);
    // A package of clients alone contributes no tools: it says what it draws
    // with, and it is not a guest a listing could "start" (plan 36 task 6).
    let contributions = if manifest.is_client_only() {
        let ids: Vec<&str> = manifest
            .provides
            .clients
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        format!("client {}", ids.join(", "))
    } else {
        names(&manifest.contributions())
    };
    // Every cell is padded **before** it is painted. An escape byte has length
    // in a `String` and no width on screen, so a cell coloured first and padded
    // after is indented by the size of its own colour codes and the column
    // bends for exactly the rows that are coloured differently - which is every
    // row that matters.
    let say = |status: &str, hedge: &str| {
        let mut out = format!(
            "{}  {}  {}  {}  {}",
            style::id(&format!("{:<w$}", manifest.name.to_string(), w = NAME_W)),
            style::quiet(&format!(
                "{:<w$}",
                manifest.version.to_string(),
                w = VERSION_W
            )),
            status_cell(status),
            style::quiet(&format!("{:<w$}", origin, w = ORIGIN_W)),
            style::quiet(&contributions)
        );
        // The hedge trails the row rather than sitting in the status column,
        // so the column stays one word wide and still scans.
        if !hedge.is_empty() {
            out.push_str(&format!("  {}", style::quiet(hedge)));
        }
        println!("{out}");
    };

    // A client is started when it is selected, by its runtime or linked in the
    // binary, never at load: `skipped` (no `native` host) and `start the guest`
    // would both be about something that does not happen to it.
    if manifest.is_client_only()
        && problems.is_empty()
        && skip.is_none_or(|s| matches!(s.reason, orrery_proto::SkipReason::Unsupported))
    {
        say("ok", "(started when selected)");
        return;
    }
    // A skip outranks everything: an extension no turn can reach does not have
    // half its tools, it has none of them.
    if let Some(skip) = skip {
        say("skipped", "");
        because(&skip.why);
        return;
    }
    // A manifest asking for something no grant covers is a degrade whatever the
    // guest goes on to say.
    if !problems.is_empty() {
        say("degraded", "");
        for problem in problems {
            because(&problem);
        }
        return;
    }

    match checked {
        Checked::CompiledIn | Checked::Guest(LoadOutcome::Ok { .. }) => say("ok", ""),
        Checked::ManifestOnly => {
            // NOT `ok (manifest only; …)`. The column is what a person scans,
            // and an extension `ext test` has just proved broken used to scan
            // identically to a working one. The word says how far this command
            // looked, and `ok` is not something it is in a position to say.
            say("unchecked", "(manifest only; guest not started)");
            // What to type, set apart from the prose about it: a person
            // scanning for something to paste finds it without reading.
            println!(
                "    {} {}",
                style::quiet("start the guest:"),
                style::command(&format!("orrery ext test {}", manifest.name))
            );
        }
        Checked::Guest(LoadOutcome::Degraded { problems, .. }) => {
            say("degraded", "");
            for problem in problems {
                because(problem);
            }
        }
        Checked::Guest(other) => {
            say("failed", "");
            because(&describe(other));
        }
    }
}

/// Why a row says what it says: one reason per line, indented under it.
fn because(reason: &str) {
    println!("    {}", style::quiet(reason));
}

/// The status word, coloured by what it means and padded before it is painted.
///
/// `unchecked` is [`style::caution`] rather than [`style::good`] deliberately:
/// it is the word this command uses when it did not start the guest, and green
/// would claim the very thing it is admitting it did not check.
fn status_cell(status: &str) -> String {
    let cell = format!("{status:<w$}", w = STATUS_W);
    match status {
        "ok" => style::good(&cell),
        "degraded" | "skipped" | "unchecked" => style::caution(&cell),
        _ => style::bad(&cell),
    }
}

fn names(contributions: &[orrery_proto::Contribution]) -> String {
    if contributions.is_empty() {
        return "nothing".to_owned();
    }
    contributions
        .iter()
        .map(|c| c.name.clone())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `aspect` or `aspect:scope`, as `load_for_test` spells a grant.
fn grant_strings(capabilities: &[Capability]) -> Vec<String> {
    let mut out = Vec::new();
    for capability in capabilities {
        let aspect = serde_json::to_value(capability.aspect)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "ext".to_owned());
        if capability.scope.is_empty() {
            out.push(aspect);
        } else {
            for entry in &capability.scope {
                out.push(format!("{aspect}:{entry}"));
            }
        }
    }
    out
}

/// What a node reports it has, in its heartbeat (platform plan 07): every
/// compiled-in bundle and every installed extension, with its version and
/// where it comes from. Quiet: a manifest that does not parse is left out
/// here and reported by `orrery ext list`.
#[must_use]
pub fn inventory(cli: &Cli) -> Vec<orrery_relay::cloud::ExtensionReport> {
    let resolved = layers::resolve_quietly(cli, cli.profile.as_deref());
    reports(&resolved.manifest.extensions)
}

/// The same inventory, read again later by a running node (after an install
/// from the cloud): the layers of `workspace` as they are on disk now, with
/// the trust answer already stored. Never asks and never exits: a layer that
/// no longer parses leaves only the compiled-in bundles.
#[must_use]
pub fn inventory_at(
    workspace: &Path,
    profile: Option<&str>,
) -> Vec<orrery_relay::cloud::ExtensionReport> {
    let mut ctx =
        orrery_config::StartupCtx::new(orrery_config::ConfigPaths::for_workspace(workspace));
    if let Some(profile) = profile {
        ctx = ctx.with_profile(profile.to_owned());
    }
    match orrery_config::resolve(&ctx) {
        Ok(resolved) => reports(&resolved.manifest.extensions),
        Err(e) => {
            tracing::warn!(error = %e, "the layers do not resolve; reporting the compiled-in extensions only");
            reports(&[])
        }
    }
}

fn reports(found: &[orrery_config::Discovered]) -> Vec<orrery_relay::cloud::ExtensionReport> {
    let mut out: Vec<orrery_relay::cloud::ExtensionReport> = compiled_in()
        .into_iter()
        .map(|m| orrery_relay::cloud::ExtensionReport {
            id: m.name.to_string(),
            version: m.version.to_string(),
            source: "builtin".to_owned(),
        })
        .collect();
    for found in found {
        let file = if found.source.is_dir() {
            found.source.join("orrery.toml")
        } else {
            found.source.clone()
        };
        let Ok(src) = std::fs::read_to_string(&file) else {
            continue;
        };
        if let Ok(m) = ExtensionManifest::from_toml_str(&src, file.display().to_string()) {
            out.push(orrery_relay::cloud::ExtensionReport {
                id: m.name.to_string(),
                version: m.version.to_string(),
                source: format!("{:?}", found.layer).to_lowercase(),
            });
        }
    }
    out
}
