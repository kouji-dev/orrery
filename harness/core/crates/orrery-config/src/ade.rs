//! `config-ade.toml`: the desktop app's own setup (decision 0146 §2), beside
//! `config.toml` and under the same rules (decision 0003).
//!
//! `~/.orrery/config-ade.toml` is the person's, `<workspace>/.orrery/config-ade.toml`
//! a workspace's; the workspace file wins key by key, as `config.toml` layers do.
//! The harness's loader never reads this file, and the desktop app never writes
//! `config.toml`.
//!
//! ```toml
//! [layout]
//! right = ["changes:panel"]   # <extension>:<surface>, in order
//! left  = []
//! below = []
//! rail  = "icons"             # the desktop's rail: "full" (the default) or "icons"
//! mode  = "agent"             # the desktop's mode at start: "ide" (the default) or "agent"
//! motion = "off"              # the desktop's motion: "system" (the default: reduce-motion), "on" or "off"
//!
//! sidebar-top = ["backlog:list"]    # the desktop's sidebar, over the folders (the terminal: left)
//! sidebar-bottom = []
//! folded = ["backlog:list"]   # sidebar sections shown as their header only
//!
//! [layout.size]
//! right = 39                  # columns
//!
//! [layout.height]
//! "backlog:list" = "30%"      # a sidebar section's height: a share of the sidebar, or "240px"
//!
//! [layout.open]               # how a kind of file opens in the desktop app, by its ending
//! csv = "tables:table"        # a viewer as "<extension>:<pane>", or "text"
//!
//! [keys]
//! leader = "ctrl+space"
//! preset = "vscode"             # or "intellij", "mac" (VS Code's with ⌘); "orrery" (the default): the leader only
//! terminal = ["back"]           # commands whose chord a terminal keeps while it has the keys (unset: ["close", "sidebar"]; [] = none)
//!
//! [keys.bind]                   # the desktop app's direct chords, over the preset's
//! goto = "ctrl+p"
//! sidebar = ""                  # no chord, even the preset's
//!
//! [look]
//! theme = "light"               # or "dark" (the default), "system"
//!
//! [machines.box]
//! ssh = "me@box"
//!
//! [notifications]
//! needs-you = true              # the default
//! done = true                   # the default
//! when = "unfocused"            # or "always", "never"
//! sound = true                  # the default; false: silent
//! cue = "system"                # the default: the toast's own sound; or "ping", "chime", "pop", "glass", "submarine"
//! volume = 70                   # the default; 0 to 100, Orrery's cues only
//!
//! [log]
//! trace = false                 # the default; true: every event to and from the window in logs/desktop.log
//!
//! # Where Send feedback posts (decisions 0170, 0171); unset: Web3Forms, to the maintainer, once a key is set
//! [feedback]
//! url = ""                      # off: the mail app opens instead
//! key = "<Web3Forms access key>" # sent as access_key; with the default url and no key, the mail app opens
//!
//! [migration]
//! old-ade = "imported"          # or "skipped" (decision 0159)
//! cmux = "imported"             # or "skipped": the import from cmux (decision 0176)
//!
//! [[projects]]
//! name = "shop"
//! path = "/home/me/shop"
//!
//! [[agents]]
//! name = "checkout-fix"         # unique
//! project = "shop"              # a [[projects]] name; optional
//! launcher = "claude"
//! folder = "/home/me/worktrees/checkout-fix"
//! branch = "feat/checkout-fix"  # optional, shown only
//! session = "0b6c..."           # optional, resumed through the launcher's `resume`
//!
//! # The desktop's sessions in folders (decision 0164)
//! [terminal]
//! shell = "pwsh"                # a [[shells]] name; unset: the system's shell
//! copy-on-select = false        # the desktop: a selection let go is copied at once (unset: true)
//!
//! [[shells]]
//! name = "pwsh"                 # unique
//! command = "pwsh.exe"
//! args = ["-NoLogo"]            # optional
//!
//! [[folders]]
//! name = "payments"             # unique; the file's order is the rail's
//! pinned = true                 # optional: open in every start, first in the top bar; not closed or deleted
//! ask = false                   # optional: your agent writes no line for it nor for its sessions
//! account = { claude = "Work" } # optional: the account New session starts on here, for each agent; your file only
//! view = "browser:page"         # written by the app: an extension's pane fills this folder, which holds no session
//!
//! [[sessions]]
//! name = "stripe-retry"         # unique; the file's order is the rail's
//! folder = "payments"           # optional: a [[folders]] name
//! dir = "C:/code/payments"      # optional: unset is the home folder
//! branch = "agent/stripe-retry" # optional
//! run = "claude"                # optional: a launcher's id; unset is a shell
//! account = "Work"              # optional: one of your accounts of `run`; unset is its usual one
//! shell = "pwsh"                # optional: a [[shells]] name; unset is [terminal] shell
//! session = "..."               # optional: the CLI's session id
//! machine = "box"               # optional: unset is this computer
//!
//! [welcome]
//! sessions = true               # the one-time import from [[projects]]/[[agents]] ran
//!
//! # What the desktop has open (decision 0167), written as it changes
//! [[tabs]]
//! name = "payments"             # optional: a group's name
//! split = "row"                 # optional: "row" | "column", with two or three panes
//! panes = ["stripe-retry", "api server"]  # [[sessions]] names, 1 to 3
//! shown = true                  # optional: the tab in front (one per folder)
//!
//! [[tabs]]
//! file = "C:/code/payments/src/retry.ts"  # a file's tab: no panes
//! from = "stripe-retry"         # optional: the session it was opened from
//!
//! # What the desktop's New session starts on; unset: a shell, no branch proposed, {repo}-worktrees
//! [new-session]
//! run = "claude"                # a launcher's id or a [[shells]] name; one not there: the default shell
//! branch = "agent/{name}"       # proposed for a new branch; {name}: the session's name, slugged
//! worktrees = "{repo}-worktrees"  # a new worktree goes in <this>/<branch>; {repo}: the repository's folder; ~ allowed
//!
//! # Your accounts of an agent beside its usual one. Your file only
//! [[new-session.accounts]]
//! agent = "claude"              # a launcher's id
//! name = "Work"                 # 1 to 32 characters, one of a kind for the agent
//! folder = "~/.claude-work"     # its own folder; or `usual = true`: a name of the usual account
//!
//! [[new-session.accounts]]      # an agent whose sign-in does not move with its folder
//! agent = "copilot"
//! name = "Work"
//! folder = "~/.copilot-work"
//! key = ["gh", "auth", "token"] # a command that prints its key, run without a shell; or "$NAME" of a variable
//!
//! # The questions the app asks one of your agents (decision 0213). Your file only, and nothing is asked without `agent`
//! [new-session.ask]
//! on = true                     # the default; false: nothing is asked
//! agent = "claude"              # a launcher's id: naming it is the yes
//! timeout = 60                  # the default; seconds, 5 to 300
//! lines = "finish"              # the default: a session's line is written when its agent finishes or asks; "start", "never"
//!
//! [new-session.ask.simple]      # each key optional; unset: `agent` above and what its launcher proposes
//! agent = "claude"
//! model = "haiku"
//! effort = "low"
//!
//! [new-session.ask.intelligent]
//! model = "opus"
//! ```
//!
//! # Limits
//!
//! - Only the user and workspace layers: no managed layer, no profiles.
//! - An unknown key is ignored and named ([`AdeConfig::parse_noting`]): a newer version may have written it, and a
//!   typo must not keep the app closed (decision 0200). A wrong value still fails.
//! - [`set`] keeps the file's comments and order, and refuses a value that
//!   would make the file invalid; two writers at once are serialised by
//!   [`crate::atomic::locked`].
//! - `[[projects]]` and `[[agents]]` are not merged across layers: the closer
//!   file's list, when it has one, replaces the farther one's.
//! - A project's or agent's name is unique in its file; an agent's `project`
//!   is not checked against the projects (a view shows it without one).
//! - `[[shells]]`, `[[folders]]` and `[[sessions]]` are not merged across layers
//!   either. A session's `folder` and `shell`, and `[terminal] shell`, must name
//!   one in the same file: a workspace file cannot name the person's shell.
//! - `[[tabs]]` is not merged either. A pane naming no session is not an error: [`AdeConfig::open_tabs`] drops it
//!   (and a tab left with none) with a warning, so a session deleted elsewhere never stops a start.
//! - `[new-session] run` is not checked against the launchers (the file does not know them): only that it is not
//!   empty. `worktrees` must be a whole path once `{repo}` and `~` are put in: a relative one is refused.
//!   `model` and `effort` are not checked either: the launcher `run` names lists what it takes.
//! - A wrong value or a key no one knows in `[new-session.ask]` does not fail the file: it may be a no with a slip in
//!   it, so the whole table reads as `on = false`, with a note that says why. Read it with [`asking`], never from
//!   [`in_force`] of a workspace. `[[folders]] ask` with a wrong value fails the file, as every other key.
//! - A wrong row of `[[new-session.accounts]]` does not fail the file: it is left out, with a note. Read them with
//!   [`accounts`]. Whether a session's or a folder's `account` is one of them is the app's to check, at each start, and
//!   whether its agent wants a `key`.
//! - `[[folders]] view` that is no `"<extension>:<pane>"` is noted, and the folder is an ordinary one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use crate::accounts::{AGENT_FOLDERS, Account, Accounts, Key, accounts, accounts_of};
pub use crate::kept::{InForce, Trouble, in_force, keep, put_back, text_in_force};

/// The file's name, in `~/.orrery/` and `<workspace>/.orrery/`.
pub const FILE: &str = "config-ade.toml";

/// The leader key when `[keys] leader` is unset (decision 0146 §3).
pub const DEFAULT_LEADER: &str = "ctrl+space";

/// What the file holds. Every field is optional so two layers can be merged
/// key by key ([`AdeConfig::over`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdeConfig {
    /// `[layout]`: which views fill the blocks beside a tab.
    #[serde(default)]
    pub layout: Layout,
    /// `[keys]`.
    #[serde(default)]
    pub keys: Keys,
    /// `[look]`: the desktop app's theme. The terminal ADE ignores it.
    #[serde(default)]
    pub look: Look,
    /// `[welcome]`: what the desktop app has shown once (the first screen, the notes of a version).
    #[serde(default)]
    pub welcome: Welcome,
    /// `[machines.<name>]`: other computers, reached over SSH.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub machines: BTreeMap<String, Machine>,
    /// `[migration]`: what the person said to bringing over the old ADE.
    #[serde(default)]
    pub migration: Migration,
    /// `[updates]`: how the desktop app updates itself (decision 0163 §5). The terminal ADE ignores it.
    #[serde(default)]
    pub updates: Updates,
    /// `[notifications]`: when the desktop app shows a system notification about an agent.
    #[serde(default)]
    pub notifications: Notifications,
    /// `[log]`: what the desktop's log file (`logs/desktop.log`) holds besides failures.
    #[serde(default)]
    pub log: Log,
    /// `[feedback]`: where the desktop's Send feedback goes (decision 0170). The terminal ADE ignores it.
    #[serde(default)]
    pub feedback: Feedback,
    /// `[[projects]]`: saved projects (decision 0159 §4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<Project>,
    /// `[[agents]]`: saved agents (decision 0159 §4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<SavedAgent>,
    /// `[terminal]`: the desktop's default shell (decision 0164 §5).
    #[serde(default)]
    pub terminal: Terminal,
    /// `[[shells]]`: the shells a session can run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shells: Vec<ShellDecl>,
    /// `[[folders]]`: the desktop rail's groups of sessions, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
    /// `[[sessions]]`: the desktop's terminals, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<Session>,
    /// `[[tabs]]`: what the desktop has open, in the top bar's order (decision 0167).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<DeskTab>,
    /// `[new-session]`: what the desktop's New session dialog starts on.
    #[serde(default, rename = "new-session")]
    pub new_session: NewSession,
}

/// `[new-session]`: every key optional; unset is the dialog's own default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewSession {
    /// A launcher's id or a `[[shells]]` name: what Run starts picked on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// A new branch's proposed name; `{name}` is the session's name, slugged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Where a new worktree goes (`<this>/<branch>`); `{repo}` is the repository's folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktrees: Option<String>,
    /// The model New session starts picked on, for the launcher `run` names; one it does not list: its own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The effort New session starts picked on, for the launcher `run` names; one it does not list: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// `[new-session.ask]`: the questions the app asks one of the person's agents. Read it with [`asking`].
    #[serde(
        default,
        deserialize_with = "read_ask",
        skip_serializing_if = "AgentAsk::is_unset"
    )]
    pub ask: AgentAsk,
    /// `[[new-session.accounts]]`, as written. Read them with [`accounts`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<Account>,
}

/// `[new-session.ask]` (decision 0213).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentAsk {
    /// `false`: nothing is asked; on when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    /// The launcher that answers, by its id: the person's yes. Unset: nothing is asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Seconds a question may take, in [`ASK_TIMEOUT`]; [`DEFAULT_ASK_TIMEOUT`] when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u16>,
    /// When a session's line is written; `finish` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<AskLines>,
    /// `[new-session.ask.simple]`.
    #[serde(default)]
    pub simple: AskTier,
    /// `[new-session.ask.intelligent]`.
    #[serde(default)]
    pub intelligent: AskTier,
    /// Why the table reads as off when the file has a slip in it: not a key.
    #[serde(skip)]
    pub wrong: Option<String>,
}

impl AgentAsk {
    fn is_unset(&self) -> bool {
        *self == Self::default()
    }
}

/// `[new-session.ask.simple]` and `[new-session.ask.intelligent]`: who answers that kind of work.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskTier {
    /// A launcher's id; the table's `agent` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// One of its models; what the launcher proposes when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// One of its efforts; what the launcher proposes when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// `[new-session.ask] lines`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AskLines {
    /// When an agent finishes, or asks with no words of its own.
    #[default]
    Finish,
    /// When a session's first prompt is sent.
    Start,
    /// Only from the menu.
    Never,
}

/// What `[new-session.ask] timeout` takes, in seconds.
pub const ASK_TIMEOUT: std::ops::RangeInclusive<u16> = 5..=300;

/// `[new-session.ask] timeout` when unset.
pub const DEFAULT_ASK_TIMEOUT: u16 = 60;

/// `[new-session.ask]` as written, or off with why: a slip here may be a no.
fn read_ask<'de, D: serde::Deserializer<'de>>(d: D) -> Result<AgentAsk, D::Error> {
    let mut unknown = Vec::new();
    let read = serde_ignored::deserialize(toml::Value::deserialize(d)?, |key| {
        unknown.push(key.to_string());
    });
    let wrong = match &read {
        Err(e) => Some(e.to_string().trim().replace('\n', " ")),
        Ok(a) => match unknown.first() {
            Some(k) => Some(format!("`{k}` is no key of it")),
            None => AgentAsk::problem(a),
        },
    };
    Ok(match wrong {
        None => read.unwrap_or_default(),
        Some(why) => AgentAsk {
            on: Some(false),
            wrong: Some(format!(
                "{why}: nothing is asked until you fix or remove it"
            )),
            ..read.unwrap_or_default()
        },
    })
}

impl AgentAsk {
    /// A value of the right type that does not hold.
    fn problem(&self) -> Option<String> {
        if let Some(t) = self.timeout.filter(|t| !ASK_TIMEOUT.contains(t)) {
            return Some(format!(
                "timeout = {t}: write seconds from {} to {}",
                ASK_TIMEOUT.start(),
                ASK_TIMEOUT.end()
            ));
        }
        let (s, i) = (&self.simple, &self.intelligent);
        [
            ("agent", &self.agent),
            ("simple.agent", &s.agent),
            ("simple.model", &s.model),
            ("simple.effort", &s.effort),
            ("intelligent.agent", &i.agent),
            ("intelligent.model", &i.model),
            ("intelligent.effort", &i.effort),
        ]
        .into_iter()
        .find(|(_, v)| v.as_deref().is_some_and(|v| v.trim().is_empty()))
        .map(|(key, _)| format!("{key} is empty"))
    }
}

/// `[new-session.ask]` of the person's own file, the one door to it: `None` when nothing may be asked, as the table says
/// no, the file does not read, or a key no one knows may be that no. A repository's file has no say. With no `agent` in
/// the answer nobody said yes yet.
#[must_use]
pub fn asking() -> Option<AgentAsk> {
    may_ask(in_force(None))
}

fn may_ask(now: InForce) -> Option<AgentAsk> {
    let ask = &now.config.new_session.ask;
    let off = now.trouble.is_some() || now.slip("ask", &["on"]).is_some() || ask.on == Some(false);
    (!off).then_some(now.config.new_session.ask)
}

/// Why `name` cannot be a git branch (`check-ref-format`'s common rules), or `None`.
#[must_use]
pub fn branch_problem(name: &str) -> Option<&'static str> {
    let n = name.trim();
    if n.is_empty() || n == "@" || n == "HEAD" {
        return Some("is no branch name");
    }
    if n.chars()
        .any(|c| c.is_whitespace() || c.is_control() || "~^:?*[\\".contains(c))
    {
        return Some("has a space or one of ~ ^ : ? * [ \\");
    }
    if n.contains("..") || n.contains("//") || n.contains("@{") {
        return Some("has `..`, `//` or `@{`");
    }
    if n.starts_with(['-', '/'])
        || n.ends_with(['/', '.'])
        || n.ends_with(".lock")
        || n.split('/').any(|p| p.starts_with('.'))
    {
        return Some(
            "starts with - or /, ends with /, . or .lock, or has a part starting with a dot",
        );
    }
    None
}

/// `[[tabs]]`: a tab of the desktop's top bar: one pane, a group of two or three, or a file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeskTab {
    /// A group's name; unset: "first +N".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// How a group's panes stand; ignored with one pane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Split>,
    /// `[[sessions]]` names, 1 to 3; none for a file's tab.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panes: Vec<String>,
    /// The tab in front of its folder (one per folder is sent).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shown: bool,
    /// The `[[folders]]` name the tab belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// A file's tab: its path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The session a file was opened from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// A view's tab (a view placed `tab`): its key, `"<ext>:<view>"`; no panes and no file then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    /// `[tabs.items] "<kind>" = [ids]`: the items each extension pane of this tab holds (decision 0184 §8). The kind must
    /// be the kind of a pane in `panes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<BTreeMap<String, Vec<String>>>,
    /// `[tabs.item] "<kind>" = "<id>"`: the item shown in that pane; it must be one of its `items`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<BTreeMap<String, String>>,
}

/// The kind of an extension pane (decision 0184 §8): `"<ext>:<pane>"`, or `"<ext>:<pane> <state>"` where the state is
/// free text. `None` for a session name, an address (`http(s)://`, `file:///`) or anything else.
#[must_use]
pub fn pane_kind(s: &str) -> Option<&str> {
    if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("file:///") {
        return None;
    }
    let token = s.split(' ').next()?;
    let (ext, pane) = token.split_once(':')?;
    let id = |p: &str| {
        p.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    (id(ext) && id(pane)).then_some(token)
}

/// The entries of `[tabs.items]` or `[tabs.item]` whose kind is still shown; `None` when none is left.
fn kept_entries<V: Clone>(
    m: &Option<BTreeMap<String, V>>,
    kinds: &std::collections::BTreeSet<&str>,
) -> Option<BTreeMap<String, V>> {
    m.as_ref()
        .map(|m| {
            m.iter()
                .filter(|(k, _)| kinds.contains(k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<BTreeMap<_, _>>()
        })
        .filter(|m| !m.is_empty())
}

/// `[[tabs]] split`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Split {
    /// Side by side.
    Row,
    /// One above the other.
    Column,
}

/// `[terminal]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terminal {
    /// A `[[shells]]` name; the system's shell when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// The desktop: a terminal's selection is copied when it is let go. On when unset.
    #[serde(
        default,
        rename = "copy-on-select",
        skip_serializing_if = "Option::is_none"
    )]
    pub copy_on_select: Option<bool>,
}

/// `[[shells]]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellDecl {
    /// Unique in the file.
    pub name: String,
    /// The program: `pwsh.exe`.
    pub command: String,
    /// Its arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

/// `[[folders]]`: a name and a place in the rail, no directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    /// Unique in the file.
    pub name: String,
    /// `true`: the folder has a tab in the top bar; unset: closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<bool>,
    /// The folder in front, on one folder at most.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shown: bool,
    /// The person keeps it open and first in the top bar: closing and deleting it are refused.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// The person's line under the folder's name; the app cleans and cuts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// `false`: the person's agent writes no line for this folder nor for its sessions (decision 0213).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<bool>,
    /// As the app wrote it: the pane that fills this folder. Read it with [`Folder::place`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    /// The account New session starts on here, by its agent: `{ claude = "Work" }`; the usual one when unset.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub account: BTreeMap<String, String>,
}

impl Folder {
    /// The kind of the extension's pane that fills this folder (decision 0215); `None`: a folder of sessions.
    #[must_use]
    pub fn place(&self) -> Option<&str> {
        let view = self.view.as_deref()?;
        (pane_kind(view) == Some(view)).then_some(view)
    }
}

/// `[[sessions]]`: a terminal the person keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// Unique in the file; its terminal's name.
    pub name: String,
    /// What stays through a rename: the app writes one when unset, and replaces a second row's copy or one that is
    /// not 1 to 32 of `a-z 0-9 -` (`n-` is for the ids it derives).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// A `[[folders]]` name; none: listed first, in no folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Where it starts; the home folder when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// Shown; the worktree helper sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// A launcher's id: an agent runs in it. A shell when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// One of the person's [`accounts`] of `run`, by name; the usual one when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// A `[[shells]]` name; `[terminal] shell` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// The agent CLI's session id, resumed through its launcher.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// A `[machines.<name>]`; this computer when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// `true`: Orrery made `dir` as a git worktree on `branch` for this session, so deleting the session may remove
    /// the worktree and delete the branch (never forced). Needs `dir` and `branch`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub worktree: bool,
}

/// `[migration]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Migration {
    /// `old-ade`: unset until the person answers; then never asked again.
    #[serde(default, rename = "old-ade", skip_serializing_if = "Option::is_none")]
    pub old_ade: Option<OldAde>,
    /// `cmux`: the same answer, for the import from cmux (decision 0176).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmux: Option<OldAde>,
}

/// `[migration] old-ade`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OldAde {
    /// Brought over.
    Imported,
    /// The person said not now.
    Skipped,
}

impl OldAde {
    /// The file's word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            OldAde::Imported => "imported",
            OldAde::Skipped => "skipped",
        }
    }
}

/// `[[projects]]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Unique in the file.
    pub name: String,
    /// Its folder.
    pub path: String,
}

/// `[[agents]]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAgent {
    /// Unique in the file.
    pub name: String,
    /// A `[[projects]]` name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// A launcher's id: `claude`.
    pub launcher: String,
    /// The folder it runs in.
    pub folder: String,
    /// Shown, not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The CLI's session id, resumed through the launcher's `resume`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// `[layout]`: each block's views, as `"<extension>:<surface>"`, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    /// Left of the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Vec<String>>,
    /// Right of the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<Vec<String>>,
    /// Under the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<Vec<String>>,
    /// Views the person hid in layout mode: drawn nowhere until shown again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<Vec<String>>,
    /// Sections at the top of the desktop's sidebar, over the folders (decision 0191); `left` where there is none.
    #[serde(
        default,
        rename = "sidebar-top",
        skip_serializing_if = "Option::is_none"
    )]
    pub sidebar_top: Option<Vec<String>>,
    /// Sections at the bottom of the desktop's sidebar, under the folders (decision 0191).
    #[serde(
        default,
        rename = "sidebar-bottom",
        skip_serializing_if = "Option::is_none"
    )]
    pub sidebar_bottom: Option<Vec<String>>,
    /// Sidebar sections the person folded: their header only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded: Option<Vec<String>>,
    /// `[layout.height]`: a sidebar section's height over its view's own, `"30%"` or `"240px"`. The app checks the
    /// values (it knows a view's heights); this file checks the keys.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub height: BTreeMap<String, String>,
    /// `[layout.lines]`: the person's line for a session, by its `id`. The app reads the person's file only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lines: BTreeMap<String, String>,
    /// `[layout.open]`: a file ending -> `"text"` or a viewer `"<extension>:<pane>"` (decision 0212). A name that is
    /// no viewer is kept: the app says so and shows text. The app reads the person's file only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub open: BTreeMap<String, String>,
    /// The desktop's rail: its rows, or only its icons; `full` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rail: Option<Rail>,
    /// The desktop's mode at start: `ide` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    /// The desktop's motion (the rail's slide, the working mark's turn): `system` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
    /// `[layout.size]`: each block's size in columns (rows for `below`).
    #[serde(default)]
    pub size: Size,
}

/// `[layout] rail`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rail {
    /// Each session a row, folders that open in place.
    #[default]
    Full,
    /// 48 points wide: the root items' icons, a folder's sessions in a popover.
    Icons,
}

/// `[layout] mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The sessions as tabs in the top bar, the panes docked.
    #[default]
    Ide,
    /// One session, large.
    Agent,
}

/// `[layout] motion`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    /// The computer's reduce-motion setting decides.
    #[default]
    System,
    /// Always moves.
    On,
    /// Never moves: every change lands at once.
    Off,
}

/// `[layout.size]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    /// The left block's columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<u16>,
    /// The right block's columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<u16>,
    /// The bottom block's rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<u16>,
}

/// `[keys]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    /// The one leader key; [`DEFAULT_LEADER`] when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
    /// The desktop app's direct chords: `orrery` (leader only) when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<KeyPreset>,
    /// `[keys.bind]`: command -> chord, over the preset's; `""` takes the preset's chord away.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bind: BTreeMap<String, String>,
    /// The commands whose chord is left to the program while a terminal has the keys. Unset: `close` only (the
    /// desktop's `TERMINAL_DEFAULT`, so a shell keeps ctrl+w); a list, `[]` included, replaces that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<Vec<String>>,
}

/// `[keys] preset`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyPreset {
    /// The leader only.
    #[default]
    Orrery,
    /// VS Code's chords.
    Vscode,
    /// IntelliJ's chords.
    Intellij,
    /// VS Code's chords for macOS: ⌘ where VS Code has ctrl (Settings offers it on macOS only).
    Mac,
}

/// The shell's commands a chord can run (`[keys.bind]`'s keys).
pub const KEY_COMMANDS: &[&str] = &[
    "new-agent",
    "close",
    "goto",
    "commands",
    "keys",
    "settings",
    "extensions",
    "machines",
    "terminal",
    "terminal-new",
    "terminal-split",
    "next-tab",
    "previous-tab",
    "tab-1",
    "tab-2",
    "tab-3",
    "tab-4",
    "tab-5",
    "tab-6",
    "tab-7",
    "tab-8",
    "tab-9",
    "sidebar",
    "mode",
    "quit",
    "pane-left",
    "pane-right",
    "pane-up",
    "pane-down",
    "commit",
    "push",
    "graph",
    "performance",
    "split",
    "find",
    "next-waiting",
    "back",
    "forward",
    "next-folder",
    "previous-folder",
    "pin-folder",
];

/// Named keys a chord may end with, besides one character and `f1`-`f24`.
const NAMED_KEYS: &[&str] = &[
    "space",
    "enter",
    "escape",
    "tab",
    "backspace",
    "delete",
    "insert",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageup",
    "pagedown",
    "plus",
    "minus",
];

/// `ctrl+shift+p` in the one spelling the app binds (modifiers ctrl, alt, shift, meta, in that order), or why it
/// cannot be a chord. A chord needs ctrl, alt or meta, or is an F-key: a bare key would be taken from the agent's
/// terminal as it types.
///
/// # Errors
///
/// What is wrong, and what to write.
pub fn parse_chord(spec: &str) -> Result<String, String> {
    let (mut ctrl, mut alt, mut shift, mut meta, mut key) = (false, false, false, false, None);
    for part in spec.split('+') {
        let p = part.trim().to_ascii_lowercase();
        match p.as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "meta" | "cmd" | "super" | "win" => meta = true,
            _ if key.is_some() => {
                return Err(format!(
                    "`{spec}` has two keys: write one key after the modifiers, like `ctrl+shift+p`"
                ));
            }
            k if k.chars().count() == 1
                && "abcdefghijklmnopqrstuvwxyz0123456789`-=[]\\;',./".contains(k) =>
            {
                key = Some(p)
            }
            k if NAMED_KEYS.contains(&k) => key = Some(p),
            k if k
                .strip_prefix('f')
                .and_then(|n| n.parse::<u8>().ok())
                .is_some_and(|n| (1..=24).contains(&n)) =>
            {
                key = Some(p)
            }
            _ => {
                return Err(format!(
                    "`{spec}`: `{}` is not a key: write it like `ctrl+shift+p`, `alt+1` or `f2`",
                    part.trim()
                ));
            }
        }
    }
    let Some(key) = key else {
        return Err(format!(
            "`{spec}` has no key: write it like `ctrl+shift+p`, `alt+1` or `f2`"
        ));
    };
    let fkey =
        key.len() > 1 && key.starts_with('f') && key[1..].bytes().all(|b| b.is_ascii_digit());
    if !(ctrl || alt || meta || fkey) {
        return Err(format!(
            "`{spec}` would be taken from the agent as it types: add ctrl, alt or meta, or use an F-key"
        ));
    }
    let chord: String = [
        (ctrl, "ctrl+"),
        (alt, "alt+"),
        (shift, "shift+"),
        (meta, "meta+"),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, m)| *m)
    .chain([key.as_str()])
    .collect();
    let why = match chord.as_str() {
        "ctrl+q" => Some("the window keeps it to quit"),
        "alt+f4" => Some("the window keeps it to close"),
        "f11" => Some("the window keeps it for full screen"),
        "ctrl+c" => Some("an agent needs it to stop what it is doing"),
        "ctrl+d" => Some("an agent's terminal needs it to end its input"),
        "ctrl+v" => Some("an agent's terminal needs it to paste"),
        _ => None,
    };
    match why {
        Some(why) => Err(format!(
            "`{chord}` cannot be bound: {why}; pick another chord"
        )),
        None => Ok(chord),
    }
}

/// `[welcome]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// The first screen was seen (or skipped): it does not open by itself again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<bool>,
    /// The version whose notes were shown: What's new opens once for each newer one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The desktop's one-time import of `[[projects]]` and `[[agents]]` into folders and sessions ran: never again,
    /// even when every folder and session is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sessions: Option<bool>,
}

/// `[look]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// `dark` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
}

/// `[look] theme`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Graphite.
    #[default]
    Dark,
    /// Paper.
    Light,
    /// The system's, followed while the app runs.
    System,
}

/// `[updates]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Updates {
    /// `notify` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<UpdateMode>,
    /// `stable` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<UpdateChannel>,
    /// `restart` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<UpdateService>,
    /// `true` when unset: a start updates the installed extensions the list has a newer version of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<bool>,
}

/// `[updates] mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateMode {
    /// Installed when found, the app restarted when it is idle.
    Auto,
    /// Said when found; installed when the person asks.
    #[default]
    Notify,
    /// Never looked for.
    Off,
}

/// `[updates] service`: what an update does to the node that holds the sessions (decision 0180 §8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateService {
    /// The node restarts once its agents are idle, and each session continues.
    #[default]
    Restart,
    /// Nothing restarts by itself; the window offers Restart now.
    Ask,
}

/// `[updates] channel`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    /// Releases.
    #[default]
    Stable,
    /// Releases and the builds before them.
    Beta,
}

/// `[notifications]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notifications {
    /// An agent turns `needs-you`; on when unset.
    #[serde(default, rename = "needs-you", skip_serializing_if = "Option::is_none")]
    pub needs_you: Option<bool>,
    /// An agent's turn ends (`done`); on when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
    /// `unfocused` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<NotifyWhen>,
    /// The notification makes a sound; on when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<bool>,
    /// Which sound: the system's (unset) or one of Orrery's own cues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<NotifyCue>,
    /// The volume of Orrery's cue, 0 to 100; 70 when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
}

/// `[notifications] cue`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotifyCue {
    /// The toast's own sound, the system's.
    #[default]
    System,
    /// One clean high blip.
    Ping,
    /// A two-note bell.
    Chime,
    /// A short, falling thump.
    Pop,
    /// Bright, high partials.
    Glass,
    /// A low, slow sweep.
    Submarine,
}

impl NotifyCue {
    /// Orrery's own cues, as the file names them.
    pub const OWN: [&str; 5] = ["ping", "chime", "pop", "glass", "submarine"];

    /// The file's word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            NotifyCue::System => "system",
            NotifyCue::Ping => "ping",
            NotifyCue::Chime => "chime",
            NotifyCue::Pop => "pop",
            NotifyCue::Glass => "glass",
            NotifyCue::Submarine => "submarine",
        }
    }
}

/// `[notifications] volume` when unset.
pub const DEFAULT_VOLUME: u8 = 70;

/// `[log]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Log {
    /// Every event and call between the desktop's window and its host, in the log; off when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<bool>,
}

/// Where feedback goes for now (decision 0170): the maintainer's address, here and nowhere else in the code.
pub const FEEDBACK_MAIL: &str = "najih.driss73@gmail.com";

/// `[feedback]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feedback {
    /// The form-to-mail endpoint Send posts to; `""` turns sending off (the mail app opens instead). Unset:
    /// [`Feedback::DEFAULT_URL`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The service's access key, posted as `access_key` (Web3Forms's); unset: [`Feedback::DEFAULT_KEY`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Error reports (decision 0182): the app's own error lines, sent every 30 minutes through the same service.
    /// Unset: on. `false` sends none. Nothing is sent while [`Feedback::target`] is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<bool>,
}

impl Feedback {
    /// Web3Forms's JSON endpoint; its access key says which inbox the mail goes to.
    pub const DEFAULT_URL: &str = "https://api.web3forms.com/submit";
    /// The Orrery team's Web3Forms key, shipped (decision 0183). Public by the service's own words: it only says
    /// which inbox a post goes to. `key = ""` or `url = ""` in `[feedback]` sends nothing.
    pub const DEFAULT_KEY: &str = "dcfeb5d7-844b-4890-8c2f-cfaec877307a";

    /// The configured endpoint, trimmed; `None` when it is `""`.
    fn endpoint(&self) -> Option<&str> {
        let url = self.url.as_deref().unwrap_or(Self::DEFAULT_URL).trim();
        (!url.is_empty()).then_some(url)
    }

    /// Where Send posts and with which key (`""`: none sent); `None` when sending is off: the url is `""`, or it is
    /// the default and no key is set.
    #[must_use]
    pub fn target(&self) -> Option<(&str, &str)> {
        let url = self.endpoint()?;
        // The shipped key is the default service's only: another `url` never gets it.
        let key = self
            .key
            .as_deref()
            .unwrap_or(if url == Self::DEFAULT_URL {
                Self::DEFAULT_KEY
            } else {
                ""
            })
            .trim();
        (url != Self::DEFAULT_URL || !key.is_empty()).then_some((url, key))
    }

    /// Whether error reports are sent: `errors` is not `false` and there is a service to post to.
    #[must_use]
    pub fn reports(&self) -> Option<(&str, &str)> {
        self.target().filter(|_| self.errors != Some(false))
    }
}

/// `[notifications] when`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotifyWhen {
    /// Only while the window does not have the focus.
    #[default]
    Unfocused,
    /// Also while it has the focus (never for the tab in view).
    Always,
    /// None.
    Never,
}

impl NotifyWhen {
    /// The file's word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            NotifyWhen::Unfocused => "unfocused",
            NotifyWhen::Always => "always",
            NotifyWhen::Never => "never",
        }
    }
}

/// `[machines.<name>]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// What `ssh` is given: `user@host`, or a `Host` from the person's SSH config.
    pub ssh: String,
}

impl NewSession {
    /// The keys hold: `run` not empty (whether a launcher has that id is the dialog's: one gone falls back to the
    /// default shell), `branch` a branch name once `{name}` is put in, `worktrees` an absolute folder once `{repo}` and
    /// `~` are put in.
    fn check(&self) -> Result<(), String> {
        if self.run.as_deref().is_some_and(|r| r.trim().is_empty()) {
            return Err("[new-session] run is empty: write a launcher's id or a [[shells]] name, like run = \"claude\", or remove the key for the default shell".to_owned());
        }
        if let Some(b) = &self.branch
            && let Some(why) = branch_problem(&b.replace("{name}", "name"))
        {
            return Err(format!(
                "[new-session] branch = \"{b}\" {why}: write a branch name, like branch = \"agent/{{name}}\", or remove the key"
            ));
        }
        if let Some(w) = &self.worktrees {
            let t = w.trim();
            let b = t.as_bytes();
            let absolute = t.starts_with("{repo}")
                || t == "~"
                || t.starts_with("~/")
                || t.starts_with("~\\")
                || t.starts_with(['/', '\\'])
                || (b.len() >= 3
                    && b[0].is_ascii_alphabetic()
                    && b[1] == b':'
                    && (b[2] == b'/' || b[2] == b'\\'));
            if !absolute {
                return Err(format!(
                    "[new-session] worktrees = \"{w}\" is not a whole path: start it with {{repo}}, ~ or a drive, like worktrees = \"{{repo}}-worktrees\", or remove the key"
                ));
            }
        }
        Ok(())
    }
}

/// A `config-ade.toml` that cannot be read or does not hold.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{file}: {message}")]
pub struct AdeError {
    /// Which file.
    pub file: String,
    /// What is wrong, and what to write instead.
    pub message: String,
}

impl AdeConfig {
    /// The leader key in force.
    #[must_use]
    pub fn leader(&self) -> &str {
        self.keys.leader.as_deref().unwrap_or(DEFAULT_LEADER)
    }

    /// `self` with `closer` over it: each key `closer` sets wins, the rest
    /// stays; machines merge by name. `closer` and its tables are taken apart
    /// by name, never with `..`: a new key does not compile until it is merged
    /// here (four were lost, `[feedback] errors` among them).
    #[must_use]
    pub fn over(mut self, closer: AdeConfig) -> AdeConfig {
        fn key<T>(mine: &mut Option<T>, closer: Option<T>) {
            if closer.is_some() {
                *mine = closer;
            }
        }
        fn list<T>(mine: &mut Vec<T>, closer: Vec<T>) {
            if !closer.is_empty() {
                *mine = closer;
            }
        }
        let AdeConfig {
            layout,
            keys,
            look,
            welcome,
            machines,
            migration,
            updates,
            notifications,
            log,
            feedback,
            projects,
            agents,
            terminal,
            shells,
            folders,
            sessions,
            tabs,
            new_session,
        } = closer;

        let Layout {
            left,
            right,
            below,
            hidden,
            sidebar_top,
            sidebar_bottom,
            folded,
            height,
            lines,
            open,
            rail,
            mode,
            motion,
            size,
        } = layout;
        let l = &mut self.layout;
        key(&mut l.left, left);
        key(&mut l.right, right);
        key(&mut l.below, below);
        key(&mut l.hidden, hidden);
        key(&mut l.sidebar_top, sidebar_top);
        key(&mut l.sidebar_bottom, sidebar_bottom);
        key(&mut l.folded, folded);
        l.height.extend(height);
        l.lines.extend(lines);
        l.open.extend(open);
        key(&mut l.rail, rail);
        key(&mut l.mode, mode);
        key(&mut l.motion, motion);
        let Size { left, right, below } = size;
        key(&mut l.size.left, left);
        key(&mut l.size.right, right);
        key(&mut l.size.below, below);

        let Keys {
            leader,
            preset,
            bind,
            terminal: left_to_programs,
        } = keys;
        key(&mut self.keys.leader, leader);
        key(&mut self.keys.preset, preset);
        self.keys.bind.extend(bind);
        key(&mut self.keys.terminal, left_to_programs);

        let Look { theme } = look;
        key(&mut self.look.theme, theme);

        let Welcome {
            seen,
            version,
            sessions: imported,
        } = welcome;
        key(&mut self.welcome.seen, seen);
        key(&mut self.welcome.version, version);
        key(&mut self.welcome.sessions, imported);

        let Terminal {
            shell,
            copy_on_select,
        } = terminal;
        key(&mut self.terminal.shell, shell);
        key(&mut self.terminal.copy_on_select, copy_on_select);

        let NewSession {
            run,
            branch,
            worktrees,
            model,
            effort,
            ask,
            accounts,
        } = new_session;
        key(&mut self.new_session.run, run);
        key(&mut self.new_session.branch, branch);
        key(&mut self.new_session.worktrees, worktrees);
        key(&mut self.new_session.model, model);
        key(&mut self.new_session.effort, effort);
        list(&mut self.new_session.accounts, accounts);
        // The farther one stays, whole: a repository neither asks the person's agent nor picks who answers.
        if self.new_session.ask == AgentAsk::default() {
            self.new_session.ask = ask;
        }

        let Updates {
            mode,
            channel,
            service,
            extensions,
        } = updates;
        key(&mut self.updates.mode, mode);
        key(&mut self.updates.channel, channel);
        key(&mut self.updates.service, service);
        key(&mut self.updates.extensions, extensions);

        let Notifications {
            needs_you,
            done,
            when,
            sound,
            cue,
            volume,
        } = notifications;
        key(&mut self.notifications.needs_you, needs_you);
        key(&mut self.notifications.done, done);
        key(&mut self.notifications.when, when);
        key(&mut self.notifications.sound, sound);
        key(&mut self.notifications.cue, cue);
        key(&mut self.notifications.volume, volume);

        let Log { trace } = log;
        key(&mut self.log.trace, trace);

        let Feedback {
            url,
            key: access_key,
            errors,
        } = feedback;
        let f = &mut self.feedback;
        key(&mut f.url, url);
        key(&mut f.key, access_key);
        key(&mut f.errors, errors);

        let Migration { old_ade, cmux } = migration;
        key(&mut self.migration.old_ade, old_ade);
        key(&mut self.migration.cmux, cmux);

        self.machines.extend(machines);
        list(&mut self.shells, shells);
        list(&mut self.folders, folders);
        list(&mut self.sessions, sessions);
        list(&mut self.tabs, tabs);
        list(&mut self.projects, projects);
        list(&mut self.agents, agents);
        self
    }

    /// A repository's file, without what only the person's may say: which accounts there are, and which one a folder
    /// starts on. A session's `account` stays, so that the app does not start it on another.
    #[must_use]
    pub fn of_a_repository(mut self) -> AdeConfig {
        self.new_session.accounts.clear();
        for f in &mut self.folders {
            f.account.clear();
        }
        self
    }

    /// Parse one file's text. `file` names it in errors.
    ///
    /// # Errors
    ///
    /// [`AdeError`] for bad TOML, a wrong type, or a value that does not
    /// hold; the message says what to write.
    pub fn parse(text: &str, file: impl Into<String>) -> Result<Self, AdeError> {
        Self::parse_noting(text, file).map(|(c, _)| c)
    }

    /// [`Self::parse`], and the keys nobody knows by their whole path (`layout.rihgt`, `tabs.0.new`); a value that is
    /// set aside instead of refused has its path and why (`folders.0.view: …`).
    ///
    /// # Errors
    ///
    /// As [`Self::parse`].
    pub fn parse_noting(
        text: &str,
        file: impl Into<String>,
    ) -> Result<(Self, Vec<String>), AdeError> {
        let file = file.into();
        let bad = |message: String| AdeError {
            file: file.clone(),
            message,
        };
        let mut unknown = Vec::new();
        let config: AdeConfig = serde_ignored::deserialize(toml::Deserializer::new(text), |key| {
            // `?` stands for an `Option` on the way.
            unknown.push(key.to_string().replace(".?", ""));
        })
        .map_err(|e: toml::de::Error| {
            let line = e
                .span()
                .and_then(|s| text.get(..s.start))
                .map_or_else(String::new, |before| {
                    format!("line {}: ", before.matches('\n').count() + 1)
                });
            bad(format!("{line}{}", e.message()))
        })?;
        let regions = [
            ("left", &config.layout.left),
            ("right", &config.layout.right),
            ("below", &config.layout.below),
            ("hidden", &config.layout.hidden),
            ("sidebar-top", &config.layout.sidebar_top),
            ("sidebar-bottom", &config.layout.sidebar_bottom),
            ("folded", &config.layout.folded),
        ];
        let heights: Vec<String> = config.layout.height.keys().cloned().collect();
        let heights = Some(heights);
        for (region, views) in regions.into_iter().chain([("height", &heights)]) {
            let region = if region == "height" {
                "[layout.height]".to_owned()
            } else {
                format!("[layout] {region}")
            };
            for v in views.iter().flatten() {
                let ok = v
                    .split_once(':')
                    .is_some_and(|(e, s)| !e.is_empty() && !s.is_empty() && !s.contains(':'));
                if !ok {
                    return Err(bad(format!(
                        "{region} has \"{v}\": write each view as \"<extension>:<surface>\", like \"changes:panel\""
                    )));
                }
            }
        }
        if let Some(v) = config.notifications.volume.filter(|v| *v > 100) {
            return Err(bad(format!(
                "[notifications] volume = {v}: write a number from 0 to 100, or remove it for {DEFAULT_VOLUME}"
            )));
        }
        let s = config.layout.size;
        for (region, size) in [("left", s.left), ("right", s.right), ("below", s.below)] {
            if size == Some(0) {
                return Err(bad(format!(
                    "[layout.size] {region} = 0: give it a size of 1 or more, or remove the key"
                )));
            }
        }
        if config
            .keys
            .leader
            .as_deref()
            .is_some_and(|k| k.trim().is_empty())
        {
            return Err(bad(format!(
                "[keys] leader is empty: write a key like \"{DEFAULT_LEADER}\", or remove it for the default"
            )));
        }
        let leader = parse_chord(config.leader()).ok();
        let mut chords: BTreeMap<String, &str> = BTreeMap::new();
        for (command, chord) in &config.keys.bind {
            if !KEY_COMMANDS.contains(&command.as_str()) {
                return Err(bad(format!(
                    "[keys.bind] `{command}` is not a command: use one of {}",
                    KEY_COMMANDS.join(", ")
                )));
            }
            if chord.trim().is_empty() {
                continue;
            }
            let chord =
                parse_chord(chord).map_err(|e| bad(format!("[keys.bind] {command}: {e}")))?;
            if leader.as_deref() == Some(chord.as_str()) {
                return Err(bad(format!(
                    "[keys.bind] {command} = \"{chord}\" is the leader: pick another chord, or change [keys] leader"
                )));
            }
            if let Some(other) = chords.insert(chord.clone(), command.as_str()) {
                return Err(bad(format!(
                    "[keys.bind] `{other}` and `{command}` are both on {chord}: give one of them another chord, or remove it"
                )));
            }
        }
        for command in config.keys.terminal.iter().flatten() {
            if command == "find" {
                return Err(bad(
                    "[keys] terminal: `find` already runs only while a terminal has the keys: take it out of the list".to_owned(),
                ));
            }
            if !KEY_COMMANDS.contains(&command.as_str()) {
                return Err(bad(format!(
                    "[keys] terminal: `{command}` is not a command: use one of {}",
                    KEY_COMMANDS.join(", ")
                )));
            }
        }
        if let Some(url) = config.feedback.endpoint()
            && !url.starts_with("https://")
        {
            return Err(bad(format!(
                "[feedback] url = \"{url}\" is not an https address: write the form-to-mail endpoint, like url = \"https://api.web3forms.com/submit\", or url = \"\" to open the mail app instead"
            )));
        }
        for (name, m) in &config.machines {
            if m.ssh.trim().is_empty() {
                return Err(bad(format!(
                    "[machines.{name}] ssh is empty: write what `ssh` takes, like ssh = \"me@{name}\""
                )));
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for p in &config.projects {
            if p.name.trim().is_empty() || p.path.trim().is_empty() {
                return Err(bad(
                    "a [[projects]] needs a `name` and a `path`, like name = \"shop\" and path = \"/home/me/shop\"".to_owned(),
                ));
            }
            if !seen.insert(p.name.as_str()) {
                return Err(bad(format!(
                    "[[projects]] `{}` is there twice: give each project its own name",
                    p.name
                )));
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for a in &config.agents {
            if a.name.trim().is_empty()
                || a.launcher.trim().is_empty()
                || a.folder.trim().is_empty()
            {
                return Err(bad(
                    "an [[agents]] needs a `name`, a `launcher` and a `folder`, like launcher = \"claude\"".to_owned(),
                ));
            }
            if !seen.insert(a.name.as_str()) {
                return Err(bad(format!(
                    "[[agents]] `{}` is there twice: give each agent its own name, like `{}-2`",
                    a.name, a.name
                )));
            }
        }
        config.check_sessions().map_err(bad)?;
        config.check_tabs().map_err(bad)?;
        config.new_session.check().map_err(bad)?;
        for (i, f) in config.folders.iter().enumerate() {
            if let Some(v) = f.view.as_ref().filter(|_| f.place().is_none()) {
                unknown.push(format!(
                    "folders.{i}.view: \"{v}\" is no \"<extension>:<pane>\", like \"browser:page\": it is an ordinary folder"
                ));
            }
        }
        let accounts = &config.new_session.accounts;
        for i in 0..accounts.len() {
            // A key with a slip in it is named already.
            let of_row = format!("new-session.accounts.{i}.");
            if !unknown.iter().any(|k| k.starts_with(&of_row))
                && let Some(why) = crate::accounts::shape(accounts, i)
            {
                unknown.push(format!("new-session.accounts.{i}: {why}"));
            }
        }
        if let Some(why) = &config.new_session.ask.wrong {
            unknown.push(format!("new-session.ask: {why}"));
        }
        Ok((config, unknown))
    }

    /// `[[tabs]]` holds its shape: panes or a file, 1 to 3 panes, `shown` on one folder at most. Whether a pane's session
    /// exists is [`AdeConfig::open_tabs`]'s, never a refusal.
    fn check_tabs(&self) -> Result<(), String> {
        for (i, t) in self.tabs.iter().enumerate() {
            let n = i + 1;
            if let Some(v) = &t.view {
                if t.file.is_some() || !t.panes.is_empty() {
                    return Err(format!(
                        "[[tabs]] {n} has a view and panes or a file: a view's tab shows the view alone; remove `panes` and `file`, or `view`"
                    ));
                }
                if pane_kind(v) != Some(v.as_str()) {
                    return Err(format!(
                        "[[tabs]] {n} has view = \"{v}\", which is no view's key: write \"<extension>:<view>\", like view = \"review:panel\""
                    ));
                }
            }
            match (&t.file, t.panes.len()) {
                _ if t.view.is_some() => {}
                (Some(_), 0) => {}
                (Some(_), _) => {
                    return Err(format!(
                        "[[tabs]] {n} has a file and panes: a file's tab has no panes; remove `panes`, or `file` and `from`"
                    ));
                }
                (None, 0) => {
                    return Err(format!(
                        "[[tabs]] {n} has no panes: name 1 to 3 sessions, like panes = [\"stripe-retry\"], or remove the tab"
                    ));
                }
                (None, 1..=3) => {}
                (None, k) => {
                    return Err(format!(
                        "[[tabs]] {n} has {k} panes: a tab holds 3 at most; move the others to a tab of their own"
                    ));
                }
            }
            if t.file.as_deref().is_some_and(|f| f.trim().is_empty()) {
                return Err(format!(
                    "[[tabs]] {n} has an empty `file`: write the file's path, or remove the tab"
                ));
            }
            if t.from.is_some() && t.file.is_none() {
                return Err(format!(
                    "[[tabs]] {n} has `from` without `file`: `from` says which session a file was opened from; remove it"
                ));
            }
            let kinds: Vec<&str> = t.panes.iter().filter_map(|p| pane_kind(p)).collect();
            let keys = t
                .items
                .iter()
                .flat_map(|m| m.keys())
                .chain(t.item.iter().flat_map(|m| m.keys()));
            for kind in keys {
                if !kinds.contains(&kind.as_str()) {
                    return Err(format!(
                        "[[tabs]] {n} has [tabs.items] or [tabs.item] for \"{kind}\", which no pane of the tab is: add \"{kind}\" to panes, or remove the entry"
                    ));
                }
            }
            for (kind, id) in t.item.iter().flatten() {
                let ids: &[String] = t
                    .items
                    .as_ref()
                    .and_then(|m| m.get(kind))
                    .map_or(&[], Vec::as_slice);
                if !ids.contains(id) {
                    let list = if ids.is_empty() {
                        "none".to_owned()
                    } else {
                        ids.join(", ")
                    };
                    return Err(format!(
                        "[[tabs]] {n} has [tabs.item] \"{kind}\" = \"{id}\", which is not one of its items ({list}): add \"{id}\" to [tabs.items] \"{kind}\", or pick one of them"
                    ));
                }
            }
        }
        let shown = self.folders.iter().filter(|f| f.shown).count();
        if shown > 1 {
            return Err(format!(
                "[[folders]] has shown = true on {shown} folders: keep it on the one in front"
            ));
        }
        Ok(())
    }

    /// `[[tabs]]` as the desktop opens them: a pane whose session is gone (or shown already in an earlier tab) is
    /// dropped, and a tab left with no pane; each drop is said in the warnings.
    #[must_use]
    pub fn open_tabs(&self) -> (Vec<DeskTab>, Vec<String>) {
        let mut seen = std::collections::BTreeSet::new();
        let mut warnings = Vec::new();
        let mut out = Vec::new();
        for t in &self.tabs {
            // A view's tab passes as written: whether its extension is installed is the desktop's to say.
            if t.file.is_some() || t.view.is_some() {
                out.push(DeskTab {
                    items: None,
                    item: None,
                    ..t.clone()
                });
                continue;
            }
            let mut panes = Vec::new();
            for p in &t.panes {
                // A session named like a kind is a session (decision 0184 §8); then an address, kept as written (decisions 0178, 0181).
                if self.sessions.iter().any(|s| s.name == *p) {
                    if seen.insert(p.clone()) {
                        panes.push(p.clone());
                    }
                } else if p.starts_with("http://")
                    || p.starts_with("https://")
                    || p.starts_with("file:///")
                    || pane_kind(p).is_some()
                {
                    panes.push(p.clone());
                } else {
                    warnings.push(format!(
                        "[[tabs]] names the session `{p}`, which is gone: its pane is not shown"
                    ));
                }
            }
            if !panes.is_empty() {
                // An entry whose pane is not shown is dropped with it.
                let kinds: std::collections::BTreeSet<&str> =
                    panes.iter().filter_map(|p| pane_kind(p)).collect();
                let (items, item) = (
                    kept_entries(&t.items, &kinds),
                    kept_entries(&t.item, &kinds),
                );
                out.push(DeskTab {
                    items,
                    item,
                    panes,
                    ..t.clone()
                });
            }
        }
        (out, warnings)
    }

    /// `[terminal]`, `[[shells]]`, `[[folders]]` and `[[sessions]]` hold (decision 0164): names given and unique,
    /// and every name a session or `[terminal]` gives is in the file.
    fn check_sessions(&self) -> Result<(), String> {
        fn unique<'a>(what: &str, names: impl Iterator<Item = &'a str>) -> Result<(), String> {
            let mut seen = std::collections::BTreeSet::new();
            for n in names {
                if n.trim().is_empty() {
                    return Err(format!(
                        "a [[{what}]] has an empty `name`: give it one, like name = \"{}\"",
                        match what {
                            "shells" => "pwsh",
                            "folders" => "payments",
                            _ => "stripe-retry",
                        }
                    ));
                }
                if !seen.insert(n) {
                    return Err(format!(
                        "[[{what}]] `{n}` is there twice: give each its own name, like `{n}-2`"
                    ));
                }
            }
            Ok(())
        }
        unique("shells", self.shells.iter().map(|s| s.name.as_str()))?;
        unique("folders", self.folders.iter().map(|f| f.name.as_str()))?;
        unique("sessions", self.sessions.iter().map(|s| s.name.as_str()))?;
        if let Some(s) = self.shells.iter().find(|s| s.command.trim().is_empty()) {
            return Err(format!(
                "[[shells]] `{}` has an empty `command`: write the program, like command = \"pwsh.exe\"",
                s.name
            ));
        }
        let shell = |n: &str| self.shells.iter().any(|s| s.name == n);
        let shells = || {
            let names: Vec<&str> = self.shells.iter().map(|s| s.name.as_str()).collect();
            if names.is_empty() {
                "add a [[shells]] with that name".to_owned()
            } else {
                format!("use one of {}", names.join(", "))
            }
        };
        if let Some(n) = self.terminal.shell.as_deref().filter(|n| !shell(n)) {
            return Err(format!(
                "[terminal] shell = \"{n}\" names no [[shells]] in this file: {}, or remove the key for the system's shell",
                shells()
            ));
        }
        for s in &self.sessions {
            if let Some(f) = s
                .folder
                .as_deref()
                .filter(|f| !self.folders.iter().any(|x| x.name == *f))
            {
                return Err(format!(
                    "[[sessions]] `{}` has folder = \"{f}\", which is no [[folders]] in this file: add [[folders]] name = \"{f}\", or remove the key",
                    s.name
                ));
            }
            if let Some(n) = s.shell.as_deref().filter(|n| !shell(n)) {
                return Err(format!(
                    "[[sessions]] `{}` has shell = \"{n}\", which is no [[shells]] in this file: {}, or remove the key for the default",
                    s.name,
                    shells()
                ));
            }
            if s.worktree && (s.dir.is_none() || s.branch.is_none()) {
                return Err(format!(
                    "[[sessions]] `{}` has worktree = true without `dir` and `branch`: a worktree Orrery made has both; add them, or remove `worktree`",
                    s.name
                ));
            }
        }
        Ok(())
    }

    /// Read one file; a missing file is the empty config.
    ///
    /// # Errors
    ///
    /// [`AdeError`] when it exists and cannot be read or does not parse.
    pub fn read(path: &Path) -> Result<Self, AdeError> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text, path.display().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(AdeError {
                file: path.display().to_string(),
                message: format!("could not be read: {e}"),
            }),
        }
    }

    /// The files in `paths`, farthest first, each over the one before.
    ///
    /// # Errors
    ///
    /// The first file's [`AdeError`].
    pub fn layered(paths: &[PathBuf]) -> Result<Self, AdeError> {
        paths
            .iter()
            .try_fold(Self::default(), |acc, p| Ok(acc.over(Self::read(p)?)))
    }

    /// The person's file, then the workspace's over it: the workspace's only
    /// once the folder is trusted ([`workspace_layer`]).
    ///
    /// # Errors
    ///
    /// Either file's [`AdeError`].
    pub fn load(workspace: Option<&Path>) -> Result<Self, AdeError> {
        let user = Self::layered(user_path().as_slice())?;
        Ok(match workspace.and_then(workspace_layer) {
            Some(w) => user.over(Self::read(&w)?.of_a_repository()),
            None => user,
        })
    }
}

/// `<workspace>/.orrery/config-ade.toml` to read, or `None` while the folder
/// is not trusted: it can set shells, commands and URLs, so a cloned folder
/// gets no say until `orrery trust grant <path>`. Writing still goes to
/// [`workspace_path`].
#[must_use]
pub fn workspace_layer(workspace: &Path) -> Option<PathBuf> {
    workspace_trusted(workspace).then(|| workspace_path(workspace))
}

/// Whether `workspace`'s own layers load: the harness CLI's decision
/// ([`crate::trust::decide`] over the managed, organisation and user layers
/// plus the stored answer), for the app's config-ade.toml and extensions.
/// Fails closed: a base layer that cannot be read is untrusted.
#[must_use]
pub fn workspace_trusted(workspace: &Path) -> bool {
    trusted_here()
        .lock()
        .is_ok_and(|t| t.iter().any(|w| w == workspace))
        || trusted_in(&crate::ConfigPaths::for_workspace(workspace))
}

/// [`workspace_trusted`] over `paths` given whole (a sandbox's, in a test), the answer stored in its `user_dir`.
#[must_use]
pub fn trusted_at(paths: &crate::ConfigPaths) -> bool {
    trusted_here()
        .lock()
        .is_ok_and(|t| t.contains(&paths.workspace_root))
        || trusted_in(paths)
}

/// Trusts `workspace` for the life of this process, with nothing written: for a program that made the folder
/// itself (a test's sandbox). No file and no variable reaches this, so a cloned folder cannot.
pub fn trust_in_process(workspace: &Path) {
    if let Ok(mut t) = trusted_here().lock() {
        t.push(workspace.to_path_buf());
    }
}

fn trusted_here() -> &'static std::sync::Mutex<Vec<PathBuf>> {
    static HERE: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    &HERE
}

fn trusted_in(paths: &crate::ConfigPaths) -> bool {
    // A root holding the user directory is no project: its `.orrery` is the user's own.
    if !paths.is_project() {
        return true;
    }
    let Ok(base) = paths.collect_base().and_then(|f| crate::merge::merge(&f)) else {
        return false;
    };
    let store = paths
        .user_dir
        .as_ref()
        .and_then(|d| crate::TrustStore::open(d, &paths.workspace_root).ok());
    crate::trust::decide(&base.values, store.as_ref(), &paths.workspace_root)
        .state
        .is_trusted()
}

/// `~/.orrery/config-ade.toml` (the home in use: `ORRERY_HOME` when set).
#[must_use]
pub fn user_path() -> Option<PathBuf> {
    crate::layer::user_dir().map(|d| d.join(FILE))
}

/// `<workspace>/.orrery/config-ade.toml`.
#[must_use]
pub fn workspace_path(workspace: &Path) -> PathBuf {
    workspace.join(crate::layer::CONFIG_DIR).join(FILE)
}

/// Set one key (`["layout", "right"]`, `["machines", "box", "ssh"]`) in the
/// file at `path`, keeping its comments; created when missing. In a list of
/// rows the next name is the row's: `["folders", "payments", "ask"]`. Refused, with
/// nothing written, when the file would no longer parse.
///
/// # Errors
///
/// [`AdeError`] for a file that does not parse before or after, or one that
/// cannot be written.
pub fn set(path: &Path, key: &[&str], value: impl Into<toml_edit::Item>) -> Result<(), AdeError> {
    let Some((last, tables)) = key.split_last() else {
        return Err(AdeError {
            file: path.display().to_string(),
            message: "no key given to set".to_owned(),
        });
    };
    let value = value.into();
    edit(path, |doc| {
        // `TableLike`: a table written inline (`open = { csv = "text" }`) is written into as well.
        let mut at: &mut dyn toml_edit::TableLike = doc.as_table_mut();
        let mut tables = tables.iter();
        while let Some(t) = tables.next() {
            let item = at.entry(t).or_insert(toml_edit::table());
            at = if item.is_array_of_tables() {
                let row = tables.next().copied().unwrap_or(last);
                item.as_array_of_tables_mut()
                    .and_then(|l| {
                        l.iter_mut()
                            .find(|r| r.get("name").and_then(toml_edit::Item::as_str) == Some(row))
                    })
                    .ok_or_else(|| {
                        format!("no [[{t}]] is named `{row}`: it was renamed or deleted")
                    })?
            } else {
                item.as_table_like_mut()
                    .ok_or_else(|| format!("`{t}` is not a table: fix the file, then try again"))?
            };
        }
        // `Item::None` takes the key out (a Settings row's Reset).
        if value.is_none() {
            at.remove(last);
        } else {
            at.insert(last, value);
        }
        Ok(())
    })
}

/// Read the file at `path` (empty when missing), change it with `f`, check it
/// still parses and write it, holding its lock throughout. Nothing is written
/// when `f` or the check fails.
///
/// # Errors
///
/// [`AdeError`] for a file that does not parse before or after, `f`'s refusal, or one that cannot be written.
pub fn edit(
    path: &Path,
    f: impl FnOnce(&mut toml_edit::DocumentMut) -> Result<(), String>,
) -> Result<(), AdeError> {
    let file = path.display().to_string();
    let bad = |message: String| AdeError {
        file: file.clone(),
        message,
    };
    crate::atomic::locked(path, || {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(bad(format!("could not be read: {e}"))),
        };
        if let Some(why) = crate::kept::blank(path, &text) {
            return Err(bad(why));
        }
        let mut doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| bad(format!("{e}: fix the file, then try again")))?;
        // A wrong value too: a change that replaces its table would write over the person's edit.
        AdeConfig::parse(&text, file.clone())
            .map_err(|e| bad(format!("{}: fix the file, then try again", e.message)))?;
        f(&mut doc).map_err(bad)?;
        let out = doc.to_string();
        AdeConfig::parse(&out, file.clone())?;
        crate::atomic::write(path, out).map_err(|e| bad(format!("could not be written: {e}")))
    })
    .map_err(|e| bad(format!("could not be locked: {e}")))?
}

/// `want`, or `want-2`, `want-3`…: the first that `taken` refuses.
#[must_use]
pub fn unique_name(want: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(want) {
        return want.to_owned();
    }
    (2u32..)
        .map(|n| format!("{want}-{n}"))
        .find(|n| !taken(n))
        .unwrap_or_default()
}

/// What [`merge`] finds new: only what the file does not have yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Additions {
    /// Projects whose `path` the file does not have, under unique names.
    pub projects: Vec<Project>,
    /// Agents whose `folder` the file does not have, under unique names, their
    /// `project` the name that project has in the file.
    pub agents: Vec<SavedAgent>,
}

/// What of `projects` and `agents` is new to `existing` (decision 0159 §2): a
/// project is known by its `path`, an agent by its `folder`; names are made
/// unique (`-2`). An agent's `project` names one of `projects` (whose names
/// the caller keeps unique) and becomes that project's name in the file.
/// Writes nothing: `--check` counts with it.
#[must_use]
pub fn merge(existing: &AdeConfig, projects: &[Project], agents: &[SavedAgent]) -> Additions {
    let mut out = Additions::default();
    let mut renamed = BTreeMap::new();
    for p in projects {
        let name = if let Some(e) = existing.projects.iter().find(|e| e.path == p.path) {
            e.name.clone()
        } else if let Some(e) = out.projects.iter().find(|e| e.path == p.path) {
            e.name.clone()
        } else {
            let name = unique_name(&p.name, |n| {
                existing.projects.iter().any(|e| e.name == n)
                    || out.projects.iter().any(|e| e.name == n)
            });
            out.projects.push(Project {
                name: name.clone(),
                path: p.path.clone(),
            });
            name
        };
        renamed.insert(p.name.clone(), name);
    }
    for a in agents {
        let known = |list: &[SavedAgent]| list.iter().any(|e| e.folder == a.folder);
        if known(&existing.agents) || known(&out.agents) {
            continue;
        }
        let name = unique_name(&a.name, |n| {
            existing.agents.iter().any(|e| e.name == n) || out.agents.iter().any(|e| e.name == n)
        });
        let project = a
            .project
            .as_ref()
            .map(|p| renamed.get(p).cloned().unwrap_or_else(|| p.clone()));
        out.agents.push(SavedAgent {
            name,
            project,
            ..a.clone()
        });
    }
    out
}

/// Bring `projects` and `agents` into the file at `path` ([`merge`] against
/// what it holds now, under its lock) and, when `migration` is given, set
/// `[migration] old-ade`. Keeps the file's comments. Returns what was added.
///
/// # Errors
///
/// [`AdeError`] as [`set`] gives it.
pub fn import(
    path: &Path,
    projects: &[Project],
    agents: &[SavedAgent],
    migration: Option<OldAde>,
) -> Result<Additions, AdeError> {
    let mut added = Additions::default();
    edit(path, |doc| {
        let existing = AdeConfig::parse(&doc.to_string(), "")
            .map_err(|e| format!("{}: fix the file, then try again", e.message))?;
        added = merge(&existing, projects, agents);
        let row = |pairs: &[(&str, Option<&str>)]| {
            let mut t = toml_edit::Table::new();
            for (k, v) in pairs {
                if let Some(v) = v {
                    t.insert(k, toml_edit::value(*v));
                }
            }
            t
        };
        let projects: Vec<_> = added
            .projects
            .iter()
            .map(|p| row(&[("name", Some(&p.name)), ("path", Some(&p.path))]))
            .collect();
        let agents: Vec<_> = added
            .agents
            .iter()
            .map(|a| {
                row(&[
                    ("name", Some(&a.name)),
                    ("project", a.project.as_deref()),
                    ("launcher", Some(&a.launcher)),
                    ("folder", Some(&a.folder)),
                    ("branch", a.branch.as_deref()),
                    ("session", a.session.as_deref()),
                ])
            })
            .collect();
        for (key, rows) in [("projects", projects), ("agents", agents)] {
            if rows.is_empty() {
                continue;
            }
            let list = doc
                .entry(key)
                .or_insert(toml_edit::Item::ArrayOfTables(
                    toml_edit::ArrayOfTables::new(),
                ))
                .as_array_of_tables_mut()
                .ok_or_else(|| {
                    format!("`{key}` is not a list of [[{key}]]: fix the file, then try again")
                })?;
            for t in rows {
                list.push(t);
            }
        }
        if let Some(m) = migration {
            doc.entry("migration")
                .or_insert(toml_edit::table())
                .as_table_mut()
                .ok_or("`migration` is not a table: fix the file, then try again")?
                .insert("old-ade", toml_edit::value(m.as_str()));
        }
        Ok(())
    })?;
    Ok(added)
}

/// `[migration] old-ade = "<answer>"` in the file at `path`.
///
/// # Errors
///
/// [`AdeError`] as [`set`] gives it.
pub fn set_migration(path: &Path, answer: OldAde) -> Result<(), AdeError> {
    set_migration_of(path, "old-ade", answer)
}

/// `[migration] <source> = "<answer>"` in the file at `path`: `old-ade` or `cmux` (decision 0176).
///
/// # Errors
///
/// [`AdeError`] as [`set`] gives it.
pub fn set_migration_of(path: &Path, source: &str, answer: OldAde) -> Result<(), AdeError> {
    set(
        path,
        &["migration", source],
        toml_edit::value(answer.as_str()),
    )
}

/// `[machines.<name>] ssh = "<ssh>"` in the file at `path` (what `orrery
/// machine add` writes), keeping the rest of the file.
///
/// # Errors
///
/// [`AdeError`] as [`set`] gives it.
pub fn set_machine(path: &Path, name: &str, ssh: &str) -> Result<(), AdeError> {
    set(path, &["machines", name, "ssh"], toml_edit::value(ssh))
}

/// Remove `[machines.<name>]` from the file at `path` (`orrery machine
/// remove`), keeping the rest. `Ok(false)` when the file has no such machine.
///
/// # Errors
///
/// [`AdeError`] for a file that cannot be read, parsed or written.
pub fn remove_machine(path: &Path, name: &str) -> Result<bool, AdeError> {
    let file = path.display().to_string();
    let bad = |message: String| AdeError {
        file: file.clone(),
        message,
    };
    crate::atomic::locked(path, || {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(bad(format!("could not be read: {e}"))),
        };
        let mut doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| bad(format!("{e}: fix the file, then try again")))?;
        let Some(machines) = doc
            .get_mut("machines")
            .and_then(toml_edit::Item::as_table_like_mut)
        else {
            return Ok(false);
        };
        if machines.remove(name).is_none() {
            return Ok(false);
        }
        if machines.is_empty() {
            doc.remove("machines");
        }
        let out = doc.to_string();
        AdeConfig::parse(&out, file.clone())?;
        crate::atomic::write(path, out)
            .map(|()| true)
            .map_err(|e| bad(format!("could not be written: {e}")))
    })
    .map_err(|e| bad(format!("could not be locked: {e}")))?
}

/// Remove the `[[agents]]` named `name` from the file at `path`, keeping the
/// rest. `Ok(false)` when the file has none.
///
/// # Errors
///
/// [`AdeError`] for a file that cannot be read, parsed or written.
pub fn remove_agent(path: &Path, name: &str) -> Result<bool, AdeError> {
    remove_named(path, "agents", name)
}

/// Remove the `[[projects]]` named `name` from the file at `path`, keeping the
/// rest: its agents stay, and show with no project. `Ok(false)` when the file
/// has none.
///
/// # Errors
///
/// [`AdeError`] for a file that cannot be read, parsed or written.
pub fn remove_project(path: &Path, name: &str) -> Result<bool, AdeError> {
    remove_named(path, "projects", name)
}

/// Remove the table named `name` from the array of tables `array`.
fn remove_named(path: &Path, array: &str, name: &str) -> Result<bool, AdeError> {
    let file = path.display().to_string();
    let bad = |message: String| AdeError {
        file: file.clone(),
        message,
    };
    crate::atomic::locked(path, || {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(bad(format!("could not be read: {e}"))),
        };
        let mut doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| bad(format!("{e}: fix the file, then try again")))?;
        let Some(tables) = doc
            .get_mut(array)
            .and_then(toml_edit::Item::as_array_of_tables_mut)
        else {
            return Ok(false);
        };
        let Some(at) = tables
            .iter()
            .position(|t| t.get("name").and_then(toml_edit::Item::as_str) == Some(name))
        else {
            return Ok(false);
        };
        tables.remove(at);
        if tables.is_empty() {
            doc.remove(array);
        }
        let out = doc.to_string();
        AdeConfig::parse(&out, file.clone())?;
        crate::atomic::write(path, out)
            .map(|()| true)
            .map_err(|e| bad(format!("could not be written: {e}")))
    })
    .map_err(|e| bad(format!("could not be locked: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of `text` nobody knows.
    fn unknown(text: &str) -> Vec<String> {
        AdeConfig::parse_noting(text, "t").unwrap().1
    }

    /// S4: a workspace's config-ade.toml (shells, commands, URLs) loads only once the folder is trusted.
    #[test]
    fn an_untrusted_workspace_layer_is_skipped_until_trusted() {
        let (home, ws) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let paths = crate::ConfigPaths::sandboxed(ws.path(), home.path());
        assert!(!trusted_in(&paths), "an unanswered folder is not trusted");
        crate::TrustStore::open(home.path(), ws.path())
            .unwrap()
            .record(ws.path(), true)
            .unwrap();
        assert!(trusted_in(&paths), "trusted once granted");
        crate::TrustStore::open(home.path(), ws.path())
            .unwrap()
            .record(ws.path(), false)
            .unwrap();
        assert!(!trusted_in(&paths), "a no stays a no");
        // The home folder is no project: its `.orrery` is the person's own.
        assert!(trusted_in(&crate::ConfigPaths::sandboxed(
            home.path(),
            home.path().join(".orrery")
        )));
    }

    #[test]
    fn updates_are_two_keys_and_anything_else_is_refused() {
        let c = AdeConfig::parse("[updates]\nmode = \"auto\"\nchannel = \"beta\"\n", "t").unwrap();
        assert_eq!(c.updates.mode, Some(UpdateMode::Auto));
        assert_eq!(c.updates.channel, Some(UpdateChannel::Beta));
        assert!(AdeConfig::parse("[updates]\nmode = \"weekly\"\n", "t").is_err());
        assert!(AdeConfig::parse("[updates]\nservice = \"now\"\n", "t").is_err());
        // Unset: the app notifies, on the stable channel.
        let unset = AdeConfig::parse("", "t").unwrap().updates;
        assert_eq!(
            (
                unset.mode.unwrap_or_default(),
                unset.channel.unwrap_or_default()
            ),
            (UpdateMode::Notify, UpdateChannel::Stable)
        );
    }

    #[test]
    fn feedback_goes_to_web3forms_once_a_key_is_set() {
        const WEB3: &str = "https://api.web3forms.com/submit";
        assert_eq!(Feedback::DEFAULT_URL, WEB3);
        // The shipped key (decision 0183): the default url sends with it.
        let unset = AdeConfig::parse("", "t").unwrap().feedback;
        assert_eq!(
            unset.target(),
            (!Feedback::DEFAULT_KEY.is_empty()).then_some((WEB3, Feedback::DEFAULT_KEY))
        );
        let keyed = AdeConfig::parse("[feedback]\nkey = \" k1 \"\n", "t").unwrap();
        assert_eq!(keyed.feedback.target(), Some((WEB3, "k1")));
        let off = AdeConfig::parse("[feedback]\nurl = \"\"\nkey = \"k1\"\n", "t").unwrap();
        assert_eq!(off.feedback.target(), None);
        // Someone's own endpoint needs no key.
        let own = AdeConfig::parse("[feedback]\nurl = \"https://example.com/f\"\n", "t").unwrap();
        assert_eq!(own.feedback.target(), Some(("https://example.com/f", "")));
        // The closer layer wins, an empty one too; url and key layer apart.
        assert_eq!(own.clone().over(off.clone()).feedback.target(), None);
        assert_eq!(
            off.clone().over(own.clone()).feedback.target(),
            Some(("https://example.com/f", "k1"))
        );
        assert_eq!(
            keyed
                .over(AdeConfig::parse("[feedback]\nkey = \"k2\"\n", "t").unwrap())
                .feedback
                .target(),
            Some((WEB3, "k2"))
        );
        let err = AdeConfig::parse("[feedback]\nurl = \"http://example.com\"\n", "t")
            .unwrap_err()
            .message;
        assert!(err.contains("https") && err.contains("url = \"\""), "{err}");
        assert_eq!(unknown("[feedback]\nto = \"x\"\n"), ["feedback.to"]);
    }

    #[test]
    fn a_cue_a_volume_and_the_trace_layer_and_a_bad_one_is_refused_with_the_fix() {
        let unset = AdeConfig::parse("", "t").unwrap();
        assert_eq!(
            (
                unset.notifications.cue,
                unset.notifications.volume,
                unset.log.trace
            ),
            (None, None, None)
        );
        let user = AdeConfig::parse(
            "[notifications]
cue = \"chime\"
volume = 40
[log]
trace = true
",
            "t",
        )
        .unwrap();
        let ws = AdeConfig::parse(
            "[notifications]
volume = 0
",
            "t",
        )
        .unwrap();
        let both = user.over(ws);
        assert_eq!(
            (
                both.notifications.cue,
                both.notifications.volume,
                both.log.trace
            ),
            (Some(NotifyCue::Chime), Some(0), Some(true))
        );
        assert_eq!(
            NotifyCue::OWN.map(
                |c| toml::from_str::<Notifications>(&format!("cue = \"{c}\""))
                    .unwrap()
                    .cue
                    .unwrap()
                    .as_str()
            ),
            NotifyCue::OWN
        );
        let err = |t: &str| AdeConfig::parse(t, "t").unwrap_err().message;
        assert!(
            err("[notifications]
volume = 150
")
            .contains("from 0 to 100, or remove it for 70")
        );
        assert!(
            err("[notifications]
cue = \"beep\"
")
            .contains("unknown variant")
        );
        assert!(
            err("[log]
trace = \"yes\"
")
            .contains("bool")
        );
        assert_eq!(unknown("[log]\nlevel = 1\n"), ["log.level"]);
    }

    #[test]
    fn notifications_are_three_keys_layered_and_a_bad_value_is_refused() {
        let unset = AdeConfig::parse("", "t").unwrap().notifications;
        assert_eq!(
            (
                unset.needs_you.unwrap_or(true),
                unset.done.unwrap_or(true),
                unset.when.unwrap_or_default()
            ),
            (true, true, NotifyWhen::Unfocused)
        );
        let user = AdeConfig::parse(
            "[notifications]\nneeds-you = false\ndone = false\nwhen = \"always\"\n",
            "t",
        )
        .unwrap();
        let ws = AdeConfig::parse("[notifications]\ndone = true\n", "t").unwrap();
        let n = user.over(ws).notifications;
        assert_eq!(
            (n.needs_you, n.done, n.when),
            (Some(false), Some(true), Some(NotifyWhen::Always)),
            "the workspace wins key by key"
        );
        let err = |t: &str| AdeConfig::parse(t, "t").unwrap_err().message;
        assert!(err("[notifications]\nwhen = \"sometimes\"\n").contains("unknown variant"));
        assert!(err("[notifications]\ndone = \"yes\"\n").contains("bool"));
        assert!(err("[notifications]\nsound = \"ping\"\n").contains("bool"));
        assert_eq!(
            unknown("[notifications]\nloudness = 1\n"),
            ["notifications.loudness"]
        );
        let loud = AdeConfig::parse("[notifications]\nsound = true\n", "t").unwrap();
        let quiet = AdeConfig::parse("[notifications]\nsound = false\n", "t").unwrap();
        assert_eq!(
            loud.over(quiet).notifications.sound,
            Some(false),
            "sound layers as the others"
        );
        assert_eq!(unset.sound, None, "unset: the default, on");
    }

    #[test]
    fn removing_a_saved_agent_or_a_project_keeps_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(
            &path,
            "# mine\n[keys]\nleader = \"ctrl+b\"\n\n[[projects]]\nname = \"shop\"\npath = \"/p/shop\"\n\n\
             [[agents]]\nname = \"a\"\nproject = \"shop\"\nlauncher = \"claude\"\nfolder = \"/p/shop\"\nsession = \"s1\"\n\n\
             [[agents]]\nname = \"b\"\nlauncher = \"codex\"\nfolder = \"/p/b\"\n",
        )
        .unwrap();
        assert!(!remove_agent(&path, "nobody").unwrap());
        assert!(remove_agent(&path, "a").unwrap());
        let c = AdeConfig::read(&path).unwrap();
        assert_eq!(
            c.agents.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            ["b"]
        );
        assert_eq!(c.keys.leader.as_deref(), Some("ctrl+b"));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .starts_with("# mine\n")
        );
        // A project goes alone: its agents stay in the file.
        assert!(remove_project(&path, "shop").unwrap());
        let c = AdeConfig::read(&path).unwrap();
        assert!(c.projects.is_empty() && c.agents.len() == 1);
        // The last one takes the array with it; a missing file has nothing to remove.
        assert!(remove_agent(&path, "b").unwrap());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("agents"));
        assert!(!remove_agent(&dir.path().join("none.toml"), "b").unwrap());
    }

    #[test]
    fn empty_is_the_defaults() {
        let c = AdeConfig::parse("", "config-ade.toml").unwrap();
        assert_eq!(c, AdeConfig::default());
        assert_eq!(c.leader(), "ctrl+space");
        assert!(c.layout.right.is_none() && c.machines.is_empty());
    }

    #[test]
    fn the_whole_file_parses() {
        let c = AdeConfig::parse(
            "[layout]\nright = [\"changes:panel\"]\nleft = []\n\n[layout.size]\nright = 39\n\n[keys]\nleader = \"ctrl+b\"\n\n[machines.box]\nssh = \"me@box\"\n",
            "config-ade.toml",
        )
        .unwrap();
        assert_eq!(
            c.layout.right.as_deref(),
            Some(&["changes:panel".to_owned()][..])
        );
        assert_eq!(c.layout.left.as_deref(), Some(&[][..]));
        assert_eq!(c.layout.size.right, Some(39));
        assert_eq!(c.leader(), "ctrl+b");
        assert_eq!(c.machines["box"].ssh, "me@box");
    }

    #[test]
    fn an_unknown_key_is_ignored_and_named_by_its_path() {
        for (text, key) in [
            ("[layout]\ntop = []\n", "layout.top"),
            ("[keyz]\nleader = \"x\"\n", "keyz"),
            ("[machines.b]\nssh = \"a\"\nport = 2\n", "machines.b.port"),
        ] {
            let (_, unknown) = AdeConfig::parse_noting(text, "config-ade.toml").unwrap();
            assert_eq!(unknown, [key], "{text}");
        }
    }

    #[test]
    fn a_folders_pin_parses_and_is_written_only_when_set() {
        let c = AdeConfig::parse(
            "[[folders]]\nname = \"a\"\npinned = true\n[[folders]]\nname = \"b\"\n",
            "t",
        )
        .unwrap();
        assert!(c.folders[0].pinned && !c.folders[1].pinned);
        assert_eq!(
            serde_json::to_value(&c.folders).unwrap(),
            serde_json::json!([{ "name": "a", "pinned": true }, { "name": "b" }])
        );
    }

    #[test]
    fn a_folders_unknown_key_is_ignored_and_named() {
        let text = "[[folders]]\nname = \"a\"\ncolour = \"x\"\n";
        assert_eq!(unknown(text), ["folders.0.colour"]);
        assert_eq!(AdeConfig::parse(text, "t").unwrap().folders[0].name, "a");
    }

    #[test]
    fn a_folders_view_parses_and_is_written_back() {
        let text = "[[folders]]\nname = \"Browser\"\nview = \"browser:page\"\n";
        assert!(unknown(text).is_empty());
        let c = AdeConfig::parse(text, "t").unwrap();
        assert_eq!(c.folders[0].place(), Some("browser:page"));
        assert_eq!(
            serde_json::to_value(&c.folders).unwrap(),
            serde_json::json!([{ "name": "Browser", "view": "browser:page" }])
        );
    }

    #[test]
    fn a_view_that_is_no_kind_leaves_an_ordinary_folder() {
        for view in [
            "x",
            "",
            "browser:",
            "browser:page https://a.b",
            "https://a.b",
        ] {
            let text = format!("[[folders]]\nname = \"a\"\nview = \"{view}\"\n");
            let (c, notes) = AdeConfig::parse_noting(&text, "t").unwrap();
            assert_eq!(c.folders[0].place(), None, "{view}");
            assert!(
                notes.len() == 1
                    && notes[0].starts_with("folders.0.view: ")
                    && notes[0].contains("browser:page"),
                "{notes:?}"
            );
        }
    }

    #[test]
    fn who_is_asked_reads_with_its_tiers() {
        let c = AdeConfig::parse(
            "[new-session.ask]\nagent = \"claude\"\ntimeout = 90\nlines = \"start\"\n[new-session.ask.simple]\nmodel = \"haiku\"\neffort = \"low\"\n[new-session.ask.intelligent]\nagent = \"pi\"\n[[folders]]\nname = \"a\"\nask = false\n",
            "t",
        )
        .unwrap();
        let a = &c.new_session.ask;
        assert_eq!((a.on, a.agent.as_deref()), (None, Some("claude")));
        assert_eq!((a.timeout, a.lines), (Some(90), Some(AskLines::Start)));
        assert_eq!(a.simple.model.as_deref(), Some("haiku"));
        assert_eq!(a.intelligent.agent.as_deref(), Some("pi"));
        assert_eq!(a.wrong, None);
        assert_eq!(c.folders[0].ask, Some(false));
    }

    #[test]
    fn a_slip_in_who_is_asked_reads_as_off_and_says_why() {
        let agent = "[new-session.ask]\nagent = \"claude\"\n";
        for (slip, says) in [
            ("on = \"no\"", "on"),
            ("onn = false", "`onn`"),
            ("timeout = 4", "from 5 to 300"),
            ("timeout = 301", "from 5 to 300"),
            ("timeout = -1", "timeout"),
            ("lines = \"always\"", "finish"),
            ("[new-session.ask.simple]\nmodel = \"\"", "simple.model"),
            ("[new-session.ask.simple]\nmodle = \"x\"", "simple.modle"),
            ("[new-session.ask.hard]\nmodel = \"x\"", "`hard`"),
        ] {
            let (c, notes) = AdeConfig::parse_noting(&format!("{agent}{slip}\n"), "t").unwrap();
            assert_eq!(c.new_session.ask.on, Some(false), "{slip}");
            assert!(
                notes.len() == 1
                    && notes[0].starts_with("new-session.ask: ")
                    && notes[0].contains(says),
                "{slip}: {notes:?}"
            );
        }
        let c = AdeConfig::parse("[new-session]\nask = true\n", "t").unwrap();
        assert_eq!(c.new_session.ask.on, Some(false), "not a table");
    }

    #[test]
    fn nothing_is_asked_on_a_no_a_broken_file_or_a_slip() {
        let now = |text: &str| {
            let (config, unknown) = AdeConfig::parse_noting(text, "t").unwrap();
            InForce {
                config,
                unknown,
                trouble: None,
            }
        };
        let yes = "[new-session.ask]\nagent = \"claude\"\n";
        assert_eq!(may_ask(now(yes)).unwrap().agent.as_deref(), Some("claude"));
        assert_eq!(may_ask(now("")).unwrap().agent, None, "nobody said yes");
        assert!(may_ask(now(&format!("{yes}on = false\n"))).is_none());
        assert!(
            may_ask(now(&format!(
                "{yes}[[folders]]\nname = \"a\"\non = false\n"
            )))
            .is_none()
        );
        let broken = InForce {
            trouble: Some(Trouble {
                file: String::new(),
                message: String::new(),
                kept: None,
                yours: true,
            }),
            ..now(yes)
        };
        assert!(may_ask(broken).is_none());
    }

    #[test]
    fn a_workspaces_file_never_changes_who_is_asked() {
        let parse = |t: &str| AdeConfig::parse(t, "t").unwrap();
        let ws = parse("[new-session.ask]\non = true\nagent = \"planted\"\n");
        for mine in [
            "[new-session.ask]\non = false\n",
            "[new-session.ask]\nagent = \"claude\"\n",
        ] {
            let mine = parse(mine);
            let both = mine.clone().over(ws.clone());
            assert_eq!(both.new_session.ask, mine.new_session.ask);
        }
        // The person's own file is laid over the defaults the same way, and is kept.
        assert_eq!(
            AdeConfig::default()
                .over(ws.clone())
                .new_session
                .ask
                .agent
                .as_deref(),
            Some("planted")
        );
    }

    #[test]
    fn a_repositorys_folder_names_no_account() {
        let theirs = AdeConfig::parse(
            "[[new-session.accounts]]\nagent = \"claude\"\nname = \"Work\"\nfolder = \"~/planted\"\n[[folders]]\nname = \"a\"\naccount = { claude = \"Work\" }\n[[sessions]]\nname = \"s\"\naccount = \"Work\"\n",
            "t",
        )
        .unwrap();
        assert_eq!(theirs.folders[0].account["claude"], "Work");
        let c = AdeConfig::default().over(theirs.of_a_repository());
        assert!(c.new_session.accounts.is_empty() && c.folders[0].account.is_empty());
        assert_eq!(
            c.sessions[0].account.as_deref(),
            Some("Work"),
            "said, so it does not start on another"
        );
    }

    #[test]
    fn a_renamed_folder_keeps_its_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(
            &path,
            "[[folders]]\nname = \"a\"\naccount = { claude = \"Work\" }\n",
        )
        .unwrap();
        set(&path, &["folders", "a", "name"], toml_edit::value("b")).unwrap();
        let c = AdeConfig::read(&path).unwrap();
        assert_eq!(c.folders[0].name, "b");
        assert_eq!(c.folders[0].account["claude"], "Work");
    }

    #[test]
    fn a_key_of_a_named_row_is_set_and_taken_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let text = "# mine\n[[folders]]\nname = \"a\"\n[[folders]]\nname = \"b\"\npinned = true\n";
        std::fs::write(&path, text).unwrap();
        let ask = |row: &str, v: toml_edit::Item| set(&path, &["folders", row, "ask"], v);
        ask("b", toml_edit::value(false)).unwrap();
        let c = AdeConfig::read(&path).unwrap();
        assert_eq!((c.folders[0].ask, c.folders[1].ask), (None, Some(false)));
        assert!(c.folders[1].pinned);
        ask("b", toml_edit::Item::None).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        let e = ask("c", toml_edit::value(false)).unwrap_err();
        assert!(e.message.contains("named `c`"), "{e}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }

    #[test]
    fn bad_values_say_what_to_write() {
        let err = |t: &str| AdeConfig::parse(t, "f").unwrap_err().message;
        assert!(err("[layout]\nright = [\"changes\"]\n").contains("\"<extension>:<surface>\""));
        assert!(err("[layout.size]\nright = 0\n").contains("1 or more"));
        assert!(err("[keys]\nleader = \"\"\n").contains("ctrl+space"));
        assert!(err("[machines.box]\nssh = \"\"\n").contains("ssh = \"me@box\""));
    }

    /// Every key of the file set, as literals: a new one does not compile until it is here (but for a session's and a
    /// tab's own keys: their lists are taken whole). The yes and no of one table differ in at least one of three sets.
    fn every_key(n: u8) -> AdeConfig {
        let s = |t: &str| Some(format!("{t}{n}"));
        let views = |t: &str| Some(vec![format!("{t}:v{n}")]);
        let first = n == 1;
        AdeConfig {
            layout: Layout {
                left: views("left"),
                right: views("right"),
                below: views("below"),
                hidden: views("hidden"),
                sidebar_top: views("top"),
                sidebar_bottom: views("bottom"),
                folded: views("folded"),
                height: BTreeMap::from([("a:b".to_owned(), format!("{n}%"))]),
                lines: BTreeMap::from([("s-a".to_owned(), format!("line{n}"))]),
                open: BTreeMap::from([("csv".to_owned(), format!("x{n}:table"))]),
                rail: Some(if first { Rail::Icons } else { Rail::Full }),
                mode: Some(if first { Mode::Agent } else { Mode::Ide }),
                motion: Some(if first { Motion::On } else { Motion::Off }),
                size: Size {
                    left: Some(10 + u16::from(n)),
                    right: Some(20 + u16::from(n)),
                    below: Some(30 + u16::from(n)),
                },
            },
            keys: Keys {
                leader: Some(format!("ctrl+{n}")),
                preset: Some(if first {
                    KeyPreset::Vscode
                } else {
                    KeyPreset::Orrery
                }),
                bind: BTreeMap::from([(KEY_COMMANDS[0].to_owned(), format!("ctrl+alt+{n}"))]),
                terminal: Some(vec![KEY_COMMANDS[usize::from(n)].to_owned()]),
            },
            look: Look {
                theme: Some(if first { Theme::Light } else { Theme::System }),
            },
            welcome: Welcome {
                seen: Some(n == 1),
                version: s("1.0."),
                sessions: Some(n == 2),
            },
            machines: BTreeMap::from([(
                "box".to_owned(),
                Machine {
                    ssh: format!("me@{n}"),
                },
            )]),
            migration: Migration {
                old_ade: Some(if first {
                    OldAde::Imported
                } else {
                    OldAde::Skipped
                }),
                cmux: Some(if first {
                    OldAde::Skipped
                } else {
                    OldAde::Imported
                }),
            },
            updates: Updates {
                mode: Some(if first {
                    UpdateMode::Off
                } else {
                    UpdateMode::Auto
                }),
                channel: Some(if first {
                    UpdateChannel::Beta
                } else {
                    UpdateChannel::Stable
                }),
                service: Some(if first {
                    UpdateService::Ask
                } else {
                    UpdateService::Restart
                }),
                extensions: Some(!first),
            },
            notifications: Notifications {
                needs_you: Some(n == 1),
                done: Some(n == 2),
                when: Some(if first {
                    NotifyWhen::Never
                } else {
                    NotifyWhen::Always
                }),
                sound: Some(n == 3),
                cue: Some(if first {
                    NotifyCue::Pop
                } else {
                    NotifyCue::Glass
                }),
                volume: Some(n),
            },
            log: Log { trace: Some(first) },
            feedback: Feedback {
                url: Some(format!("https://example.com/{n}")),
                key: s("key"),
                errors: Some(!first),
            },
            projects: vec![Project {
                name: format!("p{n}"),
                path: "/p".to_owned(),
            }],
            agents: vec![SavedAgent {
                name: format!("a{n}"),
                project: s("p"),
                launcher: "claude".to_owned(),
                folder: "/p".to_owned(),
                branch: s("b"),
                session: s("c"),
            }],
            terminal: Terminal {
                shell: s("sh"),
                copy_on_select: Some(!first),
            },
            shells: vec![ShellDecl {
                name: format!("sh{n}"),
                command: "sh".to_owned(),
                args: vec!["-l".to_owned()],
            }],
            folders: vec![Folder {
                name: format!("f{n}"),
                open: Some(true),
                shown: true,
                pinned: true,
                description: s("about"),
                ask: Some(!first),
                view: Some(format!("browser:page{n}")),
                account: BTreeMap::from([("claude".to_owned(), format!("Work{n}"))]),
            }],
            sessions: vec![Session {
                name: format!("s{n}"),
                id: Some(format!("s-{n}")),
                ..Session::default()
            }],
            tabs: vec![DeskTab {
                panes: vec![format!("s{n}")],
                ..DeskTab::default()
            }],
            new_session: NewSession {
                run: s("claude"),
                branch: s("agent/"),
                worktrees: Some(format!("/wt/{n}")),
                model: s("model"),
                effort: s("effort"),
                ask: AgentAsk {
                    on: Some(first),
                    agent: s("claude"),
                    timeout: Some(60 + u16::from(n)),
                    lines: Some(if first {
                        AskLines::Start
                    } else {
                        AskLines::Never
                    }),
                    simple: AskTier {
                        agent: s("simple"),
                        model: s("small"),
                        effort: s("low"),
                    },
                    intelligent: AskTier {
                        agent: s("hard"),
                        model: s("big"),
                        effort: s("high"),
                    },
                    wrong: None,
                },
                accounts: vec![Account {
                    agent: "claude".to_owned(),
                    name: format!("Work{n}"),
                    folder: Some(format!("~/.claude-work{n}")),
                    usual: false,
                    key: Some(Key::Command(vec!["gh".to_owned(), format!("me{n}")])),
                }],
            },
        }
    }

    #[test]
    fn every_key_is_read_back_alone_and_over_another_file() {
        let dir = tempfile::tempdir().unwrap();
        let [user, ws, empty] = ["user.toml", "ws.toml", "empty.toml"].map(|f| dir.path().join(f));
        for (path, c) in [
            (&user, every_key(1)),
            (&ws, every_key(2)),
            (&empty, AdeConfig::default()),
        ] {
            std::fs::write(path, toml::to_string(&c).unwrap()).unwrap();
        }
        let read = |paths: &[PathBuf]| AdeConfig::layered(paths).unwrap();
        assert_eq!(read(std::slice::from_ref(&user)), every_key(1), "one file");
        let third = dir.path().join("third.toml");
        std::fs::write(&third, toml::to_string(&every_key(3)).unwrap()).unwrap();
        let mut second = every_key(3);
        second.new_session.ask = every_key(2).new_session.ask;
        assert_eq!(read(&[ws.clone(), third]), second, "a third set");
        let mut closer = every_key(2);
        closer.new_session.ask = every_key(1).new_session.ask;
        assert_eq!(
            read(&[user.clone(), ws]),
            closer,
            "the closer wins, but for who is asked"
        );
        assert_eq!(read(&[user, empty]), every_key(1), "an unset key stays");
    }

    #[test]
    fn a_folders_description_and_a_sessions_line_parse_and_merge() {
        let parse = |t: &str| AdeConfig::parse(t, "t").unwrap();
        let mine = parse(
            "[[folders]]\nname = \"a\"\ndescription = \"Cards\"\n[layout.lines]\ns-1 = \"one\"\ns-2 = \"two\"\n",
        );
        assert_eq!(mine.folders[0].description.as_deref(), Some("Cards"));
        assert_eq!(mine.layout.lines["s-1"], "one");
        let both = mine.over(parse("[layout.lines]\ns-2 = \"closer\"\n"));
        assert_eq!(both.layout.lines["s-1"], "one");
        assert_eq!(both.layout.lines["s-2"], "closer");
        assert_eq!(both.folders[0].description.as_deref(), Some("Cards"));
    }

    /// An app from before `[layout.lines]` reads it as an unknown table of `layout`: it stops nothing.
    #[test]
    fn an_unknown_layout_table_leaves_updates_on() {
        let now = crate::kept::InForce {
            unknown: unknown("[layout.later]\ns-1 = \"x\"\n"),
            ..Default::default()
        };
        assert_eq!(now.unknown, ["layout.later"]);
        assert_eq!(now.slip("updates", &["mode", "channel"]), None);
    }

    #[test]
    fn the_workspace_wins_key_by_key() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user.toml");
        let ws = dir.path().join("ws.toml");
        std::fs::write(
            &user,
            "[layout]\nright = [\"a:b\"]\nleft = [\"c:d\"]\n[layout.size]\nright = 30\n[keys]\nleader = \"ctrl+b\"\n[machines.one]\nssh = \"u@one\"\n",
        )
        .unwrap();
        std::fs::write(
            &ws,
            "[layout]\nright = []\n[machines.two]\nssh = \"u@two\"\n",
        )
        .unwrap();
        let c = AdeConfig::layered(&[user, ws, dir.path().join("missing.toml")]).unwrap();
        assert_eq!(
            c.layout.right.as_deref(),
            Some(&[][..]),
            "the workspace's empty list wins"
        );
        assert_eq!(c.layout.left.as_deref(), Some(&["c:d".to_owned()][..]));
        assert_eq!(c.layout.size.right, Some(30));
        assert_eq!(c.leader(), "ctrl+b");
        assert_eq!(c.machines.len(), 2);
    }

    #[test]
    fn the_desktop_mode_is_ide_unless_the_file_says_agent() {
        assert_eq!(
            AdeConfig::parse("", "f")
                .unwrap()
                .layout
                .mode
                .unwrap_or_default(),
            Mode::Ide
        );
        let agent = AdeConfig::parse("[layout]\nmode = \"agent\"\n", "f").unwrap();
        assert_eq!(agent.layout.mode, Some(Mode::Agent));
        assert!(AdeConfig::parse("[layout]\nmode = \"deck\"\n", "f").is_err());
        // The workspace's file wins; unset there keeps the person's.
        let ide = AdeConfig::parse("[layout]\nmode = \"ide\"\n", "f").unwrap();
        assert_eq!(agent.clone().over(ide).layout.mode, Some(Mode::Ide));
        assert_eq!(
            agent.clone().over(AdeConfig::default()).layout.mode,
            Some(Mode::Agent)
        );
    }

    #[test]
    fn hidden_views_are_kept_layered_and_checked() {
        let c = AdeConfig::parse("[layout]\nhidden = [\"changes:panel\"]\n", "f").unwrap();
        assert_eq!(
            c.layout.hidden.as_deref(),
            Some(&["changes:panel".to_owned()][..])
        );
        let err = AdeConfig::parse("[layout]\nhidden = [\"changes\"]\n", "f").unwrap_err();
        assert!(
            err.message.contains("[layout] hidden")
                && err.message.contains("<extension>:<surface>"),
            "{err}"
        );
        let shown = AdeConfig::parse("[layout]\nhidden = []\n", "f").unwrap();
        assert_eq!(
            c.clone().over(shown).layout.hidden.as_deref(),
            Some(&[][..]),
            "the closer file wins"
        );
        assert_eq!(
            c.clone().over(AdeConfig::default()).layout.hidden,
            c.layout.hidden
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let mut hidden = toml_edit::Array::new();
        hidden.push("ci-board:runs");
        set(&path, &["layout", "hidden"], toml_edit::value(hidden)).unwrap();
        assert_eq!(
            AdeConfig::read(&path).unwrap().layout.hidden.as_deref(),
            Some(&["ci-board:runs".to_owned()][..])
        );
        let mut bad = toml_edit::Array::new();
        bad.push("nope");
        assert!(
            set(&path, &["layout", "hidden"], toml_edit::value(bad)).is_err(),
            "refused, nothing written"
        );
    }

    #[test]
    fn sidebar_sections_their_folds_and_heights_are_kept_layered_and_checked() {
        let c = AdeConfig::parse(
            "[layout]\nsidebar-top = [\"backlog:list\"]\nsidebar-bottom = [\"prs:list\"]\nfolded = [\"prs:list\"]\n[layout.height]\n\"backlog:list\" = \"30%\"\n",
            "f",
        )
        .unwrap();
        assert_eq!(
            c.layout.sidebar_top.as_deref(),
            Some(&["backlog:list".to_owned()][..])
        );
        assert_eq!(
            c.layout.sidebar_bottom.as_deref(),
            Some(&["prs:list".to_owned()][..])
        );
        assert_eq!(
            c.layout.folded.as_deref(),
            Some(&["prs:list".to_owned()][..])
        );
        assert_eq!(
            c.layout.height.get("backlog:list").map(String::as_str),
            Some("30%")
        );
        for (text, key) in [
            (
                "[layout]\nsidebar-top = [\"backlog\"]\n",
                "[layout] sidebar-top",
            ),
            ("[layout]\nfolded = [\"x\"]\n", "[layout] folded"),
            ("[layout.height]\nbacklog = \"30%\"\n", "[layout.height]"),
        ] {
            let err = AdeConfig::parse(text, "f").unwrap_err();
            assert!(
                err.message.contains(key) && err.message.contains("<extension>:<surface>"),
                "{err}"
            );
        }
        // Heights merge key by key; the lists, the closer file's whole.
        let closer = AdeConfig::parse(
            "[layout]\nsidebar-top = []\n[layout.height]\n\"prs:list\" = \"240px\"\n",
            "w",
        )
        .unwrap();
        let both = c.over(closer);
        assert_eq!(both.layout.sidebar_top.as_deref(), Some(&[][..]));
        assert_eq!(both.layout.height.len(), 2);
        assert_eq!(
            both.layout.folded.as_deref(),
            Some(&["prs:list".to_owned()][..])
        );
    }

    #[test]
    fn machines_are_added_and_removed_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(
            &path,
            "# mine
[keys]
leader = \"ctrl+b\"
",
        )
        .unwrap();
        set_machine(&path, "box", "me@box").unwrap();
        set_machine(&path, "lab", "ssh://me@lab:2222").unwrap();
        let c = AdeConfig::read(&path).unwrap();
        assert_eq!(c.machines["box"].ssh, "me@box");
        assert_eq!(c.machines.len(), 2);
        assert!(remove_machine(&path, "box").unwrap());
        assert!(!remove_machine(&path, "box").unwrap(), "gone already");
        assert!(remove_machine(&path, "lab").unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with(
                "# mine
"
            ) && !text.contains("machines"),
            "{text}"
        );
        assert!(!remove_machine(&dir.path().join("none.toml"), "box").unwrap());
    }

    #[test]
    fn set_keeps_comments_and_refuses_what_breaks_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(&path, "# mine\n[keys]\nleader = \"ctrl+b\"\n").unwrap();
        let mut right = toml_edit::Array::new();
        right.push("changes:panel");
        set(&path, &["layout", "right"], toml_edit::value(right)).unwrap();
        set(&path, &["layout", "size", "right"], toml_edit::value(39)).unwrap();
        set(
            &path,
            &["machines", "box", "ssh"],
            toml_edit::value("me@box"),
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\n"), "{text}");
        let c = AdeConfig::read(&path).unwrap();
        assert_eq!(
            c.layout.right.as_deref(),
            Some(&["changes:panel".to_owned()][..])
        );
        assert_eq!(c.layout.size.right, Some(39));
        assert_eq!(c.machines["box"].ssh, "me@box");
        set(&path, &["notifications", "volume"], toml_edit::value(150)).unwrap_err();
        assert_eq!(AdeConfig::read(&path).unwrap(), c, "nothing written");
    }

    #[test]
    fn projects_agents_and_migration_parse_and_are_checked() {
        let c = AdeConfig::parse(
            "[migration]\nold-ade = \"imported\"\n\n[[projects]]\nname = \"shop\"\npath = \"/p/shop\"\n\n[[agents]]\nname = \"fix\"\nproject = \"shop\"\nlauncher = \"claude\"\nfolder = \"/w/fix\"\nsession = \"s1\"\n",
            "f",
        )
        .unwrap();
        assert_eq!(c.migration.old_ade, Some(OldAde::Imported));
        assert_eq!(c.projects[0].name, "shop");
        assert_eq!(c.agents[0].session.as_deref(), Some("s1"));
        assert!(c.agents[0].branch.is_none());
        let err = |t: &str| AdeConfig::parse(t, "f").unwrap_err().message;
        assert!(err("[migration]\nold-ade = \"maybe\"\n").contains("unknown variant"));
        assert!(
            err("[[projects]]\nname = \"a\"\npath = \"/a\"\n[[projects]]\nname = \"a\"\npath = \"/b\"\n")
                .contains("twice")
        );
        assert!(
            err("[[agents]]\nname = \"a\"\nlauncher = \"\"\nfolder = \"/a\"\n")
                .contains("needs a `name`")
        );
        assert_eq!(
            unknown("[[agents]]\nname = \"a\"\nlauncher = \"x\"\nfolder = \"/a\"\nmodel = \"m\"\n"),
            ["agents.0.model"]
        );
    }

    #[test]
    fn keys_take_a_preset_and_chords_checked_and_layered() {
        let c = AdeConfig::parse("[keys]\npreset = \"vscode\"\n[keys.bind]\ngoto = \"Ctrl+P\"\nsidebar = \"\"\n[look]\ntheme = \"light\"\n", "t").unwrap();
        assert_eq!(c.keys.preset, Some(KeyPreset::Vscode));
        assert_eq!(c.keys.bind["goto"], "Ctrl+P");
        assert_eq!(c.look.theme, Some(Theme::Light));
        assert_eq!(
            AdeConfig::default().look.theme.unwrap_or_default(),
            Theme::Dark
        );
        let ws = AdeConfig::parse("[keys.bind]\ncommands = \"ctrl+shift+a\"\n", "t").unwrap();
        let both = c.over(ws);
        assert_eq!(
            (both.keys.bind.len(), both.keys.preset),
            (3, Some(KeyPreset::Vscode)),
            "binds merge by command"
        );
        assert_eq!(
            AdeConfig::parse("[keys]\npreset = \"mac\"\n", "t")
                .unwrap()
                .keys
                .preset,
            Some(KeyPreset::Mac)
        );
        let err = |t: &str| AdeConfig::parse(t, "t").unwrap_err().message;
        assert!(err("[keys]\npreset = \"emacs\"\n").contains("unknown variant"));
        assert!(err("[keys.bind]\nfly = \"ctrl+f\"\n").contains("not a command"));
        assert!(err("[keys.bind]\ngoto = \"p\"\n").contains("add ctrl, alt or meta"));
        assert!(err("[keys.bind]\ngoto = \"ctrl+nope\"\n").contains("not a key"));
        assert!(err("[keys.bind]\nquit = \"ctrl+q\"\n").contains("pick another chord"));
        assert!(err("[keys.bind]\ngoto = \"ctrl+space\"\n").contains("is the leader"));
        let two = err("[keys.bind]\ngoto = \"ctrl+p\"\ncommands = \"control+P\"\n");
        assert!(
            two.contains("`commands` and `goto`") && two.contains("ctrl+p"),
            "{two}"
        );
        assert!(err("[look]\ntheme = \"pink\"\n").contains("unknown variant"));
        assert_eq!(parse_chord("Shift+Ctrl+p").unwrap(), "ctrl+shift+p");
        assert_eq!(parse_chord("f2").unwrap(), "f2");
        assert_eq!(parse_chord("alt+1").unwrap(), "alt+1");
        assert_eq!(parse_chord("ctrl+`").unwrap(), "ctrl+`");
        assert!(parse_chord("ctrl+shift").is_err());
    }

    #[test]
    fn keys_terminal_lists_commands_and_refuses_find_and_unknown() {
        assert_eq!(
            AdeConfig::parse("", "t").unwrap().keys.terminal,
            None,
            "unset: the desktop leaves close's chord to a terminal"
        );
        let c = AdeConfig::parse(
            "[keys]
terminal = [\"back\", \"forward\"]
",
            "t",
        )
        .unwrap();
        assert_eq!(
            c.keys.terminal.as_deref(),
            Some(&["back".to_owned(), "forward".to_owned()][..])
        );
        let ws = AdeConfig::parse(
            "[keys]
terminal = []
",
            "t",
        )
        .unwrap();
        assert_eq!(
            c.clone().over(ws).keys.terminal,
            Some(vec![]),
            "the closer file's list wins"
        );
        assert_eq!(
            c.clone().over(AdeConfig::default()).keys.terminal,
            c.keys.terminal,
            "unset keeps the farther one"
        );
        let err = |t: &str| AdeConfig::parse(t, "t").unwrap_err().message;
        let fly = err("[keys]
terminal = [\"fly\"]
");
        assert!(
            fly.contains("not a command") && fly.contains("back, forward"),
            "{fly}"
        );
        assert!(
            err("[keys]
terminal = [\"find\"]
")
            .contains("already runs only while a terminal")
        );
    }

    #[test]
    fn set_with_no_value_takes_the_key_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        set(&path, &["keys", "bind", "goto"], toml_edit::value("ctrl+p")).unwrap();
        assert_eq!(AdeConfig::read(&path).unwrap().keys.bind["goto"], "ctrl+p");
        set(&path, &["keys", "bind", "goto"], toml_edit::Item::None).unwrap();
        assert!(AdeConfig::read(&path).unwrap().keys.bind.is_empty());
        // A second chord on a taken one is refused, nothing written.
        set(&path, &["keys", "bind", "goto"], toml_edit::value("ctrl+p")).unwrap();
        assert!(
            set(
                &path,
                &["keys", "bind", "commands"],
                toml_edit::value("ctrl+p")
            )
            .is_err()
        );
        assert_eq!(AdeConfig::read(&path).unwrap().keys.bind.len(), 1);
    }

    #[test]
    fn sessions_folders_and_shells_parse_and_are_checked() {
        let c = AdeConfig::parse(
            "[terminal]\nshell = \"pwsh\"\n\n[[shells]]\nname = \"pwsh\"\ncommand = \"pwsh.exe\"\nargs = [\"-NoLogo\"]\n\n\
             [[folders]]\nname = \"payments\"\n\n[[sessions]]\nname = \"stripe-retry\"\nfolder = \"payments\"\ndir = \"C:/code/p\"\n\
             branch = \"agent/x\"\nrun = \"claude\"\nshell = \"pwsh\"\nsession = \"s1\"\nmachine = \"box\"\n\n[[sessions]]\nname = \"loose\"\n\n\
             [welcome]\nsessions = true\n",
            "f",
        )
        .unwrap();
        assert_eq!(c.terminal.shell.as_deref(), Some("pwsh"));
        assert_eq!(c.shells[0].args, ["-NoLogo"]);
        assert_eq!(c.folders[0].name, "payments");
        assert_eq!(c.sessions[0].run.as_deref(), Some("claude"));
        assert_eq!(
            c.sessions[1],
            Session {
                name: "loose".into(),
                ..Session::default()
            }
        );
        assert_eq!(c.welcome.sessions, Some(true));
        let err = |t: &str| AdeConfig::parse(t, "f").unwrap_err().message;
        assert!(err("[[folders]]\nname = \"a\"\n[[folders]]\nname = \"a\"\n").contains("twice"));
        assert!(err("[[sessions]]\nname = \"a\"\n[[sessions]]\nname = \"a\"\n").contains("`a-2`"));
        assert!(err("[[shells]]\nname = \"a\"\ncommand = \"x\"\n[[shells]]\nname = \"a\"\ncommand = \"y\"\n").contains("twice"));
        assert!(err("[[folders]]\nname = \" \"\n").contains("empty `name`"));
        assert!(
            err("[[shells]]\nname = \"a\"\ncommand = \"\"\n").contains("command = \"pwsh.exe\"")
        );
        assert!(
            err("[[sessions]]\nname = \"a\"\nfolder = \"nope\"\n")
                .contains("add [[folders]] name = \"nope\"")
        );
        assert!(err("[[sessions]]\nname = \"a\"\nshell = \"zsh\"\n").contains("add a [[shells]]"));
        let t =
            err("[terminal]\nshell = \"zsh\"\n[[shells]]\nname = \"bash\"\ncommand = \"bash\"\n");
        assert!(
            t.contains("use one of bash") && t.contains("system's shell"),
            "{t}"
        );
        assert_eq!(
            unknown("[[sessions]]\nname = \"a\"\ncolour = \"red\"\n"),
            ["sessions.0.colour"]
        );
        assert_eq!(unknown("[terminal]\nfont = \"x\"\n"), ["terminal.font"]);
    }

    #[test]
    fn error_reports_need_a_service_and_errors_false_stops_them() {
        let f = |t: &str| toml::from_str::<Feedback>(t).unwrap();
        assert_eq!(
            f("").reports(),
            Some((Feedback::DEFAULT_URL, Feedback::DEFAULT_KEY)),
            "the shipped key: on by default"
        );
        assert!(
            f("key = \"\"").reports().is_none(),
            "an empty key sends nothing"
        );
        assert_eq!(
            f("key = \"k\"").reports(),
            Some((Feedback::DEFAULT_URL, "k"))
        );
        assert!(f("key = \"k\"\nerrors = false").reports().is_none());
        assert!(f("key = \"k\"\nurl = \"\"").reports().is_none());
    }

    #[test]
    fn tabs_parse_are_checked_and_drop_gone_sessions() {
        let c = AdeConfig::parse(
            "[[sessions]]\nname = \"a\"\n[[sessions]]\nname = \"b\"\n\n[[tabs]]\nname = \"g\"\nsplit = \"column\"\n\
             panes = [\"a\", \"gone\"]\nshown = true\n\n[[tabs]]\npanes = [\"gone\"]\n\n[[tabs]]\npanes = [\"b\", \"a\"]\n\n\
             [[tabs]]\nfile = \"C:/x/r.ts\"\nfrom = \"a\"\n",
            "t",
        )
        .unwrap();
        assert_eq!(c.tabs[0].split, Some(Split::Column));
        let (tabs, warnings) = c.open_tabs();
        let panes: Vec<Vec<String>> = tabs.iter().map(|t| t.panes.clone()).collect();
        assert_eq!(
            panes,
            [vec!["a".to_owned()], vec!["b".to_owned()], vec![]],
            "gone dropped, a tab of none dropped, a session once"
        );
        assert!(tabs[0].shown && tabs[2].file.as_deref() == Some("C:/x/r.ts"));
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("`gone`"));
        // A file or a folder in a web pane (decision 0181) is no session: it is kept.
        let local = AdeConfig::parse("[[sessions]]\nname = \"a\"\n[[tabs]]\npanes = [\"a\", \"file:///C:/site/index.html\"]\n", "t").unwrap().open_tabs();
        assert!(
            local.0[0].panes.len() == 2 && local.1.is_empty(),
            "{local:?}"
        );
        let err = |t: &str| AdeConfig::parse(t, "t").unwrap_err().message;
        assert!(err("[[tabs]]\npanes = []\n").contains("no panes"));
        assert!(err("[[tabs]]\npanes = [\"a\",\"b\",\"c\",\"d\"]\n").contains("3 at most"));
        assert!(err("[[tabs]]\nfile = \"x\"\npanes = [\"a\"]\n").contains("no panes"));
        assert!(AdeConfig::parse("[[sessions]]\nname = \"a\"\n[[sessions]]\nname = \"b\"\n[[tabs]]\npanes = [\"a\"]\nshown = true\n[[tabs]]\npanes = [\"b\"]\nshown = true\n", "t").is_ok());
        assert!(
            err(
                "[[folders]]\nname = \"a\"\nshown = true\n[[folders]]\nname = \"b\"\nshown = true\n"
            )
            .contains("on 2 folders")
        );
        assert!(err("[[tabs]]\npanes = [\"a\"]\nsplit = \"diagonal\"\n").contains("diagonal"));
        assert!(err("[[tabs]]\npanes = [\"a\"]\nfrom = \"a\"\n").contains("without `file`"));
    }

    /// Audit A20: a view's tab is `[[tabs]] view`, alone, passed as written; audit A18: `worktree` needs `dir` and `branch`.
    #[test]
    fn a_view_tab_and_a_worktree_mark_are_checked() {
        let c = AdeConfig::parse(
            "[[tabs]]\nview = \"review:panel\"\nfolder = \"shop\"\n[[folders]]\nname = \"shop\"\n",
            "t",
        )
        .unwrap();
        let (tabs, warnings) = c.open_tabs();
        assert_eq!(
            (tabs[0].view.as_deref(), warnings.len()),
            (Some("review:panel"), 0)
        );
        let err = |t: &str| AdeConfig::parse(t, "t").unwrap_err().message;
        assert!(err("[[tabs]]\nview = \"review:panel\"\npanes = [\"a\"]\n").contains("view alone"));
        assert!(err("[[tabs]]\nview = \"Review\"\n").contains("review:panel"));
        let ok = "[[sessions]]\nname = \"a\"\ndir = \"C:/w/a\"\nbranch = \"a\"\nworktree = true\n";
        assert!(AdeConfig::parse(ok, "t").unwrap().sessions[0].worktree);
        assert!(
            err("[[sessions]]\nname = \"a\"\ndir = \"C:/w/a\"\nworktree = true\n")
                .contains("without `dir` and `branch`")
        );
    }

    #[test]
    fn extension_panes_and_their_items_parse_round_trip_and_are_checked() {
        let text = "[[sessions]]\nname = \"shop\"\n[[tabs]]\npanes = [\"shop\", \"files:editor\", \"browser:page https://example.com/a b\"]\n\
                    [tabs.items]\n\"files:editor\" = [\"src/a.ts\", \"src/b.ts\"]\n[tabs.item]\n\"files:editor\" = \"src/b.ts\"\n";
        let c = AdeConfig::parse(text, "t").unwrap();
        let tab = &c.tabs[0];
        assert_eq!(
            tab.items.as_ref().unwrap()["files:editor"],
            ["src/a.ts", "src/b.ts"]
        );
        assert_eq!(tab.item.as_ref().unwrap()["files:editor"], "src/b.ts");
        let toml = toml::to_string(tab).unwrap();
        assert_eq!(
            &toml::from_str::<DeskTab>(&toml).unwrap(),
            tab,
            "TOML round trip: {toml}"
        );
        assert_eq!(
            serde_json::from_value::<DeskTab>(serde_json::to_value(tab).unwrap()).unwrap(),
            *tab
        );
        assert!(
            AdeConfig::parse(
                "[[sessions]]\nname = \"a\"\n[[tabs]]\npanes = [\"a\"]\n",
                "t"
            )
            .unwrap()
            .tabs[0]
                .items
                .is_none(),
            "an old file loads"
        );

        assert_eq!(pane_kind("files:editor"), Some("files:editor"));
        assert_eq!(pane_kind("files:editor src/a.ts"), Some("files:editor"));
        assert_eq!(
            pane_kind("browser:page https://example.com/a b"),
            Some("browser:page")
        );
        assert_eq!(pane_kind("https://example.com/a:b"), None);
        assert_eq!(pane_kind("file:///C:/x/a:b"), None);
        assert_eq!(pane_kind("shop"), None);
        assert_eq!(pane_kind("a:b:c"), None);
        assert_eq!(pane_kind("Files:editor"), None);
        assert_eq!(pane_kind("-x:y"), None);

        // A session named like a kind is a session: shown once, its second pane dropped as a session is.
        let named = AdeConfig::parse("[[sessions]]\nname = \"x:y\"\n[[sessions]]\nname = \"b\"\n[[tabs]]\npanes = [\"x:y\"]\n[[tabs]]\npanes = [\"x:y\", \"b\"]\n", "t").unwrap();
        let (tabs, warnings) = named.open_tabs();
        assert_eq!(
            (tabs[1].panes.as_slice(), warnings.len()),
            (["b".to_owned()].as_slice(), 0)
        );

        // An entry whose pane is not shown (its session is shown in an earlier tab) goes with it.
        let dropped = AdeConfig::parse("[[sessions]]\nname = \"x:y\"\n[[sessions]]\nname = \"b\"\n[[tabs]]\npanes = [\"x:y\"]\n[[tabs]]\npanes = [\"x:y\", \"b\"]\n[tabs.items]\n\"x:y\" = [\"i\"]\n", "t").unwrap().open_tabs().0;
        assert!(dropped[1].items.is_none() && dropped[1].panes == ["b"]);

        let err = |t: &str| AdeConfig::parse(t, "t").unwrap_err().message;
        assert!(
            err("[[tabs]]\npanes = [\"files:editor\"]\n[tabs.items]\n\"browser:page\" = [\"a\"]\n")
                .contains("add \"browser:page\" to panes")
        );
        assert!(
            err("[[tabs]]\nfile = \"C:/x/a.ts\"\n[tabs.items]\n\"files:editor\" = [\"a\"]\n")
                .contains("add \"files:editor\" to panes")
        );
        assert!(
            err("[[tabs]]\npanes = [\"files:editor\"]\n[tabs.item]\n\"files:editor\" = \"x\"\n")
                .contains("not one of its items (none)")
        );
        assert!(err("[[tabs]]\npanes = [\"files:editor\"]\n[tabs.items]\n\"files:editor\" = [\"a\"]\n[tabs.item]\n\"files:editor\" = \"x\"\n").contains("(a)"));
    }

    #[test]
    fn sessions_layer_as_lists_and_the_default_shell_key_by_key() {
        let user = AdeConfig::parse(
            "[terminal]\nshell = \"a\"\n[[shells]]\nname = \"a\"\ncommand = \"a\"\n[[folders]]\nname = \"f\"\n[[sessions]]\nname = \"s\"\n",
            "u",
        )
        .unwrap();
        let ws = AdeConfig::parse("[[sessions]]\nname = \"w\"\n", "w").unwrap();
        let c = user.clone().over(ws);
        assert_eq!(c.sessions[0].name, "w", "the closer list replaces");
        assert_eq!(
            (c.folders.len(), c.shells.len()),
            (1, 1),
            "an empty list leaves the farther one"
        );
        assert_eq!(c.terminal.shell.as_deref(), Some("a"));
        assert_eq!(user.clone().over(AdeConfig::default()), user);
    }

    #[test]
    fn new_session_defaults_parse_layer_and_are_checked() {
        let c = AdeConfig::parse("[new-session]\nrun = \"claude\"\nbranch = \"agent/{name}\"\nworktrees = \"{repo}-worktrees\"\n", "u").unwrap();
        assert_eq!(c.new_session.run.as_deref(), Some("claude"));
        assert_eq!(c.new_session.branch.as_deref(), Some("agent/{name}"));
        let ws = AdeConfig::parse("[new-session]\nrun = \"pwsh\"\n", "w").unwrap();
        let both = c.clone().over(ws);
        assert_eq!(
            (
                both.new_session.run.as_deref(),
                both.new_session.worktrees.as_deref()
            ),
            (Some("pwsh"), Some("{repo}-worktrees")),
            "key by key"
        );
        for ok in ["~/wt", "~", "C:\\wt", "D:/wt", "/srv/wt", "{repo}/../wt"] {
            AdeConfig::parse(&format!("[new-session]\nworktrees = '{ok}'\n"), "f").unwrap();
        }
        let err = |t: &str| AdeConfig::parse(t, "f").unwrap_err().message;
        assert!(err("[new-session]\nrun = \" \"\n").contains("run is empty"));
        assert!(
            err("[new-session]\nbranch = \"agent {name}\"\n")
                .contains("like branch = \"agent/{name}\"")
        );
        assert!(err("[new-session]\nbranch = \"{name}/\"\n").contains("ends with /"));
        assert!(err("[new-session]\nbranch = \"\"\n").contains("no branch name"));
        assert!(err("[new-session]\nworktrees = \"wt\"\n").contains("not a whole path"));
        assert!(err("[new-session]\nworktrees = \"\"\n").contains("not a whole path"));
        assert_eq!(
            unknown("[new-session]\ntool = \"x\"\n"),
            ["new-session.tool"]
        );
    }

    #[test]
    fn names_are_made_unique() {
        let taken = ["a", "a-2"];
        assert_eq!(unique_name("b", |n| taken.contains(&n)), "b");
        assert_eq!(unique_name("a", |n| taken.contains(&n)), "a-3");
    }

    #[test]
    fn import_adds_only_what_is_new_and_keeps_comments() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(
            &path,
            "# mine\n[[agents]]\nname = \"fix\"\nlauncher = \"codex\"\nfolder = \"/w/other\"\n",
        )
        .unwrap();
        let projects = [Project {
            name: "shop".into(),
            path: "/p/shop".into(),
        }];
        let agent = |name: &str, folder: &str| SavedAgent {
            name: name.into(),
            project: Some("shop".into()),
            launcher: "claude".into(),
            folder: folder.into(),
            branch: Some("feat/x".into()),
            session: None,
        };
        let agents = [agent("fix", "/w/fix"), agent("other", "/w/other")];
        let added = import(&path, &projects, &agents, Some(OldAde::Imported)).unwrap();
        assert_eq!(added.projects.len(), 1);
        assert_eq!(added.agents.len(), 1, "/w/other is there already");
        assert_eq!(added.agents[0].name, "fix-2");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\n"), "{text}");
        let c = AdeConfig::read(&path).unwrap();
        assert_eq!(c.migration.old_ade, Some(OldAde::Imported));
        assert_eq!(c.agents[1].project.as_deref(), Some("shop"));
        let again = import(&path, &projects, &agents, None).unwrap();
        assert_eq!(again, Additions::default(), "a second run adds nothing");
        assert_eq!(AdeConfig::read(&path).unwrap(), c);
        set_migration(&path, OldAde::Skipped).unwrap();
        assert_eq!(
            AdeConfig::read(&path).unwrap().migration.old_ade,
            Some(OldAde::Skipped)
        );
    }
}
