//! Fetching the index over HTTPS, and the revocations it carries
//! (decision 0065 §4–5).
//!
//! # Not through the broker
//!
//! Installing is the person's own act at their terminal, not a session's tool
//! call, so the fetch does not go through the broker (the reasoning of
//! decision 0051). It is recorded all the same: the caller writes the fetch to
//! the audit stream.
//!
//! # Verified before it is read
//!
//! The detached signature is checked over the raw bytes **before** the document
//! is parsed, and only a verified document is written to the cache. A fetch
//! that fails falls back to the cached copy, which is verified again.
//!
//! The transport is a trait, [`Http`], so this crate links no TLS stack and its
//! tests open no socket. `orrery-cli` implements it.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::RegistryError;
use crate::index::{Index, Timestamp};
use crate::pin::ManagedRegistry;
use crate::verify::{Keyring, PublicKey, verify_detached};

/// Orrery's public index: the verified tier.
pub const PUBLIC_INDEX: &str = "https://orrery.kouji.dev/registry/index.toml";

/// Orrery's index keys: `(id, public hex, valid from, valid until)`, with
/// overlapping windows when one rotates (plan 15's keyring).
///
/// shortcut: empty until the `kouji-dev/orrery-registry` signing key is made
/// (`orrery registry init`, see `deploy/registry/README.md`); paste its public
/// half here. Until then the public index refuses with [`RegistryError::NoIndexKey`]
/// before any fetch, and `[registry] key` in `~/.orrery/config.toml` stands in.
pub const ORRERY_KEYS: &[(&str, &str, &str, &str)] = &[];

/// The keys Orrery signs its public index with.
#[must_use]
pub fn orrery_keyring() -> Keyring {
    Keyring::new(
        ORRERY_KEYS
            .iter()
            .filter_map(|(id, hex, from, until)| PublicKey::new(*id, hex, from, until).ok())
            .collect(),
    )
}

/// One key from configuration, in force for as long as the index is.
///
/// Under the id `managed`, the id `orrery registry init` signs with by default
/// and the one the managed layer's key has always had.
///
/// # Errors
///
/// [`RegistryError::Malformed`] when it is not 32 bytes of hex.
pub fn configured_keyring(id: &str, hex: &str) -> Result<Keyring, RegistryError> {
    Ok(Keyring::new(vec![PublicKey::new(
        id,
        hex,
        "1970-01-01T00:00:00Z",
        "9999-12-31T23:59:59Z",
    )?]))
}

/// What a GET answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// `304`: the copy whose ETag was sent is current.
    NotModified,
    /// `200`, with the body and its ETag.
    Body {
        /// The bytes.
        bytes: Vec<u8>,
        /// The `ETag` header, if any.
        etag: Option<String>,
    },
}

/// A blocking GET. Any status other than 200 and 304 is an `Err`.
pub trait Http: Send + Sync {
    /// GET `url`, sending `If-None-Match: <etag>` when one is given.
    ///
    /// # Errors
    ///
    /// A sentence saying what failed.
    fn get(&self, url: &str, etag: Option<&str>) -> Result<Reply, String>;
}

/// `[registry]` as the user layer (`~/.orrery/config.toml`) states it.
///
/// Only the user layer: a workspace a person merely cloned must not be able to
/// redirect what a bare name resolves to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserRegistry {
    /// `index`: another index URL (or path) instead of the public one.
    pub index: Option<String>,
    /// `key`: the hex public key that index is signed with.
    pub key: Option<String>,
}

impl UserRegistry {
    /// Read `[registry]` out of a config file's text. No table is the default.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Syntax`] when the file is not TOML.
    pub fn from_toml(text: &str, file: &Path) -> Result<Self, RegistryError> {
        let doc: toml::Value = toml::from_str(text).map_err(|e| RegistryError::Syntax {
            file: file.display().to_string(),
            message: e.message().to_owned(),
        })?;
        let get = |key: &str| {
            doc.get("registry")
                .and_then(|t| t.get(key))
                .and_then(toml::Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(ToOwned::to_owned)
        };
        Ok(Self {
            index: get("index"),
            key: get("key"),
        })
    }
}

/// Which index a bare name resolves against, and the key that signs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// The URL or path.
    pub index: String,
    /// The key configured with it; `None` means Orrery's own keys.
    pub key: Option<String>,
}

impl Chosen {
    /// The keyring this index is checked against.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Malformed`] for a configured key that is not hex.
    pub fn keyring(&self) -> Result<Keyring, RegistryError> {
        match &self.key {
            Some(hex) => configured_keyring("managed", hex),
            None if self.index == PUBLIC_INDEX => Ok(orrery_keyring()),
            None => Ok(Keyring::default()),
        }
    }
}

/// Managed index, else the user's, else the public one — unless the managed
/// layer forbids the public one (`public = false`).
///
/// # Errors
///
/// [`RegistryError::PublicIndexForbidden`].
pub fn choose_index(
    managed: Option<&ManagedRegistry>,
    user: &UserRegistry,
) -> Result<Chosen, RegistryError> {
    if let Some(m) = managed.filter(|m| !m.index.trim().is_empty()) {
        return Ok(Chosen {
            index: m.index.clone(),
            key: m.key.clone(),
        });
    }
    let chosen = match &user.index {
        Some(index) => Chosen {
            index: index.clone(),
            key: user.key.clone(),
        },
        None => Chosen {
            index: PUBLIC_INDEX.to_owned(),
            key: user.key.clone(),
        },
    };
    if let Some(m) = managed.filter(|m| !m.public)
        && chosen.index == PUBLIC_INDEX
    {
        return Err(RegistryError::PublicIndexForbidden {
            file: m.file.display().to_string(),
        });
    }
    Ok(chosen)
}

/// `https://`, or `http://` to this machine (tests, a local mirror).
///
/// # Errors
///
/// [`RegistryError::InsecureIndex`].
pub fn check_url(url: &str) -> Result<(), RegistryError> {
    let loopback = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
        .iter()
        .any(|p| {
            url.strip_prefix(p)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
        });
    if url.starts_with("https://") || loopback {
        Ok(())
    } else {
        Err(RegistryError::InsecureIndex {
            index: url.to_owned(),
        })
    }
}

/// A verified index, as fetched.
#[derive(Clone, Debug)]
pub struct Fetched {
    /// The document.
    pub index: Index,
    /// The exact text that was verified.
    pub text: String,
    /// The key that verified it.
    pub key: String,
    /// `false` when the server said 304 and the cached copy was used.
    pub changed: bool,
    /// Set when the network failed and the verified cache was used instead.
    pub offline: Option<String>,
}

/// Where one URL's verified copy is cached.
#[must_use]
pub fn cache_dir(cache: &Path, url: &str) -> PathBuf {
    let digest = hex::encode(Sha256::digest(url.as_bytes()));
    cache.join(&digest[..16])
}

/// Fetch `url` and `url.sig`, verify, parse, check freshness, cache.
///
/// # Errors
///
/// [`RegistryError::InsecureIndex`], [`RegistryError::NoIndexKey`],
/// [`RegistryError::IndexFetch`], anything signature verification returns
/// (a tampered index is [`RegistryError::BadSignature`]), and
/// [`RegistryError::Expired`].
pub fn fetch_index(
    http: &dyn Http,
    url: &str,
    keyring: &Keyring,
    now: &Timestamp,
    cache: &Path,
) -> Result<Fetched, RegistryError> {
    check_url(url)?;
    if keyring.keys().is_empty() {
        return Err(RegistryError::NoIndexKey {
            index: url.to_owned(),
        });
    }
    let dir = cache_dir(cache, url);
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let cached = match (read("index.toml"), read("index.toml.sig")) {
        (Some(text), Some(sig)) => Some((text, sig)),
        _ => None,
    };
    let etag = cached.as_ref().and_then(|_| read("etag"));
    let failed = |message: String| RegistryError::IndexFetch {
        index: url.to_owned(),
        message,
    };

    let (text, sig, new_etag, changed, offline) = match http.get(url, etag.as_deref()) {
        Ok(Reply::NotModified) => {
            let (text, sig) =
                cached.ok_or_else(|| failed("304 Not Modified with no cached copy".to_owned()))?;
            (text, sig, None, false, None)
        }
        Ok(Reply::Body { bytes, etag }) => {
            let text = String::from_utf8(bytes).map_err(|_| failed("not UTF-8".to_owned()))?;
            let sig = match http.get(&format!("{url}.sig"), None).map_err(failed)? {
                Reply::Body { bytes, .. } => String::from_utf8_lossy(&bytes).into_owned(),
                Reply::NotModified => return Err(failed("304 for the signature".to_owned())),
            };
            (text, sig, etag, true, None)
        }
        Err(e) => match cached {
            Some((text, sig)) => (text, sig, None, false, Some(e)),
            None => return Err(failed(e)),
        },
    };

    // The signature first: nothing reads an unverified byte.
    let key = verify_detached(
        &format!("index {url}"),
        text.as_bytes(),
        sig.trim(),
        keyring,
        now,
    )?;
    let index = Index::parse(&text, url)?;
    index.check_fresh(now, url, url)?;

    if changed {
        std::fs::create_dir_all(&dir).map_err(|e| RegistryError::io(&dir, &e))?;
        let write = |name: &str, body: &str| {
            let path = dir.join(name);
            std::fs::write(&path, body).map_err(|e| RegistryError::io(&path, &e))
        };
        write("index.toml", &text)?;
        write("index.toml.sig", sig.trim())?;
        match &new_etag {
            Some(tag) => write("etag", tag)?,
            None => {
                let _ = std::fs::remove_file(dir.join("etag"));
            }
        }
    }
    Ok(Fetched {
        index,
        text,
        key,
        changed,
        offline,
    })
}

/// Where a layer keeps the revocations of the last index fetched.
pub const REVOKED_FILE: &str = "registry/revoked.toml";

/// Write the index's `revoked` list under a layer root, for the load path.
///
/// # Errors
///
/// [`RegistryError::Io`].
pub fn write_revoked(layer_root: &Path, index: &Index, url: &str) -> Result<(), RegistryError> {
    #[derive(serde::Serialize)]
    struct File<'a> {
        index: &'a str,
        revoked: &'a [crate::index::Revoked],
    }
    let path = layer_root.join(REVOKED_FILE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| RegistryError::io(parent, &e))?;
    }
    let text = toml::to_string(&File {
        index: url,
        revoked: &index.revoked,
    })
    .map_err(|e| RegistryError::Syntax {
        file: path.display().to_string(),
        message: e.to_string(),
    })?;
    std::fs::write(&path, text).map_err(|e| RegistryError::io(&path, &e))
}

/// Why the extension installed at `ext_dir` must not load: its exact version
/// was revoked by the last index this layer fetched. `None` otherwise.
#[must_use]
pub fn revoked_refusal(ext_dir: &Path, id: &str, version: &semver::Version) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct File {
        index: String,
        #[serde(default)]
        revoked: Vec<crate::index::Revoked>,
    }
    let layer_root = ext_dir.parent()?.parent()?;
    let text = std::fs::read_to_string(layer_root.join(REVOKED_FILE)).ok()?;
    let file: File = toml::from_str(&text).ok()?;
    let hit = file
        .revoked
        .iter()
        .find(|r| r.id == id && &r.version == version)?;
    Some(format!(
        "{id}@{version} was revoked from the registry index {}: {} — remove it (`orrery remove {id}`) or install another version",
        file.index, hit.reason
    ))
}
