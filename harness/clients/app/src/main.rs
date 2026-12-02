//! `orrery-app`: the Orrery app (`orrery --ade`, decisions 0140–0148). Agent
//! CLIs in tabs, each a terminal the node hosts; extensions' views beside
//! them. The UI is TSX (`ui/`) on Native Shell; this binary is the thin host.

use std::{path::PathBuf, process::ExitCode};

use orrery_app::{host, layout, node, tui, window};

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
    if let Some(home) = &args.home {
        // SAFETY: set before any thread starts; every later read (and the
        // `orrery` this app runs) sees the same home.
        unsafe { std::env::set_var("ORRERY_HOME", home) };
    }
    let workspace = args
        .workspace
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let config = match layout::AdeConfig::load(&workspace) {
        Ok(config) => config,
        Err(why) => return fail(&why),
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => return fail(&format!("could not start a runtime: {e}")),
    };
    let core = host::Core::new(runtime.handle().clone(), workspace.clone());
    core.serve_shell();
    // Orrery's own agent, drawn natively in its tab (plan 53 F2/F3).
    orrery_app::session::serve(&core, args.node.clone(), args.token.clone());
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), serde_json::json!(workspace.to_string_lossy()));
    params.insert("leader".into(), serde_json::json!(config.leader));
    let (right, left, below) = config.sizes();
    params.insert(
        "sizes".into(),
        serde_json::json!({ "right": right, "left": left, "below": below }),
    );
    params.insert(
        "mono".into(),
        serde_json::json!(
            tui::capabilities(|k| std::env::var(k).ok()).colors
                == nsh_platform_tui::ColorDepth::Monochrome
        ),
    );
    params.insert("window".into(), serde_json::json!(args.window));
    // The release stamps this crate with the harness's version (`scripts/release/bump-harness.mjs`).
    params.insert("version".into(), serde_json::json!(env!("CARGO_PKG_VERSION")));
    if args.window
        && let Some(font) = window::font(window::font_installed)
    {
        params.insert("font".into(), font);
    }

    // The node first; without one the shell still opens and says what to do.
    let connected = runtime.block_on(async {
        let url = node::address(args.node.as_deref()).await?;
        node::Node::connect(&url, args.token.as_deref(), core.listener()).await
    });
    match connected {
        Ok(node) => *core.node.lock().expect("node") = Some(node),
        Err(why) => {
            params.insert("nodeError".into(), serde_json::json!(why));
        }
    }
    core.shell.set_params(params);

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
