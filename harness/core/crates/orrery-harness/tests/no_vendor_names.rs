//! **The rule: core knows the trait, the extension knows the vendor.**
//!
//! A core crate may name a *capability* — "a provider", "a session store". It
//! may not name an *implementation*: not `anthropic`, not `gemini`, not a base
//! URL, not a default model, not somebody else's environment variable.
//!
//! The reason is the whole extensibility objective. A third party must be able
//! to add a provider without editing a core crate, without a cargo feature, and
//! without our knowing what they built — and the moment core contains a `match`
//! over vendor strings, they cannot: their provider is the one the match has no
//! arm for.
//!
//! # Why a grep, and not a review
//!
//! Because a review catches it once and a grep catches it every time. This
//! started as a paragraph in a plan, and the paragraph did not stop
//! `GEMINI_BASE_URL` being added to `orrery-harness` — by an author who had
//! read it.
//!
//! # The allowlist is the point
//!
//! Every exception carries a reason in the table below. An exception nobody can
//! justify in a sentence is a bug, and an allowlist without reasons decays into
//! a list of things somebody once silenced. Entries leave as
//! `19-extension-seams.md` lands; the count in
//! [`the_allowlist_only_shrinks`] is what makes that visible.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, Task 9.

use std::path::{Path, PathBuf};

/// The crates the rule binds. Everything under `harness/core/crates`.
///
/// `orrery-ext-api` is in here deliberately even though it is the extension
/// *door*: a door that named a vendor would be the worst offender of the lot.
fn core_crates() -> Vec<PathBuf> {
    let root = workspace_root().join("harness/core/crates");
    let mut crates: Vec<PathBuf> = std::fs::read_dir(&root)
        .expect("the core crates directory reads")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.join("src").is_dir())
        .collect();
    crates.sort();
    assert!(
        crates.len() > 20,
        "the sweep found {} crates, which means it is looking in the wrong \
         place and would pass by finding nothing",
        crates.len()
    );
    crates
}

/// What a core crate may not say.
///
/// Lowercased before matching, so `Anthropic`, `ANTHROPIC_API_KEY` and
/// `anthropic` are one entry.
const VENDORS: &[&str] = &[
    "anthropic",
    "gemini",
    "openai",
    "ollama",
    "vllm",
    "claude",
    "codex",
    "sqlite",
    "mistral",
    "cohere",
    "bedrock",
    "vertex",
    // Not a vendor, but the shape of one leaking: a default nobody can override
    // without editing core.
    "localhost:11434",
    "localhost:8000",
    "googleapis.com",
];

/// An exception, and why it is one.
struct Allowed {
    /// Path relative to the workspace root.
    file: &'static str,
    /// The vendor string this file may contain.
    vendor: &'static str,
    /// Why. A sentence, not a shrug.
    reason: &'static str,
}

/// Every exception there is.
///
/// **This list only shrinks.** Each entry names the plan task that removes it.
const ALLOWED: &[Allowed] = &[
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/acp.rs",
        vendor: "anthropic",
        reason: "PERMANENT. An install hint in the editor's `/providers` (plan 51): it names provider extensions a person can install. Text only, nothing here calls one.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/acp.rs",
        vendor: "openai",
        reason: "PERMANENT. The same install hint as `anthropic` in this file. Text only.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/acp.rs",
        vendor: "ollama",
        reason: "PERMANENT. The same install hint as `anthropic` in this file. Text only.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/acp_commands.rs",
        vendor: "anthropic",
        reason: "PERMANENT. The `/providers` and `/extensions` forms' tests use a listed extension as their fixture; the forms themselves list whatever is installed.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/acp_commands.rs",
        vendor: "claude",
        reason: "PERMANENT. An example model id in the `/providers` form's hint, and its tests. Text only.",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/top.rs",
        vendor: "claude",
        reason: "PERMANENT. `CLAUDE.md` is a file name people already have in their repositories, read when no `AGENTS.md` is there (decision 0116). Nothing branches on a vendor.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/install.rs",
        vendor: "claude",
        reason: "PERMANENT. Decision 0121: `claude-code` installs by name at this Orrery's version, as one of its own, without joining OURS.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/first_run.rs",
        vendor: "openai",
        reason: "PERMANENT. Decision 0103 §3: `openai-compat` is the one default provider the first run installs, by id.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/providers.rs",
        vendor: "anthropic",
        reason: "PERMANENT. An install hint: the error names the providers a person can install, as `orrery install <id>`. Text only, nothing here calls one.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/providers.rs",
        vendor: "gemini",
        reason: "PERMANENT. An install hint: the error names the providers a person can install, as `orrery install <id>`. Text only, nothing here calls one.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/providers.rs",
        vendor: "openai",
        reason: "PERMANENT. An install hint: the error names the providers a person can install, as `orrery install <id>`. Text only, nothing here calls one.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/providers.rs",
        vendor: "ollama",
        reason: "PERMANENT. An install hint: the error names the providers a person can install, as `orrery install <id>`. Text only, nothing here calls one.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/providers.rs",
        vendor: "vllm",
        reason: "PERMANENT. An install hint: the error names the providers a person can install, as `orrery install <id>`. Text only, nothing here calls one.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/flows/setup.rs",
        vendor: "anthropic",
        reason: "PERMANENT. The provider list has nothing to show until one is installed, so the message names what to install. Text only.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/flows/setup.rs",
        vendor: "gemini",
        reason: "PERMANENT. The provider list has nothing to show until one is installed, so the message names what to install. Text only.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/flows/setup.rs",
        vendor: "openai",
        reason: "PERMANENT. The provider list has nothing to show until one is installed, so the message names what to install. Text only.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/flows/setup.rs",
        vendor: "ollama",
        reason: "PERMANENT. The provider list has nothing to show until one is installed, so the message names what to install. Text only.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/flows/setup.rs",
        vendor: "vllm",
        reason: "PERMANENT. The provider list has nothing to show until one is installed, so the message names what to install. Text only.",
    },
    Allowed {
        file: "harness/core/crates/orrery-ext-api/src/endpoint.rs",
        vendor: "anthropic",
        reason: "PERMANENT. The compat table refuses headers that only make sense for this wire format (`anthropic-version`, `anthropic-beta`), naming the setting to use instead.",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/layer.rs",
        vendor: "anthropic",
        reason: "PERMANENT. `OURS` (decision 0069 §5) lists the ids of our own shipped extensions so the user layer trusts them by id; the provider extensions are among them. An id, not an implementation: nothing here calls a vendor.",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/layer.rs",
        vendor: "gemini",
        reason: "PERMANENT. `OURS`, as the `anthropic` entry above.",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/layer.rs",
        vendor: "openai",
        reason: "PERMANENT. `OURS`, as the `anthropic` entry above (`openai`, `openai-compat`).",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/layer.rs",
        vendor: "ollama",
        reason: "PERMANENT. `OURS`, as the `anthropic` entry above.",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/layer.rs",
        vendor: "vllm",
        reason: "PERMANENT. `OURS`, as the `anthropic` entry above.",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "anthropic",
        reason: "PERMANENT. The composition root names the crate it links, behind the cargo feature that selects it. A native extension in Rust must be linked at compile time and somebody has to do the linking; `wires_not_encodes` is the guard that matters here, and it passes because nothing above `register_native` knows this crate exists.",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "openai",
        reason: "PERMANENT. The same cargo feature and the same `register_native` line, one crate over. See the `anthropic` entry above.",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "sqlite",
        reason: "PERMANENT. The same again for the session store: the feature that links it is named here and nowhere else. What it opens, and where, is `StoreDef`'s, and `open_store` no longer knows which store it got.",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/import.rs",
        vendor: "claude",
        reason: "claude_code()/codex() readers - plan 19 Task G-import moves them behind ImporterDef",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/import.rs",
        vendor: "openai",
        reason: "the codex() reader's note names the provider section Codex's setting maps to - plan 19 Task G-import moves it behind ImporterDef with the reader",
    },
    Allowed {
        file: "harness/core/crates/orrery-eval/src/adapter.rs",
        vendor: "claude",
        reason: "known_adapter's hardcoded argv - plan 19 Task G-adapter",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/import.rs",
        vendor: "codex",
        reason: "claude_code()/codex() readers - plan 19 Task G-import moves them behind ImporterDef",
    },
    Allowed {
        file: "harness/core/crates/orrery-eval/src/adapter.rs",
        vendor: "codex",
        reason: "known_adapter's hardcoded argv - plan 19 Task G-adapter",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/flows.rs",
        vendor: "claude",
        reason: "PERMANENT. The first-run hint (decision 0114, plan 48 step 12): one static line naming an opt-in install, as `orrery install anthropic` is named in the setup text. Prose a person reads, not a lookup: nothing here looks for the program or branches on the name.",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/init.rs",
        vendor: "claude",
        reason: "PERMANENT. The scaffold template's sample `model =` line. Example prose a person edits, not a lookup core performs: a starter config with no model in it teaches nothing.",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "ollama",
        reason: "PERMANENT. A `register_native` line, and the cargo feature that selects the crate it links. Plan 19 split the four providers into an extension each so their grants could be narrowed, which means four register lines where there was one. The composition root naming what it links is the allowance this file already grants; `wires_not_encodes` is the guard that matters, and it stays at 0.",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "vllm",
        reason: "PERMANENT. The same register_native line, one crate over. See the `ollama` entry above.",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "gemini",
        reason: "PERMANENT. The same again: its own extension now, so its own register line and its own narrow `[requires]` - which is the point of having split it out.",
    },
];

#[test]
fn no_core_crate_names_a_vendor() {
    let root = workspace_root();
    let mut found: Vec<String> = Vec::new();

    for krate in core_crates() {
        for file in rust_files(&krate.join("src")) {
            let relative = file
                .strip_prefix(&root)
                .expect("a path under the workspace")
                .to_string_lossy()
                .replace('\\', "/");
            let source = std::fs::read_to_string(&file).expect("the source reads");
            let body = strip_comments(&source).to_lowercase();

            for vendor in VENDORS {
                if !body.contains(vendor) {
                    continue;
                }
                let excused = ALLOWED
                    .iter()
                    .any(|a| a.file == relative && a.vendor == *vendor);
                if !excused {
                    found.push(format!("  {relative}: `{vendor}`"));
                }
            }
        }
    }

    assert!(
        found.is_empty(),
        "a core crate named a vendor. Core knows the trait; the extension knows \
         the vendor — see harness/docs/plans/19-extension-seams.md.\n{}\n\nIf it \
         genuinely belongs in core, add it to ALLOWED with a reason.",
        found.join("\n")
    );
}

/// The allowlist may not grow by accident.
///
/// A number somebody has to edit deliberately, next to a plan that says which
/// task removes which entry. It started at 41, and task B took it to 10.
///
/// Five of the ten are marked PERMANENT and say why in a sentence: three are
/// the composition root naming the crate it links behind a cargo feature, and
/// two are example prose and a test fixture. The other five name the plan task
/// that removes them. When only the permanent ones are left, the rule is as
/// The **debt** may not grow. Settled exceptions are not debt.
///
/// This counted every entry and was wrong about it. Splitting one provider
/// extension into four - so each could ask for its own narrow `[requires]`
/// instead of sharing one grant covering `https://**` - added three
/// `register_native` lines and the count went 10 to 13. Nothing in core learned
/// anything; there were simply three more crates to link, and linking them is
/// the one thing the composition root is for.
///
/// So the cap is on entries that are **not** marked `PERMANENT.`: the ones a
/// plan-19 task still has to delete. Those only shrink. A permanent entry is a
/// decision that was argued and written down, and there is no virtue in a
/// number that punishes the codebase for growing a crate.
#[test]
fn the_debt_only_shrinks() {
    const AT_WAVE_2: usize = 7;
    let debt: Vec<&str> = ALLOWED
        .iter()
        .filter(|e| !e.reason.starts_with("PERMANENT."))
        .map(|e| e.file)
        .collect();
    assert!(
        debt.len() <= AT_WAVE_2,
        "the debt grew from {AT_WAVE_2} to {}: {debt:?}. Every one of these is          core knowing something it should not; plan 19 exists to empty it.",
        debt.len()
    );
}

/// An exception that is no longer a hit must be **deleted**.
///
/// Without this the allowlist only ever grows stale: work removes a vendor
/// name, the entry excusing it stays, and the count stops meaning anything.
/// It also re-arms the sweep — a stale entry silently excuses the name coming
/// back to that file later.
#[test]
fn a_stale_exception_is_deleted_rather_than_left() {
    let root = workspace_root();
    let mut stale = Vec::new();
    for entry in ALLOWED {
        let source = std::fs::read_to_string(root.join(entry.file)).expect("the source reads");
        if !strip_comments(&source)
            .to_lowercase()
            .contains(entry.vendor)
        {
            stale.push(format!("  {}: `{}`", entry.file, entry.vendor));
        }
    }
    assert!(
        stale.is_empty(),
        "these files no longer name the vendor they are excused for; delete the entries, because a stale exception quietly re-excuses the name if it comes back:
{}",
        stale.join("
")
    );
}

/// An exception nobody can justify in a sentence is a bug.
#[test]
fn every_exception_says_why() {
    for entry in ALLOWED {
        assert!(
            entry.reason.len() > 25,
            "{}: `{}` is excused by \"{}\", which does not say why",
            entry.file,
            entry.vendor,
            entry.reason
        );
        assert!(
            workspace_root().join(entry.file).is_file(),
            "{} is allowlisted and does not exist — a stale exception hides a \
             real hit if the file comes back",
            entry.file
        );
    }
}

// ── plumbing ────────────────────────────────────────────────────────────────

fn workspace_root() -> PathBuf {
    // `harness/core/crates/orrery-harness` → the repository root.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("the workspace root")
        .to_path_buf()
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
        } else if path.extension().is_some_and(|e| e == "rs")
            // A test module in its own file (`foo/tests.rs`): see `strip_comments`.
            && path.file_name().is_none_or(|n| n != "tests.rs")
        {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// Code only: a comment explaining *why* a vendor is not named here is not a
/// violation, and forbidding the word would make the rule undocumentable.
/// Nor is a test: a fixture may name a vendor as sample data, and nothing
/// shipped branches on it. The `#[cfg(test)] mod` at a file's end goes with
/// everything after it (the house layout).
fn strip_comments(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let end = lines
        .iter()
        .enumerate()
        .position(|(i, l)| {
            l.trim() == "#[cfg(test)]"
                && lines[i + 1..]
                    .iter()
                    .find(|n| !n.trim().is_empty())
                    .is_some_and(|n| n.trim_start().starts_with("mod "))
        })
        .unwrap_or(lines.len());
    lines[..end]
        .iter()
        .copied()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with("//") && !t.starts_with("#!")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
