//! A program in a pseudo-terminal (ConPTY on Windows): spawn, read, write,
//! resize, stop, and its exit.
//!
//! Knows nothing of screens, clients or the wire: its output and its exit go
//! to the two functions it is started with.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orrery_platform::{Env as _, Os, Processes as _, Shell as _};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize};

use super::size::TerminalSize;

/// The environment variable a terminal's process finds its id in.
pub const TERMINAL_ENV: &str = "ORRERY_TERMINAL";

/// The variable that says which run of which terminal a program comes from: a value never used twice.
/// It names what detached from the terminal's program, once that is gone from the chain of
/// parents; a program can change it, so nothing is ended for it.
pub const TERMINAL_RUN_ENV: &str = "ORRERY_TERMINAL_RUN";

use orrery_proto::terminal::TerminalAccount;
pub use orrery_proto::terminal::{ACCOUNT_VARS_ENV, NODE_ID_ENV, PROOF_ENV, SESSION_ENV};

/// What to start.
pub struct Spec<'a> {
    /// The program: a name on `PATH` or a path.
    pub command: &'a str,
    /// Its arguments.
    pub args: &'a [String],
    /// Its launcher's variables; the ones below win over them.
    pub env: &'a std::collections::BTreeMap<String, String>,
    /// The account its agent runs on, over `env`; `None`: the usual one.
    pub account: Option<&'a TerminalAccount>,
    /// Its size.
    pub size: TerminalSize,
    /// The terminal's id, put in [`TERMINAL_ENV`].
    pub id: &'a str,
    /// This run of it, put in [`TERMINAL_RUN_ENV`].
    pub run: &'a str,
    /// Its session, put in [`SESSION_ENV`].
    pub session: &'a str,
    /// The node starting it, put in [`NODE_ID_ENV`]; `None`: the variable is removed.
    pub node: Option<&'a str>,
    /// The proof of its own `id`, put in [`PROOF_ENV`], whatever `session` says: who opens a terminal names the session,
    /// and must not read another one's proof in it. `None`: the variable is removed.
    pub proof: Option<&'a str>,
}

/// A running (or ended) program in a pseudo-terminal.
pub struct Pty {
    /// `None` once its process ended: the pseudo-console is closed.
    master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>,
    writer: Mutex<Box<dyn std::io::Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// Its process, when the platform said.
    pid: Option<u32>,
    /// When that process started ([`orrery_platform::Born`]), read while its id could be nobody else's.
    started: Option<u64>,
    /// What its account took away, by name.
    without: Vec<String>,
}

/// The folder `cwd` names, or the node's own; refused when it is not a folder.
///
/// # Errors
///
/// Why not, saying what to pass.
pub fn folder(cwd: Option<&str>) -> Result<PathBuf, String> {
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
    Ok(cwd)
}

/// `name` may be set to `value` by who opens a terminal: never what the node says itself (`ORRERY_*`, `PATH`; Windows
/// reads names without case, and a NUL in a value starts another variable there).
fn takes(name: &str, value: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    !name.is_empty()
        && !name.contains(['=', '\0'])
        && !value.contains('\0')
        && upper != "PATH"
        && !upper.starts_with("ORRERY_")
}

/// Puts `account` over what `cmd` has, read again from the registry on Windows. Answers the names that said something and
/// are gone.
fn move_to(cmd: &mut CommandBuilder, account: &TerminalAccount) -> Vec<String> {
    let mut without = Vec::new();
    for name in &account.unset {
        if cmd.get_env(name).is_some_and(|v| !v.is_empty()) {
            without.push(name.clone());
        }
        cmd.env_remove(name);
    }
    for (name, value) in &account.env {
        cmd.env(name, value);
    }
    without
}

impl Pty {
    /// Start `spec` in `cwd`; each chunk it prints goes to `output`, in order,
    /// on its own thread, then its exit code to `exit` once the output is drained.
    ///
    /// # Errors
    ///
    /// Why it could not start, saying what to check.
    pub fn start(
        spec: &Spec<'_>,
        cwd: &Path,
        mut output: impl FnMut(&[u8]) + Send + 'static,
        exit: impl FnOnce(i64) + Send + 'static,
    ) -> Result<Self, String> {
        let pair = portable_pty::native_pty_system()
            .openpty(pty_size(spec.size))
            .map_err(|e| format!("could not open a pseudo-terminal: {e}"))?;
        let mut cmd = CommandBuilder::new(spec.command);
        cmd.args(spec.args);
        cmd.cwd(cwd);
        for (name, value) in spec.env.iter().filter(|(n, v)| takes(n, v)) {
            cmd.env(name, value);
        }
        let without = spec.account.map_or_else(Vec::new, |a| move_to(&mut cmd, a));
        match spec.account {
            Some(a) => cmd.env(
                ACCOUNT_VARS_ENV,
                a.env.keys().cloned().collect::<Vec<_>>().join(","),
            ),
            None => cmd.env_remove(ACCOUNT_VARS_ENV),
        }
        // What its hooks name it by (`orrery node notify`, decision 0151).
        cmd.env(TERMINAL_ENV, spec.id);
        cmd.env(TERMINAL_RUN_ENV, spec.run);
        // Which session and node its programs act for (`orrery command`, decision 0187).
        cmd.env(SESSION_ENV, spec.session);
        match spec.node {
            Some(node) => cmd.env(NODE_ID_ENV, node),
            // Never a value the node itself inherited from the shell that started it.
            None => cmd.env_remove(NODE_ID_ENV),
        }
        match spec.proof {
            Some(proof) => cmd.env(PROOF_ENV, proof),
            None => cmd.env_remove(PROOF_ENV),
        }
        // `orrery` in that hook is this node's own program, whatever else of that name the machine has: on
        // Windows the terminal's PATH is read again from the registry, where an older `orrery` may come
        // first; it refuses `node notify`, and the CLI takes that for "block this prompt".
        if let Some(path) = path_to_orrery(cmd.get_env("PATH")) {
            cmd.env("PATH", path);
        }
        if std::env::var_os("TERM").is_none() {
            cmd.env("TERM", "xterm-256color");
        }
        let command = spec.command;
        let path = cmd.get_env("PATH").unwrap_or_default().to_os_string();
        let program = Os::program_in(command, &path).ok_or_else(|| {
            format!("could not start `{command}`: it is not on the PATH of the node's machine; check it is installed")
        })?;
        // An agent's npm launcher starts `node` by name: never one of the folder it opens in. A person's own `cmd` keeps
        // looking there.
        if let Some((name, value)) = Os::NO_CURRENT_DIR_LOOKUP.filter(|_| Os::needs_shell(&program))
        {
            cmd.env(name, value);
        }
        cmd.get_argv_mut()[0] = program.into_os_string();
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
        let pty = Self {
            pid,
            started: pid
                .and_then(|pid| Os::born(pid).ok().flatten())
                .map(|b| b.started),
            master: Arc::new(Mutex::new(Some(pair.master))),
            writer: Mutex::new(writer),
            killer: Mutex::new(child.clone_killer()),
            without,
        };
        let id = spec.id;
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        std::thread::Builder::new()
            .name(format!("orrery-terminal-{id}-read"))
            .spawn(move || {
                let mut reader = reader;
                let mut buf = vec![0u8; 16 * 1024];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    output(&buf[..n]);
                }
                let _ = done_tx.send(());
            })
            .map_err(|e| format!("could not start the terminal's reader: {e}"))?;
        let master = Arc::clone(&pty.master);
        std::thread::Builder::new()
            .name(format!("orrery-terminal-{id}-wait"))
            .spawn(move || {
                let code = child.wait().map_or(-1, |s| i64::from(s.exit_code()));
                // Closing the pseudo-console ends the reader once it has
                // drained (ConPTY holds the pipe open while it lives).
                master.lock().expect("terminal").take();
                // Output first, then the exit; a grandchild holding the
                // terminal open does not hold the exit back for long.
                let _ = done_rx.recv_timeout(Duration::from_secs(2));
                exit(code);
            })
            .map_err(|e| format!("could not start the terminal's waiter: {e}"))?;
        Ok(pty)
    }

    /// Its process id, when the platform said.
    #[must_use]
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    /// Its process id and when it started: what names it, and nothing that takes its id later.
    #[must_use]
    pub fn program(&self) -> Option<(u32, u64)> {
        self.pid.zip(self.started)
    }

    /// The variables its account took away: names, never a value.
    #[must_use]
    pub fn without(&self) -> &[String] {
        &self.without
    }

    /// Keys to the program.
    ///
    /// # Errors
    ///
    /// The write failed: it may have exited.
    pub fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
        let mut writer = self.writer.lock().expect("terminal");
        writer.write_all(bytes).and_then(|()| writer.flush())
    }

    /// A new size for the pseudo-terminal.
    ///
    /// # Errors
    ///
    /// It has exited, or the platform refused.
    pub fn resize(&self, size: TerminalSize) -> Result<(), String> {
        let master = self.master.lock().expect("terminal");
        let Some(master) = master.as_ref() else {
            return Err("has exited: there is nothing to resize".to_owned());
        };
        master
            .resize(pty_size(size))
            .map_err(|e| format!("could not be resized: {e}"))
    }

    /// Stop its process; already gone is as good as stopped.
    pub fn kill(&self) {
        let _ = self.killer.lock().expect("terminal").kill();
    }
}

fn pty_size(size: TerminalSize) -> PtySize {
    PtySize {
        rows: size.rows.max(1),
        cols: size.cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// `base` (a `PATH`; this process's when absent) with this program's folder first: `orrery` there is this node's own.
/// `None` when it cannot be made.
pub(crate) fn path_to_orrery(base: Option<&std::ffi::OsStr>) -> Option<std::ffi::OsString> {
    let exe = std::env::current_exe().ok()?;
    let base = base
        .map(std::ffi::OsStr::to_os_string)
        .or_else(|| std::env::var_os("PATH"))
        .unwrap_or_default();
    own_first(exe.parent()?, &base)
}

/// `base` (a `PATH`) with `dir` first, once; `None` when it cannot be joined (a folder holding the separator).
fn own_first(dir: &Path, base: &std::ffi::OsStr) -> Option<std::ffi::OsString> {
    // An empty entry (an empty PATH, a doubled separator) names the current folder: left out.
    let rest = std::env::split_paths(base).filter(|d| d != dir && !d.as_os_str().is_empty());
    std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(rest)).ok()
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
        let got = own_first(Path::new(own), &base).expect("joins");
        assert_eq!(got, std::ffi::OsString::from([own, old, other].join(sep)));
        assert_eq!(
            own_first(Path::new(own), std::ffi::OsStr::new("")).expect("joins"),
            std::ffi::OsString::from(own)
        );
    }

    #[test]
    fn a_missing_folder_says_what_to_pass() {
        let why = folder(Some("/no/such/folder/x")).unwrap_err();
        assert!(why.contains("not a folder"), "{why}");
    }
}
