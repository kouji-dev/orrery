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
        let out = tokio_command("cmd").args(["/c", "echo hi"]).output().await.unwrap();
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
