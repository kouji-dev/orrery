//! Plan 36 tasks 4 and 5: json is the kernel's output, and which client runs
//! is decision 0040's order — `--ui`, `[ui] default`, the role, an error with
//! the fix. Both routes (flag and file) are asserted to do the same thing
//! (decision 0003).

mod common;

use common::{args, base, event_types, home_with, orrery_in, quiet};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `--json` and `run -p` need no client extension: a home with nothing
/// installed still streams the events.
#[test]
fn json_works_with_no_client_installed() {
    let dir = common::workspace();
    let home = home_with("");
    let run = args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["run", "-p", "read it", "--json"],
    );
    let out = orrery_in(home.path(), &run);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let types = event_types(&out.stdout);
    assert!(types.iter().any(|t| t == "RUN_FINISHED"), "{types:?}");
}

/// `[ui] default = "json"` written by hand does what `--ui json` does.
#[test]
fn the_config_default_reproduces_the_flag() {
    let dir = common::workspace();
    let by_flag = orrery_in(
        home_with("").path(),
        &args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["--ui", "json", "run", "-p", "read it"],
        ),
    );
    let home = home_with("[ui]\ndefault = \"json\"\n");
    let by_file = orrery_in(
        home.path(),
        &args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["run", "-p", "read it"],
        ),
    );
    assert_eq!(by_flag.status.code(), Some(0), "{}", text(&by_flag.stderr));
    assert_eq!(by_file.status.code(), Some(0), "{}", text(&by_file.stderr));
    assert_eq!(event_types(&by_flag.stdout), event_types(&by_file.stdout));
    assert!(
        !event_types(&by_file.stdout).is_empty(),
        "the file made it stream events"
    );
}

/// A `[ui] default` nobody installed is an error with the fix, never a guess.
#[test]
fn a_config_default_that_is_not_installed_names_the_fix() {
    let dir = common::workspace();
    let home = home_with("[ui]\ndefault = \"ghost\"\n");
    let out = orrery_in(
        home.path(),
        &args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["run", "-p", "read it"],
        ),
    );
    assert_eq!(
        out.status.code(),
        Some(2),
        "a misconfiguration: {}",
        text(&out.stderr)
    );
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("client \"ghost\" is not installed — orrery install <source>"),
        "{stderr}"
    );
    assert!(
        stderr.contains("[ui] default"),
        "it says where the name came from: {stderr}"
    );
}

/// A package's client is started by its runtime and drives a real turn over
/// `orrery-client/1` (plan 36 task 2). `tty` decides the channel: a socket in
/// `ORRERY_ENDPOINT` with the terminal inherited, or stdio.
fn run_package_client(grants: &str) -> serde_json::Value {
    let dir = common::workspace();
    let home = home_with("");
    let pkg = home.path().join(".orrery/extensions/acme-pkg");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("orrery.toml"),
        format!(
            "[extension]
api = \"orrery-ext/1\"
name = \"acme-pkg\"
version = \"0.1.0\"
             runtime = \"node\"

[[provides.clients]]
id = \"acme\"
role = \"human\"
             entry = \"client.mjs\"
draws = [\"layout\", \"banner\", \"thread\", \"message\", \"dock\", \"input\", \"footer\", \"status\", \"fullscreen\", \"overlay\", \"consent\", \"trust\", \"toast\", \"retry\", \"update\", \"exit\", \"notify\", \"mode\"]

[grants]
client = {grants}
"
        ),
    )
    .unwrap();
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/client-pkg/client.mjs"),
        pkg.join("client.mjs"),
    )
    .unwrap();
    let out_file = dir.path().join("client-out.json");
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"));
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped());
    cmd.args(args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["--ui", "acme"],
    ))
    .env("CLIENT_OUT", &out_file)
    .env("HOME", home.path())
    .env("USERPROFILE", home.path())
    .env("ProgramData", home.path().join("ProgramData"))
    .stdin(std::process::Stdio::null());
    std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
    let out = cmd.output().expect("runs");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    let written = std::fs::read_to_string(&out_file)
        .unwrap_or_else(|e| panic!("the client wrote nothing ({e}): {stderr}"));
    serde_json::from_str(&written).unwrap()
}

fn node_or_skip() -> bool {
    let ok = std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("skipped: no node on PATH");
    }
    ok
}

#[test]
fn a_package_client_without_tty_speaks_over_stdio() {
    if !node_or_skip() {
        return;
    }
    let seen = run_package_client("[\"draw\"]");
    assert_eq!(seen["endpoint"], "stdio");
    assert!(
        seen["text"].as_str().unwrap().contains(common::FINAL_TAIL),
        "{seen}"
    );
    // A method outside the grant is refused, naming it.
    let refused = seen["refused"].as_str().unwrap();
    assert!(
        refused.contains("control/consent") && refused.contains("`consent`"),
        "{refused}"
    );
    // Frames arrived in order.
    let seqs: Vec<u64> = seen["seqs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert!(seqs.windows(2).all(|w| w[0] < w[1]), "{seqs:?}");
}

#[test]
fn a_package_client_with_tty_gets_the_channel_on_a_socket() {
    if !node_or_skip() {
        return;
    }
    let seen = run_package_client("[\"draw\", \"consent\", \"tty\"]");
    assert_eq!(seen["endpoint"], "pipe", "a local pipe, never a TCP port");
    assert!(
        seen["text"].as_str().unwrap().contains(common::FINAL_TAIL),
        "{seen}"
    );
    // With the consent grant the call is accepted (nothing was waiting for it).
    assert_eq!(seen["refused"], "ALLOWED");
}

/// A package client that dies before attaching is one sentence, not a hang.
#[cfg(windows)]
#[test]
fn a_package_client_that_never_attaches_is_reported() {
    let dir = common::workspace();
    let home = home_with("");
    let pkg = home.path().join(".orrery/extensions/acme-pkg");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("orrery.toml"),
        "[extension]
api = \"orrery-ext/1\"
name = \"acme-pkg\"
version = \"0.1.0\"
         runtime = \"process\"

[process]
command = \"cmd\"
args = [\"/C\", \"exit 4 &\"]

         [[provides.clients]]
id = \"acme\"
role = \"human\"
entry = \"x\"
draws = [\"layout\", \"banner\", \"thread\", \"message\", \"dock\", \"input\", \"footer\", \"status\", \"fullscreen\", \"overlay\", \"consent\", \"trust\", \"toast\", \"retry\", \"update\", \"exit\", \"notify\", \"mode\"]

         [grants]
client = [\"draw\", \"tty\"]
",
    )
    .unwrap();
    let out = orrery_in(
        home.path(),
        &args(&base(dir.path(), &["text-turn.jsonl"]), &["--ui", "acme"]),
    );
    let stderr = text(&out.stderr);
    assert_ne!(out.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains("exited before it attached"), "{stderr}");
}

/// A `[ui.<id>]` table is an error that says where to declare the client
/// (decision 0037 §6, plan 36 task 6): it no longer starts anything.
#[test]
fn a_ui_table_is_an_error_with_the_fix() {
    let dir = common::workspace();
    let home = home_with(
        "[ui.acme]
command = \"acme-client\"
",
    );
    let out = orrery_in(
        home.path(),
        &args(&base(dir.path(), &["text-turn.jsonl"]), &["--ui", "acme"]),
    );
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    let stderr = text(&out.stderr);
    assert!(stderr.contains("[ui.acme] is retired"), "{stderr}");
    assert!(stderr.contains("[[provides.clients]]"), "{stderr}");
    assert!(stderr.contains("orrery install <dir>"), "{stderr}");
}

/// `[ui] default = "..."` is a key, not a client table: it must not trip the
/// retired-table error.
#[test]
fn a_ui_default_key_is_not_a_client_table() {
    let dir = common::workspace();
    let home = home_with(
        "[ui]
default = \"json\"
",
    );
    let out = orrery_in(
        home.path(),
        &args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["--ui", "json", "run", "-p", "read it"],
        ),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}

/// Plan 39 P6: ratatui is the `orrery-ratatui` process package in the shipped
/// folder, a client `--ui ratatui` finds with nothing installed in the home.
#[test]
fn the_shipped_ratatui_is_a_client_with_nothing_installed() {
    let dir = common::workspace();
    let home = home_with("");
    let manifest = common::shipped().join("ratatui/orrery.toml");
    let src = std::fs::read_to_string(&manifest).unwrap_or_else(|e| {
        panic!(
            "{}: {e}; run `cargo xtask dev-extensions --shipped` first",
            manifest.display()
        )
    });
    assert!(src.contains("runtime = \"process\""), "{src}");

    // It is listed like any extension, as a client, not as a guest that was
    // skipped for want of a host.
    let listed = orrery_in(home.path(), &args(&quiet(dir.path()), &["ext", "list"]));
    let row = text(&listed.stdout)
        .lines()
        .find(|l| l.starts_with("ratatui"))
        .map(str::to_owned)
        .unwrap_or_else(|| panic!("ratatui is listed: {}", text(&listed.stdout)));
    // A client starts when selected: listed `stopped`, never `skipped`.
    assert!(row.contains(" stopped "), "{row}");
    assert!(!row.contains("skipped"), "{row}");
    assert!(
        !text(&listed.stdout).contains("no host for `native`"),
        "{}",
        text(&listed.stdout)
    );

    // A session with the package installed says nothing about it: a client is
    // started when selected, not loaded, so it is never "skipped" on the
    // terminal (it once drew a WARN over the TUI's first frame).
    let run = args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["run", "-p", "read it", "--json"],
    );
    let ran = orrery_in(home.path(), &run);
    assert_eq!(ran.status.code(), Some(0), "{}", text(&ran.stderr));
    assert!(
        !text(&ran.stderr).contains("skipped"),
        "{}",
        text(&ran.stderr)
    );
}

/// Plan 39 P6: the first run writes nothing into the home. The shipped
/// ratatui is still a client the error lists.
#[test]
fn the_first_run_installs_nothing_and_the_shipped_ratatui_is_listed() {
    let dir = common::workspace();
    let home = home_with("");
    let first = orrery_in(
        home.path(),
        &args(&base(dir.path(), &["text-turn.jsonl"]), &["--ui", "ink"]),
    );
    assert_eq!(first.status.code(), Some(2), "{}", text(&first.stderr));
    assert!(
        text(&first.stderr).contains("ratatui"),
        "{}",
        text(&first.stderr)
    );
    assert!(
        !home.path().join(".orrery/extensions/ratatui").exists(),
        "nothing is written into the home"
    );
    assert!(!home.path().join(".orrery/defaults-installed").exists());
}

/// Ink ships as a `node` package: a client only `--ui` or `[ui] default`
/// picks, holding the terminal, over the `orrery-client/1` channel.
#[test]
fn ink_is_a_node_package_of_one_named_client() {
    use orrery_ext_api::ExtensionManifest;
    use orrery_ext_api::manifest::{ClientGrant, ClientRole, RuntimeKind};
    let file =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../clients/ink/orrery.toml");
    let src = std::fs::read_to_string(&file).expect("clients/ink/orrery.toml exists");
    let manifest =
        ExtensionManifest::from_toml_str(&src, file.display().to_string()).expect("it parses");
    assert_eq!(manifest.runtime, RuntimeKind::Node);
    assert!(manifest.is_client_only());
    let client = &manifest.provides.clients[0];
    assert_eq!(
        (client.id.as_str(), client.role),
        ("ink", ClientRole::Named)
    );
    assert_eq!(client.entry, "dist/index.js");
    assert!(manifest.grants.client.contains(&ClientGrant::Tty));
    assert!(
        !file.with_file_name("client.toml").exists(),
        "client.toml became orrery.toml"
    );
}

/// Bare `orrery` (or `--ui ratatui`) with stdin closed and no terminal used to
/// wait for input that could never come. It says what is missing and exits.
#[test]
fn a_drawing_client_with_no_terminal_says_so_and_exits() {
    let dir = common::workspace();
    let home = home_with("");
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["--ui", "ratatui"],
        ))
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("runs");
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > std::time::Duration::from_secs(30) {
            let _ = child.kill(); // our own child, by handle
            panic!("orrery waited for a terminal that is not there");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut stderr).unwrap();
    assert_eq!(status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("no terminal"), "{stderr}");
    assert!(
        stderr.contains("orrery run -p") && stderr.contains("--json"),
        "the fix is named: {stderr}"
    );
}

/// Plan 36 gap 5, decision 0040 §2.3: bare `orrery` down a pipe with no client
/// chosen is the machine role, and the kernel's json answers it. With nothing
/// on stdin it says so; it never exits 0 having said nothing.
#[test]
fn bare_orrery_piped_with_nothing_to_read_says_so() {
    let dir = common::workspace();
    let home = home_with("");
    let out = orrery_in(home.path(), &base(dir.path(), &["text-turn.jsonl"]));
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("no prompt on stdin"), "{stderr}");
    assert!(stderr.contains("orrery run -p"), "names the fix: {stderr}");
    assert!(
        out.stdout.is_empty(),
        "stdout stays data: {}",
        text(&out.stdout)
    );
}

/// The same pipe with a prompt on it prints the kernel's json events.
#[test]
fn bare_orrery_piped_with_a_prompt_prints_the_kernel_json() {
    let dir = common::workspace();
    let out = common::orrery_with_stdin(&base(dir.path(), &["text-turn.jsonl"]), "read it\n");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let types = event_types(&out.stdout);
    assert!(types.iter().any(|t| t == "RUN_FINISHED"), "{types:?}");
}

/// Plan 39 P6: bare `orrery` starts the shipped `orrery-ratatui` as a child;
/// nothing is linked. Without a terminal the child refuses in its own words and
/// `orrery` says it exited before attaching, which only a spawned client can.
#[test]
fn the_ratatui_package_runs_as_its_own_process() {
    let dir = common::workspace();
    // `[ui] default` written by hand: bare `orrery` picks it at a pipe too.
    let home = home_with(
        "[ui]
default = \"ratatui\"
",
    );
    let out = orrery_in(home.path(), &base(dir.path(), &["text-turn.jsonl"]));
    let stderr = text(&out.stderr);
    assert_ne!(out.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains("orrery-ratatui: no terminal"),
        "the child said it, not a linked renderer: {stderr}"
    );
    assert!(stderr.contains("exited before it attached"), "{stderr}");
}

/// ratatui's `process` package is the default human client, holding the terminal.
#[test]
fn ratatui_process_package_is_the_human_client() {
    use orrery_ext_api::ExtensionManifest;
    use orrery_ext_api::manifest::{ClientGrant, ClientRole, RuntimeKind};
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/ratatui/package/orrery.toml");
    let src = std::fs::read_to_string(&file).expect("clients/ratatui/package/orrery.toml exists");
    let manifest =
        ExtensionManifest::from_toml_str(&src, file.display().to_string()).expect("it parses");
    assert_eq!(manifest.name.as_str(), "ratatui");
    assert_eq!(manifest.runtime, RuntimeKind::Process);
    let client = &manifest.provides.clients[0];
    assert_eq!(
        (client.id.as_str(), client.role),
        ("ratatui", ClientRole::Human)
    );
    assert!(manifest.grants.client.contains(&ClientGrant::Tty));
}
