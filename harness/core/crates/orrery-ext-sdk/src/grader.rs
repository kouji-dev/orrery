//! Graders served from a process: the host's `grader/grade` builds the
//! extension's [`GraderDef`](orrery_ext_api::def::GraderDef) over a
//! [`GraderCtx`](orrery_ext_api::def::GraderCtx) whose store and judge are the
//! host's, reached as `session/read` and `judge/complete` (plan 39 P8). The
//! store is read only: sessions are the host's (decision 0066 §10).

use std::sync::Arc;

use async_trait::async_trait;
use futures_core::stream::BoxStream;
use futures_util::StreamExt as _;
use orrery_ext_api::wire;
use orrery_jsonrpc::{Peer, RpcError};
use orrery_proto::{BranchId, Seq, SessionId, TokenBudget, TurnId};
use orrery_provider::{
    AuthCtx, AuthMethod, AuthState, Capabilities, HeuristicCounter, ModelEvent, ModelRequest,
    Provider, ProviderAuth, ProviderError, TokenCounter,
};
use orrery_session::{
    BranchLease, BranchOutcome, CompactResult, Materialised, NewTurn, SessionError, SessionHandle,
    SessionStore, SessionSummary, StoredEvent, TurnRow,
};
use serde_json::json;
use tokio_util::sync::CancellationToken;

/// The host's session store, as one grading sees it: `materialise` of the
/// case's own transcript, and nothing else.
#[derive(Clone, Debug)]
pub struct RpcTranscripts {
    peer: Peer,
    grade: u64,
    cancel: CancellationToken,
}

impl RpcTranscripts {
    /// Grading `grade`'s transcript through `peer`, under `cancel`.
    #[must_use]
    pub fn new(peer: Peer, grade: u64, cancel: CancellationToken) -> Self {
        Self {
            peer,
            grade,
            cancel,
        }
    }
}

fn read_only(what: &str) -> SessionError {
    SessionError::Unsupported {
        what: format!(
            "{what} from an extension: sessions are the host's, read through `session/read`"
        ),
    }
}

#[async_trait]
impl SessionStore for RpcTranscripts {
    async fn create(&self, _: &str, _: &str) -> Result<SessionId, SessionError> {
        Err(read_only("creating a session"))
    }

    async fn open(&self, _: SessionId) -> Result<SessionHandle, SessionError> {
        Err(read_only("opening a session"))
    }

    async fn list_sessions(&self) -> Result<Vec<SessionSummary>, SessionError> {
        Err(read_only("listing sessions"))
    }

    async fn delete(&self, _: SessionId) -> Result<(), SessionError> {
        Err(read_only("deleting a session"))
    }

    async fn lease(&self, _: BranchId) -> Result<BranchLease, SessionError> {
        Err(read_only("writing a branch"))
    }

    async fn append(&self, _: &BranchLease, _: NewTurn) -> Result<TurnId, SessionError> {
        Err(read_only("writing a turn"))
    }

    async fn branch(&self, _: TurnId, _: &str) -> Result<BranchId, SessionError> {
        Err(read_only("forking a branch"))
    }

    async fn close_branch(&self, _: BranchLease, _: BranchOutcome) -> Result<(), SessionError> {
        Err(read_only("closing a branch"))
    }

    /// The whole branch as the host materialised it: `budget` is not applied.
    async fn materialise(
        &self,
        branch: BranchId,
        _budget: TokenBudget,
        counter: &dyn orrery_session::TokenCounter,
    ) -> Result<Materialised, SessionError> {
        let params = json!(wire::SessionReadParams {
            grade: Some(self.grade),
            branch,
            after: None,
            limit: None
        });
        let answer = self
            .peer
            .call(wire::SESSION_READ, params, &self.cancel)
            .await
            .map_err(|e| SessionError::Backend {
                detail: e.to_string(),
            })?;
        let reply: wire::SessionReadReply =
            serde_json::from_value(answer).map_err(|e| SessionError::Backend {
                detail: format!(
                    "the host answered `{}` with something unusable: {e}",
                    wire::SESSION_READ
                ),
            })?;
        Ok(Materialised {
            tokens_estimated: counter.count(&reply.messages),
            messages: reply.messages,
            elided: Vec::new(),
            watermark: None,
        })
    }

    async fn compact(
        &self,
        _: &BranchLease,
        _: Seq,
        _: NewTurn,
    ) -> Result<CompactResult, SessionError> {
        Err(read_only("compacting a branch"))
    }

    async fn turns(&self, _: BranchId) -> Result<Vec<TurnRow>, SessionError> {
        Err(read_only("reading raw turns"))
    }

    async fn events_since(
        &self,
        _: SessionId,
        _: Option<Seq>,
    ) -> Result<Vec<StoredEvent>, SessionError> {
        Err(read_only("replaying events"))
    }
}

/// The judge the host bound, as a [`Provider`]: each `stream` is one
/// `judge/complete`. The host picks the model; `req.model` is ignored.
pub struct RpcJudge {
    peer: Peer,
    grade: u64,
    cancel: CancellationToken,
    capabilities: Capabilities,
}

impl std::fmt::Debug for RpcJudge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RpcJudge")
            .field("grade", &self.grade)
            .finish_non_exhaustive()
    }
}

impl RpcJudge {
    /// Grading `grade`'s judge through `peer`, under `cancel`.
    #[must_use]
    pub fn new(peer: Peer, grade: u64, cancel: CancellationToken) -> Self {
        Self {
            peer,
            grade,
            cancel,
            capabilities: Capabilities {
                tools: false,
                images: false,
                cache: false,
                max_context: 0,
                max_output: 0,
            },
        }
    }
}

impl Provider for RpcJudge {
    fn id(&self) -> &str {
        "judge"
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    // shortcut: the events arrive together when the judge is done, not as
    // they stream; a judge's answer is short.
    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let (peer, grade, grading) = (self.peer.clone(), self.grade, self.cancel.clone());
        let params = json!(wire::JudgeCompleteParams {
            grade,
            system: req.system.map(|s| s.to_string()),
            messages: req.messages.to_vec(),
            max_output_tokens: req.max_output_tokens,
        });
        let call = async move {
            // Either the caller's token or the grading's stops it.
            let stop = grading.child_token();
            let answer = tokio::select! {
                answer = peer.call(wire::JUDGE_COMPLETE, params, &stop) => answer,
                () = cancel.cancelled() => Err(RpcError::Cancelled),
            };
            let events = answer
                .map_err(|e| ProviderError::Connection(format!("the host's judge: {e}")))
                .and_then(|v| {
                    serde_json::from_value::<wire::JudgeCompleteReply>(v)
                        .map(|r| r.events)
                        .map_err(|e| {
                            ProviderError::Connection(format!(
                                "the host's judge answered with something unusable: {e}"
                            ))
                        })
                });
            match events {
                Ok(events) => events.into_iter().map(Ok).collect::<Vec<_>>(),
                Err(e) => vec![Err(e)],
            }
        };
        futures_util::stream::once(call)
            .flat_map(futures_util::stream::iter)
            .boxed()
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        Arc::new(HeuristicCounter::default())
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        Arc::new(HostAuth)
    }
}

/// The host holds the judge's credential; there is nothing to sign in to here.
struct HostAuth;

#[async_trait]
impl ProviderAuth for HostAuth {
    fn methods(&self) -> &[AuthMethod] {
        &[]
    }

    async fn state(&self) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }

    async fn login(&self, _: &dyn AuthCtx) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }

    async fn refresh(&self) -> Result<AuthState, ProviderError> {
        Ok(AuthState::Anonymous)
    }

    async fn logout(&self) -> Result<(), ProviderError> {
        Ok(())
    }
}
