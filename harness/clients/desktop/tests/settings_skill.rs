//! Orrery's skill (decision 0189; boards `#skill-first-start`, `#settings-skill-agents`): the first-start dialog asks
//! only for whom and installs at once; Not now and Esc install nothing and are not asked again; Settings › Skill has a
//! row per agent found with Install, Update and Remove. The host here is the real one (`orrery_desktop::skills`)
//! over a scratch home: no test writes a real agent's folder.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::*;
use nsh_testing::Headless;
use orrery_config::skills_install::{self, SkillsInstall};
use orrery_skills::agents::START;

/// A scratch home with these agents' folders; removed when dropped.
struct Home(PathBuf);
impl Home {
    fn new(name: &str, agents: &[&str]) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "orrery-desktop-skill-spec-{}-{name}",
            std::process::id()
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
    fn key(&self) -> Option<SkillsInstall> {
        skills_install::read(&self.config()).unwrap()
    }
    fn has(&self, rel: &str) -> bool {
        self.0.join(rel).exists()
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The shell over `node`, its `orrery.skills` the real host's on `home`, past the first screen.
fn open(node: &Node, home: &Path, config: &Path) -> Headless {
    let (h, c) = (home.to_path_buf(), config.to_path_buf());
    node.channel.handle("orrery.skills", move |call| {
        orrery_desktop::skills::answer(call, Some(h.clone()), Some(c.clone()))
    });
    let mut app = start(node);
    app.wait_for("text:Commands").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    if app.shows("Create") {
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:Create", GONE).unwrap();
    }
    app
}

const TITLE: &str = "text:Install Orrery's skill";

#[test]
fn the_first_start_asks_and_all_agents_found_installs_at_once() {
    let home = Home::new("all", &[".claude", ".codex"]);
    let node = Node::new();
    let mut app = open(&node, &home.0, &home.config());
    app.wait_for(TITLE).unwrap();
    app.wait_for("text:So your agents can use Orrery's commands. Nothing else is changed.")
        .unwrap();
    app.wait_for("text:Not now").unwrap();
    app.press("text:/^Install$/").unwrap();
    app.wait_for_gone(TITLE, Duration::from_secs(5)).unwrap();
    assert_eq!(home.key(), Some(SkillsInstall::All));
    assert!(home.has(".claude/skills/orrery/SKILL.md") && home.has(".claude/CLAUDE.md"));
    assert!(home.has(".agents/skills/orrery/SKILL.md") && home.has(".codex/AGENTS.md"));
}

#[test]
fn only_the_ones_ticked_are_installed() {
    let home = Home::new("ticked", &[".claude", ".codex"]);
    let node = Node::new();
    let mut app = open(&node, &home.0, &home.config());
    app.wait_for(TITLE).unwrap();
    app.press("label:Only the ones I tick").unwrap();
    app.wait_for("text:Install for 2").unwrap();
    app.press("label:Codex").unwrap();
    app.wait_for("text:Install for 1").unwrap();
    app.press("text:Install for 1").unwrap();
    app.wait_for_gone(TITLE, Duration::from_secs(5)).unwrap();
    assert_eq!(
        home.key(),
        Some(SkillsInstall::Agents(vec!["claude".into()]))
    );
    assert!(home.has(".claude/skills/orrery/SKILL.md"));
    assert!(
        !home.has(".agents") && !home.has(".codex/AGENTS.md"),
        "Codex was not ticked"
    );
}

#[test]
fn not_now_installs_nothing_and_is_not_asked_again() {
    let home = Home::new("notnow", &[".claude"]);
    let node = Node::new();
    let mut app = open(&node, &home.0, &home.config());
    app.wait_for(TITLE).unwrap();
    app.press("text:Not now").unwrap();
    app.wait_for_gone(TITLE, GONE).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(home.key(), Some(SkillsInstall::Off));
    assert!(
        !home.has(".claude/skills") && !home.has(".claude/CLAUDE.md"),
        "nothing installed"
    );

    // The next start: no question.
    let node = Node::new();
    let mut app = open(&node, &home.0, &home.config());
    app.wait(Duration::from_millis(600)).unwrap();
    assert!(!app.shows(TITLE));
}

#[test]
fn esc_is_not_now() {
    let home = Home::new("esc", &[".claude"]);
    let node = Node::new();
    let mut app = open(&node, &home.0, &home.config());
    app.wait_for(TITLE).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(TITLE, GONE).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(home.key(), Some(SkillsInstall::Off));
    assert!(!home.has(".claude/skills"));
}

#[test]
fn no_agent_found_asks_nothing() {
    let home = Home::new("none", &[]);
    let node = Node::new();
    let mut app = open(&node, &home.0, &home.config());
    app.wait(Duration::from_millis(600)).unwrap();
    assert!(!app.shows(TITLE));
    assert_eq!(home.key(), None, "nothing written either");
}

/// Claude Code installed but its skill gone (Update available), Codex not installed, Gemini's markers damaged.
#[test]
fn settings_rows_show_each_state_and_each_button_works() {
    let home = Home::new("settings", &[".claude", ".codex", ".gemini"]);
    skills_install::write(
        &home.config(),
        &SkillsInstall::Agents(vec!["claude".into()]),
    )
    .unwrap();
    orrery_skills::agents::install(orrery_skills::agents::agent("claude").unwrap(), &home.0)
        .unwrap();
    std::fs::remove_file(home.0.join(".claude/skills/orrery/SKILL.md")).unwrap();
    std::fs::write(home.0.join(".gemini/GEMINI.md"), format!("mine\n{START}\n")).unwrap();
    let node = Node::new();
    let mut app = open(&node, &home.0, &home.config());
    assert!(!app.shows(TITLE), "the key is set: no question");
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^Skill$/ >> nth=0").unwrap();
    app.wait_for("text:Install for all").unwrap();
    app.wait_for("text:Claude Code").unwrap();
    app.wait_for("text:Update available").unwrap();
    app.wait_for("text:Not installed").unwrap();
    app.wait_for("text:Markers damaged").unwrap();
    app.wait_for("text:/Delete the leftover marker/").unwrap();
    app.wait_for("text:~/.agents/skills/orrery").unwrap();

    app.press("text:/^Update$/").unwrap();
    app.wait_for_gone("text:Update available", Duration::from_secs(5))
        .unwrap();
    assert!(home.has(".claude/skills/orrery/SKILL.md"));

    app.press("text:/^Install$/").unwrap();
    app.wait_for_gone("text:Not installed", Duration::from_secs(5))
        .unwrap();
    assert!(home.has(".agents/skills/orrery/SKILL.md"));
    assert_eq!(
        home.key(),
        Some(SkillsInstall::Agents(vec!["claude".into(), "codex".into()]))
    );

    // A damaged file is refused, said on the page, and left as it was.
    app.press("text:Try again").unwrap();
    app.wait_for("text:/^Gemini CLI: .*end marker is missing/")
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(home.0.join(".gemini/GEMINI.md")).unwrap(),
        format!("mine\n{START}\n")
    );

    // Remove asks first, then takes out only what Orrery wrote.
    let removes = app.screen().count("text:/^Remove$/").unwrap();
    assert_eq!(removes, 2, "Claude Code and Codex are installed");
    app.press("text:/^Remove$/ >> nth=0").unwrap();
    app.wait_for("text:Remove Orrery's skill from Claude Code?")
        .unwrap();
    app.press("text:/^Remove$/ >> nth=2").unwrap();
    app.wait_for_gone("text:Remove Orrery's skill from Claude Code?", GONE)
        .unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert!(!home.has(".claude/skills") && !home.has(".claude/CLAUDE.md"));
    assert_eq!(
        home.key(),
        Some(SkillsInstall::Agents(vec!["codex".into()]))
    );
}

/// The first start with Welcome due (no saved agent, never seen): `home`'s skills answered by the real host.
fn welcome(node: &Node, home: &Home) -> Headless {
    let (h, c) = (home.0.clone(), home.config());
    node.channel.handle("orrery.skills", move |call| {
        orrery_desktop::skills::answer(call, Some(h.clone()), Some(c.clone()))
    });
    let mut about = about();
    about["welcome"] = serde_json::json!({ "seen": false, "version": null });
    node.answer("about", about);
    let mut app = start(node);
    app.wait_for("text:Welcome to Orrery").unwrap();
    app
}

/// The key the host wrote, waited for: the install runs after Welcome has closed.
fn key_when(app: &mut Headless, home: &Home, want: SkillsInstall) {
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while home.key().as_ref() != Some(&want) {
        assert!(
            std::time::Instant::now() < end,
            "skills.install is {:?}, not {want:?}",
            home.key()
        );
        app.wait(Duration::from_millis(50)).unwrap();
    }
}

/// UX A29: Welcome asks the skill question itself, the dialog never shows over it or after it; Start an agent with
/// All agents found writes `skills.install = "all"` and installs, as the dialog's Install does.
#[test]
fn welcome_asks_for_the_skill_and_no_dialog_follows() {
    let home = Home::new("welcome-all", &[".claude", ".codex"]);
    let node = Node::new();
    let mut app = welcome(&node, &home);
    app.wait_for("text:Orrery's skill for your agents").unwrap();
    app.wait_for("label:All agents found (2)").unwrap();
    app.wait_for("label:Not now").unwrap();
    assert!(!app.shows(TITLE), "the dialog shows over Welcome");
    app.press("text:Start an agent").unwrap();
    app.wait_for_gone("text:Welcome to Orrery", GONE).unwrap();
    key_when(&mut app, &home, SkillsInstall::All);
    assert!(
        home.has(".claude/skills/orrery/SKILL.md") && home.has(".agents/skills/orrery/SKILL.md")
    );
    app.wait(Duration::from_millis(600)).unwrap();
    assert!(!app.shows(TITLE), "the dialog followed Welcome");
}

/// Skip (and ×) is the dialog's Not now: nothing installed, `skills.install = "off"`, no dialog after.
#[test]
fn welcome_skip_is_not_now_for_the_skill() {
    let home = Home::new("welcome-skip", &[".claude"]);
    let node = Node::new();
    let mut app = welcome(&node, &home);
    app.wait_for("text:Orrery's skill for your agents").unwrap();
    app.press("text:Skip").unwrap();
    app.wait_for_gone("text:Welcome to Orrery", GONE).unwrap();
    key_when(&mut app, &home, SkillsInstall::Off);
    assert!(!home.has(".claude/skills"));
    app.wait(Duration::from_millis(600)).unwrap();
    assert!(!app.shows(TITLE));
}
