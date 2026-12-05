//! The window's chrome, pressed: the mode, the rail, previous and next session, the tabs, Stop, the Needs-you bell
//! and the status bar's counts, against the fake node (`common`).

mod common;

use common::*;
use serde_json::json;

fn two(node: &Node, beta: &str) {
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
        agent("t-02", "claude · beta", "C:/p/beta", beta),
    ]));
}

#[test]
fn the_mode_switches_between_agent_and_ide() {
    let node = Node::new();
    two(&node, "running");
    let mut app = start(&node);
    app.wait_for("text:Agent mode").unwrap();
    app.wait_for("text:Spawn").unwrap();

    app.press("text:IDE").unwrap();
    // IDE mode: the rail's Agents with its Running section; the tabs in the top bar.
    app.wait_for("text:AGENTS").unwrap();
    app.wait_for("text:Running").unwrap();
    app.wait_for_gone("text:Agent mode", GONE).unwrap();
    app.wait_for_gone("text:Spawn", GONE).unwrap();

    app.press("text:Agent").unwrap();
    app.wait_for("text:Agent mode").unwrap();
    app.wait_for("text:Spawn").unwrap();
    app.wait_for_gone("text:AGENTS", GONE).unwrap();
}

#[test]
fn the_sidebar_button_folds_the_rail_and_opens_it_again() {
    let node = Node::new();
    two(&node, "running");
    let mut app = start(&node);
    app.wait_for("text:Spawn").unwrap();
    app.press(&bar_icon(&app, SIDEBAR)).unwrap();
    app.wait_for_gone("text:Spawn", GONE).unwrap();
    app.wait_for_gone("text:claude · alpha", GONE).unwrap();
    app.press(&bar_icon(&app, SIDEBAR)).unwrap();
    app.wait_for("text:Spawn").unwrap();
    app.wait_for("text:claude · alpha").unwrap();
}

#[test]
fn next_and_previous_session_go_round_the_tabs() {
    let node = Node::new();
    two(&node, "running");
    let mut app = start(&node);
    // The session's line: its name, then its folder.
    app.wait_for("text:/^claude · alpha · C:/p/alpha$/").unwrap();
    app.press(&bar_icon(&app, NEXT)).unwrap();
    app.wait_for("text:/^claude · beta · C:/p/beta$/").unwrap();
    // Past the last, round to the first.
    app.press(&bar_icon(&app, NEXT)).unwrap();
    app.wait_for("text:/^claude · alpha · C:/p/alpha$/").unwrap();
    app.press(&bar_icon(&app, PREVIOUS)).unwrap();
    app.wait_for("text:/^claude · beta · C:/p/beta$/").unwrap();
}

#[test]
fn a_tab_pressed_is_shown() {
    let node = Node::new();
    two(&node, "running");
    let mut app = start(&node);
    app.wait_for("text:Spawn").unwrap();
    // Agent mode: the rail's row.
    app.press("text:claude · beta").unwrap();
    app.wait_for("text:/^claude · beta · C:/p/beta$/").unwrap();
    // IDE mode: the top bar's tab (the first of the two places that name it).
    app.press("text:IDE").unwrap();
    app.wait_for("text:AGENTS").unwrap();
    app.press("text:claude · alpha >> nth=0").unwrap();
    app.wait_for("text:C:/p/alpha").unwrap();
    app.wait_for_gone("text:C:/p/beta", GONE).unwrap();
}

#[test]
fn stop_asks_first_and_closes_the_terminal_only_after_yes() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · alpha", "C:/p/alpha", "running")]));
    let mut app = start(&node);
    app.wait_for("text:Stop").unwrap();

    // Cancel: nothing reaches the node, the agent stays.
    app.press("text:Stop").unwrap();
    app.wait_for("text:Stop claude · alpha?").unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Stop claude · alpha?", GONE).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);

    // Yes: the node closes it, and its tab goes.
    app.press("text:Stop").unwrap();
    app.wait_for("text:Stop claude · alpha?").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
    app.press("text:Stop and close").unwrap();
    let close = node.wait_call(&mut app, "request:terminal.close", |_| true);
    assert_eq!(close["terminal"], "t-01");
    app.wait_for_gone("text:claude · alpha", GONE).unwrap();
}

#[test]
fn the_bell_lists_who_needs_you_and_a_press_goes_there() {
    let node = Node::new();
    two(&node, "needs-you");
    let mut app = start(&node);
    // The shell opens on the agent that waits; the person goes to the other one.
    app.wait_for("text:/^claude · beta · C:/p/beta$/").unwrap();
    app.press("text:claude · alpha").unwrap();
    app.wait_for("text:/^claude · alpha · C:/p/alpha$/").unwrap();

    app.press(&bar_icon(&app, BELL)).unwrap();
    app.wait_for("text:NEEDS YOU").unwrap();
    app.wait_for("text:/A permission or a question · beta/").unwrap();
    app.press("text:/A permission or a question · beta/").unwrap();
    app.wait_for_gone("text:NEEDS YOU", GONE).unwrap();
    app.wait_for("text:/^claude · beta · C:/p/beta$/").unwrap();
}

#[test]
fn the_bars_count_what_runs_and_what_waits() {
    let node = Node::new();
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
        agent("t-02", "claude · beta", "C:/p/beta", "needs-you"),
        agent("t-03", "claude · gamma", "C:/p/gamma", "exited"),
    ]));
    let mut app = start(&node);
    // The status bar: running (not counting the one that waits), waiting, the agents, the machines.
    app.wait_for("text:1 running").unwrap();
    app.wait_for("text:1 need attention").unwrap();
    app.wait_for("text:0 projects · 3 agents").unwrap();
    app.wait_for("text:1/1 machine").unwrap();
    // The top bar: every live agent, and the one that waits.
    app.wait_for("text:/2 agents running/").unwrap();
    app.wait_for("text:/1 need you/").unwrap();
}
