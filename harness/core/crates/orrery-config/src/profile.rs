//! Profiles: a named composition of everything the runtime assembles.
//!
//! This is what makes "configure your own harness" concrete. One binary, two
//! profiles, two measurably different agents: a different model, a different
//! visible tool set, a different answer to "may I write" and a different answer
//! to "is there anybody there to ask".
//!
//! # The permission shorthands
//!
//! Open question 4, decided: **a small, documented, closed set**, because
//! §4.9's own example uses one and a shorthand nobody can enumerate is worse
//! than no shorthand at all. Exactly five keys, each expanding to one rule in
//! the real grammar:
//!
//! | Shorthand | `false` expands to | `true` expands to |
//! |---|---|---|
//! | `read`  | `deny = ["read(./**)"]`    | `allow = ["read(./**)"]` |
//! | `write` | `deny = ["write(./**)"]`   | `allow = ["write(./**)"]` |
//! | `net`   | `deny = ["net(domain: *)"]`| `allow = ["net(domain: *)"]` |
//! | `spawn` | `deny = ["spawn(*)"]`      | `allow = ["spawn(*)"]` |
//! | `creds` | `deny = ["creds(*)"]`      | `allow = ["creds(*)"]` |
//!
//! Anything else is a load error naming the file and the line. Nothing here can
//! carve an exception out of a deny: a shorthand `true` is an `allow`, and the
//! deny list is walked first, from every layer.

use std::collections::BTreeMap;
use std::path::Path;

use orrery_policy::{ConsentMode, PolicyEngine, ResolvedRules, Rule, RuleList, Source};
use orrery_proto::{Aspect, Budget, Layer, Subject};

use crate::error::ConfigError;
use crate::layer::LayerFile;
use crate::provenance::{Origin, Provenanced};

/// The five shorthand keys, and the rule each expands to.
pub const SHORTHANDS: [(&str, Aspect, &str); 5] = [
    ("read", Aspect::Read, "read(./**)"),
    ("write", Aspect::Write, "write(./**)"),
    ("net", Aspect::Net, "net(domain: *)"),
    ("spawn", Aspect::Spawn, "spawn(*)"),
    ("creds", Aspect::Creds, "creds(*)"),
];

/// One `permissions = { .. }` entry in a profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shorthand {
    /// Which of the five.
    pub key: String,
    /// Whether it was set to `true` — an allow — or `false` — a deny.
    pub allowed: bool,
    /// Where it was written.
    pub origin: Origin,
}

impl Shorthand {
    /// The rule it expands to, carrying where it was written.
    ///
    /// The source matters: `permissions explain` names the file and the line
    /// behind a verdict, and a shorthand that dropped its origin reported an
    /// empty file on line 0 — a rule from nowhere. When the origin has no file
    /// of its own the profile is named instead, because a profile is a real
    /// place a person can go and edit.
    #[must_use]
    pub fn rule_in(&self, profile: &str) -> Rule {
        let mut rule = self.rule();
        rule.source = if self.origin.file.as_os_str().is_empty() {
            Source::new(format!("<profile: {profile}>"), 0)
        } else {
            Source::new(&self.origin.file, self.origin.line)
        };
        rule
    }

    /// The rule it expands to.
    #[must_use]
    pub fn rule(&self) -> Rule {
        let (_, aspect, text) = SHORTHANDS
            .iter()
            .find(|(k, _, _)| *k == self.key)
            .copied()
            .expect("a shorthand is only built for a known key");
        let list = if self.allowed {
            RuleList::Allow
        } else {
            RuleList::Deny
        };
        Rule::new(list, self.origin.layer, Subject::Agent, aspect, text)
    }
}

/// One `[agents.<name>]` binding.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgentDef {
    /// Its name.
    pub name: String,
    /// The agent it composes, when it composes one.
    pub uses: Option<String>,
    /// Its prompt, when it carries one.
    pub prompt: Option<String>,
    /// Its model.
    pub model: Option<String>,
    /// Its visible tool set.
    pub tools: Vec<String>,
    /// Its parameters, as written.
    pub params: BTreeMap<String, toml::Value>,
    /// What it may spend.
    pub budget: Option<Budget>,
}

/// The profile a run without `--profile` uses (decision 0060 §3): empty
/// unless `[profile.default]` gives it content.
pub const DEFAULT_PROFILE: &str = "default";

/// `[profiles] default = "<name>"`: the profile a run without `--profile`
/// uses (decision 0061). `/profile use` writes it in the user layer.
pub const PROFILES_DEFAULT_KEY: &str = "profiles.default";

/// A named composition of everything the runtime assembles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    /// Its name: [`DEFAULT_PROFILE`] when none was asked for.
    pub name: String,
    /// The model it runs.
    pub model: Option<String>,
    /// The extensions it loads.
    pub extensions: Vec<String>,
    /// The interceptors it installs.
    pub interceptors: Vec<String>,
    /// The sub-agents it may spawn.
    pub subagents: Vec<String>,
    /// The skills it offers.
    pub skills: Vec<String>,
    /// The permission shorthands it sets.
    pub permissions: Vec<Shorthand>,
    /// What an `ask` verdict does.
    pub consent: ConsentMode,
    /// Where the audit stream goes.
    pub audit_sink: Option<String>,
    /// `env = { NAME = "$VAR" }` (decision 0060 §1), as written: a `$VAR`
    /// reference, or a literal from the user layer.
    pub env: BTreeMap<String, String>,
    /// Every agent binding, which is session-wide rather than per profile.
    pub agents: BTreeMap<String, AgentDef>,
    /// Every role binding.
    pub roles: BTreeMap<String, String>,
}

/// A profile, assembled: what the kernel is built from.
///
/// The visible tool set, the model, the rules and the consent mode together are
/// what "two profiles produce measurably different agents from one binary"
/// means, and each one is asserted in `tests/profile.rs`.
#[derive(Debug)]
pub struct Assembled {
    /// The profile it came from.
    pub profile: Profile,
    /// The model to run.
    pub model: Option<String>,
    /// The visible tool set. A tool not named here is not offered at all.
    pub tools: Vec<String>,
    /// What an `ask` does.
    pub consent: ConsentMode,
    /// The rules, compiled, with the profile's shorthands folded in.
    pub engine: PolicyEngine,
}

/// Read the profile a context asked for, plus the session-wide agent and role
/// bindings.
///
/// # Errors
///
/// When the named profile is not defined — a
/// [`ConfigError::NoSuchProfile`], which names no file because there is none
/// to name — or when a permission shorthand is not one of the five, which does
/// name the file and the line it was written on.
pub fn select(values: &Provenanced, name: Option<&str>) -> Result<Profile, ConfigError> {
    check_env(values)?;
    // `--profile`, then `[profiles] default`, then `default` (decision 0061).
    let name = name
        .or_else(|| values.str(PROFILES_DEFAULT_KEY))
        .unwrap_or(DEFAULT_PROFILE);
    let mut profile = Profile {
        name: name.to_owned(),
        agents: agents(values),
        roles: roles(values),
        ..Profile::default()
    };

    let prefix = format!("profile.{name}");
    if values.keys_under(&prefix).is_empty() {
        // `default` exists whether or not a layer writes it.
        if name == DEFAULT_PROFILE {
            return Ok(profile);
        }
        return Err(ConfigError::NoSuchProfile {
            name: name.to_owned(),
            advice: advice_for(values, name),
        });
    }

    profile.model = values.str(&format!("{prefix}.model")).map(str::to_owned);
    profile.extensions = values.strings(&format!("{prefix}.extensions"));
    profile.interceptors = values.strings(&format!("{prefix}.interceptors"));
    profile.subagents = values.strings(&format!("{prefix}.subagents"));
    profile.skills = values.strings(&format!("{prefix}.skills"));
    profile.audit_sink = values
        .str(&format!("{prefix}.audit.sink"))
        .map(str::to_owned);
    profile.consent = consent_of(values, Some(name)).unwrap_or_default();
    let env = format!("{prefix}.env");
    for key in values.keys_under(&env) {
        if let (Some(var), Some(value)) = (key.strip_prefix(&format!("{env}.")), values.str(key)) {
            profile.env.insert(var.to_owned(), value.to_owned());
        }
    }

    let perms = format!("{prefix}.permissions");
    for key in values.keys_under(&perms) {
        let Some(slot) = values.winner(key) else {
            continue;
        };
        let short = key.rsplit('.').next().unwrap_or(key).to_owned();
        if !SHORTHANDS.iter().any(|(k, _, _)| *k == short) {
            return Err(ConfigError::invalid(
                &slot.origin.file,
                slot.origin.line,
                format!(
                    "`{short}` is not a permission shorthand: expected one of {}, or write a real rule in `[permissions]`",
                    SHORTHANDS
                        .iter()
                        .map(|(k, _, _)| *k)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
        let Some(allowed) = slot.value.as_bool() else {
            return Err(ConfigError::invalid(
                &slot.origin.file,
                slot.origin.line,
                format!("`{short}` is a shorthand and takes `true` or `false`"),
            ));
        };
        profile.permissions.push(Shorthand {
            key: short,
            allowed,
            origin: slot.origin.clone(),
        });
    }

    Ok(profile)
}

impl Profile {
    /// The variables its `env` sets, resolved against `lookup` (the process
    /// environment): the process wins, a `$VAR` takes `VAR`'s value, and a
    /// reference to an unset variable sets nothing.
    #[must_use]
    pub fn env_vars(&self, lookup: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
        self.env
            .iter()
            .filter(|(name, _)| lookup(name).is_none())
            .filter_map(|(name, written)| {
                let value = match reference(written) {
                    Some(var) => lookup(var)?,
                    None => written.clone(),
                };
                Some((name.clone(), value))
            })
            .collect()
    }

    /// Whether the MCP server `name` runs under it (decision 0060 §2): a
    /// profile naming no `mcp.*` extension runs every declared server; one
    /// naming any runs only those.
    #[must_use]
    pub fn admits_mcp(&self, name: &str) -> bool {
        let named: Vec<&str> = self
            .extensions
            .iter()
            .filter_map(|e| e.strip_prefix("mcp."))
            .collect();
        named.is_empty() || named.contains(&name)
    }
}

/// `VAR` when `written` is a `$VAR` (or `${VAR}`) reference.
#[must_use]
pub fn reference(written: &str) -> Option<&str> {
    written
        .trim()
        .strip_prefix('$')
        .map(|v| v.trim_matches(|c| c == '{' || c == '}'))
}

/// The profiles the layers define, `default` first whether or not one does.
#[must_use]
pub fn names(values: &Provenanced) -> Vec<String> {
    let mut out = vec![DEFAULT_PROFILE.to_owned()];
    for key in values.keys_under("profile") {
        if let Some(name) = key.split('.').nth(1)
            && !out.iter().any(|n| n == name)
        {
            out.push(name.to_owned());
        }
    }
    out
}

/// `profile.<name>.env.<VAR>`: a value that may be a secret.
#[must_use]
pub fn is_env_key(key: &str) -> bool {
    let parts: Vec<&str> = key.split('.').collect();
    parts.len() == 4 && parts[0] == "profile" && parts[2] == "env"
}

/// A literal `env` value outside the user layer (decisions 0003, 0060 §1):
/// any other layer is a file somebody else reads or commits.
///
/// # Errors
///
/// [`ConfigError::Invalid`] naming the file and the line.
pub fn check_env(values: &Provenanced) -> Result<(), ConfigError> {
    for key in values.keys_under("profile") {
        if !is_env_key(key) {
            continue;
        }
        for slot in values.all(key) {
            let literal = slot.value.as_str().is_some_and(|v| reference(v).is_none());
            if literal && slot.origin.layer != Layer::User {
                return Err(ConfigError::invalid(
                    &slot.origin.file,
                    slot.origin.line,
                    format!(
                        "`{key}` holds a value in the {} layer: write the name of a variable \
                         (`\"$VAR\"`), or move the value to your user config (~/.orrery/config.toml)",
                        format!("{:?}", slot.origin.layer).to_lowercase()
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Build the kernel's inputs from a profile and the layers in force.
///
/// # Errors
///
/// When a rule does not parse or a pattern does not compile.
pub fn assemble(
    profile: &Profile,
    root: &Path,
    layers: &[LayerFile],
) -> Result<Assembled, ConfigError> {
    let rules = rules(profile, root, layers)?;

    let tools = profile
        .extensions
        .iter()
        .map(|e| format!("{e}.*"))
        .collect();

    Ok(Assembled {
        profile: profile.clone(),
        model: profile.model.clone(),
        tools,
        consent: profile.consent,
        engine: PolicyEngine::new(rules).with_consent(profile.consent),
    })
}

/// The rules in force: every layer, plus the profile's shorthands.
///
/// The one place those two are combined. `permissions explain` prints what this
/// returns and the kernel dispatches through it, so an explanation cannot
/// describe a rule set the run does not have.
///
/// The built-in floor ([`crate::merge::DEFAULT_PERMISSIONS`]) is under both,
/// because [`crate::merge::builder`] is the only way either of them is built.
/// A shorthand is folded on top of it — a profile that says `read = false`
/// narrows the floor rather than being the only rule in a workspace where
/// nothing else is allowed.
///
/// # Errors
///
/// When a rule does not parse or a pattern does not compile.
pub fn rules(
    profile: &Profile,
    root: &Path,
    layers: &[LayerFile],
) -> Result<ResolvedRules, ConfigError> {
    // A `true` shorthand speaks for its aspect, as a layer's allow does, so
    // the floor's `spawn` ask (walked before any allow) does not shadow it.
    let allowed: Vec<Aspect> = profile
        .permissions
        .iter()
        .filter(|s| s.allowed)
        .filter_map(|s| {
            SHORTHANDS
                .iter()
                .find(|(k, ..)| *k == s.key)
                .map(|(_, a, _)| *a)
        })
        .collect();
    let mut builder = crate::merge::builder_permitting(root, layers, &allowed)?;
    let shorthands: Vec<Rule> = profile
        .permissions
        .iter()
        .map(|s| s.rule_in(&profile.name))
        .collect();
    if !shorthands.is_empty() {
        // The layer is only where the rules sort; a deny is walked before any
        // allow from any layer, so a shorthand deny is not relaxable either.
        builder = builder.layer_rules(Layer::Project, shorthands);
    }
    Ok(builder.build()?)
}

/// What to tell somebody whose `--profile` names nothing.
///
/// The profiles that *are* defined, each with the file and the line that
/// defines it — a place a person can actually go — or, when no layer defines
/// any, what to write and where.
fn advice_for(values: &Provenanced, name: &str) -> String {
    let mut defined: Vec<String> = Vec::new();
    for key in values.keys_under("profile") {
        let Some(rest) = key.strip_prefix("profile.") else {
            continue;
        };
        let Some(profile) = rest.split('.').next().filter(|s| !s.is_empty()) else {
            continue;
        };
        let at = values
            .winner(key)
            .map(|slot| format!("{profile} ({})", slot.origin))
            .unwrap_or_else(|| profile.to_owned());
        if !defined
            .iter()
            .any(|d| d.starts_with(&format!("{profile} ")) || d == profile)
        {
            defined.push(at);
        }
    }
    if defined.is_empty() {
        format!(
            "No layer defines any profile yet. \
             Write `[profile.{name}]` into a config file — `orrery init` writes one \
             with a profile to copy — and `orrery config explain profile.{name}` \
             will then say which layer won."
        )
    } else {
        format!("Defined: {}.", defined.join(", "))
    }
}

fn agents(values: &Provenanced) -> BTreeMap<String, AgentDef> {
    let mut out: BTreeMap<String, AgentDef> = BTreeMap::new();
    for key in values.keys_under("agents") {
        let parts: Vec<&str> = key.split('.').collect();
        let (Some(name), Some(field)) = (parts.get(1), parts.get(2)) else {
            continue;
        };
        let Some(slot) = values.winner(key) else {
            continue;
        };
        let def = out.entry((*name).to_owned()).or_insert_with(|| AgentDef {
            name: (*name).to_owned(),
            ..AgentDef::default()
        });
        match *field {
            "use" => def.uses = slot.value.as_str().map(str::to_owned),
            "prompt" => def.prompt = slot.value.as_str().map(str::to_owned),
            "model" => def.model = slot.value.as_str().map(str::to_owned),
            "tools" => {
                def.tools = slot
                    .value
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
            }
            "params" => {
                if let Some(param) = parts.get(3) {
                    def.params.insert((*param).to_owned(), slot.value.clone());
                }
            }
            "budget" => {
                let budget = def.budget.get_or_insert_with(Budget::default);
                let n = slot.value.as_integer().unwrap_or_default();
                match parts.get(3).copied() {
                    Some("maxTurns") => budget.max_turns = u32::try_from(n).unwrap_or(u32::MAX),
                    Some("maxTokens") => budget.max_tokens = u64::try_from(n).unwrap_or(u64::MAX),
                    Some("wallClockMs") => {
                        budget.wall_clock_ms = u64::try_from(n).unwrap_or(u64::MAX);
                    }
                    Some("maxMicroUsd") => budget.max_micro_usd = u64::try_from(n).ok(),
                    // Dollars (decision 0029); an exact `maxMicroUsd` wins.
                    Some("maxUsd") if budget.max_micro_usd.is_none() => {
                        let usd = slot
                            .value
                            .as_float()
                            .or_else(|| slot.value.as_integer().map(|i| i as f64));
                        budget.max_micro_usd = usd
                            .filter(|d| d.is_finite() && *d >= 0.0)
                            .map(|d| ((d * 1_000_000.0).round() as u64).max(u64::from(d > 0.0)));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

fn roles(values: &Provenanced) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for key in values.keys_under("roles") {
        if let (Some(role), Some(slot)) = (key.split('.').nth(1), values.winner(key))
            && let Some(bound) = slot.value.as_str()
        {
            out.insert(role.to_owned(), bound.to_owned());
        }
    }
    out
}

/// The consent mode the layers name: the profile's `consent`, else the
/// top-level `consent`, each `always`, `once` or `never`. `None` when neither
/// is written.
///
/// A **managed** layer's value is a ceiling nothing closer can raise: a
/// managed `consent = "never"` refuses every ask whatever a profile or a flag
/// says, and `"once"` keeps `always` from skipping the person.
#[must_use]
pub fn consent_of(values: &Provenanced, profile: Option<&str>) -> Option<ConsentMode> {
    let written = consent_keys(profile)
        .iter()
        .find_map(|k| values.str(k).and_then(ConsentMode::parse));
    clamp(written, managed_ceiling(values, profile))
}

/// A flag's mode, held to the managed ceiling the layers set.
#[must_use]
pub fn clamp_consent(
    values: &Provenanced,
    profile: Option<&str>,
    flag: ConsentMode,
) -> ConsentMode {
    clamp(Some(flag), managed_ceiling(values, profile)).unwrap_or(flag)
}

fn consent_keys(profile: Option<&str>) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(name) = profile {
        keys.push(format!("profile.{name}.consent"));
    }
    keys.push("consent".to_owned());
    keys
}

/// The least permissive mode a managed layer wrote, if it wrote any.
fn managed_ceiling(values: &Provenanced, profile: Option<&str>) -> Option<ConsentMode> {
    consent_keys(profile)
        .iter()
        .flat_map(|k| values.all(k))
        .filter(|slot| slot.origin.layer == Layer::Managed)
        .filter_map(|slot| slot.value.as_str().and_then(ConsentMode::parse))
        .min_by_key(|m| rank(*m))
}

fn clamp(mode: Option<ConsentMode>, ceiling: Option<ConsentMode>) -> Option<ConsentMode> {
    match (mode, ceiling) {
        (Some(m), Some(c)) => Some(if rank(m) > rank(c) { c } else { m }),
        (None, Some(c)) => Some(c),
        (m, None) => m,
    }
}

/// Never, then ask the person, then allow: how permissive a mode is.
fn rank(mode: ConsentMode) -> u8 {
    match mode {
        ConsentMode::Never => 0,
        ConsentMode::Always => 2,
        _ => 1,
    }
}
