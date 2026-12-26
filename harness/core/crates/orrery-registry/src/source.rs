//! `orrery install <source>`: one positional argument, and a list of forms that
//! is no longer fixed at compile time.
//!
//! # The ambiguity rules, pinned
//!
//! - A **bare word** (`buildgraph`, `buildgraph@1.2.0`) is the **registry**, and
//!   nothing else. It never falls through to crates.io: "not in the index" is an
//!   error naming the index, not a guess at another host. A silent fallback is
//!   how a typo installs somebody else's package.
//! - A leading `./` or `../`, an **absolute** path, or a `file:` prefix, is a
//!   **path**.
//! - Everything else needs its prefix: a scheme, and whoever answers to it.
//!
//! # One vocabulary, for the index and for the install
//!
//! [`SourceRegistry::vocabulary`] is printed by every parser that refuses.
//! `crate:` / `crates-io:` are no longer install sources (decision 0104 §2): they
//! parse to a refusal naming `github:` and `npm:`. A signed index still pins a
//! `crates-io:` entry ([`crate::EntrySource`]); that is the index, not this.
//!
//! # GitHub is a scan, not a clone
//!
//! `github:owner/repo[#id][@version]` and `https://github.com/owner/repo` are
//! [`Source::GitHub`]: its releases' zips and its `orrery.toml` files
//! ([`crate::github`]). Other git hosts and URLs still clone.
//!
//! # The list of forms is data now, not a function
//!
//! [`FromStr`] used to be a ladder of `strip_prefix` arms, which made "we also
//! speak GitLab" and "we also speak `pypi:`" both edits to this file — an
//! upgrade on every machine to accept a string somebody's own fetcher already
//! understood. It is a [`SourceRegistry`] of [`SourceResolver`]s instead:
//!
//! - [`SourceRegistry::builtin`] holds the five this crate has always had, and
//!   [`FromStr`] delegates to it, so nothing about the built-in forms changed.
//! - Host shorthands and the git URL schemes are **one table**, [`HOSTS`].
//!   Teaching it another host is a row, not a branch.
//! - A scheme nobody here has heard of resolves to [`Source::Scheme`], carrying
//!   the resolver that understood it, so the installer can stage it without
//!   knowing what it is.
//!
//! # Only one form is verified
//!
//! Registry installs are signature-checked and hash-pinned. The others are not,
//! and [`Source::is_registry`] is what [`crate::pin`] asks. The rule, written
//! where it is enforced: **the registry is how you trust an extension; the other
//! sources are how you try one.**

use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, OnceLock};

use crate::error::RegistryError;

/// What a git reference is, and therefore whether the install is reproducible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitRef {
    /// Whatever the remote's default branch is right now.
    Default,
    /// A branch or a tag: mutable, so the install is not reproducible from the
    /// source string alone.
    Named(String),
    /// A full 40-character commit sha: the only reproducible form.
    Sha(String),
}

impl GitRef {
    /// Whether the source string alone pins the bytes.
    #[must_use]
    pub fn is_reproducible(&self) -> bool {
        matches!(self, GitRef::Sha(_))
    }

    /// What to hand `git` as the thing to check out.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            GitRef::Default => "HEAD",
            GitRef::Named(s) | GitRef::Sha(s) => s,
        }
    }
}

impl fmt::Display for GitRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitRef::Default => f.write_str("HEAD"),
            GitRef::Named(s) | GitRef::Sha(s) => f.write_str(s),
        }
    }
}

/// One install source.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A bare name: pinned by a configured signed index, else looked up in
    /// Orrery's public list, which names one of the other sources.
    Registry {
        /// The extension id.
        name: String,
        /// The pinned version, when one was named.
        version: Option<semver::Version>,
    },
    /// A git repository.
    Git {
        /// The URL to clone. A host shorthand is expanded here, once, so
        /// nothing downstream has to know about shorthands.
        url: String,
        /// What to check out.
        reference: GitRef,
        /// Whether it was written as a shorthand, which is what the audit
        /// record shows the person typing.
        shorthand: Option<String>,
    },
    /// A GitHub repository, scanned (decision 0104 §6, §7): its releases'
    /// zips and the `orrery.toml` files on its default branch.
    GitHub {
        /// The owner (user or organisation).
        owner: String,
        /// The repository.
        repo: String,
        /// `#id`: which extension, when the repository holds several.
        id: Option<String>,
        /// `@version`: an exact released version.
        version: Option<semver::Version>,
        /// One release tag to read instead of the whole release list. Set only
        /// for Orrery's own (`harness-v<version>`, [`crate::github::builtin`]);
        /// never typed, never displayed.
        tag: Option<String>,
        /// Where the zip is, from a list entry ([`crate::list::Release`]):
        /// downloaded by name with no API call, the scan only when it is not
        /// there. Never typed, never displayed.
        release: Option<crate::list::Release>,
    },
    /// An npm package.
    Npm {
        /// The package name, scope included.
        name: String,
        /// The version, when one was named.
        version: Option<String>,
    },
    /// A directory on this machine.
    Path {
        /// Where.
        path: PathBuf,
    },
    /// A scheme this crate has never heard of, and whoever understands it.
    ///
    /// The escape hatch that makes the other five a default rather than a
    /// ceiling. `pypi:foo`, `oci:ghcr.io/corp/x` and anything else resolve here
    /// when a [`SourceResolver`] claiming that scheme is registered, and the
    /// resolver comes along inside the value so [`crate::install`] can stage it
    /// without a second lookup — and without knowing what it is.
    Scheme {
        /// The scheme, without the `:`.
        scheme: String,
        /// Everything after it, exactly as typed.
        rest: String,
        /// Who understood it, and therefore who stages it.
        resolver: ResolverRef,
    },
}

impl Source {
    /// Whether this is the one verified path.
    #[must_use]
    pub fn is_registry(&self) -> bool {
        matches!(self, Source::Registry { .. })
    }

    /// The name this install will be known by, before a manifest is read.
    ///
    /// For a path, a git URL or a stranger's scheme there is no name until the
    /// manifest is parsed, so this is the last segment as a first guess;
    /// [`crate::install`] replaces it with the manifest's `name` once there is
    /// one.
    #[must_use]
    pub fn provisional_id(&self) -> String {
        match self {
            Source::Registry { name, .. } => name.trim_start_matches("orrery-ext-").to_owned(),
            Source::GitHub { id, repo, .. } => id.clone().unwrap_or_else(|| repo.clone()),
            Source::Npm { name, .. } => name
                .rsplit('/')
                .next()
                .unwrap_or(name)
                .trim_start_matches("orrery-ext-")
                .to_owned(),
            Source::Git { url, .. } => url
                .trim_end_matches('/')
                .trim_end_matches(".git")
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("extension")
                .to_owned(),
            Source::Path { path } => path.file_name().map_or_else(
                || "extension".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            ),
            Source::Scheme { rest, .. } => split_version(rest)
                .0
                .trim_end_matches('/')
                .rsplit(['/', '\\', ':'])
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("extension")
                .trim_start_matches("orrery-ext-")
                .to_owned(),
        }
    }

    /// A short label for the ledger and the audit stream.
    #[must_use]
    pub fn label(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Source::Registry { name, version } => match version {
                Some(v) => write!(f, "{name}@{v}"),
                None => f.write_str(name),
            },
            Source::Git {
                url,
                reference,
                shorthand,
            } => {
                let base = shorthand.as_deref().unwrap_or(url);
                match reference {
                    GitRef::Default => f.write_str(base),
                    r => write!(f, "{base}#{r}"),
                }
            }
            Source::GitHub {
                owner,
                repo,
                id,
                version,
                ..
            } => {
                write!(f, "github:{owner}/{repo}")?;
                if let Some(id) = id {
                    write!(f, "#{id}")?;
                }
                match version {
                    Some(v) => write!(f, "@{v}"),
                    None => Ok(()),
                }
            }
            Source::Npm { name, version } => match version {
                Some(v) => write!(f, "npm:{name}@{v}"),
                None => write!(f, "npm:{name}"),
            },
            Source::Path { path } => write!(f, "{}", path.display()),
            Source::Scheme { scheme, rest, .. } => write!(f, "{scheme}:{rest}"),
        }
    }
}

/// How a source form is recognised, and how its bytes are produced.
///
/// One of these is what "Orrery understands `pypi:`" consists of. Everything
/// this crate knows about sources is written as five of them, so a sixth is not
/// a special case — see [`SourceRegistry::builtin`].
pub trait SourceResolver: Send + Sync {
    /// The prefixes this resolver answers to, without the `:`.
    fn schemes(&self) -> &[&str];

    /// Turn `scheme:rest` into a source.
    ///
    /// A resolver for a form this crate does not model returns
    /// [`Source::Scheme`] carrying a handle to itself, so the value stays
    /// stageable after it leaves the registry that parsed it.
    ///
    /// # Errors
    ///
    /// [`RegistryError::SourceSyntax`], saying what the form should have looked
    /// like rather than only that it did not.
    fn parse(&self, scheme: &str, rest: &str) -> Result<Source, RegistryError>;

    /// Put the source's files under `into`, which the caller has created.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Fetch`] with whatever went wrong, named by source. The
    /// built-in kinds that need the installer's own machinery — the index, the
    /// keyring, a fetcher — answer with one rather than staging here, because a
    /// second path to the same bytes is a second path that can skip a check.
    fn stage(&self, source: &Source, into: &Path) -> Result<(), RegistryError>;

    /// A form this resolver answers to that is **not** spelled `scheme:rest`.
    ///
    /// A path is a path because of its shape, and a bare word is the registry
    /// because of its shape; neither has a prefix to look up. Returns the
    /// scheme name to hand [`Self::parse`], and the text to hand it with.
    fn claims<'a>(&self, _input: &'a str) -> Option<(&'static str, &'a str)> {
        None
    }

    /// How a refusal names what this resolver takes.
    ///
    /// `None` means "list my schemes", which is the right answer for a resolver
    /// somebody added: a person who typed `pypi:` wrongly is helped by seeing
    /// that `pypi:` exists.
    fn vocabulary(&self) -> Option<String> {
        None
    }
}

/// A handle to a resolver, inside a [`Source`].
///
/// Two handles are equal when they answer to the same schemes: a source parsed
/// twice is the same source, and comparing the pointers would make that false.
#[derive(Clone)]
pub struct ResolverRef(Arc<dyn SourceResolver>);

impl ResolverRef {
    /// Wrap a resolver.
    #[must_use]
    pub fn new(resolver: impl SourceResolver + 'static) -> Self {
        Self(Arc::new(resolver))
    }

    /// The resolver itself.
    #[must_use]
    pub fn get(&self) -> &dyn SourceResolver {
        self.0.as_ref()
    }
}

impl fmt::Debug for ResolverRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ResolverRef")
            .field(&self.0.schemes())
            .finish()
    }
}

impl PartialEq for ResolverRef {
    fn eq(&self, other: &Self) -> bool {
        self.0.schemes() == other.0.schemes()
    }
}

impl Eq for ResolverRef {}

/// Every source form this build understands.
///
/// [`SourceRegistry::builtin`] is the one the product parses with; a caller that
/// wants another form derives one with [`SourceRegistry::with`].
#[derive(Clone)]
pub struct SourceRegistry {
    resolvers: Vec<Arc<dyn SourceResolver>>,
}

impl SourceRegistry {
    /// The five forms this crate has always had, in the order a refusal lists
    /// them.
    #[must_use]
    pub fn builtin() -> &'static SourceRegistry {
        static BUILTIN: OnceLock<SourceRegistry> = OnceLock::new();
        BUILTIN.get_or_init(|| SourceRegistry {
            resolvers: vec![
                Arc::new(RegistryResolver),
                Arc::new(PathResolver),
                Arc::new(GitHubResolver),
                Arc::new(GitResolver::new()),
                Arc::new(CrateRefusal),
                Arc::new(NpmResolver),
                Arc::new(TarballResolver),
            ],
        })
    }

    /// This registry, plus one more resolver, asked **first**.
    ///
    /// First because a caller who registers a resolver for a scheme that is
    /// already taken means to override it; a resolver for a scheme nobody else
    /// claims is unaffected by the order either way.
    #[must_use]
    pub fn with(&self, resolver: impl SourceResolver + 'static) -> SourceRegistry {
        let mut next = self.clone();
        next.resolvers.insert(0, Arc::new(resolver));
        next
    }

    /// Parse one source string.
    ///
    /// # Errors
    ///
    /// [`RegistryError::SourceSyntax`], naming [`SourceRegistry::vocabulary`]
    /// when nothing claimed the input at all.
    pub fn parse(&self, raw: &str) -> Result<Source, RegistryError> {
        let input = raw.trim();
        if input.is_empty() {
            return Err(RegistryError::SourceSyntax {
                input: input.to_owned(),
                message: "it is empty".to_owned(),
            });
        }

        // The forms recognised by shape: a path, a bare registry name, an
        // scp-style git URL. None of them has a prefix to look up.
        for resolver in &self.resolvers {
            if let Some((scheme, rest)) = resolver.claims(input) {
                return resolver.parse(scheme, rest);
            }
        }

        // `scheme:rest`.
        if let Some((scheme, rest)) = input.split_once(':') {
            for resolver in &self.resolvers {
                if resolver.schemes().contains(&scheme) {
                    return resolver.parse(scheme, rest);
                }
            }
        }

        Err(RegistryError::SourceSyntax {
            input: input.to_owned(),
            message: format!("it is none of: {}", self.vocabulary()),
        })
    }

    /// The one vocabulary, in the words every parser uses when it refuses.
    ///
    /// [`Source::from_str`] and [`crate::EntrySource::from_str`] print this same
    /// list, so two commands cannot describe the same concept differently again.
    /// An index pins three of these; an install acts on the rest as well.
    #[must_use]
    pub fn vocabulary(&self) -> String {
        self.resolvers
            .iter()
            .map(|r| {
                r.vocabulary().unwrap_or_else(|| {
                    r.schemes()
                        .iter()
                        .map(|s| format!("`{s}:…`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
            })
            .filter(|phrase| !phrase.is_empty())
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Whoever answers to a scheme, if anybody does.
    #[must_use]
    pub fn resolver_for(&self, scheme: &str) -> Option<&dyn SourceResolver> {
        self.resolvers
            .iter()
            .find(|r| r.schemes().contains(&scheme))
            .map(AsRef::as_ref)
    }
}

impl fmt::Debug for SourceRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SourceRegistry")
            .field(
                "schemes",
                &self
                    .resolvers
                    .iter()
                    .flat_map(|r| r.schemes().to_vec())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl FromStr for Source {
    type Err = RegistryError;

    /// The built-in vocabulary, and nothing else.
    ///
    /// A caller with its own resolvers parses through its own
    /// [`SourceRegistry`]; this is the product's default, kept as a `FromStr`
    /// so every existing call site reads the same.
    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        SourceRegistry::builtin().parse(raw)
    }
}

/// The hosts and schemes a git source can be written with — **the whole list**.
///
/// One table rather than a shorthand branch and a separate array of URL
/// prefixes, which is what this was: the two could disagree, and adding a host
/// meant editing both. Two placeholders:
///
/// - `{repo}` — the rest is `owner/repo` on that host, and the source records
///   the shorthand the person typed.
/// - `{rest}` — the rest is already a URL; the row says how to put the scheme
///   back in front of it.
///
/// **Adding a host is a row.** `gitlab` is one, and
/// `source::a_gitlab_shorthand_expands_without_new_code` is the proof that it
/// took no code.
pub const HOSTS: &[(&str, &str)] = &[
    ("gitlab", "https://gitlab.com/{repo}.git"),
    ("https", "https:{rest}"),
    ("http", "http:{rest}"),
    ("git", "git:{rest}"),
    ("ssh", "ssh:{rest}"),
    // scp-style `git@host:path`, which has no `scheme:` spelling and is
    // recognised by shape instead — see `GitResolver::claims`.
    (SCP, "{rest}"),
];

/// The pseudo-scheme an scp-style git URL is parsed under.
const SCP: &str = "scp";

/// The registry index: a bare word, and nothing else.
struct RegistryResolver;

impl SourceResolver for RegistryResolver {
    fn schemes(&self) -> &[&str] {
        &[]
    }

    fn claims<'a>(&self, input: &'a str) -> Option<(&'static str, &'a str)> {
        is_bare_name(split_version(input).0).then_some(("registry", input))
    }

    fn parse(&self, _scheme: &str, rest: &str) -> Result<Source, RegistryError> {
        let (name, version) = split_version(rest);
        let version = match version {
            None => None,
            Some(v) => {
                Some(
                    semver::Version::parse(v).map_err(|e| RegistryError::SourceSyntax {
                        input: rest.to_owned(),
                        message: format!("`{v}` is not an exact version: {e}"),
                    })?,
                )
            }
        };
        Ok(Source::Registry {
            name: name.to_owned(),
            version,
        })
    }

    fn stage(&self, source: &Source, _into: &Path) -> Result<(), RegistryError> {
        Err(staged_by_the_installer(
            source,
            "verified against the index",
        ))
    }

    fn vocabulary(&self) -> Option<String> {
        Some("a bare registry name".to_owned())
    }
}

/// A directory on this machine, said two ways.
struct PathResolver;

impl SourceResolver for PathResolver {
    fn schemes(&self) -> &[&str] {
        // `path:` is how an install from a path is recorded (`[extensions.<id>] source`).
        &["file", "path"]
    }

    fn claims<'a>(&self, input: &'a str) -> Option<(&'static str, &'a str)> {
        if input.starts_with("./")
            || input.starts_with("../")
            || input.starts_with(".\\")
            || input.starts_with("..\\")
        {
            return Some(("path", input));
        }
        // An absolute path is a path. Accepting `./x` and refusing the absolute
        // path it resolves to is a distinction nothing downstream makes:
        // `stage` calls `absolute()` on it either way. `has_root` as well as
        // `is_absolute`, so `/opt/x` on Windows — rooted, drive-relative — is
        // still read as the path it obviously is.
        let path = Path::new(input);
        (path.is_absolute() || path.has_root()).then_some(("path", input))
    }

    fn parse(&self, scheme: &str, rest: &str) -> Result<Source, RegistryError> {
        let text = if scheme == "file" {
            rest.strip_prefix("//").unwrap_or(rest)
        } else {
            rest
        };
        Ok(Source::Path {
            path: PathBuf::from(text),
        })
    }

    fn stage(&self, source: &Source, into: &Path) -> Result<(), RegistryError> {
        let Source::Path { path } = source else {
            return Err(staged_by_the_installer(source, "not a path"));
        };
        crate::fetch::copy_tree(path, into)
    }

    fn vocabulary(&self) -> Option<String> {
        Some("a path (`./x`, `../x`, an absolute path, or `file:x`)".to_owned())
    }
}

/// Every git form, out of [`HOSTS`].
struct GitResolver {
    schemes: Vec<&'static str>,
}

impl GitResolver {
    fn new() -> Self {
        Self {
            schemes: HOSTS.iter().map(|(scheme, _)| *scheme).collect(),
        }
    }
}

impl SourceResolver for GitResolver {
    fn schemes(&self) -> &[&str] {
        &self.schemes
    }

    fn claims<'a>(&self, input: &'a str) -> Option<(&'static str, &'a str)> {
        input.starts_with("git@").then_some((SCP, input))
    }

    fn parse(&self, scheme: &str, rest: &str) -> Result<Source, RegistryError> {
        let Some((_, template)) = HOSTS.iter().find(|(s, _)| *s == scheme) else {
            return Err(RegistryError::SourceSyntax {
                input: rest.to_owned(),
                message: format!("`{scheme}:` is not a git host this build knows"),
            });
        };
        let (body, reference) = split_ref(rest);
        if template.contains("{repo}") {
            if body.split('/').filter(|s| !s.is_empty()).count() != 2 {
                return Err(RegistryError::SourceSyntax {
                    input: format!("{scheme}:{rest}"),
                    message: format!("a `{scheme}:` source is `{scheme}:owner/repo`"),
                });
            }
            return Ok(Source::Git {
                url: template.replace("{repo}", body),
                reference,
                shorthand: Some(format!("{scheme}:{rest}")),
            });
        }
        Ok(Source::Git {
            url: template.replace("{rest}", body),
            reference,
            shorthand: None,
        })
    }

    fn stage(&self, source: &Source, into: &Path) -> Result<(), RegistryError> {
        let Source::Git { url, reference, .. } = source else {
            return Err(staged_by_the_installer(source, "not a git source"));
        };
        SystemGit.clone_at(url, reference, into).map(|_| ())
    }

    fn vocabulary(&self) -> Option<String> {
        let shorthands: Vec<String> = HOSTS
            .iter()
            .filter(|(_, template)| template.contains("{repo}"))
            .map(|(scheme, _)| format!("`{scheme}:owner/repo`"))
            .collect();
        Some(format!("{}, or a git URL", shorthands.join(", ")))
    }
}

/// `github:owner/repo[#id][@version]`, and a `https://github.com/…` URL: a
/// repository scan (decision 0104 §6), not a clone.
struct GitHubResolver;

/// The pseudo-scheme a GitHub URL is parsed under.
const GITHUB_URL: &str = "github-url";

impl SourceResolver for GitHubResolver {
    fn schemes(&self) -> &[&str] {
        &["github"]
    }

    fn claims<'a>(&self, input: &'a str) -> Option<(&'static str, &'a str)> {
        [
            "https://github.com/",
            "http://github.com/",
            "https://www.github.com/",
        ]
        .iter()
        .find_map(|p| input.strip_prefix(p))
        .map(|rest| (GITHUB_URL, rest))
    }

    fn parse(&self, scheme: &str, rest: &str) -> Result<Source, RegistryError> {
        let typed = if scheme == GITHUB_URL {
            format!("https://github.com/{rest}")
        } else {
            format!("github:{rest}")
        };
        let bad = |message: String| RegistryError::SourceSyntax {
            input: typed.clone(),
            message,
        };
        let (body, version) =
            match rest.rsplit_once('@') {
                Some((body, v)) if !v.is_empty() => (
                    body,
                    Some(semver::Version::parse(v).map_err(|e| {
                        bad(format!("`{v}` is not an exact version (`@1.2.0`): {e}"))
                    })?),
                ),
                Some((body, _)) => (body, None),
                None => (rest, None),
            };
        let (path, id) = match body.split_once('#') {
            Some((path, id)) if !id.is_empty() => (path, Some(id)),
            Some((path, _)) => (path, None),
            None => (body, None),
        };
        let path = path.trim_end_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        let parts: Vec<&str> = path.split('/').collect();
        let [owner, repo] = parts[..] else {
            return Err(bad(
                "a GitHub source is `github:owner/repo[#id][@version]` or `https://github.com/owner/repo`"
                    .to_owned(),
            ));
        };
        if owner.is_empty() || repo.is_empty() {
            return Err(bad(
                "the owner and the repository are both needed".to_owned()
            ));
        }
        if let Some(id) = id
            && !is_bare_name(id)
        {
            return Err(bad(format!(
                "`#{id}` is not an extension id (lowercase letters, digits and `-`)"
            )));
        }
        Ok(Source::GitHub {
            owner: owner.to_owned(),
            repo: repo.to_owned(),
            id: id.map(ToOwned::to_owned),
            version,
            tag: None,
            release: None,
        })
    }

    fn stage(&self, source: &Source, _into: &Path) -> Result<(), RegistryError> {
        Err(staged_by_the_installer(
            source,
            "scanned and verified against SHA256SUMS",
        ))
    }

    fn vocabulary(&self) -> Option<String> {
        Some("`github:owner/repo[#id][@version]` or a `https://github.com/…` URL".to_owned())
    }
}

/// `crate:` and `crates-io:` are no longer install sources (decision 0104 §2):
/// a crate is source, and a runnable extension is never built on install.
/// Answered rather than unknown, so the refusal names what replaces it.
struct CrateRefusal;

impl SourceResolver for CrateRefusal {
    fn schemes(&self) -> &[&str] {
        &["crate", "crates-io"]
    }

    fn parse(&self, scheme: &str, rest: &str) -> Result<Source, RegistryError> {
        Err(RegistryError::SourceSyntax {
            input: format!("{scheme}:{rest}"),
            message: format!(
                "{scheme}: is no longer an install source (decision 0104): use github:owner/repo or npm:<pkg>"
            ),
        })
    }

    fn stage(&self, source: &Source, _into: &Path) -> Result<(), RegistryError> {
        Err(staged_by_the_installer(source, "not an install source"))
    }

    fn vocabulary(&self) -> Option<String> {
        // Not offered: it only refuses.
        Some(String::new())
    }
}

/// npm.
struct NpmResolver;

impl SourceResolver for NpmResolver {
    fn schemes(&self) -> &[&str] {
        &["npm"]
    }

    fn parse(&self, _scheme: &str, rest: &str) -> Result<Source, RegistryError> {
        // `@scope/name@1.2.3` — the leading `@` is part of the scope, so the
        // version separator is the *last* `@`, and only when it is not at 0.
        let (name, version) = match rest.rfind('@') {
            Some(0) | None => (rest, None),
            Some(i) => (&rest[..i], Some(rest[i + 1..].to_owned())),
        };
        if name.is_empty() {
            return Err(RegistryError::SourceSyntax {
                input: rest.to_owned(),
                message: "an `npm:` source needs a package name".to_owned(),
            });
        }
        Ok(Source::Npm {
            name: name.to_owned(),
            version,
        })
    }

    fn stage(&self, source: &Source, _into: &Path) -> Result<(), RegistryError> {
        Err(staged_by_the_installer(
            source,
            "fetched by a package fetcher",
        ))
    }

    fn vocabulary(&self) -> Option<String> {
        Some("`npm:<name>`".to_owned())
    }
}

/// `url:`, which an index pins and an install cannot act on.
struct TarballResolver;

impl SourceResolver for TarballResolver {
    fn schemes(&self) -> &[&str] {
        &["url"]
    }

    /// Named by the shared vocabulary, so it gets a real answer here rather
    /// than "not a source": `url:` is the one entry an **index** pins and an
    /// install cannot act on, because the bytes behind it are a tarball and
    /// fetching one is a `net` call.
    fn parse(&self, _scheme: &str, rest: &str) -> Result<Source, RegistryError> {
        Err(RegistryError::SourceSyntax {
            input: format!("url:{rest}"),
            message: format!(
                "`url:` pins a tarball in a registry index; `orrery install` takes \
                 a git URL directly — try `{rest}` — or the registry name the \
                 index lists it under"
            ),
        })
    }

    fn stage(&self, source: &Source, _into: &Path) -> Result<(), RegistryError> {
        Err(staged_by_the_installer(
            source,
            "pinned by an index, not installed",
        ))
    }

    fn vocabulary(&self) -> Option<String> {
        Some("`url:<url>`, which only an index pins".to_owned())
    }
}

/// The refusal a built-in resolver gives when its bytes come from somewhere
/// with more checks around it than a `stage` call.
fn staged_by_the_installer(source: &Source, why: &str) -> RegistryError {
    RegistryError::Fetch {
        id: source.provisional_id(),
        origin: source.label(),
        message: format!("this source is {why}; the installer stages it, not its resolver"),
    }
}

/// Split a trailing `#ref`, classifying it as a sha or a name.
fn split_ref(input: &str) -> (&str, GitRef) {
    match input.split_once('#') {
        None => (input, GitRef::Default),
        Some((head, "")) => (head, GitRef::Default),
        Some((head, r)) => {
            let reference = if r.len() == 40 && r.bytes().all(|b| b.is_ascii_hexdigit()) {
                GitRef::Sha(r.to_ascii_lowercase())
            } else {
                GitRef::Named(r.to_owned())
            };
            (head, reference)
        }
    }
}

/// Split a trailing `@version`.
fn split_version(input: &str) -> (&str, Option<&str>) {
    match input.split_once('@') {
        None => (input, None),
        Some((name, "")) => (name, None),
        Some((name, v)) => (name, Some(v)),
    }
}

/// The shape a registry name has: the same one [`orrery_proto::ExtId`] allows,
/// checked here so the error says "not a source" rather than "not an id".
fn is_bare_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// How a git source is turned into bytes on disk.
///
/// A trait because plan 15 says these tests run **offline**: the implementation
/// shells out to the system git, and a test points it at a bare repository in a
/// tempdir. There is no code path here that knows what any git host is beyond
/// expanding a shorthand out of [`HOSTS`].
pub trait GitRunner: Send + Sync {
    /// Clone `url` at `reference` into `dest`, and return the commit sha that
    /// was actually checked out.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Git`] with whatever git said.
    fn clone_at(&self, url: &str, reference: &GitRef, dest: &Path)
    -> Result<String, RegistryError>;
}

/// The system `git`, reached the way the desktop app already decided to reach it.
///
/// gitoxide has no network features in this tree, so fetch, clone and pull go
/// through the installed git — the same reasoning, and the same conclusion, as
/// the desktop app's git backend.
///
/// **Which** git is a field, not a literal: a machine where the binary is
/// `git.exe` somewhere off `PATH`, or a wrapper that adds credentials, used to
/// be unreachable because `Command::new("git")` was the only spelling this
/// crate had. [`SystemGit::program`] is the other spelling, and the bare
/// `SystemGit` value is still the default one.
#[derive(Clone, Debug)]
pub struct SystemGit {
    program: Cow<'static, str>,
}

/// The default `SystemGit`: the `git` on `PATH`.
///
/// A constant rather than a unit struct so that [`SystemGit`](struct@SystemGit)
/// can carry which binary to run, while `SystemGit` still reads as a value at
/// every call site that had one.
#[allow(non_upper_case_globals)]
pub const SystemGit: SystemGit = SystemGit {
    program: Cow::Borrowed("git"),
};

impl SystemGit {
    /// A runner that invokes `program` instead of the `git` on `PATH`.
    #[must_use]
    pub fn program(program: impl Into<Cow<'static, str>>) -> Self {
        Self {
            program: program.into(),
        }
    }

    /// Which binary this runner invokes.
    #[must_use]
    pub fn binary(&self) -> &str {
        &self.program
    }

    fn run(&self, args: &[&str], cwd: Option<&Path>) -> Result<String, RegistryError> {
        let mut cmd = orrery_ext_api::proc::command(self.program.as_ref());
        cmd.args(args);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        let out = cmd.output().map_err(|e| RegistryError::Git {
            args: args.join(" "),
            message: e.to_string(),
        })?;
        if !out.status.success() {
            return Err(RegistryError::Git {
                args: args.join(" "),
                message: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

impl Default for SystemGit {
    fn default() -> Self {
        SystemGit
    }
}

impl GitRunner for SystemGit {
    fn clone_at(
        &self,
        url: &str,
        reference: &GitRef,
        dest: &Path,
    ) -> Result<String, RegistryError> {
        // Tags come along: a `#v1.2` install has to be able to check one out,
        // and `--no-tags` would make the commonest git source form fail.
        self.run(&["clone", "--quiet", url, &dest.to_string_lossy()], None)?;
        if !matches!(reference, GitRef::Default) {
            self.run(&["checkout", "--quiet", reference.as_str()], Some(dest))?;
        }
        let sha = self.run(&["rev-parse", "HEAD"], Some(dest))?;
        Ok(sha.trim().to_owned())
    }
}
