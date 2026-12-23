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
    let Found::Offer(o) = offer(FEED, "0.29.1", "windows-x86_64").unwrap() else {
        panic!("no windows build")
    };
    assert_eq!(o.version, "0.30.0");
    assert_eq!(o.notes.as_deref(), Some("New desktop app"));
    assert!(o.asset.url.ends_with("-setup.exe"));
    assert_eq!(o.asset.signature, "c2ln");
}

#[test]
fn the_same_or_an_older_version_is_not() {
    assert_eq!(
        offer(FEED, "0.30.0", "windows-x86_64").unwrap(),
        Found::Current
    );
    assert_eq!(
        offer(FEED, "1.0.0", "windows-x86_64").unwrap(),
        Found::Current
    );
}

#[test]
fn a_system_the_release_has_no_download_for_is_lagging_not_current() {
    assert_eq!(
        offer(FEED, "0.29.1", "linux-x86_64").unwrap(),
        Found::Lagging("0.30.0".to_owned())
    );
}

#[test]
fn a_beta_is_newer_than_the_release_before_it() {
    let beta = FEED.replace("\"0.30.0\"", "\"v0.31.0-beta.1\"");
    let Found::Offer(o) = offer(&beta, "0.30.0", "darwin-aarch64").unwrap() else {
        panic!("no darwin build")
    };
    assert_eq!(o.version, "0.31.0-beta.1");
    assert_eq!(
        offer(&beta, "0.31.0", "darwin-aarch64").unwrap(),
        Found::Current
    );
}

#[test]
fn a_feed_that_does_not_read_says_so() {
    assert!(
        offer("<html>", "0.29.1", "windows-x86_64")
            .unwrap_err()
            .contains("try again later")
    );
    let bad = FEED.replace("\"0.30.0\"", "\"latest\"");
    assert!(offer(&bad, "0.29.1", "windows-x86_64").is_err());
}

#[test]
fn feeds_and_keys_are_the_old_ades() {
    let stable = feed(UpdateChannel::Stable);
    assert!(stable.starts_with("https://") && stable.ends_with("latest.json"));
    assert_eq!(
        feed(UpdateChannel::Beta),
        stable.replace("latest.json", "latest-beta.json")
    );
    assert_eq!(
        platform_key("windows", "x86_64").as_deref(),
        Some("windows-x86_64")
    );
    assert_eq!(
        platform_key("macos", "aarch64").as_deref(),
        Some("darwin-aarch64")
    );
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
    let moved = Path::new(
        "/private/var/folders/x/AppTranslocation/y/d/Orrery.app/Contents/MacOS/orrery-desktop",
    );
    assert_eq!(install_target(moved, "macos", |_| true), None);
    assert_eq!(
        install_target(Path::new("/usr/local/bin/orrery-desktop"), "macos", |_| {
            true
        }),
        None
    );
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
        Self {
            pair: Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap(),
            id: [id; 8],
        }
    }

    /// Base64 of a minisign public key file, as Tauri's `pubkey` is.
    fn public(&self) -> String {
        let bin = [b"Ed".as_slice(), &self.id, self.pair.public_key().as_ref()].concat();
        B64.encode(format!(
            "untrusted comment: minisign public key\n{}\n",
            B64.encode(bin)
        ))
    }

    /// Base64 of a `.sig` file over `data` (legacy Ed25519, which Tauri's check accepts).
    fn sign(&self, data: &[u8]) -> String {
        self.sign_as(data, "setup.exe")
    }

    /// [`Key::sign`] with the file name Tauri's signer puts in the trusted comment.
    fn sign_as(&self, data: &[u8], file: &str) -> String {
        let sig = self.pair.sign(data);
        let trusted = format!("timestamp:1764756000\tfile:{file}");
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
    assert!(
        refused.contains("getorrery.dev"),
        "says what to do: {refused}"
    );
    assert!(verify(b"setup bytes", &sig, &Key::new(2).public()).is_err());
    assert!(verify(b"setup bytes", "not base64!", &key.public()).is_err());
    assert!(verify(b"setup bytes", "", &key.public()).is_err());
    assert!(verify(b"setup bytes", &sig, "bm90IGEga2V5").is_err());
}

fn offer_of(version: &str, signature: String) -> Offer {
    Offer {
        version: version.to_owned(),
        notes: None,
        asset: Asset {
            url: "https://example.com/s.exe".to_owned(),
            signature,
        },
    }
}

#[test]
fn an_old_signed_setup_offered_as_a_newer_version_is_refused() {
    let key = Key::new(1);
    let old = key.sign_as(b"setup bytes", "Orrery_0.30.0_x64-setup.exe");
    assert_eq!(
        signed_version("timestamp:1\tfile:Orrery_0.30.0_x64-setup.exe"),
        Some(semver::Version::new(0, 30, 0))
    );
    assert_eq!(
        signed_version("timestamp:1\tfile:Orrery_0.30.20_aarch64.app.tar.gz"),
        Some(semver::Version::new(0, 30, 20))
    );
    assert_eq!(signed_version("timestamp:1\tfile:Orrery.app.tar.gz"), None);
    assert_eq!(signed_version("timestamp:1\tfile:Orrery.app.tar.gz"), None);
    verify_offer(
        b"setup bytes",
        &offer_of("0.30.0", old.clone()),
        &key.public(),
    )
    .unwrap();
    let why = verify_offer(b"setup bytes", &offer_of("9.0.0", old), &key.public()).unwrap_err();
    assert!(
        why.contains("signed as version 0.30.0") && why.contains("getorrery.dev"),
        "{why}"
    );
    // A signed name with no version (the Mac archive) still goes on the signature alone.
    let mac = key.sign_as(b"setup bytes", "Orrery.app.tar.gz");
    verify_offer(b"setup bytes", &offer_of("9.0.0", mac), &key.public()).unwrap();
}

#[test]
fn a_saved_setup_changed_after_its_download_is_refused_before_it_runs() {
    let key = Key::new(1);
    let offer = offer_of(
        "0.31.0",
        key.sign_as(b"setup bytes", "Orrery_0.31.0_x64-setup.exe"),
    );
    let dir = std::env::temp_dir().join(format!("orrery-update-saved-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Orrery_0.31.0_setup.exe");
    std::fs::write(&file, b"setup bytes").unwrap();
    verify_saved(&file, &offer, &key.public()).unwrap();
    std::fs::write(&file, b"setup bytez").unwrap();
    let why = verify_saved(&file, &offer, &key.public()).unwrap_err();
    assert!(why.contains("not signed by Orrery"), "{why}");
    std::fs::remove_file(&file).unwrap();
    assert!(
        verify_saved(&file, &offer, &key.public())
            .unwrap_err()
            .contains("download it anew")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_embedded_key_is_a_minisign_public_key() {
    let text = String::from_utf8(B64.decode(PUBKEY).unwrap()).unwrap();
    minisign_verify::PublicKey::decode(&text).unwrap();
}

const CHANGELOG_FILE: &str = r#"[
  { "tag": "v0.30.3", "channel": "beta", "date": "December 8, 2026", "ref": "85626e0",
    "summary": "Copy and paste work in terminals",
    "commits": [
      { "type": "fix", "hash": "85626e0", "scope": "desktop", "msg": "Copy and paste" },
      { "type": "feat", "msg": "Right click" }
    ] },
  { "tag": "v0.30.2", "date": "December 5, 2026", "summary": "Import as agents", "commits": [] }
]"#;

#[test]
fn the_changelog_reads_newest_first() {
    let r = parse_changelog(CHANGELOG_FILE).unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r[0]["tag"], "v0.30.3");
    assert_eq!(r[0]["date"], "December 8, 2026");
    assert_eq!(r[0]["summary"], "Copy and paste work in terminals");
    assert_eq!(
        r[0]["commits"][0],
        serde_json::json!({ "type": "fix", "scope": "desktop", "msg": "Copy and paste" })
    );
    assert_eq!(
        r[0]["commits"][1],
        serde_json::json!({ "type": "feat", "msg": "Right click" })
    );
    assert_eq!(r[1]["tag"], "v0.30.2");
}

#[test]
fn a_changelog_with_missing_fields_still_reads() {
    let r = parse_changelog(
        r#"{ "releases": [ { "summary": "no tag" }, { "tag": "v1.0.0", "commits": [ { "msg": "x" }, { "type": "feat" } ] }, { "tag": "v0.9.0", "commits": "nope" } ] }"#,
    )
    .unwrap();
    assert_eq!(r.len(), 2, "the entry with no tag is left out");
    assert_eq!(
        r[0],
        serde_json::json!({ "tag": "v1.0.0", "date": "", "summary": "", "commits": [ { "type": "fix", "msg": "x" } ] })
    );
    assert_eq!(r[1]["commits"], serde_json::json!([]));
}

#[test]
fn a_changelog_that_is_garbage_is_refused() {
    assert!(parse_changelog("<html>").is_err());
    assert!(parse_changelog(r#"{ "tag": "v1" }"#).is_err());
    assert!(parse_changelog("42").is_err());
    assert_eq!(parse_changelog("[]").unwrap().len(), 0);
}

#[test]
fn a_failed_automatic_check_looks_again_sooner() {
    use std::time::Duration;
    assert_eq!(next_wait(0), Duration::from_secs(3600));
    assert_eq!(next_wait(1), Duration::from_secs(5 * 60));
    assert_eq!(next_wait(2), Duration::from_secs(15 * 60));
    assert_eq!(next_wait(3), Duration::from_secs(3600));
    assert_eq!(next_wait(40), Duration::from_secs(3600));
}

#[test]
fn an_app_open_all_day_sees_a_release_of_the_same_day() {
    // 0.30.18 opened at 10:17 UTC, 0.30.20 out at 19:06: the next automatic check comes within the hour.
    let (opened, released) = (10 * 3600 + 17 * 60, 19 * 3600 + 6 * 60);
    let mut check = opened;
    while check < released {
        check += next_wait(0).as_secs();
    }
    assert!(
        check - released <= 3600,
        "seen {} min after the release",
        (check - released) / 60
    );
}

#[test]
fn the_wait_counts_the_wall_clock_so_a_computer_that_slept_checks_on_waking() {
    use std::time::{Duration, SystemTime};
    let since = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let hour = Duration::from_secs(3600);
    assert_eq!(left(since, since, hour), Some(hour));
    assert_eq!(
        left(since, since + Duration::from_secs(600), hour),
        Some(Duration::from_secs(3000))
    );
    // Asleep for 8 hours: the wait is over at once.
    assert_eq!(left(since, since + 8 * hour, hour), None);
    assert_eq!(left(since, since + hour, hour), None);
    // A clock set back counts as no time gone.
    assert_eq!(left(since, since - hour, hour), Some(hour));
}

#[test]
fn check_error_is_set_by_a_failed_check_and_cleared_by_a_good_one() {
    let mut c = Checked::default();
    let fresh = c.stamp(serde_json::json!({ "state": "none" }));
    assert_eq!(fresh["current"], env!("CARGO_PKG_VERSION"));
    assert!(fresh.get("checked").is_none() && fresh.get("checkError").is_none());

    c.record(
        Err("could not reach the update server: check the connection".into()),
        "2026-12-08T10:00:00Z".into(),
    );
    let failed = c.stamp(serde_json::json!({ "state": "available", "version": "9.9.9" }));
    assert_eq!(failed["state"], "available", "the state stays as it was");
    assert_eq!(failed["checked"], "2026-12-08T10:00:00Z");
    assert!(
        failed["checkError"]
            .as_str()
            .unwrap()
            .contains("check the connection")
    );

    c.record(Ok(()), "2026-12-08T10:05:00Z".into());
    let good = c.stamp(serde_json::json!({ "state": "none" }));
    assert_eq!(good["checked"], "2026-12-08T10:05:00Z");
    assert!(good.get("checkError").is_none());
}

#[test]
fn times_are_rfc3339_utc() {
    assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(rfc3339(1_796_731_199), "2026-12-08T11:59:59Z");
}
