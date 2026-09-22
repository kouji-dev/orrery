//! `orrery import` - bring configuration over from another harness.
//!
//! One-way and explicit: this reads a foreign setup **once**, when a person
//! runs the command. Nothing in the harness reads a foreign config while a
//! session runs, and `orrery_config::import`'s own tests prove it.
//!
//! **The config goes to stdout, the notes go to stderr**, so
//! `orrery import --from codex > .orrery/config.toml` writes a file that
//! parses, and what could not be mapped is still said out loud rather than
//! dropped.
//!
//! # `--from` is a lookup, not a `match`
//!
//! This file used to hold a `match` over a closed enum and the literal dotfile
//! paths of the two harnesses it knew. Both now live in an
//! [`ImporterDef`](orrery_config::ImporterDef): `--from` is a string, it is
//! looked up in a registry, and an id nobody compiled in is reachable as soon
//! as it is registered. The builtins register under `claude-code` and `codex`,
//! so every command line that worked before still works.
//!
//! Implementation plan: `harness/docs/plans/10-config-layers.md` task 8,
//! surfaced by `harness/docs/plans/17-cli.md` task 9, made contributable by
//! `harness/docs/plans/19-extension-seams.md` task G.

use std::path::{Path, PathBuf};

use orrery_config::{Imported, ImporterDef, Importers};

use crate::args::Cli;
use crate::exit::{Exit, fail_with};
use crate::style::Report;

/// Import configuration from another harness.
pub fn dispatch(cli: &Cli, from: Option<String>) -> ! {
    let registry = Importers::builtin();

    let Some(from) = from else {
        fail_with(
            Exit::Usage,
            &offering(Report::failure("say what to import from"), &registry),
        );
    };
    let Some(def) = registry.get(&from) else {
        fail_with(
            Exit::Usage,
            &offering(
                Report::failure(format!(
                    "`{from}` is not a harness this build can import from"
                )),
                &registry,
            ),
        );
    };

    let workspace = cli.workspace.clone().unwrap_or_else(|| {
        std::env::current_dir().unwrap_or_else(|e| {
            fail_with(Exit::Usage, &Report::failure(format!("no workspace: {e}")))
        })
    });
    let candidates = candidates(def, &workspace);
    let Some((path, text)) = first_readable(&candidates) else {
        // Every place that was looked in, one per line. As a sentence it was a
        // run of Windows paths joined by the word `or`, which on a narrow
        // terminal wraps into something no reader can split back apart.
        let report = candidates.iter().fold(
            Report::failure(format!("nothing to import: no {} anywhere", def.label)),
            |report, candidate| report.note(format!("looked in {}", candidate.display())),
        );
        fail_with(Exit::Usage, &report);
    };

    let imported: Imported = def.read(&path, &text).unwrap_or_else(|e| {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("{}: {e}", path.display())),
        )
    });

    // What came over, and then what did not — under one heading rather than as
    // N lines each re-announcing the program's own name.
    let report = imported.notes.iter().fold(
        Report::success(format!("imported from {}", path.display())),
        |report, note| report.note(format!("not imported — {note}")),
    );
    report.note("review it before you use it").eprint();

    // `--json` has nothing extra to say here: the config *is* the data.
    print!("{}", imported.to_toml());
    Exit::Ok.exit()
}

/// Add one line per harness this build can import from — each one a whole
/// command, because `--from` alone is not a thing anybody can run.
///
/// Read out of the registry rather than typed here: a list in prose is a list
/// that goes stale the first time somebody registers a third importer.
fn offering(report: Report, registry: &Importers) -> Report {
    let ids = registry.ids();
    if ids.is_empty() {
        return report.note("this build registers no importers");
    }
    ids.iter().fold(report, |report, id| {
        report.step(format!("from {id}"), format!("orrery import --from {id}"))
    })
}

/// Where the def says the file lives, closest first: under the workspace, then
/// under the home directory.
fn candidates(def: &ImporterDef, workspace: &Path) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let mut out: Vec<PathBuf> = def
        .candidates
        .iter()
        .map(|rel| workspace.join(rel))
        .collect();
    if let Some(home) = home {
        out.extend(def.candidates.iter().map(|rel| home.join(rel)));
    }
    out
}

fn first_readable(paths: &[PathBuf]) -> Option<(PathBuf, String)> {
    paths
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok().map(|t| (p.clone(), t)))
}
