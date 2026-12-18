//! `orrery skills install | status | uninstall` (decision 0189), against a temporary home:
//! `HOME`, `USERPROFILE` and `ORRERY_HOME` all point inside it, so no real agent folder is touched.

use std::path::Path;
use std::process::{Command, Output, Stdio};

/// Run the binary with stdin closed (no terminal) in `home`.
fn orrery(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ORRERY_HOME", home.join(".orrery"))
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

fn lines(out: &Output) -> Vec<serde_json::Value> {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON: {e}: {l}")))
        .collect()
}

/// No terminal and neither `--yes` nor `--agent`: refused at once with the fix, never waiting.
#[test]
fn install_without_a_terminal_refuses_with_the_fix() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".claude")).unwrap();
    let out = orrery(home.path(), &["skills", "install"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("orrery skills install --yes"), "{err}");
    assert!(
        !home.path().join(".claude/CLAUDE.md").exists(),
        "nothing written"
    );
}

/// `--yes --json`: every agent found, one JSON line each, the key written; again: nothing changes;
/// `uninstall --yes` takes it all back.
#[test]
fn install_yes_json_installs_every_agent_found_and_uninstall_takes_it_back() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".claude")).unwrap();
    std::fs::create_dir_all(home.path().join(".gemini")).unwrap();
    std::fs::write(home.path().join(".gemini/GEMINI.md"), "mine\n").unwrap();

    let out = orrery(home.path(), &["--json", "skills", "install", "--yes"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows = lines(&out);
    let ids: Vec<_> = rows.iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["claude", "gemini"], "only the agents found");
    assert!(home.path().join(".claude/skills/orrery/SKILL.md").is_file());
    let config = std::fs::read_to_string(home.path().join(".orrery/config.toml")).unwrap();
    assert!(config.contains("install = \"all\""), "{config}");

    let again = orrery(home.path(), &["--json", "skills", "install", "--yes"]);
    assert!(
        lines(&again)
            .iter()
            .all(|r| r["changed"].as_array().unwrap().is_empty())
    );

    let status = orrery(home.path(), &["--json", "skills", "status"]);
    let claude = lines(&status)
        .into_iter()
        .find(|r| r["id"] == "claude")
        .unwrap();
    assert_eq!(claude["state"], "installed");
    assert_eq!(claude["found"], true);

    let gone = orrery(home.path(), &["--json", "skills", "uninstall", "--yes"]);
    assert!(
        gone.status.success(),
        "{}",
        String::from_utf8_lossy(&gone.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(home.path().join(".gemini/GEMINI.md")).unwrap(),
        "mine\n"
    );
    assert!(!home.path().join(".claude/skills").exists());
    assert!(!home.path().join(".claude/CLAUDE.md").exists());
    let config = std::fs::read_to_string(home.path().join(".orrery/config.toml")).unwrap();
    assert!(config.contains("install = \"off\""), "{config}");
}
