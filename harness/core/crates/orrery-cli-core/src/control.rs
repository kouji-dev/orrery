//! The kernel's side of the control RPC.
//!
//! `session.attach`, `turn.submit`, `turn.cancel`, `consent.answer` and
//! `intent` arrive here whichever listener carried them — a pipe frame, a
//! `POST /control`, or a plain call in-process. One implementation, because
//! "no privileged client" is a claim about code paths.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md` task 4.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use orrery_harness::Harness;
use orrery_proto::{InputSource, Request, SendResult, SendTarget, Sender, TurnId, UserInput};
use orrery_transport::listener::ControlHandler;
use orrery_transport::{Hub, TransportError};
use tokio_util::sync::CancellationToken;

use crate::flows::{ConfigSource, Flows};
use crate::session::{Publisher, Session};

/// One session's control surface.
pub struct KernelControl {
    harness: Arc<Harness>,
    publisher: Arc<Publisher>,
    hub: Hub,
    handle: tokio::runtime::Handle,
    running: Arc<std::sync::Mutex<HashMap<TurnId, CancellationToken>>>,
    /// The run in flight, which input joins instead of starting another
    /// (decision 0008).
    current: Arc<std::sync::Mutex<Option<TurnId>>>,
    /// How many turns are in flight. A flow will not start beside one.
    turns: Arc<AtomicUsize>,
    /// `/model`, `/providers`, `/help`, when this session can run them.
    flows: Option<Arc<Flows>>,
    /// What clients watch (decision 0016), by the id `state.watch` answered.
    watches: std::sync::Mutex<HashMap<u64, orrery_ext_api::offer::Disposer>>,
    next_watch: std::sync::atomic::AtomicU64,
    /// Runs whose agents are closing (decision 0014 §6): cancelling one of
    /// these again forces the close.
    closing: Arc<std::sync::Mutex<HashMap<TurnId, CancellationToken>>>,
    /// The `/extensions` list on screen, if it is open (plan 39 T3.5).
    extensions: Arc<crate::ext_view::Screen>,
    /// Itself, for work that outlives a call: an MCP prompt fetched before
    /// its run starts.
    me: std::sync::OnceLock<std::sync::Weak<Self>>,
    /// The workspace root a `link` path resolves in; `None` without flows.
    workspace: Option<std::path::PathBuf>,
    /// Where the flows read configuration; what an act on `/extensions` writes.
    config: Option<ConfigSource>,
    /// An act on `/extensions` is running: one batch at a time.
    acting: Arc<std::sync::atomic::AtomicBool>,
    /// [`KernelControl::end`] was called: nothing starts here any more.
    ended: std::sync::atomic::AtomicBool,
}

impl std::fmt::Debug for KernelControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KernelControl").finish_non_exhaustive()
    }
}

impl KernelControl {
    /// A control surface over a built session, able to run commands:
    /// `/model`, `/providers`, `/help`. Every host has them now — the linked
    /// client, an external one and `serve` alike (decision 0002).
    ///
    /// `config` is where those read and write settings: the workspace and
    /// profile the session was opened with.
    #[must_use]
    pub fn with_flows(session: &Session, config: ConfigSource) -> Arc<Self> {
        Self::build(session, Some(config))
    }

    fn build(session: &Session, config: Option<ConfigSource>) -> Arc<Self> {
        let workspace = config.as_ref().map(|c| c.workspace.clone());
        let config_source = config.clone();
        let turns = Arc::new(AtomicUsize::new(0));
        let flows = config.map(|config| {
            Flows::new(
                session.publisher(),
                session.switcher(),
                config,
                session.handle(),
                turns.clone(),
            )
        });
        if let Some(flows) = &flows {
            flows.set_offers(
                session.harness().offers().clone(),
                session.harness().tool_commands(),
            );
            // A tool may ask the person (decision 0023): there is one here.
            session.harness().offers().set_asker(flows.asker());
        }
        let control = Arc::new(Self {
            harness: session.harness(),
            publisher: session.publisher(),
            hub: session.hub(),
            handle: session.handle(),
            running: Arc::new(std::sync::Mutex::new(HashMap::new())),
            current: Arc::new(std::sync::Mutex::new(None)),
            turns,
            flows,
            watches: std::sync::Mutex::new(HashMap::new()),
            next_watch: std::sync::atomic::AtomicU64::new(1),
            closing: Arc::new(std::sync::Mutex::new(HashMap::new())),
            extensions: Arc::new(crate::ext_view::Screen::default()),
            me: std::sync::OnceLock::new(),
            workspace,
            config: config_source,
            acting: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            ended: std::sync::atomic::AtomicBool::new(false),
        });
        let _ = control.me.set(Arc::downgrade(&control));
        // What extensions reach late (plan 40 W3.3): this session's run, and
        // its screen — or, with none declared, stderr and the frames.
        let ports = control.harness.ports();
        ports.set_run(Arc::new(ControlRun(Arc::downgrade(&control))));
        ports.set_ui(control.publisher.clone());
        // An MCP server's prompts are typeable as `/mcp.<server>.<prompt>`
        // (decision 0084 §4): asked once, off the caller's path.
        if let Some(flows) = &control.flows {
            let (harness, flows) = (Arc::clone(&control.harness), Arc::clone(flows));
            control.handle.spawn(async move {
                flows.set_mcp_prompts(harness.mcp_prompts().await);
            });
        }
        // A sub-agent's report reaching an idle main starts main's next turn
        // (decision 0032 §1). Weak: the tree must not keep the host alive.
        let weak = Arc::downgrade(&control);
        control
            .harness
            .agents()
            .set_main_waker(Arc::new(move |wake| {
                weak.upgrade().is_some_and(|c| c.wake(wake))
            }));
        // A continued session whose agents outlived main's last run (decision
        // 0032): they carry on now, and their reports wake main here.
        let (harness, weak) = (Arc::clone(&control.harness), Arc::downgrade(&control));
        control.handle.spawn(async move {
            harness
                .continue_agents(|wake| weak.upgrade().is_some_and(|c| c.wake(wake)))
                .await;
        });
        control
    }

    /// A report (or an agent's message) for main while main is idle
    /// (decision 0032 §1): it joins a run just starting, or opens a turn of
    /// its own, led by `sub-1 finished · …`. `false` while a flow holds the
    /// screen, no model is set up or a run is starting: it waits for that
    /// (or main's next) turn instead.
    pub fn wake(&self, wake: &orrery_agents::Wake) -> bool {
        if self.ended.load(Ordering::SeqCst) {
            return false;
        }
        if self
            .flows
            .as_ref()
            .is_some_and(|f| f.busy() || f.needs_setup())
        {
            return false;
        }
        let current = self.current.lock().expect("current run").is_some();
        let joined = current
            && self.harness.send(
                UserInput::text(wake.text.clone()),
                InputSource::Agent {
                    id: wake.from.clone(),
                },
                SendTarget::Steer,
            );
        if joined {
            self.publisher.note(&wake.headline);
        } else if current {
            // A run just starting has no inbox yet (extensions are picked up
            // first): a second run would find the branch busy and lose the
            // report, so it is queued for that one's `begin_run`.
            return false;
        } else {
            self.start_led(wake.text.clone(), Some(wake.headline.clone()));
        }
        true
    }

    /// The harness this control drives.
    #[must_use]
    pub fn harness(&self) -> &Arc<Harness> {
        &self.harness
    }

    /// Start the extensions that subscribe to the run's events (decision
    /// 0074 §4): once the first frame is drawn, or the session is open for
    /// clients. Returns at once.
    pub fn start_subscribers(&self) {
        let harness = Arc::clone(&self.harness);
        self.handle
            .spawn(async move { harness.start_subscribers().await });
    }

    /// `/mcp.<server>.<prompt> [args]`: the prompt filled in by its server,
    /// sent as the next message, under the line that asked for it.
    fn mcp_prompt(&self, name: &str, args: Option<&serde_json::Value>) -> bool {
        let Some(command) = self.flows.as_ref().and_then(|f| f.mcp_prompt(name)) else {
            return false;
        };
        let typed = args
            .and_then(|a| {
                a.as_str()
                    .map(str::to_owned)
                    .or_else(|| a.get("arg").and_then(|v| v.as_str()).map(str::to_owned))
            })
            .unwrap_or_default();
        let line = format!("/{name} {typed}").trim_end().to_owned();
        let (harness, publisher, me) = (
            Arc::clone(&self.harness),
            Arc::clone(&self.publisher),
            self.me.get().cloned(),
        );
        self.handle.spawn(async move {
            let filled = match command.arguments(&typed) {
                Ok(arguments) => harness
                    .mcp_prompt(&command.server, &command.prompt.name, arguments)
                    .await
                    .map(|v| prompt_text(&v)),
                Err(usage) => Err(usage),
            };
            match (filled, me.and_then(|w| w.upgrade())) {
                (Ok(text), Some(control)) => {
                    control.start_input(UserInput::text(text), Some(line));
                }
                (Err(why), _) => {
                    let turn = TurnId::new();
                    publisher.turn_started(turn);
                    publisher.error("mcp.prompt", &format!("`{line}`: {why}"), false);
                    publisher.turn_settled(turn, orrery_proto::Usage::default());
                }
                (Ok(_), None) => {}
            }
        });
        true
    }

    /// `/skill:<name> [args]` (decision 0117 §4): the skill's text and the
    /// arguments, as the next message, under the line that asked for it. A
    /// person's route: it reaches a skill hidden from the model.
    /// An ACP agent's own command (decision 0126 §4): the line goes to the
    /// agent as typed, which is how ACP runs one.
    fn agent_command(&self, name: &str, args: Option<&serde_json::Value>) -> bool {
        if !self.publisher.is_agent_command(name) {
            return false;
        }
        let typed = args
            .and_then(|a| {
                a.as_str()
                    .map(str::to_owned)
                    .or_else(|| a.get("arg").and_then(|v| v.as_str()).map(str::to_owned))
            })
            .unwrap_or_default();
        let line = format!("/{} {typed}", name.trim_start_matches('/'))
            .trim_end()
            .to_owned();
        if let Some(control) = self.me.get().and_then(std::sync::Weak::upgrade) {
            control.start_input(UserInput::text(line.clone()), Some(line));
        }
        true
    }

    fn skill_command(
        &self,
        name: &str,
        args: Option<&serde_json::Value>,
        shown: Option<&str>,
    ) -> bool {
        let Some(skill) = name.strip_prefix("skill:") else {
            return false;
        };
        let typed = args
            .and_then(|a| {
                a.as_str()
                    .map(str::to_owned)
                    .or_else(|| a.get("arg").and_then(|v| v.as_str()).map(str::to_owned))
            })
            .unwrap_or_default();
        let line = format!("/{} {typed}", shown.unwrap_or(name))
            .trim_end()
            .to_owned();
        match self
            .harness
            .skills()
            .load_for(&self.harness.scope().agent, skill)
        {
            Ok(loaded) => {
                let text = crate::session::skill_message(&loaded, &typed);
                if let Some(body) = &loaded.body {
                    self.harness.skills().queue_for_log(
                        &self.harness.scope().agent,
                        &loaded.name,
                        format!(
                            "Skill {} (its folder: {}):\n{body}",
                            loaded.name, loaded.folder
                        ),
                    );
                }
                self.publisher.load_with_next_run(loaded);
                if let Some(control) = self.me.get().and_then(std::sync::Weak::upgrade) {
                    control.start_input(UserInput::text(text), Some(line));
                }
            }
            Err(why) => {
                let turn = TurnId::new();
                self.publisher.turn_started(turn);
                self.publisher
                    .error("skill", &format!("`{line}`: {why}"), false);
                self.publisher
                    .turn_settled(turn, orrery_proto::Usage::default());
            }
        }
        true
    }

    /// The flows, for the command that opens the session to start them.
    #[must_use]
    pub fn flows(&self) -> Option<&Arc<Flows>> {
        self.flows.as_ref()
    }

    /// Run a command, as the in-process client. Refused in words when this
    /// session has no flows.
    pub fn command(&self, name: &str, args: Option<serde_json::Value>) {
        self.command_from(&Sender::local(), name, args);
    }

    /// Run a command `sender` sent: a flow it starts asks `sender` alone
    /// (decision 0058 §5).
    pub fn command_from(&self, sender: &Sender, name: &str, args: Option<serde_json::Value>) {
        // `/tasks` on a screen is host chrome, not a run (decision 0027): it
        // opens, closes and stops rows while a turn works. Down a pipe it is
        // `tasks.list`'s command like any other, and prints.
        if self.publisher.declared()
            && let Some(action) = TasksAction::of(name, args.as_ref())
        {
            self.tasks(action);
            return;
        }
        // `/extensions` on a screen opens the live list (plan 39 T3.5);
        // `/extensions reload` is a flow.
        if self.publisher.declared()
            && crate::ext_view::is_command(name)
            && crate::ext_view::arg_of(args.as_ref()).is_none()
        {
            self.extensions_open(crate::ext_view::Shown::Extensions);
            return;
        }
        // `/ps`: the same list on its processes, as `p` in it shows them.
        if self.publisher.declared() && crate::ext_view::is_ps(name) {
            self.extensions_open(crate::ext_view::Shown::Processes);
            return;
        }
        if self.mcp_prompt(name.trim_start_matches('/'), args.as_ref()) {
            return;
        }
        if self.agent_command(name, args.as_ref()) {
            return;
        }
        if self.skill_command(name.trim_start_matches('/'), args.as_ref(), None) {
            return;
        }
        // `/mods:create [words]` (decisions 0128, 0130): the built-in `create-mod` skill.
        if name.trim_start_matches('/') == "mods:create"
            && self.skill_command("skill:create-mod", args.as_ref(), Some("mods:create"))
        {
            return;
        }
        match &self.flows {
            Some(flows) => flows.command_from(name, args, Some(sender.requester())),
            None => {
                let turn = TurnId::new();
                self.publisher.turn_started(turn);
                self.publisher.error(
                    "command",
                    &format!(
                        "`{name}` needs an interactive session: run `orrery` and type it there"
                    ),
                    false,
                );
                self.publisher
                    .turn_settled(turn, orrery_proto::Usage::default());
            }
        }
    }

    /// Watch one state key of one extension, for a client (decision 0016):
    /// its value now, and an id every later `state.changed` carries.
    ///
    /// # Errors
    ///
    /// The key does not exist or is private, in words naming it.
    pub fn watch(&self, ext: &str, key: &str) -> Result<(u64, serde_json::Value), String> {
        let offers = self.harness.offers().clone();
        let now = offers
            .state_read(&orrery_ext_api::offer::Caller::Client, ext, key)
            .map_err(|e| e.to_string())?;
        let watch = self.next_watch.fetch_add(1, Ordering::SeqCst);
        let publisher = self.publisher.clone();
        let (e, k) = (ext.to_owned(), key.to_owned());
        // The registry tells a new watch the value at once; the client has it
        // in the answer already, so only later values go out.
        let first = std::sync::atomic::AtomicBool::new(true);
        let disposer = offers
            .watch(
                &orrery_ext_api::offer::Caller::Client,
                ext,
                key,
                Arc::new(move |value| {
                    if !first.swap(false, Ordering::SeqCst) {
                        publisher.state_changed(watch, &e, &k, value.clone());
                    }
                }),
            )
            .map_err(|e| e.to_string())?;
        self.watches
            .lock()
            .expect("watches")
            .insert(watch, disposer);
        Ok((watch, now))
    }

    /// Stop a watch. False when there was none by that id.
    pub fn unwatch(&self, watch: u64) -> bool {
        let gone = self.watches.lock().expect("watches").remove(&watch);
        gone.map(orrery_ext_api::offer::Disposer::dispose).is_some()
    }

    /// An answer to a surface, from the in-process client. False when
    /// nothing was waiting for it, or it was somebody else's question.
    pub fn intent(&self, surface: &str, value: serde_json::Value) -> bool {
        self.intent_from(&Sender::local(), surface, value)
            .unwrap_or(false)
    }

    /// An answer to a surface from `sender`. `Ok(false)` when nothing was
    /// waiting for it.
    ///
    /// # Errors
    ///
    /// The sentence [`crate::flows::NOT_REQUESTER`] goes with: the question
    /// is another connection's (decision 0058 §5).
    pub fn intent_from(
        &self,
        sender: &Sender,
        surface: &str,
        value: serde_json::Value,
    ) -> Result<bool, String> {
        let (Some(flows), Ok(surface)) = (&self.flows, surface.parse()) else {
            return Ok(false);
        };
        flows.intent_from(surface, value, sender)
    }

    /// An action on a node of the UI document, from the in-process client.
    /// False when nothing was waiting on it.
    pub fn ui_intent(&self, node: &str, action: &str, value: serde_json::Value) -> bool {
        self.ui_intent_from(&Sender::local(), node, action, value)
            .unwrap_or(false)
    }

    /// [`Self::ui_intent`] from `sender`.
    ///
    /// # Errors
    ///
    /// As [`Self::intent_from`].
    pub fn ui_intent_from(
        &self,
        sender: &Sender,
        node: &str,
        action: &str,
        value: serde_json::Value,
    ) -> Result<bool, String> {
        // The `/tasks` list (decision 0027): `stop` a row, or `close` it;
        // `open` from the indicator and `view.switch` from a row (decision
        // 0031 §3). The switch is on the list's node, one intent.
        if node == crate::session::TASKS && action == "view.switch" {
            let Some(target) = crate::session::ViewTarget::of(&value).and_then(|t| self.view_of(t))
            else {
                return Ok(false);
            };
            self.publisher.view_switch(&target);
            return Ok(true);
        }
        if node == crate::ext_view::NODE {
            return Ok(self.extensions_intent(action, &value));
        }
        // A notice dismissed (decision 0083 §2).
        if node == orrery_proto::ui::NOTICES {
            let id = value
                .as_str()
                .or_else(|| value.get("id").and_then(serde_json::Value::as_str));
            return Ok(
                action == "dismiss" && id.is_some_and(|id| self.publisher.dismiss_notice(id))
            );
        }
        if node == crate::session::TASKS {
            let id = value
                .as_str()
                .or_else(|| value.get("id").and_then(serde_json::Value::as_str));
            let action = match (action, id) {
                ("stop", Some(id)) => TasksAction::Stop(id.to_owned()),
                ("close", _) => TasksAction::Close,
                ("open", _) => TasksAction::Open,
                _ => return Ok(false),
            };
            self.tasks(action);
            return Ok(true);
        }
        // A press on a placed A2UI surface (decision 0122): the host's own
        // events run here, any other goes to its owner as a `ui/a2ui` action;
        // a placed surface that is no A2UI one falls through to the flows.
        if node.starts_with("placed:") {
            use orrery_harness::facades::Routed;
            match self
                .harness
                .ports()
                .ui_intent(node, action, value.clone())?
            {
                Routed::Unknown => {}
                Routed::Sent => return Ok(true),
                // The agent's own component: a host message for its next
                // turn, the way an extension's `session/append` adds one
                // (`[ext:ui] …`), hidden from the thread the person already
                // sees it in. Never the person's message: a press is not
                // words they typed, and it starts no turn.
                Routed::Agent(note) => {
                    let mut params = orrery_ext_api::wire::SessionAppendParams::new(note);
                    params.shown = orrery_ext_api::wire::Shown::Hidden;
                    let facade = self.harness.offers().session_facade()?;
                    self.handle.spawn(async move {
                        if let Err(e) = facade.append("ui", params).await {
                            tracing::warn!(target: "orrery.ui", %e, "an action on the agent's component was not noted");
                        }
                    });
                    return Ok(true);
                }
                Routed::Open(target) => return Ok(self.open_link(sender, &target)),
                Routed::Done => return Ok(true),
                // `prompt.stage`: into the input, labelled; the person sends it.
                Routed::Stage(text) => {
                    let owner = node
                        .strip_prefix("placed:")
                        .and_then(|r| r.rsplit_once(':'))
                        .map_or("ext", |(o, _)| o);
                    self.harness.ports().stage(owner, &text);
                    return Ok(true);
                }
                // `prompt.send`: to the agent as the extension's, never the
                // person's (decision 0124 §7), under its `run.send` grant.
                Routed::Send { ext, text } => {
                    let run = self.harness.offers().run_facade()?;
                    self.handle.spawn(async move {
                        let params = orrery_ext_api::wire::RunSendParams::new(
                            orrery_proto::UserInput::text(text),
                        );
                        if let Err(e) = run.send(&ext, params).await {
                            tracing::warn!(target: "orrery.ui", %e, ext, "a surface's prompt was not sent");
                        }
                    });
                    return Ok(true);
                }
            }
        }
        match &self.flows {
            Some(flows) => flows.ui_intent_from(node, action, value, sender),
            None => Ok(false),
        }
    }

    /// `open` on a `link` (decision 0094 §3): the host opens `target` only
    /// for the person at its own screen (the in-process client of bare
    /// `orrery`), never for `run -p` or a client attached from elsewhere,
    /// whose machine may not be this one: there the target is reported as
    /// a notice, as the link's text form already shows it. Any refusal is a
    /// notice too, saying the fix. `true`: the action was handled.
    fn open_link(&self, sender: &Sender, target: &str) -> bool {
        use orrery_ext_api::wire::NotifyLevel;
        use orrery_harness::facades::UiPort as _;
        let say = |level, text: &str| self.publisher.notify("orrery", level, text);
        let opened = match (sender.conn, self.publisher.declared(), &self.workspace) {
            (orrery_proto::ConnId::LOCAL, true, Some(workspace)) => {
                crate::view::open_target(target, workspace)
            }
            _ => {
                say(
                    NotifyLevel::Info,
                    &format!(
                        "The link goes to {target}: this host opens links only on its own screen, so open it yourself"
                    ),
                );
                return true;
            }
        };
        match opened {
            Ok(shown) => say(NotifyLevel::Info, &format!("Opened {shown}")),
            Err(why) => say(NotifyLevel::Warn, &why),
        }
        true
    }

    /// What a `view.switch` names, as a view there is (decision 0031 §4):
    /// main; an agent of the session — one with a task, one in the run, or
    /// one whose branch was seen; a process by its task id. The switcher
    /// names every view by one word, so `{ agent: "t3" }` naming a process
    /// is its log. `None` when it names nothing there is: the intent is
    /// refused, not drawn empty.
    fn view_of(&self, target: crate::session::ViewTarget) -> Option<crate::session::ViewTarget> {
        use crate::session::ViewTarget;
        let tasks = self.harness.tasks().list();
        match target {
            ViewTarget::Main => Some(ViewTarget::Main),
            ViewTarget::Agent(a) => {
                let known = tasks.iter().any(|t| t.agent.as_deref() == Some(&a))
                    || self.harness.agents().get(&a).is_some()
                    || self.publisher.branch_of(&a).is_some();
                if known {
                    Some(ViewTarget::Agent(a))
                } else {
                    tasks
                        .iter()
                        .find(|t| t.id == a && t.kind == orrery_proto::TaskKind::Process)
                        .map(|t| ViewTarget::Task(t.id.clone()))
                }
            }
            ViewTarget::Task(t) => tasks.iter().find(|x| x.id == t).map(|x| match &x.agent {
                Some(agent) => ViewTarget::Agent(agent.clone()),
                None => ViewTarget::Task(t.clone()),
            }),
        }
    }

    /// Answer a consent prompt. False when the id does not parse or nothing
    /// was waiting on it.
    pub fn consent(&self, prompt: &str, answer: orrery_proto::ConsentAnswerKind) -> bool {
        prompt
            .parse()
            .is_ok_and(|prompt| self.hub.answer(prompt, answer))
    }

    /// Stop everything in flight: every turn, every working sub-agent (from
    /// earlier runs too), and the flow if one is up. Background processes
    /// keep running; `/tasks` stops each one.
    pub fn cancel_all(&self) {
        let turns: Vec<TurnId> = self
            .running
            .lock()
            .expect("running turns")
            .keys()
            .copied()
            .collect();
        for turn in &turns {
            self.cancel_run(*turn);
        }
        if turns.is_empty() && self.harness.agents_working() > 0 {
            let key = self
                .current
                .lock()
                .expect("current run")
                .unwrap_or_default();
            self.close_agents_then(key, None);
        }
        if let Some(flows) = &self.flows {
            if flows.busy() {
                // An attached task's run ends `cancelled` (decision 0028).
                self.harness.cancel_attached();
            }
            flows.cancel();
        }
    }

    /// The person is leaving (decision 0028): Ctrl+D, `/quit`, the terminal
    /// closing, `serve` stopping. What runs is stopped the same way a cancel
    /// stops it, but it ends `closed`, and a continued session carries it
    /// on. Nothing is asked to wind down first (decision 0014 §6 is for a
    /// person who chose to stop).
    pub fn close_all(&self) {
        self.harness.close();
        for cancel in self.running.lock().expect("running turns").values() {
            cancel.cancel();
        }
        for force in self.closing.lock().expect("closing").values() {
            force.cancel();
        }
        if let Some(flows) = &self.flows {
            flows.cancel();
        }
    }

    /// The session is over (`sessions.end`): what runs is stopped as
    /// [`Self::close_all`] stops it, and nothing starts again, whoever still
    /// holds this control. Its history can still be read.
    pub fn end(&self) {
        {
            // A turn registers under this lock: it is stopped below, or it
            // sees the session ended.
            let _registering = self.running.lock().expect("running turns");
            self.ended.store(true, Ordering::SeqCst);
        }
        if let Some(flows) = &self.flows {
            flows.end();
        }
        self.close_all();
    }

    /// After [`Self::close_all`]: wait, at most `within`, for what ran to
    /// settle and the killed processes to go, then until the session log
    /// has everything — the process exits next, and an entry still on its
    /// way would be lost.
    pub async fn settle(&self, within: std::time::Duration) {
        let deadline = tokio::time::Instant::now() + within;
        while self.turns.load(Ordering::SeqCst) > 0 && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        self.harness
            .end_tasks(deadline.saturating_duration_since(tokio::time::Instant::now()))
            .await;
        self.harness.recorder().flush().await;
    }

    /// `/tasks` on a screen (decision 0027): the host's list in the dock.
    /// What the extensions table reads: the same rows `orrery ext list` prints.
    fn extensions_status(&self) -> orrery_harness::status::ExtensionsStatus {
        orrery_harness::status::aggregate([self.harness.extension_rows()])
    }

    /// `/extensions` on a screen: the list opens and is drawn every tick until
    /// it closes (plan 39 T3.5). The installed rows draw at once; the list
    /// lands on a later tick (decision 0100 §1). The tick ends when the list
    /// is no longer open.
    fn extensions_open(&self, shown: crate::ext_view::Shown) {
        let open_id = self.extensions.open();
        self.extensions.set(open_id, shown.clone());
        self.extensions_fetch(open_id);
        // Where each comes from is read once per opening, and again after an
        // act: the folders do not move under a running session otherwise.
        self.extensions.set_placements(self.placements());
        self.publisher.ui_extensions(&crate::ext_view::props_with(
            &self.extensions_status(),
            &shown,
            &self.extensions.placements(),
            &self.extensions.browse(),
        ));
        let (harness, publisher, screen) = (
            Arc::clone(&self.harness),
            Arc::clone(&self.publisher),
            Arc::clone(&self.extensions),
        );
        self.handle.spawn(async move {
            loop {
                tokio::time::sleep(crate::ext_view::TICK).await;
                let Some(shown) = screen.shown(open_id) else {
                    return;
                };
                let status = orrery_harness::status::aggregate([harness.extension_rows()]);
                publisher.ui_extensions(&crate::ext_view::props_with(
                    &status,
                    &shown,
                    &screen.placements(),
                    &screen.browse(),
                ));
            }
        });
    }

    /// Read the list for the open list `open_id` without holding up the
    /// screen: the cached copy at once, the fetch on a thread of its own; the
    /// next tick draws what it brings.
    // shortcut: the cache is under the user directory, not `--state-dir`; pass the state directory in when a session carries one.
    fn extensions_fetch(&self, open_id: u64) {
        let state =
            orrery_config::layer::user_dir().unwrap_or_else(|| std::path::PathBuf::from(".orrery"));
        let cache = crate::ext_view::list_cache(&state);
        let url = match crate::ext_view::list_url() {
            Ok(url) => url,
            Err(why) => {
                self.extensions.edit(open_id, |b| {
                    b.loaded.failed = Some(why);
                    b.refreshing = false;
                });
                return;
            }
        };
        // `[registry] extensionSources`: Orrery's own come from those folders.
        let sources = self
            .flows
            .as_ref()
            .map(|f| f.extension_sources())
            .unwrap_or_default();
        let cached = orrery_registry::browse::cached(&url, &cache);
        self.extensions.edit(open_id, |b| {
            if let Some((list, age)) = cached {
                b.loaded.list = orrery_registry::local::overlay(Some(list), &sources);
                b.loaded.age_secs = Some(age);
            }
            b.loaded.failed = None;
            b.loaded.offline = false;
            b.refreshing = true;
        });
        let screen = Arc::clone(&self.extensions);
        // In a child, never here: a process's first HTTPS request loads the
        // system's certificate store and network stack for good (about 185
        // handles and 4 MB on Windows: memory audit item 112).
        self.handle.spawn_blocking(move || {
            let http = Refreshed(refresh_list_in_a_child());
            let mut loaded = orrery_registry::browse::load(&http, &url, &cache);
            loaded.list = orrery_registry::local::overlay(loaded.list.take(), &sources);
            screen.landed(open_id, loaded);
        });
    }

    /// Where each extension comes from, the hidden copies included; empty
    /// without flows (no workspace to resolve the layers of).
    fn placements(&self) -> Vec<crate::ext_view::Placement> {
        self.flows
            .as_ref()
            .map(|f| f.placements())
            .unwrap_or_default()
    }

    /// The list's keys: `p` (`view`) the other table, Tab (`filter`) the next
    /// filter or the one named, `/` and typing (`search`, the whole query, or
    /// null to end it), `r` (`retry`) the list again, Enter (`choose`, the
    /// row's index) its details, Esc (`close`) back from a detail, then out of
    /// the search, then closes. `false` when no list is open.
    fn extensions_intent(&self, action: &str, value: &serde_json::Value) -> bool {
        use crate::ext_view::{Row, Shown};
        use orrery_registry::browse::Filter;
        let Some((open_id, shown)) = self.extensions.current() else {
            return false;
        };
        let browse = self.extensions.browse();
        let next = match (action, &shown) {
            ("close", Shown::Detail(_)) => shown.toggled(),
            ("close", Shown::Extensions) if browse.query.is_some() => {
                self.extensions.edit(open_id, |b| b.query = None);
                shown.clone()
            }
            ("close", _) => {
                self.extensions.close();
                self.publisher.ui_extensions_close();
                if let Some(flows) = &self.flows {
                    flows.remind_to_attach();
                }
                return true;
            }
            ("view", _) => shown.toggled(),
            ("filter", Shown::Extensions) => {
                let to = match value.as_str() {
                    Some("all") => Filter::All,
                    Some("installed") => Filter::Installed,
                    Some("updates") => Filter::Updates,
                    _ => browse.filter.next(),
                };
                self.extensions.edit(open_id, |b| b.filter = to);
                shown.clone()
            }
            ("search", Shown::Extensions) => {
                let q = value.as_str().map(str::to_owned);
                self.extensions.edit(open_id, |b| b.query = q);
                shown.clone()
            }
            ("retry", _) => {
                self.extensions_fetch(open_id);
                shown.clone()
            }
            ("act", Shown::Extensions | Shown::Detail(Row::Ext(_))) => {
                if !self.extensions_act(open_id, value) {
                    return false;
                }
                shown.clone()
            }
            ("choose", Shown::Extensions) => {
                let (status, placements) = (self.extensions_status(), self.placements());
                // The index is the row's under the filter and the search on screen.
                let Some(id) = value.as_u64().and_then(|i| {
                    crate::ext_view::list_id_at(
                        &status,
                        &placements,
                        &browse,
                        usize::try_from(i).ok()?,
                    )
                }) else {
                    return false;
                };
                Shown::Detail(Row::Ext(id))
            }
            ("choose", Shown::Processes) => {
                let procs = crate::ext_view::procs(&self.extensions_status());
                let Some(p) = value
                    .as_u64()
                    .and_then(|i| procs.get(usize::try_from(i).ok()?))
                else {
                    return false;
                };
                Shown::Detail(Row::Proc(p.pid))
            }
            _ => return false,
        };
        self.extensions.set(open_id, next.clone());
        self.publisher.ui_extensions(&crate::ext_view::props_with(
            &self.extensions_status(),
            &next,
            &self.placements(),
            &self.extensions.browse(),
        ));
        true
    }

    /// `act` (decision 0107 §4 §5): run the batch off the caller's thread,
    /// its progress the view's `batch`. `false` while another batch runs.
    fn extensions_act(&self, open_id: u64, value: &serde_json::Value) -> bool {
        use crate::ext_view::act;
        use std::sync::atomic::Ordering as O;
        let (act, env) = match (act::Act::parse(value), self.act_env()) {
            (Ok(a), Ok(e)) => (a, e),
            (Err(why), _) | (_, Err(why)) => {
                self.extensions.edit(open_id, |b| {
                    b.batch = Some(act::Batch {
                        items: Vec::new(),
                        summary: Some(why),
                    });
                });
                return true;
            }
        };
        if self.acting.swap(true, O::SeqCst) {
            return false;
        }
        let rows = crate::ext_view::list_rows(
            &self.extensions_status(),
            &self.extensions.placements(),
            &self.extensions.browse(),
        );
        let (harness, publisher, screen, flows, handle, acting) = (
            Arc::clone(&self.harness),
            Arc::clone(&self.publisher),
            Arc::clone(&self.extensions),
            self.flows.clone(),
            self.handle.clone(),
            Arc::clone(&self.acting),
        );
        std::thread::spawn(move || {
            let draw = |batch: &act::Batch| {
                screen.edit(open_id, |b| b.batch = Some(batch.clone()));
                if let Some(shown) = screen.shown(open_id) {
                    publisher.ui_extensions(&crate::ext_view::props_with(
                        &orrery_harness::status::aggregate([harness.extension_rows()]),
                        &shown,
                        &screen.placements(),
                        &screen.browse(),
                    ));
                }
            };
            let consent =
                |asks: &[act::Ask]| ask_consent(flows.as_deref(), &publisher, &handle, asks);
            let done = act::run(&env, &act, &rows, consent, &draw);
            // The rows change with what the act did. A removal or a turn-off
            // detaches now; what was installed waits for `/extensions reload`
            // (decision 0108).
            if let Some(flows) = &flows {
                handle.block_on(flows.after_act(act::installed_any(&act, &done)));
                screen.set_placements(flows.placements());
            }
            draw(&done);
            acting.store(false, O::SeqCst);
        });
        true
    }

    /// Where an act writes: the session's user layer and workspace, its
    /// `extensionSources`, and what is turned off where.
    fn act_env(&self) -> Result<crate::ext_view::act::Env, String> {
        let user_dir = self
            .config
            .as_ref()
            .and_then(|c| c.user_dir.clone())
            .or_else(orrery_config::layer::user_dir)
            .ok_or("no home directory, so there is no user layer to install into: `orrery install <id> --to workspace`")?;
        let workspace = match &self.workspace {
            Some(w) => w.clone(),
            None => std::env::current_dir().map_err(|e| format!("no workspace: {e}"))?,
        };
        let resolved = match self.config.as_ref().map(ConfigSource::resolve) {
            Some(Ok(resolved)) => Some(resolved),
            Some(Err(e)) => return Err(format!("{e}: `orrery config doctor` names the fix")),
            None => None,
        };
        Ok(crate::ext_view::act::Env::of(
            user_dir,
            workspace,
            resolved.as_ref(),
        ))
    }

    /// Stopping a row calls `tasks.stop` as the person, through every check
    /// a call gets (decision 0020); the list redraws when the task changes.
    fn tasks(&self, action: TasksAction) {
        let tasks = self.harness.tasks();
        match action {
            TasksAction::Open => self.publisher.ui_tasks_open(&tasks.list()),
            TasksAction::Close => self.publisher.ui_tasks_close(),
            TasksAction::Stop(id) => {
                let offers = self.harness.offers().clone();
                self.handle.spawn(async move {
                    let stop = format!("{}.stop", orrery_agents::TASKS_EXT);
                    if let Err(e) = offers
                        .call_tool(&orrery_ext_api::offer::Caller::Person, &stop, serde_json::json!({ "id": id }))
                        .await
                    {
                        tracing::debug!(target: "orrery.cli.tasks", error = %e, "a task was not stopped");
                    }
                });
            }
        }
    }

    /// `turn.cancel`: stop the run it names. A flow's run (`!command`, a
    /// picker) is not a kernel turn, so an id no turn answers to stops the flow
    /// if one is up — Esc stops whatever runs (decision 0005), and a client
    /// that only knows "the live run" need not tell the two apart.
    pub fn cancel_run(&self, turn: TurnId) {
        // Asked again while its agents close: force it (decision 0014 §6).
        if let Some(force) = self.closing.lock().expect("closing").get(&turn) {
            force.cancel();
            return;
        }
        let cancel = self
            .running
            .lock()
            .expect("running turns")
            .get(&turn)
            .cloned();
        if let Some(cancel) = cancel {
            if self.harness.agents_working() == 0 {
                cancel.cancel();
            } else {
                self.close_agents_then(turn, Some(cancel));
            }
            return;
        }
        if let Some(flows) = &self.flows
            && flows.busy()
        {
            // An attached task's run ends `cancelled`: the person chose to
            // stop it, and resume leaves it stopped (decision 0028).
            self.harness.cancel_attached();
            flows.cancel();
            return;
        }
        // Nothing runs: Esc still stops sub-agents left working by earlier
        // runs. Background processes keep running; `/tasks` stops each.
        if self.harness.agents_working() > 0 {
            self.close_agents_then(turn, None);
        }
    }

    /// Ask every working agent's extension to close it, then cancel `then`.
    /// The dock says a second Esc (keyed by `turn`) forces it.
    fn close_agents_then(&self, turn: TurnId, then: Option<CancellationToken>) {
        let working = self.harness.agents_working();
        {
            let force = CancellationToken::new();
            self.closing
                .lock()
                .expect("closing")
                .insert(turn, force.clone());
            let plural = if working == 1 { "" } else { "s" };
            self.publisher.ui_agents_note(Some(format!(
                "closing {working} agent{plural}… esc again to force"
            )));
            let (harness, publisher, closing) = (
                Arc::clone(&self.harness),
                Arc::clone(&self.publisher),
                Arc::clone(&self.closing),
            );
            self.handle.spawn(async move {
                harness.close_agents("cancelled", force).await;
                publisher.ui_agents_note(None);
                if let Some(cancel) = then {
                    cancel.cancel();
                }
                closing.lock().expect("closing").remove(&turn);
            });
        }
    }

    /// Start a turn and return at once with the run id.
    ///
    /// **Never waits for the turn.** A listener calls this from a sync fn while
    /// the client that asked is still being written to; blocking here would
    /// stall the very connection that is meant to be watching.
    pub fn submit(&self, prompt: String) -> TurnId {
        self.send_input(UserInput::text(prompt), SendTarget::Steer)
            .0
    }

    /// [`Self::send_input_from`] as the in-process client.
    pub fn send_input(&self, input: UserInput, target: SendTarget) -> (TurnId, SendResult) {
        self.send_input_from(&Sender::local(), input, target)
    }

    /// Send input to the session's run: it joins the run in flight at
    /// `target`, or starts a run when none is going (decision 0008). Returns
    /// the run's id and what happened.
    ///
    /// **Never waits for the run**, for the same reason as [`Self::submit`].
    /// The input can carry files a person attached (decision 0050). A
    /// command typed as a message is `sender`'s command.
    pub fn send_input_from(
        &self,
        sender: &Sender,
        input: UserInput,
        target: SendTarget,
    ) -> (TurnId, SendResult) {
        // The person spoke: each extension's run count starts again
        // (`limits.extensionRuns`, decision 0077).
        self.harness.ports().person_input();
        let prompt = input.text.clone();
        // In an agent's view, typing steers that agent (decision 0031 §4):
        // a message into its inbox, as the person. A process's log is
        // read-only.
        match self.publisher.current_view() {
            crate::session::ViewTarget::Agent(agent) => {
                if !input.parts.is_empty() {
                    self.publisher.view_note(
                        "files go to main only: ↓ to the switcher, then main, and attach them there",
                    );
                    return (TurnId::default(), SendResult::Rejected);
                }
                return self.steer_agent(&agent, &prompt);
            }
            crate::session::ViewTarget::Task(task) => {
                self.publisher.view_note(&format!(
                    "{task}'s log is read-only: ↓ to the switcher, then main, to type to the agent"
                ));
                let turn = self
                    .current
                    .lock()
                    .expect("current run")
                    .unwrap_or_default();
                return (turn, SendResult::Rejected);
            }
            crate::session::ViewTarget::Main => {}
        }
        // A command typed as a message (a client that sends `/model` as
        // `turn.submit` text) runs as the command, never as a model pass:
        // the model would only be paid to read a slash.
        if input.parts.is_empty()
            && let Some((name, arg)) = self.flows.as_ref().and_then(|f| f.typed_command(&prompt))
        {
            self.command_from(sender, &name, arg.map(serde_json::Value::String));
            return (TurnId::default(), SendResult::Started);
        }
        let joined = *self.current.lock().expect("current run");
        if let Some(turn) = joined
            && self
                .harness
                .send(input.clone(), InputSource::Person, target)
        {
            self.publisher.user_message(turn, &input, true);
            self.publisher.run_input(&echo_line(&input), target);
            return (turn, SendResult::Delivered);
        }
        (self.start_input(input, None), SendResult::Started)
    }

    /// Typing in an agent's view: the text goes into that agent's inbox as
    /// the person's, steering it — or, idle, waking it with it (decision
    /// 0031 §4). The view draws it pending until the agent's thread shows
    /// it; a message that cannot go says why, in the view.
    fn steer_agent(&self, agent: &str, prompt: &str) -> (TurnId, SendResult) {
        let turn = self
            .current
            .lock()
            .expect("current run")
            .unwrap_or_default();
        match self
            .harness
            .agents()
            .send("person", agent, prompt, orrery_proto::MessageMode::Steer)
        {
            Ok(delivery) => {
                self.publisher.view_sent(prompt);
                (
                    turn,
                    if delivery.as_asked {
                        SendResult::Delivered
                    } else {
                        SendResult::Queued
                    },
                )
            }
            Err(e) => {
                let why = match e {
                    orrery_agents::MessageError::NoRun
                    | orrery_agents::MessageError::NoSuchAgent(_) => format!(
                        "not delivered: {agent} is no longer running. Switch to main (↓, then main) and ask there"
                    ),
                    other => format!("not delivered: {other}"),
                };
                self.publisher.view_note(&why);
                (turn, SendResult::Rejected)
            }
        }
    }

    /// Start a run with this prompt and return at once with its id.
    fn start_led(&self, prompt: String, lead: Option<String>) -> TurnId {
        self.start_input(UserInput::text(prompt), lead)
    }

    /// Start a run with this input and return at once with its id; with a
    /// `lead`, a turn nobody typed (decision 0032): no echo of a typed line,
    /// the lead in its place.
    fn start_input(&self, input: UserInput, lead: Option<String>) -> TurnId {
        self.start_input_by(input, lead, orrery_proto::Origin::Person)
    }

    /// [`Self::start_input`] on input someone other than the person sent:
    /// the run's stored row says who (decision 0076 §1).
    fn start_input_by(
        &self,
        input: UserInput,
        lead: Option<String>,
        by: orrery_proto::Origin,
    ) -> TurnId {
        let turn = TurnId::new();
        let echo = echo_line(&input);
        // As sent, for every client's transcript (decision 0053): the
        // resolved input carries blocks, not the parts' names.
        let original = UserInput {
            text: input.text.clone(),
            parts: input.parts.clone(),
            ..UserInput::default()
        };
        // Files the model cannot be shown: a run of its own says why, as a
        // busy flow does, and nothing reaches the model (decision 0050 §5).
        let input = match self.harness.resolve_input(input) {
            Ok(input) => input,
            Err(e) => {
                if lead.is_none() {
                    self.publisher.user_message(turn, &original, false);
                    self.publisher.ui_echo(turn, &echo);
                }
                self.publisher.turn_started(turn);
                self.publisher.error(e.code(), &e.to_string(), false);
                self.publisher
                    .turn_settled(turn, orrery_proto::Usage::default());
                return turn;
            }
        };
        let prompt = input.text.clone();
        // A prompt typed while a flow waits on an answer would open a second
        // run inside the first, and a client settles whichever is live.
        if self.flows.as_ref().is_some_and(|f| f.busy()) {
            // A run of its own, like any refused turn, so a client counting
            // runs sees this one end.
            self.publisher.turn_started(turn);
            self.publisher.error(
                "flow.busy",
                "answer the question on screen first, or press Esc to close it",
                false,
            );
            self.publisher
                .turn_settled(turn, orrery_proto::Usage::default());
            return turn;
        }
        // Nothing to send it to yet: pick something instead of refusing. The
        // prompt is not lost to a model that does not exist; it is simply not
        // sent, and the picker says why.
        if let Some(flows) = &self.flows
            && flows.needs_setup()
        {
            flows.open("model");
            return turn;
        }
        // The line as typed goes above the turn, before any notes join it; the
        // first one closes the welcome (`Publisher::ui_echo`).
        if lead.is_none() {
            self.publisher.user_message(turn, &original, false);
            self.publisher.ui_echo(turn, &echo);
        }
        // What `!command` printed goes with this message: the model sees what
        // the person saw.
        let prompt = match self
            .flows
            .as_ref()
            .filter(|_| lead.is_none())
            .map(|f| f.take_notes())
        {
            Some(notes) if !notes.is_empty() => format!("{}\n\n{prompt}", notes.join("\n\n")),
            _ => prompt,
        };
        let cancel = CancellationToken::new();
        {
            let mut running = self.running.lock().expect("running turns");
            if self.ended.load(Ordering::SeqCst) {
                drop(running);
                self.publisher.turn_started(turn);
                self.publisher.error(SESSION_ENDED, ENDED, false);
                self.publisher
                    .turn_settled(turn, orrery_proto::Usage::default());
                return turn;
            }
            running.insert(turn, cancel.clone());
            self.turns.fetch_add(1, Ordering::SeqCst);
        }
        let harness = self.harness.clone();
        let publisher = self.publisher.clone();
        let turns = self.turns.clone();
        let running = Arc::clone(&self.running);
        let current = Arc::clone(&self.current);
        *current.lock().expect("current run") = Some(turn);
        self.handle.spawn(async move {
            let input = UserInput {
                text: prompt,
                ..input
            };
            let _ = Session::submit_led_by(harness, publisher, turn, input, cancel, lead, by).await;
            turns.fetch_sub(1, Ordering::SeqCst);
            running.lock().expect("running turns").remove(&turn);
            let mut current = current.lock().expect("current run");
            if *current == Some(turn) {
                *current = None;
            }
        });
        turn
    }
}

impl ControlHandler for KernelControl {
    fn control(&self, request: Request) -> Result<serde_json::Value, TransportError> {
        self.control_from(&Sender::local(), request)
    }

    fn detached(&self, sender: &Sender) {
        if let Some(flows) = &self.flows {
            flows.detached(sender.conn);
        }
    }

    fn control_from(
        &self,
        sender: &Sender,
        request: Request,
    ) -> Result<serde_json::Value, TransportError> {
        // An ended session's client may still be attached. It reads what there
        // is and switches views; it starts nothing.
        if self.ended.load(Ordering::SeqCst)
            && match &request {
                Request::TurnSubmit { .. }
                | Request::RunSend { .. }
                | Request::Command { .. }
                | Request::Intent { .. }
                | Request::SessionHandoff { .. } => true,
                Request::UiIntent { action, .. } => {
                    !matches!(action.0.as_str(), "view.switch" | "dismiss")
                }
                _ => false,
            }
        {
            return Err(TransportError::denied(SESSION_ENDED, ENDED));
        }
        // Moving to another machine (platform decision 0014): what would start
        // work here is refused, so the move never leaves a fork behind.
        // Cancelling a turn, answering a question and attaching still work.
        #[cfg(feature = "cloud")]
        if matches!(
            request,
            Request::TurnSubmit { .. }
                | Request::RunSend { .. }
                | Request::Command { .. }
                | Request::SessionHandoff { .. }
        ) && let Some(why) = crate::cmd::cluster::get().and_then(|h| (h.moving)(&self.hub))
        {
            self.publisher.view_note(&why);
            return Err(TransportError::denied(crate::cmd::cluster::MOVING, why));
        }
        match request {
            Request::TurnSubmit { input, .. } => {
                let turn = self.send_input_from(sender, input, SendTarget::Steer).0;
                Ok(serde_json::json!({ "turn": turn.to_string() }))
            }
            Request::RunSend { input, target, .. } => {
                let (turn, result) = self.send_input_from(sender, input, target);
                Ok(serde_json::json!({ "turn": turn.to_string(), "result": result }))
            }
            Request::TurnCancel { turn, .. } => {
                // No kernel turn by that id stops the flow (`cancel_run`); a flow
                // asking another screen is that screen's to close (decision 0058 §5).
                let kernel_turn = self
                    .running
                    .lock()
                    .expect("running turns")
                    .contains_key(&turn)
                    || self.closing.lock().expect("closing").contains_key(&turn);
                if !kernel_turn
                    && let Some(flows) = &self.flows
                    && flows.busy()
                {
                    flows
                        .held_by_other(sender)
                        .map_err(|why| TransportError::denied(crate::flows::NOT_REQUESTER, why))?;
                }
                self.cancel_run(turn);
                Ok(serde_json::Value::Null)
            }
            Request::StateWatch { ext, key, .. } => match self.watch(&ext, &key) {
                Ok((watch, value)) => Ok(serde_json::json!({ "watch": watch, "value": value })),
                Err(why) => Err(TransportError::Codec(why)),
            },
            Request::StateUnwatch { watch, .. } => {
                Ok(serde_json::json!({ "stopped": self.unwatch(watch) }))
            }
            Request::SessionAttach { since, .. } => {
                // The byte-stream listeners replay at the handshake, where the
                // connection's writer is; this answers the in-process and HTTP
                // callers, for whom `attach` is a question rather than a
                // subscription.
                let frames = self.hub.attach(since.map(|s| s.0)).unwrap_or_default();
                Ok(serde_json::json!({
                    "session": self.harness.session().to_string(),
                    "last_seq": self.hub.last_seq(),
                    "replayed": frames.len(),
                }))
            }
            // Answered only by a client that draws consent and holds the
            // grant (decisions 0041 §2, 0058 §4); the prompt stays open for
            // the others.
            Request::ConsentAnswer { prompt, answer, .. } => {
                sender
                    .may_answer_consent()
                    .map_err(|why| TransportError::denied(CONSENT_NOT_GRANTED, why))?;
                Ok(serde_json::json!({ "accepted": self.hub.answer(prompt, answer) }))
            }
            Request::Intent { surface, value, .. } => {
                let accepted = self
                    .intent_from(sender, &surface.to_string(), value)
                    .map_err(|why| TransportError::denied(crate::flows::NOT_REQUESTER, why))?;
                Ok(serde_json::json!({ "accepted": accepted }))
            }
            Request::UiIntent {
                node,
                action,
                value,
                ..
            } => {
                let accepted = self
                    .ui_intent_from(sender, node.as_str(), &action.0, value)
                    .map_err(|why| TransportError::denied(crate::flows::NOT_REQUESTER, why))?;
                Ok(serde_json::json!({ "accepted": accepted }))
            }
            Request::Command { name, args, .. } => {
                if name.trim_start_matches('/') == "handoff" {
                    may_hand_off(sender)?;
                }
                self.command_from(sender, &name, args);
                Ok(serde_json::Value::Null)
            }
            // A move to another machine (platform decision 0014 §8): the
            // `/handoff` flow, at a turn boundary the requester chose.
            Request::SessionHandoff {
                to,
                untracked,
                turn,
                ..
            } => {
                may_hand_off(sender)?;
                let arg = match untracked.as_deref() {
                    Some(u @ ("include" | "skip")) => format!("{to} {u}"),
                    Some(other) => {
                        return Err(TransportError::denied(
                            "bad_untracked",
                            format!("`untracked` is `include` or `skip`, not `{other}`"),
                        ));
                    }
                    None => to,
                };
                let args = Some(serde_json::json!({ "arg": arg }));
                if self.turns.load(Ordering::SeqCst) == 0 {
                    self.command_from(sender, "handoff", args);
                    return Ok(serde_json::json!({ "started": true }));
                }
                match turn.as_deref() {
                    Some("cancel") => {
                        let current = *self.current.lock().expect("current run");
                        if let Some(run) = current {
                            self.cancel_run(run);
                        }
                    }
                    Some("wait") => {}
                    _ => {
                        return Err(TransportError::denied(
                            TURN_RUNNING,
                            "a turn is running: wait for it (`turn: \"wait\"`) or cancel it (`turn: \"cancel\"`), and the move starts at the turn boundary",
                        ));
                    }
                }
                let (turns, flows, requester) = (
                    Arc::clone(&self.turns),
                    self.flows.clone(),
                    sender.requester(),
                );
                self.handle.spawn(async move {
                    while turns.load(Ordering::SeqCst) > 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    }
                    if let Some(flows) = flows {
                        flows.command_from("handoff", args, Some(requester));
                    }
                });
                Ok(serde_json::json!({ "started": false, "after": "turn" }))
            }
            // `query` is real vocabulary with no implementation in this build.
            // It is refused by name rather than silently accepted, so a client
            // learns it asked for something that will not happen.
            other => Err(TransportError::Codec(format!(
                "`{}` is not implemented in this build — see harness/docs/plans/17-cli.md",
                tag(&other)
            ))),
        }
    }
}

/// The code new work is refused with in a session that was ended.
pub const SESSION_ENDED: &str = "session_ended";

pub(crate) const ENDED: &str = "this session has ended: start a new one";

/// The code `session.handoff` is refused with while a turn runs and the
/// request said neither `wait` nor `cancel`.
pub const TURN_RUNNING: &str = "turn_running";

/// The code a move is refused with from a client without the `handoff` grant.
pub const HANDOFF_NOT_GRANTED: &str = "handoff_not_granted";

/// Only a client holding the `handoff` grant moves a session (platform
/// decision 0014 §6); the in-process screen is the person at this machine.
fn may_hand_off(sender: &Sender) -> Result<(), TransportError> {
    if sender.conn == orrery_proto::ConnId::LOCAL || sender.grants.iter().any(|g| g == "handoff") {
        return Ok(());
    }
    Err(TransportError::denied(
        HANDOFF_NOT_GRANTED,
        format!(
            "{} does not hold the `handoff` grant: moving a session needs it (`[grants] client`, not refused by a managed layer)",
            sender.client.as_deref().unwrap_or("this client")
        ),
    ))
}

/// The code a `consent.answer` is refused with when its sender does not draw
/// `consent` or lacks the grant (decision 0058 §4).
pub const CONSENT_NOT_GRANTED: &str = "consent_not_granted";

/// What a `/tasks` command asks of the list on screen.
#[derive(Debug, PartialEq)]
enum TasksAction {
    Open,
    Close,
    Stop(String),
}

/// Whether `name` opens a screen of the host's own (`/tasks`, `/extensions`,
/// `/ps`) for a client that draws: a client with no such screen (an editor
/// over ACP) has nothing to show for it.
#[must_use]
pub(crate) fn opens_a_screen(name: &str) -> bool {
    let first = name
        .trim_start_matches('/')
        .split_whitespace()
        .next()
        .unwrap_or_default();
    first == "tasks" || crate::ext_view::is_command(first) || crate::ext_view::is_ps(first)
}

impl TasksAction {
    /// `/tasks`, `/tasks close`, `/tasks stop <id>` — the name alone, or
    /// with its text (`"stop t1"`, `{ "arg": "stop t1" }`, `{ "id": "t1" }`
    /// for `tasks stop`). `None` for anything else, which the command's
    /// tool then refuses in words.
    fn of(name: &str, args: Option<&serde_json::Value>) -> Option<Self> {
        let text = args
            .and_then(|a| {
                a.as_str()
                    .or_else(|| a.get("arg").and_then(serde_json::Value::as_str))
            })
            .unwrap_or_default();
        let id = args
            .and_then(|a| a.get("id"))
            .and_then(serde_json::Value::as_str);
        let line = format!("{} {text}", name.trim_start_matches('/'));
        let mut words = line.split_whitespace();
        if words.next() != Some("tasks") {
            return None;
        }
        match (words.next(), words.next(), words.next()) {
            (None | Some("list"), None, None) => Some(Self::Open),
            (Some("close"), None, None) => Some(Self::Close),
            (Some("stop"), Some(row), None) => Some(Self::Stop(row.to_owned())),
            (Some("stop"), None, None) => id.map(|id| Self::Stop(id.to_owned())),
            _ => None,
        }
    }
}

fn tag(request: &Request) -> String {
    serde_json::to_value(request)
        .ok()
        .and_then(|v| {
            v.get("t")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "request".to_owned())
}

/// The line a sent message is echoed as: what was typed, and the files that
/// went with it by name (decision 0050).
/// The run, as an extension's `run.send` reaches it (decision 0078).
struct ControlRun(std::sync::Weak<KernelControl>);

impl orrery_harness::facades::RunPort for ControlRun {
    fn send(&self, input: UserInput, source: InputSource, target: SendTarget) -> bool {
        self.0.upgrade().is_some_and(|c| {
            c.current.lock().expect("current run").is_some()
                && c.harness.send(input, source, target)
        })
    }

    fn inbox(&self) -> Option<Arc<orrery_kernel::Inbox>> {
        self.0.upgrade()?.harness.inbox()
    }

    fn start(
        &self,
        input: UserInput,
        source: InputSource,
        shown: &orrery_ext_api::wire::Shown,
    ) -> Result<(), String> {
        use orrery_ext_api::wire::Shown;
        let control = self.0.upgrade().ok_or("the session has ended")?;
        if control.ended.load(Ordering::SeqCst) {
            return Err(ENDED.to_owned());
        }
        if control
            .flows
            .as_ref()
            .is_some_and(|f| f.busy() || f.needs_setup())
        {
            return Err("the person has a question on screen, or no model is set up: send again once they are done".to_owned());
        }
        if control.current.lock().expect("current run").is_some() {
            return Err(
                "a run is starting and takes no input yet: send again in a moment".to_owned(),
            );
        }
        let ext = match &source {
            InputSource::Extension { id } => id.clone(),
            _ => "an extension".to_owned(),
        };
        // Never drawn as the person's (decisions 0053, 0076): a turn nobody
        // typed, led by the extension's line, or by nothing when hidden.
        let lead = match shown {
            Shown::Lead(lead) => lead.clone(),
            Shown::Hidden => String::new(),
            _ => format!("{ext} · {}", input.text),
        };
        let by = orrery_proto::Origin::Extension {
            id: ext,
            via: orrery_proto::Via::Input,
        };
        control.start_input_by(input, Some(lead), by);
        Ok(())
    }
}

/// What a child `orrery ext browse --json` said of the list it has just
/// read into the cache this session reads: fresh, or why not.
struct Refreshed(Result<(), String>);

impl orrery_registry::Http for Refreshed {
    fn get(&self, _url: &str, _etag: Option<&str>) -> Result<orrery_registry::Reply, String> {
        // The child wrote the cache: the copy on disk is the current one.
        self.0.clone().map(|()| orrery_registry::Reply::NotModified)
    }
}

/// Refresh the extension list's cache in a child of this binary, and say how
/// it went: `Err` carries the child's own reason (`HTTP 500`), or says it
/// was unreachable.
fn refresh_list_in_a_child() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("unreachable: {e}"))?;
    let mut child = std::process::Command::new(exe);
    child
        .args(["ext", "browse", "--json"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    <orrery_platform::Os as orrery_platform::Processes>::no_console(&mut child);
    let out = child.output().map_err(|e| format!("unreachable: {e}"))?;
    list_state(&out.stdout)
}

/// The `list` object of `ext browse --json`, as the fetch's outcome.
fn list_state(stdout: &[u8]) -> Result<(), String> {
    let said: serde_json::Value =
        serde_json::from_slice(stdout).map_err(|_| "unreachable".to_owned())?;
    let list = &said["list"];
    if let Some(why) = list["failed"].as_str() {
        return Err(why.to_owned());
    }
    if list["offline"].as_bool().unwrap_or(true) {
        return Err("unreachable".to_owned());
    }
    Ok(())
}

/// The consent as its one-line question and one line per extension: a line
/// break inside a question's prompt reaches a client as a control character.
fn consent_parts(text: &str) -> (String, Vec<String>) {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let question = lines.next().unwrap_or("Install?").to_owned();
    (question, lines.map(str::to_owned).collect())
}

/// The one consent of an act (decision 0100 §3): every extension's asks, then
/// install them all, choose which (the rest left out), or cancel. The ids to
/// install; `Err` when nobody here can answer.
fn ask_consent(
    flows: Option<&Flows>,
    publisher: &Publisher,
    handle: &tokio::runtime::Handle,
    asks: &[crate::ext_view::act::Ask],
) -> Result<Vec<String>, String> {
    use orrery_ext_api::wire::AskKind;
    let Some(flows) = flows else {
        return Err(
            "nobody here can answer a consent: `orrery install <id>` at a terminal".to_owned(),
        );
    };
    let all = if asks.len() == 1 {
        "Install".to_owned()
    } else {
        format!("Install all {}", asks.len())
    };
    let mut choices = vec![all.clone()];
    if asks.len() > 1 {
        choices.push("Choose which".to_owned());
    }
    choices.push("Cancel".to_owned());
    let asked = |question: &str, choices: Vec<String>, many: bool| match handle
        .block_on(flows.ask_kind(question, &AskKind::Choose { choices, many }))
    {
        Ok(answer) => Ok(answer),
        Err(crate::flows::FlowError::Cancelled) => Ok(serde_json::Value::Null),
        Err(crate::flows::FlowError::Said(why)) => Err(why),
    };
    let label = |a: &crate::ext_view::act::Ask| format!("{} {}", a.id, a.version);
    let (question, lines) = consent_parts(&crate::ext_view::act::consent_text(asks));
    for line in lines {
        let mut said = orrery_proto::Surface::new(orrery_proto::SurfaceKind::Text {
            value: line,
            style: Some(orrery_proto::TextStyle::Muted),
        });
        said.id = Some(orrery_proto::SurfaceId::new());
        said.status = Some(orrery_proto::Status::Done);
        publisher.surface(said);
    }
    let pick = asked(&question, choices, false)?;
    match pick.as_str() {
        Some(p) if p == all => Ok(asks.iter().map(|a| a.id.clone()).collect()),
        Some("Choose which") => {
            // shortcut: nothing is ticked at first (the multi-pick has no default set); tick all when the question takes one.
            let picked = asked("Which to install?", asks.iter().map(label).collect(), true)?;
            let picked: Vec<&str> = picked
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .collect();
            Ok(asks
                .iter()
                .filter(|a| picked.contains(&label(a).as_str()))
                .map(|a| a.id.clone())
                .collect())
        }
        _ => Ok(Vec::new()),
    }
}

/// The text a filled-in MCP prompt says: its messages' text, in order.
pub(crate) fn prompt_text(filled: &serde_json::Value) -> String {
    filled["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            m["content"]["text"]
                .as_str()
                .or_else(|| m["content"].as_str())
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn echo_line(input: &UserInput) -> String {
    let names: Vec<String> = input
        .parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            p.filename()
                .map_or_else(|| format!("attachment {}", i + 1), str::to_owned)
        })
        .collect();
    if names.is_empty() {
        return input.text.clone();
    }
    format!(
        "{}
⎿ attached {}",
        input.text,
        names.join(" · ")
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_childs_report_of_the_list_is_fresh_failed_or_unreachable() {
        use super::list_state;
        let fresh = br#"{"list":{"source":"u","age_secs":0,"offline":false,"failed":null}}"#;
        assert_eq!(list_state(fresh), Ok(()));
        let failed =
            br#"{"list":{"source":"u","age_secs":90,"offline":false,"failed":"HTTP 500"}}"#;
        assert_eq!(list_state(failed), Err("HTTP 500".to_owned()));
        let offline = br#"{"list":{"source":"u","age_secs":90,"offline":true,"failed":null}}"#;
        assert_eq!(list_state(offline), Err("unreachable".to_owned()));
        assert_eq!(
            list_state(b"orrery: no list"),
            Err("unreachable".to_owned())
        );
    }

    use super::TasksAction;

    #[test]
    fn the_extensions_consent_has_no_line_break_inside_a_line() {
        let asks = [
            crate::ext_view::act::Ask {
                id: "anthropic".into(),
                version: "0.3.0".into(),
                grants: vec!["network".into()],
            },
            crate::ext_view::act::Ask {
                id: "gemini".into(),
                version: "0.2.0".into(),
                grants: Vec::new(),
            },
        ];
        let (question, lines) = super::consent_parts(&crate::ext_view::act::consent_text(&asks));
        assert_eq!(question, "Install 2 extensions? They ask for:");
        assert_eq!(lines, ["anthropic 0.3.0: network", "gemini 0.2.0: nothing"]);
        assert!(!question.contains('\n') && lines.iter().all(|l| !l.contains('\n')));
    }

    /// Plan 32 part D's contract: every way a client says `/tasks`.
    #[test]
    fn tasks_commands_parse_every_way_a_client_sends_them() {
        let s = |v: &str| Some(serde_json::Value::String(v.into()));
        assert_eq!(TasksAction::of("tasks", None), Some(TasksAction::Open));
        assert_eq!(
            TasksAction::of("/tasks", s("list").as_ref()),
            Some(TasksAction::Open)
        );
        assert_eq!(
            TasksAction::of("tasks", s("close").as_ref()),
            Some(TasksAction::Close)
        );
        assert_eq!(
            TasksAction::of("tasks", s("stop t3").as_ref()),
            Some(TasksAction::Stop("t3".into()))
        );
        assert_eq!(
            TasksAction::of("tasks", Some(&serde_json::json!({ "arg": "stop t3" }))),
            Some(TasksAction::Stop("t3".into()))
        );
        assert_eq!(
            TasksAction::of("tasks stop", s("t2").as_ref()),
            Some(TasksAction::Stop("t2".into()))
        );
        assert_eq!(
            TasksAction::of("tasks stop", Some(&serde_json::json!({ "id": "t2" }))),
            Some(TasksAction::Stop("t2".into()))
        );
        assert_eq!(TasksAction::of("tasks", s("frobnicate").as_ref()), None);
        assert_eq!(TasksAction::of("model", None), None);
    }
}
