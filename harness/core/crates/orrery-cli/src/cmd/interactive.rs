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
    let catalog = crate::cmd::layers::clients(cli);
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
        // shortcut: `orrery` registers no native client (plan 39 P6), so only
        // an in-process one reaches here; drop the native half at P9.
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
    // `-i` is a person's first message. The machine client reads its prompts
    // from stdin and ends at EOF, before a prompt it did not send has run.
    if matches!(def_role, orrery_client_host::Role::Machine) && cli.prompt_interactive.is_some() {
        fail(
            Exit::Usage,
            "`-i` needs a terminal to open the session in. Without one, use `orrery run -p \"<prompt>\"`, or pipe it: `echo \"<prompt>\" | orrery --json`",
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
        // The first frame is out: extensions that watch the run start now
        // (decision 0074 §4), not before the screen.
        control.0.start_subscribers();
        // A continued session whose last run was cut off carries on at once,
        // agents and all (decision 0011 section 4).
        if session_resumes(&control) {
            control.0.submit(CONTINUE.to_owned());
        }
        if let Some(prompt) = &cli.prompt_interactive {
            control.0.submit(prompt.clone());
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

    fn extensions_status(&self) -> Result<serde_json::Value, String> {
        let rows = self.0.harness().extension_rows();
        serde_json::to_value(orrery_harness::status::aggregate([rows])).map_err(|e| e.to_string())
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

/// A `tty` client's channel (decision 0066 §4): a named pipe on Windows, a
/// Unix socket in a private folder elsewhere, unique to one spawn and good for
/// one connection. No loopback TCP port: nothing else on the machine can find
/// it by scanning, and `ORRERY_TOKEN` still proves the client at attach.
struct Channel {
    listener: interprocess::local_socket::tokio::Listener,
    /// `pipe:<name>` (Windows) or `pipe:<socket path>` (Unix).
    endpoint: String,
    /// The private folder the Unix socket lives in, removed with the channel.
    dir: Option<std::path::PathBuf>,
}

impl Channel {
    fn open() -> std::io::Result<Self> {
        let id = orrery_proto::CallId::new().to_string();
        // The uuid's tail is its random part; the pid keeps two hosts apart.
        let unique = format!(
            "orrery-client-{}-{}",
            std::process::id(),
            &id[id.len() - 12..]
        );
        #[cfg(windows)]
        let (name, dir) = (unique, None);
        #[cfg(unix)]
        let (name, dir) = {
            use std::os::unix::fs::DirBuilderExt;
            let dir = std::env::temp_dir().join(&unique);
            std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
            (dir.join("c.sock").to_string_lossy().into_owned(), Some(dir))
        };
        let listener = Self::listen(&name).inspect_err(|_| {
            if let Some(dir) = &dir {
                let _ = std::fs::remove_dir_all(dir);
            }
        })?;
        Ok(Self {
            listener,
            endpoint: format!("pipe:{name}"),
            dir,
        })
    }

    /// interprocess's defaults are what a private channel wants: on Windows
    /// the first instance only (`FILE_FLAG_FIRST_PIPE_INSTANCE`, so a squatter
    /// on the name fails this) and remote clients refused
    /// (`PIPE_REJECT_REMOTE_CLIENTS`).
    fn listen(name: &str) -> std::io::Result<interprocess::local_socket::tokio::Listener> {
        use interprocess::local_socket::ListenerOptions;
        #[cfg(windows)]
        let name = {
            use interprocess::local_socket::{GenericNamespaced, ToNsName};
            name.to_ns_name::<GenericNamespaced>()?
        };
        #[cfg(unix)]
        let name = {
            use interprocess::local_socket::{GenericFilePath, ToFsName};
            name.to_fs_name::<GenericFilePath>()?
        };
        ListenerOptions::new().name(name).create_tokio()
    }

    /// The one connection. The channel is dropped after it: nothing listens
    /// any more and the Unix folder is gone.
    async fn accept(self) -> std::io::Result<interprocess::local_socket::tokio::Stream> {
        use interprocess::local_socket::traits::tokio::Listener as _;
        self.listener.accept().await
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// A client an installed package declares (plan 36 task 2).
///
/// Started by its runtime, contained like any extension (ending this process
/// ends it), and served on the client role's channel by [`spawned`].
fn packaged(
    cli: &Cli,
    id: &str,
    declared: &orrery_client_host::DeclaredClient,
    role: orrery_client_host::Role,
    admitted: ui::Admitted,
) -> ! {
    let person = matches!(role, orrery_client_host::Role::Human)
        || (matches!(role, orrery_client_host::Role::Named) && crate::ui::stdout_is_tty());
    let trusted = crate::cmd::layers::resolve_quietly(cli, cli.profile.as_deref())
        .trust
        .is_trusted();
    let setup = crate::cmd::setup(cli);
    let publisher = Arc::new(crate::session::Publisher::new(orrery_transport::Hub::new(
        &setup.profile,
    )));
    let answerers = Arc::clone(publisher.answerers());
    // Subscribed **before** the screen is declared, as the linked client
    // does: what the banner and the screen publish reaches this client
    // instead of going out to nobody (the declared UI is what draws it).
    let frames = Box::new(HubFrames::new(
        publisher.hub().subscribe(crate::cmd::serve::TICK),
        false,
    ));
    // The client opens at once and the session is built behind it (decision
    // 0071): starting extensions can take seconds, the first time an
    // antivirus sees them. A log line from the build would land in the
    // client's screen.
    if declared.grants.iter().any(|g| g == "tty") {
        crate::logging::divert();
    }
    if person {
        declare_starting(&publisher, cli, &setup, trusted);
    }
    let deferred = Arc::new(Deferred::new(Arc::clone(&publisher)));
    let (tx, built) = tokio::sync::oneshot::channel();
    // Its own thread: the harness builds and runs on a runtime of its own.
    // Started once the client's process is, so the client is scanned first.
    let build = {
        let publisher = Arc::clone(&publisher);
        move || {
            std::thread::spawn(move || {
                let _ = tx.send(crate::session::Session::open_with(&setup, publisher));
            });
        }
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}")));
    let source = config_source(cli);
    let prompt = cli.prompt_interactive.clone();

    // The session comes back out, kept alive to the exit: dropping it here,
    // inside a runtime, would drop the harness's own runtime in one.
    let (outcome, _session) = runtime.block_on(async {
        let ready = tokio::spawn({
            let deferred = Arc::clone(&deferred);
            async move {
                let session = match built.await {
                    Ok(Ok(session)) => session,
                    Ok(Err(e)) => return Err(deferred.failed(e.to_string())),
                    Err(_) => return Err(deferred.failed("the session was not built".to_owned())),
                };
                let control = Arc::new(Kernel(KernelControl::with_flows(&session, source)));
                // The whole screen now, over the one declared while starting.
                if person && let Some(flows) = control.0.flows() {
                    flows.start(env!("CARGO_PKG_VERSION"), trusted);
                }
                control.0.start_subscribers();
                if session_resumes(&control) {
                    control.0.submit(CONTINUE.to_owned());
                }
                if let Some(prompt) = prompt {
                    control.0.submit(prompt);
                }
                deferred.ready(Arc::clone(&control) as Arc<dyn Control>);
                Ok((session, control))
            }
        });
        let status = spawned_then(
            id,
            declared,
            admitted.opts(answerers),
            "",
            true,
            frames,
            Arc::clone(&deferred) as Arc<dyn Control>,
            build,
        )
        .await;
        // Left while starting: nothing ran, so nothing waits to settle.
        if !ready.is_finished() {
            ready.abort();
            return (status, None);
        }
        match ready.await {
            Ok(Ok((session, control))) => {
                // The client left (decision 0028): what still runs ends `closed`.
                control.0.close_all();
                control.0.settle(SETTLE).await;
                (status, Some(session))
            }
            // It never started: said on screen, and again here once the
            // terminal is the shell's.
            Ok(Err(why)) => (Err((Exit::Kernel, why)), None),
            Err(e) => (Err((Exit::Kernel, e.to_string())), None),
        }
    });
    exit_with(outcome)
}

/// The input while the session is built: typing works, and the line under
/// it says what is being waited for, short enough for 40 columns.
fn show_starting(publisher: &crate::session::Publisher, waiting: usize) {
    let hint = match waiting {
        0 => "starting extensions… · messages wait".to_owned(),
        n => format!("starting extensions… · {n} waiting"),
    };
    publisher.ui_input_labelled(
        orrery_proto::InputMode::Prompt,
        crate::view::PROMPT_PLACEHOLDER,
        None,
        Some(&hint),
    );
}

/// The screen while the session is built (decision 0071): the banner as the
/// built session will declare it, and a status saying what is being waited
/// for. The session's own declaration replaces it whole.
fn declare_starting(
    publisher: &crate::session::Publisher,
    cli: &Cli,
    setup: &crate::session::Setup,
    trusted: bool,
) {
    let id = match &setup.provider {
        Some(orrery_harness::ProviderChoice::Named { id, .. }) => Some(id.as_str()),
        Some(orrery_harness::ProviderChoice::Fixture { .. }) => Some("fixture"),
        _ => None,
    };
    let model = id
        .filter(|_| !setup.kernel.model.is_empty())
        .map(|id| format!("{id} · {}", setup.kernel.model));
    publisher.declare(crate::view::View::new(
        crate::view::Banner {
            name: "Orrery".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            workspace: setup.workspace.display().to_string(),
            trusted,
            model,
            harness: config_source(cli)
                .resolve()
                .ok()
                .map(|r| r.profile.name.clone())
                .filter(|n| !n.is_empty())
                .or_else(|| Some("default".to_owned())),
            branch: crate::view::git_branch(&setup.workspace),
            session: None,
        },
        Vec::new(),
    ));
    show_starting(publisher, 0);
}

/// What a client reaches while the session is built (decision 0071): what a
/// person sends waits, and goes the moment the kernel exists, in order.
struct Deferred {
    publisher: Arc<crate::session::Publisher>,
    state: std::sync::Mutex<Waiting>,
}

enum Waiting {
    Starting(Vec<Early>),
    Ready(Arc<dyn Control>),
    /// It will not start; the reason is on screen.
    Failed,
}

/// Sent before the kernel existed.
enum Early {
    Submit(String),
    Command(String, Option<serde_json::Value>),
}

impl Deferred {
    fn new(publisher: Arc<crate::session::Publisher>) -> Self {
        Self {
            publisher,
            state: std::sync::Mutex::new(Waiting::Starting(Vec::new())),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Waiting> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn kernel(&self) -> Option<Arc<dyn Control>> {
        match &*self.lock() {
            Waiting::Ready(kernel) => Some(Arc::clone(kernel)),
            _ => None,
        }
    }

    /// The kernel exists: what waited is sent, under the lock, so nothing
    /// sent meanwhile overtakes it.
    fn ready(&self, kernel: Arc<dyn Control>) {
        let mut state = self.lock();
        if let Waiting::Starting(early) =
            std::mem::replace(&mut *state, Waiting::Ready(Arc::clone(&kernel)))
        {
            for sent in early {
                match sent {
                    Early::Submit(text) => kernel.submit(text),
                    Early::Command(name, args) => kernel.command(&name, args),
                }
            }
        }
    }

    /// It will not start: said on screen, where the person is looking.
    /// Returns what to say again once they have left.
    fn failed(&self, why: String) -> String {
        *self.lock() = Waiting::Failed;
        let shown = format!("orrery could not start: {why}. ctrl+d to quit");
        self.publisher.ui_input_labelled(
            orrery_proto::InputMode::Disabled,
            "orrery could not start · ctrl+d to quit",
            None,
            Some(&why),
        );
        self.publisher.error("session.start", &shown, false);
        why
    }

    /// Kept for the kernel, and the status line says how many wait.
    fn hold(&self, sent: Early) {
        let waiting = match &mut *self.lock() {
            Waiting::Starting(early) => {
                early.push(sent);
                early.len()
            }
            Waiting::Ready(kernel) => {
                let kernel = Arc::clone(kernel);
                match sent {
                    Early::Submit(text) => kernel.submit(text),
                    Early::Command(name, args) => kernel.command(&name, args),
                }
                return;
            }
            Waiting::Failed => return,
        };
        show_starting(&self.publisher, waiting);
    }
}

const STILL_STARTING: &str = "the session is not running yet";

impl Control for Deferred {
    fn submit(&self, text: String) {
        self.hold(Early::Submit(text));
    }

    fn cancel(&self) {
        match self.kernel() {
            Some(kernel) => kernel.cancel(),
            // Cancelling while starting takes back what waited.
            None => {
                if let Waiting::Starting(early) = &mut *self.lock() {
                    early.clear();
                }
                show_starting(&self.publisher, 0);
            }
        }
    }

    fn consent(&self, prompt: &str, answer: orrery_proto::ConsentAnswerKind) {
        if let Some(kernel) = self.kernel() {
            kernel.consent(prompt, answer);
        }
    }

    fn intent(&self, surface: &str, value: serde_json::Value) {
        if let Some(kernel) = self.kernel() {
            kernel.intent(surface, value);
        }
    }

    fn command(&self, name: &str, args: Option<serde_json::Value>) {
        self.hold(Early::Command(name.to_owned(), args));
    }

    fn ui_intent(&self, node: &str, action: &str, value: serde_json::Value) {
        if let Some(kernel) = self.kernel() {
            kernel.ui_intent(node, action, value);
        }
    }

    fn watch(&self, ext: &str, key: &str) -> Result<orrery_client_host::Watched, String> {
        self.kernel()
            .ok_or_else(|| STILL_STARTING.to_owned())?
            .watch(ext, key)
    }

    fn unwatch(&self, watch: u64) {
        if let Some(kernel) = self.kernel() {
            kernel.unwatch(watch);
        }
    }

    fn extensions_status(&self) -> Result<serde_json::Value, String> {
        self.kernel()
            .ok_or_else(|| STILL_STARTING.to_owned())?
            .extensions_status()
    }
}

/// How a command ends on what [`spawned`] returned.
pub(crate) fn exit_with(outcome: Result<std::process::ExitStatus, (Exit, String)>) -> ! {
    match outcome {
        Ok(status) if status.success() => Exit::Ok.exit(),
        Ok(_) => Exit::TaskFailed.exit(),
        Err((code, e)) => fail(code, e),
    }
}

/// Start a package's client as a process and serve it `frames` and `control`
/// until it exits (plan 36 task 2, plan 39 P6): bare `orrery`, `attach`,
/// `replay`, `kept`, the trust prompt and `run` all reach a declared client
/// through here.
///
/// With the `tty` grant it inherits the terminal and the channel is a per-spawn
/// [`Channel`] named in `ORRERY_ENDPOINT` (proved by `ORRERY_TOKEN`); without
/// it stdio is the channel. Either way the messages are `orrery-client/1`,
/// refused by grant. `ORRERY_INTERACTIVE=0` tells a drawing client it is
/// watching, not conversing (`RenderCtx::interactive` for a linked one).
pub(crate) async fn spawned(
    id: &str,
    declared: &orrery_client_host::DeclaredClient,
    opts: orrery_client_host::wire::ServeOpts,
    session_id: &str,
    interactive: bool,
    frames: Box<dyn Frames>,
    control: Arc<dyn Control>,
) -> Result<std::process::ExitStatus, (Exit, String)> {
    spawned_then(
        id,
        declared,
        opts,
        session_id,
        interactive,
        frames,
        control,
        || {},
    )
    .await
}

/// [`spawned`], calling `started` once the client's process is up (or could
/// not be started): bare `orrery` begins building its session there, so an
/// antivirus scans the client before the extensions (decision 0071).
#[allow(clippy::too_many_arguments)]
async fn spawned_then(
    id: &str,
    declared: &orrery_client_host::DeclaredClient,
    opts: orrery_client_host::wire::ServeOpts,
    session_id: &str,
    interactive: bool,
    frames: Box<dyn Frames>,
    control: Arc<dyn Control>,
    started: impl FnOnce(),
) -> Result<std::process::ExitStatus, (Exit, String)> {
    let file = &declared.manifest_file;
    let manifest = std::fs::read_to_string(file)
        .map_err(|e| format!("cannot read {}: {e}", file.display()))
        .and_then(|src| {
            orrery_ext_api::ExtensionManifest::from_toml_str(&src, file.display().to_string())
                .map_err(|e| e.to_string())
        })
        .map_err(|e| {
            (
                Exit::Usage,
                format!("client \"{id}\" of extension `{}`: {e}", declared.ext),
            )
        })?;
    let root = file
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    // The grants held are the manifest's less what a managed layer refuses
    // (the catalog filtered them).
    let tty = declared.grants.iter().any(|g| g == "tty");
    let token = orrery_proto::CallId::new().to_string();

    let channel = if tty {
        Some(Channel::open().map_err(|e| {
            (
                Exit::Kernel,
                format!("could not open the client channel: {e}"),
            )
        })?)
    } else {
        None
    };
    let endpoint = channel
        .as_ref()
        .map_or_else(|| "stdio".to_owned(), |c| c.endpoint.clone());
    let env = [
        ("ORRERY_ENDPOINT", endpoint),
        ("ORRERY_SESSION", session_id.to_owned()),
        ("ORRERY_TOKEN", token.clone()),
        (
            "ORRERY_INTERACTIVE",
            if interactive { "1" } else { "0" }.to_owned(),
        ),
    ];
    // No session yet (bare `orrery` starts its client before the session is
    // built, decision 0071): none is named rather than an empty one.
    let env: Vec<_> = env
        .into_iter()
        .filter(|(k, v)| *k != "ORRERY_SESSION" || !v.is_empty())
        .collect();
    // A `tty` client inherits this terminal: a log line on stderr would
    // land in its screen.
    if tty {
        crate::logging::divert();
    }
    let process =
        orrery_harness::client::start_client(&manifest, &root, &declared.entry, tty, &env);
    started();
    let mut process = process.map_err(|e| (Exit::Usage, e))?;

    let opts = if tty { opts.with_token(token) } else { opts };
    let framing = orrery_jsonrpc::Framing::ContentLength;
    let served = if let Some(channel) = channel {
        let accepted = tokio::select! {
            a = channel.accept() => a.map_err(|e| (Exit::Kernel, format!("the client channel failed: {e}"))),
            exited = process.wait() => {
                // A client that refused its use (exit 2, e.g. no terminal) is
                // a usage error here too, as the linked renderer's refusal was.
                let code = if exited.as_ref().is_ok_and(|s| s.code() == Some(2)) {
                    Exit::Usage
                } else {
                    Exit::Kernel
                };
                return Err((code, format!(
                    "client \"{id}\" exited before it attached ({}). Its channel is $ORRERY_ENDPOINT",
                    exited.map_or_else(|e| e.to_string(), |s| s.to_string())
                )));
            }
            () = tokio::time::sleep(ATTACH_WAIT) => Err((Exit::Kernel, format!(
                "client \"{id}\" did not attach within {}s. It reads $ORRERY_ENDPOINT and sends `client/attach` with $ORRERY_TOKEN",
                ATTACH_WAIT.as_secs()
            ))),
        };
        let (r, w) = tokio::io::split(accepted?);
        orrery_client_host::wire::serve(r, w, framing, frames, control, opts)
    } else {
        let Some((out, input)) = process.take_stdio() else {
            return Err((Exit::Kernel, "the client's stdio was not piped".to_owned()));
        };
        orrery_client_host::wire::serve(out, input, framing, frames, control, opts)
    };

    let status = tokio::select! {
        s = process.wait() => s.map_err(|e| (Exit::Kernel, e.to_string())),
        () = quit_signal(false) => {
            process.kill();
            Ok(std::process::ExitStatus::default())
        }
    };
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use interprocess::local_socket::tokio::Stream;
    use interprocess::local_socket::traits::tokio::Stream as _;
    use orrery_ext_api::ClientGrant;
    use orrery_ext_api::client::AttachParams;
    use orrery_jsonrpc::Framing;

    /// No frames: the attach is what is under test.
    struct NoFrames;

    #[async_trait::async_trait]
    impl Frames for NoFrames {
        async fn next_frame(&mut self) -> Option<orrery_agui::Frame> {
            None
        }
    }

    struct NoControl;
    impl Control for NoControl {}

    /// What a client does with `$ORRERY_ENDPOINT`.
    async fn dial(endpoint: &str) -> std::io::Result<Stream> {
        let name = endpoint.strip_prefix("pipe:").expect("a pipe endpoint");
        #[cfg(windows)]
        let name = {
            use interprocess::local_socket::{GenericNamespaced, ToNsName};
            name.to_ns_name::<GenericNamespaced>()?
        };
        #[cfg(unix)]
        let name = {
            use interprocess::local_socket::{GenericFilePath, ToFsName};
            name.to_fs_name::<GenericFilePath>()?
        };
        Stream::connect(name).await
    }

    /// Opens a channel, serves the one connection with `token` required, and
    /// attaches a client presenting `presented`.
    async fn attach_with(presented: &str) -> (String, Result<(), String>) {
        let channel = Channel::open().unwrap();
        let endpoint = channel.endpoint.clone();
        let accepted = tokio::spawn(channel.accept());
        let client = dial(&endpoint).await.expect("the first client connects");
        let host = accepted.await.unwrap().expect("accepted");
        let (hr, hw) = tokio::io::split(host);
        let _served = orrery_client_host::wire::serve(
            hr,
            hw,
            Framing::ContentLength,
            Box::new(NoFrames),
            Arc::new(NoControl),
            orrery_client_host::wire::ServeOpts::new("acme", vec![ClientGrant::Draw])
                .with_token("t0"),
        );
        let (cr, cw) = tokio::io::split(client);
        let mut attach = AttachParams::new();
        attach.token = Some(presented.to_owned());
        let attached = orrery_client_host::wire::connect(cr, cw, Framing::ContentLength, attach)
            .await
            .map(drop)
            .map_err(|e| e.to_string());
        (endpoint, attached)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_tty_channel_is_a_pipe_for_one_client_with_the_token() {
        let (endpoint, attached) = attach_with("t0").await;
        assert!(
            endpoint.starts_with("pipe:orrery-client-") || endpoint.starts_with("pipe:/"),
            "{endpoint}"
        );
        assert!(!endpoint.contains("tcp"), "{endpoint}");
        attached.expect("the token admits the client");
        // Nothing listens after the one connection. Dialled on a detached
        // thread with its own runtime: on Windows a connect to a pipe with no
        // free instance can wait in a blocking task no timeout cancels, and
        // the test's runtime would then never shut down.
        let (tx, rx) = std::sync::mpsc::channel();
        let target = endpoint.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let _ = tx.send(rt.block_on(dial(&target)).is_ok());
        });
        let let_in = rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap_or(false);
        assert!(!let_in, "a second connection to {endpoint} was let in");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_tty_channel_refuses_the_wrong_token() {
        let (_, attached) = attach_with("not-it").await;
        let why = attached.expect_err("a wrong token is refused");
        assert!(why.contains("ORRERY_TOKEN"), "{why}");
    }

    /// What a kernel was sent, in order.
    #[derive(Default)]
    struct Recorded(std::sync::Mutex<Vec<String>>);

    impl Control for Recorded {
        fn submit(&self, text: String) {
            self.0.lock().unwrap().push(format!("submit {text}"));
        }
        fn command(&self, name: &str, _args: Option<serde_json::Value>) {
            self.0.lock().unwrap().push(format!("command {name}"));
        }
    }

    fn deferred() -> Deferred {
        Deferred::new(Arc::new(crate::session::Publisher::new(
            orrery_transport::Hub::new("default"),
        )))
    }

    /// Decision 0071: what a person sends while the session is built waits,
    /// and reaches the kernel in order the moment it exists, ahead of
    /// anything sent after.
    #[test]
    fn what_is_sent_while_starting_goes_once_ready_in_order() {
        let d = deferred();
        d.submit("one".to_owned());
        d.command("model", None);
        d.submit("two".to_owned());
        assert!(d.watch("x", "y").is_err(), "nothing to watch yet");
        let kernel = Arc::new(Recorded::default());
        d.ready(Arc::clone(&kernel) as Arc<dyn Control>);
        d.submit("three".to_owned());
        assert_eq!(
            *kernel.0.lock().unwrap(),
            ["submit one", "command model", "submit two", "submit three"]
        );
    }

    /// Esc / ^C while starting takes back what waited.
    #[test]
    fn cancelling_while_starting_takes_back_what_waited() {
        let d = deferred();
        d.submit("never".to_owned());
        d.cancel();
        let kernel = Arc::new(Recorded::default());
        d.ready(Arc::clone(&kernel) as Arc<dyn Control>);
        assert!(kernel.0.lock().unwrap().is_empty());
    }

    /// A session that will not start keeps nothing and hands back its reason
    /// for the exit.
    #[test]
    fn a_session_that_will_not_start_keeps_nothing() {
        let d = deferred();
        d.submit("lost".to_owned());
        assert_eq!(
            d.failed("the store will not open".to_owned()),
            "the store will not open"
        );
        d.submit("ignored".to_owned());
        assert!(matches!(*d.lock(), Waiting::Failed));
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_unix_channel_lives_in_a_private_folder_gone_after_accept() {
        use std::os::unix::fs::PermissionsExt;
        let channel = Channel::open().unwrap();
        let dir = channel.dir.clone().unwrap();
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        let endpoint = channel.endpoint.clone();
        let accepted = tokio::spawn(channel.accept());
        let _client = dial(&endpoint).await.unwrap();
        let _host = accepted.await.unwrap().unwrap();
        assert!(!dir.exists(), "{} is left behind", dir.display());
    }
}
