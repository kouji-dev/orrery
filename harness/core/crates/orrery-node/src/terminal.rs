//! The node's terminals (harness decision 0145): any command in a
//! pseudo-terminal (ConPTY on Windows), outliving the client that opened it.
//!
//! A terminal keeps its last 256 KiB of output; `terminal.attach` sends that
//! as one `terminal.output` frame, then every new chunk as it comes, on the
//! connection that attached. A bell (`\x07`) in the output marks it
//! `needs-you` until the next input.
//!
//! # Limits
//!
//! - Output older than the last 256 KiB is gone after a reattach.
//! - A node restart ends every terminal.
//! - A connection that falls far behind skips chunks: `seq` jumps, and the
//!   client attaches again to replay what is kept.
//! - `needs-you` is a guess from the bell; a CLI that never rings shows
//!   `running`.

use std::collections::VecDeque;
use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use indexmap::IndexMap;
use orrery_proto::terminal::{
    TERMINAL_KEPT_BYTES, TerminalFrame, TerminalInfo, TerminalRequest, TerminalState,
};
use orrery_transport::node::{Push, Terminals};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde_json::{Value, json};
use tokio::sync::broadcast;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// What a terminal's reader publishes.
#[derive(Clone, Debug)]
enum Event {
    Output { seq: u64, data: Arc<[u8]> },
    Exit { code: i64 },
}

/// What changes as a terminal runs.
#[derive(Default)]
struct Live {
    kept: VecDeque<u8>,
    seq: u64,
    needs_you: bool,
    exit: Option<i64>,
}

struct Term {
    info: TerminalInfo,
    live: Mutex<Live>,
    events: broadcast::Sender<Event>,
    /// `None` once its process ended: the pseudo-console is closed.
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Box<dyn std::io::Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
}

impl Term {
    fn state(&self) -> (TerminalState, Option<i64>) {
        let live = self.live.lock().expect("terminal");
        let state = match (live.exit, live.needs_you) {
            (Some(_), _) => TerminalState::Exited,
            (None, true) => TerminalState::NeedsYou,
            (None, false) => TerminalState::Running,
        };
        (state, live.exit)
    }

    /// A chunk of output: kept, numbered, and sent to whoever is attached.
    fn output(&self, data: &[u8]) {
        let mut live = self.live.lock().expect("terminal");
        live.seq += 1;
        live.kept.extend(data);
        let over = live.kept.len().saturating_sub(TERMINAL_KEPT_BYTES);
        live.kept.drain(..over);
        if data.contains(&0x07) {
            live.needs_you = true;
        }
        // Sent under the lock, so an attach sees each chunk once: kept or live.
        let _ = self.events.send(Event::Output {
            seq: live.seq,
            data: data.into(),
        });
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
                    ..t.info.clone()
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
        let mut cmd = CommandBuilder::new(program(command));
        cmd.args(args);
        cmd.cwd(&cwd);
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
        let id = format!("t-{:02}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let term = Arc::new(Term {
            info: TerminalInfo {
                terminal: id.clone(),
                name: name.map_or_else(|| command.to_owned(), str::to_owned),
                command: command.to_owned(),
                cwd: cwd.to_string_lossy().into_owned(),
                started: unix_ms(),
                state: TerminalState::Running,
                exit: None,
            },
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

    fn attach(&self, id: &str, push: Push) -> Result<Value, String> {
        let term = self.get(id)?;
        let (replay, seq, exit, mut events) = {
            let live = term.live.lock().expect("terminal");
            let (a, b) = live.kept.as_slices();
            (
                [a, b].concat(),
                live.seq,
                live.exit,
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
        Ok(json!({ "terminal": id, "seq": seq }))
    }
}

impl Terminals for TerminalTable {
    fn answer(&self, raw: &Value, push: Option<Push>) -> Result<Value, String> {
        let t = raw.get("t").and_then(Value::as_str).unwrap_or_default();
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
            } => {
                let id = self.open(
                    &command,
                    &args,
                    cwd.as_deref(),
                    size(cols, rows),
                    name.as_deref(),
                )?;
                Ok(json!({ "terminal": id }))
            }
            TerminalRequest::Input { terminal, data } => {
                let bytes = B64
                    .decode(data.as_bytes())
                    .map_err(|e| format!("terminal.input: `data` is not base64: {e}"))?;
                let term = self.get(&terminal)?;
                term.live.lock().expect("terminal").needs_you = false;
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
            TerminalRequest::List {} => Ok(json!({ "terminals": self.list() })),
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
            .map(|t| PathBuf::from(&t.info.cwd))
            .collect()
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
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
