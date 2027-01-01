//! Orrery's skill in the agent CLIs, from the desktop (decision 0189 §6 to §8): the first-start dialog and
//! Settings › Skill (`ui/skills.tsx`) ask the host; the writing is `orrery_skills::agents`, as `orrery skills` does.
//!
//! `orrery.skills { op, ids? }` answers `{ key, keyError, agents, failed, kept }`: `skills.install` as written
//! (`"all"`, `"off"`, a list, or null when nobody was asked), every agent found with its state and `place` (where
//! the skill goes, `~`-relative), and what an op could not do (one entry per agent, with the fix) or kept.
//!
//! - `status`: nothing changes.
//! - `install`: no `ids`, every agent found and the key `"all"`; with `ids` those, added to the key.
//! - `update`: the current text where something is installed (or in `ids`); the key is left.
//! - `remove`: what install wrote, from `ids` (none: every agent with something installed, the key `"off"`).
//!
//!   Not in the key: an account's folder, so a start never fills one again that it was removed from.
//!
//! Each of an agent's accounts (`[[new-session.accounts]]`) whose folder is there has its own row, with `account`. An op
//! with an `account` key does it in that one folder of `ids`' agent (null: the usual one); without it, in all of its
//! folders. An account just added gets the skill when the usual folder has it.
//!
//! - `off`: the first start's "Not now": the key becomes `"off"` when it is unset, so the dialog is not shown again.
//!
//! A start whose key is set installs what it names and lacks ([`serve`], `agents::install_missing`).
//!
//! Limits: the agents' folders are the person's home (`HOME`, else `USERPROFILE` on Windows), whatever
//! `ORRERY_HOME` says, so a dev build writes the same agent folders as the installed app; the key is in
//! `ORRERY_HOME`'s `config.toml`. An agent the machine lacks is not listed.

use std::path::{Path, PathBuf};

use nsh_engine::HostCall;
use orrery_app::host::Core;
use orrery_config::ade::{self, Account, AdeConfig};
use orrery_config::skills_install::{self, SkillsInstall};
use orrery_skills::agents::{self, Agent, Outcome, Place, State};
use serde_json::{Value, json};

/// The home the agent CLIs keep their folders in: `HOME`, else `USERPROFILE` on Windows. A test sets its own.
#[must_use]
pub fn agents_home() -> Option<PathBuf> {
    <orrery_platform::Os as orrery_platform::Paths>::home()
}

/// `config.toml` in Orrery's home (`ORRERY_HOME`, else `~/.orrery`): where `skills.install` is.
#[must_use]
pub fn config_file() -> Option<PathBuf> {
    orrery_config::layer::user_dir().map(|d| d.join(orrery_config::CONFIG_FILE))
}

const NO_HOME: &str =
    "no home directory: set HOME (USERPROFILE on Windows), then start Orrery again";

/// Serves `orrery.skills` on the shell's channel, and installs at once what the key names and lacks.
pub fn serve(core: &Core) {
    let (home, config) = (agents_home(), config_file());
    if let (Some(h), Some(c)) = (home.clone(), config.clone()) {
        std::thread::Builder::new()
            .name("orrery-skills-start".into())
            .spawn(move || at_start(&h, &c))
            .ok();
    }
    let of = home.clone();
    let told = move |account: &Account, there: bool| {
        if let Some(home) = &of {
            follow(home, account, there);
        }
    };
    orrery_app::accounts::serve(core, std::sync::Arc::new(told));
    core.shell.clone().handle("orrery.skills", move |call| {
        answer(call, home.clone(), config.clone())
    });
}

/// A start (decision 0189 §8): what `skills.install` names and has no skill yet is installed; said in the log. Not the
/// accounts: nothing says which of them it was removed from.
pub fn at_start(home: &Path, config: &Path) {
    said(agents::install_missing(home, config));
}

/// An account was added, or removed: the skill goes with it. The folder stays.
fn follow(home: &Path, account: &Account, there: bool) {
    if there {
        return said(agents::fill_accounts(home, std::slice::from_ref(account)));
    }
    let place = agents::agent(&account.agent).and_then(|a| a.account_place(account));
    if let Some(Err(why)) = place.map(|p| agents::uninstall_at(&p)) {
        orrery_app::log::warn(
            "skills",
            &format!(
                "Orrery's skill stays in the removed account {}: {why}",
                account.name
            ),
        );
    }
}

fn said(done: Result<Vec<Outcome>, String>) {
    match done {
        Ok(done) => {
            for o in done.iter().filter(|o| !o.changed.is_empty()) {
                let on = o
                    .account
                    .as_ref()
                    .map_or(String::new(), |a| format!(", {a}"));
                orrery_app::log::info(
                    "skills",
                    &format!("installed Orrery's skill for {}{on}", o.id),
                );
            }
        }
        Err(why) => orrery_app::log::warn(
            "skills",
            &format!(
                "Orrery's skill was not installed: {why}. Settings › Skill shows each agent and installs again"
            ),
        ),
    }
}

/// The person's accounts that hold, from the `config-ade.toml` beside `config`.
fn accounts(home: &Path, config: &Path) -> Vec<Account> {
    let (text, _) = ade::text_in_force(&config.with_file_name(ade::FILE));
    let usual = |id: &str| agents::agent(id).map(|a| a.usual(home));
    AdeConfig::parse_noting(&text, ade::FILE)
        .map(|(c, unknown)| ade::accounts_of(&c, &unknown, usual).rows)
        .unwrap_or_default()
}

/// Answers one `orrery.skills` call off the shell's thread: it reads and writes files.
pub fn answer(call: HostCall, home: Option<PathBuf>, config: Option<PathBuf>) {
    std::thread::spawn(move || {
        let reply = match (home, config) {
            (Some(h), Some(c)) => handle(call.data(), &h, &c),
            _ => Err(NO_HOME.to_owned()),
        };
        call.reply(reply);
    });
}

/// What went wrong for one agent: its id, its name (with its account's) and the fix.
fn failure(id: &str, title: &str, why: impl Into<String>) -> Value {
    json!({ "id": id, "title": title, "why": why.into() })
}

/// One `orrery.skills` call against `home` (the agents' folders) and `config` (where `skills.install` is).
///
/// # Errors
///
/// An op that does not exist. Everything else is in the answer: an agent that failed in `failed`, a key
/// that could not be read or saved in `keyError`.
pub fn handle(data: &Value, home: &Path, config: &Path) -> Result<Value, String> {
    let ids: Vec<String> = data["ids"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let op = data["op"].as_str().unwrap_or("status");
    let mut failed = Vec::new();
    let mut kept = Vec::new();
    let accounts = accounts(home, config);
    let has = |p: &Place| agents::status_at(p).state != State::NotInstalled;
    let chosen = match op {
        "status" | "off" => Vec::new(),
        "install" | "update" | "remove" if ids.is_empty() => agents::found(home),
        "install" | "update" | "remove" => named(&ids, home, &mut failed),
        other => {
            return Err(format!(
                "orrery.skills: no op `{other}`: use status, install, update, remove or off"
            ));
        }
    };
    let act: fn(&Place) -> Result<Outcome, String> = if op == "remove" {
        agents::uninstall_at
    } else {
        agents::install_at
    };
    // The key keeps only what was done: an agent whose files were refused is not remembered as installed.
    let mut done = Vec::new();
    for agent in &chosen {
        let all = agents::places(agent, home, &accounts).into_iter();
        // One row's button: its folder alone.
        let row = data.get("account");
        let places: Vec<Place> = all
            .filter(|p| row.is_none_or(|a| *a == json!(p.account)))
            .filter(|p| op == "install" || !ids.is_empty() || has(p))
            .collect();
        if let (Some(account), true) = (row.and_then(Value::as_str), places.is_empty()) {
            let why = format!(
                "No account {account} with a folder of its own: open Settings › Skill again"
            );
            failed.push(failure(agent.id, agent.title, why));
        }
        for place in places {
            match act(&place) {
                Ok(out) => {
                    kept.extend(out.kept);
                    if place.account.is_none() {
                        done.push(*agent);
                    }
                }
                Err(why) => failed.push(failure(agent.id, &place.title(), why)),
            }
        }
    }
    let saved = if data["account"].is_string() {
        Ok(())
    } else {
        remember(config, op, ids.is_empty(), &done, home)
    };
    let (key, read_error) = match skills_install::read(config) {
        Ok(k) => (k.map(|k| key_json(&k)), None),
        Err(why) => (None, Some(why)),
    };
    let rows: Vec<Value> = agents::found(home)
        .into_iter()
        .flat_map(|a| agents::places(a, home, &accounts))
        .map(|p| {
            let s = agents::status_at(&p);
            let place = s
                .skill
                .as_deref()
                .and_then(Path::parent)
                .or(s.instructions.as_deref())
                .map(|p| tilde(p, home));
            let mut row = serde_json::to_value(&s).unwrap_or_default();
            row["place"] = json!(place);
            // With its account's name: every list of agents in the window shows `title`.
            row["title"] = json!(s.heading());
            row
        })
        .collect();
    Ok(json!({
        "key": key,
        "keyError": saved.err().or(read_error),
        "agents": rows,
        "failed": failed,
        "kept": kept,
    }))
}

/// The agents `ids` names, each known and on this computer; the others go to `failed` with the fix.
fn named(ids: &[String], home: &Path, failed: &mut Vec<Value>) -> Vec<&'static Agent> {
    ids.iter()
        .filter_map(|id| match agents::agent(id) {
            None => {
                failed.push(failure(
                    id,
                    id,
                    format!("Orrery does not write its skill for `{id}`: pick one listed here"),
                ));
                None
            }
            Some(a) if !a.found(home) => {
                failed.push(failure(
                    a.id,
                    a.title,
                    format!(
                        "{} is not on this computer: install it and start it once, then try again",
                        a.title
                    ),
                ));
                None
            }
            Some(a) => Some(a),
        })
        .collect()
}

/// `skills.install` after `op`, as `orrery skills` writes it: install for all is `"all"`; for some, they are
/// added; remove takes them out (of all found, when it was `"all"`); remove for all and Not now are `"off"`.
/// Not now never replaces an answer already given; update changes nothing.
fn remember(
    config: &Path,
    op: &str,
    all: bool,
    chosen: &[&'static Agent],
    home: &Path,
) -> Result<(), String> {
    let now = skills_install::read(config)?;
    let ids = || chosen.iter().map(|a| a.id.to_owned());
    let next = match (op, now) {
        ("install", _) if all => Some(SkillsInstall::All),
        ("install", Some(SkillsInstall::All)) => None,
        ("install", Some(SkillsInstall::Agents(mut have))) => {
            let new: Vec<String> = ids().filter(|id| !have.contains(id)).collect();
            have.extend(new);
            Some(SkillsInstall::Agents(have))
        }
        ("install", _) => Some(SkillsInstall::Agents(ids().collect())),
        ("remove", _) if all => Some(SkillsInstall::Off),
        ("remove", Some(SkillsInstall::All)) => Some(SkillsInstall::Agents(
            agents::found(home)
                .iter()
                .map(|a| a.id.to_owned())
                .filter(|id| !chosen.iter().any(|a| a.id == id))
                .collect(),
        )),
        ("remove", Some(SkillsInstall::Agents(have))) => Some(SkillsInstall::Agents(
            have.into_iter()
                .filter(|id| !chosen.iter().any(|a| a.id == id))
                .collect(),
        )),
        ("off", None) => Some(SkillsInstall::Off),
        _ => None,
    };
    next.map_or(Ok(()), |v| skills_install::write(config, &v))
}

fn key_json(k: &SkillsInstall) -> Value {
    match k {
        SkillsInstall::All => json!("all"),
        SkillsInstall::Off => json!("off"),
        SkillsInstall::Agents(ids) => json!(ids),
    }
}

/// `path` as the person reads it: `~/` for the home, `/` between folders.
fn tilde(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.to_string_lossy().replace('\\', "/")),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch home with these agents' folders, and its own `config.toml`: never the real home.
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(agents: &[&str]) -> Self {
            use std::sync::atomic::{AtomicU32, Ordering};
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "orrery-desktop-skills-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            for a in agents {
                std::fs::create_dir_all(dir.join(a)).unwrap();
            }
            Self(dir)
        }
        fn config(&self) -> PathBuf {
            self.0.join("orrery-config.toml")
        }
        fn call(&self, op: &str, ids: &[&str]) -> Value {
            let data = if ids.is_empty() {
                json!({ "op": op })
            } else {
                json!({ "op": op, "ids": ids })
            };
            handle(&data, &self.0, &self.config()).unwrap()
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn states(v: &Value) -> Vec<(String, String)> {
        v["agents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                (
                    a["id"].as_str().unwrap().to_owned(),
                    a["state"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn status_lists_only_the_agents_found_and_no_key_until_asked() {
        let s = Scratch::new(&[".claude", ".gemini"]);
        let v = s.call("status", &[]);
        assert_eq!(
            v["key"],
            Value::Null,
            "nobody was asked: the first start asks"
        );
        assert_eq!(
            states(&v),
            [
                ("claude".into(), "not-installed".into()),
                ("gemini".into(), "not-installed".into())
            ]
        );
        assert_eq!(v["agents"][0]["place"], "~/.claude/skills/orrery");
        assert!(
            !s.0.join(".claude/skills").exists(),
            "status writes nothing"
        );
    }

    #[test]
    fn install_for_all_writes_every_agent_found_and_the_key_all() {
        let s = Scratch::new(&[".claude", ".codex"]);
        let v = s.call("install", &[]);
        assert_eq!(v["key"], "all");
        assert!(v["failed"].as_array().unwrap().is_empty(), "{v}");
        assert!(states(&v).iter().all(|(_, st)| st == "installed"), "{v}");
        assert!(s.0.join(".claude/skills/orrery/SKILL.md").is_file());
        assert!(s.0.join(".agents/skills/orrery/SKILL.md").is_file());
        assert!(
            std::fs::read_to_string(s.0.join(".codex/AGENTS.md"))
                .unwrap()
                .contains(agents::START)
        );
    }

    #[test]
    fn not_now_writes_off_once_and_installs_nothing() {
        let s = Scratch::new(&[".claude"]);
        let v = s.call("off", &[]);
        assert_eq!(v["key"], "off");
        assert!(!s.0.join(".claude/skills").exists() && !s.0.join(".claude/CLAUDE.md").exists());
        // An answer already given stays.
        s.call("install", &[]);
        assert_eq!(s.call("off", &[])["key"], "all");
    }

    #[test]
    fn install_one_then_remove_it_keeps_the_key_in_step() {
        let s = Scratch::new(&[".claude", ".gemini"]);
        let v = s.call("install", &["gemini"]);
        assert_eq!(v["key"], json!(["gemini"]));
        assert_eq!(
            states(&v),
            [
                ("claude".into(), "not-installed".into()),
                ("gemini".into(), "installed".into())
            ]
        );
        let v = s.call("remove", &["gemini"]);
        assert_eq!(v["key"], json!([]));
        assert!(
            states(&v).iter().all(|(_, st)| st == "not-installed"),
            "{v}"
        );
        assert!(
            !s.0.join(".gemini/GEMINI.md").exists(),
            "a file install made is gone with it"
        );
    }

    #[test]
    fn remove_from_all_lists_the_others() {
        let s = Scratch::new(&[".claude", ".gemini"]);
        s.call("install", &[]);
        assert_eq!(s.call("remove", &["claude"])["key"], json!(["gemini"]));
    }

    #[test]
    fn an_agent_not_here_or_unknown_fails_with_the_fix_and_the_others_go_on() {
        let s = Scratch::new(&[".claude"]);
        let v = s.call("install", &["codex", "nope", "claude"]);
        let failed = v["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 2, "{v}");
        assert!(
            failed[0]["why"]
                .as_str()
                .unwrap()
                .contains("not on this computer: install it")
        );
        assert!(
            failed[1]["why"]
                .as_str()
                .unwrap()
                .contains("pick one listed here")
        );
        assert_eq!(states(&v), [("claude".into(), "installed".into())]);
    }

    #[test]
    fn damaged_markers_show_their_problem_and_fail_the_install() {
        let s = Scratch::new(&[".claude"]);
        std::fs::write(
            s.0.join(".claude/CLAUDE.md"),
            format!("mine\n{}\n", agents::START),
        )
        .unwrap();
        let v = s.call("install", &["claude"]);
        assert_eq!(v["failed"][0]["id"], "claude");
        assert_eq!(v["agents"][0]["state"], "damaged");
        assert!(
            v["agents"][0]["problem"]
                .as_str()
                .unwrap()
                .contains("Delete the leftover marker")
        );
    }

    #[test]
    fn update_rewrites_only_what_is_installed_and_leaves_the_key() {
        let s = Scratch::new(&[".claude", ".gemini"]);
        s.call("install", &["claude"]);
        std::fs::remove_file(s.0.join(".claude/skills/orrery/SKILL.md")).unwrap();
        assert_eq!(states(&s.call("status", &[]))[0].1, "update-available");
        let v = s.call("update", &[]);
        assert_eq!(
            states(&v),
            [
                ("claude".into(), "installed".into()),
                ("gemini".into(), "not-installed".into())
            ]
        );
        assert_eq!(v["key"], json!(["claude"]));
    }

    #[test]
    fn a_start_installs_what_the_key_names() {
        let s = Scratch::new(&[".claude"]);
        skills_install::write(&s.config(), &SkillsInstall::All).unwrap();
        at_start(&s.0, &s.config());
        assert_eq!(states(&s.call("status", &[]))[0].1, "installed");
    }

    #[test]
    fn the_skill_goes_to_a_new_account_when_the_usual_has_it() {
        let s = Scratch::new(&[".claude", "work"]);
        let folder = s.0.join("work");
        let account = Account {
            agent: "claude".into(),
            name: "Work".into(),
            folder: Some(folder.display().to_string()),
            usual: false,
            key: None,
        };
        let skill = folder.join("skills/orrery/SKILL.md");
        follow(&s.0, &account, true);
        assert!(!skill.exists(), "the usual folder has none");
        s.call("install", &["claude"]);
        follow(&s.0, &account, true);
        assert!(skill.is_file());
        // Written in the file, it is a row of its own, and a remove reaches it.
        let row = format!(
            "[[new-session.accounts]]\nagent = \"claude\"\nname = \"Work\"\nfolder = '{}'\n",
            folder.display()
        );
        std::fs::write(s.0.join(ade::FILE), row).unwrap();
        let v = s.call("status", &[]);
        assert_eq!(
            json!([v["agents"][1]["title"], v["agents"][1]["state"]]),
            json!(["Claude Code, Work", "installed"]),
            "{v}"
        );
        // Each row's button is its own folder's.
        let usual = s.0.join(".claude/skills/orrery/SKILL.md");
        let row = |op: &str, account: Value| {
            let data = json!({ "op": op, "ids": ["claude"], "account": account });
            handle(&data, &s.0, &s.config()).unwrap()
        };
        let v = row("remove", json!("Work"));
        assert_eq!((usual.is_file(), skill.exists()), (true, false));
        assert_eq!(v["key"], json!(["claude"]), "the key is the usual folder's");
        at_start(&s.0, &s.config());
        assert!(!skill.exists(), "removed is removed");
        row("install", json!("Work"));
        row("remove", Value::Null);
        assert_eq!((usual.is_file(), skill.is_file()), (false, true));
        assert_eq!(row("remove", json!("Gone"))["failed"][0]["id"], "claude");
        // With no account said, the agent's folders all.
        s.call("remove", &["claude"]);
        assert!(!skill.exists());
        s.call("install", &["claude"]);
        assert!(skill.is_file());
        follow(&s.0, &account, false);
        assert!(!skill.exists() && folder.is_dir(), "the folder stays");
    }

    #[test]
    fn an_unknown_op_is_refused_with_the_ops() {
        let s = Scratch::new(&[]);
        let why = handle(&json!({ "op": "wipe" }), &s.0, &s.config()).unwrap_err();
        assert!(why.contains("use status, install"), "{why}");
    }
}
