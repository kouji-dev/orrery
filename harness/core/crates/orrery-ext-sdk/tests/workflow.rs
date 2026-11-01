//! A workflow engine served from a process (plan 39 P8): the host's
//! `RpcWorkflowEngine` runs it over an in-memory pipe, and every step it takes
//! comes back up as `workflow/step`, answered by the host's `BrokerBridge`
//! from a fake kernel's `StepCalls`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::testing::MockBroker;
use orrery_ext_api::workflow::{
    StepCalls, StepError, StepResult, WorkflowEnding, WorkflowEngine, WorkflowReport,
    WorkflowSummary,
};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_host_rpc::{BrokerBridge, RpcWorkflowEngine, WorkflowRuns};
use orrery_jsonrpc::{Framing, Peer};
use orrery_proto::{Budget, ExtId, Outcome, Usage};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const MANIFEST: &str = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "flow"
version = "0.1.0"
"#;

/// Two steps: a tool, then an agent fed the tool's value.
#[derive(Default)]
struct TwoSteps {
    stopped: Arc<Notify>,
}

#[async_trait]
impl WorkflowEngine for TwoSteps {
    fn check(&self, _text: &str, file: &str) -> Result<WorkflowSummary, String> {
        Ok(WorkflowSummary {
            name: file.to_owned(),
            steps: Vec::new(),
            budget: Budget::default(),
        })
    }

    async fn run(
        &self,
        _text: &str,
        _file: &str,
        budget: Option<Budget>,
        calls: Arc<dyn StepCalls>,
        cancel: CancellationToken,
    ) -> Result<WorkflowReport, String> {
        let mut usage = Usage::default();
        let mut ending = WorkflowEnding::Completed;
        let mut steps = serde_json::Map::new();
        let first = calls.tool("fs.count", json!({ "dir": "src" })).await;
        let second = match first {
            Ok(r) => {
                usage.input_tokens += r.usage.input_tokens;
                steps.insert("count".into(), r.value.clone());
                calls
                    .agent("writer", r.value, budget.unwrap_or_default())
                    .await
            }
            Err(e) => Err(e),
        };
        match second {
            Ok(r) => {
                usage.input_tokens += r.usage.input_tokens;
                steps.insert("write".into(), r.value);
            }
            Err(_) if cancel.is_cancelled() => {
                ending = WorkflowEnding::Cancelled;
                self.stopped.notify_one();
            }
            Err(e) => {
                ending = WorkflowEnding::Failed {
                    step: "write".into(),
                    code: e.code,
                    message: e.message,
                }
            }
        }
        Ok(WorkflowReport {
            ending,
            steps_run: steps.len() as u32,
            usage,
            caps: Vec::new(),
            steps: Value::Object(steps),
        })
    }
}

struct Flow(Arc<TwoSteps>);

#[async_trait]
impl NativeExtension for Flow {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn workflow_engine(&self) -> Option<Arc<dyn WorkflowEngine>> {
        Some(self.0.clone())
    }

    async fn call(&self, tool: &str, _: Value, _: &CallCtx) -> Result<Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: ExtId::new("flow").unwrap(),
            tool: tool.to_owned(),
        })
    }
}

/// The host's kernel, faked: records each step; the agent step hangs when
/// `hang` is set, and says when it started.
#[derive(Default)]
struct Kernel {
    seen: Mutex<Vec<String>>,
    hang: bool,
    started: Notify,
}

#[async_trait]
impl StepCalls for Kernel {
    async fn agent(
        &self,
        subagent: &str,
        input: Value,
        _: Budget,
    ) -> Result<StepResult, StepError> {
        self.seen
            .lock()
            .unwrap()
            .push(format!("agent:{subagent}:{input}"));
        if self.hang {
            self.started.notify_one();
            std::future::pending::<()>().await;
        }
        Ok(StepResult {
            value: json!("written"),
            usage: Usage {
                input_tokens: 5,
                ..Usage::default()
            },
        })
    }

    async fn tool(&self, r#ref: &str, input: Value) -> Result<StepResult, StepError> {
        self.seen
            .lock()
            .unwrap()
            .push(format!("tool:{ref}:{input}"));
        Ok(StepResult {
            value: json!({ "n": 2 }),
            usage: Usage {
                input_tokens: 1,
                ..Usage::default()
            },
        })
    }
}

/// The host's engine for a guest serving `engine` on the other end.
fn start(engine: Arc<TwoSteps>) -> RpcWorkflowEngine {
    let runs = WorkflowRuns::new();
    let bridge = BrokerBridge::new(
        ExtId::new("flow").unwrap(),
        Arc::new(MockBroker::new(Vec::new())),
    )
    .with_workflow_runs(runs.clone());
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let (br, bw) = tokio::io::split(b);
    let host = Peer::spawn(ar, aw, Framing::ContentLength, Arc::new(bridge));
    tokio::spawn(orrery_ext_sdk::serve_on(
        Arc::new(Flow(engine)),
        br,
        bw,
        None,
    ));
    RpcWorkflowEngine::new(Arc::new(host), runs)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_two_step_workflow_runs_on_the_hosts_steps() {
    let engine = start(Arc::new(TwoSteps::default()));
    let kernel = Arc::new(Kernel::default());

    let report = tokio::time::timeout(
        Duration::from_secs(5),
        engine.run(
            "",
            "wf.toml",
            None,
            kernel.clone(),
            CancellationToken::new(),
        ),
    )
    .await
    .expect("it ends")
    .expect("it runs");

    assert_eq!(report.ending, WorkflowEnding::Completed);
    assert_eq!(report.steps_run, 2);
    assert_eq!(report.usage.input_tokens, 6, "both steps' usage came back");
    assert_eq!(
        report.steps,
        json!({ "count": { "n": 2 }, "write": "written" })
    );
    assert_eq!(
        *kernel.seen.lock().unwrap(),
        vec![
            r#"tool:fs.count:{"dir":"src"}"#.to_owned(),
            r#"agent:writer:{"n":2}"#.to_owned()
        ],
        "each step reached the host's StepCalls, the second fed the first's value"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_stops_the_run_and_its_step() {
    let guest_engine = Arc::new(TwoSteps::default());
    let stopped = guest_engine.stopped.clone();
    let engine = start(guest_engine);
    let kernel = Arc::new(Kernel {
        hang: true,
        ..Kernel::default()
    });
    let cancel = CancellationToken::new();

    let run = tokio::spawn({
        let (kernel, cancel) = (kernel.clone(), cancel.clone());
        async move { engine.run("", "wf.toml", None, kernel, cancel).await }
    });
    tokio::time::timeout(Duration::from_secs(5), kernel.started.notified())
        .await
        .expect("the second step reached the host");
    cancel.cancel();

    let report = tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .expect("the run ends at once")
        .unwrap()
        .expect("a cancelled run is a report, not an error");
    assert_eq!(report.ending, WorkflowEnding::Cancelled);
    tokio::time::timeout(Duration::from_secs(5), stopped.notified())
        .await
        .expect("the engine in the guest saw the cancel and stopped");
}
