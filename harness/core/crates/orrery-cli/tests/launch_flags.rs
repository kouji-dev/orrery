//! `--reasoning <level>` and `-i <prompt>`: the flags a launcher (the desktop app)
//! starts `orrery` with. That `--reasoning` lands on the provider's settings is
//! a unit test in `cmd/mod.rs`; that `-i` sends its prompt in a real terminal
//! is `conpty/initial_prompt.py`. Fixture provider only.

mod common;

use common::{FINAL_TEXT, args, base, orrery, orrery_with_stdin};

/// A level that is not one fails as a usage error, naming the four.
#[test]
fn a_wrong_reasoning_level_names_the_levels() {
    let dir = common::workspace();
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let out = orrery(&args(&base, &["--reasoning", "extreme", "run", "-p", "hi"]));
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    for level in ["off", "low", "medium", "high"] {
        assert!(stderr.contains(level), "`{level}` is named: {stderr}");
    }
}

/// `run -p` takes it too, after the subcommand, and a fixture turn still runs.
#[test]
fn run_takes_a_reasoning_level() {
    let dir = common::workspace();
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let out = orrery(&args(&base, &["run", "-p", "hi", "--reasoning", "high"]));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stderr: {stderr}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), FINAL_TEXT);
}

/// `-i` opens the session, so a subcommand beside it is refused with the fix.
#[test]
fn an_initial_prompt_takes_no_command() {
    let dir = common::workspace();
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let out = orrery(&args(&base, &["-i", "hi", "run", "-p", "hi"]));
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("run -p"), "it names the fix: {stderr}");
}

/// Down a pipe there is no session to open: refused, never a hang or a run
/// that EOF cuts off.
#[test]
fn an_initial_prompt_without_a_terminal_refuses() {
    let dir = common::workspace();
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let out = orrery_with_stdin(&args(&base, &["-i", "hi"]), "");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("run -p"), "it names the fix: {stderr}");
    assert!(out.stdout.is_empty(), "nothing ran");
}

/// A one-word prompt is never read as a subcommand, and a typo is still a
/// usage error: `-i` is a flag, not a positional.
#[test]
fn a_prompt_that_is_a_command_name_is_still_a_prompt() {
    let dir = common::workspace();
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let out = orrery_with_stdin(&args(&base, &["-i", "install"]), "");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("-i") && !stderr.contains("SOURCE"),
        "`install` was the prompt, not the command: {stderr}"
    );
}
