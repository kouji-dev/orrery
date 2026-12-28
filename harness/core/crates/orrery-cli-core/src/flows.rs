//! `/model`, `/providers`, `/help` and first-run onboarding: conversations the
//! host has with whoever is driving, one surface at a time.
//!
//! # Why the host and not the renderer
//!
//! A renderer is unprivileged: it draws frames and sends intents, and it
//! reaches exactly as far as a client on the far end of a pipe. Picking a model
//! means listing providers, dialing them, writing the user's settings and
//! re-pointing a kernel — none of which a renderer may touch. So a command is
//! a request (`command`), the flow runs here, and every step it needs an answer
//! for is a [`SurfaceKind::Question`] or [`SurfaceKind::Form`] put on the hub.
//! The answer comes back as an `intent`. The ratatui client, the json client
//! and a client in another language all get the same flows for free, because
//! none of them implements one.
//!
//! # A flow is a run
//!
//! Each flow is wrapped in the same `RUN_STARTED` / `RUN_FINISHED` envelope a
//! turn is, so every client already knows where its surfaces belong and when
//! it is over — a question outside a run has no turn to live in. It never
//! reaches the kernel: nothing is sent to a model and nothing is stored.
//!
//! **One at a time, and never beside a turn.** A client settles "the run that
//! is live", so two interleaved runs would close each other. A command while a
//! turn is in flight is refused in words, and so is a prompt while a flow is
//! waiting on an answer.
//!
//! # Where the answers go
//!
//! Everything a flow sets is a key in the user layer, `~/.orrery/config.toml`,
//! through [`orrery_config::UserConfig`] — providers, their keys (`apiKey`, as
//! typed: the key or `$VAR`), the model in use — so writing the same keys by
//! hand does the same thing (decision 0003). Only an OAuth sign-in goes
//! elsewhere: the provider's own login writes it to the credential file. What
//! a person types into a secret field is never published or logged.
//!
//! Implementation plans: `harness/docs/plans/21-onboarding-and-model-switching.md`,
//! `harness/docs/plans/23-provider-setup.md`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use orrery_config::{ConfigPaths, ResolvedConfig, StartupCtx, UserConfig};
use orrery_ext_api::def::ProviderSettings;
use orrery_harness::ProviderChoice;
use orrery_harness::models::{self, Listed};
use orrery_proto::{
    Choice, Field, FieldKind, StackDir, Status, Surface, SurfaceId, SurfaceKind, TextStyle, TurnId,
    Usage,
};
use orrery_provider::{AuthCtx, ProviderError};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::session::{Publisher, Switcher};

mod commands;
mod handoff;
mod manage;
mod placements;
mod setup;

pub use commands::{Command, CommandRegistry};

/// The custom surface kind a change of model is published as.
pub const SESSION: &str = "orrery.session";

/// A choice's value that means "set up another provider" in the model list.
const ADD_PROVIDER: &str = "\u{0}providers";
/// The choice that adds a model id to a provider and saves it.
const ADD_MODEL: &str = "\u{0}add ";

/// How often a session looks for an extension removed by another process.
// shortcut: a config resolve per session every 2 s; a filesystem watch if many sessions make that cost.
const DETACH_POLL: std::time::Duration = std::time::Duration::from_secs(2);

/// A person typed this endpoint into a setup: keys may go there, as if a session
/// had asked (decision 0112). A store that cannot be written leaves the question
/// for the first request.
pub(crate) fn approve_typed_endpoint(url: &str) {
    let Some(origin) = orrery_ext_api::endpoint::origin_of(url) else {
        return;
    };
    let stored = orrery_config::layer::user_dir()
        .ok_or_else(|| "no user directory".to_owned())
        .and_then(|dir| {
            let mut store =
                orrery_config::TrustStore::open_outside_project(dir).map_err(|e| e.to_string())?;
            store
                .record_endpoint(&origin, true)
                .map_err(|e| e.to_string())
        });
    if let Err(e) = stored {
        tracing::warn!(error = %e, %origin, "the endpoint will be asked about on first use");
    }
}

/// Why a flow stopped before it finished.
#[derive(Debug, thiserror::Error)]
pub enum FlowError {
    /// The person pressed Esc or `^C`.
    #[error("cancelled")]
    Cancelled,
    /// Something they need to know, in words.
    #[error("{0}")]
    Said(String),
}

impl From<ProviderError> for FlowError {
    fn from(e: ProviderError) -> Self {
        FlowError::Said(e.to_string())
    }
}

impl From<orrery_config::ConfigError> for FlowError {
    fn from(e: orrery_config::ConfigError) -> Self {
        FlowError::Said(e.to_string())
    }
}

/// Where the flows read configuration from: the same workspace and profile the
/// session was opened with, resolved again each time, so a provider a flow
/// just wrote is a provider the next one sees.
#[derive(Clone, Debug)]
pub struct ConfigSource {
    /// The workspace root.
    pub workspace: PathBuf,
    /// Where the session started: `!` runs here, and nested project layers
    /// apply from here (decision 0116 §1).
    pub cwd: Option<PathBuf>,
    /// The profile asked for, if any.
    pub profile: Option<String>,
    /// Where the user layer lives. `None` when no home directory is known,
    /// which leaves nowhere to save a choice.
    pub user_dir: Option<PathBuf>,
}

impl ConfigSource {
    /// Resolve the layers again. Trust was decided when the session opened
    /// and is read back from the store; nothing here asks.
    ///
    /// # Errors
    ///
    /// The layers do not resolve: the file and the line.
    pub fn resolve(&self) -> Result<ResolvedConfig, FlowError> {
        let mut paths = ConfigPaths::for_workspace(&self.workspace);
        paths.user_dir.clone_from(&self.user_dir);
        if let Some(cwd) = &self.cwd {
            paths = paths.with_cwd(cwd);
        }
        let mut ctx = StartupCtx::new(paths);
        if let Some(profile) = &self.profile {
            ctx = ctx.with_profile(profile.clone());
        }
        Ok(orrery_config::resolve(&ctx)?)
    }

    /// Where each extension the layers hold comes from, the copies a closer
    /// layer hides included (decision 0069 §2): what `/extensions` shows as
    /// FROM and `shadowed`. Empty when the layers will not resolve.
    fn placements(&self) -> Vec<crate::ext_view::Placement> {
        let Ok(resolved) = self.resolve() else {
            return Vec::new();
        };
        let place = |found: &orrery_config::discover::Discovered, shadowed: bool, loaded: bool| {
            let file = if found.source.is_dir() {
                found.source.join("orrery.toml")
            } else {
                found.source.clone()
            };
            let manifest = std::fs::read_to_string(&file).ok().and_then(|src| {
                orrery_ext_api::ExtensionManifest::from_toml_str(&src, file.display().to_string())
                    .ok()
            });
            crate::ext_view::Placement {
                id: found.name.clone(),
                runtime: manifest
                    .as_ref()
                    .map_or_else(|| "—".to_owned(), |m| m.runtime.to_string()),
                from: format!("{:?}", found.layer).to_lowercase(),
                path: found.source.display().to_string(),
                shadowed,
                version: manifest
                    .as_ref()
                    .map_or_else(|| "—".to_owned(), |m| m.version.to_string()),
                kinds: manifest
                    .as_ref()
                    .map(crate::ext_view::kinds_of)
                    .unwrap_or_default(),
                loaded,
            }
        };
        // Compiled into `orrery` (the session store): no folder, as `ext list` says.
        let built_in = orrery_harness::features::linked_manifests()
            .into_iter()
            .map(|m| crate::ext_view::Placement {
                id: m.name.to_string(),
                runtime: m.runtime.to_string(),
                from: "built-in".to_owned(),
                path: "inside orrery".to_owned(),
                shadowed: false,
                version: m.version.to_string(),
                kinds: crate::ext_view::kinds_of(&m),
                loaded: true,
            });
        let manifest = &resolved.manifest;
        built_in
            .chain(manifest.extensions.iter().map(|f| place(f, false, true)))
            // Turned off by `enabled = false`: installed, listed unloaded.
            .chain(manifest.disabled.iter().map(|f| place(f, false, false)))
            .chain(manifest.shadowed.iter().map(|f| place(f, true, true)))
            .collect()
    }

    fn user_config(&self) -> Result<UserConfig, FlowError> {
        let dir = self.user_dir.as_ref().ok_or_else(|| {
            FlowError::Said(
                "there is no home directory to save a choice in; name a provider with `--provider <id>:<model>` instead".to_owned(),
            )
        })?;
        // A flow's write is tagged: where a write journal is kept (a
        // joined machine), it is told from a hand edit (decision 0055).
        Ok(UserConfig::open(dir.join(orrery_config::CONFIG_FILE))?
            .tagged(orrery_config::journal::FLOW))
    }
}

/// The flows one session runs, and the answers they are waiting for.
pub struct Flows {
    /// Where the flows publish, and the hub of the session they run on.
    pub publisher: Arc<Publisher>,
    switcher: Switcher,
    config: ConfigSource,
    handle: tokio::runtime::Handle,
    waiting: std::sync::Mutex<HashMap<SurfaceId, oneshot::Sender<serde_json::Value>>>,
    /// Nodes of the UI document a flow is waiting on, by node id: the
    /// action taken and what it carried.
    waiting_nodes: std::sync::Mutex<HashMap<String, oneshot::Sender<(String, serde_json::Value)>>>,
    cancel: std::sync::Mutex<CancellationToken>,
    /// A flow is running.
    running: AtomicBool,
    /// How many model turns are in flight, kept by the control surface.
    turns: Arc<AtomicUsize>,
    /// What `!command` printed, waiting to go with the next message.
    notes: std::sync::Mutex<Vec<String>>,
    /// The MCP servers declared when the session started: the ones it
    /// connected. One declared later waits for the next session.
    mcp_at_start: Vec<String>,
    /// Every command a person can type.
    commands: CommandRegistry,
    /// What extensions registered at runtime: their commands run here too
    /// (decision 0010).
    offers: std::sync::OnceLock<Arc<orrery_ext_api::offer::ExtRegistry>>,
    /// Every tool that carries a command (decision 0020), as of the last
    /// time the tool registry was built.
    tool_commands: std::sync::RwLock<Vec<orrery_harness::ToolCommand>>,
    /// Where the session works, when that is not the configuration's
    /// workspace: a node's session on a repository (decision 0046 §2).
    place: std::sync::OnceLock<Place>,
    /// Who the flow in flight asks: the connection that sent its `command`
    /// (decision 0058 §5). `None`: anyone answers (onboarding, a tool's
    /// question, the picker a prompt opens).
    requester: std::sync::Mutex<Option<orrery_proto::Requester>>,
    /// The MCP servers' prompts, typeable as `/mcp.<server>.<prompt>`
    /// (decision 0084 §4), as of the session's start.
    mcp_prompts: std::sync::RwLock<Vec<orrery_mcp::PromptCommand>>,
    /// Something was installed or updated in this session and is not
    /// attached yet: closing the list says how (decision 0108).
    unattached: AtomicBool,
    /// The session is over ([`Flows::end`]): no flow starts.
    ended: AtomicBool,
}

/// The code an answer to another connection's question is refused with
/// (decision 0058 §5).
pub const NOT_REQUESTER: &str = "not_requester";

/// What the banner says a session works on: the repository the person named
/// and the session's own branch, and the directory it really runs in.
#[derive(Clone, Debug)]
pub struct Place {
    /// What the banner shows as the workspace (the repository named).
    pub shown: String,
    /// The session's branch.
    pub branch: Option<String>,
    /// The directory the session runs in (its worktree).
    pub dir: PathBuf,
}

impl std::fmt::Debug for Flows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Flows")
            .field("running", &self.running.load(Ordering::SeqCst))
            .finish_non_exhaustive()
    }
}

impl Flows {
    /// `[registry] extensionSources`, for `/extensions`. Empty when unset, and
    /// when the layers or the key will not read (`orrery install` names why).
    pub(crate) fn extension_sources(&self) -> Vec<std::path::PathBuf> {
        self.config
            .resolve()
            .ok()
            .and_then(|r| r.extension_sources().ok().flatten())
            .unwrap_or_default()
    }

    /// Where each extension comes from, for `/extensions` (decision 0069 §2).
    pub(crate) fn placements(&self) -> Vec<crate::ext_view::Placement> {
        self.config.placements()
    }

    /// The flows for one session.
    #[must_use]
    pub fn new(
        publisher: Arc<Publisher>,
        switcher: Switcher,
        config: ConfigSource,
        handle: tokio::runtime::Handle,
        turns: Arc<AtomicUsize>,
    ) -> Arc<Self> {
        let mcp_at_start = config
            .resolve()
            .map(|resolved| {
                let mut names: Vec<String> = Vec::new();
                for key in resolved.values.keys_under("mcp_servers") {
                    if let Some(name) = key.split('.').nth(1)
                        && !names.iter().any(|n| n == name)
                    {
                        names.push(name.to_owned());
                    }
                }
                names
            })
            .unwrap_or_default();
        let flows = Arc::new(Self {
            publisher,
            switcher,
            config,
            handle,
            waiting: std::sync::Mutex::new(HashMap::new()),
            waiting_nodes: std::sync::Mutex::new(HashMap::new()),
            cancel: std::sync::Mutex::new(CancellationToken::new()),
            running: AtomicBool::new(false),
            turns,
            notes: std::sync::Mutex::new(Vec::new()),
            mcp_at_start,
            commands: CommandRegistry::builtin(),
            offers: std::sync::OnceLock::new(),
            tool_commands: std::sync::RwLock::new(Vec::new()),
            place: std::sync::OnceLock::new(),
            requester: std::sync::Mutex::new(None),
            mcp_prompts: std::sync::RwLock::new(Vec::new()),
            unattached: AtomicBool::new(false),
            ended: AtomicBool::new(false),
        });
        // A removal elsewhere (`orrery remove` in another terminal) detaches
        // here within a tick, so its files are let go; nothing attaches by
        // itself (decision 0108).
        let weak = Arc::downgrade(&flows);
        flows.handle.spawn(async move {
            let mut tick = tokio::time::interval(DETACH_POLL);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                let Some(flows) = weak.upgrade() else { return };
                // Applying a changed list would start its MCP servers again.
                if flows.ended.load(Ordering::SeqCst) {
                    return;
                }
                if let Err(e) = flows.apply_tools(false).await {
                    tracing::warn!(error = %e, "the extension set could not be read again; the tools stay");
                }
            }
        });
        flows
    }

    /// After an act on `/extensions` (decision 0108): what was removed or
    /// turned off detaches now; what was installed or updated waits for
    /// `/extensions reload`, and closing the list says so.
    pub async fn after_act(&self, installed: bool) {
        if installed {
            self.unattached.store(true, Ordering::SeqCst);
        }
        if let Err(e) = self.apply_tools(false).await {
            tracing::warn!(error = %e, "the extension set could not be read again; the tools stay");
        }
    }

    /// The list closed with something installed but not attached: one line
    /// saying how to attach it, once.
    pub fn remind_to_attach(&self) {
        use orrery_harness::facades::UiPort as _;
        if self.unattached.swap(false, Ordering::SeqCst) {
            self.publisher.notify(
                "orrery",
                orrery_ext_api::wire::NotifyLevel::Info,
                crate::ext_view::act::ATTACH_HINT,
            );
        }
    }

    /// `/extensions reload` (decision 0108): attach what is installed and not
    /// attached, restart what was updated, retry what failed, detach what was
    /// removed; then say what changed.
    pub(crate) async fn reload_extensions(&self) -> Result<String, FlowError> {
        self.unattached.store(false, Ordering::SeqCst);
        Ok(crate::ext_view::act::reload_report(
            self.apply_tools(true).await?.as_ref(),
        ))
    }

    /// Bring the tool registry to what the layers declare now: a removal
    /// always, a new or updated extension only with `attach`.
    async fn apply_tools(
        &self,
        attach: bool,
    ) -> Result<Option<orrery_harness::Reloaded>, FlowError> {
        let resolved = self.config.resolve()?;
        let done = self
            .switcher
            .reload_tools(
                orrery_harness::extension_sources(&resolved),
                crate::cmd::mcp::declared_in(&resolved),
                attach,
            )
            .await;
        if done.is_some() {
            self.set_tool_commands(self.switcher.tool_commands());
        }
        Ok(done)
    }

    /// The session works somewhere else than the configuration's workspace
    /// (a node's session on a repository): its banner says where. Once,
    /// before the screen is declared.
    pub fn set_place(&self, place: Place) {
        let _ = self.place.set(place);
    }

    /// Reach what extensions registered, and the tools that carry a command
    /// (decision 0020): those commands become typeable.
    pub fn set_offers(
        &self,
        offers: Arc<orrery_ext_api::offer::ExtRegistry>,
        tool_commands: Vec<orrery_harness::ToolCommand>,
    ) {
        let _ = self.offers.set(offers);
        self.set_tool_commands(tool_commands);
    }

    /// The tools that carry a command now; a declared screen's input lists
    /// them at once.
    fn set_tool_commands(&self, tool_commands: Vec<orrery_harness::ToolCommand>) {
        // A built-in command wins: a tool asking for its name is not
        // typeable by it.
        let tool_commands = tool_commands
            .into_iter()
            .filter(|c| {
                let first = c.command.split(' ').next().unwrap_or_default();
                self.commands.find(first).is_none()
            })
            .collect();
        *self.tool_commands.write().expect("tool commands") = tool_commands;
        self.publisher.ui_commands(self.command_specs());
    }

    /// The MCP servers' prompts, as commands; a declared screen's input
    /// lists them at once.
    pub fn set_mcp_prompts(&self, prompts: Vec<orrery_mcp::PromptCommand>) {
        *self.mcp_prompts.write().expect("mcp prompts") = prompts;
        self.publisher.ui_commands(self.command_specs());
    }

    /// The MCP prompt `name` (`mcp.<server>.<prompt>`) runs, if one does.
    #[must_use]
    pub fn mcp_prompt(&self, name: &str) -> Option<orrery_mcp::PromptCommand> {
        self.mcp_prompts
            .read()
            .expect("mcp prompts")
            .iter()
            .find(|p| p.name == name)
            .cloned()
    }

    /// Every command the input offers: the built-in ones, the tools', then
    /// the MCP servers' prompts.
    fn command_specs(&self) -> Vec<orrery_proto::CommandSpec> {
        let mut commands = self.commands.specs();
        commands.extend(
            self.mcp_prompts
                .read()
                .expect("mcp prompts")
                .iter()
                .map(|p| orrery_proto::CommandSpec {
                    name: format!("/{}", p.name),
                    args: p
                        .prompt
                        .arguments
                        .iter()
                        .map(|a| {
                            if a.required {
                                format!("<{}>", a.name)
                            } else {
                                format!("[{}]", a.name)
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" "),
                    summary: p.prompt.description.clone(),
                }),
        );
        commands.extend(
            self.tool_commands
                .read()
                .expect("tool commands")
                .iter()
                .map(|c| orrery_proto::CommandSpec {
                    name: format!("/{}", c.command),
                    args: String::new(),
                    summary: c.description.clone(),
                }),
        );
        commands
    }

    /// The tool a typed command calls — the longest command leading the
    /// line — and the text after it.
    fn ext_command(
        &self,
        name: &str,
        arg: Option<&str>,
    ) -> Option<(orrery_harness::ToolCommand, String)> {
        let all = self.tool_commands.read().expect("tool commands");
        let line = match arg {
            Some(a) => format!("{} {a}", name.trim_start_matches('/')),
            None => name.trim_start_matches('/').to_owned(),
        };
        let (command, rest) =
            orrery_proto::tool::command::resolve(all.iter().map(|c| c.command.as_str()), &line)?;
        let found = all.iter().find(|c| c.command == command)?.clone();
        Some((found, rest))
    }

    /// Run a tool's command: the tool, called as the person, through every
    /// check a model's call gets (decision 0020 §2), with the typed text as
    /// its input.
    async fn run_ext_command(
        &self,
        command: &orrery_harness::ToolCommand,
        rest: &str,
    ) -> Result<String, FlowError> {
        let Some(offers) = self.offers.get() else {
            return Err(FlowError::Said("no extension registry".to_owned()));
        };
        // Typed text goes in the tool's one text field (`/code-reviewer
        // review the diff`); a tool that declares `x-seed` has it pre-fill
        // its named fields instead (`personal trainer, a coach` → a slug and
        // the rest). A JSON object is the whole input at once. A command
        // never asks in a form (decision 0025): one missing a required field
        // is refused with its usage line.
        let text = rest.trim();
        if !text.is_empty()
            && !orrery_proto::tool::command::is_object(text)
            && orrery_proto::tool::command::seeds(&command.schema)
        {
            let input =
                serde_json::Value::Object(orrery_proto::tool::command::seed(&command.schema, text));
            if let Some(usage) = usage_when_missing(&command.command, &command.schema, &input) {
                return Err(FlowError::Said(usage));
            }
            return self.call_command_tool(offers, command, input).await;
        }
        let input = orrery_proto::tool::command::input(&command.schema, rest).map_err(|e| {
            let first = command.command.split(' ').next().unwrap_or_default();
            let mut siblings: Vec<String> = self
                .tool_commands
                .read()
                .expect("tool commands")
                .iter()
                .filter(|c| c.command.split(' ').next() == Some(first))
                .map(|c| format!("/{}", c.command))
                .collect();
            siblings.sort();
            FlowError::Said(format!(
                "`/{}` {e}. Try: {}",
                command.command,
                siblings.join(", ")
            ))
        })?;
        if let Some(usage) = usage_when_missing(&command.command, &command.schema, &input) {
            return Err(FlowError::Said(usage));
        }
        self.call_command_tool(offers, command, input).await
    }

    /// Call a command's tool as the person, and show what it gave back.
    async fn call_command_tool(
        &self,
        offers: &Arc<orrery_ext_api::offer::ExtRegistry>,
        command: &orrery_harness::ToolCommand,
        input: serde_json::Value,
    ) -> Result<String, FlowError> {
        let result = offers
            .call_tool(&orrery_ext_api::offer::Caller::Person, &command.tool, input)
            .await
            .map_err(|e| FlowError::Said(e.to_string()))?;
        let (value, surface) = orrery_ext_api::offer::split_surface(result);
        let text = match value {
            serde_json::Value::String(s) => s,
            serde_json::Value::Null => String::new(),
            other => other.to_string(),
        };
        let Some(surface) = surface else {
            return Ok(text);
        };
        // What the tool drew — an attached agent's result block — stands for
        // its text; the main agent is told it with the next message, so the
        // conversation carries what the agent found (decision 0021).
        if matches!(&surface.kind, SurfaceKind::Custom { kind, .. } if kind == orrery_ext_api::offer::AGENT_RESULT_KIND)
        {
            self.note(format!("[/{} — {}]", command.command, text));
        }
        self.publisher.surface(surface);
        Ok(String::new())
    }

    /// Keep something for the model to be told with the next message.
    fn note(&self, note: String) {
        self.notes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(note);
    }

    /// What is waiting to go with the next message, emptied.
    pub fn take_notes(&self) -> Vec<String> {
        std::mem::take(
            &mut *self
                .notes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// The token the running flow stops on.
    fn cancel_token(&self) -> CancellationToken {
        self.cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Whether nothing is set up to send a prompt to.
    #[must_use]
    pub fn needs_setup(&self) -> bool {
        self.switcher.current().is_none()
    }

    /// Whether a flow is running, and a prompt would land in the middle of it.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// A message that is one of this session's commands as typed (`/model`,
    /// `/help me`, an extension's `/name …`): the command's name and the
    /// text after it. `None` for anything else, which is a prompt — a line
    /// that only starts with `/` (a path, say) included.
    #[must_use]
    pub fn typed_command(&self, text: &str) -> Option<(String, Option<String>)> {
        let line = text.trim();
        let rest = line.strip_prefix('/')?;
        if line.contains('\n') {
            return None;
        }
        let (name, arg) = match rest.split_once(char::is_whitespace) {
            Some((name, arg)) => (name, Some(arg.trim()).filter(|a| !a.is_empty())),
            None => (rest, None),
        };
        let known = (!name.is_empty() && self.commands.find(name).is_some())
            || name.starts_with("skill:")
            || self.ext_command(name, arg).is_some()
            || self.mcp_prompt(name).is_some();
        known.then(|| (name.to_owned(), arg.map(str::to_owned)))
    }

    /// Start a command `requester` sent: the flow's questions are its alone
    /// (decision 0058 §5). Returns at once; the flow runs on the kernel's
    /// runtime.
    pub fn command_from(
        self: &Arc<Self>,
        name: &str,
        args: Option<serde_json::Value>,
        requester: Option<orrery_proto::Requester>,
    ) {
        let name = name.trim_start_matches('/').to_owned();
        let arg = args.as_ref().and_then(|a| {
            a.as_str().map(str::to_owned).or_else(|| {
                a.get("arg")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
        });
        let this = Arc::clone(self);
        self.handle.spawn(async move {
            this.run(
                &name,
                arg.as_deref().filter(|a| !a.is_empty()),
                true,
                requester,
            )
            .await;
        });
    }

    /// Open a flow the person did not type: the picker a prompt with no model
    /// opens. Nothing is echoed, because nothing was said.
    pub fn open(self: &Arc<Self>, name: &str) {
        let name = name.to_owned();
        let this = Arc::clone(self);
        self.handle.spawn(async move {
            this.run(&name, None, false, None).await;
        });
    }

    /// An answer to a surface a flow put up, from `from`. `Ok(false)` when
    /// nothing was waiting on it — a stale click, or a surface that was
    /// never a flow's.
    ///
    /// # Errors
    ///
    /// The flow asks another connection ([`NOT_REQUESTER`]): the sentence
    /// names who. The question stays open for them.
    pub fn intent_from(
        &self,
        surface: SurfaceId,
        value: serde_json::Value,
        from: &orrery_proto::Sender,
    ) -> Result<bool, String> {
        let mut waiting = self
            .waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !waiting.contains_key(&surface) {
            return Ok(false);
        }
        self.held_by_other(from)?;
        Ok(waiting
            .remove(&surface)
            .is_some_and(|tx| tx.send(value).is_ok()))
    }

    /// An action on a node a flow put up (decision 0002), from `from`.
    /// `Ok(false)` when nothing was waiting on it — a stale key, or a node
    /// that was never a flow's.
    ///
    /// # Errors
    ///
    /// As [`Self::intent_from`].
    pub fn ui_intent_from(
        &self,
        node: &str,
        action: &str,
        value: serde_json::Value,
        from: &orrery_proto::Sender,
    ) -> Result<bool, String> {
        let mut waiting = self
            .waiting_nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !waiting.contains_key(node) {
            return Ok(false);
        }
        self.held_by_other(from)?;
        Ok(waiting
            .remove(node)
            .is_some_and(|tx| tx.send((action.to_owned(), value)).is_ok()))
    }

    /// Who the flow in flight asks, if only one connection may answer.
    #[must_use]
    pub fn requester(&self) -> Option<orrery_proto::Requester> {
        self.requester
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// `Err` with the sentence to say when the flow in flight asks a
    /// connection other than `from`'s.
    pub fn held_by_other(&self, from: &orrery_proto::Sender) -> Result<(), String> {
        match self.requester() {
            Some(r) if r.conn != from.conn => Err(format!(
                "{} is choosing: this question was asked on that screen, and only it answers. Wait for it, or Esc there",
                r.client.as_deref().unwrap_or("another client")
            )),
            _ => Ok(()),
        }
    }

    /// The connection `conn` closed: the flow it asked for is cancelled, as
    /// nobody else may answer it (decision 0058 §5).
    pub fn detached(&self, conn: orrery_proto::ConnId) {
        if self.busy() && self.requester().is_some_and(|r| r.conn == conn) {
            self.cancel();
        }
    }

    /// Put a node in the thread and wait for an action on it, or for Esc.
    /// The node is taken away either way: it was a question, and is over.
    #[allow(
        dead_code,
        reason = "the flows still ask with question surfaces; moving them to nodes changes what scripts send, and waits on a decision"
    )]
    async fn ask_node(
        &self,
        id: &str,
        node: orrery_proto::Node,
    ) -> Result<(String, serde_json::Value), FlowError> {
        let (tx, rx) = oneshot::channel();
        self.waiting_nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.to_owned(), tx);
        self.publisher.ui_notice(id, node);
        self.publisher
            .ui_status(orrery_proto::AgentState::Waiting, "needs your answer", None);
        self.publisher.ui_input(
            orrery_proto::InputMode::Answer,
            "↑↓ to choose · enter to select · esc to cancel",
        );
        let cancel = self.question_cancel();
        let answer = tokio::select! {
            answer = rx => answer.map_err(|_| FlowError::Cancelled),
            () = cancel.cancelled() => Err(FlowError::Cancelled),
        };
        self.waiting_nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(id);
        self.publisher.ui_drop(id);
        self.publisher.ui_input_prompt();
        self.publisher.ui_status(
            orrery_proto::AgentState::Loading,
            "working",
            Some("esc to cancel"),
        );
        answer
    }

    /// Put one of the design's pickers up in the overlay (decision 0007) and
    /// wait for the option chosen: a `choose` intent carrying its index (or
    /// its value), or Esc. `values` are the options' values, in the order the
    /// element lists them. The overlay closes either way, and the thread keeps
    /// one line saying what was picked.
    pub(crate) async fn ask_element(
        &self,
        id: &str,
        el: &str,
        props: serde_json::Value,
        values: &[String],
        labels: &[String],
        said: &str,
    ) -> Result<String, FlowError> {
        // No screen (a script down a pipe): the same choice as a question,
        // which is what such a script answers.
        if !self.publisher.declared() {
            let choices = values
                .iter()
                .zip(labels)
                .map(|(v, l)| Choice {
                    value: v.clone(),
                    label: l.clone(),
                })
                .collect();
            let default = props
                .get("selected")
                .and_then(serde_json::Value::as_u64)
                .and_then(|i| values.get(usize::try_from(i).ok()?))
                .cloned();
            return self.choose(said, choices, default).await;
        }
        let (tx, rx) = oneshot::channel();
        self.waiting_nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.to_owned(), tx);
        let mut props = props;
        if let (Some(o), Some(r)) = (props.as_object_mut(), self.requester()) {
            o.insert("requester".into(), serde_json::json!(r));
        }
        self.publisher.ui_put(
            crate::view::OVERLAY,
            id,
            orrery_proto::Node::new(orrery_proto::NodeKind::Element {
                el: el.to_owned(),
                props,
            }),
        );
        self.publisher
            .ui_status(orrery_proto::AgentState::Waiting, "needs your answer", None);
        self.publisher.ui_input_labelled(
            orrery_proto::InputMode::Answer,
            "choose above",
            None,
            Some("↑↓ move · enter choose · esc cancel"),
        );
        let cancel = self.question_cancel();
        let answer = tokio::select! {
            answer = rx => answer.map_err(|_| FlowError::Cancelled),
            () = cancel.cancelled() => Err(FlowError::Cancelled),
        };
        self.waiting_nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(id);
        self.publisher.ui_take(crate::view::OVERLAY, id);
        self.publisher.ui_input_prompt();
        self.publisher.ui_status(
            orrery_proto::AgentState::Loading,
            "working",
            Some("esc to cancel"),
        );
        let (action, value) = answer?;
        let picked = element_answer(&action, &value, values)?;
        let label = values
            .iter()
            .position(|v| v == &picked)
            .and_then(|i| labels.get(i))
            .cloned()
            .unwrap_or_else(|| picked.clone());
        self.say(&format!("✓ {said} {label}"), TextStyle::Muted);
        Ok(picked)
    }

    /// Put one of the design's elements in the thread, as what the run shows
    /// (a listing: servers, skills). It stays, as the transcript's record.
    pub(crate) fn show_element(&self, id: &str, el: &str, mut props: serde_json::Value) {
        // A record, not a question: no row is under a cursor.
        if let Some(o) = props.as_object_mut() {
            o.insert("selected".into(), serde_json::json!(u32::MAX));
        }
        self.publisher.ui_notice(
            id,
            orrery_proto::Node::new(orrery_proto::NodeKind::Element {
                el: el.to_owned(),
                props,
            }),
        );
    }

    /// What cancels a question on screen. A question no flow asked (an install's
    /// consent from `/extensions`, an extension's `person/ask`) gets a token of its
    /// own when the last one was cancelled: an earlier Esc must not close it
    /// before it is seen. Esc while it is up still cancels it, through [`Self::cancel`].
    fn question_cancel(&self) -> CancellationToken {
        let mut token = self
            .cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        renew_if_stale(&mut token, self.busy());
        token.clone()
    }

    /// Stop the flow in flight, if there is one.
    pub fn cancel(&self) {
        self.cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .cancel();
    }

    /// The session is over: the flow in flight closes and no other starts.
    pub fn end(&self) {
        self.ended.store(true, Ordering::SeqCst);
        self.cancel();
    }

    /// The first thing an interactive session shows, and what follows it.
    ///
    /// Always the banner. Then, when nothing is set up, `/providers`; when
    /// providers are set up but none is in use, the model picker.
    pub fn start(self: &Arc<Self>, version: &str, trusted: bool) {
        // The banner is the document's now (decision 0002), not a run. Declared
        // here, before this returns, so whatever the caller does next — a run
        // a continued session starts at once — lands on the declared screen
        // rather than being wiped by it.
        self.declare(version, trusted);
        let this = Arc::clone(self);
        self.handle.spawn(async move {
            let next = match (this.switcher.current(), this.config.resolve()) {
                (Some(_), _) | (None, Err(_)) => None,
                (None, Ok(resolved)) => {
                    let set_up = orrery_harness::configured_providers(
                        &resolved.values,
                        &resolved.profile.name,
                    );
                    Some(if set_up.is_empty() {
                        "providers"
                    } else {
                        "model"
                    })
                }
            };
            if let Some(name) = next {
                this.run(name, None, false, None).await;
            }
        });
    }

    /// The screen (decision 0002): the layout, the banner, an empty thread,
    /// the input and the footer, declared before anything is asked.
    pub fn declare(&self, version: &str, trusted: bool) {
        self.declare_screen(version, trusted, true);
    }

    /// [`Self::declare`]; `welcome` false leaves the first-run welcome
    /// (`firstrun`) out: a resumed conversation is not a first run.
    pub fn declare_screen(&self, version: &str, trusted: bool, welcome: bool) {
        let commands = self.command_specs();
        let resolved = self.config.resolve().ok();
        let (workspace, branch, dir) = self.place.get().map_or_else(
            || {
                (
                    self.config.workspace.display().to_string(),
                    crate::view::git_branch(&self.config.workspace),
                    self.config.workspace.clone(),
                )
            },
            |p| (p.shown.clone(), p.branch.clone(), p.dir.clone()),
        );
        self.publisher.declare(crate::view::View::new(
            crate::view::Banner {
                name: "Orrery".to_owned(),
                version: version.to_owned(),
                workspace,
                trusted,
                model: self
                    .switcher
                    .current()
                    .map(|(id, model)| format!("{id} · {model}")),
                harness: resolved
                    .as_ref()
                    .map(|r| r.profile.name.clone())
                    .filter(|n| !n.is_empty())
                    .or_else(|| Some("default".to_owned())),
                branch,
                session: Some(self.switcher.session_id()),
            },
            commands,
        ));
        self.publisher.ui_keys(self.key_bindings());
        // The full screen hides stderr, and a node's session has none.
        let notes = resolved.map(|r| r.manifest.notes).unwrap_or_default();
        if !notes.is_empty() {
            self.publisher.ui_notice(
                crate::view::SETTINGS,
                orrery_proto::Node::new(orrery_proto::NodeKind::Surface {
                    surface: Surface::new(SurfaceKind::Text {
                        value: format!("Check your settings:\n{}", notes.join("\n")),
                        style: Some(orrery_proto::TextStyle::Emphasis),
                    }),
                }),
            );
        }
        if !welcome {
            return;
        }
        self.publisher.ui_notice(
            crate::view::WELCOME,
            orrery_proto::Node::new(orrery_proto::NodeKind::Element {
                el: "firstrun".to_owned(),
                props: first_run_props(
                    crate::view::welcome(&dir),
                    self.switcher.current().is_some(),
                ),
            }),
        );
    }

    /// One flow, in its run envelope, to its end. `echo` when the person typed
    /// it: the line goes above the run, as a message's does.
    async fn run(
        self: &Arc<Self>,
        name: &str,
        arg: Option<&str>,
        echo: bool,
        requester: Option<orrery_proto::Requester>,
    ) {
        let turn = TurnId::new();
        if self.ended.load(Ordering::SeqCst) {
            self.publisher.turn_started(turn);
            self.publisher
                .error(crate::control::SESSION_ENDED, crate::control::ENDED, false);
            self.publisher.turn_settled(turn, Usage::default());
            return;
        }
        if self.turns.load(Ordering::SeqCst) > 0 {
            self.publisher.turn_started(turn);
            self.publisher.error(
                "flow.busy",
                &format!("a turn is running; `/{name}` can wait for it to finish, or ^C it first"),
                false,
            );
            self.publisher.turn_settled(turn, Usage::default());
            return;
        }
        if self.running.swap(true, Ordering::SeqCst) {
            // One flow at a time. Refused as a run of its own, so a client
            // counting runs sees it end; only a script can get here, because a
            // drawing client sends the Enter to the question on screen.
            self.publisher.turn_started(turn);
            self.publisher.error(
                "flow.busy",
                "a question is already on screen: answer it, or Esc to close it",
                false,
            );
            self.publisher.turn_settled(turn, Usage::default());
            return;
        }
        *self
            .cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = CancellationToken::new();
        // Ended since the check above, so `end` cancelled the token before this one.
        if self.ended.load(Ordering::SeqCst) {
            self.cancel();
        }
        *self
            .requester
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = requester;

        self.publisher.turn_started(turn);
        if echo {
            let line = match (name, arg) {
                ("shell", Some(arg)) => format!("!{arg}"),
                (name, Some(arg)) => format!("/{name} {arg}"),
                (name, None) => format!("/{name}"),
            };
            self.publisher.ui_echo(turn, &line);
        }
        self.publisher.ui_status(
            orrery_proto::AgentState::Loading,
            "working",
            Some("esc to cancel"),
        );
        let outcome = match self.commands.find(name) {
            Some(command) => command.run(self, arg).await,
            None if self.ext_command(name, arg).is_some() => {
                let (command, rest) = self.ext_command(name, arg).expect("just found");
                self.run_ext_command(&command, &rest).await
            }
            None => Err(FlowError::Said(format!(
                "`/{name}` is not a command. {}",
                self.commands
                    .iter()
                    .map(|c| format!("`{}`", c.name()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        };
        match outcome {
            Ok(said) if said.is_empty() => {}
            Ok(said) => self.publisher.text(&said),
            Err(FlowError::Cancelled) => self.say("cancelled", TextStyle::Muted),
            Err(FlowError::Said(why)) => self.publisher.error("flow", &why, false),
        }
        // Nothing may still be waiting once the run is over: a late answer to a
        // closed question is dropped rather than answered into the next flow.
        self.waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.waiting_nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        // An agent's view on screen shows how it ended before the run does.
        self.publisher.flush_view().await;
        self.publisher.turn_settled(turn, Usage::default());
        self.requester
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        self.running.store(false, Ordering::SeqCst);
    }

    /// A line of text on the run, told rather than asked.
    pub fn say(&self, text: &str, style: TextStyle) {
        let mut surface = Surface::new(SurfaceKind::Text {
            value: text.to_owned(),
            style: Some(style),
        });
        surface.id = Some(SurfaceId::new());
        surface.status = Some(Status::Done);
        self.publisher.surface(surface);
    }

    /// Put a surface up and wait for its answer, or for Esc.
    async fn ask(&self, surface: Surface) -> Result<serde_json::Value, FlowError> {
        self.ask_typed(surface, None, false).await
    }

    /// [`Self::ask`], closed as Esc closes it when `close` is cancelled.
    async fn ask_closing(
        &self,
        surface: Surface,
        close: &CancellationToken,
    ) -> Result<serde_json::Value, FlowError> {
        self.ask_with(surface, None, false, Some(close)).await
    }

    /// [`Self::ask`], with what the empty box says and whether the answer
    /// may span lines (an extension's `text` ask).
    async fn ask_typed(
        &self,
        surface: Surface,
        placeholder: Option<&str>,
        multiline: bool,
    ) -> Result<serde_json::Value, FlowError> {
        self.ask_with(surface, placeholder, multiline, None).await
    }

    async fn ask_with(
        &self,
        mut surface: Surface,
        placeholder: Option<&str>,
        multiline: bool,
        close: Option<&CancellationToken>,
    ) -> Result<serde_json::Value, FlowError> {
        let closed_from_here = async {
            match close {
                Some(close) => close.cancelled().await,
                None => std::future::pending().await,
            }
        };
        let id = SurfaceId::new();
        surface.id = Some(id);
        surface.status = Some(Status::Pending);
        surface.requester = self.requester();
        let (tx, rx) = oneshot::channel();
        self.waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id, tx);
        self.publisher.surface(surface.clone());
        // Waiting on a person: the state says so, and the input box says what
        // the keys do for *this* question.
        self.publisher
            .ui_status(orrery_proto::AgentState::Waiting, "needs your answer", None);
        let input = input_for(&surface, multiline);
        self.publisher.ui_input_labelled(
            input.mode,
            placeholder.unwrap_or(input.placeholder),
            input.label.as_deref(),
            Some(input.hint),
        );
        if multiline {
            self.publisher.ui_multiline(true);
        }
        let cancel = self.question_cancel();
        let answer = tokio::select! {
            answer = rx => answer.map_err(|_| FlowError::Cancelled),
            () = cancel.cancelled() => Err(FlowError::Cancelled),
            () = closed_from_here => Err(FlowError::Cancelled),
        };
        self.waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&id);
        // Answered or not, it is no longer a question: a client must stop
        // offering keys for it. It becomes the one line a transcript needs -
        // what was asked and what was said - instead of the whole menu, and a
        // secret field is said as dots.
        let (line, status) = match &answer {
            Ok(value) => (format!("✓ {}", summary(&surface, value)), Status::Done),
            Err(_) => (format!("✗ {}", asked(&surface)), Status::Cancelled),
        };
        let mut closed = Surface::new(SurfaceKind::Text {
            value: line,
            style: Some(TextStyle::Muted),
        });
        closed.id = Some(id);
        closed.status = Some(status);
        self.publisher.surface(closed);
        self.publisher.ui_input_prompt();
        self.publisher.ui_status(
            orrery_proto::AgentState::Loading,
            "working",
            Some("esc to cancel"),
        );
        answer
    }

    /// A choice, as the value of the picked [`Choice`].
    pub async fn choose(
        &self,
        prompt: &str,
        choices: Vec<Choice>,
        default: Option<String>,
    ) -> Result<String, FlowError> {
        let answer = self
            .ask(Surface::new(SurfaceKind::Question {
                prompt: prompt.to_owned(),
                choices,
                multi: false,
                free: false,
                default,
                deadline_ms: None,
            }))
            .await?;
        text_of(&answer).ok_or_else(|| FlowError::Said("no choice came back".to_owned()))
    }

    /// The keys extensions bind (`[[provides.keys]]`), with `[keys]` in
    /// config over them; `""` there unbinds one (decision 0083 §4). A bad
    /// `[keys]` entry is said as a notice and binds nothing.
    fn key_bindings(&self) -> Vec<orrery_proto::ui::KeyBinding> {
        let Ok(resolved) = self.config.resolve() else {
            return Vec::new();
        };
        let mut bound: Vec<orrery_proto::ui::KeyBinding> =
            crate::ui::installed_manifests(&resolved)
                .into_iter()
                .flat_map(|(_, m)| m.provides.keys)
                .map(|k| orrery_proto::ui::KeyBinding {
                    key: k.key,
                    command: k.command.trim_start_matches('/').to_owned(),
                })
                .collect();
        match resolved.keys() {
            Ok(overrides) => {
                for (key, command) in overrides {
                    bound.retain(|b| !b.key.eq_ignore_ascii_case(&key));
                    if !command.is_empty() {
                        bound.push(orrery_proto::ui::KeyBinding { key, command });
                    }
                }
            }
            Err(e) => orrery_harness::facades::UiPort::notify(
                &*self.publisher,
                "config",
                orrery_ext_api::wire::NotifyLevel::Error,
                &e.to_string(),
            ),
        }
        bound
    }

    /// An extension's question of a given kind (decision 0083 §1), put up
    /// as any question is: the answer is a string, or JSON for `many` and
    /// `form`.
    ///
    /// # Errors
    ///
    /// The person cancelled, or the kind is one this host does not know.
    pub async fn ask_kind(
        &self,
        question: &str,
        kind: &orrery_ext_api::wire::AskKind,
    ) -> Result<serde_json::Value, FlowError> {
        use orrery_ext_api::wire::AskKind;
        let offered = |choices: &[String]| -> Vec<Choice> {
            choices
                .iter()
                .map(|c| Choice {
                    value: c.clone(),
                    label: c.clone(),
                })
                .collect()
        };
        match kind {
            AskKind::Choose {
                choices,
                many: false,
            } => Ok(serde_json::Value::String(
                self.choose(question, offered(choices), None).await?,
            )),
            AskKind::Choose {
                choices,
                many: true,
            } => {
                let answer = self
                    .ask(Surface::new(SurfaceKind::Question {
                        prompt: question.to_owned(),
                        choices: offered(choices),
                        multi: true,
                        free: false,
                        default: None,
                        deadline_ms: None,
                    }))
                    .await?;
                Ok(serde_json::Value::Array(picks(&answer)))
            }
            AskKind::Confirm { detail } => {
                let prompt = match detail {
                    Some(d) => format!("{question}\n{d}"),
                    None => question.to_owned(),
                };
                let yes = self
                    .choose(
                        &prompt,
                        vec![choice_of("yes", "Yes"), choice_of("no", "No")],
                        None,
                    )
                    .await?;
                Ok(serde_json::Value::String(yes))
            }
            AskKind::Text {
                placeholder,
                multiline,
            } => {
                let answer = self
                    .ask_typed(
                        Surface::new(SurfaceKind::Question {
                            prompt: question.to_owned(),
                            choices: Vec::new(),
                            multi: false,
                            free: true,
                            default: None,
                            deadline_ms: None,
                        }),
                        placeholder.as_deref(),
                        *multiline,
                    )
                    .await?;
                Ok(serde_json::Value::String(
                    text_of(&answer).unwrap_or_default(),
                ))
            }
            AskKind::Form { fields } => {
                self.ask(titled(
                    question,
                    vec![Surface::new(SurfaceKind::Form {
                        fields: fields.clone(),
                        submit: "Send".to_owned(),
                    })],
                ))
                .await
            }
            _ => Err(FlowError::Said(
                "this host does not know that `kind` of question: update orrery".to_owned(),
            )),
        }
    }

    /// A line of free text.
    async fn type_in(&self, prompt: &str) -> Result<String, FlowError> {
        let answer = self
            .ask(Surface::new(SurfaceKind::Question {
                prompt: prompt.to_owned(),
                choices: Vec::new(),
                multi: false,
                free: true,
                default: None,
                deadline_ms: None,
            }))
            .await?;
        let text = text_of(&answer).unwrap_or_default().trim().to_owned();
        if text.is_empty() {
            return Err(FlowError::Cancelled);
        }
        Ok(text)
    }

    /// `/model`: one list, every configured provider, pick one.
    async fn model(&self, only: Option<&str>) -> Result<String, FlowError> {
        let resolved = self.config.resolve()?;
        let mut configured =
            orrery_harness::configured_providers(&resolved.values, &resolved.profile.name);
        if let Some(only) = only {
            configured.retain(|(id, _)| id == only);
            if configured.is_empty() {
                return Err(FlowError::Said(format!(
                    "`{only}` is not set up; `/providers {only}` sets it up"
                )));
            }
        }
        if configured.is_empty() {
            self.say(
                "No provider is set up yet. Pick one to add.",
                TextStyle::Muted,
            );
            return Box::pin(self.providers(None)).await;
        }

        let saved = orrery_harness::saved_models(&resolved.values, &resolved.profile.name);
        let rows = models::list(
            &configured,
            &saved,
            self.switcher.state_dir(),
            models::DEFAULT_TIMEOUT,
        )
        .await;
        let current = self.switcher.current();
        // The design's model picker (element L2·20): one group per provider,
        // its models under it, and a row to add one it does not list.
        let mut values: Vec<String> = Vec::new();
        let mut labels: Vec<String> = Vec::new();
        let mut groups = Vec::new();
        let mut selected = 0usize;
        for row in &rows {
            let own_login = orrery_harness::features::provider(&row.id)
                .filter(|def| def.login_command.is_some())
                .map(|def| setup::own_login_tail(&def));
            // The person's plan pays: there is no price to show (L2·20).
            let price = own_login.as_ref().map(|_| "sub");
            let mut models = Vec::new();
            let offered = row.offered();
            let none_listed = offered.is_empty();
            for model in offered {
                let in_use = current
                    .as_ref()
                    .is_some_and(|(id, m)| id == &row.id && m == &model.id);
                if in_use {
                    selected = values.len();
                }
                labels.push(match (&model.label, in_use) {
                    (Some(label), true) => format!("{} · {}  ({label}) — in use", row.id, model.id),
                    (Some(label), false) => format!("{} · {}  ({label})", row.id, model.id),
                    (None, true) => format!("{} · {} — in use", row.id, model.id),
                    (None, false) => format!("{} · {}", row.id, model.id),
                });
                models.push(serde_json::json!({
                    "id": model.id,
                    "note": if in_use { Some("in use".to_owned()) } else { model.label.clone() },
                    "price": price,
                }));
                values.push(format!("{} {}", row.id, model.id));
            }
            // Every provider, listing or not: a model it does not list yet,
            // or one it cannot list at all, is added by its id and saved.
            models.push(serde_json::json!({ "id": "+ add a model…" }));
            values.push(format!("{ADD_MODEL}{}", row.id));
            labels.push(format!("{} · + add a model…", row.id));
            if let Listed::Failed(why) | Listed::Refused(why) = &row.listed
                && !self.publisher.declared()
            {
                self.say(&format!("{}: {why}", row.id), TextStyle::Warning);
            }
            let (status, attention) =
                group_status(&row.listed, none_listed, &row.label, own_login.as_deref());
            groups.push(serde_json::json!({ "provider": row.id, "status": status, "attention": attention, "models": models }));
        }
        groups.push(serde_json::json!({
            "provider": "+",
            "status": "another provider",
            "models": [{ "id": "set up a provider (/providers)" }],
        }));
        values.push(ADD_PROVIDER.to_owned());
        labels.push("+ set up a provider (/providers)".to_owned());

        let picked = self
            .ask_element(
                "models",
                "models",
                serde_json::json!({ "groups": groups, "selected": selected }),
                &values,
                &labels,
                "Which model?",
            )
            .await?;
        if picked == ADD_PROVIDER {
            return Box::pin(self.providers(None)).await;
        }
        let (id, model) = if let Some(id) = picked.strip_prefix(ADD_MODEL) {
            let model = self.add_model(id, &rows).await?;
            (id.to_owned(), model)
        } else {
            let (id, model) = picked
                .split_once(' ')
                .ok_or_else(|| FlowError::Said(format!("`{picked}` is not a model")))?;
            (id.to_owned(), model.to_owned())
        };
        let settings = configured
            .into_iter()
            .find(|(c, _)| c == &id)
            .map(|(_, s)| s)
            .unwrap_or_default();
        self.use_model(&id, &model, settings)
    }

    /// Ask for a model id for `id`, add it to that provider's `models` in the
    /// user's config, and say whether the provider already has it.
    async fn add_model(&self, id: &str, rows: &[models::Listing]) -> Result<String, FlowError> {
        let model = self
            .type_in(&format!("Model id to add to {id}, as {id} names it"))
            .await?;
        let model = model.trim().to_owned();
        if model.is_empty() || model.contains(char::is_whitespace) {
            return Err(FlowError::Said(format!(
                "`{model}` is not a model id: one word, as {id} names it. `/model` to try again"
            )));
        }
        let mut user = self.config.user_config()?;
        user.add_model(id, &model);
        user.save()?;
        let listed = rows
            .iter()
            .find(|r| r.id == id)
            .and_then(|r| match &r.listed {
                Listed::Models(models) => Some(models.iter().any(|m| m.id == model)),
                _ => None,
            });
        if listed == Some(false) {
            self.say(
                &format!(
                    "{id} does not list `{model}` yet: it may need downloading on the server before a message can use it"
                ),
                TextStyle::Warning,
            );
        }
        Ok(model)
    }

    /// Save the choice and point the session at it.
    fn use_model(
        &self,
        id: &str,
        model: &str,
        settings: ProviderSettings,
    ) -> Result<String, FlowError> {
        let mut user = self.config.user_config()?;
        user.set_active(id, Some(model));
        user.save()?;
        let choice = ProviderChoice::Named {
            id: id.to_owned(),
            settings: settings.with("model", model),
        };
        self.switcher
            .switch(&choice, model)
            .map_err(|e| FlowError::Said(e.to_string()))?;
        // Said as a surface a client can read the model out of - the footer
        // names it - with the same sentence as markdown for any other client.
        let model_line = format!("{id} · {model}");
        let saved = user.path().display().to_string();
        let mut said = Surface::new(SurfaceKind::Custom {
            kind: SESSION.to_owned(),
            payload: serde_json::json!({ "model": model_line, "saved": saved }),
            fallback: Some(Box::new(Surface::new(SurfaceKind::Markdown {
                value: format!(
                    "Using **{model_line}** from the next message. Saved to `{saved}`.\n"
                ),
                complete: true,
            }))),
        });
        said.id = Some(SurfaceId::new());
        said.status = Some(Status::Done);
        self.publisher.surface(said);
        self.publisher.ui_model(Some(model_line));
        Ok(String::new())
    }
}

/// A step's surfaces under its title — "Set up Gemini · step 2 of 3" — which a
/// drawing client shows above the input (decision 0004).
pub(crate) fn titled(title: &str, children: Vec<Surface>) -> Surface {
    Surface::new(SurfaceKind::Stack {
        dir: StackDir::Column,
        title: Some(title.to_owned()),
        collapsed: false,
        children,
    })
}

/// The question or form a surface asks, looking inside a titled step.
fn asking(surface: &Surface) -> Option<&Surface> {
    match &surface.kind {
        SurfaceKind::Question { .. } | SurfaceKind::Form { .. } => Some(surface),
        SurfaceKind::Stack { children, .. } => children.iter().find_map(asking),
        _ => None,
    }
}

/// What a surface asked, in a few words.
fn asked(surface: &Surface) -> String {
    match &surface.kind {
        SurfaceKind::Stack { title, .. } => asking(surface)
            .map(asked)
            .filter(|a| !a.is_empty())
            .or_else(|| title.clone())
            .unwrap_or_default(),
        SurfaceKind::Question { prompt, .. } => prompt.clone(),
        SurfaceKind::Form { fields, .. } => fields
            .iter()
            .map(|f| f.label.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

/// A question and its answer, as one line. Choices are said by their label;
/// a secret field is said as dots and nothing else.
fn summary(surface: &Surface, answer: &serde_json::Value) -> String {
    match &surface.kind {
        SurfaceKind::Stack { .. } => asking(surface)
            .map(|inner| summary(inner, answer))
            .unwrap_or_default(),
        SurfaceKind::Question {
            prompt, choices, ..
        } => {
            let picked = text_of(answer).unwrap_or_default();
            let said = choices
                .iter()
                .find(|c| c.value == picked)
                .map_or(picked.clone(), |c| c.label.clone());
            format!("{prompt} {said}")
        }
        SurfaceKind::Form { fields, .. } => fields
            .iter()
            .map(|f| {
                let value = answer.get(&f.name).and_then(serde_json::Value::as_str);
                let shown = match (&f.kind, value) {
                    // `$VAR` names where the key is, and is no secret.
                    (FieldKind::Secret {}, Some(v)) if is_var(v) => v.trim().to_owned(),
                    (FieldKind::Secret {}, Some(v)) if !v.is_empty() => "••••••".to_owned(),
                    (FieldKind::Secret {}, _) => "none".to_owned(),
                    (_, Some(v)) if !v.is_empty() => v.to_owned(),
                    _ => "its default".to_owned(),
                };
                // The label up to its hint: "Endpoint", not the instructions.
                let name = f.label.split(" (").next().unwrap_or(&f.label);
                format!("{name}: {shown}")
            })
            .collect::<Vec<_>>()
            .join(" · "),
        _ => String::new(),
    }
}

/// The values a `multi` question's answer picked, however it was spelled:
/// `{"choices": [..]}`, a bare list, or one pick.
fn picks(answer: &serde_json::Value) -> Vec<serde_json::Value> {
    answer
        .get("choices")
        .or(Some(answer))
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_else(|| {
            text_of(answer)
                .map(serde_json::Value::String)
                .into_iter()
                .collect()
        })
}

/// A choice whose value and label differ.
fn choice_of(value: &str, label: &str) -> Choice {
    Choice {
        value: value.to_owned(),
        label: label.to_owned(),
    }
}

/// Whether a secret field's answer names a variable rather than holding a key.
fn is_var(value: &str) -> bool {
    matches!(
        orrery_harness::instance::KeyRef::parse(value),
        Some(orrery_harness::instance::KeyRef::Var(_))
    )
}

/// The text an answer carries, whichever way the client spelled it.
///
/// A question's pick arrives as `{"choice": v}` from a drawing client and as a
/// bare string from a script; free text as `{"text": t}`.
fn text_of(answer: &serde_json::Value) -> Option<String> {
    answer
        .as_str()
        .or_else(|| answer.get("choice").and_then(serde_json::Value::as_str))
        .or_else(|| answer.get("text").and_then(serde_json::Value::as_str))
        .map(str::to_owned)
}

/// A tool's question to the person (decision 0023), put up in the dock as a
/// flow's question is, and answered the same way.
struct FlowAsker(std::sync::Weak<Flows>);

#[async_trait]
impl orrery_ext_api::offer::PersonAsker for FlowAsker {
    async fn ask(&self, question: &str, choices: &[String]) -> Result<String, String> {
        let Some(flows) = self.0.upgrade() else {
            return Err("the session has ended".to_owned());
        };
        let answer = if choices.is_empty() {
            flows.type_in(question).await
        } else {
            let offered = choices
                .iter()
                .map(|c| Choice {
                    value: c.clone(),
                    label: c.clone(),
                })
                .collect();
            flows.choose(question, offered, None).await
        };
        answer.map_err(|e| match e {
            FlowError::Cancelled => "the person cancelled the question".to_owned(),
            FlowError::Said(why) => why,
        })
    }

    /// Every kind drawn (decision 0083 §1): a string, or a JSON string for
    /// `many` and `form`.
    async fn ask_kind(
        &self,
        params: &orrery_ext_api::wire::PersonAskParams,
    ) -> Result<String, String> {
        let Some(kind) = &params.kind else {
            return self.ask(&params.question, &params.choices).await;
        };
        let Some(flows) = self.0.upgrade() else {
            return Err("the session has ended".to_owned());
        };
        let answer = flows
            .ask_kind(&params.question, kind)
            .await
            .map_err(|e| match e {
                FlowError::Cancelled => "the person cancelled the question".to_owned(),
                FlowError::Said(why) => why,
            })?;
        Ok(match answer {
            serde_json::Value::String(text) => text,
            other => other.to_string(),
        })
    }
}

impl Flows {
    /// What lets a tool ask the person, through this session's questions.
    #[must_use]
    pub fn asker(self: &Arc<Self>) -> Arc<dyn orrery_ext_api::offer::PersonAsker> {
        Arc::new(FlowAsker(Arc::downgrade(self)))
    }
}

/// A provider's login, answered through the hub: a question by its choices, a
/// form field by field.
///
/// `title` is the step it runs as, put over each question it asks; `preset`
/// is a method already picked, which answers the login's own "which method"
/// question rather than asking it twice.
struct HubCtx<'a> {
    flows: &'a Flows,
    title: Option<String>,
    preset: Option<String>,
}

#[async_trait]
impl AuthCtx for HubCtx<'_> {
    async fn ask(&self, surface: Surface) -> Result<serde_json::Value, ProviderError> {
        let is_question = matches!(surface.kind, SurfaceKind::Question { .. });
        if let (SurfaceKind::Question { choices, .. }, Some(preset)) = (&surface.kind, &self.preset)
            && choices.iter().any(|c| &c.value == preset)
        {
            return Ok(serde_json::Value::String(preset.clone()));
        }
        let surface = match &self.title {
            Some(title) => titled(title, vec![surface]),
            None => surface,
        };
        let answer = self.flows.ask(surface).await.map_err(|e| match e {
            FlowError::Cancelled => ProviderError::Auth("cancelled".to_owned()),
            FlowError::Said(why) => ProviderError::Auth(why),
        })?;
        // A login reads a question's answer as the picked value, exactly as the
        // terminal's context hands it over.
        Ok(match (is_question, text_of(&answer)) {
            (true, Some(text)) => serde_json::Value::String(text),
            _ => answer,
        })
    }

    async fn notify(&self, mut surface: Surface) {
        surface.id.get_or_insert_with(SurfaceId::new);
        self.flows.publisher.surface(surface);
    }
}

/// What the input box is for while `surface` waits (decision 0004): its
/// mode, what the empty box says, what is being typed — the label drawn in the
/// box before the value — and the hint under it, which says what the keys do,
/// so the placeholder stays short enough for a narrow box.
struct InputAsk {
    mode: orrery_proto::InputMode,
    placeholder: &'static str,
    label: Option<String>,
    hint: &'static str,
}

/// See [`InputAsk`]. `multiline`: a `text` ask whose answer spans lines,
/// where Enter still sends, as in the composer (decision 0083 §1).
fn input_for(surface: &Surface, multiline: bool) -> InputAsk {
    use orrery_proto::InputMode;
    let ask = |mode, placeholder, label: Option<&str>, hint| InputAsk {
        mode,
        placeholder,
        label: label.map(str::to_owned),
        hint,
    };
    match &surface.kind {
        SurfaceKind::Question {
            choices,
            multi: true,
            ..
        } if !choices.is_empty() => ask(
            InputMode::Answer,
            "choose above",
            None,
            "↑↓ choose · space to tick · enter to send · esc cancel",
        ),
        SurfaceKind::Question { choices, .. } if !choices.is_empty() => ask(
            InputMode::Answer,
            "choose above",
            None,
            "↑↓ choose · enter · esc cancel",
        ),
        SurfaceKind::Question { .. } if multiline => ask(
            InputMode::Answer,
            "type your answer",
            None,
            "enter to send · shift+enter for a new line",
        ),
        SurfaceKind::Question { .. } => ask(
            InputMode::Answer,
            "type your answer",
            None,
            "enter to send · esc cancel",
        ),
        SurfaceKind::Form { fields, .. } => {
            let secrets: Vec<&Field> = fields
                .iter()
                .filter(|f| matches!(f.kind, FieldKind::Secret {}))
                .collect();
            // The box is labelled with what is typed into it: the one field,
            // or the one secret. A longer form labels no single field.
            let only = match (fields.as_slice(), secrets.as_slice()) {
                ([one], _) => Some(one.label.as_str()),
                (_, [one]) => Some(one.label.as_str()),
                _ => None,
            };
            if secrets.is_empty() {
                ask(
                    InputMode::Answer,
                    "type the value",
                    only,
                    if fields.len() > 1 {
                        "enter for the next field · esc cancel"
                    } else {
                        "enter to save · esc cancel"
                    },
                )
            } else {
                ask(
                    InputMode::Secret,
                    "masked, never kept",
                    only,
                    "paste the key · enter to save · esc cancel",
                )
            }
        }
        SurfaceKind::Stack { children, .. } => children
            .iter()
            .rev()
            .map(|c| input_for(c, multiline))
            .find(|a| a.mode != InputMode::Prompt)
            .unwrap_or_else(|| ask(InputMode::Answer, "esc to cancel", None, "esc cancel")),
        _ => ask(InputMode::Answer, "esc to cancel", None, "esc cancel"),
    }
}

/// A command's usage line when `input` leaves out a field its tool requires
/// (`required`, or `x-required` on the field), `None` when nothing is
/// missing: `usage: /code-reviewer <task> · task: What it should do`
/// (decision 0025 — a bare command no longer asks in a form).
fn usage_when_missing(
    command: &str,
    schema: &serde_json::Value,
    input: &serde_json::Value,
) -> Option<String> {
    let props = schema
        .get("properties")
        .and_then(serde_json::Value::as_object)?;
    let mut required: Vec<String> = schema
        .get("required")
        .and_then(serde_json::Value::as_array)
        .map(|r| {
            r.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    for (name, p) in props {
        if p.get("x-required").and_then(serde_json::Value::as_bool) == Some(true)
            && !required.contains(name)
        {
            required.push(name.clone());
        }
    }
    let given = |name: &str| match input.get(name) {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::String(s)) => !s.trim().is_empty(),
        Some(_) => true,
    };
    if required.iter().all(|r| given(r)) {
        return None;
    }
    let mut line = format!("usage: /{command}");
    for r in &required {
        line.push_str(&format!(" <{r}>"));
    }
    let said: Vec<String> = required
        .iter()
        .filter_map(|r| {
            let d = props.get(r)?.get("description")?.as_str()?;
            Some(format!("{r}: {d}"))
        })
        .collect();
    if !said.is_empty() {
        line.push_str(&format!(" · {}", said.join(" · ")));
    }
    Some(line)
}

/// What an action on a picker in the overlay answers: `choose` with the
/// option's index (or its value) picks it; `close` — Esc, or the chip that
/// opened it pressed again — cancels the question and nothing else
/// (decision 0005: Esc closes the overlay before it stops a turn).
fn element_answer(
    action: &str,
    value: &serde_json::Value,
    values: &[String],
) -> Result<String, FlowError> {
    if matches!(action, "close" | "cancel") {
        return Err(FlowError::Cancelled);
    }
    match value {
        serde_json::Value::Number(n) => n
            .as_u64()
            .and_then(|i| values.get(usize::try_from(i).ok()?))
            .cloned(),
        serde_json::Value::String(s) if values.contains(s) => Some(s.clone()),
        _ => None,
    }
    .ok_or_else(|| FlowError::Said(format!("`{value}` is not one of the options")))
}

/// The line under a provider in `/model`'s picker, and whether it needs the
/// person's attention: why it could not list, that it cannot, that it listed
/// none (the empty state), or its own label.
fn group_status(
    listed: &Listed,
    none_listed: bool,
    label: &str,
    own_login: Option<&str>,
) -> (String, bool) {
    match listed {
        Listed::Models(_) if !none_listed && own_login.is_some() => {
            (own_login.unwrap_or_default().to_owned(), false)
        }
        Listed::Failed(why) | Listed::Refused(why) => (why.clone(), true),
        Listed::CannotList => ("cannot list · add one by id".to_owned(), false),
        Listed::Models(_) if none_listed => ("lists no models · add one by id".to_owned(), false),
        Listed::Models(_) => (label.to_owned(), false),
    }
}

/// A first run's welcome: what stands in the way of a first prompt when nothing
/// is set up, and one static line naming the route that needs no key. Nothing
/// looks for the program here, so a first run costs nothing more.
fn first_run_props(mut props: serde_json::Value, has_provider: bool) -> serde_json::Value {
    if !has_provider && let Some(o) = props.as_object_mut() {
        o.insert(
            "warn".into(),
            "No provider yet. /providers to sign in before your first prompt.".into(),
        );
        o.insert(
            "hint".into(),
            serde_json::json!([
                ["Already use Claude Code? ", "d"],
                ["orrery install claude-code", ""],
                [" (experimental)", "d"],
            ]),
        );
    }
    props
}

/// Outside a flow (`busy` false), a cancelled token is replaced by a fresh one; inside
/// a flow it is kept, so a cancelled flow stays cancelled.
fn renew_if_stale(token: &mut CancellationToken, busy: bool) {
    if !busy && token.is_cancelled() {
        *token = CancellationToken::new();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_first_run_with_nothing_set_up_says_so_and_names_the_route() {
        let bare = || serde_json::json!({ "suggestions": [] });
        let shown = super::first_run_props(bare(), false);
        assert!(shown["warn"].as_str().unwrap().contains("/providers"));
        assert_eq!(shown["hint"][1][0], "orrery install claude-code");
        let set_up = super::first_run_props(bare(), true);
        assert!(set_up.get("warn").is_none() && set_up.get("hint").is_none());
    }

    #[test]
    fn a_login_command_group_says_whose_login_it_is() {
        use orrery_harness::models::Listed;
        let tail = "your Claude Code login · experimental";
        let listed = Listed::Models(vec![orrery_provider::ModelInfo::new("sonnet")]);
        assert_eq!(
            super::group_status(&listed, false, "Label", Some(tail)).0,
            tail
        );
        let refused = Listed::Refused("not logged in".to_owned());
        assert_eq!(
            super::group_status(&refused, true, "Label", Some(tail)),
            ("not logged in".to_owned(), true)
        );
    }

    /// A question asked outside a flow after an Esc is not closed by that Esc;
    /// inside a cancelled flow it is; a live token is never swapped (the Esc
    /// that comes while the question is up must still reach it).
    #[test]
    fn an_earlier_esc_does_not_close_a_question_asked_outside_a_flow() {
        use tokio_util::sync::CancellationToken;
        let stale = CancellationToken::new();
        stale.cancel();
        let mut t = stale.clone();
        super::renew_if_stale(&mut t, false);
        assert!(!t.is_cancelled(), "outside a flow: a fresh token");
        let mut t = stale.clone();
        super::renew_if_stale(&mut t, true);
        assert!(t.is_cancelled(), "inside a cancelled flow: still cancelled");
        let live = CancellationToken::new();
        let mut t = live.clone();
        super::renew_if_stale(&mut t, false);
        live.cancel();
        assert!(
            t.is_cancelled(),
            "a live token is the same token: a later Esc reaches it"
        );
    }

    /// Decision 0083 §1: the hint says what the keys do for each ask kind.
    #[test]
    fn the_hint_names_the_keys_of_a_multiline_or_many_ask() {
        let q = |choices: Vec<orrery_proto::Choice>, multi| {
            Surface::new(SurfaceKind::Question {
                prompt: "q".into(),
                choices,
                multi,
                free: false,
                default: None,
                deadline_ms: None,
            })
        };
        assert_eq!(
            super::input_for(&q(Vec::new(), false), true).hint,
            "enter to send · shift+enter for a new line"
        );
        assert_eq!(
            super::input_for(&q(Vec::new(), false), false).hint,
            "enter to send · esc cancel"
        );
        let two = vec![choice_of("a", "A"), choice_of("b", "B")];
        assert!(
            super::input_for(&q(two.clone(), true), false)
                .hint
                .contains("space to tick")
        );
        assert!(
            !super::input_for(&q(two, false), false)
                .hint
                .contains("space to tick")
        );
    }

    /// Decision 0025: a bare command never asks in a form; one missing a
    /// field its tool requires is refused with its usage line, and one
    /// given everything runs.
    #[test]
    fn a_command_missing_a_required_field_prints_its_usage() {
        let schema = serde_json::json!({
            "type": "object",
            "properties": { "task": { "type": "string", "description": "What it should do", "x-required": true } },
            "required": ["task"]
        });
        let usage = super::usage_when_missing("code-reviewer", &schema, &serde_json::json!({}))
            .expect("refused");
        assert_eq!(
            usage,
            "usage: /code-reviewer <task> · task: What it should do"
        );
        assert!(
            super::usage_when_missing(
                "code-reviewer",
                &schema,
                &serde_json::json!({ "task": "  " })
            )
            .is_some()
        );
        assert!(
            super::usage_when_missing(
                "code-reviewer",
                &schema,
                &serde_json::json!({ "task": "review it" })
            )
            .is_none()
        );
        let nothing = serde_json::json!({ "type": "object", "properties": {} });
        assert!(super::usage_when_missing("agents", &nothing, &serde_json::json!({})).is_none());
    }

    use super::*;

    /// The `/model` picker: a choice picks the row, and Esc (`close`)
    /// cancels the question — the overlay is taken either way.
    #[test]
    fn a_picker_answers_a_choice_and_closes_on_esc() {
        let values = vec!["gemini a".to_owned(), "gemini b".to_owned()];
        assert_eq!(
            element_answer("choose", &serde_json::json!(1), &values).ok(),
            Some("gemini b".to_owned())
        );
        assert_eq!(
            element_answer("choose", &serde_json::json!("gemini a"), &values).ok(),
            Some("gemini a".to_owned())
        );
        assert!(matches!(
            element_answer("close", &serde_json::Value::Null, &values),
            Err(FlowError::Cancelled)
        ));
        assert!(matches!(
            element_answer("choose", &serde_json::json!(9), &values),
            Err(FlowError::Said(_))
        ));
    }

    #[test]
    fn a_provider_that_lists_no_models_says_so() {
        let empty = Listed::Models(Vec::new());
        assert_eq!(
            group_status(&empty, true, "gemini", None),
            ("lists no models · add one by id".to_owned(), false)
        );
        assert_eq!(
            group_status(&empty, false, "gemini", None),
            ("gemini".to_owned(), false)
        );
        assert_eq!(
            group_status(&Listed::Failed("offline".into()), true, "x", None),
            ("offline".to_owned(), true)
        );
    }

    #[test]
    fn an_answer_is_read_however_it_was_spelled() {
        assert_eq!(text_of(&serde_json::json!("a")).as_deref(), Some("a"));
        assert_eq!(
            text_of(&serde_json::json!({ "choice": "b" })).as_deref(),
            Some("b")
        );
        assert_eq!(
            text_of(&serde_json::json!({ "text": "c" })).as_deref(),
            Some("c")
        );
        assert_eq!(text_of(&serde_json::json!({})), None);
    }

    #[test]
    fn a_titled_step_is_summed_up_by_what_it_asked() {
        let form = Surface::new(SurfaceKind::Form {
            fields: vec![Field {
                name: "apiKey".to_owned(),
                label: "Acme API key".to_owned(),
                kind: FieldKind::Secret {},
                required: true,
                default: None,
            }],
            submit: "Check".to_owned(),
        });
        let step = titled("Set up Acme · step 1 of 2", vec![form]);
        assert_eq!(asked(&step), "Acme API key");
        assert_eq!(
            summary(&step, &serde_json::json!({ "apiKey": "sk-1" })),
            "Acme API key: ••••••"
        );
        assert_eq!(
            summary(&step, &serde_json::json!({ "apiKey": "$ACME_KEY" })),
            "Acme API key: $ACME_KEY",
            "a variable's name is no secret"
        );
    }
}
