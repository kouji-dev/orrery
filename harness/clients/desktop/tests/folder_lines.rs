//! A folder's line in the sidebar (`product/designs/run25/sidebar-lines.md`): its description, else the folder its
//! sessions share, else "No sessions yet"; typed in the row and kept in `config-ade.toml`; in the row's one label and
//! in the tooltip of an icons-only plate. How it is worked out: `ui/raildata.test.ts`; the rows' heights:
//! `sessions_rail.rs`.

use crate::common;
use crate::common::sessions as store;

use common::*;
use nsh_testing::Headless;
use serde_json::json;
use store::*;

const FIELD: &str = "label:The folder's description";
const LONG: &str = "Card payments, refunds and the partial captures the new terminal sends twice";

/// payments (described) with api, which needs the person, and web; infra with tf and lab, side by side; misc empty.
fn described(node: &Node) -> Store {
    node.terminals(json!([agent(
        "t-01",
        "api",
        "C:/Users/me/code/pay",
        "needs-you"
    )]));
    Store::new(
        node,
        json!([{ "name": "payments", "open": true, "shown": true, "pinned": true, "description": LONG }, { "name": "infra" }, { "name": "misc" }]),
        json!([
            { "name": "api", "folder": "payments", "dir": "C:/Users/me/code/pay", "run": "claude" },
            { "name": "web", "folder": "payments", "dir": "D:/web" },
            { "name": "tf", "folder": "infra", "dir": "C:\\Users\\me\\code\\infra\\tf" },
            { "name": "lab", "folder": "infra", "dir": "C:/Users/me/code/infra/lab" },
        ]),
    )
}

/// `payments` in the file as the app keeps it, with `description` when there is one, and api in it.
fn file(description: &str) -> String {
    format!(
        "[[folders]]\nname = \"payments\"\nopen = true\nshown = true\n{description}[[folders]]\nname = \"infra\"\n[[sessions]]\nid = \"s-api\"\nname = \"api\"\nfolder = \"payments\"\ndir = \"D:/pay\"\n"
    )
}

fn describe(app: &mut Headless, folder: &str) {
    app.right_click(&format!("id:rail >> text:{folder}"))
        .unwrap();
    app.press("id:menu >> label:Description…").unwrap();
    app.wait_for(FIELD).unwrap();
}

#[test]
fn a_folder_shows_its_description_then_its_path_then_no_sessions_yet() {
    let node = Node::new();
    let _store = described(&node);
    let mut app = start_desktop(&node);
    for (folder, line) in [
        ("payments", LONG),
        ("infra", "~/code/infra"),
        ("misc", "No sessions yet"),
    ] {
        app.wait_for(&format!("id:rail >> text:{line}")).unwrap();
        let name = rect(&app, &format!("id:rail >> text:{folder}"));
        let line = rect(&app, &format!("id:rail >> text:{line}"));
        assert!(
            line.x == name.x && line.y >= name.y + name.h - 1.0 && line.y < name.y + 24.0,
            "{folder}'s line is under its name: {name:?} {line:?}"
        );
    }
}

#[test]
fn description_is_typed_in_the_row_and_saved() {
    let node = Node::new();
    let host = HostFile::new(&node, &file(""));
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:payments").unwrap();
    describe(&mut app, "payments");
    // Esc leaves it as it was.
    app.type_text(FIELD, "no").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(FIELD, GONE).unwrap();
    node.never(&mut app, "lineSave", |_| true);
    // One over 120 characters is refused, and stays in the field to be cut.
    describe(&mut app, "payments");
    app.type_text(FIELD, &"x".repeat(121)).unwrap();
    app.submit(FIELD).unwrap();
    app.wait_for("text:/A line is 120 characters at most, this one has 121/")
        .unwrap();
    app.wait_for(FIELD).unwrap();
    app.clear(FIELD).unwrap();
    app.type_text(FIELD, "Card payments").unwrap();
    app.submit(FIELD).unwrap();
    app.wait_for("id:rail >> text:Card payments").unwrap();
    app.wait_for_gone(FIELD, GONE).unwrap();
    assert!(
        host.text().contains("description = \"Card payments\""),
        "{}",
        host.text()
    );
}

/// One written by hand too, past the 120 characters the app itself writes.
#[test]
fn undo_of_a_delete_brings_the_description_back() {
    let node = Node::new();
    let long = format!("Card payments {}", "x".repeat(286));
    let host = HostFile::new(&node, &file(&format!("description = \"{long}\"\n")));
    let mut app = start_desktop(&node);
    let line = format!("id:rail >> text:{long}");
    app.wait_for(&line).unwrap();
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Delete folder").unwrap();
    app.wait_for_gone("id:rail >> text:payments", GONE).unwrap();
    app.press("text:Undo").unwrap();
    app.wait_for(&line).unwrap();
    app.wait_for("text:✓ payments is back, with its sessions")
        .unwrap();
    assert!(
        host.text().contains(&format!("description = \"{long}\"")),
        "{}",
        host.text()
    );
}

/// Icons only has no room for a line: a plate's tooltip has it, and Description… says where it is typed.
#[test]
fn the_tooltip_of_a_plate_has_the_line() {
    let node = Node::new();
    let mut a = about();
    a["layout"]["rail"] = json!("icons");
    node.answer("about", a);
    let _store = described(&node);
    let mut app = start_desktop(&node);
    // A screen reader hears the plate as it hears the full row.
    let infra = "id:rail >> label:Folder infra, ~/code/infra, 2 sessions";
    let payments =
        format!("id:rail >> label:Folder payments, {LONG}, 2 sessions, pinned, 1 needs you");
    app.wait_for(&payments).unwrap();
    app.wait_for(infra).unwrap();
    app.hover(infra).unwrap();
    app.wait_for("text:/^infra\\s+~\\/code\\/infra\\s+2 sessions$/")
        .unwrap();
    app.hover("id:rail >> label:Folder misc, No sessions yet")
        .unwrap();
    app.wait_for("text:/^misc\\s+No sessions yet$/").unwrap();
    app.right_click(infra).unwrap();
    app.press("id:menu >> label:Description…").unwrap();
    app.wait_for("text:/infra is described in its row: show the full sidebar/")
        .unwrap();
    assert!(app.screen().id(FIELD).is_err());
}

#[test]
fn one_label_says_the_whole_row() {
    let node = Node::new();
    let _store = described(&node);
    let mut app = start_desktop(&node);
    for label in [
        &format!("Folder payments, {LONG}, 2 sessions, pinned, 1 needs you"),
        "Folder infra, ~/code/infra, 2 sessions",
        "Folder misc, No sessions yet",
    ] {
        app.wait_for(&format!("id:rail >> label:{label}")).unwrap();
    }
}

#[test]
fn at_220_points_the_line_ends_in_dots_and_the_number_shows() {
    let node = Node::new();
    let mut params = node.channel.params();
    params.insert(
        "sizes".into(),
        json!({ "right": 39, "left": 20, "below": 10 }),
    );
    node.channel.set_params(params);
    let _store = described(&node);
    let mut app = start_desktop(&node);
    app.wait_for(&format!("id:rail >> text:{LONG}")).unwrap();
    let row = rect(
        &app,
        &format!("id:rail >> label:Folder payments, {LONG}, 2 sessions, pinned, 1 needs you"),
    );
    assert_eq!(row.x + row.w, 220.0 - 1.0 - 6.0, "the narrowest sidebar");
    let line = rect(&app, &format!("id:rail >> text:{LONG}"));
    assert!(
        line.h <= 17.0 && line.x + line.w <= row.x + row.w - 7.0,
        "one line, cut inside the row: {line:?} in {row:?}"
    );
    let name = rect(&app, "id:rail >> text:payments");
    let number = rect(
        &app,
        &format!(
            "id:rail >> label:Folder payments, {LONG}, 2 sessions, pinned, 1 needs you >> text:2"
        ),
    );
    assert!(
        number.w > 0.0 && number.x + number.w <= row.x + row.w - 7.0 && number.y < name.y + name.h,
        "the number is whole, beside the name: {number:?}"
    );
}
