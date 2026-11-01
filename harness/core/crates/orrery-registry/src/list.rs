//! Orrery's public extension list (decision 0097): one JSON file at the root
//! of `kouji-dev/orrery-releases` `main`, fetched over HTTPS, **not signed**.
//!
//! An author lists an extension by opening a pull request that adds an entry.
//! Trust is who can push to that `main` (maintainers, behind a ruleset) and
//! HTTPS. A bare name resolves to the entry's own `source` — the same string
//! `orrery install` takes — so a listed extension installs exactly as
//! `npm:…`, `crate:…` or its git URL would: `pinned: false`, grants asked.
//!
//! A signed, pinned index (`index.toml`, plan 15) is still what an
//! organisation configures with `[registry] index` + `key`; a `.json` index is
//! a list like this one.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::RegistryError;
use crate::remote::{Http, Reply, cache_dir, check_url};
use crate::source::Source;

/// The public list, raw from `orrery-releases` `main`.
pub const PUBLIC_LIST: &str =
    "https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json";

/// The schema this build reads.
pub const LIST_SCHEMA: u32 = 1;

/// `{ "schema": 1, "extensions": [ … ] }`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    /// Always 1 for now.
    pub schema: u32,
    /// The listed extensions, in any order; ids are unique.
    #[serde(default)]
    pub extensions: Vec<Listed>,
}

/// One extension, as its author wrote it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    /// The bare name `orrery install <id>` takes; the manifest's `name`.
    pub id: String,
    /// The display name.
    pub name: String,
    /// One or two sentences, the author's own.
    pub description: String,
    /// The author's GitHub login.
    pub author: String,
    /// What `orrery install` takes: `npm:<pkg>`, `crate:<name>` or a git URL.
    pub source: String,
    /// Where the code is read.
    pub repository: String,
    /// The version the list points at.
    pub version: String,
    /// Search words for the gallery.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// What the manifest asks for, as `orrery.toml` spells it, for the gallery.
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// Whether an index location names a JSON list rather than a signed TOML index.
#[must_use]
pub fn is_list(index: &str) -> bool {
    index.trim_end().to_ascii_lowercase().ends_with(".json")
}

impl List {
    /// Parse and check the schema.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Syntax`] or [`RegistryError::UnknownSchema`].
    pub fn parse(text: &str, file: &str) -> Result<Self, RegistryError> {
        let list: List = serde_json::from_str(text).map_err(|e| RegistryError::Syntax {
            file: file.to_owned(),
            message: e.to_string(),
        })?;
        if list.schema != LIST_SCHEMA {
            return Err(RegistryError::UnknownSchema {
                file: file.to_owned(),
                found: list.schema,
                supported: LIST_SCHEMA,
            });
        }
        Ok(list)
    }

    /// The source a bare name installs from: the entry's `source`, at the
    /// version asked for or else the listed one (npm and crates; a git source
    /// keeps its own `#ref`).
    ///
    /// # Errors
    ///
    /// [`RegistryError::NotInIndex`] for an unlisted name, and whatever parsing
    /// the entry's `source` returns.
    pub fn resolve(&self, asked: &Source, list_url: &str) -> Result<Source, RegistryError> {
        let Source::Registry { name, version } = asked else {
            return Ok(asked.clone());
        };
        let entry = self
            .extensions
            .iter()
            .find(|e| &e.id == name)
            .ok_or_else(|| RegistryError::NotInIndex {
                id: name.clone(),
                index: list_url.to_owned(),
            })?;
        let wanted = version.as_ref().map_or_else(|| entry.version.clone(), ToString::to_string);
        Ok(match entry.source.parse::<Source>()? {
            Source::Npm { name, version: None } => Source::Npm {
                name,
                version: Some(wanted),
            },
            Source::Crate { name, version: None } => Source::Crate {
                name,
                version: wanted.parse().ok(),
            },
            Source::Registry { .. } => {
                return Err(RegistryError::SourceSyntax {
                    input: entry.source.clone(),
                    message: format!(
                        "the list entry `{}` names another bare name; it must be `npm:`, `crate:` or a git URL",
                        entry.id
                    ),
                });
            }
            other => other,
        })
    }
}

/// Fetch the list, cached by ETag under `cache`; offline, the cached copy.
/// Returns the list, its text, and why the network was not used, if it was not.
///
/// # Errors
///
/// [`RegistryError::InsecureIndex`], [`RegistryError::IndexFetch`] (with no
/// cached copy), and what [`List::parse`] returns.
pub fn fetch_list(
    http: &dyn Http,
    url: &str,
    cache: &Path,
) -> Result<(List, String, Option<String>), RegistryError> {
    check_url(url)?;
    let dir = cache_dir(cache, url);
    let cached = std::fs::read_to_string(dir.join("extensions.json")).ok();
    let etag = cached
        .as_ref()
        .and_then(|_| std::fs::read_to_string(dir.join("etag")).ok());
    let failed = |message: String| RegistryError::IndexFetch {
        index: url.to_owned(),
        message,
    };
    let (text, fresh, offline) = match http.get(url, etag.as_deref()) {
        Ok(Reply::NotModified) => (
            cached.ok_or_else(|| failed("304 Not Modified with no cached copy".to_owned()))?,
            None,
            None,
        ),
        Ok(Reply::Body { bytes, etag }) => (
            String::from_utf8(bytes).map_err(|_| failed("not UTF-8".to_owned()))?,
            Some(etag),
            None,
        ),
        Err(e) => match cached {
            Some(text) => (text, None, Some(e)),
            None => return Err(failed(e)),
        },
    };
    let list = List::parse(&text, url)?;
    // Only a list that parsed is cached.
    if let Some(etag) = fresh {
        std::fs::create_dir_all(&dir).map_err(|e| RegistryError::io(&dir, &e))?;
        let path = dir.join("extensions.json");
        std::fs::write(&path, &text).map_err(|e| RegistryError::io(&path, &e))?;
        let tag = dir.join("etag");
        match etag {
            Some(t) => std::fs::write(&tag, t).map_err(|e| RegistryError::io(&tag, &e))?,
            None => {
                let _ = std::fs::remove_file(&tag);
            }
        }
    }
    Ok((list, text, offline))
}
