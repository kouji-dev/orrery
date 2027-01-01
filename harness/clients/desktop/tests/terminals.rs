//! No bottom Terminal dock (a session is a terminal, decision 0164): IDE mode's pane runs down to the bottom strip,
//! the leader's T opens nothing, and a plain terminal the node kept from before (`terminal:…`) is not listed.

use crate::common;

use common::*;
use serde_json::json;

/// One agent's session, and a plain terminal of the old dock still alive on the node.
fn one(node: &Node) -> nsh_testing::Headless {
    node.terminals(json!([
        agent("t-01", "claude · api", "C:/p/shop/api", "running"),
        { "terminal": "t-09", "name": "terminal:pwsh 1", "command": "pwsh", "cwd": "C:/p/shop/api", "state": "running" },
    ]));
    let session = json!({ "name": "claude · api", "dir": "C:/p/shop/api", "run": "claude" });
    node.answer("sessions", json!({ "folders": [{ "name": "home", "open": true }], "sessions": [session], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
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
        b["blocks"].as_array().is_some_and(|l| {
            l.iter().any(|x| {
                x["key"] == "files:tree"
                    && x["y"].as_f64().unwrap() + x["h"].as_f64().unwrap()
                        == 800.0 - 22.0 - 4.0 - 1.0
            })
        })
    });
    // No bottom pane to show: the header has no button for one.
    app.wait_for_gone("label:Show the bottom pane", GONE)
        .unwrap();
    app.wait_for_gone("label:Hide the bottom pane", GONE)
        .unwrap();
}

#[test]
fn the_leaders_t_opens_no_terminal_and_an_old_plain_one_is_not_listed() {
    let node = Node::new();
    let mut app = one(&node);
    app.wait_for("text:1 running").unwrap();
    app.send_host_event("leader", json!({ "key": "T" }))
        .unwrap();
    node.never(&mut app, "request:terminal.open", |_| true);
    // The plain terminal is no session, no tab and no row; the node keeps it running, untouched.
    app.wait_for_gone("text:/pwsh 1/", GONE).unwrap();
    app.wait_for_gone("text:/2 sessions/", GONE).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

/// A session whose agent is done: its tab closes without asking.
fn done(node: &Node) -> nsh_testing::Headless {
    node.terminals(json!([agent(
        "t-01",
        "claude · api",
        "C:/p/shop/api",
        "done"
    )]));
    let session = json!({ "name": "claude · api", "dir": "C:/p/shop/api", "run": "claude" });
    node.answer("sessions", json!({ "folders": [{ "name": "home", "open": true }], "sessions": [session], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    let mut app = start(node);
    app.wait_for("label:Tab claude · api").unwrap();
    app
}

#[test]
fn a_session_attaches_for_a_snapshot_says_another_clients_size_and_detaches_when_closed() {
    let node = Node::new();
    let mut app = done(&node);
    node.wait_call(&mut app, "request:terminal.attach", |r| {
        r["terminal"] == "t-01" && r["v"] == 2
    });
    // The window's own size first; then the node says another client's holds.
    let mine = node.wait_call(&mut app, "request:terminal.resize", |r| {
        r["terminal"] == "t-01"
    });
    let (cols, rows) = (
        mine["cols"].as_u64().unwrap(),
        mine["rows"].as_u64().unwrap(),
    );
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 0, "text": "\x1bc$ ", "reset": true }),
    )
    .unwrap();
    app.send_host_event(
        "terminal.size",
        json!({ "terminal": "t-01", "cols": cols - 10, "rows": rows - 2 }),
    )
    .unwrap();
    app.wait_for("text:sized by another client").unwrap();
    app.send_host_event(
        "terminal.size",
        json!({ "terminal": "t-01", "cols": cols, "rows": rows }),
    )
    .unwrap();
    app.wait_for_gone("text:sized by another client", GONE)
        .unwrap();
    // Hidden is not gone: no detach until the session closes.
    node.never(&mut app, "request:terminal.detach", |_| true);
    // Stop ends its terminal (closing the pane would not: decision 0167).
    app.press("label:Stop session").unwrap();
    node.wait_call(&mut app, "request:terminal.detach", |r| {
        r["terminal"] == "t-01"
    });
}

#[test]
fn an_older_node_answering_without_sub_still_streams() {
    let node = Node::new();
    // The v1 reply: no `sub`, no `size`, no snapshot; the host sends its replay as a reset.
    node.on("request:terminal.attach", |d| {
        Ok(json!({ "terminal": d["terminal"], "seq": 4, "state": "running" }))
    });
    let mut app = done(&node);
    node.wait_call(&mut app, "request:terminal.attach", |r| {
        r["terminal"] == "t-01"
    });
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 4, "text": "\x1bcPS> ", "reset": true }),
    )
    .unwrap();
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 5, "text": "dir" }),
    )
    .unwrap();
    app.wait_for_gone("text:sized by another client", GONE)
        .unwrap();
    app.wait_for_gone("text:/✗/", GONE).unwrap();
}

/// A session whose program reads the mouse gets the window's: the layer over its terminal sends the program's
/// reports through the host's encoder (the terminal client's), as typed text.
fn reads_the_mouse(node: &Node, modes: &str) -> nsh_testing::Headless {
    node.terminals(json!([agent(
        "t-01",
        "claude · api",
        "C:/p/shop/api",
        "running"
    )]));
    let session = json!({ "name": "claude · api", "dir": "C:/p/shop/api", "run": "claude" });
    node.answer("sessions", json!({ "folders": [{ "name": "home", "open": true }], "sessions": [session], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    // The real host's handler: `orrery.mouse` encodes as `tui.rs` does.
    node.channel.handle("orrery.mouse", |call| {
        let text = orrery_app::host::mouse_text(call.data());
        call.resolve(text.map_or(serde_json::Value::Null, serde_json::Value::from));
    });
    let mut app = start_desktop(node);
    app.wait_for("label:Tab claude · api").unwrap();
    node.wait_call(&mut app, "request:terminal.resize", |r| {
        r["terminal"] == "t-01"
    });
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 0, "text": format!("\x1bc{modes}$ "), "reset": true }),
    )
    .unwrap();
    app
}

/// A report the shell sent as typed text, `\x1b[<{code};col;row{end}`.
fn reported(
    node: &Node,
    app: &mut nsh_testing::Headless,
    code: u32,
    end: char,
) -> serde_json::Value {
    let head = format!("\x1b[<{code};");
    node.wait_call(app, "input", |d| {
        d["terminal"] == "t-01"
            && d["text"]
                .as_str()
                .is_some_and(|t| t.starts_with(&head) && t.ends_with(end))
    })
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
    let cell = |v: &serde_json::Value| {
        v["text"].as_str().unwrap()[4..]
            .trim_end_matches(['M', 'm'])
            .to_owned()
    };
    assert_eq!(cell(&down), cell(&up));
    // No move is reported under `?1000`.
    app.hover(LAYER).unwrap();
    node.never(&mut app, "input", |d| {
        d["text"]
            .as_str()
            .is_some_and(|t| t.starts_with("\x1b[<35;"))
    });
    // Shift held: the terminal's own selection, nothing for the program.
    let before = node.calls("input").len();
    app.hold_keys("shift", true).unwrap();
    app.press(LAYER).unwrap();
    app.hold_keys("shift", false).unwrap();
    app.wait(std::time::Duration::from_millis(400)).unwrap();
    assert_eq!(
        node.calls("input").len(),
        before,
        "a shift press reached the program"
    );
}

#[test]
fn a_drag_over_a_terminal_reading_the_mouse_is_no_click() {
    let node = Node::new();
    let mut app = reads_the_mouse(&node, "\x1b[?1000h\x1b[?1006h");
    app.wait_for(LAYER).unwrap();
    // The toolkit ends the press 10 points away (`onPressUp`), the button still down.
    app.drag(
        LAYER,
        nsh_core::geometry::point(nsh_core::Points(-60.0), nsh_core::Points(0.0)),
    )
    .unwrap();
    app.hover(LAYER).unwrap();
    node.never(&mut app, "input", |d| {
        d["text"].as_str().is_some_and(|t| t.starts_with("\x1b[<"))
    });
    // The next click is the program's.
    app.press(LAYER).unwrap();
    reported(&node, &mut app, 0, 'M');
    reported(&node, &mut app, 0, 'm');
}

#[test]
fn shift_over_a_terminal_reading_the_mouse_hands_the_drag_to_the_selection_and_the_layer_comes_back_after()
 {
    let node = Node::new();
    let mut app = reads_the_mouse(&node, "\x1b[?1000h\x1b[?1006h");
    app.wait_for(LAYER).unwrap();
    // Shift held where the pointer rests: the layer goes, a drag over the terminal selects and reaches no program.
    app.hold_keys("shift", true).unwrap();
    app.hover(LAYER).unwrap();
    app.wait_for_gone(LAYER, GONE).unwrap();
    app.drag(
        "id:term:t-01",
        nsh_core::geometry::point(nsh_core::Points(-60.0), nsh_core::Points(0.0)),
    )
    .unwrap();
    node.never(&mut app, "input", |d| {
        d["text"].as_str().is_some_and(|t| t.starts_with("\x1b[<"))
    });
    // Shift let go: the program has the mouse again, and the keys are still the terminal's.
    app.hold_keys("shift", false).unwrap();
    app.hover("id:term:t-01").unwrap();
    app.wait_for(LAYER).unwrap();
    sends_once(&node, &mut app, "shift+left", "\x1b[1;2D");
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
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 1, "text": "\x1b[?1000h" }),
    )
    .unwrap();
    app.wait_for(LAYER).unwrap();
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 2, "text": "\x1b[?1000l" }),
    )
    .unwrap();
    app.wait_for_gone(LAYER, GONE).unwrap();
    node.never(&mut app, "input", |d| {
        d["text"].as_str().is_some_and(|t| t.starts_with("\x1b["))
    });
}

/// A shell session whose program reads no mouse, with `lines` printed: links are the shell's to open.
fn printed(node: &Node, lines: &str) -> nsh_testing::Headless {
    let mut app = reads_the_mouse(node, "");
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 1, "text": lines }),
    )
    .unwrap();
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
    assert!(
        app.screen().opened_urls().is_empty(),
        "{:?}",
        app.screen().opened_urls()
    );
    // Ctrl held: the link is underlined where it is drawn, and a press opens it.
    app.hold_keys("ctrl", true).unwrap();
    app.hover("text:/example.com.docs/").unwrap();
    app.wait_for(LINK).unwrap();
    let (line, under) = (rect(&app, "text:/example.com.docs/"), rect(&app, LINK));
    assert!(
        under.x >= line.x - 1.0 && under.x + under.w <= line.x + line.w + 12.0,
        "{under:?} not over {line:?}"
    );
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
    assert!(
        app.screen().opened_urls().is_empty(),
        "{:?}",
        app.screen().opened_urls()
    );
}

#[test]
fn under_a_programs_mouse_mode_a_ctrl_press_is_the_programs() {
    let node = Node::new();
    let mut app = reads_the_mouse(&node, "\x1b[?1000h\x1b[?1006h");
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 1, "text": "\r\nhttps://example.com/docs\r\n" }),
    )
    .unwrap();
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
    app.send_host_event("leader", json!({ "key": "/" }))
        .unwrap();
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
    node.wait_call(&mut app, "input", |d| {
        d["terminal"] == "t-01" && d["text"] == "x"
    });
    node.never(&mut app, "input", |d| {
        d["text"]
            .as_str()
            .is_some_and(|t| t.contains("ERROR") || t == "\x1b")
    });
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
    assert!(
        chords.iter().all(|c| !c["chords"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "ctrl+f")),
        "{chords:?}"
    );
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
    node.channel.handle("orrery.pasteImage", |call| {
        call.resolve(json!({ "path": "C:/Users/me/.orrery/tmp/paste/paste-1.png" }))
    });
    let mut app = printed(&node, "\x1b[?2004h$ ");
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    // No text on the clipboard: the terminal sends an empty bracketed paste, which is the image's.
    app.paste(SINK, &nsh_core::PasteEvent::new("")).unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["text"] == "\x1b[200~C:/Users/me/.orrery/tmp/paste/paste-1.png \x1b[201~"
    });
    node.never(&mut app, "input", |d| d["text"] == "\x1b[200~\x1b[201~");
    // Text pastes as before, bracketed as the program asked.
    app.paste(SINK, &nsh_core::PasteEvent::new("hi")).unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "\x1b[200~hi\x1b[201~");
}

/// A picture pasted into a session: its path is typed as ever, then the footer offers to comment on it. The press keeps
/// the picture and opens the copy. With no Files that opens one, or an app that keeps none, the path alone.
#[test]
fn a_pasted_picture_offers_comment_on_it() {
    const PASTED: &str = "C:/Users/me/.orrery/tmp/paste/paste-1.png";
    const COPY: &str = "C:/Users/me/.orrery/state/threads/pictures/s-1/abcdefgh234567ab/paste-1.png";
    for (command, comments) in [
        ("open-picture", true),
        ("open-file", true),
        ("open-picture", false),
    ] {
        let node = Node::new();
        node.channel.handle("orrery.pasteImage", move |call| {
            call.resolve(json!({ "path": PASTED, "comments": comments }))
        });
        node.answer(
            "viewCommands",
            json!([{ "key": "files:tree", "ext": "files", "name": command }]),
        );
        let keeps = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let asked = std::sync::Arc::clone(&keeps);
        node.channel.handle("orrery.threads", move |call| {
            let d = call.data().clone();
            if d["op"] != "keep" {
                return call.resolve(json!({ "sessions": [], "problems": [], "left": [] }));
            }
            asked.lock().unwrap().push(d);
            call.resolve(json!({ "path": COPY }));
        });
        node.terminals(json!([agent("t-01", "claude · api", "C:/p/shop/api", "running")]));
        let session = json!({ "id": "s-1", "name": "claude · api", "dir": "C:/p/shop/api", "run": "claude" });
        node.answer("sessions", json!({ "folders": [{ "name": "home", "open": true }], "sessions": [session], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
        let mut app = start_desktop(&node);
        app.wait_for("label:Tab claude · api").unwrap();
        node.wait_call(&mut app, "request:terminal.attach", |r| {
            r["terminal"] == "t-01"
        });
        app.send_host_event(
            "terminal.output",
            json!({ "terminal": "t-01", "seq": 1, "text": "\x1b[?2004h$ " }),
        )
        .unwrap();
        app.wait(std::time::Duration::from_millis(300)).unwrap();
        app.paste(SINK, &nsh_core::PasteEvent::new("")).unwrap();
        node.wait_call(&mut app, "input", |d| {
            d["text"] == format!("\x1b[200~{PASTED} \x1b[201~")
        });
        if command == "open-file" || !comments {
            app.wait(std::time::Duration::from_millis(300)).unwrap();
            assert!(!app.shows("Picture pasted"), "{command}, {comments}");
            continue;
        }
        app.wait_for("text:Picture pasted").unwrap();
        assert!(keeps.lock().unwrap().is_empty(), "kept before the press");
        app.press("text:Comment on it").unwrap();
        let open = node.wait_call(&mut app, "viewCommand", |d| d["name"] == "open-picture");
        assert_eq!(open["args"], json!([COPY, "C:/p/shop/api", "comment"]));
        assert_eq!(
            *keeps.lock().unwrap(),
            [json!({ "op": "keep", "session": "s-1", "path": PASTED })]
        );
    }
}

#[test]
fn files_dropped_on_a_session_type_their_paths_space_separated() {
    let node = Node::new();
    let mut app = printed(&node, "$ ");
    app.wait_for("id:term:t-01").unwrap();
    app.drop_files(
        "id:term:t-01",
        vec![
            "file:///C:/My%20Shots/a.png".into(),
            "file:///C:/p/b.txt".into(),
        ],
    )
    .unwrap();
    // An agent CLI: the old ADE's quoting (a path with a space in double quotes), then a space.
    node.wait_call(&mut app, "input", |d| {
        d["text"] == r#""C:\My Shots\a.png" C:\p\b.txt "#
    });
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
        node.wait_call(&mut app, "input", |d| {
            d["terminal"] == "t-01" && d["text"] == "\x1b\r"
        });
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
    node.never(&mut app, "input", |d| {
        d["text"]
            .as_str()
            .is_some_and(|t| t.len() > 1 && !t.starts_with('\x1b'))
    });
}

// ── Typing, interrupt, clipboard and the window's chords, as bytes the program receives ─────────────────────────────

/// Presses `keys` and checks the program got exactly `bytes`, once.
fn sends_once(node: &Node, app: &mut nsh_testing::Headless, keys: &str, bytes: &str) {
    let count = || {
        node.calls("input")
            .iter()
            .filter(|d| d["terminal"] == "t-01" && d["text"] == bytes)
            .count()
    };
    let before = count();
    app.press_key(keys).unwrap();
    node.wait_call(app, "input", |d| {
        d["terminal"] == "t-01" && d["text"] == bytes && count() > before
    });
    app.wait(std::time::Duration::from_millis(250)).unwrap();
    assert_eq!(count(), before + 1, "{keys} sent {bytes:?} once");
}

/// A session at its prompt with `modes` on, the window's keys as the default preset has them.
fn typing(modes: &str) -> (Node, nsh_testing::Headless) {
    let node = Node::new();
    let mut app = printed(&node, &format!("{modes}$ "));
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    (node, app)
}

#[test]
fn ctrl_j_sends_a_line_feed_esc_sends_esc_tab_sends_tab_and_shift_tab_sends_csi_z() {
    let (node, mut app) = typing("");
    sends_once(&node, &mut app, "ctrl+j", "\n");
    sends_once(&node, &mut app, "escape", "\x1b");
    sends_once(&node, &mut app, "tab", "\t");
    sends_once(&node, &mut app, "shift+tab", "\x1b[Z");
}

#[test]
fn backspace_sends_del_ctrl_backspace_sends_bs_and_delete_sends_csi_3_tilde() {
    let (node, mut app) = typing("");
    sends_once(&node, &mut app, "backspace", "\x7f");
    sends_once(&node, &mut app, "ctrl+backspace", "\x08");
    sends_once(&node, &mut app, "delete", "\x1b[3~");
}

#[test]
fn arrows_send_csi_and_application_cursor_mode_sends_ss3() {
    let (node, mut app) = typing("");
    sends_once(&node, &mut app, "up", "\x1b[A");
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 2, "text": "\x1b[?1h" }),
    )
    .unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    sends_once(&node, &mut app, "up", "\x1bOA");
    sends_once(&node, &mut app, "left", "\x1bOD");
}

#[test]
fn shift_arrows_home_and_end_send_csi_1_2_in_both_cursor_modes() {
    let (node, mut app) = typing("");
    for (k, b) in [
        ("shift+up", "\x1b[1;2A"),
        ("shift+down", "\x1b[1;2B"),
        ("shift+right", "\x1b[1;2C"),
        ("shift+left", "\x1b[1;2D"),
        ("shift+home", "\x1b[1;2H"),
        ("shift+end", "\x1b[1;2F"),
    ] {
        sends_once(&node, &mut app, k, b);
    }
    // Application cursor mode turns only the plain keys into SS3: a modified one stays CSI.
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 2, "text": "\x1b[?1h" }),
    )
    .unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    sends_once(&node, &mut app, "shift+left", "\x1b[1;2D");
    node.never(&mut app, "input", |d| {
        d["text"] == "\x1bOD" || d["text"] == "\x1b[D"
    });
}

#[test]
fn home_end_page_up_and_page_down_reach_the_program() {
    let (node, mut app) = typing("");
    sends_once(&node, &mut app, "home", "\x1b[H");
    sends_once(&node, &mut app, "end", "\x1b[F");
    sends_once(&node, &mut app, "pageup", "\x1b[5~");
    sends_once(&node, &mut app, "pagedown", "\x1b[6~");
}

#[test]
fn ctrl_and_a_letter_sends_its_control_byte_once() {
    let (node, mut app) = typing("");
    for (k, b) in [
        ("a", "\x01"),
        ("e", "\x05"),
        ("u", "\x15"),
        ("k", "\x0b"),
        ("r", "\x12"),
        ("l", "\x0c"),
        ("d", "\x04"),
        ("z", "\x1a"),
        ("g", "\x07"),
        ("o", "\x0f"),
        ("t", "\x14"),
    ] {
        sends_once(&node, &mut app, &format!("ctrl+{k}"), b);
    }
}

#[test]
fn alt_b_and_alt_f_send_esc_and_the_letter() {
    let (node, mut app) = typing("");
    sends_once(&node, &mut app, "alt+b", "\x1bb");
    sends_once(&node, &mut app, "alt+f", "\x1bf");
}

#[test]
fn ctrl_c_with_nothing_selected_interrupts_the_program() {
    let (node, mut app) = typing("");
    sends_once(&node, &mut app, "ctrl+c", "\x03");
}

#[test]
fn ctrl_v_pastes_the_clipboard_as_one_bracketed_block_once_the_program_asked() {
    let (node, mut app) = typing("\x1b[?2004h");
    app.set_clipboard(Some("a\nb".into()));
    app.press_key("ctrl+v").unwrap();
    let got = node.wait_call(&mut app, "input", |d| {
        d["text"]
            .as_str()
            .is_some_and(|t| t.contains('a') && t.contains('b'))
    });
    let t = got["text"].as_str().unwrap();
    // Inside the brackets a line break is the paste's, never a submit; it goes as CR, as terminals send it.
    assert_eq!(t, "\x1b[200~a\rb\x1b[201~");
    node.never(&mut app, "input", |d| {
        d["text"] == "\x16" || d["text"] == "\r"
    });
}

#[test]
fn ctrl_v_pastes_plain_text_when_the_program_did_not_ask_for_bracketed_paste() {
    let (node, mut app) = typing("");
    app.set_clipboard(Some("hi".into()));
    app.press_key("ctrl+v").unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "hi");
    node.never(&mut app, "input", |d| {
        d["text"] == "\x16" || d["text"].as_str().is_some_and(|t| t.contains("\x1b[200~"))
    });
}

#[test]
fn a_programs_osc52_copy_lands_on_the_clipboard() {
    let (_node, mut app) = typing("");
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 2, "text": "\x1b]52;c;aGVsbG8=\x07" }),
    )
    .unwrap();
    for _ in 0..20 {
        if app.screen().clipboard() == Some("hello") {
            return;
        }
        app.wait(std::time::Duration::from_millis(100)).unwrap();
    }
    assert_eq!(app.screen().clipboard(), Some("hello"));
}

#[test]
fn a_right_click_with_nothing_selected_pastes() {
    let (node, mut app) = typing("\x1b[?2004h");
    app.set_clipboard(Some("hi".into()));
    app.right_click("id:term:t-01").unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "\x1b[200~hi\x1b[201~");
}

#[test]
fn under_vscode_ctrl_letters_stay_the_terminals_and_alt_n_is_the_windows() {
    let node = Node::new();
    let mut app = three_errors(&node, json!({ "preset": "vscode", "bind": {} }));
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    // nsh's Terminal binds ctrl+letters first: Claude Code's ctrl+b (run in background) and a shell's ctrl+w reach them.
    sends_once(&node, &mut app, "ctrl+w", "\x17");
    sends_once(&node, &mut app, "ctrl+b", "\x02");
    // alt+n is the window's (next session that needs you), so it is not Meta+n here; alt+b is.
    app.press_key("alt+n").unwrap();
    node.never(&mut app, "input", |d| d["text"] == "\x1bn");
    sends_once(&node, &mut app, "alt+b", "\x1bb");
}

#[test]
fn f1_to_f12_insert_and_the_ctrl_punctuation_keys_send_xterms_bytes() {
    let (node, mut app) = typing("");
    for (k, b) in [
        ("f1", "\x1bOP"),
        ("f2", "\x1bOQ"),
        ("f3", "\x1bOR"),
        ("f4", "\x1bOS"),
        ("f5", "\x1b[15~"),
        ("f6", "\x1b[17~"),
        ("f7", "\x1b[18~"),
        ("f8", "\x1b[19~"),
        ("f9", "\x1b[20~"),
        ("f10", "\x1b[21~"),
        ("f12", "\x1b[24~"),
    ] {
        sends_once(&node, &mut app, k, b);
    }
    sends_once(&node, &mut app, "insert", "\x1b[2~");
    // Ctrl+_ and Ctrl+/ are undo in readline and Claude Code; Ctrl+] and Ctrl+@ (NUL).
    sends_once(&node, &mut app, "ctrl+shift+-", "\x1f");
    sends_once(&node, &mut app, "ctrl+/", "\x1f");
    sends_once(&node, &mut app, "ctrl+]", "\x1d");
    sends_once(&node, &mut app, "ctrl+shift+2", "\x00");
}

// ── Queries and reports the agent CLIs rely on ──────────────────────────────────────────────────────────────────────

#[test]
fn a_cursor_position_query_and_a_device_query_are_answered_to_the_program() {
    let (node, mut app) = typing("");
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 2, "text": "\x1b[6n" }),
    )
    .unwrap();
    let got = node.wait_call(&mut app, "input", |d| {
        d["terminal"] == "t-01"
            && d["text"]
                .as_str()
                .is_some_and(|t| t.starts_with("\x1b[") && t.ends_with('R'))
    });
    let pos = got["text"].as_str().unwrap()[2..]
        .trim_end_matches('R')
        .to_owned();
    let (row, col) = pos.split_once(';').expect("ESC[row;colR");
    assert!(
        row.parse::<u32>().unwrap() >= 1 && col.parse::<u32>().unwrap() > 1,
        "{pos}"
    );
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 3, "text": "\x1b[c" }),
    )
    .unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["terminal"] == "t-01" && d["text"] == "\x1b[?62;22c"
    });
}

#[test]
fn an_osc_11_query_is_answered_with_the_background_and_osc_10_with_the_foreground() {
    let (node, mut app) = typing("");
    // The dark look's terminal: `ds.bg` #121315 and `palette.ink` #dee0e2; each answer ends as its query did.
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 2, "text": "\x1b]11;?\x07" }),
    )
    .unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["terminal"] == "t-01" && d["text"] == "\x1b]11;rgb:1212/1313/1515\x07"
    });
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 3, "text": "\x1b]10;?\x1b\\" }),
    )
    .unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["terminal"] == "t-01" && d["text"] == "\x1b]10;rgb:dede/e0e0/e2e2\x1b\\"
    });
}

#[test]
fn with_focus_reports_on_the_program_hears_out_and_in_as_the_keys_and_the_window_come_and_go() {
    use nsh_core::platform::Lifecycle;
    let node = Node::new();
    let mut app = three_errors(&node, json!({ "preset": "orrery", "bind": {} }));
    let count = |b: &str| {
        node.calls("input")
            .iter()
            .filter(|d| d["terminal"] == "t-01" && d["text"] == b)
            .count()
    };
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 2, "text": "\x1b[?1004h" }),
    )
    .unwrap();
    // Turned on, as xterm: nothing is sent until the focus changes.
    node.never(&mut app, "input", |d| {
        d["text"] == "\x1b[I" || d["text"] == "\x1b[O"
    });
    // The find row takes the keys: out; Esc gives them back: in.
    app.send_host_event("leader", json!({ "key": "/" }))
        .unwrap();
    app.wait_for(FIND).unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "\x1b[O");
    app.press_key("escape").unwrap();
    app.wait_for_gone(FIND, GONE).unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == "\x1b[I");
    // The window loses the focus: out; it comes back: in.
    app.set_environment("window inactive", |e| e.lifecycle = Lifecycle::Inactive)
        .unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["text"] == "\x1b[O" && count("\x1b[O") == 2
    });
    app.set_environment("window active", |e| e.lifecycle = Lifecycle::Active)
        .unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["text"] == "\x1b[I" && count("\x1b[I") == 2
    });
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    assert_eq!(
        (count("\x1b[O"), count("\x1b[I")),
        (2, 2),
        "a report sent twice in a row"
    );
    // Turned off: no more reports.
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 3, "text": "\x1b[?1004l" }),
    )
    .unwrap();
    app.wait(std::time::Duration::from_millis(200)).unwrap();
    app.set_environment("window inactive", |e| e.lifecycle = Lifecycle::Inactive)
        .unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    assert_eq!(count("\x1b[O"), 2, "a report after ?1004l");
}

#[test]
fn the_node_alone_says_that_a_session_needs_you() {
    let node = Node::new();
    let mut app = printed(&node, "$ ");
    app.wait_for("text:1 running").unwrap();
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 2, "text": "\x07" }),
    )
    .unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    // A program that says its state itself may ring as it finishes (decision 0205): only the node knows.
    app.wait_for("text:1 running").unwrap();
    app.send_host_event(
        "terminal.state",
        json!({ "terminal": "t-01", "state": "needs-you" }),
    )
    .unwrap();
    app.wait_for("text:1 needs you").unwrap();
}

// ── Drops: every kind of path, typed as the session's program reads it ──────────────────────────────────────────────

#[test]
fn an_image_a_folder_and_a_path_with_spaces_parentheses_and_accents_are_typed_as_dropped() {
    let node = Node::new();
    let mut app = printed(&node, "$ ");
    app.wait_for("id:term:t-01").unwrap();
    app.drop_files("id:term:t-01", vec!["file:///C:/p/shot.png".into()])
        .unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == r"C:\p\shot.png ");
    app.drop_files("id:term:t-01", vec!["file:///C:/p/shop/".into()])
        .unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == r"C:\p\shop\ ");
    app.drop_files(
        "id:term:t-01",
        vec!["file:///C:/Program%20Files%20(x86)/%C3%9Cn%C3%AF/caf%C3%A9.png".into()],
    )
    .unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["text"] == "\"C:\\Program Files (x86)\\Ünï\\café.png\" "
    });
    app.drop_files(
        "id:term:t-01",
        vec!["file:///C:/p/a.ts".into(), "file:///C:/p/b.ts".into()],
    )
    .unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == r"C:\p\a.ts C:\p\b.ts ");
}

#[test]
fn a_drop_on_a_terminal_reading_the_mouse_still_types_the_paths() {
    let node = Node::new();
    let mut app = reads_the_mouse(&node, "\x1b[?1000h\x1b[?1006h");
    app.wait_for(LAYER).unwrap();
    app.drop_files(LAYER, vec!["file:///C:/p/shot.png".into()])
        .unwrap();
    node.wait_call(&mut app, "input", |d| d["text"] == r"C:\p\shot.png ");
    // A drop is no click: nothing of the mouse's reached the program.
    node.never(&mut app, "input", |d| {
        d["text"].as_str().is_some_and(|t| t.starts_with("\x1b[<"))
    });
}

#[test]
fn a_drop_on_a_session_on_another_machine_is_refused_with_what_to_do() {
    let node = Node::new();
    node.answer("machines", json!([
        { "name": orrery_app::machines::LOCAL, "ssh": null, "how": "local", "detail": null, "unused": false, "local": true, "state": "connected" },
        { "name": "devbox", "ssh": "me@devbox.example", "how": "ssh", "detail": null, "unused": false, "local": false, "state": "connected" },
    ]));
    node.on("machineRequest", |d| {
        Ok(match d["request"]["t"].as_str() {
            Some("terminal.list") => {
                json!({ "terminals": [agent("t-07", "claude · dev", "/home/me/dev", "running")] })
            }
            Some("terminal.attach") => {
                json!({ "terminal": d["request"]["terminal"], "sub": 1, "seq": 0 })
            }
            _ => json!({}),
        })
    });
    // The folder every session is in (0179): the remote terminal's tab is under the first one.
    node.answer("sessions", json!({ "folders": [{ "name": "home", "open": true }], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab claude · dev").unwrap();
    app.press("label:Tab claude · dev").unwrap();
    app.wait_for("id:term:devbox/t-07").unwrap();
    app.drop_files("id:term:devbox/t-07", vec!["file:///C:/p/shot.png".into()])
        .unwrap();
    app.wait_for("text:/The file is on this computer and claude · dev runs on devbox/")
        .unwrap();
    node.never(&mut app, "machineInput", |_| true);
}
