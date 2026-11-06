//! Orrery's default top, behind the seam an override uses (decisions 0115 to
//! 0118): the base prompt, the environment, instruction files, one line per
//! searchable tool group and the skill index, and what it adds to the log.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use async_trait::async_trait;
use orrery_kernel::{Kernel, Note, Section, TopAsk, TopBuilder, TopReason};
use serde_json::Value;

use crate::core_tools::TurnBoundary;
use crate::skills::SkillBook;

/// The base prompt with nothing configured (decision 0116 §4). Kept short: it
/// is sent on every call, and it has to earn its length.
pub const DEFAULT_BASE_PROMPT: &str = "You are Orrery, a coding agent working in a person's project.

- Read before you change: look at the code a change touches and follow what is there.
- Make the change that was asked for and no more. Ask only when you cannot go on without an answer.
- Use your tools rather than guessing. A tool or skill listed here that is not loaded yet is one `tools.search` or `skill.load` away.
- Say what you did and what you did not. Report a failure as it is, with its output.";

/// What the layers say about the top.
#[derive(Clone, Debug, Default)]
pub struct TopSettings {
    /// Where the session started; `None` is the workspace root.
    pub cwd: Option<PathBuf>,
    /// `~/.orrery`.
    pub user_dir: Option<PathBuf>,
    /// Whether the project's own text may load (decision 0115 §2.3).
    pub trusted: bool,
    /// `instructions.files`: which file counts in a folder, first found wins.
    /// Empty reads none.
    pub files: Vec<String>,
    /// `instructions.share`: their part of the window.
    pub share: f64,
    /// `systemPromptAppend`.
    pub append: Option<String>,
    /// Say where the session runs, in the top, and today's date, in the log.
    pub environment: bool,
}

/// The default names of a folder's instruction file (decision 0116 §2).
#[must_use]
pub fn default_instruction_files() -> Vec<String> {
    vec!["AGENTS.md".to_owned(), "CLAUDE.md".to_owned()]
}

/// How much of the window instruction files may take, with nothing configured.
pub const DEFAULT_INSTRUCTIONS_SHARE: f64 = 0.10;

/// One searchable group's line in the top (decision 0118 §2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupLine {
    /// The extension or server.
    pub id: String,
    /// How many tools it has.
    pub tools: usize,
    /// Its listing description.
    pub description: Option<String>,
}

/// The default [`TopBuilder`].
pub struct DefaultTop {
    root: PathBuf,
    settings: TopSettings,
    skills: Arc<SkillBook>,
    boundary: Option<Arc<TurnBoundary>>,
    descriptions: std::collections::BTreeMap<String, String>,
    kernel: std::sync::OnceLock<Weak<Kernel>>,
    /// The instruction files in the top now: not appended again.
    in_top: parking_lot::Mutex<HashSet<PathBuf>>,
}

impl DefaultTop {
    /// Over a project at `root`.
    #[must_use]
    pub fn new(
        root: PathBuf,
        settings: TopSettings,
        skills: Arc<SkillBook>,
        boundary: Option<Arc<TurnBoundary>>,
        descriptions: std::collections::BTreeMap<String, String>,
    ) -> Self {
        Self {
            root,
            settings,
            skills,
            boundary,
            descriptions,
            kernel: std::sync::OnceLock::new(),
            in_top: parking_lot::Mutex::default(),
        }
    }

    /// The kernel it asks for the window and the visible tools.
    pub fn attach(&self, kernel: &Arc<Kernel>) {
        let _ = self.kernel.set(Arc::downgrade(kernel));
    }

    fn kernel(&self) -> Option<Arc<Kernel>> {
        self.kernel.get().and_then(Weak::upgrade)
    }

    fn cwd(&self) -> &Path {
        self.settings.cwd.as_deref().unwrap_or(&self.root)
    }

    /// The first file of `instructions.files` in `dir`.
    fn file_in(&self, dir: &Path) -> Option<PathBuf> {
        instruction_file(dir, &self.settings.files)
    }

    /// Each folder from the root down to `to`, root first. Nothing above the
    /// root, and nothing at all for a path outside it.
    fn folders_down_to(&self, to: &Path) -> Vec<PathBuf> {
        folders_down_to(&self.root, to)
    }

    /// The instruction files in force, farthest first, as `(path, text)`. A
    /// file that will not read is skipped and said in the log.
    fn instruction_files(&self) -> Vec<(PathBuf, String)> {
        if self.settings.files.is_empty() {
            return Vec::new();
        }
        let mut paths: Vec<PathBuf> = self
            .settings
            .user_dir
            .iter()
            .filter_map(|dir| self.file_in(dir))
            .collect();
        if self.settings.trusted {
            paths.extend(
                self.folders_down_to(self.cwd())
                    .iter()
                    .filter_map(|dir| self.file_in(dir)),
            );
        }
        paths
            .into_iter()
            .filter_map(|path| match std::fs::read_to_string(&path) {
                Ok(text) if !text.trim().is_empty() => Some((path, text)),
                Ok(_) => None,
                Err(e) => {
                    tracing::warn!(
                        target: "orrery.harness.context",
                        path = %path.display(),
                        error = %e,
                        "an instruction file could not be read, so this session does not carry it"
                    );
                    // Its heading is what the model and `/context` read, so the
                    // heading says so (decision 0116, edge cases).
                    Some((
                        PathBuf::from(format!("{} (could not be read)", path.display())),
                        format!("[{e}. Say so if the task depends on this file.]"),
                    ))
                }
            })
            .collect()
    }

    /// The `instructions` section: within `instructions.share` of the window,
    /// the closest files kept and the farthest cut, and the cut says so.
    fn instructions(&self, window: u64) -> Option<String> {
        let files = self.instruction_files();
        *self.in_top.lock() = files.iter().map(|(p, _)| p.clone()).collect();
        if files.is_empty() {
            return None;
        }
        let mut room = (window as f64 * self.settings.share * 4.0) as usize;
        // Closest first, so what the cut takes is the farthest.
        let mut kept: Vec<String> = Vec::new();
        for (path, text) in files.iter().rev() {
            let head = format!("Instructions from {}:\n", path.display());
            let need = head.len() + text.len();
            if need <= room {
                room -= need;
                kept.push(format!("{head}{}", text.trim_end()));
            } else if room > head.len() + 200 {
                let cut: String = text.chars().take(room - head.len() - 80).collect();
                kept.push(format!(
                    "{head}{cut}\n[cut: {} is longer than `instructions.share` leaves room for. Read the rest of it with your tools.]",
                    path.display()
                ));
                room = 0;
            } else {
                kept.push(format!(
                    "[left out: {} does not fit `instructions.share`. Read it with your tools if the task needs it.]",
                    path.display()
                ));
            }
        }
        kept.reverse();
        Some(kept.join("\n\n"))
    }

    /// Where this session runs: holds for the session (decision 0116 §4).
    fn environment(&self) -> String {
        let shell = ["SHELL", "COMSPEC"]
            .iter()
            .find_map(|v| std::env::var(v).ok())
            .map_or_else(
                || "sh".to_owned(),
                |s| {
                    Path::new(&s)
                        .file_name()
                        .map_or(s.clone(), |n| n.to_string_lossy().into_owned())
                },
            );
        let repository = self.root.join(".git").exists();
        let mut out = format!(
            "Working folder: {}\nOperating system: {}\nShell: {shell}\nGit repository: {}",
            self.cwd().display(),
            <orrery_platform::Os as orrery_platform::Target>::NAME,
            if repository { "yes" } else { "no" },
        );
        if self.cwd() != self.root {
            out.push_str(&format!("\nProject root: {}", self.root.display()));
        }
        out
    }

    /// One line per searchable group, from what the offer put behind the search.
    fn groups(&self, ask: &TopAsk) -> Option<String> {
        let searchable = self.boundary.as_ref()?.searchable(&ask.agent);
        let mut groups: std::collections::BTreeMap<String, usize> = Default::default();
        for tool in &searchable {
            *groups.entry(tool.ext.to_string()).or_default() += 1;
        }
        if groups.is_empty() {
            return None;
        }
        let lines: Vec<String> = groups
            .iter()
            .map(|(id, tools)| {
                let plural = if *tools == 1 { "tool" } else { "tools" };
                match self.descriptions.get(id) {
                    Some(d) => format!("- {id}: {tools} {plural}. {d}"),
                    None => format!("- {id}: {tools} {plural}."),
                }
            })
            .collect();
        Some(format!(
            "# Tools to search for\nThese are not loaded. Call `tools.search` with what you need, and what it finds stays callable.\n{}",
            lines.join("\n")
        ))
    }
}

#[async_trait]
impl TopBuilder for DefaultTop {
    async fn top(&self, ask: &TopAsk) -> Option<Vec<Section>> {
        // The offer is settled first, so the lines say what it decided: at the
        // start and at each checkpoint, so it leaves the cache alone between.
        if matches!(ask.reason, TopReason::Start | TopReason::Checkpoint)
            && let Some(boundary) = &self.boundary
        {
            boundary.settle_offer(&ask.scope).await;
        }
        let window = self.kernel().map_or(0, |k| k.window_tokens());
        let mut out = Vec::new();
        let mut rest = ask.sections.iter();
        if let Some(base) = ask.sections.iter().find(|s| s.name == "base") {
            out.push(base.clone());
        }
        if let Some(append) = self
            .settings
            .append
            .as_deref()
            .filter(|a| !a.trim().is_empty())
        {
            out.push(Section::new("append", append));
        }
        if self.settings.environment {
            out.push(Section::new("environment", self.environment()));
        }
        if let Some(text) = self.instructions(window) {
            out.push(Section::new("instructions", text));
        }
        // The agent's own prompt comes after what every agent shares.
        out.extend(
            rest.by_ref()
                .filter(|s| s.name != "base" && s.name != "skills")
                .cloned(),
        );
        if let Some(lines) = self.groups(ask) {
            out.push(Section::new("tool-groups", lines));
        }
        let index = self.skills.index(&ask.agent, window);
        let given = ask.sections.iter().find(|s| s.name == "skills");
        match (index, given) {
            (Some(index), Some(given)) => {
                out.push(Section::new("skills", format!("{index}\n\n{}", given.text)))
            }
            (Some(index), None) => out.push(Section::new("skills", index)),
            (None, Some(given)) => out.push(given.clone()),
            (None, None) => {}
        }
        Some(out)
    }

    fn turn_notes(&self, agent: &str, _loaded: &HashSet<String>) -> Vec<Note> {
        let mut notes: Vec<Note> = self
            .skills
            .take_queued(agent)
            .into_iter()
            .map(|(label, text)| Note { label, text })
            .collect();
        if self.settings.environment {
            let today = today();
            notes.push(Note {
                label: format!("date:{today}"),
                text: format!("Today's date is {today}."),
            });
        }
        notes
    }

    fn tool_notes(
        &self,
        _agent: &str,
        tool: &str,
        input: &Value,
        loaded: &HashSet<String>,
    ) -> Vec<Note> {
        if !self.settings.trusted || self.settings.files.is_empty() {
            return Vec::new();
        }
        if !matches!(tool, "builtin.read" | "builtin.write" | "builtin.edit") {
            return Vec::new();
        }
        let Some(path) = input.get("path").and_then(Value::as_str) else {
            return Vec::new();
        };
        let path = Path::new(path);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.cwd().join(path)
        };
        let Some(dir) = path.parent() else {
            return Vec::new();
        };
        let in_top = self.in_top.lock().clone();
        self.folders_down_to(dir)
            .iter()
            .filter_map(|folder| self.file_in(folder))
            .filter(|file| !in_top.contains(file) && !loaded.contains(&file.display().to_string()))
            .filter_map(|file| {
                let text = std::fs::read_to_string(&file).ok()?;
                let label = file.display().to_string();
                Some(Note {
                    text: format!("Instructions from {label}:\n{}", text.trim_end()),
                    label,
                })
            })
            .collect()
    }

    fn seeded(
        &self,
        agent: &str,
        rows: &[orrery_session::TurnRow],
        mark: Option<orrery_proto::Seq>,
    ) {
        use orrery_session::TurnKind;
        let mut skills = Vec::new();
        // Replayed the way they happened: each checkpoint keeps what was used.
        let mut found: Vec<String> = Vec::new();
        let mut kept: Vec<String> = Vec::new();
        let mut used = HashSet::new();
        for row in rows {
            if matches!(row.kind, TurnKind::Summary { .. }) {
                kept.append(&mut found);
                kept.retain(|name| used.contains(name));
                used.clear();
                continue;
            }
            // A person's `/skill:` is a load like the model's.
            if let TurnKind::Instruction { label, .. } = &row.kind
                && let Some(skill) = label.strip_prefix("skill:")
                && mark.is_none_or(|m| row.seq > m)
            {
                skills.push(skill.to_owned());
            }
            let TurnKind::ToolResult { r#ref, outcome, .. } = &row.kind else {
                continue;
            };
            used.insert(r#ref.to_string());
            let orrery_proto::Outcome::Ok {
                value: Some(value), ..
            } = outcome
            else {
                continue;
            };
            match r#ref.to_string().as_str() {
                "skill.load" if mark.is_none_or(|m| row.seq > m) => {
                    if let Some(skill) = value.get("skill").and_then(Value::as_str) {
                        skills.push(skill.to_owned());
                    }
                }
                "tools.search" => found.extend(
                    value
                        .get("tools")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|t| t.get("name").and_then(Value::as_str))
                        .map(str::to_owned),
                ),
                _ => {}
            }
        }
        self.skills.seed(agent, skills);
        if let Some(boundary) = &self.boundary {
            boundary.seed_found(agent, &found);
            boundary.seed_kept(agent, &kept);
        }
    }

    fn after_checkpoint(&self, agent: &str, used: &[(String, Value)]) -> Option<String> {
        let mut read = Vec::new();
        let mut changed = Vec::new();
        let mut used_tools = HashSet::new();
        for (name, input) in used {
            used_tools.insert(name.clone());
            let path = input.get("path").and_then(Value::as_str);
            match (name.as_str(), path) {
                ("builtin.read", Some(p)) if !read.iter().any(|x| x == p) => {
                    read.push(p.to_owned());
                }
                ("builtin.write" | "builtin.edit", Some(p)) if !changed.iter().any(|x| x == p) => {
                    changed.push(p.to_owned());
                }
                _ => {}
            }
        }
        if let Some(boundary) = &self.boundary {
            boundary.checkpoint(agent, &used_tools);
        }
        let mut out = Vec::new();
        if !read.is_empty() {
            out.push(format!("Files read:\n- {}", read.join("\n- ")));
        }
        if !changed.is_empty() {
            out.push(format!("Files changed:\n- {}", changed.join("\n- ")));
        }
        if let Some(skills) = self.skills.after_checkpoint(agent) {
            out.push(skills);
        }
        (!out.is_empty()).then(|| out.join("\n\n"))
    }
}

/// Today, as `YYYY-MM-DD`, in UTC.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, m, d) = civil((secs / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970 as a calendar date.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// A folder's instruction file: the first of `files` it holds. With
/// [`folders_down_to`], the one discovery pass, for the top and the trust
/// question alike (decision 0116).
#[must_use]
pub fn instruction_file(dir: &Path, files: &[String]) -> Option<PathBuf> {
    files
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

/// Each folder from `root` down to `to`, root first. Nothing above the root,
/// and nothing at all for a path outside it.
#[must_use]
pub fn folders_down_to(root: &Path, to: &Path) -> Vec<PathBuf> {
    // `..` must not walk out of the root by way of a path that starts in it.
    let mut clean = PathBuf::new();
    for part in to.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                clean.pop();
            }
            other => clean.push(other),
        }
    }
    let Ok(rest) = clean.strip_prefix(root) else {
        return Vec::new();
    };
    let mut out = vec![root.to_path_buf()];
    let mut at = root.to_path_buf();
    for part in rest.components() {
        at.push(part);
        out.push(at.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Arc<SkillBook> {
        Arc::new(SkillBook::new(Vec::new(), 0.01))
    }

    fn top(root: &Path, settings: TopSettings) -> DefaultTop {
        DefaultTop::new(
            root.to_path_buf(),
            settings,
            book(),
            None,
            Default::default(),
        )
    }

    fn settings(cwd: Option<PathBuf>) -> TopSettings {
        TopSettings {
            cwd,
            user_dir: None,
            trusted: true,
            files: default_instruction_files(),
            share: 0.10,
            append: None,
            environment: false,
        }
    }

    #[test]
    fn a_folder_counts_its_first_file_and_nothing_above_the_root_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let deep = root.join("a/b");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(dir.path().join("AGENTS.md"), "above the root").unwrap();
        std::fs::write(root.join("AGENTS.md"), "from the root").unwrap();
        std::fs::write(root.join("CLAUDE.md"), "not this one").unwrap();
        std::fs::write(root.join("a/CLAUDE.md"), "from a").unwrap();
        std::fs::write(deep.join("AGENTS.md"), "from b").unwrap();

        let text = top(&root, settings(Some(deep)))
            .instructions(100_000)
            .unwrap();
        assert!(!text.contains("above the root"), "{text}");
        assert!(!text.contains("not this one"), "{text}");
        let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s} in {text}"));
        assert!(at("from the root") < at("from a") && at("from a") < at("from b"));
    }

    #[test]
    fn an_untrusted_project_is_not_read_but_the_users_file_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let user = dir.path().join("home");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(root.join("AGENTS.md"), "the project's").unwrap();
        std::fs::write(user.join("AGENTS.md"), "the person's").unwrap();

        let text = top(
            &root,
            TopSettings {
                user_dir: Some(user),
                trusted: false,
                ..settings(None)
            },
        )
        .instructions(100_000)
        .unwrap();
        assert!(text.contains("the person's"));
        assert!(!text.contains("the project's"));
    }

    #[test]
    fn past_the_share_the_closest_stays_and_the_cut_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let deep = root.join("a");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(root.join("AGENTS.md"), "far ".repeat(5_000)).unwrap();
        std::fs::write(deep.join("AGENTS.md"), "near").unwrap();

        let text = top(&root, settings(Some(deep)))
            .instructions(10_000)
            .unwrap();
        assert!(text.contains("near"));
        assert!(text.contains("instructions.share"), "{text}");
        assert!(text.len() < 5_000, "{}", text.len());
    }

    #[test]
    fn no_file_adds_nothing_and_an_empty_list_reads_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(top(dir.path(), settings(None)).instructions(100_000), None);
        std::fs::write(dir.path().join("AGENTS.md"), "x").unwrap();
        let none = top(
            dir.path(),
            TopSettings {
                files: Vec::new(),
                ..settings(None)
            },
        );
        assert_eq!(none.instructions(100_000), None);
    }

    /// Bytes that are not UTF-8 will not read as text, on every OS.
    #[test]
    fn an_unreadable_file_is_skipped_and_named() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let deep = root.join("a");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(root.join("AGENTS.md"), [0xff, 0xfe, 0xff]).unwrap();
        std::fs::write(deep.join("AGENTS.md"), "from a").unwrap();

        let text = top(&root, settings(Some(deep)))
            .instructions(100_000)
            .unwrap();
        let heading = format!(
            "Instructions from {} (could not be read):",
            root.join("AGENTS.md").display()
        );
        assert!(text.lines().any(|l| l == heading), "{text}");
        assert!(text.contains("from a"), "the others still load: {text}");
    }

    #[test]
    fn a_folders_file_is_appended_once_when_a_file_tool_works_there() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("AGENTS.md"), "root").unwrap();
        std::fs::write(root.join("src/AGENTS.md"), "src rules").unwrap();
        let t = top(&root, settings(None));
        t.instructions(100_000);

        let input = serde_json::json!({ "path": "src/a.rs" });
        let notes = t.tool_notes("main", "builtin.read", &input, &HashSet::new());
        assert_eq!(
            notes.len(),
            1,
            "the root's is already in the top: {notes:?}"
        );
        assert!(notes[0].text.contains("src rules"));

        let loaded: HashSet<String> = [notes[0].label.clone()].into();
        assert!(
            t.tool_notes("main", "builtin.read", &input, &loaded)
                .is_empty()
        );
        assert!(
            t.tool_notes("main", "builtin.bash", &input, &HashSet::new())
                .is_empty(),
            "only the file tools"
        );
    }

    #[test]
    fn a_path_outside_the_root_loads_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let other = dir.path().join("other");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("AGENTS.md"), "elsewhere").unwrap();
        let input = serde_json::json!({ "path": other.join("a.rs").display().to_string() });
        assert!(
            top(&root, settings(None))
                .tool_notes("main", "builtin.read", &input, &HashSet::new())
                .is_empty()
        );
    }

    #[test]
    fn dots_in_a_path_cannot_leave_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(dir.path().join("AGENTS.md"), "above the root").unwrap();
        std::fs::write(root.join("src/AGENTS.md"), "the src rules").unwrap();
        let t = top(&root, settings(None));
        let notes = |path: String| {
            t.tool_notes(
                "main",
                "builtin.read",
                &serde_json::json!({ "path": path }),
                &HashSet::new(),
            )
        };
        let above = root.join("../a.rs").display().to_string();
        assert!(notes(above).is_empty(), "above the root");
        let inside = notes(root.join("src/../src/a.rs").display().to_string());
        assert!(inside.iter().any(|n| n.text.contains("the src rules")));
    }

    #[test]
    fn a_resume_replays_what_each_checkpoint_kept() {
        use orrery_session::{TurnKind, TurnRow};
        let at = |seq: u64, kind: TurnKind| TurnRow {
            id: orrery_proto::TurnId::new(),
            branch: orrery_proto::BranchId::new(),
            seq: orrery_proto::Seq(seq),
            kind,
            created_at: 0,
        };
        let result = |tool: &str, value: serde_json::Value| TurnKind::ToolResult {
            call: orrery_proto::CallId::new(),
            r#ref: tool.parse().unwrap(),
            outcome: orrery_proto::Outcome::Ok {
                value: Some(value),
                surface: None,
            },
        };
        let summary = |upto: u64| TurnKind::Summary {
            text: "s".into(),
            covers: (orrery_proto::Seq(1), orrery_proto::Seq(upto)),
            usage: orrery_proto::Usage::default(),
        };
        let search = serde_json::json!({ "tools": [{ "name": "mcp.notes.find" }, { "name": "mcp.notes.write" }] });
        let rows = [
            at(1, result("tools.search", search)),
            at(2, result("mcp.notes.find", serde_json::json!("hit"))),
            at(3, summary(2)),
        ];
        let core = Arc::new(orrery_tools::CoreTools::new());
        let gate = Arc::new(crate::core_tools::OfferGate::new(
            core.clone(),
            ["mcp.notes".to_owned()],
        ));
        let boundary = crate::core_tools::TurnBoundary::new(
            Some((gate, Arc::new(orrery_tools::DeclareAll))),
            false,
            None,
            std::time::Duration::from_secs(1),
        );
        let t = DefaultTop::new(
            PathBuf::from("/r"),
            settings(None),
            book(),
            Some(Arc::new(boundary)),
            std::collections::BTreeMap::new(),
        );
        crate::top::TopBuilder::seeded(&t, "main", &rows, Some(orrery_proto::Seq(2)));
        let kept = core.kept("main");
        assert!(
            kept.contains(&"mcp.notes.find".parse().unwrap()),
            "{kept:?}"
        );
        assert!(
            !kept.contains(&"mcp.notes.write".parse().unwrap()),
            "{kept:?}"
        );
    }

    #[test]
    fn a_persons_skill_is_queued_for_the_log_once_and_read_back_on_resume() {
        let t = top(Path::new("/r"), settings(None));
        t.skills.queue_for_log("main", "review", "the body".into());
        let notes = crate::top::TopBuilder::turn_notes(&t, "main", &HashSet::new());
        assert!(
            notes
                .iter()
                .any(|n| n.label == "skill:review" && n.text == "the body")
        );
        let again = crate::top::TopBuilder::turn_notes(&t, "main", &HashSet::new());
        assert!(!again.iter().any(|n| n.label.starts_with("skill:")));

        let row = orrery_session::TurnRow {
            id: orrery_proto::TurnId::new(),
            branch: orrery_proto::BranchId::new(),
            seq: orrery_proto::Seq(1),
            kind: orrery_session::TurnKind::Instruction {
                label: "skill:review".into(),
                text: "the body".into(),
            },
            created_at: 0,
        };
        crate::top::TopBuilder::seeded(&t, "main", &[row], None);
        assert_eq!(t.skills.loaded("main"), ["review".to_owned()]);
    }

    #[test]
    fn what_follows_a_summary_is_paths() {
        let t = top(Path::new("/r"), settings(None));
        let call = |name: &str, path: &str| (name.to_owned(), serde_json::json!({ "path": path }));
        let used = [
            call("builtin.read", "a.rs"),
            call("builtin.read", "a.rs"),
            call("builtin.edit", "b.rs"),
        ];
        let after = t.after_checkpoint("main", &used).unwrap();
        assert_eq!(after, "Files read:\n- a.rs\n\nFiles changed:\n- b.rs");
        assert_eq!(t.after_checkpoint("main", &[]), None);
    }

    #[test]
    fn the_date_is_a_real_date() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_763), (2026, 11, 6));
    }
}
