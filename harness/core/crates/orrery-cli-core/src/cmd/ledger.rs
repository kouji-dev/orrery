//! `orrery ledger` and `orrery telemetry` - the audit streams, queryable.
//!
//! # The operator surface section 8 phase 3 asks for
//!
//! "Every decision is logged" is a claim about a file. It is only true if
//! somebody can open that file and ask it a question, and until this command
//! landed nobody could: `orrery-audit` wrote a hashed, append-only JSONL stream
//! and had no reader at all. This is the reader.
//!
//! # Two commands, one scan
//!
//! `ledger` and `telemetry` differ by exactly one filter — the stream an event
//! declares itself to belong to, via `AuditEvent::stream()`. The evidence
//! (decisions, calls, consent) and the counts (model requests, routing) are
//! written into the same file in the same order, because splitting them at
//! write time would mean deciding at write time which one a new variant is.
//!
//! # A refusal to load is a decision, and it is in this listing
//!
//! Decided here, 2026-09-19: **load events belong in the same listing**, not
//! behind a flag. `orrery ledger` is the one command that answers "what did
//! this harness decide", and an operator asking it should not have to know
//! that a refusal to load is filed in a different stream from a refusal to
//! write. The three streams are separate *files* because they have separate
//! retention — that is a storage decision, not a query one — so `--stream`
//! exists to narrow to one when retention is the actual question.
//!
//! What made this a defect rather than a preference: `AuditEvent::ExtensionLoad`
//! is `Stream::Load`, this command named `Stream::Audit`, and **no command in
//! the binary named `Load` at all**. A run under managed `unpinned = "refuse"`
//! wrote the refusal, `orrery ext list` printed it, and `orrery ledger` said
//! "nothing matched". The fix is not a second stream name in this file: which
//! streams carry decisions is [`Stream::is_decision`]'s answer, asked through
//! [`Streams::Decisions`], so a stream added later cannot be forgotten here.
//!
//! # One file per session
//!
//! A run writes `<state-dir>/audit/<session>.jsonl`; see
//! [`audit_dir`](crate::session::audit_dir). So `--session` is a file open, and
//! no `--session` is every file, oldest first. The events carry no session id
//! of their own on purpose: the schema is about what was decided, and a second
//! identity for what the file name already says is a second thing to keep
//! consistent.
//!
//! # No kernel, no provider
//!
//! Reading what happened must not need a model, exactly as `session list` must
//! not. Nothing here builds a kernel.
//!
//! Implementation plan: `harness/docs/plans/07-policy-broker-audit.md`, rendered
//! by `harness/docs/plans/17-cli.md` task 8.

use std::path::PathBuf;

use orrery_audit::layer::Stream;
use orrery_audit::{AuditEvent, AuditRecord, Query, Scan, Streams};
use orrery_proto::Subject;

use crate::args::{Cli, StreamName};
use crate::cmd::layers;
use crate::exit::{Exit, fail};
use crate::style;

/// Query the decision ledger.
pub fn ledger(
    cli: &Cli,
    session: Option<&str>,
    subject: Option<&str>,
    rule: Option<&str>,
    stream: Option<StreamName>,
    limit: Option<usize>,
) -> ! {
    let subject = subject.map(|s| {
        s.parse::<Subject>()
            .unwrap_or_else(|e| fail(Exit::Usage, e))
    });
    let query = Query {
        streams: stream.map_or(Streams::Decisions, |one| Streams::Only(one.into())),
        subject,
        rule: rule.map(str::to_owned),
        limit,
    };
    report(cli, session, &query)
}

/// Query the telemetry stream.
pub fn telemetry(cli: &Cli, session: Option<&str>, limit: Option<usize>) -> ! {
    let query = Query {
        streams: Streams::Only(Stream::Telemetry),
        limit,
        ..Query::default()
    };
    report(cli, session, &query)
}

/// Scan the selected streams and print what matched.
fn report(cli: &Cli, session: Option<&str>, query: &Query) -> ! {
    let dir = crate::session::audit_dir(&crate::cmd::session::state_dir(cli));
    let files = files(&dir, session);
    if files.is_empty() {
        style::Report::warning("nothing recorded")
            .step("run a turn", "orrery run -p \"...\"")
            .note(format!("looked in {}", dir.display()))
            .eprint();
        Exit::Ok.exit();
    }

    let json = layers::wants_json(cli);
    let mut skipped = 0usize;
    let mut shown = 0usize;
    for file in &files {
        let found: Scan = orrery_audit::scan(file, query)
            .unwrap_or_else(|e| fail(Exit::Kernel, format!("{}: {e}", file.display())));
        skipped += found.skipped;
        for record in &found.records {
            shown += 1;
            if json {
                match serde_json::to_string(record) {
                    Ok(line) => println!("{line}"),
                    Err(e) => fail(Exit::Kernel, format!("could not render a record: {e}")),
                }
            } else {
                println!("{}", line(record));
            }
        }
    }

    // Narration on stderr, so `--json` stdout stays parseable. A stream with an
    // unreadable line says so rather than quietly showing fewer records.
    if shown == 0 {
        style::Report::warning("nothing matched")
            .step("drop the filters", "orrery ledger")
            .step("widen the streams", "orrery ledger --stream audit")
            .eprint();
    }
    if skipped > 0 {
        eprintln!(
            "{} {skipped} unreadable line(s) in the stream",
            style::caution("orrery:")
        );
    }
    Exit::Ok.exit()
}

/// Which files to scan: the one the session names, or all of them.
///
/// Sorted, so two runs of the same command print the same order. A
/// `--session` naming a stream that is not there is the person's mistake and
/// exits 2 rather than printing nothing and claiming success.
fn files(dir: &std::path::Path, session: Option<&str>) -> Vec<PathBuf> {
    if let Some(session) = session {
        let path = dir.join(format!("{session}.jsonl"));
        if !path.exists() {
            fail(
                Exit::Usage,
                format!("no audit stream for session {session} in {}", dir.display()),
            );
        }
        return vec![path];
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect();
    files.sort();
    files
}

/// How wide the first column is.
///
/// Every line leads with one word saying what kind of record it is, or - for a
/// decision - which way it went. `content` is the longest of them, and it used
/// to be the one that broke the column: the others were hand-padded to 5 and it
/// was not padded at all.
const KIND_W: usize = 7;

/// The kind of record, in the shared first column.
fn kind(word: &str) -> String {
    style::strong(&format!("{word:<w$}", w = KIND_W))
}

/// One record, as a line a person reads.
///
/// The shape is the same on every line: **what kind**, then **who**, then
/// **what**, then the quiet part explaining it. A person scanning a ledger is
/// looking down the first column, so nothing else may start a line.
fn line(record: &AuditRecord) -> String {
    match &record.event {
        AuditEvent::CapabilityDecision {
            subject,
            request,
            verdict,
            rule_text,
            layer,
            ..
        } => {
            let mut out = format!(
                "{} {} {}",
                verdict_cell(*verdict),
                style::id(&subject.to_string()),
                // The call in the rule grammar - the same spelling a person
                // types back into `orrery permissions explain`.
                style::command(request)
            );
            if let Some(text) = rule_text {
                out.push_str(&format!("  {}", style::quiet(&format!("<- {text}"))));
            }
            if let Some(layer) = layer {
                out.push_str(&format!(" {}", style::quiet(&format!("[{layer:?}]"))));
            }
            out
        }
        AuditEvent::ToolCall {
            tool,
            outcome,
            call,
            ..
        } => format!(
            "{} {} {} {}",
            kind("call"),
            style::id(tool),
            style::quiet(&call.to_string()),
            style::quiet(&format!("{outcome:?}"))
        ),
        AuditEvent::ToolName {
            name,
            candidates,
            chose,
        } => format!(
            "{} {} {} {}",
            kind("name"),
            style::id(name),
            style::quiet(&format!("-> {chose}")),
            style::quiet(&format!("(of {})", candidates.len()))
        ),
        AuditEvent::ConsentAnswer { prompt, answer } => format!(
            "{} {} {}",
            kind("ask"),
            style::id(&prompt.to_string()),
            style::id(&answer.to_string())
        ),
        AuditEvent::SubAgentSpawn { parent, agent } => format!(
            "{} {} {} {}",
            kind("spawn"),
            style::id(&parent.to_string()),
            style::quiet("->"),
            style::id(&agent.to_string())
        ),
        AuditEvent::ModelRequest {
            model,
            input_tokens,
            output_tokens,
            micro_usd,
        } => format!(
            "{} {} {}",
            kind("model"),
            style::id(model),
            style::quiet(&format!(
                "in={input_tokens} out={output_tokens} cost={}",
                micro_usd.map_or_else(|| "—".to_owned(), crate::cmd::usd)
            ))
        ),
        AuditEvent::RoutingDecision { chose, signals } => format!(
            "{} {} {}",
            kind("route"),
            style::id(&chose.to_string()),
            style::quiet(&format!("({} signals)", signals.len()))
        ),
        // The reason matters as much as the status: a `skipped` with nothing
        // after it is the listing saying a decision was made and refusing to
        // say why.
        AuditEvent::ExtensionLoad {
            ext,
            status,
            problems,
            ..
        } => {
            let status = status.to_string();
            let mut out = format!(
                "{} {} {}",
                kind("load"),
                style::id(&ext.to_string()),
                load_status(&status)
            );
            // One problem per line, indented under the record it belongs to: a
            // `skipped` with nothing after it is the listing saying a decision
            // was made and refusing to say why.
            for problem in problems {
                out.push_str(&format!(
                    "\n{:w$}{}",
                    "",
                    style::quiet(problem),
                    w = KIND_W + 1
                ));
            }
            out
        }
        AuditEvent::Content { action, .. } => {
            format!("{} {}", kind("content"), style::id(&action.to_string()))
        }
        // The person's own action on a session's workspace (decision 0051).
        AuditEvent::PersonAction {
            action,
            session,
            outcome,
            code,
            ..
        } => format!(
            "{} {} {} {}",
            kind("person"),
            style::id(action),
            style::quiet(session),
            style::quiet(
                &code
                    .as_ref()
                    .map_or_else(|| format!("{outcome:?}"), |c| format!("{outcome:?} ({c})"))
            )
        ),
        // `AuditEvent` is `#[non_exhaustive]`. A variant this build does not
        // know how to render is still evidence; print its tag.
        other => format!(
            "{} {}",
            kind("?"),
            style::quiet(&format!("{:?}", other.stream()))
        ),
    }
}

/// The verdict, in the shared first column, coloured by which way it went.
///
/// Padded **before** it is painted: an escape byte has length in a `String` and
/// no width on screen, so a word coloured first and padded after is indented by
/// the size of its own colour codes.
fn verdict_cell(verdict: orrery_audit::Verdict) -> String {
    let cell = format!("{:<w$}", word(verdict), w = KIND_W);
    match verdict {
        orrery_audit::Verdict::Allow => style::good(&cell),
        orrery_audit::Verdict::Deny => style::bad(&cell),
        // An `ask` reached a person, and an unknown verdict is a decision this
        // build cannot name. Neither is wrong, and both are worth looking at.
        _ => style::caution(&cell),
    }
}

/// A load status, coloured the same way a verdict is: `ok` worked, a refusal
/// did not, and everything between is worth a look.
fn load_status(status: &str) -> String {
    match status {
        "ok" | "loaded" => style::good(status),
        "failed" | "refused" => style::bad(status),
        _ => style::caution(status),
    }
}

/// The verdict, in a fixed-width word so the column lines up.
fn word(verdict: orrery_audit::Verdict) -> &'static str {
    match verdict {
        orrery_audit::Verdict::Allow => "allow",
        orrery_audit::Verdict::Ask => "ask",
        orrery_audit::Verdict::Deny => "deny",
        // `Verdict` is `#[non_exhaustive]`; an unknown one is still a decision.
        _ => "?",
    }
}
