//! Coming from the old Orrery ADE (`desktop/ui/screens/migrate.tsx`), headless: the first start's question lists what
//! the host plans (`orrery.migrationPreview`), the checkboxes pick, Import sends the picked list, and the other two
//! answers send nothing or record the no.

mod common;

use common::{GONE, Node, SETTINGS, bar_icon, start};
use nsh_core::Checked;
use nsh_testing::Headless;
use serde_json::{Value, json};

const TITLE: &str = "text:Bring your projects from Orrery ADE";

/// What `sessions.rs` `plan` answers for 2 projects, 3 worktrees to bring (one with no launcher here) and one left behind.
fn plan() -> Value {
    json!({
        "found": true, "file": "C:/old/orrery.db", "projects": 2, "worktrees": 4, "agents": ["claude", "codex"],
        "folders": [
            { "name": "shop", "exists": false, "sessions": [
                { "id": "claude@C:/w/fix", "name": "fix", "folder": "shop", "dir": "C:/w/fix", "branch": "agent/fix", "run": "claude", "session": "s-1", "tool": "claude" },
                { "id": "codex@C:/w/pay", "name": "pay", "folder": "shop", "dir": "C:/w/pay", "run": "codex", "tool": "codex" },
            ] },
            { "name": "infra", "exists": false, "sessions": [
                { "id": "aider@C:/w/odd", "name": "odd", "folder": "infra", "dir": "C:/w/odd", "tool": "aider", "note": "no aider launcher here: opens a shell" },
            ] },
        ],
        "skipped": [{ "name": "lost", "why": "its folder C:/gone is gone" }],
    })
}

/// The first start with the old ADE's data there and nothing answered yet: the question opens by itself.
fn asked(node: &Node) -> Headless {
    node.answer("migration", json!({ "found": true, "projects": 2, "agents": 4, "skipped": [], "migration": null }));
    node.answer("migrationPreview", plan());
    let mut app = start(node);
    app.wait_for(TITLE).unwrap();
    app.wait_for("text:infra").unwrap();
    app
}

fn checked(app: &Headless, selector: &str) -> Option<Checked> {
    app.screen().accessibility_state(selector).unwrap_or_else(|e| panic!("{selector}: {e}")).checked
}

#[test]
fn the_question_lists_what_the_host_plans() {
    let node = Node::new();
    let mut app = asked(&node);
    app.wait_for("text:shop").unwrap();
    app.wait_for("text:agent/fix").unwrap();
    app.wait_for("text:continue").unwrap();
    app.wait_for("text:no aider launcher here: opens a shell").unwrap();
    app.wait_for("text:Left behind (1)").unwrap();
    app.wait_for("text:lost: its folder C:/gone is gone").unwrap();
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
    assert_eq!(checked(&app, "label:shop"), Some(Checked::Mixed), "part of it: some");
    app.press("text:Import").unwrap();
    let sent = node.wait_call(&mut app, "migrationImport", |_| true);
    assert_eq!(sent["pick"], json!(["claude@C:/w/fix", "aider@C:/w/odd"]));
    assert_eq!(sent["folders"], json!(["shop", "infra"]));
    app.wait_for("text:Imported 2 folders, 2 sessions").unwrap();
    app.press("text:Close").unwrap();
    app.wait_for_gone(TITLE, GONE).unwrap();
}

#[test]
fn not_now_sends_nothing() {
    let node = Node::new();
    let mut app = asked(&node);
    app.press("text:Not now").unwrap();
    app.wait_for_gone(TITLE, GONE).unwrap();
    node.never(&mut app, "migrationImport", |_| true);
    node.never(&mut app, "migration", |d| d["op"] == "skip");
}

#[test]
fn dont_ask_again_records_the_no() {
    let node = Node::new();
    let mut app = asked(&node);
    app.press("text:Don't ask again").unwrap();
    node.wait_call(&mut app, "migration", |d| d["op"] == "skip");
    app.wait_for_gone(TITLE, GONE).unwrap();
    node.never(&mut app, "migrationImport", |_| true);
}

#[test]
fn settings_opens_it_later_and_nothing_new_says_so() {
    let node = Node::new();
    node.answer("migrationPreview", json!({ "found": true, "file": "C:/old/orrery.db", "projects": 2, "worktrees": 4, "agents": [], "folders": [], "skipped": [] }));
    let mut app = start(&node);
    app.wait_for("text:Commands").unwrap();
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:About").unwrap();
    app.press("text:About").unwrap();
    app.press("text:Import from the old Orrery ADE…").unwrap();
    app.wait_for(TITLE).unwrap();
    app.wait_for("text:Everything from Orrery ADE is here already: nothing new to bring.").unwrap();
}
