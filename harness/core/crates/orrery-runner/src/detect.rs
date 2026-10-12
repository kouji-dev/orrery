//! Deterministic environment detection: files in, manifest out, no AI
//! (platform decision 0006 §3).
//!
//! The walk looks at each directory's file names and reads only the files a
//! rule names. A monorepo yields the union: one install per **package root**
//! (a directory with its own lockfile, or the outermost manifest of its
//! ecosystem), toolchains per directory, one test command chaining them.
//!
//! Versions come from, most explicit first: `.tool-versions` / `mise.toml`,
//! the ecosystem's own pin (`.nvmrc`, `.python-version`, `rust-toolchain`,
//! `go.mod`'s `go` line, `pom.xml`'s release, `global.json`…), then the
//! universal image's default. A defaulted version is dropped where a parent
//! directory pins the tool, because `mise` already applies the parent's pin
//! there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::manifest::{EnvironmentManifest, Install, Service, Toolchain};

/// Directories never descended into.
const SKIP: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "vendor",
    ".venv",
    "venv",
    "__pycache__",
    ".gradle",
    ".idea",
    ".vscode",
    ".next",
    ".nuxt",
    ".turbo",
    ".cache",
    "bin",
    "obj",
    ".mvn",
    ".tox",
    ".pytest_cache",
    "coverage",
    // Test fixtures are repositories in miniature, not package roots.
    "fixtures",
    "__fixtures__",
    "testdata",
];

/// How deep the walk goes below the root.
const MAX_DEPTH: usize = 6;

/// The universal image's default version per tool, used when nothing pins one.
const DEFAULTS: &[(&str, &str)] = &[
    ("node", "22"),
    ("python", "3.13"),
    ("java", "temurin-21"),
    ("go", "1.23"),
    ("rust", "stable"),
    ("dotnet", "8"),
    ("ruby", "3.3"),
    ("maven", "3.9"),
    ("gradle", "8"),
];

fn default_version(tool: &str) -> String {
    DEFAULTS
        .iter()
        .find(|(t, _)| *t == tool)
        .map_or("latest", |(_, v)| v)
        .to_owned()
}

/// One directory of the walk: its path relative to the root (`.` for the
/// root, `/`-separated) and the names of the files directly in it.
#[derive(Debug)]
struct Dir {
    rel: String,
    files: BTreeSet<String>,
}

impl Dir {
    fn has(&self, name: &str) -> bool {
        self.files.contains(name)
    }
    fn has_ext(&self, ext: &str) -> bool {
        self.files.iter().any(|f| f.ends_with(ext))
    }
    fn any(&self, names: &[&str]) -> bool {
        names.iter().any(|n| self.has(n))
    }
}

#[derive(Debug)]
struct Pin {
    tool: String,
    version: String,
    dir: String,
    explicit: bool,
}

#[derive(Default)]
struct Acc {
    pins: Vec<Pin>,
    installs: BTreeMap<String, String>,
    tests: Vec<(String, String)>,
    registries: BTreeSet<String>,
    services: Vec<Service>,
}

impl Acc {
    fn pin(&mut self, tool: &str, version: Option<String>, dir: &str) {
        let explicit = version.is_some();
        self.pins.push(Pin {
            tool: tool.to_owned(),
            version: version.unwrap_or_else(|| default_version(tool)),
            dir: dir.to_owned(),
            explicit,
        });
    }
    fn install(&mut self, dir: &str, cmd: impl Into<String>) {
        self.installs
            .entry(dir.to_owned())
            .or_insert_with(|| cmd.into());
    }
    fn test(&mut self, dir: &str, cmd: impl Into<String>) {
        self.tests.push((dir.to_owned(), cmd.into()));
    }
    fn registries(&mut self, hosts: &[&str]) {
        self.registries
            .extend(hosts.iter().map(|h| (*h).to_owned()));
    }
}

/// Scan `root` and return its environment manifest.
#[must_use]
pub fn detect(root: &Path) -> EnvironmentManifest {
    let mut dirs = Vec::new();
    walk(root, root, 0, &mut dirs);
    dirs.sort_by(|a, b| a.rel.cmp(&b.rel));
    let mut acc = Acc::default();
    for d in &dirs {
        node(root, d, &dirs, &mut acc);
        python(root, d, &dirs, &mut acc);
        rust(root, d, &dirs, &mut acc);
        go(root, d, &mut acc);
        maven(root, d, &dirs, &mut acc);
        gradle(root, d, &dirs, &mut acc);
        ruby(root, d, &dirs, &mut acc);
        dotnet(root, d, &dirs, &mut acc);
        version_files(root, d, &mut acc);
    }
    if let Some(d) = dirs.iter().find(|d| d.rel == ".") {
        compose(root, d, &mut acc);
    }
    devcontainer(root, &mut acc);
    finish(acc)
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<Dir>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files = BTreeSet::new();
    let mut subdirs = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            if !SKIP.contains(&name.as_str()) && depth < MAX_DEPTH {
                subdirs.push(e.path());
            }
            // `.devcontainer/` is read from the root directly.
        } else {
            files.insert(name);
        }
    }
    out.push(Dir {
        rel: rel_of(root, dir),
        files,
    });
    for s in subdirs {
        walk(root, &s, depth + 1, out);
    }
}

fn rel_of(root: &Path, dir: &Path) -> String {
    match dir.strip_prefix(root) {
        Ok(p) if p.as_os_str().is_empty() => ".".to_owned(),
        Ok(p) => p
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => ".".to_owned(),
    }
}

/// `true` when `anc` is a strict ancestor of `rel`.
fn is_ancestor(anc: &str, rel: &str) -> bool {
    if anc == rel {
        return false;
    }
    anc == "." || rel.starts_with(&format!("{anc}/"))
}

/// `true` when a strict ancestor of `d` satisfies `f`.
fn ancestor(dirs: &[Dir], d: &Dir, f: impl Fn(&Dir) -> bool) -> bool {
    dirs.iter().any(|a| is_ancestor(&a.rel, &d.rel) && f(a))
}

fn read(root: &Path, d: &Dir, name: &str) -> Option<String> {
    let path = if d.rel == "." {
        root.join(name)
    } else {
        root.join(&d.rel).join(name)
    };
    std::fs::read_to_string(path).ok()
}

/// The first line of a version file, trimmed, without a leading `v`.
fn version_file(root: &Path, d: &Dir, name: &str) -> Option<String> {
    if !d.has(name) {
        return None;
    }
    let text = read(root, d, name)?;
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))?;
    Some(line.trim_start_matches('v').to_owned())
}

/// `>=3.11,<4` → `3.11`; `^20.1` → `20.1`; `20.x` → `20`. The first version
/// number in a range, which is what a fresh install would pick at minimum.
fn first_version(range: &str) -> Option<String> {
    let start = range.find(|c: char| c.is_ascii_digit())?;
    let v: String = range[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let v = v.trim_end_matches('.').to_owned();
    (!v.is_empty()).then_some(v)
}

// ── Node ──────────────────────────────────────────────────────────────────

const NODE_LOCKS: &[&str] = &[
    "pnpm-lock.yaml",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];

fn node(root: &Path, d: &Dir, dirs: &[Dir], acc: &mut Acc) {
    if !d.has("package.json") {
        return;
    }
    let pkg: serde_json::Value = read(root, d, "package.json")
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let own_lock = d.any(NODE_LOCKS);
    let member = !own_lock
        && ancestor(dirs, d, |a| {
            a.any(NODE_LOCKS) || a.has("pnpm-workspace.yaml") || a.has("package.json")
        });
    let explicit = version_file(root, d, ".nvmrc")
        .or_else(|| version_file(root, d, ".node-version"))
        .filter(|v| !v.starts_with("lts"))
        .map(|v| first_version(&v).unwrap_or(v));
    if member {
        if explicit.is_some() {
            acc.pin("node", explicit, &d.rel);
        }
        return;
    }
    let engines = pkg
        .pointer("/engines/node")
        .and_then(|v| v.as_str())
        .and_then(first_version)
        .map(|v| v.split('.').next().unwrap_or(&v).to_owned());
    acc.pin("node", explicit.or(engines), &d.rel);

    let pm_field = pkg
        .get("packageManager")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let (pm, install) = if d.has("pnpm-lock.yaml") || pm_field.starts_with("pnpm@") {
        ("pnpm", "pnpm install --frozen-lockfile")
    } else if d.has("yarn.lock") || pm_field.starts_with("yarn@") {
        ("yarn", "yarn install --frozen-lockfile")
    } else if d.has("bun.lock") || d.has("bun.lockb") || pm_field.starts_with("bun@") {
        ("bun", "bun install --frozen-lockfile")
    } else if d.has("package-lock.json") || d.has("npm-shrinkwrap.json") {
        ("npm", "npm ci")
    } else {
        ("npm", "npm install")
    };
    if let Some((tool, v)) = pm_field.split_once('@') {
        if matches!(tool, "pnpm" | "yarn") {
            let v = v.split('+').next().unwrap_or(v);
            acc.pin(tool, Some(v.to_owned()), &d.rel);
        }
    }
    acc.install(&d.rel, install);
    let test = pkg
        .pointer("/scripts/test")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if !test.is_empty() && !test.contains("no test specified") {
        acc.test(&d.rel, format!("{pm} test"));
    }
    acc.registries(&["registry.npmjs.org"]);
    if pm == "yarn" {
        acc.registries(&["registry.yarnpkg.com"]);
    }
}

// ── Python ────────────────────────────────────────────────────────────────

const PY_ROOT_MARKERS: &[&str] = &[
    "uv.lock",
    "poetry.lock",
    "Pipfile",
    "Pipfile.lock",
    "requirements.txt",
];
const PY_MARKERS: &[&str] = &[
    "pyproject.toml",
    "uv.lock",
    "poetry.lock",
    "Pipfile",
    "Pipfile.lock",
    "requirements.txt",
    "setup.py",
];

fn python(root: &Path, d: &Dir, dirs: &[Dir], acc: &mut Acc) {
    if !d.any(PY_MARKERS) {
        return;
    }
    let is_root = d.any(PY_ROOT_MARKERS) || !ancestor(dirs, d, |a| a.any(PY_MARKERS));
    let explicit = version_file(root, d, ".python-version");
    if !is_root {
        if explicit.is_some() {
            acc.pin("python", explicit, &d.rel);
        }
        return;
    }
    let pyproject = read(root, d, "pyproject.toml").unwrap_or_default();
    let requires = pyproject.parse::<toml::Table>().ok().and_then(|t| {
        t.get("project")?
            .get("requires-python")?
            .as_str()
            .and_then(first_version)
    });
    acc.pin("python", explicit.or(requires), &d.rel);
    let (runner, install) = if d.has("uv.lock") {
        ("uv run ", "uv sync --frozen")
    } else if d.has("poetry.lock") {
        ("poetry run ", "poetry install --no-interaction")
    } else if d.has("Pipfile") || d.has("Pipfile.lock") {
        ("pipenv run ", "pipenv install --deploy")
    } else if d.has("requirements.txt") {
        ("", "pip install -r requirements.txt")
    } else {
        ("", "pip install -e .")
    };
    acc.install(&d.rel, install);
    let reqs = read(root, d, "requirements.txt").unwrap_or_default();
    let uses_pytest = pyproject.contains("pytest")
        || reqs.contains("pytest")
        || d.has("pytest.ini")
        || d.has("conftest.py");
    if uses_pytest {
        acc.test(&d.rel, format!("{runner}pytest"));
    }
    acc.registries(&["pypi.org", "files.pythonhosted.org"]);
}

// ── Rust ──────────────────────────────────────────────────────────────────

fn rust(root: &Path, d: &Dir, dirs: &[Dir], acc: &mut Acc) {
    if !d.has("Cargo.toml") {
        return;
    }
    let manifest = read(root, d, "Cargo.toml").unwrap_or_default();
    let is_workspace = manifest.lines().any(|l| l.trim() == "[workspace]");
    if !is_workspace && ancestor(dirs, d, |a| a.has("Cargo.toml")) {
        return;
    }
    let channel = read(root, d, "rust-toolchain.toml")
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| {
            t.get("toolchain")?
                .get("channel")?
                .as_str()
                .map(str::to_owned)
        })
        .or_else(|| version_file(root, d, "rust-toolchain"));
    acc.pin("rust", channel, &d.rel);
    acc.install(&d.rel, "cargo fetch");
    acc.test(&d.rel, "cargo test");
    acc.registries(&["index.crates.io", "static.crates.io"]);
}

// ── Go ────────────────────────────────────────────────────────────────────

fn go(root: &Path, d: &Dir, acc: &mut Acc) {
    if !d.has("go.mod") {
        return;
    }
    let gomod = read(root, d, "go.mod").unwrap_or_default();
    let version = gomod
        .lines()
        .find_map(|l| l.trim().strip_prefix("go ").map(|v| v.trim().to_owned()));
    acc.pin("go", version, &d.rel);
    acc.install(&d.rel, "go mod download");
    acc.test(&d.rel, "go test ./...");
    acc.registries(&["proxy.golang.org", "sum.golang.org"]);
}

// ── Java: Maven, Gradle ───────────────────────────────────────────────────

/// `1.8` → `8`; `17` → `17`.
fn java_major(v: &str) -> Option<String> {
    let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
    let v = v.strip_prefix("1.").unwrap_or(v);
    let major: String = v.chars().take_while(char::is_ascii_digit).collect();
    (!major.is_empty()).then_some(major)
}

fn xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find("</")? + start;
    Some(xml[start..end].trim())
}

fn maven(root: &Path, d: &Dir, dirs: &[Dir], acc: &mut Acc) {
    if !d.has("pom.xml") || ancestor(dirs, d, |a| a.has("pom.xml")) {
        return;
    }
    let pom = read(root, d, "pom.xml").unwrap_or_default();
    let version = [
        "maven.compiler.release",
        "release",
        "java.version",
        "maven.compiler.source",
    ]
    .iter()
    .find_map(|t| xml_tag(&pom, t).and_then(java_major))
    .map(|m| format!("temurin-{m}"));
    acc.pin("java", version, &d.rel);
    let mvn = if d.has("mvnw") {
        "./mvnw"
    } else {
        acc.pin("maven", None, &d.rel);
        "mvn"
    };
    acc.install(&d.rel, format!("{mvn} -B -q dependency:go-offline"));
    acc.test(&d.rel, format!("{mvn} -B test"));
    acc.registries(&["repo.maven.apache.org"]);
}

const GRADLE: &[&str] = &[
    "settings.gradle",
    "settings.gradle.kts",
    "build.gradle",
    "build.gradle.kts",
];

fn gradle(root: &Path, d: &Dir, dirs: &[Dir], acc: &mut Acc) {
    if !d.any(GRADLE) || ancestor(dirs, d, |a| a.any(GRADLE)) {
        return;
    }
    let text: String = GRADLE
        .iter()
        .filter_map(|f| read(root, d, f))
        .collect::<Vec<_>>()
        .join("\n");
    let version = gradle_java(&text).map(|m| format!("temurin-{m}"));
    acc.pin("java", version, &d.rel);
    let gw = if d.has("gradlew") {
        "./gradlew"
    } else {
        acc.pin("gradle", None, &d.rel);
        "gradle"
    };
    acc.install(&d.rel, format!("{gw} --no-daemon -q dependencies"));
    acc.test(&d.rel, format!("{gw} --no-daemon test"));
    acc.registries(&[
        "repo.maven.apache.org",
        "plugins.gradle.org",
        "services.gradle.org",
    ]);
}

fn gradle_java(text: &str) -> Option<String> {
    for key in [
        "JavaLanguageVersion.of(",
        "jvmToolchain(",
        "VERSION_",
        "sourceCompatibility",
    ] {
        if let Some(i) = text.find(key) {
            let rest = &text[i + key.len()..];
            let rest = rest.trim_start_matches([' ', '=', '\'', '"']);
            let rest = rest.strip_prefix("JavaVersion.VERSION_").unwrap_or(rest);
            let rest = rest.replacen('_', ".", 1);
            if let Some(m) = java_major(&rest) {
                return Some(m);
            }
        }
    }
    None
}

// ── Ruby ──────────────────────────────────────────────────────────────────

fn ruby(root: &Path, d: &Dir, dirs: &[Dir], acc: &mut Acc) {
    if !d.has("Gemfile") || ancestor(dirs, d, |a| a.has("Gemfile")) {
        return;
    }
    let gemfile = read(root, d, "Gemfile").unwrap_or_default();
    let version = version_file(root, d, ".ruby-version").or_else(|| {
        gemfile
            .lines()
            .find_map(|l| l.trim().strip_prefix("ruby ").and_then(first_version))
    });
    acc.pin("ruby", version, &d.rel);
    acc.install(&d.rel, "bundle install");
    let spec = root.join(&d.rel).join("spec").is_dir();
    acc.test(
        &d.rel,
        if spec {
            "bundle exec rspec"
        } else {
            "bundle exec rake test"
        },
    );
    acc.registries(&["rubygems.org"]);
}

// ── .NET ──────────────────────────────────────────────────────────────────

fn dotnet(root: &Path, d: &Dir, dirs: &[Dir], acc: &mut Acc) {
    let is_proj = d.has_ext(".csproj") || d.has_ext(".fsproj");
    let is_sln = d.has_ext(".sln");
    if !is_proj && !is_sln {
        return;
    }
    if ancestor(dirs, d, |a| {
        a.has_ext(".sln") || a.has_ext(".csproj") || a.has_ext(".fsproj")
    }) {
        return;
    }
    let sdk = read(root, d, "global.json")
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.pointer("/sdk/version")?.as_str().map(str::to_owned));
    let tfm = || {
        d.files
            .iter()
            .filter(|f| f.ends_with("proj"))
            .filter_map(|f| read(root, d, f))
            .find_map(|x| {
                let t = xml_tag(&x, "TargetFramework")?;
                let v = t.strip_prefix("net")?;
                v.split('.').next().map(str::to_owned)
            })
    };
    acc.pin("dotnet", sdk.or_else(tfm), &d.rel);
    acc.install(&d.rel, "dotnet restore");
    acc.test(&d.rel, "dotnet test");
    acc.registries(&["api.nuget.org"]);
}

// ── Explicit version files ────────────────────────────────────────────────

fn mise_tool(name: &str) -> &str {
    match name {
        "nodejs" => "node",
        "golang" => "go",
        other => other,
    }
}

fn version_files(root: &Path, d: &Dir, acc: &mut Acc) {
    if let Some(text) = read(root, d, ".tool-versions").filter(|_| d.has(".tool-versions")) {
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let mut parts = line.split_whitespace();
            if let (Some(tool), Some(version)) = (parts.next(), parts.next()) {
                acc.pin(mise_tool(tool), Some(version.to_owned()), &d.rel);
            }
        }
    }
    for name in ["mise.toml", ".mise.toml"] {
        if !d.has(name) {
            continue;
        }
        let Some(table) = read(root, d, name).and_then(|t| t.parse::<toml::Table>().ok()) else {
            continue;
        };
        let Some(tools) = table.get("tools").and_then(|t| t.as_table()) else {
            continue;
        };
        for (tool, v) in tools {
            let version = match v {
                toml::Value::String(s) => Some(s.clone()),
                toml::Value::Array(a) => a.first().and_then(|x| x.as_str()).map(str::to_owned),
                toml::Value::Table(t) => {
                    t.get("version").and_then(|x| x.as_str()).map(str::to_owned)
                }
                _ => None,
            };
            if let Some(version) = version {
                acc.pin(mise_tool(tool), Some(version), &d.rel);
            }
        }
    }
}

// ── Services: docker compose ──────────────────────────────────────────────

const COMPOSE: &[&str] = &[
    "compose.yaml",
    "compose.yml",
    "docker-compose.yml",
    "docker-compose.yaml",
];

fn compose(root: &Path, d: &Dir, acc: &mut Acc) {
    let Some(text) = COMPOSE
        .iter()
        .find(|f| d.has(f))
        .and_then(|f| read(root, d, f))
    else {
        return;
    };
    let Ok(doc) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text) else {
        return;
    };
    let Some(services) = doc.get("services").and_then(|s| s.as_mapping()) else {
        return;
    };
    for (name, svc) in services {
        let (Some(name), Some(image)) = (name.as_str(), svc.get("image").and_then(|i| i.as_str()))
        else {
            continue; // built from source: that is the app, not a sidecar
        };
        let mut env = BTreeMap::new();
        match svc.get("environment") {
            Some(serde_yaml_ng::Value::Mapping(m)) => {
                for (k, v) in m {
                    if let Some(k) = k.as_str() {
                        env.insert(k.to_owned(), yaml_scalar(v));
                    }
                }
            }
            Some(serde_yaml_ng::Value::Sequence(items)) => {
                for item in items.iter().filter_map(|i| i.as_str()) {
                    let (k, v) = item.split_once('=').unwrap_or((item, ""));
                    env.insert(k.to_owned(), v.to_owned());
                }
            }
            _ => {}
        }
        acc.services.push(Service {
            name: name.to_owned(),
            image: image.to_owned(),
            env,
        });
    }
}

fn yaml_scalar(v: &serde_yaml_ng::Value) -> String {
    match v {
        serde_yaml_ng::Value::String(s) => s.clone(),
        serde_yaml_ng::Value::Bool(b) => b.to_string(),
        serde_yaml_ng::Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

// ── devcontainer.json ─────────────────────────────────────────────────────

fn devcontainer(root: &Path, acc: &mut Acc) {
    let text = [".devcontainer/devcontainer.json", ".devcontainer.json"]
        .iter()
        .find_map(|p| std::fs::read_to_string(root.join(p)).ok());
    let Some(text) = text else { return };
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(&strip_jsonc(&text)) else {
        return;
    };
    if let Some(features) = doc.get("features").and_then(|f| f.as_object()) {
        for (id, opts) in features {
            let name = id.rsplit('/').next().unwrap_or(id);
            let tool = name.split(':').next().unwrap_or(name);
            let tool = match tool {
                "node" | "python" | "go" | "rust" | "ruby" | "dotnet" | "java" => tool,
                _ => continue,
            };
            let version = opts
                .get("version")
                .and_then(|v| v.as_str())
                .filter(|v| !matches!(*v, "latest" | "lts" | "none" | "os-provided"))
                .map(|v| {
                    if tool == "java" {
                        format!("temurin-{}", java_major(v).unwrap_or_else(|| v.to_owned()))
                    } else {
                        v.to_owned()
                    }
                });
            if version.is_some() {
                acc.pin(tool, version, ".");
            }
        }
    }
    let cmd = match doc.get("postCreateCommand") {
        Some(serde_json::Value::String(s)) => Some(s.clone()),
        Some(serde_json::Value::Array(a)) => Some(
            a.iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => None,
    };
    if let Some(cmd) = cmd.filter(|c| !c.trim().is_empty()) {
        // The repo's own word beats detection (decision 0006 §4).
        acc.installs.insert(".".to_owned(), cmd);
    }
}

/// JSON with comments and trailing commas → JSON.
fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                out.push(c);
            }
            '/' if chars.peek() == Some(&'/') => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            }
            _ => out.push(c),
        }
    }
    // Trailing commas: `,` followed by whitespace then `}` or `]`.
    let mut cleaned = String::with_capacity(out.len());
    let bytes: Vec<char> = out.chars().collect();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if in_str {
            cleaned.push(c);
            if c == '\\' && i + 1 < bytes.len() {
                cleaned.push(bytes[i + 1]);
                i += 1;
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
            cleaned.push(c);
        } else if c == ',' {
            let next = bytes[i + 1..].iter().find(|n| !n.is_whitespace());
            if !matches!(next, Some('}' | ']')) {
                cleaned.push(c);
            }
        } else {
            cleaned.push(c);
        }
        i += 1;
    }
    cleaned
}

// ── Union ─────────────────────────────────────────────────────────────────

fn finish(acc: Acc) -> EnvironmentManifest {
    let Acc {
        pins,
        installs,
        tests,
        registries,
        services,
    } = acc;
    // Per (tool, dir): explicit beats defaulted; the last explicit one wins
    // (`.tool-versions` / `mise.toml` are read after the ecosystem's file).
    let mut by_key: BTreeMap<(String, String), &Pin> = BTreeMap::new();
    for p in &pins {
        let key = (p.dir.clone(), p.tool.clone());
        match by_key.get(&key) {
            Some(existing) if existing.explicit && !p.explicit => {}
            _ => {
                by_key.insert(key, p);
            }
        }
    }
    let mut toolchains = Vec::new();
    for ((dir, tool), p) in &by_key {
        if !p.explicit {
            // A parent's pin (explicit or the same default) already applies here.
            let covered = by_key.iter().any(|((adir, atool), a)| {
                atool == tool && is_ancestor(adir, dir) && (a.explicit || a.version == p.version)
            });
            if covered {
                continue;
            }
        }
        toolchains.push(Toolchain {
            tool: tool.clone(),
            version: p.version.clone(),
            dir: dir.clone(),
        });
    }
    let test = match tests.as_slice() {
        [] => None,
        [(dir, cmd)] if dir == "." => Some(cmd.clone()),
        [(dir, cmd)] => Some(format!("cd {dir} && {cmd}")),
        many => Some(
            many.iter()
                .map(|(dir, cmd)| {
                    if dir == "." {
                        format!("({cmd})")
                    } else {
                        format!("(cd {dir} && {cmd})")
                    }
                })
                .collect::<Vec<_>>()
                .join(" && "),
        ),
    };
    let mut m = EnvironmentManifest {
        image: None,
        test,
        registries: registries.into_iter().collect(),
        toolchains,
        installs: installs
            .into_iter()
            .map(|(dir, cmd)| Install { dir, cmd })
            .collect(),
        services,
        resources: crate::manifest::Resources::default(),
    };
    m.normalise();
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_version_reads_ranges() {
        assert_eq!(first_version(">=3.11,<4").as_deref(), Some("3.11"));
        assert_eq!(first_version("^20.1.0").as_deref(), Some("20.1.0"));
        assert_eq!(first_version("20.x").as_deref(), Some("20"));
        assert_eq!(first_version("lts"), None);
    }

    #[test]
    fn java_major_reads_old_and_new() {
        assert_eq!(java_major("1.8").as_deref(), Some("8"));
        assert_eq!(java_major("17").as_deref(), Some("17"));
        assert_eq!(
            gradle_java("java { toolchain { languageVersion = JavaLanguageVersion.of(21) } }")
                .as_deref(),
            Some("21")
        );
        assert_eq!(
            gradle_java("sourceCompatibility = JavaVersion.VERSION_17").as_deref(),
            Some("17")
        );
    }

    #[test]
    fn jsonc_is_stripped() {
        let text = "{\n // c\n \"a\": \"x // not a comment\", /* b */\n \"b\": [1,2,],\n}";
        let v: serde_json::Value = serde_json::from_str(&strip_jsonc(text)).unwrap();
        assert_eq!(v["a"], "x // not a comment");
        assert_eq!(v["b"][1], 2);
    }
}
