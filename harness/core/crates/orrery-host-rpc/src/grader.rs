//! Graders that run in an extension's process (plan 39 P8).
//!
//! [`RpcGrader`] is the host's [`Grader`] for one id a guest's `ext/load`
//! listed: `grade` is `grader/grade` down the connection. While it is in
//! flight its [`GraderCtx`] waits in [`Gradings`], and the guest's
//! `session/read` and `judge/complete` coming back up are answered from there
//! by the [`BrokerBridge`](crate::BrokerBridge): the host's own store, read
//! only, and the host's own judge (decision 0066 §10). `broker/*` is answered
//! as for any guest.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use futures_util::StreamExt as _;
use orrery_ext_api::def::{GraderCtx, GraderDef};
use orrery_grader::{GradeError, GradeInput, Grader, Score};
use orrery_jsonrpc::RpcError;
use orrery_proto::{BranchId, TokenBudget};
use orrery_provider::ModelRequest;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::protocol;
use crate::workflow::GuestCalls;

/// How long a cancelled judge call has to stop once its token fires.
const WIND_DOWN: std::time::Duration = std::time::Duration::from_secs(1);

/// One grading in flight: what the host handed the grader, the one branch it
/// may read, and its cancel token.
#[derive(Clone)]
struct Grading {
    ctx: GraderCtx,
    branch: BranchId,
    cancel: CancellationToken,
}

/// The gradings in flight on one guest, by the id `grader/grade` named. One
/// is shared by its graders and the bridge.
#[derive(Clone, Default)]
pub struct Gradings {
    open: Arc<parking_lot::Mutex<HashMap<u64, Grading>>>,
    next: Arc<AtomicU64>,
}

impl std::fmt::Debug for Gradings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gradings")
            .field("in_flight", &self.open.lock().len())
            .finish()
    }
}

/// Closes a grading when its `grade` ends or is dropped, and stops whatever
/// the guest still has running on the host for it.
struct Open<'a> {
    gradings: &'a Gradings,
    grade: u64,
    cancel: CancellationToken,
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        self.gradings.open.lock().remove(&self.grade);
        self.cancel.cancel();
    }
}

impl Gradings {
    /// None in flight.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn open(&self, ctx: GraderCtx, branch: BranchId) -> Open<'_> {
        let grade = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let cancel = CancellationToken::new();
        self.open.lock().insert(
            grade,
            Grading {
                ctx,
                branch,
                cancel: cancel.clone(),
            },
        );
        Open {
            gradings: self,
            grade,
            cancel,
        }
    }

    fn get(&self, grade: u64) -> Result<Grading, RpcError> {
        self.open
            .lock()
            .get(&grade)
            .cloned()
            .ok_or_else(|| RpcError::invalid_params(format!("no grading {grade} is in flight")))
    }

    /// `session/read`: the transcript of the case being graded, from the
    /// host's store. Any other branch is refused.
    pub(crate) async fn session_read(
        &self,
        params: Value,
        cancel: CancellationToken,
    ) -> Result<Value, RpcError> {
        let p: protocol::SessionReadParams =
            serde_json::from_value(params).map_err(|e| RpcError::invalid_params(e.to_string()))?;
        let grade = p.grade.ok_or_else(|| {
            RpcError::invalid_params("`session/read` outside a grading is not served yet")
        })?;
        let grading = self.get(grade)?;
        if p.branch != grading.branch {
            return Err(RpcError::invalid_params(format!(
                "a grader reads the transcript it grades, branch {}, not {}",
                grading.branch, p.branch
            )));
        }
        let store = grading
            .ctx
            .store()
            .ok_or_else(|| RpcError::internal("this host bound no session store for graders"))?;
        let whole = TokenBudget {
            max: u64::MAX,
            reserve: 0,
        };
        tokio::select! {
            view = store.materialise(p.branch, whole, &orrery_session::CharsOverFour) => {
                let view = view.map_err(|e| RpcError::internal(e.to_string()))?;
                Ok(serde_json::to_value(protocol::SessionReadReply { messages: view.messages, next: None })
                    .expect("messages always serialise"))
            }
            () = cancel.cancelled() => Err(RpcError::Cancelled),
            () = grading.cancel.cancelled() => Err(RpcError::Cancelled),
        }
    }

    /// `judge/complete`: one completion from the host's judge, its events
    /// collected. The host's provider, the host's model.
    pub(crate) async fn judge_complete(
        &self,
        params: Value,
        cancel: CancellationToken,
    ) -> Result<Value, RpcError> {
        let p: protocol::JudgeCompleteParams =
            serde_json::from_value(params).map_err(|e| RpcError::invalid_params(e.to_string()))?;
        let grading = self.get(p.grade)?;
        let (provider, model) = grading
            .ctx
            .judge()
            .ok_or_else(|| RpcError::internal("this host bound no judge for graders"))?;
        let mut request = ModelRequest::new(
            model,
            Arc::from(p.messages.into_boxed_slice()),
            p.max_output_tokens,
        );
        request.system = p.system.map(Arc::from);
        // Either side stopping stops the provider's request.
        let stop = CancellationToken::new();
        let _stopped = stop.clone().drop_guard();
        let mut stream = provider.stream(request, stop.clone());
        let collect = async {
            let mut events = Vec::new();
            while let Some(event) = stream.next().await {
                events.push(event.map_err(|e| RpcError::internal(e.to_string()))?);
            }
            Ok::<_, RpcError>(events)
        };
        tokio::select! {
            events = collect => return Ok(serde_json::to_value(protocol::JudgeCompleteReply { events: events? })
                .expect("model events always serialise")),
            () = cancel.cancelled() => {}
            () = grading.cancel.cancelled() => {}
        }
        // Told through its token, then given a moment to wind down, rather
        // than dropped mid-request before it ever sees the cancel.
        stop.cancel();
        let _ =
            tokio::time::timeout(WIND_DOWN, async { while stream.next().await.is_some() {} }).await;
        Err(RpcError::Cancelled)
    }
}

/// One grader a guest serves, reached over its connection.
pub struct RpcGrader {
    id: String,
    guest: Arc<dyn GuestCalls>,
    ctx: GraderCtx,
    gradings: Gradings,
}

impl std::fmt::Debug for RpcGrader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RpcGrader")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl RpcGrader {
    /// Grader `id` behind `guest`, answering its callbacks from `ctx` through
    /// the bridge that holds `gradings`.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        guest: Arc<dyn GuestCalls>,
        ctx: GraderCtx,
        gradings: Gradings,
    ) -> Self {
        Self {
            id: id.into(),
            guest,
            ctx,
            gradings,
        }
    }

    fn failed(&self, detail: impl Into<String>) -> GradeError {
        GradeError::Failed {
            grader: self.id.clone(),
            detail: detail.into(),
        }
    }
}

#[async_trait]
impl Grader for RpcGrader {
    fn id(&self) -> &str {
        &self.id
    }

    /// Dropping the future cancels the guest's grading (`$/cancel`) and
    /// anything it still has running on the host.
    async fn grade(&self, input: GradeInput) -> Result<Score, GradeError> {
        let open = self
            .gradings
            .open(self.ctx.clone(), input.transcript.branch);
        let params = serde_json::json!(protocol::GraderGradeParams {
            grade: open.grade,
            grader: self.id.clone(),
            input,
            transcripts: self.ctx.store().is_some(),
            judge: self.ctx.judge().map(|(_, model)| model),
        });
        let answer = self
            .guest
            .call(protocol::GRADER_GRADE, params, &open.cancel)
            .await
            .map_err(|e| self.failed(e.to_string()))?;
        match serde_json::from_value(answer) {
            Ok(protocol::GradeReply::Score(score)) => Ok(score),
            Ok(protocol::GradeReply::Error(e)) => Err(e),
            Err(e) => Err(self.failed(format!("the grader answered with something unusable: {e}"))),
        }
    }
}

/// The graders a guest's `ext/load` listed, as the host registers them: each
/// builds an [`RpcGrader`] over the [`GraderCtx`] the host already makes.
#[must_use]
pub fn grader_defs(
    guest: Arc<dyn GuestCalls>,
    gradings: Gradings,
    listed: &[protocol::GraderWire],
) -> Vec<GraderDef> {
    listed
        .iter()
        .map(|wire| {
            let (id, guest, gradings) = (wire.id.clone(), guest.clone(), gradings.clone());
            // shortcut: always builds, so a grader the guest declines (the
            // model grader with no judge) fails at grade time as Unavailable
            // rather than being absent; list `needs_judge` if that matters.
            GraderDef::new(
                wire.id.clone(),
                wire.label.clone(),
                Arc::new(move |ctx: &GraderCtx| {
                    Some(Arc::new(RpcGrader::new(
                        id.clone(),
                        guest.clone(),
                        ctx.clone(),
                        gradings.clone(),
                    )) as Arc<dyn Grader>)
                }),
            )
        })
        .collect()
}
