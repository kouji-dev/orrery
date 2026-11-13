//! `orrery trust grant|revoke|endpoint|forget-endpoint|list` — the verb the trust
//! store never had.
//!
//! # Why this exists
//!
//! The workspace and project layers do not load until the workspace is trusted
//! ([`orrery_config::trust`]), and the store that holds the answer lives in
//! `~/.orrery/trust.toml`, deliberately outside every project-writable path.
//! [`TrustStore::record`] had **one** caller — `orrery_config::resolve`, for an
//! answer a bootstrap surface had already collected — and no command anywhere
//! reached it. So `orrery init` wrote a workspace `config.toml` that nothing
//! could activate, and the only route to a working workspace layer was to
//! hand-edit `trust.auto = true` into the user layer, which nothing documented.
//!
//! # Why it is not a `--trust` flag
//!
//! Trust is an answer that outlives the command that asked it. A flag on `run`
//! would have to be passed every time, or silently persist a decision somebody
//! made in passing; a verb is a thing a person does once, on purpose, and
//! `trust list` is then able to say what they have done.
//!
//! Implementation plan: `harness/docs/plans/10-config-layers.md` task 9.

use std::path::{Path, PathBuf};

use orrery_config::{ConfigPaths, TrustStore};

use crate::args::{Cli, TrustCommand};
use crate::cmd::layers;
use crate::exit::{Exit, fail, fail_with};
use crate::style::{self, Report};

/// Dispatch a `trust` subcommand.
pub fn dispatch(cli: &Cli, command: &TrustCommand) -> ! {
    let (mut store, workspace, is_project) = open(cli, target(cli, command));

    // `trust list` answers about every path in the store, and an endpoint is no
    // path, so those work from anywhere. Granting or revoking answers about *one*
    // path, and a path that holds your user directory is not a project that could
    // have asked.
    if !is_project
        && matches!(
            command,
            TrustCommand::Grant { .. } | TrustCommand::Revoke { .. }
        )
    {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "there is no project at {}",
                style::path(&workspace.display().to_string())
            ))
            .step("name the project", "orrery trust grant <path>")
            .note("it holds your user directory, so it has no workspace layer to trust"),
        );
    }

    match command {
        TrustCommand::Grant { .. } => {
            set(&mut store, &workspace, true);
            // Two semicolon-joined sentences carrying three facts and two
            // commands. The commands are the part a person acts on, so they get
            // a line each and the colour that means "typeable".
            Report::success(format!("{} is trusted", workspace.display()))
                .step("take it back", "orrery trust revoke")
                .step("see what is stored", "orrery trust list")
                .note("its own configuration, extensions and interceptors load from now on")
                .eprint();
            println!("{}", style::path(&workspace.display().to_string()));
        }
        TrustCommand::Revoke { .. } => {
            forget(&mut store, &workspace);
            Report::warning(format!("{} is no longer trusted", workspace.display()))
                .step("vouch for it again", "orrery trust grant")
                .note("the session runs on the user layer alone")
                .eprint();
            println!("{}", style::path(&workspace.display().to_string()));
        }
        TrustCommand::Endpoint { url } => {
            let origin = origin(url);
            store
                .record_endpoint(&origin, true)
                .unwrap_or_else(|e| fail(Exit::Kernel, e));
            Report::success(format!("keys may go to {origin}"))
                .step(
                    "take it back",
                    format!("orrery trust forget-endpoint {origin}"),
                )
                .note("for a provider whose baseUrl names it; its own hosts never needed this")
                .eprint();
            println!("{origin}");
        }
        TrustCommand::ForgetEndpoint { url } => {
            let origin = origin(url);
            store
                .forget_endpoint(&origin)
                .unwrap_or_else(|e| fail(Exit::Kernel, e));
            Report::warning(format!("{origin} will be asked about again"))
                .step("allow it again", format!("orrery trust endpoint {origin}"))
                .eprint();
            println!("{origin}");
        }
        TrustCommand::List => list(cli, &store, &workspace),
    }
    Exit::Ok.exit()
}

/// The workspace a subcommand is about: its own argument, else `--workspace`,
/// else the current directory.
fn target(cli: &Cli, command: &TrustCommand) -> Option<PathBuf> {
    let own = match command {
        TrustCommand::Grant { path } | TrustCommand::Revoke { path } => path.clone(),
        TrustCommand::Endpoint { .. }
        | TrustCommand::ForgetEndpoint { .. }
        | TrustCommand::List => None,
    };
    own.or_else(|| cli.workspace.clone())
}

/// A URL's origin, or the usage failure that says what was wanted.
fn origin(url: &str) -> String {
    orrery_ext_api::endpoint::origin_of(url).unwrap_or_else(|| {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{url}` is not a URL")).step(
                "name it in full",
                "orrery trust endpoint https://gateway.example.com",
            ),
        )
    })
}

/// The store in the user directory, and the workspace it is being asked about.
///
/// `ConfigPaths::for_workspace` is what `resolve` uses, so the directory this
/// writes to is the directory the next run reads — the two cannot drift.
fn open(cli: &Cli, path: Option<PathBuf>) -> (TrustStore, PathBuf, bool) {
    let workspace = path.unwrap_or_else(|| {
        std::env::current_dir().unwrap_or_else(|e| fail(Exit::Usage, format!("no workspace: {e}")))
    });
    let paths = ConfigPaths::for_workspace(&workspace);
    let workspace = paths.workspace_root.clone();
    let Some(dir) = paths.user_dir.clone() else {
        fail_with(
            Exit::Usage,
            &Report::failure("there is no user directory to keep the answer in")
                .step("name one", "set HOME or USERPROFILE"),
        );
    };
    let is_project = paths.is_project();
    let store = if is_project {
        TrustStore::open(&dir, &workspace)
    } else {
        TrustStore::open_outside_project(&dir)
    }
    .unwrap_or_else(|e| fail(Exit::Usage, e));
    let _ = cli;
    (store, workspace, is_project)
}

fn set(store: &mut TrustStore, workspace: &Path, trusted: bool) {
    store
        .record(workspace, trusted)
        .unwrap_or_else(|e| fail(Exit::Kernel, e));
}

fn forget(store: &mut TrustStore, workspace: &Path) {
    store
        .forget(workspace)
        .unwrap_or_else(|e| fail(Exit::Kernel, e));
}

/// Every stored answer, with this workspace marked.
fn list(cli: &Cli, store: &TrustStore, workspace: &Path) {
    let here = TrustStore::key_for(workspace);
    let entries: Vec<(String, bool)> = store
        .answers()
        .map(|(path, trusted)| (path.to_owned(), trusted))
        .collect();

    if layers::wants_json(cli) {
        println!(
            "{}",
            serde_json::json!({
                "store": store.path().display().to_string(),
                "workspace": here,
                "entries": entries
                    .iter()
                    .map(|(path, trusted)| serde_json::json!({
                        "path": path,
                        "trusted": trusted,
                        "is_workspace": *path == here,
                    }))
                    .collect::<Vec<_>>(),
                "endpoints": store
                    .endpoints()
                    .map(|(origin, allowed)| serde_json::json!({
                        "origin": origin,
                        "allowed": allowed,
                    }))
                    .collect::<Vec<_>>(),
            })
        );
        return;
    }
    let endpoints: Vec<(String, bool)> = store
        .endpoints()
        .map(|(origin, allowed)| (origin.to_owned(), allowed))
        .collect();
    let print_endpoints = || {
        for (origin, allowed) in &endpoints {
            let word = format!("{:<9}", if *allowed { "allowed" } else { "refused" });
            let word = if *allowed {
                style::good(&word)
            } else {
                style::caution(&word)
            };
            println!("  {word} {}", style::path(origin));
        }
    };

    if entries.is_empty() {
        // Not an error and not silence: an empty store is the normal state, and
        // the useful thing to say is what to do about it.
        println!("{}", style::strong("no workspace has been answered for"));
        println!(
            "  {}  {}",
            style::quiet("the answers live in  "),
            style::path(&store.path().display().to_string())
        );
        println!(
            "  {}  {}",
            style::quiet("vouch for this one   "),
            style::command("orrery trust grant")
        );
        println!(
            "  {}  {}",
            style::quiet("which is             "),
            style::path(&workspace.display().to_string())
        );
        print_endpoints();
        return;
    }
    println!("{}", style::path(&store.path().display().to_string()));
    for (path, trusted) in entries {
        let word = if trusted { "trusted" } else { "untrusted" };
        // Padded before it is painted: escape bytes have no width on screen and
        // plenty in a `String`, so padding the painted form indents by the
        // length of the colour code.
        let word = format!("{word:<9}");
        let word = if trusted {
            style::good(&word)
        } else {
            style::caution(&word)
        };
        let mark = if path == here {
            " <- this workspace"
        } else {
            ""
        };
        println!("  {word} {}{}", style::path(&path), style::strong(mark));
    }
    print_endpoints();
}
