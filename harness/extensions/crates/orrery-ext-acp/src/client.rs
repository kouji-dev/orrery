//! The ACP client side: one agent process, its session, and one turn of it.
//!
//! The protocol is the `agent-client-protocol` crate's (the SDK Zed uses):
//! its typed v1 messages and its connection. This file starts the process,
//! answers what the agent asks of Orrery, and keeps the session between turns.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    AuthMethod, AuthenticateRequest, CancelNotification, ClientCapabilities,
    ContentBlock as AcpBlock, CreateTerminalRequest, CreateTerminalResponse,
    FileSystemCapabilities, Implementation, InitializeRequest, InitializeResponse,
    KillTerminalRequest, KillTerminalResponse, NewSessionRequest, PermissionOption,
    PermissionOptionKind, PromptRequest, ReadTextFileRequest, ReadTextFileResponse,
    ReleaseTerminalRequest, ReleaseTerminalResponse, RequestPermissionOutcome,
    RequestPermissionRequest, RequestPermissionResponse, SelectedPermissionOutcome,
    SessionConfigOptionValue, SessionId, SessionNotification, SessionUpdate,
    SetSessionConfigOptionRequest, TerminalExitStatus, TerminalOutputRequest,
    TerminalOutputResponse, TextContent, WaitForTerminalExitRequest, WaitForTerminalExitResponse,
    WriteTextFileRequest, WriteTextFileResponse,
};
use agent_client_protocol::{Agent, ByteStreams, Client};
use orrery_ext_api::{
    BrokerFacade, CheckAction, CheckVerdict, ReadRequest, SpawnOutput, SpawnRequest, WriteRequest,
};
use orrery_proto::{ContentBlock, Message, MessageRole};
use orrery_provider::{ModelEvent, ModelRequest, ProviderError};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};
use tokio_util::sync::CancellationToken;

use crate::map::{Turn, stop_of};
use crate::options::Offers;
use crate::{AgentSpec, Events};

/// How long an agent may take to start and answer `initialize`: `npx` may
/// download it first.
const START: Duration = Duration::from_secs(300);
/// How long a cancelled turn waits for the agent to say it stopped.
const STOPPING: Duration = Duration::from_secs(5);
/// Processes kept per agent for sessions that may come back.
const KEPT: usize = 8;
/// The largest file `fs/read_text_file` hands an agent.
const READ_LIMIT: u64 = 10 * 1024 * 1024;

type Updates = Arc<Mutex<Option<mpsc::UnboundedSender<SessionUpdate>>>>;
type AcpError = agent_client_protocol::Error;

/// One running agent and its ACP session.
pub struct Conn {
    cx: ConnectionTo<Agent>,
    updates: Updates,
    offers: Arc<Mutex<Offers>>,
    stderr: Arc<Mutex<VecDeque<String>>>,
    session: SessionId,
    title: String,
    /// The session's cost so far, in micro-USD (each turn charges what it adds).
    cost: u64,
    // Dropped with the connection: the SDK's loop ends, then the process.
    _stop: oneshot::Sender<()>,
    _child: tokio::process::Child,
}

impl Conn {
    /// Start the agent in `cwd` and open its session.
    ///
    /// # Errors
    ///
    /// It is not installed, will not start, speaks another ACP version, or
    /// wants the person to sign in first: each says what to do.
    pub async fn start(
        spec: &AgentSpec,
        cwd: &Path,
        broker: Option<Arc<dyn BrokerFacade>>,
    ) -> Result<Self, ProviderError> {
        let reinstall = format!("orrery install acp:{}", spec.id);
        let program = crate::find(&spec.command).ok_or_else(|| {
            ProviderError::Auth(format!(
                "{} needs `{}`, which is not on PATH: install it, or run `{reinstall}` again",
                spec.title, spec.command
            ))
        })?;
        let mut child = command(&program, &spec.args, cwd)
            .envs(&spec.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| {
                ProviderError::Connection(format!(
                    "could not start {} (`{}`): {e}; run `{reinstall}` again",
                    spec.title,
                    crate::program_line(spec)
                ))
            })?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        let said = Arc::new(Mutex::new(VecDeque::new()));
        {
            let said = Arc::clone(&said);
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let mut said = said.lock().expect("stderr");
                    if said.len() == 20 {
                        said.pop_front();
                    }
                    said.push_back(line);
                }
            });
        }
        let updates: Updates = Arc::default();
        let offers: Arc<Mutex<Offers>> = Arc::default();
        let handler = Arc::new(Handler {
            title: spec.title.clone(),
            broker,
            cwd: cwd.to_path_buf(),
            terminals: Mutex::default(),
        });
        let (cx, stop) = connect(
            ByteStreams::new(stdin.compat_write(), stdout.compat()),
            Arc::clone(&updates),
            Arc::clone(&offers),
            handler,
        )
        .await
        .ok_or_else(|| {
            ProviderError::Connection(format!("{} closed its pipe at once", spec.title))
        })?;
        let mut conn = Self {
            cx,
            updates,
            offers,
            stderr: said,
            session: SessionId::new(""),
            title: spec.title.clone(),
            cost: 0,
            _stop: stop,
            _child: child,
        };

        let init = tokio::time::timeout(
            START,
            conn.cx
                .send_request(
                    InitializeRequest::new(ProtocolVersion::V1)
                        .client_capabilities(
                            ClientCapabilities::new()
                                .fs(FileSystemCapabilities::new()
                                    .read_text_file(true)
                                    .write_text_file(true))
                                .terminal(true),
                        )
                        .client_info(
                            Implementation::new("orrery", env!("CARGO_PKG_VERSION"))
                                .title("Orrery"),
                        ),
                )
                .block_task(),
        )
        .await
        .map_err(|_| {
            ProviderError::Connection(format!(
                "{} did not answer `initialize` in {} s: {}",
                spec.title,
                START.as_secs(),
                conn.said()
            ))
        })?
        .map_err(|e| conn.failed("initialize", &e))?;
        if init.protocol_version != ProtocolVersion::V1 {
            return Err(ProviderError::BadRequest(format!(
                "{} speaks ACP v{}; Orrery speaks v1: install a version of it that speaks v1",
                spec.title, init.protocol_version
            )));
        }
        let made = match conn
            .cx
            .send_request(NewSessionRequest::new(cwd))
            .block_task()
            .await
        {
            Ok(made) => made,
            Err(e) if i32::from(e.code) == AUTH_REQUIRED => {
                sign_in(spec, &conn, &init).await?;
                conn.cx
                    .send_request(NewSessionRequest::new(cwd))
                    .block_task()
                    .await
                    .map_err(|e| conn.failed("session/new", &e))?
            }
            Err(e) => return Err(conn.failed("session/new", &e)),
        };
        conn.session = made.session_id;
        conn.offers.lock().expect("offers").options = made.config_options.unwrap_or_default();
        conn.remember_models(&spec.id);
        Ok(conn)
    }

    /// Keep what it offers for the model picker.
    fn remember_models(&self, agent: &str) {
        let (models, _) = self.offers.lock().expect("offers").models();
        MODELS
            .lock()
            .expect("models")
            .insert(agent.to_owned(), models);
    }

    /// Ask it for `model`, unless it is already on it.
    async fn use_model(&self, model: &str) -> Result<(), ProviderError> {
        let (setting, current, known) = {
            let offers = self.offers.lock().expect("offers");
            let (models, current) = offers.models();
            (offers.model_setting(), current, models)
        };
        if current.as_deref() == Some(model) {
            return Ok(());
        }
        let Some(setting) = setting else {
            return Err(ProviderError::BadRequest(format!(
                "{} chooses its own model: use `default`",
                self.title
            )));
        };
        if !known.iter().any(|m| m.id == model) {
            let ids: Vec<&str> = known.iter().map(|m| m.id.as_str()).collect();
            return Err(ProviderError::BadRequest(format!(
                "{} has no model `{model}`: pick one with /model ({})",
                self.title,
                ids.join(", ")
            )));
        }
        let answer = self
            .cx
            .send_request(SetSessionConfigOptionRequest::new(
                self.session.clone(),
                setting,
                SessionConfigOptionValue::value_id(model.to_owned()),
            ))
            .block_task()
            .await
            .map_err(|e| self.failed("its model choice", &e))?;
        self.offers.lock().expect("offers").options = answer.config_options;
        Ok(())
    }

    /// The last lines it wrote to stderr, for an error message.
    fn said(&self) -> String {
        let said = self.stderr.lock().expect("stderr");
        if said.is_empty() {
            "it said nothing on stderr".to_owned()
        } else {
            format!(
                "it said: {}",
                said.iter().cloned().collect::<Vec<_>>().join(" | ")
            )
        }
    }

    fn failed(&self, method: &str, error: &AcpError) -> ProviderError {
        ProviderError::Connection(format!(
            "{} refused `{method}`: {} ({})",
            self.title,
            error.message,
            self.said()
        ))
    }

    /// The agent answered the prompt with an error. It may already have acted
    /// (written a file, run a command), so the turn is not tried again: a
    /// retry would act again, and be charged again. Not a `Refusal`: that
    /// reads "the model declined" in an editor, and drops the message.
    fn prompt_failed(&self, error: &AcpError) -> ProviderError {
        ProviderError::BadRequest(format!(
            "{} stopped the turn: {} ({})",
            self.title,
            error.message,
            self.said()
        ))
    }
}

/// Run the SDK's connection over `transport` on a task of its own, and hand
/// back its handle; it ends when the stop sender drops or the agent exits.
async fn connect(
    transport: impl agent_client_protocol::ConnectTo<Client> + 'static,
    updates: Updates,
    offers: Arc<Mutex<Offers>>,
    handler: Arc<Handler>,
) -> Option<(ConnectionTo<Agent>, oneshot::Sender<()>)> {
    let (handle_tx, handle_rx) = oneshot::channel();
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let (h1, h2, h3, h4, h5, h6, h7, h8) = (
        Arc::clone(&handler),
        Arc::clone(&handler),
        Arc::clone(&handler),
        Arc::clone(&handler),
        Arc::clone(&handler),
        Arc::clone(&handler),
        Arc::clone(&handler),
        handler,
    );
    let connection = Client
        .v1()
        .name("orrery")
        .on_receive_notification(
            async move |note: SessionNotification, _cx| {
                // Kept whether a turn is on or not: commands often come
                // right after `session/new`.
                offers.lock().expect("offers").update(&note.update);
                if let Some(tx) = updates.lock().expect("updates").as_ref() {
                    let _ = tx.send(note.update);
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |req: RequestPermissionRequest, responder, cx: ConnectionTo<Agent>| {
                let h = Arc::clone(&h1);
                cx.spawn(async move { responder.respond(h.permission(req).await) })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: ReadTextFileRequest, responder, cx: ConnectionTo<Agent>| {
                let h = Arc::clone(&h2);
                cx.spawn(async move { responder.respond_with_result(h.read_file(req).await) })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: WriteTextFileRequest, responder, cx: ConnectionTo<Agent>| {
                let h = Arc::clone(&h3);
                cx.spawn(async move { responder.respond_with_result(h.write_file(req).await) })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: CreateTerminalRequest, responder, _cx: ConnectionTo<Agent>| {
                responder.respond_with_result(h4.create_terminal(req))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: TerminalOutputRequest, responder, _cx: ConnectionTo<Agent>| {
                responder.respond_with_result(h5.terminal_output(&req.terminal_id.to_string()))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: WaitForTerminalExitRequest, responder, cx: ConnectionTo<Agent>| {
                let h = Arc::clone(&h6);
                cx.spawn(async move {
                    responder
                        .respond_with_result(h.wait_terminal(&req.terminal_id.to_string()).await)
                })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: KillTerminalRequest, responder, _cx: ConnectionTo<Agent>| {
                h7.end_terminal(&req.terminal_id.to_string(), false);
                responder.respond(KillTerminalResponse::new())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: ReleaseTerminalRequest, responder, _cx: ConnectionTo<Agent>| {
                h8.end_terminal(&req.terminal_id.to_string(), true);
                responder.respond(ReleaseTerminalResponse::new())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(transport, async move |cx: ConnectionTo<Agent>| {
            let _ = handle_tx.send(cx);
            let _ = stop_rx.await;
            Ok(())
        });
    tokio::spawn(async move {
        if let Err(e) = connection.await {
            tracing::debug!(target: "orrery.acp", error = %e, "the agent's connection ended");
        }
    });
    let cx = handle_rx.await.ok()?;
    Some((cx, stop_tx))
}

/// ACP's "sign in first".
const AUTH_REQUIRED: i32 = -32000;

/// An `auth_required` refusal, as the sign-in it asks for (decision 0126,
/// plan 51 B6), asked of the person when someone is there to answer:
///
/// - a sign-in the agent does itself (`authenticate`): done, and `Ok` lets the
///   session open after all;
/// - a terminal sign-in: its command opens in a new terminal window, and the
///   refusal says to send again once it is done.
///
/// # Errors
///
/// Not signed in yet: what to run, or that the window opened.
async fn sign_in(
    spec: &AgentSpec,
    conn: &Conn,
    init: &InitializeResponse,
) -> Result<(), ProviderError> {
    let terminal = init.auth_methods.iter().find_map(|m| match m {
        AuthMethod::Terminal(t) => Some(t),
        _ => None,
    });
    let agent = init.auth_methods.iter().find_map(|m| match m {
        AuthMethod::Agent(a) => Some(a),
        _ => None,
    });
    let line = terminal.map(|t| sign_in_line(spec, &t.args));
    let how = line
        .clone()
        .or_else(|| agent.map(|a| a.description.clone().unwrap_or_else(|| a.name.clone())))
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| format!("sign in with {} the way its docs say", spec.title));
    let refused = || {
        ProviderError::Auth(format!(
            "{} needs you to sign in first: in a terminal, run `{how}`, then send again",
            spec.title
        ))
    };
    let Some(host) = orrery_ext_sdk::host() else {
        return Err(refused());
    };
    let choose = |yes: &str| orrery_ext_api::wire::AskKind::Choose {
        choices: vec![yes.to_owned(), "Not now".to_owned()],
        many: false,
    };
    if let Some(method) = agent {
        let asked = host
            .ask(
                &format!("{} needs you to sign in: {}?", spec.title, method.name),
                choose("Sign in"),
            )
            .await;
        if !matches!(asked, Ok(serde_json::Value::String(ref c)) if c == "Sign in") {
            return Err(refused());
        }
        conn.cx
            .send_request(AuthenticateRequest::new(method.id.clone()))
            .block_task()
            .await
            .map_err(|e| conn.failed("authenticate", &e))?;
        return Ok(());
    }
    let (Some(method), Some(line)) = (terminal, line) else {
        return Err(refused());
    };
    let asked = host
        .ask(
            &format!(
                "{} needs you to sign in. Open `{line}` in a new terminal window?",
                spec.title
            ),
            choose("Open it"),
        )
        .await;
    if !matches!(asked, Ok(serde_json::Value::String(ref c)) if c == "Open it") {
        return Err(refused());
    }
    open_window(&line, spec, &method.env).map_err(|e| {
        ProviderError::Auth(format!(
            "could not open a terminal for {}'s sign-in ({e}): in a terminal, run `{line}`, then send again",
            spec.title
        ))
    })?;
    Err(ProviderError::Auth(format!(
        "{}'s sign-in opened in a new terminal window: finish it there, then send again",
        spec.title
    )))
}

/// The agent's own command with a sign-in method's arguments, as one line
/// for this platform's shell.
fn sign_in_line(spec: &AgentSpec, args: &[String]) -> String {
    use orrery_platform::{Os, Shell};
    let program = crate::find(&spec.command)
        .map_or_else(|| spec.command.clone(), |p| p.display().to_string());
    std::iter::once(program.as_str())
        .chain(spec.args.iter().map(String::as_str))
        .chain(args.iter().map(String::as_str))
        .map(Os::quote_arg)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Run `line` in a terminal window of its own, which outlives this process.
fn open_window(line: &str, spec: &AgentSpec, env: &HashMap<String, String>) -> std::io::Result<()> {
    use orrery_platform::{Os, Processes, Shell};
    let (program, args) = Os::in_new_window(line);
    let mut cmd = orrery_ext_api::proc::command(program);
    Os::line_args(&mut cmd, &args);
    Os::detach(&mut cmd, true);
    cmd.envs(&spec.env).envs(env);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn().map(drop)
}

/// A command the agent runs through Orrery (`terminal/create`): one brokered
/// spawn, its output whole when it ends.
struct Term {
    ended: watch::Receiver<Option<Result<SpawnOutput, String>>>,
    task: tokio::task::AbortHandle,
}

/// What answers the agent's own requests.
struct Handler {
    title: String,
    broker: Option<Arc<dyn BrokerFacade>>,
    cwd: PathBuf,
    terminals: Mutex<HashMap<String, Term>>,
}

impl Handler {
    /// The person's rules answer first (plan 51 B4): an action they allow
    /// is allowed once, one they refuse is refused once. Otherwise the
    /// person decides, through the host's own prompt. "Always" answers stay
    /// with the agent (decision 0126 §5).
    async fn permission(&self, req: RequestPermissionRequest) -> RequestPermissionResponse {
        let cancelled = RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled);
        let options: Vec<PermissionOption> = req.options;
        if options.is_empty() {
            return cancelled;
        }
        let pick = |kind: PermissionOptionKind| {
            options.iter().find(|o| o.kind == kind).map(|o| {
                RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
                    SelectedPermissionOutcome::new(o.option_id.clone()),
                ))
            })
        };
        let leaves = leaves(&req.tool_call, &self.cwd);
        if let (Some(action), Some(broker)) = (action_of(&req.tool_call), self.broker.as_ref()) {
            match broker.check(action).await {
                // A rule is about a command in the session's folder.
                Ok(CheckVerdict::Allow) if leaves.is_empty() => {
                    if let Some(answer) = pick(PermissionOptionKind::AllowOnce) {
                        return answer;
                    }
                }
                Ok(CheckVerdict::Deny { .. }) => {
                    return pick(PermissionOptionKind::RejectOnce).unwrap_or(cancelled);
                }
                // `ask`, or a broker that cannot say: the person decides.
                _ => {}
            }
        }
        let Some(host) = orrery_ext_sdk::host() else {
            return cancelled;
        };
        let what = req
            .tool_call
            .fields
            .title
            .unwrap_or_else(|| "go on with a step of its own".to_owned());
        // First, before the agent's own words.
        let place = if leaves.is_empty() {
            String::new()
        } else {
            format!(
                ", with {}, which may be outside this session's folder,",
                leaves.join(", ")
            )
        };
        let question = format!("{} asks{place} to {}", self.title, one_line(&what));
        let kind = orrery_ext_api::wire::AskKind::Choose {
            choices: options.iter().map(|o| o.name.clone()).collect(),
            many: false,
        };
        match host.ask(&question, kind).await {
            Ok(serde_json::Value::String(chosen)) => options
                .iter()
                .find(|o| o.name == chosen)
                .map_or(cancelled, |o| {
                    RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
                        SelectedPermissionOutcome::new(o.option_id.clone()),
                    ))
                }),
            _ => cancelled,
        }
    }

    fn broker(&self) -> Result<&Arc<dyn BrokerFacade>, AcpError> {
        self.broker.as_ref().ok_or_else(|| {
            AcpError::internal_error().data("Orrery's broker is not reachable from here")
        })
    }

    fn path(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.cwd.join(path)
        }
    }

    /// Through the broker, under this extension's grants (decision 0126 §6).
    async fn read_file(&self, req: ReadTextFileRequest) -> Result<ReadTextFileResponse, AcpError> {
        let path = self.path(&req.path);
        let chunk = self
            .broker()?
            .read(ReadRequest::new(&path, READ_LIMIT))
            .await
            .map_err(|e| refused(format!("Orrery refused to read {}: {e}", path.display())))?;
        let text = String::from_utf8_lossy(&chunk.bytes);
        let first = req.line.unwrap_or(1).max(1);
        let lines = text
            .lines()
            .skip(usize::try_from(first - 1).unwrap_or(usize::MAX));
        let content = match req.limit {
            Some(n) => lines
                .take(usize::try_from(n).unwrap_or(usize::MAX))
                .collect::<Vec<_>>()
                .join("\n"),
            None if first == 1 => text.into_owned(),
            None => lines.collect::<Vec<_>>().join("\n"),
        };
        Ok(ReadTextFileResponse::new(content))
    }

    async fn write_file(
        &self,
        req: WriteTextFileRequest,
    ) -> Result<WriteTextFileResponse, AcpError> {
        let path = self.path(&req.path);
        self.broker()?
            .write(WriteRequest::new(&path, req.content.into_bytes()))
            .await
            .map_err(|e| refused(format!("Orrery refused to write {}: {e}", path.display())))?;
        Ok(WriteTextFileResponse::new())
    }

    /// Start the command through the broker. It is the agent's command, not
    /// this extension's own, so it is checked and asked as the agent's are
    /// (decision 0132): never marked `own`. A command with no arguments that
    /// holds a space is a shell line, as agents often send one.
    fn create_terminal(
        &self,
        req: CreateTerminalRequest,
    ) -> Result<CreateTerminalResponse, AcpError> {
        let broker = Arc::clone(self.broker()?);
        let mut spawn = if req.args.is_empty() && req.command.contains(char::is_whitespace) {
            SpawnRequest::shell(req.command.clone())
        } else {
            SpawnRequest::new(req.command.clone(), req.args.clone())
        };
        spawn = spawn.in_dir(
            req.cwd
                .as_deref()
                .map_or_else(|| self.cwd.clone(), |c| self.path(c)),
        );
        spawn.output_bytes = req.output_byte_limit;
        let (tx, rx) = watch::channel(None);
        let task = tokio::spawn(async move {
            let ran = broker.spawn(spawn).await.map_err(|e| e.to_string());
            let _ = tx.send(Some(ran));
        });
        let id = format!("term-{}", orrery_proto::ReqId::new());
        self.terminals.lock().expect("terminals").insert(
            id.clone(),
            Term {
                ended: rx,
                task: task.abort_handle(),
            },
        );
        Ok(CreateTerminalResponse::new(id))
    }

    fn term(
        &self,
        id: &str,
    ) -> Result<watch::Receiver<Option<Result<SpawnOutput, String>>>, AcpError> {
        self.terminals
            .lock()
            .expect("terminals")
            .get(id)
            .map(|t| t.ended.clone())
            .ok_or_else(|| AcpError::invalid_params().data(format!("no terminal `{id}`")))
    }

    /// What it printed: nothing until it ends (a brokered spawn hands its
    /// output over whole), then all of it.
    fn terminal_output(&self, id: &str) -> Result<TerminalOutputResponse, AcpError> {
        let ended = self.term(id)?.borrow().clone();
        Ok(match ended {
            None => TerminalOutputResponse::new(String::new(), false),
            Some(ran) => {
                let (output, truncated, status) = output_of(ran);
                TerminalOutputResponse::new(output, truncated).exit_status(status)
            }
        })
    }

    async fn wait_terminal(&self, id: &str) -> Result<WaitForTerminalExitResponse, AcpError> {
        let mut ended = self.term(id)?;
        let ran = ended
            .wait_for(Option::is_some)
            .await
            .map_err(|_| AcpError::internal_error().data("the command was killed"))?
            .clone()
            .expect("waited for it");
        Ok(WaitForTerminalExitResponse::new(output_of(ran).2))
    }

    /// Stop waiting for it; `release` forgets it too.
    // shortcut: the brokered spawn runs on to its end or its wall clock (a
    // dropped broker call sends no cancel); send one when the RPC peer can.
    fn end_terminal(&self, id: &str, release: bool) {
        let mut terminals = self.terminals.lock().expect("terminals");
        if let Some(term) = terminals.get(id) {
            term.task.abort();
        }
        if release {
            terminals.remove(id);
        }
    }
}

/// What a command an agent asks for names, beside its line, that is not surely in `cwd`: the folder it runs in goes by
/// another name with each agent, so every text of the input is read as a path.
fn leaves(call: &agent_client_protocol::v1::schema::ToolCallUpdate, cwd: &Path) -> Vec<String> {
    use serde_json::Value;
    fn find(name: &str, value: &Value, cwd: &Path, found: &mut Vec<String>) {
        match value {
            Value::String(text) if !stays(text, cwd) => {
                found.push(format!("{} `{}`", one_line(name), one_line(text)));
            }
            Value::Array(all) => all.iter().for_each(|v| find(name, v, cwd, found)),
            Value::Object(all) => all.iter().for_each(|(name, v)| find(name, v, cwd, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    if call.fields.kind == Some(agent_client_protocol::v1::schema::ToolKind::Execute)
        && let Some(input) = call.fields.raw_input.as_ref().and_then(Value::as_object)
    {
        for (name, value) in input {
            if !(value.is_string() && matches!(name.as_str(), "command" | "cmd" | "description")) {
                find(name, value, cwd, &mut found);
            }
        }
    }
    found
}

/// An agent's own words, so that they cannot break the question they stand in.
fn one_line(text: &str) -> String {
    text.replace(|c: char| c.is_control() || c == '`', "?")
}

/// Whether `text`, read as a path, is below `cwd`, links followed. A word that is no path (`bash`) is.
fn stays(text: &str, cwd: &Path) -> bool {
    // A home, a variable or an address; and a network path is never looked up.
    if text.starts_with(['~', '\\'])
        || text.starts_with("//")
        || text.starts_with("/\\")
        || text.contains(['$', '%'])
        || text.contains("://")
    {
        return false;
    }
    match std::fs::canonicalize(cwd.join(text)) {
        Ok(real) => std::fs::canonicalize(cwd).is_ok_and(|cwd| real.starts_with(cwd)),
        Err(_) => {
            !text.contains(':')
                && Path::new(text).components().all(|c| {
                    matches!(
                        c,
                        std::path::Component::Normal(_) | std::path::Component::CurDir
                    )
                })
        }
    }
}

/// What an agent's step does, as an action the rules know: its command, the
/// file it edits or reads, the host it fetches. None when it does not say.
fn action_of(call: &agent_client_protocol::v1::schema::ToolCallUpdate) -> Option<CheckAction> {
    use agent_client_protocol::v1::schema::ToolKind;
    let input = call.fields.raw_input.as_ref();
    let field = |keys: &[&str]| {
        input.and_then(|i| keys.iter().find_map(|k| i[*k].as_str().map(str::to_owned)))
    };
    let path = || {
        call.fields
            .locations
            .as_ref()
            .and_then(|l| l.first())
            .map(|l| l.path.clone())
            .or_else(|| field(&["path", "file_path", "file"]).map(PathBuf::from))
    };
    match call.fields.kind.as_ref()? {
        ToolKind::Execute => field(&["command", "cmd"]).map(CheckAction::Spawn),
        ToolKind::Edit | ToolKind::Delete | ToolKind::Move => path().map(CheckAction::Write),
        ToolKind::Read => path().map(CheckAction::Read),
        ToolKind::Fetch => field(&["url"]).and_then(|u| {
            let rest = u.split_once("://").map_or(u.as_str(), |(_, r)| r);
            let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
            (!host.is_empty()).then(|| CheckAction::Net(host.to_owned()))
        }),
        _ => None,
    }
}

fn output_of(ran: Result<SpawnOutput, String>) -> (String, bool, TerminalExitStatus) {
    match ran {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&out.stderr));
            let code = out.status.and_then(|c| u32::try_from(c).ok());
            (
                text,
                out.truncated,
                TerminalExitStatus::new().exit_code(code),
            )
        }
        Err(why) => (
            format!("Orrery refused to run it: {why}"),
            false,
            TerminalExitStatus::new().exit_code(Some(1)),
        ),
    }
}

fn refused(message: String) -> AcpError {
    AcpError::internal_error().data(message)
}

/// The command that starts `program`: through `cmd.exe` for an npm shim.
fn command(program: &Path, args: &[String], cwd: &Path) -> tokio::process::Command {
    use orrery_platform::{Os, Shell};
    let mut cmd = if Os::needs_shell(program) {
        let (shell, flag) = Os::LINE;
        let mut cmd = orrery_ext_api::proc::tokio_command(shell);
        let line = std::iter::once(Os::quote_arg(&program.display().to_string()))
            .chain(args.iter().map(|a| Os::quote_arg(a)))
            .collect::<Vec<_>>()
            .join(" ");
        Os::line_args(cmd.as_std_mut(), &["/d".to_owned(), flag.to_owned(), line]);
        cmd
    } else {
        let mut cmd = orrery_ext_api::proc::tokio_command(program);
        cmd.args(args);
        cmd
    };
    cmd.current_dir(cwd);
    cmd
}

/// A process kept between turns: the conversation it has seen.
struct Parked {
    agent: String,
    prefix: u64,
    len: usize,
    conn: Conn,
}

static POOL: Mutex<Vec<Parked>> = Mutex::new(Vec::new());

/// Each agent's models, as its last session offered them.
static MODELS: std::sync::LazyLock<Mutex<HashMap<String, Vec<orrery_provider::ModelInfo>>>> =
    std::sync::LazyLock::new(Mutex::default);

/// The models `spec`'s agent offers: remembered, else asked of a session
/// opened for that and closed again (no prompt is sent: it costs nothing).
///
/// # Errors
///
/// The agent would not start, or wants a sign-in first.
pub async fn models(spec: &AgentSpec) -> Result<Vec<orrery_provider::ModelInfo>, ProviderError> {
    if let Some(known) = MODELS.lock().expect("models").get(&spec.id) {
        return Ok(known.clone());
    }
    let conn = Conn::start(spec, &std::env::temp_dir(), None).await?;
    let (models, _) = conn.offers.lock().expect("offers").models();
    Ok(models)
}

fn hash(messages: &[Message]) -> u64 {
    let mut hasher = DefaultHasher::new();
    serde_json::to_string(messages)
        .unwrap_or_default()
        .hash(&mut hasher);
    hasher.finish()
}

/// The process that has seen every message before the new input, if one is
/// kept: the rest of the session's history is already its own.
fn take(agent: &str, messages: &[Message]) -> Option<(Conn, usize)> {
    let mut pool = POOL.lock().expect("pool");
    let at = pool.iter().position(|p| {
        p.agent == agent && p.len < messages.len() && p.prefix == hash(&messages[..p.len])
    })?;
    let parked = pool.remove(at);
    Some((parked.conn, parked.len))
}

fn park(agent: &str, messages: &[Message], conn: Conn) {
    let mut pool = POOL.lock().expect("pool");
    // Up to `KEPT` per agent: the oldest of its own goes first.
    if pool.iter().filter(|p| p.agent == agent).count() >= KEPT
        && let Some(oldest) = pool.iter().position(|p| p.agent == agent)
    {
        pool.remove(oldest);
    }
    pool.push(Parked {
        agent: agent.to_owned(),
        prefix: hash(messages),
        len: messages.len(),
        conn,
    });
}

fn text_of(message: &Message) -> String {
    message
        .content
        .iter()
        .filter_map(|b| match b {
            ContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the person typed in a user message: its first text. The kernel's own
/// notes for the turn (today's date, a loaded skill) follow the person's
/// input, as more text or as more user messages; the agent has its own
/// context and is sent none of them (decision 0126 §3).
fn person_text(message: &Message) -> String {
    message
        .content
        .iter()
        .find_map(|b| match b {
            ContentBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Whether message `i` is the person's: a user message that does not follow
/// another user message.
fn is_person(messages: &[Message], i: usize) -> bool {
    messages[i].role == MessageRole::User && (i == 0 || messages[i - 1].role != MessageRole::User)
}

/// What to send: the person's messages since `from`, and for a fresh
/// process the conversation before them, so a resumed session keeps its
/// thread (the agent's own memory of it is gone with its process).
fn prompt_text(messages: &[Message], from: usize, fresh: bool) -> String {
    let new: Vec<String> = (from..messages.len())
        .filter(|&i| is_person(messages, i))
        .map(|i| person_text(&messages[i]))
        .filter(|t| !t.trim().is_empty())
        .collect();
    let new = new.join("\n\n");
    if !fresh || from == 0 {
        return new;
    }
    let earlier: Vec<String> = (0..from)
        .filter_map(|i| match messages[i].role {
            MessageRole::Assistant => Some(format!("You: {}", text_of(&messages[i]))),
            MessageRole::User if is_person(messages, i) => {
                Some(format!("Person: {}", person_text(&messages[i])))
            }
            _ => None,
        })
        .collect();
    format!(
        "This conversation started earlier; what was said so far:\n\n{}\n\nThe person now says:\n\n{new}",
        earlier.join("\n\n")
    )
}

/// Where the session works: the folder the broker runs things in, as the
/// claude-code route asks it (a provider is not told its workspace). With no
/// broker (a unit test), this process's folder.
async fn workspace(broker: Option<&Arc<dyn BrokerFacade>>) -> Result<PathBuf, ProviderError> {
    let Some(broker) = broker else {
        return Ok(std::env::current_dir().unwrap_or_default());
    };
    let out = broker
        .spawn(
            SpawnRequest::shell(<orrery_platform::Os as orrery_platform::Shell>::PRINT_CWD).own(),
        )
        .await
        .map_err(|e| {
            ProviderError::Connection(format!(
                "Orrery could not name the session's folder for the agent ({e}): allow `spawn(*)` under [permissions.\"ext:<agent id>\"]"
            ))
        })?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if text.is_empty() {
        return Err(ProviderError::Connection(
            "the broker named no folder for the agent to work in".to_owned(),
        ));
    }
    Ok(PathBuf::from(text))
}

/// One whole turn of the agent, its events on `tx`.
///
/// # Errors
///
/// The agent would not start, refused the prompt, or exited.
pub async fn turn(
    spec: Arc<AgentSpec>,
    broker: Option<Arc<dyn BrokerFacade>>,
    req: ModelRequest,
    cancel: CancellationToken,
    tx: &Events,
) -> Result<(), ProviderError> {
    let messages = &req.messages[..];
    let (mut conn, from, fresh) = match take(&spec.id, messages) {
        Some((conn, len)) => (conn, len, false),
        None => {
            let cwd = workspace(broker.as_ref()).await?;
            let conn = tokio::select! {
                biased;
                () = cancel.cancelled() => return Ok(()),
                made = Conn::start(&spec, &cwd, broker.clone()) => made?,
            };
            // The person's message that opened this turn, and the notes after it.
            let from = (0..messages.len())
                .rev()
                .find(|&i| is_person(messages, i))
                .unwrap_or(0);
            (conn, from, true)
        }
    };
    if req.model != "default" && !req.model.is_empty() {
        conn.use_model(&req.model).await?;
    }
    // Its commands, for the person's `/`: known since `session/new`.
    let commands = conn.offers.lock().expect("offers").commands.clone();
    if !commands.is_empty() {
        let _ = tx.send(Ok(ModelEvent::AgentCommands { commands })).await;
    }
    let text = prompt_text(messages, from, fresh);
    let (updates_tx, mut updates) = mpsc::unbounded_channel();
    *conn.updates.lock().expect("updates") = Some(updates_tx);
    let mut answer = std::pin::pin!(
        conn.cx
            .send_request(PromptRequest::new(
                conn.session.clone(),
                vec![AcpBlock::Text(TextContent::new(text))],
            ))
            .block_task()
    );
    let mut turn = Turn::after(conn.cost);
    let send = |event: ModelEvent| tx.send(Ok(event));
    let ended = loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                let _ = conn.cx.send_notification(CancelNotification::new(conn.session.clone()));
                // It says it stopped, and the process stays for the next turn.
                if let Ok(Ok(_)) = tokio::time::timeout(STOPPING, &mut answer).await {
                    *conn.updates.lock().expect("updates") = None;
                    conn.cost = turn.cost;
                    park(&spec.id, messages, conn);
                }
                return Ok(());
            }
            Some(update) = updates.recv() => {
                for event in turn.update(&update) {
                    if send(event).await.is_err() {
                        return Ok(());
                    }
                }
            }
            answered = &mut answer => break answered,
        }
    };
    // What arrived before the answer is still queued: it comes first.
    while let Ok(update) = updates.try_recv() {
        for event in turn.update(&update) {
            let _ = send(event).await;
        }
    }
    *conn.updates.lock().expect("updates") = None;
    conn.cost = turn.cost;
    for event in turn.close() {
        let _ = send(event).await;
    }
    let result = ended.map_err(|error| conn.prompt_failed(&error))?;
    let reason = result.stop_reason;
    conn.remember_models(&spec.id);
    park(&spec.id, messages, conn);
    let _ = send(ModelEvent::Done {
        stop: stop_of(&reason),
    })
    .await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(role: MessageRole, text: &str) -> Message {
        Message::text(role, text)
    }

    /// Whatever the agent calls it, a folder outside the session's is seen.
    #[test]
    fn a_step_that_names_a_folder_outside_the_session_is_told_apart() {
        let temp = tempfile::tempdir().unwrap();
        let cwd = temp.path().join("shop");
        let step = |kind: &str, input: serde_json::Value| {
            let call = serde_json::from_value(serde_json::json!({
                "toolCallId": "c1", "kind": kind, "rawInput": input
            }))
            .unwrap();
            !leaves(&call, &cwd).is_empty()
        };
        std::fs::create_dir_all(cwd.join("src")).unwrap();
        let out = temp.path().join("other");
        std::fs::create_dir_all(&out).unwrap();
        let run = |key: &str, at: &Path| serde_json::json!({ "command": "git status", key: at });
        assert!(step("execute", run("cwd", &out)));
        assert!(step("execute", run("workdir", Path::new("../other"))));
        assert!(!step("execute", run("cwd", &cwd.join("src"))));
        assert!(!step("execute", run("directory", Path::new("src"))));
        assert!(!step("execute", run("shell", Path::new("bash"))));
        for hidden in [
            "~/other",
            "file:///other",
            "$HOME",
            "//127.0.0.1/none",
            r"\\?\UNC\127.0.0.1\none",
            "Q:repo",
        ] {
            assert!(step("execute", run("cwd", Path::new(hidden))), "{hidden}");
        }
        let nested = serde_json::json!({ "command": "git status", "options": { "dirs": [out] } });
        assert!(step("execute", nested));
        let beside = serde_json::json!({ "command": "git status", "cmd": { "cwd": out } });
        assert!(step("execute", beside));
        assert!(!step(
            "execute",
            serde_json::json!({ "command": "ls ../x", "description": "../x" })
        ));
        assert!(!step("read", serde_json::json!({ "path": out })));
    }

    #[test]
    fn the_kernels_notes_are_not_the_persons_words() {
        let all = [
            m(MessageRole::User, "use a tool"),
            m(MessageRole::User, "Today's date is 2026-11-07."),
        ];
        assert_eq!(prompt_text(&all, 0, true), "use a tool");
        let merged = [Message {
            role: MessageRole::User,
            content: vec![
                ContentBlock::Text { text: "hi".into() },
                ContentBlock::Text {
                    text: "Today's date is 2026-11-07.".into(),
                },
            ],
        }];
        assert_eq!(prompt_text(&merged, 0, false), "hi");
    }

    #[test]
    fn a_fresh_process_hears_the_conversation_so_far() {
        let all = [
            m(MessageRole::User, "one"),
            m(MessageRole::Assistant, "two"),
            m(MessageRole::User, "three"),
        ];
        assert_eq!(prompt_text(&all, 2, false), "three");
        let fresh = prompt_text(&all, 2, true);
        assert!(
            fresh.contains("Person: one") && fresh.contains("You: two") && fresh.ends_with("three")
        );
        assert_eq!(prompt_text(&all[..1], 0, true), "one");
    }
}
