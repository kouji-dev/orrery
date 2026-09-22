//! One [`SurfaceKind::Question`], put to the person at the terminal.
//!
//! # Why a surface, and not a `println!`
//!
//! Every other question this system asks is a surface: the ratatui client has
//! a `question` widget, the Ink client has a `<QuestionSurface>`, and both
//! start their cursor on the surface's own `default`. A question the bare CLI
//! invented in `println!`s would be a fourth thing that looks like a question,
//! drawn by a fourth piece of code, agreeing with the other three by accident
//! — and it would be invisible to every client that is not this one.
//!
//! So the asker builds a [`Surface`] and hands it here, and [`through`] puts it
//! to **whichever renderer the client registry says is active** — the same one
//! the session itself would draw in. The surface goes out as the frames a
//! question always arrives on, and the answer comes back the way a client's
//! answer always comes back: as a [`Control::intent`].
//!
//! [`question`] is the fallback, for a build with no renderer linked in and for
//! a client that has to attach to a kernel that does not exist yet. It draws
//! the same surface at the bare terminal.
//!
//! # What it draws
//!
//! A `Question` on its own, or a [`SurfaceKind::Stack`] whose children set it
//! up — text above, the question last. That shape is what lets a question carry
//! the facts it is about (the files that will load, the capabilities being
//! granted) in surfaces a client can lay out, rather than in a prompt string
//! with newlines in it.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use orrery_agui::{AguiEvent, Frame, PatchOp};
use orrery_client_host::{ClientDef, Control, Frames, RenderCtx};
use orrery_proto::{Choice, SessionId, Status, Surface, SurfaceId, SurfaceKind, TextStyle, TurnId};
use tokio::sync::Notify;

use crate::style;

/// Why nothing was answered.
#[derive(Debug, PartialEq, Eq)]
pub enum Unanswered {
    /// There is no question in this surface to ask.
    NotAQuestion,
    /// Input ended before the question was answered. Somebody who cannot
    /// answer has not answered; it is not a silent pick of the default.
    InputEnded,
    /// What was typed is not one of the offered answers.
    NotOffered(String),
    /// This client cannot be the one to ask: nothing is linked in, it only
    /// attaches to a kernel, or it would not open.
    NoRenderer(String),
}

impl std::fmt::Display for Unanswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAQuestion => f.write_str("there is no question here to answer"),
            Self::InputEnded => {
                f.write_str("input ended before the question was answered; nothing was stored")
            }
            Self::NotOffered(typed) => write!(f, "`{typed}` is not one of the offered answers"),
            Self::NoRenderer(why) => write!(f, "there is nothing to draw the question in: {why}"),
        }
    }
}

/// Ask through the renderer the client registry says is active.
///
/// # Why this and not a menu of our own
///
/// A question drawn by whoever happens to be calling is a question only that
/// caller's terminal can show. This one goes out as the frames a question
/// always arrives on — `RUN_STARTED`, a `STATE_DELTA` putting the surface at
/// `/surfaces/<id>`, then the status and `RUN_FINISHED` that close it — so the
/// ratatui client draws it with its `question` widget, the Ink client with
/// `<QuestionSurface>`, and a client nobody has written yet draws it with
/// whatever it draws questions with. Nothing here knows which one it got.
///
/// The answer comes back the only way a client may ever write: as an
/// [`intent`](Control::intent). It is then **checked against the offered
/// choices** — a value the question did not offer is not an answer, whoever
/// sent it.
///
/// # Errors
///
/// [`Unanswered::NoRenderer`] when this client cannot be the one to ask, which
/// is the caller's cue to fall back to [`question`]. [`Unanswered::InputEnded`]
/// when the renderer stopped without an answer: somebody who quit, or pressed
/// `^C`, has not said yes.
pub fn through(def: &ClientDef, surface: &Surface) -> Result<String, Unanswered> {
    let (_, _, choices, _) = parts(surface).ok_or(Unanswered::NotAQuestion)?;
    let choices = choices.to_vec();

    // A described client attaches to a running kernel over an endpoint. There
    // is none here — this is asked *before* a session exists — and spawning one
    // would be spawning something that waits forever.
    let Some(factory) = def.factory().cloned() else {
        return Err(Unanswered::NoRenderer(format!(
            "`{}` attaches to a running kernel, and this is asked before there is one",
            def.id
        )));
    };
    let mut renderer = factory
        .open(RenderCtx {
            tty: crate::ui::stdout_is_tty(),
            interactive: true,
        })
        .map_err(|e| Unanswered::NoRenderer(e.to_string()))?;

    let id = SurfaceId::new();
    let answered = Arc::new(Notify::new());
    let answer: Arc<Mutex<Option<serde_json::Value>>> = Arc::new(Mutex::new(None));
    let control = AskControl {
        surface: id.to_string(),
        answer: Arc::clone(&answer),
        answered: Arc::clone(&answered),
    };
    let mut frames = AskFrames::new(surface, id, Arc::clone(&answered));

    // `render` is a stream that draws until the frames stop, and this is the
    // synchronous side of the binary — the same `block_on` `replay` uses.
    crate::cmd::session::runtime()
        .block_on(renderer.render(&mut frames, &control))
        .map_err(|e| Unanswered::NoRenderer(e.to_string()))?;

    let value = answer
        .lock()
        .ok()
        .and_then(|mut held| held.take())
        .ok_or(Unanswered::InputEnded)?;
    chosen(&value, &choices).ok_or_else(|| Unanswered::NotOffered(value.to_string()))
}

/// What an intent carries, as one of the offered choices.
///
/// Two shapes, because the two clients send two: ratatui sends
/// `{"choice": "<value>"}` and Ink sends the bare string. Both are read, and so
/// is a `multi` answer's first pick, so a client that ticks one box is not
/// misheard as having answered nothing.
fn chosen(value: &serde_json::Value, choices: &[Choice]) -> Option<String> {
    fn first(value: &serde_json::Value) -> Option<String> {
        value
            .as_array()
            .and_then(|a| a.first())
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    }
    let raw = match value {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Array(_) => first(value),
        serde_json::Value::Object(map) => map
            .get("choice")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .or_else(|| map.get("choices").and_then(first)),
        _ => None,
    }?;
    // Offered, or not an answer.
    choices
        .iter()
        .find(|c| c.value == raw)
        .map(|c| c.value.clone())
}

/// The answer, on its way back from whoever drew the question.
struct AskControl {
    surface: String,
    answer: Arc<Mutex<Option<serde_json::Value>>>,
    answered: Arc<Notify>,
}

impl Control for AskControl {
    fn intent(&self, surface: &str, value: serde_json::Value) {
        // One question is open. An intent about anything else is about a
        // surface this ask did not put up.
        if surface != self.surface {
            return;
        }
        if let Ok(mut held) = self.answer.lock() {
            *held = Some(value);
        }
        self.answered.notify_one();
    }

    /// `^C`. The frames stop, and nothing was answered — which is not a `no`,
    /// it is somebody who did not answer.
    fn cancel(&self) {
        self.answered.notify_one();
    }
}

/// Which part of the one-question stream we are in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The question has not gone out yet.
    Opening,
    /// It has, and we are parked until somebody answers.
    Waiting,
    /// They did; the frames that close the surface are going out.
    Closing,
    /// There are no more.
    Done,
}

/// One question, as frames.
///
/// The parking is the whole point. A renderer draws until the frames stop, so
/// frames that stopped straight away would close the question before it could
/// be read: [`Frames::next_batch`] waits on the same `Notify` the intent fires.
struct AskFrames {
    pending: VecDeque<Frame>,
    opening: Vec<Frame>,
    closing: Vec<Frame>,
    answered: Arc<Notify>,
    phase: Phase,
}

impl AskFrames {
    fn new(surface: &Surface, id: SurfaceId, answered: Arc<Notify>) -> Self {
        let thread_id = SessionId::new().to_string();
        let run_id = TurnId::new().to_string();
        let pointer = orrery_agui::surface_pointer(id);

        // The id is what makes an answer addressable: a client's `intent` names
        // the surface it is about, and a surface with no id can be drawn but
        // never answered.
        let mut open = surface.clone();
        open.id = Some(id);
        open.status = Some(Status::Running);

        let opening = vec![
            frame(
                1,
                AguiEvent::RunStarted {
                    thread_id: thread_id.clone(),
                    run_id: run_id.clone(),
                },
            ),
            frame(
                2,
                AguiEvent::StateDelta {
                    delta: vec![PatchOp::Replace {
                        path: pointer.clone(),
                        value: serde_json::to_value(&open).unwrap_or(serde_json::Value::Null),
                    }],
                },
            ),
        ];
        let closing = vec![
            frame(
                3,
                AguiEvent::StateDelta {
                    delta: vec![PatchOp::Replace {
                        path: format!("{pointer}/status"),
                        value: serde_json::json!("done"),
                    }],
                },
            ),
            frame(
                4,
                AguiEvent::RunFinished {
                    thread_id,
                    run_id,
                    result: None,
                },
            ),
        ];
        Self {
            pending: VecDeque::new(),
            opening,
            closing,
            answered,
            phase: Phase::Opening,
        }
    }

    async fn pull(&mut self) -> Vec<Frame> {
        match self.phase {
            Phase::Opening => {
                self.phase = Phase::Waiting;
                std::mem::take(&mut self.opening)
            }
            Phase::Waiting => {
                self.answered.notified().await;
                self.phase = Phase::Closing;
                std::mem::take(&mut self.closing)
            }
            Phase::Closing => {
                self.phase = Phase::Done;
                Vec::new()
            }
            Phase::Done => Vec::new(),
        }
    }
}

#[async_trait]
impl Frames for AskFrames {
    async fn next_frame(&mut self) -> Option<Frame> {
        loop {
            if let Some(frame) = self.pending.pop_front() {
                return Some(frame);
            }
            let batch = self.pull().await;
            if batch.is_empty() {
                return None;
            }
            self.pending.extend(batch);
        }
    }

    async fn next_batch(&mut self) -> Vec<Frame> {
        if !self.pending.is_empty() {
            return self.pending.drain(..).collect();
        }
        self.pull().await
    }
}

fn frame(seq: u64, event: AguiEvent) -> Frame {
    Frame {
        seq,
        merged_from: None,
        event,
    }
}

/// Ask at the bare terminal, when nothing else can.
///
/// The fallback [`through`] names: a build with no renderer linked in, a client
/// that only attaches to a kernel, and `auth login` answered down a pipe. It
/// draws the same [`Surface`] the registered clients draw.
///
/// The question and everything around it goes to **stderr**: stdout is the
/// command's answer, and a question is not part of an answer somebody may be
/// piping somewhere.
///
/// Whether there is anybody to ask is **the caller's** question, not this
/// one's: `auth login` is answered down a pipe on purpose, and the trust
/// prompt refuses to ask unless there is a terminal. Both are right, and only
/// the caller knows which it is.
///
/// # Errors
///
/// [`Unanswered`], for each of the reasons there is no answer.
pub fn question(surface: &Surface) -> Result<String, Unanswered> {
    let (context, prompt, choices, default) = parts(surface).ok_or(Unanswered::NotAQuestion)?;

    // Pressing Enter picks the surface's own default, exactly as the cursor in
    // the ratatui and Ink widgets starts there. Falling back to the first
    // choice is what a question with no default has always meant.
    let at = default
        .and_then(|value| choices.iter().position(|c| c.value == *value))
        .unwrap_or(0);

    let mut err = std::io::stderr();
    let _ = draw(&mut err, &context, prompt, choices, at);
    let _ = err.flush();

    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => {
            let _ = writeln!(err);
            return Err(Unanswered::InputEnded);
        }
        Ok(_) => {}
    }
    let _ = writeln!(err);

    let typed = line.trim();
    if typed.is_empty() {
        return Ok(choices[at].value.clone());
    }
    if let Some(choice) = typed
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|n| choices.get(n))
    {
        return Ok(choice.value.clone());
    }
    // Somebody who typed the value, or its label, meant it.
    choices
        .iter()
        .find(|c| c.value.eq_ignore_ascii_case(typed) || c.label.eq_ignore_ascii_case(typed))
        .map(|c| c.value.clone())
        .ok_or_else(|| Unanswered::NotOffered(typed.to_owned()))
}

/// Write it: the prompt, the facts under it, the answers, the cursor.
///
/// Takes its sink so a test can read back what a person would see. Nothing
/// coloured is ever read back — this is written, and the answer comes off
/// stdin as its own bytes.
fn draw(
    out: &mut dyn Write,
    context: &[String],
    prompt: &str,
    choices: &[Choice],
    at: usize,
) -> std::io::Result<()> {
    writeln!(out)?;
    writeln!(out, "{}", style::strong(prompt))?;
    for line in context {
        writeln!(out, "  {line}")?;
    }
    if !context.is_empty() {
        writeln!(out)?;
    }
    for (n, choice) in choices.iter().enumerate() {
        writeln!(
            out,
            "  {} {}",
            style::command(&format!("{})", n + 1)),
            choice.label
        )?;
    }
    write!(
        out,
        "{}",
        style::quiet(&format!(
            "[1-{}, default {}]: ",
            choices.len(),
            at.saturating_add(1)
        ))
    )
}

/// The lines above the question, the prompt, the choices, and the default.
type Parts<'a> = (Vec<String>, &'a str, &'a [Choice], Option<&'a String>);

fn parts(surface: &Surface) -> Option<Parts<'_>> {
    match &surface.kind {
        SurfaceKind::Question { .. } => {
            let (prompt, choices, default) = question_parts(&surface.kind)?;
            Some((Vec::new(), prompt, choices, default))
        }
        // Text above, the question last: the shape a question with facts
        // attached takes, and the one every client lays out as a column.
        SurfaceKind::Stack { children, .. } => {
            let (last, above) = children.split_last()?;
            let (prompt, choices, default) = question_parts(&last.kind)?;
            let context = above.iter().filter_map(|c| line_of(&c.kind)).collect();
            Some((context, prompt, choices, default))
        }
        _ => None,
    }
}

fn question_parts(kind: &SurfaceKind) -> Option<(&str, &[Choice], Option<&String>)> {
    match kind {
        SurfaceKind::Question {
            prompt,
            choices,
            default,
            ..
        } if !choices.is_empty() => Some((prompt.as_str(), choices.as_slice(), default.as_ref())),
        _ => None,
    }
}

/// One line of context, styled the way its [`TextStyle`] means it.
fn line_of(kind: &SurfaceKind) -> Option<String> {
    match kind {
        SurfaceKind::Text { value, style } => Some(match style {
            Some(TextStyle::Code) => style::path(value),
            Some(TextStyle::Muted) => style::quiet(value),
            Some(TextStyle::Emphasis) => style::strong(value),
            Some(TextStyle::Warning) => style::caution(value),
            Some(TextStyle::Error) => style::bad(value),
            Some(TextStyle::Success) => style::good(value),
            _ => value.clone(),
        }),
        SurfaceKind::Markdown { value, .. } => Some(value.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod through_a_client {
    use std::sync::Arc;

    use async_trait::async_trait;
    use orrery_agui::{AguiEvent, PatchOp};
    use orrery_client_host::{
        ClientDef, Control, Frames, RenderCtx, RenderError, Renderer, RendererFactory, Role,
    };
    use orrery_proto::{Choice, Surface, SurfaceKind};

    use super::{Unanswered, through};

    /// A client that draws nothing and answers a question the way a real one
    /// does: it reads the surface off the frames, and sends back an `intent`
    /// naming that surface's id.
    struct Scripted {
        /// What to answer with, or `None` to quit without answering.
        answer: Option<serde_json::Value>,
    }

    #[async_trait]
    impl Renderer for Scripted {
        async fn render(
            &mut self,
            frames: &mut dyn Frames,
            control: &dyn Control,
        ) -> Result<(), RenderError> {
            let mut asked: Option<String> = None;
            while let Some(frame) = frames.next_frame().await {
                // The surface arrives as a replace at `/surfaces/<id>`, which
                // is how every client learns of one.
                if let AguiEvent::StateDelta { delta } = &frame.event {
                    for op in delta {
                        if let PatchOp::Replace { path, value } = op {
                            if let Some(id) = path.strip_prefix("/surfaces/") {
                                if value.get("kind").and_then(|k| k.get("t"))
                                    == Some(&serde_json::json!("question"))
                                {
                                    asked = Some(id.to_owned());
                                }
                            }
                        }
                    }
                }
                match (asked.as_deref(), self.answer.take()) {
                    (Some(id), Some(answer)) => control.intent(id, answer),
                    // Asked, and not answering: the person pressed `^C`. The
                    // frames only end on an answer or a cancel, so a client
                    // that merely stopped reading would wait forever.
                    (Some(_), None) => control.cancel(),
                    (None, answer) => self.answer = answer,
                }
                asked = None;
            }
            Ok(())
        }
    }

    struct Opens(Option<serde_json::Value>);

    impl RendererFactory for Opens {
        fn open(&self, _ctx: RenderCtx) -> Result<Box<dyn Renderer>, RenderError> {
            Ok(Box::new(Scripted {
                answer: self.0.clone(),
            }))
        }
    }

    fn client(answer: Option<serde_json::Value>) -> ClientDef {
        ClientDef::in_process(
            "scripted",
            "a test client",
            Role::Human,
            Arc::new(Opens(answer)),
        )
    }

    fn surface() -> Surface {
        Surface::new(SurfaceKind::Question {
            prompt: "Do you trust this workspace?".to_owned(),
            choices: vec![
                Choice {
                    value: "yes".to_owned(),
                    label: "Yes".to_owned(),
                },
                Choice {
                    value: "no".to_owned(),
                    label: "No".to_owned(),
                },
            ],
            multi: false,
            free: false,
            default: Some("no".to_owned()),
            deadline_ms: None,
        })
    }

    /// The shape ratatui sends.
    #[test]
    fn an_intent_carrying_an_object_is_the_answer() {
        let answer = through(
            &client(Some(serde_json::json!({ "choice": "yes" }))),
            &surface(),
        );
        assert_eq!(answer, Ok("yes".to_owned()));
    }

    /// The shape Ink sends. Both are read, because both are sent.
    #[test]
    fn an_intent_carrying_a_bare_string_is_the_answer_too() {
        let answer = through(&client(Some(serde_json::json!("no"))), &surface());
        assert_eq!(answer, Ok("no".to_owned()));
    }

    /// An intent is data from a client, and a client may send anything. A value
    /// the question did not offer is not an answer to it.
    #[test]
    fn a_value_that_was_not_offered_is_not_an_answer() {
        let answer = through(&client(Some(serde_json::json!("maybe"))), &surface());
        assert!(
            matches!(answer, Err(Unanswered::NotOffered(_))),
            "{answer:?}"
        );
    }

    /// Quitting is not answering. The caller must not read this as the safe
    /// choice having been picked — it stores nothing.
    #[test]
    fn a_renderer_that_stops_without_answering_has_not_answered() {
        assert_eq!(
            through(&client(None), &surface()),
            Err(Unanswered::InputEnded)
        );
    }

    /// A client that is a program to start cannot draw this: it attaches to a
    /// kernel, and the question is asked before there is one. That is the
    /// caller's cue to fall back to the terminal, not an error to report.
    #[test]
    fn a_client_that_must_attach_says_so_rather_than_hanging() {
        let tables: toml::Table = "[acme]\ncommand = \"acme-client\"\n"
            .parse()
            .expect("the fixture parses");
        let registry = orrery_client_spec::ClientRegistry::discover(&tables);
        let mut catalog = orrery_client_host::ClientCatalog::new();
        catalog.register_described(&registry);
        let def = catalog.get("acme").expect("the described client");

        let answer = through(&def, &surface());
        assert!(
            matches!(answer, Err(Unanswered::NoRenderer(_))),
            "{answer:?}"
        );
    }
}

#[cfg(test)]
mod drawing {
    use orrery_proto::{Choice, StackDir, Surface, SurfaceKind, TextStyle};

    use super::{Unanswered, draw, parts};

    fn text(value: &str, style: TextStyle) -> Surface {
        Surface::new(SurfaceKind::Text {
            value: value.to_owned(),
            style: Some(style),
        })
    }

    /// A question with its facts above it, which is the shape the trust prompt
    /// and every other question with something to show takes.
    fn stacked() -> Surface {
        Surface::new(SurfaceKind::Stack {
            dir: StackDir::Column,
            title: None,
            collapsed: false,
            children: vec![
                text("/repo/.orrery/config.toml", TextStyle::Code),
                text("it would run as you", TextStyle::Muted),
                Surface::new(SurfaceKind::Question {
                    prompt: "Do you trust this workspace?".to_owned(),
                    choices: vec![
                        Choice {
                            value: "yes".to_owned(),
                            label: "Yes, load its configuration".to_owned(),
                        },
                        Choice {
                            value: "no".to_owned(),
                            label: "No, run on my user configuration alone".to_owned(),
                        },
                    ],
                    multi: false,
                    free: false,
                    default: Some("no".to_owned()),
                    deadline_ms: None,
                }),
            ],
        })
    }

    fn rendered(surface: &Surface) -> String {
        crate::style::suppress();
        let (context, prompt, choices, default) = parts(surface).expect("a question");
        let at = default
            .and_then(|v| choices.iter().position(|c| c.value == *v))
            .unwrap_or(0);
        let mut out = Vec::new();
        draw(&mut out, &context, prompt, choices, at).expect("it writes");
        String::from_utf8(out).expect("utf-8")
    }

    /// What a person sees, in full, because the shape of it is the point: the
    /// question, the facts it is about, the answers numbered, and the cursor
    /// sitting on the one pressing Enter gives you.
    #[test]
    fn a_question_reads_as_a_menu() {
        assert_eq!(
            rendered(&stacked()),
            concat!(
                "
",
                "Do you trust this workspace?
",
                "  /repo/.orrery/config.toml
",
                "  it would run as you
",
                "
",
                "  1) Yes, load its configuration
",
                "  2) No, run on my user configuration alone
",
                "[1-2, default 2]: ",
            )
        );
    }

    /// A bare question is drawn too: the facts are optional, the menu is not.
    #[test]
    fn a_question_on_its_own_still_draws() {
        let SurfaceKind::Stack { children, .. } = stacked().kind else {
            unreachable!()
        };
        let bare = children.last().expect("the question").clone();
        let drawn = rendered(&bare);
        assert!(drawn.contains("1) Yes"), "{drawn}");
        assert!(!drawn.contains("/repo/"), "no facts to show: {drawn}");
    }

    #[test]
    fn a_surface_that_is_not_a_question_has_nothing_to_ask() {
        let surface = text("a fact", TextStyle::Muted);
        assert!(parts(&surface).is_none());
        assert_eq!(
            Unanswered::NotAQuestion.to_string(),
            "there is no question here to answer"
        );
    }
}
