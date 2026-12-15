//! Orrery's public extension list (decision 0097): one JSON file at the root
//! of `kouji-dev/orrery-releases` `main`, fetched over HTTPS, **not signed**.
//!
//! An author lists an extension by opening a pull request that adds an entry.
//! Trust is who can push to that `main` (maintainers, behind a ruleset) and
//! HTTPS. A bare name resolves to the entry's own `source` — the same string
//! `orrery install` takes — so a listed extension installs exactly as
//! `github:…` or `npm:…` would: `pinned: false`, grants asked.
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
    /// What `orrery install` takes: `github:owner/repo` or `npm:<pkg>`.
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
    /// What it is, for the gallery's filters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<Kind>,
    /// Which groups of the list it is in (decision 0144): `workspace`,
    /// `agent`, computed by the release from `[provides]`. Its own key, not
    /// `kinds`: an older Orrery refuses a list with a kind it does not know.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    /// The npm package, when `source` is a release zip and npm also carries it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub npm: Option<String>,
    /// Shipped with Orrery: updated with Orrery only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub builtin: bool,
    /// `YYYY-MM-DD`: when it was first listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<String>,
    /// `YYYY-MM-DD`: when the listed version last changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<String>,
    /// Where the listed version's zip is, for a `github:` source: the install
    /// downloads it by name and asks the GitHub API nothing. Without it, the
    /// repository is scanned (two API calls).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<Release>,
    /// The folder an `[registry] extensionSources` entry was read from
    /// ([`crate::local::listed`]); never part of the JSON.
    #[serde(skip)]
    pub local: Option<std::path::PathBuf>,
}

/// A list entry's release: `{ "tag": "v1.2.0", "lang": "rust" }`. The zip's
/// name is the one every release uses, `<id>-<version>[-<target>]-<lang>.zip`
/// ([`crate::zipname::ZipName`]), filled with this machine's target when `lang`
/// is compiled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// The release tag the listed version's zips are in.
    pub tag: String,
    /// The zip's language (`rust`, `go`, `node`, `python`, `wasm`, `none`).
    pub lang: String,
    /// The checksum asset's name; `SHA256SUMS` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sums: Option<String>,
}

/// What an extension is, as a list entry's `kinds` names it (decision 0099).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A client: a surface a person drives.
    Client,
    /// A model provider.
    Provider,
    /// Where sessions are kept.
    SessionStore,
    /// Tools the model may call.
    Tools,
    /// Slash commands.
    Commands,
    /// UI components and layouts.
    Ui,
    /// Agents and sub-agents.
    Agents,
}

/// Only what the schema check needs: read before anything else, so a list
/// from a newer schema is refused as one, not as bad entries.
#[derive(Deserialize)]
struct Head {
    schema: u32,
}

/// Whether an index location names a JSON list rather than a signed TOML index.
#[must_use]
pub fn is_list(index: &str) -> bool {
    index.trim_end().to_ascii_lowercase().ends_with(".json")
}

/// Ids unique, `kinds` known, dates dated: each error names the entry.
/// An entry with no string `id` is left to the typed parse, which names the field.
fn check_entries(value: &serde_json::Value, file: &str) -> Result<(), RegistryError> {
    use serde_json::Value;
    let entries = value
        .get("extensions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        let Some(id) = entry.get("id").and_then(Value::as_str) else {
            continue;
        };
        if !seen.insert(id) {
            return Err(RegistryError::DuplicateId {
                file: file.to_owned(),
                id: id.to_owned(),
            });
        }
        for kind in entry
            .get("kinds")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if serde_json::from_value::<Kind>(kind.clone()).is_err() {
                return Err(RegistryError::UnknownKind {
                    id: id.to_owned(),
                    found: kind.to_string(),
                });
            }
        }
        for field in ["added", "updated"] {
            if let Some(date) = entry.get(field).and_then(Value::as_str) {
                if !is_date(date) {
                    return Err(RegistryError::BadDate {
                        id: id.to_owned(),
                        field: field.to_owned(),
                        value: date.to_owned(),
                    });
                }
            }
        }
    }
    Ok(())
}

/// `YYYY-MM-DD` with a month of 01-12 and a day of 01-31. Not checked: that
/// the day exists in that month (`2026-02-31` passes).
fn is_date(text: &str) -> bool {
    let mut parts = text.split('-');
    let (Some(y), Some(m), Some(d), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let num = |s: &str, width: usize| {
        (s.len() == width && s.bytes().all(|c| c.is_ascii_digit()))
            .then(|| s.parse::<u32>().unwrap_or(0))
    };
    matches!(
        (num(y, 4), num(m, 2), num(d, 2)),
        (Some(_), Some(1..=12), Some(1..=31))
    )
}

impl List {
    /// Parse and check the schema.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Syntax`] or [`RegistryError::UnknownSchema`].
    pub fn parse(text: &str, file: &str) -> Result<Self, RegistryError> {
        let syntax = |e: serde_json::Error| RegistryError::Syntax {
            file: file.to_owned(),
            message: e.to_string(),
        };
        let head: Head = serde_json::from_str(text).map_err(syntax)?;
        if head.schema != LIST_SCHEMA {
            return Err(RegistryError::UnknownSchema {
                file: file.to_owned(),
                found: head.schema,
                supported: LIST_SCHEMA,
            });
        }
        // Entries are checked by name before they are typed: serde's own error
        // for a bad `kinds` would not say which entry it was.
        let value: serde_json::Value = serde_json::from_str(text).map_err(syntax)?;
        check_entries(&value, file)?;
        serde_json::from_value(value).map_err(syntax)
    }

    /// The source a bare name installs from: the entry's `source`, at the
    /// version asked for or else the listed one (npm and GitHub; a git source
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
        let wanted = version
            .as_ref()
            .map_or_else(|| entry.version.clone(), ToString::to_string);
        Ok(match entry.source.parse::<Source>()? {
            Source::Npm {
                name,
                version: None,
            } => Source::Npm {
                name,
                version: Some(wanted),
            },
            Source::GitHub {
                owner,
                repo,
                id,
                version,
                tag,
                ..
            } => {
                let version = version.or_else(|| wanted.parse().ok());
                // The entry's release names the listed version's zip only.
                let listed = entry.version.parse::<semver::Version>().ok();
                Source::GitHub {
                    owner,
                    repo,
                    // A multi-extension repository: the entry's own id picks.
                    id: id.or_else(|| Some(entry.id.clone())),
                    release: entry
                        .release
                        .clone()
                        .filter(|_| version.is_some() && version == listed),
                    version,
                    tag,
                }
            }
            Source::Registry { .. } => {
                return Err(RegistryError::SourceSyntax {
                    input: entry.source.clone(),
                    message: format!(
                        "the list entry `{}` names another bare name; it must be `github:owner/repo` or `npm:<pkg>`",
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
