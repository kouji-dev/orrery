//! Signing in, declared as UI rather than drawn as UI.
//!
//! `login` describes its steps as [`Surface`]s through [`AuthCtx`], so one flow
//! serves ratatui, Ink, the desktop app and `--json`, and a profile with
//! `consent = "never"` fails rather than prompting.

use async_trait::async_trait;
use orrery_proto::{AuthVar, Surface};

use crate::error::ProviderError;

/// One way in, as the provider describes it.
///
/// # Why this is data and not a bare tag
///
/// It was `enum AuthMethod { ApiKey, OAuth }`, which cannot answer either
/// question a person actually asks. *What do I call this?* — "Anthropic API
/// key" and "Sign in with browser" are the provider's words, not a shape's.
/// *Which variable do I set?* — a provider reading `ANTHROPIC_API_KEY` and one
/// reading `GOOGLE_CLOUD_PROJECT` were the same tag, so `auth status` could
/// name neither and the stepper had nothing to offer.
///
/// The fields are `&'static str` so a provider keeps declaring
/// `const METHODS: &[AuthMethod]`, which is how every one of them already does
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AuthMethod {
    /// What `--method` takes, and what a ledger line records. Stable.
    pub id: &'static str,
    /// What a person is shown. The provider's own words.
    pub label: &'static str,
    /// What kind of way in this is, **in the provider's own words**.
    ///
    /// # Why this is a string and not an enum
    ///
    /// It was `enum AuthKind { ApiKey, OAuth }`, and that enum was a taxonomy
    /// of the two providers core happened to ship. A provider signing with
    /// application-default credentials, a workload identity, a mutual-TLS
    /// certificate or a signed JWT had no variant, and could not get one
    /// without an edit to this crate — which is the precise thing an extension
    /// seam exists to make unnecessary. So `"adc"` and `"workload-identity"`
    /// need no core change, and core holds no opinion about what the set is.
    ///
    /// Core supplies the mechanism — carry this, show it, let `--method`
    /// select on [`id`](Self::id) — and never matches on it. `"api-key"` and
    /// `"oauth"` are what [`api_key`](Self::api_key) and [`oauth`](Self::oauth)
    /// write, and are conventions rather than a closed set.
    pub kind: &'static str,
    /// The environment variables this method reads, most preferred first.
    ///
    /// Empty is meaningful: a flow that ends in a stored token reads no
    /// variable, and `auth status` must not invent one.
    ///
    /// Each entry says more than a name: whether the provider can work without
    /// it, and whether it may be shown to a person. See
    /// [`AuthVar`](orrery_proto::AuthVar).
    pub vars: &'static [AuthVar],
}

impl AuthMethod {
    /// A long-lived key, read from `vars`. `kind` is `"api-key"`.
    #[must_use]
    pub const fn api_key(id: &'static str, label: &'static str, vars: &'static [AuthVar]) -> Self {
        Self {
            id,
            label,
            kind: "api-key",
            vars,
        }
    }

    /// A flow ending in a token this harness stores and refreshes. `kind` is
    /// `"oauth"`, and it reads no variable.
    #[must_use]
    pub const fn oauth(id: &'static str, label: &'static str) -> Self {
        Self {
            id,
            label,
            kind: "oauth",
            vars: &[],
        }
    }

    /// A way in core has never heard of, named by whoever implements it.
    ///
    /// This is the constructor that makes the free-form `kind` usable: a
    /// provider declaring `"adc"` or `"workload-identity"` writes it here and
    /// touches nothing in this crate.
    #[must_use]
    pub const fn new(
        id: &'static str,
        label: &'static str,
        kind: &'static str,
        vars: &'static [AuthVar],
    ) -> Self {
        Self {
            id,
            label,
            kind,
            vars,
        }
    }
}

/// Where a provider's credentials stand.
///
/// # It is serialised, because a client has to draw it
///
/// The `auth.state` view binding (`orrery-ext-api`'s §6.7 floor) renders this
/// from **data**: the tag below is the wire contract between this enum and that
/// renderer, which is why the shape is pinned by a test in this file rather
/// than left to whatever serde happened to emit. Before this, the only consumer
/// was the kernel's refusal string, so a device-code login could only reach a
/// person as prose somebody had scraped.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(
    tag = "state",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum AuthState {
    /// No credential is configured, and none is needed.
    Anonymous,
    /// Good to go.
    Ready {
        /// Who we are, when the provider says.
        account: Option<String>,
        /// Unix seconds at which this stops being true.
        expires_at: Option<u64>,
    },
    /// A credential is needed and there is not one.
    ///
    /// A turn that starts here is refused at `provider.before` with a typed
    /// error the client renders as a login prompt — never a stall mid-pass
    /// waiting on a browser. That check belongs to the kernel; this crate only
    /// reports the state.
    NeedsLogin {
        /// What to tell the person.
        reason: String,
    },
    /// There was a credential and it has run out.
    Expired,
    /// A device-code login is running and is waiting on the person.
    ///
    /// The variant carries everything a client needs to draw the wait, because
    /// the alternative is each client inventing its own: the code to type, the
    /// page to type it on, when it stops being valid, and how often the flow is
    /// polling. `login` returns this only when it is handed back before the
    /// person finished — a flow that runs to completion returns
    /// [`AuthState::Ready`].
    Pending {
        /// What the person types at [`verification_uri`](Self::Pending::verification_uri).
        user_code: String,
        /// Where they type it.
        verification_uri: String,
        /// The same page with the code already filled in, when the provider
        /// offers one. A client shows this as the link and keeps `user_code`
        /// visible anyway, because the two can be opened on different devices.
        verification_uri_complete: Option<String>,
        /// Unix seconds at which the code stops working.
        expires_at: u64,
        /// How long the flow waits between polls, as the **server** stated it.
        /// A client that draws a countdown draws this one, so what it shows and
        /// what the flow does cannot drift.
        interval_secs: u64,
    },
}

/// The client's side of a login: one question, one answer.
///
/// Implemented by the transport's client bridge (plan 08). A profile that
/// refuses to prompt implements it by returning
/// [`ProviderError::Auth`].
#[async_trait]
pub trait AuthCtx: Send + Sync {
    /// Put a surface in front of whoever is driving, and wait for the answer.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when there is nobody to ask, or the person
    /// declined.
    async fn ask(&self, surface: Surface) -> Result<serde_json::Value, ProviderError>;

    /// Put a surface in front of whoever is driving and **carry on**.
    ///
    /// [`ask`](Self::ask) blocks for an answer, which is wrong for the two
    /// things a login most needs to show: a device code, which the person
    /// types somewhere else while the flow polls, and the guidance before a
    /// step ("run `gcloud auth application-default login`, then give me the
    /// project"). Both are told, not asked. Routing them through `ask` would
    /// stall the flow waiting for an answer that is never coming.
    ///
    /// The default does nothing, which is the honest behaviour for a driver
    /// with nowhere to draw — `--json` piped to a file, a profile with
    /// `consent = "never"`, an eval run. Progress a nobody cannot see is not
    /// an error; a *question* nobody can answer still is, which is why `ask`
    /// has no default.
    async fn notify(&self, surface: Surface) {
        let _ = surface;
    }
}

/// A provider's credential lifecycle.
#[async_trait]
pub trait ProviderAuth: Send + Sync {
    /// The ways in.
    fn methods(&self) -> &[AuthMethod];

    /// Where we stand, without side effects.
    ///
    /// # Errors
    ///
    /// Only for a broker that could not be reached — a *missing* credential is
    /// [`AuthState::NeedsLogin`], not an error.
    async fn state(&self) -> Result<AuthState, ProviderError>;

    /// Run the login flow, asking `ctx` for anything it needs.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when the flow cannot complete.
    async fn login(&self, ctx: &dyn AuthCtx) -> Result<AuthState, ProviderError>;

    /// Renew. **Idempotent under concurrent passes**: two passes refreshing at
    /// once must not produce two credentials or two browser windows.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when renewal is impossible; the caller's answer
    /// is [`AuthState::NeedsLogin`].
    async fn refresh(&self) -> Result<AuthState, ProviderError>;

    /// Forget the credential.
    ///
    /// # Errors
    ///
    /// Only for a broker that could not be reached.
    async fn logout(&self) -> Result<(), ProviderError>;
}

#[cfg(test)]
mod tests {
    use super::{AuthMethod, AuthState};
    use orrery_proto::AuthVar;

    /// The point of a free-form `kind`: a provider that signs with something
    /// core has never heard of names it itself, in one `const`, without an
    /// edit to this crate. Under the old `enum AuthKind` this method was
    /// unspellable.
    #[test]
    fn a_method_declares_its_own_words() {
        const ADC: &[AuthMethod] = &[AuthMethod::new(
            "adc",
            "Application default credentials",
            "adc",
            &[
                AuthVar::public("GOOGLE_APPLICATION_CREDENTIALS", "credentials"),
                AuthVar::public("GOOGLE_CLOUD_PROJECT", "project").optional(),
            ],
        )];

        let [only] = ADC else { panic!("one way in") };
        assert_eq!(only.kind, "adc");
        assert_eq!(only.vars[0].name, "GOOGLE_APPLICATION_CREDENTIALS");
        assert_eq!(
            only.vars[0].grant_name("some-cloud"),
            "some-cloud.credentials"
        );
        assert!(!only.vars[1].required);

        // The two conventions core ships are just strings as well, so nothing
        // here is privileged over `"adc"`.
        const KEY: &[AuthVar] = &[AuthVar::secret("X_API_KEY")];
        assert_eq!(AuthMethod::api_key("api-key", "A key", KEY).kind, "api-key");
        assert_eq!(AuthMethod::oauth("device-code", "Sign in").kind, "oauth");
        // A flow ending in a stored token reads no variable, and nothing may
        // invent one for it.
        assert!(AuthMethod::oauth("device-code", "Sign in").vars.is_empty());
    }

    /// The wire shape the `auth.state` view binding reads. A rename here
    /// without a rename there would leave a client drawing "nothing to show"
    /// for a login prompt, which is exactly the failure this pins.
    #[test]
    fn the_tagged_shape_is_the_contract() {
        let pending = AuthState::Pending {
            user_code: "WDJB-MJHT".to_owned(),
            verification_uri: "https://example.test/device".to_owned(),
            verification_uri_complete: None,
            expires_at: 1_800,
            interval_secs: 5,
        };
        let value = serde_json::to_value(&pending).expect("it serialises");
        assert_eq!(value["state"], "pending");
        assert_eq!(value["userCode"], "WDJB-MJHT");
        assert_eq!(value["verificationUri"], "https://example.test/device");
        assert_eq!(value["intervalSecs"], 5);

        assert_eq!(
            serde_json::to_value(AuthState::NeedsLogin {
                reason: "no key".to_owned()
            })
            .expect("it serialises")["state"],
            "needs-login"
        );
        assert_eq!(
            serde_json::to_value(AuthState::Anonymous).expect("it serialises")["state"],
            "anonymous"
        );

        let back: AuthState = serde_json::from_value(value).expect("it round-trips");
        assert_eq!(back, pending);
    }
}
