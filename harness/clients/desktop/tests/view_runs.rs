//! What an extension's view asks of the shell with `run(...)` and `openTab(...)`, as the host relays it: a prompt sent
//! to an agent only after the person's yes, a saved agent opened at once, an entry removed, and the refusals with
//! their fix. A fake node and host; nothing is typed anywhere real.

mod common;

use common::{Node, agent, start, view};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// The shell with one agent's terminal, `t-01`, and what `with` sets on the host before it starts.
fn opened(with: impl FnOnce(&Node)) -> (Node, Headless) {
    let node = Node::new();
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    with(&node);
    let mut app = start(&node);
    node.wait_call(&mut app, "request", |d| {
        d["t"] == "terminal.attach" && d["terminal"] == "t-01"
    });
    (node, app)
}

fn ask(app: &mut Headless, id: &str, ask: Value) {
    app.send_host_event(
        "view.ask",
        json!({ "key": "review:panel", "ext": "review", "id": id, "ask": ask }),
    )
    .unwrap();
}

/// A view's `run(name, args)`, and what the shell answers.
fn run(node: &Node, app: &mut Headless, id: &str, name: &str, args: Value) -> Value {
    ask(app, id, json!({ "op": "run", "name": name, "args": args }));
    answer(node, app, id)
}

fn answer(node: &Node, app: &mut Headless, id: &str) -> Value {
    node.wait_call(app, "answer", |d| d["id"] == id)
}

fn has(v: &Value, words: &str) -> bool {
    v.as_str().is_some_and(|s| s.contains(words))
}

/// Decision 0153: `agent.send` types nothing until the person says yes in a dialog the app draws; Cancel answers a
/// refusal; "Always" holds for that extension; an unknown agent is refused at once.
#[test]
fn agent_send_asks_the_person_first_then_pastes_and_enter() {
    let (node, mut app) = opened(|_| {});
    let send = |text: &str| json!({ "op": "run", "name": "agent.send", "args": ["t-01", text] });
    let pasted = |text: &str| {
        node.calls("input").iter().any(|d| {
            d["terminal"] == "t-01" && d["text"] == format!("\u{1b}[200~{text}\u{1b}[201~\r")
        })
    };

    ask(&mut app, "a1", send("fix the review comments"));
    app.wait_for("text:Send to claude · shop?").unwrap();
    node.never(&mut app, "answer", |d| d["id"] == "a1");
    assert!(
        !pasted("fix the review comments"),
        "nothing typed before yes"
    );
    app.press("text:Send").unwrap();
    assert_eq!(answer(&node, &mut app, "a1")["ok"], true);
    assert!(pasted("fix the review comments"));

    ask(&mut app, "a2", send("drop the table"));
    app.wait_for("text:Send to claude · shop?").unwrap();
    app.press("text:Cancel").unwrap();
    let a = answer(&node, &mut app, "a2");
    assert!(
        a["ok"] == false && has(&a["refused"]["why"], "declined"),
        "{a}"
    );
    assert!(!pasted("drop the table"));

    // Always for review: this one and the next go without a dialog.
    ask(&mut app, "a3", send("first"));
    app.wait_for("text:Send to claude · shop?").unwrap();
    app.press("text:Always for review").unwrap();
    assert_eq!(answer(&node, &mut app, "a3")["ok"], true);
    ask(&mut app, "a4", send("second"));
    assert_eq!(answer(&node, &mut app, "a4")["ok"], true);
    assert!(pasted("second"));

    let a = run(
        &node,
        &mut app,
        "a5",
        "agent.send",
        json!(["t-99", "hi"]),
    );
    assert!(
        a["ok"] == false
            && has(&a["refused"]["why"], "t-99")
            && has(&a["refused"]["fix"], "agents()"),
        "{a}"
    );
}

fn saved(launcher: &str, missing: bool) -> Value {
    json!({ "projects": [], "savedAgents": [{ "name": "checkout-fix", "project": "shop", "launcher": launcher,
        "folder": "C:/w/checkout-fix", "branch": "feat/checkout-fix", "session": true, "missing": missing }] })
}

/// Decision 0162 §1: `agent.open saved:<name>` opens it at once, its session going on; `new` starts a new one.
#[test]
fn a_view_opens_a_saved_agent_at_once_resumed_or_with_a_new_session() {
    let (node, mut app) = opened(|n| n.answer("saved", saved("claude", false)));
    let a = run(
        &node,
        &mut app,
        "s1",
        "agent.open",
        json!(["saved:checkout-fix"]),
    );
    assert!(a["ok"] == true && a["value"]["resumed"] == true, "{a}");
    let first = &node.calls("request:terminal.open")[0];
    assert_eq!(
        (first["command"].as_str(), first["cwd"].as_str()),
        (Some("claude"), Some("C:/w/checkout-fix"))
    );
    // The host puts the session in; the shell sends the name and the launcher's template only.
    assert_eq!(first["saved"], "checkout-fix");
    assert_eq!(first["resume"], json!(["--resume", "{session}"]));

    let a = run(
        &node,
        &mut app,
        "s2",
        "agent.open",
        json!(["saved:checkout-fix", "new"]),
    );
    assert!(a["ok"] == true && a["value"]["resumed"] == false, "{a}");
    let second = &node.calls("request:terminal.open")[1];
    assert!(
        second.get("saved").is_none() && second.get("resume").is_none(),
        "a new session resumes nothing: {second}"
    );
    assert_eq!(second["cwd"], "C:/w/checkout-fix");
}

#[test]
fn a_saved_agent_that_cannot_open_is_refused_with_the_fix() {
    let (node, mut app) = opened(|n| n.answer("saved", saved("claude", true)));
    let open = |app: &mut Headless, id: &str, args: Value| run(&node, app, id, "agent.open", args);
    let a = open(&mut app, "s1", json!(["saved:checkout-fix"]));
    assert!(
        a["ok"] == false && has(&a["refused"]["why"], "its folder is gone"),
        "{a}"
    );
    let a = open(&mut app, "s2", json!(["saved:nobody"]));
    assert!(has(&a["refused"]["why"], "no saved agent nobody"), "{a}");
    let a = open(&mut app, "s3", json!([]));
    assert!(has(&a["error"], "agent.open takes a saved agent"), "{a}");
    node.answer("saved", saved("mytool", false));
    let a = open(&mut app, "s4", json!(["saved:checkout-fix"]));
    assert!(
        has(
            &a["refused"]["why"],
            "mytool has no launcher on this computer"
        ) && has(&a["refused"]["fix"], "install its extension"),
        "{a}"
    );
    assert!(node.calls("request:terminal.open").is_empty());
}

/// Decision 0162 §2: `saved.remove` asks the host to take the entry out of config-ade.toml.
#[test]
fn a_view_removes_a_saved_agent_or_a_project() {
    let (node, mut app) = opened(|_| {});
    let mut remove = |id: &str, args: Value| run(&node, &mut app, id, "saved.remove", args);
    assert_eq!(
        remove("r1", json!(["agent", "checkout-fix"]))["ok"],
        true
    );
    assert_eq!(remove("r2", json!(["project", "my shop"]))["ok"], true);
    let a = remove("r3", json!(["folder", "x"]));
    assert!(has(&a["error"], "saved.remove takes what and its name"));
    assert_eq!(
        node.calls("savedRemove"),
        [
            json!({ "kind": "agent", "name": "checkout-fix" }),
            json!({ "kind": "project", "name": "my shop" })
        ]
    );
}

#[test]
fn run_and_open_tab_answer_with_what_happened() {
    let (node, mut app) =
        opened(|n| n.answer("views", json!([view("review:panel", "Review", "tab")])));
    let a = run(&node, &mut app, "o1", "nope", json!(["x"]));
    assert!(
        a["ok"] == false && has(&a["error"], "`nope` is not a command"),
        "{a}"
    );
    ask(
        &mut app,
        "o2",
        json!({ "op": "openTab", "surface": "panel", "props": { "file": "src/a.rs" } }),
    );
    let a = answer(&node, &mut app, "o2");
    assert!(
        a["ok"] == true && a["value"]["tab"] == "view:review:panel",
        "{a}"
    );
    assert_eq!(
        node.calls("viewProps")[0],
        json!({ "key": "review:panel", "props": { "file": "src/a.rs" } })
    );
    ask(
        &mut app,
        "o3",
        json!({ "op": "openTab", "surface": "gone", "props": {} }),
    );
    assert_eq!(answer(&node, &mut app, "o3")["ok"], false);
}
