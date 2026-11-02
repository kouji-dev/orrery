//! Decision 0104 §6–§8, plan 46 steps 4–5: the repository scan and the
//! release-zip install, against recorded GitHub answers in
//! `tests/fixtures/github/`. Nothing here opens a socket: a URL with no
//! recorded answer fails the test.

mod common;

use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Mutex;

use orrery_registry::github::{Availability, GitHub, GitHubHttp, builtin};
use orrery_registry::{InstallOptions, RegistryError, Source, Target, unpack_zip};
use sha2::{Digest, Sha256};

const API: &str = "https://api.test";
const RAW: &str = "https://raw.test";
const LINUX: &str = "x86_64-unknown-linux-musl";

fn fixture(rel: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/github")
        .join(rel);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn text(rel: &str) -> String {
    String::from_utf8(fixture(rel)).unwrap()
}

/// A stored (uncompressed) zip of `(name, bytes)`.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let n16 = |n: usize| u16::try_from(n).unwrap().to_le_bytes();
    let n32 = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let offset = out.len();
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend([20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend(0u32.to_le_bytes());
        out.extend(n32(data.len()));
        out.extend(n32(data.len()));
        out.extend(n16(name.len()));
        out.extend(n16(0));
        out.extend(name.as_bytes());
        out.extend(*data);

        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend([20, 3, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        central.extend(0u32.to_le_bytes());
        central.extend(n32(data.len()));
        central.extend(n32(data.len()));
        central.extend(n16(name.len()));
        central.extend([0u8; 8]);
        central.extend((0o100_755u32 << 16).to_le_bytes());
        central.extend(n32(offset));
        central.extend(name.as_bytes());
    }
    let at = out.len();
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(n16(files.len()));
    out.extend(n16(files.len()));
    out.extend(n32(central.len()));
    out.extend(n32(at));
    out.extend([0u8; 2]);
    out
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Recorded answers by URL, and every URL asked for.
#[derive(Default)]
struct Fake {
    answers: HashMap<String, (u16, Vec<u8>)>,
    asked: Mutex<Vec<String>>,
}

impl Fake {
    fn ok(mut self, url: &str, body: Vec<u8>) -> Self {
        self.answers.insert(url.to_owned(), (200, body));
        self
    }

    fn status(mut self, url: &str, status: u16, body: Vec<u8>) -> Self {
        self.answers.insert(url.to_owned(), (status, body));
        self
    }

    /// Serve zips under `base` with a `SHA256SUMS` over them; `lie` replaces
    /// one zip's hash.
    fn release(mut self, base: &str, zips: &[(&str, Vec<u8>)], lie: Option<&str>) -> Self {
        let mut sums = String::new();
        for (name, bytes) in zips {
            let hash = if lie == Some(*name) {
                "0".repeat(64)
            } else {
                sha(bytes)
            };
            sums.push_str(&format!("{hash}  {name}\n"));
            self = self.ok(&format!("{base}/{name}"), bytes.clone());
        }
        self.ok(&format!("{base}/SHA256SUMS"), sums.into_bytes())
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl GitHubHttp for Fake {
    fn get(&self, url: &str, _token: Option<&str>) -> Result<(u16, Vec<u8>), String> {
        self.asked.lock().unwrap().push(url.to_owned());
        self.answers
            .get(url)
            .cloned()
            .ok_or_else(|| panic!("no recorded answer for {url}"))
    }
}

fn github<'a>(fake: &'a Fake, target: &str) -> GitHub<'a> {
    GitHub {
        http: fake,
        api: API.to_owned(),
        raw: RAW.to_owned(),
        token: None,
        target: target.to_owned(),
    }
}

fn single(zip_bytes: Option<Vec<u8>>, lie: bool) -> Fake {
    let zip_bytes = zip_bytes.unwrap_or_else(|| {
        zip(&[
            ("orrery.toml", text("single/orrery.toml").as_bytes()),
            ("dist/index.js", b"// jira"),
        ])
    });
    Fake::default()
        .ok(
            &format!("{API}/repos/acme/jira/releases?per_page=100"),
            fixture("single/releases.json"),
        )
        .ok(
            &format!("{API}/repos/acme/jira/git/trees/HEAD?recursive=1"),
            fixture("single/tree.json"),
        )
        .ok(
            &format!("{RAW}/acme/jira/HEAD/orrery.toml"),
            fixture("single/orrery.toml"),
        )
        .release(
            "https://dl.test/acme/jira/v0.4.0",
            &[("jira-0.4.0-node.zip", zip_bytes)],
            lie.then_some("jira-0.4.0-node.zip"),
        )
}

fn multi() -> Fake {
    let mut fake = Fake::default()
        .ok(
            &format!("{API}/repos/acme/tools/releases?per_page=100"),
            fixture("multi/releases.json"),
        )
        .ok(
            &format!("{API}/repos/acme/tools/git/trees/HEAD?recursive=1"),
            fixture("multi/tree.json"),
        );
    for id in ["alpha", "beta", "relay", "gamma"] {
        fake = fake.ok(
            &format!("{RAW}/acme/tools/HEAD/{id}/orrery.toml"),
            fixture(&format!("multi/{id}.toml")),
        );
    }
    let relay = zip(&[("orrery.toml", text("multi/relay.toml").as_bytes())]);
    let alpha = zip(&[("orrery.toml", text("multi/alpha.toml").as_bytes())]);
    fake.release(
        "https://dl.test/acme/tools/v2",
        &[
            ("relay-2.0.0-x86_64-unknown-linux-musl-rust.zip", relay),
            ("alpha-1.0.0-node.zip", alpha),
        ],
        None,
    )
}

fn source(s: &str) -> Source {
    Source::from_str(s).unwrap()
}

#[test]
fn a_single_extension_repository_installs_its_zip_through_the_installer() {
    let fake = single(None, false);
    let gh = github(&fake, LINUX);
    let scan = gh.scan("acme", "jira", None).unwrap();
    assert_eq!(
        scan.found.len(),
        1,
        "a draft and a non-zip asset are ignored: {scan:?}"
    );
    let found = &scan.found[0];
    assert_eq!(found.id, "jira");
    assert!(
        found.code.is_some(),
        "the manifest in the code joins its release"
    );
    assert!(
        !fake.asked().iter().any(|u| u.contains("node_modules")),
        "a dependency's manifest is not an extension"
    );

    let fixture = common::Fixture::new();
    let mut installer = fixture.installer();
    installer.github = Some(&gh);
    let record = installer
        .install(
            &source("https://github.com/acme/jira"),
            &InstallOptions::to(Target::User).allowing_everything(),
        )
        .expect("installs");
    assert_eq!(record.ext.as_str(), "jira");
    assert_eq!(record.version.to_string(), "0.4.0");
    assert!(record.path.join("dist/index.js").is_file());
    assert_eq!(record.resolved.as_deref(), Some("jira-0.4.0-node.zip"));
    assert_eq!(
        record.record.source, "github:acme/jira#jira@0.4.0",
        "the receipt names the id and version it came to"
    );
    assert!(!record.is_pinned(), "a repository install is unpinned");
}

#[test]
fn a_multi_extension_repository_names_each_and_hides_the_hidden() {
    let fake = multi();
    let gh = github(&fake, LINUX);
    let scan = gh.scan("acme", "tools", None).unwrap();
    let ids: Vec<&str> = scan.found.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["alpha", "beta", "gamma", "old", "relay"]);

    let err = scan.pick(None).unwrap_err().to_string();
    for id in ["alpha", "beta", "gamma", "old"] {
        assert!(err.contains(&format!("github:acme/tools#{id}")), "{err}");
    }
    assert!(
        !err.contains("#relay"),
        "a hidden id is never suggested: {err}"
    );

    // Hidden is unlisted, not uninstallable: by `#id` it installs.
    let dir = tempfile::tempdir().unwrap();
    let staged = gh
        .stage(&source("github:acme/tools#relay"), dir.path())
        .expect("a hidden id installs by name");
    assert_eq!(staged, "relay-2.0.0-x86_64-unknown-linux-musl-rust.zip");
    assert!(dir.path().join("orrery.toml").is_file());

    // Released, no longer in the code: still installable at its version.
    let old = scan.found.iter().find(|f| f.id == "old").unwrap();
    assert!(old.code.is_none());
    assert!(matches!(
        old.availability(LINUX, None),
        Ok(Availability::Here(_))
    ));

    let err = scan.pick(Some("nope")).unwrap_err().to_string();
    assert!(
        err.contains("no extension `nope`") && err.contains("#alpha"),
        "{err}"
    );
}

#[test]
fn no_zip_for_this_target_names_the_targets_and_the_repository() {
    let fake = multi();
    let gh = github(&fake, "aarch64-unknown-linux-musl");
    let err = gh
        .stage(
            &source("github:acme/tools#beta"),
            tempfile::tempdir().unwrap().path(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("aarch64-apple-darwin, x86_64-pc-windows-msvc")
            && err.contains("never built on install")
            && err.contains("https://github.com/acme/tools"),
        "{err}"
    );
}

#[test]
fn in_the_code_only_refuses_with_the_routes_that_work() {
    let fake = multi();
    let gh = github(&fake, LINUX);
    let err = gh
        .stage(
            &source("github:acme/tools#gamma"),
            tempfile::tempdir().unwrap().path(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("not released") && err.contains("orrery install ./<folder>"),
        "{err}"
    );
}

#[test]
fn a_repository_with_no_release_and_no_manifest_holds_nothing() {
    let fake = Fake::default()
        .ok(
            &format!("{API}/repos/acme/empty/releases?per_page=100"),
            fixture("empty/releases.json"),
        )
        .ok(
            &format!("{API}/repos/acme/empty/git/trees/HEAD?recursive=1"),
            fixture("empty/tree.json"),
        );
    let gh = github(&fake, LINUX);
    let err = gh
        .stage(
            &source("github:acme/empty"),
            tempfile::tempdir().unwrap().path(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("holds no extension") && err.contains("publish a release"),
        "{err}"
    );
}

#[test]
fn a_missing_repository_says_check_the_name_or_sign_in() {
    let fake = Fake::default().status(
        &format!("{API}/repos/acme/gone/releases?per_page=100"),
        404,
        b"{\"message\":\"Not Found\"}".to_vec(),
    );
    let err = github(&fake, LINUX)
        .scan("acme", "gone", None)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("no such repository") && err.contains("GITHUB_TOKEN"),
        "{err}"
    );
}

#[test]
fn a_rate_limit_names_the_limit_and_the_fix() {
    for status in [403, 429] {
        let fake = Fake::default().status(
            &format!("{API}/repos/acme/jira/releases?per_page=100"),
            status,
            fixture("rate-limit.json"),
        );
        let err = github(&fake, LINUX)
            .scan("acme", "jira", None)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("rate limit")
                && err.contains("60 requests an hour")
                && err.contains("GITHUB_TOKEN")
                && err.contains("gh auth login"),
            "{status}: {err}"
        );
    }
}

#[test]
fn a_hash_mismatch_refuses_before_anything_is_unpacked() {
    let fake = single(None, true);
    let dir = tempfile::tempdir().unwrap();
    let into = dir.path().join("x");
    let err = github(&fake, LINUX)
        .stage(&source("github:acme/jira"), &into)
        .unwrap_err();
    assert!(matches!(err, RegistryError::HashMismatch { .. }), "{err:?}");
    assert!(!into.join("orrery.toml").exists(), "nothing unpacked");
}

#[test]
fn a_manifest_that_disagrees_with_its_zip_name_is_refused() {
    let lying = text("single/orrery.toml").replace("0.4.0", "0.3.0");
    let fake = single(Some(zip(&[("orrery.toml", lying.as_bytes())])), false);
    let err = github(&fake, LINUX)
        .stage(
            &source("github:acme/jira"),
            tempfile::tempdir().unwrap().path(),
        )
        .unwrap_err();
    let RegistryError::Rejected { message, .. } = &err else {
        panic!("{err:?}");
    };
    assert!(
        message.contains("version 0.3.0") && message.contains("refused"),
        "{message}"
    );
}

#[test]
fn a_builtin_reads_one_release_at_the_running_version_and_never_the_code() {
    let base = "https://dl.test/kouji-dev/orrery-releases/harness-v0.2.1";
    let relay = text("multi/relay.toml").replace("2.0.0", "0.2.1");
    let fake = Fake::default()
        .ok(
            &format!("{API}/repos/kouji-dev/orrery-releases/releases/tags/harness-v0.2.1"),
            fixture("builtin/release.json"),
        )
        .release(
            base,
            &[(
                "relay-0.2.1-x86_64-unknown-linux-musl-rust.zip",
                zip(&[("orrery.toml", relay.as_bytes())]),
            )],
            None,
        );
    let gh = github(&fake, LINUX);
    let source = builtin("relay", "0.2.1").unwrap();
    let scan = gh
        .scan("kouji-dev", "orrery-releases", Some("harness-v0.2.1"))
        .unwrap();
    assert!(
        !scan.found.iter().any(|f| f.id == "orrery"),
        "the orrery binary archive is not an extension: {scan:?}"
    );
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        gh.stage(&source, dir.path()).unwrap(),
        "relay-0.2.1-x86_64-unknown-linux-musl-rust.zip"
    );
    assert!(
        !fake.asked().iter().any(|u| u.contains("/git/trees/")),
        "a built-in costs one API call: {:?}",
        fake.asked()
    );
}

#[test]
fn a_zip_path_that_climbs_out_refuses_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let err = unpack_zip(&zip(&[("../evil", b"x")]), dir.path()).unwrap_err();
    assert!(err.contains("leaves the package"), "{err}");
    assert!(!dir.path().join("../evil").exists());
    unpack_zip(&zip(&[("a/b.txt", b"hi")]), dir.path()).unwrap();
    assert_eq!(std::fs::read(dir.path().join("a/b.txt")).unwrap(), b"hi");
    assert!(dir.path().join("a").is_dir());
}
