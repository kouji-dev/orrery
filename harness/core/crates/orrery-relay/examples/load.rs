//! `load`: drive a real `orrery-relay` with fake nodes and clients, and check
//! that every limit trips the way `server` documents it.
//!
//! ```text
//! cargo build --release -p orrery-relay --bin orrery-relay --example load
//! target/release/examples/load --nodes 20 --clients 500 --turns 10
//! target/release/examples/load --limits                 # the limit trips only
//! target/release/examples/load --relay ws://127.0.0.1:8790 --relay-pid 1234 \
//!     --cloud-listen 127.0.0.1:8799 --relay-token load-relay-token   # a relay you started
//! ```
//!
//! By default it starts the `orrery-relay` built next to it (`--spawn` names
//! another) on a free port, with the default limits, in front of a mock
//! control plane it serves itself (`/api/v1/relay/verify`, `/presence`).
//! With `--relay`, start that relay with `CLOUD_URL=http://<--cloud-listen>`
//! and `RELAY_TOKEN=<--relay-token>`.
//!
//! - **Nodes** speak the node protocol (`crate::protocol`): bearer node
//!   token, sign the challenge with their Ed25519 key, then answer each
//!   channel: a Hello acknowledgement, then for every `turn` message a stream
//!   of AG-UI frames (`TEXT_MESSAGE_START`, `--frames` × `CONTENT`, `END`),
//!   paced under the relay's node rate (`--node-pace`).
//! - **Clients** attach through `/client/<machine>/<session>` from many
//!   loopback addresses (`127.0.x.y`, `--per-ip` each, so the per-address
//!   limits stay realistic), say Hello, then run `--turns` turns each.
//!
//! It reports attach latency (TCP connect to Hello acknowledgement), time to
//! first frame per turn, frames a second through the relay, and the relay
//! process's memory (working set / RSS, sampled every 250 ms).

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use base64::Engine as _;
use clap::Parser;
use futures_util::{SinkExt, StreamExt};
use orrery_agui::{AguiEvent, Frame};
use orrery_relay::protocol::{ToNode, ToRelay};
use orrery_transport::auth::NodeKey;
use tokio::net::TcpSocket;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

type Ws = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

#[derive(Debug, Parser)]
#[command(name = "load", about = "Load-test and limit-check an orrery-relay")]
struct Args {
    /// A relay already running (`ws://host:port`). Unset: spawn one.
    #[arg(long)]
    relay: Option<String>,
    /// The `orrery-relay` binary to spawn (default: next to this example).
    #[arg(long)]
    spawn: Option<std::path::PathBuf>,
    /// The relay's PID, for its memory, when `--relay` names one already running.
    #[arg(long)]
    relay_pid: Option<u32>,
    /// Where the mock control plane listens (`--relay`: its `CLOUD_URL`).
    #[arg(long, default_value = "127.0.0.1:0")]
    cloud_listen: String,
    /// The relay's `RELAY_TOKEN`.
    #[arg(long, default_value = "load-relay-token")]
    relay_token: String,
    /// Fake nodes.
    #[arg(long, default_value_t = 20)]
    nodes: usize,
    /// Clients, spread round-robin over the nodes and their sessions.
    #[arg(long, default_value_t = 500)]
    clients: usize,
    /// Sessions per node the clients spread over.
    #[arg(long, default_value_t = 5)]
    sessions: usize,
    /// Turns each client runs.
    #[arg(long, default_value_t = 10)]
    turns: usize,
    /// `TEXT_MESSAGE_CONTENT` frames per turn.
    #[arg(long, default_value_t = 50)]
    frames: usize,
    /// Bytes in each frame's delta.
    #[arg(long, default_value_t = 64)]
    delta_bytes: usize,
    /// Messages a second each fake node sends at most (keep it under the
    /// relay's node rate, 2000).
    #[arg(long, default_value_t = 1800)]
    node_pace: u32,
    /// Clients per loopback address (the relay allows 64 open, 120 new a minute).
    #[arg(long, default_value_t = 50)]
    per_ip: usize,
    /// Attaches in flight at once.
    #[arg(long, default_value_t = 100)]
    connect_concurrency: usize,
    /// Run the limit checks only (no load).
    #[arg(long)]
    limits: bool,
    /// Also run the limit checks after the load.
    #[arg(long)]
    and_limits: bool,
    /// Extra arguments for the spawned relay (e.g. `--hello-timeout-secs=2`).
    #[arg(long = "relay-arg", allow_hyphen_values = true)]
    relay_args: Vec<String>,
}

// ---------------------------------------------------------------- control plane

/// Node `i`: token `node:i`, machine `load-m<i>`, account `acct-<i>`; client
/// token `client:i` belongs to the same account.
struct Plane {
    keys: Mutex<HashMap<usize, String>>,
    relay_token: String,
}

fn machine(i: usize) -> String {
    format!("load-m{i}")
}

async fn mock_cloud(plane: Arc<Plane>, listen: &str) -> SocketAddr {
    let p = Arc::clone(&plane);
    let authed = move |h: &HeaderMap, p: &Plane| {
        h.get("authorization").and_then(|v| v.to_str().ok())
            == Some(&format!("Bearer {}", p.relay_token))
    };
    let app = axum::Router::new()
        .route(
            "/api/v1/relay/verify",
            post(move |h: HeaderMap, Json(b): Json<serde_json::Value>| {
                let p = Arc::clone(&p);
                async move {
                    if !authed(&h, &p) {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    let token = b["token"].as_str().unwrap_or_default();
                    let parsed = token
                        .split_once(':')
                        .and_then(|(k, n)| n.parse::<usize>().ok().map(|n| (k, n)));
                    let body = match parsed {
                        Some(("node", i)) => match p.keys.lock().unwrap().get(&i) {
                            Some(key) => serde_json::json!({
                                "account_id": format!("acct-{i}"), "scope": "node",
                                "machine_id": machine(i), "public_key": key,
                            }),
                            None => serde_json::Value::Null,
                        },
                        Some(("client", i)) => serde_json::json!({
                            "account_id": format!("acct-{i}"), "scope": "client", "machine_id": null,
                        }),
                        _ => serde_json::Value::Null,
                    };
                    if body.is_null() {
                        return (
                            StatusCode::UNAUTHORIZED,
                            Json(serde_json::json!({"error": "unauthorized", "message": "unknown token"})),
                        )
                            .into_response();
                    }
                    Json(body).into_response()
                }
            }),
        )
        .route(
            "/api/v1/relay/presence",
            post(|| async { Json(serde_json::json!({ "presence": "ok" })) }),
        );
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .expect("bind the mock control plane");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, app).await });
    addr
}

// ---------------------------------------------------------------- relay process

struct Target {
    ws: String,
    addr: SocketAddr,
    pid: Option<u32>,
    child: Mutex<Option<tokio::process::Child>>,
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .expect("a free port")
}

async fn start_relay(args: &Args, cloud: SocketAddr, extra: &[String]) -> Target {
    if let Some(url) = &args.relay {
        let hostport = url
            .trim_start_matches("ws://")
            .trim_start_matches("http://")
            .trim_end_matches('/');
        let addr = tokio::net::lookup_host(hostport)
            .await
            .ok()
            .and_then(|mut a| a.next())
            .expect("--relay must be ws://host:port");
        return Target {
            ws: format!("ws://{addr}"),
            addr,
            pid: args.relay_pid,
            child: Mutex::default(),
        };
    }
    let exe = args.spawn.clone().unwrap_or_else(|| {
        let me = std::env::current_exe().expect("current exe");
        let dir = me.parent().and_then(|d| d.parent()).expect("target dir");
        dir.join(format!("orrery-relay{}", std::env::consts::EXE_SUFFIX))
    });
    assert!(
        exe.exists(),
        "{} not found: `cargo build --release -p orrery-relay --bin orrery-relay`, or pass --spawn",
        exe.display()
    );
    let port = free_port();
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let log = std::env::temp_dir().join(format!("orrery-relay-load-{port}.log"));
    let child = tokio::process::Command::new(&exe)
        .args(extra)
        .env("RELAY_LISTEN", addr.to_string())
        .env("CLOUD_URL", format!("http://{cloud}"))
        .env("RELAY_TOKEN", &args.relay_token)
        .env("RUST_LOG", "warn")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).map_or_else(|_| Stdio::null(), Stdio::from))
        .kill_on_drop(true)
        .spawn()
        .expect("spawn orrery-relay");
    let pid = child.id();
    let health = format!("http://{addr}/health");
    for _ in 0..200 {
        if reqwest::get(&health)
            .await
            .is_ok_and(|r| r.status().is_success())
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    println!(
        "relay: {} (pid {}) on {addr}, log {}",
        exe.display(),
        pid.unwrap_or_default(),
        log.display()
    );
    Target {
        ws: format!("ws://{addr}"),
        addr,
        pid,
        child: Mutex::new(Some(child)),
    }
}

/// The relay's resident memory in KiB.
fn memory_kib(pid: u32) -> Option<u64> {
    if cfg!(windows) {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .ok()?;
        let line = String::from_utf8_lossy(&out.stdout).into_owned();
        let field = line
            .trim()
            .rsplit("\",\"")
            .next()?
            .trim_matches('"')
            .to_owned();
        field
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok()
    } else {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        status
            .lines()
            .find(|l| l.starts_with("VmRSS:"))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    }
}

// ---------------------------------------------------------------- dialing

/// The `n`th loopback source address in `region` (`127.<region>.<n / 250>.<n % 250 + 1>`).
fn source(region: u8, n: usize) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(
        127,
        region,
        (n / 250) as u8,
        (n % 250 + 1) as u8,
    ))
}

enum Dial {
    Open(Box<Ws>),
    /// The relay answered the upgrade with an HTTP status.
    Http(u16, Option<String>, String),
    Failed(String),
}

async fn dial(target: &Target, path: &str, bearer: Option<&str>, from: IpAddr) -> Dial {
    let socket = match TcpSocket::new_v4() {
        Ok(s) => s,
        Err(e) => return Dial::Failed(e.to_string()),
    };
    if let Err(e) = socket.bind(SocketAddr::new(from, 0)) {
        return Dial::Failed(format!("bind {from}: {e}"));
    }
    let tcp = match socket.connect(target.addr).await {
        Ok(t) => t,
        Err(e) => return Dial::Failed(format!("connect: {e}")),
    };
    let _ = tcp.set_nodelay(true);
    let mut req = format!("{}{path}", target.ws)
        .into_client_request()
        .expect("request");
    if let Some(token) = bearer {
        req.headers_mut().insert(
            "authorization",
            format!("Bearer {token}").parse().expect("header"),
        );
    }
    let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig {
        max_message_size: Some(64 << 20),
        max_frame_size: Some(64 << 20),
        ..Default::default()
    };
    match tokio_tungstenite::client_async_with_config(req, tcp, Some(config)).await {
        Ok((ws, _)) => Dial::Open(Box::new(ws)),
        Err(WsError::Http(resp)) => {
            let retry = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let body = resp
                .body()
                .as_ref()
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default();
            Dial::Http(resp.status().as_u16(), retry, body)
        }
        Err(e) => Dial::Failed(e.to_string()),
    }
}

/// The next text message, answering nothing (tungstenite answers pings).
async fn next_text(ws: &mut Ws, wait: Duration) -> Result<String, Ended> {
    loop {
        match tokio::time::timeout(wait, ws.next()).await {
            Err(_) => return Err(Ended::Timeout),
            Ok(None) => return Err(Ended::Closed(None, String::new())),
            Ok(Some(Err(e))) => return Err(Ended::Error(e.to_string())),
            Ok(Some(Ok(Message::Text(t)))) => return Ok(t),
            Ok(Some(Ok(Message::Close(f)))) => {
                return Err(Ended::Closed(
                    f.as_ref().map(|f| u16::from(f.code)),
                    f.map(|f| f.reason.into_owned()).unwrap_or_default(),
                ));
            }
            Ok(Some(Ok(_))) => {}
        }
    }
}

/// How a socket ended (read through `Debug` in the report).
#[derive(Debug)]
#[allow(dead_code)]
enum Ended {
    Timeout,
    Closed(Option<u16>, String),
    Error(String),
}

/// Read until the socket closes; its close code and reason.
async fn close_of(ws: &mut Ws, wait: Duration) -> Ended {
    loop {
        match next_text(ws, wait).await {
            Ok(_) => {}
            Err(e) => return e,
        }
    }
}

/// Every byte the peer sent until it closed (or `wait` passed).
async fn read_raw(tcp: &mut tokio::net::TcpStream, wait: Duration) -> Vec<u8> {
    use tokio::io::AsyncReadExt as _;
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    let _ = tokio::time::timeout(wait, async {
        while let Ok(n) = tcp.read(&mut buf).await {
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
    })
    .await;
    out
}

/// The first close frame in raw server-to-client WebSocket bytes (unmasked).
fn close_in(raw: &[u8]) -> Option<(u16, String)> {
    let mut i = 0;
    while i + 2 <= raw.len() {
        let op = raw[i] & 0x0f;
        let (len, head) = match raw[i + 1] & 0x7f {
            126 if i + 4 <= raw.len() => {
                (usize::from(u16::from_be_bytes([raw[i + 2], raw[i + 3]])), 4)
            }
            127 => return None,
            n => (usize::from(n), 2),
        };
        let body = raw.get(i + head..i + head + len)?;
        if op == 0x8 && body.len() >= 2 {
            let code = u16::from_be_bytes([body[0], body[1]]);
            return Some((code, String::from_utf8_lossy(&body[2..]).into_owned()));
        }
        i += head + len;
    }
    None
}

// ---------------------------------------------------------------- fake node

struct Stats {
    frames_out: AtomicU64,
    frames_in: AtomicU64,
}

fn frame_json(seq: u64, event: AguiEvent) -> String {
    serde_json::to_string(&Frame {
        seq,
        merged_from: None,
        event,
    })
    .unwrap_or_default()
}

fn hello_ack() -> String {
    serde_json::json!({
        "format": "json",
        "protocol": orrery_agui::AGUI_PROTOCOL_VERSION,
    })
    .to_string()
}

/// A node: sign in, then answer every channel. Returns once welcomed; the
/// node runs until the process ends.
async fn node(
    target: Arc<Target>,
    i: usize,
    key: Arc<NodeKey>,
    args: Arc<Args>,
    stats: Arc<Stats>,
) -> Result<(), String> {
    let mut ws = match dial(&target, "/node", Some(&format!("node:{i}")), source(0, 0)).await {
        Dial::Open(ws) => *ws,
        Dial::Http(s, _, b) => return Err(format!("node {i}: HTTP {s}: {b}")),
        Dial::Failed(e) => return Err(format!("node {i}: {e}")),
    };
    let nonce = match next_text(&mut ws, Duration::from_secs(10)).await {
        Ok(t) => match serde_json::from_str::<ToNode>(&t) {
            Ok(ToNode::Challenge { nonce }) => nonce,
            other => return Err(format!("node {i}: expected a challenge, got {other:?}")),
        },
        Err(e) => return Err(format!("node {i}: {e:?}")),
    };
    let sig = key.sign(orrery_relay::challenge_message(&machine(i), &nonce).as_bytes());
    let auth = ToRelay::Auth {
        signature: base64::engine::general_purpose::STANDARD.encode(sig),
    };
    ws.send(Message::Text(serde_json::to_string(&auth).unwrap()))
        .await
        .map_err(|e| e.to_string())?;
    match next_text(&mut ws, Duration::from_secs(10)).await {
        Ok(t) if t.contains("\"welcome\"") => {}
        other => return Err(format!("node {i}: not welcomed: {other:?}")),
    }
    let (mut sink, mut stream) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    // The writer paces itself under the relay's node rate.
    let pace = f64::from(args.node_pace.max(1));
    tokio::spawn(async move {
        let mut tokens = pace;
        let mut at = Instant::now();
        while let Some(text) = rx.recv().await {
            loop {
                let now = Instant::now();
                tokens = (tokens + now.duration_since(at).as_secs_f64() * pace).min(pace);
                at = now;
                if tokens >= 1.0 {
                    tokens -= 1.0;
                    break;
                }
                tokio::time::sleep(Duration::from_secs_f64((1.0 - tokens) / pace)).await;
            }
            if sink.send(Message::Text(text)).await.is_err() {
                break;
            }
        }
    });
    let delta = "x".repeat(args.delta_bytes);
    tokio::spawn(async move {
        let mut seq: HashMap<u64, u64> = HashMap::new();
        while let Some(Ok(message)) = stream.next().await {
            let Message::Text(text) = message else {
                continue;
            };
            match serde_json::from_str::<ToNode>(&text) {
                Ok(ToNode::Open { ch, .. }) => {
                    seq.insert(ch, 0);
                }
                Ok(ToNode::Data { ch, body }) => {
                    let send = |body: String| {
                        let _ =
                            tx.send(serde_json::to_string(&ToRelay::Data { ch, body }).unwrap());
                    };
                    if body.contains("\"hello\"") {
                        send(hello_ack());
                    } else if body.contains("\"turn\"") {
                        let s = seq.entry(ch).or_insert(0);
                        let id = format!("m{ch}-{s}");
                        let mut next = || {
                            *s += 1;
                            *s
                        };
                        send(frame_json(
                            next(),
                            AguiEvent::TextMessageStart {
                                message_id: id.clone(),
                                role: "assistant".into(),
                                subagent_run_id: None,
                            },
                        ));
                        for _ in 0..args.frames {
                            send(frame_json(
                                next(),
                                AguiEvent::TextMessageContent {
                                    message_id: id.clone(),
                                    delta: delta.clone(),
                                },
                            ));
                        }
                        send(frame_json(
                            next(),
                            AguiEvent::TextMessageEnd { message_id: id },
                        ));
                        stats
                            .frames_out
                            .fetch_add(args.frames as u64 + 2, Ordering::Relaxed);
                    }
                }
                Ok(ToNode::Close { ch }) => {
                    seq.remove(&ch);
                }
                _ => {}
            }
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- client

struct ClientResult {
    attach: Duration,
    first_frame: Vec<Duration>,
    frames: u64,
}

async fn attach(
    target: &Target,
    node: usize,
    session: &str,
    from: IpAddr,
) -> Result<(Ws, Duration), String> {
    let started = Instant::now();
    let path = format!("/client/{}/{session}", machine(node));
    let mut ws = match dial(target, &path, Some(&format!("client:{node}")), from).await {
        Dial::Open(ws) => *ws,
        Dial::Http(s, _, b) => return Err(format!("HTTP {s}: {b}")),
        Dial::Failed(e) => return Err(e),
    };
    ws.send(Message::Text(
        serde_json::json!({"type": "hello", "client": "load"}).to_string(),
    ))
    .await
    .map_err(|e| e.to_string())?;
    let ack = next_text(&mut ws, Duration::from_secs(30))
        .await
        .map_err(|e| format!("{e:?}"))?;
    if ack.contains("\"refused\"") {
        return Err(format!("refused: {ack}"));
    }
    Ok((ws, started.elapsed()))
}

async fn client(
    target: Arc<Target>,
    j: usize,
    args: Arc<Args>,
    stats: Arc<Stats>,
    gate: Arc<tokio::sync::Semaphore>,
    go: Arc<tokio::sync::Notify>,
    attached: Arc<AtomicU64>,
) -> Result<ClientResult, String> {
    let node = j % args.nodes;
    let session = format!("s{}", (j / args.nodes) % args.sessions);
    let from = source(1, j / args.per_ip.max(1));
    let permit = gate.acquire().await.expect("gate");
    let (mut ws, attach_took) = attach(&target, node, &session, from).await?;
    drop(permit);
    let notified = go.notified();
    attached.fetch_add(1, Ordering::SeqCst);
    notified.await;
    let mut first_frame = Vec::with_capacity(args.turns);
    let mut frames = 0;
    for t in 0..args.turns {
        let sent = Instant::now();
        ws.send(Message::Text(
            serde_json::json!({"type": "turn", "turn": t}).to_string(),
        ))
        .await
        .map_err(|e| e.to_string())?;
        let mut first = true;
        loop {
            let text = next_text(&mut ws, Duration::from_secs(60))
                .await
                .map_err(|e| format!("turn {t}: {e:?}"))?;
            if first {
                first_frame.push(sent.elapsed());
                first = false;
            }
            frames += 1;
            stats.frames_in.fetch_add(1, Ordering::Relaxed);
            if text.contains("TEXT_MESSAGE_END") {
                break;
            }
        }
    }
    let _ = ws.send(Message::Close(None)).await;
    Ok(ClientResult {
        attach: attach_took,
        first_frame,
        frames,
    })
}

fn pct(sorted: &[Duration], p: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.0)
}

async fn load(args: Arc<Args>, target: Arc<Target>, plane: &Plane) -> bool {
    let stats = Arc::new(Stats {
        frames_out: AtomicU64::new(0),
        frames_in: AtomicU64::new(0),
    });
    let per_session = args.clients.div_ceil(args.nodes * args.sessions);
    println!(
        "load: {} nodes, {} clients ({} sessions/node, ~{per_session} clients/session), {} turns × {} frames, node pace {}/s",
        args.nodes,
        args.clients,
        args.sessions,
        args.turns,
        args.frames + 2,
        args.node_pace
    );
    let peak = Arc::new(AtomicU64::new(0));
    let sampling = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let baseline = target.pid.and_then(memory_kib);
    if let Some(pid) = target.pid {
        let (peak, sampling) = (Arc::clone(&peak), Arc::clone(&sampling));
        tokio::task::spawn_blocking(move || {
            while sampling.load(Ordering::Relaxed) {
                if let Some(k) = memory_kib(pid) {
                    peak.fetch_max(k, Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
    }

    let t0 = Instant::now();
    let mut nodes = Vec::new();
    for i in 0..args.nodes {
        let key = Arc::new(NodeKey::generate().expect("key"));
        plane.keys.lock().unwrap().insert(
            i,
            base64::engine::general_purpose::STANDARD.encode(key.public()),
        );
        nodes.push(tokio::spawn(node(
            Arc::clone(&target),
            i,
            key,
            Arc::clone(&args),
            Arc::clone(&stats),
        )));
    }
    for n in nodes {
        if let Err(e) = n.await.expect("node task") {
            println!("FAIL {e}");
            return false;
        }
    }
    println!("nodes signed in: {} in {}", args.nodes, ms(t0.elapsed()));
    let with_nodes = target.pid.and_then(memory_kib);

    let gate = Arc::new(tokio::sync::Semaphore::new(args.connect_concurrency.max(1)));
    let go = Arc::new(tokio::sync::Notify::new());
    let attached = Arc::new(AtomicU64::new(0));
    let t1 = Instant::now();
    let mut clients = Vec::new();
    for j in 0..args.clients {
        clients.push(tokio::spawn(client(
            Arc::clone(&target),
            j,
            Arc::clone(&args),
            Arc::clone(&stats),
            Arc::clone(&gate),
            Arc::clone(&go),
            Arc::clone(&attached),
        )));
    }
    // Every client attached (or failed) before the turns start.
    let mut last = 0;
    let mut still = Instant::now();
    loop {
        let n = attached.load(Ordering::SeqCst);
        let done = clients.iter().filter(|c| c.is_finished()).count() as u64;
        if n + done >= args.clients as u64 {
            break;
        }
        if n != last {
            last = n;
            still = Instant::now();
        } else if still.elapsed() > Duration::from_secs(30) {
            println!("attaches stalled at {n}");
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let attach_wall = t1.elapsed();
    let all_attached = target.pid.and_then(memory_kib);
    println!(
        "clients attached: {} in {}",
        attached.load(Ordering::SeqCst),
        ms(attach_wall)
    );
    let t2 = Instant::now();
    go.notify_waiters();
    let mut attach = Vec::new();
    let mut first = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    let mut frames = 0;
    for c in clients {
        match c.await.expect("client task") {
            Ok(r) => {
                attach.push(r.attach);
                first.extend(r.first_frame);
                frames += r.frames;
            }
            Err(e) => failures.push(e),
        }
    }
    let wall = t2.elapsed();
    sampling.store(false, Ordering::Relaxed);
    attach.sort();
    first.sort();
    let expected = (args.clients * args.turns * (args.frames + 2)) as u64;
    println!("--- results");
    println!(
        "attach      p50 {}  p95 {}  p99 {}  max {}  ({} ok, {} failed)",
        ms(pct(&attach, 0.5)),
        ms(pct(&attach, 0.95)),
        ms(pct(&attach, 0.99)),
        ms(pct(&attach, 1.0)),
        attach.len(),
        failures.len()
    );
    println!(
        "first frame p50 {}  p95 {}  p99 {}  max {}",
        ms(pct(&first, 0.5)),
        ms(pct(&first, 0.95)),
        ms(pct(&first, 0.99)),
        ms(pct(&first, 1.0))
    );
    println!(
        "frames      {frames} of {expected} in {:.2} s = {:.0} frames/s through the relay (nodes sent {})",
        wall.as_secs_f64(),
        frames as f64 / wall.as_secs_f64(),
        stats.frames_out.load(Ordering::Relaxed)
    );
    let mib =
        |k: Option<u64>| k.map_or("?".to_owned(), |k| format!("{:.1} MiB", k as f64 / 1024.0));
    println!(
        "relay memory: idle {}, {} nodes {}, all attached {}, peak {}",
        mib(baseline),
        args.nodes,
        mib(with_nodes),
        mib(all_attached),
        mib([
            baseline,
            with_nodes,
            all_attached,
            Some(peak.load(Ordering::Relaxed))
        ]
        .into_iter()
        .flatten()
        .max()
        .filter(|k| *k > 0))
    );
    let mut by: HashMap<String, usize> = HashMap::new();
    for f in &failures {
        *by.entry(f.chars().take(160).collect()).or_default() += 1;
    }
    for (f, n) in by {
        println!("  failed ×{n}: {f}");
    }
    failures.is_empty() && frames == expected
}

// ---------------------------------------------------------------- limits

struct Check {
    name: &'static str,
    ok: bool,
    saw: String,
}

fn check(name: &'static str, ok: bool, saw: impl Into<String>) -> Check {
    Check {
        name,
        ok,
        saw: saw.into(),
    }
}

fn closed_with(e: &Ended, code: u16, knob: &str) -> bool {
    matches!(e, Ended::Closed(Some(c), r) if *c == code && (knob.is_empty() || r.contains(knob)))
}

async fn limits(args: Arc<Args>, target: Arc<Target>, plane: &Plane) -> bool {
    let info: serde_json::Value = reqwest::get(format!("http://{}/info", target.addr))
        .await
        .expect("GET /info")
        .json()
        .await
        .expect("/info json");
    let l = &info["limits"];
    let n = |k: &str| l[k].as_u64().unwrap_or(0) as usize;
    println!("limits in force: {l}");
    let stats = Arc::new(Stats {
        frames_out: AtomicU64::new(0),
        frames_in: AtomicU64::new(0),
    });
    // Nodes 1000.. are the limit checks' own.
    let quiet = Arc::new(Args {
        frames: 0,
        ..Args::parse_from(["load"])
    });
    let mut node_keys = HashMap::new();
    for i in 1000..1003 {
        let key = Arc::new(NodeKey::generate().expect("key"));
        plane.keys.lock().unwrap().insert(
            i,
            base64::engine::general_purpose::STANDARD.encode(key.public()),
        );
        node_keys.insert(i, Arc::clone(&key));
        if i < 1002 {
            node(
                Arc::clone(&target),
                i,
                key,
                Arc::clone(&quiet),
                Arc::clone(&stats),
            )
            .await
            .expect("limit node");
        }
    }
    let mut checks = Vec::new();
    let mut ip = 0usize; // a fresh address per check: 127.2.0.x
    let mut fresh = || {
        ip += 1;
        source(2, ip)
    };

    // Message size: one byte over, from an attached client.
    let max = n("max_message_bytes");
    if max > 0 {
        let (mut ws, _) = attach(&target, 1000, "big", fresh()).await.expect("attach");
        let _ = ws.send(Message::Text("x".repeat(max + 1))).await;
        let e = close_of(&mut ws, Duration::from_secs(30)).await;
        checks.push(check(
            "message size",
            closed_with(&e, 1009, "RELAY_MAX_MESSAGE_BYTES"),
            format!("{e:?}"),
        ));
    }

    // Client rate: three seconds' worth at once.
    let rate = n("client_msgs_per_sec");
    if rate > 0 {
        let (mut ws, _) = attach(&target, 1000, "rate", fresh())
            .await
            .expect("attach");
        for k in 0..rate * 3 + 10 {
            if ws
                .send(Message::Text(format!("{{\"noop\":{k}}}")))
                .await
                .is_err()
            {
                break;
            }
        }
        let e = close_of(&mut ws, Duration::from_secs(10)).await;
        checks.push(check(
            "client rate",
            closed_with(&e, 4429, "RELAY_MAX_CLIENT_RATE"),
            format!("{e:?}"),
        ));
    }

    // Node rate: a node that floods.
    let rate = n("node_msgs_per_sec");
    if rate > 0 {
        let mut ws = match dial(&target, "/node", Some("node:1002"), fresh()).await {
            Dial::Open(ws) => *ws,
            _ => panic!("node 1002 dial"),
        };
        let nonce = match serde_json::from_str::<ToNode>(
            &next_text(&mut ws, Duration::from_secs(5))
                .await
                .expect("challenge"),
        ) {
            Ok(ToNode::Challenge { nonce }) => nonce,
            other => panic!("{other:?}"),
        };
        let sig = node_keys[&1002]
            .sign(orrery_relay::challenge_message(&machine(1002), &nonce).as_bytes());
        let auth = serde_json::to_string(&ToRelay::Auth {
            signature: base64::engine::general_purpose::STANDARD.encode(sig),
        })
        .unwrap();
        ws.send(Message::Text(auth)).await.expect("auth");
        let _ = next_text(&mut ws, Duration::from_secs(5)).await;
        let flood = serde_json::to_string(&ToRelay::Data {
            ch: 999_999,
            body: "{}".into(),
        })
        .unwrap();
        for _ in 0..rate * 3 + 10 {
            if ws.feed(Message::Text(flood.clone())).await.is_err() {
                break;
            }
        }
        let _ = ws.flush().await;
        let e = close_of(&mut ws, Duration::from_secs(10)).await;
        checks.push(check(
            "node rate",
            closed_with(&e, 4429, "RELAY_MAX_NODE_RATE"),
            format!("{e:?}"),
        ));
    }

    // Clients per session: one more than the limit, from enough addresses.
    let per = n("clients_per_session");
    if per > 0 {
        let mut held = Vec::new();
        let mut refused = None;
        for k in 0..=per {
            let from = source(3, k / 32);
            match attach(&target, 1001, "crowded", from).await {
                Ok((ws, _)) => held.push(ws),
                Err(e) => {
                    refused = Some((k, e));
                    break;
                }
            }
        }
        let ok = matches!(&refused, Some((k, e)) if *k == per && e.contains("RELAY_MAX_CLIENTS_PER_SESSION"));
        checks.push(check("clients per session", ok, format!("{refused:?}")));
        for mut ws in held {
            let _ = ws.send(Message::Close(None)).await;
        }
    }

    // Sessions per node: one more distinct session than the limit.
    let sessions = n("sessions_per_node");
    if sessions > 0 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let mut held = Vec::new();
        let mut refused = None;
        for k in 0..=sessions {
            let from = source(4, k / 32);
            match attach(&target, 1001, &format!("many{k}"), from).await {
                Ok((ws, _)) => held.push(ws),
                Err(e) => {
                    refused = Some((k, e));
                    break;
                }
            }
        }
        let ok = matches!(&refused, Some((k, e)) if *k == sessions && e.contains("RELAY_MAX_SESSIONS_PER_NODE"));
        checks.push(check("sessions per node", ok, format!("{refused:?}")));
        for mut ws in held {
            let _ = ws.send(Message::Close(None)).await;
        }
    }

    // Sockets per address: one more open socket than the limit.
    let per_ip = n("connections_per_ip");
    if per_ip > 0 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let from = fresh();
        let mut held = Vec::new();
        let mut refused = None;
        for k in 0..=per_ip {
            match attach(&target, 1001, &format!("ip{}", k / 16), from).await {
                Ok((ws, _)) => held.push(ws),
                Err(e) => {
                    refused = Some((k, e));
                    break;
                }
            }
        }
        let ok = matches!(&refused, Some((k, e)) if *k == per_ip && e.starts_with("HTTP 429") && e.contains("RELAY_MAX_CONNECTIONS_PER_IP"));
        checks.push(check("connections per address", ok, format!("{refused:?}")));
        for mut ws in held {
            let _ = ws.send(Message::Close(None)).await;
        }
    }

    // New sockets per address a minute: open and close one past the burst.
    let per_min = n("connects_per_minute");
    if per_min > 0 {
        let from = fresh();
        let mut refused = None;
        for k in 0..=per_min {
            match dial(&target, "/client/load-m1001/rate-min", None, from).await {
                Dial::Http(429, retry, body) => {
                    refused = Some((k, retry, body));
                    break;
                }
                Dial::Open(mut ws) => {
                    // Close and wait for the relay's side to end, so the
                    // open-socket count does not trip first.
                    let _ = ws.send(Message::Close(None)).await;
                    let _ = close_of(&mut ws, Duration::from_secs(5)).await;
                }
                _ => {}
            }
        }
        let ok = matches!(&refused, Some((_, Some(_), b)) if b.contains("RELAY_MAX_CONNECTS_PER_MINUTE"));
        checks.push(check("connects per minute", ok, format!("{refused:?}")));
    }

    // Hello timeout: a client that says nothing.
    let hello = l["hello_timeout_secs"].as_u64().unwrap_or(10);
    {
        let started = Instant::now();
        let e = match dial(&target, "/client/load-m1001/mute", None, fresh()).await {
            Dial::Open(mut ws) => close_of(&mut ws, Duration::from_secs(hello + 10)).await,
            _ => Ended::Error("dial".into()),
        };
        checks.push(check(
            "hello timeout",
            closed_with(&e, 4408, "RELAY_HELLO_TIMEOUT_SECS"),
            format!("{e:?} after {:.1} s", started.elapsed().as_secs_f64()),
        ));
    }

    // Idle timeout: an attached client that stops reading, so sends no pong.
    // Its WebSocket layer would answer the queued pings on the next read
    // (and fail, the relay being gone), so the close frame is looked for in
    // the raw bytes the relay sent.
    let idle = l["idle_timeout_secs"].as_u64().unwrap_or(90);
    {
        let (mut ws, _) = attach(&target, 1001, "idle", fresh())
            .await
            .expect("attach");
        let started = Instant::now();
        tokio::time::sleep(Duration::from_secs(idle) + Duration::from_secs(idle / 3 + 2)).await;
        let raw = read_raw(ws.get_mut(), Duration::from_secs(10)).await;
        let closed = close_in(&raw);
        let ok = matches!(&closed, Some((4408, r)) if r.contains("RELAY_IDLE_TIMEOUT_SECS"));
        checks.push(check(
            "idle timeout",
            ok,
            format!(
                "{closed:?} in {} raw bytes, {:.1} s after the last word",
                raw.len(),
                started.elapsed().as_secs_f64()
            ),
        ));
    }

    let _ = args;
    println!("--- limits");
    let mut all = true;
    for c in &checks {
        all &= c.ok;
        println!(
            "{} {:<24} {}",
            if c.ok { "PASS" } else { "FAIL" },
            c.name,
            c.saw.chars().take(220).collect::<String>()
        );
    }
    all
}

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let args = Arc::new(Args::parse());
    let plane = Arc::new(Plane {
        keys: Mutex::default(),
        relay_token: args.relay_token.clone(),
    });
    let cloud = mock_cloud(Arc::clone(&plane), &args.cloud_listen).await;
    println!("mock control plane on http://{cloud}");
    let target = Arc::new(start_relay(&args, cloud, &args.relay_args).await);
    let mut ok = true;
    if !args.limits {
        ok &= load(Arc::clone(&args), Arc::clone(&target), &plane).await;
    }
    if args.limits || args.and_limits {
        ok &= limits(Arc::clone(&args), Arc::clone(&target), &plane).await;
    }
    println!("{}", if ok { "OK" } else { "FAILED" });
    // Stop the relay this run started (its PID only).
    let child = target.child.lock().unwrap().take();
    if let Some(mut child) = child {
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
    std::process::exit(i32::from(!ok));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_in_finds_the_close_frame_after_pings() {
        // ping (empty), then close 4408 "idle".
        let mut raw = vec![0x89, 0x00, 0x88, 6];
        raw.extend_from_slice(&4408u16.to_be_bytes());
        raw.extend_from_slice(b"idle");
        assert_eq!(close_in(&raw), Some((4408, "idle".to_owned())));
        assert_eq!(close_in(&[0x89, 0x00]), None);
    }

    #[test]
    fn percentiles_pick_from_the_sorted_list() {
        let v: Vec<Duration> = (1..=100).map(Duration::from_millis).collect();
        assert_eq!(pct(&v, 0.5), Duration::from_millis(51));
        assert_eq!(pct(&v, 0.95), Duration::from_millis(95));
        assert_eq!(pct(&v, 1.0), Duration::from_millis(100));
        assert_eq!(pct(&[], 0.5), Duration::ZERO);
    }
}
