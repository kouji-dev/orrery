//! The per-repo cache layer's key (platform decision 0006 §5).
//!
//! After a successful setup the session container is committed to
//! `orrery-cache:<repo>-<lock>`. `<repo>` names the repository (its `origin`
//! URL, else its path); `<lock>` covers every lockfile and version pin under a
//! package root, the manifest's installs and toolchains, and the base image.
//! Change any of them and the tag changes, so a stale layer is never reused.

use std::path::Path;

use crate::manifest::EnvironmentManifest;

/// The repository the image is committed under.
pub const REPO: &str = "orrery-cache";

/// Files whose content decides what an install produces.
pub const LOCKFILES: &[&str] = &[
    "pnpm-lock.yaml",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "uv.lock",
    "poetry.lock",
    "Pipfile.lock",
    "requirements.txt",
    "Cargo.lock",
    "go.sum",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "gradle.lockfile",
    "Gemfile.lock",
    "packages.lock.json",
    ".tool-versions",
    "mise.toml",
    ".nvmrc",
    ".python-version",
    "rust-toolchain.toml",
    "rust-toolchain",
    "global.json",
];

/// A stable name for the repository at `root`: its `origin` URL when it has
/// one (so two clones share a cache), else its absolute path.
#[must_use]
pub fn repo_key(root: &Path) -> String {
    if let Ok(repo) = gix::open(root) {
        if let Ok(Some(remote)) = repo
            .find_default_remote(gix::remote::Direction::Fetch)
            .transpose()
        {
            if let Some(url) = remote.url(gix::remote::Direction::Fetch) {
                return url.to_bstring().to_string();
            }
        }
    }
    root.canonicalize()
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

/// 12 hex characters of the repo key.
#[must_use]
pub fn repo_hash(repo_key: &str) -> String {
    short(blake3::hash(repo_key.as_bytes()))
}

/// 12 hex characters over the lockfiles of every install root, the
/// manifest's toolchains and installs, and the base image.
#[must_use]
pub fn lock_hash(root: &Path, manifest: &EnvironmentManifest, base_image: &str) -> String {
    let mut h = blake3::Hasher::new();
    h.update(base_image.as_bytes());
    h.update(b"\0");
    let mut m = manifest.clone();
    m.normalise();
    for t in &m.toolchains {
        h.update(format!("tool {} {} {}\n", t.dir, t.tool, t.version).as_bytes());
    }
    let mut dirs: Vec<&str> = m.installs.iter().map(|i| i.dir.as_str()).collect();
    for i in &m.installs {
        h.update(format!("install {} {}\n", i.dir, i.cmd).as_bytes());
    }
    if !dirs.contains(&".") {
        dirs.push(".");
    }
    dirs.sort_unstable();
    dirs.dedup();
    for dir in dirs {
        let base = if dir == "." {
            root.to_path_buf()
        } else {
            root.join(dir)
        };
        for name in LOCKFILES {
            if let Ok(bytes) = std::fs::read(base.join(name)) {
                h.update(format!("file {dir}/{name} {}\n", bytes.len()).as_bytes());
                h.update(&bytes);
            }
        }
    }
    short(h.finalize())
}

/// `orrery-cache:<repo>-<lock>`'s tag part.
#[must_use]
pub fn tag(repo_hash: &str, lock_hash: &str) -> String {
    format!("{repo_hash}-{lock_hash}")
}

/// The full image reference.
#[must_use]
pub fn image_ref(repo_hash: &str, lock_hash: &str) -> String {
    format!("{REPO}:{}", tag(repo_hash, lock_hash))
}

fn short(h: blake3::Hash) -> String {
    h.to_hex()[..12].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Install;

    #[test]
    fn lock_hash_moves_with_a_lockfile() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pnpm-lock.yaml"), "a").unwrap();
        let m = EnvironmentManifest {
            installs: vec![Install {
                dir: ".".into(),
                cmd: "pnpm install".into(),
            }],
            ..Default::default()
        };
        let a = lock_hash(dir.path(), &m, "img:1");
        assert_eq!(a, lock_hash(dir.path(), &m, "img:1"), "stable");
        std::fs::write(dir.path().join("pnpm-lock.yaml"), "b").unwrap();
        let b = lock_hash(dir.path(), &m, "img:1");
        assert_ne!(a, b, "lockfile content is in the key");
        assert_ne!(
            b,
            lock_hash(dir.path(), &m, "img:2"),
            "base image is in the key"
        );
        assert_eq!(image_ref("r", "l"), "orrery-cache:r-l");
    }
}
