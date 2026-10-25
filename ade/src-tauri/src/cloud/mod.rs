//! Orrery Cloud from the ADE (platform plan 05, harness decision 0045).
//!
//! The ADE signs in the way `orrery login <relay>` does: the relay names its
//! control plane at `GET /info`, a device code is started with
//! `POST /pair/start {kind: "client"}`, the person approves it in the web
//! app, and `POST /pair/poll` hands over a client token. The token is kept in
//! **one owner-only file under the app data dir** (`<app data>/cloud/sign-in.json`,
//! `0600` on unix; on Windows the file lives in the user's profile, whose ACL
//! admits only that user and the system, as the harness's own
//! `~/.orrery/cloud.json` does). It is never logged and never kept in memory
//! only.
//!
//! Calls to the control plane run here, not in the webview: they carry the
//! bearer token and the control plane sends no CORS headers for the ADE's
//! origin. The relay's WebSocket is the exception (a WebSocket has no CORS):
//! [`cloud_relay_ticket`] hands the webview the `wss://…/client/<machine>/<session>`
//! address and a relay ticket for that one connection's `Hello` (single use,
//! 60 s, that machine only; never the client token), which the relay strips
//! before anything reaches the machine.
//!
//! Errors are `"<code>: <what to do>"`, the code one of `not_signed_in`,
//! `unauthorized`, `unreachable`, `refused`, so the webview can say what to do.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::Manager;

/// What the store keeps (the same fields as the CLI's `~/.orrery/cloud.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignIn {
    pub cloud_url: String,
    pub relay_url: String,
    pub token: String,
    #[serde(default)]
    pub account_id: Option<String>,
}

/// What the webview sees of the sign-in: never the token.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatus {
    pub signed_in: bool,
    pub relay_url: Option<String>,
    pub cloud_url: Option<String>,
    pub account_id: Option<String>,
    /// The ADE's node home is joined to this same Cloud (`~/.orrery/node/cloud.json`).
    pub joined: bool,
    /// A dev build (`ORRERY_HARNESS_HOME`, or the `.dev` identifier): "Use this computer" is yes
    /// without asking (platform decision 0023 §1).
    pub dev_build: bool,
}

impl From<Option<SignIn>> for CloudStatus {
    fn from(s: Option<SignIn>) -> Self {
        match s {
            Some(s) => Self {
                signed_in: true,
                relay_url: Some(s.relay_url),
                cloud_url: Some(s.cloud_url),
                account_id: s.account_id,
                ..Self::default()
            },
            None => Self::default(),
        }
    }
}

/// A started device-code pairing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginStart {
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: Option<String>,
    pub expires_in: u64,
    pub interval: u64,
    pub device_code: String,
    pub cloud_url: String,
}

/// One poll's outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginPoll {
    /// `pending`, `slow_down`, `denied`, `expired` or `signed_in`.
    pub state: String,
    pub message: Option<String>,
}

/// Where the webview opens the relay's socket for one session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayTicket {
    pub url: String,
    pub token: String,
}

// ------------------------------------------------------------------ store

/// `<dir>/cloud/sign-in.json`.
pub fn store_file(app_data: &Path) -> PathBuf {
    app_data.join("cloud").join("sign-in.json")
}

/// The sign-in, if there is one and it parses.
pub fn load(app_data: &Path) -> Option<SignIn> {
    let text = std::fs::read_to_string(store_file(app_data)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Write the sign-in, owner-only, atomically (a temp file renamed over it).
pub fn save(app_data: &Path, s: &SignIn) -> Result<(), String> {
    let path = store_file(app_data);
    let dir = path.parent().ok_or("no directory for the sign-in")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
    }
    std::fs::rename(&tmp, &path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Forget the sign-in. Nothing to forget is fine.
pub fn clear(app_data: &Path) -> Result<(), String> {
    match std::fs::remove_file(store_file(app_data)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn app_data(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("no app data directory: {e}"))
}

// ------------------------------------------------------------------ urls

/// A relay address in `http(s)://` form, no trailing slash (for `/info`).
pub fn relay_http(relay: &str) -> Result<String, String> {
    let url = relay.trim().trim_end_matches('/');
    let out = if let Some(rest) = url.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = url.strip_prefix("ws://") {
        format!("http://{rest}")
    } else if url.starts_with("https://") || url.starts_with("http://") {
        url.to_owned()
    } else if url.is_empty() {
        return Err("refused: enter the relay's address, e.g. https://relay.example".into());
    } else {
        format!("https://{url}")
    };
    Ok(out)
}

/// A relay address in `ws(s)://` form.
pub fn relay_ws(relay: &str) -> Result<String, String> {
    let http = relay_http(relay)?;
    Ok(if let Some(rest) = http.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = http.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        http
    })
}

/// One path segment, percent-encoded.
fn segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `wss://relay/client/<machine>[/<session>]`.
pub fn client_url(relay: &str, machine: &str, session: Option<&str>) -> Result<String, String> {
    if machine.trim().is_empty() {
        return Err("refused: name a machine (`orrery machines` lists them)".into());
    }
    let base = relay_ws(relay)?;
    let mut url = format!("{base}/client/{}", segment(machine.trim()));
    if let Some(s) = session.map(str::trim).filter(|s| !s.is_empty()) {
        url.push('/');
        url.push_str(&segment(s));
    }
    Ok(url)
}

/// `https://cloud` → `https://cloud/api/v1`.
pub fn api_base(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    if url.ends_with("/api/v1") {
        url.to_owned()
    } else {
        format!("{url}/api/v1")
    }
}

// ------------------------------------------------------------------ http

fn client() -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .user_agent(concat!("orrery-ade/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("unreachable: http client: {e}"))
}

/// The control plane's `{error, message}`.
#[derive(Debug, Default, Deserialize)]
struct ApiError {
    #[serde(default)]
    error: String,
    #[serde(default)]
    message: String,
}

/// A failed call, as the webview gets it.
pub fn failure(status: u16, body: &str) -> String {
    let e: ApiError = serde_json::from_str(body).unwrap_or_default();
    if status == 401 && e.error == "token_expired" {
        return "unauthorized: token expired: this ADE's Orrery Cloud sign-in went unused for 30 days; sign in again from Settings → Cloud".into();
    }
    if status == 401 {
        return "unauthorized: Orrery Cloud refused this ADE's sign-in (revoked or expired); sign in again from Settings → Cloud".into();
    }
    let what = if e.message.is_empty() { body.trim().to_owned() } else { e.message };
    let code = if e.error.is_empty() { format!("HTTP {status}") } else { e.error };
    format!("refused: {code}: {what}")
}

fn no_answer(url: &str, e: &reqwest::Error) -> String {
    format!("unreachable: {url} did not answer ({e}); check the address and your connection")
}

async fn post(url: &str, body: &serde_json::Value) -> Result<(u16, String), String> {
    let resp = client()?
        .post(url)
        .json(body)
        .send()
        .await
        .map_err(|e| no_answer(url, &e))?;
    let status = resp.status().as_u16();
    Ok((status, resp.text().await.unwrap_or_default()))
}

async fn post_bearer(url: &str, token: &str, body: &serde_json::Value) -> Result<(u16, String), String> {
    let resp = client()?
        .post(url)
        .bearer_auth(token)
        .json(body)
        .send()
        .await
        .map_err(|e| no_answer(url, &e))?;
    let status = resp.status().as_u16();
    Ok((status, resp.text().await.unwrap_or_default()))
}

async fn get_json(url: &str, token: &str) -> Result<serde_json::Value, String> {
    let resp = client()?
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| no_answer(url, &e))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(failure(status, &text));
    }
    serde_json::from_str(&text).map_err(|e| format!("refused: {url} answered something that is not JSON ({e})"))
}

/// The cloud a relay names (`GET /info`).
async fn cloud_of(relay: &str) -> Result<String, String> {
    let url = format!("{}/info", relay_http(relay)?);
    let resp = client()?
        .get(&url)
        .send()
        .await
        .map_err(|e| no_answer(&url, &e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "refused: the relay did not say where its cloud is (HTTP {}); name the cloud yourself",
            resp.status().as_u16()
        ));
    }
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("refused: {url}: {e}"))?;
    v["cloud_url"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "refused: the relay's /info names no cloud_url; name the cloud yourself".into())
}

fn host_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|h| !h.trim().is_empty()))
        .unwrap_or_else(|| "this machine".to_owned())
}

/// A `/pair/poll` answer → what the webview shows (RFC 8628 codes).
pub fn poll_state(status: u16, body: &str) -> Result<SignInToken, LoginPoll> {
    if (200..300).contains(&status) {
        let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
        return match v["access_token"].as_str() {
            Some(t) if !t.is_empty() => Ok(SignInToken {
                token: t.to_owned(),
                account_id: v["account_id"].as_str().map(str::to_owned),
            }),
            _ => Err(LoginPoll {
                state: "expired".into(),
                message: Some("the cloud approved the code but sent no token; sign in again".into()),
            }),
        };
    }
    let e: ApiError = serde_json::from_str(body).unwrap_or_default();
    let (state, message) = match e.error.as_str() {
        "authorization_pending" => ("pending", None),
        "slow_down" => ("slow_down", None),
        "access_denied" => ("denied", Some("the sign-in was denied in the web app; start again")),
        "expired_token" | "invalid_grant" => ("expired", Some("the code expired before it was approved; start again for a new one")),
        // Anything else is a hiccup: keep polling.
        _ => ("pending", None),
    };
    Err(LoginPoll {
        state: state.into(),
        message: message.map(str::to_owned),
    })
}

/// A token `/pair/poll` handed over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignInToken {
    pub token: String,
    pub account_id: Option<String>,
}

// ------------------------------------------------------------------ commands

/// Whether the ADE is signed in to Orrery Cloud (never the token), and whether its node is joined.
#[tauri::command]
pub fn cloud_status(app: tauri::AppHandle) -> Result<CloudStatus, String> {
    let mut status: CloudStatus = load(&app_data(&app)?).into();
    status.joined = joined_to(status.cloud_url.as_deref(), crate::harness::node_joined_cloud().as_deref());
    status.dev_build = dev_build(&app);
    Ok(status)
}

/// A dev build: the isolated `ORRERY_HARNESS_HOME`, or the `.dev` identifier.
fn dev_build(app: &tauri::AppHandle) -> bool {
    std::env::var_os("ORRERY_HARNESS_HOME").is_some_and(|v| !v.is_empty()) || app.config().identifier.ends_with(".dev")
}

/// The node's enrolment names the cloud the ADE is signed in to.
pub fn joined_to(signed_in: Option<&str>, node: Option<&str>) -> bool {
    matches!((signed_in, node), (Some(a), Some(b)) if api_base(a) == api_base(b))
}

/// Start a device-code sign-in against the cloud `relay` names (or `cloud`).
#[tauri::command]
pub async fn cloud_login_start(relay: String, cloud: Option<String>) -> Result<LoginStart, String> {
    relay_http(&relay)?;
    let cloud_url = match cloud.filter(|c| !c.trim().is_empty()) {
        Some(c) => c.trim().trim_end_matches('/').to_owned(),
        None => cloud_of(&relay).await?,
    };
    let url = format!("{}/pair/start", api_base(&cloud_url));
    let (status, text) = post(
        &url,
        &serde_json::json!({
            "kind": "client",
            "name": format!("Orrery ADE on {}", host_name()),
            "os": std::env::consts::OS,
        }),
    )
    .await?;
    if !(200..300).contains(&status) {
        return Err(failure(status, &text));
    }
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("refused: {url}: {e}"))?;
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
    Ok(LoginStart {
        user_code: s("user_code"),
        verification_uri: s("verification_uri"),
        verification_uri_complete: v["verification_uri_complete"].as_str().map(str::to_owned),
        expires_in: v["expires_in"].as_u64().unwrap_or(600),
        interval: v["interval"].as_u64().unwrap_or(5).max(1),
        device_code: s("device_code"),
        cloud_url,
    })
}

/// Poll a sign-in once; on approval the token is stored and `signed_in` comes back.
#[tauri::command]
pub async fn cloud_login_poll(
    app: tauri::AppHandle,
    relay: String,
    cloud_url: String,
    device_code: String,
) -> Result<LoginPoll, String> {
    let url = format!("{}/pair/poll", api_base(&cloud_url));
    let (status, text) = post(&url, &serde_json::json!({ "device_code": device_code })).await?;
    match poll_state(status, &text) {
        Ok(t) => {
            save(
                &app_data(&app)?,
                &SignIn {
                    cloud_url: cloud_url.trim().trim_end_matches('/').to_owned(),
                    relay_url: relay_http(&relay)?,
                    token: t.token,
                    account_id: t.account_id,
                },
            )?;
            Ok(LoginPoll {
                state: "signed_in".into(),
                message: None,
            })
        }
        Err(p) => Ok(p),
    }
}

/// Forget the sign-in (the token can be revoked in the web app too).
#[tauri::command]
pub fn cloud_logout(app: tauri::AppHandle) -> Result<(), String> {
    clear(&app_data(&app)?)
}

fn signed_in(app: &tauri::AppHandle) -> Result<SignIn, String> {
    load(&app_data(app)?).ok_or_else(|| {
        "not_signed_in: sign in to Orrery Cloud from Settings → Cloud (or `orrery login <relay>` for the CLI)".into()
    })
}

/// `GET /machines`: the machines on the account, the control plane's body as is.
#[tauri::command]
pub async fn cloud_machines(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let s = signed_in(&app)?;
    get_json(&format!("{}/machines", api_base(&s.cloud_url)), &s.token).await
}

/// `GET /me`: the signed-in account (`account.name`, `github_login`, `email`), the body as is.
/// The chat names the person by it.
#[tauri::command]
pub async fn cloud_me(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let s = signed_in(&app)?;
    get_json(&format!("{}/me", api_base(&s.cloud_url)), &s.token).await
}

/// The person logged in to this computer (`USERNAME`, else `USER`): the chat's name for
/// them when no Cloud account is signed in.
#[tauri::command]
pub fn os_user_name() -> Option<String> {
    user_name_of(|k| std::env::var(k).ok())
}

pub fn user_name_of(var: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["USERNAME", "USER"]
        .iter()
        .find_map(|k| var(k).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()))
}

/// `GET /sessions`: session summaries across the machines.
#[tauri::command]
pub async fn cloud_sessions(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let s = signed_in(&app)?;
    get_json(&format!("{}/sessions", api_base(&s.cloud_url)), &s.token).await
}

/// One page of a session Orrery Cloud keeps, decrypted (`GET /sessions/:id/log`,
/// platform decision 0013): an offline machine's session is read from here.
/// `after` is the client cursor's `<epoch>,<seq>`.
#[tauri::command]
pub async fn cloud_session_log(
    app: tauri::AppHandle,
    session: String,
    after: Option<String>,
) -> Result<serde_json::Value, String> {
    let id_like = |v: &str, extra: char| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == extra);
    if !id_like(&session, '-') {
        return Err(format!("not a session id: {session}"));
    }
    let after = match after.as_deref() {
        Some(a) if id_like(a, ',') => format!("&after={a}"),
        Some(a) => return Err(format!("not a cursor (`<epoch>,<seq>`): {a}")),
        None => String::new(),
    };
    let s = signed_in(&app)?;
    get_json(&format!("{}/sessions/{session}/log?limit=1000{after}", api_base(&s.cloud_url)), &s.token).await
}

fn is_id(v: &str) -> bool {
    !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Ask Orrery Cloud to move a session to another of the account's machines
/// (`POST /sessions/:id/handoff`, platform decision 0014): "Move to cloud" on an
/// offline machine's session, whose own node cannot be asked.
#[tauri::command]
pub async fn cloud_session_handoff(
    app: tauri::AppHandle,
    session: String,
    to: String,
) -> Result<serde_json::Value, String> {
    if !is_id(&session) || !is_id(&to) {
        return Err(format!("not a session and machine id: {session} → {to}"));
    }
    let s = signed_in(&app)?;
    let url = format!("{}/sessions/{session}/handoff", api_base(&s.cloud_url));
    let (status, body) = post_bearer(&url, &s.token, &serde_json::json!({ "to": to, "client": "ade" })).await?;
    let v: serde_json::Value = serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
    if (200..300).contains(&status) {
        Ok(v)
    } else {
        Err(v["message"].as_str().map_or_else(|| format!("{url} answered {status}"), str::to_owned))
    }
}

/// Where a session's move stands (`GET /sessions/:id/handoff`, platform decision 0014).
#[tauri::command]
pub async fn cloud_session_handoff_status(
    app: tauri::AppHandle,
    session: String,
) -> Result<serde_json::Value, String> {
    if !is_id(&session) {
        return Err(format!("not a session id: {session}"));
    }
    let s = signed_in(&app)?;
    get_json(&format!("{}/sessions/{session}/handoff", api_base(&s.cloud_url)), &s.token).await
}

/// Whether Orrery Cloud gives `machine` a default provider: `providers.default`
/// in the account's user layer or in the machine's own layer (platform decision
/// 0007). A machine set up by hand may have one Cloud does not know of; the
/// picker words its note for that.
#[tauri::command]
pub async fn cloud_machine_has_provider(
    app: tauri::AppHandle,
    machine: String,
) -> Result<bool, String> {
    if machine.is_empty() || !machine.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(format!("not a machine id: {machine}"));
    }
    let s = signed_in(&app)?;
    let base = api_base(&s.cloud_url);
    let user = get_json(&format!("{base}/config"), &s.token).await?;
    let own = get_json(&format!("{base}/machines/{machine}/config"), &s.token).await?;
    Ok(names_default_provider(&user) || names_default_provider(&own))
}

/// A `GET /config` body (`{ keys: [{ key, value, secret }] }`) sets `providers.default`.
fn names_default_provider(layer: &serde_json::Value) -> bool {
    layer["keys"].as_array().is_some_and(|keys| {
        keys.iter().any(|k| {
            k["key"] == "providers.default"
                && (k["value"].as_str().is_some_and(|v| !v.is_empty()) || k["secret"] == true)
        })
    })
}

/// Where to open the relay's socket for `machine[/session]`, and a relay
/// ticket for its `Hello`: minted here (`POST /relay/ticket`), single use and
/// 60 s, bound to that machine (and session). The webview never sees the
/// account-wide client token (security review L5).
#[tauri::command]
pub async fn cloud_relay_ticket(
    app: tauri::AppHandle,
    machine: String,
    session: Option<String>,
) -> Result<RelayTicket, String> {
    let s = signed_in(&app)?;
    let url = client_url(&s.relay_url, &machine, session.as_deref())?;
    let session = session.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let body = serde_json::json!({ "machine_id": machine.trim(), "session_id": session });
    let api = format!("{}/relay/ticket", api_base(&s.cloud_url));
    let (status, text) = post_bearer(&api, &s.token, &body).await?;
    if !(200..300).contains(&status) {
        return Err(failure(status, &text));
    }
    Ok(RelayTicket { url, token: ticket_of(&text)? })
}

/// The `ticket` of a `/relay/ticket` answer.
fn ticket_of(text: &str) -> Result<String, String> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v["ticket"].as_str().map(str::to_owned))
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "refused: the cloud answered /relay/ticket without a ticket; update the cloud".to_owned())
}

/// The env file `orrery node join --env-file` reads (plan 14 "Join with a token").
pub fn join_env(answer: &serde_json::Value) -> Result<String, String> {
    let s = |k: &str| answer[k].as_str().filter(|v| !v.is_empty() && !v.contains(['\n', '\r']));
    match (s("cloud_url"), s("relay_url"), s("join_token")) {
        (Some(c), Some(r), Some(t)) => Ok(format!(
            "ORRERY_CLOUD_URL={c}\nORRERY_RELAY_URL={r}\nORRERY_JOIN_TOKEN={t}\nORRERY_JOIN_KIND=machine\n"
        )),
        _ => Err("refused: the cloud answered /machines/join-token without a token; update the cloud".into()),
    }
}

/// "Use this computer as a machine in Cloud" (platform decision 0023 §1): a one-time join
/// token from Cloud on this ADE's sign-in, `orrery node join --env-file` on the node home the
/// ADE starts, then that node restarted so it dials the relay. Already joined to this Cloud:
/// nothing to do. Answers whether it joined now.
#[tauri::command]
pub async fn cloud_join_this_computer(app: tauri::AppHandle) -> Result<bool, String> {
    let s = signed_in(&app)?;
    if joined_to(Some(&s.cloud_url), crate::harness::node_joined_cloud().as_deref()) {
        return Ok(false);
    }
    // The node runs first: a join with no node running would start one itself.
    crate::harness::harness_node_ensure(None).await?;
    let url = format!("{}/machines/join-token", api_base(&s.cloud_url));
    // Cloud sees only hashed fingerprints, so the dev home names itself: "<host> (dev)".
    let body = if dev_build(&app) {
        serde_json::json!({ "take_over": true, "name": "dev" })
    } else {
        serde_json::json!({ "take_over": true })
    };
    let (status, text) = post_bearer(&url, &s.token, &body).await?;
    if !(200..300).contains(&status) {
        return Err(failure(status, &text));
    }
    let answer: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("refused: {url}: {e}"))?;
    let env = join_env(&answer)?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::harness::node_join(&env)?;
        crate::harness::node_restart()
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(true)
}

/// One message on the Cloud events channel: raw `text/event-stream` text, parsed in the
/// webview (`@orrery/client`'s `SseParser`, shared with Cloud web), then the end.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum CloudEventMsg {
    Chunk { data: String },
    End { error: Option<String> },
}

type CloudStreams = std::sync::Mutex<std::collections::HashMap<u32, tauri::async_runtime::JoinHandle<()>>>;

fn cloud_streams() -> &'static CloudStreams {
    static S: std::sync::OnceLock<CloudStreams> = std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

static NEXT_CLOUD_STREAM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// `GET /events` (platform decision 0024) with this ADE's token in the header, never the
/// query, and `Last-Event-ID` when resuming. Resolves with the stream's id once Cloud
/// accepted (a refusal is the error, `unauthorized: …` for a token it no longer takes);
/// the body then arrives on `on_chunk` as text, and an `end` closes it. A stream silent for
/// 45 s (Cloud pings every 20 s) is dropped as gone.
#[tauri::command]
pub async fn cloud_events(
    app: tauri::AppHandle,
    last_event_id: Option<String>,
    on_chunk: tauri::ipc::Channel<CloudEventMsg>,
) -> Result<u32, String> {
    let s = signed_in(&app)?;
    let url = format!("{}/events", api_base(&s.cloud_url));
    let _ = rustls::crypto::ring::default_provider().install_default();
    let http = reqwest::Client::builder()
        .user_agent(concat!("orrery-ade/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| format!("unreachable: http client: {e}"))?;
    let mut req = http.get(&url).bearer_auth(&s.token).header("accept", "text/event-stream");
    if let Some(id) = last_event_id.filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_graphic())) {
        req = req.header("last-event-id", id);
    }
    let resp = req.send().await.map_err(|e| no_answer(&url, &e))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(failure(status, &resp.text().await.unwrap_or_default()));
    }
    let id = NEXT_CLOUD_STREAM.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let task = tauri::async_runtime::spawn(async move {
        let mut resp = resp;
        let mut pending: Vec<u8> = Vec::new();
        let error = loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    pending.extend_from_slice(&chunk);
                    // Keep a partial UTF-8 sequence for the next chunk.
                    let valid = match std::str::from_utf8(&pending) {
                        Ok(t) => t.len(),
                        Err(e) => e.valid_up_to(),
                    };
                    let data = String::from_utf8_lossy(&pending[..valid]).into_owned();
                    pending.drain(..valid);
                    if !data.is_empty() && on_chunk.send(CloudEventMsg::Chunk { data }).is_err() {
                        return; // the webview went away
                    }
                }
                Ok(None) => break None,
                Err(e) => break Some(format!("unreachable: the event stream broke ({e})")),
            }
        };
        let _ = on_chunk.send(CloudEventMsg::End { error });
        if let Ok(mut map) = cloud_streams().lock() {
            map.remove(&id);
        }
    });
    if let Ok(mut map) = cloud_streams().lock() {
        map.insert(id, task);
    }
    Ok(id)
}

/// Close a stream [`cloud_events`] opened; an unknown id is a no-op.
#[tauri::command]
pub fn cloud_events_close(id: u32) {
    let task = cloud_streams().lock().ok().and_then(|mut m| m.remove(&id));
    if let Some(task) = task {
        task.abort();
    }
}

/// Continue a session whose machine may be off (`POST /sessions/:id/continue`, platform
/// decision 0023 §4): `{ action: attach|powering_on|start_node, machine_id, instance_id?, command? }`.
#[tauri::command]
pub async fn cloud_session_continue(app: tauri::AppHandle, session: String) -> Result<serde_json::Value, String> {
    if !is_id(&session) {
        return Err(format!("not a session id: {session}"));
    }
    let s = signed_in(&app)?;
    let url = format!("{}/sessions/{session}/continue", api_base(&s.cloud_url));
    let (status, body) = post_bearer(&url, &s.token, &serde_json::json!({})).await?;
    if !(200..300).contains(&status) {
        return Err(failure(status, &body));
    }
    serde_json::from_str(&body).map_err(|e| format!("refused: {url} answered something that is not JSON ({e})"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_os_user_is_username_then_user() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).to_owned());
        assert_eq!(super::user_name_of(env(&[("USERNAME", "narut"), ("USER", "x")])).as_deref(), Some("narut"));
        assert_eq!(super::user_name_of(env(&[("USERNAME", " "), ("USER", "ada")])).as_deref(), Some("ada"));
        assert_eq!(super::user_name_of(env(&[])), None);
    }

    #[test]
    fn a_layer_names_the_default_provider() {
        use serde_json::json;
        let set = json!({ "keys": [{ "key": "providers.default", "value": "anthropic", "secret": false }] });
        let other = json!({ "keys": [{ "key": "providers.anthropic.model", "value": "x", "secret": false }] });
        let blank = json!({ "keys": [{ "key": "providers.default", "value": "", "secret": false }] });
        assert!(super::names_default_provider(&set));
        assert!(!super::names_default_provider(&other));
        assert!(!super::names_default_provider(&blank));
        assert!(!super::names_default_provider(&json!({})));
    }

    use super::*;

    #[test]
    fn the_join_env_file_names_a_machine_join() {
        let env = join_env(&serde_json::json!({ "join_token": "ojt_1", "cloud_url": "https://c", "relay_url": "wss://r", "expires_at": 1 })).unwrap();
        assert_eq!(env, "ORRERY_CLOUD_URL=https://c\nORRERY_RELAY_URL=wss://r\nORRERY_JOIN_TOKEN=ojt_1\nORRERY_JOIN_KIND=machine\n");
        assert!(join_env(&serde_json::json!({ "cloud_url": "https://c", "relay_url": "wss://r" })).is_err());
        // a value cannot smuggle a second line into the file
        assert!(join_env(&serde_json::json!({ "join_token": "a\nORRERY_JOIN_KIND=instance", "cloud_url": "https://c", "relay_url": "wss://r" })).is_err());
    }

    #[test]
    fn joined_means_the_same_cloud() {
        assert!(joined_to(Some("https://c/"), Some("https://c/api/v1")));
        assert!(!joined_to(Some("https://c"), Some("https://other")));
        assert!(!joined_to(None, Some("https://c")));
        assert!(!joined_to(Some("https://c"), None));
    }

    #[test]
    fn a_ticket_answer_yields_only_the_ticket() {
        assert_eq!(ticket_of(r#"{"ticket":"occ_t","expires_in":60}"#).unwrap(), "occ_t");
        assert!(ticket_of("{}").unwrap_err().starts_with("refused:"));
        assert!(ticket_of(r#"{"ticket":""}"#).is_err());
        assert!(ticket_of("not json").is_err());
    }

    fn sample() -> SignIn {
        SignIn {
            cloud_url: "https://cloud.example".into(),
            relay_url: "https://relay.example".into(),
            token: "occ_secret".into(),
            account_id: Some("acc-1".into()),
        }
    }

    #[test]
    fn the_store_round_trips_and_forgets() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), None, "no file: not signed in");
        save(dir.path(), &sample()).unwrap();
        assert_eq!(load(dir.path()), Some(sample()));
        let status: CloudStatus = load(dir.path()).into();
        assert!(status.signed_in);
        assert_eq!(status.relay_url.as_deref(), Some("https://relay.example"));
        // the status never carries the token
        assert!(!serde_json::to_string(&status).unwrap().contains("occ_secret"));
        clear(dir.path()).unwrap();
        assert_eq!(load(dir.path()), None);
        clear(dir.path()).unwrap(); // twice is fine
    }

    #[test]
    fn a_broken_store_is_not_signed_in() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("cloud")).unwrap();
        std::fs::write(store_file(dir.path()), "{nope").unwrap();
        assert_eq!(load(dir.path()), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_store_is_owner_only() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &sample()).unwrap();
        let mode = std::fs::metadata(store_file(dir.path())).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn relay_addresses_normalise() {
        assert_eq!(relay_http("wss://relay.example/").unwrap(), "https://relay.example");
        assert_eq!(relay_http("ws://127.0.0.1:9").unwrap(), "http://127.0.0.1:9");
        assert_eq!(relay_http("relay.example").unwrap(), "https://relay.example");
        assert!(relay_http("  ").unwrap_err().starts_with("refused:"));
        assert_eq!(relay_ws("https://relay.example").unwrap(), "wss://relay.example");
        assert_eq!(
            client_url("http://127.0.0.1:9", "m 1", Some("s/2")).unwrap(),
            "ws://127.0.0.1:9/client/m%201/s%2F2"
        );
        assert_eq!(client_url("https://r", "m", None).unwrap(), "wss://r/client/m");
        assert!(client_url("https://r", " ", None).is_err());
        assert_eq!(api_base("https://c/"), "https://c/api/v1");
        assert_eq!(api_base("https://c/api/v1"), "https://c/api/v1");
    }

    #[test]
    fn poll_codes_say_what_to_do() {
        let p = |b: &str| poll_state(400, b).unwrap_err().state;
        assert_eq!(p(r#"{"error":"authorization_pending","message":""}"#), "pending");
        assert_eq!(p(r#"{"error":"slow_down"}"#), "slow_down");
        assert_eq!(p(r#"{"error":"access_denied"}"#), "denied");
        assert_eq!(p(r#"{"error":"expired_token"}"#), "expired");
        assert_eq!(p(r#"{"error":"invalid_grant"}"#), "expired");
        assert_eq!(p("<html>"), "pending");
        let ok = poll_state(200, r#"{"access_token":"occ_x","scope":"client","account_id":"a"}"#).unwrap();
        assert_eq!(ok, SignInToken { token: "occ_x".into(), account_id: Some("a".into()) });
        assert_eq!(poll_state(200, "{}").unwrap_err().state, "expired");
    }

    #[test]
    fn failures_carry_a_code_and_what_to_do() {
        assert!(failure(401, "{}").starts_with("unauthorized:"));
        let expired = failure(401, r#"{"error":"token_expired","message":"token expired (unused for 30 days)"}"#);
        assert!(expired.starts_with("unauthorized: token expired"), "{expired}");
        assert!(expired.contains("sign in again from Settings"), "{expired}");
        let f = failure(503, r#"{"error":"relay_hook_disabled","message":"set RELAY_TOKEN"}"#);
        assert_eq!(f, "refused: relay_hook_disabled: set RELAY_TOKEN");
        assert_eq!(failure(500, "boom"), "refused: HTTP 500: boom");
    }
}
