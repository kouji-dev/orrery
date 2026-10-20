//! Bare `orrery`: a kernel in this process, with a renderer on the hub.
//!
//! Which renderer is [`ui::resolve`](crate::ui::resolve)'s answer — the build's
//! drawing client on a tty, its machine-readable one down a pipe, and whatever
//! `--ui <id>` names otherwise. **This file cannot tell them apart.** A linked
//! renderer is handed frames off the hub and a control channel; a described one
//! is handed an endpoint and started as a child. Neither is reached by a branch
//! naming it, which is what "no privileged client" means in code — the claim
//! this module doc used to make while a `match` two lines below it named two.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md` tasks 1, 2 and 10, and
//! `harness/docs/plans/19-extension-seams.md` task C.

use std::sync::Arc;

use orrery_client_host::{ClientKind, Control, Frames, RenderCtx, RendererFactory};

use crate::args::Cli;
use crate::control::KernelControl;
use crate::exit::{Exit, fail};
use crate::render::HubFrames;
use crate::ui;

/// Start an interactive session.
pub fn dispatch(cli: &Cli) -> ! {
    let catalog = crate::cmd::layers::clients_for_a_person(cli);
    let default = crate::cmd::layers::ui_default(cli);
    // Nobody named a client: the role chose (decision 0040 §2.3).
    let automatic = !cli.json && cli.ui.is_none() && default.is_none();
    let def = ui::resolve(
        cli.ui.as_deref(),
        default.as_deref(),
        cli.json,
        ui::stdout_is_tty(),
        &catalog,
    )
    .unwrap_or_else(|e| fail(Exit::Usage, e));
    // What the client draws is checked before anything starts (decision 0040
    // §4): one that cannot run is refused here, naming what it lacks.
    let admitted = ui::admit(&def, &catalog).unwrap_or_else(|e| fail(Exit::Usage, e));
    match &def.kind {
        ClientKind::InProcess(factory) | ClientKind::Native(_, factory) => linked(
            cli,
            &def.id,
            Arc::clone(factory),
            def.role,
            admitted,
            automatic,
        ),
        // A package's client: spawned by its runtime, contained, on the
        // client role's channel (plan 36 task 2, decision 0038).
        ClientKind::Declared(declared) => packaged(
            cli,
            &def.id,
            declared,
            def.role,
            admitted.expect("a declared client is admitted"),
        ),
    }
}

/// A renderer linked into this build, on the in-process transport.
///
/// It subscribes to the same [`Hub`](orrery_transport::Hub) an external client
/// reaches over a pipe, and submits through the same control RPC. The only
/// thing it is spared is the transport hop.
fn linked(
    cli: &Cli,
    id: &str,
    factory: Arc<dyn RendererFactory>,
    def_role: orrery_client_host::Role,
    admitted: Option<ui::Admitted>,
    automatic: bool,
) -> ! {
    // A client that draws for a person reads keys from the terminal. With stdin
    // closed or piped it would wait for input that cannot come: say what is
    // missing and quit, before a session is built.
    if !matches!(def_role, orrery_client_host::Role::Machine) && !ui::stdin_is_tty() {
        fail(
            Exit::Usage,
            format!(
                concat!(
                    "no terminal to draw in: stdin is not a terminal, so client \"{id}\" cannot read keys. ",
                    "Use `orrery run -p \"...\"` to send a prompt, `--json` for events, or `orrery serve` and `orrery attach`"
                ),
                id = id
            ),
        );
    }
    // The session first, the renderer second. Opening a drawing client puts
    // the terminal in raw mode, and every way out of building a session is a
    // `process::exit` that never restores it: the shell was left unusable by
    // the one failure a first run is most likely to hit. Nothing here draws
    // until the kernel exists.
    let session = crate::cmd::open_session(cli);
    // Trust is settled before the renderer opens. Asking may put a question on
    // screen through a renderer of its own, which leaves the alternate screen
    // when it is answered; asked after this one had entered it, the session
    // would draw on the main screen, over the answer's confirmation.
    let trusted = crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref())
        .trust
        .is_trusted();

    let ctx = RenderCtx {
        tty: ui::stdout_is_tty(),
        interactive: true,
        conn: orrery_proto::ConnId::LOCAL,
    };
    // The renderer owns the terminal from here: a log line on stderr would
    // land in its screen.
    if !matches!(def_role, orrery_client_host::Role::Machine) && ctx.tty {
        crate::logging::divert();
    }
    let mut renderer = match factory.open(ctx) {
        Ok(renderer) => renderer,
        Err(e) => fail(
            Exit::Kernel,
            format!("could not start the renderer: {e}. Pipe the output for `--json`."),
        ),
    };
    let control = Arc::new(Kernel(KernelControl::with_flows(
        &session,
        config_source(cli),
    )));
    let answerers = Arc::clone(session.publisher().answerers());
    let hub = session.hub();
    // A person gets the banner, and onboarding when nothing is set up. A
    // script down a pipe gets neither: its stdout is a stream somebody is
    // parsing, and a run it did not ask for is a run it has to skip.
    let greet = matches!(def_role, orrery_client_host::Role::Human)
        || (matches!(def_role, orrery_client_host::Role::Named) && crate::ui::stdout_is_tty());

    let machine = matches!(def_role, orrery_client_host::Role::Machine);
    let mut silent = false;
    let outcome = session.harness().block_on(async {
        // Not `until_run_finished`: an interactive session outlives a turn, and
        // the next prompt starts another.
        let frames = HubFrames::new(hub.subscribe(crate::cmd::serve::TICK), false);
        // The renderer draws through the client channel, the same messages a
        // spawned client gets, in memory (decision 0038 §5): it is handed
        // `Frames` and a `Control` and reaches no further than a child on the
        // other end of a pipe would.
        let control_dyn = Arc::clone(&control) as Arc<dyn Control>;
        let (mut frames, remote) = match &admitted {
            // An installed package's client is held to its grants and to what
            // it draws, as a spawned one is (decisions 0040, 0041).
            Some(admitted) => {
                match orrery_client_host::wire::link_as(
                    Box::new(frames),
                    control_dyn,
                    admitted.opts(Arc::clone(&answerers)),
                    orrery_ext_api::client::AttachParams::new(),
                )
                .await
                {
                    Ok(linked) => linked,
                    Err(e) => fail(Exit::Usage, format!("client \"{id}\" was refused: {e}")),
                }
            }
            // A client that draws for a person is given the animation
            // definitions (decision 0043); the machine client never is.
            None if machine => orrery_client_host::wire::link(Box::new(frames), control_dyn).await,
            None => {
                let opts = orrery_client_host::wire::ServeOpts::linked()
                    .with_anims(orrery_client_host::anim::builtin().to_vec());
                match orrery_client_host::wire::link_as(
                    Box::new(frames),
                    control_dyn,
                    opts,
                    orrery_ext_api::client::AttachParams::new(),
                )
                .await
                {
                    Ok(linked) => linked,
                    Err(e) => fail(
                        Exit::Kernel,
                        format!("the in-process client channel did not attach: {e}"),
                    ),
                }
            }
        };
        // Subscribed first, so nothing the banner publishes is missed.
        if greet && let Some(flows) = control.0.flows() {
            flows.start(env!("CARGO_PKG_VERSION"), trusted);
        }
        // A continued session whose last run was cut off carries on at once,
        // agents and all (decision 0011 section 4).
        if session_resumes(&control) {
            control.0.submit(CONTINUE.to_owned());
        }
        // The renderer returns when the person leaves: Ctrl+D, `/quit`. The
        // terminal closing does not wait for it.
        let mut counted = Counting {
            inner: &mut frames,
            seen: 0,
        };
        let outcome = tokio::select! {
            outcome = renderer.render(&mut counted, &remote) => outcome,
            () = quit_signal(false) => Ok(()),
        };
        // The machine role was picked by the pipe, not by a person, and it
        // had nothing to do: say so rather than exit 0 with no output at all
        // (plan 36 gap 5).
        if outcome.is_ok() && automatic && machine && counted.seen == 0 {
            silent = true;
        }
        // Leaving is not cancelling (decision 0028): what still runs ends
        // `closed`, and `--continue` carries it on.
        control.0.close_all();
        control.0.settle(SETTLE).await;
        outcome
    });

    if silent {
        fail(
            Exit::Usage,
            "no prompt on stdin: bare `orrery` down a pipe runs the kernel's json output, which reads one prompt per line. Pipe one (`echo \"...\" | orrery`), use `orrery run -p \"...\"`, or run `orrery` at a terminal",
        );
    }
    match outcome {
        Ok(()) => Exit::Ok.exit(),
        Err(e) => fail(Exit::Kernel, e),
    }
}

/// Counts what a renderer was handed, so a machine client that drew nothing at
/// all can be told apart from one that ran.
struct Counting<'a> {
    inner: &'a mut dyn Frames,
    seen: usize,
}

#[async_trait::async_trait]
impl Frames for Counting<'_> {
    async fn next_frame(&mut self) -> Option<orrery_agui::Frame> {
        let f = self.inner.next_frame().await;
        self.seen += usize::from(f.is_some());
        f
    }
    async fn next_batch(&mut self) -> Vec<orrery_agui::Frame> {
        let b = self.inner.next_batch().await;
        self.seen += b.len();
        b
    }
}

/// How long a quit waits for what runs to settle before the process exits.
pub(crate) const SETTLE: std::time::Duration = std::time::Duration::from_secs(2);

/// The process is asked to go away from outside: the terminal window closing,
/// a logoff or shutdown, `SIGHUP` / `SIGTERM` — and Ctrl+C when `ctrl_c`, for
/// a host whose terminal is not in raw mode (`serve`, `run -p`). Never
/// resolves when none of them can be listened for.
pub(crate) async fn quit_signal(ctrl_c: bool) {
    // Each listened for on its own: one this process cannot have is not a
    // reason to miss the others.
    macro_rules! on {
        ($listener:expr) => {
            async {
                match $listener {
                    Ok(mut l) => {
                        l.recv().await;
                    }
                    Err(_) => std::future::pending::<()>().await,
                }
            }
        };
    }
    let interrupt = async {
        if !ctrl_c || tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(windows)]
    {
        use tokio::signal::windows;
        tokio::select! {
            () = on!(windows::ctrl_close()) => {}
            () = on!(windows::ctrl_shutdown()) => {}
            () = on!(windows::ctrl_logoff()) => {}
            () = on!(windows::ctrl_break()) => {}
            () = interrupt => {}
        }
    }
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        tokio::select! {
            () = on!(signal(SignalKind::hangup())) => {}
            () = on!(signal(SignalKind::terminate())) => {}
            () = interrupt => {}
        }
    }
    #[cfg(not(any(windows, unix)))]
    interrupt.await;
}

/// What an interrupted run is continued with.
pub const CONTINUE: &str = "Continue where you left off.";

/// Whether the session opened on a run the last process was cut off in.
fn session_resumes(control: &Kernel) -> bool {
    control.0.harness().interrupted().is_some()
}

/// The kernel, as something a renderer may ask for things.
///
/// Everything a renderer can want is a control RPC, and this is the whole of
/// what it can reach: no kernel handle, no session, no store. Each method is
/// the same call an external client makes over `POST /control`.
struct Kernel(Arc<KernelControl>);

impl Control for Kernel {
    fn submit(&self, text: String) {
        self.0.submit(text);
    }

    fn cancel(&self) {
        self.0.cancel_all();
    }

    fn consent(&self, prompt: &str, answer: orrery_proto::ConsentAnswerKind) {
        self.0.consent(prompt, answer);
    }

    fn intent(&self, surface: &str, value: serde_json::Value) {
        self.0.intent(surface, value);
    }

    fn command(&self, name: &str, args: Option<serde_json::Value>) {
        self.0.command(name, args);
    }

    fn ui_intent(&self, node: &str, action: &str, value: serde_json::Value) {
        self.0.ui_intent(node, action, value);
    }

    fn watch(&self, ext: &str, key: &str) -> Result<orrery_client_host::Watched, String> {
        self.0
            .watch(ext, key)
            .map(|(watch, value)| orrery_client_host::Watched { watch, value })
    }

    fn unwatch(&self, watch: u64) {
        self.0.unwatch(watch);
    }
}

/// Where `/model` and `/providers` read and save settings: this session's
/// workspace and profile, and the user layer.
pub(crate) fn config_source(cli: &Cli) -> crate::flows::ConfigSource {
    crate::flows::ConfigSource {
        workspace: cli
            .workspace
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default(),
        profile: cli.profile.clone(),
        user_dir: orrery_config::layer::user_dir(),
    }
}

/// How long a packaged client with the terminal has to connect its channel.
const ATTACH_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// A client an installed package declares (plan 36 task 2).
///
/// Started by its runtime, contained like any extension (ending this process
/// ends it), and served on the client role's channel: with the `tty` grant it
/// inherits the terminal and the channel is a loopback socket named in
/// `ORRERY_ENDPOINT` (proved by `ORRERY_TOKEN`); without it stdio is the
/// channel. Either way the messages are `orrery-client/1`, refused by grant.
fn packaged(
    cli: &Cli,
    id: &str,
    declared: &orrery_client_host::DeclaredClient,
    role: orrery_client_host::Role,
    admitted: ui::Admitted,
) -> ! {
    use orrery_ext_api::ClientGrant;

    let file = &declared.manifest_file;
    let manifest = std::fs::read_to_string(file)
        .map_err(|e| format!("cannot read {}: {e}", file.display()))
        .and_then(|src| {
            orrery_ext_api::ExtensionManifest::from_toml_str(&src, file.display().to_string())
                .map_err(|e| e.to_string())
        })
        .unwrap_or_else(|e| {
            fail(
                Exit::Usage,
                format!("client \"{id}\" of extension `{}`: {e}", declared.ext),
            )
        });
    let root = file
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    // The grants held are the manifest's less what a managed layer refuses.
    let tty = admitted.grants.contains(&ClientGrant::Tty);

    let session = crate::cmd::open_session(cli);
    let answerers = Arc::clone(session.publisher().answerers());
    let control = Arc::new(Kernel(KernelControl::with_flows(
        &session,
        config_source(cli),
    )));
    let person = matches!(role, orrery_client_host::Role::Human)
        || (matches!(role, orrery_client_host::Role::Named) && crate::ui::stdout_is_tty());
    let trusted = crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref())
        .trust
        .is_trusted();
    let hub = session.hub();
    let session_id = session.id().to_string();
    let token = orrery_proto::CallId::new().to_string();

    let outcome = session.harness().block_on(async {
        let listener = if tty {
            match tokio::net::TcpListener::bind(("127.0.0.1", 0)).await {
                Ok(l) => Some(l),
                Err(e) => fail(
                    Exit::Kernel,
                    format!("could not open the client channel: {e}"),
                ),
            }
        } else {
            None
        };
        let endpoint = match &listener {
            Some(l) => format!(
                "tcp://{}",
                l.local_addr()
                    .map_or_else(|_| "127.0.0.1:0".to_owned(), |a| a.to_string())
            ),
            None => "stdio".to_owned(),
        };
        let env = [
            ("ORRERY_ENDPOINT", endpoint),
            ("ORRERY_SESSION", session_id),
            ("ORRERY_TOKEN", token.clone()),
        ];
        // A `tty` client inherits this terminal: a log line on stderr would
        // land in its screen.
        if tty {
            crate::logging::divert();
        }
        let mut process = match orrery_harness::client::start_client(
            &manifest,
            &root,
            &declared.entry,
            tty,
            &env,
        ) {
            Ok(p) => p,
            Err(e) => fail(Exit::Usage, e),
        };

        // Subscribed **before** the screen is declared, as the linked client
        // does: what the banner and the screen publish reaches this client
        // instead of going out to nobody (the declared UI is what draws it).
        let frames = Box::new(HubFrames::new(
            hub.subscribe(crate::cmd::serve::TICK),
            false,
        ));
        if person && let Some(flows) = control.0.flows() {
            flows.start(env!("CARGO_PKG_VERSION"), trusted);
        }
        if session_resumes(&control) {
            control.0.submit(CONTINUE.to_owned());
        }
        let mut opts = admitted.opts(Arc::clone(&answerers));
        if tty {
            opts = opts.with_token(token);
        }
        let host_control = Arc::clone(&control) as Arc<dyn Control>;
        let framing = orrery_jsonrpc::Framing::ContentLength;
        let served = if let Some(listener) = listener {
            let accepted = tokio::select! {
                a = listener.accept() => a.map(|(s, _)| s).map_err(|e| e.to_string()),
                exited = process.wait() => {
                    return Err(format!(
                        "client \"{id}\" exited before it attached ({}). Its channel is $ORRERY_ENDPOINT",
                        exited.map_or_else(|e| e.to_string(), |s| s.to_string())
                    ));
                }
                () = tokio::time::sleep(ATTACH_WAIT) => Err(format!(
                    "client \"{id}\" did not attach within {}s. It reads $ORRERY_ENDPOINT and sends `client/attach` with $ORRERY_TOKEN",
                    ATTACH_WAIT.as_secs()
                )),
            };
            let (r, w) = accepted?.into_split();
            orrery_client_host::wire::serve(r, w, framing, frames, host_control, opts)
        } else {
            let Some((out, input)) = process.take_stdio() else {
                return Err("the client's stdio was not piped".to_owned());
            };
            orrery_client_host::wire::serve(out, input, framing, frames, host_control, opts)
        };

        let status = tokio::select! {
            s = process.wait() => s.map_err(|e| e.to_string()),
            () = quit_signal(false) => {
                process.kill();
                Ok(std::process::ExitStatus::default())
            }
        };
        // The client left (decision 0028): what still runs ends `closed`.
        control.0.close_all();
        control.0.settle(SETTLE).await;
        drop(served);
        if let Ok(s) = &status
            && !s.success()
        {
            // A `tty` client's stderr is the terminal's, so there is no tail to
            // show; the exit is still said (a killed client, or one that failed).
            eprintln!("orrery: client \"{id}\" exited ({s}); the session is kept");
            let tail = process.stderr_tail();
            if !tail.is_empty() {
                eprintln!("orrery: client \"{id}\" said: {}", tail.trim_end());
            }
        }
        status
    });
    match outcome {
        Ok(status) if status.success() => Exit::Ok.exit(),
        Ok(_) => Exit::TaskFailed.exit(),
        Err(e) => fail(Exit::Kernel, e),
    }
}
