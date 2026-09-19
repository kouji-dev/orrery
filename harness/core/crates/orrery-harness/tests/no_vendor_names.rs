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
        file: "harness/core/crates/orrery-harness/src/build.rs",
        vendor: "anthropic",
        reason: "ProviderChoice::Anthropic - plan 19 Task B1 replaces it with Named { id }",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/build.rs",
        vendor: "openai",
        reason: "ProviderChoice::OpenAiCompat - plan 19 Task B1",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/build.rs",
        vendor: "sqlite",
        reason: "StoreChoice::Sqlite - plan 19 Task B1",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/build.rs",
        vendor: "ollama",
        reason: "doc prose on OpenAiCompat's base_url - goes with Task B1",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/build.rs",
        vendor: "vllm",
        reason: "doc prose on OpenAiCompat's base_url - goes with Task B1",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "anthropic",
        reason: "anthropic_provider/anthropic_auth - plan 19 Task B3 moves them into the crate",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "openai",
        reason: "openai_compat_provider - plan 19 Task B3",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "gemini",
        reason: "GEMINI_GRANT/GEMINI_BASE_URL and gemini_auth - plan 19 Task B3 deletes all three",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "googleapis.com",
        reason: "GEMINI_BASE_URL's value - plan 19 Task B3",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/features.rs",
        vendor: "sqlite",
        reason: "the default session store is built here - plan 19 Task B1",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/config.rs",
        vendor: "anthropic",
        reason: "the [provider] table's vendor match - plan 19 Task B4 replaces it with a lookup",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/config.rs",
        vendor: "openai",
        reason: "the [provider] table's vendor match - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/config.rs",
        vendor: "gemini",
        reason: "the [provider] table's vendor match - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/config.rs",
        vendor: "ollama",
        reason: "a hardcoded localhost default - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/config.rs",
        vendor: "vllm",
        reason: "a hardcoded localhost default - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/config.rs",
        vendor: "localhost:11434",
        reason: "ollama's port, hardcoded in core - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/config.rs",
        vendor: "localhost:8000",
        reason: "vllm's port, hardcoded in core - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/config.rs",
        vendor: "sqlite",
        reason: "the [session] table names the default backend - plan 19 Task B1",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/config.rs",
        vendor: "claude",
        reason: "the default model `claude-sonnet-4-5` - plan 19 Task B4 moves it to the provider",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/mod.rs",
        vendor: "anthropic",
        reason: "FORMS help text and the --provider table - plan 19 Task B4 deletes this copy",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/mod.rs",
        vendor: "openai",
        reason: "FORMS help text and the --provider table - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/mod.rs",
        vendor: "gemini",
        reason: "the --provider table - plan 19 Task B4. NB: FORMS never learned `gemini`, so the help already lies",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/mod.rs",
        vendor: "ollama",
        reason: "FORMS help text and the --provider table - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/mod.rs",
        vendor: "vllm",
        reason: "FORMS help text and the --provider table - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/mod.rs",
        vendor: "claude",
        reason: "the default model `claude-sonnet-4-5` - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/mod.rs",
        vendor: "localhost:11434",
        reason: "ollama's port, second copy - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/mod.rs",
        vendor: "localhost:8000",
        reason: "vllm's port, second copy - plan 19 Task B4",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/auth.rs",
        vendor: "anthropic",
        reason: "DEFAULT_GRANT and SIGNS_IN - plan 19 Task B5 resolves them through the registry",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/auth.rs",
        vendor: "gemini",
        reason: "SIGNS_IN and the grant-name dispatch - plan 19 Task B5",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/auth.rs",
        vendor: "openai",
        reason: "the feature named in the build hint - plan 19 Task B5",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/args.rs",
        vendor: "claude",
        reason: "ImportFrom is a closed enum of known harnesses - plan 19 Task G-import",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/import.rs",
        vendor: "claude",
        reason: "literal dotfile paths and a match over ImportFrom - plan 19 Task G-import",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/import.rs",
        vendor: "claude",
        reason: "claude_code()/codex() readers - plan 19 Task G-import moves them behind ImporterDef",
    },
    Allowed {
        file: "harness/core/crates/orrery-eval/src/adapter.rs",
        vendor: "claude",
        reason: "known_adapter's hardcoded argv - plan 19 Task G-adapter",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/args.rs",
        vendor: "codex",
        reason: "ImportFrom is a closed enum of known harnesses - plan 19 Task G-import",
    },
    Allowed {
        file: "harness/core/crates/orrery-cli/src/cmd/import.rs",
        vendor: "codex",
        reason: "literal dotfile paths and a match over ImportFrom - plan 19 Task G-import",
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
        file: "harness/core/crates/orrery-cli/src/cmd/init.rs",
        vendor: "claude",
        reason: "PERMANENT. The scaffold template's sample `model =` line. Example prose a person edits, not a lookup core performs: a starter config with no model in it teaches nothing.",
    },
    Allowed {
        file: "harness/core/crates/orrery-config/src/validate.rs",
        vendor: "claude",
        reason: "PERMANENT. A model id inside a test fixture's TOML string. The validator never reads it as a name; it is there to be parsed.",
    },
    Allowed {
        file: "harness/core/crates/orrery-harness/src/creds.rs",
        vendor: "anthropic",
        reason: "PERMANENT. A grant NAME in tests. A grant name is data the caller chose, not a coupling: this file has no idea what Anthropic is.",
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
/// task removes which entry. When this reaches zero the rule needs no
/// exceptions and [`ALLOWED`] can go.
#[test]
fn the_allowlist_only_shrinks() {
    const AT_EF069B6: usize = 41;
    assert!(
        ALLOWED.len() <= AT_EF069B6,
        "the allowlist grew from {AT_EF069B6} to {}. Every entry is core knowing \
         something it should not; plan 19 exists to empty it, not to extend it.",
        ALLOWED.len()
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
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// Code only: a comment explaining *why* a vendor is not named here is not a
/// violation, and forbidding the word would make the rule undocumentable.
fn strip_comments(source: &str) -> String {
    source
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with("//") && !t.starts_with("#!")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
