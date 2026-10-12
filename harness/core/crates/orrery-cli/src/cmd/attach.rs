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
//! # A session on this machine's node
//!
//! `orrery attach [machine/]session` reaches a session on the node
//! (`orrery node up`) by name: nothing for its first session, `new` for a
//! new one. At a terminal with nothing to submit it is the **whole TUI**,
//! the same renderer bare `orrery` draws, with every key: typing submits,
//! Esc cancels, and a consent prompt is answered here (this client draws
//! consent, so it is on the node's consent board while attached). Anywhere
//! else (`-p`, `--json`, a pipe) it watches one run and exits, as before.
//!
//! # A session on another machine
//!
//! `orrery attach <machine>/<session>` reaches a machine on your Orrery Cloud
//! account through the relay (platform plans 02 and 04, harness decision
//! 0045): `orrery login <relay>` first; `<machine>` is its name or id as
//! `orrery machines` lists it. The connection is a WebSocket to
//! `<relay>/client/<machine-id>/<session>`, speaking the pipe's protocol one
//! frame per message, so the same TUI (or the same one-run watch) works
//! over it unchanged.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md` task 4, and platform
//! `docs/plans/01-node.md`, `02-relay.md`, `04-tui.md`.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_agui::Frame;
use orrery_client::{AguiSession, Endpoint};
use orrery_agui::AguiEvent;
use orrery_client_host::{Control, Frames, NoControl, RenderCtx};
use orrery_proto::{ReqId, Request, Seq, SessionId, TurnId, UserInput};
use orrery_transport::frame::Hello;
use orrery_transport::listener::pipe::{self, PipeClient};
use orrery_transport::listener::ws;

use crate::args::Cli;
use crate::exit::{Exit, fail, fail_with};
use crate::render;
use crate::style::Report;
use crate::ui;

/// What `attach` was pointed at.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// An endpoint, as `serve` printed it.
    Endpoint(String),
    /// A session on this machine's node: `None` is its first, `new` a new one.
    Local(Option<String>),
    /// A session on another machine, through the relay.
    Remote {
        /// Its name or id at Orrery Cloud.
        machine: String,
        /// The session: `None` is its node's first, `new` a new one.
        session: Option<String>,
    },
}

/// Read `attach`'s argument (module docs).
///
/// # Errors
///
/// None today; kept for the address forms still to come.
pub fn target(arg: Option<&str>) -> Result<Target, String> {
    // Nothing named is this machine's node, never `$ORRERY_ENDPOINT`: that
    // variable is the channel a host hands the client it spawned, and a
    // shell inside such a host would otherwise attach somewhere it did not
    // name. `orrery attach $ORRERY_ENDPOINT` says it out loud.
    let Some(arg) = arg.map(str::trim).filter(|a| !a.is_empty()) else {
        return Ok(Target::Local(None));
    };
    if ["pipe:", "http://", "https://", "inproc:"]
        .iter()
        .any(|p| arg.starts_with(p))
    {
        return Ok(Target::Endpoint(arg.to_owned()));
    }
    let (machine, session) = match arg.split_once('/') {
        Some((machine, session)) => (Some(machine), session),
        None => (None, arg),
    };
    let session = session.trim();
    let session = (!session.is_empty()).then(|| session.to_owned());
    if let Some(machine) = machine
        && !is_this_machine(machine)
    {
        return Ok(Target::Remote {
            machine: machine.trim().to_owned(),
            session,
        });
    }
    Ok(Target::Local(session))
}

/// Whether a `machine/` prefix names this machine.
fn is_this_machine(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    if name.is_empty() || name == "local" || name == "localhost" {
        return true;
    }
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .any(|host| host.to_ascii_lowercase() == name)
}

/// Attach the selected renderer to an endpoint or a node's session.
pub fn dispatch(
    cli: &Cli,
    endpoint: Option<&str>,
    token: Option<&str>,
    since: Option<u64>,
    submit: Option<&str>,
) -> ! {
    let token = token
        .map(str::to_owned)
        .or_else(|| std::env::var("ORRERY_NODE_TOKEN").ok())
        .filter(|t| !t.trim().is_empty());
    let mut relayed = None;
    let (endpoint, session) = match target(endpoint).unwrap_or_else(|e| fail(Exit::Usage, e)) {
        Target::Endpoint(endpoint) => (endpoint, None),
        Target::Remote { machine, session } => {
            relayed = Some(relay_route(&machine, session.as_deref()));
            // A placeholder the parser takes; the relay route is used below.
            ("http://relay.invalid".to_owned(), session)
        }
        Target::Local(session) => {
            let Some(node) = crate::cmd::node::running(&crate::cmd::node::node_dir()) else {
                fail_with(
                    Exit::Usage,
                    &Report::failure("no node is running on this machine")
                        .step("start one", "orrery node up")
                        .step("or attach to an endpoint", "orrery attach pipe:<name>"),
                );
            };
            (node.pipe, session)
        }
    };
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

    // At a terminal with nothing to submit: the whole TUI, keys and all.
    let person = !matches!(def.role, orrery_client_host::Role::Machine)
        && submit.is_none()
        && ui::stdin_is_tty()
        && ui::stdout_is_tty();
    if person {
        if let Some(route) = &relayed {
            interactive(&catalog, &def, &Conn::Relay(route.clone()), session, None, since);
        }
        if let Endpoint::Pipe { name } = &endpoint {
            interactive(&catalog, &def, &Conn::Pipe(name.clone()), session, token, since);
        }
    }

    // A described client attaches on its own, over the endpoint it is handed in
    // ORRERY_ENDPOINT. There is nothing for `attach` to do on its behalf, and
    // that is true of every spawned client rather than of one named here.
    let Some(factory) = def.factory().cloned() else {
        // The message here printed a literal newline and 17 spaces, from a
        // wrapped string literal whose continuation was escaped.
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{}` attaches on its own", def.label()))
                .step("start a kernel", "orrery node up")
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
        let hello = Hello {
            since,
            session,
            token,
            ..Hello::default()
        };
        let source = match &relayed {
            Some(route) => relay_connect(route, hello, submit.as_deref()).await,
            None => connect(&endpoint, hello, submit.as_deref()).await,
        };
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
async fn connect(endpoint: &Endpoint, hello: Hello, submit: Option<&str>) -> Source {
    let since = hello.since;
    match endpoint {
        Endpoint::Pipe { name } => {
            let mut client = pipe_connect(name, hello).await;
            if let Some(prompt) = submit {
                let request = Request::TurnSubmit {
                    id: ReqId::new(),
                    // The session this connection is on; a pipe connection's
                    // requests go to it whichever id they name.
                    session: client
                        .ack()
                        .session
                        .as_deref()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or_else(SessionId::new),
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

/// Connect over a pipe, or exit saying why not: refused (no token, a bad
/// one, no such session) or not there.
async fn pipe_connect(
    name: &str,
    hello: Hello,
) -> PipeClient<interprocess::local_socket::tokio::Stream> {
    match pipe::connect(name, hello).await {
        Ok(client) => client,
        Err(orrery_transport::TransportError::Refused(why)) => fail(Exit::Usage, why),
        Err(e) => fail_with(
            Exit::Kernel,
            &Report::failure(format!("could not reach `pipe:{name}` ({e})"))
                .step("start one", "orrery node up")
                .note("a kernel that has stopped takes its pipe with it"),
        ),
    }
}

/// The whole TUI on a node's session: the renderer bare `orrery` draws, fed
/// by the pipe, its keys sent back down it.
fn interactive(
    catalog: &orrery_client_host::ClientCatalog,
    def: &orrery_client_host::ClientDef,
    conn: &Conn,
    session: Option<String>,
    token: Option<String>,
    since: Option<u64>,
) -> ! {
    let Some(factory) = def.factory().cloned() else {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{}` attaches on its own", def.label()))
                .step("point it at the node", "ORRERY_ENDPOINT=pipe:... <client>"),
        );
    };
    // What it draws, declared at the handshake (decision 0041 section 2): a
    // package's client says what its manifest says; one this build links
    // draws every element there is (decision 0040).
    let admitted = ui::admit(def, catalog).unwrap_or_else(|e| fail(Exit::Usage, e));
    let draws: Vec<String> = admitted
        .as_ref()
        .map_or_else(|| catalog.known().iter().cloned().collect(), |a| a.draws.clone());

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}")));
    let hello = Hello {
        session,
        since,
        token,
        client: Some(def.id.clone()),
        draws: Some(draws),
        ..Hello::default()
    };
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Request>();
    // Connected before the renderer takes the terminal, so a refusal is
    // said on a terminal that still works.
    let (session, frames) = match conn {
        Conn::Pipe(name) => {
            let client = runtime.block_on(pipe_connect(name, hello));
            let session = ack_session(client.ack());
            let (frames, mut requests) = client.into_split();
            runtime.spawn(async move {
                while let Some(request) = rx.recv().await {
                    if requests.send(&request).await.is_err() {
                        return;
                    }
                }
            });
            (session, LiveFrames::Pipe(frames))
        }
        Conn::Relay(route) => {
            let client = runtime.block_on(ws_connect(route, hello));
            let session = ack_session(client.ack());
            let (frames, requests) = client.into_split();
            runtime.spawn(async move {
                while let Some(request) = rx.recv().await {
                    if requests.send(&request).is_err() {
                        return;
                    }
                }
            });
            (session, LiveFrames::Ws(frames))
        }
    };
    let run = Arc::new(std::sync::Mutex::new(None));
    let remote = Arc::new(Remote {
        tx,
        session,
        run: Arc::clone(&run),
    });

    let ctx = RenderCtx {
        tty: true,
        interactive: true,
    };
    // The renderer owns the terminal from here.
    crate::logging::divert();
    let mut renderer = match factory.open(ctx) {
        Ok(renderer) => renderer,
        Err(e) => fail(Exit::Kernel, format!("could not start the renderer: {e}")),
    };
    let outcome = runtime.block_on(async move {
        let frames = Live { frames, run };
        let control = remote as Arc<dyn Control>;
        let opts = orrery_client_host::wire::ServeOpts::linked()
            .with_anims(orrery_client_host::anim::builtin().to_vec());
        let (mut frames, linked) = match orrery_client_host::wire::link_as(
            Box::new(frames),
            control,
            opts,
            orrery_ext_api::client::AttachParams::new(),
        )
        .await
        {
            Ok(linked) => linked,
            Err(e) => return Err(format!("the client channel did not attach: {e}")),
        };
        // The person leaves (Ctrl+D); the session stays on the node.
        tokio::select! {
            outcome = renderer.render(&mut frames, &linked) => outcome.map_err(|e| e.to_string()),
            () = crate::cmd::interactive::quit_signal(false) => Ok(()),
        }
    });
    match outcome {
        Ok(()) => Exit::Ok.exit(),
        Err(e) => fail(Exit::Kernel, e),
    }
}

/// How the whole TUI reaches its session.
enum Conn {
    /// This machine's node, over its pipe.
    Pipe(String),
    /// Another machine, through the relay.
    Relay(RelayRoute),
}

/// The frames of a pipe or of a relayed WebSocket.
enum LiveFrames {
    Pipe(orrery_transport::listener::pipe::PipeFrames<interprocess::local_socket::tokio::Stream>),
    Ws(ws::WsFrames),
}

impl LiveFrames {
    async fn next_frame(&mut self) -> Option<Frame> {
        match self {
            LiveFrames::Pipe(f) => f.next_frame().await,
            LiveFrames::Ws(f) => f.next_frame().await,
        }
    }
}

/// The session a handshake put this connection on.
fn ack_session(ack: &orrery_transport::listener::pipe::HelloAck) -> SessionId {
    ack.session
        .as_deref()
        .and_then(|s| s.parse().ok())
        .unwrap_or_default()
}

/// A session on another machine, as the relay addresses it.
#[derive(Clone, Debug)]
pub struct RelayRoute {
    /// `wss://<relay>/client/<machine-id>[/<session>]`.
    pub url: String,
    /// The client token `orrery login` stored.
    pub token: String,
    /// The machine, as the person named it.
    pub machine: String,
}

/// Resolve `<machine>/<session>` through Orrery Cloud, or exit saying how to
/// sign in or which machines there are.
fn relay_route(machine: &str, session: Option<&str>) -> RelayRoute {
    let Some(login) = crate::cmd::cloud::client_login() else {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{machine}` is another machine: it is reached through the relay, signed in to Orrery Cloud"
            ))
            .step("sign in", "orrery login https://<relay>")
            .step("or attach to a session here", "orrery attach <session>"),
        );
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}")));
    let machines = runtime
        .block_on(crate::cmd::cloud::list_machines(&login))
        .unwrap_or_else(|e| {
            fail_with(
                Exit::Kernel,
                &Report::failure(format!("could not list your machines ({e})"))
                    .step("sign in again if the token was revoked", "orrery login https://<relay>"),
            )
        });
    let found = crate::cmd::cloud::pick_machine(&machines, machine)
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    let id = found["id"].as_str().unwrap_or(machine).to_owned();
    if found["presence"].as_str() == Some("offline") {
        Report::warning(format!("`{machine}` looks offline; trying the relay anyway"))
            .note("start its node there: `orrery node up`")
            .eprint();
    }
    let session = session.map(|s| format!("/{s}")).unwrap_or_default();
    RelayRoute {
        url: format!(
            "{}/client/{id}{session}",
            orrery_relay::cloud::ws_url(&login.relay_url)
        ),
        token: login.token,
        machine: machine.to_owned(),
    }
}

/// Connect through the relay, or exit saying why not.
async fn ws_connect(route: &RelayRoute, hello: Hello) -> ws::WsClient {
    match ws::connect(&route.url, hello, Some(&route.token)).await {
        Ok(client) => client,
        Err(orrery_transport::TransportError::Refused(why)) => fail(Exit::Usage, why),
        Err(e) => fail_with(
            Exit::Kernel,
            &Report::failure(format!(
                "could not reach `{}` through the relay ({e})",
                route.machine
            ))
            .step("is it online?", "orrery machines"),
        ),
    }
}

/// Watch one run through the relay, submitting first if asked.
async fn relay_connect(route: &RelayRoute, hello: Hello, submit: Option<&str>) -> Source {
    let client = ws_connect(route, hello).await;
    if let Some(prompt) = submit {
        let request = Request::TurnSubmit {
            id: ReqId::new(),
            session: ack_session(client.ack()),
            input: UserInput::text(prompt),
        };
        if let Err(e) = client.request(&request).await {
            fail(Exit::Kernel, format!("could not submit the turn: {e}"));
        }
    }
    Source::Ws(Box::new(client))
}

/// A node session's frames, noting the run in flight so Esc can name it.
struct Live {
    frames: LiveFrames,
    run: Arc<std::sync::Mutex<Option<TurnId>>>,
}

#[async_trait]
impl Frames for Live {
    async fn next_frame(&mut self) -> Option<Frame> {
        let frame = self.frames.next_frame().await?;
        match &frame.event {
            AguiEvent::RunStarted { run_id, .. } => {
                *self.run.lock().expect("run") = run_id.parse().ok();
            }
            AguiEvent::RunFinished { .. } | AguiEvent::RunError { .. } => {
                *self.run.lock().expect("run") = None;
            }
            _ => {}
        }
        Some(frame)
    }
}

/// What the person does, as control requests down the pipe: the same
/// vocabulary `POST /control` takes.
struct Remote {
    tx: tokio::sync::mpsc::UnboundedSender<Request>,
    session: SessionId,
    run: Arc<std::sync::Mutex<Option<TurnId>>>,
}

impl Remote {
    fn send(&self, request: Request) {
        let _ = self.tx.send(request);
    }
}

impl Control for Remote {
    fn submit(&self, text: String) {
        self.send(Request::TurnSubmit {
            id: ReqId::new(),
            session: self.session,
            input: UserInput::text(text),
        });
    }

    fn cancel(&self) {
        // The run in flight; with none known, an id no run answers to stops
        // a flow if one is up (`KernelControl::cancel_run`).
        let turn = (*self.run.lock().expect("run")).unwrap_or_default();
        self.send(Request::TurnCancel {
            id: ReqId::new(),
            session: self.session,
            turn,
        });
    }

    fn consent(&self, prompt: &str, answer: orrery_proto::ConsentAnswerKind) {
        if let Ok(prompt) = prompt.parse() {
            self.send(Request::ConsentAnswer {
                id: ReqId::new(),
                prompt,
                answer,
            });
        }
    }

    fn intent(&self, surface: &str, value: serde_json::Value) {
        if let Ok(surface) = surface.parse() {
            self.send(Request::Intent {
                id: ReqId::new(),
                session: self.session,
                surface,
                value,
            });
        }
    }

    fn ui_intent(&self, node: &str, action: &str, value: serde_json::Value) {
        let (Ok(node), Ok(action)) = (
            serde_json::from_value(serde_json::Value::String(node.to_owned())),
            serde_json::from_value(serde_json::Value::String(action.to_owned())),
        ) else {
            return;
        };
        self.send(Request::UiIntent {
            id: ReqId::new(),
            session: self.session,
            node,
            action,
            value,
        });
    }

    fn command(&self, name: &str, args: Option<serde_json::Value>) {
        self.send(Request::Command {
            id: ReqId::new(),
            session: self.session,
            name: name.to_owned(),
            args,
        });
    }
}

/// A connected renderer's frames, whichever transport carried them.
enum Source {
    /// A named pipe or UDS.
    Pipe(Box<PipeClient<interprocess::local_socket::tokio::Stream>>),
    /// HTTP + SSE, subscribed through `GET /events`.
    Http(Box<AguiSession>),
    /// A WebSocket through the relay.
    Ws(Box<ws::WsClient>),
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
                Source::Ws(client) => client.next_frame().await.map(Ok),
            };
            match next? {
                Ok(frame) => return Some(frame),
                // A gap is narration, not an ending: the stream carries on.
                Err(e) => Report::warning(e.to_string()).eprint(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_target_reads_sessions_endpoints_and_machines() {
        assert_eq!(target(Some("pipe:x")), Ok(Target::Endpoint("pipe:x".into())));
        assert_eq!(target(Some("http://127.0.0.1:1")), Ok(Target::Endpoint("http://127.0.0.1:1".into())));
        assert_eq!(target(Some("abc")), Ok(Target::Local(Some("abc".into()))));
        assert_eq!(target(Some("new")), Ok(Target::Local(Some("new".into()))));
        assert_eq!(target(Some("local/abc")), Ok(Target::Local(Some("abc".into()))));
        assert_eq!(target(Some("localhost/")), Ok(Target::Local(None)));
        assert_eq!(
            target(Some("far-away-box/abc")),
            Ok(Target::Remote {
                machine: "far-away-box".into(),
                session: Some("abc".into())
            })
        );
        assert_eq!(
            target(Some("far-away-box/")),
            Ok(Target::Remote {
                machine: "far-away-box".into(),
                session: None
            })
        );
    }
}
