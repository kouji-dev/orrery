//! The `orrery` command tree. It links no renderer: the facade does that,
//! behind features, and this binary reaches whichever ones registered.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md`
//!
//! The tree is complete: every subcommand parses, and the ones that have not
//! landed yet exit 2 naming the plan file that will implement them. `run`,
//! `serve` and `attach` are wired to a real kernel.
//!
//! # stdout is data, stderr is narration
//!
//! Logging is installed on **stderr**, always, whatever `-v` says. That is what
//! makes `orrery run --json -vv | jq` a working line rather than a trap, and
//! there is a test for it.
//!
//! # Nothing here is a back door
//!
//! The interactive path builds a kernel, puts a [`Hub`](orrery_transport::Hub)
//! in front of it and subscribes a renderer to that hub. `orrery attach` does
//! the same thing over a pipe. Neither can reach the kernel except through
//! frames and the control RPC.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use clap::Parser;

use orrery_cli_core::args::{self, Cli, Command};
use orrery_cli_core::{cmd, exit, logging, style};

fn main() {
    // The command tree reaches the node and Cloud commands through these.
    cmd::cluster::set(orrery_node::hooks());
    // `orrery --version --json`: clap answers `--version` before `--json` is
    // read, so it is looked for first. One JSON object on stdout.
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.iter().any(|a| a == "--version" || a == "-V") && args.iter().any(|a| a == "--json")
        {
            println!(
                "{}",
                serde_json::json!({
                    "name": "orrery",
                    "version": env!("CARGO_PKG_VERSION"),
                    "build": orrery_transport::BUILD,
                    "os": <orrery_platform::Os as orrery_platform::Target>::NAME,
                    "arch": std::env::consts::ARCH,
                    "providers": cmd::declared_providers(),
                })
            );
            return;
        }
    }
    let mut cli = Cli::parse();
    // The project root is found once, here, and every command reads it from
    // `--workspace`'s field (decision 0116 §1).
    if let Ok(here) = std::env::current_dir() {
        cli.workspace_named = cli.workspace.is_some();
        let (root, cwd) = orrery_config::layer::locate(cli.workspace.as_deref(), &here);
        cli.workspace = Some(root);
        cli.cwd = Some(cwd);
    }
    logging::install(cli.verbose);
    // Every child this process ever starts is held by one job and ends with
    // it: none is orphaned to show up on its own in the task manager.
    // Except `node up`, whose one child is the node: it must outlive this
    // process, which a job that kills on close would not let it do.
    let starting_a_node = matches!(
        &cli.command,
        Some(Command::Node {
            command: Some(args::NodeCommand::Up { .. }),
            ..
        })
    );
    if !starting_a_node && let Err(e) = orrery_broker::contain::contain_self() {
        tracing::debug!("children are not held by a job: {e}");
    }
    // Before anything writes. `--json` stdout is a stream somebody is parsing,
    // and an escape sequence in the middle of a JSON line is a parse error
    // rather than a nicety.
    //
    // Not "the json branches happen not to call `style`" - that was true and it
    // is not a guarantee: it holds until the first person adds a coloured word
    // to one, and then it holds for nobody. Latching the decision here makes it
    // structural, so a slip is invisible instead of breaking a pipeline.
    if cli.json || cli.ui.as_deref() == Some("json") {
        style::suppress();
    }

    if cli.prompt_interactive.is_some() && cli.command.is_some() {
        exit::fail(
            exit::Exit::Usage,
            "`-i` opens the interactive session, so it takes no command: `orrery -i \"<prompt>\"`, or `orrery run -p \"<prompt>\"` for one turn without a TUI",
        );
    }
    // The first run sets up `~/.orrery/` and installs the defaults (decision
    // 0103); a client only for bare `orrery` drawing for a person.
    // It resolves the layers once, and that resolution is handed down.
    let first_run = || {
        let client = cli.command.is_none() && !cmd::layers::wants_json(&cli);
        cmd::first_run::ensure(&cli, client)
    };
    match &cli.command {
        // Bare `orrery` starts an interactive session: the kernel in-process,
        // with a renderer attached over the in-process transport.
        None => cmd::interactive::dispatch(&cli, &first_run()),
        Some(Command::Run {
            prompt,
            attach,
            until,
            tries,
        }) => {
            let until = until.as_ref().map(|command| cmd::run::Until {
                command: command.clone(),
                tries: *tries,
            });
            cmd::run::dispatch(&cli, prompt, attach, until, &first_run())
        }
        Some(Command::Serve { listen }) => {
            orrery_node::cmd::serve::dispatch(&cli, listen.as_deref())
        }
        Some(Command::Acp) => cmd::acp::dispatch(&cli),
        Some(Command::Attach {
            endpoint,
            list,
            token,
            since,
            submit,
        }) => cmd::attach::dispatch(
            &cli,
            endpoint.as_deref(),
            *list,
            token.as_deref(),
            *since,
            submit.as_deref(),
        ),
        Some(Command::Node {
            stdio: true,
            machine,
            ..
        }) => orrery_node::cmd::node::stdio(machine.as_deref()),
        Some(Command::Node {
            command: Some(command),
            ..
        }) => orrery_node::cmd::node::dispatch(&cli, command),
        Some(Command::Node { command: None, .. }) => exit::fail(
            exit::Exit::Usage,
            "`orrery node` needs what to do: `orrery node up`, `orrery node status`, `orrery node down`, or `orrery node --stdio` (see `orrery node --help`)",
        ),
        #[cfg(feature = "cloud")]
        Some(Command::Login { relay, cloud, name }) => {
            orrery_node::cmd::cloud::login(&cli, relay, cloud.as_deref(), name.as_deref())
        }
        #[cfg(feature = "cloud")]
        Some(Command::Logout) => orrery_node::cmd::cloud::logout(),
        #[cfg(feature = "cloud")]
        Some(Command::Machines) => orrery_node::cmd::cloud::machines(&cli),
        #[cfg(feature = "cloud")]
        Some(Command::Sessions) => orrery_node::cmd::cloud::sessions(&cli),
        #[cfg(not(feature = "cloud"))]
        Some(Command::Login { .. }) => cmd::no_cloud("orrery login"),
        #[cfg(not(feature = "cloud"))]
        Some(Command::Logout) => cmd::no_cloud("orrery logout"),
        #[cfg(not(feature = "cloud"))]
        Some(Command::Machines) => cmd::no_cloud("orrery machines"),
        #[cfg(not(feature = "cloud"))]
        Some(Command::Sessions) => cmd::no_cloud("orrery sessions"),
        #[cfg(feature = "cloud")]
        Some(Command::Handoff {
            session,
            to,
            include_untracked,
            skip_untracked,
        }) => {
            use orrery_node::cmd::handoff::Untracked;
            let untracked = match (*include_untracked, *skip_untracked) {
                (true, _) => Some(Untracked::Include),
                (_, true) => Some(Untracked::Skip),
                _ => None,
            };
            orrery_node::cmd::handoff::command(&cli, session, to, untracked)
        }
        #[cfg(not(feature = "cloud"))]
        Some(Command::Handoff { .. }) => cmd::no_cloud("orrery handoff"),
        Some(Command::Machine { command }) => cmd::machine::dispatch(&cli, command),
        Some(Command::Ade { command }) => cmd::ade_import::dispatch(&cli, command),
        Some(Command::Replay { session }) => cmd::replay::dispatch(&cli, session),
        Some(Command::Session { command }) => cmd::session::dispatch(&cli, command),
        Some(Command::Context { session }) => cmd::context::dispatch(&cli, session.as_deref()),
        Some(Command::Install {
            source,
            to,
            user,
            link,
            yes,
            force,
            index,
        }) => cmd::install::install(
            &cli,
            source,
            to.or(user.then_some(args::Layer::User)),
            *link,
            *yes,
            *force,
            index.as_deref(),
        ),
        Some(Command::Remove {
            name,
            from,
            user,
            purge_config,
        }) => cmd::install::remove(
            &cli,
            name,
            from.or(user.then_some(args::Layer::User)),
            *purge_config,
        ),
        Some(Command::Registry { command }) => cmd::registry::dispatch(&cli, command),
        Some(Command::Ext { command }) => cmd::ext::dispatch(&cli, command),
        Some(Command::Client { command }) => cmd::client::dispatch(&cli, command),
        Some(Command::Ui { command }) => cmd::ui::dispatch(&cli, command),
        Some(Command::Permissions { command }) => cmd::permissions::dispatch(&cli, command),
        Some(Command::Config { command }) => cmd::config::dispatch(&cli, command),
        Some(Command::Trust { command }) => cmd::trust::dispatch(&cli, command),
        Some(Command::Init { profile }) => cmd::init::dispatch(&cli, profile.as_deref()),
        Some(Command::Import { from }) => cmd::import::dispatch(&cli, from.clone()),
        Some(Command::Mcp { command }) => cmd::mcp::dispatch(&cli, command),
        Some(Command::Providers { command, .. }) => {
            cmd::providers::dispatch(&cli, command.as_ref())
        }
        Some(Command::Models { command }) => cmd::models::dispatch(&cli, command.as_ref()),
        Some(Command::Profile { command }) => cmd::profile::dispatch(&cli, command),
        Some(Command::Skills { command }) => cmd::skills::dispatch(&cli, command),
        Some(Command::Command { command }) => cmd::command::dispatch(&cli, command),
        Some(Command::Workflow { command }) => cmd::workflow::dispatch(&cli, command),
        Some(Command::Eval { command }) => cmd::eval::dispatch(&cli, command),
        Some(Command::Ledger {
            session,
            subject,
            rule,
            stream,
            limit,
        }) => cmd::ledger::ledger(
            &cli,
            session.as_deref(),
            subject.as_deref(),
            rule.as_deref(),
            *stream,
            *limit,
        ),
        Some(Command::Telemetry { session, limit }) => {
            cmd::ledger::telemetry(&cli, session.as_deref(), *limit)
        }
    }
}
