//! The extension zip's file name (decision 0104 §1):
//! `<id>-<version>[-<target>]-<lang>.zip`.
//!
//! Read from the right: `<lang>` is after the last `-`; `<version>` is the first
//! segment that is a semver (with its pre-release, the next segment, when that
//! segment is not where a target starts); `<id>` is before it; `<target>` is what
//! sits between. The release packs by [`ZipName`]'s `Display`
//! (`cargo xtask package-extensions`); an install checks a downloaded zip by
//! [`ZipName::parse`].
//!
//! # Limits
//!
//! - An id never contains a segment that is a semver (`tool-1.0.0` cannot be an id).
//! - A `<lang>` and a pre-release never contain `-`: `1.0.0-beta.1` is fine,
//!   `1.0.0-beta-1` is not.
//! - A pre-release whose first characters look like an architecture (`x86_64`,
//!   `aarch64`, `arm…`, `wasm…`, …) reads as the start of a target instead.

use std::fmt;

use semver::Version;

/// One extension zip's name, parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipName {
    /// The extension's id (`git`, `openai-compat`).
    pub id: String,
    /// Its version.
    pub version: Version,
    /// The target triple, present only for a compiled language.
    pub target: Option<String>,
    /// The `[lang.<name>]` key: `rust`, `go`, `node`, `python`, `wasm`, `none`.
    pub lang: String,
}

/// A file name that is not `<id>-<version>[-<target>]-<lang>.zip`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{name}` is not an extension zip name (`<id>-<version>[-<target>]-<lang>.zip`): {reason}")]
pub struct ZipNameError {
    /// The name as given.
    pub name: String,
    /// What is wrong with it.
    pub reason: String,
}

/// The languages whose zip carries no target: one zip runs on every platform.
const PLATFORM_FREE: [&str; 4] = ["node", "python", "wasm", "none"];

/// The first component of every Rust target triple is an architecture.
// shortcut: a prefix list, not rustc's full arch table; extend it when Orrery ships a new arch.
const ARCHES: [&str; 13] = [
    "x86_64",
    "aarch64",
    "i586",
    "i686",
    "arm",
    "thumb",
    "riscv",
    "wasm",
    "powerpc",
    "s390x",
    "loongarch",
    "mips",
    "sparc",
];

/// Whether `lang` is compiled: its zips carry a target, one per platform.
pub fn is_compiled(lang: &str) -> bool {
    !PLATFORM_FREE.contains(&lang)
}

fn is_arch(segment: &str) -> bool {
    ARCHES.iter().any(|a| segment.starts_with(a))
}

fn is_word(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `x.y.z` or `x.y.z+build`, with no pre-release: one segment.
fn is_core_version(segment: &str) -> bool {
    Version::parse(segment).is_ok_and(|v| v.pre.is_empty())
}

impl ZipName {
    /// Parse a release asset's file name.
    ///
    /// # Errors
    ///
    /// When it does not end in `.zip`, has no semver segment, an empty id or
    /// lang, a target that is not a triple, or characters outside `a-z0-9_`.
    pub fn parse(name: &str) -> Result<Self, ZipNameError> {
        let fail = |reason: &str| ZipNameError {
            name: name.to_owned(),
            reason: reason.to_owned(),
        };
        let stem = name
            .strip_suffix(".zip")
            .ok_or_else(|| fail("it does not end in `.zip`"))?;
        let (rest, lang) = stem
            .rsplit_once('-')
            .ok_or_else(|| fail("no `-<lang>` before `.zip`"))?;
        if !is_word(lang) {
            return Err(fail(
                "the language (after the last `-`) is not one word in a-z0-9_",
            ));
        }
        let segments: Vec<&str> = rest.split('-').collect();
        let at = segments
            .iter()
            .position(|s| is_core_version(s))
            .ok_or_else(|| fail("no segment is a version (`1.2.3`)"))?;
        if at == 0 {
            return Err(fail("no id before the version"));
        }
        let id = &segments[..at];
        if !id.iter().all(|s| is_word(s)) {
            return Err(fail("the id is not words in a-z0-9_ joined by `-`"));
        }
        let mut version = segments[at].to_owned();
        let mut after = &segments[at + 1..];
        if let Some(pre) = after.first().filter(|s| !is_arch(s)) {
            version = format!("{version}-{pre}");
            after = &after[1..];
        }
        let version = Version::parse(&version)
            .map_err(|e| fail(&format!("`{version}` is not a semver: {e}")))?;
        let target = match after {
            [] => None,
            [first, _, ..] if is_arch(first) && after.iter().all(|s| is_word(s)) => {
                Some(after.join("-"))
            }
            _ => {
                return Err(fail(
                    "what sits between the version and the language is not a target triple",
                ));
            }
        };
        Ok(Self {
            id: id.join("-"),
            version,
            target,
            lang: lang.to_owned(),
        })
    }
}

impl fmt::Display for ZipName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.id, self.version)?;
        if let Some(target) = &self.target {
            write!(f, "-{target}")?;
        }
        write!(f, "-{}.zip", self.lang)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every id `cargo xtask package-extensions` ships, the relay included.
    const SHIPPED: [&str; 19] = [
        "agents",
        "agents-default",
        "anthropic",
        "builtin",
        "fixture",
        "gemini",
        "git",
        "graders",
        "lsp",
        "ollama",
        "openai",
        "openai-compat",
        "ratatui",
        "relay",
        "subagents",
        "theme",
        "views-default",
        "vllm",
        "workflows",
    ];
    const TARGETS: [&str; 4] = [
        "x86_64-unknown-linux-musl",
        "aarch64-unknown-linux-musl",
        "x86_64-pc-windows-msvc",
        "aarch64-apple-darwin",
    ];

    fn name(id: &str, version: &str, target: Option<&str>, lang: &str) -> ZipName {
        ZipName {
            id: id.into(),
            version: Version::parse(version).unwrap(),
            target: target.map(Into::into),
            lang: lang.into(),
        }
    }

    #[test]
    fn every_shipped_id_and_target_round_trips() {
        for id in SHIPPED {
            for target in TARGETS {
                for version in ["0.2.1", "1.0.0-beta.1", "0.3.0-rc1"] {
                    let n = name(id, version, Some(target), "rust");
                    let text = n.to_string();
                    assert_eq!(text, format!("{id}-{version}-{target}-rust.zip"));
                    assert_eq!(ZipName::parse(&text).unwrap(), n, "{text}");
                }
            }
        }
    }

    #[test]
    fn platform_free_names() {
        let cases = [
            ("jira-0.4.0-node.zip", name("jira", "0.4.0", None, "node")),
            ("theme-1.0.0-wasm.zip", name("theme", "1.0.0", None, "wasm")),
            (
                "notes-2.0.0-beta.2-python.zip",
                name("notes", "2.0.0-beta.2", None, "python"),
            ),
            (
                "docs-pack-0.1.0-none.zip",
                name("docs-pack", "0.1.0", None, "none"),
            ),
            (
                "x-1.0.0+build.5-node.zip",
                name("x", "1.0.0+build.5", None, "node"),
            ),
        ];
        for (text, want) in cases {
            assert_eq!(ZipName::parse(text).unwrap(), want, "{text}");
            assert_eq!(want.to_string(), text);
        }
    }

    #[test]
    fn the_decisions_examples() {
        let git = ZipName::parse("git-0.2.1-x86_64-pc-windows-msvc-rust.zip").unwrap();
        assert_eq!(
            git,
            name("git", "0.2.1", Some("x86_64-pc-windows-msvc"), "rust")
        );
        let relay = ZipName::parse("relay-0.2.1-aarch64-apple-darwin-rust.zip").unwrap();
        assert_eq!(relay.target.as_deref(), Some("aarch64-apple-darwin"));
    }

    #[test]
    fn compiled_or_platform_free() {
        assert!(is_compiled("rust") && is_compiled("go"));
        for lang in PLATFORM_FREE {
            assert!(!is_compiled(lang));
        }
    }

    #[test]
    fn rejected_names() {
        for (text, why) in [
            ("git-0.2.1-rust.tar.gz", "`.zip`"),
            ("git-rust.zip", "version"),
            ("git-0.2-rust.zip", "version"),
            ("0.2.1-rust.zip", "no id"),
            ("1.0.0-0.2.1-node.zip", "no id"),
            ("git-0.2.1-.zip", "language"),
            ("git-0.2.1-Rust.zip", "language"),
            ("Git-0.2.1-rust.zip", "id"),
            ("my--ext-0.2.1-node.zip", "id"),
            ("git-0.2.1-x86_64-rust.zip", "target triple"),
            ("git-1.0.0-beta-1-node.zip", "target triple"),
            ("git-0.2.1-x86_64-pc-windows-msvc-.zip", "language"),
        ] {
            let err = ZipName::parse(text).unwrap_err();
            assert!(err.to_string().contains(why), "{text}: {err}");
            assert_eq!(err.name, text);
        }
    }
}
