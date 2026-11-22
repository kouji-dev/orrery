//! TSX to the modules QuickJS runs, with nsh's JSX compiler alone (no
//! rolldown): each file of a folder is compiled on its own and becomes a
//! chunk of the bundle, keyed by its path with a `.js` ending. Shared by
//! `build.rs` (the shell, at build time) and the app (views, at run time).
//!
//! shortcut: a relative import resolves only to a file inside the folder,
//! written `./x.js` or `./x`; packages from `node_modules` are not bundled.
//! Upgrade to `nsh_bundler::bundle` (feature `bundle`) when views need npm
//! packages.

use std::path::{Path, PathBuf};

use nsh_core::element::description::SetDescription;

/// Every module under `root`: (path relative to `root` with `/`, compiled JS).
///
/// # Errors
///
/// The first file that does not read or compile, with its path and a code
/// frame.
pub fn modules(root: &Path, sets: &[SetDescription]) -> Result<Vec<(String, String)>, String> {
    let mut files = Vec::new();
    collect(root, &mut files);
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let source = std::fs::read_to_string(&path)
            .map_err(|e| format!("{rel}: could not be read ({e})"))?;
        let code =
            nsh_bundler::compile_module(&rel, &source, sets).map_err(|e| format!("{rel}: {e}"))?;
        out.push((rel, code));
    }
    Ok(out)
}

/// `views/panel.tsx` -> `views/panel.js`: the id `./panel.js` resolves to.
pub fn chunk_id(rel: &str) -> String {
    format!("{}.js", stem(rel))
}

/// `views/panel.tsx` -> `views/panel`: the id `./panel` resolves to.
pub fn stem(rel: &str) -> &str {
    rel.rsplit_once('.').map_or(rel, |(stem, _)| stem)
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "node_modules" && !name.starts_with('.') {
                collect(&path, out);
            }
        } else if is_module(&name) {
            out.push(path);
        }
    }
}

fn is_module(name: &str) -> bool {
    let module = [".ts", ".tsx", ".js", ".jsx"]
        .iter()
        .any(|e| name.ends_with(e));
    let skipped = name.ends_with(".d.ts") || name.contains(".test.") || name.contains(".spec.");
    module && !skipped
}
