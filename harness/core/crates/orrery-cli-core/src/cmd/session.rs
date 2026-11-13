//! `orrery session` - list, show and remove stored sessions.
//!
//! # No kernel, no provider
//!
//! These commands open the session database and nothing else: history is a
//! file, and asking what is in it must not need a model. That is why they build
//! a store directly rather than a [`Session`](crate::session::Session), and why
//! their tests pass no `--provider`.
//!
//! `list` is [`SessionStore::list_sessions`], which landed with this command —
//! before it the trait could only answer about a session you could already
//! name. `show` is one `materialise` on the root branch. `rm` is
//! [`SessionStore::delete`], which landed the same way: plan 02 open question 2
//! asked whether retention should trim turns or drop sessions, and the answer
//! is **whole sessions only** — so the trait grew `delete(session)` and nothing
//! that could take a turn out of the middle of one.
//!
//! Implementation plan: `harness/docs/plans/02-session-store.md` (the store) and
//! `harness/docs/plans/17-cli.md` task 7 (the command).

use std::path::PathBuf;
use std::sync::Arc;

use orrery_proto::{ContentBlock, SessionId, TokenBudget};
use orrery_session::algebra::CharsOverFour;
use orrery_session::{SessionStore, SessionSummary};

use crate::args::{Cli, SessionCommand};
use crate::cmd::layers;
use crate::exit::{Exit, fail, fail_with};
use crate::style;

/// Dispatch a `session` subcommand.
pub fn dispatch(cli: &Cli, command: &SessionCommand) -> ! {
    match command {
        SessionCommand::List => list(cli),
        SessionCommand::Show { id, agent } => show(cli, id, agent.as_deref()),
        SessionCommand::Compact { id, keep, prompt } => {
            crate::cmd::context::compact(cli, id, *keep, prompt.clone())
        }
        SessionCommand::Rm { id, yes } => rm(cli, id, *yes),
    }
}

/// Where the database is, given the flags. Defaults to `<workspace>/.orrery`,
/// the same default `cmd::setup` uses, so `run` and `session list` agree
/// without either reading the other's code.
pub(crate) fn state_dir(cli: &Cli) -> PathBuf {
    cli.state_dir.clone().unwrap_or_else(|| {
        let workspace = cli.workspace.clone().unwrap_or_else(|| {
            std::env::current_dir()
                .unwrap_or_else(|e| fail(Exit::Usage, format!("no workspace: {e}")))
        });
        workspace.join(".orrery")
    })
}

/// Open the store, or exit. Answering "which sessions are there" must not
/// *create* a database, so a store that is not there yet is `None` rather than
/// an empty file written into somebody's workspace.
pub(crate) fn store(cli: &Cli) -> Option<Arc<dyn SessionStore>> {
    let dir = state_dir(cli);
    if !dir.join("sessions.db").exists() {
        return None;
    }
    match orrery_harness::features::open_store(&dir) {
        Ok(store) => Some(store),
        Err(e) => fail(Exit::Kernel, format!("{}: {e}", dir.display())),
    }
}

pub(crate) fn runtime() -> tokio::runtime::Runtime {
    // Two workers: a store read is I/O, and one per core costs threads for nothing.
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("no runtime: {e}")))
}

/// One session per line, newest first, in columns under a header.
///
/// The header is the change that matters: four fields in a row with nothing
/// naming them is four things a person has to guess at, and `{:>4} turns` was a
/// guess at how wide a turn count gets rather than a measurement.
///
/// Every width is measured on the **unpainted** text and the padding applied
/// **before** the paint. An escape byte has length in a `String` and no width
/// on screen, so a cell padded after painting is indented by the size of its
/// own colour codes and the column bends.
fn list(cli: &Cli) -> ! {
    let Some(store) = store(cli) else {
        nothing_stored(cli)
    };
    let sessions = runtime()
        .block_on(store.list_sessions())
        .unwrap_or_else(|e| fail(Exit::Kernel, e));

    if sessions.is_empty() {
        nothing_stored(cli);
    }
    // `--json` first and alone: its stdout is somebody's parser, so it is never
    // coloured, never given a header and never reordered.
    if layers::wants_json(cli) {
        for s in &sessions {
            println!("{}", summary_json(s));
        }
        Exit::Ok.exit();
    }

    let rows: Vec<[String; 4]> = sessions
        .iter()
        .map(|s| {
            [
                s.session.to_string(),
                s.turns.to_string(),
                s.profile.clone(),
                s.workspace.clone(),
            ]
        })
        .collect();
    let session_w = column(&rows, 0, "SESSION");
    let turns_w = column(&rows, 1, "TURNS");
    let profile_w = column(&rows, 2, "PROFILE");

    println!(
        "{}  {}  {}  {}",
        style::strong(&format!("{:<w$}", "SESSION", w = session_w)),
        style::strong(&format!("{:>w$}", "TURNS", w = turns_w)),
        style::strong(&format!("{:<w$}", "PROFILE", w = profile_w)),
        style::strong("WORKSPACE")
    );
    for row in &rows {
        println!(
            "{}  {}  {}  {}",
            style::id(&format!("{:<w$}", row[0], w = session_w)),
            style::quiet(&format!("{:>w$}", row[1], w = turns_w)),
            style::id(&format!("{:<w$}", row[2], w = profile_w)),
            style::path(&row[3])
        );
    }
    Exit::Ok.exit()
}

/// How wide a column has to be: its widest cell, or its own header.
fn column(rows: &[[String; 4]], index: usize, header: &str) -> usize {
    rows.iter()
        .map(|r| r[index].len())
        .chain([header.len()])
        .max()
        .unwrap_or(0)
}

/// No store, or nothing in it.
///
/// An empty answer rather than a failure, so it exits 0 - but it says where it
/// looked, because "no sessions" and "no sessions *here*" are different facts
/// and only the second one is useful.
fn nothing_stored(cli: &Cli) -> ! {
    style::Report::warning("no sessions recorded")
        .step("run a turn", "orrery run -p \"...\"")
        .note(format!("looked in {}", state_dir(cli).display()))
        .eprint();
    Exit::Ok.exit()
}

fn summary_json(s: &SessionSummary) -> serde_json::Value {
    serde_json::json!({
        "session": s.session.to_string(),
        "workspace": s.workspace,
        "profile": s.profile,
        "created_at": s.created_at,
        "turns": s.turns,
    })
}

/// The branch a sub-agent's thread lives on, from the session's
/// `agent.spawned` entries, with its creator and task.
///
/// Refused, naming the agents there are, when the session has none by that
/// name: a person who typed the id wrong is told what to type instead.
fn agent_branch(
    rt: &tokio::runtime::Runtime,
    store: &dyn SessionStore,
    session: SessionId,
    agent: &str,
) -> (orrery_proto::BranchId, String, String) {
    let entries = rt
        .block_on(store.entries(session, None))
        .unwrap_or_default();
    let mut known = Vec::new();
    for e in entries {
        if let orrery_session::EntryKind::AgentSpawned {
            id,
            parent,
            branch,
            task,
            ..
        } = e.kind
        {
            if id == agent {
                return (branch, parent, task);
            }
            known.push(id);
        }
    }
    let report = style::Report::failure(format!("no agent `{agent}` in session {session}"));
    let report = if known.is_empty() {
        report.note("this session spawned no sub-agents: drop --agent for the main thread")
    } else {
        report
            .step(
                "show one of its agents",
                format!("orrery session show {session} --agent {}", known[0]),
            )
            .note(format!("its agents: {}", known.join(", ")))
    };
    fail_with(Exit::Usage, &report)
}

/// The session's header and its transcript — the main thread, or with
/// `--agent` a sub-agent's own (decision 0030).
fn show(cli: &Cli, id: &str, agent: Option<&str>) -> ! {
    let session: SessionId = id
        .parse()
        .unwrap_or_else(|e| fail(Exit::Usage, format!("`{id}` is not a session id: {e}")));
    let Some(store) = store(cli) else {
        fail(
            Exit::Usage,
            format!("no sessions in {}", state_dir(cli).display()),
        );
    };

    let rt = runtime();
    let handle = rt
        .block_on(store.open(session))
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    let spawned = agent.map(|a| (a, agent_branch(&rt, &*store, handle.session, a)));
    let branch = spawned.as_ref().map_or(handle.root, |(_, (b, _, _))| *b);
    let view = rt
        .block_on(store.materialise(
            branch,
            TokenBudget {
                max: u64::MAX,
                reserve: 0,
            },
            &CharsOverFour,
        ))
        .unwrap_or_else(|e| fail(Exit::Kernel, e));
    // What the top of the prompt was, each time it changed (decision 0115 §2).
    let tops: Vec<(String, serde_json::Value)> = rt
        .block_on(store.entries(handle.session, None))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| match e.kind {
            orrery_session::EntryKind::ContextTop {
                reason, sections, ..
            } => Some((reason, sections)),
            _ => None,
        })
        .collect();

    if layers::wants_json(cli) {
        let mut out = serde_json::json!({
            "session": handle.session.to_string(),
            "workspace": handle.workspace,
            "profile": handle.profile,
            "branches": handle.branches.len(),
            "watermark": view.watermark.map(|s| s.0),
            "messages": view.messages,
            "tops": tops
                .iter()
                .map(|(reason, sections)| serde_json::json!({ "reason": reason, "sections": sections }))
                .collect::<Vec<_>>(),
        });
        if let Some((agent, (_, parent, task))) = &spawned {
            out["agent"] = serde_json::json!({ "id": agent, "parent": parent, "task": task });
        }
        println!("{out}");
        Exit::Ok.exit();
    }

    // One label column, so the values start in the same place. They did not:
    // `session {}` and `profile   {}` were hand-spaced, and the block read as a
    // ragged edge with a gutter down the middle of it.
    let field = |label: &str| style::strong(&format!("{label:<9}"));
    println!(
        "{} {}",
        field("session"),
        style::id(&handle.session.to_string())
    );
    println!("{} {}", field("workspace"), style::path(&handle.workspace));
    println!("{} {}", field("profile"), style::id(&handle.profile));
    println!(
        "{} {}",
        field("branches"),
        style::quiet(&handle.branches.len().to_string())
    );
    if let Some((agent, (_, parent, task))) = &spawned {
        println!(
            "{} {} {}",
            field("agent"),
            style::id(agent),
            style::quiet(&format!("(spawned by {parent})"))
        );
        println!(
            "{} {}",
            field("task"),
            task.lines().next().unwrap_or_default()
        );
    }
    for (reason, sections) in &tops {
        let names: Vec<&str> = sections
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["name"].as_str())
            .collect();
        println!(
            "{} {} {}",
            field("top"),
            style::id(reason),
            style::quiet(&names.join(", "))
        );
    }
    if let Some(mark) = view.watermark {
        println!(
            "{} {}",
            field("compacted"),
            style::quiet(&format!("up to {}", mark.0))
        );
    }
    println!();
    // The role is a column too, so a transcript reads down its left edge as who
    // said what instead of as a wall with colons in it.
    for message in &view.messages {
        let role = format!("{:?}", message.role).to_lowercase();
        let role = style::strong(&format!("{role:>9}"));
        for block in &message.content {
            match block {
                ContentBlock::Text { text } => println!("{role}  {text}"),
                ContentBlock::ToolUse { name, call, input } => println!(
                    "{role}  {} {} {} {}",
                    style::quiet("tool"),
                    style::id(name),
                    one_line(&input.to_string(), 120),
                    style::quiet(&call.to_string())
                ),
                ContentBlock::ToolResult { call, outcome } => println!(
                    "{role}  {} {} {}",
                    style::quiet("result"),
                    outcome_line(outcome),
                    style::quiet(&call.to_string())
                ),
                other => println!("{role}  {}", style::quiet(block_word(other))),
            }
        }
    }
    Exit::Ok.exit()
}

/// `text` on one line, at most `max` characters.
fn one_line(text: &str, max: usize) -> String {
    let flat = text.replace(['\r', '\n'], " ");
    if flat.chars().count() > max {
        format!("{}…", flat.chars().take(max - 1).collect::<String>())
    } else {
        flat
    }
}

/// How a tool call went, in a few words: `ok: …`, `failed: …`.
fn outcome_line(outcome: &orrery_proto::Outcome) -> String {
    use orrery_proto::Outcome;
    match outcome {
        Outcome::Ok { value: Some(v), .. } => {
            let text = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            format!("ok: {}", one_line(&text, 120))
        }
        Outcome::Ok { .. } => "ok".to_owned(),
        Outcome::Failed { code, message } => {
            format!("failed ({code}): {}", one_line(message.trim(), 120))
        }
        Outcome::Denied { .. } => "denied".to_owned(),
        Outcome::Truncated { .. } => "truncated".to_owned(),
        Outcome::Cancelled { .. } => "cancelled".to_owned(),
        _ => "ended".to_owned(),
    }
}

fn block_word(block: &ContentBlock) -> &'static str {
    match block {
        ContentBlock::Text { .. } => "text",
        ContentBlock::ToolUse { .. } => "tool",
        ContentBlock::ToolResult { .. } => "result",
        _ => "block",
    }
}

/// Delete one session, for good.
///
/// Two things guard it, and they guard different mistakes. `--yes` is required
/// because history is the one thing the harness cannot reconstruct and a script
/// that meant to type `show` should not lose a transcript to a typo. And the
/// unit is the **whole session**: there is no flag here that trims turns,
/// because a session with a hole in it reads as a complete record and is not
/// one.
fn rm(cli: &Cli, id: &str, yes: bool) -> ! {
    let session: SessionId = id
        .parse()
        .unwrap_or_else(|e| fail(Exit::Usage, format!("`{id}` is not a session id: {e}")));
    if !yes {
        fail_with(
            Exit::Usage,
            &style::Report::failure(format!("refusing to delete {session}"))
                .step("confirm it", format!("orrery session rm {session} --yes"))
                .note("history cannot be reconstructed: it is the one thing the harness keeps and cannot rebuild"),
        );
    }
    let Some(store) = store(cli) else {
        fail(
            Exit::Usage,
            format!("no sessions in {}", state_dir(cli).display()),
        );
    };
    runtime()
        .block_on(store.delete(session))
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    // What its tools printed goes with it (decision 0119).
    let _ = std::fs::remove_dir_all(state_dir(cli).join("output").join(session.to_string()));

    if layers::wants_json(cli) {
        println!("{}", serde_json::json!({ "deleted": session.to_string() }));
    } else {
        eprintln!(
            "{} deleted {}",
            style::good("orrery:"),
            style::id(&session.to_string())
        );
    }
    Exit::Ok.exit()
}
