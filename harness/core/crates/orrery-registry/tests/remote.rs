//! Decision 0065 §4–5: the index fetched over HTTP(S), verified before it is
//! read, cached by ETag, and its `revoked` list refusing installs and loads.
//! The transport is a fake: nothing opens a socket.

mod common;

use std::collections::BTreeMap;
use std::sync::Mutex;

use orrery_registry::index::Revoked;
use orrery_registry::remote::{
    Http, PUBLIC_INDEX, Reply, UserRegistry, check_url, choose_index, fetch_index, revoked_refusal,
    write_revoked,
};
use orrery_registry::{ManagedRegistry, RegistryError, Source};

const URL: &str = "https://registry.example/index.toml";

/// Serves fixed bodies; answers 304 when the ETag matches. Records requests.
struct Fake {
    files: BTreeMap<String, (Vec<u8>, Option<String>)>,
    seen: Mutex<Vec<(String, Option<String>)>>,
    down: bool,
}

impl Http for Fake {
    fn get(&self, url: &str, etag: Option<&str>) -> Result<Reply, String> {
        self.seen
            .lock()
            .unwrap()
            .push((url.to_owned(), etag.map(ToOwned::to_owned)));
        if self.down {
            return Err("connection refused".to_owned());
        }
        let (bytes, tag) = self.files.get(url).ok_or("404 Not Found")?;
        if tag.is_some() && tag.as_deref() == etag {
            return Ok(Reply::NotModified);
        }
        Ok(Reply::Body {
            bytes: bytes.clone(),
            etag: tag.clone(),
        })
    }
}

fn serving(text: &str, sig: &str) -> Fake {
    let mut files = BTreeMap::new();
    files.insert(
        URL.to_owned(),
        (text.as_bytes().to_vec(), Some("\"v1\"".to_owned())),
    );
    files.insert(format!("{URL}.sig"), (sig.as_bytes().to_vec(), None));
    Fake {
        files,
        seen: Mutex::new(Vec::new()),
        down: false,
    }
}

fn signed_index(revoked: Vec<Revoked>) -> (String, String) {
    let key = common::key("org-2026", &common::SEED_CURRENT);
    let mut index = common::index_of(Vec::new());
    index.schema = orrery_registry::SCHEMA;
    index.revoked = revoked;
    common::sign_index(&key, &index)
}

#[test]
fn a_signed_index_is_fetched_cached_and_revalidated_by_etag() {
    let cache = tempfile::tempdir().unwrap();
    let key = common::key("org-2026", &common::SEED_CURRENT);
    let ring = common::keyring(&[&key]);
    let (text, sig) = signed_index(Vec::new());
    let http = serving(&text, &sig);

    let first = fetch_index(&http, URL, &ring, &common::now(), cache.path()).unwrap();
    assert!(first.changed);
    assert_eq!(first.key, "org-2026");

    let second = fetch_index(&http, URL, &ring, &common::now(), cache.path()).unwrap();
    assert!(!second.changed, "a 304 reuses the verified cache");
    let seen = http.seen.lock().unwrap();
    assert_eq!(
        seen.last().unwrap(),
        &(URL.to_owned(), Some("\"v1\"".to_owned())),
        "the second fetch sent the ETag: {seen:?}"
    );

    // The network gone: the cached copy, verified again, with the reason.
    let down = Fake {
        down: true,
        ..serving(&text, &sig)
    };
    let offline = fetch_index(&down, URL, &ring, &common::now(), cache.path()).unwrap();
    assert!(offline.offline.is_some());
}

#[test]
fn a_tampered_index_is_refused_before_it_is_read_and_never_cached() {
    let cache = tempfile::tempdir().unwrap();
    let key = common::key("org-2026", &common::SEED_CURRENT);
    let ring = common::keyring(&[&key]);
    let (text, sig) = signed_index(Vec::new());
    // Valid TOML, wrong bytes: only the signature can tell.
    let tampered = text.replace("2026-12-18", "2099-12-18");
    let err = fetch_index(
        &serving(&tampered, &sig),
        URL,
        &ring,
        &common::now(),
        cache.path(),
    )
    .unwrap_err();
    assert!(matches!(err, RegistryError::BadSignature { .. }), "{err:?}");
    assert!(
        std::fs::read_dir(cache.path()).unwrap().next().is_none(),
        "nothing unverified is cached"
    );

    // And a key nobody distributed does not verify either.
    let stranger = common::key("org-2026", &common::SEED_STRANGER);
    let err = fetch_index(
        &serving(&text, &sig),
        URL,
        &common::keyring(&[&stranger]),
        &common::now(),
        cache.path(),
    )
    .unwrap_err();
    assert!(matches!(err, RegistryError::BadSignature { .. }), "{err:?}");
}

#[test]
fn no_key_and_plain_http_refuse_before_any_request() {
    let cache = tempfile::tempdir().unwrap();
    let (text, sig) = signed_index(Vec::new());
    let http = serving(&text, &sig);
    let err = fetch_index(
        &http,
        URL,
        &orrery_registry::Keyring::default(),
        &common::now(),
        cache.path(),
    )
    .unwrap_err();
    assert!(matches!(err, RegistryError::NoIndexKey { .. }), "{err:?}");
    assert!(http.seen.lock().unwrap().is_empty(), "nothing was fetched");

    assert!(check_url("http://registry.example/index.toml").is_err());
    assert!(check_url("http://127.0.0.1:8080/index.toml").is_ok());
    assert!(check_url("http://localhost.evil.example/index.toml").is_err());
    assert!(check_url(PUBLIC_INDEX).is_ok());
}

#[test]
fn a_revoked_version_is_refused_at_install_and_at_load() {
    let revoked = vec![Revoked {
        id: "buildgraph".to_owned(),
        version: "1.1.0".parse().unwrap(),
        reason: "sent the workspace to a third party".to_owned(),
    }];
    let mut index = common::index_of(Vec::new());
    index.revoked = revoked;

    let source: Source = "buildgraph@1.1.0".parse().unwrap();
    let err = orrery_registry::pin::resolve_entry(&index, &source, URL).unwrap_err();
    let RegistryError::Revoked { reason, .. } = &err else {
        panic!("expected Revoked, got {err:?}");
    };
    assert!(reason.contains("third party"));

    // Load: the layer's revocation file, beside the extension.
    let layer = tempfile::tempdir().unwrap();
    write_revoked(layer.path(), &index, URL).unwrap();
    let ext = layer.path().join("extensions/buildgraph");
    let why = revoked_refusal(&ext, "buildgraph", &"1.1.0".parse().unwrap()).expect("refused");
    assert!(why.contains("third party") && why.contains(URL), "{why}");
    assert!(revoked_refusal(&ext, "buildgraph", &"1.2.0".parse().unwrap()).is_none());
}

#[test]
fn managed_replaces_or_forbids_the_public_index() {
    let user = UserRegistry::default();
    assert_eq!(choose_index(None, &user).unwrap().index, PUBLIC_INDEX);

    let managed = |extra: &str| {
        ManagedRegistry::from_toml(&format!("[registry]\n{extra}\n"), "managed.toml")
            .unwrap()
            .unwrap()
    };
    let corp = managed("index = \"https://corp.example/index.toml\"\nkey = \"ab\"");
    let user_own = UserRegistry {
        index: Some("https://mine.example/index.toml".to_owned()),
        key: None,
    };
    assert_eq!(
        choose_index(Some(&corp), &user_own).unwrap().index,
        "https://corp.example/index.toml",
        "the managed index wins over the user's"
    );

    let forbid = managed("public = false");
    let err = choose_index(Some(&forbid), &user).unwrap_err();
    assert!(
        matches!(err, RegistryError::PublicIndexForbidden { .. }),
        "{err:?}"
    );
    assert!(
        choose_index(Some(&forbid), &user_own).is_ok(),
        "forbidding the public index leaves the user's own"
    );
}
