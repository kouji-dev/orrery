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
use crate::exit::{Exit, fail};

/// Import configuration from another harness.
pub fn dispatch(cli: &Cli, from: Option<String>) -> ! {
    let registry = Importers::builtin();

    let Some(from) = from else {
        fail(
            Exit::Usage,
            format!("say what to import from: {}", one_of(&registry)),
        );
    };
    let Some(def) = registry.get(&from) else {
        fail(
            Exit::Usage,
            format!(
                "`{from}` is not a harness this build can import from: {}",
                one_of(&registry)
            ),
        );
    };

    let workspace = cli.workspace.clone().unwrap_or_else(|| {
        std::env::current_dir().unwrap_or_else(|e| fail(Exit::Usage, format!("no workspace: {e}")))
    });
    let candidates = candidates(def, &workspace);
    let Some((path, text)) = first_readable(&candidates) else {
        fail(
            Exit::Usage,
            format!(
                "nothing to import: no {} in {}",
                def.label,
                candidates
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" or ")
            ),
        );
    };

    let imported: Imported = def
        .read(&path, &text)
        .unwrap_or_else(|e| fail(Exit::Usage, format!("{}: {e}", path.display())));

    eprintln!("orrery: imported from {}", path.display());
    for note in &imported.notes {
        eprintln!("orrery: not imported — {note}");
    }
    eprintln!("orrery: review it before you use it");

    // `--json` has nothing extra to say here: the config *is* the data.
    print!("{}", imported.to_toml());
    Exit::Ok.exit()
}

/// The registered ids, as `--from` spellings, for a usage message.
///
/// Read out of the registry rather than typed here: a list in prose is a list
/// that goes stale the first time somebody registers a third importer.
fn one_of(registry: &Importers) -> String {
    let ids = registry.ids();
    if ids.is_empty() {
        return "this build registers no importers".to_owned();
    }
    let spelled: Vec<String> = ids.iter().map(|id| format!("`--from {id}`")).collect();
    spelled.join(" or ")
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
