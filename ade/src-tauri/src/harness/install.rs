//! Install and update Orrery Harness from the ADE (platform decision 0011 §7,
//! plan 09 F).
//!
//! The ADE ships without the harness. When Agent mode finds none, the webview
//! offers Install, which is the same thing `install.ps1` / `install.sh` do:
//!
//! 1. read the release manifest (`harness-latest.json`: one archive per target,
//!    each with its `sha256`),
//! 2. download this machine's archive, hashing as it streams, progress to the
//!    webview through a [`Channel`],
//! 3. refuse (and delete) the download when the hash differs,
//! 4. unpack `orrery[.exe]` next to its destination and swap it in: write a
//!    temp file, rename. A binary that is running (a node) is renamed aside,
//!    never killed. The archive's `extensions/` go to `~/.orrery/extensions`
//!    (decision 0069), never beside the binary.
//!
//! Cancel ([`harness_install_cancel`]) stops the download and removes every
//! temp file. Nothing is written to the settings: `harness.bin` changes only
//! when the user picks a path.
//!
//! [`SUPPORTED_HARNESS`] is the one place the ADE says which harness versions
//! it works with; [`harness_version_check`] compares the installed one to it.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

use semver::{Op, Version, VersionReq};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::ipc::Channel;

use crate::extensions::registry::{fetch_bytes, validate_registry_url, Fetcher, HttpFetcher};
use crate::settings::model::Settings;

/// The harness versions this ADE works with. The harness crate is `0.0.0`
/// today (`harness/core/crates/orrery-cli/Cargo.toml`); the first release line
/// is `0.0.x`. Raise the upper bound when the ADE is tested against the next
/// one, and the lower bound when it starts needing a newer protocol.
pub const SUPPORTED_HARNESS: &str = ">=0.0.0, <0.1.0";

const RELEASES: &str = "https://github.com/kouji-dev/orrery-releases";
const LATEST_URL: &str =
    "https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/harness-latest.json";
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;

#[cfg(windows)]
const EXE: &str = "orrery.exe";
#[cfg(not(windows))]
const EXE: &str = "orrery";

#[cfg(windows)]
const MANUAL: &str = "irm https://orrery.kouji.dev/install.ps1 | iex";
#[cfg(not(windows))]
const MANUAL: &str = "curl -fsSL https://orrery.kouji.dev/install.sh | sh";

// ---- the `harness.bin` setting ----

static BIN_SETTING: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Take the settings the harness lookup depends on (`harness.bin`).
pub fn apply_settings(s: &Settings) {
    set_bin_setting(s.harness_bin.as_deref());
}

fn set_bin_setting(v: Option<&str>) {
    let p = v.map(str::trim).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Ok(mut w) = BIN_SETTING.write() {
        *w = p;
    }
}

/// `harness.bin`, when the user set one.
pub fn bin_setting() -> Option<PathBuf> {
    BIN_SETTING.read().ok().and_then(|r| r.clone())
}

/// `~/.orrery/bin`, where the harness resolves `~` (`ORRERY_HARNESS_HOME` in dev).
pub fn bin_dir() -> Option<PathBuf> {
    super::harness_home().map(|h| h.join(".orrery").join("bin"))
}

// ---- the supported range ----

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Installed and inside the range.
    Ok,
    /// Installed, older than the range: offer the update.
    Update,
    /// Installed, newer than the range: this ADE does not know it yet.
    AdeTooOld,
    /// No harness binary.
    Missing,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VersionCheck {
    pub installed: bool,
    pub version: Option<String>,
    pub supported: String,
    /// The lowest version the ADE supports: what `update` moves to.
    pub min: String,
    pub verdict: Verdict,
}

/// The lowest version `req` can match (its `>=` / `=` / `^` / `~` bound).
fn lower_bound(req: &VersionReq) -> Version {
    req.comparators
        .iter()
        .filter(|c| !matches!(c.op, Op::Less | Op::LessEq))
        .map(|c| Version::new(c.major, c.minor.unwrap_or(0), c.patch.unwrap_or(0)))
        .max()
        .unwrap_or_else(|| Version::new(0, 0, 0))
}

/// The verdict for `version` (as `orrery --version` printed it) against `range`.
pub fn verdict_for(version: Option<&str>, range: &str) -> (Verdict, Option<String>) {
    let Some(raw) = version else {
        return (Verdict::Missing, None);
    };
    let Some(v) = parse_version(raw) else {
        // Something named `orrery` that does not say a version: not ours.
        return (Verdict::Missing, None);
    };
    let req = VersionReq::parse(range).expect("SUPPORTED_HARNESS is a valid semver range");
    let verdict = if req.matches(&v) {
        Verdict::Ok
    } else if v < lower_bound(&req) {
        Verdict::Update
    } else {
        Verdict::AdeTooOld
    };
    (verdict, Some(v.to_string()))
}

/// `orrery 0.1.2` / `0.1.2` / `v0.1.2` → the version.
fn parse_version(out: &str) -> Option<Version> {
    out.split_whitespace()
        .find_map(|t| Version::parse(t.trim_start_matches('v')).ok())
}

fn check_with(version: Option<&str>, range: &str) -> VersionCheck {
    let (verdict, v) = verdict_for(version, range);
    let min = lower_bound(&VersionReq::parse(range).expect("valid range")).to_string();
    VersionCheck {
        installed: verdict != Verdict::Missing,
        version: v,
        supported: range.into(),
        min,
        verdict,
    }
}

/// Run the resolved harness binary with `--version` and judge it.
#[tauri::command(async)]
pub fn harness_version_check() -> VersionCheck {
    let out = super::harness_bin().ok().and_then(|bin| {
        let o = crate::core::proc::cmd(bin).arg("--version").output().ok()?;
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    });
    check_with(out.as_deref(), SUPPORTED_HARNESS)
}

// ---- the install ----

/// What the webview sees while an install runs.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum InstallEvent {
    /// `resolving` | `downloading` | `verifying` | `installing`.
    Phase { phase: String },
    /// Bytes so far; `total` when the server said.
    Progress { done: u64, total: Option<u64> },
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub version: String,
    pub path: String,
}

/// The cancelled error: the webview matches it to say "cancelled", not "failed".
pub const CANCELLED: &str = "cancelled";

/// This machine's release triple (`install.sh` / `install.ps1` spell the same).
fn target_triple() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", _) => Ok("x86_64-pc-windows-msvc"), // arm64 runs it emulated
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Ok("aarch64-unknown-linux-musl"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        (os, arch) => Err(format!(
            "There is no Orrery Harness build for {os} on {arch}. Build it from source: cargo install --git https://github.com/kouji-dev/orrery orrery-cli"
        )),
    }
}

/// The manifest to read: `ORRERY_MANIFEST_URL` (mirrors, tests), a pinned
/// release, or the latest.
fn manifest_url(version: Option<&str>) -> String {
    if let Some(u) = std::env::var("ORRERY_MANIFEST_URL").ok().filter(|u| !u.is_empty()) {
        return u;
    }
    match version.map(|v| v.trim_start_matches("harness-").trim_start_matches('v')) {
        Some(v) if !v.is_empty() => format!("{RELEASES}/releases/download/harness-v{v}/harness-latest.json"),
        _ => LATEST_URL.into(),
    }
}

fn unreachable_msg(what: &str, why: &str) -> String {
    format!("Could not {what} ({why}). Check your connection, or install with: {MANUAL}")
}

struct Manifest {
    version: String,
    url: String,
    sha256: String,
}

fn read_manifest(
    f: &dyn Fetcher,
    url: &str,
    triple: &str,
    pin: Option<&str>,
) -> Result<Manifest, String> {
    validate_registry_url(url).map_err(|e| format!("The release manifest URL is refused: {e}"))?;
    let bytes = fetch_bytes(f, url, MAX_MANIFEST_BYTES)
        .map_err(|e| unreachable_msg("read the release list", &e))?;
    let v: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| format!("{url} is not an Orrery Harness release list. Install with: {MANUAL}"))?;
    let version = v["version"]
        .as_str()
        .ok_or_else(|| format!("{url} is not an Orrery Harness release list (no version). Install with: {MANUAL}"))?
        .to_owned();
    if let Some(pin) = pin.map(|p| p.trim_start_matches("harness-").trim_start_matches('v')) {
        if !pin.is_empty() && pin != version {
            return Err(format!("Asked for Orrery Harness {pin}, the release list says {version}."));
        }
    }
    let t = &v["targets"][triple];
    let (Some(url), Some(sha)) = (t["url"].as_str(), t["sha256"].as_str()) else {
        return Err(format!("Orrery Harness {version} has no build for {triple}. Try another version, or install with: {MANUAL}"));
    };
    validate_registry_url(url).map_err(|e| format!("The archive URL is refused: {e}"))?;
    Ok(Manifest { version, url: url.into(), sha256: sha.to_ascii_lowercase() })
}

/// Removes its file when dropped (a download or a half-installed binary).
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Download `url` into `part`, hashing as it streams. Cancel is checked per chunk.
fn download(
    f: &dyn Fetcher,
    url: &str,
    part: &Path,
    cancel: &AtomicBool,
    on: &mut dyn FnMut(InstallEvent),
) -> Result<String, String> {
    let mut file = fs::File::create(part).map_err(|e| format!("Cannot write {}: {e}", part.display()))?;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    f.get(url, &mut |chunk, total| {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        if total.is_some_and(|t| t > MAX_ARCHIVE_BYTES) || done + chunk.len() as u64 > MAX_ARCHIVE_BYTES {
            return Err(format!("{url} is larger than {MAX_ARCHIVE_BYTES} bytes"));
        }
        file.write_all(chunk).map_err(|e| format!("Cannot write {}: {e}", part.display()))?;
        hasher.update(chunk);
        done += chunk.len() as u64;
        on(InstallEvent::Progress { done, total });
        Ok(())
    })
    .map_err(|e| {
        if e == CANCELLED {
            e
        } else {
            unreachable_msg("download Orrery Harness", &e)
        }
    })?;
    file.flush().map_err(|e| e.to_string())?;
    Ok(hex(&hasher.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Unpack the `orrery[.exe]` entry of a `.zip` / `.tar.gz` into `out`.
fn extract_exe(archive: &Path, name: &str, out: &Path) -> Result<(), String> {
    let missing = || format!("The archive has no {EXE}. Install with: {MANUAL}");
    let mut w = fs::File::create(out).map_err(|e| format!("Cannot write {}: {e}", out.display()))?;
    if name.ends_with(".zip") {
        let mut z = zip::ZipArchive::new(fs::File::open(archive).map_err(|e| e.to_string())?)
            .map_err(|e| format!("The download is not a zip: {e}"))?;
        for i in 0..z.len() {
            let mut e = z.by_index(i).map_err(|e| e.to_string())?;
            let is_exe = e.is_file()
                && Path::new(e.name()).file_name().is_some_and(|n| n == EXE);
            if is_exe {
                std::io::copy(&mut e, &mut w).map_err(|e| e.to_string())?;
                return Ok(());
            }
        }
        Err(missing())
    } else if name.ends_with(".tar.gz") {
        let gz = flate2::read::GzDecoder::new(fs::File::open(archive).map_err(|e| e.to_string())?);
        let mut t = tar::Archive::new(gz);
        for e in t.entries().map_err(|e| format!("The download is not a tar.gz: {e}"))? {
            let mut e = e.map_err(|e| e.to_string())?;
            let is_exe = e.header().entry_type().is_file()
                && e.path().ok().and_then(|p| p.file_name().map(|n| n == EXE)).unwrap_or(false);
            if is_exe {
                let mut buf = Vec::new();
                e.read_to_end(&mut buf).map_err(|e| e.to_string())?;
                w.write_all(&buf).map_err(|e| e.to_string())?;
                return Ok(());
            }
        }
        Err(missing())
    } else {
        Err(format!("Do not know how to unpack {name}. Install with: {MANUAL}"))
    }
}

/// Where an archive entry under `extensions/` goes, below that folder. A
/// path with `..`, a root or a Windows prefix is refused (`None`).
fn ext_rel(entry: &Path) -> Option<PathBuf> {
    let mut parts = entry.components();
    if !matches!(parts.next(), Some(Component::Normal(n)) if n == "extensions") {
        return None;
    }
    let rel: PathBuf = parts.collect();
    let plain = !rel.as_os_str().is_empty() && rel.components().all(|c| matches!(c, Component::Normal(_)));
    plain.then_some(rel)
}

/// Unpack the `extensions/<id>/…` entries of a `.zip` / `.tar.gz` into
/// `home/.orrery/extensions/<id>` (decision 0069: the user layer, found by
/// `orrery`). Each id the archive carries has its folder replaced whole, the
/// first time it appears; the other folders are left alone. A file a running
/// extension holds is replaced by [`put_file`].
fn extract_extensions(archive: &Path, name: &str, home: &Path) -> Result<(), String> {
    let root = home.join(".orrery").join("extensions");
    let mut cleared = HashSet::new();
    if name.ends_with(".zip") {
        let mut z = zip::ZipArchive::new(fs::File::open(archive).map_err(|e| e.to_string())?)
            .map_err(|e| format!("The download is not a zip: {e}"))?;
        for i in 0..z.len() {
            let mut e = z.by_index(i).map_err(|e| e.to_string())?;
            let rel = if e.is_file() { ext_rel(Path::new(e.name())) } else { None };
            if let Some(rel) = rel {
                put_file(&ext_dest(&root, rel, &mut cleared), &mut e)?;
            }
        }
    } else if name.ends_with(".tar.gz") {
        let gz = flate2::read::GzDecoder::new(fs::File::open(archive).map_err(|e| e.to_string())?);
        let mut t = tar::Archive::new(gz);
        for e in t.entries().map_err(|e| format!("The download is not a tar.gz: {e}"))? {
            let mut e = e.map_err(|e| e.to_string())?;
            let rel = if e.header().entry_type().is_file() {
                e.path().ok().and_then(|p| ext_rel(&p))
            } else {
                None
            };
            if let Some(rel) = rel {
                put_file(&ext_dest(&root, rel, &mut cleared), &mut e)?;
            }
        }
    }
    Ok(())
}

/// Where an entry goes under `root`. The first entry of an id clears that id's
/// folder (best effort: a missing one is fine), so a file the release dropped
/// does not linger; other ids are not touched.
fn ext_dest(root: &Path, rel: PathBuf, cleared: &mut HashSet<OsString>) -> PathBuf {
    let id = rel.components().next().map(|c| c.as_os_str().to_owned()).unwrap_or_default();
    if cleared.insert(id.clone()) {
        let folder = root.join(&id);
        let _ = fs::remove_dir_all(&folder).or_else(|_| fs::remove_file(&folder));
    }
    root.join(rel)
}

/// Write `body` to `dest` through a temp file, then [`swap_in`] it.
fn put_file(dest: &Path, body: &mut dyn Read) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    }
    let part = Temp(with_ext(dest, "part"));
    let mut w = fs::File::create(&part.0).map_err(|e| format!("Cannot write {}: {e}", part.0.display()))?;
    std::io::copy(body, &mut w).map_err(|e| e.to_string())?;
    drop(w);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&part.0, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    swap_in(&part.0, dest)
}

/// Put `new` at `dest`. An existing `dest` (maybe running) is renamed aside
/// first; if the swap fails it is put back.
fn swap_in(new: &Path, dest: &Path) -> Result<(), String> {
    let mut aside = None;
    if dest.exists() {
        let old = with_ext(dest, "old");
        let _ = fs::remove_file(&old);
        let old = if old.exists() {
            with_ext(dest, &format!("{}.old", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())))
        } else {
            old
        };
        fs::rename(dest, &old).map_err(|e| format!("Cannot replace {}: {e}", dest.display()))?;
        aside = Some(old);
    }
    if let Err(e) = fs::rename(new, dest) {
        if let Some(old) = &aside {
            let _ = fs::rename(old, dest);
        }
        return Err(format!("Cannot install {}: {e}", dest.display()));
    }
    if let Some(old) = aside {
        // A running binary stays locked on Windows: the .old waits for the next install.
        let _ = fs::remove_file(old);
    }
    Ok(())
}

fn with_ext(p: &Path, ext: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".");
    s.push(ext);
    PathBuf::from(s)
}

/// What to install and where.
pub struct Plan<'a> {
    pub manifest: &'a str,
    pub triple: &'a str,
    pub pin: Option<&'a str>,
    pub dir: &'a Path,
    /// The user's home: the archive's extensions go to `<home>/.orrery/extensions`.
    pub home: &'a Path,
    /// Run `<dir>/orrery --version` afterwards; put the old binary back when it does not run.
    pub run_check: bool,
}

/// The whole install described by `plan`.
pub fn install_into(
    f: &dyn Fetcher,
    plan: &Plan<'_>,
    cancel: &AtomicBool,
    on: &mut dyn FnMut(InstallEvent),
) -> Result<Installed, String> {
    let Plan { manifest, triple, pin, dir, home, run_check } = *plan;
    let cancelled = || cancel.load(Ordering::Relaxed);
    on(InstallEvent::Phase { phase: "resolving".into() });
    let m = read_manifest(f, manifest, triple, pin)?;
    if cancelled() {
        return Err(CANCELLED.into());
    }
    fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let tag = std::process::id();
    let name = m.url.rsplit('/').next().unwrap_or("orrery.archive").to_owned();
    let part = Temp(dir.join(format!(".orrery-dl-{tag}.part")));
    on(InstallEvent::Phase { phase: "downloading".into() });
    let got = download(f, &m.url, &part.0, cancel, on)?;
    on(InstallEvent::Phase { phase: "verifying".into() });
    if got != m.sha256 {
        // `part` drops: the bad file is deleted.
        return Err(format!(
            "The download of {name} does not match its checksum (expected {}, got {got}). Nothing was installed. Try again, or install with: {MANUAL}",
            m.sha256
        ));
    }
    if cancelled() {
        return Err(CANCELLED.into());
    }
    on(InstallEvent::Phase { phase: "installing".into() });
    let new = Temp(dir.join(format!(".orrery-new-{tag}")));
    extract_exe(&part.0, &name, &new.0)?;
    extract_extensions(&part.0, &name, home)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&new.0, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    let dest = dir.join(EXE);
    // Keep the old one reachable until the new one proves itself.
    let backup = dest.exists().then(|| with_ext(&dest, "prev"));
    if let Some(b) = &backup {
        let _ = fs::remove_file(b);
        fs::copy(&dest, b).map_err(|e| format!("Cannot back up {}: {e}", dest.display()))?;
    }
    let backup = backup.map(Temp);
    swap_in(&new.0, &dest)?;
    if run_check {
        let ok = crate::core::proc::cmd(&dest)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            match &backup {
                Some(b) => {
                    let _ = swap_in(&b.0, &dest);
                }
                None => {
                    let _ = fs::remove_file(&dest);
                }
            }
            return Err(format!("{} does not run on this machine. Install with: {MANUAL}", dest.display()));
        }
    }
    Ok(Installed { version: m.version, path: dest.display().to_string() })
}

static CANCEL: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Install Orrery Harness (`version` pins one; otherwise the latest) into
/// `~/.orrery/bin`, reporting on `on_event`. Fails with `cancelled` when
/// [`harness_install_cancel`] ran.
#[tauri::command(async)]
pub fn harness_install(version: Option<String>, on_event: Channel<InstallEvent>) -> Result<Installed, String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("An install is already running.".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let res = (|| {
        let home = super::harness_home().ok_or("Cannot find your home folder to install into. Set ORRERY_HARNESS_HOME, or install with: ".to_owned() + MANUAL)?;
        let dir = home.join(".orrery").join("bin");
        let triple = target_triple()?;
        let url = manifest_url(version.as_deref());
        let plan = Plan { manifest: &url, triple, pin: version.as_deref(), dir: &dir, home: &home, run_check: true };
        install_into(&HttpFetcher, &plan, &CANCEL, &mut |e| {
            let _ = on_event.send(e);
        })
    })();
    RUNNING.store(false, Ordering::SeqCst);
    res
}

/// Stop the running install; its temp files are removed as it unwinds.
#[tauri::command]
pub fn harness_install_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// Serves bodies from memory; counts nothing, touches no network.
    struct Fake {
        bodies: HashMap<String, Vec<u8>>,
    }
    impl Fetcher for Fake {
        fn get(&self, url: &str, sink: &mut crate::extensions::registry::Sink<'_>) -> Result<(), String> {
            let b = self.bodies.get(url).ok_or_else(|| format!("offline: {url}"))?;
            for c in b.chunks(8) {
                sink(c, Some(b.len() as u64))?;
            }
            Ok(())
        }
    }

    const MANIFEST: &str = "file:///fake/harness-latest.json";
    const ARCHIVE: &str = "file:///fake/orrery-0.0.1-x86_64-pc-windows-msvc.zip";

    fn zip_with(entry: &str, body: &[u8]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            w.start_file(entry, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(body).unwrap();
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    fn manifest(archive: &[u8], sha: Option<&str>) -> Vec<u8> {
        let sha = sha.map(str::to_owned).unwrap_or_else(|| hex(&Sha256::digest(archive)));
        serde_json::json!({
            "version": "0.0.1",
            "targets": { "x86_64-pc-windows-msvc": { "url": ARCHIVE, "sha256": sha } }
        })
        .to_string()
        .into_bytes()
    }

    fn fake(archive: Vec<u8>, sha: Option<&str>) -> Fake {
        let mut bodies = HashMap::new();
        bodies.insert(MANIFEST.to_owned(), manifest(&archive, sha));
        bodies.insert(ARCHIVE.to_owned(), archive);
        Fake { bodies }
    }

    /// `home` is `dir`: the archives used here carry no extensions, so nothing lands there.
    fn plan(dir: &Path) -> Plan<'_> {
        Plan { manifest: MANIFEST, triple: "x86_64-pc-windows-msvc", pin: None, dir, home: dir, run_check: false }
    }

    fn run(f: &Fake, dir: &Path, cancel: &AtomicBool) -> (Result<Installed, String>, Vec<InstallEvent>) {
        let events = Mutex::new(Vec::new());
        let r = install_into(f, &plan(dir), cancel, &mut |e| events.lock().unwrap().push(e));
        (r, events.into_inner().unwrap())
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n != EXE)
            .collect()
    }

    #[test]
    fn installs_atomically_with_progress_and_no_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        let f = fake(zip_with(&format!("orrery-0.0.1/{EXE}"), b"NEW-BINARY"), None);
        let (r, ev) = run(&f, &bin, &AtomicBool::new(false));
        let got = r.unwrap();
        assert_eq!(got.version, "0.0.1");
        assert_eq!(fs::read(bin.join(EXE)).unwrap(), b"NEW-BINARY");
        assert!(leftovers(&bin).is_empty(), "temp files remain: {:?}", leftovers(&bin));
        assert!(ev.iter().any(|e| matches!(e, InstallEvent::Progress { done, total: Some(t) } if done == t)));
        let phases: Vec<_> = ev
            .iter()
            .filter_map(|e| match e {
                InstallEvent::Phase { phase } => Some(phase.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(phases, ["resolving", "downloading", "verifying", "installing"]);
    }

    #[test]
    fn replaces_an_existing_binary_and_cleans_up_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(EXE), b"OLD").unwrap();
        let f = fake(zip_with(EXE, b"NEW"), None);
        let (r, _) = run(&f, dir.path(), &AtomicBool::new(false));
        r.unwrap();
        assert_eq!(fs::read(dir.path().join(EXE)).unwrap(), b"NEW");
        assert!(leftovers(dir.path()).is_empty(), "{:?}", leftovers(dir.path()));
    }

    #[test]
    fn checksum_mismatch_refuses_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(EXE), b"OLD").unwrap();
        let f = fake(zip_with(EXE, b"NEW"), Some(&"0".repeat(64)));
        let (r, _) = run(&f, dir.path(), &AtomicBool::new(false));
        let e = r.unwrap_err();
        assert!(e.contains("does not match its checksum") && e.contains("Nothing was installed"), "{e}");
        assert_eq!(fs::read(dir.path().join(EXE)).unwrap(), b"OLD", "the old binary stays");
        assert!(leftovers(dir.path()).is_empty(), "download not deleted: {:?}", leftovers(dir.path()));
    }

    #[test]
    fn cancel_stops_the_download_and_cleans_up() {
        static CANCEL_T: AtomicBool = AtomicBool::new(false);
        let dir = tempfile::tempdir().unwrap();
        let f = fake(zip_with(EXE, &[7u8; 4096]), None);
        struct Flip<'a>(&'a Fake);
        impl Fetcher for Flip<'_> {
            fn get(&self, url: &str, sink: &mut crate::extensions::registry::Sink<'_>) -> Result<(), String> {
                if url == ARCHIVE {
                    CANCEL_T.store(true, Ordering::SeqCst);
                }
                self.0.get(url, sink)
            }
        }
        let r = install_into(&Flip(&f), &plan(dir.path()), &CANCEL_T, &mut |_| {});
        assert_eq!(r.unwrap_err(), CANCELLED);
        assert!(leftovers(dir.path()).is_empty() && !dir.path().join(EXE).exists());
    }

    #[test]
    fn offline_says_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        let f = Fake { bodies: HashMap::new() };
        let (r, _) = run(&f, dir.path(), &AtomicBool::new(false));
        let e = r.unwrap_err();
        assert!(e.contains("Check your connection, or install with:") && e.contains(MANUAL), "{e}");
    }

    #[test]
    fn archive_without_the_binary_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let f = fake(zip_with("README.txt", b"hi"), None);
        let (r, _) = run(&f, dir.path(), &AtomicBool::new(false));
        assert!(r.unwrap_err().contains("has no"));
        assert!(leftovers(dir.path()).is_empty());
    }

    /// A zip of `orrery` plus the given `(entry, body)` pairs.
    fn zip_with_exts(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            w.start_file(EXE, o).unwrap();
            w.write_all(b"BIN").unwrap();
            for (name, body) in entries {
                w.start_file(*name, o).unwrap();
                w.write_all(body).unwrap();
            }
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn unpacks_the_shipped_extensions_into_the_user_layer() {
        let bin = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let archive = zip_with_exts(&[
            ("extensions/git-tools/orrery.toml", b"[extension]\n"),
            ("extensions/../escape", b"X"),
        ]);
        let plan = Plan { home: home.path(), ..plan(bin.path()) };
        let f = fake(archive, None);
        let r = install_into(&f, &plan, &AtomicBool::new(false), &mut |_| {});
        assert!(r.is_ok(), "{:?}", r.as_ref().err());
        let ext = home.path().join(".orrery").join("extensions");
        assert_eq!(fs::read(ext.join("git-tools/orrery.toml")).unwrap(), b"[extension]\n");
        assert!(!bin.path().join("extensions").exists(), "nothing lands beside the binary");
        assert!(!ext.join("escape").exists() && !home.path().join(".orrery").join("escape").exists(), "a `..` entry must not leave the folder");
    }

    #[test]
    fn replaces_only_the_ids_the_archive_carries() {
        let bin = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let ext = home.path().join(".orrery").join("extensions");
        fs::create_dir_all(ext.join("git-tools")).unwrap();
        fs::write(ext.join("git-tools").join("stale.toml"), b"old").unwrap();
        fs::create_dir_all(ext.join("mine")).unwrap();
        fs::write(ext.join("mine").join("keep.toml"), b"theirs").unwrap();
        let archive = zip_with_exts(&[("extensions/git-tools/orrery.toml", b"new")]);
        let plan = Plan { home: home.path(), ..plan(bin.path()) };
        install_into(&fake(archive, None), &plan, &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(fs::read(ext.join("git-tools/orrery.toml")).unwrap(), b"new");
        assert!(!ext.join("git-tools/stale.toml").exists(), "an id's folder is replaced whole");
        assert_eq!(fs::read(ext.join("mine/keep.toml")).unwrap(), b"theirs", "other folders stay");
    }

    #[test]
    fn unpacks_a_tar_gz() {
        let dir = tempfile::tempdir().unwrap();
        let mut gz = Vec::new();
        {
            let enc = flate2::write::GzEncoder::new(&mut gz, flate2::Compression::fast());
            let mut t = tar::Builder::new(enc);
            let mut h = tar::Header::new_gnu();
            h.set_size(3);
            h.set_mode(0o755);
            h.set_cksum();
            t.append_data(&mut h, format!("orrery-0.0.1/{EXE}"), &b"BIN"[..]).unwrap();
            t.into_inner().unwrap().finish().unwrap();
        }
        let a = dir.path().join("a.tar.gz");
        fs::write(&a, gz).unwrap();
        let out = dir.path().join("out");
        extract_exe(&a, "a.tar.gz", &out).unwrap();
        assert_eq!(fs::read(out).unwrap(), b"BIN");
    }

    #[test]
    fn a_refused_url_scheme_never_fetches() {
        let dir = tempfile::tempdir().unwrap();
        let f = Fake { bodies: HashMap::new() };
        let r = install_into(&f, &Plan { manifest: "http://example.com/m.json", ..plan(dir.path()) }, &AtomicBool::new(false), &mut |_| {});
        assert!(r.unwrap_err().contains("refused"));
    }

    #[test]
    fn verdicts_against_the_range() {
        let r = ">=0.2.0, <0.4.0";
        let v = |s: Option<&str>| verdict_for(s, r).0;
        assert_eq!(v(None), Verdict::Missing);
        assert_eq!(v(Some("not a version")), Verdict::Missing);
        assert_eq!(v(Some("orrery 0.2.0")), Verdict::Ok);
        assert_eq!(v(Some("orrery 0.3.9")), Verdict::Ok);
        assert_eq!(v(Some("0.1.9")), Verdict::Update);
        assert_eq!(v(Some("orrery 0.4.0")), Verdict::AdeTooOld);
        assert_eq!(v(Some("1.0.0")), Verdict::AdeTooOld);
        let c = check_with(Some("orrery 0.1.0"), r);
        assert_eq!((c.installed, c.min.as_str(), c.version.as_deref()), (true, "0.2.0", Some("0.1.0")));
        assert!(!check_with(None, r).installed);
    }

    #[test]
    fn the_shipped_range_parses_and_admits_the_current_harness() {
        assert_eq!(verdict_for(Some("orrery 0.0.0"), SUPPORTED_HARNESS).0, Verdict::Ok);
        assert_eq!(verdict_for(Some("0.1.0"), SUPPORTED_HARNESS).0, Verdict::AdeTooOld);
    }

    #[test]
    fn harness_bin_setting_round_trips() {
        let s = Settings { harness_bin: Some("  C:/x/orrery.exe ".into()), ..Settings::default() };
        apply_settings(&s);
        assert_eq!(bin_setting(), Some(PathBuf::from("C:/x/orrery.exe")));
        apply_settings(&Settings::default());
        assert_eq!(bin_setting(), None);
    }
}
