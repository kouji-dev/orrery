//! Skills as an index in the top and a load into the log (decision 0117).
//!
//! # What the model is given
//!
//! The top holds one line per skill: its name, its description and the path of
//! its `SKILL.md`. Core's `skill.load` answers the body and the folder's path,
//! and the answer stays in the log until a checkpoint. The `SKILL.md` format is
//! adopted unchanged (plan 13), so nothing here rewrites what an author wrote.
//!
//! A skill whose file has since been deleted or will not parse answers that it
//! is gone; one bad file is one skill missing, never a failed session.

use std::collections::HashMap;

use orrery_skills::SkillRef;
use orrery_tools::{LoadedSkill, SkillTools};

/// What a skill's body may take when it is attached again after a checkpoint,
/// each and in all (decision 0117 §5), in tokens.
pub const REATTACH_EACH: usize = 5_000;
/// See [`REATTACH_EACH`].
pub const REATTACH_ALL: usize = 25_000;

/// Whether a skill stays out of the index: `disable-model-invocation: true`.
fn hidden(skill: &SkillRef) -> bool {
    orrery_skills::parse::skill_file(&skill.path).is_ok_and(|doc| !doc.model_may_load())
}

/// How one skill stands, for `/skills` (decision 0117 §7).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SkillState {
    /// Its body is in the log.
    Loaded,
    /// In the index, with its description.
    InIndex,
    /// In the index by name: the budget took its description.
    NameOnly,
    /// `disable-model-invocation`: a person can load it, the model cannot.
    YouOnly,
    /// Its file was removed or will not read since it was found.
    Gone,
}

impl SkillState {
    /// The word a client shows.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            SkillState::Loaded => "loaded",
            SkillState::InIndex => "in the index",
            SkillState::NameOnly => "name only",
            SkillState::YouOnly => "you only",
            SkillState::Gone => "gone",
        }
    }
}

/// The skills in force and which each agent has loaded.
#[derive(Debug)]
pub struct SkillBook {
    skills: parking_lot::RwLock<Vec<SkillRef>>,
    /// `skills.indexShare`.
    share: f64,
    /// Per agent: loaded since the last checkpoint, in order.
    loaded: parking_lot::Mutex<HashMap<String, Vec<String>>>,
    /// Per agent: what a person's `/skill:` still has to put in the log, as
    /// `(label, text)`.
    pending: parking_lot::Mutex<HashMap<String, Vec<(String, String)>>>,
}

impl SkillBook {
    /// Over what discovery found, the index within `share` of the window.
    #[must_use]
    pub fn new(skills: Vec<SkillRef>, share: f64) -> Self {
        Self {
            skills: parking_lot::RwLock::new(skills),
            share,
            loaded: parking_lot::Mutex::default(),
            pending: parking_lot::Mutex::default(),
        }
    }

    /// Replace what discovery found: a skill added in a session.
    pub fn replace(&self, skills: Vec<SkillRef>) {
        *self.skills.write() = skills;
    }

    /// A person's `/skill:<name>`: the body goes in the log at the next turn, as
    /// a load does, and stays until the next checkpoint.
    pub fn queue_for_log(&self, agent: &str, skill: &str, text: String) {
        self.pending
            .lock()
            .entry(agent.to_owned())
            .or_default()
            .push((format!("skill:{skill}"), text));
    }

    /// What a person's `/skill:` queued, once.
    pub fn take_queued(&self, agent: &str) -> Vec<(String, String)> {
        self.pending.lock().remove(agent).unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn loaded(&self, agent: &str) -> Vec<String> {
        self.loaded.lock().get(agent).cloned().unwrap_or_default()
    }

    /// What a resumed branch had already loaded.
    pub fn seed(&self, agent: &str, names: Vec<String>) {
        self.loaded
            .lock()
            .entry(agent.to_owned())
            .or_default()
            .extend(names);
    }

    /// The skills `agent`'s scope lets it load, hidden ones out.
    fn offered(&self, agent: &str) -> Vec<SkillRef> {
        self.skills
            .read()
            .iter()
            .filter(|s| s.visible_to(agent) && !hidden(s))
            .cloned()
            .collect()
    }

    /// The lines of the index and how many kept their description, within the
    /// budget: past it, descriptions go first, from the last found, and the
    /// names stay.
    fn lines(&self, agent: &str, window: u64) -> (Vec<String>, usize) {
        let skills = self.offered(agent);
        let full = |s: &SkillRef| {
            format!(
                "- {}: {} ({})",
                s.name,
                s.description.lines().next().unwrap_or_default(),
                s.path.display()
            )
        };
        let bare = |s: &SkillRef| format!("- {} ({})", s.name, s.path.display());
        let room = (window as f64 * self.share * 4.0) as usize;
        let bare_size: usize = skills.iter().map(|s| bare(s).len() + 1).sum();
        let mut left = room.saturating_sub(bare_size);
        let mut with_description = 0;
        let lines = skills
            .iter()
            .map(|s| {
                let extra = full(s).len().saturating_sub(bare(s).len());
                if window == 0 || extra <= left {
                    left = left.saturating_sub(extra);
                    with_description += 1;
                    full(s)
                } else {
                    // Everything after the first that does not fit goes too:
                    // the earliest found keep theirs.
                    left = 0;
                    bare(s)
                }
            })
            .collect();
        (lines, with_description)
    }

    /// The `skills` section for `agent`, or `None` when it has none.
    #[must_use]
    pub fn index(&self, agent: &str, window: u64) -> Option<String> {
        let (lines, _) = self.lines(agent, window);
        if lines.is_empty() {
            return None;
        }
        Some(format!(
            "# Skills\nBefore you start, read this list. If a description fits the task, your first step is `skill.load` with that name, and then you follow what it says.\n{}",
            lines.join("\n")
        ))
    }

    /// Each skill and how it stands for `agent`.
    #[must_use]
    pub fn states(&self, agent: &str, window: u64) -> Vec<(SkillRef, SkillState)> {
        let loaded = self.loaded.lock().get(agent).cloned().unwrap_or_default();
        let offered = self.offered(agent);
        let (_, with_description) = self.lines(agent, window);
        self.skills
            .read()
            .iter()
            .filter(|s| s.visible_to(agent))
            .map(|s| {
                let state = if orrery_skills::parse::skill_file(&s.path).is_err() {
                    SkillState::Gone
                } else if loaded.contains(&s.name) {
                    SkillState::Loaded
                } else if hidden(s) {
                    SkillState::YouOnly
                } else if offered
                    .iter()
                    .position(|o| o.name == s.name)
                    .is_some_and(|i| i < with_description)
                {
                    SkillState::InIndex
                } else {
                    SkillState::NameOnly
                };
                (s.clone(), state)
            })
            .collect()
    }

    /// Load `name` for `agent`: a person's route too, which also reaches a
    /// hidden skill.
    ///
    /// # Errors
    ///
    /// The refusal, worded for whoever asked: out of scope, gone, unknown.
    pub fn load_for(&self, agent: &str, name: &str) -> Result<LoadedSkill, String> {
        let skill = self
            .skills
            .read()
            .iter()
            .find(|s| s.name == name)
            .cloned()
            .ok_or_else(|| {
                let known: Vec<String> = self
                    .offered(agent)
                    .into_iter()
                    .map(|s| s.name)
                    .take(20)
                    .collect();
                format!(
                    "there is no skill `{name}`; these exist: {}",
                    if known.is_empty() {
                        "none".to_owned()
                    } else {
                        known.join(", ")
                    }
                )
            })?;
        if !skill.visible_to(agent) {
            return Err(format!(
                "the skill `{name}` is for {}, and this agent is `{agent}`",
                skill.scope.join(", ")
            ));
        }
        let doc = orrery_skills::parse::skill_file(&skill.path).map_err(|e| {
            format!(
                "the skill `{name}` is gone or will not read: {e}. Carry on without it, and say so."
            )
        })?;
        let already = {
            let mut loaded = self.loaded.lock();
            let list = loaded.entry(agent.to_owned()).or_default();
            let already = list.iter().any(|n| n == name);
            if !already {
                list.push(name.to_owned());
            }
            already
        };
        Ok(LoadedSkill {
            name: doc.name,
            body: if already {
                None
            } else {
                Some(doc.body.trim().to_owned())
            },
            folder: skill
                .path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        })
    }

    /// The skills used since the last checkpoint, attached again and each cut
    /// to [`REATTACH_EACH`], [`REATTACH_ALL`] in all; the rest go back to the
    /// index. Ends the list.
    #[must_use]
    pub fn after_checkpoint(&self, agent: &str) -> Option<String> {
        let used = self.loaded.lock().remove(agent).unwrap_or_default();
        let mut left = REATTACH_ALL * 4;
        let mut out = Vec::new();
        let mut kept = Vec::new();
        for name in used {
            let Some(skill) = self.skills.read().iter().find(|s| s.name == name).cloned() else {
                continue;
            };
            let Ok(doc) = orrery_skills::parse::skill_file(&skill.path) else {
                continue;
            };
            let room = (REATTACH_EACH * 4).min(left);
            if room == 0 {
                break;
            }
            let body = doc.body.trim();
            let (text, cut) = if body.len() <= room {
                (body.to_owned(), false)
            } else {
                // By bytes, as `room` counts: a body of wide characters stays
                // within the cap too.
                let fits = body
                    .char_indices()
                    .take_while(|(at, c)| at + c.len_utf8() <= room)
                    .map(|(_, c)| c);
                (fits.collect::<String>(), true)
            };
            left = left.saturating_sub(text.len());
            let note = if cut {
                format!("\n[cut: the rest is in {}]", skill.path.display())
            } else {
                String::new()
            };
            out.push(format!(
                "Skill {name}, in use (its folder: {}):\n{text}{note}",
                skill
                    .path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ));
            kept.push(name);
        }
        if !kept.is_empty() {
            self.loaded.lock().insert(agent.to_owned(), kept);
        }
        (!out.is_empty()).then(|| out.join("\n\n"))
    }
}

impl SkillTools for SkillBook {
    fn any(&self, agent: &str) -> bool {
        !self.offered(agent).is_empty()
    }

    /// The model's route: `load_for` is a person's too, so a hidden skill is
    /// refused here and nowhere else.
    fn load(&self, agent: &str, name: &str) -> Result<LoadedSkill, String> {
        if self
            .skills
            .read()
            .iter()
            .any(|s| s.name == name && hidden(s))
        {
            return Err(format!(
                "the skill `{name}` is for a person to load, with `/skill:{name}`. Ask them to, or carry on without it."
            ));
        }
        self.load_for(agent, name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_proto::Layer;
    use orrery_skills::SkillSettings;

    fn skill(dir: &std::path::Path, name: &str, front: &str, body: &str) -> SkillRef {
        let folder = dir.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("SKILL.md");
        std::fs::write(
            &path,
            format!("---\nname: {name}\ndescription: What {name} does\n{front}---\n{body}\n"),
        )
        .unwrap();
        let doc = orrery_skills::parse::skill_file(&path).unwrap();
        SkillRef::new(&doc, Layer::User, &SkillSettings::default())
    }

    #[test]
    fn the_index_holds_no_body() {
        let dir = tempfile::tempdir().unwrap();
        let book = SkillBook::new(vec![skill(dir.path(), "review", "", "SECRET BODY")], 0.01);
        let index = book.index("main", 100_000).unwrap();
        assert!(index.contains("review: What review does"));
        assert!(index.contains("SKILL.md"));
        assert!(!index.contains("SECRET BODY"));
    }

    #[test]
    fn no_skills_no_section() {
        assert_eq!(
            SkillBook::new(Vec::new(), 0.01).index("main", 100_000),
            None
        );
    }

    #[test]
    fn past_the_budget_descriptions_go_first_and_names_stay() {
        let dir = tempfile::tempdir().unwrap();
        let book = SkillBook::new(
            vec![
                skill(dir.path(), "first", "", "b"),
                skill(dir.path(), "second", "", "b"),
            ],
            0.01,
        );
        // Room for both names and the first description, and no more.
        let bare: usize = ["first", "second"]
            .iter()
            .map(|n| format!("- {n} ({})", dir.path().join(n).join("SKILL.md").display()).len() + 1)
            .sum();
        let room = bare + ": What first does".len() + 2;
        let tight = (room as u64) * 25;
        let index = book.index("main", tight).unwrap();
        assert!(index.contains("- first: What first does"), "{index}");
        assert!(index.contains("second"), "{index}");
        assert!(!index.contains("What second does"), "{index}");
        let states = book.states("main", tight);
        assert_eq!(states[0].1, SkillState::InIndex);
        assert_eq!(states[1].1, SkillState::NameOnly);
    }

    #[test]
    fn a_hidden_skill_stays_out_of_the_index_and_a_person_can_load_it() {
        let dir = tempfile::tempdir().unwrap();
        let book = SkillBook::new(
            vec![skill(
                dir.path(),
                "deploy",
                "disable-model-invocation: true\n",
                "steps",
            )],
            0.01,
        );
        assert_eq!(book.index("main", 100_000), None);
        assert!(!book.any("main"), "so the load tool is not offered");
        assert_eq!(book.states("main", 100_000)[0].1, SkillState::YouOnly);
        assert_eq!(
            book.load_for("main", "deploy").unwrap().body.as_deref(),
            Some("steps")
        );
    }

    #[test]
    fn the_model_is_refused_a_hidden_skill_and_told_the_persons_route() {
        let dir = tempfile::tempdir().unwrap();
        let book = SkillBook::new(
            vec![
                skill(
                    dir.path(),
                    "deploy",
                    "disable-model-invocation: true\n",
                    "steps",
                ),
                skill(dir.path(), "review", "", "body"),
            ],
            0.01,
        );
        let refused = SkillTools::load(&book, "main", "deploy").unwrap_err();
        assert!(refused.contains("/skill:deploy"), "{refused}");
        assert!(!refused.contains("steps"), "{refused}");
        assert_eq!(
            SkillTools::load(&book, "main", "review")
                .unwrap()
                .body
                .as_deref(),
            Some("body")
        );
        assert_eq!(
            book.load_for("main", "deploy").unwrap().body.as_deref(),
            Some("steps"),
            "a person still can"
        );
    }

    #[test]
    fn a_second_load_says_it_is_loaded_and_a_scope_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let mut scoped = skill(dir.path(), "only", "", "b");
        scoped.scope = vec!["reviewer".to_owned()];
        let book = SkillBook::new(vec![skill(dir.path(), "any", "", "body"), scoped], 0.01);
        let first = book.load_for("main", "any").unwrap();
        assert_eq!(first.body.as_deref(), Some("body"));
        assert!(first.folder.ends_with("any"));
        assert_eq!(book.load_for("main", "any").unwrap().body, None);
        let refused = book.load_for("main", "only").unwrap_err();
        assert!(refused.contains("reviewer"), "{refused}");
        assert!(book.load_for("main", "nope").unwrap_err().contains("any"));
    }

    #[test]
    fn a_deleted_skill_answers_that_it_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let gone = skill(dir.path(), "gone", "", "b");
        std::fs::remove_file(&gone.path).unwrap();
        let book = SkillBook::new(vec![gone], 0.01);
        assert_eq!(book.states("main", 100_000)[0].1, SkillState::Gone);
        let why = book.load_for("main", "gone").unwrap_err();
        assert!(why.contains("gone"), "{why}");
    }

    #[test]
    fn after_a_checkpoint_used_skills_come_back_cut() {
        let dir = tempfile::tempdir().unwrap();
        let long = "x".repeat(REATTACH_EACH * 4 + 500);
        let book = SkillBook::new(
            vec![
                skill(dir.path(), "used", "", "short"),
                skill(dir.path(), "long", "", &long),
                skill(dir.path(), "unused", "", "never"),
            ],
            0.01,
        );
        assert_eq!(book.after_checkpoint("main"), None);
        book.load_for("main", "used").unwrap();
        book.load_for("main", "long").unwrap();
        let after = book.after_checkpoint("main").unwrap();
        assert!(after.contains("short"));
        assert!(after.contains("[cut: the rest is in"));
        assert!(!after.contains("never"));
        assert!(after.len() < REATTACH_EACH * 4 + 500);
        assert_eq!(
            book.states("main", 100_000)
                .iter()
                .find(|(s, _)| s.name == "used")
                .unwrap()
                .1,
            SkillState::Loaded,
            "still loaded, since it was attached again"
        );
    }
}
