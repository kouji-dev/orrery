//! `[[new-session.accounts]]`: the accounts of an agent the person has beside its usual one, each a name and a folder, and
//! for an agent whose sign-in does not move with its folder, where its key comes from ([`Key`]).
//!
//! [`accounts`] is the one door to them. A row that breaks a rule is left out and named, never guessed at: a session on it
//! does not start, where another reading of it could start the agent on the wrong account.
//!
//! # Limits
//!
//! - Whether a row's agent wants a `key` is its launcher's to say, which this crate does not read: the app checks it.
//! - A row with neither `folder` nor `usual` breaks a rule: with its `folder` line deleted it would else name the usual
//!   account, and its sessions start there.
//! - The person's own file only: a repository's names no account ([`AdeConfig::of_a_repository`]).
//! - No file of an account's folder is opened. Whether the folder is there, and signed in, is not looked at here.
//! - Two folders signed in to the same person are two accounts.
//! - Folders are compared where links lead and, on Windows and macOS, without case, with those of every agent: two agents
//!   in one folder may share a sign-in file. The usual folder of an agent Orrery does not know counts once a row names it.
//! - A folder written as a share (`\\server\…`) is refused on Windows. One on a drive that stands for a share is compared as
//!   written: asking where it leads waits when the share is away. A link to a share still waits.

use std::path::{Path, PathBuf};

use orrery_platform::{Files as _, Os, Paths as _};
use orrery_proto::terminal::{ACCOUNT_NAME_MAX, account_variable, plain_line};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ade::{AdeConfig, in_force};

/// `[[new-session.accounts]]`. What is not written reads as empty, and [`accounts`] says so.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// A launcher's id.
    #[serde(default)]
    pub agent: String,
    /// What the person calls it, one of a kind for its agent, whatever the case.
    #[serde(default)]
    pub name: String,
    /// The folder its launcher's `account.folder` variable gets: `~/…` or a whole path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// In place of `folder`: the row only names the usual account.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub usual: bool,
    /// Where its key comes from: `"$WORK_KEY"`, or `["gh", "auth", "token"]`. Goes with `folder`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
}

/// Where the key of an account comes from, never the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// `"$NAME"`: a variable of the app's environment, by its name alone.
    Variable(String),
    /// A program and its arguments, run without a shell. Its output is the key.
    Command(Vec<String>),
    /// Neither. What was written is not kept: it may be a key.
    Wrong,
}

impl Key {
    /// A line the person typed: `$` starts a variable, anything else is a command.
    #[must_use]
    pub fn typed(line: &str) -> Self {
        let line = line.trim();
        match line.strip_prefix('$') {
            Some(name) => Self::variable(name),
            None => Self::command(crate::split_command(line)),
        }
    }

    fn variable(name: &str) -> Self {
        if account_variable(name) {
            Self::Variable(name.to_owned())
        } else {
            Self::Wrong
        }
    }

    fn command(words: Vec<String>) -> Self {
        let holds = words.first().is_some_and(|w| !w.trim().is_empty())
            && !words.iter().any(|w| w.contains('\0'));
        if holds {
            Self::Command(words)
        } else {
            Self::Wrong
        }
    }
}

impl Serialize for Key {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Variable(name) => s.serialize_str(&format!("${name}")),
            Self::Command(words) => words.serialize(s),
            Self::Wrong => s.serialize_none(),
        }
    }
}

/// Takes any value: a wrong one makes its own row wrong, not the file.
impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match toml::Value::deserialize(d)? {
            toml::Value::String(s) => s.strip_prefix('$').map_or(Self::Wrong, Self::variable),
            toml::Value::Array(words) => words
                .into_iter()
                .map(|w| match w {
                    toml::Value::String(w) => Some(w),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
                .map_or(Self::Wrong, Self::command),
            _ => Self::Wrong,
        })
    }
}

impl Account {
    /// Its folder as a path of this computer; `None`: the usual one.
    #[must_use]
    pub fn path(&self) -> Option<PathBuf> {
        self.folder.as_deref().map(crate::node::expand_home)
    }
}

/// The agents Orrery knows and the folder each uses unless told otherwise, under the home. As
/// `orrery_skills::agents::AGENTS`, which this crate cannot read; its test compares them.
pub const AGENT_FOLDERS: [(&str, &str); 5] = [
    ("claude", ".claude"),
    ("codex", ".codex"),
    ("copilot", ".copilot"),
    ("pi", ".pi/agent"),
    ("gemini", ".gemini"),
];

/// What [`accounts`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accounts {
    /// The rows that hold, in the file's order.
    pub rows: Vec<Account>,
    /// The others, as written, with why and what to do.
    pub wrong: Vec<(Account, String)>,
}

/// The person's accounts. `usual` gives an agent's usual folder.
#[must_use]
pub fn accounts(usual: impl Fn(&str) -> Option<PathBuf>) -> Accounts {
    let now = in_force(None);
    accounts_of(&now.config, &now.unknown, usual)
}

/// [`accounts`] of a file already read ([`AdeConfig::parse_noting`]): what a writer checks its new row with, under the
/// file's lock.
#[must_use]
pub fn accounts_of(
    config: &AdeConfig,
    unknown: &[String],
    usual: impl Fn(&str) -> Option<PathBuf>,
) -> Accounts {
    let rows = &config.new_session.accounts;
    // Of every agent, with an account here or not. Known by its launcher first: the person may have moved it.
    let mut own: Vec<(&str, PathBuf)> = AGENT_FOLDERS
        .iter()
        .map(|(agent, folder)| {
            let known = usual(agent);
            let default = || crate::node::expand_home(&format!("~/{folder}"));
            (*agent, known.unwrap_or_else(default))
        })
        .collect();
    for r in rows {
        if !own.iter().any(|(agent, _)| *agent == r.agent) {
            own.extend(usual(&r.agent).map(|u| (r.agent.as_str(), u)));
        }
    }
    let mut out = Accounts::default();
    for (i, row) in rows.iter().enumerate() {
        let of_row = format!("new-session.accounts.{i}.");
        let slip = unknown.iter().find_map(|k| k.strip_prefix(&of_row)).map(|key| {
            format!("`{key}` is no key of an account: write `agent`, `name`, `folder` (or `usual`) and `key`, or remove it")
        });
        match slip
            .or_else(|| shape(rows, i))
            .or_else(|| place(row, &out.rows, &own))
        {
            None => out.rows.push(row.clone()),
            Some(why) => out.wrong.push((row.clone(), why)),
        }
    }
    out
}

/// What the file alone says is wrong with row `i`.
pub(crate) fn shape(rows: &[Account], i: usize) -> Option<String> {
    let row = &rows[i];
    let others = || {
        rows.iter()
            .enumerate()
            .filter(|(j, r)| *j != i && r.agent == row.agent)
            .map(|(_, r)| r)
    };
    if row.agent.trim().is_empty() {
        return Some(
            "it has no `agent`: write a launcher's id, like agent = \"claude\"".to_owned(),
        );
    }
    if plain_line(&row.name, ACCOUNT_NAME_MAX).as_ref() != Some(&row.name) {
        return Some(format!(
            "its `name` is one line of 1 to {ACCOUNT_NAME_MAX} characters, like name = \"Work\""
        ));
    }
    if row.folder.is_some() && row.name.trim().to_lowercase() == "usual" {
        return Some(
            "`Usual` is what the account you had before is called: give this one another name"
                .to_owned(),
        );
    }
    // Both of them: which one a session means is not for us to pick.
    if others().any(|r| r.name.to_lowercase() == row.name.to_lowercase()) {
        return Some(format!(
            "two accounts of `{}` are called `{}`: give one another name",
            row.agent, row.name
        ));
    }
    if row.key == Some(Key::Wrong) {
        return Some(
            "its `key` is neither a variable nor a command: write key = \"$WORK_KEY\" or key = [\"gh\", \"auth\", \"token\"]. The key itself never goes in this file"
                .to_owned(),
        );
    }
    let Some(folder) = &row.folder else {
        if row.key.is_some() {
            return Some(format!(
                "it has a `key` and no `folder`: write its folder, like folder = \"~/.{}-work\", or remove `key` from a row of the account you had before",
                row.agent
            ));
        }
        if !row.usual {
            return Some(format!(
                "it has no `folder`: write the one it had, like folder = \"~/.{}-work\", or usual = true for a name of the account you had before",
                row.agent
            ));
        }
        return others().any(|r| r.usual).then(|| {
            format!(
                "two rows with `usual = true` name the usual account of `{}`: keep one",
                row.agent
            )
        });
    };
    if row.usual {
        return Some("it has both `folder` and `usual = true`: keep one of them".to_owned());
    }
    if Os::NETWORK_PATHS && (folder.starts_with(r"\\") || folder.starts_with("//")) {
        return Some(format!(
            "folder = \"{folder}\" is on a share: write a folder of this computer, like folder = \"~/.{}-work\"",
            row.agent
        ));
    }
    let path = Path::new(folder);
    let whole = folder.starts_with("~/") || folder.starts_with("~\\") || path.is_absolute();
    let up = path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir));
    (!whole || up || folder.chars().any(char::is_control)).then(|| {
        format!(
            "folder = \"{folder}\" is not a whole path: start it with ~/ or write all of it, with no `..`, like folder = \"~/.{}-work\"",
            row.agent
        )
    })
}

/// Why `row`'s folder cannot be its own: it is, holds or is in an agent's usual one (`usual`, by agent), that of an account
/// `before` it, or Orrery's home.
fn place(row: &Account, before: &[Account], usual: &[(&str, PathBuf)]) -> Option<String> {
    let mine = real(&row.path()?);
    let meets = |other: &Path| {
        let other = real(other);
        mine.starts_with(&other) || other.starts_with(&mine)
    };
    let folder = row.folder.as_deref().unwrap_or_default();
    let whose = if let Some((agent, _)) = usual.iter().find(|(_, u)| meets(u)) {
        format!("the folder `{agent}` uses without an account")
    } else if crate::layer::user_dir().is_some_and(|d| meets(&d)) {
        "Orrery's own folder".to_owned()
    } else {
        let other = before
            .iter()
            .find(|r| r.path().is_some_and(|p| meets(&p)))?;
        format!("the folder of `{}` (`{}`)", other.name, other.agent)
    };
    Some(format!(
        "folder = \"{folder}\" is {whose}, or one inside or around it: an account needs a folder of its own"
    ))
}

/// `path` where its links lead, as far as it exists, in one case where the system folds it.
fn real(path: &Path) -> PathBuf {
    let found = Some(path)
        .filter(|p| !Os::on_a_share(p))
        .into_iter()
        .flat_map(Path::ancestors)
        .find_map(|a| {
            Some(
                dunce::canonicalize(a)
                    .ok()?
                    .join(path.strip_prefix(a).ok()?),
            )
        })
        .unwrap_or_else(|| path.to_path_buf());
    if Os::CASE_INSENSITIVE {
        PathBuf::from(found.to_string_lossy().to_lowercase())
    } else {
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home with the usual folder of `claude`, and the accounts of `rows` (`name`, `folder` in that home) read in it.
    fn read(home: &Path, rows: &[(&str, &str)]) -> Accounts {
        let text: String = rows
            .iter()
            .map(|(name, folder)| {
                format!(
                    "[[new-session.accounts]]\nagent = \"claude\"\nname = \"{name}\"\nfolder = '{}'\n",
                    home.join(folder).display()
                )
            })
            .collect();
        of(&text, home)
    }

    fn of(text: &str, home: &Path) -> Accounts {
        let (config, unknown) = AdeConfig::parse_noting(text, "t").unwrap();
        accounts_of(&config, &unknown, |agent| {
            (agent == "claude").then(|| home.join(".claude"))
        })
    }

    fn home() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join(".claude")).unwrap();
        home
    }

    fn names(a: &Accounts) -> Vec<&str> {
        a.rows.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn an_account_on_the_usual_folder_is_refused() {
        let home = home();
        let mut same = vec![".claude", ".claude/", ".claude/work", ""];
        if Os::CASE_INSENSITIVE {
            same.push(".CLAUDE");
        }
        for folder in same {
            let got = read(home.path(), &[("Work", folder)]);
            assert!(got.rows.is_empty(), "{folder}");
            assert!(got.wrong[0].1.contains("without an account"), "{got:?}");
        }
        assert_eq!(
            names(&read(home.path(), &[("Work", ".claude-work")])),
            ["Work"]
        );
    }

    /// The usual folder under another name is still the usual one.
    #[cfg(unix)]
    #[test]
    fn an_account_on_a_link_to_the_usual_folder_is_refused() {
        let home = home();
        std::os::unix::fs::symlink(home.path().join(".claude"), home.path().join("work")).unwrap();
        assert!(read(home.path(), &[("Work", "work")]).rows.is_empty());
    }

    /// The app shows the usual account with no row as "Usual": the two would look the same.
    #[test]
    fn an_added_account_is_not_called_usual() {
        let home = home();
        for name in ["Usual", "uSUAL"] {
            let got = read(home.path(), &[(name, "w")]);
            assert!(got.rows.is_empty(), "{name}");
            assert!(got.wrong[0].1.contains("another name"), "{got:?}");
        }
        // The usual one itself may say so.
        let own = "[[new-session.accounts]]\nagent = \"claude\"\nname = \"Usual\"\nusual = true\n";
        assert_eq!(names(&of(own, home.path())), ["Usual"]);
    }

    #[test]
    fn two_accounts_in_one_folder_are_refused() {
        let home = home();
        let got = read(home.path(), &[("Work", "w"), ("Client", "w")]);
        assert_eq!(names(&got), ["Work"]);
        assert!(got.wrong[0].1.contains("the folder of `Work`"), "{got:?}");
        // Another agent's account neither: pi and Codex would share an `auth.json`.
        let both = format!(
            "[[new-session.accounts]]\nagent = \"claude\"\nname = \"Work\"\nfolder = '{0}'\n[[new-session.accounts]]\nagent = \"codex\"\nname = \"Work\"\nfolder = '{0}'\n",
            home.path().join("w").display()
        );
        let got = of(&both, home.path());
        assert_eq!((got.rows.len(), got.rows[0].agent.as_str()), (1, "claude"));
        assert!(got.wrong[0].1.contains("`Work` (`claude`)"), "{got:?}");
    }

    /// Of an agent with no account here, too.
    #[test]
    fn another_agents_usual_folder_is_refused() {
        let home = home();
        for folder in ["~/.codex", "~/.codex/pi", "~/.pi"] {
            let row = format!(
                "[[new-session.accounts]]\nagent = \"pi\"\nname = \"Work\"\nfolder = \"{folder}\"\n"
            );
            let got = of(&row, home.path());
            assert!(got.rows.is_empty(), "{folder}");
            assert!(got.wrong[0].1.contains("without an account"), "{got:?}");
        }
    }

    /// `\\localhost\C$\…` is a folder of this computer under a name that hides which, and one that is away makes who asks wait.
    #[cfg(windows)]
    #[test]
    fn a_folder_on_a_share_is_refused_at_once() {
        let home = home();
        for folder in [
            r"\\localhost\C$\Users\me\.claude",
            r"\\away.invalid\s\w",
            "//away.invalid/s/w",
        ] {
            let row = format!(
                "[[new-session.accounts]]\nagent = \"claude\"\nname = \"Work\"\nfolder = '{folder}'\n"
            );
            let asked = std::time::Instant::now();
            let got = of(&row, home.path());
            assert!(got.wrong[0].1.contains("on a share"), "{got:?}");
            assert!(
                asked.elapsed() < std::time::Duration::from_secs(1),
                "{folder}"
            );
        }
    }

    #[test]
    fn a_folder_inside_anothers_is_refused() {
        let home = home();
        for (first, second) in [("w", "w/in"), ("w/in", "w")] {
            let got = read(home.path(), &[("Work", first), ("Client", second)]);
            assert_eq!(names(&got), ["Work"], "{second}");
        }
        assert_eq!(
            read(home.path(), &[("Work", "w"), ("Client", "w2")])
                .rows
                .len(),
            2
        );
        let ours = crate::layer::user_dir().unwrap().join("claude-work");
        let got = read(home.path(), &[("Work", ours.to_str().unwrap())]);
        assert!(got.wrong[0].1.contains("Orrery's own folder"), "{got:?}");
    }

    #[test]
    fn a_wrong_account_is_named_and_the_others_stay() {
        let home = home();
        let good = format!(
            "[[new-session.accounts]]\nagent = \"claude\"\nname = \"Good\"\nfolder = '{}'\n",
            home.path().join("good").display()
        );
        for (row, says) in [
            (
                "agent = \"claude\"\nname = \"Work\"\nfoldr = \"~/w\"",
                "`foldr`",
            ),
            ("agent = \"claude\"\nfolder = \"~/w\"", "`name`"),
            ("name = \"Work\"\nfolder = \"~/w\"", "`agent`"),
            ("agent = \"claude\"\nname = \"Work\"", "no `folder`"),
            (
                "agent = \"claude\"\nname = \"Work\"\nfolder = \"~/w\"\nusual = true",
                "both",
            ),
            (
                "agent = \"claude\"\nname = \" Work\"\nfolder = \"~/w\"",
                "`name`",
            ),
            (
                "agent = \"claude\"\nname = \"Wo\\u202Erk\"\nfolder = \"~/w\"",
                "`name`",
            ),
            (
                "agent = \"claude\"\nname = \"Work\"\nfolder = \"w\"",
                "whole path",
            ),
            (
                "agent = \"claude\"\nname = \"Work\"\nfolder = \"~/w/../.claude\"",
                "whole path",
            ),
            (
                "agent = \"claude\"\nname = \"Work\"\nfolder = \"\"",
                "whole path",
            ),
        ] {
            let text = format!("[[new-session.accounts]]\n{row}\n{good}");
            let got = of(&text, home.path());
            assert_eq!(names(&got), ["Good"], "{row}");
            assert!(got.wrong[0].1.contains(says), "{row}: {got:?}");
            // The app's notice names it too.
            let notes = AdeConfig::parse_noting(&text, "t").unwrap().1;
            assert!(
                notes.len() == 1 && notes[0].starts_with("new-session.accounts.0"),
                "{row}: {notes:?}"
            );
        }
        // Which of the two a session means is not guessed.
        let twins = read(home.path(), &[("Work", "a"), ("WORK", "b"), ("Other", "c")]);
        assert_eq!(names(&twins), ["Other"]);
    }

    /// A row called Work with these lines, and Good beside it.
    fn with_good(home: &Path, lines: &str) -> Accounts {
        of(
            &format!(
                "[[new-session.accounts]]\nagent = \"gemini\"\nname = \"Work\"\n{lines}\n[[new-session.accounts]]\nagent = \"claude\"\nname = \"Good\"\nfolder = '{}'\n",
                home.join("good").display()
            ),
            home,
        )
    }

    #[test]
    fn a_key_is_a_variable_or_a_command() {
        let home = home();
        let row = |key: &str| {
            let folder = home.path().join("w");
            with_good(
                home.path(),
                &format!("folder = '{}'\nkey = {key}", folder.display()),
            )
        };
        let words = ["gh", "auth", "token"].map(str::to_owned).to_vec();
        for (key, reads) in [
            ("\"$WORK_KEY\"", Key::Variable("WORK_KEY".to_owned())),
            ("[\"gh\", \"auth\", \"token\"]", Key::Command(words)),
        ] {
            let got = row(key);
            assert_eq!(names(&got), ["Work", "Good"], "{got:?}");
            assert_eq!(got.rows[0].key, Some(reads));
            let text = toml::to_string(&got.rows[0]).unwrap();
            assert_eq!(toml::from_str::<Account>(&text).unwrap(), got.rows[0]);
            let written: toml::Table = toml::from_str(&text).unwrap();
            let asked: toml::Table = toml::from_str(&format!("key = {key}")).unwrap();
            assert_eq!(written["key"], asked["key"]);
        }
        for key in [
            "\"planted-secret\"",
            "\"$\"",
            "\"$1Aplanted\"",
            "\"$PATH\"",
            "[]",
            "[\" \", \"planted\"]",
            "[\"gh\", 7]",
            "7",
            "{ planted = \"planted\" }",
            "[\"gh\", \"planted\\u0000\"]",
        ] {
            let got = row(key);
            assert_eq!(names(&got), ["Good"], "{key}");
            assert!(got.wrong[0].1.contains("its `key`"), "{key}: {got:?}");
            assert!(!format!("{got:?}").contains("planted"), "{key}: {got:?}");
            let shown = serde_json::to_value(&got.wrong[0].0).unwrap();
            assert!(shown["key"].is_null(), "{shown}");
        }
    }

    #[test]
    fn a_typed_line_is_a_variable_or_a_command() {
        assert_eq!(
            Key::typed(" $WORK_KEY "),
            Key::Variable("WORK_KEY".to_owned())
        );
        let words = ["gh", "auth", "token", "--user", "me"];
        assert_eq!(
            Key::typed("gh auth token --user me"),
            Key::Command(words.map(str::to_owned).to_vec())
        );
        for line in ["", "  ", "$", "$1A", "$A b", "$ORRERY_X"] {
            assert_eq!(Key::typed(line), Key::Wrong, "{line}");
        }
    }

    #[test]
    fn a_key_goes_with_a_folder() {
        let home = home();
        for lines in ["usual = true\nkey = \"$WORK_KEY\"", "key = \"$WORK_KEY\""] {
            let got = with_good(home.path(), lines);
            assert_eq!(names(&got), ["Good"], "{lines}");
            assert!(got.wrong[0].1.contains("no `folder`"), "{got:?}");
        }
    }

    #[test]
    fn a_row_of_the_usual_account_says_so() {
        let home = home();
        let row = |name: &str| {
            format!(
                "[[new-session.accounts]]\nagent = \"claude\"\nname = \"{name}\"\nusual = true\n"
            )
        };
        let got = of(&row("Personal"), home.path());
        assert_eq!((names(&got), got.rows[0].path()), (vec!["Personal"], None));
        let two = of(&(row("Personal") + &row("Mine")), home.path());
        assert!(two.rows.is_empty() && two.wrong.len() == 2, "{two:?}");
    }
}
