//! Decision 0010, end to end through the binary: one `[extensions.<id>]`
//! table declares an extension; it registers state, actions and a command at
//! runtime; agents, the person and scripts reach them; a mistake says what to
//! fix.

mod common;

use common::{args, base, home_with, orrery_in, quiet};

const DECLARED: &str = "[extensions.theme]\ndefault = \"dark\"\n";

/// The file alone reproduces the setup: the table is all there is, and `ext
/// show` lists what the extension registered because of it.
#[test]
fn a_table_alone_declares_what_ext_show_lists() {
    let home = home_with(DECLARED);
    let dir = common::workspace();
    let out = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["ext", "show", "theme"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // Tools with their commands (decision 0020), and state; no actions.
    for want in [
        "TOOLS",
        "toggle  /theme toggle",
        "show  /theme",
        "set  ",
        "STATE",
        "current  public",
        "history  private",
    ] {
        assert!(text.contains(want), "missing `{want}`:\n{text}");
    }

    let bare = home_with("");
    let out = orrery_in(
        bare.path(),
        &args(&quiet(dir.path()), &["ext", "show", "theme"]),
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("registered nothing"), "{err}");
    assert!(
        err.contains("[extensions.theme]"),
        "says how to declare it: {err}"
    );
}

/// The old spelling still works this release, and says what to write instead.
#[test]
fn the_old_array_spelling_warns_with_the_table_to_write() {
    let home = home_with("extensions = [\"theme\"]\n");
    let dir = common::workspace();
    let out = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["ext", "show", "theme"]),
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("write [extensions.theme] instead"), "{err}");
}

/// A bad parameter fails at load, naming the extension and the key, rather
/// than half-working.
#[test]
fn a_bad_parameter_is_named() {
    let home = home_with("[extensions.theme]\ndefault = \"pink\"\n");
    let dir = common::workspace();
    let out = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["ext", "show", "theme"]),
    );
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(all.contains("[extensions.theme] default"), "{all}");
}

/// Non-interactive (decision 0020): a model calls the extension's tool
/// directly — no `call_action` — and its answer comes back as the result.
#[test]
fn an_agent_calls_an_extensions_tool_in_a_run() {
    let home = home_with(DECLARED);
    let dir = common::workspace();
    let calling = dir.path().join("call-action.jsonl");
    std::fs::write(
        &calling,
        concat!(
            "{\"t\":\"started\",\"id\":\"msg_action\"}\n",
            "{\"t\":\"tool-use-start\",\"call\":\"0192f3a0-0000-7000-8000-0000000000c1\",\"name\":\"theme.toggle\"}\n",
            "{\"t\":\"tool-use-delta\",\"call\":\"0192f3a0-0000-7000-8000-0000000000c1\",\"json_fragment\":\"{}\"}\n",
            "{\"t\":\"tool-use-end\",\"call\":\"0192f3a0-0000-7000-8000-0000000000c1\"}\n",
            "{\"t\":\"done\",\"stop\":\"tool-use\"}\n",
        ),
    )
    .unwrap();
    let calling = calling.display().to_string();
    let base = base(dir.path(), &[&calling, "text-turn.jsonl"]);
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "toggle the theme", "--json"]),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("theme is now light"),
        "the action ran and answered: {text}"
    );
}

/// A driver name nothing registered fails the build, naming what to fix.
#[test]
fn an_unknown_driver_is_refused_by_name() {
    let home = home_with("driver = \"plan-act-verify\"\n");
    let dir = common::workspace();
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let out = orrery_in(home.path(), &args(&base, &["run", "-p", "hi"]));
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("driver = \"plan-act-verify\""), "{err}");
}

/// `orrery` down a pipe with a home of its own and one line on stdin.
fn piped_in(home: &std::path::Path, args: &[String], line: &str) -> std::process::Output {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(line.as_bytes())
        .expect("writable");
    child.wait_with_output().expect("it finishes")
}

/// Decision 0015, non-interactive: `/theme` says the theme, `/theme toggle`
/// switches it — the theme extension's command, run by the host.
#[test]
fn slash_theme_says_the_theme_and_toggle_switches_it_down_a_pipe() {
    let home = home_with(DECLARED);
    let dir = common::workspace();
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let out = piped_in(home.path(), &base, "/theme\n");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("theme: dark"), "it says the theme: {text}");

    let out = piped_in(home.path(), &base, "/theme toggle\n");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("theme is now light"),
        "toggle switches it: {text}"
    );

    let out = piped_in(home.path(), &base, "/theme pink\n");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("/theme toggle"),
        "a wrong argument says what to type: {text}"
    );
    assert!(
        text.contains("takes nothing after its name"),
        "and why: {text}"
    );
}
