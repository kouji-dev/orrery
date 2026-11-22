//! The app in this terminal: the shell's `AppView` over the whole screen, each
//! view's `AppView` drawn into the block the shell laid out, one frame.
//!
//! Keys go to the shell (and so to the focused agent's terminal) or to the
//! view block that has the focus. The leader key (decision 0146 §3) is the
//! host's: it is caught here, before either, so no view and no agent can take
//! it; pressed twice it reaches the agent.

use std::{
    io::{self, Write as _},
    time::{Duration, Instant},
};

use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind},
    execute, terminal,
};
use nsh_platform_tui::{
    AppOptions, AppView, ColorDepth, Input, Limits, Modifiers, MouseButton, MouseInput, MouseKind,
    TerminalCapabilities,
};
use ratatui_core::{layout::Rect, terminal::Terminal};
use ratatui_crossterm::CrosstermBackend;
use serde_json::json;

use crate::{host::Core, layout::AdeConfig, views::Views};

/// What this terminal shows, from the environment (`NO_COLOR` first, then
/// nsh's own override, then the terminal's own claims).
pub fn capabilities(var: impl Fn(&str) -> Option<String>) -> TerminalCapabilities {
    let mut caps = TerminalCapabilities::default();
    caps.colors = if var("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        ColorDepth::Monochrome
    } else {
        match var("NSH_TUI_COLORS").as_deref() {
            Some("mono") => ColorDepth::Monochrome,
            Some("16") => ColorDepth::Ansi16,
            Some("256") => ColorDepth::Ansi256,
            Some("truecolor") => ColorDepth::TrueColor,
            _ if var("COLORTERM").is_some_and(|c| c == "truecolor" || c == "24bit") => {
                ColorDepth::TrueColor
            }
            _ if var("WT_SESSION").is_some() => ColorDepth::TrueColor,
            _ if var("TERM").is_some_and(|t| t.contains("256color")) => ColorDepth::Ansi256,
            _ => ColorDepth::Ansi16,
        }
    };
    caps
}

/// Puts the terminal back as it was, also on a panic.
struct Session;

impl Session {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        execute!(
            io::stdout(),
            terminal::EnterAlternateScreen,
            event::EnableMouseCapture,
            event::EnableBracketedPaste,
            event::EnableFocusChange
        )?;
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            hook(info);
        }));
        Ok(Self)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        restore();
    }
}

fn restore() {
    let _ = execute!(
        io::stdout(),
        event::DisableFocusChange,
        event::DisableBracketedPaste,
        event::DisableMouseCapture,
        terminal::LeaveAlternateScreen
    );
    let _ = terminal::disable_raw_mode();
    let _ = io::stdout().flush();
}

/// Where keys go.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Shell,
    View(usize),
}

/// Runs the app until the shell quits it.
///
/// # Errors
///
/// The terminal could not be set up or written.
pub fn run(core: &Core, config: &AdeConfig) -> io::Result<()> {
    let caps = capabilities(|k| std::env::var(k).ok());
    let leader = crate::layout::parse_leader(&config.leader).ok_or_else(|| {
        io::Error::other(format!(
            "`[keys] leader = \"{}\"` in config-ade.toml is not a key: write it like `ctrl+space` or `ctrl+b`",
            config.leader
        ))
    })?;
    let mut options = AppOptions::default();
    options.capabilities = caps.clone();
    options.host = core.shell.clone();
    // The shell is our own code, run as an app on its own (decision 0141 §2).
    options.limits = Limits::standalone();
    let mut shell = AppView::new(options);
    let mut views = Views::new(caps);
    views.rescan(core, config);

    let _session = Session::enter()?;
    let mut term = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    // The first layout already has the terminal's size.
    term.draw(|f| shell.render(f, f.area()))?;
    shell.load(crate::bundles::shell())?;

    let mut pending_leader = false;
    let mut target = Target::Shell;
    let mut redraw = true;
    let mut announced = serde_json::Value::Null;
    loop {
        if std::mem::take(&mut core.shared.lock().expect("shared").rescan) {
            views.rescan(core, config);
        }
        views.tick(core);
        let list = views.describe();
        if list != announced {
            core.shared.lock().expect("shared").views = list.clone();
            let _ = core.shell.send("views", list.clone());
            announced = list;
        }
        let (blocks, quit, view_focus) = {
            let s = core.shared.lock().expect("shared");
            (s.blocks.clone(), s.quit, s.view_focus.clone())
        };
        if quit || shell.exit_requested() {
            break;
        }
        // The shell decides which block has the keys (a click, an inner tab).
        let wanted = view_focus
            .and_then(|k| views.list.iter().position(|v| v.key == k))
            .map_or(Target::Shell, Target::View);
        if wanted != target {
            target = wanted;
            shell.set_focused(target == Target::Shell);
            for (i, v) in views.list.iter_mut().enumerate() {
                v.app.set_focused(target == Target::View(i));
            }
        }
        let now = Instant::now();
        let due = |app: &AppView| app.next_frame_deadline().is_some_and(|d| d <= now);
        if redraw || due(&shell) || views.list.iter().any(|v| due(&v.app)) {
            term.draw(|f| {
                shell.render(f, f.area());
                for b in &blocks {
                    if let Some(v) = views.list.iter_mut().find(|v| v.key == b.key) {
                        let area = Rect::new(b.x, b.y, b.w, b.h).intersection(f.area());
                        if !area.is_empty() {
                            v.app.render(f, area);
                        }
                    }
                }
            })?;
            redraw = false;
        }
        let wait = [&shell]
            .into_iter()
            .chain(views.list.iter().map(|v| &v.app))
            .filter_map(AppView::next_frame_deadline)
            .min()
            .map_or(Duration::from_millis(16), |d| {
                d.saturating_duration_since(Instant::now())
            })
            .min(Duration::from_millis(16));
        if !event::poll(wait)? {
            continue;
        }
        match event::read()? {
            Event::Resize(..) => redraw = true,
            Event::FocusGained => redraw = true,
            Event::FocusLost => {}
            Event::Paste(text) => {
                send(&mut shell, &mut views, target, Input::Paste(text));
            }
            Event::Mouse(m) => {
                let input = mouse(m);
                // A press on a block gives it the keys; anywhere else, the shell.
                let hit = blocks
                    .iter()
                    .find(|b| {
                        m.column >= b.x && m.column < b.x + b.w && m.row >= b.y && m.row < b.y + b.h
                    })
                    .and_then(|b| views.list.iter().position(|v| v.key == b.key));
                if matches!(input.kind, MouseKind::Down(_)) {
                    let key = hit.map(|i| views.list[i].key.clone());
                    let _ = core.shell.send("view.focus", json!({ "key": key }));
                    core.shared.lock().expect("shared").view_focus = key;
                }
                match hit {
                    Some(i) => views.list[i].app.handle(Input::Mouse(input)),
                    None => shell.handle(Input::Mouse(input)),
                };
            }
            Event::Key(k) => {
                if k.kind == KeyEventKind::Release {
                    continue;
                }
                let (name, mods) = (key_name(k.code), modifiers(k.modifiers));
                let is_leader = mods.ctrl == leader.0 && mods.alt == leader.1 && name == leader.2;
                if pending_leader {
                    pending_leader = false;
                    if !is_leader {
                        let _ = core.shell.send("leader", json!({ "key": name }));
                        continue;
                    }
                    // Twice: the agent gets it.
                } else if is_leader {
                    pending_leader = true;
                    let _ = core.shell.send("leader", json!({ "key": null }));
                    continue;
                }
                let input = if k.kind == KeyEventKind::Repeat {
                    Input::KeyRepeat {
                        key: name,
                        modifiers: mods,
                    }
                } else {
                    Input::Key {
                        key: name,
                        modifiers: mods,
                        release: false,
                    }
                };
                send(&mut shell, &mut views, target, input);
            }
        }
    }
    shell.stop();
    for v in &mut views.list {
        v.app.stop();
    }
    Ok(())
}

fn send(shell: &mut AppView, views: &mut Views, target: Target, input: Input) {
    match target {
        Target::View(i) if i < views.list.len() => views.list[i].app.handle(input),
        _ => shell.handle(input),
    };
}

fn modifiers(m: KeyModifiers) -> Modifiers {
    Modifiers {
        ctrl: m.contains(KeyModifiers::CONTROL),
        alt: m.contains(KeyModifiers::ALT),
        shift: m.contains(KeyModifiers::SHIFT),
        cmd: m.contains(KeyModifiers::SUPER),
    }
}

fn mouse(m: event::MouseEvent) -> MouseInput {
    let button = |b: event::MouseButton| match b {
        event::MouseButton::Left => MouseButton::Left,
        event::MouseButton::Right => MouseButton::Right,
        event::MouseButton::Middle => MouseButton::Middle,
    };
    let mut input = MouseInput::default();
    input.column = m.column;
    input.row = m.row;
    input.modifiers = modifiers(m.modifiers);
    input.kind = match m.kind {
        MouseEventKind::Down(b) => MouseKind::Down(button(b)),
        MouseEventKind::Up(b) => MouseKind::Up(button(b)),
        MouseEventKind::Moved | MouseEventKind::Drag(_) => MouseKind::Move,
        MouseEventKind::ScrollUp => MouseKind::Wheel { x: 0, y: -1 },
        MouseEventKind::ScrollDown => MouseKind::Wheel { x: 0, y: 1 },
        MouseEventKind::ScrollLeft => MouseKind::Wheel { x: -1, y: 0 },
        MouseEventKind::ScrollRight => MouseKind::Wheel { x: 1, y: 0 },
    };
    input
}

/// A key as nsh names it: the character, or its DOM spelling.
fn key_name(code: KeyCode) -> String {
    match code {
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "Enter".into(),
        KeyCode::Esc => "Escape".into(),
        KeyCode::Tab | KeyCode::BackTab => "Tab".into(),
        KeyCode::Backspace => "Backspace".into(),
        KeyCode::Delete => "Delete".into(),
        KeyCode::Insert => "Insert".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::PageUp => "PageUp".into(),
        KeyCode::PageDown => "PageDown".into(),
        KeyCode::Left => "ArrowLeft".into(),
        KeyCode::Right => "ArrowRight".into(),
        KeyCode::Up => "ArrowUp".into(),
        KeyCode::Down => "ArrowDown".into(),
        KeyCode::F(n) => format!("F{n}"),
        _ => "Unidentified".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_color_wins_over_everything() {
        let env = |k: &str| match k {
            "NO_COLOR" => Some("1".to_owned()),
            "COLORTERM" => Some("truecolor".to_owned()),
            _ => None,
        };
        assert_eq!(capabilities(env).colors, ColorDepth::Monochrome);
        let plain = |_: &str| None;
        assert_eq!(capabilities(plain).colors, ColorDepth::Ansi16);
    }
}
