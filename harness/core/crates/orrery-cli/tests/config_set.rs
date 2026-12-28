//! `orrery config set | unset` and `orrery providers add --api-key-stdin`
//! (decision 0003: a flow writes config keys, and writing them by hand does
//! the same). Sandboxed home; fixture provider; no key is real.

mod common;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use common::{FINAL_TEXT, args, base, event_types, home_with, orrery_in, quiet, workspace};

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn user_config(home: &Path) -> String {
    std::fs::read_to_string(home.join(".orrery/config.toml")).unwrap_or_default()
}

fn with_stdin(home: &Path, argv: &[String], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(argv)
        .env("COLUMNS", "100")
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
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn set_writes_the_key_keeps_the_rest_and_explain_shows_it() {
    let home = home_with("# mine\n[budget]\nmaxTurns = 5 # cap\n");
    let ws = workspace();
    let q = quiet(ws.path());

    let out = orrery_in(
        home.path(),
        &args(&q, &["config", "set", "budget.maxTurns", "9"]),
    );
    assert!(out.status.success(), "{}", said(&out));
    let out = orrery_in(home.path(), &args(&q, &["config", "set", "model", "3"]));
    assert!(out.status.success(), "{}", said(&out));
    let text = user_config(home.path());
    assert!(text.contains("# mine"), "{text}");
    assert!(text.contains("maxTurns = 9 # cap"), "{text}");
    assert!(text.contains("model = \"3\""), "{text}");

    let explain = orrery_in(
        home.path(),
        &args(&q, &["--json", "config", "explain", "budget.maxTurns"]),
    );
    let v: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&explain.stdout).trim()).unwrap();
    assert_eq!(v["winner"]["value"], 9, "{v}");
    assert_eq!(v["winner"]["layer"], "user");
}

#[test]
fn unset_removes_only_that_key() {
    let home = home_with("[budget]\nmaxTurns = 5\nother = 1\n");
    let ws = workspace();
    let q = quiet(ws.path());
    let out = orrery_in(
        home.path(),
        &args(&q, &["config", "unset", "budget.maxTurns"]),
    );
    assert!(out.status.success(), "{}", said(&out));
    let text = user_config(home.path());
    assert!(!text.contains("maxTurns"), "{text}");
    assert!(text.contains("other = 1"), "{text}");
    let again = orrery_in(
        home.path(),
        &args(&q, &["config", "unset", "budget.maxTurns"]),
    );
    assert!(again.status.success());
    assert!(said(&again).contains("was not set"), "{}", said(&again));
}

#[test]
fn a_bad_value_fails_naming_the_key_and_writes_nothing() {
    let start = "[budget]\nmaxTurns = 5\n";
    let home = home_with(start);
    let ws = workspace();
    let out = orrery_in(
        home.path(),
        &args(
            &quiet(ws.path()),
            &["config", "set", "budget.maxTurns", "lots"],
        ),
    );
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    assert!(said(&out).contains("budget.maxTurns"), "{}", said(&out));
    assert_eq!(user_config(home.path()), start);

    let bad_key = orrery_in(
        home.path(),
        &args(&quiet(ws.path()), &["config", "set", "bad key", "1"]),
    );
    assert_eq!(bad_key.status.code(), Some(2), "{}", said(&bad_key));
    assert_eq!(user_config(home.path()), start);
}

/// A name nothing reads is refused while somebody is there to correct it, and
/// said by a run, whose output stays its own.
#[test]
fn a_name_nothing_reads_is_refused_by_set_and_said_by_a_run() {
    let start = "modle = \"secret-one\"\n[retry]\nmaxAttempts = \"5\"\n";
    let home = home_with(start);
    let ws = workspace();
    let q = quiet(ws.path());
    let set =
        |key: &str, value: &str| orrery_in(home.path(), &args(&q, &["config", "set", key, value]));
    for (key, says) in [
        ("budget.maxTurn", "budget.maxTurns"),
        ("profile.fast.ui.motion", "outside `[profile.fast]`"),
        ("budget", "is a table"),
    ] {
        let out = set(key, "5");
        assert_eq!(out.status.code(), Some(2), "{}", said(&out));
        assert!(
            said(&out).replace('\n', " ").contains(says),
            "{}",
            said(&out)
        );
        assert_eq!(user_config(home.path()), start);
    }

    let b = base(ws.path(), &["text-turn.jsonl"]);
    let run = orrery_in(home.path(), &args(&b, &["run", "-p", "hello"]));
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), FINAL_TEXT);
    let err = String::from_utf8_lossy(&run.stderr).into_owned();
    assert_eq!(err.matches("`modle`").count(), 1, "once: {err}");
    assert!(err.contains("`retry.maxAttempts`"), "{err}");
    assert!(!err.contains("secret-one"), "{err}");

    let explain = orrery_in(home.path(), &args(&q, &["config", "explain", "modle"]));
    assert!(said(&explain).contains("not used"), "{}", said(&explain));

    // The file's other mistake does not stop the repair of this one.
    assert!(set("retry.maxAttempts", "4").status.success());
    assert!(user_config(home.path()).contains("maxAttempts = 4"));
    // A whole table, written inline.
    let table = set("mcp_servers.gh", "{ command = \"gh\" }");
    assert!(table.status.success(), "{}", said(&table));
}

/// A limit that cannot be read never means no limit.
#[test]
fn a_run_does_not_start_on_a_limit_it_cannot_read() {
    for (text, key) in [
        ("[budget]\nmaxUsd = \"3\"\n", "budget.maxUsd"),
        (
            "[prices.m]\ninputPerMillion = 0.5\noutputPerMillion = 1\n",
            "500000",
        ),
    ] {
        let ws = workspace();
        let b = base(ws.path(), &["text-turn.jsonl"]);
        let out = orrery_in(home_with(text).path(), &args(&b, &["run", "-p", "hello"]));
        assert_eq!(out.status.code(), Some(2), "{}", said(&out));
        assert!(said(&out).contains(key), "{}", said(&out));
        assert!(out.stdout.is_empty(), "{}", said(&out));
    }
}

#[test]
fn a_literal_secret_is_refused_in_the_workspace_layer_but_a_variable_is_not() {
    let home = home_with("");
    let ws = workspace();
    let q = quiet(ws.path());
    let file = ws.path().join(".orrery/config.toml");

    let out = orrery_in(
        home.path(),
        &args(
            &q,
            &[
                "config",
                "set",
                "providers.groq.apiKey",
                "sk-real",
                "--layer",
                "workspace",
            ],
        ),
    );
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    assert!(said(&out).contains("$MY_KEY") || said(&out).contains("environment variable"));
    assert!(!file.exists(), "nothing was written");

    let ok = orrery_in(
        home.path(),
        &args(
            &q,
            &[
                "config",
                "set",
                "providers.groq.apiKey",
                "$GROQ_KEY",
                "--layer",
                "workspace",
            ],
        ),
    );
    assert!(ok.status.success(), "{}", said(&ok));
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("apiKey = \"$GROQ_KEY\"")
    );

    // The user layer may hold a literal.
    let user = orrery_in(
        home.path(),
        &args(&q, &["config", "set", "providers.groq.apiKey", "sk-real"]),
    );
    assert!(user.status.success(), "{}", said(&user));
    assert!(!said(&user).contains("sk-real"), "a secret is not echoed");
    assert!(user_config(home.path()).contains("apiKey = \"sk-real\""));
}

#[test]
fn api_key_stdin_keeps_the_key_off_the_command_line() {
    let home = home_with("");
    let ws = workspace();
    let argv = args(
        &quiet(ws.path()),
        &[
            "providers",
            "add",
            "fixture",
            "--api-key-stdin",
            "--no-verify",
        ],
    );
    let out = with_stdin(home.path(), &argv, "  sk-from-stdin  \nignored\n");
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        user_config(home.path()).contains("apiKey = \"sk-from-stdin\""),
        "{}",
        user_config(home.path())
    );
    assert!(!argv.join(" ").contains("sk-from-stdin"));
    assert!(
        !home.path().join(".orrery/config-writes.json").exists(),
        "a machine that never joined keeps no write journal (decision 0055)"
    );

    let empty = with_stdin(home_with("").path(), &argv, "\n");
    assert_eq!(empty.status.code(), Some(2), "{}", said(&empty));
    let both = with_stdin(home.path(), &args(&argv, &["--api-key", "x"]), "k\n");
    assert!(!both.status.success(), "the two spellings conflict");
}

/// `run -p` prints the final text only; `--json` carries the turn events.
#[test]
fn run_output_is_unchanged() {
    let dir = workspace();
    let home = home_with("");
    let b = base(dir.path(), &["text-turn.jsonl"]);
    let plain = orrery_in(home.path(), &args(&b, &["run", "-p", "hello"]));
    assert_eq!(plain.status.code(), Some(0), "{}", said(&plain));
    assert_eq!(String::from_utf8_lossy(&plain.stdout).trim(), FINAL_TEXT);
    let json = orrery_in(home.path(), &args(&b, &["run", "-p", "hello", "--json"]));
    assert_eq!(json.status.code(), Some(0), "{}", said(&json));
    let types = event_types(&json.stdout);
    assert_eq!(
        types,
        [
            "RUN_STARTED",
            "TEXT_MESSAGE_START",
            "TEXT_MESSAGE_CONTENT",
            "TEXT_MESSAGE_CONTENT",
            "TEXT_MESSAGE_END",
            "RUN_FINISHED"
        ]
    );
}
