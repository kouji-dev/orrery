//! Orrery Cloud and the relay from the real binary (platform plans 02 and 04,
//! harness decision 0045): `node join` pairs with a device code and writes
//! the cloud's configuration into the user layer; `login` signs a terminal
//! in; `machines --json` and `sessions --json` print the control plane's
//! answer; and `attach <machine>/<session> -p` runs a turn on a node that is
//! reachable only through the relay. The control plane is a mock (axum, in
//! this process); the relay is the real one, in this process too; the node is
//! the real binary with the fixture provider. No network beyond loopback, no
//! paid API.
// Cloud mode is the `cloud` feature (harness decision 0059).
#![cfg(feature = "cloud")]

mod common;

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use common::{FINAL_TAIL, base, home_with, stream, workspace};
use serde_json::{Value, json};

const RELAY_TOKEN: &str = "relay-secret";
const NODE_TOKEN: &str = "ocn_box";
const CLIENT_TOKEN: &str = "occ_me";
/// A client token the mock says ran out (`401 token_expired`).
const EXPIRED_TOKEN: &str = "occ_expired";
const MACHINE: &str = "m-box";
/// A node token the mock no longer accepts (the node must sign in again).
const STALE_TOKEN: &str = "ocn_stale";
const SECRET: &str = "sk-from-the-cloud";

#[derive(Default)]
struct Cloud {
    public_key: Option<String>,
    polls: usize,
    started: Vec<Value>,
    online: bool,
    heartbeats: usize,
    config_fetches: usize,
    /// What `/node/config` serves instead of the provider key, once set.
    config: Option<String>,
    last_heartbeat: Option<Value>,
    commands: Vec<Value>,
    acks: Vec<(String, Value)>,
    /// `POST /node/commands/:id/progress`: each command's lines, in order.
    progress: Vec<(String, String)>,
    /// `instances/join` hands out [`STALE_TOKEN`], which nothing accepts.
    stale_join: bool,
    /// Sign-in challenges handed out and not spent yet.
    nonces: Vec<String>,
    /// Each `/node/auth`: the bearer it presented, and its body.
    node_auths: Vec<(Option<String>, Value)>,
    /// The person's answers (platform plan 11): when set, `/node/config`
    /// answers JSON to a node that accepts it, once.
    answers: Option<Value>,
    /// The keys `/node/config` says it holds sealed, in its JSON answer.
    sealed: Vec<String>,
    /// Each `POST /node/config/upload` body.
    uploads: Vec<Value>,
    /// `POST /node/config/push` exists (platform decision 0022); 404 otherwise,
    /// as an older Cloud.
    push_supported: bool,
    /// It exists but cannot be reached for now (503): the node queues.
    push_down: bool,
    /// Each `POST /node/config/push` body that was applied.
    pushes: Vec<Value>,
    /// Each `POST /machines/join` body.
    machine_joins: Vec<Value>,
    /// Joins answer `409 key_in_use`.
    key_in_use: bool,
    /// Sessions kept in full (platform decision 0013): each one's entries by
    /// `seq`, as the node pushed them.
    kept: std::collections::BTreeMap<String, std::collections::BTreeMap<i64, Value>>,
}

// ------------------------------------------------- sessions kept in Cloud

async fn kept_lease(h: HeaderMap, UrlPath(_): UrlPath<String>) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    Json(json!({ "machine_id": MACHINE, "epoch": 1, "expires_at": 0, "next_seq": 1 }))
        .into_response()
}

async fn kept_entries(
    State(c): State<Shared>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Json(b): Json<Value>,
) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let mut c = c.lock().unwrap();
    let log = c.kept.entry(id).or_default();
    for e in b["entries"].as_array().into_iter().flatten() {
        let body: Value = serde_json::from_str(e["body"].as_str().unwrap_or("null")).unwrap();
        log.insert(
            e["seq"].as_i64().unwrap(),
            json!({
                "epoch": b["epoch"], "seq": e["seq"], "kind": e["kind"], "key": e["key"],
                "hash": e["hash"], "at": 1, "body": body,
            }),
        );
    }
    let next = log.keys().last().map_or(1, |s| s + 1);
    Json(json!({ "stored": true, "next_seq": next, "fork": false })).into_response()
}

async fn kept_list(State(c): State<Shared>, h: HeaderMap) -> Response {
    if bearer(&h).as_deref() != Some(CLIENT_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let c = c.lock().unwrap();
    let beat = c.last_heartbeat.clone().unwrap_or_default();
    let sessions: Vec<Value> = c.kept.iter().map(|(id, log)| {
        let unsynced = beat["sessions"].as_array().into_iter().flatten()
            .find(|s| s["id"] == id.as_str()).and_then(|s| s["unsynced"].as_i64());
        json!({
            "id": id, "machine_id": MACHINE, "machine_name": "box",
            "presence": if c.online { "online" } else { "offline" }, "epoch": 1,
            "lease": "expired", "title": null, "entries": log.len(),
            "offline_since": (!c.online).then_some(1_792_281_600), "unsynced": unsynced, "forks": [],
        })
    }).collect();
    Json(json!({ "sessions": sessions })).into_response()
}

async fn kept_log(
    State(c): State<Shared>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Response {
    if bearer(&h).as_deref() != Some(CLIENT_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let c = c.lock().unwrap();
    let Some(log) = c.kept.get(&id) else {
        return api_error(StatusCode::NOT_FOUND, "not_found");
    };
    let after: i64 = q
        .get("after")
        .and_then(|a| a.split(',').nth(1)?.parse().ok())
        .unwrap_or(0);
    // Two a page, so the reader has to follow `next`.
    let rest: Vec<&Value> = log.range(after + 1..).map(|(_, e)| e).collect();
    let page: Vec<Value> = rest.iter().take(2).map(|e| (*e).clone()).collect();
    let next = (rest.len() > 2).then(|| json!({ "epoch": 1, "seq": page[1]["seq"] }));
    Json(
        json!({ "session_id": id, "machine_id": MACHINE, "epoch": 1, "lease": "expired",
        "fork": null, "entries": page, "next": next }),
    )
    .into_response()
}

type Shared = Arc<Mutex<Cloud>>;

fn bearer(h: &HeaderMap) -> Option<String> {
    h.get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_owned)
}

fn api_error(status: StatusCode, code: &str) -> Response {
    (status, Json(json!({ "error": code, "message": code }))).into_response()
}

fn key_in_use() -> Response {
    (
        StatusCode::CONFLICT,
        Json(json!({ "error": "key_in_use", "message":
            "this key is in use on another computer; run `orrery node join --force` here to make it a new machine" })),
    )
        .into_response()
}

/// `POST /machines/join` (platform decision 0023 §1): a token the desktop app got;
/// this machine was known by its host, so it is taken over.
async fn machines_join(State(c): State<Shared>, Json(b): Json<Value>) -> Response {
    if b["join_token"] != "ade-once" {
        return api_error(StatusCode::UNAUTHORIZED, "invalid_join_token");
    }
    let mut c = c.lock().unwrap();
    c.public_key = b["public_key"].as_str().map(str::to_owned);
    c.machine_joins.push(b);
    Json(json!({
        "access_token": NODE_TOKEN, "scope": "node", "account_id": "a-1",
        "machine_id": MACHINE, "machine_name": "box (dev)", "resolution": "took_over",
    }))
    .into_response()
}

async fn node_config_push(State(c): State<Shared>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let mut c = c.lock().unwrap();
    if !c.push_supported {
        return api_error(StatusCode::NOT_FOUND, "not_found");
    }
    if c.push_down {
        return api_error(StatusCode::SERVICE_UNAVAILABLE, "unavailable");
    }
    let applied: Vec<Value> = b["changes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|ch| ch["key"].clone())
        .collect();
    c.pushes.push(b);
    Json(json!({ "applied": applied, "version": c.pushes.len() })).into_response()
}

async fn pair_start(State(c): State<Shared>, Json(b): Json<Value>) -> Response {
    let mut c = c.lock().unwrap();
    if c.key_in_use {
        return key_in_use();
    }
    if b["kind"] == "node" {
        c.public_key = b["public_key"].as_str().map(str::to_owned);
    }
    c.started.push(b.clone());
    let kind = b["kind"].as_str().unwrap_or_default();
    (
        StatusCode::CREATED,
        Json(json!({
            "device_code": format!("dev-{kind}"),
            "user_code": "ABCD-EFGH",
            "verification_uri": "http://cloud.test/pair",
            "verification_uri_complete": "http://cloud.test/pair?code=ABCD-EFGH",
            "expires_in": 600,
            "interval": 1,
        })),
    )
        .into_response()
}

async fn pair_poll(State(c): State<Shared>, Json(b): Json<Value>) -> Response {
    let mut c = c.lock().unwrap();
    c.polls += 1;
    // Pending once, then approved: the CLI keeps polling.
    if c.polls % 2 == 1 {
        return api_error(StatusCode::BAD_REQUEST, "authorization_pending");
    }
    match b["device_code"].as_str() {
        Some("dev-node") => Json(json!({
            "token_type": "bearer", "access_token": NODE_TOKEN, "scope": "node",
            "account_id": "a-1", "machine_id": MACHINE,
        }))
        .into_response(),
        Some("dev-client") => Json(json!({
            "token_type": "bearer", "access_token": CLIENT_TOKEN, "scope": "client", "account_id": "a-1",
        }))
        .into_response(),
        _ => api_error(StatusCode::BAD_REQUEST, "invalid_grant"),
    }
}

async fn node_commands(State(c): State<Shared>, h: HeaderMap) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let c = c.lock().unwrap();
    let acked: Vec<&str> = c.acks.iter().map(|(id, _)| id.as_str()).collect();
    let pending: Vec<Value> = c
        .commands
        .iter()
        .filter(|cmd| !acked.contains(&cmd["id"].as_str().unwrap_or_default()))
        .cloned()
        .collect();
    Json(json!({ "commands": pending })).into_response()
}

async fn node_ack(
    State(c): State<Shared>,
    axum::extract::Path(id): axum::extract::Path<String>,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    c.lock().unwrap().acks.push((id.clone(), b));
    Json(json!({ "id": id, "state": "done" })).into_response()
}

async fn node_progress(
    State(c): State<Shared>,
    axum::extract::Path(id): axum::extract::Path<String>,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let mut c = c.lock().unwrap();
    for line in b["lines"].as_array().cloned().unwrap_or_default() {
        c.progress
            .push((id.clone(), line.as_str().unwrap_or_default().to_owned()));
    }
    Json(json!({ "id": id, "state": "running" })).into_response()
}

async fn instance_join(State(c): State<Shared>, Json(b): Json<Value>) -> Response {
    if c.lock().unwrap().key_in_use {
        return key_in_use();
    }
    if b["join_token"] != "join-once" || b["public_key"].as_str().is_none_or(str::is_empty) {
        return api_error(StatusCode::UNAUTHORIZED, "invalid_join_token");
    }
    let mut c = c.lock().unwrap();
    c.public_key = b["public_key"].as_str().map(str::to_owned);
    let token = if c.stale_join {
        STALE_TOKEN
    } else {
        NODE_TOKEN
    };
    Json(json!({
        "token_type": "bearer", "access_token": token, "scope": "node",
        "account_id": "a-1", "machine_id": MACHINE,
    }))
    .into_response()
}

async fn node_config(State(c): State<Shared>, h: HeaderMap) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let mut c = c.lock().unwrap();
    c.config_fetches += 1;
    let text = c
        .config
        .clone()
        .unwrap_or_else(|| format!("[providers.anthropic]\napiKey = \"{SECRET}\"\n"));
    let json = h
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json"));
    if json && let Some(answers) = c.answers.take() {
        return Json(json!({ "config": text, "answers": answers, "secrets": c.sealed }))
            .into_response();
    }
    ([("content-type", "application/toml; charset=utf-8")], text).into_response()
}

async fn node_config_upload(
    State(c): State<Shared>,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    c.lock().unwrap().uploads.push(b);
    Json(json!({ "ok": true })).into_response()
}

async fn node_ok(State(c): State<Shared>, h: HeaderMap) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    c.lock().unwrap().heartbeats += 1;
    Json(json!({ "presence": "online", "next_heartbeat_in": 30 })).into_response()
}

async fn node_auth_challenge(State(c): State<Shared>) -> Response {
    let mut c = c.lock().unwrap();
    let nonce = format!("ona_{}", c.nonces.len() + c.node_auths.len());
    c.nonces.push(nonce.clone());
    Json(json!({ "nonce": nonce, "expires_in": 60 })).into_response()
}

/// `/node/auth` as the cloud does it: the challenge spent once, the
/// signature checked against the paired key, the held token kept when valid.
async fn node_auth(State(c): State<Shared>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    use base64::Engine as _;
    let mut c = c.lock().unwrap();
    c.node_auths.push((bearer(&h), b.clone()));
    let Some(at) = c.nonces.iter().position(|n| b["nonce"] == n.as_str()) else {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    let nonce = c.nonces.remove(at);
    let message = orrery_relay::node_auth_message(
        &nonce,
        b["machine_id"].as_str().unwrap_or(""),
        b["timestamp"].as_i64().unwrap_or(0),
    );
    let b64 = base64::engine::general_purpose::STANDARD;
    let (Some(pk), Some(sig)) = (
        c.public_key.as_deref().and_then(|k| b64.decode(k).ok()),
        b["signature"].as_str().and_then(|s| b64.decode(s).ok()),
    ) else {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    if ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pk)
        .verify(message.as_bytes(), &sig)
        .is_err()
    {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    Json(
        json!({ "token_type": "bearer", "access_token": NODE_TOKEN, "scope": "node",
                 "machine_id": MACHINE, "rotated": bearer(&h).as_deref() != Some(NODE_TOKEN) }),
    )
    .into_response()
}

async fn verify(State(c): State<Shared>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    if bearer(&h).as_deref() != Some(RELAY_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    match b["token"].as_str() {
        Some(NODE_TOKEN) => Json(json!({
            "account_id": "a-1", "scope": "node", "machine_id": MACHINE,
            "public_key": c.lock().unwrap().public_key,
        }))
        .into_response(),
        Some(CLIENT_TOKEN) => {
            Json(json!({ "account_id": "a-1", "scope": "client", "machine_id": null }))
                .into_response()
        }
        _ => api_error(StatusCode::UNAUTHORIZED, "unauthorized"),
    }
}

async fn presence(State(c): State<Shared>, Json(b): Json<Value>) -> Response {
    c.lock().unwrap().online = b["online"].as_bool().unwrap_or_default();
    Json(json!({ "presence": "online" })).into_response()
}

async fn machines(State(c): State<Shared>, h: HeaderMap) -> Response {
    if bearer(&h).as_deref() == Some(EXPIRED_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "token_expired");
    }
    if bearer(&h).as_deref() != Some(CLIENT_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let online = c.lock().unwrap().online;
    Json(json!({ "machines": [{
        "id": MACHINE, "name": "box", "kind": "computer", "os": "linux", "size": null,
        "node_version": "0.0.0", "repos": [], "presence": if online { "online" } else { "offline" },
        "last_seen_at": 1, "active_sessions": 0, "created_at": 1, "instance": null,
    }]}))
    .into_response()
}

async fn sessions(h: HeaderMap) -> Response {
    if bearer(&h).as_deref() != Some(CLIENT_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    Json(json!({ "sessions": [{
        "machine_id": MACHINE, "id": "s-1", "title": "repo", "repo": null, "agent": null,
        "state": "idle", "needs_you": false, "updated_at": 1,
    }]}))
    .into_response()
}

async fn heartbeat(State(c): State<Shared>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    if bearer(&h).as_deref() != Some(NODE_TOKEN) {
        return api_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let mut c = c.lock().unwrap();
    c.heartbeats += 1;
    c.last_heartbeat = Some(b);
    Json(json!({ "presence": "online", "next_heartbeat_in": 30 })).into_response()
}

/// The mock control plane, and the real relay in front of it.
async fn cloud_and_relay() -> (String, String, Shared) {
    let shared: Shared = Arc::default();
    let api = axum::Router::new()
        .route("/pair/start", post(pair_start))
        .route("/pair/poll", post(pair_poll))
        .route("/instances/join", post(instance_join))
        .route("/node/auth/challenge", get(node_auth_challenge))
        .route("/node/auth", post(node_auth))
        .route("/node/commands", get(node_commands))
        .route("/node/commands/:id/ack", post(node_ack))
        .route("/node/commands/:id/progress", post(node_progress))
        .route("/node/config", get(node_config))
        .route("/node/config/upload", post(node_config_upload))
        .route("/node/config/push", post(node_config_push))
        .route("/machines/join", post(machines_join))
        .route("/node/register", post(node_ok))
        .route("/node/heartbeat", post(heartbeat))
        .route("/relay/verify", post(verify))
        .route("/relay/presence", post(presence))
        .route("/machines", get(machines))
        .route("/sessions", get(sessions))
        .route("/node/sessions/:id/lease", post(kept_lease))
        .route("/node/sessions/:id/entries", post(kept_entries))
        .route("/sessions/kept", get(kept_list))
        .route("/sessions/:id/log", get(kept_log))
        .with_state(Arc::clone(&shared));
    let app = axum::Router::new().nest("/api/v1", api);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cloud = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let relay = orrery_relay::server::serve(
        "127.0.0.1:0".parse().unwrap(),
        orrery_relay::server::RelayConfig::new(cloud.clone(), RELAY_TOKEN),
    )
    .await
    .unwrap();
    let url = relay.url();
    // Lives as long as the test's runtime.
    std::mem::forget(relay);
    (cloud, url, shared)
}

fn sandboxed<'a>(cmd: &'a mut Command, home: &Path) -> &'a mut Command {
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped());
    // `ORRERY_HOME` wins over `HOME`: left set, every test shares one home, or a real one.
    cmd.env_remove("ORRERY_HOME")
        .env_remove("ORRERY_NODE_ID")
        .env_remove("ORRERY_SESSION")
        .env_remove("ORRERY_TERMINAL")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env("COMPUTERNAME", "this-test-box")
        .env("HOSTNAME", "this-test-box")
        // Joining starts the node and registers it at login: not in a test.
        .env("ORRERY_NO_AUTOSTART", "1")
        .env_remove("ORRERY_ENDPOINT")
        .env_remove("ORRERY_TOKEN")
        .env_remove("ORRERY_NODE_TOKEN")
        .env_remove("INVOCATION_ID")
}

async fn orrery(dir: &Path, home: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    sandboxed(&mut cmd, home)
        .arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null());
    tokio::task::spawn_blocking(move || cmd.output().expect("the orrery binary runs"))
        .await
        .unwrap()
}

fn said(out: &Output) -> String {
    format!(
        "status {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// `node join <relay>`: the relay names the cloud, the device code is shown
/// and polled until approved, the enrolment is kept owner-only, and the
/// cloud's provider key lands in the user layer where the harness reads it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn node_join_pairs_and_writes_the_cloud_config() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (
        workspace(),
        home_with("# typed here\n[ui]\ntheme = \"dark\"\n"),
    );
    let out = orrery(
        dir.path(),
        home.path(),
        &["node", "join", &relay, "--name", "box", "--json"],
    )
    .await;
    assert!(out.status.success(), "{}", said(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut lines = stdout.lines();
    let code: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    assert_eq!(
        code["user_code"], "ABCD-EFGH",
        "the code first, for a script to show"
    );
    let done: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    assert_eq!(done["machine_id"], MACHINE, "{stdout}");
    assert_eq!(done["config"]["written"][0], "providers.anthropic.apiKey");
    assert!(String::from_utf8_lossy(&out.stderr).contains("ABCD-EFGH"));

    let started = shared.lock().unwrap().started[0].clone();
    assert_eq!(started["kind"], "node");
    assert_eq!(started["name"], "box");
    assert!(
        started["public_key"]
            .as_str()
            .is_some_and(|k| !k.is_empty())
    );

    let enrolment: Value = serde_json::from_str(
        &std::fs::read_to_string(home.path().join(".orrery/node/cloud.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(enrolment["machine_id"], MACHINE);
    assert_eq!(enrolment["token"], NODE_TOKEN);
    assert_eq!(enrolment["relay_url"], relay.as_str());

    let user = home.path().join(".orrery/config.toml");
    let cfg = orrery_config::UserConfig::open(&user).unwrap();
    assert_eq!(cfg.setting("anthropic", "apiKey").as_deref(), Some(SECRET));
    let text = std::fs::read_to_string(&user).unwrap();
    assert!(
        text.contains("# typed here") && text.contains("theme"),
        "hand keys stay: {text}"
    );
    // `config explain` reads it from the user layer: the file alone carries it.
    let explained = orrery(
        dir.path(),
        home.path(),
        &["config", "explain", "providers.anthropic.apiKey"],
    )
    .await;
    let all = said(&explained);
    assert!(all.contains("user"), "{all}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&user).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "secrets land owner-only");
    }
}

/// `login`, then `machines --json` and `sessions --json`: the control
/// plane's answers, verbatim; signed out, each says how to sign in.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn login_then_machines_and_sessions_json() {
    let (_cloud, relay, _shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));

    let out = orrery(dir.path(), home.path(), &["machines", "--json"]).await;
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    assert!(said(&out).contains("orrery login"), "{}", said(&out));

    let out = orrery(dir.path(), home.path(), &["login", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    let saved: Value = serde_json::from_str(
        &std::fs::read_to_string(home.path().join(".orrery/cloud.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved["token"], CLIENT_TOKEN);

    let out = orrery(dir.path(), home.path(), &["machines", "--json"]).await;
    assert!(out.status.success(), "{}", said(&out));
    let listed: Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", said(&out)));
    let m = &listed["machines"][0];
    for key in [
        "id",
        "name",
        "kind",
        "os",
        "presence",
        "active_sessions",
        "instance",
    ] {
        assert!(m.get(key).is_some(), "machines[].{key}: {listed}");
    }
    assert_eq!(m["name"], "box");

    let out = orrery(dir.path(), home.path(), &["sessions", "--json"]).await;
    assert!(out.status.success(), "{}", said(&out));
    let listed: Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", said(&out)));
    assert_eq!(listed["sessions"][0]["machine_id"], MACHINE);

    let human = orrery(dir.path(), home.path(), &["machines"]).await;
    assert!(
        String::from_utf8_lossy(&human.stdout).contains("box"),
        "{}",
        said(&human)
    );

    let out = orrery(dir.path(), home.path(), &["logout"]).await;
    assert!(out.status.success());
    assert!(!home.path().join(".orrery/cloud.json").exists());
}

/// A sign-in unused for 30 days: the cloud answers `401 token_expired`, and
/// the CLI says so and how to sign in again (exit 2), not a generic refusal.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_expired_sign_in_says_token_expired_and_orrery_login() {
    let (_cloud, relay, _shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    let out = orrery(dir.path(), home.path(), &["login", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    let path = home.path().join(".orrery/cloud.json");
    let mut saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    saved["token"] = json!(EXPIRED_TOKEN);
    std::fs::write(&path, saved.to_string()).unwrap();

    let out = orrery(dir.path(), home.path(), &["machines"]).await;
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    let all = said(&out);
    assert!(
        all.contains("token expired") && all.contains("orrery login"),
        "{all}"
    );
}

/// A cloud instance: cloud-init runs one line, `node join --env-file`, and
/// the node is enrolled, running and dialling the relay. (The service is
/// skipped here, `ORRERY_NODE_NO_SERVICE`: a test does not register one on
/// the machine it runs on.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn join_env_file_enrols_and_starts_the_node() {
    let (cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    let env = dir.path().join("join.env");
    std::fs::write(
        &env,
        format!(
            "ORRERY_CLOUD_URL={cloud}\nORRERY_RELAY_URL={relay}\nORRERY_JOIN_TOKEN=join-once\n"
        ),
    )
    .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    sandboxed(&mut cmd, home.path())
        .env("ORRERY_NODE_NO_SERVICE", "1")
        .env_remove("ORRERY_NO_AUTOSTART")
        .args(base(dir.path(), &["text-turn.jsonl"]))
        .args(["node", "join", "--env-file"])
        .arg(&env)
        .stdin(Stdio::null());
    // Files, not pipes: the node it starts outlives it (out of its job) and
    // inherits its handles, so a pipe would never reach end of file.
    let (out_path, err_path) = (dir.path().join("join.out"), dir.path().join("join.err"));
    cmd.stdout(std::fs::File::create(&out_path).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap());
    let status = tokio::task::spawn_blocking(move || cmd.status().unwrap())
        .await
        .unwrap();
    let out = Output {
        status,
        stdout: std::fs::read(&out_path).unwrap_or_default(),
        stderr: std::fs::read(&err_path).unwrap_or_default(),
    };
    assert!(out.status.success(), "{}", said(&out));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("joined as machine m-box"), "{}", said(&out));
    assert!(
        err.contains("node up"),
        "it started the node: {}",
        said(&out)
    );

    let started = Instant::now();
    while !shared.lock().unwrap().online {
        if started.elapsed() > Duration::from_secs(30) {
            let _ = orrery(dir.path(), home.path(), &["node", "down"]).await;
            let log = std::fs::read_to_string(home.path().join(".orrery/node/node.log"))
                .unwrap_or_default();
            panic!(
                "the node never reached the relay; it said:
{log}
join said: {}",
                said(&out)
            );
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let down = orrery(dir.path(), home.path(), &["node", "down"]).await;
    assert!(down.status.success(), "{}", said(&down));
}

/// docs/security.md §2.1: a node whose token is refused signs in again over
/// the control plane's challenge (nonce, machine, timestamp), presenting the
/// token it holds, saves what it gets back, and comes online with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn node_auth_a_refused_node_signs_a_challenge_and_comes_back() {
    let (cloud, relay, shared) = cloud_and_relay().await;
    shared.lock().unwrap().stale_join = true;
    let (dir, home) = (workspace(), home_with(""));
    let env = dir.path().join("join.env");
    std::fs::write(
        &env,
        format!(
            "ORRERY_CLOUD_URL={cloud}
ORRERY_RELAY_URL={relay}
ORRERY_JOIN_TOKEN=join-once
"
        ),
    )
    .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    sandboxed(&mut cmd, home.path())
        .env("ORRERY_NODE_NO_SERVICE", "1")
        .env_remove("ORRERY_NO_AUTOSTART")
        .args(base(dir.path(), &["text-turn.jsonl"]))
        .args(["node", "join", "--env-file"])
        .arg(&env)
        .stdin(Stdio::null());
    let (out_path, err_path) = (dir.path().join("join.out"), dir.path().join("join.err"));
    cmd.stdout(std::fs::File::create(&out_path).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap());
    let status = tokio::task::spawn_blocking(move || cmd.status().unwrap())
        .await
        .unwrap();
    let out = Output {
        status,
        stdout: std::fs::read(&out_path).unwrap_or_default(),
        stderr: std::fs::read(&err_path).unwrap_or_default(),
    };
    assert!(out.status.success(), "{}", said(&out));

    let started = Instant::now();
    while !shared.lock().unwrap().online {
        if started.elapsed() > Duration::from_secs(30) {
            let _ = orrery(dir.path(), home.path(), &["node", "down"]).await;
            let log = std::fs::read_to_string(home.path().join(".orrery/node/node.log"))
                .unwrap_or_default();
            panic!(
                "the node never came back online; it said:
{log}
join said: {}",
                said(&out)
            );
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let down = orrery(dir.path(), home.path(), &["node", "down"]).await;
    assert!(down.status.success(), "{}", said(&down));

    let c = shared.lock().unwrap();
    let (held, first) = c.node_auths.first().expect("the node signed in");
    assert_eq!(
        held.as_deref(),
        Some(STALE_TOKEN),
        "it presents the token it holds"
    );
    assert!(
        first["nonce"]
            .as_str()
            .is_some_and(|n| n.starts_with("ona_")),
        "{first}"
    );
    assert_eq!(first["machine_id"], MACHINE);
    let saved =
        std::fs::read_to_string(home.path().join(".orrery/node/cloud.json")).unwrap_or_default();
    assert!(
        saved.contains(NODE_TOKEN) && !saved.contains(STALE_TOKEN),
        "the new token is saved: {saved}"
    );
}

/// A POST with a bearer token, by hand: the raw response.
async fn reqwest_post(url: &str, token: &str, body: &Value) -> String {
    let rest = url.trim_start_matches("http://");
    let (host, path) = rest
        .split_once('/')
        .map_or((rest, "/".to_owned()), |(h, p)| (h, format!("/{p}")));
    let body = body.to_string();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let host = host.to_owned();
    tokio::task::spawn_blocking(move || {
        use std::io::Write as _;
        let mut socket = std::net::TcpStream::connect(&host).unwrap();
        socket.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        std::io::Read::read_to_string(&mut socket, &mut answer).unwrap();
        answer
    })
    .await
    .unwrap()
}

struct Node(Child);

impl Drop for Node {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The whole path: a node joined to the relay runs a turn submitted by
/// `attach <machine>/<session> -p` from a client that reaches it only
/// through the relay, and the output is the turn's, as it would be locally.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn attach_runs_a_turn_through_the_relay() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    // `work`: the profile Cloud's picker names below (decision 0061 §4).
    let (dir, home) = (workspace(), home_with("[profile.work.env]\nX = \"$X\"\n"));
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    let out = orrery(dir.path(), home.path(), &["login", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));

    let mut args = base(dir.path(), &["tool-call.jsonl", "text-turn.jsonl"]);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the node runs");
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut first)
        .unwrap();
    let mut err = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        let mut sink = String::new();
        let _ = err.read_to_string(&mut sink);
    });
    let _node = Node(child);

    let started = Instant::now();
    while !shared.lock().unwrap().online {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the node never reached the relay"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let started = Instant::now();
    // Its body, not the count: another route counts a beat too and keeps no body, and may answer first.
    while shared.lock().unwrap().last_heartbeat.is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "it never heartbeat"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // The heartbeat says what each session is doing, and what the node has.
    let beat = shared.lock().unwrap().last_heartbeat.clone().unwrap();
    let state = beat["sessions"][0]["state"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        ["idle", "running", "waiting", "done", "failed"].contains(&state.as_str()),
        "{beat}"
    );
    let extensions = beat["extensions"].as_array().expect("an inventory");
    assert!(
        extensions
            .iter()
            .any(|e| e["id"] == "git" && e["source"] == "shipped" && e["version"].is_string()),
        "{beat}"
    );

    // The control plane hints through the relay: the node fetches its
    // configuration at once, not at the next five-minute refresh.
    let fetched = shared.lock().unwrap().config_fetches;
    let hinted = reqwest_post(
        &format!("{relay}/hint"),
        RELAY_TOKEN,
        &json!({ "machine_id": MACHINE, "what": "config" }),
    )
    .await;
    assert!(hinted.starts_with("HTTP/1.1 2"), "{hinted}");
    let started = Instant::now();
    while shared.lock().unwrap().config_fetches <= fetched {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the hint did not refresh the config"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // "Run in the cloud" from the web app: a queued `start_session`, the
    // relay's hint, and the node starts it under the cloud's id, on the repo.
    let repo = tempfile::tempdir().unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@e",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "first",
        ][..],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(repo.path())
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let wanted = orrery_proto::SessionId::new().to_string();
    shared.lock().unwrap().commands.push(json!({
        "id": "c-1", "kind": "start_session", "session_id": wanted,
        "args": { "repo": repo.path().display().to_string(), "agent": "default", "branch": null, "model": null, "profile": "work" },
        "prompt": "hello from the phone",
    }));
    let hinted = reqwest_post(
        &format!("{relay}/hint"),
        RELAY_TOKEN,
        &json!({ "machine_id": MACHINE, "what": "commands" }),
    )
    .await;
    assert!(hinted.starts_with("HTTP/1.1 2"), "{hinted}");
    let started = Instant::now();
    while shared.lock().unwrap().acks.is_empty() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the command was never acknowledged"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (acked, body) = shared.lock().unwrap().acks[0].clone();
    assert_eq!(acked, "c-1");
    assert_eq!(body["ok"], true, "{body}");
    let listed = orrery(dir.path(), home.path(), &["node", "status", "--json"]).await;
    let listed = String::from_utf8_lossy(&listed.stdout).to_string();
    assert!(
        listed.contains(&wanted),
        "the session has the cloud's id: {listed}"
    );
    assert!(
        listed.contains(&format!("agent/{wanted}")),
        "on its own branch: {listed}"
    );
    // The node resolved it with the picked profile, and keeps it for a resume.
    let kept =
        std::fs::read_to_string(home.path().join(".orrery/node/host-sessions.json")).unwrap();
    let kept: Value = serde_json::from_str(&kept).unwrap();
    let row = kept
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == wanted.as_str())
        .cloned();
    assert_eq!(
        row.as_ref().map(|r| r["agent"].clone()),
        Some(json!("work")),
        "{kept}"
    );
    // A profile nobody defined is refused, naming the ones there are.
    shared.lock().unwrap().commands.push(json!({
        "id": "c-2", "kind": "start_session", "session_id": orrery_proto::SessionId::new().to_string(),
        "args": { "repo": repo.path().display().to_string(), "profile": "nope" },
    }));
    let _ = reqwest_post(
        &format!("{relay}/hint"),
        RELAY_TOKEN,
        &json!({ "machine_id": MACHINE, "what": "commands" }),
    )
    .await;
    let started = Instant::now();
    while shared.lock().unwrap().acks.len() < 2 {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "c-2 was never acknowledged"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (acked, body) = shared.lock().unwrap().acks[1].clone();
    assert_eq!(acked, "c-2");
    assert_eq!(body["ok"], false, "{body}");
    assert!(body.to_string().contains("nope"), "{body}");

    // No session named: the node's first. Machine by name, as a person types it.
    let out = orrery(
        dir.path(),
        home.path(),
        &[
            "attach",
            "box/",
            "--ui",
            "json",
            "-p",
            "what is in Cargo.toml?",
        ],
    )
    .await;
    let seen = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}", said(&out));
    assert!(seen.contains("RUN_FINISHED"), "{}", said(&out));
    assert!(seen.contains(FINAL_TAIL), "{}", said(&out));
}

/// A session of the app on another machine (decision 0224): `attach <machine>/<name>` finds it, shows it and types in
/// it through the relay, and leaves it running. It runs in a terminal of the same node, so on a real pseudo-terminal.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn attach_reaches_a_terminal_through_the_relay() {
    use base64::Engine as _;
    const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    for args in [&["node", "join", &relay][..], &["login", &relay]] {
        let out = orrery(dir.path(), home.path(), args).await;
        assert!(out.status.success(), "{}", said(&out));
    }
    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the node runs");
    let (mut pipe, mut http) = (String::new(), String::new());
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    stdout.read_line(&mut pipe).unwrap();
    stdout.read_line(&mut http).unwrap();
    let _node = Node(child);
    until("the node reaches the relay", 30, || {
        shared.lock().unwrap().online
    })
    .await;

    let url = http.trim().replace("http://", "ws://") + "/ws";
    let hello = orrery_transport::frame::Hello::default();
    let client = orrery_transport::listener::ws::connect(&url, hello, None)
        .await
        .expect("the node's own WebSocket");
    let (_frames, requests) = client.into_split();
    let ask = async |request: Value| requests.raw(request).await.expect("answered");
    let open = async |name: &str, command: &str, args: &[&str]| {
        let opened = ask(json!({
            "t": "terminal.open", "id": "o", "name": name, "command": command, "args": args,
            "cwd": dir.path(), "cols": 80, "rows": 24,
        }))
        .await;
        opened["terminal"].as_str().expect("an id").to_owned()
    };
    let type_in = async |id: &str, keys: &str| {
        ask(json!({ "t": "terminal.input", "id": "i", "terminal": id, "data": B64.encode(keys) }))
            .await;
    };
    let until_shows = async |id: &str, text: &str| {
        let started = Instant::now();
        loop {
            let reply = ask(json!({ "t": "terminal.attach", "id": "a", "terminal": id, "v": 2 }));
            let bytes = B64
                .decode(reply.await["snapshot"].as_str().unwrap())
                .unwrap();
            let screen = String::from_utf8_lossy(&bytes).into_owned();
            if screen.contains(text) {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "never {text:?}: {screen:?}"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };

    // What is printed is not in what is typed.
    let (shop, nothing) = if cfg!(windows) {
        (open("shop", "cmd", &["/k"]).await, "^")
    } else {
        (open("shop", "sh", &[]).await, "\"\"")
    };
    type_in(&shop, &format!("echo fir{nothing}st\r")).await;
    until_shows(&shop, "first").await;

    let out = orrery(dir.path(), home.path(), &["attach", "--list", "box/"]).await;
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("orrery attach box/shop"),
        "{}",
        said(&out)
    );

    let here = open(
        "here",
        env!("CARGO_BIN_EXE_orrery"),
        &["attach", "box/shop"],
    )
    .await;
    until_shows(&here, "first").await;
    type_in(&here, &format!("echo sec{nothing}ond\r")).await;
    until_shows(&shop, "second").await;
    until_shows(&here, "second").await;
    type_in(&here, "\x11").await;
    until_shows(&here, "box/shop").await;
    let list = ask(json!({ "t": "terminal.list", "id": "l" })).await;
    let row = list["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["terminal"] == shop.as_str());
    assert!(row.is_some_and(|r| r["state"] != "exited"), "{list}");
}

/// The control plane's `restart` (`POST /machines/:id/restart`): the node
/// acknowledges it, stops, and comes back as a new process with the same
/// arguments, which dials the relay again (found running the stack: the node
/// answered "not something this node does yet").
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_node_restarts_when_the_cloud_asks() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the node runs");
    let first_pid = child.id();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut first)
        .unwrap();
    let started = Instant::now();
    while !shared.lock().unwrap().online || shared.lock().unwrap().heartbeats == 0 {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "it never heartbeat"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    shared
        .lock()
        .unwrap()
        .commands
        .push(json!({ "id": "r-1", "kind": "restart", "session_id": null, "args": {} }));
    let hinted = reqwest_post(
        &format!("{relay}/hint"),
        RELAY_TOKEN,
        &json!({ "machine_id": MACHINE, "what": "commands" }),
    )
    .await;
    assert!(hinted.starts_with("HTTP/1.1 2"), "{hinted}");
    let started = Instant::now();
    while shared.lock().unwrap().acks.is_empty() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the restart was never acknowledged"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (acked, body) = shared.lock().unwrap().acks[0].clone();
    assert_eq!(
        (acked.as_str(), body["ok"].clone()),
        ("r-1", json!(true)),
        "{body}"
    );
    // Whatever happens next, the node this test caused is stopped the way a
    // person would (it outlives the test binary otherwise).
    struct Down(std::path::PathBuf, std::path::PathBuf);
    impl Drop for Down {
        fn drop(&mut self) {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
            let _ = sandboxed(&mut cmd, &self.1)
                .arg("--workspace")
                .arg(&self.0)
                .args(["node", "down"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    let _down = Down(dir.path().to_path_buf(), home.path().to_path_buf());
    let beats = shared.lock().unwrap().heartbeats;

    // The first process ends by itself; another takes its place.
    let started = Instant::now();
    let status = loop {
        if let Ok(Some(status)) = child.try_wait() {
            break status;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the node never stopped to restart"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(status.success(), "{status:?}");
    let started = Instant::now();
    let next: Value = loop {
        let out = orrery(dir.path(), home.path(), &["node", "status", "--json"]).await;
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        if v["running"] == true && v["pid"] != json!(first_pid) {
            break v;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "no node came back: {v}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let started = Instant::now();
    while shared.lock().unwrap().heartbeats <= beats {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the new node never heartbeat: {next}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Per-session metrics and logs (platform plan 07): the node's heartbeat
/// carries each session's turns, tokens and times, and a queued `logs`
/// command is answered in its ack with the lines of that session's log after
/// `since` (node events: started, turns). An unknown session is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_reports_session_metrics_and_answers_logs_commands() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the node runs");
    struct Kill(Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            // The node this test started, by its handle.
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut first)
        .unwrap();
    let _node = Kill(child);
    let started = Instant::now();
    while !shared.lock().unwrap().online || shared.lock().unwrap().heartbeats == 0 {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "it never heartbeat"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let hint = |what: &'static str| {
        let relay = relay.clone();
        async move {
            let r = reqwest_post(
                &format!("{relay}/hint"),
                RELAY_TOKEN,
                &json!({ "machine_id": MACHINE, "what": what }),
            )
            .await;
            assert!(r.starts_with("HTTP/1.1 2"), "{r}");
        }
    };
    let ack_of = |id: &'static str| {
        let shared = Arc::clone(&shared);
        async move {
            let started = Instant::now();
            loop {
                if let Some((_, body)) = shared.lock().unwrap().acks.iter().find(|(a, _)| a == id) {
                    return body.clone();
                }
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "`{id}` was never acknowledged"
                );
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    };

    // A session with a first turn, from the cloud.
    let repo = tempfile::tempdir().unwrap();
    for a in [
        &["init", "-q", "-b", "main"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@e",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "first",
        ][..],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(repo.path())
                .args(a)
                .status()
                .unwrap()
                .success()
        );
    }
    let wanted = orrery_proto::SessionId::new().to_string();
    shared.lock().unwrap().commands.push(json!({
        "id": "c-1", "kind": "start_session", "session_id": wanted,
        "args": { "repo": repo.path().display().to_string() },
        "prompt": "what is in Cargo.toml?",
    }));
    hint("commands").await;
    assert_eq!(ack_of("c-1").await["ok"], true);

    // Its turn shows in the heartbeat: turns, tokens, times.
    let started = Instant::now();
    let report = loop {
        let beat = shared
            .lock()
            .unwrap()
            .last_heartbeat
            .clone()
            .unwrap_or_default();
        let found = beat["sessions"]
            .as_array()
            .and_then(|s| s.iter().find(|r| r["id"] == wanted.as_str()).cloned());
        if let Some(r) =
            found.filter(|r| r["metrics"]["turns"].as_u64() >= Some(1) && r["state"] == "done")
        {
            break r;
        }
        assert!(
            started.elapsed() < Duration::from_secs(45),
            "no metrics for the session: {beat}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert!(report["tokens"]["input"].is_u64(), "{report}");
    assert!(
        report["metrics"]["started_at"]
            .as_i64()
            .is_some_and(|t| t > 1_600_000_000),
        "{report}"
    );
    assert!(report["metrics"]["last_activity_at"].is_i64(), "{report}");
    assert!(
        report["metrics"]["cpu_pct"].is_null(),
        "a host session has no container figures: {report}"
    );

    // `logs`: the whole ring, then only what came after.
    shared.lock().unwrap().commands.push(
        json!({ "id": "l-1", "kind": "logs", "session_id": wanted, "args": { "since": null } }),
    );
    hint("commands").await;
    let body = ack_of("l-1").await;
    assert_eq!(body["ok"], true, "{body}");
    let lines = body["logs"]["lines"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let texts: Vec<&str> = lines.iter().filter_map(|l| l["text"].as_str()).collect();
    assert!(texts.contains(&"started on a repository"), "{texts:?}");
    assert!(texts.contains(&"turn 1 started"), "{texts:?}");
    assert!(
        texts.iter().any(|t| t.starts_with("turn 1 finished")),
        "{texts:?}"
    );
    assert!(
        lines
            .iter()
            .all(|l| l["seq"].is_u64() && l["at"].is_i64() && l["source"] == "node"),
        "{body}"
    );
    let last = lines.last().unwrap()["seq"].as_u64().unwrap();
    shared.lock().unwrap().commands.push(
        json!({ "id": "l-2", "kind": "logs", "session_id": wanted, "args": { "since": last } }),
    );
    hint("commands").await;
    let body = ack_of("l-2").await;
    assert_eq!(body["logs"]["lines"], json!([]), "nothing new: {body}");

    shared
        .lock()
        .unwrap()
        .commands
        .push(json!({ "id": "l-3", "kind": "logs", "session_id": "nobody", "args": {} }));
    hint("commands").await;
    let body = ack_of("l-3").await;
    assert_eq!(body["ok"], false, "{body}");
    assert!(body["error"].as_str().unwrap().contains("nobody"), "{body}");
}

/// "Install from a source" in the cloud (platform plan 03): a queued
/// `install_extension` runs the node's own `orrery install <source>` with no
/// terminal and no `--yes` (a capability request is denied by default and
/// the output says how to grant it), posts the output as it comes, and
/// acknowledges once with the inventory after it, which the next heartbeat
/// carries too. A source that is not one fails with the installer's words.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_node_installs_an_extension_the_cloud_queued() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the node runs");
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut first)
        .unwrap();
    let _node = Node(child);
    let started = Instant::now();
    while !shared.lock().unwrap().online || shared.lock().unwrap().heartbeats == 0 {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "it never heartbeat"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // A package on disk, asking for one capability.
    let src = tempfile::tempdir().unwrap();
    let pkg = src.path().join("buildgraph");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"native\"\n\n[extension]\nid = \"buildgraph\"\nversion = \"1.2.0\"\n\n[provides]\ntools = [\"build\"]\n\n[requires]\nread = [\"./**\"]\n",
    )
    .unwrap();
    std::fs::write(pkg.join("src/lib.rs"), "// an extension\n").unwrap();

    let queue = |id: &str, source: &str| {
        shared.lock().unwrap().commands.push(json!({
            "id": id, "kind": "install_extension", "session_id": null,
            "args": { "source": source },
        }));
    };
    let hint = || async {
        let r = reqwest_post(
            &format!("{relay}/hint"),
            RELAY_TOKEN,
            &json!({ "machine_id": MACHINE, "what": "commands" }),
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 2"), "{r}");
    };
    let ack_of = |id: &'static str| {
        let shared = Arc::clone(&shared);
        async move {
            let started = Instant::now();
            loop {
                if let Some((_, body)) = shared.lock().unwrap().acks.iter().find(|(a, _)| a == id) {
                    return body.clone();
                }
                assert!(
                    started.elapsed() < Duration::from_secs(60),
                    "`{id}` was never acknowledged"
                );
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    };

    queue("i-1", &pkg.display().to_string());
    hint().await;
    // A second wake while it runs does not run it twice.
    hint().await;
    let body = ack_of("i-1").await;
    assert_eq!(body["ok"], json!(true), "{body}");
    let landed = home
        .path()
        .join(".orrery/extensions/buildgraph/orrery.toml");
    assert!(landed.exists(), "the package is in the user layer");
    let inventory = body["extensions"].as_array().cloned().unwrap_or_default();
    assert!(
        inventory
            .iter()
            .any(|e| e["id"] == "buildgraph" && e["version"] == "1.2.0" && e["source"] == "user"),
        "{body}"
    );
    let lines: Vec<String> = shared
        .lock()
        .unwrap()
        .progress
        .iter()
        .filter(|(id, _)| id == "i-1")
        .map(|(_, l)| l.clone())
        .collect();
    let text = lines.join("\n");
    assert!(lines[0].starts_with("orrery install "), "{text}");
    assert!(text.contains("installed buildgraph 1.2.0"), "{text}");
    // Nothing granted without the person: denied by default, and how to grant it.
    assert!(
        text.contains("denied by default") && text.contains("--yes"),
        "{text}"
    );
    assert!(!text.contains('\u{1b}'), "no colour codes: {text}");

    // The next heartbeat carries it too.
    let beats = shared.lock().unwrap().heartbeats;
    let started = Instant::now();
    loop {
        let last = shared
            .lock()
            .unwrap()
            .last_heartbeat
            .clone()
            .unwrap_or_default();
        if shared.lock().unwrap().heartbeats > beats
            && last["extensions"]
                .as_array()
                .is_some_and(|a| a.iter().any(|e| e["id"] == "buildgraph"))
        {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(45),
            "no heartbeat carried the install: {last}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // A source that is not one: failed, with the installer's own words.
    let missing = src.path().join("no-such-package");
    queue("i-2", &missing.display().to_string());
    hint().await;
    let body = ack_of("i-2").await;
    assert_eq!(body["ok"], json!(false), "{body}");
    assert!(
        body["error"].as_str().is_some_and(|e| !e.trim().is_empty()),
        "{body}"
    );
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .acks
            .iter()
            .filter(|(a, _)| a == "i-1")
            .count(),
        1,
        "one install, acknowledged once"
    );
}

/// A provider the cloud delivers after the node started is the one the next
/// new session runs on, with no restart (decision 0052; found by platform
/// plan 10's e2e: the node kept the provider it started with, none). The node
/// starts with no `--provider`; `/node/config` then sends a fixture provider,
/// the relay hints, the node merges it, and a session the cloud starts
/// answers from that fixture.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_provider_delivered_after_start_is_used_by_the_next_new_session() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    let out = orrery(dir.path(), home.path(), &["login", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    // No `--provider`: the node starts with nothing to run turns on.
    let args = [
        "--workspace".to_owned(),
        dir.path().display().to_string(),
        "--state-dir".to_owned(),
        dir.path().join(".orrery").display().to_string(),
        "node".to_owned(),
        "run".to_owned(),
    ];
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the node runs");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    out.read_line(&mut first).unwrap();
    std::thread::spawn(move || {
        let mut sink = String::new();
        let _ = out.read_to_string(&mut sink);
    });
    let _node = Node(child);
    let started = Instant::now();
    while !shared.lock().unwrap().online || shared.lock().unwrap().heartbeats == 0 {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the node never came online"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // The cloud's configuration changes: a provider, delivered on a hint.
    let passes = stream("text-turn.jsonl")
        .display()
        .to_string()
        .replace('\\', "/");
    shared.lock().unwrap().config = Some(format!(
        "[provider]
kind = \"fixture\"
passes = [\"{passes}\"]
"
    ));
    let fetched = shared.lock().unwrap().config_fetches;
    let (hint_url, hint_body) = (
        format!("{relay}/hint"),
        json!({ "machine_id": MACHINE, "what": "config" }),
    );
    let hint = || reqwest_post(&hint_url, RELAY_TOKEN, &hint_body);
    let hinted = hint().await;
    assert!(hinted.starts_with("HTTP/1.1 2"), "{hinted}");
    let user = home.path().join(".orrery").join("config.toml");
    let started = Instant::now();
    while shared.lock().unwrap().config_fetches <= fetched
        || !std::fs::read_to_string(&user)
            .unwrap_or_default()
            .contains("fixture")
    {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the delivered provider never reached {} (fetches {}): {}",
            user.display(),
            shared.lock().unwrap().config_fetches,
            std::fs::read_to_string(&user).unwrap_or_default()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        if shared.lock().unwrap().config_fetches == fetched
            && started.elapsed() > Duration::from_secs(2)
        {
            // A hint sent before the node's link listened is not queued.
            let _ = hint().await;
        }
    }

    // `sessions.new`, as the cloud asks for it, then a turn on it.
    let wanted = orrery_proto::SessionId::new().to_string();
    shared.lock().unwrap().commands.push(json!({
        "id": "s-1", "kind": "start_session", "session_id": wanted,
        "args": { "repo": null, "agent": null, "branch": null, "model": null },
        "prompt": null,
    }));
    let hinted = reqwest_post(
        &format!("{relay}/hint"),
        RELAY_TOKEN,
        &json!({ "machine_id": MACHINE, "what": "commands" }),
    )
    .await;
    assert!(hinted.starts_with("HTTP/1.1 2"), "{hinted}");
    let started = Instant::now();
    while shared.lock().unwrap().acks.is_empty() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the start was never acknowledged"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (_, body) = shared.lock().unwrap().acks[0].clone();
    assert_eq!(body["ok"], true, "{body}");
    let out = orrery(
        dir.path(),
        home.path(),
        &[
            "attach",
            &format!("box/{wanted}"),
            "--ui",
            "json",
            "-p",
            "what is in here?",
        ],
    )
    .await;
    let seen = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}", said(&out));
    assert!(seen.contains("RUN_FINISHED"), "{}", said(&out));
    assert!(
        seen.contains(FINAL_TAIL),
        "the delivered fixture answered: {}",
        said(&out)
    );
}

/// Platform plan 10, found live: a key typed on the machine over a delivered
/// one (decision 0007 §4) is no longer silent. The heartbeat names it (key
/// names only), the node's log says it once with the way out, and taking it
/// out by hand fetches the cloud's value at once, not at the 5-minute
/// refresh; the heartbeat then says nothing is overridden.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_hand_key_over_a_delivered_one_is_reported_and_its_removal_is_taken_at_once() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    shared.lock().unwrap().config = Some(format!(
        "[providers]\ndefault = \"gemini\"\n\n[providers.gemini]\napiKey = \"{SECRET}\"\n"
    ));
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    // Typed here by hand, after the join wrote the cloud's.
    let user = home.path().join(".orrery").join("config.toml");
    let delivered = std::fs::read_to_string(&user).unwrap();
    assert!(delivered.contains("default = \"gemini\""), "{delivered}");
    let cloud_keys = home
        .path()
        .join(".orrery")
        .join("node")
        .join("cloud-keys.json");
    let record = std::fs::read_to_string(&cloud_keys).unwrap();
    // The cloud never wrote `providers.default` as far as the record goes:
    // it is the person's from here on.
    let record: Value = serde_json::from_str(&record).unwrap();
    let kept: Vec<Value> = record["keys"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|k| **k != json!(["providers", "default"]))
        .cloned()
        .collect();
    std::fs::write(&cloud_keys, json!({ "keys": kept }).to_string()).unwrap();
    std::fs::write(
        &user,
        delivered.replace("default = \"gemini\"", "default = \"ollama\""),
    )
    .unwrap();

    let args = [
        "--workspace".to_owned(),
        dir.path().display().to_string(),
        "--state-dir".to_owned(),
        dir.path().join(".orrery").display().to_string(),
        "--provider".to_owned(),
        format!("fixture:{}", stream("text-turn.jsonl").display()),
        "node".to_owned(),
        "run".to_owned(),
    ];
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(args)
        .env_remove("RUST_LOG")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the node runs");
    let log = Arc::new(Mutex::new(String::new()));
    let stderr = child.stderr.take().unwrap();
    {
        let log = Arc::clone(&log);
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                log.lock().unwrap().push_str(&line);
                log.lock().unwrap().push('\n');
            }
        });
    }
    let _node = Node(child);
    let overrides = |shared: &Shared| {
        shared
            .lock()
            .unwrap()
            .last_heartbeat
            .as_ref()
            .map(|b| b["overrides"].clone())
    };
    let started = Instant::now();
    while overrides(&shared) != Some(json!(["providers.default"])) {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the heartbeat never named the override: {:?}\n{}",
            shared.lock().unwrap().last_heartbeat,
            log.lock().unwrap()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let body = shared.lock().unwrap().last_heartbeat.clone().unwrap();
    // `overrides` stays names only; a plain value is shown in
    // `local_changes` (decision 0055), a secret never.
    assert!(
        !body["overrides"].to_string().contains("ollama") && !body.to_string().contains(SECRET),
        "key names only, never a secret: {body}"
    );
    assert_eq!(
        body["local_changes"],
        json!([{ "key": "providers.default", "kind": "changed", "shown": "ollama",
                 "secret": false, "origin": "hand" }])
    );
    let said_once = |log: &str| log.matches("overrides what Orrery Cloud delivers").count();
    let started = Instant::now();
    while said_once(&log.lock().unwrap()) == 0 {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the node never said it: {}",
            log.lock().unwrap()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let line = log.lock().unwrap().clone();
    assert!(
        line.contains("providers.default")
            && line.contains("orrery config unset providers.default"),
        "{line}"
    );
    assert!(!line.contains("ollama") && !line.contains(SECRET), "{line}");

    // A hint fetches again: the same override is not said twice.
    let fetched = shared.lock().unwrap().config_fetches;
    let hint_body = json!({ "machine_id": MACHINE, "what": "config" });
    let started = Instant::now();
    while shared.lock().unwrap().config_fetches == fetched {
        let _ = reqwest_post(&format!("{relay}/hint"), RELAY_TOKEN, &hint_body).await;
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the hint never fetched"
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        said_once(&log.lock().unwrap()),
        1,
        "{}",
        log.lock().unwrap()
    );

    // Taken out by hand: the cloud's value lands within seconds.
    let text = std::fs::read_to_string(&user).unwrap();
    std::fs::write(&user, text.replace("default = \"ollama\"\n", "")).unwrap();
    let started = Instant::now();
    while !std::fs::read_to_string(&user)
        .unwrap_or_default()
        .contains("default = \"gemini\"")
    {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the delivered key never came back: {}",
            std::fs::read_to_string(&user).unwrap_or_default()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let started = Instant::now();
    while overrides(&shared) != Some(json!([])) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the heartbeat still names an override: {:?}",
            shared.lock().unwrap().last_heartbeat
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Platform plan 11 on the node: a key set here before joining and a key a
/// setup flow writes after are local changes on the heartbeat (`hand` and
/// `flow`, a secret masked, never its value); "Sync to Cloud" posts the value
/// to `/node/config/upload`, "Use Cloud's" drops the machine's own; once
/// the cloud holds the same, nothing is pending.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_changes_are_reported_and_answered_sync_or_use_clouds() {
    const FLOW_KEY: &str = "sk-flow-0123456789";
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (
        workspace(),
        home_with("[ui]\ntheme = \"dark\"\n\n[permissions]\nshell = \"ask\"\n"),
    );
    let cloud_config =
        format!("[providers]\ndefault = \"gemini\"\n\n[providers.gemini]\napiKey = \"{SECRET}\"\n");
    shared.lock().unwrap().config = Some(cloud_config.clone());
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay, "--json"]).await;
    assert!(out.status.success(), "{}", said(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let done: Value = serde_json::from_str(stdout.lines().nth(1).unwrap()).unwrap();
    assert_eq!(
        done["local_changes"],
        json!([{ "key": "permissions.shell", "kind": "added", "shown": "ask", "secret": false, "origin": "hand" }]),
        "the setup found at join is offered; `ui.theme` is the machine's own: {stdout}"
    );
    let orrery_dir = home.path().join(".orrery");
    assert!(
        orrery_dir.join("config-writes.json").exists(),
        "a joined machine keeps the write journal"
    );
    let record: Value = serde_json::from_str(
        &std::fs::read_to_string(orrery_dir.join("node").join("cloud-keys.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(record["version"], 2);
    assert_eq!(record["delivered"].as_array().unwrap().len(), 2, "{record}");

    // A setup command after joining: the flow's write.
    let add = orrery(
        dir.path(),
        home.path(),
        &[
            "providers",
            "add",
            "fixture",
            "--api-key",
            FLOW_KEY,
            "--no-verify",
        ],
    )
    .await;
    assert!(add.status.success(), "{}", said(&add));

    let args = [
        "--workspace".to_owned(),
        dir.path().display().to_string(),
        "--state-dir".to_owned(),
        dir.path().join(".orrery").display().to_string(),
        "--provider".to_owned(),
        format!("fixture:{}", stream("text-turn.jsonl").display()),
        "node".to_owned(),
        "run".to_owned(),
    ];
    let child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the node runs");
    let _node = Node(child);
    let changes = |shared: &Shared| {
        shared
            .lock()
            .unwrap()
            .last_heartbeat
            .as_ref()
            .map(|b| b["local_changes"].clone())
    };
    let wait = async |what: &str, ok: &dyn Fn(&Value) -> bool| {
        let started = Instant::now();
        loop {
            if let Some(now) = changes(&shared)
                && ok(&now)
            {
                return now;
            }
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "{what}: {:?}",
                shared.lock().unwrap().last_heartbeat
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let now = wait("the flow's key never reported", &|c: &Value| {
        c.as_array()
            .is_some_and(|a| a.iter().any(|c| c["key"] == "providers.fixture.apiKey"))
    })
    .await;
    let key = now
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == "providers.fixture.apiKey")
        .unwrap();
    assert_eq!(
        (&key["kind"], &key["secret"], &key["origin"], &key["shown"]),
        (
            &json!("added"),
            &json!(true),
            &json!("flow"),
            &json!("••••6789")
        ),
        "{now}"
    );
    let theme = now
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == "permissions.shell")
        .expect("the hand key too");
    assert_eq!(theme["origin"], "hand");
    let body = shared.lock().unwrap().last_heartbeat.clone().unwrap();
    assert!(
        !body.to_string().contains(FLOW_KEY),
        "never the secret: {body}"
    );
    assert!(
        body["overrides"].is_array(),
        "older clouds still read the names"
    );

    assert!(
        !now.to_string().contains("ui.theme"),
        "only what Cloud keeps is offered: {now}"
    );
    // The person answers: sync the flow's key, take Cloud's for the rule.
    {
        let mut c = shared.lock().unwrap();
        c.answers = Some(json!({
            "upload": ["providers.fixture.apiKey"],
            "use_cloud": ["permissions.shell"],
        }));
        c.sealed = vec!["providers.gemini.apiKey".to_owned()];
    }
    let hint_body = json!({ "machine_id": MACHINE, "what": "config" });
    let started = Instant::now();
    while shared.lock().unwrap().uploads.is_empty() {
        let _ = reqwest_post(&format!("{relay}/hint"), RELAY_TOKEN, &hint_body).await;
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "never uploaded"
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let upload = shared.lock().unwrap().uploads[0].clone();
    assert_eq!(
        upload,
        json!({ "keys": { "providers.fixture.apiKey": FLOW_KEY } }),
        "the value, on the person's answer, over the control plane"
    );
    let user = orrery_dir.join("config.toml");
    let text = std::fs::read_to_string(&user).unwrap();
    assert!(
        !text.contains("shell"),
        "Use Cloud's drops the machine's own: {text}"
    );
    assert!(
        text.contains("theme"),
        "a key Cloud does not keep is left alone: {text}"
    );
    assert!(text.contains(FLOW_KEY), "synced, so kept: {text}");

    // Cloud now holds it and delivers it back: neither is pending.
    shared.lock().unwrap().config = Some(format!(
        "{cloud_config}\n[providers.fixture]\napiKey = \"{FLOW_KEY}\"\n"
    ));
    let answered = |c: &Value| {
        c.as_array().is_some_and(|a| {
            !a.iter()
                .any(|c| c["key"] == "providers.fixture.apiKey" || c["key"] == "permissions.shell")
        })
    };
    let started = Instant::now();
    while !changes(&shared).is_some_and(|c| answered(&c)) {
        let _ = reqwest_post(&format!("{relay}/hint"), RELAY_TOKEN, &hint_body).await;
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "still pending: {:?}",
            changes(&shared)
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// Sessions kept in Cloud, end to end (platform decision 0013, plan 12 step
/// 2): a joined node replicates a session's turns, the node dies, and the
/// whole transcript is still read — with the client token from the control
/// plane's API, and by `orrery attach <machine>/<session> --json`, which says
/// the node is offline and draws it read-only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dead_nodes_session_is_read_from_cloud_by_attach() {
    let (cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));
    let out = orrery(dir.path(), home.path(), &["login", &relay]).await;
    assert!(out.status.success(), "{}", said(&out));

    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the node runs");
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut first)
        .unwrap();
    let mut err = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        let mut sink = String::new();
        let _ = err.read_to_string(&mut sink);
    });
    let node = Node(child);
    let started = Instant::now();
    while !shared.lock().unwrap().online {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the node never reached the relay"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // A session started from the web, with its first message.
    let repo = tempfile::tempdir().unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@e",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "first",
        ][..],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(repo.path())
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let id = orrery_proto::SessionId::new().to_string();
    shared.lock().unwrap().commands.push(json!({
        "id": "c-1", "kind": "start_session", "session_id": id,
        "args": { "repo": repo.path().display().to_string(), "agent": "default" },
        "prompt": "what is in Cargo.toml?",
    }));
    let _ = reqwest_post(
        &format!("{relay}/hint"),
        RELAY_TOKEN,
        &json!({ "machine_id": MACHINE, "what": "commands" }),
    )
    .await;

    // Replicated: the person's message and the answer's last words, in Cloud.
    let started = Instant::now();
    loop {
        let log = serde_json::to_string(&shared.lock().unwrap().kept.get(&id).cloned()).unwrap();
        if log.contains("what is in Cargo.toml?") && log.contains(FINAL_TAIL) {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the session never reached Cloud: {log}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // The heartbeat says how much is still only on the node.
    let started = Instant::now();
    loop {
        let beat = shared
            .lock()
            .unwrap()
            .last_heartbeat
            .clone()
            .unwrap_or_default();
        let row = beat["sessions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["id"] == id.as_str())
            .cloned();
        if row.as_ref().is_some_and(|r| r["unsynced"].is_u64()) {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "no `unsynced` in the heartbeat: {beat}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // The node dies.
    drop(node);
    let started = Instant::now();
    while shared.lock().unwrap().online {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the relay never said it went offline"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // The whole transcript, with the client token, page by page.
    let http = reqwest::Client::new();
    let (mut after, mut texts) = (0, String::new());
    loop {
        let page: Value = http
            .get(format!("{cloud}/api/v1/sessions/{id}/log?after=1,{after}"))
            .bearer_auth(CLIENT_TOKEN)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        for e in page["entries"].as_array().unwrap() {
            texts.push_str(&e["body"].to_string());
            after = e["seq"].as_i64().unwrap();
        }
        if page["next"].is_null() {
            break;
        }
    }
    assert!(
        texts.contains("what is in Cargo.toml?") && texts.contains(FINAL_TAIL),
        "{texts}"
    );

    // `attach` reads it from Cloud: the frames, the first saying what Cloud said.
    let out = orrery(
        dir.path(),
        home.path(),
        &["attach", &format!("box/{id}"), "--json"],
    )
    .await;
    let seen = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        seen.contains("orrery.kept") && seen.contains("\"read_only\":true"),
        "{}",
        said(&out)
    );
    assert!(seen.contains("what is in Cargo.toml?"), "{}", said(&out));
    assert!(seen.contains(FINAL_TAIL), "{}", said(&out));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("Node offline since 2026-10-18 00:00 UTC"),
        "{}",
        said(&out)
    );
    // A session Cloud does not keep says so, and how to carry on.
    let out = orrery(dir.path(), home.path(), &["attach", "box/nope", "--json"]).await;
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("keeps no copy of `nope`"),
        "{}",
        said(&out)
    );
}

/// Decision 0060 §5 on a node: Cloud's `install_extension` lands while a host
/// session runs, and that session's next turn calls the new tool — no node
/// restart, no new session. Needs `node` (the extension is a node one).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cloud_install_reaches_the_running_session_after_its_reload() {
    if !Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("skipped: no `node` on PATH");
        return;
    }
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    for verb in ["node", "login"] {
        let args: &[&str] = if verb == "node" {
            &["node", "join", &relay]
        } else {
            &["login", &relay]
        };
        let out = orrery(dir.path(), home.path(), args).await;
        assert!(out.status.success(), "{}", said(&out));
    }
    // The model calls `greet.hi`, then answers.
    let call = "0192f3a0-0000-7000-8000-0000000000d1";
    std::fs::write(
        dir.path().join("call.jsonl"),
        format!(
            "{{\"t\":\"started\",\"id\":\"m1\"}}\n{{\"t\":\"tool-use-start\",\"call\":\"{call}\",\"name\":\"greet.hi\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"{call}\",\"json_fragment\":\"{{}}\"}}\n{{\"t\":\"tool-use-end\",\"call\":\"{call}\"}}\n\
             {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
        ),
    )
    .unwrap();
    let mut args = base(dir.path(), &[]);
    args.extend([
        "--provider".to_owned(),
        format!("fixture:{}", dir.path().join("call.jsonl").display()),
        "--provider".to_owned(),
        format!("fixture:{}", stream("text-turn.jsonl").display()),
        "node".to_owned(),
        "run".to_owned(),
    ]);
    let mut child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the node runs");
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut first)
        .unwrap();
    let _node = Node(child);
    let started = Instant::now();
    while !shared.lock().unwrap().online || shared.lock().unwrap().heartbeats == 0 {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "it never heartbeat"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // A node extension with one tool, needing no capability.
    let src = tempfile::tempdir().unwrap();
    let pkg = src.path().join("greet");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n[extension]\nid = \"greet\"\nversion = \"0.1.0\"\n\n[provides]\ntools = [\"hi\"]\n",
    )
    .unwrap();
    std::fs::write(
        pkg.join("index.mjs"),
        "import { defineExtension } from \"@getorrery/ext\";\nexport default defineExtension({ tools: { hi: { description: \"Say hi.\", input: { type: \"object\", properties: {} }, async run(_i, ctx) { return ctx.ui.text(\"hi from greet\"); } } } });\n",
    )
    .unwrap();
    shared.lock().unwrap().commands.push(json!({
        "id": "i-1", "kind": "install_extension", "session_id": null,
        "args": { "source": pkg.display().to_string() },
    }));
    let hinted = reqwest_post(
        &format!("{relay}/hint"),
        RELAY_TOKEN,
        &json!({ "machine_id": MACHINE, "what": "commands" }),
    )
    .await;
    assert!(hinted.starts_with("HTTP/1.1 2"), "{hinted}");
    let started = Instant::now();
    let body = loop {
        if let Some((_, body)) = shared.lock().unwrap().acks.iter().find(|(a, _)| a == "i-1") {
            break body.clone();
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "never acknowledged"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(body["ok"], json!(true), "{body}");

    // The node's first session, started before the install, attaches it when
    // the chat sends the reload (decision 0108): its next turn has the tool.
    let out = orrery(
        dir.path(),
        home.path(),
        &["attach", "box/", "--ui", "json", "-p", "/extensions reload"],
    )
    .await;
    assert!(out.status.success(), "{}", said(&out));
    let out = orrery(
        dir.path(),
        home.path(),
        &["attach", "box/", "--ui", "json", "-p", "greet me"],
    )
    .await;
    let seen = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        seen.contains("hi from greet"),
        "the running session called it: {seen}"
    );
    assert!(!seen.contains("no-such-tool"), "{seen}");
}

// ------------------------------------------------- plan 14: join once, config pushed

/// Wait up to `secs` for `done`, else fail naming `what`.
async fn until(what: &str, secs: u64, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(secs),
            "{what} within {secs}s"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Platform plan 14 §1: a join happens once. Again for the same Cloud, or
/// bare, it says as whom and exits 0 (`--json`: `already`) without pairing;
/// `--force` pairs again with a new key. The pairing carries the host
/// fingerprint, two hex hashes and never the raw id.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_second_join_is_already_joined_and_force_pairs_again() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay, "--json"]).await;
    assert!(out.status.success(), "{}", said(&out));
    let first_key = shared.lock().unwrap().public_key.clone().unwrap();
    let started = shared.lock().unwrap().started[0].clone();
    for part in ["host", "home"] {
        let hex = started["fingerprint"][part].as_str().unwrap_or_default();
        assert_eq!(hex.len(), 64, "{started}");
        assert!(hex.chars().all(|c| c.is_ascii_hexdigit()), "{started}");
    }

    for args in [
        vec!["node", "join", relay.as_str(), "--json"],
        vec!["node", "join", "--json"],
    ] {
        let again = orrery(dir.path(), home.path(), &args).await;
        assert!(again.status.success(), "{}", said(&again));
        let answer: Value =
            serde_json::from_slice(&again.stdout).unwrap_or_else(|_| panic!("{}", said(&again)));
        assert_eq!(
            answer,
            json!({ "already": true, "machine_id": MACHINE, "machine_name": MACHINE })
        );
        assert!(
            String::from_utf8_lossy(&again.stderr).contains("already joined as"),
            "{}",
            said(&again)
        );
    }
    assert_eq!(shared.lock().unwrap().started.len(), 1, "no second pairing");

    let forced = orrery(
        dir.path(),
        home.path(),
        &["node", "join", &relay, "--force", "--json"],
    )
    .await;
    assert!(forced.status.success(), "{}", said(&forced));
    let c = shared.lock().unwrap();
    assert_eq!(c.started.len(), 2, "--force pairs again");
    assert_ne!(
        c.public_key.as_deref(),
        Some(first_key.as_str()),
        "with a new key"
    );
    drop(c);
    assert!(!home.path().join(".orrery/node/node-key.new").exists());
}

/// Decision 0025 §3: Cloud says this key runs on another computer. The join
/// says so with the way out, exits non-zero, and does not poll or retry.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_key_in_use_join_says_so_once_and_exits_non_zero() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    shared.lock().unwrap().key_in_use = true;
    let (dir, home) = (workspace(), home_with(""));
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay]).await;
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    let all = said(&out);
    assert!(
        all.contains("in use on another computer") && all.contains("orrery node join --force"),
        "{all}"
    );
    assert_eq!(shared.lock().unwrap().polls, 0, "no retry");
    assert!(!home.path().join(".orrery/node/cloud.json").exists());
}

/// Decision 0023 §1: the desktop app's one-time token, `ORRERY_JOIN_KIND=machine`,
/// joins through `/machines/join` with the fingerprint; the answer's
/// resolution is said, the name kept, and the file (it holds the token)
/// removed. Joining again is already joined, by that name.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_ade_token_joins_as_a_machine_and_its_file_is_removed() {
    let (cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (workspace(), home_with(""));
    let env = dir.path().join("join.env");
    std::fs::write(
        &env,
        format!(
            "ORRERY_CLOUD_URL={cloud}\nORRERY_RELAY_URL={relay}\nORRERY_JOIN_TOKEN=ade-once\nORRERY_JOIN_KIND=machine\n"
        ),
    )
    .unwrap();
    let file = env.to_str().unwrap();
    let out = orrery(
        dir.path(),
        home.path(),
        &["node", "join", "--env-file", file, "--json"],
    )
    .await;
    assert!(out.status.success(), "{}", said(&out));
    let done: Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", said(&out)));
    assert_eq!(
        (&done["resolution"], &done["machine_name"]),
        (&json!("took_over"), &json!("box (dev)"))
    );
    assert!(said(&out).contains("took over box (dev)"), "{}", said(&out));
    assert!(!env.exists(), "the token's file is removed");
    let sent = shared.lock().unwrap().machine_joins[0].clone();
    assert_eq!(sent["fingerprint"]["host"].as_str().map(str::len), Some(64));
    assert!(sent["public_key"].as_str().is_some_and(|k| !k.is_empty()));

    let again = orrery(dir.path(), home.path(), &["node", "join", "--json"]).await;
    let answer: Value =
        serde_json::from_slice(&again.stdout).unwrap_or_else(|_| panic!("{}", said(&again)));
    assert_eq!(answer["already"], true);
    assert_eq!(answer["machine_name"], "box (dev)");
}

/// Decision 0022: joining sends this machine's keys (origin `join`); with
/// Cloud unreachable they are queued on disk and sent when the node runs and
/// reaches it; a hand edit goes within the 2 s look, a removal as `null`;
/// the heartbeat carries the fingerprint, and no `local_changes` once Cloud
/// takes pushes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn config_is_pushed_at_join_queued_offline_and_a_hand_edit_goes_at_once() {
    let (_cloud, relay, shared) = cloud_and_relay().await;
    let (dir, home) = (
        workspace(),
        home_with("[ui]\ntheme = \"dark\"\n\n[permissions]\nshell = \"ask\"\n"),
    );
    {
        let mut c = shared.lock().unwrap();
        c.push_supported = true;
        c.push_down = true;
        c.config = Some("[providers]\ndefault = \"gemini\"\n".to_owned());
    }
    let out = orrery(dir.path(), home.path(), &["node", "join", &relay, "--json"]).await;
    assert!(out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("not sent yet"), "{}", said(&out));
    let queue = home.path().join(".orrery/node/config-push.json");
    let queued: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(&queue).unwrap()).unwrap();
    assert_eq!(
        queued.len(),
        1,
        "`ui.theme` is the machine's own: {queued:?}"
    );
    assert_eq!(
        (&queued[0]["key"], &queued[0]["value"], &queued[0]["origin"]),
        (&json!("permissions.shell"), &json!("ask"), &json!("join"))
    );

    // Cloud is back: the node sends the queue.
    shared.lock().unwrap().push_down = false;
    let args = [
        "--workspace".to_owned(),
        dir.path().display().to_string(),
        "--state-dir".to_owned(),
        dir.path().join(".orrery").display().to_string(),
        "node".to_owned(),
        "run".to_owned(),
    ];
    let child = sandboxed(&mut Command::new(env!("CARGO_BIN_EXE_orrery")), home.path())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the node runs");
    let _node = Node(child);
    until("the queued change was sent", 30, || {
        !shared.lock().unwrap().pushes.is_empty()
    })
    .await;
    let first = shared.lock().unwrap().pushes[0]["changes"].clone();
    assert_eq!(first.as_array().map(Vec::len), Some(1), "{first}");
    assert_eq!(
        (&first[0]["key"], &first[0]["value"], &first[0]["origin"]),
        (&json!("permissions.shell"), &json!("ask"), &json!("join"))
    );
    assert!(first[0]["seen_at"].as_i64().is_some(), "{first}");
    until("the queue emptied", 10, || {
        std::fs::read_to_string(&queue)
            .ok()
            .and_then(|t| serde_json::from_str::<Vec<Value>>(&t).ok())
            .is_some_and(|q| q.is_empty())
    })
    .await;

    // By hand: one key changed, a delivered one removed.
    let user = home.path().join(".orrery/config.toml");
    let text = std::fs::read_to_string(&user).unwrap();
    assert!(text.contains("default = \"gemini\""), "{text}");
    std::fs::write(
        &user,
        text.replace("shell = \"ask\"", "shell = \"deny\"")
            .replace("default = \"gemini\"\n", ""),
    )
    .unwrap();
    until("the hand edit was sent", 15, || {
        shared.lock().unwrap().pushes.len() >= 2
    })
    .await;
    let second = shared.lock().unwrap().pushes[1]["changes"].clone();
    let by_key = |k: &str| {
        second
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["key"] == k)
            .cloned()
            .unwrap_or_else(|| panic!("{k} in {second}"))
    };
    let shell = by_key("permissions.shell");
    assert_eq!(
        (&shell["value"], &shell["origin"]),
        (&json!("deny"), &json!("hand"))
    );
    assert_eq!(
        by_key("providers.default")["value"],
        Value::Null,
        "removed is null"
    );

    until("a heartbeat without local_changes", 15, || {
        shared
            .lock()
            .unwrap()
            .last_heartbeat
            .as_ref()
            .is_some_and(|b| b["local_changes"] == json!([]))
    })
    .await;
    let beat = shared.lock().unwrap().last_heartbeat.clone().unwrap();
    assert_eq!(
        beat["fingerprint"]["home"].as_str().map(str::len),
        Some(64),
        "{beat}"
    );
}
