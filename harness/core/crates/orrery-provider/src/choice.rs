//! Several ways in, offered as one.
//!
//! # Why this is a combinator and not a branch inside a provider
//!
//! A provider that can be signed in to two ways had nowhere to say so. The
//! Anthropic crate has *both* halves written and tested — [`ApiKeyAuth`] and
//! `DeviceCodeAuth` — and `anthropic_auth()` returned the device-code one,
//! hardcoded. So `orrery auth login anthropic` reached a flow whose client id
//! is a placeholder, while the key flow beside it, which works, was reachable
//! only by setting an undocumented environment variable.
//!
//! Composing them here keeps the rule the auth module opens with: **the
//! provider declares its own UI**. This asks one question — whose choices are
//! the providers' own [`AuthMethod::label`]s — and then gets out of the way.
//! It draws nothing else, and a provider offering one way is never asked at
//! all.
//!
//! [`ApiKeyAuth`]: https://docs.rs/orrery-ext-provider-anthropic

use std::sync::Arc;

use async_trait::async_trait;
use orrery_proto::{Choice, Surface, SurfaceKind};

use crate::auth::{AuthCtx, AuthMethod, AuthState, ProviderAuth};
use crate::error::ProviderError;

/// One way in: what it is called, and what implements it.
struct Way {
    method: AuthMethod,
    auth: Arc<dyn ProviderAuth>,
}

/// Several [`ProviderAuth`]s behind one, picked by the person signing in.
pub struct EitherAuth {
    ways: Vec<Way>,
    /// Mirrors `ways`, because [`ProviderAuth::methods`] hands back a slice.
    methods: Vec<AuthMethod>,
    prompt: String,
}

impl std::fmt::Debug for EitherAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EitherAuth")
            .field("methods", &self.methods)
            .finish_non_exhaustive()
    }
}

impl EitherAuth {
    /// An empty set, which is not yet valid: add ways with [`or`](Self::or).
    #[must_use]
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            ways: Vec::new(),
            methods: Vec::new(),
            prompt: prompt.into(),
        }
    }

    /// Offer one more way in.
    ///
    /// The `method` is what the person is shown and what `--method` matches;
    /// `auth` is what runs when they pick it. A method whose `id` is already
    /// offered replaces the earlier one, so a caller assembling this from
    /// layered configuration cannot end up with two identical choices.
    #[must_use]
    pub fn or(mut self, method: AuthMethod, auth: Arc<dyn ProviderAuth>) -> Self {
        if let Some(at) = self.methods.iter().position(|m| m.id == method.id) {
            self.ways[at] = Way { method, auth };
            self.methods[at] = method;
            return self;
        }
        self.ways.push(Way { method, auth });
        self.methods.push(method);
        self
    }

    /// The way whose `id` this is.
    fn by_id(&self, id: &str) -> Option<&Way> {
        self.ways.iter().find(|w| w.method.id == id)
    }

    /// The question, built from the providers' own labels.
    fn question(&self) -> Surface {
        Surface::new(SurfaceKind::Question {
            prompt: self.prompt.clone(),
            choices: self
                .methods
                .iter()
                .map(|m| Choice {
                    value: m.id.to_owned(),
                    label: m.label.to_owned(),
                })
                .collect(),
            multi: false,
            // An answer outside the offered set is not a method, so it cannot
            // be honoured: there would be nothing to run.
            free: false,
            default: self.methods.first().map(|m| m.id.to_owned()),
            deadline_ms: None,
        })
    }
}

#[async_trait]
impl ProviderAuth for EitherAuth {
    fn methods(&self) -> &[AuthMethod] {
        &self.methods
    }

    /// Ready when *any* way is ready: a person signed in by key is signed in.
    ///
    /// Otherwise the first way's answer, which carries that provider's own
    /// wording for what is missing.
    async fn state(&self) -> Result<AuthState, ProviderError> {
        let mut first = None;
        for way in &self.ways {
            let state = way.auth.state().await?;
            if matches!(state, AuthState::Ready { .. }) {
                return Ok(state);
            }
            if first.is_none() {
                first = Some(state);
            }
        }
        first.ok_or_else(|| ProviderError::Auth("no way to sign in was offered".to_owned()))
    }

    async fn login(&self, ctx: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        // One way in is not a choice, and a question with one answer is noise.
        if let [only] = &self.ways[..] {
            return only.auth.login(ctx).await;
        }
        let answer = ctx.ask(self.question()).await?;
        let picked = answer.as_str().map(str::to_owned).or_else(|| {
            answer
                .get("value")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        });
        let picked = picked.ok_or_else(|| {
            ProviderError::Auth("no sign-in method was chosen; nothing was stored".to_owned())
        })?;
        let way = self.by_id(picked.trim()).ok_or_else(|| {
            ProviderError::Auth(format!(
                "`{picked}` is not a way to sign in here; the ways are {}",
                self.methods
                    .iter()
                    .map(|m| m.id)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })?;
        way.auth.login(ctx).await
    }

    /// Renew whichever way is actually signed in.
    ///
    /// A key has nothing to renew and answers `Ready`, so this is the
    /// device-code half in every case that matters — without the caller having
    /// to know which half it got.
    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        let mut last = None;
        for way in &self.ways {
            if matches!(way.auth.state().await?, AuthState::Ready { .. }) {
                return way.auth.refresh().await;
            }
            last = Some(way);
        }
        match last {
            Some(way) => way.auth.refresh().await,
            None => Err(ProviderError::Auth(
                "no way to sign in was offered".to_owned(),
            )),
        }
    }

    /// Forget all of them.
    ///
    /// Signing out of the way you happen to have used would leave the other
    /// one's credential behind, and `auth status` would go on saying `ready`
    /// after a logout — which is the one thing a logout must not do.
    async fn logout(&self) -> Result<(), ProviderError> {
        let mut failed = None;
        for way in &self.ways {
            if let Err(error) = way.auth.logout().await {
                failed.get_or_insert(error);
            }
        }
        failed.map_or(Ok(()), Err)
    }
}
