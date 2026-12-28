//! `bash` — a shell command, contained by whoever creates the process.
//!
//! The tool does not spawn anything. It hands a [`SpawnRequest`] to the broker,
//! and the broker starts the process inside a job object (Windows) or its own
//! process group (unix), pumps its output against the ceiling and kills the
//! whole tree when the wall clock runs out. A `spawn` rule decided whether to
//! ask; **this** is where what can run is decided.

use orrery_ext_api::{CallCtx, SpawnRequest};
use orrery_platform::{Os, Shell};
use orrery_proto::Outcome;
use serde_json::Value;

use crate::path::normalise;
use crate::{string_arg, text_outcome, whole_arg};

/// What the model reads about `bash`: which OS, which shell, and what to
/// reach for instead of the unix tools a Windows shell does not have.
pub(crate) fn description() -> String {
    format!(
        "Run a shell command, contained and under the call's wall clock. {} \
         It may run for the call's wall clock (5 minutes unless configured); pass \
         `timeout_ms` to shorten or lengthen that. A command still running then is \
         stopped with everything it started and reported as timed out, with what it \
         printed so far; start a server or a watcher with tasks.start instead.",
        Os::tool_note()
    )
}

/// `12s`, `1.5s`, `700ms`.
fn duration_words(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms % 1000 == 0 {
        format!("{}s", ms / 1000)
    } else {
        format!("{}.{}s", ms / 1000, (ms % 1000) / 100)
    }
}

/// Run a command and report what it said.
pub(crate) async fn run(input: Value, ctx: &CallCtx) -> Result<Outcome, Outcome> {
    let command = string_arg(&input, "command")?;

    // One line for the platform's shell, reaching it as written: on Windows
    // `echo "hi"` prints `"hi"`, not `\"hi\"`.
    let mut request = SpawnRequest::shell(command.clone());
    if let Some(cwd) = input.get("cwd").and_then(Value::as_str) {
        // Normalised like every other path this bundle hands out: a `cwd` of
        // `$WORKSPACE/..` is asked about as what it is.
        request = request.in_dir(normalise(cwd));
    }
    // The call's wall clock is a default, not a ceiling (decision 0032 §3):
    // `timeout_ms` shortens or lengthens it.
    request.timeout_ms = whole_arg(&input, "timeout_ms", 0)?.filter(|ms| *ms > 0);
    request.output_bytes = Some(ctx.budget.output_bytes);
    request.both_ends = true;
    let window = request.timeout_ms.unwrap_or(ctx.budget.wall_clock_ms);

    let out = ctx
        .broker
        .spawn(request)
        .await
        .map_err(orrery_ext_api::BrokerError::into_outcome)?;

    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let mut text = stdout;
    if !stderr.is_empty() {
        text.push_str("\n[stderr]\n");
        text.push_str(&stderr);
    }
    if out.truncated {
        // Last, where no later cut drops it. The kept file is made from this text.
        text.push_str(&format!(
            "\n[This command printed more than the {} KB one result holds. Part of it is left out, from any file Orrery keeps of it too: run it again with its output in a file to read that part.]",
            ctx.budget.output_bytes >> 10
        ));
    }

    if out.timed_out {
        // Its own outcome, never "truncated, 0 bytes": the model needs to know
        // the command did not finish, what it had said, and what to do next.
        let mut message = format!(
            "`{command}` timed out after {} and was stopped with everything it started. \
             If it needs longer, call it again with a larger `timeout_ms` (in ms, e.g. {} \
             for twice as long); if it runs until stopped, start it with tasks.start.",
            duration_words(window),
            window.saturating_mul(2)
        );
        if text.is_empty() {
            message.push_str("\nIt printed nothing before the timeout.");
        } else {
            message.push_str("\n[output so far]\n");
            message.push_str(&text);
        }
        return Ok(Outcome::Failed {
            code: "timed-out".to_owned(),
            message,
        });
    }
    match out.status {
        Some(0) if out.truncated => Ok(Outcome::Truncated {
            bytes_emitted: text.len() as u64,
            surface: Some(ctx.ui.markdown(text, false)),
            limit: ctx.budget.output_bytes,
        }),
        Some(0) => Ok(text_outcome(ctx, text)),
        // A signal on Unix: out of memory, a crash, a `kill`.
        None => Ok(Outcome::Failed {
            code: "no-exit-code".to_owned(),
            message: format!(
                "{text}\n`{command}` was stopped from outside, by a signal, and has no exit code"
            ),
        }),
        // A non-zero exit is not a harness failure: the command ran, and what it
        // said is what the model needs to see next.
        Some(code) => Ok(Outcome::Failed {
            code: format!("exit-{code}"),
            message: if text.is_empty() {
                format!("`{command}` exited {code}")
            } else {
                text
            },
        }),
    }
}
