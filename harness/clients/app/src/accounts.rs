//! The person's accounts of one agent, side by side: a name and a folder in `[[new-session.accounts]]`, and here what
//! makes it the account of a session ([`fill`]) and what adds one, asks after it and takes it away ([`serve`]). One of an
//! agent whose sign-in does not move with its folder has a `key` too, which says where its key comes from
//! ([`crate::account_key`]).
//!
//! - `orrery.accountAdd { agent, name, folder?, key?, usual?, back? }` -> `{ account, signedIn }`: asks the agent about an empty
//!   folder first (a sign-in it finds there is one that does not follow the folder, and nothing is added), makes the folder
//!   when it is missing, then writes the row. A row that is there already only gets its folder. No `folder`: the row names
//!   the usual account, never by a name that sessions or folders already use: it is one of an account that went, and they
//!   would start on the usual one, unsaid. `usual`: a name for that one, in the same write. `back`: a removed row again, which was asked about
//!   when it was added: the agent is not. `signedIn` is null when nobody says. `key`: as in the file, or a line as typed;
//!   in place of the question it must be had, and be neither the usual account's key nor another account's.
//! - `orrery.accountState { agent, name? }` -> `{ signedIn }`, a yes kept for a minute, a no never.
//! - `orrery.accountRemove { agent, name }` -> `{}`: the row goes, the folder stays.
//!
//! A refusal is `{ code, refused: { why, fix } }`. A session on an account that cannot be had does not start: never on
//! another one.
//!
//! The app started from a session on an added account is on the usual ones all the same ([`leave_a_session`]).
//!
//! Limits: no file of an account's folder is opened. What a sign-in's question prints is looked through for the launcher's
//! `signed-out` and dropped. What an account took away (a key of the person's) is not given back to an app started there.
//! Which folder was the person's usual one, when they had set the variable, is not known there either: the default is used,
//! and said (`unsure`).
//! The usual account's key is known only when it is in the variable its agent reads, never the sign-in the agent keeps.
//! What the folder is signed in to is not known. A new folder is its owner's alone; one that is there keeps its rights.
//! Accounts are for this computer. A launcher a repository declares has none, nor one it stands in for.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::future::join_all;
use orrery_config::ade::{self, Account, Accounts, AdeConfig, Key, Session};
use orrery_config::atomic;
use orrery_ext_api::LauncherDecl;
use orrery_ext_api::manifest::LauncherAccount;
use orrery_platform::Files as _;
use orrery_proto::terminal::{
    ACCOUNT_VARS_ENV, TERMINAL_OPEN_ACCOUNT, TERMINAL_OPEN_ACCOUNT_KEY, account_variable,
};
use parking_lot::Mutex;
use serde::Deserialize as _;
use serde_json::{Value, json};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table};

use crate::account_key::{self, No};
use crate::agent_ask::{self, End};
use crate::host::{Core, Exts};
use crate::node::Node;
use crate::{config_watch, extensions};

/// What an agent has to say whether it is signed in.
const READY: Duration = Duration::from_secs(2);
/// The fix of everything that stops an account from being added.
const NOTHING: &str = "Nothing was added";

/// Told an account that was added (`true`) or removed: the desktop keeps Orrery's skill in it.
pub type Told = Arc<dyn Fn(&Account, bool) + Send + Sync>;

/// A refusal the shell knows by its code.
fn no(code: &str, why: impl Into<String>, fix: impl Into<String>) -> String {
    json!({ "code": code, "refused": { "why": why.into(), "fix": fix.into() } }).to_string()
}

fn not_added(why: impl Into<String>) -> String {
    no("account-not-added", why, NOTHING)
}

/// What [`leave_a_session`] took out: whether the person had set one of these to a folder of their own is not known.
static TAKEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Takes out of this process what the session it was started in put there for its account: that folder is not the person's
/// usual one, for this app nor for what it starts. A person's own setting of the variable stays. The mark stays too: a node
/// refuses to start from there.
pub fn leave_a_session() {
    let names = std::env::var(ACCOUNT_VARS_ENV).unwrap_or_default();
    let mut taken = TAKEN.lock();
    for name in names.split(',').filter(|n| account_variable(n)) {
        taken.push(name.to_owned());
        // SAFETY: called before any thread starts.
        unsafe { std::env::remove_var(name) };
    }
}

/// The person's accounts, each checked against its agent's usual folder and whether that agent wants a key.
pub(crate) fn all(exts: &Exts) -> Accounts {
    fitting(exts, ade::accounts(|agent| usual(exts, agent)))
}

/// `found` with each row whose `key` does not fit its agent among the wrong ones.
fn fitting(exts: &Exts, mut found: Accounts) -> Accounts {
    for row in std::mem::take(&mut found.rows) {
        match unfit(exts, &row) {
            None => found.rows.push(row),
            Some(why) => found.wrong.push((row, why)),
        }
    }
    found
}

/// Why `row` cannot be an account of its agent: it lacks the key that one wants, or has one that would be read by nobody.
fn unfit(exts: &Exts, row: &Account) -> Option<String> {
    row.folder.as_ref()?;
    let (l, _) = launcher(exts, &row.agent)?;
    match (&l.account.as_ref()?.key, &row.key) {
        (Some(_), None) => Some(format!(
            "it has no `key`: the sign-in of {} does not move with the folder, so say where this account's key comes from, like key = \"$WORK_KEY\"",
            l.title
        )),
        (None, Some(_)) => Some(format!(
            "it has a `key`, and {} keeps its sign-in in the folder: remove `key`",
            l.title
        )),
        _ => None,
    }
}

/// Whether `s` is on an account of its own. A name that is in no row counts: it is not known to be the usual one.
pub(crate) fn on_its_own(config: &AdeConfig, s: &Session) -> bool {
    s.account.as_ref().is_some_and(|name| {
        !config
            .new_session
            .accounts
            .iter()
            .any(|a| Some(&a.agent) == s.run.as_ref() && a.name == *name && a.usual)
    })
}

/// Marks the rows of `ownDefaults.accounts` that do not hold with `why`.
pub(crate) fn mark(core: &Core, list: &mut Value) {
    let rows = list
        .get_mut("ownDefaults")
        .and_then(|d| d.get_mut("accounts")?.as_array_mut());
    let Some(rows) = rows.filter(|r| !r.is_empty()) else {
        return;
    };
    let wrong = all(&core.installed()).wrong;
    for row in rows {
        if let Some((_, why)) = wrong.iter().find(|(a, _)| json!(a) == *row) {
            row["why"] = json!(why);
        }
    }
}

/// The launcher `agent` of the person's or of Orrery's, and its folder. None when a repository declares that id too:
/// which of the two the window starts is not known here.
fn launcher(exts: &Exts, agent: &str) -> Option<(LauncherDecl, PathBuf)> {
    let of = |e: &extensions::Installed| {
        let l = e.manifest.launchers().iter().find(|l| l.id == agent)?;
        Some((l.clone(), e.dir.clone()))
    };
    let theirs = |e: &extensions::Installed| e.workspace && of(e).is_some();
    if exts.scanned.iter().any(theirs) {
        return None;
    }
    exts.scanned.iter().chain(&exts.shipped).find_map(of)
}

/// Where the agent of `a` keeps its folder without an account, as the person reads it.
fn usual_folder(a: &LauncherAccount) -> String {
    let set = std::env::var(&a.folder).ok();
    set.filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| a.usual.clone())
}

/// A launcher's `account` as the window reads it: its usual folder, with `unsure` the variable of it that was taken out, and
/// with `key` that each added account says where its key comes from.
pub(crate) fn told(a: &LauncherAccount) -> Value {
    let mut account = json!({ "usual": usual_folder(a) });
    if TAKEN.lock().contains(&a.folder) {
        account["unsure"] = json!(a.folder);
    }
    if let Some(variable) = &a.key {
        account["key"] = json!({ "variable": variable });
        if let Some(example) = &a.key_example {
            account["key"]["example"] = json!(example);
        }
    }
    account
}

fn usual(exts: &Exts, agent: &str) -> Option<PathBuf> {
    let folder = usual_folder(&launcher(exts, agent)?.0.account?);
    let row = Account {
        folder: Some(folder),
        ..Account::default()
    };
    row.path()
}

/// `path` as the agent is given it: the same text at each start, since some agents name their sign-in by it.
fn written(path: &Path) -> Result<String, String> {
    let text = path
        .to_str()
        .ok_or_else(|| format!("{} is not Unicode", path.display()))?;
    Ok(if std::path::MAIN_SEPARATOR == '\\' {
        text.replace('\\', "/")
    } else {
        text.to_owned()
    })
}

/// A `terminal.open` that names an account, with what `node` takes in its place: the variable that moves the agent's
/// folder, the ones that would win over it, and its key when it has one.
///
/// # Errors
///
/// The account cannot be had: nothing is to be opened.
pub(crate) fn fill(core: &Core, node: Option<&Node>, mut request: Value) -> Result<Value, String> {
    let text = |k: &str| request[k].as_str().unwrap_or_default().to_owned();
    let (agent, name, session) = (text("launcher"), text("account"), text("name"));
    let exts = core.installed();
    let found = launcher(&exts, &agent);
    let title = found.as_ref().map_or(&agent, |(l, _)| &l.title);
    let is = |a: &Account| a.agent == agent && a.name == name;
    let rows = all(&exts);
    let Some(row) = rows.rows.iter().find(|a| is(a)) else {
        let why = match rows.wrong.iter().find(|(a, _)| is(a)) {
            Some((_, why)) => format!("The account {name} of {title} does not hold: {why}"),
            None => format!("No account {name} of {title} in your file"),
        };
        return Err(no(
            "account-unknown",
            why,
            "Pick another one in Edit session",
        ));
    };
    let fields = request
        .as_object_mut()
        .ok_or_else(|| "a request is a JSON object with `t`".to_owned())?;
    fields.remove("launcher");
    fields.remove("account");
    // A name of the usual account.
    let Some(path) = row.path() else {
        return Ok(request);
    };
    let Some(a) = found.as_ref().and_then(|(l, _)| l.account.as_ref()) else {
        return Err(no(
            "account-launcher",
            format!("{title}'s extension does not know accounts"),
            "Update it in Add-ons",
        ));
    };
    if !path.is_dir() {
        let folder = row.folder.as_deref().unwrap_or_default();
        return Err(no(
            "account-folder",
            format!("{name}'s folder {folder} is not there"),
            "Make it and sign in again, or pick another account in Edit session",
        ));
    }
    // Before its key is got: no command runs for a session that cannot start.
    let lacks = |n: &Node| {
        !n.lists(TERMINAL_OPEN_ACCOUNT)
            || (row.key.is_some() && !n.lists(TERMINAL_OPEN_ACCOUNT_KEY))
    };
    if node.is_some_and(lacks) {
        return Err(no(
            "account-service",
            "This computer's Orrery service is older than the app and would use your usual account",
            format!("Restart the service, then start {session} again"),
        ));
    }
    let folder =
        written(&path).map_err(|why| no("account-folder", why, "Give it another folder"))?;
    let mut account = json!({ "name": name, "env": { &a.folder: folder }, "unset": a.unset });
    if let (Some(variable), Some(key)) = (&a.key, &row.key) {
        let got = core.rt.block_on(account_key::get(key, variable));
        let got = got.map_err(|why| {
            no(
                "account-key",
                format!("{name}'s key could not be had: {why}"),
                "Put its `key` right in config-ade.toml, or pick another account in Edit session",
            )
        })?;
        account["env"][variable.as_str()] = json!(got.expose());
        account["key"] = json!(variable);
    }
    fields.insert("account".to_owned(), account);
    Ok(request)
}

/// The shell's calls (module docs), each on a thread of its own: an agent's program may be waited for.
pub fn serve(core: &Core, told: Told) {
    type Call = fn(&Core, &Told, &Value) -> Result<Value, String>;
    let calls: [(&str, Call); 3] = [
        ("orrery.accountAdd", add),
        ("orrery.accountState", |core, _, d| state(core, d)),
        ("orrery.accountRemove", remove),
    ];
    for (name, run) in calls {
        let (core, told) = (core.clone(), Arc::clone(&told));
        core.shell.clone().handle(name, move |call| {
            let (core, told) = (core.clone(), Arc::clone(&told));
            std::thread::spawn(move || {
                let r = run(&core, &told, call.data());
                call.reply(r);
            });
        });
    }
}

fn person_file() -> Result<PathBuf, String> {
    ade::user_path()
        .ok_or_else(|| "no home directory: set ORRERY_HOME, or HOME / USERPROFILE".to_owned())
}

fn does_not_know(agent: &str) -> String {
    no(
        "account-launcher",
        format!("`{agent}` is no agent of yours that knows accounts"),
        "Update its extension in Add-ons",
    )
}

/// What an agent says of its sign-in.
enum Said {
    In,
    Out,
    /// Nothing, and why.
    Nothing(String),
}

/// Asks `l` whether it is signed in: on its usual account as a session would start, or in the folder `on`. One question at
/// a time.
fn ask(core: &Core, l: &LauncherDecl, dir: &Path, a: &LauncherAccount, on: Option<&Path>) -> Said {
    static ONE: Mutex<()> = Mutex::new(());
    let what = format!("`{} {}`", l.command, a.ready.join(" "));
    let failed = |why: &dyn std::fmt::Display| Said::Nothing(format!("{what} did not run: {why}"));
    let Some(home) = orrery_config::layer::user_dir() else {
        return failed(&"no Orrery home was found");
    };
    let cwd = match agent_ask::empty_folder(&home) {
        Ok(dir) => dir,
        Err(e) => return failed(&e),
    };
    let mut cmd = agent_ask::outside(l, dir);
    cmd.args(&a.ready).envs(&l.env).current_dir(cwd);
    if let Some(folder) = on {
        for name in &a.unset {
            cmd.env_remove(name);
        }
        match written(folder) {
            Ok(folder) => cmd.env(&a.folder, folder),
            Err(why) => return failed(&why),
        };
    }
    let _one = ONE.lock();
    let mut quits = agent_ask::ENDED.subscribe();
    let ran = agent_ask::run(cmd, Vec::new(), READY, &mut quits);
    match core.rt.block_on(ran) {
        Ok(o) if says(&o.out, &a.signed_out) || says(&o.err, &a.signed_out) => Said::Out,
        Ok(o) if o.ok => Said::In,
        Ok(_) => Said::Nothing(format!("{what} did not say whether it is signed in")),
        Err(End::Start(e) | End::Io(e)) => failed(&e),
        Err(End::Timeout) => {
            Said::Nothing(format!("{what} did not answer in {} s", READY.as_secs()))
        }
        Err(End::TooMuch) => Said::Nothing(format!("{what} said too much")),
        Err(End::Quit) => failed(&"the app quits"),
    }
}

/// Whether `text` holds `word`, whatever their spaces: JSON comes on one line or on several.
fn says(text: &[u8], word: &str) -> bool {
    let bare = |s: &str| s.split_whitespace().collect::<String>();
    bare(&String::from_utf8_lossy(text)).contains(&bare(word))
}

/// Whether a folder keeps `l`'s sign-in apart: in an empty one it must say that it is signed out.
fn apart(core: &Core, l: &LauncherDecl, dir: &Path, a: &LauncherAccount) -> Result<(), String> {
    let home = orrery_config::layer::user_dir().ok_or("no Orrery home was found")?;
    let trial = home.join("tmp").join("account");
    let said = atomic::locked(&trial, || {
        // One left by a crash.
        match std::fs::remove_dir_all(&trial) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => std::fs::create_dir(&trial)?,
        }
        let said = ask(core, l, dir, a, Some(&trial));
        if let Err(e) = std::fs::remove_dir_all(&trial) {
            let why = format!("{} was not deleted: {e}", trial.display());
            crate::log::warn("accounts", &why);
        }
        Ok(said)
    });
    match said.and_then(|s| s) {
        Ok(Said::Out) => Ok(()),
        Ok(Said::In) => Err(format!(
            "{} says it is signed in with an empty folder, so two folders would share one account. A Console sign-in without a key does this",
            l.title
        )),
        Ok(Said::Nothing(why)) => Err(format!(
            "Whether two accounts of {} stay apart could not be checked: {why}. Update {0}, or see what the command says in a terminal, then try again",
            l.title
        )),
        Err(e) => Err(format!("{} cannot be used: {e}", trial.display())),
    }
}

/// Whether the key `key` names can be had and is `row`'s alone: neither the one `variable` gives the usual account, called
/// `usual`, nor that of another account of its agent. All are got at the same time.
fn key_apart(
    core: &Core,
    exts: &Exts,
    row: &Account,
    key: &Key,
    variable: &str,
    usual: Option<&str>,
) -> Result<(), String> {
    let rows = all(exts).rows;
    let of_agent = || rows.iter().filter(|r| r.agent == row.agent);
    let others: Vec<(&str, &Key)> = of_agent()
        .filter(|r| r.name != row.name)
        .filter_map(|r| Some((r.name.as_str(), r.key.as_ref()?)))
        .collect();
    let asked = others.iter().map(|(_, k)| *k).chain([key]);
    let asked = asked.map(|k| account_key::get(k, variable));
    let mut got = core.rt.block_on(join_all(asked));
    let mine = match got.pop() {
        Some(Ok(mine)) => mine,
        Some(Err(No::Start(_))) | None => {
            return Err("That command was not found. If you pasted a key, put it in a variable and type its name, like $WORK_KEY".to_owned());
        }
        Some(Err(No::Said(why))) => return Err(why),
    };
    let same =
        |of: &str| Err(format!("This key is the one of {of}, so both would be one account"));
    for ((name, _), theirs) in others.iter().zip(got) {
        match theirs {
            Ok(theirs) if theirs == mine => return same(name),
            Ok(_) => {}
            Err(why) => {
                return Err(format!(
                    "The key of {name} could not be had, so whether both are one account is not known: {why}"
                ));
            }
        }
    }
    if std::env::var(variable).is_ok_and(|v| v.trim() == mine.expose()) {
        let named = of_agent().find(|r| r.usual).map(|r| r.name.as_str());
        return same(usual.or(named).unwrap_or("Usual"));
    }
    Ok(())
}

/// Those of `new` that `text`, the person's file, does not have. `back`: they were there, and what is on them stays.
///
/// # Errors
///
/// One of `new` that would not hold there, with why.
fn missing(text: &str, new: &[Account], back: bool, exts: &Exts) -> Result<Vec<Account>, String> {
    let (mut config, unknown) =
        AdeConfig::parse_noting(text, "config-ade.toml").map_err(|e| e.message)?;
    let same = |a: &Account, b: &Account| a.agent == b.agent && a.name == b.name;
    let have = &mut config.new_session.accounts;
    let there = |h: &Account, n: &Account| same(h, n) && h.path() == n.path() && h.key == n.key;
    let left: Vec<Account> = new
        .iter()
        .filter(|n| !have.iter().any(|h| there(h, n)))
        .cloned()
        .collect();
    have.extend(left.iter().cloned());
    let used = |a: &&Account| {
        let on = |agent: Option<&String>, name: Option<&String>| {
            (agent, name) == (Some(&a.agent), Some(&a.name))
        };
        let sessions = &config.sessions;
        let folders = &config.folders;
        sessions
            .iter()
            .any(|s| on(s.run.as_ref(), s.account.as_ref()))
            || folders
                .iter()
                .any(|f| on(Some(&a.agent), f.account.get(&a.agent)))
    };
    if let Some(a) = left.iter().filter(|a| a.usual && !back).find(used) {
        return Err(format!(
            "Sessions or a folder of yours are on an account {}, which your file no longer has: they would start on the usual one. Give it another name",
            a.name
        ));
    }
    let found = ade::accounts_of(&config, &unknown, |agent| usual(exts, agent));
    let wrong = fitting(exts, found).wrong;
    match wrong.iter().find(|(w, _)| new.iter().any(|n| same(n, w))) {
        Some((w, why)) => Err(format!("{} does not hold: {why}", w.name)),
        None => Ok(left),
    }
}

fn put(doc: &mut DocumentMut, rows: Vec<Account>) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    let table = doc.entry("new-session").or_insert_with(|| {
        let mut t = Table::new();
        t.set_implicit(true);
        Item::Table(t)
    });
    let list = table
        .as_table_mut()
        .ok_or("`new-session` is not a table: fix the file, then try again")?
        .entry("accounts")
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or("`accounts` is written on one line: write each as [[new-session.accounts]], then try again")?;
    for a in rows {
        let mut row = Table::new();
        row.insert("agent", toml_edit::value(a.agent));
        row.insert("name", toml_edit::value(a.name));
        match a.folder {
            Some(folder) => row.insert("folder", toml_edit::value(folder)),
            None => row.insert("usual", toml_edit::value(true)),
        };
        match a.key {
            Some(Key::Variable(name)) => {
                row.insert("key", toml_edit::value(format!("${name}")));
            }
            Some(Key::Command(words)) => {
                let words: Array = words.into_iter().collect();
                row.insert("key", toml_edit::value(words));
            }
            // A wrong one does not get here: `missing` refuses it.
            Some(Key::Wrong) | None => {}
        }
        list.push(row);
    }
    Ok(())
}

fn add(core: &Core, told: &Told, d: &Value) -> Result<Value, String> {
    let text = |k: &str| {
        let v = d[k].as_str().map(str::trim).filter(|v| !v.is_empty());
        v.map(str::to_owned)
    };
    let (Some(agent), Some(name)) = (text("agent"), text("name")) else {
        return Err(not_added("An account needs an agent and a name"));
    };
    let exts = core.installed();
    let Some((l, dir)) = launcher(&exts, &agent) else {
        return Err(does_not_know(&agent));
    };
    let Some(a) = &l.account else {
        return Err(does_not_know(&agent));
    };
    let row = Account {
        agent: agent.clone(),
        name: name.clone(),
        usual: text("folder").is_none(),
        folder: text("folder"),
        key: match &d["key"] {
            Value::Null => None,
            Value::String(_) => text("key").map(|line| Key::typed(&line)),
            written => Some(Key::deserialize(written).unwrap_or(Key::Wrong)),
        },
    };
    let named = text("usual").map(|name| Account {
        agent,
        name,
        usual: true,
        ..Account::default()
    });
    let new: Vec<Account> = named.into_iter().chain([row.clone()]).collect();
    let file = person_file()?;
    let back = d["back"] == true;
    let left = missing(&config_watch::writable(&file)?, &new, back, &exts).map_err(not_added)?;

    // What `ready` says of a folder is not what a key signs in to.
    let asks = !a.ready.is_empty() && a.key.is_none() && !back;
    let mut signed_in = None;
    let mut made = None;
    if let Some(folder) = row.path() {
        if left.contains(&row) && !back {
            if let (Some(variable), Some(key)) = (&a.key, &row.key) {
                let usual = text("usual");
                key_apart(core, &exts, &row, key, variable, usual.as_deref())
                    .map_err(not_added)?;
            } else if asks {
                apart(core, &l, &dir, a).map_err(not_added)?;
            }
        }
        let was = folder.is_dir();
        orrery_platform::Os::create_private_dir(&folder)
            .map_err(|e| not_added(format!("{} was not made: {e}", folder.display())))?;
        if !was {
            // What was known of the one before it.
            extensions::forget_detected();
            made = Some(folder.clone());
        }
        if asks {
            signed_in = match ask(core, &l, &dir, a, Some(&folder)) {
                Said::In => Some(true),
                Said::Out => Some(false),
                Said::Nothing(_) => None,
            };
        }
    }
    // Checked again on what the file holds now: another window may have added one meanwhile.
    ade::edit(&file, |doc| {
        put(doc, missing(&doc.to_string(), &new, back, &exts)?)
    })
    .map_err(|e| {
        // Nothing was added: nor its folder, unless something is in it by now.
        if let Some(folder) = &made {
            let _ = std::fs::remove_dir(folder);
        }
        not_added(e.message)
    })?;
    if row.folder.is_some() {
        told(&row, true);
    }
    Ok(json!({ "account": name, "signedIn": signed_in }))
}

fn state(core: &Core, d: &Value) -> Result<Value, String> {
    let agent = d["agent"].as_str().unwrap_or_default();
    let exts = core.installed();
    let Some((l, dir)) = launcher(&exts, agent) else {
        return Err(does_not_know(agent));
    };
    let Some(a) = &l.account else {
        return Err(does_not_know(agent));
    };
    let on = match d["name"].as_str().filter(|n| !n.is_empty()) {
        None => None,
        Some(name) => all(&exts)
            .rows
            .iter()
            .find(|r| r.agent == agent && r.name == name)
            .ok_or_else(|| {
                let why = format!("No account {name} of {} in your file", l.title);
                no("account-unknown", why, "Pick another one")
            })?
            .path(),
    };
    if a.ready.is_empty() || (on.is_some() && a.key.is_some()) {
        return Ok(json!({ "signedIn": null }));
    }
    // Asked, an agent could make it.
    if on.as_ref().is_some_and(|p| !p.is_dir()) {
        extensions::forget_detected();
        return Ok(json!({ "signedIn": false }));
    }
    let mut said = Some(true);
    let at = on.as_ref().map(|p| p.display().to_string());
    let key = format!("account|{agent}|{}", at.unwrap_or_default());
    extensions::detected(&key, Instant::now(), || {
        said = match ask(core, &l, &dir, a, on.as_deref()) {
            Said::In => Some(true),
            Said::Out => Some(false),
            Said::Nothing(_) => None,
        };
        said == Some(true)
    });
    Ok(json!({ "signedIn": said }))
}

/// The lines above `t`, which its parser gives to it.
fn note(t: &Table) -> String {
    let lines = t.decor().prefix().and_then(|p| p.as_str());
    lines.unwrap_or_default().to_owned()
}

/// Puts `text`, the comments above a table that was at `at` and went, above the one that follows it, or at the end.
fn keep_note(doc: &mut DocumentMut, at: usize, text: &str) {
    fn each(t: &mut Table, f: &mut dyn FnMut(&mut Table)) {
        f(t);
        for (_, item) in t.iter_mut() {
            match item {
                Item::Table(t) => each(t, f),
                Item::ArrayOfTables(list) => list.iter_mut().for_each(|t| each(t, f)),
                _ => {}
            }
        }
    }
    let mut next: Option<usize> = None;
    each(doc.as_table_mut(), &mut |t| {
        let after = t.position().filter(|p| *p > at && !t.is_implicit());
        next = [next, after].into_iter().flatten().min();
    });
    if next.is_none() {
        let end = doc.trailing().as_str().unwrap_or_default().to_owned();
        return doc.set_trailing(format!("{text}{end}"));
    }
    each(doc.as_table_mut(), &mut |t| {
        if t.position() == next && !t.is_implicit() {
            let own = note(t);
            t.decor_mut().set_prefix(format!("{text}{own}"));
        }
    });
}

fn remove(core: &Core, told: &Told, d: &Value) -> Result<Value, String> {
    let text = |k: &str| d[k].as_str().unwrap_or_default();
    let (agent, name) = (text("agent"), text("name"));
    let file = person_file()?;
    config_watch::writable(&file)?;
    // One that does not hold can be on the usual folder: nothing is taken out of that.
    let held = all(&core.installed()).rows;
    ade::edit(&file, |doc| {
        let gone = || format!("no account `{name}` of `{agent}` is in the file: it was removed already");
        let table = doc
            .get_mut("new-session")
            .and_then(Item::as_table_mut)
            .ok_or_else(gone)?;
        let list = table
            .get_mut("accounts")
            .and_then(Item::as_array_of_tables_mut)
            .ok_or_else(gone)?;
        let is = |r: &Table, k: &str, v: &str| r.get(k).and_then(Item::as_str).unwrap_or_default() == v;
        let at: Vec<usize> = (0..list.len())
            .filter(|i| {
                list.get(*i)
                    .is_some_and(|r| is(r, "agent", agent) && is(r, "name", name))
            })
            .collect();
        let above = match at[..] {
            [] => return Err(gone()),
            [one] => {
                let row = list.get(one).map(|r| (r.position(), note(r)));
                list.remove(one);
                row
            }
            _ => return Err(format!("two accounts of `{agent}` are called `{name}`: take one out of the file by hand")),
        };
        if list.is_empty() {
            table.remove("accounts");
            // A `[new-session]` the person wrote stays: comments of theirs can be under it.
            if table.is_empty() && table.is_implicit() {
                doc.remove("new-session");
            }
        }
        if let Some((Some(at), text)) = above.filter(|(_, text)| text.contains('#')) {
            keep_note(doc, at, &text);
        }
        Ok(())
    })
    .map_err(|e| format!("{}: {}", e.file, e.message))?;
    let row = held.iter().find(|a| a.agent == agent && a.name == name);
    if let Some(row) = row.filter(|a| a.folder.is_some()) {
        told(row, false);
    }
    Ok(json!({}))
}
