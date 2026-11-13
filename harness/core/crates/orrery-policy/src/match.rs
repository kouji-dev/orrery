//! Compiled selectors, and the normalisation that has to happen before they run.
//!
//! # Paths normalise before they match
//!
//! A rule that can be defeated by a symlink is not a rule. Both sides — the
//! pattern and the call's target — go through the same normalisation: made
//! absolute against the workspace root, symlinks resolved as far as the
//! filesystem will say, `..` collapsed, the Windows `\\?\` verbatim prefix
//! stripped by `dunce`, separators turned into `/`, and case-folded where the
//! filesystem is case-insensitive.
//!
//! # And it still is not enforcement
//!
//! **Rules decide whether to ask; the broker and the token decide what can be
//! touched.** A `spawn(curl *)` deny stops `curl https://x` and does not stop
//! `/usr/bin/curl https://x` or `sh -c 'curl https://x'`. Patterns describe
//! intent. A `spawn` grant is enforced where the process is created.

use std::cell::OnceCell;
use std::path::{Component, Path, PathBuf};

use orrery_platform::{Os, Paths};
use orrery_proto::Aspect;
use regex::Regex;

use crate::call::PendingCall;
use crate::error::PolicyError;
use crate::rule::{Rule, RuleList, Selector, SelectorKind};

/// True where the filesystem folds case, so a rule must fold it too.
#[must_use]
pub const fn fs_is_case_insensitive() -> bool {
    <Os as Paths>::CASE_INSENSITIVE
}

/// One compiled pattern.
#[derive(Debug)]
enum Matcher {
    /// Matches anything, including an empty target.
    Any,
    /// `*` is any text. Used for ids, domains, command text and scope names.
    Name(Regex),
    /// gitignore-style: `*` within a segment, `**` any depth.
    Path(globset::GlobMatcher),
    /// The escape hatch.
    Raw(Regex),
}

impl Matcher {
    fn is_match(&self, haystack: &str) -> bool {
        match self {
            Matcher::Any => true,
            Matcher::Name(re) | Matcher::Raw(re) => re.is_match(haystack),
            Matcher::Path(glob) => glob.is_match(haystack),
        }
    }
}

/// A rule with its patterns compiled against a workspace root.
#[derive(Debug)]
pub struct Compiled {
    /// The rule this came from.
    pub rule: Rule,
    root: PathBuf,
    primary: Matcher,
    specifier: Option<Matcher>,
    params: Vec<(String, Matcher)>,
    regex: Option<Matcher>,
}

impl Compiled {
    /// Compile one rule's selector against a workspace root.
    ///
    /// # Errors
    ///
    /// When a glob or a `re:` pattern does not compile.
    pub fn new(rule: Rule, root: &Path) -> Result<Self, PolicyError> {
        let Selector {
            primary,
            specifier,
            params,
            regex,
        } = rule.selector.clone();

        let primary_m = match &primary {
            None => Matcher::Any,
            Some(p) => compile(rule.kind, p, root, &rule.text)?,
        };
        let specifier_m = specifier
            .as_deref()
            .map(|s| compile(SelectorKind::Command, s, root, &rule.text))
            .transpose()?;
        let mut params_m = Vec::with_capacity(params.len());
        for (k, v) in &params {
            params_m.push((k.clone(), compile(SelectorKind::Name, v, root, &rule.text)?));
        }
        let regex_m = regex
            .as_deref()
            .map(|r| {
                Regex::new(r)
                    .map(Matcher::Raw)
                    .map_err(|e| PolicyError::pattern(&rule.text, e.to_string()))
            })
            .transpose()?;

        Ok(Self {
            rule,
            root: root.to_path_buf(),
            primary: primary_m,
            specifier: specifier_m,
            params: params_m,
            regex: regex_m,
        })
    }

    /// Whether this rule selects the call.
    ///
    /// Every term has to hold: the aspect, the main pattern, the tool's own
    /// specifier when the rule names one, and every `param:` term. A `re:` rule
    /// matches on the regex alone.
    #[must_use]
    pub fn matches(&self, call: &PendingCall) -> bool {
        self.matches_in(call, &OnceCell::new())
    }

    /// [`Self::matches`], with the call's normalised path shared across every
    /// rule one check walks: the first path rule fills `path`, the rest reuse it.
    /// Every rule in `path`'s check must be compiled against the same root.
    #[must_use]
    pub fn matches_in(&self, call: &PendingCall, path: &OnceCell<String>) -> bool {
        if call.aspect != self.rule.aspect {
            return false;
        }
        if let Some(regex) = &self.regex {
            return regex.is_match(&call.match_text());
        }
        if call.aspect == Aspect::Spawn {
            if let Some(parts) = chained(&call.target) {
                // An allow has to cover the whole line, and only `spawn(*)`
                // does; a deny or an ask catches the line or any one part.
                return match self.rule.list {
                    RuleList::Allow => {
                        matches!(self.primary, Matcher::Any)
                            && self.specifier.is_none()
                            && self.params.is_empty()
                    }
                    _ => {
                        self.matches_target(call, &call.target, path)
                            || parts.iter().any(|p| self.matches_target(call, p, path))
                    }
                };
            }
        }
        // A deny or an ask on a tool's specifier (`tool(builtin.bash: rm *)`)
        // catches any part of a chained line too, as a spawn rule does.
        if self.rule.list != RuleList::Allow
            && self.specifier.is_some()
            && let Some(parts) = call.specifier.as_deref().and_then(chained)
        {
            return self.matches_target(call, &call.target, path)
                || parts
                    .iter()
                    .any(|p| self.matches_with(call, &call.target, Some(p), path));
        }
        self.matches_target(call, &call.target, path)
    }

    /// The main pattern, the specifier and the params, against one target.
    fn matches_target(&self, call: &PendingCall, target: &str, path: &OnceCell<String>) -> bool {
        self.matches_with(call, target, call.specifier.as_deref(), path)
    }

    /// [`Self::matches_target`] with the call's specifier as `written`.
    fn matches_with(
        &self,
        call: &PendingCall,
        target: &str,
        written: Option<&str>,
        path: &OnceCell<String>,
    ) -> bool {
        let folded;
        let target: &str = match self.rule.kind {
            // Only read and write rules are paths, and their target is always
            // `call.target`, so one normalisation serves every rule.
            SelectorKind::Path => path.get_or_init(|| normalise_path(target, &self.root)),
            _ => {
                folded = fold(target);
                &folded
            }
        };
        if !self.primary.is_match(target) {
            return false;
        }
        if let Some(spec) = &self.specifier {
            let Some(written) = written else {
                return false;
            };
            if !spec.is_match(&fold(written)) {
                return false;
            }
        }
        for (key, want) in &self.params {
            let Some(got) = call.params.get(key) else {
                return false;
            };
            if !want.is_match(&fold(got)) {
                return false;
            }
        }
        true
    }
}

/// The parts of a command line that does more than run one command: chained
/// (`;`, `&`, `&&`, `|`, `||`, a newline), grouped or substituted (`( )`,
/// `{ }`, `$( )`, backticks), or with a redirect. `None` for a plain command.
/// What a group or a substitution runs is a part of its own, so a deny sees
/// `rm x` in `echo $(rm x)`. Quotes are not read, so `git commit -m "a; b"`
/// counts as chained: it is asked about, never let through.
#[must_use]
pub fn chained(line: &str) -> Option<Vec<&str>> {
    const CHAIN: [char; 10] = [';', '&', '|', '\n', '\r', '(', ')', '{', '}', '`'];
    let parts: Vec<&str> = line
        .split(CHAIN)
        // `$(` and `<(` leave their `$` and `<` on the part before.
        .map(|p| p.trim().trim_end_matches(['$', '<']).trim())
        .filter(|p| !p.is_empty())
        .collect();
    let plain = parts.len() <= 1 && !line.contains(CHAIN) && !line.contains('>');
    (!plain).then_some(parts)
}

fn compile(
    kind: SelectorKind,
    pattern: &str,
    root: &Path,
    whole: &str,
) -> Result<Matcher, PolicyError> {
    if pattern == "*" || pattern == "**" {
        return Ok(Matcher::Any);
    }
    match kind {
        SelectorKind::Path => {
            let absolute = normalise_pattern(pattern, root);
            globset::GlobBuilder::new(&absolute)
                .literal_separator(true)
                .case_insensitive(fs_is_case_insensitive())
                .build()
                .map(|g| Matcher::Path(g.compile_matcher()))
                .map_err(|e| PolicyError::pattern(whole, e.to_string()))
        }
        _ => {
            let mut re = String::from("^");
            for part in fold(pattern).split('*') {
                if !re.ends_with('^') {
                    re.push_str(".*");
                }
                re.push_str(&regex::escape(part));
            }
            if fold(pattern).ends_with('*') {
                re.push_str(".*");
            }
            re.push('$');
            Regex::new(&re)
                .map(Matcher::Name)
                .map_err(|e| PolicyError::pattern(whole, e.to_string()))
        }
    }
}

/// Case-fold where the filesystem does, so a rule is not defeated by a capital.
#[must_use]
pub fn fold(text: &str) -> String {
    if fs_is_case_insensitive() {
        text.to_lowercase()
    } else {
        text.to_owned()
    }
}

/// A rule's path pattern, made absolute against the root and normalised.
///
/// The glob metacharacters survive: only the literal head of the pattern is
/// resolved, because `canonicalize` on `./src/**` would fail.
#[must_use]
pub fn normalise_pattern(pattern: &str, root: &Path) -> String {
    let raw = pattern.replace('\\', "/");
    let joined = if is_absolute_ish(&raw) {
        PathBuf::from(&raw)
    } else {
        root.join(raw.trim_start_matches("./"))
    };
    fold(&to_slash(&lexical(&joined)))
}

/// A call's path target, resolved as far as the filesystem will say.
///
/// Symlinks are followed, `..` is collapsed, a UNC or drive-relative form is
/// reduced to the same shape a rule compiles to, and the result is case-folded
/// where the filesystem is case-insensitive. A path that does not exist yet —
/// a file about to be created — falls back to lexical normalisation of its
/// deepest existing ancestor.
#[must_use]
pub fn normalise_path(target: &str, root: &Path) -> String {
    #[cfg(test)]
    tests::NORMALISED.with(|n| n.set(n.get() + 1));
    // Never resolved: resolving reaches the network (and sends the login
    // hash) before any rule is read. The engine refuses these anyway.
    if is_network_or_device(target) {
        return fold(&to_slash(&lexical(Path::new(&target.replace('\\', "/")))));
    }
    let raw = target.replace('\\', "/");
    let joined = if is_absolute_ish(&raw) {
        PathBuf::from(&raw)
    } else {
        root.join(raw.trim_start_matches("./"))
    };
    let resolved = resolve_existing_prefix(&joined);
    fold(&to_slash(&resolved))
}

/// `dunce::canonicalize` the deepest existing ancestor, then re-attach the rest.
fn resolve_existing_prefix(path: &Path) -> PathBuf {
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    let mut probe = path.to_path_buf();
    loop {
        if let Ok(real) = dunce::canonicalize(&probe) {
            let mut out = real;
            for part in suffix.iter().rev() {
                out.push(part);
            }
            return lexical(&out);
        }
        let Some(name) = probe.file_name().map(std::ffi::OsStr::to_os_string) else {
            return lexical(path);
        };
        suffix.push(name);
        if !probe.pop() {
            return lexical(path);
        }
    }
}

/// Collapse `.` and `..` without touching the filesystem, and reduce the
/// Windows extended-length form so every key has one shape.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    // Reduces `\?\` to the plain form, for comparison only. `dunce::simplified`
    // refuses past MAX_PATH because the plain form could no longer be opened;
    // that is right for a path about to be opened and wrong for a key about to
    // be matched (a long target stayed verbatim while rules compiled plain, so
    // a length came back as "no rule allows read(...)"). Nothing here opens files.
    Os::plain(&out)
}

fn to_slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn is_absolute_ish(raw: &str) -> bool {
    raw.starts_with('/')
        || raw.starts_with("//")
        || raw
            .as_bytes()
            .get(1)
            .is_some_and(|b| *b == b':' && raw.as_bytes()[0].is_ascii_alphabetic())
}

/// A Windows network or device path: `\\server\share`, `\\.\pipe\x`,
/// `\\?\UNC\...`. None is a local file, and touching one can connect out.
/// `\\?\C:\...` is a local long path and is not one of them. Always `false`
/// elsewhere, where `//x` is a local path.
#[must_use]
pub fn is_network_or_device(target: &str) -> bool {
    if !Os::NETWORK_PATHS {
        return false;
    }
    let raw = target.replace('\\', "/");
    let Some(rest) = raw.strip_prefix("//") else {
        return false;
    };
    match rest.strip_prefix("?/") {
        Some(verbatim) => {
            let b = verbatim.as_bytes();
            !(b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
        }
        None => true,
    }
}

/// Which aspects are about a path, and therefore normalise.
#[must_use]
pub const fn is_path_aspect(aspect: Aspect) -> bool {
    matches!(aspect, Aspect::Read | Aspect::Write)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, OnceCell};

    use orrery_proto::Layer;

    use super::Compiled;
    use crate::call::PendingCall;

    thread_local! {
        pub(super) static NORMALISED: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn one_check_normalises_its_path_once() {
        let root = std::env::temp_dir();
        let text = "[permissions]\ndeny = [\"read(./secret/**)\"]\nask = [\"read(./ask/**)\"]\nallow = [\"read(./src/**)\", \"read(./docs/**)\", \"tool(*)\"]\n";
        let rules: Vec<Compiled> = crate::parse::load_toml(text, "t.toml", Layer::Project, true)
            .unwrap()
            .rules
            .into_iter()
            .map(|r| Compiled::new(r, &root).unwrap())
            .collect();
        for target in ["./docs/a.md", "./elsewhere/b.md", "./secret/c"] {
            let call = PendingCall::read(target);
            let alone: Vec<bool> = rules.iter().map(|c| c.matches(&call)).collect();
            NORMALISED.with(|n| n.set(0));
            let path = OnceCell::new();
            let shared: Vec<bool> = rules.iter().map(|c| c.matches_in(&call, &path)).collect();
            assert_eq!(NORMALISED.with(Cell::get), 1, "{target}");
            assert_eq!(alone, shared, "{target}");
        }
    }
}
