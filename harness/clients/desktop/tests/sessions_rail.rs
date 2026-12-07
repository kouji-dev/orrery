//! The rail's folders and sessions against a fake host store (`orrery.sessions` and its calls, as
//! `app/src/sessions.rs` answers them: the whole list after each): the list, fold, filter, open, rename (double
//! press, F2, a refusal), New folder, delete and Undo, the drags, the ways into the dialog, and the status bar; and the
//! icons-only rail (`[layout] rail = "icons"`): its root items, a folder's popover, the form saved.

mod common;
#[path = "common/sessions.rs"]
mod store;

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

fn opened(node: &Node) -> (Store, Headless) {
    let store = fixture(node);
    let mut app = start_desktop(node);
    app.wait_for("text:tf").unwrap();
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
    app.drag(from, point(Points(tx - fx), Points(ty - fy))).unwrap();
}

#[test]
fn the_list_shows_loose_sessions_first_then_each_folder() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    app.wait_for("text:SESSIONS").unwrap();
    let ys: Vec<f32> = ["shell", "docs", "payments", "api", "infra", "tf"].iter().map(|s| rect(&app, &format!("id:rail >> text:{s}")).y).collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "out of order: {ys:?}");
    // One line each, 24 apart: the branch on the same line, the directory only in the tooltip.
    assert!((rect(&app, "id:rail >> text:docs").y - rect(&app, "id:rail >> text:shell").y - 24.0).abs() < 1.0, "rows 24 apart");
    assert!((rect(&app, "id:rail >> text:main >> nth=0").y - rect(&app, "id:rail >> text:docs").y).abs() < 4.0, "the branch is on the row's line");
    assert!(app.screen().id("text:/code.*docs-site/").is_err(), "no directory under the name");
    // No hint line and no foot: `+` and its caret are in the header.
    assert!(app.screen().id("text:/F2 renames/").is_err());
    assert!(rect(&app, "id:rail >> label:New session").y < rect(&app, "id:rail >> text:shell").y);
    // The status bar counts the folders and sessions.
    app.wait_for("text:2 folders · 4 sessions").unwrap();
}

#[test]
fn a_rows_tooltip_carries_its_directory_and_branch() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    app.hover("text:docs").unwrap();
    app.wait_for("text:/~.code.docs-site · main/").unwrap();
}

#[test]
fn a_folder_folds_and_unfolds() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    app.press("text:payments").unwrap();
    app.wait_for_gone("text:api", GONE).unwrap();
    app.wait_for("text:tf").unwrap();
    app.wait(std::time::Duration::from_millis(600)).unwrap();
    app.press("text:payments").unwrap();
    app.wait_for("text:api").unwrap();
}

#[test]
fn the_filter_keeps_sessions_by_name_folder_or_directory() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    // The header's search button: the field takes the header's place.
    let field = "label:Filter sessions";
    app.press(field).unwrap();
    app.wait_for_gone("text:SESSIONS", GONE).unwrap();
    app.type_text(field, "payments-serv").unwrap();
    app.wait_for("text:api").unwrap();
    app.wait_for_gone("text:docs", GONE).unwrap();
    app.wait_for_gone("text:tf", GONE).unwrap();
    // A folder's name keeps it whole.
    app.clear(field).unwrap();
    app.type_text(field, "infra").unwrap();
    app.wait_for("text:tf").unwrap();
    app.wait_for_gone("text:api", GONE).unwrap();
    app.clear(field).unwrap();
    app.type_text(field, "zzz").unwrap();
    app.wait_for("text:/No session or folder matches/").unwrap();
    // The count of matches beside the field.
    app.clear(field).unwrap();
    app.type_text(field, "a").unwrap();
    app.wait_for("text:/^2$/").unwrap();
}

#[test]
fn typing_in_the_rail_filters_and_esc_clears_and_leaves() {
    let node = Node::new();
    let _store = fixture(&node);
    // On Linux: the driver hands a view its raw keys there only (`onKeyDown`), as the rail reads a letter.
    let mut app = start_with_os(&node, nsh_core::platform::Os::Linux);
    app.wait_for("text:tf").unwrap();
    // A folder's press gives the rail the keys (a session's would give them to its terminal).
    app.press("text:payments").unwrap();
    app.wait(std::time::Duration::from_millis(600)).unwrap();
    app.press_key("z").unwrap();
    app.wait_for("text:/No session or folder matches “z”/").unwrap();
    app.wait_for_gone("text:SESSIONS", GONE).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("text:SESSIONS").unwrap();
    app.wait_for("text:docs").unwrap();
    app.wait_for("text:tf").unwrap();
}

#[test]
fn a_press_opens_the_session_and_shows_it() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "shell", "C:/Users/me", "running"), agent("t-02", "docs", "C:/Users/me/code/docs-site", "running")]));
    let (_store, mut app) = opened(&node);
    app.press("id:rail >> text:docs").unwrap();
    // Under the pointer a row carries its actions and its ⋯; it runs, so Stop.
    app.hover("id:rail >> text:docs").unwrap();
    app.wait_for("label:Session docs").unwrap();
    app.wait_for("label:Stop docs").unwrap();
    assert!(app.screen().id("label:Session shell").is_err());
    // One not running starts: its terminal is asked for, in its directory.
    app.press("text:tf").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "tf");
    assert_eq!(open["cwd"], "C:/Users/me/code/infra");
}

#[test]
fn a_double_press_renames_in_place_and_enter_saves() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    // The first press opens it; its tab names it too, so the press is the rail's.
    app.press("id:rail >> text:docs").unwrap();
    app.press("id:rail >> text:docs").unwrap();
    let field = "label:The session's name";
    app.wait_for(field).unwrap();
    app.clear(field).unwrap();
    app.type_text(field, "docs-site").unwrap();
    app.submit(field).unwrap();
    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert_eq!(saved["was"], "docs");
    assert_eq!(saved["session"]["name"], "docs-site");
    assert_eq!(saved["session"]["dir"], "C:/Users/me/code/docs-site");
    app.wait_for_gone(field, GONE).unwrap();
    app.wait_for("text:docs-site").unwrap();
}

#[test]
fn f2_renames_the_selected_row_and_a_refusal_keeps_the_field() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    // A folder's press selects it (and folds it): nothing takes the keys from the rail.
    app.press("text:payments").unwrap();
    app.wait(std::time::Duration::from_millis(600)).unwrap();
    app.press_key("f2").unwrap();
    let field = "label:The folder's name";
    app.wait_for(field).unwrap();
    app.clear(field).unwrap();
    app.type_text(field, "infra").unwrap();
    app.submit(field).unwrap();
    store.wait(&mut app, "folderSave", |d| d["was"] == "payments" && d["name"] == "infra");
    // The host's words, and the field stays to fix it.
    app.wait_for("text:/A folder named infra exists already/").unwrap();
    app.wait_for(field).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(field, GONE).unwrap();
}

#[test]
fn f2_is_the_programs_while_a_terminal_has_the_keys() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "tf", "C:/Users/me/code/infra", "running")]));
    let (_store, mut app) = opened(&node);
    // Its row pressed: the session shows and its terminal takes the keys.
    app.press("id:rail >> text:tf").unwrap();
    app.wait(std::time::Duration::from_millis(600)).unwrap();
    app.press_key("f2").unwrap();
    assert!(app.wait_for_gone("label:The session's name", GONE).is_ok());
    app.wait(std::time::Duration::from_millis(400)).unwrap();
    assert!(app.screen().id("label:The session's name").is_err(), "F2 renamed while the terminal had the keys");
}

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
    app.wait_for("text:clients").unwrap();
    // An empty folder says where its sessions come from.
    app.wait_for("text:Drop a session here").unwrap();
    app.wait_for("text:3 folders · 4 sessions").unwrap();
}

#[test]
fn deleting_a_folder_leaves_its_sessions_and_undo_puts_it_back() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click("text:payments").unwrap();
    app.press("id:menu >> label:Delete folder").unwrap();
    assert_eq!(store.wait(&mut app, "folderRemove", |_| true), json!({ "name": "payments" }));
    app.wait_for("text:Deleted folder payments · 1 session moved to no folder").unwrap();
    app.wait_for_gone("text:payments", GONE).unwrap();
    app.wait_for("text:api").unwrap();

    app.press("text:Undo").unwrap();
    store.wait(&mut app, "folderSave", |d| d["name"] == "payments" && d["was"].is_null());
    store.wait(&mut app, "folderMove", |d| *d == json!({ "name": "payments", "before": "infra" }));
    store.wait(&mut app, "sessionMove", |d| *d == json!({ "name": "api", "folder": "payments", "before": null }));
    app.wait_for("text:payments").unwrap();
    let (p, a, i) = (rect(&app, "text:payments").y, rect(&app, "text:api").y, rect(&app, "text:infra").y);
    assert!(p < a && a < i, "payments {p}, api {a}, infra {i}");
}

#[test]
fn the_headers_plus_and_new_session_here_open_the_dialog() {
    for open in ["id:rail >> label:New session", "folder"] {
        let node = Node::new();
        let (_store, mut app) = opened(&node);
        if open == "folder" {
            app.right_click("text:infra").unwrap();
            app.press("id:menu >> label:New session here…").unwrap();
        } else {
            app.press(open).unwrap();
        }
        // The dialog's title.
        app.wait_for("text:/^New session$/").unwrap();
    }
}

#[test]
fn the_caret_offers_a_shell_in_home_and_a_new_folder() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    let caret = "label:More ways to start";
    app.press(caret).unwrap();
    app.wait_for("id:menu >> label:New folder").unwrap();
    // Under the caret, Shell in ~ first.
    let (c, shell, folder) = (rect(&app, caret), rect(&app, "id:menu >> label:Shell in ~"), rect(&app, "id:menu >> label:New folder"));
    assert!(shell.y > c.y + c.h && shell.y < folder.y, "caret {c:?}, Shell in ~ {shell:?}, New folder {folder:?}");
    app.press("id:menu >> label:Shell in ~").unwrap();
    let saved = store.wait(&mut app, "sessionSave", |_| true);
    assert!(saved["was"].is_null() && saved["session"].get("dir").is_none(), "a shell at home, made at once: {saved}");

    let caret = "label:More ways to start";
    app.press(caret).unwrap();
    app.press("id:menu >> label:New folder").unwrap();
    app.wait_for("label:The new folder's name").unwrap();
}

// ── Drags ────────────────────────────────────────────────────────────────────────────────────────────────────

#[test]
fn a_session_dragged_onto_a_folder_goes_in_last() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    let (fx, fy) = mid(&app, "text:docs");
    let (tx, ty) = mid(&app, "text:infra");
    app.drag_and_hold("text:docs", point(Points(tx - fx), Points(ty - fy))).unwrap();
    // Its ghost follows the pointer and says where it lands.
    app.wait_for("text:into infra").unwrap();
    app.drop_held().unwrap();
    assert_eq!(store.wait(&mut app, "sessionMove", |_| true), json!({ "name": "docs", "folder": "infra", "before": null }));
}

#[test]
fn a_session_dragged_onto_the_top_leaves_its_folder() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    drag_onto(&mut app, "text:api", "text:SESSIONS");
    assert_eq!(store.wait(&mut app, "sessionMove", |_| true), json!({ "name": "api", "folder": null, "before": null }));
}

#[test]
fn a_session_dragged_between_rows_lands_above_the_row() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    drag_onto(&mut app, "text:tf", "text:docs");
    assert_eq!(store.wait(&mut app, "sessionMove", |_| true), json!({ "name": "tf", "folder": null, "before": "docs" }));
    drag_onto(&mut app, "text:shell", "text:api");
    store.wait(&mut app, "sessionMove", |d| *d == json!({ "name": "shell", "folder": "payments", "before": "api" }));
}

#[test]
fn a_folder_dragged_onto_another_lands_above_it() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    drag_onto(&mut app, "text:infra", "text:payments");
    assert_eq!(store.wait(&mut app, "folderMove", |_| true), json!({ "name": "infra", "before": "payments" }));
    let (i, p) = (rect(&app, "text:infra").y, rect(&app, "text:payments").y);
    assert!(i < p, "infra {i} above payments {p}");
}

#[test]
fn a_press_without_a_move_a_release_outside_and_esc_move_nothing() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    // A press: it opens; its tab names it too, so the drags are the rail's.
    app.drag("id:rail >> text:docs", point(Points(3.0), Points(2.0))).unwrap();
    let docs = "id:rail >> text:docs";
    // Out over the centre: nothing there to land on.
    app.drag(docs, point(Points(600.0), Points(0.0))).unwrap();
    let (fx, fy) = mid(&app, docs);
    let (tx, ty) = mid(&app, "text:infra");
    app.drag_and_hold(docs, point(Points(tx - fx), Points(ty - fy))).unwrap();
    app.press_key("escape").unwrap();
    app.drop_held().unwrap();
    store.never(&mut app, "sessionMove");
}

// ── Icons only ───────────────────────────────────────────────────────────────────────────────────────────────

/** The fixture with `[layout] rail = "icons"` in the file. */
fn icons(node: &Node) -> (Store, Headless) {
    let mut a = about();
    a["layout"]["rail"] = json!("icons");
    node.answer("about", a);
    let store = fixture(node);
    let mut app = start_desktop(node);
    app.wait_for("label:Folder infra").unwrap();
    (store, app)
}

#[test]
fn icons_only_lists_the_root_items_48_wide() {
    let node = Node::new();
    let (_store, mut app) = icons(&node);
    app.wait_for("label:shell").unwrap();
    app.wait_for("label:docs").unwrap();
    app.wait_for("label:Folder payments").unwrap();
    // A folder never opens in place, and there is no header text, filter or caret.
    for gone in ["text:api", "text:tf", "text:SESSIONS", "label:Filter sessions", "label:More ways to start"] {
        assert!(app.screen().id(gone).is_err(), "{gone} is drawn in icons only");
    }
    app.wait_for("id:rail >> label:New session").unwrap();
    assert!(rect(&app, "label:Folder payments").x + rect(&app, "label:Folder payments").w <= 48.0);
    // Nothing is written back: the form is the file's.
    node.never(&mut app, "setting", |d| d["key"] == json!(["layout", "rail"]));
}

#[test]
fn hovering_a_folder_opens_its_popover_and_a_press_opens_the_session() {
    let node = Node::new();
    let (_store, mut app) = icons(&node);
    app.hover("label:Folder payments").unwrap();
    app.wait_for("text:api").unwrap();
    app.wait_for("text:New session here").unwrap();
    app.press("text:api").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "api");
    assert_eq!(open["cwd"], "C:\\Users\\me\\code\\payments-service");
    app.wait_for_gone("text:New session here", GONE).unwrap();
}

#[test]
fn esc_closes_the_popover() {
    let node = Node::new();
    let (_store, mut app) = icons(&node);
    app.press("label:Folder infra").unwrap();
    app.wait_for("text:tf").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:tf", GONE).unwrap();
}

#[test]
fn new_session_here_in_the_popover_opens_the_dialog_in_that_folder() {
    let node = Node::new();
    let (store, mut app) = icons(&node);
    app.hover("label:Folder infra").unwrap();
    app.press("text:New session here").unwrap();
    app.wait_for("text:/^New session$/").unwrap();
    app.press("text:Create").unwrap();
    store.wait(&mut app, "sessionSave", |d| d["session"]["folder"] == "infra");
}

#[test]
fn the_rails_form_is_saved_when_it_changes_and_read_at_start() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    node.never(&mut app, "setting", |d| d["key"] == json!(["layout", "rail"]));
    app.press(&bar_icon(&app, SIDEBAR)).unwrap();
    node.wait_call(&mut app, "setting", |d| d["key"] == json!(["layout", "rail"]) && d["value"] == "icons");
    app.wait_for("label:Folder payments").unwrap();
    app.press("label:Open the sidebar").unwrap();
    node.wait_call(&mut app, "setting", |d| d["key"] == json!(["layout", "rail"]) && d["value"] == "full");
    app.wait_for("text:SESSIONS").unwrap();
}
