//! `--continue` and `--resume` through the binary (decision 0011, plan 27
//! step 6): the second run lands in the first run's session, and a prefix
//! that names nothing says what to do.

mod common;

use common::{args, base, orrery};

fn sessions(dir: &std::path::Path) -> String {
    let out = orrery(&args(&base(dir, &[]), &["session", "list", "--json"]));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn continue_runs_in_the_latest_session() {
    let dir = common::workspace();
    let run = base(dir.path(), &["text-turn.jsonl"]);
    let first = orrery(&args(&run, &["run", "-p", "first"]));
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let listed = sessions(dir.path());
    let one: Vec<serde_json::Value> = listed
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    assert_eq!(one.len(), 1, "{listed}");

    let second = orrery(&args(&run, &["--continue", "run", "-p", "second"]));
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let listed = sessions(dir.path());
    let still: Vec<serde_json::Value> = listed
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    assert_eq!(still.len(), 1, "the second run continued the first session: {listed}");

    let bad = orrery(&args(&run, &["--resume", "zzzz", "run", "-p", "third"]));
    assert!(!bad.status.success());
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(err.contains("no session starts with `zzzz`"), "{err}");
    assert!(err.contains("orrery session list"), "says where to look: {err}");
}
