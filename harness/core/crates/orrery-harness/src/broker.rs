//! The join between the extension-facing facade and the real broker.
//!
//! An extension holds an [`Arc<dyn BrokerFacade>`](orrery_ext_api::BrokerFacade)
//! and nothing else. Behind it, every call goes:
//!
//! ```text
//! builtin.read ─> PolicyBroker ─> PolicyEngine::check ─> CapabilityToken
//!                              ─> LocalBroker::read ─> redeem ─> the file
//! ```
//!
//! The token is the enforcement point. Not the rule that matched, not the
//! pattern in the manifest: the broker redeems a token minted for one aspect
//! over one resolved target, and a mismatch is a refusal.
//!
//! # Two things it does, that it once could not
//!
//! - **It knows which call it is serving.** `ExtensionTable` asks this type,
//!   as a [`BrokerSource`], for a facade per dispatch, so
//!   [`PolicyBroker::for_call`] ties every token it mints to that call's id and
//!   to the token that stops it. `TokenLedger::revoke_call` therefore reaches a
//!   tool call that is still running, which is the whole point of revocation.
//! - **It lists directories.** [`BrokerFacade::list`] is how a tool discovers
//!   names, so a walk no longer has to reach around the broker with
//!   `std::fs::read_dir` — and a path this call may not read is not named in
//!   the answer.
//!
//! A listing mints no token. It hands back no bytes and no handle: what it
//! answers is which names this call would be allowed to read, and the read
//! itself is checked and redeemed when it happens.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use futures_util::StreamExt as _;
use orrery_broker::{Broker, LocalBroker, SpawnSpec};
use orrery_ext_api::creds::CredStore;
use orrery_ext_api::{
    BrokerError, BrokerFacade, BrokerResult, BrokerSource, ByteStream, CheckAction, CheckVerdict,
    CredUse, FetchStream, ListEntry, ListRequest, Listing, NetRequest, NetResponse, ReadChunk,
    ReadRequest, SpawnOutput, SpawnRequest, WriteRequest,
};
use orrery_kernel::CallRevoker;
use orrery_policy::{CapabilityToken, Decision, PendingCall, PolicyEngine, TokenLedger, Verdict};
use orrery_proto::{AgentScope, CallId, CancelReason, Subject};
use orrery_tools::ToolBudget;
use tokio_util::sync::CancellationToken;

/// How many bytes go out at a time, and therefore how often a cancelled write
/// notices.
const WRITE_CHUNK: usize = 64 * 1024;

/// Who made each recent tool call, so an effect a tool asks for through the
/// broker can name the sub-agent that started it (plan 37 task 6).
///
/// The registry's gate notes the caller as the call is checked; the broker
/// facade for that call reads it back when a rule asks. Bounded: only the
/// most recent calls matter, because an ask is put while its call runs.
#[derive(Debug, Default)]
pub struct CallOrigins {
    recent: parking_lot::Mutex<std::collections::VecDeque<(CallId, Origin)>>,
}

/// Who made one call: the subject, its scope, and the extension whose tool ran.
#[derive(Clone, Debug)]
pub struct Origin {
    /// The caller.
    pub subject: Subject,
    /// The caller's scope, when the gate saw it.
    pub scope: Option<AgentScope>,
    /// The extension the called tool belongs to.
    pub ext: Option<orrery_proto::ExtId>,
}

/// Whom one call is checked as (see `PolicyBroker::caller`).
struct Caller {
    subject: Subject,
    scope: AgentScope,
    /// Who the person is told is asking, when it is not the broker's own.
    asked_by: Option<Subject>,
    /// An `ext:<id>` deny that matched the called tool's extension.
    denied: Option<BrokerError>,
}

impl CallOrigins {
    const KEPT: usize = 256;

    /// Remember who made a call.
    pub fn note(&self, call: CallId, subject: &Subject) {
        self.note_origin(
            call,
            Origin {
                subject: subject.clone(),
                scope: None,
                ext: None,
            },
        );
    }

    /// Remember who made a call, with their scope and the tool's extension.
    pub fn note_origin(&self, call: CallId, origin: Origin) {
        let mut recent = self.recent.lock();
        if recent.len() >= Self::KEPT {
            recent.pop_front();
        }
        recent.push_back((call, origin));
    }

    /// Who made a call, if it is still remembered.
    #[must_use]
    pub fn of(&self, call: CallId) -> Option<Subject> {
        self.origin(call).map(|o| o.subject)
    }

    /// The whole origin of a call, if it is still remembered.
    #[must_use]
    pub fn origin(&self, call: CallId) -> Option<Origin> {
        self.recent
            .lock()
            .iter()
            .rev()
            .find(|(c, _)| *c == call)
            .map(|(_, o)| o.clone())
    }
}

/// A [`BrokerFacade`] that asks the policy engine first.
pub struct PolicyBroker {
    engine: Arc<PolicyEngine>,
    broker: Arc<LocalBroker>,
    workspace: PathBuf,
    subject: Subject,
    scope: AgentScope,
    budget: ToolBudget,
    call: Option<CallId>,
    cancel: Option<CancellationToken>,
    /// The most bytes any one read has pulled from a file.
    ///
    /// Shared across [`PolicyBroker::for_call`] copies, because it is a property
    /// of the session's reads and not of one call's. It exists because "the
    /// ceiling bounds **peak** memory" is the claim worth checking, and a
    /// result-sized assertion would pass for an implementation that buffered
    /// the whole file and then truncated it.
    peak_pull: Arc<AtomicU64>,
    /// Who made each recent call, for naming who an ask is for.
    origins: Arc<CallOrigins>,
    /// Where the host resolves a credential a `fetch_stream` names. The host
    /// reads it; the extension never does (decision 0066 open question 1, (b)).
    secrets: Arc<parking_lot::RwLock<Option<Arc<dyn CredStore>>>>,
    /// One OAuth renewal at a time: two calls renewing at once must not spend
    /// a refresh token twice.
    renewing: Arc<tokio::sync::Mutex<()>>,
    /// What the one request this copy is for is granted outside the rules
    /// (`BrokerFacade::with_granted`); nothing for every other copy.
    granted: orrery_ext_api::Granted,
    /// The answers about where a key may go, shared by every copy.
    endpoints: Arc<Endpoints>,
    /// The extension asking outside any call (`BrokerFacade::for_ext`): its
    /// `ext:<id>` denies apply when no call names one.
    ext: Option<orrery_proto::ExtId>,
}

/// What this session was told about sending a key to an endpoint its manifest
/// does not name (decision 0112). The lasting answers live in the trust store.
#[derive(Debug, Default)]
struct Endpoints {
    /// `allow once` and `deny`: good until the session ends.
    answered: parking_lot::Mutex<std::collections::HashMap<String, bool>>,
    /// One question at a time: two requests to one origin must not ask twice.
    asking: tokio::sync::Mutex<()>,
}

/// What a refusal says: how to send the key there after all.
fn endpoint_refused(origin: &str, cred: &str, why: &str) -> BrokerError {
    BrokerError::Denied {
        rule: orrery_policy::no_rule(),
        reason: format!(
            "`{cred}` was not sent to {origin}: {why}. To allow it: `orrery trust endpoint {origin}`"
        ),
    }
}

impl std::fmt::Debug for PolicyBroker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PolicyBroker")
            .field("workspace", &self.workspace)
            .field("subject", &self.subject)
            .field("call", &self.call)
            .finish_non_exhaustive()
    }
}

impl PolicyBroker {
    /// A broker for one session.
    #[must_use]
    pub fn new(
        engine: Arc<PolicyEngine>,
        broker: Arc<LocalBroker>,
        workspace: impl Into<PathBuf>,
        subject: Subject,
        scope: AgentScope,
        budget: ToolBudget,
    ) -> Arc<Self> {
        Arc::new(Self {
            engine,
            broker,
            workspace: workspace.into(),
            subject,
            scope,
            budget,
            call: None,
            cancel: None,
            peak_pull: Arc::new(AtomicU64::new(0)),
            origins: Arc::new(CallOrigins::default()),
            secrets: Arc::default(),
            renewing: Arc::default(),
            granted: orrery_ext_api::Granted::default(),
            endpoints: Arc::default(),
            ext: None,
        })
    }

    /// Resolve the credentials a `fetch_stream` names from `store`. Without
    /// one, a signed request is refused by name.
    pub fn set_secrets(&self, store: Arc<dyn CredStore>) {
        *self.secrets.write() = Some(store);
    }

    /// A credential's value, for the request it signs and nothing else.
    ///
    /// A stored OAuth record (`{access, refresh, expires_ms, issuer}`) signs
    /// with its `access`, renewed here first when less than five minutes are
    /// left: at the endpoint and for the client the record names, never one an
    /// extension names, and under the same `net` grant as any other request.
    async fn secret(&self, name: &str) -> BrokerResult<String> {
        let store = self.secrets.read().clone().ok_or_else(|| BrokerError::Io {
            message: format!("this host holds no credentials, so `{name}` cannot sign a request"),
        })?;
        let value = stored(&*store, name).await?;
        let Ok(record) = serde_json::from_str::<orrery_oauth::TokenRecord>(&value) else {
            return Ok(value);
        };
        if !orrery_oauth::due(&record, now_ms()) {
            return Ok(record.access);
        }
        let _one = self.renewing.lock().await;
        // Another call may have renewed it while this one waited.
        let record =
            serde_json::from_str::<orrery_oauth::TokenRecord>(&stored(&*store, name).await?)
                .map_err(io)?;
        let now = now_ms();
        if !orrery_oauth::due(&record, now) {
            return Ok(record.access);
        }
        let renewal = match orrery_oauth::renewal(&record, name) {
            Ok(renewal) => renewal,
            // Not renewable, but not expired yet either.
            Err(_) if record.expires_ms > now => return Ok(record.access),
            Err(e) => return Err(io(e)),
        };
        let host = orrery_broker::NetRequest::get(renewal.url.clone()).host();
        let net = self.allow(PendingCall::net(host)).await?;
        let slot = orrery_broker::RequestSlot::new(renewal.url);
        slot.set_method("POST");
        slot.set_header("accept", "application/json");
        slot.set_header("content-type", renewal.content_type);
        slot.set_body(renewal.body);
        let answer = self
            .broker
            .net_stream(net, orrery_broker::NetRequest::Prepared(slot))
            .await
            .map_err(io)?;
        let mut body = Vec::new();
        let mut chunks = answer.body;
        while let Some(chunk) = chunks.next().await {
            body.extend_from_slice(&chunk.map_err(io)?);
            if body.len() > TOKEN_ANSWER_MAX {
                return Err(io(format!(
                    "the token endpoint for `{name}` answered more than a token"
                )));
            }
        }
        let renewed = match orrery_oauth::renewed(
            &record,
            answer.status,
            &String::from_utf8_lossy(&body),
            now_ms(),
        ) {
            Ok(renewed) => renewed,
            Err(e) => {
                // Another `orrery` may have renewed first and spent this
                // refresh token: its answer is in the store.
                if let Ok(now) =
                    serde_json::from_str::<orrery_oauth::TokenRecord>(&stored(&*store, name).await?)
                    && now.access != record.access
                    && !orrery_oauth::due(&now, now_ms())
                {
                    return Ok(now.access);
                }
                return Err(io(e));
            }
        };
        store.put(name, &renewed.to_json().map_err(io)?).await?;
        Ok(renewed.access)
    }

    /// Who made each recent call. The registry's gate fills it.
    #[must_use]
    pub fn origins(&self) -> &Arc<CallOrigins> {
        &self.origins
    }

    /// The most bytes any one read pulled from its source.
    #[must_use]
    pub fn peak_pulled(&self) -> u64 {
        self.peak_pull.load(Ordering::SeqCst)
    }

    /// The same broker, tied to one call.
    ///
    /// Tokens it mints are revoked when that call is, and a cancelled call's
    /// next write is refused rather than committed.
    #[must_use]
    pub fn for_call(&self, call: CallId, cancel: CancellationToken) -> Arc<Self> {
        Arc::new(Self {
            engine: self.engine.clone(),
            broker: self.broker.clone(),
            workspace: self.workspace.clone(),
            subject: self.subject.clone(),
            scope: self.scope.clone(),
            budget: self.budget,
            call: Some(call),
            cancel: Some(cancel),
            peak_pull: Arc::clone(&self.peak_pull),
            origins: Arc::clone(&self.origins),
            secrets: Arc::clone(&self.secrets),
            renewing: Arc::clone(&self.renewing),
            granted: orrery_ext_api::Granted::default(),
            endpoints: Arc::clone(&self.endpoints),
            ext: self.ext.clone(),
        })
    }

    /// Resolve a path the way the policy engine will.
    ///
    /// A tool says `Cargo.toml` and means "in the workspace". Opening it
    /// relative to the process's current directory would check one path and open
    /// another, which is the shape of every sandbox escape ever written.
    fn resolve(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.workspace.join(path)
        }
    }

    /// Whom `call` is checked as, for a real call and a [`check`] alike.
    ///
    /// [`check`]: BrokerFacade::check
    fn caller(&self, call: &PendingCall) -> Caller {
        let origin = self.call.and_then(|id| self.origins.origin(id));
        // A sub-agent's tool asking for its effect is asked *as that
        // sub-agent*, so the person reads who wants it.
        let asked_by = origin
            .as_ref()
            .map(|o| o.subject.clone())
            .filter(|who| *who != self.subject);
        // And checked as that sub-agent, under its own rules and scope: a
        // read-only `agent:critic` must not write through the shared broker.
        let (subject, scope) = match &origin {
            Some(Origin {
                subject: who @ Subject::SubAgent(_),
                scope,
                ..
            }) => (
                who.clone(),
                scope.clone().unwrap_or_else(|| self.scope.clone()),
            ),
            _ => (self.subject.clone(), self.scope.clone()),
        };
        // An `ext:<id>` deny narrows what that extension's tool may touch,
        // whoever called it, and what it asks outside a call. Only an explicit
        // deny: an extension's declared grants are not rules, so "no rule
        // allows it" proves nothing here.
        let ext = match origin {
            Some(o) => o.ext,
            None => self.ext.clone(),
        };
        let denied = ext.and_then(|ext| {
            let explained = self.engine.explain(call, &Subject::Ext(ext));
            let reason = explained.reason;
            explained
                .rule
                .filter(|r| r.matched && r.list == orrery_policy::RuleList::Deny)
                .map(|rule| BrokerError::Denied {
                    rule: rule.id,
                    reason,
                })
        });
        Caller {
            subject,
            scope,
            asked_by,
            denied,
        }
    }

    /// A refusal no rule made that the person still cannot overrule: a network
    /// or device path, or a call outside the caller's scope that a rule would
    /// otherwise allow. Only the closed default is theirs to answer.
    fn refused_without_rule(&self, call: &PendingCall, subject: &Subject) -> bool {
        (orrery_policy::r#match::is_path_aspect(call.aspect)
            && orrery_policy::r#match::is_network_or_device(&call.target))
            || self
                .engine
                .explain(call, subject)
                .rule
                .is_some_and(|r| r.matched)
    }

    /// Ask the engine, and keep the token it mints.
    async fn allow(&self, call: PendingCall) -> BrokerResult<CapabilityToken> {
        let call = match self.call {
            Some(id) => call.in_call(id),
            None => call,
        };
        let caller = self.caller(&call);
        if let Some(denied) = caller.denied {
            return Err(denied);
        }
        let granted = match call.aspect {
            orrery_proto::Aspect::Net => self.granted.net,
            orrery_proto::Aspect::Creds => self.granted.creds,
            _ => false,
        };
        let decision = if granted {
            self.engine
                .check_granted(&call, &caller.subject, &caller.scope)
        } else {
            self.engine.check(&call, &caller.subject, &caller.scope)
        };
        match self.engine.settle_as(decision, caller.asked_by).await {
            Decision::Allow { token, .. } => Ok(token),
            Decision::Deny { rule, reason } => Err(BrokerError::Denied { rule, reason }),
            // An `ask` that reaches here has nobody to answer it: the kernel
            // turns a `Decision::Ask` into a consent frame long before a tool
            // runs, so by this point the question has been settled.
            other => Err(BrokerError::Denied {
                rule: other.rule(),
                reason: "this call needs consent, and none was given".to_owned(),
            }),
        }
    }

    /// Start a background process (decision 0027): the same check a tool's
    /// spawn gets — `spawn(<command>)` against the rules, for `subject` in
    /// `scope` — and the same containment, but no wall clock and no output
    /// ceiling: it runs until it ends or is killed, and its caller reads its
    /// output. Dropping the child ends its tree.
    ///
    /// # Errors
    ///
    /// The rules refused it, or it would not start.
    pub async fn spawn_background(
        &self,
        req: &SpawnRequest,
        subject: &Subject,
        scope: &AgentScope,
    ) -> BrokerResult<orrery_broker::Child> {
        let mut spec = SpawnSpec::new(&req.program).args(req.args.clone());
        spec.shell_line = req.shell_line;
        spec = spec.cwd(
            req.cwd
                .as_ref()
                .map_or_else(|| self.workspace.clone(), |c| self.resolve(c)),
        );
        let mut call = PendingCall::spawn(spec.command_text());
        if let Some(id) = self.call {
            call = call.in_call(id);
        }
        let token = match self.engine.check_settled(&call, subject, scope).await {
            Decision::Allow { token, .. } => token,
            Decision::Deny { rule, reason } => return Err(BrokerError::Denied { rule, reason }),
            other => {
                return Err(BrokerError::Denied {
                    rule: other.rule(),
                    reason: "this command needs consent, and none was given".to_owned(),
                });
            }
        };
        let budget = ToolBudget {
            wall_clock_ms: u64::MAX,
            output_bytes: u64::MAX,
            memory_bytes: self.budget.memory_bytes,
        };
        self.broker.spawn(token, spec, &budget).await.map_err(io)
    }

    /// What a walk needs from this broker, owned, so it can run off the
    /// async runtime.
    fn lister(&self) -> Lister {
        Lister {
            engine: self.engine.clone(),
            subject: self.subject.clone(),
            cancel: self.cancel.clone(),
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
    }
}

/// The most a token endpoint's answer may be.
const TOKEN_ANSWER_MAX: usize = 64 * 1024;

/// A stored credential, or the message that says how to store one.
async fn stored(store: &dyn CredStore, name: &str) -> BrokerResult<String> {
    store
        .get(name)
        .await?
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| BrokerError::Io {
            message: format!("no credential is stored under `{name}`: sign in with `/providers`"),
        })
}

/// Unix milliseconds.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn io(e: impl std::fmt::Display) -> BrokerError {
    BrokerError::Io {
        message: e.to_string(),
    }
}

fn cancelled() -> BrokerError {
    BrokerError::Cancelled {
        reason: CancelReason::User,
    }
}

/// How many entries a walk looks at between two checks of its token.
const WALK_CHECK_EVERY: usize = 256;

/// A directory walk, owned, so it can run on the blocking pool.
struct Lister {
    engine: Arc<PolicyEngine>,
    subject: Subject,
    cancel: Option<CancellationToken>,
}

impl Lister {
    /// Whether this call would be allowed to read this path.
    ///
    /// [`PolicyEngine::explain`] rather than [`PolicyEngine::check`] on
    /// purpose: a listing is a question, not an action, and `check` would mint
    /// a capability token per directory entry that nothing would ever redeem.
    fn may_read(&self, path: &Path) -> bool {
        let call = PendingCall::read(path.display().to_string());
        self.engine.explain(&call, &self.subject).verdict == Verdict::Allow
    }

    /// Whether anything inside this directory could be read.
    ///
    /// A directory is named in a listing when the rules reach *into* it, which
    /// `read(./src/**)` does for `src` and does not for a sibling nobody
    /// mentioned.
    fn may_read_under(&self, dir: &Path) -> bool {
        self.may_read(&dir.join("*"))
    }

    fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
    }

    fn walk(&self, root: PathBuf, recursive: bool, limit: usize) -> BrokerResult<Listing> {
        // A walk has to *look* at what it will not report — a readable file can
        // sit under a directory that is not itself readable — so looking has a
        // ceiling of its own. Without it, a glob over a drive is bounded only
        // by patience.
        let examined_cap = limit.saturating_mul(4);
        let mut examined = 0usize;
        let mut entries: Vec<ListEntry> = Vec::new();
        let mut truncated = false;
        let mut queue = vec![root];

        if self.cancelled() {
            return Err(cancelled());
        }
        'walk: while let Some(dir) = queue.pop() {
            // A directory that cannot be listed is one this call cannot see,
            // which is the same answer a denied read gives.
            let Ok(read) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in read.flatten() {
                examined += 1;
                if examined % WALK_CHECK_EVERY == 0 && self.cancelled() {
                    return Err(cancelled());
                }
                if examined > examined_cap {
                    truncated = true;
                    break 'walk;
                }
                let path = entry.path();
                let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
                if is_dir {
                    if recursive {
                        // Descended into whatever the rules allow *inside* it:
                        // a readable file under an unreadable parent is still a
                        // readable file.
                        queue.push(path.clone());
                    }
                    if !self.may_read_under(&path) {
                        continue;
                    }
                } else if !self.may_read(&path) {
                    // Omitted, not refused: a name is information too.
                    continue;
                }
                let size = if is_dir {
                    None
                } else {
                    entry.metadata().ok().map(|m| m.len())
                };
                entries.push(ListEntry { path, is_dir, size });
                if entries.len() >= limit {
                    truncated = true;
                    break 'walk;
                }
            }
        }

        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Listing { entries, truncated })
    }
}

#[async_trait]
impl BrokerFacade for PolicyBroker {
    async fn read(&self, req: ReadRequest) -> BrokerResult<ReadChunk> {
        let path = self.resolve(&req.path);
        let token = self
            .allow(PendingCall::read(path.display().to_string()))
            .await?;
        // The ceiling is applied **while** reading: `LimitedReader` never pulls
        // more than it plus one buffer, so peak memory is bounded and not just
        // the result.
        let ceiling = req.limit.min(self.budget.output_bytes).max(1);
        let budget = ToolBudget::new(self.budget.wall_clock_ms, ceiling);
        let mut reader = self.broker.read(token, &path, &budget).await.map_err(io)?;
        let counter = reader.counter();
        let (bytes, truncated) = reader.take_bytes().await.map_err(io)?;
        self.peak_pull.fetch_max(counter.pulled(), Ordering::SeqCst);
        let total = tokio::fs::metadata(&path).await.ok().map(|m| m.len());
        Ok(ReadChunk {
            bytes,
            eof: !truncated,
            total,
        })
    }

    async fn list(&self, req: ListRequest) -> BrokerResult<Listing> {
        let root = self.resolve(&req.path);
        let limit = usize::try_from(req.limit).unwrap_or(usize::MAX).max(1);
        // `read_dir` blocks, and a glob over a big tree blocks for a long
        // time: the walk runs on the blocking pool, and the stop races it. The
        // walk also looks at the token itself, so an abandoned one ends soon
        // after rather than walking on for nobody.
        let lister = self.lister();
        let walk = tokio::task::spawn_blocking(move || lister.walk(root, req.recursive, limit));
        let joined = match &self.cancel {
            Some(cancel) => tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(cancelled()),
                joined = walk => joined,
            },
            None => walk.await,
        };
        joined.map_err(io)?
    }

    async fn write(&self, req: WriteRequest) -> BrokerResult<()> {
        let path = self.resolve(&req.path);
        let token = self
            .allow(PendingCall::write(path.display().to_string()))
            .await?;
        let mut handle = self
            .broker
            .write(token, &path, req.atomic)
            .await
            .map_err(io)?;
        // Chunked, with the cancel checked between chunks. A single `write_all`
        // of a large file would be uninterruptible, and "atomic on cancel" would
        // then mean "atomic unless the file is big", which is the wrong way
        // round.
        for chunk in req.contents.chunks(WRITE_CHUNK) {
            if self.cancelled() {
                // Dropping would do this anyway; saying it out loud is what
                // makes an atomic write revert rather than half-land.
                handle.cancel().await;
                return Err(cancelled());
            }
            handle.write_all(chunk).await.map_err(io)?;
            tokio::task::yield_now().await;
        }
        if self.cancelled() {
            handle.cancel().await;
            return Err(cancelled());
        }
        handle.commit().await.map_err(io)
    }

    /// The rules' answer for this extension, from the same check a real call
    /// gets, settled by nobody: an `ask` stays `ask`, and the token an `allow`
    /// carries is dropped unredeemed. No rule at all is `ask`, not the deny a
    /// real call gets: the person decides what no rule names.
    async fn check(&self, action: CheckAction) -> BrokerResult<CheckVerdict> {
        let call = match action {
            CheckAction::Read(path) => PendingCall::read(self.resolve(&path).display().to_string()),
            CheckAction::Write(path) => {
                PendingCall::write(self.resolve(&path).display().to_string())
            }
            CheckAction::Spawn(line) => PendingCall::spawn(line),
            CheckAction::Net(host) => PendingCall::net(host),
        };
        let call = match self.call {
            Some(id) => call.in_call(id),
            None => call,
        };
        let caller = self.caller(&call);
        if let Some(BrokerError::Denied { reason, .. }) = caller.denied {
            return Ok(CheckVerdict::Deny { reason });
        }
        let verdict = match self.engine.check(&call, &caller.subject, &caller.scope) {
            Decision::Allow { .. } => CheckVerdict::Allow,
            Decision::Deny { rule, reason }
                if rule != orrery_policy::no_rule()
                    || self.refused_without_rule(&call, &caller.subject) =>
            {
                CheckVerdict::Deny { reason }
            }
            _ => CheckVerdict::Ask,
        };
        Ok(verdict)
    }

    async fn spawn(&self, req: SpawnRequest) -> BrokerResult<SpawnOutput> {
        let mut spec = SpawnSpec::new(&req.program).args(req.args.clone());
        spec.shell_line = req.shell_line;
        spec = spec.cwd(
            req.cwd
                .as_ref()
                .map_or_else(|| self.workspace.clone(), |c| self.resolve(c)),
        );
        let token = self.allow(PendingCall::spawn(spec.command_text())).await?;
        // `timeout_ms` shortens or lengthens the call's wall clock (decision
        // 0032 §3): the default is a default, not a ceiling. Esc still stops
        // the child at once through the cancel below.
        let budget = ToolBudget {
            wall_clock_ms: req
                .timeout_ms
                .filter(|ms| *ms > 0)
                .unwrap_or(self.budget.wall_clock_ms),
            output_bytes: req.output_bytes.map_or(self.budget.output_bytes, |b| {
                b.min(self.budget.output_bytes)
            }),
            memory_bytes: self.budget.memory_bytes,
        };
        let child = self.broker.spawn(token, spec, &budget).await.map_err(io)?;
        // Stopping the wait is stopping the child: dropping it ends its tree.
        let out = match &self.cancel {
            Some(cancel) => tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(cancelled()),
                out = child.wait() => out,
            },
            None => child.wait().await,
        }
        .map_err(io)?;
        Ok(SpawnOutput {
            status: out.code,
            stdout: out.stdout,
            stderr: out.stderr,
            truncated: out.truncated,
            timed_out: out.timed_out,
        })
    }

    async fn fetch(&self, req: NetRequest) -> BrokerResult<NetResponse> {
        // The streamed request, collected under the call's output ceiling.
        let mut answer = self.fetch_stream(req, None).await?;
        let mut body = Vec::new();
        while let Some(chunk) = answer.body.next().await {
            body.extend_from_slice(&chunk?);
            if body.len() as u64 >= self.budget.output_bytes {
                body.truncate(usize::try_from(self.budget.output_bytes).unwrap_or(usize::MAX));
                break;
            }
        }
        Ok(NetResponse {
            status: answer.status,
            headers: answer.headers,
            body,
        })
    }

    async fn fetch_stream(
        &self,
        req: NetRequest,
        cred: Option<CredUse>,
    ) -> BrokerResult<FetchStream> {
        let host = orrery_broker::NetRequest::get(req.url.clone()).host();
        let net = self.allow(PendingCall::net(host)).await?;
        let slot = orrery_broker::RequestSlot::new(req.url);
        slot.set_method(req.method);
        if let Some(body) = req.body {
            slot.set_body(body);
        }
        for (name, value) in req.headers {
            slot.set_header(name, value);
        }
        if let Some(cred) = cred {
            let name = cred.name().to_owned();
            let creds = self.allow(PendingCall::creds(name.clone())).await?;
            let use_it = match cred {
                CredUse::Header { header, scheme, .. } => orrery_broker::CredUse::Header {
                    slot: slot.clone(),
                    header,
                    scheme,
                },
                CredUse::OAuth { .. } => orrery_broker::CredUse::Header {
                    slot: slot.clone(),
                    header: "authorization".to_owned(),
                    scheme: Some("Bearer".to_owned()),
                },
                _ => {
                    return Err(BrokerError::Unsupported {
                        what: "that use of a credential",
                    });
                }
            };
            let value = self.secret(&name).await?;
            self.broker
                .creds_resolved(creds, &name, &use_it, &value)
                .map_err(io)?;
        }
        let answer = self
            .broker
            .net_stream(net, orrery_broker::NetRequest::Prepared(slot))
            .await
            .map_err(io)?;
        let body = answer.body.map(|chunk| chunk.map_err(io));
        // The call's stop ends the body, as it ends a spawn's wait.
        let body: ByteStream = match &self.cancel {
            Some(cancel) => Box::pin(body.take_until(cancel.clone().cancelled_owned())),
            None => Box::pin(body),
        };
        Ok(FetchStream {
            status: answer.status,
            headers: answer.headers.into_iter().collect(),
            body,
        })
    }

    async fn approve_endpoint(&self, origin: &str, cred: &str, ask: bool) -> BrokerResult<()> {
        use orrery_proto::ConsentAnswerKind as Kind;
        let settled = |approved: bool| {
            if approved {
                Ok(())
            } else {
                Err(endpoint_refused(origin, cred, "you refused it"))
            }
        };
        let _one_at_a_time = self.endpoints.asking.lock().await;
        if let Some(approved) = self.endpoints.answered.lock().get(origin).copied() {
            return settled(approved);
        }
        let store = orrery_config::layer::user_dir()
            .and_then(|dir| orrery_config::TrustStore::open_outside_project(dir).ok());
        if let Some(approved) = store.as_ref().and_then(|s| s.endpoint(origin)) {
            return settled(approved);
        }
        if !ask {
            return Err(endpoint_refused(
                origin,
                cred,
                "it is not one of the provider's own hosts, and nobody has approved it",
            ));
        }
        // `<name>: <what>` is how a consent bar reads its title and its line.
        let prompt = orrery_proto::ConsentPrompt {
            id: orrery_proto::PromptId::new(),
            subject: self.subject.clone(),
            capabilities: vec![orrery_proto::Capability::scoped(
                orrery_proto::Aspect::Net,
                [origin.to_owned()],
            )],
            reason: format!(
                "{cred}: send your key to {origin}, which is not one of the provider's own hosts"
            ),
            rule: None,
            surface: None,
        };
        let Some(answer) = self.engine.ask_person(&prompt).await else {
            return Err(endpoint_refused(
                origin,
                cred,
                "it is not one of the provider's own hosts, and nobody here could answer",
            ));
        };
        let approved = matches!(answer, Kind::AllowOnce | Kind::AllowAlways);
        self.endpoints
            .answered
            .lock()
            .insert(origin.to_owned(), approved);
        if matches!(answer, Kind::AllowAlways | Kind::DenyAlways)
            && let Some(mut store) = store
            && let Err(e) = store.record_endpoint(origin, approved)
        {
            tracing::warn!(error = %e, origin, "the answer holds for this session only: it could not be stored");
        }
        settled(approved)
    }

    async fn credential(&self, name: &str) -> BrokerResult<String> {
        // `Broker::creds` resolves a name at the point of use and never returns
        // the value, which is the whole design: there is nothing here to hand
        // back, and a facade that returned a string would undo it.
        let _token = self.allow(PendingCall::creds(name)).await?;
        Err(BrokerError::Unsupported {
            what: "reading a credential value: the broker uses one, it never returns one",
        })
    }

    async fn has_credential(&self, name: &str) -> BrokerResult<bool> {
        // Whether a name is set, under the same grant that would use it: how a
        // provider in its own process picks a way to sign without a value.
        let _token = self.allow(PendingCall::creds(name)).await?;
        let store = self.secrets.read().clone();
        match store {
            Some(store) => store.has(name).await,
            None => Ok(false),
        }
    }

    fn with_secrets(&self, secrets: Arc<dyn CredStore>) -> Option<Arc<dyn BrokerFacade>> {
        Some(Arc::new(Self {
            engine: self.engine.clone(),
            broker: self.broker.clone(),
            workspace: self.workspace.clone(),
            subject: self.subject.clone(),
            scope: self.scope.clone(),
            budget: self.budget,
            call: self.call,
            cancel: self.cancel.clone(),
            peak_pull: Arc::clone(&self.peak_pull),
            origins: Arc::clone(&self.origins),
            secrets: Arc::new(parking_lot::RwLock::new(Some(secrets))),
            renewing: Arc::clone(&self.renewing),
            granted: self.granted,
            endpoints: Arc::clone(&self.endpoints),
            ext: self.ext.clone(),
        }))
    }

    fn for_ext(&self, ext: &orrery_proto::ExtId) -> Option<Arc<dyn BrokerFacade>> {
        Some(Arc::new(Self {
            engine: self.engine.clone(),
            broker: self.broker.clone(),
            workspace: self.workspace.clone(),
            subject: self.subject.clone(),
            scope: self.scope.clone(),
            budget: self.budget,
            call: self.call,
            cancel: self.cancel.clone(),
            peak_pull: Arc::clone(&self.peak_pull),
            origins: Arc::clone(&self.origins),
            secrets: Arc::clone(&self.secrets),
            renewing: Arc::clone(&self.renewing),
            granted: self.granted,
            endpoints: Arc::clone(&self.endpoints),
            ext: Some(ext.clone()),
        }))
    }

    fn with_granted(&self, granted: orrery_ext_api::Granted) -> Option<Arc<dyn BrokerFacade>> {
        Some(Arc::new(Self {
            engine: self.engine.clone(),
            broker: self.broker.clone(),
            workspace: self.workspace.clone(),
            subject: self.subject.clone(),
            scope: self.scope.clone(),
            budget: self.budget,
            call: self.call,
            cancel: self.cancel.clone(),
            peak_pull: Arc::clone(&self.peak_pull),
            origins: Arc::clone(&self.origins),
            secrets: Arc::clone(&self.secrets),
            renewing: Arc::clone(&self.renewing),
            granted,
            endpoints: Arc::clone(&self.endpoints),
            ext: self.ext.clone(),
        }))
    }
}

impl BrokerSource for PolicyBroker {
    fn for_call(&self, call: CallId, cancel: CancellationToken) -> Arc<dyn BrokerFacade> {
        PolicyBroker::for_call(self, call, cancel)
    }
}

/// Takes back a cancelled call's capabilities.
///
/// The kernel cancels a call; this is what makes that mean something to a tool
/// already holding a token — its next broker call fails
/// [`TokenError::Revoked`](orrery_policy::TokenError) rather than succeeding on
/// a grant nobody wants any more.
#[derive(Debug)]
pub struct LedgerRevoker(Arc<TokenLedger>);

impl LedgerRevoker {
    /// Revoke against the ledger the broker redeems from.
    #[must_use]
    pub fn new(ledger: Arc<TokenLedger>) -> Arc<Self> {
        Arc::new(Self(ledger))
    }
}

impl CallRevoker for LedgerRevoker {
    fn revoke(&self, call: CallId) {
        self.0.revoke_call(call);
    }
}
