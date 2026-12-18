//! The path fields' Choose button (`ui/path-field.tsx`): a folder picked fills New session's Directory and Create
//! starts there; a cancelled dialog changes nothing; Settings › Terminals' Command picks a file; a session on another
//! machine has the button off. `orrery.pickPath` is the fake host's: the system's dialog never opens in a test.

mod common;

use common::*;
use serde_json::json;

const FOLDER: &str = "label:Choose a folder…";
const FILE: &str = "label:Choose a file…";

/// No session open: the rail's + opens New session.
fn new_session(node: &Node) -> nsh_testing::Headless {
    let mut app = start(node);
    app.wait_for("text:No session open").unwrap();
    app.press("id:rail >> label:New session").unwrap();
    app.wait_for("text:Opens your shell in ~").unwrap();
    app
}

#[test]
fn a_folder_picked_fills_directory_and_create_starts_there() {
    let node = Node::new();
    node.answer("pickPath", json!({ "path": "C:/p/picked" }));
    let mut app = new_session(&node);
    app.press(FOLDER).unwrap();
    let asked = node.wait_call(&mut app, "pickPath", |_| true);
    assert_eq!(asked["kind"], "folder");
    // An empty field gives no start: the dialog opens where the system says.
    assert!(asked["start"].is_null());
    app.wait_for("text:Opens your shell in C:/p/picked")
        .unwrap();
    app.press("text:Create").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["cwd"], "C:/p/picked");
}

#[test]
fn a_cancelled_dialog_changes_nothing_and_starts_in_the_typed_folder() {
    let node = Node::new();
    let mut app = new_session(&node);
    let field = field_after(&app, "text:DIRECTORY");
    app.type_text(&field, "C:/p/shop").unwrap();
    app.wait_for("text:Opens your shell in C:/p/shop").unwrap();
    app.press(FOLDER).unwrap();
    let asked = node.wait_call(&mut app, "pickPath", |_| true);
    assert_eq!(asked["start"], "C:/p/shop");
    app.wait(GONE).unwrap();
    app.wait_for("text:Opens your shell in C:/p/shop").unwrap();
}

#[test]
fn settings_command_picks_a_file() {
    let node = Node::new();
    node.answer("pickPath", json!({ "path": "C:/tools/zsh.exe" }));
    let mut app = start(&node);
    app.wait_for("text:Commands").unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    if app.shows("Create") {
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:Create", GONE).unwrap();
    }
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^Terminals$/").unwrap();
    app.wait_for("text:ADD A SHELL").unwrap();
    app.type_text("label:Shell name", "zsh").unwrap();
    app.press(FILE).unwrap();
    assert_eq!(
        node.wait_call(&mut app, "pickPath", |_| true)["kind"],
        "file"
    );
    app.wait_for("text:C:/tools/zsh.exe").unwrap();
    app.press("text:Add >> nth=0").unwrap();
    let saved = node.wait_call(&mut app, "shellSave", |_| true);
    assert_eq!(saved["shell"]["command"], "C:/tools/zsh.exe");
}

#[test]
fn a_session_on_another_machine_has_the_button_off() {
    let node = Node::new();
    node.answer(
        "sessions",
        json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": [{ "name": "api", "folder": "home", "dir": "/home/me/api", "machine": "devbox" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }),
    );
    node.answer(
        "machines",
        json!([
            { "name": orrery_app::machines::LOCAL, "ssh": null, "how": "local", "detail": null, "unused": false, "local": true, "state": "connected" },
            { "name": "devbox", "ssh": "me@devbox", "how": "ssh", "detail": null, "unused": false, "local": false, "state": "connected" },
        ]),
    );
    // Its tab is open (restored); the session's menu is the tab's context menu.
    node.answer(
        "tabs",
        json!({ "tabs": [{ "panes": ["api"], "shown": true }], "dropped": [] }),
    );
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab api").unwrap();
    app.right_click("label:Tab api").unwrap();
    app.press("id:menu >> label:Edit session…").unwrap();
    app.wait_for("text:Edit session").unwrap();
    let off = "label:The picker shows this computer's folders: type the path on devbox";
    app.wait_for(off).unwrap();
    // Nothing to press: the dialog would show this computer's folders.
    let _ = app.press(off);
    node.never(&mut app, "pickPath", |_| true);
}
