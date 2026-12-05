//! The shell's screens, pressed and typed through: Commands, Keys, Settings, Add-ons, Machines, Layout, Welcome and
//! What's new, with what each writes through the host read off the fake (`common`).

mod common;

use common::*;
use serde_json::{Value, json};

fn one_agent(node: &Node) {
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
}

const COMMANDS: &str = "text:Type a command";

#[test]
fn commands_filters_as_you_type_and_enter_runs_the_one_picked() {
    let node = Node::new();
    one_agent(&node);
    let mut app = start(&node);
    app.wait_for("text:Commands").unwrap();
    app.press("text:Commands").unwrap();
    app.wait_for(COMMANDS).unwrap();
    app.wait_for("text:Machines").unwrap();
    app.type_text(COMMANDS, "ext").unwrap();
    app.wait_for_gone("text:Machines", GONE).unwrap();
    app.wait_for("text:Extensions").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:Extensions for your workspace and for Orrery's agent").unwrap();
}

#[test]
fn keys_lists_the_presets_chords() {
    let node = Node::new();
    one_agent(&node);
    let mut about = about();
    about["keys"]["preset"] = json!("vscode");
    node.answer("about", about);
    let mut app = start(&node);
    app.wait_for("text:keys").unwrap();
    app.press("text:keys").unwrap();
    app.wait_for("text:Go to a file, agent or command").unwrap();
    app.wait_for("text:ctrl+p").unwrap();
    app.wait_for("text:ctrl+shift+p").unwrap();
    app.wait_for("text:ctrl+shift+n").unwrap();
}

fn settings(node: &Node) -> nsh_testing::Headless {
    one_agent(node);
    let mut app = start(node);
    app.wait_for("text:Spawn").unwrap();
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app
}

fn setting(node: &Node, app: &mut nsh_testing::Headless, key: Value, value: &str) {
    node.wait_call(app, "setting", |d| d["key"] == key && d["value"] == value);
}

#[test]
fn settings_writes_the_leader_and_shows_a_refusal() {
    let node = Node::new();
    node.on("setting", |d: &Value| {
        if d["value"] == "ctrl+" {
            Err("`ctrl+` is not a key: write the leader like ctrl+space or alt+a".into())
        } else {
            Ok(json!({ "file": "C:/Users/me/.orrery/config-ade.toml" }))
        }
    });
    let mut app = settings(&node);
    app.clear("label:Leader key").unwrap();
    app.type_text("label:Leader key", "ctrl+").unwrap();
    app.press("text:Save").unwrap();
    setting(&node, &mut app, json!(["keys", "leader"]), "ctrl+");
    app.wait_for("text:/is not a key: write the leader like ctrl\\+space or alt\\+a/").unwrap();

    app.clear("label:Leader key").unwrap();
    app.type_text("label:Leader key", "alt+a").unwrap();
    app.press("text:Save").unwrap();
    setting(&node, &mut app, json!(["keys", "leader"]), "alt+a");
    app.wait_for_gone("text:/is not a key/", GONE).unwrap();
}

#[test]
fn settings_theme_buttons_write_the_look() {
    let node = Node::new();
    let mut app = settings(&node);
    app.press("text:Appearance").unwrap();
    app.wait_for("text:[look] theme").unwrap();
    app.press("text:Light").unwrap();
    setting(&node, &mut app, json!(["look", "theme"]), "light");
}

#[test]
fn settings_updates_and_notifications_rows_write_their_keys() {
    let node = Node::new();
    let mut app = settings(&node);
    app.press("text:Updates").unwrap();
    app.wait_for("text:[updates] mode").unwrap();
    app.press("text:Install").unwrap();
    setting(&node, &mut app, json!(["updates", "mode"]), "auto");
    app.press("text:Beta").unwrap();
    setting(&node, &mut app, json!(["updates", "channel"]), "beta");

    app.press("text:Notifications").unwrap();
    app.wait_for("text:[notifications] when").unwrap();
    app.press("text:Always").unwrap();
    setting(&node, &mut app, json!(["notifications", "when"]), "always");
    // Needs you, on now: its switch turns it off.
    app.press("text:On >> nth=0").unwrap();
    setting(&node, &mut app, json!(["notifications", "needs-you"]), "false");
}

/// Files installed; Changes listed and not, asking to run git.
fn addons(node: &Node) -> nsh_testing::Headless {
    one_agent(node);
    node.answer(
        "extensions",
        json!({ "installed": [{ "id": "files", "title": "Files", "description": "Your project's files as a tree.", "version": "0.2.0", "kinds": ["workspace"], "views": ["tree"], "dev": false, "requires": [] }], "broken": [] }),
    );
    node.answer(
        "browse",
        json!([
            { "id": "changes", "name": "Changes", "description": "What your agent changed, as a diff.", "version": "0.3.0", "groups": ["workspace"], "installed": false, "requires": [{ "aspect": "spawn", "scope": ["git"] }] },
            { "id": "files", "name": "Files", "description": "Your project's files as a tree.", "version": "0.2.0", "groups": ["workspace"], "installed": true, "requires": [] },
        ]),
    );
    let mut app = start(node);
    app.wait_for("text:Spawn").unwrap();
    app.press(&bar_icon(&app, ADDONS)).unwrap();
    app.wait_for("text:Changes").unwrap();
    app.wait_for("text:Files").unwrap();
    app
}

#[test]
fn addons_filter_then_install_asks_first() {
    let node = Node::new();
    let mut app = addons(&node);
    app.type_text("label:Search extensions", "chan").unwrap();
    app.wait_for_gone("text:Files", GONE).unwrap();
    app.wait_for("text:Changes").unwrap();

    app.press("text:Install").unwrap();
    app.wait_for("text:Install Changes 0.3.0").unwrap();
    app.wait_for("text:git").unwrap();
    node.never(&mut app, "install", |_| true);
    app.press("text:Allow and install").unwrap();
    let install = node.wait_call(&mut app, "install", |_| true);
    assert_eq!(install["id"], "changes");
}

#[test]
fn addons_remove_asks_first() {
    let node = Node::new();
    let mut app = addons(&node);
    app.press("text:Remove").unwrap();
    app.wait_for("text:/Remove Files\\?/").unwrap();
    node.never(&mut app, "remove", |_| true);
}

#[test]
fn add_a_machine_is_refused_until_its_name_and_address_hold() {
    let node = Node::new();
    one_agent(&node);
    let mut app = start(&node);
    app.wait_for("text:Spawn").unwrap();
    app.press(&bar_icon(&app, MACHINES)).unwrap();
    app.wait_for("text:+ Add a machine").unwrap();
    app.press("text:+ Add a machine").unwrap();
    app.wait_for("text:SSH ADDRESS").unwrap();

    // Empty: the host's check refuses it, and the screen says how to write it.
    app.press("text:Connect").unwrap();
    node.wait_call(&mut app, "machineCheck", |d| d["name"] == "");
    app.wait_for("text:Could not connect").unwrap();
    app.wait_for("text:/Name it with letters, digits/").unwrap();
    node.never(&mut app, "machineAdd", |_| true);

    app.type_text("label:Name", "devbox").unwrap();
    app.type_text("label:SSH address", "me@devbox.example").unwrap();
    app.press("text:Try again").unwrap();
    let add = node.wait_call(&mut app, "machineAdd", |_| true);
    assert_eq!(add, json!({ "name": "devbox", "ssh": "me@devbox.example" }));
    // Added: back on the list.
    app.wait_for_gone("text:SSH ADDRESS", GONE).unwrap();
}

#[test]
fn the_layout_dialog_saves_a_view_moved_to_another_pane() {
    let node = Node::new();
    one_agent(&node);
    node.answer("views", json!([view("changes:panel", "Changes", "pane.right"), view("files:tree", "Files", "pane.left")]));
    let mut app = start(&node);
    app.wait_for("text:Spawn").unwrap();
    app.press("text:Commands").unwrap();
    app.type_text(COMMANDS, "layout").unwrap();
    app.wait_for("text:Layout: move the blocks beside the tab").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:RIGHT").unwrap();
    app.wait_for("text:LEFT").unwrap();

    app.press("text:Right").unwrap();
    app.press("text:Bottom").unwrap();
    app.wait_for("text:BOTTOM").unwrap();
    node.never(&mut app, "layout", |_| true);
    app.press("text:Save").unwrap();
    let saved = node.wait_call(&mut app, "layout", |_| true);
    assert_eq!(saved["below"], json!(["changes:panel"]));
    assert_eq!(saved["right"], json!([]));
    assert_eq!(saved["left"], json!(["files:tree"]));
    assert_eq!(saved["size"], json!({ "right": 39, "left": 32, "below": 10 }));
}

#[test]
fn welcome_ticks_a_view_and_skip_writes_it_was_seen() {
    let node = Node::new();
    let mut about = about();
    about["welcome"] = json!({ "seen": false, "version": null });
    node.answer("about", about);
    node.answer(
        "browse",
        json!([
            { "id": "files", "name": "Files", "description": "Your project's files as a tree.", "version": "0.2.0", "groups": ["workspace"], "installed": false, "requires": [] },
            { "id": "changes", "name": "Changes", "description": "What your agent changed, as a diff.", "version": "0.3.0", "groups": ["workspace"], "installed": false, "requires": [] },
        ]),
    );
    let mut app = start(&node);
    app.wait_for("text:Welcome to Orrery").unwrap();
    app.wait_for("text:Your project's files as a tree.").unwrap();

    // The checkbox before the row's title.
    let tick = left_of(&app, "text:Files", 18.0);
    app.press(&tick).unwrap();
    app.wait_for("text:Install selected (1)").unwrap();
    let tick = left_of(&app, "text:Files", 18.0);
    app.press(&tick).unwrap();
    app.wait_for("text:Install selected").unwrap();
    app.wait_for_gone("text:Install selected (1)", GONE).unwrap();

    node.never(&mut app, "setting", |d| d["key"] == json!(["welcome", "seen"]));
    app.press("text:Skip").unwrap();
    node.wait_call(&mut app, "setting", |d| d["key"] == json!(["welcome", "seen"]) && d["value"] == "true");
    node.never(&mut app, "install", |_| true);
    // Then the first run's Start.
    app.wait_for_gone("text:Welcome to Orrery", GONE).unwrap();
    app.wait_for("text:FOLDER").unwrap();
}

/// The app updated itself to 0.30.0, whose notes were not seen yet; an agent is open.
fn updated(node: &Node) -> nsh_testing::Headless {
    one_agent(node);
    let mut about = about();
    about["welcome"]["version"] = json!("0.29.0");
    node.answer("about", about);
    node.answer(
        "update",
        json!({ "state": "none", "installed": { "version": "0.30.0", "notes": "## 0.30.0\nFaster **start**.\n\n- Go to finds files" } }),
    );
    start(node)
}

#[test]
fn whats_new_opens_by_itself_after_an_update() {
    let node = Node::new();
    let mut app = updated(&node);
    app.wait_for("text:What's new in Orrery 0.30.0").unwrap();
}

#[test]
fn whats_new_shows_the_installed_versions_notes() {
    let node = Node::new();
    let mut app = updated(&node);
    app.wait_for("text:Spawn").unwrap();
    app.press("text:Commands").unwrap();
    app.type_text(COMMANDS, "what").unwrap();
    app.wait_for("text:What's new").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:What's new in Orrery 0.30.0").unwrap();
    app.wait_for("text:Faster start.").unwrap();
    app.wait_for("text:Go to finds files").unwrap();
    app.press("text:Got it").unwrap();
    node.wait_call(&mut app, "setting", |d| d["key"] == json!(["welcome", "version"]) && d["value"] == "0.30.0");
    app.wait_for_gone("text:What's new in Orrery 0.30.0", GONE).unwrap();
}
