//! The window's own buttons at the top bar's right end (Windows): minimize and maximize act on the main window,
//! maximize turns to restore while it is maximized, and every close (the button, Alt+F4) is the app's close: it asks
//! while sessions keep running. Nowhere else (a non-Windows headless desktop here) are they drawn.

mod common;

use common::*;
use nsh_core::desktop::WindowMode;
use serde_json::json;

fn mode(app: &mut nsh_testing::Headless) -> (WindowMode, bool) {
    let s = app
        .window_state("main")
        .unwrap()
        .expect("the main window's state");
    (s.mode, s.minimized)
}

#[test]
fn maximize_turns_to_restore_and_back_and_minimize_minimizes() {
    let node = Node::new();
    let mut app = start_desktop(&node);
    app.wait_for("text:Commands").unwrap();
    app.wait_for("label:Minimize").unwrap();
    // The board's caption buttons: 36 wide, the top bar's 32 less its rule.
    for b in ["label:Minimize", "label:Maximize", "label:Close"] {
        let r = rect(&app, b);
        assert_eq!((r.y, r.w, r.h), (0.0, 36.0, 31.0), "{b}");
    }
    app.press("label:Maximize").unwrap();
    app.wait_for("label:Restore").unwrap();
    assert_eq!(mode(&mut app).0, WindowMode::Maximized);
    app.press("label:Restore").unwrap();
    app.wait_for("label:Maximize").unwrap();
    assert_eq!(mode(&mut app).0, WindowMode::Normal);
    app.press("label:Minimize").unwrap();
    app.wait(std::time::Duration::from_millis(200)).unwrap();
    assert!(mode(&mut app).1, "minimized");
}

#[test]
fn close_and_alt_f4_ask_while_sessions_keep_running() {
    let node = Node::new();
    node.terminals(json!([
        agent("t-01", "claude · shop", "C:/p/shop", "running"),
        agent("t-02", "claude · api", "C:/p/api", "needs-you"),
    ]));
    let mut app = start_desktop(&node);
    app.wait_for("text:Commands").unwrap();
    app.press("label:Close").unwrap();
    app.wait_for("text:Close the window · 2 sessions keep running")
        .unwrap();
    node.never(&mut app, "quit", |_| true);
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:Close the window · 2 sessions keep running", GONE)
        .unwrap();
    // The system's close (Alt+F4, the taskbar): the same question, and the window stays open.
    app.press_window_close("main").unwrap();
    app.wait_for("text:Close the window · 2 sessions keep running")
        .unwrap();
    node.never(&mut app, "quit", |_| true);
    app.press("text:Close window").unwrap();
    node.wait_call(&mut app, "quit", |_| true);
}

/// After the boot screen hands over (the installed app's start), the window's close still reaches the app: the boot
/// screen's listener went with it, and the top bar's must hear it.
#[test]
fn the_windows_close_is_heard_after_the_boot_screen_hands_over() {
    let node = Node::new();
    node.answer(
        "boot",
        json!({ "phase": "loading", "step": "service", "seq": 1 }),
    );
    node.terminals(json!([
        agent("t-01", "claude · shop", "C:/p/shop", "running"),
        agent("t-02", "claude · api", "C:/p/api", "needs-you"),
    ]));
    let mut app = start_desktop(&node);
    app.wait_for("text:Finding the service…").unwrap();
    node.channel
        .send("boot", json!({ "phase": "ready", "seq": 2 }))
        .unwrap();
    for t in ["t-01", "t-02"] {
        let _ = node.channel.send(
            "terminal.output",
            json!({ "terminal": t, "seq": 1, "text": "", "reset": true }),
        );
    }
    app.wait_for_gone("text:/sessions…$/", std::time::Duration::from_secs(3))
        .unwrap();
    app.wait_for("text:Commands").unwrap();
    app.press_window_close("main").unwrap();
    app.wait_for("text:Close the window · 2 sessions keep running")
        .unwrap();
    node.never(&mut app, "quit", |_| true);
}

#[test]
fn close_with_nothing_running_quits() {
    let node = Node::new();
    let mut app = start_desktop(&node);
    app.wait_for("text:Commands").unwrap();
    app.press("label:Close").unwrap();
    node.wait_call(&mut app, "quit", |_| true);
}

/// The window cannot be made smaller than 640 by 400 (`MIN_WINDOW`), and at that size the whole bar fits: the close
/// button is in the window.
#[test]
fn at_its_minimum_size_the_close_button_is_in_the_window() {
    assert!(
        include_str!("../ui/winbuttons.tsx").contains("MIN_WINDOW = { width: 640, height: 400 }"),
        "the minimum moved"
    );
    let node = Node::new();
    let mut app = start_with(&node, |config| {
        config.environment.os = nsh_core::platform::Os::Windows;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;
        config.viewport = nsh_core::Size::new(nsh_core::Points(640.0), nsh_core::Points(400.0));
    });
    app.wait_for("label:Close").unwrap();
    let r = rect(&app, "label:Close");
    assert!(
        r.x + r.w <= 640.0 && r.x >= 0.0,
        "Close is cut off at 640 wide: {r:?}"
    );
}

#[test]
fn off_windows_the_system_keeps_its_buttons() {
    let node = Node::new();
    let mut app = start(&node);
    app.wait_for("text:Commands").unwrap();
    app.wait_for_gone("label:Minimize", GONE).unwrap();
}
