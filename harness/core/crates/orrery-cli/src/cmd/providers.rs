//! `orrery providers` — what this binary can talk to, what is set up, and
//! setting one up without the interactive client.
//!
//! # One place, two routes (decision 0003)
//!
//! `/providers` in a session and `orrery providers add | remove | status` here
//! write and read the same thing: `[providers.<name>]` tables in the user
//! layer, `~/.orrery/config.toml`. A key is `apiKey`, the key itself or
//! `"$VAR"`; a second setup of one provider is a table with its own name and
//! `kind = "<provider>"`. Writing those by hand has the same effect as either
//! route, which is the rule this module is held to: nothing here keeps state
//! a person could not have typed.
//!
//! The helpers at the top are shared with the flows (`crate::flows`), so the
//! list the session shows and the one printed here cannot disagree.
//!
//! # What a row says
//!
//! The name you type, the provider that serves it, where its key comes from,
//! whether it is set up or in use, and how many models it has. `ollama` and a
//! second OpenAI-compatible endpoint can be the same wire protocol; the honest
//! difference is the endpoint and the key.
//!
//! Implementation plan: `harness/docs/plans/23-provider-setup.md`, step 3.

use std::path::{Path, PathBuf};

use orrery_ext_api::def::{Endpoint, ProviderDef, ProviderSettings};
use orrery_harness::instance::{Instance, KeyRef};
use orrery_harness::models::{self, Listed};
use orrery_provider::AuthState;

use crate::args::{Cli, ProvidersCommand};
use crate::exit::{Exit, fail, fail_with};
use crate::style::{self, Report};

// ---------------------------------------------------------------------------
// Shared with the flows.
// ---------------------------------------------------------------------------

/// The provider that replays a file: a testing facility, never offered as
/// something to set up, though a hand-written table may still name it.
pub(crate) const FIXTURE: &str = "fixture";

/// One `[providers.<name>]` table, as configuration has it.
#[derive(Clone)]
pub(crate) struct Configured {
    /// The table name: what `/model`, `--provider` and `default` name.
    pub name: String,
    /// The table as resolved, `kind` and `api_key` included.
    pub raw: ProviderSettings,
    /// The same, split into what the host reads and what the provider gets.
    pub instance: Instance,
    /// The provider serving it, when this build has one.
    pub def: Option<ProviderDef>,
}

/// Every provider table the layers set up, in the order written.
pub(crate) fn configured(
    values: &orrery_config::provenance::Provenanced,
    profile: &str,
) -> Vec<Configured> {
    orrery_harness::configured_providers(values, profile)
        .into_iter()
        .map(|(name, raw)| {
            let instance = Instance::split(&name, &raw);
            let def = orrery_harness::features::provider(&instance.kind);
            Configured {
                name,
                raw,
                instance,
                def,
            }
        })
        .collect()
}

/// A provider's own words for itself, up to the first aside: "Ollama" from
/// "Ollama, on its own machine", "Google Gemini" from "Google Gemini (…)".
pub(crate) fn short_label(def: &ProviderDef) -> String {
    let cut = def
        .label
        .find([',', '('])
        .map_or(def.label.as_str(), |at| &def.label[..at]);
    let cut = cut.trim();
    if cut.is_empty() {
        def.id.clone()
    } else {
        cut.to_owned()
    }
}

/// What the key field is called: "Google Gemini API key".
pub(crate) fn key_label(def: &ProviderDef) -> String {
    format!("{} API key", short_label(def))
}

/// Whether a string can be an endpoint: an `http` or `https` URL with a host.
pub(crate) fn is_url(text: &str) -> bool {
    ["http://", "https://"].iter().any(|scheme| {
        text.strip_prefix(scheme)
            .is_some_and(|rest| !rest.is_empty())
    })
}

/// Whether a string can name a setup: a TOML bare key a person can type.
pub(crate) fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// `contextLength` → `context_length`: what the resolved settings call a key
/// the file spells in camelCase.
pub(crate) fn snake(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 2);
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The model ids a setup has: its `model`, then its `models`.
pub(crate) fn models_of(
    c: &Configured,
    saved: &std::collections::BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    let mut out: Vec<String> = c.raw.model().map(str::to_owned).into_iter().collect();
    for m in saved.get(&c.name).into_iter().flatten() {
        if !out.contains(m) {
            out.push(m.clone());
        }
    }
    out
}

/// "no model yet", "1 model", "3 models".
pub(crate) fn count(models: usize) -> String {
    match models {
        0 => "no model yet".to_owned(),
        1 => "1 model".to_owned(),
        n => format!("{n} models"),
    }
}

/// Where a setup's key comes from, in the precedence the host reads it
/// (decision 0003): the configured `apiKey`, then a stored sign-in, then the
/// provider's own variables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum KeyFrom {
    /// The provider takes none, and none is configured.
    NotNeeded,
    /// `apiKey` is the key itself.
    Config,
    /// `apiKey = "$VAR"`, and whether that variable is set here.
    Var { name: String, set: bool },
    /// A sign-in in `~/.orrery/credentials` (an OAuth token, an older login).
    Stored,
    /// A variable the provider declared, from the environment.
    Env(String),
    /// Nothing.
    Missing,
}

impl KeyFrom {
    /// A few words for a column or a page.
    pub(crate) fn words(&self) -> String {
        match self {
            Self::NotNeeded => "none needed".to_owned(),
            Self::Config => "in config.toml".to_owned(),
            Self::Var { name, set: true } => format!("${name}"),
            Self::Var { name, set: false } => format!("${name} (not set)"),
            Self::Stored => "signed in".to_owned(),
            Self::Env(name) => format!("from {name}"),
            Self::Missing => "missing".to_owned(),
        }
    }

    /// Whether there is something to send.
    pub(crate) fn usable(&self) -> bool {
        !matches!(self, Self::Missing | Self::Var { set: false, .. })
    }
}

/// Where this setup's key comes from. Reads files and the environment; dials
/// nothing.
pub(crate) async fn key_from(c: &Configured, state_dir: &Path) -> KeyFrom {
    match &c.instance.key {
        Some(KeyRef::Literal(_)) => return KeyFrom::Config,
        Some(KeyRef::Var(name)) => {
            return KeyFrom::Var {
                name: name.clone(),
                set: std::env::var(name).is_ok_and(|v| !v.trim().is_empty()),
            };
        }
        _ => {}
    }
    let Some(def) = &c.def else {
        return KeyFrom::Missing;
    };
    let grants = orrery_harness::UserGrants::for_state_dir(state_dir);
    if orrery_ext_api::creds::CredStore::has(&grants, &c.instance.grant(def))
        .await
        .unwrap_or(false)
    {
        return KeyFrom::Stored;
    }
    if c.instance.is_default()
        && let Some(var) = def
            .vars
            .iter()
            .find(|v| std::env::var(v.name).is_ok_and(|value| !value.trim().is_empty()))
    {
        return KeyFrom::Env(var.name.to_owned());
    }
    if def.auth.is_none() {
        return KeyFrom::NotNeeded;
    }
    // A provider whose key is optional (a generic endpoint) says so by
    // answering "anonymous" with none: that is not a missing key.
    let anonymous = match orrery_harness::features::named_auth(&c.name, &c.raw, state_dir) {
        Ok(auth) => matches!(auth.state().await, Ok(AuthState::Anonymous)),
        Err(_) => false,
    };
    if anonymous {
        KeyFrom::NotNeeded
    } else {
        KeyFrom::Missing
    }
}

/// A new or changed setup, as the config keys it writes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Written {
    /// The table name.
    pub name: String,
    /// The provider serving it; written only when it is not the name.
    pub kind: String,
    /// `baseUrl`.
    pub base_url: Option<String>,
    /// `apiKey`, literal or `$VAR`, as typed.
    pub api_key: Option<String>,
    /// `model`.
    pub model: Option<String>,
    /// `auth`: the sign-in method, when it was not a key.
    pub auth: Option<String>,
    /// Any other declared setting, camelCase key first.
    pub extra: Vec<(String, String)>,
}

impl Written {
    /// Put it in the file. Nothing is saved until the caller saves.
    pub(crate) fn write(&self, user: &mut orrery_config::UserConfig) {
        let mut pairs: Vec<(String, String)> = Vec::new();
        if self.name != self.kind {
            pairs.push(("kind".to_owned(), self.kind.clone()));
        }
        for (key, value) in [
            ("baseUrl", &self.base_url),
            ("apiKey", &self.api_key),
            ("model", &self.model),
            ("auth", &self.auth),
        ] {
            if let Some(value) = value {
                pairs.push((key.to_owned(), value.clone()));
            }
        }
        pairs.extend(self.extra.iter().cloned());
        let borrowed: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        user.upsert_provider(&self.name, &borrowed);
    }

    /// The settings a provider built from this would see, before any of it
    /// is saved: what a key is checked with.
    pub(crate) fn settings(&self, base: &ProviderSettings) -> ProviderSettings {
        let mut out = base.clone();
        if self.name != self.kind {
            out = out.with("kind", self.kind.clone());
        }
        for (key, value) in [
            ("base_url", &self.base_url),
            ("api_key", &self.api_key),
            ("model", &self.model),
        ] {
            if let Some(value) = value {
                out = out.with(key, value.clone());
            }
        }
        for (key, value) in &self.extra {
            out = out.with(snake(key), value.clone());
        }
        out
    }
}

/// `~/.orrery/config.toml`.
fn user_config_path() -> Option<PathBuf> {
    orrery_config::layer::user_dir().map(|d| d.join(orrery_config::CONFIG_FILE))
}

// ---------------------------------------------------------------------------
// The command.
// ---------------------------------------------------------------------------

/// `orrery providers [list | add | remove | status]`.
pub fn dispatch(cli: &Cli, command: Option<&ProvidersCommand>) -> ! {
    crate::cmd::load_providers(
        cli,
        &crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref()),
    );
    match command {
        None | Some(ProvidersCommand::List) => list(cli),
        Some(ProvidersCommand::Add {
            kind,
            name,
            base_url,
            api_key,
            api_key_stdin,
            model,
            use_it,
            set,
            no_verify,
        }) => add(
            cli,
            &Add {
                kind,
                name: name.as_deref(),
                base_url: base_url.as_deref(),
                api_key: if *api_key_stdin {
                    Some(read_key_from_stdin())
                } else {
                    api_key.clone()
                }
                .as_deref(),
                model: model.as_deref(),
                use_it: *use_it,
                set,
                verify: !*no_verify,
            },
        ),
        Some(ProvidersCommand::Remove { name }) => remove(cli, name),
        Some(ProvidersCommand::Status { name }) => status(cli, name.as_deref()),
    }
}

/// One row of the list.
struct Row {
    name: String,
    kind: String,
    label: String,
    key: KeyFrom,
    standing: &'static str,
    models: usize,
    signs_in: bool,
    reads: Vec<&'static str>,
}

/// Every provider kind this build has, and every setup configured: a kind with
/// no table of its own name is a row too, so the list says what could be set
/// up as well as what is.
fn list(cli: &Cli) -> ! {
    let defs = orrery_harness::features::providers();
    let resolved = crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref());
    let profile = resolved.profile.name.clone();
    let set_up = configured(&resolved.values, &profile);
    let saved = orrery_harness::saved_models(&resolved.values, &profile);
    let in_use = crate::cmd::active_choice(&resolved.values, &profile).map(|(id, _)| id);
    let state_dir = crate::cmd::session::state_dir(cli);
    let runtime = crate::cmd::session::runtime();

    let mut rows: Vec<Row> = Vec::new();
    for def in &defs {
        if !set_up.iter().any(|c| c.name == def.id) {
            let bare = Configured {
                name: def.id.clone(),
                raw: ProviderSettings::new(),
                instance: Instance::split(&def.id, &ProviderSettings::new()),
                def: Some(def.clone()),
            };
            rows.push(Row {
                name: def.id.clone(),
                kind: def.id.clone(),
                label: def.label.clone(),
                key: runtime.block_on(key_from(&bare, &state_dir)),
                standing: "",
                models: 0,
                signs_in: def.auth.is_some(),
                reads: def.vars.iter().map(|v| v.name).collect(),
            });
        }
    }
    for c in &set_up {
        let standing = if in_use.as_deref() == Some(c.name.as_str()) {
            "in use"
        } else {
            "set up"
        };
        rows.push(Row {
            name: c.name.clone(),
            kind: c.instance.kind.clone(),
            label: c.def.as_ref().map_or_else(
                || format!("`{}` is not in this build", c.instance.kind),
                |d| d.label.clone(),
            ),
            key: runtime.block_on(key_from(c, &state_dir)),
            standing,
            models: models_of(c, &saved).len(),
            signs_in: c.def.as_ref().is_some_and(|d| d.auth.is_some()),
            reads: c
                .def
                .as_ref()
                .map(|d| d.vars.iter().map(|v| v.name).collect())
                .unwrap_or_default(),
        });
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));

    if crate::cmd::layers::wants_json(cli) {
        for row in &rows {
            println!(
                "{}",
                serde_json::json!({
                    "id": row.name,
                    "name": row.name,
                    "kind": row.kind,
                    "label": row.label,
                    "signs_in": row.signs_in,
                    "reads": row.reads,
                    "key": row.key.words(),
                    "set_up": !row.standing.is_empty(),
                    "in_use": row.standing == "in use",
                    "models": row.models,
                })
            );
        }
        Exit::Ok.exit();
    }

    if defs.is_empty() {
        Report::failure("no provider is installed")
            .step("add one", "orrery install <source>")
            .note("the first run installs openai-compat; any other: `orrery install anthropic` (or gemini, ollama, openai, vllm)")
            .eprint();
        Exit::Usage.exit();
    }

    // Padded on the UNPAINTED text. Escape bytes have length in a `String` and
    // no width on screen, so padding the painted form indents every row by the
    // length of its own colour codes.
    let name_width = rows.iter().map(|r| r.name.len()).max().unwrap_or(0).max(8);
    let kind_width = rows.iter().map(|r| r.kind.len()).max().unwrap_or(0).max(4);
    let key_width = rows
        .iter()
        .map(|r| r.key.words().chars().count())
        .max()
        .unwrap_or(0)
        .max(3);
    println!(
        "{}  {}  {}  {}  {}  {}",
        style::strong(&format!("{:<name_width$}", "PROVIDER")),
        style::strong(&format!("{:<kind_width$}", "KIND")),
        style::strong(&format!("{:<key_width$}", "KEY")),
        style::strong(&format!("{:<6}", "SET UP")),
        style::strong(&format!("{:<6}", "MODELS")),
        style::strong("WHAT IT IS")
    );
    for row in &rows {
        let words = format!("{:<key_width$}", row.key.words());
        let key = match row.key {
            KeyFrom::NotNeeded => style::quiet(&words),
            _ if row.key.usable() => style::good(&words),
            _ => style::caution(&words),
        };
        let standing = match row.standing {
            "in use" => style::good(&format!("{:<6}", "in use")),
            other => style::quiet(&format!("{other:<6}")),
        };
        let models = if row.models == 0 {
            String::new()
        } else {
            row.models.to_string()
        };
        println!(
            "{}  {}  {key}  {standing}  {}  {}",
            style::id(&format!("{:<name_width$}", row.name)),
            style::quiet(&format!("{:<kind_width$}", row.kind)),
            style::quiet(&format!("{models:<6}")),
            style::quiet(&row.label)
        );
    }

    // The variables are the half a person cannot guess.
    let reading: Vec<&ProviderDef> = defs.iter().filter(|d| !d.vars.is_empty()).collect();
    if !reading.is_empty() {
        println!();
        println!("{}", style::strong("READS FROM THE ENVIRONMENT"));
        let width = reading.iter().map(|d| d.id.len()).max().unwrap_or(0);
        for def in reading {
            let names: Vec<String> = def.vars.iter().map(|v| style::command(v.name)).collect();
            println!(
                "  {}  {}",
                style::id(&format!("{:<width$}", def.id)),
                names.join(style::quiet(", ").as_str())
            );
        }
    }
    println!();
    println!(
        "{}",
        style::quiet("set one up: orrery providers add <kind> · or /providers in a session")
    );
    Exit::Ok.exit()
}

/// The key `--api-key-stdin` names: the first line of stdin, trimmed.
fn read_key_from_stdin() -> String {
    let mut line = String::new();
    if let Err(e) = std::io::stdin().read_line(&mut line) {
        fail(
            Exit::Usage,
            format!("--api-key-stdin: cannot read stdin: {e}"),
        );
    }
    let key = line.trim().to_owned();
    if key.is_empty() {
        fail(
            Exit::Usage,
            "--api-key-stdin: stdin held no key; pipe it in, e.g. `echo $KEY | orrery providers add <kind> --api-key-stdin`",
        );
    }
    key
}

/// What `orrery providers add` was given.
struct Add<'a> {
    kind: &'a str,
    name: Option<&'a str>,
    base_url: Option<&'a str>,
    api_key: Option<&'a str>,
    model: Option<&'a str>,
    use_it: bool,
    set: &'a [String],
    verify: bool,
}

/// Every provider this build offers to set up, as ways to type it.
fn kinds_report(report: Report) -> Report {
    let defs: Vec<ProviderDef> = orrery_harness::features::providers()
        .into_iter()
        .filter(|d| d.id != FIXTURE)
        .collect();
    if defs.is_empty() {
        return report
            .note("no provider is installed")
            .note("`orrery install anthropic` (or openai-compat, gemini, ollama, openai, vllm), or `orrery install <source>`");
    }
    defs.iter().fold(report, |report, def| {
        report.step(short_label(def), format!("orrery providers add {}", def.id))
    })
}

/// `orrery providers add <kind>`: what `/providers` → a provider does, as
/// flags. Checked the same way before anything is saved.
fn add(cli: &Cli, a: &Add<'_>) -> ! {
    let json = crate::cmd::layers::wants_json(cli);
    let Some(def) = orrery_harness::features::provider(a.kind) else {
        fail_with(
            Exit::Usage,
            &kinds_report(Report::failure(format!(
                "this build has no `{}` provider",
                a.kind
            ))),
        );
    };
    let name = a.name.unwrap_or(a.kind).trim().to_owned();
    if !is_name(&name) {
        fail(
            Exit::Usage,
            format!("`{name}` is not a setup name: letters, digits, `-` and `_`"),
        );
    }
    let Some(path) = user_config_path() else {
        fail(Exit::Kernel, "no home directory to keep the user config in");
    };
    let mut user = orrery_config::UserConfig::open(&path)
        .unwrap_or_else(|e| fail(Exit::Kernel, e))
        .tagged(orrery_config::journal::FLOW);

    // A table of that name already there is changed, not replaced — unless it
    // is another provider's, which a flag cannot quietly take over.
    let existing = user.providers().contains(&name);
    if existing {
        let kind = user.setting(&name, "kind").unwrap_or_else(|| name.clone());
        if kind != def.id {
            fail_with(
                Exit::Usage,
                &Report::failure(format!("`{name}` is already set up, as `{kind}`"))
                    .step(
                        "give this one another name",
                        format!("orrery providers add {} --name <name>", def.id),
                    )
                    .step(
                        "or remove that one first",
                        format!("orrery providers remove {name}"),
                    ),
            );
        }
    }

    let base_url = a.base_url.map(str::trim).filter(|u| !u.is_empty());
    if let Some(url) = base_url
        && !is_url(url)
    {
        fail(
            Exit::Usage,
            format!(
                "`{url}` is not an endpoint: it starts with http:// or https://, e.g. http://localhost:8080/v1"
            ),
        );
    }
    if def.endpoint == Endpoint::Required
        && base_url.is_none()
        && user.setting(&name, "baseUrl").is_none()
        && def.id != FIXTURE
    {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{}` needs an endpoint", def.id)).step(
                "say where it listens",
                format!(
                    "orrery providers add {} --base-url http://host:port/v1",
                    def.id
                ),
            ),
        );
    }

    let mut extra: Vec<(String, String)> = Vec::new();
    for pair in a.set {
        let Some((key, value)) = pair.split_once('=') else {
            fail(Exit::Usage, format!("`--set {pair}` is `--set key=value`"));
        };
        let key = key.trim();
        if !def.settings.iter().any(|s| s.key == key) {
            let known: Vec<&str> = def.settings.iter().map(|s| s.key.as_str()).collect();
            fail(
                Exit::Usage,
                if known.is_empty() {
                    format!("`{}` takes no other settings; `{key}` is not one", def.id)
                } else {
                    format!(
                        "`{key}` is not a `{}` setting. It takes: {}",
                        def.id,
                        known.join(", ")
                    )
                },
            );
        }
        extra.push((key.to_owned(), value.trim().to_owned()));
    }

    let written = Written {
        name: name.clone(),
        kind: def.id.clone(),
        base_url: base_url.map(str::to_owned),
        api_key: a
            .api_key
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_owned),
        model: a
            .model
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_owned),
        auth: None,
        extra,
    };
    // The person named this endpoint on this command line: that is the answer a
    // session would ask for, and the check below reaches it (decision 0112).
    if let Some(url) = base_url {
        crate::flows::approve_typed_endpoint(url);
    }
    if let Some(KeyRef::Var(var)) = written.api_key.as_deref().and_then(KeyRef::parse)
        && std::env::var(&var).map_or(true, |v| v.trim().is_empty())
        && a.verify
    {
        fail_with(
            Exit::NeedsLogin,
            &Report::failure(format!(
                "`${var}` is not set here, so the key cannot be checked; nothing was saved"
            ))
            .step(
                "set it, then again",
                format!("{var}=… orrery providers add {} …", def.id),
            )
            .step("or save it unchecked", "orrery providers add … --no-verify"),
        );
    }

    // Checked the way the flow checks it: ask for the models with exactly
    // what would be saved. A refused key or an endpoint nobody answers at
    // saves nothing.
    if a.verify {
        let current: ProviderSettings = if existing {
            let resolved = crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref());
            configured(&resolved.values, &resolved.profile.name)
                .into_iter()
                .find(|c| c.name == name)
                .map(|c| c.raw)
                .unwrap_or_default()
        } else {
            ProviderSettings::new()
        };
        let settings = written.settings(&current);
        let state_dir = crate::cmd::session::state_dir(cli);
        let row = crate::cmd::session::runtime().block_on(models::list_one(
            &name,
            &settings,
            &[],
            &state_dir,
            models::DEFAULT_TIMEOUT,
        ));
        if let (Some(command), Listed::Refused(why)) = (&def.login_command, &row.listed) {
            fail_with(
                Exit::NeedsLogin,
                &Report::failure(format!("{name} is not ready ({why}); nothing was saved"))
                    .step("log in, then again", command.clone()),
            );
        }
        match &row.listed {
            Listed::Refused(why) => fail_with(
                Exit::NeedsLogin,
                &Report::failure(format!("{name} refused the key ({why}); nothing was saved"))
                    .step(
                        "try another",
                        format!("orrery providers add {} --api-key <KEY|$VAR>", def.id),
                    ),
            ),
            // A program on this machine has nowhere to "listen": the server's steps would mislead.
            Listed::Failed(why) if def.login_command.is_some() => fail_with(
                Exit::Kernel,
                &Report::failure(format!("{name} did not answer ({why}); nothing was saved"))
                    .step("try again", format!("orrery providers add {}", def.id))
                    .step("or save it unchecked", "orrery providers add … --no-verify"),
            ),
            Listed::Failed(why) => fail_with(
                Exit::Kernel,
                &Report::failure(format!("{name} did not answer ({why}); nothing was saved"))
                    .step(
                        "start it, or point at where it listens",
                        format!("orrery providers add {} --base-url <url>", def.id),
                    )
                    .step("or save it unchecked", "orrery providers add … --no-verify"),
            ),
            Listed::Models(listed) => {
                if let Some(model) = &written.model
                    && !listed.iter().any(|m| &m.id == model)
                    && !json
                {
                    Report::warning(format!("{name} does not list `{model}` yet"))
                        .note("it may need fetching on the server before a message can use it")
                        .eprint();
                }
            }
            Listed::CannotList => {}
        }
    }

    written.write(&mut user);
    if a.use_it {
        user.set_active(&name, written.model.as_deref());
    }
    if let Err(e) = user.save() {
        fail(Exit::Kernel, e);
    }
    if json {
        println!(
            "{}",
            serde_json::json!({
                "name": name,
                "kind": def.id,
                "model": written.model,
                "in_use": a.use_it,
                "saved": path.display().to_string(),
            })
        );
        Exit::Ok.exit();
    }
    let what = if existing { "changed" } else { "set up" };
    let kind = if name == def.id {
        String::new()
    } else {
        format!(" ({})", def.id)
    };
    let using = if a.use_it { " · in use" } else { "" };
    println!(
        "{} {}{kind}{using}  {}",
        style::good(what),
        style::id(&name),
        style::quiet(&format!("saved to {}", path.display()))
    );
    if written.model.is_none() {
        println!(
            "  {}  {}",
            style::quiet("pick a model"),
            style::command(&format!("orrery models add {name} <model> --use"))
        );
    }
    Exit::Ok.exit()
}

/// `orrery providers remove <name>`: the table goes from the user layer, and
/// a sign-in stored for it with it.
fn remove(cli: &Cli, name: &str) -> ! {
    let Some(path) = user_config_path() else {
        fail(Exit::Kernel, "no home directory to keep the user config in");
    };
    let mut user = orrery_config::UserConfig::open(&path)
        .unwrap_or_else(|e| fail(Exit::Kernel, e))
        .tagged(orrery_config::journal::FLOW);
    if !user.providers().iter().any(|p| p == name) {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{name}` is not set up in {}", path.display()))
                .note("one a workspace sets up is that workspace's to remove")
                .step("see what is set up", "orrery providers"),
        );
    }
    // The stored sign-in goes with it: a token left behind for a setup that
    // no longer exists is one nobody can see or revoke.
    let resolved = crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref());
    let found = configured(&resolved.values, &resolved.profile.name)
        .into_iter()
        .find(|c| c.name == name);
    if let Some(c) = found
        && c.def.as_ref().is_some_and(|d| d.auth.is_some())
    {
        let state_dir = crate::cmd::session::state_dir(cli);
        if let Ok(auth) = orrery_harness::features::named_auth(name, &c.raw, &state_dir) {
            let _ = crate::cmd::session::runtime().block_on(auth.logout());
        }
    }
    user.remove_provider(name);
    if let Err(e) = user.save() {
        fail(Exit::Kernel, e);
    }
    if crate::cmd::layers::wants_json(cli) {
        println!(
            "{}",
            serde_json::json!({ "name": name, "state": "removed", "saved": path.display().to_string() })
        );
    } else {
        println!(
            "{} {}  {}",
            style::good("removed"),
            style::id(name),
            style::quiet(&format!("from {}", path.display()))
        );
    }
    Exit::Ok.exit()
}

/// `orrery providers status [name]`: whether each setup can be used, without
/// asking anyone anything and without dialling.
///
/// Exits 0 when every one reported is ready and 5 when one needs a key, so a
/// script can ask "can I run?" and get the answer a turn would.
fn status(cli: &Cli, only: Option<&str>) -> ! {
    let resolved = crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref());
    let set_up = configured(&resolved.values, &resolved.profile.name);
    let bare = |def: ProviderDef| Configured {
        name: def.id.clone(),
        raw: ProviderSettings::new(),
        instance: Instance::split(&def.id, &ProviderSettings::new()),
        def: Some(def),
    };
    let rows: Vec<Configured> = match only {
        Some(name) => match set_up.iter().find(|c| c.name == name) {
            Some(c) => vec![c.clone()],
            None => match orrery_harness::features::provider(name) {
                Some(def) => vec![bare(def)],
                None => fail_with(
                    Exit::Usage,
                    &kinds_report(Report::failure(format!(
                        "`{name}` is neither set up nor a provider this build has"
                    ))),
                ),
            },
        },
        // Nothing set up: every provider that takes a key, from what the
        // environment and a stored sign-in say.
        None if set_up.is_empty() => orrery_harness::features::providers()
            .into_iter()
            .filter(|d| d.auth.is_some())
            .map(bare)
            .collect(),
        None => set_up,
    };
    if rows.is_empty() {
        fail_with(
            Exit::Usage,
            &kinds_report(Report::failure(
                "nothing is set up, and nothing here takes a key",
            )),
        );
    }
    let json = crate::cmd::layers::wants_json(cli);
    let state_dir = crate::cmd::session::state_dir(cli);
    let runtime = crate::cmd::session::runtime();
    let mut code = Exit::Ok;
    for c in &rows {
        let key = runtime.block_on(key_from(c, &state_dir));
        let state = match &c.def {
            None => AuthState::NeedsLogin {
                reason: format!("this build has no `{}` provider", c.instance.kind),
            },
            Some(def) if def.auth.is_none() => AuthState::Anonymous,
            Some(_) => match orrery_harness::features::named_auth(&c.name, &c.raw, &state_dir) {
                Ok(auth) => runtime
                    .block_on(auth.state())
                    .unwrap_or_else(|e| fail(Exit::Kernel, e)),
                Err(e) => AuthState::NeedsLogin {
                    reason: e.to_string(),
                },
            },
        };
        // A key the table names and this shell does not have is missing, even
        // for a provider that would run without one: the setup asked for it.
        let state = match (&key, state) {
            (KeyFrom::Var { name, set: false }, AuthState::Anonymous) => AuthState::NeedsLogin {
                reason: format!("`${name}` is not set in this environment"),
            },
            (_, state) => state,
        };
        if !matches!(state, AuthState::Ready { .. } | AuthState::Anonymous) {
            code = Exit::NeedsLogin;
        }
        report(c, &key, &state, json);
    }
    code.exit()
}

/// One setup's standing: data on stdout, one object per line for `--json`.
fn report(c: &Configured, key: &KeyFrom, state: &AuthState, json: bool) {
    let name = &c.name;
    if json {
        let mut value = match state {
            AuthState::Ready {
                account,
                expires_at,
            } => serde_json::json!({
                "state": "ready", "account": account, "expires_at": expires_at,
            }),
            AuthState::Anonymous => serde_json::json!({ "state": "anonymous" }),
            AuthState::Expired => serde_json::json!({ "state": "expired" }),
            AuthState::NeedsLogin { reason } => {
                serde_json::json!({ "state": "needs-login", "reason": reason })
            }
            AuthState::Pending { user_code, .. } => {
                serde_json::json!({ "state": "pending", "user_code": user_code })
            }
            // `AuthState` is `#[non_exhaustive]`.
            other => serde_json::json!({ "state": format!("{other:?}") }),
        };
        value["name"] = serde_json::json!(name);
        // Kept for scripts written against the old `auth status`: the grant
        // was the provider's name, which is the setup's name now.
        value["grant"] = serde_json::json!(name);
        value["kind"] = serde_json::json!(c.instance.kind);
        value["key"] = serde_json::json!(key.words());
        println!("{value}");
        return;
    }
    // **Outcome, subject, detail**, the same way every time: a person reads
    // down the first column and stops at the one that is not green.
    let shown = style::id(&format!("`{name}`"));
    let from = style::quiet(&format!("· key {}", key.words()));
    match state {
        AuthState::Ready { account, .. } => {
            let who = account
                .as_deref()
                .map_or_else(String::new, |a| format!(" as {a}"));
            println!("{} {shown}{who} {from}", style::good("ready"));
        }
        AuthState::Anonymous => println!(
            "{} {shown} {}",
            style::good("ready"),
            style::quiet("· needs no key")
        ),
        AuthState::Expired => {
            println!(
                "{} {shown} {}",
                style::caution("expired"),
                style::quiet("· its sign-in ran out")
            );
            way_forward(c, key);
        }
        AuthState::NeedsLogin { reason } => {
            println!(
                "{} {shown}{} {from}",
                style::caution("no key for"),
                style::quiet(&format!(": {}", explanation(reason)))
            );
            way_forward(c, key);
        }
        AuthState::Pending { user_code, .. } => println!(
            "{} {}{}",
            style::quiet("waiting for"),
            style::id(&format!("`{user_code}`")),
            style::quiet(" to be entered")
        ),
        other => println!("{shown}{}", style::quiet(&format!(": {other:?}"))),
    }
}

/// A provider's reason, up to the command it names: the command it names is
/// printed as a line of its own below, spelled the way this build spells it.
fn explanation(reason: &str) -> &str {
    reason.find(": run `").map_or(reason, |at| &reason[..at])
}

/// The ways forward, one per line, set in the command colour so they are the
/// only things on their lines that look typeable.
fn way_forward(c: &Configured, key: &KeyFrom) {
    let mut rows: Vec<(String, String)> =
        vec![("set a key".to_owned(), format!("/providers {}", c.name))];
    let named = if c.instance.is_default() {
        String::new()
    } else {
        format!(" --name {}", c.name)
    };
    rows.push((
        "or".to_owned(),
        format!(
            "orrery providers add {}{named} --api-key <KEY|$VAR>",
            c.instance.kind
        ),
    ));
    if let KeyFrom::Var { name, set: false } = key {
        rows.push(("or set".to_owned(), name.clone()));
    } else if c.instance.is_default()
        && let Some(def) = &c.def
        && let Some(var) = def.vars.first()
    {
        rows.push(("or set".to_owned(), var.name.to_owned()));
    }
    let width = rows.iter().map(|(w, _)| w.len()).max().unwrap_or(0);
    for (what, typed) in rows {
        let label = format!("{what:<width$}");
        println!("  {}  {}", style::quiet(&label), style::command(&typed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_cut_at_its_aside() {
        let def = |label: &str| {
            ProviderDef::new(
                "x",
                label,
                std::sync::Arc::new(
                    |_: &ProviderSettings, _: &orrery_ext_api::def::ProviderCtx| {
                        Err(orrery_provider::ProviderError::BadRequest(
                            "unused".to_owned(),
                        ))
                    },
                ),
            )
        };
        assert_eq!(short_label(&def("Acme, on its own machine")), "Acme");
        assert_eq!(short_label(&def("Acme Cloud (native)")), "Acme Cloud");
        assert_eq!(short_label(&def("Plain")), "Plain");
        assert_eq!(key_label(&def("Acme (v2)")), "Acme API key");
    }

    #[test]
    fn a_setup_writes_kind_only_when_its_name_is_not_the_provider() {
        let mut user = orrery_config::UserConfig::open(
            tempfile::tempdir()
                .expect("a dir")
                .path()
                .join("config.toml"),
        )
        .expect("an empty document");
        Written {
            name: "groq".into(),
            kind: "generic".into(),
            base_url: Some("https://api.example.test/v1".into()),
            api_key: Some("$GROQ_KEY".into()),
            extra: vec![("contextLength".into(), "8192".into())],
            ..Written::default()
        }
        .write(&mut user);
        Written {
            name: "acme".into(),
            kind: "acme".into(),
            api_key: Some("k-1".into()),
            ..Written::default()
        }
        .write(&mut user);
        let text = user.render();
        assert!(text.contains("[providers.groq]"), "{text}");
        assert!(text.contains("kind = \"generic\""), "{text}");
        assert!(text.contains("apiKey = \"$GROQ_KEY\""), "{text}");
        assert!(text.contains("contextLength = \"8192\""), "{text}");
        assert_eq!(text.matches("kind =").count(), 1, "{text}");
    }

    #[test]
    fn a_key_in_the_file_is_described_without_its_value() {
        assert_eq!(KeyFrom::Config.words(), "in config.toml");
        let unset = KeyFrom::Var {
            name: "ORRERY_SURELY_UNSET".into(),
            set: false,
        };
        assert_eq!(unset.words(), "$ORRERY_SURELY_UNSET (not set)");
        assert!(!unset.usable());
        assert!(KeyFrom::NotNeeded.usable());
    }

    #[test]
    fn names_and_endpoints() {
        assert!(is_name("groq-2"));
        assert!(!is_name("two words"));
        assert!(!is_name(""));
        assert!(is_url("http://localhost:8080/v1"));
        assert!(!is_url("localhost:8080"));
        assert!(!is_url("http://"));
        assert_eq!(snake("contextLength"), "context_length");
    }
}
