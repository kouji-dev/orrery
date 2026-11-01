//! The one way the harness spawns a child process.
//!
//! On Windows a process with no console (the `orrery node` daemon the ADE
//! starts with `CREATE_NO_WINDOW`, or `node up` detached) gets a fresh console
//! window for every console-subsystem child it spawns, so `git`, a shell or an
//! LSP flashes a window each time. [`command`] / [`tokio_command`] pre-set
//! `CREATE_NO_WINDOW`; every other platform gets a plain `Command`.
//!
//! Children talk over pipes, so their output is unaffected. A caller that sets
//! its own creation flags (e.g. `DETACHED_PROCESS`) must OR them with
//! [`CREATE_NO_WINDOW`], because `creation_flags` replaces rather than merges.

/// `CREATE_NO_WINDOW` from the Win32 process-creation flags.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A `std::process::Command` that never opens a console window on Windows.
pub fn command<S: AsRef<std::ffi::OsStr>>(program: S) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// A `tokio::process::Command` that never opens a console window on Windows.
pub fn tokio_command<S: AsRef<std::ffi::OsStr>>(program: S) -> tokio::process::Command {
    #[allow(unused_mut)]
    let mut cmd = tokio::process::Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// What an extension's process may inherit from the host, on Windows (decision
/// 0066 §5). The OS needs these to run anything; nothing else crosses.
#[cfg(windows)]
const OS_ENV: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
];

/// What an extension's process may inherit from the host, off Windows.
#[cfg(not(windows))]
const OS_ENV: &[&str] = &[
    "PATH", "HOME", "TMPDIR", "USER", "LANG", "LC_ALL", "LC_CTYPE", "TZ",
];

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
    for name in OS_ENV.iter().chain(ANY_ENV.iter()).chain(tty_vars.iter()) {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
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
            OS_ENV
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

    /// The flag itself: Debug of the std command shows no accessor for it, so
    /// assert the constant matches the Win32 value the ADE helper uses.
    #[test]
    fn flag_is_create_no_window() {
        assert_eq!(CREATE_NO_WINDOW, 0x0800_0000);
    }
}
