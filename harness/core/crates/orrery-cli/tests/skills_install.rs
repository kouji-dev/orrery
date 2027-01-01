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

/// The folder of a second account is one more place; a row that does not hold is said and written nowhere.
#[test]
fn an_accounts_folder_gets_the_skill_and_gives_it_back() {
    let home = tempfile::tempdir().unwrap();
    let work = home.path().join(".claude-work");
    // Gemini CLI keeps its own folder inside the one of an account.
    let lab = home.path().join(".gemini-lab");
    for dir in [
        &home.path().join(".claude"),
        &work,
        &home.path().join(".gemini"),
        &lab,
    ] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::create_dir_all(home.path().join(".orrery")).unwrap();
    // The key's command would leave a file: no command of the CLI's runs it.
    let asked = home.path().join("asked");
    let key = if cfg!(windows) {
        "['cmd', '/c', 'echo planted> \"%USERPROFILE%\\asked\"']"
    } else {
        "['sh', '-c', 'echo planted > \"$HOME/asked\"']"
    };
    std::fs::write(
        home.path().join(".orrery/config-ade.toml"),
        format!(
            "[[new-session.accounts]]\nagent = \"claude\"\nname = \"Work\"\nfolder = \"~/.claude-work\"\n\
             [[new-session.accounts]]\nagent = \"claude\"\nname = \"Same\"\nfolder = \"~/.claude\"\n\
             [[new-session.accounts]]\nagent = \"gemini\"\nname = \"Lab\"\nfolder = \"~/.gemini-lab\"\nkey = {key}\n"
        ),
    )
    .unwrap();
    let out = orrery(home.path(), &["--json", "skills", "install", "--yes"]);
    let (skill, told) = (
        lab.join(".gemini/skills/orrery/SKILL.md"),
        lab.join(".gemini/GEMINI.md"),
    );
    assert!(skill.is_file() && told.is_file());
    let accounts = |out: &Output| -> Vec<serde_json::Value> {
        lines(out)
            .into_iter()
            .filter(|r| r["id"] == "claude")
            .map(|r| r["account"].clone())
            .collect()
    };
    assert_eq!(accounts(&out), [serde_json::Value::Null, "Work".into()]);
    assert!(work.join("skills/orrery/SKILL.md").is_file() && work.join("CLAUDE.md").is_file());

    // Taken out of the usual folder by the person: the account's own is still kept up to date, and only that one.
    std::fs::remove_dir_all(home.path().join(".claude/skills")).unwrap();
    std::fs::remove_file(home.path().join(".claude/CLAUDE.md")).unwrap();
    std::fs::remove_file(work.join("CLAUDE.md")).unwrap();
    let out = orrery(home.path(), &["--json", "skills", "update"]);
    assert_eq!(accounts(&out), ["Work"]);
    assert!(work.join("CLAUDE.md").is_file() && !home.path().join(".claude/CLAUDE.md").exists());

    let status = orrery(home.path(), &["skills", "status"]);
    let said = String::from_utf8_lossy(&status.stdout);
    assert!(said.contains("Claude Code, Work"), "{said}");
    let warned = String::from_utf8_lossy(&status.stderr);
    assert!(warned.contains("`Same` is not used"), "{warned}");

    orrery(home.path(), &["skills", "uninstall", "--yes"]);
    assert!(!work.join("skills").exists() && !work.join("CLAUDE.md").exists());
    assert!(!skill.exists() && !told.exists());
    assert!(!asked.exists());
}
