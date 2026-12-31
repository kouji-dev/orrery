//! The desktop client's updater (decision 0163 §6): it continues the old ADE's
//! update line, so an installed old ADE takes this app as its next version with
//! no step by hand. Same feed (`latest.json` on `orrery-releases`, Tauri's
//! format), same minisign key, same install folder.
//!
//! The shell asks over `core.shell`: call `orrery.update { op: "state" | "check"
//! | "install", discard? }`; every change comes as the `update` event, `{ state: "none" |
//! "available" | "downloading" | "ready" | "failed", version?, notes?, error?, percent?, current, checked?, checkError?,
//! waiting?, rev?, sessions, service }`
//! (`percent`: how much of the download is here, 0 to 100, once the server said its size; `ready` is "restarting").
//! (`waiting`, with `ready`: the files not saved, by name; the install is held back until they are saved, or until an
//! `install` whose `discard` is this `rev`: the person said to drop these; `"all"`: whatever is unsaved now).
//! (`checked`: RFC 3339 UTC of the last finished check; `checkError`: why it failed, cleared by a good one).
//! (`sessions`: terminals still running in the local node when the offer was shown; `service`: `[updates] service`,
//! `"restart"` or `"ask"`, read from the file at each event).
//! `op: "changelog"` answers `{ current, releases: [{ tag, date, summary, commits: [{ type, scope?, msg }] }] }`,
//! newest first, from `changelog.json` on `orrery-releases` (kept 10 minutes), in every mode and build.
//! `[updates] mode` of `config-ade.toml`: `notify` checks on start and every hour
//! of wall-clock time (a failed automatic check looks again after 5, then 15 minutes), `auto` also installs what it
//! finds, `off` checks only when asked. `[updates]` (mode, channel) is read again at each check: a change applies at
//! the next one, no restart. One install runs at a time; an automatic one that waits is tried again every 5 minutes. An automatic check that finds a version, fails or cannot run says so in the log.
//!
//! Limits: only a copy the installer put there updates (Windows: `uninstall.exe`
//! beside the exe; macOS: an `.app` outside a disk image); the download is held
//! in memory to be verified (an installer is tens of MB, capped at [`MAX_SETUP`]); a
//! release fetches over https only; an automatic install of
//! one version is tried 3 times, then waits for the person; installing quits the
//! window, while the agents keep running in the node; what is typed in the moment between the last look at the unsaved
//! files and the quit is lost.

use parking_lot::Mutex;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use base64::Engine as _;
use nsh_engine::HostCall;
use orrery_app::host::{Core, Unsaved};
use orrery_config::ade::{UpdateChannel, UpdateMode, UpdateService, Updates, in_force};
use serde::Deserialize;
use serde_json::{Value, json};

/// The old ADE's updater key (`plugins.updater.pubkey` of its `tauri.conf.json`): base64 of the minisign public
/// key file. Releases are signed with its secret (`TAURI_SIGNING_PRIVATE_KEY`), held by the maintainers only.
pub const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEM1NzIxQTAyMThFNzMwRTUKUldUbE1PY1lBaHB5eGFUa3RvMW5iMXBkelhhQ1JqTVUyeXVHNG1UVGxZUW9HZXpMZUpTY3Q1dCsK";

/// Where the old ADE reads its next version: Windows from the latest release, macOS (which may lag) from a file on
/// the repository's main branch.
#[cfg(target_os = "macos")]
const STABLE: &str =
    "https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/ade-mac-latest.json";
#[cfg(not(target_os = "macos"))]
const STABLE: &str =
    "https://github.com/kouji-dev/orrery-releases/releases/latest/download/latest.json";

/// What the setup is run with: silent, as an update. It replaces the files unseen, then starts the app again.
/// (The setups of 0.30.16 and 0.30.17 showed a progress window on `/R`.)
pub const SETUP_ARGS: [&str; 2] = ["/S", "/R"];
/// The installer's uninstaller: beside the exe only in an installed copy.
pub const UNINSTALLER: &str = "uninstall.exe";
/// Automatic installs of one version stop after this many: the installer ran, yet the same version is offered.
pub const MAX_AUTO: u32 = 3;
/// Between automatic checks. An app left open all day must see a release of the same day: at 6 hours, 0.30.20
/// (out at 19:06 UTC) stayed unseen by a 0.30.18 opened at 10:17 until a restart.
pub const EVERY: Duration = Duration::from_secs(60 * 60);
/// The longest one sleep of the wait: the wait is counted on the wall clock, so time the computer slept counts.
const NAP: Duration = Duration::from_secs(5 * 60);
/// What the app and the site show as "what changed": one entry per release, newest first.
pub const CHANGELOG: &str =
    "https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/changelog.json";
/// How long a read changelog is kept before it is read again.
const CHANGELOG_KEPT: Duration = Duration::from_secs(10 * 60);
/// The most a feed may hold.
pub const MAX_FEED: u64 = 1 << 20;
/// The most an update download may hold: it is kept in memory to be verified.
pub const MAX_SETUP: u64 = 256 << 20;

const NOT_INSTALLED: &str = "this copy was not installed by the Orrery installer, so it does not update itself: \
                             install Orrery from getorrery.dev";
const NOT_SIGNED: &str = "the download is not signed by Orrery, so nothing was installed: try again later, or get \
                          Orrery from getorrery.dev";
const MOVE_TO_APPS: &str = "Move Orrery to the Applications folder to get updates.";

/// Run by `sh -c` once this app has quit: `$0` is the app, `$1` this process's pid. It waits for the pid to exit
/// (30 s at most), then opens the app.
#[cfg(any(target_os = "macos", test))]
const RELAUNCH: &str = "i=0; while kill -0 \"$1\" 2>/dev/null && [ $i -lt 150 ]; do sleep 0.2; i=$((i+1)); done; /usr/bin/open \"$0\"";

/// Why a copy that cannot update says so when checked by hand: on a Mac run from a disk image or a translocated
/// path, the person is told to move it; anything else keeps [`NOT_INSTALLED`].
pub fn not_installed_message(exe: &Path, os: &str) -> &'static str {
    let path = exe.to_string_lossy();
    if os == "macos" && (path.starts_with("/Volumes/") || path.contains("/AppTranslocation/")) {
        MOVE_TO_APPS
    } else {
        NOT_INSTALLED
    }
}

/// What a manual check says when the feed names a newer `version` with no download for this system.
pub fn lagging_message(version: &str) -> String {
    format!("No build of {version} for this system yet.")
}

/// The update feed of a channel: beta reads `latest-beta.json` beside `latest.json`, as the old ADE does.
pub fn feed(channel: UpdateChannel) -> String {
    match channel {
        UpdateChannel::Stable => STABLE.to_owned(),
        UpdateChannel::Beta => STABLE.replace("latest.json", "latest-beta.json"),
    }
}

/// The feed's key for this system (`std::env::consts`): `windows-x86_64`, `darwin-aarch64`.
pub fn platform_key(os: &str, arch: &str) -> Option<String> {
    let os = match os {
        "windows" => "windows",
        "macos" => "darwin",
        _ => return None,
    };
    Some(format!("{os}-{arch}"))
}

/// One download of the feed.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub url: String,
    /// Base64 of the `.sig` file.
    pub signature: String,
}

/// A newer version, for this system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    pub notes: Option<String>,
    pub asset: Asset,
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    platforms: HashMap<String, Asset>,
}

/// What `latest.json` says of this system against the running version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Not newer than this version.
    Current,
    /// Newer, but no download for this system yet (macOS may lag behind Windows): the version it names.
    Lagging(String),
    Offer(Offer),
}

/// What `latest.json` offers this version on this system (see [`Found`]).
///
/// # Errors
///
/// A feed or a version that does not read.
pub fn offer(manifest: &str, current: &str, key: &str) -> Result<Found, String> {
    let m: Manifest = serde_json::from_str(manifest)
        .map_err(|e| format!("the update feed does not read ({e}): try again later"))?;
    let version = m.version.trim_start_matches('v').to_owned();
    let remote = semver::Version::parse(&version)
        .map_err(|e| format!("the update feed names version `{version}` ({e}): try again later"))?;
    let here = semver::Version::parse(current)
        .map_err(|e| format!("this build's version `{current}` does not read ({e})"))?;
    if remote <= here {
        return Ok(Found::Current);
    }
    Ok(match m.platforms.get(key).cloned() {
        Some(asset) => Found::Offer(Offer {
            version,
            notes: m.notes.filter(|n| !n.trim().is_empty()),
            asset,
        }),
        None => Found::Lagging(version),
    })
}

/// Checks `data` against the minisign `signature` (base64 of the `.sig` file) and `pubkey` (base64 of the key file),
/// as Tauri's updater does (legacy, un-prehashed signatures allowed).
///
/// # Errors
///
/// Anything but a good signature by that key, said the same way.
/// Answers the signature's trusted comment (covered by the signature).
pub fn verify(data: &[u8], signature: &str, pubkey: &str) -> Result<String, String> {
    let text = |s: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(s.trim())
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
    };
    let key = text(pubkey).and_then(|t| minisign_verify::PublicKey::decode(&t).ok());
    let sig = text(signature).and_then(|t| minisign_verify::Signature::decode(&t).ok());
    match (key, sig) {
        (Some(key), Some(sig)) if key.verify(data, &sig, true).is_ok() => {
            Ok(sig.trusted_comment().to_owned())
        }
        _ => Err(NOT_SIGNED.to_owned()),
    }
}

/// The version a trusted comment's signed file name carries: Tauri's signer writes `timestamp:<t>\tfile:<name>`, and
/// the Windows setup is `Orrery_<version>_x64-setup.exe`, the Mac archive `Orrery_<version>_aarch64.app.tar.gz` (from
/// 0.30.20). `None` when the name holds none (the Mac's `Orrery.app.tar.gz` of 0.30.19 and before).
pub fn signed_version(trusted: &str) -> Option<semver::Version> {
    let name = trusted
        .split('\t')
        .find_map(|f| f.trim().strip_prefix("file:"))?;
    name.split('_')
        .find_map(|part| semver::Version::parse(part.trim_start_matches('v')).ok())
}

/// `data` as the setup of `offer`: a good signature by `pubkey`, and, when the signed file name carries a version,
/// that version is the offer's (the feed's version is not signed: an old signed setup cannot pass as a newer one).
///
/// # Errors
///
/// A bad signature ([`verify`]), or a signed version that is not the offer's.
pub fn verify_offer(data: &[u8], offer: &Offer, pubkey: &str) -> Result<(), String> {
    let trusted = verify(data, &offer.asset.signature, pubkey)?;
    // shortcut: a payload whose signed name holds no version (a Mac archive of 0.30.19 or before) is trusted on the
    // feed's version; refuse it once no such release can be offered any more.
    match signed_version(&trusted) {
        Some(v) if semver::Version::parse(&offer.version).ok().as_ref() != Some(&v) => {
            Err(format!(
                "the download is signed as version {v}, not {}, so nothing was installed: try again later, or get \
             Orrery from getorrery.dev",
                offer.version
            ))
        }
        _ => Ok(()),
    }
}

/// The saved setup `file` checked again right before it runs: the temp folder is writable by anything the person
/// runs, so the check at download time does not hold for the bytes that run now.
///
/// # Errors
///
/// The file cannot be read, or [`verify_offer`] refuses it.
pub fn verify_saved(file: &Path, offer: &Offer, pubkey: &str) -> Result<(), String> {
    let body = std::fs::read(file).map_err(|e| {
        format!(
            "could not read the downloaded update {} ({e}): check again to download it anew",
            file.display()
        )
    })?;
    verify_offer(&body, offer, pubkey)
}

/// What an update replaces, when the installer put this exe there: on Windows its folder (`uninstall.exe` beside
/// it), on macOS its `.app` (not on a disk image, not a translocated copy). A build never updates itself.
pub fn install_target(exe: &Path, os: &str, is_file: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    match os {
        "windows" => {
            let dir = exe.parent()?;
            is_file(&dir.join(UNINSTALLER)).then(|| dir.to_path_buf())
        }
        "macos" => {
            let macos = exe.parent()?;
            let contents = macos.parent()?;
            let app = contents.parent()?;
            let path = app.to_string_lossy();
            let bundled = macos.file_name()? == "MacOS"
                && contents.file_name()? == "Contents"
                && app.extension()? == "app";
            (bundled && !path.starts_with("/Volumes/") && !path.contains("/AppTranslocation/"))
                .then(|| app.to_path_buf())
        }
        _ => None,
    }
}

/// May an automatic install of `version` go ahead, given the record (`<version> <count>`)?
pub fn auto_allowed(record: &str, version: &str) -> bool {
    !matches!(parse_record(record), Some((v, n)) if v == version && n >= MAX_AUTO)
}

/// The record after one more automatic install of `version`.
pub fn next_record(record: &str, version: &str) -> String {
    let n = match parse_record(record) {
        Some((v, n)) if v == version => n + 1,
        _ => 1,
    };
    format!("{version} {n}")
}

fn parse_record(record: &str) -> Option<(&str, u32)> {
    let (v, n) = record.trim().split_once(' ')?;
    Some((v, n.parse().ok()?))
}

#[derive(Clone, Debug, Default)]
enum State {
    #[default]
    None,
    Available(Offer),
    /// How much is here, in percent: `None` until the server says the size.
    Downloading(Offer, Option<u8>),
    /// Its setup is about to run, or waits for these files.
    Ready(Offer, PathBuf, Option<Unsaved>),
    Failed(String),
}

/// Who installs.
#[derive(Clone, Copy)]
enum Ask {
    Auto,
    /// The person; `discard`: they said to drop what was unsaved up to this `rev`.
    Press {
        discard: Option<u64>,
    },
}

fn event(state: &State) -> Value {
    match state {
        State::None => json!({ "state": "none" }),
        State::Available(o) => {
            json!({ "state": "available", "version": o.version, "notes": o.notes })
        }
        State::Downloading(o, percent) => {
            json!({ "state": "downloading", "version": o.version, "percent": percent })
        }
        State::Ready(o, _, waiting) => {
            let mut e = json!({ "state": "ready", "version": o.version, "notes": o.notes });
            if let Some(u) = waiting {
                e["waiting"] = json!(u.names);
                e["rev"] = json!(u.rev);
            }
            e
        }
        State::Failed(e) => json!({ "state": "failed", "error": e }),
    }
}

/// What every state reply and event carries beside the state: when the last check finished and why it failed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub at: Option<String>,
    pub error: Option<String>,
}

impl Checked {
    /// Records a finished check at `at` (RFC 3339): a good one clears the error.
    pub fn record(&mut self, result: Result<(), String>, at: String) {
        self.at = Some(at);
        self.error = result.err();
    }

    /// `state` with `current`, `checked?` and `checkError?` added.
    pub fn stamp(&self, mut state: Value) -> Value {
        state["current"] = json!(env!("CARGO_PKG_VERSION"));
        if let Some(at) = &self.at {
            state["checked"] = json!(at);
        }
        if let Some(e) = &self.error {
            state["checkError"] = json!(e);
        }
        state
    }
}

/// How long is still to wait of `wait` begun at `since`, by the wall clock at `now`: `None` once it is over. A clock
/// set back counts as no time gone.
pub fn left(since: SystemTime, now: SystemTime, wait: Duration) -> Option<Duration> {
    let gone = now.duration_since(since).unwrap_or_default();
    wait.checked_sub(gone).filter(|d| !d.is_zero())
}

/// How long the automatic check waits after `failures` failed in a row: 5 minutes, then 15, then the usual hour.
pub fn next_wait(failures: u32) -> Duration {
    match failures {
        1 => Duration::from_secs(5 * 60),
        2 => Duration::from_secs(15 * 60),
        _ => EVERY,
    }
}

/// `secs` since the Unix epoch as RFC 3339 UTC, `2026-12-08T10:00:00Z`.
pub fn rfc3339(secs: u64) -> String {
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

fn now() -> String {
    rfc3339(
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    )
}

/// `changelog.json` as the app shows it: `[{ tag, date, summary, commits: [{ type, scope?, msg }] }]`, in the
/// file's order (newest first). A missing field reads empty (`type`: `fix`), an entry with no tag and a commit with
/// no message are left out; the file may be the list or `{ "releases": [...] }`.
///
/// # Errors
///
/// Text that is not JSON, or JSON with no list of releases.
pub fn parse_changelog(text: &str) -> Result<Vec<Value>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("it does not read: {e}"))?;
    let list = v
        .as_array()
        .or_else(|| v["releases"].as_array())
        .ok_or("it holds no list of releases")?;
    let str_of = |v: &Value, k: &str| v[k].as_str().map(str::trim).unwrap_or_default().to_owned();
    Ok(list
        .iter()
        .filter(|r| !str_of(r, "tag").is_empty())
        .map(|r| {
            let commits: Vec<Value> = r["commits"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| !str_of(c, "msg").is_empty())
                .map(|c| {
                    let mut out = json!({
                        "type": Some(str_of(c, "type")).filter(|t| !t.is_empty()).unwrap_or_else(|| "fix".into()),
                        "msg": str_of(c, "msg"),
                    });
                    if let Some(scope) = Some(str_of(c, "scope")).filter(|s| !s.is_empty()) {
                        out["scope"] = json!(scope);
                    }
                    out
                })
                .collect();
            json!({ "tag": str_of(r, "tag"), "date": str_of(r, "date"), "summary": str_of(r, "summary"), "commits": commits })
        })
        .collect())
}

/// Reads the changelog at `url` (`serve` passes [`CHANGELOG`]; a test passes its own) into the `changelog` reply.
///
/// # Errors
///
/// The file unreachable, refused, too large or unreadable, said with what to do.
pub fn changelog(rt: &tokio::runtime::Handle, url: &str) -> Result<Value, String> {
    let releases = fetch_bytes(rt, url, MAX_FEED, &|_, _| {})
        .map_err(|f| f.cause())
        .and_then(|body| parse_changelog(&String::from_utf8_lossy(&body)))
        .map_err(|why| {
            format!(
                "could not read the changelog ({why}): check the network, or open \
                 https://github.com/kouji-dev/orrery-releases/releases"
            )
        })?;
    Ok(json!({ "current": env!("CARGO_PKG_VERSION"), "releases": releases }))
}

#[derive(Clone)]
struct Updater {
    core: Core,
    state: Arc<Mutex<State>>,
    checked: Arc<Mutex<Checked>>,
    /// Automatic checks failed in a row; a manual check starts again from 0.
    failures: Arc<Mutex<u32>>,
    log: Arc<Mutex<Option<(Instant, Value)>>>,
    /// The feed of a channel ([`feed`]; a test's own server).
    feed: Arc<dyn Fn(UpdateChannel) -> String + Send + Sync>,
    /// Held while one install runs: a second click, or the automatic install racing one, returns at once.
    installing: Arc<AtomicBool>,
    key: Option<String>,
    target: Option<PathBuf>,
    /// Why this copy does not update itself (see [`not_installed_message`]).
    not_installed: &'static str,
    /// Terminals running in the node when the offer was last shown.
    sessions: Arc<Mutex<u64>>,
}

/// Serves `orrery.update` on the shell's channel and checks on start and every [`EVERY`], skipping a check while
/// `[updates] mode = "off"` (read again at each check). Call before the window runs.
pub fn serve(core: &Core) {
    let exe = std::env::current_exe().ok();
    let u = Updater {
        core: core.clone(),
        state: Arc::default(),
        checked: Arc::default(),
        failures: Arc::default(),
        log: Arc::default(),
        feed: Arc::new(feed),
        installing: Arc::default(),
        key: platform_key(std::env::consts::OS, std::env::consts::ARCH),
        not_installed: exe.as_deref().map_or(NOT_INSTALLED, |e| {
            not_installed_message(e, std::env::consts::OS)
        }),
        target: exe.and_then(|e| install_target(&e, std::env::consts::OS, Path::is_file)),
        sessions: Arc::default(),
    };
    let served = u.clone();
    core.shell.handle("orrery.update", move |call: HostCall| {
        let u = served.clone();
        let op = call.data()["op"].as_str().unwrap_or("state").to_owned();
        match op.as_str() {
            "state" => {
                let mut e = u.event();
                if let Some(notes) = installed_notes(env!("CARGO_PKG_VERSION")) {
                    e["installed"] = notes;
                }
                call.resolve(e)
            }
            "changelog" => {
                std::thread::spawn(move || match u.changelog() {
                    Ok(v) => call.resolve(v),
                    Err(why) => call.reject(why),
                });
            }
            "check" | "install" => {
                std::thread::spawn(move || {
                    if op == "check" {
                        u.check(true);
                    } else {
                        let discard = &call.data()["discard"];
                        let all = (discard == "all").then_some(u64::MAX);
                        u.install(Ask::Press {
                            discard: all.or(discard.as_u64()),
                        });
                    }
                    call.resolve(u.event());
                });
            }
            other => call.reject(format!(
                "orrery.update: no op `{other}`: use state, check, install or changelog"
            )),
        }
    });
    if u.target.is_none() {
        orrery_app::log::warn(
            "update",
            &format!("no automatic check: {}", u.not_installed),
        );
    } else {
        std::thread::spawn(move || {
            let mut off = false;
            loop {
                u.auto_check(&mut off);
                let wait = next_wait(*u.failures.lock());
                let since = SystemTime::now();
                while let Some(rest) = left(since, SystemTime::now(), wait) {
                    std::thread::sleep(rest.min(NAP));
                    u.install_waiting();
                }
            }
        });
    }
}

impl Updater {
    fn event(&self) -> Value {
        let mut state = event(&self.state.lock());
        state["sessions"] = json!(*self.sessions.lock());
        state["service"] = json!(self.service());
        self.checked.lock().stamp(state)
    }

    /// `[updates]` as the file says now, so a changed setting applies at the next check with no restart; while the
    /// file cannot be read, or has a slip in `[updates]`, nothing is checked or restarted by itself ([`in_force`]).
    fn updates(&self) -> Updates {
        in_force(Some(&self.core.workspace)).config.updates
    }

    /// `[updates] service` as the file says now.
    fn service(&self) -> UpdateService {
        self.updates().service.unwrap_or_default()
    }

    /// One automatic check with `[updates]` read now: skipped while the mode is off, said once in the log until
    /// the mode changes (`off` keeps whether it was said).
    fn auto_check(&self, off: &mut bool) {
        let updates = self.updates();
        if updates.mode.unwrap_or_default() == UpdateMode::Off {
            if !std::mem::replace(off, true) {
                orrery_app::log::info(
                    "update",
                    "no automatic check: `[updates] mode = \"off\"` in config-ade.toml, or the file cannot be read or has a key that Orrery does not know (Settings, Updates, Check now still looks)",
                );
            }
            return;
        }
        *off = false;
        self.check_with(&updates, false);
    }

    /// The terminals whose program still runs in the local node: what an update continues. 0 when no node answers.
    fn running_sessions(&self) -> u64 {
        let Some(node) = self.core.node.lock().clone() else {
            return 0;
        };
        let reply = self.core.rt.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(5),
                node.request(json!({ "t": "terminal.list" })),
            )
            .await
        });
        match reply {
            Ok(Ok(reply)) => running_in(&reply),
            _ => 0,
        }
    }

    fn set(&self, state: State) {
        if let State::Failed(why) = &state {
            orrery_app::log::warn("update", why);
        }
        *self.state.lock() = state;
        self.send();
    }

    fn send(&self) {
        let _ = self.core.shell.send("update", self.event());
    }

    /// The changelog, read again once it is older than [`CHANGELOG_KEPT`].
    fn changelog(&self) -> Result<Value, String> {
        if let Some((at, v)) = &*self.log.lock()
            && at.elapsed() < CHANGELOG_KEPT
        {
            return Ok(v.clone());
        }
        let v = changelog(&self.core.rt, CHANGELOG)?;
        *self.log.lock() = Some((Instant::now(), v.clone()));
        Ok(v)
    }

    fn check(&self, asked: bool) {
        self.check_with(&self.updates(), asked);
    }

    fn check_with(&self, updates: &Updates, asked: bool) {
        // One that waits for a save can wait for days: what is out by then is still looked for.
        let waiting = match &*self.state.lock() {
            State::Downloading(..) | State::Ready(_, _, None) => return,
            State::Ready(offer, _, Some(_)) => Some(offer.version.clone()),
            _ => None,
        };
        let (Some(_), Some(key)) = (&self.target, &self.key) else {
            if asked {
                self.set(State::Failed(self.not_installed.to_owned()));
            }
            return;
        };
        let feed = (self.feed)(updates.channel.unwrap_or_default());
        let found = find(&self.core.rt, &feed, env!("CARGO_PKG_VERSION"), key);
        {
            let mut failures = self.failures.lock();
            *failures = if asked || found.is_ok() {
                0
            } else {
                *failures + 1
            };
        }
        // A manual check that finds a version with no build for this system says so under the Updates row
        // (`checkError`): nothing failed, so the chip stays as it is.
        let said = match &found {
            Ok(Found::Lagging(version)) if asked => Err(lagging_message(version)),
            other => other.as_ref().map(drop).map_err(Clone::clone),
        };
        self.checked.lock().record(said, now());
        if let Some(held) = waiting {
            match found {
                Ok(Found::Offer(offer)) if newer(&offer.version, &held) => self.renew(offer),
                Err(why) => orrery_app::log::warn("update", &format!("the check failed: {why}")),
                _ => {}
            }
            return self.send();
        }
        match found {
            Ok(Found::Current) => self.set(State::None),
            Ok(Found::Lagging(version)) => {
                orrery_app::log::info("update", &lagging_message(&version));
                self.set(State::None)
            }
            Ok(Found::Offer(offer)) => {
                orrery_app::log::info(
                    "update",
                    &format!(
                        "version {} is out (this is {}): the top bar offers it",
                        offer.version,
                        env!("CARGO_PKG_VERSION")
                    ),
                );
                *self.sessions.lock() = self.running_sessions();
                self.set(State::Available(offer.clone()));
                if updates.mode.unwrap_or_default() == UpdateMode::Auto
                    && self.auto_turn(&offer.version)
                {
                    self.install(Ask::Auto);
                }
            }
            Err(why) if asked => self.set(State::Failed(why)),
            // The state stays (an offer found before still stands); `checkError` says why, and the retry comes sooner.
            Err(why) => {
                orrery_app::log::warn("update", &format!("the automatic check failed: {why}"));
                self.send();
            }
        }
    }

    /// A newer `offer` while a download waits for a save: fetched with nothing shown, and that one stays until it is here.
    fn renew(&self, offer: Offer) {
        match fetch(&self.core.rt, &offer, PUBKEY, &scratch(), &|_, _| {}) {
            Ok(file) => self.replace_waiting(offer, file),
            Err(why) => {
                orrery_app::log::warn("update", &why);
                self.checked.lock().record(Err(why), now());
            }
        }
    }

    /// The waiting download is this one now; nothing changes when none waits any more (it installs).
    fn replace_waiting(&self, offer: Offer, file: PathBuf) {
        if let State::Ready(o, f, Some(_)) = &mut *self.state.lock() {
            (*o, *f) = (offer, file);
        }
    }

    /// Counts an automatic install of `version`, or refuses past [`MAX_AUTO`].
    fn auto_turn(&self, version: &str) -> bool {
        let file = scratch().join("auto.txt");
        let record = std::fs::read_to_string(&file).unwrap_or_default();
        if !auto_allowed(&record, version) {
            return false;
        }
        let _ = std::fs::create_dir_all(scratch());
        let _ = std::fs::write(&file, next_record(&record, version));
        true
    }

    /// The install that waits for a save, tried again while `[updates] mode = "auto"`: the version was counted already
    /// ([`Self::auto_turn`]).
    fn install_waiting(&self) {
        let waits = matches!(*self.state.lock(), State::Ready(_, _, Some(_)));
        if waits && self.updates().mode.unwrap_or_default() == UpdateMode::Auto {
            self.install(Ask::Auto);
        }
    }

    fn install(&self, ask: Ask) {
        if self.installing.swap(true, Ordering::AcqRel) {
            return;
        }
        // Once the setup runs the app is quitting: the gate stays shut so nothing starts a second one.
        if !self.install_held(ask) {
            self.installing.store(false, Ordering::Release);
        }
    }

    /// The unsaved files the install waits for; `None`: it goes on. With a shell that never said what is unsaved, only
    /// the automatic one waits.
    fn held_back(&self, ask: Ask) -> Option<Unsaved> {
        let said = self.core.shared.lock().unsaved.clone();
        match (said, ask) {
            (None, Ask::Auto) => Some(Unsaved::default()),
            (None, Ask::Press { .. }) => None,
            (Some(u), Ask::Press { discard: Some(rev) }) if u.rev <= rev => None,
            (Some(u), _) => (!u.names.is_empty()).then_some(u),
        }
    }

    /// Whether the downloaded `offer` may install now ([`Self::held_back`]), said to the window either way.
    fn ready(&self, offer: &Offer, file: &Path, ask: Ask) -> bool {
        let waiting = self.held_back(ask);
        let goes_on = waiting.is_none();
        self.set(State::Ready(offer.clone(), file.to_owned(), waiting));
        goes_on
    }

    /// [`Self::install`] with the gate held: whether the setup was started.
    fn install_held(&self, ask: Ask) -> bool {
        let current = self.state.lock().clone();
        let (offer, file) = match current {
            State::Available(offer) => match self.download(&offer) {
                Ok(file) => (offer, file),
                Err(why) => return self.fail(why),
            },
            // The download is still there: a temp folder cleaned since then means fetching it again.
            State::Ready(offer, file, _) if file.is_file() => (offer, file),
            State::Ready(offer, ..) => match self.download(&offer) {
                Ok(file) => (offer, file),
                Err(why) => return self.fail(why),
            },
            State::Failed(_) | State::None => {
                self.check(true);
                return matches!(*self.state.lock(), State::Available(_)) && self.install_held(ask);
            }
            State::Downloading(..) => return false,
        };
        let Some(target) = &self.target else {
            return self.fail(NOT_INSTALLED.to_owned());
        };
        if !self.ready(&offer, &file, ask) {
            return false;
        }
        // shortcut: the file can still change between this read and the setup starting (same user only), until it is
        // run from a folder only this process can write.
        if let Err(why) = verify_saved(&file, &offer, PUBKEY) {
            let _ = std::fs::remove_file(&file);
            return self.fail(why);
        }
        // Again: reading the file took a moment, and the person types on.
        if !self.ready(&offer, &file, ask) {
            return false;
        }
        // What the new version says of itself, for its What's new: read once by it, then deleted.
        let _ = std::fs::write(
            scratch().join("installed.json"),
            json!({ "version": offer.version, "notes": offer.notes }).to_string(),
        );
        match apply(&file, target) {
            Ok(()) => {
                self.quit();
                true
            }
            Err(why) => self.fail(format!("version {} did not install: {why}", offer.version)),
        }
    }

    /// [`State::Failed`] with `why`: no setup started.
    fn fail(&self, why: String) -> bool {
        self.set(State::Failed(why));
        false
    }

    fn download(&self, offer: &Offer) -> Result<PathBuf, String> {
        self.set(State::Downloading(offer.clone(), None));
        // One event per percent, at most: the window draws each.
        let said = std::cell::Cell::new(None);
        let progress = |got: u64, of: Option<u64>| {
            let percent = of.filter(|n| *n > 0).map(|n| (got.min(n) * 100 / n) as u8);
            if percent.is_some() && percent != said.replace(percent) {
                self.set(State::Downloading(offer.clone(), percent));
            }
        };
        fetch(&self.core.rt, offer, PUBKEY, &scratch(), &progress)
    }

    /// Asks the window to close as the person's quit does; a window that does not (macOS) is ended after a while.
    fn quit(&self) {
        self.core.shared.lock().quit = true;
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(10));
            orrery_app::agent_ask::end();
            std::process::exit(0);
        });
    }
}

/// Whether `version` is a later one than `than`.
fn newer(version: &str, than: &str) -> bool {
    semver::Version::parse(version).ok() > semver::Version::parse(than).ok()
}

/// Reads `feed` and says what it offers `running` on `platform` (see [`offer`]). `serve` passes the embedded https
/// feed; a test passes its own.
///
/// # Errors
///
/// The feed unreachable, refused, too large or unreadable, each said with what to do.
pub fn find(
    rt: &tokio::runtime::Handle,
    feed: &str,
    running: &str,
    platform: &str,
) -> Result<Found, String> {
    let body = get(rt, feed, MAX_FEED, &|_, _| {})?;
    offer(&String::from_utf8_lossy(&body), running, platform)
}

/// Downloads `offer`, checks it against `pubkey`, and only then saves it in `into`. `serve` passes [`PUBKEY`]; a test
/// passes a key of its own. `progress` hears the bytes here and the size the server said, as each part comes.
///
/// # Errors
///
/// The download failed or is too large, the signature is not `pubkey`'s, or the file could not be saved.
pub fn fetch(
    rt: &tokio::runtime::Handle,
    offer: &Offer,
    pubkey: &str,
    into: &Path,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<PathBuf, String> {
    let body = get(rt, &offer.asset.url, MAX_SETUP, progress)?;
    verify_offer(&body, offer, pubkey)?;
    let name = if cfg!(target_os = "macos") {
        format!("Orrery_{}.app.tar.gz", offer.version)
    } else {
        format!("Orrery_{}_setup.exe", offer.version)
    };
    let file = into.join(name);
    std::fs::create_dir_all(into)
        .and_then(|()| std::fs::write(&file, &body))
        .map_err(|e| {
            format!(
                "could not save the update in {} ({e}): free some space, then try again",
                into.display()
            )
        })?;
    Ok(file)
}

/// Why a GET failed.
enum Fail {
    Offline(reqwest::Error),
    Status(reqwest::StatusCode),
    TooBig(u64),
}

impl Fail {
    /// The cause alone, for a message that says its own fix.
    fn cause(&self) -> String {
        match self {
            Self::Offline(e) => format!("no connection: {e}"),
            Self::Status(s) => format!("the server answered {s}"),
            Self::TooBig(cap) => format!("larger than {} MB", cap >> 20),
        }
    }
}

/// One GET of at most `cap` bytes, said as an update's failure.
fn get(
    rt: &tokio::runtime::Handle,
    url: &str,
    cap: u64,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<Vec<u8>, String> {
    fetch_bytes(rt, url, cap, progress).map_err(|f| match f {
        Fail::Offline(e) => {
            format!("could not reach the update server ({e}): check the connection, then check again")
        }
        Fail::Status(status) => format!("the update server answered {status} for {url}: try again later"),
        Fail::TooBig(cap) => format!(
            "{url} is larger than an update can be ({} MB): try again later, or get Orrery from getorrery.dev",
            cap >> 20
        ),
    })
}

/// One GET of at most `cap` bytes. Https only outside tests, so a release never fetches over plain http.
fn fetch_bytes(
    rt: &tokio::runtime::Handle,
    url: &str,
    cap: u64,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<Vec<u8>, Fail> {
    static CRYPTO: std::sync::Once = std::sync::Once::new();
    // The workspace's one provider (as `orrery-harness`'s `net.rs`): failing means another crate installed it.
    CRYPTO.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    let offline = Fail::Offline;
    let too_big = || Fail::TooBig(cap);
    let client = reqwest::Client::builder()
        .https_only(!cfg!(test))
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(15 * 60))
        .user_agent(concat!("orrery-desktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(offline)?;
    rt.block_on(async {
        let mut response = client.get(url).send().await.map_err(offline)?;
        let status = response.status();
        if !status.is_success() {
            return Err(Fail::Status(status));
        }
        let size = response.content_length();
        if size.is_some_and(|n| n > cap) {
            return Err(too_big());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(offline)? {
            body.extend_from_slice(&chunk);
            if body.len() as u64 > cap {
                return Err(too_big());
            }
            progress(body.len() as u64, size);
        }
        Ok(body)
    })
}

/// The notes the last version left for this one (`installed.json`), once: the file goes as it is read. Nothing
/// when it names another version (an install that failed, a version skipped).
fn installed_notes(running: &str) -> Option<Value> {
    let file = scratch().join("installed.json");
    let left: Value = serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()?;
    if left["version"].as_str() != Some(running) {
        return None;
    }
    let _ = std::fs::remove_file(&file);
    Some(left)
}

/// How many terminals of a `terminal.list` reply still run (no `exit`): the same count the app's node reads.
fn running_in(list: &Value) -> u64 {
    list["terminals"].as_array().map_or(0, |t| {
        t.iter().filter(|t| t["exit"].is_null()).count() as u64
    })
}

/// Where downloads and the automatic-install record go.
fn scratch() -> PathBuf {
    std::env::temp_dir().join("orrery-desktop-update")
}

/// Runs the verified setup as an update (`/R`), unseen: it replaces the files, then starts the
/// app again.
#[cfg(windows)]
fn apply(setup: &Path, _dir: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt as _;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let run = |flags| {
        std::process::Command::new(setup)
            .args(SETUP_ARGS)
            .creation_flags(flags)
            .spawn()
    };
    // Out of any job this app is in, so the setup outlives the quit; a job that refuses breakaway still lets it run.
    run(DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB)
        .or_else(|_| run(DETACHED_PROCESS))
        .map(drop)
        .map_err(|e| {
            format!(
                "the installer would not start ({e}): run {} by hand",
                setup.display()
            )
        })
}

/// Swaps the `.app` for the one in the archive (the old one back on a failure), then opens it once this app has quit.
#[cfg(target_os = "macos")]
fn apply(archive: &Path, app: &Path) -> Result<(), String> {
    use std::process::Command;
    let parent = app.parent().ok_or("the app has no folder")?;
    let staging = parent.join(format!(".Orrery.update-{}", std::process::id()));
    let backup = parent.join(format!(".Orrery.old-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    let denied = |e: std::io::Error| {
        format!(
            "{e}: this account cannot change {} (installed by another user?): get Orrery from getorrery.dev",
            parent.display()
        )
    };
    std::fs::create_dir(&staging).map_err(denied)?;
    let result = (|| {
        let ok = Command::new("/usr/bin/tar")
            .arg("-xzf")
            .arg(archive)
            .arg("-C")
            .arg(&staging)
            .status()
            .map_err(|e| e.to_string())?
            .success();
        let new = std::fs::read_dir(&staging)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "app"))
            .filter(|_| ok)
            .ok_or("the update archive holds no app: try again later")?;
        std::fs::rename(app, &backup).map_err(denied)?;
        if let Err(e) = std::fs::rename(&new, app) {
            let _ = std::fs::rename(&backup, app);
            return Err(denied(e));
        }
        let _ = std::fs::remove_dir_all(&backup);
        // A new mtime makes LaunchServices read the new bundle, as Tauri's updater does.
        let _ = Command::new("/usr/bin/touch").arg(app).status();
        // This process is the one that quits: the relaunch waits for its pid, not a guessed delay.
        Command::new("/bin/sh")
            .args(["-c", RELAUNCH])
            .arg(app)
            .arg(std::process::id().to_string())
            .spawn()
            .map(drop)
            .map_err(|e| format!("installed, but could not reopen ({e}): open Orrery again"))
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

#[cfg(not(any(windows, target_os = "macos")))]
fn apply(_: &Path, _: &Path) -> Result<(), String> {
    Err("the desktop app updates on Windows and macOS only".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_config::ade::AdeConfig;

    const LATEST: &str = r#"{"version":"0.31.0","notes":"x","platforms":{"windows-x86_64":{"url":"https://example.com/a.exe","signature":"c2ln"}}}"#;

    #[test]
    fn service_is_restart_unless_the_file_says_ask_and_anything_else_is_refused() {
        let unset = AdeConfig::parse("", "t").unwrap().updates.service;
        assert_eq!(unset.unwrap_or_default(), UpdateService::Restart);
        let ask = AdeConfig::parse("[updates]\nservice = \"ask\"\n", "t").unwrap();
        assert_eq!(ask.updates.service, Some(UpdateService::Ask));
        assert!(AdeConfig::parse("[updates]\nservice = \"now\"\n", "t").is_err());
        // The state carries the word the file uses.
        assert_eq!(json!(UpdateService::Ask), "ask");
    }

    #[test]
    fn a_copy_run_from_a_disk_image_or_a_translocated_path_on_a_mac_is_told_to_move() {
        let image = Path::new("/Volumes/Orrery/Orrery.app/Contents/MacOS/orrery-desktop");
        let moved = Path::new(
            "/private/var/folders/ab/AppTranslocation/0F2/d/Orrery.app/Contents/MacOS/orrery-desktop",
        );
        let installed = Path::new("/Applications/Orrery.app/Contents/MacOS/orrery-desktop");
        assert_eq!(not_installed_message(image, "macos"), MOVE_TO_APPS);
        assert_eq!(not_installed_message(moved, "macos"), MOVE_TO_APPS);
        assert_eq!(not_installed_message(installed, "macos"), NOT_INSTALLED);
        // Windows keeps its text, whatever the path.
        assert_eq!(
            not_installed_message(Path::new("D:/Orrery/orrery-desktop.exe"), "windows"),
            NOT_INSTALLED
        );
    }

    #[test]
    fn a_newer_feed_with_no_build_for_this_system_is_lagging_not_current() {
        assert_eq!(
            offer(LATEST, "0.30.15", "darwin-aarch64").unwrap(),
            Found::Lagging("0.31.0".to_owned())
        );
        assert!(
            matches!(offer(LATEST, "0.30.15", "windows-x86_64").unwrap(), Found::Offer(o) if o.version == "0.31.0")
        );
        assert_eq!(
            offer(LATEST, "0.31.0", "darwin-aarch64").unwrap(),
            Found::Current
        );
        assert_eq!(
            lagging_message("0.31.0"),
            "No build of 0.31.0 for this system yet."
        );
    }

    /// The shape `latest.json` had for 0.30.20 (a skipped 0.30.19, both systems, `pub_date`).
    const FEED_0_30_20: &str = r#"{"version":"0.30.20","notes":"- A view's button shows its state.","pub_date":"2026-12-18T19:06:43.276Z","platforms":{"windows-x86_64":{"signature":"c2ln","url":"https://github.com/kouji-dev/orrery-releases/releases/download/v0.30.20/Orrery_0.30.20_x64-setup.exe"},"darwin-aarch64":{"signature":"c2ln","url":"https://github.com/kouji-dev/orrery-releases/releases/download/v0.30.20/Orrery_0.30.20_aarch64.app.tar.gz"}}}"#;

    #[test]
    fn a_newer_version_in_the_feed_becomes_the_available_state_the_card_shows() {
        for key in ["windows-x86_64", "darwin-aarch64"] {
            let Found::Offer(o) = offer(FEED_0_30_20, "0.30.18", key).unwrap() else {
                panic!("0.30.20 is newer than 0.30.18 on {key}");
            };
            let e = Checked::default().stamp(event(&State::Available(o)));
            assert_eq!(e["state"], "available");
            assert_eq!(e["version"], "0.30.20");
            assert_eq!(e["notes"], "- A view's button shows its state.");
            assert_eq!(e["current"], env!("CARGO_PKG_VERSION"));
        }
        assert_eq!(
            offer(FEED_0_30_20, "0.30.20", "windows-x86_64").unwrap(),
            Found::Current
        );
    }

    #[test]
    fn the_relaunch_waits_for_the_old_pid_for_30_seconds_then_opens_the_app() {
        assert!(RELAUNCH.contains("kill -0 \"$1\""));
        assert!(RELAUNCH.contains("-lt 150"), "150 checks of 0.2 s are 30 s");
        assert!(RELAUNCH.ends_with("/usr/bin/open \"$0\""));
        assert!(!RELAUNCH.contains("sleep 2;"));
    }

    #[test]
    fn sessions_are_the_terminals_whose_program_still_runs() {
        let list = json!({ "terminals": [{ "exit": null }, { "exit": 0 }, { "exit": null }] });
        assert_eq!(running_in(&list), 2);
        assert_eq!(running_in(&json!({})), 0);
    }

    /// A feed server on localhost: `/stable.json` and `/beta.json` answer `feed` (`BASE` replaced by its address),
    /// `/setup.exe` answers after `slow`. Answers the address and every path asked, in order.
    fn server(feed: &str, slow: Duration) -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead as _, BufReader, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let feed = feed.replace("BASE", &base);
        let asked = Arc::<Mutex<Vec<String>>>::default();
        let seen = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (feed, seen) = (feed.clone(), seen.clone());
                std::thread::spawn(move || {
                    let mut lines = BufReader::new(&stream).lines();
                    let first = lines.next().and_then(Result::ok).unwrap_or_default();
                    for line in lines.by_ref() {
                        if line.map_or(true, |l| l.is_empty()) {
                            break;
                        }
                    }
                    let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
                    seen.lock().push(path.clone());
                    let body = if path == "/setup.exe" {
                        std::thread::sleep(slow);
                        "setup bytes".to_owned()
                    } else {
                        feed
                    };
                    let _ = (&stream).write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .as_bytes(),
                    );
                });
            }
        });
        (base, asked)
    }

    /// An installed-looking updater over `workspace` (trusted in this process) whose feeds are `base`'s.
    fn updater(rt: &tokio::runtime::Runtime, workspace: &Path, base: String) -> Updater {
        orrery_config::ade::trust_in_process(workspace);
        Updater {
            core: Core::new(rt.handle().clone(), workspace.to_path_buf()),
            state: Arc::default(),
            checked: Arc::default(),
            failures: Arc::default(),
            log: Arc::default(),
            feed: Arc::new(move |c| {
                let name = if c == UpdateChannel::Beta {
                    "beta"
                } else {
                    "stable"
                };
                format!("{base}/{name}.json")
            }),
            installing: Arc::default(),
            key: Some("windows-x86_64".to_owned()),
            target: Some(workspace.to_path_buf()),
            not_installed: NOT_INSTALLED,
            sessions: Arc::default(),
        }
    }

    fn workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orrery-update-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".orrery")).unwrap();
        dir
    }

    fn write_updates(workspace: &Path, updates: &str) {
        std::fs::write(
            orrery_config::ade::workspace_path(workspace),
            format!("[updates]\n{updates}\n"),
        )
        .unwrap();
    }

    const NEWER: &str = r#"{"version":"99.0.0","platforms":{"windows-x86_64":{"url":"BASE/setup.exe","signature":"c2ln"}}}"#;

    #[test]
    fn a_mode_turned_on_after_start_applies_at_the_next_check_with_no_restart() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ws = workspace("mode");
        let (base, asked) = server(NEWER, Duration::ZERO);
        let u = updater(&rt, &ws, base);
        let mut off = false;
        write_updates(&ws, "mode = \"off\"");
        u.auto_check(&mut off);
        assert!(off, "the skip is said once");
        assert!(asked.lock().is_empty(), "no check while off");
        assert!(matches!(*u.state.lock(), State::None));

        write_updates(&ws, "mode = \"notify\"");
        u.auto_check(&mut off);
        assert!(!off);
        assert_eq!(*asked.lock(), ["/stable.json"]);
        assert!(matches!(&*u.state.lock(), State::Available(o) if o.version == "99.0.0"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn a_file_that_cannot_be_read_checks_and_restarts_nothing() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ws = workspace("broken");
        let (base, asked) = server(NEWER, Duration::ZERO);
        let u = updater(&rt, &ws, base);
        // Bad TOML, a wrong value, and a key with a slip in it.
        for text in ["mode = ", "mode = \"never\"", "moed = \"off\""] {
            write_updates(&ws, text);
            u.auto_check(&mut false);
            assert!(asked.lock().is_empty(), "{text}: it may have said off");
            assert_eq!(u.service(), UpdateService::Ask, "{text}");
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn a_channel_changed_after_start_asks_the_other_feed_at_the_next_check() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ws = workspace("channel");
        let (base, asked) = server(NEWER, Duration::ZERO);
        let u = updater(&rt, &ws, base);
        let mut off = false;
        write_updates(&ws, "mode = \"notify\"\nchannel = \"stable\"");
        u.auto_check(&mut off);
        *u.state.lock() = State::None;
        write_updates(&ws, "mode = \"notify\"\nchannel = \"beta\"");
        u.auto_check(&mut off);
        assert_eq!(*asked.lock(), ["/stable.json", "/beta.json"]);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn two_installs_at_once_download_once() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ws = workspace("install");
        // The feed offers nothing newer: a late second install that checks again downloads nothing either.
        let current = r#"{"version":"0.0.1","platforms":{}}"#;
        let (base, asked) = server(current, Duration::from_millis(500));
        let u = updater(&rt, &ws, base.clone());
        *u.state.lock() = State::Available(Offer {
            version: "99.0.0".to_owned(),
            notes: None,
            asset: Asset {
                url: format!("{base}/setup.exe"),
                signature: "c2ln".to_owned(),
            },
        });
        let go = Arc::new(std::sync::Barrier::new(2));
        let both: Vec<_> = (0..2)
            .map(|_| {
                let (u, go) = (u.clone(), go.clone());
                std::thread::spawn(move || {
                    go.wait();
                    u.install(Ask::Press { discard: None });
                })
            })
            .collect();
        for t in both {
            t.join().unwrap();
        }
        let setups = asked.lock().iter().filter(|p| *p == "/setup.exe").count();
        assert_eq!(setups, 1, "asked: {:?}", asked.lock());
        // The bad signature failed the one install, and the gate is open again for the next.
        assert!(matches!(*u.state.lock(), State::Failed(_)));
        assert!(!u.installing.load(Ordering::Acquire));
        let _ = std::fs::remove_dir_all(&ws);
    }

    const PRESS: Ask = Ask::Press { discard: None };

    /// An updater whose download is here, with no good signature: held back it stays `ready` and waits, let through it
    /// fails on the signature. No setup ever starts.
    fn downloaded(name: &str) -> (tokio::runtime::Runtime, PathBuf, Updater) {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ws = workspace(name);
        let u = updater(&rt, &ws, String::new());
        let file = ws.join("setup.exe");
        std::fs::write(&file, "setup bytes").unwrap();
        let offer = Offer {
            version: "99.0.0".to_owned(),
            notes: None,
            asset: Asset {
                url: String::new(),
                signature: "c2ln".to_owned(),
            },
        };
        *u.state.lock() = State::Ready(offer, file, None);
        (rt, ws, u)
    }

    fn says(u: &Updater, names: &[&str], rev: u64) {
        u.core.shared.lock().unsaved = Some(Unsaved {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            rev,
        });
    }

    /// What the window is told: `(state, waiting)`.
    fn told(u: &Updater) -> (Value, Value) {
        let e = u.event();
        (e["state"].clone(), e["waiting"].clone())
    }

    #[test]
    fn an_unsaved_file_holds_back_the_button_and_the_automatic_install() {
        let (_rt, ws, u) = downloaded("unsaved");
        says(&u, &["a.ts"], 1);
        for ask in [PRESS, Ask::Auto] {
            u.install(ask);
            assert_eq!(told(&u), (json!("ready"), json!(["a.ts"])));
            assert!(
                !u.installing.load(Ordering::Acquire),
                "it can be pressed again"
            );
            assert!(ws.join("setup.exe").is_file(), "the download is kept");
            assert!(!u.core.shared.lock().quit);
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn discard_covers_only_what_was_asked_about() {
        let (_rt, ws, u) = downloaded("discard");
        says(&u, &["a.ts"], 1);
        u.install(PRESS);
        assert_eq!(u.event()["rev"], 1);
        // Another file of the same name became unsaved while the question was open.
        says(&u, &["a.ts", "a.ts"], 2);
        u.install(Ask::Press { discard: Some(1) });
        assert_eq!(told(&u), (json!("ready"), json!(["a.ts", "a.ts"])));
        u.install(Ask::Press { discard: Some(2) });
        assert_eq!(told(&u).0, "failed", "let through, to the signature");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn a_newer_release_takes_the_place_of_a_waiting_one_only_once_it_is_here() {
        let feed = |version: &str| {
            format!(
                r#"{{"version":"{version}","platforms":{{"windows-x86_64":{{"url":"BASE/setup.exe","signature":"c2ln"}}}}}}"#
            )
        };
        let waits = |out: &str| {
            let (rt, ws, mut u) = downloaded(&format!("renew-{out}"));
            write_updates(&ws, "mode = \"notify\"");
            let (base, asked) = server(&feed(out), Duration::ZERO);
            u.feed = Arc::new(move |_| format!("{base}/stable.json"));
            says(&u, &["a.ts"], 1);
            u.install(PRESS);
            u.check(true);
            let _ = std::fs::remove_dir_all(&ws);
            drop(rt);
            (u, asked)
        };
        let kept = |u: &Updater| {
            assert_eq!(told(u), (json!("ready"), json!(["a.ts"])));
            assert_eq!(u.event()["version"], "99.0.0", "the good download stays");
        };
        let (u, asked) = waits("99.0.0");
        kept(&u);
        assert_eq!(*asked.lock(), ["/stable.json"], "looked, nothing newer");
        // This one's signature is not good: it never gets here.
        let (u, asked) = waits("99.1.0");
        kept(&u);
        assert_eq!(*asked.lock(), ["/stable.json", "/setup.exe"]);
        assert!(u.event()["checkError"].is_string(), "said why");
        let offer = Offer {
            version: "99.1.0".to_owned(),
            notes: None,
            asset: Asset {
                url: String::new(),
                signature: String::new(),
            },
        };
        u.replace_waiting(offer, PathBuf::from("newer.exe"));
        assert_eq!(u.event()["version"], "99.1.0");
        assert_eq!(told(&u), (json!("ready"), json!(["a.ts"])), "still waits");
    }

    #[test]
    fn a_waiting_install_goes_on_once_all_is_saved() {
        let (_rt, ws, u) = downloaded("all-saved");
        write_updates(&ws, "mode = \"notify\"");
        says(&u, &["a.ts"], 1);
        u.install(PRESS);
        says(&u, &[], 2);
        u.install_waiting();
        assert_eq!(told(&u).0, "ready", "with notify only a press installs");
        write_updates(&ws, "mode = \"auto\"");
        u.install_waiting();
        assert_eq!(told(&u).0, "failed", "let through, to the signature");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn auto_waits_while_the_shell_has_not_said() {
        let (_rt, ws, u) = downloaded("silent");
        u.install(Ask::Auto);
        assert_eq!(told(&u), (json!("ready"), json!([])));
        u.install(PRESS);
        assert_eq!(told(&u).0, "failed", "the person's press goes on");
        let _ = std::fs::remove_dir_all(&ws);
    }
}
