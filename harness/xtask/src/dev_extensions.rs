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
    // A linked view reads its `.wasm` from the source folder: rebuild there what is older than its crate.
    let wasm_target = target.join("wasm-views");
    for parent in ["harness/extensions/views", "harness/extensions/examples"] {
        let Ok(dirs) = std::fs::read_dir(root.join(parent)) else {
            continue;
        };
        for dir in dirs.flatten().map(|e| e.path()) {
            if let Err(e) = refresh_linked_views(&dir, &|krate| build_wasm(krate, &wasm_target)) {
                eprintln!("dev-extensions: warning: {e}; a linked copy keeps its last build");
            }
        }
    }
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
    let mut staged: Vec<(String, PathBuf)> = Vec::new();
    for ext in exts {
        match stage(target, &stage_root, options, ext) {
            Ok(stage) => staged.push((ext.id.clone(), stage)),
            Err(e) => {
                eprintln!("dev-extensions: {} not built: {e}", ext.id);
                failed.push(ext.id.clone());
            }
        }
    }
    // The data-only packages that come with Orrery (decision 0148 §2): the
    // launchers, copied as written; nothing to build.
    match stage_data_only(&root.join("harness/extensions/launchers"), &stage_root) {
        Ok(mut more) => staged.append(&mut more),
        Err(e) => {
            eprintln!("dev-extensions: launchers not staged: {e}");
            failed.push("launchers".to_owned());
        }
    }
    // Performance too (decision 0160 §10): its Rust views built into the shared target, their `.wasm` staged.
    let wasm_target = target.join("wasm-views");
    match stage_rust_view(
        &root.join("harness/extensions/views/performance"),
        &stage_root,
        &|krate| build_wasm(krate, &wasm_target),
    ) {
        Ok(one) => staged.push(one),
        Err(e) => {
            eprintln!("dev-extensions: performance not staged: {e}");
            failed.push("performance".to_owned());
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
                failed.push(id.clone());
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

/// Every folder under `dir` with an `orrery.toml` (a data-only package: no
/// process, nothing to build), copied whole into `stage_root/<id>`. A folder
/// without a manifest is skipped; a manifest without an id is an error.
fn stage_data_only(dir: &Path, stage_root: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(out);
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("orrery.toml").is_file())
        .collect();
    dirs.sort();
    for src in dirs {
        let manifest = src.join("orrery.toml");
        let text = std::fs::read_to_string(&manifest)
            .map_err(|e| format!("could not read {}: {e}", manifest.display()))?;
        let doc: DocumentMut = text
            .parse()
            .map_err(|e| format!("{}: does not parse: {e}", manifest.display()))?;
        let id = doc
            .get("extension")
            .and_then(|e| e.get("id"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{}: no `[extension] id`; add one", manifest.display()))?
            .to_owned();
        let dest = stage_root.join(&id);
        copy_package(&src, &dest)?;
        out.push((id, dest));
    }
    Ok(out)
}

/// A JSX view's package at `src` (no process, nothing to build), staged in
/// `stage_root/<id>`: its `orrery.toml` and its `views/`, nothing else of the
/// folder (`node_modules`, tests, `package.json` stay in the repository).
fn stage_view(src: &Path, stage_root: &Path) -> Result<(String, PathBuf), String> {
    let manifest = src.join("orrery.toml");
    let text = std::fs::read_to_string(&manifest)
        .map_err(|e| format!("could not read {}: {e}", manifest.display()))?;
    let doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("{}: does not parse: {e}", manifest.display()))?;
    let id = doc
        .get("extension")
        .and_then(|e| e.get("id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{}: no `[extension] id`; add one", manifest.display()))?
        .to_owned();
    let dest = stage_root.join(&id);
    if dest.exists() {
        std::fs::remove_dir_all(&dest)
            .map_err(|e| format!("could not clear {}: {e}", dest.display()))?;
    }
    std::fs::create_dir_all(&dest)
        .map_err(|e| format!("could not create {}: {e}", dest.display()))?;
    std::fs::write(dest.join("orrery.toml"), text)
        .map_err(|e| format!("could not write the manifest into {}: {e}", dest.display()))?;
    copy_views(&src.join("views"), &dest.join("views"))?;
    Ok((id, dest))
}

/// A package whose views are Rust (decision 0157), staged as [`stage_view`] does, then each `[surface.<id>] rust`
/// crate built by `build` (which answers the `.wasm`) and copied to the surface's `entry` in the stage. Nothing is
/// built into the repository.
fn stage_rust_view(
    src: &Path,
    stage_root: &Path,
    build: &dyn Fn(&Path) -> Result<PathBuf, String>,
) -> Result<(String, PathBuf), String> {
    let (id, dest) = stage_view(src, stage_root)?;
    let text = std::fs::read_to_string(dest.join("orrery.toml"))
        .map_err(|e| format!("could not read the staged manifest of {id}: {e}"))?;
    let doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("{id}'s orrery.toml does not parse: {e}"))?;
    let Some(surfaces) = doc.get("surface").and_then(Item::as_table_like) else {
        return Ok((id, dest));
    };
    for (surface, s) in surfaces.iter() {
        let (Some(rust), Some(entry)) = (
            s.get("rust").and_then(Item::as_str),
            s.get("entry").and_then(Item::as_str),
        ) else {
            continue;
        };
        let wasm = build(&src.join(rust))
            .map_err(|e| format!("the Rust view `{id}:{surface}` did not build: {e}"))?;
        let to = dest.join(entry);
        to.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::copy(&wasm, &to).map(drop))
            .map_err(|e| format!("could not copy {} into the stage: {e}", wasm.display()))?;
    }
    Ok((id, dest))
}

/// Each `[surface.<id>] rust` view of the package at `src` whose `entry` is missing or older than its crate's
/// sources, built by `build` and copied to that `entry` in `src`: where `orrery ext dev` links read it (the file is
/// gitignored). A package with no manifest or no Rust view is left alone. The built files it wrote.
fn refresh_linked_views(
    src: &Path,
    build: &dyn Fn(&Path) -> Result<PathBuf, String>,
) -> Result<Vec<PathBuf>, String> {
    let Ok(text) = std::fs::read_to_string(src.join("orrery.toml")) else {
        return Ok(Vec::new());
    };
    let doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("{}: does not parse: {e}", src.join("orrery.toml").display()))?;
    let Some(surfaces) = doc.get("surface").and_then(Item::as_table_like) else {
        return Ok(Vec::new());
    };
    let mut wrote = Vec::new();
    for (surface, s) in surfaces.iter() {
        let (Some(rust), Some(entry)) = (
            s.get("rust").and_then(Item::as_str),
            s.get("entry").and_then(Item::as_str),
        ) else {
            continue;
        };
        let (krate, to) = (src.join(rust), src.join(entry));
        let built_at = std::fs::metadata(&to).and_then(|m| m.modified()).ok();
        if built_at.is_some_and(|at| newest_source(&krate).is_none_or(|s| s <= at)) {
            continue;
        }
        let wasm = build(&krate).map_err(|e| {
            format!(
                "the Rust view `{}:{surface}` did not build: {e}",
                src.display()
            )
        })?;
        std::fs::copy(&wasm, &to)
            .map_err(|e| format!("could not copy {} to {}: {e}", wasm.display(), to.display()))?;
        wrote.push(to);
    }
    Ok(wrote)
}

/// When a Rust source of the crate at `dir` last changed (`.rs`, `Cargo.toml`, `Cargo.lock`; `target/` skipped).
fn newest_source(dir: &Path) -> Option<std::time::SystemTime> {
    let mut newest = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        // `file_type` does not follow links: a link back up never loops.
        let at = match entry.file_type() {
            Ok(t) if t.is_dir() && entry.file_name() != "target" => newest_source(&path),
            Ok(t)
                if t.is_file()
                    && (path.extension().is_some_and(|e| e == "rs")
                        || matches!(
                            entry.file_name().to_str(),
                            Some("Cargo.toml" | "Cargo.lock")
                        )) =>
            {
                entry.metadata().and_then(|m| m.modified()).ok()
            }
            _ => None,
        };
        newest = newest.max(at);
    }
    newest
}

/// The target a Rust view is built for (decision 0157).
const WASM_TARGET: &str = "wasm32-wasip2";

/// Build the view crate at `krate` for [`WASM_TARGET`] in release, into `target_dir`; the `.wasm` it made. The
/// same build as `orrery ext dev` (`orrery-cli-core`'s `rust_view`), into the shared target instead of the crate's.
fn build_wasm(krate: &Path, target_dir: &Path) -> Result<PathBuf, String> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let installed = Command::new(rustc)
        .args(["--print", "sysroot"])
        .current_dir(krate)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| {
            Path::new(String::from_utf8_lossy(&o.stdout).trim())
                .join("lib/rustlib")
                .join(WASM_TARGET)
                .is_dir()
        });
    if !installed {
        return Err(format!(
            "the {WASM_TARGET} target is not installed; run `rustup target add {WASM_TARGET}`, then stage again"
        ));
    }
    let out = Command::new(env!("CARGO"))
        .args([
            "build",
            "--target",
            WASM_TARGET,
            "--release",
            "--message-format=json-render-diagnostics",
        ])
        .current_dir(krate)
        .env("CARGO_TARGET_DIR", target_dir)
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| format!("could not run cargo in {}: {e}", krate.display()))?;
    if !out.status.success() {
        return Err(format!(
            "cargo's error is above; run `cargo build --target {WASM_TARGET} --release` in {} to see it again",
            krate.display()
        ));
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|m| m["reason"] == "compiler-artifact")
        .flat_map(|m| {
            m["filenames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f.as_str().map(PathBuf::from))
                .collect::<Vec<_>>()
        })
        .rfind(|f| f.extension().is_some_and(|e| e == "wasm"))
        .ok_or_else(|| {
            format!(
                "built, but no .wasm came out of {}; a view's crate needs `[lib] crate-type = [\"cdylib\"]`",
                krate.display()
            )
        })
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
/// Cargo's `-j`: 6, or the machine's CPUs when it has fewer. On a 2-CPU, 8 GB CI runner 6 rustc at once ran out of
/// memory and the runner was lost.
fn jobs() -> String {
    std::thread::available_parallelism()
        .map_or(6, |n| n.get().min(6))
        .to_string()
}

/// `build|zigbuild -j <jobs> [--release] [--target <triple>] <rest>`: cargo's arguments.
fn build_args(options: &Options, rest: &[String]) -> Vec<String> {
    let mut args = vec![
        if options.zig { "zigbuild" } else { "build" }.to_owned(),
        "-j".to_owned(),
        jobs(),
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
        text.clone()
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
    // Its views (decision 0142): the JSX the desktop app compiles when it loads them,
    // copied as written. Their tests and packages stay in the repository.
    let views = ext.dir.join("views");
    if views.is_dir() {
        copy_views(&views, &stage.join("views"))?;
    }
    stage_wasm_entries(&text, &ext.dir, &stage)?;
    Ok(stage)
}

/// `views/` without a Rust view's crate (decision 0157): a folder holding a
/// `Cargo.toml`, a `target/` or a `Cargo.lock` stays in the repository; only
/// its built `.wasm` ships, through [`stage_wasm_entries`].
fn copy_views(src: &Path, dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest)
        .map_err(|e| format!("could not create {}: {e}", dest.display()))?;
    let entries =
        std::fs::read_dir(src).map_err(|e| format!("could not read {}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("could not read {}: {e}", src.display()))?;
        let from = entry.path();
        let name = entry.file_name();
        if from.is_dir() {
            if name != "target" && !from.join("Cargo.toml").is_file() {
                copy_views(&from, &dest.join(&name))?;
            }
        } else if name != "Cargo.lock" {
            std::fs::copy(&from, dest.join(&name))
                .map_err(|e| format!("could not copy {} into the stage: {e}", from.display()))?;
        }
    }
    Ok(())
}

/// Every `[surface.<id>] entry` that is a `.wasm` (decision 0157), copied to the
/// same path in the stage, wherever it sits (inside a crate's folder too).
///
/// # Errors
///
/// A `.wasm` entry that is not built, with the command that builds it.
fn stage_wasm_entries(manifest: &str, dir: &Path, stage: &Path) -> Result<(), String> {
    let doc: DocumentMut = manifest
        .parse()
        .map_err(|e| format!("orrery.toml does not parse: {e}"))?;
    let Some(surfaces) = doc.get("surface").and_then(Item::as_table_like) else {
        return Ok(());
    };
    for (id, s) in surfaces.iter() {
        let Some(entry) = s.get("entry").and_then(Item::as_str) else {
            continue;
        };
        if !entry.ends_with(".wasm") {
            continue;
        }
        let from = dir.join(entry);
        if !from.is_file() {
            return Err(format!(
                "`[surface.{id}] entry = \"{entry}\"` is not built in {}; run `orrery ext dev {}` (or `cargo build --target wasm32-wasip2 --release` in its crate and copy the .wasm there), then stage again",
                dir.display(),
                dir.display()
            ));
        }
        let to = stage.join(entry);
        to.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::copy(&from, &to).map(drop))
            .map_err(|e| format!("could not copy {} into the stage: {e}", from.display()))?;
    }
    Ok(())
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
        let jobs = jobs();
        assert!((1..=6).contains(&jobs.parse::<usize>().unwrap()));
        assert_eq!(
            build_args(&options, &rest),
            [
                "build",
                "-j",
                jobs.as_str(),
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
    /// shipped extension's view is there when the desktop app loads it.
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

    /// Decision 0157: a Rust view ships its built `.wasm`, never its crate.
    #[test]
    fn a_rust_view_ships_its_wasm_and_not_its_crate() {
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
        let exe = format!("orrery-ext-x{}", exe_suffix(&options));
        let built = options.out_dir(&target);
        std::fs::create_dir_all(&built).unwrap();
        std::fs::write(built.join(&exe), "exe").unwrap();
        let dir = tmp.path().join("crate");
        let krate = dir.join("views").join("panel");
        for d in ["src", "target/release"] {
            std::fs::create_dir_all(krate.join(d)).unwrap();
        }
        let manifest = "api = \"orrery-ext/2\"
runtime = \"process\"

[extension]
id = \"x\"
version = \"0.1.0\"

[process]
command = \"./x\"
channel = \"pipe\"

[surface.panel]
entry = \"views/panel.wasm\"
rust = \"views/panel\"

[surface.inner]
entry = \"views/panel/inner.wasm\"
rust = \"views/panel\"

[surface.board]
entry = \"views/board.tsx\"
";
        std::fs::write(dir.join("orrery.toml"), manifest).unwrap();
        let views = dir.join("views");
        for (rel, text) in [
            ("panel.wasm", "\0asm"),
            ("board.tsx", "export default () => null;"),
            ("Cargo.lock", "lock"),
            ("panel/Cargo.toml", "[package]"),
            ("panel/src/lib.rs", "// view"),
            ("panel/target/release/big.rlib", "rlib"),
            ("panel/inner.wasm", "\0asm"),
        ] {
            std::fs::write(views.join(rel), text).unwrap();
        }
        let ext = DevExt {
            id: "x".into(),
            package: "orrery-ext-x".into(),
            bin: "orrery-ext-x".into(),
            dir: dir.clone(),
            client: false,
        };
        let stage_root = tmp.path().join("stage");
        let staged = stage(&target, &stage_root, &options, &ext).unwrap();
        let v = staged.join("views");
        assert!(v.join("panel.wasm").is_file() && v.join("board.tsx").is_file());
        assert!(
            v.join("panel").join("inner.wasm").is_file(),
            "an entry inside its crate"
        );
        for gone in [
            "Cargo.lock",
            "panel/Cargo.toml",
            "panel/src",
            "panel/target",
        ] {
            assert!(!v.join(gone).exists(), "{gone} stays in the repository");
        }

        std::fs::remove_file(views.join("panel.wasm")).unwrap();
        let err = stage(&target, &stage_root, &options, &ext).unwrap_err();
        assert!(
            err.contains("is not built") && err.contains("orrery ext dev"),
            "{err}"
        );
    }

    /// Decision 0148 §2: the launchers come with Orrery, so they are staged as
    /// written beside the built packages; a folder without a manifest is not.
    #[test]
    fn launchers_are_staged_as_written() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("launchers");
        std::fs::create_dir_all(src.join("codex")).unwrap();
        std::fs::create_dir_all(src.join("notes")).unwrap();
        std::fs::write(
            src.join("codex").join("orrery.toml"),
            "api = \"orrery-ext/2\"
runtime = \"none\"

[extension]
id = \"codex\"
version = \"0.1.0\"
",
        )
        .unwrap();
        let stage = tmp.path().join("stage");
        let staged = stage_data_only(&src, &stage).unwrap();
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].0, "codex");
        assert!(stage.join("codex").join("orrery.toml").is_file());
        assert!(!stage.join("notes").exists(), "no manifest: not a package");
        assert!(
            stage_data_only(&tmp.path().join("missing"), &stage)
                .unwrap()
                .is_empty()
        );
    }

    /// A view package ships as its manifest and its views, without what only the
    /// repository needs.
    #[test]
    fn a_view_package_is_staged_as_its_manifest_and_views() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("projects");
        std::fs::create_dir_all(src.join("views")).unwrap();
        std::fs::create_dir_all(src.join("node_modules/x")).unwrap();
        std::fs::create_dir_all(src.join("test")).unwrap();
        std::fs::write(
            src.join("orrery.toml"),
            "api = \"orrery-ext/2\"
runtime = \"none\"

[extension]
id = \"projects\"
version = \"0.1.0\"
",
        )
        .unwrap();
        std::fs::write(
            src.join("views/panel.tsx"),
            "export default () => null;
",
        )
        .unwrap();
        std::fs::write(src.join("package.json"), "{}").unwrap();
        let stage = tmp.path().join("stage");
        let (id, dest) = stage_view(&src, &stage).unwrap();
        assert_eq!(id, "projects");
        assert!(dest.join("orrery.toml").is_file() && dest.join("views/panel.tsx").is_file());
        assert!(!dest.join("node_modules").exists() && !dest.join("test").exists());
        assert!(!dest.join("package.json").exists());
    }

    /// Decision 0160 §10: Performance ships as its manifest and each Rust view's built `.wasm` at its `entry`;
    /// its crates stay in the repository, and a view that does not build fails the package.
    #[test]
    fn a_rust_view_package_ships_each_built_wasm_at_its_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("performance");
        for d in ["views/line/src", "views/processes/src", "src"] {
            std::fs::create_dir_all(src.join(d)).unwrap();
        }
        std::fs::write(
            src.join("orrery.toml"),
            "api = \"orrery-ext/2\"
runtime = \"none\"

[extension]
id = \"performance\"
version = \"0.1.0\"

[surface.line]
entry = \"views/line.wasm\"
rust = \"views/line\"
place = \"footer\"

[surface.processes]
entry = \"views/processes.wasm\"
rust = \"views/processes\"
place = \"popup\"
",
        )
        .unwrap();
        for f in [
            "Cargo.toml",
            "views/line/Cargo.toml",
            "views/processes/Cargo.toml",
        ] {
            std::fs::write(src.join(f), "[package]").unwrap();
        }
        let built = tmp.path().join("built");
        std::fs::create_dir_all(&built).unwrap();
        let build = |krate: &Path| -> Result<PathBuf, String> {
            let name = krate.file_name().unwrap().to_string_lossy().into_owned();
            let wasm = built.join(format!("{name}.wasm"));
            std::fs::write(&wasm, format!("\0asm {name}")).map_err(|e| e.to_string())?;
            Ok(wasm)
        };
        let stage = tmp.path().join("stage");
        let (id, dest) = stage_rust_view(&src, &stage, &build).unwrap();
        assert_eq!(id, "performance");
        assert!(dest.join("orrery.toml").is_file());
        assert_eq!(
            std::fs::read_to_string(dest.join("views/line.wasm")).unwrap(),
            "\0asm line"
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("views/processes.wasm")).unwrap(),
            "\0asm processes"
        );
        for gone in ["Cargo.toml", "src", "views/line", "views/processes"] {
            assert!(!dest.join(gone).exists(), "{gone} stays in the repository");
        }
        assert!(
            !src.join("views/line.wasm").exists(),
            "nothing is built into the repository"
        );

        let err = stage_rust_view(&src, &stage, &|_: &Path| -> Result<PathBuf, String> {
            Err(format!("run `rustup target add {WASM_TARGET}`"))
        })
        .unwrap_err();
        assert!(
            err.contains("performance:line") && err.contains("rustup target add wasm32-wasip2"),
            "{err}"
        );
    }

    /// A linked view reads the `.wasm` in its source folder: one older than its crate (or missing) is rebuilt there,
    /// a current one is left alone.
    #[test]
    fn a_linked_view_older_than_its_source_is_rebuilt_where_the_link_reads_it() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("changes-rs");
        std::fs::create_dir_all(src.join("src")).unwrap();
        std::fs::create_dir_all(src.join("views")).unwrap();
        std::fs::create_dir_all(src.join("target")).unwrap();
        std::fs::write(
            src.join("orrery.toml"),
            "[extension]\nid = \"changes-rs\"\n\n[surface.panel]\nentry = \"views/panel.wasm\"\nrust = \".\"\n",
        )
        .unwrap();
        std::fs::write(src.join("Cargo.toml"), "[package]").unwrap();
        std::fs::write(src.join("src/lib.rs"), "// v1").unwrap();
        let built = tmp.path().join("built.wasm");
        let builds = std::cell::Cell::new(0);
        let build = |_: &Path| -> Result<PathBuf, String> {
            builds.set(builds.get() + 1);
            std::fs::write(&built, format!("\0asm {}", builds.get())).map_err(|e| e.to_string())?;
            Ok(built.clone())
        };
        let wasm = src.join("views/panel.wasm");
        // Missing: built.
        assert_eq!(
            refresh_linked_views(&src, &build).unwrap(),
            vec![wasm.clone()]
        );
        assert_eq!(std::fs::read_to_string(&wasm).unwrap(), "\0asm 1");
        // Current: left alone (a newer file in `target/` does not count).
        std::fs::write(src.join("target/x.rs"), "").unwrap();
        assert!(refresh_linked_views(&src, &build).unwrap().is_empty());
        // The source changed after the build: built again.
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(&wasm)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert_eq!(
            refresh_linked_views(&src, &build).unwrap(),
            vec![wasm.clone()]
        );
        assert_eq!(std::fs::read_to_string(&wasm).unwrap(), "\0asm 2");
        // No manifest: nothing to do.
        assert!(refresh_linked_views(tmp.path(), &build).unwrap().is_empty());
    }
}
