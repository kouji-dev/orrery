//! Settings › Your agent (decision 0213, boards `#settings-agent` and `#agent-ask-first`): what stands now, the first
//! yes and what it writes, the choices, and nothing asked of the host before the page opens.

use crate::common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use nsh_core::{Points, Size};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// `orrery.ask.status { check? }` as `agent_ask.rs` answers it: `ready` is there only when its program was run, with
/// `check: true` for every agent, left out for the one named, with `false` for none.
struct Ask {
    status: Arc<Mutex<Value>>,
    calls: Arc<Mutex<Vec<(String, Value)>>>,
}
impl Ask {
    fn new(node: &Node, status: Value) -> Self {
        let me = Self {
            status: Arc::new(Mutex::new(status)),
            calls: Arc::default(),
        };
        for name in ["ask.status", "ask.again"] {
            let (status, calls) = (me.status.clone(), me.calls.clone());
            node.channel.handle(format!("orrery.{name}"), move |call| {
                let check = call.data()["check"].clone();
                calls.lock().unwrap().push((name.to_owned(), check.clone()));
                let mut says = status.lock().unwrap().clone();
                if check == false || (check.is_null() && says["on"] == false) {
                    for c in says["candidates"].as_array_mut().unwrap() {
                        c.as_object_mut().unwrap().remove("ready");
                    }
                }
                call.reply(Ok(if name == "ask.again" { json!({}) } else { says }));
            });
        }
        me
    }
}

/// Claude Code with `more` over it, and Codex that cannot be asked. Not `on`: nobody ever said yes, so no agent is named.
fn status(on: bool, more: Value) -> Value {
    let mut claude = json!({
        "id": "claude", "title": "Claude Code", "ext": "claude-code", "command": "claude", "canAsk": true, "checked": true,
        "installed": true, "ready": "yes", "sendsTo": "Anthropic", "install": "https://example.test/claude",
        "models": ["haiku", "opus"], "efforts": ["low", "high"],
        "tiers": { "simple": { "model": "haiku", "effort": "low" }, "intelligent": { "model": "opus", "effort": "high" } },
    });
    for (k, v) in more.as_object().unwrap() {
        claude[k] = v.clone();
    }
    json!({
        "on": on, "agent": on.then_some("claude"), "lines": "finish", "tiers": { "simple": {}, "intelligent": {} },
        "candidates": [claude, { "id": "codex", "title": "Codex", "ext": "codex", "command": "codex", "canAsk": false, "checked": true }],
    })
}

fn open(node: &Node, size: (f32, f32)) -> Headless {
    let mut app = start_with(node, |config| {
        config.viewport = Size::new(Points(size.0), Points(size.1));
    });
    ready(&mut app);
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^Your agent$/ >> nth=0").unwrap();
    app.wait_for("text:[new-session.ask] on").unwrap();
    app
}
const WIDE: (f32, f32) = (1280.0, 800.0);

fn written(node: &Node) -> Vec<(String, String)> {
    node.calls("setting")
        .iter()
        .map(|d| {
            let key: Vec<&str> = d["key"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            (key.join("."), d["value"].as_str().unwrap().to_owned())
        })
        .collect()
}

#[test]
fn your_agent_shows_ready_none_signed_out_and_paused() {
    let mut paused = status(true, json!({}));
    paused["paused"] = json!({ "until": "2026-12-30T14:41:00+01:00", "said": "You’ve hit your limit · resets 5pm." });
    let mut slip = status(false, json!({}));
    slip["trouble"] = json!("`lines` is soon: nothing is asked until you fix or remove it");
    let goes = "Text goes to Anthropic, on your own sign-in.";
    for (says, first, then) in [
        (status(true, json!({})), "/signed in/", goes),
        (
            status(true, json!({ "key": "ANTHROPIC_API_KEY" })),
            "/signed in/",
            "/on the API key in ANTHROPIC_API_KEY/",
        ),
        (status(true, json!({ "ready": null })), "/Checking…/", goes),
        (
            status(true, json!({ "ready": "silent" })),
            "/did not answer when asked/",
            "/asks again the next time/",
        ),
        (
            status(true, json!({ "ready": "no" })),
            "/Claude Code is signed out/",
            "claude",
        ),
        (
            status(true, json!({ "installed": false })),
            "/No agent can answer yet/",
            "How to install",
        ),
        (status(false, json!({})), "/Nothing is asked/", "Off"),
        (paused, "/Stopped asking after 3 failures/", "Try again"),
        (slip, "/`lines` is soon/", "/nothing here can change/"),
    ] {
        let node = Node::new();
        Ask::new(&node, says);
        let mut app = open(&node, WIDE);
        app.wait_for(&format!("text:{first}")).unwrap();
        app.wait_for(&format!("text:{then}")).unwrap();
        assert!(written(&node).is_empty(), "opening the page writes nothing");
    }
}

#[test]
fn nothing_is_asked_of_the_host_before_the_page_opens() {
    let node = Node::new();
    let ask = Ask::new(&node, status(false, json!({})));
    let mut app = start(&node);
    ready(&mut app);
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert!(ask.calls.lock().unwrap().is_empty());
}

/// Before the yes the page runs no agent's program; the dialog does, to know who is here.
#[test]
fn no_program_runs_before_the_dialog_opens() {
    let node = Node::new();
    let ask = Ask::new(&node, status(false, json!({})));
    let mut app = open(&node, WIDE);
    app.wait_for("text:Off").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    let heard = || std::mem::take(&mut *ask.calls.lock().unwrap());
    let before = heard();
    assert!(
        !before.is_empty() && before.iter().all(|c| c.1 == false),
        "{before:?}"
    );
    // It turns out not to be here: the dialog says so and takes no yes.
    *ask.status.lock().unwrap() = status(false, json!({ "installed": false }));
    app.press("text:Off").unwrap();
    app.wait_for("text:/^Claude Code is not on this computer/")
        .unwrap();
    assert_eq!(heard(), [("ask.status".to_owned(), json!(true))]);
    app.press("text:Use Claude Code").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(written(&node).is_empty());
}

/// The agent chosen is gone: the box says it, its two kinds of work do not say it again.
#[test]
fn an_agent_that_is_gone_is_said_once() {
    let node = Node::new();
    let mut says = status(true, json!({ "installed": false }));
    let mut other = says["candidates"][0].clone();
    other["id"] = json!("mine");
    other["title"] = json!("Mine");
    other["installed"] = json!(true);
    says["candidates"].as_array_mut().unwrap().push(other);
    let gone = "Claude Code is not on this computer";
    says["problems"] = json!({ "simple": gone, "intelligent": gone });
    Ask::new(&node, says);
    let mut app = open(&node, WIDE);
    app.wait_for("text:/^Claude Code cannot answer/").unwrap();
    app.wait_for("text:Hard work").unwrap();
    assert!(app.screen().id(&format!("text:/{gone}/")).is_err());
}

#[test]
fn the_first_yes_says_who_pays_and_when_and_writes_the_switch_last() {
    let node = Node::new();
    let ask = Ask::new(&node, status(false, json!({ "key": "ANTHROPIC_API_KEY" })));
    let mut app = open(&node, WIDE);
    app.wait_for("text:Off").unwrap();
    let title = "text:Let Claude Code describe folders and sessions?";
    assert!(
        !app.screen().matches(title).unwrap(),
        "it never opens by itself"
    );
    app.press("text:Off").unwrap();
    app.wait_for(title).unwrap();
    app.wait_for("text:/^It gets the first prompt and the last answer of a session/")
        .unwrap();
    app.wait_for("text:/^They go to Anthropic, those of a Codex session too/")
        .unwrap();
    app.wait_for("text:/^The API key in ANTHROPIC_API_KEY pays for it, not your plan/")
        .unwrap();
    // From Settings it starts on what the page says.
    app.wait_for("text:When an agent finishes or asks").unwrap();
    assert!(written(&node).is_empty());
    *ask.status.lock().unwrap() = status(true, json!({ "key": "ANTHROPIC_API_KEY" }));
    app.press("text:Use Claude Code").unwrap();
    app.wait_for_gone(title, GONE).unwrap();
    app.wait_for("text:/signed in/").unwrap();
    assert_eq!(
        written(&node),
        [
            ("new-session.ask.lines".into(), "finish".into()),
            ("new-session.ask.agent".into(), "claude".into()),
            ("new-session.ask.on".into(), "true".into())
        ]
    );
}

#[test]
fn cancel_and_escape_write_nothing_and_settings_stays() {
    let node = Node::new();
    Ask::new(&node, status(false, json!({})));
    let mut app = open(&node, WIDE);
    for close in ["Cancel", "escape"] {
        app.press("text:Off").unwrap();
        app.wait_for("text:Use Claude Code").unwrap();
        match close {
            "Cancel" => app.press("text:Cancel").unwrap(),
            key => app.press_key(key).unwrap(),
        }
        app.wait_for_gone("text:Use Claude Code", GONE).unwrap();
        app.wait_for("text:[new-session.ask] on").unwrap();
    }
    assert!(written(&node).is_empty());
}

#[test]
fn a_write_the_host_refuses_keeps_the_dialog_and_says_why() {
    let node = Node::new();
    Ask::new(&node, status(false, json!({})));
    node.on("setting", |_| {
        Err(refused(
            "config-ade.toml is read-only",
            "Make it writable, then try again.",
        ))
    });
    let mut app = open(&node, WIDE);
    app.press("text:Off").unwrap();
    app.press("text:Use Claude Code").unwrap();
    app.wait_for("text:/read-only. Make it writable/").unwrap();
    assert_eq!(
        written(&node).len(),
        1,
        "the switch is not written after a refusal"
    );
}

#[test]
fn the_choices_and_try_again_reach_the_host() {
    let node = Node::new();
    let mut says = status(true, json!({}));
    says["paused"] = json!({ "until": "2026-12-30T14:41:00+01:00", "said": "offline" });
    let ask = Ask::new(&node, says);
    let mut app = open(&node, WIDE);
    app.wait_for("text:Codex cannot answer without tools yet.")
        .unwrap();
    app.press("label:Simple work: Model").unwrap();
    app.press("label:opus").unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["new-session", "ask", "simple", "model"]) && d["value"] == "opus"
    });
    app.press("label:When it writes them").unwrap();
    app.press("label:Only when I ask").unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["new-session", "ask", "lines"]) && d["value"] == "never"
    });
    app.press("text:Try again").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(ask.calls.lock().unwrap().iter().any(|c| c.0 == "ask.again"));
}

/// 640 by 400: the page is 358 wide, a tier's three choices one under the other.
#[test]
fn your_agent_fits_the_smallest_window() {
    let node = Node::new();
    Ask::new(&node, status(true, json!({})));
    let mut app = open(&node, (640.0, 400.0));
    app.wait_for("text:/signed in/").unwrap();
    let (agent, model) = (
        rect(&app, "label:Simple work: Agent"),
        rect(&app, "label:Simple work: Model"),
    );
    assert!(model.y > agent.y);
    for label in [
        "label:Simple work: Agent",
        "label:When it writes them",
        "text:On",
    ] {
        let r = rect(&app, label);
        assert!(
            r.x + r.w <= 640.0 - 16.0 - 18.0,
            "{label} ends at {}",
            r.x + r.w
        );
    }
}
