//! A provider **instance**: one `[providers.<name>]` table, served by the
//! provider its `kind` names (decision 0003).
//!
//! ```toml
//! [providers.vendorco]          # kind defaults to the table name
//! apiKey = "$VENDORCO_API_KEY"  # a variable's name: the file holds no secret
//!
//! [providers.team-gateway]
//! kind = "generic"              # a second setup of a provider that allows it
//! baseUrl = "https://gateway.example/v1"
//! apiKey = "sk-…"               # a literal: user layer only
//! ```
//!
//! Two keys are the host's, not the provider's, and are taken out before the
//! settings are handed over: `kind` picks the provider, and `apiKey` is
//! resolved here into the credential store the provider reads, so an
//! extension never holds a secret it was not issued (invariant 2).

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use orrery_ext_api::BrokerResult;
use orrery_ext_api::creds::CredStore;
use orrery_ext_api::def::{ProviderDef, ProviderSettings};
use orrery_provider::{
    Capabilities, ModelEvent, ModelList, ModelRequest, Provider, ProviderAuth, ProviderError,
    TokenCounter,
};
use tokio_util::sync::CancellationToken;

/// The settings key naming the provider that serves an instance.
pub const KIND: &str = "kind";
/// The settings key holding an instance's key (camelCase `apiKey` in the file).
pub const API_KEY: &str = "api_key";

/// Where an instance's key comes from, as configuration wrote it.
#[derive(Clone, PartialEq, Eq)]
pub enum KeyRef {
    /// The key itself.
    Literal(String),
    /// `$NAME`: the environment variable holding it.
    Var(String),
}

impl std::fmt::Debug for KeyRef {
    /// Never the value.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Literal(_) => f.write_str("Literal(••••)"),
            Self::Var(name) => write!(f, "Var(${name})"),
        }
    }
}

impl KeyRef {
    /// Read `apiKey` as written: `$NAME` is a reference, anything else the key.
    #[must_use]
    pub fn parse(written: &str) -> Option<Self> {
        let written = written.trim();
        if written.is_empty() {
            return None;
        }
        Some(match written.strip_prefix('$') {
            Some(name) => Self::Var(name.trim_matches(|c| c == '{' || c == '}').to_owned()),
            None => Self::Literal(written.to_owned()),
        })
    }

    /// The key, now. `None` for a variable that is not set (or is blank).
    #[must_use]
    pub fn resolve(&self) -> Option<String> {
        match self {
            Self::Literal(key) => Some(key.clone()),
            Self::Var(name) => std::env::var(name).ok().filter(|v| !v.trim().is_empty()),
        }
    }
}

/// One configured instance, split into what the host reads and what the
/// provider is handed.
#[derive(Clone, Debug)]
pub struct Instance {
    /// What configuration calls it: the table name.
    pub name: String,
    /// The provider id serving it.
    pub kind: String,
    /// Its key, when configuration gave one.
    pub key: Option<KeyRef>,
    /// Everything else, for the provider.
    pub settings: ProviderSettings,
}

impl Instance {
    /// Split one table.
    #[must_use]
    pub fn split(name: &str, settings: &ProviderSettings) -> Self {
        let kind = settings
            .get(KIND)
            .filter(|k| !k.trim().is_empty())
            .unwrap_or(name)
            .to_owned();
        let key = settings.get(API_KEY).and_then(KeyRef::parse);
        let rest = settings
            .iter()
            .filter(|(k, _)| *k != KIND && *k != API_KEY)
            .collect();
        Self {
            name: name.to_owned(),
            kind,
            key,
            settings: rest,
        }
    }

    /// Whether this is the provider's own table rather than a named setup.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.name == self.kind
    }

    /// The grant this instance's credential lives under: the provider's own
    /// for its default table, the instance's name for a named setup — so two
    /// setups of one provider never share a key or a logout.
    #[must_use]
    pub fn grant(&self, def: &ProviderDef) -> String {
        if self.is_default() {
            def.grant.clone()
        } else {
            self.name.clone()
        }
    }

    /// The store the provider reads: the configured key first, then the
    /// stored grant (OAuth tokens, earlier logins), then — for the provider's
    /// own table only — the variables it declares.
    #[must_use]
    pub fn store(&self, def: &ProviderDef, state_dir: &Path) -> Arc<dyn CredStore> {
        let grants: Arc<dyn CredStore> =
            Arc::new(crate::creds::UserGrants::for_state_dir(state_dir));
        let below: Arc<dyn CredStore> = if self.is_default() {
            let mut env = orrery_ext_api::creds::EnvCredStore::derived();
            if !def.vars.is_empty() {
                env = env.with(def.grant.clone(), def.vars.iter().copied());
            }
            Arc::new(crate::creds::ShellBehindSignIn {
                stored: grants,
                shell: Arc::new(env),
            })
        } else {
            Arc::new(Renamed {
                from: def.grant.clone(),
                to: self.name.clone(),
                inner: grants,
            })
        };
        Arc::new(ConfiguredKey {
            grant: def.grant.clone(),
            key: self.key.clone(),
            inner: below,
        })
    }
}

/// The configured key, answering for the provider's grant.
struct ConfiguredKey {
    grant: String,
    key: Option<KeyRef>,
    inner: Arc<dyn CredStore>,
}

#[async_trait]
impl CredStore for ConfiguredKey {
    async fn get(&self, grant: &str) -> BrokerResult<Option<String>> {
        match &self.key {
            // Configuration named the key: it is the answer, set or not. A
            // `$VAR` that is unset is a missing key, not a reason to reach for
            // a different one the person did not choose.
            Some(key) if grant == self.grant => Ok(key.resolve()),
            _ => self.inner.get(grant).await,
        }
    }

    async fn put(&self, grant: &str, secret: &str) -> BrokerResult<()> {
        self.inner.put(grant, secret).await
    }

    async fn clear(&self, grant: &str) -> BrokerResult<()> {
        self.inner.clear(grant).await
    }
}

/// A named setup's grant: the provider asks for its own grant, and gets the
/// instance's.
struct Renamed {
    from: String,
    to: String,
    inner: Arc<dyn CredStore>,
}

impl Renamed {
    fn map(&self, grant: &str) -> String {
        if grant == self.from {
            return self.to.clone();
        }
        match grant.strip_prefix(&format!("{}.", self.from)) {
            Some(part) => format!("{}.{part}", self.to),
            None => grant.to_owned(),
        }
    }
}

#[async_trait]
impl CredStore for Renamed {
    async fn get(&self, grant: &str) -> BrokerResult<Option<String>> {
        self.inner.get(&self.map(grant)).await
    }

    async fn put(&self, grant: &str, secret: &str) -> BrokerResult<()> {
        self.inner.put(&self.map(grant), secret).await
    }

    async fn clear(&self, grant: &str) -> BrokerResult<()> {
        self.inner.clear(&self.map(grant)).await
    }

    async fn has(&self, grant: &str) -> BrokerResult<bool> {
        self.inner.has(&self.map(grant)).await
    }
}

/// A provider answering to its instance's name.
pub(crate) struct Named {
    pub(crate) name: String,
    pub(crate) inner: Arc<dyn Provider>,
}

impl Provider for Named {
    fn context_ops(&self, model: &str) -> orrery_provider::ContextOps {
        self.inner.context_ops(model)
    }

    fn id(&self) -> &str {
        &self.name
    }

    fn capabilities(&self) -> &Capabilities {
        self.inner.capabilities()
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        self.inner.stream(req, cancel)
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        self.inner.counter()
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        self.inner.auth()
    }

    fn models(&self) -> ModelList {
        self.inner.models()
    }

    fn context_window(&self, model: &str) -> Option<u64> {
        self.inner.context_window(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> ProviderSettings {
        pairs.iter().map(|(k, v)| (*k, *v)).collect()
    }

    #[test]
    fn kind_defaults_to_the_table_and_host_keys_are_taken_out() {
        let own = Instance::split("vendorco", &settings(&[("model", "m"), ("api_key", "k")]));
        assert_eq!(own.kind, "vendorco");
        assert!(own.is_default());
        assert_eq!(own.key, Some(KeyRef::Literal("k".into())));
        assert_eq!(
            own.settings.get("api_key"),
            None,
            "the provider never sees the key"
        );
        assert_eq!(own.settings.model(), Some("m"));

        let named = Instance::split("team-gateway", &settings(&[("kind", "generic")]));
        assert_eq!(named.kind, "generic");
        assert!(!named.is_default());
        assert_eq!(named.settings.get("kind"), None);
    }

    #[test]
    fn a_dollar_is_a_variable_and_never_printed_as_a_value() {
        assert_eq!(KeyRef::parse("$MY_KEY"), Some(KeyRef::Var("MY_KEY".into())));
        assert_eq!(
            KeyRef::parse("${MY_KEY}"),
            Some(KeyRef::Var("MY_KEY".into()))
        );
        assert_eq!(KeyRef::parse("  "), None);
        assert_eq!(
            format!("{:?}", KeyRef::parse("sk-secret").unwrap()),
            "Literal(••••)"
        );
        assert_eq!(
            KeyRef::Var("ORRERY_TEST_SURELY_UNSET_VAR".into()).resolve(),
            None,
            "an unset variable is a missing key"
        );
    }

    #[tokio::test]
    async fn the_configured_key_answers_first_and_a_named_setup_has_its_own_grant() {
        use orrery_ext_api::creds::MemoryCredStore;
        let stored = Arc::new(MemoryCredStore::default());
        stored.put("team-gateway", "from-login").await.unwrap();

        let renamed: Arc<dyn CredStore> = Arc::new(Renamed {
            from: "generic".into(),
            to: "team-gateway".into(),
            inner: stored.clone(),
        });
        assert_eq!(
            renamed.get("generic").await.unwrap().as_deref(),
            Some("from-login")
        );

        let configured = ConfiguredKey {
            grant: "generic".into(),
            key: Some(KeyRef::Literal("from-config".into())),
            inner: renamed,
        };
        assert_eq!(
            configured.get("generic").await.unwrap().as_deref(),
            Some("from-config"),
            "config.toml wins over a stored login"
        );
        configured.put("generic", "token").await.unwrap();
        assert_eq!(
            stored.get("team-gateway").await.unwrap().as_deref(),
            Some("token"),
            "a login writes under the instance's own grant"
        );
    }
}
