//! The lines the person's agent writes for a session and for a folder (decision 0213), through [`crate::agent_ask`].
//! The window only says the moment; every check is here, and the texts a line is written from never reach it.
//!
//! `<home>/state/lines.json` is a cache, never config: a session's line with the terminal it was written in, a
//! folder's by its name. A line the person wrote is in `config-ade.toml` and is never asked over. Nothing of a session on
//! an account of its own is read: the agent asked is on the usual one.
//!
//! Limits: a session is read only from what its hooks told the node, as it stood when the question was put to wait. A folder's readme is `README.md` or `README` in
//! the folder of one of its sessions on this computer. Past [`KEPT_MAX`] lines the oldest go. A cache that does not
//! read is empty.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{SystemTime, UNIX_EPOCH};

use futures_util::future::join_all;
use orrery_config::ade::{self, AgentAsk, AskLines, Session};
use orrery_config::atomic;
use orrery_proto::terminal::{
    TERMINAL_OPEN_ACCOUNT, TERMINAL_PROMPT_MAX, TERMINAL_SAID_ANSWER_MAX, TerminalSaid, Words,
    plain_line, plain_text,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent_ask::{self, Answer, Ask, Code, Refusal, Tier, What, Who};
use crate::cache::{Cache, file_stamp};
use crate::host::Core;
use crate::machines;
use crate::node::CallError;

const SESSION: &str = "Write one line of at most 60 characters, in the language of the text, that says what this work is about and where it stands. No quotes.";
const FOLDER: &str = "Write one line of at most 60 characters, in the language of the text, that says what this project is. No quotes.";
/// The longest line shown, and the longest first line of an answer that is still one, in characters.
const LINE_MAX: usize = 80;
const ANSWERED_MAX: usize = 160;
const README_MAX: u64 = 4 << 10;
/// How many sessions of a folder give their first prompt.
const PROMPTS: usize = 5;
/// The most lines kept, sessions' and folders' together.
const KEPT_MAX: usize = 400;

#[derive(Clone, Serialize, Deserialize)]
struct Written {
    text: String,
    /// Who wrote it, by its launcher's title.
    by: String,
    /// In seconds since 1970.
    at: u64,
    /// A session's: the terminal it was written in. A session started again has another one, and no line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    terminal: Option<String>,
    /// A session's: [`print`] of what it was written from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Lines {
    v: u8,
    #[serde(default)]
    sessions: BTreeMap<String, Written>,
    #[serde(default)]
    folders: BTreeMap<String, Written>,
}

impl Lines {
    fn read(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .filter(|l| l.v == 1)
            .unwrap_or_default()
    }

    /// The oldest out, until [`KEPT_MAX`] are left.
    fn trim(&mut self) {
        while self.sessions.len() + self.folders.len() > KEPT_MAX {
            let oldest = |m: &BTreeMap<String, Written>| {
                m.iter()
                    .min_by_key(|(_, w)| w.at)
                    .map(|(k, w)| (w.at, k.clone()))
            };
            match (oldest(&self.sessions), oldest(&self.folders)) {
                (Some(s), f) if f.as_ref().is_none_or(|f| s.0 <= f.0) => self.sessions.remove(&s.1),
                (_, Some(f)) => self.folders.remove(&f.1),
                _ => return,
            };
        }
    }
}

type Stamp = Option<(SystemTime, u64)>;
static KEPT: LazyLock<Cache<PathBuf, Stamp, Lines>> = LazyLock::new(|| Cache::new(1));

fn file() -> Option<PathBuf> {
    let home = orrery_config::layer::user_dir()?;
    Some(home.join("state").join("lines.json"))
}

fn kept(path: &PathBuf) -> Arc<Lines> {
    KEPT.get(path, file_stamp(path), || Lines::read(path))
}

/// Changes the file as it is now, whoever wrote it last.
fn change(path: &Path, f: impl FnOnce(&mut Lines)) -> io::Result<()> {
    atomic::locked(path, || {
        let mut lines = Lines::read(path);
        lines.v = 1;
        f(&mut lines);
        lines.trim();
        // A line can repeat a private word of the conversation: its owner's file alone.
        atomic::write_private(path, serde_json::to_vec(&lines)?)?;
        KEPT.put(path.to_path_buf(), file_stamp(path), lines);
        Ok(())
    })?
}

/// `orrery.lineWrite { session?, terminal?, folder?, when: "finish" | "start" | "menu" }`: `{ text, by }`; `{ kept: true,
/// why }` when there is nothing to ask; `{ refused: { code, why, fix } }`. Waits for the answer, over a minute when one
/// was written just before and nobody pressed for this one: on a thread of its own.
///
/// # Errors
///
/// A call that names neither, and a line that could not be kept.
pub fn write(core: &Core, input: &Value) -> Result<Value, CallError> {
    let named = |k: &str| input[k].as_str().filter(|v| !v.is_empty());
    let when = named("when").unwrap_or_default();
    if !["finish", "start", "menu"].contains(&when) {
        return Err(CallError::fault("`when` takes finish, start or menu"));
    }
    let path = file().ok_or_else(|| {
        CallError::refused(
            "no Orrery home was found",
            "Set ORRERY_HOME, or HOME / USERPROFILE",
        )
    })?;
    let done = match (named("session"), named("folder")) {
        (Some(id), None) => session(core, path, id, named("terminal"), when),
        (None, Some(name)) => folder(core, path, name, when),
        _ => return Err(CallError::fault("name a session or a folder")),
    };
    match done {
        Ok(w) => Ok(json!({ "text": w.text, "by": w.by })),
        Err(No::Kept(why)) => Ok(json!({ "kept": true, "why": why })),
        Err(No::Refused(r)) => Ok(json!({ "refused": r })),
        Err(No::NotKept(e)) => Err(CallError::fault(format!(
            "the line was written but not kept: {e}: check that Orrery's home can be written"
        ))),
    }
}

/// Why there is no new line.
enum No {
    /// Nothing to ask.
    Kept(String),
    Refused(Refusal),
    NotKept(io::Error),
}

fn left(why: &str) -> No {
    No::Kept(why.to_owned())
}

/// Whether the person's file lets a line be written now.
fn allowed(set: Option<AgentAsk>, when: &str) -> Result<(), No> {
    let set = set.ok_or_else(|| No::Refused(agent_ask::off()))?;
    if set.simple.agent.or(set.agent).is_none() {
        return Err(No::Refused(agent_ask::nobody()));
    }
    let moment = match set.lines.unwrap_or_default() {
        AskLines::Finish => "finish",
        AskLines::Start => "start",
        AskLines::Never => "",
    };
    if when != "menu" && when != moment {
        return Err(left("lines are not written at this moment"));
    }
    Ok(())
}

/// Refuses a folder the person turned off.
fn on_for(config: &ade::AdeConfig, folder: Option<&str>) -> Result<(), No> {
    let off = config
        .folders
        .iter()
        .any(|f| Some(f.name.as_str()) == folder && f.ask == Some(false));
    if off {
        return Err(No::Refused(Refusal::new(
            Code::Off,
            "your agent writes no descriptions in this folder",
            "Turn on Descriptions by your agent in the folder's menu",
        )));
    }
    Ok(())
}

fn blank(line: Option<&String>) -> bool {
    line.is_none_or(|l| l.trim().is_empty())
}

/// The person's session `id`, when a line may be written for it now. From their file alone: a repository's session has
/// an id made from its name, which is never found there.
fn session_row(id: &str, when: &str) -> Result<Session, No> {
    allowed(ade::asking(), when)?;
    let config = ade::in_force(None).config;
    let row = config
        .sessions
        .iter()
        .find(|s| s.id.as_deref() == Some(id))
        .ok_or_else(|| left("it is no session of yours"))?;
    on_for(&config, row.folder.as_deref())?;
    if crate::accounts::on_its_own(&config, row) {
        return Err(No::Refused(Refusal::new(
            Code::Off,
            format!(
                "{} is on {}, and Orrery asks on your usual account",
                row.name,
                row.account.as_deref().unwrap_or_default()
            ),
            "Type the description from its menu",
        )));
    }
    if !blank(config.layout.lines.get(id)) {
        return Err(left("it has a description of yours"));
    }
    Ok(row.clone())
}

/// The sessions of the person's folder `name`, when a line may be written for it now.
fn folder_sessions(name: &str, when: &str) -> Result<Vec<Session>, No> {
    allowed(ade::asking(), when)?;
    let config = ade::in_force(None).config;
    let row = config
        .folders
        .iter()
        .find(|f| f.name == name)
        .ok_or_else(|| left("it is no folder of yours"))?;
    on_for(&config, Some(name))?;
    if !blank(row.description.as_ref()) {
        return Err(left("it has a description of yours"));
    }
    let mut sessions = config.sessions.clone();
    sessions
        .retain(|s| s.folder.as_deref() == Some(name) && !crate::accounts::on_its_own(&config, s));
    Ok(sessions)
}

/// A line to write.
#[derive(Clone)]
struct Wanted {
    file: PathBuf,
    /// The session's id, or the folder's name.
    of: String,
    when: String,
    /// A session's: its terminal, and the [`print`] of what was said there.
    said: Option<(String, String)>,
}

impl Wanted {
    /// Whether it may still be written. Asked before the question waits, just before its program starts (another window
    /// may have written it, the person may have said no) and before the line is kept.
    fn still(&self) -> Result<(), No> {
        let pressed = self.when == "menu";
        let lines = || kept(&self.file);
        if let Some((terminal, from)) = &self.said {
            session_row(&self.of, &self.when)?;
            let same = |w: &Written| {
                w.terminal.as_ref() == Some(terminal) && w.from.as_ref() == Some(from)
            };
            if !pressed && lines().sessions.get(&self.of).is_some_and(same) {
                return Err(left("nothing was said since its line was written"));
            }
        } else {
            folder_sessions(&self.of, &self.when)?;
            if !pressed && lines().folders.contains_key(&self.of) {
                return Err(left("it has a line"));
            }
        }
        Ok(())
    }

    fn keep(self, answer: Answer) -> Result<Written, No> {
        self.still()?;
        let text = line_of(&answer.text).ok_or_else(|| {
            No::Refused(Refusal::new(
                Code::Unreadable,
                format!("{} wrote more than a line", answer.by),
                "Ask again, or pick another model for simple work in Settings › Your agent",
            ))
        })?;
        let (terminal, from) = self.said.unzip();
        let line = Written {
            text,
            by: answer.by,
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            terminal,
            from,
        };
        change(&self.file, |l| {
            let of = if line.terminal.is_some() {
                &mut l.sessions
            } else {
                &mut l.folders
            };
            of.insert(self.of, line.clone());
        })
        .map_err(No::NotKept)?;
        Ok(line)
    }

    fn ask(self, core: &Core, prompt: String) -> Result<Written, No> {
        self.still()?;
        let (what, instruction, key) = if self.said.is_some() {
            (What::SessionLine, SESSION, format!("line:{}", self.of))
        } else {
            (What::FolderLine, FOLDER, format!("line:folder:{}", self.of))
        };
        let before = self.clone();
        let ask = Ask {
            who: Who::app(),
            what: Some(what),
            tier: Tier::Simple,
            instruction,
            prompt,
            key: Some(key),
            spaced: self.when != "menu",
            still: Box::new(move || {
                before.still().map_err(|no| match no {
                    No::Refused(r) => r,
                    No::Kept(why) => Refusal::new(Code::Cancelled, why, "Nothing to do"),
                    No::NotKept(e) => Refusal::new(Code::Cancelled, e.to_string(), "Ask again"),
                })
            }),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        core.ask_agent(ask, move |r| {
            let line = match r {
                Ok(answer) => self.keep(answer),
                Err(r) if r.code == Code::Cancelled => Err(No::Kept(r.why)),
                Err(r) => Err(No::Refused(r)),
            };
            let _ = tx.send(line);
        });
        rx.recv().unwrap_or_else(|_| Err(left("Orrery is closing")))
    }
}

fn session(
    core: &Core,
    file: PathBuf,
    id: &str,
    terminal: Option<&str>,
    when: &str,
) -> Result<Written, No> {
    let row = session_row(id, when)?;
    let terminal = terminal.ok_or_else(|| left("it does not run"))?;
    let said = core.rt.block_on(said(core, &row, terminal));
    let text = [
        ("The first request:", said.prompt),
        ("The last answer:", said.answer),
    ]
    .into_iter()
    .filter_map(|(head, words)| Some(format!("{head}\n{}", words?.0)))
    .collect::<Vec<_>>()
    .join("\n\n");
    if text.is_empty() {
        return Err(left(
            "its agent did not say what it was asked. Type a description from its tab's menu",
        ));
    }
    let wanted = Wanted {
        file,
        of: id.to_owned(),
        when: when.to_owned(),
        said: Some((terminal.to_owned(), print(&text))),
    };
    wanted.ask(core, text)
}

fn folder(core: &Core, file: PathBuf, name: &str, when: &str) -> Result<Written, No> {
    let wanted = Wanted {
        file,
        of: name.to_owned(),
        when: when.to_owned(),
        said: None,
    };
    // Before its texts are read.
    wanted.still()?;
    let mut sessions = folder_sessions(name, when)?;
    let prompts = first_prompts(core, &sessions);
    // The repository's own folder before a worktree of it.
    sessions.sort_by_key(|s| s.worktree);
    let readme = sessions
        .iter()
        .filter(|s| machine(s) == machines::LOCAL)
        .filter_map(|s| s.dir.as_deref())
        .find_map(|d| readme(Path::new(d)));
    let mut text: Vec<String> = Vec::new();
    text.extend(readme.map(|r| format!("Its readme begins:\n{r}")));
    text.extend(
        prompts
            .into_iter()
            .map(|p| format!("A request made in it:\n{p}")),
    );
    if text.is_empty() {
        return Err(left(
            "it has no readme, and no agent in it said what it was asked. Type a description from its menu.",
        ));
    }
    wanted.ask(core, text.join("\n\n"))
}

fn machine(s: &Session) -> &str {
    s.machine.as_deref().unwrap_or(machines::LOCAL)
}

/// What was said in `terminal`, by the node of its session's machine; nothing from a node that does not know.
async fn said(core: &Core, row: &Session, terminal: &str) -> TerminalSaid {
    let node = match machine(row) {
        machines::LOCAL => core.node.lock().clone(),
        other => machines::node(other),
    };
    let Some(node) = node else {
        return TerminalSaid::default();
    };
    // Its row was changed since it started: what runs is still on the account it started on.
    if node.lists(TERMINAL_OPEN_ACCOUNT) {
        let all = node.request(json!({ "t": "terminal.list" })).await;
        let usual = all.is_ok_and(|v| {
            let mut all = v["terminals"].as_array().into_iter().flatten();
            all.any(|t| t["terminal"] == terminal && t["account"].is_null())
        });
        if !usual {
            return TerminalSaid::default();
        }
    }
    let given = node
        .request(json!({ "t": "terminal.said", "terminal": terminal }))
        .await
        .ok()
        .and_then(|v| serde_json::from_value::<TerminalSaid>(v).ok())
        .unwrap_or_default();
    // Another machine's node is not believed on what it cleaned and cut.
    let words = |w: Option<Words>, max: usize| w.and_then(|w| plain_text(&w.0, max)).map(Words);
    TerminalSaid {
        prompt: words(given.prompt, TERMINAL_PROMPT_MAX),
        answer: words(given.answer, TERMINAL_SAID_ANSWER_MAX),
    }
}

/// The first prompts of the first [`PROMPTS`] of `sessions` that run, by the tabs the window shows.
fn first_prompts(core: &Core, sessions: &[Session]) -> Vec<String> {
    let tabs = core.shared.lock().tabs.clone();
    let running = sessions.iter().filter_map(|s| {
        let on = machine(s);
        let tab = tabs.as_array()?.iter().find(|t| {
            t["name"] == s.name.as_str() && t["machine"].as_str().unwrap_or(machines::LOCAL) == on
        })?;
        // The window names another machine's terminal `<machine>/<terminal>`.
        let id = tab["terminal"].as_str()?;
        let id = id.strip_prefix(&format!("{on}/")).unwrap_or(id);
        Some((s, id.to_owned()))
    });
    let asked: Vec<_> = running.take(PROMPTS).collect();
    core.rt
        .block_on(join_all(
            asked.iter().map(|(s, terminal)| said(core, s, terminal)),
        ))
        .into_iter()
        .filter_map(|s| Some(s.prompt?.0))
        .collect()
}

/// The start of `dir`'s readme: a plain file whose real path is inside `dir`, so a link out of a repository (to a
/// private key) is not read.
fn readme(dir: &Path) -> Option<String> {
    let root = std::fs::canonicalize(dir).ok()?;
    ["README.md", "README"].iter().find_map(|name| {
        let file = std::fs::canonicalize(root.join(name)).ok()?;
        if !file.starts_with(&root) || !std::fs::metadata(&file).ok()?.is_file() {
            return None;
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&file)
            .ok()?
            .take(README_MAX)
            .read_to_end(&mut bytes)
            .ok()?;
        let text = match std::str::from_utf8(&bytes) {
            Ok(t) => t,
            // The cut fell inside a character.
            Err(e) if e.error_len().is_none() => {
                std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?
            }
            Err(_) => return None,
        };
        plain_text(text, bytes.len())
    })
}

fn print(text: &str) -> String {
    let mut h = DefaultHasher::new();
    (SESSION, text).hash(&mut h);
    format!("{:016x}", h.finish())
}

/// The first line of an answer, cut to [`LINE_MAX`]; `None` when it is a paragraph.
fn line_of(answer: &str) -> Option<String> {
    let first = answer
        .lines()
        .find_map(|l| plain_line(l, ANSWERED_MAX + 1))?;
    if first.chars().count() > ANSWERED_MAX {
        return None;
    }
    plain_line(&first, LINE_MAX).map(|l| l.trim_end().to_owned())
}

/// Puts the written lines in the list the window shows (`orrery.sessions`): `written` and `writtenBy` on a folder and
/// on a session, whose `writtenAt` is the terminal it counts for. None while asking is off, in a folder with `ask:
/// false` in the list, nor on a repository's rows.
pub fn put(list: &mut Value) {
    let Some(lines) = file().map(|p| kept(&p)) else {
        return;
    };
    if lines.sessions.is_empty() && lines.folders.is_empty() {
        return;
    }
    // Any moment will do: `never` hides nothing.
    if allowed(ade::asking(), "menu").is_err() {
        return;
    }
    let rows = |list: &Value, k: &str| list[k].as_array().cloned().unwrap_or_default();
    let off: Vec<Value> = rows(list, "folders")
        .into_iter()
        .filter(|f| f["ask"] == false)
        .map(|f| f["name"].clone())
        .collect();
    let of = |row: &mut Value, w: Option<&Written>| {
        if let Some(w) = w.filter(|_| row["workspace"] != true)
            && let Some(text) = plain_line(&w.text, LINE_MAX)
        {
            row["written"] = json!(text);
            row["writtenBy"] = json!(w.by);
            if let Some(t) = &w.terminal {
                row["writtenAt"] = json!(t);
            }
        }
    };
    for row in list["folders"].as_array_mut().into_iter().flatten() {
        if !off.contains(&row["name"]) {
            let w = row["name"].as_str().and_then(|n| lines.folders.get(n));
            of(row, w);
        }
    }
    for row in list["sessions"].as_array_mut().into_iter().flatten() {
        if !off.contains(&row["folder"]) {
            let w = row["id"].as_str().and_then(|i| lines.sessions.get(i));
            of(row, w);
        }
    }
}

/// A session of the person's was deleted.
pub fn session_removed(id: &str) {
    forget(
        |l| l.sessions.contains_key(id),
        |l| {
            l.sessions.remove(id);
        },
    );
}

/// A folder of the person's was renamed `to`, or deleted.
pub fn folder_moved(name: &str, to: Option<&str>) {
    forget(
        |l| l.folders.contains_key(name),
        |l| {
            if let (Some(w), Some(to)) = (l.folders.remove(name), to) {
                l.folders.insert(to.to_owned(), w);
            }
        },
    );
}

/// [`change`], when `has` says the file holds it.
fn forget(has: impl FnOnce(&Lines) -> bool, f: impl FnOnce(&mut Lines)) {
    let Some(path) = file() else { return };
    if has(&kept(&path))
        && let Err(e) = change(&path, f)
    {
        crate::log::warn("lines", &format!("{}: not written ({e})", path.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(at: u64) -> Written {
        Written {
            text: format!("line {at}"),
            by: "Asker".into(),
            at,
            terminal: None,
            from: None,
        }
    }

    #[test]
    fn a_paragraph_is_no_line() {
        let long = "word ".repeat(40);
        assert_eq!(line_of(&long), None);
        assert_eq!(line_of("\u{200B}\n\n"), None);
        assert_eq!(
            line_of("\n Refunds go to\tthe queue \nIt does more.").as_deref(),
            Some("Refunds go to the queue")
        );
        let cut = line_of(&"é".repeat(ANSWERED_MAX)).unwrap();
        assert_eq!(cut.chars().count(), LINE_MAX);
    }

    #[test]
    fn the_cache_holds_400_and_drops_the_oldest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state").join("lines.json");
        change(&path, |l| {
            l.folders.insert("old".into(), written(1));
            for n in 2..=KEPT_MAX as u64 {
                l.sessions.insert(format!("s-{n}"), written(n));
            }
        })
        .unwrap();
        assert!(kept(&path).folders.contains_key("old"));
        change(&path, |l| {
            l.folders.insert("new".into(), written(900));
        })
        .unwrap();
        change(&path, |l| {
            l.sessions.insert("s-new".into(), written(901));
        })
        .unwrap();
        let l = kept(&path);
        assert_eq!(l.sessions.len() + l.folders.len(), KEPT_MAX);
        assert!(!l.folders.contains_key("old") && !l.sessions.contains_key("s-2"));
        assert!(l.folders.contains_key("new") && l.sessions.contains_key("s-3"));
    }

    #[test]
    fn a_cache_that_does_not_read_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lines.json");
        for text in ["{", r#"{"v":2,"folders":{}}"#] {
            std::fs::write(&path, text).unwrap();
            assert!(Lines::read(&path).folders.is_empty());
        }
        change(&path, |l| {
            l.folders.insert("a".into(), written(1));
        })
        .unwrap();
        assert_eq!(kept(&path).folders["a"].text, "line 1");
    }

    #[test]
    fn a_readme_that_is_a_link_out_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        assert_eq!(readme(&repo), None);
        std::fs::create_dir(repo.join("README.md")).unwrap();
        assert_eq!(readme(&repo), None, "a folder");
        std::fs::remove_dir(repo.join("README.md")).unwrap();
        std::fs::write(repo.join("README.md"), [b'a', 0xFF, b'b']).unwrap();
        assert_eq!(readme(&repo), None, "not text");
        // 4 KB end inside the last `é`.
        std::fs::write(repo.join("README.md"), format!("a{}", "é".repeat(3000))).unwrap();
        assert_eq!(readme(&repo).unwrap().len(), 4095);
        std::fs::remove_file(repo.join("README.md")).unwrap();
        std::fs::write(repo.join("README"), "Payments\r\nfor all").unwrap();
        assert_eq!(readme(&repo).as_deref(), Some("Payments\nfor all"));

        let key = dir.path().join("id_rsa");
        std::fs::write(&key, "a key").unwrap();
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&key, repo.join("README.md"));
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&key, repo.join("README.md"));
        // Windows makes a link only for an administrator or in developer mode.
        if linked.is_ok() {
            assert_eq!(readme(&repo).as_deref(), Some("Payments\nfor all"));
        }
    }

    #[test]
    fn the_moment_and_the_yes_are_the_persons_files() {
        let set = |text: &str| {
            ade::AdeConfig::parse(&format!("[new-session.ask]\n{text}"), "t")
                .unwrap()
                .new_session
                .ask
        };
        let at = |text: &str, when: &str| match allowed(Some(set(text)), when) {
            Ok(()) => "ask",
            Err(No::Kept(_)) => "kept",
            Err(No::Refused(r)) if r.code == Code::NotSetUp => "nobody",
            Err(_) => "other",
        };
        let yes = "agent = \"a\"\n";
        assert_eq!(at("", "menu"), "nobody");
        assert_eq!(at("simple.agent = \"a\"", "finish"), "ask");
        assert_eq!((at(yes, "finish"), at(yes, "start")), ("ask", "kept"));
        let start = format!("{yes}lines = \"start\"");
        assert_eq!((at(&start, "finish"), at(&start, "start")), ("kept", "ask"));
        let never = format!("{yes}lines = \"never\"");
        assert_eq!((at(&never, "finish"), at(&never, "menu")), ("kept", "ask"));
        assert!(matches!(allowed(None, "menu"), Err(No::Refused(r)) if r.code == Code::Off));
    }
}
