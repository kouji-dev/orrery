//! The one way the harness spawns a child process.
//!
//! On Windows a process with no console (the `orrery node` daemon the desktop app
//! starts with no window, or `node up` detached) gets a fresh console window for
//! every console-subsystem child it spawns, so `git`, a shell or an LSP flashes a
//! window each time. [`command`] / [`tokio_command`] prevent that; every other
//! platform gets a plain `Command`. Children talk over pipes, so their output is
//! unaffected.
//!
//! On Windows `cmd.exe` also looks for a program in the current folder before
//! `PATH`: a `git.bat` in a repository would start in Git's place. What starts
//! here never does ([`no_current_dir_lookup`]).
//!
//! A program that must not outlive its answer starts with [`spawn_held`]: on
//! Windows an npm shim is a `cmd.exe` whose child does the work, so ending the
//! child alone ends nothing.

use orrery_platform::{Env, Lead, Limits, Os, Processes, Tree};

/// A `std::process::Command` that never opens a console window on Windows.
pub fn command<S: AsRef<std::ffi::OsStr>>(program: S) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    Os::no_console(&mut cmd);
    no_current_dir_lookup(&mut cmd);
    cmd
}

/// A `tokio::process::Command` that never opens a console window on Windows.
pub fn tokio_command<S: AsRef<std::ffi::OsStr>>(program: S) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(program);
    Os::no_console(cmd.as_std_mut());
    no_current_dir_lookup(cmd.as_std_mut());
    cmd
}

/// Keep `cmd`, and every shell below it, from starting a program of its
/// current folder by a bare name. [`command`] and [`tokio_command`] do it: call
/// it again after clearing or replacing the environment.
pub fn no_current_dir_lookup(cmd: &mut std::process::Command) {
    if let Some((name, value)) = <Os as Env>::NO_CURRENT_DIR_LOOKUP {
        cmd.env(name, value);
    }
}

/// A child and the hold on everything it starts.
#[derive(Debug)]
pub struct Held {
    child: tokio::process::Child,
    tree: Tree,
}

/// Start `cmd` with its whole tree held: dropping the [`Held`] ends the child and everything it started, by the handle
/// taken here and never by a name or an id. For a caller with no broker; a tool's program goes through the broker.
///
/// # Errors
///
/// The program does not start, or the system gives no hold on it (it is ended then).
pub fn spawn_held(mut cmd: tokio::process::Command) -> std::io::Result<Held> {
    let limits = Limits::default();
    Os::isolate(cmd.as_std_mut(), Lead::Session, limits);
    let hold = Os::hold(limits)?;
    let mut child = cmd.spawn()?;
    match hold.attach(child.id()) {
        Ok(tree) => Ok(Held { child, tree }),
        Err(e) => {
            // On Windows it waits, suspended, for a hold that never comes.
            let _ = child.start_kill();
            Err(e)
        }
    }
}

impl Held {
    /// The child's pipes, to take: `stdin`, `stdout`, `stderr`.
    pub fn pipes(
        &mut self,
    ) -> (
        Option<tokio::process::ChildStdin>,
        Option<tokio::process::ChildStdout>,
        Option<tokio::process::ChildStderr>,
    ) {
        (
            self.child.stdin.take(),
            self.child.stdout.take(),
            self.child.stderr.take(),
        )
    }

    /// Wait for the child; what it left running ends with it.
    ///
    /// # Errors
    ///
    /// The wait itself fails.
    pub async fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        let status = self.child.wait().await?;
        // A program it left running could hold its pipes open.
        self.tree.kill();
        // Its id may be another program's from here on.
        self.tree.reaped();
        Ok(status)
    }

    /// End the child and everything it started, now.
    pub fn end(&self) {
        self.tree.kill();
    }
}

/// Inherited on every platform.
const ANY_ENV: &[&str] = &["RUST_BACKTRACE"];

/// Added for a `tty` client only: what a terminal says about itself.
const TTY_ENV: &[&str] = &[
    "TERM",
    "COLORTERM",
    "TERM_PROGRAM",
    "WT_SESSION",
    "NO_COLOR",
    "FORCE_COLOR",
    "COLUMNS",
    "LINES",
    // The person's override of the terminal's graphics probe (docs-site/use/tui.md); read by the client.
    "ORRERY_GRAPHICS",
];

/// Give a guest process an environment of its own: nothing is inherited from
/// the host except the allowlist above (decision 0066 §5).
///
/// A secret in the host's environment must not reach an extension, which is
/// code the user may not have written. A secret reaches it only through its
/// context, under a grant. Anything the manifest's `[process] env` adds is set
/// after this, on top.
pub fn guest_env(cmd: &mut tokio::process::Command, tty: bool) {
    cmd.env_clear();
    let tty_vars: &[&str] = if tty { TTY_ENV } else { &[] };
    for name in <Os as Env>::GUEST_VARS
        .iter()
        .chain(ANY_ENV.iter())
        .chain(tty_vars.iter())
    {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    no_current_dir_lookup(cmd.as_std_mut());
}

#[cfg(test)]
mod guest_env_tests {
    use super::*;

    /// The command a shell runs to list its environment.
    fn dump_env() -> tokio::process::Command {
        #[cfg(windows)]
        {
            let mut cmd = tokio_command("cmd");
            cmd.args(["/c", "set"]);
            cmd
        }
        #[cfg(not(windows))]
        {
            tokio_command("env")
        }
    }

    /// What the child saw, with the given `tty` flag.
    async fn child_env(tty: bool) -> String {
        let mut cmd = dump_env();
        guest_env(&mut cmd, tty);
        let out = cmd.output().await.expect("the shell starts");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Whether a dump of an environment has `name` (case-blind on Windows).
    fn has(dump: &str, name: &str) -> bool {
        dump.lines().any(|line| {
            line.split_once('=')
                .is_some_and(|(k, _)| k.eq_ignore_ascii_case(name))
        })
    }

    /// A variable the test process has that the allowlist does not name, as a
    /// stand-in for a host secret. The crate forbids `unsafe`, so the test
    /// cannot add one; the process's own environment is always large enough.
    fn host_variable_outside_the_allowlist() -> String {
        let named = |k: &str| {
            <Os as Env>::GUEST_VARS
                .iter()
                .chain(ANY_ENV)
                .chain(TTY_ENV)
                .any(|a| a.eq_ignore_ascii_case(k))
        };
        std::env::vars_os()
            .filter_map(|(k, _)| k.into_string().ok())
            .find(|k| !k.starts_with('=') && !named(k))
            .expect("the test process has a variable the allowlist does not name")
    }

    /// A host variable outside the allowlist is absent from the guest, and PATH
    /// is kept.
    #[tokio::test]
    async fn a_host_variable_outside_the_allowlist_is_absent() {
        let secret = host_variable_outside_the_allowlist();
        let seen = child_env(false).await;
        assert!(
            !has(&seen, &secret),
            "{secret} reached the guest:
{seen}"
        );
        assert!(
            has(&seen, "PATH"),
            "PATH was not passed:
{seen}"
        );
    }

    /// The documented `ORRERY_GRAPHICS` override reaches a tty client, which draws the mark.
    #[test]
    fn graphics_override_reaches_a_tty_client() {
        assert!(TTY_ENV.contains(&"ORRERY_GRAPHICS"));
    }

    /// `tty` adds each terminal variable the host has, and only then.
    #[tokio::test]
    async fn tty_adds_the_terminal_variables_the_host_has() {
        let plain = child_env(false).await;
        let tty = child_env(true).await;
        for name in TTY_ENV {
            assert!(
                !has(&plain, name),
                "{name} reached a non-tty guest:
{plain}"
            );
            if std::env::var_os(name).is_some() {
                assert!(
                    has(&tty, name),
                    "{name} is missing from a tty guest:
{tty}"
                );
            }
        }
    }
}

#[cfg(test)]
mod held_tests {
    use super::*;
    use std::process::Stdio;
    use std::time::Duration;

    /// A folder of its own, taken away at the end (this crate has no `tempfile`).
    struct Dir(std::path::PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("orrery-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A shell whose own child runs for `secs` seconds on the shell's standard output, as the program behind an npm shim
    /// would; then the child writes `late`.
    fn held(dir: &std::path::Path, secs: u32) -> Held {
        let mut cmd = if cfg!(windows) {
            let line = format!(
                "@cmd /d /c \"ping -n {} 127.0.0.1 & echo x>late\"\r\n",
                secs + 1
            );
            std::fs::write(dir.join("late.cmd"), line).unwrap();
            tokio_command(dir.join("late.cmd"))
        } else {
            let mut sh = tokio_command("sh");
            let line = format!("sh -c 'echo up; sleep {secs}; echo x > late'; true");
            sh.args(["-c", line.as_str()]);
            sh
        };
        cmd.current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        spawn_held(cmd).unwrap()
    }

    #[tokio::test]
    async fn a_held_program_runs_to_its_end() {
        let dir = Dir::new("held");
        let mut held = held(&dir.0, 1);
        // Dropped, the child could not write.
        let (_, out, _) = held.pipes();
        assert!(held.wait().await.unwrap().success());
        assert!(dir.0.join("late").exists());
        drop(out);
    }

    #[tokio::test]
    async fn ending_a_held_program_ends_what_it_started() {
        use tokio::io::AsyncReadExt as _;
        for dropped in [false, true] {
            let dir = Dir::new(if dropped { "dropped" } else { "ended" });
            let mut held = held(&dir.0, 600);
            let mut out = held.pipes().1.unwrap();
            // Its child is up once it writes.
            assert!(out.read(&mut [0; 64]).await.unwrap() > 0);
            let ended = if dropped {
                drop(held);
                None
            } else {
                held.end();
                Some(held.wait().await.unwrap())
            };
            assert!(ended.is_none_or(|s| !s.success()));
            // The end comes when nobody holds the pipe any more: long before the child would have let it go.
            let mut nowhere = tokio::io::sink();
            let rest = tokio::io::copy(&mut out, &mut nowhere);
            let gone = tokio::time::timeout(Duration::from_secs(120), rest).await;
            assert!(gone.is_ok(), "its child went on, dropped: {dropped}");
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// What starts through here, an extension with its own environment included, takes no program from its folder.
    #[test]
    fn no_child_looks_for_programs_in_its_folder() {
        let set = |cmd: &std::process::Command| {
            cmd.get_envs().any(|(k, v)| {
                k == "NoDefaultCurrentDirectoryInExePath" && v == Some(std::ffi::OsStr::new("1"))
            })
        };
        assert!(set(&command("cmd")));
        let mut guest = tokio_command("cmd");
        assert!(set(guest.as_std()));
        guest_env(&mut guest, false);
        assert!(set(guest.as_std()), "after its environment was cleared");
    }

    /// A console child spawned through the helper really has no console window:
    /// `cmd /c exit 0` runs and its piped output still comes back.
    #[test]
    fn std_command_runs_and_pipes_output() {
        let out = command("cmd").args(["/c", "echo hi"]).output().unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("hi"));
    }

    #[tokio::test]
    async fn tokio_command_runs_and_pipes_output() {
        let out = tokio_command("cmd")
            .args(["/c", "echo hi"])
            .output()
            .await
            .unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("hi"));
    }
}
