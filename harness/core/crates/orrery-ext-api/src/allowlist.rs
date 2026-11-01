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
        if chains(command) {
            return refuse();
        }
        if command.starts_with("find ")
            && (command.contains("-delete") || command.contains("-exec"))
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
/// would otherwise pass as `ls *`.
#[must_use]
pub fn chains(command: &str) -> bool {
    ["&&", "||", ";", "|", ">", "<", "`", "$(", "\n"]
        .iter()
        .any(|m| command.contains(m))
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
}
