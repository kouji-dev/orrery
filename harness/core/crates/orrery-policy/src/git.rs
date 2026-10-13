//! Whether the agent may commit, push and open a pull request (platform
//! decision 0008 §4). Pure: no I/O, so the runner, the config floor and the
//! broker's gate all word the same answer.
//!
//! Changes leave an instance by git, as on a personal computer: the agent
//! commits and pushes as the permission configuration allows. The keys are
//! the harness's ordinary permission lists, naming the git tools:
//!
//! ```toml
//! [permissions]
//! allow = ["tool(git.commit)"]
//! ask   = ["tool(git.push)", "tool(git.pr)"]
//! deny  = []
//! ```
//!
//! Evaluated like every rule: deny, then ask, then allow; first match wins.
//! Only rules that name git count here (`tool(git.commit)`, `tool(git.*)`),
//! so the built-in floor `tool(*)` does not quietly allow a push: an action
//! no rule names is **asked**. The consent prompt itself belongs to the
//! harness; this module only decides and words the message.

use serde::Serialize;

/// The actions that record changes or move them off the working tree.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GitAction {
    /// `git commit`.
    Commit,
    /// `git push`.
    Push,
    /// `gh pr create`.
    Pr,
}

impl GitAction {
    /// The tool id the rule names: `git.commit`.
    #[must_use]
    pub const fn tool(self) -> &'static str {
        match self {
            GitAction::Commit => "git.commit",
            GitAction::Push => "git.push",
            GitAction::Pr => "git.pr",
        }
    }

    /// Every action, in the order the floor lists them.
    pub const ALL: [GitAction; 3] = [GitAction::Commit, GitAction::Push, GitAction::Pr];

    /// The action a tool id names: `git.push` is [`GitAction::Push`].
    #[must_use]
    pub fn from_tool(tool: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.tool() == tool)
    }

    /// The command the tool will run, worded for a consent prompt, from the
    /// call's input. The model's own words are quoted, never interpreted.
    #[must_use]
    pub fn command(self, input: &serde_json::Value) -> String {
        let text = |k: &str| {
            input
                .get(k)
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
        };
        let quoted = |s: &str| format!("{s:?}");
        match self {
            GitAction::Commit => {
                let mut c = String::from("git commit");
                if input.get("all").and_then(|v| v.as_bool()) == Some(true) {
                    c.push_str(" -a");
                }
                c.push_str(&format!(
                    " -m {}",
                    quoted(text("message").unwrap_or("<msg>"))
                ));
                if let Some(paths) = input.get("paths").and_then(|v| v.as_array()) {
                    let list: Vec<&str> = paths.iter().filter_map(|p| p.as_str()).collect();
                    if !list.is_empty() {
                        c.push_str(" -- ");
                        c.push_str(&list.join(" "));
                    }
                }
                c
            }
            GitAction::Push => format!(
                "git push {} {}",
                text("remote").unwrap_or("origin"),
                text("branch").unwrap_or("<current branch>")
            ),
            GitAction::Pr => {
                let mut c = format!(
                    "gh pr create --title {}",
                    quoted(text("title").unwrap_or("<title>"))
                );
                if let Some(b) = text("base") {
                    c.push_str(&format!(" --base {b}"));
                }
                c.push_str(" --body …");
                c
            }
        }
    }

    /// What the action acts on, for the prompt's first line.
    #[must_use]
    pub fn target(self, input: &serde_json::Value) -> String {
        let text = |k: &str| {
            input
                .get(k)
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
        };
        match self {
            GitAction::Commit => "the current branch".to_owned(),
            GitAction::Push => format!(
                "{}/{}",
                text("remote").unwrap_or("origin"),
                text("branch").unwrap_or("<current branch>")
            ),
            GitAction::Pr => text("base").unwrap_or("the default branch").to_owned(),
        }
    }

    fn verb(self) -> &'static str {
        match self {
            GitAction::Commit => "commit",
            GitAction::Push => "push",
            GitAction::Pr => "open a pull request",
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
    /// `gh pr create`.
    pub pr: Rule,
}

impl Default for GitPolicy {
    /// Nothing configured: ask for both.
    fn default() -> Self {
        Self {
            commit: Rule::Ask,
            push: Rule::Ask,
            pr: Rule::Ask,
        }
    }
}

/// Whether a rule text names the git tool `tool`: `tool(git.commit)` / `tool(git.*)` / `tool(git.commit: …)` matches `tool`.
pub fn names(rule: &str, tool: &str) -> bool {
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
            pr: rule(GitAction::Pr),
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
            GitAction::Pr => self.pr,
        }
    }

    /// The decision for one call. `target` is what the action acts on: the
    /// branch for a commit, `remote/branch` for a push.
    #[must_use]
    pub fn check(&self, action: GitAction, target: &str) -> Decision {
        self.check_command(action, target, "")
    }

    /// [`GitPolicy::check`], the ask naming the exact `command` it will run.
    #[must_use]
    pub fn check_command(&self, action: GitAction, target: &str, command: &str) -> Decision {
        // One line: a consent bar wraps a long line, and a client is not
        // asked to lay out the reason's own line breaks.
        let run = if command.is_empty() {
            String::new()
        } else {
            format!(": `{command}`")
        };
        let verb = action.verb();
        let tool = action.tool();
        // A pull request has no "to": the target is part of the command.
        let what = if action == GitAction::Pr {
            verb.to_owned()
        } else {
            format!("{verb} to {target}")
        };
        match self.rule(action) {
            Rule::Allow => Decision::Allow {
                message: format!("{verb} to {target} (allowed by tool({tool}))"),
            },
            Rule::Ask => Decision::Ask {
                message: format!(
                    "The agent wants to {what}{run}. Allow it? · always allow: [permissions] allow = [\"tool({tool})\"]"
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
        match GitPolicy::default().check_command(
            GitAction::Push,
            "origin/feat",
            "git push origin feat",
        ) {
            Decision::Ask { message } => {
                assert!(message.contains("tool(git.push)"));
                assert!(message.contains("git push origin feat"));
            }
            other => panic!("expected ask, got {other:?}"),
        }
    }

    #[test]
    fn pr_is_a_third_action_and_commands_are_worded() {
        let p = GitPolicy::from_lists(&s(&["tool(git.pr)"]), &[], &[]);
        assert_eq!(p.pr, Rule::Allow);
        assert_eq!(p.commit, Rule::Ask);
        assert_eq!(GitAction::from_tool("git.pr"), Some(GitAction::Pr));
        assert_eq!(GitAction::from_tool("git.log"), None);
        let c = GitAction::Commit.command(&serde_json::json!({"message": "fix it", "all": true}));
        assert_eq!(c, "git commit -a -m \"fix it\"");
        assert_eq!(
            GitAction::Push.command(&serde_json::json!({"branch": "feat"})),
            "git push origin feat"
        );
        assert!(
            GitAction::Pr
                .command(&serde_json::json!({"title": "T", "base": "main"}))
                .starts_with("gh pr create --title \"T\" --base main")
        );
    }
}
