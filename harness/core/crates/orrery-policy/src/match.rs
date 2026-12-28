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

use crate::call::{CWD, PendingCall};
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
            // A command's folder is a path, written as in a read rule.
            let kind = if rule.aspect == Aspect::Spawn && k == CWD {
                SelectorKind::Path
            } else {
                SelectorKind::Name
            };
            params_m.push((k.clone(), compile(kind, v, root, &rule.text)?));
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
        self.matches_in(call, &Names::default())
    }

    /// [`Self::matches`], with the names of the call's file shared across every
    /// rule one check walks: the first path rule fills `path`, the rest reuse it.
    /// Every rule in `path`'s check must be compiled against the same root.
    #[must_use]
    pub fn matches_in(&self, call: &PendingCall, path: &Names) -> bool {
        if call.aspect != self.rule.aspect {
            return false;
        }
        if call.elsewhere
            && self.rule.list == RuleList::Allow
            && !self.any_command()
            && !self.params.iter().any(|(name, _)| name == CWD)
        {
            return false;
        }
        if let Some(regex) = &self.regex {
            return regex.is_match(&call.match_text())
                && self
                    .params
                    .iter()
                    .filter(|(name, _)| name == CWD)
                    .all(|(name, want)| {
                        call.params
                            .get(name)
                            .is_some_and(|got| want.is_match(&fold(got)))
                    });
        }
        if call.aspect == Aspect::Spawn {
            if let Some(parts) = path.parts(&call.target) {
                // An allow has to cover the whole line, and only `spawn(*)`
                // does; a deny or an ask catches the line or any one part.
                return match self.rule.list {
                    RuleList::Allow => self.any_command(),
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

    /// Whether it is about everything of its aspect: `spawn(*)`.
    pub(crate) fn any_command(&self) -> bool {
        matches!(self.primary, Matcher::Any)
            && self.specifier.is_none()
            && self.params.is_empty()
            && self.regex.is_none()
    }

    /// The main pattern, the specifier and the params, against one target.
    fn matches_target(&self, call: &PendingCall, target: &str, path: &Names) -> bool {
        self.matches_with(call, target, call.specifier.as_deref(), path)
    }

    /// [`Self::matches_target`] with the call's specifier as `written`. `target`
    /// is the call's own, or one of [`Names::parts`].
    fn matches_with(
        &self,
        call: &PendingCall,
        target: &str,
        written: Option<&str>,
        path: &Names,
    ) -> bool {
        let target: &str = match self.rule.kind {
            // Only read and write rules are paths, and their target is always
            // `call.target`, so one normalisation serves every rule.
            SelectorKind::Path => path.real(target, &self.root),
            // Every rule reads the same line, so it is folded once.
            _ if std::ptr::eq(target, call.target.as_str()) => path.folded(target),
            _ => target,
        };
        // A deny or an ask on a link's own name holds too, wherever the link leads.
        let by_link = || {
            self.rule.kind == SelectorKind::Path
                && self.rule.list != RuleList::Allow
                && path
                    .links(&call.target, &self.root)
                    .iter()
                    .any(|name| self.primary.is_match(name))
        };
        if !self.primary.is_match(target) && !by_link() {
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

/// What rules read of one call, each worked out once, when a rule first needs it: the names its file goes by, and its
/// command line.
#[derive(Debug, Default)]
pub struct Names {
    real: OnceCell<String>,
    links: OnceCell<Vec<String>>,
    folded: OnceCell<String>,
    parts: OnceCell<Option<Vec<String>>>,
}

impl Names {
    /// The call's own target, folded.
    fn folded(&self, target: &str) -> &str {
        self.folded.get_or_init(|| fold(target))
    }

    /// The folded parts of the call's own line, when it is [`chained`].
    fn parts(&self, line: &str) -> Option<&[String]> {
        self.parts
            .get_or_init(|| Some(chained(line)?.into_iter().map(fold).collect()))
            .as_deref()
    }

    /// Whether the call is a command line of several parts.
    pub(crate) fn is_chained(&self, call: &PendingCall) -> bool {
        call.aspect == Aspect::Spawn && self.parts(&call.target).is_some()
    }

    /// Where the file is.
    pub(crate) fn real(&self, target: &str, root: &Path) -> &str {
        self.real.get_or_init(|| normalise_path(target, root))
    }

    /// What else it is called when a link leads to it: the name as written, and the link itself in
    /// the folder it is really in. Empty without a link.
    fn links(&self, target: &str, root: &Path) -> &[String] {
        self.links.get_or_init(|| {
            let written = normalise_pattern(target, root);
            if written == self.real(target, root) || is_network_or_device(target) {
                return Vec::new();
            }
            let path = joined(target, root);
            let link = path.parent().zip(path.file_name()).and_then(|(dir, name)| {
                Some(key(&resolve(dir, &mut MAX_LINKS.clone())?.join(name)))
            });
            link.into_iter().chain([written]).collect()
        })
    }
}

/// The parts of a command line that does more than run one command: chained
/// (`;`, `&`, `&&`, `|`, `||`, a newline), grouped or substituted (`( )`,
/// `{ }`, `$( )`, backticks), or with a redirect (`<` or `>`). `None` for a plain command.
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
    let plain = parts.len() <= 1 && !line.contains(CHAIN) && !line.contains(['<', '>']);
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
                // A `\` left here is a letter of the root's name.
                .backslash_escape(false)
                .case_insensitive(fs_is_case_insensitive())
                .build()
                .map(|g| Matcher::Path(g.compile_matcher()))
                .map_err(|e| PolicyError::pattern(whole, e.to_string()))
        }
        _ => {
            let pattern = fold(pattern);
            // `git *` is `git` too, and never `gitk`.
            let (pattern, alone) = match pattern.strip_suffix(" *") {
                Some(command) if !command.is_empty() => (command, true),
                _ => (pattern.as_str(), false),
            };
            let mut re = String::from("^");
            for part in pattern.split('*') {
                if !re.ends_with('^') {
                    re.push_str(".*");
                }
                re.push_str(&regex::escape(part));
            }
            if pattern.ends_with('*') {
                re.push_str(".*");
            }
            re.push_str(if alone { "(?: .*)?$" } else { "$" });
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
    let text = pattern.replace('\\', "/");
    // `\\?\C:\x` is `C:\x`.
    let drive = text.strip_prefix("//?/").filter(|p| on_drive(p));
    key(&lexical(&joined(drive.unwrap_or(&text), root)))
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
        return key(&lexical(Path::new(&target.replace('\\', "/"))));
    }
    key(&real_path(target, root))
}

/// What [`real_path`] gave, in the form a rule compiles to. For comparing, never for opening:
/// without its `\\?\`, a Windows path can name another file.
#[must_use]
pub fn key(real: &Path) -> String {
    fold(&slashed(real))
}

/// [`key`] with its capitals kept, for a person to read.
pub(crate) fn slashed(real: &Path) -> String {
    slashes(&Os::plain(real).to_string_lossy())
}

/// The file `target` names, with every link and `..` followed. Open this one, never `target`: it is
/// what the rules were asked about. Empty, so nothing opens, when its links go in circles or
/// Windows would read the name as another one.
#[must_use]
pub fn real_path(target: &str, root: &Path) -> PathBuf {
    resolve(&joined(target, root), &mut MAX_LINKS.clone()).unwrap_or_default()
}

/// As many as Linux follows.
const MAX_LINKS: u8 = 40;

/// `target` below `root`, unless it is absolute.
fn joined(target: &str, root: &Path) -> PathBuf {
    // Exact as written: with `/` it would be another path.
    if Os::NETWORK_PATHS && target.starts_with(r"\\?\") {
        return PathBuf::from(target);
    }
    let raw = slashes(target);
    if is_absolute_ish(&raw) {
        PathBuf::from(&raw)
    } else {
        root.join(raw)
    }
}

/// Whether Windows opens `real` under another name: a stream (`file:name`), or a part that ends in
/// a space or a dot, which it drops unless the path starts with `\\?\`.
fn read_as_another(real: &Path) -> bool {
    if !Os::NETWORK_PATHS {
        return false;
    }
    let mut parts = real.components();
    let exact = matches!(parts.next(), Some(Component::Prefix(p)) if p.kind().is_verbatim());
    parts.any(|part| {
        let name = part.as_os_str().to_string_lossy();
        name.contains(':') || (!exact && name.ends_with([' ', '.']))
    })
}

/// Where `path` really is, followed part by part as the system does when it opens it.
///
/// What does not exist is kept as written, and a `..` takes it away again, so
/// `missing/../link/x` is still where `link` points. A link to something missing is where it
/// points too: writing through it would make that file. `None` after `links` of those, since
/// they can go in circles, and for a new name Windows would change.
fn resolve(path: &Path, links: &mut u8) -> Option<PathBuf> {
    if let Ok(real) = dunce::canonicalize(path) {
        return Some(real);
    }
    // On Windows this also takes `..` away first, as opening the file does.
    let Ok(path) = std::path::absolute(path) else {
        return Some(lexical(path));
    };
    // Mostly only the last part is missing: a new file, or `*`. Then the folder is found at once.
    let folder = path.file_name().and(path.parent());
    let (mut out, known) = match folder.map(dunce::canonicalize) {
        Some(Ok(real)) => (real, path.components().count() - 1),
        _ => (PathBuf::new(), 0),
    };
    let mut missing = 0usize;
    for part in path.components().skip(known) {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
                missing = missing.saturating_sub(1);
            }
            Component::Normal(name) if missing == 0 => {
                out.push(name);
                if let Ok(real) = dunce::canonicalize(&out) {
                    out = real;
                } else if let Ok(to) = std::fs::read_link(&out) {
                    *links = links.checked_sub(1)?;
                    out.pop();
                    out = resolve(&out.join(to), links)?;
                } else if std::fs::symlink_metadata(&out).is_err() {
                    missing = 1;
                }
            }
            Component::Normal(name) => {
                out.push(name);
                missing += 1;
            }
            Component::Prefix(_) | Component::RootDir => out.push(part.as_os_str()),
        }
    }
    (!read_as_another(&out)).then_some(out)
}

/// Collapse `.` and `..` without touching the filesystem.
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
    out
}

/// `\` as `/` where it separates parts. Elsewhere it is a letter of a name, and changing it would
/// judge another file than the one that is opened.
fn slashes(text: &str) -> String {
    if std::path::MAIN_SEPARATOR == '\\' {
        text.replace('\\', "/")
    } else {
        text.to_owned()
    }
}

fn is_absolute_ish(raw: &str) -> bool {
    raw.starts_with('/') || on_drive(raw)
}

/// Starts with a drive, `C:`.
fn on_drive(raw: &str) -> bool {
    matches!(raw.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic())
}

/// A Windows network or device path: `\\server\share`, `\\.\pipe\x`,
/// `\\?\UNC\...`. None is a local file, and touching one can connect out.
/// `\\?\C:\...` is a local long path and is not one of them. A stream (`file:name`) counts as one:
/// it opens `file` under a name no rule was written for. Always `false`
/// elsewhere, where `//x` is a local path.
#[must_use]
pub fn is_network_or_device(target: &str) -> bool {
    if !Os::NETWORK_PATHS {
        return false;
    }
    let raw = target.replace('\\', "/");
    let local = match raw.strip_prefix("//") {
        None => raw.as_str(),
        Some(rest) => match rest.strip_prefix("?/") {
            // A `..` could climb over the drive, to `UNC/server`.
            Some(verbatim) if on_drive(verbatim) && !verbatim.split('/').any(|p| p == "..") => {
                verbatim
            }
            _ => return true,
        },
    };
    // Only a drive has a `:`, right after its letter.
    local.rfind(':').is_some_and(|i| i != 1)
}

/// Which aspects are about a path, and therefore normalise.
#[must_use]
pub const fn is_path_aspect(aspect: Aspect) -> bool {
    matches!(aspect, Aspect::Read | Aspect::Write)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use orrery_proto::Layer;

    use super::{Compiled, Names};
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
            let path = Names::default();
            let shared: Vec<bool> = rules.iter().map(|c| c.matches_in(&call, &path)).collect();
            assert_eq!(NORMALISED.with(Cell::get), 1, "{target}");
            assert_eq!(alone, shared, "{target}");
        }
    }
}
