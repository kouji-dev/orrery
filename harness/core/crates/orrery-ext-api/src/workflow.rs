//! A workflow engine, as an extension contributes it (decision 0009).
//!
//! Workflows are an extension's, not core's: the engine that loads a workflow
//! file, typechecks it and runs its steps is contributed through
//! [`NativeExtension::workflow_engine`](crate::NativeExtension::workflow_engine)
//! and resolved by id. The host hands the engine [`StepCalls`] — how to run
//! one agent step and one tool step on its kernel — so the engine never names
//! the kernel and the host never names the engine.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_proto::{Budget, BudgetKind, Usage};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

/// What one step produced.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StepResult {
    /// Its value, which later steps refer to.
    pub value: Value,
    /// What it cost.
    pub usage: Usage,
}

/// A step that did not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepError {
    /// A stable, machine-readable code.
    pub code: String,
    /// What went wrong, in words.
    pub message: String,
}

/// How the host runs a workflow's steps.
#[async_trait]
pub trait StepCalls: Send + Sync {
    /// Run a sub-agent on `input` under `budget`, and return what it concluded.
    async fn agent(
        &self,
        subagent: &str,
        input: Value,
        budget: Budget,
    ) -> Result<StepResult, StepError>;

    /// Call a tool. No model call.
    async fn tool(&self, r#ref: &str, input: Value) -> Result<StepResult, StepError>;
}

/// A workflow file, typechecked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkflowSummary {
    /// Its name.
    pub name: String,
    /// Each step's name and kind (`agent`, `tool`, `parallel`, `loop`, `gate`).
    pub steps: Vec<(String, String)>,
    /// Its own budget.
    pub budget: Budget,
}

/// How a workflow run ended.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum WorkflowEnding {
    /// Every step ran.
    Completed,
    /// A gate failed with `on_fail = "stop"`.
    StoppedByGate {
        /// Which gate.
        step: String,
    },
    /// A gate failed with `on_fail = "escalate"`.
    Escalated {
        /// Which gate.
        step: String,
    },
    /// The whole-workflow ceiling was reached.
    StoppedByBudget {
        /// Which ceiling.
        kind: BudgetKind,
    },
    /// A step failed.
    Failed {
        /// Which step.
        step: String,
        /// Its code.
        code: String,
        /// Its message.
        message: String,
    },
    /// Somebody cancelled it.
    Cancelled,
}

/// What a workflow run came to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkflowReport {
    /// How it ended.
    pub ending: WorkflowEnding,
    /// How many steps were charged.
    pub steps_run: u32,
    /// What it spent.
    pub usage: Usage,
    /// Every loop that ended on its cap: its name and how many times round.
    pub caps: Vec<(String, u32)>,
    /// What every step returned, by name.
    pub steps: Value,
}

/// The engine an extension contributes.
#[async_trait]
pub trait WorkflowEngine: Send + Sync {
    /// Load and typecheck a workflow file's text. `Err` says what is wrong and
    /// where, before anything runs.
    fn check(&self, text: &str, file: &str) -> Result<WorkflowSummary, String>;

    /// Run it, on the host's steps, under its own budget or `budget`.
    ///
    /// # Errors
    ///
    /// What [`WorkflowEngine::check`] would have said.
    async fn run(
        &self,
        text: &str,
        file: &str,
        budget: Option<Budget>,
        calls: Arc<dyn StepCalls>,
        cancel: CancellationToken,
    ) -> Result<WorkflowReport, String>;
}
