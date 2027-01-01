//! Folders are the top bar's tabs, and a folder's sessions are tabs under it (decision 0179), against the host's own
//! store over a real `config-ade.toml` (`common/sessions.rs` `HostFile`): the open folders in the top bar, the strip
//! of the folder in front, the sidebar's folders, what closing keeps, the list of sessions with no tab, New session in
//! the folder, `home`, what is restored at start, and the keys that go round the folders.

use crate::common;
use crate::common::sessions as store;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};
use store::*;

/// alpha (a1, a2 open, a3 and a4 with no tab), beta (b1, b2 open), gamma (g1, no tab, closed unless `gamma_open`).
/// a2 and b2 are the tabs each folder last showed; `front` is the folder in front.
fn file(front: &str, gamma_open: bool) -> String {
    let flags = |name: &str, open: bool| {
        format!(
            "{}{}",
            if open { "open = true\n" } else { "" },
            if front == name { "shown = true\n" } else { "" }
        )
    };
    format!(
        r#"
[[folders]]
name = "alpha"
{}
[[folders]]
name = "beta"
{}
[[folders]]
name = "gamma"
{}
[[sessions]]
name = "a1"
folder = "alpha"
[[sessions]]
name = "a2"
folder = "alpha"
[[sessions]]
name = "a3"
folder = "alpha"
[[sessions]]
name = "a4"
folder = "alpha"
[[sessions]]
name = "b1"
folder = "beta"
[[sessions]]
name = "b2"
folder = "beta"
[[sessions]]
name = "g1"
folder = "gamma"

[[tabs]]
panes = ["a1"]
[[tabs]]
panes = ["a2"]
shown = true
[[tabs]]
panes = ["b1"]
[[tabs]]
panes = ["b2"]
shown = true
"#,
        flags("alpha", true),
        flags("beta", true),
        flags("gamma", gamma_open),
    )
}

/// The sessions that have a tab run; the others do not.
fn running(node: &Node) {
    // Kept by the node from before this start (`started` before the window's clock, which starts at 0 here): a terminal that appears later takes the front.
    let kept = |id: &str, name: &str, dir: &str| {
        let mut t = agent(id, name, dir, "running");
        t["started"] = json!(-1);
        t
    };
    node.terminals(json!([
        kept("t-01", "a1", "C:/p/a"),
        kept("t-02", "a2", "C:/p/a"),
        kept("t-03", "b1", "C:/p/b"),
        kept("t-04", "b2", "C:/p/b")
    ]));
}

/// The app over `text` with the sessions of `running`; the folder in front shown.
fn open(text: &str) -> (Node, HostFile, Headless) {
    let node = Node::new();
    running(&node);
    let host = HostFile::new(&node, text);
    let app = start(&node);
    (node, host, app)
}

fn gone(app: &mut Headless, selector: &str) {
    app.wait_for_gone(selector, GONE)
        .unwrap_or_else(|e| panic!("{selector} is still drawn: {e}"));
}

/// The `[[tabs]]` a `tabsSave` carried that are marked shown, as their panes.
fn shown_in(save: &Value) -> Value {
    Value::Array(
        save["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["shown"] == true)
            .map(|t| t["panes"].clone())
            .collect(),
    )
}

/// The top bar's tabs are the open folders, never the closed ones; a press on one shows the tabs of that folder in
/// the strip, and only its own.
#[test]
fn the_top_bars_tabs_are_the_open_folders_and_a_press_shows_only_that_folders_tabs() {
    let (_node, _host, mut app) = open(&file("alpha", false));
    app.wait_for("label:Pane a2").unwrap();
    app.wait_for("id:folderstrip >> id:folder-tab:alpha")
        .unwrap();
    app.wait_for("id:folderstrip >> id:folder-tab:beta")
        .unwrap();
    app.wait_for("label:Folder alpha").unwrap();
    assert!(
        app.screen().id("id:folder-tab:gamma").is_err(),
        "gamma is closed: no tab in the top bar"
    );
    // alpha's tabs, and not beta's.
    app.wait_for("id:tabstrip >> label:Tab a1").unwrap();
    app.wait_for("id:tabstrip >> label:Tab a2").unwrap();
    assert!(
        app.screen().id("label:Tab b1").is_err(),
        "beta's tab is under beta"
    );
    app.press("id:folder-tab:beta").unwrap();
    app.wait_for("label:Pane b2").unwrap();
    app.wait_for("id:tabstrip >> label:Tab b1").unwrap();
    app.wait_for("id:tabstrip >> label:Tab b2").unwrap();
    gone(&mut app, "label:Tab a1");
    gone(&mut app, "label:Tab a2");
}

/// The sidebar lists the folders only, and a press on a closed folder opens its tab in the top bar and shows it.
#[test]
fn a_press_on_a_closed_folder_in_the_sidebar_opens_its_tab_and_shows_it() {
    let (node, _host, mut app) = open(&file("alpha", false));
    app.wait_for("id:rail >> text:gamma").unwrap();
    // Folders only: no session's row.
    assert!(
        app.screen().id("id:rail >> text:a1").is_err(),
        "the sidebar lists no sessions"
    );
    assert!(app.screen().id("id:folder-tab:gamma").is_err());
    app.press("id:rail >> text:gamma").unwrap();
    app.wait_for("id:folderstrip >> id:folder-tab:gamma")
        .unwrap();
    assert_eq!(
        node.wait_call(&mut app, "folderOpen", |d| d["name"] == "gamma")["open"],
        true
    );
    // In front: its own strip, with no tab yet and its one session in the list.
    app.wait_for("text:No session open in this folder").unwrap();
    app.wait_for("id:tabstrip >> label:1 more sessions")
        .unwrap();
    gone(&mut app, "label:Tab a1");
}

/// Closing a folder's tab takes it out of the top bar only: the sidebar row stays, and opened again the folder shows
/// the tab it showed.
#[test]
fn closing_a_folders_tab_keeps_the_folder_its_sessions_and_its_tabs() {
    let (node, host, mut app) = open(&file("alpha", false));
    app.wait_for("label:Pane a2").unwrap();
    app.press("label:Close folder beta").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "folderOpen", |d| d["name"] == "beta")["open"],
        false
    );
    gone(&mut app, "id:folder-tab:beta");
    // Still in the sidebar, still listing its sessions in the file, and alpha stays in front.
    app.wait_for("id:rail >> text:beta").unwrap();
    app.wait_for("label:Pane a2").unwrap();
    let text = host.text();
    assert!(
        text.contains("name = \"b1\"") && text.contains("name = \"b2\""),
        "beta's sessions are in the file: {text}"
    );
    // Opened again: the same tab is in front (b2, the one beta showed), and b1 is a tab beside it.
    app.press("id:rail >> text:beta").unwrap();
    app.wait_for("id:folderstrip >> id:folder-tab:beta")
        .unwrap();
    app.wait_for("label:Pane b2").unwrap();
    app.wait_for("id:tabstrip >> label:Tab b1").unwrap();
    gone(&mut app, "label:Pane a2");
}

/// Closing the shown session's tab keeps the folder in front: its other tab comes first, then "No session open in
/// this folder", never another folder's tab.
#[test]
fn closing_the_shown_session_tab_keeps_the_folder_in_front() {
    let (_node, _host, mut app) = open(&file("alpha", false));
    app.wait_for("label:Pane a2").unwrap();
    app.press("label:Close tab a2").unwrap();
    app.wait_for("label:Pane a1").unwrap();
    gone(&mut app, "label:Pane a2");
    assert!(
        app.screen().id("label:Pane b2").is_err(),
        "beta's tab came in front"
    );
    app.press("label:Close tab a1").unwrap();
    app.wait_for("text:No session open in this folder").unwrap();
    app.wait_for("id:folderstrip >> id:folder-tab:alpha")
        .unwrap();
    assert!(
        app.screen().id("label:Pane b2").is_err() && app.screen().id("label:Pane b1").is_err(),
        "another folder came in front"
    );
    // Its four sessions are all in the list now.
    app.wait_for("id:tabstrip >> label:4 more sessions")
        .unwrap();
}

/// `strip-more` lists the folder's sessions that have no tab, with their count, and a press on one opens it in a tab.
#[test]
fn strip_more_lists_the_sessions_with_no_tab_and_a_press_opens_one() {
    let (_node, _host, mut app) = open(&file("alpha", false));
    app.wait_for("label:2 more sessions").unwrap();
    app.press("id:strip-more").unwrap();
    app.wait_for("id:menu >> text:/^a3 · /").unwrap();
    app.wait_for("id:menu >> text:/^a4 · /").unwrap();
    assert!(
        app.screen().id("id:menu >> text:/^a1 · /").is_err(),
        "a session with a tab is not listed"
    );
    assert!(
        app.screen().id("id:menu >> text:/^b1 · /").is_err(),
        "another folder's session is not listed"
    );
    app.press("id:menu >> text:/^a3 · /").unwrap();
    app.wait_for("id:tabstrip >> label:Tab a3").unwrap();
    app.wait_for("label:1 more sessions").unwrap();
}

/// `strip-new` opens New session with the folder in front picked: Create saves the session in it.
#[test]
fn strip_new_opens_new_session_with_that_folder_picked() {
    let (node, _host, mut app) = open(&file("beta", false));
    app.wait_for("label:Pane b2").unwrap();
    app.press("id:strip-new").unwrap();
    app.wait_for("text:Opens your shell in ~").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "sessionSave", |_| true)["session"]["folder"],
        "beta"
    );
}

/// A config with a session in no folder: it shows under the folder `home`, which is made, and the file now says so.
#[test]
fn a_session_in_no_folder_shows_under_home_and_the_file_says_so() {
    let node = Node::new();
    let host = HostFile::new(
        &node,
        "[[folders]]\nname = \"work\"\n[[sessions]]\nname = \"loose\"\n",
    );
    let mut app = start(&node);
    app.wait_for("id:rail >> text:home").unwrap();
    app.wait_for("id:rail >> text:work").unwrap();
    // `home` is the only folder with a tab, the file having no `open` yet: its session is in its list.
    app.wait_for("id:folderstrip >> id:folder-tab:home")
        .unwrap();
    assert!(app.screen().id("id:folder-tab:work").is_err());
    app.wait_for("id:tabstrip >> label:1 more sessions")
        .unwrap();
    assert!(
        app.screen().id("text:No folder").is_err(),
        "no 'No folder' anywhere"
    );
    let text = host.text();
    assert!(
        text.contains("folder = \"home\"") && text.contains("name = \"home\""),
        "the file says home: {text}"
    );
}

/// Read at start, `[[folders]] open` and `shown` and one `[[tabs]] shown` per folder put the same folder and the same
/// tab in front; switching folder saves `{ tabs, folder }` and closing a folder's tab says `folderOpen`.
#[test]
fn start_puts_the_same_folder_and_tab_in_front_and_switching_and_closing_save() {
    let (node, host, mut app) = open(&file("beta", false));
    app.wait_for("label:Pane b2").unwrap();
    app.wait_for("id:tabstrip >> label:Tab b1").unwrap();
    gone(&mut app, "label:Tab a1");
    // Back to alpha: it shows a2, and the save says both folders' tabs, and alpha in front.
    app.press("id:folder-tab:alpha").unwrap();
    app.wait_for("label:Pane a2").unwrap();
    let save = node.wait_call(&mut app, "tabsSave", |d| d["folder"] == "alpha");
    assert_eq!(
        shown_in(&save),
        json!([["a2"], ["b2"]]),
        "one shown tab per folder: {save}"
    );
    app.press("label:Close folder alpha").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "folderOpen", |d| d["name"] == "alpha")["open"],
        false
    );
    // beta comes in front, and what is in the file now is what the next start reads.
    app.wait_for("label:Pane b2").unwrap();
    node.wait_call(&mut app, "tabsSave", |d| d["folder"] == "beta");
    let text = host.text();
    assert!(text.contains("shown = true"), "{text}");
}

/// A second start over the file the first left: the folder left in front and its tab are in front again, and a folder
/// closed stays out of the top bar.
#[test]
fn a_second_start_finds_the_folders_and_tabs_as_they_were_left() {
    let (node, host, mut app) = open(&file("alpha", true));
    app.wait_for("label:Pane a2").unwrap();
    app.press("id:folder-tab:gamma").unwrap();
    node.wait_call(&mut app, "tabsSave", |d| d["folder"] == "gamma");
    app.press("label:Close folder beta").unwrap();
    node.wait_call(&mut app, "folderOpen", |d| {
        d["name"] == "beta" && d["open"] == false
    });
    app.wait(Duration::from_millis(500)).unwrap();
    drop(app);
    let node = Node::new();
    running(&node);
    host.serve(&node);
    let mut app = start(&node);
    app.wait_for("id:folderstrip >> id:folder-tab:gamma")
        .unwrap();
    app.wait_for("id:folderstrip >> id:folder-tab:alpha")
        .unwrap();
    assert!(
        app.screen().id("id:folder-tab:beta").is_err(),
        "beta was closed"
    );
    app.wait_for("text:No session open in this folder").unwrap();
    // alpha, pressed, shows the tab it showed.
    app.press("id:folder-tab:alpha").unwrap();
    app.wait_for("label:Pane a2").unwrap();
}

/// A file with no `open` key (from before folders had tabs): only the folders that had a tab open are in the top
/// bar, and the shown tab's folder is in front.
#[test]
fn a_file_with_no_open_key_opens_only_the_folders_that_had_a_tab() {
    let text = "[[folders]]\nname = \"alpha\"\n[[folders]]\nname = \"beta\"\n[[folders]]\nname = \"gamma\"\n\
        [[sessions]]\nname = \"a1\"\nfolder = \"alpha\"\n[[sessions]]\nname = \"b1\"\nfolder = \"beta\"\n[[sessions]]\nname = \"g1\"\nfolder = \"gamma\"\n\
        [[tabs]]\npanes = [\"a1\"]\n[[tabs]]\npanes = [\"b1\"]\nshown = true\n";
    let (_node, _host, mut app) = open(text);
    app.wait_for("id:folderstrip >> id:folder-tab:alpha")
        .unwrap();
    app.wait_for("id:folderstrip >> id:folder-tab:beta")
        .unwrap();
    assert!(
        app.screen().id("id:folder-tab:gamma").is_err(),
        "gamma had no tab"
    );
    // The shown tab's folder is in front.
    app.wait_for("label:Pane b1").unwrap();
    gone(&mut app, "label:Tab a1");
}

/// A file with no `open` key and no tab opens the first folder only.
#[test]
fn a_file_with_no_open_key_and_no_tab_opens_the_first_folder() {
    let node = Node::new();
    let _host = HostFile::new(
        &node,
        "[[folders]]\nname = \"alpha\"\n[[folders]]\nname = \"beta\"\n[[sessions]]\nname = \"a1\"\nfolder = \"alpha\"\n",
    );
    let mut app = start(&node);
    app.wait_for("id:folderstrip >> id:folder-tab:alpha")
        .unwrap();
    app.wait_for("id:rail >> text:beta").unwrap();
    assert!(
        app.screen().id("id:folder-tab:beta").is_err(),
        "only the first folder has a tab"
    );
}

/// `next-folder` and `previous-folder` (`ctrl+alt+pagedown`, `ctrl+alt+pageup`) go round the open folders, around the
/// ends, each on the tab it showed.
#[test]
fn next_folder_and_previous_folder_cycle_the_open_folders() {
    let node = Node::new();
    node.terminals(json!([
        agent("t-01", "a2", "C:/p/a", "running"),
        agent("t-02", "b2", "C:/p/b", "running"),
        agent("t-03", "g1", "C:/p/g", "running"),
    ]));
    let text = "[[folders]]\nname = \"alpha\"\nopen = true\nshown = true\n[[folders]]\nname = \"beta\"\nopen = true\n[[folders]]\nname = \"gamma\"\nopen = true\n\
        [[sessions]]\nname = \"a2\"\nfolder = \"alpha\"\n[[sessions]]\nname = \"b2\"\nfolder = \"beta\"\n[[sessions]]\nname = \"g1\"\nfolder = \"gamma\"\n\
        [[tabs]]\npanes = [\"a2\"]\nshown = true\n[[tabs]]\npanes = [\"b2\"]\nshown = true\n[[tabs]]\npanes = [\"g1\"]\nshown = true\n";
    let _host = HostFile::new(&node, text);
    let mut app = start(&node);
    app.wait_for("label:Pane a2").unwrap();
    node.wait_call(&mut app, "about", |_| true);
    app.wait(Duration::from_millis(200)).unwrap();
    for (chord, pane, other) in [
        ("ctrl+alt+pagedown", "b2", "a2"),
        ("ctrl+alt+pagedown", "g1", "b2"),
        ("ctrl+alt+pagedown", "a2", "g1"),
        ("ctrl+alt+pageup", "g1", "a2"),
        ("ctrl+alt+pageup", "b2", "g1"),
    ] {
        app.send_host_event("chord", json!({ "chord": chord }))
            .unwrap();
        app.wait_for(&format!("label:Pane {pane}")).unwrap();
        gone(&mut app, &format!("label:Pane {other}"));
    }
}

// ── Pinned folders (`[[folders]] pinned`, `orrery.folderPin`) ───────────────────────────────────────────────────

/// An item of the open menu, by its words.
fn item(label: &str) -> String {
    format!("id:menu >> label:{label}")
}

/// Where a folder's tab starts in the top bar.
fn tab_x(app: &Headless, folder: &str) -> f32 {
    rect(app, &format!("id:folder-tab:{folder}")).x
}
/// Where a folder's row is in the sidebar.
fn row_y(app: &Headless, folder: &str) -> f32 {
    rect(app, &format!("id:rail >> text:{folder}")).y
}

/// alpha, beta and gamma open, alpha in front, each with a session; `beta` is what beta's row says besides its name.
fn three(beta: &str) -> String {
    format!(
        "[[folders]]\nname = \"alpha\"\nopen = true\nshown = true\n[[folders]]\nname = \"beta\"\n{beta}[[folders]]\nname = \"gamma\"\nopen = true\n\
         [[sessions]]\nname = \"a1\"\nfolder = \"alpha\"\n[[sessions]]\nname = \"b1\"\nfolder = \"beta\"\n[[sessions]]\nname = \"g1\"\nfolder = \"gamma\"\n"
    )
}

/// Pin, from the tab's menu, on the second folder: its tab is first in the top bar and says it is pinned, its row is
/// first in the sidebar too, the folder in front stays in front, a session that names no folder still shows under
/// the first folder of the list (not the first of the bar), and another folder closing does not move the pinned tab.
/// Over a store answered here, since the host's own gives every session a folder.
#[test]
fn pinning_a_folder_puts_its_tab_and_its_row_first() {
    let node = Node::new();
    // (beta pinned, gamma open)
    let state = std::sync::Arc::new(std::sync::Mutex::new((false, true)));
    let list = {
        let state = state.clone();
        move |name: &str, d: &Value| {
            let mut st = state.lock().unwrap();
            match name {
                "folderPin" => st.0 = d["pinned"] == true,
                "folderOpen" if d["name"] == "gamma" => st.1 = d["open"] == true,
                _ => {}
            }
            let mut beta = json!({ "name": "beta", "open": true });
            if st.0 {
                beta["pinned"] = json!(true);
            }
            let mut gamma = json!({ "name": "gamma" });
            if st.1 {
                gamma["open"] = json!(true);
            }
            Ok(json!({
                "folders": [{ "name": "alpha", "open": true, "shown": true }, beta, gamma],
                "sessions": [{ "name": "loose" }, { "name": "b1", "folder": "beta" }, { "name": "g1", "folder": "gamma" }],
                "shells": [], "shell": null, "home": "C:/Users/me", "found": [],
            }))
        }
    };
    for name in ["sessions", "folderOpen", "folderPin"] {
        let list = list.clone();
        node.on(name, move |d| list(name, d));
    }
    let mut app = start_desktop(&node);
    app.wait_for("id:folderstrip >> id:folder-tab:gamma")
        .unwrap();
    app.wait_for("id:rail >> text:gamma").unwrap();
    assert!(
        tab_x(&app, "alpha") < tab_x(&app, "beta") && tab_x(&app, "beta") < tab_x(&app, "gamma"),
        "nothing pinned: the bar is in the list's order"
    );
    assert!(
        row_y(&app, "alpha") < row_y(&app, "beta") && app.screen().id("text:Others").is_err(),
        "nothing pinned: the sidebar has no group"
    );
    app.wait_for("label:Close folder beta").unwrap();

    app.right_click("id:folder-tab:beta").unwrap();
    app.wait_for(&item("Pin")).unwrap();
    app.press(&item("Pin")).unwrap();
    assert_eq!(
        node.wait_call(&mut app, "folderPin", |_| true),
        json!({ "name": "beta", "pinned": true })
    );
    app.wait_for("id:folderstrip >> label:Folder beta, pinned")
        .unwrap();
    app.wait_for("text:✓ beta is pinned: it stays open, first in the top bar")
        .unwrap();
    assert!(
        tab_x(&app, "beta") < tab_x(&app, "alpha") && tab_x(&app, "alpha") < tab_x(&app, "gamma"),
        "the pinned tab is first, the others in the list's order"
    );
    let ys = ["Pinned", "beta", "Others", "alpha", "gamma"].map(|f| row_y(&app, f));
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "{ys:?}");
    app.wait_for("id:rail >> label:Folder beta, ~, 1 session, pinned")
        .unwrap();
    // alpha is still in front, and the session that names no folder is still under it: the list's first folder.
    app.press("id:strip-more").unwrap();
    app.wait_for("id:menu >> text:/^loose · /").unwrap();
    app.press("id:menu >> text:/^loose · /").unwrap();
    app.wait_for("id:tabstrip >> label:Tab loose").unwrap();
    // Another folder's tab closing does not move the pinned one.
    let at = tab_x(&app, "beta");
    app.press("label:Close folder gamma").unwrap();
    gone(&mut app, "id:folder-tab:gamma");
    assert_eq!(tab_x(&app, "beta"), at, "the pinned tab stayed in place");
}

/// A pinned tab has a pin where the others have their ✕, so no press closes it. Its menu has Unpin in Pin's place, no
/// item that closes, and Delete folder off with `unpin first`. Unpin takes the key out of the file and gives the tab
/// its place and its ✕ back; only then does a press close it.
#[test]
fn a_pinned_tab_has_no_close_and_its_menu_unpins_before_a_press_closes_it() {
    let node = Node::new();
    let host = HostFile::new(&node, &three("open = true\npinned = true\n"));
    let mut app = start_desktop(&node);
    app.wait_for("id:folderstrip >> label:Folder beta, pinned")
        .unwrap();
    app.wait_for("label:Close folder alpha").unwrap();
    assert!(
        app.screen().id("label:Close folder beta").is_err(),
        "a pinned tab has no ✕"
    );
    assert!(
        tab_x(&app, "beta") < tab_x(&app, "alpha"),
        "pinned in the file: first in the bar"
    );

    app.right_click("id:folder-tab:beta").unwrap();
    app.wait_for(&item("Unpin")).unwrap();
    app.wait_for("id:menu >> text:unpin first").unwrap();
    assert!(
        app.screen().id(&item("Pin")).is_err(),
        "a pinned folder's menu has Unpin in Pin's place"
    );
    let off = app.press(&item("Delete folder")).unwrap_err().to_string();
    assert!(off.contains("is disabled"), "{off}");
    node.never(&mut app, "folderRemove", |_| true);
    assert!(host.text().contains("name = \"beta\""), "{}", host.text());

    app.press(&item("Unpin")).unwrap();
    assert_eq!(
        node.wait_call(&mut app, "folderPin", |_| true),
        json!({ "name": "beta", "pinned": false })
    );
    app.wait_for("label:Close folder beta").unwrap();
    app.wait_for("text:✓ beta is unpinned").unwrap();
    assert!(
        tab_x(&app, "alpha") < tab_x(&app, "beta") && tab_x(&app, "beta") < tab_x(&app, "gamma"),
        "unpinned: back to its place in the list's order"
    );
    assert!(!host.text().contains("pinned"), "{}", host.text());
    // The second press, now that it has its ✕.
    app.press("label:Close folder beta").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "folderOpen", |d| d["name"] == "beta")["open"],
        false
    );
    gone(&mut app, "id:folder-tab:beta");
    app.wait_for("id:rail >> text:beta").unwrap();
}

/// Pinned means open: a file that says `pinned = true` and `open = false` (written by hand) starts with the tab in
/// the bar, first. A folder pinned from the sidebar's menu while it was closed opens, and a second start over the file
/// finds both pinned, in the list's order, before the others.
#[test]
fn a_pin_is_there_after_a_second_start_even_from_a_file_that_says_closed() {
    let node = Node::new();
    let text = "[[folders]]\nname = \"alpha\"\nopen = true\nshown = true\n[[folders]]\nname = \"beta\"\nopen = false\npinned = true\n[[folders]]\nname = \"gamma\"\n\
        [[sessions]]\nname = \"a1\"\nfolder = \"alpha\"\n[[sessions]]\nname = \"b1\"\nfolder = \"beta\"\n[[sessions]]\nname = \"g1\"\nfolder = \"gamma\"\n";
    let host = HostFile::new(&node, text);
    let mut app = start_desktop(&node);
    app.wait_for("id:folderstrip >> label:Folder beta, pinned")
        .unwrap();
    assert!(tab_x(&app, "beta") < tab_x(&app, "alpha"));
    assert!(
        app.screen().id("id:folder-tab:gamma").is_err(),
        "gamma is closed"
    );
    // Pinned from its row while closed: its tab appears, in the pinned group, and the folder in front stays.
    app.right_click("id:rail >> text:gamma").unwrap();
    app.wait_for(&item("Pin")).unwrap();
    app.press(&item("Pin")).unwrap();
    assert_eq!(
        node.wait_call(&mut app, "folderPin", |_| true),
        json!({ "name": "gamma", "pinned": true })
    );
    app.wait_for("id:folderstrip >> label:Folder gamma, pinned")
        .unwrap();
    app.wait_for("id:folderstrip >> label:Folder alpha")
        .unwrap();
    let order = |app: &Headless| {
        tab_x(app, "beta") < tab_x(app, "gamma") && tab_x(app, "gamma") < tab_x(app, "alpha")
    };
    assert!(order(&app), "both pinned, in the list's order, then alpha");
    assert_eq!(
        host.text().matches("pinned = true").count(),
        2,
        "{}",
        host.text()
    );
    app.wait(Duration::from_millis(500)).unwrap();
    drop(app);

    let node = Node::new();
    host.serve(&node);
    let mut app = start_desktop(&node);
    app.wait_for("id:folderstrip >> label:Folder beta, pinned")
        .unwrap();
    app.wait_for("id:folderstrip >> label:Folder gamma, pinned")
        .unwrap();
    app.wait_for("id:folderstrip >> label:Folder alpha")
        .unwrap();
    assert!(order(&app), "the same bar after a second start");
    assert!(
        app.screen().id("label:Close folder beta").is_err()
            && app.screen().id("label:Close folder gamma").is_err(),
        "neither pinned tab has a ✕"
    );
}

/// `pin-folder` has no key of its own: run from Commands, it pins the folder in front, and run again it unpins it.
/// Bound in `[keys.bind]`, its chord does the same.
#[test]
fn pin_folder_from_commands_pins_the_folder_in_front() {
    let node = Node::new();
    let mut a = about();
    a["keys"]["bind"] = json!({ "pin-folder": "ctrl+alt+home" });
    node.answer("about", a);
    let host = HostFile::new(&node, &three("open = true\n"));
    let mut app = start_desktop(&node);
    app.wait_for("id:folderstrip >> label:Folder alpha")
        .unwrap();
    node.wait_call(&mut app, "about", |_| true);
    let run = |app: &mut Headless| {
        commands(app);
        app.wait_for("text:Type a command").unwrap();
        app.type_text("text:Type a command", "pin or unpin")
            .unwrap();
        app.wait_for("text:Pin or unpin the folder in front")
            .unwrap();
        app.press_key("enter").unwrap();
    };
    run(&mut app);
    node.wait_call(&mut app, "folderPin", |d| {
        *d == json!({ "name": "alpha", "pinned": true })
    });
    app.wait_for("id:folderstrip >> label:Folder alpha, pinned")
        .unwrap();
    assert!(host.text().contains("pinned = true"), "{}", host.text());
    // Again: the same command unpins it.
    run(&mut app);
    node.wait_call(&mut app, "folderPin", |d| {
        *d == json!({ "name": "alpha", "pinned": false })
    });
    app.wait_for("label:Close folder alpha").unwrap();
    assert!(!host.text().contains("pinned"), "{}", host.text());
    // Its chord, once bound: the window says which chord was pressed.
    app.wait(Duration::from_millis(200)).unwrap();
    app.send_host_event("chord", json!({ "chord": "ctrl+alt+home" }))
        .unwrap();
    app.wait_for("id:folderstrip >> label:Folder alpha, pinned")
        .unwrap();
    assert_eq!(
        node.calls("folderPin"),
        [true, false, true].map(|p| json!({ "name": "alpha", "pinned": p })),
        "one call a press, each the other way"
    );
}

// ── A folder an extension fills (0215): `view` on its row, one tab with one page ────────────────────────────────────

type Posts = Arc<Mutex<Vec<Value>>>;

/// `home` in front with the session api, and the folder Web behind it, its page saved in a tab.
fn with_place() -> (Node, Store, Posts, Headless) {
    let node = Node::new();
    let store = Store::new(
        &node,
        json!([{ "name": "home", "open": true, "shown": true }, { "name": "Web", "open": true, "view": "web:page" }]),
        json!([{ "name": "api", "folder": "home" }]),
    );
    let posts = pages(&node);
    node.answer(
        "tabs",
        json!({ "tabs": [
            { "panes": ["api"], "shown": true },
            { "panes": ["web:page https://example.com"], "folder": "Web", "shown": true },
        ], "dropped": [] }),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:folderstrip >> id:folder-tab:Web").unwrap();
    app.wait_for("label:Pane api").unwrap();
    (node, store, posts, app)
}

/// The last of what `read` gives that `pred` takes; the test fails when none comes.
fn comes(
    app: &mut Headless,
    what: &str,
    read: impl Fn() -> Value,
    pred: impl Fn(&Value) -> bool,
) -> Value {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let v = read();
        if pred(&v) {
            return v;
        }
        assert!(Instant::now() < end, "{what} never came; the last: {v}");
        app.wait(Duration::from_millis(50)).unwrap();
    }
}
fn last(posts: &Posts) -> Value {
    posts.lock().unwrap().last().cloned().unwrap_or(Value::Null)
}
fn desk(node: &Node) -> Value {
    node.calls("focus")
        .pop()
        .map_or(Value::Null, |f| f["desk"].clone())
}
/// The panes of each tab under `folder`, by kind.
fn kinds_in(desk: &Value, folder: &str) -> Vec<Vec<String>> {
    let kind = |id: &Value| {
        desk["panes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == *id)
            .map(|p| p["kind"].as_str().unwrap_or_default().to_owned())
            .unwrap_or_default()
    };
    desk["tabs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["folder"] == folder)
        .map(|t| t["panes"].as_array().unwrap().iter().map(kind).collect())
        .collect()
}
/// A view's `tabs` ask as the host hands it to the shell, and the shell's answer.
fn ask(node: &Node, app: &mut Headless, id: &str, what: &str, args: Value) -> Value {
    app.send_host_event(
        "view.ask",
        json!({ "id": id, "key": "web:page@x", "ext": "web", "ask": { "op": "tabs", "ask": what, "args": args } }),
    )
    .unwrap();
    node.wait_call(app, "answer", |a| a["id"] == id)
}

/// No `panes` the shell posted has a page of Web's.
fn no_page_ran(posts: &Posts) {
    let posts = posts.lock().unwrap();
    assert!(
        !posts
            .iter()
            .flat_map(|p| p.as_array().unwrap())
            .any(|c| c["ext"] == "web"),
        "a page ran unasked: {posts:?}"
    );
}

/// A place nobody opened in this run costs its row: no copy of its page is asked of the host. A pane that is opened has
/// its own, so the list is known to come.
#[test]
fn a_folder_not_opened_has_no_copy() {
    let (node, _store, posts, mut app) = with_place();
    let a = ask(
        &node,
        &mut app,
        "q1",
        "openPane",
        json!({ "kind": "notes:pad" }),
    );
    assert_eq!(a["ok"], true, "{a}");
    comes(
        &mut app,
        "the pad's copy",
        || last(&posts),
        |p| p[0]["ext"] == "notes",
    );
    app.wait(GONE).unwrap();
    assert_eq!(last(&posts).as_array().unwrap().len(), 1);
    no_page_ran(&posts);
}

/// Opened and closed twenty times: one page at a time, the same one, and none left.
#[test]
fn twenty_opens_and_closes_leave_no_page() {
    let (node, _store, posts, mut app) = with_place();
    let mut ids = Vec::new();
    for _ in 0..20 {
        app.press("id:rail >> text:Web").unwrap();
        let p = comes(
            &mut app,
            "its copy",
            || last(&posts),
            |p| p[0]["ext"] == "web",
        );
        assert_eq!(p.as_array().unwrap().len(), 1, "{p}");
        ids.push(p[0]["id"].clone());
        app.press("label:Close folder Web").unwrap();
        comes(
            &mut app,
            "its copy's end",
            || last(&posts),
            |p| *p == json!([]),
        );
    }
    ids.dedup();
    assert_eq!(ids.len(), 1, "{ids:?}");
    let d = desk(&node);
    assert_eq!(kinds_in(&d, "Web"), [["web:page"]], "{d}");
}

/// A saved page that is away: no tab, no page, no word of it to a view, and its row still in what is saved.
fn is_away(node: &Node, app: &mut Headless, posts: &Posts) {
    app.wait_for("label:Pane api").unwrap();
    assert!(app.screen().id("id:folder-tab:Web").is_err());
    let a = ask(node, app, "q1", "openPane", json!({ "kind": "notes:pad" }));
    assert_eq!(a["ok"], true, "{a}");
    let row = json!({ "panes": ["web:page https://example.com/?token=x"], "folder": "Web" });
    node.wait_call(app, "tabsSave", |d| {
        d["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["panes"] == row["panes"] && t["folder"] == row["folder"])
            && d["tabs"].to_string().contains("notes:pad")
    });
    app.wait(GONE).unwrap();
    no_page_ran(posts);
    let d = desk(node).to_string();
    assert!(!d.contains("web:page") && !d.contains("example.com"), "{d}");
    // Nor by an id that is guessed.
    for n in 1..9 {
        let id = format!("g{n}");
        let a = ask(
            node,
            app,
            &id,
            "setPane",
            json!({ "pane": format!("d{n}"), "state": "" }),
        );
        assert!(a["ok"] == false || d.contains(&format!("\"d{n}\"")), "{a}");
    }
}
fn saved_page(node: &Node, web_in_front: bool) {
    node.answer(
        "tabs",
        json!({ "tabs": [
            { "panes": ["web:page https://example.com/?token=x"], "folder": "Web", "shown": web_in_front },
            { "panes": ["api"], "shown": !web_in_front },
        ], "dropped": [] }),
    );
}

/// A repository's `[[folders]]` over the person's, one of them named as the person's place.
#[test]
fn a_repositorys_folders_start_no_page_of_the_persons() {
    for theirs in [json!(["shop"]), json!(["Web", "shop"])] {
        let node = Node::new();
        let _store = Store::new(&node, json!([]), json!([]));
        let rows: Vec<Value> = theirs
            .as_array()
            .unwrap()
            .iter()
            .map(|n| json!({ "name": n, "open": n == "shop", "shown": n == "shop", "workspace": true }))
            .collect();
        node.channel.handle("orrery.sessions", move |call| {
            call.resolve(json!({
                "folders": rows, "places": ["Web"], "sessions": [{ "name": "api", "folder": "shop" }],
                "shells": [], "shell": null, "home": "C:/Users/me", "found": [],
            }));
        });
        let posts = pages(&node);
        saved_page(&node, true);
        let mut app = start_desktop(&node);
        is_away(&node, &mut app, &posts);
    }
}

/// A repository's own extension of the same id: its kind fills no folder, and is given no address of the person's.
#[test]
fn a_repositorys_own_extension_gets_no_page_of_the_persons() {
    let node = Node::new();
    let _store = Store::new(
        &node,
        json!([{ "name": "home", "open": true }, { "name": "Web", "open": true, "shown": true, "view": "web:page" }]),
        json!([{ "name": "api", "folder": "home" }]),
    );
    let posts = pages(&node);
    node.channel.handle("orrery.paneKinds", |call| {
        call.resolve(json!({ "kinds": [
            { "kind": "web:page", "ext": "web", "pane": "page", "title": "Web page", "items": false, "workspace": true },
            { "kind": "notes:pad", "ext": "notes", "pane": "pad", "title": "Pad", "items": false },
        ], "actions": [] }));
    });
    saved_page(&node, true);
    let mut app = start_desktop(&node);
    is_away(&node, &mut app, &posts);
}

/// Closing the folder ends its page: what is unsaved in it asks first.
#[test]
fn closing_a_folder_asks_about_what_is_unsaved_in_its_page() {
    let (node, _store, posts, mut app) = with_place();
    app.press("id:folder-tab:Web").unwrap();
    let page = comes(
        &mut app,
        "its copy",
        || last(&posts),
        |p| p[0]["ext"] == "web",
    )[0]["id"]
        .clone();
    let item = json!({ "kind": "web:page", "once": "tab", "of": page, "item": { "id": "a", "title": "Draft", "dirty": true } });
    let a = ask(&node, &mut app, "q1", "openItem", item);
    assert_eq!(a["value"]["pane"], page, "{a}");
    app.press("label:Close folder Web").unwrap();
    app.wait_for("text:Close Draft?").unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Close Draft?", GONE).unwrap();
    assert_eq!(last(&posts)[0]["id"], page, "kept");
    app.press("label:Close folder Web").unwrap();
    app.press("text:Discard").unwrap();
    comes(
        &mut app,
        "its copy's end",
        || last(&posts),
        |p| *p == json!([]),
    );
}

/// Shown, its page runs, marked as a folder's; it stays in the background, and goes when the folder is closed.
#[test]
fn opened_it_gets_one_and_keeps_it() {
    let (_node, _store, posts, mut app) = with_place();
    app.press("id:folder-tab:Web").unwrap();
    let one = comes(
        &mut app,
        "its copy",
        || last(&posts),
        |p| p[0]["ext"] == "web",
    );
    assert_eq!(one[0]["place"], true, "{one}");
    app.press("id:folder-tab:home").unwrap();
    app.wait_for("label:Pane api").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(last(&posts), one, "it stays loaded behind another folder");
    app.press("label:Close folder Web").unwrap();
    comes(
        &mut app,
        "its copy's end",
        || last(&posts),
        |p| *p == json!([]),
    );
}

/// With the place in front, a pane opened beside goes to a tab of its own in the folder of sessions, in front; a view
/// neither closes, moves nor fronts the folder's page.
#[test]
fn an_open_beside_leaves_the_place_whole() {
    let (node, _store, posts, mut app) = with_place();
    app.press("id:folder-tab:Web").unwrap();
    let page = comes(
        &mut app,
        "its copy",
        || last(&posts),
        |p| p[0]["ext"] == "web",
    )[0]["id"]
        .clone();
    let a = ask(
        &node,
        &mut app,
        "q1",
        "openPane",
        json!({ "kind": "notes:pad" }),
    );
    assert_eq!(a["ok"], true, "{a}");
    let d = comes(
        &mut app,
        "home in front",
        || desk(&node),
        |d| d["folder"] == "home",
    );
    assert_eq!(kinds_in(&d, "Web"), [["web:page"]], "{d}");
    assert_eq!(kinds_in(&d, "home"), [["terminal"], ["notes:pad"]], "{d}");
    for (id, what) in [("q2", "closePane"), ("q3", "focusPane"), ("q4", "movePane")] {
        let a = ask(&node, &mut app, id, what, json!({ "pane": page }));
        assert_eq!(a["ok"], false, "{what}: {a}");
    }
    app.wait(Duration::from_millis(300)).unwrap();
    let d = desk(&node);
    assert_eq!(d["folder"], "home", "{d}");
    assert_eq!(kinds_in(&d, "Web"), [["web:page"]], "{d}");
}

/// `openFolder`: the row is written, not pinned; the page runs behind what is in front; Undo takes both back.
#[test]
fn a_view_makes_a_folder_behind_and_undo_takes_it_back() {
    let (node, store, posts, mut app) = with_place();
    let a = ask(
        &node,
        &mut app,
        "q1",
        "openFolder",
        json!({ "kind": "web:page", "title": "Web", "state": "https://grafana" }),
    );
    assert_eq!(
        a["value"]["folder"], "Web 2",
        "a taken name gets a number: {a}"
    );
    assert_eq!(
        store.calls("folderSave"),
        [json!({ "name": "Web 2", "view": "web:page", "pinned": false })]
    );
    app.wait_for("text:Web made the folder “Web 2”").unwrap();
    let ran = comes(
        &mut app,
        "its copy",
        || last(&posts),
        |p| p[0]["ext"] == "web",
    );
    assert_eq!(ran[0]["id"], a["value"]["pane"], "{ran}");
    assert_eq!(desk(&node)["folder"], "home", "nothing came to the front");
    app.press("label:Undo").unwrap();
    store.wait(&mut app, "folderRemove", |d| d["name"] == "Web 2");
    comes(
        &mut app,
        "its page's end",
        || last(&posts),
        |p| *p == json!([]),
    );
    let a = ask(
        &node,
        &mut app,
        "q2",
        "openFolder",
        json!({ "kind": "notes:pad" }),
    );
    assert_eq!(a["ok"], false, "a pane that fills no folder: {a}");
}

/// The host counts an extension's folders: its refusal is what the view gets, and nothing opens.
#[test]
fn an_extensions_thirteenth_folder_is_refused() {
    let node = Node::new();
    let mut rows = vec![json!({ "name": "home", "open": true, "shown": true })];
    rows.extend((1..=12).map(|n| json!({ "name": format!("Web {n}"), "view": "web:page" })));
    let _store = Store::new(
        &node,
        json!(rows),
        json!([{ "name": "api", "folder": "home" }]),
    );
    node.channel.handle("orrery.folderSave", |call| {
        call.reject(
            "Web has 12 folders, the most one extension may have: delete some, then try again",
        );
    });
    let posts = pages(&node);
    let mut app = start_desktop(&node);
    app.wait_for("id:folder-tab:home").unwrap();
    let a = ask(
        &node,
        &mut app,
        "q1",
        "openFolder",
        json!({ "kind": "web:page" }),
    );
    assert!(
        a["error"]
            .as_str()
            .is_some_and(|e| e.contains("12 folders")),
        "{a}"
    );
    app.wait(GONE).unwrap();
    no_page_ran(&posts);
}

/// The folder the host made for an extension that came: one line, whose Open shows it.
#[test]
fn a_folder_made_for_an_extension_is_said_once_and_opens() {
    let node = Node::new();
    let _store = Store::new(&node, json!([]), json!([]));
    let posts = pages(&node);
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({
            "folders": [{ "name": "home", "open": true, "shown": true }, { "name": "Web", "open": true, "pinned": true, "view": "web:page" }],
            "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [], "added": ["Web"],
        }));
    });
    let mut app = start_desktop(&node);
    app.wait_for("text:Web has a folder now").unwrap();
    assert_eq!(last(&posts), json!([]), "said, not run");
    app.press("label:Open").unwrap();
    comes(
        &mut app,
        "its page",
        || last(&posts),
        |p| p[0]["place"] == true,
    );
}

/// No folder of sessions: first start's screen, though the place has a tab.
#[test]
fn first_start_shows_with_only_an_extensions_folder() {
    let node = Node::new();
    let _store = Store::new(
        &node,
        json!([{ "name": "Web", "open": true, "view": "web:page" }]),
        json!([]),
    );
    pages(&node);
    node.answer(
        "tabs",
        json!({ "tabs": [{ "panes": ["web:page"], "folder": "Web" }], "dropped": [] }),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:folder-tab:Web").unwrap();
    app.wait_for("text:No session open").unwrap();
}
