//! `orrery publish [<path>] [--dry-run]` — ask for a verified listing
//! (decision 0065 §2).
//!
//! Checks the manifest, runs `orrery ext test` on the package, downloads the
//! version **already published** to npm or crates.io, hashes the unpacked tree
//! the way an install will, and builds the index entry. `--dry-run` prints it;
//! otherwise it opens a pull request to `kouji-dev/orrery-registry` through
//! `gh`, adding `entries/<id>/<version>.toml`. The index repository's CI checks
//! it again and signs the index on merge.
//!
//! A CLI verb only: publishing is an author's act at a terminal, so there is
//! no TUI flow for it.

use std::path::{Path, PathBuf};
use std::process::Command;

use orrery_ext_api::{ExtensionManifest, RuntimeKind};
use orrery_registry::{Entry, EntrySource, RegistryError, Version};

use crate::args::Cli;
use crate::cmd::install::{Https, hosts, state_dir};
use crate::exit::{Exit, fail, fail_with};
use crate::style::{self, Report};

/// The public index's repository.
pub const REGISTRY_REPO: &str = "kouji-dev/orrery-registry";

/// `orrery publish`.
pub fn publish(cli: &Cli, path: Option<&Path>, dry_run: bool) -> ! {
    let dir = package_dir(cli, path);
    let manifest = ExtensionManifest::from_path(dir.join("orrery.toml"))
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    // Before the slow part: a PR needs `gh`, logged in.
    let gh = (!dry_run).then(gh_login);

    conformance(&dir, cli.json);

    let (source, published) = published_as(&dir, &manifest);
    if published != manifest.version {
        fail(
            Exit::Usage,
            format!(
                "orrery.toml says {} and {} says {published}: publish the same version to both",
                manifest.version, source
            ),
        );
    }

    let staging = state_dir(cli)
        .join("registry/publish")
        .join(format!("{}-{}", manifest.name, manifest.version));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .unwrap_or_else(|e| fail(Exit::Usage, format!("{}: {e}", staging.display())));
    let artifact =
        orrery_registry::stage_published(&Https, &hosts(), &source, &manifest.version, &staging)
            .unwrap_or_else(|e| {
                fail_with(
                    Exit::Usage,
                    &Report::failure(e.to_string())
                        .note(
                            "`orrery publish` lists a version that is already on npm or crates.io",
                        )
                        .step("publish it first", "npm publish   # or: cargo publish"),
                )
            });
    let entry = entry_for(&manifest, source, &staging, gh.clone());
    let entry_toml = entry_toml(&entry);

    let pr = gh.map(|login| open_pr(&entry, &entry_toml, &login));
    if cli.json {
        let out = serde_json::json!({
            "entry": entry,
            "entry_toml": entry_toml,
            "artifact": artifact,
            "conformance": "passed",
            "dry_run": dry_run,
            "pr": pr,
        });
        println!("{out}");
    } else {
        println!("{}", style::quiet(&format!("artifact {artifact}")));
        print!("{entry_toml}");
        match pr {
            Some(url) => println!("{} {}", style::good("opened"), style::path(&url)),
            None => println!(
                "{}",
                style::quiet(
                    "dry run: nothing was sent; without --dry-run this opens a pull request"
                )
            ),
        }
    }
    Exit::Ok.exit()
}

fn package_dir(cli: &Cli, path: Option<&Path>) -> PathBuf {
    let dir = match path {
        Some(p) => p.to_path_buf(),
        None => cli
            .workspace
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|e| fail(Exit::Usage, e))),
    };
    std::path::absolute(&dir).unwrap_or(dir)
}

/// `orrery ext test <dir>`, through this same binary: one conformance run.
fn conformance(dir: &Path, json: bool) {
    let exe = std::env::current_exe().unwrap_or_else(|e| fail(Exit::Kernel, e));
    let out = Command::new(exe)
        .args(["ext", "test"])
        .arg(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("orrery ext test: {e}")));
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        fail_with(
            Exit::TaskFailed,
            &Report::failure(
                "`orrery ext test` did not pass, so this cannot be listed as verified",
            )
            .note(said.trim().to_owned())
            .step(
                "see it yourself",
                format!("orrery ext test {}", dir.display()),
            ),
        );
    }
    if !json {
        println!("{}", style::good("conformance passed (orrery ext test)"));
    }
}

/// Where the package is published, and the version its own metadata says:
/// npm for a `node` extension (or one with only a `package.json`), crates.io
/// otherwise when there is a `Cargo.toml`.
fn published_as(dir: &Path, manifest: &ExtensionManifest) -> (EntrySource, Version) {
    let npm = std::fs::read_to_string(dir.join("package.json")).ok();
    let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).ok();
    let use_npm = npm.is_some() && (manifest.runtime == RuntimeKind::Node || cargo.is_none());
    let bad = |file: &str, why: &str| -> ! {
        fail(Exit::Usage, format!("{}: {why}", dir.join(file).display()))
    };
    if use_npm {
        let json: serde_json::Value = serde_json::from_str(npm.as_deref().unwrap_or_default())
            .unwrap_or_else(|e| bad("package.json", &e.to_string()));
        let name = json["name"]
            .as_str()
            .unwrap_or_else(|| bad("package.json", "no `name`"));
        let version = json["version"]
            .as_str()
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| bad("package.json", "no semver `version`"));
        return (EntrySource::npm(name), version);
    }
    let Some(cargo) = cargo else {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "{}: no package.json or Cargo.toml, so there is no npm or crates.io package to list",
                dir.display()
            ))
            .note("a verified listing pins the version already published to npm or crates.io"),
        )
    };
    let doc: toml::Value =
        toml::from_str(&cargo).unwrap_or_else(|e| bad("Cargo.toml", &e.to_string()));
    let name = doc
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(toml::Value::as_str)
        .unwrap_or_else(|| bad("Cargo.toml", "no [package] name"));
    // `version.workspace = true` defers to the workspace: orrery.toml decides.
    let version = doc
        .get("package")
        .and_then(|p| p.get("version"))
        .and_then(toml::Value::as_str)
        .map_or_else(
            || manifest.version.clone(),
            |v| {
                v.parse()
                    .unwrap_or_else(|_| bad("Cargo.toml", "version is not semver"))
            },
        );
    (EntrySource::crates_io(name), version)
}

/// The entry, from the **published** bytes: hash and `requires` both.
fn entry_for(
    local: &ExtensionManifest,
    source: EntrySource,
    staged: &Path,
    author: Option<String>,
) -> Entry {
    let manifest = ExtensionManifest::from_path(staged.join("orrery.toml")).unwrap_or_else(|e| {
        fail(
            Exit::Usage,
            format!("the published package has no usable orrery.toml at its root: {e}"),
        )
    });
    if manifest.name != local.name || manifest.version != local.version {
        fail(
            Exit::Usage,
            format!(
                "the published package is {}@{}, but orrery.toml here is {}@{}",
                manifest.name, manifest.version, local.name, local.version
            ),
        );
    }
    let sha256 = orrery_registry::tree_sha256(staged).unwrap_or_else(|e| fail(Exit::Usage, e));
    Entry {
        id: manifest.name.to_string(),
        version: manifest.version.clone(),
        source,
        sha256,
        // The index repository signs on merge.
        sig: String::new(),
        requires: manifest
            .capabilities()
            .iter()
            .map(orrery_registry::index::render_requirement)
            .collect(),
        author,
    }
}

/// One `[[extension]]`, as `entries/<id>/<version>.toml` holds it.
fn entry_toml(entry: &Entry) -> String {
    #[derive(serde::Serialize)]
    struct One<'a> {
        extension: [&'a Entry; 1],
    }
    toml::to_string(&One { extension: [entry] }).unwrap_or_else(|e| {
        fail(
            Exit::Kernel,
            RegistryError::Syntax {
                file: "<entry>".to_owned(),
                message: e.to_string(),
            },
        )
    })
}

/// `gh`, installed and logged in: the login, which becomes the entry's author.
fn gh_login() -> String {
    let installed = Command::new("gh").arg("--version").output();
    if !installed.is_ok_and(|o| o.status.success()) {
        fail_with(
            Exit::Usage,
            &Report::failure(
                "`orrery publish` opens a pull request with the GitHub CLI, and `gh` was not found",
            )
            .step("install it", "https://cli.github.com")
            .step(
                "or print the entry and open the PR yourself",
                "orrery publish --dry-run",
            ),
        );
    }
    let login = Command::new("gh")
        .args(["api", "user", "--jq", ".login"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|l| !l.is_empty());
    login.unwrap_or_else(|| {
        fail_with(
            Exit::NeedsLogin,
            &Report::failure("`gh` is not logged in to GitHub")
                .step("log in", "gh auth login")
                .step(
                    "or print the entry and open the PR yourself",
                    "orrery publish --dry-run",
                ),
        )
    })
}

/// Fork, branch, add the entry file, push, open the PR. Returns its URL.
fn open_pr(entry: &Entry, entry_toml: &str, login: &str) -> String {
    let run = |cwd: Option<&Path>, program: &str, args: &[&str]| -> String {
        let mut cmd = Command::new(program);
        cmd.args(args);
        if let Some(cwd) = cwd {
            cmd.current_dir(cwd);
        }
        match cmd.output() {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_owned(),
            Ok(o) => fail(
                Exit::Kernel,
                format!(
                    "{program} {}: {}",
                    args.join(" "),
                    String::from_utf8_lossy(&o.stderr).trim()
                ),
            ),
            Err(e) => fail(Exit::Kernel, format!("{program}: {e}")),
        }
    };
    let branch = format!("publish/{}-{}", entry.id, entry.version);
    let work = tempfile_dir();
    run(
        None,
        "gh",
        &["repo", "fork", REGISTRY_REPO, "--clone=false"],
    );
    let fork = format!("{login}/orrery-registry");
    let checkout = work.join("orrery-registry");
    let checkout_arg = checkout.display().to_string();
    run(
        None,
        "gh",
        &["repo", "clone", &fork, &checkout_arg, "--", "--depth", "1"],
    );
    run(Some(&checkout), "git", &["checkout", "-b", &branch]);
    let file = checkout
        .join("entries")
        .join(&entry.id)
        .join(format!("{}.toml", entry.version));
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).unwrap_or_else(|e| fail(Exit::Kernel, e));
    }
    std::fs::write(&file, entry_toml).unwrap_or_else(|e| fail(Exit::Kernel, e));
    let title = format!("{} {}", entry.id, entry.version);
    run(Some(&checkout), "git", &["add", "-A"]);
    run(
        Some(&checkout),
        "git",
        &["commit", "-m", &format!("publish {title}")],
    );
    run(Some(&checkout), "git", &["push", "-u", "origin", &branch]);
    let body = format!(
        "Adds `{}` {} from `{}` (sha256 `{}`).\n\nAsks for: {}\n\nOpened by `orrery publish`.",
        entry.id,
        entry.version,
        entry.source,
        entry.sha256,
        if entry.requires.is_empty() {
            "nothing".to_owned()
        } else {
            entry.requires.join(", ")
        }
    );
    run(
        None,
        "gh",
        &[
            "pr",
            "create",
            "--repo",
            REGISTRY_REPO,
            "--head",
            &format!("{login}:{branch}"),
            "--title",
            &title,
            "--body",
            &body,
        ],
    )
}

fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orrery-publish-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| fail(Exit::Kernel, e));
    dir
}
