//! `/model`, `/login`, `/help` and first-run onboarding: conversations the host
//! has with whoever is driving, one surface at a time.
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
//! Providers and the model in use: the user layer, `~/.orrery/config.toml`,
//! through [`orrery_config::UserConfig`]. Keys: the provider's own login, which
//! writes the credential file beside it. Nothing a person types into a secret
//! field is published, logged or written anywhere else.
//!
//! Implementation plan: `harness/docs/plans/21-onboarding-and-model-switching.md`.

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
    Choice, Field, FieldKind, Status, Surface, SurfaceId, SurfaceKind, TextStyle, TurnId, Usage,
};
use orrery_provider::{AuthCtx, AuthState, ProviderError};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::session::{Publisher, Switcher};

mod commands;
mod manage;

pub use commands::{Command, CommandRegistry};

/// The custom surface kind a change of model is published as.
pub const SESSION: &str = "orrery.session";

/// A choice's value that means "set up another provider" in the model list.
const ADD_PROVIDER: &str = "\u{0}login";
/// A choice's value prefix that means "type this provider's model id".
const TYPE_MODEL: &str = "\u{0}type ";
/// The choice that adds a model id to a provider and saves it.
const ADD_MODEL: &str = "\u{0}add ";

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
    /// The profile asked for, if any.
    pub profile: Option<String>,
    /// Where the user layer lives. `None` when no home directory is known,
    /// which leaves nowhere to save a choice.
    pub user_dir: Option<PathBuf>,
}

impl ConfigSource {
    /// Resolve the layers again. Trust was decided when the session opened
    /// and is read back from the store; nothing here asks.
    fn resolve(&self) -> Result<ResolvedConfig, FlowError> {
        let mut paths = ConfigPaths::for_workspace(&self.workspace);
        paths.user_dir.clone_from(&self.user_dir);
        let mut ctx = StartupCtx::new(paths);
        if let Some(profile) = &self.profile {
            ctx = ctx.with_profile(profile.clone());
        }
        Ok(orrery_config::resolve(&ctx)?)
    }

    fn user_config(&self) -> Result<UserConfig, FlowError> {
        let dir = self.user_dir.as_ref().ok_or_else(|| {
            FlowError::Said(
                "there is no home directory to save a choice in; name a provider with `--provider <id>:<model>` instead".to_owned(),
            )
        })?;
        Ok(UserConfig::open(dir.join(orrery_config::CONFIG_FILE))?)
    }
}

/// The flows one session runs, and the answers they are waiting for.
pub struct Flows {
    publisher: Arc<Publisher>,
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
}

impl std::fmt::Debug for Flows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Flows")
            .field("running", &self.running.load(Ordering::SeqCst))
            .finish_non_exhaustive()
    }
}

impl Flows {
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
        Arc::new(Self {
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
        })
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

    /// Start a command. Returns at once; the flow runs on the kernel's runtime.
    pub fn command(self: &Arc<Self>, name: &str, args: Option<serde_json::Value>) {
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
            this.run(&name, arg.as_deref().filter(|a| !a.is_empty()), true)
                .await;
        });
    }

    /// Open a flow the person did not type: the picker a prompt with no model
    /// opens. Nothing is echoed, because nothing was said.
    pub fn open(self: &Arc<Self>, name: &str) {
        let name = name.to_owned();
        let this = Arc::clone(self);
        self.handle.spawn(async move {
            this.run(&name, None, false).await;
        });
    }

    /// An answer to a surface a flow put up. False when nothing was waiting on
    /// it — a stale click, or a surface that was never a flow's.
    pub fn intent(&self, surface: SurfaceId, value: serde_json::Value) -> bool {
        let sender = self
            .waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&surface);
        sender.is_some_and(|tx| tx.send(value).is_ok())
    }

    /// An action on a node a flow put up (decision 0002). False when nothing
    /// was waiting on it — a stale key, or a node that was never a flow's.
    pub fn ui_intent(&self, node: &str, action: &str, value: serde_json::Value) -> bool {
        let sender = self
            .waiting_nodes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(node);
        sender.is_some_and(|tx| tx.send((action.to_owned(), value)).is_ok())
    }

    /// Put a node in the thread and wait for an action on it, or for Esc.
    /// The node is taken away either way: it was a question, and is over.
    #[allow(dead_code, reason = "the flows still ask with question surfaces; moving them to nodes changes what scripts send, and waits on a decision")]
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
        let cancel = self
            .cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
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
        self.publisher
            .ui_status(orrery_proto::AgentState::Loading, "working", Some("esc to cancel"));
        answer
    }

    /// Stop the flow in flight, if there is one.
    pub fn cancel(&self) {
        self.cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .cancel();
    }

    /// The first thing an interactive session shows, and what follows it.
    ///
    /// Always the banner. Then, when nothing is set up, the login flow; when
    /// providers are set up but none is in use, the model picker.
    pub fn start(self: &Arc<Self>, version: &str, trusted: bool) {
        let this = Arc::clone(self);
        let version = version.to_owned();
        self.handle.spawn(async move {
            // The banner is the document's now (decision 0002), not a run.
            this.declare(&version, trusted);
            let next = match (this.switcher.current(), this.config.resolve()) {
                (Some(_), _) | (None, Err(_)) => None,
                (None, Ok(resolved)) => {
                    let set_up = orrery_harness::configured_providers(
                        &resolved.values,
                        &resolved.profile.name,
                    );
                    Some(if set_up.is_empty() { "login" } else { "model" })
                }
            };
            if let Some(name) = next {
                this.run(name, None, false).await;
            }
        });
    }

    /// The screen (decision 0002): the layout, the banner, an empty thread,
    /// the input and the footer, declared before anything is asked.
    pub fn declare(&self, version: &str, trusted: bool) {
        let commands = self.commands.specs();
        self.publisher.declare(crate::view::View::new(
            crate::view::Banner {
                name: "Orrery".to_owned(),
                version: version.to_owned(),
                workspace: self.config.workspace.display().to_string(),
                trusted,
                model: self
                    .switcher
                    .current()
                    .map(|(id, model)| format!("{id} · {model}")),
            },
            commands,
        ));
    }

    /// One flow, in its run envelope, to its end. `echo` when the person typed
    /// it: the line goes above the run, as a message's does.
    async fn run(self: &Arc<Self>, name: &str, arg: Option<&str>, echo: bool) {
        let turn = TurnId::new();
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

        self.publisher.turn_started(turn);
        if echo {
            let line = match (name, arg) {
                ("shell", Some(arg)) => format!("!{arg}"),
                (name, Some(arg)) => format!("/{name} {arg}"),
                (name, None) => format!("/{name}"),
            };
            self.publisher.ui_echo(turn, &line);
        }
        self.publisher
            .ui_status(orrery_proto::AgentState::Loading, "working", Some("esc to cancel"));
        let outcome = match self.commands.find(name) {
            Some(command) => command.run(self, arg).await,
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
        self.publisher.turn_settled(turn, Usage::default());
        self.running.store(false, Ordering::SeqCst);
    }

    /// A line of text on the run, told rather than asked.
    fn say(&self, text: &str, style: TextStyle) {
        let mut surface = Surface::new(SurfaceKind::Text {
            value: text.to_owned(),
            style: Some(style),
        });
        surface.id = Some(SurfaceId::new());
        surface.status = Some(Status::Done);
        self.publisher.surface(surface);
    }

    /// Put a surface up and wait for its answer, or for Esc.
    async fn ask(&self, mut surface: Surface) -> Result<serde_json::Value, FlowError> {
        let id = SurfaceId::new();
        surface.id = Some(id);
        surface.status = Some(Status::Pending);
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
        let (mode, placeholder) = input_for(&surface);
        self.publisher.ui_input(mode, placeholder);
        let cancel = self
            .cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let answer = tokio::select! {
            answer = rx => answer.map_err(|_| FlowError::Cancelled),
            () = cancel.cancelled() => Err(FlowError::Cancelled),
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
        self.publisher
            .ui_status(orrery_proto::AgentState::Loading, "working", Some("esc to cancel"));
        answer
    }

    /// A choice, as the value of the picked [`Choice`].
    async fn choose(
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
                    "`{only}` is not set up; `/login {only}` sets it up"
                )));
            }
        }
        if configured.is_empty() {
            self.say(
                "No provider is set up yet. Pick one to add.",
                TextStyle::Muted,
            );
            return Box::pin(self.login(None)).await;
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
        let mut choices = Vec::new();
        for row in &rows {
            for model in row.offered() {
                let in_use = current
                    .as_ref()
                    .is_some_and(|(id, m)| id == &row.id && m == &model.id);
                let label = match (&model.label, in_use) {
                    (Some(label), true) => format!("{} · {}  ({label}) — in use", row.id, model.id),
                    (Some(label), false) => format!("{} · {}  ({label})", row.id, model.id),
                    (None, true) => format!("{} · {} — in use", row.id, model.id),
                    (None, false) => format!("{} · {}", row.id, model.id),
                };
                choices.push(Choice {
                    value: format!("{} {}", row.id, model.id),
                    label,
                });
            }
            if let Listed::Failed(why) | Listed::Refused(why) = &row.listed {
                self.say(&format!("{}: {why}", row.id), TextStyle::Warning);
            }
            // Every provider, listing or not: a model it does not list yet,
            // or one it cannot list at all, is added by its id and saved.
            choices.push(Choice {
                value: format!("{ADD_MODEL}{}", row.id),
                label: format!("{} · + add a model…", row.id),
            });
        }
        choices.push(Choice {
            value: ADD_PROVIDER.to_owned(),
            label: "+ add a provider (/login)".to_owned(),
        });

        let default = current.map(|(id, m)| format!("{id} {m}"));
        let picked = self.choose("Which model?", choices, default).await?;
        if picked == ADD_PROVIDER {
            return Box::pin(self.login(None)).await;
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
        let listed = rows.iter().find(|r| r.id == id).and_then(|r| match &r.listed {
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
            fallback: Box::new(Surface::new(SurfaceKind::Markdown {
                value: format!(
                    "Using **{model_line}** from the next message. Saved to `{saved}`.\n"
                ),
                complete: true,
            })),
        });
        said.id = Some(SurfaceId::new());
        said.status = Some(Status::Done);
        self.publisher.surface(said);
        self.publisher.ui_model(Some(model_line));
        Ok(String::new())
    }

    /// `/login`: pick a provider from everything this build has, set it up,
    /// sign in if it takes a key, then pick one of its models.
    async fn login(&self, only: Option<&str>) -> Result<String, FlowError> {
        let resolved = self.config.resolve()?;
        let configured =
            orrery_harness::configured_providers(&resolved.values, &resolved.profile.name);
        let defs: Vec<_> = orrery_harness::features::providers()
            .into_iter()
            // The fixture replays a file; it is a testing facility, not
            // something a person signs in to.
            .filter(|d| d.id != "fixture")
            .collect();
        if defs.is_empty() {
            return Err(FlowError::Said(
                "this build has no model providers: build it with one (`cargo build -p orrery-cli --features <provider>`)".to_owned(),
            ));
        }

        let id = match only {
            Some(id) => id.to_owned(),
            None => {
                let choices = defs
                    .iter()
                    .map(|d| {
                        let set_up = configured.iter().any(|(c, _)| c == &d.id);
                        let key = if d.auth.is_some() {
                            " · takes a key"
                        } else {
                            ""
                        };
                        let mark = if set_up { " ✓" } else { "" };
                        Choice {
                            value: d.id.clone(),
                            label: format!("{}{mark} — {}{key}", d.id, d.label),
                        }
                    })
                    .collect();
                self.choose("Which provider?", choices, None).await?
            }
        };
        let def = orrery_harness::features::provider(&id).ok_or_else(|| {
            FlowError::Said(format!(
                "this build has no `{id}` provider. It has: {}",
                orrery_harness::features::provider_ids()
            ))
        })?;
        let mut settings = configured
            .iter()
            .find(|(c, _)| c == &id)
            .map(|(_, s)| s.clone())
            .unwrap_or_default();

        // The endpoint. Empty keeps the provider's own default, which is the
        // one place that default is known; core does not guess it.
        // Anything else is asked again: a word typed into this field was
        // saved as the endpoint once, and every request after it went nowhere.
        let base_url = loop {
            let answer = self
                .ask(Surface::new(SurfaceKind::Form {
                    fields: vec![Field {
                        name: "baseUrl".to_owned(),
                        label: "Endpoint (Enter keeps its default)".to_owned(),
                        kind: FieldKind::Text {},
                        required: false,
                        default: settings.base_url().filter(|u| is_url(u)).map(str::to_owned),
                    }],
                    submit: "Next".to_owned(),
                }))
                .await?;
            let typed = answer
                .get("baseUrl")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
                .to_owned();
            if typed.is_empty() || is_url(&typed) {
                break typed;
            }
            self.say(
                &format!("`{typed}` is not an endpoint: it starts with http:// or https://, e.g. http://localhost:8080/v1"),
                TextStyle::Warning,
            );
        };
        settings = rebuild(&settings, "base_url", &base_url);

        // The key, when this provider takes one: its own login, answered
        // through the same surfaces. A key already held is not asked again.
        if def.auth.is_some() {
            let auth =
                orrery_harness::features::named_auth(&id, &settings, self.switcher.state_dir())
                    .map_err(|e| FlowError::Said(e.to_string()))?;
            let ready = matches!(auth.state().await?, AuthState::Ready { .. });
            let again = if ready {
                self.choose(
                    &format!("{id} already has a key."),
                    vec![
                        Choice {
                            value: "keep".to_owned(),
                            label: "keep it".to_owned(),
                        },
                        Choice {
                            value: "again".to_owned(),
                            label: "sign in again".to_owned(),
                        },
                    ],
                    Some("keep".to_owned()),
                )
                .await?
                    == "again"
            } else {
                true
            };
            if again {
                let ctx = HubCtx { flows: self };
                match auth.login(&ctx).await {
                    Ok(AuthState::Ready { .. } | AuthState::Anonymous) => {}
                    Ok(other) => {
                        return Err(FlowError::Said(format!(
                            "{id} is not signed in: {}",
                            serde_json::to_string(&other).unwrap_or_default()
                        )));
                    }
                    Err(ProviderError::Auth(why)) if why.contains("cancel") => {
                        return Err(FlowError::Cancelled);
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        }

        // And one of its models, which is what makes it usable.
        let row = models::list_one(
            &id,
            &settings,
            &[],
            self.switcher.state_dir(),
            models::DEFAULT_TIMEOUT,
        )
        .await;
        // A key that was just typed and is refused is not a key to keep: take
        // it back and say so, rather than go on to a model nothing can reach.
        if let Listed::Refused(why) = &row.listed {
            if let Ok(auth) =
                orrery_harness::features::named_auth(&id, &settings, self.switcher.state_dir())
            {
                let _ = auth.logout().await;
            }
            return Err(FlowError::Said(format!(
                "{id} refused the key ({why}); nothing was saved. `/login {id}` to try again"
            )));
        }
        // Nothing answering at that endpoint is not a provider to save: say
        // where it looked, and what to do.
        if let Listed::Failed(why) = &row.listed {
            let at = if base_url.is_empty() {
                "its default endpoint".to_owned()
            } else {
                format!("`{base_url}`")
            };
            return Err(FlowError::Said(format!(
                "{id} did not answer at {at} ({why}); nothing was saved. Start it, or `/login {id}` with the endpoint it listens on"
            )));
        }
        let mut user = self.config.user_config()?;
        user.upsert_provider(&id, &[("baseUrl", base_url.as_str())]);
        user.save()?;
        let offered = row.offered();
        let model = if offered.is_empty() {
            self.type_in(&format!("Model id for {id}")).await?
        } else {
            let mut choices: Vec<Choice> = offered
                .iter()
                .map(|m| Choice {
                    value: m.id.clone(),
                    label: m
                        .label
                        .as_ref()
                        .map_or_else(|| m.id.clone(), |l| format!("{}  ({l})", m.id)),
                })
                .collect();
            choices.push(Choice {
                value: TYPE_MODEL.to_owned(),
                label: "type a model id…".to_owned(),
            });
            let picked = self
                .choose(
                    &format!("Which {id} model?"),
                    choices,
                    row.configured.clone(),
                )
                .await?;
            if picked == TYPE_MODEL {
                self.type_in(&format!("Model id for {id}")).await?
            } else {
                picked
            }
        };
        self.use_model(&id, &model, settings)
    }
}

/// What a surface asked, in a few words.
fn asked(surface: &Surface) -> String {
    match &surface.kind {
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
                    (FieldKind::Secret {}, Some(v)) if !v.is_empty() => "••••••".to_owned(),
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

/// Whether a string can be an endpoint: an `http` or `https` URL with a host.
fn is_url(text: &str) -> bool {
    ["http://", "https://"].iter().any(|scheme| {
        text.strip_prefix(scheme)
            .is_some_and(|rest| !rest.is_empty())
    })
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

/// The same settings with one key set, or removed when `value` is empty.
fn rebuild(settings: &ProviderSettings, key: &str, value: &str) -> ProviderSettings {
    let mut out: ProviderSettings = settings.iter().filter(|(k, _)| *k != key).collect();
    if !value.is_empty() {
        out = out.with(key, value);
    }
    out
}

/// A provider's login, answered through the hub.
///
/// What `orrery auth login` does with stdin, done with surfaces: a question by
/// its choices, a form field by field. The provider's flow is the same code
/// either way.
struct HubCtx<'a> {
    flows: &'a Flows,
}

#[async_trait]
impl AuthCtx for HubCtx<'_> {
    async fn ask(&self, surface: Surface) -> Result<serde_json::Value, ProviderError> {
        let is_question = matches!(surface.kind, SurfaceKind::Question { .. });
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

/// What the input box is for while `surface` waits, and what it says.
fn input_for(surface: &Surface) -> (orrery_proto::InputMode, &'static str) {
    use orrery_proto::InputMode;
    match &surface.kind {
        SurfaceKind::Question { choices, .. } if !choices.is_empty() => (
            InputMode::Answer,
            "↑↓ to choose · enter to select · esc to cancel",
        ),
        SurfaceKind::Question { .. } => (
            InputMode::Answer,
            "type your answer · enter to send · esc to cancel",
        ),
        SurfaceKind::Form { fields, .. }
            if fields.iter().any(|f| matches!(f.kind, FieldKind::Secret {})) =>
        {
            (
                InputMode::Secret,
                "type the value · it is masked and never kept · esc to cancel",
            )
        }
        SurfaceKind::Form { .. } => (
            InputMode::Answer,
            "type the value · enter for the next field · esc to cancel",
        ),
        SurfaceKind::Stack { children, .. } => children
            .iter()
            .rev()
            .map(input_for)
            .find(|(mode, _)| *mode != InputMode::Prompt)
            .unwrap_or((InputMode::Answer, "esc to cancel")),
        _ => (InputMode::Answer, "esc to cancel"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn only_a_url_is_an_endpoint() {
        assert!(is_url("http://localhost:8080/v1"));
        assert!(is_url("https://api.example.com"));
        assert!(!is_url("hi"));
        assert!(!is_url("http://"));
        assert!(!is_url("localhost:8080"));
    }

    #[test]
    fn an_empty_endpoint_removes_the_key() {
        let s = ProviderSettings::new()
            .with("model", "m")
            .with("base_url", "http://x");
        let cleared = rebuild(&s, "base_url", "");
        assert_eq!(cleared.base_url(), None);
        assert_eq!(cleared.model(), Some("m"));
        assert_eq!(
            rebuild(&s, "base_url", "http://y").base_url(),
            Some("http://y")
        );
    }
}
