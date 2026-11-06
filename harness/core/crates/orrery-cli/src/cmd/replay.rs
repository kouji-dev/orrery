//! `orrery replay` - re-emit a stored session as events.
//!
//! # Cold replay re-encodes
//!
//! Plan 08 open question 3 decided it and this is where it lands. The sqlite
//! backend persists **one** `turn.settled` event per turn: the rich stream a
//! client sees — the text deltas, the tool-call starts, the argument fragments —
//! is produced by the encoder at the hub while the turn runs, and is not
//! written anywhere. Replaying it therefore means re-encoding the *rows*, which
//! is what this module does: `SessionStore::turns` gives the rows back with
//! their kinds intact, and the same [`Publisher`] a live turn narrates through
//! publishes them into the same [`Hub`].
//!
//! The alternative — persisting the encoder stream beside the turns — was
//! rejected: it doubles every write, it puts a rendering concern in the one
//! store that cannot degrade, and it makes the durable record of a session
//! depend on which AG-UI version wrote it. Turns are the record; frames are a
//! view of it.
//!
//! # No model, no key, no network
//!
//! A past session is on disk. Nothing here builds a kernel or a provider, which
//! is why `replay` takes no `--provider` and works in a checkout with no
//! configuration at all.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md` task 8.

use orrery_agui::Frame;
use orrery_client_host::{NoControl, RenderCtx};
use std::collections::HashSet;

use orrery_proto::{CallId, ContentBlock, SessionId, TurnId, Usage};
use orrery_session::{TurnKind, TurnRow};
use orrery_transport::Hub;

use crate::args::Cli;
use crate::exit::{Exit, fail};
use crate::session::Publisher;
use crate::ui;

/// Replay a stored session into the selected renderer.
pub fn dispatch(cli: &Cli, session: &str) -> ! {
    let session: SessionId = session
        .parse()
        .unwrap_or_else(|e| fail(Exit::Usage, format!("`{session}` is not a session id: {e}")));
    let Some(store) = crate::cmd::session::store(cli) else {
        fail(
            Exit::Usage,
            format!(
                "no sessions in {}",
                crate::cmd::session::state_dir(cli).display()
            ),
        );
    };

    let rt = crate::cmd::session::runtime();
    let handle = rt
        .block_on(store.open(session))
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    let rows = rt
        .block_on(store.turns(handle.root))
        .unwrap_or_else(|e| fail(Exit::Kernel, e));

    let catalog = crate::cmd::layers::clients(cli);
    let def = ui::resolve(
        cli.ui.as_deref(),
        crate::cmd::layers::ui_default(cli).as_deref(),
        cli.json,
        ui::stdout_is_tty(),
        &catalog,
    )
    .unwrap_or_else(|e| fail(Exit::Usage, e));

    let mut frames = crate::render::VecFrames::new(encode(&handle.profile, &rows));
    // A package's client is started as a process and served the replay
    // (plan 39 P6).
    // shortcut: the linked renderer runs only while ratatui's `process` package
    // is not installed; drop that branch when P9 unlinks it.
    let Some(factory) = def.factory().cloned() else {
        let admitted = ui::admit(&def, &catalog).unwrap_or_else(|e| fail(Exit::Usage, e));
        let (Some(declared), Some(admitted)) = (def.declared(), admitted) else {
            fail(
                Exit::Usage,
                format!("`{}` has no renderer to draw with", def.label()),
            );
        };
        let opts = admitted.opts(orrery_client_host::Answerers::new());
        crate::cmd::interactive::exit_with(rt.block_on(crate::cmd::interactive::spawned(
            &def.id,
            declared,
            opts,
            &session.to_string(),
            false,
            Box::new(frames),
            std::sync::Arc::new(NoControl),
        )));
    };
    let mut renderer = match factory.open(RenderCtx {
        tty: ui::stdout_is_tty(),
        interactive: false,
        conn: orrery_proto::ConnId::LOCAL,
    }) {
        Ok(renderer) => renderer,
        Err(e) => fail(Exit::Kernel, format!("could not start the renderer: {e}")),
    };

    if let Err(e) = rt.block_on(renderer.render(&mut frames, &NoControl)) {
        fail(Exit::Kernel, e);
    }
    Exit::Ok.exit()
}

/// Turn the rows back into frames, in the order a live turn would have emitted
/// them.
///
/// A **`User` row starts a turn**: that is the one boundary the rows carry
/// unambiguously, because a prompt is the only thing that opens one. Everything
/// after it — the assistant's prose, the tool calls it asked for, the results
/// that came back — belongs to that turn until the next prompt.
///
/// The user's own text is not re-emitted, for the same reason a live run does
/// not emit it: the person typed it, and the frames are what came *back*.
fn encode(profile: &str, rows: &[TurnRow]) -> Vec<Frame> {
    encode_turns(profile, rows, false)
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not replay the session: {e}")))
}

/// [`encode`], for a caller that must not exit: a node putting a session's
/// history in front of a late joiner (platform plan 01 gap 6), or a resumed
/// session's. History is for clients, so each prompt is there as the
/// person's message (decision 0053), before the run it opened; and the
/// files it carried are named on it, not replayed as the answer's text.
pub(crate) fn encode_rows(
    profile: &str,
    rows: &[TurnRow],
    cleared: &HashSet<CallId>,
) -> Result<Vec<Frame>, orrery_transport::ReplayError> {
    encode_with(profile, rows, true, cleared, |_, _| {})
}

/// The name of the frame a kept session's history starts with: what Cloud
/// said about it (`machine`, `offline_since`, `unsynced`, `read_only`).
pub(crate) const KEPT_EVENT: &str = "orrery.kept";

/// A session read from Orrery Cloud while its machine is offline (platform
/// decision 0013 §7): [`KEPT_EVENT`] with `kept`, the screen with `notice` at
/// the top of the thread and the input off (there is nothing to send to),
/// then its turns as [`encode_rows`] has them.
pub(crate) fn encode_kept(
    session: &str,
    rows: &[TurnRow],
    notice: &str,
    kept: serde_json::Value,
) -> Result<Vec<Frame>, orrery_transport::ReplayError> {
    encode_with("kept", rows, true, &HashSet::new(), |hub, publisher| {
        hub.publish_agui(vec![orrery_agui::AguiEvent::Custom {
            name: KEPT_EVENT.to_owned(),
            value: kept,
        }]);
        publisher.declare(crate::view::View::new(
            crate::view::Banner {
                name: "Orrery".to_owned(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                workspace: String::new(),
                trusted: true,
                model: None,
                harness: None,
                branch: None,
                session: Some(session.to_owned()),
            },
            Vec::new(),
        ));
        publisher.ui_notice(
            "kept",
            orrery_proto::Node::new(orrery_proto::NodeKind::Surface {
                surface: orrery_proto::Surface::new(orrery_proto::SurfaceKind::Markdown {
                    value: notice.to_owned(),
                    complete: true,
                }),
            }),
        );
    })
}

/// The rows as frames; `people` adds the person's messages.
fn encode_turns(
    profile: &str,
    rows: &[TurnRow],
    people: bool,
) -> Result<Vec<Frame>, orrery_transport::ReplayError> {
    encode_with(profile, rows, people, &HashSet::new(), |_, _| {})
}

/// What a kept session's input says: there is nothing to send to.
const KEPT_INPUT: &str = "read-only: the machine is offline";

/// [`encode_turns`], with `before` publishing first.
fn encode_with(
    profile: &str,
    rows: &[TurnRow],
    people: bool,
    cleared: &HashSet<CallId>,
    before: impl FnOnce(&Hub, &Publisher),
) -> Result<Vec<Frame>, orrery_transport::ReplayError> {
    // Sized from the rows so the ring cannot swallow the front of a long
    // session: `attach(None)` is an error, not a truncation, if it does.
    let hub = Hub::with_capacity(profile, rows.len().saturating_mul(16).max(1024));
    let publisher = Publisher::new(hub.clone());
    before(&hub, &publisher);

    let mut open: Option<(TurnId, Usage)> = None;
    for row in rows {
        match &row.kind {
            TurnKind::User { input, .. } => {
                if let Some((turn, usage)) = open.take() {
                    publisher.turn_settled(turn, usage);
                }
                if people {
                    let attachments: Vec<serde_json::Value> = input
                        .attachments
                        .iter()
                        .map(|b| {
                            let kind = serde_json::to_value(b)
                                .ok()
                                .and_then(|v| v["t"].as_str().map(str::to_owned))
                                .unwrap_or_else(|| "file".to_owned());
                            serde_json::json!({ "type": kind })
                        })
                        .collect();
                    publisher.user_message_with(row.id, &input.text, &attachments, false);
                    // A declared screen (a kept session's) draws the prompt from its thread.
                    if publisher.declared() {
                        publisher.ui_echo(row.id, &input.text);
                    }
                }
                publisher.turn_started(row.id);
                open = Some((row.id, Usage::default()));
                if !people {
                    for block in &input.attachments {
                        replay_block(&publisher, block);
                    }
                }
            }
            TurnKind::Assistant { content, usage, .. } => {
                let (_, total) = open.get_or_insert_with(|| {
                    publisher.turn_started(row.id);
                    (row.id, Usage::default())
                });
                accumulate(total, usage);
                // One assistant row is one pass, and a pass is its own
                // message — as it was when it streamed.
                publisher.close_message();
                for block in content {
                    replay_block(&publisher, block);
                }
            }
            TurnKind::ToolResult { call, outcome, .. } => {
                if open.is_none() {
                    publisher.turn_started(row.id);
                    open = Some((row.id, Usage::default()));
                }
                described(&publisher, outcome);
                publisher.tool_settled(*call, outcome.clone());
                if cleared.contains(call) {
                    publisher.tool_note(
                        *call,
                        "cleared",
                        crate::session::CLEARED_LONG,
                        crate::session::CLEARED_SHORT,
                    );
                }
            }
            // A summary, a join and a recall all read back as prose, which is
            // exactly what `materialise` hands a model. Replay shows the person
            // the same thing rather than inventing a frame for each.
            TurnKind::Summary { text, .. } => publisher.text(text),
            TurnKind::BranchResult { child, outcome } => {
                publisher.text(&format!("[branch {child} {}]", outcome.tag()));
            }
            TurnKind::Recalled { provider, entries } => {
                for entry in entries {
                    publisher.text(&format!("[{provider}:{}] {}\n", entry.key, entry.text));
                }
            }
            // `TurnKind` is `#[non_exhaustive]`. A row kind this build does not
            // know how to draw is skipped rather than guessed at.
            other => tracing::debug!(kind = other.tag(), "replay skipped an unknown row"),
        }
    }
    if let Some((turn, usage)) = open.take() {
        publisher.turn_settled(turn, usage);
    }
    // A kept session's screen: nothing to send to, after the runs that took the input.
    if publisher.declared() {
        publisher.ui_input(orrery_proto::InputMode::Disabled, KEPT_INPUT);
    }

    hub.attach(None)
}

/// One content block, as the frames that carried it.
fn replay_block(publisher: &Publisher, block: &ContentBlock) {
    match block {
        ContentBlock::Text { text } => publisher.text(text),
        // Reasoning replays as reasoning, which every client folds (decision
        // 0005) — never as answer text.
        ContentBlock::Thinking { text } => publisher.thinking(text),
        ContentBlock::ToolUse { call, name, input } => {
            publisher.tool_started(*call, name);
            if let Ok(args) = serde_json::to_string(input) {
                publisher.tool_args(*call, &args);
            }
        }
        ContentBlock::ToolResult { call, outcome } => {
            described(publisher, outcome);
            publisher.tool_settled(*call, outcome.clone());
        }
        // An image has no frame of its own in this build; saying so beats
        // pretending the turn had nothing in it.
        ContentBlock::Image { media_type, .. } => {
            publisher.text(&format!("[image {media_type}]"));
        }
        _ => {}
    }
}

/// Re-emit what a call **described**, before the result that carries it.
///
/// A live run emits this as its own frame — the extension called `ctx.ui.*`,
/// the kernel-side differ diffed it and published a patch — so a replay that
/// skipped it would produce a different frame sequence from the run it is
/// replaying. The surface is in the stored outcome, so nothing extra had to be
/// persisted for this to be possible.
fn described(publisher: &Publisher, outcome: &orrery_proto::Outcome) {
    if let orrery_proto::Outcome::Ok {
        surface: Some(surface),
        ..
    }
    | orrery_proto::Outcome::Truncated {
        surface: Some(surface),
        ..
    } = outcome
    {
        publisher.surface(surface.clone());
    }
}

/// Add one turn's usage to the running total for the turn being replayed.
fn accumulate(total: &mut Usage, add: &Usage) {
    total.input_tokens = total.input_tokens.saturating_add(add.input_tokens);
    total.output_tokens = total.output_tokens.saturating_add(add.output_tokens);
    total.cache_hits = total.cache_hits.saturating_add(add.cache_hits);
    total.micro_usd = match (total.micro_usd, add.micro_usd) {
        (Some(a), Some(b)) => Some(a.saturating_add(b)),
        (a, b) => a.or(b),
    };
}
