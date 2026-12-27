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

use orrery_platform::{Env, Os, Processes};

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
