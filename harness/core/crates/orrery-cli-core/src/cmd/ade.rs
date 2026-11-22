//! `orrery --ade [--window]` (decision 0146 §6): open the ADE, the
//! `orrery-app` program installed beside `orrery`. Bare `orrery` is unchanged.
//!
//! The app is handed, in its environment:
//! - `ORRERY_HOME`: the home in use (the dev home under `pnpm orrery:dev`);
//! - `ORRERY_NODE`: this machine's node, `http://<addr>`, started first when
//!   none runs ([`node_or_start`]; the node hosts the terminals, decision 0145);
//! - `ORRERY_HARNESS_BIN`: this `orrery`, which New agent → Orrery runs;
//! - `ORRERY_WORKSPACE`: the project root.
//!
//! and `--window` when it was asked for.
//!
//! # Limits
//!
//! - The app is looked for beside this program only, never on `PATH`: a stray
//!   `orrery-app` from another install would talk to the wrong home.
//! - The terminal is the app's until it exits; its exit code is this one's.

use std::path::{Path, PathBuf};

use crate::args::Cli;
use crate::cmd::cluster;
use crate::exit::{Exit, fail, fail_with};
use crate::style::Report;

/// The app's program name, without the platform's suffix.
pub const APP: &str = "orrery-app";

/// Where the app is: beside `exe`.
#[must_use]
pub fn app_beside(exe: &Path) -> PathBuf {
    exe.with_file_name(format!("{APP}{}", std::env::consts::EXE_SUFFIX))
}

/// Run the app and exit with its code.
pub fn dispatch(cli: &Cli) -> ! {
    if cli.command.is_some() {
        fail(
            Exit::Usage,
            "`--ade` opens the ADE, so it takes no command: `orrery --ade`, or `orrery --ade --window`",
        );
    }
    let exe = std::env::current_exe().unwrap_or_else(|e| {
        fail(
            Exit::Usage,
            format!("Orrery could not find its own program: {e}"),
        )
    });
    let app = app_beside(&exe);
    if !app.is_file() {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "the ADE is not installed: no {} beside orrery",
                app.display()
            ))
            .step(
                "install Orrery again, which brings it",
                "https://getorrery.dev",
            )
            .step("or, in a checkout, build it", "cargo build -p orrery-app"),
        );
    }
    let node = node_or_start(&exe, "the ADE").http;
    let mut child = std::process::Command::new(&app);
    if cli.window {
        child.arg("--window");
    }
    if let Some(home) = orrery_config::layer::user_dir() {
        child.env("ORRERY_HOME", home);
    }
    if let Some(ws) = &cli.workspace {
        child.env("ORRERY_WORKSPACE", ws);
    }
    child
        .env("ORRERY_NODE", node)
        .env("ORRERY_HARNESS_BIN", &exe);
    match child.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => fail_with(
            Exit::Usage,
            &Report::failure(format!("{} did not start: {e}", app.display()))
                .step("install Orrery again", "https://getorrery.dev"),
        ),
    }
}

/// This machine's running node, starting one (`orrery node up`, with `exe`)
/// when none runs. `who` names what needs it in the failure: `"the ADE"`.
/// Writes nothing to stdout: `orrery node --stdio` carries its protocol there.
pub fn node_or_start(exe: &Path, who: &str) -> cluster::NodeFile {
    let dir = cluster::node_dir();
    if let Some(node) = cluster::running(&dir) {
        return node;
    }
    let up = std::process::Command::new(exe)
        .args(["node", "up"])
        .stdin(std::process::Stdio::null())
        .output();
    match (up, cluster::running(&dir)) {
        (Ok(_), Some(node)) => node,
        (up, _) => {
            let why = match up {
                Ok(out) => String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                Err(e) => e.to_string(),
            };
            fail_with(
                Exit::Usage,
                &Report::failure(format!(
                    "{who} needs this machine's node, and it did not start"
                ))
                .note(why)
                .step("start it and see why", "orrery node up")
                .step("then open the ADE", "orrery --ade"),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_is_looked_for_beside_orrery() {
        let exe =
            Path::new("/opt/orrery/bin").join(format!("orrery{}", std::env::consts::EXE_SUFFIX));
        let app = app_beside(&exe);
        assert_eq!(app.parent(), exe.parent());
        assert_eq!(
            app.file_name().unwrap().to_string_lossy(),
            format!("orrery-app{}", std::env::consts::EXE_SUFFIX)
        );
    }
}
