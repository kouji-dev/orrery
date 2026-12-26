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
pub mod currency;
pub mod db;
pub mod drain;
pub mod error;
pub mod events;
pub mod export;
pub mod fake_hetzner;
pub mod integrations;
pub mod jobs;
pub mod mail;
pub mod metrics;
pub mod provider;
pub mod rotate;
pub mod routes;
pub mod sizes;
pub mod sql;
pub mod stripe;
pub mod testing;
pub mod unpaid;
pub mod web;
pub mod webpush;

use config::Config;
use crypto::Vault;
use db::Db;
use integrations::{BillingProvider, GitHubOAuth, Mailer, PushSender, RelayHint};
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
    /// Wakes a node through the relay when there is work for it.
    pub relay: Arc<dyn RelayHint>,
}

pub struct Inner {
    pub cfg: Config,
    pub db: Db,
    pub vault: Vault,
    pub clock: Clock,
    pub svc: Services,
    pub limiter: web::RateLimiter,
    /// Counters behind `GET /metrics` ([`metrics`]).
    pub metrics: Arc<metrics::Metrics>,
    /// Set by a shutdown signal or `POST /admin/drain` ([`drain`]).
    pub drain: Arc<drain::Drain>,
    /// This process among the replicas: what holds a [`jobs`] lease
    /// (`HOSTNAME`, the pod's name, plus a part of its own per start).
    pub replica: String,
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
    pub fn new(cfg: Config, mut svc: Services) -> Result<Self, String> {
        let db = Db::open(&cfg.database_url)?;
        // Pushes and relay hints are counted for `/metrics`, whatever sends them.
        let metrics = Arc::new(metrics::Metrics::default());
        svc.relay.use_presence(&db);
        svc.push = Arc::new(metrics::CountedPush {
            inner: svc.push,
            metrics: metrics.clone(),
        });
        svc.relay = Arc::new(metrics::CountedHint {
            inner: svc.relay,
            metrics: metrics.clone(),
        });
        let vault = Vault::new(cfg.master_key);
        let limiter = web::RateLimiter::new(cfg.rate_limit_per_minute);
        Ok(Self(Arc::new(Inner {
            cfg,
            db,
            vault,
            clock: Clock::default(),
            svc,
            limiter,
            metrics,
            drain: Arc::new(drain::Drain::default()),
            replica: format!(
                "{}-{}",
                std::env::var("HOSTNAME").unwrap_or_else(|_| "cloud".into()),
                &new_id()[24..]
            ),
        })))
    }

    pub fn now(&self) -> i64 {
        self.clock.now()
    }
}

/// The whole server: the API, health, the web app, and what wraps them ([`web`]).
pub fn app(state: AppState) -> axum::Router {
    web::wrap(routes::router(state.clone()), state)
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}
