//! `orrery ade import [--check] [--from <file>] [--skip] [--json]` (decision
//! 0159 §2): the old ADE's projects and agents, from its `orrery.db`, into the
//! person's `config-ade.toml` as `[[projects]]` and `[[agents]]`, with
//! `[migration] old-ade`. Writing those keys by hand does the same (0003).
//!
//! # Limits
//!
//! - The database is only read: opened read-only by a `mode=ro` URI, and
//!   `immutable=1` when no `-wal` is beside it, so no `-wal` or `-shm` is made
//!   next to the person's file. With the old ADE running (a `-wal` there), what
//!   it has not written yet is not seen.
//! - Only the usual place per OS ([`default_db`]); anywhere else is `--from`.
//! - An agent whose folder is gone, or with no CLI recorded, stays behind and
//!   is named. A project or agent is known by its folder: a second run adds
//!   only what is new; one renamed by hand comes back under its old name.
//! - Tickets, comments, models, efforts and the old ADE's extensions stay
//!   behind.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use orrery_config::ade::{self, OldAde, Project, SavedAgent};

use crate::args::{AdeCommand, Cli};
use crate::exit::{Exit, fail_with};
use crate::style::{self, Report};

/// The old ADE's data folder's name, and its database's.
const DATA: &str = "com.kouji.orrery";
const DB: &str = "orrery.db";

/// Where the old ADE keeps `orrery.db` on `os` (`std::env::consts::OS`),
/// from the variables `env` gives: `%APPDATA%` on Windows, `$HOME/Library/
/// Application Support` on macOS, `$XDG_DATA_HOME` or `$HOME/.local/share`
/// elsewhere. Reads the variables through `env` only, so a sandbox that sets
/// them never reaches a person's file.
#[must_use]
pub fn default_db(os: &str, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = match os {
        "windows" => set("APPDATA")?,
        "macos" => set("HOME")?.join("Library").join("Application Support"),
        _ => {
            set("XDG_DATA_HOME").or_else(|| set("HOME").map(|h| h.join(".local").join("share")))?
        }
    };
    Some(base.join(DATA).join(DB))
}

/// An agent that stays behind, and why.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Skipped {
    /// Its name in the old ADE.
    pub name: String,
    /// Why, in a person's words.
    pub why: String,
}

/// What the old database holds that can come over.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Old {
    /// Every project, names unique among them.
    pub projects: Vec<Project>,
    /// The agents that can come over; `project` names one of `projects`.
    pub agents: Vec<SavedAgent>,
    /// The ones that cannot.
    pub skipped: Vec<Skipped>,
}

/// The old `tool` as a launcher's id (decision 0159 §4): the same word.
fn launcher_for(tool: &str) -> String {
    tool.trim().to_ascii_lowercase()
}

/// `path` as a read-only SQLite URI; `immutable` when nothing is writing it.
fn uri(path: &Path, immutable: bool) -> String {
    let mut p = path.to_string_lossy().replace('\\', "/");
    for (c, e) in [('%', "%25"), ('?', "%3f"), ('#', "%23"), (' ', "%20")] {
        p = p.replace(c, e);
    }
    // `file:C:/x` is read as a relative path; `file:///C:/x` is not.
    let slash = if p.starts_with('/') { "" } else { "///" };
    let imm = if immutable { "&immutable=1" } else { "" };
    format!("file:{slash}{p}?mode=ro{imm}")
}

/// Read the old ADE's database at `path`, read-only.
///
/// # Errors
///
/// A failure that says what to do: not there, not a database, not the old
/// ADE's, or locked.
pub fn read(path: &Path) -> Result<Old, Report> {
    use rusqlite::OpenFlags;
    let retry = format!("orrery ade import --from \"{}\"", path.display());
    if !path.is_file() {
        return Err(
            Report::failure(format!("there is no {}", path.display())).step(
                "name the old ADE's database",
                "orrery ade import --from <orrery.db>",
            ),
        );
    }
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let running = Path::new(&wal).exists();
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let not_db = |e: rusqlite::Error| {
        Report::failure(format!("{} is not the old ADE's database", path.display()))
            .note(e.to_string())
            .step(
                "name the old ADE's orrery.db",
                "orrery ade import --from <orrery.db>",
            )
            .step(
                "if the old ADE is writing it, close it and try again",
                retry.clone(),
            )
    };
    let db = rusqlite::Connection::open_with_flags(uri(path, !running), flags).map_err(not_db)?;
    let mut projects: Vec<Project> = Vec::new();
    let mut ids: Vec<(String, String, String)> = Vec::new(); // (old id, name, path)
    {
        let mut q = db
            .prepare(
                "SELECT CAST(id AS TEXT), COALESCE(name, ''), COALESCE(path, '') FROM projects ORDER BY rowid",
            )
            .map_err(not_db)?;
        let rows = q
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(not_db)?;
        for row in rows {
            let (id, name, path) = row.map_err(not_db)?;
            if path.trim().is_empty() {
                continue;
            }
            let want = if name.trim().is_empty() {
                Path::new(&path).file_name().map_or_else(
                    || "project".to_owned(),
                    |n| n.to_string_lossy().into_owned(),
                )
            } else {
                name.trim().to_owned()
            };
            let name = ade::unique_name(&want, |n| projects.iter().any(|p| p.name == n));
            projects.push(Project {
                name: name.clone(),
                path: path.clone(),
            });
            ids.push((id, name, path));
        }
    }
    let mut old = Old {
        projects,
        ..Old::default()
    };
    let mut q = db
        .prepare(
            "SELECT CAST(project_id AS TEXT), COALESCE(tool, ''), COALESCE(name, ''), branch, worktree, session_id FROM agents ORDER BY rowid",
        )
        .map_err(not_db)?;
    let rows = q
        .query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
            ))
        })
        .map_err(not_db)?;
    let some = |v: Option<String>| v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    for row in rows {
        let (project_id, tool, name, branch, worktree, session) = row.map_err(not_db)?;
        let project = project_id.and_then(|id| ids.iter().find(|(i, ..)| *i == id));
        let name = if name.trim().is_empty() {
            some(branch.clone()).unwrap_or_else(|| "agent".to_owned())
        } else {
            name.trim().to_owned()
        };
        let launcher = launcher_for(&tool);
        if launcher.is_empty() {
            old.skipped.push(Skipped {
                name,
                why: "no CLI was recorded for it".to_owned(),
            });
            continue;
        }
        // An agent with no worktree of its own ran in its project's folder.
        let Some(folder) = some(worktree).or_else(|| project.map(|(_, _, p)| p.clone())) else {
            old.skipped.push(Skipped {
                name,
                why: "it has no folder".to_owned(),
            });
            continue;
        };
        if !Path::new(&folder).is_dir() {
            old.skipped.push(Skipped {
                name,
                why: format!("its folder {folder} is gone"),
            });
            continue;
        }
        old.agents.push(SavedAgent {
            name,
            project: project.map(|(_, n, _)| n.clone()),
            launcher,
            folder,
            branch: some(branch),
            session: some(session),
        });
    }
    Ok(old)
}

/// What a run does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Bring them over, and record `imported`.
    Import,
    /// Count only; change nothing.
    Check,
    /// Bring nothing, and record `skipped`.
    Skip,
}

/// What a run found and did: `--json` prints it as it is.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Outcome {
    /// Whether the old database is there.
    pub found: bool,
    /// Where it was looked for.
    pub file: Option<PathBuf>,
    /// Projects in it.
    pub projects: usize,
    /// Agents in it, those that stay behind included.
    pub agents: usize,
    /// The agents that stay behind.
    pub skipped: Vec<Skipped>,
    /// What was brought over (with `--check`: what would be).
    pub imported: Imported,
    /// `[migration] old-ade` after the run.
    pub migration: Option<OldAde>,
    /// Every row the old database holds, as read: the desktop's preview builds its folders and sessions from it.
    pub old: Old,
}

/// Counts of what came over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Imported {
    /// New `[[projects]]`.
    pub projects: usize,
    /// New `[[agents]]`.
    pub agents: usize,
}

/// One run against the database at `db` (`None`: there is none) and the
/// config file at `config`.
///
/// # Errors
///
/// The database's failure from [`read`], or the config's, with the fix.
pub fn run(db: Option<&Path>, config: &Path, mode: Mode) -> Result<Outcome, Report> {
    let file = db.map(Path::to_path_buf);
    let found = db.is_some_and(Path::is_file);
    let old = match db {
        Some(p) if found || mode != Mode::Skip => read(p)?,
        _ => Old::default(),
    };
    let fix = |e: ade::AdeError| {
        Report::failure(e.to_string()).step(
            "fix or free that file, then run the import again",
            "orrery ade import",
        )
    };
    let (added, migration) = match mode {
        Mode::Check => {
            let existing = ade::AdeConfig::read(config).map_err(fix)?;
            (
                ade::merge(&existing, &old.projects, &old.agents),
                existing.migration.old_ade,
            )
        }
        Mode::Import => (
            ade::import(config, &old.projects, &old.agents, Some(OldAde::Imported)).map_err(fix)?,
            Some(OldAde::Imported),
        ),
        Mode::Skip => {
            ade::set_migration(config, OldAde::Skipped).map_err(fix)?;
            (ade::Additions::default(), Some(OldAde::Skipped))
        }
    };
    Ok(Outcome {
        found,
        file,
        projects: old.projects.len(),
        agents: old.agents.len() + old.skipped.len(),
        skipped: old.skipped.clone(),
        imported: Imported {
            projects: added.projects.len(),
            agents: added.agents.len(),
        },
        migration,
        old,
    })
}

/// Run `orrery ade <command>`.
pub fn dispatch(cli: &Cli, command: &AdeCommand) -> ! {
    let AdeCommand::Import {
        check,
        from,
        skip,
        source,
    } = command;
    if *source == crate::args::ImportSource::Cmux {
        super::cmux_import::dispatch(cli, from.as_deref(), *check, *skip);
    }
    let mode = match (*check, *skip) {
        (true, _) => Mode::Check,
        (_, true) => Mode::Skip,
        _ => Mode::Import,
    };
    let db = from
        .clone()
        .or_else(|| default_db(std::env::consts::OS, |k| std::env::var_os(k)));
    let config = super::machine::user_file();
    // Nothing there: `--check` says so, `--skip` records the no, an import
    // is refused with where to point it.
    if mode == Mode::Import && !db.as_deref().is_some_and(Path::is_file) {
        let looked = db.as_ref().map_or_else(
            || "no data folder to look in (APPDATA or HOME is not set)".to_owned(),
            |p| format!("looked for {}", p.display()),
        );
        fail_with(
            Exit::Usage,
            &Report::failure("the old ADE's database is not there")
                .note(looked)
                .step("name it", "orrery ade import --from <orrery.db>")
                .step(
                    "or record that there is nothing to bring",
                    "orrery ade import --skip",
                ),
        );
    }
    let db = match (mode, db) {
        (Mode::Check | Mode::Skip, Some(p)) if !p.is_file() && from.is_none() => None,
        (_, db) => db,
    };
    let out = run(db.as_deref(), &config, mode).unwrap_or_else(|r| fail_with(Exit::Usage, &r));
    if cli.json {
        println!(
            "{}",
            serde_json::to_string(&out).unwrap_or_else(|_| "{}".to_owned())
        );
        Exit::Ok.exit()
    }
    print_text(&out, mode, &config);
    Exit::Ok.exit()
}

fn print_text(out: &Outcome, mode: Mode, config: &Path) {
    let n = |k: usize, one: &str| format!("{k} {one}{}", if k == 1 { "" } else { "s" });
    match mode {
        Mode::Skip => {
            println!(
                "{} the ADE will not ask again",
                style::good("recorded the no:")
            );
            println!("{}", style::quiet(&format!("in {}", config.display())));
            println!(
                "{}",
                Report::success("bring them over later")
                    .step("import", "orrery ade import")
                    .render()
                    .trim_end()
            );
            return;
        }
        _ if !out.found => {
            println!(
                "{}",
                style::quiet("the old ADE's database is not there: nothing to bring")
            );
            return;
        }
        _ => {}
    }
    let from = out
        .file
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    println!(
        "{} {} and {} {}",
        style::quiet("found"),
        n(out.projects, "project"),
        n(out.agents, "agent"),
        style::quiet(&format!("in {from}"))
    );
    let verb = if mode == Mode::Check {
        "would bring"
    } else {
        "brought over"
    };
    println!(
        "{} {} and {}",
        style::good(verb),
        n(out.imported.projects, "new project"),
        n(out.imported.agents, "new agent")
    );
    for s in &out.skipped {
        println!(
            "  {} {}: {}",
            style::quiet("left behind"),
            style::id(&s.name),
            s.why
        );
    }
    if mode == Mode::Check {
        println!(
            "{}",
            Report::success("nothing changed")
                .step("bring them over", "orrery ade import")
                .render()
                .trim_end()
        );
    } else {
        println!("{}", style::quiet(&format!("in {}", config.display())));
        println!(
            "{}",
            Report::success("open them from the ADE")
                .step("open the ADE", "orrery --ade")
                .render()
                .trim_end()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(r: Result<Outcome, Report>) -> Outcome {
        r.unwrap_or_else(|e| panic!("{}", e.render()))
    }

    /// The old ADE's tables, filled in the test: never a person's file.
    fn old_db(dir: &Path, live: &Path) -> PathBuf {
        let path = dir.join("orrery.db");
        let db = rusqlite::Connection::open(&path).unwrap();
        let live = live.display().to_string();
        let gone = dir.join("gone").display().to_string();
        db.execute_batch(
            "CREATE TABLE projects(id INTEGER PRIMARY KEY, name TEXT, path TEXT, icon TEXT, color TEXT);
             CREATE TABLE agents(id TEXT, project_id INTEGER, tool TEXT, model TEXT, effort TEXT, name TEXT,
               task TEXT, status TEXT, branch TEXT, worktree TEXT, base TEXT, started TEXT, session_id TEXT,
               ticket_id TEXT, last_run_at TEXT);",
        )
        .unwrap();
        db.execute(
            "INSERT INTO projects(id, name, path) VALUES (1, 'shop', ?1)",
            [&live],
        )
        .unwrap();
        let agent = |id: &str, tool: &str, name: &str, folder: &str, session: Option<&str>| {
            db.execute(
                "INSERT INTO agents(id, project_id, tool, model, name, branch, worktree, session_id) VALUES (?1, 1, ?2, 'opus', ?3, 'feat/x', ?4, ?5)",
                rusqlite::params![id, tool, name, folder, session],
            )
            .unwrap();
        };
        agent("a1", "claude", "fix", &live, Some("s-1"));
        agent("a2", "claude", "lost", &gone, Some("s-2"));
        agent("a3", "codex", "fix", &format!("{live}/sub"), None);
        agent("a4", "aider", "odd", &format!("{live}/odd"), Some("s-4"));
        std::fs::create_dir_all(Path::new(&live).join("sub")).unwrap();
        std::fs::create_dir_all(Path::new(&live).join("odd")).unwrap();
        path
    }

    #[test]
    fn the_old_place_comes_from_the_variables_only() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| OsString::from(v))
            }
        };
        assert_eq!(
            default_db("windows", env(&[("APPDATA", "C:/a")])),
            Some(Path::new("C:/a").join(DATA).join(DB))
        );
        assert_eq!(
            default_db("macos", env(&[("HOME", "/h")])),
            Some(
                Path::new("/h/Library/Application Support")
                    .join(DATA)
                    .join(DB)
            )
        );
        assert_eq!(
            default_db("linux", env(&[("HOME", "/h")])),
            Some(Path::new("/h/.local/share").join(DATA).join(DB))
        );
        assert_eq!(
            default_db("linux", env(&[("HOME", "/h"), ("XDG_DATA_HOME", "/x")])),
            Some(Path::new("/x").join(DATA).join(DB))
        );
        assert_eq!(default_db("windows", env(&[])), None);
    }

    #[test]
    fn the_uri_is_read_only() {
        assert_eq!(uri(Path::new("/a/b.db"), false), "file:/a/b.db?mode=ro");
        assert_eq!(
            uri(Path::new("C:\\a b\\x#1.db"), true),
            "file:///C:/a%20b/x%231.db?mode=ro&immutable=1"
        );
    }

    #[test]
    fn import_check_and_a_second_run() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("shop");
        std::fs::create_dir_all(&live).unwrap();
        let db = old_db(dir.path(), &live);
        let config = dir.path().join("config-ade.toml");

        let check = ok(run(Some(&db), &config, Mode::Check));
        assert!(check.found);
        assert_eq!((check.projects, check.agents), (1, 4));
        assert_eq!(
            check.imported,
            Imported {
                projects: 1,
                agents: 3
            }
        );
        assert_eq!(check.migration, None);
        assert_eq!(
            (check.old.projects.len(), check.old.agents.len()),
            (1, 3),
            "the rows, for the desktop's preview"
        );
        assert!(!config.exists(), "--check writes nothing");
        assert_eq!(check.skipped.len(), 1);
        assert_eq!(check.skipped[0].name, "lost");
        assert!(
            check.skipped[0].why.contains("is gone"),
            "{:?}",
            check.skipped
        );

        let out = ok(run(Some(&db), &config, Mode::Import));
        assert_eq!(
            out.imported,
            Imported {
                projects: 1,
                agents: 3
            }
        );
        assert_eq!(out.migration, Some(OldAde::Imported));
        let c = ade::AdeConfig::read(&config).unwrap();
        let names: Vec<_> = c.agents.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["fix", "fix-2", "odd"]);
        assert_eq!(c.agents[0].session.as_deref(), Some("s-1"));
        assert_eq!(c.agents[1].session, None, "no session: opens fresh");
        assert_eq!(c.agents[1].launcher, "codex");
        assert_eq!(c.agents[2].launcher, "aider", "an unknown tool as it is");
        assert_eq!(c.agents[0].project.as_deref(), Some("shop"));
        assert_eq!(c.agents[0].branch.as_deref(), Some("feat/x"));

        let again = ok(run(Some(&db), &config, Mode::Import));
        assert_eq!(
            again.imported,
            Imported::default(),
            "a second run adds nothing"
        );
        assert_eq!(ade::AdeConfig::read(&config).unwrap(), c);

        let mut wal = db.as_os_str().to_owned();
        wal.push("-wal");
        let mut shm = db.as_os_str().to_owned();
        shm.push("-shm");
        assert!(
            !Path::new(&wal).exists() && !Path::new(&shm).exists(),
            "nothing made beside the old file"
        );
    }

    #[test]
    fn the_file_alone_reproduces_the_import() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("shop");
        std::fs::create_dir_all(&live).unwrap();
        let db = old_db(dir.path(), &live);
        let config = dir.path().join("config-ade.toml");
        ok(run(Some(&db), &config, Mode::Import));
        let imported = ade::AdeConfig::read(&config).unwrap();
        let l = live.display().to_string();
        let by_hand = "[migration]\nold-ade = \"imported\"\n";
        let rows = format!(
            "{by_hand}\n[[projects]]\nname = \"shop\"\npath = {l:?}\n\n\
             [[agents]]\nname = \"fix\"\nproject = \"shop\"\nlauncher = \"claude\"\nfolder = {l:?}\nbranch = \"feat/x\"\nsession = \"s-1\"\n\n\
             [[agents]]\nname = \"fix-2\"\nproject = \"shop\"\nlauncher = \"codex\"\nfolder = {:?}\nbranch = \"feat/x\"\n\n\
             [[agents]]\nname = \"odd\"\nproject = \"shop\"\nlauncher = \"aider\"\nfolder = {:?}\nbranch = \"feat/x\"\nsession = \"s-4\"\n",
            format!("{l}/sub"),
            format!("{l}/odd"),
        );
        assert_eq!(ade::AdeConfig::parse(&rows, "by hand").unwrap(), imported);
    }

    #[test]
    fn skip_records_the_no_and_a_bad_file_says_the_fix() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config-ade.toml");
        let out = ok(run(None, &config, Mode::Skip));
        assert!(!out.found);
        assert_eq!(out.migration, Some(OldAde::Skipped));
        assert_eq!(
            ade::AdeConfig::read(&config).unwrap().migration.old_ade,
            Some(OldAde::Skipped)
        );
        let not_db = dir.path().join("orrery.db");
        std::fs::write(&not_db, "not sqlite").unwrap();
        let err = run(Some(&not_db), &config, Mode::Check)
            .err()
            .unwrap()
            .render();
        assert!(
            err.contains("is not the old ADE's database") && err.contains("--from"),
            "{err}"
        );
        let missing = run(Some(&dir.path().join("none.db")), &config, Mode::Import)
            .err()
            .unwrap()
            .render();
        assert!(
            missing.contains("there is no") && missing.contains("--from"),
            "{missing}"
        );
    }
}
