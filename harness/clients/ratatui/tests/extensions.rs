//! `/extensions` in the overlay (plan 39 T3.5): `p` asks for the other table,
//! Enter asks for a row's details, Esc closes the list, and the list draws in
//! the overlay at 80 and 40 columns.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::scrollback::lines_of;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn frame(seq: u64, value: serde_json::Value) -> Frame {
    let mut value = value;
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

fn doc() -> serde_json::Value {
    serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen",
                      "children": ["banner", "thread", "overlay", "dock", "input", "footer"] },
            "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                        "workspace": "~/w", "trusted": true, "model": "local · m" },
            "thread": { "type": "thread" },
            "overlay": { "type": "overlay", "children": ["extensions"] },
            "dock": { "type": "dock" },
            "input": { "type": "input", "placeholder": "Type a message, or / for commands", "mode": "prompt", "commands": [] },
            "footer": { "type": "footer", "mode": "default", "children": ["status"] },
            "status": { "type": "status", "state": "idle", "title": "ready" },
            "extensions": { "type": "element", "el": "extensions", "props": extensions("extensions") }
        }
    })
}

/// The overlay's props, as the host sends them: the table, or the processes.
fn extensions(view: &str) -> serde_json::Value {
    serde_json::json!({
        "view": view,
        "rows": [
            { "id": "git", "runtime": "rust", "state": "running", "pid": "4321", "mem": "1.4 MB", "cpu": "0.2%", "up": "12m05s", "restarts": "0" },
            { "id": "mail", "runtime": "node", "state": "crashed", "pid": "—", "mem": "—", "cpu": "—", "up": "—", "restarts": "3", "failed": true }
        ],
        "procs": [
            { "pid": "100", "runtime": "kernel", "mem": "3.0 MB", "cpu": "—", "up": "1m30s", "hosts": "—" },
            { "pid": "4321", "runtime": "rust", "mem": "1.4 MB", "cpu": "0.2%", "up": "12m05s", "hosts": "git" }
        ],
        "totals": "2 extensions · 1 running · 4.4 MB",
        "detail": null
    })
}

struct S {
    app: App,
    seq: u64,
}

impl S {
    fn new(cols: u16) -> Self {
        let mut s = S { app: App::new(cols), seq: 0 };
        s.send(serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc() } }));
        s.app.advance(10_000);
        s
    }
    fn send(&mut self, v: serde_json::Value) -> Vec<Outgoing> {
        self.seq += 1;
        self.app.apply(&frame(self.seq, v))
    }
    fn key(&mut self, code: KeyCode) -> Vec<Outgoing> {
        self.app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    fn screen(&mut self, cols: u16) -> String {
        let mut buf = Buffer::empty(Rect::new(0, 0, cols, 32));
        self.app.draw(&mut buf);
        lines_of(&buf).join("\n")
    }
}

fn intent(action: &str, value: serde_json::Value) -> Outgoing {
    Outgoing::UiIntent { node: "extensions".into(), action: action.into(), value }
}

/// `p` asks the host for the other table, and the host's processes draw in the overlay.
#[test]
fn p_asks_for_the_processes_and_the_table_redraws() {
    let mut s = S::new(80);
    let screen = s.screen(80);
    assert!(screen.contains("Extensions 2") && screen.contains("RESTARTS"), "{screen}");
    assert_eq!(s.key(KeyCode::Char('p')), [intent("view", serde_json::Value::Null)]);
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/ui/nodes/extensions/props", "value": extensions("processes") }
    ]}));
    assert!(s.screen(80).contains("Processes 2"), "{}", s.screen(80));
}

/// Enter asks for the row's details; Esc asks the host to close the list.
#[test]
fn enter_asks_for_a_row_and_esc_closes_the_list() {
    let mut s = S::new(80);
    assert_eq!(s.key(KeyCode::Enter), [intent("choose", serde_json::json!(0))]);
    assert_eq!(s.key(KeyCode::Esc), [intent("close", serde_json::Value::Null)]);
}

/// At 40 columns the same list keeps ID, STATE and MEM.
#[test]
fn forty_columns_draw_the_narrow_table() {
    let mut s = S::new(40);
    let screen = s.screen(40);
    assert!(screen.contains("STATE") && screen.contains("MEM") && !screen.contains("RESTARTS"), "{screen}");
}

/// Over the thread, a short overlay row hides what is behind it: the banner's
/// box does not show past the row's end.
#[test]
fn the_overlay_hides_the_thread_behind_its_rows() {
    let mut s = S::new(40);
    let mut buf = Buffer::empty(Rect::new(0, 0, 40, 14));
    s.app.draw(&mut buf);
    let lines = lines_of(&buf);
    let row = lines
        .iter()
        .find(|l| l.contains("git") && l.contains("running"))
        .unwrap_or_else(|| panic!("the git row is drawn: {lines:#?}"));
    assert!(row.trim_end().ends_with("1.4 MB"), "nothing behind the row shows: {row:?}\n{lines:#?}");
}

/// `git` in use from the workspace, its user copy hidden under it, and a crashed `mail`.
fn copies(detail: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "view": if detail.is_null() { "extensions" } else { "detail" },
        "rows": [
            { "id": "git", "from": "workspace", "runtime": "rust", "state": "stopped", "pid": "—", "mem": "—", "cpu": "—", "up": "—", "restarts": "0" },
            { "id": "git", "from": "user", "runtime": "rust", "state": "shadowed", "pid": "—", "mem": "—", "cpu": "—", "up": "—", "restarts": "—", "shadowed": true },
            { "id": "mail", "from": "user", "runtime": "node", "state": "crashed", "pid": "—", "mem": "—", "cpu": "—", "up": "—", "restarts": "3", "failed": true }
        ],
        "procs": [],
        "totals": "2 extensions · 1 shadowed · 0 running · —",
        "detail": detail
    })
}

/// Show the copies in the open overlay.
fn show_copies(s: &mut S, detail: serde_json::Value) {
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/ui/nodes/extensions/props", "value": copies(detail) }
    ]}));
}

/// 100 columns: every column, and the copy under `git` names its layer and reads `shadowed`.
#[test]
fn a_hidden_copy_is_listed_under_its_row_at_100_columns() {
    let mut s = S::new(100);
    show_copies(&mut s, serde_json::Value::Null);
    let screen = s.screen(100);
    let head = screen.lines().find(|l| l.contains("RESTARTS")).expect("the header");
    for word in ["ID", "FROM", "RUNTIME", "STATE", "PID", "MEM", "CPU", "UP"] {
        assert!(head.contains(word), "{word} in {head}");
    }
    let copy = screen.lines().find(|l| l.contains("shadowed")).expect("the copy row");
    assert!(copy.contains("git") && copy.contains("user") && !copy.contains("running"), "{copy}");
    assert!(screen.contains("2 extensions · 1 shadowed"), "{screen}");
}

/// 80 columns: FROM stays; CPU and UP go.
#[test]
fn a_hidden_copy_at_80_columns_drops_cpu_and_up() {
    let mut s = S::new(80);
    show_copies(&mut s, serde_json::Value::Null);
    let screen = s.screen(80);
    let head = screen.lines().find(|l| l.contains("RESTARTS")).expect("the header");
    assert!(head.contains("FROM") && !head.contains("CPU") && !head.contains("UP"), "{head}");
    assert!(screen.lines().any(|l| l.contains("shadowed") && l.contains("user")), "{screen}");
}

/// 40 columns: ID, STATE and MEM; the copy keeps its row.
#[test]
fn a_hidden_copy_at_40_columns_keeps_its_row() {
    let mut s = S::new(40);
    show_copies(&mut s, serde_json::Value::Null);
    let screen = s.screen(40);
    let head = screen.lines().find(|l| l.contains("STATE")).expect("the header");
    assert!(head.contains("ID") && head.contains("MEM") && !head.contains("FROM"), "{head}");
    assert!(screen.lines().any(|l| l.contains("shadowed")), "{screen}");
}

/// The details name the copy in use and what it shadows.
#[test]
fn the_details_say_what_the_copy_shadows() {
    let mut s = S::new(80);
    show_copies(
        &mut s,
        serde_json::json!({
            "title": "git",
            "failed": false,
            "lines": [["from", "workspace · /w/git"], ["shadows", "user · /u/git", "d"]]
        }),
    );
    let screen = s.screen(80);
    assert!(screen.contains("from") && screen.contains("workspace · /w/git"), "{screen}");
    assert!(screen.contains("shadows") && screen.contains("user · /u/git"), "{screen}");
}
