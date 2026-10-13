//! The environment manifest and its file, `.orrery/environment.toml`.
//!
//! One shape for both routes (harness decision 0003): what [`crate::detect`]
//! finds and what a person writes by hand are the same [`EnvironmentManifest`],
//! and writing the file by hand has exactly the effect the detection would.
//!
//! Precedence (platform decision 0006 §4): the repo's file, then detection.
//! The two are merged entry by entry — a toolchain by `(tool, dir)`, an
//! install by `dir`, a service by `name` — so a file that pins one Node
//! version does not have to restate the rest of a monorepo. `detect = false`
//! in the file turns detection off: the file is then the whole truth.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Where the file lives, relative to the repository root.
pub const FILE: &str = ".orrery/environment.toml";

/// A toolchain a directory needs: `node 22` at `apps/web`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Toolchain {
    /// The `mise` tool name: `node`, `python`, `java`, `rust`, `go`, `ruby`,
    /// `dotnet`, `maven`, `gradle`…
    pub tool: String,
    /// A version `mise` understands: `22`, `3.12`, `temurin-21`, `stable`.
    pub version: String,
    /// The directory it applies to, relative to the root, `/`-separated; `.`
    /// is the root.
    #[serde(default = "dot")]
    pub dir: String,
}

/// A command that installs a package root's dependencies.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Install {
    /// The package root, relative to the repository root; `.` is the root.
    #[serde(default = "dot")]
    pub dir: String,
    /// The command, run with `sh -lc` in `/work/<dir>`.
    pub cmd: String,
}

/// A service the repo needs, run as a sidecar container sharing the session's
/// network namespace (so it answers on `127.0.0.1`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    /// Its name: `postgres`.
    pub name: String,
    /// The image: `postgres:16`.
    pub image: String,
    /// Its environment.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

/// Overrides of the runner's default limits for this repo. Every field is
/// optional; the runner caps each at the instance's maximum.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resources {
    /// Hard memory limit: `4g`, `512m`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<String>,
    /// CPUs, fractional allowed: `2`, `1.5`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpus: Option<f64>,
    /// Maximum processes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pids: Option<i64>,
    /// Writable-layer size: `20g`. Applied only where the storage driver
    /// supports it (see the README).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<String>,
}

impl Resources {
    /// Whether nothing is overridden.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// What a session's container needs: toolchains, installs, the test command,
/// services and the registries the installs reach.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EnvironmentManifest {
    /// The image to start from instead of the universal one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The command that runs the tests, from the root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<String>,
    /// Hosts the installs fetch from (for a later egress policy, decision
    /// 0008 §2; informative today).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registries: Vec<String>,
    /// Toolchains, one per `(tool, dir)`.
    #[serde(default, rename = "toolchain", skip_serializing_if = "Vec::is_empty")]
    pub toolchains: Vec<Toolchain>,
    /// Installs, one per package root.
    #[serde(default, rename = "install", skip_serializing_if = "Vec::is_empty")]
    pub installs: Vec<Install>,
    /// Sidecar services.
    #[serde(default, rename = "service", skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<Service>,
    /// Limit overrides.
    #[serde(default, skip_serializing_if = "Resources::is_empty")]
    pub resources: Resources,
}

/// The file as written: the manifest plus the switch that turns detection off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnvironmentFile {
    /// `false`: do not merge detection in; the file is the whole truth.
    #[serde(default = "yes")]
    pub detect: bool,
    /// Everything else.
    #[serde(flatten)]
    pub manifest: EnvironmentManifest,
}

/// Where a resolved manifest came from.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// The repo's file alone (`detect = false`).
    RepoFile,
    /// The repo's file merged over detection.
    RepoFileAndDetected,
    /// Detection only: no file.
    Detected,
}

/// A manifest and where it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// The manifest the runner uses.
    pub manifest: EnvironmentManifest,
    /// Its provenance.
    pub source: Source,
}

/// Why the file could not be used. The message says what to fix.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    /// The file exists but could not be read.
    #[error("cannot read {path}: {source}")]
    Read {
        /// The file.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// The file is not valid for this schema.
    #[error(
        "{path} is not a valid environment file: {message}\n  fix: the keys are listed in orrery-runner's README ([[toolchain]], [[install]], [[service]], [resources])"
    )]
    Parse {
        /// The file.
        path: PathBuf,
        /// What the parser said.
        message: String,
    },
}

/// Every top-level key of the file. `[[toolchain]]`, `[[install]]` and
/// `[[service]]` are singular (readiness entry 10).
pub const KEYS: &[&str] = &[
    "detect",
    "image",
    "test",
    "registries",
    "toolchain",
    "install",
    "service",
    "resources",
];

impl EnvironmentFile {
    /// Parse the file, refusing any key it does not know: a misspelled
    /// section (`[[installs]]`) is an error naming the nearest valid key,
    /// never silently ignored. Unknown fields inside an entry are refused the
    /// same way, by the entry's own type.
    ///
    /// # Errors
    ///
    /// When the text is not valid TOML for the schema.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        let table: toml::Table = toml::from_str(text)?;
        if let Some(key) = table.keys().find(|k| !KEYS.contains(&k.as_str())) {
            return Err(<toml::de::Error as serde::de::Error>::custom(unknown_key(
                text, key,
            )));
        }
        toml::from_str(text)
    }
}

/// "unknown section `[[installs]]` (line 4); did you mean `[[install]]`?"
fn unknown_key(text: &str, key: &str) -> String {
    // The line that names it: `[[key]]`, `[key]`, `[key.sub]`, `key = ...`.
    let at = text.lines().enumerate().find_map(|(n, l)| {
        let l = l.trim_start();
        let rest = l.trim_start_matches('[').strip_prefix(key)?;
        let section = l.starts_with('[');
        let ends = if section {
            rest.starts_with([']', '.'])
        } else {
            rest.trim_start().starts_with('=') || rest.starts_with('.')
        };
        ends.then_some((n + 1, l.starts_with("[[")))
    });
    let shown = |k: &str, array: bool| match k {
        _ if array => format!("[[{k}]]"),
        "toolchain" | "install" | "service" => format!("[[{k}]]"),
        "resources" => "[resources]".to_owned(),
        _ => k.to_owned(),
    };
    let (what, name, line) = match at {
        Some((n, true)) => ("section", shown(key, true), format!(" (line {n})")),
        Some((n, false))
            if text
                .lines()
                .nth(n - 1)
                .is_some_and(|l| l.trim_start().starts_with('[')) =>
        {
            ("section", format!("[{key}]"), format!(" (line {n})"))
        }
        Some((n, false)) => ("key", key.to_owned(), format!(" (line {n})")),
        None => ("key", key.to_owned(), String::new()),
    };
    let hint = match nearest(key) {
        Some(near) => format!("; did you mean `{}`?", shown(near, false)),
        None => format!("; the keys are {}", KEYS.join(", ")),
    };
    format!("unknown {what} `{name}`{line}{hint}")
}

/// The valid key closest to `key`, when it is close enough to be a typo.
fn nearest(key: &str) -> Option<&'static str> {
    let key = key.to_ascii_lowercase();
    KEYS.iter()
        .map(|k| (edits(&key, k), *k))
        .filter(|(d, k)| *d <= 2.max(k.len() / 4))
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k)
}

/// Levenshtein distance.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

fn dot() -> String {
    ".".to_owned()
}

fn yes() -> bool {
    true
}

impl EnvironmentManifest {
    /// Parse the TOML of an environment file into its manifest (the `detect`
    /// switch is dropped; use [`EnvironmentFile`] to keep it).
    ///
    /// # Errors
    ///
    /// When the text is not valid TOML for the schema.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        Ok(EnvironmentFile::from_toml(text)?.manifest)
    }

    /// The manifest as TOML, without comments.
    ///
    /// # Panics
    ///
    /// Never: the manifest is plain data.
    #[must_use]
    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("a manifest serialises")
    }

    /// `self` over `under`: entries of `self` win per key, entries only in
    /// `under` are kept. Scalars of `self` win when set.
    #[must_use]
    pub fn over(&self, under: &EnvironmentManifest) -> EnvironmentManifest {
        let mut out = under.clone();
        if self.image.is_some() {
            out.image.clone_from(&self.image);
        }
        if self.test.is_some() {
            out.test.clone_from(&self.test);
        }
        for t in &self.toolchains {
            out.toolchains
                .retain(|u| !(u.tool == t.tool && u.dir == t.dir));
            out.toolchains.push(t.clone());
        }
        for i in &self.installs {
            out.installs.retain(|u| u.dir != i.dir);
            out.installs.push(i.clone());
        }
        for s in &self.services {
            out.services.retain(|u| u.name != s.name);
            out.services.push(s.clone());
        }
        for r in &self.registries {
            if !out.registries.contains(r) {
                out.registries.push(r.clone());
            }
        }
        let r = &self.resources;
        let o = &mut out.resources;
        if r.memory.is_some() {
            o.memory.clone_from(&r.memory);
        }
        if r.cpus.is_some() {
            o.cpus = r.cpus;
        }
        if r.pids.is_some() {
            o.pids = r.pids;
        }
        if r.disk.is_some() {
            o.disk.clone_from(&r.disk);
        }
        out.normalise();
        out
    }

    /// Sort every list so equal manifests serialise identically.
    pub fn normalise(&mut self) {
        self.toolchains
            .sort_by(|a, b| (&a.dir, &a.tool).cmp(&(&b.dir, &b.tool)));
        self.toolchains.dedup();
        self.installs
            .sort_by(|a, b| (&a.dir, &a.cmd).cmp(&(&b.dir, &b.cmd)));
        self.installs.dedup();
        self.services.sort_by(|a, b| a.name.cmp(&b.name));
        self.services.dedup_by(|a, b| a.name == b.name);
        self.registries.sort();
        self.registries.dedup();
    }
}

/// Read `<root>/.orrery/environment.toml`, if there is one.
///
/// # Errors
///
/// When the file exists and cannot be read or parsed.
pub fn load(root: &Path) -> Result<Option<EnvironmentFile>, ManifestError> {
    let path = root.join(FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(ManifestError::Read { path, source }),
    };
    EnvironmentFile::from_toml(&text)
        .map(Some)
        .map_err(|e| ManifestError::Parse {
            path,
            message: e.message().to_owned(),
        })
}

/// The manifest a session uses: the repo's file over detection.
///
/// # Errors
///
/// When the repo's file exists and is invalid. A broken file is never
/// silently replaced by detection.
pub fn resolve(root: &Path) -> Result<Resolved, ManifestError> {
    match load(root)? {
        Some(file) if !file.detect => {
            let mut manifest = file.manifest;
            manifest.normalise();
            Ok(Resolved {
                manifest,
                source: Source::RepoFile,
            })
        }
        Some(file) => Ok(Resolved {
            manifest: file.manifest.over(&crate::detect::detect(root)),
            source: Source::RepoFileAndDetected,
        }),
        None => Ok(Resolved {
            manifest: crate::detect::detect(root),
            source: Source::Detected,
        }),
    }
}

/// A commented `.orrery/environment.toml` for a detected manifest: what the
/// agent proposes on a first run (decision 0006 §4). Byte-stable for a given
/// manifest, and it parses back to the same manifest.
#[must_use]
pub fn propose(m: &EnvironmentManifest) -> String {
    let mut m = m.clone();
    m.normalise();
    let mut s = String::new();
    s.push_str("# .orrery/environment.toml: how a session's container is set up.\n");
    s.push_str("# Proposed from what Orrery detected in this repo. Edit and commit it;\n");
    s.push_str("# this file wins over detection entry by entry.\n\n");
    s.push_str("# false: use only this file, never merge in what is detected.\n");
    s.push_str("detect = true\n");
    match &m.image {
        Some(image) => {
            let _ = writeln!(s, "image = {}", q(image));
        }
        None => s.push_str("# image = \"ghcr.io/kouji-dev/orrery-universal:2026.10\"\n"),
    }
    match &m.test {
        Some(test) => {
            let _ = writeln!(s, "test = {}", q(test));
        }
        None => s.push_str("# test = \"...\"\n"),
    }
    if !m.registries.is_empty() {
        let list: Vec<String> = m.registries.iter().map(|r| q(r)).collect();
        s.push_str("# Hosts the installs reach.\n");
        let _ = writeln!(s, "registries = [{}]", list.join(", "));
    }
    if !m.toolchains.is_empty() {
        s.push_str("\n# Toolchains, per directory (mise switches versions per directory).\n");
        for t in &m.toolchains {
            let _ = writeln!(
                s,
                "[[toolchain]]\ntool = {}\nversion = {}\ndir = {}\n",
                q(&t.tool),
                q(&t.version),
                q(&t.dir)
            );
        }
    }
    if !m.installs.is_empty() {
        if m.toolchains.is_empty() {
            s.push('\n');
        }
        s.push_str("# One install per package root; run once, then cached with the lockfiles.\n");
        for i in &m.installs {
            let _ = writeln!(s, "[[install]]\ndir = {}\ncmd = {}\n", q(&i.dir), q(&i.cmd));
        }
    }
    if !m.services.is_empty() {
        s.push_str("# Sidecar services, reachable on 127.0.0.1 from the session.\n");
        for svc in &m.services {
            let _ = writeln!(
                s,
                "[[service]]\nname = {}\nimage = {}",
                q(&svc.name),
                q(&svc.image)
            );
            if !svc.env.is_empty() {
                let env: Vec<String> = svc
                    .env
                    .iter()
                    .map(|(k, v)| format!("{} = {}", bare_or_q(k), q(v)))
                    .collect();
                let _ = writeln!(s, "env = {{ {} }}", env.join(", "));
            }
            s.push('\n');
        }
    }
    if m.resources.is_empty() {
        s.push_str("# Limits for this repo, capped by the instance.\n");
        s.push_str(
            "# [resources]\n# memory = \"4g\"\n# cpus = 2\n# pids = 1024\n# disk = \"20g\"\n",
        );
    } else {
        s.push_str("# Limits for this repo, capped by the instance.\n[resources]\n");
        if let Some(v) = &m.resources.memory {
            let _ = writeln!(s, "memory = {}", q(v));
        }
        if let Some(v) = m.resources.cpus {
            let _ = writeln!(s, "cpus = {v:?}");
        }
        if let Some(v) = m.resources.pids {
            let _ = writeln!(s, "pids = {v}");
        }
        if let Some(v) = &m.resources.disk {
            let _ = writeln!(s, "disk = {}", q(v));
        }
    }
    s
}

fn q(s: &str) -> String {
    toml::Value::String(s.to_owned()).to_string()
}

fn bare_or_q(k: &str) -> String {
    if !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        k.to_owned()
    } else {
        q(k)
    }
}
