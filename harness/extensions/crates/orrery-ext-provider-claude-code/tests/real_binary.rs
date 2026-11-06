//! The non-interactive mode of the real binary, with the extension in its own
//! process: `orrery run -p --json`, the scripted `claude` through the `command`
//! setting. Bare `orrery` is `orrery-cli/tests/conpty/claude_code.py`.
//!
//! Needs the stage: `cargo xtask dev-extensions --shipped`. No network, no key.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

fn profile_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("this test's path");
    exe.parent()
        .and_then(Path::parent)
        .expect("the profile dir")
        .to_owned()
}

fn bin(name: &str) -> PathBuf {
    profile_dir().join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

fn stage() -> PathBuf {
    let dir = profile_dir().join("extensions");
    assert!(
        dir.join("claude-code").join("orrery.toml").is_file() && bin("orrery").is_file(),
        "the extensions are not staged at {}: run `cargo xtask dev-extensions --shipped` in the repo root first",
        dir.display()
    );
    dir
}

fn fake() -> PathBuf {
    profile_dir()
        .join("examples")
        .join(format!("fake_claude{}", std::env::consts::EXE_SUFFIX))
}

struct Home {
    home: tempfile::TempDir,
    ws: tempfile::TempDir,
    log: PathBuf,
    /// Holds `claude`, for a setup with no `command`.
    bin: PathBuf,
}

/// A home whose config alone sets the route up, and the fake's script.
fn sandbox(turns: &str, status: &str, extra: &str) -> Home {
    let home = tempfile::tempdir().expect("a home");
    let ws = tempfile::tempdir().expect("a workspace");
    let log = ws.path().join("fake-log.jsonl");
    std::fs::create_dir_all(home.path().join(".orrery")).expect("the user directory");
    // Literal strings: a Windows path holds backslashes.
    std::fs::write(
        home.path().join(".orrery/config.toml"),
        format!(
            "[providers]\ndefault = \"claude-code\"\n\n[providers.claude-code]\nmodel = \"sonnet\"\ncommand = '{}'\n{extra}\n",
            fake().display()
        ),
    )
    .expect("the config");
    std::fs::write(
        ws.path().join("fake-claude.json"),
        json!({
            "turns": turns,
            "dir": Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
            "log": log,
            "status": status,
        })
        .to_string(),
    )
    .expect("the script");
    let bin = home.path().join("bin");
    Home { home, ws, log, bin }
}

/// Nothing set up, and the fake on the search path as `claude`.
fn fresh(turns: &str, status: &str) -> Home {
    let h = sandbox(turns, status, "");
    std::fs::write(h.home.path().join(".orrery/config.toml"), "").expect("the config");
    std::fs::create_dir_all(&h.bin).expect("a bin folder");
    std::fs::copy(
        fake(),
        h.bin
            .join(format!("claude{}", std::env::consts::EXE_SUFFIX)),
    )
    .expect("the fake, as claude");
    h
}

impl Home {
    fn run(&self, prompt: &str) -> Output {
        let state = self.ws.path().join(".orrery");
        let mut command = Command::new(bin("orrery"));
        for var in [
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "ORRERY_HOME",
        ] {
            command.env_remove(var);
        }
        // Never the machine's own `claude`: the sandbox's comes first, when it has one.
        if self.bin.is_dir() {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let joined = std::env::join_paths(
                std::iter::once(self.bin.clone()).chain(std::env::split_paths(&path)),
            )
            .expect("a search path");
            command.env("PATH", joined);
        }
        command
            .args(["--workspace"])
            .arg(self.ws.path())
            .arg("--state-dir")
            .arg(state)
            .args(["run", "-p", prompt, "--json"])
            .env("ORRERY_SHIPPED_DIR", stage())
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("ProgramData", self.home.path().join("ProgramData"))
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .output()
            .expect("the orrery binary runs")
    }

    fn base(&self) -> Command {
        let mut command = Command::new(bin("orrery"));
        for var in [
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "ORRERY_HOME",
        ] {
            command.env_remove(var);
        }
        command
            .arg("--workspace")
            .arg(self.ws.path())
            .arg("--state-dir")
            .arg(self.ws.path().join(".orrery"))
            .env("ORRERY_SHIPPED_DIR", stage())
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("ProgramData", self.home.path().join("ProgramData"))
            .env("NO_COLOR", "1");
        if self.bin.is_dir() {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let joined = std::env::join_paths(
                std::iter::once(self.bin.clone()).chain(std::env::split_paths(&path)),
            )
            .expect("a search path");
            command.env("PATH", joined);
        }
        command
    }

    fn config(&self) -> String {
        std::fs::read_to_string(self.home.path().join(".orrery/config.toml")).unwrap_or_default()
    }

    fn providers_add(&self) -> Output {
        self.base()
            .args(["providers", "add", "claude-code", "--model", "sonnet"])
            .stdin(Stdio::null())
            .output()
            .expect("the orrery binary runs")
    }

    /// A `--json` session: send `line`, hand each pending question to `answer`.
    /// How many it asked.
    fn drive(
        &self,
        line: &str,
        mut answer: impl FnMut(&str, &str, &mut dyn FnMut(&str, Value)),
    ) -> usize {
        use std::io::{BufRead, BufReader, Write};
        let mut child = self
            .base()
            .arg("--json")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the binary runs");
        let mut stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        writeln!(stdin, "{line}").expect("a line");
        stdin.flush().expect("flushed");
        let mut asked = 0;
        for text in stdout.lines() {
            let Ok(text) = text else { break };
            let Ok(event) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if let Some((id, prompt)) = pending(&event) {
                asked += 1;
                let mut say = |id: &str, value: Value| {
                    let line = json!({ "intent": { "surface": id, "value": value } });
                    writeln!(stdin, "{line}").expect("an answer");
                    stdin.flush().expect("flushed");
                };
                answer(&prompt, &id, &mut say);
            }
            if event["type"] == "RUN_FINISHED" || event["type"] == "RUN_ERROR" {
                break;
            }
        }
        drop(stdin);
        let _ = child.wait();
        asked
    }

    /// Stop at the first question, keeping its words: closing stdin ends it.
    fn drive_once(&self, line: &str, asked: &mut String) {
        use std::io::{BufRead, BufReader, Write};
        let mut child = self
            .base()
            .arg("--json")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the binary runs");
        let mut stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        writeln!(stdin, "{line}").expect("a line");
        stdin.flush().expect("flushed");
        for text in stdout.lines() {
            let Ok(text) = text else { break };
            let Ok(event) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if let Some((_, prompt)) = pending(&event) {
                asked.push_str(&prompt);
                break;
            }
        }
        drop(stdin);
        let _ = child.kill();
        let _ = child.wait();
    }

    fn log(&self) -> Vec<Value> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }
}

/// A pending question in one `--json` event: its id and its words.
fn pending(event: &Value) -> Option<(String, String)> {
    if event["type"] != "STATE_DELTA" {
        return None;
    }
    event["delta"].as_array()?.iter().find_map(|op| {
        let value = &op["value"];
        if value["status"] != "pending" {
            return None;
        }
        let id = op["path"].as_str()?.strip_prefix("/surfaces/")?.to_owned();
        Some((id, value["kind"].to_string()))
    })
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_turn_runs_on_the_config_alone() {
    let b = sandbox("text", "in", "");
    let out = b.run("go");
    assert!(out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("hello from mock"), "{}", said(&out));
}

/// The tool loop through the kernel: one process, the hold answered, no replay.
#[test]
fn a_tool_loop_holds_with_no_replay() {
    let b = sandbox("tool,text", "in", "");
    let out = b.run("go");
    assert!(out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("hello from mock"), "{}", said(&out));
    let log = b.log();
    let starts = log.iter().filter(|e| e.get("start").is_some()).count();
    assert_eq!(starts, 1, "one process: {log:?}");
}

/// `orrery providers add` checks as the flow does: not ready refuses with the
/// command as its fix; ready writes the table.
#[test]
fn providers_add_refuses_with_the_command_or_writes_the_table() {
    let out_of_login = fresh("text", "out");
    let out = out_of_login.providers_add();
    assert!(!out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("claude auth login"), "{}", said(&out));
    assert!(!out_of_login.config().contains("claude-code"));

    let ready = fresh("text", "in");
    let out = ready.providers_add();
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        ready.config().contains("[providers.claude-code]"),
        "{}",
        ready.config()
    );
}

/// The flow in the mode a script drives: not logged in asks with the command in
/// its words; logged in asks once, then for the model, and the file alone holds it.
#[test]
fn the_flow_writes_the_table_a_fresh_process_reads() {
    let b = fresh("text", "in");
    let answers = b.drive("/providers claude-code", |prompt, id, say| {
        assert!(!prompt.contains("in any terminal"), "logged in: {prompt}");
        let value = if prompt.contains("Use Claude Code with Orrery") {
            json!({ "choice": "continue" })
        } else {
            json!({ "choice": "sonnet" })
        };
        say(id, value);
    });
    assert!(answers >= 2, "the consent and the model: {answers}");
    let config = b.config();
    assert!(config.contains("[providers.claude-code]"), "{config}");
    assert!(config.contains("model = \"sonnet\""), "{config}");
    assert!(
        !config.to_lowercase().contains("apikey"),
        "no key: {config}"
    );
    let out = b.run("go");
    assert!(said(&out).contains("hello from mock"), "{}", said(&out));
}

#[test]
fn the_flow_shows_the_command_while_logged_out() {
    let b = fresh("text", "out");
    let mut asked = String::new();
    b.drive_once("/providers claude-code", &mut asked);
    assert!(asked.contains("claude auth login"), "{asked}");
    assert!(!b.config().contains("claude-code"), "nothing saved");
}

#[test]
fn logged_out_fails_with_the_command() {
    let b = sandbox("text", "out", "");
    let out = b.run("go");
    assert!(!out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("claude auth login"), "{}", said(&out));
}

#[test]
fn overage_fails_with_the_fix_and_the_setting_allows_it() {
    let b = sandbox("overage", "in", "");
    let out = b.run("go");
    assert!(!out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("allowUsageCredits"), "{}", said(&out));

    let b = sandbox("overage", "in", "allowUsageCredits = true");
    let out = b.run("go");
    assert!(out.status.success(), "{}", said(&out));
}
