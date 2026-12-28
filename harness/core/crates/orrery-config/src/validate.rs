//! Step 4 · load and validate: agent bindings, role bindings, singleton
//! conflicts — all of it naming the file and the line.
//!
//! # Why this is not a serde error
//!
//! `unknown field \`maxIteration\`, expected one of ...` tells a person that
//! something is wrong somewhere in a tree of five merged files. The spans the
//! merge kept are what turns that into `config.toml:14`, and that is the whole
//! reason the merge does not deserialise into one struct.
//!
//! # A role bound to an agent that does not exist fails at `session.start`
//!
//! Not mid-turn, when the router first reaches for it and a run that has
//! already cost money falls over.

use crate::discover::DiscoveryManifest;
use crate::error::ConfigError;
use crate::provenance::{Origin, Provenanced};

/// The keys an `[agents.<name>]` table may set.
pub const AGENT_KEYS: [&str; 9] = [
    "use",
    "prompt",
    "model",
    "tools",
    "params",
    "budget",
    "role",
    "skills",
    "subagents",
];

/// The keys a `budget = { .. }` or a `[budget]` table may set, from
/// `orrery_proto::Budget`; `maxUsd` is dollars, `maxMicroUsd` the exact form
/// (decision 0029).
pub const BUDGET_KEYS: [&str; 5] = [
    "maxTurns",
    "maxTokens",
    "wallClockMs",
    "maxUsd",
    "maxMicroUsd",
];

/// The keys a run's `[budget]` table (bare or under a profile) may set: the
/// [`BUDGET_KEYS`], and `toolTimeoutMs`, how long one tool call may run
/// (decision 0032 §3).
pub const RUN_BUDGET_KEYS: [&str; 6] = [
    "maxTurns",
    "maxTokens",
    "wallClockMs",
    "maxUsd",
    "maxMicroUsd",
    "toolTimeoutMs",
];

/// The keys that are a share of the window.
pub const SHARE_KEYS: [&str; 6] = [
    "compaction.at",
    "instructions.share",
    "skills.indexShare",
    "tools.clearAt",
    "tools.deferAt",
    "tools.outputShare",
];

/// A share of the window outside 0 to 1 fails naming the file and the line,
/// bare or under a profile.
///
/// # Errors
///
/// [`ConfigError::Invalid`] for the first one found.
pub fn shares(values: &Provenanced) -> Result<(), ConfigError> {
    let keys = values.keys_under("profile");
    let candidates = SHARE_KEYS.iter().map(|k| (*k).to_owned()).chain(
        keys.iter()
            .filter(|k| SHARE_KEYS.iter().any(|s| k.ends_with(&format!(".{s}"))))
            .map(|k| (*k).to_owned()),
    );
    for key in candidates {
        let Some(slot) = values.winner(&key) else {
            continue;
        };
        let value = slot
            .value
            .as_float()
            .or_else(|| slot.value.as_integer().map(|n| n as f64));
        if !value.is_some_and(|v| (0.0..=1.0).contains(&v)) {
            return Err(ConfigError::Invalid {
                file: slot.origin.file.clone(),
                line: slot.origin.line,
                message: format!(
                    "`{key}` is a share of the window, from 0 to 1: `{}` is not. Write 0.1 for 10%",
                    slot.value
                ),
            });
        }
    }
    Ok(())
}

/// `[tools] repeatLimit`, bare or under a profile: `0`, or at least 2, since
/// the first time is no repeat.
///
/// # Errors
///
/// [`ConfigError::Invalid`] for the first one that is neither.
pub fn repeat_limit(values: &Provenanced) -> Result<(), ConfigError> {
    const KEY: &str = "tools.repeatLimit";
    let keys = values.keys_under("profile");
    let profiles = keys.iter().filter(|k| k.ends_with(&format!(".{KEY}")));
    for key in std::iter::once(KEY).chain(profiles.map(AsRef::as_ref)) {
        let Some(slot) = values.winner(key) else {
            continue;
        };
        let known = slot.value.as_integer().and_then(|n| u32::try_from(n).ok());
        if known.is_none_or(|n| n == 1) {
            return Err(ConfigError::Invalid {
                file: slot.origin.file.clone(),
                line: slot.origin.line,
                message: format!(
                    "`{key}` is how many times in a row the same calls may give the same results: a whole number from 2, or 0 to turn it off. `{}` is neither",
                    slot.value
                ),
            });
        }
    }
    Ok(())
}

/// A budget or a price that cannot be read: the person thinks a limit is there,
/// so the start stops instead of going on without it.
///
/// # Errors
///
/// [`ConfigError::Invalid`] for the first one found, with its file and line.
pub fn amounts(values: &Provenanced) -> Result<(), ConfigError> {
    for (path, slots) in values.entries() {
        let Some(slot) = slots.first() else {
            continue;
        };
        amount(path, &slot.value)
            .and_then(|()| {
                match price_beside(path)
                    .find(|other| !values.contains(&crate::provenance::join(other)))
                {
                    Some(other) => Err(format!(
                        "`{}` has no `{}` beside it, so this price would not count: add it",
                        crate::keys::plain(&crate::provenance::join(path)),
                        other[other.len() - 1]
                    )),
                    None => Ok(()),
                }
            })
            .map_err(|message| {
                ConfigError::invalid(&slot.origin.file, slot.origin.line, message)
            })?;
    }
    Ok(())
}

/// What a budget or a price is, past the profile or the agent it is under.
fn amount_path(path: &[String]) -> &[String] {
    match path {
        [first, _, rest @ ..] if first == "profile" || first == "agents" => rest,
        _ => path,
    }
}

/// The keys a price needs beside the one at `path`; none when it is no price.
pub(crate) fn price_beside(path: &[String]) -> impl Iterator<Item = Vec<String>> {
    let price = matches!(amount_path(path), [table, _, .., _] if table == "prices");
    PRICE_KEYS[..2].iter().filter(move |_| price).map(|needed| {
        let mut other = path.to_vec();
        *other.last_mut().expect("a price has a field") = (*needed).to_owned();
        other
    })
}

/// One key of a budget or a price, judged alone; `Ok` for every other key.
///
/// # Errors
///
/// Why it cannot be read, with the fix.
pub(crate) fn amount(path: &[String], value: &toml::Value) -> Result<(), String> {
    // A header with nothing under it says nothing.
    if value.as_table().is_some_and(toml::Table::is_empty) {
        return Ok(());
    }
    let key = || crate::keys::plain(&crate::provenance::join(path));
    let shown = || crate::keys::plain(&value.to_string());
    match amount_path(path) {
        [table] if table == "budget" || table == "prices" => Err(format!(
            "`{0}` is a table: write its keys under `[{0}]`",
            key()
        )),
        [table, field, below @ ..] if table == "budget" => {
            let known = [table.clone(), field.clone()];
            let Some(kind) = crate::keys::kind(&known).filter(|_| below.is_empty()) else {
                return Err(format!(
                    "`{}` is not a budget field: expected one of {}",
                    key(),
                    RUN_BUDGET_KEYS.join(", ")
                ));
            };
            // Counted in 32 bits: more would be dropped.
            let fits =
                field != "maxTurns" || value.as_integer().is_none_or(|n| u32::try_from(n).is_ok());
            if kind.takes(value) && fits {
                return Ok(());
            }
            let most = if fits { "" } else { " to 4294967295" };
            Err(format!(
                "`{}` takes {}{most}: `{}` is not. A limit that cannot be read would be no limit",
                key(),
                kind.words(),
                shown()
            ))
        }
        // An unquoted id with a dot in it is several parts.
        [table, rest @ ..] if table == "prices" => {
            let field = rest.last().filter(|_| rest.len() > 1);
            if !field.is_some_and(|f| PRICE_KEYS.contains(&f.as_str())) {
                return Err(format!(
                    "`{}`: a price is `[prices.\"<model>\"]` with {}, each a whole number",
                    key(),
                    PRICE_KEYS.join(", ")
                ));
            }
            if value.as_integer().is_some_and(|n| n >= 0) {
                return Ok(());
            }
            Err(format!(
                "`{}` is a whole number in millionths of a dollar: `{}` is not. For $0.50 write 500000",
                key(),
                shown()
            ))
        }
        _ => Ok(()),
    }
}

/// The keys of a `[prices."<model>"]` table; the first two are needed.
const PRICE_KEYS: [&str; 3] = ["inputPerMillion", "outputPerMillion", "cachedPerMillion"];

/// Two layers claiming the same singleton.
///
/// Not an error: the closest layer wins, which is how names resolve. But the
/// loser is **named**, because a router that silently did not take effect is
/// the kind of thing people lose an afternoon to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SingletonConflict {
    /// Which singleton: `router`, `session-store`, and so on.
    pub name: String,
    /// What claimed it and won.
    pub winner: String,
    /// Where that was written.
    pub winner_origin: Origin,
    /// What claimed it and lost.
    pub loser: String,
    /// Where that was written.
    pub loser_origin: Origin,
}

impl std::fmt::Display for SingletonConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "`{}` is claimed twice: `{}` at {} wins by layer precedence; `{}` at {} does not take effect",
            self.name, self.winner, self.winner_origin, self.loser, self.loser_origin
        )
    }
}

/// What validation had to say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Validation {
    /// Singletons more than one layer claimed.
    pub conflicts: Vec<SingletonConflict>,
    /// Things that are not errors but somebody should know about.
    pub warnings: Vec<String>,
}

impl Validation {
    /// The conflict over one singleton, if there was one.
    #[must_use]
    pub fn conflict(&self, name: &str) -> Option<&SingletonConflict> {
        self.conflicts.iter().find(|c| c.name == name)
    }
}

/// Validate the effective configuration.
///
/// # Errors
///
/// When an agent binding sets a key nothing knows about, a budget field is
/// misspelled, or a role names an agent that does not exist. Every error names
/// the file and the line it was written on.
pub fn validate(
    values: &Provenanced,
    manifest: &DiscoveryManifest,
) -> Result<Validation, ConfigError> {
    let mut out = Validation::default();
    agents(values)?;
    budget(values)?;
    windows(values)?;
    secrets(values)?;
    roles(values, manifest)?;
    out.conflicts = singletons(values);
    Ok(out)
}

/// A literal key in a layer that gets committed (decision 0003).
///
/// A workspace or project `config.toml` lives in the repository, so a key
/// written there is a key in the history. There it may only name a variable:
/// `apiKey = "$MY_KEY"`. The user layer may hold the key itself.
fn secrets(values: &Provenanced) -> Result<(), ConfigError> {
    for key in values.keys().filter(|k| crate::explain::is_secret_key(k)) {
        for slot in values.all(key) {
            let committed = matches!(
                slot.origin.layer,
                orrery_proto::Layer::Workspace | orrery_proto::Layer::Project
            );
            let literal = slot
                .value
                .as_str()
                .is_some_and(|v| !v.trim().starts_with('$'));
            if committed && literal {
                return Err(ConfigError::invalid(
                    &slot.origin.file,
                    slot.origin.line,
                    format!(
                        "`{key}` holds a key in a workspace file, which gets committed. \
                         Write the name of a variable instead (`\"$MY_KEY\"`), \
                         or move the key to your user config (~/.orrery/config.toml)"
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// The `[budget]` table's keys, bare or under a profile (decision 0029): a
/// misspelt one fails with its file, its line and the keys there are.
fn budget(values: &Provenanced) -> Result<(), ConfigError> {
    for key in values.keys() {
        let parts: Vec<&str> = key.split('.').collect();
        let field = match parts.as_slice() {
            ["budget", field] | ["profile", _, "budget", field] => *field,
            _ => continue,
        };
        if RUN_BUDGET_KEYS.contains(&field) {
            continue;
        }
        let Some(slot) = values.winner(key) else {
            continue;
        };
        return Err(ConfigError::invalid(
            &slot.origin.file,
            slot.origin.line,
            format!(
                "`{}` is not a budget field: expected one of {}",
                crate::keys::plain(field),
                RUN_BUDGET_KEYS.join(", ")
            ),
        ));
    }
    Ok(())
}

/// `[windows."<model>"] tokens = N` (decision 0070), bare or under a
/// profile: anything else in the table, or a `tokens` that is not a positive
/// integer, fails with the key, its file and its line.
fn windows(values: &Provenanced) -> Result<(), ConfigError> {
    for key in values.keys() {
        let rest = match key.split_once('.') {
            Some(("windows", rest)) => rest,
            Some(("profile", tail)) => match tail.split_once('.') {
                Some((_, inner)) => match inner.strip_prefix("windows.") {
                    Some(rest) => rest,
                    None => continue,
                },
                None => continue,
            },
            _ => continue,
        };
        let Some(slot) = values.winner(key) else {
            continue;
        };
        let ok = rest
            .rsplit_once('.')
            .is_some_and(|(_, field)| field == "tokens")
            && slot.value.as_integer().is_some_and(|n| n > 0);
        if !ok {
            return Err(ConfigError::invalid(
                &slot.origin.file,
                slot.origin.line,
                format!(
                    "`{key}`: a window is `[windows.\"<model>\"] tokens = N`, N a positive whole number of tokens"
                ),
            ));
        }
    }
    Ok(())
}

/// Every agent binding's keys, and its budget's.
fn agents(values: &Provenanced) -> Result<(), ConfigError> {
    for key in values.keys_under("agents") {
        let Some(slot) = values.winner(key) else {
            continue;
        };
        let parts: Vec<&str> = key.split('.').collect();
        // agents.<name>.<field>[.<sub>...]
        let (Some(field), Some(agent)) = (parts.get(2), parts.get(1)) else {
            continue;
        };
        if !AGENT_KEYS.contains(field) {
            return Err(ConfigError::invalid(
                &slot.origin.file,
                slot.origin.line,
                format!(
                    "`{field}` is not something an agent binding sets on `{agent}`: expected one of {}",
                    AGENT_KEYS.join(", ")
                ),
            ));
        }
        if *field == "budget"
            && let Some(sub) = parts.get(3)
            && !BUDGET_KEYS.contains(sub)
        {
            return Err(ConfigError::invalid(
                &slot.origin.file,
                slot.origin.line,
                format!(
                    "`{sub}` is not a budget field: expected one of {}",
                    BUDGET_KEYS.join(", ")
                ),
            ));
        }
    }

    // A `params` table is checked against the parameters the agent it `use`s
    // declares, when that agent is defined here. A typo'd parameter is the
    // commonest of these and the one the plan names.
    for agent in agent_names(values) {
        let Some(target) = values.str(&format!("agents.{agent}.use")) else {
            continue;
        };
        let target = target.rsplit('.').next().unwrap_or(target);
        let declared: Vec<String> = param_names(values, target);
        if declared.is_empty() {
            continue;
        }
        for (name, origin) in params_of(values, &agent) {
            if !declared.contains(&name) {
                return Err(ConfigError::invalid(
                    &origin.file,
                    origin.line,
                    format!(
                        "`{name}` is not a parameter of `{target}`: expected one of {}",
                        declared.join(", ")
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn agent_names(values: &Provenanced) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in values.keys_under("agents") {
        if let Some(name) = key.split('.').nth(1) {
            if !out.iter().any(|n| n == name) {
                out.push(name.to_owned());
            }
        }
    }
    out
}

fn param_names(values: &Provenanced, agent: &str) -> Vec<String> {
    values
        .keys_under(&format!("agents.{agent}.params"))
        .into_iter()
        .filter_map(|k| k.split('.').nth(3).map(str::to_owned))
        .collect()
}

fn params_of(values: &Provenanced, agent: &str) -> Vec<(String, Origin)> {
    values
        .keys_under(&format!("agents.{agent}.params"))
        .into_iter()
        .filter_map(|k| {
            let name = k.split('.').nth(3)?.to_owned();
            let origin = values.winner(k)?.origin.clone();
            Some((name, origin))
        })
        .collect()
}

/// Every `[roles]` binding names an agent that exists.
fn roles(values: &Provenanced, manifest: &DiscoveryManifest) -> Result<(), ConfigError> {
    let defined = agent_names(values);
    for key in values.keys_under("roles") {
        let Some(slot) = values.winner(key) else {
            continue;
        };
        let Some(bound) = slot.value.as_str() else {
            continue;
        };
        let role = key.split('.').nth(1).unwrap_or(key);
        let short = bound.rsplit('.').next().unwrap_or(bound);
        let known = defined.iter().any(|a| a == bound || a == short)
            || manifest
                .extensions
                .iter()
                .any(|e| e.name == bound || bound.starts_with(&format!("{}.", e.name)));
        if !known {
            return Err(ConfigError::invalid(
                &slot.origin.file,
                slot.origin.line,
                format!(
                    "the `{role}` role is bound to `{bound}`, and no agent by that name is defined"
                ),
            ));
        }
    }
    Ok(())
}

/// Every singleton more than one layer claimed.
fn singletons(values: &Provenanced) -> Vec<SingletonConflict> {
    let mut out = Vec::new();
    for key in values.keys_under("singleton") {
        let Some(winner) = values.winner(key) else {
            continue;
        };
        let name = key.split('.').nth(1).unwrap_or(key).to_owned();
        for loser in values.shadowed(key) {
            out.push(SingletonConflict {
                name: name.clone(),
                winner: winner.value.as_str().unwrap_or_default().to_owned(),
                winner_origin: winner.origin.clone(),
                loser: loser.value.as_str().unwrap_or_default().to_owned(),
                loser_origin: loser.origin.clone(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_proto::Layer;

    use crate::layer::LayerFile;

    fn values(files: &[LayerFile]) -> Provenanced {
        crate::merge::merge(files)
            .expect("the fixture parses")
            .values
    }

    /// A file whose interesting line is line 14.
    const TYPO: &str = r#"# 1
# 2
# 3
model = "claude-sonnet-5"
# 5
# 6
# 7
# 8
# 9
# 10
[agents.planner]
use = "myteam.architect"
model = "claude-sonnet-5"
paramz = { maxIterations = 2 }
"#;

    #[test]
    fn unknown_param_names_the_file_and_line() {
        let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", TYPO)]);
        let err = validate(&vals, &DiscoveryManifest::default()).expect_err("it fails at load");
        assert_eq!(err.file().unwrap().to_string_lossy(), "config.toml");
        assert_eq!(err.line(), Some(14), "{err}");
        assert!(err.to_string().starts_with("config.toml:14:"), "{err}");
        assert!(err.to_string().contains("paramz"), "{err}");
    }

    /// Decision 0109 §8: a provider's `headers` and `query` follow `apiKey`.
    #[test]
    fn a_literal_header_or_query_is_refused_in_a_workspace_file() {
        for table in ["headers", "query"] {
            for head in [
                "[providers.work.",
                "[provider.",
                "[profile.p.providers.work.",
            ] {
                let literal = format!("{head}{table}]\n\"X-Key\" = \"s3cret\"\n");
                let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", &literal)]);
                let err = validate(&vals, &DiscoveryManifest::default())
                    .expect_err(&literal)
                    .to_string();
                assert!(err.contains("X-Key") && err.contains("$MY_KEY"), "{err}");
                assert!(!err.contains("s3cret"), "never echo it: {err}");

                let vals = values(&[LayerFile::new(Layer::User, "config.toml", &literal)]);
                assert!(
                    validate(&vals, &DiscoveryManifest::default()).is_ok(),
                    "{literal}"
                );

                let var = format!("{head}{table}]\n\"X-Key\" = \"$MY_KEY\"\n");
                let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", &var)]);
                assert!(
                    validate(&vals, &DiscoveryManifest::default()).is_ok(),
                    "{var}"
                );
            }
        }
    }

    #[test]
    fn a_literal_key_is_refused_in_a_workspace_file_and_allowed_in_the_user_layer() {
        let literal = "[providers.vendorco]\nmodel = \"m\"\napiKey = \"sk-secret\"\n";
        let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", literal)]);
        let err = validate(&vals, &DiscoveryManifest::default()).expect_err("refused");
        assert_eq!(err.line(), Some(3), "{err}");
        assert!(
            err.to_string().contains("$MY_KEY"),
            "the fix is in the message: {err}"
        );
        assert!(
            !err.to_string().contains("sk-secret"),
            "never echo the key: {err}"
        );

        let var = "[providers.vendorco]\napiKey = \"$VENDORCO_KEY\"\n";
        let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", var)]);
        assert!(
            validate(&vals, &DiscoveryManifest::default()).is_ok(),
            "a variable's name is fine"
        );

        let vals = values(&[LayerFile::new(Layer::User, "config.toml", literal)]);
        assert!(
            validate(&vals, &DiscoveryManifest::default()).is_ok(),
            "the user layer may hold it"
        );
    }

    /// Decision 0070: a bad `[windows]` value fails at load, naming the key.
    #[test]
    fn a_bad_window_names_the_key() {
        for text in [
            "[windows.\"claude-haiku-5-5\"]
tokens = \"1M\"
",
            "[windows.\"claude-haiku-5-5\"]
tokens = 0
",
            "[windows.\"claude-haiku-5-5\"]
tokenz = 1000
",
            "[profile.p.windows.m]
tokens = -1
",
        ] {
            let vals = values(&[LayerFile::new(Layer::User, "config.toml", text)]);
            let err = validate(&vals, &DiscoveryManifest::default()).expect_err(text);
            assert!(err.to_string().contains("windows."), "{err}");
            assert_eq!(err.line(), Some(2), "{err}");
        }
        let good = "[windows.\"claude-*\"]
tokens = 200000
";
        let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", good)]);
        assert!(validate(&vals, &DiscoveryManifest::default()).is_ok());
    }

    #[test]
    fn unknown_budget_field_names_the_file_and_line() {
        let text =
            "[agents.reviewer]\nprompt = \"review\"\nbudget = { maxTurns = 4, maxTokns = 60000 }\n";
        let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", text)]);
        let err = validate(&vals, &DiscoveryManifest::default()).expect_err("it fails at load");
        assert_eq!(err.line(), Some(3), "{err}");
        assert!(err.to_string().contains("maxTokns"), "{err}");
    }

    /// Decision 0029: `[budget] maxUsd` is a key; a typo in the table fails
    /// at load with the file, the line and the keys there are.
    #[test]
    fn the_budget_table_takes_max_usd_and_names_a_typo() {
        let ok = "[budget]
maxTurns = 40
maxUsd = 3.5
";
        let vals = values(&[LayerFile::new(Layer::User, "config.toml", ok)]);
        assert!(validate(&vals, &DiscoveryManifest::default()).is_ok());

        let typo = "[budget]
maxTurns = 40
maxUSD = 3.5
";
        let vals = values(&[LayerFile::new(Layer::User, "config.toml", typo)]);
        let err = validate(&vals, &DiscoveryManifest::default()).expect_err("it fails at load");
        assert_eq!(err.line(), Some(3), "{err}");
        let said = err.to_string();
        assert!(
            said.contains("maxUSD") && said.contains("maxUsd, maxMicroUsd"),
            "{said}"
        );

        let profiled = "[profile.ci.budget]
maxTurn = 4
";
        let vals = values(&[LayerFile::new(Layer::User, "config.toml", profiled)]);
        let err = validate(&vals, &DiscoveryManifest::default()).expect_err("under a profile too");
        assert!(err.to_string().contains("maxTurn"), "{err}");
    }

    /// Decision 0032 §3: `[budget] toolTimeoutMs` is a key; a misspelt one
    /// names its file, its line and the key it meant.
    #[test]
    fn the_budget_table_takes_tool_timeout_ms_and_names_a_typo() {
        let ok = "[budget]\ntoolTimeoutMs = 600000\n";
        let vals = values(&[LayerFile::new(Layer::User, "config.toml", ok)]);
        assert!(validate(&vals, &DiscoveryManifest::default()).is_ok());

        let typo = "[budget]\nmaxTurns = 40\ntoolTimeoutMS = 600000\n";
        let vals = values(&[LayerFile::new(Layer::User, "config.toml", typo)]);
        let err = validate(&vals, &DiscoveryManifest::default()).expect_err("it fails at load");
        assert_eq!(err.line(), Some(3), "{err}");
        let said = err.to_string();
        assert!(said.contains("config.toml"), "the file: {said}");
        assert!(
            said.contains("toolTimeoutMS") && said.contains("toolTimeoutMs"),
            "{said}"
        );
    }

    #[test]
    fn a_typod_parameter_of_a_used_agent_is_caught() {
        let text = concat!(
            "[agents.architect]\n",
            "prompt = \"plan\"\n",
            "params = { maxIterations = 1, depth = 1 }\n",
            "\n",
            "[agents.planner]\n",
            "use = \"architect\"\n",
            "params = { maxIteration = 2 }\n",
        );
        let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", text)]);
        let err = validate(&vals, &DiscoveryManifest::default()).expect_err("it fails at load");
        assert_eq!(err.line(), Some(7), "{err}");
        assert!(err.to_string().contains("maxIteration"), "{err}");
        assert!(
            err.to_string().contains("maxIterations"),
            "it says what was expected: {err}"
        );
    }

    #[test]
    fn missing_role_binding_fails_at_session_start() {
        let text = "[agents.planner]\nprompt = \"plan\"\n\n[roles]\nplanner = \"planner\"\nrouter = \"chooser\"\n";
        let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", text)]);
        let err = validate(&vals, &DiscoveryManifest::default()).expect_err("it fails at load");
        assert_eq!(err.line(), Some(6), "{err}");
        assert!(err.to_string().contains("chooser"), "{err}");

        // And the same file with the agent defined passes.
        let ok = "[agents.planner]\nprompt = \"plan\"\n[agents.chooser]\nprompt = \"route\"\n[roles]\nrouter = \"chooser\"\n";
        let vals = values(&[LayerFile::new(Layer::Workspace, "config.toml", ok)]);
        validate(&vals, &DiscoveryManifest::default()).expect("it loads");
    }

    #[test]
    fn singleton_conflict_is_reported() {
        let vals = values(&[
            LayerFile::new(
                Layer::User,
                "user.toml",
                "[singleton]\nrouter = \"cheapest\"\n",
            ),
            LayerFile::new(
                Layer::Project,
                "project.toml",
                "[singleton]\nrouter = \"round-robin\"\n",
            ),
        ]);
        let report = validate(&vals, &DiscoveryManifest::default()).expect("it loads");
        let conflict = report.conflict("router").expect("reported");
        assert_eq!(conflict.winner, "round-robin", "the closest layer wins");
        assert_eq!(conflict.winner_origin.layer, Layer::Project);
        assert_eq!(conflict.loser, "cheapest", "and the loser is named");
        assert_eq!(conflict.loser_origin.layer, Layer::User);
        assert!(conflict.to_string().contains("does not take effect"));
    }

    /// Decision 0201 §4: one is no repeat, and a word does not turn it off.
    #[test]
    fn a_repeat_limit_is_zero_or_at_least_two() {
        for (value, fits) in [
            ("0", true),
            ("2", true),
            ("1", false),
            ("-1", false),
            ("\"off\"", false),
        ] {
            for table in ["tools", "profile.p.tools"] {
                let text = format!("[{table}]\nrepeatLimit = {value}\n");
                let vals = values(&[LayerFile::new(Layer::User, "config.toml", &text)]);
                let checked = repeat_limit(&vals);
                assert_eq!(checked.is_ok(), fits, "{text}");
                if let Err(e) = checked {
                    assert_eq!(e.line(), Some(2), "{e}");
                }
            }
        }
    }
}
