//! Nothing outside `orrery-platform` asks which OS it is on (decision 0110).
//!
//! Scans the `src/` of every harness crate for `cfg(windows)`, `cfg(unix)`,
//! `cfg(target_os)`, `cfg!(...)` and `consts::OS`. Test modules are skipped.
//!
//! # Limits
//!
//! - A line scan, not a parse: everything after a file's first `#[cfg(test)]` counts
//!   as test code, so a test module must come last.
//! - `examples/` and test folders are not scanned, and neither is TypeScript.

use std::path::Path;

/// Where OS-specific code is allowed, and why.
const ALLOWED: &[&str] = &[
    "core/crates/orrery-platform/",
    // crossterm's `Command` has a method that exists only on Windows, so its impl
    // for a type of ours cannot move out of the crate that owns the type.
    "clients/ratatui/src/terminal.rs",
];

const NEEDLES: &[&str] = &[
    "cfg(windows",
    "cfg(unix",
    "cfg(target_os",
    "cfg(not(windows",
    "cfg(not(unix",
    "cfg(not(target_os",
    "cfg(any(windows",
    "cfg(any(unix",
    "cfg(any(target_os",
    "cfg(all(windows",
    "cfg(all(unix",
    "cfg(all(target_os",
    "cfg!(windows",
    "cfg!(unix",
    "cfg!(target_os",
    "cfg!(any(windows",
    "consts::OS",
];

/// The lines of `text` that ask which OS this is, with their 1-based numbers.
#[must_use]
pub fn violations_in(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let code = line.trim_start();
        if code.starts_with("#[cfg(test)]") {
            break;
        }
        if code.starts_with("//") {
            continue;
        }
        if NEEDLES.iter().any(|n| code.contains(n)) {
            out.push((i + 1, code.to_owned()));
        }
    }
    out
}

/// Every violation under `<root>/harness`, as `path:line: code`.
///
/// # Errors
///
/// A folder cannot be read.
pub fn check(root: &Path) -> Result<Vec<String>, String> {
    let harness = root.join("harness");
    let mut out = Vec::new();
    for top in ["core/crates", "clients", "extensions/crates", "xtask"] {
        walk(&harness.join(top), &harness, &mut out)?;
    }
    Ok(out)
}

fn walk(dir: &Path, harness: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        if path.is_dir() {
            if !matches!(
                name.as_deref(),
                Some("tests" | "examples" | "target" | "node_modules" | "dist")
            ) {
                walk(&path, harness, out)?;
            }
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let rel = path
            .strip_prefix(harness)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        // Only code that ships: a crate's `src/`. This file names what it looks for.
        if !rel.contains("/src/")
            || rel.ends_with("xtask/src/platform_check.rs")
            || ALLOWED.iter().any(|a| rel.starts_with(a))
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{rel}: {e}"))?;
        for (line, code) in violations_in(&text) {
            out.push(format!("harness/{rel}:{line}: {code}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::violations_in;

    #[test]
    fn an_os_check_is_named_with_its_line() {
        let found = violations_in("fn a() {}\n    if cfg!(windows) {}\n#[cfg(unix)]\nfn b() {}\n");
        assert_eq!(found.iter().map(|f| f.0).collect::<Vec<_>>(), [2, 3]);
    }

    #[test]
    fn a_comment_and_a_test_module_are_left_alone() {
        let text = "// cfg(windows) in a comment\n#[cfg(test)]\nmod t { #[cfg(unix)] fn a() {} }\n";
        assert!(violations_in(text).is_empty());
    }

    #[test]
    fn asking_for_a_cpu_or_a_feature_is_not_asking_for_an_os() {
        assert!(
            violations_in("#[cfg(feature = \"k8s\")]\nlet a = std::env::consts::ARCH;\n")
                .is_empty()
        );
    }
}
