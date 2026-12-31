//! The window's start (board `#boot`): the boot screen shows before the node answers, says each step as the code
//! that does it reports it (the host's `boot` event, then the shell's sessions, terminals and views), says what to
//! do when the node fails and starts again on Retry, then hands over to the shell with its sessions. The host's
//! side (`src/boot.rs`) is played here by the fake: `orrery.boot` answers, `boot` events move it on.

use crate::common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_engine::HostCall;
use nsh_testing::Headless;
use serde_json::{Value, json};

fn loading(step: &str, seq: u64) -> Value {
    json!({ "phase": "loading", "step": step, "seq": seq })
}

fn failed(seq: u64) -> Value {
    json!({ "phase": "failed", "what": "Could not reach the node at ws://127.0.0.1:7400/ws (refused).", "fix": "Start it with `orrery node up`. Then press Retry.", "seq": seq })
}

/// Two sessions in the open folder `home`, each running; `[[tabs]]` holds them.
fn two(node: &Node) {
    let (folders, list) = homed(
        json!([{ "name": "claude · alpha", "run": "claude" }, { "name": "claude · beta", "run": "claude" }]),
    );
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": folders.clone(), "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.channel.handle("orrery.tabs", |call| {
        call.resolve(json!({ "tabs": [{ "panes": ["claude · alpha"], "shown": true }, { "panes": ["claude · beta"] }], "dropped": [] }))
    });
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
        agent("t-02", "claude · beta", "C:/p/beta", "running"),
    ]));
}

/// The first output after an attach: the terminal is back.
fn snapshot(node: &Node, id: &str) {
    let _ = node.channel.send(
        "terminal.output",
        json!({ "terminal": id, "seq": 1, "text": "", "reset": true }),
    );
}

/// The boot as the host starts it: at `service`, nothing more until the test says.
fn booting(node: &Node) {
    node.answer("boot", loading("service", 1));
}

#[test]
fn the_boot_screen_shows_before_the_node_answers_and_the_shell_waits() {
    let node = Node::new();
    booting(&node);
    two(&node);
    let mut app = start(&node);
    app.wait_for("text:Finding the service…").unwrap();
    app.wait_for("text:Orrery").unwrap();
    // The shell's own start has not begun: no session read, no terminal listed, no view window placed.
    node.never(&mut app, "sessions", |_| true);
    node.never(&mut app, "request:terminal.list", |_| true);
    assert!(
        node.calls("blocks")
            .iter()
            .all(|b| b["blocks"].as_array().is_none_or(Vec::is_empty))
    );
}

#[test]
fn each_step_says_its_line_in_order_then_the_shell_takes_over_with_its_sessions() {
    let node = Node::new();
    booting(&node);
    two(&node);
    // The sessions answer only when the test lets them: the line is seen.
    let held: Arc<Mutex<Option<HostCall>>> = Arc::default();
    let h = Arc::clone(&held);
    node.channel.handle("orrery.sessions", move |call| {
        *h.lock().unwrap() = Some(call)
    });
    let mut app = start(&node);
    app.wait_for("text:Finding the service…").unwrap();
    for (seq, step, line) in [
        (2, "starting", "Starting the service…"),
        (3, "connecting", "Connecting…"),
    ] {
        node.channel.send("boot", loading(step, seq)).unwrap();
        app.wait_for(&format!("text:{line}")).unwrap();
    }
    // An answer older than what the shell has heard is not taken back.
    node.channel.send("boot", loading("service", 1)).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(app.shows("Connecting…"));

    node.channel
        .send("boot", json!({ "phase": "ready", "seq": 4 }))
        .unwrap();
    app.wait_for("text:Reading your sessions…").unwrap();
    let call = loop {
        if let Some(c) = held.lock().unwrap().take() {
            break c;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    };
    call.resolve(json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": [{ "name": "claude · alpha", "folder": "home", "run": "claude" }, { "name": "claude · beta", "folder": "home", "run": "claude" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    // Each running terminal is back once its snapshot comes: counted, one by one.
    app.wait_for("text:Restoring 0 of 2 sessions…").unwrap();
    snapshot(&node, "t-01");
    app.wait_for("text:Restoring 1 of 2 sessions…").unwrap();
    // Under the boot screen no view's window is placed.
    assert!(
        node.calls("blocks")
            .iter()
            .all(|b| b["blocks"].as_array().is_none_or(Vec::is_empty))
    );
    snapshot(&node, "t-02");
    // The views are listed (`[]` here): the hand-over. The boot screen fades; the shell shows its sessions.
    app.wait_for_gone("text:/Restoring/", Duration::from_secs(3))
        .unwrap();
    app.wait_for("label:Pane claude · alpha").unwrap();
    app.wait_for_gone("text:/sessions…$/", Duration::from_secs(3))
        .unwrap();
}

#[test]
fn a_failed_start_says_what_and_the_fix_with_three_buttons_and_retry_recovers() {
    let node = Node::new();
    node.answer("boot", failed(3));
    two(&node);
    let mut app = start(&node);
    app.wait_for("text:Could not reach the node at ws://127.0.0.1:7400/ws (refused).")
        .unwrap();
    app.wait_for("text:/orrery node up/").unwrap();
    for button in ["Retry", "Open the log file", "Quit"] {
        app.wait_for(&format!("text:{button}")).unwrap();
    }
    app.press("text:Open the log file").unwrap();
    node.wait_call(&mut app, "openLog", |_| true);
    app.press("text:Retry").unwrap();
    node.wait_call(&mut app, "bootRetry", |_| true);
    // Started again without a restart: the first step again, then the node is there.
    app.wait_for("text:Finding the service…").unwrap();
    node.channel.send("boot", loading("connecting", 4)).unwrap();
    app.wait_for("text:Connecting…").unwrap();
    node.channel
        .send("boot", json!({ "phase": "ready", "seq": 5 }))
        .unwrap();
    snapshot(&node, "t-01");
    snapshot(&node, "t-02");
    app.wait_for("label:Pane claude · alpha").unwrap();
}

/// Frame 04b: a service from an older Orrery runs here. One line, what it costs, Restart; then the start goes on.
#[test]
fn an_older_service_asks_to_restart_it_and_restart_goes_on() {
    let node = Node::new();
    node.answer("boot", json!({ "phase": "old", "sessions": 1, "seq": 3 }));
    two(&node);
    let mut app = start(&node);
    app.wait_for("text:Orrery needs to restart its background service.")
        .unwrap();
    app.wait_for("text:1 running session will end.").unwrap();
    for button in ["Restart", "Open the log file", "Quit"] {
        app.wait_for(&format!("text:{button}")).unwrap();
    }
    app.press("text:Restart").unwrap();
    node.wait_call(&mut app, "bootRestart", |_| true);
    app.wait_for("text:Updating the background service…")
        .unwrap();
    node.channel.send("boot", loading("starting", 4)).unwrap();
    app.wait_for("text:Starting the service…").unwrap();
    node.channel
        .send("boot", json!({ "phase": "ready", "seq": 5 }))
        .unwrap();
    snapshot(&node, "t-01");
    snapshot(&node, "t-02");
    app.wait_for("label:Pane claude · alpha").unwrap();
}

/// Frame 04e, the first check of a start: the `orrery` the app runs is missing or too old. No Retry: Download.
#[test]
fn an_orrery_too_old_for_the_app_asks_to_download_the_latest() {
    let node = Node::new();
    node.answer("boot", json!({ "phase": "outdated", "seq": 2 }));
    let mut app = start(&node);
    app.wait_for("text:Orrery needs an update to start.")
        .unwrap();
    app.wait_for("text:/Download the latest version/").unwrap();
    for button in ["Download", "Open the log file", "Quit"] {
        app.wait_for(&format!("text:{button}")).unwrap();
    }
    app.press("text:Quit").unwrap();
    node.wait_call(&mut app, "quit", |_| true);
}

/// The count unknown (the older service would not say): the words still say what is lost.
#[test]
fn an_older_service_that_does_not_say_its_sessions_still_asks() {
    let node = Node::new();
    node.answer(
        "boot",
        json!({ "phase": "old", "sessions": null, "seq": 2 }),
    );
    let mut app = start(&node);
    app.wait_for("text:Running sessions will end.").unwrap();
    app.wait_for("text:Restart").unwrap();
}

#[test]
fn quit_on_a_failed_start_quits() {
    let node = Node::new();
    node.answer("boot", failed(2));
    let mut app = start(&node);
    app.wait_for("text:Quit").unwrap();
    app.press("text:Quit").unwrap();
    node.wait_call(&mut app, "quit", |_| true);
}

#[test]
fn one_step_past_five_seconds_says_so_and_offers_the_log() {
    let node = Node::new();
    booting(&node);
    let mut app: Headless = start_with(&node, |config| {
        config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::now());
    });
    node.channel.send("boot", loading("starting", 2)).unwrap();
    app.run_for(Duration::from_millis(500)).unwrap();
    assert!(app.shows("Starting the service…"));
    assert!(!app.shows("Open the log file"));
    app.run_for(Duration::from_secs(6)).unwrap();
    assert!(
        app.shows("Open the log file"),
        "no log offered after 6 s on one step"
    );
    assert!(
        !app.shows("Starting the service…"),
        "the slow line says what it waits for instead"
    );
}

#[test]
fn with_no_colour_the_boot_screen_reads_by_its_words() {
    let node = Node::new();
    let mut params = node.channel.params();
    params.insert("mono".into(), json!(true));
    node.channel.set_params(params);
    node.answer("boot", failed(2));
    let mut app = start(&node);
    app.wait_for("text:Could not reach the node at ws://127.0.0.1:7400/ws (refused).")
        .unwrap();
    for button in ["Retry", "Open the log file", "Quit"] {
        app.wait_for(&format!("text:{button}")).unwrap();
    }
}

#[test]
fn a_host_with_no_boot_opens_the_shell_at_once() {
    // `orrery.boot` answers `null` (the fake's default): no boot screen, as every other test here starts.
    let node = Node::new();
    two(&node);
    let mut app = start(&node);
    app.wait_for("label:Pane claude · alpha").unwrap();
    assert!(!app.shows("Finding the service…"));
}

#[test]
fn the_caption_buttons_are_there_during_boot_and_a_close_quits_once() {
    let node = Node::new();
    booting(&node);
    let mut app = start_desktop(&node);
    app.wait_for("text:Finding the service…").unwrap();
    for b in ["label:Minimize", "label:Maximize", "label:Close"] {
        app.wait_for(b).unwrap();
    }
    // No app to ask yet: the close quits, and only once.
    app.press("label:Close").unwrap();
    node.wait_call(&mut app, "quit", |_| true);
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(node.calls("quit").len(), 1);
    // The system's close (Alt+F4) too, once more: one listener whatever is mounted.
    app.press_window_close("main").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(node.calls("quit").len(), 2);
}

/// An older service holding a working agent (decision 0180): the restart waits, and the top bar says so for as long
/// as it holds, with Restart now, which restarts it at once.
#[test]
fn an_older_service_shows_a_lasting_chip_with_restart_now() {
    let node = Node::new();
    node.answer("boot", json!({ "phase": "ready", "older": true, "seq": 1 }));
    let (folders, list) = homed(json!([{ "name": "claude · alpha", "run": "claude" }]));
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": folders.clone(), "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.terminals(json!([agent(
        "t-01",
        "claude · alpha",
        "C:/p/alpha",
        "working"
    )]));
    // The fake node has no `orrery.heal` (an unanswered call is not logged): the restart's note, kept here.
    let heal: Arc<Mutex<Vec<Value>>> = Arc::default();
    let h = Arc::clone(&heal);
    node.channel.handle("orrery.heal", move |call| {
        h.lock().unwrap().push(call.data().clone());
        call.resolve(Value::Null);
    });
    let mut app = start(&node);
    app.wait_for("text:/Restoring/").unwrap();
    snapshot(&node, "t-01");
    app.wait_for_gone("text:/Restoring/", Duration::from_secs(3))
        .unwrap();
    app.wait_for("text:Service is older · waiting for 1 agent")
        .unwrap();
    // Still there well past the footer line's few seconds.
    app.wait(Duration::from_secs(7)).unwrap();
    assert!(
        app.shows("Service is older · waiting for 1 agent"),
        "the chip went while the service is still older"
    );
    assert!(
        heal.lock().unwrap().is_empty(),
        "it restarted without waiting"
    );
    app.press("label:Restart now").unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(3);
    while !heal.lock().unwrap().iter().any(|d| d["op"] == "read") {
        assert!(
            std::time::Instant::now() < end,
            "Restart now did not start the restart"
        );
        app.wait(Duration::from_millis(50)).unwrap();
    }
}

/// A replace that ends on an Orrery too old for the app (after an app update): the footer says so with its fix, and
/// the heal lets go, so a second Restart asks the host to replace again instead of doing nothing.
#[test]
fn a_replace_that_ends_outdated_says_so_and_restart_works_again() {
    let node = Node::new();
    node.answer("boot", json!({ "phase": "ready", "older": true, "seq": 1 }));
    let (folders, list) = homed(json!([{ "name": "claude · alpha", "run": "claude" }]));
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": folders.clone(), "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.terminals(json!([agent(
        "t-01",
        "claude · alpha",
        "C:/p/alpha",
        "working"
    )]));
    // The note on disk, as the host keeps it: written, read back, cleared.
    let note: Arc<Mutex<Value>> = Arc::new(Mutex::new(Value::Null));
    let n = Arc::clone(&note);
    node.channel.handle("orrery.heal", move |call| {
        let d = call.data().clone();
        let mut kept = n.lock().unwrap();
        match d["op"].as_str() {
            Some("write") => *kept = d["note"].clone(),
            Some("clear") => *kept = Value::Null,
            _ => {}
        }
        call.resolve(kept.clone());
    });
    let replaces: Arc<Mutex<u32>> = Arc::default();
    let r = Arc::clone(&replaces);
    node.channel.handle("orrery.bootReplace", move |call| {
        *r.lock().unwrap() += 1;
        call.resolve(Value::Null);
    });
    let waits = |app: &mut Headless, n: u32, what: &str| {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while *replaces.lock().unwrap() < n {
            assert!(std::time::Instant::now() < end, "{what}");
            app.wait(Duration::from_millis(50)).unwrap();
        }
    };
    let mut app = start(&node);
    app.wait_for("text:/Restoring/").unwrap();
    snapshot(&node, "t-01");
    // The restoring cover is over the chip until it goes.
    app.wait_for_gone("text:/Restoring/", Duration::from_secs(3))
        .unwrap();
    app.wait_for("text:Service is older · waiting for 1 agent")
        .unwrap();
    // The session's pane settles over the strip for a moment after the restore: press once the chip is clear.
    let end = std::time::Instant::now() + Duration::from_secs(8);
    while app.press("label:Restart now").is_err() {
        assert!(
            std::time::Instant::now() < end,
            "Restart now stayed covered"
        );
        app.wait(Duration::from_millis(200)).unwrap();
    }
    waits(&mut app, 1, "Restart now did not ask for a replace");
    // The host's start ends on an `orrery` too old for this app.
    let _ = node
        .channel
        .send("boot", json!({ "phase": "outdated", "seq": 2 }));
    app.wait_for("text:/Orrery needs an update to start/")
        .unwrap();
    // Restart asked again (the palette's `restart-service`, here as the dev line that runs it): the heal is no
    // longer stuck.
    let _ = node
        .channel
        .send("dev.run", json!({ "line": "restart-service" }));
    waits(&mut app, 2, "a second Restart did nothing");
}

/// One extension installed at 0.2.0 that the list has at 0.2.1, asking for nothing new.
fn files_has_an_update(node: &Node) {
    node.answer("extensions", json!({ "installed": [{ "id": "files", "title": "Files", "description": "", "version": "0.2.0", "requires": [{ "aspect": "read", "scope": true }] }], "broken": [] }));
    node.answer("browse", json!([{ "id": "files", "name": "Files", "version": "0.2.0", "update": "0.2.1", "installed": true, "capabilities": ["read"] }]));
}

/// The last step of a start (`[updates] extensions`, on unless set): the installed extension the list has a newer
/// version of is updated, the line names it, and the shell opens once it is placed.
#[test]
fn a_start_updates_an_extension_and_says_which() {
    let node = Node::new();
    node.answer("boot", json!({ "phase": "ready", "seq": 1 }));
    files_has_an_update(&node);
    let held: Arc<Mutex<Option<HostCall>>> = Arc::default();
    let h = Arc::clone(&held);
    node.channel.handle("orrery.install", move |call| {
        *h.lock().unwrap() = Some(call)
    });
    let mut app = start(&node);
    app.wait_for("text:Updating Files 0.2.1…").unwrap();
    let call = held.lock().unwrap().take().expect("the install was asked");
    assert_eq!(call.data()["id"], "files");
    call.resolve(json!({ "text": "done" }));
    app.wait_for_gone("text:/Updating/", Duration::from_secs(3))
        .unwrap();
}

/// `[updates] extensions = false`: nothing is installed at a start, nor while the setting is not known.
#[test]
fn with_extension_updates_off_a_start_installs_nothing() {
    let mut off = about();
    off["updates"]["extensions"] = json!(false);
    installs_nothing(off);
    installs_nothing(Value::Null);
}

fn installs_nothing(about: Value) {
    let node = Node::new();
    node.answer("boot", json!({ "phase": "ready", "seq": 1 }));
    files_has_an_update(&node);
    node.answer("about", about);
    let asked: Arc<Mutex<bool>> = Arc::default();
    let a = Arc::clone(&asked);
    node.channel.handle("orrery.install", move |call| {
        *a.lock().unwrap() = true;
        call.resolve(json!({ "text": "done" }));
    });
    let mut app = start(&node);
    app.wait(Duration::from_millis(1500)).unwrap();
    assert!(
        !*asked.lock().unwrap(),
        "an extension was updated with the setting off"
    );
    assert!(!app.shows("Updating Files 0.2.1…"));
}
