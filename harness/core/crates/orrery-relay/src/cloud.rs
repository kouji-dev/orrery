//! Orrery Cloud's REST API (`cloud/server`, `/api/v1`), as the relay, a node
//! and a person's CLI call it. Shapes follow `cloud/server/README.md`.
//!
//! | Caller | Routes |
//! |---|---|
//! | relay (`RELAY_TOKEN`) | `/relay/verify`, `/relay/presence`, `/relay/locate` |
//! | a node pairing or joining | `/pair/start`, `/pair/poll`, `/instances/join` |
//! | a node (node token) | `/node/heartbeat`, `/node/config`, `/node/auth` |
//! | a person (client token) | `/machines`, `/sessions` |

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// What went wrong talking to the control plane.
#[derive(Debug, thiserror::Error)]
pub enum CloudError {
    /// It answered with an error (`{error, message}`).
    #[error("{message} ({code}, HTTP {status})")]
    Api {
        /// The HTTP status.
        status: u16,
        /// The stable code: `authorization_pending`, `unauthorized`, …
        code: String,
        /// What to do, in its words.
        message: String,
    },
    /// It could not be reached.
    #[error("could not reach Orrery Cloud at {url}: {why}")]
    Network {
        /// Where.
        url: String,
        /// What the network said.
        why: String,
    },
    /// It answered something this build does not read.
    #[error("Orrery Cloud answered something unexpected: {0}")]
    Decode(String),
}

impl CloudError {
    /// The API error code, when it is one.
    #[must_use]
    pub fn code(&self) -> Option<&str> {
        match self {
            CloudError::Api { code, .. } => Some(code),
            _ => None,
        }
    }

    /// Whether the credential was refused (revoked, expired, unknown).
    #[must_use]
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, CloudError::Api { status: 401, .. })
    }
}

/// The control plane, at one base URL.
#[derive(Clone, Debug)]
pub struct Cloud {
    api: String,
    http: reqwest::Client,
}

/// Who a token belongs to (`POST /relay/verify`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verified {
    /// The account.
    pub account_id: String,
    /// The account's user the token was issued to, when the control plane
    /// says (stamped on a relayed `Hello`, harness decision 0058).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// `web`, `client` or `node`.
    pub scope: String,
    /// For a node token: its machine. For a client token, a relay ticket
    /// (`POST /relay/ticket`): the one machine it opens.
    #[serde(default)]
    pub machine_id: Option<String>,
    /// For a node token: the machine's paired Ed25519 key, base64.
    #[serde(default)]
    pub public_key: Option<String>,
    /// For a relay ticket: the one session it opens (absent: any on its machine).
    #[serde(default)]
    pub session_id: Option<String>,
    /// Unix seconds the token ends at (absent: it does not expire, or the
    /// control plane predates the field). The relay caches the answer no
    /// longer than this (security review L4).
    #[serde(default)]
    pub expires_at: Option<i64>,
}

impl Verified {
    /// A relay ticket (`POST /relay/ticket`): a client token bound to one
    /// machine. Single use: the relay spends it on the socket it opens and
    /// does not re-verify it (the control plane already has).
    #[must_use]
    pub fn is_ticket(&self) -> bool {
        self.scope == "client" && self.machine_id.is_some()
    }

    /// Why this client token may not open `machine` / `session`: a relay
    /// ticket is bound to one machine (and maybe one session).
    #[must_use]
    pub fn bound_elsewhere(&self, machine: &str, session: Option<&str>) -> Option<String> {
        if self.scope != "client" {
            return None;
        }
        if let Some(m) = &self.machine_id
            && m != machine
        {
            return Some(format!(
                "this ticket opens machine `{m}`, not `{machine}`: ask the web app for a new one"
            ));
        }
        match (&self.session_id, session) {
            (Some(s), Some(asked)) if s != asked => Some(format!(
                "this ticket opens session `{s}`, not `{asked}`: ask the web app for a new one"
            )),
            (Some(s), None) => Some(format!(
                "this ticket opens session `{s}` only: attach to `/client/{machine}/{s}`"
            )),
            _ => None,
        }
    }
}

/// Where a machine's node is connected (`POST /relay/locate`, plan 13).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Located {
    /// The machine's account.
    pub account_id: String,
    /// Whether a relay says its node is connected.
    #[serde(default)]
    pub online: bool,
    /// The replica holding it.
    #[serde(default)]
    pub relay_id: Option<String>,
    /// Where that replica's peers reach it.
    #[serde(default)]
    pub internal_url: Option<String>,
}

/// The start of a device-code pairing (`POST /pair/start`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairStart {
    /// Secret: what the device polls with.
    pub device_code: String,
    /// What the person types or checks: `ABCD-EFGH`.
    pub user_code: String,
    /// Where they approve it.
    pub verification_uri: String,
    /// The same, with the code filled in.
    #[serde(default)]
    pub verification_uri_complete: Option<String>,
    /// Seconds between polls.
    #[serde(default = "five")]
    pub interval: u64,
    /// Seconds until the code expires.
    #[serde(default)]
    pub expires_in: u64,
}

fn five() -> u64 {
    5
}

/// A credential the control plane issued (`/pair/poll`, `/instances/join`,
/// `/node/auth`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issued {
    /// The bearer token.
    pub access_token: String,
    /// `client` or `node`.
    #[serde(default)]
    pub scope: String,
    /// The account.
    #[serde(default)]
    pub account_id: Option<String>,
    /// For a node: its new machine id.
    #[serde(default)]
    pub machine_id: Option<String>,
}

/// A sign-in challenge (`GET /node/auth/challenge`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeChallenge {
    /// What the node signs, once.
    pub nonce: String,
    /// Seconds it stays usable.
    #[serde(default)]
    pub expires_in: u64,
}

/// One session in a heartbeat (`POST /node/heartbeat`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionReport {
    /// Its id.
    pub id: String,
    /// What to call it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The repository it works on, when it was started on one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// Its branch (`agent/<id>`), when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// `running`, `waiting`, `done`, `failed` or `idle`.
    pub state: String,
    /// Whether it waits for the person.
    #[serde(default)]
    pub needs_you: bool,
    /// Tokens spent so far, summed over its turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<TokenCounts>,
    /// What those cost, when the provider says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// How full its context window is, 0–100, when the host knows the limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ctx_pct: Option<u8>,
    /// Turns, times, the container's CPU and memory, the last error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics: Option<SessionMetrics>,
    /// Entries written on the node that Cloud has not confirmed yet: its
    /// outbox's backlog (platform decision 0013). Clients show "n not synced"
    /// while the machine is offline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsynced: Option<u64>,
}

/// Tokens in and out, in a heartbeat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCounts {
    /// Sent to the model.
    pub input: u64,
    /// Received from it.
    pub output: u64,
}

/// A session's numbers in a heartbeat (platform plan 07: per-session
/// metrics). Names and numbers only, never content.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionMetrics {
    /// Turns run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<u64>,
    /// When it started, Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    /// Its last frame, Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity_at: Option<i64>,
    /// Its container's CPU now, percent of one core.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_pct: Option<f64>,
    /// Its container's memory in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_bytes: Option<u64>,
    /// Its container's memory limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_limit_bytes: Option<u64>,
    /// The last error a turn or its setup ended on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

/// One extension the node has, in a heartbeat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionReport {
    /// Its id (`git`, `provider-anthropic`, …).
    pub id: String,
    /// Its version.
    pub version: String,
    /// Where it comes from: `builtin`, or the layer that installed it
    /// (`user`, `project`, `managed`).
    pub source: String,
}

/// The body of `POST /node/heartbeat`. `overrides` names the delivered
/// keys this machine's own layer keeps over the cloud's (harness decision
/// 0054): dotted key names only. `local_changes` is each user-layer key
/// whose value is not what the cloud delivered, `{ key, kind, shown, secret,
/// origin }` with a secret's value masked (platform plan 11, Wire).
#[must_use]
pub fn heartbeat_body(
    sessions: &[SessionReport],
    extensions: &[ExtensionReport],
    overrides: &[String],
    local_changes: &[Value],
) -> Value {
    json!({
        "sessions": sessions,
        "extensions": extensions,
        "overrides": overrides,
        "local_changes": local_changes,
    })
}

/// What `GET /node/config` answered: the configuration, and what the person
/// answered about this machine's local changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct NodeConfig {
    /// The `config.toml` text (the account's user layer, then this
    /// machine's layer, secrets decrypted).
    pub config: String,
    /// The answers, by dotted key.
    #[serde(default)]
    pub answers: Answers,
    /// The dotted keys the cloud holds sealed; `None` from an older cloud.
    #[serde(default)]
    pub secrets: Option<Vec<String>>,
}

/// The person's answers to this machine's local changes (platform plan 11).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Answers {
    /// "Sync to Cloud": the node posts these keys' values.
    #[serde(default)]
    pub upload: Vec<String>,
    /// "Use Cloud's": the node drops its value and takes the cloud's.
    #[serde(default)]
    pub use_cloud: Vec<String>,
}

/// `https://cloud.example` → `https://cloud.example/api/v1`.
#[must_use]
pub fn api_base(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    if url.ends_with("/api/v1") {
        url.to_owned()
    } else {
        format!("{url}/api/v1")
    }
}

/// An HTTP client on the tree's one crypto stack (ring), trusting the extra
/// CA `ORRERY_TLS_CA` / `cloud.tls_ca` names on top of the platform's roots.
#[must_use]
pub fn http_client() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(20));
    match orrery_transport::tls::extra_ca() {
        Ok(None) => {}
        Ok(Some((path, pem))) => match reqwest::Certificate::from_pem_bundle(&pem) {
            Ok(certs) => builder = builder.tls_certs_merge(certs),
            Err(e) => tracing::warn!("{}: not a PEM CA ({e}); not trusted", path.display()),
        },
        Err(e) => tracing::warn!("{e}"),
    }
    builder.build().unwrap_or_default()
}

impl Cloud {
    /// The control plane at `url` (with or without `/api/v1`).
    #[must_use]
    pub fn new(url: &str) -> Self {
        Self {
            api: api_base(url),
            http: http_client(),
        }
    }

    /// The API base, `…/api/v1`.
    #[must_use]
    pub fn api(&self) -> &str {
        &self.api
    }

    async fn send(
        &self,
        builder: reqwest::RequestBuilder,
        path: &str,
    ) -> Result<reqwest::Response, CloudError> {
        let response = builder.send().await.map_err(|e| CloudError::Network {
            url: format!("{}{path}", self.api),
            why: e.to_string(),
        })?;
        if response.status().is_success() {
            return Ok(response);
        }
        let status = response.status().as_u16();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        Err(CloudError::Api {
            status,
            code: body["error"].as_str().unwrap_or("http_error").to_owned(),
            message: body["message"]
                .as_str()
                .map_or_else(|| format!("HTTP {status} from {path}"), str::to_owned),
        })
    }

    async fn post<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        bearer: Option<&str>,
        body: &Value,
    ) -> Result<T, CloudError> {
        let mut builder = self.http.post(format!("{}{path}", self.api)).json(body);
        if let Some(token) = bearer {
            builder = builder.bearer_auth(token);
        }
        self.send(builder, path)
            .await?
            .json()
            .await
            .map_err(|e| CloudError::Decode(e.to_string()))
    }

    async fn get(&self, path: &str, bearer: &str) -> Result<reqwest::Response, CloudError> {
        let builder = self
            .http
            .get(format!("{}{path}", self.api))
            .bearer_auth(bearer);
        self.send(builder, path).await
    }

    // ------------------------------------------------------------ relay

    /// Who holds `token`. The relay's question, asked with `RELAY_TOKEN`.
    ///
    /// # Errors
    ///
    /// [`CloudError::Api`] `401` when nobody does.
    pub async fn verify(&self, relay_token: &str, token: &str) -> Result<Verified, CloudError> {
        self.post(
            "/relay/verify",
            Some(relay_token),
            &json!({ "token": token }),
        )
        .await
    }

    /// Tell the control plane a node came or went. `me`: this replica's id
    /// and internal URL when relays are pooled (plan 13); `at`: the relay's
    /// clock, unix ms. The answer: the internal URL of the replica that held
    /// the machine before, when another did.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn presence(
        &self,
        relay_token: &str,
        machine_id: &str,
        online: bool,
        at: i64,
        me: Option<(&str, &str)>,
    ) -> Result<Option<String>, CloudError> {
        let mut body = json!({ "machine_id": machine_id, "online": online, "at": at });
        if let Some((id, url)) = me {
            body["relay_id"] = json!(id);
            body["internal_url"] = json!(url);
        }
        let answer: Value = self
            .post("/relay/presence", Some(relay_token), &body)
            .await?;
        Ok(answer["replaced"].as_str().map(str::to_owned))
    }

    /// Which relay replica holds `machine_id`'s node (`POST /relay/locate`).
    ///
    /// # Errors
    ///
    /// As any call; `404` when there is no such machine.
    pub async fn locate(&self, relay_token: &str, machine_id: &str) -> Result<Located, CloudError> {
        self.post(
            "/relay/locate",
            Some(relay_token),
            &json!({ "machine_id": machine_id }),
        )
        .await
    }

    // ------------------------------------------------------------ pairing

    /// Start a device-code pairing. A node sends its public key (base64).
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn pair_start(
        &self,
        kind: &str,
        name: &str,
        os: Option<&str>,
        public_key: Option<&str>,
    ) -> Result<PairStart, CloudError> {
        self.post(
            "/pair/start",
            None,
            &json!({ "kind": kind, "name": name, "os": os, "public_key": public_key }),
        )
        .await
    }

    /// Poll once. `authorization_pending` and `slow_down` come back as
    /// [`CloudError::Api`] with that code.
    ///
    /// # Errors
    ///
    /// As any call; RFC 8628's codes as [`CloudError::code`].
    pub async fn pair_poll(&self, device_code: &str) -> Result<Issued, CloudError> {
        self.post("/pair/poll", None, &json!({ "device_code": device_code }))
            .await
    }

    /// An instance's node trades its one-time join token.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn instance_join(
        &self,
        join_token: &str,
        public_key: &str,
        os: Option<&str>,
        node_version: Option<&str>,
    ) -> Result<Issued, CloudError> {
        self.post(
            "/instances/join",
            None,
            &json!({ "join_token": join_token, "public_key": public_key, "os": os, "node_version": node_version }),
        )
        .await
    }

    // ------------------------------------------------------------ node

    /// A single-use sign-in challenge (`GET /node/auth/challenge`), good for
    /// `expires_in` seconds. `None` when the control plane predates it (404):
    /// sign without one.
    ///
    /// # Errors
    ///
    /// As any call, except a 404.
    pub async fn node_auth_challenge(&self) -> Result<Option<NodeChallenge>, CloudError> {
        let path = "/node/auth/challenge";
        let builder = self.http.get(format!("{}{path}", self.api));
        match self.send(builder, path).await {
            Ok(resp) => resp
                .json()
                .await
                .map(Some)
                .map_err(|e| CloudError::Decode(e.to_string())),
            Err(CloudError::Api { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Sign in as a node: `signature` is over
    /// [`node_auth_message`](crate::node_auth_message) with `nonce` from
    /// [`Self::node_auth_challenge`], or over the pre-nonce
    /// `orrery-node-auth:<machine_id>:<timestamp>` when `nonce` is `None`.
    /// `current` is the node token it holds: the control plane hands it back
    /// while it is valid, and otherwise a new one that replaces it.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn node_auth(
        &self,
        machine_id: &str,
        timestamp: i64,
        nonce: Option<&str>,
        signature: &str,
        current: Option<&str>,
    ) -> Result<Issued, CloudError> {
        let mut body =
            json!({ "machine_id": machine_id, "timestamp": timestamp, "signature": signature });
        if let Some(nonce) = nonce {
            body["nonce"] = json!(nonce);
        }
        self.post("/node/auth", current, &body).await
    }

    /// Presence, the session summary, the extension inventory and the
    /// delivered keys this machine overrides: `{ "sessions": [...],
    /// "extensions": [{ "id", "version", "source" }], "overrides": ["providers.default"] }`.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn heartbeat(
        &self,
        node_token: &str,
        sessions: &[SessionReport],
        extensions: &[ExtensionReport],
        overrides: &[String],
        local_changes: &[Value],
    ) -> Result<Value, CloudError> {
        self.post(
            "/node/heartbeat",
            Some(node_token),
            &heartbeat_body(sessions, extensions, overrides, local_changes),
        )
        .await
    }

    /// Describe the machine.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn register(&self, node_token: &str, body: &Value) -> Result<Value, CloudError> {
        self.post("/node/register", Some(node_token), body).await
    }

    /// This node's `config.toml` from the control plane: the user layer and
    /// its machine layer, secrets decrypted (decision 0007).
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn node_config(&self, node_token: &str) -> Result<String, CloudError> {
        Ok(self.node_config_answers(node_token).await?.config)
    }

    /// `GET /node/config` with the person's answers: a cloud that has them
    /// answers JSON ([`NodeConfig`]); an older one answers the bare TOML,
    /// read as no answers.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn node_config_answers(&self, node_token: &str) -> Result<NodeConfig, CloudError> {
        let path = "/node/config";
        let builder = self
            .http
            .get(format!("{}{path}", self.api))
            .header(
                reqwest::header::ACCEPT,
                "application/json, application/toml;q=0.5",
            )
            .bearer_auth(node_token);
        let response = self.send(builder, path).await?;
        let json = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("application/json"));
        let text = response
            .text()
            .await
            .map_err(|e| CloudError::Decode(e.to_string()))?;
        if json {
            serde_json::from_str(&text).map_err(|e| CloudError::Decode(e.to_string()))
        } else {
            Ok(NodeConfig {
                config: text,
                ..NodeConfig::default()
            })
        }
    }

    /// `POST /node/config/upload`: the values of the keys the person
    /// answered "Sync to Cloud", `{ "keys": { "<dotted>": <value> } }` (`null`:
    /// taken out here). Over the node's own HTTPS channel to the control
    /// plane, never the relay (platform decision 0012 §5).
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn node_config_upload(
        &self,
        node_token: &str,
        keys: &serde_json::Map<String, Value>,
    ) -> Result<Value, CloudError> {
        self.post(
            "/node/config/upload",
            Some(node_token),
            &json!({ "keys": keys }),
        )
        .await
    }

    /// `POST /node/notify`: a session wants the person (`needs`), or
    /// finished (`done`) or failed (`failed`) with nobody watching; the
    /// control plane pushes to the account's devices (ids only).
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn notify(
        &self,
        node_token: &str,
        session: &str,
        kind: &str,
    ) -> Result<Value, CloudError> {
        self.post(
            "/node/notify",
            Some(node_token),
            &json!({ "session_id": session, "kind": kind }),
        )
        .await
    }

    /// `GET /node/commands`: what the control plane queued for this node
    /// (`start_session` with its `prompt`, `stop_session`, `restart`).
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn node_commands(&self, node_token: &str) -> Result<Value, CloudError> {
        self.get("/node/commands", node_token)
            .await?
            .json()
            .await
            .map_err(|e| CloudError::Decode(e.to_string()))
    }

    /// `POST /node/commands/<id>/ack` for a `logs` command: the lines after
    /// its `since`, `[{seq, at, level, source, text}]`.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn node_ack_logs(
        &self,
        node_token: &str,
        command: &str,
        lines: &Value,
    ) -> Result<Value, CloudError> {
        self.post(
            &format!("/node/commands/{command}/ack"),
            Some(node_token),
            &json!({ "ok": true, "logs": { "lines": lines } }),
        )
        .await
    }

    /// `POST /node/commands/<id>/progress`: the command started (it is no
    /// longer handed out) and these are the next lines of its output.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn node_progress(
        &self,
        node_token: &str,
        command: &str,
        lines: &[String],
    ) -> Result<Value, CloudError> {
        self.post(
            &format!("/node/commands/{command}/progress"),
            Some(node_token),
            &json!({ "lines": lines }),
        )
        .await
    }

    /// `POST /node/commands/<id>/ack` for an `install_extension`: done (with
    /// the node's inventory after it), or why not.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn node_ack_install(
        &self,
        node_token: &str,
        command: &str,
        error: Option<&str>,
        extensions: &[ExtensionReport],
    ) -> Result<Value, CloudError> {
        self.post(
            &format!("/node/commands/{command}/ack"),
            Some(node_token),
            &json!({ "ok": error.is_none(), "error": error, "extensions": extensions }),
        )
        .await
    }

    /// `POST /node/commands/<id>/ack`: done, or why not.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn node_ack(
        &self,
        node_token: &str,
        command: &str,
        error: Option<&str>,
    ) -> Result<Value, CloudError> {
        self.post(
            &format!("/node/commands/{command}/ack"),
            Some(node_token),
            &json!({ "ok": error.is_none(), "error": error }),
        )
        .await
    }

    // ------------------------------------------------------------ people

    /// `GET /machines`.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn machines(&self, token: &str) -> Result<Value, CloudError> {
        self.get("/machines", token)
            .await?
            .json()
            .await
            .map_err(|e| CloudError::Decode(e.to_string()))
    }

    /// `GET /sessions`.
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn sessions(&self, token: &str) -> Result<Value, CloudError> {
        self.get("/sessions", token)
            .await?
            .json()
            .await
            .map_err(|e| CloudError::Decode(e.to_string()))
    }

    /// `GET /sessions/kept`: every session Cloud keeps in full, an offline
    /// machine's too (platform decision 0013).
    ///
    /// # Errors
    ///
    /// As any call.
    pub async fn kept_sessions(&self, token: &str) -> Result<Value, CloudError> {
        self.get("/sessions/kept", token)
            .await?
            .json()
            .await
            .map_err(|e| CloudError::Decode(e.to_string()))
    }

    /// `GET /sessions/:id/log?after=<epoch>,<seq>`: one page of a kept
    /// session's log, decrypted (plan 12, "Wire").
    ///
    /// # Errors
    ///
    /// As any call; `404` for a session not on the account.
    pub async fn session_log(
        &self,
        token: &str,
        session: &str,
        after: Option<(i64, i64)>,
    ) -> Result<Value, CloudError> {
        let after = after.map_or_else(String::new, |(e, s)| format!("&after={e},{s}"));
        self.get(&format!("/sessions/{session}/log?limit=1000{after}"), token)
            .await?
            .json()
            .await
            .map_err(|e| CloudError::Decode(e.to_string()))
    }
}

/// What a relay says about itself at `GET /info`: where its control plane is,
/// so `orrery node join <relay>` and `orrery login <relay>` need one URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayInfo {
    /// The control plane's base URL.
    pub cloud_url: String,
    /// The relay's version.
    #[serde(default)]
    pub version: String,
}

/// Ask a relay where its control plane is.
///
/// # Errors
///
/// [`CloudError::Network`] when it cannot be reached or does not answer.
pub async fn relay_info(relay_url: &str) -> Result<RelayInfo, CloudError> {
    let url = format!("{}/info", http_url(relay_url));
    let network = |why: String| CloudError::Network {
        url: url.clone(),
        why,
    };
    let response = http_client()
        .get(&url)
        .send()
        .await
        .map_err(|e| network(e.to_string()))?;
    if !response.status().is_success() {
        return Err(network(format!("HTTP {}", response.status())));
    }
    response
        .json()
        .await
        .map_err(|e| CloudError::Decode(e.to_string()))
}

/// A relay URL in `http(s)://` form, without a trailing slash.
#[must_use]
pub fn http_url(relay_url: &str) -> String {
    let url = relay_url.trim().trim_end_matches('/');
    if let Some(rest) = url.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = url.strip_prefix("ws://") {
        format!("http://{rest}")
    } else if url.starts_with("http://") || url.starts_with("https://") {
        url.to_owned()
    } else {
        format!("https://{url}")
    }
}

/// A relay URL in `ws(s)://` form, without a trailing slash.
#[must_use]
pub fn ws_url(relay_url: &str) -> String {
    let url = http_url(relay_url);
    if let Some(rest) = url.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = url.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        url
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_normalise() {
        assert_eq!(api_base("https://c.example/"), "https://c.example/api/v1");
        assert_eq!(api_base("http://x/api/v1"), "http://x/api/v1");
        assert_eq!(ws_url("https://r.example/"), "wss://r.example");
        assert_eq!(ws_url("http://127.0.0.1:1"), "ws://127.0.0.1:1");
        assert_eq!(ws_url("r.example"), "wss://r.example");
        assert_eq!(http_url("wss://r.example"), "https://r.example");
    }
}
