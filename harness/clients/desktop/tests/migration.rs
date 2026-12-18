//! Coming from the old Orrery ADE (`desktop/ui/screens/migrate.tsx`), headless: the first start's question lists what
//! the host plans (`orrery.migrationPreview`), the checkboxes pick, Import sends the picked list, and the other two
//! answers send nothing or record the no.

mod common;

use common::{GONE, Node, SETTINGS, about, bar_icon, sources, start};
use nsh_core::Checked;
use nsh_testing::Headless;
use serde_json::{Value, json};

const TITLE: &str = "text:Coming from Orrery ADE";
/// What `sessions.rs` `plan` notes on an agent whose launcher is not installed: it still imports as that agent.
const NOTE: &str = "aider is not installed here: install its launcher (Extensions), then open it";

/// What `sessions.rs` `plan` answers for 2 projects, 3 worktrees to bring (one whose launcher is not installed) and one left behind.
fn plan() -> Value {
    json!({
        "found": true, "file": "C:/old/orrery.db", "projects": 2, "worktrees": 4, "agents": ["claude", "codex"],
        "folders": [
            { "name": "shop", "exists": false, "sessions": [
                { "id": "claude@C:/w/fix", "name": "fix", "folder": "shop", "dir": "C:/w/fix", "branch": "agent/fix", "run": "claude", "session": "s-1", "tool": "claude" },
                { "id": "codex@C:/w/pay", "name": "pay", "folder": "shop", "dir": "C:/w/pay", "run": "codex", "tool": "codex" },
            ] },
            { "name": "infra", "exists": false, "sessions": [
                { "id": "aider@C:/w/odd", "name": "odd", "folder": "infra", "dir": "C:/w/odd", "run": "aider", "tool": "aider", "note": NOTE },
            ] },
        ],
        "skipped": [{ "name": "lost", "why": "its folder C:/gone is gone" }],
    })
}

/// The first start with the old ADE's data there and nothing answered yet: the question opens by itself.
fn asked(node: &Node) -> Headless {
    node.answer(
        "migration",
        json!({ "found": true, "projects": 2, "agents": 4, "skipped": [], "migration": null }),
    );
    node.answer("migrationPreview", plan());
    let mut app = start(node);
    app.wait_for(TITLE).unwrap();
    app.wait_for("text:infra").unwrap();
    app
}

fn checked(app: &Headless, selector: &str) -> Option<Checked> {
    app.screen()
        .accessibility_state(selector)
        .unwrap_or_else(|e| panic!("{selector}: {e}"))
        .checked
}

#[test]
fn the_question_lists_what_the_host_plans() {
    let node = Node::new();
    let mut app = asked(&node);
    app.wait_for("text:shop").unwrap();
    app.wait_for("text:C:/w/fix · agent/fix").unwrap();
    app.wait_for("text:Claude Code · continues its conversation")
        .unwrap();
    app.wait_for("text:Codex · starts fresh").unwrap();
    app.wait_for("text:Import 3 sessions").unwrap();
    app.wait_for(&format!("text:{NOTE}")).unwrap();
    app.wait_for("text:Left behind (1)").unwrap();
    app.wait_for("text:lost: its folder C:/gone is gone")
        .unwrap();
    app.wait_for("text:Claude Code · Codex").unwrap();
    assert_eq!(checked(&app, "label:shop"), Some(Checked::True));
    assert_eq!(checked(&app, "label:odd"), Some(Checked::True));
}

#[test]
fn a_project_unchecked_unchecks_its_sessions_and_import_sends_the_picked() {
    let node = Node::new();
    node.answer(
        "migrationImport",
        json!({ "folders": [{ "name": "shop" }, { "name": "infra" }], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [], "imported": { "folders": 2, "sessions": 2 } }),
    );
    let mut app = asked(&node);
    app.press("label:shop").unwrap();
    app.wait(std::time::Duration::from_millis(100)).unwrap();
    assert_eq!(checked(&app, "label:shop"), Some(Checked::False));
    assert_eq!(checked(&app, "label:fix"), Some(Checked::False));
    assert_eq!(checked(&app, "label:pay"), Some(Checked::False));
    app.press("label:fix").unwrap();
    app.wait(std::time::Duration::from_millis(100)).unwrap();
    assert_eq!(
        checked(&app, "label:shop"),
        Some(Checked::Mixed),
        "part of it: some"
    );
    app.press("text:Import 2 sessions").unwrap();
    let sent = node.wait_call(&mut app, "migrationImport", |_| true);
    assert_eq!(sent["source"], json!("old-ade"));
    assert_eq!(sent["pick"], json!(["claude@C:/w/fix", "aider@C:/w/odd"]));
    assert_eq!(sent["folders"], json!(["shop", "infra"]));
    app.wait_for("text:✓ 2 sessions came from Orrery ADE")
        .unwrap();
    app.wait_for_gone(TITLE, GONE).unwrap();
}

#[test]
fn not_now_sends_nothing() {
    let node = Node::new();
    let mut app = asked(&node);
    app.press("text:Not now").unwrap();
    app.wait_for_gone(TITLE, GONE).unwrap();
    node.never(&mut app, "migrationImport", |_| true);
    node.never(&mut app, "migrationImport", |d| d["skip"] == true);
}

#[test]
fn dont_ask_again_records_the_no() {
    let node = Node::new();
    let mut app = asked(&node);
    app.press("text:Don't ask again").unwrap();
    let sent = node.wait_call(&mut app, "migrationImport", |d| d["skip"] == true);
    assert_eq!(
        (sent["source"].as_str(), sent["pick"].clone()),
        (Some("old-ade"), json!([])),
        "the no only, nothing picked"
    );
    app.wait_for_gone(TITLE, GONE).unwrap();
}

#[test]
fn settings_opens_it_later_and_nothing_new_says_so() {
    let node = Node::new();
    node.answer("migrationPreview", json!({ "found": true, "file": "C:/old/orrery.db", "projects": 2, "worktrees": 4, "agents": [], "folders": [], "skipped": [] }));
    node.answer("migrationSources", sources("imported", "os"));
    let mut app = start(&node);
    app.wait_for("text:Commands").unwrap();
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:Migrations").unwrap();
    app.press("text:Migrations").unwrap();
    app.wait_for("text:Imported Dec 8 · 2 new since").unwrap();
    app.press("text:Import… >> nth=0").unwrap();
    app.wait_for(TITLE).unwrap();
    app.wait_for("text:Everything from Orrery ADE is here already: nothing new to bring.")
        .unwrap();
}

/// The first start, Welcome not seen yet and the harness slow to answer: the question still opens by itself (Welcome
/// took the screen first and it never did, so it showed only after a restart), and Welcome follows it.
#[test]
fn the_first_start_asks_even_when_welcome_is_due_then_welcomes() {
    let node = Node::new();
    let mut a = about();
    a["welcome"] = json!({ "seen": false, "version": null });
    node.answer("about", a);
    node.on("migration", |_| {
        // `orrery ade import --check` runs a process: it answers after Welcome's own check.
        std::thread::sleep(std::time::Duration::from_millis(500));
        Ok(json!({ "found": true, "projects": 2, "agents": 4, "skipped": [], "migration": null }))
    });
    node.answer("migrationPreview", plan());
    let mut app = start(&node);
    app.wait_for(TITLE).unwrap();
    app.press("text:Not now").unwrap();
    app.wait_for_gone(TITLE, GONE).unwrap();
    app.wait_for("text:Welcome to Orrery").unwrap();
}

/// About no longer carries the old ADE's import: it moved to Settings › Migrations.
#[test]
fn about_has_no_import_row() {
    let node = Node::new();
    let mut app = start(&node);
    app.wait_for("text:Commands").unwrap();
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.press("text:About").unwrap();
    app.wait_for("text:Send feedback").unwrap();
    assert!(
        app.wait_for_gone("text:Import from the old Orrery ADE…", GONE)
            .is_ok()
    );
}

/// No launcher installed for an agent (the Claude launcher not released yet): its worktree still comes as a Claude
/// session, with its conversation, and the row says to install the launcher.
#[test]
fn an_agent_with_no_launcher_installed_imports_as_that_agent() {
    let node = Node::new();
    node.answer("launchers", json!([]));
    let note = "claude is not installed here: install its launcher (Extensions), then open it";
    node.answer(
        "migrationPreview",
        json!({
            "found": true, "file": "C:/old/orrery.db", "projects": 1, "worktrees": 1, "agents": ["claude"], "skipped": [],
            "folders": [{ "name": "shop", "exists": false, "sessions": [
                { "id": "claude@C:/w/fix", "name": "fix", "folder": "shop", "dir": "C:/w/fix", "run": "claude", "session": "s-1", "tool": "claude", "note": note },
            ] }],
        }),
    );
    node.answer(
        "migration",
        json!({ "found": true, "projects": 1, "agents": 1, "skipped": [], "migration": null }),
    );
    let mut app = start(&node);
    app.wait_for(TITLE).unwrap();
    app.wait_for(&format!("text:{note}")).unwrap();
    assert_eq!(
        checked(&app, "label:fix"),
        Some(Checked::True),
        "picked like any other"
    );
    app.press("text:Import 1 session").unwrap();
    let sent = node.wait_call(&mut app, "migrationImport", |_| true);
    assert_eq!(sent["pick"], json!(["claude@C:/w/fix"]));
}

/// Decision 0179: an old agent with no project is planned into the folder `home` (never "No folder"): it is listed
/// there, `adds to your folder` when `home` is already there, and Import sends `home` among the folders.
#[test]
fn an_agent_with_no_project_is_listed_in_home() {
    let node = Node::new();
    node.answer(
        "migrationPreview",
        json!({
            "found": true, "file": "C:/old/orrery.db", "projects": 0, "worktrees": 1, "agents": ["claude"], "skipped": [],
            "folders": [{ "name": "home", "exists": true, "sessions": [
                { "id": "claude@C:/w/free", "name": "free", "folder": "home", "dir": "C:/w/free", "run": "claude", "session": "s-1", "tool": "claude" },
            ] }],
        }),
    );
    node.answer(
        "migration",
        json!({ "found": true, "projects": 0, "agents": 1, "skipped": [], "migration": null }),
    );
    let mut app = start(&node);
    app.wait_for(TITLE).unwrap();
    app.wait_for("text:home").unwrap();
    app.wait_for("text:adds to your folder").unwrap();
    assert!(
        app.screen().id("text:No folder").is_err(),
        "a session with no project is in home, not in no folder"
    );
    app.press("text:Import 1 session").unwrap();
    let sent = node.wait_call(&mut app, "migrationImport", |_| true);
    assert_eq!(sent["pick"], json!(["claude@C:/w/free"]));
    assert_eq!(sent["folders"], json!(["home"]));
}
