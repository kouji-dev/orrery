//! New agent, pressed and typed through: the launcher, the folder, the project, the branch and a new worktree, a
//! refusal, the first prompt's question, Cancel. What reaches the node is read off the fake (`common`).

mod common;

use common::*;
use serde_json::{Value, json};

/// The first run (no agent): New agent's form, its launchers read.
fn first_run(node: &Node) -> nsh_testing::Headless {
    let mut app = start(node);
    app.wait_for("text:Start an agent").unwrap();
    app.wait_for("text:Codex").unwrap();
    app
}

#[test]
fn start_runs_the_picked_launcher_in_the_typed_folder() {
    let node = Node::new();
    let mut app = first_run(&node);
    app.press("text:Codex").unwrap();
    let folder = field_after(&app, "text:FOLDER");
    app.clear(&folder).unwrap();
    app.type_text(&folder, "C:/p/other").unwrap();
    app.wait_for("text:/→ C:/p/other/").unwrap();
    app.press("text:Start").unwrap();

    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["command"], "codex");
    assert_eq!(open["args"], json!(["--full-auto"]));
    assert_eq!(open["cwd"], "C:/p/other");
    assert_eq!(open["name"], "codex · other");
    assert_eq!(open["state"], "bell");
    assert!(open["cols"].as_u64().unwrap() >= 20, "{open}");
    // The tab is the new agent's.
    app.wait_for("text:codex · other").unwrap();
    app.wait_for_gone("text:Start an agent", GONE).unwrap();
}

#[test]
fn a_project_picked_fills_the_folder() {
    let node = Node::new();
    node.answer("saved", json!({ "projects": [{ "name": "api", "path": "C:/p/api" }], "savedAgents": [] }));
    let mut app = first_run(&node);
    app.wait_for("text:Project").unwrap();
    // The folder is the workspace, no project's: the pick says so.
    app.press("text:Other folder").unwrap();
    app.press("text:api").unwrap();
    app.wait_for("text:/→ C:/p/api/").unwrap();
    app.press("text:Start").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["cwd"], "C:/p/api");
    assert_eq!(open["command"], "claude");
}

/// A repository at `C:/p/shop` on `main`, with `fix/login`; a worktree added at once.
fn shop_repo(node: &Node) {
    node.on("git", |d: &Value| {
        let args: Vec<&str> = d["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
        let shop = d["folder"].as_str().unwrap_or_default().starts_with("C:/p/shop");
        Ok(match args.first().copied() {
            Some("rev-parse") if shop => json!({ "code": 0, "out": "C:/p/shop\nmain\n", "err": "" }),
            Some("branch") => json!({ "code": 0, "out": "main\nfix/login\n", "err": "" }),
            Some("worktree") => json!({ "code": 0, "out": "Preparing worktree (checking out 'fix/login')\n", "err": "" }),
            _ => json!({ "code": 128, "out": "", "err": "fatal: not a git repository" }),
        })
    });
}

#[test]
fn the_folders_branches_are_listed_from_git() {
    let node = Node::new();
    shop_repo(&node);
    let mut app = first_run(&node);
    app.wait_for("text:checked out: main").unwrap();
    let head = node.wait_call(&mut app, "git", |d| d["args"][0] == "rev-parse");
    assert_eq!(head["folder"], "C:/p/shop");
    assert_eq!(head["machine"], "this computer");
    app.press("text:main").unwrap();
    app.wait_for("text:fix/login").unwrap();
    app.wait_for("text:+ New branch…").unwrap();
}

#[test]
fn in_a_new_worktree_adds_it_then_starts_the_agent_there() {
    let node = Node::new();
    shop_repo(&node);
    let mut app = first_run(&node);
    app.wait_for("text:checked out: main").unwrap();
    app.press("text:main").unwrap();
    app.press("text:fix/login").unwrap();
    app.press("text:In a new worktree").unwrap();
    // The folder it will be, shown before Start.
    app.wait_for("text:→ C:/p/shop-worktrees/fix-login").unwrap();
    node.never(&mut app, "git", |d| d["args"][0] == "worktree");
    app.press("text:Start").unwrap();

    let add = node.wait_call(&mut app, "git", |d| d["args"][0] == "worktree");
    assert_eq!(add["folder"], "C:/p/shop");
    assert_eq!(add["args"], json!(["worktree", "add", "C:/p/shop-worktrees/fix-login", "fix/login"]));
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["cwd"], "C:/p/shop-worktrees/fix-login");
}

#[test]
fn a_refusal_from_the_node_is_drawn_with_its_fix() {
    let node = Node::new();
    node.on("request:terminal.open", |_| Err(refused("claude is not on PATH", "install Claude Code, then press Look again")));
    let mut app = first_run(&node);
    app.press("text:Start").unwrap();
    app.wait_for("text:/claude is not on PATH\\. install Claude Code, then press Look again/").unwrap();
    // Still on the form, to fix and start again.
    app.wait_for("text:Start an agent").unwrap();
}

#[test]
fn the_first_prompt_is_sent_only_after_yes() {
    let node = Node::new();
    let mut app = first_run(&node);
    app.type_text("text:/optional: what the agent should do first/", "fix the login bug").unwrap();
    app.press("text:Start").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["command"], "claude");

    app.wait_for("text:Send to claude · shop?").unwrap();
    app.wait_for("text:fix the login bug").unwrap();
    node.never(&mut app, "input", |_| true);
    app.press("text:Send").unwrap();
    let typed = node.wait_call(&mut app, "input", |_| true);
    assert_eq!(typed["terminal"], "t-11");
    assert_eq!(typed["text"], "\u{1b}[200~fix the login bug\u{1b}[201~\r");
}

#[test]
fn cancel_sends_nothing() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · alpha", "C:/p/alpha", "running")]));
    let mut app = start(&node);
    app.wait_for("text:Spawn").unwrap();
    app.press("text:Spawn").unwrap();
    app.wait_for("text:New agent").unwrap();
    app.wait_for("text:Codex").unwrap();
    app.press("text:Codex").unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:New agent", GONE).unwrap();
    node.never(&mut app, "request:terminal.open", |_| true);
    node.never(&mut app, "git", |d| d["args"][0] == "worktree");
}
