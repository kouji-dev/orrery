//! A provider, as an extension **declares** it rather than as core hardcodes it.
//!
//! # What this replaces
//!
//! `ProviderChoice` was a closed enum with an `Anthropic` variant and an
//! `OpenAiCompat` variant, and `orrery-harness` held one function per vendor
//! plus the base URL, the default model and the grant name for each. Adding
//! Gemini meant editing five core files and a cargo feature — none of which is
//! available to somebody outside this repository. Their provider was always
//! the one the match had no arm for.
//!
//! A [`ProviderDef`] moves every one of those facts to the crate that knows
//! them. Core keeps the *capability* — "a provider" — and learns nothing about
//! who implements it.
//!
//! # The settings are opaque on purpose
//!
//! [`ProviderSettings`] is the `[provider]` table handed over **unread**. Core
//! does not know what `base_url` means, that `ollama` listens on 11434, or that
//! a missing model should become `claude-sonnet-4-5`. A provider with no
//! `base_url` applies its own default, which is the one place that default
//! belongs — and the only place it cannot drift from the code that dials it.
//!
//! # Why here and not in `orrery-provider`
//!
//! Because this is the **door**: it sits beside `ToolDef`, which is the same
//! kind of thing for the one capability that already had a seam. It also needs
//! [`CredStore`], which lives here, and moving that would drag the broker
//! error types with it. `orrery-ext-api` gains a dependency on
//! `orrery-provider`; the reverse edge does not exist, so there is no cycle.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task A1.

use std::collections::BTreeMap;
use std::sync::Arc;

use orrery_proto::AuthVar;

use orrery_provider::{Provider, ProviderAuth, ProviderError};

use crate::creds::CredStore;

/// The `[provider]` table, as data nobody in core interprets.
///
/// A `BTreeMap` rather than a struct with `model` and `base_url` fields,
/// because the moment core names a field it has an opinion about what a
/// provider needs — and the next provider needs a different one. The two
/// accessors below exist for convenience, not for privilege: a provider is
/// free to ignore both and read its own keys.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct ProviderSettings {
    values: BTreeMap<String, String>,
}

impl ProviderSettings {
    /// Nothing configured. A provider that needs nothing works from here.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set one key.
    #[must_use]
    pub fn with(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.values.insert(key.into(), value.into());
        self
    }

    /// One key, if configuration carried it.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// The model id, which is the one key every provider so far reads.
    ///
    /// A convenience over [`get`](Self::get), and deliberately returns
    /// `Option`: **core has no default model.** A provider that wants one
    /// supplies its own.
    #[must_use]
    pub fn model(&self) -> Option<&str> {
        self.get("model")
    }

    /// Where the API lives, when configuration pinned one.
    ///
    /// `None` means "your own default", not "the first-party origin" — core
    /// does not know what that would be.
    #[must_use]
    pub fn base_url(&self) -> Option<&str> {
        self.get("base_url")
    }

    /// Every key, for a provider reading its own.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.values.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// `reasoning`: how hard the model thinks (decision 0049). `None` when
    /// unset, which leaves it to the provider's own default or its older key.
    ///
    /// The capability is named here; which wire parameter a level becomes is
    /// each provider's.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] for anything but the four levels, naming
    /// them and the key, so a typo fails when the provider is built rather
    /// than as a 400 from the first turn.
    pub fn reasoning(&self) -> Result<Option<Reasoning>, ProviderError> {
        let Some(raw) = self.get(REASONING).map(str::trim).filter(|v| !v.is_empty()) else {
            return Ok(None);
        };
        Reasoning::parse(raw).map(Some).ok_or_else(|| {
            ProviderError::BadRequest(format!(
                "`reasoning = \"{raw}\"` is not a level: use {} in [providers.<name>], \
                 or leave it unset",
                Reasoning::CHOICES.join(", ")
            ))
        })
    }
}

/// The settings key every provider reads for [`Reasoning`] (decision 0049).
pub const REASONING: &str = "reasoning";

/// How hard a model thinks before it answers: the `reasoning` key.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Reasoning {
    /// No reasoning, or as little as the model allows.
    Off,
    /// A little.
    Low,
    /// Some.
    Medium,
    /// A lot.
    High,
}

impl Reasoning {
    /// The values the key accepts, in the order a picker shows them.
    pub const CHOICES: &'static [&'static str] = &["off", "low", "medium", "high"];

    /// One level, case-insensitive; `none` reads as `off`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        Some(match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Self::Off,
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            _ => return None,
        })
    }

    /// The word, as written in `config.toml`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

impl<K: Into<String>, V: Into<String>> FromIterator<(K, V)> for ProviderSettings {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Self {
            values: iter
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        }
    }
}

/// What a provider is handed when it is built.
///
/// # Why a store and not a state directory
///
/// The obvious signature took `&Path` — it is what `grant_store` takes and
/// what every first-party builder already had. It is the wrong thing to hand
/// over: a path invites a provider to write its own file *beside* the grants
/// instead of into them, and a credential nobody can revoke through the broker
/// is the failure the broker exists to prevent. A store can only do what the
/// policy allows, and every read of it is ledgered.
#[derive(Clone)]
pub struct ProviderCtx {
    creds: Arc<dyn CredStore>,
    broker: Option<Arc<dyn crate::BrokerFacade>>,
}

impl std::fmt::Debug for ProviderCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never what is in it, and never whether anything is: that leaks
        // whether an endpoint is authenticated, which is not this type's to
        // tell.
        f.debug_struct("ProviderCtx").finish_non_exhaustive()
    }
}

impl ProviderCtx {
    /// A context over one credential store.
    #[must_use]
    pub fn new(creds: Arc<dyn CredStore>) -> Self {
        Self {
            creds,
            broker: None,
        }
    }

    /// Give it the broker its files are read through: set when the provider
    /// runs in its own process (plan 39 P7), where `std::fs` is not its to use.
    #[must_use]
    pub fn with_broker(mut self, broker: Arc<dyn crate::BrokerFacade>) -> Self {
        self.broker = Some(broker);
        self
    }

    /// The broker, when the host gave one.
    #[must_use]
    pub fn broker(&self) -> Option<Arc<dyn crate::BrokerFacade>> {
        self.broker.clone()
    }

    /// Where this provider's credential lives.
    #[must_use]
    pub fn creds(&self) -> Arc<dyn CredStore> {
        Arc::clone(&self.creds)
    }
}

/// Build one provider from the settings configuration gave.
pub type BuildProvider = Arc<
    dyn Fn(&ProviderSettings, &ProviderCtx) -> Result<Arc<dyn Provider>, ProviderError>
        + Send
        + Sync,
>;

/// Build the login for one provider.
///
/// It takes the same settings the build does, because a login has
/// configuration of its own: an authorization server on loopback is what
/// a test points `authUrl` at, and a `BuildAuth` that
/// could not be told would have left that flag with nowhere to go.
pub type BuildAuth =
    Arc<dyn Fn(&ProviderSettings, &ProviderCtx) -> Arc<dyn ProviderAuth> + Send + Sync>;

/// What follows the colon for a provider that takes a model and an endpoint.
pub const DEFAULT_FORM: &str = "<model>[@<base-url>]";

/// Whether setting a provider up asks for an endpoint (decision 0003).
///
/// Declared by the provider, because only it knows: Gemini's API lives at one
/// address and asking for it is a question with one answer; a local server
/// usually listens where it always does; a generic OpenAI-compatible endpoint
/// is nothing until somebody says where it is.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Endpoint {
    /// Never asked. The provider dials this; `baseUrl` may still override it
    /// by hand (a proxy, a test server).
    Fixed(String),
    /// Offered with this default, among the advanced settings.
    Default(String),
    /// Always asked: there is no sensible default.
    Required,
}

/// One setting a provider reads from its table, offered on its setup page so
/// that what can be written by hand can also be set there (decision 0003).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct SettingSpec {
    /// The key as written in `config.toml` (camelCase), e.g. `contextLength`.
    pub key: String,
    /// What a person is shown.
    pub label: String,
    /// One line on what it does and what the default is.
    pub help: String,
    /// The values it accepts, when it is a choice. Empty means free text.
    pub choices: Vec<String>,
}

impl SettingSpec {
    /// A free-text setting.
    #[must_use]
    pub fn new(key: impl Into<String>, label: impl Into<String>, help: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            help: help.into(),
            choices: Vec::new(),
        }
    }

    /// Accept only these values.
    #[must_use]
    pub fn one_of(mut self, choices: &[&str]) -> Self {
        self.choices = choices.iter().map(|c| (*c).to_owned()).collect();
        self
    }

    /// The `reasoning` setting (decision 0049), with this provider's own line
    /// on what a level becomes.
    #[must_use]
    pub fn reasoning(help: impl Into<String>) -> Self {
        Self::new(REASONING, "Reasoning", help).one_of(Reasoning::CHOICES)
    }
}

/// One provider an extension contributes.
///
/// The `id` is what configuration names — `provider.kind = "<id>"` and
/// `--provider <id>:...` — and what the manifest must declare under
/// `providers`, so a contribution nobody supplies is caught at load rather
/// than discovered by a turn.
#[derive(Clone)]
pub struct ProviderDef {
    /// What configuration names. Stable; a rename is a breaking change for
    /// every profile that pinned it.
    pub id: String,
    /// What a person is shown when asked to choose. The provider's own words.
    pub label: String,
    /// The grant its credential lives under.
    ///
    /// The provider's to choose, because it is also what names the variable
    /// its key is read from — see [`AuthVar`].
    pub grant: String,
    /// The variables this provider reads, when it reads any.
    ///
    /// Declared here as well as on each [`AuthMethod`](crate::AuthMethod) so
    /// that `auth status` can name them for a provider that has no login at
    /// all — a local server wants no key and still reads one if it is there.
    pub vars: &'static [AuthVar],
    /// Make one.
    pub build: BuildProvider,
    /// Its login, if it has one.
    ///
    /// `None` means "needs no credential", which is the honest answer for a
    /// model on the same machine — and is not the same as "has a login that
    /// always fails".
    pub auth: Option<BuildAuth>,
    /// What follows the colon in `--provider <id>:…`, for the help text.
    ///
    /// Generated help rather than a hand-kept table is the whole point of
    /// task B4 — the two copies core held had already drifted, and one of them
    /// never learned `gemini`. A provider whose argument is not a model says so
    /// here, which is why the fixture's form is a path.
    pub form: String,
    /// Whether and how setting it up asks for an endpoint.
    pub endpoint: Endpoint,
    /// Where a person gets a key, shown on the key step. `None` for a
    /// provider that needs none.
    pub key_help: Option<String>,
    /// Whether it may be set up several times under different names
    /// (`[providers.<name>] kind = "<id>"`): a generic endpoint may, a vendor
    /// with one API need not.
    pub multi: bool,
    /// The settings its table takes beyond the model, the endpoint and the
    /// key: what its setup page offers under "advanced".
    pub settings: Vec<SettingSpec>,
    /// What its models cost (decision 0019). Empty for a provider that
    /// cannot know: a generic endpoint could be anyone's gateway.
    pub prices: PriceSheet,
    /// How many tokens each of its models holds: what a footer's context
    /// meter is measured against. Empty for a provider that cannot know; a
    /// model it does not list has no known window, never a guessed one.
    pub windows: WindowSheet,
    /// What it can do, as data, when that does not depend on its settings:
    /// what a host shows for it before building one. A provider in its own
    /// process sends this over the wire, so `None` there means the host
    /// assumes a conservative default.
    pub capabilities: Option<orrery_provider::Capabilities>,
    /// What it can carry out for the context, per model prefix, first match
    /// wins (decision 0115 §6). Empty: nothing, and the kernel edits the
    /// request instead. Applies only to the provider's own endpoint.
    pub context: Vec<(String, orrery_provider::ContextOps)>,
    /// Its OAuth sign-in, declared, for the host to run: a provider in its
    /// own process never sees the authorization code or either token
    /// (decision 0066 open question 1, answered (b)).
    pub oauth: Option<OAuthDecl>,
    /// A login the person runs themselves, in a terminal, for a provider that
    /// holds no credential at all. Its `models` says whether it worked: a
    /// refusal that names this command is "not logged in yet".
    pub login_command: Option<String>,
    /// What the screen before using a [`login_command`](Self::login_command)
    /// provider warns of.
    pub login_warning: Option<String>,
    /// That screen's last line.
    pub login_foot: Option<String>,
}

/// An OAuth authorization-code sign-in with PKCE, as data: everything but the
/// client, which is configuration (`oauthClientId`, decision 0003 point 7).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthDecl {
    /// Where the person approves.
    pub authorize_url: String,
    /// Where a code, or a refresh token, is exchanged.
    pub token_url: String,
    /// What is asked for.
    pub scopes: Vec<String>,
    /// The loopback port the redirect URI names; `0` takes any free one.
    pub redirect_port: u16,
    /// The loopback path the redirect URI names, e.g. `/callback`.
    pub redirect_path: String,
    /// The token endpoint takes a form body; otherwise JSON.
    #[serde(default)]
    pub form: bool,
    /// Extra query parameters on the authorize URL.
    #[serde(default)]
    pub authorize_params: Vec<(String, String)>,
    /// The code exchange also carries `state`.
    #[serde(default)]
    pub state_in_exchange: bool,
}

/// What a provider's models cost, and where that was read.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PriceSheet {
    /// The page the prices were read from.
    pub source: String,
    /// When, as `YYYY-MM-DD`.
    pub as_of: String,
    /// One price per model or `prefix*`.
    pub models: Vec<ModelPrice>,
}

impl PriceSheet {
    /// Prices read from `source` on `as_of`.
    #[must_use]
    pub fn from(source: impl Into<String>, as_of: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            as_of: as_of.into(),
            models: Vec::new(),
        }
    }

    /// Every model this server runs costs nothing: it runs on the person's
    /// own machine.
    #[must_use]
    pub fn free() -> Self {
        Self::from("runs on your own machine", "").with(ModelPrice::new("*", 0, 0))
    }

    /// Add one model's price.
    #[must_use]
    pub fn with(mut self, price: ModelPrice) -> Self {
        self.models.push(price);
        self
    }
}

/// How many tokens each of a provider's models holds, and where that was
/// read: data, the way [`PriceSheet`] is.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WindowSheet {
    /// The page the windows were read from.
    pub source: String,
    /// When, as `YYYY-MM-DD`.
    pub as_of: String,
    /// One window per model or `prefix*`.
    pub models: Vec<ModelWindow>,
}

/// One model's context window, in tokens.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelWindow {
    /// The model id, or a prefix ending in `*` for dated ids.
    pub model: String,
    /// The tokens it holds: prompt and answer together.
    pub tokens: u64,
}

impl WindowSheet {
    /// Windows read from `source` on `as_of`.
    #[must_use]
    pub fn from(source: impl Into<String>, as_of: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            as_of: as_of.into(),
            models: Vec::new(),
        }
    }

    /// Add one model's window.
    #[must_use]
    pub fn with(mut self, model: impl Into<String>, tokens: u64) -> Self {
        self.models.push(ModelWindow {
            model: model.into(),
            tokens,
        });
        self
    }

    /// The window this sheet has for `model`: an exact id before a prefix, a
    /// longer prefix before a shorter one, the same rule prices follow.
    /// `models/` (Gemini's spelling) is ignored. `None` when the sheet does
    /// not list it — never a guess.
    #[must_use]
    pub fn window(&self, model: &str) -> Option<u64> {
        let model = model.strip_prefix("models/").unwrap_or(model);
        self.models
            .iter()
            .filter_map(|w| {
                let rank = match w.model.strip_suffix('*') {
                    Some(prefix) => model.starts_with(prefix).then_some(prefix.len()),
                    None => (w.model == model).then_some(usize::MAX),
                }?;
                Some((rank, w.tokens))
            })
            .fold(
                None,
                |best: Option<(usize, u64)>, (rank, tokens)| match best {
                    Some((b, _)) if b >= rank => best,
                    _ => Some((rank, tokens)),
                },
            )
            .map(|(_, tokens)| tokens)
            .filter(|t| *t > 0)
    }
}

/// One model's price, in **micro-USD per million tokens**: `$0.50 / MTok` is
/// `500_000`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelPrice {
    /// The model id, or a prefix ending in `*` for dated ids.
    pub model: String,
    /// Per million tokens sent.
    pub input: u64,
    /// Per million tokens received.
    pub output: u64,
    /// Per million tokens read from the prompt cache; `None` bills them as
    /// input.
    pub cached: Option<u64>,
    /// What a request whose prompt is longer than `over` tokens costs
    /// instead (Claude Haiku 5.5 above 100K). Absent: one price at any length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long: Option<LongPrompt>,
}

/// A model's price for a long prompt, per million tokens like [`ModelPrice`].
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LongPrompt {
    /// Prompts longer than this many tokens (cache hits included) cost this.
    pub over: u64,
    /// Per million tokens sent.
    pub input: u64,
    /// Per million tokens received.
    pub output: u64,
    /// Per million tokens read from the prompt cache; `None` bills them as input.
    pub cached: Option<u64>,
}

impl ModelPrice {
    /// A model's input and output price.
    #[must_use]
    pub fn new(model: impl Into<String>, input: u64, output: u64) -> Self {
        Self {
            model: model.into(),
            input,
            output,
            cached: None,
            long: None,
        }
    }

    /// Its price for cached input.
    #[must_use]
    pub fn cached(mut self, cached: u64) -> Self {
        self.cached = Some(cached);
        self
    }

    /// What it costs instead when the prompt is longer than `long.over`.
    #[must_use]
    pub fn long(mut self, long: LongPrompt) -> Self {
        self.long = Some(long);
        self
    }
}

impl std::fmt::Debug for ProviderDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderDef")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("grant", &self.grant)
            .field("signs_in", &self.auth.is_some())
            .finish_non_exhaustive()
    }
}

impl ProviderDef {
    /// A provider that needs no credential.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, build: BuildProvider) -> Self {
        let id = id.into();
        Self {
            grant: id.clone(),
            id,
            label: label.into(),
            vars: &[],
            build,
            auth: None,
            form: DEFAULT_FORM.to_owned(),
            endpoint: Endpoint::Required,
            key_help: None,
            multi: false,
            settings: Vec::new(),
            prices: PriceSheet::default(),
            windows: WindowSheet::default(),
            capabilities: None,
            context: Vec::new(),
            oauth: None,
            login_command: None,
            login_warning: None,
            login_foot: None,
        }
    }

    /// Declare a login the person runs themselves: `claude auth login`.
    #[must_use]
    pub fn with_login_command(mut self, command: &str) -> Self {
        self.login_command = Some(command.to_owned());
        self
    }

    /// What the screen before using it warns of, and its last line.
    #[must_use]
    pub fn with_login_notes(mut self, warning: &str, foot: &str) -> Self {
        self.login_warning = Some(warning.to_owned());
        self.login_foot = Some(foot.to_owned());
        self
    }

    /// Declare its OAuth sign-in, which the host runs and renews.
    #[must_use]
    pub fn with_oauth(mut self, oauth: OAuthDecl) -> Self {
        self.oauth = Some(oauth);
        self
    }

    /// Declare what it can do, whatever its settings.
    #[must_use]
    pub fn with_capabilities(mut self, capabilities: orrery_provider::Capabilities) -> Self {
        self.capabilities = Some(capabilities);
        self
    }

    /// What it can carry out for the context, per model prefix.
    #[must_use]
    pub fn with_context(mut self, context: Vec<(String, orrery_provider::ContextOps)>) -> Self {
        self.context = context;
        self
    }

    /// Declare what its models cost (decision 0019).
    #[must_use]
    pub fn with_prices(mut self, prices: PriceSheet) -> Self {
        self.prices = prices;
        self
    }

    /// Declare how many tokens its models hold.
    #[must_use]
    pub fn with_windows(mut self, windows: WindowSheet) -> Self {
        self.windows = windows;
        self
    }

    /// Say whether setting it up asks for an endpoint.
    #[must_use]
    pub fn with_endpoint(mut self, endpoint: Endpoint) -> Self {
        self.endpoint = endpoint;
        self
    }

    /// Say where a person gets a key.
    #[must_use]
    pub fn with_key_help(mut self, help: impl Into<String>) -> Self {
        self.key_help = Some(help.into());
        self
    }

    /// Allow several named setups of it.
    #[must_use]
    pub fn multi(mut self) -> Self {
        self.multi = true;
        self
    }

    /// Declare a setting its table takes.
    #[must_use]
    pub fn with_setting(mut self, setting: SettingSpec) -> Self {
        self.settings.push(setting);
        self
    }

    /// Say what follows the colon, when it is not a model id.
    #[must_use]
    pub fn with_form(mut self, form: impl Into<String>) -> Self {
        self.form = form.into();
        self
    }

    /// Hold the credential under a name other than the id.
    #[must_use]
    pub fn with_grant(mut self, grant: impl Into<String>) -> Self {
        self.grant = grant.into();
        self
    }

    /// Declare the variables this provider reads.
    #[must_use]
    pub fn with_vars(mut self, vars: &'static [AuthVar]) -> Self {
        self.vars = vars;
        self
    }

    /// Give it a login.
    #[must_use]
    pub fn with_auth(mut self, auth: BuildAuth) -> Self {
        self.auth = Some(auth);
        self
    }
}

/// The same opaque table, under a name that does not say "provider".
///
/// A session store and a grader are configured exactly the way a provider is —
/// a table core hands over without reading — so they share the type rather
/// than each growing a near-copy of it.
pub type Settings = ProviderSettings;

/// What a session store is handed when it is opened.
///
/// A directory and nothing else: the store owns its own file layout under it,
/// and core has no opinion about whether that is one database, three, or a
/// socket to something already running.
#[derive(Clone, Debug)]
pub struct StoreCtx {
    state_dir: std::path::PathBuf,
}

impl StoreCtx {
    /// A context rooted at the state directory `--state-dir` named.
    #[must_use]
    pub fn new(state_dir: impl Into<std::path::PathBuf>) -> Self {
        Self {
            state_dir: state_dir.into(),
        }
    }

    /// Where this store may keep its files.
    #[must_use]
    pub fn state_dir(&self) -> &std::path::Path {
        &self.state_dir
    }
}

/// Open one session store from the settings configuration gave.
pub type BuildStore = Arc<
    dyn Fn(
            &StoreCtx,
            &Settings,
        ) -> Result<Arc<dyn orrery_session::SessionStore>, orrery_session::SessionError>
        + Send
        + Sync,
>;

/// One session store an extension contributes.
///
/// The `session` slot is a singleton in a manifest, so an extension declares at
/// most one — but the *registry* holds every build's worth, and configuration
/// names which by id. That is what replaces `StoreChoice::Sqlite`: core kept a
/// variant naming a database engine, which is exactly the thing a third party
/// could never add a variant to.
#[derive(Clone)]
pub struct StoreDef {
    /// What configuration names.
    pub id: String,
    /// What a person is shown. The store's own words.
    pub label: String,
    /// Open one.
    pub build: BuildStore,
}

impl std::fmt::Debug for StoreDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoreDef")
            .field("id", &self.id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl StoreDef {
    /// A store under the id configuration names it by.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, build: BuildStore) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            build,
        }
    }
}

/// What a grader is handed when it is built.
///
/// Everything a grader could need from the running system, and nothing it
/// could reach around: the broker is how it spawns and reads, the store is how
/// it sees a transcript, and the judge is the provider an operator bound for
/// scoring. Each is optional because a build that has none of them still has
/// graders that work without them.
#[derive(Clone)]
pub struct GraderCtx {
    broker: Arc<dyn crate::BrokerFacade>,
    store: Option<Arc<dyn orrery_session::SessionStore>>,
    judge: Option<(Arc<dyn Provider>, String)>,
}

impl std::fmt::Debug for GraderCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraderCtx")
            .field("transcripts", &self.store.is_some())
            .field("judge", &self.judge.as_ref().map(|(_, model)| model))
            .finish_non_exhaustive()
    }
}

impl GraderCtx {
    /// A context over the one door out of an extension.
    #[must_use]
    pub fn new(broker: Arc<dyn crate::BrokerFacade>) -> Self {
        Self {
            broker,
            store: None,
            judge: None,
        }
    }

    /// Where a transcript can be read back from.
    #[must_use]
    pub fn with_store(mut self, store: Option<Arc<dyn orrery_session::SessionStore>>) -> Self {
        self.store = store;
        self
    }

    /// The provider bound for scoring, and the model to score with.
    #[must_use]
    pub fn with_judge(mut self, judge: Option<(Arc<dyn Provider>, String)>) -> Self {
        self.judge = judge;
        self
    }

    /// The broker every effect goes through.
    #[must_use]
    pub fn broker(&self) -> Arc<dyn crate::BrokerFacade> {
        Arc::clone(&self.broker)
    }

    /// The transcript store, when the caller had one.
    #[must_use]
    pub fn store(&self) -> Option<Arc<dyn orrery_session::SessionStore>> {
        self.store.clone()
    }

    /// The judge, when one was bound.
    #[must_use]
    pub fn judge(&self) -> Option<(Arc<dyn Provider>, String)> {
        self.judge.clone()
    }
}

/// Build one grader, or decline.
///
/// `None` is not a failure: the model grader needs a judge, and a build with
/// none of them is a build with two free graders rather than a broken one.
pub type BuildGrader =
    Arc<dyn Fn(&GraderCtx) -> Option<Arc<dyn orrery_grader::Grader>> + Send + Sync>;

/// One grader an extension contributes.
///
/// The same shape as [`ProviderDef`], for the same reason: `graders` has been
/// declarable in `[provides]` since plan 06 and nothing could hold one, so the
/// three first-party graders were reached by a function in the facade that
/// named their crate.
#[derive(Clone)]
pub struct GraderDef {
    /// What a suite file names.
    pub id: String,
    /// What a person is shown.
    pub label: String,
    /// Make one, if this build can.
    pub build: BuildGrader,
}

impl std::fmt::Debug for GraderDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraderDef")
            .field("id", &self.id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl GraderDef {
    /// A grader under the id a suite names it by.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, build: BuildGrader) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            build,
        }
    }
}

#[cfg(test)]
mod reasoning_tests {
    use super::*;

    #[test]
    fn reasoning_is_four_levels_or_unset() {
        assert_eq!(ProviderSettings::new().reasoning().unwrap(), None);
        let of = |v: &str| ProviderSettings::new().with(REASONING, v).reasoning();
        assert_eq!(of("high").unwrap(), Some(Reasoning::High));
        assert_eq!(of(" Medium ").unwrap(), Some(Reasoning::Medium));
        assert_eq!(of("none").unwrap(), Some(Reasoning::Off));
        assert_eq!(of("").unwrap(), None);
        let err = of("max").unwrap_err().to_string();
        assert!(err.contains("off, low, medium, high"), "{err}");
        assert!(err.contains("reasoning"), "{err}");
    }

    #[test]
    fn the_setting_offers_the_four_levels() {
        let spec = SettingSpec::reasoning("how hard it thinks");
        assert_eq!(spec.key, "reasoning");
        assert_eq!(spec.choices, ["off", "low", "medium", "high"]);
    }
}

#[cfg(test)]
mod window_tests {
    use super::WindowSheet;

    #[test]
    fn a_window_is_looked_up_like_a_price_and_an_unlisted_model_has_none() {
        let sheet = WindowSheet::from("a page", "2026-10-15")
            .with("vendorco-large", 200_000)
            .with("vendorco-large-1m", 1_000_000)
            .with("vendorco-*", 32_000)
            .with("vendorco-large-20*", 180_000)
            .with("broken", 0);
        assert_eq!(sheet.window("vendorco-large"), Some(200_000), "exact");
        assert_eq!(
            sheet.window("vendorco-large-1m"),
            Some(1_000_000),
            "exact beats prefix"
        );
        assert_eq!(
            sheet.window("vendorco-large-20251001"),
            Some(180_000),
            "longer prefix wins"
        );
        assert_eq!(sheet.window("vendorco-small"), Some(32_000), "prefix");
        assert_eq!(
            sheet.window("models/vendorco-large"),
            Some(200_000),
            "Gemini's spelling"
        );
        assert_eq!(
            sheet.window("someone-else"),
            None,
            "unlisted: unknown, not guessed"
        );
        assert_eq!(sheet.window("broken"), None, "a zero window is no window");
        assert_eq!(WindowSheet::default().window("vendorco-large"), None);
    }
}
