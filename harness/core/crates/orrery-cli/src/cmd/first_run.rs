//! The first run (decision 0103): set up `~/.orrery/` and install the defaults.
//!
//! Before bare `orrery`, `orrery run -p` and `--json` start, this creates
//! `~/.orrery/` and `~/.orrery/config.toml` when they are missing (never
//! overwriting), then installs each default whose role nothing fills:
//!
//! - a **client**, `ratatui`: bare `orrery` only, never `run` or `--json`
//!   (0103 §5), and not when `--ui` names one;
//! - a **provider**, `openai-compat`, unless `--provider` names one;
//! - the **tools**, `builtin` (read, write, edit, bash, grep, glob).
//!
//! The session store is not installed: `session-sqlite` is still linked into
//! `orrery` (`orrery_harness::features::compiled_in`), so that role is always
//! filled.
//!
//! Each comes from `orrery-releases` at this Orrery's version by the ordinary
//! install (download, `SHA256SUMS`, the manifest checked against the name),
//! or, when `[registry] extensionSources` is set, from the first of its folders
//! holding `<id>/orrery.toml` (a path install, no network),
//! then is recorded as `[extensions.<id>] source`/`version`; `ratatui` is also
//! written as `[ui] default` when that key is missing.
//!
//! # Limits
//!
//! - Only a **first** run installs: a default with an `[extensions.<id>]`
//!   table in the user layer (it was installed, then turned off) or a folder
//!   under `~/.orrery/extensions` is never put back. A role missing later is
//!   the ordinary error naming its commands (0099 §2).
//! - Needs the network. Offline, or with no release for this version, it
//!   names what is missing and the commands, and exits; each request gives up
//!   after 20 seconds, so it never hangs.
//! - `providers.default` is not written: `openai-compat` has no base URL until
//!   the person sets one, and a session naming it could not open. Onboarding
//!   (`/providers`) sets it up instead.

use std::path::Path;

use orrery_ext_api::manifest::ClientRole;
use orrery_registry::RegistryError;

use crate::args::Cli;
use crate::cmd::{install, layers};
use crate::exit::{Exit, fail_with};
use crate::style::Report;

/// The default client (decision 0103 §1).
const CLIENT: &str = "ratatui";
/// The default provider (decision 0103 §3).
const PROVIDER: &str = "openai-compat";
/// The default tools (read, write, edit, bash, grep, glob): without them the
/// agent can only talk (the user, 2026-11-02, amending 0103 §1).
const TOOLS: &str = "builtin";

/// Set up the user layer and install the defaults this run needs. `client`:
/// whether this run draws for a person (bare `orrery`, no `--json`).
pub fn ensure(cli: &Cli, client: bool) {
    let Some(user_dir) = orrery_config::layer::user_dir() else {
        return;
    };
    let config = user_dir.join(orrery_config::CONFIG_FILE);
    if let Err(e) = create_config(&config) {
        Report::warning(format!("could not create {}", config.display()))
            .note(e.to_string())
            .eprint();
        return;
    }

    let resolved = layers::resolve_quietly(cli, cli.profile.as_deref());
    let manifests = crate::ui::installed_manifests(&resolved);
    let has_client = manifests.iter().any(|(_, m)| {
        m.provides
            .clients
            .iter()
            .any(|c| c.role == ClientRole::Human)
    });
    let has_provider = manifests
        .iter()
        .any(|(_, m)| !m.provides.providers.is_empty());
    let has_tools = manifests.iter().any(|(_, m)| m.name.to_string() == TOOLS);
    let user = orrery_config::UserConfig::open(&config).ok();
    let first_time = |id: &str| {
        user.as_ref()
            .is_none_or(|u| u.get_key(&format!("extensions.{id}")).is_none())
            && !user_dir.join("extensions").join(id).exists()
    };

    let wanted: Vec<&str> = [
        (client && cli.ui.is_none() && !has_client, CLIENT),
        // `--provider` names this run's provider: no default is needed.
        (cli.provider.is_empty() && !has_provider, PROVIDER),
        (!has_tools, TOOLS),
    ]
    .into_iter()
    .filter(|(missing, id)| *missing && first_time(id))
    .map(|(_, id)| id)
    .collect();
    if wanted.is_empty() {
        return;
    }

    // stderr: a `--json` run's stdout is its events.
    eprintln!("installing the defaults: {}", wanted.join(", "));
    let sources = resolved
        .extension_sources()
        .unwrap_or_else(|e| crate::exit::fail(Exit::Usage, e));
    let mut failed = Vec::new();
    for id in &wanted {
        match install::install_default(cli, id, sources.as_deref()) {
            Ok(_) if *id == CLIENT => set_ui_default(&config),
            Ok(_) => {}
            Err(e) => failed.push((*id, matches!(e, RegistryError::Fetch { .. }), e.to_string())),
        }
    }
    if failed.is_empty() {
        return;
    }
    let ids: Vec<&str> = failed.iter().map(|(id, ..)| *id).collect();
    // Only a failed download is the network's fault; a refused zip says its own reason.
    let network = if failed.iter().any(|(_, fetch, _)| *fetch) {
        " (the first run needs the network)"
    } else {
        ""
    };
    let report = failed.iter().fold(
        Report::failure(format!(
            "could not install the defaults: {}{network}",
            ids.join(", ")
        )),
        |report, (id, _, why)| report.note(format!("{id}: {why}")),
    );
    let report = ids.iter().fold(report, |report, id| {
        report.step(format!("install {id}"), format!("orrery install {id}"))
    });
    fail_with(Exit::Kernel, &report);
}

/// `~/.orrery/config.toml`, created empty when it is not there; an existing
/// one is left as it is.
fn create_config(path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// `[ui] default = "ratatui"`, only when the user layer has no `[ui] default`.
fn set_ui_default(config: &Path) {
    let written = orrery_config::UserConfig::open(config).and_then(|user| {
        let mut user = user.tagged(orrery_config::journal::FLOW);
        if user.get_key("ui.default").is_some() {
            return Ok(());
        }
        user.set_key("ui.default", "\"ratatui\"")?;
        user.save()
    });
    if let Err(e) = written {
        Report::warning("ratatui is installed, but `[ui] default` was not written")
            .note(e.to_string())
            .eprint();
    }
}
