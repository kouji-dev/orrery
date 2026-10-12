//! `orrery-runner`: a dev binary for running the session runner by hand.
//!
//! ```text
//! orrery-runner detect <dir>                 # the resolved manifest, as TOML
//! orrery-runner propose <dir>                # the commented environment.toml
//! orrery-runner start <session> <dir>        # start + setup, streaming output
//! orrery-runner exec <session> <cmd…>        # run a command, streaming output
//! orrery-runner stop|resume|destroy <session>
//! orrery-runner watch <dir>                  # print change events as JSON
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use orrery_runner::{Limits, OutputLine, Runner, RunnerConfig, manifest, runner::Stream, watch};

#[derive(Parser)]
#[command(
    name = "orrery-runner",
    about = "Run Orrery sessions in containers by hand (dev tool)"
)]
struct Cli {
    /// Base image (default: ghcr.io/kouji-dev/orrery-universal:latest).
    #[arg(long, global = true)]
    image: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Print the resolved manifest of a repo.
    Detect { dir: PathBuf },
    /// Print the environment.toml Orrery would propose.
    Propose { dir: PathBuf },
    /// Start a session container and run setup.
    Start { session: String, dir: PathBuf },
    /// Run a command in a session.
    Exec {
        session: String,
        #[arg(trailing_var_arg = true, required = true)]
        cmd: Vec<String>,
    },
    /// Hibernate a session.
    Stop { session: String },
    /// Resume a hibernated session.
    Resume { session: String },
    /// Remove a session's containers and network.
    Destroy { session: String },
    /// Watch a workspace and print change events.
    Watch { dir: PathBuf },
}

fn print_line(l: OutputLine) {
    match l.stream {
        Stream::Stdout => println!("{}", l.text),
        Stream::Stderr => eprintln!("{}", l.text),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut cfg = RunnerConfig::default();
    if let Some(image) = cli.image {
        cfg.image = image;
    }
    let connect = || Runner::connect(cfg.clone());
    let missing = |s: &str| -> Box<dyn std::error::Error> {
        format!("no session {s} on this machine").into()
    };
    match cli.cmd {
        Cmd::Detect { dir } => {
            let r = manifest::resolve(&dir)?;
            println!("# source: {:?}\n{}", r.source, r.manifest.to_toml());
        }
        Cmd::Propose { dir } => {
            print!("{}", manifest::propose(&manifest::resolve(&dir)?.manifest));
        }
        Cmd::Start { session, dir } => {
            let runner = connect()?;
            let resolved = manifest::resolve(&dir)?;
            let limits = Limits::default().with(&resolved.manifest.resources, &Limits::default());
            let c = runner
                .start(&session, &dir, &resolved.manifest, &limits)
                .await?;
            eprintln!(
                "container started · {} · {}",
                c.image,
                if c.from_cache { "from cache" } else { "fresh" }
            );
            let report = runner
                .setup(&c, &resolved.manifest, &mut print_line)
                .await?;
            eprintln!("{}", serde_json::to_string_pretty(&report)?);
            if !report.ok {
                return Ok(ExitCode::FAILURE);
            }
        }
        Cmd::Exec { session, cmd } => {
            let runner = connect()?;
            let c = runner
                .find(&session)
                .await?
                .ok_or_else(|| missing(&session))?;
            let code = runner
                .exec(&c, &cmd.join(" "), None, &mut print_line)
                .await?;
            return Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)));
        }
        Cmd::Stop { session } => {
            let runner = connect()?;
            let c = runner
                .find(&session)
                .await?
                .ok_or_else(|| missing(&session))?;
            runner.hibernate(&c).await?;
        }
        Cmd::Resume { session } => {
            let runner = connect()?;
            let c = runner
                .find(&session)
                .await?
                .ok_or_else(|| missing(&session))?;
            runner.resume(&c).await?;
        }
        Cmd::Destroy { session } => {
            let runner = connect()?;
            if let Some(c) = runner.find(&session).await? {
                runner.destroy(&c).await?;
            }
        }
        Cmd::Watch { dir } => {
            let _w = watch::watch(&dir, watch::DEBOUNCE, |batch| {
                println!("{}", batch.to_custom_event());
            })?;
            eprintln!("watching {} (Ctrl+C to stop)", dir.display());
            tokio::signal::ctrl_c().await?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
