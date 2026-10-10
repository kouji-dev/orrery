//! `orrery attach` - a renderer against a running kernel.
//!
//! This is the command that makes "no privileged client" checkable: the
//! built-in TUI reaches the kernel over a named pipe, through the same
//! handshake, the same frames and the same control RPC an external client uses.
//! Nothing it does is unavailable to `node dist/index.js`.
//!
//! # Both endpoints `serve` prints
//!
//! AG-UI's transport used to have one way in — `POST /run` — whose SSE body
//! carries the frames of that run and nothing else, so an `attach` over
//! `http://…` with nothing to submit would have sat on a connection that never
//! delivered anything, and it was refused by name. `orrery-transport` now
//! serves `GET /events`: a passive subscribe over the same hub, the same
//! frames, the same `since`. Both endpoints therefore work here, and below
//! [`connect`] a renderer cannot tell a pipe from an SSE body. Only `inproc:`
//! is refused, because that is this process's own kernel and there is nothing
//! to connect to.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md` task 4.

use async_trait::async_trait;
use orrery_agui::Frame;
use orrery_client::{AguiSession, Endpoint};
use orrery_client_host::{Frames, NoControl, RenderCtx};
use orrery_proto::{ReqId, Request, Seq, SessionId, UserInput};
use orrery_transport::frame::Hello;
use orrery_transport::listener::pipe::{self, PipeClient};

use crate::args::Cli;
use crate::exit::{Exit, fail, fail_with};
use crate::render;
use crate::style::Report;
use crate::ui;

/// Attach the selected renderer to an endpoint, replaying from `since`.
pub fn dispatch(cli: &Cli, endpoint: &str, since: Option<u64>, submit: Option<&str>) -> ! {
    let endpoint = endpoint
        .parse::<Endpoint>()
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    if matches!(endpoint, Endpoint::Inproc) {
        fail_with(
            Exit::Usage,
            &Report::failure(
                "`inproc:` is this process's own kernel, so there is nothing to attach to",
            )
            .step("run one here", "orrery")
            .step("or attach to one somebody else started", "orrery serve"),
        );
    }

    let catalog = crate::cmd::layers::clients_for_a_person(cli);
    let def = ui::resolve(
        cli.ui.as_deref(),
        crate::cmd::layers::ui_default(cli).as_deref(),
        cli.json,
        ui::stdout_is_tty(),
        &catalog,
    )
        .unwrap_or_else(|e| fail(Exit::Usage, e));

    // A described client attaches on its own, over the endpoint it is handed in
    // ORRERY_ENDPOINT. There is nothing for `attach` to do on its behalf, and
    // that is true of every spawned client rather than of one named here.
    let Some(factory) = def.factory().cloned() else {
        // The message here printed a literal newline and 17 spaces, from a
        // wrapped string literal whose continuation was escaped.
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{}` attaches on its own", def.label()))
                .step("start a kernel", "orrery serve")
                .step(
                    "then point the client at it",
                    "ORRERY_ENDPOINT=http://... <client>",
                ),
        );
    };

    // Not interactive: `attach` watches a session somebody else is driving, and
    // a renderer that grabbed the keyboard here would take `^C` away from the
    // shell for a session it cannot submit to.
    let mut renderer = match factory.open(RenderCtx {
        tty: ui::stdout_is_tty(),
        interactive: false,
    }) {
        Ok(renderer) => renderer,
        Err(e) => fail(Exit::Kernel, format!("could not start the renderer: {e}")),
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => fail(Exit::Kernel, format!("could not start a runtime: {e}")),
    };

    let submit = submit.map(str::to_owned);
    let code = runtime.block_on(async move {
        let source = connect(&endpoint, since, submit.as_deref()).await;
        let mut frames = Attached {
            source,
            done: false,
        };
        match renderer.render(&mut frames, &NoControl).await {
            Ok(()) => Exit::Ok,
            Err(e) => fail(Exit::Kernel, e),
        }
    });
    code.exit()
}

/// A connected session, as frames a renderer can read.
///
/// The frames stop at the end of the run: `attach` watches one turn, and a
/// renderer that kept waiting after it would hold a terminal open for a session
/// that already said it was finished.
struct Attached {
    source: Source,
    done: bool,
}

#[async_trait]
impl Frames for Attached {
    async fn next_frame(&mut self) -> Option<Frame> {
        if self.done {
            return None;
        }
        let frame = self.source.next().await?;
        if render::is_run_finished(&frame) {
            self.done = true;
        }
        Some(frame)
    }
}

/// Connect, replay from `since`, and submit if there is something to submit.
///
/// One function for both byte transports, because "no privileged client" is a
/// claim about code paths rather than about features.
async fn connect(endpoint: &Endpoint, since: Option<u64>, submit: Option<&str>) -> Source {
    match endpoint {
        Endpoint::Pipe { name } => {
            let mut client = match pipe::connect(
                name,
                Hello {
                    since,
                    ..Hello::default()
                },
            )
            .await
            {
                Ok(client) => client,
                Err(e) => fail_with(
                    Exit::Kernel,
                    &Report::failure(format!("could not reach `pipe:{name}` ({e})"))
                        .step("start one", "orrery serve")
                        .note("a kernel that has stopped takes its pipe with it"),
                ),
            };
            if let Some(prompt) = submit {
                let request = Request::TurnSubmit {
                    id: ReqId::new(),
                    // The kernel serves one session; it answers on the one it
                    // has, whichever id a client names.
                    session: SessionId::new(),
                    input: UserInput::text(prompt),
                };
                if let Err(e) = client.send(&request).await {
                    fail(Exit::Kernel, format!("could not submit the turn: {e}"));
                }
            }
            Source::Pipe(Box::new(client))
        }
        Endpoint::Http { .. } => {
            let mut session = match AguiSession::connect(endpoint).await {
                Ok(session) => session,
                Err(e) => fail_with(
                    Exit::Kernel,
                    &Report::failure(format!("could not reach `{endpoint}` ({e})"))
                        .step("start one", "orrery serve")
                        .note("a kernel that has stopped stops answering on its port"),
                ),
            };
            // Subscribe *before* submitting, so a turn started here is not
            // half-missed in the window between the two calls.
            if let Err(e) = session.subscribe(since.map(Seq)).await {
                fail(
                    Exit::Kernel,
                    format!("could not subscribe to `{endpoint}` ({e})"),
                );
            }
            if let Some(prompt) = submit {
                if let Err(e) = session.attach(SessionId::new(), since.map(Seq)).await {
                    fail(
                        Exit::Kernel,
                        format!("could not attach to `{endpoint}`: {e}"),
                    );
                }
                if let Err(e) = session.submit(UserInput::text(prompt)).await {
                    fail(Exit::Kernel, format!("could not submit the turn: {e}"));
                }
            }
            Source::Http(Box::new(session))
        }
        Endpoint::Inproc => unreachable!("refused in `dispatch`"),
    }
}

/// A connected renderer's frames, whichever transport carried them.
enum Source {
    /// A named pipe or UDS.
    Pipe(Box<PipeClient<interprocess::local_socket::tokio::Stream>>),
    /// HTTP + SSE, subscribed through `GET /events`.
    Http(Box<AguiSession>),
}

impl Source {
    /// The next frame, or `None` when the stream ends.
    ///
    /// A gap is reported and then stepped over: the frame that revealed it is
    /// still good, and a renderer draws what arrives.
    async fn next(&mut self) -> Option<Frame> {
        loop {
            let next = match self {
                Source::Pipe(client) => client.next_frame().await.map(Ok),
                Source::Http(session) => session.next_frame().await,
            };
            match next? {
                Ok(frame) => return Some(frame),
                // A gap is narration, not an ending: the stream carries on.
                Err(e) => Report::warning(e.to_string()).eprint(),
            }
        }
    }
}
