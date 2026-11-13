//! A workflow engine that runs in an extension's process (plan 39 P8).
//!
//! [`RpcWorkflowEngine`] is the host's [`WorkflowEngine`] for a guest whose
//! `ext/load` said `workflow_engine`: `check` and `run` are `workflow/check`
//! and `workflow/run` down the connection. While a run is in flight its
//! [`StepCalls`] wait in [`WorkflowRuns`], and the guest's `workflow/step`
//! requests coming back up the same connection are answered from there by
//! the [`BrokerBridge`](crate::BrokerBridge) — the same kernel steps the
//! native path hands the engine.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use orrery_ext_api::workflow::{StepCalls, WorkflowEngine, WorkflowReport, WorkflowSummary};
use orrery_jsonrpc::{Peer, RpcError};
use orrery_proto::Budget;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::protocol;
use crate::supervisor::{CallError, Supervisor};

type InFlightRuns = HashMap<u64, (Arc<dyn StepCalls>, CancellationToken)>;

/// The runs in flight on one guest: their steps and their cancel tokens, by
/// the id `workflow/run` named. One is shared by the engine and the bridge.
#[derive(Clone, Default)]
pub struct WorkflowRuns {
    runs: Arc<parking_lot::Mutex<InFlightRuns>>,
    next: Arc<AtomicU64>,
}

impl std::fmt::Debug for WorkflowRuns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkflowRuns")
            .field("in_flight", &self.runs.lock().len())
            .finish()
    }
}

impl WorkflowRuns {
    /// None in flight.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn open(&self, calls: Arc<dyn StepCalls>, cancel: CancellationToken) -> u64 {
        let run = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        self.runs.lock().insert(run, (calls, cancel));
        run
    }

    fn close(&self, run: u64) {
        self.runs.lock().remove(&run);
    }

    /// The steps of run `run` and its cancel token, while it is in flight.
    #[must_use]
    pub fn get(&self, run: u64) -> Option<(Arc<dyn StepCalls>, CancellationToken)> {
        self.runs.lock().get(&run).cloned()
    }
}

/// What the engine calls the guest through: its supervisor in the host, a
/// bare peer in a test.
#[async_trait]
pub trait GuestCalls: Send + Sync {
    /// One request, cancelled by `cancel`.
    async fn call(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError>;

    /// [`call`](Self::call) with `params` serialised already (compact JSON),
    /// so a large request is serialised once. Default: parsed back and called.
    async fn call_serialized(
        &self,
        method: &str,
        params: Vec<u8>,
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError> {
        let params = serde_json::from_slice(&params)
            .map_err(|e| RpcError::internal(format!("params that are not JSON: {e}")))?;
        self.call(method, params, cancel).await
    }
}

#[async_trait]
impl GuestCalls for Peer {
    async fn call(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError> {
        Peer::call(self, method, params, cancel).await
    }

    async fn call_serialized(
        &self,
        method: &str,
        params: Vec<u8>,
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError> {
        Peer::call_serialized(self, method, &params, cancel).await
    }
}

#[async_trait]
impl GuestCalls for Supervisor {
    async fn call(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError> {
        Supervisor::call(self, method, params, cancel)
            .await
            .map_err(|e| match e {
                CallError::Rpc(e) => e,
                CallError::Unavailable(why) => RpcError::internal(why),
            })
    }

    async fn call_serialized(
        &self,
        method: &str,
        params: Vec<u8>,
        cancel: &CancellationToken,
    ) -> Result<Value, RpcError> {
        Supervisor::call_serialized(self, method, params, cancel)
            .await
            .map_err(|e| match e {
                CallError::Rpc(e) => e,
                CallError::Unavailable(why) => RpcError::internal(why),
            })
    }
}

/// A guest's workflow engine, reached over its connection.
pub struct RpcWorkflowEngine {
    guest: Arc<dyn GuestCalls>,
    runs: WorkflowRuns,
}

impl std::fmt::Debug for RpcWorkflowEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RpcWorkflowEngine")
            .field("runs", &self.runs)
            .finish_non_exhaustive()
    }
}

impl RpcWorkflowEngine {
    /// The engine behind `guest`, whose bridge answers steps from `runs`.
    #[must_use]
    pub fn new(guest: Arc<dyn GuestCalls>, runs: WorkflowRuns) -> Self {
        Self { guest, runs }
    }

    async fn ask<T: DeserializeOwned>(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<T, String> {
        let answer = self
            .guest
            .call(method, params, cancel)
            .await
            .map_err(|e| match e {
                RpcError::Rpc { message, .. } => message,
                other => other.to_string(),
            })?;
        serde_json::from_value(answer)
            .map_err(|e| format!("the engine answered `{method}` with something unusable: {e}"))
    }
}

#[async_trait]
impl WorkflowEngine for RpcWorkflowEngine {
    fn check(&self, text: &str, file: &str) -> Result<WorkflowSummary, String> {
        // `check` is sync and the answer is a round trip away.
        let handle = tokio::runtime::Handle::try_current().map_err(|_| {
            "a workflow engine in a process is checked from the host's runtime only".to_owned()
        })?;
        if handle.runtime_flavor() != tokio::runtime::RuntimeFlavor::MultiThread {
            return Err(
                "a workflow engine in a process needs a multi-thread runtime to check a file"
                    .to_owned(),
            );
        }
        let params = serde_json::json!(protocol::WorkflowCheckParams {
            text: text.to_owned(),
            file: file.to_owned()
        });
        tokio::task::block_in_place(|| {
            handle.block_on(self.ask(protocol::WORKFLOW_CHECK, params, &CancellationToken::new()))
        })
    }

    async fn run(
        &self,
        text: &str,
        file: &str,
        budget: Option<Budget>,
        calls: Arc<dyn StepCalls>,
        cancel: CancellationToken,
    ) -> Result<WorkflowReport, String> {
        let run = self.runs.open(calls, cancel.clone());
        let params = serde_json::json!(protocol::WorkflowRunParams {
            run,
            text: text.to_owned(),
            file: file.to_owned(),
            budget,
        });
        let answer = self.ask(protocol::WORKFLOW_RUN, params, &cancel).await;
        self.runs.close(run);
        match answer {
            // The guest went first or never heard: either way it was cancelled.
            Err(_) if cancel.is_cancelled() => Ok(WorkflowReport {
                ending: orrery_ext_api::workflow::WorkflowEnding::Cancelled,
                steps_run: 0,
                usage: orrery_proto::Usage::default(),
                caps: Vec::new(),
                steps: Value::Null,
            }),
            other => other,
        }
    }
}
