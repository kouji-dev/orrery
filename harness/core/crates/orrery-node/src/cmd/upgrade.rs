//! `upgrade { version }`: move a cloud instance to another release of Orrery
//! (platform decision 0030 §4). Only the official releases, by version: the
//! command carries no address.
//!
//! The node downloads and checks the new binary beside its own, then hands the
//! swap to a transient systemd unit ([`SWAP_SH`]), because the swap restarts
//! the node. The unit keeps the old binary as `orrery.old`, restarts every
//! node of the instance and watches them; if one does not stay up it puts the
//! old binary back. What came of it is one line in `upgrade.result`, which
//! the node running after it reports ([`settle`]).
//!
//! Limits: every machine of the instance moves together (one binary); a turn
//! in flight stops, its session resumes on its next message (harness decision
//! 0048); an older version is refused, since the session store only migrates
//! forward.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orrery_relay::cloud::{Cloud, CloudError};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

/// Where the official releases are; an upgrade never fetches from elsewhere.
const RELEASES: &str = "https://github.com/kouji-dev/orrery-releases/releases/download";
/// The transient unit that swaps the binary.
const UNIT: &str = "orrery-upgrade";
/// The most an archive may weigh.
const MAX_ARCHIVE: usize = 300 << 20;
const DOWNLOAD_WAIT: Duration = Duration::from_secs(600);
/// How long a swap may take, the restarts included; after it the version that
/// runs decides.
const SETTLE_WAIT: Duration = Duration::from_secs(25 * 60);

/// `swap.sh <binary> <new> <result> <id>`: see the module.
const SWAP_SH: &str = r#"#!/bin/sh
# Orrery: replace the binary, restart the instance's nodes, put it back if
# one does not stay up. Written by the node's `upgrade` command.
set -u
bin=$1 new=$2 result=$3 id=$4
end() {
  printf '%s %s\n' "$id" "$1" >"$result.new" && mv -f "$result.new" "$result"
  rm -rf "$(dirname "$new")"
  exit 0
}
units=$(systemctl list-units --plain --no-legend --state=active 'orrery-node@*' | cut -d' ' -f1)
[ -n "$units" ] || end "failed: no orrery-node@ service runs on this machine, so nothing was replaced"
up() { # every node restarted, and still running after a minute
  # shellcheck disable=SC2086
  systemctl restart $units || return 1
  n=0
  while [ "$n" -lt "${ORRERY_UPGRADE_CHECKS:-60}" ]; do
    sleep 1
    for u in $units; do
      systemctl is-active --quiet "$u" || return 1
    done
    n=$((n + 1))
  done
}
cp -p "$bin" "$bin.old" || end "failed: could not keep the old binary (is the disk full?)"
mv -f "$new" "$bin" || end "failed: could not replace $bin"
if up; then
  end ok
fi
mv -f "$bin.old" "$bin"
# shellcheck disable=SC2086
systemctl restart $units
end "failed: the new version did not stay up, so the old one is back; journalctl -u 'orrery-node@*' on the server says why"
"#;

/// What the node running after the swap has to report.
#[derive(Debug, Serialize, Deserialize)]
struct Waiting {
    /// Cloud's id of the command.
    command: String,
    version: String,
    result: PathBuf,
}

fn waiting_file(node_dir: &Path) -> PathBuf {
    node_dir.join("upgrade.json")
}

/// `x.y.z` as numbers: the only shape taken, so a version is never a path.
fn release(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version
        .split('.')
        .map(|p| {
            let plain = !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit());
            plain.then(|| p.parse().ok()).flatten()
        })
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Whether to go from `current` to `version`: `Ok(false)` when it runs already.
fn check_version(current: &str, version: &str) -> Result<bool, String> {
    let wanted = release(version)
        .ok_or_else(|| format!("`{version}` is not a release: write a version like 0.6.0"))?;
    match release(current) {
        Some(now) if now == wanted => Ok(false),
        Some(now) if now > wanted => Err(format!(
            "this machine runs {current}, newer than {version}: a session store only moves forward; pick a version above {current}"
        )),
        _ => Ok(true),
    }
}

/// The archive's address and its sha256, from the release's own manifest.
fn archive_of(manifest: &[u8], version: &str, target: &str) -> Result<(String, String), String> {
    let m: serde_json::Value = serde_json::from_slice(manifest)
        .map_err(|e| format!("the manifest of release {version} does not read: {e}"))?;
    if m["version"].as_str() != Some(version) {
        return Err(format!(
            "asked for release {version}, its manifest says {}",
            m["version"]
        ));
    }
    let t = &m["targets"][target];
    let (Some(url), Some(sha)) = (t["url"].as_str(), t["sha256"].as_str()) else {
        return Err(format!("release {version} has no build for {target}"));
    };
    if !url.starts_with(&format!("{RELEASES}/harness-v{version}/")) {
        return Err(format!(
            "release {version}'s manifest points outside the release ({url}); nothing was installed"
        ));
    }
    Ok((url.to_owned(), sha.to_ascii_lowercase()))
}

fn check_sha256(bytes: &[u8], want: &str) -> Result<(), String> {
    let got: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got == want {
        return Ok(());
    }
    Err(format!(
        "the download's checksum is {got}, the release says {want}; nothing was installed, try again"
    ))
}

async fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let failed = |e: reqwest::Error| format!("could not download {url}: {e}");
    let mut response = orrery_relay::cloud::http_client()
        .get(url)
        .timeout(DOWNLOAD_WAIT)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(failed)?;
    let mut out = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        out.extend_from_slice(&chunk);
        if out.len() > MAX_ARCHIVE {
            return Err(format!("{url} is larger than any Orrery release"));
        }
    }
    Ok(out)
}

/// The folder one upgrade works in, beside the binary (so the swap is a
/// rename). It is also the lock: two machines of an instance share the binary.
fn work_dir(lib: &Path) -> Result<PathBuf, String> {
    let dir = lib.join("upgrade");
    let stale = std::fs::metadata(&dir)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age > SETTLE_WAIT);
    if stale {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir(&dir).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "another upgrade is running on this instance; wait for it to end".to_owned()
        } else {
            format!("could not make {}: {e}", dir.display())
        }
    })?;
    Ok(dir)
}

/// Unpack and try the new binary, then start the swap.
fn stage(
    archive: &[u8],
    dir: &Path,
    exe: &Path,
    node_dir: &Path,
    waiting: &Waiting,
) -> Result<(), String> {
    let write = |path: &Path, bytes: &[u8]| {
        std::fs::write(path, bytes).map_err(|e| format!("could not write {}: {e}", path.display()))
    };
    let system = |tool: &str, args: Vec<String>| crate::cmd::node::system(tool, &args);
    let (tar, new, script) = (
        dir.join("orrery.tar.gz"),
        dir.join("orrery"),
        dir.join("swap.sh"),
    );
    write(&tar, archive)?;
    system(
        "tar",
        vec![
            "-xzf".into(),
            tar.display().to_string(),
            "-C".into(),
            dir.display().to_string(),
            "orrery".into(),
        ],
    )?;
    let said = orrery_ext_api::proc::command(&new)
        .arg("--version")
        .output()
        .map_err(|e| format!("the new binary does not run on this machine: {e}"))?;
    let said = String::from_utf8_lossy(&said.stdout).into_owned();
    if !said.split_whitespace().any(|w| w == waiting.version) {
        return Err(format!(
            "the new binary says it is `{}`, not {}; nothing was installed",
            said.trim(),
            waiting.version
        ));
    }
    write(&script, SWAP_SH.as_bytes())?;
    let file = waiting_file(node_dir);
    write(&file, &serde_json::to_vec(waiting).unwrap_or_default())?;
    system(
        "systemd-run",
        vec![
            format!("--unit={UNIT}"),
            "--collect".into(),
            "--quiet".into(),
            "/bin/sh".into(),
            script.display().to_string(),
            exe.display().to_string(),
            new.display().to_string(),
            waiting.result.display().to_string(),
            waiting.command.clone(),
        ],
    )
    .inspect_err(|_| {
        let _ = std::fs::remove_file(&file);
    })
}

/// Do an `upgrade`. `Ok(true)`: the swap started, [`settle`] acknowledges the
/// command. `Ok(false)`: that version runs already.
pub(super) async fn start(
    cloud: &Cloud,
    token: &str,
    id: &str,
    version: &str,
    node_dir: &Path,
) -> Result<bool, String> {
    if !check_version(env!("CARGO_PKG_VERSION"), version)? {
        return Ok(false);
    }
    let exe = std::env::current_exe().map_err(|e| format!("where is this binary? {e}"))?;
    let lib = exe.parent().unwrap_or(Path::new("/")).to_path_buf();
    let dir = work_dir(&lib)?;
    let swap = async {
        // Marked running, or not started: a command Cloud still holds as pending
        // is handed to the node after the swap, and one it gave up on is over.
        cloud
            .node_progress(token, id, &[format!("downloading Orrery {version}")])
            .await
            .map_err(|e| {
                format!("could not tell Cloud the upgrade starts ({e}); ask for it again")
            })?;
        let base = format!("{RELEASES}/harness-v{version}");
        let manifest = fetch(&format!("{base}/harness-latest.json")).await?;
        let target = format!("{}-unknown-linux-musl", std::env::consts::ARCH);
        let (url, sha) = archive_of(&manifest, version, &target)?;
        let archive = fetch(&url).await?;
        check_sha256(&archive, &sha)?;
        let line = "checked; replacing the binary and restarting the instance's nodes";
        let _ = cloud.node_progress(token, id, &[line.to_owned()]).await;
        let waiting = Waiting {
            command: id.to_owned(),
            version: version.to_owned(),
            result: lib.join("upgrade.result"),
        };
        let (work, exe, node_dir) = (dir.clone(), exe.clone(), node_dir.to_path_buf());
        tokio::task::spawn_blocking(move || stage(&archive, &work, &exe, &node_dir, &waiting))
            .await
            .map_err(|e| e.to_string())?
    }
    .await;
    if swap.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    swap.map(|()| true)
}

/// What the swap of `command` came to, once `text` (the result file) says.
fn outcome(text: &str, command: &str) -> Option<Option<String>> {
    let said = text.trim().strip_prefix(command)?.strip_prefix(' ')?;
    Some((said != "ok").then(|| {
        said.strip_prefix("failed: ")
            .unwrap_or("the upgrade failed")
            .to_owned()
    }))
}

/// Report the upgrade this node was waiting on, if there is one: called by the
/// node that started it and by the one that runs after the swap.
pub(super) async fn settle(cloud: Cloud, token: Arc<Mutex<String>>, node_dir: PathBuf) {
    let file = waiting_file(&node_dir);
    let Some(waiting) = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Waiting>(&b).ok())
    else {
        return;
    };
    let deadline = tokio::time::Instant::now() + SETTLE_WAIT;
    let failed = loop {
        let text = std::fs::read_to_string(&waiting.result).unwrap_or_default();
        if let Some(outcome) = outcome(&text, &waiting.command) {
            break outcome;
        }
        if tokio::time::Instant::now() >= deadline {
            // The server restarted in the middle: what runs is the answer.
            break (env!("CARGO_PKG_VERSION") != waiting.version).then(|| {
                "the upgrade was interrupted and the old version runs; ask for it again".to_owned()
            });
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    };
    loop {
        let held = token.lock().expect("token").clone();
        match cloud
            .node_ack(&held, &waiting.command, failed.as_deref())
            .await
        {
            Err(CloudError::Api { status, .. }) if status != 401 && status < 500 => break,
            Err(_) => tokio::time::sleep(Duration::from_secs(10)).await,
            Ok(_) => break,
        }
    }
    let _ = std::fs::remove_file(&file);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_takes_a_newer_release_only() {
        assert_eq!(check_version("0.5.0", "0.6.0"), Ok(true));
        assert_eq!(check_version("0.9.0", "0.10.0"), Ok(true), "by number");
        assert_eq!(check_version("0.5.0", "0.5.0"), Ok(false));
        assert!(
            check_version("0.5.0", "0.4.9")
                .unwrap_err()
                .contains("above 0.5.0")
        );
        for bad in [
            "",
            "latest",
            "v0.6.0",
            "0.6",
            "0.6.0-rc1",
            "../0.6.0",
            "0.6.0/x",
            "1.2.3.4",
            "+1.0.0",
        ] {
            assert!(check_version("0.5.0", bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn upgrade_reads_only_the_releases_own_archive() {
        let target = "x86_64-unknown-linux-musl";
        let manifest = |version: &str, url: &str| {
            serde_json::to_vec(&serde_json::json!({
                "version": version,
                "targets": { target: { "url": url, "sha256": "AB", "size": 1 } },
            }))
            .unwrap()
        };
        let good = format!("{RELEASES}/harness-v0.6.0/orrery-0.6.0-{target}.tar.gz");
        assert_eq!(
            archive_of(&manifest("0.6.0", &good), "0.6.0", target),
            Ok((good.clone(), "ab".to_owned()))
        );
        assert!(archive_of(&manifest("0.6.1", &good), "0.6.0", target).is_err());
        assert!(archive_of(&manifest("0.6.0", &good), "0.6.0", "arm").is_err());
        for url in [
            "https://evil.example/orrery.tar.gz",
            "https://github.com/kouji-dev/orrery-releases/releases/download/harness-v0.1.0/x.tar.gz",
        ] {
            let why = archive_of(&manifest("0.6.0", url), "0.6.0", target).unwrap_err();
            assert!(why.contains("nothing was installed"), "{why}");
        }
        assert!(archive_of(b"<html>", "0.6.0", target).is_err());
    }

    #[test]
    fn upgrade_refuses_a_wrong_checksum() {
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(check_sha256(b"abc", abc), Ok(()));
        assert!(check_sha256(b"abd", abc).is_err());
        assert!(check_sha256(b"abc", "").is_err());
    }

    #[test]
    fn upgrade_reads_its_own_result_only() {
        assert_eq!(outcome("c1 ok\n", "c1"), Some(None));
        assert_eq!(
            outcome("c1 failed: the disk is full\n", "c1"),
            Some(Some("the disk is full".to_owned()))
        );
        assert_eq!(outcome("c0 ok\n", "c1"), None, "an earlier upgrade's");
        assert_eq!(outcome("c10 ok\n", "c1"), None);
        assert_eq!(outcome("", "c1"), None);
    }

    #[test]
    fn upgrade_runs_once_at_a_time_on_an_instance() {
        let lib = tempfile::tempdir().unwrap();
        let dir = work_dir(lib.path()).unwrap();
        assert!(
            work_dir(lib.path())
                .unwrap_err()
                .contains("another upgrade")
        );
        std::fs::remove_dir_all(dir).unwrap();
        assert!(work_dir(lib.path()).is_ok());
    }

    /// The script itself, with a `systemctl` that says what `state` holds.
    #[cfg(unix)]
    fn swap(state: &str) -> (String, String, String) {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        std::fs::create_dir(at("stub")).unwrap();
        std::fs::create_dir(at("upgrade")).unwrap();
        std::fs::write(at("orrery"), "old").unwrap();
        std::fs::write(at("upgrade/orrery"), "new").unwrap();
        std::fs::write(at("swap.sh"), SWAP_SH).unwrap();
        let stub = format!(
            "#!/bin/sh\necho \"$1 $(cat {bin})\" >>{calls}\ncase $1 in\nlist-units) echo 'orrery-node@default.service loaded active running' ;;\nis-active) {state} ;;\nesac\n",
            bin = at("orrery").display(),
            calls = at("calls").display(),
        );
        std::fs::write(at("stub/systemctl"), stub).unwrap();
        std::fs::set_permissions(at("stub/systemctl"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        let status = std::process::Command::new("/bin/sh")
            .arg(at("swap.sh"))
            .args([at("orrery"), at("upgrade/orrery"), at("result")])
            .arg("c1")
            .env("PATH", format!("{}:{path}", at("stub").display()))
            .env("ORRERY_UPGRADE_CHECKS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        assert!(!at("upgrade").exists(), "its folder, the lock, goes");
        let read = |n: &str| std::fs::read_to_string(at(n)).unwrap_or_default();
        (read("orrery"), read("result"), read("calls"))
    }

    #[cfg(unix)]
    #[test]
    fn upgrade_keeps_the_new_binary_when_the_node_stays_up() {
        let (bin, result, calls) = swap("exit 0");
        assert_eq!(bin, "new");
        assert_eq!(outcome(&result, "c1"), Some(None));
        assert!(calls.contains("restart new"), "{calls}");
    }

    #[cfg(unix)]
    #[test]
    fn upgrade_puts_the_old_binary_back_when_the_node_does_not_come_up() {
        let (bin, result, calls) = swap("exit 3");
        assert_eq!(bin, "old");
        assert!(
            outcome(&result, "c1")
                .unwrap()
                .unwrap()
                .contains("the old one is back"),
            "{result}"
        );
        assert!(
            calls.contains("restart new") && calls.contains("restart old"),
            "{calls}"
        );
    }
}
