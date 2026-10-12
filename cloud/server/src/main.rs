//! `orrery-cloud`: the control plane server. Configuration is the environment;
//! see `cloud/server/README.md`.

use std::sync::Arc;

use orrery_cloud::config::Config;
use orrery_cloud::integrations::{GitHubOAuth, GitHubWeb, LogMailer, LogPush, MockBilling};
use orrery_cloud::provider::{CloudProvider, Hetzner};
use orrery_cloud::{AppState, Services};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "orrery_cloud=info,info".into()),
        )
        .init();
    if let Err(e) = run().await {
        eprintln!("orrery-cloud: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cfg = Config::from_env()?;
    let http = reqwest::Client::builder()
        .user_agent("orrery-cloud")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("http client: {e}"))?;

    let github: Option<Arc<dyn GitHubOAuth>> =
        match (&cfg.github_client_id, &cfg.github_client_secret) {
            (Some(id), Some(secret)) => Some(Arc::new(GitHubWeb::new(
                id.clone(),
                secret.clone(),
                http.clone(),
            ))),
            _ => {
                tracing::warn!(
                    "GitHub sign-in is off: set GITHUB_CLIENT_ID and GITHUB_CLIENT_SECRET"
                );
                None
            }
        };
    let provider: Option<Arc<dyn CloudProvider>> = match &cfg.hetzner_token {
        Some(t) => Some(Arc::new(Hetzner::new(t.clone(), http.clone()))),
        None => {
            tracing::warn!("cloud instances are off: set HETZNER_TOKEN");
            None
        }
    };
    if cfg.smtp_url.is_some() {
        tracing::warn!(
            "SMTP_URL is set but the SMTP sender is not built yet; sign-in mails go to the log"
        );
    }
    tracing::warn!("billing uses the recording mock: no Stripe calls are made yet");

    let bind = cfg.bind;
    let svc = Services {
        github,
        mailer: Arc::new(LogMailer),
        push: Arc::new(LogPush),
        billing: Arc::new(MockBilling::default()),
        provider,
    };
    let state = AppState::new(cfg, svc)?;
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(%bind, "orrery-cloud listening");
    axum::serve(listener, orrery_cloud::app(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| e.to_string())
}
