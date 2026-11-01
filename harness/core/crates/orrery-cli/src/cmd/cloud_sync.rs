//! A joined node replicates its sessions to Orrery Cloud (platform decision
//! 0013, plan 12 step 2; the `cloud` feature, harness decision 0059).
//!
//! Every [`TICK`], for each host session the node holds (its
//! `host-sessions.json`) and each it held and has not finished pushing
//! (`cloud-sync.json`), this:
//!
//! 1. numbers the session's new local rows in its outbox
//!    ([`orrery_harness::session_store::outbox`], inside the same `sessions.db`,
//!    so it survives a restart with the session);
//! 2. takes or renews the session's Cloud lease (`POST
//!    /node/sessions/:id/lease`, a relative [`TTL`], renewed every third of
//!    it; the first call of a process says `restart`, so the epoch moves);
//! 3. pushes what Cloud has not confirmed, in `seq` order (`POST
//!    /node/sessions/:id/entries`), at least once: a `409 gap` resends from
//!    its `expected=N`, a replay is idempotent on Cloud's side.
//!
//! **A lost lease forks.** When Cloud answers `stale_epoch` (another machine
//! took the session while this one was away) or `lease_held`, everything
//! not confirmed — and every row written after — is this node's fork,
//! pushed with `fork: true` and shown by Cloud as "unsynced work from
//! <machine>". The session stays forked on this node; nothing is merged.
//! A `410 session_deleted` stops the session's replication for good.
//!
//! The relay is not involved: this is the node's own HTTPS channel, with its
//! node token. Offline, rows simply wait. A container session's store is in
//! its own state mount (`container-state/<id>`, the runner's
//! `session_state`), read here like a host session's; one made before that
//! mount keeps its store inside and is not replicated. Blobs (the local store
//! keeps none yet) are not sent.
//!
//! **A pod's store is on its volume** (decision 0064): while its `serve` is
//! up the outbox is driven over the node's bridge (`bridge.outbox`, the same
//! calls [`apply`] makes on a local store), so its log reaches Cloud turn by
//! turn. Hibernated with its volume, it waits for the next `serve`; once a
//! snapshot let the volume go, the node's copy (`container-state/<id>`) is
//! the store. The numbering stays in the pod's own `sessions.db`, so every
//! copy of it carries it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orrery_harness::session_store::outbox::{Outbox, Pending, SyncState};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// How often the outbox looks for new rows.
pub const TICK: Duration = Duration::from_secs(2);
/// The lease's TTL, seconds; renewed every third of it.
pub const TTL: i64 = 90;
const BATCH: usize = 200;
/// Under Cloud's `CLOUD_MAX_LOGS_BODY` (8 MiB), with room for the JSON around it.
const BATCH_BYTES: usize = 4 << 20;
/// The sessions this node replicates, beside `host-sessions.json`.
const TRACKED: &str = "cloud-sync.json";

/// One session being replicated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tracked {
    /// Its id on the node and in Cloud.
    pub remote: String,
    /// Its id in its session store.
    pub kernel: String,
    /// Its `sessions.db`.
    pub db: PathBuf,
}

/// What Cloud answered when it was not a success.
#[derive(Debug)]
struct Refused {
    status: u16,
    code: String,
    message: String,
}

/// A shortened row naming the blob that holds it whole (`whole_blob`),
/// which a node's log read gives back in its place.
fn with_whole(body: &str, hash: &str) -> String {
    match serde_json::from_str::<Value>(body) {
        Ok(Value::Object(mut o)) => {
            o.insert("whole_blob".into(), Value::String(hash.to_owned()));
            Value::Object(o).to_string()
        }
        _ => body.to_owned(),
    }
}

/// The `N` of a `409 gap` (`expected=N` in its message, `expected` in its body).
fn expected_of(message: &str) -> Option<i64> {
    let at = message.find("expected=")? + "expected=".len();
    message[at..]
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// Each replicated session's backlog: entries Cloud has not confirmed.
fn backlog() -> &'static Mutex<HashMap<String, u64>> {
    static BACKLOG: std::sync::OnceLock<Mutex<HashMap<String, u64>>> = std::sync::OnceLock::new();
    BACKLOG.get_or_init(Mutex::default)
}

fn note(id: &str, assigned: i64, acked: i64) {
    let n = u64::try_from(assigned.saturating_sub(acked)).unwrap_or(0);
    backlog().lock().expect("backlog").insert(id.to_owned(), n);
}

/// How many of the session's entries are not in Cloud yet, as the heartbeat
/// reports it (`unsynced`); `None` before its first replication pass.
#[must_use]
pub fn unsynced(id: &str) -> Option<u64> {
    backlog().lock().expect("backlog").get(id).copied()
}

/// Sessions this process took over from another machine (decision 0014):
/// Cloud moved their lease here at the claim, under the epoch their store was
/// rebuilt with, so their first lease is a renewal, not a `restart` (which
/// would move the epoch again, and fail a move back asked for meanwhile).
fn claimed() -> &'static Mutex<HashSet<String>> {
    static CLAIMED: std::sync::OnceLock<Mutex<HashSet<String>>> = std::sync::OnceLock::new();
    CLAIMED.get_or_init(Mutex::default)
}

/// `id` arrived here by a handoff, its lease already this machine's.
pub fn claimed_here(id: &str) {
    claimed().lock().expect("claimed").insert(id.to_owned());
}

/// What happened to one session this tick.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Everything confirmed.
    Idle,
    /// Something is still waiting (offline, a resend, the next batch).
    Waiting,
    /// Cloud deleted it.
    Gone,
}

/// The replication loop's state; one per joined node.
pub struct Sync {
    http: reqwest::Client,
    api: String,
    token: Arc<Mutex<String>>,
    /// When each session's lease is due again.
    renew: HashMap<String, Instant>,
    /// Sessions this process already leased (the first lease says `restart`).
    leased: HashSet<String>,
    /// Sessions whose next entry Cloud refuses for good, already warned of.
    stuck: HashSet<String>,
}

/// Where a session's outbox is: its `sessions.db` on this machine, or a
/// pod's `serve` over the node's bridge (decision 0064).
#[derive(Clone, Debug)]
pub enum Via {
    /// A store this machine can open.
    File(PathBuf),
    /// A pod's `serve`, as `bridge.outbox` requests.
    Bridge(orrery_transport::listener::ws::WsRequests),
}

/// One outbox call on `o`: what `bridge.outbox` carries (`op` with its
/// fields), and what a local store does itself. `prepare` numbers the new
/// rows and answers `{ state, batch }`.
///
/// # Errors
///
/// A malformed call, or what the store refused.
pub fn apply(o: &mut Outbox, call: &Value) -> Result<Value, String> {
    let s = |k: &str| {
        call[k]
            .as_str()
            .ok_or_else(|| format!("bridge.outbox: no `{k}`"))
    };
    let n = |k: &str| {
        call[k]
            .as_i64()
            .ok_or_else(|| format!("bridge.outbox: no `{k}`"))
    };
    let session = s("session")?;
    match s("op")? {
        "prepare" => {
            sql(o.enqueue(session, s("remote")?))?;
            let st = sql(o.state(session))?.unwrap_or_default();
            let limit = usize::try_from(n("limit")?).unwrap_or(0);
            let bytes = usize::try_from(n("bytes")?).unwrap_or(0);
            let batch: Vec<Value> = sql(o.pending(session, limit, bytes))?
                .into_iter()
                .map(|p| json!({ "seq": p.seq, "kind": p.kind, "key": p.key, "body": p.body, "whole": p.whole }))
                .collect();
            Ok(json!({
                "state": {
                    "remote": st.remote, "epoch": st.epoch, "acked": st.acked,
                    "assigned": st.assigned, "fork_from": st.fork_from,
                    "fork_epoch": st.fork_epoch, "gone": st.gone,
                },
                "batch": batch,
            }))
        }
        "set_epoch" => sql(o.set_epoch(session, n("epoch")?)).map(|()| Value::Null),
        "ack" => sql(o.ack(session, n("seq")?)).map(|()| Value::Null),
        "resend_from" => sql(o.resend_from(session, n("expected")?)).map(|()| Value::Null),
        "fork" => sql(o.fork(session)).map(|()| Value::Null),
        "gone" => sql(o.gone(session)).map(|()| Value::Null),
        other => Err(format!("bridge.outbox: no op `{other}`")),
    }
}

/// [`apply`]'s `prepare` answer, read back.
fn prepared(v: &Value) -> (SyncState, Vec<Pending>) {
    let st = &v["state"];
    let state = SyncState {
        remote: st["remote"].as_str().unwrap_or_default().to_owned(),
        epoch: st["epoch"].as_i64(),
        acked: st["acked"].as_i64().unwrap_or(0),
        assigned: st["assigned"].as_i64().unwrap_or(0),
        fork_from: st["fork_from"].as_i64(),
        fork_epoch: st["fork_epoch"].as_i64(),
        gone: st["gone"].as_bool().unwrap_or(false),
    };
    let text = |p: &Value, k: &str| p[k].as_str().unwrap_or_default().to_owned();
    let batch = v["batch"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| Pending {
            seq: p["seq"].as_i64().unwrap_or(0),
            kind: text(p, "kind"),
            key: text(p, "key"),
            body: text(p, "body"),
            whole: p["whole"].as_str().map(str::to_owned),
        })
        .collect();
    (state, batch)
}

/// Make one outbox call wherever the store is.
async fn call(via: &Via, mut body: Value) -> Result<Value, String> {
    match via {
        Via::File(db) => blocking(db.clone(), move |o| apply(o, &body)).await,
        Via::Bridge(link) => {
            body["t"] = "bridge.outbox".into();
            body["id"] = format!("outbox-{}", orrery_proto::ReqId::new()).into();
            link.raw(body).await.map_err(|e| e.to_string())
        }
    }
}

/// Run `f` on the session's outbox, off the async threads (the store blocks).
async fn blocking<T: Send + 'static>(
    db: PathBuf,
    f: impl FnOnce(&mut Outbox) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(move || {
        let mut out = Outbox::open(&db).map_err(|e| format!("{}: {e}", db.display()))?;
        f(&mut out)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn sql<T>(r: Result<T, impl std::fmt::Display>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

impl Sync {
    /// Replicate to the control plane at `cloud_url` with the node token in `token`.
    #[must_use]
    pub fn new(cloud_url: &str, token: Arc<Mutex<String>>) -> Self {
        Self {
            http: orrery_relay::cloud::http_client(),
            api: orrery_relay::cloud::api_base(cloud_url),
            token,
            renew: HashMap::new(),
            leased: HashSet::new(),
            stuck: HashSet::new(),
        }
    }

    async fn put_blob(&self, path: &str, bytes: &[u8]) -> Result<(), Refused> {
        let token = self.token.lock().expect("token").clone();
        let response = self
            .http
            .put(format!("{}{path}", self.api))
            .bearer_auth(token)
            .body(bytes.to_vec())
            .send()
            .await
            .map_err(|e| Refused {
                status: 0,
                code: "network".into(),
                message: e.to_string(),
            })?;
        let status = response.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        let value: Value = response.json().await.unwrap_or(Value::Null);
        Err(Refused {
            status,
            code: value["error"].as_str().unwrap_or("http_error").to_owned(),
            message: value["message"].as_str().unwrap_or_default().to_owned(),
        })
    }

    async fn post(&self, path: &str, body: &Value) -> Result<Value, Refused> {
        let token = self.token.lock().expect("token").clone();
        let response = self
            .http
            .post(format!("{}{path}", self.api))
            .bearer_auth(token)
            .json(body)
            .send()
            .await
            .map_err(|e| Refused {
                status: 0,
                code: "network".into(),
                message: e.to_string(),
            })?;
        let status = response.status().as_u16();
        let value: Value = response.json().await.unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            return Ok(value);
        }
        Err(Refused {
            status,
            code: value["error"].as_str().unwrap_or("http_error").to_owned(),
            message: value["message"].as_str().unwrap_or_default().to_owned(),
        })
    }

    /// One pass over one session's local store: number, lease, push one batch.
    #[cfg(test)]
    pub async fn step(&mut self, t: &Tracked) -> Result<Step, String> {
        self.step_via(t, &Via::File(t.db.clone())).await
    }

    /// [`Sync::step`] on the outbox at `via`.
    pub async fn step_via(&mut self, t: &Tracked, via: &Via) -> Result<Step, String> {
        let kernel = t.kernel.as_str();
        let (mut state, batch) = prepared(
            &call(
                via,
                json!({ "op": "prepare", "session": kernel, "remote": t.remote, "limit": BATCH, "bytes": BATCH_BYTES }),
            )
            .await?,
        );
        if state.gone {
            return Ok(Step::Gone);
        }
        let id = &t.remote;
        note(id, state.assigned, state.acked);
        if state.fork_from.is_none() && self.renew.get(id).is_none_or(|at| Instant::now() >= *at) {
            let body = json!({
                "epoch": state.epoch,
                "restart": !self.leased.contains(id)
                    && !claimed().lock().expect("claimed").remove(id),
                "ttl_secs": TTL,
            });
            match self
                .post(&format!("/node/sessions/{id}/lease"), &body)
                .await
            {
                Ok(v) => {
                    let epoch = v["epoch"].as_i64().ok_or("the lease answer has no epoch")?;
                    self.leased.insert(id.clone());
                    self.renew.insert(
                        id.clone(),
                        Instant::now() + Duration::from_secs((TTL / 3) as u64),
                    );
                    state.epoch = Some(epoch);
                    call(
                        via,
                        json!({ "op": "set_epoch", "session": kernel, "epoch": epoch }),
                    )
                    .await?;
                }
                // Moved to another machine (decision 0014): everything here
                // reached Cloud before the move, so this stops, unless rows
                // came after it (a prompt mid-move): those are a fork.
                Err(r) if r.code == "handed_off" && state.acked >= state.assigned => {
                    return self.gone(t, via).await;
                }
                Err(r)
                    if r.code == "stale_epoch"
                        || r.code == "lease_held"
                        || r.code == "handed_off" =>
                {
                    tracing::warn!(session = %id, why = %r.message, "the Cloud lease is lost: this machine's writes are kept as a fork");
                    self.fork(t, via).await?;
                    return Ok(Step::Waiting);
                }
                Err(r) if r.status == 410 => return self.gone(t, via).await,
                Err(r) => {
                    tracing::debug!(session = %id, code = %r.code, error = %r.message, "lease not renewed; trying again");
                    return Ok(Step::Waiting);
                }
            }
        }
        let Some(last) = batch.last().map(|p| p.seq) else {
            return Ok(Step::Idle);
        };
        let fork = state.fork_from.is_some();
        let epoch = if fork { state.fork_epoch } else { state.epoch }.unwrap_or(0);
        let mut entries: Vec<Value> = Vec::with_capacity(batch.len());
        for p in &batch {
            // A row too big for a push: the whole of it goes first as a blob,
            // and the entry, shortened, names it (`whole_blob`).
            let (body, blobs) = match &p.whole {
                Some(whole) => {
                    let hash = sha256_hex(whole.as_bytes());
                    if let Err(r) = self
                        .put_blob(
                            &format!("/node/sessions/{id}/blobs/{hash}"),
                            whole.as_bytes(),
                        )
                        .await
                    {
                        tracing::warn!(session = %id, code = %r.code, error = %r.message, "a large row's blob was not kept; trying again");
                        return Ok(Step::Waiting);
                    }
                    (with_whole(&p.body, &hash), vec![hash])
                }
                None => (p.body.clone(), Vec::new()),
            };
            entries.push(json!({
                "seq": p.seq, "kind": p.kind, "key": p.key,
                "hash": sha256_hex(body.as_bytes()), "body": body, "blobs": blobs,
            }));
        }
        let body = json!({ "epoch": epoch, "fork": fork, "entries": entries });
        match self
            .post(&format!("/node/sessions/{id}/entries"), &body)
            .await
        {
            Ok(_) => {
                call(via, json!({ "op": "ack", "session": kernel, "seq": last })).await?;
                note(id, state.assigned, last);
                Ok(if last < state.assigned {
                    Step::Waiting
                } else {
                    Step::Idle
                })
            }
            Err(r) if r.code == "gap" => {
                let expected = expected_of(&r.message)
                    .ok_or_else(|| format!("a gap without expected=N: {}", r.message))?;
                tracing::debug!(session = %id, expected, "Cloud asked to resend");
                call(
                    via,
                    json!({ "op": "resend_from", "session": kernel, "expected": expected }),
                )
                .await?;
                Ok(Step::Waiting)
            }
            Err(r) if r.code == "stale_epoch" => {
                tracing::warn!(session = %id, why = %r.message, "the Cloud lease is lost: this machine's writes are kept as a fork");
                self.fork(t, via).await?;
                Ok(Step::Waiting)
            }
            // Cloud holds other content under these numbers: this machine
            // lost rows Cloud has (a power loss under `synchronous=NORMAL`)
            // and numbered new ones the same. Its rows are kept as its fork,
            // as after a lost lease, never retried forever nor dropped.
            Err(r) if r.code == "hash_mismatch" => {
                tracing::warn!(session = %id, why = %r.message, "Cloud holds other rows under these numbers (this machine lost writes it had pushed): its writes are kept as a fork");
                self.fork(t, via).await?;
                Ok(Step::Waiting)
            }
            Err(r) if r.status == 410 => self.gone(t, via).await,
            Err(r) => {
                // A batch over Cloud's cap (set lower than the default) is
                // retried every tick: say so once, where the person looks.
                if r.status == 413 && self.stuck.insert(id.clone()) {
                    // It will not pass on a retry: say so where the person looks.
                    tracing::warn!(session = %id, code = %r.code, error = %r.message, "Cloud refuses this session's next entry: its replication is stuck until that is fixed");
                } else {
                    tracing::debug!(session = %id, code = %r.code, error = %r.message, "push failed; trying again");
                }
                Ok(Step::Waiting)
            }
        }
    }

    async fn fork(&mut self, t: &Tracked, via: &Via) -> Result<(), String> {
        self.renew.remove(&t.remote);
        call(via, json!({ "op": "fork", "session": t.kernel }))
            .await
            .map(|_| ())
    }

    async fn gone(&mut self, t: &Tracked, via: &Via) -> Result<Step, String> {
        tracing::info!(session = %t.remote, "deleted in Cloud: no longer replicated");
        call(via, json!({ "op": "gone", "session": t.kernel })).await?;
        Ok(Step::Gone)
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The container sessions whose store the node can read: each one's own
/// state mount (`container-state/<id>/sessions.db`), once its `serve` named
/// the session inside.
fn containers(dir: &Path) -> Vec<Tracked> {
    use crate::cmd::node_sessions::{CONTAINER_SESSIONS, CONTAINER_STATE, Remembered};
    let rows: Vec<Remembered> = std::fs::read_to_string(dir.join(CONTAINER_SESSIONS))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    rows.into_iter()
        .filter_map(|r| {
            let db = dir.join(CONTAINER_STATE).join(&r.id).join("sessions.db");
            Some(Tracked {
                kernel: r.inner?,
                remote: r.id,
                db,
            })
            .filter(|t| t.db.exists())
        })
        .collect()
}

/// The sessions to replicate: those the node holds now, host and container,
/// and those it held and has not finished pushing.
fn tracked(dir: &Path) -> Vec<Tracked> {
    let mut all: Vec<Tracked> = std::fs::read_to_string(dir.join(TRACKED))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let held = crate::cmd::node_sessions::HostLedger::read(
        &dir.join(crate::cmd::node_sessions::HOST_SESSIONS),
    );
    for r in held {
        let db = r.store.join("sessions.db");
        if !all.iter().any(|t| t.remote == r.id) && db.exists() {
            all.push(Tracked {
                remote: r.id,
                kernel: r.kernel,
                db,
            });
        }
    }
    for t in containers(dir).into_iter().chain(live_pods(dir)) {
        if !all.iter().any(|a| a.remote == t.remote) {
            all.push(t);
        }
    }
    all
}

/// The pod sessions whose `serve` is up: replicated over the bridge, a copy
/// of their store on this machine or not.
fn live_pods(dir: &Path) -> Vec<Tracked> {
    use crate::cmd::node_sessions::CONTAINER_STATE;
    crate::cmd::node_sessions::live_pods()
        .into_iter()
        .map(|(remote, kernel)| Tracked {
            db: dir.join(CONTAINER_STATE).join(&remote).join("sessions.db"),
            remote,
            kernel,
        })
        .collect()
}

/// Where `t`'s outbox is this tick: `None` to wait, `Some(None)` to stop
/// tracking it.
fn via_of(t: &Tracked, dir: &Path) -> Option<Option<Via>> {
    use crate::cmd::node_sessions::{CONTAINER_STATE, POD_ENDED, PodStore, pod_store, runs_pods};
    match pod_store(&t.remote) {
        Some(PodStore::Live(link)) => Some(Some(Via::Bridge(link))),
        Some(PodStore::Copy) => Some(Some(Via::File(t.db.clone()))),
        Some(PodStore::Wait) => None,
        // An ended pod session: its store copied off the volume at the end is
        // the latest (`Boxed::save_pod_state`); any other copy is older than
        // what reached Cloud.
        None if runs_pods() && t.db.starts_with(dir.join(CONTAINER_STATE)) => Some(
            t.db.with_file_name(POD_ENDED)
                .exists()
                .then(|| Via::File(t.db.clone())),
        ),
        None => Some(Some(Via::File(t.db.clone()))),
    }
}

fn save(dir: &Path, rows: &[Tracked]) {
    if let Ok(text) = serde_json::to_string_pretty(rows) {
        let tmp = dir.join(format!("{TRACKED}.tmp"));
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join(TRACKED));
        }
    }
}

/// Run the replication for a joined node until the task is aborted.
pub fn spawn(
    cloud_url: &str,
    token: Arc<Mutex<String>>,
    dir: PathBuf,
) -> tokio::task::JoinHandle<()> {
    let mut sync = Sync::new(cloud_url, token);
    tokio::spawn(async move {
        let mut saved: Option<Vec<Tracked>> = None;
        loop {
            let held: HashSet<String> = crate::cmd::node_sessions::HostLedger::read(
                &dir.join(crate::cmd::node_sessions::HOST_SESSIONS),
            )
            .into_iter()
            .map(|r| r.id)
            .chain(containers(&dir).into_iter().map(|t| t.remote))
            .chain(live_pods(&dir).into_iter().map(|t| t.remote))
            .collect();
            let mut keep = Vec::new();
            for t in tracked(&dir) {
                let via = match via_of(&t, &dir) {
                    Some(Some(via)) => via,
                    Some(None) => continue,
                    None => {
                        keep.push(t);
                        continue;
                    }
                };
                match sync.step_via(&t, &via).await {
                    // A session the node let go of stays tracked until it is all in Cloud.
                    Ok(Step::Idle) if !held.contains(&t.remote) => {}
                    Ok(Step::Gone) => {}
                    Ok(_) => keep.push(t),
                    Err(e) => {
                        tracing::debug!(session = %t.remote, error = %e, "replication step failed");
                        if t.db.exists() {
                            keep.push(t);
                        }
                    }
                }
            }
            if saved.as_ref() != Some(&keep) {
                save(&dir, &keep);
                saved = Some(keep);
            }
            tokio::time::sleep(TICK).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::{Path as UrlPath, State};
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::routing::post;
    use orrery_harness::session_store::LocalStore;
    use orrery_session::SessionStore;
    use orrery_session::turn::{NewTurn, TurnKind};

    #[tokio::test]
    async fn a_container_sessions_store_in_its_state_mount_is_replicated_too() {
        let (url, cloud) = control_plane().await;
        let node = tempfile::tempdir().unwrap();
        let mount = node
            .path()
            .join(crate::cmd::node_sessions::CONTAINER_STATE)
            .join("box-1");
        std::fs::create_dir_all(&mount).unwrap();
        // What the `serve` inside wrote, under the id it gave the session.
        let (store, inner, lease) = session(&mount).await;
        store
            .append(&lease, user("from the container"))
            .await
            .unwrap();
        std::fs::write(
            node.path().join(crate::cmd::node_sessions::CONTAINER_SESSIONS),
            serde_json::to_string(&json!([
                { "id": "box-1", "inner": inner.kernel, "prepared": { "workspace": "/w", "source": null, "repo": null, "made": false } },
                { "id": "box-2", "inner": null, "prepared": { "workspace": "/w", "source": null, "repo": null, "made": false } },
            ]))
            .unwrap(),
        )
        .unwrap();
        let found = tracked(node.path());
        assert_eq!(
            found.len(),
            1,
            "a session not named inside yet waits: {found:?}"
        );
        assert_eq!(
            (found[0].remote.as_str(), &found[0].db),
            ("box-1", &mount.join("sessions.db"))
        );
        let mut sync = Sync::new(&url, token("A"));
        drain(&mut sync, &found[0]).await;
        assert!(
            cloud
                .lock()
                .unwrap()
                .log
                .iter()
                .any(|e| e.3.contains("from the container"))
        );
    }

    /// A pod session's store is on its volume (decision 0064): its log
    /// reaches Cloud turn by turn over the bridge, numbered in its own store;
    /// only the bridge may drive it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_pod_sessions_store_replicates_over_its_bridge() {
        let (url, cloud) = control_plane().await;
        let pod = tempfile::tempdir().unwrap();
        let (store, t, lease) = session(pod.path()).await;
        let t = Tracked {
            remote: "pod-session-1".into(),
            // Not on this machine: only the bridge reaches it.
            db: PathBuf::from("/nowhere/sessions.db"),
            ..t
        };
        store.append(&lease, user("from the pod")).await.unwrap();
        let inner = crate::cmd::node_sessions::inner_serve::Inner {
            hub: orrery_transport::Hub::new("inner-1"),
            ops: Some(Arc::new(crate::cmd::serve::InnerBridge {
                db: pod.path().join("sessions.db"),
                home: pod.path().join("home"),
                cache: pod.path().join("cache"),
            })),
            work: None,
        };
        let at = inner.serve("s3cret").await;
        // A stranger is not even let in (G80): only the node's bridge connects.
        let Err(refused) = orrery_transport::listener::ws::connect(
            &format!("ws://{at}{}", orrery_transport::listener::ws::PATH),
            orrery_transport::frame::Hello {
                bridge: Some("guess".to_owned()),
                ..orrery_transport::frame::Hello::default()
            },
            None,
        )
        .await
        else {
            panic!("a wrong secret got in");
        };
        assert!(
            refused.to_string().contains("only that node's bridge"),
            "{refused}"
        );

        let via = Via::Bridge(crate::cmd::node_sessions::inner_serve::connect(at, "s3cret").await);
        let mut sync = Sync::new(&url, token("A"));
        let mut idle = false;
        for _ in 0..20 {
            if sync.step_via(&t, &via).await.unwrap() == Step::Idle {
                idle = true;
                break;
            }
        }
        assert!(idle, "the outbox never drained");
        assert!(
            cloud
                .lock()
                .unwrap()
                .log
                .iter()
                .any(|e| e.3.contains("from the pod"))
        );
        // The next turn follows, numbered after the first, in the pod's own store.
        store.append(&lease, user("and the next")).await.unwrap();
        assert_eq!(sync.step_via(&t, &via).await.unwrap(), Step::Idle);
        let log = cloud.lock().unwrap().log.clone();
        assert!(log.iter().any(|e| e.3.contains("and the next")));
        let seqs: Vec<i64> = log.iter().map(|e| e.1).collect();
        assert_eq!(
            seqs,
            (1..=i64::try_from(seqs.len()).unwrap()).collect::<Vec<_>>()
        );
        let o = Outbox::open(&pod.path().join("sessions.db")).unwrap();
        let st = o.state(&t.kernel).unwrap().unwrap();
        assert_eq!((st.acked, st.epoch.is_some()), (st.assigned, true));
    }

    #[test]
    fn a_gap_names_where_to_resend_from() {
        assert_eq!(expected_of("expected=42: resend from entry 42"), Some(42));
        assert_eq!(expected_of("nothing here"), None);
    }

    /// The control plane's side of the contract (`cloud/server`
    /// `routes/sessions.rs`), in memory. The bearer is the machine.
    #[derive(Default)]
    struct Mock {
        /// (machine, epoch)
        holder: Option<(String, i64)>,
        /// (epoch, seq, kind, body)
        log: Vec<(i64, i64, String, String)>,
        /// (machine, epoch, seq, body)
        forks: Vec<(String, i64, i64, String)>,
        leases: Vec<Value>,
        /// hash -> bytes
        blobs: std::collections::HashMap<String, Vec<u8>>,
    }
    type Shared = Arc<Mutex<Mock>>;

    fn machine(h: &HeaderMap) -> String {
        h.get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .trim_start_matches("Bearer ")
            .to_owned()
    }

    fn refuse(code: &str, message: String) -> Response {
        (
            StatusCode::CONFLICT,
            axum::Json(json!({ "error": code, "message": message })),
        )
            .into_response()
    }

    async fn lease(
        State(m): State<Shared>,
        h: HeaderMap,
        UrlPath(_): UrlPath<String>,
        axum::Json(b): axum::Json<Value>,
    ) -> Response {
        let me = machine(&h);
        let mut m = m.lock().unwrap();
        m.leases.push(b.clone());
        let epoch = match m.holder.clone() {
            None => 1,
            Some((who, e)) if who == me && b["epoch"].as_i64() == Some(e) => {
                e + i64::from(b["restart"] == true)
            }
            Some((who, e)) if who == me => e + 1,
            Some((_, e)) => return refuse("stale_epoch", format!("held at epoch {e}")),
        };
        m.holder = Some((me, epoch));
        let next = m.log.len() + 1;
        axum::Json(json!({ "epoch": epoch, "next_seq": next })).into_response()
    }

    async fn entries(
        State(m): State<Shared>,
        h: HeaderMap,
        UrlPath(_): UrlPath<String>,
        axum::Json(b): axum::Json<Value>,
    ) -> Response {
        let me = machine(&h);
        let mut m = m.lock().unwrap();
        let epoch = b["epoch"].as_i64().unwrap();
        let fork = b["fork"] == true;
        if !fork && m.holder != Some((me.clone(), epoch)) {
            return refuse("stale_epoch", "another machine holds it".into());
        }
        for e in b["entries"].as_array().unwrap() {
            for h in e["blobs"].as_array().into_iter().flatten() {
                if !m.blobs.contains_key(h.as_str().unwrap()) {
                    return refuse("missing_blob", format!("{h}: PUT it first"));
                }
            }
            let (seq, body) = (
                e["seq"].as_i64().unwrap(),
                e["body"].as_str().unwrap().to_owned(),
            );
            assert_eq!(
                e["hash"],
                json!(sha256_hex(body.as_bytes())),
                "the hash is the body's"
            );
            if fork {
                let have = m
                    .forks
                    .iter()
                    .filter(|f| f.0 == me && f.1 == epoch)
                    .map(|f| f.2)
                    .max();
                match have {
                    Some(h) if seq <= h => {}
                    Some(h) if seq > h + 1 => return refuse("gap", format!("expected={}", h + 1)),
                    _ => m.forks.push((me.clone(), epoch, seq, body)),
                }
                continue;
            }
            let expected = m.log.len() as i64 + 1;
            if seq < expected {
                if m.log[(seq - 1) as usize].3 != body {
                    return refuse(
                        "hash_mismatch",
                        format!("entry {seq} is stored with other content"),
                    );
                }
                continue;
            }
            if seq > expected {
                return refuse(
                    "gap",
                    format!("expected={expected}: resend from entry {expected}"),
                );
            }
            m.log
                .push((epoch, seq, e["kind"].as_str().unwrap().to_owned(), body));
        }
        axum::Json(json!({ "next_seq": m.log.len() + 1 })).into_response()
    }

    async fn blob(
        State(m): State<Shared>,
        UrlPath((_, hash)): UrlPath<(String, String)>,
        bytes: axum::body::Bytes,
    ) -> Response {
        assert_eq!(sha256_hex(&bytes), hash, "the path names the bytes' hash");
        m.lock().unwrap().blobs.insert(hash, bytes.to_vec());
        StatusCode::NO_CONTENT.into_response()
    }

    async fn control_plane() -> (String, Shared) {
        let shared: Shared = Arc::default();
        let app = axum::Router::new()
            .route("/api/v1/node/sessions/:id/lease", post(lease))
            .route("/api/v1/node/sessions/:id/entries", post(entries))
            .route(
                "/api/v1/node/sessions/:id/blobs/:hash",
                axum::routing::put(blob),
            )
            // As the real server: axum's own 2 MiB cut is off (a large row's blob).
            .layer(axum::extract::DefaultBodyLimit::disable())
            .with_state(Arc::clone(&shared));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (url, shared)
    }

    fn user(text: &str) -> NewTurn {
        NewTurn::new(TurnKind::User {
            by: orrery_proto::Origin::Person,
            input: orrery_proto::UserInput::text(text),
        })
    }

    async fn session(dir: &Path) -> (LocalStore, Tracked, orrery_session::BranchLease) {
        let db = dir.join("sessions.db");
        let store = LocalStore::open(&db).unwrap();
        let id = store.create("/ws", "default").await.unwrap();
        let root = store.open(id).await.unwrap().root;
        let lease = store.lease(root).await.unwrap();
        let t = Tracked {
            remote: "node-session-1".into(),
            kernel: id.to_string(),
            db,
        };
        (store, t, lease)
    }

    async fn drain(sync: &mut Sync, t: &Tracked) {
        for _ in 0..20 {
            if sync.step(t).await.unwrap() == Step::Idle {
                return;
            }
        }
        panic!("the outbox never drained");
    }

    fn token(machine: &str) -> Arc<Mutex<String>> {
        Arc::new(Mutex::new(machine.to_owned()))
    }

    #[tokio::test]
    async fn the_outbox_pushes_in_order_resends_from_expected_and_survives_a_restart() {
        let (url, cloud) = control_plane().await;
        let dir = tempfile::tempdir().unwrap();
        let (store, t, lease) = session(dir.path()).await;
        // Its own id: the backlog is per process, and the tests share one.
        let t = Tracked {
            remote: "node-session-backlog".into(),
            ..t
        };
        store.append(&lease, user("one")).await.unwrap();
        store.append(&lease, user("two")).await.unwrap();

        let mut a = Sync::new(&url, token("A"));
        drain(&mut a, &t).await;
        assert_eq!(
            unsynced(&t.remote),
            Some(0),
            "the heartbeat says all of it is in Cloud"
        );
        let n = cloud.lock().unwrap().log.len();
        assert!(n >= 3, "the branch and both turns: {n}");
        assert!(
            cloud
                .lock()
                .unwrap()
                .log
                .iter()
                .any(|e| e.2 == "turn" && e.3.contains("two"))
        );

        // Cloud lost the last two (a restored backup): the next push is a
        // gap, and the node resends from what Cloud expects.
        cloud.lock().unwrap().log.truncate(n - 2);
        store.append(&lease, user("three")).await.unwrap();
        drain(&mut a, &t).await;
        let log = cloud.lock().unwrap().log.clone();
        assert_eq!(
            log.iter().map(|e| e.1).collect::<Vec<_>>(),
            (1..=log.len() as i64).collect::<Vec<_>>()
        );
        assert!(log.iter().any(|e| e.3.contains("three")));

        // The node restarts: a new process, the same file. The lease moves to
        // epoch 2 and the log carries on where it was.
        drop(a);
        store.append(&lease, user("four")).await.unwrap();
        let mut again = Sync::new(&url, token("A"));
        drain(&mut again, &t).await;
        let m = cloud.lock().unwrap();
        assert_eq!(m.leases.last().unwrap()["restart"], true);
        assert_eq!(m.holder, Some(("A".into(), 2)));
        let four = m.log.iter().find(|e| e.3.contains("four")).unwrap();
        assert_eq!(four.0, 2, "written under the new epoch");
        assert_eq!(
            m.log
                .iter()
                .filter(|e| e.2 == "turn" && e.3.contains("\"one\""))
                .count(),
            1,
            "nothing twice"
        );
    }

    #[tokio::test]
    async fn a_lost_lease_keeps_this_machines_writes_as_a_fork() {
        let (url, cloud) = control_plane().await;
        let dir = tempfile::tempdir().unwrap();
        let (store, t, lease) = session(dir.path()).await;
        store.append(&lease, user("shared")).await.unwrap();
        let mut a = Sync::new(&url, token("A"));
        drain(&mut a, &t).await;
        let synced = cloud.lock().unwrap().log.len();

        // A was away past its TTL and B took the session.
        cloud.lock().unwrap().holder = Some(("B".into(), 2));
        store.append(&lease, user("offline work")).await.unwrap();
        drain(&mut a, &t).await;
        store
            .append(&lease, user("more offline work"))
            .await
            .unwrap();
        drain(&mut a, &t).await;

        let m = cloud.lock().unwrap();
        assert_eq!(m.log.len(), synced, "nothing merged into B's log");
        assert!(
            m.forks.iter().all(|f| f.0 == "A" && f.1 == 1),
            "{:?}",
            m.forks
        );
        assert_eq!(
            m.forks[0].2,
            synced as i64 + 1,
            "the fork starts after what was confirmed"
        );
        assert!(m.forks.iter().any(|f| f.3.contains("offline work")));
        assert!(
            m.forks.iter().any(|f| f.3.contains("more offline work")),
            "later writes join the fork"
        );
        let state = Outbox::open(&t.db)
            .unwrap()
            .state(&t.kernel)
            .unwrap()
            .unwrap();
        assert_eq!(state.fork_from, Some(synced as i64 + 1));
    }

    /// G67: a machine that lost power forgot rows Cloud has, then wrote
    /// others under the same numbers. Cloud refuses them (`hash_mismatch`);
    /// they go to this machine's fork, nothing merged, nothing lost.
    #[tokio::test]
    async fn rows_renumbered_after_a_power_loss_are_kept_as_a_fork() {
        let (url, cloud) = control_plane().await;
        let dir = tempfile::tempdir().unwrap();
        let (store, t, lease) = session(dir.path()).await;
        store.append(&lease, user("before")).await.unwrap();
        let mut a = Sync::new(&url, token("A"));
        drain(&mut a, &t).await;
        // What Cloud kept from before the loss, under the numbers this
        // machine is about to use again.
        let lost = {
            let mut m = cloud.lock().unwrap();
            let epoch = m.holder.clone().unwrap().1;
            let next = m.log.len() as i64 + 1;
            m.log
                .push((epoch, next, "turn".into(), "{\"lost\":true}".into()));
            m.log.len()
        };
        store.append(&lease, user("after the loss")).await.unwrap();
        drain(&mut a, &t).await;
        drain(&mut a, &t).await;

        let m = cloud.lock().unwrap();
        assert_eq!(m.log.len(), lost, "nothing merged over Cloud's rows");
        assert!(
            m.forks
                .iter()
                .any(|f| f.0 == "A" && f.3.contains("after the loss")),
            "kept as A's fork: {:?}",
            m.forks
        );
    }

    /// G33: a row over what one push takes goes whole as a blob first, and
    /// its entry, shortened, names it; the rows after it follow.
    #[tokio::test]
    async fn a_row_too_big_for_a_push_goes_whole_as_a_blob_its_entry_names() {
        let (url, cloud) = control_plane().await;
        let dir = tempfile::tempdir().unwrap();
        let (store, t, lease) = session(dir.path()).await;
        let huge = "y".repeat(orrery_harness::session_store::outbox::MAX_ROW_BYTES + 1024);
        store.append(&lease, user(&huge)).await.unwrap();
        store.append(&lease, user("after it")).await.unwrap();
        let mut a = Sync::new(&url, token("A"));
        drain(&mut a, &t).await;
        let m = cloud.lock().unwrap();
        let named: Vec<&(i64, i64, String, String)> = m
            .log
            .iter()
            .filter(|e| e.3.contains("whole_blob"))
            .collect();
        assert_eq!(named.len(), 1, "one shortened row");
        let v: Value = serde_json::from_str(&named[0].3).unwrap();
        let whole = &m.blobs[v["whole_blob"].as_str().unwrap()];
        assert!(whole.len() > huge.len(), "the blob holds it whole");
        assert!(named[0].3.len() <= orrery_harness::session_store::outbox::MAX_ROW_BYTES + 100);
        assert!(
            m.log.iter().any(|e| e.3.contains("after it")),
            "the rows after it follow"
        );
    }
}
