//! The updater's pure parts: the feed, versions, the install check, the
//! automatic-install cap, and minisign signatures made with a key pair of the
//! test's own (Tauri signs the same way, with the release's secret).

#[allow(dead_code)]
#[path = "../src/update.rs"]
mod update;

use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use orrery_config::ade::UpdateChannel;
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair as _},
};
use update::*;

const FEED: &str = r#"{
  "version": "0.30.0",
  "notes": "New desktop app",
  "pub_date": "2026-12-03T10:00:00Z",
  "platforms": {
    "windows-x86_64": { "signature": "c2ln", "url": "https://example.com/Orrery_0.30.0_x64-setup.exe" },
    "darwin-aarch64": { "signature": "c2ln", "url": "https://example.com/Orrery.app.tar.gz" }
  }
}"#;

#[test]
fn a_newer_version_is_offered_for_this_system() {
    let o = offer(FEED, "0.29.1", "windows-x86_64").unwrap().unwrap();
    assert_eq!(o.version, "0.30.0");
    assert_eq!(o.notes.as_deref(), Some("New desktop app"));
    assert!(o.asset.url.ends_with("-setup.exe"));
    assert_eq!(o.asset.signature, "c2ln");
}

#[test]
fn the_same_or_an_older_version_is_not() {
    assert_eq!(offer(FEED, "0.30.0", "windows-x86_64").unwrap(), None);
    assert_eq!(offer(FEED, "1.0.0", "windows-x86_64").unwrap(), None);
}

#[test]
fn a_system_the_release_has_no_download_for_waits() {
    assert_eq!(offer(FEED, "0.29.1", "linux-x86_64").unwrap(), None);
}

#[test]
fn a_beta_is_newer_than_the_release_before_it() {
    let beta = FEED.replace("\"0.30.0\"", "\"v0.31.0-beta.1\"");
    let o = offer(&beta, "0.30.0", "darwin-aarch64").unwrap().unwrap();
    assert_eq!(o.version, "0.31.0-beta.1");
    assert_eq!(offer(&beta, "0.31.0", "darwin-aarch64").unwrap(), None);
}

#[test]
fn a_feed_that_does_not_read_says_so() {
    assert!(offer("<html>", "0.29.1", "windows-x86_64").unwrap_err().contains("try again later"));
    let bad = FEED.replace("\"0.30.0\"", "\"latest\"");
    assert!(offer(&bad, "0.29.1", "windows-x86_64").is_err());
}

#[test]
fn feeds_and_keys_are_the_old_ades() {
    let stable = feed(UpdateChannel::Stable);
    assert!(stable.starts_with("https://") && stable.ends_with("latest.json"));
    assert_eq!(feed(UpdateChannel::Beta), stable.replace("latest.json", "latest-beta.json"));
    assert_eq!(platform_key("windows", "x86_64").as_deref(), Some("windows-x86_64"));
    assert_eq!(platform_key("macos", "aarch64").as_deref(), Some("darwin-aarch64"));
    assert_eq!(platform_key("linux", "x86_64"), None);
}

#[test]
fn only_an_installed_copy_updates() {
    let exe = Path::new("C:/Users/me/AppData/Local/Programs/Orrery/orrery-desktop.exe");
    let installed = |p: &Path| p.ends_with(UNINSTALLER);
    assert_eq!(
        install_target(exe, "windows", installed).as_deref(),
        Some(Path::new("C:/Users/me/AppData/Local/Programs/Orrery"))
    );
    let build = Path::new("C:/code/target/debug/orrery-desktop.exe");
    assert_eq!(install_target(build, "windows", |_| false), None);
    assert_eq!(install_target(exe, "linux", installed), None);
}

#[test]
fn on_macos_the_app_bundle_updates_unless_it_runs_from_a_disk_image() {
    let exe = Path::new("/Applications/Orrery.app/Contents/MacOS/orrery-desktop");
    assert_eq!(
        install_target(exe, "macos", |_| true).as_deref(),
        Some(Path::new("/Applications/Orrery.app"))
    );
    let dmg = Path::new("/Volumes/Orrery/Orrery.app/Contents/MacOS/orrery-desktop");
    assert_eq!(install_target(dmg, "macos", |_| true), None);
    let moved = Path::new("/private/var/folders/x/AppTranslocation/y/d/Orrery.app/Contents/MacOS/orrery-desktop");
    assert_eq!(install_target(moved, "macos", |_| true), None);
    assert_eq!(install_target(Path::new("/usr/local/bin/orrery-desktop"), "macos", |_| true), None);
}

#[test]
fn automatic_installs_of_one_version_stop_at_the_cap() {
    let mut record = String::new();
    for _ in 0..MAX_AUTO {
        assert!(auto_allowed(&record, "0.30.0"));
        record = next_record(&record, "0.30.0");
    }
    assert_eq!(record, format!("0.30.0 {MAX_AUTO}"));
    assert!(!auto_allowed(&record, "0.30.0"));
    // A newer release starts again; a garbled record never blocks.
    assert!(auto_allowed(&record, "0.30.1"));
    assert_eq!(next_record(&record, "0.30.1"), "0.30.1 1");
    assert!(auto_allowed("garbage", "0.30.0"));
}

struct Key {
    pair: Ed25519KeyPair,
    id: [u8; 8],
}

impl Key {
    fn new(id: u8) -> Self {
        let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        Self { pair: Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap(), id: [id; 8] }
    }

    /// Base64 of a minisign public key file, as Tauri's `pubkey` is.
    fn public(&self) -> String {
        let bin = [b"Ed".as_slice(), &self.id, self.pair.public_key().as_ref()].concat();
        B64.encode(format!("untrusted comment: minisign public key\n{}\n", B64.encode(bin)))
    }

    /// Base64 of a `.sig` file over `data` (legacy Ed25519, which Tauri's check accepts).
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

#[test]
fn a_good_signature_verifies() {
    let key = Key::new(1);
    verify(b"setup bytes", &key.sign(b"setup bytes"), &key.public()).unwrap();
}

#[test]
fn a_changed_byte_another_key_or_garbage_is_refused() {
    let key = Key::new(1);
    let sig = key.sign(b"setup bytes");
    let refused = verify(b"setup bytez", &sig, &key.public()).unwrap_err();
    assert!(refused.contains("getorrery.dev"), "says what to do: {refused}");
    assert!(verify(b"setup bytes", &sig, &Key::new(2).public()).is_err());
    assert!(verify(b"setup bytes", "not base64!", &key.public()).is_err());
    assert!(verify(b"setup bytes", "", &key.public()).is_err());
    assert!(verify(b"setup bytes", &sig, "bm90IGEga2V5").is_err());
}

#[test]
fn the_embedded_key_is_a_minisign_public_key() {
    let text = String::from_utf8(B64.decode(PUBKEY).unwrap()).unwrap();
    minisign_verify::PublicKey::decode(&text).unwrap();
}
