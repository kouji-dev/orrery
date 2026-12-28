//! `orrery acp`: Orrery serves the Agent Client Protocol to editors
//! (decision 0125, plan 51 part A).
//!
//! An editor (Zed, a JetBrains IDE) starts `orrery acp` and speaks ACP v1 to
//! it on stdin and stdout. stdout carries JSON-RPC only; everything else goes
//! to stderr. The protocol is the `agent-client-protocol` crate's, the SDK
//! Zed itself uses: its connection, its typed v1 messages.
//!
//! # How it is built
//!
//! The sessions are this process's own, hosted as `orrery serve` hosts them:
//! each `session/new` opens one in the editor's folder (no worktree), and each
//! is reached through a private pipe with the same handshake, frames and
//! control requests every other client uses. So consent, replay and Esc are
//! the node's own code, and this file only translates:
//!
//! | Orrery (AG-UI frame) | ACP (`session/update`) |
//! |---|---|
//! | `TEXT_MESSAGE_CONTENT` | `agent_message_chunk` |
//! | `REASONING_MESSAGE_CONTENT` | `agent_thought_chunk` |
//! | `TOOL_CALL_*` | `tool_call`, `tool_call_update` (a diff surface as a `diff`) |
//! | `orrery.placed` task surface | `plan` |
//! | `orrery.placed`, not a pane or the band | its text form, as `agent_message_chunk` |
//! | `orrery.consent.request` | `session/request_permission` |
//! | `orrery.user.message` on `session/load` | `user_message_chunk` |
//! | `RUN_FINISHED` usage | `usage_update` |

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, AuthMethod, AuthMethodAgent, AuthMethodTerminal, AuthenticateRequest,
    AuthenticateResponse, AvailableCommand, AvailableCommandInput, AvailableCommandsUpdate,
    CancelNotification, ConfigOptionUpdate, Content, ContentBlock, ContentChunk, Cost, Diff,
    EmbeddedResourceResource, Implementation, InitializeRequest, InitializeResponse,
    ListSessionsRequest, ListSessionsResponse, LoadSessionRequest, LoadSessionResponse,
    McpCapabilities, McpServer, NewSessionRequest, NewSessionResponse, PermissionOption,
    PermissionOptionKind, Plan, PlanEntry, PlanEntryPriority, PlanEntryStatus, PromptCapabilities,
    PromptRequest, PromptResponse, RequestPermissionOutcome, RequestPermissionRequest,
    RequestPermissionResponse, ResumeSessionRequest, ResumeSessionResponse, SessionCapabilities,
    SessionConfigOption, SessionConfigOptionCategory, SessionConfigOptionValue,
    SessionConfigSelectOption, SessionInfo, SessionListCapabilities, SessionNotification,
    SessionResumeCapabilities, SessionUpdate, SetSessionConfigOptionRequest,
    SetSessionConfigOptionResponse, SetSessionModeRequest, StopReason, ToolCall, ToolCallContent,
    ToolCallLocation, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
    UnstructuredCommandInput, UsageUpdate,
};
use agent_client_protocol::{Agent, ByteStreams, Client};
use orrery_agui::{AguiEvent, Frame, map};
use orrery_transport::frame::Hello;
use orrery_transport::listener::pipe::{self, PipeFrames, PipeRequests};
use orrery_transport::node::Sessions;
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

use crate::args::Cli;
use crate::exit::{Exit, fail};

/// JSON-RPC: the params do not fit.
const INVALID_PARAMS: i32 = -32602;
/// JSON-RPC: something failed on this side.
const INTERNAL: i32 = -32603;
/// ACP: the person has to sign in (here: set up a provider) first.
const AUTH_REQUIRED: i32 = -32000;

/// What to tell an editor whose person has no provider set up.
const NO_PROVIDER: &str = "Orrery has no model set up: run `orrery` in a terminal, pick a provider and a model, then start a new chat here";

type Stream = interprocess::local_socket::tokio::Stream;
type AcpError = agent_client_protocol::Error;
/// A failure as its code and the message that says what to do.
type Failure = (i32, String);

fn acp_error((code, message): Failure) -> AcpError {
    AcpError::new(code, message)
}

/// `orrery acp`.
pub fn dispatch(cli: &Cli) -> ! {
    // A person at a terminal: nothing here would ever answer them.
    if crate::ui::stdin_is_tty() {
        crate::exit::fail_with(
            Exit::Usage,
            &crate::style::Report::failure(
                "`orrery acp` is started by an editor, which speaks ACP on its stdin",
            )
            .step("add Orrery to Zed", "\"agent_servers\": { \"Orrery\": { \"type\": \"custom\", \"command\": \"orrery\", \"args\": [\"acp\"] } }")
            .step("or talk to Orrery here", "orrery")
            .note("guide: https://getorrery.dev/docs/use/editors/"),
        );
    }
    let setup = crate::cmd::setup(cli);
    let hosting = (crate::cmd::cluster::hooks().hosting)(cli, setup);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}")));
    runtime.block_on(serve(hosting));
    Exit::Ok.exit()
}

/// Everything the handlers share.
struct Server {
    hosting: Arc<dyn crate::cmd::cluster::Host>,
    table: Arc<Sessions>,
    pipe: String,
    sessions: Mutex<HashMap<String, Arc<Live>>>,
    /// Each session's model choice, by id.
    pickers: Mutex<HashMap<String, Arc<Picker>>>,
    /// The editor draws forms (`elicitation/create`): Zed does.
    forms: std::sync::atomic::AtomicBool,
}

/// What changes a session's model, and what it may change to.
struct Picker {
    switcher: crate::session::Switcher,
    /// The providers set up for the session's folder, with their settings,
    /// and the models a person added to each by hand: read again when an
    /// editor command changes them.
    providers: std::sync::RwLock<Providers>,
    /// The session's skills: `(name, description)`.
    skill_list: Vec<(String, String)>,
    /// The extension list: what is installed and what may be.
    catalog: Mutex<Vec<crate::cmd::acp_commands::Listed>>,
    /// The session's skills, as the editor's `/skill:<name>` commands: the
    /// screen's own list does not carry them (they are typed by prefix).
    skills: Vec<AvailableCommand>,
    /// The session's folder: its config holds the managed consent ceiling.
    cwd: PathBuf,
}

/// The editor's mode select: Orrery's consent modes, by their config word.
const MODES: [(&str, &str, &str); 3] = [
    (
        "once",
        "Ask permission first",
        "A step your rules mark `ask` waits for your answer here; the rest follow your rules",
    ),
    (
        "always",
        "Bypass permissions",
        "Every step runs without asking; `deny` rules still refuse",
    ),
    (
        "never",
        "Refuse instead of asking",
        "A step your rules mark `ask` is refused without asking",
    ),
];

/// The providers set up, and the models saved for each.
type Providers = (
    Vec<(String, orrery_ext_api::def::ProviderSettings)>,
    std::collections::BTreeMap<String, Vec<String>>,
);

/// The providers set up for `cwd`'s session, as the config says now.
fn providers_of(cwd: &Path) -> Providers {
    orrery_config::resolve(&orrery_config::StartupCtx::new(
        orrery_config::ConfigPaths::for_workspace(cwd),
    ))
    .map(|r| {
        (
            orrery_harness::configured_providers(&r.values, &r.profile.name),
            orrery_harness::saved_models(&r.values, &r.profile.name),
        )
    })
    .unwrap_or_default()
}

impl Picker {
    /// Read the providers again: an editor command changed them.
    fn refresh(&self) {
        *self.providers.write().expect("providers") = providers_of(&self.cwd);
    }

    /// The extension list, as `orrery ext browse` says it now.
    fn reload_catalog(&self) {
        let (_, printed) = crate::cmd::acp_commands::orrery(
            &[
                "ext".to_owned(),
                "browse".to_owned(),
                "--json".to_owned(),
                "--workspace".to_owned(),
                self.cwd.display().to_string(),
            ],
            None,
            &self.cwd,
        );
        *self.catalog.lock().expect("catalog") = crate::cmd::acp_commands::catalog_of(&printed);
    }

    /// The model select ACP shows (`configOptions`): every model the set-up
    /// providers serve, as `/model` lists them, the one in use chosen.
    async fn options(&self) -> Vec<SessionConfigOption> {
        let (configured, saved) = self.providers.read().expect("providers").clone();
        let rows = orrery_harness::models::list(
            &configured,
            &saved,
            self.switcher.state_dir(),
            orrery_harness::models::DEFAULT_TIMEOUT,
        )
        .await;
        let mut options: Vec<SessionConfigSelectOption> = Vec::new();
        for row in &rows {
            for model in row.offered() {
                options.push(
                    SessionConfigSelectOption::new(
                        format!("{}:{}", row.id, model.id),
                        format!("{} · {}", row.id, model.id),
                    )
                    .description(model.label.clone()),
                );
            }
        }
        let current = self
            .switcher
            .current()
            .map(|(id, model)| format!("{id}:{model}"))
            .or_else(|| options.first().map(|o| o.value.to_string()))
            .unwrap_or_default();
        if !current.is_empty() && !options.iter().any(|o| o.value.to_string() == current) {
            options.insert(
                0,
                SessionConfigSelectOption::new(current.clone(), current.replacen(':', " · ", 1)),
            );
        }
        let mode = match self.switcher.harness().engine().consent_mode() {
            orrery_policy::ConsentMode::Always => "always",
            orrery_policy::ConsentMode::Never => "never",
            _ => "once",
        };
        [
            Some(
                SessionConfigOption::select("model", "Model", current, options)
                    .description("The provider and model the next message goes to")
                    .category(SessionConfigOptionCategory::Model),
            ),
            Some(
                SessionConfigOption::select(
                    "mode",
                    "Mode",
                    mode,
                    MODES
                        .iter()
                        .map(|(value, name, about)| {
                            SessionConfigSelectOption::new(*value, *name).description(*about)
                        })
                        .collect::<Vec<_>>(),
                )
                .description("What Orrery does with a step your rules would ask about")
                .category(SessionConfigOptionCategory::Mode),
            ),
            self.extensions_option(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The Extensions menu: how many are installed, and each one the list
    /// has that is not, to install.
    fn extensions_option(&self) -> Option<SessionConfigOption> {
        let catalog = self.catalog.lock().expect("catalog").clone();
        if catalog.is_empty() {
            return None;
        }
        let count = catalog.iter().filter(|e| e.installed).count();
        let mut installed = vec![
            SessionConfigSelectOption::new("installed", format!("Extensions · {count} installed"))
                .description("✓ is installed: pick one to see it. Install adds one."),
        ];
        installed.extend(catalog.iter().filter(|e| e.installed).map(|e| {
            SessionConfigSelectOption::new(format!("ext:{}", e.id), format!("✓ {}", e.name))
                .description(crate::cmd::acp_commands::with_kinds(
                    &e.description,
                    &e.kinds,
                ))
        }));
        let available: Vec<SessionConfigSelectOption> = catalog
            .iter()
            .filter(|e| !e.installed)
            .map(|e| {
                SessionConfigSelectOption::new(
                    format!("install:{}", e.id),
                    format!("Install {}", e.name),
                )
                .description(crate::cmd::acp_commands::with_kinds(
                    &e.description,
                    &e.kinds,
                ))
            })
            .collect();
        // One flat list, installed first: Zed sorts a filtered list by score
        // and repeats a group's header at every change, so groups would split.
        installed.extend(available);
        Some(
            SessionConfigOption::select("extensions", "Extensions", "installed", installed)
                .description("The extensions installed, and the ones the list has to install"),
        )
    }

    /// Switch the session's consent mode, held to the managed ceiling, and
    /// save it as the `consent` key (decision 0003).
    fn choose_mode(&self, value: &str) -> Result<(), Failure> {
        let asked = orrery_policy::ConsentMode::parse(value).ok_or_else(|| {
            (
                INVALID_PARAMS,
                format!("`{value}` is not a mode: once, always or never"),
            )
        })?;
        let resolved = orrery_config::resolve(&orrery_config::StartupCtx::new(
            orrery_config::ConfigPaths::for_workspace(&self.cwd),
        ))
        .map_err(|e| (INTERNAL, e.to_string()))?;
        let named = Some(resolved.profile.name.as_str()).filter(|n| !n.is_empty());
        let mode = orrery_config::profile::clamp_consent(&resolved.values, named, asked);
        if mode != asked {
            return Err((
                INVALID_PARAMS,
                format!("your organisation's settings do not allow `{value}` here"),
            ));
        }
        self.switcher.harness().engine().set_consent(mode);
        if let Some(dir) = orrery_config::layer::user_dir() {
            let file = dir.join(orrery_config::CONFIG_FILE);
            let saved = orrery_config::edit::UserConfig::open(&file)
                .and_then(|mut user| user.set_key("consent", value).and_then(|()| user.save()));
            if let Err(e) = saved {
                tracing::warn!(error = %e, "the mode is not saved");
            }
        }
        Ok(())
    }

    /// Point the session at `<provider>:<model>`, and save it as `/model`
    /// does (decision 0003: the choice is configuration).
    fn choose(&self, value: &str) -> Result<(), Failure> {
        let (id, model) = value.split_once(':').ok_or_else(|| {
            (
                INVALID_PARAMS,
                format!("`{value}` is not `<provider>:<model>`"),
            )
        })?;
        let settings = self
            .providers
            .read()
            .expect("providers")
            .0
            .iter()
            .find(|(c, _)| c == id)
            .map(|(_, s)| s.clone())
            .ok_or_else(|| {
                (
                    INVALID_PARAMS,
                    format!("`{id}` is not set up here: run `orrery` and `/providers {id}`"),
                )
            })?;
        let choice = orrery_harness::ProviderChoice::Named {
            id: id.to_owned(),
            settings: settings.with("model", model),
        };
        self.switcher
            .switch(&choice, model)
            .map_err(|e| (INTERNAL, e.to_string()))?;
        if let Some(dir) = orrery_config::layer::user_dir() {
            let file = dir.join(orrery_config::CONFIG_FILE);
            match orrery_config::edit::UserConfig::open(&file) {
                Ok(mut user) => {
                    user.set_active(id, Some(model));
                    if let Err(e) = user.save() {
                        tracing::warn!(error = %e, "the model choice is not saved");
                    }
                }
                Err(e) => tracing::warn!(error = %e, "the model choice is not saved"),
            }
        }
        Ok(())
    }
}

impl Server {
    fn live(&self, id: &str) -> Result<Arc<Live>, Failure> {
        self.sessions
            .lock()
            .expect("sessions")
            .get(id)
            .cloned()
            .ok_or_else(|| {
                (
                    INVALID_PARAMS,
                    format!("no session `{id}` in this process: start one with session/new or session/load"),
                )
            })
    }

    fn picker(&self, id: &str) -> Result<Arc<Picker>, Failure> {
        self.pickers
            .lock()
            .expect("pickers")
            .get(id)
            .cloned()
            .ok_or_else(|| (INVALID_PARAMS, format!("no session `{id}` in this process")))
    }
}

/// How a prompt's run ended.
#[derive(Debug, Clone, PartialEq)]
enum Ended {
    /// `end_turn` or `cancelled`.
    Stop(StopReason),
    /// The run failed: the message and its code.
    Failed(String, Option<String>),
}

/// One ACP session: an Orrery session and the pipe connection to it.
struct Live {
    id: String,
    /// The editor, to send this session's updates to.
    editor: ConnectionTo<Client>,
    requests: tokio::sync::Mutex<PipeRequests<Stream>>,
    /// The run in flight, from `RUN_STARTED`.
    run: Mutex<Option<String>>,
    /// Prompts waiting for their run to end.
    waiting: Mutex<Vec<oneshot::Sender<Ended>>>,
    /// The `turn.submit` waiting for its reply, by request id.
    submitted: Mutex<Option<String>>,
    /// The run the waiting prompts went into, from that reply: a session
    /// also runs things of its own (a notice at start), and their end is not
    /// the prompt's.
    ours: Mutex<Option<String>>,
    /// The last runs that ended: a fast run may end before its reply comes.
    ended: Mutex<VecDeque<(String, Ended)>>,
    /// A command was sent: the next run to start is the prompt's.
    next_run: Mutex<bool>,
    /// The command waiting for its reply, by request id.
    commanded: Mutex<Option<String>>,
    /// The commands offered to the editor, without their `/`.
    commands: Mutex<Vec<String>>,
    /// The editor has the session's id: updates for it may go out.
    ready: Mutex<bool>,
    /// The command list waiting for that.
    pending: Mutex<Option<Vec<AvailableCommand>>>,
}

impl Live {
    /// End the waiting prompts.
    fn end(&self, ended: &Ended) {
        for tx in self.waiting.lock().expect("waiting").drain(..) {
            let _ = tx.send(ended.clone());
        }
    }

    async fn send(&self, request: &orrery_proto::Request) -> Result<(), Failure> {
        self.requests
            .lock()
            .await
            .send(request)
            .await
            .map_err(|e| (INTERNAL, format!("the session did not take it: {e}")))
    }

    /// One `session/update` for this session.
    fn update(&self, update: SessionUpdate) {
        // A closed connection means the editor is gone; stdin's end says so too.
        let _ = self
            .editor
            .send_notification(SessionNotification::new(self.id.clone(), update));
    }
}

/// Answer `responder` on a task of its own, so a long prompt holds neither
/// the connection's loop nor its own `session/cancel`.
macro_rules! answer_later {
    ($responder:expr, $work:expr) => {{
        let responder = $responder;
        tokio::spawn(async move {
            let _ = responder.respond_with_result($work.await.map_err(acp_error));
        });
        Ok(())
    }};
}

async fn serve(hosting: Arc<dyn crate::cmd::cluster::Host>) {
    let table = Arc::new(Sessions::new());
    let name = format!(
        "orrery-acp-{}-{}",
        std::process::id(),
        orrery_proto::ReqId::new()
    );
    match pipe::serve_node(&name, Arc::clone(&table), crate::cmd::serve::TICK) {
        // Lives as long as the process.
        Ok(server) => std::mem::forget(server),
        Err(e) => fail(
            Exit::Kernel,
            format!("could not open the session pipe: {e}"),
        ),
    }
    let server = Arc::new(Server {
        hosting: Arc::clone(&hosting),
        table,
        pipe: name,
        sessions: Mutex::new(HashMap::new()),
        pickers: Mutex::new(HashMap::new()),
        forms: std::sync::atomic::AtomicBool::new(false),
    });
    let s = [(); 8].map(|()| Arc::clone(&server));
    let [
        s_new,
        s_load,
        s_resume,
        s_prompt,
        s_set,
        s_cancel,
        s_list,
        s_init,
    ] = s;
    let ran = Agent
        .v1()
        .name("orrery")
        .on_receive_request(
            async move |req: InitializeRequest, responder, _cx: ConnectionTo<Client>| {
                let forms = req
                    .client_capabilities
                    .elicitation
                    .as_ref()
                    .is_some_and(|e| e.form.is_some());
                s_init
                    .forms
                    .store(forms, std::sync::atomic::Ordering::SeqCst);
                responder.respond(initialize_result(req.client_capabilities.auth.terminal))
            },
            agent_client_protocol::on_receive_request!(),
        )
        // Sign-in is Orrery's own setup, in a terminal (decision 0125 §9).
        .on_receive_request(
            async move |_: AuthenticateRequest, responder, _cx: ConnectionTo<Client>| {
                responder.respond(AuthenticateResponse::new())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: NewSessionRequest, responder, cx: ConnectionTo<Client>| {
                let server = Arc::clone(&s_new);
                answer_opening(responder, Arc::clone(&server), async move {
                    let id = open(&server, &req.cwd, &req.mcp_servers, None).await?;
                    attach(&server, &cx, &id, false).await?;
                    let options = choices(&server, &id).await;
                    Ok((
                        id.clone(),
                        NewSessionResponse::new(id).config_options(options),
                    ))
                })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: LoadSessionRequest, responder, cx: ConnectionTo<Client>| {
                let server = Arc::clone(&s_load);
                answer_opening(responder, Arc::clone(&server), async move {
                    let id = req.session_id.to_string();
                    reopen(&server, &cx, &id, &req.cwd, &req.mcp_servers, true).await?;
                    let options = choices(&server, &id).await;
                    Ok((id, LoadSessionResponse::new().config_options(options)))
                })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: ResumeSessionRequest, responder, cx: ConnectionTo<Client>| {
                let server = Arc::clone(&s_resume);
                answer_opening(responder, Arc::clone(&server), async move {
                    let id = req.session_id.to_string();
                    reopen(&server, &cx, &id, &req.cwd, &req.mcp_servers, false).await?;
                    let options = choices(&server, &id).await;
                    Ok((id, ResumeSessionResponse::new().config_options(options)))
                })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: PromptRequest, responder, _cx: ConnectionTo<Client>| {
                let server = Arc::clone(&s_prompt);
                answer_later!(responder, async move {
                    let id = req.session_id.to_string();
                    let live = server.live(&id)?;
                    if let Some(answer) = editor_command(&server, &live, &id, &req.prompt).await {
                        return Ok(answer);
                    }
                    let skills: Vec<String> = server
                        .picker(&id)
                        .map(|p| p.skill_list.iter().map(|(n, _)| n.clone()).collect())
                        .unwrap_or_default();
                    prompt(&live, &req.prompt, &skills).await
                })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: SetSessionConfigOptionRequest,
                        responder,
                        _cx: ConnectionTo<Client>| {
                let server = Arc::clone(&s_set);
                answer_later!(responder, async move {
                    let picker = server.picker(&req.session_id.to_string())?;
                    let option = req.config_id.to_string();
                    let SessionConfigOptionValue::ValueId { value } = &req.value else {
                        return Err((
                            INVALID_PARAMS,
                            format!("`{option}` takes one of its values"),
                        ));
                    };
                    match option.as_str() {
                        "model" => picker.choose(&value.to_string())?,
                        "mode" => picker.choose_mode(&value.to_string())?,
                        "extensions" => {
                            let value = value.to_string();
                            if let Some(ext) = value.strip_prefix("ext:") {
                                let about = picker
                                    .catalog
                                    .lock()
                                    .expect("catalog")
                                    .iter()
                                    .find(|e| e.id == ext)
                                    .map(|e| {
                                        format!(
                                            "**{}** (`{}`{}): {}

`/extensions disable {}` turns it off from the next thread.",
                                            e.name,
                                            e.id,
                                            if e.kinds.is_empty() {
                                                String::new()
                                            } else {
                                                format!(", {}", e.kinds.join(", "))
                                            },
                                            e.description,
                                            e.id
                                        )
                                    });
                                if let (Some(about), Ok(live)) =
                                    (about, server.live(&req.session_id.to_string()))
                                {
                                    live.update(SessionUpdate::AgentMessageChunk(text_block(format!("

{about}"))));
                                }
                            }
                            if let Some(ext) = value.strip_prefix("install:")
                                && let Ok(live) = server.live(&req.session_id.to_string())
                            {
                                let forms = server.forms.load(std::sync::atomic::Ordering::SeqCst);
                                let said = install(&live, &picker, forms, &[ext.to_owned()]).await;
                                {
                                    live.update(SessionUpdate::AgentMessageChunk(text_block(format!("

{said}"))));
                                }
                            }
                        }
                        other => {
                            return Err((
                                INVALID_PARAMS,
                                format!(
                                    "Orrery offers the options `model`, `mode` and `extensions`, not `{other}`"
                                ),
                            ));
                        }
                    }
                    Ok(SetSessionConfigOptionResponse::new(picker.options().await))
                })
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |req: ListSessionsRequest, responder, _cx: ConnectionTo<Client>| {
                let server = Arc::clone(&s_list);
                answer_later!(
                    responder,
                    async move { list(&server, req.cwd.as_deref()).await }
                )
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |_: SetSessionModeRequest, responder, _cx: ConnectionTo<Client>| {
                responder.respond_with_error(AcpError::new(
                    -32601,
                    "Orrery has no session modes: its rules decide what runs",
                ))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_notification(
            async move |note: CancelNotification, _cx: ConnectionTo<Client>| {
                if let Ok(live) = s_cancel.live(&note.session_id.to_string()) {
                    tokio::spawn(async move { cancel(&live).await });
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .connect_to(ByteStreams::new(
            tokio::io::stdout().compat_write(),
            tokio::io::stdin().compat(),
        ))
        .await;
    if let Err(e) = ran {
        tracing::debug!(error = %e, "the editor's connection ended");
    }
    // The editor closed stdin: leaving (decision 0028), so `--continue` and
    // `session/load` carry on what ran.
    hosting.leave().await;
}

async fn cancel(live: &Live) {
    let run = live.run.lock().expect("run").clone();
    let Some(run) = run else {
        // Nothing running yet (a command that never started one, or a
        // prompt not yet taken): the prompt still ends, as `cancelled`.
        *live.next_run.lock().expect("next run") = false;
        *live.submitted.lock().expect("submitted") = None;
        live.end(&Ended::Stop(StopReason::Cancelled));
        return;
    };
    let Ok(session) = live.id.parse() else {
        return;
    };
    let Ok(turn) = run.parse() else { return };
    let _ = live
        .send(&orrery_proto::Request::TurnCancel {
            id: orrery_proto::ReqId::new(),
            session,
            turn,
        })
        .await;
}

/// The sessions stored in `cwd`'s `.orrery` folder (each editor folder keeps
/// its own), newest first: the editor's thread history. Without a `cwd`, the
/// folder this process started in.
async fn list(server: &Server, cwd: Option<&Path>) -> Result<ListSessionsResponse, Failure> {
    let folder = cwd.map_or_else(
        || server.hosting.setup().workspace.clone(),
        Path::to_path_buf,
    );
    let dir = folder.join(".orrery");
    if !dir.join("sessions.db").exists() {
        return Ok(ListSessionsResponse::new(Vec::new()));
    }
    let store = orrery_harness::features::open_store(&dir)
        .map_err(|e| (INTERNAL, format!("{}: {e}", dir.display())))?;
    let mut sessions = store
        .list_sessions()
        .await
        .map_err(|e| (INTERNAL, e.to_string()))?;
    sessions.retain(|s| s.turns > 0);
    sessions.sort_by_key(|s| std::cmp::Reverse(s.created_at));
    // shortcut: the newest 50, no paging (`cursor` is not read); page when a
    // folder's history outgrows that.
    sessions.truncate(50);
    let mut listed = Vec::new();
    for s in sessions {
        let when = crate::cmd::install::rfc3339(u64::try_from(s.created_at / 1000).unwrap_or(0));
        let mut info =
            SessionInfo::new(s.session.to_string(), PathBuf::from(&s.workspace)).updated_at(when);
        if let Some(title) = first_words(store.as_ref(), s.session).await {
            info = info.title(title);
        }
        listed.push(info);
    }
    Ok(ListSessionsResponse::new(listed))
}

/// A thread's title: the first thing the person said in it, on one line.
async fn first_words(
    store: &dyn orrery_session::SessionStore,
    session: orrery_proto::SessionId,
) -> Option<String> {
    let handle = store.open(session).await.ok()?;
    let turns = store.turns(handle.root).await.ok()?;
    let text = turns.iter().find_map(|t| match &t.kind {
        orrery_session::TurnKind::User { input, .. } => Some(input.text.clone()),
        _ => None,
    })?;
    let line = text.lines().find(|l| !l.trim().is_empty())?.trim();
    Some(if line.chars().count() > 80 {
        format!("{}…", line.chars().take(79).collect::<String>())
    } else {
        line.to_owned()
    })
}

/// A stored session, opened here if it is not already, and attached.
async fn reopen(
    server: &Arc<Server>,
    cx: &ConnectionTo<Client>,
    id: &str,
    cwd: &Path,
    mcp: &[McpServer],
    history: bool,
) -> Result<(), Failure> {
    // The whole id, as the editor got it: the store also opens one by its first characters, which would build a
    // second session over the one that runs.
    if id
        .parse::<orrery_proto::SessionId>()
        .map_or(true, |whole| whole.to_string() != id)
    {
        return Err((
            INVALID_PARAMS,
            format!("`{id}` is not a session id: session/list gives them"),
        ));
    }
    if server.table.get(id).is_none() {
        // Held while it is built: a second `session/load` of the same id is
        // refused, rather than built again over the first, which would keep
        // running with nothing able to end it.
        let _held = server.table.reserve(id).map_err(|_| {
            (
                INVALID_PARAMS,
                format!("session `{id}` is still being opened; try again in a moment"),
            )
        })?;
        open(server, cwd, mcp, Some(id)).await?;
    }
    if server.live(id).is_err() {
        attach(server, cx, id, history).await?;
    }
    Ok(())
}

/// The model select a session answer carries.
async fn choices(server: &Server, id: &str) -> Vec<SessionConfigOption> {
    match server.picker(id) {
        Ok(picker) => picker.options().await,
        Err(_) => Vec::new(),
    }
}

/// What Orrery is and offers. `terminal_auth`: the editor runs a terminal
/// sign-in (ACP offers that method only to an editor that says so).
fn initialize_result(terminal_auth: bool) -> InitializeResponse {
    let setup = "Run `orrery` in a terminal and pick a provider and a model.";
    // An editor that runs a terminal sign-in runs `orrery` itself: its first
    // run sets up a provider and a model. Any other is told what to run.
    let method = if terminal_auth {
        AuthMethod::Terminal(
            AuthMethodTerminal::new("orrery-setup", "Set up Orrery").description(setup),
        )
    } else {
        AuthMethod::Agent(AuthMethodAgent::new("orrery-setup", "Set up Orrery").description(setup))
    };
    InitializeResponse::new(ProtocolVersion::V1)
        .agent_capabilities(
            AgentCapabilities::new()
                .load_session(true)
                .prompt_capabilities(PromptCapabilities::new().image(true).embedded_context(true))
                .mcp_capabilities(McpCapabilities::new().http(true))
                .session_capabilities(
                    SessionCapabilities::new()
                        .resume(SessionResumeCapabilities::new())
                        .list(SessionListCapabilities::new()),
                ),
        )
        .agent_info(Implementation::new("orrery", env!("CARGO_PKG_VERSION")).title("Orrery"))
        .auth_methods(vec![method])
}

/// The editor's MCP servers, as this session's own (decision 0125 §7),
/// declared at the workspace layer so the folder's trust decides.
pub(crate) fn mcp_servers(servers: &[McpServer]) -> Result<Vec<orrery_mcp::ServerSpec>, String> {
    let mut specs = Vec::new();
    for server in servers {
        let spec = match server {
            McpServer::Http(http) => orrery_mcp::ServerSpec::http(
                named(&http.name)?,
                orrery_mcp::transport::HttpSpec {
                    url: http.url.clone(),
                    headers: http
                        .headers
                        .iter()
                        .map(|h| (h.name.clone(), h.value.clone()))
                        .collect(),
                },
                orrery_proto::Layer::Workspace,
            ),
            McpServer::Stdio(stdio) => {
                let mut spec =
                    orrery_mcp::transport::StdioSpec::new(stdio.command.display().to_string());
                spec.args.clone_from(&stdio.args);
                spec.env = stdio
                    .env
                    .iter()
                    .map(|e| (e.name.clone(), e.value.clone()))
                    .collect();
                orrery_mcp::ServerSpec::stdio(
                    named(&stdio.name)?,
                    spec,
                    orrery_proto::Layer::Workspace,
                )
            }
            McpServer::Sse(sse) => {
                return Err(format!(
                    "MCP server `{}`: SSE is not offered; use http",
                    sse.name
                ));
            }
            _ => {
                return Err(
                    "an MCP server over ACP itself is not offered; use stdio or http".to_owned(),
                );
            }
        };
        specs.push(spec);
    }
    Ok(specs)
}

fn named(name: &str) -> Result<&str, String> {
    Some(name)
        .filter(|n| !n.trim().is_empty())
        .ok_or_else(|| "an MCP server with no `name`".to_owned())
}

/// Open a session in `cwd` and put it in the table: a new one, or a stored
/// one by id. Built on a thread of its own: a session owns a runtime.
async fn open(
    server: &Arc<Server>,
    cwd: &Path,
    mcp: &[McpServer],
    resume: Option<&str>,
) -> Result<String, Failure> {
    if !cwd.is_absolute() {
        return Err((
            INVALID_PARAMS,
            format!("`cwd` must be absolute, not `{}`", cwd.display()),
        ));
    }
    let mcp = mcp_servers(mcp).map_err(|e| (INVALID_PARAMS, e))?;
    let hosting = Arc::clone(&server.hosting);
    let (cwd, resume) = (cwd.to_path_buf(), resume.map(str::to_owned));
    let (tx, rx) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(build(&*hosting, &cwd, mcp, resume));
    });
    let (node, picker) = rx
        .await
        .map_err(|_| (INTERNAL, "the session could not be built".to_owned()))??;
    let id = node.id.clone();
    server.table.insert(node);
    server
        .pickers
        .lock()
        .expect("pickers")
        .insert(id.clone(), Arc::new(picker));
    Ok(id)
}

fn build(
    hosting: &dyn crate::cmd::cluster::Host,
    cwd: &Path,
    mcp: Vec<orrery_mcp::ServerSpec>,
    resume: Option<String>,
) -> Result<(orrery_transport::node::NodeSession, Picker), Failure> {
    let mut setup = hosting.setup().clone();
    setup.workspace = cwd.to_path_buf();
    setup.state_dir = cwd.join(".orrery");
    hosting
        .refresh(&mut setup, cwd, None)
        .map_err(|e| (INTERNAL, e))?;
    if setup.provider.is_none() {
        return Err((AUTH_REQUIRED, NO_PROVIDER.to_owned()));
    }
    setup.mcp_servers.extend(mcp);
    setup.session = match resume {
        Some(id) => orrery_harness::resume::SessionChoice::Resume(id),
        None => orrery_harness::resume::SessionChoice::New,
    };
    let session = crate::session::Session::build(&setup).map_err(|e| match e {
        crate::session::SetupError::NoProvider => (AUTH_REQUIRED, NO_PROVIDER.to_owned()),
        other => (INTERNAL, other.to_string()),
    })?;
    let picker = Picker {
        switcher: session.switcher(),
        providers: std::sync::RwLock::new(providers_of(cwd)),
        skill_list: setup
            .skills
            .iter()
            .map(|k| (k.name.clone(), k.description.clone()))
            .collect(),
        // The harness's commands, then each skill by its name.
        skills: crate::cmd::acp_commands::offered(
            &setup
                .skills
                .iter()
                .map(|k| (k.name.clone(), k.description.clone()))
                .collect::<Vec<_>>(),
        ),
        catalog: Mutex::new(Vec::new()),
        cwd: cwd.to_path_buf(),
    };
    picker.reload_catalog();
    Ok((hosting.host_in(session, cwd, None), picker))
}

/// How this client attaches to session `id`: from the start, or from just
/// after `since` when it re-attaches.
fn hello(id: &str, since: Option<u64>) -> Hello {
    Hello {
        session: Some(id.to_owned()),
        client: Some("acp".to_owned()),
        // The editor draws the chat and answers consent: the whole Tier 1 set.
        draws: Some(
            orrery_ext_api::elements::REQUIRED_TO_RUN
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        ),
        since,
        ..Hello::default()
    }
}

/// Connect to session `id` over the pipe and start reading its frames.
/// `history`: send what it already holds as updates (`session/load`).
async fn attach(
    server: &Arc<Server>,
    cx: &ConnectionTo<Client>,
    id: &str,
    history: bool,
) -> Result<(), Failure> {
    let client = pipe::connect(&server.pipe, hello(id, None))
        .await
        .map_err(|e| (INTERNAL, format!("could not reach the session: {e}")))?;
    let held = client.ack().last_seq.unwrap_or(0);
    let (frames, requests) = client.into_split();
    let live = Arc::new(Live {
        id: id.to_owned(),
        editor: cx.clone(),
        requests: tokio::sync::Mutex::new(requests),
        run: Mutex::new(None),
        waiting: Mutex::new(Vec::new()),
        submitted: Mutex::new(None),
        ours: Mutex::new(None),
        ended: Mutex::new(VecDeque::new()),
        next_run: Mutex::new(false),
        commanded: Mutex::new(None),
        commands: Mutex::new(Vec::new()),
        ready: Mutex::new(false),
        pending: Mutex::new(None),
    });
    if history {
        // The store's turns, as the node's cold replay: the whole thread,
        // whatever this process's ring holds of it.
        // One mapper for the whole thread: a call's arguments arrive before
        // the frame that titles it.
        let mut replay = Mapper::new(true);
        for frame in stored(server, id).await {
            for out in replay.map(&frame.event) {
                if let Step::Update(update) = out {
                    live.update(update);
                }
            }
        }
    }
    server
        .sessions
        .lock()
        .expect("sessions")
        .insert(id.to_owned(), Arc::clone(&live));
    let skills = server
        .picker(id)
        .map(|p| p.skills.clone())
        .unwrap_or_default();
    offer(&live, &skills, &[]);
    tokio::spawn(read(Arc::clone(server), live, frames, held, skills));
    Ok(())
}

/// Tell the editor the commands it may offer, when they changed: the
/// session's skills, then what the screen lists.
fn offer(live: &Live, skills: &[AvailableCommand], listed: &[AvailableCommand]) {
    let offered: Vec<AvailableCommand> = skills.iter().chain(listed).cloned().collect();
    let names: Vec<String> = offered.iter().map(|c| c.name.clone()).collect();
    let mut held = live.commands.lock().expect("commands");
    if names.is_empty() || *held == names {
        return;
    }
    *held = names;
    if !*live.ready.lock().expect("ready") {
        *live.pending.lock().expect("pending") = Some(offered);
        return;
    }
    live.update(SessionUpdate::AvailableCommandsUpdate(
        AvailableCommandsUpdate::new(offered),
    ));
}

/// The session's answer went out: what waited for it goes now, after it on
/// the same ordered connection.
fn ready(server: &Server, id: &str) {
    let Ok(live) = server.live(id) else { return };
    *live.ready.lock().expect("ready") = true;
    let waiting = live.pending.lock().expect("pending").take();
    if let Some(offered) = waiting {
        live.update(SessionUpdate::AvailableCommandsUpdate(
            AvailableCommandsUpdate::new(offered),
        ));
    }
}

/// Answer a request that opens session `id` on a task of its own, then let
/// the session's own updates follow the answer.
fn answer_opening<T: agent_client_protocol::JsonRpcResponse + Send + 'static>(
    responder: agent_client_protocol::v1::Responder<T>,
    server: Arc<Server>,
    work: impl std::future::Future<Output = Result<(String, T), Failure>> + Send + 'static,
) -> Result<(), AcpError> {
    tokio::spawn(async move {
        match work.await {
            Ok((id, answer)) => {
                let _ = responder.respond(answer);
                ready(&server, &id);
            }
            Err(failure) => {
                let _ = responder.respond_with_error(acp_error(failure));
            }
        }
    });
    Ok(())
}

/// The stored turns of a session this process hosts, as frames.
async fn stored(server: &Server, id: &str) -> Vec<Frame> {
    let Some(node) = server.table.get(id) else {
        return Vec::new();
    };
    match &node.cold {
        Some(cold) => cold.history().await,
        None => Vec::new(),
    }
}

/// Read one session's frames until its pipe closes.
async fn read(
    server: Arc<Server>,
    live: Arc<Live>,
    mut frames: PipeFrames<Stream>,
    held: u64,
    skills: Vec<AvailableCommand>,
) {
    let mut mapper = Mapper::new(false);
    let mut doc = json!({ "ui": {} });
    let mut meter = None;
    let (mut last, mut heard) = (held, false);
    loop {
        let Some(inbound) = frames.next_message().await else {
            // The node lets a client that fell behind go while the session
            // goes on: re-attach from the last frame seen. Only after hearing
            // something since the last attach, so a connection that keeps
            // closing ends.
            if !heard || server.table.get(&live.id).is_none() {
                break;
            }
            heard = false;
            match pipe::connect(&server.pipe, hello(&live.id, Some(last))).await {
                Ok(client) => {
                    let (next, requests) = client.into_split();
                    *live.requests.lock().await = requests;
                    frames = next;
                    continue;
                }
                Err(_) => break,
            }
        };
        heard = true;
        let frame = match inbound {
            orrery_transport::reply::Inbound::Frame(frame) => frame,
            orrery_transport::reply::Inbound::Reply(reply) => {
                answered(&live, &reply);
                continue;
            }
        };
        last = last.max(frame.seq);
        // The commands the screen offers, from the past frames too: the
        // snapshot that names them came at attach.
        if let Some(listed) = commands_in(&mut doc, &frame.event) {
            offer(&live, &skills, &listed);
        }
        // The context meter, live, whatever ran: Zed's ring follows it.
        if frame.seq == 0 || frame.seq > held {
            if let Some(update) = usage_in(&doc, &mut meter) {
                live.update(SessionUpdate::UsageUpdate(update));
            }
        }
        // What the ring held at attach is the past: a new session's welcome,
        // or what `session/load` already sent from the store.
        if frame.seq != 0 && frame.seq <= held {
            continue;
        }
        for step in mapper.map(&frame.event) {
            match step {
                Step::Update(update) => live.update(update),
                Step::Started(run) => {
                    let mut next = live.next_run.lock().expect("next run");
                    if *next {
                        *next = false;
                        *live.ours.lock().expect("ours") = Some(run.clone());
                    }
                    *live.run.lock().expect("run") = Some(run);
                }
                Step::Ended(run, ended) => {
                    let current = live.run.lock().expect("run").take();
                    let Some(run) = run.or(current) else { continue };
                    let mut ours = live.ours.lock().expect("ours");
                    if ours.as_deref() == Some(run.as_str()) {
                        *ours = None;
                        live.end(&ended);
                    } else {
                        let mut kept = live.ended.lock().expect("ended");
                        if kept.len() == 8 {
                            kept.pop_front();
                        }
                        kept.push_back((run, ended));
                    }
                }
                Step::Consent {
                    prompt,
                    call,
                    deadline_ms,
                } => {
                    let live = Arc::clone(&live);
                    tokio::spawn(async move { consent(&live, prompt, call, deadline_ms).await });
                }
            }
        }
    }
    server.sessions.lock().expect("sessions").remove(&live.id);
    for tx in live.waiting.lock().expect("waiting").drain(..) {
        let _ = tx.send(Ended::Failed("the session closed".to_owned(), None));
    }
}

/// How long a command may take to start a run before its prompt ends with
/// nothing more to say: a command that only changes something starts none.
const COMMAND_SETTLES: std::time::Duration = std::time::Duration::from_secs(1);

/// The reply to a prompt's `turn.submit`: the run it went into, or why not.
/// The reply to its `command`: refused, or taken (and then a run starts, or
/// the prompt ends once it has had time to).
fn answered(live: &Arc<Live>, reply: &orrery_transport::reply::Reply) {
    {
        let mut commanded = live.commanded.lock().expect("commanded");
        if commanded.is_some() && *commanded == reply.req_id {
            *commanded = None;
            if !reply.ok {
                *live.next_run.lock().expect("next run") = false;
                let why = reply
                    .error
                    .clone()
                    .unwrap_or_else(|| "the session refused the command".to_owned());
                live.end(&Ended::Failed(why, None));
                return;
            }
            let live = Arc::clone(live);
            tokio::spawn(async move {
                tokio::time::sleep(COMMAND_SETTLES).await;
                let started =
                    !std::mem::replace(&mut *live.next_run.lock().expect("next run"), false);
                if !started {
                    live.end(&Ended::Stop(StopReason::EndTurn));
                }
            });
            return;
        }
    }
    let mut submitted = live.submitted.lock().expect("submitted");
    if submitted.is_none() || *submitted != reply.req_id {
        return;
    }
    *submitted = None;
    if reply.ok {
        let turn = reply
            .value
            .as_ref()
            .and_then(|v| v["turn"].as_str())
            .map(str::to_owned);
        let done = turn.as_ref().and_then(|t| {
            let kept = live.ended.lock().expect("ended");
            kept.iter()
                .find(|(run, _)| run == t)
                .map(|(_, e)| e.clone())
        });
        match done {
            Some(ended) => live.end(&ended),
            None => *live.ours.lock().expect("ours") = turn,
        }
        return;
    }
    let why = reply
        .error
        .clone()
        .unwrap_or_else(|| "the session refused the prompt".to_owned());
    live.end(&Ended::Failed(why, None));
}

/// Pass a consent prompt to the editor, and its answer back.
async fn consent(
    live: &Live,
    prompt: Value,
    call: Option<(String, String)>,
    deadline_ms: Option<u64>,
) {
    let Ok(prompt_id) = serde_json::from_value(prompt["id"].clone()) else {
        return;
    };
    let reason = prompt["reason"]
        .as_str()
        .unwrap_or("Orrery asks before it goes on")
        .to_owned();
    // Asked for a call already on screen: its card keeps its own title
    // (`write docs/notes.md`), and the rule's reason is what it shows.
    let (call_id, fields) = match call {
        Some((id, title)) => (id, ToolCallUpdateFields::new().title(title)),
        None => (
            format!("consent:{}", prompt["id"].as_str().unwrap_or("?")),
            ToolCallUpdateFields::new().title(reason.clone()),
        ),
    };
    let mut content = vec![ToolCallContent::Content(Content::new(ContentBlock::from(
        reason,
    )))];
    if let Some(shown) = surface_content(&prompt["surface"]) {
        content.push(shown);
    }
    let fields = fields.content(content);
    let sent = live.editor.send_request(RequestPermissionRequest::new(
        live.id.clone(),
        ToolCallUpdate::new(call_id, fields),
        permission_options(),
    ));
    let withdraw = sent.cancellation_handle();
    // Past Orrery's deadline its own default has answered: the editor's card
    // is withdrawn (`$/cancel_request`), so no stale question stays open.
    let deadline = std::time::Duration::from_millis(deadline_ms.unwrap_or(60_000));
    let asked = match tokio::time::timeout(deadline, sent.block_task()).await {
        Ok(asked) => asked,
        Err(_) => {
            let _ = withdraw.cancel();
            return;
        }
    };
    let answer = answer_of(&asked);
    let _ = live
        .send(&orrery_proto::Request::ConsentAnswer {
            id: orrery_proto::ReqId::new(),
            prompt: prompt_id,
            answer,
        })
        .await;
}

/// Orrery's four answers (decision 0125 §3).
fn permission_options() -> Vec<PermissionOption> {
    vec![
        PermissionOption::new("allow-once", "Allow once", PermissionOptionKind::AllowOnce),
        PermissionOption::new(
            "allow-always",
            "Allow always",
            PermissionOptionKind::AllowAlways,
        ),
        PermissionOption::new("deny", "Refuse", PermissionOptionKind::RejectOnce),
        PermissionOption::new(
            "deny-always",
            "Refuse always",
            PermissionOptionKind::RejectAlways,
        ),
    ]
}

/// The editor's answer as Orrery's; anything but a selection refuses once.
fn answer_of(
    asked: &Result<RequestPermissionResponse, AcpError>,
) -> orrery_proto::ConsentAnswerKind {
    use orrery_proto::ConsentAnswerKind as A;
    let chosen = match asked.as_ref().map(|r| &r.outcome) {
        Ok(RequestPermissionOutcome::Selected(s)) => s.option_id.to_string(),
        _ => String::new(),
    };
    match chosen.as_str() {
        "allow-once" => A::AllowOnce,
        "allow-always" => A::AllowAlways,
        "deny-always" => A::DenyAlways,
        _ => A::Deny,
    }
}

/// One of the harness's commands that `orrery acp` answers itself
/// (`/model`, `/providers`, `/extensions`), with the editor's forms; `None`
/// for anything else, which goes to the session.
async fn editor_command(
    server: &Server,
    live: &Live,
    id: &str,
    blocks: &[ContentBlock],
) -> Option<PromptResponse> {
    use crate::cmd::acp_commands as ac;
    let [ContentBlock::Text(text)] = blocks else {
        return None;
    };
    let line = text.text.trim().strip_prefix('/')?;
    let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !ac::is_ours(name) {
        return None;
    }
    let picker = server.picker(id).ok()?;
    let forms = server.forms.load(std::sync::atomic::Ordering::SeqCst);
    let words: Vec<&str> = rest.split_whitespace().collect();
    let config = orrery_config::layer::user_dir().map(|d| d.join(orrery_config::CONFIG_FILE));
    let said = match (name, words.as_slice()) {
        ("model", []) if forms => pick_model(live, &picker).await,
        ("model", []) => "Pick a model with the model menu by the send button.".to_owned(),
        ("model", [value]) => match picker.choose(value) {
            Ok(()) => format!("The next message goes to `{value}`."),
            Err((_, why)) => why,
        },
        ("providers", []) if forms => set_up_provider(live, &picker).await,
        ("providers", ["add", kind, pairs @ ..]) => {
            let mut args = vec!["providers".to_owned(), "add".to_owned(), (*kind).to_owned()];
            let mut refused = None;
            for pair in pairs {
                match pair.split_once('=') {
                    Some((k, v)) if ac::secret_typed(k, v) => {
                        refused = Some(format!("`{k}` takes a reference here, such as `{k}=$MY_KEY`; or use `/providers` alone, whose form keeps the key out of this chat."));
                    }
                    Some(("id", v)) => args.extend(["--name".to_owned(), v.to_owned()]),
                    Some((k, v)) => args.extend(["--set".to_owned(), format!("{k}={v}")]),
                    None => refused = Some(format!("`{pair}` is not `key=value`")),
                }
            }
            match refused {
                Some(why) => why,
                None => run_orrery(&picker, &args, None).await,
            }
        }
        ("providers", ["set", pid, key, value @ ..]) if !value.is_empty() => {
            let value = value.join(" ");
            if ac::secret_typed(key, &value) {
                "A key typed here stays in the editor's history: use `/providers` alone, whose form keeps it out of this chat, or a reference such as `$MY_KEY`.".to_owned()
            } else {
                let args = ["config", "set", "--layer", "user", &format!("providers.{pid}.{key}"), &value]
                    .map(str::to_owned);
                run_orrery(&picker, &args, None).await
            }
        }
        ("providers", _) => "Use `/providers`, `/providers add <kind> [key=value…]` or `/providers set <id> <key> <value>`.".to_owned(),
        ("extensions", []) => {
            let attached: Vec<(String, String)> = picker
                .switcher
                .harness()
                .extension_rows()
                .into_iter()
                .map(|r| (r.id.to_string(), r.state))
                .collect();
            let catalog = picker.catalog.lock().expect("catalog").clone();
            match ac::install_form(&catalog) {
                // With a form, the thread says only what it installed.
                Some(form) if forms => {
                    let chosen: Vec<String> = ask_form(live, "Install extensions", form)
                        .await
                        .and_then(|c| c.get("ids").cloned())
                        .map(|ids| ids.lines().map(str::to_owned).collect())
                        .unwrap_or_default();
                    install(&server.live(id).ok()?, &picker, forms, &chosen).await
                }
                None if forms => "Every extension on the list is installed.".to_owned(),
                _ => ac::installed_text(&catalog, &attached),
            }
        }
        ("extensions", ["install", ids @ ..]) if !ids.is_empty() => {
            let ids: Vec<String> = ids.iter().map(|i| (*i).to_owned()).collect();
            install(&server.live(id).ok()?, &picker, forms, &ids).await
        }
        ("extensions", [verb @ ("enable" | "disable"), ext]) => {
            ac::turn(config.as_deref(), ext, *verb == "enable")
        }
        _ => "Use `/extensions`, `/extensions install <id> [<id>…]`, `/extensions enable <id>` or `/extensions disable <id>`.".to_owned(),
    };
    live.update(SessionUpdate::AgentMessageChunk(text_block(format!(
        "

{said}"
    ))));
    picker.refresh();
    live.update(SessionUpdate::ConfigOptionUpdate(ConfigOptionUpdate::new(
        picker.options().await,
    )));
    Some(PromptResponse::new(StopReason::EndTurn))
}

/// Ask the editor `schema` as a form: the answers, by field, when accepted.
async fn ask_form(
    live: &Live,
    message: &str,
    schema: agent_client_protocol::v1::schema::ElicitationSchema,
) -> Option<HashMap<String, String>> {
    use agent_client_protocol::v1::schema::{
        CreateElicitationRequest, ElicitationAction, ElicitationContentValue, ElicitationFormMode,
        ElicitationScope, ElicitationSessionScope,
    };
    let asked = live
        .editor
        .send_request(CreateElicitationRequest::new(
            ElicitationFormMode::new(
                ElicitationScope::Session(ElicitationSessionScope::new(live.id.clone())),
                schema,
            ),
            message,
        ))
        .block_task()
        .await
        .ok()?;
    let ElicitationAction::Accept(accepted) = asked.action else {
        return None;
    };
    Some(
        accepted
            .content
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(k, v)| match v {
                ElicitationContentValue::String(s) => Some((k, s)),
                ElicitationContentValue::Integer(n) => Some((k, n.to_string())),
                ElicitationContentValue::Number(n) => Some((k, n.to_string())),
                ElicitationContentValue::Boolean(b) => Some((k, b.to_string())),
                // A multi-select, one value per line.
                ElicitationContentValue::StringArray(v) => Some((k, v.join("\n"))),
                _ => None,
            })
            .collect(),
    )
}

/// `/model` with a form: every model the providers serve.
async fn pick_model(live: &Live, picker: &Picker) -> String {
    use agent_client_protocol::v1::schema::{
        ElicitationSchema, EnumOption, SessionConfigKind, SessionConfigSelectOptions,
        StringPropertySchema,
    };
    let options = picker.options().await;
    let Some(SessionConfigKind::Select(select)) = options.first().map(|o| &o.kind) else {
        return "No model is set up: `/providers` sets one up.".to_owned();
    };
    let SessionConfigSelectOptions::Ungrouped(models) = &select.options else {
        return "No model is set up: `/providers` sets one up.".to_owned();
    };
    let choices: Vec<EnumOption> = models
        .iter()
        .map(|m| EnumOption::new(m.value.to_string(), m.name.clone()))
        .collect();
    let schema = ElicitationSchema::new().property(
        "model",
        StringPropertySchema::new()
            .title("Model")
            .default_value(select.current_value.to_string())
            .one_of(choices),
        true,
    );
    match ask_form(live, "Pick the model the next message goes to", schema)
        .await
        .and_then(|a| a.get("model").cloned())
    {
        Some(value) => match picker.choose(&value) {
            Ok(()) => format!("The next message goes to `{value}`; saved as `/model` saves it."),
            Err((_, why)) => why,
        },
        None => "No model was picked.".to_owned(),
    }
}

/// `/providers` with a form: a provider, its key, its model, then
/// `orrery providers add`, the key on stdin.
async fn set_up_provider(live: &Live, picker: &Picker) -> String {
    let catalog = picker.catalog.lock().expect("catalog").clone();
    let Some(form) = crate::cmd::acp_commands::provider_form(&catalog) else {
        return "No provider extension is installed: pick one in the Extensions menu by the model (Anthropic, OpenAI, Ollama…), then `/providers` again.".to_owned();
    };
    let Some(answer) = ask_form(live, "Set up a provider", form).await else {
        return "No provider was set up.".to_owned();
    };
    let Some(kind) = answer.get("kind").cloned() else {
        return "No provider was picked.".to_owned();
    };
    let mut said = String::new();
    let (args, stdin) = crate::cmd::acp_commands::provider_args(
        &kind,
        answer.get("apiKey").map(String::as_str),
        answer.get("model").map(String::as_str),
    );
    said.push_str(&run_orrery(picker, &args, stdin).await);
    said
}

/// `orrery install <id> --yes`, then the list again.
async fn install(live: &Arc<Live>, picker: &Arc<Picker>, forms: bool, ids: &[String]) -> String {
    use crate::ext_view::act;
    if ids.is_empty() {
        return "Nothing installed.".to_owned();
    }
    let cwd = picker.cwd.clone();
    let resolved = match orrery_config::resolve(&orrery_config::StartupCtx::new(
        orrery_config::ConfigPaths::for_workspace(&cwd),
    )) {
        Ok(resolved) => resolved,
        Err(e) => return format!("{e}: `orrery config doctor` names the fix."),
    };
    let Some(user_dir) = orrery_config::layer::user_dir() else {
        return "No home directory, so there is no user layer to install into: `orrery install <id> --to workspace` in a terminal.".to_owned();
    };
    // The TUI's `/extensions` batch (decision 0107 §4 §5), not a copy of it.
    let env = act::Env::of(user_dir, cwd, Some(&resolved));
    let what = act::Act {
        what: act::Do::Install,
        ids: ids.to_vec(),
    };
    let status = orrery_harness::status::aggregate([picker.switcher.harness().extension_rows()]);
    let names: HashMap<String, String> = picker
        .catalog
        .lock()
        .expect("catalog")
        .iter()
        .map(|e| (e.id.clone(), e.name.clone()))
        .collect();
    let (live2, names2, handle) = (
        Arc::clone(live),
        names.clone(),
        tokio::runtime::Handle::current(),
    );
    let done = tokio::task::spawn_blocking(move || {
        let mut loaded = match crate::ext_view::list_url() {
            Ok(url) => orrery_registry::browse::load(
                &crate::cmd::install::Https,
                &url,
                &crate::ext_view::list_cache(&env.state),
            ),
            Err(_) => orrery_registry::browse::Loaded::default(),
        };
        loaded.list = orrery_registry::local::overlay(loaded.list.take(), &env.sources);
        let browse = crate::ext_view::Browse {
            loaded,
            ..crate::ext_view::Browse::default()
        };
        let rows = crate::ext_view::list_rows(&status, &[], &browse);
        let cards = Mutex::new(HashMap::<String, (&str, &str)>::new());
        let publish = |batch: &act::Batch| {
            for item in &batch.items {
                install_card(&live2, &cards, &names2, item);
            }
        };
        let consent = |asks: &[act::Ask]| {
            if !forms {
                return Err("this editor draws no forms, so nobody can be asked: `orrery install <id>` in a terminal".to_owned());
            }
            Ok(handle.block_on(consent_form(&live2, &names2, asks)))
        };
        act::run(&env, &what, &rows, consent, &publish)
    })
    .await
    .unwrap_or_default();
    reload_catalog(picker).await;
    crate::cmd::acp_commands::install_report(&done.items, |id| {
        names.get(id).cloned().unwrap_or_else(|| id.to_owned())
    })
}

/// One extension's card while it installs: where it is, then done or its fix.
fn install_card(
    live: &Live,
    cards: &Mutex<HashMap<String, (&'static str, &'static str)>>,
    names: &HashMap<String, String>,
    item: &crate::ext_view::act::Item,
) {
    let id = format!("install-{}", item.id);
    let now = (item.step, item.state);
    let before = cards.lock().expect("cards").insert(item.id.clone(), now);
    if before == Some(now) {
        return;
    }
    let (status, text) = match item.state {
        "done" => (ToolCallStatus::Completed, "Installed".to_owned()),
        "failed" => (
            ToolCallStatus::Failed,
            item.fix.clone().unwrap_or_else(|| "failed".to_owned()),
        ),
        _ => (
            ToolCallStatus::InProgress,
            match item.step {
                "download" => "Fetching…",
                "verify" => "Verifying the package…",
                "consent" => "Waiting for your answer…",
                _ => "Installing…",
            }
            .to_owned(),
        ),
    };
    let content = vec![ToolCallContent::Content(Content::new(ContentBlock::from(
        text,
    )))];
    if before.is_none() {
        let name = names.get(&item.id).unwrap_or(&item.id);
        live.update(SessionUpdate::ToolCall(
            ToolCall::new(id, format!("Install {name}"))
                .kind(ToolKind::Fetch)
                .status(status)
                .content(content),
        ));
    } else {
        live.update(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            id,
            ToolCallUpdateFields::new().status(status).content(content),
        )));
    }
}

/// The batch's one consent, as a form: each fetched extension ticked, what it
/// asks for under its name. Unticked or cancelled is declined, as in the TUI.
async fn consent_form(
    live: &Live,
    names: &HashMap<String, String>,
    asks: &[crate::ext_view::act::Ask],
) -> Vec<String> {
    use agent_client_protocol::v1::schema::{
        ElicitationSchema, EnumOption, MultiSelectPropertySchema,
    };
    let options: Vec<EnumOption> = asks
        .iter()
        .map(|a| {
            let name = names.get(&a.id).unwrap_or(&a.id);
            let grants = if a.grants.is_empty() {
                "nothing".to_owned()
            } else {
                a.grants.join(" · ")
            };
            EnumOption::new(a.id.clone(), format!("{name} {}", a.version))
                .description(format!("Asks for: {grants}"))
        })
        .collect();
    let schema = ElicitationSchema::new().property(
        "keep",
        MultiSelectPropertySchema::titled(options)
            .title("Install")
            .default_value(asks.iter().map(|a| a.id.clone()).collect::<Vec<_>>()),
        true,
    );
    let question = crate::ext_view::act::consent_text(asks);
    // Its question, up to the "?"; each one's asks are under its name.
    let question = match question.find('?') {
        Some(end) => &question[..=end],
        None => question.as_str(),
    };
    ask_form(live, question, schema)
        .await
        .and_then(|a| a.get("keep").cloned())
        .map(|ids| ids.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// Read the list again, for the Extensions menu: what is installed changed.
async fn reload_catalog(picker: &Picker) {
    let cwd = picker.cwd.clone();
    let catalog = tokio::task::spawn_blocking(move || {
        let (_, printed) = crate::cmd::acp_commands::orrery(
            &[
                "ext",
                "browse",
                "--json",
                "--workspace",
                &cwd.display().to_string(),
            ]
            .map(str::to_owned),
            None,
            &cwd,
        );
        crate::cmd::acp_commands::catalog_of(&printed)
    })
    .await
    .unwrap_or_default();
    *picker.catalog.lock().expect("catalog") = catalog;
}

/// Run `orrery <args>` off the runtime: whether it worked, and what it printed.
async fn orrery_output(picker: &Picker, args: &[String], stdin: Option<String>) -> (bool, String) {
    let (args, cwd) = (args.to_vec(), picker.cwd.clone());
    tokio::task::spawn_blocking(move || {
        crate::cmd::acp_commands::orrery(&args, stdin.as_deref(), &cwd)
    })
    .await
    .unwrap_or((false, "it did not finish".to_owned()))
}

/// Run `orrery <args>` off the runtime: what it printed, as a code block.
async fn run_orrery(picker: &Picker, args: &[String], stdin: Option<String>) -> String {
    let shown = format!("orrery {}", args.join(" "));
    let (ok, printed) = orrery_output(picker, args, stdin).await;
    format!(
        "`{shown}` {}:\n```\n{printed}\n```",
        if ok { "done" } else { "failed" }
    )
}

/// Submit the prompt and wait for its run to end.
async fn prompt(
    live: &Live,
    blocks: &[ContentBlock],
    skills: &[String],
) -> Result<PromptResponse, Failure> {
    let input = input_of(blocks).map_err(|e| (INVALID_PARAMS, e))?;
    let session = live
        .id
        .parse()
        .map_err(|_| (INTERNAL, format!("`{}` is not a session id", live.id)))?;
    let (tx, rx) = oneshot::channel();
    live.waiting.lock().expect("waiting").push(tx);
    let id = orrery_proto::ReqId::new();
    let command = input
        .text
        .strip_prefix('/')
        .map(|line| line.split_once(char::is_whitespace).unwrap_or((line, "")))
        .filter(|(name, _)| {
            live.commands
                .lock()
                .expect("commands")
                .iter()
                .any(|c| c == name)
        });
    if let Some((name, rest)) = command {
        // A skill typed by its name runs as the session's `skill:<name>`.
        let name = if skills.iter().any(|s| s == name) {
            format!("skill:{name}")
        } else {
            name.to_owned()
        };
        let name = name.as_str();
        // A skill or a prompt runs as a command; its run is the next to start.
        *live.next_run.lock().expect("next run") = true;
        *live.commanded.lock().expect("commanded") = Some(id.to_string());
        live.send(&orrery_proto::Request::Command {
            id,
            session,
            name: name.to_owned(),
            args: Some(json!({ "arg": rest.trim() })),
        })
        .await?;
    } else {
        *live.submitted.lock().expect("submitted") = Some(id.to_string());
        live.send(&orrery_proto::Request::TurnSubmit { id, session, input })
            .await?;
    }
    match rx.await {
        Ok(Ended::Stop(reason)) => Ok(PromptResponse::new(reason)),
        Ok(Ended::Failed(message, code)) => Err((
            INTERNAL,
            match code {
                Some(code) => format!("{message} ({code})"),
                None => message,
            },
        )),
        Err(_) => Err((INTERNAL, "the session closed".to_owned())),
    }
}

/// ACP content blocks as what a person typed and attached.
pub(crate) fn input_of(blocks: &[ContentBlock]) -> Result<orrery_proto::UserInput, String> {
    let mut text = String::new();
    let mut parts = Vec::new();
    let mut push = |s: &str| {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(s);
    };
    for block in blocks {
        match block {
            ContentBlock::Text(t) => push(&t.text),
            // A file named, not sent: the model reads it with its own tools.
            ContentBlock::ResourceLink(link) => push(&format!("@{}", path_of_uri(&link.uri))),
            ContentBlock::Resource(r) => match &r.resource {
                EmbeddedResourceResource::TextResourceContents(t) => {
                    push(&format!("{}:\n```\n{}\n```", path_of_uri(&t.uri), t.text));
                }
                EmbeddedResourceResource::BlobResourceContents(b) => {
                    return Err(format!(
                        "`{}` is binary: attach it as an image or name it",
                        path_of_uri(&b.uri)
                    ));
                }
                _ => return Err("an embedded resource of an unknown kind".to_owned()),
            },
            ContentBlock::Image(image) => {
                let part = serde_json::from_value(json!({
                    "type": "image",
                    "source": { "type": "data", "value": image.data, "mimeType": image.mime_type },
                }))
                .map_err(|e| format!("an image block: {e}"))?;
                parts.push(part);
            }
            ContentBlock::Audio(_) => return Err("an `audio` block is not offered".to_owned()),
            _ => return Err("a block of an unknown kind is not offered".to_owned()),
        }
    }
    Ok(orrery_proto::UserInput {
        text,
        parts,
        ..orrery_proto::UserInput::default()
    })
}

fn path_of_uri(uri: &str) -> String {
    uri.strip_prefix("file://").unwrap_or(uri).to_owned()
}

/// The commands the screen offers, when `event` changed them: ACP's
/// `availableCommands`. Orrery's own screens (`/model`, `/providers`…) ask
/// on a screen an editor does not draw, so only what runs as a turn is
/// offered: skills, MCP prompts, extensions' and an agent's commands.
fn commands_in(doc: &mut Value, event: &AguiEvent) -> Option<Vec<AvailableCommand>> {
    let before = doc["ui"]["nodes"]["input"]["commands"].clone();
    match event {
        AguiEvent::StateSnapshot { snapshot } => {
            doc["ui"] = snapshot.get(map::UI_KEY).cloned().unwrap_or(Value::Null);
        }
        AguiEvent::StateDelta { delta } => {
            for op in delta {
                let path = serde_json::to_value(op).ok()?["path"].as_str()?.to_owned();
                if let Some(pointer) = path.strip_prefix(map::UI_ROOT) {
                    let _ = orrery_agui::apply_patch(&mut doc["ui"], op, pointer);
                }
            }
        }
        _ => return None,
    }
    let now = &doc["ui"]["nodes"]["input"]["commands"];
    if *now == before {
        return None;
    }
    let builtin = crate::flows::CommandRegistry::builtin();
    Some(
        now.as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                let name = c["name"].as_str()?.strip_prefix('/')?;
                // `/mods:create` is built in, but it runs as a turn (the
                // `create-mod` skill), which an editor can show.
                let offered = name == "mods:create" || builtin.find(name).is_none();
                (offered && !crate::control::opens_a_screen(name)).then(|| {
                    let command =
                        AvailableCommand::new(name, c["summary"].as_str().unwrap_or_default());
                    match c["args"].as_str().filter(|a| !a.is_empty()) {
                        Some(hint) => command.input(AvailableCommandInput::Unstructured(
                            UnstructuredCommandInput::new(hint),
                        )),
                        None => command,
                    }
                })
            })
            .collect(),
    )
}

/// What one frame becomes.
// A few per frame, each moved once: boxing the update buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, PartialEq)]
enum Step {
    Update(SessionUpdate),
    Started(String),
    /// A run ended: its id when the frame names it.
    Ended(Option<String>, Ended),
    /// Consent asked while a call runs: its id and its title so far.
    Consent {
        prompt: Value,
        call: Option<(String, String)>,
        /// How long the person has, before Orrery's own default applies.
        deadline_ms: Option<u64>,
    },
}

fn text_block(text: impl Into<String>) -> ContentChunk {
    ContentChunk::new(ContentBlock::from(text.into()))
}

/// Frames to ACP, with what it must remember between them.
#[derive(Default)]
struct Mapper {
    /// Sending what a session already holds (`session/load`).
    replaying: bool,
    /// Each open call: its name and its arguments so far.
    calls: Vec<(String, String, String)>,
    /// Each inline surface's text as last sent, by owner and id: a mod placed
    /// again with the same text (every pass re-places it) is not repeated.
    inline: HashMap<(String, String), String>,
}

impl Mapper {
    fn new(replaying: bool) -> Self {
        Self {
            replaying,
            ..Self::default()
        }
    }

    fn call(&mut self, id: &str) -> Option<&mut (String, String, String)> {
        self.calls.iter_mut().find(|c| c.0 == id)
    }

    fn map(&mut self, event: &AguiEvent) -> Vec<Step> {
        match event {
            AguiEvent::RunStarted { run_id, .. } => vec![Step::Started(run_id.clone())],
            AguiEvent::TextMessageContent { delta, .. } => {
                vec![Step::Update(SessionUpdate::AgentMessageChunk(text_block(
                    delta.as_str(),
                )))]
            }
            AguiEvent::ReasoningMessageContent { delta, .. } => {
                vec![Step::Update(SessionUpdate::AgentThoughtChunk(text_block(
                    delta.as_str(),
                )))]
            }
            AguiEvent::ToolCallStart {
                tool_call_id,
                tool_call_name,
                ..
            } => {
                self.calls
                    .push((tool_call_id.clone(), tool_call_name.clone(), String::new()));
                vec![Step::Update(SessionUpdate::ToolCall(
                    ToolCall::new(tool_call_id.clone(), short_name(tool_call_name))
                        .kind(kind_of(tool_call_name))
                        .status(ToolCallStatus::InProgress),
                ))]
            }
            AguiEvent::ToolCallArgs {
                tool_call_id,
                delta,
            } => {
                if let Some(call) = self.call(tool_call_id) {
                    call.2.push_str(delta);
                }
                Vec::new()
            }
            AguiEvent::ToolCallEnd { tool_call_id } => {
                let Some((_, name, args)) = self.call(tool_call_id).cloned() else {
                    return Vec::new();
                };
                let input: Value = serde_json::from_str(&args).unwrap_or(Value::Null);
                let mut fields = ToolCallUpdateFields::new()
                    .title(title_of(&name, &input))
                    .raw_input(input.clone());
                if let Some(path) = path_in(&input) {
                    fields = fields.locations(vec![ToolCallLocation::new(path)]);
                }
                vec![Step::Update(SessionUpdate::ToolCallUpdate(
                    ToolCallUpdate::new(tool_call_id.clone(), fields),
                ))]
            }
            AguiEvent::ToolCallResult {
                tool_call_id,
                content,
                outcome,
                ..
            } => {
                self.calls.retain(|c| &c.0 != tool_call_id);
                let failed = !matches!(
                    outcome.as_ref().and_then(|o| o["t"].as_str()),
                    None | Some("ok" | "truncated")
                );
                let body = outcome
                    .as_ref()
                    .and_then(|o| surface_content(&o["surface"]))
                    .unwrap_or_else(|| {
                        ToolCallContent::Content(Content::new(ContentBlock::from(content.clone())))
                    });
                vec![Step::Update(SessionUpdate::ToolCallUpdate(
                    ToolCallUpdate::new(
                        tool_call_id.clone(),
                        ToolCallUpdateFields::new()
                            .status(if failed {
                                ToolCallStatus::Failed
                            } else {
                                ToolCallStatus::Completed
                            })
                            .content(vec![body]),
                    ),
                ))]
            }
            AguiEvent::RunFinished {
                run_id, outcome, ..
            } => {
                // Its usage goes out from the footer's meter (`usage_in`):
                // a run's own counts carry no window.
                let mut out = Vec::new();
                let cancelled = outcome.as_ref().is_some_and(|o| o["type"] == "cancelled");
                out.push(Step::Ended(
                    Some(run_id.clone()),
                    Ended::Stop(if cancelled {
                        StopReason::Cancelled
                    } else {
                        StopReason::EndTurn
                    }),
                ));
                out
            }
            AguiEvent::RunError { message, code, .. } => {
                // A turn cut short at the output limit, or declined, ends in
                // ACP's own words: the editor keeps what was said and shows why.
                let ended = match code.as_deref() {
                    Some("turn:max-tokens") => Ended::Stop(StopReason::MaxTokens),
                    Some("turn:refusal") => Ended::Stop(StopReason::Refusal),
                    _ => Ended::Failed(message.clone(), code.clone()),
                };
                vec![Step::Ended(None, ended)]
            }
            AguiEvent::Custom { name, value } => self.custom(name, value),
            _ => Vec::new(),
        }
    }

    fn custom(&mut self, name: &str, value: &Value) -> Vec<Step> {
        match name {
            map::CONSENT_REQUEST => vec![Step::Consent {
                prompt: value["prompt"].clone(),
                deadline_ms: value["deadline_ms"].as_u64().filter(|ms| *ms > 0),
                // Asked while a call runs: the prompt is that call's.
                call: self.calls.last().map(|(id, name, args)| {
                    let input: Value = serde_json::from_str(args).unwrap_or(Value::Null);
                    (id.clone(), title_of(name, &input))
                }),
            }],
            map::USER_MESSAGE if self.replaying => {
                vec![Step::Update(SessionUpdate::UserMessageChunk(text_block(
                    value["content"].as_str().unwrap_or_default(),
                )))]
            }
            map::PLACED => {
                let key = (
                    value["owner"].as_str().unwrap_or_default().to_owned(),
                    value["id"].as_str().unwrap_or_default().to_owned(),
                );
                let text = value["text"].as_str().unwrap_or_default();
                if value["placement"] == "inline"
                    && self.inline.get(&key).is_some_and(|t| t == text)
                {
                    return Vec::new();
                }
                let out: Vec<Step> = placed(value).into_iter().map(Step::Update).collect();
                if value["placement"] == "inline" && !out.is_empty() {
                    self.inline.insert(key, text.to_owned());
                }
                out
            }
            map::UNPLACED => {
                self.inline.remove(&(
                    value["owner"].as_str().unwrap_or_default().to_owned(),
                    value["id"].as_str().unwrap_or_default().to_owned(),
                ));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

/// A placed surface: a task list as the plan; anything else in the thread as
/// its text form (decision 0125 §6). Panes and the band are not sent.
fn placed(value: &Value) -> Option<SessionUpdate> {
    let surface = &value["surface"];
    if surface["kind"]["t"] == "task" {
        let entries: Vec<PlanEntry> = surface["kind"]["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| {
                PlanEntry::new(
                    item["label"]
                        .as_str()
                        .or(item["text"].as_str())
                        .unwrap_or_default(),
                    PlanEntryPriority::Medium,
                    match item["state"].as_str().or(item["status"].as_str()) {
                        Some("done" | "completed") => PlanEntryStatus::Completed,
                        Some("active" | "running" | "in_progress" | "doing") => {
                            PlanEntryStatus::InProgress
                        }
                        _ => PlanEntryStatus::Pending,
                    },
                )
            })
            .collect();
        return Some(SessionUpdate::Plan(Plan::new(entries)));
    }
    // Only what sits in the thread: panes, the band, the footer, hidden
    // surfaces and lines attached under a tool or a message stay Orrery's.
    if value["placement"].as_str().is_some_and(|p| p != "inline") {
        return None;
    }
    let text = value["text"].as_str().filter(|t| !t.trim().is_empty())?;
    // A paragraph of its own: one newline would join the answer's last list item.
    Some(SessionUpdate::AgentMessageChunk(text_block(format!(
        "\n\n{text}\n\n"
    ))))
}

/// A diff surface as ACP's `diff`, from its hunks; anything else as its text.
fn surface_content(surface: &Value) -> Option<ToolCallContent> {
    if surface.is_null() {
        return None;
    }
    if surface["kind"]["t"] == "diff" {
        let (mut old, mut new) = (String::new(), String::new());
        for hunk in surface["kind"]["hunks"].as_array().into_iter().flatten() {
            for line in hunk["lines"].as_array().into_iter().flatten() {
                let text = line["text"].as_str().unwrap_or_default();
                match line["kind"].as_str() {
                    Some("add" | "added") => new.push_str(&format!("{text}\n")),
                    Some("remove" | "removed" | "del" | "deleted") => {
                        old.push_str(&format!("{text}\n"))
                    }
                    _ => {
                        old.push_str(&format!("{text}\n"));
                        new.push_str(&format!("{text}\n"));
                    }
                }
            }
        }
        let path = PathBuf::from(surface["kind"]["path"].as_str().unwrap_or_default());
        return Some(ToolCallContent::Diff(
            Diff::new(path, new).old_text((!old.is_empty()).then_some(old)),
        ));
    }
    let parsed: orrery_proto::Surface = serde_json::from_value(surface.clone()).ok()?;
    let text = orrery_proto::surface::text_form(&parsed);
    (!text.trim().is_empty())
        .then(|| ToolCallContent::Content(Content::new(ContentBlock::from(text))))
}

/// The footer's context meter and the session's spend, as ACP's
/// `usage_update`, when either changed since `last`: what Orrery's own
/// footer shows, the prompt the last pass sent against the model's window.
fn usage_in(doc: &Value, last: &mut Option<(u64, u64, Option<u64>)>) -> Option<UsageUpdate> {
    let footer = &doc["ui"]["nodes"]["footer"];
    let context = &footer["context"];
    let (used, limit) = (context["used"].as_u64()?, context["limit"].as_u64()?);
    let micro = footer["micro_usd"].as_u64();
    if *last == Some((used, limit, micro)) {
        return None;
    }
    *last = Some((used, limit, micro));
    let update = UsageUpdate::new(used, limit);
    Some(match micro {
        Some(micro) => {
            #[allow(clippy::cast_precision_loss)]
            let amount = micro as f64 / 1_000_000.0;
            update.cost(Cost::new(amount, "USD"))
        }
        None => update,
    })
}

/// `builtin.read` → `read`.
fn short_name(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// ACP's tool kinds, from the name a tool is known by.
fn kind_of(name: &str) -> ToolKind {
    match short_name(name) {
        "read" | "read_file" | "view" | "ls" | "list" => ToolKind::Read,
        "write" | "edit" | "write_file" | "apply_patch" | "patch" | "multi_edit" => ToolKind::Edit,
        "delete" | "rm" => ToolKind::Delete,
        "move" | "mv" | "rename" => ToolKind::Move,
        "grep" | "glob" | "search" | "find" => ToolKind::Search,
        "bash" | "shell" | "exec" | "run" | "command" => ToolKind::Execute,
        "fetch" | "web_fetch" | "http" => ToolKind::Fetch,
        "think" => ToolKind::Think,
        _ => ToolKind::Other,
    }
}

/// `read src/lib.rs`, `bash cargo test`: the name and what it acts on.
fn title_of(name: &str, input: &Value) -> String {
    let short = short_name(name);
    let what = path_in(input).or_else(|| {
        ["command", "pattern", "query", "url"]
            .iter()
            .find_map(|k| input[*k].as_str().map(str::to_owned))
    });
    match what {
        Some(what) => format!("{short} {what}"),
        None => short.to_owned(),
    }
}

fn path_in(input: &Value) -> Option<String> {
    ["path", "file_path", "file"]
        .iter()
        .find_map(|k| input[*k].as_str().map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step's update as the JSON the editor receives.
    fn wire(step: &Step) -> Value {
        let Step::Update(update) = step else {
            panic!("{step:?}")
        };
        serde_json::to_value(update).expect("an update serializes")
    }

    #[test]
    fn text_reasoning_and_the_end_map_to_acp() {
        let mut m = Mapper::new(false);
        let steps = m.map(&AguiEvent::TextMessageContent {
            message_id: "m".into(),
            delta: "hi".into(),
        });
        assert_eq!(
            wire(&steps[0]),
            json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "hi" } })
        );
        let steps = m.map(&AguiEvent::RunFinished {
            thread_id: "t".into(),
            run_id: "r".into(),
            result: None,
            outcome: Some(json!({ "type": "cancelled" })),
            usage: None,
        });
        assert_eq!(
            steps,
            vec![Step::Ended(
                Some("r".into()),
                Ended::Stop(StopReason::Cancelled)
            )]
        );
    }

    #[test]
    fn a_tool_call_gets_its_title_location_and_result() {
        let mut m = Mapper::new(false);
        let start = m.map(&AguiEvent::ToolCallStart {
            tool_call_id: "c1".into(),
            tool_call_name: "builtin.read".into(),
            parent_message_id: None,
            subagent_run_id: None,
        });
        assert_eq!(wire(&start[0])["kind"], "read");
        m.map(&AguiEvent::ToolCallArgs {
            tool_call_id: "c1".into(),
            delta: r#"{"path":"src/a.rs"}"#.into(),
        });
        let end = m.map(&AguiEvent::ToolCallEnd {
            tool_call_id: "c1".into(),
        });
        let u = wire(&end[0]);
        assert_eq!(u["title"], "read src/a.rs");
        assert_eq!(u["locations"][0]["path"], "src/a.rs");
        let done = m.map(&AguiEvent::ToolCallResult {
            message_id: "c1:result".into(),
            tool_call_id: "c1".into(),
            content: "denied".into(),
            outcome: Some(json!({ "t": "denied", "rule": "r", "reason": "no" })),
        });
        assert_eq!(wire(&done[0])["status"], "failed");
    }

    #[test]
    fn a_diff_surface_becomes_an_acp_diff() {
        let diff = surface_content(&json!({ "kind": { "t": "diff", "path": "a.rs", "hunks": [
            { "old_start": 1, "old_lines": 1, "new_start": 1, "new_lines": 1, "lines": [
                { "kind": "removed", "text": "old" }, { "kind": "added", "text": "new" }
            ] }
        ] } }))
        .expect("a diff");
        let diff = serde_json::to_value(diff).expect("json");
        assert_eq!(diff["type"], "diff");
        assert_eq!(diff["oldText"], "old\n");
        assert_eq!(diff["newText"], "new\n");
    }

    #[test]
    fn consent_is_tied_to_the_running_call_and_answers_map_back() {
        let mut m = Mapper::new(false);
        m.map(&AguiEvent::ToolCallStart {
            tool_call_id: "c9".into(),
            tool_call_name: "bash".into(),
            parent_message_id: None,
            subagent_run_id: None,
        });
        let steps = m.map(&AguiEvent::Custom {
            name: map::CONSENT_REQUEST.into(),
            value: json!({ "prompt": { "id": "p" }, "deadline_ms": 0 }),
        });
        assert!(
            matches!(&steps[0], Step::Consent { call: Some((c, title)), .. } if c == "c9" && title == "bash")
        );
        let pick = |id: &str| {
            Ok(serde_json::from_value(
                json!({ "outcome": { "outcome": "selected", "optionId": id } }),
            )
            .expect("an answer"))
        };
        assert_eq!(
            answer_of(&pick("allow-always")),
            orrery_proto::ConsentAnswerKind::AllowAlways
        );
        assert_eq!(
            answer_of(&Ok(RequestPermissionResponse::new(
                RequestPermissionOutcome::Cancelled
            ))),
            orrery_proto::ConsentAnswerKind::Deny
        );
    }

    #[test]
    fn prompt_blocks_become_input() {
        let blocks: Vec<ContentBlock> = serde_json::from_value(json!([
            { "type": "text", "text": "explain" },
            { "type": "resource_link", "uri": "file:///w/a.rs", "name": "a.rs" },
            { "type": "resource", "resource": { "uri": "file:///w/b.rs", "text": "fn b() {}" } },
        ]))
        .expect("blocks");
        let input = input_of(&blocks).expect("input");
        assert_eq!(
            input.text,
            "explain\n\n@/w/a.rs\n\n/w/b.rs:\n```\nfn b() {}\n```"
        );
        let audio: Vec<ContentBlock> = serde_json::from_value(
            json!([{ "type": "audio", "data": "", "mimeType": "audio/wav" }]),
        )
        .expect("audio");
        assert!(input_of(&audio).is_err());
    }

    #[test]
    fn editor_mcp_servers_are_declared_at_the_workspace() {
        let servers: Vec<McpServer> = serde_json::from_value(json!([
            { "name": "fs", "command": "mcp-fs", "args": ["--root", "."], "env": [{ "name": "A", "value": "1" }] },
            { "type": "http", "name": "web", "url": "http://x", "headers": [] },
        ]))
        .expect("servers");
        let specs = mcp_servers(&servers).expect("specs");
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[0].layer, orrery_proto::Layer::Workspace);
        let unnamed: Vec<McpServer> =
            serde_json::from_value(json!([{ "name": " ", "command": "x", "args": [], "env": [] }]))
                .expect("unnamed");
        assert!(mcp_servers(&unnamed).is_err());
    }

    #[test]
    fn mods_create_is_offered_but_screens_are_not() {
        let mut doc = json!({ "ui": {} });
        let mut ui = serde_json::Map::new();
        ui.insert(
            map::UI_KEY.to_owned(),
            json!({ "nodes": { "input": { "commands": [
                { "name": "/mods:create", "summary": "Make a mod", "args": "[what]" },
                { "name": "/model", "summary": "Pick a model" },
                { "name": "/review", "summary": "Review" },
            ] } } }),
        );
        let event = AguiEvent::StateSnapshot {
            snapshot: Value::Object(ui),
        };
        let names: Vec<String> = commands_in(&mut doc, &event)
            .expect("commands")
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert!(names.contains(&"mods:create".to_owned()), "{names:?}");
        assert!(names.contains(&"review".to_owned()), "{names:?}");
        assert!(!names.contains(&"model".to_owned()), "{names:?}");
    }

    #[test]
    fn only_thread_surfaces_are_sent_as_text() {
        for off in [
            "pane.left",
            "band",
            "footer",
            "hidden",
            "after.tool",
            "after.message",
        ] {
            assert!(
                placed(&json!({ "placement": off, "text": "x" })).is_none(),
                "{off}"
            );
        }
        let u = placed(&json!({ "placement": "inline", "text": "chart: 3 bars" })).expect("text");
        assert_eq!(
            serde_json::to_value(u).expect("json")["sessionUpdate"],
            "agent_message_chunk"
        );
    }

    #[test]
    fn an_inline_surface_placed_again_unchanged_is_not_repeated() {
        let mut m = Mapper::new(false);
        let mut sent = |text: &str| {
            m.custom(
                map::PLACED,
                &json!({ "id": "hello", "owner": "ext:mods", "placement": "inline", "text": text }),
            )
            .len()
        };
        assert_eq!(sent("hi"), 1);
        assert_eq!(sent("hi"), 0, "the same text again");
        assert_eq!(sent("hi there"), 1, "changed text goes out");
        m.custom(
            map::UNPLACED,
            &json!({ "id": "hello", "owner": "ext:mods" }),
        );
        let again = m.custom(
            map::PLACED,
            &json!({ "id": "hello", "owner": "ext:mods", "placement": "inline", "text": "hi there" }),
        );
        assert_eq!(again.len(), 1, "placed anew after it was taken away");
    }

    #[test]
    fn the_context_meter_is_the_usage_update() {
        let mut last = None;
        let doc = json!({ "ui": { "nodes": { "footer": {
            "context": { "used": 1200, "limit": 32_768 }, "micro_usd": 2500 } } } });
        let update = serde_json::to_value(usage_in(&doc, &mut last).expect("an update")).unwrap();
        assert_eq!(update["used"], 1200);
        assert_eq!(update["size"], 32_768);
        assert_eq!(update["cost"]["amount"], 0.0025);
        assert!(usage_in(&doc, &mut last).is_none(), "sent once per change");
        let grown = json!({ "ui": { "nodes": { "footer": {
            "context": { "used": 2400, "limit": 32_768 }, "micro_usd": 2500 } } } });
        assert!(
            usage_in(&grown, &mut last).is_some(),
            "a later turn moves it"
        );
        assert!(
            usage_in(&json!({ "ui": {} }), &mut None).is_none(),
            "no window known"
        );
    }

    #[test]
    fn initialize_names_orrery_and_its_terminal_setup() {
        let init = serde_json::to_value(initialize_result(true)).expect("json");
        assert_eq!(init["protocolVersion"], 1);
        assert_eq!(init["agentCapabilities"]["loadSession"], true);
        assert_eq!(init["authMethods"][0]["type"], "terminal");
        assert_eq!(init["agentInfo"]["name"], "orrery");
        // An editor that runs no terminal sign-in is not offered one.
        let plain = serde_json::to_value(initialize_result(false)).expect("json");
        assert!(plain["authMethods"][0].get("type").is_none(), "{plain}");
    }
}
