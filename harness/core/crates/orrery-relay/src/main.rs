//! `orrery-relay`: one binary, one optional config file (platform plan 02).
//!
//! ```text
//! RELAY_TOKEN=… CLOUD_URL=https://cloud.example orrery-relay --listen 0.0.0.0:8790
//! orrery-relay --config /etc/orrery/relay.toml
//! ```
//!
//! | Flag | Variable | `relay.toml` key | Default |
//! |---|---|---|---|
//! | `--listen` | `RELAY_LISTEN` | `listen` | `127.0.0.1:8790` |
//! | `--cloud` | `CLOUD_URL` | `cloud_url` | required |
//! | `--relay-token` | `RELAY_TOKEN` | `relay_token` | required (the control plane's `RELAY_TOKEN`) |
//! | `--tls-cert` | `RELAY_TLS_CERT` | `tls_cert` | unset: plain HTTP, TLS by a reverse proxy |
//! | `--tls-key` | `RELAY_TLS_KEY` | `tls_key` | unset |
//!
//! A flag or variable wins over the file.
//!
//! `orrery-relay gen-dev-cert --out <dir>` writes a dev CA and a certificate
//! for `localhost` it signed: TLS on a dev stack without a public authority.

use std::net::SocketAddr;
use std::path::PathBuf;

use clap::Parser;
use orrery_relay::server::{self, RelayConfig};
use serde::Deserialize;

/// The relay that joins any client to any session on any enrolled machine.
#[derive(Debug, Parser)]
#[command(name = "orrery-relay", version)]
struct Args {
    /// Where to listen.
    #[arg(long, env = "RELAY_LISTEN")]
    listen: Option<String>,
    /// The Orrery Cloud it asks about tokens and tells about presence.
    #[arg(long = "cloud", env = "CLOUD_URL")]
    cloud_url: Option<String>,
    /// Its bearer for the control plane's `/relay/*` hooks.
    #[arg(long, env = "RELAY_TOKEN", hide_env_values = true)]
    relay_token: Option<String>,
    /// A PEM certificate chain: serve TLS itself.
    #[arg(long, env = "RELAY_TLS_CERT")]
    tls_cert: Option<PathBuf>,
    /// The PEM private key for `--tls-cert`.
    #[arg(long, env = "RELAY_TLS_KEY")]
    tls_key: Option<PathBuf>,
    /// A TOML file with the same keys.
    #[arg(long, env = "RELAY_CONFIG")]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, clap::Subcommand)]
enum Command {
    /// Exit 0 when the relay on `--listen` (or `--url`) answers `GET /info`,
    /// 1 otherwise: a container's or a unit's health check.
    Healthcheck {
        /// The relay's base URL; default: `--listen`, on loopback.
        #[arg(long)]
        url: Option<String>,
    },
    /// Write a dev CA (`ca.pem`) and a relay certificate it signed
    /// (`cert.pem`, `key.pem`) into `--out`, then exit. For a dev stack or a
    /// test, never production: serve with `--tls-cert cert.pem --tls-key
    /// key.pem`, trust with `ORRERY_TLS_CA=ca.pem` or `[cloud] tls_ca`.
    GenDevCert {
        /// Where the three files go.
        #[arg(long)]
        out: PathBuf,
        /// The names and addresses the certificate is for.
        #[arg(long, value_delimiter = ',', default_value = "localhost,127.0.0.1,::1")]
        host: Vec<String>,
    },
}

/// `orrery-relay healthcheck`.
async fn healthcheck(url: &str) -> ! {
    let info = format!("{}/info", url.trim_end_matches('/'));
    let ok = match orrery_relay::cloud::http_client()
        .get(&info)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => true,
        Ok(r) => {
            eprintln!("orrery-relay: {info} answered {}", r.status());
            false
        }
        Err(e) => {
            eprintln!("orrery-relay: {info}: {e}");
            false
        }
    };
    std::process::exit(i32::from(!ok))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    listen: Option<String>,
    cloud_url: Option<String>,
    relay_token: Option<String>,
    tls_cert: Option<PathBuf>,
    tls_key: Option<PathBuf>,
}

fn die(why: impl std::fmt::Display) -> ! {
    eprintln!("orrery-relay: {why}");
    std::process::exit(2)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "orrery_relay=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let args = Args::parse();
    if let Some(Command::GenDevCert { out, host }) = &args.command {
        match orrery_relay::devcert::write(out, host) {
            Ok(_) => {
                println!("{}", out.join("ca.pem").display());
                std::process::exit(0)
            }
            Err(e) => die(e),
        }
    }
    let file: File = match &args.config {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .unwrap_or_else(|e| die(format!("{}: {e}", path.display())));
            toml::from_str(&text).unwrap_or_else(|e| die(format!("{}: {e}", path.display())))
        }
        None => File::default(),
    };
    let listen = args
        .listen
        .or(file.listen)
        .unwrap_or_else(|| "127.0.0.1:8790".to_owned());
    if let Some(Command::Healthcheck { url }) = &args.command {
        let tls = args.tls_cert.is_some() || file.tls_cert.is_some();
        let local = listen.replace("0.0.0.0", "127.0.0.1").replace("[::]", "[::1]");
        let url = url.clone().unwrap_or_else(|| {
            format!("{}://{local}", if tls { "https" } else { "http" })
        });
        healthcheck(&url).await;
    }
    let addr: SocketAddr = listen
        .parse()
        .unwrap_or_else(|_| die(format!("`{listen}` is not an address (try 0.0.0.0:8790)")));
    let cloud_url = args.cloud_url.or(file.cloud_url).unwrap_or_else(|| {
        die("set the control plane's URL: --cloud https://… or CLOUD_URL")
    });
    let relay_token = args
        .relay_token
        .or(file.relay_token)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| {
            die("set the relay token the control plane expects: --relay-token or RELAY_TOKEN (the cloud's RELAY_TOKEN)")
        });
    let cfg = RelayConfig::new(cloud_url.clone(), relay_token);
    let tls = (args.tls_cert.or(file.tls_cert), args.tls_key.or(file.tls_key));
    let scheme = if matches!(tls, (Some(_), Some(_))) { "https" } else { "http" };
    let running = match tls {
        (Some(cert), Some(key)) => server::serve_tls(addr, cfg, &cert, &key).await,
        (None, None) => server::serve(addr, cfg).await,
        _ => die("TLS needs both --tls-cert and --tls-key"),
    }
    .unwrap_or_else(|e| die(format!("could not listen on {addr}: {e}")));
    tracing::info!(addr = %running.addr(), cloud = %cloud_url, "relay listening");
    println!("{scheme}://{}", running.addr());
    let _ = tokio::signal::ctrl_c().await;
    running.shutdown();
}
