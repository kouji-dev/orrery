//! The facade may **wire** an extension. It may not **encode** one.
//!
//! # The class of defect neither existing guard catches
//!
//! `cargo xtask deps-check` allows exactly two core crates to name something
//! outside `core/`: this one, as the composition root, and `orrery-cli`, as a
//! binary. That exemption is correct — a native extension in Rust must be
//! linked at compile time, and somebody has to do the linking.
//!
//! `no_vendor_names` catches vendor *strings*: `anthropic`, `gemini`,
//! `localhost:11434`.
//!
//! Between them sits a hole big enough to walk through. `orrery_ext_graders::graders(..)`
//! names no vendor, and lives in the one crate allowed to name extensions — so
//! neither guard sees it, and graders sat wired-by-hand through four plans
//! without anybody noticing. The author of this file then added
//! `runtime_def()` with three hardcoded arms **on the same day** he wrote the
//! rule, and nothing failed.
//!
//! So: the composition root gets **one** function that names extension crates.
//! Everything else resolves through a registry, the way a third party's
//! extension has to.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task H1.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The functions allowed to name a crate from outside `core/crates`.
///
/// Each only ever hands a bundle to a registry and learns nothing about it.
/// `register_clients` is `register_native`'s twin: a renderer became a
/// contribution in plan 19 task C, so the facade wires those the same way.
/// That is the shape every use in [`ENCODED`] is supposed to become.
const COMPOSITION_ROOTS: &[&str] = &["register_native", "register_clients"];

/// Items allowed to name an extension crate because a decision keeps that crate
/// linked, not because nobody routed it through the seam yet.
///
/// `session_store`: the local session store and its Cloud outbox stay linked
/// in-process for now (harness decision 0066 §10), re-exported under a
/// neutral name for `orrery-cli`. `stores` and `linked_manifests` are the same
/// store opened and listed with no `NativeRegistry` behind it (plan 39 P9: the
/// registry is a test seam only).
const LINKED: &[&str] = &["session_store", "stores", "linked_manifests"];

/// A function that names an extension crate, and why it is not yet through the
/// seam. Each entry named the plan task that removed it.
///
/// **Empty, as of plan 19 task B.** The seven that were here — one provider
/// builder per vendor, one login per vendor, the session store, the graders and
/// a `runtime_def` with three hardcoded arms — all resolve through
/// `NativeRegistry` now, by the id the contributing crate declared. The struct
/// stays because the list only shrinks *from* something: an entry added here
/// has to be argued for in a sentence, and the count below refuses one anyway.
struct Encoded {
    /// The function, as `fn NAME(` is spelled in the source.
    function: &'static str,
    /// Why it is still here.
    reason: &'static str,
}

const ENCODED: &[Encoded] = &[];

/// `fixture.rs` is not on the list on purpose.
///
/// The fixture provider replays a committed `.jsonl` and opens no socket. It is
/// how every test in this tree runs without a key, so the suite must not depend
/// on the extension host being up to reach it. `ProviderChoice::Fixture` is
/// kept for the same reason and says so.
const EXEMPT_FILES: &[&str] = &["fixture.rs"];

#[test]
fn only_the_composition_root_names_an_extension_crate() {
    let mut unexpected = Vec::new();
    for (function, crates) in uses_by_function() {
        if COMPOSITION_ROOTS.contains(&function.as_str()) || LINKED.contains(&function.as_str()) {
            continue;
        }
        if ENCODED.iter().any(|e| e.function == function) {
            continue;
        }
        for (krate, at) in crates {
            unexpected.push(format!("  {at}  fn {function}()  ->  {krate}"));
        }
    }
    assert!(
        unexpected.is_empty(),
        "the facade may WIRE an extension and may not ENCODE one. These name an \
         outside crate anywhere but {COMPOSITION_ROOTS:?}:\n{}\n\nHand the bundle to \
         the registry and resolve it by id, the way a third party's extension \
         has to. If it genuinely cannot be, add it to ENCODED with the task that \
         removes it.",
        unexpected.join("\n")
    );
}

/// The list may not grow by accident, and an entry that is no longer true must
/// go — the same rule `no_vendor_names` learned the hard way when seven of its
/// exceptions went stale inside one wave.
#[test]
fn the_encoded_list_only_shrinks() {
    const AT_TASK_B: usize = 0;
    assert!(
        ENCODED.len() == AT_TASK_B,
        "the list grew from {AT_TASK_B} to {}. Every entry is the facade knowing \
         what an extension IS; plan 19 emptied it and it stays empty.",
        ENCODED.len()
    );

    let live = uses_by_function();
    let stale: Vec<&str> = ENCODED
        .iter()
        .filter(|e| !live.contains_key(e.function))
        .map(|e| e.function)
        .collect();
    assert!(
        stale.is_empty(),
        "these no longer name an extension crate - delete their entries: {stale:?}"
    );

    for entry in ENCODED {
        assert!(
            entry.reason.len() > 30,
            "`{}` is excused by \"{}\", which does not say why",
            entry.function,
            entry.reason
        );
    }
}

// ── plumbing ────────────────────────────────────────────────────────────────

/// Every `orrery_ext_*` (and example-bundle) path in this crate's `src/`,
/// grouped by the function it appears in.
fn uses_by_function() -> BTreeMap<String, Vec<(String, String)>> {
    let core = core_crates();
    let mut out: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();

    for file in rust_files(&src_dir()) {
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        if EXEMPT_FILES.contains(&name.as_str()) {
            continue;
        }
        let source = std::fs::read_to_string(&file).expect("the source reads");
        let lines: Vec<&str> = source.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with('*') {
                continue;
            }
            for krate in outside_crates(line, &core) {
                out.entry(enclosing_fn(&lines, i))
                    .or_default()
                    .push((krate, format!("{name}:{}", i + 1)));
            }
        }
    }
    out
}

/// Every crate under `harness/core/crates`, as a Rust identifier.
///
/// Derived from the layout rather than listed, because a prefix rule guessed
/// wrong twice: `orrery-ext-api` is core despite the name (it is the door, not
/// a thing that goes through it), and so is `orrery-client-host`.
fn core_crates() -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("core/crates");
    for entry in std::fs::read_dir(root).expect("core/crates reads") {
        let manifest = entry.expect("an entry").path().join("Cargo.toml");
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("name = ") {
                names.insert(name.trim().trim_matches('"').replace('-', "_"));
                break;
            }
        }
    }
    assert!(names.len() > 20, "only {} core crates found", names.len());
    names
}

/// The identifiers on this line naming a crate from OUTSIDE `core/crates`.
fn outside_crates(line: &str, core: &BTreeSet<String>) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in line.match_indices("::") {
        let head = &line[..at];
        let start = head
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |i| i + 1);
        let ident = &head[start..];
        let looks_like_a_crate = ident.starts_with("orrery_")
            || matches!(
                ident,
                "workspace_census" | "patch_review" | "release_train" | "native_hello"
            );
        if looks_like_a_crate && !core.contains(ident) {
            found.push(ident.to_owned());
        }
    }
    found
}

/// The `fn` (or inline `mod`) this line sits inside, searching upwards.
fn enclosing_fn(lines: &[&str], at: usize) -> String {
    for line in lines[..=at].iter().rev() {
        let mut rest = line.trim_start();
        for prefix in ["pub(crate) ", "pub ", "async ", "const ", "unsafe "] {
            rest = rest.strip_prefix(prefix).unwrap_or(rest).trim_start();
        }
        // A `pub use` in an inline module belongs to the module, not to the
        // `fn` above it.
        let Some(after) = rest
            .strip_prefix("fn ")
            .or_else(|| rest.strip_prefix("mod "))
        else {
            continue;
        };
        let name: String = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            return name;
        }
    }
    "<top level>".to_owned()
}

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            out.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    out.sort();
    out
}
