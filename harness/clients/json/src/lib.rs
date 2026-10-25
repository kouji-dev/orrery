//! The `json` Orrery renderer: line-delimited AG-UI events for CI, evals and adapters.
//!
//! It is a renderer like any other — it attaches over a transport, feeds a
//! [`SurfaceStore`] and draws. It just draws in JSON.
//!
//! # It draws everything
//!
//! A human client decides what to show and where: a view binding's `placement`
//! says a surface belongs in a side panel, folded, or not at the top level at
//! all. **The json renderer ignores all of that.** Its reader is a diff, a CI
//! log or an adapter, and a surface that was hidden from a person is exactly the
//! surface a failing test needs to see.
//!
//! # It draws a fallback next to its payload
//!
//! A [`SurfaceKind::Custom`] carries a mandatory fallback so that a client with
//! no renderer for it still shows something true. Nothing checks whether that
//! fallback is any good — a one-word placeholder satisfies the type. So this
//! renderer emits the **rendered fallback** beside the payload on every custom
//! surface, which puts a lazy fallback in front of whoever reads CI (§6.2).
//!
//! Implementation plan: `harness/docs/plans/08-protocol-transport.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::io::Write;

use orrery_agui::Frame;
use orrery_client::{StoreChange, SurfaceStore};
use orrery_proto::{Surface, SurfaceKind};

/// The `t` on a fallback line. Namespaced, so nothing confuses it with an
/// AG-UI event.
pub const FALLBACK_LINE: &str = "orrery.fallback";

/// Line-delimited output.
pub struct JsonRenderer<W: Write> {
    out: W,
    store: SurfaceStore,
}

impl<W: Write> JsonRenderer<W> {
    /// A renderer writing to `out`. Usually stdout.
    pub fn new(out: W) -> Self {
        Self {
            out,
            store: SurfaceStore::new(),
        }
    }

    /// What it has understood so far.
    #[must_use]
    pub fn store(&self) -> &SurfaceStore {
        &self.store
    }

    /// Give the writer back.
    pub fn into_inner(self) -> W {
        self.out
    }

    /// The writer, to flush it.
    pub fn out_mut(&mut self) -> &mut W {
        &mut self.out
    }

    /// Emit one frame, and any fallback it makes visible.
    ///
    /// # Errors
    ///
    /// Whatever the writer said.
    pub fn emit(&mut self, frame: &Frame) -> std::io::Result<()> {
        let line = serde_json::to_string(frame)?;
        writeln!(self.out, "{line}")?;
        for change in self.store.apply(frame) {
            let StoreChange::SurfaceChanged { turn, surface } = change else {
                continue;
            };
            let Some(view) = self.store.turn(&turn).and_then(|t| t.surface(&surface)) else {
                continue;
            };
            // Every custom surface in the tree, not only one that happens to
            // be at the top. An extension composes — a timeline inside a
            // section, a graph beside a table — so a check on `view.kind`
            // alone means the common case never reaches CI, which is the one
            // thing 6.2 asks of this renderer. Phase 4's release train is the
            // case that found it.
            let mut customs = Vec::new();
            collect_customs(&view.kind, &mut customs);
            for (kind, payload, fallback) in customs {
                let line = serde_json::to_string(&serde_json::json!({
                    "t": FALLBACK_LINE,
                    "seq": frame.seq,
                    "turn": turn,
                    "surface": surface,
                    "kind": kind,
                    "payload": payload,
                    "fallback": fallback,
                    "fallback_text": render_text(fallback),
                }))?;
                writeln!(self.out, "{line}")?;
            }
        }
        Ok(())
    }

    /// Emit a whole scenario or replay.
    ///
    /// # Errors
    ///
    /// Whatever the writer said.
    pub fn emit_all<'a>(
        &mut self,
        frames: impl IntoIterator<Item = &'a Frame>,
    ) -> std::io::Result<()> {
        for frame in frames {
            self.emit(frame)?;
        }
        self.out.flush()
    }
}

/// Every `custom` surface in a tree, outermost first.
///
/// A custom surface's fallback may itself hold one — the fallback for a
/// flamegraph could be a simpler graph — so the walk goes through fallbacks as
/// well as through stacks.
fn collect_customs<'a>(
    kind: &'a SurfaceKind,
    out: &mut Vec<(&'a String, &'a serde_json::Value, &'a Surface)>,
) {
    match kind {
        SurfaceKind::Custom {
            kind: name,
            payload,
            fallback,
        } => {
            out.push((name, payload, fallback));
            collect_customs(&fallback.kind, out);
        }
        SurfaceKind::Stack { children, .. } => {
            for child in children {
                collect_customs(&child.kind, out);
            }
        }
        _ => {}
    }
}

/// Flatten a surface to the text a log can carry.
///
/// Deliberately plain: if the only way a fallback reads as useful is with
/// colour and box-drawing, it is not a fallback.
#[must_use]
pub fn render_text(surface: &Surface) -> String {
    match &surface.kind {
        SurfaceKind::Text { value, .. } | SurfaceKind::Markdown { value, .. } => value.clone(),
        SurfaceKind::Table { columns, rows } => {
            let mut out = columns.join(" | ");
            for row in rows {
                out.push('\n');
                out.push_str(
                    &row.iter()
                        .map(|c| c.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" | "),
                );
            }
            out
        }
        SurfaceKind::Tree { nodes } => nodes
            .iter()
            .map(|n| n.label.clone())
            .collect::<Vec<_>>()
            .join("\n"),
        SurfaceKind::Diff { path, hunks } => {
            format!("{path} ({} hunks)", hunks.len())
        }
        SurfaceKind::Progress { label, done, total } => match (done, total) {
            (Some(done), Some(total)) => format!("{label} {done}/{total}"),
            _ => label.clone(),
        },
        SurfaceKind::Stream { id } => format!("<stream {id}>"),
        SurfaceKind::Task { items } => items
            .iter()
            .map(|i| format!("[{:?}] {}", i.status, i.label))
            .collect::<Vec<_>>()
            .join("\n"),
        SurfaceKind::Question {
            prompt, choices, ..
        } => {
            let choices = choices
                .iter()
                .map(|c| c.label.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("{prompt} [{choices}]")
        }
        SurfaceKind::Form { fields, submit } => {
            format!("{} fields, submit `{submit}`", fields.len())
        }
        SurfaceKind::Stack {
            title, children, ..
        } => {
            let mut out = title.clone().unwrap_or_default();
            for child in children {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&render_text(child));
            }
            out
        }
        // A custom surface inside a fallback: its own fallback is what a
        // renderer without either would show.
        SurfaceKind::Custom { fallback, .. } => render_text(fallback),
        other => format!("{other:?}"),
    }
}

/// This renderer, as a contribution.
///
/// The host links it, registers it and then knows nothing else about it:
/// `--json` reaches it by asking the catalog for [`Role::Machine`], never by
/// naming `json`.
pub mod host {
    use std::io::{Stdout, Write, stdout};

    use async_trait::async_trait;
    use orrery_client_host::{
        ClientDef, Control, Frames, RenderCtx, RenderError, Renderer, RendererFactory, Role,
    };

    use crate::JsonRenderer;

    /// The id this renderer registers under.
    pub const ID: &str = "json";

    /// What to register.
    #[must_use]
    pub fn def() -> ClientDef {
        ClientDef::in_process(
            ID,
            "line-delimited events",
            Role::Machine,
            std::sync::Arc::new(Factory),
        )
        // The kernel's own machine output (decision 0040 §3): no manifest, no
        // install, and it sorts after any installed `machine` client.
        .builtin()
    }

    /// Opens a renderer on stdout.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Factory;

    impl RendererFactory for Factory {
        fn open(&self, ctx: RenderCtx) -> Result<Box<dyn Renderer>, RenderError> {
            // No tty check: events on a terminal are exactly as valid as events
            // in a pipe, and a person who typed `--json` at a prompt meant it.
            Ok(Box::new(Emitter {
                inner: JsonRenderer::new(stdout()),
                interactive: ctx.interactive,
            }))
        }
    }

    /// A [`JsonRenderer`] driven by the host's frames.
    struct Emitter {
        inner: JsonRenderer<Stdout>,
        /// Whether to read prompts from stdin.
        interactive: bool,
    }

    #[async_trait]
    impl Renderer for Emitter {
        async fn render(
            &mut self,
            frames: &mut dyn Frames,
            control: &dyn Control,
        ) -> Result<(), RenderError> {
            if self.interactive {
                self.converse(frames, control).await?;
            } else {
                // Watching. Nothing is sent back, because a `run`, an `attach`
                // or a `replay` has nothing to say - and a renderer that
                // submitted on its reader's behalf is how a CI job starts a
                // turn nobody asked for.
                while let Some(frame) = frames.next_frame().await {
                    self.inner.emit(&frame)?;
                }
            }
            self.inner.out_mut().flush()?;
            Ok(())
        }
    }

    impl Emitter {
        /// One line of stdin at a time, one stream of events on stdout.
        ///
        /// A line is one of three things, in this order:
        ///
        /// - `/name [arg]`: a command, the same `/model`, `/providers` and `/help`
        ///   the drawing client's composer sends;
        /// - `{"intent": {"surface": "<id>", "value": …}}`: the answer to a
        ///   question or form a command put up;
        /// - anything else: a prompt.
        ///
        /// The shape a CI job and an adapter want, and it goes through the same
        /// control channel the drawing client's composer does. Stdin closing is
        /// not an abort: every run already started is drawn to its end first,
        /// so `echo hi | orrery --json` prints the answer rather than half of
        /// it. **Started** runs, counted: with a flag instead of a count, the
        /// refusal of a second prompt ended the session with the first still
        /// running, and both were lost.
        // `next = None` below is read by nobody and is not dead: it ends the borrow
        // of `frames` so the next read can take it.
        #[allow(unused_assignments)]
        async fn converse(
            &mut self,
            frames: &mut dyn Frames,
            control: &dyn Control,
        ) -> Result<(), RenderError> {
            let mut lines = stdin_lines();
            let mut in_flight: usize = 0;
            let mut stdin_closed = false;
            // Questions and forms put up and not yet answered. With stdin
            // closed nobody can answer one, so waiting for its run would wait
            // forever: the session ends instead.
            let mut asking = std::collections::HashSet::new();
            // One pending read of the frames, kept across iterations: a read
            // dropped because a line arrived first can drop frames with it.
            let mut next = Some(frames.next_frame());
            loop {
                let mut arrived = None;
                tokio::select! {
                    line = lines.recv(), if !stdin_closed => match line {
                        Some(line) => match read_line(&line) {
                            Line::Nothing => {}
                            Line::Prompt(prompt) => {
                                control.submit(prompt);
                                in_flight += 1;
                            }
                            // `/quit` leaves now, runs in flight or not
                            // (decision 0028): the host closes them, and
                            // `--continue` carries them on. Closing stdin is
                            // the way to wait for them.
                            Line::Command { name, .. } if name == "quit" || name == "exit" => {
                                break;
                            }
                            Line::Command { name, args } => {
                                control.command(&name, args);
                                in_flight += 1;
                            }
                            // An answer continues a run already counted.
                            Line::Intent { surface, value } => {
                                // Answered: closing stdin now must not end the session.
                                asking.remove(&surface);
                                control.intent(&surface, value);
                            }
                            Line::UiIntent {
                                node,
                                action,
                                value,
                            } => control.ui_intent(&node, &action, value),
                        },
                        None => {
                            stdin_closed = true;
                            if in_flight == 0 || !asking.is_empty() {
                                break;
                            }
                        }
                    },
                    frame = next.as_mut().expect("a read is always pending") => {
                        arrived = Some(frame);
                    }
                }
                if let Some(frame) = arrived {
                    next = None;
                    let Some(frame) = frame else { break };
                    // A run ends once: `RUN_FINISHED`, or `RUN_ERROR` alone (decision 0072).
                    let ended = matches!(
                        frame.event,
                        orrery_agui::AguiEvent::RunFinished { .. }
                            | orrery_agui::AguiEvent::RunError { .. }
                    );
                    self.inner.emit(&frame)?;
                    track_asking(&frame.event, &mut asking);
                    if stdin_closed && !asking.is_empty() {
                        break;
                    }
                    if ended {
                        in_flight = in_flight.saturating_sub(1);
                        if stdin_closed && in_flight == 0 {
                            break;
                        }
                    }
                    next = Some(frames.next_frame());
                }
            }
            Ok(())
        }
    }

    /// Keep `asking` to the questions and forms still `pending`: waiting for
    /// an answer. Any other pending surface is only "not started yet".
    fn track_asking(
        event: &orrery_agui::AguiEvent,
        asking: &mut std::collections::HashSet<String>,
    ) {
        use orrery_agui::PatchOp;
        fn asks(kind: &serde_json::Value) -> bool {
            match kind["t"].as_str() {
                Some("question" | "form") => true,
                Some("stack") => kind["children"]
                    .as_array()
                    .is_some_and(|c| c.iter().any(|c| asks(&c["kind"]))),
                _ => false,
            }
        }
        let orrery_agui::AguiEvent::StateDelta { delta } = event else {
            return;
        };
        for op in delta {
            let Some(rest) = op.path().strip_prefix("/surfaces/") else {
                continue;
            };
            let (id, field) = rest.split_once('/').unwrap_or((rest, ""));
            let pending = match (op, field) {
                (PatchOp::Replace { value, .. } | PatchOp::Add { value, .. }, "") => {
                    value["status"] == "pending" && asks(&value["kind"])
                }
                (PatchOp::Replace { value, .. } | PatchOp::Add { value, .. }, "status")
                    if value != "pending" =>
                {
                    false
                }
                (PatchOp::Remove { .. }, "") => false,
                _ => continue,
            };
            if pending {
                asking.insert(id.to_owned());
            } else {
                asking.remove(id);
            }
        }
    }

    #[cfg(test)]
    mod asking {
        use orrery_agui::{AguiEvent, PatchOp};
        use serde_json::json;

        fn delta(op: PatchOp) -> AguiEvent {
            AguiEvent::StateDelta { delta: vec![op] }
        }

        /// A pending question counts until it is answered; a pending tool
        /// call (only "not started") never does.
        #[test]
        fn only_an_unanswered_question_is_asking() {
            let mut asking = std::collections::HashSet::new();
            let add = |id: &str, t: &str| {
                delta(PatchOp::Add {
                    path: format!("/surfaces/{id}"),
                    value: json!({ "status": "pending", "kind": { "t": t } }),
                })
            };
            super::track_asking(&add("tool", "tool-call"), &mut asking);
            assert!(asking.is_empty());
            super::track_asking(&add("q", "question"), &mut asking);
            assert!(asking.contains("q"));
            let answered = delta(PatchOp::Replace {
                path: "/surfaces/q/status".into(),
                value: json!("done"),
            });
            super::track_asking(&answered, &mut asking);
            assert!(asking.is_empty());
        }
    }

    /// What one line of stdin asks for.
    #[derive(Debug, PartialEq)]
    enum Line {
        Nothing,
        Prompt(String),
        Command {
            name: String,
            args: Option<serde_json::Value>,
        },
        Intent {
            surface: String,
            value: serde_json::Value,
        },
        UiIntent {
            node: String,
            action: String,
            value: serde_json::Value,
        },
    }

    fn read_line(line: &str) -> Line {
        let line = line.trim();
        if line.is_empty() {
            return Line::Nothing;
        }
        if let Some(shell) = line.strip_prefix('!') {
            return Line::Command {
                name: "shell".to_owned(),
                args: Some(serde_json::Value::String(shell.trim().to_owned())),
            };
        }
        if let Some(rest) = line.strip_prefix('/') {
            let (name, arg) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                let arg = arg.trim();
                return Line::Command {
                    name: name.to_owned(),
                    args: (!arg.is_empty()).then(|| serde_json::Value::String(arg.to_owned())),
                };
            }
        }
        // An action on a node of the UI document (decision 0002):
        // `{"ui_intent":{"node":…,"action":…,"value":…}}`.
        if line.starts_with('{')
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(line)
            && let Some(act) = value.get("ui_intent")
            && let (Some(node), Some(action)) = (
                act.get("node").and_then(serde_json::Value::as_str),
                act.get("action").and_then(serde_json::Value::as_str),
            )
        {
            return Line::UiIntent {
                node: node.to_owned(),
                action: action.to_owned(),
                value: act.get("value").cloned().unwrap_or(serde_json::Value::Null),
            };
        }
        if line.starts_with('{')
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(line)
            && let Some(intent) = value.get("intent")
            && let Some(surface) = intent.get("surface").and_then(serde_json::Value::as_str)
        {
            return Line::Intent {
                surface: surface.to_owned(),
                value: intent
                    .get("value")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null),
            };
        }
        Line::Prompt(line.to_owned())
    }

    /// Lines of stdin, off the blocking reader and onto the loop.
    fn stdin_lines() -> tokio::sync::mpsc::UnboundedReceiver<String> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { return };
                if tx.send(line).is_err() {
                    return;
                }
            }
        });
        rx
    }

    #[cfg(test)]
    mod lines {
        use super::{Line, read_line};

        #[test]
        fn a_line_is_a_command_an_answer_or_a_prompt() {
            assert_eq!(read_line("   "), Line::Nothing);
            assert_eq!(
                read_line("/providers ollama"),
                Line::Command {
                    name: "providers".to_owned(),
                    args: Some(serde_json::json!("ollama"))
                }
            );
            assert_eq!(
                read_line("/model"),
                Line::Command {
                    name: "model".to_owned(),
                    args: None
                }
            );
            assert_eq!(
                read_line(r#"{"intent":{"surface":"s-1","value":{"choice":"a"}}}"#),
                Line::Intent {
                    surface: "s-1".to_owned(),
                    value: serde_json::json!({ "choice": "a" })
                }
            );
            assert_eq!(
                read_line(r#"{"ui_intent":{"node":"trust","action":"select","value":"yes"}}"#),
                Line::UiIntent {
                    node: "trust".to_owned(),
                    action: "select".to_owned(),
                    value: serde_json::json!("yes")
                }
            );
            // A path is not a command, and JSON that is not an intent is a
            // prompt like any other.
            assert_eq!(read_line("/usr/bin"), Line::Prompt("/usr/bin".to_owned()));
            assert_eq!(
                read_line(r#"{"a":1}"#),
                Line::Prompt(r#"{"a":1}"#.to_owned())
            );
            assert_eq!(read_line("hello"), Line::Prompt("hello".to_owned()));
        }
    }
}
