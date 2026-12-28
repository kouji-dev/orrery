//! The per-action form of `[permissions]`: one key per thing a person
//! decides about, `"allow"`, `"ask"` or `"deny"` (platform decision 0008, the
//! web app's settings and the mockups).
//!
//! ```toml
//! [permissions]
//! shell = "ask"       # tool(builtin.bash); "allow" also adds spawn(*)
//!                     # "listed": only the commands an `allow` names
//! network = "allow"   # net(domain: *)
//! commit = "allow"    # tool(git.commit)
//! push = "deny"       # tool(git.push)
//! pr = "ask"          # tool(git.pr)
//! ```
//!
//! It is sugar for the lists, never a second engine: each key adds its rule
//! to the list it names, beside whatever `allow` / `ask` / `deny` say, so the
//! two forms mix in one file and across layers.

/// Every action key, and the rule it stands for.
pub const ACTIONS: &[(&str, &str)] = &[
    ("shell", "tool(builtin.bash)"),
    ("network", "net(domain: *)"),
    ("commit", "tool(git.commit)"),
    ("push", "tool(git.push)"),
    ("pr", "tool(git.pr)"),
];

/// The rule an action key adds beside its own, in the same list: `shell =
/// "allow"` allows the commands too, which the floor otherwise asks about.
/// Only for `allow`: a shell `ask` or `deny` must not reach git's or a task's
/// commands.
#[must_use]
pub fn also(action: &str, list: &str) -> Option<&'static str> {
    (action == "shell" && list == "allow").then_some("spawn(*)")
}

/// Whether `action = value` says that only the commands an `allow` names may
/// run: `shell = "listed"` (decision 0202 §3). It is no rule of its own: it
/// takes the built-in ask for the other commands away.
#[must_use]
pub fn closes_commands(action: &str, value: &str) -> bool {
    action == "shell" && value == "listed"
}

/// The values an action key takes.
pub const VALUES: &[&str] = &["allow", "ask", "deny"];

/// The rule an action key stands for.
#[must_use]
pub fn rule_for(action: &str) -> Option<&'static str> {
    ACTIONS.iter().find(|(a, _)| *a == action).map(|(_, r)| *r)
}

/// One action key and its value, as `(list, rule)`: `("ask",
/// "tool(builtin.bash)")`.
///
/// # Errors
///
/// An unknown action or value, in words that name what is accepted.
pub fn expand_one(action: &str, value: &str) -> Result<(&'static str, &'static str), String> {
    let Some(rule) = rule_for(action) else {
        return Err(format!(
            "`permissions.{action}` is not an action: use one of {}, or the lists `allow`, `ask`, `deny`",
            ACTIONS
                .iter()
                .map(|(a, _)| *a)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    };
    let Some(list) = VALUES.iter().find(|v| **v == value) else {
        return Err(format!(
            "`permissions.{action}` takes \"allow\", \"ask\" or \"deny\"{}, not \"{value}\"",
            if action == "shell" {
                ", or \"listed\" for only the commands your rules name"
            } else {
                ""
            }
        ));
    };
    Ok((list, rule))
}

/// Every action key of a `[permissions]` table (string values only; tables
/// are subjects, arrays are the lists), as `(list, rule)`.
///
/// # Errors
///
/// As [`expand_one`].
pub fn expand(permissions: &toml::Value) -> Result<Vec<(&'static str, &'static str)>, String> {
    let Some(table) = permissions.as_table() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (k, v) in table.iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s))) {
        if closes_commands(k, v) {
            continue;
        }
        let (list, rule) = expand_one(k, v)?;
        out.push((list, rule));
        out.extend(also(k, list).map(|extra| (list, extra)));
    }
    Ok(out)
}

/// A `[permissions]` list with the action keys that name it added: what
/// `allow`, `ask` or `deny` says once the per-action form is read too.
#[must_use]
pub fn list_with_actions(permissions: Option<&toml::Value>, list: &str) -> Vec<String> {
    let Some(p) = permissions else {
        return Vec::new();
    };
    let mut out: Vec<String> = p
        .get(list)
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    for (l, rule) in expand(p).unwrap_or_default() {
        if l == list {
            out.push(rule.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_keys_are_rules_in_the_lists() {
        let p: toml::Value = toml::from_str(
            "allow = [\"read(./**)\"]\nshell = \"ask\"\npush = \"deny\"\ncommit = \"allow\"\n",
        )
        .unwrap();
        assert_eq!(
            list_with_actions(Some(&p), "allow"),
            ["read(./**)", "tool(git.commit)"]
        );
        assert_eq!(list_with_actions(Some(&p), "ask"), ["tool(builtin.bash)"]);
        assert_eq!(list_with_actions(Some(&p), "deny"), ["tool(git.push)"]);
    }

    /// Found running the web app against the stack: it writes
    /// `permissions.shell = "ask"`, which the lists' parser refused as a
    /// subject, so the whole file failed to load.
    #[test]
    fn a_config_file_with_action_keys_loads_into_rules() {
        let text = "[permissions]
allow = [\"read(./**)\"]
shell = \"ask\"
push = \"deny\"

[permissions.\"agent:critic\"]
deny = [\"write(./**)\"]
";
        let loaded =
            crate::parse::load_toml(text, "config.toml", orrery_proto::Layer::User, false).unwrap();
        let texts: Vec<(String, String)> = loaded
            .rules
            .iter()
            .map(|r| (format!("{:?}", r.list), r.text.clone()))
            .collect();
        assert!(
            texts.contains(&("Ask".into(), "tool(builtin.bash)".into())),
            "{texts:?}"
        );
        assert!(
            texts.contains(&("Deny".into(), "tool(git.push)".into())),
            "{texts:?}"
        );
        assert!(
            texts.contains(&("Allow".into(), "read(./**)".into())),
            "{texts:?}"
        );
        assert_eq!(texts.len(), 4, "the subject table still loads: {texts:?}");
        let bad = crate::parse::load_toml(
            "[permissions]
docker = \"ask\"
",
            "c.toml",
            orrery_proto::Layer::User,
            false,
        )
        .unwrap_err()
        .to_string();
        assert!(bad.contains("not an action"), "{bad}");
        let git = crate::git::GitPolicy::from_config(&toml::from_str(text).unwrap());
        assert_eq!(
            format!("{:?}", git.rule(crate::git::GitAction::Push)),
            format!("{:?}", crate::git::Rule::Deny)
        );
    }

    #[test]
    fn shell_allow_allows_the_commands_too() {
        let p: toml::Value = toml::from_str("shell = \"allow\"\n").unwrap();
        assert_eq!(
            list_with_actions(Some(&p), "allow"),
            ["tool(builtin.bash)", "spawn(*)"]
        );
        for value in ["ask", "deny"] {
            let p: toml::Value = toml::from_str(&format!("shell = \"{value}\"\n")).unwrap();
            assert_eq!(list_with_actions(Some(&p), value), ["tool(builtin.bash)"]);
        }
        let loaded = crate::parse::load_toml(
            "[permissions]\nshell = \"allow\"\n",
            "config.toml",
            orrery_proto::Layer::User,
            false,
        )
        .unwrap();
        assert!(
            loaded.rules.iter().any(|r| r.text == "spawn(*)"),
            "the loaded rules carry it"
        );
    }

    #[test]
    fn a_wrong_key_or_value_says_what_is_accepted() {
        let e = expand_one("docker", "ask").unwrap_err();
        assert!(e.contains("shell, network, commit, push, pr"), "{e}");
        let e = expand_one("shell", "sometimes").unwrap_err();
        assert!(e.contains("\"allow\", \"ask\" or \"deny\""), "{e}");
    }
}
