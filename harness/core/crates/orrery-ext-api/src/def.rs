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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
        Self { creds }
    }

    /// Where this provider's credential lives.
    #[must_use]
    pub fn creds(&self) -> Arc<dyn CredStore> {
        Arc::clone(&self.creds)
    }
}

/// Build one provider from the settings configuration gave.
pub type BuildProvider =
    Arc<dyn Fn(&ProviderSettings, &ProviderCtx) -> Result<Arc<dyn Provider>, ProviderError> + Send + Sync>;

/// Build the login for one provider.
pub type BuildAuth = Arc<dyn Fn(&ProviderCtx) -> Arc<dyn ProviderAuth> + Send + Sync>;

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
        }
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
