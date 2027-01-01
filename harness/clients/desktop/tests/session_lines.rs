//! A session's line (`product/designs/run25/sidebar-lines.md`): the person's own, else the title its agent gave its
//! window; in its pane's header and its tab's tooltip. How a title is cleaned and which is taken: `ui/lines.test.ts`;
//! Needs you: `needs_answer.rs`; Go to: `goto.rs`.

use crate::common;
use crate::common::sessions as store;

use common::*;
use nsh_testing::Headless;
use serde_json::json;
use store::*;

const ASKED: &str = "Claude needs your permission to use Bash";

/// api, a Claude Code session in payments, in `state`; `line` its own when there is one.
fn opened(node: &Node, state: &str, line: Option<&str>) -> (Store, Headless) {
    let mut t = agent("t-01", "api", "C:/Users/me/code/pay", state);
    if state == "needs-you" {
        t["ask"] = json!({ "id": 3, "kind": "permission", "text": ASKED });
    }
    node.terminals(json!([t]));
    let mut api = json!({ "id": "s-api", "name": "api", "folder": "payments", "dir": "C:/Users/me/code/pay", "run": "claude" });
    if let Some(l) = line {
        api["line"] = json!(l);
    }
    let store = Store::new(
        node,
        json!([{ "name": "payments", "open": true, "shown": true }]),
        json!([api]),
    );
    let mut app = start_desktop(node);
    app.wait_for("label:Pane api").unwrap();
    node.wait_call(&mut app, "request:terminal.attach", |r| {
        r["terminal"] == "t-01"
    });
    (store, app)
}

fn title(app: &mut Headless, title: &str) {
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 0, "text": format!("\x1b]0;{title}\x07") }),
    )
    .unwrap();
}
fn state(app: &mut Headless, state: &str) {
    app.send_host_event(
        "terminal.state",
        json!({ "terminal": "t-01", "state": state }),
    )
    .unwrap();
}

#[test]
fn the_header_shows_the_title_then_your_line() {
    let node = Node::new();
    let (store, mut app) = opened(&node, "working", None);
    // Its program's own name says nothing the window does not.
    title(&mut app, "✳ Claude Code");
    title(&mut app, "✳ Refund partial captures");
    app.wait_for("text:Refund partial captures").unwrap();
    let (line, path) = (
        rect(&app, "text:Refund partial captures"),
        rect(&app, "text:/^~\\/code\\/pay/"),
    );
    assert!(line.x > path.x + path.w, "after the directory: {line:?}");
    // The person's own takes its place, and the title comes back once it is cleared.
    app.right_click("id:tabstrip >> label:Tab api").unwrap();
    app.press("id:menu >> label:Description…").unwrap();
    let field = "label:The session's description";
    app.wait_for(field).unwrap();
    app.type_text(field, "Rework refunds").unwrap();
    app.submit(field).unwrap();
    app.wait_for("text:Rework refunds").unwrap();
    app.wait_for_gone("text:Refund partial captures", GONE)
        .unwrap();
    app.right_click("id:tabstrip >> label:Tab api").unwrap();
    app.press("id:menu >> label:Description…").unwrap();
    app.wait_for(field).unwrap();
    app.clear(field).unwrap();
    app.submit(field).unwrap();
    store.wait(&mut app, "lineSave", |d| {
        *d == json!({ "session": "s-api", "text": "" })
    });
    app.wait_for("text:Refund partial captures").unwrap();
}

/// A title that changes all day does not move the header: the next is read when the session's state changes.
#[test]
fn a_new_title_shows_at_the_next_change_of_state() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, "working", None);
    title(&mut app, "First task");
    app.wait_for("text:First task").unwrap();
    title(&mut app, "Second task");
    app.wait(GONE).unwrap();
    app.wait_for("text:First task").unwrap();
    assert!(app.screen().id("text:Second task").is_err());
    state(&mut app, "done");
    app.wait_for("text:Second task").unwrap();
    app.wait_for_gone("text:First task", GONE).unwrap();
}

#[test]
fn the_question_shows_with_your_line_beside_it() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, "needs-you", Some("Rework refunds"));
    app.wait_for("text:Rework refunds").unwrap();
    app.wait_for(&format!("text:Asks: {ASKED}")).unwrap();
    let (line, asked) = (
        rect(&app, "text:Rework refunds"),
        rect(&app, &format!("text:Asks: {ASKED}")),
    );
    assert!(
        line.x + line.w <= asked.x && (line.y - asked.y).abs() < 3.0,
        "side by side in the header: {line:?} {asked:?}"
    );
}

#[test]
fn line_is_typed_in_the_header_and_saved() {
    let node = Node::new();
    let (store, mut app) = opened(&node, "running", None);
    app.right_click("id:tabstrip >> label:Tab api").unwrap();
    app.press("id:menu >> label:Description…").unwrap();
    let field = "label:The session's description";
    app.wait_for(field).unwrap();
    assert!(
        rect(&app, field).y < rect(&app, "id:term:t-01").y,
        "above the terminal, in the header"
    );
    app.press_key("escape").unwrap();
    app.wait_for_gone(field, GONE).unwrap();
    store.never(&mut app, "lineSave");
    app.right_click("id:tabstrip >> label:Tab api").unwrap();
    app.press("id:menu >> label:Description…").unwrap();
    app.wait_for(field).unwrap();
    app.type_text(field, "Rework refunds").unwrap();
    app.submit(field).unwrap();
    assert_eq!(
        store.wait(&mut app, "lineSave", |_| true),
        json!({ "session": "s-api", "text": "Rework refunds" })
    );
    app.wait_for("text:Rework refunds").unwrap();
    app.wait_for_gone(field, GONE).unwrap();
}

#[test]
fn a_tabs_tooltip_has_the_line() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, "running", Some("Rework refunds"));
    app.hover("id:tabstrip >> label:Tab api").unwrap();
    app.wait_for("text:/^api\\s+Rework refunds$/").unwrap();
}
