//! A server wired entirely to mocks: in-memory SQLite, mock GitHub, mail,
//! push, billing and cloud provider. No network.

use std::sync::Arc;

use crate::config::Config;
use crate::integrations::{MemoryMailer, MemoryPush, MockBilling, MockGitHub};
use crate::provider::MockProvider;
use crate::{AppState, Services};

pub struct TestApp {
    pub state: AppState,
    pub github: Arc<MockGitHub>,
    pub mailer: Arc<MemoryMailer>,
    pub push: Arc<MemoryPush>,
    pub billing: Arc<MockBilling>,
    pub provider: Arc<MockProvider>,
}

impl TestApp {
    pub fn new() -> Self {
        let github = Arc::new(MockGitHub::default());
        let mailer = Arc::new(MemoryMailer::default());
        let push = Arc::new(MemoryPush::default());
        let billing = Arc::new(MockBilling::default());
        let provider = Arc::new(MockProvider::default());
        let svc = Services {
            github: Some(github.clone()),
            mailer: mailer.clone(),
            push: push.clone(),
            billing: billing.clone(),
            provider: Some(provider.clone()),
        };
        let state = AppState::new(Config::for_tests(), svc).expect("test state");
        Self {
            state,
            github,
            mailer,
            push,
            billing,
            provider,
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
