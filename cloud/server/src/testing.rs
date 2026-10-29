//! A server wired entirely to mocks: in-memory SQLite, mock GitHub, mail,
//! push, billing, cloud provider and relay hint. No network.

use std::sync::Arc;

use crate::config::Config;
use crate::integrations::{MemoryHint, MemoryMailer, MemoryPush, MockBilling, MockGitHub};
use crate::provider::MockProvider;
use crate::{AppState, Services};

pub struct TestApp {
    pub state: AppState,
    pub github: Arc<MockGitHub>,
    pub mailer: Arc<MemoryMailer>,
    pub push: Arc<MemoryPush>,
    pub billing: Arc<MockBilling>,
    pub provider: Arc<MockProvider>,
    pub hint: Arc<MemoryHint>,
}

impl TestApp {
    pub fn new() -> Self {
        Self::with(|_| {}, |_| {})
    }

    /// Change the config, then any service (a real SMTP mailer on a recording
    /// transport, Stripe against a mock server, …) before the state is built.
    pub fn with(cfg: impl FnOnce(&mut Config), svc: impl FnOnce(&mut Services)) -> Self {
        // Warnings and internal errors in the test's output (shown when it fails).
        let _ = tracing_subscriber::fmt()
            .with_test_writer()
            .with_env_filter("orrery_cloud=warn")
            .try_init();
        let github = Arc::new(MockGitHub::default());
        let mailer = Arc::new(MemoryMailer::default());
        let push = Arc::new(MemoryPush::default());
        let billing = Arc::new(MockBilling::default());
        let provider = Arc::new(MockProvider::default());
        let hint = Arc::new(MemoryHint::default());
        let mut services = Services {
            github: Some(github.clone()),
            mailer: mailer.clone(),
            push: push.clone(),
            billing: billing.clone(),
            provider: Some(provider.clone()),
            relay: hint.clone(),
        };
        let mut config = Config::for_tests();
        cfg(&mut config);
        svc(&mut services);
        let state = AppState::new(config, services).expect("test state");
        Self {
            state,
            github,
            mailer,
            push,
            billing,
            provider,
            hint,
        }
    }

    pub fn router(&self) -> axum::Router {
        crate::app(self.state.clone())
    }
}

impl Default for TestApp {
    fn default() -> Self {
        Self::new()
    }
}
