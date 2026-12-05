//! The rail's data against the fake node (`common`): an agent's changed lines from `orrery.git`, the search, the
//! archived fold, and the top bar's theme button.

mod common;

use common::*;
use serde_json::{Value, json};

fn saved_one(node: &Node) {
    node.answer(
        "saved",
        json!({ "projects": [{ "name": "shop", "path": "C:/p/shop" }], "savedAgents": [{ "name": "api-fix", "launcher": "claude", "folder": "C:/p/api", "branch": "fix/x", "session": true, "missing": false }] }),
    );
}

#[test]
fn an_agents_changed_lines_show_from_git() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    node.on("git", |d: &Value| {
        Ok(if d["args"] == json!(["diff", "--shortstat", "HEAD"]) {
            json!({ "code": 0, "out": " 3 files changed, 256 insertions(+), 75 deletions(-)\n", "err": "" })
        } else {
            json!({ "code": 128, "out": "", "err": "fatal: not a git repository" })
        })
    });
    let mut app = start(&node);
    let asked = node.wait_call(&mut app, "git", |d| d["args"] == json!(["diff", "--shortstat", "HEAD"]));
    assert_eq!(asked["folder"], "C:/p/shop");
    assert_eq!(asked["machine"], "this computer");
    app.wait_for("text:+256").unwrap();
    app.wait_for("text:\u{2212}75").unwrap();
}

#[test]
fn a_folder_that_is_not_a_repository_shows_no_counts() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    let mut app = start(&node);
    node.wait_call(&mut app, "git", |d| d["args"] == json!(["diff", "--shortstat", "HEAD"]));
    app.wait_for("text:claude · shop").unwrap();
    app.wait_for_gone("text:/^\\+\\d+$/", GONE).unwrap();
}

#[test]
fn the_search_filters_agents_and_projects_by_name() {
    let node = Node::new();
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/shop", "running"),
        agent("t-02", "claude · beta", "C:/p/other", "running"),
    ]));
    saved_one(&node);
    let mut app = start(&node);
    app.wait_for("text:claude · beta").unwrap();
    let field = "label:Filter agents";
    app.type_text(field, "beta").unwrap();
    app.wait_for_gone("text:claude · alpha", GONE).unwrap();
    app.wait_for("text:claude · beta").unwrap();
    // A project's name keeps every agent under it.
    app.clear(field).unwrap();
    app.type_text(field, "shop").unwrap();
    app.wait_for("text:claude · alpha").unwrap();
    app.wait_for_gone("text:claude · beta", GONE).unwrap();
    app.clear(field).unwrap();
    app.type_text(field, "zzz").unwrap();
    app.wait_for("text:/No agent or project matches/").unwrap();
}

#[test]
fn the_agents_not_running_show_and_fold_away() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    saved_one(&node);
    let mut app = start(&node);
    // Shown from the start: a person's saved agents are theirs to see.
    app.wait_for("text:api-fix").unwrap();
    app.wait_for("text:Hide the agents not running").unwrap();
    app.press("text:Hide the agents not running").unwrap();
    app.wait_for_gone("text:api-fix", GONE).unwrap();
    app.wait_for("text:1 not running").unwrap();
    app.press("text:1 not running").unwrap();
    app.wait_for("text:api-fix").unwrap();
}

#[test]
fn the_theme_button_shows_light_and_writes_it() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    let mut app = start(&node);
    app.wait_for("text:Spawn").unwrap();
    app.press(&bar_icon(&app, "Theme")).unwrap();
    node.wait_call(&mut app, "setting", |d| d["key"] == json!(["look", "theme"]) && d["value"] == "light");
    // And back.
    app.press(&bar_icon(&app, "Theme")).unwrap();
    node.wait_call(&mut app, "setting", |d| d["key"] == json!(["look", "theme"]) && d["value"] == "dark");
}
