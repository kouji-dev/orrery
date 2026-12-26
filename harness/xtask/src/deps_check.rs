//! The dependency-direction rule, enforced over `cargo metadata`.
//!
//! Three rules, from `harness/docs/plans/00-overview.md`:
//!
//! 1. No `core/` crate depends on an `extensions/` or `clients/` crate. **One**
//!    exception: [`FACADE`], which is a composition root rather than a library.
//!    A composition root is the one place where the wiring is allowed to be
//!    concrete; a core *library* that named a client would put a renderer
//!    underneath the kernel, which is the thing the rule exists to stop.
//!
//!    **[`FACADE`] may name a client as well as an extension.** It could only
//!    name an extension until plan 19 task C, because the binary linked the two
//!    renderers itself — 00-overview's crate table had `orrery-cli` depending
//!    on `client-ratatui` and `client-json` directly. That is what made them
//!    privileged: reaching them was a `match` over an enum of the two the
//!    binary knew, so a third-party renderer could not be reached the way the
//!    first-party ones were. A renderer is a contribution now, registered
//!    through `orrery-client-host` exactly as a tool bundle is registered
//!    through `orrery-ext-api`, and the facade links it behind a default-on
//!    feature beside `builtin-tools` and `views-default`. The allowance is
//!    therefore the *same* allowance the facade already had, applied to the
//!    same kind of thing: one crate, named by cargo features, holding every
//!    first-party choice so that no library below it has to.
//!
//!    **There used to be a second exception: any binary-only core crate.** It
//!    was never about binaries. It existed because `orrery-cli` depended on
//!    `orrery-client` — the AG-UI SDK: an `AguiSession` and a `SurfaceStore`,
//!    pure data, drawing nothing, depending on no client — which was *filed*
//!    under `clients/` merely because clients are what consume it. The rule
//!    reads a directory, so a misfiled crate read as a violation, and the
//!    cheapest patch was to excuse the crate that named it. That patch was
//!    wider than the problem: it excused every core binary from naming any
//!    client, renderers included, on the strength of having no `[lib]`.
//!
//!    The crate now lives at `core/crates/orrery-client`, where it always
//!    belonged, so nothing needs excusing and the exception is gone. Its
//!    absence is the stronger statement: `core/` names a capability, never an
//!    implementation, and the only crate permitted to name one — binary or
//!    library — is the facade.
//! 2. Every `extensions/` → `core/` dependency names a `publish = true` crate
//!    **and** carries a `version`. `version` is what makes an extension
//!    publishable; `path` is only what makes it build in-tree.
//! 3. No `extensions/` crate dev-depends on an unpublished core crate. Extension
//!    tests use the mock broker in `orrery-ext-api::testing`, so a community
//!    author has the identical harness.
//!
//! The graph is only checkable when the whole thing exists, which is why this is
//! turned on in the scaffold rather than discovered later.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

/// The **only** crate allowed to break rule 1: the facade an embedder names.
pub const FACADE: &str = "orrery-harness";

/// Which half of the tree a workspace member lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Area {
    /// `harness/core/crates/*`
    Core,
    /// `harness/extensions/**`
    Extension,
    /// `harness/clients/*`
    Client,
    /// Anything else in the workspace: the desktop app, `xtask`.
    Other,
}

impl Area {
    fn label(self) -> &'static str {
        match self {
            Area::Core => "core",
            Area::Extension => "extension",
            Area::Client => "client",
            Area::Other => "workspace",
        }
    }

    /// Classify a package by where it sits **relative to the workspace root**.
    ///
    /// Relative, not a substring search: this repo is often checked out into a
    /// directory that is itself called `harness`, so `contains("/harness/core/")`
    /// would be true for every crate in the tree, the desktop app included.
    fn of(manifest_path: &str, workspace_root: &str) -> Area {
        let p = manifest_path.replace('\\', "/");
        let root = workspace_root.replace('\\', "/");
        let Some(rel) = p.strip_prefix(&root).map(|r| r.trim_start_matches('/')) else {
            return Area::Other;
        };
        if rel.starts_with("harness/core/") {
            Area::Core
        } else if rel.starts_with("harness/extensions/") {
            Area::Extension
        } else if rel.starts_with("harness/clients/") {
            Area::Client
        } else {
            Area::Other
        }
    }
}

#[derive(Debug, Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_members: Vec<String>,
    workspace_root: String,
}

#[derive(Debug, Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: String,
    /// `null` when the crate is publishable, `[]` when `publish = false`,
    /// otherwise the allow-list of registries.
    #[serde(default)]
    publish: Option<Vec<String>>,
    dependencies: Vec<Dependency>,
}

impl Package {
    fn is_published(&self) -> bool {
        match &self.publish {
            None => true,
            Some(registries) => !registries.is_empty(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Dependency {
    name: String,
    /// The semver requirement. `*` means none was written down.
    req: String,
    /// `"normal"`, `"dev"` or `"build"`.
    kind: Option<String>,
}

impl Dependency {
    fn is_dev(&self) -> bool {
        self.kind.as_deref() == Some("dev")
    }

    fn has_version(&self) -> bool {
        self.req != "*"
    }
}

/// Run `cargo metadata --no-deps` in `root` and return every violation, in a
/// stable order. An empty vector means the workspace is green.
///
/// `--no-deps` keeps this offline: nothing is resolved against a registry, so
/// the check runs in CI and on a fixture workspace alike.
pub fn check(root: &Path) -> Result<Vec<String>, String> {
    let metadata = metadata(root)?;
    Ok(check_metadata(&metadata))
}

fn metadata(root: &Path) -> Result<Metadata, String> {
    let manifest: PathBuf = root.join("Cargo.toml");
    let out = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--manifest-path",
        ])
        .arg(&manifest)
        .output()
        .map_err(|e| {
            format!(
                "could not run cargo metadata on {}: {e}",
                manifest.display()
            )
        })?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata failed on {}:\n{}",
            manifest.display(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("could not parse cargo metadata: {e}"))
}

fn check_metadata(metadata: &Metadata) -> Vec<String> {
    let members: BTreeMap<&str, &Package> = metadata
        .packages
        .iter()
        .filter(|p| metadata.workspace_members.contains(&p.id))
        .map(|p| (p.name.as_str(), p))
        .collect();

    let mut violations = Vec::new();

    for package in members.values() {
        let area = Area::of(&package.manifest_path, &metadata.workspace_root);
        for dep in &package.dependencies {
            let Some(target) = members.get(dep.name.as_str()) else {
                // A third-party crate. Not our business.
                continue;
            };
            let target_area = Area::of(&target.manifest_path, &metadata.workspace_root);

            // Rule 1. One exception, and it is a composition root rather
            // than a library: the facade, which holds every first-party
            // choice behind cargo features — extensions and renderers alike.
            // Binaries are not excused; `orrery-client` moved into `core/`
            // rather than being excused from there.
            let excused =
                matches!(target_area, Area::Extension | Area::Client) && package.name == FACADE;
            if area == Area::Core
                && matches!(target_area, Area::Extension | Area::Client)
                && !excused
            {
                violations.push(format!(
                    "rule 1: core crate `{}` depends on {} crate `{}` — \
                     no core library may depend on extensions/ or clients/ \
                     (the one exception is `{FACADE}`, the facade)",
                    package.name,
                    target_area.label(),
                    target.name,
                ));
            }

            if area != Area::Extension || target_area != Area::Core {
                continue;
            }

            if dep.is_dev() {
                // Rule 3.
                if !target.is_published() {
                    violations.push(format!(
                        "rule 3: extension crate `{}` dev-depends on core crate `{}`, \
                         which is `publish = false` — extension tests use the mock broker \
                         in `orrery-ext-api::testing`, not kernel internals",
                        package.name, target.name,
                    ));
                }
                continue;
            }

            // Rule 2, both halves.
            if !target.is_published() {
                violations.push(format!(
                    "rule 2: extension crate `{}` depends on core crate `{}`, \
                     which is `publish = false` — extensions depend on core only \
                     through published crates",
                    package.name, target.name,
                ));
            }
            if !dep.has_version() {
                violations.push(format!(
                    "rule 2: extension crate `{}` depends on core crate `{}` \
                     without a `version` — declare both halves, \
                     `{} = {{ version = \"…\", path = \"…\" }}`, or the crate cannot be published",
                    package.name, target.name, target.name,
                ));
            }
        }
    }

    violations.sort();
    violations.dedup();
    violations
}
