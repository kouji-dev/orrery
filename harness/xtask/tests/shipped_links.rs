//! Plan 39 P9 (decision 0066 §1, §10): the shipped `orrery` links no
//! extension crate but the session store.
//!
//! `cargo tree -p orrery-cli -e normal` is the default build's link set. Every
//! crate in it that lives under `harness/extensions/` or `harness/clients/` must
//! be on the list below, and the list holds only what is not a loadable
//! extension.

use std::path::PathBuf;
use std::process::Command;

/// What the shipped `orrery` may link from `extensions/` and `clients/`.
const ALLOWED: &[&str] = &[
    // Decision 0066 §10: opened before any extension host.
    "orrery-ext-session-sqlite",
    // Decision 0040 §3, 0066 §11: json is the kernel's machine output, a
    // library that is not an extension.
    "orrery-client-json",
    // Plan 42: the catalog drawer behind `orrery ui preview`. Pure drawing, no
    // terminal, no orrery.toml: a library, not an extension.
    "orrery-cells",
];

#[test]
fn the_default_orrery_links_no_extension_but_the_session_store() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repo root exists");
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "orrery-cli",
            "-e",
            "normal",
            "--prefix",
            "none",
        ])
        .current_dir(&root)
        .output()
        .expect("cargo tree runs");
    assert!(
        out.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut linked: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| {
            let l = l.replace('\\', "/");
            l.contains("/harness/extensions/") || l.contains("/harness/clients/")
        })
        .filter_map(|l| l.split_whitespace().next().map(str::to_owned))
        .collect();
    linked.sort();
    linked.dedup();
    let extra: Vec<&String> = linked
        .iter()
        .filter(|name| !ALLOWED.contains(&name.as_str()))
        .collect();
    assert!(
        extra.is_empty(),
        "the default `orrery` links {extra:?}; an extension runs as a process \
         (decision 0066 §1): move it behind `orrery-harness`'s \
         `in-process-extensions` test seam"
    );
    assert!(
        linked.iter().any(|n| n == "orrery-ext-session-sqlite"),
        "the session store is linked (decision 0066 §10): {linked:?}"
    );
}
