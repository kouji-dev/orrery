//! A command allowlist as data (decision 0066 open question 3, answered for
//! this case): which commands the agents spawned as one persona may run
//! through one tool. A process extension registers it in its `ext/load`
//! reply and the host evaluates it in-process, so no tool call waits on a
//! round trip. The evaluation lives here so host and native agree.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::offer::PolicyHandler;

/// The commands the agents spawned as `agent` may run through `tool`. It
/// only narrows: a call it does not refuse still goes through every other
/// check.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandAllowlist {
    /// The persona: it applies to `<agent>-<n>`, the agents spawned as it.
    pub agent: String,
    /// The tool it narrows: `builtin.bash`.
    pub tool: String,
    /// The patterns, expanded: `*` is anything, the rest is literal.
    pub patterns: Vec<String>,
    /// How they were written, for the refusal: `readonly`.
    pub written: String,
}

impl CommandAllowlist {
    /// Whether `agent` was spawned as this persona: `code-reviewer-2`.
    #[must_use]
    pub fn is_mine(&self, agent: &str) -> bool {
        agent
            .strip_prefix(&self.agent)
            .and_then(|r| r.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    }
}

impl PolicyHandler for CommandAllowlist {
    fn deny(&self, _subject: &str, _tool: &str, _input: &Value) -> Option<String> {
        None
    }

    fn deny_for(&self, agent: &str, _subject: &str, tool: &str, input: &Value) -> Option<String> {
        if tool != self.tool || !self.is_mine(agent) {
            return None;
        }
        let command = input
            .get("command")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        let refuse = || {
            Some(format!(
                "`{}` may run `{tool}` only for: {}",
                self.agent, self.written
            ))
        };
        if chains(command) || writes_or_runs(command) || leaves_workspace(command) {
            return refuse();
        }
        if input
            .get("cwd")
            .and_then(Value::as_str)
            .is_some_and(outside)
        {
            return refuse();
        }
        if self.patterns.iter().any(|p| matches(p, command)) {
            None
        } else {
            refuse()
        }
    }
}

/// A command matches a pattern: `*` is anything, the rest is literal.
#[must_use]
pub fn matches(pattern: &str, command: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == command;
    }
    let mut rest = command;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else {
                return false;
            };
            rest = r;
        } else if i + 1 == parts.len() {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else {
                return false;
            };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

/// What chains, pipes or redirects: never under an allowlist, since `ls; rm`
/// would otherwise pass as `ls *`. A single `&` chains too, on every shell.
#[must_use]
pub fn chains(command: &str) -> bool {
    ["&", "|", ";", ">", "<", "`", "$(", "\n", "\r"]
        .iter()
        .any(|m| command.contains(m))
}

/// Flags that make a reading command write a file or start a program:
/// `git diff --output=x`, `find . -fprint x`, `rg --pre ./prog`, `tree -o x`.
fn writes_or_runs(command: &str) -> bool {
    const FLAGS: [&str; 11] = [
        "--output",
        "--pre",
        "--ext-diff",
        "--textconv",
        "-fprint",
        "-fprint0",
        "-fprintf",
        "-fls",
        "-ok",
        "-okdir",
        "-delete",
    ];
    let words: Vec<&str> = command.split_whitespace().collect();
    words.iter().any(|w| {
        let w = w.trim_matches(['"', '\'']);
        w.starts_with("-exec")
            || FLAGS
                .iter()
                .any(|f| w == *f || w.strip_prefix(f).is_some_and(|r| r.starts_with('=')))
    }) || (words.first() == Some(&"tree") && words.contains(&"-o"))
}

/// An argument that names a place outside the workspace: absolute, from home,
/// up with `..`, or through a variable (`$HOME`, `%USERPROFILE%`).
fn leaves_workspace(command: &str) -> bool {
    command
        .split_whitespace()
        .skip(1)
        .map(|w| w.trim_matches(['"', '\'']))
        .map(|w| w.rsplit_once('=').map_or(w, |(_, v)| v))
        .any(|w| outside(w) || w.contains('$') || names_a_variable(w))
}

/// A path that starts outside the workspace or climbs out of it.
fn outside(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with(['/', '\\', '~'])
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        || path.split(['/', '\\']).any(|seg| seg == "..")
}

/// `%NAME%` with a name of four letters or more: cmd expands it. Shorter runs
/// are left alone, so `git log --format=%h%x09%s` still reads.
fn names_a_variable(word: &str) -> bool {
    let mut parts = word.split('%').skip(1);
    let mut between = parts.next();
    for next in parts {
        if between.is_some_and(|v| {
            v.len() >= 4 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }) {
            return true;
        }
        between = Some(next);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn readonly() -> CommandAllowlist {
        CommandAllowlist {
            agent: "code-reviewer".into(),
            tool: "builtin.bash".into(),
            patterns: vec!["ls *".into(), "git diff *".into(), "find *".into()],
            written: "readonly".into(),
        }
    }

    fn deny(agent: &str, tool: &str, command: &str) -> Option<String> {
        readonly().deny_for(agent, "agent", tool, &json!({ "command": command }))
    }

    #[test]
    fn patterns_match_as_globs() {
        assert!(matches("ls *", "ls -la"));
        assert!(matches("git diff *", "git diff HEAD~1"));
        assert!(matches("cat *.rs", "cat src/main.rs"));
        assert!(!matches("ls *", "rm -rf /"));
        assert!(matches("pwd", "pwd"));
        assert!(!matches("pwd", "pwd x"));
        assert!(matches("a*c*e", "abcde"));
        assert!(!matches("git diff *", "git push"));
    }

    #[test]
    fn it_applies_only_to_agents_spawned_as_its_persona() {
        let a = readonly();
        assert!(a.is_mine("code-reviewer-2"));
        assert!(!a.is_mine("code-reviewer"));
        assert!(!a.is_mine("code-reviewer-x"));
        assert!(!a.is_mine("code-reviewer-2-1"));
        assert!(!a.is_mine("main"));
        assert_eq!(deny("main", "builtin.bash", "rm -rf /"), None);
        assert_eq!(
            deny("code-reviewer-1", "builtin.read", "rm -rf /"),
            None,
            "another tool"
        );
    }

    #[test]
    fn it_refuses_what_no_pattern_matches_chains_and_find_that_writes() {
        assert_eq!(deny("code-reviewer-1", "builtin.bash", " ls -la "), None);
        let refused = deny("code-reviewer-1", "builtin.bash", "rm x").unwrap();
        assert_eq!(
            refused,
            "`code-reviewer` may run `builtin.bash` only for: readonly"
        );
        assert!(deny("code-reviewer-1", "builtin.bash", "ls; rm x").is_some());
        assert!(deny("code-reviewer-1", "builtin.bash", "ls $(rm x)").is_some());
        assert!(deny("code-reviewer-1", "builtin.bash", "find . -name x").is_none());
        assert!(deny("code-reviewer-1", "builtin.bash", "find . -delete").is_some());
        assert!(deny("code-reviewer-1", "builtin.bash", "find . -exec rm {} ;").is_some());
        assert!(
            deny("code-reviewer-1", "builtin.bash", "").is_some(),
            "no command matches nothing"
        );
    }

    #[test]
    fn it_refuses_what_writes_runs_or_leaves_the_workspace() {
        let refused = |c: &str| deny("code-reviewer-1", "builtin.bash", c).is_some();
        assert!(refused("ls & rm x"), "a single & chains");
        assert!(refused("git diff --output=x"));
        assert!(refused("git diff --output x"));
        assert!(refused("find . -fprint x"));
        assert!(refused("find . -fls x"));
        assert!(refused("find . -execdir rm {} +"));
        assert!(refused("cat ~/.orrery/credentials"));
        assert!(refused("cat /etc/passwd"));
        assert!(refused("cat C:\\Users\\me\\.orrery\\credentials"));
        assert!(refused("cat ../../secret"));
        assert!(refused("cat \"~/.orrery/credentials\""));
        assert!(refused("cat $HOME/.orrery/credentials"));
        assert!(refused("cat %USERPROFILE%\\x"));
        assert!(!refused("git diff HEAD..main"));
        assert!(!refused("git diff --format=%h%x09%s"));
        assert!(!refused("ls -la src"));
        let rg = CommandAllowlist {
            patterns: vec!["rg *".into(), "tree *".into()],
            ..readonly()
        };
        let by = |c: &str| {
            rg.deny_for(
                "code-reviewer-1",
                "agent",
                "builtin.bash",
                &json!({ "command": c }),
            )
        };
        assert!(by("rg --pre ./evil x").is_some());
        assert!(by("tree -o out.txt").is_some());
        assert!(by("rg -o foo").is_none());
        let in_dir = |cwd: &str| {
            readonly().deny_for(
                "code-reviewer-1",
                "agent",
                "builtin.bash",
                &json!({ "command": "ls -la", "cwd": cwd }),
            )
        };
        assert!(in_dir("..").is_some());
        assert!(in_dir("/").is_some());
        assert!(in_dir("src").is_none());
    }
}
