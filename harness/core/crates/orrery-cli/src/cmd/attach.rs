//! `orrery attach` - a renderer against a running kernel.
//!
//! This is the command that makes "no privileged client" checkable: the
//! built-in TUI reaches the kernel over a named pipe, through the same
//! handshake, the same frames and the same control RPC an external client uses.
//! Nothing it does is unavailable to `node dist/index.js`.
//!
//! # What `attach` takes
//!
//! | Argument | What it is |
//! |---|---|
//! | nothing | this machine's node, its first session |
//! | `<session>` / `new` | that session on this machine's node (`local/<session>` too) |
//! | `<machine>/<session>`, `<machine>/` | a session on another machine, through the relay |
//! | `http(s)://[token@]host:port` | a node or `serve` listener: its WebSocket, `/ws` |
//! | `ws(s)://host:port[/path]` | a WebSocket as given (`/ws` when there is no path) |
//! | `wss://<relay>/client/<machine>/<session>` | a relayed session, by URL |
//! | `pipe:<name>` | a node or `serve` pipe |
//!
//! Anything with a scheme (`x://`) is an endpoint, never a machine name, and
//! a name with a `:` but no scheme is refused with the URL it probably
//! meant. An `http://` URL is a listener, not a route: the HTTP listener
//! serves `/run`, `/events`, `/control` and `/ws` on one port (decision
//! 0045), and `attach` speaks the WebSocket there, so the URL alone gets the
//! whole TUI, a refusal that says why, and replies to every request. A URL
//! picks a session with `?session=<id|new>` (`ws://host:port/ws?session=new`).
//! Only `inproc:` is refused, because that is this process's own kernel and
//! there is nothing to connect to.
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
//! # A machine that holds no session
//!
//! A node (or a relayed machine) that holds no session, reached without
//! naming one, lets the connection in on no session (`orrery-transport`
//! `channel::serve_node_only`): there is nothing to stream. At a terminal
//! `attach` lists what `sessions.list` answers and asks which one, `new`
//! (the default) starting one, then attaches to it. Anywhere else (`-p`,
//! `--json`, a pipe) it refuses, naming the forms that work, and exits 2:
//! with `--json` the refusal is a JSON object on stdout.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md` task 4, and platform
//! `docs/plans/01-node.md`, `02-relay.md`, `04-tui.md`.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_agui::AguiEvent;
use orrery_agui::Frame;
use orrery_client::Endpoint;
use orrery_client_host::{Control, Frames, NoControl, RenderCtx};
use orrery_proto::{ReqId, Request, SessionId, TurnId, UserInput};
use orrery_transport::frame::Hello;
use orrery_transport::listener::pipe::{self, PipeClient};
use orrery_transport::listener::ws;
use orrery_transport::node::{SESSIONS_LIST, SessionInfo};

use crate::args::Cli;
use crate::exit::{Exit, fail, fail_with};
use crate::render;
use crate::style::Report;
use crate::ui;

/// What `attach` was pointed at.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// `pipe:<name>` or `inproc:`, as `serve` printed it.
    Endpoint(String),
    /// A WebSocket: a node's or `serve`'s `/ws`, or a relay's
    /// `/client/<machine>/<session>`.
    Socket {
        /// `ws(s)://host:port/path[?query]`, without the token.
        url: String,
        /// A token written into the URL (`http://<token>@host`).
        token: Option<String>,
        /// What the person typed, for a message that names it.
        given: String,
    },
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

/// The forms `attach` takes, for a message that refuses one.
const FORMS: [(&str, &str); 4] = [
    (
        "a session on this machine's node",
        "orrery attach <session> | new",
    ),
    (
        "a session on another machine",
        "orrery attach <machine>/<session>",
    ),
    ("a node's listener", "orrery attach http://127.0.0.1:<port>"),
    (
        "a relayed session by URL",
        "orrery attach wss://<relay>/client/<machine>/<session>",
    ),
];

/// Read `attach`'s argument (module docs).
///
/// # Errors
///
/// A scheme `attach` does not speak, or a `host:port` without one.
pub fn target(arg: Option<&str>) -> Result<Target, String> {
    // Nothing named is this machine's node, never `$ORRERY_ENDPOINT`: that
    // variable is the channel a host hands the client it spawned, and a
    // shell inside such a host would otherwise attach somewhere it did not
    // name. `orrery attach $ORRERY_ENDPOINT` says it out loud.
    let Some(arg) = arg.map(str::trim).filter(|a| !a.is_empty()) else {
        return Ok(Target::Local(None));
    };
    if ["pipe:", "inproc:"].iter().any(|p| arg.starts_with(p)) || arg == "inproc" {
        return Ok(Target::Endpoint(arg.to_owned()));
    }
    // A scheme makes it an endpoint, whatever follows: `ws://x` is not a
    // machine called `ws:`.
    if arg.contains("://") {
        let (url, token) = socket_url(arg)?;
        return Ok(Target::Socket {
            url,
            token,
            given: arg.to_owned(),
        });
    }
    let (machine, session) = match arg.split_once('/') {
        Some((machine, session)) => (Some(machine), session),
        None => (None, arg),
    };
    // Machine names and session ids have no `:`; `127.0.0.1:7400` is a
    // listener without its scheme.
    if arg.contains(':') {
        return Err(format!(
            "`{arg}` is neither a session nor a machine: an address needs its scheme, `http://{arg}`"
        ));
    }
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

/// The WebSocket a URL means, and the token written into it.
///
/// `http` becomes `ws` and `https` `wss`; a URL with no path gets `/ws`, the
/// path a node's (and `serve`'s) HTTP listener upgrades on. A path given is
/// kept: `/ws`, a relay's `/client/<machine>/<session>`, or one a proxy maps.
fn socket_url(arg: &str) -> Result<(String, Option<String>), String> {
    let (scheme, rest) = arg.split_once("://").unwrap_or(("", arg));
    let scheme = match scheme.to_ascii_lowercase().as_str() {
        "http" | "ws" => "ws",
        "https" | "wss" => "wss",
        other => {
            return Err(format!(
                "`{other}://` is not something `attach` speaks: it takes http(s):// or ws(s):// (or pipe:<name>)"
            ));
        }
    };
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(split);
    let (token, host) = match authority.rsplit_once('@') {
        Some((token, host)) => (Some(token.to_owned()).filter(|t| !t.is_empty()), host),
        None => (None, authority),
    };
    if host.is_empty() {
        return Err(format!("`{arg}` names no host: `http://127.0.0.1:<port>`"));
    }
    let tail = if tail.is_empty() || tail == "/" {
        "/ws".to_owned()
    } else if let Some(query) = tail.strip_prefix("/?").or_else(|| tail.strip_prefix('?')) {
        format!("/ws?{query}")
    } else {
        tail.to_owned()
    };
    Ok((format!("{scheme}://{host}{tail}"), token))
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
    let target = target(endpoint).unwrap_or_else(|e| refuse_target(&e));
    let (conn, session, token) =
        match target {
            Target::Endpoint(endpoint) => {
                match endpoint.parse::<Endpoint>().unwrap_or_else(|e| fail(Exit::Usage, e)) {
                Endpoint::Pipe { name } => (Conn::Pipe(name), None, token),
                _ => fail_with(
                    Exit::Usage,
                    &Report::failure(
                        "`inproc:` is this process's own kernel, so there is nothing to attach to",
                    )
                    .step("run one here", "orrery")
                    .step("or attach to one somebody else started", "orrery serve"),
                ),
            }
            }
            Target::Socket {
                url,
                token: in_url,
                given,
            } => {
                // A relay's route wants the client token `orrery login` stored;
                // a node's listener wants its own (or none on loopback).
                let relayed = url.contains("/client/");
                let token = in_url
                    .or(token)
                    .or_else(|| relayed.then(stored_client_token).flatten());
                let route = WsRoute {
                    url,
                    token,
                    label: given,
                    relayed,
                };
                (Conn::Ws(route), None, None)
            }
            Target::Remote { machine, session } => (
                Conn::Ws(relay_route(cli, &machine, session.as_deref())),
                session,
                None,
            ),
            Target::Local(session) => {
                let Some(node) = crate::cmd::node::running(&crate::cmd::node::node_dir()) else {
                    fail_with(
                        Exit::Usage,
                        &Report::failure("no node is running on this machine")
                            .step("start one", "orrery node up")
                            .step("or attach to an endpoint", "orrery attach pipe:<name>"),
                    );
                };
                match node.pipe.parse::<Endpoint>() {
                    Ok(Endpoint::Pipe { name }) => (Conn::Pipe(name), session, token),
                    _ => fail(
                        Exit::Kernel,
                        format!("the node's pipe `{}` is not a pipe", node.pipe),
                    ),
                }
            }
        };

    let catalog = crate::cmd::layers::clients(cli);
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
        interactive(&catalog, &def, &conn, session, token, since);
    }

    // Not interactive: `attach` watches a session somebody else is driving, and
    // a renderer that grabbed the keyboard here would take `^C` away from the
    // shell for a session it cannot submit to.
    // shortcut: the linked renderer runs only while ratatui's `process` package
    // is not installed; a package's client is started as a process (plan 39
    // P6). Drop the linked branch when P9 unlinks it.
    let renderer = def.factory().map(|factory| {
        match factory.open(RenderCtx {
            tty: ui::stdout_is_tty(),
            interactive: false,
            conn: orrery_proto::ConnId::LOCAL,
        }) {
            Ok(renderer) => renderer,
            Err(e) => fail(Exit::Kernel, format!("could not start the renderer: {e}")),
        }
    });
    let admitted = ui::admit(&def, &catalog).unwrap_or_else(|e| fail(Exit::Usage, e));

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => fail(Exit::Kernel, format!("could not start a runtime: {e}")),
    };

    let submit = submit.map(str::to_owned);
    let json = cli.json;
    let session_id = session.clone().unwrap_or_default();
    let code = runtime.block_on(async move {
        let hello = Hello {
            since,
            session,
            token,
            ..Hello::default()
        };
        let (source, history) = match &conn {
            Conn::Ws(route) => ws_watch(route, hello, submit.as_deref(), json).await,
            Conn::Pipe(name) => pipe_watch(name, hello, submit.as_deref()).await,
        };
        let mut frames = Attached {
            source,
            done: false,
            watch: Watched::new(if submit.is_some() { history } else { 0 }),
        };
        let Some(mut renderer) = renderer else {
            let (Some(declared), Some(admitted)) = (def.declared(), admitted) else {
                fail(
                    Exit::Usage,
                    format!("`{}` has no renderer to draw with", def.label()),
                );
            };
            let opts = admitted.opts(orrery_client_host::Answerers::new());
            crate::cmd::interactive::exit_with(
                crate::cmd::interactive::spawned(
                    &def.id,
                    declared,
                    opts,
                    &session_id,
                    false,
                    Box::new(frames),
                    Arc::new(NoControl),
                )
                .await,
            );
        };
        match renderer.render(&mut frames, &NoControl).await {
            Ok(()) => Exit::Ok,
            Err(e) => fail(Exit::Kernel, e),
        }
    });
    code.exit()
}

/// Refuse an argument `attach` cannot read, listing the forms it can.
fn refuse_target(why: &str) -> ! {
    let mut report = Report::failure(why.to_owned());
    for (what, how) in FORMS {
        report = report.step(what, how);
    }
    fail_with(Exit::Usage, &report)
}

/// A connected session, as frames a renderer can read.
///
/// The frames stop at the end of the run: `attach` watches one turn, and a
/// renderer that kept waiting after it would hold a terminal open for a session
/// that already said it was finished. Which run is watched is [`Watched`]'s.
struct Attached {
    source: Source,
    done: bool,
    watch: Watched,
}

#[async_trait]
impl Frames for Attached {
    async fn next_frame(&mut self) -> Option<Frame> {
        if self.done {
            return None;
        }
        let frame = self.source.next().await?;
        if self.watch.ends_with(&frame) {
            self.done = true;
        }
        Some(frame)
    }
}

/// Watch one run over a pipe, submitting first if asked.
async fn pipe_watch(name: &str, hello: Hello, submit: Option<&str>) -> (Source, u64) {
    let mut client = pipe_connect(name, hello).await;
    let history = client.ack().last_seq.unwrap_or(0);
    let mut sent = None;
    if let Some(prompt) = submit {
        let id = ReqId::new();
        sent = Some(id.to_string());
        let request = Request::TurnSubmit {
            id,
            // The session this connection is on; a pipe connection's
            // requests go to it whichever id they name.
            session: ack_session(client.ack()),
            input: UserInput::text(prompt),
        };
        if let Err(e) = client.send(&request).await {
            fail(Exit::Kernel, format!("could not submit the turn: {e}"));
        }
    }
    (Source::Pipe(Box::new(client), sent), history)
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
    // shortcut: a linked renderer (`factory`) runs only while ratatui's
    // `process` package is not installed; a package's client is started as a
    // process below. Drop the linked branch when P9 unlinks it.
    let factory = def.factory().cloned();
    // What it draws, declared at the handshake (decision 0041 section 2): a
    // package's client says what its manifest says; one this build links
    // draws every element there is (decision 0040).
    let admitted = ui::admit(def, catalog).unwrap_or_else(|e| fail(Exit::Usage, e));
    let draws: Vec<String> = admitted.as_ref().map_or_else(
        || catalog.known().iter().cloned().collect(),
        |a| a.draws.clone(),
    );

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
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Request>();
    // Shared, so a re-attach after a move (decision 0014) forwards from the
    // same queue down the new connection.
    let rx = Arc::new(tokio::sync::Mutex::new(rx));
    let template = hello.clone();
    // Connected before the renderer takes the terminal, so a refusal is
    // said on a terminal that still works.
    let (session, own, frames, forward) = match conn {
        Conn::Pipe(name) => {
            let client = runtime.block_on(pipe_connect(name, hello));
            let session = ack_session(client.ack());
            let own = client.ack().conn;
            let (frames, mut requests) = client.into_split();
            let rx = Arc::clone(&rx);
            let forward = runtime.spawn(async move {
                while let Some(request) = rx.lock().await.recv().await {
                    if requests.send(&request).await.is_err() {
                        return;
                    }
                }
            });
            (session, own, LiveFrames::Pipe(frames), forward)
        }
        Conn::Ws(route) => {
            let client = runtime.block_on(ws_connect(route, hello.clone()));
            let mut ack = client.ack().clone();
            let (mut frames, mut requests) = client.into_split();
            // On no session: ask which, then attach to that one.
            if let Some(list) = runtime.block_on(no_session(&ack, &requests)) {
                let stdin = std::io::stdin();
                let Some(choice) = pick(
                    &route.label,
                    &list,
                    &mut stdin.lock(),
                    &mut std::io::stderr(),
                ) else {
                    Exit::Ok.exit()
                };
                drop((frames, requests));
                let client = runtime.block_on(ws_connect(
                    route,
                    Hello {
                        session: Some(choice),
                        ..hello
                    },
                ));
                ack = client.ack().clone();
                (frames, requests) = client.into_split();
            }
            let session = ack_session(&ack);
            let forward = forward_ws(Arc::clone(&rx), requests);
            (
                session,
                ack.conn,
                LiveFrames::Ws(frames),
                runtime.spawn(forward),
            )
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
        // The number the node gave this connection: its questions are ours.
        conn: own.unwrap_or_default(),
    };
    // The renderer owns the terminal from here.
    crate::logging::divert();
    let renderer = factory.map(|factory| match factory.open(ctx) {
        Ok(renderer) => renderer,
        Err(e) => fail(Exit::Kernel, format!("could not start the renderer: {e}")),
    });
    let outcome = runtime.block_on(async move {
        let frames = Live {
            frames,
            run,
            moved: Some(Reattach {
                hello: template,
                rx,
                forward,
            }),
            drawn: 0,
            own: own.unwrap_or_default(),
            renumber: None,
            open: OpenRun::default(),
            queued: None,
        };
        let session_id = remote.session.to_string();
        let control = remote as Arc<dyn Control>;
        let Some(mut renderer) = renderer else {
            // A package's client: started with the terminal, this session
            // served to it over its own channel (plan 39 P6).
            let (Some(declared), Some(admitted)) = (def.declared(), admitted) else {
                return Err(format!("`{}` has no renderer to draw with", def.label()));
            };
            let opts = admitted.opts(orrery_client_host::Answerers::new());
            return match crate::cmd::interactive::spawned(
                &def.id,
                declared,
                opts,
                &session_id,
                true,
                Box::new(frames),
                control,
            )
            .await
            {
                Ok(status) if status.success() => Ok(()),
                Ok(_) => Exit::TaskFailed.exit(),
                Err((code, e)) => fail(code, e),
            };
        };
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
    /// A WebSocket: a node's listener, or another machine through the relay.
    Ws(WsRoute),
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

/// A WebSocket to a session: a node's `/ws`, or a relay's route to one.
#[derive(Clone, Debug)]
pub struct WsRoute {
    /// `ws(s)://<node>/ws` or `wss://<relay>/client/<machine-id>[/<session>]`.
    pub url: String,
    /// The node's token, or the client token `orrery login` stored.
    pub token: Option<String>,
    /// What the person named: a machine, or the URL they typed.
    pub label: String,
    /// Through the relay, so "is it online?" is the useful question.
    pub relayed: bool,
}

/// The client token `orrery login` stored, when there is one.
fn stored_client_token() -> Option<String> {
    #[cfg(feature = "cloud")]
    return crate::cmd::cloud::client_login().map(|l| l.token);
    #[cfg(not(feature = "cloud"))]
    None
}

/// `<machine>/<session>` needs Orrery Cloud: not in this build.
#[cfg(not(feature = "cloud"))]
fn relay_route(_: &Cli, _: &str, _: Option<&str>) -> WsRoute {
    crate::cmd::no_cloud("orrery attach <machine>/<session>")
}

/// Resolve `<machine>/<session>` through Orrery Cloud, or exit saying how to
/// sign in or which machines there are. A session on a machine that is
/// offline is read from Cloud instead, read-only (`cmd/kept.rs`).
#[cfg(feature = "cloud")]
fn relay_route(cli: &Cli, machine: &str, session: Option<&str>) -> WsRoute {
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
                &Report::failure(format!("could not list your machines ({e})")).step(
                    "sign in again if the token was revoked",
                    "orrery login https://<relay>",
                ),
            )
        });
    let found = crate::cmd::cloud::pick_machine(&machines, machine)
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    let id = found["id"].as_str().unwrap_or(machine).to_owned();
    if found["presence"].as_str() == Some("offline")
        && let Some(s) = session.filter(|s| *s != orrery_transport::node::NEW)
    {
        crate::cmd::kept::read(
            cli,
            &crate::cmd::kept::Offline {
                login: &login,
                machine_id: &id,
                machine,
                session: s,
            },
        );
    }
    if found["presence"].as_str() == Some("offline") {
        Report::warning(format!(
            "`{machine}` looks offline; trying the relay anyway"
        ))
        .note("start its node there: `orrery node up`")
        .eprint();
    }
    let session = session.map(|s| format!("/{s}")).unwrap_or_default();
    WsRoute {
        url: format!(
            "{}/client/{id}{session}",
            orrery_relay::cloud::ws_url(&login.relay_url)
        ),
        token: Some(login.token),
        label: machine.to_owned(),
        relayed: true,
    }
}

/// Connect over a WebSocket, or exit saying what was tried and why not.
async fn ws_connect(route: &WsRoute, hello: Hello) -> ws::WsClient {
    match ws::connect(&route.url, hello, route.token.as_deref()).await {
        Ok(client) => client,
        Err(orrery_transport::TransportError::Refused(why)) if route.relayed => {
            fail(Exit::Usage, why)
        }
        Err(e) if route.relayed => fail_with(
            Exit::Kernel,
            &Report::failure(format!(
                "could not reach `{}` through the relay ({e})",
                route.label
            ))
            .step("is it online?", "orrery machines"),
        ),
        Err(e) => {
            let refused = matches!(e, orrery_transport::TransportError::Refused(_));
            let mut report =
                Report::failure(format!("could not attach to `{}` ({e})", route.label))
                    .note(format!("tried the WebSocket `{}`", route.url));
            if !refused {
                report = report.note(
                    "nothing answered there: is the node up? `orrery node status` prints its URL",
                );
            }
            for (what, how) in FORMS {
                report = report.step(what, how);
            }
            fail_with(if refused { Exit::Usage } else { Exit::Kernel }, &report)
        }
    }
}

/// Watch one run over a WebSocket, submitting first if asked. A connection
/// on no session is refused here (module docs).
async fn ws_watch(
    route: &WsRoute,
    hello: Hello,
    submit: Option<&str>,
    json: bool,
) -> (Source, u64) {
    let client = ws_connect(route, hello).await;
    let ack = client.ack().clone();
    let (frames, requests) = client.into_split();
    if no_session(&ack, &requests).await.is_some() {
        refuse_no_session(route, &ack, json);
    }
    if let Some(prompt) = submit {
        let request = Request::TurnSubmit {
            id: ReqId::new(),
            session: ack_session(&ack),
            input: UserInput::text(prompt),
        };
        if let Err(e) = requests.request(&request).await {
            fail(Exit::Kernel, format!("could not submit the turn: {e}"));
        }
    }
    // The requests half is kept: dropping it would close the socket.
    (Source::Ws(frames, requests), ack.last_seq.unwrap_or(0))
}

/// The sessions the machine holds, when the handshake put this connection on
/// no session (module docs); `None` when it is on one.
///
/// A single-session `serve` acks no id either, but lists its one session, so
/// "no session" is an ack without one *and* an empty `sessions.list`.
async fn no_session(
    ack: &orrery_transport::listener::pipe::HelloAck,
    requests: &ws::WsRequests,
) -> Option<Vec<SessionInfo>> {
    if ack.session.is_some() {
        return None;
    }
    let reply = requests
        .raw(serde_json::json!({ "t": SESSIONS_LIST, "id": format!("attach-{}", ReqId::new()) }))
        .await
        .ok()?;
    let list: Vec<SessionInfo> =
        serde_json::from_value(reply.get("sessions").cloned().unwrap_or_default()).ok()?;
    list.is_empty().then_some(list)
}

/// The way to start a session on what `route` reaches, and attach to it.
fn start_one(route: &WsRoute) -> String {
    if route.label.contains("://") {
        let sep = if route.label.contains('?') { '&' } else { '?' };
        format!("orrery attach '{}{sep}session=new'", route.label)
    } else {
        format!("orrery attach {}/new", route.label)
    }
}

/// What a connection on no session is told.
fn no_session_why(label: &str) -> String {
    format!("`{label}` holds no session yet, so there is nothing to attach to")
}

/// Refuse a connection on no session where nobody can be asked which one
/// (`-p`, `--json`, a pipe): the forms that work, exit 2. `--json` prints
/// the refusal as a JSON object on stdout.
fn refuse_no_session(
    route: &WsRoute,
    ack: &orrery_transport::listener::pipe::HelloAck,
    json: bool,
) -> ! {
    let why = no_session_why(&route.label);
    let start = start_one(route);
    if json {
        let mut accepted =
            vec![serde_json::json!({ "what": "start one and attach to it", "how": start })];
        accepted.extend(
            FORMS
                .iter()
                .map(|(what, how)| serde_json::json!({ "what": what, "how": how })),
        );
        let body = serde_json::json!({
            "refused": why,
            "reason": "no_session",
            "machine": ack.machine,
            "accepted": accepted,
        });
        println!("{body}");
        Exit::Usage.exit()
    }
    let mut report = Report::failure(why).step("start one and attach to it", start);
    for (what, how) in FORMS {
        report = report.step(what, how);
    }
    fail_with(Exit::Usage, &report)
}

/// Ask which session to attach to, on a connection that is on none: the
/// rows `sessions.list` answered, numbered, and `new`. Empty input (or
/// `new`) starts one; a number or an id picks that one; `q` or end of input
/// leaves (`None`).
fn pick(
    label: &str,
    list: &[SessionInfo],
    input: &mut dyn std::io::BufRead,
    out: &mut dyn std::io::Write,
) -> Option<String> {
    if list.is_empty() {
        let _ = writeln!(out, "{}", no_session_why(label));
    } else {
        let _ = writeln!(out, "sessions on `{label}`:");
        for (n, row) in list.iter().enumerate() {
            let about = row.label.as_deref().unwrap_or("");
            let _ = writeln!(out, "  {:>3}  {}  {}  {about}", n + 1, row.id, row.state);
        }
    }
    let _ = writeln!(out, "  new  start one");
    let _ = write!(out, "attach to [new] (q leaves): ");
    let _ = out.flush();
    let mut line = String::new();
    if input.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let choice = line.trim();
    match choice {
        "" | "new" | "n" => Some(orrery_transport::node::NEW.to_owned()),
        "q" | "quit" => None,
        _ => Some(
            choice
                .parse::<usize>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .and_then(|i| list.get(i))
                .map_or_else(|| choice.to_owned(), |row| row.id.clone()),
        ),
    }
}

/// Forward the person's requests down a WebSocket until it closes.
async fn forward_ws(
    rx: Arc<tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<Request>>>,
    requests: ws::WsRequests,
) {
    while let Some(request) = rx.lock().await.recv().await {
        if requests.send(&request).is_err() {
            return;
        }
    }
}

/// What the TUI needs to follow its session to another machine: the
/// `Hello` it attached with, the queue its keys go to, and the task that
/// forwards that queue down the connection now.
struct Reattach {
    hello: Hello,
    rx: Arc<tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<Request>>>,
    forward: tokio::task::JoinHandle<()>,
}

/// The relay's route to `session` on `machine` (an id on the account), with
/// this terminal's sign-in; `None` when it has none.
fn moved_route(machine: &str, session: &str) -> Option<WsRoute> {
    #[cfg(feature = "cloud")]
    {
        let login = crate::cmd::cloud::client_login()?;
        Some(WsRoute {
            url: format!(
                "{}/client/{machine}/{session}",
                orrery_relay::cloud::ws_url(&login.relay_url)
            ),
            token: Some(login.token),
            label: machine.to_owned(),
            relayed: true,
        })
    }
    #[cfg(not(feature = "cloud"))]
    {
        let _ = (machine, session);
        None
    }
}

/// `frame` with every `requester` numbered `from` numbered `to`: the screen
/// keeps the number it opened with, whatever the machine it follows to gave.
///
/// shortcut: a JSON Patch that replaces only `/…/requester/conn` is not
/// seen; flows add their surfaces whole today. Upgrade: tell the renderer
/// its new number (a `RenderCtx` it can update) if that changes.
fn renumbered(frame: Frame, from: orrery_proto::ConnId, to: orrery_proto::ConnId) -> Frame {
    fn walk(v: &mut serde_json::Value, from: u64, to: u64) -> bool {
        match v {
            serde_json::Value::Object(o) => {
                let mut changed = false;
                if let Some(conn) = o.get_mut("requester").and_then(|r| r.get_mut("conn"))
                    && conn.as_u64() == Some(from)
                {
                    *conn = to.into();
                    changed = true;
                }
                o.values_mut().fold(changed, |c, v| walk(v, from, to) | c)
            }
            serde_json::Value::Array(a) => a.iter_mut().fold(false, |c, v| walk(v, from, to) | c),
            _ => false,
        }
    }
    let Ok(mut value) = serde_json::to_value(&frame.event) else {
        return frame;
    };
    if !walk(&mut value, from.0, to.0) {
        return frame;
    }
    match serde_json::from_value(value) {
        Ok(event) => Frame { event, ..frame },
        Err(_) => frame,
    }
}

/// What a screen that followed its session says: the source's banner
/// (decision 0014 §6), which this one line replaces on screen, then where it is now.
fn followed_line(moved: &serde_json::Value, name: &str) -> String {
    #[cfg(feature = "cloud")]
    if let (Some(by), Some(at)) = (moved["by"].as_str(), moved["at"].as_i64()) {
        return format!(
            "{} · attached on {name}",
            crate::cmd::handoff::banner(name, by, at)
        );
    }
    let _ = moved;
    format!("attached on {name}")
}

/// A line on the screen, as the node's own diagnosis lines are drawn.
fn said_line(text: &str, level: &str) -> Frame {
    Frame {
        seq: 0,
        merged_from: None,
        event: AguiEvent::Custom {
            name: "orrery.session.setup".to_owned(),
            value: serde_json::json!({ "phase": "diagnosis", "cause": "handoff", "level": level, "text": text }),
        },
    }
}

/// A node session's frames, noting the run in flight so Esc can name it,
/// and following the session when it moves (`orrery.moved`, decision 0014).
struct Live {
    frames: LiveFrames,
    run: Arc<std::sync::Mutex<Option<TurnId>>>,
    moved: Option<Reattach>,
    /// After following a move: the replayed frames up to this `seq` are the
    /// transcript already on screen, and are skipped (the screen's state is not).
    drawn: u64,
    /// The number this screen was given when it opened: what it reads as
    /// "mine" on a question's `requester` (decision 0058 §5).
    own: orrery_proto::ConnId,
    /// After following a move: the number the new machine gave this
    /// connection, read back as [`Live::own`] so the screen still answers
    /// its own questions and draws the others' read-only.
    renumber: Option<orrery_proto::ConnId>,
    /// The run this screen saw start and not end.
    open: OpenRun,
    /// A frame to hand out before reading the next one.
    queued: Option<Frame>,
}

/// The run a screen saw start and not end. A move ends it on this screen:
/// a move starts at a turn boundary (decision 0014 §5), so the run in flight
/// is the `/handoff` flow itself, whose end the old machine never sends once
/// it has said `moved`. Left open, the screen reads "Turn running" on the new
/// machine and queues every prompt.
#[derive(Default)]
struct OpenRun(Option<(String, String)>);

impl OpenRun {
    fn see(&mut self, event: &AguiEvent) {
        match event {
            AguiEvent::RunStarted { thread_id, run_id } => {
                self.0 = Some((thread_id.clone(), run_id.clone()));
            }
            AguiEvent::RunFinished { .. } | AguiEvent::RunError { .. } => self.0 = None,
            _ => {}
        }
    }

    /// The end of the open run, said here, once.
    fn end(&mut self) -> Option<Frame> {
        let (thread_id, run_id) = self.0.take()?;
        Some(Frame {
            seq: 0,
            merged_from: None,
            event: AguiEvent::RunFinished {
                thread_id,
                run_id,
                result: None,
                outcome: None,
                usage: None,
            },
        })
    }
}

/// Whether a frame replayed after a move is something this screen has
/// already drawn: everything but the declared state, which the new machine
/// says again.
fn already_drawn(frame: &Frame, drawn: u64) -> bool {
    frame.seq != 0
        && frame.seq <= drawn
        && !matches!(
            frame.event,
            AguiEvent::StateSnapshot { .. } | AguiEvent::StateDelta { .. }
        )
}

impl Live {
    /// The session moved to `machine`: attach there, by its id, through the
    /// relay; the keys follow. A line says so, or says how to do it by hand.
    async fn follow(&mut self, value: &serde_json::Value) -> Option<Frame> {
        let machine = value["machine"].as_str()?;
        let name = value["machine_name"].as_str().unwrap_or(machine);
        let again = self.moved.as_ref()?;
        let session = again
            .hello
            .session
            .clone()
            .or_else(|| value["session"].as_str().map(str::to_owned))?;
        let by_hand = format!("`orrery attach {name}/{session}`");
        let Some(route) = moved_route(machine, &session) else {
            return Some(said_line(
                &format!("moved to {name}: sign in (`orrery login <relay>`), then {by_hand}"),
                "warn",
            ));
        };
        let hello = Hello {
            session: Some(session.clone()),
            since: None,
            ..again.hello.clone()
        };
        match ws::connect(&route.url, hello, route.token.as_deref()).await {
            Ok(client) => {
                // What the new machine replays up to its `last_seq` is the
                // history this screen already drew: not drawn twice.
                self.drawn = client.ack().last_seq.unwrap_or(0);
                self.renumber = client.ack().conn.filter(|c| *c != self.own);
                let (frames, requests) = client.into_split();
                let again = self.moved.as_mut()?;
                again.forward.abort();
                again.forward = tokio::spawn(forward_ws(Arc::clone(&again.rx), requests));
                self.frames = LiveFrames::Ws(frames);
                let attached = said_line(&followed_line(value, name), "warn");
                *self.run.lock().expect("run") = None;
                match self.open.end() {
                    Some(ended) => {
                        self.queued = Some(attached);
                        Some(ended)
                    }
                    None => Some(attached),
                }
            }
            Err(e) => Some(said_line(
                &format!("could not attach on {name} ({e}): {by_hand}"),
                "error",
            )),
        }
    }
}

#[async_trait]
impl Frames for Live {
    async fn next_frame(&mut self) -> Option<Frame> {
        if let Some(queued) = self.queued.take() {
            return Some(queued);
        }
        let mut frame = self.frames.next_frame().await?;
        while already_drawn(&frame, self.drawn) {
            frame = self.frames.next_frame().await?;
        }
        if let AguiEvent::Custom { name, value } = &frame.event
            && name == "orrery.moved"
        {
            let value = value.clone();
            return self.follow(&value).await.or(Some(frame));
        }
        if let Some(new) = self.renumber {
            frame = renumbered(frame, new, self.own);
        }
        self.open.see(&frame.event);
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

/// Which run `attach` watches, and so where it stops. With a turn
/// submitted, it is that turn: the history replayed first (up to `history`,
/// the ack's `last_seq`) ends in earlier runs' ends, which do not count. With
/// nothing submitted, it is the first run the frames show, replayed or live
/// (`serve`'s "re-attach replays the turn that ran without you"). A run ends
/// finished, or in an error.
///
/// Found on the stack: `attach <machine>/<session> -p …` on a session with a
/// finished turn exited at the replayed end, before its own turn ran; and a
/// turn that failed never ended the watch.
struct Watched {
    history: u64,
}

impl Watched {
    /// `history`: the ack's `last_seq` when a turn was submitted, else 0.
    fn new(history: u64) -> Self {
        Self { history }
    }

    /// Whether the watch ends with `frame` (drawn first).
    fn ends_with(&self, frame: &Frame) -> bool {
        let end =
            render::is_run_finished(frame) || matches!(frame.event, AguiEvent::RunError { .. });
        let replayed = frame.seq != 0 && frame.seq <= self.history;
        end && !replayed
    }
}

/// A connected renderer's frames, whichever transport carried them.
enum Source {
    /// A named pipe or UDS, and the id of the turn submitted down it: its
    /// refusal (a session moving away, say) ends the watch saying why.
    Pipe(
        Box<PipeClient<interprocess::local_socket::tokio::Stream>>,
        Option<String>,
    ),
    /// A WebSocket: a node's `/ws`, or through the relay. Its requests half
    /// is held so the socket stays open.
    Ws(ws::WsFrames, #[allow(dead_code)] ws::WsRequests),
}

impl Source {
    /// The next frame, or `None` when the stream ends.
    async fn next(&mut self) -> Option<Frame> {
        match self {
            Source::Pipe(client, sent) => loop {
                match client.next_message().await? {
                    orrery_transport::reply::Inbound::Frame(frame) => return Some(frame),
                    orrery_transport::reply::Inbound::Reply(r)
                        if !r.ok && r.req_id.is_some() && r.req_id == *sent =>
                    {
                        fail(
                            Exit::Kernel,
                            format!(
                                "could not submit the turn: {}",
                                r.error.unwrap_or_else(|| "refused".to_owned())
                            ),
                        )
                    }
                    orrery_transport::reply::Inbound::Reply(_) => {}
                }
            },
            Source::Ws(frames, _) => frames.next_frame().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After a move the new machine replays the whole session: what the
    /// screen drew is skipped, the declared screen and what is new are not.
    #[test]
    fn a_followed_move_draws_the_history_once() {
        let text = |seq| {
            Frame::new(
                seq,
                AguiEvent::TextMessageContent {
                    message_id: "m".into(),
                    delta: "hi".into(),
                },
            )
        };
        let ui = Frame::new(
            3,
            AguiEvent::StateSnapshot {
                snapshot: serde_json::json!({}),
            },
        );
        assert!(already_drawn(&text(2), 5));
        assert!(!already_drawn(&text(6), 5), "new on the other machine");
        assert!(!already_drawn(&ui, 5), "the screen is declared again");
        assert!(
            !already_drawn(&text(2), 0),
            "before any move, nothing is skipped"
        );
    }

    /// The `/handoff` flow's run is open when the session moves: following
    /// the move ends it on this screen, once, so the next prompt is sent and
    /// not queued behind a run that ended on the old machine.
    #[test]
    fn a_followed_move_ends_the_run_the_old_machine_left_open() {
        let mut open = OpenRun::default();
        assert!(open.end().is_none(), "nothing open, nothing ended");
        open.see(&AguiEvent::RunStarted {
            thread_id: "s".into(),
            run_id: "flow".into(),
        });
        let ended = open.end().expect("the open run ends");
        assert!(
            matches!(&ended.event, AguiEvent::RunFinished { thread_id, run_id, .. } if thread_id == "s" && run_id == "flow"),
            "{ended:?}"
        );
        assert!(open.end().is_none(), "once");
        open.see(&AguiEvent::RunStarted {
            thread_id: "s".into(),
            run_id: "turn".into(),
        });
        open.see(&AguiEvent::RunFinished {
            thread_id: "s".into(),
            run_id: "turn".into(),
            result: None,
            outcome: None,
            usage: None,
        });
        assert!(open.end().is_none(), "a run that ended stays ended");
    }

    /// After a move the new machine numbers this connection afresh: a
    /// question this screen asked there is still drawn as its own, and one
    /// another screen asked stays read-only.
    #[test]
    fn a_followed_screen_keeps_its_own_number_on_questions() {
        use orrery_proto::ConnId;
        let asked = |conn: u64| {
            Frame::new(
                7,
                AguiEvent::StateSnapshot {
                    snapshot: serde_json::json!({ "surfaces": [{ "id": "q", "props": { "requester": { "conn": conn, "client": "ratatui" } } }] }),
                },
            )
        };
        let conn = |f: &Frame| match &f.event {
            AguiEvent::StateSnapshot { snapshot } => {
                snapshot["surfaces"][0]["props"]["requester"]["conn"].clone()
            }
            _ => serde_json::Value::Null,
        };
        let mine = renumbered(asked(9), ConnId(9), ConnId(3));
        assert_eq!(
            conn(&mine),
            3,
            "asked here, after the move: still this screen's"
        );
        assert_eq!(mine.seq, 7);
        let theirs = renumbered(asked(4), ConnId(9), ConnId(3));
        assert_eq!(conn(&theirs), 4, "another screen's question is left alone");
    }

    /// The source's banner is the line a followed screen keeps: it says who
    /// moved it and when, then where it is attached now.
    #[cfg(feature = "cloud")]
    #[test]
    fn a_followed_move_keeps_the_banner() {
        let moved = serde_json::json!({ "machine": "m-b", "machine_name": "beta", "by": "ratatui", "at": 50_400 });
        assert_eq!(
            followed_line(&moved, "beta"),
            "Moved to beta by ratatui at 14:00 UTC · attached on beta"
        );
        assert_eq!(
            followed_line(&serde_json::json!({}), "beta"),
            "attached on beta"
        );
    }

    #[test]
    fn the_run_watched_is_past_the_history() {
        let at = Frame::new;
        let finished = || AguiEvent::RunFinished {
            thread_id: "t".into(),
            run_id: "r".into(),
            result: None,
            outcome: None,
            usage: None,
        };
        let error = || AguiEvent::RunError {
            message: "authentication: refused".into(),
            code: Some("turn:auth".into()),
            result: None,
            usage: None,
        };
        // `-p` on a history (to 20) holding a finished turn and a failed one:
        // neither ends the watch; its own run's end does, a failure too.
        let w = Watched::new(20);
        assert!(!w.ends_with(&at(16, finished())));
        assert!(!w.ends_with(&at(19, error())));
        assert!(w.ends_with(&at(25, finished())));
        assert!(w.ends_with(&at(25, error())), "a failed run ends it too");
        // Nothing submitted (history 0): the first run shown, replayed too.
        assert!(Watched::new(0).ends_with(&at(4, finished())));
        assert!(Watched::new(0).ends_with(&at(16, finished())));
    }

    #[test]
    fn attach_target_reads_sessions_endpoints_and_machines() {
        assert_eq!(
            target(Some("pipe:x")),
            Ok(Target::Endpoint("pipe:x".into()))
        );
        assert_eq!(
            target(Some("inproc:")),
            Ok(Target::Endpoint("inproc:".into()))
        );
        assert_eq!(target(Some("abc")), Ok(Target::Local(Some("abc".into()))));
        assert_eq!(target(Some("new")), Ok(Target::Local(Some("new".into()))));
        assert_eq!(
            target(Some("local/abc")),
            Ok(Target::Local(Some("abc".into())))
        );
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

    fn socket(arg: &str) -> (String, Option<String>) {
        match target(Some(arg)) {
            Ok(Target::Socket { url, token, given }) => {
                assert_eq!(given, arg);
                (url, token)
            }
            other => panic!("`{arg}` read as {other:?}"),
        }
    }

    #[test]
    fn attach_target_with_a_scheme_is_an_endpoint_never_a_machine() {
        // A node's HTTP listener: its WebSocket.
        assert_eq!(
            socket("http://127.0.0.1:7400"),
            ("ws://127.0.0.1:7400/ws".into(), None)
        );
        assert_eq!(
            socket("http://127.0.0.1:7400/"),
            ("ws://127.0.0.1:7400/ws".into(), None)
        );
        assert_eq!(
            socket("https://box.example"),
            ("wss://box.example/ws".into(), None)
        );
        assert_eq!(
            socket("http://tok@127.0.0.1:7400"),
            ("ws://127.0.0.1:7400/ws".into(), Some("tok".into()))
        );
        assert_eq!(
            socket("http://127.0.0.1:7400?session=new"),
            ("ws://127.0.0.1:7400/ws?session=new".into(), None)
        );
        // A WebSocket as given; `/ws` only when there is no path.
        assert_eq!(
            socket("ws://127.0.0.1:7400"),
            ("ws://127.0.0.1:7400/ws".into(), None)
        );
        assert_eq!(
            socket("ws://127.0.0.1:7400/ws"),
            ("ws://127.0.0.1:7400/ws".into(), None)
        );
        assert_eq!(
            socket("wss://relay.example/client/box/abc"),
            ("wss://relay.example/client/box/abc".into(), None)
        );
        assert_eq!(
            socket("WSS://relay.example/client/box/abc"),
            ("wss://relay.example/client/box/abc".into(), None)
        );
    }

    #[test]
    fn attach_target_refuses_what_it_cannot_read_saying_what_to_pass() {
        let ftp = target(Some("ftp://x")).unwrap_err();
        assert!(
            ftp.contains("http(s)://") && ftp.contains("ws(s)://"),
            "{ftp}"
        );
        let bare = target(Some("127.0.0.1:7400")).unwrap_err();
        assert!(bare.contains("http://127.0.0.1:7400"), "{bare}");
        let hostless = target(Some("ws:///ws")).unwrap_err();
        assert!(hostless.contains("no host"), "{hostless}");
    }

    fn row(id: &str) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            label: None,
            clients: 0,
            last_seq: None,
            started_ms: 0,
            state: "idle".into(),
            needs_you: false,
            cost_usd: None,
            ctx_pct: None,
            repo: None,
            default: false,
        }
    }

    fn picked(list: &[SessionInfo], typed: &str) -> (Option<String>, String) {
        let mut out = Vec::new();
        let choice = pick("box", list, &mut typed.as_bytes(), &mut out);
        (choice, String::from_utf8(out).expect("utf-8"))
    }

    #[test]
    fn attach_picker_on_no_session_offers_new_and_reads_the_choice() {
        let (choice, said) = picked(
            &[],
            "
",
        );
        assert_eq!(choice.as_deref(), Some("new"));
        assert!(
            said.contains("holds no session") && said.contains("new"),
            "{said}"
        );
        assert_eq!(
            picked(
                &[],
                "q
"
            )
            .0,
            None
        );
        assert_eq!(picked(&[], "").0, None, "end of input leaves");
        let list = [row("s-1"), row("s-2")];
        let (choice, said) = picked(
            &list, "2
",
        );
        assert_eq!(choice.as_deref(), Some("s-2"));
        assert!(said.contains("s-1") && said.contains("s-2"), "{said}");
        assert_eq!(
            picked(
                &list, "s-1
"
            )
            .0
            .as_deref(),
            Some("s-1")
        );
        assert_eq!(
            picked(
                &list, "new
"
            )
            .0
            .as_deref(),
            Some("new")
        );
    }

    #[test]
    fn attach_no_session_names_how_to_start_one_for_the_route() {
        let url = WsRoute {
            url: "ws://h:1/ws".into(),
            token: None,
            label: "http://h:1".into(),
            relayed: false,
        };
        assert_eq!(start_one(&url), "orrery attach 'http://h:1?session=new'");
        let machine = WsRoute {
            label: "box".into(),
            relayed: true,
            ..url
        };
        assert_eq!(start_one(&machine), "orrery attach box/new");
    }
}
