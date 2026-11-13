//! The client role's process half (plan 36 task 2, decision 0038 §4).
//!
//! A client is spawned like any child extension — same runtime launchers,
//! same containment (Job Object / process group), so ending the kernel ends
//! the client. The difference is the terminal:
//!
//! - a client granted `tty` inherits stdin, stdout and stderr from this
//!   process, and its JSON-RPC channel is elsewhere (a socket named in
//!   `ORRERY_ENDPOINT`);
//! - every other client keeps stdio as its channel, as an extension does.
//!
//! # Limits
//!
//! On Unix a `tty` client stays in this process's group instead of leading its
//! own: only the terminal's foreground group may use the terminal, and the
//! kernel stops any other with SIGTTOU or SIGTTIN. So ending it reaches the
//! client alone, not a process it started; closing the terminal still reaches
//! them all (SIGHUP goes to the foreground group).
//!
//! What the client and the host say over the channel is
//! `orrery_ext_api::client`, served by `orrery-client-host`.

use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::manifest::RuntimeKind;
use orrery_ext_api::runtime::{LaunchCtx, RuntimeDef};
use orrery_jsonrpc::StderrRing;
use orrery_jsonrpc::framing::pump_stderr;
use orrery_platform::{Os, Processes, Terminal};
use tokio::process::{ChildStdin, ChildStdout, Command};

use crate::contain::{Console, Containment};
use crate::spawn::{Reaper, STDERR_RING_BYTES};

/// The command that starts one client of a package.
///
/// `entry` is the client's own (`[[provides.clients]] entry`), relative to
/// `root`, and replaces the runtime's default entry. A `[process]` table
/// gets the entry as its last argument.
///
/// # Errors
///
/// A sentence a person can act on: a `native` client is linked by the build,
/// not spawned, and a runtime that cannot say how to start.
pub fn client_command(
    def: &RuntimeDef,
    manifest: &ExtensionManifest,
    root: &Path,
    entry: &str,
) -> Result<Command, String> {
    if manifest.runtime == RuntimeKind::Native {
        return Err(format!(
            "`{}` is a `native` package: its clients are linked into the build, not spawned",
            manifest.name
        ));
    }
    if let Err(e) = def.launch.vendor(root) {
        tracing::warn!(target: "orrery.host.rpc", root = %root.display(), "{e}");
    }
    let mut command = match &manifest.process {
        Some(spec) => {
            let program = if spec.command.starts_with("./") || spec.command.starts_with(".\\") {
                root.join(&spec.command).to_string_lossy().into_owned()
            } else {
                spec.command.clone()
            };
            let mut c = orrery_ext_api::proc::tokio_command(program);
            c.args(&spec.args);
            c.arg(root.join(entry));
            for (k, v) in &spec.env {
                c.env(k, v);
            }
            c.current_dir(root);
            c
        }
        None => {
            let launch = def
                .launch
                .launch(LaunchCtx::new(&manifest.name, root, manifest).with_entry(entry))?;
            let mut c = orrery_ext_api::proc::tokio_command(&launch.program);
            c.args(&launch.args);
            for (k, v) in &launch.env {
                c.env(k, v);
            }
            c.current_dir(launch.cwd.as_deref().unwrap_or(root));
            c
        }
    };
    command.kill_on_drop(true);
    Ok(command)
}

/// A running client, contained. Dropping it kills it and what it spawned.
pub struct ClientProcess {
    child: Reaper,
    pid: Option<u32>,
    containment: Option<Arc<Containment>>,
    stdio: Option<(ChildStdout, ChildStdin)>,
    stderr: Option<Arc<StderrRing>>,
}

impl std::fmt::Debug for ClientProcess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientProcess")
            .field("pid", &self.pid())
            .finish_non_exhaustive()
    }
}

impl ClientProcess {
    /// Start `command`, contained before anything else happens.
    ///
    /// With `tty`, stdin, stdout and stderr are inherited and there is no
    /// stdio channel; without it they are piped, [`Self::take_stdio`] hands
    /// the channel over and stderr is kept for [`Self::stderr_tail`].
    ///
    /// # Errors
    ///
    /// The program will not start, or the OS will not contain it (in which
    /// case it is killed rather than kept).
    pub fn start(mut command: Command, tty: bool) -> std::io::Result<Self> {
        if tty {
            command
                .stdin(Stdio::inherit())
                .stdout(Stdio::inherit())
                .stderr(Stdio::inherit());
            // The terminal is this client's display: it must share our console.
            Os::share_console(command.as_std_mut());
        } else {
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
        }
        command.kill_on_drop(true);
        // Unix: a group of its own would leave the client stopped at its first
        // touch of the terminal (see Limits); `kill_on_drop` ends it instead.
        let contain = !(tty && <Os as Terminal>::CLIENT_SHARES_GROUP);
        if contain {
            // Hidden, not detached: a client's runtime may start console programs.
            let console = if tty {
                Console::Shared
            } else {
                Console::Hidden
            };
            Containment::configure(&mut command, console);
        }
        let mut child = command.spawn()?;
        let pid = child.id();
        let containment = if contain {
            match Containment::capture(&child) {
                Ok(c) => Some(Arc::new(c)),
                Err(e) => {
                    let _ = child.start_kill();
                    return Err(e);
                }
            }
        } else {
            None
        };
        let (stdio, stderr) = if tty {
            (None, None)
        } else {
            let stdin = child.stdin.take().expect("stdin was piped");
            let stdout = child.stdout.take().expect("stdout was piped");
            let err = child.stderr.take().expect("stderr was piped");
            let ring = Arc::new(StderrRing::new(STDERR_RING_BYTES));
            tokio::spawn(pump_stderr(err, ring.clone()));
            (Some((stdout, stdin)), Some(ring))
        };
        Ok(Self {
            child: Reaper::watch(child, containment.clone()),
            pid,
            containment,
            stdio,
            stderr,
        })
    }

    /// The child's stdout and stdin: the channel of a client with no `tty`.
    pub fn take_stdio(&mut self) -> Option<(ChildStdout, ChildStdin)> {
        self.stdio.take()
    }

    /// Whether it is still running.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.child.status().is_none()
    }

    /// Its process id, while it runs.
    #[must_use]
    pub fn pid(&self) -> Option<u32> {
        self.pid.filter(|_| self.is_alive())
    }

    /// The last of what it wrote to stderr (empty for a `tty` client, whose
    /// stderr is the terminal).
    #[must_use]
    pub fn stderr_tail(&self) -> String {
        self.stderr.as_ref().map(|r| r.tail()).unwrap_or_default()
    }

    /// Wait for it to exit.
    ///
    /// # Errors
    ///
    /// The OS would not say.
    pub async fn wait(&self) -> std::io::Result<ExitStatus> {
        self.child.exited().await.map_err(std::io::Error::other)
    }

    /// Kill it and its whole tree.
    pub fn kill(&mut self) {
        if let Some(c) = self.containment.take() {
            c.kill_tree();
        }
        self.child.kill();
    }
}
