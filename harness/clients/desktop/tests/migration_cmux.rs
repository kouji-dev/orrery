//! Coming from cmux (`desktop/ui/screens/migrate.tsx`, Settings › Migrations), headless: the page lists every source
//! the host knows (`orrery.migrationSources`), cmux's Import… opens the one import dialog on its plan, the ticks change
//! what Import sends, and each state the host reports (none, macOS only, a newer format, unreadable) says so.

mod common;

use common::{GONE, Node, SETTINGS, bar_icon, sources, start};
use nsh_core::Checked;
use nsh_testing::Headless;
use serde_json::{Value, json};

const TITLE: &str = "text:Coming from cmux";

/// What the host plans for cmux: two workspaces (one of three panes, in the group `work`), four terminals.
fn plan() -> Value {
    json!({
        "source": "cmux", "found": true, "file": "~/Library/Application Support/cmux/session-com.cmuxterm.app.json",
        "projects": 2, "worktrees": 4, "agents": ["claude"], "skipped": [],
        "behind": ["2 browser tabs (localhost:5173, github.com)", "scrollback"],
        "folders": [
            { "name": "payments-service", "group": "work", "panes": 3, "exists": false, "sessions": [
                { "id": "cmux:1", "name": "claude", "dir": "~/code/payments-service", "branch": "main", "run": "claude", "session": "s-1", "tool": "claude", "resumes": true },
                { "id": "cmux:2", "name": "api server", "dir": "~/code/payments-service", "branch": "main", "tool": "shell" },
                { "id": "cmux:3", "name": "tests", "dir": "~/code/payments-service", "branch": "main", "tool": "shell" },
            ] },
            { "name": "dotfiles", "panes": 1, "exists": false, "sessions": [
                { "id": "cmux:4", "name": "zsh", "dir": "~/dotfiles", "branch": "main", "tool": "shell", "unrecorded": true },
            ] },
        ],
    })
}

fn checked(app: &Headless, selector: &str) -> Option<Checked> {
    app.screen()
        .accessibility_state(selector)
        .unwrap_or_else(|e| panic!("{selector}: {e}"))
        .checked
}

/// Settings › Migrations, with the old ADE and cmux in these states.
fn page(node: &Node, old_ade: &str, cmux: &str) -> Headless {
    node.answer("migrationSources", sources(old_ade, cmux));
    let mut app = start(node);
    app.wait_for("text:Commands").unwrap();
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:Migrations").unwrap();
    app.press("text:Migrations").unwrap();
    app.wait_for("text:[migration] cmux").unwrap();
    app
}

/// cmux's Import… on the page, the dialog open on its plan.
fn opened(node: &Node) -> Headless {
    node.answer("migrationPreview", plan());
    let mut app = page(node, "imported", "found");
    app.press("text:Import… >> nth=1").unwrap();
    app.wait_for(TITLE).unwrap();
    app.wait_for("text:dotfiles").unwrap();
    app
}

#[test]
fn the_page_lists_both_sources_with_their_hints() {
    let node = Node::new();
    let mut app = page(&node, "imported", "found");
    app.wait_for("text:Orrery ADE").unwrap();
    app.wait_for("text:[migration] old-ade").unwrap();
    app.wait_for("text:Imported Dec 8 · 2 new since").unwrap();
    app.wait_for("text:3 workspaces, 7 terminals found · last saved 2 h ago")
        .unwrap();
    app.wait_for("text:Each import lists only what is new since the last one, and changes nothing in the other app. Sessions arrive stopped. Don't ask again stops only the question at start; Import… here still works.").unwrap();
}

#[test]
fn import_opens_the_dialog_with_its_folders_sessions_and_chips() {
    let node = Node::new();
    let mut app = opened(&node);
    assert_eq!(
        node.wait_call(&mut app, "migrationPreview", |_| true)["source"],
        json!("cmux")
    );
    app.wait_for("text:payments-service").unwrap();
    app.wait_for("text:work /").unwrap();
    app.wait_for("text:opens as a group of 3 panes").unwrap();
    app.wait_for("text:Claude Code · continues its conversation")
        .unwrap();
    app.wait_for("text:shell · no agent recorded").unwrap();
    app.wait_for("text:~/code/payments-service · main >> nth=0")
        .unwrap();
    app.wait_for(
        "text:2 browser tabs (localhost:5173, github.com), scrollback. Nothing in cmux changes.",
    )
    .unwrap();
    app.wait_for("text:Look again").unwrap();
    app.wait_for("text:Import 4 sessions").unwrap();
}

#[test]
fn unticking_a_folder_changes_the_count_and_the_pick() {
    let node = Node::new();
    node.answer(
        "migrationImport",
        json!({ "folders": [{ "name": "payments-service" }], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [], "imported": { "folders": 1, "sessions": 3, "tabs": 1 } }),
    );
    let mut app = opened(&node);
    app.press("label:dotfiles").unwrap();
    app.wait_for("text:Import 3 sessions").unwrap();
    assert_eq!(checked(&app, "label:zsh"), Some(Checked::False));
    app.press("text:Import 3 sessions").unwrap();
    let sent = node.wait_call(&mut app, "migrationImport", |_| true);
    assert_eq!(sent["source"], json!("cmux"));
    assert_eq!(sent["pick"], json!(["cmux:1", "cmux:2", "cmux:3"]));
    assert_eq!(sent["folders"], json!(["payments-service"]));
    app.wait_for("text:✓ 3 sessions came from cmux").unwrap();
    app.wait_for_gone(TITLE, GONE).unwrap();
    // The split came as `[[tabs]]`: read again (once at start, once after), so the next save keeps the new group.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while node.calls("tabs").len() < 2 {
        assert!(
            std::time::Instant::now() < end,
            "the tabs were not read again after the import"
        );
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
}

/// The host's preview says a newer format (`state`, `problem`) though the list said found: the dialog says its words.
#[test]
fn a_preview_in_a_newer_format_shows_the_hosts_problem() {
    let node = Node::new();
    let problem =
        "cmux saved this in a newer format (version 2): open Settings › Updates and update Orrery.";
    node.answer("migrationPreview", json!({ "source": "cmux", "state": "format", "problem": problem, "found": true, "projects": 0, "worktrees": 0, "agents": [], "folders": [], "skipped": [] }));
    let mut app = page(&node, "imported", "found");
    app.press("text:Import… >> nth=1").unwrap();
    app.wait_for(&format!("text:{problem}")).unwrap();
    app.press("text:Check for updates").unwrap();
    app.wait_for("text:When a new version of Orrery is installed")
        .unwrap();
}

#[test]
fn dont_ask_again_records_the_no_for_cmux() {
    let node = Node::new();
    let mut app = opened(&node);
    app.press("text:Don't ask again").unwrap();
    let sent = node.wait_call(&mut app, "migrationImport", |d| d["skip"] == true);
    assert_eq!(
        (sent["source"].as_str(), sent["pick"].clone()),
        (Some("cmux"), json!([])),
        "the no only, nothing picked"
    );
    app.wait_for_gone(TITLE, GONE).unwrap();
}

/// Not found, macOS only, unreadable: the row says so and Import… is off, its reason in its tooltip and label.
#[test]
fn each_state_where_cmux_cannot_import_says_why() {
    for (state, hint, why) in [
        (
            "none",
            "Not found on this computer",
            "cmux has saved nothing on this computer",
        ),
        ("os", "macOS only", "cmux runs on macOS only"),
        (
            "unreadable",
            "Could not read its file: permission denied. Give your user read access to ~/Library/Application Support/cmux, then open this page again.",
            "Orrery could not read cmux’s file",
        ),
    ] {
        let node = Node::new();
        let mut app = page(&node, "imported", state);
        app.wait_for(&format!("text:{hint}")).unwrap();
        app.wait_for(&format!("label:Import… · {why}")).unwrap();
        app.press("text:Import… >> nth=1").unwrap();
        node.never(&mut app, "migrationPreview", |d| d["source"] == "cmux");
    }
}

/// A newer format: the dialog says to update, imports nothing, and Check for updates opens Settings › Updates.
#[test]
fn a_newer_format_asks_for_an_update() {
    let node = Node::new();
    let mut app = page(&node, "imported", "format");
    app.wait_for("text:3 workspaces found · saved in a newer format (version 2)")
        .unwrap();
    app.press("text:Import… >> nth=1").unwrap();
    app.wait_for(TITLE).unwrap();
    app.wait_for("text:cmux saved this in a newer format (version 2): update Orrery, then Import… again. Nothing was imported; nothing in cmux changed.").unwrap();
    node.never(&mut app, "migrationPreview", |d| d["source"] == "cmux");
    app.press("text:Check for updates").unwrap();
    app.wait_for("text:When a new version of Orrery is installed")
        .unwrap();
}

/// The first start with both apps found: one dialog, the source picked above the tree; switching previews the other.
#[test]
fn the_first_start_with_two_sources_shows_the_picker() {
    let node = Node::new();
    node.answer("migrationSources", sources("found", "found"));
    node.on("migrationPreview", |d| {
        Ok(if d["source"] == "cmux" {
            plan()
        } else {
            json!({ "source": "old-ade", "found": true, "projects": 1, "worktrees": 1, "agents": ["claude"], "skipped": [],
                "folders": [{ "name": "shop", "exists": false, "sessions": [
                    { "id": "claude@C:/w/fix", "name": "fix", "folder": "shop", "dir": "C:/w/fix", "branch": "agent/fix", "run": "claude", "session": "s-1", "tool": "claude" },
                ] }] })
        })
    });
    let mut app = start(&node);
    app.wait_for("text:Coming from another app").unwrap();
    app.wait_for("text:shop").unwrap();
    app.press("text:cmux").unwrap();
    app.wait_for("text:dotfiles").unwrap();
    app.wait_for("text:Import 4 sessions").unwrap();
    app.press("text:Don't ask again").unwrap();
    node.wait_call(&mut app, "migrationImport", |d| {
        d["skip"] == true && d["source"] == "old-ade"
    });
    node.wait_call(&mut app, "migrationImport", |d| {
        d["skip"] == true && d["source"] == "cmux"
    });
    app.wait_for_gone("text:Coming from another app", GONE)
        .unwrap();
}

/// The Commands palette has the cmux import beside the old ADE's.
#[test]
fn the_palette_opens_the_cmux_import() {
    let node = Node::new();
    node.answer("migrationSources", sources("none", "found"));
    node.answer("migrationPreview", plan());
    let mut app = start(&node);
    // cmux found and not answered: the first start asks on its own.
    app.wait_for(TITLE).unwrap();
    app.press("text:Not now").unwrap();
    app.wait_for_gone(TITLE, GONE).unwrap();
    app.press("text:Commands").unwrap();
    app.press("text:Import from cmux…").unwrap();
    app.wait_for(TITLE).unwrap();
}
