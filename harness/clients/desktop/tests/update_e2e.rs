//! The updater end to end, short of running the setup: a feed and a "setup" served on 127.0.0.1, read with the
//! same `find` and `fetch` that `serve` calls, signed by a key pair of the test's own. Plain http works here only
//! because the module is compiled with `cfg(test)`: a release is https only and passes the embedded feed and key.

#[allow(dead_code)]
#[path = "../src/update.rs"]
mod update;

use std::{
    collections::HashMap,
    io::{Read as _, Write as _},
    net::TcpListener,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair as _},
};
use update::*;

const PLATFORM: &str = "windows-x86_64";

struct Key {
    pair: Ed25519KeyPair,
    id: [u8; 8],
}

impl Key {
    fn new(id: u8) -> Self {
        let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        Self {
            pair: Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap(),
            id: [id; 8],
        }
    }

    fn public(&self) -> String {
        let bin = [b"Ed".as_slice(), &self.id, self.pair.public_key().as_ref()].concat();
        B64.encode(format!(
            "untrusted comment: minisign public key\n{}\n",
            B64.encode(bin)
        ))
    }

    fn sign(&self, data: &[u8]) -> String {
        let sig = self.pair.sign(data);
        let trusted = "timestamp:1764756000\tfile:setup.exe";
        let global = self.pair.sign(&[sig.as_ref(), trusted.as_bytes()].concat());
        let bin = [b"Ed".as_slice(), &self.id, sig.as_ref()].concat();
        B64.encode(format!(
            "untrusted comment: signature from tauri secret key\n{}\ntrusted comment: {trusted}\n{}\n",
            B64.encode(bin),
            B64.encode(global.as_ref())
        ))
    }
}

/// What a path answers: status, body, and a `Content-Length` to claim instead of the body's (`u64::MAX`: none, the
/// body ends when the connection closes).
#[derive(Clone)]
struct Reply {
    status: u16,
    body: Vec<u8>,
    claim: Option<u64>,
}

fn ok(body: impl Into<Vec<u8>>) -> Reply {
    Reply {
        status: 200,
        body: body.into(),
        claim: None,
    }
}

/// A one-thread HTTP/1.1 server on 127.0.0.1; counts the hits per path.
struct Server {
    base: String,
    hits: Arc<Mutex<HashMap<String, usize>>>,
}

impl Server {
    fn start(routes: HashMap<&'static str, Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::<Mutex<HashMap<String, usize>>>::default();
        let counted = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                    head.push(byte[0]);
                }
                let line = String::from_utf8_lossy(&head);
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
                *counted.lock().unwrap().entry(path.clone()).or_insert(0) += 1;
                let reply = routes.get(path.as_str()).cloned().unwrap_or(Reply {
                    status: 404,
                    body: b"not found".to_vec(),
                    claim: None,
                });
                let length = match reply.claim.unwrap_or(reply.body.len() as u64) {
                    u64::MAX => String::new(),
                    n => format!("Content-Length: {n}\r\n"),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {} X\r\n{length}Connection: close\r\n\r\n",
                    reply.status
                );
                let _ = stream.write_all(&reply.body);
            }
        });
        Self { base, hits }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn hits(&self, path: &str) -> usize {
        self.hits.lock().unwrap().get(path).copied().unwrap_or(0)
    }
}

fn feed(version: &str, platform: &str, url: &str, signature: &str) -> String {
    serde_json::json!({
        "version": version,
        "notes": "New desktop app",
        "pub_date": "2026-12-03T10:00:00Z",
        "platforms": { platform: { "signature": signature, "url": url } }
    })
    .to_string()
}

fn setup_bytes() -> Vec<u8> {
    (0..8 * 1024).map(|i| (i % 251) as u8).collect()
}

struct Run {
    rt: tokio::runtime::Runtime,
    dir: PathBuf,
}

impl Run {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("orrery-update-e2e-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self {
            rt: tokio::runtime::Runtime::new().unwrap(),
            dir,
        }
    }

    /// `find`, then `fetch` what it offers: the path `serve` takes, with the test's key and folder.
    fn update(
        &self,
        feed_url: &str,
        key: &str,
        running: &str,
    ) -> Result<Option<(Offer, PathBuf)>, String> {
        let Found::Offer(offer) = find(self.rt.handle(), feed_url, running, PLATFORM)? else {
            return Ok(None);
        };
        // The progress the popup draws: the last report is the whole file.
        let got = std::cell::Cell::new(0);
        let file = fetch(self.rt.handle(), &offer, key, &self.dir, &|here, _| {
            got.set(here)
        })?;
        assert_eq!(
            got.get(),
            std::fs::metadata(&file).unwrap().len(),
            "the last progress is the file's size"
        );
        Ok(Some((offer, file)))
    }

    fn written(&self) -> usize {
        std::fs::read_dir(&self.dir).map(|d| d.count()).unwrap_or(0)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A server whose feed offers `version` of the setup, signed by `signer`, the setup's bytes possibly changed.
fn release(version: &str, signer: &Key, tamper: bool) -> Server {
    let bytes = setup_bytes();
    let signature = signer.sign(&bytes);
    let mut served = bytes;
    if tamper {
        served[100] ^= 1;
    }
    // The feed names the setup's url, which needs the port: serve the feed from a second server.
    let setup = Server::start(HashMap::from([("/setup.exe", ok(served))]));
    let latest = feed(version, PLATFORM, &setup.url("/setup.exe"), &signature);
    Server::start(HashMap::from([("/latest.json", ok(latest))]))
}

#[test]
fn a_newer_version_downloads_verifies_and_is_ready() {
    let key = Key::new(1);
    let bytes = setup_bytes();
    let setup = Server::start(HashMap::from([("/setup.exe", ok(bytes.clone()))]));
    let latest = feed(
        "0.31.0",
        PLATFORM,
        &setup.url("/setup.exe"),
        &key.sign(&bytes),
    );
    let server = Server::start(HashMap::from([("/latest.json", ok(latest))]));
    let run = Run::new("ready");
    let (offer, file) = run
        .update(&server.url("/latest.json"), &key.public(), "0.30.0")
        .unwrap()
        .unwrap();
    assert_eq!(offer.version, "0.31.0");
    assert_eq!(offer.notes.as_deref(), Some("New desktop app"));
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert!(file.starts_with(&run.dir));
    assert_eq!(setup.hits("/setup.exe"), 1);
}

#[test]
fn the_same_version_is_up_to_date_and_downloads_nothing() {
    let key = Key::new(1);
    let bytes = setup_bytes();
    let setup = Server::start(HashMap::from([("/setup.exe", ok(bytes.clone()))]));
    let latest = feed(
        "0.30.0",
        PLATFORM,
        &setup.url("/setup.exe"),
        &key.sign(&bytes),
    );
    let server = Server::start(HashMap::from([("/latest.json", ok(latest))]));
    let run = Run::new("same");
    assert!(
        run.update(&server.url("/latest.json"), &key.public(), "0.30.0")
            .unwrap()
            .is_none()
    );
    assert_eq!(server.hits("/latest.json"), 1);
    assert_eq!(setup.hits("/setup.exe"), 0);
    assert_eq!(run.written(), 0);
}

#[test]
fn a_tampered_setup_is_refused_and_nothing_is_saved() {
    let key = Key::new(1);
    let server = release("0.31.0", &key, true);
    let run = Run::new("tampered");
    let why = run
        .update(&server.url("/latest.json"), &key.public(), "0.30.0")
        .unwrap_err();
    assert!(
        why.contains("not signed by Orrery") && why.contains("getorrery.dev"),
        "{why}"
    );
    assert_eq!(run.written(), 0);
}

#[test]
fn a_setup_signed_by_another_key_is_refused() {
    let server = release("0.31.0", &Key::new(2), false);
    let run = Run::new("other-key");
    let why = run
        .update(&server.url("/latest.json"), &Key::new(1).public(), "0.30.0")
        .unwrap_err();
    assert!(why.contains("getorrery.dev"), "{why}");
    assert_eq!(run.written(), 0);
}

#[test]
fn a_feed_that_is_down_or_missing_says_what_to_do() {
    let run = Run::new("down");
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let down = find(
        run.rt.handle(),
        &format!("http://127.0.0.1:{port}/latest.json"),
        "0.30.0",
        PLATFORM,
    )
    .unwrap_err();
    assert!(down.contains("check the connection"), "{down}");

    let server = Server::start(HashMap::new());
    let missing = find(
        run.rt.handle(),
        &server.url("/latest.json"),
        "0.30.0",
        PLATFORM,
    )
    .unwrap_err();
    assert!(
        missing.contains("404") && missing.contains("try again later"),
        "{missing}"
    );
}

#[test]
fn a_feed_for_another_system_only_offers_nothing() {
    let key = Key::new(1);
    let latest = feed(
        "0.31.0",
        "darwin-aarch64",
        "http://127.0.0.1:1/never",
        &key.sign(b"x"),
    );
    let server = Server::start(HashMap::from([("/latest.json", ok(latest))]));
    let run = Run::new("other-system");
    assert!(
        run.update(&server.url("/latest.json"), &key.public(), "0.30.0")
            .unwrap()
            .is_none()
    );
    assert_eq!(run.written(), 0);
}

#[test]
fn downloads_past_the_caps_are_refused() {
    let key = Key::new(1);
    // A setup that claims more than the cap is refused before its body is read.
    let setup = Server::start(HashMap::from([(
        "/setup.exe",
        Reply {
            status: 200,
            body: Vec::new(),
            claim: Some(MAX_SETUP + 1),
        },
    )]));
    let latest = feed(
        "0.31.0",
        PLATFORM,
        &setup.url("/setup.exe"),
        &key.sign(b"x"),
    );
    let server = Server::start(HashMap::from([("/latest.json", ok(latest))]));
    let run = Run::new("cap");
    let why = run
        .update(&server.url("/latest.json"), &key.public(), "0.30.0")
        .unwrap_err();
    assert!(why.contains("larger than an update can be"), "{why}");
    assert_eq!(run.written(), 0);

    // A feed past its cap, with no length said, is counted as it streams in.
    let body = vec![b' '; MAX_FEED as usize + 1];
    let huge = Server::start(HashMap::from([(
        "/latest.json",
        Reply {
            status: 200,
            body,
            claim: Some(u64::MAX),
        },
    )]));
    let why = find(
        run.rt.handle(),
        &huge.url("/latest.json"),
        "0.30.0",
        PLATFORM,
    )
    .unwrap_err();
    assert!(why.contains("larger than an update can be"), "{why}");
}

#[test]
fn the_release_scripts_feed_reads() {
    let written = include_str!("fixtures/latest.json");
    let Found::Offer(o) = offer(written, "0.29.1", "windows-x86_64").unwrap() else {
        panic!("no windows build")
    };
    assert_eq!(o.version, "0.30.0");
    assert!(o.asset.url.starts_with("https://github.com/") && o.asset.url.ends_with("-setup.exe"));
    let Found::Offer(mac) = offer(written, "0.29.1", "darwin-aarch64").unwrap() else {
        panic!("no mac build")
    };
    assert!(mac.asset.url.ends_with(".app.tar.gz"));
}

#[test]
fn the_changelog_is_read_from_its_url() {
    let file = r#"[ { "tag": "v0.30.3", "date": "December 8, 2026", "summary": "Copy and paste",
        "commits": [ { "type": "fix", "scope": "desktop", "msg": "Copy and paste" } ] }, { "summary": "no tag" } ]"#;
    let server = Server::start(HashMap::from([("/changelog.json", ok(file))]));
    let run = Run::new("changelog");
    let v = changelog(run.rt.handle(), &server.url("/changelog.json")).unwrap();
    assert_eq!(v["current"], env!("CARGO_PKG_VERSION"));
    assert_eq!(v["releases"].as_array().unwrap().len(), 1);
    assert_eq!(v["releases"][0]["commits"][0]["scope"], "desktop");
    assert_eq!(server.hits("/changelog.json"), 1);
}

#[test]
fn a_changelog_that_is_missing_or_garbage_says_what_to_do() {
    let server = Server::start(HashMap::from([("/garbage.json", ok("<html>"))]));
    let run = Run::new("changelog-bad");
    for path in ["/changelog.json", "/garbage.json"] {
        let why = changelog(run.rt.handle(), &server.url(path)).unwrap_err();
        assert!(why.starts_with("could not read the changelog ("), "{why}");
        assert!(
            why.contains("github.com/kouji-dev/orrery-releases/releases"),
            "{why}"
        );
    }
    let why = changelog(run.rt.handle(), &server.url("/changelog.json")).unwrap_err();
    assert!(why.contains("404"), "{why}");
}
