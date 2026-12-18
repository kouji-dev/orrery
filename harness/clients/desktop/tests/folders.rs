//! Folders are the top bar's tabs, and a folder's sessions are tabs under it (decision 0179), against the host's own
//! store over a real `config-ade.toml` (`common/sessions.rs` `HostFile`): the open folders in the top bar, the strip
//! of the folder in front, the sidebar's folders, what closing keeps, the list of sessions with no tab, New session in
//! the folder, `home`, what is restored at start, and the keys that go round the folders.

mod common;
#[path = "common/sessions.rs"]
mod store;

use std::time::Duration;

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
