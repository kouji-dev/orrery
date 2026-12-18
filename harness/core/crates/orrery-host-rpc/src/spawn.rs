//! Starting a guest, and holding on to it.

use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::time::Duration;

use orrery_jsonrpc::framing::{StderrRing, pump_stderr, read_frame, write_frame};
use orrery_jsonrpc::{Framing, Handler, Peer};
use orrery_platform::{Channels, Os, Paths, PrivateChannel};
use tokio::process::{Child, Command};
use tokio::sync::{oneshot, watch};

use crate::contain::{Console, Containment};

/// How much of a chatty guest's stderr to keep.
///
/// The end, not the beginning: when a child dies, the reason is the last thing
/// it said.
pub const STDERR_RING_BYTES: usize = 16 * 1024;

/// The variable a pipe-channel guest finds its endpoint in: `pipe:<name>`
/// (Windows) or `pipe:<socket path>` (Unix).
pub const ENDPOINT_ENV: &str = "ORRERY_EXT_ENDPOINT";

/// The variable holding the one-time secret a pipe-channel guest proves itself
/// with in its first frame.
pub const TOKEN_ENV: &str = "ORRERY_EXT_TOKEN";

/// The guest's first request on a pipe channel: `{ "token": "…" }`.
///
/// shortcut: defined here, not with the protocol's other method names, until
/// those settle in `orrery-ext-api`'s wire module; move it there then.
pub const HELLO: &str = "ext/hello";

/// A running child extension.
pub struct Guest {
    /// The connection to it.
    pub peer: Peer,
    /// The last few KB it complained about.
    pub stderr: Arc<StderrRing>,
    child: Reaper,
    /// Dropping this kills the child and everything it spawned.
    containment: Option<Arc<Containment>>,
}

impl std::fmt::Debug for Guest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Guest")
            .field("pid", &self.pid())
            .field("connected", &self.peer.is_connected())
            .finish_non_exhaustive()
    }
}

impl Guest {
    /// Start a child and speak to it over its stdio.
    ///
    /// The child is contained **before** anything is sent to it: a guest that
    /// forks something on its first line and then fails must not leave that
    /// something behind.
    ///
    /// # Errors
    ///
    /// [`std::io::Error`] when the program cannot be started, or when the OS
    /// refuses to contain it — in which case the child is killed rather than
    /// kept, because an uncontainable child is worse than no child.
    ///
    /// `console`: [`Console::Detached`] only for a guest known to start its own
    /// children with no console (Orrery's own binaries); else a window may flash.
    pub fn start(
        command: Command,
        framing: Framing,
        handler: Arc<dyn Handler>,
        console: Console,
    ) -> std::io::Result<Self> {
        let mut command = from_run_copy(command);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        Containment::configure(&mut command, console);

        let mut child = command.spawn()?;
        let containment = match Containment::capture(&child) {
            Ok(containment) => Arc::new(containment),
            Err(e) => {
                let _ = child.start_kill();
                return Err(e);
            }
        };

        let stdin = child.stdin.take().expect("stdin was piped");
        let stdout = child.stdout.take().expect("stdout was piped");
        let stderr = child.stderr.take().expect("stderr was piped");

        let ring = Arc::new(StderrRing::new(STDERR_RING_BYTES));
        tokio::spawn(pump_stderr(stderr, ring.clone()));

        Ok(Self {
            peer: Peer::spawn(stdout, stdin, framing, handler),
            stderr: ring,
            child: Reaper::watch(child, Some(containment.clone())),
            containment: Some(containment),
        })
    }

    /// Start a child and speak to it over a per-spawn pipe (decision 0066 §4).
    ///
    /// The host listens on a local socket only this spawn knows — a named pipe
    /// on Windows (first instance, remote clients refused), a Unix socket in a
    /// private `0700` folder elsewhere — and names it in [`ENDPOINT_ENV`] with a
    /// one-time secret in [`TOKEN_ENV`]. The child has `timeout` to connect and
    /// send `ext/hello {token}` as its first frame; a wrong token is refused on
    /// the wire and fails the start naming it. Its stdout is its own, for logs,
    /// and lands in the same ring as its stderr. Its stdin is null.
    ///
    /// # Errors
    ///
    /// [`std::io::Error`] when the socket or the child cannot be made, or the
    /// child exits, stays silent past `timeout`, or presents the wrong token.
    /// The child is killed in every one of those cases.
    pub async fn start_pipe(
        command: Command,
        framing: Framing,
        handler: Arc<dyn Handler>,
        timeout: Duration,
        console: Console,
    ) -> std::io::Result<Self> {
        let mut command = from_run_copy(command);
        let channel = ExtChannel::open()?;
        let token = uuid::Uuid::new_v4().simple().to_string();
        command
            .env(ENDPOINT_ENV, &channel.endpoint)
            .env(TOKEN_ENV, &token)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        Containment::configure(&mut command, console);

        let mut child = command.spawn()?;
        let containment = match Containment::capture(&child) {
            Ok(containment) => Arc::new(containment),
            Err(e) => {
                let _ = child.start_kill();
                return Err(e);
            }
        };

        let ring = Arc::new(StderrRing::new(STDERR_RING_BYTES));
        let stdout = child.stdout.take().expect("stdout was piped");
        let stderr = child.stderr.take().expect("stderr was piped");
        tokio::spawn(pump_stderr(stdout, ring.clone()));
        tokio::spawn(pump_stderr(stderr, ring.clone()));
        let mut child = Reaper::watch(child, Some(containment.clone()));

        let shaken = tokio::time::timeout(timeout, async {
            // The one connection, unless the child dies first.
            let stream = tokio::select! {
                stream = channel.accept() => stream?,
                _ = child.exited() => {
                    return Err(Error::new(
                        ErrorKind::ConnectionAborted,
                        "the guest exited before it connected to its channel",
                    ));
                }
            };
            hello(stream, framing, &token).await
        })
        .await
        .unwrap_or_else(|_| {
            Err(Error::new(
                ErrorKind::TimedOut,
                format!(
                    "the guest did not connect to {ENDPOINT_ENV} and send `{HELLO}` within {}s",
                    timeout.as_secs()
                ),
            ))
        });

        match shaken {
            Ok((reader, writer)) => Ok(Self {
                peer: Peer::spawn(reader, writer, framing, handler),
                stderr: ring,
                child,
                containment: Some(containment),
            }),
            Err(e) => {
                containment.kill_tree();
                child.kill();
                Err(Error::new(
                    e.kind(),
                    format!("{e}; output: {}", ring.tail()),
                ))
            }
        }
    }

    /// Whether the child is still running.
    ///
    /// `false` the moment it exits, whether or not anybody was waiting on it —
    /// which is what lets a crashed extension be reported as crashed rather
    /// than as a call that never answered.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.child.status().is_none()
    }

    /// How it exited, once it has; `None` while it runs.
    #[must_use]
    pub fn exit_status(&self) -> Option<std::process::ExitStatus> {
        self.child.status().and_then(Result::ok)
    }

    /// Its process id, while it has one.
    #[must_use]
    pub fn pid(&self) -> Option<u32> {
        self.containment.as_ref().map(|c| c.pid())
    }

    /// What it last complained about. The first thing to reach for when a
    /// guest dies without saying why over the protocol.
    #[must_use]
    pub fn stderr_tail(&self) -> String {
        self.stderr.tail()
    }

    /// Kill the child and its whole tree.
    pub fn kill(&mut self) {
        if let Some(containment) = self.containment.take() {
            containment.kill_tree();
        }
        self.child.kill();
    }
}

/// A child waited on by a task of its own, so its exit is pushed, never polled.
/// Dropping this kills the child, as `kill_on_drop` did.
pub(crate) struct Reaper {
    exit: watch::Receiver<Option<Result<ExitStatus, String>>>,
    kill: Option<oneshot::Sender<()>>,
}

impl Reaper {
    /// Own `child`, its pipes already taken; `containment` hears when it is reaped.
    pub(crate) fn watch(mut child: Child, containment: Option<Arc<Containment>>) -> Self {
        let (tx, exit) = watch::channel(None);
        let (kill, killed) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let status = tokio::select! {
                status = child.wait() => status,
                // Asked to, or the owner is gone (the sender dropped).
                _ = killed => {
                    let _ = child.start_kill();
                    child.wait().await
                }
            };
            if let Some(containment) = &containment {
                containment.reaped();
            }
            tx.send_replace(Some(status.map_err(|e| e.to_string())));
        });
        Self {
            exit,
            kill: Some(kill),
        }
    }

    /// How it exited, once it has.
    pub(crate) fn status(&self) -> Option<Result<ExitStatus, String>> {
        self.exit.borrow().clone()
    }

    /// Resolves when it has exited.
    pub(crate) async fn exited(&self) -> Result<ExitStatus, String> {
        let mut exit = self.exit.clone();
        match exit.wait_for(Option::is_some).await {
            Ok(seen) => seen
                .clone()
                .unwrap_or_else(|| Err("no exit status".to_owned())),
            Err(_) => Err("the child's waiter ended".to_owned()),
        }
    }

    /// Kill the child; its task reaps it.
    pub(crate) fn kill(&mut self) {
        if let Some(kill) = self.kill.take() {
            let _ = kill.send(());
        }
    }
}

type PipeStream = interprocess::local_socket::tokio::Stream;
type PipeReader = tokio::io::BufReader<tokio::io::ReadHalf<PipeStream>>;
type PipeWriter = tokio::io::WriteHalf<PipeStream>;

/// Read the guest's first frame, which must be `ext/hello` with `token`, and
/// answer it: `{}` to let it in, an error naming the problem to refuse it.
async fn hello(
    stream: PipeStream,
    framing: Framing,
    token: &str,
) -> std::io::Result<(PipeReader, PipeWriter)> {
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = tokio::io::BufReader::new(reader);
    let first: serde_json::Value = match read_frame(&mut reader, framing).await? {
        Some(body) => serde_json::from_slice(&body).unwrap_or_default(),
        None => serde_json::Value::Null,
    };
    let id = first.get("id").cloned().unwrap_or_default();
    let refused = if first.get("method").and_then(serde_json::Value::as_str) != Some(HELLO) {
        Some(format!(
            "the guest's first frame on its channel was not `{HELLO}`"
        ))
    } else if first
        .pointer("/params/token")
        .and_then(serde_json::Value::as_str)
        != Some(token)
    {
        Some(format!(
            "refused the guest: its `{HELLO}` carried the wrong {TOKEN_ENV}"
        ))
    } else {
        None
    };
    let answer = match &refused {
        None => serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        Some(why) => serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32001, "message": why },
        }),
    };
    let sent = write_frame(&mut writer, framing, answer.to_string().as_bytes()).await;
    match refused {
        Some(why) => Err(Error::new(ErrorKind::PermissionDenied, why)),
        None => sent.map(|()| (reader, writer)),
    }
}

/// The folder a copy of a linked guest's executable goes in: `<home>/run`.
///
/// shortcut: `ORRERY_HOME`, else the home folder + `.orrery`, the same folder as
/// `orrery_config::layer::user_dir`; host-rpc does not depend on orrery-config.
fn run_home() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("ORRERY_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    Os::home().map(|home| home.join(".orrery"))
}

/// The copy of `exe` a guest runs from: `<home>/run/<id>-<hash>.<ext>`, where the
/// hash is the first 16 hex digits of the exe's blake3, so a rebuilt exe gets a
/// new name and an unchanged one reuses its copy. Old copies are not pruned.
///
/// # Errors
///
/// When the exe cannot be read or the copy cannot be written.
pub fn run_copy(exe: &Path, id: &str, home: &Path) -> std::io::Result<PathBuf> {
    let hash = blake3::hash(&std::fs::read(exe)?).to_hex();
    let name = match exe.extension() {
        Some(ext) => format!("{id}-{}.{}", &hash[..16], ext.to_string_lossy()),
        None => format!("{id}-{}", &hash[..16]),
    };
    let dest = home.join("run").join(name);
    if !dest.is_file() {
        std::fs::create_dir_all(home.join("run"))?;
        // Copied under a partial name and renamed, so a crash mid-copy never
        // leaves a truncated exe under the name a later start would reuse.
        let partial = dest.with_extension("partial");
        std::fs::copy(exe, &partial)?;
        std::fs::rename(&partial, &dest)?;
    }
    Ok(dest)
}

/// Runs a dev-linked guest from a copy of its executable (plan 39 T4.3).
///
/// A `--link` install runs the executable the build relinks, and Windows locks a
/// running exe, so the next `cargo build` would fail. When the command's program
/// sits in a symlinked folder (`orrery install --link`), it is copied with
/// [`run_copy`] and the command is rebuilt around the copy: same args, cwd and
/// environment. Every start copies again, so a rebuilt exe runs on the next
/// restart. Anything else, or a copy that fails, runs as it was given.
fn from_run_copy(command: Command) -> Command {
    let original = command.as_std();
    let program = PathBuf::from(original.get_program());
    let Some(folder) = program.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return command;
    };
    let linked = std::fs::symlink_metadata(folder).is_ok_and(|m| m.file_type().is_symlink());
    let Some(id) = folder.file_name().and_then(|n| n.to_str()) else {
        return command;
    };
    let Some(home) = run_home().filter(|_| linked) else {
        return command;
    };
    let copy = match run_copy(&program, id, &home) {
        Ok(copy) => copy,
        Err(e) => {
            tracing::warn!(target: "orrery.host.rpc", ext = id, error = %e, "could not copy the linked executable; running it in place");
            return command;
        }
    };
    let mut fresh = orrery_ext_api::proc::tokio_command(&copy);
    fresh.args(original.get_args());
    // argv() clears the environment before setting its own, so the copy does too.
    fresh.env_clear();
    for (key, value) in original.get_envs() {
        if let Some(value) = value {
            fresh.env(key, value);
        }
    }
    if let Some(dir) = original.get_current_dir() {
        fresh.current_dir(dir);
    }
    fresh
}

/// One spawn's channel: a named pipe on Windows, a Unix socket in a private
/// folder elsewhere, good for one connection. The same recipe as a `tty`
/// client's channel in `orrery-cli`.
struct ExtChannel {
    listener: interprocess::local_socket::tokio::Listener,
    /// `pipe:<name>` (Windows) or `pipe:<socket path>` (Unix).
    endpoint: String,
    /// Holds the private folder the Unix socket lives in, removed with the channel.
    _private: PrivateChannel,
}

impl ExtChannel {
    fn open() -> std::io::Result<Self> {
        let random = uuid::Uuid::new_v4().simple().to_string();
        // The pid keeps two hosts apart; the random part keeps two spawns apart.
        let unique = format!("orrery-ext-{}-{}", std::process::id(), &random[..16]);
        let private = Os::private(&unique, "e.sock")?;
        // interprocess's defaults are what a private channel wants: on Windows
        // the first instance only (`FILE_FLAG_FIRST_PIPE_INSTANCE`, so a squatter
        // on the name fails this) and remote clients refused
        // (`PIPE_REJECT_REMOTE_CLIENTS`).
        let listener = orrery_platform::owner_only_listener(
            interprocess::local_socket::ListenerOptions::new().name(Os::name(&private.name)?),
        )?
        .create_tokio()?;
        Ok(Self {
            listener,
            endpoint: format!("pipe:{}", private.name),
            _private: private,
        })
    }

    /// The one connection. The channel is dropped after it: nothing listens
    /// any more and the Unix folder is gone.
    async fn accept(self) -> std::io::Result<PipeStream> {
        use interprocess::local_socket::traits::tokio::Listener as _;
        self.listener.accept().await
    }
}

#[cfg(test)]
mod run_copy_tests {
    use super::run_copy;

    #[test]
    fn a_changed_exe_gets_a_new_copy_and_an_unchanged_one_reuses_its_copy() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("ext.exe");
        let home = dir.path().join("home");
        std::fs::write(&exe, b"first build").unwrap();

        let first = run_copy(&exe, "ext", &home).unwrap();
        assert_eq!(std::fs::read(&first).unwrap(), b"first build");
        assert_eq!(run_copy(&exe, "ext", &home).unwrap(), first);

        std::fs::write(&exe, b"second build").unwrap();
        let second = run_copy(&exe, "ext", &home).unwrap();
        assert_ne!(second, first);
        assert_eq!(std::fs::read(&second).unwrap(), b"second build");
        assert_eq!(std::fs::read(&first).unwrap(), b"first build");
    }
}
