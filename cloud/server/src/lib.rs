//! Orrery Cloud: the control plane that is also the web app (platform plan 03,
//! provisioner and billing from plan 07). REST + JSON under `/api/v1`.
//!
//! Every outside service is a trait in [`integrations`] or [`provider`], so the
//! whole server runs in tests with no network and no paid API.

use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

pub mod auth;
pub mod config;
pub mod crypto;
pub mod db;
pub mod error;
pub mod integrations;
pub mod provider;
pub mod routes;
pub mod testing;

use config::Config;
use crypto::Vault;
use db::Db;
use integrations::{BillingProvider, GitHubOAuth, Mailer, PushSender};
use provider::CloudProvider;

/// Wall clock in unix seconds, with an offset tests can move forward.
#[derive(Default)]
pub struct Clock {
    offset: AtomicI64,
}

impl Clock {
    pub fn now(&self) -> i64 {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or_default();
        secs + self.offset.load(Ordering::SeqCst)
    }
    pub fn advance(&self, secs: i64) {
        self.offset.fetch_add(secs, Ordering::SeqCst);
    }
}

pub struct Services {
    pub github: Option<Arc<dyn GitHubOAuth>>,
    pub mailer: Arc<dyn Mailer>,
    pub push: Arc<dyn PushSender>,
    pub billing: Arc<dyn BillingProvider>,
    pub provider: Option<Arc<dyn CloudProvider>>,
}

pub struct Inner {
    pub cfg: Config,
    pub db: Db,
    pub vault: Vault,
    pub clock: Clock,
    pub svc: Services,
}

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    pub fn new(cfg: Config, svc: Services) -> Result<Self, String> {
        let db = Db::open(&cfg.database_url)?;
        let vault = Vault::new(cfg.master_key);
        Ok(Self(Arc::new(Inner {
            cfg,
            db,
            vault,
            clock: Clock::default(),
            svc,
        })))
    }

    pub fn now(&self) -> i64 {
        self.clock.now()
    }
}

pub fn app(state: AppState) -> axum::Router {
    routes::router(state)
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}
