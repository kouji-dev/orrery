//! Whether the agent may commit and push (platform decision 0008 §4).
//!
//! Changes leave an instance by git, as on a personal computer: the agent
//! commits and pushes as the permission configuration allows. The keys are
//! the harness's ordinary permission lists, naming the git tools:
//!
//! ```toml
//! [permissions]
//! allow = ["tool(git.commit)"]
//! ask   = ["tool(git.push)"]
//! deny  = []
//! ```
//!
//! Evaluated like every rule: deny, then ask, then allow; first match wins.
//! Only rules that name git count here (`tool(git.commit)`, `tool(git.*)`),
//! so the built-in floor `tool(*)` does not quietly allow a push: an action
//! no rule names is **asked**. The consent prompt itself belongs to the
//! harness; this module only decides and words the message.

use serde::Serialize;

/// The two actions that move changes off the machine's working tree.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GitAction {
    /// `git commit`.
    Commit,
    /// `git push`.
    Push,
}

impl GitAction {
    /// The tool id the rule names: `git.commit`.
    #[must_use]
    pub const fn tool(self) -> &'static str {
        match self {
            GitAction::Commit => "git.commit",
            GitAction::Push => "git.push",
        }
    }
    fn verb(self) -> &'static str {
        match self {
            GitAction::Commit => "commit",
            GitAction::Push => "push",
        }
    }
}

/// What the configuration says about one action.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Rule {
    /// Ask the person each time.
    Ask,
    /// Go ahead.
    Allow,
    /// Refuse.
    Deny,
}

/// The decision for one call, with the text a client shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "decision", rename_all = "lowercase")]
pub enum Decision {
    /// Proceed; `message` is the line for the event log.
    Allow {
        /// What happened, for the log.
        message: String,
    },
    /// Ask the person; `message` is the consent prompt's text.
    Ask {
        /// The question.
        message: String,
    },
    /// Refuse; `message` says why and which key changes it.
    Deny {
        /// The refusal, with the fix.
        message: String,
    },
}

/// The commit and push rules of one session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GitPolicy {
    /// `git commit`.
    pub commit: Rule,
    /// `git push`.
    pub push: Rule,
}

impl Default for GitPolicy {
    /// Nothing configured: ask for both.
    fn default() -> Self {
        Self {
            commit: Rule::Ask,
            push: Rule::Ask,
        }
    }
}

/// `tool(git.commit)` / `tool(git.*)` / `tool(git.commit: …)` matches `tool`.
fn names(rule: &str, tool: &str) -> bool {
    let Some(inner) = rule
        .trim()
        .strip_prefix("tool(")
        .and_then(|r| r.strip_suffix(')'))
    else {
        return false;
    };
    let pattern = inner.split(':').next().unwrap_or(inner).trim();
    if !pattern.starts_with("git.") {
        return false;
    }
    match pattern.strip_suffix('*') {
        Some(prefix) => tool.starts_with(prefix),
        None => pattern == tool,
    }
}

impl GitPolicy {
    /// From the merged permission lists.
    #[must_use]
    pub fn from_lists(allow: &[String], ask: &[String], deny: &[String]) -> Self {
        let rule = |action: GitAction| {
            let t = action.tool();
            if deny.iter().any(|r| names(r, t)) {
                Rule::Deny
            } else if ask.iter().any(|r| names(r, t)) {
                Rule::Ask
            } else if allow.iter().any(|r| names(r, t)) {
                Rule::Allow
            } else {
                Rule::Ask
            }
        };
        Self {
            commit: rule(GitAction::Commit),
            push: rule(GitAction::Push),
        }
    }

    /// From a configuration document's `[permissions]` table (the merged
    /// value of the layers, or one file).
    #[must_use]
    pub fn from_config(config: &toml::Value) -> Self {
        let list = |key: &str| -> Vec<String> {
            config
                .get("permissions")
                .and_then(|p| p.get(key))
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        Self::from_lists(&list("allow"), &list("ask"), &list("deny"))
    }

    /// The rule for `action`.
    #[must_use]
    pub const fn rule(&self, action: GitAction) -> Rule {
        match action {
            GitAction::Commit => self.commit,
            GitAction::Push => self.push,
        }
    }

    /// The decision for one call. `target` is what the action acts on: the
    /// branch for a commit, `remote/branch` for a push.
    #[must_use]
    pub fn check(&self, action: GitAction, target: &str) -> Decision {
        let verb = action.verb();
        let tool = action.tool();
        match self.rule(action) {
            Rule::Allow => Decision::Allow {
                message: format!("{verb} to {target} (allowed by tool({tool}))"),
            },
            Rule::Ask => Decision::Ask {
                message: format!(
                    "The agent wants to {verb} to {target}. Allow it?\n  always allow: add \"tool({tool})\" to [permissions] allow"
                ),
            },
            Rule::Deny => Decision::Deny {
                message: format!(
                    "{verb} to {target} refused: tool({tool}) is denied by the permission configuration.\n  fix: remove it from [permissions] deny, or move it to ask"
                ),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn nothing_configured_asks() {
        let p = GitPolicy::from_lists(&s(&["tool(*)"]), &[], &[]);
        assert_eq!(
            p,
            GitPolicy::default(),
            "the floor tool(*) does not allow a push"
        );
    }

    #[test]
    fn deny_beats_ask_beats_allow() {
        let p = GitPolicy::from_lists(&s(&["tool(git.*)"]), &s(&["tool(git.push)"]), &s(&[]));
        assert_eq!(p.commit, Rule::Allow);
        assert_eq!(p.push, Rule::Ask);
        let p = GitPolicy::from_lists(&s(&["tool(git.push)"]), &[], &s(&["tool(git.*)"]));
        assert_eq!(p.push, Rule::Deny);
        assert_eq!(p.commit, Rule::Deny);
    }

    #[test]
    fn from_config_reads_the_permissions_table() {
        let cfg: toml::Value = toml::from_str(
            "[permissions]\nallow = [\"tool(git.commit)\"]\ndeny = [\"tool(git.push)\"]\n",
        )
        .unwrap();
        let p = GitPolicy::from_config(&cfg);
        assert!(matches!(
            p.check(GitAction::Commit, "main"),
            Decision::Allow { .. }
        ));
        match p.check(GitAction::Push, "origin/main") {
            Decision::Deny { message } => {
                assert!(message.contains("origin/main"));
                assert!(message.contains("fix:"));
            }
            other => panic!("expected deny, got {other:?}"),
        }
        match GitPolicy::default().check(GitAction::Push, "origin/feat") {
            Decision::Ask { message } => assert!(message.contains("tool(git.push)")),
            other => panic!("expected ask, got {other:?}"),
        }
    }
}
