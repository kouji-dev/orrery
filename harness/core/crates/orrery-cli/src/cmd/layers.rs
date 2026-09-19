//! Resolving the five configuration layers, for the commands that answer from
//! them rather than from a running kernel.
//!
//! `permissions explain`, `config explain` and `init` all need the same thing —
//! the layers on disk, merged, with provenance — and none of them needs a
//! model, a session or a provider. That is the whole reason they are here and
//! not on [`Session`](crate::session::Session): explaining a rule must work in
//! a repository with no API key in sight, which is also why every test for them
//! runs with a sandboxed `HOME` and no `--provider`.

use orrery_client_host::{ClientCatalog, Role};
use orrery_config::{ConfigPaths, ResolvedConfig, StartupCtx};
use orrery_policy::ResolvedRules;

use crate::args::Cli;
use crate::exit::{Exit, fail};

/// Resolve the layers for the workspace the flags name.
///
/// Exits 2 when a layer will not parse or a named profile does not exist —
/// both are things the person typed or wrote, not failures of the harness. The
/// error already names the file and the line.
pub fn resolve(cli: &Cli) -> ResolvedConfig {
    resolve_with(cli, cli.profile.as_deref())
}

/// The same, for a command with a `--profile` of its own — `init` — where the
/// subcommand's flag wins over the global one.
pub fn resolve_with(cli: &Cli, profile: Option<&str>) -> ResolvedConfig {
    let resolved = resolve_quietly(cli, profile);

    // Narration, on stderr: a workspace that is not trusted answers from the
    // user layer alone, and somebody staring at an answer that ignores the file
    // in front of them deserves to be told why.
    if !resolved.trust.is_trusted() {
        eprintln!(
            "orrery: {} is not trusted, so its own configuration is not in force ({})",
            workspace(cli).display(),
            resolved.trust_why.why
        );
    }
    resolved
}

/// The same, saying nothing.
///
/// Every command resolves the layers once for its real work; [`clients`]
/// resolves them again, earlier, only to find out which renderers exist. That
/// second pass must stay silent, or a person in an untrusted workspace is told
/// so twice for one command.
fn resolve_quietly(cli: &Cli, profile: Option<&str>) -> ResolvedConfig {
    let mut ctx = StartupCtx::new(ConfigPaths::for_workspace(workspace(cli)));
    if let Some(profile) = profile {
        ctx = ctx.with_profile(profile.to_owned());
    }
    orrery_config::resolve(&ctx).unwrap_or_else(|e| fail(Exit::Usage, e))
}

/// The workspace root the flags name.
fn workspace(cli: &Cli) -> std::path::PathBuf {
    cli.workspace.clone().unwrap_or_else(|| {
        std::env::current_dir().unwrap_or_else(|e| fail(Exit::Usage, format!("no workspace: {e}")))
    })
}

/// Every client the layers in force describe.
///
/// Which renderer runs is decided before a kernel, a session or a provider
/// exists — `--ui` may name a program to spawn instead of a renderer to link —
/// so the set has to come from the layers alone, exactly as `permissions
/// explain` does.
#[must_use]
pub fn clients(cli: &Cli) -> ClientCatalog {
    crate::ui::catalog(&resolve_quietly(cli, cli.profile.as_deref()))
}

/// The permission rules in force for these flags.
///
/// **The one place the rules are chosen.** `permissions explain` prints what
/// this returns and `cmd::setup` hands the very same set to the kernel, so the
/// verdict a person is shown and the decision a turn makes cannot disagree.
/// They did, for every round before this one: the explanation read the layers
/// and the kernel ran on a hardcoded default, which is a permission system that
/// reports a denial it does not enforce.
///
/// `--profile` folds that profile's permission shorthands in, on both sides.
#[must_use]
pub fn rules(cli: &Cli, resolved: &ResolvedConfig) -> ResolvedRules {
    let rules = if cli.profile.is_some() {
        resolved.rules_in_force()
    } else {
        resolved.policy()
    };
    rules.unwrap_or_else(|e| fail(Exit::Usage, e))
}

/// Whether the person asked for machine-readable output.
#[must_use]
pub fn wants_json(cli: &Cli) -> bool {
    if cli.json {
        return true;
    }
    // By role, not by name. A core crate that tested `--ui json` would be
    // naming one renderer out of a set anybody may add to; what this actually
    // asks is "did they select something machine-readable".
    let Some(name) = cli.ui.as_deref() else {
        return false;
    };
    clients(cli)
        .get(name)
        .is_some_and(|def| def.role == Role::Machine)
}
