//! `orrery-desktop`: the Orrery desktop client (plan 58, decision 0163). The
//! app's startup and window runner (`orrery-app`), with the desktop's shell.
//!
//! `orrery-desktop --dev <checkout>` (`pnpm desktop:dev`) compiles the shell
//! from the checkout's sources instead of the ones built in, and loads it
//! again when one of them is saved.
//!
//! Limits of `--dev`: Windows only (macOS runs the checkout's shell once and
//! never reloads); the sources are looked at twice a second; a reload starts
//! the shell again, so what it held (an open dialog, a picked view) is gone,
//! while agents keep running in the node; a file that does not compile keeps
//! the last good shell and says why on stderr; a change to the Rust side
//! needs a build.

// A release build is a window's program: no console opens with it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::{path::PathBuf, process::ExitCode};

use clap::Parser;

mod feedback;
mod pick;
mod update;

/// The options of the desktop app.
#[derive(Parser)]
#[command(
    name = "orrery-desktop",
    version,
    about = "The Orrery desktop app: agents, their terminals and extensions' views in a window"
)]
struct Args {
    /// Compile the shell from this Orrery checkout and load it again when it is saved.
    #[arg(long, value_name = "CHECKOUT")]
    dev: Option<PathBuf>,
    /// The Orrery home (`ORRERY_HOME`): extensions, config-ade.toml, the node's record.
    #[arg(long, value_name = "DIR", env = "ORRERY_HOME")]
    home: Option<PathBuf>,
    /// The node to connect to (`http://127.0.0.1:<port>`); this machine's, started when missing, by default.
    #[arg(long, value_name = "URL", env = "ORRERY_NODE")]
    node: Option<String>,
    /// The workspace the agents start in; the current folder by default.
    #[arg(long, value_name = "DIR", env = "ORRERY_WORKSPACE")]
    workspace: Option<PathBuf>,
    /// The token a node on another machine issued (`orrery node token`).
    #[arg(
        long,
        value_name = "TOKEN",
        env = "ORRERY_NODE_TOKEN",
        hide_env_values = true
    )]
    token: Option<String>,
}

fn main() -> ExitCode {
    let mut args = Args::parse();
    args.home = orrery_desktop::home(args.home);
    if !cfg!(any(windows, target_os = "macos")) {
        eprintln!(
            "orrery-desktop: Windows and macOS only; on this system run `orrery` in a terminal"
        );
        return ExitCode::FAILURE;
    }
    // A debug build with no checkout has no screens: said before a home is written or a node is started.
    if args.dev.is_none()
        && let Err(why) = orrery_desktop::try_shell()
    {
        return fail(&why);
    }
    // Before anything else, and before any thread: the PATH a terminal has (an app opened from the Finder gets the
    // system's bare one). The background service and every session inherit it; so does looking for the agents.
    let login_path = <orrery_platform::Os as orrery_platform::Processes>::login_path();
    if let Some(path) = &login_path {
        // SAFETY: the first lines of `main`: no other thread exists yet to read the environment.
        unsafe { std::env::set_var("PATH", path) };
    }
    // The node's address, or why not, comes in the log after these lines.
    let home = args.home.clone().or_else(orrery_config::layer::user_dir);
    if let Some(path) = orrery_app::log::default_path(home.as_deref()) {
        let start = orrery_app::log::start_lines(
            "orrery-desktop",
            env!("CARGO_PKG_VERSION"),
            home.as_deref(),
        );
        orrery_app::log::init(path, start);
    }
    match &login_path {
        Some(path) => orrery_app::log::info(
            "app",
            &format!("PATH is your login shell's: {}", path.to_string_lossy()),
        ),
        None if cfg!(windows) => {}
        None => orrery_app::log::warn(
            "app",
            &format!(
                "your login shell did not give its PATH within 5 s: the app keeps its own ({}), so a tool installed for your terminal only may be \"not found\"",
                std::env::var("PATH").unwrap_or_default()
            ),
        ),
    }
    let (node, token) = (args.node.clone(), args.token.clone());
    let started = orrery_app::start(&orrery_app::Start {
        home: args.home,
        node: args.node,
        workspace: args.workspace,
        token: args.token,
        dev: args.dev.is_some(),
        version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        // The window first: the node is reached behind its boot screen (`boot.rs`).
        node_later: true,
    });
    // `_runtime` lives until the app ends: the node's connection runs on it.
    let orrery_app::Started {
        core,
        config,
        runtime: _runtime,
    } = match started {
        Ok(started) => started,
        Err(why) => return fail(&why),
    };
    // A `--dev` window is never an installed copy: `update` finds no install and offers nothing.
    update::serve(&core);
    feedback::serve(&core);
    orrery_desktop::session_actions::serve(&core);
    orrery_desktop::skills::serve(&core);
    pick::serve(&core);
    orrery_desktop::local_web::serve(&core);
    // `orrery command` reaches the actions through the node (decision 0188).
    core.serve_actions();
    // Reaching the node starts now, on the runtime; the window opens meanwhile and shows each step.
    orrery_desktop::boot::serve(&core, node, token);
    // Before any window: every engine (the shell, the views, the tray) measures with them from its first frame.
    orrery_desktop::fonts::register();
    orrery_app::window::run_as(&core, &config, orrery_desktop::look(args.dev))
}

/// Said where the person sees it: a release build has no console.
fn fail(why: &str) -> ExitCode {
    eprintln!("orrery-desktop: {why}");
    #[cfg(windows)]
    nsh_platform_windows::fatal_error(&format!("Orrery could not start: {why}"));
    ExitCode::FAILURE
}
