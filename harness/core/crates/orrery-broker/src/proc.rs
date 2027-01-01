//! Creating a process, where the grant is actually enforced.
//!
//! A `spawn` rule decides whether to ask. **This** is where what can run is
//! decided: the command is started by the broker, inside a containment, under a
//! wall-clock watchdog, with its output bounded while it is produced.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use orrery_platform::{Os, Shell};

use crate::contain::{Containment, Guard, MemoryEnforcement, contain};
use crate::error::BrokerError;
use crate::limit::LimitedReader;

/// What to run.
#[derive(Clone, Debug, Default)]
pub struct SpawnSpec {
    /// The program.
    pub program: String,
    /// Its arguments, already split: the broker never hands a string to a shell.
    pub args: Vec<String>,
    /// Where to run it.
    pub cwd: Option<PathBuf>,
    /// The environment, which is the whole environment and not an overlay.
    pub env: BTreeMap<String, String>,
    /// The arguments are a shell's flag and one command line the shell parses
    /// itself: `cmd /C <line>` on Windows, `/bin/sh -c <line>` elsewhere
    /// ([`SpawnSpec::shell`]).
    ///
    /// On Windows the line reaches `cmd` **as written**: not escaped for the C
    /// runtime (which turns `"` into `\"`, and cmd does not undo it), and
    /// wrapped in one pair of quotes with `/S`, so cmd strips exactly that
    /// pair and keeps every quote the line has. Elsewhere nothing changes: the
    /// line is one argument to `sh -c`.
    pub shell_line: bool,
    /// Past the output ceiling, read on and keep the first and the last part, with a line between
    /// them saying how much is left out. Without it the pipe is closed at the ceiling.
    pub both_ends: bool,
}

impl SpawnSpec {
    /// A program with no arguments.
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            ..Self::default()
        }
    }

    /// One command line, for the platform's shell: `cmd /C <line>` on
    /// Windows, `/bin/sh -c <line>` elsewhere. The line reaches the shell as
    /// written (see [`SpawnSpec::shell_line`]).
    #[must_use]
    pub fn shell(line: impl Into<String>) -> Self {
        let (program, flag) = shell_program();
        Self {
            shell_line: true,
            ..Self::new(program).args([flag.to_owned(), line.into()])
        }
    }

    /// Add an argument.
    #[must_use]
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Add several.
    #[must_use]
    pub fn args<I: IntoIterator<Item = S>, S: Into<String>>(mut self, args: I) -> Self {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Run somewhere in particular.
    #[must_use]
    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cwd = Some(dir.into());
        self
    }

    /// The command text a rule matches, and the audit and the ledger show.
    /// For a shell line it is the line itself, so `spawn(rm *)` is matched
    /// against `rm x` and not `cmd /C rm x`.
    #[must_use]
    pub fn command_text(&self) -> String {
        if self.shell_line {
            if let Some(line) = self.args.last() {
                return line.clone();
            }
        }
        std::iter::once(self.program.clone())
            .chain(self.args.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Variables for the processes that inherit the environment, on top of it. `Debug` shows the names alone: one of the
/// values is a session's proof.
#[derive(Clone, Default)]
pub struct ChildEnv(BTreeMap<String, String>);

impl std::fmt::Debug for ChildEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

impl From<BTreeMap<String, String>> for ChildEnv {
    fn from(vars: BTreeMap<String, String>) -> Self {
        Self(vars)
    }
}

/// Variables a child never inherits: the ones config names as `"$VAR"`.
static HIDDEN: std::sync::RwLock<std::collections::BTreeSet<String>> =
    std::sync::RwLock::new(std::collections::BTreeSet::new());

/// Keep these variables out of every process the broker starts with the
/// inherited environment. For the session's lifetime: names are only added.
pub fn hide_from_children(names: impl IntoIterator<Item = String>) {
    HIDDEN
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .extend(names);
}

/// The platform's shell, and the flag that makes it take one command line.
#[must_use]
pub fn shell_program() -> (&'static str, &'static str) {
    <Os as Shell>::LINE
}

/// Hand the arguments to the command: escaped for the C runtime, or — for a
/// shell line on Windows — as written (see [`SpawnSpec::shell_line`]).
fn add_args(command: &mut tokio::process::Command, spec: &SpawnSpec) {
    if spec.shell_line {
        Os::line_args(command.as_std_mut(), &spec.args);
        return;
    }
    command.args(&spec.args);
}

/// How the grace window between "stop" and "die" is spent.
pub const GRACE: Duration = Duration::from_millis(500);

/// A running process, and the grip on its tree.
#[derive(Debug)]
pub struct Child {
    inner: tokio::process::Child,
    guard: Guard,
    stdout: Option<tokio::process::ChildStdout>,
    stderr: Option<tokio::process::ChildStderr>,
    output_ceiling: u64,
    both_ends: bool,
    wall_clock: Duration,
}

/// What a finished child left behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// Its exit code, when it had one.
    pub code: Option<i32>,
    /// Stdout, up to the budget's ceiling.
    pub stdout: Vec<u8>,
    /// Stderr, up to the budget's ceiling.
    pub stderr: Vec<u8>,
    /// Whether the ceiling cut the output short. The child was given a closed
    /// pipe rather than a growing buffer, so it sees a broken pipe and stops.
    pub truncated: bool,
    /// Whether the watchdog had to end it.
    pub timed_out: bool,
    /// Whether the memory ceiling was real on this platform.
    pub memory: MemoryEnforcement,
}

impl Child {
    /// Start a process inside a containment.
    ///
    /// # Errors
    ///
    /// When the program cannot be started, or the platform will not contain it.
    pub fn spawn(
        spec: &SpawnSpec,
        wall_clock: Duration,
        output_ceiling: u64,
        memory_bytes: Option<u64>,
    ) -> Result<Self, BrokerError> {
        Self::spawn_with(
            spec,
            &ChildEnv::default(),
            wall_clock,
            output_ceiling,
            memory_bytes,
        )
    }

    /// [`Self::spawn`], with `added` for a process that inherits the environment.
    pub(crate) fn spawn_with(
        spec: &SpawnSpec,
        added: &ChildEnv,
        wall_clock: Duration,
        output_ceiling: u64,
        memory_bytes: Option<u64>,
    ) -> Result<Self, BrokerError> {
        let mut command = orrery_ext_api::proc::tokio_command(&spec.program);
        add_args(&mut command, spec);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(cwd) = &spec.cwd {
            command.current_dir(cwd);
        }
        if spec.env.is_empty() {
            // Inherited, less the variables config reads keys from: `env` in
            // a `bash` call must not print them.
            for name in HIDDEN
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .iter()
            {
                command.env_remove(name);
            }
            command.envs(&added.0);
        } else {
            command.env_clear().envs(&spec.env);
        }
        // Last: neither a hidden name nor a given environment takes it away.
        orrery_ext_api::proc::no_current_dir_lookup(command.as_std_mut());

        let prepared = contain(
            &mut command,
            Containment {
                memory_bytes,
                allow_breakaway: false,
            },
        )?;
        let mut inner = command
            .spawn()
            .map_err(|e| BrokerError::io(&spec.program, e))?;
        let guard = prepared.attach(&inner)?;

        Ok(Self {
            stdout: inner.stdout.take(),
            stderr: inner.stderr.take(),
            inner,
            guard,
            output_ceiling,
            both_ends: spec.both_ends,
            wall_clock,
        })
    }

    /// Whether the memory ceiling is enforced or merely sampled here.
    #[must_use]
    pub fn memory_enforcement(&self) -> MemoryEnforcement {
        self.guard.memory_enforcement()
    }

    /// The child's own process id, before anything it spawns.
    #[must_use]
    pub fn process_id(&self) -> Option<u32> {
        self.inner.id()
    }

    /// Kill the process and everything it started, now.
    pub fn kill_tree(&mut self) {
        self.guard.kill_tree();
    }

    /// Its output pipes, for a caller that reads them itself — a background
    /// task writing them to a log (decision 0027) — instead of [`Self::wait`].
    /// Taken once; `None` after.
    pub fn take_output(
        &mut self,
    ) -> (
        Option<tokio::process::ChildStdout>,
        Option<tokio::process::ChildStderr>,
    ) {
        (self.stdout.take(), self.stderr.take())
    }

    /// Wait for it to exit, with **no** wall clock: a background task runs
    /// until it ends or is killed ([`Self::kill_tree`]). Its exit code, when
    /// it had one. Dropping the child still ends its tree.
    ///
    /// # Errors
    ///
    /// When the wait itself fails.
    pub async fn wait_exit(&mut self) -> Result<Option<i32>, BrokerError> {
        let status = self
            .inner
            .wait()
            .await
            .map_err(|e| BrokerError::io("<child>", e))?;
        self.guard.reaped();
        Ok(status.code())
    }

    /// Wait for it, bounded on both axes.
    ///
    /// Output is read **while** the child runs and stops at the ceiling; the
    /// pipe is then dropped, so a child writing faster than we read gets a
    /// broken pipe rather than growing our heap. A child that ignores the ask to
    /// stop is killed once the grace window is up.
    ///
    /// **Dropping this future is cancelling it**: the child, and everything it
    /// started, is killed with it (the containment's guard ends the tree when it
    /// goes). A caller that stops a call just stops waiting.
    ///
    /// # Errors
    ///
    /// When the pipes cannot be read.
    pub async fn wait(mut self) -> Result<Output, BrokerError> {
        if self.both_ends {
            return self.wait_both_ends().await;
        }
        let ceiling = self.output_ceiling;
        let out_pipe = self.stdout.take();
        let err_pipe = self.stderr.take();

        // Both pipes at once. Reading stdout to its end first stalls a child
        // that fills the stderr pipe meanwhile: it blocks on a write nobody
        // reads, stdout never closes, and the call waits out its whole window.
        //
        // Into buffers that outlive the pump: when the wall clock ends it, what
        // the child printed before is still here to report.
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        // One wall clock for the output and the exit together, not one each.
        let deadline = tokio::time::Instant::now() + self.wall_clock;
        let pumped = {
            let pump = async {
                let (out, err) = tokio::join!(
                    drain(out_pipe, ceiling, &mut stdout),
                    drain(err_pipe, ceiling, &mut stderr)
                );
                Ok::<_, BrokerError>(out? || err?)
            };
            tokio::time::timeout_at(deadline, pump).await
        };

        let truncated = match pumped {
            Ok(result) => result?,
            Err(_) => {
                self.guard.kill_tree();
                let _ = self.inner.start_kill();
                let cap = usize::try_from(ceiling).unwrap_or(usize::MAX);
                return Ok(Output {
                    code: None,
                    truncated: stdout.len() >= cap || stderr.len() >= cap,
                    stdout,
                    stderr,
                    timed_out: true,
                    memory: self.guard.memory_enforcement(),
                });
            }
        };

        let (code, timed_out) = self.exit_by(deadline).await?;
        Ok(Output {
            code,
            stdout,
            stderr,
            truncated,
            timed_out,
            memory: self.guard.memory_enforcement(),
        })
    }

    /// [`Self::wait`] for [`SpawnSpec::both_ends`]: past the ceiling it reads on and keeps the
    /// last part, so the exit code is the command's own and not that of a closed pipe.
    async fn wait_both_ends(mut self) -> Result<Output, BrokerError> {
        let (out_pipe, err_pipe) = self.take_output();
        let mut stdout = Ends::new(self.output_ceiling);
        let mut stderr = Ends::new(self.output_ceiling);
        let deadline = tokio::time::Instant::now() + self.wall_clock;
        let over = tokio::sync::Notify::new();
        let pumped = {
            let pump = async {
                let (out, err) = tokio::join!(
                    stdout.read_from(out_pipe, &over),
                    stderr.read_from(err_pipe, &over)
                );
                out.and(err)
            };
            // What it left running can hold a pipe open: past the ceiling, its exit ends the read.
            let left = async {
                // In this order: once waited for, its id may be another process's, so the guard
                // must hear of it at once.
                over.notified().await;
                if self.inner.wait().await.is_ok() {
                    self.guard.reaped();
                }
                tokio::time::sleep(GRACE).await;
                Ok(())
            };
            tokio::time::timeout_at(deadline, async {
                tokio::select! { read = pump => read, done = left => done }
            })
            .await
        };
        let (code, timed_out) = if let Ok(read) = pumped {
            read?;
            self.exit_by(deadline).await?
        } else {
            self.guard.kill_tree();
            let _ = self.inner.start_kill();
            (None, true)
        };
        Ok(Output {
            code,
            truncated: stdout.cut() || stderr.cut(),
            stdout: stdout.joined(),
            stderr: stderr.joined(),
            timed_out,
            memory: self.guard.memory_enforcement(),
        })
    }

    /// Its exit code, and whether `deadline` had to end it.
    async fn exit_by(
        &mut self,
        deadline: tokio::time::Instant,
    ) -> Result<(Option<i32>, bool), BrokerError> {
        // Ask it to stop, then insist. A child that ignores the ask is killed
        // once the grace window is up, with its whole tree.
        let waited = tokio::time::timeout_at(deadline, self.inner.wait()).await;
        Ok(match waited {
            Ok(Ok(status)) => {
                self.guard.reaped();
                (status.code(), false)
            }
            Ok(Err(e)) => return Err(BrokerError::io("<child>", e)),
            Err(_) => {
                let _ = self.inner.start_kill();
                let hard = tokio::time::timeout(GRACE, self.inner.wait()).await;
                if hard.is_err() {
                    self.guard.kill_tree();
                }
                (None, true)
            }
        })
    }
}

/// How far a pipe is read when both ends are kept: a build log ends long before, a command that
/// never stops printing does not.
const READ_ON: u64 = 64 << 20;

/// The first and the last part of a pipe, never more than `ceiling` bytes together. Under a ceiling
/// of a few hundred bytes the lines that say what is missing come on top.
struct Ends {
    ceiling: usize,
    first: Vec<u8>,
    last: std::collections::VecDeque<u8>,
    seen: u64,
    stopped: bool,
}

impl Ends {
    fn new(ceiling: u64) -> Self {
        Self {
            ceiling: usize::try_from(ceiling).unwrap_or(usize::MAX),
            first: Vec::new(),
            last: std::collections::VecDeque::new(),
            seen: 0,
            stopped: false,
        }
    }

    fn cut(&self) -> bool {
        self.seen > self.ceiling as u64
    }

    fn push(&mut self, bytes: &[u8]) {
        self.seen += bytes.len() as u64;
        let half = self.ceiling.div_ceil(2);
        let (first, last) = bytes.split_at(bytes.len().min(half - self.first.len()));
        self.first.extend_from_slice(first);
        self.last.extend(last);
        let over = self.last.len().saturating_sub(self.ceiling - half);
        self.last.drain(..over);
    }

    /// Read `pipe` to its end, or to [`READ_ON`]. `over` hears when the ceiling is passed.
    async fn read_from<R>(
        &mut self,
        pipe: Option<R>,
        over: &tokio::sync::Notify,
    ) -> Result<(), BrokerError>
    where
        R: tokio::io::AsyncRead + Unpin + Send,
    {
        use tokio::io::AsyncReadExt as _;
        let Some(mut pipe) = pipe else {
            return Ok(());
        };
        let mut chunk = vec![0u8; crate::limit::CHUNK];
        loop {
            let n = pipe
                .read(&mut chunk)
                .await
                .map_err(|e| BrokerError::io("<reader>", e))?;
            if n == 0 {
                return Ok(());
            }
            self.push(&chunk[..n]);
            if self.cut() {
                over.notify_one();
                if self.seen > READ_ON.max(self.ceiling as u64) {
                    self.stopped = true;
                    return Ok(());
                }
            }
        }
    }

    /// Both parts, cut at a line where one is near, with a line between them saying how much is
    /// left out.
    fn joined(mut self) -> Vec<u8> {
        if !self.cut() {
            self.first.extend(self.last);
            return self.first;
        }
        let stopped = if self.stopped {
            format!(
                "\n[reading stopped after {} MiB: the command's exit code may come from that]\n",
                self.seen >> 20
            )
        } else {
            String::new()
        };
        // Room for the two lines, so that the ceiling holds.
        let lines = 48 + stopped.len();
        self.last.drain(..lines.min(self.last.len()));
        if let Some(end) = self.first.iter().rposition(|b| *b == b'\n')
            && end >= self.first.len() / 2
        {
            self.first.truncate(end + 1);
        }
        if let Some(end) = self.last.iter().position(|b| *b == b'\n')
            && end <= self.last.len() / 2
        {
            self.last.drain(..=end);
        }
        let left = self.seen - (self.first.len() + self.last.len()) as u64;
        let gap = if self.first.ends_with(b"\n") {
            ""
        } else {
            "\n"
        };
        self.first
            .extend_from_slice(format!("{gap}[{left} bytes left out here]\n").as_bytes());
        self.first.extend(self.last);
        self.first.extend_from_slice(stopped.as_bytes());
        self.first
    }
}

/// Read one pipe up to the ceiling into `into`, then let go of it. Whether
/// the ceiling cut it short.
///
/// Dropping the reader closes our end of the pipe. That is the backpressure:
/// the child's next write fails instead of our buffer growing.
async fn drain<R>(pipe: Option<R>, ceiling: u64, into: &mut Vec<u8>) -> Result<bool, BrokerError>
where
    R: tokio::io::AsyncRead + Unpin + Send,
{
    let Some(pipe) = pipe else {
        return Ok(false);
    };
    let mut reader = LimitedReader::new(pipe, ceiling);
    reader.take_into(into).await
}
