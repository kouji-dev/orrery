//! `cargo xtask dev-extensions` (plan 39 T4.2, decision 0066 §4).
//!
//! Every in-repo extension crate with a bin target is built, staged as a package
//! folder under `<target>/ext-stage/<id>/` (its `orrery.toml`, already
//! `runtime = "process"` over a pipe channel, with `[process] command` naming the
//! executable copied beside it), and
//! linked into `~/.orrery/extensions` with `orrery install --link`. Discovery is
//! `cargo metadata`, so a new bin target is picked up without editing this file.
//!
//! `--shipped` (plan 39 P5, decision 0069 §3) builds `orrery` too and stages each
//! package into `<target>/<profile>/extensions/<id>/`, the folder the release
//! archive and CI use. Then, unless `--no-install`, each staged folder is copied
//! into `$HOME/.orrery/extensions/<id>` (`USERPROFILE` when `HOME` is unset),
//! replacing that id's folder whole and leaving every other id alone. Examples are
//! left out of it; they are demos, not part of what ships.
//!
//! A client crate under `harness/clients/` that has a bin and a
//! `package/orrery.toml` (ratatui, plan 39 P6) is staged the same way, its
//! manifest copied as written: a client is spawned with its own channel, so it
//! takes no `channel = "pipe"`.
//!
//! Staged, linked and copied folders are copies of what cargo just built. Running
//! them from a copy is the host's job (orrery-host-rpc `run_copy`), so a rebuild
//! can relink the executable while an extension is still running.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use orrery_platform::{Os, Paths};
use toml_edit::{DocumentMut, Item, Table, value};

/// What `dev-extensions` was asked to do.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Only these extension ids or crate names. Empty means every one.
    pub only: Vec<String>,
    /// Stage the packages, but do not link them into `~/.orrery/extensions` (or,
    /// with `shipped`, copy them there).
    pub no_install: bool,
    /// Build `orrery` and stage every package into the shipped folder beside it
    /// (`<target>/<profile>/extensions/`), then copy each into
    /// `$HOME/.orrery/extensions` unless `no_install`.
    pub shipped: bool,
    /// Build with `--release` (`target/release`) rather than the dev profile.
    pub release: bool,
    /// Cross-compile for this target triple (`target/<triple>/<profile>`).
    pub target: Option<String>,
    /// Build with `cargo zigbuild` rather than `cargo build` (static musl).
    pub zig: bool,
    /// `--shipped` only: passed to the one build as `--features` (`pkg/feat`).
    pub features: Vec<String>,
    /// `--shipped` only: more workspace packages whose bins join the one build
    /// (the release adds `orrery-relay`).
    pub packages: Vec<String>,
    /// `--shipped` only: build with `--locked`.
    pub locked: bool,
}

impl Options {
    /// The folder cargo builds this profile (and target, if any) into.
    fn out_dir(&self, target: &Path) -> PathBuf {
        let base = match &self.target {
            Some(triple) => target.join(triple),
            None => target.to_path_buf(),
        };
        base.join(if self.release { "release" } else { "debug" })
    }
}

/// One in-repo extension that has a bin target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevExt {
    /// Its id, from `[extension] id` in `orrery.toml`.
    pub id: String,
    /// The cargo package name.
    pub package: String,
    /// The bin target built with `--bin`.
    pub bin: String,
    /// The directory `orrery.toml` lives in: the crate's, or a client's
    /// `package/`.
    pub dir: PathBuf,
    /// A client package: its manifest is staged as written.
    pub client: bool,
}

/// Build, stage and (unless asked not to) link every extension.
///
/// # Errors
///
/// A sentence naming the step that failed and what to do about it. Every
/// extension is attempted; the error lists the ones that did not make it.
pub fn run(root: &Path, options: &Options) -> Result<(), String> {
    let metadata = cargo_metadata(root)?;
    let target = PathBuf::from(
        metadata["target_directory"]
            .as_str()
            .ok_or("cargo metadata named no target_directory")?,
    );
    let exts = discover(&metadata)?;
    let exts: Vec<DevExt> = exts
        .into_iter()
        .filter(|e| {
            options.only.is_empty() || options.only.iter().any(|o| o == &e.id || o == &e.package)
        })
        .filter(|e| !options.shipped || !e.dir.starts_with(examples_root(&metadata)))
        .collect();
    if exts.is_empty() {
        return Err("no in-repo extension with a bin target matched; check --only and that the crate has a `[[bin]]` named after it".to_owned());
    }
    if options.shipped {
        let mut extra = vec![(
            "orrery-cli".to_owned(),
            package_bins(&metadata, "orrery-cli")?,
        )];
        for p in &options.packages {
            if !extra.iter().any(|(n, _)| n == p) {
                extra.push((p.clone(), package_bins(&metadata, p)?));
            }
        }
        return run_shipped(root, &target, &exts, &extra, options);
    }

    let orrery = if options.no_install {
        None
    } else {
        Some(ensure_orrery(root, &target)?)
    };
    let stage_root = target.join("ext-stage");

    let mut failed = Vec::new();
    for ext in &exts {
        match build_and_stage(root, &target, &stage_root, options, ext) {
            Ok(stage) => match &orrery {
                None => println!("dev-extensions: {} staged at {}", ext.id, stage.display()),
                Some(bin) => match link(root, bin, &stage) {
                    Ok(()) => println!(
                        "dev-extensions: {} staged at {} and linked into ~/.orrery/extensions",
                        ext.id,
                        stage.display()
                    ),
                    Err(e) => {
                        eprintln!("dev-extensions: {} not linked: {e}", ext.id);
                        failed.push(ext.id.clone());
                    }
                },
            },
            Err(e) => {
                eprintln!("dev-extensions: {} not built: {e}", ext.id);
                failed.push(ext.id.clone());
            }
        }
    }
    finish(failed)
}

/// `--shipped`: build `orrery`, every extension and `extra` in one cargo run, stage
/// every package beside `orrery`, then copy each staged folder into
/// `$HOME/.orrery/extensions` (decision 0069 §3) unless `no_install`.
fn run_shipped(
    root: &Path,
    target: &Path,
    exts: &[DevExt],
    extra: &[(String, Vec<String>)],
    options: &Options,
) -> Result<(), String> {
    // Resolved before the build, so a missing home fails before the long step.
    let userprofile = std::env::var_os("USERPROFILE");
    let home = if options.no_install {
        None
    } else {
        Some(user_home()?)
    };
    // One cargo run for everything: separate runs with different feature sets
    // rebuild the shared dependencies once per run. Always rebuilt: the shipped
    // folder is only right beside the `orrery` it was built with.
    let selection = shipped_selection(exts, extra, options);
    let ok = cargo_build(root, options, &selection)
        .map_err(|e| format!("could not run cargo build: {e}"))?
        .success();
    let orrery = options
        .out_dir(target)
        .join(format!("orrery{}", exe_suffix(options)));
    if !ok || !orrery.is_file() {
        return Err(format!(
            "cargo build failed; run `cargo {}` to see the error",
            build_args(options, &selection).join(" ")
        ));
    }
    let stage_root = options.out_dir(target).join("extensions");

    let mut failed = Vec::new();
    let mut staged = Vec::new();
    for ext in exts {
        match stage(target, &stage_root, options, ext) {
            Ok(stage) => staged.push((&ext.id, stage)),
            Err(e) => {
                eprintln!("dev-extensions: {} not built: {e}", ext.id);
                failed.push(ext.id.clone());
            }
        }
    }

    let Some(home) = home else {
        for (id, stage) in &staged {
            println!("dev-extensions: {id} staged at {}", stage.display());
        }
        return finish(failed);
    };
    // `ORRERY_HOME` (a dev home beside an installed Orrery) wins over `~/.orrery`.
    let extensions = std::env::var_os("ORRERY_HOME")
        .filter(|d| !d.is_empty())
        .map_or_else(|| home.join(".orrery"), PathBuf::from)
        .join("extensions");
    for (id, stage) in &staged {
        let dest = extensions.join(id);
        match copy_package(stage, &dest) {
            Ok(()) => println!(
                "dev-extensions: {id} staged at {} and copied into {}",
                stage.display(),
                dest.display()
            ),
            Err(e) => {
                eprintln!("dev-extensions: {id} not copied: {e}");
                failed.push((*id).clone());
            }
        }
    }
    let dev_home = std::env::var_os("ORRERY_HOME").is_some_and(|d| !d.is_empty());
    println!("dev-extensions: into {}", extensions.display());
    if !dev_home && is_user_profile(&home, userprofile.as_deref()) {
        println!(
            "dev-extensions: note: an installed Orrery uses these too; use `pnpm orrery:build` (a dev home, ORRERY_HOME) to keep them apart"
        );
    }
    finish(failed)
}

/// `Ok` when every id made it; otherwise one error listing the ones that did not.
fn finish(failed: Vec<String>) -> Result<(), String> {
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("{} failed: {}", failed.len(), failed.join(", ")))
    }
}

/// The home that holds `.orrery/extensions`: `Os::home()`, which is `HOME`, else
/// `USERPROFILE` on Windows. An empty value counts as unset.
///
/// # Errors
///
/// When none is set, naming both so the person knows which to set.
fn user_home() -> Result<PathBuf, String> {
    Os::home().ok_or_else(|| {
        "neither HOME nor USERPROFILE is set; set HOME to the folder whose .orrery/extensions should receive the extensions".to_owned()
    })
}

/// Whether `home` is the real user profile (`USERPROFILE`) rather than a sandbox
/// that `HOME` points at.
fn is_user_profile(home: &Path, userprofile: Option<&OsStr>) -> bool {
    let norm = |p: &str| p.trim_end_matches(['\\', '/']).to_ascii_lowercase();
    userprofile.is_some_and(|u| norm(&u.to_string_lossy()) == norm(&home.to_string_lossy()))
}

/// Replace `dest` with a plain recursive copy of the staged package `src`.
fn copy_package(src: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        std::fs::remove_dir_all(dest).map_err(|e| {
            format!(
                "could not clear {}: {e}; stop the extension if it is running from there and retry",
                dest.display()
            )
        })?;
    }
    copy_dir(src, dest)
}

/// A recursive copy with `std::fs`: directories are created, files copied, no links made.
fn copy_dir(src: &Path, dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest)
        .map_err(|e| format!("could not create {}: {e}", dest.display()))?;
    let entries =
        std::fs::read_dir(src).map_err(|e| format!("could not read {}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("could not read {}: {e}", src.display()))?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        let is_dir = entry
            .file_type()
            .map_err(|e| format!("could not stat {}: {e}", from.display()))?
            .is_dir();
        if is_dir {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|e| {
                format!("could not copy {} to {}: {e}", from.display(), to.display())
            })?;
        }
    }
    Ok(())
}

/// `cargo metadata` for the workspace, as JSON.
pub(crate) fn cargo_metadata(root: &Path) -> Result<serde_json::Value, String> {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("could not run cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata failed: {}; run `cargo metadata --no-deps` in the repo root to see why",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata is not JSON: {e}"))
}

/// Where the in-repo examples live; `--shipped` leaves them out.
fn examples_root(metadata: &serde_json::Value) -> PathBuf {
    PathBuf::from(metadata["workspace_root"].as_str().unwrap_or_default())
        .join("harness/extensions/examples")
}

/// The in-repo extension crates that have a bin target, and their ids.
///
/// A crate with no `orrery.toml` is skipped with a note: without a manifest there
/// is no id to install it under.
pub(crate) fn discover(metadata: &serde_json::Value) -> Result<Vec<DevExt>, String> {
    let workspace = PathBuf::from(
        metadata["workspace_root"]
            .as_str()
            .ok_or("cargo metadata named no workspace_root")?,
    );
    let roots = [
        workspace.join("harness/extensions/crates"),
        workspace.join("harness/extensions/examples"),
    ];
    let clients = workspace.join("harness/clients");
    let mut found = Vec::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let manifest = PathBuf::from(package["manifest_path"].as_str().unwrap_or_default());
        let Some(dir) = manifest.parent() else {
            continue;
        };
        let client = dir.starts_with(&clients);
        if !client && !roots.iter().any(|r| dir.starts_with(r)) {
            continue;
        }
        // A client crate is a package only when it ships `package/orrery.toml`.
        let dir = if client {
            let package = dir.join("package");
            if !package.join("orrery.toml").is_file() {
                continue;
            }
            package
        } else {
            dir.to_path_buf()
        };
        let name = package["name"].as_str().unwrap_or_default().to_owned();
        let bins: Vec<&str> = package["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| {
                t["kind"]
                    .as_array()
                    .is_some_and(|k| k.iter().any(|k| k == "bin"))
            })
            .filter_map(|t| t["name"].as_str())
            .collect();
        let Some(bin) = bins.iter().find(|b| **b == name).or(bins.first()) else {
            continue;
        };
        let orrery_toml = dir.join("orrery.toml");
        let Ok(text) = std::fs::read_to_string(&orrery_toml) else {
            eprintln!(
                "dev-extensions: skip {name}: no orrery.toml in {}",
                dir.display()
            );
            continue;
        };
        let doc: DocumentMut = text
            .parse()
            .map_err(|e| format!("{}: does not parse: {e}", orrery_toml.display()))?;
        // A client package names itself with `name`, the folder it installs into.
        let Some(id) = doc
            .get("extension")
            .and_then(|e| e.get("id").or_else(|| e.get("name")))
            .and_then(|v| v.as_str())
        else {
            return Err(format!(
                "{}: no `[extension] id`; add one so the extension can be installed",
                orrery_toml.display()
            ));
        };
        found.push(DevExt {
            id: id.to_owned(),
            package: name.clone(),
            bin: (*bin).to_owned(),
            dir,
            client,
        });
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(found)
}

/// `cargo build|zigbuild -j 6 [--release] [--target <triple>] <rest>`.
/// `build|zigbuild -j 6 [--release] [--target <triple>] <rest>`: cargo's arguments.
fn build_args(options: &Options, rest: &[String]) -> Vec<String> {
    let mut args = vec![
        if options.zig { "zigbuild" } else { "build" }.to_owned(),
        "-j".to_owned(),
        "6".to_owned(),
    ];
    if options.release {
        args.push("--release".to_owned());
    }
    if let Some(triple) = &options.target {
        args.extend(["--target".to_owned(), triple.clone()]);
    }
    args.extend(rest.iter().cloned());
    args
}

fn cargo_build(
    root: &Path,
    options: &Options,
    rest: &[String],
) -> std::io::Result<std::process::ExitStatus> {
    Command::new(env!("CARGO"))
        .args(build_args(options, rest))
        .current_dir(root)
        .status()
}

/// The one `--shipped` build: every extension's bin, `extra`'s bins (`orrery-cli`
/// and what the release adds), the release features and `--locked`.
fn shipped_selection(
    exts: &[DevExt],
    extra: &[(String, Vec<String>)],
    options: &Options,
) -> Vec<String> {
    let mut args = Vec::new();
    for ext in exts {
        args.extend([
            "-p".to_owned(),
            ext.package.clone(),
            "--bin".to_owned(),
            ext.bin.clone(),
        ]);
    }
    for (package, bins) in extra {
        args.extend(["-p".to_owned(), package.clone()]);
        for bin in bins {
            args.extend(["--bin".to_owned(), bin.clone()]);
        }
    }
    if !options.features.is_empty() {
        args.extend(["--features".to_owned(), options.features.join(",")]);
    }
    if options.locked {
        args.push("--locked".to_owned());
    }
    args
}

/// A workspace package's bin targets, from `cargo metadata`.
fn package_bins(metadata: &serde_json::Value, package: &str) -> Result<Vec<String>, String> {
    let pkg = metadata["packages"]
        .as_array()
        .and_then(|ps| ps.iter().find(|p| p["name"] == package))
        .ok_or_else(|| format!("no workspace package named `{package}`"))?;
    Ok(pkg["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| {
            t["kind"]
                .as_array()
                .is_some_and(|k| k.iter().any(|k| k == "bin"))
        })
        .filter_map(|t| t["name"].as_str().map(str::to_owned))
        .collect())
}

/// Build the bin, then write `<stage_root>/<id>/`. Returns the folder.
fn build_and_stage(
    root: &Path,
    target: &Path,
    stage_root: &Path,
    options: &Options,
    ext: &DevExt,
) -> Result<PathBuf, String> {
    let rest = ["-p", &ext.package, "--bin", &ext.bin].map(str::to_owned);
    let status =
        cargo_build(root, options, &rest).map_err(|e| format!("could not run cargo build: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cargo build failed; run `cargo build -p {} --bin {}` to see the error",
            ext.package, ext.bin
        ));
    }
    stage(target, stage_root, options, ext)
}

/// Write `<stage_root>/<id>/` from a bin already built. Returns the folder.
fn stage(
    target: &Path,
    stage_root: &Path,
    options: &Options,
    ext: &DevExt,
) -> Result<PathBuf, String> {
    let exe_name = format!("{}{}", ext.bin, exe_suffix(options));
    let built = options.out_dir(target).join(&exe_name);
    let stage = stage_root.join(&ext.id);
    // A running extension can hold the staged exe; clear what we can.
    if stage.exists() {
        std::fs::remove_dir_all(&stage).map_err(|e| {
            format!(
                "could not clear {}: {e}; stop the extension (`orrery ext ps` lists it) and retry",
                stage.display()
            )
        })?;
    }
    std::fs::create_dir_all(&stage)
        .map_err(|e| format!("could not create {}: {e}", stage.display()))?;

    let text = std::fs::read_to_string(ext.dir.join("orrery.toml"))
        .map_err(|e| format!("could not read orrery.toml: {e}"))?;
    let manifest = if ext.client {
        text
    } else {
        rewrite_manifest(&text, &exe_name)?
    };
    std::fs::write(stage.join("orrery.toml"), manifest)
        .map_err(|e| format!("could not write the staged orrery.toml: {e}"))?;
    std::fs::copy(&built, stage.join(&exe_name))
        .map_err(|e| format!("could not copy {} into the stage: {e}", built.display()))?;
    // The skills it ships (decision 0128): the release zip takes the stage whole.
    let skills = ext.dir.join("skills");
    if skills.is_dir() {
        copy_dir(&skills, &stage.join("skills"))?;
    }
    // Its views (decision 0142): the JSX the ADE compiles when it loads them,
    // copied as written. Their tests and packages stay in the repository.
    let views = ext.dir.join("views");
    if views.is_dir() {
        copy_dir(&views, &stage.join("views"))?;
    }
    Ok(stage)
}

/// The staged `orrery.toml`: the crate's own manifest, with `[process] command`
/// naming the executable as built for the target (`.exe` on Windows).
/// Everything else is kept as written: the manifest already says
/// `runtime = "process"` (plan 39 P9, decision 0066 §1).
///
/// # Errors
///
/// When the manifest does not parse, is not `runtime = "process"`, or `process`
/// is not a table.
pub fn rewrite_manifest(text: &str, exe: &str) -> Result<String, String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("orrery.toml does not parse: {e}"))?;
    if doc.get("runtime").and_then(Item::as_str) != Some("process") {
        return Err("orrery.toml: an extension with a bin is a process; write `runtime = \"process\"` and a `[process]` table with `command = \"./<exe>\"` and `channel = \"pipe\"`".to_owned());
    }
    let process = doc
        .entry("process")
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| {
            "orrery.toml: `process` is not a table; write it as `[process]`".to_owned()
        })?;
    process["command"] = value(format!("./{exe}"));
    Ok(doc.to_string())
}

/// The built `orrery` binary, building it first when it is missing.
fn ensure_orrery(root: &Path, target: &Path) -> Result<PathBuf, String> {
    let bin = target
        .join("debug")
        .join(format!("orrery{}", std::env::consts::EXE_SUFFIX));
    if bin.is_file() {
        return Ok(bin);
    }
    let status = Command::new(env!("CARGO"))
        .args(["build", "-p", "orrery-cli", "-j", "6"])
        .current_dir(root)
        .status()
        .map_err(|e| format!("could not run cargo build -p orrery-cli: {e}"))?;
    if !status.success() || !bin.is_file() {
        return Err(
            "could not build `orrery`; run `cargo build -p orrery-cli` to see the error".to_owned(),
        );
    }
    Ok(bin)
}

/// `.exe` when the build is for Windows, whatever the host.
fn exe_suffix(options: &Options) -> &'static str {
    match &options.target {
        Some(triple) if triple.contains("windows") => ".exe",
        Some(_) => "",
        None => std::env::consts::EXE_SUFFIX,
    }
}

/// `orrery install --link <stage> --yes --force`.
fn link(root: &Path, orrery: &Path, stage: &Path) -> Result<(), String> {
    let out = Command::new(orrery)
        .args(["install", "--link"])
        .arg(stage)
        .args(["--yes", "--force"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("could not run {}: {e}", orrery.display()))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "orrery install --link failed: {}; on Windows --link needs Developer Mode, \
         or run with --no-install and install the folder by hand",
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_names_the_exe_and_keeps_the_rest() {
        let text = "api = \"orrery-ext/1\"\nruntime = \"process\"\n\n[extension]\nid = \"git\"\nversion = \"0.1.0\"\n\n[process]\ncommand = \"./git\"\nchannel = \"pipe\"\nargs = [\"--quiet\"]\n";
        let out = rewrite_manifest(text, "git.exe").unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(doc["runtime"].as_str(), Some("process"));
        assert_eq!(doc["api"].as_str(), Some("orrery-ext/1"));
        assert_eq!(doc["extension"]["id"].as_str(), Some("git"));
        assert_eq!(doc["process"]["command"].as_str(), Some("./git.exe"));
        assert_eq!(doc["process"]["channel"].as_str(), Some("pipe"));
        assert_eq!(doc["process"]["args"][0].as_str(), Some("--quiet"));
    }

    /// `runtime = "native"` is retired (plan 39 P9): staging no longer flips it.
    #[test]
    fn rewrite_refuses_a_manifest_that_is_not_a_process() {
        let err =
            rewrite_manifest("runtime = \"native\"\n\n[extension]\nid = \"x\"\n", "x").unwrap_err();
        assert!(err.contains("runtime = \"process\""), "{err}");
    }

    #[test]
    fn rewrite_refuses_a_process_that_is_not_a_table() {
        let err = rewrite_manifest("runtime = \"process\"\nprocess = \"./x\"\n", "x").unwrap_err();
        assert!(err.contains("`process` is not a table"), "{err}");
    }

    #[test]
    fn rewrite_keeps_cache_offers_and_the_other_process_keys() {
        let text = "runtime = \"process\"\n\n[extension]\nid = \"x\"\n\n[process]\ncommand = \"./x\"\nchannel = \"pipe\"\ncache_offers = false\nargs = [\"--quiet\"]\n";
        let out = rewrite_manifest(text, "x").unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(doc["process"]["cache_offers"].as_bool(), Some(false));
        assert_eq!(doc["process"]["args"][0].as_str(), Some("--quiet"));
        assert_eq!(doc["process"]["channel"].as_str(), Some("pipe"));
    }

    /// Every first-party manifest with a bin says `runtime = "process"` over the
    /// pipe as written (plan 39 P9).
    #[test]
    fn shipped_builds_everything_in_one_cargo_run() {
        let ext = |id: &str| DevExt {
            id: id.into(),
            package: format!("orrery-ext-{id}"),
            bin: format!("orrery-ext-{id}"),
            dir: PathBuf::new(),
            client: false,
        };
        let options = Options {
            release: true,
            target: Some("x86_64-pc-windows-msvc".into()),
            features: vec!["orrery-cli/k8s".into()],
            locked: true,
            ..Options::default()
        };
        let extra = [
            ("orrery-cli".to_owned(), vec!["orrery".to_owned()]),
            ("orrery-relay".to_owned(), vec!["orrery-relay".to_owned()]),
        ];
        let rest = shipped_selection(&[ext("git"), ext("theme")], &extra, &options);
        assert_eq!(
            build_args(&options, &rest),
            [
                "build",
                "-j",
                "6",
                "--release",
                "--target",
                "x86_64-pc-windows-msvc",
                "-p",
                "orrery-ext-git",
                "--bin",
                "orrery-ext-git",
                "-p",
                "orrery-ext-theme",
                "--bin",
                "orrery-ext-theme",
                "-p",
                "orrery-cli",
                "--bin",
                "orrery",
                "-p",
                "orrery-relay",
                "--bin",
                "orrery-relay",
                "--features",
                "orrery-cli/k8s",
                "--locked",
            ]
        );
        let zig = Options {
            zig: true,
            ..Options::default()
        };
        assert_eq!(build_args(&zig, &[])[0], "zigbuild");
    }

    #[test]
    fn first_party_manifests_are_pipe_processes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../extensions");
        for dir in ["crates", "examples"] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap().flatten() {
                let toml = entry.path().join("orrery.toml");
                if !toml.is_file() || !entry.path().join("src/main.rs").is_file() {
                    continue;
                }
                let doc: DocumentMut = std::fs::read_to_string(&toml).unwrap().parse().unwrap();
                // A client owns the terminal and talks to the host over ORRERY_ENDPOINT
                // (decision 0038 §5), never the pipe: the rule is for tool and provider processes.
                if doc.get("provides").and_then(|p| p.get("clients")).is_some() {
                    continue;
                }
                // `runtime` at the top, or in the `[extension]` table of the newer form.
                let runtime = doc
                    .get("runtime")
                    .or_else(|| doc.get("extension").and_then(|e| e.get("runtime")))
                    .and_then(|r| r.as_str());
                assert_eq!(runtime, Some("process"), "{}", toml.display());
                assert_eq!(
                    doc["process"]["channel"].as_str(),
                    Some("pipe"),
                    "{}",
                    toml.display()
                );
            }
        }
    }

    #[test]
    fn the_agents_manifest_keeps_cache_offers_when_staged() {
        let text = include_str!("../../extensions/crates/orrery-ext-agents/orrery.toml");
        let out = rewrite_manifest(text, "orrery-ext-agents").unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(doc["runtime"].as_str(), Some("process"));
        assert_eq!(doc["process"]["cache_offers"].as_bool(), Some(false));
    }

    /// `--shipped` copies a staged package over the installed folder of its id and
    /// leaves every other id's folder alone (decision 0069 §3).
    #[test]
    fn copy_replaces_the_id_and_leaves_the_others() {
        let base = std::env::temp_dir().join(format!("xtask-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let stage = base.join("stage/git");
        std::fs::create_dir_all(stage.join("bin")).unwrap();
        std::fs::write(stage.join("orrery.toml"), "new").unwrap();
        std::fs::write(stage.join("bin/git"), "exe").unwrap();
        let extensions = base.join("home/.orrery/extensions");
        std::fs::create_dir_all(extensions.join("git")).unwrap();
        std::fs::write(extensions.join("git/stale.txt"), "old").unwrap();
        std::fs::create_dir_all(extensions.join("other")).unwrap();
        std::fs::write(extensions.join("other/keep.txt"), "keep").unwrap();

        copy_package(&stage, &extensions.join("git")).unwrap();

        assert!(!extensions.join("git/stale.txt").exists());
        let read = |p: &str| std::fs::read_to_string(extensions.join(p)).unwrap();
        assert_eq!(read("git/orrery.toml"), "new");
        assert_eq!(read("git/bin/git"), "exe");
        assert_eq!(read("other/keep.txt"), "keep");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Decision 0142: an extension's views ride in its staged package, so a
    /// shipped extension's view is there when the ADE loads it.
    #[test]
    fn a_package_takes_its_views_and_skills() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("target");
        let options = Options {
            only: vec![],
            no_install: true,
            shipped: false,
            release: false,
            target: None,
            zig: false,
            features: vec![],
            packages: vec![],
            locked: false,
        };
        let exe = format!("orrery-ext-lsp{}", exe_suffix(&options));
        let built = options.out_dir(&target);
        std::fs::create_dir_all(&built).unwrap();
        std::fs::write(built.join(&exe), "exe").unwrap();
        let dir = tmp.path().join("crate");
        std::fs::create_dir_all(dir.join("views")).unwrap();
        std::fs::create_dir_all(dir.join("skills")).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "api = \"orrery-ext/2\"
runtime = \"process\"

[extension]
id = \"lsp\"
version = \"0.1.0\"

[process]
command = \"./x\"
channel = \"pipe\"
",
        )
        .unwrap();
        std::fs::write(
            dir.join("views").join("panel.tsx"),
            "export default () => null;",
        )
        .unwrap();
        std::fs::write(dir.join("skills").join("SKILL.md"), "# s").unwrap();
        let ext = DevExt {
            id: "lsp".into(),
            package: "orrery-ext-lsp".into(),
            bin: "orrery-ext-lsp".into(),
            dir,
            client: false,
        };
        let staged = stage(&target, &tmp.path().join("stage"), &options, &ext).unwrap();
        assert!(
            staged.join("views").join("panel.tsx").is_file(),
            "the view is in the package"
        );
        assert!(staged.join("skills").join("SKILL.md").is_file());
        assert!(staged.join(&exe).is_file());
    }
}
