//! `orrery ade import --source cmux [--from <file>] [--check] [--skip] [--json]`
//! (decision 0176): cmux's workspaces and terminals, from the session file cmux
//! saves, as the same answer the old ADE's import gives (decision 0159), with
//! what the desktop's import dialog needs besides: each workspace's group and
//! layout, what stays behind, when cmux saved it. `[migration] cmux` records it.
//!
//! # Limits
//!
//! - cmux runs on macOS only: without `--from`, any other system answers `os`.
//!   `--from <file>` reads a session file on any system.
//! - Only `version = 1` is read; a newer one is refused with the fix (update Orrery).
//! - The file is only read. cmux writes it every few seconds: what it had not
//!   saved yet is not seen.
//! - A terminal whose folder is gone stays behind and is named. Browser tabs,
//!   markdown and file previews stay behind, counted.
//! - The terminal ADE's `[[agents]]` know an agent by its folder, and need an
//!   agent: there, a plain shell does not come over, and two terminals in one
//!   folder come over as one. The desktop's import (`migrationImport`) brings both.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use orrery_config::ade::{self, OldAde, Project, SavedAgent};
use serde_json::Value;

use super::ade_import::{Imported, Mode, Skipped};
use crate::args::Cli;
use crate::exit::{Exit, fail_with};
use crate::style::{self, Report};

/// Seconds from 1970-01-01 to 2001-01-01, Swift's reference date.
const SWIFT_EPOCH: f64 = 978_307_200.0;

/// cmux's data folder under `$HOME` (macOS).
fn data_dir(env: &impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let home = env("HOME").filter(|v| !v.is_empty())?;
    Some(
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("cmux"),
    )
}

/// The newest `session-*.json` in `dir`, not a `-previous` copy nor a `.schema-v*` backup.
#[must_use]
pub fn newest(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with("session-")
                && n.ends_with(".json")
                && !n.contains("-previous")
                && !n.contains(".schema-v")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// How a workspace's panes stand: cmux's layout tree, with its panels' ids and ratios.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub enum Layout {
    /// One pane: its panels (cmux's tabs in a pane), and the one shown.
    Pane {
        /// Panel ids.
        pane: Vec<String>,
        /// The one shown.
        #[serde(skip_serializing_if = "Option::is_none")]
        selected: Option<String>,
    },
    /// Two parts side by side (`row`) or one above the other (`column`).
    Split {
        /// `row` or `column`.
        split: &'static str,
        /// The first part's share, 0 to 1.
        ratio: f64,
        /// Left or top.
        first: Box<Layout>,
        /// Right or bottom.
        second: Box<Layout>,
    },
}

impl Layout {
    fn read(v: &Value) -> Option<Layout> {
        match v["type"].as_str()? {
            "pane" => Some(Layout::Pane {
                pane: v["pane"]["panelIds"]
                    .as_array()?
                    .iter()
                    .filter_map(id)
                    .collect(),
                selected: v["pane"].get("selectedPanelId").and_then(id),
            }),
            "split" => {
                let s = &v["split"];
                Some(Layout::Split {
                    // cmux's `horizontal` lays its two parts out left to right.
                    split: if s["orientation"] == "vertical" {
                        "column"
                    } else {
                        "row"
                    },
                    ratio: s["dividerPosition"].as_f64().unwrap_or(0.5),
                    first: Box::new(Layout::read(&s["first"])?),
                    second: Box::new(Layout::read(&s["second"])?),
                })
            }
            _ => None,
        }
    }

    /// The panes left to right / top to bottom, each its shown panel; and the splits' ways.
    fn leaves(&self, out: &mut Vec<Option<String>>, ways: &mut Vec<&'static str>) {
        match self {
            Layout::Pane { pane, selected } => {
                out.push(selected.clone().or_else(|| pane.first().cloned()))
            }
            Layout::Split {
                split,
                first,
                second,
                ..
            } => {
                ways.push(*split);
                first.leaves(out, ways);
                second.leaves(out, ways);
            }
        }
    }
}

/// An id cmux wrote as a string or a number.
fn id(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A desktop tab that groups a workspace's panes (decision 0167: 2 or 3, one way).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Group {
    /// `row` or `column`.
    pub split: &'static str,
    /// The panels shown in the panes, in order.
    pub panes: Vec<String>,
}

/// A cmux workspace: a project, with what the desktop needs besides.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Workspace {
    /// Unique among them: its title, else its directory's last part.
    pub name: String,
    /// Its directory.
    pub path: String,
    /// The cmux group it is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Its panes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    /// Its panes as one tab, when they make one the desktop can hold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<Group>,
}

/// A terminal: the old ADE's agent row, with its panel id; no `launcher` is a plain shell.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Terminal {
    /// cmux's panel id.
    pub id: String,
    /// Its title, else its agent's kind, else `shell`.
    pub name: String,
    /// Its workspace's name.
    pub project: String,
    /// The agent's launcher id; none: a shell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launcher: Option<String>,
    /// Its directory.
    pub folder: String,
    /// Its git branch, shown only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The agent's conversation, continued through its launcher.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// cmux saw an agent run here and kept no record of it (`wasAgentRunning` with no `agent`): it comes as a shell.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unrecorded: bool,
}

/// What cmux's file holds that can come over.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Old {
    /// Every workspace with a directory.
    pub projects: Vec<Workspace>,
    /// Every terminal that can come over.
    pub agents: Vec<Terminal>,
    /// The ones that cannot.
    pub skipped: Vec<Skipped>,
}

/// What stays behind: browser tabs (their sites) and previews.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Behind {
    /// Browser tabs.
    pub browsers: usize,
    /// Their sites, each once.
    pub hosts: Vec<String>,
    /// Markdown, file previews and any other panel.
    pub previews: usize,
    /// Their titles.
    pub names: Vec<String>,
}

/// The file as read: rows, what stays behind, its version and when cmux saved it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Read {
    /// The rows.
    pub old: Old,
    /// What stays behind.
    pub behind: Behind,
    /// The file's `version`.
    pub version: u64,
    /// When cmux saved it, in seconds since 1970.
    pub saved: Option<u64>,
}

/// Why there is nothing to read, as the Settings row says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No file.
    None,
    /// Not macOS, and no `--from`.
    Os,
    /// Not JSON, or not cmux's.
    Unreadable(String),
    /// A version this Orrery does not read.
    Format(u64),
}

impl Problem {
    fn state(&self) -> &'static str {
        match self {
            Problem::None => "none",
            Problem::Os => "os",
            Problem::Unreadable(_) => "unreadable",
            Problem::Format(_) => "format",
        }
    }

    fn report(&self, file: Option<&Path>) -> Report {
        let at = file.map(|f| f.display().to_string()).unwrap_or_default();
        match self {
            Problem::None => Report::failure("cmux's saved session is not there")
                .note(if at.is_empty() {
                    "no HOME to look in".to_owned()
                } else {
                    format!("looked in {at}")
                })
                .step(
                    "name it",
                    "orrery ade import --source cmux --from <session-com.cmuxterm.app.json>",
                )
                .step(
                    "or record that there is nothing to bring",
                    "orrery ade import --source cmux --skip",
                ),
            Problem::Os => Report::failure("cmux runs on macOS only").step(
                "read a session file copied from a Mac",
                "orrery ade import --source cmux --from <file>",
            ),
            Problem::Unreadable(why) => {
                Report::failure(format!("{at} is not cmux's saved session"))
                    .note(why.clone())
                    .step(
                        "open cmux once so it saves again, then import again",
                        "orrery ade import --source cmux",
                    )
                    .step(
                        "or name another file",
                        "orrery ade import --source cmux --from <file>",
                    )
            }
            Problem::Format(n) => Report::failure(format!(
                "cmux saved this in a newer format (version {n}): update Orrery, then import again"
            ))
            .note(at)
            .note("update Orrery: Settings › Updates in the desktop app, or the installer again")
            .step("then import again", "orrery ade import --source cmux"),
        }
    }
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// A git branch cmux wrote as a string or as `{ branch, isDirty }`.
fn branch(v: &Value) -> Option<String> {
    text(v).or_else(|| text(&v["branch"]))
}

/// A URL's site: what is between `://` and the path.
fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let h = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    (!h.is_empty()).then(|| h.to_owned())
}

/// Seconds since 1970 for an ISO 8601 time: `2026-12-08T10:00:00Z`, with a fraction or an offset.
fn iso_secs(s: &str) -> Option<u64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (
        n(0, 4)?,
        n(5, 7)?,
        n(8, 10)?,
        n(11, 13)?,
        n(14, 16)?,
        n(17, 19)?,
    );
    let rest = s.get(19..)?;
    let rest = rest
        .strip_prefix('.')
        .map_or(rest, |r| r.trim_start_matches(|c: char| c.is_ascii_digit()));
    let off = match rest {
        "" | "Z" => 0,
        r if r.len() == 6 && (r.starts_with('+') || r.starts_with('-')) => {
            let o =
                r.get(1..3)?.parse::<i64>().ok()? * 3600 + r.get(4..6)?.parse::<i64>().ok()? * 60;
            if r.starts_with('-') { -o } else { o }
        }
        _ => return None,
    };
    // Days from civil (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + se - off).ok()
}

/// `createdAt` as seconds since 1970: Swift's reference-date number, or an ISO string.
fn date(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n
            .as_f64()
            .filter(|f| f.is_finite())
            .map(|f| (f + SWIFT_EPOCH).max(0.0) as u64),
        Value::String(s) => iso_secs(s.trim()),
        _ => None,
    }
}

/// Read cmux's session file at `path`.
///
/// # Errors
///
/// [`Problem::None`], [`Problem::Unreadable`] or [`Problem::Format`].
pub fn read(path: &Path) -> Result<Read, Problem> {
    if !path.is_file() {
        return Err(Problem::None);
    }
    let raw = std::fs::read(path).map_err(|e| Problem::Unreadable(e.to_string()))?;
    let v: Value =
        serde_json::from_slice(&raw).map_err(|e| Problem::Unreadable(format!("not JSON: {e}")))?;
    let (Some(version), Some(windows)) = (v["version"].as_u64(), v["windows"].as_array()) else {
        return Err(Problem::Unreadable(
            "it has no `version` and `windows`".to_owned(),
        ));
    };
    if version != 1 {
        return Err(Problem::Format(version));
    }
    let mtime = || {
        let t = std::fs::metadata(path).ok()?.modified().ok()?;
        Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
    };
    let mut out = Read {
        version,
        saved: date(&v["createdAt"]).or_else(mtime),
        ..Read::default()
    };
    let old = &mut out.old;
    for w in windows {
        let tm = &w["tabManager"];
        let groups = tm["workspaceGroups"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for ws in tm["workspaces"].as_array().into_iter().flatten() {
            let dir = text(&ws["currentDirectory"]);
            let want = text(&ws["customTitle"])
                .or_else(|| text(&ws["processTitle"]))
                .or_else(|| {
                    dir.as_deref()
                        .and_then(|d| Path::new(d).file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                })
                .unwrap_or_else(|| "workspace".to_owned());
            let wname = ade::unique_name(&want, |n| old.projects.iter().any(|p| p.name == n));
            let group = ws.get("groupId").and_then(id).and_then(|g| {
                groups
                    .iter()
                    .find(|x| x.get("id").and_then(id).as_deref() == Some(g.as_str()))
                    .and_then(|x| text(&x["name"]))
            });
            let layout = Layout::read(&ws["layout"]);
            let ws_branch = branch(&ws["gitBranch"]);
            let mut terminals: Vec<String> = Vec::new();
            for p in ws["panels"].as_array().into_iter().flatten() {
                let title = text(&p["customTitle"]).or_else(|| text(&p["title"]));
                let kind = text(&p["type"]).unwrap_or_default();
                if kind != "terminal" {
                    let b = &mut out.behind;
                    if kind == "browser" {
                        b.browsers += 1;
                        if let Some(h) = text(&p["browser"]["urlString"]).as_deref().and_then(host)
                            && !b.hosts.contains(&h)
                        {
                            b.hosts.push(h);
                        }
                    } else {
                        b.previews += 1;
                        b.names.extend(title);
                    }
                    continue;
                }
                let t = &p["terminal"];
                let agent = &t["agent"];
                let launcher = text(&agent["kind"]).map(|k| k.to_ascii_lowercase());
                let name = title
                    .or_else(|| launcher.clone())
                    .unwrap_or_else(|| "shell".to_owned());
                let Some(folder) = text(&t["workingDirectory"])
                    .or_else(|| text(&p["directory"]))
                    .or_else(|| text(&agent["workingDirectory"]))
                    .or_else(|| dir.clone())
                else {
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
                let Some(pid) = p.get("id").and_then(id) else {
                    continue;
                };
                terminals.push(pid.clone());
                let launcher_none = launcher.is_none();
                old.agents.push(Terminal {
                    id: pid,
                    name,
                    project: wname.clone(),
                    launcher,
                    folder,
                    branch: branch(&p["gitBranch"]).or_else(|| ws_branch.clone()),
                    session: text(&agent["sessionId"]),
                    unrecorded: launcher_none && t["wasAgentRunning"].as_bool() == Some(true),
                });
            }
            // A workspace with no directory has nowhere to be: its terminals are loose.
            let Some(path) = dir else {
                for a in old.agents.iter_mut().filter(|a| terminals.contains(&a.id)) {
                    a.project = String::new();
                }
                continue;
            };
            let tab = layout.as_ref().and_then(|l| {
                let (mut panes, mut ways) = (Vec::new(), Vec::new());
                l.leaves(&mut panes, &mut ways);
                let panes: Vec<String> = panes.into_iter().flatten().collect();
                let one_way = ways
                    .first()
                    .filter(|w| ways.iter().all(|x| x == *w))
                    .copied();
                match one_way {
                    Some(split)
                        if (2..=3).contains(&panes.len())
                            && panes.iter().all(|p| terminals.contains(p)) =>
                    {
                        Some(Group { split, panes })
                    }
                    _ => None,
                }
            });
            old.projects.push(Workspace {
                name: wname,
                path,
                group,
                layout,
                tab,
            });
        }
    }
    Ok(out)
}

/// What a run found and did: `--json` prints it as it is. The old ADE's import's keys (decision 0159), and more.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Outcome {
    /// `cmux`.
    pub source: &'static str,
    /// `found`, `none`, `os`, `unreadable` or `format`.
    pub state: &'static str,
    /// What is wrong and what to do, when `state` is not `found`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Whether the file is there and read.
    pub found: bool,
    /// Where it was looked for.
    pub file: Option<PathBuf>,
    /// The file's `version`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    /// When cmux saved it (RFC 3339).
    #[serde(rename = "savedAt", skip_serializing_if = "Option::is_none")]
    pub saved_at: Option<String>,
    /// The same, in seconds since 1970.
    #[serde(rename = "savedSecs", skip_serializing_if = "Option::is_none")]
    pub saved_secs: Option<u64>,
    /// Workspaces.
    pub projects: usize,
    /// Terminals, those that stay behind included.
    pub agents: usize,
    /// The terminals that stay behind.
    pub skipped: Vec<Skipped>,
    /// What came over (with `--check`: what would) into `[[projects]]` and `[[agents]]`.
    pub imported: Imported,
    /// `[migration] cmux` after the run.
    pub migration: Option<OldAde>,
    /// Every row, as read: the desktop plans its folders and sessions from it.
    pub old: Old,
    /// What stays behind.
    pub behind: Behind,
}

/// One run against cmux's file `file` (`Err`: why there is none) and the config file `config`.
///
/// # Errors
///
/// For an import, the file's problem, with the fix; for every mode, the config's.
pub fn run(
    file: Result<PathBuf, (Problem, Option<PathBuf>)>,
    config: &Path,
    mode: Mode,
) -> Result<Outcome, Report> {
    let (path, read) = match file {
        Ok(p) => {
            let r = read(&p);
            (Some(p), r)
        }
        Err((problem, p)) => (p, Err(problem)),
    };
    if mode == Mode::Import
        && let Err(problem) = &read
    {
        return Err(problem.report(path.as_deref()));
    }
    let fix = |e: ade::AdeError| {
        Report::failure(e.to_string()).step(
            "fix or free that file, then run the import again",
            "orrery ade import --source cmux",
        )
    };
    let (state, problem, r) = match read {
        Ok(r) => ("found", None, r),
        Err(p) => (
            p.state(),
            Some(p.report(path.as_deref()).render().trim_end().to_owned()),
            Read::default(),
        ),
    };
    // The terminal ADE's lists: a project per workspace, an agent per terminal running one.
    let projects: Vec<Project> = r
        .old
        .projects
        .iter()
        .map(|w| Project {
            name: w.name.clone(),
            path: w.path.clone(),
        })
        .collect();
    let agents: Vec<SavedAgent> = r
        .old
        .agents
        .iter()
        .filter_map(|t| {
            Some(SavedAgent {
                name: t.name.clone(),
                project: Some(t.project.clone()).filter(|p| !p.is_empty()),
                launcher: t.launcher.clone()?,
                folder: t.folder.clone(),
                branch: t.branch.clone(),
                session: t.session.clone(),
            })
        })
        .collect();
    let (added, migration) = match mode {
        Mode::Check => {
            let existing = ade::AdeConfig::read(config).map_err(fix)?;
            (
                ade::merge(&existing, &projects, &agents),
                existing.migration.cmux,
            )
        }
        Mode::Import => {
            let added = ade::import(config, &projects, &agents, None).map_err(fix)?;
            ade::set_migration_of(config, "cmux", OldAde::Imported).map_err(fix)?;
            (added, Some(OldAde::Imported))
        }
        Mode::Skip => {
            ade::set_migration_of(config, "cmux", OldAde::Skipped).map_err(fix)?;
            (ade::Additions::default(), Some(OldAde::Skipped))
        }
    };
    Ok(Outcome {
        source: "cmux",
        state,
        problem,
        found: state == "found",
        file: path,
        version: (r.version > 0).then_some(r.version),
        saved_at: r.saved.map(super::install::rfc3339),
        saved_secs: r.saved,
        projects: r.old.projects.len(),
        agents: r.old.agents.len() + r.old.skipped.len(),
        skipped: r.old.skipped.clone(),
        imported: Imported {
            projects: added.projects.len(),
            agents: added.agents.len(),
        },
        migration,
        old: r.old,
        behind: r.behind,
    })
}

/// Where to read: `from`, else the newest session file in cmux's folder on macOS.
///
/// # Errors
///
/// [`Problem::Os`] off macOS, [`Problem::None`] when there is no file, each with where it looked.
pub fn locate(
    from: Option<&Path>,
    os: &str,
    env: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, (Problem, Option<PathBuf>)> {
    if let Some(f) = from {
        return Ok(f.to_path_buf());
    }
    if os != "macos" {
        return Err((Problem::Os, None));
    }
    let dir = data_dir(&env);
    dir.as_deref().and_then(newest).ok_or((Problem::None, dir))
}

/// Run `orrery ade import --source cmux`.
pub fn dispatch(cli: &Cli, from: Option<&Path>, check: bool, skip: bool) -> ! {
    let mode = match (check, skip) {
        (true, _) => Mode::Check,
        (_, true) => Mode::Skip,
        _ => Mode::Import,
    };
    let file = locate(from, std::env::consts::OS, |k| std::env::var_os(k));
    let config = super::machine::user_file();
    let out = run(file, &config, mode).unwrap_or_else(|r| fail_with(Exit::Usage, &r));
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
    if mode == Mode::Skip {
        println!(
            "{} Orrery will not ask about cmux again",
            style::good("recorded the no:")
        );
        println!("{}", style::quiet(&format!("in {}", config.display())));
        return;
    }
    if let Some(p) = &out.problem {
        println!("{p}");
        return;
    }
    let from = out
        .file
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let saved = out
        .saved_at
        .as_deref()
        .map(|s| format!(", saved {s}"))
        .unwrap_or_default();
    println!(
        "{} {} and {} {}",
        style::quiet("found"),
        n(out.projects, "workspace"),
        n(out.agents, "terminal"),
        style::quiet(&format!("in {from}{saved}"))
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
    let b = &out.behind;
    if b.browsers + b.previews > 0 {
        let sites = if b.hosts.is_empty() {
            String::new()
        } else {
            format!(" ({})", b.hosts.join(", "))
        };
        println!(
            "  {} {}{sites} and {}",
            style::quiet("stays behind:"),
            n(b.browsers, "browser tab"),
            n(b.previews, "preview")
        );
    }
    let next = if mode == Mode::Check {
        Report::success("nothing changed")
            .step("bring them over", "orrery ade import --source cmux")
    } else {
        println!("{}", style::quiet(&format!("in {}", config.display())));
        Report::success("open them in the desktop's sidebar")
            .step("or the terminal ADE", "orrery --ade")
    };
    println!("{}", next.render().trim_end());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture at `name` with `$DIR` made `dir` (forward slashes: JSON-safe).
    fn fixture(name: &str, dir: &Path) -> PathBuf {
        let raw = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/cmux")
                .join(name),
        )
        .unwrap();
        let d = dir.display().to_string().replace('\\', "/");
        for sub in ["shop", "shop/wt", "infra", "docs"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let out = dir.join(name);
        std::fs::write(&out, raw.replace("$DIR", &d)).unwrap();
        out
    }

    fn ok(r: Result<Outcome, Report>) -> Outcome {
        r.unwrap_or_else(|e| panic!("{}", e.render()))
    }

    #[test]
    fn dates_read_both_ways() {
        assert_eq!(date(&serde_json::json!(0)), Some(978_307_200));
        assert_eq!(
            date(&serde_json::json!("2001-01-01T00:00:00Z")),
            Some(978_307_200)
        );
        assert_eq!(
            date(&serde_json::json!("2026-12-08T10:00:00.123+01:00")),
            Some(1_796_724_000 - 3600)
        );
        assert_eq!(
            super::super::install::rfc3339(1_796_724_000),
            "2026-12-08T10:00:00Z"
        );
        assert_eq!(date(&serde_json::json!("yesterday")), None);
        assert_eq!(
            host("https://user@github.com:443/a?b"),
            Some("github.com:443".to_owned())
        );
    }

    #[test]
    fn the_file_becomes_workspaces_terminals_and_what_stays_behind() {
        let dir = tempfile::tempdir().unwrap();
        let f = fixture("session-com.cmuxterm.app.json", dir.path());
        let r = read(&f).unwrap();
        let names: Vec<_> = r.old.projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["payments", "shop", "shop-2"],
            "title, else process title; unique"
        );
        assert_eq!(r.old.projects[0].group.as_deref(), Some("work"));
        assert_eq!(
            r.old.projects[0].tab,
            Some(Group {
                split: "row",
                panes: vec!["p1".to_owned(), "p2".to_owned()]
            })
        );
        assert_eq!(r.old.projects[1].tab, None, "a pane of a browser: no group");
        let t = &r.old.agents;
        assert_eq!(
            t.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            ["api", "codex", "shell", "claude"]
        );
        assert_eq!(
            (t[0].launcher.as_deref(), t[0].session.as_deref()),
            (Some("claude"), Some("c-1"))
        );
        assert_eq!(
            (t[1].launcher.as_deref(), t[1].session.as_deref()),
            (Some("codex"), None),
            "an agent with no conversation"
        );
        assert_eq!(t[2].launcher, None, "no agent: a shell");
        assert!(
            t[2].unrecorded && !t[0].unrecorded,
            "cmux saw an agent there and kept no record"
        );
        assert_eq!(t[0].project, "payments");
        assert_eq!(t[3].project, "shop-2");
        assert_eq!(t[0].branch.as_deref(), Some("feat/retry"));
        assert_eq!(r.old.skipped.len(), 1);
        assert!(r.old.skipped[0].why.contains("is gone"));
        assert_eq!(
            r.behind,
            Behind {
                browsers: 1,
                hosts: vec!["github.com".to_owned()],
                previews: 1,
                names: vec!["README".to_owned()]
            }
        );
        assert_eq!(r.saved, Some(1_796_724_000));
        assert_eq!(r.version, 1);
    }

    #[test]
    fn problems_are_results_and_an_import_refuses_them() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config-ade.toml");
        let check = |file| ok(run(file, &config, Mode::Check));
        let v2 = fixture("version-2.json", dir.path());
        let out = check(Ok(v2.clone()));
        assert_eq!((out.state, out.found, out.version), ("format", false, None));
        assert!(
            out.problem
                .as_deref()
                .unwrap()
                .contains("newer format (version 2): update Orrery")
        );
        let bad = fixture("garbage.json", dir.path());
        assert_eq!(check(Ok(bad.clone())).state, "unreadable");
        assert_eq!(check(locate(None, "windows", |_| None)).state, "os");
        let home = dir.path().join("home");
        let env = |k: &str| (k == "HOME").then(|| home.clone().into_os_string());
        assert_eq!(check(locate(None, "macos", env)).state, "none");
        let err = run(Ok(v2), &config, Mode::Import).err().unwrap().render();
        assert!(err.contains("version 2") && err.contains("update"), "{err}");
        assert!(
            run(Ok(bad), &config, Mode::Import)
                .err()
                .unwrap()
                .render()
                .contains("--from")
        );
        assert!(!config.exists(), "nothing written");
        let out = ok(run(locate(None, "windows", |_| None), &config, Mode::Skip));
        assert_eq!(out.migration, Some(OldAde::Skipped));
        assert_eq!(
            ade::AdeConfig::read(&config).unwrap().migration.cmux,
            Some(OldAde::Skipped)
        );
    }

    #[test]
    fn the_newest_session_file_is_read_and_backups_are_not() {
        let dir = tempfile::tempdir().unwrap();
        let cmux = dir.path().join("Library/Application Support/cmux");
        std::fs::create_dir_all(&cmux).unwrap();
        for n in [
            "session-com.cmuxterm.app.nightly.json",
            "session-com.cmuxterm.app-previous.json",
            "session-com.cmuxterm.app.schema-v1.json",
        ] {
            std::fs::write(cmux.join(n), "{}").unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(cmux.join("session-com.cmuxterm.app-previous.json"), "{}").unwrap();
        let home = dir.path().to_path_buf();
        let got = locate(None, "macos", |k| {
            (k == "HOME").then(|| home.clone().into_os_string())
        })
        .unwrap();
        assert!(
            got.ends_with("session-com.cmuxterm.app.nightly.json"),
            "{}",
            got.display()
        );
    }

    #[test]
    fn import_check_and_a_second_run() {
        let dir = tempfile::tempdir().unwrap();
        let f = fixture("session-com.cmuxterm.app.json", dir.path());
        let config = dir.path().join("config-ade.toml");
        let check = ok(run(Ok(f.clone()), &config, Mode::Check));
        assert_eq!((check.projects, check.agents, check.state), (3, 5, "found"));
        assert_eq!(check.saved_at.as_deref(), Some("2026-12-08T10:00:00Z"));
        assert!(!config.exists(), "--check writes nothing");
        let out = ok(run(Ok(f.clone()), &config, Mode::Import));
        assert_eq!(out.migration, Some(OldAde::Imported));
        let c = ade::AdeConfig::read(&config).unwrap();
        assert_eq!(c.migration.cmux, Some(OldAde::Imported));
        assert_eq!(c.migration.old_ade, None, "the old ADE's answer is its own");
        assert_eq!(c.projects.len(), 3);
        assert!(
            c.agents.iter().all(|a| a.launcher != "shell"),
            "a shell is not a terminal ADE agent"
        );
        let again = ok(run(Ok(f), &config, Mode::Import));
        assert_eq!(
            again.imported,
            Imported::default(),
            "a second run adds nothing"
        );
    }
}
