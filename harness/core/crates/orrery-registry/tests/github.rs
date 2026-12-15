//! Decision 0104 §6–§8, plan 46 steps 4–5: the repository scan and the
//! release-zip install, against recorded GitHub answers in
//! `tests/fixtures/github/`. Nothing here opens a socket: a URL with no
//! recorded answer fails the test.

mod common;

use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Mutex;

use orrery_registry::github::{Answer, Ask, Availability, GitHub, GitHubHttp, builtin};
use orrery_registry::{InstallOptions, List, RegistryError, Source, Target, unpack_zip};
use sha2::{Digest, Sha256};

const API: &str = "https://api.test";
const RAW: &str = "https://raw.test";
const WEB: &str = "https://web.test";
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

use common::zip;

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Recorded answers by URL, every URL asked for, and every one answered 304.
#[derive(Default)]
struct Fake {
    answers: HashMap<String, Answer>,
    asked: Mutex<Vec<String>>,
    not_modified: Mutex<Vec<String>>,
}

impl Fake {
    fn answer(mut self, url: &str, answer: Answer) -> Self {
        self.answers.insert(url.to_owned(), answer);
        self
    }

    fn ok(self, url: &str, body: Vec<u8>) -> Self {
        self.status(url, 200, body)
    }

    fn status(self, url: &str, status: u16, body: Vec<u8>) -> Self {
        self.answer(
            url,
            Answer {
                status,
                body,
                ..Answer::default()
            },
        )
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
    fn get(&self, url: &str, ask: Ask<'_>) -> Result<Answer, String> {
        self.asked.lock().unwrap().push(url.to_owned());
        let answer = self
            .answers
            .get(url)
            .cloned()
            .unwrap_or_else(|| panic!("no recorded answer for {url}"));
        // As GitHub does: the ETag sent is the current one, so a 304 with no body.
        if answer.etag.is_some() && ask.etag == answer.etag.as_deref() {
            self.not_modified.lock().unwrap().push(url.to_owned());
            return Ok(Answer {
                status: 304,
                ..Answer::default()
            });
        }
        Ok(answer)
    }
}

fn github<'a>(fake: &'a Fake, target: &str) -> GitHub<'a> {
    GitHub {
        http: fake,
        api: API.to_owned(),
        raw: RAW.to_owned(),
        web: WEB.to_owned(),
        cache: None,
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
fn a_403_with_no_token_and_no_word_of_a_limit_still_says_the_limit_and_the_network() {
    let fake = Fake::default().status(
        &format!("{API}/repos/acme/jira/releases?per_page=100"),
        403,
        b"<html>Forbidden</html>".to_vec(),
    );
    let err = github(&fake, LINUX)
        .scan("acme", "jira", None)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("60 requests an hour")
            && err.contains("blocks api.github.com")
            && err.contains("GITHUB_TOKEN"),
        "{err}"
    );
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

/// Plan 62 wave 3: a list entry's `release`, resolved the way `orrery install <id>` does.
fn listed(tag: &str) -> Source {
    let list = List::parse(
        &format!(
            r#"{{"schema":1,"extensions":[{{"id":"jira","name":"Jira","description":"Jira issues as agent tools.",
            "author":"acme","source":"github:acme/jira","repository":"https://github.com/acme/jira",
            "version":"0.4.0","release":{{"tag":"{tag}","lang":"node"}}}}]}}"#
        ),
        "extensions.json",
    )
    .unwrap();
    list.resolve(&source("jira"), "extensions.json").unwrap()
}

#[test]
fn a_listed_release_downloads_by_name_with_no_api_call() {
    let jira = zip(&[
        ("orrery.toml", text("single/orrery.toml").as_bytes()),
        ("dist/index.js", b"// jira"),
    ]);
    let fake = Fake::default().release(
        &format!("{WEB}/acme/jira/releases/download/v0.4.0"),
        &[("jira-0.4.0-node.zip", jira)],
        None,
    );
    let dir = tempfile::tempdir().unwrap();
    let staged = github(&fake, LINUX)
        .stage(&listed("v0.4.0"), dir.path())
        .expect("installs from the listed release");
    assert_eq!(staged, "jira-0.4.0-node.zip");
    assert!(dir.path().join("dist/index.js").is_file());
    assert!(
        !fake.asked().iter().any(|u| u.starts_with(API)),
        "no API call: {:?}",
        fake.asked()
    );
}

#[test]
fn a_listed_release_on_another_version_is_not_used() {
    let list = List::parse(
        r#"{"schema":1,"extensions":[{"id":"jira","name":"Jira","description":"Jira issues as agent tools.",
        "author":"acme","source":"github:acme/jira","repository":"https://github.com/acme/jira",
        "version":"0.4.0","release":{"tag":"v0.4.0","lang":"node"}}]}"#,
        "extensions.json",
    )
    .unwrap();
    let resolved = list.resolve(&source("jira@0.3.0"), "extensions.json").unwrap();
    assert!(
        matches!(resolved, Source::GitHub { release: None, .. }),
        "{resolved:?}"
    );
}

#[test]
fn a_stale_listed_tag_falls_back_to_the_scan() {
    let stale = format!("{WEB}/acme/jira/releases/download/v9.9.9/SHA256SUMS");
    let fake = single(None, false).status(&stale, 404, Vec::new());
    let dir = tempfile::tempdir().unwrap();
    let staged = github(&fake, LINUX)
        .stage(&listed("v9.9.9"), dir.path())
        .expect("the scan finds it");
    assert_eq!(staged, "jira-0.4.0-node.zip");
    let asked = fake.asked();
    assert!(asked.contains(&stale), "{asked:?}");
    assert!(
        asked.contains(&format!("{API}/repos/acme/jira/releases?per_page=100")),
        "{asked:?}"
    );
}

#[test]
fn a_304_serves_the_cached_body() {
    let releases = format!("{API}/repos/acme/jira/releases?per_page=100");
    let fake = single(None, false).answer(
        &releases,
        Answer {
            status: 200,
            body: fixture("single/releases.json"),
            etag: Some("\"r1\"".to_owned()),
            ..Answer::default()
        },
    );
    let cache = tempfile::tempdir().unwrap();
    let mut gh = github(&fake, LINUX);
    gh.cache = Some(cache.path().to_owned());
    let first = gh.scan("acme", "jira", None).unwrap();
    assert!(fake.not_modified.lock().unwrap().is_empty());
    let again = gh.scan("acme", "jira", None).unwrap();
    assert_eq!(first, again, "the cached body answers the 304");
    assert_eq!(*fake.not_modified.lock().unwrap(), [releases]);
}

#[test]
fn a_rate_limit_says_when_it_resets() {
    let releases = format!("{API}/repos/acme/jira/releases?per_page=100");
    for (status, body) in [
        (403, b"<html>Forbidden</html>".to_vec()),
        (429, Vec::new()),
    ] {
        let fake = Fake::default().answer(
            &releases,
            Answer {
                status,
                body,
                remaining: Some(0),
                reset_in: Some(570),
                ..Answer::default()
            },
        );
        let err = github(&fake, LINUX)
            .scan("acme", "jira", None)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("it resets in 10 min") && err.contains("GITHUB_TOKEN"),
            "{status}: {err}"
        );
    }
    // No word of the limit left, only when it resets: still said.
    let fake = Fake::default().answer(
        &releases,
        Answer {
            status: 403,
            body: b"<html>Forbidden</html>".to_vec(),
            reset_in: Some(60),
            ..Answer::default()
        },
    );
    let err = github(&fake, LINUX)
        .scan("acme", "jira", None)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("blocks api.github.com") && err.contains("it resets in 1 min"),
        "{err}"
    );
}
