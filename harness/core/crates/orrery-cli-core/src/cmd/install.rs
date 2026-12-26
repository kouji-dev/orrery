//! `orrery install <source>` and `orrery remove <name>` — bare top-level verbs.
//!
//! # Why they are top level
//!
//! Decided with the user and written into plan 15's Architecture section:
//! installing an extension is an everyday action, Pi-style, so it gets a verb of
//! its own. `orrery ext list` and `orrery ext test` stay under `ext`, because
//! they are not everyday actions.
//!
//! # `--to`, and why it is not spelled `--workspace`
//!
//! Plan 15 writes the layer flag as `--workspace`. It cannot be, in this
//! binary: `--workspace <PATH>` is already a **global** flag that says which
//! directory the workspace root is, and clap will not let one long name mean
//! two things. So the layer is `--to <user|workspace>`, with `--user` as the
//! bare shorthand the plan also asks for, and the default is still the user
//! layer. The plan is amended in place rather than caveated here.
//!
//! # Where the index comes from
//!
//! `--index <path>`; else the managed layer's `[registry] index`; else the
//! user's (`~/.orrery/config.toml`); else Orrery's public list
//! (`orrery_registry::PUBLIC_INDEX`, unsigned JSON on `orrery-releases`,
//! decision 0097) - unless the managed layer sets `public = false` (decision
//! 0065 section 4). A `.json` index is a list: the bare name becomes the source
//! its entry names, and installs unpinned. Otherwise it is a signed index.
//! A path is read off disk; a URL
//! is fetched **by this command**, not through the broker: installing is the
//! person's own act at their terminal (the reasoning of decision 0051). The
//! signature is checked before the document is read, the copy is cached by
//! ETag under `<state-dir>/registry/index-cache/`, and the fetch is written to
//! the audit stream as a `person.action` `registry.fetch`. Only a bare name
//! fetches; every other source works offline as before.
//!
//! What it must never say is that it looked when it did not: a fetch that
//! fails says so and names the URL, never "not in the registry index".
//!
//! # A refused install is written down
//!
//! Section 8 phase 3 is "every decision is logged". A refused **load** reached
//! `orrery ledger` in round 9; a refused *install* exited 4 with a good message
//! and left nothing behind — `ledger`, `ledger --stream load` and
//! `ledger --subject ext:<name>` all answered "nothing recorded". [`install`]
//! now writes the same `ext.load` / `skipped` event a refused load writes, into
//! `<state-dir>/audit/install.jsonl`, so one question has one answer wherever
//! the refusal happened.
//!
//! The index itself is made by [`crate::cmd::registry`]: `orrery registry
//! init|add|sign|verify`. Until round 7 it was made by nothing at all, which
//! made "an admin pins a version set" a sentence about a file nobody here could
//! produce. `registry add` stages from [`mirror_dir`] - the same directory this
//! command's fetcher reads - so the hash an admin pins is the hash an install
//! computes.
//!
//! Implementation plan: `harness/docs/plans/15-registry-supply-chain.md`.

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use orrery_proto::{LoadOutcome, SurfaceKind};
use orrery_registry::{
    Chosen, Consent, Decision, GrantDiff, Hosts, Http, Index, InstallOptions, Installer, Keyring,
    Layout, ManagedRegistry, PackageHooks, RegistryError, Reply, Source, SystemGit, Target,
    Timestamp, UserRegistry,
};

use crate::args::{Cli, Layer};
use crate::cmd::layers;
use crate::exit::{Exit, fail, fail_with};
use crate::style::{self, Report};

/// `orrery install <source>`.
pub fn install(
    cli: &Cli,
    source: &str,
    to: Option<Layer>,
    link: bool,
    yes: bool,
    force: bool,
    index: Option<&Path>,
) -> ! {
    // An agent from the ACP registry (decision 0126 §1): its package is
    // written, then installed below like any folder.
    if let Some(id) = source.strip_prefix("acp:") {
        crate::cmd::acp_install::install(cli, id, to, yes, force, index);
    }
    let source = Source::from_str(source).unwrap_or_else(|e| fail(Exit::Usage, e));
    // The id the caller asked for, as `--json` progress names it.
    let asked = source.provisional_id();
    // A bare name that is turned off comes back on by the key `remove` writes,
    // not by a fetch: an installed or shipped extension is one, not a download.
    if source.is_registry()
        && let id = source.provisional_id().to_string()
        && let Some(file) = turned_off_at(cli, &id)
    {
        set_enabled(&file, &id, true);
        println!(
            "{} {} {} {}",
            style::good("turned on"),
            style::id(&id),
            style::quiet("in"),
            style::path(&file.display().to_string())
        );
        reload_and_exit(cli);
    }
    let layout = layout(cli);
    let managed = managed_registry();
    let state = state_dir(cli);
    let chosen = chosen_index(managed.as_ref(), index);
    // One of Orrery's own (the relay included, though never listed) resolves
    // against orrery-releases at this Orrery's version (decision 0104 §6), and
    // never at another (0098 §2).
    let source = match &source {
        Source::Registry { name, version } if is_builtin(name) => {
            let running = env!("CARGO_PKG_VERSION");
            if let Some(v) = version.as_ref().filter(|v| v.to_string() != running) {
                fail_with(
                    Exit::Usage,
                    &Report::failure(format!(
                        "`{name}` is one of Orrery's own: it installs only at this Orrery's version, {running}, not {v}"
                    ))
                    .step("install it", format!("orrery install {name}"))
                    .note("another version comes with another Orrery (https://getorrery.dev)"),
                );
            }
            builtin_source(name, extension_sources(cli).as_deref())
                .unwrap_or_else(|e| fail(Exit::Usage, e))
        }
        _ => source,
    };
    // A list (Orrery's public one, or any `.json` index) names a source: the
    // bare name becomes that source and installs as it would (decision 0097).
    let source = if source.is_registry() && orrery_registry::is_list(&chosen.index) {
        resolve_listed(&state, &source, &chosen.index)
    } else {
        source
    };
    let keyring = chosen.keyring().unwrap_or_else(|e| fail(Exit::Usage, e));
    let index_doc = match local_index(&chosen.index) {
        Some(path) => Some(read_index(&path, &keyring)),
        // Only a bare name needs the index; nothing else touches the network.
        None if source.is_registry() => {
            Some(fetch_remote(&state, &layout, &chosen.index, &keyring))
        }
        None => None,
    };
    let index_url = chosen.index.clone();

    // The grant diff has to be shown before anything is granted, and the
    // answers have to come from somewhere. On a terminal that is the person; in
    // CI it is the defaults, which deny.
    let options = InstallOptions {
        target: match to.unwrap_or(Layer::User) {
            Layer::User => Target::User,
            Layer::Workspace => Target::Workspace,
        },
        link,
        answers: Vec::new(),
        force,
        allow_all: yes,
    };

    // At a terminal, without --yes, the person is asked once the package is
    // verified, before anything is placed or started (audit #7): what it asks
    // for and each mod's reach card. Elsewhere the defaults answer, and deny.
    let asking = !yes && std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    // Each step on its own stderr line as it starts, cargo style; the app's Add-ons reads them as progress.
    // A folder says Verifying twice (before and after staging): said once. With `--json` each step is a JSON
    // line instead (audit A11), so a caller reads progress without matching words or counting steps itself.
    let last = std::cell::Cell::new(None);
    let done = std::cell::Cell::new(0u32);
    let of = step_total(&source);
    let on_step = |step: orrery_registry::InstallStep| {
        if last.replace(Some(step)) == Some(step) {
            return;
        }
        let verb = match step {
            orrery_registry::InstallStep::Downloading => "downloading",
            orrery_registry::InstallStep::Verifying => "verifying",
            orrery_registry::InstallStep::Installing => "installing",
        };
        done.set(done.get() + 1);
        if cli.json {
            eprintln!("{}", progress_line(done.get(), of, verb, &asked));
        } else {
            // shortcut: no size or hash on the line, `Http::get` returns the whole body; add when it streams.
            eprintln!("orrery: {verb} {source}…");
        }
    };
    let installed = installing(
        cli,
        managed.as_ref(),
        index_doc.as_ref(),
        index_url,
        &keyring,
        |installer| {
            installer.install_asking(&source, &options, &on_step, &|manifest, dir, diff| {
                if asking {
                    ask_consent(manifest, dir, diff)
                } else {
                    Consent::AsOptions
                }
            })
        },
    );
    let record = match installed {
        Ok(record) => record,
        // A refusal to install is a **decision**, and section 8 phase 3 is
        // that every decision is logged. It used to exit 4 with a good message
        // and leave no trace at all: `ledger`, `ledger --stream load` and
        // `ledger --subject ext:<name>` all answered "nothing recorded" for an
        // install the managed layer had just refused.
        Err(
            e @ (RegistryError::Unpinned { .. }
            | RegistryError::RequiresMismatch { .. }
            | RegistryError::Revoked { .. }),
        ) => {
            record_refusal(&state, &source, &e);
            fail(Exit::Denied, e)
        }
        Err(e @ RegistryError::Declined { .. }) => fail_with(
            Exit::Denied,
            &Report::failure(e.to_string()).step(
                "install it without the question",
                "orrery install <source> --yes",
            ),
        ),
        Err(e) => fail(Exit::Usage, e),
    };

    // Asked already: the question showed it.
    if !asking {
        print_diff(&record.diff, yes);
    }
    // Nobody answered (no terminal, no --yes): a reinstall keeps the old answers.
    record_in_config(&record, &layout, !(asking || yes));
    // What was installed, what version, and where it landed — in that order,
    // with the name and the path in their own colours. It was one sentence with
    // four facts buried in it.
    println!(
        "{} {} {} {} {}",
        style::good("installed"),
        style::id(&record.ext.to_string()),
        style::strong(&record.version.to_string()),
        style::quiet(&format!("into the {} layer at", record.target.as_str())),
        style::path(&record.path.display().to_string())
    );
    // The supply-chain receipt, verbatim: it is a record, and a record is read
    // by whoever is auditing rather than by whoever is installing.
    println!("{}", style::quiet(&record.record.line()));
    if let Some(warning) = &record.pin.warning {
        Report::warning(warning.clone()).eprint();
    }
    // What the install found short of a refusal: a claim nothing defines, or
    // one that failed its fixture, counted as not drawn.
    for warning in &record.warnings {
        Report::warning(warning.clone())
            .note("the package is installed; the claim is not counted (orrery ext show)")
            .eprint();
    }
    for note in &record.notes {
        Report::warning(note.clone()).eprint();
    }
    if let Some(sha) = &record.resolved {
        let what = if matches!(record.source, Source::GitHub { .. }) {
            "from"
        } else {
            "resolved commit"
        };
        println!("{} {}", style::quiet(what), style::id(sha));
    }
    if !asking {
        print_reach(&record.path);
    }
    // Its program starts once, to learn what it offers, only after a yes.
    let said_yes = yes || asking;
    if !said_yes && starts(&record.path) {
        Report::warning(format!("{} was not started: nobody said yes", record.ext))
            .note("its first session starts it, with only what was granted")
            .step(
                "grant everything it asks for",
                "orrery install <source> --yes",
            )
            .eprint();
    } else if let Err(why) = capture_offers(&record.path) {
        Report::warning(format!("could not learn what {} offers", record.ext))
            .note(why)
            .note("the package is installed; its first session starts it to find out")
            .eprint();
    }

    match &record.outcome {
        LoadOutcome::Degraded { problems, .. } => {
            // One heading and a line per problem, rather than N lines each
            // re-announcing the program's own name. `degraded` is the fact;
            // the problems are what it consists of.
            let report = problems.iter().fold(
                Report::warning(format!("{} loaded, with what it could not do", record.ext)),
                |report, problem| report.note(problem.clone()),
            );
            report.eprint();
            // Degraded is not a failure: the rest of the extension works.
            reload_and_exit(cli)
        }
        _ => reload_and_exit(cli),
    }
}

/// The end of every command that changed what is installed: the open Orrery window is told to
/// reload its extensions (best effort, [`crate::cmd::command::tell_app_to_reload`]), then exit 0.
/// One quiet stderr line when it did; nothing with `--json`, whose stderr lines are JSON.
fn reload_and_exit(cli: &Cli) -> ! {
    use crate::cmd::command::{Reloaded, tell_app_to_reload};
    let told = tell_app_to_reload();
    if !cli.json {
        match told {
            Reloaded::Done(_) => {
                eprintln!("{}", style::quiet("reloaded in the open Orrery window"))
            }
            Reloaded::Stale => eprintln!(
                "{}",
                style::quiet(
                    "the open Orrery window was not told: this terminal's node is gone. Press Refresh in Add-ons, or run this from a new terminal"
                )
            ),
            Reloaded::NoWindow | Reloaded::NoNode => {}
        }
    }
    Exit::Ok.exit()
}

/// Run `f` with an installer over this machine's fetchers: GitHub, npm and
/// crates.io (or their mirrors), git, and the client probe.
#[allow(clippy::too_many_arguments)]
fn installing<R>(
    cli: &Cli,
    managed: Option<&ManagedRegistry>,
    index: Option<&Index>,
    index_url: String,
    keyring: &Keyring,
    f: impl FnOnce(&Installer<'_>) -> R,
) -> R {
    let layout = layout(cli);
    let hooks = ClientProbe {
        sources: extension_sources(cli).unwrap_or_default(),
        origin: None,
        layout: layout.clone(),
    };
    installing_at(
        layout,
        &state_dir(cli),
        managed,
        index,
        index_url,
        keyring,
        &hooks,
        f,
    )
}

/// [`installing`] without a command line: into `layout`, staging under `state`.
#[allow(clippy::too_many_arguments)]
fn installing_at<R>(
    layout: Layout,
    state: &Path,
    managed: Option<&ManagedRegistry>,
    index: Option<&Index>,
    index_url: String,
    keyring: &Keyring,
    hooks: &ClientProbe,
    f: impl FnOnce(&Installer<'_>) -> R,
) -> R {
    let git = SystemGit;
    let mut github = orrery_registry::GitHub::new(&Https);
    // API answers kept by ETag beside the list's own copy.
    github.cache = Some(state.join("registry/index-cache"));
    // Test seam: a fixture GitHub (a local server, or a folder laid out like the
    // API) so the first-run and release installs are proved offline.
    if let Ok(api) = std::env::var("ORRERY_GITHUB_API") {
        github.api = api;
    }
    let fetcher = orrery_registry::HttpFetcher {
        http: &Https,
        hosts: hosts(),
        mirror: orrery_registry::DirFetcher::new(mirror_dir(state)),
    };
    let installer = Installer {
        layout,
        index,
        index_url,
        keyring,
        now: now(),
        managed,
        user_unpinned: None,
        fetcher: &fetcher,
        git: &git,
        github: Some(&github),
        hooks,
        cache: state.join("registry/cache"),
        quarantine: state.join("registry/quarantine"),
    };
    f(&installer)
}

/// One of Orrery's own, from `orrery-releases` at this Orrery's version, into
/// the user layer, saying nothing on stdout (a `--json` run's stdout is its
/// events): the first run's defaults (decision 0103). What it declares is
/// granted, as for every one of ours in the user layer (decision 0069 §5).
///
/// # Errors
///
/// Whatever the resolve, download or verify returns: offline, a missing
/// release, a hash that does not match.
pub fn install_default(
    cli: &Cli,
    id: &str,
    sources: Option<&[PathBuf]>,
    on_step: &dyn Fn(orrery_registry::InstallStep),
) -> Result<orrery_registry::InstallRecord, RegistryError> {
    install_own(cli, id, sources, on_step, true)
}

/// One of Orrery's own, already installed, to this Orrery's version (decision
/// 0121). What it could do stays; what the new version newly asks for is not
/// granted, because nobody was asked.
///
/// # Errors
///
/// As [`install_default`].
pub fn update_own(
    cli: &Cli,
    id: &str,
    on_step: &dyn Fn(orrery_registry::InstallStep),
) -> Result<orrery_registry::InstallRecord, RegistryError> {
    install_own(cli, id, None, on_step, false)
}

fn install_own(
    cli: &Cli,
    id: &str,
    sources: Option<&[PathBuf]>,
    on_step: &dyn Fn(orrery_registry::InstallStep),
    allow_all: bool,
) -> Result<orrery_registry::InstallRecord, RegistryError> {
    let source = builtin_source(id, sources)?;
    let managed = managed_registry();
    let keyring = keyring(managed.as_ref());
    let options = InstallOptions {
        target: Target::User,
        link: false,
        answers: Vec::new(),
        force: false,
        allow_all,
    };
    let record = installing(cli, managed.as_ref(), None, String::new(), &keyring, |i| {
        i.install_reporting(&source, &options, on_step)
    })?;
    // An update (no one asked) keeps the old answers.
    record_in_config(&record, &layout(cli), !allow_all);
    Ok(record)
}

/// A package already fetched and verified into `dir` (by `/extensions`, before
/// its consent, decision 0099 §6), installed into the user layer of `layout`
/// with what it declares granted (the person said yes to the list of asks),
/// and recorded as `[extensions.<id>] source`/`version` with `source`, where
/// it came from. Nothing exits: every failure is returned.
///
/// # Errors
///
/// The managed layer will not read or refuses it, or the install does.
pub(crate) fn install_fetched(
    layout: &Layout,
    state: &Path,
    dir: &Path,
    source: &Source,
    sources: &[PathBuf],
) -> Result<orrery_registry::InstallRecord, RegistryError> {
    let managed = try_managed_registry()?;
    let keyring = match managed.as_ref().and_then(|m| m.key.as_deref()) {
        Some(key) => orrery_registry::remote::configured_keyring("managed", key)?,
        None => Keyring::default(),
    };
    let options = InstallOptions {
        target: Target::User,
        link: false,
        answers: Vec::new(),
        // An update replaces the copy in place.
        force: true,
        allow_all: true,
    };
    let fetched = Source::Path {
        path: dir.to_path_buf(),
    };
    let hooks = ClientProbe {
        sources: sources.to_vec(),
        origin: Some(source.clone()),
        layout: layout.clone(),
    };
    let mut record = installing_at(
        layout.clone(),
        state,
        managed.as_ref(),
        None,
        String::new(),
        &keyring,
        &hooks,
        |i| i.install(&fetched, &options),
    )?;
    record.source = source.clone();
    record_in_config(&record, layout, false);
    // Best effort, as `orrery install`: its first session learns it otherwise.
    let _ = capture_offers(&record.path);
    Ok(record)
}

/// One of Orrery's own: the first `[registry] extensionSources` folder holding
/// `<id>/orrery.toml` when the key is set, else `orrery-releases` at this
/// Orrery's version (decision 0104 §6).
///
/// # Errors
///
/// The id is in none of the folders (naming them and `pnpm orrery:build`), or
/// this Orrery's version is not a semver.
pub(crate) fn builtin_source(
    id: &str,
    sources: Option<&[PathBuf]>,
) -> Result<Source, RegistryError> {
    match sources {
        Some(dirs) => orrery_registry::local::find(dirs, id).map(|path| Source::Path { path }),
        None => orrery_registry::github::builtin(id, env!("CARGO_PKG_VERSION")),
    }
}

/// `[registry] extensionSources` from the layers in force, checked; `None`
/// when unset. A bad value exits naming the file, the key and the fix.
pub fn extension_sources(cli: &Cli) -> Option<Vec<PathBuf>> {
    layers::resolve_quietly(cli, cli.profile.as_deref())
        .extension_sources()
        .unwrap_or_else(|e| fail(Exit::Usage, e))
}

/// `[extensions.<id>] source` and `version` in the layer it was installed
/// into (decision 0104 §8): where it came from, readable and reproducible from
/// the file (decision 0003). Best effort: the extension is installed either way.
fn record_in_config(record: &orrery_registry::InstallRecord, layout: &Layout, keep_previous: bool) {
    let path = layout
        .layer_root(record.target)
        .join(orrery_config::CONFIG_FILE);
    let id = record.ext.to_string();
    let quoted = |s: String| toml::Value::String(s).to_string();
    // What the person granted (audit #7): a load asks for nothing else. An update
    // nobody was asked about keeps the old answers: what it newly asks for waits.
    let mut granted = orrery_registry::record_of(&record.approval.granted);
    if keep_previous
        && let Some(before) =
            recorded(layout, record.target, &id).and_then(|t| t.get("granted").cloned())
    {
        let before: Vec<String> = before
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        let denied = orrery_registry::record_of(&record.approval.denied);
        let more = keep_answers(&mut granted, &denied, &before);
        if !more.is_empty() {
            Report::warning(format!(
                "{id} {} asks for more than you granted: {}",
                record.version,
                more.join(", ")
            ))
            .note("it runs without them until you say yes")
            .step("review and grant them", format!("orrery install {id}"))
            .eprint();
        }
    }
    let written = orrery_config::UserConfig::open(&path).and_then(|user| {
        let mut user = user.tagged(orrery_config::journal::FLOW);
        let source = match &record.source {
            Source::Path { path } => format!("path:{}", path.display()),
            other => other.label(),
        };
        user.set_key(&format!("extensions.{id}.source"), &quoted(source))?;
        user.set_key(
            &format!("extensions.{id}.version"),
            &quoted(record.version.to_string()),
        )?;
        let list =
            toml::Value::Array(granted.into_iter().map(toml::Value::String).collect()).to_string();
        user.set_key(&format!("extensions.{id}.granted"), &list)?;
        user.save()
    });
    if let Err(e) = written {
        Report::warning(format!(
            "{id} is installed, but its source was not recorded"
        ))
        .note(e.to_string())
        .eprint();
    }
}

/// Run the installed extension once, through the host a session uses, so what
/// it offers is cached by its executable's hash and a session need not start
/// it to know (decision 0066 §8). A package with nothing to start (a client, or
/// a runtime this build has no host for) has nothing to capture.
fn capture_offers(dir: &Path) -> Result<(), String> {
    let manifest = orrery_ext_api::ExtensionManifest::from_path(
        dir.join(orrery_registry::install::MANIFEST_FILE),
    )
    .map_err(|e| e.to_string())?;
    if manifest.is_client_only() || manifest.is_program_only() {
        return Ok(());
    }
    let ext = manifest.name.clone();
    let broker: std::sync::Arc<dyn orrery_ext_api::BrokerFacade> =
        std::sync::Arc::new(orrery_ext_api::DeniesEverything);
    let Some(host) = orrery_harness::features::host_for(&manifest.runtime, &ext, dir, broker, None)
    else {
        return Ok(());
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("no runtime to start it in: {e}"))?;
    runtime.block_on(async {
        // No cache entry yet for this executable, so the load starts it once
        // and writes one; the grant only decides which tools are disabled.
        let outcome = host
            .load(
                std::sync::Arc::new(manifest),
                orrery_proto::Grant::nothing(),
            )
            .await;
        let _ = host.unload(&ext).await;
        match outcome {
            LoadOutcome::Failed { stage, message, .. } => Err(format!("{stage:?}: {message}")),
            _ => Ok(()),
        }
    })
}

/// Whether the package has a program a session starts (what [`capture_offers`] would run).
fn starts(dir: &Path) -> bool {
    orrery_ext_api::ExtensionManifest::from_path(dir.join(orrery_registry::install::MANIFEST_FILE))
        .is_ok_and(|m| !m.is_client_only() && !m.is_program_only())
}

/// What an install may run once a package is verified and placed: nothing
/// from `post_install` (a download is not a `cargo install`), and the fixtures
/// of a client that ships some, in probe mode (plan 36 gap 2).
struct ClientProbe {
    /// `[registry] extensionSources`: where Orrery's own may come from
    /// besides its releases (decision 0106).
    sources: Vec<PathBuf>,
    /// The source the person chose, when the installer is handed a copy.
    origin: Option<Source>,
    /// Where each layer's `config.toml` is: what was granted before.
    layout: Layout,
}

/// Whether `source` is one Orrery's own extensions may come from: its
/// releases, a folder under `[registry] extensionSources`, or a signed index.
fn from_orrery(source: &Source, sources: &[PathBuf]) -> bool {
    match source {
        Source::GitHub { owner, repo, .. } => {
            (owner.as_str(), repo.as_str()) == orrery_registry::github::RELEASES
        }
        Source::Path { path } => sources
            .iter()
            .any(|dir| orrery_config::layer::encloses(dir, path)),
        Source::Registry { .. } => true,
        _ => false,
    }
}

impl PackageHooks for ClientProbe {
    fn post_install(&self, _id: &str, _dir: &Path) -> Result<(), String> {
        Ok(())
    }

    /// What the person granted it there (audit #7), so an earlier refusal
    /// is asked about again, never shown as already allowed.
    fn granted_before(&self, id: &str, target: Target) -> Option<Vec<String>> {
        let granted = recorded(&self.layout, target, id)?.get("granted")?.clone();
        granted
            .as_array()?
            .iter()
            .map(|v| v.as_str().map(str::to_owned))
            .collect()
    }

    fn admit(&self, id: &str, source: &Source) -> Result<(), String> {
        let source = self.origin.as_ref().unwrap_or(source);
        // Every one of ours, the hidden ones (claude-code, relay, acp) included.
        if !is_builtin(id) || from_orrery(source, &self.sources) {
            return Ok(());
        }
        Err(format!(
            "`{id}` is the id of one of Orrery's own extensions, but this copy comes from {}: Orrery's own install only from its releases or a folder in `[registry] extensionSources`. Run `orrery install {id}` for Orrery's, or give this package an id of its own in its orrery.toml",
            source.label()
        ))
    }

    fn probe_clients(
        &self,
        manifest: &orrery_ext_api::ExtensionManifest,
        dir: &Path,
    ) -> Result<std::collections::BTreeMap<String, orrery_ext_api::elements::Proof>, String> {
        let mut proofs = std::collections::BTreeMap::new();
        for client in manifest
            .provides
            .clients
            .iter()
            .filter(|c| c.fixtures.is_some())
        {
            let cases = orrery_ext_api::elements::probe_cases(client, dir)?;
            let proof = orrery_harness::client::probe_client(manifest, dir, client, &cases)?;
            proofs.insert(client.id.clone(), proof);
        }
        Ok(proofs)
    }
}

/// Write a refused install into the load stream, where `orrery ledger` reads.
///
/// The same event a refused **load** writes — `ext.load` with
/// `status: "skipped"` — because they are the same kind of fact and an operator
/// asking "what did this harness decide about `buildgraph`" should not have to
/// know which command was running when it was decided. Best effort: a refusal
/// that cannot be written down is still a refusal, so nothing here can turn
/// exit 4 into exit 1.
fn record_refusal(state: &Path, source: &Source, why: &RegistryError) {
    let Ok(ext) = source.provisional_id().parse::<orrery_proto::ExtId>() else {
        return;
    };
    let dir = crate::session::audit_dir(state);
    // Not named after a session, because there is no session: an install is a
    // command, not a turn. `ledger` scans every `*.jsonl` in this directory.
    let Ok(sink) = orrery_audit::FileSink::open(dir.join("install.jsonl")) else {
        return;
    };
    orrery_audit::AuditSink::append(
        &sink,
        orrery_audit::AuditEvent::ExtensionLoad {
            ext,
            status: "skipped".to_owned(),
            contributions: Vec::new(),
            problems: vec![why.to_string()],
        },
    );
}

/// An update nobody was asked about keeps the answers given `before`: `granted` is cut to
/// them, and what it newly asks for is returned, to say so.
fn keep_answers(granted: &mut Vec<String>, denied: &[String], before: &[String]) -> Vec<String> {
    // What it asks for that was never granted, whether this install's
    // defaults allowed it (an update of ours) or refused it (nobody asked).
    let more: Vec<String> = granted
        .iter()
        .chain(denied)
        .filter(|g| !before.contains(g))
        .cloned()
        .collect();
    granted.retain(|g| before.contains(g));
    more
}

/// `[extensions.<id>]` as the layer's config file holds it now.
fn recorded(layout: &Layout, target: Target, id: &str) -> Option<toml::Table> {
    let text =
        std::fs::read_to_string(layout.layer_root(target).join(orrery_config::CONFIG_FILE)).ok()?;
    let table: toml::Table = text.parse().ok()?;
    table.get("extensions")?.get(id)?.as_table().cloned()
}

/// One of Orrery's own: shipped with it, the relay (hidden, decision 0104 §4), or
/// Claude Code, which is not in `OURS` so that it still needs a person's yes (0121).
pub(crate) fn is_builtin(id: &str) -> bool {
    matches!(id, "relay" | "claude-code" | "acp") || orrery_config::layer::is_ours(id)
}

/// Extensions the binary cannot run a session without. Removing one is refused,
/// because the next command would fail with nothing to draw or run with.
pub(crate) const REQUIRED_SHIPPED: &[&str] = &["ratatui"];

/// `orrery remove <name>`.
///
/// One of ours in `~/.orrery/extensions` is not deleted: the installer put it
/// there and would only put it back. Removing it turns it off instead, by the
/// same `enabled = false` key a hand edit writes (decisions 0003, 0069 §6).
///
/// Its `[extensions.<name>]` table in the user `config.toml` is kept, so an
/// install again picks it back up; `purge_config` deletes it too. Turning one
/// of ours off keeps it whatever is asked: that table holds the `enabled = false`.
pub fn remove(cli: &Cli, name: &str, from: Option<Layer>, purge_config: bool) -> ! {
    let layout = layout(cli);
    let target = from.map(|l| match l {
        Layer::User => Target::User,
        Layer::Workspace => Target::Workspace,
    });
    let ours = ours_folder(&layout, name);
    if ours.is_some()
        && !layout
            .installed(name)
            .iter()
            .any(|(t, _)| *t != Target::User && target.is_none_or(|w| w == *t))
    {
        turn_off_shipped(cli, name, target);
    }
    match remove_folder(&layout, name, target) {
        Ok(path) => {
            println!(
                "{} {} {} {}",
                style::good("removed"),
                style::id(name),
                style::quiet("from"),
                style::path(&path.display().to_string())
            );
            if purge_config {
                let file = config_file(cli, Target::User);
                let gone = orrery_config::UserConfig::open(&file)
                    .and_then(|user| {
                        let mut user = user.tagged(orrery_config::journal::FLOW);
                        let gone = user.unset_key(&format!("extensions.\"{name}\""))?;
                        if gone {
                            user.save()?;
                        }
                        Ok(gone)
                    })
                    .unwrap_or_else(|e| fail(Exit::Kernel, e));
                println!(
                    "{} {} {}",
                    style::quiet(if gone {
                        "its configuration removed from"
                    } else {
                        "no configuration for it in"
                    }),
                    style::path(&file.display().to_string()),
                    style::quiet(&format!("[extensions.{name}]"))
                );
            }
            // Our copy shows again under the one that shadowed it, unless it
            // is turned off, which is the one thing that keeps it out.
            if ours.is_some() {
                let off = layers::resolve(cli)
                    .manifest
                    .disabled
                    .iter()
                    .any(|d| d.name == name);
                println!(
                    "{} {} {}",
                    style::quiet("our"),
                    style::id(name),
                    style::quiet(if off {
                        "stays turned off"
                    } else {
                        "is in use again"
                    })
                );
            }
            reload_and_exit(cli)
        }
        // Installed at two layers is a question, not a preference: it names
        // both and refuses rather than guessing.
        Err(e) => fail(Exit::Usage, e),
    }
}

/// `orrery ext dev <path>` (decision 0147): the folder linked into the user
/// layer of the home in use, not copied. It is checked and asked as an install
/// is (decision 0106), and its receipt records `{ ext, source: <path>,
/// development: true }`. Linking again replaces the link; a copy installed
/// under the same id is never replaced by one.
pub fn dev_link(cli: &Cli, path: &Path, yes: bool) -> ! {
    let dir = if path.is_file() {
        path.parent().unwrap_or(Path::new("."))
    } else {
        path
    };
    let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    let manifest = orrery_ext_api::ExtensionManifest::from_path(dir.join("orrery.toml"))
        .unwrap_or_else(|e| {
            fail_with(
                Exit::Usage,
                &Report::failure(e.to_string())
                    .step(
                        "link a folder that holds an orrery.toml",
                        "orrery ext dev ./my-extension",
                    )
                    .step("or start one", "orrery ext new my-extension"),
            )
        });
    let id = manifest.name.to_string();
    build_rust_views(&dir, &manifest, false);
    let dest = layout(cli).dir_for(Target::User, &id);
    let relink = is_link(&dest);
    if dest.symlink_metadata().is_ok() && !relink {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{id}` is installed as a copy at {}: linking would replace it",
                dest.display()
            ))
            .step("remove the copy", format!("orrery remove {id}"))
            .step(
                "then link the folder",
                format!("orrery ext dev {}", dir.display()),
            ),
        );
    }
    install(
        cli,
        &dir.display().to_string(),
        Some(Layer::User),
        true,
        yes,
        relink,
        None,
    )
}

/// Build the package's Rust views (decision 0157 §5). A failed build stops a
/// link only when it leaves a view with no `.wasm` at all; otherwise the last
/// good one is linked and the failure is a warning. `strict` (a rebuild) exits
/// on any failure.
fn build_rust_views(dir: &Path, manifest: &orrery_ext_api::ExtensionManifest, strict: bool) {
    match crate::cmd::ext::rust_view::build_all(dir, manifest) {
        Ok(built) => {
            for entry in built {
                println!(
                    "{} {}",
                    style::good("built"),
                    style::path(&entry.display().to_string())
                );
            }
        }
        Err(report) => {
            let unbuilt = manifest
                .views
                .values()
                .any(|v| v.rust.is_some() && !dir.join(&v.entry).is_file());
            if strict || unbuilt {
                fail_with(Exit::Usage, &report);
            }
            report.eprint();
        }
    }
}

/// `orrery ext dev --rebuild <id>`: a linked extension's Rust views built again,
/// nothing relinked; the desktop app reloads a `.wasm` that changed.
pub fn dev_rebuild(cli: &Cli, id: &str) -> ! {
    let dest = layout(cli).dir_for(Target::User, id);
    if !is_link(&dest) {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{id}` is not linked by `orrery ext dev` in this home"
            ))
            .step("link its folder first", "orrery ext dev ./my-extension"),
        );
    }
    let manifest = orrery_ext_api::ExtensionManifest::from_path(dest.join("orrery.toml"))
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    if !manifest.views.values().any(|v| v.rust.is_some()) {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{id}` has no Rust view to build"))
                .note("a Rust view names its crate: `[surface.<id>] rust = \"views/<id>\"` beside `entry = \"views/<id>.wasm\"`"),
        );
    }
    build_rust_views(&behind(&dest), &manifest, true);
    reload_and_exit(cli)
}

/// The folder a link points at: cargo resolves a crate's `path = "../…"` dependencies from where it is run, so a
/// build run through the link looked for them beside the home's `extensions/`, not beside the working copy.
fn behind(link: &Path) -> PathBuf {
    dunce::canonicalize(link).unwrap_or_else(|_| link.to_path_buf())
}

/// `orrery ext dev --off <id>`: the link removed, the folder left as it is.
pub fn dev_unlink(cli: &Cli, id: &str) -> ! {
    let layout = layout(cli);
    let dest = layout.dir_for(Target::User, id);
    if !is_link(&dest) {
        let report = if dest.symlink_metadata().is_ok() {
            Report::failure(format!(
                "`{id}` is installed as a copy, not linked by `orrery ext dev`"
            ))
            .step("remove it", format!("orrery remove {id}"))
        } else {
            Report::failure(format!("`{id}` is not linked in this home"))
                .step("see what is installed", "orrery ext list")
        };
        fail_with(Exit::Usage, &report);
    }
    match orrery_registry::install::remove(&layout, id, Some(Target::User)) {
        Ok(path) => {
            println!(
                "{} {} {} {}",
                style::good("unlinked"),
                style::id(id),
                style::quiet("from"),
                style::path(&path.display().to_string())
            );
            println!("{}", style::quiet("its folder is left as it was"));
            reload_and_exit(cli)
        }
        Err(e) => fail(Exit::Usage, e),
    }
}

/// Whether `path` is a link (a symlink, or a junction on Windows), which is
/// what `orrery ext dev` and `install --link` place.
fn is_link(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
}

/// Delete `name`'s folder at `target` (any layer when `None`), its config kept.
///
/// # Errors
///
/// Not installed, installed at two layers with no `target`, or the folder will
/// not go.
pub(crate) fn remove_folder(
    layout: &Layout,
    name: &str,
    target: Option<Target>,
) -> Result<PathBuf, RegistryError> {
    let mut removed = orrery_registry::remove(layout, name, target);
    // On Windows a running session's guest holds the directory (its working
    // directory). Without its manifest it is no extension any more, so every
    // session detaches it within its next tick (decision 0108) and lets go.
    if <orrery_platform::Os as orrery_platform::Files>::DIRS_STAY_HELD
        && matches!(removed, Err(RegistryError::Io { .. }))
    {
        for (_, dir) in layout
            .installed(name)
            .iter()
            .filter(|(t, _)| target.is_none_or(|w| w == *t))
        {
            let _ = std::fs::remove_file(dir.join("orrery.toml"));
        }
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while matches!(removed, Err(RegistryError::Io { .. })) && std::time::Instant::now() < until
        {
            std::thread::sleep(std::time::Duration::from_millis(250));
            removed = orrery_registry::remove(layout, name, target);
        }
    }
    removed
}

/// `orrery remove <one of ours>` with no other install at that layer: turn it off.
fn turn_off_shipped(cli: &Cli, name: &str, target: Option<Target>) -> ! {
    if REQUIRED_SHIPPED.contains(&name) {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{name}` is not removed: it is the terminal client, and bare `orrery` has nothing to draw with without it"
            ))
            .note("to use a replacement, install one with the same id in a workspace: it shadows ours")
            .step("see what is loaded", "orrery ext list"),
        );
    }
    let path = config_file(cli, target.unwrap_or(Target::User));
    let changed = set_enabled(&path, name, false);
    println!(
        "{} {} {} {}",
        style::good(if changed { "turned off" } else { "already off" }),
        style::id(name),
        style::quiet("in"),
        style::path(&path.display().to_string())
    );
    println!(
        "{}",
        style::quiet(&format!(
            "the folder is not deleted; `orrery install {name}` turns it back on"
        ))
    );
    reload_and_exit(cli)
}

/// The user-layer folder of one of ours (decision 0069 §5), when it is there.
pub(crate) fn ours_folder(layout: &Layout, name: &str) -> Option<PathBuf> {
    orrery_config::layer::is_ours(name)
        .then(|| layout.dir_for(Target::User, name))
        .filter(|dir| dir.join(orrery_registry::install::MANIFEST_FILE).is_file())
}

/// The config file a layer writes its keys to.
fn config_file(cli: &Cli, to: Target) -> PathBuf {
    layout(cli).layer_root(to).join(orrery_config::CONFIG_FILE)
}

/// The file holding the `enabled = false` that turns `id` off: the layer that
/// wins for the key, so turning it back on writes where it is read. `None`
/// when `id` is not turned off.
fn turned_off_at(cli: &Cli, id: &str) -> Option<PathBuf> {
    let resolved = layers::resolve(cli);
    if !resolved.manifest.disabled.iter().any(|d| d.name == id) {
        return None;
    }
    resolved
        .values
        .winner(&format!("extensions.{id}.enabled"))
        .map(|slot| slot.origin.file.clone())
}

/// `[extensions.<id>] enabled` in one config file: the key that turns an
/// extension off or on, whichever flow or hand wrote it (decision 0003). Returns
/// whether the file changed.
fn set_enabled(path: &Path, id: &str, on: bool) -> bool {
    write_enabled(path, id, on).unwrap_or_else(|e| fail(Exit::Kernel, e))
}

/// [`set_enabled`], returning the failure instead of exiting.
///
/// # Errors
///
/// The file will not read or write.
pub(crate) fn write_enabled(
    path: &Path,
    id: &str,
    on: bool,
) -> Result<bool, orrery_config::ConfigError> {
    let key = format!("extensions.{id}.enabled");
    let value = if on { "true" } else { "false" };
    let mut user = orrery_config::UserConfig::open(path)?.tagged(orrery_config::journal::FLOW);
    if user.get_key(&key).as_deref() == Some(value) {
        return Ok(false);
    }
    user.set_key(&key, value)?;
    user.save()?;
    Ok(true)
}

/// Print the grant diff the way §4.7 writes it, from the surface itself.
///
/// Rendering the `Surface` rather than the rows keeps one description of the
/// prompt: what a ratatui client draws and what this prints come from the same
/// value.
/// The reach card of each mod the package declares (decision 0124 §11): the
/// hosts, files and credentials its files use, and whether it sends prompts,
/// worked out from the files. A file the host would refuse says so here.
fn print_reach(dir: &Path) {
    for card in reach_cards(dir) {
        match card {
            Ok((head, lines)) => lines
                .into_iter()
                .fold(Report::success(head), |r, line| r.note(line))
                .eprint(),
            Err(why) => Report::warning(why)
                .note("the package is installed; this surface is refused when a session starts")
                .eprint(),
        }
    }
}

/// Each mod's reach card, worked out from the package's files: `[surface.<id>]
/// reaches` and its lines, or why a session would refuse that file.
pub(crate) fn reach_cards(dir: &Path) -> Vec<Result<(String, Vec<String>), String>> {
    let Ok(manifest) = orrery_ext_api::ExtensionManifest::from_path(dir.join("orrery.toml")) else {
        return Vec::new();
    };
    let ext = manifest.name.to_string();
    manifest
        .surfaces
        .iter()
        .map(|(id, decl)| {
            orrery_harness::load_mod(
                dir,
                &ext,
                id,
                &decl.path,
                &manifest.runtime,
                &orrery_config::Limits::default(),
            )
            .map(|file| (format!("[surface.{id}] reaches"), file.reach().lines()))
        })
        .collect()
}

/// A reach card's lines on one line: `fetches from api.github.com · reads nothing · …`.
pub(crate) fn one_line(lines: &[String]) -> String {
    lines
        .iter()
        .map(|l| {
            let words: Vec<&str> = l.split_whitespace().collect();
            // The column's label `prompts` reads twice on one line: its value says it.
            let words = if words.first() == Some(&"prompts") {
                &words[1..]
            } else {
                &words[..]
            };
            words.join(" ")
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The install's question at a terminal: what it asks for, each mod's reach
/// card, then `Install it? [y/N]`. Anything but y or yes is a no.
fn ask_consent(
    manifest: &orrery_ext_api::ExtensionManifest,
    dir: &Path,
    diff: &GrantDiff,
) -> Consent {
    println!(
        "{} {}",
        style::id(manifest.name.as_str()),
        style::strong(&manifest.version.to_string())
    );
    print_diff(diff, true);
    for card in reach_cards(dir) {
        match card {
            Ok((head, lines)) => println!("{} {}", style::strong(&head), one_line(&lines)),
            Err(why) => println!("{} {why}", style::quiet("refused at load:")),
        }
    }
    print!("Install it? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    if matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        Consent::Allow
    } else {
        Consent::Declined
    }
}

fn print_diff(diff: &GrantDiff, granted: bool) {
    let surface = diff.surface();
    let SurfaceKind::Stack { children, .. } = &surface.kind else {
        return;
    };
    for child in children {
        match &child.kind {
            SurfaceKind::Text { value, .. } => println!("{value}"),
            // The one line in the diff that is a question rather than a fact.
            SurfaceKind::Question { prompt, .. } => println!("{}", style::strong(prompt)),
            _ => {}
        }
    }
    // `--yes` is `allow_all`: the defaults were not what decided anything, so
    // saying they denied something is a sentence about a code path that did not
    // run. It read "pass --yes to grant them" **after** --yes was passed, which
    // is the kind of line that makes a person doubt the install that just
    // succeeded.
    let denied = if granted {
        0
    } else {
        diff.defaults()
            .into_iter()
            .filter(|(_, d)| *d == Decision::Deny)
            .count()
    };
    if denied > 0 && !std::io::stdin().is_terminal() {
        let _ = std::io::stdout().flush();
        Report::warning(format!(
            "{denied} capability request(s) were denied by default"
        ))
        .step("grant them", "orrery install <source> --yes")
        .note("the extension is installed either way; it can do less")
        .eprint();
    }
}

fn layout(cli: &Cli) -> Layout {
    let workspace = cli
        .workspace
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|e| fail(Exit::Usage, e)));
    let user_dir = orrery_config::layer::user_dir().unwrap_or_else(|| {
        fail_with(
            Exit::Usage,
            &Report::failure("no home directory, so there is no user layer to install into").step(
                "install into this workspace",
                "orrery install <source> --to workspace",
            ),
        )
    });
    Layout::new(user_dir, workspace)
}

/// The mirror a package's bytes are staged from.
///
/// **One answer**, asked by the installer and by `orrery registry add`. An
/// admin pinning a hash computed from a directory the installer never reads
/// would be pinning nothing, and that is exactly the shape of defect this
/// round is about.
pub fn mirror_dir(state: &Path) -> PathBuf {
    state.join("registry/mirror")
}

/// Where the installer keeps its state: `--state-dir`, else `~/.orrery`.
pub fn state_dir(cli: &Cli) -> PathBuf {
    cli.state_dir.clone().unwrap_or_else(|| {
        orrery_config::layer::user_dir().unwrap_or_else(|| PathBuf::from(".orrery"))
    })
}

/// The keys the managed layer distributes, for a command with no managed
/// registry of its own in hand. `orrery registry verify` checks against the
/// very keyring an install would.
pub fn managed_keyring() -> Keyring {
    keyring(managed_registry().as_ref())
}

fn managed_registry() -> Option<ManagedRegistry> {
    try_managed_registry().unwrap_or_else(|e| fail(Exit::Usage, e))
}

/// The managed `[registry]` table, or why it will not read.
fn try_managed_registry() -> Result<Option<ManagedRegistry>, RegistryError> {
    ManagedRegistry::read(&orrery_config::layer::managed_path())
}

/// The keys the managed layer distributes.
///
/// One key, hex, with no window of its own: the index's `expires` is what
/// bounds it. Two keys with an overlap is what plan 15 open question 1 settles
/// on, and lands with a managed schema that can express one.
fn keyring(managed: Option<&ManagedRegistry>) -> Keyring {
    let Some(key) = managed.and_then(|m| m.key.as_deref()) else {
        return Keyring::default();
    };
    orrery_registry::remote::configured_keyring("managed", key)
        .unwrap_or_else(|e| fail(Exit::Usage, e))
}

/// `[registry]` in the user layer's `config.toml`. Never a workspace layer: a
/// cloned repository must not redirect what a bare name resolves to.
fn user_registry() -> UserRegistry {
    let Some(file) = orrery_config::layer::user_dir().map(|d| d.join("config.toml")) else {
        return UserRegistry::default();
    };
    match std::fs::read_to_string(&file) {
        Ok(text) => UserRegistry::from_toml(&text, &file).unwrap_or_else(|e| fail(Exit::Usage, e)),
        Err(_) => UserRegistry::default(),
    }
}

/// `--index <path>` (with the managed or user key), else
/// [`orrery_registry::choose_index`].
fn chosen_index(managed: Option<&ManagedRegistry>, flag: Option<&Path>) -> Chosen {
    let user = user_registry();
    match flag {
        Some(path) => Chosen {
            index: path.display().to_string(),
            key: managed.and_then(|m| m.key.clone()).or(user.key),
        },
        None => {
            orrery_registry::choose_index(managed, &user).unwrap_or_else(|e| fail(Exit::Usage, e))
        }
    }
}

/// The index URL, when it names a file this build reads off disk.
///
/// "Remote" is [`orrery_registry::is_remote`] and not a second `contains`:
/// the installer asks the same question.
fn local_index(url: &str) -> Option<PathBuf> {
    if url.is_empty() || orrery_registry::is_remote(url) {
        return None;
    }
    Some(PathBuf::from(url))
}

fn read_index(path: &Path, keyring: &Keyring) -> Index {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| fail(Exit::Usage, format!("{}: {e}", path.display())));
    let index =
        Index::parse(&text, path.display().to_string()).unwrap_or_else(|e| fail(Exit::Usage, e));
    // The document signature is checked when one is next to it. An index with
    // no `.sig` is usable only for what it pins per entry, and the entry
    // signatures are checked regardless.
    let sig_path = path.with_extension("toml.sig");
    if let Ok(sig) = std::fs::read_to_string(&sig_path)
        && let Err(e) = orrery_registry::verify::verify_index(
            &index,
            &text,
            sig.trim(),
            keyring,
            &now(),
            &path.display().to_string(),
            &path.display().to_string(),
        )
    {
        fail(Exit::Denied, e);
    }
    index
}

/// Look a bare name up in a list (a file, or fetched and cached by ETag), and
/// return the source its entry names. A failure exits, naming the list.
fn resolve_listed(state: &Path, source: &Source, url: &str) -> Source {
    let list = match local_index(url) {
        Some(path) => {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| fail(Exit::Usage, format!("{}: {e}", path.display())));
            orrery_registry::List::parse(&text, &path.display().to_string())
                .unwrap_or_else(|e| fail(Exit::Usage, e))
        }
        None => {
            let fetched =
                orrery_registry::fetch_list(&Https, url, &state.join("registry/index-cache"));
            record_fetch(
                state,
                url,
                fetched.as_ref().map(|(_, text, _)| text.as_str()),
            );
            let (list, _, offline) = fetched.unwrap_or_else(|e| match e {
                RegistryError::IndexFetch { .. } => fail(Exit::Kernel, e),
                other => fail(Exit::Usage, other),
            });
            if let Some(why) = offline {
                Report::warning(format!("{url} could not be reached ({why})"))
                    .note("using the copy fetched earlier")
                    .eprint();
            }
            list
        }
    };
    let resolved = list
        .resolve(source, url)
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    println!(
        "{} {} {} {}",
        style::id(&source.label()),
        style::quiet("is listed as"),
        style::id(&resolved.label()),
        style::quiet(&format!("in {url}"))
    );
    resolved
}

/// Fetch, verify and cache the remote index; record the fetch; hand its
/// revocations to the load path. A failure exits, naming the URL.
fn fetch_remote(state: &Path, layout: &Layout, url: &str, keyring: &Keyring) -> Index {
    let fetched = orrery_registry::fetch_index(
        &Https,
        url,
        keyring,
        &now(),
        &state.join("registry/index-cache"),
    );
    record_fetch(state, url, fetched.as_ref().map(|f| f.text.as_str()));
    let fetched = fetched.unwrap_or_else(|e| match e {
        RegistryError::BadSignature { .. } | RegistryError::UnknownKey { .. } => {
            fail(Exit::Denied, e)
        }
        RegistryError::IndexFetch { .. } => fail(Exit::Kernel, e),
        other => fail(Exit::Usage, other),
    });
    if let Some(why) = &fetched.offline {
        Report::warning(format!("{url} could not be reached ({why})"))
            .note("using the copy fetched and verified earlier")
            .eprint();
    }
    // The load path reads revocations beside each layer's extensions.
    let workspace = layout.layer_root(Target::Workspace);
    let roots = std::iter::once(layout.layer_root(Target::User))
        .chain(workspace.join("extensions").is_dir().then_some(workspace));
    for root in roots {
        if let Err(e) = orrery_registry::write_revoked(&root, &fetched.index, url) {
            Report::warning(e.to_string()).eprint();
        }
    }
    fetched.index
}

/// The fetch, in the audit stream `orrery ledger` reads: the person's own
/// action (decision 0051), with a digest of what was received.
fn record_fetch(state: &Path, url: &str, fetched: Result<&str, &RegistryError>) {
    let dir = crate::session::audit_dir(state);
    let Ok(sink) = orrery_audit::FileSink::open(dir.join("install.jsonl")) else {
        return;
    };
    let (input, outcome, code) = match fetched {
        Ok(text) => (
            orrery_audit::Digest::of_bytes(text.as_bytes()),
            orrery_audit::CallOutcome::Ok,
            None,
        ),
        Err(e) => (
            orrery_audit::Digest::of_bytes(url.as_bytes()),
            orrery_audit::CallOutcome::Failed,
            Some(e.to_string()),
        ),
    };
    orrery_audit::AuditSink::append(
        &sink,
        orrery_audit::AuditEvent::PersonAction {
            action: "registry.fetch".to_owned(),
            // No session: an install is a command. The index it fetched.
            session: url.to_owned(),
            input,
            outcome,
            code,
        },
    );
}

/// npm and crates.io, or a mirror named by `ORRERY_NPM_REGISTRY` /
/// `ORRERY_CRATES_DOWNLOAD`.
pub fn hosts() -> Hosts {
    let mut hosts = Hosts::default();
    if let Ok(npm) = std::env::var("ORRERY_NPM_REGISTRY") {
        hosts.npm = npm;
    }
    if let Ok(crates) = std::env::var("ORRERY_CRATES_DOWNLOAD") {
        hosts.crates = crates;
    }
    hosts
}

/// A blocking GET over the tree's one TLS stack (the client Cloud uses, with
/// its extra CA).
pub struct Https;

impl Http for Https {
    fn get(&self, url: &str, etag: Option<&str>) -> Result<Reply, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        runtime.block_on(async {
            let mut request = orrery_relay::cloud::http_client().get(url);
            if let Some(tag) = etag {
                request = request.header("If-None-Match", tag);
            }
            let response = request.send().await.map_err(|e| e.to_string())?;
            match response.status().as_u16() {
                304 => Ok(Reply::NotModified),
                200 => {
                    let etag = response
                        .headers()
                        .get("etag")
                        .and_then(|v| v.to_str().ok())
                        .map(ToOwned::to_owned);
                    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
                    Ok(Reply::Body {
                        bytes: bytes.to_vec(),
                        etag,
                    })
                }
                status => Err(format!("HTTP {status}")),
            }
        })
    }
}

impl orrery_registry::GitHubHttp for Https {
    fn get(
        &self,
        url: &str,
        ask: orrery_registry::github::Ask<'_>,
    ) -> Result<orrery_registry::github::Answer, String> {
        use orrery_registry::github::Answer;
        // `ORRERY_GITHUB_API` naming a folder: each URL is a file in it.
        if !url.starts_with("http://") && !url.starts_with("https://") {
            let (status, body) = match std::fs::read(url) {
                Ok(bytes) => (200, bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (404, Vec::new()),
                Err(e) => return Err(format!("{url}: {e}")),
            };
            return Ok(Answer {
                status,
                body,
                ..Answer::default()
            });
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        runtime.block_on(async {
            // GitHub refuses a request with no User-Agent.
            let mut request = orrery_relay::cloud::http_client()
                .get(url)
                .header("User-Agent", concat!("orrery/", env!("CARGO_PKG_VERSION")));
            if let Some(token) = ask.token {
                request = request.bearer_auth(token);
            }
            if let Some(etag) = ask.etag {
                request = request.header("If-None-Match", etag);
            }
            let response = request.send().await.map_err(|e| e.to_string())?;
            let status = response.status().as_u16();
            let header = |name: &str| {
                response
                    .headers()
                    .get(name)
                    .and_then(|v| v.to_str().ok())
                    .map(ToOwned::to_owned)
            };
            let etag = header("etag");
            let remaining = header("x-ratelimit-remaining").and_then(|v| v.parse().ok());
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let reset_in = header("x-ratelimit-reset")
                .and_then(|v| v.parse::<u64>().ok())
                .map(|at| at.saturating_sub(now));
            let body = response.bytes().await.map_err(|e| e.to_string())?.to_vec();
            Ok(Answer {
                status,
                body,
                etag,
                remaining,
                reset_in,
            })
        })
    }
}

/// The instant every expiry is checked against.
///
/// The one place in this crate that reads a clock: everything under
/// `orrery-registry` takes the instant as an argument, which is what lets its
/// tests pin an expiry with a literal.
pub fn now() -> Timestamp {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Timestamp::parse("now", &rfc3339(secs)).unwrap_or_else(|e| fail(Exit::Kernel, e))
}

/// Seconds since the epoch, as `YYYY-MM-DDTHH:MM:SSZ`.
///
/// Written out rather than taken from a date crate, because one conversion in
/// one direction is not worth a dependency, and `orrery-registry` deliberately
/// has no clock of its own to borrow.
pub fn rfc3339(secs: u64) -> String {
    let days = secs / 86_400;
    let rest = secs % 86_400;
    let (h, m, s) = (rest / 3600, (rest % 3600) / 60, rest % 60);

    // Civil-from-days, the standard algorithm, with the era shifted so the
    // arithmetic is unsigned for every date this program can see.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// That same instant, a number of days on. What `orrery registry init` gives a
/// fresh index for its validity window, through the one clock this crate has.
pub fn plus_days(days: u64) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    rfc3339(secs.saturating_add(days.saturating_mul(86_400)))
}

/// How many steps an install of `source` says: a folder on this machine downloads nothing
/// (verifying, installing); every other source downloads first.
fn step_total(source: &Source) -> u32 {
    if matches!(source, Source::Path { .. }) {
        2
    } else {
        3
    }
}

/// One `--json` progress line on stderr: `{"step":n,"of":total,"verb":"…","id":"…"}`.
fn progress_line(step: u32, of: u32, verb: &str, id: &str) -> String {
    serde_json::json!({ "step": step, "of": of, "verb": verb, "id": id }).to_string()
}

#[cfg(test)]
mod tests {
    use super::{is_builtin, rfc3339};

    /// Audit A11: `orrery install --json` gives each step as a JSON line with its count, so the app
    /// reads progress without matching words or knowing how many steps there are.
    #[test]
    fn install_progress_is_a_json_line_with_its_own_total() {
        use std::str::FromStr as _;
        let folder = orrery_registry::Source::from_str("./my-ext").unwrap();
        let named = orrery_registry::Source::from_str("jira").unwrap();
        assert_eq!(super::step_total(&folder), 2);
        assert_eq!(super::step_total(&named), 3);
        let line: serde_json::Value =
            serde_json::from_str(&super::progress_line(2, 3, "verifying", "jira")).unwrap();
        assert_eq!(
            line,
            serde_json::json!({ "step": 2, "of": 3, "verb": "verifying", "id": "jira" })
        );
    }

    #[test]
    fn a_hidden_one_of_ours_installs_by_its_name() {
        // The welcome line names `orrery install claude-code`; it is on no list.
        assert!(is_builtin("claude-code") && is_builtin("relay"));
        assert!(!is_builtin("someone-elses"));
    }

    #[test]
    fn the_epoch_and_a_known_instant() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        // 2026-09-18T12:00:00Z
        assert_eq!(rfc3339(1_789_732_800), "2026-09-18T12:00:00Z");
    }

    /// Item 83: `--link` works without Developer Mode (a junction on Windows),
    /// and what is read through the link is the working copy.
    #[test]
    fn a_link_reads_the_working_copy() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("my-ext");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("orrery.toml"), "id = \"x\"").unwrap();
        let link = dir.path().join("linked");
        orrery_registry::install::symlink_dir(&target, &link).expect("--link links");
        assert_eq!(
            std::fs::read_to_string(link.join("orrery.toml")).unwrap(),
            "id = \"x\""
        );
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        // What a Rust view's crate names beside the working copy (`path = "../sdk"`) is found from behind the link.
        std::fs::create_dir(dir.path().join("sdk")).unwrap();
        assert!(super::behind(&link).join("../sdk").is_dir());
        assert_eq!(super::behind(&link), dunce::canonicalize(&target).unwrap());
    }
}

#[cfg(test)]
mod answers_tests {
    /// Decision 0121 §3: an update of ours that asks for a new host gets only what was granted.
    #[test]
    fn an_update_keeps_the_answers_and_names_what_it_newly_asks_for() {
        let mut granted = vec![
            "creds(anthropic)".to_owned(),
            "net(api.anthropic.com)".to_owned(),
            "net(new.example)".to_owned(),
        ];
        let before = [
            "creds(anthropic)".to_owned(),
            "net(api.anthropic.com)".to_owned(),
        ];
        let more = super::keep_answers(&mut granted, &[], &before);
        assert_eq!(granted, before);
        assert_eq!(more, ["net(new.example)"]);
    }

    /// Nobody asked (no terminal, no --yes): what is new was refused by
    /// default, and the warning still names it.
    #[test]
    fn an_unanswered_reinstall_names_what_was_refused_by_default() {
        let before = ["read(./**)".to_owned()];
        let mut granted = vec!["read(./**)".to_owned()];
        let denied = ["write(./**)".to_owned()];
        let more = super::keep_answers(&mut granted, &denied, &before);
        assert_eq!(granted, before);
        assert_eq!(more, ["write(./**)"]);
    }
}
