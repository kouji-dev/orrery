//! Orrery's own skill and marked block, written into the agent CLIs' user folders (decision 0189).
//!
//! One [`Agent`] per agent CLI whose user-level places are known: its skills folder (the skill goes to
//! `<skills>/orrery/SKILL.md`) and its instructions file (a block between [`START`] and [`END`]). An
//! agent is found when its own folder exists under the home; nothing here creates that folder.
//!
//! Every function takes the home directory, so a test points it at a temporary one.
//!
//! - Install is repeatable: the second run writes nothing.
//! - Nothing outside the markers is changed, and damaged markers (one missing, two of one) are refused
//!   with the fix rather than guessed at.
//! - A skill file the person changed is kept, by install, update and uninstall alike, and said.

use std::path::{Path, PathBuf};

use orrery_config::skills_install::{self, SkillsInstall};
use sha2::{Digest, Sha256};

/// The line that opens Orrery's block in an instructions file.
pub const START: &str = "<!-- orrery:start -->";
/// The line that closes it.
pub const END: &str = "<!-- orrery:end -->";
/// The skill's folder name under an agent's skills folder.
pub const SKILL_DIR: &str = "orrery";
/// The skill, as written (`SKILL.md`).
pub const SKILL: &str = include_str!("orrery_skill.md");
/// The block's lines, between the markers. Short: the file is read on every turn.
pub const BLOCK: &str = "\
When `ORRERY_SESSION` is set you run inside the Orrery app; when it is not, ignore this block.
- `orrery command list` lists the app's actions you may run; `orrery command show <id>`, then `orrery command run <id>`.
- `orrery --help` for the rest.";

/// The SHA-256 of every text [`SKILL`] ever had, with LF line ends, today's last: one of these on disk
/// is ours, so update replaces it; any other text is the person's and is kept.
// When SKILL changes, add its hash; never replace one.
const SKILL_HASHES: &[&str] = &[
    // Released: v0.30.17 to v0.30.21, harness-v0.6.0 and v0.6.1.
    "4f58244d5fb24cbc2e5180862bbbd38ecdcd828dbfd622bea3f3f8da6e4b3269",
    "6275ab625499df9132824824360b749ca7c5a68e988decefef1fed43a00af845",
    "ad394211d2df28a77394699eab72470eacb794a81c7704e8b59c990ac1241372",
];

fn hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))
}

/// [`SKILL`] with LF line ends, whatever the checkout did to the file it is read from.
fn skill_text() -> String {
    SKILL.replace("\r\n", "\n")
}

/// One agent CLI and its user-level places, relative to the home, `/`-separated.
#[derive(Clone, Copy, Debug)]
pub struct Agent {
    /// Its launcher id (`claude`, `codex`): what `--agent` and `skills.install` name.
    pub id: &'static str,
    /// What a person calls it.
    pub title: &'static str,
    /// Its own folder: the agent is found when it exists.
    root: &'static str,
    /// Its user skills folder, when it reads skills.
    skills: Option<&'static str>,
    /// Its user instructions file, when it reads one.
    instructions: Option<&'static str>,
}

/// The agent CLIs Orrery writes into. Each place is the one the agent's own documentation names
/// (checked 2026-12-16); an agent whose user-level places are not known for sure is left out (Cursor:
/// its user rules live in its settings, not a file, and its user skills folder is not documented).
/// Each ignores its own override variable (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `COPILOT_HOME`): the
/// default folder is the one written.
///
/// Codex reads user skills only from the shared `~/.agents/skills`, which pi and Gemini CLI also
/// read: with Codex installed, they see Orrery's skill twice under one name (the same text).
pub const AGENTS: &[Agent] = &[
    Agent {
        id: "claude",
        title: "Claude Code",
        root: ".claude",
        skills: Some(".claude/skills"),
        instructions: Some(".claude/CLAUDE.md"),
    },
    Agent {
        id: "codex",
        title: "Codex",
        root: ".codex",
        skills: Some(".agents/skills"),
        instructions: Some(".codex/AGENTS.md"),
    },
    Agent {
        id: "copilot",
        title: "GitHub Copilot",
        root: ".copilot",
        skills: Some(".copilot/skills"),
        instructions: Some(".copilot/copilot-instructions.md"),
    },
    Agent {
        id: "pi",
        title: "pi",
        root: ".pi/agent",
        skills: Some(".pi/agent/skills"),
        instructions: Some(".pi/agent/AGENTS.md"),
    },
    Agent {
        id: "gemini",
        title: "Gemini CLI",
        root: ".gemini",
        skills: Some(".gemini/skills"),
        instructions: Some(".gemini/GEMINI.md"),
    },
];

/// The agent with this id.
#[must_use]
pub fn agent(id: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|a| a.id == id)
}

/// Every known agent found under `home`.
#[must_use]
pub fn found(home: &Path) -> Vec<&'static Agent> {
    AGENTS.iter().filter(|a| a.found(home)).collect()
}

impl Agent {
    /// Whether its folder exists under `home`.
    #[must_use]
    pub fn found(&self, home: &Path) -> bool {
        home.join(self.root).is_dir()
    }

    /// Where its copy of the skill goes, when it reads skills.
    #[must_use]
    pub fn skill_file(&self, home: &Path) -> Option<PathBuf> {
        self.skills
            .map(|s| home.join(s).join(SKILL_DIR).join("SKILL.md"))
    }

    /// Its instructions file, when it reads one.
    #[must_use]
    pub fn instructions_file(&self, home: &Path) -> Option<PathBuf> {
        self.instructions.map(|i| home.join(i))
    }
}

/// Where Orrery's skill stands for one agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// Neither the skill nor the block is there.
    NotInstalled,
    /// Both are there, in this build's text.
    Installed,
    /// One is missing or older than this build's text: `orrery skills update` writes it.
    UpdateAvailable,
    /// The skill file is not a text Orrery wrote: the person's, kept.
    Changed,
    /// The instructions file's markers are damaged: [`Status::problem`] says the fix.
    Damaged,
}

/// One agent's row, as Settings shows it and `orrery skills status --json` prints it.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Status {
    /// The agent's id.
    pub id: &'static str,
    /// What a person calls it.
    pub title: &'static str,
    /// Whether it is on this machine. An agent not found is not listed by Settings.
    pub found: bool,
    /// Where Orrery's skill stands.
    pub state: State,
    /// Its skill file, when it reads skills.
    pub skill: Option<PathBuf>,
    /// Its instructions file, when it reads one.
    pub instructions: Option<PathBuf>,
    /// What is wrong and its fix, when [`State::Damaged`].
    pub problem: Option<String>,
}

/// What one install, update or uninstall did for one agent.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Outcome {
    /// The agent's id.
    pub id: &'static str,
    /// Files written or removed. Empty: there was nothing to do.
    pub changed: Vec<PathBuf>,
    /// What was left alone and why (a skill the person changed).
    pub kept: Vec<String>,
}

/// The skill file's standing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skill {
    Missing,
    Current,
    Old,
    Theirs,
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| {
            format!(
                "{} is not UTF-8 text: Orrery will not edit it; save it as UTF-8, then run this again",
                path.display()
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("could not read {}: {e}", path.display())),
    }
}

fn skill_state(path: &Path) -> Result<Skill, String> {
    let Some(text) = read_text(path)? else {
        return Ok(Skill::Missing);
    };
    // An editor or git may have turned the line ends: the text is still ours.
    let text = text.replace("\r\n", "\n");
    Ok(if text == skill_text() {
        Skill::Current
    } else if SKILL_HASHES.contains(&hash(&text).as_str()) {
        Skill::Old
    } else {
        Skill::Theirs
    })
}

/// The line ending a file already uses: CRLF when it has one, else LF.
fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// The block with its markers, in the file's line ending.
fn block(eol: &str) -> String {
    let mut out = String::from(START);
    for line in BLOCK.lines() {
        out.push_str(eol);
        out.push_str(line);
    }
    out.push_str(eol);
    out.push_str(END);
    out
}

/// The span `START..=END` in `text`, or `None` when there is no block.
///
/// # Errors
///
/// One marker without the other, two of one, or the end before the start: the fix in the message.
fn find_block(text: &str, file: &str) -> Result<Option<(usize, usize)>, String> {
    let starts = text.matches(START).count();
    let ends = text.matches(END).count();
    let damaged = |what: &str| {
        Err(format!(
            "{file}: {what}; Orrery edits only between one `{START}` line and one `{END}` line. \
             Delete the leftover marker lines (and the lines between them, if they are Orrery's), then run this again"
        ))
    };
    match (starts, ends) {
        (0, 0) => Ok(None),
        (1, 1) => {
            let s = text.find(START).expect("counted");
            let e = text.find(END).expect("counted");
            if e < s {
                return damaged("the end marker comes before the start marker");
            }
            Ok(Some((s, e + END.len())))
        }
        (_, 0) => damaged("the end marker is missing"),
        (0, _) => damaged("the start marker is missing"),
        _ => damaged("a marker is there more than once"),
    }
}

/// `text` with Orrery's block in it: replaced where it is, else added at the end after a blank line.
/// Everything outside the markers is kept byte for byte.
///
/// # Errors
///
/// Damaged markers ([`find_block`]); `file` names the file in the message.
pub fn with_block(text: &str, file: &str) -> Result<String, String> {
    let eol = eol(text);
    let block = block(eol);
    Ok(match find_block(text, file)? {
        Some((s, e)) => format!("{}{block}{}", &text[..s], &text[e..]),
        None if text.is_empty() => format!("{block}{eol}"),
        // A file with no last line ending keeps having none, so removing the block gives it back whole.
        None if !text.ends_with('\n') => format!("{text}{eol}{eol}{block}"),
        None => format!("{text}{eol}{block}{eol}"),
    })
}

/// `text` without Orrery's block, and without the blank line [`with_block`] put before it.
///
/// # Errors
///
/// Damaged markers ([`find_block`]).
pub fn without_block(text: &str, file: &str) -> Result<String, String> {
    let Some((s, e)) = find_block(text, file)? else {
        return Ok(text.to_owned());
    };
    let eol = eol(text);
    let (mut before, after) = (&text[..s], &text[e..]);
    let after = match after.strip_prefix(eol) {
        Some(rest) => {
            before = before.strip_suffix(eol).unwrap_or(before);
            rest
        }
        // The block ended the file: it went in after two line endings.
        None => {
            before = before.strip_suffix(eol).unwrap_or(before);
            before = before.strip_suffix(eol).unwrap_or(before);
            after
        }
    };
    Ok(format!("{before}{after}"))
}

/// Where Orrery's skill stands for `agent`.
#[must_use]
pub fn status_of(agent: &'static Agent, home: &Path) -> Status {
    let skill = agent.skill_file(home);
    let instructions = agent.instructions_file(home);
    let mut row = Status {
        id: agent.id,
        title: agent.title,
        found: agent.found(home),
        state: State::NotInstalled,
        skill: skill.clone(),
        instructions: instructions.clone(),
        problem: None,
    };
    let skill = match skill.as_deref().map(skill_state).transpose() {
        Ok(s) => s,
        Err(why) => {
            row.state = State::Damaged;
            row.problem = Some(why);
            return row;
        }
    };
    // None: no instructions file to hold a block. Some(None): the file has no block.
    let block = match instructions.as_deref().map(|path| {
        let text = read_text(path)?.unwrap_or_default();
        Ok::<_, String>(
            find_block(&text, &path.display().to_string())?
                .map(|(s, e)| text[s..e].replace("\r\n", "\n") == block("\n")),
        )
    }) {
        None => None,
        Some(Ok(b)) => Some(b),
        Some(Err(why)) => {
            row.state = State::Damaged;
            row.problem = Some(why);
            return row;
        }
    };
    let skill_missing = matches!(skill, None | Some(Skill::Missing));
    let block_missing = matches!(block, None | Some(None));
    row.state = if skill == Some(Skill::Theirs) {
        State::Changed
    } else if skill_missing && block_missing {
        State::NotInstalled
    } else if matches!(skill, Some(Skill::Missing | Skill::Old))
        || matches!(block, Some(None | Some(false)))
    {
        State::UpdateAvailable
    } else {
        State::Installed
    };
    row
}

/// Every known agent's row, found or not (Settings lists the found ones).
#[must_use]
pub fn status(home: &Path) -> Vec<Status> {
    AGENTS.iter().map(|a| status_of(a, home)).collect()
}

/// Write the skill and the block for `agent`. Repeatable: what is already current is left alone.
///
/// # Errors
///
/// Damaged markers or a file that cannot be read or written: the message names the file and the fix.
/// Nothing is written when the instructions file is refused.
pub fn install(agent: &'static Agent, home: &Path) -> Result<Outcome, String> {
    let mut out = Outcome {
        id: agent.id,
        ..Outcome::default()
    };
    // The block is worked out first: damaged markers refuse before anything is written.
    let block = match agent.instructions_file(home) {
        Some(path) => {
            let text = read_text(&path)?.unwrap_or_default();
            let new = with_block(&text, &path.display().to_string())?;
            (new != text).then_some((path, new))
        }
        None => None,
    };
    if let Some(path) = agent.skill_file(home) {
        match skill_state(&path)? {
            Skill::Current => {}
            Skill::Missing | Skill::Old => {
                orrery_config::atomic::write(&path, skill_text())
                    .map_err(|e| format!("could not write {}: {e}", path.display()))?;
                out.changed.push(path);
            }
            Skill::Theirs => out.kept.push(format!(
                "{} was changed by you and is kept; delete it and run this again for Orrery's text",
                path.display()
            )),
        }
    }
    if let Some((path, new)) = block {
        orrery_config::atomic::write(&path, new)
            .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        out.changed.push(path);
    }
    Ok(out)
}

/// Remove exactly what [`install`] wrote for `agent`: its skill (unless the person changed it) and its
/// block. An instructions file left empty is deleted, as is the skill's folder.
///
/// # Errors
///
/// As [`install`].
pub fn uninstall(agent: &'static Agent, home: &Path) -> Result<Outcome, String> {
    let mut out = Outcome {
        id: agent.id,
        ..Outcome::default()
    };
    let block = match agent.instructions_file(home) {
        Some(path) => match read_text(&path)? {
            Some(text) => {
                let new = without_block(&text, &path.display().to_string())?;
                (new != text).then_some((path, new))
            }
            None => None,
        },
        None => None,
    };
    if let Some(path) = agent.skill_file(home) {
        match skill_state(&path)? {
            Skill::Missing => {}
            Skill::Current | Skill::Old => {
                std::fs::remove_file(&path)
                    .map_err(|e| format!("could not remove {}: {e}", path.display()))?;
                // Only when empty: a file the person put beside it keeps the folder.
                if let Some(dir) = path.parent() {
                    let _ = std::fs::remove_dir(dir);
                    if let Some(skills) = dir.parent() {
                        let _ = std::fs::remove_dir(skills);
                    }
                }
                out.changed.push(path);
            }
            Skill::Theirs => out.kept.push(format!(
                "{} was changed by you and is kept; delete it yourself if you no longer want it",
                path.display()
            )),
        }
    }
    if let Some((path, new)) = block {
        if new.is_empty() {
            std::fs::remove_file(&path)
                .map_err(|e| format!("could not remove {}: {e}", path.display()))?;
        } else {
            orrery_config::atomic::write(&path, new)
                .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        }
        out.changed.push(path);
    }
    Ok(out)
}

/// Install for every agent `skills.install` in the config file at `config` names and that is found
/// but has nothing installed yet. What a start and the desktop app call (decision 0189 §8).
///
/// An agent already installed, changed or damaged is left alone: a start never rewrites or reports
/// on what the person has; `orrery skills status` does.
///
/// # Errors
///
/// The key does not read; or an install failed (the others still ran: their outcomes are lost only
/// with the first error's message).
pub fn install_missing(home: &Path, config: &Path) -> Result<Vec<Outcome>, String> {
    let wanted: Vec<&'static Agent> = match skills_install::read(config)? {
        None | Some(SkillsInstall::Off) => return Ok(Vec::new()),
        Some(SkillsInstall::All) => found(home),
        Some(SkillsInstall::Agents(ids)) => found(home)
            .into_iter()
            .filter(|a| ids.iter().any(|id| id == a.id))
            .collect(),
    };
    let mut outcomes = Vec::new();
    let mut first_error = None;
    for agent in wanted {
        if status_of(agent, home).state != State::NotInstalled {
            continue;
        }
        match install(agent, home) {
            Ok(o) => outcomes.push(o),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    first_error.map_or(Ok(outcomes), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: &str = "CLAUDE.md";

    #[test]
    fn a_block_goes_in_and_comes_out_leaving_the_text_byte_identical() {
        for text in [
            "",
            "# Mine\n\nKeep this.\n",
            "no last newline",
            "a\r\nb\r\n",
            "a\r\nb",
        ] {
            let with = with_block(text, F).unwrap();
            assert!(with.starts_with(text), "the text before is kept: {with:?}");
            assert!(with.contains(START) && with.contains(END));
            if text.contains("\r\n") {
                assert!(
                    !with.replace("\r\n", "").contains('\n'),
                    "a CRLF file stays CRLF: {with:?}"
                );
            }
            assert_eq!(
                with_block(&with, F).unwrap(),
                with,
                "a second install changes nothing"
            );
            assert_eq!(
                without_block(&with, F).unwrap(),
                text,
                "removed: byte identical"
            );
        }
    }

    #[test]
    fn a_block_is_replaced_in_place_and_the_text_around_it_kept() {
        let text = format!("before\n{START}\nold words\n{END}\nafter\n");
        let new = with_block(&text, F).unwrap();
        assert!(new.starts_with("before\n") && new.ends_with(&format!("{END}\nafter\n")));
        assert!(!new.contains("old words") && new.contains("orrery command list"));
    }

    #[test]
    fn damaged_markers_are_refused_with_the_fix() {
        for text in [
            format!("a\n{START}\nb\n"),
            format!("a\n{END}\n"),
            format!("{END}\n{START}\n"),
            format!("{START}\n{END}\n{START}\n{END}\n"),
        ] {
            let why = with_block(&text, F).unwrap_err();
            assert!(
                why.contains(F) && why.contains("Delete the leftover marker"),
                "{why}"
            );
            assert!(without_block(&text, F).is_err());
        }
    }

    fn home_with_claude() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".claude")).unwrap();
        home
    }

    #[test]
    fn install_is_repeatable_and_uninstall_leaves_no_trace() {
        let home = home_with_claude();
        let claude = agent("claude").unwrap();
        let md = home.path().join(".claude/CLAUDE.md");
        std::fs::write(&md, "# Mine\r\n").unwrap();
        assert_eq!(status_of(claude, home.path()).state, State::NotInstalled);

        let first = install(claude, home.path()).unwrap();
        assert_eq!(first.changed.len(), 2, "{first:?}");
        assert_eq!(status_of(claude, home.path()).state, State::Installed);
        let second = install(claude, home.path()).unwrap();
        assert!(
            second.changed.is_empty() && second.kept.is_empty(),
            "{second:?}"
        );

        uninstall(claude, home.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&md).unwrap(), "# Mine\r\n");
        assert!(
            !home.path().join(".claude/skills").exists(),
            "the skill and its folders are gone"
        );
        assert_eq!(status_of(claude, home.path()).state, State::NotInstalled);
    }

    #[test]
    fn an_instructions_file_install_created_is_deleted_by_uninstall() {
        let home = home_with_claude();
        let claude = agent("claude").unwrap();
        install(claude, home.path()).unwrap();
        uninstall(claude, home.path()).unwrap();
        let left: Vec<_> = std::fs::read_dir(home.path().join(".claude"))
            .unwrap()
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn a_skill_the_person_changed_is_kept_and_said() {
        let home = home_with_claude();
        let claude = agent("claude").unwrap();
        install(claude, home.path()).unwrap();
        let skill = claude.skill_file(home.path()).unwrap();
        std::fs::write(&skill, "my own words\n").unwrap();
        assert_eq!(status_of(claude, home.path()).state, State::Changed);

        let again = install(claude, home.path()).unwrap();
        assert_eq!(again.kept.len(), 1, "{again:?}");
        let gone = uninstall(claude, home.path()).unwrap();
        assert_eq!(gone.kept.len(), 1, "{gone:?}");
        assert_eq!(std::fs::read_to_string(&skill).unwrap(), "my own words\n");
    }

    /// The only text released so far.
    const RELEASED: &str = include_str!("../tests/fixtures/released/orrery_skill-v0.30.21.md");

    #[test]
    fn todays_text_is_known() {
        let today = hash(&skill_text());
        assert!(
            SKILL_HASHES.contains(&today.as_str()),
            "the skill changed: add \"{today}\" at the end of SKILL_HASHES; add this line, never replace one"
        );
        let released = "4f58244d5fb24cbc2e5180862bbbd38ecdcd828dbfd622bea3f3f8da6e4b3269";
        assert!(SKILL_HASHES.contains(&released), "people have this text");
        assert_eq!(hash(&RELEASED.replace("\r\n", "\n")), released);
    }

    /// A home where Claude Code has the released skill, once with each line end.
    fn homes_with_the_released_skill() -> [tempfile::TempDir; 2] {
        let lf = RELEASED.replace("\r\n", "\n");
        [lf.replace('\n', "\r\n"), lf].map(|text| {
            let home = home_with_claude();
            let claude = agent("claude").unwrap();
            install(claude, home.path()).unwrap();
            std::fs::write(claude.skill_file(home.path()).unwrap(), text).unwrap();
            home
        })
    }

    #[test]
    fn a_released_text_is_old_and_replaced() {
        let claude = agent("claude").unwrap();
        for home in homes_with_the_released_skill() {
            let skill = claude.skill_file(home.path()).unwrap();
            assert_eq!(status_of(claude, home.path()).state, State::UpdateAvailable);
            let done = install(claude, home.path()).unwrap();
            assert_eq!(done.changed, std::slice::from_ref(&skill), "{done:?}");
            assert!(done.kept.is_empty(), "{done:?}");
            assert_eq!(std::fs::read_to_string(&skill).unwrap(), skill_text());
            assert_eq!(status_of(claude, home.path()).state, State::Installed);
        }
    }

    #[test]
    fn a_released_text_is_removed_by_uninstall() {
        let claude = agent("claude").unwrap();
        for home in homes_with_the_released_skill() {
            let gone = uninstall(claude, home.path()).unwrap();
            assert!(gone.kept.is_empty(), "{gone:?}");
            assert!(!claude.skill_file(home.path()).unwrap().exists());
        }
    }

    #[test]
    fn damaged_markers_write_nothing_and_show_in_the_status() {
        let home = home_with_claude();
        let claude = agent("claude").unwrap();
        let md = home.path().join(".claude/CLAUDE.md");
        std::fs::write(&md, format!("a\n{START}\n")).unwrap();
        assert!(install(claude, home.path()).is_err());
        assert!(
            !claude.skill_file(home.path()).unwrap().exists(),
            "nothing written"
        );
        let row = status_of(claude, home.path());
        assert_eq!(row.state, State::Damaged);
        assert!(row.problem.unwrap().contains("end marker is missing"));
    }

    #[test]
    fn each_agent_writes_where_its_documentation_says() {
        let home = Path::new("H");
        let places = |id: &str| {
            let a = agent(id).unwrap();
            let rel = |p: Option<PathBuf>| {
                p.map(|p| {
                    p.strip_prefix(home)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/")
                })
            };
            (rel(a.skill_file(home)), rel(a.instructions_file(home)))
        };
        let both = |s: &str, i: &str| (Some(s.to_owned()), Some(i.to_owned()));
        assert_eq!(
            places("claude"),
            both(".claude/skills/orrery/SKILL.md", ".claude/CLAUDE.md")
        );
        assert_eq!(
            places("codex"),
            both(".agents/skills/orrery/SKILL.md", ".codex/AGENTS.md")
        );
        assert_eq!(
            places("copilot"),
            both(
                ".copilot/skills/orrery/SKILL.md",
                ".copilot/copilot-instructions.md"
            )
        );
        assert_eq!(
            places("pi"),
            both(".pi/agent/skills/orrery/SKILL.md", ".pi/agent/AGENTS.md")
        );
        assert_eq!(
            places("gemini"),
            both(".gemini/skills/orrery/SKILL.md", ".gemini/GEMINI.md")
        );
        assert_eq!(
            AGENTS.len(),
            5,
            "a new agent gets its row here, from its documentation"
        );
    }

    #[test]
    fn install_missing_installs_what_the_key_names_and_lacks() {
        let home = home_with_claude();
        std::fs::create_dir_all(home.path().join(".codex")).unwrap();
        let config = home.path().join("config.toml");
        assert!(
            install_missing(home.path(), &config).unwrap().is_empty(),
            "no key: nothing"
        );
        skills_install::write(
            &config,
            &SkillsInstall::Agents(vec!["codex".into(), "gemini".into()]),
        )
        .unwrap();
        let done = install_missing(home.path(), &config).unwrap();
        assert_eq!(
            done.iter().map(|o| o.id).collect::<Vec<_>>(),
            ["codex"],
            "gemini is not found"
        );
        assert!(
            install_missing(home.path(), &config).unwrap().is_empty(),
            "the second start: nothing"
        );
        assert_eq!(
            status_of(agent("claude").unwrap(), home.path()).state,
            State::NotInstalled
        );
    }
}
