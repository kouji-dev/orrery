//! `orrery-app`: the Orrery app (`orrery --ade`, decisions 0140–0148). Agent
//! CLIs in tabs, each a terminal the node hosts; extensions' views beside
//! them. The UI is TSX (`ui/`) on Native Shell; this binary is the thin host.

use std::{path::PathBuf, process::ExitCode};

use orrery_app::{tui, window};

use clap::Parser;

/// Run as `orrery --ade [--window]`; `orrery-app` takes the same options.
#[derive(Parser)]
#[command(
    name = "orrery-app",
    about = "The Orrery app: agent CLIs in tabs, extensions' views beside them"
)]
struct Args {
    /// Open in a native window instead of this terminal.
    #[arg(long)]
    window: bool,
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
    let args = Args::parse();
    let started = orrery_app::start(&orrery_app::Start {
        home: args.home,
        node: args.node,
        workspace: args.workspace,
        token: args.token,
        window: args.window,
        desktop: false,
        dev: false,
        version: None,
        node_later: false,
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
    // `orrery command` reaches the actions through the node (decision 0188).
    core.serve_actions();
    if args.window {
        return window::run(&core, &config);
    }
    match tui::run(&core, &config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(&e.to_string()),
    }
}

fn fail(why: &str) -> ExitCode {
    eprintln!("orrery --ade: {why}");
    ExitCode::FAILURE
}
