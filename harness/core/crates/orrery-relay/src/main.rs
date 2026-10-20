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
//! | `--public-cloud` | `RELAY_PUBLIC_CLOUD_URL` | `public_cloud_url` | `--cloud`: what `GET /info` tells clients |
//! | `--relay-token` | `RELAY_TOKEN` | `relay_token` | required (the control plane's `RELAY_TOKEN`) |
//! | `--tls-cert` | `RELAY_TLS_CERT` | `tls_cert` | unset: plain HTTP, TLS by a reverse proxy |
//! | `--tls-key` | `RELAY_TLS_KEY` | `tls_key` | unset |
//! | `--internal-url` | `RELAY_INTERNAL_URL` | `internal_url` | unset: a relay of one. Set on each pooled replica: where the others and the control plane reach it (`http://<pod ip>:8790`) |
//! | `--relay-id` | `RELAY_ID` | `relay_id` | `--internal-url`: this replica's name in `/relay/presence` |
//! | `--peer-secret` | `RELAY_PEER_SECRET` | `peer_secret` | `--relay-token`: the key replicas sign `/internal/*` requests with |
//!
//! Limits (`[limits]` in `relay.toml`; `0` turns a count or a rate off;
//! `GET /info` shows what is in force):
//!
//! | Flag | Variable | `[limits]` key | Default |
//! |---|---|---|---|
//! | `--max-message-bytes` | `RELAY_MAX_MESSAGE_BYTES` | `max_message_bytes` | `16777216` (16 MiB) |
//! | `--max-client-rate` | `RELAY_MAX_CLIENT_RATE` | `client_rate` | `100` messages/s per client socket |
//! | `--max-node-rate` | `RELAY_MAX_NODE_RATE` | `node_rate` | `2000` messages/s per node socket |
//! | `--max-clients-per-session` | `RELAY_MAX_CLIENTS_PER_SESSION` | `clients_per_session` | `32` |
//! | `--max-sessions-per-node` | `RELAY_MAX_SESSIONS_PER_NODE` | `sessions_per_node` | `64` |
//! | `--max-connections-per-ip` | `RELAY_MAX_CONNECTIONS_PER_IP` | `connections_per_ip` | `64` |
//! | `--max-connects-per-minute` | `RELAY_MAX_CONNECTS_PER_MINUTE` | `connects_per_minute` | `120` new sockets a minute per address (`429` + `Retry-After`) |
//! | `--hello-timeout-secs` | `RELAY_HELLO_TIMEOUT_SECS` | `hello_timeout_secs` | `10` |
//! | `--idle-timeout-secs` | `RELAY_IDLE_TIMEOUT_SECS` | `idle_timeout_secs` | `90` (pings every 25 s, or a third of it) |
//! | `--reverify-secs` | `RELAY_REVERIFY_SECS` | `reverify_secs` | `300`: re-check each open socket's token this often; closed with `4401 token_revoked` when refused (`0` off) |
//! | `--trust-forwarded` | `RELAY_TRUST_FORWARDED` | `trust_forwarded` | off: count the peer; on: the last `X-Forwarded-For` hop (behind Caddy) |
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
    /// The cloud's public URL, told to clients by `GET /info` when the relay
    /// reaches the cloud on a private address (default: `--cloud`).
    #[arg(long = "public-cloud", env = "RELAY_PUBLIC_CLOUD_URL")]
    public_cloud_url: Option<String>,
    /// Its bearer for the control plane's `/relay/*` hooks.
    #[arg(long, env = "RELAY_TOKEN", hide_env_values = true)]
    relay_token: Option<String>,
    /// A PEM certificate chain: serve TLS itself.
    #[arg(long, env = "RELAY_TLS_CERT")]
    tls_cert: Option<PathBuf>,
    /// The PEM private key for `--tls-cert`.
    #[arg(long, env = "RELAY_TLS_KEY")]
    tls_key: Option<PathBuf>,
    /// Where the other relay replicas and the control plane reach this one
    /// (`http://<pod ip>:8790`); set on each replica of a pool (plan 13).
    #[arg(long, env = "RELAY_INTERNAL_URL")]
    internal_url: Option<String>,
    /// This replica's name among pooled relays (default: `--internal-url`).
    #[arg(long, env = "RELAY_ID")]
    relay_id: Option<String>,
    /// The key replicas sign their requests to each other with (default:
    /// `--relay-token`).
    #[arg(long, env = "RELAY_PEER_SECRET", hide_env_values = true)]
    peer_secret: Option<String>,
    /// A TOML file with the same keys.
    #[arg(long, env = "RELAY_CONFIG")]
    config: Option<PathBuf>,
    #[command(flatten)]
    limits: LimitArgs,
    #[command(subcommand)]
    command: Option<Command>,
}

/// The relay's limits (`0` turns a count or a rate off). Defaults in brackets.
#[derive(Debug, Default, clap::Args, Deserialize)]
#[serde(deny_unknown_fields)]
struct LimitArgs {
    /// Largest message or frame a client or node may send, bytes [16777216].
    #[arg(long = "max-message-bytes", env = "RELAY_MAX_MESSAGE_BYTES")]
    max_message_bytes: Option<usize>,
    /// Messages a second one client socket may send; bursts of twice that [100].
    #[arg(long = "max-client-rate", env = "RELAY_MAX_CLIENT_RATE")]
    client_rate: Option<u32>,
    /// Messages a second one node socket may send [2000].
    #[arg(long = "max-node-rate", env = "RELAY_MAX_NODE_RATE")]
    node_rate: Option<u32>,
    /// Clients on one (machine, session) through this relay [32].
    #[arg(
        long = "max-clients-per-session",
        env = "RELAY_MAX_CLIENTS_PER_SESSION"
    )]
    clients_per_session: Option<usize>,
    /// Sessions open on one node socket [64].
    #[arg(long = "max-sessions-per-node", env = "RELAY_MAX_SESSIONS_PER_NODE")]
    sessions_per_node: Option<usize>,
    /// Open sockets from one address [64].
    #[arg(long = "max-connections-per-ip", env = "RELAY_MAX_CONNECTIONS_PER_IP")]
    connections_per_ip: Option<usize>,
    /// New sockets one address may open a minute, bursts of the same [120].
    #[arg(
        long = "max-connects-per-minute",
        env = "RELAY_MAX_CONNECTS_PER_MINUTE"
    )]
    connects_per_minute: Option<u32>,
    /// Seconds a client has to send its Hello, a node to answer the challenge [10].
    #[arg(long = "hello-timeout-secs", env = "RELAY_HELLO_TIMEOUT_SECS")]
    hello_timeout_secs: Option<u64>,
    /// Seconds of silence (not even a pong) before a socket is closed [90].
    #[arg(long = "idle-timeout-secs", env = "RELAY_IDLE_TIMEOUT_SECS")]
    idle_timeout_secs: Option<u64>,
    /// Seconds between re-checks of each open socket's token with the
    /// control plane; a refused one is closed with 4401 `token_revoked` [300].
    #[arg(long = "reverify-secs", env = "RELAY_REVERIFY_SECS")]
    reverify_secs: Option<u64>,
    /// Count addresses by the last X-Forwarded-For hop: set behind a proxy
    /// that writes it (Caddy), never when clients reach the relay directly.
    #[arg(
        long = "trust-forwarded",
        env = "RELAY_TRUST_FORWARDED",
        num_args = 0..=1,
        default_missing_value = "true",
        value_parser = clap::builder::BoolishValueParser::new()
    )]
    trust_forwarded: Option<bool>,
}

impl LimitArgs {
    /// These over `file` over the defaults.
    fn resolve(self, file: Self) -> server::Limits {
        let d = server::Limits::default();
        let secs = |v: Option<u64>, f: Option<u64>, d: std::time::Duration| {
            v.or(f).map_or(d, std::time::Duration::from_secs)
        };
        let idle_timeout = secs(
            self.idle_timeout_secs,
            file.idle_timeout_secs,
            d.idle_timeout,
        );
        if idle_timeout.is_zero() {
            die("--idle-timeout-secs must be at least 1");
        }
        server::Limits {
            max_message_bytes: self
                .max_message_bytes
                .or(file.max_message_bytes)
                .filter(|n| *n > 0)
                .unwrap_or(d.max_message_bytes),
            client_rate: self
                .client_rate
                .or(file.client_rate)
                .unwrap_or(d.client_rate),
            node_rate: self.node_rate.or(file.node_rate).unwrap_or(d.node_rate),
            clients_per_session: self
                .clients_per_session
                .or(file.clients_per_session)
                .unwrap_or(d.clients_per_session),
            sessions_per_node: self
                .sessions_per_node
                .or(file.sessions_per_node)
                .unwrap_or(d.sessions_per_node),
            connections_per_ip: self
                .connections_per_ip
                .or(file.connections_per_ip)
                .unwrap_or(d.connections_per_ip),
            connects_per_minute: self
                .connects_per_minute
                .or(file.connects_per_minute)
                .unwrap_or(d.connects_per_minute),
            hello_timeout: secs(
                self.hello_timeout_secs,
                file.hello_timeout_secs,
                d.hello_timeout,
            ),
            idle_timeout,
            reverify: secs(self.reverify_secs, file.reverify_secs, d.reverify),
            trust_forwarded: self
                .trust_forwarded
                .or(file.trust_forwarded)
                .unwrap_or(d.trust_forwarded),
        }
    }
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
    public_cloud_url: Option<String>,
    relay_token: Option<String>,
    tls_cert: Option<PathBuf>,
    tls_key: Option<PathBuf>,
    internal_url: Option<String>,
    relay_id: Option<String>,
    peer_secret: Option<String>,
    #[serde(default)]
    limits: LimitArgs,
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
        let local = listen
            .replace("0.0.0.0", "127.0.0.1")
            .replace("[::]", "[::1]");
        let url = url
            .clone()
            .unwrap_or_else(|| format!("{}://{local}", if tls { "https" } else { "http" }));
        healthcheck(&url).await;
    }
    let addr: SocketAddr = listen
        .parse()
        .unwrap_or_else(|_| die(format!("`{listen}` is not an address (try 0.0.0.0:8790)")));
    let cloud_url = args
        .cloud_url
        .or(file.cloud_url)
        .unwrap_or_else(|| die("set the control plane's URL: --cloud https://… or CLOUD_URL"));
    let relay_token = args
        .relay_token
        .or(file.relay_token)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| {
            die("set the relay token the control plane expects: --relay-token or RELAY_TOKEN (the cloud's RELAY_TOKEN)")
        });
    let mut cfg = RelayConfig::new(cloud_url.clone(), relay_token);
    cfg.public_cloud_url = args
        .public_cloud_url
        .or(file.public_cloud_url)
        .map(|u| u.trim().trim_end_matches('/').to_owned())
        .filter(|u| !u.is_empty());
    cfg.limits = args.limits.resolve(file.limits);
    let set = |v: Option<String>| v.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    cfg.internal_url = set(args.internal_url.or(file.internal_url))
        .map(|u| u.trim_end_matches('/').to_owned());
    cfg.relay_id = set(args.relay_id.or(file.relay_id));
    cfg.peer_secret = set(args.peer_secret.or(file.peer_secret));
    // Ping often enough that a live socket is never taken for an idle one.
    cfg.ping = cfg
        .ping
        .min(cfg.limits.idle_timeout / 3)
        .max(std::time::Duration::from_secs(1));
    let tls = (
        args.tls_cert.or(file.tls_cert),
        args.tls_key.or(file.tls_key),
    );
    let scheme = if matches!(tls, (Some(_), Some(_))) {
        "https"
    } else {
        "http"
    };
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
