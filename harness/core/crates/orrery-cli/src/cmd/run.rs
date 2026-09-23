//! `orrery run` - one turn, print the final text, exit.
//!
//! The non-interactive mode §5.5 is about. Two shapes, one kernel:
//!
//! - the default prints the assistant's final text on stdout, and
//! - `--json` prints the AG-UI frames the turn produced, one per line.
//!
//! **stdout is data, stderr is narration.** Every log line goes to stderr, so
//! `-vv` does not stop `--json` stdout parsing as JSONL.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md` task 3.

use std::sync::Arc;
use std::time::Duration;

use orrery_client_host::{NoControl, RenderCtx};
use orrery_kernel::TurnOutcome;
use orrery_proto::TurnId;
use tokio_util::sync::CancellationToken;

use crate::args::Cli;
use crate::exit::{Exit, fail, fail_with};
use crate::render::HubFrames;
use crate::session::{Completed, Session};
use crate::style::Report;
use crate::ui;

/// Run one turn against the resolved profile.
pub fn dispatch(cli: &Cli, prompt: &str) -> ! {
    let session = crate::cmd::session(cli);
    // `None` means "print the final text": the person did not ask for events,
    // so no renderer is opened at all and `report` below does the talking.
    let streaming = ui::for_run(
        cli.ui.as_deref(),
        cli.json,
        &crate::cmd::layers::clients(cli),
    )
    .unwrap_or_else(|e| fail(Exit::Usage, e));
    let json = streaming.is_some();
    let mut renderer = streaming.map(|def| {
        let Some(factory) = def.factory() else {
            // This message printed a literal newline followed by 21 spaces - a
            // wrapped string literal whose continuation was escaped - so it
            // came out with a gutter down the middle of it.
            fail_with(
                Exit::Usage,
                &Report::failure(format!(
                    "`--ui {}` is a program that attaches to a running kernel, and `run` has none",
                    def.id
                ))
                .step("stream the events instead", "orrery run --json -p \"...\"")
                .step("or start a kernel to attach to", "orrery serve"),
            );
        };
        factory
            .open(RenderCtx {
                tty: ui::stdout_is_tty(),
                interactive: false,
            })
            .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start the renderer: {e}")))
    });

    let harness = session.harness();
    let publisher = session.publisher();
    let hub = session.hub();
    let turn = TurnId::new();
    let prompt = prompt.to_owned();

    let completed = session.harness().block_on(async move {
        // Subscribe *before* submitting, so nothing the turn emits between the
        // two is lost. A tick of zero means no coalescing: `run` is not drawing
        // at a frame budget, and a merged frame would be a frame a `--json`
        // reader never saw.
        let stream = hub.subscribe(Duration::ZERO);
        let running = tokio::spawn(Session::submit(
            harness,
            Arc::clone(&publisher),
            turn,
            prompt,
            CancellationToken::new(),
        ));
        if let Some(renderer) = &mut renderer {
            let mut frames = HubFrames::new(stream, true);
            if let Err(e) = renderer.render(&mut frames, &NoControl).await {
                fail(Exit::Kernel, format!("could not write events: {e}"));
            }
        }
        running.await
    });

    let completed = match completed {
        Ok(Ok(completed)) => completed,
        Ok(Err(e)) => fail(Exit::Kernel, e),
        Err(e) => fail(Exit::Kernel, format!("the turn panicked: {e}")),
    };

    if !json {
        report(&completed);
    }
    Exit::from_turn(&completed.outcome, &completed.tools).exit()
}

/// What a person sees when they did not ask for events.
///
/// The final text on stdout; anything that is not the answer on stderr, so
/// `orrery run -p … > answer.txt` contains the answer and nothing else.
fn report(completed: &Completed) {
    match &completed.outcome {
        TurnOutcome::Completed { text, .. } => println!("{text}"),
        TurnOutcome::StoppedByBudget { kind, .. } => {
            Report::warning(format!("stopped by a ceiling ({kind:?})"))
                .step("raise it for one run", "orrery run --max-tokens <n>")
                .step("or set it once", "a [budget] table in orrery.toml")
                .eprint();
        }
        TurnOutcome::Cancelled { reason, .. } => {
            Report::warning(format!("cancelled ({reason:?})")).eprint();
        }
        // The one ending a person can do something about without reading a
        // stack trace, so it is the one that gets the list.
        TurnOutcome::NeedsLogin { reason } => {
            Report::failure(format!("sign in first — {reason}"))
                .step("set a key", "orrery providers add <provider> --api-key <KEY|$VAR>")
                .step("or in a session", "/providers <provider>")
                .step("see where each one stands", "orrery providers status")
                .eprint();
        }
        TurnOutcome::Failed { code, message, .. } => {
            // The message, not `{code}: {message}`. `code` is the machine tag
            // - `connection`, `no_such_model` - and it goes out on the `--json`
            // path where a parser wants it. Printing both gave a person
            // `connection: connection: error sending request`, because the
            // Display already says in words what the tag says in a token.
            let mut report = Report::failure(message.clone());
            report = match code.as_str() {
                "connection" => report
                    .step("is it running?", "curl <base-url>/v1/models")
                    .note(
                        "a local server answers on its own port; nothing was reached on this one",
                    ),
                "no_such_model" => report.step("what it serves", "curl <base-url>/v1/models"),
                "auth" => report.step("change its key", "orrery providers add <provider> --api-key <KEY|$VAR>"),
                _ => report,
            };
            report.eprint();
        }
        other => {
            Report::failure(format!(
                "the turn ended in a way this build does not print: {other:?}"
            ))
            .eprint();
        }
    }
}
