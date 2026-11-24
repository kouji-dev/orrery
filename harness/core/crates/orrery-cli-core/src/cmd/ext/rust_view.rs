//! A view written in Rust (decision 0157 §5): `orrery ext dev` builds each
//! `[surface.<id>] rust` crate for `wasm32-wasip2` and copies the `.wasm` to the
//! view's `entry`. A failed build leaves the last good `.wasm` where it was.
//!
//! The crate builds into its own `target/` (never the workspace's shared one,
//! whatever `CARGO_TARGET_DIR` says), so a view's folder builds the same
//! wherever it is.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use orrery_ext_api::ExtensionManifest;

use crate::style::Report;

/// The target a Rust view is built for.
pub const TARGET: &str = "wasm32-wasip2";

/// Build every Rust view of the package at `dir`; the entries written, in order.
///
/// # Errors
///
/// The first view that did not build, with the fix: no `Cargo.toml`, the
/// target not installed, cargo failed (its error is already on stderr), or it
/// built no `.wasm`. The views before it are built; the failing one's `entry`
/// is left as it was.
pub fn build_all(dir: &Path, manifest: &ExtensionManifest) -> Result<Vec<PathBuf>, Report> {
    let ext = manifest.name.as_str();
    let mut built = Vec::new();
    for (id, view) in &manifest.views {
        let Some(rust) = &view.rust else { continue };
        let entry = dir.join(&view.entry);
        build_one(ext, id, &dir.join(rust), &entry).map_err(|r| {
            r.note(if entry.is_file() {
                format!("the last good {} is kept", view.entry)
            } else {
                format!("{} is not built yet, so the view cannot load", view.entry)
            })
        })?;
        built.push(entry);
    }
    Ok(built)
}

fn build_one(ext: &str, id: &str, krate: &Path, entry: &Path) -> Result<(), Report> {
    let rebuild = format!("orrery ext dev --rebuild {ext}");
    if !krate.join("Cargo.toml").is_file() {
        return Err(Report::failure(format!(
            "`[surface.{id}] rust` names {}, which has no Cargo.toml",
            krate.display()
        ))
        .step(
            "point `rust` at the view's crate, or start one",
            "orrery ext new my-view --view rust",
        ));
    }
    if !target_installed(krate) {
        return Err(Report::failure(format!(
            "the Rust view `{id}` needs the {TARGET} target, which is not installed"
        ))
        .step("install it", format!("rustup target add {TARGET}"))
        .step("then build again", rebuild));
    }
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args([
            "build",
            "--target",
            TARGET,
            "--release",
            "--message-format=json-render-diagnostics",
        ])
        .current_dir(krate)
        .env("CARGO_TARGET_DIR", krate.join("target"))
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| {
            Report::failure(format!("could not run cargo for the Rust view `{id}`: {e}"))
                .step("install Rust", "https://rustup.rs")
        })?;
    if !out.status.success() {
        return Err(Report::failure(format!(
            "the Rust view `{id}` did not build: cargo's error is above"
        ))
        .step("fix it, then build again", rebuild));
    }
    let wasm = String::from_utf8_lossy(&out.stdout)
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
        .rfind(|f| f.extension().is_some_and(|e| e == "wasm"));
    let Some(wasm) = wasm else {
        return Err(Report::failure(format!(
            "the Rust view `{id}` built, but no .wasm came out of {}",
            krate.display()
        ))
        .note("a view's crate is a library built as a component: `[lib] crate-type = [\"cdylib\"]` in its Cargo.toml")
        .step("then build again", rebuild));
    };
    let copied = entry
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::copy(&wasm, entry));
    if let Err(e) = copied {
        return Err(Report::failure(format!(
            "built {}, but could not copy it to {}: {e}",
            wasm.display(),
            entry.display()
        ))
        .step("check the folder is writable, then build again", rebuild));
    }
    Ok(())
}

/// Whether the toolchain `krate` builds with has the target's standard library.
/// Asked of `rustc` rather than `rustup`, which a toolchain need not come from.
fn target_installed(krate: &Path) -> bool {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    Command::new(rustc)
        .args(["--print", "sysroot"])
        .current_dir(krate)
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| {
            Path::new(String::from_utf8_lossy(&o.stdout).trim())
                .join("lib/rustlib")
                .join(TARGET)
                .is_dir()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"
api = "orrery-ext/2"
runtime = "none"

[extension]
id = "tiny"
version = "0.1.0"

[surface.panel]
entry = "views/panel.wasm"
rust = "views/panel"
"#;

    const CARGO: &str = r#"[package]
name = "tiny-panel"
version = "0.1.0"
edition = "2024"
publish = false

[lib]
crate-type = ["cdylib"]

[workspace]
"#;

    fn package(lib: &str) -> (tempfile::TempDir, ExtensionManifest) {
        let root = tempfile::tempdir().expect("a temp dir");
        let krate = root.path().join("views/panel");
        std::fs::create_dir_all(krate.join("src")).expect("dirs");
        std::fs::write(root.path().join("orrery.toml"), MANIFEST).expect("manifest");
        std::fs::write(krate.join("Cargo.toml"), CARGO).expect("Cargo.toml");
        std::fs::write(krate.join("src/lib.rs"), lib).expect("lib.rs");
        let m = ExtensionManifest::from_toml_str(MANIFEST, "orrery.toml").expect("manifest");
        (root, m)
    }

    /// Skips (passes) where the target is not installed: nothing to build with.
    #[test]
    fn a_rust_view_builds_to_its_entry_and_a_failed_build_keeps_the_last_good_one() {
        let (root, m) =
            package("#[unsafe(no_mangle)]\npub extern \"C\" fn answer() -> i32 { 42 }\n");
        if !target_installed(root.path()) {
            eprintln!("skipped: `rustup target add {TARGET}` to run this test");
            return;
        }
        let built = build_all(root.path(), &m).unwrap_or_else(|r| panic!("{}", r.render()));
        let entry = root.path().join("views/panel.wasm");
        assert_eq!(built, std::slice::from_ref(&entry));
        let good = std::fs::read(&entry).expect("the entry is written");
        assert!(good.starts_with(b"\0asm"), "a WebAssembly file");
        assert!(
            root.path().join("views/panel/target").is_dir(),
            "built in the crate's own target"
        );

        std::fs::write(root.path().join("views/panel/src/lib.rs"), "not rust").expect("break it");
        let err = build_all(root.path(), &m)
            .expect_err("a broken crate")
            .render();
        assert!(
            err.contains("did not build")
                && err.contains("--rebuild tiny")
                && err.contains("last good"),
            "{err}"
        );
        assert_eq!(std::fs::read(&entry).expect("still there"), good, "kept");
    }

    #[test]
    fn a_missing_crate_is_refused_with_the_fix() {
        let (root, m) = package("");
        std::fs::remove_file(root.path().join("views/panel/Cargo.toml")).expect("rm");
        let err = build_all(root.path(), &m).expect_err("no crate").render();
        assert!(
            err.contains("has no Cargo.toml")
                && err.contains("--view rust")
                && err.contains("not built yet"),
            "{err}"
        );
    }
}
