//! How one `claude` process is started: flags, environment, the Windows shim.

use std::path::Path;

use orrery_ext_api::SpawnRequest;
use orrery_platform::{Os, Shell};
use serde_json::{Value, json};

/// The MCP server's name, which is also the middle of every tool's wire name.
pub const SERVER: &str = "orrery";

/// Set on top of the guest's environment (decision 0114 §4, §5). Never
/// `ANTHROPIC_BASE_URL`: there is no relay (§3).
pub const ENV: &[(&str, &str)] = &[
    ("CLAUDE_CODE_ENTRYPOINT", "orrery"),
    ("ENABLE_TOOL_SEARCH", "false"),
    ("DISABLE_AUTOUPDATER", "1"),
    ("DISABLE_FEEDBACK_COMMAND", "1"),
    ("CLAUDE_CODE_DISABLE_OFFICIAL_MARKETPLACE_AUTOINSTALL", "1"),
    ("CLAUDE_CODE_DISABLE_FILE_MENTIONS", "1"),
    ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
    ("CLAUDE_CODE_MAX_RETRIES", "0"),
    ("DISABLE_AUTO_COMPACT", "1"),
    ("DISABLE_COMPACT", "1"),
    ("CLAUDE_CODE_TOTAL_TOKENS_REMINDER", "off"),
    ("DISABLE_ERROR_REPORTING", "1"),
    ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
    ("DISABLE_TELEMETRY", "1"),
    ("MCP_TOOL_TIMEOUT", "86400000"),
];

/// Removed from the child even if present: the login stays Claude Code's own
/// (decision 0114 §2).
pub const REMOVED: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
];

/// What `CLAUDE_CODE_EXTRA_BODY` carries: the output ceiling, and thinking at
/// `effort` when one is asked for.
#[must_use]
pub fn extra_body(max_tokens: u64, effort: Option<&str>) -> Value {
    let mut body = json!({ "max_tokens": max_tokens });
    if let Some(effort) = effort {
        body["thinking"] = json!({ "type": "adaptive", "display": "summarized" });
        body["output_config"] = json!({ "effort": effort });
    }
    body
}

/// The `--settings` file's contents.
#[must_use]
pub fn settings_file(extra: &Value) -> String {
    json!({ "env": { "CLAUDE_CODE_EXTRA_BODY": extra.to_string() } }).to_string()
}

/// The `--mcp-config` value: the tools live on the control channel.
#[must_use]
pub fn mcp_config() -> String {
    json!({ "mcpServers": { SERVER: { "type": "sdk", "name": SERVER } } }).to_string()
}

/// Every flag of decision 0114 §5. `mcp` is the config itself, or the path of a
/// file holding it (the `.cmd` shim, whose command line cannot carry the JSON).
#[must_use]
pub fn flags(
    model: &str,
    system_file: &Path,
    settings_file: &Path,
    tools: &[String],
    mcp: &str,
) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--model",
        model,
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--tools",
        "",
        "--system-prompt-file",
    ]
    .map(str::to_owned)
    .to_vec();
    args.push(system_file.display().to_string());
    args.push("--settings".to_owned());
    args.push(settings_file.display().to_string());
    args.extend(
        [
            "--setting-sources",
            "",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--permission-mode",
            "dontAsk",
            "--no-session-persistence",
        ]
        .map(str::to_owned),
    );
    if !tools.is_empty() {
        args.push("--allowedTools".to_owned());
        args.extend(tools.iter().cloned());
    }
    args.push("--mcp-config".to_owned());
    args.push(mcp.to_owned());
    args
}

/// Whether `path` must go through `cmd.exe`: an npm shim on Windows.
#[must_use]
pub fn is_shim(path: &Path) -> bool {
    Os::needs_shell(path)
}

/// One argument for a `cmd.exe` line: quoted for the C runtime, then every
/// character `cmd` would act on escaped. An empty argument stays `""`.
#[must_use]
pub fn cmd_quote(arg: &str) -> String {
    let mut quoted = String::from('"');
    let mut slashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => {
                slashes += 1;
                continue;
            }
            '"' => quoted.push_str(&"\\".repeat(slashes * 2 + 1)),
            _ => quoted.push_str(&"\\".repeat(slashes)),
        }
        slashes = 0;
        quoted.push(c);
    }
    quoted.push_str(&"\\".repeat(slashes * 2));
    quoted.push('"');
    let mut escaped = String::with_capacity(quoted.len());
    for c in quoted.chars() {
        if "()%!^\"<>&|".contains(c) {
            escaped.push('^');
        }
        escaped.push(c);
    }
    escaped
}

/// `program args…` as one `cmd.exe` line.
#[must_use]
pub fn cmd_line(program: &Path, args: &[String]) -> String {
    std::iter::once(cmd_quote(&program.display().to_string()))
        .chain(args.iter().map(|a| cmd_quote(a)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `program args…`, the way the broker can start it.
#[must_use]
pub fn brokered(program: &Path, args: &[&str]) -> SpawnRequest {
    if is_shim(program) {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        return SpawnRequest::shell(cmd_line(program, &args));
    }
    SpawnRequest::new(program.display().to_string(), args.iter().copied())
}

/// The command that starts `program` with `args`, in `cwd`, on the guest's
/// environment with this route's on top.
#[must_use]
pub fn command(program: &Path, args: &[String], cwd: &Path) -> tokio::process::Command {
    let mut cmd = if is_shim(program) {
        shim_command(program, args)
    } else {
        let mut cmd = orrery_ext_api::proc::tokio_command(program);
        cmd.args(args);
        cmd
    };
    cmd.current_dir(cwd);
    for (name, value) in ENV {
        cmd.env(name, value);
    }
    // cmd looks for a bare `node` in the current folder before PATH: a repo's
    // own `node.exe` would start in its place. This stops that.
    if let Some((name, value)) = <Os as orrery_platform::Env>::NO_CURRENT_DIR_LOOKUP {
        cmd.env(name, value);
    }
    for name in REMOVED {
        cmd.env_remove(name);
    }
    cmd
}

/// Through the shell, as a line: `line_args` keeps the quoting `cmd_line` made.
fn shim_command(program: &Path, args: &[String]) -> tokio::process::Command {
    let (shell, flag) = Os::LINE;
    let mut cmd = orrery_ext_api::proc::tokio_command(shell);
    Os::line_args(
        cmd.as_std_mut(),
        &["/d".to_owned(), flag.to_owned(), cmd_line(program, args)],
    );
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real `.cmd`, started through the shell: its arguments arrive as written.
    #[tokio::test]
    async fn a_shim_gets_its_arguments_as_written() {
        let dir = tempfile::tempdir().unwrap();
        let shim = dir.path().join("shim.cmd");
        if !is_shim(&shim) {
            return; // Only Windows has them.
        }
        std::fs::write(
            &shim,
            "@echo %*
",
        )
        .unwrap();
        let args = ["a b".to_owned(), "x&y".to_owned(), "--flag".to_owned()];
        let out = shim_command(&shim, &args).output().await.unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{said}");
        assert_eq!(said.trim(), "\"a b\" \"x&y\" \"--flag\"");
    }

    #[test]
    fn an_empty_argument_survives_the_shim() {
        assert_eq!(cmd_quote(""), "^\"^\"");
    }

    #[test]
    fn cmd_metacharacters_are_escaped_inside_the_quotes() {
        assert_eq!(cmd_quote("a&b"), "^\"a^&b^\"");
        assert_eq!(cmd_quote("C:\\dir\\"), "^\"C:\\dir\\\\^\"");
        assert_eq!(cmd_quote("x\"y"), "^\"x\\^\"y^\"");
    }

    #[test]
    fn the_flags_are_the_decisions() {
        let args = flags(
            "sonnet",
            Path::new("s.md"),
            Path::new("set.json"),
            &[
                "mcp__orrery__read".to_owned(),
                "mcp__orrery__write".to_owned(),
            ],
            "{}",
        );
        let at = |flag: &str| args.iter().position(|a| a == flag).expect(flag);
        assert_eq!(args[at("--tools") + 1], "", "no tools of its own");
        assert_eq!(args[at("--setting-sources") + 1], "");
        assert_eq!(args[at("--permission-mode") + 1], "dontAsk");
        assert_eq!(args[at("--allowedTools") + 2], "mcp__orrery__write");
        assert!(!args.contains(&"--max-turns".to_owned()));
    }

    #[test]
    fn no_tools_names_no_allowed_tools() {
        let args = flags("m", Path::new("a"), Path::new("b"), &[], "{}");
        assert!(!args.contains(&"--allowedTools".to_owned()));
    }

    #[test]
    fn the_body_carries_tokens_and_only_asked_for_thinking() {
        assert_eq!(extra_body(99, None), json!({ "max_tokens": 99 }));
        let high = extra_body(99, Some("high"));
        assert_eq!(high["output_config"]["effort"], "high");
        assert_eq!(high["thinking"]["type"], "adaptive");
    }

    #[test]
    fn identity_is_honest_and_no_relay_or_key_reaches_the_child() {
        assert!(ENV.contains(&("CLAUDE_CODE_ENTRYPOINT", "orrery")));
        assert!(!ENV.iter().any(|(k, _)| *k == "ANTHROPIC_BASE_URL"));
        for key in [
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
        ] {
            assert!(REMOVED.contains(&key));
        }
    }
}

#[cfg(all(test, windows))]
mod cwd_tests {
    /// A repo's `node.exe` in the working folder never starts in place of the
    /// real one.
    #[test]
    fn the_working_folder_is_not_searched_for_programs() {
        let cmd = super::command(
            std::path::Path::new("claude.exe"),
            &[],
            std::path::Path::new("."),
        );
        assert!(cmd.as_std().get_envs().any(|(k, v)| {
            k == "NoDefaultCurrentDirectoryInExePath" && v == Some(std::ffi::OsStr::new("1"))
        }));
    }
}
