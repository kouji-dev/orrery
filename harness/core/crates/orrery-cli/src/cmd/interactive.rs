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

use orrery_client_host::{ClientKind, Control, RenderCtx, RendererFactory};
use orrery_client_spec::ClientSpec;

use crate::args::Cli;
use crate::control::KernelControl;
use crate::exit::{Exit, fail};
use crate::render::HubFrames;
use crate::ui;

/// Start an interactive session.
pub fn dispatch(cli: &Cli) -> ! {
    let catalog = crate::cmd::layers::clients(cli);
    let def = ui::resolve(cli.ui.as_deref(), cli.json, ui::stdout_is_tty(), &catalog)
        .unwrap_or_else(|e| fail(Exit::Usage, e));
    match &def.kind {
        ClientKind::InProcess(factory) => linked(cli, Arc::clone(factory), def.role),
        ClientKind::External(spec) => external(cli, spec, def.role),
    }
}

/// A renderer linked into this build, on the in-process transport.
///
/// It subscribes to the same [`Hub`](orrery_transport::Hub) an external client
/// reaches over a pipe, and submits through the same control RPC. The only
/// thing it is spared is the transport hop.
fn linked(cli: &Cli, factory: Arc<dyn RendererFactory>, def_role: orrery_client_host::Role) -> ! {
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
    };
    let mut renderer = match factory.open(ctx) {
        Ok(renderer) => renderer,
        Err(e) => fail(
            Exit::Kernel,
            format!("could not start the renderer: {e}. Pipe the output for `--json`."),
        ),
    };
    let control = Kernel(KernelControl::with_flows(&session, config_source(cli)));
    let hub = session.hub();
    // A person gets the banner, and onboarding when nothing is set up. A
    // script down a pipe gets neither: its stdout is a stream somebody is
    // parsing, and a run it did not ask for is a run it has to skip.
    let greet = matches!(def_role, orrery_client_host::Role::Human)
        || (matches!(def_role, orrery_client_host::Role::Named) && crate::ui::stdout_is_tty());

    let outcome = session.harness().block_on(async move {
        // Not `until_run_finished`: an interactive session outlives a turn, and
        // the next prompt starts another.
        let mut frames = HubFrames::new(hub.subscribe(crate::cmd::serve::TICK), false);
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
        let outcome = tokio::select! {
            outcome = renderer.render(&mut frames, &control) => outcome,
            () = quit_signal(false) => Ok(()),
        };
        // Leaving is not cancelling (decision 0028): what still runs ends
        // `closed`, and `--continue` carries it on.
        control.0.close_all();
        control.0.settle(SETTLE).await;
        outcome
    });

    match outcome {
        Ok(()) => Exit::Ok.exit(),
        Err(e) => fail(Exit::Kernel, e),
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

/// `--ui <id>`: serve the kernel over HTTP and hand the endpoint to the client
/// the `[ui.<id>]` table describes.
///
/// The client is told where to attach in `ORRERY_ENDPOINT` and which session in
/// `ORRERY_SESSION`, and nothing else, because that is the entire contract a
/// third-party client has to implement. No interpreter, no bundle path and no
/// environment variable is special-cased here: what runs is the argv the table
/// wrote, expanded and spawned by `orrery-client-spec`.
fn external(cli: &Cli, spec: &ClientSpec, role: orrery_client_host::Role) -> ! {
    // Fail on the missing program *before* building a kernel: a person who
    // asked for a client this machine cannot run should get one sentence, not
    // a session that starts and then has nothing to draw it.
    if let Err(e) = ui::probe_client(spec) {
        fail(Exit::Usage, e);
    }

    let session = crate::cmd::open_session(cli);
    let control = KernelControl::with_flows(&session, config_source(cli));
    // The same start the linked client gets (decision 0002): the screen, and
    // onboarding when nothing is set up. Published before the client
    // connects; it is on the hub, and the hub re-sends the screen on attach.
    // A client named with `--ui` at a terminal is a person's too: it gets
    // the same screen (decision 0007).
    let person = matches!(role, orrery_client_host::Role::Human)
        || (matches!(role, orrery_client_host::Role::Named) && crate::ui::stdout_is_tty());
    if person
        && let Some(flows) = control.flows()
    {
        let trusted = crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref())
            .trust
            .is_trusted();
        flows.start(env!("CARGO_PKG_VERSION"), trusted);
    }
    let hub = session.hub();
    let id = session.id();
    let url = session.harness().block_on(async {
        match orrery_transport::listener::http::serve(
            std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
            hub,
            Arc::clone(&control) as Arc<dyn orrery_transport::listener::ControlHandler>,
            orrery_transport::listener::http::HttpConfig {
                token: None,
                tick: crate::cmd::serve::TICK,
            },
        )
        .await
        {
            Ok(server) => {
                let url = server.base_url();
                std::mem::forget(server);
                url
            }
            Err(e) => fail(Exit::Kernel, format!("could not listen: {e}")),
        }
    });

    let mut child = match ui::spawn_client(spec, &url, &id.to_string()) {
        Ok(child) => child,
        Err(e) => fail(Exit::Usage, e),
    };
    // A continued session whose last run was cut off carries on at once, as
    // it does for the linked client (decision 0011 section 4, 0014 §7). The
    // hub replays it to the client when it attaches.
    if control.harness().interrupted().is_some() {
        control.submit(CONTINUE.to_owned());
    }
    let waited = child.wait();
    // The client left (decision 0028): what still runs ends `closed`.
    session.harness().block_on(async {
        control.close_all();
        control.settle(SETTLE).await;
    });
    match waited {
        Ok(status) if status.success() => Exit::Ok.exit(),
        Ok(_) => Exit::TaskFailed.exit(),
        Err(e) => fail(
            Exit::Kernel,
            format!("the `{}` client would not run: {e}", spec.label()),
        ),
    }
}
