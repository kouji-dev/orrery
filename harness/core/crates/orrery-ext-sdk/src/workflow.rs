//! A workflow engine served from a process: the host's `workflow/run` runs
//! the extension's [`WorkflowEngine`], and each step it takes is a
//! `workflow/step` request back to the host, answered on the host's kernel
//! the way a native engine's steps are (plan 39 P8).

use async_trait::async_trait;
use orrery_ext_api::wire;
use orrery_ext_api::workflow::{StepCalls, StepError, StepResult};
use orrery_jsonrpc::{Peer, RpcError};
use orrery_proto::Budget;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// The host's steps for one run, over the wire. Every step stops when the
/// run is cancelled.
#[derive(Clone, Debug)]
pub struct RpcSteps {
    peer: Peer,
    run: u64,
    cancel: CancellationToken,
}

impl RpcSteps {
    /// Run `run`'s steps through `peer`, under `cancel`.
    #[must_use]
    pub fn new(peer: Peer, run: u64, cancel: CancellationToken) -> Self {
        Self { peer, run, cancel }
    }

    async fn step(&self, step: wire::StepWire) -> Result<StepResult, StepError> {
        let params = json!(wire::WorkflowStepParams {
            run: self.run,
            step
        });
        let answer = match self
            .peer
            .call(wire::WORKFLOW_STEP, params, &self.cancel)
            .await
        {
            Ok(answer) => answer,
            Err(e) => {
                // The host answers a step of a cancelled run with "cancelled"
                // and sends `$/cancel` for the run; the two can arrive in
                // either order. Wait briefly for the run's token so the engine
                // sees a cancel, not a failure.
                if matches!(&e, RpcError::Cancelled)
                    || matches!(&e, RpcError::Rpc { code: -32800, .. })
                {
                    let _ = tokio::time::timeout(
                        std::time::Duration::from_secs(1),
                        self.cancel.cancelled(),
                    )
                    .await;
                }
                return Err(refusal(e));
            }
        };
        serde_json::from_value(answer).map_err(|e| StepError {
            code: "protocol".to_owned(),
            message: format!(
                "the host answered `{}` with something unusable: {e}",
                wire::WORKFLOW_STEP
            ),
        })
    }
}

/// The host's refusal as a step error: a failed step keeps its own code.
fn refusal(error: RpcError) -> StepError {
    match error {
        RpcError::Rpc {
            code,
            message,
            data,
        } => StepError {
            code: data
                .as_ref()
                .and_then(|d| d.get("code"))
                .and_then(Value::as_str)
                .map_or_else(
                    || {
                        if code == wire::STEP_FAILED {
                            "failed"
                        } else {
                            "host"
                        }
                        .to_owned()
                    },
                    str::to_owned,
                ),
            message,
        },
        RpcError::Cancelled => StepError {
            code: "cancelled".to_owned(),
            message: "cancelled".to_owned(),
        },
        other => StepError {
            code: "host".to_owned(),
            message: other.to_string(),
        },
    }
}

#[async_trait]
impl StepCalls for RpcSteps {
    async fn agent(
        &self,
        subagent: &str,
        input: Value,
        budget: Budget,
    ) -> Result<StepResult, StepError> {
        self.step(wire::StepWire::Agent {
            subagent: subagent.to_owned(),
            input,
            budget,
        })
        .await
    }

    async fn tool(&self, r#ref: &str, input: Value) -> Result<StepResult, StepError> {
        self.step(wire::StepWire::Tool {
            r#ref: r#ref.to_owned(),
            input,
        })
        .await
    }
}
