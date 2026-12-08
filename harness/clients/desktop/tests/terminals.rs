//! No bottom Terminal dock (a session is a terminal, decision 0164): IDE mode's pane runs down to the bottom strip,
//! the leader's T opens nothing, and a plain terminal the node kept from before (`terminal:…`) is not listed.

mod common;

use common::*;
use serde_json::json;

/// One agent's session, and a plain terminal of the old dock still alive on the node.
fn one(node: &Node) -> nsh_testing::Headless {
    node.terminals(json!([
        agent("t-01", "claude · api", "C:/p/shop/api", "running"),
        { "terminal": "t-09", "name": "terminal:pwsh 1", "command": "pwsh", "cwd": "C:/p/shop/api", "state": "running" },
    ]));
    let session = json!({ "name": "claude · api", "dir": "C:/p/shop/api", "run": "claude" });
    node.answer("sessions", json!({ "folders": [], "sessions": [session], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    node.answer("views", json!([view("files:tree", "Files", "pane.right")]));
    let mut app = start(node);
    app.wait_for("text:1 running").unwrap();
    app
}

#[test]
fn ide_modes_pane_runs_down_to_the_bottom_strip() {
    let node = Node::new();
    let mut app = one(&node);
    // IDE mode at start, with no saved choice: the top bar has the tabs, not Agent mode's counts.
    app.wait_for("label:Tab claude · api").unwrap();
    app.wait_for_gone("text:Agent mode", GONE).unwrap();
    app.wait_for_gone("text:Terminal", GONE).unwrap();
    // The panel's view ends where the pane's card does: 4 over the 22-point strip, inside its 1-point border.
    app.press("label:Files").unwrap();
    node.wait_call(&mut app, "blocks", |b| {
        b["blocks"].as_array().is_some_and(|l| l.iter().any(|x| x["key"] == "files:tree" && x["y"].as_f64().unwrap() + x["h"].as_f64().unwrap() == 800.0 - 22.0 - 4.0 - 1.0))
    });
    // No bottom pane to show: the header has no button for one.
    app.wait_for_gone("label:Show the bottom pane", GONE).unwrap();
    app.wait_for_gone("label:Hide the bottom pane", GONE).unwrap();
}

#[test]
fn the_leaders_t_opens_no_terminal_and_an_old_plain_one_is_not_listed() {
    let node = Node::new();
    let mut app = one(&node);
    app.wait_for("text:1 running").unwrap();
    app.send_host_event("leader", json!({ "key": "T" })).unwrap();
    node.never(&mut app, "request:terminal.open", |_| true);
    // The plain terminal is no session, no tab and no row; the node keeps it running, untouched.
    app.wait_for_gone("text:/pwsh 1/", GONE).unwrap();
    app.wait_for_gone("text:/2 sessions/", GONE).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

/// A session whose agent is done: its tab closes without asking.
fn done(node: &Node) -> nsh_testing::Headless {
    node.terminals(json!([agent("t-01", "claude · api", "C:/p/shop/api", "done")]));
    let session = json!({ "name": "claude · api", "dir": "C:/p/shop/api", "run": "claude" });
    node.answer("sessions", json!({ "folders": [], "sessions": [session], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    let mut app = start(node);
    app.wait_for("label:Tab claude · api").unwrap();
    app
}

#[test]
fn a_session_attaches_for_a_snapshot_says_another_clients_size_and_detaches_when_closed() {
    let node = Node::new();
    let mut app = done(&node);
    node.wait_call(&mut app, "request:terminal.attach", |r| r["terminal"] == "t-01" && r["v"] == 2);
    // The window's own size first; then the node says another client's holds.
    let mine = node.wait_call(&mut app, "request:terminal.resize", |r| r["terminal"] == "t-01");
    let (cols, rows) = (mine["cols"].as_u64().unwrap(), mine["rows"].as_u64().unwrap());
    app.send_host_event("terminal.output", json!({ "terminal": "t-01", "seq": 0, "text": "\x1bc$ ", "reset": true })).unwrap();
    app.send_host_event("terminal.size", json!({ "terminal": "t-01", "cols": cols - 10, "rows": rows - 2 })).unwrap();
    app.wait_for("text:sized by another client").unwrap();
    app.send_host_event("terminal.size", json!({ "terminal": "t-01", "cols": cols, "rows": rows })).unwrap();
    app.wait_for_gone("text:sized by another client", GONE).unwrap();
    // Hidden is not gone: no detach until the session closes.
    node.never(&mut app, "request:terminal.detach", |_| true);
    // Stop ends its terminal (closing the pane would not: decision 0167).
    app.press("label:Stop session").unwrap();
    node.wait_call(&mut app, "request:terminal.detach", |r| r["terminal"] == "t-01");
}

#[test]
fn an_older_node_answering_without_sub_still_streams() {
    let node = Node::new();
    // The v1 reply: no `sub`, no `size`, no snapshot; the host sends its replay as a reset.
    node.on("request:terminal.attach", |d| Ok(json!({ "terminal": d["terminal"], "seq": 4, "state": "running" })));
    let mut app = done(&node);
    node.wait_call(&mut app, "request:terminal.attach", |r| r["terminal"] == "t-01");
    app.send_host_event("terminal.output", json!({ "terminal": "t-01", "seq": 4, "text": "\x1bcPS> ", "reset": true })).unwrap();
    app.send_host_event("terminal.output", json!({ "terminal": "t-01", "seq": 5, "text": "dir" })).unwrap();
    app.wait_for_gone("text:sized by another client", GONE).unwrap();
    app.wait_for_gone("text:/✗/", GONE).unwrap();
}

/// A session whose program reads the mouse gets the window's: the layer over its terminal sends the program's
/// reports through the host's encoder (the terminal client's), as typed text.
fn reads_the_mouse(node: &Node, modes: &str) -> nsh_testing::Headless {
    node.terminals(json!([agent("t-01", "claude · api", "C:/p/shop/api", "running")]));
    let session = json!({ "name": "claude · api", "dir": "C:/p/shop/api", "run": "claude" });
    node.answer("sessions", json!({ "folders": [], "sessions": [session], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    // The real host's handler: `orrery.mouse` encodes as `tui.rs` does.
    node.channel.handle("orrery.mouse", |call| {
        let text = orrery_app::host::mouse_text(call.data());
        call.resolve(text.map_or(serde_json::Value::Null, serde_json::Value::from));
    });
    let mut app = start_desktop(node);
    app.wait_for("label:Tab claude · api").unwrap();
    node.wait_call(&mut app, "request:terminal.resize", |r| r["terminal"] == "t-01");
    app.send_host_event("terminal.output", json!({ "terminal": "t-01", "seq": 0, "text": format!("\x1bc{modes}$ "), "reset": true })).unwrap();
    app
}

/// A report the shell sent as typed text, `\x1b[<{code};col;row{end}`.
fn reported(node: &Node, app: &mut nsh_testing::Headless, code: u32, end: char) -> serde_json::Value {
    let head = format!("\x1b[<{code};");
    node.wait_call(app, "input", |d| d["terminal"] == "t-01" && d["text"].as_str().is_some_and(|t| t.starts_with(&head) && t.ends_with(end)))
}

const LAYER: &str = "id:mouse:t-01";

#[test]
fn a_press_on_a_terminal_reading_the_mouse_sends_its_press_and_release_in_sgr() {
    let node = Node::new();
    let mut app = reads_the_mouse(&node, "\x1b[?1000h\x1b[?1006h");
    app.wait_for(LAYER).unwrap();
    app.press(LAYER).unwrap();
    let down = reported(&node, &mut app, 0, 'M');
    let up = reported(&node, &mut app, 0, 'm');
    // The same cell, counted from 1, pressed and let go.
    let cell = |v: &serde_json::Value| v["text"].as_str().unwrap()[4..].trim_end_matches(['M', 'm']).to_owned();
    assert_eq!(cell(&down), cell(&up));
    // No move is reported under `?1000`.
    app.hover(LAYER).unwrap();
    node.never(&mut app, "input", |d| d["text"].as_str().is_some_and(|t| t.starts_with("\x1b[<35;")));
    // Shift held: the terminal's own selection, nothing for the program.
    let before = node.calls("input").len();
    app.hold_keys("shift", true).unwrap();
    app.press(LAYER).unwrap();
    app.hold_keys("shift", false).unwrap();
    app.wait(std::time::Duration::from_millis(400)).unwrap();
    assert_eq!(node.calls("input").len(), before, "a shift press reached the program");
}

#[test]
fn every_move_is_reported_under_1003() {
    let node = Node::new();
    let mut app = reads_the_mouse(&node, "\x1b[?1003h\x1b[?1006h");
    app.wait_for(LAYER).unwrap();
    app.hover(LAYER).unwrap();
    reported(&node, &mut app, 35, 'M');
}

#[test]
fn a_terminal_whose_program_reads_no_mouse_keeps_its_own_and_sends_nothing() {
    let node = Node::new();
    let mut app = reads_the_mouse(&node, "");
    app.wait_for_gone(LAYER, GONE).unwrap();
    // Asked, then turned off again: the layer goes, the selection and the scrollback come back.
    app.send_host_event("terminal.output", json!({ "terminal": "t-01", "seq": 1, "text": "\x1b[?1000h" })).unwrap();
    app.wait_for(LAYER).unwrap();
    app.send_host_event("terminal.output", json!({ "terminal": "t-01", "seq": 2, "text": "\x1b[?1000l" })).unwrap();
    app.wait_for_gone(LAYER, GONE).unwrap();
    node.never(&mut app, "input", |d| d["text"].as_str().is_some_and(|t| t.starts_with("\x1b[")));
}

/// A shell session whose program reads no mouse, with `lines` printed: links are the shell's to open.
fn printed(node: &Node, lines: &str) -> nsh_testing::Headless {
    let mut app = reads_the_mouse(node, "");
    app.send_host_event("terminal.output", json!({ "terminal": "t-01", "seq": 1, "text": lines })).unwrap();
    app
}

const LINK: &str = "id:link:t-01";

#[test]
fn ctrl_over_a_printed_url_underlines_it_and_a_press_opens_it_in_the_browser() {
    let node = Node::new();
    let mut app = printed(&node, "curl -I\r\nhttps://example.com/docs\r\n$ ");
    app.wait_for("text:/example.com.docs/").unwrap();
    // No ctrl: no underline, and a press is the terminal's own (focus, selection): nothing opens.
    app.hover("text:/example.com.docs/").unwrap();
    app.wait_for_gone(LINK, GONE).unwrap();
    app.press("text:/example.com.docs/").unwrap();
    app.wait(GONE / 4).unwrap();
    assert!(app.screen().opened_urls().is_empty(), "{:?}", app.screen().opened_urls());
    // Ctrl held: the link is underlined where it is drawn, and a press opens it.
    app.hold_keys("ctrl", true).unwrap();
    app.hover("text:/example.com.docs/").unwrap();
    app.wait_for(LINK).unwrap();
    let (line, under) = (rect(&app, "text:/example.com.docs/"), rect(&app, LINK));
    assert!(under.x >= line.x - 1.0 && under.x + under.w <= line.x + line.w + 12.0, "{under:?} not over {line:?}");
    app.press(LINK).unwrap();
    app.hold_keys("ctrl", false).unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(app.screen().opened_urls(), ["https://example.com/docs"]);
    app.wait_for_gone(LINK, GONE).unwrap();
}

#[test]
fn a_file_url_is_never_a_link() {
    let node = Node::new();
    let mut app = printed(&node, "dir\r\nfile:///C:/Windows/System32/calc.exe\r\n$ ");
    app.wait_for("text:/calc.exe/").unwrap();
    app.hold_keys("ctrl", true).unwrap();
    app.hover("text:/calc.exe/").unwrap();
    app.wait_for_gone(LINK, GONE).unwrap();
    app.press("text:/calc.exe/").unwrap();
    app.hold_keys("ctrl", false).unwrap();
    app.wait(GONE / 4).unwrap();
    assert!(app.screen().opened_urls().is_empty(), "{:?}", app.screen().opened_urls());
}

#[test]
fn under_a_programs_mouse_mode_a_ctrl_press_is_the_programs() {
    let node = Node::new();
    let mut app = reads_the_mouse(&node, "\x1b[?1000h\x1b[?1006h");
    app.send_host_event("terminal.output", json!({ "terminal": "t-01", "seq": 1, "text": "\r\nhttps://example.com/docs\r\n" })).unwrap();
    app.wait_for(LAYER).unwrap();
    app.hold_keys("ctrl", true).unwrap();
    app.hover(LAYER).unwrap();
    app.wait_for_gone(LINK, GONE).unwrap();
    app.press(LAYER).unwrap();
    app.hold_keys("ctrl", false).unwrap();
    // The press went to the program (ctrl is its modifier bit, 16), nothing opened.
    reported(&node, &mut app, 16, 'M');
    assert!(app.screen().opened_urls().is_empty());
}

// ── Find in a session's terminal; paste an image, drop files ───────────────────────────────────────────────────

/// A session with three `error`s printed, its keys as `keys` says.
fn three_errors(node: &Node, keys: serde_json::Value) -> nsh_testing::Headless {
    let mut about = about();
    about["keys"] = keys;
    node.answer("about", about);
    let mut app = printed(node, "error one\r\nok\r\nerror two, error three\r\n$ ");
    app.wait_for("text:/error three/").unwrap();
    node.wait_call(&mut app, "about", |_| true);
    app
}

const FIND: &str = "label:Find in the terminal";

#[test]
fn the_find_row_counts_the_matches_steps_through_them_and_esc_gives_the_keys_back() {
    let node = Node::new();
    let mut app = three_errors(&node, json!({ "preset": "orrery", "bind": {} }));
    // The leader, then `/`.
    app.send_host_event("leader", json!({ "key": "/" })).unwrap();
    app.wait_for(FIND).unwrap();
    app.type_text(FIND, "ERROR").unwrap();
    app.wait_for("text:1 of 3").unwrap();
    app.wait_for("id:match:t-01").unwrap();
    app.press("label:Next match").unwrap();
    app.wait_for("text:2 of 3").unwrap();
    // Enter is next, shift+enter previous, and the last wraps to the first.
    app.press_key("enter").unwrap();
    app.wait_for("text:3 of 3").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:1 of 3").unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for("text:3 of 3").unwrap();
    // Case: `ERROR` is in no line as typed.
    app.press("text:Aa").unwrap();
    app.wait_for("text:No results").unwrap();
    // Esc closes the row; the terminal has the keys again, and nothing of the search reached the program.
    app.press_key("escape").unwrap();
    app.wait_for_gone(FIND, GONE).unwrap();
    app.wait_for_gone("id:match:t-01", GONE).unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    app.press_key("x").unwrap();
    node.wait_call(&mut app, "input", |d| d["terminal"] == "t-01" && d["text"] == "x");
    node.never(&mut app, "input", |d| d["text"].as_str().is_some_and(|t| t.contains("ERROR") || t == "\x1b"));
}

#[test]
fn vscodes_ctrl_f_in_a_terminal_opens_the_row_and_never_reaches_the_program() {
    let node = Node::new();
    let mut app = three_errors(&node, json!({ "preset": "vscode", "bind": {} }));
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    app.press_key("ctrl+f").unwrap();
    app.wait_for(FIND).unwrap();
    node.never(&mut app, "input", |d| d["text"] == "\x06");
    // The window never catches it: a file's own ctrl+f stays the file's.
    let chords = node.calls("chords");
    assert!(chords.iter().all(|c| !c["chords"].as_array().unwrap().iter().any(|x| x == "ctrl+f")), "{chords:?}");
}

#[test]
fn the_orrery_presets_ctrl_f_is_the_shells() {
    let node = Node::new();
    let mut app = three_errors(&node, json!({ "preset": "orrery", "bind": {} }));
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    app.press_key("ctrl+f").unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "\x06");
    app.wait_for_gone(FIND, GONE).unwrap();
}

/// The terminal's hidden field, where a paste lands.
const SINK: &str = "label:claude · api";

#[test]
fn a_paste_with_an_image_saves_it_and_types_its_path_bracketed() {
    let node = Node::new();
    node.channel.handle("orrery.pasteImage", |call| call.resolve(json!({ "path": "C:/Users/me/.orrery/tmp/paste/paste-1.png" })));
    let mut app = printed(&node, "\x1b[?2004h$ ");
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    // No text on the clipboard: the terminal sends an empty bracketed paste, which is the image's.
    app.paste(SINK, &nsh_core::PasteEvent::new("")).unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "\x1b[200~C:/Users/me/.orrery/tmp/paste/paste-1.png \x1b[201~");
    node.never(&mut app, "input", |d| d["text"] == "\x1b[200~\x1b[201~");
    // Text pastes as before, bracketed as the program asked.
    app.paste(SINK, &nsh_core::PasteEvent::new("hi")).unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "\x1b[200~hi\x1b[201~");
}

#[test]
fn files_dropped_on_a_session_type_their_paths_space_separated() {
    let node = Node::new();
    let mut app = printed(&node, "$ ");
    app.wait_for("id:term:t-01").unwrap();
    app.drop_files("id:term:t-01", vec!["file:///C:/My%20Shots/a.png".into(), "file:///C:/p/b.txt".into()]).unwrap();
    // An agent CLI: the old ADE's quoting (a path with a space in double quotes), then a space.
    node.wait_call(&mut app, "input", |d| d["text"] == r#""C:\My Shots\a.png" C:\p\b.txt "#);
}

// ── Keys nsh's Terminal leaves to Windows' text field (`windowKeys`) ────────────────────────────────────────────────

#[test]
fn shift_ctrl_and_alt_enter_send_meta_enter_a_new_line_in_claude_code() {
    let node = Node::new();
    let mut app = printed(&node, "> ");
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    for keys in ["shift+enter", "ctrl+enter", "alt+enter"] {
        let before = node.calls("input").len();
        app.press_key(keys).unwrap();
        node.wait_call(&mut app, "input", |d| d["terminal"] == "t-01" && d["text"] == "\x1b\r");
        assert_eq!(node.calls("input").len(), before + 1, "{keys} sent once");
    }
    app.press_key("enter").unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "\r");
}

#[test]
fn ctrl_left_goes_to_the_program_so_typing_after_it_is_sent_once() {
    let node = Node::new();
    let mut app = printed(&node, "> ");
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    for k in ["a", "n", "d"] {
        app.press_key(k).unwrap();
    }
    node.wait_call(&mut app, "input", |d| d["text"] == "d");
    // Left to the text field, it moved the field's caret back a word: each letter then came with "and" after it.
    app.press_key("ctrl+left").unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "\x1b[1;5D");
    app.press_key("x").unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "x");
    node.never(&mut app, "input", |d| d["text"].as_str().is_some_and(|t| t.len() > 1 && !t.starts_with('\x1b')));
}
