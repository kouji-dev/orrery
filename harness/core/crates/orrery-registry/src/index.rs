//! The index document: what the organisation says exists, and at which hashes.
//!
//! The registry is a **pin list, not a package host**. This module owns the
//! document's shape and its two refusals — an unknown schema and a closed
//! validity window — because both have to happen before anything reads an
//! entry, let alone fetches one.
//!
//! # Time, without a clock
//!
//! Every expiry check takes the instant to compare against as an argument.
//! There is no `SystemTime::now()` anywhere under `src/`, so "the index
//! expired" is a test with a literal in it rather than a test that waits.

use std::collections::BTreeMap;
use std::fmt;

use orrery_proto::{Aspect, Capability};
use serde::{Deserialize, Serialize};

use crate::error::RegistryError;

/// The schema this build writes, and the newest it reads.
///
/// Schema 2 (decision 0065) adds an entry's `author` and the `[[revoked]]`
/// list. Schema 1 is still read: it is schema 2 with neither.
pub const SCHEMA: u32 = 2;

/// The oldest schema this build still reads.
pub const OLDEST_SCHEMA: u32 = 1;

/// An RFC 3339 instant in UTC, as `YYYYMMDDHHMMSS`.
///
/// Packed into one integer so comparison is comparison. The original string is
/// kept for messages, because `20261218000000` is not what anybody wrote.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp {
    packed: u64,
    text: String,
}

impl Timestamp {
    /// Parse `YYYY-MM-DDTHH:MM:SSZ`, with an optional fractional part.
    ///
    /// # Errors
    ///
    /// [`RegistryError::BadTimestamp`] for anything else. Offsets other than
    /// `Z` are refused rather than converted: an index is a document several
    /// people read, and a local-time expiry is a document that means different
    /// things to each of them.
    pub fn parse(field: &str, value: &str) -> Result<Self, RegistryError> {
        let bad = || RegistryError::BadTimestamp {
            field: field.to_owned(),
            value: value.to_owned(),
        };
        let body = value.strip_suffix('Z').ok_or_else(bad)?;
        // Drop a fractional second if there is one; seconds are the resolution
        // an index needs.
        let body = body.split('.').next().unwrap_or(body);
        let (date, time) = body.split_once('T').ok_or_else(bad)?;
        let date: Vec<&str> = date.split('-').collect();
        let time: Vec<&str> = time.split(':').collect();
        if date.len() != 3 || time.len() != 3 {
            return Err(bad());
        }
        let mut packed: u64 = 0;
        for (part, width) in [
            (date[0], 4u32),
            (date[1], 2),
            (date[2], 2),
            (time[0], 2),
            (time[1], 2),
            (time[2], 2),
        ] {
            if part.len() != width as usize || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad());
            }
            let n: u64 = part.parse().map_err(|_| bad())?;
            packed = packed * 10u64.pow(width) + n;
        }
        Ok(Self {
            packed,
            text: value.to_owned(),
        })
    }

    /// The text it was parsed from.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Where a package's bytes actually come from.
///
/// The registry indexes; it does not host.
///
/// # Open on purpose, and byte-identical anyway
///
/// This was a closed enum of three variants, which meant an organisation that
/// mirrors its extensions somewhere this build has never heard of could not
/// write the index it already has: pinning an artefact needed a new variant in
/// this crate, a release, and an upgrade on every machine.
///
/// So it is a `kind` and the keys that locate the package under it. The
/// serialisation is **unchanged to the byte** — `{"kind":"crates-io","name":"x"}`
/// still reads and writes exactly that — because an index is signed as text and
/// every entry signature covers a line holding this value's one-line spelling.
/// `golden::a_signed_index_from_before_still_verifies` is the proof, and it
/// holds a document signed by the previous build.
///
/// What this crate still *understands* is the three it always did; what it can
/// now *carry* is anything. A kind nothing here knows is read, round-tripped and
/// hashed correctly, and staged by whichever fetcher the organisation installed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntrySource {
    /// What sort of place the bytes are in: `crates-io`, `npm`, `url`, or a
    /// name only the organisation's own fetcher knows.
    pub kind: String,
    /// The keys that locate the package under that kind — `name`, `url`, or
    /// whatever the kind needs. Sorted, so a rendering cannot depend on the
    /// order somebody typed them in.
    #[serde(flatten)]
    pub locator: BTreeMap<String, String>,
}

impl EntrySource {
    /// A source of `kind`, located by `locator`.
    #[must_use]
    pub fn new(kind: impl Into<String>, locator: BTreeMap<String, String>) -> Self {
        Self {
            kind: kind.into(),
            locator,
        }
    }

    /// A source located by a single key, which is every kind so far.
    #[must_use]
    pub fn of(kind: impl Into<String>, key: impl Into<String>, value: impl Into<String>) -> Self {
        let mut locator = BTreeMap::new();
        locator.insert(key.into(), value.into());
        Self::new(kind, locator)
    }

    /// A crates.io crate.
    #[must_use]
    pub fn crates_io(name: impl Into<String>) -> Self {
        Self::of("crates-io", "name", name)
    }

    /// An npm package.
    #[must_use]
    pub fn npm(name: impl Into<String>) -> Self {
        Self::of("npm", "name", name)
    }

    /// A tarball at a URL the organisation controls.
    #[must_use]
    pub fn url(url: impl Into<String>) -> Self {
        Self::of("url", "url", url)
    }

    /// One locator key, if this source has it.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.locator.get(key).map(String::as_str)
    }

    /// The package's name, for a kind that names one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.get("name")
    }

    /// The one string that locates the package: its `name`, else its `url`,
    /// else whatever single key a kind this build does not know uses.
    ///
    /// It is deliberately not called `url`: [`EntrySource::url`] is the
    /// constructor, and one name cannot be both. `get("url")` is the accessor
    /// for that key specifically.
    #[must_use]
    pub fn target(&self) -> &str {
        self.name()
            .or_else(|| self.get("url"))
            .or_else(|| self.locator.values().next().map(String::as_str))
            .unwrap_or("")
    }
}

impl std::str::FromStr for EntrySource {
    type Err = RegistryError;

    /// The same spelling [`EntrySource`] prints, so `orrery registry add
    /// --source crates-io:x` and what the index shows are one string.
    ///
    /// An index pins **three** of the source vocabulary — the three whose bytes
    /// the registry can hash. The others are install-only, and saying so is not
    /// the same as having a second vocabulary: `crate:` means here exactly what
    /// it means at `orrery install`, and a refusal here prints the same list
    /// that one does.
    ///
    /// This stays a closed list while the *document* is open, and the
    /// difference is the point: a person typing a source at a command line is
    /// told what this build can act on, while an index written elsewhere may
    /// pin a kind only the fetcher on that machine understands.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bad = |message: &str| RegistryError::SourceSyntax {
            input: text.to_owned(),
            message: message.to_owned(),
        };
        let (kind, rest) = text
            .split_once(':')
            .ok_or_else(|| bad("expected `crates-io:<name>`, `npm:<name>` or `url:<url>`"))?;
        if rest.is_empty() {
            return Err(bad("names nothing after the `:`"));
        }
        Ok(match kind {
            // `crate` is the other spelling `orrery install` accepts for the
            // same concept. It parses to the same kind and is written back
            // as `crates-io:`, so an index holds one spelling.
            "crates-io" | "crate" => EntrySource::crates_io(rest),
            "npm" => EntrySource::npm(rest),
            "url" => EntrySource::url(rest),
            other => {
                return Err(bad(&format!(
                    "`{other}` is not something `orrery registry add` can pin; it pins \
                     `crates-io:<name>`, `npm:<name>` and `url:<url>`. The full \
                     source vocabulary, which `orrery install` takes, is {vocabulary}",
                    vocabulary = crate::source::SourceRegistry::builtin().vocabulary()
                )));
            }
        })
    }
}

impl fmt::Display for EntrySource {
    /// `kind:target` — the one line an entry signature covers.
    ///
    /// # Every locator key is in here, and that is not cosmetic
    ///
    /// [`Entry::signed_bytes`] renders this value, so whatever this leaves out
    /// is a field nobody signed. A kind with one locator prints
    /// `crates-io:orrery-ext-x`, exactly as it always did; a kind with several
    /// prints all of them, sorted, so an artefact pinned by repository *and*
    /// digest cannot have its digest swapped while the signature still
    /// verifies. The three kinds that existed before this was an open shape all
    /// have exactly one key, which is why the bytes did not move.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.locator.len() <= 1 {
            return write!(f, "{}:{}", self.kind, self.target());
        }
        write!(f, "{}:", self.kind)?;
        for (i, (key, value)) in self.locator.iter().enumerate() {
            if i > 0 {
                f.write_str(",")?;
            }
            write!(f, "{key}={value}")?;
        }
        Ok(())
    }
}

/// One pinned extension version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The extension's namespace.
    pub id: String,
    /// Its version, exactly. Not a range: a range is not a pin.
    pub version: semver::Version,
    /// Where the bytes come from.
    pub source: EntrySource,
    /// The hash the bytes must have, lowercase hex.
    pub sha256: String,
    /// The signature over this entry, lowercase hex, optionally `<key-id>:<hex>`.
    pub sig: String,
    /// What the manifest asks for, mirrored here on purpose.
    ///
    /// So an admin reviewing a version bump sees a capability change **without
    /// downloading the package**. A mismatch against the fetched manifest is a
    /// hard failure — see [`crate::verify::check_requires`].
    #[serde(default)]
    pub requires: Vec<String>,
    /// Who verified the name first (schema 2). A bare name's later versions
    /// must come from the same author; the index repository's CI checks it.
    /// Covered by the document signature, not the entry one, so schema-1
    /// entry signatures still verify.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

/// A version taken out of the index, and why (schema 2, decision 0065 §5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revoked {
    /// The extension.
    pub id: String,
    /// The exact version revoked.
    pub version: semver::Version,
    /// Why, in the words a refusal prints.
    pub reason: String,
}

impl Entry {
    /// The bytes the entry signature covers: `(id, version, source, sha256)`.
    ///
    /// Written out field by field rather than re-serialising, because a
    /// canonical form that depends on a serialiser's field order is a canonical
    /// form that changes when somebody reorders a struct.
    #[must_use]
    pub fn signed_bytes(&self) -> Vec<u8> {
        format!(
            "orrery-registry-entry/1\nid={}\nversion={}\nsource={}\nsha256={}\n",
            self.id, self.version, self.source, self.sha256
        )
        .into_bytes()
    }

    /// What this entry says the extension asks for.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Syntax`] when a `requires` string is not
    /// `aspect` or `aspect(scope, …)`.
    pub fn capabilities(&self) -> Result<Vec<Capability>, RegistryError> {
        merge_capabilities(&self.requires, &self.id)
    }
}

/// The document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Index {
    /// The schema version.
    pub schema: u32,
    /// When it was issued.
    pub issued: String,
    /// When it stops being valid.
    pub expires: String,
    /// The pins, in the order the document lists them.
    #[serde(default, rename = "extension")]
    pub extensions: Vec<Entry>,
    /// Versions removed from the index, which clients refuse to install or
    /// load. Empty, and not written, for a schema-1 document.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revoked: Vec<Revoked>,
}

impl Index {
    /// Parse and validate the document's own invariants.
    ///
    /// Validates the schema and both timestamps. It does **not** check expiry
    /// or any signature: those need an instant and a keyring, and a parser that
    /// silently needed a clock would be a parser nobody could test.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Syntax`], [`RegistryError::UnknownSchema`] or
    /// [`RegistryError::BadTimestamp`].
    pub fn parse(text: &str, file: impl Into<String>) -> Result<Self, RegistryError> {
        let file = file.into();
        let index: Index = toml::from_str(text).map_err(|e| RegistryError::Syntax {
            file: file.clone(),
            message: e.message().to_owned(),
        })?;
        if !(OLDEST_SCHEMA..=SCHEMA).contains(&index.schema) {
            return Err(RegistryError::UnknownSchema {
                file,
                found: index.schema,
                supported: SCHEMA,
            });
        }
        let _ = index.issued_at()?;
        let _ = index.expires_at()?;
        Ok(index)
    }

    /// Render back to TOML.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Syntax`] when the document cannot be serialised, which
    /// in practice means a `requires` string this build cannot round-trip.
    pub fn to_toml(&self) -> Result<String, RegistryError> {
        toml::to_string_pretty(self).map_err(|e| RegistryError::Syntax {
            file: "<in memory>".to_owned(),
            message: e.to_string(),
        })
    }

    /// When it was issued.
    ///
    /// # Errors
    ///
    /// [`RegistryError::BadTimestamp`].
    pub fn issued_at(&self) -> Result<Timestamp, RegistryError> {
        Timestamp::parse("issued", &self.issued)
    }

    /// When it stops being valid.
    ///
    /// # Errors
    ///
    /// [`RegistryError::BadTimestamp`].
    pub fn expires_at(&self) -> Result<Timestamp, RegistryError> {
        Timestamp::parse("expires", &self.expires)
    }

    /// Refuse an index whose validity window has closed.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Expired`], naming the index URL so the message says
    /// what to do next.
    pub fn check_fresh(
        &self,
        now: &Timestamp,
        file: &str,
        index_url: &str,
    ) -> Result<(), RegistryError> {
        let expires = self.expires_at()?;
        if now > &expires {
            return Err(RegistryError::Expired {
                file: file.to_owned(),
                expires: expires.text,
                now: now.text.clone(),
                index: index_url.to_owned(),
            });
        }
        Ok(())
    }

    /// Every version of one id, newest last.
    #[must_use]
    pub fn versions_of(&self, id: &str) -> Vec<&Entry> {
        let mut found: Vec<&Entry> = self.extensions.iter().filter(|e| e.id == id).collect();
        found.sort_by(|a, b| a.version.cmp(&b.version));
        found
    }

    /// Whether this exact version was revoked, and why.
    #[must_use]
    pub fn revoked(&self, id: &str, version: &semver::Version) -> Option<&Revoked> {
        self.revoked
            .iter()
            .find(|r| r.id == id && &r.version == version)
    }

    /// One exact pin.
    #[must_use]
    pub fn entry(&self, id: &str, version: &semver::Version) -> Option<&Entry> {
        self.extensions
            .iter()
            .find(|e| e.id == id && &e.version == version)
    }
}

/// Parse one `requires` string: `read`, or `read($WORKSPACE/**, ./x)`.
///
/// # Errors
///
/// [`RegistryError::Syntax`] for an unknown aspect or an unclosed bracket.
pub fn parse_requirement(text: &str, file: &str) -> Result<Capability, RegistryError> {
    let text = text.trim();
    let bad = |message: &str| RegistryError::Syntax {
        file: file.to_owned(),
        message: format!("`{text}`: {message}"),
    };
    let (aspect_text, scope) = match text.split_once('(') {
        None => (text, Vec::new()),
        Some((head, rest)) => {
            let inner = rest
                .strip_suffix(')')
                .ok_or_else(|| bad("unclosed `(` in a requires entry"))?;
            let scope: Vec<String> = inner
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            (head.trim(), scope)
        }
    };
    let aspect = aspect_from_str(aspect_text).ok_or_else(|| bad("not a capability aspect"))?;
    Ok(Capability { aspect, scope })
}

/// Render a capability the way an index writes it.
#[must_use]
pub fn render_requirement(cap: &Capability) -> String {
    let aspect = aspect_str(cap.aspect);
    if cap.scope.is_empty() {
        aspect.to_owned()
    } else {
        format!("{aspect}({})", cap.scope.join(", "))
    }
}

/// Parse a whole `requires` list, folding repeats of one aspect together.
///
/// # Errors
///
/// [`RegistryError::Syntax`] from [`parse_requirement`].
pub fn merge_capabilities(
    requires: &[String],
    file: &str,
) -> Result<Vec<Capability>, RegistryError> {
    let mut by_aspect: BTreeMap<Aspect, Vec<String>> = BTreeMap::new();
    let mut unqualified: BTreeMap<Aspect, bool> = BTreeMap::new();
    for line in requires {
        let cap = parse_requirement(line, file)?;
        let slot = by_aspect.entry(cap.aspect).or_default();
        if cap.scope.is_empty() {
            unqualified.insert(cap.aspect, true);
        } else {
            for s in cap.scope {
                if !slot.contains(&s) {
                    slot.push(s);
                }
            }
        }
    }
    Ok(by_aspect
        .into_iter()
        .map(|(aspect, scope)| {
            if unqualified.get(&aspect).copied().unwrap_or(false) {
                Capability::all(aspect)
            } else {
                Capability { aspect, scope }
            }
        })
        .collect())
}

/// The aspect names, as the rule grammar spells them.
///
/// A second copy of `orrery-policy`'s table would be one copy too many, but
/// `orrery-policy`'s is private to its parser and this crate does not otherwise
/// depend on it. The set is closed and pinned by `index::every_aspect_round_trips`.
#[must_use]
pub fn aspect_from_str(s: &str) -> Option<Aspect> {
    Some(match s {
        "tool" => Aspect::Tool,
        "mcp" => Aspect::Mcp,
        "skill" => Aspect::Skill,
        "ext" => Aspect::Ext,
        "mode" => Aspect::Mode,
        "read" => Aspect::Read,
        "write" => Aspect::Write,
        "spawn" => Aspect::Spawn,
        "net" => Aspect::Net,
        "creds" => Aspect::Creds,
        "ui" => Aspect::Ui,
        "render" => Aspect::Render,
        "mem.read" => Aspect::MemRead,
        "mem.write" => Aspect::MemWrite,
        "model" => Aspect::Model,
        "run.send" => Aspect::RunSend,
        "session.read" => Aspect::SessionRead,
        "session.write" => Aspect::SessionWrite,
        "intercept" => Aspect::Intercept,
        "web" => Aspect::Web,
        _ => return None,
    })
}

/// The name an aspect is written under.
#[must_use]
pub fn aspect_str(aspect: Aspect) -> &'static str {
    match aspect {
        Aspect::Tool => "tool",
        Aspect::Mcp => "mcp",
        Aspect::Skill => "skill",
        Aspect::Ext => "ext",
        Aspect::Mode => "mode",
        Aspect::Read => "read",
        Aspect::Write => "write",
        Aspect::Spawn => "spawn",
        Aspect::Net => "net",
        Aspect::Creds => "creds",
        Aspect::Ui => "ui",
        Aspect::Render => "render",
        Aspect::MemRead => "mem.read",
        Aspect::MemWrite => "mem.write",
        Aspect::Model => "model",
        Aspect::RunSend => "run.send",
        Aspect::SessionRead => "session.read",
        Aspect::SessionWrite => "session.write",
        Aspect::Intercept => "intercept",
        Aspect::Web => "web",
        _ => "unknown",
    }
}
