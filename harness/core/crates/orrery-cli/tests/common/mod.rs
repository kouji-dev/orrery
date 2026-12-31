//! A workspace, a fixture provider, and the binary under test.
//!
//! **No test in this crate makes a network request or needs a key.** The model
//! is one or more committed `.jsonl` streams replayed by
//! `orrery-ext-provider-fixture`, and everything else is a temporary directory.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// The committed model streams.
#[must_use]
pub fn stream(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams")
        .join(name)
}

/// What the model asks to read in `tool-call.jsonl`.
pub const TARGET: &str = "Cargo.toml";

/// What that file says in the workspace these tests build.
pub const CONTENTS: &str = "[package]\nname = \"the-file-the-tool-really-read\"\n";

/// The assistant's last word in `text-turn.jsonl`.
pub const FINAL_TEXT: &str = "The workspace has three crates: proto, provider and kernel.";

/// The tail of it, which the stream sends as one delta. What to look for in a
/// frame-by-frame rendering, where the sentence arrives in two pieces.
pub const FINAL_TAIL: &str = "three crates: proto, provider and kernel.";

/// A temporary workspace with the file the fixture reads.
#[must_use]
pub fn workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temporary workspace");
    std::fs::write(dir.path().join(TARGET), CONTENTS).expect("the target file is written");
    dir
}

/// The global flags every test needs: where to work and what to replay.
#[must_use]
pub fn base(dir: &Path, streams: &[&str]) -> Vec<String> {
    let mut args = vec![
        "--workspace".to_owned(),
        dir.display().to_string(),
        "--state-dir".to_owned(),
        dir.join(".orrery").display().to_string(),
    ];
    for name in streams {
        args.push("--provider".to_owned());
        args.push(format!("fixture:{}", stream(name).display()));
    }
    args
}

/// The sandboxed home every run in this file's helpers gets.
///
/// One per test binary, made on first use and taken down with the process.
/// Without it these tests read the developer's own `~/.orrery` and the
/// machine's `%ProgramData%\Orrery\managed.toml`, which makes what they assert
/// a property of the box they ran on: a managed `deny` on a CI machine would
/// quietly change the answers. A test that wants a home with something *in* it
/// still builds its own with [`home_with`] and runs [`orrery_in`].
#[must_use]
pub fn sandbox_home() -> &'static Path {
    static HOME: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        let dir = tempfile::tempdir().expect("a temporary home");
        std::fs::create_dir_all(dir.path().join("ProgramData")).expect("the sandboxed ProgramData");
        dir
    })
    .path()
}

/// The shipped `extensions/` folder beside the binary under test, staged once.
///
/// Plan 39 P5: builtin, git, lsp, theme, views-default, agents-default and
/// subagents are not compiled into `orrery`; they load as processes from here.
/// When the folder is missing, or older than the binary, `cargo xtask
/// dev-extensions --shipped` stages it. A file lock keeps parallel test
/// binaries from staging over each other.
#[must_use]
pub fn shipped() -> &'static Path {
    static SHIPPED: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    SHIPPED.get_or_init(|| {
        let bin = Path::new(env!("CARGO_BIN_EXE_orrery"));
        let profile_dir = bin.parent().expect("the binary has a directory");
        let dir = profile_dir.join("extensions");
        // Staged before the tests, never from inside them: `cargo test` holds
        // the build lock, so a cargo call from here would wait on itself.
        assert!(
            dir.join("builtin").join("orrery.toml").is_file(),
            "the shipped extensions are not staged at {}: run `cargo xtask dev-extensions --shipped` in the repo root first",
            dir.display()
        );
        dir
    })
}

/// Point a command's home, user profile and `%ProgramData%` inside the sandbox: every test that builds its own
/// `Command` goes through here, or names another home. A start updates the extensions of the home it runs in.
pub fn sandboxed(cmd: &mut Command) -> &mut Command {
    let home = sandbox_home();
    cmd.env("ORRERY_SHIPPED_DIR", shipped())
        // It wins over `HOME`: left set, a test would use that home.
        .env_remove("ORRERY_HOME")
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
}

/// Run the binary to completion, with a sandboxed home.
#[must_use]
pub fn orrery(args: &[String]) -> Output {
    sandboxed(Command::new(env!("CARGO_BIN_EXE_orrery")).args(args))
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

/// Run it with something on stdin, with a sandboxed home.
#[must_use]
pub fn orrery_with_stdin(args: &[String], stdin: &str) -> Output {
    use std::io::Write;
    let mut child = sandboxed(Command::new(env!("CARGO_BIN_EXE_orrery")).args(args))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(stdin.as_bytes())
        .expect("stdin is writable");
    child.wait_with_output().expect("the binary finishes")
}

/// Turn a string of args into the `Vec<String>` the helpers take.
#[must_use]
pub fn args(base: &[String], rest: &[&str]) -> Vec<String> {
    let mut all = base.to_vec();
    all.extend(rest.iter().map(|s| (*s).to_owned()));
    all
}

/// Every line of stdout, parsed as JSON. Panics with the offending line, which
/// is the only useful failure message for "stdout is not JSONL".
#[must_use]
pub fn jsonl(stdout: &[u8]) -> Vec<serde_json::Value> {
    String::from_utf8_lossy(stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            serde_json::from_str(line)
                .unwrap_or_else(|e| panic!("stdout is not JSONL: {e}\n  offending line: {line}"))
        })
        .collect()
}

/// The `agent-view` element's props each time a frame changed them, in order.
///
/// Read off the UI document as a client keeps it: the last `STATE_SNAPSHOT`,
/// then every `STATE_DELTA` applied in order. A redraw arrives whole or as
/// field ops (decision 0131 §4), and both read the same here.
#[must_use]
pub fn agent_views(frames: &[serde_json::Value]) -> Vec<serde_json::Value> {
    let mut state = serde_json::json!({});
    let mut views: Vec<serde_json::Value> = Vec::new();
    for frame in frames {
        match frame["type"].as_str() {
            Some("STATE_SNAPSHOT") => state = frame["snapshot"].clone(),
            Some("STATE_DELTA") => {
                for op in frame["delta"].as_array().into_iter().flatten() {
                    // An op the document cannot take is one no client could draw either.
                    if let Ok(op) = serde_json::from_value::<orrery_agui::PatchOp>(op.clone()) {
                        let path = op.path().to_owned();
                        let _ = orrery_agui::apply_patch(&mut state, &op, &path);
                    }
                }
            }
            _ => continue,
        }
        let node = &state["ui"]["nodes"]["agent-view"];
        if node["el"] == "agentview" && views.last() != Some(&node["props"]) {
            views.push(node["props"].clone());
        }
    }
    views
}

/// The `type` field of every AG-UI frame on stdout, in order.
#[must_use]
pub fn event_types(stdout: &[u8]) -> Vec<String> {
    jsonl(stdout)
        .into_iter()
        // `Frame` flattens the event, so `type` is at the top level.
        .filter_map(|v| {
            v.get("type")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .collect()
}

/// Run the binary with a **sandboxed home**: `HOME`, `USERPROFILE` and
/// `ProgramData` all point inside `home`, so a test that resolves config layers
/// reads what it wrote and never the developer's own `~/.orrery`.
#[must_use]
pub fn orrery_in(home: &Path, args: &[String]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_orrery"));
    for var in PROVIDER_KEYS {
        command.env_remove(var);
    }
    command
        .args(args)
        .env("ORRERY_SHIPPED_DIR", shipped())
        .env_remove("ORRERY_HOME")
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

/// A home directory with a user config layer in it, and nothing else.
#[must_use]
pub fn home_with(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temporary home");
    std::fs::create_dir_all(dir.path().join(".orrery")).expect("the user directory");
    std::fs::write(dir.path().join(".orrery/config.toml"), config).expect("the user config");
    dir
}

/// Everything after the command in a sandboxed run: a workspace, and no
/// provider, because none of these commands starts a model.
#[must_use]
pub fn quiet(dir: &Path) -> Vec<String> {
    vec!["--workspace".to_owned(), dir.display().to_string()]
}

/// The provider key variables a developer's shell may hold: a test of
/// "no key" removes them, or it reads the machine instead of the sandbox.
/// A managed layer, placed where this system's `orrery` reads it and removed when dropped.
///
/// On Windows that is the test's own `%ProgramData%` (`home/ProgramData`). Elsewhere it is one
/// system file, so a test that calls this is ignored there and runs alone and in order where
/// that folder is writable (`.github/workflows/test.yml`).
pub struct Managed(PathBuf);

/// Place the managed layer for the commands that follow.
#[must_use = "the managed layer is removed when this is dropped"]
pub fn managed(home: &Path, text: &str) -> Managed {
    let file = if cfg!(windows) {
        home.join("ProgramData/Orrery/managed.toml")
    } else {
        <orrery_platform::Os as orrery_platform::Paths>::managed_config()
    };
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the managed directory");
    std::fs::write(&file, text)
        .expect("the managed layer (off Windows its folder must be writable)");
    Managed(file)
}

impl Drop for Managed {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub const PROVIDER_KEYS: [&str; 4] = [
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
];
