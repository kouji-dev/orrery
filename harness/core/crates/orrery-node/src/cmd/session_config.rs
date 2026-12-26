//! What a container session is told (security review H2): its own rendered
//! configuration, its keys moved to the environment. Split out of
//! [`super::node_sessions`], whose module doc tells the whole story.

use super::node_sessions::*;

/// A container session's configuration: the file, holding no secret, and
/// the variables its keys ride on (security review H2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionConfig {
    /// The rendered `config.toml`.
    pub toml: String,
    /// `NAME=value`, one per key the file references.
    pub secrets: Vec<String>,
}

impl SessionConfig {
    /// What `serve` is started with: the secrets, and the file in
    /// [`SESSION_CONFIG_ENV`].
    #[must_use]
    pub fn env(&self) -> Vec<String> {
        let mut env = self.secrets.clone();
        env.push(format!("{SESSION_CONFIG_ENV}={}", self.toml));
        env
    }
}

/// The node's user `config.toml`, rendered for one container session now.
/// Nothing (an empty file) when there is none or it does not read.
pub(super) fn session_config_now(serve_args: &[String], profile: Option<&str>) -> SessionConfig {
    let Some(path) = orrery_config::layer::user_dir().map(|u| u.join(orrery_config::CONFIG_FILE))
    else {
        return SessionConfig::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return SessionConfig::default();
    };
    match toml::from_str::<toml::Table>(&text) {
        Ok(user) => render_session_config(&user, &provider_flags(serve_args), profile, |name| {
            std::env::var(name).ok()
        }),
        Err(e) => {
            tracing::warn!(file = %path.display(), %e, "the user config does not read; a container session gets none");
            SessionConfig::default()
        }
    }
}

/// The hosts the node's own user configuration names: each provider's
/// `baseUrl` and each remote MCP server's `url`. A session on a filtered
/// network reaches them too. Never a repository's: it cannot widen the policy.
pub(super) fn provider_hosts() -> Vec<String> {
    orrery_config::layer::user_dir()
        .and_then(|u| std::fs::read_to_string(u.join(orrery_config::CONFIG_FILE)).ok())
        .and_then(|text| toml::from_str(&text).ok())
        .map_or_else(Vec::new, |user| configured_hosts(&user))
}

fn configured_hosts(user: &toml::Table) -> Vec<String> {
    fn walk(table: &toml::Table, out: &mut Vec<String>) {
        for (key, value) in table {
            match value {
                toml::Value::Table(t) => walk(t, out),
                toml::Value::String(s)
                    if matches!(key.as_str(), "baseUrl" | "base_url" | "url") =>
                {
                    out.extend(url_host(s));
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for section in ["provider", "providers", "profile", "mcp_servers"] {
        if let Some(t) = user.get(section).and_then(toml::Value::as_table) {
            walk(t, &mut out);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The host of an `http(s)` address, lowercase, without its port.
fn url_host(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// The values of `--provider` in a `serve` line's arguments, fixtures aside.
fn provider_flags(serve_args: &[String]) -> Vec<String> {
    serve_args
        .windows(2)
        .filter(|w| w[0] == "--provider" && !w[1].starts_with("fixture:"))
        .map(|w| w[1].clone())
        .collect()
}

/// Render the configuration one container session gets from the node's user
/// layer (`user`), security review H2:
///
/// - `[cloud]` and `[node]` are the node's own: dropped.
/// - `[providers]` keeps `default` and only the tables in use: the default,
///   each profile's default, and each `--provider` the node runs with
///   (`flags`). A single `[provider]` table is in use by construction.
/// - Every `apiKey` left is moved out: a literal becomes
///   `apiKey = "$ORRERY_KEY_<PATH>"` with the key in [`SessionConfig::secrets`];
///   a `$VAR` stays as written, with `VAR`'s value from `lookup` (the node's
///   environment) when it has one.
/// - `[profile.<name>] env` is taken out of the file; the variables of the
///   profile the session runs (`profile`, else `[profiles] default`, else
///   `default`) ride the environment, a `$VAR` with `VAR`'s value from
///   `lookup`. A named `profile` is written as `[profiles] default`, so the
///   container's `serve` runs it (decision 0061 §4).
/// - Everything else (`[permissions]`, `[budget]`, agents, extensions) is
///   kept as written.
#[must_use]
pub fn render_session_config(
    user: &toml::Table,
    flags: &[String],
    profile: Option<&str>,
    lookup: impl Fn(&str) -> Option<String>,
) -> SessionConfig {
    let mut out = user.clone();
    out.remove("cloud");
    out.remove("node");
    let running = profile
        .or_else(|| {
            user.get("profiles")
                .and_then(|p| p.get("default"))
                .and_then(toml::Value::as_str)
        })
        .unwrap_or(orrery_config::profile::DEFAULT_PROFILE)
        .to_owned();
    if let Some(name) = profile {
        if !out.get("profiles").is_some_and(toml::Value::is_table) {
            out.insert("profiles".to_owned(), toml::Table::new().into());
        }
        if let Some(t) = out.get_mut("profiles").and_then(toml::Value::as_table_mut) {
            t.insert("default".to_owned(), name.into());
        }
    }
    let mut chosen: Vec<String> = Vec::new();
    let mut choose = |id: &str| {
        let id = id.trim();
        if !id.is_empty() && !chosen.iter().any(|c| c == id) {
            chosen.push(id.to_owned());
        }
    };
    if let Some(d) = user
        .get("providers")
        .and_then(|p| p.get("default"))
        .and_then(toml::Value::as_str)
    {
        choose(d);
    }
    if let Some(profiles) = user.get("profile").and_then(toml::Value::as_table) {
        for profile in profiles.values() {
            if let Some(d) = profile
                .get("providers")
                .and_then(|p| p.get("default"))
                .and_then(toml::Value::as_str)
            {
                choose(d);
            }
        }
    }
    for flag in flags {
        // A flag is an instance's name, or `<provider>:<setting>`.
        let named = user
            .get("providers")
            .and_then(|p| p.get(flag.as_str()))
            .is_some();
        choose(if named {
            flag.as_str()
        } else {
            flag.split(':').next().unwrap_or_default()
        });
    }
    let keep_chosen = |table: &mut toml::Table| {
        table.retain(|k, v| k == "default" || !v.is_table() || chosen.iter().any(|c| c == k));
    };
    if let Some(providers) = out.get_mut("providers").and_then(toml::Value::as_table_mut) {
        keep_chosen(providers);
    }
    if let Some(profiles) = out.get_mut("profile").and_then(toml::Value::as_table_mut) {
        for (_, profile) in profiles.iter_mut() {
            if let Some(providers) = profile
                .get_mut("providers")
                .and_then(toml::Value::as_table_mut)
            {
                keep_chosen(providers);
            }
        }
    }
    let mut secrets = Vec::new();
    // A profile's `env` rides the environment, never the file (decision
    // 0060 §1): only the one the container's `serve` runs.
    if let Some(profiles) = out.get_mut("profile").and_then(toml::Value::as_table_mut) {
        for (name, profile) in profiles.iter_mut() {
            let Some(env) = profile.as_table_mut().and_then(|p| p.remove("env")) else {
                continue;
            };
            if *name != running {
                continue;
            }
            for (var, written) in env.as_table().into_iter().flatten() {
                let Some(written) = written.as_str() else {
                    continue;
                };
                let value = match orrery_config::profile::reference(written) {
                    Some(from) => lookup(from),
                    None => Some(written.to_owned()),
                };
                if let Some(value) = value {
                    secrets.push(format!("{var}={value}"));
                }
            }
        }
    }
    externalise_keys(&mut out, &mut Vec::new(), &mut secrets, &lookup);
    SessionConfig {
        toml: toml::to_string(&out).unwrap_or_default(),
        secrets,
    }
}

/// Move every `apiKey` under `table` out to a variable (see
/// [`render_session_config`]). `path` is where `table` is.
fn externalise_keys(
    table: &mut toml::Table,
    path: &mut Vec<String>,
    secrets: &mut Vec<String>,
    lookup: &dyn Fn(&str) -> Option<String>,
) {
    for (key, value) in table.iter_mut() {
        if let Some(inner) = value.as_table_mut() {
            path.push(key.clone());
            externalise_keys(inner, path, secrets, lookup);
            path.pop();
            continue;
        }
        if !orrery_config::explain::is_secret_key(key) {
            continue;
        }
        let Some(written) = value.as_str().map(str::trim).filter(|v| !v.is_empty()) else {
            continue;
        };
        if let Some(var) = written.strip_prefix('$') {
            let var = var.trim_matches(|c| c == '{' || c == '}');
            if let Some(v) = lookup(var) {
                secrets.push(format!("{var}={v}"));
            }
            continue;
        }
        let segs: Vec<String> = path
            .iter()
            .map(|seg| {
                seg.chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() {
                            c.to_ascii_uppercase()
                        } else {
                            '_'
                        }
                    })
                    .collect()
            })
            .collect();
        let name = format!("{KEY_ENV_PREFIX}{}", segs.join("_"));
        secrets.push(format!("{name}={written}"));
        *value = toml::Value::String(format!("${name}"));
    }
}

#[cfg(test)]
mod gap_tests {
    use super::*;

    #[test]
    fn a_filtered_session_reaches_the_hosts_its_configuration_names() {
        let user = toml::from_str(
            "[providers.work]\nbaseUrl = \"https://LLM.example.com:8443/v1\"\n[profile.a.providers.b]\nbaseUrl = \"http://u:p@two.example.com\"\n[mcp_servers.jira]\nurl = \"https://mcp.example.com/sse\"\n[mcp_servers.local]\ncommand = \"x\"\n[cloud]\nurl = \"https://not.example.com\"\n",
        )
        .unwrap();
        assert_eq!(
            configured_hosts(&user),
            ["llm.example.com", "mcp.example.com", "two.example.com"]
        );
    }

    const USER: &str = r#"
[providers]
default = "anthropic"

[providers.anthropic]
model = "claude-x"
apiKey = "sk-ant-secret"

[providers.openai]
model = "gpt-x"
apiKey = "sk-openai-secret"

[providers.gateway]
kind = "generic"
apiKey = "$GATEWAY_KEY"

[permissions]
deny = ["Bash(rm -rf *)"]

[budget]
maxTurns = 40

[cloud]
token = "cloud-token"

[node]
sessions = "container"
"#;

    fn rendered(flags: &[&str]) -> (SessionConfig, toml::Table) {
        let user: toml::Table = toml::from_str(USER).unwrap();
        let flags: Vec<String> = flags.iter().map(|f| (*f).to_owned()).collect();
        let out = render_session_config(&user, &flags, None, |name| {
            (name == "GATEWAY_KEY").then(|| "gw-secret".to_owned())
        });
        let table = toml::from_str(&out.toml).expect("the rendered file reads");
        (out, table)
    }

    #[test]
    fn a_session_config_holds_the_provider_in_use_and_no_secret() {
        let (out, table) = rendered(&[]);
        assert!(
            !out.toml.contains("sk-"),
            "no key in the file: {}",
            out.toml
        );
        assert!(!out.toml.contains("cloud-token"), "{}", out.toml);
        let providers = table["providers"].as_table().unwrap();
        assert_eq!(providers["default"].as_str(), Some("anthropic"));
        assert_eq!(
            providers["anthropic"]["apiKey"].as_str(),
            Some("$ORRERY_KEY_PROVIDERS_ANTHROPIC")
        );
        assert_eq!(providers["anthropic"]["model"].as_str(), Some("claude-x"));
        assert!(
            providers.get("openai").is_none(),
            "another provider: {}",
            out.toml
        );
        assert!(providers.get("gateway").is_none(), "{}", out.toml);
        assert!(table.get("cloud").is_none() && table.get("node").is_none());
        assert_eq!(table["budget"]["maxTurns"].as_integer(), Some(40));
        assert!(table["permissions"]["deny"].is_array());
        assert_eq!(
            out.secrets,
            vec!["ORRERY_KEY_PROVIDERS_ANTHROPIC=sk-ant-secret".to_owned()],
            "only the key in use rides the environment"
        );
        let env = out.env();
        assert!(
            env.iter()
                .any(|e| e.starts_with(&format!("{SESSION_CONFIG_ENV}=")))
        );
        assert!(!env.iter().any(|e| e.contains("sk-openai-secret")));
    }

    #[test]
    fn a_provider_flag_and_a_variable_reference_are_carried() {
        let (out, table) = rendered(&["gateway"]);
        let providers = table["providers"].as_table().unwrap();
        assert_eq!(
            providers["gateway"]["apiKey"].as_str(),
            Some("$GATEWAY_KEY")
        );
        assert!(out.secrets.contains(&"GATEWAY_KEY=gw-secret".to_owned()));
        assert!(providers.get("openai").is_none());
        // Nothing configured at all: an empty file, no secrets.
        let empty = render_session_config(&toml::Table::new(), &[], None, |_| None);
        assert!(empty.secrets.is_empty());
        assert_eq!(
            provider_flags(&[
                "--provider".into(),
                "fixture:/x.jsonl".into(),
                "--provider".into(),
                "gateway".into(),
            ]),
            vec!["gateway".to_owned()]
        );
    }

    #[test]
    fn a_profile_env_rides_the_environment_and_never_the_file() {
        let user: toml::Table = toml::from_str(
            "[profile.default.env]
GITHUB_TOKEN = \"$GH\"
REGION = \"eu\"
UNSET = \"$NOPE\"
             [profile.other.env]
OTHER = \"o\"
[profile.other]
model = \"m\"
",
        )
        .unwrap();
        let out = render_session_config(&user, &[], None, |name| {
            (name == "GH").then(|| "gh-secret".to_owned())
        });
        assert!(
            !out.toml.contains("GITHUB_TOKEN") && !out.toml.contains("OTHER"),
            "{}",
            out.toml
        );
        assert!(
            !out.toml.contains("gh-secret") && !out.toml.contains("eu"),
            "{}",
            out.toml
        );
        assert!(
            out.secrets.contains(&"GITHUB_TOKEN=gh-secret".to_owned()),
            "{:?}",
            out.secrets
        );
        assert!(out.secrets.contains(&"REGION=eu".to_owned()));
        assert!(
            !out.secrets
                .iter()
                .any(|s| s.starts_with("UNSET=") || s.starts_with("OTHER="))
        );
        let table: toml::Table = toml::from_str(&out.toml).unwrap();
        assert_eq!(
            table["profile"]["other"]["model"].as_str(),
            Some("m"),
            "the rest is kept"
        );

        // A session started on `other` (decision 0061 §4): its env, and the
        // file names it, so the container's `serve` runs it.
        let out = render_session_config(&user, &[], Some("other"), |_| None);
        assert_eq!(
            out.secrets,
            vec!["OTHER=o".to_owned()],
            "only the profile it runs"
        );
        let table: toml::Table = toml::from_str(&out.toml).unwrap();
        assert_eq!(table["profiles"]["default"].as_str(), Some("other"));
    }
}
