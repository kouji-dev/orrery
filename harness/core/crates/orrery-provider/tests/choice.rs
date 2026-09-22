//! `EitherAuth`: several ways in, offered as one.
//!
//! The defect these pin: `anthropic_auth()` returned the device-code flow
//! hardcoded, so `orrery auth login anthropic` reached a flow whose client id
//! is a placeholder while the API-key flow beside it — written, tested and
//! working — could only be used by setting an undocumented variable.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use orrery_proto::{Surface, SurfaceKind};
use orrery_provider::{
    AuthCtx, AuthMethod, AuthState, AuthVar, EitherAuth, ProviderAuth, ProviderError,
};

/// A way in that records whether it was the one chosen.
struct Spy {
    name: &'static str,
    ready: bool,
    logins: AtomicUsize,
    logouts: AtomicUsize,
}

impl Spy {
    fn new(name: &'static str, ready: bool) -> Arc<Self> {
        Arc::new(Self {
            name,
            ready,
            logins: AtomicUsize::new(0),
            logouts: AtomicUsize::new(0),
        })
    }
}

#[async_trait]
impl ProviderAuth for Spy {
    fn methods(&self) -> &[AuthMethod] {
        &[]
    }

    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(match self.ready {
            true => AuthState::Ready {
                account: Some(self.name.to_owned()),
                expires_at: None,
            },
            false => AuthState::NeedsLogin {
                reason: format!("`{}` has no credential", self.name),
            },
        })
    }

    async fn login(&self, _ctx: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        self.logins.fetch_add(1, Ordering::SeqCst);
        Ok(AuthState::Ready {
            account: Some(self.name.to_owned()),
            expires_at: None,
        })
    }

    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        self.state().await
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        self.logouts.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// A driver that answers every question with one fixed value, and counts.
struct Answers {
    with: serde_json::Value,
    asked: AtomicUsize,
    told: AtomicUsize,
}

impl Answers {
    fn new(with: serde_json::Value) -> Self {
        Self {
            with,
            asked: AtomicUsize::new(0),
            told: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl AuthCtx for Answers {
    async fn ask(&self, _surface: Surface) -> Result<serde_json::Value, ProviderError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Ok(self.with.clone())
    }

    async fn notify(&self, _surface: Surface) {
        self.told.fetch_add(1, Ordering::SeqCst);
    }
}

fn key() -> AuthMethod {
    const VARS: &[AuthVar] = &[AuthVar::secret("ANTHROPIC_API_KEY")];
    AuthMethod::api_key("api-key", "Paste an API key", VARS)
}

fn device() -> AuthMethod {
    AuthMethod::oauth("device-code", "Sign in with a device code")
}

#[tokio::test]
async fn the_chosen_way_is_the_one_that_runs() {
    let paste = Spy::new("api-key", false);
    let code = Spy::new("device-code", false);
    let either = EitherAuth::new("How do you want to sign in?")
        .or(key(), Arc::clone(&paste) as Arc<dyn ProviderAuth>)
        .or(device(), Arc::clone(&code) as Arc<dyn ProviderAuth>);

    let ctx = Answers::new(serde_json::json!("device-code"));
    either.login(&ctx).await.expect("it signs in");

    assert_eq!(code.logins.load(Ordering::SeqCst), 1, "the chosen way ran");
    assert_eq!(
        paste.logins.load(Ordering::SeqCst),
        0,
        "and the other one did not"
    );
    assert_eq!(ctx.asked.load(Ordering::SeqCst), 1, "it asked exactly once");
}

/// A question with one answer is noise, so it is not asked.
#[tokio::test]
async fn one_way_in_is_not_a_question() {
    let paste = Spy::new("api-key", false);
    let either = EitherAuth::new("How do you want to sign in?")
        .or(key(), Arc::clone(&paste) as Arc<dyn ProviderAuth>);

    let ctx = Answers::new(serde_json::Value::Null);
    either.login(&ctx).await.expect("it signs in");

    assert_eq!(paste.logins.load(Ordering::SeqCst), 1);
    assert_eq!(
        ctx.asked.load(Ordering::SeqCst),
        0,
        "nothing was asked, because there was nothing to choose"
    );
}

/// DEFECT this guards: signing out of the way you happened to use would leave
/// the other one's credential behind, and `auth status` would go on saying
/// `ready` after a logout.
#[tokio::test]
async fn logout_forgets_every_way_not_just_the_one_used() {
    let paste = Spy::new("api-key", true);
    let code = Spy::new("device-code", false);
    let either = EitherAuth::new("How?")
        .or(key(), Arc::clone(&paste) as Arc<dyn ProviderAuth>)
        .or(device(), Arc::clone(&code) as Arc<dyn ProviderAuth>);

    either.logout().await.expect("it signs out");

    assert_eq!(paste.logouts.load(Ordering::SeqCst), 1);
    assert_eq!(code.logouts.load(Ordering::SeqCst), 1);
}

/// Signed in by key is signed in, whichever way was offered first.
#[tokio::test]
async fn ready_by_any_way_is_ready() {
    let paste = Spy::new("api-key", false);
    let code = Spy::new("device-code", true);
    let either = EitherAuth::new("How?")
        .or(key(), paste as Arc<dyn ProviderAuth>)
        .or(device(), code as Arc<dyn ProviderAuth>);

    assert!(matches!(
        either.state().await.expect("state"),
        AuthState::Ready { .. }
    ));
}

/// An answer that is not one of the offered ids names what the ways were,
/// rather than failing with "no method chosen" and leaving the person guessing.
#[tokio::test]
async fn an_answer_outside_the_set_says_what_the_set_was() {
    let either = EitherAuth::new("How?")
        .or(key(), Spy::new("api-key", false) as Arc<dyn ProviderAuth>)
        .or(
            device(),
            Spy::new("device-code", false) as Arc<dyn ProviderAuth>,
        );

    let ctx = Answers::new(serde_json::json!("carrier-pigeon"));
    let error = either.login(&ctx).await.expect_err("it refuses");
    let said = error.to_string();
    assert!(
        said.contains("carrier-pigeon"),
        "it quotes the answer: {said}"
    );
    assert!(said.contains("api-key"), "and names the ways: {said}");
    assert!(said.contains("device-code"), "both of them: {said}");
}

/// The question is built from the providers' own labels, not from the shape.
#[tokio::test]
async fn the_question_offers_the_providers_own_words() {
    let seen: Arc<std::sync::Mutex<Option<Surface>>> = Arc::new(std::sync::Mutex::new(None));

    struct Capture(Arc<std::sync::Mutex<Option<Surface>>>);
    #[async_trait]
    impl AuthCtx for Capture {
        async fn ask(&self, surface: Surface) -> Result<serde_json::Value, ProviderError> {
            *self.0.lock().expect("the lock") = Some(surface);
            Ok(serde_json::json!("api-key"))
        }
    }

    let either = EitherAuth::new("How do you want to sign in to Anthropic?")
        .or(key(), Spy::new("api-key", false) as Arc<dyn ProviderAuth>)
        .or(
            device(),
            Spy::new("device-code", false) as Arc<dyn ProviderAuth>,
        );
    either
        .login(&Capture(Arc::clone(&seen)))
        .await
        .expect("it signs in");

    let surface = seen.lock().expect("the lock").clone().expect("it asked");
    let SurfaceKind::Question {
        prompt,
        choices,
        free,
        ..
    } = surface.kind
    else {
        panic!("a choice of method is a Question: {:?}", surface.kind)
    };
    assert_eq!(prompt, "How do you want to sign in to Anthropic?");
    assert_eq!(choices[0].label, "Paste an API key");
    assert_eq!(choices[0].value, "api-key");
    assert_eq!(choices[1].label, "Sign in with a device code");
    // An answer outside the set is not a method: there would be nothing to run.
    assert!(!free);
}
