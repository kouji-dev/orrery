//! Add-ons' Kind and Sort picks, the Loaded switch, a linked folder's newer build, the selection and its batches, the
//! details, the remove that keeps the configuration, the keys and the list's states, over the list as
//! `orrery ext browse --json` gives it (`orrery-registry/src/browse.rs` `Row`).

use crate::common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_engine::HostCall;
use serde_json::json;

/// Anthropic installed and loaded, Ollama installed and turned off, Jira and Zed Notes listed only; Backlog a linked
/// folder whose newer build has the same version.
fn addons(node: &Node) -> nsh_testing::Headless {
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    node.answer(
        "browse",
        json!([
            { "id": "anthropic", "name": "Anthropic", "description": "Claude models through the Messages API.", "version": "0.3.0", "kinds": ["provider"], "groups": ["agent"], "author": "kouji-dev", "installed": true, "loaded": true, "builtin": true, "updated": "2026-09-01" },
            { "id": "ollama", "name": "Ollama", "description": "Local models served by Ollama.", "version": "0.3.0", "kinds": ["provider"], "groups": ["agent"], "installed": true, "loaded": false, "updated": "2026-08-01" },
            { "id": "jira", "name": "Jira", "description": "Jira issues as tools.", "version": "0.4.2", "kinds": ["tools"], "groups": ["agent"], "installed": false, "updated": "2026-11-20", "added": "2026-08-15", "source": "github:example/orrery-ext-jira", "npm": "@example/orrery-ext-jira", "keywords": ["mcp"], "capabilities": ["net", "spawn"] },
            { "id": "zed-notes", "name": "Zed Notes", "description": "Notes beside your agents.", "version": "1.0.0", "kinds": ["ui"], "groups": ["workspace"], "installed": false, "updated": "2026-11-30" },
            { "id": "backlog", "name": "Backlog", "description": "Tickets for each project.", "version": "0.1.0", "update": "0.1.0", "kinds": ["ui"], "groups": ["workspace"], "installed": true, "loaded": true },
        ]),
    );
    let mut app = start(node);
    app.wait_for("id:rail >> label:New session").unwrap();
    app.press(&bar_icon(&app, ADDONS)).unwrap();
    app.wait_for("text:Jira").unwrap();
    app
}

#[test]
fn the_kind_pick_keeps_the_rows_of_that_kind() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("text:Anthropic").unwrap();
    app.press("text:All kinds").unwrap();
    app.press("text:tools").unwrap();
    app.wait_for_gone("text:Anthropic", GONE).unwrap();
    app.wait_for("text:Jira").unwrap();

    // The loaded state is said in words; a linked folder's newer build does not say "to" its own version. A row's
    // acts are icons, found by their names: Update beside the new version, Install and Remove.
    app.press("text:tools").unwrap();
    app.press("text:All kinds").unwrap();
    app.wait_for("text:Unloaded").unwrap();
    app.wait_for("text:Loaded").unwrap();
    app.wait_for("text:↑ newer build").unwrap();
    app.wait_for("label:Update").unwrap();
    app.wait_for("label:Install").unwrap();
    app.wait_for("label:Remove").unwrap();
    // The board's small icon button: 22 points square, Install outlined and Remove not (both the same size).
    for act in [
        "label:Install >> nth=0",
        "label:Remove >> nth=0",
        "label:Update >> nth=0",
    ] {
        let r = rect(&app, act);
        assert!(
            (r.w - 22.0).abs() < 0.5 && (r.h - 22.0).abs() < 0.5,
            "{act} is {}x{}",
            r.w,
            r.h
        );
    }
    // "Comes with Orrery" is never cut: whole, and left of the row's switch.
    let badge = rect(&app, "text:Comes with Orrery");
    let switch = rect(&app, "label:Load Anthropic");
    assert!(
        badge.w > 90.0 && badge.x + badge.w <= switch.x,
        "the badge is cut: {} wide, ends at {}, the switch at {}",
        badge.w,
        badge.x + badge.w,
        switch.x
    );
}

#[test]
fn the_roles_say_what_fills_them_and_a_missing_one_lists_its_candidates() {
    let node = Node::new();
    let mut app = addons(&node);
    // Anthropic fills provider; Ollama is turned off and does not count; this app is the client.
    app.wait_for("text:provider").unwrap();
    app.wait_for("text:anthropic").unwrap();
    app.wait_for("text:this app").unwrap();
    // No session store is installed: missing, with the command.
    app.wait_for("text:session store").unwrap();
    app.wait_for("text:orrery install <session-store>").unwrap();
    app.press("text:missing").unwrap();
    // The list keeps that kind: nothing of it here.
    app.wait_for_gone("text:Jira", GONE).unwrap();
    app.wait_for("text:No extension of this kind or tag here.")
        .unwrap();
}

/// A row's Loaded switch: its track, at the start of the view labelled `Load <title>` (a press goes up to the switch).
fn switch(app: &nsh_testing::Headless, title: &str) -> String {
    let r = rect(app, &format!("label:Load {title}"));
    at(app, r.x + 17.0, r.y + r.h / 2.0)
}

#[test]
fn the_switch_turns_one_off_and_says_when_it_applies() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("label:Load Backlog").unwrap();
    app.press(&switch(&app, "Backlog")).unwrap();
    let sent = node.wait_call(&mut app, "extEnabled", |d| d["id"] == "backlog");
    assert_eq!(sent["enabled"], false);
    // Said once under the list, and the list read again.
    app.wait_for("text:/^Saved in your config\\.toml\\. Orrery agents drop/")
        .unwrap();
    node.wait_call(&mut app, "browse", |_| node.calls("browse").len() > 1);
}

#[test]
fn the_switch_turns_one_on_again() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("label:Load Ollama").unwrap();
    app.press(&switch(&app, "Ollama")).unwrap();
    let sent = node.wait_call(&mut app, "extEnabled", |d| d["id"] == "ollama");
    assert_eq!(sent["enabled"], true);
}

#[test]
fn the_last_provider_asks_first_and_cancel_sends_nothing() {
    let node = Node::new();
    let mut app = addons(&node);
    // Anthropic is the only provider loaded (Ollama is off).
    app.wait_for("label:Load Anthropic").unwrap();
    app.press(&switch(&app, "Anthropic")).unwrap();
    app.wait_for("text:Turn off Anthropic?").unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Turn off Anthropic?", GONE).unwrap();
    node.never(&mut app, "extEnabled", |_| true);

    // Asked again and answered: it is sent.
    app.press(&switch(&app, "Anthropic")).unwrap();
    app.press("text:Turn off").unwrap();
    let sent = node.wait_call(&mut app, "extEnabled", |d| d["id"] == "anthropic");
    assert_eq!(sent["enabled"], false);
}

/// Backlog and Notes each say, as their surfaces do, that a text of theirs is not saved.
fn unsaved(node: &Node, app: &mut nsh_testing::Headless) {
    let views = json!([
        view("backlog:panel", "Backlog", "tab"),
        view("notes:panel", "Notes", "tab")
    ]);
    node.channel.send("views", views).unwrap();
    for (ext, name) in [("backlog", "plan.md"), ("notes", "todo.md")] {
        app.send_host_event(
            "view.shared",
            json!({ "ext": ext, "key": "unsaved", "value": [name] }),
        )
        .unwrap();
    }
    node.wait_call(app, "unsaved", |d| {
        d["names"] == json!(["backlog: plan.md", "notes: todo.md"])
    });
}

#[test]
fn turning_one_off_asks_about_its_own_unsaved_text() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("label:Load Backlog").unwrap();
    unsaved(&node, &mut app);
    app.press(&switch(&app, "Backlog")).unwrap();
    app.wait_for("text:Turn off Backlog?").unwrap();
    // Its own only: Notes stays as it is.
    app.wait_for("text:backlog: plan.md has unsaved changes. Save first, or they are lost.")
        .unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Turn off Backlog?", GONE).unwrap();
    node.never(&mut app, "extEnabled", |_| true);

    app.press(&switch(&app, "Backlog")).unwrap();
    app.press("text:Turn off").unwrap();
    let sent = node.wait_call(&mut app, "extEnabled", |d| d["id"] == "backlog");
    assert_eq!(sent["enabled"], false);
}

#[test]
fn an_update_and_a_remove_ask_about_unsaved_text_too() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("label:Load Backlog").unwrap();
    unsaved(&node, &mut app);
    app.press("label:Update").unwrap();
    app.press("text:Allow and install").unwrap();
    app.wait_for("text:Update Backlog?").unwrap();
    app.wait_for("text:/^backlog: plan\\.md has unsaved changes\\. Save first: not every/")
        .unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Update Backlog?", GONE).unwrap();
    node.never(&mut app, "install", |_| true);

    // The cursor's row is the first, Backlog.
    app.press_key("x").unwrap();
    app.wait_for("text:Remove Backlog 0.1.0?").unwrap();
    press_remove(&mut app);
    app.wait_for("text:Remove Backlog?").unwrap();
    node.never(&mut app, "remove", |_| true);
    press_remove(&mut app);
    node.wait_call(&mut app, "remove", |d| d["id"] == "backlog");
}

#[test]
fn a_refusal_shows_its_fix() {
    let node = Node::new();
    node.on("extEnabled", |_| {
        Err(refused(
            "No extension `backlog` is installed",
            "Press Refresh, or install it first",
        ))
    });
    let mut app = addons(&node);
    app.wait_for("label:Load Backlog").unwrap();
    app.press(&switch(&app, "Backlog")).unwrap();
    app.wait_for(
        "text:/No extension `backlog` is installed\\. Press Refresh, or install it first/",
    )
    .unwrap();
    // Nothing changed: no note that a change applies.
    assert!(
        app.wait_for_gone("text:/^Saved in your config/", GONE)
            .is_ok()
    );
}

#[test]
fn the_sort_pick_puts_the_recently_updated_first() {
    let node = Node::new();
    let mut app = addons(&node);
    // Installed first: Anthropic (installed) above Jira, in the Orrery agent group.
    app.wait_for("text:Anthropic").unwrap();
    assert!(rect(&app, "text:Anthropic").y < rect(&app, "text:Jira").y);

    app.press("text:Installed first").unwrap();
    app.press("text:Recently updated").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(
        rect(&app, "text:Jira").y < rect(&app, "text:Anthropic").y,
        "Jira was updated last: it comes first"
    );
}

#[test]
fn esc_a_terminal_kept_closes_the_question_and_leaves_add_ons_open() {
    let node = Node::new();
    let mut app = addons(&node);
    app.wait_for("label:Load Anthropic").unwrap();
    app.press(&switch(&app, "Anthropic")).unwrap();
    app.wait_for("text:Turn off Anthropic?").unwrap();
    // The agent's terminal kept the keys behind the screen: its Esc reaches the shell, not the program.
    app.type_text("label:claude · shop", "\u{1b}").unwrap();
    app.wait_for_gone("text:Turn off Anthropic?", GONE).unwrap();
    app.wait_for("text:Jira").unwrap();
    node.never(&mut app, "extEnabled", |_| true);
    node.never(&mut app, "input", |_| true);
}

#[test]
fn an_install_says_each_step_the_host_hears_then_that_it_is_installed() {
    let node = Node::new();
    // The install answers only when the test lets it: the steps are seen on the way.
    let held: Arc<Mutex<Option<HostCall>>> = Arc::default();
    let h = Arc::clone(&held);
    node.channel.handle("orrery.install", move |call| {
        *h.lock().unwrap() = Some(call)
    });
    let mut app = addons(&node);
    app.press("text:All kinds").unwrap();
    app.press("text:tools").unwrap();
    app.wait_for_gone("text:Anthropic", GONE).unwrap();
    app.press("label:Install").unwrap();
    app.press("text:Allow and install").unwrap();
    let call = loop {
        if let Some(c) = held.lock().unwrap().take() {
            break c;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    };
    assert_eq!(call.data()["id"], "jira");
    app.wait_for("text:/Starting…/").unwrap();

    node.channel
        .send(
            "install.progress",
            json!({ "id": "jira", "step": "downloading", "n": 1, "of": 3 }),
        )
        .unwrap();
    app.wait_for("text:/Downloading…/").unwrap();
    app.wait_for("label:Install progress 1 of 3").unwrap();
    // Another extension's steps are not this row's.
    node.channel
        .send(
            "install.progress",
            json!({ "id": "zed-notes", "step": "installing", "n": 3, "of": 3 }),
        )
        .unwrap();
    node.channel
        .send(
            "install.progress",
            json!({ "id": "jira", "step": "verifying", "n": 2, "of": 3 }),
        )
        .unwrap();
    app.wait_for("text:/Checking…/").unwrap();
    app.wait_for("label:Install progress 2 of 3").unwrap();
    app.wait_for("text:/✓ download/").unwrap();
    assert!(!app.shows("Installing…"));

    call.resolve(json!({ "text": "done" }));
    app.wait_for("text:✓ Jira installed.").unwrap();
    app.wait_for_gone("label:Install progress 2 of 3", GONE)
        .unwrap();
}

#[test]
fn a_failed_install_keeps_its_reason_and_drops_the_steps() {
    let node = Node::new();
    node.on("install", |_| {
        Err(refused("`jira` is not in the list", "Press Refresh"))
    });
    let mut app = addons(&node);
    app.press("text:All kinds").unwrap();
    app.press("text:tools").unwrap();
    app.wait_for_gone("text:Anthropic", GONE).unwrap();
    app.press("label:Install").unwrap();
    app.press("text:Allow and install").unwrap();
    app.wait_for("text:/`jira` is not in the list/").unwrap();
    app.wait_for_gone("label:Install progress 0 of 3", GONE)
        .unwrap();
}

#[test]
fn space_and_the_boxes_tick_rows_and_the_bar_counts_each_act() {
    let node = Node::new();
    let mut app = addons(&node);
    // Jira and Zed Notes install; Backlog has an update and can be removed.
    app.press("label:Select Jira").unwrap();
    app.press("label:Select Zed Notes").unwrap();
    app.press("label:Select Backlog").unwrap();
    app.wait_for("text:3 selected").unwrap();
    app.wait_for("text:Install 2").unwrap();
    app.wait_for("text:Update 1").unwrap();
    app.wait_for("text:Remove 1").unwrap();
    // The bar replaces the footer; Esc clears the selection first and leaves Add-ons open.
    assert!(!app.shows("Done"));
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:3 selected", GONE).unwrap();
    app.wait_for("text:Done").unwrap();
    // Space ticks the row under the cursor.
    app.press_key("space").unwrap();
    app.wait_for("text:1 selected").unwrap();
    node.never(&mut app, "install", |_| true);
}

#[test]
fn one_consent_covers_the_batch_and_an_unticked_one_is_left_out() {
    let node = Node::new();
    let mut app = addons(&node);
    app.press("label:Select Jira").unwrap();
    app.press("label:Select Zed Notes").unwrap();
    app.press("text:Install 2").unwrap();
    app.wait_for("text:Install 2 extensions?").unwrap();
    // Each entry says what it asks for: Jira's list entry names `net` and `spawn`.
    app.wait_for("text:net").unwrap();
    app.wait_for("text:spawn").unwrap();
    app.press("label:Install Zed Notes").unwrap();
    app.wait_for("text:Install 1 extension?").unwrap();
    node.never(&mut app, "install", |_| true);
    app.press("text:Install 1").unwrap();
    let sent = node.wait_call(&mut app, "install", |_| true);
    assert_eq!(sent["id"], "jira");
    app.wait_for("text:✓ Jira installed.").unwrap();
    node.never(&mut app, "install", |d| d["id"] == "zed-notes");
}

#[test]
fn a_batch_runs_one_at_a_time_and_ends_with_a_summary_and_the_reason() {
    let node = Node::new();
    let held: Arc<Mutex<Vec<HostCall>>> = Arc::default();
    let h = Arc::clone(&held);
    node.channel
        .handle("orrery.install", move |call| h.lock().unwrap().push(call));
    let mut app = addons(&node);
    app.press("label:Select Jira").unwrap();
    app.press("label:Select Zed Notes").unwrap();
    app.press("text:Install 2").unwrap();
    app.wait_for("text:Install 2 extensions?").unwrap();
    // Enter answers the consent (the bar's button has the same words).
    app.press_key("enter").unwrap();
    app.wait_for("text:Installing 2").unwrap();
    app.wait_for("text:2 of 2 still running").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(
        held.lock().unwrap().len(),
        1,
        "the second waits for the first"
    );
    // Hidden, it goes on: the waiting row says so.
    app.press("text:Hide").unwrap();
    app.wait_for_gone("text:2 of 2 still running", GONE)
        .unwrap();
    app.wait_for("text:waiting").unwrap();

    let first = held.lock().unwrap().remove(0);
    assert_eq!(first.data()["id"], "jira");
    first.reject(refused(
        "No zip for this machine in jira's release",
        "Ask example for this target",
    ));
    let second = loop {
        if let Some(c) = held.lock().unwrap().pop() {
            break c;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    };
    assert_eq!(second.data()["id"], "zed-notes");
    second.resolve(json!({ "text": "done" }));
    // A failure opens the dialog again with the count and the CLI's reason.
    app.wait_for("text:/^1 done, 1 failed: Jira: No zip for this machine/")
        .unwrap();
    app.wait_for("text:Retry Jira").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Retry Jira", GONE).unwrap();
}

#[test]
fn a_press_or_enter_opens_the_details_and_all_goes_back() {
    let node = Node::new();
    let mut app = addons(&node);
    // Enter opens the row under the cursor: the first, Backlog; Esc goes back to the list, not out.
    app.press_key("enter").unwrap();
    app.wait_for("label:Details of Backlog").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("label:Details of Backlog", GONE).unwrap();

    app.press("text:Jira").unwrap();
    app.wait_for("label:Details of Jira").unwrap();
    app.wait_for("text:github:example/orrery-ext-jira").unwrap();
    app.wait_for("text:2026-08-15").unwrap();
    // Both install commands, since the list names npm.
    app.wait_for("text:orrery install jira").unwrap();
    app.wait_for("text:orrery install npm:@example/orrery-ext-jira")
        .unwrap();
    app.wait_for("text:It may").unwrap();
    app.press("text:← All").unwrap();
    app.wait_for_gone("label:Details of Jira", GONE).unwrap();

    // A built-in: no Update, it updates with Orrery.
    app.press("text:Anthropic").unwrap();
    app.wait_for("text:Updates with Orrery: 0.3.0 ships with this Orrery")
        .unwrap();
    app.wait_for("text:Removed, it comes back with orrery install anthropic.")
        .unwrap();
}

#[test]
fn remove_keeps_the_configuration_unless_ticked() {
    let node = Node::new();
    let mut app = addons(&node);
    app.press("label:Remove").unwrap();
    app.wait_for("text:Remove Ollama 0.3.0?").unwrap();
    app.wait_for("text:[extensions.ollama] in your config.toml")
        .unwrap();
    press_remove(&mut app);
    let sent = node.wait_call(&mut app, "remove", |d| d["id"] == "ollama");
    assert_eq!(sent["purge"], false);
    app.wait_for("text:/Its configuration \\[extensions\\.ollama\\] is kept/")
        .unwrap();
}

/// The dialog's red Remove (drawn last, over the list's): Enter cancels a removal, it is never the default.
fn press_remove(app: &mut nsh_testing::Headless) {
    let n = app.screen().count("text:/^Remove$/").unwrap();
    app.press(&format!("text:/^Remove$/ >> nth={}", n - 1))
        .unwrap();
}

#[test]
fn enter_cancels_a_removal() {
    let node = Node::new();
    let mut app = addons(&node);
    app.press("label:Remove").unwrap();
    app.wait_for("text:Remove Ollama 0.3.0?").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone("text:Remove Ollama 0.3.0?", GONE)
        .unwrap();
    node.never(&mut app, "remove", |_| true);
}

#[test]
fn remove_with_the_box_ticked_asks_to_purge_the_configuration() {
    let node = Node::new();
    let mut app = addons(&node);
    app.press("label:Remove").unwrap();
    app.press("label:Also remove its configuration").unwrap();
    press_remove(&mut app);
    let sent = node.wait_call(&mut app, "remove", |d| d["id"] == "ollama");
    assert_eq!(sent["purge"], true);
}

#[test]
fn the_keys_move_the_filter_act_on_the_cursor_and_esc_closes_in_order() {
    let node = Node::new();
    let mut app = addons(&node);
    // ← from All wraps to Updates: its footer updates them all.
    app.press_key("left").unwrap();
    app.wait_for("text:Update all 1").unwrap();
    app.press_key("shift+u").unwrap();
    app.wait_for("text:Update Backlog 0.1.0").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Update Backlog 0.1.0", GONE)
        .unwrap();
    app.press_key("right").unwrap();
    app.wait_for_gone("text:Update all 1", GONE).unwrap();

    // x on the cursor's row (Backlog) asks to remove it; i on a ticked one asks to install it.
    app.press_key("x").unwrap();
    app.wait_for("text:Remove Backlog 0.1.0?").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Remove Backlog 0.1.0?", GONE)
        .unwrap();
    app.press("label:Select Jira").unwrap();
    app.press_key("i").unwrap();
    app.wait_for("text:Install Jira 0.4.2").unwrap();
    // Esc: the dialog, then the selection, then Add-ons.
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Install Jira 0.4.2", GONE).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:1 selected", GONE).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Jira", GONE).unwrap();
}

#[test]
fn the_search_counts_what_matches_in_the_head() {
    let node = Node::new();
    let mut app = addons(&node);
    // Jira by its name, Anthropic by its author (kouji-dev): the author is searched too.
    app.type_text("label:Search extensions", "ji").unwrap();
    app.wait_for("text:2 of 5 match “ji”").unwrap();
    app.wait_for_gone("text:Backlog", GONE).unwrap();
}

#[test]
fn the_footer_says_how_old_the_list_is_and_a_failed_refresh_keeps_the_copy() {
    let node = Node::new();
    node.answer(
        "browse",
        json!({
            "list": { "source": "https://example.test/extensions.json", "age_secs": 7200, "offline": false, "failed": "HTTP 503 from github.com" },
            "extensions": [{ "id": "jira", "name": "Jira", "description": "Jira issues as tools.", "version": "0.4.2", "kinds": ["tools"], "groups": ["agent"], "installed": false }],
        }),
    );
    let mut app = start(&node);
    app.wait_for("id:rail >> label:New session").unwrap();
    app.press(&bar_icon(&app, ADDONS)).unwrap();
    app.wait_for("text:Jira").unwrap();
    app.wait_for("text:list · extensions.json · copy from 2 h ago")
        .unwrap();
    app.wait_for("text:/^The list did not refresh: HTTP 503 from github\\.com\\. Showing the copy from 2 h ago/").unwrap();
    app.press("text:Try again").unwrap();
    node.wait_call(&mut app, "browse", |_| node.calls("browse").len() > 1);
}

#[test]
fn no_list_says_so_and_how_to_install_without_it() {
    let node = Node::new();
    node.on("browse", |_| {
        Err(refused(
            "No list: it could not be read (offline), and no copy is cached",
            "try again once online",
        ))
    });
    let mut app = start(&node);
    app.wait_for("id:rail >> label:New session").unwrap();
    app.press(&bar_icon(&app, ADDONS)).unwrap();
    app.wait_for("text:/^No list yet: No list: it could not be read/")
        .unwrap();
    app.wait_for("text:/orrery install github:<owner>\\/<repo>/")
        .unwrap();
    app.wait_for("text:list · none").unwrap();
}

#[test]
fn the_list_says_it_is_refreshing_while_it_is_read() {
    let node = Node::new();
    let held: Arc<Mutex<Option<HostCall>>> = Arc::default();
    let h = Arc::clone(&held);
    node.channel
        .handle("orrery.browse", move |call| *h.lock().unwrap() = Some(call));
    let mut app = start(&node);
    app.wait_for("id:rail >> label:New session").unwrap();
    app.press(&bar_icon(&app, ADDONS)).unwrap();
    app.wait_for("text:list · refreshing").unwrap();
    let call = loop {
        if let Some(c) = held.lock().unwrap().take() {
            break c;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    };
    call.resolve(json!({ "list": { "source": "https://example.test/extensions.json", "age_secs": 120 }, "extensions": [] }));
    app.wait_for("text:list · extensions.json · updated 2 min ago")
        .unwrap();
}

#[test]
fn only_the_built_ins_installed_leaves_the_installed_list_empty() {
    let node = Node::new();
    node.answer(
        "browse",
        json!([{ "id": "git", "name": "Git", "description": "Git as agent tools.", "version": "0.3.0", "kinds": ["tools"], "groups": ["agent"], "installed": true, "loaded": true, "builtin": true }]),
    );
    let mut app = start(&node);
    app.wait_for("id:rail >> label:New session").unwrap();
    app.press(&bar_icon(&app, ADDONS)).unwrap();
    app.wait_for("text:Git").unwrap();
    app.press("text:/^Installed  /").unwrap();
    app.wait_for("text:No extension here yet.").unwrap();
}
