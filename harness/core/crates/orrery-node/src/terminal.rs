//! The node's terminals (harness decision 0145): any command in a
//! pseudo-terminal (ConPTY on Windows), outliving the client that opened it.
//!
//! A terminal keeps its last 256 KiB of output; `terminal.attach` sends that
//! as one `terminal.output` frame, then every new chunk as it comes, on the
//! connection that attached. A bell (`\x07`) in the output marks it
//! `needs-you` until the next input.
//!
//! Its state is read as its launcher says (decision 0151): under `osc` (the
//! default) OSC 9;4 progress says `working` or `done` and an OSC 9 or 777
//! notification says `needs-you`; under `hooks` the CLI's hooks say so with
//! `terminal.notify` (`orrery node notify`), which every route takes. A change
//! goes to every attached connection as a `terminal.state` frame. Its process
//! gets the terminal's id in `ORRERY_TERMINAL`.
//!
//! `terminal.rename` changes the name `terminal.list` shows; every connection
//! attached to it hears `terminal.renamed`.
//!
//! # Limits
//!
//! - Output older than the last 256 KiB is gone after a reattach.
//! - A node restart ends every terminal.
//! - A connection that falls far behind skips chunks: `seq` jumps, and the
//!   client attaches again to replay what is kept.
//! - `needs-you` is a guess from the bell; a CLI that never rings, sends no
//!   OSC and reports nothing shows `running`.
//! - A BEL that ends an OSC sequence (a title change) is not a bell.
//! - An OSC sequence over 1 KiB is read as far as 1 KiB.
//! - A rename of an exited terminal reaches `terminal.list` only: nothing
//!   streams from it any more. A rename is gone with the node, as the terminal is.

use std::collections::VecDeque;
use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use indexmap::IndexMap;
use orrery_proto::terminal::{
    NODE_PROCESSES, PLAIN_PREFIX, StateRoute, TERMINAL_KEPT_BYTES, TERMINAL_NAME_MAX,
    TerminalFrame, TerminalInfo, TerminalRequest, TerminalState,
};
use orrery_transport::node::{Push, Terminals};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde_json::{Value, json};
use tokio::sync::broadcast;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// The environment variable a terminal's process finds its id in.
pub const TERMINAL_ENV: &str = "ORRERY_TERMINAL";

/// What a terminal's reader publishes.
#[derive(Clone, Debug)]
enum Event {
    Output { seq: u64, data: Arc<[u8]> },
    State(TerminalState),
    Renamed(String),
    Exit { code: i64 },
}

/// What changes as a terminal runs.
#[derive(Default)]
struct Live {
    kept: VecDeque<u8>,
    seq: u64,
    needs_you: bool,
    /// `working` or `done`, as OSC or the CLI's hooks last said.
    reported: Option<TerminalState>,
    scan: Scan,
    exit: Option<i64>,
}

impl Live {
    fn state(&self) -> TerminalState {
        match (self.exit, self.needs_you, self.reported) {
            (Some(_), _, _) => TerminalState::Exited,
            (None, true, _) => TerminalState::NeedsYou,
            (None, false, Some(said)) => said,
            (None, false, None) => TerminalState::Running,
        }
    }

    /// Take `said` as what the terminal is doing.
    fn say(&mut self, said: TerminalState) {
        if said == TerminalState::NeedsYou {
            self.needs_you = true;
        } else {
            self.needs_you = false;
            self.reported = Some(said);
        }
    }
}

/// Where the escape scanner is between chunks.
#[derive(Default)]
enum Scan {
    #[default]
    Ground,
    Esc,
    Osc(Vec<u8>),
    OscEsc(Vec<u8>),
}

/// What the scanner finds in output.
#[derive(Debug, PartialEq, Eq)]
enum Signal {
    Bell,
    Osc(String),
}

/// The longest OSC body kept; the rest of a longer one is read and dropped.
const OSC_MAX: usize = 1024;

impl Scan {
    /// Bells (outside OSC) and OSC bodies in `data`, carried across chunks.
    fn feed(&mut self, data: &[u8], out: &mut Vec<Signal>) {
        for &b in data {
            *self = match (std::mem::take(self), b) {
                (Scan::Ground, 0x07) => {
                    out.push(Signal::Bell);
                    Scan::Ground
                }
                (Scan::Ground | Scan::Esc, 0x1b) => Scan::Esc,
                (Scan::Ground, _) => Scan::Ground,
                (Scan::Esc, b']') => Scan::Osc(Vec::new()),
                (Scan::Esc, _) => Scan::Ground,
                (Scan::Osc(body) | Scan::OscEsc(body), 0x07) => {
                    out.push(Signal::Osc(String::from_utf8_lossy(&body).into_owned()));
                    Scan::Ground
                }
                (Scan::Osc(body), 0x1b) => Scan::OscEsc(body),
                (Scan::Osc(_) | Scan::OscEsc(_), 0x18 | 0x1a) => Scan::Ground,
                (Scan::Osc(mut body), b) => {
                    if body.len() < OSC_MAX {
                        body.push(b);
                    }
                    Scan::Osc(body)
                }
                (Scan::OscEsc(body), b'\\') => {
                    out.push(Signal::Osc(String::from_utf8_lossy(&body).into_owned()));
                    Scan::Ground
                }
                // An ESC that is no string terminator starts something else.
                (Scan::OscEsc(_), b']') => Scan::Osc(Vec::new()),
                (Scan::OscEsc(_), _) => Scan::Ground,
            };
        }
    }
}

/// What an OSC body says a terminal is doing: 9;4 progress (`1`, `3`
/// working; `0` done; `2` error and `4` paused need the person), an OSC 9
/// notification (not one of ConEmu's numbered commands, such as 9;9 for the
/// folder) or an OSC 777 `notify`.
fn osc_state(body: &str) -> Option<TerminalState> {
    if body == "9;4" || body.starts_with("9;4;") {
        return match body.split(';').nth(2).unwrap_or("0") {
            "" | "0" => Some(TerminalState::Done),
            "1" | "3" => Some(TerminalState::Working),
            "2" | "4" => Some(TerminalState::NeedsYou),
            _ => None,
        };
    }
    if body.starts_with("777;notify;") {
        return Some(TerminalState::NeedsYou);
    }
    let text = body.strip_prefix("9;")?;
    let first = text.split(';').next().unwrap_or_default();
    let numbered = !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit());
    (!numbered && !text.is_empty()).then_some(TerminalState::NeedsYou)
}

struct Term {
    /// Its listing; only `name` changes (`terminal.rename`).
    info: Mutex<TerminalInfo>,
    route: StateRoute,
    live: Mutex<Live>,
    events: broadcast::Sender<Event>,
    /// `None` once its process ended: the pseudo-console is closed.
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Box<dyn std::io::Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// Its process, for `node.processes`; `None` when the platform did not say.
    pid: Option<u32>,
}

impl Term {
    fn state(&self) -> (TerminalState, Option<i64>) {
        let live = self.live.lock().expect("terminal");
        (live.state(), live.exit)
    }

    /// Change the state under the lock with `change`; a change is published.
    fn change(&self, change: impl FnOnce(&mut Live)) {
        let mut live = self.live.lock().expect("terminal");
        let before = live.state();
        change(&mut live);
        let after = live.state();
        if after != before {
            let _ = self.events.send(Event::State(after));
        }
    }

    /// A chunk of output: kept, numbered, and sent to whoever is attached.
    fn output(&self, data: &[u8]) {
        let mut live = self.live.lock().expect("terminal");
        live.seq += 1;
        live.kept.extend(data);
        let over = live.kept.len().saturating_sub(TERMINAL_KEPT_BYTES);
        live.kept.drain(..over);
        let before = live.state();
        let mut signals = Vec::new();
        live.scan.feed(data, &mut signals);
        for signal in signals {
            match signal {
                Signal::Bell => live.needs_you = true,
                Signal::Osc(body) if self.route == StateRoute::Osc => {
                    if let Some(said) = osc_state(&body) {
                        live.say(said);
                    }
                }
                Signal::Osc(_) => {}
            }
        }
        // Sent under the lock, so an attach sees each chunk once: kept or live.
        let _ = self.events.send(Event::Output {
            seq: live.seq,
            data: data.into(),
        });
        let after = live.state();
        if after != before {
            let _ = self.events.send(Event::State(after));
        }
    }

    fn exited(&self, code: i64) {
        let mut live = self.live.lock().expect("terminal");
        live.exit = Some(code);
        let _ = self.events.send(Event::Exit { code });
    }
}

/// Every terminal the node hosts.
#[derive(Default)]
pub struct TerminalTable {
    table: Mutex<IndexMap<String, Arc<Term>>>,
    next: AtomicU64,
    /// The machine's processes between two `node.processes`.
    sampler: Mutex<crate::processes::Sampler>,
}

impl std::fmt::Debug for TerminalTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalTable")
            .field("terminals", &self.table.lock().expect("terminals").len())
            .finish()
    }
}

impl TerminalTable {
    /// No terminals yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn get(&self, id: &str) -> Result<Arc<Term>, String> {
        self.table
            .lock()
            .expect("terminals")
            .get(id)
            .cloned()
            .ok_or_else(|| format!("this node has no terminal `{id}`; `terminal.list` names them"))
    }

    /// Every terminal, oldest first.
    #[must_use]
    pub fn list(&self) -> Vec<TerminalInfo> {
        self.table
            .lock()
            .expect("terminals")
            .values()
            .map(|t| {
                let (state, exit) = t.state();
                TerminalInfo {
                    state,
                    exit,
                    ..t.info.lock().expect("terminal").clone()
                }
            })
            .collect()
    }

    fn open(
        &self,
        command: &str,
        args: &[String],
        cwd: Option<&str>,
        size: PtySize,
        name: Option<&str>,
        route: StateRoute,
    ) -> Result<String, String> {
        let cwd = match cwd {
            Some(cwd) => PathBuf::from(cwd),
            None => std::env::current_dir().map_err(|e| {
                format!("terminal.open: no `cwd` and no folder of its own: {e}; pass `cwd`")
            })?,
        };
        if !cwd.is_dir() {
            return Err(format!(
                "`{}` is not a folder on this machine: pass an existing `cwd`",
                cwd.display()
            ));
        }
        let pair = portable_pty::native_pty_system()
            .openpty(size)
            .map_err(|e| format!("could not open a pseudo-terminal: {e}"))?;
        let id = format!("t-{:02}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let mut cmd = CommandBuilder::new(program(command));
        cmd.args(args);
        cmd.cwd(&cwd);
        // What its hooks name it by (`orrery node notify`, decision 0151).
        cmd.env(TERMINAL_ENV, &id);
        // `orrery` in that hook is this node's own program, whatever else of that name the machine has: on
        // Windows the terminal's PATH is read again from the registry, where an older `orrery` may come
        // first; it refuses `node notify`, and the CLI takes that for "block this prompt".
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(PathBuf::from))
        {
            let base = cmd
                .get_env("PATH")
                .map(std::ffi::OsStr::to_os_string)
                .or_else(|| std::env::var_os("PATH"))
                .unwrap_or_default();
            if let Some(path) = own_first(&dir, &base) {
                cmd.env("PATH", path);
            }
        }
        if std::env::var_os("TERM").is_none() {
            cmd.env("TERM", "xterm-256color");
        }
        let mut child = pair.slave.spawn_command(cmd).map_err(|e| {
            format!("could not start `{command}`: {e}; check it is installed and on the PATH of the node's machine")
        })?;
        // The child holds the terminal's other end now; ours would keep it open past its exit.
        drop(pair.slave);
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("could not read the terminal: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("could not write to the terminal: {e}"))?;
        let pid = child.process_id();
        let term = Arc::new(Term {
            pid,
            route,
            info: Mutex::new(TerminalInfo {
                terminal: id.clone(),
                name: name.map_or_else(|| command.to_owned(), str::to_owned),
                command: command.to_owned(),
                cwd: cwd.to_string_lossy().into_owned(),
                started: unix_ms(),
                state: TerminalState::Running,
                exit: None,
            }),
            live: Mutex::new(Live::default()),
            events: broadcast::channel(1024).0,
            master: Mutex::new(Some(pair.master)),
            writer: Mutex::new(writer),
            killer: Mutex::new(child.clone_killer()),
        });
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let reading = Arc::clone(&term);
        std::thread::Builder::new()
            .name(format!("orrery-terminal-{id}-read"))
            .spawn(move || {
                let mut reader = reader;
                let mut buf = vec![0u8; 16 * 1024];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    reading.output(&buf[..n]);
                }
                let _ = done_tx.send(());
            })
            .map_err(|e| format!("could not start the terminal's reader: {e}"))?;
        let waiting = Arc::clone(&term);
        std::thread::Builder::new()
            .name(format!("orrery-terminal-{id}-wait"))
            .spawn(move || {
                let code = child.wait().map_or(-1, |s| i64::from(s.exit_code()));
                // Closing the pseudo-console ends the reader once it has
                // drained (ConPTY holds the pipe open while it lives).
                waiting.master.lock().expect("terminal").take();
                // Output first, then the exit; a grandchild holding the
                // terminal open does not hold the exit back for long.
                let _ = done_rx.recv_timeout(Duration::from_secs(2));
                waiting.exited(code);
            })
            .map_err(|e| format!("could not start the terminal's waiter: {e}"))?;
        self.table
            .lock()
            .expect("terminals")
            .insert(id.clone(), term);
        Ok(id)
    }

    /// `node.processes` (decision 0160 §8): `app` is `raw`'s `app` pid (or
    /// null) with this node's own process; see [`crate::processes`].
    fn processes(&self, raw: &Value) -> Result<Value, String> {
        let app =
            match raw.get("app") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(
                    || format!("{NODE_PROCESSES}: `app` is a process id or null, not {v}"),
                )?),
            };
        let terminals: Vec<crate::processes::TermProc> = self
            .table
            .lock()
            .expect("terminals")
            .values()
            .filter(|t| t.live.lock().expect("terminal").exit.is_none())
            .filter_map(|t| {
                let info = t.info.lock().expect("terminal");
                Some(crate::processes::TermProc {
                    terminal: info.terminal.clone(),
                    name: info.name.clone(),
                    pid: t.pid?,
                })
            })
            .collect();
        let procs = self.sampler.lock().expect("sampler").read();
        Ok(crate::processes::answer(
            &procs,
            app,
            std::process::id(),
            &terminals,
        ))
    }

    fn attach(&self, id: &str, push: Push) -> Result<Value, String> {
        let term = self.get(id)?;
        let (replay, seq, exit, state, mut events) = {
            let live = term.live.lock().expect("terminal");
            let (a, b) = live.kept.as_slices();
            (
                [a, b].concat(),
                live.seq,
                live.exit,
                live.state(),
                term.events.subscribe(),
            )
        };
        let terminal = id.to_owned();
        let frame = move |f: TerminalFrame| serde_json::to_value(f).unwrap_or_default();
        tokio::runtime::Handle::current().spawn(async move {
            let send = |v: Value| push.send(v);
            if !replay.is_empty()
                && send(frame(TerminalFrame::Output {
                    terminal: terminal.clone(),
                    seq,
                    data: B64.encode(&replay),
                }))
                .await
                .is_err()
            {
                return;
            }
            if let Some(code) = exit {
                let _ = send(frame(TerminalFrame::Exit { terminal, code })).await;
                return;
            }
            if send(frame(TerminalFrame::State {
                terminal: terminal.clone(),
                state,
            }))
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
                let value = match event {
                    Ok(Event::Output { seq, data }) => frame(TerminalFrame::Output {
                        terminal: terminal.clone(),
                        seq,
                        data: B64.encode(&data),
                    }),
                    Ok(Event::State(state)) => frame(TerminalFrame::State {
                        terminal: terminal.clone(),
                        state,
                    }),
                    Ok(Event::Renamed(name)) => frame(TerminalFrame::Renamed {
                        terminal: terminal.clone(),
                        name,
                    }),
                    Ok(Event::Exit { code }) => {
                        let _ = send(frame(TerminalFrame::Exit { terminal, code })).await;
                        return;
                    }
                    // Fell behind: `seq` jumps, and the client may attach again.
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => return,
                };
                if send(value).await.is_err() {
                    return;
                }
            }
        });
        Ok(json!({ "terminal": id, "seq": seq, "state": state }))
    }
}

impl Terminals for TerminalTable {
    fn answer(&self, raw: &Value, push: Option<Push>) -> Result<Value, String> {
        let t = raw.get("t").and_then(Value::as_str).unwrap_or_default();
        if t == NODE_PROCESSES {
            return self.processes(raw);
        }
        let request: TerminalRequest = serde_json::from_value(raw.clone())
            .map_err(|e| format!("{t}: {e}; see decision 0145 for its fields"))?;
        match request {
            TerminalRequest::Open {
                command,
                args,
                cwd,
                cols,
                rows,
                name,
                state,
            } => {
                let id = self.open(
                    &command,
                    &args,
                    cwd.as_deref(),
                    size(cols, rows),
                    name.as_deref(),
                    state.unwrap_or_default(),
                )?;
                Ok(json!({ "terminal": id }))
            }
            TerminalRequest::Input { terminal, data } => {
                let bytes = B64
                    .decode(data.as_bytes())
                    .map_err(|e| format!("terminal.input: `data` is not base64: {e}"))?;
                let term = self.get(&terminal)?;
                term.change(|live| live.needs_you = false);
                let mut writer = term.writer.lock().expect("terminal");
                writer
                    .write_all(&bytes)
                    .and_then(|()| writer.flush())
                    .map_err(|e| format!("`{terminal}` takes no input: {e}; it may have exited"))?;
                Ok(json!({}))
            }
            TerminalRequest::Resize {
                terminal,
                cols,
                rows,
            } => {
                let term = self.get(&terminal)?;
                let master = term.master.lock().expect("terminal");
                let Some(master) = master.as_ref() else {
                    return Err(format!(
                        "`{terminal}` has exited: there is nothing to resize"
                    ));
                };
                master
                    .resize(size(cols, rows))
                    .map_err(|e| format!("could not resize `{terminal}`: {e}"))?;
                Ok(json!({}))
            }
            TerminalRequest::Close { terminal } => {
                let term = self.get(&terminal)?;
                if term.live.lock().expect("terminal").exit.is_none() {
                    // Already gone is as good as stopped.
                    let _ = term.killer.lock().expect("terminal").kill();
                }
                self.table
                    .lock()
                    .expect("terminals")
                    .shift_remove(&terminal);
                Ok(json!({ "closed": terminal }))
            }
            TerminalRequest::Notify { terminal, state } => {
                if !matches!(
                    state,
                    TerminalState::Working | TerminalState::NeedsYou | TerminalState::Done
                ) {
                    return Err("terminal.notify takes `working`, `needs-you` or `done`".to_owned());
                }
                let term = self.get(&terminal)?;
                term.change(|live| {
                    if live.exit.is_none() {
                        live.say(state);
                    }
                });
                Ok(json!({}))
            }
            TerminalRequest::List {} => Ok(json!({ "terminals": self.list() })),
            TerminalRequest::Rename { terminal, name } => {
                let term = self.get(&terminal)?;
                let mut info = term.info.lock().expect("terminal");
                let name = renamed(&info.name, &name)?;
                info.name.clone_from(&name);
                // Under the lock, so two renames reach every connection in the order they were taken.
                let _ = term.events.send(Event::Renamed(name.clone()));
                Ok(json!({ "terminal": terminal, "name": name }))
            }
            TerminalRequest::Attach { terminal } => {
                let push = push.ok_or_else(|| {
                    "terminal.attach streams its output: send it over the node's pipe or WebSocket, not `POST /control`".to_owned()
                })?;
                self.attach(&terminal, push)
            }
            _ => Err(format!(
                "`{t}` is not a terminal request this node knows; update Orrery"
            )),
        }
    }

    fn cwds(&self) -> Vec<PathBuf> {
        self.table
            .lock()
            .expect("terminals")
            .values()
            .map(|t| PathBuf::from(&t.info.lock().expect("terminal").cwd))
            .collect()
    }
}

/// `wanted` as a terminal's new name, trimmed, or what is wrong with it. A
/// plain terminal's name keeps [`PLAIN_PREFIX`] and an agent's never gains it.
fn renamed(old: &str, wanted: &str) -> Result<String, String> {
    let wanted = wanted.trim();
    let plain = old.starts_with(PLAIN_PREFIX);
    if plain != wanted.starts_with(PLAIN_PREFIX) {
        return Err(if plain {
            format!("a plain terminal's name starts `{PLAIN_PREFIX}`: send `{PLAIN_PREFIX}<name>`")
        } else {
            format!("an agent's name cannot start `{PLAIN_PREFIX}` (that marks a plain terminal): pick another name")
        });
    }
    let shown = wanted
        .strip_prefix(PLAIN_PREFIX)
        .map_or(wanted, str::trim);
    if shown.is_empty() {
        return Err("terminal.rename: the name is empty; type one".to_owned());
    }
    if shown.chars().count() > TERMINAL_NAME_MAX {
        return Err(format!(
            "terminal.rename: the name is longer than {TERMINAL_NAME_MAX} characters; shorten it"
        ));
    }
    if shown.chars().any(char::is_control) {
        return Err(
            "terminal.rename: the name holds a control character (a line break, a tab); type it on one line"
                .to_owned(),
        );
    }
    Ok(if plain {
        format!("{PLAIN_PREFIX}{shown}")
    } else {
        shown.to_owned()
    })
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// `base` (a `PATH`) with `dir` first, once; `None` when it cannot be joined (a folder holding the separator).
fn own_first(dir: &std::path::Path, base: &std::ffi::OsStr) -> Option<std::ffi::OsString> {
    // An empty entry (an empty PATH, a doubled separator) names the current folder: left out.
    let rest = std::env::split_paths(base).filter(|d| d != dir && !d.as_os_str().is_empty());
    std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(rest)).ok()
}

/// The program to start. On Windows a bare name is looked up with `PATHEXT`
/// first: npm puts an extensionless shell script beside `claude.cmd`, and
/// that script is no program Windows can start.
fn program(command: &str) -> std::ffi::OsString {
    #[cfg(windows)]
    {
        let bare = std::path::Path::new(command);
        if bare.extension().is_none() && bare.components().count() == 1 {
            let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
            for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
                for ext in exts.split(';').filter(|e| !e.is_empty()) {
                    let candidate = dir.join(format!("{command}{ext}"));
                    if candidate.is_file() {
                        return candidate.into_os_string();
                    }
                }
            }
        }
    }
    command.into()
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An agent's hooks run this node's `orrery`: its folder leads the terminal's PATH, listed once.
    #[test]
    fn the_nodes_own_folder_leads_a_terminals_path() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let (old, own, other) = if cfg!(windows) {
            (r"C:\old\bin", r"C:\orrery", r"C:\tools")
        } else {
            ("/old/bin", "/opt/orrery", "/usr/bin")
        };
        let base = std::ffi::OsString::from([old, own, other].join(sep));
        let got = own_first(std::path::Path::new(own), &base).expect("joins");
        assert_eq!(got, std::ffi::OsString::from([own, old, other].join(sep)));
        assert_eq!(
            own_first(std::path::Path::new(own), std::ffi::OsStr::new("")).expect("joins"),
            std::ffi::OsString::from(own)
        );
    }

    fn scan(chunks: &[&[u8]]) -> Vec<Signal> {
        let (mut scan, mut out) = (Scan::default(), Vec::new());
        for c in chunks {
            scan.feed(c, &mut out);
        }
        out
    }

    #[test]
    fn a_bell_that_ends_an_osc_is_not_a_bell() {
        assert_eq!(
            scan(&[b"\x1b]0;title\x07"]),
            vec![Signal::Osc("0;title".into())]
        );
        assert_eq!(scan(&[b"hi\x07"]), vec![Signal::Bell]);
        assert_eq!(
            scan(&[b"\x1b]9;4;", b"1;50\x1b", b"\\ \x07"]),
            vec![Signal::Osc("9;4;1;50".into()), Signal::Bell],
            "split across chunks, ended by ST"
        );
        assert_eq!(scan(&[b"\x1b[31mred\x1b[0m"]), vec![], "CSI is not OSC");
    }

    #[test]
    fn osc_says_what_the_terminal_is_doing() {
        use TerminalState::{Done, NeedsYou, Working};
        assert_eq!(osc_state("9;4;1;20"), Some(Working));
        assert_eq!(osc_state("9;4;3"), Some(Working));
        assert_eq!(osc_state("9;4;0;0"), Some(Done));
        assert_eq!(osc_state("9;4;2;100"), Some(NeedsYou));
        assert_eq!(osc_state("777;notify;Claude;Waiting"), Some(NeedsYou));
        assert_eq!(osc_state("9;Build finished"), Some(NeedsYou));
        assert_eq!(osc_state("9;9;C:\\p\\shop"), None, "ConEmu's folder report");
        assert_eq!(osc_state("0;title"), None);
    }

    #[test]
    fn needs_you_wins_until_input_then_what_was_said_shows() {
        let mut live = Live::default();
        assert_eq!(live.state(), TerminalState::Running);
        live.say(TerminalState::Working);
        assert_eq!(live.state(), TerminalState::Working);
        live.say(TerminalState::NeedsYou);
        assert_eq!(live.state(), TerminalState::NeedsYou);
        live.needs_you = false;
        assert_eq!(live.state(), TerminalState::Working);
        live.say(TerminalState::Done);
        assert_eq!(live.state(), TerminalState::Done);
        live.exit = Some(0);
        assert_eq!(live.state(), TerminalState::Exited);
    }
}
