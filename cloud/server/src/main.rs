//! `orrery-cloud`: the control plane server. Configuration is the environment;
//! see `cloud/README.md` (deploy) and `cloud/server/README.md` (API).
//!
//! ```text
//! orrery-cloud [serve]      run the server (the default)
//! orrery-cloud rotate-key   re-wrap every data key: CLOUD_MASTER_KEY → CLOUD_NEW_MASTER_KEY
//! orrery-cloud vapid-keys   print a fresh VAPID key pair for Web Push
//! orrery-cloud healthcheck  exit 0 when the local server answers /readyz (container health)
//! orrery-cloud migrate-to-postgres --from <sqlite path> --to <postgres url>
//!                           copy a SQLite store into an empty Postgres one, once (plan 13)
//! ```

use std::net::SocketAddr;
use std::sync::Arc;

use orrery_cloud::config::{Config, parse_master_key};
use orrery_cloud::integrations::{
    BillingProvider, GitHubOAuth, GitHubWeb, HttpRelayHint, LogMailer, LogPush, Mailer,
    MockBilling, NoHint, PushSender, RelayHint,
};
use orrery_cloud::mail::{NoMailer, SmtpMailer, smtp_host};
use orrery_cloud::provider::{CloudProvider, Hetzner};
use orrery_cloud::stripe::Stripe;
use orrery_cloud::webpush::{Vapid, WebPushSender};
use orrery_cloud::{AppState, Services};

#[tokio::main]
async fn main() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "orrery_cloud=info,info".into());
    // `CLOUD_LOG_FORMAT=json`: one JSON object per line, for a log pipeline.
    if std::env::var("CLOUD_LOG_FORMAT").is_ok_and(|v| v == "json") {
        tracing_subscriber::fmt()
            .json()
            .with_env_filter(filter)
            .init();
    } else {
        use std::io::IsTerminal;
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(std::io::stdout().is_terminal())
            .init();
    }
    let cmd = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    let result = match cmd.as_str() {
        "serve" => run().await,
        "rotate-key" => rotate().await,
        "healthcheck" => healthcheck(),
        "migrate-to-postgres" => migrate_to_postgres().await,
        "vapid-keys" => {
            let (private, public) = Vapid::generate();
            println!(
                "VAPID_PRIVATE_KEY={private}\n# public (served at /api/v1/push/vapid): {public}"
            );
            Ok(())
        }
        "-V" | "--version" => {
            println!("orrery-cloud {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "-h" | "--help" | "help" => {
            println!(
                "orrery-cloud [serve | rotate-key | vapid-keys | healthcheck | --version]\n\
                 orrery-cloud migrate-to-postgres --from <sqlite path> --to <postgres url>\n\
                 Configuration is the environment: see cloud/README.md."
            );
            Ok(())
        }
        other => Err(format!(
            "unknown command `{other}`: use serve, rotate-key, vapid-keys, migrate-to-postgres or --help"
        )),
    };
    if let Err(e) = result {
        eprintln!("orrery-cloud: {e}");
        std::process::exit(1);
    }
}

/// `migrate-to-postgres --from <sqlite> --to <postgres-url>`: the one-time
/// export ([`orrery_cloud::export`]), with the server stopped.
async fn migrate_to_postgres() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "migrate-to-postgres needs {name}: --from <sqlite path> --to <postgres url>"
                )
            })
    };
    let (from, to) = (arg("--from")?, arg("--to")?);
    let counts = orrery_cloud::export::sqlite_to_postgres(&from, &to).await?;
    for (table, n) in &counts {
        println!("{table:<24} {n}");
    }
    println!(
        "copied {} rows in {} tables, counts checked. Set CLOUD_DATABASE_URL to the Postgres URL and start the server.",
        counts.iter().map(|(_, n)| n).sum::<i64>(),
        counts.len()
    );
    Ok(())
}

async fn rotate() -> Result<(), String> {
    let cfg = Config::from_env()?;
    let new = std::env::var("CLOUD_NEW_MASTER_KEY")
        .map_err(|_| {
            "set CLOUD_NEW_MASTER_KEY to the new key (`openssl rand -base64 32`)".to_string()
        })
        .and_then(|k| {
            parse_master_key(k.trim())
                .map_err(|e| e.replace("CLOUD_MASTER_KEY", "CLOUD_NEW_MASTER_KEY"))
        })?;
    let db = orrery_cloud::db::Db::open(&cfg.database_url)?;
    let old = cfg.master_key;
    let n = db
        .call(move |c| {
            orrery_cloud::rotate::rotate_master_key(c, old, new)
                .map_err(orrery_cloud::error::ApiError::internal)
        })
        .await
        .map_err(|e| e.message)?;
    println!(
        "re-wrapped {n} data keys. Restart the server with CLOUD_MASTER_KEY set to the new key."
    );
    Ok(())
}

async fn run() -> Result<(), String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cfg = Config::from_env()?;
    // Body and rate limits (`web::WebLimits`): a typo stops the start, by name.
    let limits = orrery_cloud::web::WebLimits::from_env()?;
    tracing::info!(?limits, "body and rate limits");
    // The size catalogue: built in, or the file `CLOUD_SIZES` names.
    match orrery_cloud::sizes::init_from_env()? {
        Some(p) => tracing::info!(file = %p.display(), "sizes from CLOUD_SIZES"),
        None => tracing::info!("sizes: the built-in catalogue"),
    }
    let http = reqwest::Client::builder()
        .user_agent("orrery-cloud")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("http client: {e}"))?;

    let github: Option<Arc<dyn GitHubOAuth>> =
        match (&cfg.github_client_id, &cfg.github_client_secret) {
            (Some(id), Some(secret)) => Some(Arc::new(GitHubWeb::with_bases(
                id.clone(),
                secret.clone(),
                cfg.github_oauth_base.clone(),
                cfg.github_api_base.clone(),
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
        // A rehearsal: the real Hetzner client against the in-process fake,
        // which can boot each server's user data in a container.
        _ if cfg.fake_hetzner => {
            let token = cfg
                .hetzner_token
                .clone()
                .unwrap_or_else(|| "fake-hetzner".into());
            let fake = orrery_cloud::fake_hetzner::FakeHetzner::new(
                orrery_cloud::fake_hetzner::FakeConfig::from_env(token.clone())?,
            );
            let bind = std::env::var("FAKE_HETZNER_BIND").unwrap_or_else(|_| "127.0.0.1:0".into());
            let base = fake.serve(&bind).await?;
            tracing::warn!(%base, "instances on the FAKE Hetzner (CLOUD_PROVIDER=fake-hetzner): no real server");
            Some(Arc::new(Hetzner::with_base(token, base, http.clone())))
        }
        Some(t) => Some(Arc::new(Hetzner::with_base(
            t.clone(),
            cfg.hetzner_api_base.clone(),
            http.clone(),
        ))),
        None => {
            tracing::warn!("cloud instances are off: set HETZNER_TOKEN");
            None
        }
    };
    let mailer: Arc<dyn Mailer> = match (&cfg.smtp_url, &cfg.smtp_from) {
        (Some(url), Some(from)) => {
            tracing::info!(host = %smtp_host(url), "sign-in mail over SMTP");
            Arc::new(SmtpMailer::from_url(url, from)?)
        }
        (Some(_), None) => return Err("SMTP_URL is set but SMTP_FROM is not: set the sender, e.g. `Orrery <login@example.com>`".into()),
        (None, _) if cfg.dev => {
            tracing::warn!("no SMTP_URL: sign-in mails go to the log (CLOUD_DEV=1 only)");
            Arc::new(LogMailer)
        }
        (None, _) => {
            tracing::warn!("email sign-in is off: set SMTP_URL and SMTP_FROM");
            Arc::new(NoMailer)
        }
    };
    let push: Arc<dyn PushSender> = match &cfg.vapid_private_key {
        Some(k) => {
            // Push endpoints: the known services plus CLOUD_PUSH_ENDPOINT_ALLOW;
            // a bad entry stops the start, by name.
            let endpoints = orrery_cloud::webpush::PushEndpoints::from_env()?;
            if !endpoints.extra().is_empty() {
                tracing::info!(extra = ?endpoints.extra(), "push endpoints: the known services plus CLOUD_PUSH_ENDPOINT_ALLOW");
            }
            Arc::new(WebPushSender::new(Vapid::from_base64(
                k,
                &cfg.vapid_subject,
            )?)?)
        }
        None => {
            tracing::warn!("Web Push is off (pushes go to the log): set VAPID_PRIVATE_KEY");
            Arc::new(LogPush)
        }
    };
    let billing: Arc<dyn BillingProvider> = match &cfg.stripe_secret_key {
        Some(k) => {
            if cfg.stripe_webhook_secret.is_none() {
                tracing::warn!(
                    "STRIPE_WEBHOOK_SECRET is unset: cards and failed payments will not reach the server"
                );
            }
            if cfg.stripe_prices.is_empty() && cfg.stripe_product.is_none() {
                return Err("STRIPE_SECRET_KEY is set but neither STRIPE_PRICES nor STRIPE_PRODUCT: instances could not be billed".into());
            }
            Arc::new(Stripe::new(
                k.clone(),
                cfg.stripe_api_base.clone(),
                http.clone(),
                cfg.stripe_prices.clone(),
                cfg.stripe_product.clone(),
            ))
        }
        None if cfg.dev => {
            tracing::warn!("billing uses the recording mock (CLOUD_DEV=1): no charges");
            Arc::new(MockBilling::default())
        }
        None if cfg.hetzner_token.is_some() && !cfg.fake_hetzner => {
            return Err("HETZNER_TOKEN is set without STRIPE_SECRET_KEY: instances would run unbilled. Set Stripe, or CLOUD_DEV=1".into());
        }
        None => Arc::new(MockBilling::default()),
    };
    let relay: Arc<dyn RelayHint> = match (&cfg.relay_http_url, &cfg.relay_token) {
        (Some(url), Some(token)) => {
            // Its own client: the relay may serve a dev or private CA's
            // certificate (`CLOUD_TLS_CA`), which nothing else here trusts.
            let client = orrery_cloud::integrations::relay_http_client(cfg.tls_ca.as_deref())?;
            if let Some(ca) = &cfg.tls_ca {
                tracing::info!(ca = %ca.display(), "the relay client trusts CLOUD_TLS_CA");
            }
            Arc::new(HttpRelayHint::new(url.clone(), token.clone(), client))
        }
        _ => Arc::new(NoHint),
    };
    if !cfg.dev && !cfg.secure_cookies() {
        tracing::warn!("CLOUD_BASE_URL is not https: cookies are sent without `Secure`");
    }

    let bind = cfg.bind;
    let svc = Services {
        github,
        mailer,
        push,
        billing,
        provider,
        relay,
    };
    let master_key = cfg.master_key;
    let state = AppState::new(cfg, svc)?;
    // The wrong master key stops the start, before anything is served or written.
    let keys = state
        .db
        .call(move |c| Ok(orrery_cloud::rotate::check_master_key(c, master_key)))
        .await
        .map_err(|e| e.message)??;
    tracing::info!(data_keys = keys, "the master key opens the vault");
    // Background work as labelled, leased jobs (plan 13): provisions, the
    // handoff deadline sweep (decision 0014 §2), retention (decision 0013 §9)
    // and the reconcile loop. Any replica runs them, each one at a time.
    orrery_cloud::jobs::start(state.clone());
    let (grace, timeout) = (state.cfg.drain_grace, state.cfg.drain_timeout);
    let drain = state.drain.clone();
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(%bind, "orrery-cloud listening");
    let server = axum::serve(
        listener,
        orrery_cloud::app(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown({
        let drain = drain.clone();
        async move {
            tokio::select! {
                why = signal() => {
                    drain.begin();
                    tracing::info!(signal = why, "shutdown signal");
                }
                _ = drain.requested() => {}
            }
            tracing::info!(
                grace_secs = grace.as_secs(),
                "draining: /readyz answers 503, new connections still taken for the grace"
            );
            tokio::time::sleep(grace).await;
            tracing::info!(
                timeout_secs = timeout.as_secs(),
                "draining: listener closed, finishing in-flight requests"
            );
        }
    });
    // The server ends when the last in-flight request is done; a drain that
    // outlives grace + timeout is cut, and says so.
    let deadline = async {
        drain.requested().await;
        tokio::time::sleep(grace + timeout).await;
    };
    tokio::select! {
        r = server => r.map_err(|e| e.to_string())?,
        _ = deadline => {
            return Err(format!(
                "drain timeout: requests still in flight {} s after the listener closed (CLOUD_DRAIN_TIMEOUT_SECS)",
                timeout.as_secs()
            ));
        }
    }
    tracing::info!("orrery-cloud stopped: drained");
    Ok(())
}

/// What stops the server: SIGTERM (what `docker stop` sends) or Ctrl-C on
/// Unix; Ctrl-C, Ctrl-Break, console close or system shutdown on Windows.
async fn signal() -> &'static str {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let term = async {
            match signal(SignalKind::terminate()) {
                Ok(mut s) => {
                    s.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => "ctrl-c",
            _ = term => "sigterm",
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows;
        async fn on<F, S>(make: F)
        where
            F: FnOnce() -> std::io::Result<S>,
            S: WinSignal,
        {
            match make() {
                Ok(mut s) => s.next().await,
                Err(_) => std::future::pending::<()>().await,
            }
        }
        tokio::select! {
            _ = on(windows::ctrl_c) => "ctrl-c",
            _ = on(windows::ctrl_break) => "ctrl-break",
            _ = on(windows::ctrl_close) => "ctrl-close",
            _ = on(windows::ctrl_shutdown) => "ctrl-shutdown",
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = tokio::signal::ctrl_c().await;
        "ctrl-c"
    }
}

/// The Windows console signals share no trait in tokio; this one is ours.
#[cfg(windows)]
trait WinSignal {
    async fn next(&mut self);
}

#[cfg(windows)]
macro_rules! win_signal {
    ($($t:ty),*) => {$(
        impl WinSignal for $t {
            async fn next(&mut self) {
                self.recv().await;
            }
        }
    )*};
}

#[cfg(windows)]
win_signal!(
    tokio::signal::windows::CtrlC,
    tokio::signal::windows::CtrlBreak,
    tokio::signal::windows::CtrlClose,
    tokio::signal::windows::CtrlShutdown
);

/// `GET /readyz` on the local listener, without curl in the image.
fn healthcheck() -> Result<(), String> {
    use std::io::{Read, Write};
    let bind = std::env::var("CLOUD_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let port = bind.rsplit(':').next().unwrap_or("8787");
    let addr = format!("127.0.0.1:{port}");
    let timeout = std::time::Duration::from_secs(3);
    let sock: SocketAddr = addr.parse().map_err(|e| format!("{addr}: {e}"))?;
    let mut s =
        std::net::TcpStream::connect_timeout(&sock, timeout).map_err(|e| format!("{addr}: {e}"))?;
    s.set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    s.write_all(b"GET /readyz HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .map_err(|e| e.to_string())?;
    let mut buf = String::new();
    let _ = s.read_to_string(&mut buf);
    if buf.starts_with("HTTP/1.0 200") || buf.starts_with("HTTP/1.1 200") {
        Ok(())
    } else {
        Err(format!(
            "not ready: {}",
            buf.lines().next().unwrap_or("no answer")
        ))
    }
}
