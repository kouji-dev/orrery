//! Which models the configured providers serve, asked of all of them at once.
//!
//! # Why this is here and not in each caller
//!
//! Two things ask the question — `orrery models` and the interactive client's
//! `/model` picker — and they have to agree, row for row, or a model one of
//! them offers is a model the other says does not exist. Both call [`list`].
//!
//! # A provider that is down is a row, not a failure
//!
//! Every provider is asked concurrently, each under its own timeout, and the
//! answer is per provider: a list, "this one cannot list", or what went wrong.
//! Ollama not running must not stop a person from picking their hosted model,
//! and must not be hidden either — it is a row that says why.

use std::path::Path;
use std::time::Duration;

use orrery_ext_api::def::ProviderSettings;
use orrery_provider::ModelInfo;

use crate::ProviderChoice;

/// What a model the server does not list says about itself.
const NOT_LISTED: &str = "not on the server yet";

/// How long one provider gets to answer before its row says so.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(4);

/// The least a provider that starts a local program gets: `claude` starts three
/// times to list its models, once each for its version, its login and `initialize`.
const PROGRAM_TIMEOUT: Duration = Duration::from_secs(30);

/// A provider with a login command runs a program on this machine, not a server.
fn deadline(has_login_command: bool, timeout: Duration) -> Duration {
    if has_login_command {
        timeout.max(PROGRAM_TIMEOUT)
    } else {
        timeout
    }
}

/// What one provider said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listed {
    /// It answered with these.
    Models(Vec<ModelInfo>),
    /// It has no way to list; a model id has to be typed.
    CannotList,
    /// It was asked and could not answer, in words.
    Failed(String),
    /// It answered, and refused the credential it was asked with.
    Refused(String),
}

/// One configured provider's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// The provider id, as configuration names it.
    pub id: String,
    /// The provider's own words for itself.
    pub label: String,
    /// The model its settings name, if they name one.
    pub configured: Option<String>,
    /// The models a person added to it by hand (`models = [...]`).
    pub saved: Vec<String>,
    /// What it said.
    pub listed: Listed,
}

impl Listing {
    /// Every model id worth offering for this provider: what it listed, or the
    /// configured one when it could not list, so a server that is down still
    /// leaves its last choice pickable — then the ones added by hand.
    ///
    /// An added model the provider listed is simply one of its rows. One it
    /// did **not** list says so, because a model the server does not have is
    /// a turn that fails: it may need fetching on the server first.
    #[must_use]
    pub fn offered(&self) -> Vec<ModelInfo> {
        let mut out = match &self.listed {
            Listed::Models(models) => {
                let mut out = models.clone();
                if let Some(configured) = &self.configured
                    && !out.iter().any(|m| &m.id == configured)
                {
                    let mut info = ModelInfo::new(configured.clone());
                    info.label = Some(NOT_LISTED.to_owned());
                    out.insert(0, info);
                }
                out
            }
            Listed::CannotList | Listed::Failed(_) | Listed::Refused(_) => self
                .configured
                .iter()
                .cloned()
                .map(ModelInfo::new)
                .collect(),
        };
        let listed = matches!(self.listed, Listed::Models(_));
        for model in &self.saved {
            if out.iter().any(|m| &m.id == model) {
                continue;
            }
            let mut info = ModelInfo::new(model.clone());
            if listed {
                info.label = Some(NOT_LISTED.to_owned());
            }
            out.push(info);
        }
        out
    }
}

/// Ask one provider, built from these settings, for its models.
///
/// Building a provider dials nothing, so an id this build does not have is the
/// only thing that fails before the request: it comes back as a `Failed` row.
pub async fn list_one(
    id: &str,
    settings: &ProviderSettings,
    saved: &[String],
    state_dir: &Path,
    timeout: Duration,
) -> Listing {
    let def = crate::features::provider(id);
    let timeout = deadline(
        def.as_ref().is_some_and(|d| d.login_command.is_some()),
        timeout,
    );
    let label = def.map_or_else(|| id.to_owned(), |def| def.label);
    let configured = settings.model().map(str::to_owned);
    let choice = ProviderChoice::Named {
        id: id.to_owned(),
        settings: settings.clone(),
    };
    let listed = match crate::provider_for(&choice, state_dir) {
        Err(e) => Listed::Failed(e.to_string()),
        Ok(provider) => match tokio::time::timeout(timeout, provider.models()).await {
            Err(_) => Listed::Failed(format!("no answer in {}s", timeout.as_secs())),
            // The transport's own words for a refused connection name a URL and
            // a library; what a person needs is whether the server is up.
            Ok(Err(orrery_provider::ProviderError::Connection(_))) => {
                Listed::Failed("not reachable: is it running?".to_owned())
            }
            Ok(Err(orrery_provider::ProviderError::Auth(why))) => Listed::Refused(why),
            Ok(Err(e)) => Listed::Failed(e.to_string()),
            Ok(Ok(None)) => Listed::CannotList,
            Ok(Ok(Some(models))) => {
                remember(&models);
                Listed::Models(models)
            }
        },
    };
    Listing {
        id: id.to_owned(),
        label,
        configured,
        saved: saved.to_vec(),
        listed,
    }
}

/// The windows the latest listings reported, by model id (decision 0070):
/// the live source of a model's window, after configuration.
static LIVE: std::sync::LazyLock<parking_lot::RwLock<std::collections::HashMap<String, u64>>> =
    std::sync::LazyLock::new(Default::default);

/// Keep the windows a listing reported; a model it listed without one keeps
/// what an earlier listing said.
pub fn remember(models: &[ModelInfo]) {
    let (mut live, mut outputs) = (LIVE.write(), OUTPUTS.write());
    for m in models {
        if let Some(tokens) = m.context_window.filter(|t| *t > 0) {
            live.insert(m.id.clone(), tokens);
        }
        if let Some(tokens) = m.max_output.filter(|t| *t > 0) {
            outputs.insert(m.id.clone(), tokens);
        }
    }
}

/// The output limits the latest listings reported, by model id (audit item 74).
static OUTPUTS: std::sync::LazyLock<parking_lot::RwLock<std::collections::HashMap<String, u64>>> =
    std::sync::LazyLock::new(Default::default);

/// The window the latest listing reported for `model`, if one did.
#[must_use]
pub fn listed_window(model: &str) -> Option<u64> {
    LIVE.read().get(model).copied()
}

/// The output limit the latest listing reported for `model`, if one did.
#[must_use]
pub fn listed_output(model: &str) -> Option<u64> {
    OUTPUTS.read().get(model).copied()
}

/// Ask every configured provider at once. Rows come back in the order given.
pub async fn list(
    configured: &[(String, ProviderSettings)],
    saved: &std::collections::BTreeMap<String, Vec<String>>,
    state_dir: &Path,
    timeout: Duration,
) -> Vec<Listing> {
    futures_util::future::join_all(configured.iter().map(|(id, settings)| {
        let added = saved.get(id).map_or(&[][..], Vec::as_slice);
        list_one(id, settings, added, state_dir, timeout)
    }))
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_program_gets_longer_than_a_server() {
        assert_eq!(deadline(false, DEFAULT_TIMEOUT), DEFAULT_TIMEOUT);
        assert_eq!(deadline(true, DEFAULT_TIMEOUT), PROGRAM_TIMEOUT);
        let longer = PROGRAM_TIMEOUT * 2;
        assert_eq!(
            deadline(true, longer),
            longer,
            "never shortens what was asked"
        );
    }

    #[tokio::test]
    async fn an_id_this_build_lacks_is_a_row_that_says_so() {
        let dir = tempfile::tempdir().expect("a state dir");
        let rows = list(
            &[(
                "no-such-provider".to_owned(),
                ProviderSettings::new().with("model", "m"),
            )],
            &std::collections::BTreeMap::from([(
                "no-such-provider".to_owned(),
                vec!["added-1".to_owned()],
            )]),
            dir.path(),
            DEFAULT_TIMEOUT,
        )
        .await;
        assert_eq!(rows.len(), 1);
        assert!(matches!(rows[0].listed, Listed::Failed(_)), "{rows:?}");
        assert_eq!(
            rows[0].offered(),
            [ModelInfo::new("m"), ModelInfo::new("added-1")],
            "the configured model and the added one stay pickable"
        );
    }

    #[test]
    fn the_configured_model_leads_when_the_server_does_not_list_it() {
        let row = Listing {
            id: "p".to_owned(),
            label: "P".to_owned(),
            configured: Some("custom".to_owned()),
            saved: Vec::new(),
            listed: Listed::Models(vec![ModelInfo::new("a"), ModelInfo::new("b")]),
        };
        let ids: Vec<String> = row.offered().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["custom", "a", "b"]);
    }

    #[test]
    fn an_added_model_the_server_does_not_list_says_so() {
        let row = Listing {
            id: "p".to_owned(),
            label: "P".to_owned(),
            configured: None,
            saved: vec!["a".to_owned(), "new-1".to_owned()],
            listed: Listed::Models(vec![ModelInfo::new("a"), ModelInfo::new("b")]),
        };
        let offered = row.offered();
        let ids: Vec<&str> = offered.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            ["a", "b", "new-1"],
            "listed first, added after, no twice"
        );
        assert_eq!(
            offered[0].label, None,
            "added and listed is just a listed model"
        );
        assert!(
            offered[2]
                .label
                .as_deref()
                .is_some_and(|l| l.contains("not on the server")),
            "{offered:?}"
        );
    }
}
