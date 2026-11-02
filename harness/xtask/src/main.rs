//! `cargo xtask <task>`.
//!
//! `deps-check` enforces the dependency-direction rule for real;
//! `publish-check` says whether every published crate could be uploaded; `typegen`
//! regenerates `harness/protocol`; `agui-drift` checks the vendored AG-UI enum
//! against upstream. `wit-check` runs `orrery-wit`'s `.wit` drift tests.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Repo automation for the Orrery harness.
#[derive(Debug, Parser)]
#[command(name = "xtask", about, long_about = None)]
struct Cli {
    /// The workspace root. Defaults to the repo root above this crate.
    #[arg(long, global = true, value_name = "PATH")]
    root: Option<PathBuf>,

    /// The task to run.
    #[command(subcommand)]
    task: Task,
}

#[derive(Debug, Subcommand)]
enum Task {
    /// Check the core / extensions / clients dependency direction.
    DepsCheck,
    /// Check that every `publish = true` crate could actually be published.
    ///
    /// Offline: the manifest preconditions `cargo publish` evaluates before it
    /// touches the network. The networked dry run is a CI step.
    PublishCheck,
    /// Regenerate `harness/protocol` from the `orrery-proto` schemars derives.
    Typegen,
    /// Check `harness/wit/orrery-extension.wit` against the host bindings.
    WitCheck,
    /// Build each in-repo extension, stage it as a package folder and link it into
    /// `~/.orrery/extensions`, so that runs what was just built. `--shipped` copies
    /// the staged folders there instead.
    DevExtensions {
        /// Only these extension ids (comma-separated, or repeat the flag).
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Stage the packages only; do not link them into `~/.orrery/extensions`
        /// (or, with `--shipped`, copy them there).
        #[arg(long)]
        no_install: bool,
        /// Build `orrery` and stage every first-party extension into the shipped
        /// folder beside it (`<target>/<profile>/extensions/`), then copy each into
        /// `$HOME/.orrery/extensions`. `--no-install` stops after staging.
        #[arg(long)]
        shipped: bool,
        /// The cargo profile to build and stage: `debug` or `release`.
        #[arg(long, default_value = "debug", value_parser = ["debug", "release"])]
        profile: String,
        /// Cross-compile for this target triple (release archives).
        #[arg(long, value_name = "TRIPLE")]
        target: Option<String>,
        /// Build with `cargo zigbuild` (static musl release archives).
        #[arg(long)]
        zig: bool,
        /// `--shipped`: features for the one build (`orrery-cli/k8s`; comma-separated or repeated).
        #[arg(long, value_delimiter = ',')]
        features: Vec<String>,
        /// `--shipped`: more packages whose bins join the one build (the release adds `orrery-relay`).
        #[arg(long = "package", value_delimiter = ',')]
        packages: Vec<String>,
        /// `--shipped`: build with `--locked`.
        #[arg(long)]
        locked: bool,
    },
    /// Diff the vendored AG-UI event enum against the published upstream schema.
    ///
    /// Reads the installed `@ag-ui/core` when there is one, which is a file on
    /// disk. `--fetch` additionally allows a network read, and is meant for CI;
    /// without it and without the package, the job compares against the pinned
    /// list and says so rather than failing for being offline.
    AguiDrift {
        /// Allow a network read of upstream's published schema. CI only.
        #[arg(long)]
        fetch: bool,
        /// Fail when no upstream list can be read at all.
        #[arg(long)]
        strict: bool,
    },
}

fn repo_root() -> PathBuf {
    // harness/xtask -> harness -> repo root
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = cli.root.unwrap_or_else(repo_root);

    match cli.task {
        Task::DepsCheck => match xtask::deps_check::check(&root) {
            Err(e) => {
                eprintln!("deps-check: {e}");
                ExitCode::from(2)
            }
            Ok(violations) if violations.is_empty() => {
                println!("deps-check: ok");
                ExitCode::SUCCESS
            }
            Ok(violations) => {
                for v in &violations {
                    eprintln!("deps-check: {v}");
                }
                eprintln!(
                    "deps-check: {} violation(s) — see harness/docs/plans/00-overview.md",
                    violations.len()
                );
                ExitCode::FAILURE
            }
        },
        Task::PublishCheck => match xtask::publish_check::check(&root) {
            Err(e) => {
                eprintln!("publish-check: {e}");
                ExitCode::from(2)
            }
            Ok(violations) if violations.is_empty() => {
                println!("publish-check: ok");
                ExitCode::SUCCESS
            }
            Ok(violations) => {
                for v in &violations {
                    eprintln!("publish-check: {v}");
                }
                eprintln!(
                    "publish-check: {} crate(s) could not be published —                      see harness/docs/plans/18-writing-an-extension.md",
                    violations.len()
                );
                ExitCode::FAILURE
            }
        },
        Task::Typegen => match xtask::typegen::run(&root) {
            Ok(dir) => {
                println!("typegen: wrote {}", dir.display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("typegen: {e}");
                ExitCode::from(2)
            }
        },
        Task::WitCheck => {
            // The check itself lives in `orrery-wit`, next to the Rust side it
            // compares against: the `.wit` parses, the embedded copy matches
            // the file, and `node-kind` / `surface-node` have not drifted from
            // the arena that rebuilds them.
            let status = std::process::Command::new(env!("CARGO"))
                .args(["test", "-p", "orrery-wit", "--test", "wit"])
                .current_dir(&root)
                .status();
            match status {
                Ok(s) if s.success() => {
                    println!("wit-check: ok");
                    ExitCode::SUCCESS
                }
                Ok(_) => {
                    eprintln!("wit-check: harness/wit/orrery-extension.wit drifted");
                    ExitCode::from(1)
                }
                Err(e) => {
                    eprintln!("wit-check: {e}");
                    ExitCode::from(2)
                }
            }
        }
        Task::DevExtensions {
            only,
            no_install,
            shipped,
            profile,
            target,
            zig,
            features,
            packages,
            locked,
        } => {
            let options = xtask::dev_extensions::Options {
                only,
                no_install,
                shipped,
                release: profile == "release",
                target,
                zig,
                features,
                packages,
                locked,
            };
            match xtask::dev_extensions::run(&root, &options) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("dev-extensions: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Task::AguiDrift { fetch, strict } => match xtask::agui_drift::run(&root, fetch, strict) {
            Err(e) => {
                eprintln!("agui-drift: {e}");
                ExitCode::from(2)
            }
            Ok(drift) => {
                println!("agui-drift: compared against {}", drift.source);
                for name in &drift.invented {
                    eprintln!("agui-drift: `{name}` is not an AG-UI event");
                }
                for name in &drift.unaccounted {
                    println!("agui-drift: upstream added `{name}`; neither emitted nor skipped");
                }
                for name in &drift.stale {
                    println!("agui-drift: `{name}` is skipped but upstream dropped it");
                }
                if drift.is_failure() {
                    eprintln!("agui-drift: the vendored enum has a name AG-UI does not");
                    return ExitCode::FAILURE;
                }
                if drift.is_clean() {
                    println!("agui-drift: ok");
                }
                ExitCode::SUCCESS
            }
        },
    }
}
