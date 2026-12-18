//! A canary for nsh 0.6.1: its `Terminal` takes no typing in the terminal
//! backend (its hidden input never holds the keys there), which is why the
//! terminal client sends the agent's keys itself (`tui::key_bytes`, the shell's
//! `typed`). When this fails, nsh fixed it: drop that path and this test.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_engine::HostChannel;
use nsh_platform_tui::{AppOptions, AppView, Input, Modifiers};
use ratatui_core::{backend::TestBackend, terminal::Terminal};

#[test]
fn nsh_terminal_still_takes_no_typing_in_a_terminal() {
    let channel = HostChannel::new();
    let got = Arc::new(Mutex::new(String::new()));
    let log = Arc::clone(&got);
    channel.handle("orrery.view", move |call| {
        log.lock()
            .unwrap()
            .push_str(call.data()["text"].as_str().unwrap_or_default());
    });
    let mut options = AppOptions::default();
    options.host = channel;
    let mut view = AppView::new(options);
    let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
    term.draw(|f| view.render(f, f.area())).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/term-probe");
    view.load(orrery_app::bundles::view(&dir, "probe.tsx").unwrap())
        .unwrap();
    let mut settle = |view: &mut AppView| {
        for _ in 0..25 {
            term.draw(|f| view.render(f, f.area())).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    settle(&mut view);
    for k in ["l", "s", "Enter"] {
        view.handle(Input::Key {
            key: k.into(),
            modifiers: Modifiers::default(),
            release: false,
        });
        settle(&mut view);
    }
    let got = got.lock().unwrap().clone();
    view.stop();
    assert_eq!(
        got, "",
        "nsh's Terminal takes typing now: remove the terminal client's own key path"
    );
}
