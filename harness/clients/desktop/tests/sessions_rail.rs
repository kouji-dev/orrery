//! The rail's folders against a fake host store (`orrery.sessions` and its calls, as `app/src/sessions.rs` answers
//! them: the whole list after each), decision 0179: the sidebar lists folders only (the list, the folder in front,
//! the filter, rename by double press and F2, a refusal, New folder, delete and Undo, the folder drag, the ways into
//! the dialog, the status bar), a folder's sessions as tabs in the strip under the top bar (`id:tabstrip`, its list
//! of sessions with no tab, `id:strip-more`), and the icons-only rail (`[layout] rail = "icons"`): one plate per
//! folder, the form saved.

use crate::common;
use crate::common::sessions as store;

use common::*;
use nsh_core::{Points, geometry::point};
use nsh_testing::Headless;
use serde_json::json;
use store::*;

fn start_with_os(node: &Node, os: nsh_core::platform::Os) -> Headless {
    let mut config = nsh_engine::EngineConfig::new(orrery_desktop::shell());
    config.host = node.channel.clone();
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = nsh_core::Size::new(Points(1280.0), Points(800.0));
    config.environment.os = os;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    Headless::start(config).expect("the desktop shell starts")
}

/// Every session is in a folder (the host puts a loose one in `home`, first): home holds shell and docs, payments api,
/// infra tf; all three folders have their tab in the top bar (`open`). No tab is open in any of them.
fn homed(node: &Node) -> Store {
    Store::new(
        node,
        json!([{ "name": "home", "open": true }, { "name": "payments", "open": true }, { "name": "infra", "open": true }]),
        json!([
            { "name": "shell", "folder": "home" },
            { "name": "docs", "folder": "home", "dir": "C:/Users/me/code/docs-site", "branch": "main" },
            { "name": "api", "folder": "payments", "dir": "C:\\Users\\me\\code\\payments-service", "branch": "main", "run": "claude" },
            { "name": "tf", "folder": "infra", "dir": "C:/Users/me/code/infra" },
        ]),
    )
}

fn opened(node: &Node) -> (Store, Headless) {
    let store = homed(node);
    let mut app = start_desktop(node);
    app.wait_for("id:rail >> text:infra").unwrap();
    (store, app)
}

fn mid(app: &Headless, sel: &str) -> (f32, f32) {
    let r = rect(app, sel);
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}
/// Drags the middle of `from` onto the upper part of `to` (a row's upper half lands above it).
fn drag_onto(app: &mut Headless, from: &str, to: &str) {
    let (fx, fy) = mid(app, from);
    let r = rect(app, to);
    let (tx, ty) = (r.x + r.w / 2.0, r.y + 2.0);
    app.drag(from, point(Points(tx - fx), Points(ty - fy)))
        .unwrap();
}

/// The colour a folder's name is drawn in: the one in front has its own (the ink), the others the dimmer one.
fn name_colour(app: &Headless, name: &str) -> String {
    format!(
        "{:?}",
        app.screen()
            .span_style(&format!("id:rail >> text:{name}"))
            .unwrap()
            .color
    )
}

/// The sidebar lists the folders, one line each in the file's order, with their number of sessions, and no session at
/// all: no directory, no branch, no hint line. The top bar has a tab for each open folder.
#[test]
fn the_list_shows_only_the_folders_in_order() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    app.wait_for("text:FOLDERS").unwrap();
    let ys: Vec<f32> = ["home", "payments", "infra"]
        .iter()
        .map(|s| rect(&app, &format!("id:rail >> text:{s}")).y)
        .collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "out of order: {ys:?}");
    // No folder is described: one line each, 28 apart.
    assert!(
        ys.windows(2).all(|w| (w[1] - w[0] - 28.0).abs() < 1.0),
        "rows 28 apart: {ys:?}"
    );
    // No session row, no directory under a name, no branch.
    for session in ["shell", "docs", "api", "tf"] {
        assert!(
            app.screen()
                .id(&format!("id:rail >> text:{session}"))
                .is_err(),
            "{session} is listed in the sidebar"
        );
    }
    assert!(
        app.screen().id("text:/code.*docs-site/").is_err(),
        "no directory under the name"
    );
    // Each row says how many sessions its folder holds: home two, payments and infra one.
    assert_eq!(app.screen().count("id:rail >> text:/^2$/").unwrap(), 1);
    assert_eq!(app.screen().count("id:rail >> text:/^1$/").unwrap(), 2);
    // No hint line and no foot: `+` and its caret are in the header, above the rows.
    assert!(app.screen().id("text:/F2 renames/").is_err());
    assert!(rect(&app, "id:rail >> label:New session").y < rect(&app, "id:rail >> text:home").y);
    // The top bar has a tab for each open folder.
    for f in ["home", "payments", "infra"] {
        app.wait_for(&format!("id:folderstrip >> label:Folder {f}"))
            .unwrap();
    }
    // The status bar counts the folders and sessions.
    app.wait_for("text:3 folders · 4 sessions").unwrap();
}

/// Once one folder has a description every row has two lines, 44 apart, whatever its own second line is; the name and
/// the number are on the first, and the rows go back to one line when the last description is cleared.
#[test]
fn rows_are_44_apart_with_or_without_a_line() {
    let node = Node::new();
    let store = Store::new(
        &node,
        json!([{ "name": "home", "open": true }, { "name": "payments", "open": true, "description": "Card payments" }, { "name": "infra" }]),
        json!([{ "name": "shell", "folder": "home" }, { "name": "api", "folder": "payments", "dir": "D:/pay", "run": "claude" }]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:Card payments").unwrap();
    let ys = |app: &Headless| {
        ["home", "payments", "infra"].map(|s| rect(app, &format!("id:rail >> text:{s}")).y)
    };
    let tall = ys(&app);
    assert!(
        tall.windows(2).all(|w| (w[1] - w[0] - 44.0).abs() < 1.0),
        "rows 44 apart: {tall:?}"
    );
    // home's own line is its sessions' folder, infra's that it has none.
    app.wait_for("id:rail >> text:~").unwrap();
    app.wait_for("id:rail >> text:No sessions yet").unwrap();
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Description…").unwrap();
    let field = "label:The folder's description";
    app.wait_for(field).unwrap();
    app.clear(field).unwrap();
    app.submit(field).unwrap();
    assert_eq!(
        store.wait(&mut app, "lineSave", |_| true),
        json!({ "folder": "payments", "text": "" })
    );
    app.wait_for_gone("id:rail >> text:No sessions yet", GONE)
        .unwrap();
    let short = ys(&app);
    assert!(
        short.windows(2).all(|w| (w[1] - w[0] - 28.0).abs() < 1.0),
        "rows 28 apart again: {short:?}"
    );
}

/// A press on a folder brings it in front instead of folding it: its name takes the colour of the one in front, and
/// the strip under the top bar says how many of its sessions have no tab.
#[test]
fn a_press_brings_the_folder_in_front() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    // The first open folder is in front: home has shell and docs, neither with a tab.
    app.wait_for("label:2 more sessions").unwrap();
    let front = name_colour(&app, "home");
    assert_ne!(front, name_colour(&app, "payments"));
    app.press("id:rail >> text:payments").unwrap();
    app.wait_for("label:1 more sessions").unwrap();
    assert_eq!(
        name_colour(&app, "payments"),
        front,
        "the folder in front keeps its own colour"
    );
    assert_ne!(name_colour(&app, "home"), front);
    // Nothing folds: every folder's row is still there.
    app.wait_for("id:rail >> text:infra").unwrap();
}

/// A folder's tab in the top bar closes without closing the folder: the sidebar still lists it, and a press on its
/// row puts its tab back and brings it in front.
#[test]
fn closing_a_folders_tab_keeps_the_folder_in_the_sidebar_and_a_press_opens_it_again() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    app.wait_for("id:folder-tab:payments").unwrap();
    app.press("label:Close folder payments").unwrap();
    app.wait_for_gone("id:folder-tab:payments", GONE).unwrap();
    app.wait_for("id:rail >> text:payments").unwrap();
    app.press("id:rail >> text:payments").unwrap();
    app.wait_for("id:folder-tab:payments").unwrap();
    app.wait_for("label:1 more sessions").unwrap();
}

/// The filter keeps the folders whose own name or one of whose sessions' names has the text; it takes the header's
/// place, counts the folders it keeps, says so when none matches, and a folder is never opened by it.
#[test]
fn the_filter_keeps_folders_by_their_name_or_a_sessions_name() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    // The header's search button: the field takes the header's place.
    let field = "label:Filter sessions";
    app.press(field).unwrap();
    app.wait_for_gone("text:FOLDERS", GONE).unwrap();
    // A session's name keeps its folder.
    app.type_text(field, "api").unwrap();
    app.wait_for("id:rail >> text:payments").unwrap();
    app.wait_for_gone("id:rail >> text:home", GONE).unwrap();
    app.wait_for_gone("id:rail >> text:infra", GONE).unwrap();
    // A folder's name keeps it whole.
    app.clear(field).unwrap();
    app.type_text(field, "infra").unwrap();
    app.wait_for("id:rail >> text:infra").unwrap();
    app.wait_for_gone("id:rail >> text:payments", GONE).unwrap();
    app.clear(field).unwrap();
    app.type_text(field, "zzz").unwrap();
    app.wait_for("text:/No folder or session matches/").unwrap();
    // The count of matches beside the field.
    app.clear(field).unwrap();
    app.type_text(field, "a").unwrap();
    app.wait_for("text:/^2$/").unwrap();
}

/// A letter typed while the rail has the keys starts the filter, and Esc clears it and gives the rows back (on
/// Linux, where the driver hands a view its raw keys).
#[test]
fn typing_in_the_rail_filters_and_esc_clears_and_leaves() {
    let node = Node::new();
    let _store = homed(&node);
    // On Linux: the driver hands a view its raw keys there only (`onKeyDown`), as the rail reads a letter.
    let mut app = start_with_os(&node, nsh_core::platform::Os::Linux);
    app.wait_for("id:rail >> text:infra").unwrap();
    // A folder's press gives the rail the keys.
    app.press("id:rail >> text:payments").unwrap();
    app.wait(std::time::Duration::from_millis(600)).unwrap();
    app.press_key("z").unwrap();
    app.wait_for("text:/No folder or session matches “z”/")
        .unwrap();
    app.wait_for_gone("text:FOLDERS", GONE).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("text:FOLDERS").unwrap();
    app.wait_for("id:rail >> text:home").unwrap();
    app.wait_for("id:rail >> text:infra").unwrap();
}

/// A session with no tab is opened from the strip's list of its folder's other sessions (the sidebar no longer opens
/// sessions): a stopped one gets its terminal asked for in its directory, and its tab joins the strip.
#[test]
fn a_session_with_no_tab_is_opened_from_the_strips_list() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    app.wait_for("label:2 more sessions").unwrap();
    app.press("id:strip-more").unwrap();
    app.wait_for("id:menu >> label:shell · stopped").unwrap();
    app.press("id:menu >> label:docs · stopped").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "docs");
    assert_eq!(open["cwd"], "C:/Users/me/code/docs-site");
    // Its tab is in the strip; the list has one left.
    app.wait_for("id:tabstrip >> label:Tab docs").unwrap();
    app.wait_for("label:1 more sessions").unwrap();
}

/// A double press on a folder's name renames it in place, and Enter saves the new name.
#[test]
fn a_double_press_renames_the_folder_in_place_and_enter_saves() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.press("id:rail >> text:payments").unwrap();
    app.press("id:rail >> text:payments").unwrap();
    let field = "label:The folder's name";
    app.wait_for(field).unwrap();
    app.clear(field).unwrap();
    app.type_text(field, "billing").unwrap();
    app.submit(field).unwrap();
    assert_eq!(
        store.wait(&mut app, "folderSave", |_| true),
        json!({ "was": "payments", "name": "billing" })
    );
    app.wait_for_gone(field, GONE).unwrap();
    app.wait_for("id:rail >> text:billing").unwrap();
}

/// F2 renames the folder pressed last; a name already taken is refused with the host's words and the field stays
/// to fix it, until Esc.
#[test]
fn f2_renames_the_selected_row_and_a_refusal_keeps_the_field() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    // A folder's press selects it: nothing takes the keys from the rail.
    app.press("id:rail >> text:payments").unwrap();
    app.wait(std::time::Duration::from_millis(600)).unwrap();
    app.press_key("f2").unwrap();
    let field = "label:The folder's name";
    app.wait_for(field).unwrap();
    app.clear(field).unwrap();
    app.type_text(field, "infra").unwrap();
    app.submit(field).unwrap();
    store.wait(&mut app, "folderSave", |d| {
        d["was"] == "payments" && d["name"] == "infra"
    });
    // The host's words, and the field stays to fix it.
    app.wait_for("text:/A folder named infra exists already/")
        .unwrap();
    app.wait_for(field).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(field, GONE).unwrap();
}

/// While a session's terminal has the keys, F2 is the program's: it renames nothing in the sidebar.
#[test]
fn f2_is_the_programs_while_a_terminal_has_the_keys() {
    let node = Node::new();
    node.terminals(json!([agent(
        "t-01",
        "tf",
        "C:/Users/me/code/infra",
        "running"
    )]));
    let (_store, mut app) = opened(&node);
    // The folder pressed (the rail has the keys), then the session's tab: its terminal takes them.
    app.press("id:rail >> text:infra").unwrap();
    app.wait(std::time::Duration::from_millis(600)).unwrap();
    app.press("label:Tab tf").unwrap();
    app.wait(std::time::Duration::from_millis(600)).unwrap();
    app.press_key("f2").unwrap();
    app.wait(std::time::Duration::from_millis(400)).unwrap();
    assert!(
        app.screen().id("label:The folder's name").is_err(),
        "F2 renamed a folder while the terminal had the keys"
    );
    assert!(
        app.screen().id("label:The session's name").is_err(),
        "F2 renamed the session while the terminal had the keys"
    );
}

/// New folder (from the caret) is a field last in the list, where Enter saves it; the new folder says nothing of
/// sessions, and the status bar counts it.
#[test]
fn new_folder_appears_last_and_enter_saves_it() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.press("label:More ways to start").unwrap();
    app.press("id:menu >> label:New folder").unwrap();
    let field = "label:The new folder's name";
    app.wait_for(field).unwrap();
    app.type_text(field, "clients").unwrap();
    app.submit(field).unwrap();
    let saved = store.wait(&mut app, "folderSave", |_| true);
    assert_eq!(saved["name"], "clients");
    assert!(saved["was"].is_null());
    app.wait_for("id:rail >> text:clients").unwrap();
    app.wait_for("text:4 folders · 4 sessions").unwrap();
}

/// Deleting a folder moves its sessions to `home` (the toast says so), and Undo puts the folder back where it was
/// and its sessions in it.
#[test]
fn deleting_a_folder_moves_its_sessions_home_and_undo_puts_it_back() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Delete folder").unwrap();
    assert_eq!(
        store.wait(&mut app, "folderRemove", |_| true),
        json!({ "name": "payments" })
    );
    app.wait_for("text:Deleted folder payments · 1 session moved to home")
        .unwrap();
    app.wait_for_gone("id:rail >> text:payments", GONE).unwrap();
    app.wait_for("id:rail >> text:infra").unwrap();

    app.press("text:Undo").unwrap();
    store.wait(&mut app, "folderSave", |d| {
        d["name"] == "payments" && d["was"].is_null()
    });
    store.wait(&mut app, "folderMove", |d| {
        *d == json!({ "name": "payments", "before": "infra" })
    });
    store.wait(&mut app, "sessionMove", |d| {
        *d == json!({ "name": "api", "folder": "payments", "before": null })
    });
    app.wait_for("id:rail >> text:payments").unwrap();
    let (h, p, i) = (
        rect(&app, "id:rail >> text:home").y,
        rect(&app, "id:rail >> text:payments").y,
        rect(&app, "id:rail >> text:infra").y,
    );
    assert!(h < p && p < i, "home {h}, payments {p}, infra {i}");
}

/// Remove duplicate sessions: a folder's later session with the same folder and launcher as an earlier one goes; a
/// shell (no launcher) is never a duplicate. Undo saves it back.
#[test]
fn remove_duplicate_sessions_keeps_the_first_and_undo_saves_it_back() {
    let node = Node::new();
    let store = Store::new(
        &node,
        json!([{ "name": "payments", "open": true }]),
        json!([
            { "name": "api", "folder": "payments", "dir": "C:/code/payments", "run": "claude" },
            { "name": "api-2", "folder": "payments", "dir": "C:\\code\\payments", "run": "claude" },
            { "name": "api-work", "folder": "payments", "dir": "C:/code/payments", "run": "claude", "account": "Work" },
            { "name": "shell", "folder": "payments", "dir": "C:/code/payments" },
        ]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:payments").unwrap();
    app.right_click("id:rail >> text:payments").unwrap();
    app.press("id:menu >> label:Remove duplicate sessions")
        .unwrap();
    store.wait(&mut app, "sessionRemove", |d| {
        *d == json!({ "name": "api-2" })
    });
    app.wait_for("text:Removed 1 session that repeat another in payments")
        .unwrap();
    assert_eq!(
        store.calls("sessionRemove").len(),
        1,
        "the first, the one on another account and the shell stay"
    );

    app.press("text:Undo").unwrap();
    store.wait(&mut app, "sessionSave", |d| d["session"]["name"] == "api-2");
}

/// The header's `+`, the strip's `+` and a folder's "New session here…" all open the New session dialog.
#[test]
fn the_headers_plus_the_strips_plus_and_new_session_here_open_the_dialog() {
    for open in ["id:rail >> label:New session", "id:strip-new", "folder"] {
        let node = Node::new();
        let (_store, mut app) = opened(&node);
        app.wait_for("id:strip-new").unwrap();
        if open == "folder" {
            app.right_click("id:rail >> text:infra").unwrap();
            app.press("id:menu >> label:New session here…").unwrap();
        } else {
            app.press(open).unwrap();
        }
        // The dialog's title.
        app.wait_for("text:/^New session$/").unwrap();
    }
}

/// The caret beside `+` offers Shell in ~ first (made at once, no folder named: the host puts it in `home`) and New
/// folder after it.
#[test]
fn the_caret_offers_a_shell_in_home_and_a_new_folder() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    let caret = "label:More ways to start";
    app.press(caret).unwrap();
    app.wait_for("id:menu >> label:New folder").unwrap();
    // Under the caret, Shell in ~ first.
    let (c, shell, folder) = (
        rect(&app, caret),
        rect(&app, "id:menu >> label:Shell in ~"),
        rect(&app, "id:menu >> label:New folder"),
    );
    assert!(
        shell.y > c.y + c.h && shell.y < folder.y,
        "caret {c:?}, Shell in ~ {shell:?}, New folder {folder:?}"
    );
    app.press("id:menu >> label:Shell in ~").unwrap();
    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert!(
        saved["was"].is_null() && saved["session"].get("dir").is_none(),
        "a shell at home, made at once: {saved}"
    );

    let caret = "label:More ways to start";
    app.press(caret).unwrap();
    app.press("id:menu >> label:New folder").unwrap();
    app.wait_for("label:The new folder's name").unwrap();
}

// ── Drags: folders only (a session is moved from its tab's menu) ───────────────────────────────────────────────

/// A folder dragged onto another lands above it, in the sidebar and in the file.
#[test]
fn a_folder_dragged_onto_another_lands_above_it() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    drag_onto(
        &mut app,
        "id:rail >> text:infra",
        "id:rail >> text:payments",
    );
    assert_eq!(
        store.wait(&mut app, "folderMove", |_| true),
        json!({ "name": "infra", "before": "payments" })
    );
    let (i, p) = (
        rect(&app, "id:rail >> text:infra").y,
        rect(&app, "id:rail >> text:payments").y,
    );
    assert!(i < p, "infra {i} above payments {p}");
}

/// Web's page, one pinned folder, one place and two others.
fn grouped(node: &Node) -> (Store, Headless) {
    pages(node);
    let store = Store::new(
        node,
        json!([
            { "name": "home", "open": true }, { "name": "payments", "open": true, "pinned": true },
            { "name": "Web", "open": true, "pinned": true, "view": "web:page" }, { "name": "infra" },
        ]),
        json!([{ "name": "shell", "folder": "home" }, { "name": "api", "folder": "payments" }]),
    );
    let mut app = start_desktop(node);
    app.wait_for("id:rail >> label:Others, 2 folders").unwrap();
    app.wait_for("id:rail >> label:Pinned, 1 folder").unwrap();
    app.wait_for("id:rail >> label:Apps, 1 folder").unwrap();
    (store, app)
}

/// One save pins and places; the row leaves for Pinned when the host answered, and comes back the same way.
#[test]
fn a_drag_into_pinned_pins_and_out_unpins() {
    let node = Node::new();
    let (store, mut app) = grouped(&node);
    let (infra, payments) = ("id:rail >> text:infra", "id:rail >> text:payments");
    let (fx, fy) = mid(&app, infra);
    let r = rect(&app, payments);
    app.drag_and_hold(infra, point(Points(r.x + 4.0 - fx), Points(r.y + 2.0 - fy)))
        .unwrap();
    app.wait_for("text:pin here").unwrap();
    app.drop_held().unwrap();
    assert_eq!(
        store.wait(&mut app, "folderMove", |_| true),
        json!({ "name": "infra", "before": "payments", "pinned": true })
    );
    app.wait_for("text:✓ infra is pinned: it stays open, first in the top bar")
        .unwrap();
    app.wait_for("id:rail >> label:Pinned, 2 folders").unwrap();
    assert!(rect(&app, infra).y < rect(&app, payments).y);

    // Under the last row of Others: unpinned, last.
    let (fx, fy) = mid(&app, infra);
    let r = rect(&app, "id:rail >> text:home");
    app.drag_and_hold(
        infra,
        point(Points(r.x + 4.0 - fx), Points(r.y + r.h - 1.0 - fy)),
    )
    .unwrap();
    app.wait_for("text:unpin here").unwrap();
    app.drop_held().unwrap();
    store.wait(&mut app, "folderMove", |d| {
        *d == json!({ "name": "infra", "before": null, "pinned": false })
    });
    app.wait_for("id:rail >> label:Others, 2 folders").unwrap();
    store.never(&mut app, "folderPin");
}

/// A place neither takes a folder nor becomes one of the pinned ones.
#[test]
fn a_place_and_a_folder_do_not_land_on_each_other() {
    let node = Node::new();
    let (store, mut app) = grouped(&node);
    for (from, to) in [("infra", "Web"), ("Web", "payments"), ("Web", "infra")] {
        drag_onto(
            &mut app,
            &format!("id:rail >> text:{from}"),
            &format!("id:rail >> text:{to}"),
        );
    }
    store.never(&mut app, "folderMove");
    store.never(&mut app, "folderPin");
}

/// A filter keeps each row in its group and drops the names of the empty ones; New folder's field is under Others.
#[test]
fn the_filter_and_a_new_folder_keep_the_groups() {
    let node = Node::new();
    let (_store, mut app) = grouped(&node);
    let field = "label:Filter sessions";
    app.press(field).unwrap();
    app.type_text(field, "infra").unwrap();
    app.wait_for_gone("id:rail >> text:Pinned", GONE).unwrap();
    app.wait_for("id:rail >> label:Others, 1 folder").unwrap();
    assert!(app.screen().id("id:rail >> text:Apps").is_err());
    app.press_key("escape").unwrap();
    app.wait_for("id:rail >> text:Pinned").unwrap();
    app.press("label:More ways to start").unwrap();
    app.press("id:menu >> label:New folder").unwrap();
    let new = "label:The new folder's name";
    app.wait_for(new).unwrap();
    assert!(rect(&app, new).y > rect(&app, "id:rail >> text:infra").y);
}

/// The arrows go from row to row over the names of the groups, in the order drawn.
#[test]
fn the_arrows_jump_over_the_names() {
    let node = Node::new();
    let _store = grouped(&node).0;
    let mut app = start_with_os(&node, nsh_core::platform::Os::Linux);
    app.wait_for("id:rail >> text:Pinned").unwrap();
    app.press("id:rail >> text:payments").unwrap();
    app.wait(std::time::Duration::from_millis(600)).unwrap();
    // Over Apps' name to Web, over Others' name to home.
    for _ in 0..2 {
        app.press_key("j").unwrap();
    }
    app.press_key("enter").unwrap();
    app.wait(std::time::Duration::from_millis(200)).unwrap();
    app.wait_for("label:1 more sessions").unwrap();
    app.press("id:strip-more").unwrap();
    app.wait_for("id:menu >> label:shell · stopped").unwrap();
}

/// A press without a move, a release outside the rail and Esc during a drag all move nothing.
#[test]
fn a_press_without_a_move_a_release_outside_and_esc_move_nothing() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    // A press: it brings the folder in front, and moves nothing.
    let infra = "id:rail >> text:infra";
    app.drag(infra, point(Points(3.0), Points(2.0))).unwrap();
    // Out over the centre: nothing there to land on.
    app.drag(infra, point(Points(600.0), Points(0.0))).unwrap();
    let (fx, fy) = mid(&app, infra);
    let (tx, ty) = mid(&app, "id:rail >> text:payments");
    app.drag_and_hold(infra, point(Points(tx - fx), Points(ty - fy)))
        .unwrap();
    app.press_key("escape").unwrap();
    app.drop_held().unwrap();
    store.never(&mut app, "folderMove");
}

// ── Icons only ───────────────────────────────────────────────────────────────────────────────────────────────

/** The fixture with `[layout] rail = "icons"` in the file. */
fn icons(node: &Node) -> (Store, Headless) {
    let mut a = about();
    a["layout"]["rail"] = json!("icons");
    node.answer("about", a);
    let store = homed(node);
    let mut app = start_desktop(node);
    app.wait_for("id:rail >> label:/^Folder infra,/").unwrap();
    (store, app)
}

/// Icons only: one plate per folder, 48 wide, with no header text, filter, caret or session; nothing is written back.
#[test]
fn icons_only_lists_the_folders_48_wide() {
    let node = Node::new();
    let (_store, mut app) = icons(&node);
    app.wait_for("id:rail >> label:/^Folder home,/").unwrap();
    app.wait_for("id:rail >> label:/^Folder payments,/")
        .unwrap();
    // No session, no popover, no header text, filter or caret.
    for gone in [
        "text:api",
        "text:tf",
        "text:FOLDERS",
        "label:Filter sessions",
        "label:More ways to start",
    ] {
        assert!(
            app.screen().id(gone).is_err(),
            "{gone} is drawn in icons only"
        );
    }
    app.wait_for("id:rail >> label:New session").unwrap();
    assert!(
        rect(&app, "id:rail >> label:/^Folder payments,/").x
            + rect(&app, "id:rail >> label:/^Folder payments,/").w
            <= 48.0
    );
    // Nothing is written back: the form is the file's.
    node.never(&mut app, "setting", |d| {
        d["key"] == json!(["layout", "rail"])
    });
}

/// The groups in icons only: a line between two of them, so a plate after one is further than its neighbour.
#[test]
fn icons_only_tells_the_groups_apart_by_a_line() {
    let node = Node::new();
    let mut a = about();
    a["layout"]["rail"] = json!("icons");
    node.answer("about", a);
    let _store = Store::new(
        &node,
        json!([{ "name": "home" }, { "name": "payments", "pinned": true }, { "name": "infra" }]),
        json!([]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> label:/^Folder infra,/").unwrap();
    let y = |f: &str| rect(&app, &format!("id:rail >> label:/^Folder {f},/")).y;
    assert_eq!(y("infra") - y("home"), 32.0);
    assert_eq!(y("home") - y("payments"), 41.0, "the line and its room: 9");
    assert!(app.screen().id("id:rail >> text:Pinned").is_err());
}

/// A press on a plate brings its folder in front: the plate is selected and the strip lists that folder's sessions.
#[test]
fn a_press_on_a_plate_brings_the_folder_in_front() {
    let node = Node::new();
    let (_store, mut app) = icons(&node);
    app.wait_for("label:2 more sessions").unwrap();
    assert!(
        app.screen()
            .accessibility_state("id:rail >> label:/^Folder home,/")
            .unwrap()
            .selected
    );
    app.press("id:rail >> label:/^Folder payments,/").unwrap();
    app.wait_for("label:1 more sessions").unwrap();
    assert!(
        app.screen()
            .accessibility_state("id:rail >> label:/^Folder payments,/")
            .unwrap()
            .selected
    );
    assert!(
        !app.screen()
            .accessibility_state("id:rail >> label:/^Folder home,/")
            .unwrap()
            .selected
    );
}

/// The rail's form is written to `[layout] rail` when it changes, not before, and read at start.
#[test]
fn the_rails_form_is_saved_when_it_changes_and_read_at_start() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    node.never(&mut app, "setting", |d| {
        d["key"] == json!(["layout", "rail"])
    });
    app.press(&bar_icon(&app, SIDEBAR)).unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["layout", "rail"]) && d["value"] == "icons"
    });
    app.wait_for("id:rail >> label:/^Folder payments,/")
        .unwrap();
    app.press("label:Open the sidebar").unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["layout", "rail"]) && d["value"] == "full"
    });
    app.wait_for("text:FOLDERS").unwrap();
}
