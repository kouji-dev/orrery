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
use orrery_proto::{InputSource, Request, SendResult, SendTarget, TurnId, UserInput};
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
            flows.set_offers(session.harness().offers().clone(), session.harness().tool_commands());
            // A tool may ask the person (decision 0023): there is one here.
            session.harness().offers().set_asker(flows.asker());
        }
        Arc::new(Self {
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
        })
    }

    /// The harness this control drives.
    #[must_use]
    pub fn harness(&self) -> &Arc<Harness> {
        &self.harness
    }

    /// The flows, for the command that opens the session to start them.
    #[must_use]
    pub fn flows(&self) -> Option<&Arc<Flows>> {
        self.flows.as_ref()
    }

    /// Run a command. Refused in words when this session has no flows.
    pub fn command(&self, name: &str, args: Option<serde_json::Value>) {
        match &self.flows {
            Some(flows) => flows.command(name, args),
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
        self.watches.lock().expect("watches").insert(watch, disposer);
        Ok((watch, now))
    }

    /// Stop a watch. False when there was none by that id.
    pub fn unwatch(&self, watch: u64) -> bool {
        let gone = self.watches.lock().expect("watches").remove(&watch);
        gone.map(orrery_ext_api::offer::Disposer::dispose).is_some()
    }

    /// An answer to a surface. False when nothing was waiting for it.
    pub fn intent(&self, surface: &str, value: serde_json::Value) -> bool {
        let (Some(flows), Ok(surface)) = (&self.flows, surface.parse()) else {
            return false;
        };
        flows.intent(surface, value)
    }

    /// An action on a node of the UI document. False when nothing was
    /// waiting on it.
    pub fn ui_intent(&self, node: &str, action: &str, value: serde_json::Value) -> bool {
        self.flows
            .as_ref()
            .is_some_and(|flows| flows.ui_intent(node, action, value))
    }

    /// Answer a consent prompt. False when the id does not parse or nothing
    /// was waiting on it.
    pub fn consent(&self, prompt: &str, answer: orrery_proto::ConsentAnswerKind) -> bool {
        prompt
            .parse()
            .is_ok_and(|prompt| self.hub.answer(prompt, answer))
    }

    /// Stop everything in flight: every turn, and the flow if one is up.
    pub fn cancel_all(&self) {
        for cancel in self.running.lock().expect("running turns").values() {
            cancel.cancel();
        }
        if let Some(flows) = &self.flows {
            flows.cancel();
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
        let cancel = self.running.lock().expect("running turns").get(&turn).cloned();
        if let Some(cancel) = cancel {
            let working = self.harness.agents_working();
            if working == 0 {
                cancel.cancel();
                return;
            }
            // Agents are working: their extensions are asked to close them
            // first, and the dock says a second Esc forces it.
            let force = CancellationToken::new();
            self.closing
                .lock()
                .expect("closing")
                .insert(turn, force.clone());
            let plural = if working == 1 { "" } else { "s" };
            self.publisher
                .ui_agents_note(Some(format!("closing {working} agent{plural}… esc again to force")));
            let (harness, publisher, closing) = (
                Arc::clone(&self.harness),
                Arc::clone(&self.publisher),
                Arc::clone(&self.closing),
            );
            self.handle.spawn(async move {
                harness.close_agents("cancelled", force).await;
                publisher.ui_agents_note(None);
                cancel.cancel();
                closing.lock().expect("closing").remove(&turn);
            });
            return;
        }
        if let Some(flows) = &self.flows
            && flows.busy()
        {
            flows.cancel();
        }
    }

    /// Start a turn and return at once with the run id.
    ///
    /// **Never waits for the turn.** A listener calls this from a sync fn while
    /// the client that asked is still being written to; blocking here would
    /// stall the very connection that is meant to be watching.
    pub fn submit(&self, prompt: String) -> TurnId {
        self.send(prompt, SendTarget::Steer).0
    }

    /// Send input to the session's run: it joins the run in flight at
    /// `target`, or starts a run when none is going (decision 0008). Returns
    /// the run's id and what happened.
    ///
    /// **Never waits for the run**, for the same reason as [`Self::submit`].
    pub fn send(&self, prompt: String, target: SendTarget) -> (TurnId, SendResult) {
        let joined = *self.current.lock().expect("current run");
        if let Some(turn) = joined
            && self.harness.send(
                UserInput::text(prompt.clone()),
                InputSource::Person,
                target,
            )
        {
            self.publisher.run_input(&prompt, target);
            return (turn, SendResult::Delivered);
        }
        (self.start(prompt), SendResult::Started)
    }

    /// Start a run with this prompt and return at once with its id.
    fn start(&self, prompt: String) -> TurnId {
        let turn = TurnId::new();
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
        self.publisher.ui_echo(turn, &prompt);
        // What `!command` printed goes with this message: the model sees what
        // the person saw.
        let prompt = match self.flows.as_ref().map(|f| f.take_notes()) {
            Some(notes) if !notes.is_empty() => format!("{}\n\n{prompt}", notes.join("\n\n")),
            _ => prompt,
        };
        let cancel = CancellationToken::new();
        self.running
            .lock()
            .expect("running turns")
            .insert(turn, cancel.clone());
        let harness = self.harness.clone();
        let publisher = self.publisher.clone();
        let turns = self.turns.clone();
        let running = Arc::clone(&self.running);
        let current = Arc::clone(&self.current);
        *current.lock().expect("current run") = Some(turn);
        turns.fetch_add(1, Ordering::SeqCst);
        self.handle.spawn(async move {
            let _ = Session::submit(harness, publisher, turn, prompt, cancel).await;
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
        match request {
            Request::TurnSubmit { input, .. } => {
                let turn = self.submit(input.text);
                Ok(serde_json::json!({ "turn": turn.to_string() }))
            }
            Request::RunSend { input, target, .. } => {
                let (turn, result) = self.send(input.text, target);
                Ok(serde_json::json!({ "turn": turn.to_string(), "result": result }))
            }
            Request::TurnCancel { turn, .. } => {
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
            Request::ConsentAnswer { prompt, answer, .. } => {
                Ok(serde_json::json!({ "accepted": self.hub.answer(prompt, answer) }))
            }
            Request::Intent { surface, value, .. } => Ok(serde_json::json!({
                "accepted": self.intent(&surface.to_string(), value)
            })),
            Request::UiIntent {
                node,
                action,
                value,
                ..
            } => Ok(serde_json::json!({
                "accepted": self.ui_intent(node.as_str(), &action.0, value)
            })),
            Request::Command { name, args, .. } => {
                self.command(&name, args);
                Ok(serde_json::Value::Null)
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
