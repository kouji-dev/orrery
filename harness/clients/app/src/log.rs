//! The desktop's log file, for a bug report: `<ORRERY_HOME>/logs/desktop.log`, beside the harness's `orrery.log`.
//! One line per event: UTC time, level, area (`app`, `host`, `view:<key>`, `node`, `update`, `panic`), message.
//!
//! Nothing is written until [`init`] gives a path: the tests and Headless write nothing. Logged:
//! failures and state changes with their reasons; never terminal text, keys, file contents, prompts or tokens
//! (a secret that slips into a message is masked and the home folder written `~`: see [`mask`]).
//!
//! Limits: rotated at start only (over [`MAX`] it becomes `desktop.log.1`, one kept), so a long session can grow
//! past it; each line opens the file (events are rare); a failing write is dropped, never shown.
//!
//! The trace (`[log] trace`, Settings › About): while on, every event the host sends the shell and every call or post
//! the shell makes is a `TRACE` line ([`Shell`]): its direction, its name and its size in bytes, never its payload. Off, it costs
//! one atomic read an event. It stops by itself once [`TRACE_MAX`] was written since it was turned on.

use parking_lot::Mutex;
use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Past this size at start, the file is set aside as `desktop.log.1`.
pub const MAX: u64 = 2 << 20;

/// A log file and the lines it starts with.
pub struct Writer {
    path: PathBuf,
    start: Vec<String>,
    // Whole lines from concurrent writers.
    lock: Mutex<()>,
}

impl Writer {
    /// Logs to `path` (rotated first when over `max`). `start` is written now, at every start of the app (a
    /// failure is read against the version and the `orrery` that ran then), and again when the file is deleted.
    pub fn new(path: PathBuf, start: Vec<String>, max: u64) -> Self {
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > max) {
            let _ = std::fs::rename(&path, old(&path));
        }
        let w = Self {
            path,
            start,
            lock: Mutex::new(()),
        };
        if w.path.is_file() {
            let again: String = w
                .start
                .iter()
                .map(|l| line(SystemTime::now(), "INFO", "app", l))
                .collect();
            w.append(&again);
        } else {
            w.ensure();
        }
        w
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file, created with the start lines when it is missing (deleted while the app runs).
    pub fn ensure(&self) -> &Path {
        self.append("");
        &self.path
    }

    pub fn write(&self, level: &str, area: &str, msg: &str) {
        self.append(&line(SystemTime::now(), level, area, msg));
    }

    fn append(&self, text: &str) {
        let _held = self.lock.lock();
        let start: String = if self.path.is_file() {
            String::new()
        } else {
            self.start
                .iter()
                .map(|l| line(SystemTime::now(), "INFO", "app", l))
                .collect()
        };
        let text = start + text;
        if text.is_empty() {
            return;
        }
        let _ = self.path.parent().map_or(Ok(()), std::fs::create_dir_all);
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = f.write_all(text.as_bytes());
        }
    }
}

fn old(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".1");
    path.with_file_name(name)
}

static LOG: OnceLock<Writer> = OnceLock::new();

/// `<ORRERY_HOME>/logs/desktop.log`.
pub fn default_path(home: Option<&Path>) -> Option<PathBuf> {
    let home = home
        .map(Path::to_path_buf)
        .or_else(orrery_config::layer::user_dir)?;
    Some(home.join("logs").join("desktop.log"))
}

/// What every start writes: the app and its version, the system, the home, the folder it started in, and the
/// `orrery` it runs (where it is and how it was found; another one first on `PATH`, which a terminal runs instead).
/// Paths only, never the environment's other values.
pub fn start_lines(app: &str, version: &str, home: Option<&Path>) -> Vec<String> {
    let harness = crate::node::harness_bin();
    let how = if std::env::var_os("ORRERY_HARNESS_BIN").is_some_and(|b| !b.is_empty()) {
        "set by ORRERY_HARNESS_BIN"
    } else if harness.is_file() {
        "beside the app"
    } else {
        "none beside the app: the one on PATH"
    };
    let mut lines = vec![
        format!("{app} {version} started"),
        format!("os {} {}", std::env::consts::OS, std::env::consts::ARCH),
        format!(
            "home {}",
            home.map_or_else(|| "unknown".to_owned(), |h| h.display().to_string())
        ),
        format!(
            "started in {}",
            std::env::current_dir().map_or_else(
                |e| format!("an unknown folder ({e})"),
                |d| d.display().to_string()
            )
        ),
        format!("orrery {} ({how})", harness.display()),
    ];
    let name = if cfg!(windows) {
        "orrery.exe"
    } else {
        "orrery"
    };
    let on_path = std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join(name))
            .find(|f| f.is_file())
    });
    match on_path {
        Some(other) if other != harness => lines.push(format!(
            "orrery on PATH is another one: {} (a terminal runs that one, not the app's)",
            other.display()
        )),
        Some(_) => {}
        None => lines.push("orrery on PATH: none".to_owned()),
    }
    lines
}

/// Logs to `path` from now on, for the whole process: the `log` crate's warnings and errors, and panics, too.
/// A second call changes nothing.
pub fn init(path: PathBuf, start: Vec<String>) {
    if LOG.set(Writer::new(path, start, MAX)).is_err() {
        return;
    }
    if ::log::set_logger(&Bridge).is_ok() {
        ::log::set_max_level(::log::LevelFilter::Warn);
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write("ERROR", "panic", &info.to_string());
        before(info);
    }));
}

/// The file, when [`init`] gave one; created with its start lines when missing.
pub fn path() -> Option<PathBuf> {
    LOG.get().map(|w| w.ensure().to_path_buf())
}

/// The most different lines one report holds; more are counted, not sent.
pub const ERRORS_MAX: usize = 100;
/// Past this size the waiting file takes no more lines (a report that cannot go must not fill the disk).
pub const WAITING_MAX: u64 = 256 << 10;
static KEEP: AtomicBool = AtomicBool::new(false);
static WAITING: Mutex<Option<PathBuf>> = Mutex::new(None);

fn waiting() -> parking_lot::MutexGuard<'static, Option<PathBuf>> {
    WAITING.lock()
}

/// The error report's waiting file (decision 0182): from now on every `ERROR` line (a panic is one, a library's
/// and a script's too) and every `WARN` of Orrery's own is also appended to `file`, as `area: message` on one line,
/// masked as the log masks. It is a file so that what a crash or a quit left unsent goes at the next start.
/// `None` stops it. Off costs one atomic read a line.
pub fn keep_errors(file: Option<PathBuf>) {
    KEEP.store(file.is_some(), Ordering::Relaxed);
    *waiting() = file;
}

/// Whether lines are kept from now on, for the file [`keep_errors`] gave. The file is shared by every window of this
/// home and a line does not say which wrote it, so a window whose settings say no must not write there.
pub fn keeping(on: bool) {
    KEEP.store(on, Ordering::Relaxed);
}

/// The person pressed the error reports' switch: neither what was kept before a no nor what was kept during one is ever
/// sent. After a yes, lines are kept again from the next look at the settings.
pub fn errors_switched(on: bool) {
    if !on {
        keeping(false);
    }
    clear_errors();
}

/// How many bytes wait to be reported.
pub fn errors_waiting() -> u64 {
    waiting()
        .as_ref()
        .and_then(|f| std::fs::metadata(f).ok())
        .map_or(0, |m| m.len())
}

/// What waits, oldest first: the same line once with how many times, [`ERRORS_MAX`] different lines at most, then
/// how many more lines did not fit. The file is left as it is: [`clear_errors`] empties it once they were sent.
pub fn take_errors() -> (Vec<(String, u32)>, u32) {
    let text = waiting()
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .unwrap_or_default();
    let (mut lines, mut more): (Vec<(String, u32)>, u32) = (Vec::new(), 0);
    for l in text.lines().filter(|l| !l.is_empty()) {
        if let Some(e) = lines.iter_mut().find(|(t, _)| t == l) {
            e.1 += 1;
        } else if lines.len() < ERRORS_MAX {
            lines.push((l.to_owned(), 1));
        } else {
            more += 1;
        }
    }
    (lines, more)
}

/// Empties the waiting file. A line written between [`take_errors`] and this is lost to the report (it is in the log).
pub fn clear_errors() {
    if let Some(f) = waiting().as_ref() {
        let _ = std::fs::write(f, "");
    }
}

fn keep(area: &str, msg: &str) {
    let guard = waiting();
    let Some(file) = guard.as_ref() else { return };
    if std::fs::metadata(file).is_ok_and(|m| m.len() >= WAITING_MAX) {
        return;
    }
    let text = format!(
        "{area}: {}\n",
        mask(
            &msg.trim()
                .replace("\r\n", " | ")
                .replace(['\n', '\r'], " | ")
        )
    );
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(file) {
        let _ = f.write_all(text.as_bytes());
    }
}

/// Orrery's own line: to the log file, and to the error report when it is a `WARN` or an `ERROR`.
pub fn write(level: &str, area: &str, msg: &str) {
    if matches!(level, "ERROR" | "WARN") && KEEP.load(Ordering::Relaxed) {
        keep(area, msg);
    }
    if let Some(w) = LOG.get() {
        w.write(level, area, msg);
    }
}

pub fn info(area: &str, msg: &str) {
    write("INFO", area, msg);
}

pub fn warn(area: &str, msg: &str) {
    write("WARN", area, msg);
}

static TRACE: AtomicBool = AtomicBool::new(false);
/// Trace bytes written since it was turned on.
static TRACED: AtomicU64 = AtomicU64::new(0);

/// The trace stops by itself past this much written since it was turned on.
pub const TRACE_MAX: u64 = 20 << 20;
/// Turns the trace on or off (`[log] trace`), from now on; said in the log when it changes.
pub fn set_trace(on: bool) {
    if TRACE.swap(on, Ordering::Relaxed) != on {
        TRACED.store(0, Ordering::Relaxed);
        info(
            "trace",
            if on {
                "on: every event and call of the window from now on"
            } else {
                "off"
            },
        );
    }
}

/// Whether the trace is on.
pub fn tracing() -> bool {
    TRACE.load(Ordering::Relaxed)
}

/// One `TRACE` line for an event or a call (`dir`: `→`, `← call`, `← post`), while the trace is on: its name and
/// size only, never its payload.
pub fn trace(dir: &str, name: &str, data: &serde_json::Value) {
    if !tracing() {
        return;
    }
    let Some(w) = LOG.get() else { return };
    let size = serde_json::to_string(data).map_or(0, |t| t.len());
    let text = line(
        SystemTime::now(),
        "TRACE",
        "shell",
        &format!("{dir} {name} {size} B"),
    );
    if TRACED.fetch_add(text.len() as u64, Ordering::Relaxed) + text.len() as u64 > TRACE_MAX {
        if TRACE.swap(false, Ordering::Relaxed) {
            w.write("INFO", "trace", "stopped: 20 MB written since it was turned on; turn it on again in Settings › About");
        }
        return;
    }
    w.append(&text);
}

/// The shell's host channel, its events and calls traced ([`trace`]) on their way. Everything else is the channel's.
#[derive(Clone, Default)]
pub struct Shell(nsh_engine::HostChannel);

impl std::ops::Deref for Shell {
    type Target = nsh_engine::HostChannel;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Shell {
    /// [`nsh_engine::HostChannel::send`], traced.
    pub fn send(&self, name: impl Into<String>, data: serde_json::Value) -> Result<(), String> {
        let name = name.into();
        trace("→", &name, &data);
        self.0.send(name, data)
    }

    /// [`nsh_engine::HostChannel::handle`], each call or post traced before `handler` has it.
    pub fn handle(
        &self,
        name: impl Into<String>,
        handler: impl Fn(nsh_engine::HostCall) + Send + Sync + 'static,
    ) {
        let name = name.into();
        let traced = name.clone();
        self.0.handle(name, move |call| {
            if tracing() {
                trace(
                    if call.is_post() {
                        "← post"
                    } else {
                        "← call"
                    },
                    &traced,
                    call.data(),
                );
            }
            handler(call);
        });
    }
}

/// The `log` crate's records (the app's `log::warn!`s), into the file.
struct Bridge;

impl ::log::Log for Bridge {
    fn enabled(&self, m: &::log::Metadata) -> bool {
        m.level() <= ::log::Level::Warn
    }
    fn log(&self, r: &::log::Record) {
        if self.enabled(r.metadata()) {
            let msg = r.args().to_string();
            // A library's warning stays in the log file only (they repeat at every start); its errors, a script's
            // uncaught one too, are reported, each time.
            if first_time(&format!("{} {msg}", r.target())) {
                if let Some(w) = LOG.get() {
                    w.write(r.level().as_str(), r.target(), &msg);
                }
                if r.level() > ::log::Level::Error {
                    return;
                }
            }
            if r.level() == ::log::Level::Error && KEEP.load(Ordering::Relaxed) {
                keep(r.target(), &msg);
            }
        }
    }
    fn flush(&self) {}
}

/// Whether `what` was not said before in this run. A library's warning is written once: nsh says the same line for
/// every view's engine at each start (each sends its menu labels, which only the application may), and the list of
/// extensions is read many times.
fn first_time(what: &str) -> bool {
    static SAID: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    SAID.get_or_init(Default::default)
        .lock()
        .insert(what.to_owned())
}

/// `2026-12-06T10:04:05Z WARN  host <message>`, on one line, secrets masked.
fn line(at: SystemTime, level: &str, area: &str, msg: &str) -> String {
    let secs = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let (y, m, d) = civil(i64::try_from(days).unwrap_or(0));
    let mut out = format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z {level:<5} {area} ",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    );
    let msg = msg
        .trim()
        .replace("\r\n", " | ")
        .replace(['\n', '\r'], " | ");
    let _ = writeln!(out, "{}", mask(&msg));
    out
}

/// Keys whose value (after `=` or `:`, JSON's `"key":"…"` too) is masked; `bearer` takes a space.
const PAIRS: [&str; 8] = [
    "token", "password", "passwd", "secret", "api_key", "apikey", "key", "bearer",
];
/// Token prefixes whose rest is masked, at a word's start (any case).
const PREFIXES: [&str; 16] = [
    "sk-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxa-",
    "xoxp-",
    "xoxr-",
    "xoxs-",
];
/// Prefixes that also start other names (`npm_config_cache`, `HF_HOME`): masked in this case, from 30 characters on.
const LONG_PREFIXES: [&str; 3] = ["AIza", "npm_", "hf_"];
/// After `Authorization:`, the word before the secret.
const SCHEMES: [&str; 3] = ["basic ", "bearer ", "token "];

/// A message as the log and the error report keep it, and a question as the person's agent gets it: secrets as `***`
/// and the home folder as `~`. Masked: the value of [`PAIRS`], the rest of [`PREFIXES`], a URL's `user:pass@`,
/// `AKIA`/`ASIA` and `AIza` keys, JWTs (`eyJ…`, two dots), a private key from its `BEGIN` line to its `END` line, or to
/// the end of a text that was cut before it. A value ends with its line.
///
/// shortcut: a shape-based list (no entropy check), so a secret of an unlisted shape still goes through; add its
/// shape here when one turns up.
pub fn mask(msg: &str) -> String {
    static HOME: OnceLock<Option<String>> = OnceLock::new();
    mask_with(
        msg,
        HOME.get_or_init(|| crate::sessions::home().map(|h| h.to_string_lossy().into_owned()))
            .as_deref(),
    )
}

fn mask_with(msg: &str, home: Option<&str>) -> String {
    let msg = home.map_or_else(|| msg.to_owned(), |h| unhome(msg, h));
    let lower = msg.to_ascii_lowercase();
    let (b, lb) = (msg.as_bytes(), lower.as_bytes());
    let stop = |c: u8| {
        matches!(
            c,
            b' ' | b'\t'
                | b'\n'
                | b'\r'
                | b'&'
                | b'?'
                | b'"'
                | b'\''
                | b','
                | b';'
                | b'}'
                | b')'
                | b'`'
        )
    };
    let word_end = |from: usize| (from..b.len()).find(|&k| stop(b[k])).unwrap_or(b.len());
    // The span to mask at `i`: kept up to `.0`, masked up to `.1`.
    let secret_at = |i: usize| -> Option<(usize, usize)> {
        if b[i..].starts_with(b"://") {
            let k = (i + 3..b.len()).find(|&k| matches!(b[k], b'/' | b'@') || stop(b[k]))?;
            return (b[k] == b'@' && k > i + 3).then_some((i + 3, k));
        }
        if lb[i..].starts_with(b"authorization") {
            let value = i + "authorization".len();
            let j = (value..b.len())
                .find(|&k| !matches!(b[k], b'=' | b':' | b'"' | b'\'' | b' '))
                .unwrap_or(b.len());
            if b[value..j].iter().any(|c| b"=:".contains(c))
                && let Some(s) = SCHEMES.iter().find(|s| lb[j..].starts_with(s.as_bytes()))
            {
                let j = j + s.len();
                let end = word_end(j);
                return (end > j).then_some((j, end));
            }
        }
        for key in PAIRS {
            if !lb[i..].starts_with(key.as_bytes()) {
                continue;
            }
            let after = i + key.len();
            let j = (after..b.len())
                .find(|&k| !matches!(b[k], b'=' | b':' | b'"' | b'\'' | b' '))
                .unwrap_or(b.len());
            let needs: &[u8] = if key == "bearer" { b" " } else { b"=:" };
            let end = word_end(j);
            if b[after..j].iter().any(|c| needs.contains(c)) {
                if end > j {
                    return Some((j, end));
                }
                // `password:`, and the next line is one word.
                let next = msg[j..].strip_prefix('\r').unwrap_or(&msg[j..]);
                if let Some(next) = next.strip_prefix('\n') {
                    let from = b.len() - next.trim_start_matches([' ', '\t', '"', '\'']).len();
                    let line = msg[from..].lines().next().unwrap_or_default();
                    let end = word_end(from);
                    if end > from && !line.trim_end().contains([' ', '\t']) {
                        return Some((from, end));
                    }
                }
            }
        }
        if b[i..].starts_with(b"-----BEGIN ") {
            let head = i + msg[i + 5..].find("-----")? + 10;
            let end = msg[head..].find("-----END").map_or(b.len(), |k| head + k);
            return (msg[i..head].contains("PRIVATE KEY") && end > head).then_some((head, end));
        }
        if i > 0 && b[i - 1].is_ascii_alphanumeric() {
            return None;
        }
        if let Some(p) = PREFIXES.iter().find(|p| lb[i..].starts_with(p.as_bytes())) {
            let end = word_end(i + p.len());
            return (end > i + p.len()).then_some((i + p.len(), end));
        }
        let upper = |k: usize| {
            b.get(k)
                .is_some_and(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        };
        if (b[i..].starts_with(b"AKIA") || b[i..].starts_with(b"ASIA"))
            && (i + 4..i + 20).all(upper)
            && !b.get(i + 20).is_some_and(u8::is_ascii_alphanumeric)
        {
            return Some((i + 4, i + 20));
        }
        if let Some(p) = LONG_PREFIXES.iter().find(|p| msg[i..].starts_with(*p)) {
            let end = (i + p.len()..b.len())
                .find(|&k| !(b[k].is_ascii_alphanumeric() || matches!(b[k], b'-' | b'_')))
                .unwrap_or(b.len());
            return (end - i >= 30).then_some((i + p.len(), end));
        }
        if b[i..].starts_with(b"eyJ") {
            let end = word_end(i);
            return (msg[i..end].matches('.').count() >= 2).then_some((i + 3, end));
        }
        None
    };
    let mut out = String::with_capacity(msg.len());
    let mut i = 0;
    while i < b.len() {
        if let Some((keep, end)) = secret_at(i) {
            out.push_str(&msg[i..keep]);
            out.push_str("***");
            i = end;
            continue;
        }
        if let Some(c) = msg[i..].chars().next() {
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

/// `msg` with the folder `home` as `~`: either slash and any case on Windows, a longer name (`home2`) left alone.
fn unhome(msg: &str, home: &str) -> String {
    let fold = |s: &str| {
        if cfg!(windows) {
            s.to_ascii_lowercase().replace('\\', "/")
        } else {
            s.to_owned()
        }
    };
    let needle = fold(home.trim_end_matches(['/', '\\']));
    if needle.len() < 2 {
        return msg.to_owned();
    }
    // Folding changes ASCII bytes only, so a match in `hay` is the same span of `msg`.
    let hay = fold(msg);
    let (mut out, mut last) = (String::with_capacity(msg.len()), 0);
    for (at, _) in hay.match_indices(&needle) {
        let end = at + needle.len();
        if at < last
            || msg
                .as_bytes()
                .get(end)
                .is_some_and(|&c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            continue;
        }
        out.push_str(&msg[last..at]);
        out.push('~');
        last = end;
    }
    out.push_str(&msg[last..]);
    out
}

/// The civil date of `days` since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn read(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    #[test]
    fn a_line_is_utc_level_area_message_on_one_line() {
        let at = UNIX_EPOCH + Duration::from_secs(1_765_015_445); // 2025-12-06T10:04:05Z
        assert_eq!(
            line(
                at,
                "WARN",
                "view:git:changes",
                "could not start:\n  1 | x\r\n"
            ),
            "2025-12-06T10:04:05Z WARN  view:git:changes could not start: |   1 | x\n"
        );
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }

    #[test]
    fn it_starts_with_its_lines_and_appends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join("desktop.log");
        let w = Writer::new(
            path.clone(),
            start_lines("orrery-desktop", "1.2.3", Some(dir.path())),
            MAX,
        );
        w.write("WARN", "node", "the link to the node is lost");
        drop(w);
        let w = Writer::new(path.clone(), vec!["again".into()], MAX);
        w.write("INFO", "node", "back");
        let text = read(&path);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].ends_with("INFO  app orrery-desktop 1.2.3 started"));
        assert!(lines[1].contains(" app os "));
        assert!(lines[3].contains(" app started in "), "{text}");
        assert!(
            lines[4].contains(" app orrery ") && lines[4].ends_with(')'),
            "which orrery, and how it was found: {text}"
        );
        let n = lines.len();
        assert!(lines[n - 3].ends_with("WARN  node the link to the node is lost"));
        // Every start says so, in a file that was there too.
        assert!(lines[n - 2].ends_with("INFO  app again"));
        assert!(lines[n - 1].ends_with("INFO  node back"));
    }

    #[test]
    fn over_the_size_it_is_set_aside_once_and_a_deleted_file_starts_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.log");
        std::fs::write(&path, "x".repeat(101)).unwrap();
        std::fs::write(old(&path), "older").unwrap();
        let w = Writer::new(path.clone(), vec!["s".into()], 100);
        assert_eq!(read(&old(&path)), "x".repeat(101));
        assert!(read(&path).ends_with("INFO  app s\n"));
        // Not over: kept, and the second start says so too.
        drop(Writer::new(path.clone(), vec!["s".into()], 100));
        assert_eq!(read(&path).lines().count(), 2);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(w.ensure(), path.as_path());
        assert!(read(&path).ends_with("INFO  app s\n"));
        // Deleted, then an event: the start lines come first again.
        std::fs::remove_file(&path).unwrap();
        w.write("WARN", "node", "lost");
        let text = read(&path);
        assert!(
            text.lines().next().unwrap().ends_with("INFO  app s")
                && text.ends_with("WARN  node lost\n"),
            "{text}"
        );
    }

    #[test]
    fn concurrent_writers_never_tear_a_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.log");
        let w = std::sync::Arc::new(Writer::new(path.clone(), Vec::new(), MAX));
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let w = w.clone();
                std::thread::spawn(move || {
                    for i in 0..200 {
                        w.write(
                            "INFO",
                            "host",
                            &format!("thread {t} line {i} {}", "y".repeat(300)),
                        );
                    }
                })
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        let text = read(&path);
        assert_eq!(text.lines().count(), 1600);
        assert!(
            text.lines()
                .all(|l| l.ends_with(&"y".repeat(300)) && l.matches("thread").count() == 1)
        );
    }

    #[test]
    fn a_trace_line_is_direction_name_and_size_never_the_payload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.log");
        let _ = LOG.set(Writer::new(path.clone(), Vec::new(), MAX));
        trace(
            "→",
            "terminal.output",
            &serde_json::json!({ "data": "secret" }),
        );
        set_trace(true);
        trace(
            "← call",
            "orrery.setting",
            &serde_json::json!({ "token": "abc123" }),
        );
        set_trace(false);
        trace("→", "after", &serde_json::json!(1));
        if LOG.get().is_some_and(|w| w.path() == path) {
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                text.contains(
                    "TRACE shell ← call orrery.setting 18 B
"
                ),
                "{text}"
            );
            assert!(
                !text.contains("abc123")
                    && !text.contains("terminal.output")
                    && !text.contains("after"),
                "{text}"
            );
        }
    }

    #[test]
    fn a_librarys_warning_is_said_once_a_run() {
        assert!(first_time("js once-test: not granted"));
        assert!(!first_time("js once-test: not granted"));
        assert!(first_time("js once-test: another"));
    }

    #[test]
    fn secrets_in_a_message_are_masked() {
        let sample = [
            "could not reach the node at ws://box:7420/?token=abc123&v=2 (refused)",
            "the relay said: Authorization: Bearer abc123",
            "provider refused key sk-abc123: check it",
            "hello frame {\"token\":\"abc123\"}",
            "token: abc123",
        ];
        for msg in sample {
            let l = line(UNIX_EPOCH, "WARN", "node", msg);
            assert!(!l.contains("abc123"), "{l}");
            assert!(l.contains("***"), "{l}");
        }
        // Words around stay.
        assert!(
            line(UNIX_EPOCH, "WARN", "node", "?token=abc123&v=2 (refused)")
                .contains("?token=***&v=2 (refused)")
        );
        // Ordinary words that merely contain a key stay whole.
        let plain = "tokens left; task-2 done; risk-free";
        assert!(line(UNIX_EPOCH, "INFO", "host", plain).contains(plain));
    }

    /// The shapes the callers give: a log's line, a line of the error report masked again, a question's text with its
    /// line breaks, and one that was cut.
    #[test]
    fn a_secret_ends_with_its_line_and_a_private_key_goes_whole() {
        let text =
            "password: hunter2\r\nport: 80\ntoken:\nfix the queue\nsee http://box\nmail bob@x.io\n";
        assert_eq!(
            mask_with(text, None),
            "password: ***\r\nport: 80\ntoken:\nfix the queue\nsee http://box\nmail bob@x.io\n"
        );
        let key = |kind: &str| {
            format!(
                "before\n-----BEGIN {kind}-----\nMIIEabc+/=\nQUJD key: x\n-----END {kind}-----\nafter"
            )
        };
        for kind in [
            "PRIVATE KEY",
            "RSA PRIVATE KEY",
            "OPENSSH PRIVATE KEY",
            "PGP PRIVATE KEY BLOCK",
        ] {
            let got = mask_with(&key(kind), None);
            assert_eq!(
                got,
                format!("before\n-----BEGIN {kind}-----***-----END {kind}-----\nafter")
            );
            assert_eq!(mask_with(&got, None), got, "masked again in the report");
        }
        let cut = key("PRIVATE KEY");
        let cut = &cut[..cut.find("QUJD").unwrap()];
        assert_eq!(
            mask_with(cut, None),
            "before\n-----BEGIN PRIVATE KEY-----***"
        );
        let logged = line(UNIX_EPOCH, "WARN", "node", &key("RSA PRIVATE KEY"));
        assert!(
            !logged.contains("MIIE") && !logged.contains("QUJD") && logged.contains("| after"),
            "{logged}"
        );
        assert!(mask_with(&key("PUBLIC KEY"), None).contains("MIIEabc"));
    }

    #[test]
    fn credentials_of_every_known_shape_and_the_home_folder_are_masked() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
        for (msg, secret) in [
            (
                "clone https://bob:hunter2@github.com/o/r failed",
                "bob:hunter2",
            ),
            ("db password=hunter2 refused", "hunter2"),
            ("passwd: hunter2", "hunter2"),
            ("{\"secret\":\"hunter2\"}", "hunter2"),
            ("api_key=hunter2&x=1", "hunter2"),
            ("apikey: hunter2", "hunter2"),
            ("key=hunter2", "hunter2"),
            ("push with ghp_abcDEF123 refused", "abcDEF123"),
            ("gho_abcDEF123", "abcDEF123"),
            ("ghs_abcDEF123", "abcDEF123"),
            ("github_pat_11ABC_def", "11ABC_def"),
            ("glpat-abcDEF123", "abcDEF123"),
            ("aws AKIAABCDEFGHIJKLMNOP denied", "ABCDEFGHIJKLMNOP"),
            ("ASIAABCDEFGHIJKLMNOP", "ABCDEFGHIJKLMNOP"),
            ("slack xoxb-123-456-abc", "123-456-abc"),
            ("xoxp-123-abc", "123-abc"),
            (&format!("jwt {jwt} expired"), "c2lnbmF0dXJl"),
            ("stripe sk_live_abcDEF123 refused", "abcDEF123"),
            ("rk_live_abcDEF123", "abcDEF123"),
            ("ghu_abcDEF123", "abcDEF123"),
            ("ghr_abcDEF123", "abcDEF123"),
            ("npm_abcDEF123456abcDEF123456abcDEF123456", "abcDEF123456"),
            ("hf_abcDEF123456abcDEF123456abcDEF1234", "abcDEF123456"),
            ("Authorization: Basic Ym9iOmh1bnRlcjI=", "Ym9iOmh1bnRlcjI"),
            ("-H 'authorization: token abc123'", "abc123"),
            ("password:\nhunter2\nnext", "hunter2"),
            ("token:\r\n  \"hunter2\"", "hunter2"),
            (
                "maps AIzaSyA1234567890abcdefghijklmnopqrstuv: denied",
                "SyA1234567890",
            ),
        ] {
            let got = mask_with(msg, None);
            assert!(
                !got.contains(secret) && got.contains("***"),
                "{msg} -> {got}"
            );
        }
        assert_eq!(
            mask_with("https://bob:pw@h.io/x", None),
            "https://***@h.io/x"
        );
        // Not credentials: a URL without user info, an AKIA word of the wrong length, a dotted word.
        for keep in [
            "see https://github.com/o/r",
            "AKIASHORT",
            "eyJust.one dot",
            "Ask AIzawa about it",
            "-----BEGIN CERTIFICATE-----",
            "monkeys left",
            "npm_config_cache=/tmp and HF_HOME",
            "basic auth, authorization: none of it",
            "password:\n\nhunter2",
        ] {
            assert_eq!(mask_with(keep, None), keep);
        }
        let home = if cfg!(windows) {
            r"C:\Users\me"
        } else {
            "/home/me"
        };
        assert_eq!(
            mask_with(&format!("cannot read {home}/.ssh/id"), Some(home)),
            "cannot read ~/.ssh/id"
        );
        assert_eq!(
            mask_with(&format!("{home}2/x"), Some(home)),
            format!("{home}2/x"),
            "another folder that starts the same"
        );
        if cfg!(windows) {
            assert_eq!(
                mask_with(r"open c:/users/ME\x and C:\Users\me", Some(home)),
                r"open ~\x and ~"
            );
        }
    }
}
