//! Installing from a GitHub repository (decision 0104 §6–§8).
//!
//! # The scan, without downloading a zip
//!
//! - **Releases**: the release list's asset names, parsed by [`ZipName`], give
//!   each extension's versions, targets and language. Assets that are not
//!   extension zips are ignored.
//! - **Code**: the default branch's tree (one recursive listing) finds every
//!   `orrery.toml`; each is read raw (raw reads do not count against the API
//!   limit).
//! - **Joined** per id: [`Availability`] — a zip for this machine, in the code
//!   only, or released for other targets only.
//!
//! Orrery's own resolve the same way, against one release of `orrery-releases`
//! ([`builtin`]), with no code scan.
//!
//! # Then the install
//!
//! Download the zip and the release's `SHA256SUMS`; check the hash; unpack;
//! refuse when the `orrery.toml` inside disagrees with the name (id, version,
//! language) or the target is not this machine's. Consent, placement and the
//! receipt are [`crate::Installer`]'s, as for every source. Nothing runs here.
//!
//! # Limits
//!
//! - GitHub only; another host needs its own scan.
//! - Unauthenticated, GitHub allows 60 API calls an hour; a scan costs two (one
//!   for a built-in). A token (`GITHUB_TOKEN`, else `gh auth token`) raises it
//!   and opens private repositories; it is sent, never stored.
//! - The first 100 releases only, and a recursive tree GitHub truncates (very
//!   large repositories) may miss a manifest.
//! - A private repository's zips are fetched by their browser URL, which a token
//!   does not open: such an install fails at the download.
//! - Installing from source (a `node` or `python` extension with no release) is
//!   not built yet: it refuses, naming the two routes that work.

use std::path::Path;

use orrery_ext_api::{ExtensionManifest, RuntimeKind};
use semver::Version;
use sha2::{Digest, Sha256};

use crate::error::RegistryError;
use crate::source::Source;
use crate::zipname::{ZipName, is_compiled};

/// The GitHub REST API.
pub const API: &str = "https://api.github.com";
/// Where a file is read raw.
pub const RAW: &str = "https://raw.githubusercontent.com";
/// Where Orrery's own extensions are released (decision 0104 §3).
pub const RELEASES: (&str, &str) = ("kouji-dev", "orrery-releases");
/// The checksum file every release carries next to its zips.
pub const SUMS: &str = "SHA256SUMS";

/// A blocking GET that reports the status, so a rate limit can be told from a
/// missing repository. `Err` is a transport failure only.
pub trait GitHubHttp: Send + Sync {
    /// GET `url`, with `Authorization: Bearer <token>` when one is given.
    ///
    /// # Errors
    ///
    /// A sentence saying why there was no answer at all.
    fn get(&self, url: &str, token: Option<&str>) -> Result<(u16, Vec<u8>), String>;
}

/// The GitHub this install talks to. Every field is injectable: tests point
/// `api` and `raw` at recorded answers and never open a socket.
pub struct GitHub<'a> {
    /// The transport.
    pub http: &'a dyn GitHubHttp,
    /// The API base, [`API`] by default.
    pub api: String,
    /// The raw-file base, [`RAW`] by default.
    pub raw: String,
    /// A token, sent and never stored.
    pub token: Option<String>,
    /// This machine's target triple, [`this_target`] by default.
    pub target: String,
}

/// One extension zip in a release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Released {
    /// Its parsed name.
    pub zip: ZipName,
    /// The file name, as released.
    pub file: String,
    /// Where it downloads from.
    pub url: String,
    /// The release's tag.
    pub tag: String,
    /// The release's `SHA256SUMS`, when it has one.
    pub sums: Option<String>,
}

/// One `orrery.toml` on the default branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InCode {
    /// Its path in the repository.
    pub path: String,
    /// The version it says.
    pub version: Version,
    /// Its languages, in the default order.
    pub langs: Vec<String>,
    /// `[extension] hidden`.
    pub hidden: bool,
}

/// One extension the scan found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Its id.
    pub id: String,
    /// Every zip released for it, newest release first.
    pub released: Vec<Released>,
    /// Its manifest in the code, when there is one.
    pub code: Option<InCode>,
}

/// What a found extension comes to on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability<'a> {
    /// A zip for this machine: its target, else platform-free.
    Here(&'a Released),
    /// In the code, not released (at the version asked).
    CodeOnly(&'a InCode),
    /// Released, but for other targets only.
    OtherTargets {
        /// The newest such version.
        version: Version,
        /// The targets it exists for.
        targets: Vec<String>,
    },
}

/// What a repository holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scan {
    /// `owner/repo`.
    pub repo: String,
    /// Every extension, by id.
    pub found: Vec<Found>,
    /// Manifests in the code that did not parse, each naming its file.
    pub problems: Vec<String>,
}

/// This machine's target triple, as Orrery's releases name them (0099 §8).
// shortcut: built from OS/arch, not the build's own triple; linux always reads musl (what Orrery ships). Upgrade with a build.rs TARGET when another libc ships.
#[must_use]
pub fn this_target() -> String {
    let arch = std::env::consts::ARCH;
    match std::env::consts::OS {
        "windows" => format!("{arch}-pc-windows-msvc"),
        "macos" => format!("{arch}-apple-darwin"),
        "linux" => format!("{arch}-unknown-linux-musl"),
        os => format!("{arch}-unknown-{os}"),
    }
}

/// `GITHUB_TOKEN`, else what `gh auth token` prints; `None` when neither has
/// one. Read per install, never written anywhere.
#[must_use]
pub fn token() -> Option<String> {
    if let Ok(t) = std::env::var("GITHUB_TOKEN")
        && !t.trim().is_empty()
    {
        return Some(t.trim().to_owned());
    }
    let out = orrery_ext_api::proc::command("gh")
        .args(["auth", "token"])
        .output()
        .ok()?;
    let t = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !t.is_empty()).then_some(t)
}

/// One of Orrery's own, at the running version: `orrery-releases`, release
/// `harness-v<version>` (decision 0104 §6). A built-in never installs at
/// another version (0098 §2).
///
/// # Errors
///
/// [`RegistryError::SourceSyntax`] when `version` is not a semver.
pub fn builtin(id: &str, version: &str) -> Result<Source, RegistryError> {
    let parsed = Version::parse(version).map_err(|e| RegistryError::SourceSyntax {
        input: format!("{id}@{version}"),
        message: format!("the running Orrery's version is not a semver: {e}"),
    })?;
    Ok(Source::GitHub {
        owner: RELEASES.0.to_owned(),
        repo: RELEASES.1.to_owned(),
        id: Some(id.to_owned()),
        version: Some(parsed),
        tag: Some(format!("harness-v{version}")),
    })
}

/// Zip names that are an `orrery` binary archive ending in a target
/// (`orrery-0.2.1-x86_64-pc-windows-msvc.zip`), not an extension.
// shortcut: an ABI word list; a real extension language named like one is skipped. Drop it if binaries stop being `.zip`.
const NOT_A_LANG: [&str; 5] = ["msvc", "gnu", "musl", "darwin", "gnueabihf"];

impl<'a> GitHub<'a> {
    /// GitHub itself, with the token from [`token`] and [`this_target`].
    #[must_use]
    pub fn new(http: &'a dyn GitHubHttp) -> Self {
        Self {
            http,
            api: API.to_owned(),
            raw: RAW.to_owned(),
            token: token(),
            target: this_target(),
        }
    }

    /// GET, turning GitHub's refusals into errors that say what to do.
    /// `Ok(None)`: 404 (or 409, an empty repository).
    fn get(&self, repo: &str, url: &str) -> Result<Option<Vec<u8>>, RegistryError> {
        let fail = |message: String| RegistryError::Fetch {
            id: repo.to_owned(),
            origin: url.to_owned(),
            message,
        };
        let (status, body) = self
            .http
            .get(url, self.token.as_deref())
            .map_err(|e| fail(format!("{e}; check the network")))?;
        let text = || String::from_utf8_lossy(&body).to_lowercase();
        match status {
            200 => Ok(Some(body)),
            404 | 409 => Ok(None),
            429 => Err(fail(rate_limited(self.token.is_some()))),
            403 if text().contains("rate limit") => Err(fail(rate_limited(self.token.is_some()))),
            401 | 403 => Err(fail(format!(
                "HTTP {status}: GitHub refused the request; set GITHUB_TOKEN or run \
                 `gh auth login` with access to {repo}"
            ))),
            other => Err(fail(format!(
                "HTTP {other} from GitHub; try again, or check https://www.githubstatus.com"
            ))),
        }
    }

    fn json(&self, repo: &str, url: &str) -> Result<Option<serde_json::Value>, RegistryError> {
        self.get(repo, url)?
            .map(|b| {
                serde_json::from_slice(&b).map_err(|e| RegistryError::Fetch {
                    id: repo.to_owned(),
                    origin: url.to_owned(),
                    message: format!("GitHub answered something that is not JSON: {e}"),
                })
            })
            .transpose()
    }

    /// Scan `owner/repo`: its releases (or the one at `tag`, which skips the
    /// code) and its default branch's manifests.
    ///
    /// # Errors
    ///
    /// The network, a rate limit (naming the fix), or a repository (or tag)
    /// that does not exist.
    pub fn scan(&self, owner: &str, repo: &str, tag: Option<&str>) -> Result<Scan, RegistryError> {
        let name = format!("{owner}/{repo}");
        let base = format!("{}/repos/{name}", self.api.trim_end_matches('/'));
        let missing = |what: String| RegistryError::Fetch {
            id: name.clone(),
            origin: format!("github:{name}"),
            message: what,
        };

        let releases: Vec<serde_json::Value> = match tag {
            Some(tag) => {
                let url = format!("{base}/releases/tags/{tag}");
                vec![self.json(&name, &url)?.ok_or_else(|| {
                    missing(format!(
                        "there is no release `{tag}`; this Orrery's extensions are not \
                         published yet, or the release was removed. Update Orrery \
                         (https://getorrery.dev) or install from a path"
                    ))
                })?]
            }
            None => {
                // shortcut: the first 100 releases only; page when a repository outgrows it.
                let url = format!("{base}/releases?per_page=100");
                match self.json(&name, &url)? {
                    Some(serde_json::Value::Array(list)) => list,
                    Some(_) => Vec::new(),
                    None => {
                        return Err(missing(
                            "no such repository, or it is private: check the name, or set \
                             GITHUB_TOKEN or run `gh auth login`"
                                .to_owned(),
                        ));
                    }
                }
            }
        };

        let mut found: Vec<Found> = Vec::new();
        let entry = |found: &mut Vec<Found>, id: &str| -> usize {
            if let Some(i) = found.iter().position(|f| f.id == id) {
                return i;
            }
            found.push(Found {
                id: id.to_owned(),
                released: Vec::new(),
                code: None,
            });
            found.len() - 1
        };

        for release in releases.iter().filter(|r| r["draft"] != true) {
            let tag = release["tag_name"].as_str().unwrap_or_default().to_owned();
            let assets = release["assets"].as_array().cloned().unwrap_or_default();
            let asset = |a: &serde_json::Value| {
                (
                    a["name"].as_str().unwrap_or_default().to_owned(),
                    a["browser_download_url"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                )
            };
            let sums = assets
                .iter()
                .map(asset)
                .find(|(n, _)| n == SUMS)
                .map(|(_, u)| u);
            for (file, url) in assets.iter().map(asset) {
                let Ok(zip) = ZipName::parse(&file) else {
                    continue;
                };
                if NOT_A_LANG.contains(&zip.lang.as_str()) {
                    continue;
                }
                let i = entry(&mut found, &zip.id);
                found[i].released.push(Released {
                    zip,
                    file,
                    url,
                    tag: tag.clone(),
                    sums: sums.clone(),
                });
            }
        }

        let mut problems = Vec::new();
        if tag.is_none() {
            let url = format!("{base}/git/trees/HEAD?recursive=1");
            let paths: Vec<String> = self
                .json(&name, &url)?
                .and_then(|t| t["tree"].as_array().cloned())
                .unwrap_or_default()
                .iter()
                .filter(|e| e["type"] == "blob")
                .filter_map(|e| e["path"].as_str().map(ToOwned::to_owned))
                .filter(|p| {
                    (p == "orrery.toml" || p.ends_with("/orrery.toml"))
                        && !p.contains("node_modules/")
                })
                .collect();
            for path in paths {
                let raw = format!("{}/{name}/HEAD/{path}", self.raw.trim_end_matches('/'));
                let Some(bytes) = self.get(&name, &raw)? else {
                    continue;
                };
                match ExtensionManifest::from_toml_str(
                    &String::from_utf8_lossy(&bytes),
                    format!("github:{name}/{path}"),
                ) {
                    Ok(m) => {
                        let i = entry(&mut found, m.name.as_str());
                        found[i].code = Some(InCode {
                            path,
                            version: m.version.clone(),
                            langs: languages(&m),
                            hidden: m.hidden,
                        });
                    }
                    Err(e) => problems.push(e.to_string()),
                }
            }
        }

        for f in &mut found {
            f.released.sort_by(|a, b| b.zip.version.cmp(&a.zip.version));
        }
        found.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(Scan {
            repo: name,
            found,
            problems,
        })
    }

    /// Resolve `source` to one zip, download and verify it, and unpack it into
    /// `into`. Returns the zip's file name.
    ///
    /// # Errors
    ///
    /// Everything [`GitHub::scan`], [`Scan::pick`], [`refusal`] and
    /// [`GitHub::fetch_zip`] return.
    pub fn stage(&self, source: &Source, into: &Path) -> Result<String, RegistryError> {
        let Source::GitHub {
            owner,
            repo,
            id,
            version,
            tag,
        } = source
        else {
            return Err(RegistryError::SourceSyntax {
                input: source.label(),
                message: "not a GitHub source".to_owned(),
            });
        };
        let scan = self.scan(owner, repo, tag.as_deref())?;
        let found = scan.pick(id.as_deref())?;
        match found.availability(&self.target, version.as_ref())? {
            Availability::Here(zip) => {
                self.fetch_zip(&scan.repo, zip, into)?;
                Ok(zip.file.clone())
            }
            other => Err(refusal(&scan.repo, found, &other, &self.target)),
        }
    }

    /// Download `zip` and its release's `SHA256SUMS`, check the hash, unpack
    /// into `into`, and check the manifest inside against the name.
    ///
    /// # Errors
    ///
    /// No `SHA256SUMS`, no line for the zip, [`RegistryError::HashMismatch`], a
    /// bad archive, or [`RegistryError::Rejected`] for a manifest that is not
    /// what the name says.
    pub fn fetch_zip(&self, repo: &str, zip: &Released, into: &Path) -> Result<(), RegistryError> {
        let id = zip.zip.id.clone();
        let fail = |message: String| RegistryError::Fetch {
            id: id.clone(),
            origin: zip.url.clone(),
            message,
        };
        let sums_url = zip.sums.as_deref().ok_or_else(|| {
            fail(format!(
                "release `{}` of {repo} has no {SUMS}, so the zip cannot be checked; its \
                 author must publish one beside the zips (decision 0104 §1)",
                zip.tag
            ))
        })?;
        let sums = self
            .get(repo, sums_url)?
            .ok_or_else(|| fail(format!("{sums_url} is listed but not there")))?;
        let expected =
            expected_sha256(&String::from_utf8_lossy(&sums), &zip.file).ok_or_else(|| {
                fail(format!(
                    "{SUMS} of release `{}` has no line for {}; its author must regenerate it",
                    zip.tag, zip.file
                ))
            })?;
        let bytes = self
            .get(repo, &zip.url)?
            .ok_or_else(|| fail("the zip is listed but not there".to_owned()))?;
        unpack_checked(
            &zip.zip,
            &bytes,
            Some(&expected),
            &self.target,
            into,
            &zip.url,
        )
    }
}

/// Check `bytes` against `expected` (a `SHA256SUMS` hash; `None` skips the
/// check), unpack into `into`, and refuse when the `orrery.toml` inside is not
/// what the zip's name says (0104 §8). One check for a downloaded zip and a
/// zip on disk (`orrery install ./x-1.0.0-node.zip`).
///
/// # Errors
///
/// [`RegistryError::HashMismatch`], a bad archive, or
/// [`RegistryError::Rejected`] for a manifest that disagrees with the name.
pub fn unpack_checked(
    name: &ZipName,
    bytes: &[u8],
    expected: Option<&str>,
    target: &str,
    into: &Path,
    origin: &str,
) -> Result<(), RegistryError> {
    if let Some(expected) = expected {
        let actual = hex::encode(Sha256::digest(bytes));
        if actual != expected.to_ascii_lowercase() {
            return Err(RegistryError::HashMismatch {
                id: name.id.clone(),
                expected: expected.to_owned(),
                actual,
            });
        }
    }
    std::fs::create_dir_all(into).map_err(|e| RegistryError::io(into, &e))?;
    crate::artifact::unpack_zip(bytes, into).map_err(|message| RegistryError::Fetch {
        id: name.id.clone(),
        origin: origin.to_owned(),
        message,
    })?;
    check_unpacked(name, target, into)
}

fn rate_limited(had_token: bool) -> String {
    if had_token {
        "GitHub's rate limit for this token is used up (5000 requests an hour); wait \
         for it to reset, or use another token"
            .to_owned()
    } else {
        "GitHub's rate limit is used up (60 requests an hour without a token); set \
         GITHUB_TOKEN or run `gh auth login`"
            .to_owned()
    }
}

/// The hash `SHA256SUMS` gives `file`: lines `<hex>  <name>` (or `*<name>`).
#[must_use]
pub fn expected_sha256(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        (name.trim().trim_start_matches('*') == file).then(|| hash.to_ascii_lowercase())
    })
}

/// A manifest's languages in the default order, or the one its `runtime`
/// stands for (`process`/`native` → `rust`, as the release packs them).
fn languages(m: &ExtensionManifest) -> Vec<String> {
    let langs = m.languages();
    if !langs.is_empty() {
        return langs.into_iter().map(ToOwned::to_owned).collect();
    }
    vec![match &m.runtime {
        RuntimeKind::Process | RuntimeKind::Native => "rust".to_owned(),
        other => other.to_string(),
    }]
}

/// Whether `m` is written in `lang`.
fn speaks(m: &ExtensionManifest, lang: &str) -> bool {
    if !m.langs.is_empty() {
        return m.langs.contains_key(lang);
    }
    if is_compiled(lang) {
        matches!(m.runtime, RuntimeKind::Process | RuntimeKind::Native)
    } else {
        m.runtime.to_string() == lang
    }
}

/// The unpacked zip's `orrery.toml` must be what its name says (0104 §8).
fn check_unpacked(name: &ZipName, target: &str, dir: &Path) -> Result<(), RegistryError> {
    let reject = |message: String| RegistryError::Rejected {
        id: name.id.clone(),
        message,
    };
    let path = dir.join(crate::install::MANIFEST_FILE);
    let m = ExtensionManifest::from_path(&path).map_err(|e| {
        reject(format!(
            "{name} holds no readable orrery.toml at its root ({e}); its author must repack it \
             (`orrery ext pack`)"
        ))
    })?;
    let mut wrong = Vec::new();
    if m.name.as_str() != name.id {
        wrong.push(format!("id `{}`", m.name));
    }
    if m.version != name.version {
        wrong.push(format!("version {}", m.version));
    }
    if !speaks(&m, &name.lang) {
        wrong.push(format!("language {}", languages(&m).join(", ")));
    }
    match (&name.target, is_compiled(&name.lang)) {
        (Some(t), true) if t == target => {}
        (None, false) => {}
        (t, _) => wrong.push(format!(
            "target {} (this machine is {target})",
            t.as_deref().unwrap_or("none")
        )),
    }
    if wrong.is_empty() {
        return Ok(());
    }
    Err(reject(format!(
        "{name} does not match the manifest inside it, which says {}; refused. Its author \
         must rename or repack the zip",
        wrong.join(", ")
    )))
}

/// Rank for picking among same-version zips: compiled, node, python, the rest.
fn rank(lang: &str) -> u8 {
    match lang {
        l if is_compiled(l) => 0,
        "node" => 1,
        "python" => 2,
        _ => 3,
    }
}

impl Found {
    /// Never listed, shown or suggested; installed only by `#id` (0104 §4).
    #[must_use]
    pub fn hidden(&self) -> bool {
        self.code.as_ref().is_some_and(|c| c.hidden)
    }

    /// What this extension comes to on `target`, at `version` or the newest.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Fetch`] when `version` is neither released nor in the
    /// code, naming the versions there are.
    pub fn availability(
        &self,
        target: &str,
        version: Option<&Version>,
    ) -> Result<Availability<'_>, RegistryError> {
        let at: Vec<&Released> = self
            .released
            .iter()
            .filter(|r| version.is_none_or(|v| &r.zip.version == v))
            .collect();
        let here = at
            .iter()
            .filter(|r| match &r.zip.target {
                Some(t) => t == target && is_compiled(&r.zip.lang),
                None => !is_compiled(&r.zip.lang),
            })
            .min_by(|a, b| {
                b.zip
                    .version
                    .cmp(&a.zip.version)
                    .then(rank(&a.zip.lang).cmp(&rank(&b.zip.lang)))
            });
        if let Some(r) = here {
            return Ok(Availability::Here(r));
        }
        if let Some(newest) = at.first() {
            let mut targets: Vec<String> = at
                .iter()
                .filter(|r| r.zip.version == newest.zip.version)
                .filter_map(|r| r.zip.target.clone())
                .collect();
            targets.sort();
            targets.dedup();
            return Ok(Availability::OtherTargets {
                version: newest.zip.version.clone(),
                targets,
            });
        }
        if let Some(code) = &self.code
            && version.is_none_or(|v| &code.version == v)
        {
            return Ok(Availability::CodeOnly(code));
        }
        let mut have: Vec<String> = self
            .released
            .iter()
            .map(|r| r.zip.version.to_string())
            .collect();
        have.dedup();
        Err(RegistryError::Fetch {
            id: self.id.clone(),
            origin: "the repository's releases".to_owned(),
            message: format!(
                "no release at {}; released: {}",
                version.map_or_else(String::new, ToString::to_string),
                if have.is_empty() {
                    "none".to_owned()
                } else {
                    have.join(", ")
                }
            ),
        })
    }
}

impl Scan {
    /// The extension `id` names (hidden ones included), or the only visible one.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Rejected`] when there is none, `id` is not there, or
    /// several are and `id` is `None` — naming each as `#id`.
    pub fn pick(&self, id: Option<&str>) -> Result<&Found, RegistryError> {
        let reject = |message: String| RegistryError::Rejected {
            id: self.repo.clone(),
            message,
        };
        let visible: Vec<&Found> = self.found.iter().filter(|f| !f.hidden()).collect();
        let names = || {
            visible
                .iter()
                .map(|f| format!("orrery install github:{}#{}", self.repo, f.id))
                .collect::<Vec<_>>()
                .join("; ")
        };
        if let Some(id) = id {
            return self.found.iter().find(|f| f.id == id).ok_or_else(|| {
                reject(if visible.is_empty() {
                    format!("holds no extension `{id}`, and no other")
                } else {
                    format!("holds no extension `{id}`; it has: {}", names())
                })
            });
        }
        match visible[..] {
            [one] => Ok(one),
            [] => Err(reject(
                "holds no extension: no release asset named `<id>-<version>[-<target>]-<lang>.zip` \
                 and no orrery.toml on its default branch. Ask its author to publish a release \
                 (decision 0104 §1)"
                    .to_owned(),
            )),
            _ => Err(reject(format!(
                "holds {} extensions; pick one: {}",
                visible.len(),
                names()
            ))),
        }
    }
}

/// The error for an extension with no zip for this machine.
#[must_use]
pub fn refusal(repo: &str, found: &Found, why: &Availability<'_>, target: &str) -> RegistryError {
    let message = match why {
        Availability::Here(_) => "is installable".to_owned(),
        Availability::OtherTargets { version, targets } => format!(
            "{version} is released for {} only, not this machine ({target}); a compiled \
             extension is never built on install. Ask its author (https://github.com/{repo}) \
             to release a {target} zip",
            targets.join(", ")
        ),
        Availability::CodeOnly(code) => {
            let lang = code.langs.first().map_or("none", String::as_str);
            if lang == "node" || lang == "python" {
                // shortcut: no install from source yet (0104 §2: a node bundle, a python sparse clone with a lockfile); build it with plan 46 step 5's source installer.
                format!(
                    "{} is in the code ({}) but not released, and installing a {lang} \
                     extension from source is not built yet. Ask its author to publish a \
                     release zip, or clone https://github.com/{repo} and run \
                     `orrery install ./<folder>`",
                    code.version, code.path
                )
            } else {
                format!(
                    "{} is in the code ({}) but not released; a {lang} extension installs \
                     only from a release zip. Ask its author to publish one, or build it and \
                     run `orrery install ./<folder>`",
                    code.version, code.path
                )
            }
        }
    };
    RegistryError::Rejected {
        id: found.id.clone(),
        message: format!("github:{repo}#{}: {message}", found.id),
    }
}
