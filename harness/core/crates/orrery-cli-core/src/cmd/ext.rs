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
//! went, and derives the word from it. `ext list` does not start a guest: its
//! states are `stopped`, `skipped` or `degraded`, from the manifest and the
//! rules; live states come from the node. Only `ext test` reads a real
//! [`LoadOutcome`].
//!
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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::testing::load_for_test;
use orrery_harness::plan::Skip;
use orrery_proto::{Capability, Consent, Grant, LoadOutcome};
use serde::{Deserialize, Serialize};

use crate::args::{Cli, ExtCommand};
use crate::cmd::{cluster, layers};
use crate::exit::{Exit, fail};
use crate::style;

mod new;
pub(crate) mod rust_view;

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
        ExtCommand::List { watch } => list(cli, *watch),
        ExtCommand::Browse {
            query,
            updates,
            kind,
            tag,
            sort,
        } => browse(
            cli,
            &Pick {
                query: query.as_deref(),
                updates: *updates,
                kind: kind.as_deref(),
                tag: tag.as_deref(),
                sort: sort.as_deref(),
            },
        ),
        ExtCommand::Ps { watch } => ps(cli, *watch),
        ExtCommand::Show { name } => show(cli, name),
        ExtCommand::Test { path } => test(cli, path.as_deref()),
        ExtCommand::Check { dir } => check(cli, dir),
        ExtCommand::Pack {
            dir,
            lang,
            target,
            out,
        } => pack(dir, lang.as_deref(), target.as_deref(), out),
        ExtCommand::New { name, lang, view } => match view {
            Some(view) => new::dispatch_view(name, view),
            None => new::dispatch(name, lang),
        },
        ExtCommand::Dev {
            path,
            off,
            rebuild,
            yes,
        } => match (path, off, rebuild) {
            (_, Some(id), _) => crate::cmd::install::dev_unlink(cli, id),
            (_, None, Some(id)) => crate::cmd::install::dev_rebuild(cli, id),
            (Some(path), None, None) => crate::cmd::install::dev_link(cli, path, *yes),
            (None, None, None) => fail(
                Exit::Usage,
                "`orrery ext dev` takes a folder to link, `orrery ext dev ./my-extension`, or `--off <id>` to unlink one",
            ),
        },
    }
}

/// Every installed extension, with its live numbers when a node runs.
///
/// The static rows come from the manifests and the rules in force, without
/// starting anything: a listing does not start processes, so a state word
/// here says only what the manifest and policy say (`skipped`, `degraded`,
/// `stopped`). Live states come from the node's supervisor.
fn list(cli: &Cli, watch: bool) -> ! {
    let rows = static_rows(cli);
    if rows.is_empty() {
        let sep = std::path::MAIN_SEPARATOR;
        style::Report::warning(format!(
            "No extensions in ~{sep}.orrery{sep}extensions or .orrery{sep}extensions"
        ))
        .step("install one", "orrery install <source>")
        .eprint();
        Exit::Ok.exit();
    }
    ticks(cli, watch, |live, width| list_frame(&rows, live, width))
}

/// `orrery ext browse [--updates]` (decision 0100 §6): one list of every
/// extension, installed or not, the same rows `/extensions` draws. The list
/// is read once (cached by ETag; offline, the cached copy, said so); with no
/// list at all it fails with the way that needs none.
/// What `orrery ext browse` was asked to show.
struct Pick<'a> {
    query: Option<&'a str>,
    updates: bool,
    kind: Option<&'a str>,
    tag: Option<&'a str>,
    sort: Option<&'a str>,
}

impl Pick<'_> {
    fn keeps(&self, r: &orrery_registry::browse::Row) -> bool {
        (!self.updates || r.update.is_some())
            && self
                .query
                .is_none_or(|q| orrery_registry::browse::matches(r, q))
            && self
                .kind
                .is_none_or(|k| r.kinds.iter().any(|have| have.eq_ignore_ascii_case(k)))
            && self
                .tag
                .is_none_or(|t| r.keywords.iter().any(|have| have.eq_ignore_ascii_case(t)))
    }
}

fn browse(cli: &Cli, pick: &Pick) -> ! {
    let updates = pick.updates;
    if let Some(k) = pick.kind
        && ![
            "client",
            "provider",
            "session-store",
            "tools",
            "commands",
            "ui",
            "agents",
            "agent",
        ]
        .contains(&k)
    {
        fail(
            Exit::Usage,
            format!(
                "no kind `{k}`: use client, provider, session-store, tools, commands, ui, agents or agent"
            ),
        );
    }
    use orrery_registry::browse::{self, Have};
    let url = crate::ext_view::list_url().unwrap_or_else(|e| fail(Exit::Usage, e));
    let state = crate::cmd::install::state_dir(cli);
    let mut loaded = browse::load(
        &crate::cmd::install::Https,
        &url,
        &crate::ext_view::list_cache(&state),
    );
    // `[registry] extensionSources`: Orrery's own come from those folders.
    let sources = crate::cmd::install::extension_sources(cli).unwrap_or_default();
    loaded.list = orrery_registry::local::overlay(loaded.list.take(), &sources);
    if loaded.list.is_none() {
        let why = loaded
            .failed
            .clone()
            .unwrap_or_else(|| "unreachable".to_owned());
        crate::exit::fail_with(
            Exit::Kernel,
            &style::Report::failure(format!(
                "No list: {url} could not be read ({why}), and no copy is cached"
            ))
            .step("try again once online", "orrery ext browse")
            .step(
                "install without the list",
                "orrery install <git URL | folder | npm:<package>>",
            ),
        );
    }
    let mut have: Vec<Have> = compiled_in()
        .iter()
        .map(|m| Have {
            id: m.name.to_string(),
            version: m.version.to_string(),
            kinds: crate::ext_view::kinds_of(m),
            groups: group_names(m),
            dev: false,
            loaded: true,
            builtin: true,
            dir: None,
        })
        .collect();
    for found in installed(cli).into_iter().filter(|f| !f.shadowed) {
        have.push(Have {
            id: found.manifest.name.to_string(),
            version: found.manifest.version.to_string(),
            kinds: crate::ext_view::kinds_of(&found.manifest),
            groups: group_names(&found.manifest),
            dev: is_dev_link(&found.root),
            loaded: found.off.is_none(),
            builtin: found.layer == "shipped",
            dir: Some(found.root.clone()),
        });
    }
    let all = browse::rows(&have, loaded.list.as_ref());
    let counts = browse::counts(&all);
    let mut rows: Vec<&browse::Row> = all.iter().filter(|r| pick.keeps(r)).collect();
    match pick.sort {
        // Newest first; ISO dates order as text; undated last.
        Some("added") => rows.sort_by(|a, b| b.added.cmp(&a.added)),
        Some("updated") => rows.sort_by(|a, b| b.updated.cmp(&a.updated)),
        _ => {}
    }
    if cli.json {
        let json = serde_json::json!({
            "list": {
                "source": url,
                "age_secs": loaded.age_secs,
                "offline": loaded.offline,
                "failed": loaded.failed,
            },
            "extensions": rows,
            "totals": counts,
        });
        println!("{json}");
        Exit::Ok.exit();
    }
    print!(
        "{}",
        browse_frame(&rows, &counts, &loaded, updates, width())
    );
    Exit::Ok.exit()
}

/// The `ext browse` text: a mark and its word per row (● installed, ○
/// available, ↑ update), the totals, and where the list came from when it is
/// not fresh. Width-aware as `ext list`: from 90 columns every column, 60 to
/// 89 without KINDS, under 60 ID and STATE.
fn browse_frame(
    rows: &[&orrery_registry::browse::Row],
    counts: &orrery_registry::browse::Counts,
    loaded: &orrery_registry::browse::Loaded,
    updates: bool,
    width: usize,
) -> String {
    use orrery_registry::browse::age_words;
    let mut text = Vec::new();
    if rows.is_empty() {
        text.push(if updates {
            "No updates: every installed extension is on its listed version. Built-ins update with Orrery.".to_owned()
        } else {
            "The list is empty and nothing is installed: `orrery install <source>` adds one.".to_owned()
        });
    } else {
        const HEAD: [&str; 5] = ["ID", "VERSION", "STATE", "KINDS", "ABOUT"];
        let keep: &[usize] = match width {
            90.. => &[0, 1, 2, 3, 4],
            60..90 => &[0, 1, 2, 4],
            _ => &[0, 2],
        };
        let mut cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| {
                let mut state = match (&r.update, r.installed, r.loaded) {
                    (Some(v), _, _) => format!("↑ update {v}"),
                    (None, true, true) => "● installed".to_owned(),
                    (None, true, false) => "● unloaded".to_owned(),
                    (None, false, _) => "○ available".to_owned(),
                };
                if r.dev {
                    state.push_str(" · dev");
                }
                let by = if r.builtin {
                    Some("comes with Orrery")
                } else {
                    r.author.as_deref()
                };
                let about = [by, r.description.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · ");
                let kinds = r
                    .kinds
                    .iter()
                    .map(|k| k.replace('-', " "))
                    .collect::<Vec<_>>()
                    .join(", ");
                vec![r.id.clone(), r.version.clone(), state, kinds, about]
            })
            .collect();
        // ABOUT is last and the only cell cut: the rest of a row stays whole.
        if keep.contains(&4) {
            let used: usize = keep
                .iter()
                .filter(|&&c| c != 4)
                .map(|&c| {
                    cells
                        .iter()
                        .map(|r| r[c].chars().count())
                        .chain([HEAD[c].len()])
                        .max()
                        .unwrap_or(0)
                        + 2
                })
                .sum();
            let room = width.saturating_sub(used).max(10);
            for r in &mut cells {
                r[4] = clip(&r[4], room);
            }
        }
        let quiet: Vec<usize> = (0..rows.len())
            .filter(|&i| rows[i].installed && !rows[i].loaded)
            .collect();
        let groups: Vec<&[String]> = rows.iter().map(|r| r.groups.as_slice()).collect();
        text.push(grouped_table(&HEAD, &cells, &groups, keep, &quiet, width));
    }
    let mut totals = format!("{} listed · {} installed", counts.all, counts.installed);
    if counts.updates > 0 {
        totals.push_str(&format!(
            " · {} update{}",
            counts.updates,
            if counts.updates == 1 { "" } else { "s" }
        ));
    }
    if counts.unloaded > 0 {
        totals.push_str(&format!(" · {} unloaded", counts.unloaded));
    }
    text.push(totals);
    let age = loaded.age_secs.map(age_words).unwrap_or_default();
    if let Some(why) = &loaded.failed {
        text.push(format!("the list failed ({why}): showing the copy from {age} ago · `orrery ext browse` tries again"));
    } else if loaded.offline {
        text.push(format!(
            "offline: showing the list from {age} ago · installing and updating need the network"
        ));
    }
    text.join("\n") + "\n"
}

/// Every process: the kernel's, then each extension's, with what it hosts.
fn ps(cli: &Cli, watch: bool) -> ! {
    ticks(cli, watch, ps_frame)
}

/// Every extension this build has and the layers in force have installed, as
/// a listing sees it without starting one.
fn static_rows(cli: &Cli) -> Vec<ExtRow> {
    // The rules in force, because a load is gated on them. Listing an extension
    // as running while the run path was about to cut half its tools away is the
    // defect a driven acceptance run caught: a python extension asking for
    // `spawn` under a `deny = ["spawn(*)"]` was listed `ok`, and this is the
    // command a person runs to find that out.
    let engine = engine(cli);
    let managed = orrery_harness::plan::managed_registry();
    // `[extensions.<id>] resident` from config, which overrides the manifest.
    let overrides = layers::resolve(cli).placements.resident;
    let mut rows: Vec<ExtRow> = compiled_in()
        .iter()
        // A compiled-in bundle has no disk root to gate and no runtime to find
        // a host for, but policy still decides what it is granted.
        .map(|m| ExtRow {
            from: Some("built-in".to_owned()),
            ..static_row(m, &engine, None, false, &overrides)
        })
        .collect();
    for found in installed(cli) {
        // A package of clients alone is not loaded as a guest: it starts when
        // selected, so a host the guest path would want is no reason to skip it.
        let skip = (!found.manifest.is_client_only())
            .then(|| orrery_harness::plan::skip_for(&found.manifest, &found.root, managed.as_ref()))
            .flatten();
        let row = match &found.off {
            // Turned off, so nothing is loaded and the rules do not apply.
            Some(why) => ExtRow {
                state: "disabled".to_owned(),
                reason: Some(why.clone()),
                ..static_row(
                    &found.manifest,
                    &engine,
                    None,
                    orrery_config::layer::trusted_as_ours(found.at, found.manifest.name.as_str()),
                    &overrides,
                )
            },
            None => static_row(
                &found.manifest,
                &engine,
                skip.as_ref(),
                orrery_config::layer::trusted_as_ours(found.at, found.manifest.name.as_str()),
                &overrides,
            ),
        };
        // A copy a closer one hides is not loaded, whatever its manifest says.
        let row = if found.shadowed {
            ExtRow {
                state: "shadowed".to_owned(),
                reason: None,
                ..row
            }
        } else {
            row
        };
        rows.push(ExtRow {
            version: Some(found.manifest.version.to_string()),
            from: Some(found.layer.clone()),
            shadowed: found.shadowed,
            dev: is_dev_link(&found.root),
            ..row
        });
    }
    rows
}

/// One static row: `skipped` when the run path would refuse it, `degraded`
/// when the rules in force would cut something from it, else `stopped`.
fn static_row(
    manifest: &ExtensionManifest,
    granting: &dyn Granting,
    skip: Option<&Skip>,
    shipped: bool,
    overrides: &BTreeMap<String, bool>,
) -> ExtRow {
    let cut = orrery_ext_api::testing::missing(manifest, &granting.granted(manifest, shipped));
    let state = if skip.is_some() {
        "skipped"
    } else if !cut.is_empty() {
        "degraded"
    } else {
        "stopped"
    };
    let reason = match skip {
        Some(skip) => Some(skip.why.clone()),
        None if !cut.is_empty() => Some(format!(
            "a permission rule refuses {}: `orrery permissions explain` names it",
            cut.join(", ")
        )),
        None => None,
    };
    ExtRow {
        id: manifest.name.to_string(),
        runtime: manifest.runtime.to_string(),
        state: state.to_owned(),
        reason,
        resident: orrery_host::resident_of(manifest.name.as_str(), manifest.resident, overrides),
        groups: group_names(manifest),
        ..ExtRow::default()
    }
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
    for found in packages.iter().filter(|f| !f.shadowed) {
        if let Err(why) = elements.add(&found.manifest) {
            style::Report::warning(why).eprint();
        }
    }
    let package = packages
        .iter()
        .find(|f| !f.shadowed && f.manifest.name.as_str() == name);
    let hidden = packages
        .iter()
        .find(|f| f.shadowed && f.manifest.name.as_str() == name);
    // Turned off: nothing is started to ask it, so say so and say how to undo it.
    if let Some(off) = package.and_then(|f| f.off.as_ref()) {
        println!(
            "{}  {} layer",
            style::strong(name),
            package.map_or("", |f| f.layer.as_str())
        );
        println!("{}", style::quiet(off));
        style::Report::warning(format!("`{name}` is not loaded"))
            .step("turn it back on", format!("orrery install {name}"))
            .eprint();
        Exit::Ok.exit();
    }
    let declared = package.map(|f| declared_rows(&f.manifest, &elements));
    // A process extension is lazy (decision 0066): no session starts it, so it
    // is loaded alone — from the offers cache, or started once. Anything else
    // (compiled in) is what a session registers.
    let (registry, offers, outcome) = match package
        .filter(|f| !f.manifest.is_client_only())
        .and_then(|f| load_alone(cli, f))
    {
        Some(alone) => alone,
        None => {
            let session = crate::cmd::open_session(cli);
            let harness = session.harness();
            let outcome = orrery_proto::ExtId::new(name)
                .ok()
                .and_then(|id| harness.ledger().of(&id));
            (harness.registry(), harness.offers().clone(), outcome)
        }
    };
    let tools: Vec<String> = registry
        .entries()
        .filter(|e| e.r#ref.ext.as_str() == name)
        // Each tool, with its command when it has one (decision 0020).
        .map(|e| match &e.spec.command {
            Some(c) => format!("{}  /{c}  {}", e.r#ref.name, e.spec.description),
            None => format!("{}  {}", e.r#ref.name, e.spec.description),
        })
        .collect();
    let offered = offers.show(name);
    if tools.is_empty()
        && declared.as_ref().is_none_or(DeclaredRows::is_empty)
        && offered
            .as_ref()
            .is_none_or(|(a, s, c)| a.is_empty() && s.is_empty() && c.is_empty())
    {
        // A guest that refused its parameters degrades rather than failing
        // the session; say why, rather than that it offered nothing.
        let problems = match outcome {
            Some(LoadOutcome::Degraded { problems, .. }) => problems,
            Some(LoadOutcome::Failed { message, .. }) => vec![message],
            _ => Vec::new(),
        };
        if !problems.is_empty() {
            let mut report = style::Report::failure(format!("`{name}` did not load"));
            for problem in problems {
                report = report.note(problem);
            }
            report
                .step("see what is loaded", "orrery ext list")
                .eprint();
            Exit::TaskFailed.exit();
        }
        style::Report::warning(format!("`{name}` registered nothing"))
            .step("see what is loaded", "orrery ext list")
            .step(
                "declare it, if it offers on request",
                format!("[extensions.{name}] in config.toml"),
            )
            .eprint();
        Exit::Ok.exit();
    }
    match package {
        Some(f) => {
            for line in origin_lines(f, hidden) {
                println!("{line}");
            }
        }
        None => println!("{}", style::strong(name)),
    }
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

/// The first lines of `ext show`: where the extension is from, and the copy a
/// closer layer hides, dim (decision 0069 §2).
fn origin_lines(found: &Installed, hidden: Option<&Installed>) -> Vec<String> {
    let mut lines = vec![format!(
        "from      {} · {}",
        found.layer,
        found.root.display()
    )];
    if let Some(h) = hidden {
        lines.push(style::quiet(&format!(
            "shadows   {} · {}",
            h.layer,
            h.root.display()
        )));
    }
    lines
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

/// The node's answer to `extensions/status` (decision 0066 §9): every
/// extension it knows, and the kernel's own process. Absent when no node runs
/// or none answers, and the listings then show what is installed.
#[derive(Deserialize)]
struct Live {
    #[serde(default)]
    extensions: Vec<ExtRow>,
    kernel: Option<ProcRow>,
}

/// One extension as `ext list` shows it. A live cell is `None` when no node
/// answered: a listing never invents a number.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ExtRow {
    id: String,
    /// What its manifest says; the node does not, so a live row takes it from the listing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    runtime: String,
    state: String,
    pid: Option<u32>,
    memory_bytes: Option<u64>,
    cpu_percent: Option<f32>,
    uptime_secs: Option<u64>,
    restarts: Option<u32>,
    /// Kept up while idle, never parked (decision 0089): config's `resident`, else the manifest's.
    #[serde(default)]
    resident: bool,
    /// Why it is skipped, degraded or disabled, said under the table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    /// Where it comes from: `built-in`, `shipped`, `user` or `workspace`. A live
    /// row takes it from the listing's copy in use, since the node does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    /// A copy a closer layer hides (decision 0069 §2): listed under the one in use.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    shadowed: bool,
    /// Which groups of the list it is in (decision 0144): `workspace`, `agent`.
    /// A live row takes them from the listing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groups: Vec<String>,
    /// A folder linked by `orrery ext dev` (decision 0147): FROM says `dev`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    dev: bool,
}

/// One OS process: the kernel's, or the one an extension runs in.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProcRow {
    pid: u32,
    runtime: String,
    memory_bytes: Option<u64>,
    cpu_percent: Option<f32>,
    uptime_secs: Option<u64>,
    #[serde(default)]
    extensions: Vec<String>,
}

/// Where a live number is not known, and how to get it.
const HINT: &str =
    "live numbers come from `/extensions` in a session, or from a running node (`orrery node up`)";
/// What a cell shows when it has no value.
const NONE: &str = "—";
/// The longest extension id a narrow table shows; the rest is cut with `…`.
const ID_W: usize = 16;
/// The `ext list` columns, the same table `/extensions` draws (decision 0066
/// §9, decision 0069 §2). Which ones a width keeps is [`list_columns`].
const LIST_HEAD: [&str; 11] = [
    "ID", "VERSION", "FROM", "RUNTIME", "STATE", "PID", "MEM", "CPU", "UP", "RESTARTS", "RESIDENT",
];
const LIST_ALL: [usize; 11] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
/// 60 to 89 columns: CPU, UP and RESIDENT go (`--json` always says resident).
const LIST_MID: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 9];
/// Under 60 columns: ID, STATE and MEM.
const LIST_NARROW: [usize; 3] = [0, 4, 6];
/// The `ext ps` columns, and the ones a terminal under 60 columns keeps.
const PS_HEAD: [&str; 6] = ["PID", "RUNTIME", "MEM", "CPU", "UP", "EXTENSIONS"];
const PS_ALL: [usize; 6] = [0, 1, 2, 3, 4, 5];
const PS_NARROW: [usize; 2] = [0, 2];

/// The `ext list` columns a terminal of `width` keeps.
fn list_columns(width: usize) -> &'static [usize] {
    match width {
        90.. => &LIST_ALL,
        60..90 => &LIST_MID,
        _ => &LIST_NARROW,
    }
}

/// Prints a frame, and under `--watch` one every second. At a terminal the
/// frame is redrawn in place, with no scroll. Under `--json` each tick is one
/// line. A pipe gets one text frame, so `--watch` in a script does not hang.
fn ticks(
    cli: &Cli,
    watch: bool,
    frame: impl Fn(Option<&Live>, usize) -> (String, serde_json::Value),
) -> ! {
    use std::io::{IsTerminal as _, Write as _};
    let looping = watch && (cli.json || std::io::stdout().is_terminal());
    loop {
        let live = live();
        let (text, json) = frame(live.as_ref(), width());
        let mut out = std::io::stdout().lock();
        if cli.json {
            let _ = writeln!(out, "{json}");
        } else if looping {
            // Home the cursor, rewrite each line over what it held, then clear what is left.
            let _ = write!(out, "\x1b[H");
            for line in text.lines() {
                let _ = writeln!(out, "{line}\x1b[K");
            }
            let _ = write!(out, "\x1b[J");
        } else {
            let _ = write!(out, "{text}");
        }
        let _ = out.flush();
        drop(out);
        if !looping {
            Exit::Ok.exit();
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The terminal's columns: `COLUMNS` when the shell exports it, else 80.
fn width() -> usize {
    std::env::var("COLUMNS")
        .ok()
        .and_then(|c| c.parse().ok())
        .unwrap_or(80)
}

/// What the node says about its processes, when one runs on this machine and
/// answers.
fn live() -> Option<Live> {
    let file = cluster::running(&cluster::node_dir())?;
    let body = post_status(&file.http, &serde_json::json!({ "t": "extensions/status" })).ok()?;
    serde_json::from_str(&body).ok()
}

/// `POST /control` over a plain socket with short timeouts, as `orrery node
/// status` posts it: the node is local, and a status that hangs is worse than
/// one that says it could not ask.
fn post_status(base: &str, body: &serde_json::Value) -> std::io::Result<String> {
    use std::io::{Read as _, Write as _};
    let host = base
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    let addr: std::net::SocketAddr = host
        .parse()
        .map_err(|_| std::io::Error::other(format!("`{base}` is not an address")))?;
    let mut socket = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    let body = body.to_string();
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut answer = String::new();
    socket.read_to_string(&mut answer)?;
    Ok(answer
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default())
}

/// The processes a node reports: the kernel first, then one row per extension
/// process. An extension that shares a pid joins the row already there.
fn processes(live: &Live) -> Vec<ProcRow> {
    let mut procs: Vec<ProcRow> = live.kernel.iter().cloned().collect();
    for ext in &live.extensions {
        let Some(pid) = ext.pid else { continue };
        if let Some(p) = procs.iter_mut().find(|p| p.pid == pid) {
            p.extensions.push(ext.id.clone());
        } else {
            procs.push(ProcRow {
                pid,
                runtime: ext.runtime.clone(),
                memory_bytes: ext.memory_bytes,
                cpu_percent: ext.cpu_percent,
                uptime_secs: ext.uptime_secs,
                extensions: vec![ext.id.clone()],
            });
        }
    }
    procs
}

/// The `ext list` frame: the table, a line for each row that failed, the
/// totals, and the hint when no live numbers came.
fn list_frame(known: &[ExtRow], live: Option<&Live>, width: usize) -> (String, serde_json::Value) {
    // The copy in use per id: a live row, or the listing's own. The node does not
    // say where a row is from, so a live row takes its layer from the listing.
    let in_use: Vec<&ExtRow> = known.iter().filter(|k| !k.shadowed).collect();
    let from = |id: &str| {
        in_use
            .iter()
            .find(|k| k.id == id)
            .and_then(|k| k.from.clone())
    };
    let listed = |id: &str| in_use.iter().find(|k| k.id == id).copied();
    // Resident is config or manifest, which the node does not say: taken from the listing too.
    let resident = |id: &str| {
        in_use
            .iter()
            .find(|k| k.id == id)
            .is_some_and(|k| k.resident)
    };
    let rows: Vec<ExtRow> = match live {
        Some(l) => l
            .extensions
            .iter()
            .map(|e| ExtRow {
                version: in_use
                    .iter()
                    .find(|k| k.id == e.id)
                    .and_then(|k| k.version.clone()),
                from: from(&e.id),
                resident: resident(&e.id),
                groups: listed(&e.id).map(|k| k.groups.clone()).unwrap_or_default(),
                dev: listed(&e.id).is_some_and(|k| k.dev),
                ..e.clone()
            })
            .chain(
                in_use
                    .iter()
                    .filter(|k| !l.extensions.iter().any(|e| e.id == k.id))
                    .map(|k| (*k).clone()),
            )
            .collect(),
        None => in_use.iter().map(|k| (*k).clone()).collect(),
    };
    // Each hidden copy sits directly under the row in use for its id.
    let hidden: Vec<ExtRow> = known.iter().filter(|k| k.shadowed).cloned().collect();
    let mut shown: Vec<ExtRow> = Vec::new();
    for r in &rows {
        shown.push(r.clone());
        shown.extend(hidden.iter().filter(|h| h.id == r.id).cloned());
    }
    shown.extend(
        hidden
            .iter()
            .filter(|h| !rows.iter().any(|r| r.id == h.id))
            .cloned(),
    );
    let procs = live.map(processes).unwrap_or_default();
    let running = live.map(|_| {
        rows.iter()
            .filter(|r| r.state == "running" || r.state == "linked")
            .count()
    });
    let memory = live.map(|_| procs.iter().filter_map(|p| p.memory_bytes).sum::<u64>());
    let cells: Vec<Vec<String>> = shown.iter().map(ext_cells).collect();
    let quiet: Vec<usize> = (0..shown.len()).filter(|&i| shown[i].shadowed).collect();
    let keep = list_columns(width);
    let groups: Vec<&[String]> = shown.iter().map(|r| r.groups.as_slice()).collect();
    let mut text = vec![grouped_table(
        &LIST_HEAD, &cells, &groups, keep, &quiet, width,
    )];
    for r in shown
        .iter()
        .filter(|r| r.state == "crashed" || r.state == "broken")
    {
        text.push(format!(
            "{} is {}: `orrery ext show {}`",
            r.id, r.state, r.id
        ));
    }
    for r in &shown {
        if let Some(why) = &r.reason {
            text.push(format!("{} is {}: {why}", r.id, r.state));
        }
    }
    // Ids in use, then the copies hidden behind them (`· N shadowed` only when some).
    let noun = if rows.len() == 1 {
        "extension"
    } else {
        "extensions"
    };
    let hiding = if hidden.is_empty() {
        String::new()
    } else {
        format!(" · {} shadowed", hidden.len())
    };
    text.push(format!(
        "{} {noun}{hiding} · {} running · {}",
        rows.len(),
        dash(running),
        mem(memory)
    ));
    if live.is_none() {
        text.push(HINT.to_owned());
    }
    let json = serde_json::json!({
        "live": live.is_some(),
        "extensions": shown,
        "totals": {
            "installed": rows.len(),
            "running": running,
            "memory_bytes": memory,
        },
    });
    (text.join("\n"), json)
}

/// The `ext ps` frame: one row per process, or the hint when none is live.
fn ps_frame(live: Option<&Live>, width: usize) -> (String, serde_json::Value) {
    let procs = live.map(processes).unwrap_or_default();
    let text = match live {
        Some(_) => {
            let cells: Vec<Vec<String>> = procs.iter().map(proc_cells).collect();
            let keep = if width >= 60 {
                &PS_ALL[..]
            } else {
                &PS_NARROW[..]
            };
            table(&PS_HEAD, &cells, keep, &[], width)
        }
        None => HINT.to_owned(),
    };
    (
        text,
        serde_json::json!({ "live": live.is_some(), "processes": procs }),
    )
}

fn ext_cells(r: &ExtRow) -> Vec<String> {
    vec![
        r.id.clone(),
        r.version.clone().unwrap_or_else(|| NONE.to_owned()),
        if r.dev {
            "dev".to_owned()
        } else {
            r.from.clone().unwrap_or_else(|| NONE.to_owned())
        },
        r.runtime.clone(),
        r.state.clone(),
        dash(r.pid),
        mem(r.memory_bytes),
        cpu(r.cpu_percent),
        up(r.uptime_secs),
        dash(r.restarts),
        if r.resident { "yes" } else { "no" }.to_owned(),
    ]
}

fn proc_cells(p: &ProcRow) -> Vec<String> {
    let hosts = if p.extensions.is_empty() {
        NONE.to_owned()
    } else {
        p.extensions.join(", ")
    };
    vec![
        p.pid.to_string(),
        p.runtime.clone(),
        mem(p.memory_bytes),
        cpu(p.cpu_percent),
        up(p.uptime_secs),
        hosts,
    ]
}

/// A manifest's groups, as the list spells them (decision 0144).
fn group_names(m: &ExtensionManifest) -> Vec<String> {
    m.kinds().names().into_iter().map(str::to_owned).collect()
}

/// Whether the extension at `dir` is a folder linked by `orrery ext dev`
/// (decision 0147): its receipt says `development = true`.
fn is_dev_link(dir: &Path) -> bool {
    orrery_registry::pin::SupplyChainRecord::beside(dir).is_some_and(|r| r.development)
}

/// The list's groups (decision 0144), in order, each with its heading line:
/// Workspace, Orrery agent, then the rest. A row in both is in both. No
/// heading at all when no row is in a group (an older list).
fn groups_of(groups: &[&[String]]) -> Vec<(String, Vec<usize>)> {
    use orrery_ext_api::Kinds;
    let mut out = Vec::new();
    for (key, title, sentence) in [
        ("workspace", "Workspace", Kinds::WORKSPACE_SENTENCE),
        ("agent", "Orrery agent", Kinds::AGENT_SENTENCE),
    ] {
        let at: Vec<usize> = (0..groups.len())
            .filter(|&i| groups[i].iter().any(|g| g == key))
            .collect();
        if !at.is_empty() {
            out.push((
                format!("{} · {}", style::strong(title), style::quiet(sentence)),
                at,
            ));
        }
    }
    let rest: Vec<usize> = (0..groups.len())
        .filter(|&i| groups[i].is_empty())
        .collect();
    if !rest.is_empty() {
        let heading = if out.is_empty() {
            String::new()
        } else {
            style::strong("Other")
        };
        out.push((heading, rest));
    }
    out
}

/// [`table`], its rows in their groups ([`groups_of`]), each group under its
/// heading; one set of column widths for the whole table.
fn grouped_table(
    head: &[&str],
    rows: &[Vec<String>],
    groups: &[&[String]],
    keep: &[usize],
    dim: &[usize],
    width: usize,
) -> String {
    let parts = groups_of(groups);
    let order: Vec<usize> = parts
        .iter()
        .flat_map(|(_, at)| at.iter().copied())
        .collect();
    let cells: Vec<Vec<String>> = order.iter().map(|&i| rows[i].clone()).collect();
    let quiet: Vec<usize> = (0..order.len())
        .filter(|&n| dim.contains(&order[n]))
        .collect();
    let text = table(head, &cells, keep, &quiet, width);
    let mut lines = text.lines();
    let mut out: Vec<String> = lines.next().map(str::to_owned).into_iter().collect();
    for (heading, at) in &parts {
        if !heading.is_empty() {
            out.push(heading.clone());
        }
        out.extend(lines.by_ref().take(at.len()).map(str::to_owned));
    }
    out.join("\n")
}

/// A plain table: each column as wide as its widest cell, two spaces apart.
/// Only the `keep` columns, by index, show; the rows at `dim` are drawn quiet
/// (a copy a closer layer hides).
fn table(
    head: &[&str],
    rows: &[Vec<String>],
    keep: &[usize],
    dim: &[usize],
    width: usize,
) -> String {
    let mut lines: Vec<Vec<String>> = vec![keep.iter().map(|&c| head[c].to_owned()).collect()];
    // An id is what a person copies into `ext show`: whole wherever the full
    // table fits, cut only when the narrow one would not.
    let cell = |c: usize, s: &String| {
        if width < 60 && c == 0 {
            clip(s, ID_W)
        } else {
            s.clone()
        }
    };
    lines.extend(
        rows.iter()
            .map(|r| keep.iter().map(|&c| cell(c, &r[c])).collect()),
    );
    let widths: Vec<usize> = (0..keep.len())
        .map(|i| {
            lines
                .iter()
                .map(|l| l[i].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    lines
        .iter()
        .enumerate()
        .map(|(n, cells)| {
            let line = cells
                .iter()
                .zip(&widths)
                .map(|(c, &w)| format!("{c:<w$}"))
                .collect::<Vec<_>>()
                .join("  ");
            let line = line.trim_end().to_owned();
            if n == 0 {
                style::strong(&line)
            } else if dim.contains(&(n - 1)) {
                style::quiet(&line)
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `text`, cut to `max` characters with an ellipsis when it is longer.
fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        text.chars().take(max - 1).chain(['…']).collect()
    }
}

fn dash<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| NONE.to_owned(), |v| v.to_string())
}

fn mem(bytes: Option<u64>) -> String {
    bytes.map_or_else(
        || NONE.to_owned(),
        |b| format!("{:.1} MB", b as f64 / 1_048_576.0),
    )
}

fn cpu(percent: Option<f32>) -> String {
    percent.map_or_else(|| NONE.to_owned(), |p| format!("{p:.1}%"))
}

/// How long a process has been up, in the largest two units: `45s`, `2m05s`,
/// `1h02m`, `1d1h`.
fn up(secs: Option<u64>) -> String {
    let Some(s) = secs else {
        return NONE.to_owned();
    };
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m{:02}s", s / 60, s % 60),
        3600..86_400 => format!("{}h{:02}m", s / 3600, s % 3600 / 60),
        _ => format!("{}d{}h", s / 86_400, s % 86_400 / 3600),
    }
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
                &manifest,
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

/// Load one installed extension on its own, the way a session would — with
/// its `[extensions.<id>]` parameters and the offers cache — but with the mock
/// broker and no session, so nothing else (a provider, a store) has to work.
/// `None` when this build has no host for its runtime.
type Alone = (
    Arc<orrery_tools::Registry>,
    Arc<orrery_ext_api::offer::ExtRegistry>,
    Option<LoadOutcome>,
);
fn load_alone(cli: &Cli, found: &Installed) -> Option<Alone> {
    let manifest = &found.manifest;
    let offers = orrery_ext_api::offer::ExtRegistry::new();
    // The personas discovery found, as a session hands them (decision 0013).
    let resolved = layers::resolve(cli);
    let params = orrery_harness::with_agent_files(
        orrery_harness::extension_params(&resolved.values),
        &resolved.manifest,
        &resolved.root,
    );
    for (ext, params) in params {
        offers.set_config(&ext, params);
    }
    let broker: Arc<dyn orrery_ext_api::BrokerFacade> = Arc::new(
        orrery_ext_api::testing::MockBroker::new(manifest.capabilities()),
    );
    let host = orrery_harness::features::host_for(
        &manifest.runtime,
        &manifest.name,
        &found.root,
        broker,
        Some(offers.clone()),
    )?;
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
    let table = orrery_host::ExtensionTable::new();
    let outcome = runtime.block_on(table.load(host, Arc::new(manifest.clone()), found.at, grant));
    let mut registry = orrery_tools::Registry::new();
    table.register_into(&mut registry, &manifest.name);
    Some((Arc::new(registry), offers, Some(outcome)))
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
            .filter(|_| cli.workspace_named)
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
        .find(|found| !found.shadowed && found.manifest.name.as_str() == name)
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
    // The author's own folder: a grant that could never be installed fails here first.
    let bad = manifest.grant_problems();
    if !bad.is_empty() {
        let lines: Vec<String> = bad
            .iter()
            .map(|g| format!("{}: {g}", file.display()))
            .collect();
        fail(Exit::Usage, lines.join("\n"));
    }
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
    orrery_harness::features::linked_manifests()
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
    let enabled = resolved
        .manifest
        .extensions
        .iter()
        .map(|f| (f, None, false));
    // Copies a closer layer hides: listed under the one in use, never loaded.
    let hidden = resolved.manifest.shadowed.iter().map(|f| (f, None, true));
    let disabled = resolved.manifest.disabled.iter().map(|f| {
        // Where the `enabled = false` that turns it off is written: the layer
        // that wins for the key, so `orrery install` can write it back.
        let key = format!("extensions.{}.enabled", f.name);
        let file = resolved.values.winner(&key).map_or_else(
            || "config.toml".to_owned(),
            |s| s.origin.file.display().to_string(),
        );
        (
            f,
            Some(format!(
                "turned off by `[extensions.{}] enabled = false` in {file}",
                f.name
            )),
            false,
        )
    });
    for (found, off, shadowed) in enabled.chain(disabled).chain(hidden) {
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
                file,
                root,
                layer,
                at: found.layer,
                off,
                shadowed,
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

/// One installed extension: its manifest and the file it was read from.
struct Installed {
    manifest: ExtensionManifest,
    file: PathBuf,
    /// The directory its files live in — what a host would be pointed at, and
    /// what the load gate looks beside for an install receipt.
    root: PathBuf,
    /// The layer that contributed it: `shipped`, `user`, `workspace`, ...
    layer: String,
    /// The same layer, as a load is told it.
    at: orrery_proto::Layer,
    /// Why it is off, when `[extensions.<id>] enabled = false` turns it off.
    off: Option<String>,
    /// A copy a closer layer hides: listed, never the one `ext show` or `ext test` uses.
    shadowed: bool,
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
    /// What this extension gets; a `shipped` one is granted what it declared
    /// unless a rule says otherwise (plan 39 T4.4).
    fn granted(&self, manifest: &ExtensionManifest, shipped: bool) -> Vec<Capability>;
}

/// The manifest's own ask, granted in full. `ext test`.
struct SelfGranted;

impl Granting for SelfGranted {
    fn granted(&self, manifest: &ExtensionManifest, _: bool) -> Vec<Capability> {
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
    /// Each `[extensions.<id>] granted` its install kept, from the person's
    /// layers only: what the loader reads (audit #7).
    granted: std::collections::BTreeMap<String, Vec<String>>,
}

impl Granting for Policed {
    fn granted(&self, manifest: &ExtensionManifest, shipped: bool) -> Vec<Capability> {
        // The record the loader reads, read the same way (audit #7).
        let (wants, keeps_name) = orrery_registry::granted_wants(
            &manifest.capabilities(),
            self.granted.get(manifest.name.as_str()).map(Vec::as_slice),
        );
        let grant = if shipped && keeps_name {
            orrery_broker::grant_for_shipped
        } else {
            orrery_broker::grant_for
        };
        grant(
            &self.engine,
            &manifest.name,
            &wants,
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
        granted: orrery_config::placements::read(&resolved.values)
            .map(|p| p.granted)
            .unwrap_or_default(),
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
    let grants = granting.granted(manifest, false);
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

/// `orrery ext pack [dir]` (decision 0104 §11): check the folder's `orrery.toml`
/// and write the correctly named release zip. It only packs: nothing is built,
/// uploaded or listed.
fn pack(dir: &Path, lang: Option<&str>, target: Option<&str>, out: &Path) -> ! {
    match pack::run(dir, lang, target, out) {
        Ok(done) => {
            for note in &done.notes {
                eprintln!("{}", style::quiet(note));
            }
            println!("packed {} ({} files)", done.path.display(), done.files);
            println!(
                "{}",
                style::quiet(
                    "next: upload it to a release with a SHA256SUMS file (docs-site/extend/publish.md)"
                )
            );
            Exit::Ok.exit()
        }
        Err(message) => fail(Exit::Usage, message),
    }
}

/// `orrery ext check [dir]`: everything about a folder that installing, linking or `ext test`
/// would refuse or not see, listed whole, with no install, no link and no process started.
fn check(cli: &Cli, dir: &Path) -> ! {
    let found = check::run(dir);
    if cli.json {
        let line = serde_json::json!({
            "ok": found.problems.is_empty(),
            "id": found.id,
            "problems": found.problems,
            "notes": found.notes,
        });
        println!("{line}");
    } else {
        for p in &found.problems {
            println!("{} {p}", style::quiet("✗"));
        }
        for n in &found.notes {
            eprintln!("{}", style::quiet(n));
        }
        if found.problems.is_empty() {
            println!(
                "ok: {} checks clean",
                found.id.as_deref().unwrap_or("the extension")
            );
        } else {
            println!(
                "{} problem(s): fix each, then run `orrery ext check` again",
                found.problems.len()
            );
        }
    }
    if found.problems.is_empty() {
        Exit::Ok.exit()
    } else {
        Exit::TaskFailed.exit()
    }
}

/// The checks behind `ext check`, apart from printing so a test reads them.
///
/// # Limits
///
/// - A manifest that does not parse stops there: the parse reports its first refusal, and the
///   rest needs a manifest.
/// - Views are not compiled here: the JSX compiler is the app's, which the `orrery` binary does
///   not link. A syntax error shows when the app loads the view (`orrery ext dev`).
/// - Nothing from the folder runs: it is read, never executed.
mod check {
    use std::path::Path;

    use orrery_ext_api::ExtensionManifest;
    use orrery_ext_api::manifest::RuntimeKind;

    /// What `ext check` found.
    #[derive(Debug, Default)]
    pub struct Found {
        pub id: Option<String>,
        pub problems: Vec<String>,
        pub notes: Vec<String>,
    }

    pub fn run(dir: &Path) -> Found {
        let mut found = Found::default();
        let file = super::manifest_file(dir);
        let root = file.parent().unwrap_or(Path::new("."));
        let shown = file.display().to_string();
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) => {
                found.problems.push(format!(
                    "{shown}: could not be read ({e}): run `orrery ext check` in the extension's folder, or name it: `orrery ext check ./my-ext`"
                ));
                return found;
            }
        };
        let m = match ExtensionManifest::from_toml_str(&text, shown.clone()) {
            Ok(m) => m,
            Err(e) => {
                found.problems.push(e.to_string());
                return found;
            }
        };
        found.id = Some(m.name.to_string());
        found.notes.extend(m.warnings.iter().cloned());
        found
            .problems
            .extend(m.grant_problems().iter().map(|g| format!("{shown}: {g}")));
        if m.listing.title.is_some() || m.listing.description.is_some() {
            let title = m
                .listing
                .title
                .clone()
                .unwrap_or_else(|| m.name.to_string());
            let description = m.listing.description.clone().unwrap_or_default();
            found.problems.extend(
                orrery_ext_api::manifest::listing_problems(&title, &description)
                    .into_iter()
                    .map(|p| format!("{shown}: [listing] {p}")),
            );
        }
        // Every file it names is a plain file inside the folder, and a pack keeps it.
        let node = m.runtime == RuntimeKind::Node
            || m.langs.values().any(|l| l.runtime == RuntimeKind::Node)
            || m.process
                .iter()
                .chain(m.langs.values().filter_map(|l| l.process.as_ref()))
                .any(|p| super::pack::is_node(&p.command));
        let named = m.package_files();
        let leave = super::pack::Leave::new(&m, node);
        found.problems.extend(leave.refused(&named, root));
        for (rel, key) in &named {
            if !rel.starts_with("../") && std::fs::symlink_metadata(root.join(rel)).is_err() {
                found.problems.push(format!(
                    "{shown}: {key} names `{rel}`, which is not in {}: create it, or fix the path",
                    root.display()
                ));
            }
        }
        let views = m.views.len() + m.panes.len();
        if views > 0 {
            found.notes.push(format!(
                "{views} view(s) not compiled here: the app compiles them when it loads the extension (`orrery ext dev {}`)",
                root.display()
            ));
        }
        found
    }
}

/// The zip writer and the checks behind `ext pack`.
///
/// # Limits
///
/// - Packs the whole folder, minus `.git`, the output folder, `[pack] exclude`,
///   `node_modules` when no Node program runs (views only) and, for a compiled
///   language, `target/`. Links are skipped, never followed; a file the manifest
///   names that is a link, or left out, is refused.
/// - A left-out folder is counted by name up to 100 000 files, never read.
/// - A program file is checked by name only: that `./orrery-foo` exists, not that
///   it runs or was built for `--target`.
/// - No zip64: a file over 4 GiB is refused.
// shortcut: the zip writer is a copy of xtask's `package_extensions::zip`; move both into `orrery-registry` once its owner is done.
mod pack {
    use std::io::Write;
    use std::path::{Path, PathBuf};

    use flate2::Compression;
    use flate2::write::DeflateEncoder;
    use orrery_ext_api::ExtensionManifest;
    use orrery_ext_api::manifest::RuntimeKind;
    use orrery_registry::zipname::{ZipName, is_compiled};

    /// What was written.
    #[derive(Debug)]
    pub struct Packed {
        pub path: PathBuf,
        pub files: usize,
        pub notes: Vec<String>,
    }

    /// Orrery's own target for this machine (the static musl build on Linux).
    pub fn host_target() -> String {
        <orrery_platform::Os as orrery_platform::Target>::triple(std::env::consts::ARCH)
    }

    /// Check `dir` and write its zip into `out`.
    ///
    /// # Errors
    ///
    /// A sentence with the fix: no manifest, a manifest that does not load, a
    /// language it does not have, a missing program, an id or version the zip name
    /// cannot carry.
    pub fn run(
        dir: &Path,
        lang: Option<&str>,
        target: Option<&str>,
        out: &Path,
    ) -> Result<Packed, String> {
        let file = dir.join("orrery.toml");
        let text = std::fs::read_to_string(&file).map_err(|e| {
            format!(
                "no readable {}: {e}. Run `orrery ext pack` in the extension's folder, or name it: `orrery ext pack ./my-ext`",
                file.display()
            )
        })?;
        let m = ExtensionManifest::from_toml_str(&text, file.display().to_string())
            .map_err(|e| e.to_string())?;
        let bad = m.grant_problems();
        if !bad.is_empty() {
            let lines: Vec<String> = bad
                .iter()
                .map(|g| format!("{}: {g}", file.display()))
                .collect();
            return Err(lines.join("\n"));
        }

        let (lang_name, process, entry, node) = if m.langs.is_empty() {
            let name = match (lang, &m.runtime) {
                (Some(l), _) => l.to_owned(),
                (None, RuntimeKind::Node) => "node".to_owned(),
                (None, RuntimeKind::Python) => "python".to_owned(),
                (None, RuntimeKind::Wasm) => "wasm".to_owned(),
                (None, RuntimeKind::Declared) => "none".to_owned(),
                (None, RuntimeKind::Process) => {
                    return Err("this manifest names no language: add a `[lang.<name>]` table (rust, go, ...) or pass `--lang <name>`".to_owned());
                }
                (None, other) => {
                    return Err(format!(
                        "runtime `{other}` cannot be packed: add a `[lang.<name>]` table with a runtime that runs from a folder (process, node, python, wasm, none)"
                    ));
                }
            };
            (
                name,
                m.process.clone(),
                None,
                m.runtime == RuntimeKind::Node,
            )
        } else {
            let (name, l) = m
                .lang(lang)
                .map_err(|e| e.to_string())?
                .ok_or("the manifest has no language")?;
            (
                name.to_owned(),
                l.process.clone().or_else(|| m.process.clone()),
                l.entry.clone(),
                l.runtime == RuntimeKind::Node,
            )
        };

        let compiled = is_compiled(&lang_name);
        let target = match (compiled, target) {
            (true, t) => Some(t.map_or_else(host_target, str::to_owned)),
            (false, None) => None,
            (false, Some(t)) => {
                return Err(format!(
                    "`{lang_name}` has one zip for every platform: drop `--target {t}`"
                ));
            }
        };

        // The program must be in the folder: this command never builds.
        let mut program = None;
        let mut need = Vec::new();
        if let Some(p) = &process
            && (p.command.starts_with("./") || p.command.starts_with("../"))
        {
            program = Some(p.command.trim_start_matches("./").to_owned());
            need.push(p.command.trim_start_matches("./").to_owned());
        } else if compiled {
            return Err(format!(
                "`{lang_name}` is compiled: add `[process] command = \"./<your-binary>\"` (or the same under `[lang.{lang_name}]`)"
            ));
        }
        need.extend(entry);
        let node = node || process.as_ref().is_some_and(|p| is_node(&p.command));
        let leave = Leave::new(&m, node);
        let mut named = m.package_files();
        named.extend(need.iter().map(|n| (n.clone(), "the program".to_owned())));
        named.sort();
        named.dedup_by(|a, b| a.0 == b.0);
        let problems = leave.refused(&named, dir);
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        for n in &need {
            if !dir.join(n).is_file() {
                let hint = match &target {
                    Some(t) => format!("build it for {t} and copy it into {}", dir.display()),
                    None => format!("put it in {}", dir.display()),
                };
                return Err(format!(
                    "`{n}` is missing from {}: {hint}, then run `orrery ext pack` again",
                    dir.display()
                ));
            }
        }

        let name = ZipName {
            id: m.name.to_string(),
            version: m.version.clone(),
            target,
            lang: lang_name,
        };
        let file_name = name.to_string();
        if ZipName::parse(&file_name).as_ref() != Ok(&name) {
            return Err(format!(
                "`{file_name}` would not read back as id `{}`: an id is words in a-z0-9_ joined by `-`, none of them a version",
                name.id
            ));
        }

        std::fs::create_dir_all(out)
            .map_err(|e| format!("could not create {}: {e}", out.display()))?;
        let path = out.join(&file_name);
        let skip_out = std::fs::canonicalize(out)
            .ok()
            .filter(|o| std::fs::canonicalize(dir).is_ok_and(|d| o != &d && o.starts_with(&d)));
        let mut walk = Walk {
            compiled,
            skip: skip_out.as_deref(),
            leave: &leave,
            files: Vec::new(),
            left_node: 0,
            left_excluded: 0,
        };
        walk.collect(dir, dir)?;
        let mut notes = m.notes();
        if walk.left_node > 0 {
            notes.push(format!(
                "left out node_modules (no Node program): {} files",
                count(walk.left_node)
            ));
        }
        if walk.left_excluded > 0 {
            notes.push(format!(
                "left out by [pack] exclude: {} files",
                count(walk.left_excluded)
            ));
        }
        let files = walk.files;
        let mut entries = vec![("orrery.toml".to_owned(), text.into_bytes(), false)];
        for (rel, p) in files {
            let data =
                std::fs::read(&p).map_err(|e| format!("could not read {}: {e}", p.display()))?;
            let exec = program.as_deref() == Some(rel.as_str()) || has_exec_bit(&p);
            entries.push((rel, data, exec));
        }
        let bytes = zip(&entries)?;
        std::fs::write(&path, &bytes)
            .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        Ok(Packed {
            path,
            files: entries.len(),
            notes,
        })
    }

    /// Whether a `[process] command` starts Node itself (`node`, `node.exe`, a path to either).
    pub fn is_node(command: &str) -> bool {
        let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
        name.eq_ignore_ascii_case("node") || name.eq_ignore_ascii_case("node.exe")
    }

    /// Most files a left-out folder is counted to: past it the note says `N+`, so a huge
    /// `node_modules` costs a bounded walk of names, never a read.
    const COUNT_CAP: usize = 100_000;

    fn count(n: usize) -> String {
        if n >= COUNT_CAP {
            format!("{COUNT_CAP}+")
        } else {
            n.to_string()
        }
    }

    /// What a pack leaves out of the folder: `[pack] exclude`, and `node_modules` for an
    /// extension with no Node program (its views are compiled by the app, never from npm).
    pub struct Leave {
        filter: orrery_ext_api::manifest::PackFilter,
        node_modules: bool,
    }

    impl Leave {
        pub fn new(m: &ExtensionManifest, node_program: bool) -> Self {
            Self {
                filter: m.pack_filter(),
                node_modules: !node_program,
            }
        }

        /// Why the entry at `rel` (`/`-separated, from the root) is left out, if it is.
        fn why(&self, rel: &str) -> Option<Why<'_>> {
            if let Some(p) = self.filter.excludes(rel) {
                return Some(Why::Pattern(p));
            }
            (self.node_modules && rel.rsplit('/').next() == Some("node_modules"))
                .then_some(Why::NodeModules)
        }

        /// Why `rel` or a folder above it is left out.
        fn why_within(&self, rel: &str) -> Option<Why<'_>> {
            rel.match_indices('/')
                .map(|(i, _)| &rel[..i])
                .chain(std::iter::once(rel))
                .find_map(|prefix| self.why(prefix))
        }

        /// Every file the manifest names (`named`: path and key) that a pack would leave out, or
        /// that is not a plain file inside `dir` (missing, a folder, or a link, which a pack never
        /// follows), each with its fix.
        pub fn refused(&self, named: &[(String, String)], dir: &Path) -> Vec<String> {
            let mut out = Vec::new();
            for (rel, key) in named {
                match self.why_within(rel) {
                    Some(Why::Pattern(p)) => out.push(format!(
                        "`[pack] exclude` has `{p}`, which leaves out `{rel}` ({key}): narrow the pattern, or remove it"
                    )),
                    Some(Why::NodeModules) => out.push(format!(
                        "`{rel}` ({key}) is inside node_modules, which a pack leaves out for an extension with no Node program: move it out of node_modules"
                    )),
                    None => {}
                }
                // `..` never reaches here as a view or a pane (the parse refuses it); a `../` program
                // is checked by the caller, which reports it missing from the folder.
                if rel.starts_with("../") {
                    continue;
                }
                match std::fs::symlink_metadata(dir.join(rel)) {
                    Ok(meta) if meta.file_type().is_symlink() => out.push(format!(
                        "`{rel}` ({key}) is a link, which a pack never follows: put the file itself in {}",
                        dir.display()
                    )),
                    Ok(meta) if !meta.is_file() => out.push(format!(
                        "`{rel}` ({key}) is not a file: name the file, like `views/panel.tsx`"
                    )),
                    _ => {}
                }
            }
            out
        }
    }

    enum Why<'a> {
        Pattern(&'a str),
        NodeModules,
    }

    /// One walk of the folder: what goes in the zip, and how many files were left out.
    struct Walk<'a> {
        compiled: bool,
        skip: Option<&'a Path>,
        leave: &'a Leave,
        files: Vec<(String, PathBuf)>,
        left_node: usize,
        left_excluded: usize,
    }

    impl Walk<'_> {
        /// Every regular file under `dir` but the root `orrery.toml` and what is left out, sorted.
        /// Links are skipped, never followed: nothing outside the folder reaches the zip.
        fn collect(&mut self, base: &Path, dir: &Path) -> Result<(), String> {
            let mut entries: Vec<_> = std::fs::read_dir(dir)
                .map_err(|e| format!("could not read {}: {e}", dir.display()))?
                .filter_map(Result::ok)
                .collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for e in entries {
                let path = e.path();
                let Ok(kind) = e.file_type() else { continue };
                if !kind.is_dir() && !kind.is_file() {
                    continue;
                }
                let name = e.file_name();
                let rel = relative(base, &path);
                if let Some(why) = self.leave.why(&rel) {
                    let n = if kind.is_dir() {
                        count_files(&path, COUNT_CAP)
                    } else {
                        1
                    };
                    match why {
                        Why::Pattern(_) => self.left_excluded += n,
                        Why::NodeModules => self.left_node += n,
                    }
                    continue;
                }
                if kind.is_dir() {
                    let at_root = dir == base;
                    if name == ".git"
                        || (self.compiled && at_root && name == "target")
                        || self
                            .skip
                            .is_some_and(|s| std::fs::canonicalize(&path).is_ok_and(|p| p == s))
                    {
                        continue;
                    }
                    self.collect(base, &path)?;
                } else if rel != "orrery.toml" {
                    self.files.push((rel, path));
                }
            }
            Ok(())
        }
    }

    /// `path` from `base`, `/`-separated.
    fn relative(base: &Path, path: &Path) -> String {
        let rel = path.strip_prefix(base).unwrap_or(path);
        let parts: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        parts.join("/")
    }

    /// Regular files under `dir`, by name only, up to `cap`. Links are not followed.
    fn count_files(dir: &Path, cap: usize) -> usize {
        let mut n = 0;
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in entries.flatten() {
                match e.file_type() {
                    Ok(k) if k.is_dir() => stack.push(e.path()),
                    Ok(k) if k.is_file() => n += 1,
                    _ => {}
                }
                if n >= cap {
                    return n;
                }
            }
        }
        n
    }

    fn has_exec_bit(p: &Path) -> bool {
        <orrery_platform::Os as orrery_platform::Files>::is_executable(p)
    }

    /// A deflated zip, every time 1980-01-01 00:00, made by Unix (so the mode survives).
    fn zip(entries: &[(String, Vec<u8>, bool)]) -> Result<Vec<u8>, String> {
        const DOS_DATE: u16 = (1 << 5) | 1;
        let big = |n: usize| {
            u32::try_from(n).map_err(|_| "a file over 4 GiB needs zip64, which is not written")
        };
        let mut out = Vec::new();
        let mut central = Vec::new();
        let le16 = |v: &mut Vec<u8>, n: u16| v.extend_from_slice(&n.to_le_bytes());
        let le32 = |v: &mut Vec<u8>, n: u32| v.extend_from_slice(&n.to_le_bytes());
        for (path, data, executable) in entries {
            let mut crc = flate2::Crc::new();
            crc.update(data);
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
            enc.write_all(data).map_err(|e| e.to_string())?;
            let packed = enc.finish().map_err(|e| e.to_string())?;
            let offset = big(out.len())?;
            let (csize, size) = (big(packed.len())?, big(data.len())?);
            let name = path.as_bytes();
            let nlen = u16::try_from(name.len()).map_err(|_| format!("`{path}` is too long"))?;

            le32(&mut out, 0x0403_4b50);
            for n in [20, 0, 8, 0, DOS_DATE] {
                le16(&mut out, n);
            }
            for n in [crc.sum(), csize, size] {
                le32(&mut out, n);
            }
            le16(&mut out, nlen);
            le16(&mut out, 0);
            out.extend_from_slice(name);
            out.extend_from_slice(&packed);

            le32(&mut central, 0x0201_4b50);
            for n in [0x0314, 20, 0, 8, 0, DOS_DATE] {
                le16(&mut central, n);
            }
            for n in [crc.sum(), csize, size] {
                le32(&mut central, n);
            }
            for n in [nlen, 0, 0, 0, 0] {
                le16(&mut central, n);
            }
            let mode: u32 = if *executable { 0o100_755 } else { 0o100_644 };
            le32(&mut central, mode << 16);
            le32(&mut central, offset);
            central.extend_from_slice(name);
        }
        let count = u16::try_from(entries.len()).map_err(|_| "too many entries".to_owned())?;
        let (cd_size, cd_offset) = (big(central.len())?, big(out.len())?);
        out.extend_from_slice(&central);
        le32(&mut out, 0x0605_4b50);
        for n in [0, 0, count, count] {
            le16(&mut out, n);
        }
        le32(&mut out, cd_size);
        le32(&mut out, cd_offset);
        le16(&mut out, 0);
        Ok(out)
    }

    /// The entry names of a zip written here (end of central directory, then the directory).
    #[cfg(test)]
    pub fn names_in(zip: &[u8]) -> Vec<String> {
        let eocd = zip.len() - 22;
        let count = u16::from_le_bytes([zip[eocd + 10], zip[eocd + 11]]) as usize;
        let mut at = u32::from_le_bytes(zip[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
        let mut names = Vec::new();
        for _ in 0..count {
            let n = u16::from_le_bytes([zip[at + 28], zip[at + 29]]) as usize;
            names.push(String::from_utf8(zip[at + 46..at + 46 + n].to_vec()).unwrap());
            at += 46 + n;
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1_048_576;

    /// A long id is whole in the full table and cut only in the narrow one.
    #[test]
    fn a_long_id_is_whole_unless_the_table_is_narrow() {
        let rows = vec![
            LIST_HEAD
                .iter()
                .enumerate()
                .map(|(i, _)| {
                    if i == 0 {
                        "example-workspace-census".to_owned()
                    } else {
                        NONE.to_owned()
                    }
                })
                .collect::<Vec<_>>(),
        ];
        assert!(table(&LIST_HEAD, &rows, &LIST_ALL, &[], 100).contains("example-workspace-census"));
        let narrow = table(&LIST_HEAD, &rows, &LIST_NARROW, &[], 40);
        assert!(narrow.contains("example-workspa…"), "{narrow}");
    }

    fn ext(id: &str, state: &str, pid: Option<u32>, mb: Option<u64>) -> ExtRow {
        ExtRow {
            id: id.to_owned(),
            runtime: "node".to_owned(),
            state: state.to_owned(),
            pid,
            memory_bytes: mb.map(|m| m * MB),
            cpu_percent: pid.map(|_| 0.5),
            uptime_secs: pid.map(|_| 3725),
            restarts: Some(0),
            ..ExtRow::default()
        }
    }

    /// One running extension, one crashed one, and the kernel.
    fn live() -> Live {
        Live {
            kernel: Some(ProcRow {
                pid: 100,
                runtime: "kernel".to_owned(),
                memory_bytes: Some(40 * MB),
                cpu_percent: Some(1.0),
                uptime_secs: Some(90_000),
                extensions: Vec::new(),
            }),
            extensions: vec![
                ext("git", "running", Some(201), Some(12)),
                ext("lsp", "crashed", None, None),
            ],
        }
    }

    fn known() -> Vec<ExtRow> {
        vec![
            ext("git", "stopped", None, None),
            ext("lsp", "skipped", None, None),
        ]
    }

    /// Decision 0144: the list is grouped under the fixed sentences, the
    /// header stays first, a row in both groups shows in both; a live row
    /// takes its groups from the listing. Decision 0147: a link says `dev`.
    #[test]
    fn the_list_groups_by_kind_and_says_dev() {
        let group = |id: &str, g: &[&str], dev: bool| ExtRow {
            groups: g.iter().map(|s| (*s).to_owned()).collect(),
            dev,
            from: Some("user".to_owned()),
            ..ext(id, "stopped", None, None)
        };
        let grouped = vec![
            group("changes", &["workspace"], true),
            group("git", &["workspace", "agent"], false),
            group("lsp", &["agent"], false),
            group("ratatui", &[], false),
        ];
        let (text, json) = list_frame(&grouped, Some(&live()), 100);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("ID"), "{text}");
        let at = |s: &str| {
            lines
                .iter()
                .position(|l| l.contains(s))
                .unwrap_or_else(|| panic!("{s}: {text}"))
        };
        assert!(at("Works with every agent") < at("changes "));
        assert!(
            at("changes ")
                < at(
                    "Only for Orrery's own agent. Does nothing for the other agents in your tabs."
                )
        );
        assert_eq!(
            lines.iter().filter(|l| l.starts_with("git ")).count(),
            2,
            "in both: {text}"
        );
        assert!(at("Other") < at("ratatui "));
        assert!(lines[at("changes ")].contains(" dev "), "{text}");
        let git = json["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == "git")
            .unwrap();
        assert_eq!(
            git["groups"],
            serde_json::json!(["workspace", "agent"]),
            "live rows keep the listing's groups"
        );
        // No groups anywhere: the plain table, no headings.
        let (plain, _) = list_frame(&known(), None, 100);
        assert!(
            !plain.contains("Other") && !plain.contains("Works with"),
            "{plain}"
        );
    }

    #[test]
    fn at_80_columns_every_column_fits() {
        let (text, _) = list_frame(&known(), Some(&live()), 80);
        for line in text.lines() {
            assert!(line.chars().count() <= 80, "too wide: {line}");
        }
        let head = text.lines().next().expect("a header");
        for &c in list_columns(80) {
            assert!(
                head.contains(LIST_HEAD[c]),
                "`{}` missing: {head}",
                LIST_HEAD[c]
            );
        }
        assert!(!head.contains("CPU") && !head.contains("UP "), "{head}");
        assert!(head.contains("FROM") && head.contains("RESTARTS"), "{head}");
        assert!(!head.contains("RESIDENT"), "{head}");
    }

    #[test]
    fn at_40_columns_only_id_state_and_mem() {
        let (text, _) = list_frame(&known(), Some(&live()), 40);
        let head = text.lines().next().expect("a header");
        assert!(head.contains("ID") && head.contains("STATE") && head.contains("MEM"));
        assert!(
            !head.contains("RUNTIME") && !head.contains("RESTARTS") && !head.contains("FROM"),
            "{head}"
        );
        for line in text.lines() {
            assert!(line.chars().count() <= 40, "too wide: {line}");
        }
    }

    #[test]
    fn states_are_words_and_a_failed_row_names_its_fix() {
        let (text, _) = list_frame(&known(), Some(&live()), 80);
        assert!(
            text.contains("running") && text.contains("crashed"),
            "{text}"
        );
        assert!(
            text.contains("lsp is crashed: `orrery ext show lsp`"),
            "{text}"
        );
    }

    /// Decision 0089: a resident row says so (a column from 90, always in `--json`),
    /// and a live row takes it from the listing.
    #[test]
    fn resident_is_a_wide_column_and_always_in_json() {
        let known = vec![
            ExtRow {
                resident: true,
                ..ext("git", "stopped", None, None)
            },
            ext("lsp", "skipped", None, None),
            ExtRow {
                resident: true,
                from: Some("workspace".to_owned()),
                ..ext("ci-watch-pane-long", "stopped", None, None)
            },
        ];
        let (text, json) = list_frame(&known, Some(&live()), 80);
        for line in text.lines() {
            assert!(line.chars().count() <= 80, "too wide: {line}");
        }
        let head = text.lines().next().expect("a header");
        assert!(
            !head.contains("RESIDENT"),
            "80 columns keep RESTARTS: {head}"
        );
        let (wide, _) = list_frame(&known, Some(&live()), 140);
        assert!(
            wide.lines().next().expect("a header").contains("RESIDENT"),
            "{wide}"
        );
        let rows = json["extensions"].as_array().expect("rows");
        let by_id = |id: &str| rows.iter().find(|r| r["id"] == id).expect("the row");
        assert_eq!(by_id("ci-watch-pane-long")["resident"], true);
        assert_eq!(by_id("lsp")["resident"], false);
        assert_eq!(
            by_id("git")["resident"],
            true,
            "a live row takes it from the listing"
        );
    }

    #[test]
    fn totals_count_running_and_sum_every_process() {
        let (text, _) = list_frame(&known(), Some(&live()), 80);
        // The kernel's 40 MB and the extension's 12 MB.
        assert!(
            text.contains("2 extensions · 1 running · 52.0 MB"),
            "{text}"
        );
    }

    #[test]
    fn an_installed_extension_the_node_never_met_keeps_its_static_row() {
        let mut known = known();
        known.push(ext("theme", "stopped", None, None));
        let (_, json) = list_frame(&known, Some(&live()), 80);
        let ids: Vec<&str> = json["extensions"]
            .as_array()
            .expect("rows")
            .iter()
            .map(|r| r["id"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(
            ids,
            ["git", "lsp", "theme"],
            "live rows first, then the rest"
        );
        assert_eq!(json["extensions"][0]["state"], "running");
    }

    #[test]
    fn the_harness_answer_parses_as_live() {
        let answer = orrery_harness::status::aggregate([vec![orrery_host::ExtStatus {
            pid: Some(std::process::id()),
            ..orrery_host::ExtStatus::new("builtin".parse().unwrap(), "native", "linked")
        }]]);
        let live: Live = serde_json::from_value(serde_json::to_value(&answer).unwrap())
            .expect("the node's answer is what the listing reads");
        assert_eq!(live.extensions[0].state, "linked");
        assert_eq!(
            live.kernel.as_ref().expect("the kernel row").runtime,
            "kernel"
        );
        // A linked extension shares the kernel's process row.
        assert_eq!(processes(&live).len(), 1);
    }

    #[test]
    fn a_static_listing_says_dash_and_names_the_hint() {
        let (text, json) = list_frame(&known(), None, 80);
        assert!(text.contains("2 extensions · — running · —"), "{text}");
        assert!(text.contains(HINT), "{text}");
        assert_eq!(json["live"], false);
        assert!(json["totals"]["running"].is_null());
    }

    /// A copy a closer layer hides sits directly under the row in use, quiet,
    /// with its own layer, and the totals count it apart from the ids in use.
    #[test]
    fn a_shadowed_copy_sits_under_its_row_and_totals_count_it_apart() {
        let in_use = ExtRow {
            from: Some("workspace".into()),
            ..ext("git", "stopped", None, None)
        };
        let hidden = ExtRow {
            from: Some("user".into()),
            shadowed: true,
            state: "shadowed".into(),
            ..ext("git", "stopped", None, None)
        };
        let other = ExtRow {
            from: Some("user".into()),
            ..ext("mail", "stopped", None, None)
        };
        let (text, json) = list_frame(&[in_use, hidden, other], None, 80);
        let rows = json["extensions"].as_array().expect("rows");
        assert_eq!(rows[0]["from"], "workspace", "{json}");
        assert_eq!(rows[1]["state"], "shadowed", "{json}");
        assert_eq!(rows[1]["shadowed"], true, "{json}");
        assert!(
            rows[0].get("shadowed").is_none(),
            "only a copy says so: {json}"
        );
        assert_eq!(rows[2]["id"], "mail", "{json}");
        assert!(
            text.contains("2 extensions · 1 shadowed · — running · —"),
            "{text}"
        );
        let copy = text
            .lines()
            .find(|l| l.contains("shadowed") && l.contains("user"))
            .expect("the copy row");
        assert!(copy.contains("git") && !copy.contains("RESTARTS"), "{copy}");
    }

    /// `ext show` says where the extension is from, and the copy it hides, dim.
    #[test]
    fn show_says_from_and_what_it_shadows() {
        let src = "api = \"orrery-ext/1\"
runtime = \"node\"

[extension]
id = \"git\"
version = \"1.0.0\"

[provides]
tools = [\"graph\"]

[requires]
read = [\"./**\"]
";
        let copy = |layer: &str, root: &str, at: orrery_proto::Layer, shadowed: bool| Installed {
            manifest: ExtensionManifest::from_toml_str(src, "orrery.toml".to_owned())
                .expect("a manifest"),
            file: PathBuf::from("orrery.toml"),
            root: PathBuf::from(root),
            layer: layer.to_owned(),
            at,
            off: None,
            shadowed,
        };
        let user = copy(
            "user",
            "/home/u/.orrery/extensions/git",
            orrery_proto::Layer::User,
            false,
        );
        let shipped = copy(
            "shipped",
            "/opt/orrery/extensions/git",
            orrery_proto::Layer::Shipped,
            true,
        );
        let lines = origin_lines(&user, Some(&shipped));
        assert_eq!(lines[0], "from      user · /home/u/.orrery/extensions/git");
        assert!(
            lines[1].contains("shadows   shipped · /opt/orrery/extensions/git"),
            "{lines:?}"
        );
        assert_eq!(origin_lines(&user, None).len(), 1);
    }

    #[test]
    fn list_json_adds_fields_and_stays_one_line() {
        let (_, json) = list_frame(&known(), Some(&live()), 80);
        assert_eq!(json["live"], true);
        assert_eq!(json["totals"]["installed"], 2);
        assert_eq!(json["totals"]["running"], 1);
        assert_eq!(json["totals"]["memory_bytes"], 52 * MB);
        let row = &json["extensions"][0];
        for key in [
            "id",
            "runtime",
            "state",
            "pid",
            "memory_bytes",
            "cpu_percent",
            "uptime_secs",
            "restarts",
        ] {
            assert!(row.get(key).is_some(), "`{key}` missing: {row}");
        }
        assert!(!json.to_string().contains('\n'));
    }

    #[test]
    fn ps_puts_the_kernel_first_and_groups_by_pid() {
        let (text, json) = ps_frame(Some(&live()), 80);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[1].starts_with("100"), "kernel first: {text}");
        assert!(lines[2].contains("git"), "{text}");
        assert_eq!(json["processes"][0]["pid"], 100);
        assert_eq!(json["processes"][1]["extensions"][0], "git");
        assert_eq!(json["processes"].as_array().map(Vec::len), Some(2));
    }

    #[test]
    fn ps_without_a_node_says_so() {
        let (text, json) = ps_frame(None, 80);
        assert_eq!(text, HINT);
        assert_eq!(json["live"], false);
        assert_eq!(json["processes"], serde_json::json!([]));
    }

    // `ext pack` (decision 0104 §11).

    const PACKABLE: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "git"
version = "0.2.1"

[lang.node]
runtime = "node"
entry   = "dist/index.js"

[lang.rust]
runtime = "process"
command = "./git"
channel = "pipe"
"#;

    /// A folder with the manifest, the compiled program and the node bundle.
    fn packable() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("orrery.toml"), PACKABLE).unwrap();
        std::fs::write(dir.path().join("git"), "bin").unwrap();
        std::fs::create_dir_all(dir.path().join("dist")).unwrap();
        std::fs::write(dir.path().join("dist/index.js"), "js").unwrap();
        dir
    }

    #[test]
    fn pack_a_compiled_language_names_the_target() {
        let dir = packable();
        let out = tempfile::tempdir().unwrap();
        let done = pack::run(
            dir.path(),
            Some("rust"),
            Some("aarch64-apple-darwin"),
            out.path(),
        )
        .unwrap();
        assert_eq!(
            done.path.file_name().unwrap(),
            "git-0.2.1-aarch64-apple-darwin-rust.zip"
        );
        let names = pack::names_in(&std::fs::read(&done.path).unwrap());
        assert_eq!(names, ["orrery.toml", "dist/index.js", "git"]);
    }

    #[test]
    fn pack_a_platform_free_language_has_no_target_and_refuses_one() {
        let dir = packable();
        let out = tempfile::tempdir().unwrap();
        let done = pack::run(dir.path(), Some("node"), None, out.path()).unwrap();
        assert_eq!(done.path.file_name().unwrap(), "git-0.2.1-node.zip");
        let err = pack::run(
            dir.path(),
            Some("node"),
            Some("x86_64-pc-windows-msvc"),
            out.path(),
        )
        .unwrap_err();
        assert!(err.contains("drop `--target"), "{err}");
    }

    #[test]
    fn pack_defaults_to_the_first_language_and_this_machines_target() {
        let dir = packable();
        let out = tempfile::tempdir().unwrap();
        let done = pack::run(dir.path(), None, None, out.path()).unwrap();
        assert_eq!(
            done.path.file_name().unwrap().to_string_lossy(),
            format!("git-0.2.1-{}-rust.zip", pack::host_target())
        );
    }

    #[test]
    fn pack_refuses_a_missing_program_with_the_fix() {
        let dir = packable();
        std::fs::remove_file(dir.path().join("git")).unwrap();
        let out = tempfile::tempdir().unwrap();
        let err = pack::run(
            dir.path(),
            Some("rust"),
            Some("x86_64-unknown-linux-musl"),
            out.path(),
        )
        .unwrap_err();
        assert!(
            err.contains("`git` is missing")
                && err.contains("build it for x86_64-unknown-linux-musl"),
            "{err}"
        );
        assert!(std::fs::read_dir(out.path()).unwrap().next().is_none());
        let err = pack::run(dir.path(), Some("go"), None, out.path()).unwrap_err();
        assert!(
            err.contains("rust") && err.contains("node"),
            "names the languages there are: {err}"
        );
    }

    #[test]
    fn pack_into_the_folder_itself_does_not_pack_the_zip() {
        let dir = packable();
        let out = dir.path().join("dist-zips");
        let first = pack::run(dir.path(), Some("node"), None, &out).unwrap();
        let again = pack::run(dir.path(), Some("node"), None, &out).unwrap();
        assert_eq!(first.files, again.files, "the output folder is left out");
    }

    const VIEWS_ONLY: &str = "[extension]\napi = \"orrery-ext/2\"\nname = \"notes\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.notes]\nentry = \"views/notes.tsx\"\n";

    /// A views-only folder with a `node_modules` (the editor's types) and a log beside the view.
    fn views_only(extra: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("orrery.toml"),
            format!("{VIEWS_ONLY}{extra}"),
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("views")).unwrap();
        std::fs::write(
            dir.path().join("views/notes.tsx"),
            "export default () => null;",
        )
        .unwrap();
        std::fs::write(dir.path().join("views/debug.log"), "log").unwrap();
        std::fs::create_dir_all(dir.path().join("node_modules/@types/x")).unwrap();
        std::fs::write(dir.path().join("node_modules/@types/x/index.d.ts"), "").unwrap();
        std::fs::write(dir.path().join("node_modules/a.js"), "").unwrap();
        dir
    }

    #[test]
    fn pack_leaves_node_modules_out_of_a_views_only_extension_and_says_so() {
        let dir = views_only("");
        let out = tempfile::tempdir().unwrap();
        let done = pack::run(dir.path(), None, None, out.path()).unwrap();
        let names = pack::names_in(&std::fs::read(&done.path).unwrap());
        assert_eq!(names, ["orrery.toml", "views/debug.log", "views/notes.tsx"]);
        assert!(
            done.notes
                .iter()
                .any(|n| n == "left out node_modules (no Node program): 2 files"),
            "{:?}",
            done.notes
        );
    }

    #[test]
    fn pack_keeps_node_modules_for_a_node_program() {
        let dir = packable();
        std::fs::create_dir_all(dir.path().join("node_modules/sdk")).unwrap();
        std::fs::write(dir.path().join("node_modules/sdk/index.js"), "").unwrap();
        let out = tempfile::tempdir().unwrap();
        let done = pack::run(dir.path(), Some("node"), None, out.path()).unwrap();
        let names = pack::names_in(&std::fs::read(&done.path).unwrap());
        assert!(
            names.contains(&"node_modules/sdk/index.js".to_owned()),
            "{names:?}"
        );
    }

    #[test]
    fn pack_exclude_leaves_out_its_patterns_in_one_walk() {
        let dir = views_only("\n[pack]\nexclude = [\"*.log\"]\n");
        let out = tempfile::tempdir().unwrap();
        let done = pack::run(dir.path(), None, None, out.path()).unwrap();
        let names = pack::names_in(&std::fs::read(&done.path).unwrap());
        assert_eq!(names, ["orrery.toml", "views/notes.tsx"]);
        assert!(
            done.notes
                .iter()
                .any(|n| n == "left out by [pack] exclude: 1 files"),
            "{:?}",
            done.notes
        );
    }

    #[test]
    fn pack_refuses_to_exclude_a_file_the_manifest_names() {
        let dir = views_only("\n[pack]\nexclude = [\"views\"]\n");
        let out = tempfile::tempdir().unwrap();
        let err = pack::run(dir.path(), None, None, out.path()).unwrap_err();
        assert!(
            err.contains("`[pack] exclude` has `views`, which leaves out `views/notes.tsx` ([surface.notes] entry)")
                && err.contains("narrow the pattern"),
            "{err}"
        );
        assert!(
            std::fs::read_dir(out.path()).unwrap().next().is_none(),
            "nothing written"
        );
    }

    #[test]
    fn pack_and_check_refuse_a_grant_outside_the_workspace() {
        let dir = views_only("\n[requires]\nread = [\"~/notes\"]\nwrite = [\"$WORKSPACE/../x\"]\n");
        let out = tempfile::tempdir().unwrap();
        let err = pack::run(dir.path(), None, None, out.path()).unwrap_err();
        assert!(
            err.contains("grant `~/notes` in [requires] read")
                && err.contains("$WORKSPACE/notes/**"),
            "{err}"
        );
        let found = check::run(dir.path());
        assert_eq!(
            found.problems.len(),
            2,
            "every problem, not the first: {:?}",
            found.problems
        );
        assert!(
            found.problems[1]
                .contains("grant `$WORKSPACE/../x` in [requires] write: it names `..`"),
            "{:?}",
            found.problems
        );
    }

    #[test]
    fn check_passes_a_good_folder_and_names_what_it_did_not_compile() {
        let dir = views_only("");
        let found = check::run(dir.path());
        assert_eq!(found.problems, Vec::<String>::new());
        assert_eq!(found.id.as_deref(), Some("notes"));
        assert!(
            found
                .notes
                .iter()
                .any(|n| n.starts_with("1 view(s) not compiled here")),
            "{:?}",
            found.notes
        );
    }

    #[test]
    fn check_lists_every_missing_or_left_out_file_with_its_fix() {
        let dir =
            views_only("[pane.board]\nentry = \"node_modules/board.tsx\"\ntitle = \"Board\"\n");
        std::fs::remove_file(dir.path().join("views/notes.tsx")).unwrap();
        let found = check::run(dir.path());
        let all = found.problems.join("\n");
        assert!(
            all.contains("[surface.notes] entry names `views/notes.tsx`, which is not in"),
            "{all}"
        );
        assert!(
            all.contains("`node_modules/board.tsx` ([pane.board] entry) is inside node_modules"),
            "{all}"
        );
    }

    #[test]
    fn check_stops_at_a_manifest_that_does_not_parse() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("orrery.toml"),
            "[extension]\napi = \"orrery-ext/2\"\n",
        )
        .unwrap();
        let found = check::run(dir.path());
        assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
        assert!(found.id.is_none());
        let none = check::run(&dir.path().join("missing"));
        assert!(
            none.problems[0].contains("could not be read"),
            "{:?}",
            none.problems
        );
    }

    #[cfg(unix)]
    #[test]
    fn pack_never_follows_a_link_out_of_the_folder() {
        let dir = views_only("");
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret"), "s").unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("secret"),
            dir.path().join("views/secret"),
        )
        .unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("linked")).unwrap();
        let out = tempfile::tempdir().unwrap();
        let done = pack::run(dir.path(), None, None, out.path()).unwrap();
        let names = pack::names_in(&std::fs::read(&done.path).unwrap());
        assert!(
            !names
                .iter()
                .any(|n| n.contains("secret") || n.starts_with("linked")),
            "{names:?}"
        );
    }

    #[test]
    fn uptime_reads_as_a_compact_word() {
        assert_eq!(up(Some(45)), "45s");
        assert_eq!(up(Some(125)), "2m05s");
        assert_eq!(up(Some(3725)), "1h02m");
        assert_eq!(up(Some(90_000)), "1d1h");
        assert_eq!(up(None), NONE);
    }
}
