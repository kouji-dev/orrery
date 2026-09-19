//! `--provider` reaches every provider the config route reaches.
//!
//! Round 5 left `--provider` parsing exactly one prefix, `fixture:`, while
//! `orrery_harness::config::provider_choice` could name Anthropic and any
//! OpenAI-compatible endpoint from a `[provider]` table. Two routes to the same
//! enum, one of them three variants short, is how a flag comes to lie about
//! what the build can do.
//!
//! **Nothing here reaches the network.** Both real providers are behind cargo
//! features that are off by default, so what these tests assert is that the
//! flag and the table agree about what this build has — and that what they
//! print is generated from the registry rather than from a constant somebody
//! maintains.

mod common;

use common::{FINAL_TAIL, args, base, home_with, orrery, orrery_in, quiet, stream, workspace};

/// The flag and the `[provider]` table reach **the same** set, and it is the
/// set this build registered.
///
/// # What changed, and why the old assertion had to go
///
/// This used to walk five hardcoded spellings and assert each was "selected and
/// then found absent", because `ProviderChoice` carried a variant per vendor in
/// every build and the error could name the cargo feature. That variant list
/// was the defect: a third party could not add one, so their provider was
/// always the one the match had no arm for.
///
/// There is no list to be absent from now. A default build registers the
/// fixture and nothing else, and both routes say so in the same words — which
/// is the property that actually matters and that the five hardcoded strings
/// were standing in for.
#[test]
fn the_flag_and_the_table_reach_the_same_set() {
    let dir = workspace();

    // The flag, with an id nothing registered.
    let flag = orrery(&args(
        &["--workspace".to_owned(), dir.path().display().to_string()],
        &["--provider", "vendorco:big", "run", "-p", "hello"],
    ));
    assert_eq!(flag.status.code(), Some(2), "the person typed it");
    let flagged = String::from_utf8_lossy(&flag.stderr).into_owned();

    // The table, with the same id, through the user layer so no trust decision
    // is involved.
    let home = home_with("[provider]\nkind = \"vendorco\"\nmodel = \"big\"\n");
    let table = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["run", "-p", "hello"]),
    );
    let tabled = String::from_utf8_lossy(&table.stderr).into_owned();

    for said in [&flagged, &tabled] {
        assert!(
            said.contains("vendorco"),
            "the refusal names what was asked for: {said}"
        );
        assert!(
            said.contains("fixture"),
            "and lists what this build does have: {said}"
        );
    }
}

/// A word nothing answers to is a usage error listing **what is registered**.
///
/// The help is generated from the provider defs this build holds, so it cannot
/// drift from the binary the way the hand-kept table did — that one never
/// learned `gemini`, and told people about a provider it could not select and
/// not about one it could.
#[test]
fn an_unknown_kind_lists_what_is_registered() {
    let dir = workspace();
    let out = orrery(&args(
        &["--workspace".to_owned(), dir.path().display().to_string()],
        &["--provider", "wishful:gpt-9", "run", "-p", "hello"],
    ));
    assert_eq!(out.status.code(), Some(2), "the person typed it");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("fixture:<path-to.jsonl>"),
        "the form comes from the provider, not from a constant: {stderr}"
    );
    // And the providers a default build leaves out are absent rather than
    // advertised, because advertising what the build cannot do is the lie this
    // replaced. Turn the feature on and the same listing grows the four ids
    // that crate contributes, `gemini` among them - which the hand-kept table
    // never learned.
    #[cfg(not(feature = "openai-compat"))]
    assert!(
        !stderr.contains("openai-compat:"),
        "a build without it must not offer it: {stderr}"
    );
    #[cfg(feature = "openai-compat")]
    for id in ["openai-compat:", "ollama:", "vllm:", "gemini:"] {
        assert!(stderr.contains(id), "`{id}` missing from: {stderr}");
    }
}

/// `fixture:` still takes one stream per pass, in order.
#[test]
fn fixture_passes_still_accumulate() {
    let dir = workspace();
    let out = orrery(&args(
        &base(dir.path(), &["tool-call.jsonl", "text-turn.jsonl"]),
        &["run", "-p", "what is in Cargo.toml?"],
    ));
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains(FINAL_TAIL));
}

/// Two kinds in one invocation is a usage error rather than a silent winner.
#[test]
fn two_kinds_at_once_is_refused() {
    let dir = workspace();
    let out = orrery(&args(
        &["--workspace".to_owned(), dir.path().display().to_string()],
        &[
            "--provider",
            &format!("fixture:{}", stream("text-turn.jsonl").display()),
            "--provider",
            "vendorco:big",
            "run",
            "-p",
            "hello",
        ],
    ));
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("one kind"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// With no flag at all, a `[provider]` table starts the session.
///
/// This is the half of the gap that was not about parsing: `Session::build`
/// refused outright unless `--provider fixture:` had been passed, so the
/// config route could name a provider the CLI would never build. The table
/// lives in the **user** layer, which needs no trust decision.
#[test]
fn a_configured_provider_starts_without_the_flag() {
    let dir = workspace();
    let home = home_with(&format!(
        "[provider]\nkind = \"fixture\"\npasses = [{path:?}]\n",
        path = stream("text-turn.jsonl").display().to_string()
    ));
    let out = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["run", "-p", "what is here?"]),
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains(FINAL_TAIL),
        "the configured fixture ran the turn: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// With neither a flag nor a table, the message says both ways in.
#[test]
fn with_nothing_named_the_refusal_names_both_routes() {
    let dir = workspace();
    let home = home_with("");
    let out = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["run", "-p", "hello"]),
    );
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--provider"), "{stderr}");
    assert!(stderr.contains("[provider]"), "{stderr}");
}
