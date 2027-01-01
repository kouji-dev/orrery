//! The one table of the keys `config.toml` has, each with the type its reader
//! takes. The start, `config set` and `config explain` judge a key with it, and
//! a test holds the reference page to it.
//!
//! A name nothing reads and a value of another type are **notes**: an older
//! Orrery opens a newer file, and one wrong key never keeps a node from
//! starting. Only a limit that cannot be read stops a start
//! ([`crate::validate::amounts`]).
//!
//! **A new key goes in [`KEYS`] in the change that reads it.** One false note
//! teaches people to ignore them all, so in doubt the kind is [`Kind::Any`].

use toml::Value;

use crate::provenance::{Provenanced, join};

/// What a key takes, as its reader reads it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Text.
    Text,
    /// One of these words.
    Words(&'static [&'static str]),
    /// A whole number from 0.
    Whole,
    /// A number from 0, whole or decimal.
    Number,
    /// `true` or `false`.
    Flag,
    /// A list of texts.
    Texts,
    /// Its own reader judges it, or it has several forms.
    Any,
}

impl Kind {
    /// Whether a reader would use `value`.
    #[must_use]
    pub fn takes(self, value: &Value) -> bool {
        match self {
            Self::Text => value.is_str(),
            Self::Words(words) => value.as_str().is_some_and(|v| words.contains(&v)),
            Self::Whole => value.as_integer().is_some_and(|n| n >= 0),
            Self::Number => {
                value.as_float().is_some_and(|n| n.is_finite() && n >= 0.0)
                    || value.as_integer().is_some_and(|n| n >= 0)
            }
            Self::Flag => value.is_bool(),
            Self::Texts => value
                .as_array()
                .is_some_and(|a| a.iter().all(Value::is_str)),
            Self::Any => true,
        }
    }

    /// The same in words: "takes ...".
    #[must_use]
    pub fn words(self) -> String {
        match self {
            Self::Text => "text".to_owned(),
            Self::Words(words) => {
                let all: Vec<String> = words.iter().map(|w| format!("`{w}`")).collect();
                format!("one of {}", all.join(", "))
            }
            Self::Whole => "a whole number from 0".to_owned(),
            Self::Number => "a number from 0".to_owned(),
            Self::Flag => "true or false".to_owned(),
            Self::Texts => "a list of texts, such as [\"a\", \"b\"]".to_owned(),
            Self::Any => "another value".to_owned(),
        }
    }
}

/// Where a key counts.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum At {
    /// Outside a profile only.
    Top,
    /// Outside, and under `[profile.<name>]`, which wins.
    Both,
    /// Under `[profile.<name>]` only.
    Profile,
}

use At::{Both, Profile, Top};
use Kind::{Any, Flag, Number, Text, Texts, Whole, Words};

/// Every key: dotted words, `*` for one name a person chooses, and a last `**`
/// for a table whose keys are somebody else's or have their own check. The
/// first that matches counts.
const KEYS: &[(&str, Kind, At)] = &[
    ("model", Text, Both),
    ("systemPrompt", Text, Both),
    ("systemPromptAppend", Text, Both),
    ("consent", Words(&["once", "always", "never"]), Both),
    ("driver", Text, Top),
    ("router", Text, Top),
    ("context", Text, Top),
    ("memory", Text, Top),
    ("compactor", Text, Top),
    ("maxOutputTokens", Whole, Both),
    ("contextReserveTokens", Whole, Both),
    ("compaction.at", Number, Both),
    ("instructions.files", Texts, Both),
    ("instructions.share", Number, Both),
    ("skills.indexShare", Number, Both),
    ("skills.install", Any, Top),
    ("skills.*.**", Any, Top),
    ("tools.selector", Text, Top),
    ("tools.clearAt", Number, Both),
    ("tools.deferAt", Number, Both),
    ("tools.outputShare", Number, Both),
    ("tools.outputMaxTokens", Whole, Both),
    ("tools.repeatLimit", Whole, Both),
    ("budget.maxTurns", Whole, Both),
    ("budget.maxTokens", Whole, Both),
    ("budget.wallClockMs", Whole, Both),
    ("budget.maxUsd", Number, Both),
    ("budget.maxMicroUsd", Whole, Both),
    ("budget.toolTimeoutMs", Whole, Both),
    ("retry.maxAttempts", Whole, Both),
    ("retry.baseMs", Whole, Both),
    ("retry.maxMs", Whole, Both),
    ("retry.jitter", Flag, Both),
    ("tree.maxDepth", Whole, Both),
    ("tree.maxChildren", Whole, Both),
    ("tree.maxConcurrent", Whole, Both),
    ("tree.maxAgents", Whole, Both),
    ("agents.closeGrace", Whole, Both),
    ("agents.waitTimeout", Whole, Both),
    ("agents.*.budget.maxTurns", Whole, Top),
    ("agents.*.budget.maxTokens", Whole, Top),
    ("agents.*.budget.wallClockMs", Whole, Top),
    ("agents.*.budget.maxUsd", Number, Top),
    ("agents.*.budget.maxMicroUsd", Whole, Top),
    // `validate` names a wrong key of a binding.
    ("agents.*.**", Any, Top),
    ("roles.*", Text, Top),
    ("singleton.*", Any, Top),
    ("keys.*", Any, Top),
    ("profiles.default", Text, Top),
    // Written by `orrery init --profile`; no reader today.
    ("profile", Text, Top),
    ("interceptors", Texts, Both),
    ("subagents", Texts, Both),
    // The older lists, still read.
    ("extensions", Texts, Both),
    ("skills", Texts, Both),
    ("prompts", Texts, Top),
    ("audit.sink", Text, Profile),
    ("env.*", Any, Profile),
    ("permissions.**", Any, Both),
    ("provider.**", Any, Both),
    ("providers.default", Text, Both),
    ("providers.*.**", Any, Both),
    ("prices.**", Any, Both),
    ("windows.**", Any, Both),
    ("limits.**", Any, Top),
    ("extensions.*.**", Any, Top),
    ("mcp_servers.*.**", Any, Top),
    ("mcp.connector", Text, Top),
    ("trust.auto", Flag, Top),
    ("trust.mode", Text, Top),
    ("registry.index", Text, Top),
    ("registry.key", Text, Top),
    ("registry.unpinned", Any, Top),
    ("registry.public", Any, Top),
    ("registry.autoUpdate", Any, Top),
    ("registry.extensionSources", Any, Top),
    ("ui.default", Text, Top),
    ("ui.motion", Any, Top),
    ("ui.screenReader", Any, Top),
    ("ui.refuse_grants", Any, Top),
    ("ui.*.**", Any, Top),
    ("views.**", Any, Top),
    ("attach.leave", Text, Top),
    ("handoff.untracked", Any, Top),
    ("handoff.via", Any, Top),
    ("cloud.tls_ca", Any, Top),
    // Orrery Cloud's, sent to every node of the account.
    ("cloud.retention.days", Any, Top),
    ("node.sessions", Any, Top),
    ("node.image", Any, Top),
    ("node.orrery_binary", Any, Top),
    ("node.workspaces", Any, Top),
    ("node.default", Any, Top),
    ("node.idle_minutes", Any, Top),
    ("node.max_sessions", Any, Top),
    ("node.retain_days", Any, Top),
    ("node.reserve_memory", Any, Top),
    ("node.keep_workspace", Any, Top),
    ("node.allowed_origins", Any, Top),
    ("node.k8s.**", Any, Top),
    ("session.worktree", Any, Top),
    ("session.memory", Any, Top),
    ("session.cpus", Any, Top),
    ("session.pids", Any, Top),
    ("session.disk", Any, Top),
    ("session.network", Any, Top),
    ("session.stall_minutes", Any, Top),
];

/// The most notes one start gives.
const MOST: usize = 5;
/// The most characters of a key a note shows.
const LONGEST: usize = 80;

/// What the table says of one key.
enum Verdict {
    /// There is such a key.
    Known(Kind),
    /// A table: one of its keys, and the nearest name when it reads as a typo.
    Table(String, Option<String>),
    /// A key a profile does not set: the key, the profile.
    NotInProfile(String, String),
    /// Nothing reads it, from its part number `at`; the nearest key.
    Unknown { at: usize, near: Option<String> },
}

/// Whether `pattern` goes with `path`: all of it, or its start.
fn matches(pattern: &str, path: &[String], whole: bool) -> bool {
    let mut parts = pattern.split('.');
    for part in path {
        match parts.next() {
            Some("**") => return true,
            Some("*") => {}
            Some(word) if word == part => {}
            _ => return false,
        }
    }
    !whole || parts.next().is_none()
}

fn look(path: &[String]) -> Verdict {
    // `[profile.<name>]` holds the keys of a profile; `profile = "x"` is a key.
    let (skip, rest) = match path {
        [first, _, rest @ ..] if first == "profile" => (2, rest),
        _ => (0, path),
    };
    let in_profile = skip == 2;
    let here = || {
        KEYS.iter()
            .filter(move |(_, _, at)| *at == Both || (*at == Profile) == in_profile)
    };
    if !rest.is_empty()
        && let Some((_, kind, _)) = here().find(|(p, ..)| matches(p, rest, true))
    {
        return Verdict::Known(*kind);
    }
    // The key the person may have meant, in place of part `n` of `rest`.
    let near = |n: usize| {
        let beside = here()
            .filter(|(p, ..)| matches(p, &rest[..n], false))
            .filter_map(|(p, ..)| p.split('.').nth(n))
            .filter(|word| !word.starts_with('*'));
        nearest(&rest[n], beside).map(|word| {
            let mut key = path[..skip + n].to_vec();
            key.push(word.to_owned());
            join(&key)
        })
    };
    if let Some((pattern, ..)) = here().find(|(p, ..)| matches(p, rest, false)) {
        let example = pattern.replace(".**", ".<key>").replace('*', "<name>");
        let example = match path {
            [_, name, ..] if in_profile => format!("profile.{name}.{example}"),
            _ => example,
        };
        // `ui.moton` can be a surface of that name: said only for a value.
        let near = rest
            .len()
            .checked_sub(1)
            .filter(|last| pattern.split('.').nth(*last) == Some("*"))
            .and_then(near);
        return Verdict::Table(example, near);
    }
    if in_profile
        && KEYS
            .iter()
            .any(|(p, _, at)| *at == Top && matches(p, rest, true))
    {
        return Verdict::NotInProfile(join(rest), path[1].clone());
    }
    // The shortest start nothing knows is where the mistake is.
    let known = (1..rest.len())
        .take_while(|n| here().any(|(p, ..)| matches(p, &rest[..*n], false)))
        .last()
        .unwrap_or(0);
    Verdict::Unknown {
        at: skip + known,
        near: near(known),
    }
}

/// The type a key takes; `None` for a key the table does not have.
#[must_use]
pub fn kind(path: &[String]) -> Option<Kind> {
    match look(path) {
        Verdict::Known(kind) => Some(kind),
        _ => None,
    }
}

/// Whether a character draws as itself: not a control, nor one that is not
/// seen or turns the text around it.
fn draws(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// A key or a value as it is shown: a file's text does not reach the
/// terminal's control, nor fill the screen.
pub(crate) fn plain(key: &str) -> String {
    let mut shown: String = key
        .chars()
        .take(LONGEST)
        .map(|c| if draws(c) && c != '`' { c } else { '?' })
        .collect();
    if key.chars().nth(LONGEST).is_some() {
        shown.push('…');
    }
    shown
}

/// Why `value` at `path` does not count, with the fix; `None` when it does.
/// Never the value: a wrong key can hold a secret.
#[must_use]
pub fn unused(path: &[String], value: &Value) -> Option<String> {
    let key = || plain(&join(path));
    let nothing_reads = |wrong: &[String], near: Option<String>| {
        let wrong = plain(&join(wrong));
        Some(match near {
            Some(near) => format!("nothing reads `{wrong}`; did you mean `{}`?", plain(&near)),
            None => format!("nothing reads `{wrong}`"),
        })
    };
    // `[budget]` with nothing in it, `[skills]` too, which can also be a list.
    let empty = value.as_table().is_some_and(toml::Table::is_empty);
    if empty && is_table(path) {
        return None;
    }
    match look(path) {
        Verdict::Known(kind) if kind.takes(value) => None,
        Verdict::Known(kind) => Some(format!(
            "`{}` takes {}, so what is written there is not used",
            key(),
            kind.words()
        )),
        Verdict::Table(_, Some(near)) => nothing_reads(path, Some(near)),
        Verdict::Table(example, None) => Some(format!(
            "`{}` is a table, so what is written there is not used; set a key in it, such as `{}`",
            key(),
            plain(&example)
        )),
        Verdict::NotInProfile(inner, profile) => Some(format!(
            "a profile does not set `{}`; write it outside `[profile.{}]`",
            plain(&inner),
            plain(&profile)
        )),
        Verdict::Unknown { at, near } => nothing_reads(&path[..=at], near),
    }
}

/// Whether there are keys under `path`.
fn is_table(path: &[String]) -> bool {
    let rest = match path {
        [first, rest @ ..] if first == "profile" => rest.get(1..).unwrap_or_default(),
        _ => path,
    };
    KEYS.iter()
        .any(|(p, ..)| matches(p, rest, false) && !matches(p, rest, true))
}

/// Why `config set` refuses to write `raw` at `key`: no reader would take it.
/// A value of the wrong type is [`crate::UserConfig::set_key`]'s to refuse.
#[must_use]
pub fn unwritable(key: &str, raw: &str) -> Option<String> {
    let path = crate::explain::parts_of(key);
    match look(&path) {
        Verdict::Known(_) => None,
        // A whole table, written inline.
        Verdict::Table(..) if raw.trim_start().starts_with('{') => None,
        _ => unused(&path, &Value::Boolean(true)),
    }
}

/// What the layers hold that does not count, one line each with its file and
/// line, in every layer: each file has to be corrected.
#[must_use]
pub fn notes(values: &Provenanced) -> Vec<String> {
    let mut said = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for (path, slots) in values.entries() {
        for slot in slots {
            let Some(why) = unused(path, &slot.value) else {
                continue;
            };
            // Every key of a wrong table is the same mistake.
            let once = (slot.origin.file.clone(), why);
            if said.contains(&once) {
                continue;
            }
            let at: String = slot
                .origin
                .to_string()
                .chars()
                .filter(|c| draws(*c))
                .collect();
            out.push(format!("{at}: {}", once.1));
            said.insert(once);
        }
    }
    let more = out.len().saturating_sub(MOST);
    if more > 0 {
        out.truncate(MOST);
        out.push(format!(
            "{more} more settings do not count; correct these to see them"
        ));
    }
    out
}

/// The name in `of` closest to `word`, when it is close enough to be a typo.
pub fn nearest<'a>(word: &str, of: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let word = word.to_ascii_lowercase();
    let size = word.chars().count();
    let most = |known: &str| 2.max(known.len() / 4);
    of.into_iter()
        // Too long or too short to be a typo of it: nothing to count.
        .filter(|known| known.len().abs_diff(size) <= most(known))
        .map(|known| (edits(&word, &known.to_ascii_lowercase()), known))
        .filter(|(d, known)| *d <= most(known) && d * 2 <= size)
        .min_by_key(|(d, _)| *d)
        .map(|(_, known)| known)
}

/// Levenshtein distance.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}
