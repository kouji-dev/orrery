//! The node's terminals (harness decisions 0145 and 0166): any command in a
//! pseudo-terminal (ConPTY on Windows), outliving the client that opened it.
//!
//! Each part is its own module, and this one only puts them together (plan 60):
//!
//! | Module | Its one concern |
//! |---|---|
//! | [`pty`] | A program in a pseudo-terminal: spawn, read, write, resize, exit. |
//! | [`screen`] | What is on the screen: an emulator fed every chunk, and its snapshot. |
//! | [`log`] | The numbered chunks and the bytes kept for a v1 replay. |
//! | [`stream`] | A v2 client's subscription: its queue, its acknowledgements, its resync. |
//! | [`size`] | Which client decides the size. |
//! | [`signals`] | What the terminal is doing, read from its output and its hooks. |
//! | [`tree`] | What its program started: ended with it, or named when it stays. |
//! | [`registry`] | The terminals held: ids, names, lifetime. |
//! | [`wire`] | The protocol, v1 and v2. |
//!
//! Every chunk the pty gives is cut back to whole UTF-8 characters (the cut
//! one goes with the next read), numbered, fed to the screen, read for signals,
//! and handed to every v1 connection and v2 subscription, under one lock, in
//! that order: an attach sees each chunk once, in its snapshot or after it.
//!
//! **v1** (`terminal.attach` without `v`): the last 256 KiB of output as one
//! `terminal.output` frame, then every new chunk, on the connection that
//! attached. A connection that falls far behind skips chunks (`seq` jumps).
//!
//! **v2** (`"v": 2`): the reply carries a snapshot that redraws the screen and
//! its scrollback's tail, and a subscription (`sub`). Live chunks follow from
//! the snapshot's `seq`, each frame carrying `sub`. One subscription per
//! connection per terminal: attaching again replaces it; `terminal.detach` or a
//! closed connection ends it. The client acknowledges (`terminal.ack`); past
//! 1 MiB unacknowledged, what waits is dropped and one `terminal.resync` with a
//! new snapshot is sent. The pty's reader never waits for a client.
//!
//! **One size**: the last v2 subscription that typed decides; another's
//! `terminal.resize` is kept until it types. Every v2 subscription hears
//! `terminal.size`. A v1 `terminal.resize` is applied at once, as before.
//! Input that is only reports (focus, the mouse, an emulator's answers) is no
//! typing; an empty input is, and writes nothing. When the one that decided
//! leaves, the client that asked for a size last decides, and its size applies. An emulator's answer is
//! written only from the client that decides, or from any when nobody does:
//! the program asked once (decision 0224).
//!
//! A bell (`\x07`) in the output marks it `needs-you` until the next input.
//! Its state is read as its launcher says (decision 0151): under `osc` (the
//! default) OSC 9;4 progress says `working` or `done` and an OSC 9 or 777
//! notification says `needs-you`; under `hooks` the CLI's hooks say so with
//! `terminal.notify` (`orrery node notify`), which every route takes. A change
//! goes to every attached connection as a `terminal.state` frame. Its process
//! gets the terminal's id in `ORRERY_TERMINAL`, and the proof of that id in
//! `ORRERY_SESSION_PROOF` (`orrery command` shows it to the node).
//!
//! A `terminal.notify` with `ask` (decision 0173) is a needs-you that says
//! what it asks: the terminal keeps `{ id, kind, text, tool }` while that needs-you
//! holds, a permission only over a tool its launcher lists, as `terminal.asking`
//! (`orrery node asking`, decision 0216) said before it; and `terminal.state` frames, `terminal.list` rows and a v2 attach's
//! reply carry it. `terminal.answer` types its keys only while that `id` is
//! still asked; then it is an input.
//!
//! A `terminal.notify` can carry the prompt sent or the answer given: the terminal keeps the first prompt and the
//! last answer in memory, and only `terminal.said` gives them.
//!
//! `terminal.rename` changes the name `terminal.list` shows; every connection
//! attached to it hears `terminal.renamed`.
//!
//! `terminal.close` with `tree` (a person's Stop) ends the program and what it started, as far as living parents say it
//! did; what detached is named in the answer, and `terminal.left` ends it. Without `tree`: the program alone. See [`tree`].
//!
//! # Limits
//!
//! - v1: output older than the last 256 KiB is gone after a reattach.
//! - A node restart ends every terminal.
//! - Each terminal keeps an emulator: its grid and 2 000 lines of scrollback
//!   (a few MB for a wide terminal). A snapshot copies the screen once while it
//!   is made, and carries at most 500 lines of scrollback.
//! - A snapshot restores what [`screen`] lists, not character sets, tab stops,
//!   hyperlinks or images; the live bytes still carry those.
//! - Two clients at two sizes: the one that did not type last sees the screen
//!   at the other's size until it types.
//! - A v2 client that never acknowledges is resynced every 1 MiB of output.
//! - `needs-you` is a guess from the bell; a CLI that never rings, sends no
//!   OSC and reports nothing shows `running`.
//! - A BEL that ends an OSC sequence (a title change) is not a bell.
//! - An OSC sequence over 1 KiB is read as far as 1 KiB.
//! - A bell keeps a standing ask (a CLI may ring with its prompt); an OSC
//!   needs-you under `osc` ends it, leaving a needs-you that asks nothing.
//! - A rename of an exited terminal reaches `terminal.list` only: nothing
//!   streams from it any more. A rename is gone with the node, as the terminal is.

mod log;
mod pty;
mod registry;
pub mod screen;
mod signals;
mod size;
mod stream;
mod tree;
mod wire;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use orrery_proto::terminal::TerminalAccount;
use orrery_transport::actions::Proofs;
use orrery_transport::node::{Push, Terminals};
use serde_json::{Value, json};
use tokio::sync::{Notify, broadcast};

pub(crate) use pty::path_to_orrery;
pub use pty::{
    ACCOUNT_VARS_ENV, NODE_ID_ENV, PROOF_ENV, SESSION_ENV, TERMINAL_ENV, TERMINAL_RUN_ENV,
};

use log::{ChunkSeq, Log, Utf8Carry};
use pty::Pty;
use registry::Registry;
use screen::{Screen, Vt100Screen};
use signals::{Activity, AskKind, Asked, Route, Signals};
use size::{SizeRule, TerminalSize};
use stream::{Next, SNAPSHOT_TAIL_LINES, SubId, Subscription, UNACKED_LIMIT};
use wire::{Ask, TerminalSaid};

/// What a terminal publishes, to v1 connections and v2 subscriptions alike.
#[derive(Clone, Debug)]
enum Event {
    Output {
        seq: ChunkSeq,
        data: Arc<[u8]>,
    },
    State {
        activity: Activity,
        asked: Option<Asked>,
    },
    Renamed(String),
    Exit {
        code: i64,
    },
    Size(TerminalSize),
}

/// A v2 subscription and how its forwarder is woken.
struct Link {
    sub: Mutex<Subscription<Event>>,
    wake: Notify,
    ended: AtomicBool,
}

impl Link {
    fn new() -> Self {
        Self {
            sub: Mutex::new(Subscription::new(UNACKED_LIMIT)),
            wake: Notify::new(),
            ended: AtomicBool::new(false),
        }
    }

    fn end(&self) {
        self.ended.store(true, Ordering::Release);
        self.wake.notify_one();
    }
}

struct Sub {
    id: SubId,
    /// Its connection: one subscription per connection per terminal.
    conn: Push,
    link: Arc<Link>,
}

/// What changes as a terminal runs, all under one lock.
struct Live {
    log: Log,
    /// A character the last read ended inside.
    carry: Utf8Carry,
    signals: Signals,
    screen: Box<dyn Screen>,
    size: SizeRule<SubId>,
    exit: Option<i64>,
    subs: Vec<Sub>,
    /// The first prompt and the last answer: for `terminal.said` alone, never in an [`Event`] or a listing.
    said: TerminalSaid,
}

impl Live {
    fn activity(&self) -> Activity {
        self.signals.activity(self.exit.is_some())
    }

    /// What its needs-you asks; nothing once it exited.
    fn asked(&self) -> Option<&Asked> {
        self.signals.asked().filter(|_| self.exit.is_none())
    }

    /// What a `terminal.state` frame says: a change in any of it is published, so an Allow that went is not drawn.
    fn mark(&self) -> (Activity, Option<(u64, AskKind)>) {
        (self.activity(), self.asked().map(|a| (a.id, a.kind)))
    }

    fn state(&self) -> Event {
        Event::State {
            activity: self.activity(),
            asked: self.asked().cloned(),
        }
    }

    fn sub_of(&self, conn: &Push) -> Option<SubId> {
        self.subs
            .iter()
            .find(|s| s.conn.same_channel(conn))
            .map(|s| s.id)
    }

    /// `id` left. The size that applies now, when its leaving changes it.
    fn leave(&mut self, id: SubId) -> Option<TerminalSize> {
        if let Some(at) = self.subs.iter().position(|s| s.id == id) {
            self.subs.remove(at).link.end();
        }
        let back = self.size.gone(id)?;
        // An ended one keeps the size its last screen was drawn at.
        if self.exit.is_some() {
            return None;
        }
        self.size.ask(None, back)
    }
}

/// What the pty's threads, the requests and the forwarders share.
struct Shared {
    live: Mutex<Live>,
    events: broadcast::Sender<Event>,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Live> {
        self.live.lock().expect("terminal")
    }

    /// Send `event` to every v2 subscription and v1 connection; under the lock.
    fn publish(&self, live: &Live, event: Event) {
        for s in &live.subs {
            let mut sub = s.link.sub.lock().expect("subscription");
            match &event {
                Event::State { .. } => sub.latest(event.clone()),
                _ => sub.note(event.clone()),
            }
            drop(sub);
            s.link.wake.notify_one();
        }
        let _ = self.events.send(event);
    }

    /// Change the state under the lock with `change`; a change is published.
    fn change(&self, change: impl FnOnce(&mut Live)) {
        let mut live = self.lock();
        let before = live.mark();
        change(&mut live);
        if live.mark() != before {
            self.publish(&live, live.state());
        }
    }

    /// A chunk of output: numbered, drawn, read, and sent to whoever is attached.
    fn output(&self, data: &[u8]) {
        let mut live = self.lock();
        let data = live.carry.whole(data);
        self.chunk(&mut live, &data);
    }

    fn chunk(&self, live: &mut Live, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let before = live.mark();
        let seq = live.log.push(data);
        live.screen.feed(data);
        live.signals.read(data);
        let data: Arc<[u8]> = data.into();
        for s in &live.subs {
            s.link
                .sub
                .lock()
                .expect("subscription")
                .offer(seq, Arc::clone(&data));
            s.link.wake.notify_one();
        }
        // Sent under the lock, so an attach sees each chunk once: kept or live.
        let _ = self.events.send(Event::Output { seq, data });
        if live.mark() != before {
            self.publish(live, live.state());
        }
    }

    fn exited(&self, code: i64) {
        let mut live = self.lock();
        let rest = live.carry.rest();
        self.chunk(&mut live, &rest);
        live.exit = Some(code);
        self.publish(&live, Event::Exit { code });
    }

    /// A new snapshot for `id`, which owes nothing after it.
    fn resync(&self, id: SubId) -> Option<(ChunkSeq, TerminalSize, Vec<u8>)> {
        let mut guard = self.lock();
        let live = &mut *guard;
        let link = Arc::clone(&live.subs.iter().find(|s| s.id == id)?.link);
        let snapshot = live.screen.snapshot(SNAPSHOT_TAIL_LINES);
        link.sub.lock().expect("subscription").resynced();
        Some((live.log.seq(), live.size.current(), snapshot))
    }
}

/// How a terminal is listed; only `name` changes.
struct Listing {
    name: String,
    command: String,
    cwd: String,
    started: u64,
}

struct Term {
    id: String,
    /// What its programs carry in [`TERMINAL_RUN_ENV`].
    run: String,
    /// The name of the account it was started on.
    account: Option<String>,
    listing: Mutex<Listing>,
    pty: Pty,
    /// The answer of a close with `tree`, once it is over: a second one waits here and gets the same.
    closed: Mutex<Option<Value>>,
    shared: Arc<Shared>,
}

impl Term {
    /// `size` is the terminal's now: to the pty, the screen and every v2 subscription.
    fn apply(&self, live: &mut Live, size: TerminalSize) -> Result<(), String> {
        let resized = self
            .pty
            .resize(size)
            .map_err(|why| format!("`{}` {why}", self.id));
        live.screen.resize(size.cols, size.rows);
        self.shared.publish(live, Event::Size(size));
        resized
    }

    fn unsubscribe(&self, id: SubId) {
        let mut live = self.shared.lock();
        if let Some(size) = live.leave(id) {
            // A pty that takes no size has just ended: its exit says so.
            let _ = self.apply(&mut live, size);
        }
    }
}

/// The v2 subscriptions on the node, for `terminal.ack` and `terminal.detach`.
type SubTable = Arc<Mutex<HashMap<SubId, (String, Arc<Link>)>>>;

/// Every terminal the node hosts.
#[derive(Default)]
pub struct TerminalTable {
    terminals: Registry<Term>,
    subs: SubTable,
    next_sub: AtomicU64,
    /// The machine's processes between two `node.processes`.
    sampler: Mutex<crate::processes::Sampler>,
    trees: tree::Trees,
    /// This node's id, put in every terminal's `ORRERY_NODE_ID` (decision 0187).
    node: Option<String>,
    /// What makes each terminal's `ORRERY_SESSION_PROOF`.
    proofs: Option<Arc<Proofs>>,
}

impl std::fmt::Debug for TerminalTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalTable")
            .field("terminals", &self.terminals.len())
            .finish()
    }
}

impl TerminalTable {
    /// No terminals yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Every terminal it starts gets `ORRERY_NODE_ID=<node>`; without, none does.
    #[must_use]
    pub fn with_node(mut self, node: impl Into<String>) -> Self {
        self.node = Some(node.into());
        self
    }

    /// Every terminal it starts gets the proof of its own id, made by `proofs`; without, none does.
    #[must_use]
    pub fn with_proofs(mut self, proofs: Arc<Proofs>) -> Self {
        self.proofs = Some(proofs);
        self
    }

    /// For the tests that stop a session: a process `may` does not take is refused, whatever a fault in the search of
    /// what a session started would find.
    #[doc(hidden)]
    #[must_use]
    pub fn ending_only(mut self, may: impl Fn(u32) -> bool + Send + Sync + 'static) -> Self {
        self.trees = tree::Trees::ending_only(may);
        self
    }

    /// What is never of a terminal's tree: this node and the programs of its terminals but `terminal`.
    fn apart(&self, terminal: &str) -> Vec<u32> {
        self.terminals
            .all()
            .iter()
            .filter(|t| t.id != terminal)
            .filter_map(|t| t.pty.pid().filter(|_| t.shared.lock().exit.is_none()))
            .chain([std::process::id()])
            .collect()
    }

    /// `session` absent: the terminal is its own session (its id in `ORRERY_SESSION`).
    #[allow(clippy::too_many_arguments)]
    fn open(
        &self,
        command: &str,
        args: &[String],
        cwd: Option<&str>,
        size: TerminalSize,
        name: Option<&str>,
        route: Route,
        session: Option<&str>,
        env: &std::collections::BTreeMap<String, String>,
        account: Option<&TerminalAccount>,
    ) -> Result<Arc<Term>, String> {
        let cwd = pty::folder(cwd)?;
        let id = self.terminals.next_id();
        let shared = Arc::new(Shared {
            live: Mutex::new(Live {
                log: Log::new(wire::V1_KEPT_BYTES),
                carry: Utf8Carry::default(),
                signals: Signals::new(route),
                screen: Box::new(Vt100Screen::new(size.cols, size.rows)),
                size: SizeRule::new(size),
                exit: None,
                subs: Vec::new(),
                said: TerminalSaid::default(),
            }),
            events: broadcast::channel(1024).0,
        });
        let run = format!("{id}.{}.{}", std::process::id(), registry::unix_ms());
        let proof = self.proofs.as_ref().map(|p| p.of(&id));
        let (reading, waiting) = (Arc::clone(&shared), Arc::clone(&shared));
        let spec = pty::Spec {
            command,
            args,
            env,
            account,
            size,
            id: &id,
            run: &run,
            session: session.filter(|s| !s.is_empty()).unwrap_or(&id),
            node: self.node.as_deref(),
            proof: proof.as_deref(),
        };
        let pty = Pty::start(
            &spec,
            &cwd,
            move |data| reading.output(data),
            move |code| waiting.exited(code),
        )?;
        let term = Arc::new(Term {
            id: id.clone(),
            run,
            account: account.map(|a| a.name.clone()),
            listing: Mutex::new(Listing {
                name: name.map_or_else(|| command.to_owned(), str::to_owned),
                command: command.to_owned(),
                cwd: cwd.to_string_lossy().into_owned(),
                started: registry::unix_ms(),
            }),
            pty,
            closed: Mutex::new(None),
            shared,
        });
        self.terminals.insert(id, Arc::clone(&term));
        Ok(term)
    }

    fn list(&self) -> Value {
        let terms = self.terminals.all();
        let seen: Vec<(Activity, Option<Asked>, Option<i64>, Listing)> = terms
            .iter()
            .map(|t| {
                let (activity, asked, exit) = {
                    let live = t.shared.lock();
                    (live.activity(), live.asked().cloned(), live.exit)
                };
                let l = t.listing.lock().expect("terminal");
                let listing = Listing {
                    name: l.name.clone(),
                    command: l.command.clone(),
                    cwd: l.cwd.clone(),
                    started: l.started,
                };
                (activity, asked, exit, listing)
            })
            .collect();
        let rows: Vec<wire::Row<'_>> = terms
            .iter()
            .zip(&seen)
            .map(|(t, (activity, asked, exit, l))| wire::Row {
                terminal: &t.id,
                name: &l.name,
                command: &l.command,
                cwd: &l.cwd,
                started: l.started,
                activity: *activity,
                ask: asked.as_ref(),
                exit: *exit,
                account: t.account.as_deref(),
            })
            .collect();
        wire::list(&rows)
    }

    /// `node.processes` (decision 0160 §8): `app` (or none) with this node's
    /// own process; see [`crate::processes`].
    fn processes(&self, app: Option<u32>) -> Value {
        let terminals: Vec<crate::processes::TermProc> = self
            .terminals
            .all()
            .iter()
            .filter(|t| t.shared.lock().exit.is_none())
            .filter_map(|t| {
                Some(crate::processes::TermProc {
                    terminal: t.id.clone(),
                    name: t.listing.lock().expect("terminal").name.clone(),
                    pid: t.pty.pid()?,
                })
            })
            .collect();
        // Only the app's, the node's and the terminals' trees are measured, not every process on the machine.
        let roots: Vec<u32> = app
            .into_iter()
            .chain([std::process::id()])
            .chain(terminals.iter().map(|t| t.pid))
            .collect();
        let procs = self.sampler.lock().expect("sampler").read_tree(&roots);
        crate::processes::answer(&procs, app, std::process::id(), &terminals)
    }

    fn attach_v1(term: &Term, push: Push) -> Value {
        let (replay, seq, exit, activity, state, mut events) = {
            let live = term.shared.lock();
            (
                live.log.kept(),
                live.log.seq(),
                live.exit,
                live.activity(),
                live.state(),
                term.shared.events.subscribe(),
            )
        };
        let terminal = term.id.clone();
        tokio::runtime::Handle::current().spawn(async move {
            let send = |v: Value| push.send(v);
            if !replay.is_empty()
                && send(wire::v1::replay(&terminal, seq, &replay))
                    .await
                    .is_err()
            {
                return;
            }
            if let Some(code) = exit {
                let _ = send(wire::v1::event(&terminal, &Event::Exit { code }).unwrap_or_default())
                    .await;
                return;
            }
            if send(wire::v1::event(&terminal, &state).unwrap_or_default())
                .await
                .is_err()
            {
                return;
            }
            loop {
                let event = tokio::select! {
                    () = push.closed() => return,
                    event = events.recv() => event,
                };
                let event = match event {
                    Ok(event) => event,
                    // Fell behind: `seq` jumps, and the client may attach again.
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => return,
                };
                let Some(value) = wire::v1::event(&terminal, &event) else {
                    continue;
                };
                if send(value).await.is_err() || matches!(event, Event::Exit { .. }) {
                    return;
                }
            }
        });
        wire::v1::attached(&term.id, seq, activity)
    }

    fn attach_v2(&self, term: &Arc<Term>, push: Push) -> Value {
        let id = SubId(self.next_sub.fetch_add(1, Ordering::Relaxed) + 1);
        let link = Arc::new(Link::new());
        let (replaced, reply) = {
            let mut guard = term.shared.lock();
            let live = &mut *guard;
            // Never two streams on one connection: the new one replaces the old.
            let replaced = live
                .subs
                .iter()
                .position(|s| s.conn.same_channel(&push))
                .map(|at| live.subs.remove(at));
            if let Some(old) = &replaced {
                old.link.end();
                live.size.renewed(old.id, id);
            }
            let snapshot = live.screen.snapshot(SNAPSHOT_TAIL_LINES);
            if let Some(code) = live.exit {
                link.sub
                    .lock()
                    .expect("subscription")
                    .note(Event::Exit { code });
            }
            live.subs.push(Sub {
                id,
                conn: push.clone(),
                link: Arc::clone(&link),
            });
            let reply = wire::v2::attached(
                &term.id,
                id,
                live.log.seq(),
                (live.activity(), live.asked()),
                live.size.current(),
                &snapshot,
            );
            (replaced.map(|s| s.id), reply)
        };
        {
            let mut subs = self.subs.lock().expect("subscriptions");
            if let Some(old) = replaced {
                subs.remove(&old);
            }
            subs.insert(id, (term.id.clone(), Arc::clone(&link)));
        }
        let (shared, subs, terminal) = (
            Arc::clone(&term.shared),
            Arc::clone(&self.subs),
            term.id.clone(),
        );
        // Weak: a client that stays keeps no closed terminal's pty.
        let held = Arc::downgrade(term);
        tokio::runtime::Handle::current().spawn(async move {
            forward(&shared, &terminal, id, &link, &push).await;
            match held.upgrade() {
                Some(term) => term.unsubscribe(id),
                None => {
                    shared.lock().leave(id);
                }
            }
            subs.lock().expect("subscriptions").remove(&id);
        });
        reply
    }
}

/// Send what waits for `id` until it ends, its connection closes or the terminal exits.
async fn forward(shared: &Shared, terminal: &str, id: SubId, link: &Link, push: &Push) {
    loop {
        if link.ended.load(Ordering::Acquire) {
            return;
        }
        let next = link.sub.lock().expect("subscription").take();
        let (frame, last) = match next {
            None => {
                tokio::select! {
                    () = link.wake.notified() => continue,
                    () = push.closed() => return,
                }
            }
            Some(Next::Chunk(seq, data)) => (
                wire::v2::event(terminal, id, &Event::Output { seq, data }),
                false,
            ),
            Some(Next::Note(event)) => {
                let last = matches!(event, Event::Exit { .. });
                (wire::v2::event(terminal, id, &event), last)
            }
            Some(Next::Resync) => {
                let Some((seq, size, snapshot)) = shared.resync(id) else {
                    return;
                };
                (wire::v2::resync(terminal, id, seq, size, &snapshot), false)
            }
        };
        if push.send(frame).await.is_err() || last {
            return;
        }
    }
}

/// What `terminal.input` (and `terminal.answer`) says when the pty takes no keys.
fn no_input(terminal: &str, why: impl std::fmt::Display) -> String {
    format!("`{terminal}` takes no input: {why}; it may have exited")
}

impl Terminals for TerminalTable {
    fn answer(&self, raw: &Value, push: Option<Push>) -> Result<Value, String> {
        match wire::read(raw)? {
            Ask::Processes { app } => Ok(self.processes(app)),
            Ask::Open {
                command,
                args,
                cwd,
                size,
                name,
                route,
                session,
                env,
                account,
            } => {
                let term = self.open(
                    &command,
                    &args,
                    cwd.as_deref(),
                    size,
                    name.as_deref(),
                    route,
                    session.as_deref(),
                    &env,
                    account.as_ref(),
                )?;
                let started = term.listing.lock().expect("terminal").started;
                let mut answer = json!({ "terminal": term.id, "started": started });
                if account.is_some() {
                    answer["without"] = json!(term.pty.without());
                }
                Ok(answer)
            }
            Ask::Answer {
                terminal,
                ask,
                input,
            } => {
                let term = self.terminals.get(&terminal)?;
                let mut claimed = false;
                // Checked and ended under the lock: two answers, or an answer and the
                // person's typing, never both reach the pty as the answer.
                term.shared.change(|live| {
                    claimed = live.signals.answered(ask, &input);
                });
                if !claimed {
                    return Err(if term.shared.lock().exit.is_some() {
                        no_input(&terminal, "its process ended")
                    } else {
                        wire::not_asking()
                    });
                }
                term.pty.write(&input).map_err(|e| no_input(&terminal, e))?;
                Ok(json!({}))
            }
            Ask::Input {
                terminal,
                data,
                guard,
            } => {
                let term = self.terminals.get(&terminal)?;
                // Checked and taken as typing under one lock, as an answer is: a question that opens after a client
                // looked is still never answered by the text.
                let mut refused = None;
                let reports = signals::only_reports(&data);
                term.shared.change(|live| {
                    refused = guard
                        .filter(|_| live.exit.is_none())
                        .and_then(|g| live.signals.refuses(g));
                    if refused.is_none() && !reports {
                        live.signals.typed(&data);
                    }
                });
                if let Some(why) = refused {
                    return Err(why.to_owned());
                }
                if let Some(push) = &push {
                    let mut live = term.shared.lock();
                    if let Some(sub) = live.sub_of(push) {
                        if signals::only_answers(&data)
                            && live.size.typist().is_some_and(|typist| typist != sub)
                        {
                            return Ok(json!({}));
                        }
                        // An empty input takes the size and types nothing.
                        if let Some(size) = (data.is_empty() || !reports)
                            .then(|| live.size.typed(sub))
                            .flatten()
                        {
                            // Exited: the write below says so.
                            let _ = term.apply(&mut live, size);
                        }
                    }
                }
                term.pty.write(&data).map_err(|e| no_input(&terminal, e))?;
                Ok(json!({}))
            }
            Ask::Resize { terminal, size } => {
                let term = self.terminals.get(&terminal)?;
                let mut live = term.shared.lock();
                let who = push.as_ref().and_then(|p| live.sub_of(p));
                if who.is_none() {
                    // v1: applied at once, as before.
                    term.pty
                        .resize(size)
                        .map_err(|why| format!("`{terminal}` {why}"))?;
                }
                if let Some(now) = live.size.ask(who, size) {
                    let applied = term.apply(&mut live, now);
                    if who.is_some() {
                        applied?;
                    }
                }
                Ok(json!({}))
            }
            Ask::Close {
                terminal,
                tree: true,
            } => {
                let term = self.terminals.get(&terminal)?;
                let mut closed = term.closed.lock().expect("terminal");
                if let Some(answer) = &*closed {
                    return Ok(answer.clone());
                }
                let running = term.shared.lock().exit.is_none();
                let left = self.trees.stop(
                    &terminal,
                    &term.run,
                    term.pty.program().filter(|_| running),
                    &self.apart(&terminal),
                    || {
                        if running {
                            term.pty.kill();
                        }
                    },
                );
                self.terminals.remove(&terminal);
                let mut answer = json!({ "closed": terminal });
                wire::left(&mut answer, left.as_deref());
                *closed = Some(answer.clone());
                Ok(answer)
            }
            Ask::EndLeft { terminal } => {
                let left = self
                    .trees
                    .end_left(&terminal, &self.apart(&terminal))
                    .ok_or_else(wire::left_unknown)?;
                let mut answer = json!({});
                wire::left(&mut answer, Some(&left));
                Ok(answer)
            }
            Ask::Close {
                terminal,
                tree: false,
            } => {
                let term = self.terminals.get(&terminal)?;
                if term.shared.lock().exit.is_none() {
                    term.pty.kill();
                }
                self.terminals.remove(&terminal);
                Ok(json!({ "closed": terminal }))
            }
            Ask::Notify {
                terminal,
                said,
                asked,
                failed,
                tool,
                words,
            } => {
                let term = self.terminals.get(&terminal)?;
                term.shared.change(|live| {
                    if live.exit.is_none() {
                        let prompted = words.prompt.is_some();
                        live.said.prompt = live.said.prompt.take().or(words.prompt);
                        live.said.answer = words.answer.or(live.said.answer.take());
                        match asked {
                            Some((kind, text)) => live.signals.ask(kind, text),
                            None if failed => live.signals.failed(),
                            None => live.signals.hook(said, tool.as_deref(), prompted),
                        }
                    }
                });
                Ok(json!({}))
            }
            Ask::Asking {
                terminal,
                tool,
                listed,
            } => {
                let term = self.terminals.get(&terminal)?;
                term.shared.change(|live| {
                    if live.exit.is_none() {
                        live.signals.asking(tool, listed);
                    }
                });
                Ok(json!({}))
            }
            Ask::Said { terminal } => {
                let term = self.terminals.get(&terminal)?;
                let live = term.shared.lock();
                Ok(wire::said(&live.said))
            }
            Ask::List => Ok(self.list()),
            Ask::Rename { terminal, name } => {
                let term = self.terminals.get(&terminal)?;
                let mut listing = term.listing.lock().expect("terminal");
                let name = registry::renamed(&listing.name, &name)?;
                listing.name.clone_from(&name);
                // Under the lock, so two renames reach every connection in the order they were taken.
                let live = term.shared.lock();
                term.shared.publish(&live, Event::Renamed(name.clone()));
                Ok(json!({ "terminal": terminal, "name": name }))
            }
            Ask::Attach { terminal, v2 } => {
                let push = push.ok_or_else(wire::attach_needs_a_stream)?;
                let term = self.terminals.get(&terminal)?;
                Ok(if v2 {
                    self.attach_v2(&term, push)
                } else {
                    Self::attach_v1(&term, push)
                })
            }
            Ask::Detach { sub } => {
                let gone = self.subs.lock().expect("subscriptions").remove(&sub);
                if let Some((terminal, link)) = gone {
                    link.end();
                    if let Ok(term) = self.terminals.get(&terminal) {
                        term.unsubscribe(sub);
                    }
                }
                Ok(json!({}))
            }
            Ask::Ack { sub, seq } => {
                let link = self
                    .subs
                    .lock()
                    .expect("subscriptions")
                    .get(&sub)
                    .map(|(_, link)| Arc::clone(link));
                // An ack for a subscription already ended is nothing to do.
                if let Some(link) = link {
                    link.sub.lock().expect("subscription").ack(seq);
                }
                Ok(json!({}))
            }
        }
    }

    fn cwds(&self) -> Vec<PathBuf> {
        self.terminals
            .all()
            .iter()
            .map(|t| PathBuf::from(&t.listing.lock().expect("terminal").cwd))
            .collect()
    }
}
