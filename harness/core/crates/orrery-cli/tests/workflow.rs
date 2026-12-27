//! `orrery workflow` — plan 11, reachable from the product.
//!
//! Round 5 left `orrery-router` and `orrery-orchestrator` out of
//! `cargo tree -p orrery-cli` entirely. Every criterion in
//! `11-router-roles-orchestrator.md` was true as a **library** test and
//! unreachable as a product: the five roles loaded, appeared in the ledger and
//! bound, and nothing in the binary could route to one or run a step.
//!
//! The headline criterion is the one this file drives from the binary: **a
//! verify loop terminates on its own cap**, on a counter the orchestrator owns
//! rather than on a prompt's good behaviour.
//!
//! No network, no key: every model call is the committed fixture stream.

mod common;

use common::{args, base, jsonl, orrery, workspace};

/// A verify loop whose predicate never holds. `max_iterations` is the only
/// thing that can stop it, which is the point.
const NEVER_PASSES: &str = r#"
name = "verify"
budget = { max_turns = 100, max_tokens = 10000000, wall_clock_ms = 600000 }

[[step]]
name = "verify"
kind = "loop"
max_iterations = 3
until = { cmp = { lhs = { ref = "fix" }, op = "eq", rhs = "it will never say this" } }

[[step.body]]
name = "fix"
kind = "agent"
subagent = "executor"
input = "make the tests pass"
"#;

fn write(dir: &std::path::Path, name: &str, text: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, text).expect("the workflow file is written");
    path.display().to_string()
}

/// **The phase-6 criterion, from the binary.** A loop whose gate never passes
/// stops at `max_iterations`, says so, and exits 0 — a capped loop is an
/// ordinary outcome, not a failure and not a hang.
#[test]
fn a_verify_loop_terminates_on_its_own_cap() {
    let dir = workspace();
    let file = write(dir.path(), "verify.toml", NEVER_PASSES);

    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["--json", "workflow", "run", &file],
    ));
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let report = jsonl(&out.stdout)
        .pop()
        .expect("the run reports itself on stdout");
    assert_eq!(report["outcome"], "completed", "{report}");
    let cap = report["caps"]
        .as_array()
        .expect("caps is a list")
        .first()
        .expect("the loop that ended on its cap is named");
    assert_eq!(cap["step"], "verify");
    assert_eq!(cap["iterations"], 3, "exactly max_iterations, no more");
}

/// An invalid workflow fails at **load**, before a single model call is paid
/// for — and `check` is the verb that asks without running anything.
#[test]
fn an_invalid_workflow_fails_at_load() {
    let dir = workspace();
    // `later` runs after `early`, so `early` cannot refer to it.
    let file = write(
        dir.path(),
        "bad.toml",
        r#"
name = "bad"

[[step]]
name = "early"
kind = "agent"
subagent = "executor"
input = { ref = "later" }

[[step]]
name = "later"
kind = "agent"
subagent = "executor"
input = "anything"
"#,
    );

    let out = orrery(&args(
        &["--workspace".to_owned(), dir.path().display().to_string()],
        &["workflow", "check", &file],
    ));
    assert_eq!(out.status.code(), Some(2), "the person wrote it");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("later"), "{stderr}");
    assert!(
        out.stdout.is_empty(),
        "stdout is data, and a workflow that will not load has none"
    );
}

/// `check` needs no model at all. Asking whether a file is well-formed must
/// work in a checkout with no provider in sight, for the same reason
/// `config explain` does.
#[test]
fn check_needs_no_provider() {
    let dir = workspace();
    let file = write(dir.path(), "verify.toml", NEVER_PASSES);
    let out = orrery(&args(
        &["--workspace".to_owned(), dir.path().display().to_string()],
        &["workflow", "check", &file],
    ));
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("verify"), "it names the workflow: {stdout}");
}

/// A `tool` step makes **no model call**, which is where the cost comes out.
///
/// A provider is still named — building a session builds a kernel, and a kernel
/// has a provider whether or not anything asks it anything — and the assertion
/// is that it was never *used*: zero tokens, and the file's real contents in
/// the step's value.
#[test]
fn a_tool_only_workflow_needs_no_model() {
    let dir = workspace();
    let file = write(
        dir.path(),
        "read.toml",
        &format!(
            r#"
name = "read-it"

[[step]]
name = "contents"
kind = "tool"
ref = "builtin.read"
input = {{ path = {target:?} }}
"#,
            target = common::TARGET
        ),
    );

    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["--json", "workflow", "run", &file],
    ));
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report = jsonl(&out.stdout).pop().expect("a report");
    assert_eq!(report["outcome"], "completed", "{report}");
    assert_eq!(
        report["usage"]["input_tokens"], 0,
        "no model was called: {report}"
    );
    assert!(
        report["steps"]["contents"]
            .to_string()
            .contains("the-file-the-tool-really-read"),
        "the tool really ran: {report}"
    );
}

/// A `[[route]]` rule in the workspace's own `orrery.toml` reaches the run.
///
/// This is the router in the product rather than in its own test suite: the
/// rule denies the sub-agent rung, so the step fails with the router's words
/// and nothing is paid for. Only once the workspace is trusted: before, its
/// rules are not read.
#[test]
fn a_declared_route_rule_reaches_the_run() {
    let dir = workspace();
    std::fs::write(
        dir.path().join("orrery.toml"),
        "[permissions]\n\
         allow = [\"tool(*)\", \"read(./**)\", \"write(./**)\", \"spawn(*)\"]\n\
         \n\
         [[route]]\n\
         name = \"no-children\"\n\
         deny = \"sub-agent\"\n\
         reason = \"this workspace runs one agent\"\n",
    )
    .expect("the workspace config is written");
    let file = write(dir.path(), "verify.toml", NEVER_PASSES);

    let run = || {
        let out = orrery(&args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["--json", "workflow", "run", &file],
        ));
        jsonl(&out.stdout).pop().expect("a report")
    };
    let routed = |report: &serde_json::Value| {
        report["message"]
            .as_str()
            .unwrap_or_default()
            .contains("this workspace runs one agent")
    };
    let report = run();
    assert!(!routed(&report), "not trusted yet: {report}");

    let here = dir.path().display().to_string();
    let trusted = orrery(&["--workspace", &here, "trust", "grant"].map(str::to_owned));
    assert!(trusted.status.success(), "{trusted:?}");
    let report = run();
    assert_eq!(report["outcome"], "failed", "{report}");
    assert!(
        routed(&report),
        "the router's own words reach the person: {report}"
    );
}

/// **A sub-agent's work is turn rows on its own branch**, and the parent wrote
/// the join.
///
/// Plan 11's fourth invariant, from the binary: three iterations of the verify
/// loop leave three child branches beside the root, and `session show` prints
/// the parent's `BranchResult` row for each. A sub-agent collapsed into one
/// opaque tool result would show one branch and no joins.
#[test]
fn a_sub_agent_leaves_its_own_branch_behind() {
    let dir = workspace();
    let file = write(dir.path(), "verify.toml", NEVER_PASSES);
    let base = base(dir.path(), &["text-turn.jsonl"]);

    let out = orrery(&args(&base, &["workflow", "run", &file]));
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // `--json`, because this wants the id rather than the listing. The human
    // form grew a `SESSION TURNS PROFILE WORKSPACE` header when the tables
    // landed, and `first token of the first line` read `SESSION` as an id -
    // which is what a header does to anything parsing the prose form. The
    // machine form is the one with a contract.
    let listed = orrery(&args(&base, &["--json", "session", "list"]));
    let listed = String::from_utf8_lossy(&listed.stdout);
    let session = listed
        .lines()
        .filter(|l| !l.trim().is_empty())
        .find_map(|l| {
            serde_json::from_str::<serde_json::Value>(l)
                .ok()?
                .get("session")?
                .as_str()
                .map(str::to_owned)
        })
        .expect("the run opened a session");
    let session = session.as_str();

    let shown = orrery(&args(&base, &["session", "show", session]));
    let shown = String::from_utf8_lossy(&shown.stdout);
    assert!(
        shown.contains("branches  4"),
        "the root and one branch per iteration: {shown}"
    );
    assert_eq!(
        shown.matches("completed]").count(),
        3,
        "one join row per child, written by the parent: {shown}"
    );
}

/// Plan 27 go/no-go: with the workflow machine an extension, a loop whose gate
/// never passes still stops at the budget, even with `max_iterations` set far
/// past it — the counter is not the only thing that ends it.
#[test]
fn a_loop_with_a_huge_cap_still_stops_at_the_budget() {
    let dir = workspace();
    let text = NEVER_PASSES
        .replace("max_iterations = 3", "max_iterations = 1000")
        .replace("max_turns = 100", "max_turns = 2");
    let file = write(dir.path(), "verify.toml", &text);
    let started = std::time::Instant::now();
    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["--json", "workflow", "run", &file],
    ));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "it did not run 1000 times"
    );
    assert_eq!(
        out.status.code(),
        Some(3),
        "the budget ends it: exit 3. stdout: {} stderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
