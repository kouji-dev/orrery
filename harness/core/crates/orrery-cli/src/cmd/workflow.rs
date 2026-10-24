//! `orrery workflow check|run` — the product's way into plan 11.
//!
//! # Why the command tree needed a new verb
//!
//! `orrery run -p "…"` submits exactly one turn and has nowhere to put a
//! workflow file, so `orrery-orchestrator` and `orrery-router` were absent from
//! `cargo tree -p orrery-cli` altogether: the loop machine, its caps and every
//! routing rule were green library tests a person could not reach. A green test
//! the binary cannot reach does not count as done.
//!
//! # `check` starts nothing
//!
//! Asking whether a workflow is well-formed must work in a checkout with no
//! provider in sight, the same rule `config explain` and `mcp list` follow. It
//! is also the surface for translation #5 — an invalid workflow fails at load,
//! not after three model calls — because the typecheck is the whole of what
//! `check` does.

use std::path::Path;

use orrery_ext_api::workflow::{
    WorkflowEnding as Outcome, WorkflowReport as WorkflowRun, WorkflowSummary,
};
use tokio_util::sync::CancellationToken;

use crate::args::{Cli, WorkflowCommand};
use crate::exit::{Exit, fail, fail_with};
use crate::style::{self, Report};

/// Route the subcommand.
pub fn dispatch(cli: &Cli, command: &WorkflowCommand) -> ! {
    match command {
        WorkflowCommand::Check { file } => check(cli, file),
        WorkflowCommand::Run { file, max_tokens } => run(cli, file, *max_tokens),
    }
}

/// Read and typecheck one, exiting 2 with the load error when it will not.
///
/// The catalogue is empty, so a `ref` into a step's value is reported as
/// unchecked rather than refused: the agents and tools in force come from the
/// extensions a session loads, and `check` deliberately loads none. What it
/// still catches is everything structural — a forward reference, a duplicate
/// name, a loop with no `until`, a path into a shape that has no such key.
fn load(cli: &Cli, file: &Path) -> (String, WorkflowSummary) {
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("{}: {e}", file.display())).step(
                "check one without running it",
                "orrery workflow check <file>",
            ),
        )
    });
    // The engine is an extension's (decision 0009), found by id: linked, or
    // the `workflows` extension's process (plan 39 P8). Its `check` blocks in
    // place, so it runs on a worker of a multi-thread runtime.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("no runtime: {e}")));
    let sources = crate::cmd::setup(cli).extensions;
    let (name, checked) = (file.display().to_string(), text.clone());
    let summary = runtime.block_on(async move {
        let engine = orrery_harness::features::workflow_engine_in(&sources).await?;
        Some(tokio::spawn(async move { engine.check(&checked, &name) }).await)
    });
    let summary = match summary {
        None => fail(
            Exit::Usage,
            "this build has no workflow engine: the `workflows` extension is not installed or did not start",
        ),
        Some(Err(e)) => fail(Exit::Kernel, e.to_string()),
        Some(Ok(checked)) => checked.unwrap_or_else(|e| fail(Exit::Usage, e)),
    };
    (text, summary)
}

fn check(cli: &Cli, file: &Path) -> ! {
    let (_, workflow) = load(cli, file);
    if crate::cmd::layers::wants_json(cli) {
        let report = serde_json::json!({
            "workflow": workflow.name,
            "file": file.display().to_string(),
            "steps": workflow.steps.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>(),
            "checked": true,
        });
        println!("{report}");
    } else {
        // Name, size, verdict - then one line per step, the name in the
        // colour a name is in everywhere else and the kind quiet beside it.
        println!(
            "{}  {}  {}",
            style::strong(&workflow.name),
            style::quiet(&format!("{} step(s)", workflow.steps.len())),
            style::good("ok")
        );
        for (name, kind) in &workflow.steps {
            println!("  {}  {}", style::id(name), style::quiet(kind));
        }
    }
    Exit::Ok.exit()
}

fn run(cli: &Cli, file: &Path, max_tokens: Option<u64>) -> ! {
    let (text, summary) = load(cli, file);
    let session = crate::cmd::session(cli);
    let harness = session.harness();
    let handle = session.handle();

    let budget = max_tokens.map(|max_tokens| orrery_proto::Budget {
        max_tokens,
        ..summary.budget
    });
    let run = handle
        .block_on(harness.run_workflow(
            &text,
            &file.display().to_string(),
            budget,
            CancellationToken::new(),
        ))
        .unwrap_or_else(|e| fail(Exit::Usage, e));

    if crate::cmd::layers::wants_json(cli) {
        println!("{}", report(&run));
    } else {
        human(&run);
    }
    // A capped loop is an ordinary ending, so it is 0. Only an outcome that
    // means the work did not get done is not.
    match &run.ending {
        Outcome::Completed => Exit::Ok.exit(),
        Outcome::StoppedByBudget { .. } => Exit::Budget.exit(),
        // A gate that stopped or escalated, and a step that failed, all mean
        // the same thing to a CI script: it ran, and the task did not pass.
        _ => Exit::TaskFailed.exit(),
    }
}

/// One JSON object per run: what it came to, what every step returned, what it
/// spent, and every loop that ended on its cap.
fn report(run: &WorkflowRun) -> serde_json::Value {
    let mut out = serde_json::json!({
        "outcome": word(&run.ending),
        "steps_run": run.steps_run,
        "usage": run.usage,
        "caps": run.caps.iter().map(|(step, iterations)| serde_json::json!({
            "step": step,
            "iterations": iterations,
        })).collect::<Vec<_>>(),
        "steps": run.steps,
    });
    // The detail of *which* ending, beside the word for it. A client that only
    // reads `outcome` still works; one that wants the reason has it.
    match &run.ending {
        Outcome::StoppedByGate { step } | Outcome::Escalated { step } => {
            out["step"] = serde_json::json!(step);
        }
        Outcome::StoppedByBudget { kind } => {
            out["kind"] = serde_json::json!(format!("{kind:?}").to_lowercase());
        }
        Outcome::Failed {
            step,
            code,
            message,
        } => {
            out["step"] = serde_json::json!(step);
            out["code"] = serde_json::json!(code);
            out["message"] = serde_json::json!(message);
        }
        _ => {}
    }
    out
}

fn word(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Completed => "completed",
        Outcome::StoppedByGate { .. } => "stopped-by-gate",
        Outcome::Escalated { .. } => "escalated",
        Outcome::StoppedByBudget { .. } => "stopped-by-budget",
        Outcome::Failed { .. } => "failed",
        Outcome::Cancelled => "cancelled",
        // `Outcome` is `#[non_exhaustive]`. An ending this build has not been
        // taught about still has to be reported as something.
        _ => "unknown",
    }
}

fn human(run: &WorkflowRun) {
    // The verdict is the first thing on the first line, and it is the only
    // thing on it that is coloured by whether it went well.
    let verdict = word(&run.ending);
    let verdict = match &run.ending {
        Outcome::Completed => style::good(verdict),
        Outcome::Failed { .. } => style::bad(verdict),
        _ => style::caution(verdict),
    };
    println!(
        "{verdict}  {}",
        style::quiet(&format!("{} step(s) run", run.steps_run))
    );
    for (step, iterations) in &run.caps {
        println!(
            "  {}  {}",
            style::id(&format!("`{step}`")),
            style::caution(&format!(
                "stopped on its cap after {iterations} iteration(s)"
            ))
        );
    }
    if let Outcome::Failed {
        step,
        code,
        message,
    } = &run.ending
    {
        println!(
            "  {}  {}",
            style::id(&format!("`{step}`")),
            style::bad(&format!("failed — {code}: {message}"))
        );
    }
    println!(
        "  {}",
        style::quiet(&format!(
            "{} token(s)",
            run.usage.input_tokens + run.usage.output_tokens
        ))
    );
}
