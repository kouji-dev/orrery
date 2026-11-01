//! The orchestrator as an extension (decision 0009): a [`WorkflowEngine`]
//! contributed through [`NativeExtension::workflow_engine`], resolved by the
//! host by id (`workflows`). The host hands it [`StepCalls`] — how to run one
//! agent step and one tool step on its kernel — so this crate names no kernel
//! and the host names no orchestrator.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::workflow::{
    StepCalls, StepError, WorkflowEnding, WorkflowEngine, WorkflowReport, WorkflowSummary,
};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::{Budget, ExtId, Outcome as ToolOutcome};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::step::Catalogue;
use crate::typecheck::Workflow;
use crate::workflow::{Outcome, Runner, StepExecutor, StepFailure, StepOutput};

/// The extension's id, which is what the host resolves the engine by.
pub const ID: &str = "workflows";

const MANIFEST: &str = include_str!("../orrery.toml");

/// The bundle: registered like any native extension.
#[derive(Debug, Default, Clone, Copy)]
pub struct Workflows;

#[async_trait]
impl NativeExtension for Workflows {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-orchestrator/orrery.toml"
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn workflow_engine(&self) -> Option<Arc<dyn WorkflowEngine>> {
        Some(Arc::new(Engine))
    }

    async fn call(
        &self,
        tool: &str,
        _input: Value,
        _ctx: &CallCtx,
    ) -> Result<ToolOutcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: ExtId::new(ID).expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

/// The engine: load, typecheck, run.
#[derive(Debug, Default, Clone, Copy)]
pub struct Engine;

/// The host's steps, as this machine's executor.
struct Calls(Arc<dyn StepCalls>);

#[async_trait]
impl StepExecutor for Calls {
    async fn agent(
        &self,
        subagent: &str,
        input: Value,
        budget: Budget,
    ) -> Result<StepOutput, StepFailure> {
        self.0
            .agent(subagent, input, budget)
            .await
            .map(|r| StepOutput {
                value: r.value,
                usage: r.usage,
            })
            .map_err(failure)
    }

    async fn tool(&self, r#ref: &str, input: Value) -> Result<StepOutput, StepFailure> {
        self.0
            .tool(r#ref, input)
            .await
            .map(|r| StepOutput {
                value: r.value,
                usage: r.usage,
            })
            .map_err(failure)
    }
}

fn failure(e: StepError) -> StepFailure {
    StepFailure::new(e.code, e.message)
}

fn ending(outcome: Outcome) -> WorkflowEnding {
    match outcome {
        Outcome::Completed => WorkflowEnding::Completed,
        Outcome::StoppedByGate { step } => WorkflowEnding::StoppedByGate { step },
        Outcome::Escalated { step } => WorkflowEnding::Escalated { step },
        Outcome::StoppedByBudget { kind } => WorkflowEnding::StoppedByBudget { kind },
        Outcome::Failed {
            step,
            code,
            message,
        } => WorkflowEnding::Failed {
            step,
            code,
            message,
        },
        _ => WorkflowEnding::Cancelled,
    }
}

#[async_trait]
impl WorkflowEngine for Engine {
    fn check(&self, text: &str, file: &str) -> Result<WorkflowSummary, String> {
        let checked = Workflow::load(text, file, &Catalogue::empty()).map_err(|e| e.to_string())?;
        let workflow = checked.as_workflow();
        Ok(WorkflowSummary {
            name: workflow.name.clone(),
            steps: workflow
                .steps
                .iter()
                .map(|s| (s.name.clone(), s.step.kind().to_owned()))
                .collect(),
            budget: workflow.budget,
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
        let checked = Workflow::load(text, file, &Catalogue::empty()).map_err(|e| e.to_string())?;
        let exec = Calls(calls);
        let run = Runner::new(&exec)
            .cancelled_by(cancel)
            .run(&checked, budget)
            .await;
        Ok(WorkflowReport {
            ending: ending(run.outcome),
            steps_run: run.steps_run,
            usage: run.usage,
            caps: run
                .caps
                .into_iter()
                .map(|c| (c.step, c.iterations))
                .collect(),
            steps: serde_json::to_value(&run.env).unwrap_or(Value::Null),
        })
    }
}
