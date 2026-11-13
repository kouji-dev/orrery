//! The first run (decision 0103): set up `~/.orrery/` and install the defaults.
//!
//! Before bare `orrery`, `orrery run -p` and `--json` start, this creates
//! `~/.orrery/` and `~/.orrery/config.toml` when they are missing (never
//! overwriting), then installs each default whose role nothing fills:
//!
//! - a **client**, `ratatui`: bare `orrery` only, never `run` or `--json`
//!   (0103 §5), and not when `--ui` names one;
//! - a **provider**, `openai-compat`, unless `--provider` names one;
//! - the **tools**, `builtin` (read, write, edit, bash, grep, glob).
//!
//! The session store is not installed: `session-sqlite` is still linked into
//! `orrery` (`orrery_harness::features::compiled_in`), so that role is always
//! filled.
//!
//! Each comes from `orrery-releases` at this Orrery's version by the ordinary
//! install (download, `SHA256SUMS`, the manifest checked against the name),
//! or, when `[registry] extensionSources` is set, from the first of its folders
//! holding `<id>/orrery.toml` (a path install, no network),
//! then is recorded as `[extensions.<id>] source`/`version`; `ratatui` is also
//! written as `[ui] default` when that key is missing.
//!
//! # Limits
//!
//! - Only a **first** run installs: a default with an `[extensions.<id>]`
//!   table in the user layer (it was installed, then turned off) or a folder
//!   under `~/.orrery/extensions` is never put back. A role missing later is
//!   the ordinary error naming its commands (0099 §2).
//! - Later starts only update: one of Orrery's own that came from its releases,
//!   at another version, is replaced on the same line (decision 0121). A folder
//!   install, a link, one turned off and `[registry] extensionSources` are left
//!   alone, `[registry] autoUpdate = false` stops it, and a failure opens with
//!   what is there and tries again in an hour.
//! - Needs the network. Offline, or with no release for this version, it
//!   names what is missing and the commands, and exits 6; each request gives up
//!   after 20 seconds, so it never hangs.
//! - Progress is one line rewritten in place, in a terminal only: a ring of
//!   braille dots, not the agent's image mark, because the CLI links no renderer.
//!   On a terminal narrower than the line it is cut, not wrapped.
//! - Ctrl+C stops before anything is placed, or once the extension being placed
//!   is whole, and exits 130. Not a terminal: the ordinary Ctrl+C, no handler.
//! - `providers.default` is not written: `openai-compat` has no base URL until
//!   the person sets one, and a session naming it could not open. Onboarding
//!   (`/providers`) sets it up instead.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use orrery_ext_api::manifest::ClientRole;
use orrery_platform::{Os, Terminal};
use orrery_registry::{InstallStep, RegistryError};

use crate::args::Cli;
use crate::cmd::{install, layers};
use crate::exit::Exit;
use crate::style::{self, Report};

/// The default client (decision 0103 §1).
const CLIENT: &str = "ratatui";
/// The default provider (decision 0103 §3).
const PROVIDER: &str = "openai-compat";
/// The default tools (read, write, edit, bash, grep, glob): without them the
/// agent can only talk (the user, 2026-11-02, amending 0103 §1).
const TOOLS: &str = "builtin";

/// How often the line is redrawn.
const FRAME: Duration = Duration::from_millis(120);
/// A download this long says so; each request gives up at 20 seconds.
const SLOW: Duration = Duration::from_secs(10);
/// Narrower than this, the line drops its words and its step.
const WIDE: usize = 60;
/// Back to the start of the line, and clear it.
const CLEAR: &str = "\r\x1b[K";
const HIDE_CURSOR: &str = "\x1b[?25l";
const SHOW_CURSOR: &str = "\x1b[?25h";
/// How long the done line stays before anything else draws.
const HOLD: Duration = Duration::from_millis(500);
/// How long a failed update waits, so offline does not cost every start its wait.
const RETRY: Duration = Duration::from_secs(60 * 60);
/// Where Orrery's own extensions come from when a person installs them.
const RELEASES: &str = "github:kouji-dev/orrery-releases#";

/// What the one line is doing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    /// The first run: a failure stops it, there is nothing to open with.
    Defaults,
    /// A later start: a failure opens with what is there (decision 0121).
    Update,
}

/// Set up the user layer and install the defaults this run needs. `client`:
/// whether this run draws for a person (bare `orrery`, no `--json`).
///
/// Returns the layers in force for the rest of the run: the one resolve it
/// made, or a second one when it installed something and so wrote config.
pub fn ensure(cli: &Cli, client: bool) -> orrery_config::ResolvedConfig {
    let resolved = || layers::resolve_quietly(cli, cli.profile.as_deref());
    let Some(user_dir) = orrery_config::layer::user_dir() else {
        return resolved();
    };
    let config = user_dir.join(orrery_config::CONFIG_FILE);
    if let Err(e) = create_config(&config) {
        Report::warning(format!("could not create {}", config.display()))
            .note(e.to_string())
            .eprint();
        return resolved();
    }
    let first = resolved();
    if install_what_is_missing(cli, client, &user_dir, &config, &first) {
        // The installs wrote `[extensions.<id>]` and `[ui] default`: read again.
        resolved()
    } else {
        first
    }
}

/// Install the defaults that are missing, then update Orrery's own. Whether
/// anything was installed, so config was written.
fn install_what_is_missing(
    cli: &Cli,
    client: bool,
    user_dir: &Path,
    config: &Path,
    resolved: &orrery_config::ResolvedConfig,
) -> bool {
    let manifests = crate::ui::installed_manifests(resolved);
    let has_client = manifests.iter().any(|(_, m)| {
        m.provides
            .clients
            .iter()
            .any(|c| c.role == ClientRole::Human)
    });
    let has_provider = manifests
        .iter()
        .any(|(_, m)| !m.provides.providers.is_empty());
    let has_tools = manifests.iter().any(|(_, m)| m.name.to_string() == TOOLS);
    let user = orrery_config::UserConfig::open(config).ok();
    let first_time = |id: &str| {
        user.as_ref()
            .is_none_or(|u| u.get_key(&format!("extensions.{id}")).is_none())
            && !user_dir.join("extensions").join(id).exists()
    };

    let wanted: Vec<&str> = [
        (client && cli.ui.is_none() && !has_client, CLIENT),
        // `--provider` names this run's provider: no default is needed.
        (cli.provider.is_empty() && !has_provider, PROVIDER),
        (!has_tools, TOOLS),
    ]
    .into_iter()
    .filter(|(missing, id)| *missing && first_time(id))
    .map(|(_, id)| id)
    .collect();
    let sources = resolved
        .extension_sources()
        .unwrap_or_else(|e| crate::exit::fail(Exit::Usage, e));
    let installed = !wanted.is_empty();
    if installed {
        run_job(cli, config, &wanted, sources.as_deref(), Job::Defaults);
    }
    if sources.is_some()
        || !resolved
            .auto_update()
            .unwrap_or_else(|e| crate::exit::fail(Exit::Usage, e))
    {
        return installed;
    }
    let tried = failed_marker(user_dir);
    let waiting = std::fs::metadata(&tried)
        .and_then(|m| m.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < RETRY));
    if waiting {
        return installed;
    }
    let off: Vec<String> = resolved
        .manifest
        .disabled
        .iter()
        .map(|d| d.name.to_string())
        .collect();
    let stale = out_of_date(user_dir, user.as_ref(), &off);
    if !stale.is_empty() {
        let wanted: Vec<&str> = stale.iter().map(String::as_str).collect();
        run_job(cli, config, &wanted, None, Job::Update);
    }
    installed || !stale.is_empty()
}

fn run_job(cli: &Cli, config: &Path, wanted: &[&str], sources: Option<&[PathBuf]>, job: Job) {
    // stderr: a `--json` run's stdout is its events.
    if live_terminal(cli) {
        install_live(cli, config, wanted, sources, job);
    } else {
        install_plain(cli, config, wanted, sources, job);
    }
}

fn failed_marker(user_dir: &Path) -> PathBuf {
    user_dir.join("registry").join("update-failed")
}

/// Orrery's own in the user layer, from its releases, at another version than
/// this Orrery's, and not turned off. Reads local files only.
fn out_of_date(
    user_dir: &Path,
    user: Option<&orrery_config::UserConfig>,
    off: &[String],
) -> Vec<String> {
    let Ok(dirs) = std::fs::read_dir(user_dir.join("extensions")) else {
        return Vec::new();
    };
    let mut stale: Vec<String> = dirs
        .flatten()
        .filter_map(|dir| {
            let id = dir.file_name().into_string().ok()?;
            if !install::is_builtin(&id) || off.contains(&id) {
                return None;
            }
            // A folder or a link is the person's own copy, whatever its id.
            let source = user?.get_key(&format!("extensions.{id}.source"))?;
            if !source.trim_matches(['"', '\'']).starts_with(RELEASES) {
                return None;
            }
            let file = dir.path().join(orrery_registry::install::MANIFEST_FILE);
            let manifest = orrery_ext_api::ExtensionManifest::from_path(file).ok()?;
            // Only an older copy: two Orrery versions side by side would
            // otherwise keep replacing each other's.
            let me = semver::Version::parse(env!("CARGO_PKG_VERSION")).ok()?;
            (manifest.version < me).then_some(id)
        })
        .collect();
    stale.sort();
    stale
}

/// A failed update: the run goes on with what is there.
fn update_failed(lost: &[Failed], config: &Path) {
    if let Some(dir) = config.parent() {
        let marker = failed_marker(dir);
        if let Some(parent) = marker.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(marker, "");
    }
    let ids: Vec<String> = lost.iter().map(|f| f.id.clone()).collect();
    let mut report = Report::warning(format!(
        "could not update {}: they stay as they are, trying again in an hour",
        and(&ids)
    ));
    for id in &ids {
        report = report.step("update it", format!("orrery install {id}"));
    }
    if let Some(first) = lost.first() {
        report = report.note(first.reason.clone());
    }
    report
        .note("to stop these updates: orrery config set registry.autoUpdate false")
        .eprint();
}

/// A job that ended with nothing lost clears what a failed update left.
fn job_done(job: Job, config: &Path) {
    if job == Job::Update
        && let Some(dir) = config.parent()
    {
        let _ = std::fs::remove_file(failed_marker(dir));
    }
}

fn install_one(
    cli: &Cli,
    id: &str,
    sources: Option<&[PathBuf]>,
    job: Job,
    on_step: &dyn Fn(InstallStep),
) -> Result<orrery_registry::InstallRecord, RegistryError> {
    match job {
        Job::Defaults => install::install_default(cli, id, sources, on_step),
        Job::Update => install::update_own(cli, id, on_step),
    }
}

/// Whether the line may be rewritten in place: a person's terminal, not `--json`.
fn live_terminal(cli: &Cli) -> bool {
    // A console that cannot read escapes would print them.
    std::io::stderr().is_terminal() && !layers::wants_json(cli) && Os::stderr_takes_escapes()
}

/// One default that did not install.
struct Failed {
    id: String,
    /// The network's fault: only then does running again later help.
    network: bool,
    reason: String,
}

fn failed(id: &str, e: &RegistryError) -> Failed {
    // `GitHub::get` ends a transport failure so; a 404 or a refused zip does not.
    let reach = match e {
        RegistryError::Fetch {
            origin, message, ..
        } if message.ends_with("check the network") => Some(origin),
        _ => None,
    };
    Failed {
        id: id.to_owned(),
        network: reach.is_some(),
        reason: reach.map_or_else(
            || format!("{id}: {e}"),
            |origin| {
                let host = origin
                    .split("://")
                    .nth(1)
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or(origin);
                format!(
                    "Could not reach {host} for harness-v{}.",
                    env!("CARGO_PKG_VERSION")
                )
            },
        ),
    }
}

/// Not a terminal, or `--json`: nothing is rewritten, one line per extension.
fn install_plain(cli: &Cli, config: &Path, wanted: &[&str], sources: Option<&[PathBuf]>, job: Job) {
    let (mut kept, mut lost) = (Vec::new(), Vec::new());
    let (doing, did) = match job {
        Job::Defaults => ("installing", "installed"),
        Job::Update => ("updating", "updated"),
    };
    for (i, id) in wanted.iter().enumerate() {
        eprintln!("{doing} {id} ({} of {})", i + 1, wanted.len());
        match install_one(cli, id, sources, job, &|_| {}) {
            Ok(_) => {
                after_install(config, id);
                kept.push((*id).to_owned());
            }
            Err(e) => lost.push(failed(id, &e)),
        }
    }
    if lost.is_empty() {
        eprintln!("{did} {}", kept.join(", "));
        job_done(job, config);
        return;
    }
    if job == Job::Update {
        update_failed(&lost, config);
        return;
    }
    eprint!("{}", failure(&kept, &lost, usize::MAX));
    Exit::Kernel.exit()
}

/// What the ticking thread reads.
struct Now {
    id: String,
    index: usize,
    step: InstallStep,
    /// When this step began, for "slow connection".
    since: Instant,
    kept: Vec<String>,
    /// Ctrl+C during placing: honoured once that extension is whole.
    stop: bool,
}

/// A terminal: one line, changed in place until it ends on `✓` or `✗`.
fn install_live(cli: &Cli, config: &Path, wanted: &[&str], sources: Option<&[PathBuf]>, job: Job) {
    let started = Instant::now();
    let total = wanted.len();
    let now = Mutex::new(Now {
        id: wanted[0].to_owned(),
        index: 1,
        step: InstallStep::Downloading,
        since: started,
        kept: Vec::new(),
        stop: false,
    });
    let finished = AtomicBool::new(false);
    let lost = std::thread::scope(|scope| {
        scope.spawn(|| tick(&now, &finished, started, total, job));
        let mut lost = Vec::new();
        for (i, id) in wanted.iter().enumerate() {
            {
                let mut n = lock(&now);
                n.id = (*id).to_owned();
                n.index = i + 1;
                n.step = InstallStep::Downloading;
                n.since = Instant::now();
            }
            let on_step = |step| {
                let mut n = lock(&now);
                if n.step != step {
                    n.step = step;
                    n.since = Instant::now();
                }
            };
            match install_one(cli, id, sources, job, &on_step) {
                Ok(_) => {
                    after_install(config, id);
                    lock(&now).kept.push((*id).to_owned());
                }
                Err(e) => lost.push(failed(id, &e)),
            }
            let n = lock(&now);
            if n.stop {
                stopped(&n.kept, job);
            }
        }
        finished.store(true, Ordering::Release);
        lost
    });
    let kept = lock(&now).kept.clone();
    eprint!("{CLEAR}{SHOW_CURSOR}");
    if lost.is_empty() {
        let line = done_line(&kept, started.elapsed().as_secs(), columns(), job);
        eprintln!("{line}");
        job_done(job, config);
        // Long enough to read before a client takes the screen.
        std::thread::sleep(HOLD);
        return;
    }
    if job == Job::Update {
        update_failed(&lost, config);
        // Longer: it has commands in it.
        std::thread::sleep(HOLD * 4);
        return;
    }
    eprint!("{}", failure(&kept, &lost, columns()));
    Exit::Kernel.exit()
}

/// Redraw the line until the installs finish; Ctrl+C stops them.
fn tick(now: &Mutex<Now>, finished: &AtomicBool, started: Instant, total: usize, job: Job) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    runtime.block_on(async {
        eprint!("{HIDE_CURSOR}");
        let quit = crate::cmd::interactive::quit_signal(true);
        tokio::pin!(quit);
        let mut interval = tokio::time::interval(FRAME);
        let mut frame = 0;
        // A finished future polled again panics: the quit branch runs once.
        let mut quitting = false;
        while !finished.load(Ordering::Acquire) {
            tokio::select! {
                _ = interval.tick() => {
                    let n = lock(now);
                    let slow = n.step == InstallStep::Downloading && n.since.elapsed() >= SLOW;
                    let step = if slow { None } else { Some(n.step) };
                    let line = live_line(job, frame, &n.id, n.index, total, step, started.elapsed().as_secs(), columns());
                    eprint!("{CLEAR}{line}");
                    frame += 1;
                }
                () = &mut quit, if !quitting => {
                    quitting = true;
                    // Holding the lock: the install cannot start placing while this exits.
                    let mut n = lock(now);
                    if n.step != InstallStep::Installing {
                        stopped(&n.kept, job);
                    }
                    n.stop = true;
                }
            }
        }
    });
}

/// Ctrl+C: nothing half placed, what finished stays.
fn stopped(kept: &[String], job: Job) -> ! {
    let tail = if job == Job::Update {
        "Stopped. Run orrery to finish the update.".to_owned()
    } else if kept.is_empty() {
        "Stopped. Run orrery to install the defaults.".to_owned()
    } else {
        format!(
            "Stopped. Kept {}; run orrery to install the rest.",
            and(kept)
        )
    };
    eprintln!("{CLEAR}{SHOW_CURSOR}{} {tail}", mark_error());
    std::process::exit(130)
}

fn lock(now: &Mutex<Now>) -> std::sync::MutexGuard<'_, Now> {
    now.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn columns() -> usize {
    crossterm::terminal::size().map_or(80, |(w, _)| usize::from(w))
}

fn after_install(config: &Path, id: &str) {
    if id == CLIENT {
        set_ui_default(config);
    }
}

/// The agent's loading state, as a ring of braille dots with a gap going round.
/// The CLI links no renderer, and no client is installed yet, so no image mark.
fn ring(frame: usize) -> String {
    // The ring's dots clockwise: (right cell, braille bit).
    const DOTS: [(bool, u32); 12] = [
        (false, 0x08),
        (true, 0x01),
        (true, 0x08),
        (true, 0x10),
        (true, 0x20),
        (true, 0x80),
        (true, 0x40),
        (false, 0x80),
        (false, 0x40),
        (false, 0x04),
        (false, 0x02),
        (false, 0x01),
    ];
    let (mut left, mut right) = (0xCF_u32, 0xF9_u32);
    for gap in [frame, frame + 1] {
        let (in_right, bit) = DOTS[gap % DOTS.len()];
        if in_right {
            right &= !bit;
        } else {
            left &= !bit;
        }
    }
    [left, right]
        .iter()
        .filter_map(|cell| char::from_u32(0x2800 + cell))
        .collect()
}

fn mark_loading(frame: usize) -> String {
    if style::enabled() {
        style::id(&ring(frame))
    } else {
        "[loading]".to_owned()
    }
}

fn mark_done() -> String {
    if style::enabled() {
        style::good("✓")
    } else {
        "[done]".to_owned()
    }
}

fn mark_error() -> String {
    if style::enabled() {
        style::bad("✗")
    } else {
        "[error]".to_owned()
    }
}

/// A piece of a line and how to paint it.
type Piece = (fn(&str) -> String, String);

/// The pieces cut to `max` printed columns.
fn fit(pieces: &[Piece], max: usize) -> String {
    let mut left = max;
    let mut out = String::new();
    for (ink, text) in pieces {
        let kept: String = text.chars().take(left).collect();
        left -= kept.chars().count();
        out.push_str(&ink(&kept));
    }
    out
}

fn plain(text: &str) -> String {
    text.to_owned()
}

/// The line itself. `step` `None` is a slow download. Never fills the last
/// column: a wrapped line could not be rewritten.
#[allow(clippy::too_many_arguments)]
fn live_line(
    job: Job,
    frame: usize,
    id: &str,
    index: usize,
    total: usize,
    step: Option<InstallStep>,
    secs: u64,
    cols: usize,
) -> String {
    let colour = style::enabled();
    let room = cols.saturating_sub(1 + if colour { 3 } else { "[loading] ".len() });
    let pieces: Vec<Piece> = if cols < WIDE {
        let mut p: Vec<Piece> = vec![
            (
                style::quiet,
                match (colour, job) {
                    (false, _) => "",
                    (true, Job::Defaults) => "Installing ",
                    (true, Job::Update) => "Updating ",
                }
                .to_owned(),
            ),
            (style::strong, id.to_owned()),
            (plain, format!(" {index}/{total}")),
        ];
        if step.is_none() {
            p.push((style::caution, " · slow".to_owned()));
        }
        p.push((style::quiet, format!(" · {secs}s")));
        p
    } else {
        let (ink, word): (fn(&str) -> String, &str) = match step {
            None => (style::caution, "slow connection"),
            Some(InstallStep::Downloading) => (style::quiet, "downloading"),
            Some(InstallStep::Verifying) => (style::quiet, "verifying"),
            Some(InstallStep::Installing) => (style::quiet, "installing"),
        };
        vec![
            (
                style::quiet,
                match job {
                    Job::Defaults => "Installing defaults · ",
                    Job::Update => "Updating · ",
                }
                .to_owned(),
            ),
            (style::strong, id.to_owned()),
            (plain, format!(" {index} of {total}")),
            (style::quiet, " · ".to_owned()),
            (ink, word.to_owned()),
            (style::quiet, format!(" · {secs}s")),
        ]
    };
    format!("{} {}", mark_loading(frame), fit(&pieces, room))
}

fn done_line(kept: &[String], secs: u64, cols: usize, job: Job) -> String {
    let (did, noun) = match job {
        Job::Defaults => ("Installed", "default"),
        Job::Update => ("Updated", "extension"),
    };
    let what = if cols >= WIDE {
        format!("{did} {}", kept.join(", "))
    } else if kept.len() == 1 {
        format!("{did} 1 {noun}")
    } else {
        format!("{did} {} {noun}s", kept.len())
    };
    format!(
        "{} {what}{}",
        mark_done(),
        style::quiet(&format!(" · {secs}s"))
    )
}

/// `a`, `a and b`, `a, b and c`.
fn and(ids: &[String]) -> String {
    match ids {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Words wrapped at `cols`.
fn wrapped(text: &str, cols: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("starts with one");
        let width = line.chars().count();
        if width == 0 {
            line.push_str(word);
        } else if width + 1 + word.chars().count() <= cols {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}

/// What failed, one command each, and each reason once. `cols` is `usize::MAX`
/// when nothing wraps it.
fn failure(kept: &[String], lost: &[Failed], cols: usize) -> String {
    let ids: Vec<String> = lost.iter().map(|f| f.id.clone()).collect();
    let network = lost.iter().all(|f| f.network);
    let head = match (kept.is_empty(), network) {
        (false, _) => format!("Installed {}. Could not install {}.", and(kept), and(&ids)),
        (true, true) => "Could not install the defaults: no network".to_owned(),
        (true, false) => format!("Could not install the defaults: {}.", ids.join(", ")),
    };
    let hang = if style::enabled() {
        2
    } else {
        "[error] ".len()
    };
    let mut out = String::new();
    for (i, line) in wrapped(&head, cols.saturating_sub(hang).max(20))
        .iter()
        .enumerate()
    {
        let lead = if i == 0 {
            format!("{} ", mark_error())
        } else {
            " ".repeat(hang)
        };
        out.push_str(&format!("{lead}{}\n", style::strong(line)));
    }
    let next = if network {
        "Run orrery again once connected, or install them yourself:"
    } else {
        "Run orrery again, or install them yourself:"
    };
    for line in wrapped(next, cols) {
        out.push_str(&line);
        out.push('\n');
    }
    for id in &ids {
        out.push_str(&format!(
            "  {}\n",
            style::command(&format!("orrery install {id}"))
        ));
    }
    let mut said: Vec<&str> = Vec::new();
    for f in lost {
        if !said.contains(&f.reason.as_str()) {
            said.push(&f.reason);
            for line in wrapped(&f.reason, cols) {
                out.push_str(&format!("{}\n", style::quiet(&line)));
            }
        }
    }
    out
}

/// `~/.orrery/config.toml`, created empty when it is not there; an existing
/// one is left as it is.
fn create_config(path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// `[ui] default = "ratatui"`, only when the user layer has no `[ui] default`.
fn set_ui_default(config: &Path) {
    let written = orrery_config::UserConfig::open(config).and_then(|user| {
        let mut user = user.tagged(orrery_config::journal::FLOW);
        if user.get_key("ui.default").is_some() {
            return Ok(());
        }
        user.set_key("ui.default", "\"ratatui\"")?;
        user.save()
    });
    if let Err(e) = written {
        Report::warning("ratatui is installed, but `[ui] default` was not written")
            .note(e.to_string())
            .eprint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gone(id: &str, reason: &str, network: bool) -> Failed {
        Failed {
            id: id.to_owned(),
            network,
            reason: reason.to_owned(),
        }
    }

    #[test]
    fn the_line_says_what_how_far_and_how_long() {
        let line = live_line(
            Job::Defaults,
            0,
            "ratatui",
            1,
            3,
            Some(InstallStep::Downloading),
            2,
            80,
        );
        assert!(
            line.contains("Installing defaults · ratatui 1 of 3 · downloading · 2s"),
            "{line}"
        );
        let slow = live_line(Job::Defaults, 0, "ratatui", 1, 3, None, 14, 80);
        let update = live_line(
            Job::Update,
            0,
            "ratatui",
            1,
            2,
            Some(InstallStep::Verifying),
            3,
            80,
        );
        assert!(
            update.contains("Updating · ratatui 1 of 2 · verifying · 3s"),
            "{update}"
        );
        assert!(slow.contains("slow connection · 14s"), "{slow}");
    }

    #[test]
    fn a_narrow_line_keeps_the_extension_the_count_and_the_time() {
        let line = live_line(
            Job::Defaults,
            0,
            "openai-compat",
            2,
            3,
            Some(InstallStep::Verifying),
            5,
            40,
        );
        assert!(line.contains("openai-compat 2/3 · 5s"), "{line}");
        assert!(!line.contains("verifying"), "{line}");
    }

    #[test]
    fn the_line_never_reaches_the_last_column() {
        // Tests run with no colour, so the text is what is printed.
        for cols in [10, 40, 59, 60, 80] {
            let line = live_line(Job::Defaults, 0, "openai-compat", 2, 3, None, 14, cols);
            assert!(line.chars().count() < cols.max(11), "{cols}: {line}");
        }
    }

    #[test]
    fn the_ring_is_two_braille_cells_and_its_gap_moves() {
        let frames: Vec<String> = (0..12).map(ring).collect();
        assert!(frames.iter().all(|f| f.chars().count() == 2));
        for pair in frames.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
        assert_eq!(ring(0), ring(12));
    }

    #[test]
    fn all_offline_says_no_network_and_each_reason_once() {
        let why = "Could not reach api.github.com for harness-v0.3.2.";
        let lost = [gone("ratatui", why, true), gone("builtin", why, true)];
        let text = failure(&[], &lost, 80);
        assert!(text.contains("Could not install the defaults: no network"));
        assert!(text.contains("once connected"));
        assert!(text.contains("orrery install ratatui"));
        assert!(text.contains("orrery install builtin"));
        assert_eq!(text.matches(why).count(), 1, "{text}");
    }

    #[test]
    fn one_failed_names_what_stayed() {
        let kept = ["ratatui".to_owned(), "builtin".to_owned()];
        let lost = [gone("openai-compat", "why", true)];
        let text = failure(&kept, &lost, 200);
        assert!(
            text.contains("Installed ratatui and builtin. Could not install openai-compat."),
            "{text}"
        );
        assert!(!text.contains("orrery install ratatui"), "{text}");
    }

    #[test]
    fn a_refusal_does_not_blame_the_network() {
        let lost = [gone("ratatui", "ratatui: the hash does not match", false)];
        let text = failure(&[], &lost, 80);
        assert!(
            !text.contains("network") && !text.contains("connected"),
            "{text}"
        );
        assert!(text.contains("the hash does not match"), "{text}");
    }

    #[test]
    fn the_failure_wraps_at_the_terminal_width() {
        let lost = [gone(
            "openai-compat",
            "Could not reach api.github.com for harness-v0.3.2.",
            true,
        )];
        let text = failure(&["ratatui".to_owned()], &lost, 40);
        assert!(text.lines().all(|l| l.chars().count() <= 40), "{text}");
    }
}
