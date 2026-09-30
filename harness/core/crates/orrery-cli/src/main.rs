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

mod agent_view;
mod args;
mod ask;
mod cmd;
mod control;
mod exit;
mod flows;
mod render;
mod session;
mod style;
mod ui;
mod view;

use clap::Parser;

use args::{Cli, Command};

fn main() {
    let cli = Cli::parse();
    install_logging(cli.verbose);
    // Every child this process ever starts is held by one job and ends with
    // it: none is orphaned to show up on its own in the task manager.
    if let Err(e) = orrery_broker::contain::contain_self() {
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

    match &cli.command {
        // Bare `orrery` starts an interactive session: the kernel in-process,
        // with a renderer attached over the in-process transport.
        None => cmd::interactive::dispatch(&cli),
        Some(Command::Run { prompt }) => cmd::run::dispatch(&cli, prompt),
        Some(Command::Serve { listen }) => cmd::serve::dispatch(&cli, listen.as_deref()),
        Some(Command::Attach {
            endpoint,
            since,
            submit,
        }) => cmd::attach::dispatch(&cli, endpoint, *since, submit.as_deref()),
        Some(Command::Replay { session }) => cmd::replay::dispatch(&cli, session),
        Some(Command::Session { command }) => cmd::session::dispatch(&cli, command),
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
        Some(Command::Remove { name, from, user }) => {
            cmd::install::remove(&cli, name, from.or(user.then_some(args::Layer::User)))
        }
        Some(Command::Registry { command }) => cmd::registry::dispatch(&cli, command),
        Some(Command::Ext { command }) => cmd::ext::dispatch(&cli, command),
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
        Some(Command::Skills { command }) => cmd::skills::dispatch(&cli, command),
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

/// Narration on stderr, never on stdout.
///
/// `RUST_LOG` still wins when it is set, because a person debugging one module
/// should not have to discover that `-vv` is the only dial.
fn install_logging(verbosity: u8) {
    use tracing_subscriber::EnvFilter;
    let default = match verbosity {
        0 => "warn",
        1 => "info",
        2 => "debug",
        _ => "trace",
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}
